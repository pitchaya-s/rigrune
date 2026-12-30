//! Send only what changed in a library, and keep what was sent before.
//!
//! A library of 17,000 resources takes 25 MB, and most actions change a few
//! hundred bytes of it. Whoever sends one keeps it under a number, and the one
//! that asked keeps its copy under the same number. The next request names it,
//! and the answer is `{"base": number, "patch": …}` with a `"reply"` number for
//! the result. It is the whole library if the named one is gone.
//!
//! A process that stays, such as the app, keeps it in memory, and writes it to
//! a file for the next process when nobody asks for anything.
use crate::{Library, Request, patch};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufWriter, Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    thread,
    time::SystemTime,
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

/// A library that this process sent or got, under its number.
struct Held {
    number: String,
    library: Value,
    /// Whether a file has it, too.
    saved: bool,
}

/// By the computer that each is from. This one has no name.
type AllHeld = HashMap<String, Held>;
static HELD: Mutex<Option<AllHeld>> = Mutex::new(None);

fn all_held() -> MutexGuard<'static, Option<AllHeld>> {
    HELD.lock().unwrap_or_else(|last| last.into_inner())
}

impl Held {
    fn new(library: Value) -> Result<Self> {
        Ok(Self {
            number: number()?,
            library,
            saved: false,
        })
    }

    /// The whole library, with its number.
    fn text(&mut self) -> Result<String> {
        self.library["reply"] = json!(self.number);
        let text = serde_json::to_string(&self.library);
        let fields = self.library.as_object_mut();
        fields.context("No library")?.remove("reply");
        Ok(text?)
    }

    /// What changed since this library, which then becomes the new one. The
    /// reply is a whole library, or has the fields that a small change of the
    /// catalog can affect, with the `difference` in the largest ones.
    fn follow(&mut self, mut reply: Value) -> Result<Value> {
        let base = self.number.clone();
        let fields = reply.as_object_mut().context("No library")?;
        let patch = if let Some(mut patch) = fields.remove("difference") {
            for (key, new) in fields {
                if let Some(change) = patch::diff(&self.library[key], new) {
                    patch[key] = change;
                }
            }
            let patch = json!({"+": patch});
            self.library = patch::apply(self.library.take(), &patch)?;
            patch
        } else {
            let patch = patch::diff(&self.library, &reply).unwrap_or_else(|| json!({}));
            let old = std::mem::replace(&mut self.library, reply);
            // Freeing it takes a while, and nobody has to wait for that.
            thread::spawn(move || drop(old));
            patch
        };
        let mut changed = patch["+"].as_object().into_iter().flatten();
        if patch.get("-").is_some() || changed.any(|(key, _)| key != "now") {
            self.number = number()?;
            self.saved = false;
        }
        Ok(json!({"base": base, "reply": self.number, "patch": patch}))
    }

    fn file(root: &Path, number: &str) -> PathBuf {
        let name = if valid(number) { number } else { "none" };
        root.join("replies").join(name)
    }

    /// One that an earlier process sent.
    fn recall(root: &Path, number: &str) -> Option<Self> {
        let text = fs::read(Self::file(root, number)).ok()?;
        Some(Self {
            number: number.to_owned(),
            library: serde_json::from_slice(&text).ok()?,
            saved: true,
        })
    }

    /// Keep it for the next process.
    fn save(&mut self, root: &Path) -> Result<()> {
        let path = Self::file(root, &self.number);
        if self.saved {
            // The ones that nobody uses go first.
            let _ = File::open(&path).and_then(|file| file.set_modified(SystemTime::now()));
            return Ok(());
        }
        write(&path, |out| Ok(serde_json::to_writer(out, &self.library)?))?;
        self.saved = true;
        let others = fs::read_dir(root.join("replies"))?.filter_map(|entry| {
            let entry = entry.ok().filter(|entry| entry.path() != path)?;
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        });
        let mut others = others.collect::<Vec<_>>();
        others.sort();
        others.truncate((others.len() + 1).saturating_sub(KEPT));
        for (_, path) in others {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }
}

/// Do what someone asks who holds the library `base`. The answer is JSON.
pub(super) fn once(library: &Library, request: Request, base: &str) -> Result<String> {
    compare(&library.root, base, library.execute(request)?)
}

fn compare(root: &Path, base: &str, reply: Value) -> Result<String> {
    if !whole(&reply) {
        return Ok(serde_json::to_string(&reply)?);
    }
    let (text, mut held) = answer(Held::recall(root, base), reply)?;
    held.save(root)?;
    Ok(text)
}

fn answer(held: Option<Held>, reply: Value) -> Result<(String, Held)> {
    let Some(mut held) = held else {
        let mut held = Held::new(reply)?;
        return Ok((held.text()?, held));
    };
    let text = serde_json::to_string(&held.follow(reply)?)?;
    Ok((text, held))
}

/// The same in a process that stays for more requests.
pub(super) fn here(mut library: Library, request: Request, base: &str) -> Result<String> {
    library.stays = true;
    let mut all = None;
    if request.small() {
        // The answer only makes sense for the library that is held now, so
        // nothing else can replace it until then.
        let held = all.insert(all_held()).as_ref();
        let held = held.and_then(|all| all.get(""));
        let held = held.filter(|held| held.number == base);
        library.held = held.and_then(|held| held.library["version"].as_u64());
    }
    let reply = library.execute(request)?;
    if !whole(&reply) && reply.get("difference").is_none() {
        return Ok(serde_json::to_string(&reply)?);
    }
    let mut all = all.unwrap_or_else(all_held);
    let all = all.get_or_insert_default();
    let held = all.remove("").filter(|held| held.number == base);
    let held = held.or_else(|| Held::recall(&library.root, base));
    let (text, held) = answer(held, reply)?;
    all.insert(String::new(), held);
    Ok(text)
}

/// Keep the last library for the next process, when there is time.
pub(super) fn save(root: &Path) {
    let mut all = all_held();
    if let Some(held) = all.as_mut().and_then(|all| all.get_mut("")) {
        let _ = held.save(root);
    }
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
            let _ = Self::write(&self.path, &next, &reply);
        }
        Ok(reply)
    }

    fn write(path: &Path, number: &str, library: &Value) -> Result<()> {
        write(path, |out| {
            out.write_all(number.as_bytes())?;
            Ok(serde_json::to_writer(out, library)?)
        })
    }
}

pub(super) fn forget(host: &str) {
    if let Some(all) = all_held().as_mut() {
        all.remove(host);
    }
    let _ = Copy::path(host).and_then(|path| Ok(fs::remove_file(path)?));
}

#[cfg(feature = "desktop")]
fn held_from(host: &str) -> Option<String> {
    let all = all_held();
    Some(all.as_ref()?.get(host)?.number.clone())
}

/// What another computer answers the window, which holds the library `base`.
/// `ask` gets the number of the one that this process has.
#[cfg(feature = "desktop")]
pub(super) fn there(
    host: &str,
    base: &str,
    ask: impl FnOnce(&str) -> Result<Value>,
) -> Result<String> {
    let mut reply = ask(&match held_from(host) {
        Some(number) => number,
        None => Copy::of(host)?.number,
    })?;
    let number = reply["reply"].as_str().unwrap_or_default().to_owned();
    if !valid(&number) {
        return Ok(serde_json::to_string(&reply)?);
    }
    let mut all = all_held();
    let all = all.get_or_insert_default();
    let mut held = Held {
        number,
        library: Value::Null,
        saved: false,
    };
    let text = if let Some(patch) = reply.get("patch") {
        let from = reply["base"].as_str().unwrap_or_default();
        let mut old = match all.remove(host) {
            Some(old) if old.number == from => old,
            _ => {
                let mut copy = Copy::of(host)?;
                ensure!(
                    copy.number == from,
                    "The answer is about another library. Refresh and try again."
                );
                Held {
                    number: copy.number.clone(),
                    library: copy.read()?,
                    saved: true,
                }
            }
        };
        held.saved = old.saved && old.number == held.number;
        held.library = patch::apply(old.library.take(), patch)?;
        held.library["identity"] = reply["identity"].clone();
        match from == base {
            true => serde_json::to_string(&reply)?,
            false => held.text()?,
        }
    } else {
        ensure!(whole(&reply), "The answer isn't a library.");
        reply.as_object_mut().context("No library")?.remove("reply");
        held.library = reply;
        held.text()?
    };
    if !held.saved {
        keep_soon(host.to_owned(), held.number.clone());
    }
    all.insert(host.to_owned(), held);
    Ok(text)
}

/// Have another computer look at its library, so that the next answer is fast.
/// The window doesn't get this one, because it didn't ask.
#[cfg(feature = "desktop")]
pub(super) fn prepare(host: &str, ask: impl FnOnce(&str) -> Result<Value>) {
    let _ = held_from(host).map(|number| ask(&number));
}

/// Write a library for the next process once nobody changes it for a moment.
#[cfg(feature = "desktop")]
fn keep_soon(host: String, number: String) {
    thread::spawn(move || {
        thread::sleep(super::remote::PAUSE);
        let mut all = all_held();
        let held = all.as_mut().and_then(|all| all.get_mut(&host));
        if let Some(held) = held.filter(|held| held.number == number) {
            let written =
                Copy::path(&host).and_then(|path| Copy::write(&path, &held.number, &held.library));
            held.saved = written.is_ok();
        }
    });
}

#[test]
fn a_copy_stays_the_same_as_the_library() -> Result<()> {
    let root = tempfile::tempdir()?;
    let library = |now, version| json!({"inventory": {"items": [{"id": "a"}]}, "memberships": {}, "now": now, "version": version});
    let copy = || Copy::at(root.path().join("libraries/lab"));
    let ask = |library: Value| {
        let sent = compare(root.path(), &copy().number, library.clone())?;
        let sent = serde_json::from_str::<Value>(&sent)?;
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
    let other = compare(root.path(), "../libraries/lab", library(1, 1))?;
    assert_eq!(serde_json::from_str::<Value>(&other)?["version"], 1);
    Ok(())
}

/// The window only gets what a small change can affect, so that has to lead to
/// the same as looking at everything again.
#[test]
fn small_changes_lead_to_the_same_library() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let [home, project, root] = ["home", "project", "state"].map(|name| dir.path().join(name));
    fs::create_dir_all(&project)?;
    let skills = ["one", "two"].map(|name| home.join(".claude/skills").join(name));
    for skill in &skills {
        fs::create_dir_all(skill)?;
        fs::write(skill.join("SKILL.md"), "---\ndescription: Same\n---")?;
    }
    let fresh = || Library::at(home.clone(), root.clone());
    let mut shown = json!({});
    let mut number = String::new();
    let mut ask = |request: Value| {
        let mut reply: Value =
            serde_json::from_str(&here(fresh(), serde_json::from_value(request)?, &number)?)?;
        if let Some(review) = reply.get("review") {
            return Ok(review.clone());
        }
        number = reply["reply"].as_str().context("No number")?.to_owned();
        shown = match reply.get("patch") {
            Some(patch) => patch::apply(shown.take(), patch)?,
            None => reply.take(),
        };
        let mut now = fresh().execute(Request::Scan)?;
        for library in [&mut shown, &mut now] {
            library["now"] = Value::Null;
            library.as_object_mut().unwrap().remove("reply");
        }
        assert!(shown == now, "{:?}", patch::diff(&shown, &now));
        anyhow::Ok(json!(now["version"]))
    };
    let mut version = ask(json!({"action": "scan"}))?;
    let label = |groups: &[&str]| json!({"groups": groups, "tags": [], "favorite": true});
    let named = json!({(&*skills[0].to_string_lossy()): {"=": label(&["Work/Review"])}});
    let filter = json!({"query": "two", "kind": "", "reader": "", "status": ""});
    let recipe = json!({"filters": ["Two"], "includes": ["Work/Review"], "omit": []});
    for patch in [
        json!({"groups": {"=": ["Work", "Work/Review", "All"]}, "labels": {"+": named}}),
        json!({"filters": {"=": {"Two": filter}}, "recipes": {"=": {"All": recipe}}}),
        json!({"projects": {"=": [project]}}),
        json!({"hide_from_git": {"=": false}}),
        json!({"labels": {"+": {(&*skills[1].to_string_lossy()): {"=": label(&["Work"])}}}}),
    ] {
        version = ask(json!({"action": "change", "version": version, "patch": {"+": patch}}))?;
    }
    let rename =
        |version, from, to| json!({"action": "rename", "version": version, "from": from, "to": to});
    ask(rename(version, "Work", "Job"))?;
    let target = json!({"group": "Job/Review", "harness": "Codex", "project": project});
    let mut deploy = json!({"action": "switch", "target": target, "enable": true});
    deploy["review"] = ask(deploy.clone())?;
    version = ask(deploy)?;
    version = ask(rename(version, "Job/Review", "Review"))?;
    let into = json!({"action": "move", "version": version, "names": ["Review"], "folder": "Kept"});
    version = ask(into)?;
    let gone = json!({"labels": {"-": [skills[1]]}});
    ask(json!({"action": "change", "version": version, "patch": {"+": gone}}))?;
    // Someone else changed it meanwhile.
    let mut catalog = fresh().execute(Request::Scan)?;
    let save = json!({"action": "save", "version": catalog["version"], "catalog": catalog["catalog"].take()});
    fresh().execute(serde_json::from_value(save)?)?;
    ask(json!({"action": "scan"}))?;
    Ok(())
}
