//! DX cluster: a telnet connection to a DXSpider (or similar) node, logging in
//! with the station's callsign and passing each spot on with its DXCC country.

use crate::lock::LockExt;
use crate::commands::AppState;
use crate::dxcc::Country;
use crate::dxped::{self, Dxpedition};
use crate::{bands, callsign};
use chrono::{DateTime, Duration as Days, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub const SPOT_EVENT: &str = "cluster-spot";
pub const STATUS_EVENT: &str = "cluster-status";

/// Spots kept for the UI to catch up with when it starts, and for the map's time
/// slider: those from the last six hours, up to a limit for busy clusters.
const KEEP_FOR: Days = Days::hours(6);
const KEEP_MAX: usize = 8000;
/// Spots asked for after logging in, so the list isn't empty until the next one.
const BACKLOG: u32 = 200;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Log in anyway if the node hasn't asked for a callsign by then.
const LOGIN_WAIT: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(20);
/// After the node refuses the login (the callsign is logged in elsewhere, say): long enough
/// not to knock the other login off over and over, short enough to come back by itself.
const RETRY_REFUSED: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClusterConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    /// Login callsign; empty uses the station callsign.
    pub callsign: String,
    /// Mark, in the cluster list, when the station's own callsign is spotted.
    pub alert_spotted: bool,
    /// What to alert to when a station is spotted or decoded in WSJT-X: "country" (a new one), "band"
    /// (a country new on its band), "mode" (new in its mode class), "confirm" (worked, not confirmed), "lotw"
    /// (confirmed by card, not LoTW), "award" (a new unit for an award: a zone, a prefix).
    pub alert_needed: Vec<String>,
    /// Bands whose spots aren't shown, e.g. "2m": spots from far away that can't be worked.
    pub hide_bands: Vec<String>,
    /// Mode classes whose spots aren't shown: "CW", "PH" (phone) or "DG" (digital).
    pub hide_modes: Vec<String>,
    /// Listen to the Reverse Beacon Network (CW and RTTY) for stations hearing your callsign, for the map.
    pub rbn: bool,
    /// Ask PSK Reporter (digital modes) which stations hear your callsign, for the map.
    pub psk: bool,
    /// Clusters the operator has added to the list to choose from, as "host:port".
    pub nodes: Vec<String>,
    /// A park activation's Spot me (and the field view's SPOT) goes to the DX cluster too, with the park at the start of
    /// the comment ("POTA AU-1961"), for hunters who watch the cluster. Off unless chosen: many cluster operators
    /// frown on spotting yourself, and some nodes refuse it.
    pub self_spot_parks: bool,
}

impl Default for ClusterConfig {
    fn default() -> Self {
        ClusterConfig {
            alert_needed: vec!["country".into()],
            enabled: true,
            host: "hrd.wa9pie.net".into(),
            port: 8000,
            callsign: String::new(),
            alert_spotted: true,
            hide_bands: Vec::new(),
            hide_modes: Vec::new(),
            rbn: false,
            psk: false,
            nodes: Vec::new(),
            self_spot_parks: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ClusterStatus {
    pub connected: bool,
    /// "host:port" of the node, while enabled.
    pub node: String,
    pub error: Option<String>,
    /// After another program logged in with the same name: the next name to use here instead (KQ4WLR-1).
    pub clash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spot {
    pub time: DateTime<Utc>,
    pub freq_khz: f64,
    pub call: String,
    pub spotter: String,
    pub comment: String,
    pub band: Option<String>,
    #[serde(flatten)]
    pub country: Option<Country>,
    /// The announced DX operation this station is on, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dxpedition: Option<Dxpedition>,
    /// The DXCC number of the spotter's country, for drawing where the spot came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spotter_dxcc: Option<u32>,
}

/// The cluster command that spots `call`: `DX 14025.0 3B9KW comment`.
pub fn spot_line(freq_khz: f64, call: &str, comment: &str) -> Option<String> {
    let call = callsign::normalize(call);
    if !callsign::is_plausible(&call) || !(1800.0..=1_300_000.0).contains(&freq_khz) {
        return None;
    }
    // One short line: no control characters, so nothing else can be sent with it.
    let comment: String = comment.chars().filter(|c| !c.is_control()).take(30).collect();
    Some(format!("DX {freq_khz:.1} {call} {}", comment.trim()).trim_end().to_string())
}

fn is_time(t: &str) -> bool {
    t.len() == 5 && t.ends_with('Z') && t[..4].chars().all(|c| c.is_ascii_digit())
}

/// Today's `HHMMZ`, or yesterday's if that would be in the future.
fn time_today(hhmm: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let t = NaiveTime::parse_from_str(&hhmm[..4], "%H%M").ok()?;
    let at = now.date_naive().and_time(t).and_utc();
    Some(if at > now + Days::minutes(5) { at - Days::days(1) } else { at })
}

fn spot(time: DateTime<Utc>, freq: &str, call: &str, spotter: &str, comment: String) -> Option<Spot> {
    let freq_khz: f64 = freq.parse().ok()?;
    let call = callsign::normalize(call);
    if !callsign::is_plausible(&call) {
        return None;
    }
    Some(Spot {
        time,
        freq_khz,
        band: bands::from_khz(freq_khz).map(|b| b.name.to_string()),
        call,
        spotter: spotter.trim().to_ascii_uppercase(),
        comment,
        country: None,
        dxpedition: None,
        spotter_dxcc: None,
    })
}

/// The line without control characters: DXSpider ends live spots with a bell (BEL).
fn printable(line: &str) -> String {
    line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// A live spot: `DX de W3LPL:     14025.0  JA1ABC       CW 599 TU      1234Z`,
/// sometimes with the spotter's locator after the time.
pub fn parse_live(line: &str, now: DateTime<Utc>) -> Option<Spot> {
    let line = printable(line);
    let rest = line.trim().strip_prefix("DX de ")?;
    let (spotter, rest) = rest.split_once(':')?;
    let mut words = rest.split_whitespace();
    let freq = words.next()?;
    let call = words.next()?;
    let tail: Vec<&str> = words.collect();
    let at = tail.iter().rposition(|t| is_time(t));
    let time = at.and_then(|i| time_today(tail[i], now)).unwrap_or(now);
    let comment = tail[..at.unwrap_or(tail.len())].join(" ");
    spot(time, freq, call, spotter, comment)
}

/// A spot from `sh/dx`: `14074.0  JA1ABC  23-Nov-2026 0123Z  FT8 -10dB   <W3LPL>`.
pub fn parse_show_dx(line: &str) -> Option<Spot> {
    let line = printable(line);
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() < 5 {
        return None;
    }
    let date = NaiveDate::parse_from_str(words[2], "%d-%b-%Y").ok()?;
    if !is_time(words[3]) {
        return None;
    }
    let time = date.and_time(NaiveTime::parse_from_str(&words[3][..4], "%H%M").ok()?).and_utc();
    let last = words[words.len() - 1];
    let spotter = last.strip_prefix('<')?.strip_suffix('>')?;
    spot(time, words[0], words[1], spotter, words[4..words.len() - 1].join(" "))
}

/// Remove telnet commands (IAC sequences) from received bytes, read by read. A command can be cut in two between reads,
/// so what's unfinished at the end of one is kept and finished with the next, instead of leaking into the text.
#[derive(Default)]
pub(crate) struct Telnet {
    carry: Vec<u8>,
    /// The start of a UTF-8 character whose other bytes are in the next read.
    utf8: Vec<u8>,
}

/// The most of an unfinished subnegotiation kept for the next read: real ones (terminal type, window size) are a few
/// bytes, so past this it's taken as never ending and dropped, and not much text is lost with it.
const TELNET_CARRY_MAX: usize = 256;

impl Telnet {
    /// The text in a read: telnet commands out, and a character cut in two between reads kept for the next.
    pub(crate) fn text(&mut self, bytes: &[u8]) -> String {
        let mut clean = std::mem::take(&mut self.utf8);
        clean.extend(self.strip(bytes));
        let cut = incomplete_utf8(&clean);
        self.utf8 = clean.split_off(clean.len() - cut);
        String::from_utf8_lossy(&clean).into_owned()
    }

    pub(crate) fn strip(&mut self, bytes: &[u8]) -> Vec<u8> {
        // Nearly always nothing is carried: then the read is worked on as it is.
        let joined;
        let data: &[u8] = if self.carry.is_empty() {
            bytes
        } else {
            let mut c = std::mem::take(&mut self.carry);
            c.extend_from_slice(bytes);
            joined = c;
            &joined
        };
        let mut out = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            if data[i] != 0xFF {
                out.push(data[i]);
                i += 1;
                continue;
            }
            // IAC IAC is a literal 0xFF; IAC SB ... IAC SE is a subnegotiation; WILL, WONT, DO and DONT are IAC, the
            // command and an option; any other command (NOP, GA...) is just IAC and the command.
            match data.get(i + 1) {
                Some(0xFF) => {
                    out.push(0xFF);
                    i += 2;
                }
                Some(0xFA) => {
                    let Some(end) = (i + 2..data.len().saturating_sub(1)).find(|&j| data[j] == 0xFF && data[j + 1] == 0xF0) else {
                        // Not ended yet: the rest waits for the next read.
                        if data.len() - i <= TELNET_CARRY_MAX {
                            self.carry = data[i..].to_vec();
                        }
                        break;
                    };
                    i = end + 2;
                }
                Some(0xFB..=0xFE) if i + 2 < data.len() => i += 3,
                // WILL, WONT, DO or DONT without its option yet, or a lone IAC: finished by the next read.
                Some(0xFB..=0xFE) | None => {
                    self.carry = data[i..].to_vec();
                    break;
                }
                Some(_) => i += 2,
            }
        }
        out
    }
}

/// How many bytes at the end of `b` start a UTF-8 character that isn't finished (0 if the last one is).
fn incomplete_utf8(b: &[u8]) -> usize {
    for back in 1..=b.len().min(3) {
        let byte = b[b.len() - back];
        if byte & 0xC0 == 0x80 {
            continue;
        }
        let need = match byte {
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            _ => 1,
        };
        return if need > back { back } else { 0 };
    }
    0
}

/// `Telnet::strip` for bytes that stand alone: anything unfinished at the end is dropped.
#[cfg(test)]
pub(crate) fn strip_telnet(bytes: &[u8]) -> Vec<u8> {
    Telnet::default().strip(bytes)
}

/// The next login to try after a clash: KQ4WLR → KQ4WLR-1, KQ4WLR-1 → KQ4WLR-2.
pub fn next_login(login: &str) -> String {
    match login.rsplit_once('-') {
        Some((base, n)) if !base.is_empty() && n.parse::<u32>().is_ok() => format!("{base}-{}", n.parse::<u32>().unwrap_or(0) + 1),
        _ => format!("{login}-1"),
    }
}

/// Why the node turned the login away, or cut the session, if this line says it did, and the name to log in as
/// instead when it's because another program has this one. Either way only the operator can fix it.
fn login_refused(line: &str, login: &str) -> Option<(String, Option<String>)> {
    let l = line.to_ascii_lowercase();
    let next = next_login(login);
    if l.contains("already connected") {
        // Some nodes keep the first session and turn the second away.
        return Some((
            format!(
                "{login} is already logged in to this cluster from another program (another copy of QSOXchange, say). \
                 Log in here as {next}, or another name under Settings → DX cluster"
            ),
            Some(next),
        ));
    }
    if l.contains("replaced this connection") {
        // DXSpider keeps the newest session and drops the older one, so two programs
        // using one callsign would knock each other off for ever.
        return Some((
            format!(
                "Another program (another copy of QSOXchange, say) logged in as {login} on this cluster and replaced \
                 this connection. Give each its own name: {next} here, or another under Settings → DX cluster"
            ),
            Some(next),
        ));
    }
    l.contains("not a valid callsign").then(|| (format!("The cluster doesn't accept {login} as a callsign"), None))
}

pub(crate) fn asks_for_login(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("login:") || t.contains("your call") || t.contains("callsign:")
}

#[derive(Default)]
pub struct Cluster {
    /// Lines to send to the cluster (spots), for the connection to write.
    outbox: Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>,
    task: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<ClusterStatus>>,
    spots: Arc<Mutex<VecDeque<Spot>>>,
    /// Which connection is the current one: counted up by each `start`.
    epoch: Arc<AtomicU64>,
}

struct Shared {
    app: AppHandle,
    status: Arc<Mutex<ClusterStatus>>,
    spots: Arc<Mutex<VecDeque<Spot>>>,
    epoch: Arc<AtomicU64>,
    /// The connection this is for: once another has started, what this one says isn't the status any more.
    mine: u64,
}

impl Shared {
    fn publish(&self, status: ClusterStatus) {
        // An old connection, stopped but not yet at its next await, mustn't say it's connected over the new one.
        if self.epoch.load(Ordering::SeqCst) != self.mine {
            return;
        }
        let mut cur = self.status.guard();
        if *cur != status {
            match (&status.error, status.connected) {
                (Some(e), _) => crate::netlog::note("cluster", false, e.clone()),
                (None, true) => crate::netlog::note("cluster", true, format!("Connected to {}", status.node)),
                (None, false) if cur.connected => crate::netlog::note("cluster", true, "Disconnected"),
                _ => {}
            }
            *cur = status.clone();
            let _ = self.app.emit(STATUS_EVENT, status);
        }
    }

    fn add(&self, mut spot: Spot) {
        let state = self.app.state::<AppState>();
        {
            let cty = state.cty.guard();
            spot.country = cty.lookup(&spot.call);
            spot.spotter_dxcc = cty.lookup(&spot.spotter).map(|c| c.dxcc);
        }
        spot.dxpedition = dxped::find(&state.dxpeditions.guard(), &spot.call, spot.time.date_naive()).cloned();
        {
            let mut spots = self.spots.guard();
            if spots.iter().any(|s| s.call == spot.call && s.freq_khz == spot.freq_khz && s.time == spot.time) {
                return;
            }
            spots.push_back(spot.clone());
            let cutoff = Utc::now() - KEEP_FOR;
            while spots.len() > KEEP_MAX || spots.front().is_some_and(|s| s.time < cutoff) {
                spots.pop_front();
            }
        }
        let _ = self.app.emit(SPOT_EVENT, spot);
    }
}

/// How a session ended: worth trying again, or not until the operator changes something.
enum End {
    Retry(String),
    Stop(String),
    /// Another program has this name: logging in again would only knock it off in turn, so stop, and say which name
    /// to use instead.
    Clash(String, String),
}

impl From<String> for End {
    fn from(e: String) -> Self {
        End::Retry(e)
    }
}

async fn session(
    shared: &Shared,
    cfg: &ClusterConfig,
    login: &str,
    node: &str,
    outbox: &mut tokio::sync::mpsc::UnboundedReceiver<String>,
) -> Result<(), End> {
    let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect((cfg.host.as_str(), cfg.port)))
        .await
        .map_err(|_| format!("{node} did not answer"))?
        .map_err(|e| format!("{node}: {e}"))?;
    let mut pending = String::new();
    let mut telnet = Telnet::default();
    // The node's last words that weren't a spot, for saying why it hung up.
    let mut last_said = String::new();
    let mut logged_in = false;
    let started = tokio::time::Instant::now();
    let mut buf = [0u8; 4096];
    loop {
        let wait = if logged_in { Duration::from_secs(3600) } else { LOGIN_WAIT };
        let n = tokio::select! {
            // Something to send, such as a spot: only once logged in.
            line = outbox.recv(), if logged_in => {
                if let Some(line) = line {
                    stream.write_all(format!("{line}\r\n").as_bytes()).await.map_err(|e| format!("{node}: {e}"))?;
                }
                continue;
            }
            read = timeout(wait, stream.read(&mut buf)) => match read {
                Ok(Ok(0)) => {
                    return Err(End::Retry(match last_said.as_str() {
                        "" => format!("{node} closed the connection"),
                        said => format!("{node} closed the connection: “{said}”"),
                    }));
                }
                Ok(Ok(n)) => n,
                Ok(Err(e)) => return Err(End::Retry(format!("{node}: {e}"))),
                // Quiet for an hour: make sure the connection is still there.
                Err(_) if logged_in => {
                    stream.write_all(b"\r\n").await.map_err(|e| format!("{node}: {e}"))?;
                    continue;
                }
                Err(_) => 0,
            },
        };
        pending.push_str(&telnet.text(&buf[..n]));
        // The login prompt has no line ending, so look at what's waiting too.
        if !logged_in && (asks_for_login(&pending) || started.elapsed() >= LOGIN_WAIT) {
            let hello = format!("{login}\r\nsh/dx {BACKLOG}\r\n");
            stream.write_all(hello.as_bytes()).await.map_err(|e| format!("{node}: {e}"))?;
            logged_in = true;
            pending.clear();
            shared.publish(ClusterStatus { connected: true, node: node.to_string(), ..Default::default() });
            continue;
        }
        while let Some(end) = pending.find('\n') {
            let line: String = pending.drain(..=end).collect();
            let line = line.trim_end();
            if let Some(s) = parse_live(line, Utc::now()).or_else(|| parse_show_dx(line)) {
                shared.add(s);
            } else if let Some((e, next)) = login_refused(line, login) {
                return Err(match next {
                    Some(next) => End::Clash(e, next),
                    None => End::Stop(e),
                });
            } else if !line.trim().is_empty() {
                last_said = line.trim().chars().take(140).collect();
            }
        }
        // A node that never sends a line break shouldn't fill the memory (as for the RBN).
        if pending.len() > 8192 {
            pending.clear();
        }
    }
}

impl Cluster {
    /// (Re)connect with `cfg`, logging in as `login`; disconnect if disabled.
    pub fn start(&self, app: AppHandle, cfg: ClusterConfig, login: String) {
        if let Some(t) = self.task.guard().take() {
            t.abort();
        }
        let shared = Shared {
            app,
            status: self.status.clone(),
            spots: self.spots.clone(),
            epoch: self.epoch.clone(),
            mine: self.epoch.fetch_add(1, Ordering::SeqCst) + 1,
        };
        *self.outbox.guard() = None;
        if !cfg.enabled {
            shared.publish(ClusterStatus::default());
            return;
        }
        let node = format!("{}:{}", cfg.host, cfg.port);
        if login.trim().is_empty() {
            shared.publish(ClusterStatus {
                node,
                error: Some("Enter your callsign to log in to the DX cluster".into()),
                ..Default::default()
            });
            return;
        }
        // Not connected until the new session says so: a spot sent now would be queued for a login that hasn't happened.
        shared.publish(ClusterStatus { node: node.clone(), ..Default::default() });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        *self.outbox.guard() = Some(tx);
        let task = tauri::async_runtime::spawn(async move {
            let login = callsign::normalize(&login);
            loop {
                let (error, wait) = match session(&shared, &cfg, &login, &node, &mut rx).await {
                    Ok(()) => continue,
                    Err(End::Retry(e)) => (e, RETRY),
                    // Refused (another program has the same callsign, say): trying again at
                    // once would only knock that program off in turn, so wait a while.
                    Err(End::Stop(e)) => (format!("{e}. Trying again in {} minutes.", RETRY_REFUSED.as_secs() / 60), RETRY_REFUSED),
                    Err(End::Clash(e, next)) => {
                        // Not again by itself: the operator picks the name (one click on the suggestion).
                        shared.publish(ClusterStatus { node: node.clone(), error: Some(e), clash: Some(next), ..Default::default() });
                        return;
                    }
                };
                // What was queued for the session that ended (a spot, sh/dx) isn't sent at the next login, minutes later
                // and maybe for a station that's gone: dropped. A spot was said to be sent, so it's said that it wasn't.
                // New ones aren't taken while it's down (`spot` checks).
                let dropped: Vec<String> = std::iter::from_fn(|| rx.try_recv().ok()).filter(|l| l.starts_with("DX ")).collect();
                let error = if dropped.is_empty() { error } else { format!("{error}. Not sent, as the connection went: {}", dropped.join("; ")) };
                shared.publish(ClusterStatus { connected: false, node: node.clone(), error: Some(error), ..Default::default() });
                tokio::time::sleep(wait).await;
            }
        });
        *self.task.guard() = Some(task);
    }

    /// Send a spot of `call` on `freq_khz` to the cluster, if it's connected.
    pub fn spot(&self, freq_khz: f64, call: &str, comment: &str) -> Result<String, String> {
        let line = spot_line(freq_khz, call, comment).ok_or("That isn't a callsign and frequency a cluster would take")?;
        if !self.status.guard().connected {
            return Err("The DX cluster isn't connected".into());
        }
        let tx = self.outbox.guard().clone().ok_or("The DX cluster is off")?;
        tx.send(line.clone()).map_err(|_| "The DX cluster connection has gone".to_string())?;
        Ok(line)
    }

    /// Ask the node for its recent spots again (`sh/dx`), for when the list looks stale. Spots already held are skipped.
    pub fn refresh(&self) -> Result<(), String> {
        if !self.status.guard().connected {
            return Err("The DX cluster isn't connected".into());
        }
        let tx = self.outbox.guard().clone().ok_or("The DX cluster is off")?;
        tx.send(format!("sh/dx {BACKLOG}")).map_err(|_| "The DX cluster connection has gone".to_string())
    }

    pub fn status(&self) -> ClusterStatus {
        self.status.guard().clone()
    }

    pub fn spots(&self) -> Vec<Spot> {
        self.spots.guard().iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn spot_lines() {
        assert_eq!(spot_line(14025.0, "3b9kw", "CQ 599").as_deref(), Some("DX 14025.0 3B9KW CQ 599"));
        assert_eq!(spot_line(7130.04, "VK2YI", "").as_deref(), Some("DX 7130.0 VK2YI"));
        // Nothing can ride along on the line, and a long comment is cut.
        let line = spot_line(14025.0, "K1ABC", "hi\r\nbye\u{7} and a very long comment that goes on and on").unwrap();
        assert!(!line.contains(['\r', '\n', '\u{7}']));
        assert!(line.len() <= "DX 14025.0 K1ABC ".len() + 30);
        assert_eq!(spot_line(14025.0, "not a call", ""), None);
        assert_eq!(spot_line(5.0, "K1ABC", ""), None);
    }

    #[test]
    fn reads_older_cluster_settings() {
        // Settings from before the filters, and with the sound option that's gone.
        let old: ClusterConfig = serde_json::from_str(
            r#"{"enabled":true,"host":"hrd.wa9pie.net","port":8000,"callsign":"VK2YII","alert_spotted":true,"alert_sound":true}"#,
        )
        .unwrap();
        assert!(old.alert_spotted && old.hide_bands.is_empty() && old.hide_modes.is_empty());
        let filtered: ClusterConfig = serde_json::from_str(r#"{"hide_bands":["2m","70cm"],"hide_modes":["PH"]}"#).unwrap();
        assert_eq!((filtered.hide_bands.len(), filtered.hide_modes.as_slice()), (2, ["PH".to_string()].as_slice()));
        // Everything else keeps its default.
        assert!(filtered.enabled && filtered.alert_spotted);
    }

    #[test]
    fn the_next_name_after_a_clash() {
        assert_eq!(next_login("KQ4WLR"), "KQ4WLR-1");
        assert_eq!(next_login("KQ4WLR-1"), "KQ4WLR-2");
        assert_eq!(next_login("KQ4WLR-9"), "KQ4WLR-10");
        assert_eq!(next_login("VK2YI/P"), "VK2YI/P-1");
    }

    #[test]
    fn a_second_login_is_explained() {
        // What WA9PIE-2 (DXSpider) really sends the older session.
        let said = "Another authenticated session for VK2YI has replaced this connection.";
        let (why, next) = login_refused(said, "VK2YI").unwrap();
        assert!(why.contains("replaced this connection") && why.contains("VK2YI-1"), "{why}");
        assert_eq!(next.as_deref(), Some("VK2YI-1"));
        // A number already there: the next one.
        let (why, next) = login_refused(said, "VK2YI-1").unwrap();
        assert!(why.contains("VK2YI-2 here"), "{why}");
        assert_eq!(next.as_deref(), Some("VK2YI-2"));
        // Nodes that turn the second session away say so another way.
        assert!(login_refused("Sorry, VK2YI is already connected", "VK2YI").unwrap().0.contains("another program"));
        assert_eq!(login_refused("VK2Y1 is not a valid callsign", "VK2Y1").unwrap().1, None);
        // Spots and chatter aren't refusals.
        assert!(login_refused("DX de RW4WI:     14028.2  R4WD         CQ WW CW DX Contest            0419Z", "VK2YI").is_none());
        assert!(login_refused("Hello VK2YI, this is WA9PIE-2 in Prosper, TX", "VK2YI").is_none());
    }

    #[test]
    fn live_spots() {
        let now = Utc.with_ymd_and_hms(2026, 11, 23, 12, 40, 0).unwrap();
        let s = parse_live("DX de W3LPL:     14025.0  JA1ABC       CW 599 TU                      1234Z", now).unwrap();
        assert_eq!((s.call.as_str(), s.spotter.as_str(), s.freq_khz), ("JA1ABC", "W3LPL", 14025.0));
        assert_eq!(s.comment, "CW 599 TU");
        assert_eq!(s.band.as_deref(), Some("20m"));
        assert_eq!(s.time, Utc.with_ymd_and_hms(2026, 11, 23, 12, 34, 0).unwrap());
        // DXSpider rings a bell after live spots.
        let s = parse_live("DX de W5WX:      7207.5  K1KI         CT                             0140Z\x07\x07", now).unwrap();
        assert_eq!((s.comment.as_str(), s.time), ("CT", Utc.with_ymd_and_hms(2026, 11, 23, 1, 40, 0).unwrap()));
        // With the spotter's locator after the time, and a time just before midnight.
        let s = parse_live("DX de VK2YI-#:   7074.0  ZL1ABC       FT8 -10dB              2358Z RF73", now).unwrap();
        assert_eq!((s.spotter.as_str(), s.comment.as_str()), ("VK2YI-#", "FT8 -10dB"));
        assert_eq!(s.time, Utc.with_ymd_and_hms(2026, 11, 22, 23, 58, 0).unwrap());
        assert_eq!(parse_live("DX de W3LPL:  14025.0  NOTACALL  hi 1234Z", now), None);
        assert_eq!(parse_live("Hello VK2YI, this is WA9PIE-2", now), None);
    }

    #[test]
    fn show_dx() {
        let s = parse_show_dx("  14074.0  JA1ABC      23-Nov-2026 0123Z  FT8 -10dB                     <W3LPL>").unwrap();
        assert_eq!((s.call.as_str(), s.spotter.as_str(), s.comment.as_str()), ("JA1ABC", "W3LPL", "FT8 -10dB"));
        assert_eq!(s.time, Utc.with_ymd_and_hms(2026, 11, 23, 1, 23, 0).unwrap());
        assert_eq!(parse_show_dx(" 28074.0  VK9XX  23-Nov-2026 0200Z <K1ABC>").unwrap().comment, "");
        assert_eq!(parse_show_dx("WA9PIE-2 de VK2YI 23-Nov-2026 0123Z dxspider >"), None);
    }

    #[test]
    fn telnet_and_login() {
        assert_eq!(strip_telnet(b"\xFF\xFB\x01login: \xFF\xFF"), b"login: \xFF");
        assert_eq!(strip_telnet(b"a\xFF\xFA\x18\x01\xFF\xF0b"), b"ab");
        // A two-byte command (NOP, GA) takes nothing of what follows it with it.
        assert_eq!(strip_telnet(b"\xFF\xF1DX de K1ABC"), b"DX de K1ABC");
        assert_eq!(strip_telnet(b"x\xFF\xF9\xFF\xFD\x18y"), b"xy");
        // A lone IAC at the end is dropped, and nothing is read past it.
        assert_eq!(strip_telnet(b"ab\xFF"), b"ab");
        // Cut between reads: what's unfinished waits for the next, and none of it reaches the text.
        let mut t = Telnet::default();
        assert_eq!(t.strip(b"a\xFF"), b"a");
        assert_eq!(t.strip(b"\xFB\x01DX de K1ABC"), b"DX de K1ABC");
        let mut t = Telnet::default();
        assert_eq!(t.strip(b"a\xFF\xFD"), b"a");
        assert_eq!(t.strip(b"\x18b"), b"b");
        let mut t = Telnet::default();
        assert_eq!(t.strip(b"x\xFF\xFA\x18\x01ab"), b"x");
        assert_eq!(t.strip(b"cd\xFF\xF0y"), b"y");
        // A subnegotiation that never ends costs a little text, not everything after it.
        let mut t = Telnet::default();
        let mut long = b"\xFF\xFA".to_vec();
        long.extend(std::iter::repeat_n(b'z', TELNET_CARRY_MAX + 10));
        assert!(t.strip(&long).is_empty());
        assert_eq!(t.strip(b"DX de K1ABC"), b"DX de K1ABC");
        // A character cut in two between reads comes out whole.
        let mut t = Telnet::default();
        assert_eq!(t.text(b"a\xC3"), "a");
        assert_eq!(t.text(b"\x9Cb"), "\u{dc}b");
        assert_eq!(t.text("\u{442}".as_bytes()), "\u{442}");
        assert!(asks_for_login("=== \r\nlogin: "));
        assert!(asks_for_login("Please enter your call: "));
        assert!(!asks_for_login("Welcome to the cluster"));
        let busy = "login: Another session on 1.2.3.4 for VK2YI from 5.6.7.8 is already connected. Existing session preserved.";
        assert!(login_refused(busy, "VK2YI").unwrap().0.contains("VK2YI-1"));
        assert!(login_refused(busy, "VK2YI-1").unwrap().0.contains("VK2YI-1 is already"));
        assert_eq!(login_refused("Hello VK2YI-9, this is WA9PIE-2", "VK2YI-9"), None);
    }
}
