//! Pairing and hand-offs over the network: the home network, or a VPN such as Tailscale.
//!
//! The main logger (the desktop) listens on one port (`PORT` unless the person chose another), over TCP for a WebSocket and over UDP for "is a main logger
//! there?". A field logger finds it with a UDP broadcast (or is given its address), then:
//!
//! - **Pairs:** each side has its own Ed25519 signing key, and they swap the public halves. Both work out a 6-digit
//!   code from everything exchanged (both IDs, both keys, and a random number from each side) and show it, and the
//!   pairing is made only when both people accept. The field logger commits to its random number (sends its hash)
//!   before it sees the main logger's, and reveals it after, so nobody in between can choose numbers to make the two
//!   codes match: they get one blind guess in a million, and both people still have to accept.
//! - **Sends a hand-off:** each side makes a one-off X25519 key; the main logger signs both with its own key, so the
//!   field logger knows it's talking to the main logger it paired with. From the two one-off keys comes a key that
//!   seals (ChaCha20-Poly1305) the hand-off and the answer, so nobody else on the network can read or change them.
//!   The hand-off inside is the same signed file as by hand (`handoff`): the main logger checks it as it does a file,
//!   adds the contacts it hasn't got and answers with how many.
//! - **Shares lists:** over the same sealed connection, each side says when its lists (`lists`) were downloaded, and
//!   the newer copy of each goes to the other: after pairing, after a send, and when a field logger starts. A list
//!   isn't signed as a hand-off is, so the field logger first signs both one-off keys with its own key: the main
//!   logger takes nothing from a connection until that checks out.

use crate::commands::AppState;
use crate::handoff;
use crate::lists;
use crate::lock::LockExt;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

/// The main logger's port, TCP and UDP.
pub const PORT: u16 = 7374;
/// Where the main logger keeps a port chosen in place of `PORT`.
const PORT_KEY: &str = "handoff_port";
/// What a field logger broadcasts to find main loggers.
const FIND: &[u8] = b"QSOXCHANGE-FIND-1";
/// How long both people have to accept a pairing.
const PAIR_WAIT: Duration = Duration::from_secs(180);
/// How long a connection may take to say what it wants, and a hand-off to arrive.
const MESSAGE_WAIT: Duration = Duration::from_secs(30);
/// The most a message can be: a hand-off of a big log.
const MAX_MESSAGE: usize = 32 << 20;
/// How long finding main loggers by name waits for answers.
const FIND_WAIT: Duration = Duration::from_millis(1500);
/// The most a field logger asks in one connection: a hand-off, the lists, and each list it sends back.
const MAX_ASKS: usize = 8;
/// How long a list (the POTA park list is about 10 MB) may take to come over.
const LIST_WAIT: Duration = Duration::from_secs(120);
/// Where the main logger keeps whether it's listening, and its name (the database's meta table).
const LISTEN_KEY: &str = "handoff_listen";
const NAME_KEY: &str = "handoff_name";

/// The page's events: a pairing to accept or refuse, one that's over, and a hand-off taken.
pub const PAIR_REQUEST_EVENT: &str = "handoff-pair-request";
pub const PAIR_CLOSED_EVENT: &str = "handoff-pair-closed";
pub const RECEIVED_EVENT: &str = "handoff-received";
/// Newer lists came from the other computer: `{"got": ["country file", …]}`.
pub const LISTS_EVENT: &str = "handoff-lists";
/// Chat keys came from the main logger: the chat connects again with them.
pub const CHAT_KEYS_EVENT: &str = "handoff-chat-keys";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The main logger's listener while it runs, and the pairings waiting for this computer's answer.
#[derive(Default)]
struct Listener {
    /// The listener's stop switch, and the port it's on.
    running: Mutex<Option<(watch::Sender<bool>, u16)>>,
    answers: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
}

fn listener() -> &'static Listener {
    static L: OnceLock<Listener> = OnceLock::new();
    L.get_or_init(Listener::default)
}

/// The 6-digit code both screens show, from everything the pairing exchanged.
fn code(
    desktop_id: &str,
    device_id: &str,
    device_key: &str,
    desktop_key: &str,
    device_nonce: &str,
    desktop_nonce: &str,
) -> String {
    let mut h = Sha256::new();
    for part in ["qsoxchange-pair-2", desktop_id, device_id, device_key, desktop_key, device_nonce, desktop_nonce] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    let d = h.finalize();
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

/// The field logger's commitment to its random number: its hash, sent before it sees the main logger's.
fn commit(nonce: &str) -> String {
    Sha256::digest(format!("qsoxchange-commit-1\0{nonce}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// What the main logger signs to show it's the one answering a hand-off: both one-off keys.
fn hello_message(device_eph: &str, desktop_eph: &str) -> Vec<u8> {
    format!("qsoxchange-hello-1\0{device_eph}\0{desktop_eph}").into_bytes()
}

/// What the field logger signs to show it's the one paired, before the main logger takes anything from it: both
/// one-off keys again, under another name, so neither signature stands for the other.
fn proof_message(device_eph: &str, desktop_eph: &str) -> Vec<u8> {
    format!("qsoxchange-device-1\0{device_eph}\0{desktop_eph}").into_bytes()
}

fn nonce() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The main logger's name as field loggers see it: chosen, or the station's callsign.
fn main_name(state: &AppState) -> String {
    let chosen = state.database.guard().as_ref().and_then(|db| db.meta(NAME_KEY).ok().flatten()).unwrap_or_default();
    if !chosen.trim().is_empty() {
        return chosen;
    }
    let call = state.settings.guard().station.callsign.trim().to_ascii_uppercase();
    if call.is_empty() { "Main logger".into() } else { format!("{call} main logger") }
}

fn this_id(state: &AppState) -> Option<String> {
    state.database.guard().as_ref().map(|db| db.origin().to_string())
}

// ---------------------------------------------------------------------------------------------------------------
// The main logger.

/// Whether this computer is listening for its field loggers, its name, and the addresses it can be reached at.
#[derive(Serialize)]
pub struct ListenStatus {
    pub on: bool,
    pub name: String,
    /// The port it listens on: 7374 unless chosen otherwise.
    pub port: u16,
    pub addresses: Vec<String>,
}

/// The main logger's port: the one chosen, or `PORT`.
fn chosen_port(state: &AppState) -> u16 {
    state
        .database
        .guard()
        .as_ref()
        .and_then(|db| db.meta(PORT_KEY).ok().flatten())
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT)
}

fn addresses(port: u16) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0")
        && s.connect("192.0.2.1:9").is_ok()
        && let Ok(a) = s.local_addr()
        && !a.ip().is_unspecified()
    {
        out.push(if port == PORT { a.ip().to_string() } else { format!("{}:{port}", a.ip()) });
    }
    out
}

pub fn listen_status(state: &AppState) -> ListenStatus {
    let port = chosen_port(state);
    ListenStatus { on: listener().running.guard().is_some(), name: main_name(state), port, addresses: addresses(port) }
}

/// Start or stop listening, and remember it with the database so it starts again when the database opens.
pub fn set_listening(
    app: &AppHandle,
    on: bool,
    name: Option<String>,
    port: Option<u16>,
) -> Result<ListenStatus, String> {
    let state = app.state::<AppState>();
    if let Some(p) = port
        && p < 1024
    {
        return Err("Choose a port from 1024 to 65535 (7374 unless something else uses it)".into());
    }
    {
        let db = state.database.guard();
        let db = db.as_ref().ok_or("Open your database first")?;
        db.set_meta(LISTEN_KEY, if on { "1" } else { "" })?;
        if let Some(name) = name {
            db.set_meta(NAME_KEY, name.trim())?;
        }
        if let Some(port) = port {
            db.set_meta(PORT_KEY, &if port == PORT { String::new() } else { port.to_string() })?;
        }
    }
    if on {
        start(app)?;
        // A new name, on the same port: say it.
        let port = chosen_port(&state);
        if let Some(id) = this_id(&state) {
            name::advertise(&main_name(&state), &id, port);
        }
    } else {
        stop()
    }
    Ok(listen_status(&state))
}

/// After the database opens: listen if it was listening before.
pub fn autostart(app: &AppHandle) {
    let state = app.state::<AppState>();
    let on =
        state.database.guard().as_ref().and_then(|db| db.meta(LISTEN_KEY).ok().flatten()).is_some_and(|v| v == "1");
    if on {
        if let Err(e) = start(app) {
            eprintln!("Other devices: can't listen: {e}");
        }
    } else {
        stop();
    }
}

fn stop() {
    name::withdraw();
    if let Some((stop, _)) = listener().running.guard().take() {
        let _ = stop.send(true);
        crate::netlog::note("handoff", true, "Stopped listening for field loggers");
    }
}

/// Listen on the chosen port; already listening on another, move to it.
fn start(app: &AppHandle) -> Result<(), String> {
    let r = start_listening(app);
    if let Err(e) = &r {
        crate::netlog::note("handoff", false, e.clone());
    }
    r
}

fn start_listening(app: &AppHandle) -> Result<(), String> {
    let port = chosen_port(&app.state::<AppState>());
    let mut running = listener().running.guard();
    match running.as_ref() {
        Some((_, on)) if *on == port => return Ok(()),
        Some(_) => {
            if let Some((stop, _)) = running.take() {
                let _ = stop.send(true);
            }
        }
        None => {}
    }
    let tcp = std::net::TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("Can't listen on port {port} (is another program or QSOXchange using it?): {e}"))?;
    tcp.set_nonblocking(true).map_err(err)?;
    let udp = std::net::UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("Can't listen on port {port}: {e}"))?;
    udp.set_nonblocking(true).map_err(err)?;
    let (stop, stopped) = watch::channel(false);
    *running = Some((stop, port));
    crate::netlog::note("handoff", true, format!("Listening for field loggers on port {port}"));
    let state = app.state::<AppState>();
    if let Some(id) = this_id(&state) {
        name::advertise(&main_name(&state), &id, port);
    }
    tauri::async_runtime::spawn(serve_tcp(app.clone(), tcp, stopped.clone()));
    tauri::async_runtime::spawn(serve_udp(app.clone(), udp, stopped));
    Ok(())
}

async fn serve_udp(app: AppHandle, udp: std::net::UdpSocket, mut stopped: watch::Receiver<bool>) {
    let Ok(udp) = tokio::net::UdpSocket::from_std(udp) else {
        return;
    };
    let mut buf = [0u8; 64];
    loop {
        tokio::select! {
            got = udp.recv_from(&mut buf) => {
                let Ok((n, from)) = got else { continue };
                if &buf[..n] != FIND {
                    continue;
                }
                let state = app.state::<AppState>();
                let Some(id) = this_id(&state) else { continue };
                let answer = json!({ "qsoxchange": 1, "id": id, "name": main_name(&state), "port": chosen_port(&state) }).to_string();
                let _ = udp.send_to(answer.as_bytes(), from).await;
            }
            _ = stopped.changed() => break,
        }
    }
}

async fn serve_tcp(app: AppHandle, tcp: std::net::TcpListener, mut stopped: watch::Receiver<bool>) {
    let Ok(tcp) = tokio::net::TcpListener::from_std(tcp) else {
        return;
    };
    loop {
        tokio::select! {
            accepted = tcp.accept() => {
                let Ok((stream, _)) = accepted else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                tauri::async_runtime::spawn(session(app.clone(), stream));
            }
            _ = stopped.changed() => break,
        }
    }
}

type Ws<S> = tokio_tungstenite::WebSocketStream<S>;

async fn next_json<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    ws: &mut Ws<S>,
    wait: Duration,
) -> Option<Value> {
    loop {
        match tokio::time::timeout(wait, ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return serde_json::from_str(&t).ok(),
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
            _ => return None,
        }
    }
}

async fn send<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut Ws<S>, v: Value) {
    let _ = ws.send(Message::text(v.to_string())).await;
}

#[derive(Deserialize)]
struct PairAsk {
    device_id: String,
    name: String,
    public_key: String,
    /// The hash of the field logger's random number, revealed once it has the main logger's.
    commit: String,
}

/// One connection from a field logger: a pairing, or a hand-off.
async fn session(app: AppHandle, stream: tokio::net::TcpStream) {
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let Ok(Ok(mut ws)) =
        tokio::time::timeout(MESSAGE_WAIT, tokio_tungstenite::accept_async_with_config(stream, Some(config))).await
    else {
        return;
    };
    let Some(first) = next_json(&mut ws, MESSAGE_WAIT).await else {
        return;
    };
    let state = app.state::<AppState>();
    match first["type"].as_str() {
        Some("about") => {
            let id = this_id(&state).unwrap_or_default();
            send(&mut ws, json!({ "type": "about", "id": id, "name": main_name(&state) })).await;
        }
        Some("pair") => {
            let Ok(ask) = serde_json::from_value::<PairAsk>(first) else {
                return;
            };
            pair_session(&app, &mut ws, ask).await;
        }
        Some("hello") => handoff_session(&app, &mut ws, first).await,
        _ => {}
    }
    let _ = ws.close(None).await;
}

/// A pairing on the main logger: show the code, and pair once both people accept.
async fn pair_session<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    app: &AppHandle,
    ws: &mut Ws<S>,
    ask: PairAsk,
) {
    let state = app.state::<AppState>();
    let Some(desktop_id) = this_id(&state) else {
        return;
    };
    if ask.device_id.trim() == desktop_id {
        send(ws, json!({ "type": "refused", "why": handoff::SAME_DATABASE })).await;
        return;
    }
    let desktop_key = match state.database.guard().as_ref().map(handoff::desktop_key) {
        Some(Ok((_, public))) => public,
        _ => return,
    };
    let mine = nonce();
    send(ws, json!({ "type": "pair_code", "id": desktop_id, "name": main_name(&state), "public_key": desktop_key, "nonce": mine })).await;
    // Now the field logger reveals its number, which must be the one it committed to before it saw ours.
    let Some(reveal) = next_json(ws, MESSAGE_WAIT).await else {
        return;
    };
    let theirs = reveal["nonce"].as_str().unwrap_or_default();
    if reveal["type"] != "pair_reveal" || theirs.is_empty() || commit(theirs) != ask.commit {
        send(ws, json!({ "type": "refused", "why": "The pairing didn't check out: try again" })).await;
        return;
    }
    let code = code(&desktop_id, &ask.device_id, &ask.public_key, &desktop_key, theirs, &mine);

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    listener().answers.guard().insert(id, tx);
    let name: String = ask.name.chars().filter(|c| !c.is_control()).take(60).collect();
    let _ = app.emit(PAIR_REQUEST_EVENT, json!({ "id": id, "device_name": name, "code": code }));

    // Both answers, in either order, within the time allowed.
    let mut here: Option<bool> = None;
    let mut there: Option<bool> = None;
    let deadline = tokio::time::Instant::now() + PAIR_WAIT;
    let mut rx = rx;
    while here.is_none() || there.is_none() {
        if here == Some(false) || there == Some(false) {
            break;
        }
        tokio::select! {
            answer = &mut rx, if here.is_none() => here = Some(answer.unwrap_or(false)),
            msg = next_json(ws, PAIR_WAIT), if there.is_none() => {
                there = Some(msg.is_some_and(|m| m["type"] == "pair_accept"));
            }
            _ = tokio::time::sleep_until(deadline) => break,
        }
    }
    listener().answers.guard().remove(&id);
    if here == Some(true) && there == Some(true) {
        let paired = {
            let db = state.database.guard();
            match db.as_ref() {
                Some(db) => handoff::pair_device(db, &ask.device_id, &name, &ask.public_key),
                None => Err("No database is open".into()),
            }
        };
        // Closed once the pairing is kept, so a list read on hearing it has the new device.
        let _ = app.emit(PAIR_CLOSED_EVENT, json!({ "id": id, "paired": paired.is_ok() }));
        crate::netlog::note("handoff", paired.is_ok(), match &paired {
            Ok(()) => format!("Paired \"{name}\""),
            Err(e) => format!("Pairing \"{name}\" failed: {e}"),
        });
        match paired {
            Ok(()) => send(ws, json!({ "type": "paired" })).await,
            Err(e) => send(ws, json!({ "type": "refused", "why": e })).await,
        }
    } else {
        let _ = app.emit(PAIR_CLOSED_EVENT, json!({ "id": id, "paired": false }));
        let why = if here == Some(false) {
            "The main logger refused the pairing"
        } else if there == Some(false) {
            "Refused on this computer"
        } else {
            "Nobody accepted in time"
        };
        crate::netlog::note("handoff", false, format!("Pairing \"{name}\": {why}"));
        send(ws, json!({ "type": "refused", "why": why })).await;
    }
}

/// The person at the main logger accepts or refuses a pairing.
pub fn answer(id: u64, accept: bool) {
    if let Some(tx) = listener().answers.guard().remove(&id) {
        let _ = tx.send(accept);
    }
}

/// A hand-off: prove this is the main logger, agree a key with the field logger, and take the sealed hand-off.
async fn handoff_session<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    app: &AppHandle,
    ws: &mut Ws<S>,
    hello: Value,
) {
    let state = app.state::<AppState>();
    let device_id = hello["device_id"].as_str().unwrap_or_default();
    let their_eph = hello["eph"].as_str().unwrap_or_default().to_string();
    // What to say, worked out before anything is sent: the database isn't held across a wait.
    let keys: Result<(String, String), &str> = {
        let db = state.database.guard();
        match db.as_ref() {
            None => Err("The main logger has no database open"),
            Some(db) => match handoff::device_key(db, device_id) {
                Ok(Some(device)) => handoff::desktop_key(db)
                    .map(|(key, _)| (key, device))
                    .map_err(|_| "The main logger's key is damaged"),
                _ => Err("The main logger doesn't know this computer: pair it again"),
            },
        }
    };
    let (key, device_key) = match keys {
        Ok(keys) => keys,
        Err(why) => {
            send(ws, json!({ "type": "refused", "why": why })).await;
            return;
        }
    };
    let Ok(eph) = seal::Eph::new() else { return };
    let mine = eph.public();
    let Ok(sig) = handoff::sign(&key, &hello_message(&their_eph, &mine)) else {
        return;
    };
    send(ws, json!({ "type": "hello", "eph": mine, "sig": sig })).await;
    // The field logger's ID goes in the open, so it alone proves nothing: it signs both one-off keys with its own key,
    // as paired. A hand-off is signed besides, but a list isn't, so nothing is taken until this checks out.
    let Some(proof) = next_json(ws, MESSAGE_WAIT).await else {
        return;
    };
    if proof["type"] != "proof"
        || !handoff::verify(&device_key, &proof_message(&their_eph, &mine), proof["sig"].as_str().unwrap_or_default())
    {
        send(ws, json!({ "type": "refused", "why": "This computer couldn't show it's the one paired: pair it again" })).await;
        return;
    }
    let Ok(mut channel) = eph.channel(&their_eph, false) else {
        return;
    };
    // A hand-off, or the lists both keep (each newer one to the other), or both, until the field logger is done.
    for _ in 0..MAX_ASKS {
        let Some(msg) = hear(ws, &mut channel, MESSAGE_WAIT).await else {
            return;
        };
        match msg["type"].as_str().unwrap_or_default() {
            "handoff" => {
                let answer = take(app, msg["text"].as_str().unwrap_or_default());
                say(ws, &mut channel, &answer).await;
            }
            "lists" => {
                // What this computer has newer goes back, one list to a message.
                let coming = lists::newer_here(&state, &msg["have"]);
                say(ws, &mut channel, &json!({ "type": "lists", "have": lists::have(&state), "coming": coming })).await;
                for name in coming {
                    let (text, updated) = lists::read(&state, name).unwrap_or_default();
                    say(ws, &mut channel, &json!({ "type": "list", "name": name, "updated": updated, "text": text })).await;
                }
            }
            "chat_keys" => {
                // The keys the chat server gave this station's callsigns, so the field logger can chat as the same
                // station: one key a callsign, kept on whichever device registered it first. Any the field logger has
                // and this computer doesn't (it registered first) are kept here too.
                let keys = {
                    let mut s = state.settings.guard();
                    if merge_chat_keys(&mut s.chat.keys, &msg["keys"], false) > 0 {
                        let _ = s.save(&state.settings_path);
                    }
                    s.chat.keys.clone()
                };
                say(ws, &mut channel, &json!({ "type": "chat_keys", "keys": keys })).await;
            }
            "peers" => {
                // The other field loggers paired with this computer, for sharing an activation in the field (#47).
                let peers = state.database.guard().as_ref().map(|db| crate::field_share::for_field_logger(db, device_id).unwrap_or_default()).unwrap_or_default();
                say(ws, &mut channel, &json!({ "type": "peers", "peers": peers })).await;
            }
            "list" => {
                let name = msg["name"].as_str().unwrap_or_default();
                let took = lists::install(
                    &state,
                    name,
                    msg["text"].as_str().unwrap_or_default(),
                    msg["updated"].as_str().unwrap_or_default(),
                );
                crate::netlog::note("handoff", took.is_ok(), match &took {
                    Ok(true) => {
                        let _ = app.emit(LISTS_EVENT, json!({ "got": [lists::label(name)] }));
                        format!("A newer {} from a field logger: kept", lists::label(name))
                    }
                    Ok(false) => format!("The {} from a field logger is no newer: left", lists::label(name)),
                    Err(e) => format!("The {} from a field logger wasn't kept: {e}", lists::label(name)),
                });
                say(ws, &mut channel, &json!({ "type": "ok" })).await;
            }
            _ => {
                say(ws, &mut channel, &json!({ "type": "error", "why": "The main logger didn't understand that" })).await;
                return;
            }
        }
    }
}

/// Send one sealed message.
async fn say<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut Ws<S>, channel: &mut seal::Channel, v: &Value) {
    send(ws, json!({ "type": "sealed", "data": channel.seal(v.to_string().as_bytes()) })).await;
}

/// The next sealed message, opened; None if the other end has gone, or it doesn't open.
async fn hear<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    ws: &mut Ws<S>,
    channel: &mut seal::Channel,
    wait: Duration,
) -> Option<Value> {
    let sealed = next_json(ws, wait).await?;
    let plain = channel.open(sealed["data"].as_str()?).ok()?;
    serde_json::from_slice(&plain).ok()
}

/// Take a hand-off sent over the network: into the log its log went to before, or a new one the first time.
fn take(app: &AppHandle, text: &str) -> Value {
    let state = app.state::<AppState>();
    let first_time = {
        let db = state.database.guard();
        match db.as_ref().map(|db| handoff::inspect(db, text)) {
            None => {
                return json!({ "type": "error", "why": "The main logger has no database open" });
            }
            Some(Err(e)) => {
                if let Some(db) = db.as_ref() {
                    handoff::record(
                        db,
                        handoff::HistoryEntry {
                            network: true,
                            other: handoff::inspect_device_name(text),
                            log_name: handoff::inspect_log_name(text),
                            problem: e.clone(),
                            ..Default::default()
                        },
                    );
                }
                return json!({ "type": "error", "why": e });
            }
            Some(Ok(i)) => i.log_id.is_none().then_some(i),
        }
    };
    let into = first_time.as_ref().map(|_| handoff::Destination::NewLog);
    match crate::commands::take_handoff(app, &state, text, into, true) {
        Ok(r) => {
            let log_name = state
                .database
                .guard()
                .as_ref()
                .and_then(|db| db.read_log(r.received.log_id).ok())
                .map(|(_, _, name)| name)
                .unwrap_or_default();
            let device_name = handoff::inspect_device_name(text);
            let _ = app.emit(
                RECEIVED_EVENT,
                json!({
                    "device_name": device_name,
                    "log_id": r.received.log_id,
                    "log_name": log_name,
                    "added": r.received.added,
                    "repeats": r.received.repeats,
                    "new_log": first_time.is_some(),
                    "view": r.view,
                }),
            );
            json!({ "type": "received", "added": r.received.added, "repeats": r.received.repeats, "log_name": log_name })
        }
        Err(e) => json!({ "type": "error", "why": e }),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The field logger.

/// A main logger answering on the network.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    pub address: String,
    /// Its database's ID, to know it again at another address.
    #[serde(skip)]
    pub id: String,
}

/// This device's own address on the network, as the route to the internet goes (on a phone, its Wi-Fi's).
fn own_ipv4() -> Option<std::net::Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(a) if !a.is_unspecified() && !a.is_loopback() => Some(a),
        _ => None,
    }
}

/// Where to ask on `me`'s network (taken as a /24, as a home network nearly always is): its broadcast address first,
/// then, if that's answered by no one, every address on it in turn.
fn subnet(me: std::net::Ipv4Addr) -> (std::net::Ipv4Addr, Vec<std::net::Ipv4Addr>) {
    let [a, b, c, mine] = me.octets();
    let hosts = (1..=254u8).filter(|h| *h != mine).map(|h| std::net::Ipv4Addr::new(a, b, c, h)).collect();
    (std::net::Ipv4Addr::new(a, b, c, 255), hosts)
}

/// The main loggers on the home network, asked by name (mDNS, on any port) and by broadcast at once: whoever answers
/// by name, and whoever answers a broadcast within a moment, and if no one does, whoever
/// answers when each address on the network is asked. A phone's broadcast to 255.255.255.255 often never reaches the
/// Wi-Fi (Android sends it by the mobile network, or not at all), and some routers pass no broadcasts between devices:
/// the network's own broadcast address (10.43.10.255), then each address, find the main logger all the same.
pub async fn find() -> Result<Vec<Found>, String> {
    let (broadcast, named) = tokio::join!(find_by_broadcast(), name::browse(FIND_WAIT));
    let mut found = broadcast.unwrap_or_default();
    for f in named {
        // The same main logger answering both ways: once.
        if !found.iter().any(|g| g.address == f.address || (!f.id.is_empty() && g.id == f.id)) {
            found.push(f);
        }
    }
    Ok(found)
}

async fn find_by_broadcast() -> Result<Vec<Found>, String> {
    let udp = tokio::net::UdpSocket::bind("0.0.0.0:0").await.map_err(err)?;
    udp.set_broadcast(true).map_err(err)?;
    let me = own_ipv4();
    let _ = udp.send_to(FIND, ("255.255.255.255", PORT)).await;
    if let Some(me) = me {
        let _ = udp.send_to(FIND, (subnet(me).0, PORT)).await;
    }
    // This computer too, for trying both ends on one machine.
    let _ = udp.send_to(FIND, ("127.0.0.1", PORT)).await;
    let mut found: Vec<Found> = Vec::new();
    listen_for(&udp, &mut found, Duration::from_millis(1200)).await;
    // No one but this computer (or no one at all): each address on the network, asked in turn.
    if found.iter().all(|f| f.address.starts_with("127.")) {
        if let Some(me) = me {
            for host in subnet(me).1 {
                let _ = udp.send_to(FIND, (host, PORT)).await;
            }
            listen_for(&udp, &mut found, Duration::from_millis(1500)).await;
        }
    }
    Ok(found)
}

/// The answers that come in on `udp` within `wait`, added to `found` (each main logger once).
async fn listen_for(udp: &tokio::net::UdpSocket, found: &mut Vec<Found>, wait: Duration) {
    let mut buf = [0u8; 512];
    let until = tokio::time::Instant::now() + wait;
    while let Ok(Ok((n, from))) = tokio::time::timeout_at(until, udp.recv_from(&mut buf)).await {
        let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else {
            continue;
        };
        if v["qsoxchange"] != 1 {
            continue;
        }
        let port = v["port"].as_u64().unwrap_or(PORT as u64);
        let address = if port == PORT as u64 { from.ip().to_string() } else { format!("{}:{port}", from.ip()) };
        let name = v["name"].as_str().unwrap_or("Main logger").chars().take(60).collect();
        let id = v["id"].as_str().unwrap_or_default().to_string();
        // The same main logger answering twice (on its address and on 127.0.0.1) is listed once, by its address.
        if !found.iter().any(|f| f.address == address) {
            found.push(Found { name, address, id });
        }
    }
}

fn url(address: &str) -> String {
    let a = address.trim().trim_start_matches("ws://").trim_end_matches('/');
    let has_port = a.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) && !a.ends_with(']');
    if has_port { format!("ws://{a}") } else { format!("ws://{a}:{PORT}") }
}

type Client = Ws<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(address: &str) -> Result<Client, String> {
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    match tokio::time::timeout(
        Duration::from_secs(8),
        tokio_tungstenite::connect_async_with_config(url(address), Some(config), false),
    )
    .await
    {
        Ok(Ok((ws, _))) => Ok(ws),
        _ => Err(format!("Can't reach the main logger at {address}: is it on, with Other devices listening?")),
    }
}

/// A pairing under way on the field logger: the connection, kept until both people have answered.
struct Pairing {
    ws: Client,
    address: String,
    desktop_id: String,
    desktop_name: String,
    desktop_key: String,
    device_name: String,
    key: String,
}

fn pairing() -> &'static tokio::sync::Mutex<Option<Pairing>> {
    static P: OnceLock<tokio::sync::Mutex<Option<Pairing>>> = OnceLock::new();
    P.get_or_init(|| tokio::sync::Mutex::new(None))
}

/// The code to compare, and the main logger's name.
#[derive(Serialize)]
pub struct PairCode {
    pub code: String,
    pub desktop_name: String,
}

/// Ask the main logger at `address` to pair: returns the code both screens show.
pub async fn pair_start(state: &AppState, address: &str, device_name: &str) -> Result<PairCode, String> {
    let device_name = device_name.trim();
    if device_name.is_empty() {
        return Err("Give this computer a name, such as Field laptop".into());
    }
    let device_id = this_id(state).ok_or("Open your database first")?;
    let (key, public_key) = handoff::new_key()?;
    let mine = nonce();
    let mut ws = connect(address).await?;
    send(&mut ws, json!({ "type": "pair", "device_id": device_id, "name": device_name, "public_key": public_key, "commit": commit(&mine) })).await;
    let reply = next_json(&mut ws, MESSAGE_WAIT).await.ok_or("The main logger didn't answer")?;
    if reply["type"] != "pair_code" {
        return Err(reply["why"].as_str().unwrap_or("The main logger didn't take the pairing").to_string());
    }
    let desktop_id = reply["id"].as_str().unwrap_or_default().to_string();
    if desktop_id == device_id {
        return Err(handoff::SAME_DATABASE.into());
    }
    let desktop_name = reply["name"]
        .as_str()
        .unwrap_or("Main logger")
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect::<String>();
    let desktop_key = reply["public_key"].as_str().unwrap_or_default().to_string();
    let theirs = reply["nonce"].as_str().unwrap_or_default();
    if desktop_key.is_empty() || theirs.is_empty() {
        return Err("That main logger is an older QSOXchange: update it first".into());
    }
    // Only now, having its number, reveal ours.
    send(&mut ws, json!({ "type": "pair_reveal", "nonce": mine })).await;
    let code = code(&desktop_id, &device_id, &public_key, &desktop_key, &mine, theirs);
    *pairing().lock().await = Some(Pairing {
        ws,
        address: address.trim().to_string(),
        desktop_id,
        desktop_name: desktop_name.clone(),
        desktop_key,
        device_name: device_name.to_string(),
        key,
    });
    Ok(PairCode { code, desktop_name })
}

/// The person at the field logger accepts (or refuses) the code: once the main logger has too, they're paired.
pub async fn pair_finish(state: &AppState, accept: bool) -> Result<String, String> {
    let Some(mut p) = pairing().lock().await.take() else {
        return Err("No pairing is under way".into());
    };
    send(&mut p.ws, json!({ "type": if accept { "pair_accept" } else { "pair_refuse" } })).await;
    if !accept {
        let _ = p.ws.close(None).await;
        return Err("Pairing cancelled".into());
    }
    let reply = next_json(&mut p.ws, PAIR_WAIT).await.ok_or("The main logger didn't answer in time")?;
    let _ = p.ws.close(None).await;
    if reply["type"] != "paired" {
        return Err(reply["why"].as_str().unwrap_or("The main logger refused the pairing").to_string());
    }
    let db = state.database.guard();
    let db = db.as_ref().ok_or("Open your database first")?;
    handoff::set_paired_with(
        db,
        &handoff::PairedWith {
            desktop_id: p.desktop_id,
            desktop_name: p.desktop_name.clone(),
            device_name: p.device_name,
            key: p.key,
            address: p.address,
            desktop_key: p.desktop_key,
            paired: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        },
    )?;
    Ok(p.desktop_name)
}

/// What the main logger did with a hand-off sent to it.
#[derive(Serialize, Debug)]
pub struct Sent {
    pub added: u64,
    pub repeats: u64,
    pub log_name: String,
}

/// Send a hand-off to the main logger this computer is paired with: sealed, to the main logger only.
pub async fn send_handoff(state: &AppState, paired: &handoff::PairedWith, device_id: &str, text: String) -> Result<Sent, String> {
    let (mut ws, mut channel) = open_session(state, paired, device_id).await?;
    say(&mut ws, &mut channel, &json!({ "type": "handoff", "text": text })).await;
    let reply = hear(&mut ws, &mut channel, Duration::from_secs(120)).await.ok_or("The main logger didn't answer")?;
    let _ = ws.close(None).await;
    match reply["type"].as_str() {
        Some("received") => Ok(Sent {
            added: reply["added"].as_u64().unwrap_or(0),
            repeats: reply["repeats"].as_u64().unwrap_or(0),
            log_name: reply["log_name"].as_str().unwrap_or_default().to_string(),
        }),
        _ => Err(reply["why"].as_str().unwrap_or("The main logger didn't take it").to_string()),
    }
}

/// The lists brought over each way by `sync_lists`, by name ("country file").
#[derive(Serialize, Debug, Default)]
pub struct Synced {
    pub got: Vec<String>,
    pub gave: Vec<String>,
    /// How many other field loggers the main logger vouched for, to share an activation with (#47).
    pub peers: usize,
    /// How many chat keys came from the main logger (new, or in place of this device's).
    pub chat_keys: usize,
}

/// Bring this computer's lists and the main logger's level: each newer one to the other.
pub async fn sync_lists(state: &AppState, paired: &handoff::PairedWith, device_id: &str) -> Result<Synced, String> {
    let (mut ws, mut channel) = open_session(state, paired, device_id).await?;
    let mut out = Synced::default();
    say(&mut ws, &mut channel, &json!({ "type": "lists", "have": lists::have(state) })).await;
    let reply = hear(&mut ws, &mut channel, MESSAGE_WAIT).await.ok_or("The main logger didn't answer")?;
    if reply["type"] != "lists" {
        return Err(reply["why"].as_str().unwrap_or("The main logger doesn't share its lists").to_string());
    }
    let coming = reply["coming"].as_array().cloned().unwrap_or_default();
    for _ in &coming {
        let list = hear(&mut ws, &mut channel, LIST_WAIT).await.ok_or("The main logger stopped partway through its lists")?;
        let name = list["name"].as_str().unwrap_or_default();
        let text = list["text"].as_str().unwrap_or_default();
        match lists::install(state, name, text, list["updated"].as_str().unwrap_or_default()) {
            Ok(true) => out.got.push(lists::label(name).to_string()),
            Ok(false) => {}
            Err(e) => crate::netlog::note("handoff", false, format!("The {} from the main logger wasn't kept: {e}", lists::label(name))),
        }
    }
    for name in lists::newer_here(state, &reply["have"]) {
        let Some((text, updated)) = lists::read(state, name) else { continue };
        say(&mut ws, &mut channel, &json!({ "type": "list", "name": name, "updated": updated, "text": text })).await;
        if hear(&mut ws, &mut channel, LIST_WAIT).await.is_some_and(|r| r["type"] == "ok") {
            out.gave.push(lists::label(name).to_string());
        }
    }
    // The other field loggers paired with the main logger, kept for sharing an activation with them in the field
    // (#47). Asked last: a main logger before 26.12.47 doesn't know it, says so, and ends the session.
    say(&mut ws, &mut channel, &json!({ "type": "peers" })).await;
    if let Some(reply) = hear(&mut ws, &mut channel, MESSAGE_WAIT).await
        && reply["type"] == "peers"
        && let Ok(peers) = serde_json::from_value::<Vec<crate::field_share::Peer>>(reply["peers"].clone())
        && let Some(db) = state.database.guard().as_ref()
    {
        out.peers = peers.len();
        if let Err(e) = crate::field_share::set_peers(db, &peers) {
            crate::netlog::note("handoff", false, format!("The other field loggers weren't kept: {e}"));
        }
    }
    // The chat server's keys for the station's callsigns, each way: the main logger's are the ones taken here. Asked
    // after the peers, as a main logger before 26.12.49 ends the session at a question it doesn't know.
    let mine = state.settings.guard().chat.keys.clone();
    say(&mut ws, &mut channel, &json!({ "type": "chat_keys", "keys": mine })).await;
    if let Some(reply) = hear(&mut ws, &mut channel, MESSAGE_WAIT).await
        && reply["type"] == "chat_keys"
    {
        let mut s = state.settings.guard();
        out.chat_keys = merge_chat_keys(&mut s.chat.keys, &reply["keys"], true);
        if out.chat_keys > 0
            && let Err(e) = s.save(&state.settings_path)
        {
            crate::netlog::note("handoff", false, format!("The chat keys from the main logger weren't kept: {e}"));
            out.chat_keys = 0;
        }
    }
    let _ = ws.close(None).await;
    Ok(out)
}

/// The most chat keys taken from the other device, and the longest key and name: a server's keys are short.
const MAX_CHAT_KEYS: usize = 50;
const MAX_CHAT_KEY: usize = 128;
const MAX_CHAT_KEY_NAME: usize = 300;

/// Chat keys from the other device (`server|CALL` to key) into `keys`: new ones always, and ones already here only
/// when `replace` (the main logger's are the station's). How many changed.
fn merge_chat_keys(keys: &mut std::collections::BTreeMap<String, String>, incoming: &Value, replace: bool) -> usize {
    let Some(incoming) = incoming.as_object() else { return 0 };
    let mut changed = 0;
    for (name, key) in incoming.iter().take(MAX_CHAT_KEYS) {
        let Some(key) = key.as_str().filter(|k| !k.is_empty() && k.len() <= MAX_CHAT_KEY) else { continue };
        // Only a name as the chat keeps them: a server, a bar, a callsign.
        let Some((server, call)) = name.split_once('|').filter(|_| name.len() <= MAX_CHAT_KEY_NAME) else { continue };
        if server.is_empty() || call.is_empty() || call.contains('|') {
            continue;
        }
        let name = crate::settings::ChatConfig::key_name(server, call);
        match keys.get(&name) {
            Some(have) if have == key || !replace => {}
            _ => {
                keys.insert(name, key.to_string());
                changed += 1;
            }
        }
    }
    changed
}

/// Connect to the main logger this computer is paired with, check it's that one, and open the sealed channel.
async fn open_session(
    state: &AppState,
    paired: &handoff::PairedWith,
    device_id: &str,
) -> Result<(Client, seal::Channel), String> {
    if paired.address.trim().is_empty() || paired.desktop_key.is_empty() {
        return Err("This computer was paired with a file, so it can't send over the network: pair it again in Settings › Other devices".into());
    }
    // Not at its old address (a new one from the router, say): look for it by its name and ID. The new address is
    // kept only once whatever answers there has shown the main logger's key (below): the ID is announced to the whole
    // network, so anything on it could claim it, and keeping that address would leave this computer going back to it.
    let mut moved_to: Option<String> = None;
    let mut ws = match connect(&paired.address).await {
        Ok(ws) => ws,
        Err(e) => {
            let moved = find().await.unwrap_or_default().into_iter().find(|f| !f.id.is_empty() && f.id == paired.desktop_id);
            let Some(moved) = moved.filter(|m| m.address != paired.address) else { return Err(e) };
            let ws = connect(&moved.address).await?;
            moved_to = Some(moved.address);
            ws
        }
    };
    let at = moved_to.as_deref().unwrap_or(&paired.address);
    let eph = seal::Eph::new()?;
    let mine = eph.public();
    send(&mut ws, json!({ "type": "hello", "device_id": device_id, "eph": mine })).await;
    let hello = next_json(&mut ws, MESSAGE_WAIT).await.ok_or("The main logger didn't answer")?;
    if hello["type"] != "hello" {
        return Err(hello["why"].as_str().unwrap_or("The main logger didn't take it").to_string());
    }
    let theirs = hello["eph"].as_str().unwrap_or_default();
    if !handoff::verify(&paired.desktop_key, &hello_message(&mine, theirs), hello["sig"].as_str().unwrap_or_default()) {
        return Err(format!("Whatever answered at {at} isn't the main logger this computer paired with"));
    }
    // It's the main logger: where it is now is kept.
    if let Some(address) = &moved_to {
        if let Some(db) = state.database.guard().as_ref() {
            let mut now = paired.clone();
            now.address = address.clone();
            let _ = handoff::set_paired_with(db, &now);
        }
        crate::netlog::note(
            "handoff",
            true,
            format!("\"{}\" moved from {} to {address}: found it there", paired.desktop_name, paired.address),
        );
    }
    // And this computer shows the main logger it's the one paired.
    let proof = handoff::sign(&paired.key, &proof_message(&mine, theirs))?;
    send(&mut ws, json!({ "type": "proof", "sig": proof })).await;
    let channel = eph.channel(theirs, true)?;
    Ok((ws, channel))
}

/// One step of checking the connection to a main logger: what was tried, whether it worked (None for a note, not a
/// test), and what it means.
#[derive(Serialize, Debug)]
pub struct Check {
    pub step: String,
    pub ok: Option<bool>,
    pub detail: String,
}

fn step(out: &mut Vec<Check>, step: &str, ok: Option<bool>, detail: impl Into<String>) {
    out.push(Check { step: step.into(), ok, detail: detail.into() });
}

/// The host and port in an address typed or remembered ("192.168.1.20", "shack-pc:7400", "[fd00::1]:7374").
fn host_port(address: &str) -> (String, u16) {
    let a = address.trim().trim_start_matches("ws://").trim_end_matches('/');
    if let Some((h, p)) = a.rsplit_once(':')
        && let Ok(p) = p.parse::<u16>()
        && (!h.contains(':') || h.ends_with(']'))
    {
        return (h.trim_matches(['[', ']']).to_string(), p);
    }
    (a.trim_matches(['[', ']']).to_string(), PORT)
}

/// On a field logger: check, step by step, whether the main logger at `address` (or the one this computer is
/// paired with) can be reached, and say what's wrong if not. Stops at the first step that fails.
pub async fn check(state: &AppState, address: Option<String>) -> Vec<Check> {
    let mut out = Vec::new();
    let paired = state.database.guard().as_ref().and_then(|db| handoff::paired_with(db).ok().flatten());
    let address = address.filter(|a| !a.trim().is_empty()).or_else(|| paired.as_ref().map(|p| p.address.clone()));
    let Some(address) = address.filter(|a| !a.trim().is_empty()) else {
        step(&mut out, "Which main logger", Some(false), "Type the main logger's address (it shows it under Settings › Other devices), such as 192.168.1.20.");
        return out;
    };
    let (host, port) = host_port(&address);

    // 1. This computer on a network.
    let mine = addresses(PORT).into_iter().next();
    match &mine {
        Some(ip) => step(&mut out, "This computer is on a network", Some(true), format!("Its address is {ip}.")),
        None => {
            step(&mut out, "This computer is on a network", Some(false), "It doesn't seem to be on any network. Connect to Wi-Fi or a cable (the same network as the main logger, or a VPN such as Tailscale that reaches it), then check again.");
            return out;
        }
    }

    // 2. The address.
    let target = match tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host.as_str(), port))).await {
        Ok(Ok(mut found)) => found.next(),
        _ => None,
    };
    let Some(target) = target else {
        step(&mut out, &format!("Find {host}"), Some(false), format!("This computer can't find “{host}”. Check the spelling, or use the main logger's number address (Settings › Other devices on the main logger shows it, such as 192.168.1.20)."));
        return out;
    };
    step(&mut out, &format!("Find {host}"), Some(true), format!("It's at {}.", target.ip()));

    // 3. The same network or not: a note, for why Find may not have found it.
    if let (Some(mine), std::net::IpAddr::V4(theirs)) = (mine.as_ref().and_then(|m| m.parse::<std::net::Ipv4Addr>().ok()), target.ip()) {
        let same = mine.octets()[..3] == theirs.octets()[..3];
        let note = if theirs.is_loopback() {
            "That's this computer itself.".to_string()
        } else if same {
            "Both look to be on the same network, so Find my main logger should find it too.".to_string()
        } else {
            format!("This computer ({mine}) and the main logger ({theirs}) look to be on different networks (such as separate VLANs, or over a VPN). That's fine, but Find my main logger can't see across networks: type the address, as here. A router or firewall between the networks must let TCP port {port} through to the main logger.")
        };
        step(&mut out, "Same network?", None, note);
    }

    // 4. TCP to the port.
    match tokio::time::timeout(Duration::from_secs(6), tokio::net::TcpStream::connect(target)).await {
        Ok(Ok(_)) => step(&mut out, &format!("Connect to port {port} (TCP)"), Some(true), "The main logger's port is open."),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            step(&mut out, &format!("Connect to port {port} (TCP)"), Some(false), format!("The computer at {} answered, but nothing is listening on port {port}. On the main logger: is QSOXchange running, with your database open? In Settings › Other devices, is “Let my field loggers pair and send here” ticked, and is its port {port}?", target.ip()));
            return out;
        }
        Ok(Err(e)) => {
            step(&mut out, &format!("Connect to port {port} (TCP)"), Some(false), format!("This computer couldn't get there ({e}). Check that both are on a network that reaches the other, and the address is right."));
            return out;
        }
        Err(_) => {
            step(&mut out, &format!("Connect to port {port} (TCP)"), Some(false), format!("No answer at all from {}. Either the address is wrong, the main logger is off or asleep, or a firewall is quietly dropping port {port}: the main logger's own firewall (most often), or a router between networks. See “Firewall help” below.", target.ip()));
            return out;
        }
    }

    // 5. QSOXchange, and the one paired with.
    let url_address = format!("{}:{port}", if target.is_ipv6() { format!("[{}]", target.ip()) } else { target.ip().to_string() });
    let about = match connect(&url_address).await {
        Ok(mut ws) => {
            send(&mut ws, json!({ "type": "about" })).await;
            let a = next_json(&mut ws, Duration::from_secs(5)).await;
            let _ = ws.close(None).await;
            a
        }
        Err(_) => None,
    };
    match about.filter(|a| a["type"] == "about") {
        Some(a) => {
            let name = a["name"].as_str().unwrap_or("Main logger");
            let id = a["id"].as_str().unwrap_or_default();
            match paired.as_ref().filter(|p| !p.desktop_id.is_empty()) {
                Some(p) if p.desktop_id != id => {
                    step(&mut out, "It's your main logger", Some(false), format!("“{name}” answered, but it isn't the main logger this computer paired with (“{}”): it has another database open, or it's another computer. Open the right database there, or pair again.", p.desktop_name));
                    return out;
                }
                Some(_) => step(&mut out, "It's your main logger", Some(true), format!("“{name}” answered: the one this computer is paired with.")),
                None => step(&mut out, "It's QSOXchange", Some(true), format!("“{name}” answered. You can pair with it.")),
            }
        }
        None => {
            step(&mut out, "It's QSOXchange", Some(false), format!("Something answered on port {port}, but not QSOXchange. Another program may use that port: on the main logger, choose another port in Settings › Other devices, and use it here (address:port)."));
            return out;
        }
    }

    // 6. Find (UDP): only matters for finding it by name.
    let udp_ok = async {
        let udp = tokio::net::UdpSocket::bind(if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" }).await.ok()?;
        udp.send_to(FIND, target).await.ok()?;
        let mut buf = [0u8; 512];
        tokio::time::timeout(Duration::from_secs(2), udp.recv_from(&mut buf)).await.ok()?.ok()
    }
    .await
    .is_some();
    if udp_ok {
        step(&mut out, &format!("Find on port {port} (UDP)"), Some(true), "Find my main logger can hear it too, on the same network.");
    } else {
        step(&mut out, &format!("Find on port {port} (UDP)"), None, format!("Find didn't get an answer over UDP port {port}. Sending works without it; only finding the main logger by name needs it. To fix, allow UDP {port} as well as TCP on the main logger's firewall."));
    }
    step(&mut out, "All set", Some(true), "Pairing and sending should work.");
    out
}

/// The hand-off part of the diagnostics report: what this computer is (main logger, field logger), how it's set
/// up, who it's paired with and the latest hand-offs. No key of any kind, public or private, goes in it.
pub fn report(state: &AppState) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let l = listen_status(state);
    let _ = writeln!(out, "Main logger     {}", if l.on { "listening" } else { "not listening (switch off)" });
    let _ = writeln!(out, "  Name          {}", l.name);
    let _ = writeln!(out, "  Port          {} (TCP and UDP){}", l.port, if l.port == PORT { "" } else { ", chosen" });
    let _ = writeln!(out, "  Addresses     {}", if l.addresses.is_empty() { "none found".to_string() } else { l.addresses.join(", ") });
    let db = state.database.guard();
    let Some(db) = db.as_ref() else {
        let _ = writeln!(out, "No database open");
        return out;
    };
    let _ = writeln!(out, "This database  {}", db.origin());
    match handoff::paired_devices(db) {
        Ok(devices) if devices.is_empty() => {
            let _ = writeln!(out, "Field loggers paired here: none");
        }
        Ok(devices) => {
            let _ = writeln!(out, "Field loggers paired here:");
            for d in devices {
                let state = d.unpaired.map_or("paired".to_string(), |u| format!("unpaired {u}"));
                let _ = writeln!(out, "  {} ({}), paired {}, {state}", d.name, d.id, d.paired);
            }
        }
        Err(e) => {
            let _ = writeln!(out, "Field loggers: can't read: {e}");
        }
    }
    match handoff::paired_with(db) {
        Ok(Some(p)) => {
            let how = if p.desktop_key.is_empty() { "by file" } else { "over the network" };
            let at = if p.address.is_empty() { "no address (paired by file)".to_string() } else { p.address.clone() };
            let _ = writeln!(
                out,
                "This field logger: \"{}\", paired {how} {} with \"{}\" ({}) at {at}",
                p.device_name, p.paired, p.desktop_name, if p.desktop_id.is_empty() { "?" } else { &p.desktop_id }
            );
        }
        Ok(None) => {
            let _ = writeln!(out, "This field logger: not paired with a main logger");
        }
        Err(e) => {
            let _ = writeln!(out, "This field logger: can't read: {e}");
        }
    }
    let _ = writeln!(out, "Latest hand-offs (newest first):");
    match handoff::history(db, 20) {
        Ok(h) if h.is_empty() => {
            let _ = writeln!(out, "  (none)");
        }
        Ok(h) => {
            for e in h {
                let what = if e.sent { "sent" } else { "received" };
                let how = if e.network { "network" } else { "file" };
                let result = if !e.problem.is_empty() {
                    format!("FAILED: {}", e.problem)
                } else {
                    match (e.added, e.repeats, e.contacts) {
                        (Some(a), Some(r), _) => format!("{a} new, {r} already there"),
                        (_, _, Some(c)) => format!("{c} in the file"),
                        _ => String::new(),
                    }
                };
                let _ = writeln!(out, "  {}  {what} by {how}, {}, \"{}\": {result}", e.at, e.other, e.log_name);
            }
        }
        Err(e) => {
            let _ = writeln!(out, "  can't read: {e}");
        }
    }
    out
}

/// This computer's hand-off keys (the private ones, and the public ones too), for the report to be sure to leave out.
pub fn secrets(state: &AppState) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(db) = state.database.guard().as_ref() {
        if let Ok(Some(p)) = handoff::paired_with(db) {
            out.push(p.key);
            out.push(p.desktop_key);
        }
        if let Ok(Some(k)) = db.meta("handoff_desktop_key") {
            out.push(k);
        }
        if let Ok(devices) = handoff::device_keys(db) {
            out.extend(devices);
        }
    }
    out.retain(|k| k.len() >= 16);
    out
}

/// Finding the main logger by its name, with mDNS (DNS-SD), as printers are found: it says "_qsoxchange._tcp" with
/// its name, port and database ID, and a field logger asks who's there. It works on any port, and finds the main
/// logger again if the router has given it a new address. Phones only hear it while they hold a multicast lock
/// (`MainActivity`).
mod name {
    use super::Found;
    use crate::lock::LockExt;
    use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    const SERVICE: &str = "_qsoxchange._tcp.local.";

    /// The daemon, started when first needed, and the full name of what this computer says, if anything.
    fn daemon() -> &'static Mutex<(Option<ServiceDaemon>, Option<String>)> {
        static D: OnceLock<Mutex<(Option<ServiceDaemon>, Option<String>)>> = OnceLock::new();
        D.get_or_init(|| Mutex::new((None, None)))
    }

    fn running(slot: &mut Option<ServiceDaemon>) -> Option<ServiceDaemon> {
        if slot.is_none() {
            *slot = ServiceDaemon::new().map_err(|e| eprintln!("Other devices: no mDNS: {e}")).ok();
        }
        slot.clone()
    }

    /// The name as mDNS takes it: up to 63 bytes, the dots it can't hold as spaces.
    pub(super) fn instance(name: &str) -> String {
        let mut out = String::new();
        for c in name.trim().replace('.', " ").chars() {
            if out.len() + c.len_utf8() > 63 {
                break;
            }
            out.push(c);
        }
        if out.trim().is_empty() { "QSOXchange main logger".into() } else { out.trim().to_string() }
    }

    /// Say this computer is a main logger, with its name, ID and port; again with the new ones if they change.
    pub fn advertise(name: &str, id: &str, port: u16) {
        let mut d = daemon().guard();
        let Some(daemon) = running(&mut d.0) else { return };
        if let Some(old) = d.1.take() {
            let _ = daemon.unregister(&old);
        }
        // A host name of its own (the computer's may hold anything), from the database ID.
        let host = format!("qsoxchange-{}.local.", id.chars().filter(char::is_ascii_alphanumeric).take(12).collect::<String>());
        let props = [("id", id), ("name", name)];
        match ServiceInfo::new(SERVICE, &instance(name), &host, "", port, &props[..]) {
            Ok(info) => {
                let info = info.enable_addr_auto();
                let full = info.get_fullname().to_string();
                match daemon.register(info) {
                    Ok(()) => d.1 = Some(full),
                    Err(e) => crate::netlog::note("handoff", false, format!("Can't announce this main logger by name: {e}")),
                }
            }
            Err(e) => crate::netlog::note("handoff", false, format!("Can't announce this main logger by name: {e}")),
        }
    }

    /// Stop saying it.
    pub fn withdraw() {
        let mut d = daemon().guard();
        let old = d.1.take();
        if let (Some(daemon), Some(old)) = (d.0.as_ref(), old) {
            let _ = daemon.unregister(&old);
        }
    }

    /// The main loggers that answer by name within `wait`.
    pub async fn browse(wait: Duration) -> Vec<Found> {
        let daemon = running(&mut daemon().guard().0);
        let Some(daemon) = daemon else { return Vec::new() };
        let Ok(events) = daemon.browse(SERVICE) else { return Vec::new() };
        // Each main logger by its full name: its addresses can come in over several answers (loopback first, say),
        // so they're all gathered before one is chosen.
        let mut seen: Vec<(String, String, String, u16, Vec<std::net::Ipv4Addr>)> = Vec::new();
        let until = tokio::time::Instant::now() + wait;
        while let Ok(Ok(event)) = tokio::time::timeout_at(until, events.recv_async()).await {
            let ServiceEvent::ServiceResolved(s) = event else { continue };
            let id = s.txt_properties.get_property_val_str("id").unwrap_or_default().to_string();
            let name: String = s
                .txt_properties
                .get_property_val_str("name")
                .filter(|n| !n.trim().is_empty())
                .unwrap_or("Main logger")
                .chars()
                .take(60)
                .collect();
            let v4 = s.get_addresses_v4();
            match seen.iter_mut().find(|e| e.0 == s.fullname) {
                Some(e) => {
                    for ip in v4 {
                        if !e.4.contains(&ip) {
                            e.4.push(ip);
                        }
                    }
                    e.3 = s.port;
                }
                None => seen.push((s.fullname.clone(), name, id, s.port, v4.into_iter().collect())),
            }
        }
        let mut found: Vec<Found> = Vec::new();
        for (_, name, id, port, mut v4) in seen {
            // Its address on the network before loopback or a link-local one (this computer, or no router).
            v4.sort_by_key(|ip| (ip.is_loopback(), ip.is_link_local(), *ip));
            let Some(ip) = v4.first() else { continue };
            let address = if port == super::PORT { ip.to_string() } else { format!("{ip}:{port}") };
            if !found.iter().any(|f| f.address == address) {
                found.push(Found { name, address, id });
            }
        }
        let _ = daemon.stop_browse(SERVICE);
        found
    }
}

/// The sealed connection for a hand-off: one-off X25519 keys, and ChaCha20-Poly1305 with a key from both.
mod seal {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as B64;
    use ring::{aead, agreement, hkdf, rand::SystemRandom};

    const NO_KEY: &str = "Couldn't make a key for the connection";

    /// A one-off key, for one connection.
    pub struct Eph {
        key: agreement::EphemeralPrivateKey,
        public: Vec<u8>,
    }

    impl Eph {
        pub fn new() -> Result<Self, String> {
            let key = agreement::EphemeralPrivateKey::generate(&agreement::X25519, &SystemRandom::new())
                .map_err(|_| NO_KEY.to_string())?;
            let public = key.compute_public_key().map_err(|_| NO_KEY.to_string())?.as_ref().to_vec();
            Ok(Self { key, public })
        }

        pub fn public(&self) -> String {
            B64.encode(&self.public)
        }

        /// The connection's key, from this one-off key and the other side's. The field logger starts it.
        pub fn channel(self, theirs: &str, field_computer: bool) -> Result<Channel, String> {
            let theirs = B64.decode(theirs.trim()).map_err(|_| "The other side's key is damaged".to_string())?;
            let (first, second) = if field_computer { (&self.public, &theirs) } else { (&theirs, &self.public) };
            let salt = [first.as_slice(), second.as_slice()].concat();
            let key = agreement::agree_ephemeral(
                self.key,
                &agreement::UnparsedPublicKey::new(&agreement::X25519, &theirs),
                |shared| {
                    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(shared);
                    prk.expand(&[b"qsoxchange-handoff-1"], &aead::CHACHA20_POLY1305).map(aead::UnboundKey::from)
                },
            )
            .map_err(|_| "The other side's key doesn't work".to_string())?
            .map_err(|_| NO_KEY.to_string())?;
            Ok(Channel {
                key: aead::LessSafeKey::new(key),
                mine: if field_computer { 1 } else { 2 },
                sent: 0,
                received: 0,
            })
        }
    }

    /// Sealing and opening messages, each with its own nonce: who sent it, and how many they'd sent before.
    pub struct Channel {
        key: aead::LessSafeKey,
        mine: u8,
        sent: u64,
        received: u64,
    }

    fn nonce(from: u8, n: u64) -> aead::Nonce {
        let mut b = [0u8; 12];
        b[0] = from;
        b[4..].copy_from_slice(&n.to_be_bytes());
        aead::Nonce::assume_unique_for_key(b)
    }

    impl Channel {
        pub fn seal(&mut self, plain: &[u8]) -> String {
            let mut data = plain.to_vec();
            let n = nonce(self.mine, self.sent);
            self.sent += 1;
            self.key.seal_in_place_append_tag(n, aead::Aad::empty(), &mut data).expect("sealing in memory");
            B64.encode(data)
        }

        pub fn open(&mut self, data: &str) -> Result<Vec<u8>, String> {
            let mut data = B64.decode(data.trim()).map_err(|_| "The other side's answer is damaged".to_string())?;
            let n = nonce(3 - self.mine, self.received);
            self.received += 1;
            let plain = self
                .key
                .open_in_place(n, aead::Aad::empty(), &mut data)
                .map_err(|_| "The other side's answer was changed on the way, or isn't from it".to_string())?;
            Ok(plain.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_keys_shared_each_way() {
        let mut here = std::collections::BTreeMap::from([("wss://chat.vk2yi.com/ws|VK2YI".to_string(), "phone".to_string())]);
        let main = json!({
            "wss://chat.vk2yi.com/ws|VK2YI": "main",
            "WSS://Chat.vk2yi.com/ws|vk2abc": "abc",
            "no bar": "x",
            "wss://x|A|B": "x",
            "wss://x|VK1AA": "",
        });
        // A field logger takes the main logger's: the station's.
        assert_eq!(merge_chat_keys(&mut here, &main, true), 2);
        assert_eq!(here["wss://chat.vk2yi.com/ws|VK2YI"], "main");
        assert_eq!(here["wss://chat.vk2yi.com/ws|VK2ABC"], "abc", "kept as the chat names them");
        assert_eq!(here.len(), 2, "names and keys that aren't a chat's are left out");
        // The main logger keeps only what it hasn't got.
        let mut main_keys = std::collections::BTreeMap::from([("wss://chat.vk2yi.com/ws|VK2YI".to_string(), "main".to_string())]);
        let phone = json!({ "wss://chat.vk2yi.com/ws|VK2YI": "phone", "wss://chat.vk2yi.com/ws|VK2NEW": "new" });
        assert_eq!(merge_chat_keys(&mut main_keys, &phone, false), 1);
        assert_eq!(main_keys["wss://chat.vk2yi.com/ws|VK2YI"], "main");
        assert_eq!(merge_chat_keys(&mut main_keys, &phone, false), 0, "nothing new the second time");
    }

    #[test]
    fn the_network_to_ask_is_this_devices_own() {
        let (broadcast, hosts) = subnet(std::net::Ipv4Addr::new(10, 43, 10, 33));
        assert_eq!(broadcast, std::net::Ipv4Addr::new(10, 43, 10, 255));
        assert_eq!(hosts.len(), 253, "every address but this device's own");
        assert!(!hosts.contains(&std::net::Ipv4Addr::new(10, 43, 10, 33)));
        assert_eq!((hosts[0], *hosts.last().unwrap()), (std::net::Ipv4Addr::new(10, 43, 10, 1), std::net::Ipv4Addr::new(10, 43, 10, 254)));
    }

    #[test]
    fn both_ends_work_out_the_same_code_and_a_change_shows() {
        let a = code("aaaaaaaaaaaa", "bbbbbbbbbbbb", "key", "dkey", "n1", "n2");
        assert_eq!(a, code("aaaaaaaaaaaa", "bbbbbbbbbbbb", "key", "dkey", "n1", "n2"));
        assert_eq!(a.len(), 7, "two groups of three: {a}");
        assert_ne!(a, code("aaaaaaaaaaaa", "bbbbbbbbbbbb", "another key", "dkey", "n1", "n2"));
        assert_ne!(a, code("aaaaaaaaaaaa", "bbbbbbbbbbbb", "key", "another", "n1", "n2"));
        assert_ne!(a, code("aaaaaaaaaaaa", "bbbbbbbbbbbb", "key", "dkey", "n1", "n3"));
        assert_ne!(commit("n1"), commit("n2"));
    }

    #[test]
    fn both_ends_of_a_connection_get_the_same_key_and_nobody_else_can_open_it() {
        let field = seal::Eph::new().unwrap();
        let main = seal::Eph::new().unwrap();
        let (fp, mp) = (field.public(), main.public());
        let mut f = field.channel(&mp, true).unwrap();
        let mut m = main.channel(&fp, false).unwrap();
        let sealed = f.seal(b"the hand-off");
        assert!(!sealed.contains("hand-off"));
        assert_eq!(m.open(&sealed).unwrap(), b"the hand-off");
        let answer = m.seal(b"took 2");
        assert_eq!(f.open(&answer).unwrap(), b"took 2");
        // Someone else's key can't open it; nor can a changed message be opened.
        let mut other = seal::Eph::new().unwrap().channel(&fp, false).unwrap();
        assert!(other.open(&f.seal(b"more")).is_err());
        let mut bad = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, f.seal(b"more")).unwrap();
        bad[0] ^= 1;
        assert!(m.open(&base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bad)).is_err());
    }

    #[test]
    fn the_main_loggers_signature_shows_its_the_one_paired() {
        let (key, public) = handoff::new_key().unwrap();
        let (_, someone_else) = handoff::new_key().unwrap();
        let sig = handoff::sign(&key, &hello_message("a", "b")).unwrap();
        assert!(handoff::verify(&public, &hello_message("a", "b"), &sig));
        assert!(!handoff::verify(&public, &hello_message("a", "c"), &sig));
        assert!(!handoff::verify(&someone_else, &hello_message("a", "b"), &sig));
    }

    #[test]
    fn the_field_computers_proof_is_its_own() {
        let (device, device_public) = handoff::new_key().unwrap();
        let (desktop, desktop_public) = handoff::new_key().unwrap();
        let proof = handoff::sign(&device, &proof_message("a", "b")).unwrap();
        assert!(handoff::verify(&device_public, &proof_message("a", "b"), &proof));
        // Not for other one-off keys, nor from another key.
        assert!(!handoff::verify(&device_public, &proof_message("a", "c"), &proof));
        assert!(!handoff::verify(&desktop_public, &proof_message("a", "b"), &proof));
        // The main logger's signed hello can't be passed off as a field logger's proof, nor the other way.
        let hello = handoff::sign(&desktop, &hello_message("a", "b")).unwrap();
        assert!(!handoff::verify(&desktop_public, &proof_message("a", "b"), &hello));
        assert!(!handoff::verify(&device_public, &hello_message("a", "b"), &proof));
    }

    #[test]
    fn an_address_gets_the_port_unless_it_has_one() {
        assert_eq!(url("192.168.1.20"), "ws://192.168.1.20:7374");
        assert_eq!(url("shack-pc:9000"), "ws://shack-pc:9000");
        assert_eq!(url(" shack-pc.tail1234.ts.net "), "ws://shack-pc.tail1234.ts.net:7374");
    }

    #[test]
    fn a_name_fits_mdns() {
        assert_eq!(name::instance("KQ4WLR main logger"), "KQ4WLR main logger");
        assert_eq!(name::instance("Radio room v2.1"), "Radio room v2 1");
        assert_eq!(name::instance("  "), "QSOXchange main logger");
        assert!(name::instance(&"x".repeat(100)).len() <= 63);
        assert!(name::instance(&"é".repeat(40)).len() <= 63, "cut between characters, not in one");
    }

    #[test]
    fn an_address_splits_into_host_and_port() {
        assert_eq!(host_port("192.168.1.20"), ("192.168.1.20".into(), 7374));
        assert_eq!(host_port(" shack-pc:7400 "), ("shack-pc".into(), 7400));
        assert_eq!(host_port("[fd00::1]:7400"), ("fd00::1".into(), 7400));
        assert_eq!(host_port("fd00::1"), ("fd00::1".into(), 7374));
    }
}
