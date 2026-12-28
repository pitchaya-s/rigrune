//! How often others installed the skills there are for a technology, from
//! skills.sh. It takes seconds to answer and only so many questions, so what
//! it said is kept for a week, and one request asks about a few.
use crate::{package::directories, stack::Popular};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const FILE: &str = "installs.json";
const WEEK: u64 = 7 * 86400;
/// How many questions to ask at once, and how long to keep asking.
const TOGETHER: usize = 6;
const PATIENCE: Duration = Duration::from_secs(8);
/// Fewer than this say nothing.
const SOME: u64 = 50;

#[derive(Serialize, Deserialize)]
struct Answer {
    at: u64,
    /// Installs by repository and name, such as `antfu/skills/vite`.
    skills: BTreeMap<String, u64>,
}

type Answers = BTreeMap<String, Answer>;

fn ask(name: &str, at: u64) -> Option<Answer> {
    let found = directories::search(name, false, None, 0).ok()?;
    let results = found["results"].as_array()?.iter();
    let counts = results.filter_map(|one| {
        let (repo, name) = (one["repo"].as_str()?, one["name"].as_str()?);
        let count = one["installs"].as_u64().filter(|count| *count >= SOME)?;
        Some((format!("{repo}/{name}").to_lowercase(), count))
    });
    Some(Answer {
        at,
        skills: counts.collect(),
    })
}

fn save(root: &Path, answers: &Answers) -> anyhow::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut file, answers)?;
    file.flush()?;
    file.persist(root.join(FILE))?;
    Ok(())
}

/// The installs known for these technologies, and how many of them there is
/// still something to ask about. It gives up once skills.sh doesn't answer.
pub(super) fn look(
    root: &Path,
    names: impl Iterator<Item = String>,
    online: bool,
) -> (Popular, usize) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_secs();
    let text = std::fs::read(root.join(FILE)).unwrap_or_default();
    let mut known = serde_json::from_slice::<Answers>(&text).unwrap_or_default();
    known.retain(|_, answer| now.saturating_sub(answer.at) < WEEK);
    let mut wanted = vec![];
    for name in names {
        if !known.contains_key(&name) && !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    let mut waiting = wanted.len();
    if online && !wanted.is_empty() {
        let (started, failed) = (Instant::now(), AtomicBool::new(false));
        let ask = |name: &String| {
            let answer = ask(name, now);
            failed.fetch_or(answer.is_none(), Ordering::Relaxed);
            Some((name.clone(), answer?))
        };
        for some in wanted.chunks(TOGETHER) {
            if started.elapsed() > PATIENCE || failed.load(Ordering::Relaxed) {
                break;
            }
            let answers = std::thread::scope(|scope| {
                let threads = some.iter().map(|name| scope.spawn(|| ask(name)));
                let threads = threads.collect::<Vec<_>>();
                let answers = threads
                    .into_iter()
                    .map(|thread| thread.join().ok().flatten());
                answers.collect::<Vec<_>>()
            });
            known.extend(answers.into_iter().flatten());
        }
        waiting = wanted
            .iter()
            .filter(|name| !known.contains_key(*name))
            .count();
        if failed.into_inner() {
            waiting = 0;
        }
        // Without it, the same is asked again next time.
        let _ = save(root, &known);
    }
    let mut all = Popular::new();
    for (key, count) in known.values().flat_map(|answer| &answer.skills) {
        if let Some((repo, name)) = key.rsplit_once('/') {
            let most = all.entry((repo.into(), name.into())).or_default();
            *most = (*most).max(*count);
        }
    }
    (all, waiting)
}
