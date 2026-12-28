//! The operator's database: one `.qsodb` file holding all their logs, as N1MM's
//! does. Starting QSOXchange opens the database, then a log in it is chosen.
//!
//! Every log's contacts live in the one `qso` table, told apart by `log_id`.
//! Each open log gets its own connection to the file (`LogStore`), so listing,
//! creating and renaming logs never has to wait on the open one.

use crate::model::{LogSetup, Qso};
use crate::store::{self, COLUMNS, adif_json, err, time_str};
use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, ToSql, params, params_from_iter};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Written into database files, which tells them from single-log `.qsox` files.
const DB_TAG: &str = "qsoxchange-db";
/// Raised only when older versions can't safely use the file.
const DB_SCHEMA: i64 = 1;
/// How long a connection waits for another's write to finish.
const BUSY: Duration = Duration::from_secs(5);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    setup TEXT NOT NULL,
    created TEXT NOT NULL,
    opened TEXT,
    deleted INTEGER NOT NULL DEFAULT 0,
    uid TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS qso (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    log_id INTEGER NOT NULL REFERENCES log(id),
    time TEXT NOT NULL,
    call TEXT NOT NULL,
    band TEXT NOT NULL,
    mode TEXT NOT NULL,
    freq_khz REAL,
    sent_rst TEXT NOT NULL DEFAULT '',
    sent_nr TEXT NOT NULL DEFAULT '',
    sent_locator TEXT NOT NULL DEFAULT '',
    rcvd_rst TEXT NOT NULL DEFAULT '',
    rcvd_nr TEXT NOT NULL DEFAULT '',
    rcvd_locator TEXT NOT NULL DEFAULT '',
    operator TEXT NOT NULL DEFAULT '',
    deleted INTEGER NOT NULL DEFAULT 0,
    sent_exch TEXT NOT NULL DEFAULT '',
    rcvd_exch TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    qth TEXT NOT NULL DEFAULT '',
    comment TEXT NOT NULL DEFAULT '',
    dxcc INTEGER,
    qsl_sent TEXT NOT NULL DEFAULT '',
    qsl_rcvd TEXT NOT NULL DEFAULT '',
    lotw_sent TEXT NOT NULL DEFAULT '',
    lotw_rcvd TEXT NOT NULL DEFAULT '',
    eqsl_sent TEXT NOT NULL DEFAULT '',
    eqsl_rcvd TEXT NOT NULL DEFAULT '',
    adif TEXT NOT NULL DEFAULT '',
    record_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS qso_log_time ON qso(log_id, deleted, time);
CREATE INDEX IF NOT EXISTS qso_log_call ON qso(log_id, call);
CREATE INDEX IF NOT EXISTS qso_call ON qso(call);
";

const INSERT: &str = "INSERT INTO qso (time, call, band, mode, freq_khz, sent_rst, sent_nr, sent_locator,
                                       rcvd_rst, rcvd_nr, rcvd_locator, operator, sent_exch, rcvd_exch,
                                       name, qth, comment, dxcc, qsl_sent, qsl_rcvd, lotw_sent, lotw_rcvd,
                                       eqsl_sent, eqsl_rcvd, adif, log_id, record_id)
                      VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                              ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27)";

const UPDATE: &str = "UPDATE qso SET time = ?2, call = ?3, band = ?4, mode = ?5, freq_khz = ?6,
                          sent_rst = ?7, sent_nr = ?8, sent_locator = ?9, rcvd_rst = ?10,
                          rcvd_nr = ?11, rcvd_locator = ?12, operator = ?13,
                          sent_exch = ?14, rcvd_exch = ?15, name = ?16, qth = ?17, comment = ?18,
                          dxcc = ?19, qsl_sent = ?20, qsl_rcvd = ?21, lotw_sent = ?22,
                          lotw_rcvd = ?23, eqsl_sent = ?24, eqsl_rcvd = ?25, adif = ?26
                      WHERE id = ?1 AND log_id = ?27 AND deleted = 0";

/// What the chooser shows about a log.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LogInfo {
    pub id: i64,
    pub name: String,
    /// The contest or log type, e.g. "general".
    pub contest_id: String,
    pub station: String,
    /// Contacts in it, not counting deleted ones.
    pub qsos: i64,
    pub created: String,
    /// When it was last opened.
    pub opened: Option<String>,
    /// Pinned to the top of the list.
    pub pinned: bool,
}

/// Where the pinned logs are kept: the database's meta table, a list of log ids, so they go with the database and an
/// older QSOXchange (which doesn't know of pins) opens it as before.
const PINNED_KEY: &str = "pinned_logs";
const CHASE_KEY: &str = "chase_list";

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn connect(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    conn.busy_timeout(BUSY).map_err(err)?;
    Ok(conn)
}

/// This database's own random ID, the first part of every record ID made here.
const ORIGIN_KEY: &str = "origin_id";
/// The last number given out in a record ID made here.
const RECORD_NEXT_KEY: &str = "record_next";

/// A new random ID: 12 hex digits (48 bits), plenty to tell a few databases and devices apart.
fn random_id() -> String {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Record and log IDs, which a newer QSOXchange adds to a database it opens: an older one ignores the columns, and
/// contacts it adds get their IDs the next time a newer one opens the file. Returns this database's random ID.
fn ensure_ids(conn: &Connection) -> rusqlite::Result<String> {
    let has = |table: &str, column: &str| -> rusqlite::Result<bool> {
        let mut stmt = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?;
        stmt.exists([column])
    };
    let tx = conn.unchecked_transaction()?;
    if !has("qso", "record_id")? {
        tx.execute_batch("ALTER TABLE qso ADD COLUMN record_id TEXT NOT NULL DEFAULT ''")?;
    }
    if !has("log", "uid")? {
        tx.execute_batch("ALTER TABLE log ADD COLUMN uid TEXT NOT NULL DEFAULT ''")?;
    }
    tx.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS qso_record_id ON qso(record_id) WHERE record_id != '';
         CREATE TABLE IF NOT EXISTS paired_device (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             public_key TEXT NOT NULL,
             paired TEXT NOT NULL,
             unpaired TEXT
         );
         CREATE TABLE IF NOT EXISTS handoff_log (
             device_id TEXT NOT NULL,
             log_uid TEXT NOT NULL,
             log_id INTEGER NOT NULL,
             PRIMARY KEY (device_id, log_uid)
         );
         CREATE TABLE IF NOT EXISTS handoff_history (
             id INTEGER PRIMARY KEY,
             at TEXT NOT NULL,
             sent INTEGER NOT NULL,
             network INTEGER NOT NULL,
             other TEXT NOT NULL,
             log_name TEXT NOT NULL,
             contacts INTEGER,
             added INTEGER,
             repeats INTEGER,
             problem TEXT NOT NULL DEFAULT ''
         );",
    )?;
    let origin = match tx.query_row("SELECT value FROM meta WHERE key = ?1", [ORIGIN_KEY], |r| r.get::<_, String>(0)).optional()? {
        Some(id) => id,
        None => {
            let id = random_id();
            tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![ORIGIN_KEY, id])?;
            tx.execute("INSERT OR IGNORE INTO meta (key, value) VALUES (?1, '0')", [RECORD_NEXT_KEY])?;
            id
        }
    };
    // Contacts and logs with none yet: from before IDs, or added by an older QSOXchange since.
    let bare: Vec<i64> = {
        let mut stmt = tx.prepare("SELECT id FROM qso WHERE record_id = '' ORDER BY id")?;
        stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    if !bare.is_empty() {
        let first = reserve(&tx, bare.len() as i64)?;
        let mut set = tx.prepare("UPDATE qso SET record_id = ?2 WHERE id = ?1")?;
        for (n, id) in bare.iter().enumerate() {
            set.execute(params![id, format!("{origin}-{}", first + n as i64)])?;
        }
    }
    let logs: Vec<i64> = {
        let mut stmt = tx.prepare("SELECT id FROM log WHERE uid = ''")?;
        stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for id in logs {
        tx.execute("UPDATE log SET uid = ?2 WHERE id = ?1", params![id, random_id()])?;
    }
    tx.commit()?;
    Ok(origin)
}

/// Take the next `n` numbers of this database's record counter; returns the first.
fn reserve(conn: &Connection, n: i64) -> rusqlite::Result<i64> {
    let last: i64 = conn.query_row(
        "UPDATE meta SET value = CAST(value AS INTEGER) + ?2 WHERE key = ?1 RETURNING CAST(value AS INTEGER)",
        params![RECORD_NEXT_KEY, n],
        |r| r.get(0),
    )?;
    Ok(last - n + 1)
}

/// Each contact's record ID: the one it brought (from an ADIF file, say) unless that's already in this database, when
/// it's a copy and gets a new one; otherwise a new one.
fn assign_record_ids(conn: &Connection, origin: &str, qsos: &[&Qso]) -> rusqlite::Result<Vec<String>> {
    let mut ids: Vec<String> = Vec::with_capacity(qsos.len());
    {
        let mut taken = conn.prepare("SELECT 1 FROM qso WHERE record_id = ?1")?;
        for q in qsos {
            let id = q.details.record_id.trim();
            let free = !id.is_empty() && !ids.iter().any(|x| x == id) && !taken.exists([id])?;
            ids.push(if free { id.to_string() } else { String::new() });
        }
    }
    let new = ids.iter().filter(|x| x.is_empty()).count() as i64;
    if new > 0 {
        let mut n = reserve(conn, new)?;
        for id in ids.iter_mut().filter(|x| x.is_empty()) {
            *id = format!("{origin}-{n}");
            n += 1;
        }
    }
    Ok(ids)
}

pub struct Database {
    conn: Connection,
    path: PathBuf,
    /// This database's random ID, which starts the record IDs made here.
    origin: String,
}

impl Database {
    /// A new, empty database at `path`; its folder is made if need be. An existing
    /// file is never overwritten.
    pub fn create(path: &Path) -> Result<Self, String> {
        if path.exists() {
            return Err(format!("{} already exists", path.display()));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let conn = connect(path)?;
        conn.execute_batch(SCHEMA).map_err(err)?;
        let origin = ensure_ids(&conn).map_err(err)?;
        let db = Database { conn, path: path.to_path_buf(), origin };
        db.set_meta("app", DB_TAG)?;
        db.set_meta("schema", &DB_SCHEMA.to_string())?;
        db.set_meta("created", &now())?;
        Ok(db)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("{} does not exist", path.display()));
        }
        let conn = connect(path)?;
        let mut db = Database { conn, path: path.to_path_buf(), origin: String::new() };
        match db.meta("app").map_err(|_| "That isn't a QSOXchange database".to_string())?.as_deref() {
            Some(DB_TAG) => {}
            Some(store::APP_TAG) => {
                return Err("That's a single log file from an older version: import it into your database".into());
            }
            Some(store::OPENVKCL_TAG) => return Err(store::IS_OPENVKCL_LOG.into()),
            _ => return Err("That isn't a QSOXchange database".into()),
        }
        // For finding a call in every log at once; an older QSOXchange ignores it. Not made in a file that's read-only.
        let _ = db.conn.execute_batch("CREATE INDEX IF NOT EXISTS qso_call ON qso(call)");
        let version: i64 = db.meta("schema")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        if version > DB_SCHEMA {
            return Err("This database was made by a newer version of QSOXchange".into());
        }
        db.origin = ensure_ids(&db.conn).map_err(err)?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// This database's random ID: the first part of its record IDs, and its ID as a paired device.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// The connection, for the hand-off's own tables (`handoff`).
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// A log's own random ID.
    pub fn log_uid(&self, id: i64) -> Result<String, String> {
        self.conn
            .query_row("SELECT uid FROM log WHERE id = ?1 AND deleted = 0", [id], |r| r.get(0))
            .optional()
            .map_err(err)?
            .ok_or_else(|| "That log isn't in this database any more".to_string())
    }

    pub(crate) fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(err)
    }

    pub(crate) fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// The logs, most recently used first.
    pub fn logs(&self) -> Result<Vec<LogInfo>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.name, l.setup, l.created, l.opened,
                        (SELECT COUNT(*) FROM qso q WHERE q.log_id = l.id AND q.deleted = 0)
                 FROM log l WHERE l.deleted = 0
                 ORDER BY COALESCE(l.opened, l.created) DESC, l.id DESC",
            )
            .map_err(err)?;
        let rows = stmt
            .query_map([], |r| {
                let setup: String = r.get(2)?;
                let setup: Option<LogSetup> = serde_json::from_str(&setup).ok();
                Ok(LogInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    contest_id: setup.as_ref().map(|s| s.contest_id.clone()).unwrap_or_default(),
                    station: setup.map(|s| s.station.callsign).unwrap_or_default(),
                    created: r.get(3)?,
                    opened: r.get(4)?,
                    qsos: r.get(5)?,
                    pinned: false,
                })
            })
            .map_err(err)?;
        let mut logs = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
        // Pinned logs first, each group in the order they were last used.
        let pinned = self.pinned()?;
        for l in &mut logs {
            l.pinned = pinned.contains(&l.id);
        }
        logs.sort_by_key(|l| !l.pinned);
        Ok(logs)
    }

    /// The ids of the pinned logs.
    fn pinned(&self) -> Result<Vec<i64>, String> {
        Ok(self.meta(PINNED_KEY)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    /// Pin a log to the top of the list, or unpin it.
    pub fn pin_log(&self, id: i64, pin: bool) -> Result<(), String> {
        let mut ids = self.pinned()?;
        ids.retain(|&i| i != id);
        if pin {
            ids.push(id);
        }
        self.set_meta(PINNED_KEY, &serde_json::to_string(&ids).map_err(err)?)
    }

    /// Your note about a station (its own call: VK2ABC/P's is VK2ABC's), kept with every log in the database.
    pub fn call_note(&self, call: &str) -> Result<Option<String>, String> {
        self.meta(&format!("callnote:{}", crate::callsign::station(call)))
    }

    /// Keep a note about a station; an empty one removes it.
    pub fn set_call_note(&self, call: &str, note: &str) -> Result<(), String> {
        let key = format!("callnote:{}", crate::callsign::station(call));
        let note = note.trim();
        if note.is_empty() {
            self.conn.execute("DELETE FROM meta WHERE key = ?1", [key]).map(|_| ()).map_err(err)
        } else {
            self.set_meta(&key, note)
        }
    }

    /// The chase list, as the page keeps it (JSON): an empty list if there's none yet.
    pub fn chase(&self) -> Result<serde_json::Value, String> {
        Ok(self.meta(CHASE_KEY)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!([])))
    }

    pub fn set_chase(&self, list: &serde_json::Value) -> Result<(), String> {
        if !list.is_array() {
            return Err("A chase list is a list".into());
        }
        self.set_meta(CHASE_KEY, &list.to_string())
    }

    /// Each grid square (4 characters) worked on each band in any log here, and whether it was confirmed
    /// by LoTW or card.
    pub fn grids_worked(&self) -> Result<Vec<(String, String, bool)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                r#"SELECT DISTINCT UPPER(SUBSTR(TRIM(q.rcvd_locator), 1, 4)), q.band,
                          (UPPER(q.lotw_rcvd) = 'Y' OR UPPER(q.qsl_rcvd) = 'Y')
                   FROM qso q JOIN log l ON l.id = q.log_id
                   WHERE q.deleted = 0 AND l.deleted = 0 AND LENGTH(TRIM(q.rcvd_locator)) >= 4"#,
            )
            .map_err(err)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?))).map_err(err)?;
        let all = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
        Ok(all.into_iter().filter(|(g, _, _)| crate::geo::is_square(g)).collect())
    }

    /// The contacts made from park `reference`, in any log here: each station once per band, mode and UTC day.
    pub fn park_contacts(&self, reference: &str) -> Result<usize, String> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT q.call, q.band, q.mode, substr(q.time, 1, 10), q.sent_exch FROM qso q JOIN log l ON l.id = q.log_id
                 WHERE q.deleted = 0 AND l.deleted = 0 AND q.sent_exch LIKE ?1",
            )
            .map_err(err)?;
        let like = format!("%{reference}%");
        let rows = stmt
            .query_map([like], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))
            .map_err(err)?;
        let mut seen = std::collections::HashSet::new();
        for row in rows {
            let (call, band, mode, day, parks) = row.map_err(err)?;
            if crate::contest::rules::park_refs(&parks).unwrap_or_default().iter().any(|p| p == reference) {
                seen.insert((call.to_ascii_uppercase(), band, mode.to_ascii_uppercase(), day));
            }
        }
        Ok(seen.len())
    }

    /// The bands each of `calls` has been worked on, in any log here.
    pub fn bands_worked(&self, calls: &[String]) -> Result<Vec<Vec<String>>, String> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT DISTINCT q.band FROM qso q JOIN log l ON l.id = q.log_id
                 WHERE q.call = ?1 AND q.deleted = 0 AND l.deleted = 0 ORDER BY q.band",
            )
            .map_err(err)?;
        calls
            .iter()
            .map(|c| {
                let rows = stmt.query_map([c], |r| r.get(0)).map_err(err)?;
                rows.collect::<rusqlite::Result<Vec<String>>>().map_err(err)
            })
            .collect()
    }

    /// A new, empty log; returns its id.
    pub fn create_log(&self, name: &str, setup: &LogSetup) -> Result<i64, String> {
        let name = clean_name(name)?;
        let setup = serde_json::to_string(setup).map_err(err)?;
        self.conn
            .execute(
                "INSERT INTO log (name, setup, created, uid) VALUES (?1, ?2, ?3, ?4)",
                params![name, setup, now(), random_id()],
            )
            .map_err(err)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Open a log: its setup and a store for its contacts, which notes it as just used.
    pub fn open_log(&self, id: i64) -> Result<(LogStore, LogSetup, String), String> {
        let log = self.read_log(id)?;
        self.conn
            .execute("UPDATE log SET opened = ?2 WHERE id = ?1", params![id, now()])
            .map_err(err)?;
        Ok(log)
    }

    /// As `open_log`, without noting it as used.
    pub fn read_log(&self, id: i64) -> Result<(LogStore, LogSetup, String), String> {
        let (name, setup): (String, String) = self
            .conn
            .query_row("SELECT name, setup FROM log WHERE id = ?1 AND deleted = 0", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(err)?
            .ok_or("That log isn't in this database any more")?;
        let mut setup: LogSetup = serde_json::from_str(&setup).map_err(err)?;
        for bands in setup.bonus_bands.values_mut() {
            for b in bands.iter_mut() {
                *b = crate::bands::canonical(b);
            }
        }
        Ok((LogStore { conn: connect(&self.path)?, log_id: id, origin: self.origin.clone() }, setup, name))
    }

    /// The name last logged for `call` in any log here: the regulars' names in the field, where QRZ.com can't be
    /// reached.
    pub fn known_name(&self, call: &str) -> Result<Option<String>, String> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT qso.name FROM qso JOIN log ON log.id = qso.log_id
                 WHERE qso.call = ?1 AND qso.deleted = 0 AND log.deleted = 0 AND qso.name <> ''
                 ORDER BY qso.time DESC LIMIT 1",
            )
            .map_err(err)?;
        let mut rows = stmt.query([call]).map_err(err)?;
        Ok(rows.next().map_err(err)?.map(|r| r.get::<_, String>(0)).transpose().map_err(err)?)
    }

    /// What's been worked in every log here: each country (or, where none is stored, call), band and mode, whether
    /// it was confirmed by LoTW or card, as DXCC counts, and whether by LoTW.
    #[allow(clippy::type_complexity)]
    pub fn worked(&self) -> Result<Vec<(Option<u32>, String, String, String, bool, bool)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                r#"SELECT DISTINCT q.dxcc, CASE WHEN q.dxcc IS NULL THEN q.call ELSE '' END, q.band, q.mode,
                          (UPPER(q.lotw_rcvd) = 'Y' OR UPPER(q.qsl_rcvd) = 'Y'), UPPER(q.lotw_rcvd) = 'Y'
                   FROM qso q JOIN log l ON l.id = q.log_id
                   WHERE q.deleted = 0 AND l.deleted = 0 AND q.adif NOT LIKE '%"APP!_QSOX!_QTC"%' ESCAPE '!'"#,
            )
            .map_err(err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    /// Each band and mode `call` has been worked on in the logs other than `except`, and whether it was
    /// confirmed there by LoTW or card.
    pub fn call_history(&self, call: &str, except: i64) -> Result<Vec<(String, String, bool)>, String> {
        let mut stmt = self
            .conn
            .prepare_cached(
                r#"SELECT DISTINCT q.band, q.mode, (UPPER(q.lotw_rcvd) = 'Y' OR UPPER(q.qsl_rcvd) = 'Y')
                   FROM qso q JOIN log l ON l.id = q.log_id
                   WHERE q.call = ?1 AND q.log_id <> ?2 AND q.deleted = 0 AND l.deleted = 0
                     AND q.adif NOT LIKE '%"APP!_QSOX!_QTC"%' ESCAPE '!'"#,
            )
            .map_err(err)?;
        let rows = stmt.query_map(params![call, except], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn rename_log(&self, id: i64, name: &str) -> Result<(), String> {
        let name = clean_name(name)?;
        let n = self
            .conn
            .execute("UPDATE log SET name = ?2 WHERE id = ?1 AND deleted = 0", params![id, name])
            .map_err(err)?;
        (n > 0).then_some(()).ok_or_else(|| "That log isn't in this database any more".into())
    }

    /// Takes a log out of the list. Its contacts stay in the file, so it can be
    /// recovered, as a deleted contact can.
    pub fn delete_log(&self, id: i64) -> Result<(), String> {
        let n = self
            .conn
            .execute("UPDATE log SET deleted = 1 WHERE id = ?1 AND deleted = 0", [id])
            .map_err(err)?;
        (n > 0).then_some(()).ok_or_else(|| "That log isn't in this database any more".into())
    }

    /// A new log holding `qsos` (each marked deleted or not), all in one
    /// transaction; returns its id.
    pub fn import(&mut self, name: &str, setup: &LogSetup, qsos: &[(Qso, bool)]) -> Result<i64, String> {
        let name = clean_name(name)?;
        let setup = serde_json::to_string(setup).map_err(err)?;
        let tx = self.conn.transaction().map_err(err)?;
        tx.execute(
            "INSERT INTO log (name, setup, created, uid) VALUES (?1, ?2, ?3, ?4)",
            params![name, setup, now(), random_id()],
        )
        .map_err(err)?;
        let id = tx.last_insert_rowid();
        let record_ids = assign_record_ids(&tx, &self.origin, &qsos.iter().map(|(q, _)| q).collect::<Vec<_>>()).map_err(err)?;
        for ((q, deleted), record_id) in qsos.iter().zip(&record_ids) {
            let qso_id = insert_with(&tx, id, q, record_id).map_err(err)?;
            if *deleted {
                tx.execute("UPDATE qso SET deleted = 1 WHERE id = ?1", [qso_id]).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(id)
    }

    /// Import a single-log `.qsox` file (or an OpenVKCL `.ovkcl` log) as a new log.
    /// The file is read from a temporary copy, so it is left exactly as it was.
    pub fn import_file(
        &mut self,
        path: &Path,
        move_numbers: impl Fn(&LogSetup) -> bool,
    ) -> Result<(i64, String), String> {
        self.import_via(path, &std::env::temp_dir(), move_numbers)
    }

    /// `import_file`, with its scratch copy made in a folder of its own under `scratch_root`
    /// and removed afterwards, whatever happens.
    fn import_via(
        &mut self,
        path: &Path,
        scratch_root: &Path,
        move_numbers: impl Fn(&LogSetup) -> bool,
    ) -> Result<(i64, String), String> {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Imported log".into());
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = scratch_root.join(format!("qsoxchange-import-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(err)?;
        let copy = dir.join("log.qsox");
        let read = (|| {
            let (setup, qsos) = store::Store::read_single_log(path, &copy, move_numbers)?;
            self.import(&name, &setup, &qsos)
        })();
        std::fs::remove_dir_all(&dir).ok();
        read.map(|id| (id, name))
    }
}

fn clean_name(name: &str) -> Result<String, String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the log a name".into());
    }
    Ok(name.chars().take(80).collect())
}

/// The columns of a contact, in the order `INSERT` and `UPDATE` bind them
/// (UPDATE's first is the id).
fn values(q: &Qso) -> Vec<Box<dyn ToSql>> {
    let d = &q.details;
    vec![
        Box::new(time_str(&q.time)),
        Box::new(q.call.clone()),
        Box::new(crate::bands::canonical(&q.band)),
        Box::new(q.mode.clone()),
        Box::new(q.freq_khz),
        Box::new(q.sent_rst.clone()),
        Box::new(q.sent_nr.clone()),
        Box::new(q.sent_locator.clone()),
        Box::new(q.rcvd_rst.clone()),
        Box::new(q.rcvd_nr.clone()),
        Box::new(q.rcvd_locator.clone()),
        Box::new(q.operator.clone()),
        Box::new(q.sent_exch.clone()),
        Box::new(q.rcvd_exch.clone()),
        Box::new(d.name.clone()),
        Box::new(d.qth.clone()),
        Box::new(d.comment.clone()),
        Box::new(d.dxcc),
        Box::new(d.qsl_sent.clone()),
        Box::new(d.qsl_rcvd.clone()),
        Box::new(d.lotw_sent.clone()),
        Box::new(d.lotw_rcvd.clone()),
        Box::new(d.eqsl_sent.clone()),
        Box::new(d.eqsl_rcvd.clone()),
        Box::new(adif_json(d)),
    ]
}

fn insert_with(conn: &Connection, log_id: i64, q: &Qso, record_id: &str) -> rusqlite::Result<i64> {
    let mut v = values(q);
    v.push(Box::new(log_id));
    v.push(Box::new(record_id.to_string()));
    conn.execute(INSERT, params_from_iter(v.iter().map(|b| b.as_ref())))?;
    Ok(conn.last_insert_rowid())
}

fn update_with(conn: &Connection, log_id: i64, q: &Qso) -> Result<(), String> {
    let mut v: Vec<Box<dyn ToSql>> = vec![Box::new(q.id)];
    v.extend(values(q));
    v.push(Box::new(log_id));
    let n = conn.execute(UPDATE, params_from_iter(v.iter().map(|b| b.as_ref()))).map_err(err)?;
    if n == 0 {
        return Err(format!("QSO {} not found", q.id));
    }
    Ok(())
}

/// One log's contacts, in a database.
pub struct LogStore {
    conn: Connection,
    log_id: i64,
    /// The database's random ID, for the record IDs of contacts added here.
    origin: String,
}

impl LogStore {
    /// A note kept with this log (where the last LoTW fetch got to, say).
    pub fn note(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [format!("log:{}:{key}", self.log_id)], |r| r.get(0))
            .optional()
            .map_err(err)
    }

    /// Keep a note with this log; an empty value removes it.
    pub fn set_note(&self, key: &str, value: &str) -> Result<(), String> {
        let key = format!("log:{}:{key}", self.log_id);
        let done = if value.is_empty() {
            self.conn.execute("DELETE FROM meta WHERE key = ?1", [key])
        } else {
            self.conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
        };
        done.map(|_| ()).map_err(err)
    }

    pub fn save_setup(&self, setup: &LogSetup) -> Result<(), String> {
        let setup = serde_json::to_string(setup).map_err(err)?;
        self.conn
            .execute("UPDATE log SET setup = ?2 WHERE id = ?1", params![self.log_id, setup])
            .map(|_| ())
            .map_err(err)
    }

    pub fn qsos(&self) -> Result<Vec<Qso>, String> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {COLUMNS}, record_id FROM qso WHERE log_id = ?1 AND deleted = 0 ORDER BY time, id"))
            .map_err(err)?;
        let record_id_at = COLUMNS.split(',').count();
        let mut rows = stmt
            .query_map([self.log_id], |r| {
                let (mut q, adif) = store::row_to_qso_raw(r)?;
                q.details.record_id = r.get(record_id_at)?;
                Ok((q, adif))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
        // Each contact's other ADIF fields (imported ones carry a score of them), read on all
        // the computer's cores at once: on one, they're most of the time a big log takes.
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
        let chunk = rows.len().div_ceil(cores).max(2000);
        std::thread::scope(|s| {
            for part in rows.chunks_mut(chunk) {
                s.spawn(move || {
                    for (q, adif) in part {
                        q.details.adif = store::parse_adif_json(adif);
                    }
                });
            }
        });
        Ok(rows.into_iter().map(|(q, _)| q).collect())
    }

    /// Add a contact, setting its id and record ID.
    pub fn insert(&self, q: &mut Qso) -> Result<i64, String> {
        let tx = self.conn.unchecked_transaction().map_err(err)?;
        let record_id = assign_record_ids(&tx, &self.origin, &[q]).map_err(err)?.remove(0);
        q.id = insert_with(&tx, self.log_id, q, &record_id).map_err(err)?;
        tx.commit().map_err(err)?;
        q.details.record_id = record_id;
        Ok(q.id)
    }

    /// Insert many contacts in one transaction, setting each one's id and record ID.
    pub fn insert_all(&mut self, qsos: &mut [Qso]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(err)?;
        let record_ids = assign_record_ids(&tx, &self.origin, &qsos.iter().collect::<Vec<_>>()).map_err(err)?;
        for (q, record_id) in qsos.iter_mut().zip(record_ids) {
            q.id = insert_with(&tx, self.log_id, q, &record_id).map_err(err)?;
            q.details.record_id = record_id;
        }
        tx.commit().map_err(err)
    }

    pub fn update(&self, q: &Qso) -> Result<(), String> {
        update_with(&self.conn, self.log_id, q)
    }

    /// Add the contacts whose record IDs aren't in the database yet, in any log or deleted, in one transaction; returns
    /// how many were added. A hand-off sent twice adds nothing the second time.
    pub fn insert_new(&mut self, qsos: &mut Vec<Qso>) -> Result<usize, String> {
        {
            let mut known = self.conn.prepare("SELECT 1 FROM qso WHERE record_id = ?1").map_err(err)?;
            let mut fresh = Vec::with_capacity(qsos.len());
            for q in qsos.drain(..) {
                if q.details.record_id.is_empty() || !known.exists([&q.details.record_id]).map_err(err)? {
                    fresh.push(q);
                }
            }
            *qsos = fresh;
        }
        self.insert_all(qsos)?;
        Ok(qsos.len())
    }

    /// Save changes to many contacts in one transaction.
    pub fn update_all(&mut self, qsos: &[Qso]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(err)?;
        for q in qsos {
            update_with(&tx, self.log_id, q)?;
        }
        tx.commit().map_err(err)
    }

    /// Store DXCC numbers worked out for existing contacts, in one transaction.
    pub fn set_dxcc(&mut self, numbers: &[(i64, u32)]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(err)?;
        for (id, dxcc) in numbers {
            tx.execute(
                "UPDATE qso SET dxcc = ?2 WHERE id = ?1 AND log_id = ?3",
                params![id, dxcc, self.log_id],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    /// Several contacts deleted at once, all or none. They stay in the file, as one deleted alone does.
    pub fn delete_many(&self, ids: &[i64]) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction().map_err(err)?;
        {
            let mut stmt = tx
                .prepare("UPDATE qso SET deleted = 1 WHERE id = ?1 AND log_id = ?2")
                .map_err(err)?;
            for id in ids {
                stmt.execute(params![id, self.log_id]).map_err(err)?;
            }
        }
        tx.commit().map_err(err)
    }

    /// Deleted contacts stay in the file so a mistaken delete can be recovered.
    pub fn delete(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("UPDATE qso SET deleted = 1 WHERE id = ?1 AND log_id = ?2", params![id, self.log_id])
            .map(|_| ())
            .map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qsoxchange-db-{}-{}", std::process::id(), name));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn setup(contest: &str, call: &str) -> LogSetup {
        serde_json::from_str(&format!(
            r#"{{"contest_id":"{contest}","start":"2026-08-15T03:00:00Z","station":{{"callsign":"{call}"}}}}"#
        ))
        .unwrap()
    }

    fn qso(call: &str, minute: u32) -> Qso {
        serde_json::from_str(&format!(
            r#"{{"id":0,"time":"2026-08-15T03:{minute:02}:00Z","call":"{call}","band":"20m","mode":"SSB","sent_rst":"59","rcvd_rst":"59"}}"#
        ))
        .unwrap()
    }

    #[test]
    fn logs_in_one_database_stay_apart() {
        let d = dir("apart");
        let path = d.join("me.qsodb");
        let db = Database::create(&path).unwrap();
        assert!(Database::create(&path).is_err(), "never overwrites");
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        let b = db.create_log("Shires 2026", &setup("wia-vkshires", "VK2YI")).unwrap();

        let (mut sa, _, name) = db.open_log(a).unwrap();
        assert_eq!(name, "General");
        let (mut sb, _, _) = db.open_log(b).unwrap();
        let mut one = [qso("JA1AA", 0), qso("W1AW", 1)];
        sa.insert_all(&mut one).unwrap();
        let mut two = [qso("ZL2BRG", 5)];
        sb.insert_all(&mut two).unwrap();

        assert_eq!(sa.qsos().unwrap().iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["JA1AA", "W1AW"]);
        assert_eq!(sb.qsos().unwrap().iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["ZL2BRG"]);
        // One log can't touch the other's contacts.
        assert!(sa.update(&two[0]).is_err());
        sa.delete(two[0].id).unwrap();
        assert_eq!(sb.qsos().unwrap().len(), 1);
        // Each one's own: edited and deleted as usual.
        let mut edited = one[0].clone();
        edited.call = "JA9ZZ".into();
        sa.update(&edited).unwrap();
        sa.delete(one[1].id).unwrap();
        assert_eq!(sa.qsos().unwrap().iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["JA9ZZ"]);
        sa.set_dxcc(&[(one[0].id, 339), (two[0].id, 1)]).unwrap();
        assert_eq!(sa.qsos().unwrap()[0].details.dxcc, Some(339));
        assert_eq!(sb.qsos().unwrap()[0].details.dxcc, None);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_note_about_a_station_is_kept_for_it_wherever_it_operates() {
        let d = dir("callnote");
        let db = Database::create(&d.join("me.qsodb")).unwrap();
        assert_eq!(db.call_note("VK3ABC").unwrap(), None);
        db.set_call_note("vk3abc", "  Club president, likes CW  ").unwrap();
        assert_eq!(db.call_note("VK3ABC/P").unwrap().as_deref(), Some("Club president, likes CW"));
        assert_eq!(db.call_note("ZL/VK3ABC").unwrap().as_deref(), Some("Club president, likes CW"));
        assert_eq!(db.call_note("VK3ABD").unwrap(), None);
        db.set_call_note("VK3ABC", " ").unwrap();
        assert_eq!(db.call_note("VK3ABC").unwrap(), None, "an empty note takes it out");
    }

    #[test]
    fn knows_a_name_from_any_log() {
        let d = dir("names");
        let db = Database::create(&d.join("me.qsodb")).unwrap();
        let home = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        let park = db.create_log("Park", &setup("pota", "VK2YI")).unwrap();
        let (mut h, _, _) = db.open_log(home).unwrap();
        let mut older = qso("VK3AAA", 1);
        older.details.name = "Bob".into();
        let mut newer = qso("VK3AAA", 9);
        newer.details.name = "Robert".into();
        let mut gone = qso("VK4BBB", 2);
        gone.details.name = "Deleted".into();
        h.insert_all(&mut [older, newer, gone.clone()]).unwrap();
        // The newest name, from the home log, for the park log.
        assert_eq!(db.known_name("VK3AAA").unwrap().as_deref(), Some("Robert"));
        let _ = db.open_log(park).unwrap();
        assert_eq!(db.known_name("VK9XX").unwrap(), None);
        // Not from a deleted contact, nor a deleted log.
        let (h2, _, _) = db.open_log(home).unwrap();
        let ids: Vec<i64> = h2.qsos().unwrap().iter().filter(|q| q.call == "VK4BBB").map(|q| q.id).collect();
        h2.delete(ids[0]).unwrap();
        assert_eq!(db.known_name("VK4BBB").unwrap(), None);
        db.delete_log(home).unwrap();
        assert_eq!(db.known_name("VK3AAA").unwrap(), None);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn lists_renames_and_deletes_logs() {
        let d = dir("list");
        let db = Database::create(&d.join("me.qsodb")).unwrap();
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        let b = db.create_log("  CQWW CW  ", &setup("cqww", "VK2YI")).unwrap();
        assert!(db.create_log("   ", &setup("general", "VK2YI")).is_err());
        std::thread::sleep(Duration::from_millis(5));
        let (mut s, _, _) = db.open_log(a).unwrap();
        s.insert_all(&mut [qso("JA1AA", 0), qso("W1AW", 1)]).unwrap();
        // Most recently opened first, with its contacts counted.
        let logs = db.logs().unwrap();
        assert_eq!(logs.iter().map(|l| (l.name.as_str(), l.qsos)).collect::<Vec<_>>(), [("General", 2), ("CQWW CW", 0)]);
        assert_eq!((logs[0].contest_id.as_str(), logs[0].station.as_str()), ("general", "VK2YI"));
        db.rename_log(b, "CQWW CW 2026").unwrap();
        db.delete_log(a).unwrap();
        let logs = db.logs().unwrap();
        assert_eq!(logs.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["CQWW CW 2026"]);
        assert!(db.open_log(a).is_err());
        assert!(db.delete_log(a).is_err());
        // Setup changes are kept with the log.
        let (store, _, _) = db.open_log(b).unwrap();
        let mut changed = setup("cqww", "VK2YI");
        changed.station.callsign = "VK2ABC".into();
        store.save_setup(&changed).unwrap();
        assert_eq!(db.open_log(b).unwrap().1.station.callsign, "VK2ABC");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn pinned_logs_come_first_and_stay_with_the_database() {
        let d = dir("pins");
        let path = d.join("me.qsodb");
        let db = Database::create(&path).unwrap();
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        let b = db.create_log("CQWW CW", &setup("cqww", "VK2YI")).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        let c = db.create_log("POTA", &setup("general", "VK2YI")).unwrap();
        let names = |db: &Database| db.logs().unwrap().iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&db), ["POTA", "CQWW CW", "General"], "newest first");
        db.pin_log(a, true).unwrap();
        assert_eq!(names(&db), ["General", "POTA", "CQWW CW"], "pinned first");
        drop(db);
        // Opened again: still pinned. Unpinned: back in its place.
        let db = Database::open(&path).unwrap();
        assert!(db.logs().unwrap()[0].pinned);
        db.pin_log(a, false).unwrap();
        assert_eq!(names(&db), ["POTA", "CQWW CW", "General"]);
        let _ = (b, c);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn imports_an_openvkcl_log() {
        let d = dir("ovkcl");
        let old = d.join("logbook.ovkcl");
        let mut s = Store::create(&old, &setup("wia-rd", "VK2YI")).unwrap();
        s.insert_all(&mut [qso("JA1AA", 0)]).unwrap();
        drop(s);
        // What OpenVKCL writes: the same file, tagged as its own.
        Connection::open(&old).unwrap().execute("UPDATE meta SET value = 'openvkcl' WHERE key = 'app'", []).unwrap();
        let mut db = Database::create(&d.join("me.qsodb")).unwrap();
        let (id, name) = db.import_file(&old, |_| false).unwrap();
        assert_eq!(name, "logbook");
        assert_eq!(db.open_log(id).unwrap().0.qsos().unwrap().len(), 1);
        // The OpenVKCL log is still tagged as OpenVKCL's.
        let tag: String = Connection::open(&old).unwrap().query_row("SELECT value FROM meta WHERE key = 'app'", [], |r| r.get(0)).unwrap();
        assert_eq!(tag, "openvkcl");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn opens_only_databases() {
        let d = dir("only");
        let single = d.join("old.qsox");
        Store::create(&single, &setup("general", "VK2YI")).unwrap();
        assert!(Database::open(&single).err().unwrap().contains("import it"));
        let junk = d.join("junk.qsodb");
        std::fs::write(&junk, b"not a database").unwrap();
        assert!(Database::open(&junk).is_err());
        assert!(Database::open(&d.join("missing.qsodb")).is_err());
        let ok = d.join("me.qsodb");
        Database::create(&ok).unwrap();
        assert!(Database::open(&ok).is_ok());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn imports_an_old_log_file_and_leaves_it_alone() {
        let d = dir("import");
        let single = d.join("logbook-VK2YI.qsox");
        let mut old = Store::create(&single, &setup("general", "VK2YI")).unwrap();
        old.insert_all(&mut [qso("JA1AA", 0), qso("W1AW", 1), qso("ZL2BRG", 2)]).unwrap();
        old.delete(2).unwrap();
        drop(old);
        let before = std::fs::read(&single).unwrap();

        let mut db = Database::create(&d.join("me.qsodb")).unwrap();
        let (id, name) = db.import_file(&single, |_| false).unwrap();
        assert_eq!(name, "logbook-VK2YI");
        let (store, loaded, _) = db.open_log(id).unwrap();
        assert_eq!(loaded.station.callsign, "VK2YI");
        // The deleted contact is hidden, but kept in the database so it can be recovered.
        assert_eq!(store.qsos().unwrap().iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["JA1AA", "ZL2BRG"]);
        let all: i64 = Connection::open(db.path()).unwrap().query_row("SELECT COUNT(*) FROM qso", [], |r| r.get(0)).unwrap();
        assert_eq!(all, 3);
        // The original is byte for byte as it was.
        assert_eq!(std::fs::read(&single).unwrap(), before);
        // And the scratch copy is gone, whether the import worked or not.
        let scratch = d.join("scratch");
        std::fs::create_dir_all(&scratch).unwrap();
        db.import_via(&single, &scratch, |_| false).unwrap();
        std::fs::write(d.join("bad.qsox"), b"nope").unwrap();
        assert!(db.import_via(&d.join("bad.qsox"), &scratch, |_| false).is_err());
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0, "scratch folders left behind");
        // A database or a stray file isn't a log to import.
        assert!(db.import_file(&d.join("me.qsodb"), |_| false).err().unwrap().contains("database"));
        std::fs::write(d.join("x.qsox"), b"nope").unwrap();
        assert!(db.import_file(&d.join("x.qsox"), |_| false).is_err());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    #[ignore]
    fn imports_the_real_log() {
        use std::time::Instant;
        let src = PathBuf::from(std::env::var("REALLOG").unwrap());
        let d = dir("real");
        let before = std::fs::read(&src).unwrap();
        let mut db = Database::create(&d.join("me.qsodb")).unwrap();
        let t = Instant::now();
        let (id, name) = db.import_file(&src, |_| false).unwrap();
        eprintln!("T imported {name} in {:?}", t.elapsed());
        let t = Instant::now();
        let (store, setup, _) = db.open_log(id).unwrap();
        let qsos = store.qsos().unwrap();
        eprintln!("T opened it again in {:?}: {} contacts, station {}", t.elapsed(), qsos.len(), setup.station.callsign);
        let info = db.logs().unwrap();
        eprintln!("T chooser: {:?}", info.iter().map(|l| (l.name.clone(), l.qsos)).collect::<Vec<_>>());
        let all: i64 = Connection::open(db.path()).unwrap().query_row("SELECT COUNT(*) FROM qso", [], |r| r.get(0)).unwrap();
        eprintln!("T rows in the database: {all} (live + deleted)");
        assert_eq!(std::fs::read(&src).unwrap(), before, "the original is untouched");
        eprintln!("T database file is {} bytes; original {} bytes", std::fs::metadata(d.join("me.qsodb")).unwrap().len(), before.len());
        std::fs::remove_dir_all(d).ok();
    }

    fn record_ids(store: &LogStore) -> Vec<String> {
        store.qsos().unwrap().into_iter().map(|q| q.details.record_id).collect()
    }

    #[test]
    fn every_contact_gets_its_own_record_id_and_keeps_it() {
        let d = dir("record-ids");
        let db = Database::create(&d.join("me.qsodb")).unwrap();
        assert_eq!(db.origin.len(), 12, "a random ID for this database");
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        let b = db.create_log("Park", &setup("pota", "VK2YI")).unwrap();
        let (mut sa, _, _) = db.open_log(a).unwrap();
        let (sb, _, _) = db.open_log(b).unwrap();
        let mut two = [qso("JA1AA", 0), qso("W1AW", 1)];
        sa.insert_all(&mut two).unwrap();
        let mut third = qso("ZL2BRG", 2);
        sb.insert(&mut third).unwrap();
        let third = third.id;
        let o = &db.origin;
        assert_eq!(record_ids(&sa), [format!("{o}-1"), format!("{o}-2")]);
        assert_eq!(two[0].details.record_id, format!("{o}-1"), "insert_all hands it back");
        assert_eq!(record_ids(&sb), [format!("{o}-3")], "one counter for every log");
        // An edit keeps it, whatever the edit says.
        let mut edited = sa.qsos().unwrap()[0].clone();
        edited.call = "JA9ZZ".into();
        edited.details.record_id = String::new();
        sa.update(&edited).unwrap();
        assert_eq!(record_ids(&sa)[0], format!("{o}-1"));
        // A deleted contact keeps its number: the next one is new.
        sb.delete(third).unwrap();
        let mut fourth = qso("VK3AAA", 3);
        sb.insert(&mut fourth).unwrap();
        assert_eq!(record_ids(&sb), [format!("{o}-4")]);
        assert_eq!(fourth.details.record_id, format!("{o}-4"), "insert hands it back too, for the log in memory");
        // Each log has its own random ID too.
        let uids: Vec<String> =
            db.conn.prepare("SELECT uid FROM log ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(uids.len(), 2);
        assert!(uids.iter().all(|u| u.len() == 12) && uids[0] != uids[1]);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_contact_brings_its_record_id_unless_its_a_copy() {
        let d = dir("brought-ids");
        let mut db = Database::create(&d.join("me.qsodb")).unwrap();
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        let (mut sa, _, _) = db.open_log(a).unwrap();
        let mut from_afar = qso("JA1AA", 0);
        from_afar.details.record_id = "0a1b2c3d4e5f-7".into();
        let mut rows = [from_afar.clone(), from_afar.clone()];
        sa.insert_all(&mut rows).unwrap();
        let o = db.origin.clone();
        // The second is a copy within the same file: a new ID for it.
        assert_eq!(record_ids(&sa), ["0a1b2c3d4e5f-7".to_string(), format!("{o}-1")]);
        // Imported again, as a new log: copies, so new IDs.
        let b = db.import("Again", &setup("general", "VK2YI"), &[(from_afar, false)]).unwrap();
        let (sb, _, _) = db.open_log(b).unwrap();
        assert_eq!(record_ids(&sb), [format!("{o}-2")]);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn contacts_from_before_record_ids_get_them_when_opened() {
        let d = dir("old-ids");
        let path = d.join("me.qsodb");
        let db = Database::create(&path).unwrap();
        let a = db.create_log("General", &setup("general", "VK2YI")).unwrap();
        drop(db);
        // As an older QSOXchange left it: no ID columns, no IDs, contacts it added.
        let old = Connection::open(&path).unwrap();
        old.execute_batch(
            "DROP INDEX qso_record_id; ALTER TABLE qso DROP COLUMN record_id; ALTER TABLE log DROP COLUMN uid;
             DELETE FROM meta WHERE key IN ('origin_id', 'record_next');",
        )
        .unwrap();
        let old_insert = |call: &str| {
            old.execute(
                "INSERT INTO qso (log_id, time, call, band, mode) VALUES (?1, '2026-08-15T03:00:00Z', ?2, '20m', 'SSB')",
                params![a, call],
            )
            .unwrap();
        };
        old_insert("JA1AA");
        old_insert("W1AW");

        let db = Database::open(&path).unwrap();
        let o = db.origin.clone();
        let (s, _, _) = db.open_log(a).unwrap();
        assert_eq!(record_ids(&s), [format!("{o}-1"), format!("{o}-2")]);
        drop((s, db));
        // An older QSOXchange adds one more: the columns are there now, and it leaves it without an ID.
        old_insert("ZL2BRG");
        let db = Database::open(&path).unwrap();
        assert_eq!(db.origin, o, "the same database, the same ID");
        let (s, _, _) = db.open_log(a).unwrap();
        assert_eq!(record_ids(&s), [format!("{o}-1"), format!("{o}-2"), format!("{o}-3")]);
        let uid: String = db.conn.query_row("SELECT uid FROM log WHERE id = ?1", [a], |r| r.get(0)).unwrap();
        assert_eq!(uid.len(), 12);
        std::fs::remove_dir_all(d).ok();
    }

}
