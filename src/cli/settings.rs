use super::{client::*, *};
use crate::library::accounts::TOOLS;
use anyhow::{Context, bail, ensure};
use serde_json::json;

#[derive(Subcommand)]
pub(super) enum DeviceCommand {
    /// Show and change settings, which the app shares
    #[command(args_conflicts_with_subcommands = true)]
    Settings {
        #[command(subcommand)]
        action: Option<Preference>,
    },
    /// List harnesses and their short names
    Harnesses,
    /// Show, hide or order harnesses, or list their models
    #[command(subcommand)]
    Harness(Harness),
    /// Set a monthly limit and the prices of models
    #[command(subcommand)]
    Budget(Budget),
    /// List machines you can manage from here
    Machines,
    /// Add, update or forget a machine
    #[command(subcommand)]
    Machine(Machine),
    /// Let another computer manage this one
    ///
    /// Prints a code to use once on the other computer.
    Pair {
        /// The address the other computer should use, if not the one shown
        #[arg(long)]
        address: Option<String>,
        /// The SSH server's port, if not the one shown
        #[arg(long)]
        port: Option<u16>,
        /// The SSH server's public host key, if it isn't in /etc/ssh
        #[arg(long, value_name = "FILE")]
        host_key: Option<std::path::PathBuf>,
        /// List computers paired with this one
        #[arg(long, conflicts_with_all = ["address", "port", "host_key", "revoke"])]
        list: bool,
        /// Stop a paired computer from connecting
        #[arg(long, value_name = "ID")]
        revoke: Option<String>,
    },
}
#[derive(Subcommand)]
pub(super) enum Preference {
    /// Show every setting
    List,
    /// Show one setting
    Get {
        #[arg(value_name = "SETTING")]
        key: String,
    },
    /// Change a setting, such as `theme dark` or `secrets:hide off`
    Set {
        #[arg(value_name = "SETTING")]
        key: String,
        value: String,
    },
    /// Go back to the default
    Reset {
        #[arg(value_name = "SETTING")]
        key: String,
    },
}
#[derive(Subcommand)]
pub(super) enum Harness {
    /// Show a harness and deploy to it
    Enable { harness: String },
    /// Hide a harness
    Disable { harness: String },
    /// Put harnesses in this order. The rest follow
    Order {
        #[arg(required = true, value_delimiter = ',')]
        harnesses: Vec<String>,
    },
    /// List the models that a harness offers
    Models { harness: String },
}
#[derive(Subcommand)]
pub(super) enum Budget {
    /// Show the limit and prices
    Show,
    /// Set a monthly limit in dollars. Zero turns it off
    Set {
        amount: f64,
        #[arg(long)]
        threshold: Option<f64>,
    },
    /// Set a model's price in dollars for a million tokens
    Price {
        model: String,
        #[arg(long)]
        input: f64,
        #[arg(long)]
        output: f64,
        #[arg(long, default_value_t = 0.)]
        cached: f64,
    },
    /// Go back to the list price of a model
    Unprice { model: String },
}
#[derive(Subcommand)]
pub(super) enum Machine {
    /// List machines
    List,
    /// Add a machine you can sign in to with SSH, such as dev@build-server:2222
    Add {
        address: String,
        /// What to call the machine. Defaults to its host name
        #[arg(long)]
        name: Option<String>,
        /// Trust the host key with this fingerprint without asking
        #[arg(long, value_name = "SHA256:…")]
        fingerprint: Option<String>,
        /// Install or update RigRune there with Cargo when needed
        #[arg(long)]
        install: bool,
    },
    /// Add a machine with the code `rigrune pair` printed on it
    Pair {
        code: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Install the RigRune version of this computer on a machine added by address,
    /// with Cargo
    Update { alias: String },
    /// Forget a machine. Nothing changes on it, apart from ending its pairing
    Remove { alias: String },
    /// Connect, and show its version and what is deployed
    Status { alias: String },
    /// Save a read-only resource and deployment summary
    Cache { alias: String },
    /// Display the last saved summary without connecting
    Offline { alias: String },
    /// Forget a cached summary
    Clear { alias: String },
    /// List operations awaiting an outcome check
    Pending { alias: String },
}

pub(super) fn run(c: &Client, cmd: DeviceCommand) -> Result<()> {
    if let DeviceCommand::Harness(Harness::Models { harness }) = &cmd {
        let harness = tool(harness)?.0.to_owned();
        let found = c.call(crate::Request::Models { harness })?;
        if !c.words() {
            return c.print(&found);
        }
        let models = found["models"].as_array().into_iter().flatten();
        let models = models.map(|one| [text(&one["id"]).to_owned(), text(&one["name"]).to_owned()]);
        return super::deploy::columns(&models.collect::<Vec<_>>());
    }
    ensure!(
        c.host.is_none(),
        "Settings belong to this device. Omit --ssh."
    );
    let prefs = preferences()?;
    let display = match cmd {
        DeviceCommand::Settings { action } => match action.unwrap_or(Preference::List) {
            Preference::List if c.words() => return preferences::list(&prefs),
            Preference::List => prefs,
            Preference::Get { key } => {
                let value = &prefs[&key];
                ensure!(
                    !c.words() || !value.is_null() || preferences::keys().any(|(k, _)| k == key),
                    "No setting is called {key}. Run rigrune settings to see them."
                );
                return c.say(value, || preferences::describe(&key, value));
            }
            Preference::Set { key, value } => {
                let (key, value) = preferences::change(&key, &value)?;
                return c.say(&json!({&key: value}), || {
                    preferences::describe(&key, &value)
                });
            }
            Preference::Reset { key } => {
                set(&key, Value::Null)?;
                return c.say(&json!({"reset": key}), || {
                    preferences::describe(&key, &Value::Null)
                });
            }
        },
        DeviceCommand::Harnesses | DeviceCommand::Harness(_) => {
            let key = "deploy:hidden-harnesses";
            if let DeviceCommand::Harness(op) = cmd {
                match op {
                    Harness::Order { harnesses } => {
                        let order = enabled(&harnesses, &prefs)?;
                        ensure!(
                            order.iter().collect::<BTreeSet<_>>().len() == order.len(),
                            "Duplicate harness"
                        );
                        set("harness:order", json!(order))?;
                    }
                    Harness::Enable { ref harness } | Harness::Disable { ref harness } => {
                        let label = json!(tool(harness)?.0);
                        let mut hidden = prefs[key].as_array().cloned().unwrap_or_default();
                        hidden.retain(|v| *v != label);
                        if matches!(op, Harness::Disable { .. }) {
                            hidden.push(label)
                        }
                        ensure!(
                            TOOLS.iter().any(|(s, _)| !hidden.contains(&json!(s))),
                            "Keep at least one harness enabled"
                        );
                        set(key, json!(hidden))?;
                    }
                    // Done above, on any machine.
                    Harness::Models { .. } => {}
                }
            }
            let visible = enabled(&[], &preferences()?)?;
            let mut items = TOOLS.to_vec();
            items.sort_by_key(|(l, _)| visible.iter().position(|v| v == l).unwrap_or(usize::MAX));
            if !c.json {
                for (label, bin) in items {
                    write_line(format!(
                        "{label:20} {bin:16} {}",
                        if visible.iter().any(|v| v == label) {
                            "enabled"
                        } else {
                            "hidden"
                        }
                    ))?
                }
                return Ok(());
            }
            json!(items.into_iter().map(|(label,bin)|json!({"name":label,"cli":bin,"enabled":visible.iter().any(|v|v==label)})).collect::<Vec<_>>())
        }
        DeviceCommand::Budget(op) => {
            let mut prices = prefs.get("usage:prices").cloned().unwrap_or(json!({}));
            match op {
                Budget::Show => {}
                Budget::Set { amount, threshold } => {
                    ensure!(
                        amount.is_finite() && threshold.is_none_or(f64::is_finite),
                        "Use finite prices"
                    );
                    let mut changes =
                        serde_json::Map::from_iter([("usage:budget".into(), json!(amount))]);
                    if let Some(v) = threshold {
                        changes.insert("usage:threshold".into(), json!(v));
                    }
                    Library::local()?.preferences(Some(changes))?;
                }
                Budget::Price {
                    model,
                    input,
                    output,
                    cached,
                } => {
                    prices[model] = json!({"input":input,"output":output,"cached":cached});
                    set("usage:prices", prices.clone())?;
                }
                Budget::Unprice { model } => {
                    prices
                        .as_object_mut()
                        .context("Invalid price list")?
                        .remove(&model);
                    set("usage:prices", prices.clone())?;
                }
            }
            let saved = preferences()?;
            if c.words() {
                let amount = saved["usage:budget"].as_f64().unwrap_or(0.);
                let threshold = saved["usage:threshold"].as_f64().unwrap_or(80.);
                write_line(if amount > 0. {
                    format!("Alert at {threshold}% of ${amount} a month.")
                } else {
                    "No monthly limit.".into()
                })?;
                for (model, price) in prices.as_object().into_iter().flatten() {
                    let price = |field: &str| price[field].as_f64().unwrap_or(0.);
                    write_line(format!(
                        "{}  ${} in, ${} out and ${} cached for a million tokens",
                        safe(model),
                        price("input"),
                        price("output"),
                        price("cached")
                    ))?;
                }
                return Ok(());
            }
            json!({"budget":saved["usage:budget"].as_f64().unwrap_or(0.),"threshold":saved["usage:threshold"].as_f64().unwrap_or(80.),"prices":prices})
        }
        DeviceCommand::Machines | DeviceCommand::Machine(_) => {
            let mut machines = prefs["machines"].as_array().cloned().unwrap_or_default();
            if let DeviceCommand::Machine(op) = cmd {
                match op {
                    Machine::List => {}
                    Machine::Add {
                        address,
                        name,
                        fingerprint,
                        install,
                    } => return add(c, &address, name.as_deref(), fingerprint, install),
                    Machine::Pair { code, name } => {
                        return c.print(&machines::pair(&code, name.as_deref())?);
                    }
                    Machine::Update { alias } => {
                        ensure!(
                            machines.iter().any(|m| m["alias"] == alias),
                            "No machine is called {alias}. Run rigrune machines to see them."
                        );
                        return c.print(&machines::install(&alias, None)?);
                    }
                    Machine::Remove { alias } => {
                        ensure!(
                            machines.iter().any(|m| m["alias"] == alias),
                            "No machine is called {alias}. Run rigrune machines to see them."
                        );
                        let id = Client::new(Some(alias.clone()), None, c.json)?.key();
                        for key in prefs.as_object().unwrap().keys() {
                            if key == &format!("offline:{id}")
                                || key.starts_with(&format!("pending:{id}:"))
                                || key
                                    .strip_prefix("baseline:")
                                    .is_some_and(|pair| pair.split('|').any(|v| v == id))
                            {
                                set(key, Value::Null)?;
                            }
                        }
                        let identity = machines
                            .iter()
                            .find(|m| m["alias"] == alias)
                            .map(|m| text(&m["identity"]).to_owned());
                        machines.retain(|m| m["alias"] != alias);
                        set("machines", json!(machines))?;
                        if machines::forget(&alias, identity)?["revoked"] == false {
                            eprintln!(
                                "Couldn't reach {alias} to end the pairing. Run rigrune pair --list there and revoke this computer."
                            );
                        }
                    }
                    Machine::Offline { ref alias }
                    | Machine::Clear { ref alias }
                    | Machine::Cache { ref alias }
                    | Machine::Pending { ref alias } => {
                        let machine =
                            Client::new((alias != "local").then(|| alias.clone()), None, c.json)?;
                        ensure!(
                            machine.host.is_none() || machine.identity.is_some(),
                            "No machine is called {alias}. Run rigrune machines to see them."
                        );
                        let id = machine.key();
                        let key = format!("offline:{id}");
                        if matches!(op, Machine::Pending { .. }) {
                            return c.print(&json!(
                                prefs
                                    .as_object()
                                    .unwrap()
                                    .iter()
                                    .filter(|(k, _)| k.starts_with(&format!("pending:{id}:")))
                                    .map(|(_, v)| v)
                                    .collect::<Vec<_>>()
                            ));
                        }
                        if matches!(op, Machine::Offline { .. }) {
                            return c.print(prefs.get(&key).context("No saved summary")?);
                        }
                        if matches!(op, Machine::Clear { .. }) {
                            set(&key, Value::Null)?;
                            return c.print(&json!({"cleared":alias}));
                        }
                        let scan = machine.call(Request::Scan)?;
                        let items = scan["inventory"]["items"]
                            .as_array()
                            .context("No inventory")?;
                        let summary = json!({
                            "time":time::OffsetDateTime::now_utc().unix_timestamp()*1000,
                            "resources":items.iter().map(|r|format!("{} · {}",text(&r["name"]),text(&r["kind"]))).collect::<Vec<_>>(),
                            "readers":items.iter().map(|r|&r["readers"]).collect::<Vec<_>>(),
                            "active":scan["assignments"].as_array().context("No assignments")?.iter().map(|a|&a["target"]).collect::<Vec<_>>()
                        });
                        set(&key, summary.clone())?;
                        return c.print(&summary);
                    }
                    Machine::Status { alias } => {
                        let scan =
                            Client::new(Some(alias.clone()), None, c.json)?.call(Request::Scan)?;
                        return c.print(&json!({"alias":alias,"identity":scan["identity"],"version":scan["version"],"resources":scan["inventory"]["items"].as_array().map(Vec::len),"warnings":scan["inventory"]["warnings"],"assignments":scan["assignments"]}));
                    }
                }
            }
            let list = machines.iter().map(|m| {
                let mut m = m.clone();
                m["connection"] = json!(machines::kind(text(&m["alias"])));
                m
            });
            let list = list.collect::<Vec<_>>();
            if c.words() {
                if list.is_empty() {
                    return write_line(
                        "No machines yet. Add one with rigrune machine add USER@HOST",
                    );
                }
                let table = list.iter().map(|m| {
                    [
                        text(&m["alias"]).to_owned(),
                        text(&m["connection"]).to_owned(),
                    ]
                });
                return super::deploy::columns(&table.collect::<Vec<_>>());
            }
            json!(list)
        }
        DeviceCommand::Pair {
            address,
            port,
            host_key,
            list,
            revoke,
        } => {
            let library = Library::local()?;
            if list {
                let paired = pairing::list(&library)?;
                if !c.words() {
                    return c.print(&paired);
                }
                let paired = paired.as_array().into_iter().flatten().map(|p| {
                    let since = p["since"].as_i64().unwrap_or(0);
                    let since = time::OffsetDateTime::from_unix_timestamp(since);
                    [
                        text(&p["name"]).to_owned(),
                        text(&p["state"]).to_owned(),
                        since.map_or(String::new(), |t| format!("since {}", t.date())),
                        text(&p["id"]).to_owned(),
                    ]
                });
                let paired = paired.collect::<Vec<_>>();
                if paired.is_empty() {
                    return write_line(
                        "No other computer manages this one. Pair one with rigrune pair",
                    );
                }
                super::deploy::columns(&paired)?;
                return write_line("\nEnd a pairing with rigrune pair --revoke ID");
            } else if let Some(id) = revoke {
                pairing::revoke(&library, &id)?;
                json!({"revoked":id})
            } else {
                let code = pairing::create(&library, address, port, host_key)?;
                if c.json {
                    return c.print(&code);
                }
                return write_line(format!(
                    "Pairing code for {}. It works once, within {} minutes.\n\n{}\n\nOn the other computer, open RigRune, choose Add machine, then Pairing code, and paste it. Or run:\n\nrigrune machine pair {}",
                    code["address"].as_str().unwrap_or_default(),
                    code["expires"],
                    code["code"].as_str().unwrap_or_default(),
                    code["code"].as_str().unwrap_or_default(),
                ));
            }
        }
    };
    c.print(&display)
}

/// Check an address, confirm a new host key and RigRune's version, then add
/// the machine.
fn add(
    c: &Client,
    address: &str,
    name: Option<&str>,
    fingerprint: Option<String>,
    install: bool,
) -> Result<()> {
    let check = machines::probe(address, name)?;
    let alias = text(&check["alias"]).to_owned();
    let added = confirm(c, &check, fingerprint, install);
    if added.is_err() {
        // Keep nothing for a machine that wasn't added.
        let _ = machines::forget(&alias, None);
    }
    added
}

fn confirm(c: &Client, check: &Value, fingerprint: Option<String>, install: bool) -> Result<()> {
    use std::io::{BufRead, IsTerminal};
    let alias = text(&check["alias"]).to_owned();
    let seen = check["fingerprint"].as_str();
    if let Some(seen) = seen
        && fingerprint.as_deref() != Some(seen)
    {
        let kind = text(&check["keyType"]);
        ensure!(
            fingerprint.is_none() && std::io::stdin().is_terminal(),
            "{alias} has an unfamiliar {kind} host key {seen}. If it's the right one, run again with --fingerprint {seen}"
        );
        eprint!(
            "First connection to {}. Its {kind} host key is\n  {seen}\nTrust it? [y/N] ",
            text(&check["address"])
        );
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        ensure!(
            answer.trim().eq_ignore_ascii_case("y"),
            "Not connected to {alias}"
        );
    }
    let current = text(&check["current"]);
    let version = check["version"].as_str();
    if version.is_none_or(|v| v != current) {
        if check["newer"] == true {
            eprintln!(
                "{alias} runs RigRune {} and this computer runs {current}. Run rigrune self-update if they can't work together.",
                version.unwrap_or_default()
            );
        } else if install {
            machines::install(&alias, seen)?;
        } else if let Some(version) = version {
            eprintln!(
                "{alias} runs RigRune {version} and this computer runs {current}. Run rigrune machine update {alias} if they can't work together."
            );
        } else {
            bail!(
                "RigRune isn't installed on {alias}. Install it there, or run again with --install to run: {}",
                text(&check["install"])
            );
        }
    }
    c.print(&machines::connect(&alias, seen)?)
}
