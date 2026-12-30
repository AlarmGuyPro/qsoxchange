//! Logging on another device and handing the contacts to the desktop (#14).
//!
//! The desktop owns the log. A remote (a laptop now, a phone later) is paired with it once: the remote's ID is its
//! database's own random ID (`Database::origin`, the first part of every record ID it makes), and it makes an Ed25519
//! key whose public half the desktop keeps. The remote then hands its contacts over as an ADIF file whose header names
//! the remote and the log and carries a signature over the rest. The desktop takes a file only from a device paired
//! with it, and only contacts whose record IDs it hasn't got, so a hand-off sent twice adds nothing.
//!
//! A remote never uploads to LoTW, eQSL, Club Log or QRZ: the desktop does, once it has the contacts.

use crate::contest::def::ContestDef;
use crate::db::{Database, LogStore};
use crate::dxcc::Cty;
use crate::model::{LogSetup, Qso};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{SecondsFormat, Utc};
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a remote keeps the desktop it's paired with (the database's meta table).
const PAIRED_WITH_KEY: &str = "paired_with";

/// Header fields of a hand-off file.
const HANDOFF: &str = "APP_QSOX_HANDOFF";
const DEVICE_ID: &str = "APP_QSOX_DEVICE_ID";
const DEVICE_NAME: &str = "APP_QSOX_DEVICE_NAME";
const LOG_ID: &str = "APP_QSOX_LOG_ID";
const LOG_NAME: &str = "APP_QSOX_LOG_NAME";
const LOG_SETUP: &str = "APP_QSOX_LOG_SETUP";
const SIGNATURE: &str = "APP_QSOX_SIGNATURE";
/// The hand-off format's version: a desktop refuses a newer one rather than misread it.
const FORMAT: &str = "1";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// A remote's side of a pairing: the desktop it hands contacts to, and its own signing key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PairedWith {
    /// The desktop database's ID and the name it goes by.
    pub desktop_id: String,
    pub desktop_name: String,
    /// What this device is called on the desktop's list.
    pub device_name: String,
    /// This device's Ed25519 key (PKCS#8, base64). Only the public half ever leaves it.
    pub key: String,
    /// Where the desktop was reached, for sending straight to it (empty if paired by file).
    #[serde(default)]
    pub address: String,
    /// The desktop's own public key (base64), for knowing it's the desktop that answers (empty if paired by file).
    #[serde(default)]
    pub desktop_key: String,
    pub paired: String,
}

/// A device paired with this desktop.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub paired: String,
    /// When it was unpaired: its hand-offs are refused from then on.
    pub unpaired: Option<String>,
}

/// A new signing key for a device being paired (PKCS#8, base64), and its public half (base64), for the desktop.
pub fn new_key() -> Result<(String, String), String> {
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| "Couldn't make a key".to_string())?;
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).map_err(|_| "Couldn't make a key".to_string())?;
    Ok((B64.encode(pkcs8.as_ref()), B64.encode(pair.public_key().as_ref())))
}

pub(crate) fn key_pair(key: &str) -> Result<Ed25519KeyPair, String> {
    let pkcs8 = B64.decode(key).map_err(|_| "This device's key is damaged: pair it again".to_string())?;
    Ed25519KeyPair::from_pkcs8(&pkcs8).map_err(|_| "This device's key is damaged: pair it again".to_string())
}

/// Where the desktop keeps its own signing key, made the first time a device pairs with it over the network.
const DESKTOP_KEY: &str = "handoff_desktop_key";

/// On the desktop: its own signing key (PKCS#8, base64) and the public half (base64), made the first time.
pub fn desktop_key(db: &Database) -> Result<(String, String), String> {
    if let Some(key) = db.meta(DESKTOP_KEY)?.filter(|k| !k.is_empty()) {
        let public = B64.encode(key_pair(&key)?.public_key().as_ref());
        return Ok((key, public));
    }
    let (key, public) = new_key()?;
    db.set_meta(DESKTOP_KEY, &key)?;
    Ok((key, public))
}

/// Sign `message` with a key from `new_key` (base64 signature).
pub fn sign(key: &str, message: &[u8]) -> Result<String, String> {
    Ok(B64.encode(key_pair(key)?.sign(message).as_ref()))
}

/// Whether `signature` (base64) is `public_key`'s (base64) over `message`.
pub fn verify(public_key: &str, message: &[u8], signature: &str) -> bool {
    match (B64.decode(public_key.trim()), B64.decode(signature.trim())) {
        (Ok(k), Ok(sig)) => UnparsedPublicKey::new(&ED25519, &k).verify(message, &sig).is_ok(),
        _ => false,
    }
}

/// On the desktop: a paired (not unpaired) device's public key.
pub fn device_key(db: &Database, id: &str) -> Result<Option<String>, String> {
    db.conn()
        .query_row("SELECT public_key FROM paired_device WHERE id = ?1 AND unpaired IS NULL", [id], |r| r.get(0))
        .optional()
        .map_err(err)
}

/// On the desktop: every device's public key, paired or not (for the report to leave out).
pub fn device_keys(db: &Database) -> Result<Vec<String>, String> {
    let mut stmt = db.conn().prepare("SELECT public_key FROM paired_device").map_err(err)?;
    stmt.query_map([], |r| r.get(0)).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)
}

/// On the remote: who it's paired with, if anyone.
pub fn paired_with(db: &Database) -> Result<Option<PairedWith>, String> {
    db.meta(PAIRED_WITH_KEY)?.map(|v| serde_json::from_str(&v).map_err(err)).transpose()
}

/// On the remote: keep a pairing (replacing any earlier one).
pub fn set_paired_with(db: &Database, paired: &PairedWith) -> Result<(), String> {
    db.set_meta(PAIRED_WITH_KEY, &serde_json::to_string(paired).map_err(err)?)
}

/// Why two computers with one database (a copy of the main logger's, say) can't pair: their record IDs would clash.
pub const SAME_DATABASE: &str = "That computer has a copy of this database, so the two can't pair: their contacts \
     would get the same record IDs. On the field logger, start a database of its own (Log › New database…) and pair again";

/// On the desktop: pair a device, by its ID, name and public key (base64). Pairing a device again replaces its key.
pub fn pair_device(db: &Database, id: &str, name: &str, public_key: &str) -> Result<(), String> {
    let id = id.trim();
    if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("That isn't a QSOXchange device ID".into());
    }
    if id == db.origin() {
        return Err(SAME_DATABASE.into());
    }
    let raw = B64.decode(public_key.trim()).map_err(|_| "That isn't a device key".to_string())?;
    if raw.len() != 32 {
        return Err("That isn't a device key".into());
    }
    let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    let name = if name.trim().is_empty() { format!("Device {id}") } else { name.trim().to_string() };
    db.conn()
        .execute(
            "INSERT INTO paired_device (id, name, public_key, paired) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, public_key = excluded.public_key,
                                           paired = excluded.paired, unpaired = NULL",
            params![id, name, B64.encode(&raw), now()],
        )
        .map(|_| ())
        .map_err(err)
}

/// On the desktop: unpair a device (a lost phone, say). Its hand-offs are refused from now on; what it handed over
/// before stays.
pub fn unpair_device(db: &Database, id: &str) -> Result<(), String> {
    db.conn()
        .execute("UPDATE paired_device SET unpaired = ?2 WHERE id = ?1 AND unpaired IS NULL", params![id, now()])
        .map(|_| ())
        .map_err(err)
}

/// On the desktop: the devices paired with it, newest first, unpaired ones included.
pub fn paired_devices(db: &Database) -> Result<Vec<PairedDevice>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, name, paired, unpaired FROM paired_device ORDER BY paired DESC")
        .map_err(err)?;
    stmt.query_map([], |r| Ok(PairedDevice { id: r.get(0)?, name: r.get(1)?, paired: r.get(2)?, unpaired: r.get(3)? }))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

pub(crate) fn field(out: &mut String, name: &str, value: &str) {
    out.push_str(&format!("<{name}:{}>{value} ", value.len()));
}

/// On the remote: one log's contacts as a signed hand-off file. Deleted contacts aren't in `qsos` (a log store gives
/// only the ones kept), so they're left out.
pub fn write(
    db: &Database,
    log_id: i64,
    log_name: &str,
    def: &ContestDef,
    setup: &LogSetup,
    qsos: &[Qso],
    cty: &Cty,
    version: &str,
) -> Result<String, String> {
    let paired = paired_with(db)?.ok_or("Pair this device with your desktop first")?;
    // Only this device's own contacts: another field logger's, shared with it in the field (#47), go home from that
    // one, so each reaches the main logger once, from the device that logged it.
    let own: Vec<Qso> = qsos.iter().filter(|q| crate::field_share::own(db.origin(), q)).cloned().collect();
    let adif = crate::export::adif::render(def, setup, &own, cty, version);
    let eoh = adif.find("<EOH>").ok_or("No ADIF header")?;
    let mut head = String::new();
    field(&mut head, HANDOFF, FORMAT);
    field(&mut head, DEVICE_ID, db.origin());
    field(&mut head, DEVICE_NAME, &paired.device_name);
    field(&mut head, LOG_ID, &db.log_uid(log_id)?);
    field(&mut head, LOG_NAME, log_name);
    field(&mut head, LOG_SETUP, &serde_json::to_string(setup).map_err(err)?);
    head.push('\n');
    let unsigned = format!("{}{head}{}", &adif[..eoh], &adif[eoh..]);
    let signature = B64.encode(key_pair(&paired.key)?.sign(unsigned.as_bytes()).as_ref());
    let mut sig = String::new();
    field(&mut sig, SIGNATURE, &signature);
    let at = eoh + head.len();
    Ok(format!("{}{sig}{}", &unsigned[..at], &unsigned[at..]))
}

/// The header fields of an ADIF file (before `<EOH>`), by upper-case name.
pub(crate) fn header_fields(text: &str) -> BTreeMap<String, String> {
    let head = &text[..text.to_ascii_uppercase().find("<EOH>").unwrap_or(0)];
    crate::import::parse(format!("<EOH>{head}<EOR>").as_bytes()).into_iter().next().unwrap_or_default()
}

/// What a hand-off file says about itself, once it's checked: from a device paired with this desktop, signed by it,
/// and not changed since.
#[derive(Debug, Clone, Serialize)]
pub struct Incoming {
    pub device_id: String,
    pub device_name: String,
    pub log_uid: String,
    pub log_name: String,
    #[serde(skip)]
    pub setup: LogSetup,
    /// The log the device's log went into before, if it has: it goes there again without asking.
    pub log_id: Option<i64>,
}

/// On the desktop: check a hand-off file and say what's in it.
/// The sending device's name from a hand-off's header, unchecked; for
/// telling the person who a refused hand-off claimed to be from.
pub fn inspect_device_name(text: &str) -> String {
    header_fields(text).get(DEVICE_NAME).cloned().unwrap_or_default()
}

pub fn inspect(db: &Database, text: &str) -> Result<Incoming, String> {
    let head = header_fields(text);
    let get = |k: &str| head.get(k).cloned().unwrap_or_default();
    match get(HANDOFF).as_str() {
        "" if crate::field_share::is_share(text) => {
            return Err("Those are a field logger's contacts for another field logger: they reach this computer in the \
                        hand-off from the device that logged them"
                .into());
        }
        "" => return Err("That isn't a QSOXchange hand-off file: import it as ADIF instead".into()),
        FORMAT => {}
        _ => return Err("That hand-off file is from a newer QSOXchange: update this one first".into()),
    }
    let device_id = get(DEVICE_ID);
    let key: Option<(String, Option<String>)> = db
        .conn()
        .query_row("SELECT public_key, unpaired FROM paired_device WHERE id = ?1", [&device_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(err)?;
    let device_name = get(DEVICE_NAME);
    let public_key = match key {
        None => return Err(format!("“{device_name}” isn't paired with this computer: pair it first")),
        Some((_, Some(_))) => return Err(format!("“{device_name}” was unpaired from this computer")),
        Some((k, None)) => B64.decode(k).map_err(err)?,
    };
    let signature = get(SIGNATURE);
    let mut sig = String::new();
    field(&mut sig, SIGNATURE, &signature);
    let at = text.find(&sig).ok_or("That hand-off file isn't signed")?;
    let unsigned = format!("{}{}", &text[..at], &text[at + sig.len()..]);
    let signature = B64.decode(&signature).map_err(|_| "That hand-off file's signature is damaged".to_string())?;
    UnparsedPublicKey::new(&ED25519, &public_key)
        .verify(unsigned.as_bytes(), &signature)
        .map_err(|_| "That hand-off file was changed after it was made, or isn't from that device".to_string())?;
    let setup: LogSetup = serde_json::from_str(&get(LOG_SETUP)).map_err(|_| "That hand-off file's log setup is damaged".to_string())?;
    let log_uid = get(LOG_ID);
    let log_id: Option<i64> = db
        .conn()
        .query_row(
            "SELECT h.log_id FROM handoff_log h JOIN log l ON l.id = h.log_id AND l.deleted = 0
             WHERE h.device_id = ?1 AND h.log_uid = ?2",
            params![device_id, log_uid],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    Ok(Incoming { device_id, device_name, log_uid, log_name: get(LOG_NAME), setup, log_id })
}

/// Where a hand-off's contacts go, the first time its log arrives.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Destination {
    /// A new log, set up as the device's was.
    NewLog,
    /// A log already here.
    Log { id: i64 },
}

/// One hand-off sent or received, for the history in Settings › Other devices.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct HistoryEntry {
    pub at: String,
    /// Sent from here (a field logger), or received here (the main logger).
    pub sent: bool,
    /// Over the network, or as a file.
    pub network: bool,
    /// The computer at the other end, by name.
    pub other: String,
    pub log_name: String,
    /// How many contacts went (a file's, before anyone has taken it), and what the main logger did with them.
    pub contacts: Option<i64>,
    pub added: Option<i64>,
    pub repeats: Option<i64>,
    /// Why it didn't go, if it didn't.
    pub problem: String,
}

/// Keep a hand-off in the history (with the time now). A failure to keep it doesn't stop the hand-off.
pub fn record(db: &Database, e: HistoryEntry) {
    let _ = db.conn().execute(
        "INSERT INTO handoff_history (at, sent, network, other, log_name, contacts, added, repeats, problem)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![now(), e.sent, e.network, e.other, e.log_name, e.contacts, e.added, e.repeats, e.problem],
    );
    // Only the latest are kept: years of hand-offs at a few a week.
    let _ = db.conn().execute(
        "DELETE FROM handoff_history WHERE id <= (SELECT MAX(id) FROM handoff_history) - ?1",
        [HISTORY_KEEP as i64],
    );
}

/// How many hand-offs the history keeps.
pub const HISTORY_KEEP: usize = 1000;

/// The hand-offs sent and received here, newest first.
pub fn history(db: &Database, limit: usize) -> Result<Vec<HistoryEntry>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT at, sent, network, other, log_name, contacts, added, repeats, problem
             FROM handoff_history ORDER BY id DESC LIMIT ?1",
        )
        .map_err(err)?;
    stmt.query_map([limit as i64], |r| {
        Ok(HistoryEntry {
            at: r.get(0)?,
            sent: r.get(1)?,
            network: r.get(2)?,
            other: r.get(3)?,
            log_name: r.get(4)?,
            contacts: r.get(5)?,
            added: r.get(6)?,
            repeats: r.get(7)?,
            problem: r.get(8)?,
        })
    })
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

/// The log name in a hand-off's header, unchecked; for the history of one that was refused.
pub fn inspect_log_name(text: &str) -> String {
    header_fields(text).get(LOG_NAME).cloned().unwrap_or_default()
}

/// What taking a hand-off did.
#[derive(Debug, Clone, Serialize)]
pub struct Received {
    pub log_id: i64,
    pub added: usize,
    /// Contacts already here (sent before), not added again.
    pub repeats: usize,
    /// The contacts added, as stored (with their IDs here), for uploading.
    #[serde(skip)]
    pub new: Vec<Qso>,
}

/// On the desktop: take a hand-off file's new contacts into the log its log went to before, or else `into`, and
/// remember that for next time. `def_for` gives a log type's definition.
pub fn receive(
    db: &mut Database,
    text: &str,
    into: Option<Destination>,
    def_for: impl Fn(&str) -> Option<ContestDef>,
    cty: Option<&Cty>,
) -> Result<(Received, LogStore), String> {
    let incoming = inspect(db, text)?;
    let log_id = match (incoming.log_id, into) {
        (Some(id), _) | (None, Some(Destination::Log { id })) => id,
        (None, Some(Destination::NewLog)) => {
            let name = if incoming.log_name.trim().is_empty() { "Handed-off log" } else { incoming.log_name.as_str() };
            db.create_log(name, &incoming.setup)?
        }
        (None, None) => return Err("Choose a log for these contacts".into()),
    };
    let (mut store, setup, _) = db.read_log(log_id)?;
    let def = def_for(&setup.contest_id).ok_or("This log's type isn't known to this QSOXchange")?;
    // Contacts already here by record ID are dropped by `insert_new`; dupes by call and time aren't checked, as a
    // contact worked twice on the remote is still two.
    let (mut qsos, _) = crate::import::select(&crate::import::parse(text.as_bytes()), &def, &setup, &[], None, None);
    if let Some(cty) = cty.filter(|_| def.general) {
        for q in qsos.iter_mut().filter(|q| q.details.dxcc.is_none()) {
            q.details.dxcc = cty.lookup(&q.call).map(|c| c.dxcc);
        }
    }
    let sent = qsos.len();
    let added = store.insert_new(&mut qsos)?;
    db.conn()
        .execute(
            "INSERT INTO handoff_log (device_id, log_uid, log_id) VALUES (?1, ?2, ?3)
             ON CONFLICT(device_id, log_uid) DO UPDATE SET log_id = excluded.log_id",
            params![incoming.device_id, incoming.log_uid, log_id],
        )
        .map_err(err)?;
    Ok((Received { log_id, added, repeats: sent - added, new: qsos }, store))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contest::load_all;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qsoxchange-handoff-{}-{}", std::process::id(), name));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn setup(contest: &str) -> LogSetup {
        serde_json::from_str(&format!(
            r#"{{"contest_id":"{contest}","start":"2026-12-20T15:00:00Z","station":{{"callsign":"KQ4WLR","locator":"EM75WN"}},"sent_number":"US-2946"}}"#
        ))
        .unwrap()
    }

    fn qso(call: &str, minute: u32, park: &str) -> Qso {
        serde_json::from_str(&format!(
            r#"{{"id":0,"time":"2026-12-20T15:{minute:02}:00Z","call":"{call}","band":"20m","mode":"PH","sent_rst":"59","rcvd_rst":"59","sent_exch":"{park}"}}"#
        ))
        .unwrap()
    }

    fn def(id: &str) -> Option<ContestDef> {
        load_all(None).0.into_iter().find(|d| d.id == id)
    }

    /// A desktop and a remote paired with it, and a park log on the remote with three contacts.
    struct Pair {
        dir: PathBuf,
        desktop: Database,
        remote: Database,
        log: i64,
        store: LogStore,
    }

    fn pair(name: &str) -> Pair {
        let dir = dir(name);
        let desktop = Database::create(&dir.join("desktop.qsodb")).unwrap();
        let remote = Database::create(&dir.join("laptop.qsodb")).unwrap();
        let (key, public) = new_key().unwrap();
        pair_device(&desktop, remote.origin(), "Field laptop", &public).unwrap();
        set_paired_with(
            &remote,
            &PairedWith {
                desktop_id: desktop.origin().into(),
                desktop_name: "Shack".into(),
                device_name: "Field laptop".into(),
                key,
                address: String::new(),
                desktop_key: String::new(),
                paired: now(),
            },
        )
        .unwrap();
        let log = remote.create_log("US-2946 2026-12-20", &setup("pota")).unwrap();
        let (mut store, _, _) = remote.open_log(log).unwrap();
        store.insert_all(&mut [qso("W4EEE", 1, "US-2946"), qso("N4CCC", 2, "US-2946"), qso("K4BBB", 3, "US-2946")]).unwrap();
        Pair { dir, desktop, remote, log, store }
    }

    fn hand_off(p: &Pair) -> String {
        let (_, setup, name) = p.remote.read_log(p.log).unwrap();
        write(&p.remote, p.log, &name, &def("pota").unwrap(), &setup, &p.store.qsos().unwrap(), &Cty::parse(""), "test").unwrap()
    }

    #[test]
    fn a_hand_off_arrives_once_and_its_log_is_remembered() {
        let mut p = pair("once");
        let file = hand_off(&p);
        assert!(file.contains("<APP_QSOX_HANDOFF:1>1 "));
        let seen = inspect(&p.desktop, &file).unwrap();
        assert_eq!((seen.device_name.as_str(), seen.log_name.as_str(), seen.log_id), ("Field laptop", "US-2946 2026-12-20", None));
        assert!(receive(&mut p.desktop, &file, None, def, None).is_err(), "the first time, it asks where they go");

        let (got, desktop_log) = receive(&mut p.desktop, &file, Some(Destination::NewLog), def, None).ok().unwrap();
        assert_eq!((got.added, got.repeats), (3, 0));
        let here = desktop_log.qsos().unwrap();
        assert_eq!(here.iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["W4EEE", "N4CCC", "K4BBB"]);
        assert_eq!(here[0].sent_exch, "US-2946", "the park comes with it");
        let remote_ids: Vec<String> = p.store.qsos().unwrap().into_iter().map(|q| q.details.record_id).collect();
        assert_eq!(here.iter().map(|q| q.details.record_id.clone()).collect::<Vec<_>>(), remote_ids, "the remote's record IDs");
        assert!(remote_ids[0].starts_with(p.remote.origin()));

        // Sent again, with one more: only the new one is added, to the same log, without asking.
        p.store.insert(&mut qso("KQ4WLR", 4, "US-2946")).unwrap();
        let again = hand_off(&p);
        assert_eq!(inspect(&p.desktop, &again).unwrap().log_id, Some(got.log_id));
        let (twice, _) = receive(&mut p.desktop, &again, None, def, None).ok().unwrap();
        assert_eq!((twice.log_id, twice.added, twice.repeats), (got.log_id, 1, 3));
        // And once more: nothing new.
        let (thrice, _) = receive(&mut p.desktop, &again, None, def, None).ok().unwrap();
        assert_eq!((thrice.added, thrice.repeats), (0, 4));
        std::fs::remove_dir_all(&p.dir).ok();
    }

    #[test]
    fn a_contact_deleted_on_the_desktop_isnt_brought_back() {
        let mut p = pair("deleted");
        let file = hand_off(&p);
        let (_, store) = receive(&mut p.desktop, &file, Some(Destination::NewLog), def, None).ok().unwrap();
        let first = store.qsos().unwrap()[0].id;
        store.delete(first).unwrap();
        let (again, _) = receive(&mut p.desktop, &file, None, def, None).ok().unwrap();
        assert_eq!((again.added, again.repeats), (0, 3));
        std::fs::remove_dir_all(&p.dir).ok();
    }

    #[test]
    fn it_goes_into_an_existing_log_when_asked() {
        let mut p = pair("existing");
        let mine = p.desktop.create_log("My park log", &setup("pota")).unwrap();
        let file = hand_off(&p);
        let (got, _) = receive(&mut p.desktop, &file, Some(Destination::Log { id: mine }), def, None).ok().unwrap();
        assert_eq!((got.log_id, got.added), (mine, 3));
        std::fs::remove_dir_all(&p.dir).ok();
    }

    #[test]
    fn only_a_paired_devices_untouched_files_are_taken() {
        let mut p = pair("refused");
        let file = hand_off(&p);
        // Changed on the way: a call, or the device it claims to be from.
        let changed = file.replacen("<CALL:5>W4EEE", "<CALL:5>W4EEF", 1);
        assert!(inspect(&p.desktop, &changed).unwrap_err().contains("changed"));
        let other = Database::create(&p.dir.join("other.qsodb")).unwrap();
        let posing = file.replacen(p.remote.origin(), other.origin(), 1);
        assert!(inspect(&p.desktop, &posing).unwrap_err().contains("isn't paired"));
        // Not signed at all, or plain ADIF.
        let mut sig = String::new();
        field(&mut sig, SIGNATURE, &header_fields(&file)[SIGNATURE]);
        assert!(inspect(&p.desktop, &file.replacen(&sig, "", 1)).unwrap_err().contains("isn't signed"));
        assert!(inspect(&p.desktop, "<EOH><CALL:4>W1AW <EOR>").unwrap_err().contains("import it as ADIF"));
        // Another desktop it isn't paired with.
        let stranger = Database::create(&p.dir.join("stranger.qsodb")).unwrap();
        assert!(inspect(&stranger, &file).unwrap_err().contains("isn't paired"));
        // Unpaired (lost): refused from then on.
        unpair_device(&p.desktop, p.remote.origin()).unwrap();
        assert!(receive(&mut p.desktop, &file, Some(Destination::NewLog), def, None).err().unwrap().contains("unpaired"));
        assert_eq!(paired_devices(&p.desktop).unwrap()[0].unpaired.is_some(), true);
        // Paired again: taken.
        let (key, public) = new_key().unwrap();
        pair_device(&p.desktop, p.remote.origin(), "Field laptop", &public).unwrap();
        let mut with = paired_with(&p.remote).unwrap().unwrap();
        with.key = key;
        set_paired_with(&p.remote, &with).unwrap();
        let file = hand_off(&p);
        assert_eq!(receive(&mut p.desktop, &file, Some(Destination::NewLog), def, None).ok().unwrap().0.added, 3);
        std::fs::remove_dir_all(&p.dir).ok();
    }

    #[test]
    fn pairing_checks_what_it_is_given() {
        let d = dir("pairing");
        let desktop = Database::create(&d.join("desktop.qsodb")).unwrap();
        let (_, public) = new_key().unwrap();
        assert!(pair_device(&desktop, "not-an-id", "X", &public).is_err());
        assert_eq!(pair_device(&desktop, desktop.origin(), "Me", &public).unwrap_err(), SAME_DATABASE, "not a copy of itself");
        assert!(pair_device(&desktop, "0a1b2c3d4e5f", "X", "short").is_err());
        pair_device(&desktop, "0a1b2c3d4e5f", "  ", &public).unwrap();
        assert_eq!(paired_devices(&desktop).unwrap()[0].name, "Device 0a1b2c3d4e5f");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn the_history_keeps_each_hand_off_newest_first() {
        let d = dir("history");
        let db = Database::create(&d.join("h.qsodb")).unwrap();
        let sent = HistoryEntry {
            sent: true,
            network: true,
            other: "Shack PC".into(),
            log_name: "US-2946".into(),
            ..Default::default()
        };
        record(&db, HistoryEntry { contacts: Some(3), added: Some(3), repeats: Some(0), ..sent.clone() });
        record(&db, HistoryEntry { problem: "Can't reach it".into(), ..sent });
        let h = history(&db, 10).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].problem, "Can't reach it");
        assert_eq!((h[1].added, h[1].repeats), (Some(3), Some(0)));
        assert!(!h[1].at.is_empty());
        assert_eq!(history(&db, 1).unwrap().len(), 1);
        for _ in 0..HISTORY_KEEP + 5 {
            record(&db, HistoryEntry::default());
        }
        assert_eq!(history(&db, 5000).unwrap().len(), HISTORY_KEEP, "only the latest are kept");
    }
}
