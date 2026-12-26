use super::{client::*, *};
use anyhow::Context;
use serde_json::json;
use std::collections::BTreeMap;
use time::OffsetDateTime;

#[derive(Subcommand)]
pub(super) enum Reports {
    /// Show who is signed in where, and how much of each limit is left
    Accounts {
        #[arg(value_delimiter = ',')]
        harnesses: Vec<String>,
        #[arg(long)]
        all_machines: bool,
        #[command(flatten)]
        view: super::identities::View,
    },
    /// Show tokens and cost by harness, model, project or day
    ///
    /// Days are in UTC.
    Usage {
        #[arg(value_delimiter = ',')]
        harnesses: Vec<String>,
        #[arg(long,default_value="7",value_parser=clap::value_parser!(u16).range(1..=366),conflicts_with="month")]
        days: u16,
        #[arg(long)]
        month: bool,
        #[arg(long, value_enum, default_value = "harness")]
        by: Group,
        #[arg(long)]
        all_machines: bool,
        /// Include individual events grouped by day, session and model
        #[arg(long)]
        rows: bool,
    },
    /// Show what loads at the start of each session
    ///
    /// Token counts are estimates. --unused lists what no session used in the
    /// last 30 days.
    Context {
        #[arg(value_delimiter = ',')]
        harnesses: Vec<String>,
        /// Include what loads in this project
        #[arg(long)]
        project: Option<PathBuf>,
        /// List resources that load in every session without a recorded use
        #[arg(long, conflicts_with = "project")]
        unused: bool,
    },
    /// Show installed harness versions, and newer ones with --check
    Versions {
        #[arg(value_delimiter = ',')]
        harnesses: Vec<String>,
        #[arg(long)]
        check: bool,
    },
    /// Upgrade a harness
    Upgrade {
        harness: String,
        #[arg(long)]
        yes: bool,
    },
}
#[derive(Clone, clap::ValueEnum)]
pub(super) enum Group {
    Harness,
    Day,
    Model,
    Project,
    Session,
    Machine,
}

pub(super) fn accounts(
    c: &Client,
    names: Vec<String>,
    all: bool,
    view: super::identities::View,
) -> Result<()> {
    let prefs = preferences()?;
    let tools = enabled(&names, &prefs)?;
    let threshold = prefs["usage:threshold"].as_f64().unwrap_or(80.);
    let mut rows = Vec::new();
    for machine in c.machines(all, &prefs)? {
        let reply = machine.call(Request::Accounts {
            harnesses: Some(tools.clone()),
        })?;
        for mut a in reply["accounts"]
            .as_array()
            .context("Invalid accounts report")?
            .clone()
        {
            let tool = text(&a["tool"]).to_owned();
            if !tools.contains(&tool) {
                continue;
            }
            if names.is_empty()
                && a["installed"] == false
                && a["name"].is_null()
                && a["savedAccounts"].as_array().is_none_or(Vec::is_empty)
                && a["providers"].is_null()
                && a["connected"] != true
            {
                continue;
            }
            a["machine"] = json!(machine.name());
            let key = super::accounts::label_key(&tool, text(&a["name"]), a["plan"].as_str());
            if let Some(label) = prefs
                .get(&key)
                .or_else(|| prefs.get(super::accounts::label_key(&tool, text(&a["name"]), None)))
            {
                a["label"] = label.clone()
            }
            if machine.host.is_none() {
                a["remembered"] = Value::Array(
                    prefs["accounts:local-identities"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|i| {
                            i["tool"] == tool
                                && i["name"] != a["name"]
                                && !a["savedAccounts"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .any(|v| v["name"] == i["name"])
                        })
                        .map(|i| i["name"].clone())
                        .collect(),
                );
            }
            rows.push(a);
        }
    }
    rows.sort_by_key(|a| tools.iter().position(|t| t == &a["tool"]));
    view.apply(&mut rows, &prefs);
    if c.json {
        return c.print(&json!({"accounts":rows,"threshold":threshold}));
    }
    if rows.is_empty() {
        return write_line("No installed harnesses or saved accounts found.");
    }
    for a in rows {
        let status = if a["inactive"] == true {
            if a["savedLogin"] == true {
                "saved"
            } else {
                "remembered"
            }
        } else if a["connected"] == true {
            "signed in"
        } else if a["connected"] == false {
            "signed out"
        } else if a["installed"] == false {
            "not detected"
        } else {
            "configured"
        };
        let machines = a["machines"]
            .as_array()
            .map(|list| list.iter().map(text).collect::<Vec<_>>())
            .unwrap_or_else(|| vec![text(&a["machine"])]);
        // Only worth saying next to other machines.
        let machines = match machines.as_slice() {
            ["local"] if !all => String::new(),
            names => {
                let names = names.iter().map(|name| match *name {
                    "local" => "This computer",
                    name => name,
                });
                names.collect::<Vec<_>>().join(", ")
            }
        };
        let fields = [
            &machines,
            text(&a["tool"]),
            status,
            text(&a["label"]),
            text(&a["name"]),
            text(&a["plan"]),
            text(&a["method"]),
        ]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        write_line(safe(&fields))?;
        if let Some(active) = a["activeIn"].as_array().filter(|s| !s.is_empty()) {
            write_line(format!(
                "  Active in {}",
                active
                    .iter()
                    .map(text)
                    .map(safe)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))?
        }
        for limit in a["limits"].as_array().into_iter().flatten() {
            let percent = limit["percent"].as_f64().unwrap_or_default();
            let window = window(limit);
            let left = limit["reset"].as_i64().map(minutes_to);
            let reset = match left {
                Some(left) if left > 0 => format!("resets in {}", span(left)),
                Some(_) => "has reset".into(),
                None => text(&limit["resetLabel"]).into(),
            };
            let pace = match (limit["runsOut"].as_i64(), limit["projected"].as_f64()) {
                (Some(out), _) => {
                    let left = span(minutes_to(out));
                    format!("  runs out in about {left}")
                }
                (None, Some(percent)) => format!("  about {percent}% by then"),
                _ => String::new(),
            };
            let line = format!(
                "  {}{window}  {percent:.1}% used  {reset}{} {}",
                if percent >= threshold { "! " } else { "" },
                pace,
                text(&limit["detail"])
            );
            write_line(safe(line.trim_end()))?;
        }
        if let Some(saved) = saved(&a) {
            write_line(format!("  {saved}"))?;
        }
        for (key, label) in [
            ("savedAccounts", "Saved"),
            ("providers", "Provider"),
            ("remembered", "Remembered"),
        ] {
            for item in a[key].as_array().into_iter().flatten() {
                let name = item.as_str().unwrap_or_else(|| text(&item["name"]));
                let emails = a["providerEmails"][name]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(text)
                    .collect::<Vec<_>>()
                    .join(", ");
                write_line(safe(&format!(
                    "  {label}  {name} {} {emails}",
                    text(&item["plan"])
                )))?;
            }
        }
        if a["sharesCodexAccount"] == true {
            write_line("  Uses the active Codex account")?
        }
        if a["sharesAntigravityAccount"] == true {
            write_line("  Uses the active Antigravity account")?
        }
        if a["recoveryRequired"] == true {
            write_line("  Interrupted switch. Run rigrune account recover for this harness.")?
        }
    }
    Ok(())
}

/// Minutes from now to then.
fn minutes_to(time: i64) -> i64 {
    (time - OffsetDateTime::now_utc().unix_timestamp()) / 60
}

/// What people call a limit.
pub(super) fn window(limit: &Value) -> String {
    match (limit["label"].as_str(), limit["minutes"].as_i64()) {
        (Some(label), _) => label.to_owned(),
        (None, Some(10080)) => "Weekly".into(),
        (None, Some(n @ 60..1440)) if n % 60 == 0 => format!("{}-hour", n / 60),
        (None, minutes) => span(minutes.unwrap_or_default()),
    }
}

pub(super) fn used(limit: &Value) -> String {
    format!("{}% used", limit["percent"].as_f64().unwrap_or_default())
}

/// How many resets are saved on an account, if it has any.
fn saved(a: &Value) -> Option<String> {
    let count = a["resets"]["count"].as_u64().filter(|n| *n > 0)?;
    let mut line = super::names::counted(count as usize, "saved reset");
    if let Some(expires) = a["resets"]["items"][0]["expires"].as_i64() {
        let first = if count > 1 { "the first " } else { "" };
        line += &format!(", {first}expires in {}", span(minutes_to(expires)));
    }
    Some(line)
}

/// Minutes in the largest unit that says enough.
pub(super) fn span(minutes: i64) -> String {
    let (n, unit) = match minutes {
        2880.. => (minutes / 1440, "day"),
        120.. => (minutes / 60, "hour"),
        _ => (minutes, "minute"),
    };
    let more = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{more}")
}

/// How the limits of a harness refilled in the last `days` days.
pub(super) fn resets(c: &Client, label: &str, days: u16) -> Result<()> {
    // Reading the accounts adds to the history.
    let accounts = c.call(Request::Accounts {
        harnesses: Some(vec![label.into()]),
    })?;
    let account = &accounts["accounts"][0];
    let report = c.call(Request::Resets {
        harnesses: Some(vec![label.into()]),
    })?;
    let since = OffsetDateTime::now_utc().unix_timestamp() - i64::from(days) * 86400;
    let mut rows = report["rows"]
        .as_array()
        .context("Invalid resets report")?
        .clone();
    rows.retain(|row| row["at"].as_i64() > Some(since));
    if c.json {
        let since = &report["since"][label];
        return c.print(&json!({"resets": account["resets"], "rows": rows, "since": since}));
    }
    match (saved(account), label) {
        (Some(saved), _) => write_line(format!("{} has {saved}", safe(text(&account["name"]))))?,
        (None, "Codex") if account["resets"].is_object() => write_line(format!(
            "{} has no saved reset",
            safe(text(&account["name"]))
        ))?,
        (None, "Claude Code") => write_line(
            "Claude Code doesn't say whether you have a saved reset. Look on https://claude.ai/settings/usage",
        )?,
        _ => {}
    }
    if rows.is_empty() && account["limits"].as_array().is_none_or(Vec::is_empty) {
        return write_line(format!("{label} doesn't tell its limits here"));
    }
    if rows.is_empty() {
        return write_line(format!(
            "No refill of {label}'s limits is known in the last {days} days. RigRune notes them each time it reads your accounts."
        ));
    }
    let accounts = rows.iter().map(|row| text(&row["account"]));
    let several = accounts
        .filter(|a| !a.is_empty())
        .collect::<BTreeSet<_>>()
        .len()
        > 1;
    let table = rows.iter().map(|row| {
        let limits = row["limits"].as_array().map_or(&[][..], Vec::as_slice);
        let early = row["early"].as_i64().map(|s| span(s / 60));
        let date = OffsetDateTime::from_unix_timestamp(row["at"].as_i64().unwrap_or_default());
        let how = match (text(&row["kind"]), early) {
            ("early", Some(early)) => format!("{early} early"),
            ("used", Some(early)) => format!("Saved reset, {early} early"),
            ("used", None) => "Saved reset used".into(),
            ("expired", _) => "Saved reset expired".into(),
            _ => "On time".into(),
        };
        let unused = limits.first().and_then(|l| l["unused"].as_f64());
        [
            date.map(|d| d.date().to_string()).unwrap_or_default(),
            limits.iter().map(window).collect::<Vec<_>>().join(", "),
            how,
            unused
                .map(|n| format!("{n:.0}% unused"))
                .unwrap_or_default(),
            text(&row["account"]).repeat(usize::from(several)),
        ]
    });
    super::deploy::columns(&table.collect::<Vec<_>>())
}

#[derive(Default, serde::Serialize)]
struct Totals {
    input: u64,
    output: u64,
    cached: u64,
    reasoning: u64,
    cost: f64,
    priced: u64,
    #[serde(skip)]
    sessions: BTreeSet<String>,
    session_count: usize,
}
impl Totals {
    fn add(&mut self, row: &Value, price: &Value, listed: &Value) {
        let t = &row["tokens"];
        let n = |key: &str| t[key].as_u64().unwrap_or_default();
        let (input, output, cached) = (n("input"), n("output"), n("cached"));
        self.input += input;
        self.output += output;
        self.cached += cached;
        self.reasoning += n("reasoning");
        self.sessions
            .insert(json!([row["machine"], row["tool"], row["session"]]).to_string());
        self.session_count = self.sessions.len();
        if let Some(cost) = t["cost"].as_f64().filter(|v| *v > 0.) {
            self.cost += cost;
            self.priced += input + output;
        } else {
            let rate = |price: &Value, key: &str| price[key].as_f64().filter(|r| *r > 0.);
            // Your own rate gets the same surcharge for cache writes as the list's.
            let extra = |key: &str| {
                let base = rate(listed, "input")?;
                Some(rate(listed, key)? / base - 1.)
            };
            let hour = n("written_hour");
            let short = extra("written").unwrap_or_default();
            let written = n("written").saturating_sub(hour) as f64 * short
                + hour as f64 * extra("written_hour").unwrap_or(short);
            self.cost += written * rate(price, "input").unwrap_or_default() / 1e6;
            for (key, count) in [
                ("input", input.saturating_sub(cached)),
                ("cached", cached),
                ("output", output),
            ] {
                if let Some(rate) = rate(price, key) {
                    self.cost += rate * count as f64 / 1e6;
                    self.priced += count
                }
            }
        }
    }
}

fn usage(
    c: &Client,
    names: Vec<String>,
    all: bool,
    days: u16,
    month: bool,
    by: Group,
    raw: bool,
) -> Result<()> {
    let prefs = preferences()?;
    let tools = enabled(&names, &prefs)?;
    let today = OffsetDateTime::now_utc().date();
    let start = (today
        - time::Duration::days(i64::from(if month { today.day().into() } else { days }) - 1))
    .to_string();
    let end = today.to_string();
    let mut groups = BTreeMap::<String, Totals>::new();
    let mut rows = Vec::new();
    let mut total = Totals::default();
    let mut monthly = Totals::default();
    let mut skipped = 0;
    let field = match by {
        Group::Day => "day",
        Group::Harness => "tool",
        Group::Model => "model",
        Group::Session => "session",
        Group::Machine => "machine",
        Group::Project => "project",
    };
    for machine in c.machines(all, &prefs)? {
        // The month so far counts toward the budget line.
        let result = machine.call(Request::Usage {
            harnesses: Some(tools.clone()),
            days: Some(days.max(31)),
        })?;
        skipped += result["skipped"].as_u64().unwrap_or_default();
        for mut row in result["rows"]
            .as_array()
            .context("Invalid usage report")?
            .clone()
        {
            row["machine"] = json!(machine.name());
            let day = text(&row["day"]);
            if day > end.as_str() {
                continue;
            }
            let custom = &prefs["usage:prices"][text(&row["model"])];
            let listed = list_price(text(&row["model"]));
            let price = if custom.is_object() { custom } else { &listed };
            if day.starts_with(&end[..7]) {
                monthly.add(&row, price, &listed)
            }
            if day < start.as_str() {
                continue;
            }
            groups
                .entry(text(&row[field]).to_owned())
                .or_default()
                .add(&row, price, &listed);
            total.add(&row, price, &listed);
            if raw {
                rows.push(row)
            }
        }
    }
    let budget = prefs["usage:budget"].as_f64().unwrap_or_default();
    let summary = json!({"from":start,"through":end,"by":field,"groups":groups,"total":total,"skipped":skipped,"monthCost":monthly.cost,"budget":budget,"threshold":prefs["usage:threshold"].as_f64().unwrap_or(80.)});
    if c.json || raw {
        let mut out = summary;
        if raw {
            out["rows"] = json!(rows)
        }
        return c.print(&out);
    }
    if groups.is_empty() && skipped == 0 {
        return write_line(format!("No usage from {start} to {end}."));
    }
    write_line(format!("{start} – {end} UTC"))?;
    let heading = match by {
        Group::Day => "Day",
        Group::Harness => "Harness",
        Group::Model => "Model",
        Group::Session => "Session",
        Group::Machine => "Machine",
        Group::Project => "Project",
    };
    let home = c.home()?;
    let label = |label: &str| safe(&super::names::short(label, &home));
    let wide = groups.keys().map(|key| label(key).chars().count()).max();
    let wide = wide.unwrap_or(0).max(heading.len());
    write_line(format!(
        "{heading:wide$} {:>13} {:>11} {:>13} {:>11} {:>8} {:>10}",
        "Input", "Output", "Cached", "Reasoning", "Sessions", "USD"
    ))?;
    for (name, v) in groups
        .iter()
        .map(|(k, v)| (k.as_str(), v))
        .chain([("Total", &total)])
    {
        let cost = match v.priced {
            0 => "–".into(),
            _ => format!("{:.3}", v.cost),
        };
        write_line(format!(
            "{:wide$} {:>13} {:>11} {:>13} {:>11} {:>8} {cost:>10}",
            label(name),
            thousands(v.input),
            thousands(v.output),
            thousands(v.cached),
            thousands(v.reasoning),
            thousands(v.session_count),
        ))?;
    }
    if total.priced < total.input + total.output {
        write_line(format!(
            "{} tokens have no price. Set one with rigrune budget price MODEL",
            thousands(total.input + total.output - total.priced)
        ))?
    }
    if budget > 0. {
        write_line(format!(
            "This month so far: ${:.2} of ${budget:.2}",
            monthly.cost
        ))?
    }
    if skipped > 0 {
        eprintln!(
            "RigRune couldn't read {}.",
            super::names::counted(skipped as usize, "usage file")
        )
    }
    Ok(())
}

/// 1234567 as 1,234,567.
fn thousands(n: impl ToString) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What a plugin has, as in `44 skills, 3 agents`.
fn contents(parts: &Value) -> String {
    let kinds = [
        ("Skill", "skill"),
        ("Agent", "agent"),
        ("Command", "command"),
        ("MCP", "MCP server"),
    ];
    let words = kinds.iter().filter_map(|(kind, word)| {
        let count = parts[kind].as_u64()?;
        Some(format!(
            "{count} {word}{}",
            if count == 1 { "" } else { "s" }
        ))
    });
    words.collect::<Vec<_>>().join(", ")
}

fn context(c: &Client, harnesses: &[String], project: Option<PathBuf>, unused: bool) -> Result<()> {
    let tools = enabled(harnesses, &preferences()?)?;
    let scan = c.call(Request::Scan)?;
    let project = project
        .map(|path| super::names::Names::new(c, &scan).project(&path))
        .transpose()?;
    let mut report = c.call(Request::Activity {
        harnesses: Some(tools.clone()),
    })?;
    let days = report["days"].as_u64().unwrap_or(30);
    let mut rows = vec![];
    let mut skills = BTreeSet::new();
    for item in scan["inventory"]["items"].as_array().into_iter().flatten() {
        let found = &report["items"][text(&item["id"])];
        if unused {
            if found["unused"].is_array() {
                rows.push(json!({
                    "id": item["id"], "name": item["name"], "kind": item["kind"],
                    "path": item["path"], "unused": found["unused"],
                }));
            }
            continue;
        }
        let read = |harness: &str| {
            ["Home"].into_iter().chain(project.as_deref()).any(|place| {
                item["locations"][place]
                    .as_array()
                    .is_some_and(|r| r.iter().any(|v| v == harness))
            })
        };
        for harness in tools.iter().filter(|h| read(h)) {
            let tokens = &found["tokens"][harness.as_str()];
            // Only Codex lists a skill again when another folder has the same name.
            let repeated = tokens.is_u64()
                && item["kind"] == "Skill"
                && harness != "Codex"
                && !skills.insert((harness, text(&item["name"])));
            if !repeated && (tokens.is_u64() || item["kind"] == "MCP") {
                rows.push(json!({
                    "harness": harness, "id": item["id"], "name": item["name"],
                    "kind": item["kind"], "path": item["path"],
                    "tokens": tokens, "last": found["last"],
                }));
            }
        }
    }
    // Plugins are the harness's own, so they have no resource to clean up.
    let plugins = report["plugins"].take();
    report.as_object_mut().map(|map| map.remove("plugins"));
    for plugin in plugins.as_array().into_iter().flatten().filter(|_| !unused) {
        let tokens = plugin["tokens"].as_u64().filter(|n| *n > 0);
        rows.push(json!({
            "harness": plugin["harness"], "name": plugin["name"], "kind": "Plugin",
            "path": plugin["path"], "parts": plugin["parts"],
            "tokens": tokens, "last": plugin["last"],
        }));
    }
    if c.json {
        report["items"] = json!(rows);
        return c.print(&report);
    }
    if unused {
        if rows.is_empty() {
            return write_line(format!("Nothing went unused in the last {days} days."));
        }
        let home = c.home()?;
        let table = rows.iter().map(|r| {
            [
                text(&r["kind"]).to_owned(),
                super::names::title(r).to_owned(),
                super::names::short(text(&r["path"]), &home),
            ]
        });
        return super::deploy::columns(&table.collect::<Vec<_>>());
    }
    let names = rows.iter().map(|r| super::names::title(r).chars().count());
    let wide = names.max().unwrap_or(0);
    let mut first = true;
    for harness in &tools {
        let mut own = rows
            .iter()
            .filter(|r| r["harness"] == **harness)
            .collect::<Vec<_>>();
        if own.is_empty() {
            continue;
        }
        let tokens = |r: &Value| r["tokens"].as_u64().unwrap_or(0);
        own.sort_by_key(|r| std::cmp::Reverse(tokens(r)));
        let total = own.iter().map(|r| tokens(r)).sum::<u64>();
        if !std::mem::take(&mut first) {
            write_line("")?;
        }
        write_line(format!("{harness}: about {total} tokens"))?;
        for r in own {
            let count = r["tokens"]
                .as_u64()
                .map_or("not counted".into(), |n| n.to_string());
            let day = r["last"].as_str().and_then(|time| time.get(..10));
            let last = day.map(|day| format!("last used {day}"));
            let notes = [contents(&r["parts"]), last.unwrap_or_default()];
            let notes = notes.into_iter().filter(|note| !note.is_empty());
            let line = format!(
                "  {count:>11}  {:12}  {:wide$}  {}",
                text(&r["kind"]),
                safe(super::names::title(r)),
                notes.collect::<Vec<_>>().join(", ")
            );
            write_line(line.trim_end())?
        }
    }
    Ok(())
}

pub(super) fn run(c: &Client, cmd: Reports) -> Result<()> {
    match cmd {
        Reports::Accounts {
            harnesses,
            all_machines,
            view,
        } => accounts(c, harnesses, all_machines, view),
        Reports::Usage {
            harnesses,
            all_machines,
            days,
            month,
            by,
            rows,
        } => usage(c, harnesses, all_machines, days, month, by, rows),
        Reports::Context {
            harnesses,
            project,
            unused,
        } => context(c, &harnesses, project, unused),
        Reports::Versions { harnesses, check } => {
            let report = c.call(Request::Versions {
                harnesses: enabled(&harnesses, &preferences()?)?,
                check,
            })?;
            if c.json {
                return c.print(&report);
            }
            let items = report["versions"]
                .as_array()
                .context("Invalid version report")?;
            if items.is_empty() {
                write_line("No CLI versions detected.")?
            }
            for v in items {
                let note = if !check {
                    String::new()
                } else if v["available"] == true {
                    format!(
                        "→ {}  {}",
                        text(&v["latest"]),
                        v["command"]
                            .as_str()
                            .unwrap_or("Use the original installer")
                    )
                } else if v["latest"].is_null() {
                    "Check unavailable".into()
                } else {
                    format!("Latest stable {}", text(&v["latest"]))
                };
                write_line(format!(
                    "{:20} {:15} {}",
                    safe(text(&v["tool"])),
                    safe(text(&v["version"])),
                    safe(&note)
                ))?
            }
            Ok(())
        }
        Reports::Upgrade { harness, yes } => {
            let label = tool(&harness)?.0;
            let data = c.call(Request::Versions {
                harnesses: vec![label.into()],
                check: true,
            })?;
            let v = &data["versions"][0];
            let installed = v["version"]
                .as_str()
                .context("CLI version unavailable")?
                .to_owned();
            let latest = v["latest"]
                .as_str()
                .context("Release check unavailable")?
                .to_owned();
            if v["available"] != true {
                return c.print(v);
            }
            let command = v["command"]
                .as_str()
                .context("Use the original installer for this harness")?;
            confirm(
                &format!(
                    "Upgrade {label} on {} from {installed} to {latest} using {command}?",
                    c.place()
                ),
                yes,
            )?;
            c.print(&c.call(Request::Upgrade {
                tool: label.into(),
                installed,
                latest,
            })?)
        }
    }
}

/// Built-in list prices, shared with the desktop app. Custom rates win.
fn list_price(model: &str) -> Value {
    static PRICES: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let prices = PRICES.get_or_init(|| {
        serde_json::from_str(include_str!("../../ui/usage/model-prices.json")).unwrap_or_default()
    });
    let id = model.trim().to_lowercase();
    let id = id.rsplit('/').next().unwrap_or_default();
    let undated = id
        .rsplit_once('-')
        .filter(|(_, tail)| tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()))
        .map(|(head, _)| head)
        .or_else(|| {
            // ISO-style suffixes such as -2025-08-07.
            let n = id.len();
            (n > 11
                && id.as_bytes()[n - 11] == b'-'
                && id[n - 10..].bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                }))
            .then(|| &id[..n - 11])
        });
    let models = &prices["models"];
    if models[id].is_object() {
        return models[id].clone();
    }
    undated
        .map(|u| models[u].clone())
        .filter(Value::is_object)
        .unwrap_or(Value::Null)
}

#[test]
fn list_prices_match_exact_and_dated_model_ids() {
    let exact = list_price("gpt-5");
    assert!(exact["input"].as_f64().is_some_and(|v| v > 0.));
    assert_eq!(list_price("openai/GPT-5"), exact);
    assert_eq!(list_price("gpt-5-20250807"), exact);
    assert!(list_price("gpt-5-turbo-fake").is_null());
}

#[test]
fn cache_writes_cost_more_than_other_input() {
    let row = json!({"tokens":{"input":4_000_000,"cached":1_000_000,"written":2_000_000,"written_hour":1_000_000,"output":0}});
    let cost = |price: &Value, listed: &Value| {
        let mut total = Totals::default();
        total.add(&row, price, listed);
        assert!(price.is_null() || total.priced == 4_000_000);
        total.cost
    };
    let listed = json!({"input":4,"output":20,"cached":1,"written":5,"written_hour":8});
    // One million each of plain input, reads, short writes and hour-long ones.
    assert_eq!(cost(&listed, &listed), 4. + 1. + 5. + 8.);
    let own = json!({"input":2,"output":10,"cached":1});
    assert_eq!(cost(&own, &listed), 2. + 1. + 2.5 + 4.);
    assert_eq!(cost(&own, &Value::Null), 2. * 3. + 1.);
    assert_eq!(cost(&Value::Null, &Value::Null), 0.);
}
