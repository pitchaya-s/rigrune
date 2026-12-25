//! Take back a change to a settings file that something else has written to
//! since. Claude Code, for one, saves its settings every time it starts.
use crate::{hooks::input, inventory::parse_text};
use serde_json::{Map, Value};
use std::path::Path;

/// The keys that lead to an entry, and its value before, if it had one.
type Edit = (Vec<String>, Option<Value>);

/// Whether undo can look inside this file.
pub(super) fn possible(file: &Path) -> bool {
    let extension = file.extension().and_then(|e| e.to_str());
    matches!(extension, Some("json" | "jsonc" | "toml"))
}

/// Whether nothing is left in it.
pub(super) fn empty(file: &Path, text: &str) -> bool {
    parse_text(file, text).is_ok_and(|value| value.as_object().is_some_and(Map::is_empty))
}

/// The text of `now` with every entry that `after` changed as it was in
/// `before`. None if one of them is different by now.
pub(super) fn undo(file: &Path, before: &str, after: &str, now: &str) -> Option<String> {
    let read = |text: &str| parse_text(file, text).ok().filter(Value::is_object);
    let (old, new, mut current) = (read(before)?, read(after)?, read(now)?);
    let mut edits = vec![];
    entries(
        Some(&old),
        Some(&new),
        Some(&current),
        &mut vec![],
        &mut edits,
    )?;
    let text = match file.extension().is_some_and(|e| e == "toml") {
        true => toml(now, before, &edits)?,
        false => json(now, &edits)?,
    };
    for (path, value) in edits {
        let (last, parents) = path.split_last()?;
        let parents = parents.iter().try_fold(&mut current, |v, k| v.get_mut(k));
        let parent = parents?.as_object_mut()?;
        match value {
            Some(value) => _ = parent.insert(last.clone(), value),
            None => _ = parent.remove(last),
        }
    }
    // Nothing else may have changed on the way.
    (read(&text)? == current).then_some(text)
}

/// Compare as deep as it takes to leave out what others changed.
fn entries(
    before: Option<&Value>,
    after: Option<&Value>,
    now: Option<&Value>,
    path: &mut Vec<String>,
    edits: &mut Vec<Edit>,
) -> Option<()> {
    if before == after || now == before {
        return Some(());
    }
    if now == after && !path.is_empty() {
        edits.push((path.clone(), before.cloned()));
        return Some(());
    }
    let none = Map::new();
    let inside = |value: Option<&Value>| match value {
        None => Some(none.clone()),
        Some(Value::Object(map)) => Some(map.clone()),
        Some(_) => None,
    };
    let (old, new, now) = (inside(before)?, inside(after)?, now?.as_object()?);
    let added = new.keys().filter(|key| !old.contains_key(*key));
    for key in old.keys().chain(added) {
        path.push(key.clone());
        entries(old.get(key), new.get(key), now.get(key), path, edits)?;
        path.pop();
    }
    Some(())
}

fn json(now: &str, edits: &[Edit]) -> Option<String> {
    let root = crate::jsonc::root(now).ok()?;
    for (path, value) in edits {
        let (last, parents) = path.split_last()?;
        let top = root.object_value()?;
        let parent = parents.iter().try_fold(top, |v, k| v.object_value(k))?;
        match (parent.get(last), value) {
            (Some(entry), Some(value)) => entry.set_value(input(value)),
            (Some(entry), None) => entry.remove(),
            (None, Some(value)) => _ = parent.append(last, input(value)),
            (None, None) => (),
        }
    }
    Some(root.to_string())
}

fn toml(now: &str, before: &str, edits: &[Edit]) -> Option<String> {
    let mut doc = now.parse::<toml_edit::DocumentMut>().ok()?;
    let old = before.parse::<toml_edit::DocumentMut>().ok()?;
    for (path, value) in edits {
        let (last, parents) = path.split_last()?;
        let parent = parents
            .iter()
            .try_fold(doc.as_item_mut(), |v, k| v.get_mut(k))?;
        let parent = parent.as_table_like_mut()?;
        if value.is_none() {
            parent.remove(last);
            continue;
        }
        // From the old file, so that it has its comments.
        let from = parents.iter().try_fold(old.as_item(), |v, k| v.get(k))?;
        parent.insert(last, from.get(last)?.clone());
    }
    Some(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_others_wrote_stays() {
        let file = Path::new("settings.json");
        let before = "{\n  // mine\n  \"runs\": 1,\n  \"old\": {\"a\": 1}\n}";
        let after = "{\"runs\": 1, \"mcpServers\": {\"docs\": {\"command\": \"x\"}}}";
        let undo = |now: &str| super::undo(file, before, after, now);
        let value = |text: &str| parse_text(file, text).unwrap();
        let expect = |now: &str, then: &str| {
            assert_eq!(value(&undo(now).unwrap()), value(then), "{now}");
        };
        expect(
            "{\"runs\": 2, \"mcpServers\": {\"docs\": {\"command\": \"x\"}}}",
            "{\"runs\": 2, \"old\": {\"a\": 1}}",
        );
        // Someone added a server next to it, or took ours out already.
        expect(
            "{\"mcpServers\": {\"docs\": {\"command\": \"x\"}, \"own\": {}}}",
            "{\"mcpServers\": {\"own\": {}}, \"old\": {\"a\": 1}}",
        );
        expect("{\"runs\": 3}", "{\"runs\": 3, \"old\": {\"a\": 1}}");
        // Someone changed what we wrote, or wrote what we took out.
        for now in [
            "{\"mcpServers\": {\"docs\": {\"command\": \"y\"}}}",
            "{\"mcpServers\": {\"docs\": {\"command\": \"x\"}}, \"old\": {\"a\": 2}}",
            "{\"mcpServers\": []}",
            "not json",
        ] {
            assert_eq!(undo(now), None, "{now}");
        }
        let kept = undo(
            "{\n  // theirs\n  \"runs\": 2,\n  \"mcpServers\": {\"docs\": {\"command\": \"x\"}}\n}",
        );
        assert!(kept.unwrap().contains("// theirs"));
    }

    #[test]
    fn toml_entries_come_back_with_their_comments() {
        let file = Path::new("config.toml");
        let before = "model = \"a\"\n\n# why\n[tools.one]\non = true\n\n[tools.two]\non = true\n";
        let after = "model = \"b\"\n\n[tools.two]\non = true\n\n[added]\nx = 1\n";
        let now = format!("{after}\n[projects.\"/a.b\"]\ntrust = \"yes\"\n");
        let text = undo(file, before, after, &now).unwrap();
        for part in ["model = \"a\"", "# why\n[tools.one]", "[projects.\"/a.b\"]"] {
            assert!(text.contains(part), "{text}");
        }
        assert!(!text.contains("added"), "{text}");
        let now = after.replace("\"b\"", "\"c\"");
        assert_eq!(undo(file, before, after, &now), None);
    }
}
