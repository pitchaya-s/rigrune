//! Named sets of what is deployed in Home. Switching to one is an ordinary
//! reviewed batch, so it has one undo. Projects keep what they have.
use super::Session;
use crate::{
    Catalog, State, Target,
    catalog::{Memberships, renamed},
    deploy::{Action, Ids, batch::Selection},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A collection in one harness.
type Place = (String, String);

#[derive(Clone, Serialize, Deserialize)]
struct Part {
    group: String,
    harness: String,
    /// Resources left out there.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    exclude: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Profiles {
    named: BTreeMap<String, Vec<Part>>,
    /// The ones saved or switched to, latest last, and the review that did it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chosen: Vec<(String, Option<String>)>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub enum Request {
    /// Keep what is deployed in Home now under a name.
    Save {
        name: String,
    },
    Rename {
        from: String,
        to: String,
    },
    Delete {
        name: String,
    },
}

/// Words that `rigrune profile` takes for something else.
const RESERVED: [&str; 5] = ["list", "save", "rename", "delete", "help"];

impl Profiles {
    pub(crate) fn is_empty(&self) -> bool {
        self.named.is_empty()
    }

    pub(crate) fn rename_group(&mut self, from: &str, to: &str) {
        for part in self.named.values_mut().flatten() {
            part.group = renamed(&part.group, from, to);
        }
    }

    pub(crate) fn rekey(&mut self, ids: &Ids) {
        for part in self.named.values_mut().flatten() {
            crate::deploy::renamed_ids(&mut part.exclude, ids);
        }
    }

    /// Forget deployments of collections that are gone.
    pub(crate) fn prune(&mut self, catalog: &Catalog) {
        for parts in self.named.values_mut() {
            parts.retain(|part| catalog.groups.contains(&part.group));
        }
    }

    fn choose(&mut self, name: &str, review: Option<&str>) {
        self.chosen.push((name.into(), review.map(str::to_owned)));
        let extra = self.chosen.len().saturating_sub(20);
        self.chosen.drain(..extra);
    }

    fn find(&self, name: &str) -> Option<&String> {
        self.named
            .keys()
            .find(|known| known.to_lowercase() == name.to_lowercase())
    }

    /// The name to use for `name`, which may be one that exists.
    fn name(&self, name: &str) -> Result<String> {
        let name = name.trim();
        ensure!(
            !name.is_empty()
                && name.chars().count() <= 60
                && !name.starts_with('-')
                && !name.chars().any(char::is_control),
            "Use a name of 1 to 60 characters that doesn't start with a dash"
        );
        ensure!(
            !RESERVED.contains(&name.to_lowercase().as_str()),
            "A profile can't be called {name}, because rigrune profile {name} does something else"
        );
        Ok(self.find(name).cloned().unwrap_or_else(|| name.to_owned()))
    }
}

/// What a deployment leaves out of the collection as it is now.
fn left_out(members: &Memberships, group: &str, exclude: &BTreeSet<String>) -> BTreeSet<String> {
    let known = members.get(group);
    let known = |id: &&String| known.is_some_and(|all| all.contains_key(*id));
    exclude.iter().filter(known).cloned().collect()
}

/// What to change in Home so that it has these deployments. A temporary one
/// ends on its own and stays until then.
fn rows(state: &State, members: &Memberships, parts: &[Part]) -> Vec<Selection> {
    let row = |group: &str, harness: &str, action, exclude| Selection {
        target: Target {
            group: group.into(),
            harness: harness.into(),
            project: None,
        },
        action,
        adopt: false,
        exclude,
        existing: BTreeMap::new(),
    };
    let home = state.assignments.iter();
    let home = home.filter(|a| a.target.project.is_none());
    let mut there = BTreeMap::new();
    for a in home {
        there.insert((&a.target.group, &a.target.harness), a);
    }
    let mut rows = vec![];
    for (&(group, harness), assignment) in &there {
        let wanted = parts
            .iter()
            .any(|p| p.group == *group && p.harness == *harness);
        if !wanted && assignment.expires.is_none() {
            rows.push(row(group, harness, Action::Disable, None));
        }
    }
    for part in parts {
        let exclude = left_out(members, &part.group, &part.exclude);
        let action = match there.get(&(&part.group, &part.harness)) {
            None => Action::Enable,
            Some(a) if a.expires.is_some() => continue,
            Some(a) => {
                let now = a.exclusions(&state.catalog);
                if left_out(members, &part.group, &now) == exclude {
                    continue;
                }
                Action::Refresh
            }
        };
        rows.push(row(&part.group, &part.harness, action, Some(exclude)));
    }
    rows
}

fn deployed(state: &State) -> Vec<Part> {
    let lasting = state.assignments.iter();
    let lasting = lasting.filter(|a| a.target.project.is_none() && a.expires.is_none());
    lasting
        .map(|a| Part {
            group: a.target.group.clone(),
            harness: a.target.harness.clone(),
            exclude: a.exclusions(&state.catalog),
        })
        .collect()
}

fn places(parts: impl Iterator<Item = Place>) -> BTreeSet<Place> {
    parts.collect()
}

/// Whether Home has exactly these deployments.
fn current(state: &State, members: &Memberships, parts: &[Part]) -> bool {
    let named = |p: &Part| (p.group.clone(), p.harness.clone());
    places(deployed(state).iter().map(named)) == places(parts.iter().map(named))
        && rows(state, members, parts).is_empty()
}

/// Every profile, with what switching to it would change.
pub(super) fn list(state: &State, members: &Memberships) -> Value {
    let named = &state.profiles.named;
    let on = |parts: &Vec<Part>| current(state, members, parts);
    let any = named.values().any(on);
    let undone = |id: &String| state.journal.outcome(id)["status"] == "Restored";
    let mut chosen = state.profiles.chosen.iter().rev();
    let last = chosen.find(|(_, review)| !review.as_ref().is_some_and(undone));
    let mut sorted = named.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|(name, _)| name.to_lowercase());
    let list = sorted.into_iter().map(|(name, parts)| {
        json!({
            "name": name,
            "current": on(parts),
            // Chosen last, but something else was deployed or removed since.
            "changed": !any && last.is_some_and(|(chosen, _)| chosen == name),
            "deployments": parts,
            "rows": rows(state, members, parts),
        })
    });
    list.collect::<Vec<_>>().into()
}

/// The profile that these rows switch to, if they do exactly that.
pub(super) fn switching(
    state: &State,
    members: &Memberships,
    chosen: &[Selection],
) -> Option<String> {
    let key = |row: &Selection| (row.target.group.clone(), row.target.harness.clone());
    let sorted = |rows: &[Selection]| {
        let rows = rows.iter().map(|r| (key(r), r.action as u8));
        rows.collect::<BTreeSet<_>>()
    };
    if chosen.iter().any(|row| row.target.project.is_some()) {
        return None;
    }
    let mut found = state.profiles.named.iter().filter(|(_, parts)| {
        let rows = rows(state, members, parts);
        !rows.is_empty() && sorted(&rows) == sorted(chosen)
    });
    // With two that are the same, either name could be meant.
    let (name, _) = found.next().filter(|_| found.next().is_none())?;
    Some(name.clone())
}

impl Session<'_> {
    pub(super) fn profile(&mut self, request: Request) -> Result<()> {
        let state = &mut self.store.state;
        let unknown = |name: &str| format!("There is no profile called {name}");
        match request {
            Request::Save { name } => {
                let name = state.profiles.name(&name)?;
                let parts = deployed(state);
                state.profiles.choose(&name, None);
                state.profiles.named.insert(name, parts);
            }
            Request::Rename { from, to } => {
                let profiles = &mut state.profiles;
                let from = profiles
                    .find(&from)
                    .with_context(|| unknown(&from))?
                    .clone();
                let known = profiles.name(&to)?;
                ensure!(
                    known == from || !profiles.named.contains_key(&known),
                    "A profile named {known} already exists"
                );
                let to = to.trim().to_owned();
                let parts = profiles.named.remove(&from).unwrap_or_default();
                profiles.named.insert(to.clone(), parts);
                for (name, _) in &mut profiles.chosen {
                    if *name == from {
                        name.clone_from(&to);
                    }
                }
            }
            Request::Delete { name } => {
                let profiles = &mut state.profiles;
                let name = profiles
                    .find(&name)
                    .with_context(|| unknown(&name))?
                    .clone();
                profiles.named.remove(&name);
                profiles.chosen.retain(|(chosen, _)| *chosen != name);
            }
        }
        Ok(())
    }

    /// Remember the profile that a review switches to.
    pub(super) fn chose(&mut self, name: &str, review: &str) {
        self.store.state.profiles.choose(name, Some(review));
    }
}
