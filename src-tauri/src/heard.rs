//! Where you are heard: reports of your own callsign from the Reverse Beacon Network (CW and RTTY skimmers, by telnet)
//! and PSK Reporter (digital modes, by its query service). Each report says who heard you, on what, and where they are.
//! The skimmers' spots of everyone else are kept for a while too, to say who's being heard now (see `Skim`).

use crate::cluster::{asks_for_login, parse_live, ClusterConfig, Telnet};
use crate::commands::AppState;
use crate::lock::LockExt;
use crate::{bands, callsign, geo};
use chrono::{DateTime, Duration as Days, Utc};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub const REPORTS_EVENT: &str = "heard-reports";
pub const STATUS_EVENT: &str = "heard-status";

/// Reports kept for the map to catch up with, and for its time slider.
const KEEP_FOR: Days = Days::hours(6);
const KEEP_MAX: usize = 5000;
const RBN: (&str, u16) = ("telnet.reversebeacon.net", 7000);
const PSK_URL: &str = "https://retrieve.pskreporter.info/query";
/// PSK Reporter asks that a program query no more than once in five minutes.
const PSK_EVERY: Duration = Duration::from_secs(330);
const RETRY: Duration = Duration::from_secs(30);
/** Other stations' skimmer spots are kept this long, and no more than this many. */
const SKIMS_FOR: Days = Days::minutes(15);
const SKIMS_MAX: usize = 60_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// One station hearing you.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub time: DateTime<Utc>,
    /// Who heard you.
    pub call: String,
    pub lat: f64,
    pub lon: f64,
    pub freq_khz: f64,
    pub band: Option<String>,
    pub mode: String,
    pub snr: Option<i32>,
    /// "rbn" or "psk".
    pub source: &'static str,
}

/// A skimmer hearing another station: the RBN's whole feed, not only you.
#[derive(Debug, Clone, PartialEq)]
struct Skim {
    time: DateTime<Utc>,
    /// The station heard, as `base_call` has it.
    dx: String,
    skimmer: String,
    band: Option<String>,
    snr: Option<i32>,
    wpm: Option<u32>,
}

/// Who's hearing a station now, from the skimmers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RbnHeard {
    /// Different skimmers that heard it.
    pub skimmers: usize,
    /// The strongest report, who made it and on which continent.
    pub best_snr: Option<i32>,
    pub best_by: String,
    pub best_cont: String,
    /// Skimmers on your continent that heard it.
    pub near: usize,
    /// The continents it was heard on.
    pub conts: Vec<String>,
    pub last: DateTime<Utc>,
    pub wpm: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SourceStatus {
    pub on: bool,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct HeardStatus {
    pub rbn: SourceStatus,
    pub psk: SourceStatus,
}

#[derive(Default)]
pub struct Heard {
    tasks: Mutex<Vec<JoinHandle<()>>>,
    status: Arc<Mutex<HeardStatus>>,
    reports: Arc<Mutex<VecDeque<Report>>>,
    skims: Arc<Mutex<VecDeque<Skim>>>,
}

struct Shared {
    app: AppHandle,
    status: Arc<Mutex<HeardStatus>>,
    reports: Arc<Mutex<VecDeque<Report>>>,
    skims: Arc<Mutex<VecDeque<Skim>>>,
}

/// Whether a source's change goes in the connection log. Working is one entry, not one each time
/// the report count changes; a failure is one for each different reason; and starting up (not
/// working yet, with no reason: connecting) is no failure at all.
fn needs_note(was: &SourceStatus, now: &SourceStatus) -> bool {
    if !now.on {
        return false;
    }
    if now.ok {
        return !(was.on && was.ok);
    }
    !now.detail.is_empty() && (was.ok || !was.on || now.detail != was.detail)
}

impl Shared {
    fn publish(&self, change: impl FnOnce(&mut HeardStatus)) {
        let mut cur = self.status.guard();
        let before = cur.clone();
        change(&mut cur);
        for (service, name, was, now) in [("rbn", "Reverse Beacon Network", &before.rbn, &cur.rbn), ("psk", "PSK Reporter", &before.psk, &cur.psk)] {
            if needs_note(was, now) {
                let text = if now.ok { format!("{name}: working") } else { format!("{name}: {}", now.detail) };
                crate::netlog::note(service, now.ok, text);
            }
        }
        if *cur != before {
            let _ = self.app.emit(STATUS_EVENT, cur.clone());
        }
    }

    /// Keep these, less any already held, and tell the window.
    fn add(&self, new: Vec<Report>) {
        let mut added = Vec::new();
        {
            let mut all = self.reports.guard();
            for r in new {
                let dup = all.iter().rev().take(2000).any(|o| o.call == r.call && o.time == r.time && o.source == r.source && (o.freq_khz - r.freq_khz).abs() < 0.5);
                if !dup {
                    all.push_back(r.clone());
                    added.push(r);
                }
            }
            let cutoff = Utc::now() - KEEP_FOR;
            while all.len() > KEEP_MAX || all.front().is_some_and(|r| r.time < cutoff) {
                all.pop_front();
            }
        }
        if !added.is_empty() {
            let _ = self.app.emit(REPORTS_EVENT, added);
        }
    }

    /// Keep another station's skimmer spot, and let the oldest go.
    fn skim(&self, k: Skim) {
        let mut all = self.skims.guard();
        let cutoff = k.time - SKIMS_FOR;
        all.push_back(k);
        while all.len() > SKIMS_MAX || all.front().is_some_and(|s| s.time < cutoff) {
            all.pop_front();
        }
    }

    /// Where a station is: the middle of its country, from its callsign.
    fn place_of(&self, call: &str) -> Option<(f64, f64)> {
        let state = self.app.state::<AppState>();
        let cty = state.cty.guard();
        let c = cty.lookup(call)?;
        cty.coords(c.dxcc)
    }
}

/// The part of a callsign that identifies the station: `VK2YI/P` and `W1/VK2YI` are both VK2YI.
fn base_call(call: &str) -> String {
    let c = callsign::normalize(call);
    c.split('/').max_by_key(|p| p.len()).unwrap_or("").to_string()
}

fn same_station(a: &str, b: &str) -> bool {
    let (a, b) = (base_call(a), base_call(b));
    !a.is_empty() && a == b
}

/// The number before a word in a skimmer's comment: `17 dB`, `22 WPM`.
fn number_before<T: std::str::FromStr>(words: &[&str], unit: &str) -> Option<T> {
    words.iter().position(|w| w.eq_ignore_ascii_case(unit)).and_then(|i| i.checked_sub(1)).and_then(|i| words[i].parse().ok())
}

/// Another station's spot from a line of the Reverse Beacon Network.
fn parse_skim(line: &str, now: DateTime<Utc>) -> Option<Skim> {
    let s = parse_live(line, now)?;
    let words: Vec<&str> = s.comment.split_whitespace().collect();
    Some(Skim {
        time: s.time,
        dx: base_call(&s.call),
        skimmer: s.spotter.split('-').next().unwrap_or("").to_string(),
        band: s.band,
        snr: number_before(&words, "dB"),
        wpm: number_before(&words, "WPM"),
    })
}

/// Who heard each of `wanted` (a call, and a band or any) since `since`. `cont_of` gives a skimmer's continent.
fn summarize(
    skims: &VecDeque<Skim>,
    wanted: &[(String, Option<String>)],
    since: DateTime<Utc>,
    cont_of: impl Fn(&str) -> Option<String>,
    my_cont: &str,
) -> Vec<Option<RbnHeard>> {
    let calls: HashSet<String> = wanted.iter().map(|(c, _)| base_call(c)).collect();
    let mut by_call: HashMap<&str, Vec<&Skim>> = HashMap::new();
    for k in skims.iter().filter(|k| k.time >= since && calls.contains(&k.dx)) {
        by_call.entry(k.dx.as_str()).or_default().push(k);
    }
    let mut conts: HashMap<String, Option<String>> = HashMap::new();
    let mut cont = |skimmer: &str| conts.entry(skimmer.to_string()).or_insert_with(|| cont_of(skimmer)).clone().unwrap_or_default();
    wanted
        .iter()
        .map(|(call, band)| {
            let heard: Vec<&Skim> = by_call
                .get(base_call(call).as_str())?
                .iter()
                .copied()
                .filter(|k| band.is_none() || k.band == *band)
                .collect();
            let last = heard.iter().map(|k| k.time).max()?;
            let skimmers: HashSet<&str> = heard.iter().map(|k| k.skimmer.as_str()).collect();
            let best = heard.iter().filter(|k| k.snr.is_some()).max_by_key(|k| k.snr);
            let mut seen: Vec<String> = skimmers.iter().map(|s| cont(s)).filter(|c| !c.is_empty()).collect();
            let near = if my_cont.is_empty() { 0 } else { seen.iter().filter(|c| *c == my_cont).count() };
            seen.sort();
            seen.dedup();
            Some(RbnHeard {
                skimmers: skimmers.len(),
                best_snr: best.and_then(|k| k.snr),
                best_by: best.map(|k| k.skimmer.clone()).unwrap_or_default(),
                best_cont: best.map(|k| cont(&k.skimmer)).unwrap_or_default(),
                near,
                conts: seen,
                last,
                wpm: heard.iter().max_by_key(|k| k.time).and_then(|k| k.wpm),
            })
        })
        .collect()
}

/// A report from a line of the Reverse Beacon Network, if it's one of `me`:
/// `DX de W3DAN-#:   7028.00  VK2YI  CW  7 dB  19 WPM  CQ  0554Z`. `place_of` finds where a skimmer is.
fn parse_rbn(line: &str, me: &str, now: DateTime<Utc>, place_of: impl Fn(&str) -> Option<(f64, f64)>) -> Option<Report> {
    let s = parse_live(line, now)?;
    if !same_station(&s.call, me) {
        return None;
    }
    // The skimmer's callsign carries a "-#" (or "-1", ...) on the end.
    let skimmer = s.spotter.split('-').next().unwrap_or("").to_string();
    let (lat, lon) = place_of(&skimmer)?;
    let words: Vec<&str> = s.comment.split_whitespace().collect();
    let snr = number_before(&words, "dB");
    Some(Report {
        time: s.time,
        call: skimmer,
        lat,
        lon,
        freq_khz: s.freq_khz,
        band: s.band,
        mode: words.first().map_or_else(String::new, |w| w.to_ascii_uppercase()),
        snr,
        source: "rbn",
    })
}

/// The value of an attribute in an XML tag: ` name="value"`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// The reception reports in PSK Reporter's answer. A station is placed by its grid square, else by its callsign.
fn parse_psk(xml: &str, place_of: impl Fn(&str) -> Option<(f64, f64)>) -> Vec<Report> {
    let mut out = Vec::new();
    for tag in xml.split("<receptionReport ").skip(1) {
        let tag = tag.split("/>").next().unwrap_or("");
        // Each attribute is found by its name with a space before, so the tag is given one.
        let tag = format!(" {tag}");
        let (Some(call), Some(hz), Some(at)) = (attr(&tag, "receiverCallsign"), attr(&tag, "frequency"), attr(&tag, "flowStartSeconds")) else {
            continue;
        };
        let (Ok(hz), Ok(at)) = (hz.parse::<f64>(), at.parse::<i64>()) else { continue };
        let Some(time) = DateTime::from_timestamp(at, 0) else { continue };
        let place = attr(&tag, "receiverLocator").and_then(geo::center).or_else(|| place_of(call.split('-').next().unwrap_or(call)));
        let Some((lat, lon)) = place else { continue };
        let freq_khz = hz / 1000.0;
        out.push(Report {
            time,
            call: call.to_ascii_uppercase(),
            lat,
            lon,
            freq_khz,
            band: bands::from_khz(freq_khz).map(|b| b.name.to_string()),
            mode: attr(&tag, "mode").unwrap_or("").to_ascii_uppercase(),
            snr: attr(&tag, "sNR").and_then(|s| s.parse().ok()),
            source: "psk",
        });
    }
    out
}

async fn rbn_session(shared: &Shared, me: &str) -> String {
    let mut stream = match timeout(CONNECT_TIMEOUT, TcpStream::connect(RBN)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return e.to_string(),
        Err(_) => return "The Reverse Beacon Network did not answer".into(),
    };
    let started = tokio::time::Instant::now();
    let mut pending = String::new();
    let mut telnet = Telnet::default();
    let mut logged_in = false;
    let mut buf = [0u8; 4096];
    loop {
        let wait = if logged_in { Duration::from_secs(600) } else { CONNECT_TIMEOUT };
        let n = match timeout(wait, stream.read(&mut buf)).await {
            Ok(Ok(0)) => return "The Reverse Beacon Network closed the connection".into(),
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return e.to_string(),
            // Quiet for ten minutes: make sure it's still there.
            Err(_) if logged_in => {
                if stream.write_all(b"\r\n").await.is_err() {
                    return "The connection to the Reverse Beacon Network was lost".into();
                }
                continue;
            }
            Err(_) => 0,
        };
        pending.push_str(&telnet.text(&buf[..n]));
        if !logged_in && (asks_for_login(&pending) || started.elapsed() >= CONNECT_TIMEOUT) {
            if stream.write_all(format!("{me}\r\n").as_bytes()).await.is_err() {
                return "The Reverse Beacon Network closed the connection".into();
            }
            logged_in = true;
            pending.clear();
            shared.publish(|s| s.rbn = SourceStatus { on: true, ok: true, detail: format!("{}:{}", RBN.0, RBN.1) });
            continue;
        }
        while let Some(end) = pending.find('\n') {
            let line: String = pending.drain(..=end).collect();
            // Most lines are other people's: a quick look before reading one as yours. The rest are kept for
            // saying who's being heard.
            if line.to_ascii_uppercase().contains(me)
                && let Some(r) = parse_rbn(&line, me, Utc::now(), |c| shared.place_of(c))
            {
                shared.add(vec![r]);
            } else if let Some(k) = parse_skim(&line, Utc::now()) {
                shared.skim(k);
            }
        }
        // A node that never sends a line break shouldn't fill the memory.
        if pending.len() > 8192 {
            pending.clear();
        }
    }
}

async fn rbn_task(shared: Arc<Shared>, me: String) {
    loop {
        let why = rbn_session(&shared, &me).await;
        shared.publish(|s| s.rbn = SourceStatus { on: true, ok: false, detail: why });
        tokio::time::sleep(RETRY).await;
    }
}

async fn psk_query(http: &reqwest::Client, me: &str, since: i32) -> Result<String, String> {
    let r = http
        .get(PSK_URL)
        .query(&[("senderCallsign", me), ("flowStartSeconds", &since.to_string()), ("rronly", "1"), ("rptlimit", "1000")])
        .send()
        .await
        .map_err(|e| format!("PSK Reporter: {}", e.without_url()))?;
    if !r.status().is_success() {
        return Err(format!("PSK Reporter answered {}", r.status()));
    }
    r.text().await.map_err(|e| format!("PSK Reporter: {}", e.without_url()))
}

async fn psk_task(shared: Arc<Shared>, me: String) {
    let http = match reqwest::Client::builder().user_agent(crate::commands::qrz_agent()).timeout(Duration::from_secs(40)).build() {
        Ok(h) => h,
        Err(e) => {
            shared.publish(|s| s.psk = SourceStatus { on: true, ok: false, detail: e.to_string() });
            return;
        }
    };
    let mut first = true;
    loop {
        // The first look goes back two hours, for the map's slider; after that, a little more than the wait.
        let since = if first { -7200 } else { -1200 };
        match psk_query(&http, &me, since).await {
            Ok(xml) => {
                first = false;
                let found = parse_psk(&xml, |c| shared.place_of(c));
                let n = found.len();
                shared.add(found);
                shared.publish(|s| s.psk = SourceStatus { on: true, ok: true, detail: format!("{n} reports at the last look") });
            }
            Err(e) => shared.publish(|s| s.psk = SourceStatus { on: true, ok: false, detail: e }),
        }
        tokio::time::sleep(PSK_EVERY).await;
    }
}

impl Heard {
    /// (Re)start the sources that `cfg` turns on, listening for `login`'s callsign.
    pub fn start(&self, app: AppHandle, cfg: &ClusterConfig, login: &str) {
        for t in self.tasks.guard().drain(..) {
            t.abort();
        }
        let shared = Arc::new(Shared { app, status: self.status.clone(), reports: self.reports.clone(), skims: self.skims.clone() });
        // The callsign, not the cluster login's number (VK2YI-1, a second program's): skimmers hear VK2YI.
        let me = callsign::normalize(login.split('-').next().unwrap_or(login));
        if !callsign::is_plausible(&me) {
            let why = "Enter your callsign to see where you are heard".to_string();
            shared.publish(|s| {
                s.rbn = SourceStatus { on: cfg.rbn, ok: false, detail: if cfg.rbn { why.clone() } else { String::new() } };
                s.psk = SourceStatus { on: cfg.psk, ok: false, detail: if cfg.psk { why.clone() } else { String::new() } };
            });
            return;
        }
        shared.publish(|s| {
            s.rbn = SourceStatus { on: cfg.rbn, ok: false, detail: String::new() };
            s.psk = SourceStatus { on: cfg.psk, ok: false, detail: String::new() };
        });
        let mut tasks = self.tasks.guard();
        if cfg.rbn {
            tasks.push(tauri::async_runtime::spawn(rbn_task(shared.clone(), me.clone())));
        }
        if cfg.psk {
            tasks.push(tauri::async_runtime::spawn(psk_task(shared, me)));
        }
    }

    pub fn status(&self) -> HeardStatus {
        self.status.guard().clone()
    }

    pub fn reports(&self) -> Vec<Report> {
        self.reports.guard().iter().cloned().collect()
    }

    /// Who's heard each of `wanted` (a call, and a band or any) in the last `minutes`.
    pub fn rbn_heard(
        &self,
        wanted: &[(String, Option<String>)],
        minutes: i64,
        cont_of: impl Fn(&str) -> Option<String>,
        my_cont: &str,
    ) -> Vec<Option<RbnHeard>> {
        summarize(&self.skims.guard(), wanted, Utc::now() - Days::minutes(minutes), cont_of, my_cont)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(c: &str) -> Option<(f64, f64)> {
        match c {
            "W3DAN" => Some((38.0, -77.0)),
            "RC9O" => Some((55.0, 83.0)),
            _ => None,
        }
    }

    #[test]
    fn a_skimmer_line_of_yours_is_a_report() {
        let now = DateTime::parse_from_rfc3339("2026-12-01T05:55:00Z").unwrap().to_utc();
        let line = "DX de W3DAN-#:   14028.00  VK2YI/P      CW    17 dB  22 WPM  CQ      0554Z";
        let r = parse_rbn(line, "VK2YI", now, place).expect("a report");
        assert_eq!((r.call.as_str(), r.mode.as_str(), r.snr, r.band.as_deref(), r.source), ("W3DAN", "CW", Some(17), Some("20m"), "rbn"));
        assert_eq!((r.lat, r.lon), (38.0, -77.0));
        // Someone else's spot, and a skimmer we can't place, are not.
        assert!(parse_rbn("DX de W3DAN-#:   7028.00  DL7JWN  CW  7 dB  19 WPM  CQ  0554Z", "VK2YI", now, place).is_none());
        assert!(parse_rbn("DX de NOWHERE-#:  14028.00  VK2YI  CW  7 dB  19 WPM  CQ  0554Z", "VK2YI", now, place).is_none());
    }

    #[test]
    fn psk_reporter_reports_are_placed_by_grid_square() {
        let xml = r#"<?xml version="1.0"?>
<receptionReports >
  <lastSequenceNumber value="1"/>
  <receptionReport receiverCallsign="EC4K" receiverLocator="IN80ck55" senderCallsign="VK2YI" senderLocator="QF56" frequency="14074195" flowStartSeconds="1796104470" mode="FT8" sNR="-20" />
  <receptionReport receiverCallsign="RC9O-1" receiverLocator="" senderCallsign="VK2YI" frequency="7075886" flowStartSeconds="1796104400" mode="FT4" />
  <receptionReport receiverCallsign="NOPE" senderCallsign="VK2YI" frequency="7075886" flowStartSeconds="1796104400" mode="FT4" />
</receptionReports>"#;
        let r = parse_psk(xml, place);
        assert_eq!(r.len(), 2, "the one with no place is left out");
        assert_eq!((r[0].call.as_str(), r[0].mode.as_str(), r[0].snr, r[0].band.as_deref()), ("EC4K", "FT8", Some(-20), Some("20m")));
        assert!((r[0].freq_khz - 14074.195).abs() < 1e-6);
        // IN80ck55 is in Madrid: 40.4 N, 3.8 W.
        assert!((r[0].lat - 40.44).abs() < 0.1 && (r[0].lon + 3.79).abs() < 0.1, "{:?}", (r[0].lat, r[0].lon));
        assert_eq!((r[1].lat, r[1].lon, r[1].snr), (55.0, 83.0, None));
    }

    #[test]
    fn who_hears_another_station() {
        let now = DateTime::parse_from_rfc3339("2026-12-01T05:55:00Z").unwrap().to_utc();
        let lines = [
            "DX de W3DAN-#:   14025.00  3Y0J        CW    17 dB  22 WPM  CQ      0550Z",
            "DX de JA1XYZ-#:  14025.10  3Y0J/P      CW    24 dB  23 WPM  CQ      0552Z",
            "DX de W3DAN-#:   14025.00  3Y0J        CW    19 dB  23 WPM  CQ      0553Z",
            "DX de W3DAN-#:   7025.00   3Y0J        CW     9 dB  23 WPM  CQ      0554Z",
            "DX de W3DAN-#:   14030.00  K1ABC       CW    30 dB  30 WPM  CQ      0554Z",
        ];
        let skims: VecDeque<Skim> = lines.iter().filter_map(|l| parse_skim(l, now)).collect();
        assert_eq!(skims.len(), 5);
        let cont = |s: &str| Some(if s.starts_with('J') { "AS" } else { "NA" }.to_string());
        let wanted = [("3Y0J".to_string(), Some("20m".to_string())), ("3Y0J".to_string(), None), ("VP8X".to_string(), None)];
        let got = summarize(&skims, &wanted, now - Days::minutes(10), cont, "NA");
        let on20 = got[0].as_ref().expect("heard on 20m");
        assert_eq!((on20.skimmers, on20.best_snr, on20.best_by.as_str(), on20.best_cont.as_str()), (2, Some(24), "JA1XYZ", "AS"));
        assert_eq!((on20.near, on20.conts.clone(), on20.wpm), (1, vec!["AS".to_string(), "NA".to_string()], Some(23)));
        assert_eq!(got[1].as_ref().unwrap().skimmers, 2, "40m too, by a skimmer already counted");
        assert!(got[2].is_none());
        // Too long ago.
        assert!(summarize(&skims, &wanted[..1], now, cont, "NA")[0].is_none());
    }

    #[test]
    fn portable_calls_are_the_same_station() {
        assert!(same_station("VK2YI/P", "vk2yi"));
        assert!(same_station("W1/VK2YI", "VK2YI"));
        assert!(!same_station("VK2YIA", "VK2YI"));
    }
}

#[cfg(test)]
mod connection_log_tests {
    use super::*;

    fn st(on: bool, ok: bool, detail: &str) -> SourceStatus {
        SourceStatus { on, ok, detail: detail.into() }
    }

    #[test]
    fn notes_only_real_changes() {
        // Turned on, or restarted: connecting isn't a failure.
        assert!(!needs_note(&st(false, false, ""), &st(true, false, "")));
        assert!(!needs_note(&st(true, true, "5 reports at the last look"), &st(true, false, "")));
        // Working: once, not again as the count changes.
        assert!(needs_note(&st(true, false, ""), &st(true, true, "5 reports at the last look")));
        assert!(!needs_note(&st(true, true, "5 reports at the last look"), &st(true, true, "6 reports at the last look")));
        // A real failure, and a different one.
        assert!(needs_note(&st(true, true, "x"), &st(true, false, "PSK Reporter answered 503")));
        assert!(!needs_note(&st(true, false, "timed out"), &st(true, false, "timed out")));
        assert!(needs_note(&st(true, false, "timed out"), &st(true, false, "PSK Reporter answered 503")));
    }
}
