//! Backups of the operator's database: whole copies, made while it's open, kept in a
//! folder of their own with the oldest removed past a set number.
//!
//! A backup is made when the database is opened, every hour it's open and when
//! QSOXchange closes, but only when the database has changed since the last one; and
//! whenever asked for. Each is a `.qsodb` in its own right, so going back to one is
//! opening it (or copying it over the database).

use chrono::{DateTime, Local, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupConfig {
    /// Back up by itself, as above; "Back up now" works either way.
    pub enabled: bool,
    /// Where backups go; empty is a Backups folder beside the database.
    pub folder: String,
    /// How many backups of a database to keep; the oldest beyond that are removed.
    pub keep: u32,
    /// With cloud backups connected: once a backup is in the cloud, keep only the newest on this computer.
    pub cloud_only: bool,
    /// Folders each log is also kept in as ADIF, rewritten as it changes (see `mirror`).
    pub adif_folders: Vec<String>,
}

impl Default for BackupConfig {
    fn default() -> Self {
        BackupConfig {
            enabled: true,
            folder: String::new(),
            keep: 20,
            cloud_only: false,
            adif_folders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BackupStatus {
    /// Where this database's backups go.
    pub folder: String,
    pub count: usize,
    /// The newest backup, and when it was made.
    pub latest: Option<String>,
    pub latest_time: Option<DateTime<Utc>>,
}

/// Where the backups of the database at `db` go.
pub fn folder(cfg: &BackupConfig, db: &Path) -> PathBuf {
    match cfg.folder.trim() {
        "" => db.parent().unwrap_or(Path::new(".")).join("Backups"),
        f => PathBuf::from(f),
    }
}

pub(crate) fn stem(db: &Path) -> String {
    db.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "QSOXchange".into())
}

/// Whether `name` is one of the backups of a database called `stem`: `<stem>-YYYYMMDD-HHMMSS.qsodb`.
pub(crate) fn is_backup_of(name: &str, stem: &str) -> bool {
    let Some(stamp) = name.strip_prefix(stem).and_then(|r| r.strip_prefix('-')).and_then(|r| r.strip_suffix(".qsodb"))
    else {
        return false;
    };
    stamp.len() == 15 && stamp.char_indices().all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

/// The backups of the database at `db`, oldest first (their names sort by time).
pub fn list(cfg: &BackupConfig, db: &Path) -> Vec<PathBuf> {
    let stem = stem(db);
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder(cfg, db))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| is_backup_of(n, &stem)))
        .collect();
    found.sort();
    found
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Whether the database has changed since its newest backup (or has none).
fn changed_since_backup(cfg: &BackupConfig, db: &Path) -> bool {
    let Some(newest) = list(cfg, db).pop() else {
        return true;
    };
    match (modified(db), modified(&newest)) {
        (Some(d), Some(b)) => d > b,
        _ => true,
    }
}

/// Back up the database at `db`: always if `force`, else only when backups are on and it
/// has changed since the last. Returns the new backup, if one was made.
pub fn back_up(cfg: &BackupConfig, db: &Path, force: bool) -> Result<Option<PathBuf>, String> {
    if !force && (!cfg.enabled || !changed_since_backup(cfg, db)) {
        return Ok(None);
    }
    let dir = folder(cfg, db);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut name = format!("{}-{}.qsodb", stem(db), Local::now().format("%Y%m%d-%H%M%S"));
    // Two in the same second (Back up now, twice): wait for the next.
    if dir.join(&name).exists() {
        std::thread::sleep(Duration::from_millis(1100));
        name = format!("{}-{}.qsodb", stem(db), Local::now().format("%Y%m%d-%H%M%S"));
    }
    let target = dir.join(&name);
    let tmp = dir.join(format!("{name}.part"));
    let _ = std::fs::remove_file(&tmp);
    // VACUUM INTO makes a consistent copy while the database is in use, waiting for any write to finish.
    let conn = Connection::open(db).map_err(|e| format!("{}: {e}", db.display()))?;
    conn.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])
        .map_err(|e| format!("Couldn't back up {}: {e}", db.display()))?;
    drop(conn);
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", target.display())
    })?;
    prune(cfg, db);
    Ok(Some(target))
}

/// Remove the oldest backups past the number to keep (at least one is always kept).
fn prune(cfg: &BackupConfig, db: &Path) {
    prune_to(cfg, db, cfg.keep);
}

/// Remove the oldest backups past `keep` (at least one is always kept).
pub(crate) fn prune_to(cfg: &BackupConfig, db: &Path, keep: u32) {
    let all = list(cfg, db);
    let keep = keep.max(1) as usize;
    if all.len() > keep {
        for old in &all[..all.len() - keep] {
            let _ = std::fs::remove_file(old);
        }
    }
}

pub fn status(cfg: &BackupConfig, db: &Path) -> BackupStatus {
    let all = list(cfg, db);
    let latest = all.last();
    BackupStatus {
        folder: folder(cfg, db).display().to_string(),
        count: all.len(),
        latest: latest.map(|p| p.display().to_string()),
        latest_time: latest.and_then(|p| modified(p)).map(DateTime::<Utc>::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qsoxchange-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn database(dir: &Path) -> PathBuf {
        let path = dir.join("Mine.qsodb");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (42);").unwrap();
        path
    }

    #[test]
    fn names() {
        assert!(is_backup_of("Mine-20261202-153000.qsodb", "Mine"));
        assert!(!is_backup_of("Mine-20261202-153000.qsodb.part", "Mine"));
        assert!(!is_backup_of("Mine-2026.qsodb", "Mine"));
        assert!(!is_backup_of("Other-20261202-153000.qsodb", "Mine"));
        assert!(!is_backup_of("Mine.qsodb", "Mine"));
    }

    #[test]
    fn backs_up_only_when_changed_and_keeps_a_few() {
        let dir = scratch("keep");
        let db = database(&dir);
        let cfg = BackupConfig { keep: 2, ..Default::default() };
        // The copy is a working database with the same contents.
        let first = back_up(&cfg, &db, false).unwrap().expect("a first backup");
        assert_eq!(first.parent().unwrap(), dir.join("Backups"));
        let n: i64 = Connection::open(&first).unwrap().query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 42);
        // Nothing has changed since: no new one, unless asked for.
        assert_eq!(back_up(&cfg, &db, false).unwrap(), None);
        back_up(&cfg, &db, true).unwrap().unwrap();
        back_up(&cfg, &db, true).unwrap().unwrap();
        // Only the two newest are kept.
        let all = list(&cfg, &db);
        assert_eq!(all.len(), 2);
        assert!(!all.contains(&first));
        assert_eq!(status(&cfg, &db).count, 2);
        // Off: none by itself, but asked for still works.
        let off = BackupConfig { enabled: false, ..cfg.clone() };
        std::thread::sleep(Duration::from_millis(20));
        Connection::open(&db).unwrap().execute("INSERT INTO t VALUES (1)", []).unwrap();
        assert_eq!(back_up(&off, &db, false).unwrap(), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_chosen_folder() {
        let dir = scratch("folder");
        let db = database(&dir);
        let cfg = BackupConfig { folder: dir.join("elsewhere").display().to_string(), ..Default::default() };
        let made = back_up(&cfg, &db, true).unwrap().unwrap();
        assert_eq!(made.parent().unwrap(), dir.join("elsewhere"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
