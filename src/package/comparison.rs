//! Compare the libraries of two machines by content.
use crate::{
    Catalog,
    inventory::{Inventory, Resource},
    package::Package,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const KINDS: [&str; 5] = ["Skill", "MCP", "Agent", "Command", "Hook"];

/// Portable content fingerprints. No commands or document contents are
/// returned. `problems` says why a resource can't be copied.
pub fn digests(inv: &Inventory, catalog: &Catalog) -> Value {
    let shared = |item: &&Resource| KINDS.contains(&item.kind) && item.scope != "Paused";
    let items = inv.items.iter().filter(shared).collect::<Vec<_>>();
    let found = crate::system::each(&items, |item| {
        let one = Inventory::single((*item).clone());
        let mut pack = Package::export(&BTreeSet::from([item.id.clone()]), &one, catalog)?;
        // Tags and assignments stay local. Compare only transferable payloads.
        pack.tags.clear();
        pack.check()
    });
    let mut digests = BTreeMap::new();
    let mut problems = BTreeMap::new();
    for (item, digest) in items.into_iter().zip(found) {
        if let Err(problem) = &digest {
            // The row already names the resource and offers what to do.
            let reason = problem.root_cause().to_string();
            let named = format!("Cannot share {}. ", item.name);
            let reason = reason.strip_prefix(&named).unwrap_or(&reason);
            let reason = reason.split_once(". ").map_or(reason, |(first, _)| first);
            problems.insert(&item.id, reason.to_owned());
        }
        digests.insert(&item.id, digest.ok());
    }
    json!({ "digests": digests, "problems": problems })
}

/// One machine's resources and their digests. A resource without a digest
/// can't be read or copied.
#[derive(Serialize, Deserialize)]
pub(crate) struct Side {
    pub home: PathBuf,
    pub items: Vec<Entry>,
    pub digests: BTreeMap<String, Option<String>>,
    /// Missing from versions that only knew skills and MCP servers.
    pub problems: Option<BTreeMap<String, String>>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Entry {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
}

/// A resource on either machine, or the same one on both. Several IDs on one
/// side are copies with the same content.
#[derive(Serialize)]
pub(crate) struct Row {
    pub key: String,
    pub kind: String,
    pub name: String,
    pub state: &'static str,
    pub left: Vec<String>,
    pub right: Vec<String>,
    /// The content both have, to tell later which side changed.
    pub shared: Option<String>,
}

type Copies<'a> = Vec<(&'a Entry, String, Option<&'a String>)>;

impl Side {
    fn by_name(&self) -> BTreeMap<(&str, &str), Copies<'_>> {
        let mut found = BTreeMap::<_, Copies>::new();
        for item in &self.items {
            if let Some(digest) = self.digests.get(&item.id) {
                let place = item.path.strip_prefix(&self.home).unwrap_or(&item.path);
                found
                    .entry((item.kind.as_str(), item.name.as_str()))
                    .or_default()
                    .push((item, place.to_string_lossy().into(), digest.as_ref()));
            }
        }
        found
    }
}

/// Match resources by name. Several with one name are matched by place first,
/// then by content. `base` holds what both sides had when they last matched.
pub(crate) fn differences(left: &Side, right: &Side, base: &BTreeMap<String, String>) -> Vec<Row> {
    let (mut a, mut b) = (left.by_name(), right.by_name());
    if left.problems.is_none() || right.problems.is_none() {
        for side in [&mut a, &mut b] {
            side.retain(|(kind, _), _| matches!(*kind, "Skill" | "MCP"));
        }
    }

    let names = a.keys().chain(b.keys()).collect::<BTreeSet<_>>();
    let mut rows = vec![];
    for name in names {
        let (mut l, mut r) = (
            a.get(name).cloned().unwrap_or_default(),
            b.get(name).cloned().unwrap_or_default(),
        );
        let mut pairs: Vec<(Copies, Copies)> = vec![];
        l.retain(|x| match r.iter().position(|y| y.1 == x.1) {
            Some(i) => {
                pairs.push((vec![x.clone()], vec![r.remove(i)]));
                false
            }
            None => true,
        });
        let (mut l, mut r) = (grouped(l), grouped(r));
        l.retain(
            |x| match r.iter().position(|y| x[0].2.is_some() && y[0].2 == x[0].2) {
                Some(i) => {
                    pairs.push((x.clone(), r.remove(i)));
                    false
                }
                None => true,
            },
        );
        // Another copy of what the other side already has adds nothing.
        l.retain(|x| {
            !pairs
                .iter()
                .any(|(_, y)| x[0].2.is_some() && y[0].2 == x[0].2)
        });
        r.retain(|y| {
            !pairs
                .iter()
                .any(|(x, _)| y[0].2.is_some() && y[0].2 == x[0].2)
        });
        if l.len() == 1 && r.len() == 1 {
            pairs.push((l.remove(0), r.remove(0)));
        }
        pairs.extend(l.into_iter().map(|x| (x, vec![])));
        pairs.extend(r.into_iter().map(|y| (vec![], y)));
        let alone = pairs.len() == 1;
        for (x, y) in pairs {
            let (kind, name) = (name.0.to_owned(), name.1.to_owned());
            let key = if alone {
                format!("{kind} · {name}")
            } else {
                format!("{kind} · {name} · {}", x.first().or(y.first()).unwrap().1)
            };
            let digest = |side: &Copies| side.first().and_then(|copy| copy.2.cloned());
            let (one, other) = (digest(&x), digest(&y));
            let origin = base.get(&key);
            let state = if x.is_empty() {
                "Right only"
            } else if y.is_empty() {
                "Left only"
            } else if one.is_none() || other.is_none() {
                "Unavailable"
            } else if one == other {
                "In sync"
            } else if origin.is_none() {
                "Different"
            } else if origin == one.as_ref() {
                "Right changed"
            } else if origin == other.as_ref() {
                "Left changed"
            } else {
                "Conflict"
            };
            let ids = |side: Copies| side.iter().map(|copy| copy.0.id.clone()).collect();
            rows.push(Row {
                key,
                kind,
                name,
                state,
                shared: one.filter(|_| state == "In sync"),
                left: ids(x),
                right: ids(y),
            });
        }
    }
    rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.key.clone()));
    rows
}

/// Copies with the same content count as one.
fn grouped(copies: Copies<'_>) -> Vec<Copies<'_>> {
    let mut groups: Vec<Copies> = vec![];
    for copy in copies {
        match groups
            .iter_mut()
            .find(|group| copy.2.is_some() && group[0].2 == copy.2)
        {
            Some(group) => group.push(copy),
            None => groups.push(vec![copy]),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// `place=digest` for each copy of one skill. `!` has no digest.
    fn side(copies: &[&str]) -> Side {
        let home = Path::new("/home/me");
        let copies = copies.iter().map(|c| c.split_once('=').unwrap());
        Side {
            home: home.into(),
            problems: Some(BTreeMap::new()),
            items: copies
                .clone()
                .map(|(place, _)| Entry {
                    id: place.into(),
                    kind: "Skill".into(),
                    name: "alpha".into(),
                    path: home.join(place),
                })
                .collect(),
            digests: copies
                .map(|(place, digest)| (place.into(), Some(digest.to_owned()).filter(|d| d != "!")))
                .collect(),
        }
    }

    fn states(left: &[&str], right: &[&str], base: &str) -> Vec<&'static str> {
        let base = [("Skill · alpha".to_owned(), base.to_owned())].into();
        differences(&side(left), &side(right), &base)
            .iter()
            .map(|row| row.state)
            .collect()
    }

    #[test]
    fn matches_copies_by_place_then_content() {
        for (left, right, base, expected) in [
            (&["a=1"][..], &["a=1"][..], "", &["In sync"][..]),
            (&["a=2"], &["a=1"], "1", &["Left changed"]),
            (&["a=1"], &["a=2"], "1", &["Right changed"]),
            (&["a=2"], &["a=3"], "1", &["Conflict"]),
            (&["a=2"], &["b=3"], "1", &["Conflict"]),
            (&["a=1"], &[], "1", &["Left only"]),
            (&[], &["a=1"], "1", &["Right only"]),
            (&["a=!"], &["a=1"], "1", &["Unavailable"]),
            (&["a=!"], &[], "1", &["Left only"]),
            // Equal copies are one resource, wherever they are kept.
            (&["a=1", "b=1"], &["c=1"], "", &["In sync"]),
            (&["a=1", "b=1"], &["a=1"], "", &["In sync"]),
            (
                &["a=1", "b=2"],
                &["b=2", "a=1"],
                "",
                &["In sync", "In sync"],
            ),
            (&["a=1", "b=2"], &["a=1"], "", &["In sync", "Left only"]),
            (
                &["a=1", "b=2"],
                &["a=1", "b=3"],
                "",
                &["In sync", "Different"],
            ),
        ] {
            assert_eq!(states(left, right, base), expected, "{left:?} {right:?}");
        }
    }
}
