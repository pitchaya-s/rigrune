//! Send only what changed in a library, and keep what was sent before.
//!
//! A library of 17,000 resources takes 25 MB, and most actions change a few
//! hundred bytes of it. Each computer keeps the last ones it sent, under a
//! number, and the one that asked keeps its copy under the same number. The
//! next request names it, and the answer is `{"base": number, "patch": …}`
//! with a `"reply"` number for the result. It is the whole library if the
//! named one is gone. The app and its window do the same between them.
use crate::{Library, Request, patch};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{BufWriter, Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// How many libraries to keep for other computers.
const KEPT: usize = 3;
const DIGITS: usize = 16;

fn whole(reply: &Value) -> bool {
    reply["inventory"].is_object() && reply["memberships"].is_object()
}

fn number() -> Result<String> {
    let number = getrandom::u64().map_err(|_| anyhow::anyhow!("No entropy"))?;
    Ok(format!("{number:016x}"))
}

fn valid(number: &str) -> bool {
    number.len() == DIGITS && number.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Write a file that only this user can read, or leave the old one.
fn write(path: &Path, fill: impl FnOnce(&mut BufWriter<&File>) -> Result<()>) -> Result<()> {
    let dir = path.parent().context("No folder")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    let mut out = BufWriter::with_capacity(1 << 20, file.as_file());
    fill(&mut out)?;
    out.flush()?;
    drop(out);
    file.persist(path)?;
    Ok(())
}

/// What a computer that holds the library `base` gets.
pub(super) fn answer(root: &Path, base: &str, mut reply: Value) -> Result<Value> {
    if !whole(&reply) {
        return Ok(reply);
    }
    let dir = root.join("replies");
    let held = dir.join(if valid(base) { base } else { "none" });
    let old = fs::read(&held).ok();
    let old = old.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    let patch = old.map(|old| patch::diff(&old, &reply).unwrap_or_else(|| json!({})));
    if let Some(patch) = &patch
        && patch.get("-").is_none()
        && patch["+"].as_object().is_none_or(|f| f.keys().eq(["now"]))
    {
        // Keep it as long as somebody uses it.
        let _ = File::open(&held).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        return Ok(json!({"base": base, "reply": base, "patch": patch}));
    }
    let next = number()?;
    write(&dir.join(&next), |out| {
        Ok(serde_json::to_writer(out, &reply)?)
    })?;
    let mut others = fs::read_dir(&dir)?
        .filter_map(|entry| {
            let entry = entry.ok().filter(|entry| *entry.file_name() != *next)?;
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .collect::<Vec<_>>();
    others.sort();
    others.truncate((others.len() + 1).saturating_sub(KEPT));
    for (_, path) in others {
        let _ = fs::remove_file(path);
    }
    if let Some(patch) = patch {
        return Ok(json!({"base": base, "reply": next, "patch": patch}));
    }
    reply["reply"] = json!(next);
    Ok(reply)
}

/// The library of another computer, as this one last got it.
pub(super) struct Copy {
    pub number: String,
    path: PathBuf,
    rest: Option<File>,
    library: Option<Value>,
}

impl Copy {
    fn path(host: &str) -> Result<PathBuf> {
        let name = &crate::deploy::hash(host)[..12];
        Ok(Library::local()?.root.join("libraries").join(name))
    }

    pub fn of(host: &str) -> Result<Self> {
        Ok(Self::at(Self::path(host)?))
    }

    fn at(path: PathBuf) -> Self {
        let mut start = [0; DIGITS];
        let mut rest = File::open(&path).ok();
        if let Some(file) = &mut rest {
            let _ = file.read_exact(&mut start);
        }
        let number = String::from_utf8_lossy(&start).into_owned();
        let number = Some(number).filter(|number| valid(number));
        Self {
            number: number.unwrap_or_default(),
            path,
            rest,
            library: None,
        }
    }

    fn read(&mut self) -> Result<Value> {
        if let Some(library) = self.library.take() {
            return Ok(library);
        }
        let mut text = Vec::new();
        let rest = self.rest.as_mut().context("No copy")?;
        rest.read_to_end(&mut text)?;
        Ok(serde_json::from_slice(&text)?)
    }

    /// Send only what changed in the catalog. A computer that sent the copy
    /// can put it together again.
    pub fn shorten(&mut self, request: Request) -> Result<Request> {
        let Request::Save { version, catalog } = &request else {
            return Ok(request);
        };
        let Ok(library) = self.read() else {
            return Ok(request);
        };
        let new = serde_json::to_value(catalog)?;
        let patch = patch::diff(&library["catalog"], &new).unwrap_or_else(|| json!({}));
        let known = library["version"] == *version;
        let version = *version;
        self.library = Some(library);
        Ok(match known {
            true => Request::Change { version, patch },
            false => request,
        })
    }

    /// The whole library, when the reply is about one.
    pub fn complete(mut self, mut reply: Value) -> Result<Value> {
        let next = reply["reply"].as_str().unwrap_or_default().to_owned();
        if !valid(&next) {
            return Ok(reply);
        }
        if let Some(change) = reply.get("patch") {
            ensure!(
                reply["base"] == *self.number,
                "The answer is about another library. Refresh and try again."
            );
            reply = patch::apply(self.read()?, change)?;
        } else if let Some(fields) = reply.as_object_mut() {
            fields.remove("reply");
        }
        ensure!(whole(&reply), "The answer isn't a library.");
        if next != self.number {
            // Without a copy, the next answer is the whole library again.
            let _ = write(&self.path, |out| {
                out.write_all(next.as_bytes())?;
                Ok(serde_json::to_writer(out, &reply)?)
            });
        }
        Ok(reply)
    }
}

pub(super) fn forget(host: &str) {
    let _ = Copy::path(host).and_then(|path| Ok(fs::remove_file(path)?));
}

/// The answer to the window, as JSON. It holds the library `base` of `host`.
#[cfg(feature = "desktop")]
pub(super) fn shown(host: String, base: &str, mut reply: Value) -> Result<String> {
    use std::{collections::HashMap, sync::Mutex};
    static SHOWN: Mutex<Option<HashMap<String, (String, Value)>>> = Mutex::new(None);
    if !whole(&reply) {
        return Ok(serde_json::to_string(&reply)?);
    }
    let next = number()?;
    let mut shown = SHOWN.lock().unwrap_or_else(|last| last.into_inner());
    let shown = shown.get_or_insert_default();
    let text = match shown.get(&host) {
        Some((number, old)) if number == base => {
            let patch = patch::diff(old, &reply).unwrap_or_else(|| json!({}));
            serde_json::to_string(&json!({"base": base, "reply": next, "patch": patch}))?
        }
        _ => {
            reply["reply"] = json!(next);
            let text = serde_json::to_string(&reply)?;
            reply.as_object_mut().context("No library")?.remove("reply");
            text
        }
    };
    shown.insert(host, (next, reply));
    Ok(text)
}

#[test]
fn a_copy_stays_the_same_as_the_library() -> Result<()> {
    let root = tempfile::tempdir()?;
    let library = |now, version| json!({"inventory": {"items": [{"id": "a"}]}, "memberships": {}, "now": now, "version": version});
    let copy = || Copy::at(root.path().join("libraries/lab"));
    let ask = |library: Value| {
        let sent = answer(root.path(), &copy().number, library.clone())?;
        assert_eq!(copy().complete(sent.clone())?, library);
        anyhow::Ok(sent)
    };
    assert_eq!(ask(library(1, 1))?["version"], 1);
    let first = copy().number;
    assert_eq!(ask(library(2, 1))?["reply"], *first);
    let changed = ask(library(3, 2))?;
    assert_eq!(changed["base"], *first);
    assert_eq!(copy().number, changed["reply"]);
    // An answer that isn't about the copy can't change it.
    assert!(
        copy()
            .complete(json!({"base": first, "reply": first, "patch": {}}))
            .is_err()
    );
    assert_eq!(ask(json!({"rows": 1}))?, json!({"rows": 1}));
    for version in 3..9 {
        assert!(ask(library(4, version))?["version"].is_null());
    }
    assert_eq!(fs::read_dir(root.path().join("replies"))?.count(), KEPT);
    assert_eq!(
        answer(root.path(), "../libraries/lab", library(1, 1))?["version"],
        1
    );
    Ok(())
}
