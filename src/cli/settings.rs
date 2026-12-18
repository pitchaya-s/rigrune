use super::{client::*, *};
use crate::library::accounts::TOOLS;
use anyhow::{Context, ensure};
use serde_json::json;

#[derive(Subcommand)]
pub(super) enum DeviceCommand {
    /// Device preferences shared with the GUI
    #[command(subcommand)]
    Settings(Preference),
    /// List harness aliases and visibility
    Harnesses,
    /// Enable, hide or order harnesses
    #[command(subcommand)]
    Harness(Harness),
    /// Configure the monthly spend limit, alert threshold and per-million prices
    #[command(subcommand)]
    Budget(Budget),
    /// List trusted SSH machines
    Machines,
    /// Inspect and remember an SSH alias or forget its saved identity
    #[command(subcommand)]
    Machine(Machine),
}
#[derive(Subcommand)]
pub(super) enum Preference {
    List,
    Get {
        key: String,
    },
    /// A JSON value or plain string
    Set {
        key: String,
        value: String,
    },
    Reset {
        key: String,
    },
}
#[derive(Subcommand)]
pub(super) enum Harness {
    Enable {
        harness: String,
    },
    Disable {
        harness: String,
    },
    /// Unlisted harnesses follow in default order
    Order {
        #[arg(required = true, value_delimiter = ',')]
        harnesses: Vec<String>,
    },
}
#[derive(Subcommand)]
pub(super) enum Budget {
    Show,
    /// Set monthly USD limit. Zero disables it
    Set {
        amount: f64,
        #[arg(long)]
        threshold: Option<f64>,
    },
    /// Set per-million prices for a model in USD
    Price {
        model: String,
        #[arg(long)]
        input: f64,
        #[arg(long)]
        output: f64,
        #[arg(long, default_value_t = 0.)]
        cached: f64,
    },
    Unprice {
        model: String,
    },
}
#[derive(Subcommand)]
pub(super) enum Machine {
    List,
    Add {
        alias: String,
    },
    Remove {
        alias: String,
    },
    Status {
        alias: String,
    },
    /// Save a read-only resource and deployment summary
    Cache {
        alias: String,
    },
    /// Display the last saved summary without connecting
    Offline {
        alias: String,
    },
    /// Forget a cached summary
    Clear {
        alias: String,
    },
    /// List operations awaiting an outcome check
    Pending {
        alias: String,
    },
}

pub(super) fn run(c: &Client, cmd: DeviceCommand) -> Result<()> {
    ensure!(
        c.host.is_none(),
        "Settings belong to this device. Omit --ssh."
    );
    let prefs = preferences()?;
    let display = match cmd {
        DeviceCommand::Settings(action) => match action {
            Preference::List => prefs,
            Preference::Get { key } => prefs[&key].clone(),
            Preference::Set { key, value } => {
                let v = serde_json::from_str(&value).unwrap_or(Value::String(value));
                set(&key, v.clone())?;
                json!({key:v})
            }
            Preference::Reset { key } => {
                set(&key, Value::Null)?;
                json!({"reset":key})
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
                }
            }
            let visible = enabled(&[], &preferences()?)?;
            let mut items = TOOLS.to_vec();
            items.sort_by_key(|(l, _)| visible.iter().position(|v| v == l).unwrap_or(usize::MAX));
            if !c.json {
                for (label, bin) in items {
                    write_line(format!(
                        "{label:20} {bin:16} {:8} {}",
                        if visible.iter().any(|v| v == label) {
                            "enabled"
                        } else {
                            "hidden"
                        },
                        crate::inventory::harnesses::support(label)
                    ))?
                }
                return Ok(());
            }
            json!(items.into_iter().map(|(label,bin)|json!({"name":label,"cli":bin,"enabled":visible.iter().any(|v|v==label),"support":crate::inventory::harnesses::support(label)})).collect::<Vec<_>>())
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
            json!({"budget":saved["usage:budget"].as_f64().unwrap_or(0.),"threshold":saved["usage:threshold"].as_f64().unwrap_or(80.),"prices":prices})
        }
        DeviceCommand::Machines | DeviceCommand::Machine(_) => {
            let mut machines = prefs["machines"].as_array().cloned().unwrap_or_default();
            if let DeviceCommand::Machine(op) = cmd {
                match op {
                    Machine::List => {}
                    Machine::Add { alias } => {
                        ensure!(
                            !machines.iter().any(|m| m["alias"] == alias),
                            "Machine already registered"
                        );
                        let scan = remote::send(&alias, None, Request::Scan)?;
                        machines.push(json!({"alias":alias,"identity":scan["identity"]}));
                        set("machines", json!(machines))?;
                    }
                    Machine::Remove { alias } => {
                        ensure!(
                            machines.iter().any(|m| m["alias"] == alias),
                            "Unknown machine"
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
                        machines.retain(|m| m["alias"] != alias);
                        set("machines", json!(machines))?;
                    }
                    Machine::Offline { ref alias }
                    | Machine::Clear { ref alias }
                    | Machine::Cache { ref alias }
                    | Machine::Pending { ref alias } => {
                        let machine =
                            Client::new((alias != "local").then(|| alias.clone()), None, c.json)?;
                        ensure!(
                            machine.host.is_none() || machine.identity.is_some(),
                            "Unknown machine"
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
            json!(machines)
        }
    };
    c.print(&display)
}
