//! An Icom radio's CI-V (rig/civ.rs) on Android: the IC-705 over Bluetooth Low Energy (rig/ble.rs), paired the first
//! time with the radio's Pairing Reception on (MENU › SET › Bluetooth Set › <<Pairing Reception>>) and known to it
//! from then on by this device's ID, kept in the settings folder; or any Icom on the USB port (rig/usb.rs: the
//! IC-7100, IC-7300, IC-9700…), at its CI-V address, with no pairing.

use super::{ble, usb};
use super::civ::{self, Frame};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// The last CI-V bytes each way, for Settings › Radio to show when something won't work (in hex, newest last).
static TRACE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const TRACE_LINES: usize = 60;

fn trace(dir: &str, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    let line = format!("{} {dir} {}", chrono::Utc::now().format("%H:%M:%S%.3f"), hex.join(" "));
    let mut t = TRACE.lock().unwrap_or_else(|e| e.into_inner());
    t.push_back(line);
    while t.len() > TRACE_LINES {
        t.pop_front();
    }
}

/// The CI-V traffic kept: what was sent (→) and what came back (←).
pub fn traffic() -> Vec<String> {
    TRACE.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

/// The name the radio lists us by, among its paired devices.
const NAME: &str = "QSOXchange";
/// How long the radio may take to answer a question.
const ANSWER: Duration = Duration::from_millis(1200);
/// Between reads of what's come in.
const TICK: Duration = Duration::from_millis(30);

/// How the radio is reached.
#[derive(Clone, Copy, PartialEq)]
enum Link {
    Ble,
    Usb,
}

pub struct Client {
    app: AppHandle,
    link: Link,
    /// The radio's name, for what's said of it ("The IC-7100 didn't answer").
    name: String,
    to: u8,
    buf: Vec<u8>,
    heard: Heard,
    /// While polling: the traffic isn't kept, so what tuning, PTT and CW sent and got stays in it.
    quiet: bool,
}

/// What the radio has said of itself: its frequency, mode, data mode, and whether it's transmitting.
#[derive(Debug, Default, PartialEq)]
struct Heard {
    freq: Option<u64>,
    mode: Option<u8>,
    data: bool,
    ptt: Option<bool>,
}

impl Heard {
    /// What a message from the radio (at `radio`) says of it, asked for or sent of its own accord (CI-V
    /// Transceive, to 00, everyone). Messages between others on the bus are passed over.
    fn learn(&mut self, radio: u8, f: &Frame) {
        if f.from != radio || !(f.to == civ::CONTROLLER || f.to == 0x00) {
            return;
        }
        match (f.cmd, f.data.as_slice()) {
            (0x00 | civ::READ_FREQ, d) => {
                if let Some(hz) = civ::bcd_freq(d) {
                    self.freq = Some(hz);
                }
            }
            (0x01 | civ::READ_MODE, [mode, ..]) => self.mode = Some(*mode),
            (0x1A, [0x06, on, ..]) => self.data = *on != 0,
            (0x1C, [0x00, on]) => self.ptt = Some(*on != 0),
            _ => {}
        }
    }

    /// The mode as Hamlib names it.
    fn mode_name(&self) -> &'static str {
        self.mode.and_then(|m| civ::mode_name(m, self.data)).unwrap_or("USB")
    }
}

/// This device's ID for the radio (as a UUID is written): made once, then kept, so the radio knows us again.
pub fn device_id(config_dir: &Path) -> String {
    let path = config_dir.join("ic705-id.txt");
    if let Ok(id) = std::fs::read_to_string(&path)
        && id.trim().len() == 36
    {
        return id.trim().to_string();
    }
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02X}")).collect();
    let id = format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]);
    let _ = std::fs::create_dir_all(config_dir);
    let _ = std::fs::write(&path, &id);
    id
}

impl Client {
    /// Connect to the radio at `address` and pair (or, paired before, be let in): ready for CI-V once it says so.
    pub async fn connect(app: &AppHandle, address: &str, id: &str) -> Result<Self, String> {
        if address.trim().is_empty() {
            return Err("Choose your IC-705 first: Settings › Radio › Find radio".into());
        }
        ble::connect(app, address.trim()).await?;
        let mut c = Client {
            app: app.clone(),
            link: Link::Ble,
            name: "IC-705".into(),
            to: civ::IC705,
            buf: Vec::new(),
            heard: Heard::default(),
            quiet: false,
        };
        let [hello, name, token] = civ::pairing(id, NAME);
        // The ID, the name and the token, in turn (Android sends each only once the last is written), then access to
        // the CI-V. The radio answers the name only while pairing, so its answers aren't waited for: that cost
        // seconds on every connect.
        c.send(&hello).await?;
        c.send(&name).await?;
        c.send(&token).await?;
        let granted = c.until(Duration::from_secs(8), |_, p| p.iter().any(|(cmd, _)| *cmd == civ::ACCESS_GRANTED)).await?;
        if !granted {
            ble::disconnect(app).await;
            return Err("The IC-705 didn't let QSOXchange in. The first time, put it in pairing: MENU › SET › \
                        Bluetooth Set › <<Pairing Reception>>, then connect again (and accept QSOXchange on the radio)"
                .into());
        }
        Ok(c)
    }

    /// An Icom on the USB port (`device`, as "10c4:ea60") at `baud`, at CI-V address `to`: opened, and asked its
    /// frequency, so a wrong address or baud rate is said now rather than as silence later.
    pub async fn connect_usb(app: &AppHandle, device: &str, baud: u32, to: u8, name: &str) -> Result<Self, String> {
        if device.trim().is_empty() {
            return Err("Plug the radio in by USB and choose it first: Settings › Radio › Find my radio".into());
        }
        let baud = if baud == 0 { 19200 } else { baud };
        usb::open(app, device.trim(), baud).await?;
        let mut c = Client {
            app: app.clone(),
            link: Link::Usb,
            name: if name.trim().is_empty() { "radio".into() } else { name.trim().to_string() },
            to,
            buf: Vec::new(),
            heard: Heard::default(),
            quiet: false,
        };
        if c.poll().await.is_err() {
            usb::close(app).await;
            return Err(format!(
                "The {} didn't answer at CI-V address {to:02X}h, {baud} baud. On the radio, MENU › SET › Connectors › \
                 CI-V: set CI-V USB Baud Rate to {baud} (or Auto) and CI-V Address to {to:02X}h (or choose the radio's \
                 own here)",
                c.name
            ));
        }
        Ok(c)
    }

    /// Close the link, whichever it is.
    pub async fn close(app: &AppHandle) {
        ble::disconnect(app).await;
        usb::close(app).await;
    }

    async fn send(&self, bytes: &[u8]) -> Result<(), String> {
        if !self.quiet {
            trace("→", bytes);
        }
        match self.link {
            Link::Ble => ble::write(&self.app, bytes).await,
            Link::Usb => usb::write(&self.app, bytes).await,
        }
    }

    async fn ask(&self, cmd: u8, data: &[u8]) -> Result<(), String> {
        self.send(&civ::frame(self.to, cmd, data)).await
    }

    /// Read what comes in for up to `wait`, keeping what the radio says of itself, until `done` (given the messages
    /// and pairing replies so far) says enough. Whether it did; an error if the radio's gone.
    async fn until(&mut self, wait: Duration, mut done: impl FnMut(&[Frame], &[(u8, Vec<u8>)]) -> bool) -> Result<bool, String> {
        let end = Instant::now() + wait;
        let mut frames = Vec::new();
        let mut pairing = Vec::new();
        loop {
            let (bytes, connected) = match self.link {
                Link::Ble => ble::read(&self.app).await?,
                Link::Usb => usb::read(&self.app).await?,
            };
            if !self.quiet {
                trace("←", &bytes);
            }
            self.buf.extend(bytes);
            let (f, p) = civ::take_frames(&mut self.buf);
            for frame in &f {
                self.heard.learn(self.to, frame);
            }
            frames.extend(f);
            pairing.extend(p);
            if done(&frames, &pairing) {
                return Ok(true);
            }
            if !connected {
                return Err(match self.link {
                    Link::Ble => format!("The {} disconnected over Bluetooth", self.name),
                    Link::Usb => format!("The {} disconnected from USB (unplugged, or switched off)", self.name),
                });
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            tokio::time::sleep(TICK).await;
        }
    }

    fn answered(frames: &[Frame], cmd: u8, sub: Option<u8>) -> bool {
        frames.iter().any(|f| f.to == civ::CONTROLLER && f.cmd == cmd && sub.is_none_or(|s| f.data.first() == Some(&s)))
    }

    /// The radio's frequency and mode (as Hamlib names them), and whether it's transmitting, asked afresh.
    pub async fn poll(&mut self) -> Result<(u64, String), String> {
        self.quiet = true;
        let polled = self.poll_now().await;
        self.quiet = false;
        polled
    }

    async fn poll_now(&mut self) -> Result<(u64, String), String> {
        self.ask(civ::READ_FREQ, &[]).await?;
        self.ask(civ::READ_MODE, &[]).await?;
        self.ask(civ::DATA_MODE[0], &[civ::DATA_MODE[1]]).await?;
        self.ask(civ::PTT[0], &[civ::PTT[1]]).await?;
        self.until(ANSWER, |f, _| {
            Self::answered(f, civ::READ_FREQ, None)
                && Self::answered(f, civ::READ_MODE, None)
                && Self::answered(f, 0x1A, Some(0x06))
                && Self::answered(f, 0x1C, Some(0x00))
        })
        .await?;
        let hz = self.heard.freq.ok_or_else(|| format!("The {} didn't say its frequency", self.name))?;
        Ok((hz, self.heard.mode_name().to_string()))
    }

    pub fn transmitting(&self) -> Option<bool> {
        self.heard.ptt
    }

    /// The radio's answer to what was just sent: done (FB, true), not done (FA, false), or none in time.
    async fn answer(&mut self) -> Result<Option<bool>, String> {
        let mut said = None;
        self.until(ANSWER, |f, _| {
            said = f.iter().rev().find(|x| x.to == civ::CONTROLLER && (x.cmd == civ::OK || x.cmd == civ::NG)).map(|x| x.cmd);
            said.is_some()
        })
        .await?;
        Ok(said.map(|c| c == civ::OK))
    }

    /// Wait for the radio to say done (FB) or not (FA) to what was just sent: an error for not.
    async fn done(&mut self, what: &str) -> Result<(), String> {
        match self.answer().await? {
            Some(false) => Err(format!("The {} wouldn't {what}", self.name)),
            _ => Ok(()),
        }
    }

    pub async fn set_ptt(&mut self, on: bool) -> Result<(), String> {
        self.ask(civ::PTT[0], &[civ::PTT[1], u8::from(on)]).await?;
        self.done(if on { "transmit" } else { "stop transmitting" }).await
    }

    /// Tune to `hz`, after the mode (as Hamlib names it) if given.
    pub async fn tune(&mut self, hz: u64, mode: Option<&str>) -> Result<(), String> {
        if let Some((code, data)) = mode.and_then(civ::mode_code) {
            self.ask(civ::SET_MODE, &[code]).await?;
            self.done("change mode").await?;
            // The data mode on or off with it (USB-D for FT8; plain USB for phone), with the filter it had.
            self.ask(civ::DATA_MODE[0], &[civ::DATA_MODE[1], u8::from(data), if data { 0x01 } else { 0x00 }]).await?;
            let _ = self.done("change its data mode").await;
        }
        // The frequency: Icom's command for it (05), and if the radio says no (on a memory channel, which takes no
        // frequency), to its VFO and again, then the selected VFO's own command (25 00), which newer Icoms have (the
        // IC-7100 hasn't: it takes 05 on its VFO).
        let bcd = civ::freq_bcd(hz);
        self.ask(civ::SET_FREQ, &bcd).await?;
        if self.answer().await? == Some(true) {
            return Ok(());
        }
        self.ask(civ::VFO_MODE, &[]).await?;
        let _ = self.answer().await?;
        self.ask(civ::SET_FREQ, &bcd).await?;
        if self.answer().await? == Some(true) {
            return Ok(());
        }
        let mut selected = vec![0x00];
        selected.extend(bcd);
        self.ask(civ::SET_VFO_FREQ, &selected).await?;
        match self.answer().await? {
            Some(true) => Ok(()),
            Some(false) => Err(format!("The {} wouldn't take the frequency (05 and 25 refused): Settings › Radio shows what it said", self.name)),
            None => Err(format!("The {} didn't answer the frequency: Settings › Radio shows what was sent", self.name)),
        }
    }

    /// Send CW with the radio's own keyer, at `wpm`.
    pub async fn send_cw(&mut self, text: &str, wpm: u32) -> Result<(), String> {
        let level = civ::level_bcd(civ::wpm_level(wpm));
        self.ask(civ::LEVEL, &[0x0C, level[0], level[1]]).await?;
        let _ = self.done("set the CW speed").await;
        for piece in civ::cw_pieces(text) {
            self.ask(civ::SEND_CW, &piece).await?;
            self.done("send CW (is it in CW, with break-in on?)").await?;
        }
        Ok(())
    }

    pub async fn stop_cw(&mut self) -> Result<(), String> {
        self.ask(civ::SEND_CW, &[0xFF]).await?;
        self.done("stop sending CW").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_radio(bytes: &[u8]) -> Frame {
        let mut buf = bytes.to_vec();
        civ::take_frames(&mut buf).0.remove(0)
    }

    #[test]
    fn what_the_radio_says_of_itself() {
        let mut h = Heard::default();
        // Answers to our questions: 14.285 MHz, USB, data mode off, receiving.
        for msg in [
            &[0xFE, 0xFE, 0xE0, 0xA4, 0x03, 0x00, 0x50, 0x28, 0x14, 0x00, 0xFD][..],
            &[0xFE, 0xFE, 0xE0, 0xA4, 0x04, 0x01, 0x02, 0xFD],
            &[0xFE, 0xFE, 0xE0, 0xA4, 0x1A, 0x06, 0x00, 0x00, 0xFD],
            &[0xFE, 0xFE, 0xE0, 0xA4, 0x1C, 0x00, 0x00, 0xFD],
        ] {
            h.learn(civ::IC705, &from_radio(msg));
        }
        assert_eq!(h, Heard { freq: Some(14_285_000), mode: Some(0x01), data: false, ptt: Some(false) });
        assert_eq!(h.mode_name(), "USB");
        // The dial turned, and data mode on (FT8), said of its own accord to everyone.
        h.learn(civ::IC705, &from_radio(&[0xFE, 0xFE, 0x00, 0xA4, 0x00, 0x00, 0x40, 0x07, 0x14, 0x00, 0xFD]));
        h.learn(civ::IC705, &from_radio(&[0xFE, 0xFE, 0xE0, 0xA4, 0x1A, 0x06, 0x01, 0x01, 0xFD]));
        assert_eq!((h.freq, h.mode_name()), (Some(14_074_000), "PKTUSB"));
        // Transmitting.
        h.learn(civ::IC705, &from_radio(&[0xFE, 0xFE, 0xE0, 0xA4, 0x1C, 0x00, 0x01, 0xFD]));
        assert_eq!(h.ptt, Some(true));
        // Another radio's news, or our own question echoed back, change nothing.
        let before = (h.freq, h.mode, h.data, h.ptt);
        h.learn(civ::IC705, &from_radio(&[0xFE, 0xFE, 0x00, 0x94, 0x00, 0x00, 0x00, 0x10, 0x07, 0x00, 0xFD]));
        h.learn(civ::IC705, &from_radio(&[0xFE, 0xFE, 0xA4, 0xE0, 0x03, 0xFD]));
        assert_eq!((h.freq, h.mode, h.data, h.ptt), before);
    }

    #[test]
    fn an_ic7100_on_usb_is_heard_at_its_own_address() {
        let ic7100 = 0x88;
        let mut h = Heard::default();
        // Its answers (to E0, from 88): 7.144 MHz LSB; then the dial turned, told to everyone (Transceive).
        h.learn(ic7100, &from_radio(&[0xFE, 0xFE, 0xE0, 0x88, 0x03, 0x00, 0x40, 0x14, 0x07, 0x00, 0xFD]));
        h.learn(ic7100, &from_radio(&[0xFE, 0xFE, 0xE0, 0x88, 0x04, 0x00, 0x01, 0xFD]));
        assert_eq!((h.freq, h.mode_name()), (Some(7_144_000), "LSB"));
        h.learn(ic7100, &from_radio(&[0xFE, 0xFE, 0x00, 0x88, 0x00, 0x00, 0x50, 0x14, 0x07, 0x00, 0xFD]));
        assert_eq!(h.freq, Some(7_145_000));
        // With CI-V USB Echo Back on, our own question comes back (to 88, from E0): passed over, as is an IC-705's news.
        h.learn(ic7100, &from_radio(&[0xFE, 0xFE, 0x88, 0xE0, 0x03, 0xFD]));
        h.learn(ic7100, &from_radio(&[0xFE, 0xFE, 0x00, 0xA4, 0x00, 0x00, 0x00, 0x10, 0x07, 0x00, 0xFD]));
        assert_eq!(h.freq, Some(7_145_000));
        // A question to it is addressed to it.
        assert_eq!(civ::frame(ic7100, civ::READ_FREQ, &[]), vec![0xFE, 0xFE, 0x88, 0xE0, 0x03, 0xFD]);
    }

    #[test]
    fn this_devices_id_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("qsox-ic705-id-{}", std::process::id()));
        let id = device_id(&dir);
        assert_eq!(id.len(), 36);
        assert_eq!(id.matches('-').count(), 4);
        assert_eq!(device_id(&dir), id, "the radio knows us again by it");
        std::fs::remove_dir_all(&dir).ok();
    }
}
