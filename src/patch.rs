//! What changed between two JSON values, so that nobody has to send the rest.
//!
//! A patch is one of
//!
//! - `{"=": value}`: this value instead.
//! - `{"+": {key: patch}, "-": [key]}`: the same object, with these fields
//!   changed and those gone.
//! - `{"*": [part]}`: a list made of parts of the old one. `[at, count]` keeps
//!   items, `[at, patch]` changes one, and `{"=": [value]}` adds new ones.
//!
//! `ui/lib/patch.ts` does the same in the app.
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

/// The change from one value to the other, if there is any.
pub(crate) fn diff(old: &Value, new: &Value) -> Option<Value> {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let changed = new.iter().filter_map(|(key, new)| {
                let patch = match old.get(key) {
                    Some(old) => diff(old, new)?,
                    None => json!({"=": new}),
                };
                Some((key.clone(), patch))
            });
            let gone = old.keys().filter(|key| !new.contains_key(*key));
            object(changed.collect(), gone.collect())
        }
        (Value::Array(old), Value::Array(new)) => list(old, new),
        _ => (old != new).then(|| json!({"=": new})),
    }
}

/// The same for maps that aren't JSON yet, when most of what they hold stays.
pub(crate) fn fields<T: PartialEq + Serialize>(
    old: &BTreeMap<String, T>,
    new: &BTreeMap<String, T>,
) -> Result<Option<Value>> {
    let mut changed = Map::new();
    for (key, new) in new {
        let patch = match old.get(key) {
            Some(old) if old == new => None,
            Some(old) => diff(&serde_json::to_value(old)?, &serde_json::to_value(new)?),
            None => Some(json!({"=": new})),
        };
        changed.extend(patch.map(|patch| (key.clone(), patch)));
    }
    let gone = old.keys().filter(|key| !new.contains_key(*key));
    Ok(object(changed, gone.collect()))
}

fn object(changed: Map<String, Value>, gone: Vec<&String>) -> Option<Value> {
    match (changed.is_empty(), gone.is_empty()) {
        (true, true) => None,
        (true, false) => Some(json!({"-": gone})),
        (false, true) => Some(json!({"+": changed})),
        (false, false) => Some(json!({"+": changed, "-": gone})),
    }
}

/// What tells an item from the others in its list, wherever it moves.
fn key(item: &Value) -> Option<&str> {
    item.as_str().or_else(|| item.get("id")?.as_str())
}

fn list(old: &[Value], new: &[Value]) -> Option<Value> {
    enum Part<'a> {
        Keep(usize, usize),
        Change(usize, Value),
        Add(Vec<&'a Value>),
    }
    // Two items can have the same key, such as a deployment and its undo, so
    // whatever stays at its end of the list doesn't need one.
    let equal = |(old, new): &(&Value, &Value)| old == new;
    let start = old.iter().zip(new).take_while(equal).count();
    if start == old.len() && start == new.len() {
        return None;
    }
    let pairs = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = pairs.take_while(equal).count();
    let places = old.iter().enumerate();
    let places = places.filter_map(|(at, item)| Some((key(item)?, at)));
    let places = places.collect::<HashMap<_, _>>();
    let mut parts = Vec::new();
    for (i, item) in new.iter().enumerate() {
        let patch = if i < start {
            Some((i, None))
        } else if new.len() - i <= end {
            Some((i + old.len() - new.len(), None))
        } else {
            let at = match key(item) {
                Some(key) => places.get(key).copied(),
                None => (i < old.len()).then_some(i),
            };
            at.map(|at| (at, diff(&old[at], item)))
        };
        match (patch, parts.last_mut()) {
            (Some((at, None)), Some(Part::Keep(from, count))) if *from + *count == at => {
                *count += 1;
            }
            (Some((at, None)), _) => parts.push(Part::Keep(at, 1)),
            (Some((at, Some(patch))), _) if patch.get("=").is_none() => {
                parts.push(Part::Change(at, patch));
            }
            (_, Some(Part::Add(items))) => items.push(item),
            _ => parts.push(Part::Add(vec![item])),
        }
    }
    let parts = parts.into_iter().map(|part| match part {
        Part::Keep(at, count) => json!([at, count]),
        Part::Change(at, patch) => json!([at, patch]),
        Part::Add(items) => json!({"=": items}),
    });
    Some(json!({"*": parts.collect::<Vec<_>>()}))
}

pub(crate) fn apply(old: Value, patch: &Value) -> Result<Value> {
    change(old, patch).context("This change doesn't fit. Refresh and try again.")
}

fn change(old: Value, patch: &Value) -> Option<Value> {
    if let Some(value) = patch.get("=") {
        return Some(value.clone());
    }
    if let Some(parts) = patch.get("*") {
        let (Value::Array(mut old), parts) = (old, parts.as_array()?) else {
            return None;
        };
        let range = |part: &Value| {
            let number = |value: &Value| usize::try_from(value.as_u64()?).ok();
            let at = number(part.get(0)?)?;
            let count = part.get(1)?;
            let count = if count.is_number() { number(count)? } else { 1 };
            Some(at..at.checked_add(count)?)
        };
        // Only an item that comes up twice has to be copied.
        let mut uses = vec![0; old.len()];
        for part in parts.iter().filter(|part| part.get("=").is_none()) {
            let uses = uses.get_mut(range(part)?)?;
            uses.iter_mut().for_each(|uses| *uses += 1);
        }
        let mut new = Vec::new();
        for part in parts {
            if let Some(items) = part.get("=") {
                new.extend_from_slice(items.as_array()?);
                continue;
            }
            for at in range(part)? {
                uses[at] -= 1;
                let item = match uses[at] {
                    0 => std::mem::take(&mut old[at]),
                    _ => old[at].clone(),
                };
                new.push(match part.get(1)? {
                    Value::Number(_) => item,
                    patch => change(item, patch)?,
                });
            }
        }
        return Some(new.into());
    }
    let Value::Object(mut fields) = old else {
        return None;
    };
    for (key, patch) in patch
        .get("+")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let old = fields.remove(key).unwrap_or_default();
        fields.insert(key.clone(), change(old, patch)?);
    }
    for key in patch
        .get("-")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        fields.remove(key.as_str()?);
    }
    Some(fields.into())
}

#[test]
fn a_patch_leads_to_the_new_value() -> Result<()> {
    // `tests/patch.test.mjs` reads the same cases.
    let cases: Vec<[Value; 3]> = serde_json::from_str(include_str!("../tests/patch.json"))?;
    for [old, new, patch] in cases {
        assert_eq!(diff(&old, &new).unwrap_or_default(), patch, "{old} {new}");
        if !patch.is_null() {
            assert_eq!(apply(old, &patch)?, new);
        }
    }
    for (old, patch) in [
        (json!([1]), json!({"*": [[0, 2]]})),
        (json!([1]), json!({"*": [[u64::MAX, 2]]})),
        (json!([1]), json!({"+": {}})),
        (json!({}), json!({"*": []})),
    ] {
        assert!(apply(old, &patch).is_err());
    }
    Ok(())
}
