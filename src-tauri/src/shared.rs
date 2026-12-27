//! Sharing the open log with other computers: a multi-operator station.
//!
//! One computer, the host, owns the log and is the only one that writes to it. Other computers join over the
//! network with a passphrase and a callsign for who they are, and their copy of QSOXchange asks the host for the log's
//! contacts and sends it each new one. The host scores and checks dupes and hands out serial numbers, so they can't
//! clash, and tells everyone what changed: the same small changes (a contact, and what its scoring touched) the
//! screen already takes. Each computer keeps its own radio, keyer and cluster.
//!
//! It speaks JSON over a WebSocket. A client's first message is `hello`; the host answers `welcome` or `refused`.
//! After that a client sends `call` messages ({"type":"call","id":1,"cmd":"log_qso","args":{...}}), each answered by
//! a `result`, and the host sends `changed`, `online` and `reload` as things happen. The passphrase and contacts
//! are not encrypted, so use it on a trusted network, or over a VPN such as Tailscale.

use crate::commands::{self, AppState, Changed, Logged};
use crate::model::{Qso, QsoInput};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::lock::LockExt;

/// Operators that can be joined at once.
const MAX_OPERATORS: usize = 16;
/// A joined computer says it's there every ten seconds or so; one that is silent for this long is let go, so a dropped
/// connection doesn't leave a ghost on the list of operators.
const SILENT: Duration = Duration::from_secs(45);
/// How long a new connection has to open its WebSocket and say hello, both together.
const HELLO_WAIT: Duration = Duration::from_secs(10);
/// The shortest passphrase: it crosses the network, and guesses are only slowed, not stopped.
const MIN_PASSPHRASE: usize = 8;
/// Connections that haven't yet said who they are, at once: past this, new ones are dropped.
const MAX_UNKNOWN: usize = 32;
/// Of those, how many one address may hold: one computer can't take every place.
const MAX_UNKNOWN_PER_IP: usize = 4;
/// Wrong passphrases from one address before it's turned away, and for how long.
const MAX_FAILURES: u32 = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(300);
/// The most one message can be: a contact and its answer are far smaller.
const MAX_MESSAGE: usize = 4 << 20;

/// The host's tauri event for a change someone else made, and for who's joined.
pub const SHARED_CHANGE_EVENT: &str = "shared-change";
pub const SHARED_ONLINE_EVENT: &str = "shared-online";

/// What the server needs from the application around it: the shared state, and a way to tell the host's own screen.
/// (A trait so the server can be tested without a window.)
pub trait Host: Send + Sync + 'static {
    fn state(&self) -> &AppState;
    /// The handle for things only the real application can do (Club Log uploads).
    fn app(&self) -> Option<&AppHandle> {
        None
    }
    /// Tell the host's screen.
    fn emit(&self, event: &str, payload: Value);
}

pub struct TauriHost(pub AppHandle);

impl Host for TauriHost {
    fn state(&self) -> &AppState {
        self.0.state::<AppState>().inner()
    }
    fn app(&self) -> Option<&AppHandle> {
        Some(&self.0)
    }
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }
}

/// A message to the joined computers: the whole frame, and which session it came from (so it isn't sent back to it).
#[derive(Clone)]
pub struct Event {
    from: Option<u64>,
    frame: Arc<String>,
}

struct Running {
    port: u16,
    stop: watch::Sender<bool>,
}

/// Who's joined, and the server if the log is being shared.
pub struct Hub {
    tx: broadcast::Sender<Event>,
    operators: Mutex<BTreeMap<u64, String>>,
    server: Mutex<Option<Running>>,
    next: AtomicU64,
}

impl Default for Hub {
    fn default() -> Self {
        Hub {
            tx: broadcast::channel(512).0,
            operators: Mutex::new(BTreeMap::new()),
            server: Mutex::new(None),
            next: AtomicU64::new(1),
        }
    }
}

impl Hub {
    fn operators(&self) -> Vec<String> {
        self.operators.guard().values().cloned().collect()
    }

    fn send(&self, from: Option<u64>, frame: Value) {
        // Nobody listening is fine.
        let _ = self.tx.send(Event {
            from,
            frame: Arc::new(frame.to_string()),
        });
    }
}

/// The host's callsign, for what it logs and sends.
pub fn host_name(state: &AppState) -> String {
    let call = state.settings.guard().station.callsign.trim().to_ascii_uppercase();
    if call.is_empty() { "HOST".into() } else { call }
}

/// A `Logged` as the `Changed` the other computers apply: a new contact is a row to add.
fn logged_as_change(logged: &Logged) -> Value {
    let mut v = serde_json::to_value(logged).unwrap_or(Value::Null);
    match v.get("kind").and_then(Value::as_str) {
        Some("row") => {
            let row = v["row"].take();
            json!({ "kind": "rows", "rows": [row], "removed": null })
        }
        Some("delta") => {
            v["kind"] = json!("rows");
            v["removed"] = Value::Null;
            v
        }
        _ => v,
    }
}

/// Tell the joined computers about a change the host (`from` None) or one of them made.
pub fn announce_changed(state: &AppState, from: Option<u64>, by: &str, change: &Changed) {
    let change = serde_json::to_value(change).unwrap_or(Value::Null);
    state.hub.send(from, json!({ "type": "changed", "by": by, "change": change }));
}

pub fn announce_logged(state: &AppState, from: Option<u64>, by: &str, logged: &Logged) {
    state.hub.send(from, json!({ "type": "changed", "by": by, "change": logged_as_change(logged) }));
}

/// The log as a whole is a different one: they ask for it again.
pub fn announce_reload(state: &AppState) {
    state.hub.send(None, json!({ "type": "reload" }));
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ShareStatus {
    pub running: bool,
    pub port: u16,
    /// Where the others can reach it: this computer's address and the port.
    pub addresses: Vec<String>,
    /// Who's joined.
    pub operators: Vec<String>,
}

pub fn status(state: &AppState) -> ShareStatus {
    let port = state.hub.server.guard().as_ref().map(|r| r.port);
    ShareStatus {
        running: port.is_some(),
        port: port.unwrap_or(0),
        addresses: port.map(addresses).unwrap_or_default(),
        operators: state.hub.operators(),
    }
}

/// This computer's address on the network, as the others would type it. (Connecting a UDP socket sends nothing: it only
/// has the system choose the way out.)
fn addresses(port: u16) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0")
        && s.connect("192.0.2.1:9").is_ok()
        && let Ok(a) = s.local_addr()
        && !a.ip().is_unspecified()
    {
        out.push(format!("{}:{port}", a.ip()));
    }
    if let Ok(name) = std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME")) {
        out.push(format!("{}:{port}", name.trim()));
    }
    out
}

/// Start sharing the open log on `port` (0 chooses one) with `passphrase`.
pub fn start(host: Arc<dyn Host>, port: u16, passphrase: String) -> Result<ShareStatus, String> {
    let passphrase = passphrase.trim().to_string();
    if passphrase.chars().count() < MIN_PASSPHRASE {
        return Err(format!("Choose a passphrase of at least {MIN_PASSPHRASE} characters"));
    }
    let state = host.state();
    let mut server = state.hub.server.guard();
    if server.is_some() {
        return Err("The log is already being shared".into());
    }
    let listener = std::net::TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("Can't listen on port {port}: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, stopped) = watch::channel(false);
    *server = Some(Running { port, stop });
    drop(server);
    tauri::async_runtime::spawn(serve(host.clone(), listener, passphrase, stopped));
    Ok(status(host.state()))
}

/// Stop sharing: the joined computers are told, and let go.
pub fn stop(state: &AppState) -> ShareStatus {
    if let Some(running) = state.hub.server.guard().take() {
        let _ = running.stop.send(true);
    }
    status(state)
}

/// Wrong passphrases by address, so guessing can't be spread over many connections at once: an address that
/// has been wrong `MAX_FAILURES` times in `FAILURE_WINDOW` is turned away until the window is over.
#[derive(Default)]
struct Failures(Mutex<HashMap<IpAddr, (u32, std::time::Instant)>>);

impl Failures {
    fn blocked(&self, ip: IpAddr) -> bool {
        let mut seen = self.0.guard();
        // Forget the addresses whose window is over, so the list can't grow without end.
        seen.retain(|_, (_, since)| since.elapsed() < FAILURE_WINDOW);
        seen.get(&ip).is_some_and(|(n, _)| *n >= MAX_FAILURES)
    }

    fn wrong(&self, ip: IpAddr) {
        let mut seen = self.0.guard();
        let entry = seen.entry(ip).or_insert((0, std::time::Instant::now()));
        entry.0 += 1;
    }

    /// A right passphrase clears the address's count.
    fn right(&self, ip: IpAddr) {
        self.0.guard().remove(&ip);
    }
}

/// A place among the connections that haven't yet said who they are: given up when it's dropped, once the connection
/// has said hello or gone.
struct Stranger {
    _place: OwnedSemaphorePermit,
    ip: IpAddr,
    per_ip: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

impl Stranger {
    /// A place for a connection from `ip`, if there's one free and that address hasn't taken its share.
    fn admit(places: &Arc<Semaphore>, per_ip: &Arc<Mutex<HashMap<IpAddr, usize>>>, ip: IpAddr) -> Option<Self> {
        let mut held = per_ip.guard();
        if held.get(&ip).copied().unwrap_or(0) >= MAX_UNKNOWN_PER_IP {
            return None;
        }
        // The place first: an address is only counted once it has one, so a refusal leaves nothing behind.
        let place = places.clone().try_acquire_owned().ok()?;
        *held.entry(ip).or_insert(0) += 1;
        Some(Stranger { _place: place, ip, per_ip: per_ip.clone() })
    }
}

impl Drop for Stranger {
    fn drop(&mut self) {
        let mut held = self.per_ip.guard();
        if let Some(n) = held.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                held.remove(&self.ip);
            }
        }
    }
}

async fn serve(host: Arc<dyn Host>, listener: std::net::TcpListener, passphrase: String, mut stopped: watch::Receiver<bool>) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    let unknown = Arc::new(Semaphore::new(MAX_UNKNOWN));
    let per_ip = Arc::new(Mutex::new(HashMap::new()));
    let failures = Arc::new(Failures::default());
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, from)) = accepted else {
                    // An accept that keeps failing (out of file handles, say) mustn't spin.
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                // One that keeps getting it wrong, too many strangers at once, or too many from one address:
                // dropped without a word.
                if failures.blocked(from.ip()) {
                    continue;
                }
                let Some(stranger) = Stranger::admit(&unknown, &per_ip, from.ip()) else { continue };
                tauri::async_runtime::spawn(session(host.clone(), stream, from.ip(), passphrase.clone(), stranger, failures.clone(), stopped.clone()));
            }
            _ = stopped.changed() => break,
        }
    }
}

#[derive(Deserialize)]
struct Hello {
    #[serde(default)]
    pass: String,
    #[serde(default)]
    operator: String,
}

#[derive(Deserialize)]
struct Call {
    id: u64,
    cmd: String,
    #[serde(default)]
    args: Value,
}

/// Compare without stopping at the first difference, so how long it takes says nothing about the passphrase.
fn same_passphrase(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn clean_operator(raw: &str) -> Option<String> {
    let call = raw.trim().to_ascii_uppercase();
    let ok = (3..=14).contains(&call.len()) && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-');
    ok.then_some(call)
}

fn announce_online(host: &dyn Host) {
    let operators = host.state().hub.operators();
    host.state().hub.send(None, json!({ "type": "online", "operators": operators }));
    host.emit(SHARED_ONLINE_EVENT, json!(operators));
}

async fn session(
    host: Arc<dyn Host>,
    stream: tokio::net::TcpStream,
    ip: IpAddr,
    passphrase: String,
    stranger: Stranger,
    failures: Arc<Failures>,
    mut stopped: watch::Receiver<bool>,
) {
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    // One deadline for the handshake and the hello together: a connection that never finishes either would hold its
    // place among the strangers.
    let deadline = tokio::time::Instant::now() + HELLO_WAIT;
    let Ok(Ok(ws)) = tokio::time::timeout_at(deadline, tokio_tungstenite::accept_async_with_config(stream, Some(config))).await else {
        return;
    };
    let (mut tx, mut rx) = ws.split();
    let say = |v: Value| Message::Text(v.to_string().into());

    // Who is it, and do they know the passphrase?
    let hello = match tokio::time::timeout_at(deadline, rx.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<Value>(&t).ok().filter(|v| v["type"] == "hello"),
        _ => None,
    };
    let Some(hello) = hello.and_then(|v| serde_json::from_value::<Hello>(v).ok()) else {
        return;
    };
    let refuse = |why: &'static str| say(json!({ "type": "refused", "reason": why }));
    if !same_passphrase(&hello.pass, &passphrase) {
        failures.wrong(ip);
        // A wrong guess waits, so guessing is slow.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let _ = tx.send(refuse("That passphrase isn't right")).await;
        return;
    }
    failures.right(ip);
    // Known now: no longer one of the strangers the limit is on.
    drop(stranger);
    let Some(operator) = clean_operator(&hello.operator) else {
        let _ = tx.send(refuse("Enter your callsign")).await;
        return;
    };
    let hub = &host.state().hub;
    let id = hub.next.fetch_add(1, Ordering::Relaxed);
    // (The lock isn't held over an await: a block of its own.)
    let full = {
        let mut operators = hub.operators.guard();
        let full = operators.len() >= MAX_OPERATORS;
        if !full {
            operators.insert(id, operator.clone());
        }
        full
    };
    if full {
        let _ = tx.send(refuse("The log has all the operators it can take")).await;
        return;
    }
    let mut events = hub.tx.subscribe();
    let welcome = json!({
        "type": "welcome",
        "host": host_name(host.state()),
        "you": operator,
        "session": id,
        "operators": hub.operators(),
    });
    if tx.send(say(welcome)).await.is_err() {
        hub.operators.guard().remove(&id);
        return;
    }
    announce_online(host.as_ref());

    let mut last_heard = std::time::Instant::now();
    // Only a computer that sends "I'm here" is let go for being silent: an older version doesn't.
    let mut pings = false;
    let mut watch = tokio::time::interval(Duration::from_secs(5));
    loop {
        tokio::select! {
            incoming = rx.next() => match incoming {
                Some(Ok(Message::Text(t))) => {
                    last_heard = std::time::Instant::now();
                    // A joined computer's "I'm here": answered, so it can tell the host is.
                    if serde_json::from_str::<Value>(&t).is_ok_and(|v| v["type"] == "ping") {
                        pings = true;
                        if tx.send(say(json!({ "type": "pong" }))).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    let Ok(call) = serde_json::from_str::<Call>(&t) else { continue };
                    let host2 = host.clone();
                    let who = operator.clone();
                    // The work takes the log's lock and may read the disk: not on the connection's own thread.
                    let result = tokio::task::spawn_blocking(move || dispatch(host2.as_ref(), id, &who, &call.cmd, call.args).map(|v| (call.id, v)).map_err(|e| (call.id, e)))
                        .await
                        .unwrap_or_else(|_| Err((0, "The host hit a problem".to_string())));
                    let reply = match result {
                        Ok((cid, v)) => json!({ "type": "result", "id": cid, "ok": v }),
                        Err((cid, e)) => json!({ "type": "result", "id": cid, "err": e }),
                    };
                    if tx.send(say(reply)).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Ping(p))) => {
                    last_heard = std::time::Instant::now();
                    let _ = tx.send(Message::Pong(p)).await;
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            event = events.recv() => match event {
                Ok(e) if e.from != Some(id) => {
                    if tx.send(Message::Text(e.frame.as_str().into())).await.is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                // Too slow to keep up: it asks for the whole log again rather than miss a change.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if tx.send(say(json!({ "type": "reload" }))).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            _ = watch.tick() => {
                if pings && last_heard.elapsed() > SILENT {
                    break;
                }
            }
            _ = stopped.changed() => {
                let _ = tx.send(say(json!({ "type": "closing", "reason": "The host stopped sharing the log" }))).await;
                break;
            }
        }
    }
    hub.operators.guard().remove(&id);
    announce_online(host.as_ref());
}

fn args<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("That request wasn't understood: {e}"))
}

fn out<T: Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// What a joined computer can do: the things about the log, and nothing else. The host's settings, files and
/// radio are out of reach.
fn dispatch(host: &dyn Host, session: u64, operator: &str, cmd: &str, a: Value) -> Result<Value, String> {
    let state = host.state();
    // A change by this operator goes to the others and to the host's own screen.
    let tell_changed = |change: &Changed| {
        announce_changed(state, Some(session), operator, change);
        host.emit(SHARED_CHANGE_EVENT, json!({ "by": operator, "change": serde_json::to_value(change).unwrap_or(Value::Null) }));
    };
    match cmd {
        "get_log" => out(commands::get_log_inner(state)),
        "check_qso" => {
            #[derive(Deserialize)]
            struct A {
                input: QsoInput,
            }
            out(commands::check_qso_inner(state, args::<A>(a)?.input)?)
        }
        "spot_status" => {
            #[derive(Deserialize)]
            struct A {
                spots: Vec<QsoInput>,
            }
            out(commands::spot_status_inner(state, args::<A>(a)?.spots)?)
        }
        "log_qso" => {
            #[derive(Deserialize)]
            struct A {
                input: QsoInput,
            }
            let logged = commands::log_qso_inner(state, host.app(), args::<A>(a)?.input, Some(operator), false)?;
            announce_logged(state, Some(session), operator, &logged);
            host.emit(SHARED_CHANGE_EVENT, json!({ "by": operator, "change": logged_as_change(&logged) }));
            out(logged)
        }
        "update_qso" => {
            #[derive(Deserialize)]
            struct A {
                qso: Qso,
                #[serde(default)]
                was: Option<Qso>,
                #[serde(default)]
                places: Option<commands::PlaceEdit>,
                #[serde(default)]
                country: Option<u32>,
            }
            let a = args::<A>(a)?;
            let change = commands::update_qso_inner(state, a.qso, a.was, a.places, a.country)?;
            tell_changed(&change);
            out(change)
        }
        "delete_qso" => {
            #[derive(Deserialize)]
            struct A {
                id: i64,
            }
            let change = commands::delete_qso_inner(state, args::<A>(a)?.id)?;
            tell_changed(&change);
            out(change)
        }
        "delete_qsos" => {
            #[derive(Deserialize)]
            struct A {
                ids: Vec<i64>,
            }
            let change = commands::delete_qsos_inner(state, args::<A>(a)?.ids)?;
            tell_changed(&change);
            out(change)
        }
        "qtc_offer" => {
            #[derive(Deserialize)]
            struct A {
                to: String,
            }
            out(commands::qtc_offer_inner(state, args::<A>(a)?.to)?)
        }
        "qtc_send" => {
            #[derive(Deserialize)]
            struct A {
                to: String,
                ids: Vec<i64>,
                band: String,
                mode: String,
                #[serde(rename = "freqKhz")]
                freq_khz: Option<f64>,
            }
            let a = args::<A>(a)?;
            let change = commands::qtc_send_inner(state, a.to, a.ids, a.band, a.mode, a.freq_khz)?;
            tell_changed(&change);
            out(change)
        }
        "scp_lookup" => {
            #[derive(Deserialize)]
            struct A {
                partial: String,
            }
            out(commands::scp_lookup_inner(state, args::<A>(a)?.partial))
        }
        other => Err(format!("{other} isn't available on a shared log")),
    }
}

/// Where the log is shared from, as the app's own window asks.
#[tauri::command]
pub fn share_status(state: tauri::State<AppState>) -> ShareStatus {
    status(&state)
}

#[tauri::command]
pub fn share_start(app: AppHandle, port: u16, passphrase: String) -> Result<ShareStatus, String> {
    start(Arc::new(TauriHost(app)), port, passphrase)
}

#[tauri::command]
pub fn share_stop(state: tauri::State<AppState>) -> ShareStatus {
    stop(&state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::model::{LogSetup, Station};
    use chrono::{TimeZone, Utc};
    use tokio::net::TcpStream;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

    type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

    struct TestHost {
        state: AppState,
        seen: Mutex<Vec<(String, Value)>>,
    }

    impl Host for TestHost {
        fn state(&self) -> &AppState {
            &self.state
        }
        fn emit(&self, event: &str, payload: Value) {
            self.seen.guard().push((event.to_string(), payload));
        }
    }

    /// A host with a CQ WPX log open, VK2YI at the key.
    fn host(name: &str) -> Arc<TestHost> {
        let dir = std::env::temp_dir().join(format!("qsoxchange-share-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(&dir, &dir);
        let setup = LogSetup {
            contest_id: "cqwpx-ssb".into(),
            start: Utc.with_ymd_and_hms(2026, 3, 28, 0, 0, 0).unwrap(),
            station: Station {
                callsign: "VK2YI".into(),
                ..Default::default()
            },
            sent_number: String::new(),
            serial_per_band: false,
            utc_offset_minutes: 600,
            location: String::new(),
            categories: Default::default(),
            bonus_bands: Default::default(),
            soapbox: String::new(),
            generic: Default::default(),
        };
        let db = Database::create(&dir.join("t.qsodb")).unwrap();
        let id = db.create_log("Test", &setup).unwrap();
        commands::start_log(&state, &db, id).unwrap();
        state.settings.guard().station.callsign = "VK2YI".into();
        Arc::new(TestHost {
            state,
            seen: Mutex::new(Vec::new()),
        })
    }

    async fn next_json(ws: &mut Ws) -> Value {
        loop {
            match tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no message") {
                Some(Ok(Message::Text(t))) => return serde_json::from_str(&t).unwrap(),
                Some(Ok(_)) => continue,
                other => panic!("connection ended: {other:?}"),
            }
        }
    }

    /// The next message of a kind, skipping others (who has joined is announced to everyone, the joiner included).
    async fn next_of(ws: &mut Ws, kind: &str) -> Value {
        loop {
            let m = next_json(ws).await;
            if m["type"] == kind {
                return m;
            }
        }
    }

    /// Connect and say hello; what the host answers.
    async fn join(port: u16, pass: &str, operator: &str) -> (Ws, Value) {
        let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}")).await.unwrap();
        let hello = json!({ "type": "hello", "pass": pass, "operator": operator });
        ws.send(Message::Text(hello.to_string().into())).await.unwrap();
        let answer = next_json(&mut ws).await;
        (ws, answer)
    }

    /// Make a call and wait for its answer, keeping what else arrived meanwhile.
    async fn call(ws: &mut Ws, id: u64, cmd: &str, args: Value, others: &mut Vec<Value>) -> Value {
        ws.send(Message::Text(json!({ "type": "call", "id": id, "cmd": cmd, "args": args }).to_string().into()))
            .await
            .unwrap();
        loop {
            let m = next_json(ws).await;
            if m["type"] == "result" && m["id"] == id {
                return m;
            }
            others.push(m);
        }
    }

    fn contact(call: &str, nr: &str) -> Value {
        json!({ "input": { "call": call, "band": "20m", "mode": "PH", "sent_rst": "59", "rcvd_rst": "59", "rcvd_nr": nr } })
    }

    #[test]
    fn operators_join_with_a_passphrase_and_share_one_log() {
        let host = host("share");
        let status = start(host.clone(), 0, "secret-pass".into()).unwrap();
        assert!(status.running && status.port > 0);
        assert!(start(host.clone(), 0, "secret-pass".into()).is_err(), "already sharing");
        assert!(start(host.clone(), 0, "ab".into()).is_err(), "too short");
        let port = status.port;
        tauri::async_runtime::block_on(async {
            // A wrong passphrase is refused, and a callsign is needed.
            let (_, refused) = join(port, "wrong", "VK2AAA").await;
            assert_eq!(refused["type"], "refused");
            let (_, refused) = join(port, "secret-pass", "??").await;
            assert_eq!(refused["type"], "refused");

            let (mut a, welcome) = join(port, "secret-pass", "vk2aaa").await;
            // "I'm here" is answered, so a joined computer can tell the host is still there.
            a.send(Message::Text(json!({ "type": "ping" }).to_string().into())).await.unwrap();
            assert_eq!(next_of(&mut a, "pong").await["type"], "pong");
            assert_eq!((welcome["type"].as_str(), welcome["you"].as_str(), welcome["host"].as_str()), (Some("welcome"), Some("VK2AAA"), Some("VK2YI")));
            let (mut b, welcome) = join(port, "secret-pass", "VK2BBB").await;
            assert_eq!(welcome["operators"], json!(["VK2AAA", "VK2BBB"]));
            // A is told B joined.
            let (mut a_seen, mut b_seen) = (Vec::new(), Vec::new());
            let mut online = next_of(&mut a, "online").await;
            while online["operators"] != json!(["VK2AAA", "VK2BBB"]) {
                online = next_of(&mut a, "online").await;
            }

            // A logs a contact: it's answered, and B hears of it. The serial number is the host's.
            let r = call(&mut a, 1, "log_qso", contact("JA1ABC", "5"), &mut a_seen).await;
            assert_eq!(r["ok"]["kind"], "delta", "{r}");
            assert_eq!(r["ok"]["rows"][0]["call"], "JA1ABC");
            assert_eq!(r["ok"]["rows"][0]["sent_nr"], "001");
            let heard = next_of(&mut b, "changed").await;
            assert_eq!((heard["type"].as_str(), heard["by"].as_str()), (Some("changed"), Some("VK2AAA")));
            assert_eq!(heard["change"]["rows"][0]["call"], "JA1ABC");
            assert!(heard["change"]["score"]["qsos"].as_u64() == Some(1));

            // B logs one: the next serial number, no clash.
            let r = call(&mut b, 1, "log_qso", contact("DL1ABC", "9"), &mut b_seen).await;
            assert_eq!(r["ok"]["rows"][0]["sent_nr"], "002");
            assert_eq!(next_of(&mut a, "changed").await["change"]["rows"][0]["call"], "DL1ABC");

            // The log has both, each stamped with who made it.
            let r = call(&mut a, 2, "get_log", json!({}), &mut a_seen).await;
            let ops: Vec<&str> = r["ok"]["qsos"].as_array().unwrap().iter().map(|q| q["operator"].as_str().unwrap_or("")).collect();
            assert_eq!(ops, ["VK2AAA", "VK2BBB"]);
            // They can check a call as they type, and look at what the log has.
            let r = call(&mut b, 3, "check_qso", json!({ "input": { "call": "JA1ABC", "band": "20m", "mode": "PH" } }), &mut b_seen).await;
            assert_eq!(r["ok"]["result"]["dupe"], true, "{r}");

            // Edits and deletes go to everyone too.
            let id = r["ok"]["previous"][0]["id"].as_i64().unwrap();
            let r = call(&mut a, 4, "delete_qso", json!({ "id": id }), &mut a_seen).await;
            assert_eq!(r["ok"]["removed"], id);
            assert_eq!(next_of(&mut b, "changed").await["change"]["removed"], id);

            // Only what concerns the log is on offer.
            let r = call(&mut a, 5, "log_import", json!({ "path": "/etc/passwd" }), &mut a_seen).await;
            assert!(r["err"].as_str().unwrap().contains("isn't available"), "{r}");
            let r = call(&mut a, 6, "log_qso", json!({ "input": "nonsense" }), &mut a_seen).await;
            assert!(r["err"].is_string());
        });
        // The host's own screen was told about the others' changes, and who joined.
        let seen = host.seen.guard().clone();
        assert!(seen.iter().filter(|(e, _)| e == SHARED_CHANGE_EVENT).count() >= 3);
        assert!(seen.iter().any(|(e, p)| e == SHARED_ONLINE_EVENT && p == &json!(["VK2AAA", "VK2BBB"])));
        // The host's own contact reaches them, and stopping lets them go.
        let status = stop(&host.state);
        assert!(!status.running);
    }

    #[test]
    fn the_host_contacts_reach_the_joined_and_stopping_tells_them() {
        let host = host("stop");
        let port = start(host.clone(), 0, "secret-pass".into()).unwrap().port;
        tauri::async_runtime::block_on(async {
            let (mut a, _) = join(port, "secret-pass", "VK2AAA").await;
            // The host logs at its own computer.
            let logged = commands::log_qso_inner(&host.state, None, serde_json::from_value(contact("ZL1ABC", "3")["input"].clone()).unwrap(), None, true).unwrap();
            announce_logged(&host.state, None, "VK2YI", &logged);
            let heard = next_of(&mut a, "changed").await;
            assert_eq!((heard["type"].as_str(), heard["by"].as_str()), (Some("changed"), Some("VK2YI")));
            assert_eq!(heard["change"]["rows"][0]["call"], "ZL1ABC");
            // Another log is opened: they ask for the whole thing again.
            announce_reload(&host.state);
            next_of(&mut a, "reload").await;
            stop(&host.state);
            next_of(&mut a, "closing").await;
        });
        assert!(host.state.hub.operators().is_empty() || { std::thread::sleep(Duration::from_millis(300)); host.state.hub.operators().is_empty() });
    }

    /// Serves a log for a while, for trying a client against the real thing. Run with
    /// `QSOX_SHARE_PORT=17373 cargo test serve_for_a_while -- --ignored --nocapture`, then join with the passphrase "secret-pass".
    #[test]
    #[ignore]
    fn serve_for_a_while() {
        let Ok(port) = std::env::var("QSOX_SHARE_PORT") else { return };
        let host = host("manual");
        start(host.clone(), port.parse().unwrap(), "secret-pass".into()).unwrap();
        println!("sharing on {port}");
        std::thread::sleep(Duration::from_secs(40));
        stop(&host.state);
    }

    #[test]
    fn one_address_cannot_take_every_place_for_strangers() {
        let places = Arc::new(Semaphore::new(MAX_UNKNOWN));
        let per_ip = Arc::new(Mutex::new(HashMap::new()));
        let (me, other): (IpAddr, IpAddr) = ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        let mine: Vec<Stranger> = (0..MAX_UNKNOWN_PER_IP).map(|_| Stranger::admit(&places, &per_ip, me).unwrap()).collect();
        assert!(Stranger::admit(&places, &per_ip, me).is_none(), "its share is taken");
        assert!(Stranger::admit(&places, &per_ip, other).is_some(), "another address still gets in");
        // Given back when they've said hello or gone.
        drop(mine);
        assert!(Stranger::admit(&places, &per_ip, me).is_some());
        assert_eq!(places.available_permits(), MAX_UNKNOWN, "every place free again");
        assert!(per_ip.guard().is_empty(), "nothing left behind for the addresses");
        // Every place taken: a newcomer is refused without leaving an entry behind.
        let all: Vec<Stranger> = (0..MAX_UNKNOWN)
            .map(|i| Stranger::admit(&places, &per_ip, IpAddr::from([10, 0, (i / 250) as u8, (i % 250) as u8])).unwrap())
            .collect();
        assert!(Stranger::admit(&places, &per_ip, other).is_none());
        assert!(!per_ip.guard().contains_key(&other), "no empty entry for a refused address");
        drop(all);
    }

    #[test]
    fn an_address_that_keeps_guessing_is_turned_away() {
        let failures = Failures::default();
        let (me, other): (IpAddr, IpAddr) = ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        for _ in 0..MAX_FAILURES - 1 {
            failures.wrong(me);
        }
        assert!(!failures.blocked(me), "still allowed a last try");
        failures.wrong(me);
        assert!(failures.blocked(me));
        assert!(!failures.blocked(other), "only the address that guessed");
        // The right passphrase starts it afresh.
        failures.right(me);
        assert!(!failures.blocked(me));
    }

    #[test]
    fn passphrases_compare_whole() {
        assert!(same_passphrase("secret", "secret"));
        assert!(!same_passphrase("secret", "secre"));
        assert!(!same_passphrase("secret", "secreT"));
        assert!(!same_passphrase("", "secret"));
    }
}
