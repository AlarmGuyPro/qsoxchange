//! Two field loggers sharing one activation (#47): a second device in the field sees the first one's contacts, for
//! the activation count and the dupe checks, without taking them over.
//!
//! The contacts go across as a file (the share sheet: Nearby Share, Bluetooth, email), so no network is needed. It's
//! the hand-off format, marked as a share rather than a hand-off, with each contact's record ID, and signed with the
//! sending device's key. A field logger takes it only from another field logger paired with the same main logger:
//! the main logger gives each of them the others' public keys when they sync at home (`peers`).
//!
//! The contacts land in the log for the same park (or summit) and UTC day, keeping their record IDs. Their IDs start
//! with the device that logged them, so a field logger can tell its own from another's: another's are counted and
//! shown, but not changed here, and not sent home from here (`own`). Each goes home once, from the device that logged
//! it; the main logger skipping record IDs it has already is a second safety net.

use crate::contest::def::ContestDef;
use crate::db::{Database, LogStore};
use crate::dxcc::Cty;
use crate::handoff::{self, Received};
use crate::model::{LogSetup, Qso};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// Where a field logger keeps the other field loggers its main logger vouches for (the database's meta table).
const PEERS_KEY: &str = "field_peers";

/// A share's header fields.
const SHARE: &str = "APP_QSOX_SHARE";
const DEVICE_ID: &str = "APP_QSOX_DEVICE_ID";
const DEVICE_NAME: &str = "APP_QSOX_DEVICE_NAME";
const LOG_NAME: &str = "APP_QSOX_LOG_NAME";
const LOG_SETUP: &str = "APP_QSOX_LOG_SETUP";
const SIGNATURE: &str = "APP_QSOX_SIGNATURE";
const FORMAT: &str = "1";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Another field logger paired with the same main logger: its ID (the first part of its record IDs), its name, and
/// its public key (base64).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub public_key: String,
}

/// On a field logger: the other field loggers its main logger vouched for, as of the last sync at home.
pub fn peers(db: &Database) -> Vec<Peer> {
    db.meta(PEERS_KEY).ok().flatten().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

/// On a field logger: keep the list the main logger gave, leaving out this device itself.
pub fn set_peers(db: &Database, peers: &[Peer]) -> Result<(), String> {
    let others: Vec<&Peer> = peers.iter().filter(|p| p.id != db.origin()).collect();
    db.set_meta(PEERS_KEY, &serde_json::to_string(&others).map_err(err)?)
}

/// On the main logger: the field loggers paired with it (not unpaired), but `asking`, to give `asking`.
pub fn for_field_logger(db: &Database, asking: &str) -> Result<Vec<Peer>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, name, public_key FROM paired_device WHERE unpaired IS NULL AND id != ?1 ORDER BY name")
        .map_err(err)?;
    stmt.query_map([asking], |r| Ok(Peer { id: r.get(0)?, name: r.get(1)?, public_key: r.get(2)? }))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

/// Whether a contact is this device's own (its record ID starts with `origin`), or another field logger's, shared
/// with it. One with no record ID (made before they existed) counts as its own.
pub fn own(origin: &str, q: &Qso) -> bool {
    let id = q.details.record_id.trim();
    id.is_empty() || id.split('-').next() == Some(origin)
}

/// On a field logger: one log's contacts as a signed share, for another field logger in the field.
#[allow(clippy::too_many_arguments)]
pub fn write(
    db: &Database,
    log_name: &str,
    def: &ContestDef,
    setup: &LogSetup,
    qsos: &[Qso],
    cty: &Cty,
    version: &str,
) -> Result<String, String> {
    let paired = handoff::paired_with(db)?.ok_or("Pair this device with your main logger first: a share is between field loggers paired with it")?;
    let adif = crate::export::adif::render(def, setup, qsos, cty, version);
    let eoh = adif.find("<EOH>").ok_or("No ADIF header")?;
    let mut head = String::new();
    handoff::field(&mut head, SHARE, FORMAT);
    handoff::field(&mut head, DEVICE_ID, db.origin());
    handoff::field(&mut head, DEVICE_NAME, &paired.device_name);
    handoff::field(&mut head, LOG_NAME, log_name);
    handoff::field(&mut head, LOG_SETUP, &serde_json::to_string(setup).map_err(err)?);
    head.push('\n');
    let unsigned = format!("{}{head}{}", &adif[..eoh], &adif[eoh..]);
    let signature = B64.encode(handoff::key_pair(&paired.key)?.sign(unsigned.as_bytes()).as_ref());
    let mut sig = String::new();
    handoff::field(&mut sig, SIGNATURE, &signature);
    let at = eoh + head.len();
    Ok(format!("{}{sig}{}", &unsigned[..at], &unsigned[at..]))
}

/// Whether a file is a share (from another field logger), rather than a hand-off or plain ADIF.
pub fn is_share(text: &str) -> bool {
    handoff::header_fields(text).contains_key(SHARE)
}

/// What a share says about itself, once checked: from a field logger this one's main logger vouched for, signed by
/// it, and not changed since; and the logs here it could go into (the same park or summit, and UTC day).
#[derive(Debug, Clone, Serialize)]
pub struct Incoming {
    pub device_name: String,
    pub log_name: String,
    #[serde(skip)]
    pub setup: LogSetup,
    /// Logs here for the same kind of log, references and UTC day: one is where it goes without asking.
    pub matches: Vec<(i64, String)>,
}

/// Two logs are one activation: the same log type, the same references sent, and the same UTC day.
fn same_activation(a: &LogSetup, b: &LogSetup) -> bool {
    let refs = |s: &LogSetup| {
        let mut r: Vec<String> = s.sent_number.split([',', ' ']).map(|x| x.trim().to_ascii_uppercase()).filter(|x| !x.is_empty()).collect();
        r.sort();
        r
    };
    a.contest_id == b.contest_id && refs(a) == refs(b) && a.start.date_naive() == b.start.date_naive()
}

pub fn inspect(db: &Database, text: &str) -> Result<Incoming, String> {
    let head = handoff::header_fields(text);
    let get = |k: &str| head.get(k).cloned().unwrap_or_default();
    match get(SHARE).as_str() {
        "" => return Err("That isn't another field logger's contacts: a hand-off file goes to the main logger".into()),
        FORMAT => {}
        _ => return Err("Those contacts are from a newer QSOXchange: update this one first".into()),
    }
    let device_id = get(DEVICE_ID);
    let device_name = get(DEVICE_NAME);
    if device_id == db.origin() {
        return Err("Those are this device's own contacts".into());
    }
    let Some(peer) = peers(db).into_iter().find(|p| p.id == device_id) else {
        return Err(format!(
            "“{device_name}” isn't known here as a field logger paired with your main logger. Connect both to the \
             main logger once at home (Settings › Other devices), so each learns the other, then try again"
        ));
    };
    let public_key = B64.decode(&peer.public_key).map_err(err)?;
    let signature = get(SIGNATURE);
    let mut sig = String::new();
    handoff::field(&mut sig, SIGNATURE, &signature);
    let at = text.find(&sig).ok_or("Those contacts aren't signed")?;
    let unsigned = format!("{}{}", &text[..at], &text[at + sig.len()..]);
    let signature = B64.decode(&signature).map_err(|_| "The contacts' signature is damaged".to_string())?;
    UnparsedPublicKey::new(&ED25519, &public_key)
        .verify(unsigned.as_bytes(), &signature)
        .map_err(|_| "Those contacts were changed after they were sent, or aren't from that device".to_string())?;
    let setup: LogSetup = serde_json::from_str(&get(LOG_SETUP)).map_err(|_| "The contacts' log setup is damaged".to_string())?;
    let mut matches = Vec::new();
    let mut stmt = db.conn().prepare("SELECT id, name, setup FROM log WHERE deleted = 0").map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .map_err(err)?;
    for row in rows {
        let (id, name, s) = row.map_err(err)?;
        if serde_json::from_str::<LogSetup>(&s).is_ok_and(|s| same_activation(&s, &setup)) {
            matches.push((id, name));
        }
    }
    Ok(Incoming { device_name: peer.name, log_name: get(LOG_NAME), setup, matches })
}

/// On a field logger: take another field logger's contacts into `into` (a log here), or the only log for the same
/// activation, or a new one for it. They keep their record IDs (so they stay that device's); ones here already are
/// passed over, so a share taken twice adds nothing.
pub fn receive(
    db: &mut Database,
    text: &str,
    into: Option<i64>,
    def_for: impl Fn(&str) -> Option<ContestDef>,
) -> Result<(Received, LogStore), String> {
    let incoming = inspect(db, text)?;
    let log_id = match (into, incoming.matches.as_slice()) {
        (Some(id), _) => id,
        (None, [(id, _)]) => *id,
        (None, []) => {
            let name = if incoming.log_name.trim().is_empty() { "Shared activation" } else { incoming.log_name.as_str() };
            db.create_log(name, &incoming.setup)?
        }
        (None, _) => return Err("More than one log here is for this activation: choose which".into()),
    };
    let (mut store, setup, _) = db.read_log(log_id)?;
    let def = def_for(&setup.contest_id).ok_or("This log's type isn't known to this QSOXchange")?;
    let (mut qsos, _) = crate::import::select(&crate::import::parse(text.as_bytes()), &def, &setup, &[], None, None);
    // Only contacts with a record ID: without one, it couldn't be told apart from this device's own.
    qsos.retain(|q| !q.details.record_id.trim().is_empty());
    let sent = qsos.len();
    let added = store.insert_new(&mut qsos)?;
    Ok((Received { log_id, added, repeats: sent - added, new: qsos }, store))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(park: &str, day: u32) -> LogSetup {
        serde_json::from_str(&format!(
            r#"{{"contest_id":"pota","start":"2026-12-{day:02}T01:00:00Z","station":{{"callsign":"VK5IR"}},"sent_number":"{park}"}}"#
        ))
        .unwrap()
    }

    #[test]
    fn one_activation_is_the_same_type_parks_and_day() {
        assert!(same_activation(&setup("AU-1961, VKFF-0195", 20), &setup("vkff-0195 AU-1961", 20)));
        assert!(!same_activation(&setup("AU-1961", 20), &setup("AU-1961", 21)));
        assert!(!same_activation(&setup("AU-1961", 20), &setup("AU-1962", 20)));
    }

    #[test]
    fn a_contact_is_its_own_device_s_by_its_record_id() {
        let mut q: Qso = serde_json::from_str(
            r#"{"id":0,"time":"2026-12-20T01:05:00Z","call":"VK3ABC","band":"20m","mode":"PH","sent_rst":"59","rcvd_rst":"59"}"#,
        )
        .unwrap();
        assert!(own("3f9c2a71b0d4", &q), "no record ID: its own");
        q.details.record_id = "3f9c2a71b0d4-42".into();
        assert!(own("3f9c2a71b0d4", &q));
        assert!(!own("a1b2c3d4e5f6", &q));
    }

    use crate::contest::load_all;
    use crate::handoff::{Destination, PairedWith, new_key, pair_device, set_paired_with};
    use std::path::PathBuf;

    fn def(id: &str) -> Option<ContestDef> {
        load_all(None).0.into_iter().find(|d| d.id == id)
    }

    fn contact(call: &str, minute: u32) -> Qso {
        serde_json::from_str(&format!(
            r#"{{"id":0,"time":"2026-12-20T01:{minute:02}:00Z","call":"{call}","band":"20m","mode":"PH","sent_rst":"59","rcvd_rst":"59","sent_exch":"AU-1961"}}"#
        ))
        .unwrap()
    }

    /// A field logger paired with `main`, with a log for the activation holding `calls`.
    fn field_logger(dir: &PathBuf, main: &Database, name: &str, calls: &[(&str, u32)]) -> (Database, i64) {
        let db = Database::create(&dir.join(format!("{name}.qsodb"))).unwrap();
        let (key, public) = new_key().unwrap();
        pair_device(main, db.origin(), name, &public).unwrap();
        set_paired_with(
            &db,
            &PairedWith {
                desktop_id: main.origin().into(),
                desktop_name: "Shack".into(),
                device_name: name.into(),
                key,
                address: String::new(),
                desktop_key: String::new(),
                paired: "2026-12-19T00:00:00Z".into(),
            },
        )
        .unwrap();
        let log = db.create_log("AU-1961 2026-12-20", &setup("AU-1961", 20)).unwrap();
        let (mut store, _, _) = db.open_log(log).unwrap();
        let mut qsos: Vec<Qso> = calls.iter().map(|(c, m)| contact(c, *m)).collect();
        store.insert_all(&mut qsos).unwrap();
        (db, log)
    }

    fn share_of(db: &Database, log: i64) -> String {
        let (store, setup, name) = db.read_log(log).unwrap();
        write(db, &name, &def("pota").unwrap(), &setup, &store.qsos().unwrap(), &Cty::parse(""), "test").unwrap()
    }

    #[test]
    fn two_field_loggers_share_an_activation_and_each_contact_goes_home_once() {
        let dir = std::env::temp_dir().join(format!("qsoxchange-fieldshare-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let mut main = Database::create(&dir.join("main.qsodb")).unwrap();
        let (a, a_log) = field_logger(&dir, &main, "Phone", &[("VK3ABC", 1), ("VK2DEF", 2), ("ZL1GHI", 3)]);
        let (mut b, b_log) = field_logger(&dir, &main, "Tablet", &[("VK4JKL", 4), ("VK5MNO", 5)]);

        // Not known to each other yet: B refuses A's contacts.
        let file = share_of(&a, a_log);
        assert!(inspect(&b, &file).unwrap_err().contains("isn't known here"));

        // Synced at home: the main logger vouches for each to the other.
        set_peers(&a, &for_field_logger(&main, a.origin()).unwrap()).unwrap();
        set_peers(&b, &for_field_logger(&main, b.origin()).unwrap()).unwrap();
        assert_eq!(peers(&b).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Phone"]);

        // In the field: B takes A's contacts into its own log for the same activation.
        let seen = inspect(&b, &file).unwrap();
        assert_eq!((seen.device_name.as_str(), seen.matches.iter().map(|m| m.0).collect::<Vec<_>>()), ("Phone", vec![b_log]));
        let (got, store) = receive(&mut b, &file, None, def).unwrap();
        assert_eq!((got.log_id, got.added, got.repeats), (b_log, 3, 0));
        let here = store.qsos().unwrap();
        assert_eq!(here.len(), 5, "B counts all five for the activation");
        assert_eq!(here.iter().filter(|q| !own(b.origin(), q)).count(), 3, "three are A's, by their record IDs");
        assert_eq!(receive(&mut b, &file, None, def).unwrap().0.added, 0, "taken twice: nothing more");

        // A changed file is refused.
        assert!(inspect(&b, &file.replace("VK2DEF", "VK2XXX")).unwrap_err().contains("changed"));

        // Home: each hands off; B sends only its own two, so the main logger has each contact once.
        let hand_off = |db: &Database, log: i64| {
            let (store, setup, name) = db.read_log(log).unwrap();
            handoff::write(db, log, &name, &def("pota").unwrap(), &setup, &store.qsos().unwrap(), &Cty::parse(""), "test").unwrap()
        };
        let from_b = hand_off(&b, b_log);
        assert_eq!(crate::import::parse(from_b.as_bytes()).len(), 2, "B's hand-off has only B's contacts");
        let (got_b, _) = handoff::receive(&mut main, &from_b, Some(Destination::NewLog), def, None).ok().unwrap();
        let (got_a, main_log) = handoff::receive(&mut main, &hand_off(&a, a_log), Some(Destination::Log { id: got_b.log_id }), def, None).ok().unwrap();
        assert_eq!((got_b.added, got_a.added), (2, 3));
        assert_eq!(main_log.qsos().unwrap().len(), 5);

        // The main logger refuses a share as a hand-off, saying why.
        assert!(handoff::inspect(&main, &file).unwrap_err().contains("another field logger"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
