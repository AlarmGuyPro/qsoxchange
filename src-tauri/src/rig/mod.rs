pub mod ble;
pub mod civ;
pub mod flex;
mod flrig;
mod icom;
pub mod hamlib;
mod rigctld;
mod yaesu;
pub mod tci;
pub mod usb;

use crate::cw::CwOp;
use crate::lock::LockExt;
use crate::bands;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tokio::sync::{mpsc, oneshot};
use tauri::{AppHandle, Emitter, Manager};

pub const STATUS_EVENT: &str = "rig-status";

/// Forget the IC-705 chosen: its link dropped, to be found and chosen afresh. This device's ID is kept: a new one
/// was a stranger the radio ignored until it was put in Pairing Reception again, which made Forget the fault.
pub async fn icom_forget(app: &AppHandle) {
    ble::disconnect(app).await;
}

/// The IC-705's CI-V traffic kept, for Settings › Radio.
/// A connection refused, said as what it means: nothing at that address listens on that port. A TCI or FLRig host is the
/// computer the program runs on, not the radio: the FlexRadio's address, kept from choosing FlexRadio before, was
/// refused with "IO error: Connection refused (os error 61)", which didn't say so.
fn refused(kind: RigKind, host: &str, e: String) -> String {
    if !e.to_ascii_lowercase().contains("refused") {
        return e;
    }
    let local = matches!(host.trim(), "127.0.0.1" | "localhost" | "::1");
    let advice = match kind {
        RigKind::Tci if local => "Turn the TCI server on in the SDR program (AetherSDR, ExpertSDR, Thetis) and check its port.",
        RigKind::Tci => {
            "Turn the TCI server on in the SDR program (AetherSDR, ExpertSDR, Thetis) and check its port. Host is the computer \
             the SDR program runs on (127.0.0.1 if it's this one), not the radio's address."
        }
        RigKind::Flrig if local => "Start FLRig, and check its XML-RPC port (12345 unless it's been changed).",
        RigKind::Flrig => "Start FLRig, and check its XML-RPC port. Host is the computer FLRig runs on (127.0.0.1 if it's this one).",
        RigKind::Rigctld => "Start rigctld, and check its port (4532 unless it's been changed with -t).",
        RigKind::Flex => "Check it's the FlexRadio's address: Find radios fills it in.",
        _ => "",
    };
    let at = e.split(": ").next().unwrap_or(&e);
    format!("{at}: nothing is listening there (connection refused). {advice}").trim_end().to_string()
}

/// What went to and from a radio on the phone (an Icom's CI-V, a Yaesu's CAT), for Settings › Radio.
pub fn icom_traffic() -> Vec<String> {
    let mut t = icom::traffic();
    t.extend(yaesu::traffic());
    t
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigKind {
    #[default]
    None,
    /// A radio on a serial or USB port, through a rigctld we start ourselves.
    Hamlib,
    Rigctld,
    Flrig,
    /// ExpertSDR / cudaSDR Transceiver Control Interface.
    Tci,
    /// FlexRadio 6000, 8000 and Aurora series over the SmartSDR API.
    Flex,
    /// An Icom IC-705 over Bluetooth Low Energy (the Android app): its CI-V.
    Ic705,
    /// An Icom on the USB port (the Android app: an IC-7100, IC-7300…): its CI-V, at its address.
    IcomUsb,
    /// A Yaesu on the USB port (the Android app: an FTX-1, FTDX10, FT-710, FT-991A, FT-891…): its CAT.
    YaesuUsb,
}

impl RigKind {
    /// A link Android holds (Bluetooth, USB), closed there: Android's open closes the last one itself, in order.
    fn android_link(self) -> bool {
        matches!(self, RigKind::Ic705 | RigKind::IcomUsb | RigKind::YaesuUsb)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RigConfig {
    pub kind: RigKind,
    pub host: String,
    pub port: u16,
    pub poll_ms: u64,
    /// TCI and FlexRadio: mark logged contacts on the SDR's band display.
    pub spots: bool,
    /// Hamlib: rig model number, serial port and baud rate (0 for the radio's default).
    pub model: u32,
    pub serial_port: String,
    pub baud: u32,
    /// Hamlib: extra rigctld options, e.g. `--set-conf=civaddr=0xA2`.
    pub rigctld_args: String,
    /// Hamlib: run rigctld on `share_port` (on this computer only), so WSJT-X, JTDX or another program can use
    /// the radio through it ("Hamlib NET rigctl") while QSOXchange does.
    pub share: bool,
    pub share_port: u16,
    /// IC-705 over Bluetooth: the radio's Bluetooth address, and its name as found.
    pub ble_address: String,
    pub ble_name: String,
    /// An Icom on USB: the USB device ("10c4:ea60") and its name as found, the radio's model (for what's said of
    /// it) and its CI-V address (the IC-7100's is 88h). Its baud rate is `baud` (0: 19200).
    pub usb_device: String,
    pub usb_name: String,
    pub icom_model: String,
    pub civ_address: u8,
    /// A Yaesu on USB: its model ("FTX-1"), for what's said of it.
    pub yaesu_model: String,
}

impl Default for RigConfig {
    fn default() -> Self {
        RigConfig {
            kind: RigKind::None,
            host: "127.0.0.1".into(),
            port: 4532,
            poll_ms: 500,
            spots: true,
            model: 0,
            serial_port: String::new(),
            baud: 0,
            rigctld_args: String::new(),
            share: false,
            share_port: 4532,
            ble_address: String::new(),
            ble_name: String::new(),
            usb_device: String::new(),
            usb_name: String::new(),
            icom_model: "IC-7100".into(),
            civ_address: 0x88,
            yaesu_model: "FTX-1".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RigStatus {
    pub connected: bool,
    pub freq_hz: Option<u64>,
    pub band: Option<String>,
    /// Contest mode (PH, CW, RY, DG) derived from the radio's mode.
    pub mode: Option<String>,
    pub rig_mode: Option<String>,
    /// The radio is transmitting (keyed by anything: the keyer, the microphone, WSJT-X), or None if it can't say.
    pub transmitting: Option<bool>,
    pub error: Option<String>,
}

/// Map a Hamlib or FLRig mode name to a Cabrillo contest mode.
pub fn contest_mode(rig_mode: &str) -> Option<&'static str> {
    let m = rig_mode.trim().to_ascii_uppercase();
    if m.starts_with("CW") {
        Some("CW")
    } else if m.starts_with("RTTY") || m == "FSK" || m == "FSK-R" {
        Some("RY")
    } else if ["USB", "LSB", "AM", "FM", "WFM", "FMN", "NFM", "SAM", "DSB", "SSB"]
        .iter()
        .any(|x| m == *x || m.starts_with(&format!("{x}-")))
    {
        if m.contains("-D") { Some("DG") } else { Some("PH") }
    } else if ["D-STAR", "DSTAR", "DV", "FDV", "FREEDV"].contains(&m.as_str()) {
        // Digital voice is a phone mode for contest purposes.
        Some("PH")
    } else if m.starts_with("PKT") || m.starts_with("DATA") || m.starts_with("DIG") || m.starts_with("PSK") {
        Some("DG")
    } else {
        None
    }
}

/// A log's mode (SSB, CW, FT8…) as the radio's mode, the way each kind of connection names it: SSB on the sideband
/// the band uses (upper on 60 m and from 10 MHz), and data modes on upper sideband data.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ModeNames {
    Hamlib,
    Flex,
    Flrig,
}

fn radio_mode(names: ModeNames, mode: &str, hz: u64) -> Option<&'static str> {
    let mode = mode.trim().to_ascii_uppercase();
    let sideband = match mode.as_str() {
        "USB" => "usb",
        "LSB" => "lsb",
        "SSB" | "PH" => tci::modulation("SSB", hz),
        m => tci::modulation(m, hz),
    };
    let rtty = mode == "RTTY";
    Some(match (names, sideband) {
        (_, "cw") => "CW",
        (_, "lsb") => "LSB",
        (_, "usb") => "USB",
        // FLRig's other modes are named differently for each radio (USB-D, DATA-U…): left to the radio.
        (ModeNames::Flrig, _) => return None,
        (_, "am") => "AM",
        (_, "nfm") => "FM",
        (_, _) if rtty => "RTTY",
        (ModeNames::Hamlib, _) => "PKTUSB",
        (ModeNames::Flex, _) => "DIGU",
    })
}

enum Client {
    Hamlib(hamlib::Client),
    Rigctld(rigctld::Client),
    Flrig(flrig::Client),
    Tci(Box<tci::Client>),
    Flex(Box<flex::Client>),
    Icom(Box<icom::Client>),
    Yaesu(Box<yaesu::Client>),
}

impl Client {
    async fn connect(cfg: &RigConfig, app: &AppHandle, process: &hamlib::Process) -> Result<Self, String> {
        match cfg.kind {
            RigKind::Hamlib => {
                let resources = app.path().resource_dir().ok();
                hamlib::Client::start(cfg, resources.as_deref(), process.clone())
                    .await
                    .map(Client::Hamlib)
            }
            RigKind::Rigctld => rigctld::Client::connect(&cfg.host, cfg.port)
                .await
                .map(Client::Rigctld)
                .map_err(|e| refused(cfg.kind, &cfg.host, e)),
            RigKind::Flrig => flrig::Client::connect(&cfg.host, cfg.port)
                .await
                .map(Client::Flrig)
                .map_err(|e| refused(cfg.kind, &cfg.host, e)),
            RigKind::Tci => tci::Client::connect(&cfg.host, cfg.port)
                .await
                .map(|c| Client::Tci(Box::new(c)))
                .map_err(|e| refused(cfg.kind, &cfg.host, e)),
            RigKind::Flex => flex::Client::connect(&cfg.host, cfg.port)
                .await
                .map(|c| Client::Flex(Box::new(c)))
                .map_err(|e| refused(cfg.kind, &cfg.host, e)),
            RigKind::Ic705 => {
                let id = app.path().app_config_dir().map(|d| icom::device_id(&d)).map_err(|e| e.to_string())?;
                icom::Client::connect(app, &cfg.ble_address, &id).await.map(|c| Client::Icom(Box::new(c)))
            }
            RigKind::IcomUsb => icom::Client::connect_usb(app, &cfg.usb_device, cfg.baud, cfg.civ_address, &cfg.icom_model)
                .await
                .map(|c| Client::Icom(Box::new(c))),
            RigKind::YaesuUsb => yaesu::Client::connect_usb(app, &cfg.usb_device, cfg.baud, &cfg.yaesu_model)
                .await
                .map(|c| Client::Yaesu(Box::new(c))),
            RigKind::None => Err("No rig configured".into()),
        }
    }

    /// The radio's frequency and mode, at most `interval` after the last call.
    /// The radio's frequency and mode, or None when it's connected but has none
    /// to report (a FlexRadio with no slice open).
    async fn poll(&mut self, interval: Duration) -> Result<Option<(u64, String)>, String> {
        match self {
            Client::Hamlib(c) => {
                tokio::time::sleep(interval).await;
                c.poll().await.map(Some)
            }
            Client::Rigctld(c) => {
                tokio::time::sleep(interval).await;
                c.poll().await.map(Some)
            }
            Client::Flrig(c) => {
                tokio::time::sleep(interval).await;
                c.poll().await.map(Some)
            }
            Client::Icom(c) => {
                tokio::time::sleep(interval).await;
                c.poll().await.map(Some)
            }
            Client::Yaesu(c) => {
                tokio::time::sleep(interval).await;
                c.poll().await.map(Some)
            }
            Client::Tci(c) => c.poll(interval).await.map(Some),
            Client::Flex(c) => c.poll(interval).await,
        }
    }

    /// Send a raw command to the radio's control server; only TCI and FlexRadio accept any.
    async fn send(&mut self, text: &str) -> Result<(), String> {
        match self {
            Client::Tci(c) => c.send(text).await,
            Client::Flex(c) => c.send(text).await,
            _ => Ok(()),
        }
    }

    /// Key or unkey the transmitter.
    async fn set_ptt(&mut self, on: bool) -> Result<(), String> {
        match self {
            Client::Hamlib(c) => c.set_ptt(on).await,
            Client::Rigctld(c) => c.set_ptt(on).await,
            Client::Flrig(c) => c.set_ptt(on).await,
            Client::Tci(c) => c.send(if on { "trx:0,true;" } else { "trx:0,false;" }).await,
            Client::Flex(c) => c.set_ptt(on).await,
            Client::Icom(c) => c.set_ptt(on).await,
            Client::Yaesu(c) => c.set_ptt(on).await,
        }
    }

    /// Send CW with the radio's own keyer, or stop it.
    async fn cw(&mut self, op: &CwOp) -> Result<(), String> {
        match (self, op) {
            (Client::Hamlib(c), CwOp::Send(text, wpm)) => c.send_morse(text, *wpm).await,
            (Client::Hamlib(c), CwOp::Stop) => c.stop_morse().await,
            (Client::Rigctld(c), CwOp::Send(text, wpm)) => c.send_morse(text, *wpm).await,
            (Client::Rigctld(c), CwOp::Stop) => c.stop_morse().await,
            (Client::Flrig(c), CwOp::Send(text, wpm)) => c.send_cw(text, *wpm).await,
            (Client::Flrig(c), CwOp::Stop) => c.stop_cw().await,
            // TCI's CW macros: the SDR makes the Morse itself.
            (Client::Tci(c), CwOp::Send(text, wpm)) => {
                c.send(&format!("cw_macros_speed:{wpm};")).await?;
                // TCI separates its arguments with commas and ends a command with ";": neither can be in the text.
                c.send(&format!("cw_macros:0,{};", text.replace([',', ';', ':'], " "))).await
            }
            (Client::Tci(c), CwOp::Stop) => c.send("cw_macros_stop;").await,
            (Client::Flex(c), CwOp::Send(text, wpm)) => c.send_cw(text, *wpm).await,
            (Client::Flex(c), CwOp::Stop) => c.stop_cw().await,
            (Client::Icom(c), CwOp::Send(text, wpm)) => c.send_cw(text, *wpm).await,
            (Client::Icom(c), CwOp::Stop) => c.stop_cw().await,
            (Client::Yaesu(c), CwOp::Send(text, wpm)) => c.send_cw(text, *wpm).await,
            (Client::Yaesu(c), CwOp::Stop) => c.stop_cw().await,
        }
    }

    /// Tune to `hz`, and to the log's `mode` if given and the radio isn't in it already (`now`, as the radio
    /// last said), so a filter set on the radio isn't reset by every click.
    async fn tune(&mut self, hz: u64, mode: Option<&str>, now: Option<&str>) -> Result<(), String> {
        let wanted = |names| {
            mode.and_then(|m| radio_mode(names, m, hz))
                .filter(|target| !now.is_some_and(|n| n.eq_ignore_ascii_case(target)))
        };
        match self {
            Client::Hamlib(c) => c.tune(hz, wanted(ModeNames::Hamlib)).await,
            Client::Rigctld(c) => c.tune(hz, wanted(ModeNames::Hamlib)).await,
            Client::Flrig(c) => c.tune(hz, wanted(ModeNames::Flrig)).await,
            Client::Flex(c) => c.tune(hz, wanted(ModeNames::Flex)).await,
            Client::Icom(c) => c.tune(hz, wanted(ModeNames::Hamlib)).await,
            Client::Yaesu(c) => c.tune(hz, wanted(ModeNames::Hamlib)).await,
            Client::Tci(c) => {
                // Mode first: some servers move the VFO when the mode changes.
                if let Some(m) = mode {
                    c.send(&format!("modulation:0,{};", tci::modulation(m, hz))).await?;
                }
                c.send(&format!("vfo:0,0,{hz};")).await
            }
        }
    }

    /// Whether the radio is transmitting: asked of a polled radio after its frequency and mode, as a radio that
    /// pushes its changes said last. None when it can't say.
    async fn transmitting(&mut self) -> Option<bool> {
        match self {
            Client::Hamlib(c) => c.get_ptt().await,
            Client::Rigctld(c) => c.get_ptt().await,
            Client::Flrig(c) => c.get_ptt().await,
            Client::Tci(c) => c.transmitting(),
            Client::Flex(c) => c.transmitting(),
            Client::Icom(c) => c.transmitting(),
            Client::Yaesu(c) => c.transmitting(),
        }
    }

    /// Whether the radio pushes changes (TCI, FlexRadio) rather than being polled.
    fn pushes(&self) -> bool {
        matches!(self, Client::Tci(_) | Client::Flex(_))
    }

    async fn run(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Raw(text) => self.send(&text).await,
            Command::Ptt(on, done) => {
                // A refused PTT is the keyer's to report, not a reason to drop the
                // radio: if the connection itself has gone, the next poll finds out.
                let _ = done.send(self.set_ptt(on).await);
                Ok(())
            }
            Command::Transmit(audio, stop, done) => {
                let result = match self {
                    Client::Tci(c) => c.transmit(&audio, &stop).await,
                    _ => Err("Only a TCI connection carries transmit audio".into()),
                };
                let _ = done.send(result);
                Ok(())
            }
            Command::Cw(op, done) => {
                let _ = done.send(self.cw(&op).await);
                Ok(())
            }
            Command::Tune { hz, mode, now, done } => {
                // As for PTT: a refusal is reported to whoever asked, not a reason to drop the radio.
                let _ = done.send(self.tune(hz, mode.as_deref(), now.as_deref()).await);
                Ok(())
            }
        }
    }
}

/// Something for the radio connection to do between polls.
enum Command {
    /// Text for the radio's control server (TCI and FlexRadio spots).
    Raw(String),
    /// Key (true) or unkey the transmitter, then say how it went.
    Ptt(bool, oneshot::Sender<Result<(), String>>),
    /// Over TCI: key up, send this audio (mono, at the TCI rate) as the transmit
    /// audio until it ends or the flag is set, unkey, then say how it went.
    Transmit(Arc<Vec<f32>>, Arc<AtomicBool>, oneshot::Sender<Result<(), String>>),
    /// Send CW with the radio's keyer (or stop it), then say how it went.
    Cw(CwOp, oneshot::Sender<Result<(), String>>),
    /// Tune to `hz` (and the log's `mode`, unless the radio is in it `now`), then say how it went.
    Tune {
        hz: u64,
        mode: Option<String>,
        now: Option<String>,
        done: oneshot::Sender<Result<(), String>>,
    },
}

/// How long a PTT command may take before it's given up on.
const PTT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long tuning may take: a mode and a frequency, each answered over a serial port.
const TUNE_TIMEOUT: Duration = Duration::from_secs(6);

#[derive(Default)]
pub struct Rig {
    task: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<RigStatus>>,
    /// Commands queued for the radio's control server (TCI and FlexRadio spots).
    outbox: Mutex<Option<mpsc::UnboundedSender<Command>>>,
    /// The rigctld started for the current connection, if any.
    rigctld: Mutex<hamlib::Process>,
    /// How the radio is connected.
    kind: Mutex<RigKind>,
}

fn publish(app: &AppHandle, shared: &Mutex<RigStatus>, status: RigStatus) {
    let mut cur = shared.guard();
    if *cur != status {
        *cur = status.clone();
        let _ = app.emit(STATUS_EVENT, status);
    }
}

async fn run(
    app: AppHandle,
    cfg: RigConfig,
    shared: Arc<Mutex<RigStatus>>,
    mut outbox: mpsc::UnboundedReceiver<Command>,
    process: hamlib::Process,
) {
    let poll = Duration::from_millis(cfg.poll_ms.clamp(100, 5000));
    loop {
        let error = match Client::connect(&cfg, &app, &process).await {
            Ok(mut client) => loop {
                let first = !shared.guard().connected;
                let wait = if first { Duration::ZERO } else { poll };
                // Commands (PTT especially) go out as soon as they arrive, not
                // at the next poll. Radios that push changes are waited on
                // directly; polled ones only during the pause between polls,
                // so a question and its answer are never cut apart.
                let polled = if client.pushes() {
                    tokio::select! {
                        Some(cmd) = outbox.recv() => Err(cmd),
                        result = client.poll(wait) => Ok(result),
                    }
                } else {
                    tokio::select! {
                        Some(cmd) = outbox.recv() => Err(cmd),
                        _ = tokio::time::sleep(wait) => Ok(client.poll(Duration::ZERO).await),
                    }
                };
                let polled = match polled {
                    Ok(result) => result,
                    Err(cmd) => match client.run(cmd).await {
                        Ok(()) => continue,
                        Err(e) => break e,
                    },
                };
                match polled {
                    Ok(None) => publish(
                        &app,
                        &shared,
                        RigStatus {
                            connected: true,
                            ..Default::default()
                        },
                    ),
                    Ok(Some((hz, rig_mode))) => {
                        let transmitting = client.transmitting().await;
                        let status = RigStatus {
                            connected: true,
                            freq_hz: Some(hz),
                            band: bands::from_khz(hz as f64 / 1000.0).map(|b| b.name.to_string()),
                            mode: contest_mode(&rig_mode).map(str::to_string),
                            rig_mode: Some(rig_mode),
                            transmitting,
                            error: None,
                        };
                        publish(&app, &shared, status);
                    }
                    Err(e) => break e,
                }
            },
            Err(e) => e,
        };
        publish(
            &app,
            &shared,
            RigStatus {
                error: Some(error),
                ..Default::default()
            },
        );
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

impl Rig {
    pub fn start(&self, app: AppHandle, cfg: RigConfig) {
        // Connecting the IC-705 again (Connect, or Save in Settings): its link isn't closed apart, as a close sent off
        // on its own could come after the new connection had begun, and drop it. Android's connect closes the last
        // link itself, first, in order.
        self.halt(&app, !cfg.kind.android_link());
        *self.kind.guard() = cfg.kind;
        if cfg.kind == RigKind::None {
            return;
        }
        let shared = self.status.clone();
        let (tx, rx) = mpsc::unbounded_channel();
        *self.outbox.guard() = Some(tx);
        let process = hamlib::Process::default();
        *self.rigctld.guard() = process.clone();
        let handle = tauri::async_runtime::spawn(run(app, cfg, shared, rx, process));
        *self.task.guard() = Some(handle);
    }

    /// Queue a command for the radio's control server; dropped if none is running.
    pub fn send(&self, cmd: String) {
        if let Some(tx) = self.outbox.guard().as_ref() {
            let _ = tx.send(Command::Raw(cmd));
        }
    }

    /// Key or unkey the transmitter through the radio connection. Returns
    /// Ok(false) when no radio is connected, so the radio's VOX has to do it.
    pub async fn ptt(&self, on: bool) -> Result<bool, String> {
        if !self.status.guard().connected {
            return Ok(false);
        }
        let Some(tx) = self.outbox.guard().clone() else {
            return Ok(false);
        };
        let (done, result) = oneshot::channel();
        tx.send(Command::Ptt(on, done)).map_err(|_| "The radio connection has closed".to_string())?;
        match tokio::time::timeout(PTT_TIMEOUT, result).await {
            Ok(Ok(r)) => r.map(|()| true),
            Ok(Err(_)) => Err("The radio connection closed before PTT".into()),
            Err(_) => Err("The radio didn't answer the PTT command".into()),
        }
    }

    /// Tune the radio to `hz`, and to the log's `mode` if given. Returns Ok(false) when no radio is connected.
    pub async fn tune(&self, hz: u64, mode: Option<String>) -> Result<bool, String> {
        let now = {
            let status = self.status.guard();
            if !status.connected {
                return Ok(false);
            }
            status.rig_mode.clone()
        };
        let Some(tx) = self.outbox.guard().clone() else {
            return Ok(false);
        };
        let (done, result) = oneshot::channel();
        tx.send(Command::Tune { hz, mode, now, done }).map_err(|_| "The radio connection has closed".to_string())?;
        match tokio::time::timeout(TUNE_TIMEOUT, result).await {
            Ok(Ok(r)) => r.map(|()| true),
            Ok(Err(_)) => Err("The radio connection closed before tuning".into()),
            Err(_) => Err("The radio didn't answer the tuning command".into()),
        }
    }

    /// Send CW with the radio's own keyer, or stop it. Returns Ok(false) when no
    /// radio is connected.
    pub async fn cw(&self, op: CwOp) -> Result<bool, String> {
        if !self.status.guard().connected {
            return Ok(false);
        }
        let Some(tx) = self.outbox.guard().clone() else {
            return Ok(false);
        };
        // rigctld may answer only once the message has gone out.
        let wait = match &op {
            CwOp::Send(text, wpm) => crate::cw::duration(text, *wpm) + PTT_TIMEOUT,
            CwOp::Stop => PTT_TIMEOUT,
        };
        let (done, result) = oneshot::channel();
        tx.send(Command::Cw(op, done)).map_err(|_| "The radio connection has closed".to_string())?;
        match tokio::time::timeout(wait, result).await {
            Ok(Ok(r)) => r.map(|()| true),
            Ok(Err(_)) => Err("The radio connection closed before sending CW".into()),
            Err(_) => Err("The radio didn't answer the CW command".into()),
        }
    }

    /// Whether voice messages go over the radio connection itself (TCI) rather
    /// than through a sound device.
    pub fn carries_audio(&self) -> bool {
        *self.kind.guard() == RigKind::Tci && self.status.guard().connected
    }

    /// Over TCI: key up, send `audio` (mono, at the TCI rate) as the transmit
    /// audio, and unkey when it ends or `stop` is set.
    pub async fn transmit(&self, audio: Vec<f32>, stop: Arc<AtomicBool>) -> Result<(), String> {
        let Some(tx) = self.outbox.guard().clone() else {
            return Err("No radio is connected".into());
        };
        let (done, result) = oneshot::channel();
        tx.send(Command::Transmit(Arc::new(audio), stop, done))
            .map_err(|_| "The radio connection has closed".to_string())?;
        result.await.map_err(|_| "The radio connection closed while transmitting".to_string())?
    }

    pub fn stop(&self, app: &AppHandle) {
        self.halt(app, true);
    }

    /// Stop the connection; `close_ble`: and close a Bluetooth radio's link (Android's to close: the task stopping
    /// doesn't).
    fn halt(&self, app: &AppHandle, close_ble: bool) {
        if let Some(h) = self.task.guard().take() {
            h.abort();
        }
        if close_ble && self.kind.guard().android_link() {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { icom::Client::close(&app).await });
        }
        *self.outbox.guard() = None;
        self.shutdown();
        publish(app, &self.status, RigStatus::default());
    }

    /// Stop any rigctld we started; called when the app exits.
    pub fn shutdown(&self) {
        self.rigctld.guard().kill();
    }

    pub fn status(&self) -> RigStatus {
        self.status.guard().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{Client, ModeNames, RigKind, contest_mode, radio_mode, refused, rigctld};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    #[test]
    fn an_icom_on_usb_is_kept_in_the_settings() {
        let cfg: super::RigConfig = serde_json::from_str(r#"{"kind":"icom_usb","usb_device":"10c4:ea60","civ_address":136,"baud":19200}"#).unwrap();
        assert_eq!((cfg.kind, cfg.usb_device.as_str(), cfg.civ_address, cfg.icom_model.as_str()), (RigKind::IcomUsb, "10c4:ea60", 0x88, "IC-7100"));
        assert!(RigKind::IcomUsb.android_link() && RigKind::Ic705.android_link() && !RigKind::Tci.android_link());
        // Settings from before: an IC-7100 at its own address, ready to choose.
        let old: super::RigConfig = serde_json::from_str(r#"{"kind":"ic705"}"#).unwrap();
        assert_eq!(old.civ_address, 0x88);
    }

    #[test]
    fn a_refused_connection_says_what_to_check() {
        let e = || "TCI server at 10.43.10.95:50001: IO error: Connection refused (os error 61)".to_string();
        let said = refused(RigKind::Tci, "10.43.10.95", e());
        assert!(said.starts_with("TCI server at 10.43.10.95:50001: nothing is listening there"), "{said}");
        assert!(said.contains("not the radio's address"), "{said}");
        assert!(!refused(RigKind::Tci, "127.0.0.1", e()).contains("radio's address"));
        // Windows says it its own way.
        let win = "FLRig at 127.0.0.1:12345: No connection could be made because the target machine actively refused it. (os error 10061)";
        assert!(refused(RigKind::Flrig, "127.0.0.1", win.into()).contains("Start FLRig"));
        // Anything else is as it was.
        assert_eq!(refused(RigKind::Tci, "x", "TCI server at x:1 did not answer".into()), "TCI server at x:1 did not answer");
    }

    #[test]
    fn a_logs_mode_as_each_radio_names_it() {
        let h = |m, hz| radio_mode(ModeNames::Hamlib, m, hz);
        // SSB on the band's sideband: lower below 10 MHz, but upper on 60 m.
        assert_eq!(h("SSB", 7_150_000), Some("LSB"));
        assert_eq!(h("SSB", 5_357_000), Some("USB"));
        assert_eq!(h("SSB", 14_200_000), Some("USB"));
        assert_eq!(h("ssb", 3_700_000), Some("LSB"));
        assert_eq!(h("CW", 7_010_000), Some("CW"));
        assert_eq!(h("FT8", 7_074_000), Some("PKTUSB"), "data on upper sideband, on any band");
        assert_eq!(h("FT4", 14_080_000), Some("PKTUSB"));
        assert_eq!(h("RTTY", 14_085_000), Some("RTTY"));
        assert_eq!(h("AM", 7_200_000), Some("AM"));
        assert_eq!(h("FM", 29_600_000), Some("FM"));
        assert_eq!(radio_mode(ModeNames::Flex, "FT8", 14_074_000), Some("DIGU"));
        assert_eq!(radio_mode(ModeNames::Flex, "SSB", 7_150_000), Some("LSB"));
        assert_eq!(radio_mode(ModeNames::Flrig, "CW", 7_010_000), Some("CW"));
        assert_eq!(radio_mode(ModeNames::Flrig, "FT8", 14_074_000), None, "FLRig's data modes differ by radio");
    }

    /// A pretend rigctld: answers each command with the next of `replies` (RPRT 0 once they run out), and keeps
    /// what it was sent.
    async fn fake_rigctld(replies: &[&str]) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (heard2, mut replies) = (heard.clone(), replies.iter().map(|r| r.to_string()).collect::<Vec<_>>());
        replies.reverse();
        tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let (read, mut write) = sock.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                heard2.lock().unwrap().push(line);
                let reply = replies.pop().unwrap_or_else(|| "RPRT 0".into());
                write.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
            }
        });
        (port, heard)
    }

    async fn rigctld_client(port: u16) -> Client {
        Client::Rigctld(rigctld::Client::connect("127.0.0.1", port).await.unwrap())
    }

    #[tokio::test]
    async fn hamlib_tunes_the_mode_then_the_frequency() {
        let (port, heard) = fake_rigctld(&[]).await;
        let mut c = rigctld_client(port).await;
        c.tune(14_074_000, Some("FT8"), Some("USB")).await.unwrap();
        assert_eq!(*heard.lock().unwrap(), ["M PKTUSB -1", "F 14074000"]);
    }

    #[tokio::test]
    async fn hamlib_leaves_a_mode_the_radio_is_in_alone() {
        let (port, heard) = fake_rigctld(&[]).await;
        let mut c = rigctld_client(port).await;
        c.tune(7_010_000, Some("CW"), Some("CW")).await.unwrap();
        c.tune(7_025_000, None, Some("CW")).await.unwrap();
        assert_eq!(*heard.lock().unwrap(), ["F 7010000", "F 7025000"], "no mode command, so the filter stays");
    }

    #[tokio::test]
    async fn an_older_hamlib_takes_the_usual_width_and_a_refused_mode_still_tunes() {
        // Hamlib before 4.0 refuses a passband of -1: it's asked again with 0.
        let (port, heard) = fake_rigctld(&["RPRT -1"]).await;
        let mut c = rigctld_client(port).await;
        c.tune(3_700_000, Some("SSB"), None).await.unwrap();
        assert_eq!(*heard.lock().unwrap(), ["M LSB -1", "M LSB 0", "F 3700000"]);
        // A radio that can't do the mode (no data mode through Hamlib) is still tuned.
        let (port, heard) = fake_rigctld(&["RPRT -11", "RPRT -11"]).await;
        let mut c = rigctld_client(port).await;
        c.tune(14_074_000, Some("FT8"), None).await.unwrap();
        assert_eq!(heard.lock().unwrap().last().map(String::as_str), Some("F 14074000"));
    }

    #[tokio::test]
    async fn a_frequency_the_radio_refuses_is_said() {
        let (port, _) = fake_rigctld(&["RPRT -11"]).await;
        let mut c = rigctld_client(port).await;
        let e = c.tune(50_313_000, None, None).await.unwrap_err();
        assert!(e.contains("doesn't support"), "{e}");
    }

    #[test]
    fn modes() {
        assert_eq!(contest_mode("USB"), Some("PH"));
        assert_eq!(contest_mode("FM"), Some("PH"));
        assert_eq!(contest_mode("CWR"), Some("CW"));
        assert_eq!(contest_mode("RTTY"), Some("RY"));
        assert_eq!(contest_mode("PKTUSB"), Some("DG"));
        assert_eq!(contest_mode("USB-D"), Some("DG"));
        assert_eq!(contest_mode("D-STAR"), Some("PH"));
        assert_eq!(contest_mode("DIGU"), Some("DG"));
        assert_eq!(contest_mode("FDV"), Some("PH"));
        assert_eq!(contest_mode("???"), None);
    }
}
