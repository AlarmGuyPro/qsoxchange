//! The UltimaRF antenna selector (four antenna ports, and a power and SWR meter), over its PC protocol 1 on TCP port
//! 5005.
//!
//! A command is `@<command>` and LF; each is answered with a line (a CR before the LF is dropped):
//!
//! - `@pcstatus`: `ULTIMARF`, then `KEY=value` fields separated by tabs, in any order: `PROTO=1`, `PORT` (0 while
//!   the relays change), `AUTO`, `RADIO`, `BAND`, `PTT`, `RF`, `FAULT` and its `CAUSE`, `RESULT`, `PHASE` and more.
//! - `@pcant=1` to `4`: `QUEUED ANTENNA`, and automatic selection is turned off. There's no "none": 0 is refused.
//! - `@pcauto=1`: `ACK AUTO`, automatic selection back on.
//! - A refusal: `ERR <reason>` ("Antenna blocked: PTT, RF or fault active", "Busy; retry", "Select a radio on the
//!   TFT first", …), kept word for word.
//!
//! Queued isn't done: the status is read until the port is the one asked for, idle (`PHASE` goes 1 relay break, 2
//! settling, 0 idle) with no fault and `RESULT=0`. `RESULT` (0 accepted, 1 invalid, 2 transmitting, 3 faulted,
//! 4 busy) can be an earlier operation's, so it's believed only once this one has started. A check that times out
//! is said to be unconfirmed, not done.
//!
//! It serves one connection at a time, so each is short: opened to do one thing and closed. If UltimaRF's Windows
//! app has the connection, this one times out, and says so.
//!
//! As UltimaRF's "Developer API" (PC protocol 01) and its QSOXchange integration guide have it.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const PORT: u16 = 5005;
/// How long an answer is waited for.
const WAIT: Duration = Duration::from_secs(4);
/// How long transmitting (or a switch already under way) is waited for before switching.
const TX_WAIT: Duration = Duration::from_secs(20);
/// How long a queued switch is given to be seen done.
const SWITCH_WAIT: Duration = Duration::from_secs(8);
/// Before this, a `RESULT` that isn't 0 may be an earlier operation's.
const RESULT_GRACE: Duration = Duration::from_secs(2);

/// What the selector says it's doing.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    /// The antenna port, 1 to 4 (0 while the relays change).
    pub port: u8,
    pub auto: bool,
    pub radio: String,
    pub band: String,
    pub ptt: bool,
    pub rf: bool,
    pub fault: bool,
    pub cause: u8,
    pub result: u8,
    pub phase: u8,
    pub swr: Option<f64>,
}

/// How it was before the storm: what Reconnect puts back.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Before {
    port: u8,
    auto: bool,
}

fn with_port(address: &str) -> String {
    let a = address.trim();
    match a.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() && !a.ends_with(']') => a.to_string(),
        _ => format!("{a}:{PORT}"),
    }
}

fn parse_status(line: &str) -> Result<Status, String> {
    let mut words = line.split('\t');
    if words.next().map(str::trim) != Some("ULTIMARF") {
        return Err(format!("The UltimaRF's status couldn't be read: \"{line}\""));
    }
    let f: HashMap<&str, &str> = words.filter_map(|w| w.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect();
    if f.get("PROTO") != Some(&"1") {
        return Err(format!("The UltimaRF speaks a protocol QSOXchange doesn't know (PROTO={})", f.get("PROTO").unwrap_or(&"?")));
    }
    let num = |k: &str| f.get(k).and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
    let text = |k: &str| f.get(k).copied().unwrap_or_default().to_string();
    Ok(Status {
        port: num("PORT"),
        auto: num("AUTO") == 1,
        radio: text("RADIO"),
        band: text("BAND"),
        ptt: num("PTT") == 1,
        rf: num("RF") == 1,
        fault: num("FAULT") == 1,
        cause: num("CAUSE"),
        result: num("RESULT"),
        phase: num("PHASE"),
        swr: f.get("SWR").and_then(|v| v.parse().ok()),
    })
}

fn cause(code: u8) -> &'static str {
    match code {
        1 => "a manual stop",
        2 => "RF or PTT while switching",
        3 => "overpower",
        4 => "high SWR",
        _ => "no recorded cause",
    }
}

fn result(code: u8) -> &'static str {
    match code {
        1 => "it was an invalid selection",
        2 => "RF or push-to-talk prevented it",
        3 => "an active fault prevented it",
        4 => "another switch was in progress",
        _ => "it wasn't done",
    }
}

fn fault_text(s: &Status) -> String {
    format!("The UltimaRF has a fault ({}): clear it on the controller, then try again", cause(s.cause))
}

fn load(file: &Path) -> HashMap<String, Before> {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(file: &Path, before: &HashMap<String, Before>) {
    if before.is_empty() {
        let _ = std::fs::remove_file(file);
    } else if let Ok(text) = serde_json::to_string_pretty(before) {
        let _ = std::fs::write(file, text);
    }
}

/// One connection's worth of the controller.
struct Ultima {
    stream: TcpStream,
    pending: Vec<u8>,
}

/// What's said when it doesn't answer: most often, another program has the one connection it serves.
fn busy_hint(addr: &str) -> String {
    format!("The UltimaRF at {addr} didn't answer. It serves one connection at a time: if UltimaRF's Windows app is open, close it and try again")
}

impl Ultima {
    async fn open(address: &str) -> Result<Ultima, String> {
        if address.trim().is_empty() {
            return Err("Set the UltimaRF's address first".into());
        }
        let addr = with_port(address);
        let stream = tokio::time::timeout(WAIT, TcpStream::connect(&addr))
            .await
            .map_err(|_| busy_hint(&addr))?
            .map_err(|e| format!("Couldn't reach the UltimaRF at {addr}: {e}"))?;
        Ok(Ultima { stream, pending: Vec::new() })
    }

    /// A command's one-line answer.
    async fn ask(&mut self, command: &str) -> Result<String, String> {
        self.stream.write_all(format!("@{command}\n").as_bytes()).await.map_err(|e| format!("The UltimaRF: {e}"))?;
        loop {
            if let Some(i) = self.pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=i).collect();
                let text = String::from_utf8_lossy(&line[..i]).trim_end_matches('\r').trim().to_string();
                if !text.is_empty() {
                    return Ok(text);
                }
                continue;
            }
            let mut chunk = [0u8; 1024];
            let n = tokio::time::timeout(WAIT, self.stream.read(&mut chunk))
                .await
                .map_err(|_| busy_hint(&self.stream.peer_addr().map(|a| a.to_string()).unwrap_or_default()))?
                .map_err(|e| format!("The UltimaRF: {e}"))?;
            if n == 0 {
                return Err("The UltimaRF closed the connection (another program may have it)".into());
            }
            self.pending.extend_from_slice(&chunk[..n]);
        }
    }

    async fn status(&mut self) -> Result<Status, String> {
        let line = self.ask("pcstatus").await?;
        parse_status(&line)
    }

    /// The status once it isn't transmitting or switching: never switched under power. A fault stops it.
    async fn quiet(&mut self) -> Result<Status, String> {
        let start = Instant::now();
        loop {
            let s = self.status().await?;
            if s.fault {
                return Err(fault_text(&s));
            }
            if !s.ptt && !s.rf && s.phase == 0 {
                return Ok(s);
            }
            if start.elapsed() > TX_WAIT {
                return Err(if s.ptt || s.rf {
                    format!("The radio has been transmitting for {} seconds: the UltimaRF wasn't switched", TX_WAIT.as_secs())
                } else {
                    "The UltimaRF has been switching for 20 seconds: it wasn't asked again".into()
                });
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Switch to antenna port `to` and see it done: port, idle, no fault, accepted. Busy is tried once more.
    async fn switch(&mut self, to: u8) -> Result<(), String> {
        let mut reply = self.ask(&format!("pcant={to}")).await?;
        if reply.starts_with("ERR Busy") {
            self.quiet().await?;
            reply = self.ask(&format!("pcant={to}")).await?;
        }
        if let Some(why) = reply.strip_prefix("ERR") {
            return Err(format!("The UltimaRF didn't switch to port {to}: {}", why.trim()));
        }
        if !reply.starts_with("QUEUED") {
            return Err(format!("The UltimaRF said something unexpected to switching: \"{reply}\""));
        }
        let start = Instant::now();
        let mut started = false;
        loop {
            let s = self.status().await?;
            started |= s.phase != 0 || s.port == to;
            if s.fault {
                return Err(fault_text(&s));
            }
            if s.port == to && s.phase == 0 && s.result == 0 {
                return Ok(());
            }
            if s.phase == 0 && s.port != to && s.result != 0 && (started || start.elapsed() > RESULT_GRACE) {
                return Err(format!("The UltimaRF didn't switch to port {to}: {}", result(s.result)));
            }
            if start.elapsed() > SWITCH_WAIT {
                return Err(format!(
                    "Unconfirmed: the UltimaRF took the request for port {to} but wasn't seen to finish. Look at the controller before transmitting"
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

/// The selector's status (Settings › Weather alerts › Read status).
pub async fn read(address: &str) -> Result<Status, String> {
    Ultima::open(address).await?.status().await
}

/// Switch to the storm port `to` (1 to 4: it can't leave them all disconnected), keeping how it was for
/// `reconnect` in `memory`.
pub async fn disconnect(address: &str, to: u8, memory: &Path) -> Result<String, String> {
    if !(1..=4).contains(&to) {
        return Err("Choose the UltimaRF's storm port (1 to 4) in Settings › Weather alerts: it can't leave all four disconnected".into());
    }
    let mut u = Ultima::open(address).await?;
    let was = u.quiet().await?;
    let key = with_port(address);
    let mut before = load(memory);
    if was.port != to && (1..=4).contains(&was.port) {
        // Switched twice, the first's "before" is the one that counts.
        before.entry(key).or_insert(Before { port: was.port, auto: was.auto });
        save(memory, &before);
    }
    if was.port != to {
        u.switch(to).await?;
    }
    Ok(format!("UltimaRF on port {to}, the storm port: don't transmit until it's reconnected"))
}

/// Put it back on the port it was on before `disconnect`, with automatic selection again if it had it.
pub async fn reconnect(address: &str, memory: &Path) -> Result<String, String> {
    let key = with_port(address);
    let mut before = load(memory);
    let Some(was) = before.get(&key).cloned() else {
        return Err("QSOXchange doesn't know which port the UltimaRF was on before the storm: choose it on the controller".into());
    };
    let mut u = Ultima::open(address).await?;
    let now = u.quiet().await?;
    if now.port != was.port {
        u.switch(was.port).await?;
    }
    before.remove(&key);
    save(memory, &before);
    if !was.auto {
        return Ok(format!("UltimaRF back on port {}", was.port));
    }
    let reply = u.ask("pcauto=1").await?;
    Ok(match reply.strip_prefix("ERR") {
        Some(why) => format!("UltimaRF back on port {}, but automatic selection wasn't turned back on: {}", was.port, why.trim()),
        None => format!("UltimaRF back on port {}, with automatic selection", was.port),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, BufReader};

    #[test]
    fn status_read_whatever_the_order() {
        let s = parse_status("ULTIMARF\tPORT=2\tPROTO=1\tAUTO=1\tRADIO=A\tBAND=20m\tSWR=1.35\tPTT=0\tRF=0\tFAULT=0\tCAUSE=0\tRESULT=0\tPHASE=0\tNEW=x").unwrap();
        assert_eq!((s.port, s.auto, s.band.as_str(), s.swr), (2, true, "20m", Some(1.35)));
        assert!(parse_status("ULTIMARF\tPROTO=2\tPORT=1").unwrap_err().contains("PROTO=2"));
        assert!(parse_status("hello").is_err());
        assert_eq!(with_port("10.0.0.9"), "10.0.0.9:5005");
    }

    /// A stand-in UltimaRF, as its guides describe it: on port 2 with automatic selection, transmitting for its first
    /// two looks, busy for the first switch asked, and taking two looks to switch (relay break, settling) with a
    /// stale RESULT of 2 from before. It says each command it was sent.
    async fn stand_in(listener: tokio::net::TcpListener, said: tokio::sync::mpsc::UnboundedSender<String>) {
        let (mut port, mut auto, mut target, mut phase, mut result) = (2u8, 1u8, 0u8, 0u8, 2u8);
        let (mut looks, mut busy_once) = (0, true);
        loop {
            let Ok((s, _)) = listener.accept().await else { return };
            let (r, mut w) = s.into_split();
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let cmd = line.trim().trim_start_matches('@').to_string();
                let _ = said.send(cmd.clone());
                let reply = if cmd == "pcstatus" {
                    looks += 1;
                    let ptt = u8::from(looks <= 2);
                    if target != 0 {
                        phase += 1;
                        if phase == 2 {
                            port = target;
                        }
                        if phase > 2 {
                            (phase, target, result) = (0, 0, 0);
                        }
                    }
                    format!("ULTIMARF\tPROTO=1\tPORT={}\tAUTO={auto}\tPTT={ptt}\tRF=0\tFAULT=0\tCAUSE=0\tRESULT={result}\tPHASE={phase}", if phase == 1 { 0 } else { port })
                } else if let Some(n) = cmd.strip_prefix("pcant=") {
                    match n.parse::<u8>() {
                        Ok(1..=4) if busy_once => {
                            busy_once = false;
                            "ERR Busy; retry".to_string()
                        }
                        Ok(n @ 1..=4) => {
                            (target, auto) = (n, 0);
                            "QUEUED ANTENNA".to_string()
                        }
                        _ => "ERR Unknown PC command".to_string(),
                    }
                } else if cmd == "pcauto=1" {
                    auto = 1;
                    "ACK AUTO".to_string()
                } else {
                    "ERR Unknown PC command".to_string()
                };
                w.write_all(format!("{reply}\r\n").as_bytes()).await.unwrap();
            }
        }
    }

    #[test]
    fn to_the_storm_port_and_back_never_while_transmitting() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = std::env::temp_dir().join(format!("qsox-ultima-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let memory = dir.join("before.json");
        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(stand_in(listener, tx));

            assert!(disconnect(&addr, 0, &memory).await.unwrap_err().contains("storm port"));
            assert_eq!(disconnect(&addr, 4, &memory).await.unwrap(), "UltimaRF on port 4, the storm port: don't transmit until it's reconnected");
            let mut sent = Vec::new();
            while let Ok(c) = rx.try_recv() {
                sent.push(c);
            }
            // Looked at until it stopped transmitting, asked again when busy, and seen done.
            let first_ask = sent.iter().position(|c| c == "pcant=4").unwrap();
            assert!(sent[..first_ask].iter().filter(|c| *c == "pcstatus").count() >= 3, "{sent:?}");
            assert_eq!(sent.iter().filter(|c| *c == "pcant=4").count(), 2, "{sent:?}");
            assert_eq!(read(&addr).await.unwrap().port, 4);

            assert_eq!(reconnect(&addr, &memory).await.unwrap(), "UltimaRF back on port 2, with automatic selection");
            let s = read(&addr).await.unwrap();
            assert_eq!((s.port, s.auto), (2, true));
            assert!(!memory.exists());
            assert!(reconnect(&addr, &memory).await.unwrap_err().contains("doesn't know"));
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
