//! The 4O3A Antenna Genius antenna switch (the 8x2: two radios, eight antennas), over its API on TCP port 9007.
//!
//! On connecting it says `V<version> AG`, with ` AUTH` after when it's reached from outside its own network (and
//! then wants a code, which isn't sent here: it's used on the network it's on). A command is `C<seq>|<command>`,
//! seq 1 to 255; its answer `R<seq>|<code>|<text>`, the code in hex (0 done). A list answers a row a line and ends
//! with an empty one. `S0|…` lines are news, unasked for, and passed over.
//!
//! - `antenna list`: `antenna 1 name=Antenna_1 tx=0000 rx=0001 inband=0000`, a row each (spaces sent as `_`).
//! - `port get 1`: `port 1 auto=1 source=FLEX band=3 rxant=4 txant=4 tx=0 inhibit=0 …` (radio A is 1, B is 2).
//! - `port set 1 source=MANUAL`: the band no longer followed. `source=AUTO` follows it again, from wherever it
//!   comes (the band inputs, or a FlexRadio when there is one: `source=FLEX` then): that is `auto=1`.
//! - `port set 1 band=0 rxant=0 txant=0`: no antenna. An antenna is only taken on a band it's set for, and none
//!   only on band 0 ("None").
//!
//! As 4O3A's "Antenna Genius API" (github.com/4o3a/genius-api-docs) has it, and as firmware 4.1.19 was found to
//! do: it turns down `auto=` (the docs' way), and an antenna for a band it isn't set for. The docs' way is still
//! tried when the other is turned down. Commands end CR LF: its docs say CR, and later firmware reads to the LF.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const PORT: u16 = 9007;
/// How long an answer is waited for.
const WAIT: Duration = Duration::from_secs(4);
/// How long a radio that's transmitting is waited for before its antenna is switched (never while it is).
const TX_WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Antenna {
    pub id: u8,
    pub name: String,
}

/// A radio port: where its band comes from, which antennas it's on, and whether it's transmitting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Port {
    pub port: u8,
    /// Following the band, from wherever it comes.
    pub auto: bool,
    /// Where the band comes from: AUTO, MANUAL, FLEX and so on.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub band: u8,
    pub rxant: u8,
    pub txant: u8,
    pub tx: bool,
}

/// What the switch says: its firmware, its antennas and its radio ports.
#[derive(Debug, Clone, Serialize)]
pub struct Reading {
    pub version: String,
    pub antennas: Vec<Antenna>,
    pub ports: Vec<Port>,
}

fn letter(port: u8) -> char {
    if port == 2 { 'B' } else { 'A' }
}

/// The address with the API's port, unless it has one.
fn with_port(address: &str) -> String {
    let a = address.trim();
    match a.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() && !a.ends_with(']') => a.to_string(),
        _ => format!("{a}:{PORT}"),
    }
}

/// A row's words before its `key=value`s, and those.
fn fields(row: &str) -> (Vec<&str>, HashMap<&str, &str>) {
    let mut head = Vec::new();
    let mut map = HashMap::new();
    for w in row.split_whitespace() {
        match w.split_once('=') {
            Some((k, v)) => {
                map.insert(k, v);
            }
            None => head.push(w),
        }
    }
    (head, map)
}

fn parse_port(row: &str) -> Option<Port> {
    let (head, f) = fields(row);
    if head.first() != Some(&"port") {
        return None;
    }
    let num = |k: &str| f.get(k).and_then(|v| v.parse::<u8>().ok());
    Some(Port {
        port: head.get(1)?.parse().ok()?,
        auto: num("auto")? == 1,
        source: f.get("source").copied().unwrap_or_default().to_string(),
        band: num("band").unwrap_or(0),
        rxant: num("rxant")?,
        txant: num("txant")?,
        tx: num("tx").unwrap_or(0) == 1,
    })
}

fn parse_antenna(row: &str) -> Option<Antenna> {
    let (head, f) = fields(row);
    if head.first() != Some(&"antenna") {
        return None;
    }
    let id = head.get(1)?.parse().ok()?;
    let name = f.get("name").map(|n| n.replace('_', " ")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("Antenna {id}"));
    Some(Antenna { id, name })
}

fn refusal(code: u32) -> &'static str {
    match code {
        0x01 => "it couldn't read the command",
        0x10 => "it doesn't know the command (its firmware may be older)",
        0x20 => "it won't take those values",
        0xFF => "it wants a code (it's being reached from outside its network)",
        _ => "it said no",
    }
}

// ── How each radio port was before it was disconnected ──────────────────────
//
// Kept in a file beside the settings, by switch and port, so Reconnect puts it back even after QSOXchange has
// been closed: without it, a port that was on a FlexRadio by hand couldn't be told from one following the band.

type Before = HashMap<String, Port>;

fn before_key(address: &str, port: u8) -> String {
    format!("{}|{port}", with_port(address))
}

fn load_before(file: &Path) -> Before {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_before(file: &Path, before: &Before) {
    if before.is_empty() {
        let _ = std::fs::remove_file(file);
    } else if let Ok(text) = serde_json::to_string_pretty(before) {
        let _ = std::fs::write(file, text);
    }
}

struct Genius {
    stream: TcpStream,
    pending: Vec<u8>,
    seq: u8,
}

impl Genius {
    async fn open(address: &str) -> Result<(Genius, String), String> {
        if address.trim().is_empty() {
            return Err("Set the Antenna Genius's address first".into());
        }
        let addr = with_port(address);
        let stream = tokio::time::timeout(WAIT, TcpStream::connect(&addr))
            .await
            .map_err(|_| format!("The Antenna Genius at {addr} didn't answer"))?
            .map_err(|e| format!("Couldn't reach the Antenna Genius at {addr}: {e}"))?;
        let mut g = Genius { stream, pending: Vec::new(), seq: 0 };
        let hello = g.line().await?;
        let Some(version) = hello.strip_prefix('V').and_then(|v| v.split_whitespace().next()).filter(|_| hello.contains(" AG")) else {
            return Err(format!("{addr} isn't an Antenna Genius: it said \"{hello}\""));
        };
        if hello.trim_end().ends_with("AUTH") {
            return Err("The Antenna Genius wants a code: it's being reached from outside its own network. Use its address on that network".into());
        }
        Ok((g, version.to_string()))
    }

    /// The next line that isn't empty: lines end with CR, LF or both.
    async fn line(&mut self) -> Result<String, String> {
        loop {
            if let Some(i) = self.pending.iter().position(|&b| b == b'\r' || b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=i).collect();
                let text = String::from_utf8_lossy(&line[..i]).trim().to_string();
                if !text.is_empty() {
                    return Ok(text);
                }
                continue;
            }
            let mut chunk = [0u8; 1024];
            let n = tokio::time::timeout(WAIT, self.stream.read(&mut chunk))
                .await
                .map_err(|_| "The Antenna Genius stopped answering".to_string())?
                .map_err(|e| format!("The Antenna Genius: {e}"))?;
            if n == 0 {
                return Err("The Antenna Genius closed the connection".into());
            }
            self.pending.extend_from_slice(&chunk[..n]);
        }
    }

    /// A command's answer: a list's rows, or the one line of anything else (often empty).
    async fn ask(&mut self, command: &str, list: bool) -> Result<Vec<String>, String> {
        self.answer(command, list).await?.map_err(|code| format!("The Antenna Genius didn't do \"{command}\": {}", refusal(code)))
    }

    /// A command's answer, or the code it was turned down with (the outer error: it couldn't be asked at all).
    async fn answer(&mut self, command: &str, list: bool) -> Result<Result<Vec<String>, u32>, String> {
        self.seq = self.seq % 255 + 1;
        let seq = self.seq;
        self.stream
            .write_all(format!("C{seq}|{command}\r\n").as_bytes())
            .await
            .map_err(|e| format!("The Antenna Genius: {e}"))?;
        let tag = format!("R{seq}|");
        let mut rows = Vec::new();
        loop {
            let line = self.line().await?;
            // News, and answers to other commands, aren't this one's.
            let Some(rest) = line.strip_prefix(&tag) else { continue };
            let (code, body) = rest.split_once('|').unwrap_or((rest, ""));
            let code = u32::from_str_radix(code.trim(), 16).unwrap_or(u32::MAX);
            if code != 0 {
                return Ok(Err(code));
            }
            if !list {
                return Ok(Ok(vec![body.to_string()]));
            }
            if body.trim().is_empty() {
                return Ok(Ok(rows));
            }
            rows.push(body.to_string());
        }
    }

    /// Whether a command was done (not turned down).
    async fn did(&mut self, command: &str) -> Result<bool, String> {
        Ok(self.answer(command, false).await?.is_ok())
    }

    async fn port(&mut self, port: u8) -> Result<Port, String> {
        let row = self.ask(&format!("port get {port}"), false).await?.concat();
        parse_port(&row).ok_or_else(|| format!("The Antenna Genius's answer about radio {} couldn't be read: \"{row}\"", letter(port)))
    }

    /// The port, once its radio isn't transmitting: an antenna is never switched under power.
    async fn quiet(&mut self, port: u8) -> Result<Port, String> {
        let start = Instant::now();
        loop {
            let p = self.port(port).await?;
            if !p.tx {
                return Ok(p);
            }
            if start.elapsed() > TX_WAIT {
                return Err(format!("Radio {} has been transmitting for {} seconds: its antenna wasn't switched", letter(port), TX_WAIT.as_secs()));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Put a port on antenna `ant` by hand: the band no longer followed, then the antenna, each way that's known
    /// until one takes (on band 0 first, the only one none is allowed on). Whether it did.
    async fn switch_to(&mut self, port: u8, ant: u8) -> Result<bool, String> {
        self.did(&format!("port set {port} source=MANUAL")).await?;
        for cmd in [
            format!("port set {port} band=0 rxant={ant} txant={ant}"),
            format!("port set {port} auto=0 rxant={ant} txant={ant}"),
            format!("port set {port} rxant={ant} txant={ant}"),
        ] {
            if self.did(&cmd).await? {
                let now = self.port(port).await?;
                if now.rxant == ant && now.txant == ant {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Put a port back as it was: following the band, on its source, or on its band and antennas by hand.
    async fn put_back(&mut self, was: &Port) -> Result<bool, String> {
        let p = was.port;
        if was.auto {
            // AUTO is following the band (and chooses the FlexRadio when there is one); auto=1 is the docs' way.
            if !self.did(&format!("port set {p} source=AUTO")).await? {
                self.did(&format!("port set {p} auto=1")).await?;
            }
            return Ok(self.port(p).await?.auto);
        }
        let manual = was.source.is_empty() || was.source.eq_ignore_ascii_case("MANUAL");
        if !manual {
            self.did(&format!("port set {p} source={}", was.source)).await?;
            let now = self.port(p).await?;
            return Ok(now.source.eq_ignore_ascii_case(&was.source));
        }
        self.did(&format!("port set {p} source=MANUAL")).await?;
        for cmd in [
            format!("port set {p} band={} rxant={} txant={}", was.band, was.rxant, was.txant),
            format!("port set {p} auto=0 rxant={} txant={}", was.rxant, was.txant),
        ] {
            if self.did(&cmd).await? {
                let now = self.port(p).await?;
                if now.rxant == was.rxant && now.txant == was.txant {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// The switch's antennas and radio ports (both, if it has two).
pub async fn read(address: &str) -> Result<Reading, String> {
    let (mut g, version) = Genius::open(address).await?;
    let antennas = g.ask("antenna list", true).await?.iter().filter_map(|r| parse_antenna(r)).collect();
    let mut ports = vec![g.port(1).await?];
    // An Antenna Genius for one radio has no B.
    if let Ok(b) = g.port(2).await {
        ports.push(b);
    }
    Ok(Reading { version, antennas, ports })
}

/// Switch the radio `ports` to antenna `to` (0 for none) by hand, so a band change doesn't switch them back: to
/// none when it won't use `to`. How each was before is kept in `memory`, for `reconnect`.
pub async fn disconnect(address: &str, ports: &[u8], to: u8, memory: &Path) -> Result<String, String> {
    if ports.is_empty() {
        return Err("Choose which radios to disconnect (A, B or both)".into());
    }
    let (mut g, _) = Genius::open(address).await?;
    let mut before = load_before(memory);
    let mut done = Vec::new();
    let mut instead = false;
    let mut failed = None;
    for &p in ports {
        let was = g.quiet(p).await?;
        let on = if g.switch_to(p, to).await? {
            to
        } else if to != 0 && g.switch_to(p, 0).await? {
            instead = true;
            0
        } else {
            failed = Some(format!("The Antenna Genius wouldn't disconnect radio {}: look at its port settings in 4O3A's app", letter(p)));
            break;
        };
        // Disconnected twice, the first's "before" is the one that counts.
        if was.rxant != on || was.txant != on || was.auto {
            before.entry(before_key(address, p)).or_insert(was);
        }
        done.push(letter(p).to_string());
    }
    save_before(memory, &before);
    if let Some(e) = failed {
        return Err(if done.is_empty() { e } else { format!("Radio {} disconnected, but: {e}", done.join(" and ")) });
    }
    let mut text = format!("Radio {} disconnected: on {}", done.join(" and "), if to != 0 && !instead { format!("antenna port {to}") } else { "no antenna".into() });
    if instead {
        text += &format!(" (the Antenna Genius wouldn't use port {to}: it may have no bands set for it)");
    }
    Ok(text)
}

/// Put the radio `ports` back as they were before `disconnect`, or (with nothing kept) back to following the band.
pub async fn reconnect(address: &str, ports: &[u8], memory: &Path) -> Result<String, String> {
    if ports.is_empty() {
        return Err("Choose which radios to reconnect (A, B or both)".into());
    }
    let (mut g, _) = Genius::open(address).await?;
    let mut before = load_before(memory);
    let mut said = Vec::new();
    let mut failed = None;
    for &p in ports {
        g.quiet(p).await?;
        let key = before_key(address, p);
        let was = before.get(&key).cloned().unwrap_or(Port { port: p, auto: true, source: "AUTO".into(), band: 0, rxant: 0, txant: 0, tx: false });
        if !g.put_back(&was).await? {
            failed = Some(format!("The Antenna Genius wouldn't put radio {} back: set it in 4O3A's app", letter(p)));
            break;
        }
        before.remove(&key);
        said.push(if was.auto {
            format!("radio {} back to following the band", letter(p))
        } else if !was.source.is_empty() && !was.source.eq_ignore_ascii_case("MANUAL") {
            format!("radio {} back on {}", letter(p), was.source)
        } else {
            format!("radio {} back on antenna {}", letter(p), was.rxant)
        });
    }
    save_before(memory, &before);
    let mut text = said.join(", ");
    if let Some(c) = text.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    match failed {
        Some(e) if text.is_empty() => Err(e),
        Some(e) => Err(format!("{text}, but: {e}")),
        None => Ok(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, BufReader};

    #[test]
    fn rows_read() {
        assert_eq!(
            parse_port("port 1 auto=1 source=FLEX band=3 freq=7.107500 nickname=shacky rxant=4 txant=4 inband=0 tx=0 inhibit=0 inhibit_reason=0"),
            Some(Port { port: 1, auto: true, source: "FLEX".into(), band: 3, rxant: 4, txant: 4, tx: false })
        );
        assert_eq!(parse_port("port 2 auto=0 source=MANUAL band=0 rxant=0 txant=0 inband=0 tx=1 inhibit=0").map(|p| p.tx), Some(true));
        assert_eq!(parse_antenna("antenna 1 name=PORT1_-_OBDYA tx=07E0 rx=07E0 inband=0000 hotkey=0"), Some(Antenna { id: 1, name: "PORT1 - OBDYA".into() }));
        assert_eq!(parse_antenna("antenna 8 name= tx=0000 rx=0000 inband=0000").unwrap().name, "Antenna 8");
        assert_eq!(with_port("192.168.1.39"), "192.168.1.39:9007");
        assert_eq!(with_port("ag.local:9010"), "ag.local:9010");
    }

    /// A radio port in the stand-in: following the band (from a FlexRadio, on 40 m), or by hand.
    #[derive(Clone)]
    struct P {
        source: String,
        band: u8,
        ant: u8,
    }

    /// A stand-in Antenna Genius, like firmware 4.1.19: AUTO (auto=1) finds the FlexRadio, on band 3 and antenna 4;
    /// `auto=` is turned down; an antenna is only taken on band 0 or as the band's own (antenna 8 never: no bands).
    /// Radio A follows the band; B is by hand on antenna 5, transmitting for its first two looks. It says each
    /// command it was sent.
    async fn stand_in(listener: tokio::net::TcpListener, said: tokio::sync::mpsc::UnboundedSender<String>) {
        let mut ports = [P { source: "AUTO".into(), band: 3, ant: 4 }, P { source: "MANUAL".into(), band: 3, ant: 5 }];
        let mut b_looks = 0;
        loop {
            let Ok((s, _)) = listener.accept().await else { return };
            let (r, mut w) = s.into_split();
            w.write_all(b"V4.1.19 AG\n").await.unwrap();
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                let Some((seq, cmd)) = line.strip_prefix('C').and_then(|l| l.split_once('|')) else { continue };
                let _ = said.send(cmd.to_string());
                let mut out = String::from("S0|port 1 auto=1 source=FLEX band=3 rxant=4 txant=4 tx=0 inhibit=0\n");
                if cmd == "antenna list" {
                    for i in 1..=8 {
                        out += &format!("R{seq}|0|antenna {i} name=Free tx=0000 rx=0001 inband=0000 hotkey=0\n");
                    }
                    out += &format!("R{seq}|0|\n");
                } else if let Some(p) = cmd.strip_prefix("port get ") {
                    let i: usize = p.parse::<usize>().unwrap() - 1;
                    let tx = i == 1 && {
                        b_looks += 1;
                        b_looks <= 2
                    };
                    let q = &ports[i];
                    let (auto, source) = if q.source == "AUTO" { (1, "FLEX") } else { (0, q.source.as_str()) };
                    out += &format!("R{seq}|0|port {} auto={auto} source={source} band={} rxant={} txant={} tx={} inhibit=0\n", i + 1, q.band, q.ant, q.ant, u8::from(tx));
                } else if let Some(rest) = cmd.strip_prefix("port set ") {
                    let (_, f) = fields(rest);
                    let i: usize = rest.split_whitespace().next().unwrap().parse::<usize>().unwrap() - 1;
                    let q = &mut ports[i];
                    let ok = if f.contains_key("auto") {
                        false
                    } else if let Some(src) = f.get("source") {
                        q.source = src.to_string();
                        if *src != "MANUAL" {
                            (q.band, q.ant) = (3, 4);
                        }
                        true
                    } else {
                        let band = f.get("band").map_or(q.band, |b| b.parse().unwrap());
                        let ant: u8 = f.get("rxant").map_or(q.ant, |a| a.parse().unwrap());
                        let allowed = q.source == "MANUAL" && ant != 8 && (band == 0 || ant == q.ant || (band == 3 && ant == 5));
                        if allowed {
                            (q.band, q.ant) = (band, ant);
                        }
                        allowed
                    };
                    out += &format!("R{seq}|{}|\n", if ok { 0 } else { 20 });
                } else {
                    out += &format!("R{seq}|10|\n");
                }
                w.write_all(out.as_bytes()).await.unwrap();
            }
        }
    }

    fn sets(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<String> {
        let mut sent = Vec::new();
        while let Ok(c) = rx.try_recv() {
            sent.push(c);
        }
        sent
    }

    #[test]
    fn disconnected_kept_and_put_back_never_while_transmitting() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = std::env::temp_dir().join(format!("qsox-genius-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let memory = dir.join("before.json");
        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(stand_in(listener, tx));

            let r = read(&addr).await.unwrap();
            assert_eq!((r.version.as_str(), r.antennas.len(), r.ports[0].source.as_str()), ("4.1.19", 8, "FLEX"));
            sets(&mut rx);

            assert_eq!(disconnect(&addr, &[1, 2], 0, &memory).await.unwrap(), "Radio A and B disconnected: on no antenna");
            let sent = sets(&mut rx);
            let changes: Vec<&String> = sent.iter().filter(|c| c.starts_with("port set")).collect();
            assert_eq!(changes, ["port set 1 source=MANUAL", "port set 1 band=0 rxant=0 txant=0", "port set 2 source=MANUAL", "port set 2 band=0 rxant=0 txant=0"]);
            // B was transmitting when first looked at: it was looked at again, and switched only once it had stopped.
            let b_set = sent.iter().position(|c| c == "port set 2 source=MANUAL").unwrap();
            assert!(sent[..b_set].iter().filter(|c| *c == "port get 2").count() >= 2, "{sent:?}");
            // Kept in the file: put back after QSOXchange has been closed, too.
            assert!(load_before(&memory).contains_key(&before_key(&addr, 1)));

            assert_eq!(reconnect(&addr, &[1, 2], &memory).await.unwrap(), "Radio A back to following the band, radio B back on antenna 5");
            let changes: Vec<String> = sets(&mut rx).into_iter().filter(|c| c.starts_with("port set")).collect();
            assert_eq!(changes, ["port set 1 source=AUTO", "port set 2 source=MANUAL", "port set 2 band=3 rxant=5 txant=5"]);
            assert!(!memory.exists(), "nothing left to put back");

            // A spare port it won't use: no antenna instead, said so.
            let said = disconnect(&addr, &[1], 8, &memory).await.unwrap();
            assert_eq!(said, "Radio A disconnected: on no antenna (the Antenna Genius wouldn't use port 8: it may have no bands set for it)");
            assert_eq!(reconnect(&addr, &[1], &memory).await.unwrap(), "Radio A back to following the band");

            assert!(read("127.0.0.1:1").await.is_err());
            assert!(disconnect(&addr, &[], 0, &memory).await.unwrap_err().contains("Choose"));
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
