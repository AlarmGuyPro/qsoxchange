//! QSOXchange chat server: a few rooms where stations running QSOXchange talk.
//!
//! Clients connect to `/ws` over WebSocket and speak JSON. The first message
//! names the station (`{"type":"hello","call":"VK2YI"}`); after that they send
//! `{"type":"say","room":"dx","text":"…"}` and receive every room's messages
//! and who is online. Recent messages are kept in memory, so a station that
//! connects sees what was said before it arrived.
//!
//! Configuration, from the environment:
//! - `QSOX_CHAT_ADDR`: where to listen (default `0.0.0.0:8080`). Put it behind
//!   a TLS proxy (Caddy, nginx) so clients connect with `wss://`.
//! - `QSOX_CHAT_HISTORY`: messages kept per room (default 200).
//! - `QSOX_CHAT_MAX_CONNECTIONS`: stations connected at once (default 500).
//! - `QSOX_CHAT_MAX_PER_IP`: connections from one address at once (default 5).
//! - `QSOX_CHAT_CONNECTS_PER_MINUTE`: new connections from one address in a minute (default 10).
//! - `QSOX_CHAT_TRUST_PROXY`: take the station's address from the proxy's `X-Forwarded-For`
//!   (default on; turn off with `0` if the server is ever reached without the proxy, or the
//!   header could be forged to dodge the limits).
//! - `QSOX_CHAT_DATA`: the folder for the callsign registrations (default `./data`).
//! - `QSOX_CHAT_APPROVAL`: `manual` (default), new callsigns wait for the operator's
//!   approval; `auto`, they're in at once, still kept for the first station that claims them.
//!
//! Admin commands, the same program with arguments: `list`, `approve CALL`, `remove CALL`,
//! `block CALL` (in Docker: `docker exec qsoxchange-chat qsoxchange-chat list`, or `qsoxchat
//! list` with the `qsoxchat` script installed on the server).

mod notify;
mod rooms;
mod stations;

use notify::Notifier;
use stations::{Outcome, Registry};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

/// Private messages kept between two stations while the server runs (never written to disk).
const DM_KEEP: usize = 50;
/// What a station's status can be.
const STATUSES: &[&str] = &["online", "away", "busy"];
/// Longest message, in characters.
const MAX_TEXT: usize = 500;
/// How long a new connection has to say who it is.
const HELLO_WAIT: Duration = Duration::from_secs(10);
/// At most this many messages from one connection in `BURST_WINDOW`.
const BURST: usize = 5;
const BURST_WINDOW: Duration = Duration::from_secs(10);
/// At most this many requests (status, and making and changing rooms) from one connection in `REQUEST_WINDOW`:
/// each saves the rooms or tells every station, but setting up a room takes a few in a row.
const REQUEST_BURST: usize = 10;
const REQUEST_WINDOW: Duration = Duration::from_secs(30);
/// Largest frame accepted from a client.
const MAX_FRAME: usize = 4096;
/// Stations connected at once, unless `QSOX_CHAT_MAX_CONNECTIONS` says otherwise: past this,
/// new connections are refused, so a flood can't use up a small server.
const DEFAULT_MAX_CONNECTIONS: usize = 500;
/// Connections from one address at once, so one computer can't fill every place.
const DEFAULT_MAX_PER_IP: usize = 5;
/// New connections from one address in a minute: each is sent the history, so a loop of
/// reconnects would otherwise cost the server a lot of sending.
const DEFAULT_CONNECTS_PER_MINUTE: usize = 10;
/// Messages from one address, over all its connections, in `BURST_WINDOW`.
const IP_BURST: usize = 8;
/// A connection that hasn't been heard from in this long (it's pinged every 30 s, and
/// answers by itself while it's there) is gone, and its place is given back.
const SILENT_LIMIT: Duration = Duration::from_secs(75);

/// What one address is doing: its open connections, and its recent connects and messages.
#[derive(Default)]
struct IpUse {
    open: usize,
    connects: VecDeque<Instant>,
    said: VecDeque<Instant>,
}

/// Drop the times older than `window` from the front of `times`.
fn prune(times: &mut VecDeque<Instant>, now: Instant, window: Duration) {
    while times.front().is_some_and(|t| now.duration_since(*t) > window) {
        times.pop_front();
    }
}

/// Log a line (connections, refusals and limits; never what's said). Docker or systemd
/// adds the time.
macro_rules! log {
    ($($arg:tt)*) => { eprintln!($($arg)*) };
}

#[derive(Clone, Serialize, Deserialize)]
struct ChatMessage {
    id: u64,
    room: String,
    call: String,
    text: String,
    /// Unix time in milliseconds.
    time: u64,
    /// A private message's other station (`room` is then "@"): only the two of them hear it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<String>,
}

/// Something to send the stations: a message for everyone or for some (a locked room's members, the two in a
/// private message), or the news that the rooms have changed (each station is then sent the rooms it can see).
enum Event {
    Text { text: String, to: Option<std::collections::BTreeSet<String>> },
    RoomsChanged,
}

/// A connection, for who's online: its callsign, the status it's set, and whether its QSOXchange knows private
/// messages and stations' rooms (it says so in its hello).
struct Conn {
    call: String,
    status: String,
    v2: bool,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ToClient<'a> {
    Welcome {
        you: &'a str,
        rooms: Vec<rooms::RoomView>,
        history: Vec<ChatMessage>,
        online: Vec<String>,
        /// Each station online and its status (online, away, busy).
        presence: BTreeMap<String, String>,
        /// What this server can do: 2 has private messages, stations' rooms and statuses.
        version: u32,
        /// The station's key, when this sign-in registered its callsign: it keeps it and
        /// signs in with it from then on.
        #[serde(skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        /// This station is one of the chat's operators (QSOX_CHAT_ADMINS): it may manage callsigns.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        admin: bool,
    },
    /// For an operator: every registered callsign.
    Stations { stations: Vec<StationView> },
    /// For an operator: what an admin action did.
    AdminDone { text: String },
    /// For an operator: a new callsign is waiting for approval.
    AdminPending { call: String, from: String },
    /// Registered, but waiting for the operator's approval; the connection then closes.
    Pending {
        you: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    Message(ChatMessage),
    Online {
        calls: Vec<String>,
    },
    /// Who's online, and each one's status.
    Presence {
        calls: BTreeMap<String, String>,
    },
    /// The rooms this station can see, when they've changed.
    Rooms {
        rooms: Vec<rooms::RoomView>,
    },
    /// What's been said in a room that's just become visible (a locked room you were invited to).
    RoomHistory {
        room: String,
        history: Vec<ChatMessage>,
    },
    /// What a room request did, or why it couldn't.
    Notice {
        text: String,
    },
    Error {
        /// What went wrong, for the app to act on: `taken`, `blocked`, `full`,
        /// `unavailable`, `callsign` or `slow`.
        code: &'a str,
        text: &'a str,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum FromClient {
    Hello {
        call: String,
        /// The key this station was given when it registered its callsign.
        #[serde(default)]
        key: Option<String>,
        /// What the station's QSOXchange knows: 2 for private messages, stations' rooms and statuses.
        #[serde(default)]
        v: u32,
    },
    /// Something said in a room, or with `to`, privately to one station.
    Say {
        #[serde(default)]
        room: String,
        text: String,
        #[serde(default)]
        to: Option<String>,
    },
    /// The station's status: online, away or busy.
    Status { status: String },
    CreateRoom {
        name: String,
        #[serde(default)]
        locked: bool,
    },
    LockRoom { room: String, locked: bool },
    Invite { room: String, call: String },
    /// Take a member out of a room (the owner), or leave it (yourself).
    RemoveMember { room: String, call: String },
    DeleteRoom { room: String },
    /// An operator managing callsigns: `list`, or `approve`, `remove` or `block` with `call`.
    Admin {
        action: String,
        #[serde(default)]
        call: String,
    },
}

/// A registered callsign, as an operator sees it (never its key).
#[derive(Serialize)]
struct StationView {
    call: String,
    status: String,
    /// Unix seconds.
    first_seen: u64,
    last_seen: u64,
    registered_from: String,
    online: bool,
}

/// Longest key accepted from a station (they're 64 hex characters).
const MAX_KEY: usize = 128;

struct Hub {
    history: Mutex<HashMap<String, VecDeque<ChatMessage>>>,
    /// Private messages, by the two stations (in order).
    dms: Mutex<HashMap<(String, String), VecDeque<ChatMessage>>>,
    /// The rooms, and where stations' rooms are kept.
    rooms: Mutex<rooms::Rooms>,
    rooms_path: Option<PathBuf>,
    /// Connection id → who, for who's online.
    online: Mutex<BTreeMap<u64, Conn>>,
    next_id: AtomicU64,
    keep: usize,
    /// Connections allowed at once, and how many there are.
    max_connections: usize,
    active: AtomicUsize,
    /// Every message and presence change, to every connection (each passes on what's for it).
    events: broadcast::Sender<Arc<Event>>,
    /// Each address's use, for the limits per address.
    ips: Mutex<HashMap<IpAddr, IpUse>>,
    max_per_ip: usize,
    connects_per_minute: usize,
    /// Which station may use which callsign.
    registry: Arc<Registry>,
    /// Emails the operator about callsigns waiting for approval, when set up.
    notifier: Option<Arc<Notifier>>,
    /// Messages posted since the history was last saved.
    unsaved: AtomicBool,
    /// Callsigns that may manage the others from their QSOXchange (QSOX_CHAT_ADMINS).
    admins: std::collections::HashSet<String>,
    /// News for operators only (a callsign waiting), as JSON.
    admin_events: broadcast::Sender<Arc<String>>,
}

impl Hub {
    /// A hub for tests, whose registrations aren't used.
    #[cfg(test)]
    fn new(keep: usize, max_connections: usize, max_per_ip: usize, connects_per_minute: usize) -> Hub {
        Hub::with_registry(
            keep,
            max_connections,
            max_per_ip,
            connects_per_minute,
            Registry::new(std::env::temp_dir().join("qsox-chat-unused"), false),
        )
    }

    fn with_registry(
        keep: usize,
        max_connections: usize,
        max_per_ip: usize,
        connects_per_minute: usize,
        registry: Registry,
    ) -> Hub {
        Hub {
            registry: Arc::new(registry),
            notifier: None,
            unsaved: AtomicBool::new(false),
            admins: Default::default(),
            admin_events: broadcast::channel(64).0,
            history: Mutex::new(HashMap::new()),
            dms: Mutex::new(HashMap::new()),
            rooms: Mutex::new(rooms::Rooms::default()),
            rooms_path: None,
            online: Mutex::new(BTreeMap::new()),
            next_id: AtomicU64::new(1),
            keep,
            max_connections,
            active: AtomicUsize::new(0),
            events: broadcast::channel(256).0,
            ips: Mutex::new(HashMap::new()),
            max_per_ip,
            connects_per_minute,
        }
    }

    /// Let `ip` open a connection, if it's within its limits.
    fn admit(&self, ip: IpAddr) -> Result<(), &'static str> {
        let now = Instant::now();
        let mut ips = self.ips.lock().unwrap_or_else(|e| e.into_inner());
        // Forget addresses with nothing open and nothing recent, so the table can't grow without end.
        if ips.len() > 10_000 {
            ips.retain(|_, u| {
                prune(&mut u.connects, now, Duration::from_secs(60));
                prune(&mut u.said, now, BURST_WINDOW);
                u.open > 0 || !u.connects.is_empty() || !u.said.is_empty()
            });
        }
        let used = ips.entry(ip).or_default();
        prune(&mut used.connects, now, Duration::from_secs(60));
        if used.connects.len() >= self.connects_per_minute {
            return Err("Too many connections from your address: wait a minute and try again");
        }
        if used.open >= self.max_per_ip {
            return Err("Too many connections from your address at once");
        }
        used.connects.push_back(now);
        used.open += 1;
        Ok(())
    }

    /// A connection from `ip` has closed.
    fn release(&self, ip: IpAddr) {
        let mut ips = self.ips.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(used) = ips.get_mut(&ip) {
            used.open = used.open.saturating_sub(1);
            if used.open == 0 && used.connects.is_empty() && used.said.is_empty() {
                ips.remove(&ip);
            }
        }
    }

    /// Whether `ip` may send another message now, over all its connections.
    fn may_say(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut ips = self.ips.lock().unwrap_or_else(|e| e.into_inner());
        let used = ips.entry(ip).or_default();
        prune(&mut used.said, now, BURST_WINDOW);
        if used.said.len() >= IP_BURST {
            return false;
        }
        used.said.push_back(now);
        true
    }
    fn online_calls(&self) -> Vec<String> {
        let mut calls: Vec<String> = self.online.lock().unwrap_or_else(|e| e.into_inner()).values().map(|c| c.call.clone()).collect();
        calls.sort();
        calls.dedup();
        calls
    }

    /// Each station online and its status: with several connections, the most available one.
    fn presence(&self) -> BTreeMap<String, String> {
        let rank = |s: &str| STATUSES.iter().position(|x| *x == s).unwrap_or(0);
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        for c in self.online.lock().unwrap_or_else(|e| e.into_inner()).values() {
            let better = out.get(&c.call).is_none_or(|s| rank(&c.status) < rank(s));
            if better {
                out.insert(c.call.clone(), c.status.clone());
            }
        }
        out
    }

    /// Whether `call` has a connection whose QSOXchange knows private messages.
    fn reachable(&self, call: &str) -> bool {
        self.online.lock().unwrap_or_else(|e| e.into_inner()).values().any(|c| c.call == call && c.v2)
    }

    fn send_all(&self, msg: &ToClient) {
        let _ = self.events.send(Arc::new(Event::Text { text: json(msg), to: None }));
    }

    fn announce_online(&self) {
        self.send_all(&ToClient::Online { calls: self.online_calls() });
        self.send_all(&ToClient::Presence { calls: self.presence() });
    }

    /// Every room's kept messages, oldest first: what's saved.
    fn history(&self) -> Vec<ChatMessage> {
        let mut all: Vec<ChatMessage> = self.history.lock().unwrap_or_else(|e| e.into_inner()).values().flatten().cloned().collect();
        all.sort_by_key(|m| m.id);
        all
    }

    /// What `call` may see: the rooms it can see, and its own private messages.
    fn history_for(&self, call: &str) -> Vec<ChatMessage> {
        let rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut all: Vec<ChatMessage> = self.history().into_iter().filter(|m| rooms.can_see(&m.room, call)).collect();
        for ((a, b), kept) in self.dms.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            if a == call || b == call {
                all.extend(kept.iter().cloned());
            }
        }
        all.sort_by_key(|m| m.id);
        all
    }

    fn message(&self, room: &str, call: &str, text: String, to: Option<String>) -> ChatMessage {
        ChatMessage {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            room: room.to_string(),
            call: call.to_string(),
            text,
            time: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
            to,
        }
    }

    /// Something said in a room: to everyone, or a locked room's members. False if `call` can't say it there.
    fn post(&self, room: &str, call: &str, text: String) -> bool {
        let audience = {
            let rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
            if !rooms.can_see(room, call) {
                return false;
            }
            rooms.audience(room)
        };
        let msg = self.message(room, call, text, None);
        {
            let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
            let kept = history.entry(room.to_string()).or_default();
            kept.push_back(msg.clone());
            while kept.len() > self.keep {
                kept.pop_front();
            }
        }
        self.unsaved.store(true, Ordering::Release);
        let _ = self.events.send(Arc::new(Event::Text { text: json(&ToClient::Message(msg)), to: audience }));
        true
    }

    /// A private message from `from` to `to`: only the two of them hear it, and it isn't saved.
    fn dm(&self, from: &str, to: &str, text: String) -> Result<(), String> {
        if from == to {
            return Err("That's you".into());
        }
        if !self.reachable(to) {
            return Err(if self.online_calls().iter().any(|c| c == to) {
                format!("{to}'s QSOXchange can't take private messages yet: it needs updating")
            } else {
                format!("{to} isn't online")
            });
        }
        let msg = self.message("@", from, text, Some(to.to_string()));
        let pair = if from < to { (from.to_string(), to.to_string()) } else { (to.to_string(), from.to_string()) };
        {
            let mut dms = self.dms.lock().unwrap_or_else(|e| e.into_inner());
            let kept = dms.entry(pair).or_default();
            kept.push_back(msg.clone());
            while kept.len() > DM_KEEP {
                kept.pop_front();
            }
        }
        let _ = self
            .events
            .send(Arc::new(Event::Text { text: json(&ToClient::Message(msg)), to: Some([from.to_string(), to.to_string()].into()) }));
        Ok(())
    }

    /// Change the rooms as `f` says, keep them, and tell the stations. What to tell the one who asked.
    fn change_rooms(&self, f: impl FnOnce(&mut rooms::Rooms) -> Result<String, String>) -> String {
        let mut rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let said = match f(&mut rooms) {
            Ok(said) => said,
            Err(why) => return why,
        };
        // A deleted room's messages go with it.
        self.history.lock().unwrap_or_else(|e| e.into_inner()).retain(|id, _| rooms.get(id).is_some());
        self.unsaved.store(true, Ordering::Release);
        if let Some(path) = &self.rooms_path
            && let Err(e) = rooms.save(path)
        {
            log!("can't save the rooms to {}: {e}", path.display());
        }
        drop(rooms);
        let _ = self.events.send(Arc::new(Event::RoomsChanged));
        said
    }
}

impl Hub {
    /// Take up the history saved in `path` by an earlier run, the last `keep` messages of
    /// each room. Returns how many. A missing file is no history; a damaged one is an error.
    fn load_history(&self, path: &Path) -> std::io::Result<usize> {
        let saved: Vec<ChatMessage> = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let rooms = self.rooms.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = 1;
        for msg in saved {
            // Rooms that no longer exist are let go.
            if rooms.get(&msg.room).is_none() || msg.to.is_some() {
                continue;
            }
            next = next.max(msg.id + 1);
            let kept = history.entry(msg.room.clone()).or_default();
            kept.push_back(msg);
            while kept.len() > self.keep {
                kept.pop_front();
            }
        }
        self.next_id.fetch_max(next, Ordering::Relaxed);
        Ok(history.values().map(VecDeque::len).sum())
    }

    /// Save the history to `path`, if anything's been said since it was last saved.
    fn save_history(&self, path: &Path) {
        if !self.unsaved.swap(false, Ordering::AcqRel) {
            return;
        }
        let saved = serde_json::to_vec(&self.history()).map_err(std::io::Error::other).and_then(|bytes| {
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, path)
        });
        if let Err(e) = saved {
            self.unsaved.store(true, Ordering::Release);
            log!("can't save the chat history to {}: {e}", path.display());
        }
    }
}

/// How often the history is saved while messages come in: what a crash could lose.
const SAVE_EVERY: Duration = Duration::from_secs(5);

/// The folder the server keeps its files in (QSOX_CHAT_DATA).
fn data_dir() -> PathBuf {
    std::env::var("QSOX_CHAT_DATA").unwrap_or_else(|_| "data".into()).into()
}

/// Until the server is told to stop: Ctrl+C, or SIGTERM from `docker stop` or systemd.
async fn stop_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

impl Hub {
    fn is_admin(&self, call: &str) -> bool {
        self.admins.contains(call)
    }

    /// Every registered callsign, waiting ones first, for an operator.
    fn stations(&self) -> std::io::Result<Vec<StationView>> {
        let online = self.online_calls();
        let mut all: Vec<StationView> = self
            .registry
            .list()?
            .into_iter()
            .map(|(call, s)| StationView {
                online: online.contains(&call),
                status: format!("{:?}", s.status).to_lowercase(),
                call,
                first_seen: s.first_seen,
                last_seen: s.last_seen,
                registered_from: s.registered_from,
            })
            .collect();
        let rank = |s: &str| match s {
            "pending" => 0,
            "approved" => 1,
            _ => 2,
        };
        all.sort_by(|a, b| rank(&a.status).cmp(&rank(&b.status)).then(a.call.cmp(&b.call)));
        Ok(all)
    }

    /// Do what operator `by` asked: `list`, or `approve`, `remove` or `block` a callsign.
    /// What to tell them, and the list as it now is.
    fn admin(&self, by: &str, action: &str, call: &str) -> (Option<String>, Vec<StationView>) {
        let target = callsign(call);
        let done = match (action, &target) {
            ("list", _) => None,
            ("approve" | "remove" | "block", None) => Some(format!("{call} isn't a callsign")),
            (_, Some(c)) if action == "block" && c == by => Some("You can't block yourself".to_string()),
            (_, Some(c)) => {
                let r = match action {
                    "approve" => self.registry.approve(c),
                    "remove" => self.registry.remove(c),
                    "block" => self.registry.block(c),
                    _ => return (Some(format!("Unknown action {action}")), self.stations().unwrap_or_default()),
                };
                log!("admin {by}: {action} {c}");
                Some(match r {
                    Ok(true) => format!(
                        "{c} {}",
                        match action {
                            "approve" => "approved: it can chat now",
                            "remove" => "removed: the next station to sign in with it registers it",
                            _ => "blocked",
                        }
                    ),
                    Ok(false) => format!("{c} isn't registered"),
                    Err(e) => format!("Couldn't change {c}: {e}"),
                })
            }
            _ => Some(format!("Unknown action {action}")),
        };
        (done, self.stations().unwrap_or_default())
    }
}

/// Callsigns from QSOX_CHAT_ADMINS (separated by commas or spaces).
fn admins_from_env() -> std::collections::HashSet<String> {
    std::env::var("QSOX_CHAT_ADMINS")
        .unwrap_or_default()
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(callsign)
        .collect()
}

fn json(msg: &ToClient) -> String {
    serde_json::to_string(msg).unwrap_or_default()
}

/// A callsign as the station gave it, if it looks like one: 3–12 letters,
/// digits and slashes, with at least one of each of a letter and a digit.
fn callsign(raw: &str) -> Option<String> {
    let call = raw.trim().to_ascii_uppercase();
    let ok = (3..=12).contains(&call.len())
        && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/')
        && call.chars().any(|c| c.is_ascii_digit())
        && call.chars().any(|c| c.is_ascii_alphabetic())
        && !call.starts_with('/')
        && !call.ends_with('/');
    ok.then_some(call)
}

/// Unicode's invisible formatting characters (category Cf): direction overrides that make
/// text show differently from what it says, zero-width spaces and joiners, and tags.
pub(crate) fn is_format(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Message text with control and invisible formatting characters removed, or None if
/// nothing's left.
fn clean(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control() && !is_format(*c)).take(MAX_TEXT).collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The station's address: the one the proxy (Caddy) puts last in `X-Forwarded-For` when
/// it's trusted, else the connection's own.
fn client_ip(headers: &HeaderMap, peer: SocketAddr, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok())
    {
        return ip;
    }
    peer.ip()
}

/// One of the connections the server allows, from one address: given back when it's dropped.
struct Slot(Arc<Hub>, IpAddr);

impl Slot {
    fn take(hub: &Arc<Hub>, ip: IpAddr) -> Result<Slot, (StatusCode, &'static str)> {
        if hub.active.fetch_add(1, Ordering::AcqRel) >= hub.max_connections {
            hub.active.fetch_sub(1, Ordering::AcqRel);
            return Err((StatusCode::SERVICE_UNAVAILABLE, "The chat is full: try again later"));
        }
        if let Err(why) = hub.admit(ip) {
            hub.active.fetch_sub(1, Ordering::AcqRel);
            return Err((StatusCode::TOO_MANY_REQUESTS, why));
        }
        Ok(Slot(Arc::clone(hub), ip))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.release(self.1);
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether to believe the proxy's `X-Forwarded-For` (QSOX_CHAT_TRUST_PROXY, default on).
static TRUST_PROXY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

async fn ws(
    upgrade: WebSocketUpgrade,
    State(hub): State<Arc<Hub>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> axum::response::Response {
    let ip = client_ip(&headers, peer, *TRUST_PROXY.get().unwrap_or(&true));
    let slot = match Slot::take(&hub, ip) {
        Ok(slot) => slot,
        Err((status, why)) => {
            log!("refused {ip}: {why}");
            return (status, why).into_response();
        }
    };
    upgrade
        .max_message_size(MAX_FRAME)
        .max_frame_size(MAX_FRAME)
        .on_upgrade(move |socket| async move {
            let _slot = slot;
            session(socket, hub, ip).await
        })
}

static CONNECTIONS: AtomicU64 = AtomicU64::new(1);

async fn session(socket: WebSocket, hub: Arc<Hub>, ip: IpAddr) {
    let (mut tx, mut rx) = socket.split();
    let error = |code: &str, text: &str| Message::Text(json(&ToClient::Error { code, text }).into());

    // The station says who it is first, with its key once it has one.
    let (call, key, v2) = match tokio::time::timeout(HELLO_WAIT, rx.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => match serde_json::from_str::<FromClient>(&t) {
            Ok(FromClient::Hello { call, key, v }) => match callsign(&call) {
                Some(c) => (c, key.filter(|k| !k.is_empty() && k.len() <= MAX_KEY), v >= 2),
                None => {
                    log!("refused {ip}: not a callsign");
                    let _ = tx.send(error("callsign", "That doesn't look like a callsign")).await;
                    return;
                }
            },
            _ => return,
        },
        _ => return,
    };

    // Is this station the one the callsign belongs to?
    let registry = Arc::clone(&hub.registry);
    let (c, k, from) = (call.clone(), key.clone(), ip.to_string());
    let outcome = tokio::task::spawn_blocking(move || registry.sign_in(&c, k.as_deref(), &from))
        .await
        .unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())));
    let new_key = match outcome {
        Ok(Outcome::Welcome(new_key)) => new_key,
        Ok(Outcome::Resent { key, approved: true }) => {
            log!("resent {ip} {call}: a new key, the first never used");
            Some(key)
        }
        Ok(outcome @ (Outcome::Pending(_) | Outcome::Resent { approved: false, .. })) => {
            let new_key = match outcome {
                Outcome::Pending(Some(key)) => {
                    // Logged and emailed once, when the callsign is first registered, not each
                    // time the station asks again.
                    log!("pending {ip} {call}: approve with: qsoxchat approve {call}");
                    if let Some(n) = hub.notifier.clone() {
                        let (c, from) = (call.clone(), ip.to_string());
                        tokio::spawn(async move { n.pending(&c, &from).await });
                    }
                    let _ = hub
                        .admin_events
                        .send(Arc::new(json(&ToClient::AdminPending { call: call.clone(), from: ip.to_string() })));
                    Some(key)
                }
                Outcome::Resent { key, .. } => {
                    log!("resent {ip} {call}: a new key, the first never used; still waiting for approval");
                    Some(key)
                }
                _ => None,
            };
            let _ = tx.send(Message::Text(json(&ToClient::Pending { you: &call, key: new_key }).into())).await;
            return;
        }
        Ok(Outcome::Taken) => {
            log!("refused {ip} {call}: registered to another station");
            let text = format!(
                "{call} is registered to another computer. If it's yours, ask the chat's operator to remove it."
            );
            let _ = tx.send(error("taken", &text)).await;
            return;
        }
        Ok(Outcome::Blocked) => {
            log!("refused {ip} {call}: blocked");
            let _ = tx.send(error("blocked", "This callsign can't use the chat")).await;
            return;
        }
        Ok(Outcome::Full) => {
            log!("refused {ip} {call}: too many callsigns waiting for approval");
            let _ = tx.send(error("full", "Too many stations are waiting to join: try again later")).await;
            return;
        }
        Err(e) => {
            log!("refused {ip} {call}: can't read the registrations: {e}");
            let _ = tx.send(error("unavailable", "The chat can't check callsigns just now: try again later")).await;
            return;
        }
    };

    let conn = CONNECTIONS.fetch_add(1, Ordering::Relaxed);
    let started = Instant::now();
    log!("connect {ip} {call}{}", if new_key.is_some() { " (registered)" } else { "" });
    let mut events = hub.events.subscribe();
    hub.online.lock().unwrap_or_else(|e| e.into_inner()).insert(conn, Conn { call: call.clone(), status: "online".into(), v2 });
    let visible = || hub.rooms.lock().unwrap_or_else(|e| e.into_inner()).visible_to(&call);
    // The rooms this station could see when it last heard: a room newly visible is sent its history.
    let mut seen: std::collections::HashSet<String> = visible().into_iter().map(|r| r.id).collect();
    let welcome = ToClient::Welcome {
        you: &call,
        rooms: visible(),
        history: hub.history_for(&call),
        online: hub.online_calls(),
        presence: hub.presence(),
        version: 2,
        key: new_key,
        admin: hub.is_admin(&call),
    };
    if tx.send(Message::Text(json(&welcome).into())).await.is_err() {
        hub.online.lock().unwrap_or_else(|e| e.into_inner()).remove(&conn);
        return;
    }
    hub.announce_online();

    // An operator also hears about callsigns waiting for approval.
    let admin = hub.is_admin(&call);
    let mut admin_events = admin.then(|| hub.admin_events.subscribe());
    let mut recent: VecDeque<Instant> = VecDeque::new();
    let mut asked: VecDeque<Instant> = VecDeque::new();
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    // Anything from the station (its answer to a ping included) shows it's still there.
    let mut heard = Instant::now();
    let mut slowed = false;
    loop {
        tokio::select! {
            event = events.recv() => match event {
                // For everyone, or for this station among some.
                Ok(e) => match &*e {
                    Event::Text { text, to } => {
                        if to.as_ref().is_none_or(|to| to.contains(&call)) && tx.send(Message::Text(text.as_str().into())).await.is_err() {
                            break;
                        }
                    }
                    // The rooms changed: the ones this station can see now, and what's been said in any new to it.
                    Event::RoomsChanged if v2 => {
                        let now = visible();
                        let mut out = vec![json(&ToClient::Rooms { rooms: now.clone() })];
                        for r in now.iter().filter(|r| !seen.contains(&r.id)) {
                            let history = hub.history_for(&call).into_iter().filter(|m| m.room == r.id).collect();
                            out.push(json(&ToClient::RoomHistory { room: r.id.clone(), history }));
                        }
                        seen = now.into_iter().map(|r| r.id).collect();
                        let mut failed = false;
                        for text in out {
                            if tx.send(Message::Text(text.into())).await.is_err() {
                                failed = true;
                                break;
                            }
                        }
                        if failed {
                            break;
                        }
                    }
                    Event::RoomsChanged => {}
                },
                // Too slow to keep up: drop the oldest and carry on.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
            news = async {
                match admin_events.as_mut() {
                    Some(r) => r.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                if let Ok(text) = news
                    && tx.send(Message::Text(text.as_str().into())).await.is_err()
                {
                    break;
                }
            },
            incoming = rx.next() => match incoming {
                Some(Ok(Message::Text(t))) => {
                    heard = Instant::now();
                    let msg = serde_json::from_str::<FromClient>(&t);
                    if let Ok(FromClient::Admin { action, call: target }) = msg {
                        if !admin {
                            log!("refused admin {ip} {call}: not an operator");
                            let _ = tx.send(error("forbidden", "Only the chat's operator can do that")).await;
                            continue;
                        }
                        let (h, by) = (Arc::clone(&hub), call.clone());
                        let answer = tokio::task::spawn_blocking(move || h.admin(&by, &action, &target)).await;
                        let Ok((done, stations)) = answer else { continue };
                        if let Some(text) = done
                            && tx.send(Message::Text(json(&ToClient::AdminDone { text }).into())).await.is_err()
                        {
                            break;
                        }
                        if tx.send(Message::Text(json(&ToClient::Stations { stations }).into())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    // Requests (status, and rooms) within their own limit: each saves the rooms or tells every
                    // station, so a flood of them is slowed.
                    if matches!(
                        msg,
                        Ok(FromClient::Status { .. }
                            | FromClient::CreateRoom { .. }
                            | FromClient::LockRoom { .. }
                            | FromClient::Invite { .. }
                            | FromClient::RemoveMember { .. }
                            | FromClient::DeleteRoom { .. })
                    ) {
                        let now = Instant::now();
                        prune(&mut asked, now, REQUEST_WINDOW);
                        if asked.len() >= REQUEST_BURST {
                            let _ = tx.send(error("slow", "Slow down: too many changes at once")).await;
                            continue;
                        }
                        asked.push_back(now);
                    }
                    // Requests about rooms and status: answered with a notice.
                    let request = match &msg {
                        Ok(FromClient::Status { status }) => {
                            let status = status.trim().to_ascii_lowercase();
                            if STATUSES.contains(&status.as_str()) {
                                // Only a change is told to everyone.
                                let changed = match hub.online.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&conn) {
                                    Some(c) if c.status != status => {
                                        c.status = status;
                                        true
                                    }
                                    _ => false,
                                };
                                if changed {
                                    hub.send_all(&ToClient::Presence { calls: hub.presence() });
                                }
                            }
                            continue;
                        }
                        Ok(FromClient::CreateRoom { name, locked }) => Some(hub.change_rooms(|r| {
                            r.create(&call, name, *locked).map(|id| format!("Made {} ({})", r.get(&id).map(|x| x.name.clone()).unwrap_or_default(), if *locked { "locked" } else { "open" }))
                        })),
                        Ok(FromClient::LockRoom { room, locked }) => Some(hub.change_rooms(|r| {
                            r.set_locked(&call, room, *locked, admin).map(|()| if *locked { "Locked: only its members see it".into() } else { "Unlocked: everyone sees it".into() })
                        })),
                        Ok(FromClient::Invite { room, call: who }) => Some(match callsign(who) {
                            Some(who) => hub.change_rooms(|r| r.invite(&call, room, &who, admin).map(|()| format!("{who} can see the room now"))),
                            None => format!("{who} isn't a callsign"),
                        }),
                        Ok(FromClient::RemoveMember { room, call: who }) => Some(match callsign(who) {
                            Some(who) => hub.change_rooms(|r| {
                                r.remove_member(&call, room, &who, admin).map(|()| if who == call { "You've left the room".into() } else { format!("{who} is out of the room") })
                            }),
                            None => format!("{who} isn't a callsign"),
                        }),
                        Ok(FromClient::DeleteRoom { room }) => Some(hub.change_rooms(|r| r.delete(&call, room, admin).map(|name| format!("Deleted {name}")))),
                        _ => None,
                    };
                    if let Some(text) = request {
                        if tx.send(Message::Text(json(&ToClient::Notice { text }).into())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    let Ok(FromClient::Say { room: r, text, to }) = msg else { continue };
                    let Some(text) = clean(&text) else { continue };
                    let now = Instant::now();
                    prune(&mut recent, now, BURST_WINDOW);
                    // Both this connection's limit and its address's, over all its connections.
                    if recent.len() >= BURST || !hub.may_say(ip) {
                        if !slowed {
                            log!("rate-limited {ip} {call}");
                            slowed = true;
                        }
                        let _ = tx.send(error("slow", "Slow down: too many messages")).await;
                        continue;
                    }
                    slowed = false;
                    recent.push_back(now);
                    // Privately to one station, or in a room this station can see.
                    let refused = match to.as_deref().map(callsign) {
                        Some(Some(to)) => hub.dm(&call, &to, text).err(),
                        Some(None) => Some("That isn't a callsign".to_string()),
                        None => (!hub.post(&r, &call, text)).then(|| "There's no such room, or you can't see it".to_string()),
                    };
                    if let Some(why) = refused
                        && tx.send(error("refused", &why)).await.is_err()
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => heard = Instant::now(),
            },
            _ = ping.tick() => {
                if heard.elapsed() > SILENT_LIMIT {
                    log!("dropped {ip} {call}: not heard from in {} s", heard.elapsed().as_secs());
                    break;
                }
                if tx.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    hub.online.lock().unwrap_or_else(|e| e.into_inner()).remove(&conn);
    hub.announce_online();
    log!("disconnect {ip} {call} after {} s", started.elapsed().as_secs());
}

fn env_number(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn registry() -> Registry {
    let dir = data_dir();
    let approval = !std::env::var("QSOX_CHAT_APPROVAL").is_ok_and(|v| v.trim().eq_ignore_ascii_case("auto"));
    Registry::new(dir, approval)
}

/// What the admin commands are, for `help` and anything it doesn't know.
const USAGE: &str = "Usage: qsoxchange-chat COMMAND
  list           every callsign, its status, when, and from where
  approve CALL   let a waiting callsign chat
  remove CALL    remove a callsign: the next station to sign in with it registers it
  block CALL     keep a callsign out
With no command, it runs the chat server (as the container already does).";

/// Stop with `message` and no backtrace: for a server that can't start.
fn fail(message: String) -> ! {
    eprintln!("{message}");
    std::process::exit(1)
}

/// The admin commands: `list`, `approve CALL`, `remove CALL` (or `reset`), `block CALL`.
fn admin(args: &[String]) -> i32 {
    let reg = registry();
    let call = args.get(1).and_then(|c| callsign(c));
    let done = |r: std::io::Result<bool>, what: &str, call: &str| match r {
        Ok(true) => {
            println!("{call} {what}");
            0
        }
        Ok(false) => {
            eprintln!("{call} isn't registered: `list` shows the callsigns that are");
            1
        }
        Err(e) => {
            eprintln!("{e}");
            2
        }
    };
    match (args[0].as_str(), call) {
        ("list", _) => match reg.list() {
            Ok(all) if all.is_empty() => {
                println!("No callsigns registered yet.");
                0
            }
            Ok(all) => {
                let when = |s: u64| {
                    let days = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).saturating_sub(s) / 86_400;
                    if days == 0 { "today".to_string() } else { format!("{days} d ago") }
                };
                println!("{:<12} {:<9} {:<12} {:<12} registered from", "CALLSIGN", "STATUS", "REGISTERED", "LAST SEEN");
                for (call, s) in all {
                    let status = format!("{:?}", s.status).to_lowercase();
                    println!("{call:<12} {status:<9} {:<12} {:<12} {}", when(s.first_seen), when(s.last_seen), s.registered_from);
                }
                0
            }
            Err(e) => {
                eprintln!("{e}");
                2
            }
        },
        ("approve", Some(c)) => done(reg.approve(&c), "approved: it can chat now", &c),
        ("remove" | "reset", Some(c)) => done(reg.remove(&c), "removed: the next station to sign in with it registers it", &c),
        ("block", Some(c)) => done(reg.block(&c), "blocked", &c),
        ("help" | "-h" | "--help", _) => {
            println!("{USAGE}");
            0
        }
        ("approve" | "remove" | "reset" | "block", None) => {
            eprintln!("{} needs a callsign, e.g. qsoxchange-chat {} VK2ABC

{USAGE}", args[0], args[0]);
            2
        }
        _ => {
            eprintln!("Unknown command: {}

{USAGE}", args.join(" "));
            2
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(admin(&args));
    }
    tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio").block_on(serve());
}

async fn serve() {
    let addr = std::env::var("QSOX_CHAT_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let trust = std::env::var("QSOX_CHAT_TRUST_PROXY").map_or(true, |v| !matches!(v.trim(), "0" | "false" | "no"));
    let _ = TRUST_PROXY.set(trust);
    let registry = registry();
    let approval = registry.approval;
    // Fail now, not at the first sign-in, if the registrations can't be read or written.
    if let Err(e) = registry.list() {
        fail(format!("Can't use the registrations (QSOX_CHAT_DATA): {e}"));
    }
    // Listen first, so a second copy started by mistake (`docker exec` without a command)
    // stops here, saying what to type instead, before it says anything else.
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => fail(format!(
            "The chat server is already running on {addr}, so this one isn't started.

{USAGE}"
        )),
        Err(e) => fail(format!("Can't listen on {addr}: {e}")),
    };
    let mut hub = Hub::with_registry(
        env_number("QSOX_CHAT_HISTORY", 200),
        env_number("QSOX_CHAT_MAX_CONNECTIONS", DEFAULT_MAX_CONNECTIONS),
        env_number("QSOX_CHAT_MAX_PER_IP", DEFAULT_MAX_PER_IP).max(1),
        env_number("QSOX_CHAT_CONNECTS_PER_MINUTE", DEFAULT_CONNECTS_PER_MINUTE).max(1),
        registry,
    );
    hub.notifier = Notifier::from_env().map(Arc::new);
    hub.admins = admins_from_env();
    if !hub.admins.is_empty() {
        let mut names: Vec<&String> = hub.admins.iter().collect();
        names.sort();
        log!("operators, who can manage callsigns from QSOXchange: {}", names.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
    // Stations' rooms, before the history, so what was said in them is kept too.
    let rooms_path = data_dir().join("rooms.json");
    match rooms::Rooms::load(&rooms_path) {
        Ok(r) => {
            let n = r.visible_to("").len();
            hub.rooms = Mutex::new(r);
            if n > rooms::BUILT_IN.len() {
                log!("{} stations' open room(s), and any locked ones, from {}", n - rooms::BUILT_IN.len(), rooms_path.display());
            }
        }
        Err(e) => {
            let aside = rooms_path.with_extension("json.damaged");
            let _ = std::fs::rename(&rooms_path, &aside);
            log!("can't read the rooms ({e}): starting with the chat's own; the file is now {}", aside.display());
        }
    }
    hub.rooms_path = Some(rooms_path);
    // The history, kept through restarts unless QSOX_CHAT_SAVE_HISTORY is 0.
    let save = std::env::var("QSOX_CHAT_SAVE_HISTORY").map_or(true, |v| !matches!(v.trim(), "0" | "false" | "no"));
    let history_path = save.then(|| data_dir().join("history.json"));
    if let Some(path) = &history_path {
        match hub.load_history(path) {
            Ok(0) => {}
            Ok(n) => log!("{n} message{} of history from {}", if n == 1 { "" } else { "s" }, path.display()),
            // Not fatal: the chat goes on, and the damaged file is kept to look at.
            Err(e) => {
                let aside = path.with_extension("json.damaged");
                let _ = std::fs::rename(path, &aside);
                log!("can't read the chat history ({e}): starting without it; the file is now {}", aside.display());
            }
        }
    }
    match &hub.notifier {
        Some(n) if approval => log!("emails about callsigns waiting for approval go to {}", n.to()),
        Some(_) => log!("email is set up, but new callsigns don't wait for approval, so none is sent"),
        None => {}
    }
    let hub = Arc::new(hub);
    // Saves the history; the router has the hub itself.
    let saver = Arc::clone(&hub);
    let app = Router::new()
        .route("/ws", get(ws))
        .route("/health", get(|| async { "ok" }))
        .with_state(hub);
    log!(
        "QSOXchange chat listening on {addr} (addresses from the proxy: {}; new callsigns: {})",
        if trust { "yes" } else { "no" },
        if approval { "wait for approval" } else { "in at once" }
    );
    if let Some(path) = history_path.clone() {
        let hub = Arc::clone(&saver);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(SAVE_EVERY);
            loop {
                every.tick().await;
                let (hub, path) = (Arc::clone(&hub), path.clone());
                let _ = tokio::task::spawn_blocking(move || hub.save_history(&path)).await;
            }
        });
    }
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(stop_signal())
        .await
        .unwrap_or_else(|e| fail(format!("The chat server stopped: {e}")));
    // Whatever was said since the last save.
    if let Some(path) = &history_path {
        saver.save_history(path);
    }
    log!("QSOXchange chat stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_manage_callsigns() {
        let dir = std::env::temp_dir().join(format!("qsox-chat-admin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut hub = Hub::with_registry(10, 10, 5, 10, Registry::new(&dir, true));
        hub.admins = ["VK2YI".to_string()].into();
        assert!(hub.is_admin("VK2YI") && !hub.is_admin("VK2TST"));
        hub.registry.sign_in("VK2TST", None, "203.0.113.9").unwrap();

        // The list: waiting callsigns, with where they came from, and never a key.
        let (said, list) = hub.admin("VK2YI", "list", "");
        assert!(said.is_none());
        assert_eq!((list[0].call.as_str(), list[0].status.as_str(), list[0].registered_from.as_str()), ("VK2TST", "pending", "203.0.113.9"));
        let text = serde_json::to_string(&ToClient::Stations { stations: list }).unwrap();
        assert!(!text.contains("\"key\""));

        let (said, list) = hub.admin("VK2YI", "approve", "vk2tst");
        assert_eq!(said.as_deref(), Some("VK2TST approved: it can chat now"));
        assert_eq!(list[0].status, "approved");
        assert_eq!(hub.admin("VK2YI", "block", "VK2YI").0.as_deref(), Some("You can't block yourself"));
        assert_eq!(hub.admin("VK2YI", "approve", "!!").0.as_deref(), Some("!! isn't a callsign"));
        let (said, list) = hub.admin("VK2YI", "remove", "VK2TST");
        assert!(said.unwrap().starts_with("VK2TST removed"));
        assert!(list.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn history_is_kept_through_a_restart() {
        let dir = std::env::temp_dir().join(format!("qsox-chat-history-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let _ = std::fs::remove_file(&path);
        let before = Hub::new(2, 10, 5, 10);
        before.save_history(&path);
        assert!(!path.exists(), "nothing said, nothing saved");
        for text in ["one", "two", "three"] {
            before.post("dx", "VK2YI", text.into());
        }
        before.post("general", "VK2TST", "hello".into());
        before.save_history(&path);

        // A new run: the last 2 of each room, and new messages numbered after them.
        let after = Hub::new(2, 10, 5, 10);
        assert_eq!(after.load_history(&path).unwrap(), 3);
        let texts: Vec<String> = after.history().into_iter().map(|m| m.text).collect();
        assert_eq!(texts, ["two", "three", "hello"]);
        after.post("dx", "VK2YI", "four".into());
        let last = after.history().into_iter().last().unwrap();
        assert_eq!((last.id, last.text.as_str()), (5, "four"));

        // No file: no history. A damaged one: an error.
        assert_eq!(Hub::new(2, 10, 5, 10).load_history(&dir.join("none.json")).unwrap(), 0);
        std::fs::write(&path, "[{ half").unwrap();
        assert!(Hub::new(2, 10, 5, 10).load_history(&path).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn checks_callsigns() {
        assert_eq!(callsign(" vk2yi "), Some("VK2YI".into()));
        assert_eq!(callsign("3B9/M0CFW"), Some("3B9/M0CFW".into()));
        assert_eq!(callsign("hello"), None);
        assert_eq!(callsign("12345"), None);
        assert_eq!(callsign("/VK2YI"), None);
        assert_eq!(callsign("VK2YI<script>"), None);
    }

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([203, 0, 113, last])
    }

    #[test]
    fn refuses_connections_past_the_limit_and_frees_them_again() {
        let hub = Arc::new(Hub::new(10, 2, 5, 10));
        let a = Slot::take(&hub, ip(1)).unwrap();
        let _b = Slot::take(&hub, ip(2)).unwrap();
        assert!(Slot::take(&hub, ip(3)).is_err());
        // A refused connection doesn't use up a place.
        assert_eq!(hub.active.load(Ordering::Acquire), 2);
        drop(a);
        assert!(Slot::take(&hub, ip(3)).is_ok());
    }

    #[test]
    fn one_address_cant_fill_the_server() {
        let hub = Arc::new(Hub::new(10, 100, 2, 10));
        let a = Slot::take(&hub, ip(1)).unwrap();
        let _b = Slot::take(&hub, ip(1)).unwrap();
        let (status, _) = Slot::take(&hub, ip(1)).err().unwrap();
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        // Others still get in (that one closes again at once), and the refused one used up nothing.
        assert!(Slot::take(&hub, ip(2)).is_ok());
        assert_eq!(hub.active.load(Ordering::Acquire), 2);
        drop(a);
        assert!(Slot::take(&hub, ip(1)).is_ok());
    }

    #[test]
    fn reconnecting_over_and_over_is_slowed() {
        let hub = Arc::new(Hub::new(10, 100, 5, 3));
        for _ in 0..3 {
            drop(Slot::take(&hub, ip(1)).unwrap());
        }
        // Nothing open, but three connects in the last minute.
        assert!(Slot::take(&hub, ip(1)).is_err());
        assert!(Slot::take(&hub, ip(2)).is_ok());
    }

    #[test]
    fn an_address_shares_one_message_limit() {
        let hub = Hub::new(10, 100, 5, 10);
        for _ in 0..IP_BURST {
            assert!(hub.may_say(ip(1)));
        }
        assert!(!hub.may_say(ip(1)));
        assert!(hub.may_say(ip(2)));
    }

    #[test]
    fn address_from_the_proxy() {
        let peer: SocketAddr = "172.17.0.1:40000".parse().unwrap();
        let mut headers = HeaderMap::new();
        assert_eq!(client_ip(&headers, peer, true), peer.ip());
        // Caddy adds the station's address last; anything before it the station may have sent itself.
        headers.insert("x-forwarded-for", "10.9.9.9, 198.51.100.7".parse().unwrap());
        assert_eq!(client_ip(&headers, peer, true), "198.51.100.7".parse::<IpAddr>().unwrap());
        assert_eq!(client_ip(&headers, peer, false), peer.ip());
        headers.insert("x-forwarded-for", "nonsense".parse().unwrap());
        assert_eq!(client_ip(&headers, peer, true), peer.ip());
    }

    #[test]
    fn cleans_text() {
        assert_eq!(clean("  hi\u{7}  there \n"), Some("hi  there".into()));
        assert_eq!(clean(" \n "), None);
        assert_eq!(clean(&"x".repeat(900)).unwrap().len(), MAX_TEXT);
        // Direction overrides, zero-width spaces and the byte-order mark are dropped.
        assert_eq!(clean("abc\u{202E}fed\u{200B}\u{FEFF}"), Some("abcfed".into()));
        assert_eq!(clean("\u{2066}\u{200D}"), None);
        // Ordinary accented and non-Latin text is kept.
        assert_eq!(clean("Grüße 73 de JA1 こんにちは"), Some("Grüße 73 de JA1 こんにちは".into()));
    }

    fn on(hub: &Hub, id: u64, call: &str, status: &str, v2: bool) {
        hub.online.lock().unwrap().insert(id, Conn { call: call.into(), status: status.into(), v2 });
    }

    /// The next event's audience: None for everyone, else who.
    fn audience_of(rx: &mut broadcast::Receiver<Arc<Event>>) -> Option<Option<Vec<String>>> {
        match &*rx.try_recv().ok()? {
            Event::Text { to, .. } => Some(to.as_ref().map(|t| t.iter().cloned().collect())),
            Event::RoomsChanged => None,
        }
    }

    #[test]
    fn private_messages_reach_only_the_two() {
        let hub = Hub::new(10, 10, 5, 10);
        on(&hub, 1, "VK2YI", "online", true);
        on(&hub, 2, "VK3IK", "online", true);
        on(&hub, 3, "VK5IR", "online", false);
        let mut rx = hub.events.subscribe();
        hub.dm("VK2YI", "VK3IK", "hi".into()).unwrap();
        assert_eq!(audience_of(&mut rx), Some(Some(vec!["VK2YI".to_string(), "VK3IK".to_string()])));
        // Kept for the two, not saved, and not anyone else's.
        assert_eq!(hub.history_for("VK3IK").len(), 1);
        assert!(hub.history_for("VK5IR").is_empty() && hub.history().is_empty());
        // An older QSOXchange can't take them; someone not online can't either.
        assert!(hub.dm("VK2YI", "VK5IR", "hi".into()).unwrap_err().contains("updating"));
        assert!(hub.dm("VK2YI", "VK9XX", "hi".into()).unwrap_err().contains("isn't online"));
    }

    #[test]
    fn a_locked_rooms_messages_reach_only_its_members() {
        let hub = Hub::new(10, 10, 5, 10);
        let id = {
            let mut rooms = hub.rooms.lock().unwrap();
            let id = rooms.create("VK2YI", "Club net", true).unwrap();
            rooms.invite("VK2YI", &id, "VK3IK", false).unwrap();
            id
        };
        let mut rx = hub.events.subscribe();
        assert!(hub.post(&id, "VK3IK", "on 7.090".into()));
        assert_eq!(audience_of(&mut rx), Some(Some(vec!["VK2YI".to_string(), "VK3IK".to_string()])));
        assert!(!hub.post(&id, "VK5IR", "let me in".into()), "not a member");
        assert!(hub.history_for("VK5IR").is_empty() && hub.history_for("VK2YI").len() == 1);
        // A general room is for everyone.
        assert!(hub.post("general", "VK5IR", "hello".into()));
        assert_eq!(audience_of(&mut rx), Some(None));
        // Deleting the room takes its messages with it.
        assert_eq!(hub.change_rooms(|r| r.delete("VK2YI", &id, false)), "Club net");
        assert!(hub.history().iter().all(|m| m.room != id));
    }

    #[test]
    fn a_station_is_as_available_as_its_most_available_connection() {
        let hub = Hub::new(10, 10, 5, 10);
        on(&hub, 1, "VK2YI", "away", true);
        on(&hub, 2, "VK2YI", "online", true);
        on(&hub, 3, "VK3IK", "busy", true);
        let p = hub.presence();
        assert_eq!((p["VK2YI"].as_str(), p["VK3IK"].as_str()), ("online", "busy"));
    }
}
