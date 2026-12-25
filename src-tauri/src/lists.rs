//! The lists a field computer needs offline (POTA's, VKFF's and AUSParks' parks, the country file and MASTER.SCP), kept the same
//! on the main logger and its field computers: whenever they talk, the newer copy of each goes to the other.
//!
//! A list keeps the time it was downloaded as its file's modified time, here and on the computer it's copied to, so
//! the same list isn't sent back again. The AUSParks list built into the app has no file, so only one downloaded or
//! loaded goes across.

use crate::commands::AppState;
use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::time::SystemTime;

/// Each list by the name the two computers use for it, and what to call it.
pub const LISTS: [(&str, &str); 5] = [
    ("pota", "POTA park list"),
    ("vkff", "VKFF park list"),
    ("ausparks", "AUSParks park list"),
    ("cty", "country file"),
    ("scp", "MASTER.SCP"),
];

/// A copy counts as newer only by more than this, so clocks a little apart don't send a list back and forth.
const SLACK_SECS: i64 = 120;

pub fn label(name: &str) -> &str {
    LISTS.iter().find(|(n, _)| *n == name).map(|(_, l)| *l).unwrap_or(name)
}

fn path(state: &AppState, name: &str) -> Option<PathBuf> {
    match name {
        "pota" => Some(state.parks.list_path()),
        "vkff" => Some(state.parks.vkff_path()),
        "ausparks" => Some(state.parks.aus_path()),
        "cty" => Some(state.cty_path.clone()),
        "scp" => Some(state.scp_path.clone()),
        _ => None,
    }
}

/// When a list here was downloaded: its file's modified time, but never later than now. A file dated ahead (a clock
/// set wrong when it was downloaded) is dated now, once, so it doesn't look newer than every other copy for years,
/// nor the weekly refresh think it fresh.
fn modified(state: &AppState, name: &str) -> Option<DateTime<Utc>> {
    let p = path(state, name)?;
    let t = DateTime::<Utc>::from(std::fs::metadata(&p).and_then(|m| m.modified()).ok()?);
    let now = Utc::now();
    if t <= now {
        return Some(t);
    }
    let _ = std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(SystemTime::from(now)));
    Some(now)
}

/// When each list here was downloaded: `{"pota": "2026-12-20T…Z", "cty": null, …}`.
pub fn have(state: &AppState) -> Value {
    let mut out = Map::new();
    for (name, _) in LISTS {
        out.insert(name.into(), modified(state, name).map(|t| Value::String(t.to_rfc3339())).unwrap_or(Value::Null));
    }
    Value::Object(out)
}

fn time_of(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|t| t.with_timezone(&Utc))
}

/// Whether `mine` is newer than `theirs` (missing counts as oldest).
fn newer(mine: Option<DateTime<Utc>>, theirs: Option<DateTime<Utc>>) -> bool {
    match (mine, theirs) {
        (Some(_), None) => true,
        (Some(m), Some(t)) => (m - t).num_seconds() > SLACK_SECS,
        _ => false,
    }
}

/// The lists here that are newer than the other computer's, given what it has (as from `have`).
pub fn newer_here(state: &AppState, theirs: &Value) -> Vec<&'static str> {
    LISTS.iter().map(|(n, _)| *n).filter(|n| newer(modified(state, n), time_of(&theirs[*n]))).collect()
}

/// A list's text and when it was downloaded, to send.
pub fn read(state: &AppState, name: &str) -> Option<(String, String)> {
    let text = std::fs::read_to_string(path(state, name)?).ok()?;
    Some((text, modified(state, name)?.to_rfc3339()))
}

/// Keep a list the other computer sent, if it's newer than this one's and reads as that list; it keeps the time
/// it was downloaded. Ok(false) if this one's is as new.
pub fn install(state: &AppState, name: &str, text: &str, updated: &str) -> Result<bool, String> {
    // From the other computer's clock: never later than now here.
    let when = time_of(&Value::String(updated.into())).ok_or("The list came without its date")?.min(Utc::now());
    if !newer(Some(when), modified(state, name)) {
        return Ok(false);
    }
    match name {
        "pota" => state.parks.install_list(text).map(|_| ())?,
        "vkff" => state.parks.install_vkff(text)?,
        "ausparks" => state.parks.install_ausparks(text).map(|_| ())?,
        "cty" => crate::commands::install_cty(state, text).map(|_| ())?,
        "scp" => crate::commands::install_scp(state, text).map(|_| ())?,
        _ => return Err(format!("Unknown list {name}")),
    }
    if let Some(p) = path(state, name) {
        let _ = std::fs::File::options().write(true).open(p).and_then(|f| f.set_modified(SystemTime::from(when)));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn only_a_copy_clearly_newer_counts() {
        let t = |m: u32| Some(Utc.with_ymd_and_hms(2026, 12, 20, 10, m, 0).unwrap());
        assert!(newer(t(0), None), "something beats nothing");
        assert!(!newer(None, t(0)));
        assert!(!newer(None, None));
        assert!(newer(t(10), t(0)));
        assert!(!newer(t(0), t(10)));
        // A clock a minute out isn't a newer list.
        assert!(!newer(t(1), t(0)));
    }

    #[test]
    fn every_list_has_a_name_people_know() {
        assert_eq!(label("cty"), "country file");
        assert_eq!(label("pota"), "POTA park list");
        assert_eq!(label("ausparks"), "AUSParks park list");
    }
}
