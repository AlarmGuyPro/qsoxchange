//! Who may chat as which callsign. The first sign-in with a callsign registers it and is
//! given a secret key, which that station's QSOXchange keeps; from then on the callsign
//! only signs in with that key, so no one else can take it. New callsigns wait for the
//! server's operator to approve them (unless approval is turned off), and the operator can
//! remove a callsign (a new computer, or someone who claimed it first) or block it.
//!
//! The registrations are a small JSON file, `stations.json`, in the data folder. Only a
//! SHA-256 of each key is kept, so the file doesn't hold anything that signs in. The server
//! and the admin commands each lock `stations.lock` while they read and change it.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// How long after registering a callsign the station may be given a new key, once, from the
/// same address, if it never signed in with the first one (the answer that carried it was
/// lost, or its QSOXchange couldn't save it). Short, and once: on a mobile network or shared
/// Wi-Fi many stations share one address, and another there could otherwise take the callsign
/// before its own station first signs in.
pub const RESEND_WITHIN: u64 = 120;

/// Callsigns waiting for approval at once: past this, new ones are turned away, so a
/// flood of made-up callsigns can't fill the file.
pub const MAX_PENDING: usize = 200;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Approved,
    Blocked,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Station {
    /// SHA-256 of the station's key, in hex.
    pub key: String,
    pub status: Status,
    /// Unix seconds.
    pub first_seen: u64,
    pub last_seen: u64,
    /// The address it registered from, to help decide whether to approve it.
    pub registered_from: String,
    /// Whether the station has signed in with its key since it was given it.
    #[serde(default = "yes")]
    pub used: bool,
    /// Whether a lost key has been sent again already: it's sent again only once.
    #[serde(default)]
    pub resent: bool,
}

/// Registrations from before `used` was kept: their stations have their keys.
fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Default)]
struct Book {
    stations: BTreeMap<String, Station>,
}

/// What a sign-in comes to.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// In: with the new key, if this sign-in registered the callsign.
    Welcome(Option<String>),
    /// Registered, waiting for approval: with the new key, if this sign-in registered it.
    Pending(Option<String>),
    /// Registered to another station (no key, or the wrong one).
    Taken,
    Blocked,
    /// Too many callsigns waiting for approval.
    Full,
    /// A new key for a callsign this station registered minutes ago, from the same address,
    /// and never signed in with: the first one didn't reach it. In if `approved`, otherwise
    /// still waiting.
    Resent { key: String, approved: bool },
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A new key: 32 random bytes, in hex.
fn new_key() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fingerprint(key: &str) -> String {
    hex(&Sha256::digest(key.as_bytes()))
}

/// Whether two equal-length strings are the same, taking as long whichever byte differs.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub struct Registry {
    dir: PathBuf,
    /// New callsigns wait for the operator's approval; otherwise they're in at once.
    pub approval: bool,
}

impl Registry {
    pub fn new(dir: impl Into<PathBuf>, approval: bool) -> Registry {
        Registry { dir: dir.into(), approval }
    }

    /// Read the registrations under the lock, let `f` look and change them, and save them if
    /// it says they changed. A file that can't be read is an error, not an empty list: no
    /// one gets in rather than anyone.
    fn with_book<T>(&self, f: impl FnOnce(&mut Book) -> io::Result<(T, bool)>) -> io::Result<T> {
        fs::create_dir_all(&self.dir)?;
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join("stations.lock"))?;
        lock.lock()?;
        let path = self.dir.join("stations.json");
        let mut book: Book = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Book::default(),
            Err(e) => return Err(e),
        };
        let (out, changed) = f(&mut book)?;
        if changed {
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(&book).map_err(io::Error::other)?)?;
            fs::rename(&tmp, &path)?;
        }
        Ok(out)
    }

    /// `call` (already checked to look like a callsign) signing in with `key`, from `ip`.
    pub fn sign_in(&self, call: &str, key: Option<&str>, ip: &str) -> io::Result<Outcome> {
        let approval = self.approval;
        self.with_book(|book| {
            let Some(station) = book.stations.get_mut(call) else {
                if approval && book.stations.values().filter(|s| s.status == Status::Pending).count() >= MAX_PENDING {
                    return Ok((Outcome::Full, false));
                }
                let key = new_key()?;
                let at = now();
                book.stations.insert(
                    call.to_string(),
                    Station {
                        key: fingerprint(&key),
                        status: if approval { Status::Pending } else { Status::Approved },
                        first_seen: at,
                        last_seen: at,
                        registered_from: ip.to_string(),
                        used: false,
                        resent: false,
                    },
                );
                return Ok((if approval { Outcome::Pending(Some(key)) } else { Outcome::Welcome(Some(key)) }, true));
            };
            if !key.is_some_and(|k| same(&fingerprint(k), &station.key)) {
                let lost = !station.used
                    && !station.resent
                    && station.status != Status::Blocked
                    && station.registered_from == ip
                    && now().saturating_sub(station.first_seen) <= RESEND_WITHIN;
                if !lost {
                    return Ok((Outcome::Taken, false));
                }
                let key = new_key()?;
                station.key = fingerprint(&key);
                station.last_seen = now();
                station.resent = true;
                return Ok((Outcome::Resent { key, approved: station.status == Status::Approved }, true));
            }
            let first_use = !station.used;
            station.used = true;
            Ok(match station.status {
                Status::Blocked => (Outcome::Blocked, first_use),
                Status::Pending => (Outcome::Pending(None), first_use),
                Status::Approved => {
                    station.last_seen = now();
                    (Outcome::Welcome(None), true)
                }
            })
        })
    }

    /// Set a registered callsign's status. Returns whether it's registered.
    fn set(&self, call: &str, status: Status) -> io::Result<bool> {
        self.with_book(|book| match book.stations.get_mut(call) {
            Some(s) => {
                s.status = status;
                Ok((true, true))
            }
            None => Ok((false, false)),
        })
    }

    pub fn approve(&self, call: &str) -> io::Result<bool> {
        self.set(call, Status::Approved)
    }

    pub fn block(&self, call: &str) -> io::Result<bool> {
        self.set(call, Status::Blocked)
    }

    /// Forget a callsign, so the next station to sign in with it registers it afresh.
    pub fn remove(&self, call: &str) -> io::Result<bool> {
        self.with_book(|book| {
            let had = book.stations.remove(call).is_some();
            Ok((had, had))
        })
    }

    pub fn list(&self) -> io::Result<Vec<(String, Station)>> {
        self.with_book(|book| Ok((book.stations.iter().map(|(c, s)| (c.clone(), s.clone())).collect(), false)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qsox-chat-stations-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn first_claim_then_only_its_key() {
        let dir = scratch("claim");
        let r = Registry::new(&dir, true);
        // The first sign-in registers the callsign, waiting for approval, and gets the key.
        let Outcome::Pending(Some(key)) = r.sign_in("VK2YI", None, "203.0.113.1").unwrap() else { panic!() };
        assert_eq!(key.len(), 64);
        assert_eq!(r.sign_in("VK2YI", Some(&key), "x").unwrap(), Outcome::Pending(None));
        // Someone else, with no key or a made-up one, can't have it.
        assert_eq!(r.sign_in("VK2YI", None, "x").unwrap(), Outcome::Taken);
        assert_eq!(r.sign_in("VK2YI", Some(&"0".repeat(64)), "x").unwrap(), Outcome::Taken);
        // Approved: in, with the key only.
        assert!(r.approve("VK2YI").unwrap());
        assert_eq!(r.sign_in("VK2YI", Some(&key), "x").unwrap(), Outcome::Welcome(None));
        assert_eq!(r.sign_in("VK2YI", None, "x").unwrap(), Outcome::Taken);
        // The file has the key's fingerprint, never the key.
        let file = fs::read_to_string(dir.join("stations.json")).unwrap();
        assert!(!file.contains(&key));
        assert!(file.contains(&fingerprint(&key)));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_lost_key_is_sent_again_only_to_its_station() {
        let dir = scratch("lost");
        let r = Registry::new(&dir, true);
        let Outcome::Pending(Some(lost)) = r.sign_in("VK2YI", None, "203.0.113.1").unwrap() else { panic!() };
        // Another address can't have it.
        assert_eq!(r.sign_in("VK2YI", None, "198.51.100.9").unwrap(), Outcome::Taken);
        // The same address, the key never used: a new one, and the lost one no longer works.
        let Outcome::Resent { key, approved: false } = r.sign_in("VK2YI", None, "203.0.113.1").unwrap() else { panic!() };
        assert_eq!(r.sign_in("VK2YI", Some(&lost), "198.51.100.9").unwrap(), Outcome::Taken);
        // Only once: asked a third time, even from the same address and unused, it isn't sent again.
        assert_eq!(r.sign_in("VK2YI", None, "203.0.113.1").unwrap(), Outcome::Taken);
        // Once the key's been used, it's never sent again.
        assert_eq!(r.sign_in("VK2YI", Some(&key), "203.0.113.1").unwrap(), Outcome::Pending(None));
        assert_eq!(r.sign_in("VK2YI", None, "203.0.113.1").unwrap(), Outcome::Taken);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remove_and_block() {
        let dir = scratch("remove");
        let r = Registry::new(&dir, false);
        // Without approval, the first sign-in is in at once.
        let Outcome::Welcome(Some(old)) = r.sign_in("VK2YI", None, "x").unwrap() else { panic!() };
        // Removed: the next station to sign in claims it afresh, and the old key no longer works.
        assert!(r.remove("VK2YI").unwrap());
        let Outcome::Welcome(Some(new)) = r.sign_in("VK2YI", None, "x").unwrap() else { panic!() };
        assert_ne!(old, new);
        assert_eq!(r.sign_in("VK2YI", Some(&old), "198.51.100.9").unwrap(), Outcome::Taken);
        // Blocked, even with the right key.
        assert!(r.block("VK2YI").unwrap());
        assert_eq!(r.sign_in("VK2YI", Some(&new), "x").unwrap(), Outcome::Blocked);
        assert!(!r.approve("VK9ZZZ").unwrap());
        assert_eq!(r.list().unwrap().len(), 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_damaged_file_lets_no_one_in() {
        let dir = scratch("damaged");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("stations.json"), "{ half a file").unwrap();
        assert!(Registry::new(&dir, false).sign_in("VK2YI", None, "x").is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
