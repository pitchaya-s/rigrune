//! Newer counts than the ones that RigRune was built with. A job on GitHub,
//! `.github/workflows/choices.yml`, counts some more projects every night. The
//! file is the same for everyone, so asking for it says nothing about a project.
use super::Counts;
use anyhow::Result;
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{LazyLock, Mutex, PoisonError, mpsc},
    time::{Duration, SystemTime},
};

const ADDRESS: &str = "https://raw.githubusercontent.com/pitchaya-s/rigrune/data/choices.json";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a command waits for them after it has its answer.
const PATIENCE: Duration = Duration::from_secs(3);

const TABLE: &[u8] = include_bytes!("../choices.json");

static BUILT_IN: LazyLock<Counts> = LazyLock::new(|| {
    // What people choose changes, and the other tests are about the rules.
    #[cfg(test)]
    let text = include_bytes!("sample.json");
    #[cfg(not(test))]
    let text = TABLE;
    Counts::read(text).expect("the choices are valid")
});

#[derive(Default)]
struct Latest {
    /// The downloaded ones, when they are newer.
    counts: Option<&'static Counts>,
    /// When their file was written.
    from: Option<SystemTime>,
}
static LATEST: Mutex<Latest> = Mutex::new(Latest {
    counts: None,
    from: None,
});

pub(super) fn counts() -> &'static Counts {
    let latest = LATEST.lock().unwrap_or_else(PoisonError::into_inner);
    latest.counts.unwrap_or(&BUILT_IN)
}

/// Takes in what was downloaded before, and gets the newest once a week. The
/// next suggestions use that, so nobody waits for it. What this returns waits
/// a little, for a command that ends after its answer.
pub(crate) fn refresh(root: &Path, allowed: bool) -> impl FnOnce() + use<> {
    let (done, end) = mpsc::channel::<()>();
    let path = root.join("choices.json");
    if !cfg!(test) && start(&path, allowed) {
        std::thread::spawn(move || {
            // Without a network, the last ones are good enough.
            let _ = download(&path);
            drop(done);
        });
    }
    move || {
        let _ = end.recv_timeout(PATIENCE);
    }
}

/// Whether to download them now.
fn start(path: &Path, allowed: bool) -> bool {
    let written = path.metadata().and_then(|about| about.modified()).ok();
    let mut latest = LATEST.lock().unwrap_or_else(PoisonError::into_inner);
    if written != latest.from {
        latest.from = written;
        let found = fs::read(path).map_err(Into::into);
        let found = found.and_then(|text| Counts::read(&text)).ok();
        // An update of RigRune can bring newer ones.
        let found = found.filter(|found| found.table.counted > BUILT_IN.table.counted);
        latest.counts = found.map(|found| &*Box::leak(Box::new(found)));
    }
    let old = written.is_none_or(|at| at.elapsed().is_ok_and(|age| age > 7 * DAY));
    // When this doesn't work, tomorrow is early enough to try again.
    let again = || {
        let file = fs::File::options().create(true).append(true).open(path)?;
        file.set_modified(SystemTime::now() - 6 * DAY)
    };
    allowed && old && again().is_ok()
}

fn download(path: &Path) -> Result<()> {
    let text = crate::package::discovery::fetch(ADDRESS, 2_000_000)?;
    Counts::read(&text)?;
    let folder = path.parent().unwrap_or(path);
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&text)?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_counts_are_refused() {
        let table = |at: usize, share: f64| {
            let text = format!(
                r#"{{"counted":"2027-01-05","skills":[{{"name":"a"}}],"servers":[],
                "technologies":{{"React":{{"n":[9,0],"skills":[[{at},{share}]],"servers":[]}}}}}}"#
            );
            Counts::read(text.as_bytes())
        };
        assert!(table(0, 12.5).is_ok());
        // Another place in the list, or half a file, would stop suggestions.
        assert!(table(1, 12.5).is_err() && table(0, 120.).is_err());
        assert!(Counts::read(b"{\"counted\":").is_err());
        assert!(Counts::read(TABLE).is_ok());
    }
}
