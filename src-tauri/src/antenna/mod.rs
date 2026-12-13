//! Antenna control: a motorised antenna's controller on a serial or USB port. It shows where the antenna is
//! tuned, switches its direction, retracts its elements, and can tune it to the radio's frequency when the
//! radio settles on a new one.
//!
//! - UltraBeam: the RCU-06 controller (`ultrabeam`).
//! - SteppIR: the SDA 100 and SDA 2000 controllers (`steppir`).

mod steppir;
mod ultrabeam;

use crate::commands::AppState;
use crate::lock::LockExt;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const STATUS_EVENT: &str = "antenna-status";

/// How often the controller is asked how it is: more often while the elements move.
const POLL: Duration = Duration::from_millis(1000);
const POLL_MOVING: Duration = Duration::from_millis(400);
/// The radio must stay on a frequency this long before the antenna follows it, so tuning across a band
/// doesn't drive the motors back and forth.
const SETTLE: Duration = Duration::from_millis(1500);
/// How many times following the radio tries one frequency when the controller doesn't take it.
const FOLLOW_TRIES: u8 = 3;

/// The directions an antenna can be set to. A SteppIR vertical's ¾ wave is one too.
pub const NORMAL: u8 = 0;
pub const REVERSE: u8 = 1;
pub const BIDIRECTIONAL: u8 = 2;
pub const THREE_QUARTER: u8 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntennaKind {
    #[default]
    None,
    /// An UltraBeam RCU-06 controller on a USB or serial port.
    Ultrabeam,
    /// A SteppIR SDA 100 or SDA 2000 controller, on its Data Out port or USB.
    Steppir,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AntennaConfig {
    pub kind: AntennaKind,
    pub serial_port: String,
    /// SteppIR: the baud rate set in the controller (the UltraBeam's is fixed).
    pub baud: u32,
    /// Tune the antenna to the radio's frequency when the radio settles on a new one.
    pub follow: bool,
    /// How far (kHz) the radio must be from where the antenna is tuned before it follows.
    pub step_khz: u32,
    /// The range the antenna is tuned within, in MHz (0 for no limit): a SteppIR doesn't say what it covers, so a
    /// yagi for 20 to 6 m isn't sent 3.5 MHz. Following the radio stays inside it, and Tune refuses outside it.
    pub min_mhz: f64,
    pub max_mhz: f64,
}

impl AntennaConfig {
    /// The range set here, in kHz, if any: from the lower limit (or the bottom) to the upper (or the top).
    fn limits(&self) -> Option<(u32, u32)> {
        let khz = |mhz: f64| (mhz * 1000.0).round() as u32;
        (self.min_mhz > 0.0 || self.max_mhz > 0.0).then(|| {
            (if self.min_mhz > 0.0 { khz(self.min_mhz) } else { 0 }, if self.max_mhz > 0.0 { khz(self.max_mhz) } else { u32::MAX })
        })
    }
}

impl Default for AntennaConfig {
    fn default() -> Self {
        AntennaConfig {
            kind: AntennaKind::None,
            serial_port: String::new(),
            baud: 9600,
            follow: true,
            step_khz: 25,
            min_mhz: 0.0,
            max_mhz: 0.0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AntennaStatus {
    /// An antenna controller is set up (connected or not): the window shows its controls.
    pub set_up: bool,
    pub connected: bool,
    /// The controller's firmware or interface version, as it gives it.
    pub firmware: Option<String>,
    /// The frequency the antenna is tuned for, in kHz; 0 when the elements are retracted.
    pub freq_khz: Option<u32>,
    /// 0 normal, 1 turned round (180°), 2 both ways, 3 ¾ wave (a SteppIR vertical).
    pub direction: Option<u8>,
    /// The elements are moving.
    pub moving: bool,
    /// How far through the move, 0 to 100, while moving (UltraBeam).
    pub progress: Option<u8>,
    /// The range it can tune, in MHz (UltraBeam).
    pub min_mhz: Option<u8>,
    pub max_mhz: Option<u8>,
    /// The controller is switched to its "off" state (UltraBeam), or is in one of its own setup screens or
    /// homing its elements.
    pub off: bool,
    pub busy_setup: bool,
    /// SteppIR: whether it takes frequency changes. Off after its elements are retracted, until it's next tuned.
    pub tracking: Option<bool>,
    /// Why it isn't connected, or why the last command didn't work.
    pub error: Option<String>,
}

/// How a controller is, as each kind reports it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Report {
    pub firmware: String,
    pub freq_khz: u32,
    pub direction: u8,
    pub moving: bool,
    pub progress: Option<u8>,
    pub off: bool,
    pub busy_setup: bool,
    /// The range it tunes, in MHz, where it says.
    pub range_mhz: Option<(u8, u8)>,
    pub tracking: Option<bool>,
}

/// What each kind of controller does.
pub(crate) trait Controller {
    fn report(&mut self) -> Result<Report, String>;
    /// Go to `khz` in `direction`. `last` is how it was at the last report.
    fn tune(&mut self, khz: u32, direction: u8, last: &AntennaStatus) -> Result<(), String>;
    fn retract(&mut self) -> Result<(), String>;
    /// Home the elements and go back out to the frequency, to put the controller back in step with them.
    fn calibrate(&mut self) -> Result<(), String> {
        Err("This controller doesn't calibrate from here: use its own menu".into())
    }
}

fn open(cfg: &AntennaConfig) -> Result<Box<dyn Controller>, String> {
    match cfg.kind {
        AntennaKind::Ultrabeam => Ok(Box::new(ultrabeam::Rcu::open(&cfg.serial_port)?)),
        AntennaKind::Steppir => Ok(Box::new(steppir::Sda::open(&cfg.serial_port, cfg.baud)?)),
        AntennaKind::None => Err("No antenna controller is set up".into()),
    }
}

/// Which command was carried out, once it's been used up.
enum CmdKind {
    Retract,
    Other,
}

enum Command {
    /// Go to a frequency (kHz), in a direction (or the one it's in).
    Tune(u32, Option<u8>),
    Direction(u8),
    Retract,
    Calibrate,
}

fn publish(app: &AppHandle, shared: &Mutex<AntennaStatus>, status: AntennaStatus) {
    let mut cur = shared.guard();
    if *cur != status {
        *cur = status.clone();
        let _ = app.emit(STATUS_EVENT, status);
    }
}

fn update(app: &AppHandle, shared: &Mutex<AntennaStatus>, f: impl FnOnce(&mut AntennaStatus)) {
    let mut status = shared.guard().clone();
    f(&mut status);
    publish(app, shared, status);
}

/// The radio's frequency being followed: since when it's been there (or since the last try), whether it's been
/// sent, so it's sent once until the radio moves, and how many tries the controller has refused.
#[derive(Default)]
struct Follow {
    khz: u32,
    since: Option<Instant>,
    sent: bool,
    failed: u8,
}

/// Talk to the controller until the connection is closed (the sender dropped). Runs on its own thread:
/// serial ports block. `before` is the last connection's thread: it's let finish first, so it has let go
/// of the port (it can be a few seconds into waiting on an answer) before this one opens it.
fn run(
    app: AppHandle,
    cfg: AntennaConfig,
    shared: Arc<Mutex<AntennaStatus>>,
    inbox: mpsc::Receiver<Command>,
    before: Option<std::thread::JoinHandle<()>>,
) {
    if let Some(t) = before {
        let _ = t.join();
    }
    let rig = app.state::<AppState>().rig.clone();
    loop {
        let error = match open(&cfg) {
            Ok(mut ctl) => {
                // Commands asked for while it wasn't connected are out of date now.
                while inbox.try_recv().is_ok() {}
                let mut follow = Follow::default();
                // Retracted from here: it stays in, the radio not followed, until it's tuned, turned or calibrated.
                let mut parked = false;
                loop {
                    let wait = if shared.guard().moving { POLL_MOVING } else { POLL };
                    match inbox.recv_timeout(wait) {
                        Ok(cmd) => {
                            update(&app, &shared, |s| s.error = None);
                            let now = shared.guard().clone();
                            let dir_now = now.direction.unwrap_or(NORMAL);
                            let cmd_kind = match cmd {
                                Command::Retract => CmdKind::Retract,
                                _ => CmdKind::Other,
                            };
                            let result = match cmd {
                                Command::Tune(khz, dir) => match outside(&cfg, khz) {
                                    Some(why) => Err(why),
                                    None => ctl.tune(khz, dir.unwrap_or(dir_now), &now),
                                },
                                Command::Direction(dir) => {
                                    // Where it's tuned now; or, retracted, where the radio is.
                                    let khz = now.freq_khz.filter(|&k| k > 0).or_else(|| radio_khz(&rig));
                                    match khz {
                                        Some(khz) if let Some(why) = outside(&cfg, khz) => Err(why),
                                        Some(khz) => ctl.tune(khz, dir, &now),
                                        None => Err("The antenna is retracted: tune it to a frequency first".into()),
                                    }
                                }
                                Command::Retract => ctl.retract(),
                                Command::Calibrate => ctl.calibrate(),
                            };
                            match result {
                                Ok(()) => parked = matches!(cmd_kind, CmdKind::Retract),
                                Err(e) => update(&app, &shared, |s| s.error = Some(e)),
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    let report = match ctl.report() {
                        Ok(r) => r,
                        Err(e) => break e,
                    };
                    update(&app, &shared, |s| {
                        s.connected = true;
                        s.firmware = Some(report.firmware.clone());
                        s.freq_khz = Some(report.freq_khz);
                        s.direction = Some(report.direction);
                        s.moving = report.moving;
                        s.progress = report.progress;
                        s.min_mhz = report.range_mhz.map(|r| r.0);
                        s.max_mhz = report.range_mhz.map(|r| r.1);
                        s.off = report.off;
                        s.busy_setup = report.busy_setup;
                        s.tracking = report.tracking;
                    });
                    // Not while it's busy or set aside: retracted on purpose, it stays in until it's tuned. And not while
                    // this station is transmitting, by the keyer or anything else: elements shouldn't move under RF.
                    let ready = !parked
                        && !report.moving
                        && !report.off
                        && !report.busy_setup
                        && report.tracking != Some(false)
                        && app.state::<AppState>().keyer.status().playing.is_none()
                        // Nor while the radio says it's transmitting, whatever keyed it (the microphone, WSJT-X).
                        && rig.status().transmitting != Some(true);
                    if cfg.follow && ready {
                        follow_radio(&app, &shared, ctl.as_mut(), &rig, &cfg, &report, &mut follow);
                    }
                }
            }
            Err(e) => e,
        };
        publish(&app, &shared, AntennaStatus { set_up: true, error: Some(error), ..Default::default() });
        // Wait before trying again; a closed connection ends it.
        match inbox.recv_timeout(Duration::from_secs(3)) {
            Err(RecvTimeoutError::Disconnected) => return,
            _ => while inbox.try_recv().is_ok() {},
        }
    }
}

/// Why `khz` can't be tuned, if it's outside the range set in the antenna's settings.
fn outside(cfg: &AntennaConfig, khz: u32) -> Option<String> {
    let (lo, hi) = cfg.limits()?;
    (khz < lo || khz > hi).then(|| {
        let mhz = |k: u32| format!("{:.3}", f64::from(k) / 1000.0).trim_end_matches('0').trim_end_matches('.').to_string();
        let range = match (cfg.min_mhz > 0.0, cfg.max_mhz > 0.0) {
            (true, true) => format!("{} to {} MHz", mhz(lo), mhz(hi)),
            (true, false) => format!("from {} MHz", mhz(lo)),
            _ => format!("up to {} MHz", mhz(hi)),
        };
        format!("{} MHz is outside the antenna's range set in its settings ({range})", mhz(khz))
    })
}

/// The radio's frequency in kHz, when it's connected.
fn radio_khz(rig: &crate::rig::Rig) -> Option<u32> {
    let s = rig.status();
    if !s.connected {
        return None;
    }
    s.freq_hz.map(|hz| ((hz + 500) / 1000) as u32)
}

/// Send the radio's frequency to the antenna once the radio has stayed there a moment, if it's far enough
/// from where the antenna is tuned and within what the antenna can do.
fn follow_radio(
    app: &AppHandle,
    shared: &Mutex<AntennaStatus>,
    ctl: &mut dyn Controller,
    rig: &crate::rig::Rig,
    cfg: &AntennaConfig,
    report: &Report,
    follow: &mut Follow,
) {
    let Some(khz) = follow.wants(radio_khz(rig), report, cfg.step_khz, cfg.limits(), Instant::now()) else {
        return;
    };
    let now = shared.guard().clone();
    let result = ctl.tune(khz, report.direction, &now);
    follow.tried(result.is_ok(), Instant::now());
    update(app, shared, |s| s.error = result.err());
}

impl Follow {
    /// The frequency to tune the antenna to now, if any: the radio's (`radio`, kHz; None when it isn't connected),
    /// once it has stayed there a moment, when it's within the antenna's range and far enough from where it's tuned,
    /// and not already sent.
    /// `limits` is the range set in the antenna's settings (kHz), if any.
    fn wants(&mut self, radio: Option<u32>, report: &Report, step_khz: u32, limits: Option<(u32, u32)>, now: Instant) -> Option<u32> {
        let Some(khz) = radio else {
            *self = Follow::default();
            return None;
        };
        if khz != self.khz {
            *self = Follow { khz, since: Some(now), ..Default::default() };
            return None;
        }
        if self.sent || !self.since.is_some_and(|t| now.duration_since(t) >= SETTLE) {
            return None;
        }
        let in_range = report
            .range_mhz
            .is_none_or(|(lo, hi)| khz >= u32::from(lo) * 1000 && khz <= u32::from(hi) * 1000 + 999)
            && limits.is_none_or(|(lo, hi)| (lo..=hi).contains(&khz));
        let far = report.freq_khz == 0 || khz.abs_diff(report.freq_khz) >= step_khz.max(1);
        (in_range && far).then_some(khz)
    }

    /// How sending it went: done until the radio moves; or, not taken (no answer, say), tried again after another
    /// settle, a few times, then left until the radio moves.
    fn tried(&mut self, ok: bool, now: Instant) {
        if ok {
            self.sent = true;
        } else {
            self.failed += 1;
            self.sent = self.failed >= FOLLOW_TRIES;
            self.since = Some(now);
        }
    }
}

#[derive(Default)]
pub struct Antenna {
    status: Arc<Mutex<AntennaStatus>>,
    outbox: Mutex<Option<mpsc::Sender<Command>>>,
    kind: Mutex<AntennaKind>,
    /// The connection's thread, so the next one can wait for it to let go of the port.
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Antenna {
    /// Connect as `cfg` says, in place of any connection already.
    pub fn start(&self, app: AppHandle, cfg: AntennaConfig) {
        // Dropping the sender ends the last connection's thread.
        *self.outbox.guard() = None;
        *self.kind.guard() = cfg.kind;
        if cfg.kind == AntennaKind::None {
            publish(&app, &self.status, AntennaStatus::default());
            return;
        }
        let (tx, rx) = mpsc::channel();
        *self.outbox.guard() = Some(tx);
        publish(&app, &self.status, AntennaStatus { set_up: true, ..Default::default() });
        let shared = self.status.clone();
        let before = self.thread.guard().take();
        *self.thread.guard() = Some(std::thread::spawn(move || run(app, cfg, shared, rx, before)));
    }

    fn send(&self, cmd: Command) -> Result<(), String> {
        let status = self.status.guard().clone();
        if !status.set_up {
            return Err("No antenna controller is set up: choose one in Antenna…".into());
        }
        if !status.connected {
            return Err(status.error.unwrap_or_else(|| "The antenna controller isn't connected yet".into()));
        }
        let tx = self.outbox.guard().clone().ok_or("The antenna controller isn't connected")?;
        tx.send(cmd).map_err(|_| "The antenna controller's connection has closed".to_string())
    }

    /// The directions this kind of controller has.
    fn valid_direction(&self, d: u8) -> bool {
        d <= BIDIRECTIONAL || (d == THREE_QUARTER && *self.kind.guard() == AntennaKind::Steppir)
    }

    pub fn tune(&self, khz: u32, direction: Option<u8>) -> Result<(), String> {
        if !(1000..=60000).contains(&khz) {
            return Err("That frequency is outside what the antenna tunes".into());
        }
        self.send(Command::Tune(khz, direction.filter(|&d| self.valid_direction(d))))
    }

    pub fn direction(&self, direction: u8) -> Result<(), String> {
        if !self.valid_direction(direction) {
            return Err("That direction isn't one this antenna has".into());
        }
        self.send(Command::Direction(direction))
    }

    pub fn retract(&self) -> Result<(), String> {
        self.send(Command::Retract)
    }

    pub fn calibrate(&self) -> Result<(), String> {
        self.send(Command::Calibrate)
    }

    pub fn status(&self) -> AntennaStatus {
        self.status.guard().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuned(khz: u32) -> Report {
        Report { freq_khz: khz, range_mhz: Some((6, 54)), ..Default::default() }
    }

    #[test]
    fn follows_the_radio_once_it_settles_and_retries_a_few_times() {
        let t0 = Instant::now();
        let later = |ms: u64| t0 + Duration::from_millis(ms);
        let mut f = Follow::default();
        // First seen: wait for it to settle.
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, t0), None);
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(1000)), None);
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(1600)), Some(14_200));
        // Not taken: tried again after another settle, three times in all, then left.
        f.tried(false, later(1600));
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(2000)), None);
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(3200)), Some(14_200));
        f.tried(false, later(3200));
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(4800)), Some(14_200));
        f.tried(false, later(4800));
        assert_eq!(f.wants(Some(14_200), &tuned(14_000), 25, None, later(9000)), None);
        // The radio moves: a fresh start. Taken: sent once.
        assert_eq!(f.wants(Some(21_200), &tuned(14_000), 25, None, later(9000)), None);
        assert_eq!(f.wants(Some(21_200), &tuned(14_000), 25, None, later(10_600)), Some(21_200));
        f.tried(true, later(10_600));
        assert_eq!(f.wants(Some(21_200), &tuned(14_000), 25, None, later(12_000)), None);
        // Close to where it's tuned, out of its range, or no radio: nothing.
        let mut f = Follow::default();
        f.wants(Some(14_210), &tuned(14_200), 25, None, t0);
        assert_eq!(f.wants(Some(14_210), &tuned(14_200), 25, None, later(2000)), None);
        let mut f = Follow::default();
        f.wants(Some(3_550), &tuned(14_200), 25, None, t0);
        assert_eq!(f.wants(Some(3_550), &tuned(14_200), 25, None, later(2000)), None);
        assert_eq!(Follow::default().wants(None, &tuned(14_200), 25, None, t0), None);
    }

    #[test]
    fn follows_only_within_the_range_set() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_millis(2000);
        let steppir = Report { freq_khz: 14_200, ..Default::default() };
        let cfg = AntennaConfig { min_mhz: 13.8, max_mhz: 54.0, ..Default::default() };
        let mut f = Follow::default();
        f.wants(Some(3_550), &steppir, 25, cfg.limits(), t0);
        assert_eq!(f.wants(Some(3_550), &steppir, 25, cfg.limits(), later), None, "80 m is below a 20-6 m yagi");
        let mut f = Follow::default();
        f.wants(Some(21_200), &steppir, 25, cfg.limits(), t0);
        assert_eq!(f.wants(Some(21_200), &steppir, 25, cfg.limits(), later), Some(21_200));
        assert!(outside(&cfg, 7_100).unwrap().contains("13.8 to 54 MHz"));
        assert_eq!(outside(&cfg, 50_100), None);
        assert_eq!(AntennaConfig::default().limits(), None, "no limit to start with");
        assert_eq!(AntennaConfig { max_mhz: 30.0, ..Default::default() }.limits(), Some((0, 30_000)));
    }

    #[test]
    fn settings_read_back() {
        let cfg: AntennaConfig = serde_json::from_str(r#"{"kind":"ultrabeam","serial_port":"COM5"}"#).unwrap();
        assert_eq!((cfg.kind, cfg.serial_port.as_str(), cfg.follow, cfg.step_khz), (AntennaKind::Ultrabeam, "COM5", true, 25));
        let cfg: AntennaConfig = serde_json::from_str(r#"{"kind":"steppir","serial_port":"COM7","baud":19200}"#).unwrap();
        assert_eq!((cfg.kind, cfg.baud), (AntennaKind::Steppir, 19200));
    }
}
