//! Voice keyer: play a recorded message to the radio's sound device with PTT
//! around it, and record messages from a microphone.

use crate::cw::{self, CwConfig, CwMethod, CwOp, Winkeyer};
use crate::lock::LockExt;
use crate::rig::Rig;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const STATUS_EVENT: &str = "keyer-status";
/// The microphone's level while recording, 0 to 1, about ten times a second.
pub const LEVEL_EVENT: &str = "keyer-level";

/// A recording quieter than this all through (about -50 dBFS) is taken to be
/// silence: on a Mac, what the app gets without microphone access.
const SILENT: f32 = 0.003;
/// How often the level is reported while recording.
const LEVEL_EVERY: Duration = Duration::from_millis(100);

/// Keys in each message set, F1 to F12.
pub const KEYS: usize = 12;
/// The longest a recording may run, in case it's never stopped.
const MAX_RECORDING: Duration = Duration::from_secs(60);
/// A recording's loudest moment once it's made: -1 dBFS, just under full scale, so every message goes out as loud as the
/// next and none clips. A quiet microphone made quiet messages, low on the air.
const NORMAL_PEAK: f32 = 0.89;
/// At most this much louder (+24 dB): a recording barely above silence is brought up, but its hiss isn't made a roar.
const MAX_BOOST: f32 = 16.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    pub label: String,
    /// A .wav file: a name in the voice folder, or a full path.
    pub file: String,
}

fn messages(labels: [&str; KEYS]) -> Vec<Message> {
    labels
        .iter()
        .map(|l| Message {
            label: (*l).to_string(),
            file: String::new(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyerConfig {
    /// Sound output that feeds the radio; empty uses the system default.
    pub output: String,
    /// Microphone to record from; empty uses the system default.
    pub input: String,
    /// Key the radio through its connection; otherwise rely on its VOX.
    pub ptt: bool,
    /// Pause between keying and starting the audio, for the radio to switch over.
    pub ptt_delay_ms: u64,
    /// The messages' level as they play, in dB (-12 to +12), over TCI or the sound output: for each radio's own taste.
    pub level_db: f32,
    /// Pause between the end of one CQ and the next when repeating.
    pub repeat_ms: u64,
    pub run: Vec<Message>,
    pub sp: Vec<Message>,
    /// The CW messages, sent in CW instead of the recordings.
    pub cw: CwConfig,
    /// ESM, "Enter sends messages" (Ctrl+M), as in N1MM+: on or off in CW and in phone, each on its own.
    pub esm_cw: bool,
    pub esm_phone: bool,
}

impl Default for KeyerConfig {
    fn default() -> Self {
        // N1MM's default SSB keys.
        KeyerConfig {
            output: String::new(),
            input: String::new(),
            ptt: true,
            ptt_delay_ms: 150,
            level_db: 0.0,
            repeat_ms: 3000,
            run: messages([
                "CQ", "Exch", "TU", "My call", "His call", "", "QRZ?", "Agn?", "Exch?", "", "", "",
            ]),
            sp: messages([
                "CQ", "S&P exch", "", "My call", "His call", "My call", "Rpt exch", "Agn?", "", "", "", "",
            ]),
            cw: CwConfig::default(),
            esm_cw: false,
            esm_phone: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct KeyerStatus {
    /// The file playing.
    pub playing: Option<String>,
    /// The file being recorded.
    pub recording: Option<String>,
    /// Set when a message finishes on its own (not stopped), for CQ repeat.
    pub finished: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Devices {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
}

fn device_name(d: &rodio::cpal::Device) -> String {
    use rodio::cpal::traits::DeviceTrait;
    d.description().map_or_else(|_| "unknown".to_string(), |d| d.name().to_string())
}

fn output_devices() -> Vec<rodio::cpal::Device> {
    use rodio::cpal::traits::HostTrait;
    rodio::cpal::default_host()
        .output_devices()
        .map(|d| d.collect())
        .unwrap_or_default()
}

pub fn devices() -> Devices {
    Devices {
        outputs: names(output_devices().iter().map(device_name).collect()),
        inputs: names(
            rodio::microphone::available_inputs()
                .map(|i| i.into_iter().map(|d| d.to_string()).collect())
                .unwrap_or_default(),
        ),
    }
}

/// Each name once, in the order first seen. A phone lists one name for several devices (its speaker and earpiece,
/// a headset twice), and not always side by side: `dedup` alone let the repeat through, and the Keyer's lists, which
/// take each name once, stopped the page with "500 Internal Error".
fn names(v: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|n| seen.insert(n.clone())).collect()
}

/// A message's file: as given if it's a full path, else in the voice folder.
pub fn resolve(voice_dir: &Path, file: &str) -> PathBuf {
    let p = Path::new(file);
    if p.is_absolute() { p.to_path_buf() } else { voice_dir.join(p) }
}

/// Play `path` on the named output (or the default) until it ends or `stop` is set.
/// A recording decoded to mono samples at `rate` Hz.
pub fn load_mono(path: &Path, rate: u32) -> Result<Vec<f32>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let decoder = rodio::Decoder::try_from(file).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
    let channels = decoder.channels().get() as usize;
    let from = decoder.sample_rate().get();
    let samples: Vec<f32> = decoder.collect();
    let mono: Vec<f32> = samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect();
    Ok(resample(&mono, from, rate))
}

/// The level a message plays at: `db` louder (or quieter), -12 to +12, and never past full scale.
pub fn at_level(mut samples: Vec<f32>, db: f32) -> Vec<f32> {
    let db = if db.is_finite() { db.clamp(-12.0, 12.0) } else { 0.0 };
    if db != 0.0 {
        let gain = 10f32.powf(db / 20.0);
        for s in &mut samples {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
    }
    samples
}

/// Change the sample rate by linear interpolation: plenty for a voice message.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let step = from as f64 / to as f64;
    let len = ((input.len() as f64) / step).floor() as usize;
    (0..len)
        .map(|i| {
            let pos = i as f64 * step;
            let k = pos as usize;
            let frac = (pos - k as f64) as f32;
            let a = input[k];
            let b = *input.get(k + 1).unwrap_or(&a);
            a + (b - a) * frac
        })
        .collect()
}

/// Play `path` on the named output (or the default) until it ends or `stop` is set.
fn play_blocking(path: &Path, output: &str, level_db: f32, stop: &AtomicBool) -> Result<(), String> {
    use rodio::DeviceSinkBuilder;
    let mut sink = match output_devices().into_iter().find(|d| !output.is_empty() && device_name(d) == output) {
        Some(device) => DeviceSinkBuilder::from_device(device).and_then(|b| b.open_stream()),
        None if output.is_empty() => DeviceSinkBuilder::open_default_sink(),
        None => return Err(format!("Sound output \"{output}\" isn't connected")),
    }
    .map_err(|e| format!("Can't open the sound output: {e}"))?;
    sink.log_on_drop(false);
    // The mixer plays at the device's own rate and doesn't convert, so convert
    // the message to it first; otherwise a 44.1 kHz recording on a 24 kHz
    // device plays slow and low.
    let (channels, rate) = (sink.config().channel_count(), sink.config().sample_rate());
    let mono = at_level(load_mono(path, rate.get())?, level_db);
    let frames: Vec<f32> = mono
        .iter()
        .flat_map(|&s| std::iter::repeat_n(s, channels.get() as usize))
        .collect();
    let player = rodio::Player::connect_new(sink.mixer());
    player.append(rodio::buffer::SamplesBuffer::new(channels, rate, frames));
    while !player.empty() && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
    }
    player.stop();
    Ok(())
}

/// Record from the named input (or the default) into a mono 16-bit .wav at
/// `path`, reporting the level to `level` as it goes. A silent recording is
/// deleted and reported as an error.
fn record_blocking(path: &Path, input: &str, stop: &AtomicBool, level: impl Fn(f32)) -> Result<(), String> {
    use rodio::microphone::{MicrophoneBuilder, available_inputs};
    let builder = MicrophoneBuilder::new();
    let builder = match available_inputs()
        .ok()
        .and_then(|i| i.into_iter().find(|d| !input.is_empty() && d.to_string() == input))
    {
        Some(device) => builder.device(device),
        None if input.is_empty() => builder.default_device(),
        None => return Err(format!("Microphone \"{input}\" isn't connected")),
    }
    .map_err(|e| e.to_string())?;
    let mut mic = builder
        .default_config()
        .map_err(|e| e.to_string())?
        .open_stream()
        .map_err(|e| e.to_string())?;
    let channels = mic.channels().get() as usize;
    let rate = mic.sample_rate().get();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
    let started = Instant::now();
    let mut frame = Vec::with_capacity(channels);
    let (mut peak, mut window_peak, mut reported) = (0f32, 0f32, Instant::now());
    while !stop.load(Ordering::Relaxed) && started.elapsed() < MAX_RECORDING {
        let Some(sample) = mic.next() else { break };
        frame.push(sample);
        if frame.len() == channels {
            // Mix to mono, which is all a voice message needs.
            let mono = frame.iter().sum::<f32>() / channels as f32;
            wav.write_sample((mono.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                .map_err(|e| e.to_string())?;
            frame.clear();
            window_peak = window_peak.max(mono.abs());
            if reported.elapsed() >= LEVEL_EVERY {
                level(window_peak.min(1.0));
                peak = peak.max(window_peak);
                window_peak = 0.0;
                reported = Instant::now();
            }
        }
    }
    level(0.0);
    wav.finalize().map_err(|e| e.to_string())?;
    let silent = peak.max(window_peak) < SILENT;
    if !silent {
        normalise_file(path, spec)?;
    }
    if silent {
        let _ = std::fs::remove_file(path);
        return Err(if cfg!(target_os = "macos") {
            "The recording was silent. Allow QSOXchange to use the microphone in System Settings → \
             Privacy & Security → Microphone, or choose another microphone under Voice keyer…, then record again"
                .into()
        } else {
            "The recording was silent: check the microphone chosen under Voice keyer… and its level, then record again"
                .into()
        });
    }
    Ok(())
}

/// The gain that brings `samples`' loudest to NORMAL_PEAK, no more than MAX_BOOST, and never quieter: a recording
/// already loud enough is left as it is.
fn normal_gain(samples: &[i16]) -> f32 {
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / i16::MAX as f32;
    if peak <= 0.0 { 1.0 } else { (NORMAL_PEAK / peak).clamp(1.0, MAX_BOOST) }
}

/// A recording just made, brought up to the normal level (see NORMAL_PEAK).
fn normalise_file(path: &Path, spec: hound::WavSpec) -> Result<(), String> {
    let samples: Vec<i16> = hound::WavReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .into_samples::<i16>()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let gain = normal_gain(&samples);
    if gain <= 1.0 {
        return Ok(());
    }
    let mut wav = hound::WavWriter::create(path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
    for s in samples {
        wav.write_sample((s as f32 * gain).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16)
            .map_err(|e| e.to_string())?;
    }
    wav.finalize().map_err(|e| e.to_string())
}

#[derive(Default)]
pub struct Keyer {
    /// Stops whatever is playing or recording.
    stop: Mutex<Option<Arc<AtomicBool>>>,
    status: Arc<Mutex<KeyerStatus>>,
    /// The WinKeyer, when CW is sent with one.
    pub winkeyer: Arc<Winkeyer>,
    /// Held while a CW message is sent: the next one waits its turn (the lock is first come, first served), so
    /// F5 then F2 sends all of F5, then F2, as in N1MM+.
    cw_turn: Arc<tokio::sync::Mutex<()>>,
    /// CW messages sending or waiting their turn. While there are any, they share one stop flag, so Esc stops
    /// the one going out and drops the rest.
    cw_queued: Arc<AtomicUsize>,
    /// When the last CW message finished going out, by its length: one straight after it leaves a word space first.
    cw_last_end: Arc<Mutex<Option<Instant>>>,
}

/// How long to wait before a CW message so it doesn't run into the one before, which ended (by its length) at
/// `last_end`: a word space (seven dots) after that end, or nothing if it was longer ago.
fn word_gap(last_end: Option<Instant>, now: Instant, wpm: u32) -> Duration {
    let dot = Duration::from_millis(1200 / u64::from(wpm.clamp(cw::MIN_WPM, cw::MAX_WPM)));
    last_end.map_or(Duration::ZERO, |end| (end + dot * 7).saturating_duration_since(now))
}

/// Counts a CW message out of the queue however its task ends.
struct Queued(Arc<AtomicUsize>);

impl Drop for Queued {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn publish(app: &AppHandle, shared: &Mutex<KeyerStatus>, status: KeyerStatus) {
    *shared.guard() = status.clone();
    let _ = app.emit(STATUS_EVENT, status);
}

impl Keyer {
    pub fn status(&self) -> KeyerStatus {
        self.status.guard().clone()
    }

    /// Stop playing or recording; a message stopped this way unkeys the radio.
    pub fn stop(&self) {
        if let Some(flag) = self.stop.guard().take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn begin(&self) -> Arc<AtomicBool> {
        self.stop();
        let flag = Arc::new(AtomicBool::new(false));
        *self.stop.guard() = Some(flag.clone());
        flag
    }

    /// Key the radio, play `path`, then unkey it.
    pub fn play(&self, app: AppHandle, rig: Arc<Rig>, cfg: KeyerConfig, path: PathBuf) {
        let stop = self.begin();
        let shared = self.status.clone();
        let name = path.display().to_string();
        let turn = self.cw_turn.clone();
        tauri::async_runtime::spawn(async move {
            // One transmission at a time, as for CW: the message this replaces unkeys before this one keys, not after.
            let _turn = turn.lock().await;
            if stop.load(Ordering::Relaxed) {
                // Replaced by another message before it started.
                return;
            }
            if !path.is_file() {
                let error = Some(format!("No recording at {name}: record it with Ctrl+Shift+F-key"));
                publish(&app, &shared, KeyerStatus { error, ..Default::default() });
                return;
            }
            publish(&app, &shared, KeyerStatus { playing: Some(name.clone()), ..Default::default() });
            let result = if cfg.ptt && rig.carries_audio() {
                // A TCI server (AetherSDR, ExpertSDR, Thetis) takes the message as
                // the transmit audio itself, keyed up by the same connection.
                let level_db = cfg.level_db;
                let decoded = tauri::async_runtime::spawn_blocking(move || load_mono(&path, crate::rig::tci::TX_RATE).map(|a| at_level(a, level_db)))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                match decoded {
                    Ok(audio) => rig.transmit(audio, stop.clone()).await,
                    Err(e) => Err(e),
                }
            } else {
                play_with_ptt(&rig, &cfg, path, stop.clone()).await
            };
            let stopped = stop.load(Ordering::Relaxed);
            // A message stopped as another began (a voice message) leaves the status to that one.
            if stopped && shared.guard().playing.as_deref() != Some(name.as_str()) {
                return;
            }
            publish(
                &app,
                &shared,
                KeyerStatus {
                    finished: (result.is_ok() && !stopped).then_some(name),
                    error: result.err(),
                    ..Default::default()
                },
            );
        });
    }
}

/// Key the radio (unless relying on its VOX), play the message on the sound
/// output, and unkey.
async fn play_with_ptt(rig: &Rig, cfg: &KeyerConfig, path: PathBuf, stop: Arc<AtomicBool>) -> Result<(), String> {
    let keyed = if cfg.ptt {
        match rig.ptt(true).await {
            Ok(keyed) => keyed,
            Err(e) => {
                // Timed out, the PTT-on may still be waiting its turn at the radio: an off queued behind it makes sure
                // it isn't left transmitting when it gets there.
                let _ = rig.ptt(false).await;
                return Err(format!("PTT: {e}"));
            }
        }
    } else {
        false
    };
    if keyed {
        tokio::time::sleep(Duration::from_millis(cfg.ptt_delay_ms)).await;
    }
    let (output, level_db) = (cfg.output.clone(), cfg.level_db);
    let played = tauri::async_runtime::spawn_blocking(move || play_blocking(&path, &output, level_db, &stop))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    if keyed && let Err(e) = rig.ptt(false).await {
        // Make sure the radio isn't left transmitting.
        let _ = rig.ptt(false).await;
        return played.and(Err(format!("PTT off: {e}")));
    }
    played
}

impl Keyer {
    /// Send `text` as CW (macros already filled in), through the radio or a WinKeyer.
    /// `id` names the key, e.g. "cw-run-F1": it's what the status reports as playing,
    /// and as finished once the message has had time to go out.
    /// The stop flag for a CW message: the queue's, while CW is sending or waiting, so it goes after them; else a
    /// new one, which stops anything else (a voice message, a recording).
    fn cw_stop(&self) -> Arc<AtomicBool> {
        // Counted in and checked in one step: two keys pressed together can't both find the queue empty.
        let ahead = self.cw_queued.fetch_add(1, Ordering::Relaxed);
        if ahead > 0
            && let Some(flag) = self.stop.guard().as_ref().filter(|f| !f.load(Ordering::Relaxed))
        {
            return flag.clone();
        }
        self.begin()
    }

    /// Send a CW message, after any already sending or waiting.
    pub fn send_cw(&self, app: AppHandle, rig: Arc<Rig>, cfg: CwConfig, id: String, text: String) {
        let shared = self.status.clone();
        let winkeyer = self.winkeyer.clone();
        let turn = self.cw_turn.clone();
        let text = cw::clean(&text);
        if text.is_empty() {
            let error = Some("Nothing to send: type this key's message on the Keyer tab of Settings".to_string());
            publish(&app, &shared, KeyerStatus { error, ..Default::default() });
            return;
        }
        let stop = self.cw_stop();
        let last_end = self.cw_last_end.clone();
        let queued = Queued(self.cw_queued.clone());
        tauri::async_runtime::spawn(async move {
            let _queued = queued;
            let _turn = turn.lock().await;
            if stop.load(Ordering::Relaxed) {
                // Stopped (Esc) while it waited its turn.
                return;
            }
            publish(&app, &shared, KeyerStatus { playing: Some(id.clone()), ..Default::default() });
            let wpm = cfg.wpm.clamp(cw::MIN_WPM, cw::MAX_WPM);
            // Straight after another message (F5 then F2): a word space between them, or VK1ABC and 5NN run together.
            let gap = word_gap(*last_end.guard(), Instant::now(), wpm);
            let until_gap = Instant::now() + gap;
            while Instant::now() < until_gap && !stop.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let started = Instant::now();
            let sent = match cfg.method {
                CwMethod::Radio => match rig.cw(CwOp::Send(text.clone(), wpm)).await {
                    Ok(true) => Ok(()),
                    Ok(false) => Err("No radio is connected to send CW: connect one under Radio…, or choose a \
                                      WinKeyer on the Keyer tab of Settings"
                        .to_string()),
                    Err(e) => Err(e),
                },
                CwMethod::Winkeyer => {
                    let (wk, port, t) = (winkeyer.clone(), cfg.port.clone(), text.clone());
                    tauri::async_runtime::spawn_blocking(move || wk.send(&port, &t, wpm))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                }
            };
            // Keyers don't say when they've finished, so wait as long as the message takes.
            let until = started + cw::duration(&text, wpm);
            if sent.is_ok() {
                while Instant::now() < until && !stop.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            let stopped = stop.load(Ordering::Relaxed);
            *last_end.guard() = (sent.is_ok() && !stopped).then_some(until);
            if stopped && sent.is_ok() {
                match cfg.method {
                    CwMethod::Radio => {
                        let _ = rig.cw(CwOp::Stop).await;
                    }
                    CwMethod::Winkeyer => {
                        let _ = tauri::async_runtime::spawn_blocking(move || winkeyer.stop()).await;
                    }
                }
            }
            // A message stopped by the next one leaves the status to that one.
            if stopped && shared.guard().playing.as_deref() != Some(id.as_str()) {
                return;
            }
            publish(
                &app,
                &shared,
                KeyerStatus {
                    finished: (sent.is_ok() && !stopped).then_some(id),
                    error: sent.err(),
                    ..Default::default()
                },
            );
        });
    }

    /// The CW settings changed: let go of a WinKeyer no longer used.
    pub fn cw_settings(&self, cfg: &CwConfig) {
        let keep = cfg.method == CwMethod::Winkeyer && self.winkeyer.open_port().as_deref() == Some(cfg.port.trim());
        if !keep {
            self.winkeyer.close();
        }
    }

    /// Record from the microphone into `path` until stopped.
    pub fn record(&self, app: AppHandle, cfg: KeyerConfig, path: PathBuf) {
        let stop = self.begin();
        let shared = self.status.clone();
        let name = path.display().to_string();
        publish(&app, &shared, KeyerStatus { recording: Some(name), ..Default::default() });
        tauri::async_runtime::spawn(async move {
            let meter = app.clone();
            let level = move |l: f32| {
                let _ = meter.emit(LEVEL_EVENT, l);
            };
            // Record beside the message and only replace it once the new one has
            // sound, so a recording started by mistake or a silent mic doesn't
            // lose the message already there.
            let partial = path.with_extension("recording.wav");
            let into = partial.clone();
            let result = tauri::async_runtime::spawn_blocking(move || record_blocking(&into, &cfg.input, &stop, level))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .and_then(|()| std::fs::rename(&partial, &path).map_err(|e| format!("{}: {e}", path.display())));
            if result.is_err() {
                let _ = std::fs::remove_file(&partial);
            }
            publish(&app, &shared, KeyerStatus { error: result.err(), ..Default::default() });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_plays_at_its_level() {
        let v = vec![0.1f32, -0.5, 0.9];
        assert_eq!(at_level(v.clone(), 0.0), v);
        let up = at_level(v.clone(), 6.0);
        assert!((up[0] - 0.1995).abs() < 0.001 && (up[1] + 0.9976).abs() < 0.001, "{up:?}");
        assert_eq!(up[2], 1.0, "never past full scale");
        assert!((at_level(v.clone(), -6.0)[1] + 0.2506).abs() < 0.001);
        assert!((at_level(v.clone(), 40.0)[0] - 0.398).abs() < 0.001, "no more than +12 dB");
        assert_eq!(at_level(v.clone(), f32::NAN), v);
    }

    #[test]
    fn a_quiet_recording_is_brought_up_and_a_loud_one_left() {
        let quiet: Vec<i16> = [0, 1000, -3000, 2000].to_vec();
        let g = normal_gain(&quiet);
        assert!((3000.0 * g / i16::MAX as f32 - NORMAL_PEAK).abs() < 0.001, "peak to -1 dBFS");
        assert_eq!(normal_gain(&[0, 32000, -100]), 1.0, "already loud: not made quieter");
        assert_eq!(normal_gain(&[0, 20, -10]), MAX_BOOST, "near silence: no more than +24 dB");
        assert_eq!(normal_gain(&[0, 0]), 1.0);
    }

    #[test]
    fn a_recording_is_saved_at_the_normal_level() {
        let path = std::env::temp_dir().join(format!("qsox-normal-{}.wav", std::process::id()));
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for s in [0i16, 4000, -8000, 2000] {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        normalise_file(&path, spec).unwrap();
        let back: Vec<i16> = hound::WavReader::open(&path).unwrap().into_samples::<i16>().map(Result::unwrap).collect();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.len(), 4);
        assert!((back[2] as f32 / i16::MIN as f32 - NORMAL_PEAK).abs() < 0.01, "{back:?}");
        // The shape is kept: each sample scaled alike.
        assert!((back[1] as f32 / back[2] as f32 + 0.5).abs() < 0.001, "{back:?}");
    }

    #[test]
    fn each_device_name_once_even_when_not_side_by_side() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            names(v(&["Galaxy S24 (Speaker)", "Galaxy S24", "Galaxy S24 (Speaker)", "Galaxy S24"])),
            v(&["Galaxy S24 (Speaker)", "Galaxy S24"])
        );
    }

    #[test]
    fn a_message_straight_after_another_waits_a_word_space() {
        let now = Instant::now();
        // At 20 wpm a dot is 60 ms, a word space 420 ms.
        assert_eq!(word_gap(Some(now), now, 20), Duration::from_millis(420));
        assert_eq!(word_gap(Some(now), now + Duration::from_millis(400), 20), Duration::from_millis(20));
        // Long after, or the first: no wait.
        assert_eq!(word_gap(Some(now), now + Duration::from_secs(2), 20), Duration::ZERO);
        assert_eq!(word_gap(None, now, 20), Duration::ZERO);
    }

    #[test]
    fn defaults_and_paths() {
        let c = KeyerConfig::default();
        assert_eq!((c.run.len(), c.sp.len()), (KEYS, KEYS));
        assert_eq!(c.run[0].label, "CQ");
        let dir = Path::new("/voice");
        assert_eq!(resolve(dir, "cq.wav"), Path::new("/voice/cq.wav"));
        let abs = if cfg!(windows) { "C:\\msgs\\cq.wav" } else { "/msgs/cq.wav" };
        assert_eq!(resolve(dir, abs), Path::new(abs));
        // Settings from before the keyer get its defaults.
        let s: KeyerConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(s, KeyerConfig::default());
    }

    #[test]
    fn resampling() {
        // 44.1 kHz to 48 kHz keeps the length in time and the shape.
        let ramp: Vec<f32> = (0..441).map(|i| i as f32 / 441.0).collect();
        let out = resample(&ramp, 44_100, 48_000);
        assert_eq!(out.len(), 480);
        assert!((out[240] - 0.5).abs() < 0.01, "{}", out[240]);
        assert_eq!(resample(&ramp, 48_000, 48_000), ramp);
        assert_eq!(resample(&ramp, 44_100, 24_000).len(), 240);
    }

    #[test]
    fn decoding_a_recording() {
        let path = std::env::temp_dir().join(format!("qsoxchange-load-{}.wav", std::process::id()));
        let spec = hound::WavSpec { channels: 2, sample_rate: 24_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..2400 {
            w.write_sample(i16::MAX / 2).unwrap();
            w.write_sample(i16::MAX / 2).unwrap();
        }
        w.finalize().unwrap();
        // 0.1 s of stereo at 24 kHz becomes 0.1 s of mono at 48 kHz.
        let mono = load_mono(&path, 48_000).unwrap();
        assert_eq!(mono.len(), 4800);
        assert!((mono[100] - 0.5).abs() < 0.01);
        std::fs::remove_file(path).ok();
    }
}
