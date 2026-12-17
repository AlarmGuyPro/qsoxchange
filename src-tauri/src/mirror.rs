//! ADIF backups: each log kept as an `.adi` file in every folder chosen, rewritten
//! within a couple of seconds of a change.
//!
//! Each folder has a thread of its own, so one that's slow (a network share) or
//! gone (an unplugged drive) holds up neither logging nor the others. What
//! couldn't be written is tried again until it is.

use crate::lock::LockExt;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long before a folder that couldn't be written is tried again.
const RETRY: Duration = Duration::from_secs(30);

/// Told when a folder stops taking backups, with why.
pub type OnError = Arc<dyn Fn(String) + Send + Sync>;

/// How one folder is doing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FolderStatus {
    pub folder: String,
    /// When a file was last written there.
    pub last_ok: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

#[derive(Default)]
struct State {
    /// The files still to be written, each as it should now be.
    pending: BTreeMap<String, Arc<String>>,
    writing: bool,
    stop: bool,
    last_ok: Option<DateTime<Utc>>,
    error: Option<String>,
}

#[derive(Default)]
struct Writer {
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Default)]
struct Inner {
    writers: BTreeMap<String, Arc<Writer>>,
    /// What each file was last sent as, to leave unchanged ones alone.
    sent: HashMap<String, u64>,
}

#[derive(Default)]
pub struct Mirror {
    inner: Mutex<Inner>,
}

/// A file name for log `id`, `name`, of the database called `db`.
pub fn file_name(db: &str, id: i64, name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .take(60)
        .collect();
    format!("{db} - {id} {}.adi", clean.trim_end_matches([' ', '.']))
}

/// Write `text` to `name` in `folder`, whole or not at all. The folder isn't made:
/// a drive that isn't there shouldn't get a folder of its name somewhere else.
fn write(folder: &Path, name: &str, text: &str) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("The folder isn't there".into());
    }
    let tmp = folder.join(format!("{name}.part"));
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, folder.join(name))).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn run(folder: String, writer: Arc<Writer>, on_error: OnError) {
    let mut state = writer.state.guard();
    loop {
        if state.stop {
            return;
        }
        let Some((name, text)) = state.pending.pop_first() else {
            state = writer.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        state.writing = true;
        drop(state);
        let done = write(Path::new(&folder), &name, &text);
        state = writer.state.guard();
        state.writing = false;
        match done {
            Ok(()) => {
                state.last_ok = Some(Utc::now());
                state.error = None;
            }
            Err(e) => {
                let new = state.error.is_none();
                state.error = Some(e.clone());
                // Unless there's a newer one by now.
                state.pending.entry(name).or_insert(text);
                writer.wake.notify_all();
                if new {
                    on_error(format!("ADIF backup to {folder} failed: {e}"));
                }
                state = writer.wake.wait_timeout(state, RETRY).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        writer.wake.notify_all();
    }
}

impl Mirror {
    /// Back up to these folders from now on. True if they've changed.
    pub fn set_folders(&self, folders: &[String], on_error: &OnError) -> bool {
        let wanted: Vec<&str> = folders.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
        let mut inner = self.inner.guard();
        let mut changed = false;
        inner.writers.retain(|folder, writer| {
            let keep = wanted.contains(&folder.as_str());
            if !keep {
                writer.state.guard().stop = true;
                writer.wake.notify_all();
                changed = true;
            }
            keep
        });
        for folder in wanted {
            if inner.writers.contains_key(folder) {
                continue;
            }
            let writer = Arc::new(Writer::default());
            inner.writers.insert(folder.to_string(), writer.clone());
            let (folder, on_error) = (folder.to_string(), on_error.clone());
            std::thread::spawn(move || run(folder, writer, on_error));
            changed = true;
        }
        if changed {
            inner.sent.clear();
        }
        changed
    }

    pub fn is_on(&self) -> bool {
        !self.inner.guard().writers.is_empty()
    }

    /// Forget what's been written, so the next of each file is written again.
    pub fn forget(&self) {
        self.inner.guard().sent.clear();
    }

    /// Have `name` written to every folder, if it differs from what was last sent.
    pub fn send(&self, name: String, text: String) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let hash = hasher.finish();
        let mut inner = self.inner.guard();
        if inner.sent.insert(name.clone(), hash) == Some(hash) {
            return;
        }
        let text = Arc::new(text);
        for writer in inner.writers.values() {
            writer.state.guard().pending.insert(name.clone(), text.clone());
            writer.wake.notify_all();
        }
    }

    /// Wait, up to `limit`, for what's been sent to be written. A folder that's failing isn't waited for.
    pub fn flush(&self, limit: Duration) {
        let end = Instant::now() + limit;
        let writers: Vec<_> = self.inner.guard().writers.values().cloned().collect();
        for writer in writers {
            let mut state = writer.state.guard();
            while (state.writing || !state.pending.is_empty()) && state.error.is_none() {
                let Some(left) = end.checked_duration_since(Instant::now()) else {
                    return;
                };
                state = writer.wake.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
    }

    pub fn status(&self) -> Vec<FolderStatus> {
        let inner = self.inner.guard();
        inner
            .writers
            .iter()
            .map(|(folder, writer)| {
                let state = writer.state.guard();
                FolderStatus { folder: folder.clone(), last_ok: state.last_ok, error: state.error.clone() }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> OnError {
        Arc::new(|_| {})
    }

    #[test]
    fn names_are_safe_for_a_file() {
        assert_eq!(file_name("Mine", 3, "CQ WW: 20m/SSB?"), "Mine - 3 CQ WW_ 20m_SSB_.adi");
        assert_eq!(file_name("Mine", 4, "Field day. "), "Mine - 4 Field day.adi");
    }

    #[test]
    fn written_to_every_folder_and_a_missing_one_holds_up_nothing() {
        let dir = std::env::temp_dir().join(format!("qsoxchange-mirror-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b, gone) = (dir.join("a"), dir.join("b"), dir.join("gone"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let folders: Vec<String> = [&a, &b, &gone].iter().map(|p| p.display().to_string()).collect();
        let mirror = Mirror::default();
        assert!(mirror.set_folders(&folders, &quiet()));
        assert!(!mirror.set_folders(&folders, &quiet()));

        mirror.send("x.adi".into(), "one".into());
        mirror.send("x.adi".into(), "two".into());
        mirror.flush(Duration::from_secs(5));
        assert_eq!(std::fs::read_to_string(a.join("x.adi")).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(b.join("x.adi")).unwrap(), "two");
        assert!(!gone.exists());
        for _ in 0..100 {
            if mirror.status().iter().any(|s| s.error.is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = mirror.status();
        let failing: Vec<_> = status.iter().filter(|s| s.error.is_some()).collect();
        assert_eq!(failing.len(), 1);
        assert!(failing[0].folder.ends_with("gone"));

        // Folders taken off the list get nothing more.
        assert!(mirror.set_folders(&folders[..1], &quiet()));
        mirror.send("x.adi".into(), "three".into());
        mirror.flush(Duration::from_secs(5));
        assert_eq!(std::fs::read_to_string(a.join("x.adi")).unwrap(), "three");
        assert_eq!(std::fs::read_to_string(b.join("x.adi")).unwrap(), "two");
        std::fs::remove_dir_all(&dir).ok();
    }
}
