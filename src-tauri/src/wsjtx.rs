//! WSJT-X (and JTDX, MSHV) integration: listens for the UDP messages they send, and passes
//! each contact they log on to the page, which logs it as if it had been typed in.
//!
//! The protocol is WSJT-X's NetworkMessage.hpp: Qt `QDataStream` fields, big-endian.

use crate::import::{self, Record};
use crate::lock::LockExt;
use crate::{bands, callsign, geo, modes};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};

pub const QSO_EVENT: &str = "wsjtx-qso";
pub const STATUS_EVENT: &str = "wsjtx-status";

const MAGIC: u32 = 0xADBC_CBDA;
const HEARTBEAT: u32 = 0;
const STATUS: u32 = 1;
const DECODE: u32 = 2;
const CLOSE: u32 = 6;
const LOGGED_ADIF: u32 = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WsjtxConfig {
    pub enabled: bool,
    /// The address WSJT-X sends to (Settings › Reporting › UDP Server): 127.0.0.1 on
    /// the same computer, or a multicast group such as 224.0.0.1 shared with other programs.
    pub address: String,
    pub port: u16,
    /// Also hear WSJT-X's logged-contact ADIF broadcast (Settings › Reporting › Secondary UDP
    /// Server, the one N1MM and Log4OM use): plain ADIF, by UDP or, with "Use TCP/IP
    /// connection" ticked, by TCP. Both are listened for.
    pub adif_enabled: bool,
    pub adif_port: u16,
}

impl Default for WsjtxConfig {
    fn default() -> Self {
        WsjtxConfig {
            enabled: false,
            address: "127.0.0.1".into(),
            port: 2237,
            adif_enabled: false,
            adif_port: 2333,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WsjtxStatus {
    pub listening: bool,
    /// The program last heard from, e.g. "WSJT-X" or "JTDX".
    pub program: Option<String>,
    pub error: Option<String>,
    /// Listening for the ADIF broadcast, by UDP and TCP.
    pub adif_listening: bool,
    pub adif_error: Option<String>,
    /// When anything was last heard from WSJT-X, in Unix milliseconds: WSJT-X says it's there
    /// every 15 seconds, so a recent time means data is coming in.
    pub last_heard: Option<i64>,
}

/// A contact WSJT-X logged, for the page to log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WsjtxQso {
    pub time: DateTime<Utc>,
    pub call: String,
    pub band: String,
    /// The ADIF mode as a general log keeps it, e.g. "FT8" or "FT4".
    pub mode: String,
    /// The same as a contest log keeps it: "DG" (or "RY" for RTTY).
    pub contest_mode: String,
    pub freq_khz: Option<f64>,
    pub sent_rst: String,
    pub rcvd_rst: String,
    pub locator: String,
    pub name: String,
    pub comment: String,
    /// What was sent and received in a contest mode (WSJT-X's FT8/FT4 contest exchanges).
    pub sent_exch: String,
    pub rcvd_exch: String,
    pub rcvd_nr: String,
    pub program: String,
}

/// A station WSJT-X decoded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WsjtxDecode {
    pub call: String,
    pub band: String,
    /// E.g. "FT8".
    pub mode: String,
    /// Its grid square, if the message gave one.
    pub grid: String,
    pub snr: i32,
    pub dxcc: Option<u32>,
    pub country: Option<String>,
    pub cont: Option<String>,
    pub cqz: Option<u8>,
}

pub const DECODE_EVENT: &str = "wsjtx-decode";

/// Who sent a decoded message, and their grid if it has one: "CQ DX VK2YI QF56", "K1ABC VK2YI -10".
fn sender(message: &str) -> Option<(String, String)> {
    let words: Vec<&str> = message.split_whitespace().collect();
    let call_at = |i: usize| {
        let word = words.get(i)?.trim_start_matches('<').trim_end_matches('>');
        let call = callsign::normalize(word);
        callsign::is_plausible(&call).then_some(call)
    };
    let at = match *words.first()? {
        // "CQ DX ...", "CQ POTA ...": the call is after the word, if there is one.
        "CQ" | "QRZ" | "DE" if call_at(1).is_none() => 2,
        _ => 1,
    };
    let call = call_at(at)?;
    let grid = words.get(at + 1).filter(|g| is_grid(g)).map(|g| g.to_string()).unwrap_or_default();
    Some((call, grid))
}

fn is_grid(g: &str) -> bool {
    let b = g.as_bytes();
    // RR73 is the sign-off, not a square.
    g != "RR73" && b.len() == 4 && (b'A'..=b'R').contains(&b[0]) && (b'A'..=b'R').contains(&b[1])
        && b[2].is_ascii_digit() && b[3].is_ascii_digit()
}

/// Reads the fields of one datagram in turn.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.bytes.len() < n {
            return None;
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Option<u64> {
        Some((u64::from(self.u32()?) << 32) | u64::from(self.u32()?))
    }

    fn flag(&mut self) -> Option<bool> {
        self.take(1).map(|b| b[0] != 0)
    }

    /// A `QByteArray` of UTF-8: its length, or 0xFFFFFFFF for none, then the bytes.
    fn utf8(&mut self) -> Option<String> {
        match self.u32()? {
            0xFFFF_FFFF => Some(String::new()),
            n => self.take(n as usize).map(|b| String::from_utf8_lossy(b).into_owned()),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Message {
    /// A program says it's there; its id names it.
    Heartbeat(String),
    /// A program is closing.
    Closed(String),
    /// A contact was logged: the program, and the contact as an ADIF record.
    Logged(String, String),
    /// Where a program is: its dial frequency in Hz and its mode.
    Status(String, u64, String),
    /// A message a program has just decoded, and its signal report.
    Decoded(String, String, i32),
    Other,
}

fn decode(datagram: &[u8]) -> Option<Message> {
    let mut r = Reader { bytes: datagram };
    if r.u32()? != MAGIC {
        return None;
    }
    let _schema = r.u32()?;
    let kind = r.u32()?;
    let id = r.utf8()?;
    Some(match kind {
        HEARTBEAT => Message::Heartbeat(id),
        CLOSE => Message::Closed(id),
        LOGGED_ADIF => Message::Logged(id, r.utf8()?),
        STATUS => Message::Status(id, r.u64()?, r.utf8()?),
        DECODE => {
            let new = r.flag()?;
            let _time = r.u32()?;
            let snr = r.u32()? as i32;
            let (_dt, _df, _symbol) = (r.u64()?, r.u32()?, r.utf8()?);
            let message = r.utf8()?;
            let _low_confidence = r.flag();
            // Replayed decodes and ones from a recording aren't on the air now.
            match new && r.flag() != Some(true) {
                true => Message::Decoded(id, message, snr),
                false => Message::Other,
            }
        }
        _ => Message::Other,
    })
}

fn get(rec: &Record, name: &str) -> String {
    rec.get(name).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// The record in a Logged ADIF message. WSJT-X sends a header before it; without one, the
/// parser is given an empty header so it starts at the record.
fn logged_record(adif: &str) -> Option<Record> {
    let has_header = adif.to_ascii_uppercase().contains("<EOH>");
    let text = if has_header { adif.to_string() } else { format!("<EOH>{adif}") };
    import::parse(text.as_bytes()).into_iter().next()
}

/// The contact in a logged ADIF record, if it has what a contact needs.
fn to_qso(rec: &Record, program: &str) -> Option<WsjtxQso> {
    let call = callsign::normalize(&get(rec, "CALL"));
    if !callsign::is_plausible(&call) {
        return None;
    }
    let time = import::time_of(rec)?;
    let freq_khz = rec.get("FREQ").and_then(|f| f.trim().parse::<f64>().ok()).map(|mhz| mhz * 1000.0);
    let band = rec
        .get("BAND")
        .and_then(|b| bands::by_name(b))
        .or_else(|| freq_khz.and_then(bands::from_khz))?
        .name
        .to_string();
    let mode = modes::from_adif(&get(rec, "MODE"), &get(rec, "SUBMODE"));
    if mode.is_empty() {
        return None;
    }
    Some(WsjtxQso {
        time,
        call,
        band,
        contest_mode: modes::contest(&mode).to_string(),
        mode,
        freq_khz,
        sent_rst: get(rec, "RST_SENT"),
        rcvd_rst: get(rec, "RST_RCVD"),
        locator: geo::normalize_locator(&get(rec, "GRIDSQUARE")),
        name: get(rec, "NAME"),
        comment: get(rec, "COMMENT"),
        sent_exch: get(rec, "STX_STRING"),
        rcvd_exch: get(rec, "SRX_STRING"),
        rcvd_nr: get(rec, "SRX"),
        program: program.to_string(),
    })
}

/// A UDP socket on `port`, joined to the group if `address` is a multicast one. It's
/// shared (address reuse), so other programs can listen to the same multicast group.
/// A std socket, not a tokio one: see `Wsjtx::start`.
fn bind(address: &str, port: u16) -> Result<std::net::UdpSocket, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    let ip: Ipv4Addr = address
        .trim()
        .parse()
        .map_err(|_| format!("\"{address}\" isn't an IPv4 address such as 127.0.0.1 or 224.0.0.1"))?;
    let fail = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            format!(
                "UDP port {port} is in use by another program (JTAlert, GridTracker or another logger). In WSJT-X, \
                 set the UDP Server to a multicast address such as 224.0.0.1 and use that here, so they can share it"
            )
        } else {
            format!("Can't listen for WSJT-X on UDP port {port}: {e}")
        }
    };
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(fail)?;
    socket.set_reuse_address(true).map_err(fail)?;
    #[cfg(unix)]
    if ip.is_multicast() {
        socket.set_reuse_port(true).map_err(fail)?;
    }
    // A multicast group is received on the port at any address; a unicast one only at its own.
    let local = if ip.is_multicast() { Ipv4Addr::UNSPECIFIED } else { ip };
    socket.bind(&SocketAddr::from((local, port)).into()).map_err(fail)?;
    if ip.is_multicast() {
        socket
            .join_multicast_v4(&ip, &Ipv4Addr::UNSPECIFIED)
            .map_err(|e| format!("Can't join the multicast group {ip}: {e}"))?;
    }
    socket.set_nonblocking(true).map_err(fail)?;
    Ok(socket.into())
}

#[derive(Default)]
pub struct Wsjtx {
    tasks: Mutex<Vec<JoinHandle<()>>>,
    status: Arc<Mutex<WsjtxStatus>>,
}

type Shared = Arc<Mutex<WsjtxStatus>>;

fn publish(app: &AppHandle, shared: &Mutex<WsjtxStatus>, status: WsjtxStatus) {
    let mut cur = shared.guard();
    if *cur != status {
        *cur = status.clone();
        let _ = app.emit(STATUS_EVENT, status);
    }
}

/// A program was heard from (`None`: it closed). The rest of the status stays as it is.
fn hear(app: &AppHandle, shared: &Mutex<WsjtxStatus>, program: Option<String>) {
    let status = WsjtxStatus { program, last_heard: Some(Utc::now().timestamp_millis()), ..shared.guard().clone() };
    publish(app, shared, status);
}

/// A contact logged as ADIF text: on to the page, if it has what a contact needs.
fn logged(app: &AppHandle, shared: &Mutex<WsjtxStatus>, adif: &str, program: &str) {
    match logged_record(adif).and_then(|r| to_qso(&r, program)) {
        Some(q) => {
            let _ = app.emit(QSO_EVENT, q);
        }
        None => eprintln!("WSJT-X: couldn't read the contact it logged: {adif}"),
    }
    hear(app, shared, Some(program.to_string()));
}

/// Where the ADIF broadcast is listened for: the address set, if it's this computer's own
/// or another unicast one, else (a multicast group) this computer only.
fn adif_ip(address: &str) -> Ipv4Addr {
    match address.trim().parse::<Ipv4Addr>() {
        Ok(ip) if !ip.is_multicast() && !ip.is_unspecified() => ip,
        _ => Ipv4Addr::LOCALHOST,
    }
}

/// The ADIF broadcast's UDP socket and TCP listener. Not shared: one program on the port.
fn bind_adif(ip: Ipv4Addr, port: u16) -> Result<(std::net::UdpSocket, std::net::TcpListener), String> {
    let fail = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            format!("Port {port} is in use by another program (N1MM, Log4OM or another logger): choose another in both")
        } else {
            format!("Can't listen for WSJT-X's ADIF broadcast on port {port}: {e}")
        }
    };
    let udp = std::net::UdpSocket::bind((ip, port)).map_err(fail)?;
    udp.set_nonblocking(true).map_err(fail)?;
    let tcp = std::net::TcpListener::bind((ip, port)).map_err(fail)?;
    tcp.set_nonblocking(true).map_err(fail)?;
    Ok((udp, tcp))
}

/// What to do after a receive error. Not wait at first: Windows reports an earlier send's ICMP "port unreachable" as
/// one, which is common and harmless, and good datagrams behind it shouldn't be held up. Then a wait that grows with
/// the errors in a row, so one that stays doesn't spin the task; said on the first and then every hundredth.
#[derive(Default)]
struct Backoff {
    errors: u32,
}

impl Backoff {
    fn ok(&mut self) {
        self.errors = 0;
    }

    async fn error(&mut self, what: &str, e: &std::io::Error) {
        self.errors = self.errors.saturating_add(1);
        if self.errors == 1 || self.errors % 100 == 0 {
            eprintln!("{what}: {e}");
        }
        if self.errors > 3 {
            tokio::time::sleep(std::time::Duration::from_millis((u64::from(self.errors) * 20).min(1000))).await;
        }
    }
}

/// WSJT-X's own messages (its UDP Server), on a socket from `bind`.
async fn listen_wsjtx(app: AppHandle, shared: Shared, socket: std::net::UdpSocket) {
    let socket = match tokio::net::UdpSocket::from_std(socket) {
        Ok(s) => s,
        Err(e) => {
            let status = WsjtxStatus { listening: false, error: Some(format!("Can't listen for WSJT-X: {e}")), ..shared.guard().clone() };
            publish(&app, &shared, status);
            return;
        }
    };
    let mut buf = vec![0u8; 65_536];
    let mut backoff = Backoff::default();
    // The band and mode each program says it's on.
    let mut on: std::collections::HashMap<String, (String, String)> = Default::default();
    loop {
        let n = match socket.recv_from(&mut buf).await {
            Ok((n, _)) => {
                backoff.ok();
                n
            }
            Err(e) => {
                backoff.error("WSJT-X", &e).await;
                continue;
            }
        };
        match decode(&buf[..n]) {
            Some(Message::Heartbeat(id)) => hear(&app, &shared, Some(id)),
            Some(Message::Closed(_)) => hear(&app, &shared, None),
            Some(Message::Logged(id, adif)) => logged(&app, &shared, &adif, &id),
            Some(Message::Status(id, hz, mode)) => match bands::from_khz(hz as f64 / 1000.0) {
                Some(band) => {
                    on.insert(id, (band.name.to_string(), mode));
                }
                None => {
                    on.remove(&id);
                }
            },
            Some(Message::Decoded(id, message, snr)) => {
                if let (Some((band, mode)), Some((call, grid))) = (on.get(&id), sender(&message)) {
                    let country = app.state::<crate::commands::AppState>().cty.guard().lookup(&call);
                    let _ = app.emit(
                        DECODE_EVENT,
                        WsjtxDecode {
                            call,
                            band: band.clone(),
                            mode: mode.clone(),
                            grid,
                            snr,
                            dxcc: country.as_ref().map(|c| c.dxcc),
                            cont: country.as_ref().map(|c| c.cont.clone()),
                            cqz: country.as_ref().map(|c| c.cqz).filter(|&z| z > 0),
                            country: country.map(|c| c.country),
                        },
                    );
                }
            }
            Some(Message::Other) | None => {}
        }
    }
}

/// The ADIF broadcast by UDP: each datagram is a contact's ADIF.
async fn listen_adif_udp(app: AppHandle, shared: Shared, socket: tokio::net::UdpSocket) {
    let mut buf = vec![0u8; 65_536];
    let mut backoff = Backoff::default();
    loop {
        let n = match socket.recv_from(&mut buf).await {
            Ok((n, _)) => {
                backoff.ok();
                n
            }
            Err(e) => {
                backoff.error("WSJT-X ADIF", &e).await;
                continue;
            }
        };
        let text = String::from_utf8_lossy(&buf[..n]);
        if has_eor(text.as_bytes()).is_some() || text.to_ascii_uppercase().contains("<CALL:") {
            logged(&app, &shared, &text, "WSJT-X");
        }
    }
}

/// Where `<EOR>` ends in `bytes`, any case.
fn has_eor(bytes: &[u8]) -> Option<usize> {
    bytes.windows(5).position(|w| w.eq_ignore_ascii_case(b"<eor>")).map(|i| i + 5)
}

/// The most one TCP connection may send without ending a record: far more than any contact.
const MAX_PENDING: usize = 256 * 1024;

/// The ADIF broadcast by TCP: each connection sends one or more records, each ended by <EOR>.
async fn listen_adif_tcp(app: AppHandle, shared: Shared, listener: tokio::net::TcpListener) {
    use tokio::io::AsyncReadExt;
    loop {
        let mut stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(e) => {
                eprintln!("WSJT-X ADIF: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
        };
        let (app, shared) = (app.clone(), shared.clone());
        tauri::async_runtime::spawn(async move {
            let mut pending: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = match stream.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                pending.extend_from_slice(&chunk[..n]);
                while let Some(end) = has_eor(&pending) {
                    let record: Vec<u8> = pending.drain(..end).collect();
                    logged(&app, &shared, &String::from_utf8_lossy(&record), "WSJT-X");
                }
                if pending.len() > MAX_PENDING {
                    return;
                }
            }
            // A last record the sender didn't end with <EOR> before closing.
            let rest = String::from_utf8_lossy(&pending);
            if rest.to_ascii_uppercase().contains("<CALL:") {
                logged(&app, &shared, &rest, "WSJT-X");
            }
        });
    }
}

impl Wsjtx {
    /// Listen as `cfg` says, in place of any listening already.
    ///
    /// Sockets are made here, so a port in use is reported straight away, but as std ones:
    /// at startup this runs on the main thread, outside the tokio runtime, where making a
    /// tokio one panics (and, panics aborting, killed the app before its page loaded: a white
    /// window, every launch, while listening was on). The listening tasks make them tokio ones.
    pub fn start(&self, app: AppHandle, cfg: WsjtxConfig) {
        let mut tasks = self.tasks.guard();
        for h in tasks.drain(..) {
            h.abort();
        }
        let shared = self.status.clone();
        *shared.guard() = WsjtxStatus::default();
        if !cfg.enabled {
            let _ = app.emit(STATUS_EVENT, WsjtxStatus::default());
            return;
        }
        let mut status = WsjtxStatus::default();
        match bind(&cfg.address, cfg.port) {
            Ok(socket) => {
                status.listening = true;
                tasks.push(tauri::async_runtime::spawn(listen_wsjtx(app.clone(), shared.clone(), socket)));
            }
            Err(e) => status.error = Some(e),
        }
        if cfg.adif_enabled {
            if cfg.adif_port == cfg.port {
                status.adif_error = Some(format!(
                    "The ADIF broadcast needs a port of its own, not {}: WSJT-X uses 2333 for it",
                    cfg.port
                ));
            } else {
                match bind_adif(adif_ip(&cfg.address), cfg.adif_port) {
                    Ok((udp, tcp)) => {
                        status.adif_listening = true;
                        let (a, s) = (app.clone(), shared.clone());
                        tasks.push(tauri::async_runtime::spawn(async move {
                            match tokio::net::UdpSocket::from_std(udp) {
                                Ok(udp) => listen_adif_udp(a, s, udp).await,
                                Err(e) => eprintln!("WSJT-X ADIF: {e}"),
                            }
                        }));
                        let (a, s) = (app.clone(), shared.clone());
                        tasks.push(tauri::async_runtime::spawn(async move {
                            match tokio::net::TcpListener::from_std(tcp) {
                                Ok(tcp) => listen_adif_tcp(a, s, tcp).await,
                                Err(e) => eprintln!("WSJT-X ADIF: {e}"),
                            }
                        }));
                    }
                    Err(e) => status.adif_error = Some(e),
                }
            }
        }
        // Anything heard already, while this was being set up, stays heard.
        status.program = shared.guard().program.clone();
        status.last_heard = shared.guard().last_heard;
        publish(&app, &shared, status);
    }

    pub fn status(&self) -> WsjtxStatus {
        self.status.guard().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn utf8(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u32).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn datagram(kind: u32, id: &str, rest: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&kind.to_be_bytes());
        utf8(&mut out, id);
        for s in rest {
            utf8(&mut out, s);
        }
        out
    }

    #[test]
    fn decodes_messages() {
        let mut beat = datagram(HEARTBEAT, "WSJT-X", &[]);
        beat.extend_from_slice(&3u32.to_be_bytes());
        utf8(&mut beat, "2.7.0");
        assert_eq!(decode(&beat), Some(Message::Heartbeat("WSJT-X".into())));
        assert_eq!(decode(&datagram(CLOSE, "JTDX", &[])), Some(Message::Closed("JTDX".into())));
        // Not WSJT-X's, or cut short.
        assert_eq!(decode(b"hello there"), None);
        assert_eq!(decode(&datagram(LOGGED_ADIF, "WSJT-X", &[])[..20]), None);
    }

    #[test]
    fn reads_status_and_decodes() {
        let mut status = datagram(STATUS, "WSJT-X", &[]);
        status.extend_from_slice(&14_074_000u64.to_be_bytes());
        utf8(&mut status, "FT8");
        assert_eq!(decode(&status), Some(Message::Status("WSJT-X".into(), 14_074_000, "FT8".into())));
        let mut heard = datagram(DECODE, "WSJT-X", &[]);
        heard.push(1);
        heard.extend_from_slice(&0u32.to_be_bytes());
        heard.extend_from_slice(&(-12i32).to_be_bytes());
        heard.extend_from_slice(&0.2f64.to_be_bytes());
        heard.extend_from_slice(&1500u32.to_be_bytes());
        utf8(&mut heard, "~");
        utf8(&mut heard, "CQ DX JA1ABC PM95");
        heard.extend_from_slice(&[0, 0]);
        assert_eq!(decode(&heard), Some(Message::Decoded("WSJT-X".into(), "CQ DX JA1ABC PM95".into(), -12)));
    }

    #[test]
    fn tells_who_sent_a_message() {
        let from = |m| sender(m).map(|(c, g)| format!("{c} {g}").trim().to_string());
        assert_eq!(from("CQ VK2YI QF56").as_deref(), Some("VK2YI QF56"));
        assert_eq!(from("CQ POTA K1ABC FN42").as_deref(), Some("K1ABC FN42"));
        assert_eq!(from("K1ABC JA1ABC -10").as_deref(), Some("JA1ABC"));
        assert_eq!(from("K1ABC JA1ABC RR73").as_deref(), Some("JA1ABC"));
        assert_eq!(from("<...> 3B9KW R-05").as_deref(), Some("3B9KW"));
        assert_eq!(from("TNX 73 GL"), None);
    }

    #[test]
    fn reads_a_logged_contact() {
        // As WSJT-X sends it: a header line, then the record.
        let adif = "\n<adif_ver:5>3.1.0\n<programid:6>WSJT-X\n<EOH>\n<call:6>JA1ABC <gridsquare:4>PM95 \
                    <mode:4>MFSK <submode:3>FT4 <rst_sent:3>-10 <rst_rcvd:3>-05 <qso_date:8>20261202 \
                    <time_on:6>083015 <qso_date_off:8>20261202 <time_off:6>083115 <band:3>20m \
                    <freq:9>14.081500 <station_callsign:6>VK2YI <my_gridsquare:6>QF56od <EOR>";
        let Some(Message::Logged(id, text)) = decode(&datagram(LOGGED_ADIF, "WSJT-X", &[adif])) else {
            panic!("not decoded");
        };
        let rec = logged_record(&text).unwrap();
        // The header's fields aren't taken as the contact's.
        assert!(!rec.contains_key("PROGRAMID"));
        let q = to_qso(&rec, &id).unwrap();
        assert_eq!(q.call, "JA1ABC");
        assert_eq!(q.time, Utc.with_ymd_and_hms(2026, 12, 2, 8, 30, 15).unwrap());
        assert_eq!((q.band.as_str(), q.mode.as_str(), q.contest_mode.as_str()), ("20m", "FT4", "DG"));
        assert_eq!(q.freq_khz, Some(14081.5));
        assert_eq!((q.sent_rst.as_str(), q.rcvd_rst.as_str(), q.locator.as_str()), ("-10", "-05", "PM95"));
        assert_eq!(q.program, "WSJT-X");
    }

    #[test]
    fn plain_ft8_with_band_from_frequency() {
        // No header this time, as some programs send it.
        let rec = logged_record("<call:5>K1ABC <mode:3>FT8 <qso_date:8>20261202 <time_on:4>0100 <freq:8>7.074000 <EOR>").unwrap();
        let q = to_qso(&rec, "JTDX").unwrap();
        assert_eq!((q.band.as_str(), q.mode.as_str()), ("40m", "FT8"));
    }

    /// At startup the socket is made on the main thread, outside the tokio runtime: that
    /// mustn't panic (it did, and the app never got past a white window).
    #[test]
    fn binds_outside_the_runtime() {
        let std = bind("127.0.0.1", 0).expect("bind on a free port");
        let port = std.local_addr().unwrap().port();
        tauri::async_runtime::block_on(async move {
            let socket = tokio::net::UdpSocket::from_std(std).unwrap();
            let sender = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
            sender.send_to(&datagram(HEARTBEAT, "WSJT-X", &[]), ("127.0.0.1", port)).await.unwrap();
            let mut buf = [0u8; 512];
            let (n, _) = socket.recv_from(&mut buf).await.unwrap();
            assert_eq!(decode(&buf[..n]), Some(Message::Heartbeat("WSJT-X".into())));
        });
    }

    /// The ADIF broadcast: plain ADIF, a header then a record, as WSJT-X sends it to its
    /// Secondary UDP Server (and by TCP, where records are told apart by <EOR>).
    #[test]
    fn reads_the_adif_broadcast() {
        let text = "WSJT-X ADIF Export<eoh>
<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <rst_sent:3>-10                     <rst_rcvd:3>-12 <qso_date:8>20261204 <time_on:6>101500 <band:3>20m <freq:9>14.075500 <eor>";
        assert_eq!(has_eor(text.as_bytes()), Some(text.len()));
        assert_eq!(has_eor(b"<call:5>K1ABC <EOR> <call:5>W1AW"), Some(19));
        assert_eq!(has_eor(b"<call:5>K1ABC"), None);
        let q = to_qso(&logged_record(text).unwrap(), "WSJT-X").unwrap();
        assert_eq!((q.call.as_str(), q.band.as_str(), q.locator.as_str()), ("K1ABC", "20m", "FN42"));
        assert_eq!(adif_ip("224.0.0.1"), Ipv4Addr::LOCALHOST);
        assert_eq!(adif_ip("192.168.1.5"), Ipv4Addr::new(192, 168, 1, 5));
    }
}
