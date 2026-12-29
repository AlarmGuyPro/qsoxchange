//! A Yaesu on the phone's USB port (rig/usb.rs), on Android: the CAT commands its newer radios share (the FTX-1,
//! FTDX10, FTDX101, FT-710, FT-991A and FT-891), each a few letters and digits ended by a semicolon. FA for the
//! frequency, MD0 for the mode, TX for transmitting. Their USB port is a CP2105 with two serial ports: CAT is on the
//! first (Enhanced) one, which is the one opened. On a computer a Yaesu goes through Hamlib instead.

use super::usb;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// The last CAT text each way, for Settings › Radio to show when something won't work (newest last).
static TRACE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const TRACE_LINES: usize = 60;

fn trace(dir: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    let line = format!("{} {dir} {text}", chrono::Utc::now().format("%H:%M:%S%.3f"));
    let mut t = TRACE.lock().unwrap_or_else(|e| e.into_inner());
    t.push_back(line);
    while t.len() > TRACE_LINES {
        t.pop_front();
    }
}

/// The CAT traffic kept: what was sent (→) and what came back (←).
pub fn traffic() -> Vec<String> {
    TRACE.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

/// How long the radio may take to answer.
const ANSWER: Duration = Duration::from_millis(1000);
const TICK: Duration = Duration::from_millis(30);

/// A Yaesu's mode (the MD0 answer's code) as Hamlib names it.
pub fn mode_name(code: char) -> Option<&'static str> {
    Some(match code {
        '1' => "LSB",
        '2' => "USB",
        '3' => "CW",
        '4' | 'B' => "FM",
        '5' | 'D' => "AM",
        '6' => "RTTY",
        '7' => "CWR",
        '8' => "PKTLSB",
        '9' => "RTTYR",
        'A' | 'F' => "PKTFM",
        'C' | 'E' => "PKTUSB",
        _ => return None,
    })
}

/// The MD0 code for a mode as Hamlib names it.
pub fn mode_code(name: &str) -> Option<char> {
    Some(match name.to_ascii_uppercase().as_str() {
        "LSB" => '1',
        "USB" => '2',
        "CW" => '3',
        "FM" => '4',
        "AM" => '5',
        "RTTY" => '6',
        "CWR" => '7',
        "PKTLSB" => '8',
        "RTTYR" => '9',
        "PKTFM" => 'A',
        "PKTUSB" => 'C',
        _ => return None,
    })
}

/// What the radio has said of itself.
#[derive(Debug, Default, PartialEq)]
struct Heard {
    freq: Option<u64>,
    mode: Option<char>,
    ptt: Option<bool>,
}

impl Heard {
    /// What one answer (without its semicolon) says. "?" (a command it didn't take) and others are passed over.
    fn learn(&mut self, answer: &str) {
        if let Some(digits) = answer.strip_prefix("FA") {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                self.freq = digits.parse().ok();
            }
        } else if let Some(rest) = answer.strip_prefix("MD0") {
            if let Some(c) = rest.chars().next() {
                self.mode = Some(c.to_ascii_uppercase());
            }
        } else if let Some(rest) = answer.strip_prefix("TX") {
            // 0 receiving; 1 transmitting by CAT, 2 by the radio's own PTT (the mic, a foot switch).
            if let Some(c) = rest.chars().next() {
                self.ptt = Some(c != '0');
            }
        }
    }
}

/// The answers in `buf` (each ended by ";"), taken out of it; a part-answer stays for the next read.
fn take_answers(buf: &mut String) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(i) = buf.find(';') {
        let answer: String = buf[..i].trim().to_string();
        buf.drain(..=i);
        if !answer.is_empty() {
            out.push(answer);
        }
    }
    out
}

pub struct Client {
    app: AppHandle,
    name: String,
    buf: String,
    heard: Heard,
    quiet: bool,
}

impl Client {
    /// A Yaesu on the USB port (`device`, as "10c4:ea70") at `baud`: opened, and asked its frequency, so a wrong baud
    /// rate is said now rather than as silence later.
    pub async fn connect_usb(app: &AppHandle, device: &str, baud: u32, name: &str) -> Result<Self, String> {
        if device.trim().is_empty() {
            return Err("Plug the radio in by USB and choose it first: Settings › Radio › Find my radio".into());
        }
        let baud = if baud == 0 { 38400 } else { baud };
        usb::open(app, device.trim(), baud).await?;
        let mut c = Client {
            app: app.clone(),
            name: if name.trim().is_empty() { "radio".into() } else { name.trim().to_string() },
            buf: String::new(),
            heard: Heard::default(),
            quiet: false,
        };
        if c.poll().await.is_err() {
            usb::close(app).await;
            return Err(format!(
                "The {} didn't answer at {baud} baud. On the radio, set its CAT RATE to {baud} (MENU › OPERATION \
                 SETTING › GENERAL, or CAT-1 RATE on the FTX-1), and check the cable is in its USB port",
                c.name
            ));
        }
        Ok(c)
    }

    async fn send(&self, text: &str) -> Result<(), String> {
        if !self.quiet {
            trace("→", text);
        }
        usb::write(&self.app, text.as_bytes()).await
    }

    /// Read for up to `wait`, keeping what the radio says, until `done` (given the answers so far) says enough.
    async fn until(&mut self, wait: Duration, mut done: impl FnMut(&[String]) -> bool) -> Result<bool, String> {
        let end = Instant::now() + wait;
        let mut answers = Vec::new();
        loop {
            let (bytes, connected) = usb::read(&self.app).await?;
            let text = String::from_utf8_lossy(&bytes);
            if !self.quiet {
                trace("←", &text);
            }
            self.buf.push_str(&text);
            let got = take_answers(&mut self.buf);
            for a in &got {
                self.heard.learn(a);
            }
            answers.extend(got);
            if done(&answers) {
                return Ok(true);
            }
            if !connected {
                return Err(format!("The {} disconnected from USB (unplugged, or switched off)", self.name));
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            tokio::time::sleep(TICK).await;
        }
    }

    /// The radio's frequency and mode (as Hamlib names them), and whether it's transmitting, asked afresh.
    pub async fn poll(&mut self) -> Result<(u64, String), String> {
        self.quiet = true;
        let polled = self.poll_now().await;
        self.quiet = false;
        polled
    }

    async fn poll_now(&mut self) -> Result<(u64, String), String> {
        self.heard.freq = None;
        self.send("FA;MD0;TX;").await?;
        let has = |a: &[String], p: &str| a.iter().any(|x| x.starts_with(p));
        self.until(ANSWER, |a| has(a, "FA") && has(a, "MD0") && has(a, "TX")).await?;
        let hz = self.heard.freq.ok_or_else(|| format!("The {} didn't say its frequency", self.name))?;
        let mode = self.heard.mode.and_then(mode_name).unwrap_or("USB");
        Ok((hz, mode.to_string()))
    }

    pub fn transmitting(&self) -> Option<bool> {
        self.heard.ptt
    }

    /// Wait briefly for a "?" (a command the radio didn't take), and say so as an error.
    async fn refused(&mut self, what: &str) -> Result<(), String> {
        let mut no = false;
        self.until(Duration::from_millis(150), |a| {
            no = a.iter().any(|x| x == "?");
            no
        })
        .await?;
        if no { Err(format!("The {} wouldn't {what}", self.name)) } else { Ok(()) }
    }

    pub async fn set_ptt(&mut self, on: bool) -> Result<(), String> {
        self.send(if on { "TX1;" } else { "TX0;" }).await?;
        self.refused(if on { "transmit" } else { "stop transmitting" }).await
    }

    /// Tune to `hz`, after the mode (as Hamlib names it) if given.
    pub async fn tune(&mut self, hz: u64, mode: Option<&str>) -> Result<(), String> {
        if let Some(code) = mode.and_then(mode_code) {
            self.send(&format!("MD0{code};")).await?;
            self.refused("change mode").await?;
        }
        self.send(&format!("FA{hz:09};")).await?;
        self.refused("take the frequency").await
    }

    /// CW from the keyboard: a Yaesu's CAT sends only its own keyer memories, not text, so it's said plainly.
    pub async fn send_cw(&mut self, _text: &str, _wpm: u32) -> Result<(), String> {
        Err(format!("CW from QSOXchange isn't sent through a Yaesu's CAT: use the {}'s keyer memories", self.name))
    }

    pub async fn stop_cw(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_split_at_semicolons_keeping_a_part_one() {
        let mut buf = String::from("FA014074000;MD0C;TX0;FA0071");
        assert_eq!(take_answers(&mut buf), vec!["FA014074000", "MD0C", "TX0"]);
        assert_eq!(buf, "FA0071");
        buf.push_str("44000;");
        assert_eq!(take_answers(&mut buf), vec!["FA007144000"]);
    }

    #[test]
    fn what_the_radio_says_of_itself() {
        let mut h = Heard::default();
        for a in ["FA014074000", "MD0C", "TX0"] {
            h.learn(a);
        }
        assert_eq!(h, Heard { freq: Some(14_074_000), mode: Some('C'), ptt: Some(false) });
        assert_eq!(mode_name('C'), Some("PKTUSB"));
        // Keyed from its own mic (2), then a command it didn't take: nothing changes for "?".
        h.learn("TX2");
        h.learn("?");
        assert_eq!(h.ptt, Some(true));
        // Older 8-digit answers read the same.
        h.learn("FA07144000");
        assert_eq!(h.freq, Some(7_144_000));
    }

    #[test]
    fn modes_both_ways() {
        for m in ["LSB", "USB", "CW", "CWR", "FM", "AM", "RTTY", "RTTYR", "PKTUSB", "PKTLSB", "PKTFM"] {
            assert_eq!(mode_name(mode_code(m).unwrap()), Some(m), "{m}");
        }
        assert_eq!(mode_code("DIGU"), None);
        assert_eq!(format!("FA{:09};", 7_144_000u64), "FA007144000;");
    }
}
