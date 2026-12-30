use crate::lock::LockExt;
use crate::cluster::{Cluster, ClusterConfig, ClusterStatus, Spot};
use crate::contest::def::ExchField;
use crate::contest::engine::{self, Evaluation, QsoResult, Score};
use crate::contest::{self, ContestDef};
use crate::dxcc::{self, Country, Cty};
use crate::export::{adif, cabrillo, scoresheet};
use crate::import::{self, ImportSummary};
use crate::model::{LogSetup, Qso, QsoInput};
use crate::n1mm;
use crate::qrz::{Qrz, QrzConfig, QrzInfo};
use crate::shared;
use crate::keyer::{self, Devices, Keyer, KeyerStatus};
use crate::rig::hamlib::{self, RigModel, SerialPort};
use crate::rig::{Rig, RigConfig, RigKind, RigStatus, flex, tci};
use crate::scp::{self, Scp, ScpMatches};
use crate::settings::Settings;
use crate::db::{Database, LogInfo, LogStore};
use crate::{callsign, geo, modes};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use crate::clublog::{self, ClubLogConfig};
use crate::conditions::{self, Conditions};
use crate::dxped::{self, Dxpedition};

/// A contact couldn't be sent to Club Log, the QRZ Logbook or LoTW as it was logged: what went wrong.
pub const CLUBLOG_ERROR_EVENT: &str = "clublog-error";
/// Contacts (ids) just sent to Club Log, for the log table to mark.
pub const CLUBLOG_SENT_EVENT: &str = "clublog-sent";
/// Contacts sent to the QRZ Logbook, or signed and uploaded to LoTW, as they were logged.
pub const QRZ_SENT_EVENT: &str = "qrz-sent";
pub const LOTW_SENT_EVENT: &str = "lotw-sent";
/// Contacts just marked as sent to eQSL, by their ids.
pub const EQSL_SENT_EVENT: &str = "eqsl-sent";
/// How far a QRZ Logbook upload has got, as (sent so far, all to send): it sends one contact at a time.
pub const UPLOAD_PROGRESS_EVENT: &str = "upload-progress";

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

type CmdResult<T> = Result<T, String>;

pub struct OpenLog {
    /// The database it's in.
    path: PathBuf,
    /// Which log in the database.
    log_id: i64,
    name: String,
    store: LogStore,
    setup: LogSetup,
    def: ContestDef,
    qsos: Vec<Qso>,
    /// The log's scoring, kept until the log next changes: worked out once
    /// rather than on every keystroke.
    eval: Option<Evaluation>,
    /// On a field logger: this device's ID and the other field loggers' names by theirs, so another one's contacts,
    /// shared with it in the field (#47), show as that device's (counted, not changed here).
    field: Option<(String, std::collections::HashMap<String, String>)>,
}

impl OpenLog {
    fn new(path: PathBuf, log_id: i64, name: String, store: LogStore, setup: LogSetup, def: ContestDef, qsos: Vec<Qso>) -> Self {
        OpenLog {
            path,
            log_id,
            name,
            store,
            setup,
            def,
            qsos,
            eval: None,
            field: None,
        }
    }

    /// Another field logger's contact (#47) isn't this one's to change: it's said, and nothing's done.
    fn not_theirs(&self, ids: &[i64]) -> Result<(), String> {
        match self.qsos.iter().filter(|q| ids.contains(&q.id)).find_map(|q| self.logged_on(q).map(|d| (q.call.clone(), d))) {
            Some((call, device)) => Err(format!("{call} was logged on {device}: change it there (here it's only counted)")),
            None => Ok(()),
        }
    }

    /// On a field logger: the other field logger that logged `q`, when it isn't this one (#47).
    fn logged_on(&self, q: &Qso) -> Option<String> {
        let (origin, names) = self.field.as_ref()?;
        if crate::field_share::own(origin, q) {
            return None;
        }
        let id = q.details.record_id.split('-').next().unwrap_or_default();
        Some(names.get(id).cloned().unwrap_or_else(|| "another field logger".into()))
    }

    fn evaluation(&mut self, cty: &Cty) -> &Evaluation {
        if self.eval.is_none() {
            self.eval = Some(engine::evaluate(&self.def, &self.setup, &self.qsos, cty));
        }
        self.eval.as_ref().unwrap()
    }

    /// Call after any change to the contacts or setup.
    fn changed(&mut self) {
        self.eval = None;
    }

    /// Store the DXCC number of contacts that don't have one yet (imported
    /// before the country file was there), so their countries aren't looked
    /// up again every time. Returns how many were filled in.
    fn fill_in_countries(&mut self, cty: &Cty) -> Result<usize, String> {
        if !self.def.general || cty.is_empty() {
            return Ok(0);
        }
        let mut numbers = Vec::new();
        for q in self.qsos.iter_mut().filter(|q| q.details.dxcc.is_none()) {
            if let Some(c) = cty.lookup(&q.call) {
                q.details.dxcc = Some(c.dxcc);
                numbers.push((q.id, c.dxcc));
            }
        }
        if !numbers.is_empty() {
            self.store.set_dxcc(&numbers)?;
        }
        Ok(numbers.len())
    }
}

/// What editing or deleting a contact changed: in a general log, just the
/// rows that differ, so a long log isn't sent again.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Changed {
    /// Replace these rows (same id), and remove `removed` if set. A contest's new score comes with them.
    Rows {
        rows: Vec<QsoRow>,
        removed: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        score: Option<Score>,
    },
    /// Anything else: the whole log.
    View { view: Box<LogView> },
}

pub struct AppState {
    pub log: Mutex<Option<OpenLog>>,
    /// A log the system asked to open (a double-clicked .qsox), until the page takes it.
    pub pending_open: Mutex<Option<String>>,
    /// The call typed on the entry line but not logged yet: closing QSOXchange asks first, as N1MM+ does.
    pub unlogged: Mutex<Option<String>>,
    /// Closing has been asked about and agreed to: don't ask again.
    pub quitting: std::sync::atomic::AtomicBool,
    pub contests: Mutex<Vec<ContestDef>>,
    pub contest_errors: Mutex<Vec<String>>,
    pub contest_dir: PathBuf,
    /// Where lookup files live: MASTER.SCP, cty.csv and contest code lists such as Shire.db3.
    pub config_dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub settings_path: PathBuf,
    pub rig: Arc<Rig>,
    pub rotator: crate::rotator::Rotator,
    /// An UltraBeam antenna's controller.
    pub antenna: crate::antenna::Antenna,
    pub keyer: Keyer,
    /// Where voice keyer recordings are kept.
    pub voice_dir: PathBuf,
    /// POTA parks and WWFF references looked up, their maps, and POTA's list of parks.
    pub parks: crate::parks::Parks,
    /// SOTA's summits, kept for the field.
    pub summits: crate::summits::Summits,
    pub scp: Mutex<Scp>,
    pub scp_path: PathBuf,
    pub cty: Mutex<Cty>,
    pub cty_path: PathBuf,
    /// Announced DX operations, from NG3K, and where they're kept.
    pub dxpeditions: Mutex<Vec<Dxpedition>>,
    pub dxped_path: PathBuf,
    /// Propagation conditions, from HamQSL, and where they're kept.
    pub conditions: Mutex<Option<Conditions>>,
    pub conditions_path: PathBuf,
    /// The operator's database, once opened: the logs in it are chosen from.
    pub database: Mutex<Option<Database>>,
    /// Where a first database goes, in the Documents folder.
    pub documents_dir: PathBuf,
    pub qrz: Qrz,
    pub hamqth: crate::hamqth::HamQth,
    pub cluster: Cluster,
    pub heard: crate::heard::Heard,
    /// Sharing the open log with other computers on the network.
    pub hub: shared::Hub,
    /// Listening for contacts logged in WSJT-X.
    pub wsjtx: crate::wsjtx::Wsjtx,
    /// The ADIF copies of the logs.
    pub mirror: crate::mirror::Mirror,
    /// Backups sent to the operator's own cloud storage.
    pub cloud: Arc<crate::cloud::Cloud>,
}

impl AppState {
    pub fn new(config_dir: &Path, documents_dir: &Path) -> Self {
        let contest_dir = config_dir.join("contests");
        let (defs, errors) = contest::load_with_lists(Some(&contest_dir), Some(config_dir));
        let settings_path = config_dir.join("settings.json");
        let scp_path = config_dir.join("MASTER.SCP");
        let cty_path = config_dir.join("cty.csv");
        let dxped_path = config_dir.join("adxo.html");
        let conditions_path = config_dir.join("conditions.xml");
        AppState {
            log: Mutex::new(None),
            contests: Mutex::new(defs),
            contest_errors: Mutex::new(errors),
            contest_dir,
            config_dir: config_dir.to_path_buf(),
            settings: Mutex::new(Settings::load(&settings_path)),
            settings_path,
            rig: Arc::new(Rig::default()),
            rotator: Default::default(),
            antenna: Default::default(),
            keyer: Keyer::default(),
            voice_dir: config_dir.join("voice"),
            parks: crate::parks::Parks::new(config_dir),
            summits: crate::summits::Summits::new(config_dir),
            scp: Mutex::new(Scp::load(&scp_path)),
            scp_path,
            cty: Mutex::new(Cty::load(&cty_path)),
            cty_path,
            dxpeditions: Mutex::new(
                std::fs::read(&dxped_path).map(|b| dxped::parse(&dxped::decode(&b))).unwrap_or_default(),
            ),
            dxped_path,
            conditions: Mutex::new(std::fs::read(&conditions_path).ok().and_then(|b| conditions::parse(&dxped::decode(&b)))),
            conditions_path,
            database: Mutex::new(None),
            documents_dir: documents_dir.to_path_buf(),
            qrz: Qrz::default(),
            hamqth: crate::hamqth::HamQth::default(),
            pending_open: Mutex::new(None),
            unlogged: Mutex::new(None),
            quitting: std::sync::atomic::AtomicBool::new(false),
            cluster: Cluster::default(),
            heard: Default::default(),
            hub: shared::Hub::default(),
            wsjtx: Default::default(),
            mirror: Default::default(),
            cloud: Arc::new(crate::cloud::Cloud::new(&config_dir)),
        }
    }

    /// Back up the open database, if there is one: in the background, and (unless
    /// `force`) only when backups are on and it has changed since the last.
    pub fn back_up_soon(&self, force: bool) {
        let Some(path) = self.database.guard().as_ref().map(|d| d.path().to_path_buf()) else {
            return;
        };
        let cfg = self.settings.guard().backup.clone();
        let cloud = self.cloud.clone();
        std::thread::spawn(move || {
            match crate::backup::back_up(&cfg, &path, force) {
                // On a phone, a copy where clearing or reinstalling the app doesn't reach.
                Ok(Some(made)) => crate::share::keep_backup(&made),
                Ok(None) => {}
                Err(e) => eprintln!("{e}"),
            }
            // The newest backup to the cloud, if it isn't there yet (one made as QSOXchange closed goes now).
            tauri::async_runtime::block_on(cloud.sync(&cfg, &path));
        });
    }

    /// Send the ADIF backups anything that has changed: the open log, or every log when
    /// another database or log has been opened, or the folders have changed.
    pub fn write_adif_backups(&self, watch: &mut AdifWatch, on_error: &crate::mirror::OnError) {
        let folders = self.settings.guard().backup.adif_folders.clone();
        let new_folders = self.mirror.set_folders(&folders, on_error);
        if !self.mirror.is_on() {
            return;
        }
        let Some(path) = self.database.guard().as_ref().map(|d| d.path().to_path_buf()) else {
            return;
        };
        if watch.conn.as_ref().is_none_or(|(p, _)| *p != path) {
            watch.conn = rusqlite::Connection::open(&path).ok().map(|c| (path.clone(), c));
            watch.version = None;
            watch.open_log = None;
        }
        // SQLite's count of writes made by other connections: ours makes none.
        let version = watch
            .conn
            .as_ref()
            .and_then(|(_, c)| c.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)).ok());
        let open_log = self.log.guard().as_ref().map(|l| l.log_id);
        let all = new_folders || watch.version.is_none() || open_log != watch.open_log;
        if !all && version == watch.version {
            return;
        }
        match self.send_adif(&path, all) {
            Ok(()) => {
                watch.version = version;
                watch.open_log = open_log;
            }
            // Busy, perhaps: tried again next time round.
            Err(e) => eprintln!("ADIF backup: {e}"),
        }
    }

    /// Render the open log, or with `all` every log of the database at `path`, for the ADIF backups.
    fn send_adif(&self, path: &Path, all: bool) -> CmdResult<()> {
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "QSOXchange".into());
        // Copied out, so no lock is held while rendering.
        let open = self.log.guard().as_ref().filter(|l| l.path == path).map(|l| {
            (l.log_id, l.name.clone(), l.setup.clone(), l.def.clone(), l.qsos.clone())
        });
        let open_id = open.as_ref().map(|o| o.0);
        let send = |id: i64, name: &str, setup: &LogSetup, def: &ContestDef, qsos: &[Qso]| {
            let text = adif::render(def, setup, qsos, &self.cty.guard(), VERSION);
            self.mirror.send(crate::mirror::file_name(&stem, id, name), text);
        };
        if let Some((id, name, setup, def, qsos)) = &open {
            send(*id, name, setup, def, qsos);
        }
        if !all {
            return Ok(());
        }
        let logs = match self.database.guard().as_ref() {
            Some(db) => db.logs()?,
            None => return Ok(()),
        };
        for info in logs.into_iter().filter(|l| Some(l.id) != open_id) {
            let read = match self.database.guard().as_ref() {
                Some(db) if db.path() == path => db.read_log(info.id)?,
                _ => return Ok(()),
            };
            let (store, setup, name) = read;
            // A log whose contest definition has gone can't be rendered: the others still are.
            match self.contest_for(&setup) {
                Ok(def) => send(info.id, &name, &setup, &def, &store.qsos()?),
                Err(e) => eprintln!("ADIF backup of {name}: {e}"),
            }
        }
        Ok(())
    }

    /// On closing: send what's there now and wait a little for it to be written.
    pub fn finish_adif_backups(&self) {
        if !self.mirror.is_on() {
            return;
        }
        let path = self.database.guard().as_ref().map(|d| d.path().to_path_buf());
        if let Some(path) = path {
            if let Err(e) = self.send_adif(&path, false) {
                eprintln!("ADIF backup: {e}");
            }
            self.mirror.flush(std::time::Duration::from_secs(5));
        }
    }

    fn load_contests(&self) -> (Vec<ContestDef>, Vec<String>) {
        contest::load_with_lists(Some(&self.contest_dir), Some(&self.config_dir))
    }

    fn find_contest(&self, id: &str) -> CmdResult<ContestDef> {
        self.contests
            .guard()
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .ok_or_else(|| format!("Unknown contest '{id}'"))
    }

    /// The contest for this log, with a generic contest's own choices applied.
    fn contest_for(&self, setup: &LogSetup) -> CmdResult<ContestDef> {
        Ok(self.find_contest(&setup.contest_id)?.prepare(setup))
    }

    fn remember_database(&self, path: &Path) {
        let mut s = self.settings.guard();
        s.database = Some(path.display().to_string());
        let _ = s.save(&self.settings_path);
    }
}

/// Told to the window when an ADIF backup folder stops taking files.
pub const ADIF_BACKUP_ERROR_EVENT: &str = "adif-backup-error";

/// What the ADIF backups last saw, to tell when there's something new.
#[derive(Default)]
pub struct AdifWatch {
    conn: Option<(PathBuf, rusqlite::Connection)>,
    version: Option<i64>,
    open_log: Option<i64>,
}

/// What a QTC row reports, as the log shows it.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct QtcView {
    /// "S" for one sent, "R" for one received.
    direction: String,
    /// The series, like "39/2": the 39th sent, with two QTCs in it.
    series: String,
    /// When the reported contact was made, HHMM.
    time: String,
    /// The reported contact's call, and the serial number it sent.
    call: String,
    serial: String,
}

/// The QTC a row holds, if it is one.
fn qtc_view(q: &Qso) -> Option<QtcView> {
    let a = &q.details.adif;
    let direction = a.get("APP_QSOX_QTC")?.clone();
    let get = |k: &str| a.get(k).cloned().unwrap_or_default();
    Some(QtcView {
        direction,
        series: get("APP_QSOX_QTC_SERIES"),
        time: get("APP_QSOX_QTC_TIME"),
        call: get("APP_QSOX_QTC_CALL"),
        serial: get("APP_QSOX_QTC_SERIAL"),
    })
}

/// A contact as the log shows it. It owns its contact and result, except in the whole log's
/// view, which borrows them (`Q` and `R` are references there) rather than copying every contact.
#[derive(Serialize)]
pub struct QsoRow<Q = Qso, R = QsoResult> {
    #[serde(flatten)]
    qso: Q,
    #[serde(flatten)]
    result: R,
    /// In general logs: the station's country, if the country file knows it.
    #[serde(flatten)]
    country: Option<Country>,
    /// In general logs: the first contact with this country.
    #[serde(skip_serializing_if = "engine::is_false")]
    new_dxcc: bool,
    /// A QTC (WAE) rather than a contact: what it reports, for the log to show.
    #[serde(skip_serializing_if = "Option::is_none")]
    qtc: Option<QtcView>,
    /// Confirmed by LoTW, a QSL card or QRZ Logbook.
    #[serde(skip_serializing_if = "engine::is_false")]
    confirmed: bool,
    /// Sent to Club Log.
    #[serde(skip_serializing_if = "engine::is_false")]
    clublog_sent: bool,
    /// In the QRZ Logbook.
    #[serde(skip_serializing_if = "engine::is_false")]
    qrz_sent: bool,
    /// Confirmed in the QRZ Logbook.
    #[serde(skip_serializing_if = "engine::is_false")]
    qrz_confirmed: bool,
    #[serde(flatten)]
    places: Places,
    /// eQSL says the station that sent its eQSL is Authenticity Guaranteed.
    #[serde(skip_serializing_if = "engine::is_false")]
    eqsl_ag: bool,
    /// On a field logger: the other field logger that logged it, when it isn't this one (shared in the field, #47).
    /// It counts here, but isn't changed or sent home from here.
    #[serde(skip_serializing_if = "Option::is_none")]
    from_device: Option<String>,
}

/// Where the station was, for awards, as far as the contact says: from an import (DXKeeper and others write these).
#[derive(Debug, Default, Serialize)]
struct Places {
    /// A US state or Canadian province (ADIF STATE).
    #[serde(skip_serializing_if = "String::is_empty")]
    state: String,
    /// An IOTA reference, as OC-001.
    #[serde(skip_serializing_if = "String::is_empty")]
    iota: String,
    /// The other station's parks, POTA's and WWFF's (US-1234,VKFF-0195): the ones you've hunted.
    #[serde(skip_serializing_if = "String::is_empty")]
    park: String,
    /// The other station's summit (W4C/CM-001): one you've chased.
    #[serde(skip_serializing_if = "String::is_empty")]
    summit: String,
}

/// The state, IOTA reference, park(s) and summit typed in the edit window: blank clears one.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PlaceEdit {
    pub state: String,
    pub iota: String,
    pub park: String,
    pub summit: String,
}

/// The other station's summit in a contact's ADIF fields: SOTA_REF, or SIG_INFO when SIG says SOTA.
fn chased_summit(adif: &std::collections::BTreeMap<String, String>) -> String {
    let sig_sota = adif.get("SIG").is_some_and(|s| s.trim().eq_ignore_ascii_case("SOTA"));
    [adif.get("SOTA_REF"), adif.get("SIG_INFO").filter(|_| sig_sota)]
        .into_iter()
        .flatten()
        .find_map(|v| contest::rules::summit_ref(v))
        .unwrap_or_default()
}

/// The ADIF fields that say which park the other station was in.
const PARK_FIELDS: [&str; 3] = ["POTA_REF", "WWFF_REF", "SIG_INFO"];

/// The other station's parks in a contact's ADIF fields: POTA_REF and WWFF_REF, or SIG_INFO when SIG says POTA
/// or WWFF.
fn hunted_parks(adif: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    let refs = |k: &str| adif.get(k).and_then(|v| contest::rules::park_refs(v)).unwrap_or_default();
    let mut out = refs("POTA_REF");
    out.extend(refs("WWFF_REF"));
    let sig = adif.get("SIG").map(|s| s.trim().to_ascii_uppercase()).unwrap_or_default();
    if matches!(sig.as_str(), "POTA" | "WWFF" | "AUSPARKS" | "SIOTA" | "ZLOTA" | "WWBOTA") {
        out.extend(refs("SIG_INFO"));
    }
    out.sort();
    out.dedup();
    out
}

/// Put the other station's parks in a contact's ADIF fields: POTA's in POTA_REF (and SIG POTA, SIG_INFO the
/// first), WWFF's in WWFF_REF (and SIG WWFF when there's no POTA park). None clears them.
fn set_hunted_parks(adif: &mut std::collections::BTreeMap<String, String>, refs: &[String]) {
    let sig_is_park = adif
        .get("SIG")
        .is_some_and(|s| matches!(s.trim().to_ascii_uppercase().as_str(), "POTA" | "WWFF" | "AUSPARKS" | "SIOTA" | "ZLOTA" | "WWBOTA"));
    for k in PARK_FIELDS {
        adif.remove(k);
    }
    if sig_is_park {
        adif.remove("SIG");
    }
    // ZLOTA's, WWBOTA's and SiOTA's go in SIG and SIG_INFO alone, when there's no POTA or WWFF park: there's no
    // field of their own.
    let (others, refs): (Vec<&String>, Vec<&String>) =
        refs.iter().partition(|r| matches!(contest::rules::park_program(r), "ZLOTA" | "WWBOTA" | "SIOTA"));
    let (aus, refs): (Vec<&String>, Vec<&String>) = refs.into_iter().partition(|r| contest::rules::is_ausparks(r));
    let (wwff, pota): (Vec<&String>, Vec<&String>) = refs.into_iter().partition(|r| contest::rules::is_wwff(r));
    if !pota.is_empty() {
        adif.insert("POTA_REF".into(), pota.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","));
        adif.insert("SIG".into(), "POTA".into());
        adif.insert("SIG_INFO".into(), pota[0].clone());
    }
    if let Some(w) = wwff.first() {
        adif.insert("WWFF_REF".into(), (*w).clone());
        if pota.is_empty() {
            adif.insert("SIG".into(), "WWFF".into());
            adif.insert("SIG_INFO".into(), (*w).clone());
        }
    }
    if let Some(a) = aus.first() {
        if pota.is_empty() && wwff.is_empty() {
            adif.insert("SIG".into(), "AUSPARKS".into());
            adif.insert("SIG_INFO".into(), (*a).clone());
        }
    }
    if let Some(o) = others.first() {
        if pota.is_empty() && wwff.is_empty() && aus.is_empty() {
            adif.insert("SIG".into(), contest::rules::park_program(o).into());
            adif.insert("SIG_INFO".into(), (*o).clone());
        }
    }
}

/// The country chosen in the edit window: DXCC entity `n`, or with 0 the call's own (the country file's). The
/// imported country's name, continent and zones go with it: they were the wrong country's.
fn set_country(d: &mut crate::model::QsoDetails, n: u32, cty: &Cty, call: &str) -> CmdResult<()> {
    let dxcc = if n == 0 {
        cty.lookup(call).map(|c| c.dxcc)
    } else {
        Some(cty.by_number(n).ok_or_else(|| format!("Country: no DXCC entity {n} in the country file"))?.dxcc)
    };
    if dxcc != d.dxcc {
        for k in ["DXCC", "COUNTRY", "CONT", "CQZ", "ITUZ"] {
            d.adif.remove(k);
        }
        d.dxcc = dxcc;
    }
    Ok(())
}

/// Put an edit's state and IOTA reference in a contact's ADIF fields, or say what's wrong with them.
fn set_places(adif: &mut std::collections::BTreeMap<String, String>, p: &PlaceEdit) -> CmdResult<()> {
    for (key, typed, value, problem) in [
        ("STATE", &p.state, state_code(&p.state), "State: type its code, such as CT or NSW"),
        ("IOTA", &p.iota, iota_ref(&p.iota), "IOTA: type a reference such as OC-001"),
    ] {
        if typed.trim().is_empty() {
            adif.remove(key);
        } else if value.is_empty() {
            return Err(problem.into());
        } else {
            adif.insert(key.into(), value);
        }
    }
    match contest::rules::park_refs(&p.park) {
        Some(refs) => set_hunted_parks(adif, &refs),
        None => return Err("Park: type a park reference such as AU-1961 or VKFF-0195 (several with commas)".into()),
    }
    if p.summit.trim().is_empty() {
        adif.remove("SOTA_REF");
    } else {
        let Some(summit) = contest::rules::summit_ref(&p.summit) else {
            return Err("Summit: type a summit reference such as W4C/CM-001".into());
        };
        adif.insert("SOTA_REF".into(), summit);
    }
    Ok(())
}

/// A state or province code (CT, NSW) in capitals, or "" if it isn't one.
fn state_code(text: &str) -> String {
    let s = text.trim().to_ascii_uppercase();
    if (2..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic()) { s } else { String::new() }
}

fn places(q: &Qso) -> Places {
    let field = |k: &str| q.details.adif.get(k).map(String::as_str).unwrap_or_default();
    Places {
        state: state_code(field("STATE")),
        iota: iota_ref(field("IOTA")),
        park: hunted_parks(&q.details.adif).join(","),
        summit: chased_summit(&q.details.adif),
    }
}

/// An IOTA reference in its usual form, OC-001, from OC-001, OC001 or OC-1; "" if it isn't one.
fn iota_ref(text: &str) -> String {
    let t = text.trim().to_ascii_uppercase().replace(['-', ' '], "");
    if !t.is_ascii() {
        return String::new();
    }
    let (cont, num) = t.split_at(t.len().min(2));
    let known = ["AF", "AN", "AS", "EU", "NA", "OC", "SA"].contains(&cont);
    match num.parse::<u16>() {
        Ok(n) if known && (1..=3).contains(&num.len()) && n >= 1 => format!("{cont}-{n:03}"),
        _ => String::new(),
    }
}

/// What logging a contact changed: in a general log, usually just the new row
/// at the end, so a long log isn't sent again for every contact.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Logged {
    /// The contact is the newest in the log; add this row to the end.
    Row { row: Box<QsoRow> },
    /// A contest contact, the newest: the new row, any earlier row its scoring changed
    /// (the station's "can be worked again" time), and the new score.
    Delta { rows: Vec<QsoRow>, score: Score },
    /// Anything else: the whole log.
    View { view: Box<LogView> },
}

#[derive(Serialize)]
pub struct LogView {
    /// Which log it is: the database and the log's number in it.
    path: String,
    /// The log's name in the database.
    name: String,
    setup: LogSetup,
    contest: ContestDef,
    /// The rows, written out while the log is locked, straight from its contacts: a big log's
    /// contacts (with the ADIF fields they carry) would otherwise all be copied first.
    qsos: Box<serde_json::value::RawValue>,
    score: Score,
}

#[derive(Serialize)]
pub struct ContestList {
    contests: Vec<ContestDef>,
    errors: Vec<String>,
    user_dir: String,
}

#[derive(Serialize)]
pub struct ScpStatus {
    /// Calls in MASTER.SCP; 0 when there is none.
    count: usize,
    path: String,
    /// When MASTER.SCP was last downloaded or imported.
    updated: Option<chrono::DateTime<Utc>>,
}

/// A contest's list of exchange codes, e.g. the WIA's Shire.db3.
#[derive(Serialize)]
pub struct CodeListStatus {
    file: String,
    /// What each code is, e.g. "shire".
    item: String,
    url: String,
    /// Codes in the list; 0 when there is none or it can't be read.
    count: usize,
    /// Where the list is, or will be saved.
    path: String,
    updated: Option<DateTime<Utc>>,
    error: Option<String>,
    /// The contests that use it.
    contests: Vec<String>,
}

#[derive(Serialize)]
pub struct CtyStatus {
    /// DXCC entities in the country file; 0 when there is none.
    count: usize,
    path: String,
    updated: Option<DateTime<Utc>>,
}

/// Whether a country has been worked before, on a band or in a mode class.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    New,
    Worked,
    Confirmed,
}

#[derive(Serialize)]
pub struct DxCheck {
    country: Country,
    /// The country on any band and mode.
    any: Need,
    /// The country on this band.
    band: Need,
    /// The country in this mode class (phone, CW or data).
    mode: Need,
    /// The country on each band and mode class it has been worked on.
    slots: Vec<Slot>,
}

#[derive(Serialize)]
pub struct Slot {
    band: String,
    /// PH, CW or DG.
    class: &'static str,
    need: Need,
}

#[derive(Serialize)]
pub struct ImportResult {
    summary: ImportSummary,
    view: LogView,
}

#[derive(Serialize)]
pub struct SyncResult {
    summary: crate::confirm::MergeSummary,
    view: LogView,
}

#[derive(Serialize)]
pub struct CheckResult {
    result: QsoResult,
    /// Sent serial this contact would use.
    sent_nr: String,
    /// Locator last received from this station.
    known_locator: Option<String>,
    /// `number` field (e.g. branch) last received from this station.
    known_exch: Option<String>,
    /// Name last logged for this station, in general logs.
    known_name: Option<String>,
    /// Country and whether it's needed, in general logs.
    dx: Option<DxCheck>,
    /// Where the call's country is, in any log, e.g. for its gray line.
    place: Option<Place>,
    previous: Vec<QsoRow>,
    /// In general logs: the bands and mode classes this call was worked on in the database's other logs.
    elsewhere: Vec<Slot>,
    /// Your note about this station, kept in the database (any log).
    call_note: Option<String>,
}

/// A country's name and middle, as (latitude north, longitude east).
#[derive(Serialize)]
pub struct Place {
    country: String,
    lat: f64,
    lon: f64,
}

/// A contact's DXCC number: stored with it, else the country file's answer.
fn dxcc_of(cty: &Cty, q: &Qso) -> Option<u32> {
    q.details.dxcc.or_else(|| cty.lookup(&q.call).map(|c| c.dxcc))
}

/// The contacts that are the first with their country, which show NEW.
fn first_of_country(log: &OpenLog, cty: &Cty) -> std::collections::HashSet<i64> {
    let mut seen = std::collections::HashSet::new();
    log.qsos
        .iter()
        .filter(|q| dxcc_of(cty, q).is_some_and(|d| seen.insert(d)))
        .map(|q| q.id)
        .collect()
}

/// A general log's row for one contact.
fn general_row(cty: &Cty, q: &Qso, new_dxcc: bool) -> QsoRow {
    QsoRow {
        from_device: None,
        country: country_of(cty, q),
        confirmed: confirmed(q),
        clublog_sent: clublog::was_sent(q),
        qrz_sent: crate::qrz::was_sent(q),
        qrz_confirmed: crate::confirm::qrz_confirmed(q),
        qtc: qtc_view(q),
        places: places(q),
        eqsl_ag: crate::eqsl::is_ag(q),
        qso: q.clone(),
        result: QsoResult::default(),
        new_dxcc,
    }
}

/// The country of a contact: the DXCC number it was logged or imported with, else
/// the country file's answer for the call.
fn country_of(cty: &Cty, q: &Qso) -> Option<Country> {
    let mut country = match q.details.dxcc {
        // The call's own entry where it's the same country: it has the zones of the call's prefix (VK6 is
        // CQ zone 29, the rest of VK 30), which the country as a whole doesn't.
        Some(n) => match cty.lookup(&q.call) {
            Some(c) if c.dxcc == n => c,
            _ => cty.by_number(n).unwrap_or_else(|| Country {
                dxcc: n,
                country: format!("DXCC {n}"),
                ..Default::default()
            }),
        },
        None => cty.lookup(&q.call)?,
    };
    // A zone the contact carries itself (from an import) is the station's own, so it wins.
    let zone = |key: &str, max: u8| q.details.adif.get(key).and_then(|z| z.trim().parse::<u8>().ok()).filter(|z| (1..=max).contains(z));
    if let Some(z) = zone("CQZ", 40) {
        country.cqz = z;
    }
    if let Some(z) = zone("ITUZ", 90) {
        country.ituz = z;
    }
    Some(country)
}

use crate::confirm::confirmed;

/// Rows for the log, with countries in general logs.
fn rows<'a>(log: &'a OpenLog, cty: &Cty, results: &'a [QsoResult]) -> Vec<QsoRow<&'a Qso, &'a QsoResult>> {
    let mut seen = std::collections::HashSet::new();
    log.qsos
        .iter()
        .zip(results)
        .map(|(qso, result)| {
            let country = if log.def.general { country_of(cty, qso) } else { None };
            let new_dxcc = country.as_ref().is_some_and(|c| seen.insert(c.dxcc));
            QsoRow {
                confirmed: confirmed(qso),
                clublog_sent: clublog::was_sent(qso),
                qrz_sent: crate::qrz::was_sent(qso),
                qrz_confirmed: crate::confirm::qrz_confirmed(qso),
                qtc: qtc_view(qso),
                places: places(qso),
                eqsl_ag: crate::eqsl::is_ag(qso),
                from_device: log.logged_on(qso),
                qso,
                result,
                country,
                new_dxcc,
            }
        })
        .collect()
}

fn dx_check(log: &OpenLog, cty: &Cty, draft: &Qso) -> Option<DxCheck> {
    let country = cty.lookup(&draft.call)?;
    let class = modes::class(&draft.mode);
    let (mut any, mut band, mut mode) = (Need::New, Need::New, Need::New);
    let mut slots: std::collections::BTreeMap<(String, &'static str), Need> = Default::default();
    for q in &log.qsos {
        if dxcc_of(cty, q) != Some(country.dxcc) {
            continue;
        }
        let need = if confirmed(q) { Need::Confirmed } else { Need::Worked };
        any = any.max(need);
        if q.band == draft.band {
            band = band.max(need);
        }
        if modes::class(&q.mode) == class {
            mode = mode.max(need);
        }
        let slot = slots.entry((q.band.clone(), modes::class(&q.mode))).or_insert(need);
        *slot = (*slot).max(need);
    }
    Some(DxCheck {
        country,
        any,
        band,
        mode,
        slots: slots
            .into_iter()
            .map(|((band, class), need)| Slot { band, class, need })
            .collect(),
    })
}

/// For the timing tests: how long each part of making the open log's view takes.
#[cfg(test)]
pub(crate) fn time_view_parts(state: &AppState) {
    let t = |what: &str, s: std::time::Instant| println!("{:>8.1} ms    {what}", s.elapsed().as_secs_f64() * 1000.0);
    let mut guard = state.log.guard();
    let log = guard.as_mut().unwrap();
    let cty = state.cty.guard();
    log.changed();
    let s = std::time::Instant::now();
    log.evaluation(&cty);
    t("evaluating (scoring) it", s);
    let s = std::time::Instant::now();
    let r = rows(log, &cty, &log.eval.as_ref().unwrap().results);
    t("making the rows", s);
    let s = std::time::Instant::now();
    let json = serde_json::value::to_raw_value(&r).unwrap();
    t(&format!("writing them out ({:.1} MB)", json.get().len() as f64 / 1e6), s);
}

fn view(log: &mut OpenLog, cty: &Cty) -> LogView {
    let score = log.evaluation(cty).score.clone();
    let log = &*log;
    let qsos = serde_json::value::to_raw_value(&rows(log, cty, &log.eval.as_ref().unwrap().results))
        .unwrap_or_else(|_| serde_json::value::to_raw_value(&[0u8; 0]).unwrap());
    LogView {
        path: format!("{}#{}", log.path.display(), log.log_id),
        name: log.name.clone(),
        setup: log.setup.clone(),
        contest: log.def.clone(),
        qsos,
        score,
    }
}

fn next_sent_nr(log: &OpenLog, band: &str) -> String {
    if log.def.has_field(ExchField::Serial) {
        let per_band = log.setup.serial_per_band || log.def.serial_per_band;
        let max = log
            .qsos
            .iter()
            .filter(|q| !per_band || q.band == band)
            .filter_map(|q| q.sent_nr.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{:03}", max + 1)
    } else {
        String::new()
    }
}

/// A `number` field as stored: listed codes (e.g. shires) in capitals, anything else
/// just trimmed, since general logs keep free text there.
fn exch_code(def: &ContestDef, s: &str) -> String {
    if def.is_sota() {
        // A summit as W4C/CM-001; one that isn't a summit is kept as typed, and flagged.
        return contest::rules::summit_ref(s).unwrap_or_else(|| s.trim().to_ascii_uppercase());
    }
    if def.is_pota() {
        // Parks as US-1234, several (an n-fer) with commas; one that isn't a park is kept as typed, and flagged.
        return contest::rules::park_refs(s).map(|r| r.join(",")).unwrap_or_else(|| s.trim().to_ascii_uppercase());
    }
    if def.number_rules.is_structured() {
        // Capitals with single spaces, so "a  72 ct" and "A 72 CT" are the same.
        s.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_uppercase()
    } else if def.number_list.is_some() {
        contest::def::norm_code(s)
    } else {
        s.trim().to_string()
    }
}

fn draft_qso(log: &OpenLog, input: &QsoInput) -> Qso {
    let rst = |s: &str| {
        if s.trim().is_empty() {
            modes::default_rst(&input.mode).to_string()
        } else {
            s.trim().to_string()
        }
    };
    let sent_locator = if log.def.has_field(ExchField::Locator) {
        geo::normalize_locator(&log.setup.station.locator)
    } else {
        String::new()
    };
    Qso {
        id: -1,
        time: input.time.unwrap_or_else(Utc::now),
        call: callsign::normalize(&input.call),
        band: crate::bands::canonical(&input.band),
        mode: input.mode.clone(),
        freq_khz: input.freq_khz,
        sent_rst: if log.def.has_field(ExchField::Rst) { rst(&input.sent_rst) } else { String::new() },
        sent_nr: next_sent_nr(log, &input.band),
        sent_locator,
        rcvd_rst: if log.def.has_field(ExchField::Rst) { rst(&input.rcvd_rst) } else { String::new() },
        rcvd_nr: input.rcvd_nr.trim().to_string(),
        rcvd_locator: geo::normalize_locator(&input.rcvd_locator),
        operator: String::new(),
        sent_exch: if log.def.has_field(ExchField::Number) {
            exch_code(&log.def, &log.setup.sent_number)
        } else if log.def.has_field(ExchField::Text) {
            input.sent_exch.trim().to_string()
        } else {
            String::new()
        },
        rcvd_exch: exch_code(&log.def, &input.rcvd_exch),
        details: crate::model::QsoDetails {
            name: input.name.trim().to_string(),
            qth: input.qth.trim().to_string(),
            comment: input.comment.trim().to_string(),
            // From a lookup, not typed: one that isn't a code is left out rather than refusing the contact.
            adif: {
                let mut adif: std::collections::BTreeMap<String, String> = [("STATE", state_code(&input.state)), ("IOTA", iota_ref(&input.iota))]
                    .into_iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(k, v)| (k.to_string(), v))
                    .collect();
                // The power it was made with (the field view's 5W), as ADIF keeps it: watts.
                if let Some(w) = input.power.trim().parse::<f64>().ok().filter(|w| *w > 0.0) {
                    adif.insert("TX_PWR".into(), format!("{w}"));
                }
                // A hunted park, in any log but a park activation's (whose parks are its exchange).
                if !log.def.is_pota() {
                    let refs = contest::rules::park_refs(&input.park).unwrap_or_default();
                    if !refs.is_empty() {
                        set_hunted_parks(&mut adif, &refs);
                    }
                }
                adif
            },
            ..Default::default()
        },
    }
}

fn with_log<T>(state: &AppState, f: impl FnOnce(&mut OpenLog) -> CmdResult<T>) -> CmdResult<T> {
    let mut guard = state.log.guard();
    let log = guard.as_mut().ok_or("No log is open")?;
    f(log)
}

#[tauri::command]
pub fn list_contests(state: State<AppState>) -> ContestList {
    let (defs, errors) = state.load_contests();
    *state.contests.guard() = defs.clone();
    *state.contest_errors.guard() = errors.clone();
    ContestList {
        contests: defs,
        errors,
        user_dir: state.contest_dir.display().to_string(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Settings {
    state.settings.guard().clone()
}

/// What the page's copy of the settings can't change, since only the app does, and the page's may be from before:
/// the chat keys, the database used last (a page loaded before the first database was made would forget it), and the
/// old single log still to import.
fn keep_app_owned(state: &AppState, settings: &mut Settings) {
    let kept = state.settings.guard();
    settings.chat.keys = kept.chat.keys.clone();
    settings.database = kept.database.clone();
    settings.last_log = kept.last_log.clone();
}

#[tauri::command(async)]
pub fn save_settings(app: AppHandle, state: State<AppState>, mut settings: Settings) -> CmdResult<()> {
    // New settings, perhaps a new token: Club Log may be tried again.
    clublog::reset_refused();
    keep_app_owned(&state, &mut settings);
    // A cleared chat server goes back to the default (turning chat off is the tick box).
    if settings.chat.server.trim().is_empty() {
        settings.chat.server = crate::settings::DEFAULT_CHAT_SERVER.into();
    }
    settings.save(&state.settings_path)?;
    let old = std::mem::replace(&mut *state.settings.guard(), settings.clone());
    if old.keyer.cw != settings.keyer.cw {
        state.keyer.cw_settings(&settings.keyer.cw);
    }
    if old.wsjtx != settings.wsjtx {
        state.wsjtx.start(app, settings.wsjtx);
    }
    Ok(())
}

/// Open the log `id` of the open database, making it the log being worked on.
pub(crate) fn start_log(state: &AppState, db: &Database, id: i64) -> CmdResult<LogView> {
    let log = load_log(state, db, id)?;
    install_log(state, log)
}

/// The log `id` of the open database, read but not yet the log being worked on.
fn load_log(state: &AppState, db: &Database, id: i64) -> CmdResult<OpenLog> {
    let (store, setup, name) = db.open_log(id)?;
    let def = state.contest_for(&setup)?;
    let qsos = store.qsos()?;
    let mut log = OpenLog::new(db.path().to_path_buf(), id, name, store, setup, def, qsos);
    // A field logger: another field logger's contacts in it show as that device's.
    if crate::handoff::paired_with(db).ok().flatten().is_some() {
        let names = crate::field_share::peers(db).into_iter().map(|p| (p.id, p.name)).collect();
        log.field = Some((db.origin().to_string(), names));
    }
    Ok(log)
}

/// Make `log` the log being worked on.
fn install_log(state: &AppState, mut log: OpenLog) -> CmdResult<LogView> {
    let cty = state.cty.guard();
    log.fill_in_countries(&cty)?;
    let v = view(&mut log, &cty);
    drop(cty);
    *state.log.guard() = Some(log);
    // Anyone the log is shared with sees the new one.
    shared::announce_reload(state);
    Ok(v)
}

/// What the start screen and the log chooser need to know.
#[derive(Serialize)]
pub struct DatabaseState {
    /// The open database, if any, and the logs in it, most recently used first.
    path: Option<String>,
    logs: Vec<LogInfo>,
    /// Where a first database goes: Documents/QSOXchange/QSOXchange.qsodb.
    default_path: String,
    /// The database used last time, offered for opening.
    last_path: Option<String>,
    /// A single-log file from before databases (the last log open then), offered
    /// for importing. Only its name is looked at: the file isn't touched.
    previous_log: Option<String>,
}

fn default_database_path(state: &AppState) -> PathBuf {
    state.documents_dir.join("QSOXchange").join("QSOXchange.qsodb")
}

#[derive(Serialize)]
pub struct DatabaseFolder {
    /// Documents/QSOXchange, where databases go: made if it isn't there yet.
    pub folder: String,
    /// A name for a new database there that isn't taken: QSOXchange.qsodb, else QSOXchange 2.qsodb…
    pub new_name: String,
}

/// Where the Open and New database windows start.
#[tauri::command]
pub fn database_folder(state: State<AppState>) -> CmdResult<DatabaseFolder> {
    let path = default_database_path(&state);
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_else(|| state.documents_dir.clone());
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let new_name = (1..)
        .map(|n: u32| if n == 1 { "QSOXchange.qsodb".to_string() } else { format!("QSOXchange {n}.qsodb") })
        .find(|name| !folder.join(name).exists())
        .unwrap_or_default();
    Ok(DatabaseFolder { folder: folder.display().to_string(), new_name })
}

fn database_state_of(state: &AppState) -> CmdResult<DatabaseState> {
    let db = state.database.guard();
    let settings = state.settings.guard();
    Ok(DatabaseState {
        path: db.as_ref().map(|d| d.path().display().to_string()),
        logs: db.as_ref().map(|d| d.logs()).transpose()?.unwrap_or_default(),
        default_path: default_database_path(state).display().to_string(),
        last_path: settings.database.clone(),
        previous_log: settings.last_log.clone(),
    })
}

#[tauri::command]
pub fn database_status(state: State<AppState>) -> CmdResult<DatabaseState> {
    database_state_of(&state)
}

/// Open the database at `path` (the default place if none), making it first if
/// `create` is set and there isn't one. Any log open is closed.
// These do real work (files, the database, scoring a whole log), so they run off the window's
// main thread: it stays responsive while a big log opens, imports or exports.
#[tauri::command(async)]
pub fn database_open(app: AppHandle, state: State<AppState>, path: Option<String>, create: bool) -> CmdResult<DatabaseState> {
    let path = path.map(PathBuf::from).unwrap_or_else(|| default_database_path(&state));
    let db = if create && !path.exists() { Database::create(&path)? } else { Database::open(&path)? };
    *state.log.guard() = None;
    *state.database.guard() = Some(db);
    state.remember_database(&path);
    state.back_up_soon(false);
    crate::handoff_net::autostart(&app);
    // A field logger starting at home: bring its lists up to date from the main logger, in the background.
    let a = app.clone();
    tauri::async_runtime::spawn(async move { share_lists(&a).await });
    database_state_of(&state)
}

/// Back up the open database now, whether or not it has changed. Returns the backup's path.
#[tauri::command(async)]
pub fn backup_now(state: State<AppState>) -> CmdResult<String> {
    let path = state.database.guard().as_ref().map(|d| d.path().to_path_buf()).ok_or("Open your database first")?;
    let cfg = state.settings.guard().backup.clone();
    let made = crate::backup::back_up(&cfg, &path, true)?.ok_or("No backup was made")?;
    crate::share::keep_backup(&made);
    let cloud = state.cloud.clone();
    tauri::async_runtime::spawn(async move { cloud.sync(&cfg, &path).await });
    Ok(made.display().to_string())
}

/// The newest backup of the open database to another app (Drive, email, another phone): the phone's share sheet. A
/// backup is made first if there's none yet.
#[tauri::command(async)]
pub fn backup_share(app: AppHandle, state: State<AppState>) -> CmdResult<String> {
    let path = state.database.guard().as_ref().map(|d| d.path().to_path_buf()).ok_or("Open your database first")?;
    let cfg = state.settings.guard().backup.clone();
    let latest = match crate::backup::list(&cfg, &path).pop() {
        Some(p) => p,
        None => crate::backup::back_up(&cfg, &path, true)?.ok_or("No backup was made")?,
    };
    let name = latest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "QSOXchange.qsodb".into());
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let copy = dir.join(&name);
    std::fs::copy(&latest, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
    crate::share::share(&app, &[copy], "QSOXchange backup")?;
    Ok(name)
}

/// Save all of QSOXchange's settings to `path`, with the window's own preferences (`browser`, JSON). Returns how
/// many files went in.
#[tauri::command(async)]
pub fn settings_export(state: State<AppState>, path: String, browser: String) -> CmdResult<usize> {
    // What's in use now, saved first, so the file has it.
    let _ = state.settings.guard().save(&state.settings_path);
    crate::settings_backup::export(&state.config_dir, &browser, Path::new(&path))
}

/// Put back settings saved with settings_export, and use them. Returns the window's preferences (JSON) for the page
/// to restore; QSOXchange is then restarted so everything picks them up.
#[tauri::command(async)]
pub fn settings_import(state: State<AppState>, path: String) -> CmdResult<String> {
    let browser = crate::settings_backup::import(&state.config_dir, Path::new(&path))?;
    *state.settings.guard() = Settings::load(&state.settings_path);
    Ok(browser)
}

/// The cloud backups: the account connected, and how the uploads are doing.
#[tauri::command]
pub fn cloud_status(state: State<AppState>) -> crate::cloud::CloudStatus {
    state.cloud.status()
}

/// Connect a cloud account for backups (`provider`: "onedrive"), signing in in the browser.
#[tauri::command]
pub async fn cloud_connect(app: AppHandle, state: State<'_, AppState>, provider: String) -> CmdResult<crate::cloud::CloudStatus> {
    use tauri_plugin_opener::OpenerExt;
    let cloud = state.cloud.clone();
    let status = cloud.connect(&provider, |url| app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())).await?;
    // Send the newest backup straight away.
    let db = state.database.guard().as_ref().map(|d| d.path().to_path_buf());
    if let Some(path) = db {
        let cfg = state.settings.guard().backup.clone();
        tauri::async_runtime::spawn(async move { cloud.sync(&cfg, &path).await });
    }
    Ok(status)
}

/// Disconnect the cloud account: backups stay on this computer only. What's in the cloud is left there.
#[tauri::command]
pub fn cloud_disconnect(state: State<AppState>) -> CmdResult<()> {
    Ok(state.cloud.disconnect()?)
}

/// Upload the newest backup now, if the cloud hasn't got it, and tidy the cloud folder.
#[tauri::command]
pub async fn cloud_sync_now(state: State<'_, AppState>) -> CmdResult<crate::cloud::CloudStatus> {
    let path = state.database.guard().as_ref().map(|d| d.path().to_path_buf()).ok_or("Open your database first")?;
    let cfg = state.settings.guard().backup.clone();
    state.cloud.sync(&cfg, &path).await;
    Ok(state.cloud.status())
}

/// Where the open database's backups go, how many there are and the newest. Uses
/// `config` (the settings being edited) where given.
#[tauri::command]
pub fn backup_status(
    state: State<AppState>,
    config: Option<crate::backup::BackupConfig>,
) -> Option<crate::backup::BackupStatus> {
    let path = state.database.guard().as_ref().map(|d| d.path().to_path_buf())?;
    let cfg = config.unwrap_or_else(|| state.settings.guard().backup.clone());
    Some(crate::backup::status(&cfg, &path))
}

/// A country worked on a band in a mode class (PH, CW or DG), whether it's confirmed (LoTW or card), and by LoTW.
pub type Worked = (u32, String, &'static str, bool, bool);

/// What's been worked in every log of the open database, for telling which stations are needed.
#[tauri::command(async)]
pub fn worked_all(state: State<AppState>) -> CmdResult<Vec<Worked>> {
    let rows = match state.database.guard().as_ref() {
        Some(db) => db.worked()?,
        None => Vec::new(),
    };
    Ok(worked_from(rows, &state.cty.guard()))
}

/// Each band and mode class's best, from (band, mode, confirmed) rows.
fn slots_of(rows: Vec<(String, String, bool)>) -> Vec<Slot> {
    let mut best: std::collections::BTreeMap<(String, &'static str), Need> = Default::default();
    for (band, mode, confirmed) in rows {
        let need = if confirmed { Need::Confirmed } else { Need::Worked };
        let slot = best.entry((band, modes::class(&mode))).or_insert(need);
        *slot = (*slot).max(need);
    }
    best.into_iter().map(|((band, class), need)| Slot { band, class, need }).collect()
}

#[allow(clippy::type_complexity)]
fn worked_from(rows: Vec<(Option<u32>, String, String, String, bool, bool)>, cty: &Cty) -> Vec<Worked> {
    let set: std::collections::BTreeSet<Worked> = rows
        .into_iter()
        .filter_map(|(dxcc, call, band, mode, confirmed, lotw)| {
            let dxcc = dxcc.or_else(|| cty.lookup(&call).map(|c| c.dxcc))?;
            Some((dxcc, band, crate::modes::class(&mode), confirmed, lotw))
        })
        .collect();
    set.into_iter().collect()
}

/// Each grid square worked on each band in every log of the open database, and whether it's confirmed.
#[tauri::command(async)]
pub fn grids_worked(state: State<AppState>) -> CmdResult<Vec<(String, String, bool)>> {
    match state.database.guard().as_ref() {
        Some(db) => db.grids_worked(),
        None => Ok(Vec::new()),
    }
}

/// The open database's chase list.
#[tauri::command]
pub fn chase_get(state: State<AppState>) -> CmdResult<serde_json::Value> {
    match state.database.guard().as_ref() {
        Some(db) => db.chase(),
        None => Ok(serde_json::json!([])),
    }
}

#[tauri::command]
pub fn chase_set(state: State<AppState>, list: serde_json::Value) -> CmdResult<()> {
    state.database.guard().as_ref().ok_or("Open your database first")?.set_chase(&list)
}

/// The open contest log's multipliers still to work, on each band or mode they count on.
#[tauri::command(async)]
pub fn contest_missing(state: State<AppState>) -> CmdResult<Vec<contest::progress::MissingMults>> {
    // The log first, then the country file, as everywhere else.
    with_log(&state, |log| Ok(contest::progress::missing(&log.def, &log.setup, &log.qsos, &state.cty.guard())))
}

/// For Debug mults: each contact's multipliers (by contact ID), what each gave, and whether it was new or which contact
/// had it first, as the score counts them.
#[tauri::command(async)]
pub fn contest_mult_trace(state: State<AppState>) -> CmdResult<Vec<(i64, Vec<contest::engine::MultStep>)>> {
    with_log(&state, |log| {
        let cty = state.cty.guard();
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &cty);
        Ok(engine::mult_trace(&log.def, &log.setup, &log.qsos, &cty, &eval.results))
    })
}

/// The DXCC countries and CQ zones worked in the open log's valid contacts, whatever the contest counts: from
/// each contact's own country and zone, or its call's in the country file. For the gauges.
#[derive(Serialize)]
pub struct CountriesWorked {
    pub countries: usize,
    pub zones: usize,
    /// Each country once on every band it's worked on.
    pub band_countries: usize,
}

#[tauri::command(async)]
pub fn contest_worked(state: State<AppState>) -> CmdResult<CountriesWorked> {
    // The log first, then the country file, as everywhere else.
    with_log(&state, |log| {
        let cty = state.cty.guard();
        let eval = contest::engine::evaluate(&log.def, &log.setup, &log.qsos, &cty);
        let (mut countries, mut zones, mut band_countries) = (std::collections::HashSet::new(), std::collections::HashSet::new(), std::collections::HashSet::new());
        for (q, r) in log.qsos.iter().zip(&eval.results) {
            if r.dupe || r.invalid.is_some() || contest::engine::qtc_series(q).is_some() {
                continue;
            }
            let Some(c) = country_of(&cty, q) else { continue };
            countries.insert(c.dxcc);
            band_countries.insert((c.dxcc, q.band.clone()));
            if c.cqz > 0 {
                zones.insert(c.cqz);
            }
        }
        Ok(CountriesWorked { countries: countries.len(), zones: zones.len(), band_countries: band_countries.len() })
    })
}

/// An earlier year's log, as Pace keeps its run: the database, the log, and how many contacts it has.
type PastRunKey = (String, i64, usize);

/// Earlier years' runs for Pace, scored once each.
fn past_runs() -> &'static Mutex<std::collections::HashMap<PastRunKey, contest::progress::Run>> {
    static RUNS: std::sync::OnceLock<Mutex<std::collections::HashMap<PastRunKey, contest::progress::Run>>> = std::sync::OnceLock::new();
    RUNS.get_or_init(Default::default)
}

/// The open contest log's run so far, and the other logs of the same contest in the database (other years), each as
/// contacts, multipliers and score by minutes since its start: for pace and year-on-year.
#[tauri::command(async)]
pub fn contest_history(state: State<AppState>) -> CmdResult<Vec<contest::progress::Run>> {
    let (current, contest_id, def) = with_log(&state, |log| {
        if log.def.general || log.def.is_pota() || log.def.is_sota() {
            return Err("Pace is for contest logs".to_string());
        }
        Ok((
            contest::progress::run(&log.def, &log.setup, &log.qsos, &state.cty.guard(), log.log_id, &log.name, true),
            log.setup.contest_id.clone(),
            log.def.clone(),
        ))
    })?;
    // The other logs read first, with the database held alone; then scored. Earlier years don't change, so each is
    // scored once and kept: by database, log and how many contacts it has (one with contacts added or deleted since is
    // scored again; an edit that keeps the count shows after a restart).
    let this = current.log_id;
    let (wanted, unread): (Vec<PastRunKey>, Vec<(PastRunKey, LogSetup, String, Vec<Qso>)>) = {
        let guard = state.database.guard();
        let Some(db) = guard.as_ref() else { return Ok(vec![current]) };
        let db_path = db.path().display().to_string();
        let wanted: Vec<PastRunKey> = db
            .logs()?
            .into_iter()
            .filter(|l| l.contest_id == contest_id && l.id != this && l.qsos > 0)
            .map(|l| (db_path.clone(), l.id, l.qsos as usize))
            .collect();
        let kept = past_runs().guard();
        let unread = wanted
            .iter()
            .filter(|k| !kept.contains_key(*k))
            .filter_map(|k| {
                let (store, setup, name) = db.read_log(k.1).ok()?;
                Some((k.clone(), setup, name, store.qsos().ok()?))
            })
            .collect();
        (wanted, unread)
    };
    let cty = state.cty.guard();
    let scored: Vec<_> =
        unread.iter().map(|(k, setup, name, qsos)| (k.clone(), contest::progress::run(&def, setup, qsos, &cty, k.1, name, false))).collect();
    drop(cty);
    let mut kept = past_runs().guard();
    kept.extend(scored);
    let mut runs: Vec<_> = wanted.iter().filter_map(|k| kept.get(k).cloned()).collect();
    drop(kept);
    // Newest first, after this one.
    runs.sort_by(|a, b| b.start.cmp(&a.start));
    runs.insert(0, current);
    Ok(runs)
}

/// The bands each call has been worked on, in every log of the open database.
#[tauri::command(async)]
pub fn bands_worked(state: State<AppState>, calls: Vec<String>) -> CmdResult<Vec<Vec<String>>> {
    match state.database.guard().as_ref() {
        Some(db) => db.bands_worked(&calls),
        None => Ok(vec![Vec::new(); calls.len()]),
    }
}

/// How each ADIF backup folder is doing.
#[tauri::command]
pub fn adif_backup_status(state: State<AppState>) -> Vec<crate::mirror::FolderStatus> {
    state.mirror.status()
}

/// The key `server` gave `call`, if it has given one.
#[tauri::command]
pub fn chat_key(state: State<AppState>, server: String, call: String) -> Option<String> {
    let name = crate::settings::ChatConfig::key_name(&server, &call);
    state.settings.guard().chat.keys.get(&name).cloned()
}

/// Keep the key `server` gave `call` when it registered it (or forget it, with none).
#[tauri::command]
pub fn chat_key_set(state: State<AppState>, server: String, call: String, key: Option<String>) -> CmdResult<()> {
    let name = crate::settings::ChatConfig::key_name(&server, &call);
    let mut settings = state.settings.guard();
    match key.filter(|k| !k.trim().is_empty()) {
        Some(k) => settings.chat.keys.insert(name, k.trim().to_string()),
        None => settings.chat.keys.remove(&name),
    };
    settings.save(&state.settings_path)
}

/// Whether QSOXchange is listening for WSJT-X, and what it last heard.
#[tauri::command]
pub fn wsjtx_status(state: State<AppState>) -> crate::wsjtx::WsjtxStatus {
    state.wsjtx.status()
}

/// A new log in the open database, opened.
#[tauri::command(async)]
pub fn log_create(state: State<AppState>, name: String, setup: LogSetup) -> CmdResult<LogView> {
    state.contest_for(&setup)?;
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    let id = db.create_log(&name, &setup)?;
    start_log(&state, db, id)
}

#[tauri::command(async)]
pub fn log_open(state: State<AppState>, id: i64) -> CmdResult<LogView> {
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    start_log(&state, db, id)
}

#[tauri::command(async)]
pub fn log_rename(state: State<AppState>, id: i64, name: String) -> CmdResult<Vec<LogInfo>> {
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    db.rename_log(id, &name)?;
    if let Some(log) = state.log.guard().as_mut().filter(|l| l.log_id == id) {
        log.name = name.trim().to_string();
    }
    db.logs()
}

/// Pin a log to the top of the list, or unpin it.
#[tauri::command(async)]
pub fn log_pin(state: State<AppState>, id: i64, pinned: bool) -> CmdResult<Vec<LogInfo>> {
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    db.pin_log(id, pinned)?;
    db.logs()
}

/// Take a log out of the list; its contacts stay in the file. If it's the one
/// being worked on, it's closed.
#[tauri::command(async)]
pub fn log_delete(state: State<AppState>, id: i64) -> CmdResult<Vec<LogInfo>> {
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    db.delete_log(id)?;
    let mut open = state.log.guard();
    if open.as_ref().is_some_and(|l| l.log_id == id) {
        *open = None;
    }
    db.logs()
}

#[derive(Serialize)]
pub struct Imported {
    id: i64,
    name: String,
    database: DatabaseState,
}

/// Add a single-log `.qsox` file (or an OpenVKCL `.ovkcl` log) to the open
/// database as a new log. The file is left exactly as it was.
#[tauri::command(async)]
pub fn log_import(state: State<AppState>, path: String) -> CmdResult<Imported> {
    let (id, name) = {
        let mut guard = state.database.guard();
        let db = guard.as_mut().ok_or("Open your database first")?;
        db.import_file(Path::new(&path), |setup| {
            state
                .contest_for(setup)
                .is_ok_and(|def| def.has_field(ExchField::Number) && !def.has_field(ExchField::Serial))
        })?
    };
    {
        // The last log from before databases is now in it: stop offering it.
        let mut s = state.settings.guard();
        if s.last_log.as_deref() == Some(path.as_str()) {
            s.last_log = None;
            let _ = s.save(&state.settings_path);
        }
    }
    // It's backed up even if it isn't opened.
    state.mirror.forget();
    let path = state.database.guard().as_ref().map(|d| d.path().to_path_buf());
    if let Some(path) = path.filter(|_| state.mirror.is_on()) {
        state.send_adif(&path, true)?;
    }
    Ok(Imported { id, name, database: database_state_of(&state)? })
}

#[derive(Serialize)]
pub struct ImportedLog {
    id: i64,
    name: String,
    /// The contest the log was made for.
    contest: String,
    summary: ImportSummary,
}

#[derive(Serialize)]
pub struct ImportedAdif {
    id: i64,
    name: String,
    contest: String,
    summary: ImportSummary,
    database: DatabaseState,
}

/// Make a new log of the contest `records` are for, and add them. `call` and `zone` are the
/// station's callsign and CQ zone when the source says (an N1MM+ database does).
fn log_from_records(
    state: &AppState,
    bytes: &[u8],
    records: &[import::Record],
    call: Option<String>,
    zone: Option<String>,
    sent_exchange: Option<String>,
) -> CmdResult<ImportedLog> {
    let (defs, _) = state.load_contests();
    let def = import::find_contest(&defs, bytes, records).ok_or_else(|| {
        let named = records.iter().find_map(|r| r.get("CONTEST_ID")).map_or(String::new(), |c| format!(" It's for “{c}”."));
        format!("This isn't a log of a contest QSOXchange knows.{named} Make a log yourself and use Import ADIF.")
    })?;
    let start = import::start_of(def, records).ok_or("The contacts have no date and time")?;
    let mut station = state.settings.guard().station.clone();
    if let Some(call) = call.or_else(|| import::station_call(records)) {
        station.callsign = call;
    }
    if station.callsign.is_empty() {
        return Err("The file doesn't say whose log it is: enter your callsign in Settings first".into());
    }
    // A CQ WW zone isn't in an ADIF file; the country file's zone for your callsign is a good start.
    let sent_number = match def.number_rules {
        contest::def::NumberRules::CqZone | contest::def::NumberRules::Jidx => zone.unwrap_or_else(|| {
            state
                .cty
                .guard()
                .lookup(&station.callsign)
                .map(|c| c.cqz.to_string())
                .unwrap_or_default()
        }),
        // A YU or YT station's county, as N1MM keeps it in the sent exchange; empty for anyone else.
        contest::def::NumberRules::Yudx => sent_exchange
            .as_deref()
            .and_then(|s| s.split_whitespace().find_map(contest::rules::county))
            .unwrap_or_default(),
        // An island station's reference, as N1MM keeps it ("# OC001"); empty for a world station.
        contest::def::NumberRules::Iota => sent_exchange
            .as_deref()
            .and_then(|s| s.split_whitespace().find_map(contest::rules::iota_ref))
            .unwrap_or_default(),
        // The ITU zone the log sent (N1MM keeps it in the sent exchange), or else your callsign's, for IARU HF.
        contest::def::NumberRules::Iaru => sent_exchange
            .as_deref()
            .and_then(|s| s.split_whitespace().find(|w| w.parse::<u8>().is_ok_and(|z| (1..=90).contains(&z))))
            .map(str::to_string)
            .unwrap_or_else(|| state.cty.guard().lookup(&station.callsign).map(|c| c.ituz.to_string()).unwrap_or_default()),
        _ => String::new(),
    };
    let setup = LogSetup {
        contest_id: def.id.clone(),
        start,
        station,
        sent_number,
        serial_per_band: false,
        utc_offset_minutes: 0,
        location: String::new(),
        categories: Default::default(),
        bonus_bands: Default::default(),
        soapbox: String::new(),
        generic: Default::default(),
    };
    let name = format!("{} {}", def.name, start.format("%Y-%m-%d"));
    let contest = def.name.clone();
    let guard = state.database.guard();
    let db = guard.as_ref().ok_or("Open your database first")?;
    let id = db.create_log(&name, &setup)?;
    // The contacts go in before the new log is the open one, so nothing logged meanwhile
    // (from WSJT-X, say) lands in a half-imported log.
    let mut log = load_log(state, db, id)?;
    let (mut qsos, summary) = import::select(records, &log.def, &log.setup, &log.qsos, None, None);
    log.store.insert_all(&mut qsos)?;
    log.qsos.extend(qsos);
    log.qsos.sort_by_key(|q| (q.time, q.id));
    install_log(state, log)?;
    Ok(ImportedLog { id, name, contest, summary })
}

/// Make a new log from an ADIF file written by a contest logger such as N1MM+: the
/// contest, your callsign and the start are read from the file, and the contacts added.
#[tauri::command(async)]
pub fn log_import_adif(state: State<AppState>, path: String) -> CmdResult<ImportedAdif> {
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let records = import::parse(&bytes);
    if records.is_empty() {
        return Err("No contacts found: is this an ADIF (.adi) file?".into());
    }
    let done = log_from_records(&state, &bytes, &records, None, None, None)?;
    Ok(ImportedAdif {
        id: done.id,
        name: done.name,
        contest: done.contest,
        summary: done.summary,
        database: database_state_of(&state)?,
    })
}

#[derive(Serialize)]
pub struct ImportedN1mm {
    /// The logs made, one for each contest in the database that QSOXchange has.
    logs: Vec<ImportedLog>,
    /// Contests in the database that couldn't be imported, and why.
    skipped: Vec<String>,
    database: DatabaseState,
}

/// Make a log for each contest in an N1MM+ database (`.s3db`). The file is read from a copy
/// and left exactly as it was.
#[tauri::command(async)]
pub fn log_import_n1mm(state: State<AppState>, path: String) -> CmdResult<ImportedN1mm> {
    let contests = n1mm::read(Path::new(&path), &std::env::temp_dir())?;
    let mut logs = Vec::new();
    let mut skipped = Vec::new();
    for c in contests.into_iter().filter(|c| !c.records.is_empty()) {
        match log_from_records(&state, b"", &c.records, c.station_call.clone(), c.cq_zone.clone(), c.sent_exchange.clone()) {
            Ok(done) => logs.push(done),
            Err(e) => skipped.push(format!("{} ({} contacts): {e}", c.name, c.records.len())),
        }
    }
    if logs.is_empty() {
        return Err(match skipped.first() {
            Some(first) => format!("Nothing could be imported. {first}"),
            None => "That database has no contacts in it".into(),
        });
    }
    Ok(ImportedN1mm {
        logs,
        skipped,
        database: database_state_of(&state)?,
    })
}

/// A contact that can go into a QTC (WAE): one that hasn't been reported yet.
#[derive(Serialize, Debug, PartialEq)]
pub struct QtcCandidate {
    id: i64,
    /// When it was made, HHMM.
    time: String,
    call: String,
    /// The serial number the other station sent.
    serial: String,
    band: String,
}

/// What can be sent to one station as QTCs.
#[derive(Serialize, Debug, PartialEq)]
pub struct QtcOffer {
    /// The number the next series will have.
    series: u32,
    /// How many more QTCs this station can be sent.
    allowance: u32,
    eligible: Vec<QtcCandidate>,
}

/// The most QTCs one station can be sent, in all.
const QTC_LIMIT: u32 = 10;

/// The contacts that could be reported to `to`: counted ones that haven't been reported, and aren't
/// with `to` itself; and the number of the next series and how many more `to` may be sent.
fn qtc_offer_for(log: &mut OpenLog, cty: &Cty, to: &str) -> QtcOffer {
    log.evaluation(cty);
    let results = &log.eval.as_ref().unwrap().results;
    let note = |q: &Qso, k: &str| q.details.adif.get(k).cloned().unwrap_or_default();
    let (mut series, mut sent_to) = (0u32, 0u32);
    let mut reported = std::collections::HashSet::new();
    for q in log.qsos.iter().filter(|q| q.details.adif.get("APP_QSOX_QTC").is_some_and(|d| d == "S")) {
        // The series is "n/k": the n-th sent, with k QTCs in it.
        series = series.max(note(q, "APP_QSOX_QTC_SERIES").split('/').next().and_then(|n| n.parse().ok()).unwrap_or(0));
        if q.call == to {
            sent_to += 1;
        }
        reported.insert((note(q, "APP_QSOX_QTC_CALL"), note(q, "APP_QSOX_QTC_SERIAL"), note(q, "APP_QSOX_QTC_TIME")));
    }
    let eligible = log
        .qsos
        .iter()
        .zip(results)
        .filter(|(q, r)| engine::qtc_series(q).is_none() && !r.dupe && r.invalid.is_none() && q.call != to)
        .filter(|(q, _)| !reported.contains(&(q.call.clone(), q.rcvd_nr.clone(), q.time.format("%H%M").to_string())))
        .map(|(q, _)| QtcCandidate {
            id: q.id,
            time: q.time.format("%H%M").to_string(),
            call: q.call.clone(),
            serial: q.rcvd_nr.clone(),
            band: q.band.clone(),
        })
        .collect();
    QtcOffer {
        series: series + 1,
        allowance: QTC_LIMIT.saturating_sub(sent_to),
        eligible,
    }
}

/// The rows for a series of QTCs to `to`, one for each of the contacts `ids` (all of which must be on offer).
fn build_qtc_rows(
    offer: &QtcOffer,
    ids: &[i64],
    to: &str,
    band: &str,
    mode: &str,
    freq_khz: Option<f64>,
    now: DateTime<Utc>,
) -> Result<Vec<Qso>, String> {
    if ids.is_empty() {
        return Err("Choose the contacts to report".into());
    }
    if ids.len() as u32 > offer.allowance.min(QTC_LIMIT) {
        return Err(format!("{to} can be sent {} more QTCs", offer.allowance.min(QTC_LIMIT)));
    }
    let mut picked = Vec::new();
    for id in ids {
        let c = offer
            .eligible
            .iter()
            .find(|c| c.id == *id)
            .ok_or("One of those contacts can't be reported: it's been reported already, or is with that station")?;
        picked.push(c);
    }
    let series = format!("{}/{}", offer.series, picked.len());
    Ok(picked
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut q = Qso {
                id: 0,
                time: now + chrono::Duration::seconds(i as i64),
                call: to.to_string(),
                band: crate::bands::canonical(band),
                mode: mode.to_string(),
                freq_khz,
                sent_rst: String::new(),
                sent_nr: String::new(),
                sent_locator: String::new(),
                rcvd_rst: String::new(),
                rcvd_nr: String::new(),
                rcvd_locator: String::new(),
                operator: String::new(),
                sent_exch: String::new(),
                rcvd_exch: String::new(),
                details: Default::default(),
            };
            for (k, v) in [
                ("APP_QSOX_QTC", "S".to_string()),
                ("APP_QSOX_QTC_SERIES", series.clone()),
                ("APP_QSOX_QTC_INDEX", (i + 1).to_string()),
                ("APP_QSOX_QTC_TIME", c.time.clone()),
                ("APP_QSOX_QTC_CALL", c.call.clone()),
                ("APP_QSOX_QTC_SERIAL", c.serial.clone()),
            ] {
                q.details.adif.insert(k.into(), v);
            }
            q
        })
        .collect())
}

/// Say a QTC line (or the header, or "are you ready") over the radio, as the voice keyer plays a message: the
/// computer's own speech is made into a .wav, which is played through the keyer's output and key. An
/// option for those who send QTCs by voice; it needs the keyer set up as for the F-key messages.
#[tauri::command(async)]
pub fn qtc_speak(app: AppHandle, state: State<AppState>, text: String) -> CmdResult<()> {
    let spoken = crate::tts::speakable(&text);
    if spoken.is_empty() {
        return Err("Nothing to say".into());
    }
    let dir = std::env::temp_dir().join("qsoxchange-speech");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // The same words are made once.
    let name = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        spoken.hash(&mut h);
        format!("{:016x}.wav", h.finish())
    };
    let path = dir.join(name);
    if !path.exists() {
        crate::tts::synthesize(&spoken, &path)?;
    }
    let cfg = state.settings.guard().keyer.clone();
    state.keyer.play(app, state.rig.clone(), cfg, path);
    Ok(())
}

/// What QTCs could be sent to `to`, a station worked in a contest with QTC traffic (WAE).
#[tauri::command(async)]
pub fn qtc_offer(state: State<AppState>, to: String) -> CmdResult<QtcOffer> {
    qtc_offer_inner(&state, to)
}

pub fn qtc_offer_inner(state: &AppState, to: String) -> CmdResult<QtcOffer> {
    let to = callsign::normalize(&to);
    with_log(state, |log| {
        if log.def.scoring.qtc_points <= 0.0 {
            return Err("This contest has no QTCs".into());
        }
        Ok(qtc_offer_for(log, &state.cty.guard(), &to))
    })
}

/// Record a series of QTCs sent to `to`: one row for each contact reported, as N1MM keeps them. Each
/// scores its points. Returns the rows and the new score.
#[tauri::command(async)]
pub fn qtc_send(
    state: State<AppState>,
    to: String,
    ids: Vec<i64>,
    band: String,
    mode: String,
    freq_khz: Option<f64>,
) -> CmdResult<Changed> {
    let change = qtc_send_inner(&state, to, ids, band, mode, freq_khz)?;
    shared::announce_changed(&state, None, &shared::host_name(&state), &change);
    Ok(change)
}

pub fn qtc_send_inner(
    state: &AppState,
    to: String,
    ids: Vec<i64>,
    band: String,
    mode: String,
    freq_khz: Option<f64>,
) -> CmdResult<Changed> {
    let to = callsign::normalize(&to);
    with_log(state, |log| {
        if log.def.scoring.qtc_points <= 0.0 {
            return Err("This contest has no QTCs".into());
        }
        let cty = state.cty.guard();
        let offer = qtc_offer_for(log, &cty, &to);
        let mut rows = build_qtc_rows(&offer, &ids, &to, &band, &mode, freq_khz, Utc::now())?;
        let before = scored_by_id(log, &cty);
        log.store.insert_all(&mut rows)?;
        log.qsos.extend(rows);
        log.qsos.sort_by_key(|q| (q.time, q.id));
        log.changed();
        let (rows, score) = scored_changes(log, &cty, &before, None);
        Ok(Changed::Rows { rows, removed: None, score: Some(score) })
    })
}

/// The page asks about closing with a contact not logged: `[call]`.
pub const CONFIRM_CLOSE_EVENT: &str = "confirm-close";

/// The call typed on the entry line and not yet logged (none when the line is empty), from the page.
#[tauri::command]
pub fn set_unlogged(state: State<AppState>, call: Option<String>) {
    *state.unlogged.guard() = call.filter(|c| !c.trim().is_empty());
}

/// Closing without logging it was agreed to: quit.
#[tauri::command]
pub fn quit_now(app: AppHandle, state: State<AppState>) {
    state.quitting.store(true, std::sync::atomic::Ordering::Relaxed);
    app.exit(0);
}

/// Whether closing should wait to ask about a contact typed but not logged; if so, the page is asked.
pub fn hold_for_unlogged(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if state.quitting.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let Some(call) = state.unlogged.guard().clone() else {
        return false;
    };
    let _ = app.emit_to("main", CONFIRM_CLOSE_EVENT, call);
    if let Some(main) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    true
}

/// The log the system asked QSOXchange to open, if any, once.
#[tauri::command]
pub fn take_pending_open(state: State<AppState>) -> Option<String> {
    state.pending_open.guard().take()
}

#[tauri::command]
pub fn close_log(state: State<AppState>) {
    *state.log.guard() = None;
    shared::announce_reload(&state);
}

#[tauri::command(async)]
pub fn get_log(state: State<AppState>) -> Option<LogView> {
    get_log_inner(&state)
}

pub fn get_log_inner(state: &AppState) -> Option<LogView> {
    state.log.guard().as_mut().map(|l| view(l, &state.cty.guard()))
}

#[tauri::command(async)]
pub fn update_setup(state: State<AppState>, setup: LogSetup) -> CmdResult<LogView> {
    let def = state.contest_for(&setup)?;
    with_log(&state, |log| {
        log.store.save_setup(&setup)?;
        log.setup = setup;
        log.def = def;
        log.changed();
        let v = view(log, &state.cty.guard());
        shared::announce_reload(&state);
        Ok(v)
    })
}

// Off the window's main thread: it runs as you type or click, so a slow one mustn't freeze the screen.
#[tauri::command(async)]
pub fn check_qso(state: State<AppState>, input: QsoInput) -> CmdResult<CheckResult> {
    check_qso_inner(&state, input)
}

/// What a spotted station would be worth in this contest, by its rules: a dupe, a new multiplier, or a contact that
/// counts. For the band spectrum's contest view, like N1MM+'s band map.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SpotStatus {
    dupe: bool,
    /// The contest wouldn't count it at all (a band it doesn't use, a station that can't be worked).
    invalid: bool,
    new_mult: bool,
    /// The multiplier it counts toward, when a spot is enough to tell (a country, a prefix, a zone already received).
    mult: String,
    points: f64,
}

/// Each spotted station judged as the entry line judges a call typed in, in one go. In a general log, nothing.
#[tauri::command(async)]
pub fn spot_status(state: State<AppState>, spots: Vec<QsoInput>) -> CmdResult<Vec<SpotStatus>> {
    spot_status_inner(&state, spots)
}

pub fn spot_status_inner(state: &AppState, spots: Vec<QsoInput>) -> CmdResult<Vec<SpotStatus>> {
    with_log(state, |log| {
        if log.def.general {
            return Ok(vec![SpotStatus::default(); spots.len()]);
        }
        let cty = state.cty.guard();
        Ok(spots
            .iter()
            .map(|input| {
                // Spots come with an everyday mode (SSB, FT8), contests count in Cabrillo's (PH, DG); a spot whose
                // mode can't be told is taken to be in the contest's own.
                let mode = if input.mode.is_empty() {
                    log.def.modes.first().cloned().unwrap_or_default()
                } else {
                    crate::modes::contest(&input.mode).to_string()
                };
                let input = &QsoInput { mode, ..input.clone() };
                let mut draft = draft_qso(log, input);
                // As the entry line does: the exchange and grid last received from this station, where the spot has
                // none, so a zone or state already known counts toward its multiplier.
                if draft.rcvd_exch.is_empty()
                    && let Some(q) = log.qsos.iter().rev().find(|q| q.call == draft.call && !q.rcvd_exch.is_empty())
                {
                    draft.rcvd_exch = q.rcvd_exch.clone();
                }
                if draft.rcvd_locator.is_empty()
                    && let Some(q) = log.qsos.iter().rev().find(|q| q.call == draft.call && !q.rcvd_locator.is_empty())
                {
                    draft.rcvd_locator = q.rcvd_locator.clone();
                }
                let r = engine::check(&log.def, &log.setup, &log.qsos, &draft, &cty);
                SpotStatus {
                    dupe: r.dupe,
                    invalid: r.invalid.is_some(),
                    new_mult: r.new_mult && !r.mult.is_empty(),
                    mult: r.mult,
                    points: r.points,
                }
            })
            .collect())
    })
}

pub fn check_qso_inner(state: &AppState, input: QsoInput) -> CmdResult<CheckResult> {
    let mut checked = with_log(state, |log| {
        let mut draft = draft_qso(log, &input);
        let call = draft.call.clone();
        let known_locator = log
            .qsos
            .iter()
            .rev()
            .find(|q| q.call == call && !q.rcvd_locator.is_empty())
            .map(|q| q.rcvd_locator.clone());
        if draft.rcvd_locator.is_empty()
            && let Some(loc) = &known_locator
        {
            draft.rcvd_locator = loc.clone();
        }
        let known_exch = log
            .qsos
            .iter()
            .rev()
            .find(|q| q.call == call && !q.rcvd_exch.is_empty())
            .map(|q| q.rcvd_exch.clone());
        if draft.rcvd_exch.is_empty()
            && let Some(x) = &known_exch
        {
            draft.rcvd_exch = x.clone();
        }
        let known_name = log
            .qsos
            .iter()
            .rev()
            .find(|q| q.call == call && !q.details.name.is_empty())
            .map(|q| q.details.name.clone());
        let cty = state.cty.guard();
        let (result, results, dx) = if log.def.general {
            // Nothing to score: skip evaluating what could be a very long log.
            let dx = (!call.is_empty()).then(|| dx_check(log, &cty, &draft)).flatten();
            // A park or summit log is general, but it has dupes and warnings, said as the call is typed (as
            // they are when it's logged).
            let result = if log.def.is_activation() {
                engine::check(&log.def, &log.setup, &log.qsos, &draft, &cty)
            } else {
                QsoResult::default()
            };
            (result, vec![QsoResult::default(); log.qsos.len()], dx)
        } else {
            let result = engine::check(&log.def, &log.setup, &log.qsos, &draft, &cty);
            // The log's own scoring is kept from the last change.
            (result, log.evaluation(&cty).results.clone(), None)
        };
        let previous = log
            .qsos
            .iter()
            .zip(results)
            // A QTC sent to this station isn't an earlier contact with it.
            .filter(|(q, _)| !call.is_empty() && q.call == call && engine::qtc_series(q).is_none())
            .map(|(qso, result)| QsoRow {
                from_device: log.logged_on(qso),
                country: log.def.general.then(|| country_of(&cty, qso)).flatten(),
                confirmed: confirmed(qso),
                clublog_sent: clublog::was_sent(qso),
                qrz_sent: crate::qrz::was_sent(qso),
                qrz_confirmed: crate::confirm::qrz_confirmed(qso),
                qtc: qtc_view(qso),
                places: places(qso),
                eqsl_ag: crate::eqsl::is_ag(qso),
                qso: qso.clone(),
                result,
                new_dxcc: false,
            })
            .collect();
        let place = (!call.is_empty())
            .then(|| cty.lookup(&call))
            .flatten()
            .and_then(|c| cty.coords(c.dxcc).map(|(lat, lon)| Place { country: c.country, lat, lon }));
        Ok(CheckResult {
            result,
            sent_nr: draft.sent_nr,
            known_locator,
            known_exch,
            known_name,
            dx,
            place,
            previous,
            elsewhere: Vec::new(),
            call_note: None,
        })
    })?;
    // Not in this log: the name from any other log in the database, so regulars are named offline (out of reach
    // of QRZ.com in a park). Looked up after the log is let go, and only for a full-looking call.
    let call = callsign::normalize(&input.call);
    let open_log = state.log.guard().as_ref().map(|l| l.log_id);
    if let (Some(open_log), true) = (open_log, call.len() >= 3 && checked.dx.is_some()) {
        if let Some(db) = state.database.guard().as_ref() {
            checked.elsewhere = slots_of(db.call_history(&call, open_log).unwrap_or_default());
        }
    }
    if checked.known_name.is_none() && call.len() >= 3 && checked.dx.is_some() {
        if let Some(db) = state.database.guard().as_ref() {
            checked.known_name = db.known_name(&call).ok().flatten();
        }
    }
    if callsign::is_plausible(&call) {
        if let Some(db) = state.database.guard().as_ref() {
            checked.call_note = db.call_note(&call).ok().flatten();
        }
    }
    Ok(checked)
}

#[tauri::command(async)]
pub fn log_qso(app: AppHandle, state: State<AppState>, input: QsoInput) -> CmdResult<Logged> {
    // The operator picked at the entry line (a multi-operator log), if any.
    let operator = Some(input.operator.trim().to_ascii_uppercase()).filter(|o| !o.is_empty());
    let logged = log_qso_inner(&state, Some(&app), input, operator.as_deref(), true)?;
    shared::announce_logged(&state, None, &operator.unwrap_or_else(|| shared::host_name(&state)), &logged);
    Ok(logged)
}

/// Log a contact. `operator` is who made it, when someone other than the host did; `local` is whether it was
/// made at this computer's own radio, which is what spots it on the radio.
/// Whether this computer is a field logger (paired with a main logger, over the network or by file): its contacts go
/// home in a hand-off, and the main logger uploads them, so nothing is uploaded from here as it's logged (#14).
fn sends_home(state: &AppState) -> bool {
    state.database.guard().as_ref().is_some_and(|db| crate::handoff::paired_with(db).ok().flatten().is_some())
}

pub fn log_qso_inner(
    state: &AppState,
    app: Option<&AppHandle>,
    input: QsoInput,
    operator: Option<&str>,
    local: bool,
) -> CmdResult<Logged> {
    // Before the log: never the database and the log at once.
    let field_computer = sends_home(state);
    with_log(state, |log| {
        if !callsign::is_plausible(&input.call) {
            return Err(format!("'{}' is not a valid callsign", input.call.trim()));
        }
        if input.band.is_empty() || input.mode.is_empty() {
            return Err("Choose a band and mode".into());
        }
        for (which, rst) in [("RST sent", &input.sent_rst), ("RST rcvd", &input.rcvd_rst)] {
            if let Some(why) = modes::check_report(&input.mode, rst) {
                return Err(format!("{which} {why}"));
            }
        }
        let mut q = draft_qso(log, &input);
        if let Some(op) = operator {
            q.operator = op.to_ascii_uppercase();
        }
        if log.def.general {
            q.details.dxcc = state.cty.guard().lookup(&q.call).map(|c| c.dxcc);
        }
        log.store.insert(&mut q)?;
        // A park or summit activation is usually out of reach of the internet: nothing is sent as it's logged.
        // Upload new contacts sends them all from home (each online log knows which it has). Nor from a field
        // computer, in any log: the main logger uploads what it's sent, once, so it isn't uploaded from both.
        let app = app.filter(|_| !log.def.is_activation() && !field_computer);
        let clublog = state.settings.guard().clublog.clone();
        // Without an API key Club Log refuses every contact: don't try (Settings says why).
        if clublog.realtime && clublog.ready() && app.is_some() {
            let app = app.cloned().unwrap();
            let text = adif::render(&log.def, &log.setup, std::slice::from_ref(&q), &state.cty.guard(), VERSION);
            let record = text.split_once("<EOH>").map_or(text.as_str(), |(_, r)| r).trim().to_string();
            let call = q.call.clone();
            let (log_id, id) = (log.log_id, q.id);
            tauri::async_runtime::spawn(async move {
                let said = clublog::send_qso(&clublog, &record).await;
                crate::netlog::note("clublog", said.is_ok(), match &said {
                    Ok(()) => "Sending to Club Log as you log: working".to_string(),
                    Err(e) => format!("{call} not sent to Club Log: {e}"),
                });
                match said {
                    Ok(()) => {
                        let state = app.state::<AppState>();
                        if mark_clublog_sent(&state, log_id, &[id]).is_ok() {
                            let _ = app.emit(CLUBLOG_SENT_EVENT, vec![id]);
                        }
                    }
                    Err(e) => {
                        let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("{call} not sent to Club Log: {e}"));
                    }
                }
            });
        }
        let (qrz, lotw, eqsl) = {
            let s = state.settings.guard();
            (s.qrz.clone(), s.lotw.clone(), s.eqsl.clone())
        };
        let is_qtc = q.details.adif.contains_key("APP_QSOX_QTC_SERIES");
        let eqsl_now = eqsl.realtime && eqsl.ready();
        if let Some(app) = app.filter(|_| !is_qtc && (qrz.realtime || lotw.realtime || eqsl_now)) {
            let text = adif::render(&log.def, &log.setup, std::slice::from_ref(&q), &state.cty.guard(), VERSION);
            let (log_id, id, call) = (log.log_id, q.id, q.call.clone());
            if qrz.realtime && !qrz.logbook_key.trim().is_empty() {
                let record = text.split_once("<EOH>").map_or(text.as_str(), |(_, r)| r).trim().to_string();
                send_qrz_now(app.clone(), qrz.logbook_key.clone(), record, log_id, id, call.clone());
            }
            if eqsl_now {
                let mut for_eqsl = q.clone();
                set_qth_nickname(&mut for_eqsl, &eqsl);
                let one = adif::render(&log.def, &log.setup, std::slice::from_ref(&for_eqsl), &state.cty.guard(), VERSION);
                send_eqsl_now(app.clone(), eqsl, one, log_id, id, call.clone());
            }
            if lotw.realtime {
                send_lotw_now(app.clone(), lotw, text, log_id, id, call);
            }
        }
        let rig = state.settings.guard().rig.clone();
        if local
            && rig.spots
            && !input.run
            && let Some(khz) = q.freq_khz
        {
            let hz = (khz * 1000.0).round() as u64;
            let text = format!("worked {} {}", q.band, q.time.format("%H%MZ"));
            let mode = tci::spot_mode(modes::contest(&q.mode), hz);
            match rig.kind {
                RigKind::Tci => state.rig.send(tci::spot(&q.call, mode, hz, &text)),
                RigKind::Flex => state.rig.send(flex::spot(&q.call, &mode.to_ascii_uppercase(), hz, &text)),
                _ => {}
            }
        }
        let cty = state.cty.guard();
        // A general log's other rows only change if this contact goes before
        // them (a time entered by hand), which can move a country's NEW badge.
        let newest = log.qsos.last().is_none_or(|last| (last.time, last.id) < (q.time, q.id));
        // A park or summit log is general, but it has dupes and warnings (a station worked again on the band and
        // mode that day, a mistyped park or summit): its new row has to be checked like a contest's.
        let checked = !log.def.general || log.def.is_activation();
        if !checked && newest {
            let country = country_of(&cty, &q);
            let new_dxcc = country
                .as_ref()
                .is_some_and(|c| !log.qsos.iter().any(|p| dxcc_of(&cty, p) == Some(c.dxcc)));
            log.qsos.push(q.clone());
            log.changed();
            return Ok(Logged::Row {
                row: Box::new(QsoRow {
                    from_device: log.logged_on(&q),
                    confirmed: confirmed(&q),
                    clublog_sent: clublog::was_sent(&q),
                    qrz_sent: crate::qrz::was_sent(&q),
                    qrz_confirmed: crate::confirm::qrz_confirmed(&q),
                    qtc: qtc_view(&q),
                    places: places(&q),
                    eqsl_ag: crate::eqsl::is_ag(&q),
                    qso: q,
                    result: QsoResult::default(),
                    country,
                    new_dxcc,
                }),
            });
        }
        if checked && newest {
            // A contest (or activation) contact: only it and what its scoring touched go back, not the whole log.
            let before = scored_by_id(log, &cty);
            log.qsos.push(q);
            log.changed();
            let (rows, score) = scored_changes(log, &cty, &before, None);
            return Ok(Logged::Delta { rows, score });
        }
        log.qsos.push(q);
        log.qsos.sort_by_key(|q| (q.time, q.id));
        log.changed();
        Ok(Logged::View { view: Box::new(view(log, &cty)) })
    })
}

#[tauri::command(async)]
pub fn update_qso(state: State<AppState>, qso: Qso, was: Option<Qso>, places: Option<PlaceEdit>, country: Option<u32>) -> CmdResult<Changed> {
    let change = update_qso_inner(&state, qso, was, places, country)?;
    shared::announce_changed(&state, None, &shared::host_name(&state), &change);
    Ok(change)
}

/// Save an edited contact. `was` is the contact as the edit began: a QSL status the edit
/// left as it was keeps what's stored now, which an upload or a fetch of confirmations
/// may have changed while the edit was open.
/// `country`: a country chosen by hand in the edit window (its DXCC number; 0, the call's own), sent only if changed.
pub fn update_qso_inner(state: &AppState, qso: Qso, was: Option<Qso>, places: Option<PlaceEdit>, country: Option<u32>) -> CmdResult<Changed> {
    with_log(state, |log| {
        let mut qso = qso;
        qso.call = callsign::normalize(&qso.call);
        qso.rcvd_locator = geo::normalize_locator(&qso.rcvd_locator);
        qso.sent_locator = geo::normalize_locator(&qso.sent_locator);
        qso.rcvd_exch = exch_code(&log.def, &qso.rcvd_exch);
        qso.sent_exch = exch_code(&log.def, &qso.sent_exch);
        log.not_theirs(&[qso.id])?;
        let stored = log.qsos.iter().find(|q| q.id == qso.id).ok_or("QSO not found")?;
        // Only reports being changed are checked: imported ones may be anything.
        for (which, new, old) in [
            ("RST sent", &qso.sent_rst, &stored.sent_rst),
            ("RST rcvd", &qso.rcvd_rst, &stored.rcvd_rst),
        ] {
            if new != old
                && let Some(why) = modes::check_report(&qso.mode, new)
            {
                return Err(format!("{which} {why}"));
            }
        }
        let old_call = stored.call.clone();
        // The UI isn't sent these, so keep what's stored.
        qso.details.adif = stored.details.adif.clone();
        qso.details.dxcc = stored.details.dxcc;
        if let Some(p) = &places {
            set_places(&mut qso.details.adif, p)?;
        }
        if let Some(was) = &was {
            qso.details.keep_untouched_qsl(&was.details, &stored.details);
        }
        if old_call != qso.call {
            // A new call may be in another country: forget the old one's.
            for k in ["DXCC", "COUNTRY", "CONT", "CQZ", "ITUZ"] {
                qso.details.adif.remove(k);
            }
            qso.details.dxcc = if log.def.general {
                state.cty.guard().lookup(&qso.call).map(|c| c.dxcc)
            } else {
                None
            };
        }
        // A country chosen by hand (HRD said Australia for A35TV, #54), after the call's: it's what was meant.
        if let Some(n) = country {
            set_country(&mut qso.details, n, &state.cty.guard(), &qso.call)?;
        }
        // A new time can move the contact, so only an edit in place sends just rows.
        let moved = stored.time != qso.time;
        log.store.update(&qso)?;
        let cty = state.cty.guard();
        let before = first_of_country(log, &cty);
        let scored_before = (!log.def.general && !moved).then(|| scored_by_id(log, &cty));
        let id = qso.id;
        let slot = log
            .qsos
            .iter_mut()
            .find(|q| q.id == qso.id)
            .ok_or("QSO not found")?;
        *slot = qso;
        log.qsos.sort_by_key(|q| (q.time, q.id));
        log.changed();
        if log.def.general && !moved {
            return Ok(changed_rows(log, &cty, &before, Some(id), None));
        }
        if let Some(scored_before) = scored_before {
            let (rows, score) = scored_changes(log, &cty, &scored_before, Some(id));
            return Ok(Changed::Rows { rows, removed: None, score: Some(score) });
        }
        Ok(Changed::View {
            view: Box::new(view(log, &cty)),
        })
    })
}

/// The rows of a general log that an edit or delete changed: `edited`, and any
/// whose NEW badge came or went.
fn changed_rows(
    log: &OpenLog,
    cty: &Cty,
    before: &std::collections::HashSet<i64>,
    edited: Option<i64>,
    removed: Option<i64>,
) -> Changed {
    let after = first_of_country(log, cty);
    let rows = log
        .qsos
        .iter()
        .filter(|q| Some(q.id) == edited || before.contains(&q.id) != after.contains(&q.id))
        .map(|q| {
            let mut row = general_row(cty, q, after.contains(&q.id));
            row.from_device = log.logged_on(q);
            row
        })
        .collect();
    Changed::Rows { rows, removed, score: None }
}

/// A contest log's scoring of each contact, by id, to see afterwards which changed.
fn scored_by_id(log: &mut OpenLog, cty: &Cty) -> std::collections::HashMap<i64, QsoResult> {
    log.evaluation(cty);
    let eval = log.eval.as_ref().unwrap();
    log.qsos.iter().zip(&eval.results).map(|(q, r)| (q.id, r.clone())).collect()
}

/// The contacts of a contest log whose scoring changed since `before` (or that are new, or
/// the `edited` one), with the log's new score: all the UI needs, not the whole log.
fn scored_changes(
    log: &mut OpenLog,
    cty: &Cty,
    before: &std::collections::HashMap<i64, QsoResult>,
    edited: Option<i64>,
) -> (Vec<QsoRow>, Score) {
    // A park or summit log is general, and comes this way for its dupes: its rows have their countries.
    let firsts = if log.def.general { first_of_country(log, cty) } else { Default::default() };
    log.evaluation(cty);
    let eval = log.eval.as_ref().unwrap();
    let rows = log
        .qsos
        .iter()
        .zip(&eval.results)
        .filter(|(q, r)| Some(q.id) == edited || before.get(&q.id) != Some(*r))
        .map(|(q, r)| QsoRow {
            from_device: log.logged_on(q),
            confirmed: confirmed(q),
            clublog_sent: clublog::was_sent(q),
            qrz_sent: crate::qrz::was_sent(q),
            qrz_confirmed: crate::confirm::qrz_confirmed(q),
            qtc: qtc_view(q),
            places: places(q),
            eqsl_ag: crate::eqsl::is_ag(q),
            qso: q.clone(),
            result: r.clone(),
            country: log.def.general.then(|| country_of(cty, q)).flatten(),
            new_dxcc: firsts.contains(&q.id),
        })
        .collect();
    (rows, eval.score.clone())
}

/// Delete several contacts at once. Contacts after them can change (a dupe that's no longer one, a
/// multiplier that moves), so the whole log comes back, scored again.
#[tauri::command(async)]
pub fn delete_qsos(state: State<AppState>, ids: Vec<i64>) -> CmdResult<Changed> {
    let change = delete_qsos_inner(&state, ids)?;
    shared::announce_changed(&state, None, &shared::host_name(&state), &change);
    Ok(change)
}

pub fn delete_qsos_inner(state: &AppState, ids: Vec<i64>) -> CmdResult<Changed> {
    with_log(state, |log| {
        if ids.is_empty() {
            return Err("Nothing is selected".into());
        }
        log.not_theirs(&ids)?;
        log.store.delete_many(&ids)?;
        let gone: std::collections::HashSet<i64> = ids.into_iter().collect();
        log.qsos.retain(|q| !gone.contains(&q.id));
        log.changed();
        Ok(Changed::View {
            view: Box::new(view(log, &state.cty.guard())),
        })
    })
}

#[tauri::command(async)]
pub fn delete_qso(state: State<AppState>, id: i64) -> CmdResult<Changed> {
    let change = delete_qso_inner(&state, id)?;
    shared::announce_changed(&state, None, &shared::host_name(&state), &change);
    Ok(change)
}

pub fn delete_qso_inner(state: &AppState, id: i64) -> CmdResult<Changed> {
    with_log(state, |log| {
        log.not_theirs(&[id])?;
        log.store.delete(id)?;
        let cty = state.cty.guard();
        let before = first_of_country(log, &cty);
        let scored_before = (!log.def.general).then(|| scored_by_id(log, &cty));
        log.qsos.retain(|q| q.id != id);
        log.changed();
        if log.def.general {
            return Ok(changed_rows(log, &cty, &before, None, Some(id)));
        }
        // A contest log is scored again: other contacts' dupes and multipliers can change,
        // and those rows come back with the new score.
        let (rows, score) = scored_changes(log, &cty, &scored_before.unwrap_or_default(), None);
        Ok(Changed::Rows { rows, removed: Some(id), score: Some(score) })
    })
}

#[tauri::command(async)]
pub fn cabrillo_text(state: State<AppState>) -> CmdResult<String> {
    with_log(&state, |log| {
        if log.def.general {
            return Err("General logs have no contest entry to export".into());
        }
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &state.cty.guard());
        Ok(cabrillo::render(&log.def, &log.setup, &log.qsos, &eval.score, VERSION))
    })
}

/// What's happened to the connections lately (cluster, RBN, PSK Reporter, chat), oldest first.
#[tauri::command]
pub fn connection_log() -> Vec<crate::netlog::Entry> {
    crate::netlog::entries()
}

/// A report for the developers: the version and system, the database and log, every
/// connection's state, the connection log, QSOXchange's recent messages and last crash, and
/// the settings less every password, key and token.
fn diagnostics_text(app: &AppHandle, state: &AppState) -> String {
    use std::fmt::Write as _;
    let json = |v: &dyn erased::Json| v.json();
    let mut out = String::new();
    let line = |out: &mut String, k: &str, v: &dyn std::fmt::Display| {
        let _ = writeln!(out, "{k:<16}{v}");
    };
    let _ = writeln!(out, "QSOXchange diagnostics report");
    let _ = writeln!(
        out,
        "Your passwords, keys and tokens, and your name, street address, city, postcode and email, are left out.\nYour callsign, grid square, state, country and server names are in it.\n"
    );
    line(&mut out, "Made", &Utc::now().format("%Y-%m-%d %H:%M:%SZ"));
    line(&mut out, "Version", &VERSION);
    line(&mut out, "System", &crate::diag::system());
    line(&mut out, "Settings folder", &state.config_dir.display());

    let _ = writeln!(out, "\n== Database and log ==");
    match state.database.guard().as_ref() {
        Some(db) => {
            let size = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
            line(&mut out, "Database", &format!("{} ({:.1} MB)", db.path().display(), size as f64 / 1e6));
            match db.logs() {
                Ok(logs) => line(&mut out, "Logs in it", &logs.len()),
                Err(e) => line(&mut out, "Logs in it", &format!("can't read: {e}")),
            }
        }
        None => line(&mut out, "Database", &"none open"),
    }
    match state.log.guard().as_ref() {
        Some(log) => line(
            &mut out,
            "Open log",
            &format!("\"{}\" ({}, {} contacts)", log.name, log.def.name, log.qsos.len()),
        ),
        None => line(&mut out, "Open log", &"none"),
    }
    let errors = state.contest_errors.guard().clone();
    if !errors.is_empty() {
        line(&mut out, "Contest files", &format!("{} with errors", errors.len()));
        for e in errors {
            let _ = writeln!(out, "    {e}");
        }
    }

    let _ = writeln!(out, "\n== Connections ==");
    let settings = state.settings.guard().clone();
    line(&mut out, "Radio", &format!("{:?}: {}", settings.rig.kind, json(&state.rig.status())));
    line(&mut out, "Rotator", &format!("{:?}: {}", settings.rotator.kind, json(&state.rotator.status())));
    line(&mut out, "Antenna", &format!("{:?}: {}", settings.antenna.kind, json(&state.antenna.status())));
    line(&mut out, "WSJT-X", &json(&state.wsjtx.status()));
    line(&mut out, "DX cluster", &json(&state.cluster.status()));
    line(&mut out, "RBN / PSK", &json(&state.heard.status()));
    let resources = app.path().resource_dir().ok();
    for tool in ["rigctld", "rotctld"] {
        let found = hamlib::find_tool(tool, resources.as_deref());
        line(&mut out, tool, &found.map_or("not found".to_string(), |p| p.display().to_string()));
    }
    line(
        &mut out,
        "TQSL",
        &crate::lotw::find_tqsl(&settings.lotw.tqsl_path).map_or("not found".to_string(), |p| p.display().to_string()),
    );
    line(&mut out, "Country file", &format!("{} prefixes", state.cty.guard().len()));
    line(&mut out, "Super check", &format!("{} calls", state.scp.guard().len()));

    let _ = writeln!(out, "\n== Other devices (hand-offs; keys left out) ==");
    let _ = writeln!(out, "{}", crate::handoff_net::report(state).trim_end());

    let _ = writeln!(out, "\n== Connection log (newest last) ==");
    let entries = crate::netlog::entries();
    if entries.is_empty() {
        let _ = writeln!(out, "(empty)");
    }
    for e in entries.iter().rev().take(150).rev() {
        let _ = writeln!(out, "{}  {:<8} {}  {}", e.time.format("%Y-%m-%d %H:%M:%SZ"), e.service, if e.ok { "ok  " } else { "FAIL" }, e.text);
    }

    let _ = writeln!(out, "\n== Last crashes ==");
    let crashes = crate::diag::tail(&state.config_dir.join(crate::diag::CRASH_FILE), 4 * 1024);
    let _ = writeln!(out, "{}", crashes.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "(none recorded)".into()).trim_end());

    let _ = writeln!(out, "\n== QSOXchange's recent messages ==");
    let messages = crate::diag::tail(&state.config_dir.join(crate::diag::LOG_FILE), 48 * 1024);
    let _ = writeln!(out, "{}", messages.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "(none)".into()).trim_end());

    let _ = writeln!(out, "\n== Settings (passwords, keys and tokens left out) ==");
    let mut value = serde_json::to_value(&settings).unwrap_or_default();
    // Every secret, and the hand-off keys, kept out of the rest too: a service's error can quote what it was sent.
    let mut secrets = Vec::new();
    crate::diag::secrets(&value, &mut secrets);
    secrets.extend(crate::handoff_net::secrets(state));
    // Who and where you are, beyond the callsign and grid: left out too, here and wherever it turns up on its own.
    let mut personal = Vec::new();
    crate::diag::personal(&mut value, &mut personal);
    crate::diag::redact(&mut value);
    let _ = writeln!(out, "{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    // The computer's own user name, in the folders above, as ~.
    let out = match dirs_home() {
        Some(home) if home.len() > 3 => out.replace(&home, "~"),
        _ => out,
    };
    crate::diag::scrub(&out, &secrets, &personal)
}

/// The user's home folder, as written in paths ("C:\Users\ana", "/home/ana").
fn dirs_home() -> Option<String> {
    std::env::var("USERPROFILE").ok().or_else(|| std::env::var("HOME").ok()).filter(|h| !h.trim().is_empty())
}

/// Anything that serializes, as one line of JSON, for the report.
mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap_or_default()
        }
    }
}

/// The diagnostics report, to copy and send to the developers.
#[tauri::command(async)]
pub fn diagnostics(app: AppHandle, state: State<AppState>) -> String {
    diagnostics_text(&app, &state)
}

/// A few lines about this QSOXchange for a new GitHub issue (version, system, radio, open log): short enough to go in
/// the issue's link, with the whole diagnostics report pasted in after.
#[tauri::command]
pub fn issue_context(state: State<AppState>) -> Vec<(String, String)> {
    let rig = state.settings.guard().rig.clone();
    let named: Vec<&str> =
        [rig.icom_model.as_str(), rig.usb_name.as_str(), rig.ble_name.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    let radio = if named.is_empty() { format!("{:?}", rig.kind) } else { format!("{:?} ({})", rig.kind, named.join(", ")) };
    let log = state.log.guard().as_ref().map_or("none".to_string(), |l| format!("{}, {} contacts", l.def.name, l.qsos.len()));
    vec![
        ("Version".into(), VERSION.to_string()),
        ("System".into(), crate::diag::system()),
        ("Radio".into(), radio),
        ("Open log".into(), log),
    ]
}

/// Save the diagnostics report as a text file at `path`, chosen in a save window.
#[tauri::command(async)]
pub fn diagnostics_save(app: AppHandle, state: State<AppState>, path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !path.is_absolute() || path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("txt")) {
        return Err("Save the report as a .txt file".into());
    }
    if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(format!("{} isn't an ordinary file", path.display()));
    }
    std::fs::write(&path, diagnostics_text(&app, &state)).map_err(|e| format!("{}: {e}", path.display()))
}

/// The diagnostics report to another app (email, Drive, a browser for a GitHub issue): on a phone or tablet, where
/// there's no folder to save it in. Written to the cache's share folder, as the log's files are.
#[tauri::command(async)]
pub fn diagnostics_share(app: AppHandle, state: State<AppState>) -> CmdResult<()> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("QSOXchange diagnostics {}.txt", chrono::Local::now().format("%Y-%m-%d %H%M")));
    std::fs::write(&path, diagnostics_text(&app, &state)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(crate::share::share(&app, &[path], "QSOXchange diagnostics report")?)
}

/// Note what happened to a connection the page makes itself (the chat).
#[tauri::command]
pub fn connection_log_note(service: String, ok: bool, text: String) -> CmdResult<()> {
    if service != "chat" {
        return Err(format!("Not a connection the page makes: {service}"));
    }
    crate::netlog::note(&service, ok, text);
    Ok(())
}

/// What the Cabrillo check finds in the open log: errors to fix before sending it, and
/// warnings worth a look.
#[tauri::command(async)]
pub fn cabrillo_check(state: State<AppState>) -> CmdResult<Vec<cabrillo::Finding>> {
    with_log(&state, |log| {
        if log.def.general {
            return Err("General logs have no contest entry to export".into());
        }
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &state.cty.guard());
        Ok(cabrillo::check(&log.def, &log.setup, &log.qsos, &eval.results))
    })
}

#[tauri::command(async)]
pub fn export_cabrillo(state: State<AppState>, path: String) -> CmdResult<()> {
    let text = cabrillo_text(state)?;
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))
}

/// Where the station is, from a USB or Bluetooth GPS: its position, grid locator and port. None when no GPS is
/// plugged in or it has no fix yet.
#[derive(Serialize)]
pub struct GpsFix {
    latitude: f64,
    longitude: f64,
    locator: String,
    port: String,
}

#[tauri::command]
pub async fn gps_fix() -> Option<GpsFix> {
    let fix = tauri::async_runtime::spawn_blocking(|| crate::gps::read_fix(std::time::Duration::from_secs(3))).await.ok()??;
    Some(GpsFix { locator: crate::geo::locator_from(fix.latitude, fix.longitude, 6)?, latitude: fix.latitude, longitude: fix.longitude, port: fix.port })
}

/// This computer's own position, from its location service (Location Services on a Mac). Elsewhere it says None,
/// and the page asks the web view instead.
#[tauri::command]
pub async fn device_location(app: tauri::AppHandle) -> crate::here::Here {
    crate::here::here(&app, std::time::Duration::from_secs(15)).await
}

/// The 6-character grid locator of a position (from the device's location service, or a park's listed position).
#[tauri::command]
pub fn locator_of(latitude: f64, longitude: f64) -> Option<String> {
    crate::geo::locator_from(latitude, longitude, 6)
}

/// What's known about each park reference without going online (looked up before, or in POTA's list): one for
/// each, None where nothing is.
#[tauri::command(async)]
pub fn park_lookup(state: State<AppState>, references: Vec<String>) -> Vec<Option<crate::parks::ParkInfo>> {
    state.parks.lookup(&references)
}

/// One reference looked up online: what was found, or why not.
#[derive(Serialize)]
pub struct ParkPrepared {
    reference: String,
    info: Option<crate::parks::ParkInfo>,
    error: Option<String>,
}

/// Look the references up online and keep them, with their maps, for the field.
#[tauri::command]
pub async fn park_prepare(state: State<'_, AppState>, references: Vec<String>) -> CmdResult<Vec<ParkPrepared>> {
    let results = state.parks.prepare(&references, &qrz_agent()).await;
    Ok(references
        .into_iter()
        .zip(results)
        .map(|(reference, r)| match r {
            Ok(info) => ParkPrepared { reference, info: Some(info), error: None },
            Err(e) => ParkPrepared { reference, info: None, error: Some(e) },
        })
        .collect())
}

/// Spot yourself for each reference: a POTA park to POTA, a WWFF reference to ParksnPeaks. One sentence for each.
#[tauri::command]
pub async fn park_spot(state: State<'_, AppState>, spots: Vec<crate::parks::SelfSpot>) -> CmdResult<Vec<String>> {
    let (pnp, cluster) = {
        let s = state.settings.guard();
        (s.pnp.clone(), s.cluster.clone())
    };
    let mut out = Vec::new();
    for s in &spots {
        out.push(match crate::parks::spot(s, &pnp).await {
            Ok(said) => said,
            Err(e) => format!("✗ {e}"),
        });
    }
    // Yourself, in a park log, with Spot me on the DX cluster chosen: once more there, every park in the comment.
    // Never from a contest log (a contest's spotting rules), nor for another activator (the spot box sends those).
    let in_park_log = state.log.guard().as_ref().is_some_and(|l| l.def.is_pota());
    if cluster.self_spot_parks && in_park_log && let Some((freq, call, comment)) = cluster_self_spot(&spots) {
        out.push(match state.cluster.spot(freq, &call, &comment) {
            Ok(line) => format!("Spotted on the DX cluster: {line}"),
            Err(e) => format!("✗ DX cluster: {e}"),
        });
    }
    Ok(out)
}

/// The DX cluster spot for spotting yourself at `spots`' parks: the frequency, your call, and the comment hunters filter
/// on, the program and every park first ("POTA AU-1961 VKFF-0195 cq"), 30 characters at most as clusters take them.
/// None for another activator's spot, or none at all.
fn cluster_self_spot(spots: &[crate::parks::SelfSpot]) -> Option<(f64, String, String)> {
    let first = spots.first().filter(|s| s.spotter.trim().is_empty())?;
    let program = match crate::contest::rules::park_program(&first.reference) {
        "AUSPARKS" => "AUSParks",
        "SIOTA" => "SiOTA",
        p => p,
    };
    let refs: Vec<&str> = spots.iter().map(|s| s.reference.as_str()).collect();
    let text: String = format!("{program} {} {}", refs.join(" "), first.comment.trim())
        .chars()
        .filter(|c| !c.is_control())
        .take(30)
        .collect();
    Some((first.freq_khz, first.activator.trim().to_ascii_uppercase(), text.trim().to_string()))
}

/// The references that can be spotted from here now (their service can be reached), to offer it. Posts nothing.
#[tauri::command]
pub async fn park_spottable(state: State<'_, AppState>, references: Vec<String>) -> CmdResult<Vec<String>> {
    let pnp = state.settings.guard().pnp.clone();
    Ok(crate::parks::spottable(&references, &pnp).await)
}

/// The activators on the air now: POTA's spots and ParksnPeaks', newest first.
#[tauri::command]
pub async fn park_spots() -> CmdResult<Vec<crate::parks::ParkSpot>> {
    Ok(crate::parks::activator_spots().await?)
}

/// The spots of your own activation (`call` at `references`), newest first: who's heard you, and where.
#[tauri::command]
pub async fn my_spots(call: String, references: Vec<String>) -> CmdResult<Vec<crate::parks::ParkSpot>> {
    Ok(crate::parks::spots_of(&call, &references).await?)
}

/// Lightning detected within `radius_km` of a position in the last 15 minutes (switched off until Blitzortung agrees).
#[tauri::command]
pub async fn lightning_near(latitude: f64, longitude: f64, radius_km: f64) -> CmdResult<Option<crate::strikes::Near>> {
    crate::strikes::near(latitude, longitude, radius_km).await
}

/// The station's smart plugs as they are now (Settings › Weather alerts › Test).
#[tauri::command]
pub async fn protect_plug_read(plug: crate::protect::PlugConfig) -> CmdResult<Vec<crate::protect::plug::Plug>> {
    Ok(crate::protect::plug::read(&plug).await?)
}

/// The station's power switched on or off at its smart plugs: when a storm comes, and after.
#[tauri::command]
pub async fn protect_plug_switch(plug: crate::protect::PlugConfig, on: bool) -> CmdResult<String> {
    Ok(crate::protect::plug::switch(&plug, on).await?)
}

/// The Antenna Genius's antennas and radio ports (Settings › Weather alerts › Read antennas).
#[tauri::command]
pub async fn protect_genius_read(genius: crate::protect::GeniusConfig) -> CmdResult<crate::protect::genius::Reading> {
    Ok(crate::protect::genius::read(&genius.address).await?)
}

/// The UltimaRF antenna selector's status (Settings › Weather alerts › Read status).
#[tauri::command]
pub async fn protect_ultima_read(genius: crate::protect::GeniusConfig) -> CmdResult<crate::protect::ultima::Status> {
    Ok(crate::protect::ultima::read(&genius.address).await?)
}

/// The radios' antennas disconnected at the antenna switch (an Antenna Genius or an UltimaRF) when a storm comes, or put back as they were after.
#[tauri::command]
pub async fn protect_genius_switch(state: State<'_, AppState>, genius: crate::protect::GeniusConfig, disconnect: bool) -> CmdResult<String> {
    let ports = genius.ports();
    // How the radios were before, kept beside the settings, so Reconnect works after QSOXchange has been closed.
    let memory = state.settings_path.with_file_name("antenna-genius-before.json");
    if genius.kind == crate::protect::SwitchKind::Ultima {
        let memory = state.settings_path.with_file_name("ultimarf-before.json");
        return Ok(if disconnect {
            crate::protect::ultima::disconnect(&genius.address, genius.storm_port, &memory).await?
        } else {
            crate::protect::ultima::reconnect(&genius.address, &memory).await?
        });
    }
    Ok(if disconnect {
        crate::protect::genius::disconnect(&genius.address, &ports, genius.antenna, &memory).await?
    } else {
        crate::protect::genius::reconnect(&genius.address, &ports, &memory).await?
    })
}

/// The storm watch at a position: a thunderstorm, or a gust of `gust_kmh` or more, in the next `hours`.
#[tauri::command]
pub async fn weather_watch(latitude: f64, longitude: f64, hours: u32, gust_kmh: f64) -> CmdResult<crate::weather::Watch> {
    crate::weather::watch(latitude, longitude, hours, gust_kmh).await
}

/// The weather at a position, in a line: now, and the next six hours' rain and storms.
#[tauri::command]
pub async fn weather_at(latitude: f64, longitude: f64) -> CmdResult<String> {
    Ok(crate::weather::at(latitude, longitude).await?)
}

/// The map kept for a park, if there is one.
#[tauri::command(async)]
pub fn park_map(state: State<AppState>, reference: String) -> Option<crate::parks::ParkMap> {
    state.parks.map(&reference)
}

/// The map around a position (a silo, a summit, where you are), its tiles fetched first if there's internet.
#[tauri::command]
pub async fn map_at(state: State<'_, AppState>, latitude: f64, longitude: f64) -> CmdResult<Option<crate::parks::ParkMap>> {
    Ok(state.parks.map_at(latitude, longitude, &qrz_agent()).await)
}

/// The map of the area around a position, wider than a park's, for the parks near you in a new park log.
#[tauri::command]
pub async fn area_map(state: State<'_, AppState>, latitude: f64, longitude: f64) -> CmdResult<Option<crate::parks::ParkMap>> {
    Ok(state.parks.map_at_zoom(latitude, longitude, crate::parks::AREA_ZOOM, &qrz_agent()).await)
}

/// A park near a position, and how far its listed position is.
#[derive(Serialize)]
pub struct NearPark {
    #[serde(flatten)]
    info: crate::parks::ParkInfo,
    km: f64,
}

/// The parks nearest a position (within 25 km, closest first, at most 4 from each program), from the park lists
/// kept on this computer: nothing goes online.
#[tauri::command(async)]
pub fn parks_near(state: State<AppState>, latitude: f64, longitude: f64) -> Vec<NearPark> {
    state.parks.near(latitude, longitude, 25.0, 4).into_iter().map(|(info, km)| NearPark { info, km }).collect()
}

/// The AUSParks list: how many parks, and when a newer one was loaded (none: the one built in).
#[tauri::command(async)]
pub fn ausparks_status(state: State<AppState>) -> crate::parks::ListStatus {
    state.parks.ausparks_status()
}

/// Load a newer AUSParks list from a file: the CSV from Download CSV at ausparks.com/parks.php.
#[tauri::command(async)]
pub fn ausparks_load(state: State<AppState>, path: String) -> CmdResult<crate::parks::ListStatus> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    state.parks.install_ausparks(&text)
}

/// The contacts made from a park across every log here: AUSParks' 10 for an activation can build up over visits.
/// Each station once per band, mode and UTC day.
#[tauri::command(async)]
pub fn park_contacts_total(state: State<AppState>, reference: String) -> CmdResult<usize> {
    let Some(r) = contest::rules::park_ref(&reference) else { return Ok(0) };
    match state.database.guard().as_ref() {
        Some(db) => db.park_contacts(&r),
        None => Ok(0),
    }
}

/// For each reference, whether the park list that would hold it is kept on this computer.
#[tauri::command(async)]
pub fn parks_checkable(state: State<AppState>, references: Vec<String>) -> Vec<bool> {
    references.iter().map(|r| state.parks.can_check(r)).collect()
}

#[tauri::command(async)]
pub fn pota_list_status(state: State<AppState>) -> crate::parks::ListStatus {
    state.parks.list_status()
}

/// Download POTA's list of parks (about 10 MB), VKFF's (from ParksnPeaks, about 2.5 MB) and AUSParks' (under 1 MB), so
/// parks are named, and two-fers matched, offline.
#[tauri::command]
pub async fn pota_list_download(state: State<'_, AppState>) -> CmdResult<crate::parks::ListStatus> {
    async fn get(url: &str, what: &str) -> CmdResult<String> {
        let fail = |e: reqwest::Error| crate::http::describe(what, e);
        crate::http::client()
            .get(url)
            .header(reqwest::header::USER_AGENT, qrz_agent())
            .timeout(std::time::Duration::from_secs(180))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(fail)?
            .text()
            .await
            .map_err(fail)
    }
    let (pota, vkff, aus, silos, zlota) = tokio::join!(
        get(crate::parks::POTA_LIST_URL, "The POTA park list"),
        get(crate::parks::VKFF_LIST_URL, "The VKFF park list"),
        get(crate::parks::AUSPARKS_LIST_URL, "The AUSParks park list"),
        get(crate::parks::SIOTA_LIST_URL, "The SiOTA silo list"),
        get(crate::parks::ZLOTA_LIST_URL, "ZLOTA's list of places")
    );
    state.parks.install_list(&pota?)?;
    state.parks.install_vkff(&vkff?)?;
    state.parks.install_ausparks(&aus?)?;
    // The silos are a bonus: without them (ParksnPeaks down) the parks are still kept, and they're fetched next time.
    if let Err(e) = silos.and_then(|t| state.parks.install_siota(&t)) {
        eprintln!("SiOTA silos: {e}");
    }
    // ZLOTA's too (ontheair.nz).
    if let Err(e) = zlota.and_then(|t| state.parks.install_zlota(&t)) {
        eprintln!("ZLOTA places: {e}");
    }
    Ok(state.parks.list_status())
}

/// SOTA's summit list kept here: how many summits, and when it was fetched.
#[tauri::command(async)]
pub fn summits_status(state: State<AppState>) -> crate::summits::SummitsStatus {
    state.summits.status()
}

/// Fetch SOTA's summit list (about 25 MB) and keep it, for the summits near you in the field.
#[tauri::command]
pub async fn summits_download(state: State<'_, AppState>) -> CmdResult<crate::summits::SummitsStatus> {
    if !crate::summits::SUMMITS_ALLOWED {
        return Err("SOTA's summit list isn't fetched until SOTA has approved QSOXchange: type your summit's reference".into());
    }
    let fail = |e: reqwest::Error| crate::http::describe("SOTA's summit list", e);
    let text = crate::http::client()
        .get(crate::summits::SUMMITS_URL)
        .header(reqwest::header::USER_AGENT, qrz_agent())
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .text()
        .await
        .map_err(fail)?;
    state.summits.install(&text)
}

/// A summit near you, and how far it is.
#[derive(Serialize)]
pub struct SummitNear {
    #[serde(flatten)]
    summit: crate::summits::Summit,
    km: f64,
}

/// The summits nearest a position (within 30 km), closest first.
#[tauri::command(async)]
pub fn summits_near(state: State<AppState>, latitude: f64, longitude: f64) -> Vec<SummitNear> {
    if !crate::summits::SUMMITS_ALLOWED {
        return Vec::new();
    }
    state.summits.near(latitude, longitude, 30.0, 10).into_iter().map(|(summit, km)| SummitNear { summit, km }).collect()
}

/// A summit by its reference, from the list kept here.
#[tauri::command(async)]
pub fn summit_lookup(state: State<AppState>, reference: String) -> Option<crate::summits::Summit> {
    if !crate::summits::SUMMITS_ALLOWED {
        return None;
    }
    state.summits.lookup(&reference)
}

/// The same park in the other program (a POTA park's VKFF reference, or the other way), for a two-fer.
#[tauri::command(async)]
pub fn park_twins(state: State<AppState>, reference: String) -> Vec<crate::parks::ParkInfo> {
    state.parks.twins(&reference)
}

/// A POTA upload file written: its name, park, day and how many contacts.
#[derive(Serialize)]
pub struct PotaWritten {
    name: String,
    /// "POTA" or "WWFF".
    program: &'static str,
    park: String,
    day: String,
    contacts: usize,
}

/// Write the files POTA takes, one for each park and UTC day, into `folder`.
#[tauri::command(async)]
pub fn export_pota(state: State<AppState>, folder: String) -> CmdResult<Vec<PotaWritten>> {
    let files = with_log(&state, |log| {
        if !log.def.is_pota() {
            return Err("This isn't a POTA log: make one with the POTA activation log type".into());
        }
        let cty = state.cty.guard();
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &cty);
        Ok(crate::export::pota::files(&log.def, &log.setup, &log.qsos, &eval.results, &cty, VERSION))
    })?;
    if files.is_empty() {
        return Err("No contacts from a park to put in a file: is your park set in the log setup?".into());
    }
    let dir = std::path::Path::new(&folder);
    files
        .into_iter()
        .map(|f| {
            let path = dir.join(&f.name);
            std::fs::write(&path, &f.text).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(PotaWritten { name: f.name, program: f.program, park: f.park, day: f.day, contacts: f.contacts })
        })
        .collect()
}

/// Upload the open log's POTA files (one for each park and UTC day) to pota.app: one sentence for each. Switched off
/// until POTA approves (see pota_upload.rs).
#[tauri::command]
pub async fn pota_upload(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    let files = with_log(&state, |log| {
        if !log.def.is_pota() {
            return Err("This isn't a POTA log: make one with the POTA activation log type".into());
        }
        let cty = state.cty.guard();
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &cty);
        Ok(crate::export::pota::files(&log.def, &log.setup, &log.qsos, &eval.results, &cty, VERSION)
            .into_iter()
            .filter(|f| f.program == "POTA")
            .map(|f| (f.name, f.text))
            .collect::<Vec<_>>())
    })?;
    let pota = state.settings.guard().pota.clone();
    crate::pota_upload::upload(&pota, files).await
}

/// Sign in to pota.app with `pota` (the settings being edited), to check them.
#[tauri::command]
pub async fn pota_test(pota: crate::pota_upload::PotaConfig) -> CmdResult<String> {
    crate::pota_upload::test(&pota).await
}

/// What became of the uploads to pota.app, newest first.
#[tauri::command]
pub async fn pota_jobs(state: State<'_, AppState>) -> CmdResult<Vec<crate::pota_upload::PotaJob>> {
    let pota = state.settings.guard().pota.clone();
    crate::pota_upload::jobs(&pota).await
}

fn in_range(t: DateTime<Utc>, from: Option<DateTime<Utc>>, to: Option<DateTime<Utc>>) -> bool {
    from.is_none_or(|f| t >= f) && to.is_none_or(|x| t <= x)
}

/// Export contacts from `from` to `to` (inclusive; either may be open), returning how many.
#[tauri::command(async)]
pub fn export_adif(
    state: State<AppState>,
    path: String,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
) -> CmdResult<usize> {
    let (text, n) = with_log(&state, |log| {
        let qsos: Vec<Qso> = log.qsos.iter().filter(|q| in_range(q.time, from, to)).cloned().collect();
        let cty = state.cty.guard();
        Ok((adif::render(&log.def, &log.setup, &qsos, &cty, VERSION), qsos.len()))
    })?;
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
    Ok(n)
}

/// The open log's files, to upload or keep: a park activation's upload files (one for each park and UTC day, for POTA
/// and WWFF), and the whole log as ADIF (for a summit, AUSParks, or your own logbook). Names and contents.
pub(crate) fn files_to_share(state: &AppState) -> CmdResult<(String, Vec<(String, String)>)> {
    with_log(state, |log| {
        if log.qsos.is_empty() {
            return Err("No contacts to share yet".into());
        }
        let cty = state.cty.guard();
        let mut files = Vec::new();
        if log.def.is_pota() {
            let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &cty);
            files.extend(
                crate::export::pota::files(&log.def, &log.setup, &log.qsos, &eval.results, &cty, VERSION)
                    .into_iter()
                    .map(|f| (f.name, f.text)),
            );
        }
        let all = adif::render(&log.def, &log.setup, &log.qsos, &cty, VERSION);
        files.push((format!("{}.adi", crate::share::file_stem(&log.name)), all));
        Ok((log.name.clone(), files))
    })
}

/// Hand the open log's files (see `files_to_share`) to another app: Android's share sheet. Returns their names.
#[tauri::command(async)]
pub fn share_log(app: AppHandle, state: State<AppState>) -> CmdResult<Vec<String>> {
    let (name, files) = files_to_share(&state)?;
    // A folder of their own in the cache (which Android lets other apps be given), emptied of the last ones first.
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths = Vec::new();
    for (file, text) in &files {
        let path = dir.join(file);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        paths.push(path);
    }
    crate::share::share(&app, &paths, &format!("QSOXchange log: {name}"))?;
    Ok(files.into_iter().map(|(f, _)| f).collect())
}

/// Forget the IC-705: the radio is stopped and its link dropped, to be found and chosen afresh.
/// Settings clears the radio chosen.
#[tauri::command]
pub async fn ble_forget(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    state.rig.stop(&app);
    crate::rig::icom_forget(&app).await;
    Ok(())
}

/// The IC-705's CI-V traffic kept (last messages each way, in hex), for when something won't work.
#[tauri::command]
pub fn rig_traffic() -> Vec<String> {
    crate::rig::icom_traffic()
}

/// The Icom radios nearby over Bluetooth (and those paired before), for choosing the IC-705 (the Android app).
#[tauri::command]
pub async fn ble_scan(app: AppHandle) -> CmdResult<Vec<crate::rig::ble::Device>> {
    crate::rig::ble::scan(&app).await
}

/// The USB serial devices plugged into the phone, for choosing an Icom on USB (the Android app).
#[tauri::command]
pub async fn usb_list(app: AppHandle) -> CmdResult<Vec<crate::rig::usb::Device>> {
    Ok(crate::rig::usb::list(&app).await?)
}

/// The phone's own font size, as a scale (1 standard): the app's text follows it. 1 on a computer.
#[tauri::command(async)]
pub fn font_scale(app: AppHandle) -> f64 {
    crate::device::font_scale(&app)
}

/// Keep the screen on through an activation (a phone or tablet; nothing on a computer).
#[tauri::command(async)]
pub fn keep_awake(app: AppHandle, on: bool) -> CmdResult<()> {
    crate::device::keep_awake(&app, on)
}

/// This computer's part in logging on other devices: its own ID, the desktop it hands contacts to (if it's a remote),
/// and the devices paired with it (if it's the desktop).
#[derive(Serialize)]
pub struct DeviceStatus {
    this_id: String,
    paired_with: Option<PairedWithView>,
    devices: Vec<crate::handoff::PairedDevice>,
    /// Set when pairing as a field logger just gave this computer its own DX cluster name (KQ4WLR-1).
    #[serde(skip_serializing_if = "Option::is_none")]
    cluster_login: Option<String>,
}

#[derive(Serialize)]
pub struct PairedWithView {
    device_name: String,
    desktop_name: String,
    paired: String,
    /// The main logger's address, if it was paired over the network: empty if paired with a file.
    address: String,
}

fn device_status_of(db: &Database) -> CmdResult<DeviceStatus> {
    Ok(DeviceStatus {
        this_id: db.origin().to_string(),
        paired_with: crate::handoff::paired_with(db)?.map(|p| PairedWithView {
            device_name: p.device_name,
            desktop_name: p.desktop_name,
            paired: p.paired,
            address: p.address,
        }),
        devices: crate::handoff::paired_devices(db)?,
        cluster_login: None,
    })
}

/// The DX cluster name a field logger takes when it pairs, if it still logs in as the station callsign: the
/// callsign with -1, so it and the main logger aren't one login knocking each other off the cluster. None if it
/// already has a name of its own.
fn field_cluster_name(settings: &Settings) -> Option<String> {
    let station = settings.station.callsign.trim();
    let own = settings.cluster.callsign.trim();
    (!station.is_empty() && (own.is_empty() || own.eq_ignore_ascii_case(station)))
        .then(|| format!("{}-1", station.to_ascii_uppercase()))
}

/// On a field logger that just paired: give it its own DX cluster name, and log in with it if the cluster is on.
fn use_field_cluster_name(app: &AppHandle, state: &AppState) -> CmdResult<Option<String>> {
    let (config, login) = {
        let mut s = state.settings.guard();
        let Some(login) = field_cluster_name(&s) else { return Ok(None) };
        s.cluster.callsign = login.clone();
        s.save(&state.settings_path)?;
        (s.cluster.clone(), login)
    };
    if config.enabled {
        state.heard.start(app.clone(), &config, &login);
        state.cluster.start(app.clone(), config, login.clone());
    }
    Ok(Some(login))
}

fn with_database<T>(state: &AppState, f: impl FnOnce(&mut Database) -> CmdResult<T>) -> CmdResult<T> {
    let mut guard = state.database.guard();
    f(guard.as_mut().ok_or("Open your database first")?)
}

#[tauri::command]
pub fn device_status(state: State<AppState>) -> CmdResult<DeviceStatus> {
    with_database(&state, |db| device_status_of(db))
}

/// The file a pairing starts with, written on the device to be paired (the remote) and opened on the desktop.
#[derive(Serialize, Deserialize)]
struct PairingFile {
    qsoxchange_pairing: u32,
    id: String,
    name: String,
    public_key: String,
}

/// On a remote: make this device's key and write the pairing file for the desktop. Pairing again makes a new key, so
/// the desktop must take the new file too.
#[tauri::command]
pub fn device_pairing_file(
    app: AppHandle,
    state: State<AppState>,
    path: String,
    device_name: String,
) -> CmdResult<DeviceStatus> {
    let mut status = with_database(&state, |db| {
        let name = device_name.trim();
        if name.is_empty() {
            return Err("Give this device a name, such as Field laptop".into());
        }
        let (key, public_key) = crate::handoff::new_key()?;
        let file = PairingFile { qsoxchange_pairing: 1, id: db.origin().into(), name: name.into(), public_key };
        std::fs::write(&path, serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{path}: {e}"))?;
        crate::handoff::set_paired_with(
            db,
            &crate::handoff::PairedWith {
                desktop_id: String::new(),
                desktop_name: String::new(),
                device_name: name.into(),
                key,
                address: String::new(),
                desktop_key: String::new(),
                paired: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            },
        )?;
        device_status_of(db)
    })?;
    status.cluster_login = use_field_cluster_name(&app, &state)?;
    Ok(status)
}

/// A place for a file named `name` in the cache's share folder (emptied of the last ones first): on a phone, where a
/// file to hand to another app (a pairing file, a hand-off) is written before the share sheet takes it.
#[tauri::command(async)]
pub fn share_path(app: AppHandle, name: String) -> CmdResult<String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Only the name: nothing outside the folder.
    let name: String = name.chars().filter(|c| !matches!(c, '/' | '\\' | ':')).collect();
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() {
        return Err("No file name".into());
    }
    Ok(dir.join(name).display().to_string())
}

/// Hand files in the cache's share folder to another app (email, Drive, Nearby Share): a phone's share sheet. Files
/// anywhere else aren't, as only that folder is shared.
#[tauri::command(async)]
pub fn share_files(app: AppHandle, paths: Vec<String>, title: String) -> CmdResult<()> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    if paths.is_empty() || !paths.iter().all(|p| p.parent() == Some(dir.as_path()) && p.is_file()) {
        return Err("Only a file just written to share can be shared".into());
    }
    Ok(crate::share::share(&app, &paths, &title)?)
}

/// A file written to share (by share_path), saved into the phone's Downloads/QSOXchange: where it went.
#[tauri::command(async)]
pub fn save_to_downloads(app: AppHandle, path: String, name: String, mime: String) -> CmdResult<String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    if PathBuf::from(&path).parent() != Some(dir.as_path()) {
        return Err("Only a file just written to share can be saved to Downloads".into());
    }
    Ok(crate::share::save_to_downloads(&app, &path, &name, &mime)?)
}

/// The newest release's version, from the same latest.json the desktop's updater reads: for a phone, which has no
/// updater (a new version is a new APK).
#[tauri::command]
pub async fn latest_version() -> CmdResult<String> {
    const URL: &str = "https://github.com/ezypezy22/qsoxchange/releases/latest/download/latest.json";
    let r = shared_http().get(URL).send().await.map_err(|e| crate::http::describe("GitHub", e))?;
    if !r.status().is_success() {
        return Err(format!("GitHub answered {} for the newest release", r.status().as_u16()));
    }
    let v: serde_json::Value = r.json().await.map_err(|e| crate::http::describe("GitHub", e))?;
    v["version"]
        .as_str()
        .map(|s| s.trim_start_matches('v').to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The newest release doesn't say its version".into())
}

/// QSOXchange behind the other apps, as Home does: a phone's Back with nothing open to close.
#[tauri::command]
pub fn app_to_back(app: AppHandle) -> CmdResult<()> {
    crate::device::to_back(&app)
}

/// A file written to share (by share_path), saved where the user chooses in the phone's Save as window: where it went,
/// or None if they closed it without saving.
#[tauri::command(async)]
pub fn save_as(app: AppHandle, path: String, name: String, mime: String) -> CmdResult<Option<String>> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
    if PathBuf::from(&path).parent() != Some(dir.as_path()) {
        return Err("Only a file just written to share can be saved".into());
    }
    crate::share::save_as(&app, &path, &name, &mime)
}

/// A file chosen in a phone's open window, copied where it can be read: its path (as it is, on a computer).
#[tauri::command(async)]
pub fn copy_in(app: AppHandle, uri: String) -> CmdResult<String> {
    Ok(crate::share::copy_in(&app, &uri)?)
}

/// On the desktop: pair the device whose pairing file this is.
#[tauri::command]
pub fn device_pair_from_file(state: State<AppState>, path: String) -> CmdResult<DeviceStatus> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let file: PairingFile =
        serde_json::from_str(&text).map_err(|_| "That isn't a QSOXchange pairing file".to_string())?;
    if file.qsoxchange_pairing != 1 {
        return Err("That pairing file is from a newer QSOXchange: update this one first".into());
    }
    with_database(&state, |db| {
        crate::handoff::pair_device(db, &file.id, &file.name, &file.public_key)?;
        device_status_of(db)
    })
}

#[tauri::command]
pub fn device_unpair(state: State<AppState>, id: String) -> CmdResult<DeviceStatus> {
    with_database(&state, |db| {
        crate::handoff::unpair_device(db, &id)?;
        device_status_of(db)
    })
}

/// On a remote: the open log's contacts as a signed hand-off file for the desktop; returns how many.
#[tauri::command]
pub fn handoff_write(state: State<AppState>, path: String) -> CmdResult<usize> {
    // The log first, then the database: never both at once.
    let (log_id, name, def, setup, qsos) =
        with_log(&state, |log| Ok((log.log_id, log.name.clone(), log.def.clone(), log.setup.clone(), log.qsos.clone())))?;
    let text = with_database(&state, |db| {
        crate::handoff::write(db, log_id, &name, &def, &setup, &qsos, &state.cty.guard(), VERSION)
    })?;
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
    // Only this device's own contacts went in (another field logger's go home from that one).
    let qsos: Vec<Qso> = with_database(&state, |db| Ok(qsos.iter().filter(|q| crate::field_share::own(db.origin(), q)).cloned().collect()))?;
    let _ = with_database(&state, |db| {
        let other = crate::handoff::paired_with(db)?.map(|p| p.desktop_name).unwrap_or_default();
        crate::handoff::record(
            db,
            crate::handoff::HistoryEntry { sent: true, other, log_name: name.clone(), contacts: Some(qsos.len() as i64), ..Default::default() },
        );
        Ok(())
    });
    Ok(qsos.len())
}

/// On a field logger: the open log's contacts as a signed share for another field logger in the field (#47), so it
/// counts them for the activation and its dupe checks. Returns how many.
#[tauri::command]
pub fn field_share_write(state: State<AppState>, path: String) -> CmdResult<usize> {
    let (name, def, setup, qsos) = with_log(&state, |log| Ok((log.name.clone(), log.def.clone(), log.setup.clone(), log.qsos.clone())))?;
    if qsos.is_empty() {
        return Err("No contacts to share yet".into());
    }
    let text = with_database(&state, |db| crate::field_share::write(db, &name, &def, &setup, &qsos, &state.cty.guard(), VERSION))?;
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
    Ok(qsos.len())
}

/// Another field logger's contacts, checked: from whom, for which activation, and the logs here it could go into.
#[derive(Serialize)]
pub struct FieldSharePreview {
    #[serde(flatten)]
    incoming: crate::field_share::Incoming,
    contacts: usize,
}

#[tauri::command]
pub fn field_share_inspect(state: State<AppState>, path: String) -> CmdResult<FieldSharePreview> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    with_database(&state, |db| {
        let incoming = crate::field_share::inspect(db, &text)?;
        Ok(FieldSharePreview { incoming, contacts: import::parse(text.as_bytes()).len() })
    })
}

/// On a field logger: take another field logger's contacts into `into` (a log here), or the log for the same
/// activation, or a new one; and the open log's view, if they went into it. Nothing is uploaded from here.
#[tauri::command]
pub fn field_share_receive(state: State<AppState>, path: String, into: Option<i64>) -> CmdResult<HandoffResult> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let defs = state.contests.guard().clone();
    let received = with_database(&state, |db| {
        let (received, _) = crate::field_share::receive(db, &text, into, |id| defs.iter().find(|d| d.id == id).cloned())?;
        crate::netlog::note(
            "handoff",
            true,
            format!("Took another field logger's contacts: {} new, {} already here", received.added, received.repeats),
        );
        Ok(received)
    })?;
    let mut guard = state.log.guard();
    let view = match guard.as_mut().filter(|log| log.log_id == received.log_id) {
        Some(log) if received.added > 0 => {
            log.qsos = log.store.qsos()?;
            log.changed();
            Some(view(log, &state.cty.guard()))
        }
        _ => None,
    };
    Ok(HandoffResult { received, view })
}

/// On a field logger: send the open log to the main logger it's paired with, over the network.
#[tauri::command]
pub async fn handoff_send(app: AppHandle, state: State<'_, AppState>) -> CmdResult<crate::handoff_net::Sent> {
    crate::device::local_network_async(&app).await?;
    let (log_id, name, def, setup, qsos) =
        with_log(&state, |log| Ok((log.log_id, log.name.clone(), log.def.clone(), log.setup.clone(), log.qsos.clone())))?;
    let (text, paired, device_id) = with_database(&state, |db| {
        let paired = crate::handoff::paired_with(db)?.ok_or("This computer isn't paired with a main logger")?;
        let text = crate::handoff::write(db, log_id, &name, &def, &setup, &qsos, &state.cty.guard(), VERSION)?;
        Ok((text, paired, db.origin().to_string()))
    })?;
    let other = paired.desktop_name.clone();
    let sent = crate::handoff_net::send_handoff(&state, &paired, &device_id, text).await;
    if sent.is_ok() {
        // While it's there: the lists too, without holding up the answer.
        let a = app.clone();
        tauri::async_runtime::spawn(async move { share_lists(&a).await });
    }
    crate::netlog::note("handoff", sent.is_ok(), match &sent {
        Ok(s) => format!("Sent \"{name}\" to \"{other}\": {} new, {} already there", s.added, s.repeats),
        Err(e) => format!("Sending \"{name}\" to \"{other}\" at {} failed: {e}", paired.address),
    });
    let _ = with_database(&state, |db| {
        let entry = crate::handoff::HistoryEntry {
            sent: true,
            network: true,
            other,
            log_name: name.clone(),
            contacts: Some(qsos.len() as i64),
            added: sent.as_ref().ok().map(|s| s.added as i64),
            repeats: sent.as_ref().ok().map(|s| s.repeats as i64),
            problem: sent.as_ref().err().cloned().unwrap_or_default(),
            ..Default::default()
        };
        crate::handoff::record(db, entry);
        Ok(())
    });
    sent
}

/// On the main logger: whether it's listening for field loggers, its name, port and addresses.
#[tauri::command]
pub fn handoff_listen_status(state: State<AppState>) -> CmdResult<crate::handoff_net::ListenStatus> {
    Ok(crate::handoff_net::listen_status(&state))
}

/// On the main logger: start or stop listening for field loggers, and its name and port (remembered with the database).
#[tauri::command]
pub fn handoff_set_listening(
    app: AppHandle,
    on: bool,
    name: Option<String>,
    port: Option<u16>,
) -> CmdResult<crate::handoff_net::ListenStatus> {
    crate::handoff_net::set_listening(&app, on, name, port)
}

/// On the main logger: the person's answer to a field logger asking to pair.
#[tauri::command]
pub fn handoff_pair_answer(id: u64, accept: bool) {
    crate::handoff_net::answer(id, accept)
}

/// On a field logger: the main loggers listening on the home network.
#[tauri::command]
pub async fn handoff_find(app: AppHandle) -> CmdResult<Vec<crate::handoff_net::Found>> {
    crate::device::local_network_async(&app).await?;
    crate::handoff_net::find().await
}

/// On a field logger: ask the main logger at `address` to pair; returns the code to compare.
#[tauri::command]
pub async fn handoff_pair_start(
    app: AppHandle,
    state: State<'_, AppState>,
    address: String,
    device_name: String,
) -> CmdResult<crate::handoff_net::PairCode> {
    crate::device::local_network_async(&app).await?;
    crate::handoff_net::pair_start(&state, &address, &device_name).await
}

/// The hand-offs sent and received on this computer, newest first.
#[tauri::command]
pub fn handoff_history(state: State<AppState>) -> CmdResult<Vec<crate::handoff::HistoryEntry>> {
    with_database(&state, |db| crate::handoff::history(db, 500))
}

/// On a field logger: check step by step that the main logger at `address` (or the paired one) can be reached.
#[tauri::command]
pub async fn handoff_check(app: AppHandle, state: State<'_, AppState>, address: Option<String>) -> CmdResult<Vec<crate::handoff_net::Check>> {
    crate::device::local_network_async(&app).await?;
    Ok(crate::handoff_net::check(&state, address).await)
}

/// On a field logger: accept (or refuse) the code; once both ends accept, it's paired.
#[tauri::command]
pub async fn handoff_pair_finish(app: AppHandle, state: State<'_, AppState>, accept: bool) -> CmdResult<DeviceStatus> {
    crate::handoff_net::pair_finish(&state, accept).await?;
    let mut status = with_database(&state, |db| device_status_of(db))?;
    if accept && status.paired_with.is_some() {
        status.cluster_login = use_field_cluster_name(&app, &state)?;
        let a = app.clone();
        tauri::async_runtime::spawn(async move { share_lists(&a).await });
    }
    Ok(status)
}

/// On a field logger paired over the network: bring its lists (parks, country file, MASTER.SCP) and the main
/// logger's level, each newer one to the other. Quietly does nothing if the main logger isn't there (in the field).
pub async fn share_lists(app: &AppHandle) -> Option<crate::handoff_net::Synced> {
    let state = app.state::<AppState>();
    let (paired, device_id) = {
        let db = state.database.guard();
        let db = db.as_ref()?;
        let paired = crate::handoff::paired_with(db).ok()??;
        (paired, db.origin().to_string())
    };
    if paired.address.trim().is_empty() || paired.desktop_key.is_empty() {
        return None;
    }
    match crate::handoff_net::sync_lists(&state, &paired, &device_id).await {
        Ok(synced) => {
            let both = |v: &[String]| if v.is_empty() { "nothing".to_string() } else { v.join(", ") };
            crate::netlog::note(
                "handoff",
                true,
                format!("Lists with \"{}\": got {}; gave {}", paired.desktop_name, both(&synced.got), both(&synced.gave)),
            );
            if !synced.got.is_empty() {
                let _ = app.emit(crate::handoff_net::LISTS_EVENT, serde_json::json!({ "got": synced.got }));
            }
            // A chat key from the main logger: the chat connects again with it (it may have been refused without).
            if synced.chat_keys > 0 {
                crate::netlog::note("handoff", true, format!("Chat keys from \"{}\": {} taken", paired.desktop_name, synced.chat_keys));
                let _ = app.emit(crate::handoff_net::CHAT_KEYS_EVENT, synced.chat_keys);
            }
            Some(synced)
        }
        Err(e) => {
            crate::netlog::note("handoff", false, format!("Lists with \"{}\" not checked: {e}", paired.desktop_name));
            None
        }
    }
}

/// What a hand-off file holds, checked: from which device and log, and where it would go.
#[derive(Serialize)]
pub struct HandoffPreview {
    #[serde(flatten)]
    incoming: crate::handoff::Incoming,
    contacts: usize,
    /// The log it went into before, by name, if it's still here.
    log_name_here: Option<String>,
}

#[tauri::command]
pub fn handoff_inspect(state: State<AppState>, path: String) -> CmdResult<HandoffPreview> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    with_database(&state, |db| {
        let incoming = crate::handoff::inspect(db, &text)?;
        let log_name_here = match incoming.log_id {
            Some(id) => Some(db.read_log(id)?.2),
            None => None,
        };
        Ok(HandoffPreview { incoming, contacts: import::parse(text.as_bytes()).len(), log_name_here })
    })
}

/// What taking a hand-off did, and the open log's view if the contacts went into it.
#[derive(Serialize)]
pub struct HandoffResult {
    #[serde(flatten)]
    pub(crate) received: crate::handoff::Received,
    pub(crate) view: Option<LogView>,
}

/// On the desktop: take a hand-off file's new contacts, into the log its log went to before or else `into`.
#[tauri::command]
pub fn handoff_receive(
    app: AppHandle,
    state: State<AppState>,
    path: String,
    into: Option<crate::handoff::Destination>,
) -> CmdResult<HandoffResult> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    take_handoff(&app, &state, &text, into, false)
}

/// Take a hand-off's new contacts (from a file, or sent over the network), and the open log's view if they went into it.
pub(crate) fn take_handoff(
    app: &AppHandle,
    state: &AppState,
    text: &str,
    into: Option<crate::handoff::Destination>,
    network: bool,
) -> CmdResult<HandoffResult> {
    let defs = state.contests.guard().clone();
    let received = with_database(state, |db| {
        let cty = state.cty.guard();
        let got = crate::handoff::receive(db, text, into, |id| defs.iter().find(|d| d.id == id).cloned(), Some(&cty));
        let entry = crate::handoff::HistoryEntry {
            network,
            other: crate::handoff::inspect_device_name(text),
            log_name: crate::handoff::inspect_log_name(text),
            ..Default::default()
        };
        let (received, store) = match got {
            Ok(r) => r,
            Err(e) => {
                crate::netlog::note("handoff", false, format!("Refused a hand-off from \"{}\": {e}", entry.other));
                crate::handoff::record(db, crate::handoff::HistoryEntry { problem: e.clone(), ..entry });
                return Err(e);
            }
        };
        let log_name = db.read_log(received.log_id).map(|(_, _, name)| name).unwrap_or(entry.log_name.clone());
        crate::netlog::note(
            "handoff",
            true,
            format!("Took a hand-off from \"{}\" into \"{log_name}\": {} new, {} already there", entry.other, received.added, received.repeats),
        );
        crate::handoff::record(
            db,
            crate::handoff::HistoryEntry {
                log_name,
                contacts: Some((received.added + received.repeats) as i64),
                added: Some(received.added as i64),
                repeats: Some(received.repeats as i64),
                ..entry
            },
        );
        // Older contacts may have been confirmed before the last LoTW fetch: fetch them all next time.
        if received.added > 0 {
            store.set_note(LOTW_SINCE, "")?;
        }
        Ok(received)
    })?;
    let mut guard = state.log.guard();
    let view = match guard.as_mut().filter(|log| log.log_id == received.log_id) {
        Some(log) if received.added > 0 => {
            log.qsos = log.store.qsos()?;
            log.changed();
            Some(view(log, &state.cty.guard()))
        }
        _ => None,
    };
    drop(guard);
    upload_received(app, state, received.log_id, &received.new);
    Ok(HandoffResult { received, view })
}

/// Contacts a hand-off just brought in, sent to the online logs set to take contacts as they're logged (Settings),
/// in the background: the field logger doesn't upload, so the main logger does, once it has them. Contacts
/// already marked sent to one are skipped for it.
fn upload_received(app: &AppHandle, state: &AppState, log_id: i64, qsos: &[Qso]) {
    let qsos: Vec<Qso> = qsos.iter().filter(|q| !q.details.adif.contains_key("APP_QSOX_QTC_SERIES")).cloned().collect();
    if qsos.is_empty() {
        return;
    }
    let (clublog, qrz, lotw, eqsl) = {
        let s = state.settings.guard();
        (s.clublog.clone(), s.qrz.clone(), s.lotw.clone(), s.eqsl.clone())
    };
    let qrz_on = qrz.realtime && !qrz.logbook_key.trim().is_empty();
    let eqsl_on = eqsl.realtime && eqsl.ready();
    let clublog_on = clublog.realtime && clublog.ready();
    if !(qrz_on || eqsl_on || clublog_on || lotw.realtime) {
        return;
    }
    let Ok(setup) = with_database(state, |db| Ok(db.read_log(log_id)?.1)) else { return };
    let Ok(def) = state.contest_for(&setup) else { return };
    let render = |list: &[Qso]| adif::render(&def, &setup, list, &state.cty.guard(), VERSION);
    let record = |text: String| text.split_once("<EOH>").map_or(text.as_str(), |(_, r)| r).trim().to_string();
    let unsent = |was_sent: fn(&Qso) -> bool| qsos.iter().filter(|q| !was_sent(q)).cloned().collect::<Vec<Qso>>();
    let ids = |list: &[Qso]| list.iter().map(|q| q.id).collect::<Vec<i64>>();
    let count = |n: usize| if n == 1 { "1 contact".to_string() } else { format!("{n} contacts") };

    if clublog_on {
        let list = unsent(clublog::was_sent);
        if !list.is_empty() {
            let (text, ids, app) = (render(&list), ids(&list), app.clone());
            tauri::async_runtime::spawn(async move {
                let said = clublog::send_log(&clublog, text).await;
                crate::netlog::note("clublog", said.is_ok(), match &said {
                    Ok(_) => format!("{} from the field sent to Club Log", count(ids.len())),
                    Err(e) => format!("{} from the field not sent to Club Log: {e}", count(ids.len())),
                });
                match said {
                    Ok(_) => {
                        if mark_clublog_sent(&app.state::<AppState>(), log_id, &ids).is_ok() {
                            let _ = app.emit(CLUBLOG_SENT_EVENT, ids);
                        }
                    }
                    Err(e) => {
                        let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("Contacts from the field not sent to Club Log: {e}"));
                    }
                }
            });
        }
    }
    if qrz_on {
        let records: Vec<(i64, String, String)> =
            unsent(crate::qrz::was_sent).iter().map(|q| (q.id, q.call.clone(), record(render(std::slice::from_ref(q))))).collect();
        if !records.is_empty() {
            let (key, app) = (qrz.logbook_key.clone(), app.clone());
            let total = records.len();
            // One at a time, as the QRZ Logbook takes them.
            tauri::async_runtime::spawn(async move {
                let mut failed = Vec::new();
                for (id, call, record) in records {
                    match crate::qrz::insert(&shared_http(), &key, &qrz_agent(), &record).await {
                        Ok(crate::qrz::Inserted::Added | crate::qrz::Inserted::Already) => {
                            let state = app.state::<AppState>();
                            if mark_online(&state, log_id, &[id], crate::qrz::was_sent, crate::qrz::mark_sent).is_ok() {
                                let _ = app.emit(QRZ_SENT_EVENT, vec![id]);
                            }
                        }
                        Ok(crate::qrz::Inserted::Refused(why)) => failed.push(format!("{call}: {why}")),
                        Err(e) => {
                            failed.push(e);
                            break;
                        }
                    }
                }
                crate::netlog::note("qrz", failed.is_empty(), if failed.is_empty() {
                    format!("{} from the field sent to the QRZ Logbook", count(total))
                } else {
                    format!("Contacts from the field not all sent to the QRZ Logbook: {}", failed.join("; "))
                });
                if !failed.is_empty() {
                    let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("Contacts from the field not all sent to the QRZ Logbook: {}", failed.join("; ")));
                }
            });
        }
    }
    if eqsl_on {
        let mut list = unsent(crate::eqsl::was_sent);
        list.iter_mut().for_each(|q| set_qth_nickname(q, &eqsl));
        let batches: Vec<(Vec<i64>, String)> = list.chunks(crate::eqsl::BATCH).map(|b| (ids(b), render(b))).collect();
        if !batches.is_empty() {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                for (ids, text) in batches {
                    match crate::eqsl::upload(&eqsl, text).await {
                        Ok(up) => {
                            crate::netlog::note("eqsl", up.rejected.is_empty(), format!(
                                "{} from the field sent to eQSL{}",
                                count(ids.len()),
                                if up.rejected.is_empty() { String::new() } else { format!(", {} turned down", up.rejected.len()) }
                            ));
                            if !up.rejected.is_empty() {
                                let why: Vec<String> = up.rejected.iter().take(3).map(|(c, d, w)| format!("{c} on {d}: {w}")).collect();
                                let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("eQSL turned down some contacts from the field: {}", why.join("; ")));
                            }
                            // Those turned down stay unmarked, to try again with Upload new contacts.
                            let state = app.state::<AppState>();
                            let rejected: Vec<&String> = up.rejected.iter().map(|(c, _, _)| c).collect();
                            let ok: Vec<i64> = with_database(&state, |db| {
                                let (store, _, _) = db.read_log(log_id)?;
                                Ok(store.qsos()?.into_iter().filter(|q| ids.contains(&q.id) && !rejected.contains(&&q.call)).map(|q| q.id).collect())
                            })
                            .unwrap_or_default();
                            if mark_online(&state, log_id, &ok, crate::eqsl::was_sent, crate::eqsl::mark_sent).is_ok() {
                                let _ = app.emit(EQSL_SENT_EVENT, ok);
                            }
                        }
                        Err(e) => {
                            crate::netlog::note("eqsl", false, format!("Contacts from the field not sent to eQSL: {e}"));
                            let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("Contacts from the field not sent to eQSL: {e}"));
                            break;
                        }
                    }
                }
            });
        }
    }
    if lotw.realtime {
        let list = unsent(lotw_was_sent);
        if !list.is_empty() {
            let label = count(list.len()) + " from the field";
            send_lotw_batch(app.clone(), lotw, render(&list), log_id, ids(&list), label, false);
        }
    }
}

/// Mark contacts (`ids`, in log `log_id` if it's still the open one) as sent to Club Log.
/// A contact just logged, to the QRZ Logbook in the background; marked Q when it's there.
fn send_qrz_now(app: AppHandle, key: String, record: String, log_id: i64, id: i64, call: String) {
    tauri::async_runtime::spawn(async move {
        let said = crate::qrz::insert(&shared_http(), &key, &qrz_agent(), &record).await;
        let failed = match said {
            Ok(crate::qrz::Inserted::Added | crate::qrz::Inserted::Already) => {
                let state = app.state::<AppState>();
                if mark_online(&state, log_id, &[id], crate::qrz::was_sent, crate::qrz::mark_sent).is_ok() {
                    let _ = app.emit(QRZ_SENT_EVENT, vec![id]);
                }
                None
            }
            Ok(crate::qrz::Inserted::Refused(why)) => Some(why),
            Err(e) => Some(e),
        };
        crate::netlog::note("qrz", failed.is_none(), match &failed {
            // Each contact is in the log already: only a failure names one.
            None => "Sending to the QRZ Logbook as you log: working".to_string(),
            Some(why) => format!("{call} not sent to the QRZ Logbook: {why}"),
        });
        if let Some(why) = failed {
            let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("{call} not sent to the QRZ Logbook: {why}"));
        }
    });
}

/// Tell eQSL which of the account's QTHs a contact is from, if Settings names one.
fn set_qth_nickname(q: &mut Qso, cfg: &crate::eqsl::EqslConfig) {
    let nick = cfg.qth_nickname.trim();
    if !nick.is_empty() {
        q.details.adif.insert(crate::eqsl::QTH_FIELD.into(), nick.into());
    }
}

/// A contact just logged, sent to eQSL in the background; marked E when eQSL has it.
fn send_eqsl_now(app: AppHandle, cfg: crate::eqsl::EqslConfig, adif: String, log_id: i64, id: i64, call: String) {
    tauri::async_runtime::spawn(async move {
        let said = crate::eqsl::upload(&cfg, adif).await;
        crate::netlog::note("eqsl", matches!(&said, Ok(up) if up.rejected.is_empty()), match &said {
            Ok(up) if up.rejected.is_empty() => "Sending to eQSL as you log: working".to_string(),
            Ok(up) => format!("{call} turned down by eQSL: {}", up.rejected.first().map_or("", |(_, _, w)| w.as_str())),
            Err(e) => format!("{call} not sent to eQSL: {e}"),
        });
        let why = match said {
            Ok(up) if up.rejected.is_empty() => {
                let state = app.state::<AppState>();
                if mark_online(&state, log_id, &[id], crate::eqsl::was_sent, crate::eqsl::mark_sent).is_ok() {
                    let _ = app.emit(EQSL_SENT_EVENT, vec![id]);
                }
                return;
            }
            Ok(up) => up.rejected.into_iter().next().map_or_else(String::new, |(_, _, why)| why),
            Err(e) => e,
        };
        let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("{call} not sent to eQSL: {why}"));
    });
}

fn lotw_was_sent(q: &Qso) -> bool {
    q.details.lotw_sent.eq_ignore_ascii_case("Y")
}

fn lotw_mark_sent(q: &mut Qso) {
    q.details.lotw_sent = "Y".into();
    q.details.adif.insert("LOTW_QSLSDATE".into(), Utc::now().format("%Y%m%d").to_string());
}

/// One TQSL at a time: contacts logged quickly one after another wait their turn.
static TQSL_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A contact just logged, signed with TQSL and uploaded to LoTW in the background; marked L when
/// it's gone. `adif` is the contact as an ADIF file.
fn send_lotw_now(app: AppHandle, cfg: crate::lotw::LotwConfig, adif: String, log_id: i64, id: i64, call: String) {
    send_lotw_batch(app, cfg, adif, log_id, vec![id], call, true)
}

/// Contacts (`ids`, as the ADIF file `adif`), signed with TQSL and uploaded to LoTW in the background; marked L when
/// they've gone. `what` names them in a message if they don't go.
/// `as_logged`: one contact just logged, so the connection log says only that it's working (or names it if not).
fn send_lotw_batch(
    app: AppHandle,
    cfg: crate::lotw::LotwConfig,
    adif: String,
    log_id: i64,
    ids: Vec<i64>,
    what: String,
    as_logged: bool,
) {
    let (id, call) = (ids.first().copied().unwrap_or_default(), what);
    tauri::async_runtime::spawn(async move {
        let _turn = TQSL_TURN.lock().await;
        let state = app.state::<AppState>();
        let file = state.config_dir.join(format!("lotw-now-{id}.adi"));
        let said = match crate::lotw::find_tqsl(&cfg.tqsl_path) {
            None => Err("TQSL isn't installed (or isn't where Settings › LoTW says)".to_string()),
            Some(tqsl) => match std::fs::write(&file, adif) {
                Err(e) => Err(format!("{}: {e}", file.display())),
                Ok(()) => {
                    let r = crate::lotw::upload(&tqsl, &cfg.station_location, &file).await;
                    let _ = std::fs::remove_file(&file);
                    r
                }
            },
        };
        crate::netlog::note("lotw", said.is_ok(), match &said {
            Ok(_) if as_logged => "Uploading to LoTW as you log: working".to_string(),
            Ok(_) => format!("{call} signed with TQSL and uploaded to LoTW"),
            Err(e) => format!("{call} not uploaded to LoTW: {e}"),
        });
        match said {
            Ok(_) => {
                if mark_online(&state, log_id, &ids, lotw_was_sent, lotw_mark_sent).is_ok() {
                    let _ = app.emit(LOTW_SENT_EVENT, ids);
                }
            }
            Err(e) => {
                let _ = app.emit(CLUBLOG_ERROR_EVENT, format!("{call} not uploaded to LoTW: {e}"));
            }
        }
    });
}

fn mark_clublog_sent(state: &AppState, log_id: i64, ids: &[i64]) -> CmdResult<()> {
    mark_online(state, log_id, ids, clublog::was_sent, clublog::mark_sent)
}

/// Mark contacts (`ids`, in log `log_id` if it's still the open one) as sent to an online log.
/// If that log isn't open (another is, or it came in by a hand-off), they're marked in the database.
fn mark_online(state: &AppState, log_id: i64, ids: &[i64], was_sent: fn(&Qso) -> bool, mark_sent: fn(&mut Qso)) -> CmdResult<()> {
    let open = state.log.guard().as_ref().is_some_and(|log| log.log_id == log_id);
    if !open {
        let wanted: std::collections::HashSet<i64> = ids.iter().copied().collect();
        return with_database(state, |db| {
            let (mut store, _, _) = db.read_log(log_id)?;
            let mut changed: Vec<Qso> = store.qsos()?.into_iter().filter(|q| wanted.contains(&q.id) && !was_sent(q)).collect();
            changed.iter_mut().for_each(mark_sent);
            if !changed.is_empty() {
                store.update_all(&changed)?;
            }
            Ok(())
        });
    }
    with_log(state, |log| {
        if log.log_id != log_id {
            return Err("Another log is open now".into());
        }
        let wanted: std::collections::HashSet<i64> = ids.iter().copied().collect();
        let mut changed = Vec::new();
        for q in log.qsos.iter_mut().filter(|q| wanted.contains(&q.id) && !was_sent(q)) {
            mark_sent(q);
            changed.push(q.clone());
        }
        if !changed.is_empty() {
            log.store.update_all(&changed)?;
            log.changed();
        }
        Ok(())
    })
}

#[derive(Serialize)]
pub struct ClubLogUpload {
    message: String,
    view: LogView,
}

/// Send the log's contacts that aren't on Club Log yet (or, with `all`, every one) to Club Log,
/// and mark them sent. Sending ones it has again can make copies there: Club Log only skips a
/// contact whose time matches to the second, and some programs round times to the minute.
#[tauri::command]
pub async fn clublog_upload(
    state: State<'_, AppState>,
    config: ClubLogConfig,
    all: Option<bool>,
    ids: Option<Vec<i64>>,
) -> CmdResult<ClubLogUpload> {
    let all = all.unwrap_or(false);
    // Contacts chosen in the log go whether or not they're marked: Club Log skips ones it has to the second.
    let chosen: Option<std::collections::HashSet<i64>> = ids.map(|v| v.into_iter().collect());
    let (text, log_id, ids) = with_log(&state, |log| {
        let qsos: Vec<Qso> = log
            .qsos
            .iter()
            .filter(|q| match &chosen {
                Some(c) => c.contains(&q.id),
                None => all || !clublog::was_sent(q),
            })
            .cloned()
            .collect();
        let ids: Vec<i64> = qsos.iter().map(|q| q.id).collect();
        Ok((adif::render(&log.def, &log.setup, &qsos, &state.cty.guard(), VERSION), log.log_id, ids))
    })?;
    if ids.is_empty() {
        return Err("Every contact in this log is already on Club Log (marked C): there's nothing new to send".into());
    }
    let sent = clublog::send_log(&config, text).await?;
    let n = ids.len();
    let message = if all || chosen.is_some() {
        format!("Sent {} {n} {}. {sent}", if all { "all" } else { "the" }, if n == 1 { "contact" } else { "contacts" })
    } else {
        format!("Sent {n} {} not yet on Club Log. {sent}", if n == 1 { "contact" } else { "contacts" })
    };
    let _ = mark_clublog_sent(&state, log_id, &ids);
    let view = with_log(&state, |log| Ok(view(log, &state.cty.guard())))?;
    crate::netlog::note("clublog", true, format!("Upload new contacts: {message}"));
    Ok(ClubLogUpload { message, view })
}

/// Check a Club Log token, and that the callsign is on its account.
#[tauri::command]
pub async fn clublog_test(config: ClubLogConfig) -> CmdResult<String> {
    clublog::test(&config).await
}

/// Mark the contacts LoTW has confirmed, as Club Log knows them, as confirmed.
#[tauri::command]
pub async fn clublog_sync(app: AppHandle, state: State<'_, AppState>, config: ClubLogConfig) -> CmdResult<SyncResult> {
    let progress = confirm_progress(&app, "clublog");
    let fetched = clublog::fetch_log(&config, &progress).await?;
    progress(format!("Matching {} Club Log records with the log…", fetched.records.len()));
    let mut result = merge_confirmations(&state, &fetched.records)?;
    result.summary.skipped = fetched.skipped;
    if let Some(why) = fetched.stopped {
        result.summary.note =
            format!("Club Log stopped partway: {why}. What came before it has been used: fetch again later for the rest.");
    }
    Ok(result)
}

/// What a fetch of confirmations is doing now, for the log's Fetch confirmations button.
pub const CONFIRM_PROGRESS_EVENT: &str = "confirm-progress";

/// Tell the window what the fetch from `source` (lotw, clublog or qrz) is doing.
fn confirm_progress(app: &AppHandle, source: &'static str) -> impl Fn(String) + Send + Sync {
    let app = app.clone();
    move |text: String| {
        let _ = app.emit(CONFIRM_PROGRESS_EVENT, (source, text));
    }
}

/// Add the contacts in an ADIF file to the open log, skipping ones already in it.
#[tauri::command(async)]
pub fn import_adif(
    state: State<AppState>,
    path: String,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
) -> CmdResult<ImportResult> {
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let records = import::parse(&bytes);
    if records.is_empty() {
        return Err("No contacts found: is this an ADIF (.adi) file?".into());
    }
    with_log(&state, |log| {
        let (mut qsos, summary) = import::select(&records, &log.def, &log.setup, &log.qsos, from, to);
        if log.def.general {
            let cty = state.cty.guard();
            for q in qsos.iter_mut().filter(|q| q.details.dxcc.is_none()) {
                q.details.dxcc = cty.lookup(&q.call).map(|c| c.dxcc);
            }
        }
        log.store.insert_all(&mut qsos)?;
        // Older contacts may have been confirmed before the last LoTW fetch: fetch them all next time.
        if !qsos.is_empty() {
            log.store.set_note(LOTW_SINCE, "")?;
        }
        log.qsos.extend(qsos);
        log.qsos.sort_by_key(|q| (q.time, q.id));
        log.changed();
        Ok(ImportResult {
            summary,
            view: view(log, &state.cty.guard()),
        })
    })
}

#[tauri::command(async)]
pub fn export_score_sheet(state: State<AppState>, path: String) -> CmdResult<()> {
    let text = with_log(&state, |log| {
        if log.def.general {
            return Err("General logs have no contest entry to export".into());
        }
        let eval = engine::evaluate(&log.def, &log.setup, &log.qsos, &state.cty.guard());
        Ok(scoresheet::render(&log.def, &log.setup, &log.qsos, &eval))
    })?;
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))
}

/// Connect the radio. One on the network (rigctld, FLRig, TCI, a FlexRadio) needs Android 17's permission for the home
/// network first: asked here, off the main thread, as it waits on the person.
#[tauri::command]
pub async fn rig_connect(app: AppHandle, state: State<'_, AppState>, config: RigConfig) -> CmdResult<()> {
    use crate::rig::RigKind;
    let on_network = matches!(config.kind, RigKind::Rigctld | RigKind::Flrig | RigKind::Tci | RigKind::Flex)
        && !matches!(config.host.trim(), "127.0.0.1" | "localhost" | "::1");
    if on_network {
        crate::device::local_network_async(&app).await?;
    }
    {
        let mut s = state.settings.guard();
        s.rig = config.clone();
        s.save(&state.settings_path)?;
    }
    state.rig.start(app, config);
    Ok(())
}

/// Tune the radio to `hz`, and to `mode` (a general log's mode) if given: Ok(true) when it did, Ok(false) with
/// no radio connected, or why the radio wouldn't. Every kind of connection can (Hamlib, rigctld, FLRig, TCI, FlexRadio).
#[tauri::command]
pub async fn rig_tune(state: State<'_, AppState>, hz: u64, mode: Option<String>) -> CmdResult<bool> {
    state.rig.tune(hz, mode).await
}

#[tauri::command]
pub fn rig_disconnect(app: AppHandle, state: State<AppState>) {
    state.rig.stop(&app);
}

#[tauri::command]
pub fn rig_status(state: State<AppState>) -> RigStatus {
    state.rig.status()
}

#[derive(Serialize)]
pub struct KeyerInfo {
    devices: Devices,
    voice_dir: String,
    status: KeyerStatus,
}

/// Sound devices, where recordings go, and what the keyer is doing.
#[tauri::command]
pub async fn keyer_info(state: State<'_, AppState>) -> CmdResult<KeyerInfo> {
    // Listing devices can be slow on some systems; keep it off the UI thread.
    let devices = tauri::async_runtime::spawn_blocking(keyer::devices)
        .await
        .map_err(|e| e.to_string())?;
    Ok(KeyerInfo {
        devices,
        voice_dir: state.voice_dir.display().to_string(),
        status: state.keyer.status(),
    })
}

/// Key the radio and play a message file, named in the voice folder or by full path.
#[tauri::command]
pub fn keyer_play(app: AppHandle, state: State<AppState>, file: String) -> CmdResult<()> {
    if file.trim().is_empty() {
        return Err("No recording for this key yet: record one with Ctrl+Shift and the F-key".into());
    }
    let cfg = state.settings.guard().keyer.clone();
    let path = keyer::resolve(&state.voice_dir, &file);
    state.keyer.play(app, state.rig.clone(), cfg, path);
    Ok(())
}

/// Send a CW message (its macros filled in) through the radio's keyer or a WinKeyer.
/// `id` names the key, e.g. "cw-run-F1", for the status.
#[tauri::command]
pub fn keyer_send_cw(app: AppHandle, state: State<AppState>, id: String, text: String) {
    let cfg = state.settings.guard().keyer.cw.clone();
    state.keyer.send_cw(app, state.rig.clone(), cfg, id, text);
}

/// Stop playing (unkeying the radio) or recording.
#[tauri::command]
pub fn keyer_stop(state: State<AppState>) {
    state.keyer.stop();
}

/// Record a message from the microphone into `file` in the voice folder, until stopped.
// Off the window's thread: a phone's question about the microphone is answered on it.
#[tauri::command(async)]
pub fn keyer_record(app: AppHandle, state: State<AppState>, file: String) -> CmdResult<()> {
    // A phone asks first; without it the recording would be silence.
    crate::device::microphone(&app)?;
    let cfg = state.settings.guard().keyer.clone();
    state.keyer.record(app, cfg, keyer::resolve(&state.voice_dir, &file));
    Ok(())
}

#[tauri::command]
pub async fn rig_models(app: AppHandle) -> CmdResult<Vec<RigModel>> {
    hamlib::models(app.path().resource_dir().ok().as_deref()).await
}

/// The rotators Hamlib supports.
#[tauri::command]
pub async fn rotator_models(app: AppHandle) -> CmdResult<Vec<RigModel>> {
    hamlib::rotator_models(app.path().resource_dir().ok().as_deref()).await
}

/// Save the rotator settings and connect with them.
#[tauri::command]
pub fn rotator_connect(app: AppHandle, state: State<AppState>, config: crate::rotator::RotatorConfig) -> CmdResult<()> {
    {
        let mut s = state.settings.guard();
        s.rotator = config.clone();
        s.save(&state.settings_path)?;
    }
    state.rotator.start(app, config);
    Ok(())
}

#[tauri::command]
pub fn rotator_status(state: State<AppState>) -> crate::rotator::RotatorStatus {
    state.rotator.status()
}

/// Turn the antenna to `azimuth`, degrees from north.
#[tauri::command]
pub fn rotator_turn(state: State<AppState>, azimuth: f64) -> CmdResult<()> {
    Ok(state.rotator.turn(azimuth)?)
}

/// Turn the antenna to exactly `azimuth` as the controller counts it (below 0 or past 360 included), for a turn
/// that has to go clockwise or anticlockwise.
#[tauri::command]
pub fn rotator_turn_exact(state: State<AppState>, azimuth: f64) -> CmdResult<()> {
    Ok(state.rotator.turn_exact(azimuth)?)
}

/// Stop the rotator where it is.
#[tauri::command]
pub fn rotator_stop(state: State<AppState>) -> CmdResult<()> {
    Ok(state.rotator.halt()?)
}

/// Save the antenna controller's settings and connect with them.
#[tauri::command]
pub fn antenna_connect(app: AppHandle, state: State<AppState>, config: crate::antenna::AntennaConfig) -> CmdResult<()> {
    {
        let mut s = state.settings.guard();
        s.antenna = config.clone();
        s.save(&state.settings_path)?;
    }
    state.antenna.start(app, config);
    Ok(())
}

#[tauri::command]
pub fn antenna_status(state: State<AppState>) -> crate::antenna::AntennaStatus {
    state.antenna.status()
}

/// Tune the antenna to `khz`, in `direction` (0 normal, 1 180°, 2 both ways) or the one it's in.
#[tauri::command]
pub fn antenna_tune(state: State<AppState>, khz: u32, direction: Option<u8>) -> CmdResult<()> {
    Ok(state.antenna.tune(khz, direction)?)
}

/// Point the antenna normal (0), turned round (1) or both ways (2), on the frequency it's on.
#[tauri::command]
pub fn antenna_direction(state: State<AppState>, direction: u8) -> CmdResult<()> {
    Ok(state.antenna.direction(direction)?)
}

/// Retract the antenna's elements.
#[tauri::command]
pub fn antenna_retract(state: State<AppState>) -> CmdResult<()> {
    Ok(state.antenna.retract()?)
}

/// Home the antenna's elements and send them back out, to put the controller back in step with them (SteppIR).
#[tauri::command]
pub fn antenna_calibrate(state: State<AppState>) -> CmdResult<()> {
    Ok(state.antenna.calibrate()?)
}

/// FlexRadios announcing themselves on the local network.
#[tauri::command]
pub async fn flex_discover(app: AppHandle) -> CmdResult<Vec<flex::Found>> {
    crate::device::local_network_async(&app).await?;
    flex::discover(std::time::Duration::from_secs(3)).await
}

#[tauri::command]
pub async fn serial_ports() -> Vec<SerialPort> {
    hamlib::serial_ports()
}

#[tauri::command]
pub fn app_version() -> &'static str {
    VERSION
}

/// How far start-up had got, and when: kept in the diagnostics, to see what makes a start slow.
#[tauri::command]
pub fn startup_mark(what: String) {
    if let Some(t) = crate::diag::STARTED.get() {
        eprintln!("start-up: {} after {} ms", what.chars().take(60).collect::<String>(), t.elapsed().as_millis());
    }
}

fn scp_status_of(state: &AppState) -> ScpStatus {
    ScpStatus {
        count: state.scp.guard().len(),
        path: state.scp_path.display().to_string(),
        updated: std::fs::metadata(&state.scp_path)
            .and_then(|m| m.modified())
            .ok()
            .map(chrono::DateTime::<Utc>::from),
    }
}

/// Check `text` looks like MASTER.SCP, save it as ours and start using it.
pub(crate) fn install_scp(state: &AppState, text: &str) -> CmdResult<ScpStatus> {
    let db = Scp::parse(text);
    if db.len() < 10 || !db.calls().iter().take(100).all(|c| callsign::is_plausible(c)) {
        return Err("That doesn't look like a MASTER.SCP file (one callsign per line)".into());
    }
    if let Some(dir) = state.scp_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&state.scp_path, text).map_err(|e| format!("{}: {e}", state.scp_path.display()))?;
    *state.scp.guard() = db;
    Ok(scp_status_of(state))
}

#[tauri::command]
pub fn scp_status(state: State<AppState>) -> ScpStatus {
    scp_status_of(&state)
}

#[tauri::command]
pub async fn scp_download(state: State<'_, AppState>) -> CmdResult<ScpStatus> {
    let fail = |e: reqwest::Error| format!("Downloading MASTER.SCP failed: {}", e.without_url());
    let text = crate::http::client()
        .get(scp::DOWNLOAD_URL)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .text()
        .await
        .map_err(fail)?;
    install_scp(&state, &text)
}

#[tauri::command(async)]
pub fn scp_import(state: State<AppState>, path: String) -> CmdResult<ScpStatus> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    install_scp(&state, &text)
}

/// Calls from MASTER.SCP and the open log that match what has been typed so far.
// Off the window's main thread: it runs as you type or click, so a slow one mustn't freeze the screen.
#[tauri::command(async)]
pub fn scp_lookup(state: State<AppState>, partial: String) -> ScpMatches {
    scp_lookup_inner(&state, partial)
}

pub fn scp_lookup_inner(state: &AppState, partial: String) -> ScpMatches {
    // The log's calls are borrowed, not copied: this runs as you type, over a log that can hold thousands.
    let log = state.log.guard();
    let db = state.scp.guard();
    let log_calls = log.as_ref().into_iter().flat_map(|l| l.qsos.iter().map(|q| q.call.as_str()));
    let sources = db.calls().iter().map(String::as_str).chain(log_calls);
    scp::lookup(&partial, sources, 30)
}

fn cty_status_of(state: &AppState) -> CtyStatus {
    CtyStatus {
        count: state.cty.guard().len(),
        path: state.cty_path.display().to_string(),
        updated: std::fs::metadata(&state.cty_path)
            .and_then(|m| m.modified())
            .ok()
            .map(DateTime::<Utc>::from),
    }
}

/// Check `text` looks like cty.csv, save it as ours and start using it.
pub(crate) fn install_cty(state: &AppState, text: &str) -> CmdResult<CtyStatus> {
    let cty = Cty::parse(text);
    if cty.len() < 300 {
        return Err("That doesn't look like a cty.csv country file".into());
    }
    if let Some(dir) = state.cty_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&state.cty_path, text).map_err(|e| format!("{}: {e}", state.cty_path.display()))?;
    *state.cty.guard() = cty;
    if let Some(log) = state.log.guard().as_mut() {
        // Contests that score by country change with the file.
        log.changed();
        log.fill_in_countries(&state.cty.guard())?;
    }
    Ok(cty_status_of(state))
}

#[tauri::command]
pub fn cty_status(state: State<AppState>) -> CtyStatus {
    cty_status_of(&state)
}

#[tauri::command]
pub async fn cty_download(state: State<'_, AppState>) -> CmdResult<CtyStatus> {
    let fail = |e: reqwest::Error| format!("Downloading the country file failed: {}", e.without_url());
    let text = crate::http::client()
        .get(dxcc::DOWNLOAD_URL)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .text()
        .await
        .map_err(fail)?;
    install_cty(&state, &text)
}

#[tauri::command(async)]
pub fn cty_import(state: State<AppState>, path: String) -> CmdResult<CtyStatus> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    install_cty(&state, &text)
}

#[derive(Serialize)]
pub struct DxpedRow {
    #[serde(flatten)]
    dxpedition: Dxpedition,
    /// The DXCC entity, from the country file.
    dxcc: Option<u32>,
}

#[derive(Serialize)]
pub struct DxpedStatus {
    /// On the air now or starting in the next few weeks, soonest first.
    list: Vec<DxpedRow>,
    updated: Option<DateTime<Utc>>,
}

/// How far ahead the DXpedition list looks.
const DXPED_AHEAD_DAYS: u64 = 30;
/// The list is downloaded again when it's older than this.
pub const DXPED_STALE: std::time::Duration = std::time::Duration::from_secs(12 * 3600);

fn dxped_updated(state: &AppState) -> Option<DateTime<Utc>> {
    std::fs::metadata(&state.dxped_path).and_then(|m| m.modified()).ok().map(DateTime::<Utc>::from)
}

#[tauri::command]
pub fn dxped_status(state: State<AppState>) -> DxpedStatus {
    let cty = state.cty.guard();
    DxpedStatus {
        list: dxped::current(&state.dxpeditions.guard(), Utc::now().date_naive(), DXPED_AHEAD_DAYS)
            .into_iter()
            .map(|d| {
                let dxcc = d.calls.iter().chain([&d.call]).find_map(|c| cty.lookup(c)).map(|c| c.dxcc);
                DxpedRow { dxpedition: d, dxcc }
            })
            .collect(),
        updated: dxped_updated(&state),
    }
}

/// Download NG3K's list again, keep it and start using it.
pub async fn refresh_dxpeditions(state: &AppState) -> CmdResult<()> {
    let fail = |e: reqwest::Error| format!("Downloading the DXpedition list failed: {}", e.without_url());
    let bytes = crate::http::client()
        .get(dxped::DOWNLOAD_URL)
        .header(reqwest::header::USER_AGENT, qrz_agent())
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .bytes()
        .await
        .map_err(fail)?;
    let list = dxped::parse(&dxped::decode(&bytes));
    if list.is_empty() {
        return Err("The DXpedition list from NG3K had no operations in it".into());
    }
    if let Some(dir) = state.dxped_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&state.dxped_path, &bytes).map_err(|e| format!("{}: {e}", state.dxped_path.display()))?;
    *state.dxpeditions.guard() = list;
    Ok(())
}

/// Whether the saved list is missing or older than `DXPED_STALE`.
pub fn dxped_stale(state: &AppState) -> bool {
    dxped_updated(state).is_none_or(|t| (Utc::now() - t).to_std().is_ok_and(|age| age > DXPED_STALE))
}

#[tauri::command]
pub async fn dxped_download(state: State<'_, AppState>) -> CmdResult<DxpedStatus> {
    refresh_dxpeditions(&state).await?;
    Ok(dxped_status(state))
}

#[derive(Serialize)]
pub struct ConditionsStatus {
    conditions: Option<Conditions>,
    /// When it was last downloaded.
    fetched: Option<DateTime<Utc>>,
}

/// HamQSL asks programs to fetch its feed no more than every few hours.
pub const CONDITIONS_STALE: std::time::Duration = std::time::Duration::from_secs(3 * 3600);

fn conditions_fetched(state: &AppState) -> Option<DateTime<Utc>> {
    std::fs::metadata(&state.conditions_path).and_then(|m| m.modified()).ok().map(DateTime::<Utc>::from)
}

#[tauri::command]
pub fn conditions_status(state: State<AppState>) -> ConditionsStatus {
    ConditionsStatus { conditions: state.conditions.guard().clone(), fetched: conditions_fetched(&state) }
}

/// Download the propagation feed again, keep it and start using it.
pub async fn refresh_conditions(state: &AppState) -> CmdResult<()> {
    let fail = |e: reqwest::Error| format!("Downloading the conditions failed: {}", e.without_url());
    let bytes = crate::http::client()
        .get(conditions::DOWNLOAD_URL)
        .header(reqwest::header::USER_AGENT, qrz_agent())
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .bytes()
        .await
        .map_err(fail)?;
    let parsed = conditions::parse(&dxped::decode(&bytes)).ok_or("HamQSL's reply wasn't the solar data feed")?;
    if let Some(dir) = state.conditions_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&state.conditions_path, &bytes).map_err(|e| format!("{}: {e}", state.conditions_path.display()))?;
    *state.conditions.guard() = Some(parsed);
    Ok(())
}

/// Whether the saved conditions are missing or older than `CONDITIONS_STALE`.
pub fn conditions_stale(state: &AppState) -> bool {
    conditions_fetched(state).is_none_or(|t| (Utc::now() - t).to_std().is_ok_and(|age| age > CONDITIONS_STALE))
}

#[tauri::command]
pub async fn conditions_download(state: State<'_, AppState>) -> CmdResult<ConditionsStatus> {
    refresh_conditions(&state).await?;
    Ok(conditions_status(state))
}

/// NOAA's aurora forecast for the world map, fetched at most every ten minutes.
#[tauri::command]
pub async fn aurora() -> CmdResult<crate::aurora::Aurora> {
    crate::aurora::latest(&qrz_agent()).await
}

pub fn qrz_agent() -> String {
    format!("QSOXchange/{VERSION}")
}

/// One HTTP client for the requests made again and again (a contact to the QRZ Logbook as it's logged, park spots
/// each minute), so their connections, and the secure handshake each would cost, are reused.
pub fn shared_http() -> reqwest::Client {
    static HTTP: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        crate::http::builder()
            .user_agent(qrz_agent())
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_default()
    });
    HTTP.clone()
}

/// Log in with `config` (which may not be saved yet) to check it works.
#[tauri::command]
pub async fn qrz_test(state: State<'_, AppState>, config: QrzConfig) -> CmdResult<String> {
    state.qrz.test(&config, &qrz_agent()).await
}

/// Mark every contact in the QRZ Logbook as in it (Q), and the ones it confirms (QRZ, LoTW
/// or card) as confirmed.
#[tauri::command]
pub async fn qrz_sync(app: AppHandle, state: State<'_, AppState>, key: String) -> CmdResult<SyncResult> {
    let progress = confirm_progress(&app, "qrz");
    let records = crate::qrz::fetch_log(&key, &qrz_agent(), &progress).await?;
    progress(format!("Matching {} QRZ Logbook records with the log…", records.len()));
    merge_confirmations(&state, &records)
}

/// The most contacts sent to the QRZ Logbook in one go: its API takes them one at a time.
const QRZ_BATCH: usize = 500;

#[derive(Serialize)]
pub struct QrzUpload {
    message: String,
    view: LogView,
}

/// Send the open log's contacts not yet in the QRZ Logbook (up to `QRZ_BATCH` of them, oldest
/// first), and mark the ones it took or already had.
#[tauri::command]
pub async fn qrz_upload(app: AppHandle, state: State<'_, AppState>, key: String, ids: Option<Vec<i64>>) -> CmdResult<QrzUpload> {
    if key.trim().is_empty() {
        return Err("Enter your QRZ Logbook API key".into());
    }
    // Contacts chosen in the log go whether or not they're marked: ones the logbook has come back as duplicates.
    let chosen: Option<std::collections::HashSet<i64>> = ids.map(|v| v.into_iter().collect());
    let (log_id, records, waiting) = with_log(&state, |log| {
        let cty = state.cty.guard();
        let unsent: Vec<&Qso> = log
            .qsos
            .iter()
            .filter(|q| !q.details.adif.contains_key("APP_QSOX_QTC_SERIES"))
            .filter(|q| match &chosen {
                Some(c) => c.contains(&q.id),
                None => !crate::qrz::was_sent(q),
            })
            .collect();
        let records: Vec<(i64, String)> = unsent
            .iter()
            .take(QRZ_BATCH)
            .map(|q| {
                let text = adif::render(&log.def, &log.setup, std::slice::from_ref(*q), &cty, VERSION);
                (q.id, text.split_once("<EOH>").map_or(text.as_str(), |(_, r)| r).trim().to_string())
            })
            .collect();
        Ok((log.log_id, records, unsent.len()))
    })?;
    if records.is_empty() {
        return Err("Every contact in this log is already in your QRZ Logbook (marked Q): there's nothing new to send".into());
    }
    let client = crate::http::client();
    let agent = qrz_agent();
    let (mut added, mut already, mut refused) = (0, 0, 0);
    let mut first_refusal = String::new();
    let mut done = Vec::new();
    let mut stopped = None;
    for (k, (id, record)) in records.iter().enumerate() {
        let _ = app.emit(UPLOAD_PROGRESS_EVENT, (k, records.len()));
        match crate::qrz::insert(&client, &key, &agent, record).await {
            Ok(crate::qrz::Inserted::Added) => {
                added += 1;
                done.push(*id);
            }
            Ok(crate::qrz::Inserted::Already) => {
                already += 1;
                done.push(*id);
            }
            Ok(crate::qrz::Inserted::Refused(why)) => {
                refused += 1;
                if first_refusal.is_empty() {
                    first_refusal = why;
                }
            }
            Err(e) => {
                stopped = Some(e);
                break;
            }
        }
    }
    let _ = mark_online(&state, log_id, &done, crate::qrz::was_sent, crate::qrz::mark_sent);
    // Stopped before any went: say why, as an error.
    if let Some(e) = &stopped
        && done.is_empty()
        && refused == 0
    {
        return Err(e.clone());
    }
    let mut message = format!("Sent {} to the QRZ Logbook: {added} added", added + already + refused);
    if already > 0 {
        message.push_str(&format!(", {already} it already had"));
    }
    if refused > 0 {
        message.push_str(&format!(", {refused} it refused (first: {first_refusal})"));
    }
    message.push('.');
    if let Some(e) = stopped {
        message.push_str(&format!(" Stopped: {e}."));
    }
    let left = waiting - done.len();
    if left > 0 {
        message.push_str(&if chosen.is_some() {
            format!(" {left} still to send: upload them again.")
        } else {
            format!(" {left} still to send: click Upload new contacts again.")
        });
    }
    let view = with_log(&state, |log| Ok(view(log, &state.cty.guard())))?;
    crate::netlog::note("qrz", true, format!("Upload new contacts: {message}"));
    Ok(QrzUpload { message, view })
}

/// Where TQSL is, from `path` (settings being edited) or the usual places.
#[tauri::command]
pub fn lotw_tqsl(path: String) -> Option<String> {
    crate::lotw::find_tqsl(&path).map(|p| p.display().to_string())
}

/// Where the last LoTW fetch for a log got to, kept with the log.
const LOTW_SINCE: &str = "lotw_since";

/// Mark the contacts LoTW has confirmed as confirmed, logging in with `config` (which may not
/// be saved yet): those confirmed since the last fetch for this log, or with `all` every one.
#[tauri::command]
pub async fn lotw_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    config: crate::lotw::LotwConfig,
    all: Option<bool>,
) -> CmdResult<SyncResult> {
    let progress = confirm_progress(&app, "lotw");
    let login = match config.callsign.trim() {
        "" => state.settings.guard().station.callsign.clone(),
        c => c.to_string(),
    };
    let (log_id, since) = with_log(&state, |log| {
        let since = if all.unwrap_or(false) { None } else { log.store.note(LOTW_SINCE)?.filter(|s| !s.is_empty()) };
        Ok((log.log_id, since))
    })?;
    let (records, next) = crate::lotw::fetch_confirmations(&login, &config.password, &qrz_agent(), since.as_deref(), &progress).await?;
    progress(format!("Matching {} LoTW confirmations with the log…", records.len()));
    let mut result = merge_confirmations(&state, &records)?;
    result.summary.since = since.clone().unwrap_or_default();
    // Next time, from the newest confirmation in this report (or where this one started).
    if let Some(next) = next.or(since) {
        with_log(&state, |log| if log.log_id == log_id { log.store.set_note(LOTW_SINCE, &next) } else { Ok(()) })?;
    }
    Ok(result)
}

/// Where the last eQSL fetch for a log got to (YYYYMMDD), kept with the log.
const EQSL_SINCE: &str = "eqsl_since";

/// Check an eQSL username and password (and QTH nickname), which may not be saved yet.
#[tauri::command]
pub async fn eqsl_test(config: crate::eqsl::EqslConfig) -> CmdResult<String> {
    crate::eqsl::test(&config).await
}

#[derive(Serialize)]
pub struct EqslUpload {
    pub message: String,
    pub view: LogView,
}

/// Send the open log's contacts not yet on eQSL (or those chosen in the log) to eQSL, a batch at a time,
/// and mark the ones it took, or already had, as sent.
#[tauri::command]
pub async fn eqsl_upload(state: State<'_, AppState>, config: crate::eqsl::EqslConfig, ids: Option<Vec<i64>>) -> CmdResult<EqslUpload> {
    // Contacts chosen in the log go whether or not they're marked: eQSL counts ones it has as duplicates.
    let chosen: Option<std::collections::HashSet<i64>> = ids.map(|v| v.into_iter().collect());
    let (log_id, batches) = with_log(&state, |log| {
        let qsos: Vec<Qso> = log
            .qsos
            .iter()
            .filter(|q| q.details.adif.get("APP_QSOX_QTC_SERIES").is_none())
            .filter(|q| match &chosen {
                Some(c) => c.contains(&q.id),
                None => !crate::eqsl::was_sent(q),
            })
            .cloned()
            .map(|mut q| {
                set_qth_nickname(&mut q, &config);
                q
            })
            .collect();
        let cty = state.cty.guard();
        let batches: Vec<(Vec<Qso>, String)> = qsos
            .chunks(crate::eqsl::BATCH)
            .map(|b| (b.to_vec(), adif::render(&log.def, &log.setup, b, &cty, VERSION)))
            .collect();
        Ok((log.log_id, batches))
    })?;
    if batches.is_empty() {
        return Err("Every contact in this log is already on eQSL (marked E): there's nothing new to send".into());
    }
    let (mut added, mut duplicates, mut sent) = (0, 0, 0);
    let mut rejected: Vec<String> = Vec::new();
    let mut stopped = None;
    for (qsos, text) in &batches {
        match crate::eqsl::upload(&config, text.clone()).await {
            Ok(up) => {
                added += up.added;
                duplicates += up.duplicates;
                // Every contact in the batch is on eQSL now, but for the ones it turned down.
                let turned_down = |q: &Qso| up.rejected.iter().any(|(c, d, _)| *c == q.call && *d == q.time.format("%Y%m%d").to_string());
                let ok: Vec<i64> = qsos.iter().filter(|q| !turned_down(q)).map(|q| q.id).collect();
                sent += ok.len();
                let _ = mark_online(&state, log_id, &ok, crate::eqsl::was_sent, crate::eqsl::mark_sent);
                rejected.extend(up.rejected.into_iter().map(|(c, d, why)| format!("{c} on {d}: {why}")));
            }
            Err(e) => {
                stopped = Some(e);
                break;
            }
        }
    }
    let total: usize = batches.iter().map(|(q, _)| q.len()).sum();
    let mut message = format!("eQSL took {added} new of {total}");
    if duplicates > 0 {
        message.push_str(&format!(", and already had {duplicates}"));
    }
    if !rejected.is_empty() {
        message.push_str(&format!(". It turned down {}: {}", rejected.len(), rejected.iter().take(3).cloned().collect::<Vec<_>>().join("; ")));
    }
    if let Some(e) = stopped {
        if sent == 0 {
            return Err(e);
        }
        message.push_str(&format!(". It stopped after {sent}: {e}"));
    }
    let view = with_log(&state, |log| Ok(view(log, &state.cty.guard())))?;
    crate::netlog::note("eqsl", true, format!("Upload new contacts: {message}"));
    Ok(EqslUpload { message, view })
}

/// Mark the contacts eQSL has confirmed (from your eQSL inbox): those received since the last fetch for this
/// log, or with `all` every one.
#[tauri::command]
pub async fn eqsl_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    config: crate::eqsl::EqslConfig,
    all: Option<bool>,
) -> CmdResult<SyncResult> {
    let progress = confirm_progress(&app, "eqsl");
    let (log_id, since) = with_log(&state, |log| {
        let since = if all.unwrap_or(false) { None } else { log.store.note(EQSL_SINCE)?.filter(|s| !s.is_empty()) };
        Ok((log.log_id, since))
    })?;
    // From yesterday next time: eQSL dates by the day, so an overlap misses nothing (a repeat changes nothing).
    let next = (Utc::now() - chrono::Duration::days(1)).format("%Y%m%d").to_string();
    let records = crate::eqsl::fetch_inbox(&config, since.as_deref(), &progress).await?;
    progress(format!("Matching {} eQSLs with the log…", records.len()));
    let mut result = merge_confirmations(&state, &records)?;
    result.summary.since = since.map(|s| format!("{}-{}-{}", &s[..4.min(s.len())], s.get(4..6).unwrap_or(""), s.get(6..8).unwrap_or(""))).unwrap_or_default();
    with_log(&state, |log| if log.log_id == log_id { log.store.set_note(EQSL_SINCE, &next) } else { Ok(()) })?;
    Ok(result)
}

#[derive(Serialize)]
pub struct LotwUpload {
    /// Contacts sent to TQSL.
    pub sent: usize,
    pub message: String,
    pub view: LogView,
}

/// Sign the open log's contacts not yet sent to LoTW with TQSL, upload them, and mark them sent.
#[tauri::command]
pub async fn lotw_upload(state: State<'_, AppState>, config: crate::lotw::LotwConfig, ids: Option<Vec<i64>>) -> CmdResult<LotwUpload> {
    // Contacts chosen in the log go whether or not they're marked: TQSL skips ones LoTW already has.
    let chosen: Option<std::collections::HashSet<i64>> = ids.map(|v| v.into_iter().collect());
    let tqsl = crate::lotw::find_tqsl(&config.tqsl_path)
        .ok_or("TQSL isn't installed (or isn't where Settings › LoTW says): install it from lotw.arrl.org")?;
    // What to send, written where TQSL can read it.
    let file = state.config_dir.join("lotw-upload.adi");
    let (log_id, ids) = with_log(&state, |log| {
        let qsos: Vec<Qso> = log
            .qsos
            .iter()
            .filter(|q| !q.details.adif.contains_key("APP_QSOX_QTC_SERIES"))
            .filter(|q| match &chosen {
                Some(c) => c.contains(&q.id),
                None => q.details.lotw_sent != "Y",
            })
            .cloned()
            .collect();
        if qsos.is_empty() {
            return Ok((log.log_id, Vec::new()));
        }
        let text = adif::render(&log.def, &log.setup, &qsos, &state.cty.guard(), VERSION);
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok((log.log_id, qsos.iter().map(|q| q.id).collect::<Vec<_>>()))
    })?;
    if ids.is_empty() {
        let view = with_log(&state, |log| Ok(view(log, &state.cty.guard())))?;
        let message = if chosen.is_some() { "None of those can go to LoTW (a QTC isn't a contact)." } else { "Every contact in this log has been sent to LoTW already." };
        return Ok(LotwUpload { sent: 0, message: message.into(), view });
    }
    // One TQSL at a time, as for the uploads made as contacts are logged.
    let said = {
        let _turn = TQSL_TURN.lock().await;
        crate::lotw::upload(&tqsl, &config.station_location, &file).await
    };
    let _ = std::fs::remove_file(&file);
    let said = said?;
    // Marked sent in the log they came from, if it's still the open one.
    with_log(&state, |log| {
        if log.log_id == log_id {
            let wanted: std::collections::HashSet<i64> = ids.iter().copied().collect();
            let mut changed = Vec::new();
            for q in log.qsos.iter_mut().filter(|q| wanted.contains(&q.id)) {
                q.details.lotw_sent = "Y".into();
                q.details.adif.insert("LOTW_QSLSDATE".into(), Utc::now().format("%Y%m%d").to_string());
                changed.push(q.clone());
            }
            log.store.update_all(&changed)?;
            log.changed();
        }
        let n = ids.len();
        let message = format!("{n} contact{} {said}.", if n == 1 { "" } else { "s" });
        crate::netlog::note("lotw", true, format!("Upload new contacts: {message}"));
        Ok(LotwUpload {
            sent: n,
            message,
            view: view(log, &state.cty.guard()),
        })
    })
}

/// Mark the contacts an ADIF file confirms (e.g. lotwreport.adi, or a log
/// downloaded from Club Log or QRZ) as confirmed. Nothing is added.
#[tauri::command(async)]
pub fn import_confirmations(state: State<AppState>, path: String) -> CmdResult<SyncResult> {
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let records = import::parse(&bytes);
    if records.is_empty() {
        return Err("No contacts found: is this an ADIF (.adi) file?".into());
    }
    merge_confirmations(&state, &records)
}

fn merge_confirmations(state: &AppState, records: &[import::Record]) -> CmdResult<SyncResult> {
    with_log(state, |log| {
        let (changed, summary) = crate::confirm::merge(&log.qsos, records);
        log.store.update_all(&changed)?;
        let by_id: std::collections::HashMap<i64, Qso> = changed.into_iter().map(|q| (q.id, q)).collect();
        for q in log.qsos.iter_mut() {
            if let Some(new) = by_id.get(&q.id) {
                *q = new.clone();
            }
        }
        log.changed();
        Ok(SyncResult {
            summary,
            view: view(log, &state.cty.guard()),
        })
    })
}

/// Where a call's country is, from the country file: the fallback when QRZ.com
/// gives no coordinates for a station.
/// Every current DXCC entity, for the DXCC award's list.
#[tauri::command]
pub fn dxcc_entities(state: State<AppState>) -> Vec<crate::dxcc::EntityInfo> {
    state.cty.guard().entities()
}

/// Where every country is, as (DXCC number, latitude, longitude): what the world map draws spots and contacts at.
#[tauri::command]
pub fn dxcc_coords(state: State<AppState>) -> Vec<(u32, f64, f64)> {
    state.cty.guard().all_coords()
}

/// Write a picture the window made (the world map) to a file the user chose. Only a PNG, to a path ending in .png.
#[tauri::command]
pub fn save_png(path: String, data: Vec<u8>) -> CmdResult<()> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if !path.to_ascii_lowercase().ends_with(".png") || !data.starts_with(&SIGNATURE) {
        return Err("That isn't a PNG picture".into());
    }
    write_chosen(&path, &data)
}

/// Write a web page the window made (the contest report) to a file the user chose, ending in .html or .htm.
#[tauri::command]
pub fn save_html(path: String, text: String) -> CmdResult<()> {
    let lower = path.to_ascii_lowercase();
    if !(lower.ends_with(".html") || lower.ends_with(".htm")) {
        return Err("Save the page as an .html file".into());
    }
    write_chosen(&path, text.as_bytes())
}

/// Write to a file the user chose in a save dialog: an absolute path, and not through a link or onto
/// anything but an ordinary file, so a picture can't be made to overwrite something else.
fn write_chosen(path: &str, data: &[u8]) -> CmdResult<()> {
    let target = std::path::Path::new(path);
    if !target.is_absolute() {
        return Err(format!("Couldn't save {path}: not a full path"));
    }
    if let Ok(meta) = std::fs::symlink_metadata(target)
        && !meta.is_file()
    {
        return Err(format!("Couldn't save {path}: it isn't an ordinary file"));
    }
    std::fs::write(target, data).map_err(|e| format!("Couldn't save {path}: {e}"))
}

/// Write a video the window recorded (the log time-lapse) to a file the user chose. The bytes come as
/// the request's raw body, not JSON (a video is megabytes), with the path, percent-encoded, in a `path`
/// header. Only a WebM, to a path ending in .webm.
#[tauri::command]
pub fn save_video(request: tauri::ipc::Request<'_>) -> CmdResult<()> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("No video came with the request".into());
    };
    let path = request
        .headers()
        .get("path")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or("No file name came with the video")?;
    const EBML: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
    if !path.to_ascii_lowercase().ends_with(".webm") || !data.starts_with(&EBML) {
        return Err("That isn't a WebM video".into());
    }
    write_chosen(&path, data)
}

/// Undo encodeURIComponent: %XX bytes back, then read as UTF-8.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where each of these calls' countries is, as (latitude, longitude), for the map of your log; none for one that isn't known.
#[tauri::command]
pub fn call_places(state: State<AppState>, calls: Vec<String>) -> Vec<Option<(f64, f64)>> {
    let cty = state.cty.guard();
    calls.iter().map(|c| cty.lookup(c).and_then(|k| cty.coords(k.dxcc))).collect()
}

#[tauri::command]
pub fn call_place(state: State<AppState>, call: String) -> Option<Place> {
    let cty = state.cty.guard();
    let c = cty.lookup(&call)?;
    cty.coords(c.dxcc).map(|(lat, lon)| Place { country: c.country, lat, lon })
}

/// A station's details: from QRZ.com, then HamQTH for what it didn't find (a call it hasn't, or the grid and address a
/// QRZ.com account without the XML subscription doesn't give); or HamQTH's alone. An error only when neither found it
/// and one went wrong.
#[tauri::command]
pub async fn qrz_lookup(state: State<'_, AppState>, call: String) -> CmdResult<Option<QrzInfo>> {
    let cfg = state.settings.guard().qrz.clone();
    if !(cfg.enabled || cfg.hamqth) || !callsign::is_plausible(&call) {
        return Ok(None);
    }
    let (mut found, mut failed) = (None, None);
    if cfg.enabled {
        match state.qrz.lookup(&cfg, &qrz_agent(), &call).await {
            Ok(info) => found = info,
            Err(e) => failed = Some(e),
        }
    }
    if cfg.hamqth && crate::hamqth::wanted_after(&found) {
        match state.hamqth.lookup(&cfg.hamqth_username, &cfg.hamqth_password, &call).await {
            Ok(info) => found = crate::hamqth::merge(found, info),
            Err(e) => failed = failed.or(Some(e)),
        }
    }
    match (found, failed) {
        (None, Some(e)) => Err(e),
        (found, _) => Ok(found),
    }
}

/// Your note about a station (VK2ABC/P's is VK2ABC's), from the database.
#[tauri::command(async)]
pub fn call_note(state: State<AppState>, call: String) -> CmdResult<Option<String>> {
    let db = state.database.guard();
    Ok(db.as_ref().ok_or("Open your database first")?.call_note(&call)?)
}

/// Keep a note about a station; an empty one removes it.
#[tauri::command(async)]
pub fn set_call_note(state: State<AppState>, call: String, note: String) -> CmdResult<()> {
    if !callsign::is_plausible(&call) {
        return Err(format!("{call} isn't a callsign"));
    }
    let db = state.database.guard();
    Ok(db.as_ref().ok_or("Open your database first")?.set_call_note(&call, &note)?)
}

/// Log in to HamQTH with `config`'s account, to check it.
#[tauri::command]
pub async fn hamqth_test(state: State<'_, AppState>, config: QrzConfig) -> CmdResult<String> {
    Ok(state.hamqth.test(&config.hamqth_username, &config.hamqth_password).await?)
}

/// The DX cluster login: its own callsign, else the station's.
pub fn cluster_login(settings: &Settings) -> String {
    let own = settings.cluster.callsign.trim();
    if own.is_empty() { settings.station.callsign.clone() } else { own.to_string() }
}

/// Save the DX cluster settings and reconnect with them.
#[tauri::command]
pub fn cluster_connect(app: AppHandle, state: State<AppState>, config: ClusterConfig) -> CmdResult<ClusterStatus> {
    let login = {
        let mut s = state.settings.guard();
        s.cluster = config.clone();
        s.save(&state.settings_path)?;
        cluster_login(&s)
    };
    state.heard.start(app.clone(), &config, &login);
    state.cluster.start(app, config, login);
    Ok(state.cluster.status())
}

/// Who hears your callsign, from the Reverse Beacon Network and PSK Reporter.
#[tauri::command]
pub fn heard_reports(state: State<AppState>) -> Vec<crate::heard::Report> {
    state.heard.reports()
}

/// Who the Reverse Beacon Network's skimmers have heard: for each spot (a call and its band), in the last ten minutes.
#[derive(Serialize)]
pub struct RbnAnswer {
    /// Listening to the RBN: without it, nothing is heard.
    on: bool,
    heard: Vec<Option<crate::heard::RbnHeard>>,
}

#[tauri::command]
pub fn rbn_heard(state: State<AppState>, spots: Vec<(String, Option<String>)>) -> RbnAnswer {
    let (on, login) = {
        let s = state.settings.guard();
        (s.cluster.rbn, cluster_login(&s))
    };
    let on = on && state.heard.status().rbn.ok;
    let cty = state.cty.guard();
    let cont_of = |c: &str| cty.lookup(c).map(|x| x.cont);
    let my_cont = cont_of(&login).unwrap_or_default();
    RbnAnswer { on, heard: state.heard.rbn_heard(&spots, 10, cont_of, &my_cont) }
}

#[tauri::command]
pub fn heard_status(state: State<AppState>) -> crate::heard::HeardStatus {
    state.heard.status()
}

#[tauri::command]
pub fn cluster_status(state: State<AppState>) -> ClusterStatus {
    state.cluster.status()
}

/// Recent spots, oldest first, for the UI to start from.
/// Ask the DX cluster for its recent spots again (`sh/dx`).
#[tauri::command]
pub fn cluster_refresh(state: State<AppState>) -> CmdResult<()> {
    state.cluster.refresh()
}

/// Spot a station to the DX cluster: `DX <freq> <call> <comment>`.
#[tauri::command]
pub fn cluster_spot(state: State<AppState>, call: String, freq_khz: f64, comment: String) -> CmdResult<String> {
    state.cluster.spot(freq_khz, &call, &comment)
}

#[tauri::command]
pub fn cluster_spots(state: State<AppState>) -> Vec<Spot> {
    state.cluster.spots()
}

fn code_lists_of(state: &AppState) -> Vec<CodeListStatus> {
    let contests = state.contests.guard();
    let mut lists: Vec<CodeListStatus> = Vec::new();
    for d in contests.iter() {
        let Some(list) = &d.number_list else { continue };
        if let Some(seen) = lists.iter_mut().find(|l| l.file == list.file) {
            seen.contests.push(d.name.clone());
            continue;
        }
        let path = contest::codes::find(&list.file, &[&state.config_dir, &state.contest_dir])
            .unwrap_or_else(|| state.config_dir.join(&list.file));
        lists.push(CodeListStatus {
            file: list.file.clone(),
            item: list.item.clone(),
            url: list.url.clone(),
            count: d.number_names.len(),
            path: path.display().to_string(),
            updated: std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .map(DateTime::<Utc>::from),
            error: d.number_list_error.clone(),
            contests: vec![d.name.clone()],
        });
    }
    lists
}

/// Check `bytes` are the code list `file`, save it with the other lookup files,
/// and start using it in the contests and the open log.
fn install_code_list(state: &AppState, file: &str, bytes: &[u8]) -> CmdResult<Vec<CodeListStatus>> {
    contest::codes::install(&state.config_dir, file, bytes)?;
    let (defs, errors) = state.load_contests();
    if let Some(log) = state.log.guard().as_mut()
        && let Some(fresh) = defs.iter().find(|d| d.id == log.def.id)
    {
        log.def.number_names = fresh.number_names.clone();
        log.def.number_list_error = fresh.number_list_error.clone();
        // Codes now on (or off) the list change what counts as a multiplier.
        log.changed();
    }
    *state.contests.guard() = defs;
    *state.contest_errors.guard() = errors;
    Ok(code_lists_of(state))
}

/// Contests' code lists, such as the VK Shires list, and whether each is there.
#[tauri::command]
pub fn code_lists(state: State<AppState>) -> Vec<CodeListStatus> {
    code_lists_of(&state)
}

/// Download the code list `file` from where its contest says it's published.
#[tauri::command]
pub async fn code_list_download(state: State<'_, AppState>, file: String) -> CmdResult<Vec<CodeListStatus>> {
    let url = code_lists_of(&state)
        .into_iter()
        .find(|l| l.file == file && !l.url.is_empty())
        .map(|l| l.url)
        .ok_or_else(|| format!("No download address for {file}"))?;
    let fail = |e: reqwest::Error| format!("Downloading {file} failed: {}", e.without_url());
    let bytes = crate::http::client()
        .get(&url)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .bytes()
        .await
        .map_err(fail)?;
    install_code_list(&state, &file, &bytes)
}

/// Use the file at `path` as the code list `file`.
#[tauri::command(async)]
pub fn code_list_import(state: State<AppState>, file: String, path: String) -> CmdResult<Vec<CodeListStatus>> {
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    install_code_list(&state, &file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Station;
    use chrono::TimeZone;

    const CTY: &str = "JA,Japan,339,AS,25,45,36.40,-138.38,-9.0,JA;\nK,United States,291,NA,5,8,37.60,91.87,5.0,K W;\n";

    #[test]
    fn a_field_computer_takes_its_own_cluster_name() {
        let mut s = Settings::default();
        s.station.callsign = "kq4wlr".into();
        assert_eq!(field_cluster_name(&s).as_deref(), Some("KQ4WLR-1"));
        s.cluster.callsign = "KQ4WLR".into();
        assert_eq!(field_cluster_name(&s).as_deref(), Some("KQ4WLR-1"));
        // A name of its own is kept.
        s.cluster.callsign = "KQ4WLR-5".into();
        assert_eq!(field_cluster_name(&s), None);
        // No callsign yet: nothing to go on.
        s = Settings::default();
        s.station.callsign = String::new();
        assert_eq!(field_cluster_name(&s), None);
    }

    fn general_log(calls: &[&str]) -> OpenLog {
        log_of("general", calls)
    }

    fn log_of(contest: &str, calls: &[&str]) -> OpenLog {
        let def = contest::load_all(None).0.into_iter().find(|d| d.id == contest).unwrap();
        let start = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let def_general = def.general;
        let setup = LogSetup {
            contest_id: def.id.clone(),
            start,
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
        let dir = std::env::temp_dir().join(format!("qsoxchange-cmd-{}-{}-{contest}", std::process::id(), calls.join("")));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.qsodb");
        let db = Database::create(&path).unwrap();
        let id = db.create_log("Test", &setup).unwrap();
        let (mut store, _, _) = db.open_log(id).unwrap();
        let mut qsos: Vec<Qso> = calls
            .iter()
            .enumerate()
            .map(|(i, c)| Qso {
                id: 0,
                time: start + chrono::Duration::minutes(i as i64),
                call: (*c).into(),
                band: "20m".into(),
                mode: if def_general { "SSB" } else { "PH" }.into(),
                freq_khz: None,
                sent_rst: "59".into(),
                sent_nr: String::new(),
                sent_locator: String::new(),
                rcvd_rst: "59".into(),
                rcvd_nr: String::new(),
                rcvd_locator: String::new(),
                operator: String::new(),
                sent_exch: String::new(),
                rcvd_exch: String::new(),
                details: Default::default(),
            })
            .collect();
        store.insert_all(&mut qsos).unwrap();
        OpenLog::new(path, id, "Test".into(), store, setup, def, qsos)
    }

    #[test]
    fn worked_in_every_log() {
        let log = general_log(&["W1AW", "JA1AA"]);
        let db = Database::open(&log.path).unwrap();
        let other = db.create_log("Other", &log.setup).unwrap();
        let (mut store, _, _) = db.open_log(other).unwrap();
        let mut q = log.qsos[1].clone();
        q.band = "40m".into();
        q.mode = "CW".into();
        q.details.lotw_rcvd = "Y".into();
        store.insert_all(std::slice::from_mut(&mut q)).unwrap();
        // A QTC isn't a contact.
        q.band = "15m".into();
        q.details.adif.insert("APP_QSOX_QTC".into(), "S".into());
        store.insert_all(std::slice::from_mut(&mut q)).unwrap();
        // The call in the other log, not the open one.
        let elsewhere = slots_of(db.call_history("JA1AA", log.log_id).unwrap());
        assert_eq!(elsewhere.iter().map(|s| (s.band.as_str(), s.class, s.need)).collect::<Vec<_>>(), [("40m", "CW", Need::Confirmed)]);
        assert_eq!(db.bands_worked(&["JA1AA".into(), "3Y0J".into()]).unwrap(), [vec!["15m".to_string(), "20m".into(), "40m".into()], vec![]]);
        assert_eq!(db.grids_worked().unwrap(), Vec::<(String, String, bool)>::new());
        let mut g = log.qsos[1].clone();
        g.rcvd_locator = "pm95vq".into();
        store.insert_all(std::slice::from_mut(&mut g)).unwrap();
        assert_eq!(db.grids_worked().unwrap(), [("PM95".to_string(), "20m".to_string(), false)]);
        assert_eq!(db.chase().unwrap(), serde_json::json!([]));
        db.set_chase(&serde_json::json!([{ "kind": "call", "call": "3Y0J" }])).unwrap();
        assert_eq!(db.chase().unwrap()[0]["call"], "3Y0J");
        assert!(db.set_chase(&serde_json::json!({})).is_err());
        let worked = worked_from(db.worked().unwrap(), &Cty::parse(CTY));
        assert_eq!(
            worked,
            vec![(291, "20m".into(), "PH", false, false), (339, "20m".into(), "PH", false, false), (339, "40m".into(), "CW", true, true)]
        );
    }

    #[test]
    fn adif_backups_follow_the_log() {
        let log = general_log(&["JA1AA", "W1AW"]);
        let dir = log.path.parent().unwrap().to_path_buf();
        let out = dir.join("adif");
        std::fs::create_dir_all(&out).unwrap();
        let state = AppState::new(&dir, &dir);
        state.settings.guard().backup.adif_folders = vec![out.display().to_string()];
        *state.database.guard() = Some(Database::open(&log.path).unwrap());
        let (file, second) = (out.join("test - 1 Test.adi"), log.qsos[1].id);
        *state.log.guard() = Some(log);
        let on_error: crate::mirror::OnError = std::sync::Arc::new(|e| panic!("{e}"));
        let mut watch = AdifWatch::default();
        let mut tick = || {
            state.write_adif_backups(&mut watch, &on_error);
            state.mirror.flush(std::time::Duration::from_secs(5));
            std::fs::read_to_string(&file).unwrap()
        };
        let text = tick();
        assert!(text.contains("JA1AA") && text.contains("W1AW"), "{text}");
        // A deleted contact leaves the file too.
        {
            let mut guard = state.log.guard();
            let log = guard.as_mut().unwrap();
            log.store.delete(second).unwrap();
            log.qsos.retain(|q| q.id != second);
        }
        let text = tick();
        assert!(text.contains("JA1AA") && !text.contains("W1AW"), "{text}");
    }

    fn ids(c: &Changed) -> (Vec<(String, bool)>, Option<i64>) {
        match c {
            Changed::Rows { rows, removed, .. } => (
                rows.iter().map(|r| (r.qso.call.clone(), r.new_dxcc)).collect(),
                *removed,
            ),
            Changed::View { .. } => panic!("expected rows"),
        }
    }

    #[test]
    fn a_new_contest_contact_sends_only_what_changed() {
        let cty = Cty::parse(CTY);
        let mut log = log_of("cqwpx-ssb", &["JA1AA", "W1AW", "JA1AA"]);
        // The third contact is a repeat of the first on the same band.
        let before = scored_by_id(&mut log, &cty);
        let mut next = log.qsos[0].clone();
        next.id = 0;
        next.call = "W1AW".into();
        next.time += chrono::Duration::minutes(30);
        let mut all = vec![next];
        log.store.insert_all(&mut all).unwrap();
        log.qsos.push(all.remove(0));
        log.changed();
        let (rows, score) = scored_changes(&mut log, &cty, &before, None);
        // Only the new contact comes back: nothing earlier changed.
        assert_eq!(rows.len(), 1, "{:?}", rows.iter().map(|r| &r.qso.call).collect::<Vec<_>>());
        assert!(rows[0].result.dupe);
        // The earlier rows with the changes applied are what a whole new scoring gives.
        let fresh = log.evaluation(&cty).clone();
        for (q, r) in log.qsos.iter().zip(&fresh.results) {
            let sent = rows.iter().find(|row| row.qso.id == q.id).map(|row| &row.result).or(before.get(&q.id));
            assert_eq!(sent, Some(r), "{}", q.call);
        }
        assert_eq!(score.qsos, fresh.score.qsos);
        assert_eq!(score.total, fresh.score.total);
    }

    #[test]
    fn deleting_a_contest_contact_sends_the_contacts_it_changed() {
        let cty = Cty::parse(CTY);
        // The second JA1AA is a dupe; deleting the first makes it count.
        let mut log = log_of("cqwpx-ssb", &["JA1AA", "JA1AA"]);
        let before = scored_by_id(&mut log, &cty);
        let first = log.qsos[0].id;
        log.qsos.retain(|q| q.id != first);
        log.changed();
        let (rows, score) = scored_changes(&mut log, &cty, &before, None);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].result.dupe);
        assert_eq!(score.qsos, 1);
    }

    #[test]
    fn qtcs_are_offered_once_and_limited_to_ten_a_station() {
        let cty = Cty::parse("DL,Germany,230,EU,14,28,51.00,-10.00,-1.0,DL DA DB;\nG,England,223,EU,14,27,52.77,1.47,0.0,G M;\nVK,Australia,150,OC,30,59,-23.70,-132.33,-10.0,VK AX;\n");
        let calls = ["DL1AAA", "DL2BBB", "G3CCC", "DL4DDD", "DL5EEE"];
        let mut log = log_of("wae-ssb", &calls);
        for (i, q) in log.qsos.iter_mut().enumerate() {
            q.band = "20m".into();
            q.rcvd_nr = (i + 1).to_string();
        }
        log.setup.station.callsign = "VK2YI".into();
        let offer = qtc_offer_for(&mut log, &cty, "DL1AAA");
        // Everything except the station itself; the first series; room for ten.
        assert_eq!(offer.eligible.iter().map(|c| c.call.as_str()).collect::<Vec<_>>(), ["DL2BBB", "G3CCC", "DL4DDD", "DL5EEE"]);
        assert_eq!((offer.series, offer.allowance), (1, 10));
        // Two contacts reported to DL1AAA: they're not offered again, and the next series is 2.
        let ids = [offer.eligible[0].id, offer.eligible[1].id];
        let mut rows = build_qtc_rows(&offer, &ids, "DL1AAA", "20m", "PH", None, Utc::now()).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].details.adif["APP_QSOX_QTC_SERIES"], "1/2");
        assert_eq!((rows[0].details.adif["APP_QSOX_QTC_CALL"].as_str(), rows[0].details.adif["APP_QSOX_QTC_SERIAL"].as_str()), ("DL2BBB", "2"));
        log.store.insert_all(&mut rows).unwrap();
        log.qsos.extend(rows);
        log.changed();
        let again = qtc_offer_for(&mut log, &cty, "DL1AAA");
        assert_eq!((again.series, again.allowance), (2, 8));
        assert_eq!(again.eligible.iter().map(|c| c.call.as_str()).collect::<Vec<_>>(), ["DL4DDD", "DL5EEE"]);
        // Another station is offered the unreported contacts, and has its full allowance.
        let other = qtc_offer_for(&mut log, &cty, "DL4DDD");
        assert_eq!((other.series, other.allowance), (2, 10));
        assert_eq!(other.eligible.iter().map(|c| c.call.as_str()).collect::<Vec<_>>(), ["DL1AAA", "DL5EEE"]);
        // A reported contact, or too many, is refused.
        assert!(build_qtc_rows(&again, &[ids[0]], "DL1AAA", "20m", "PH", None, Utc::now()).is_err());
        assert!(build_qtc_rows(&again, &[], "DL1AAA", "20m", "PH", None, Utc::now()).is_err());
        // The log shows a QTC as one, with what it reports; a contact has no such view.
        let view = qtc_view(log.qsos.iter().find(|q| q.details.adif.contains_key("APP_QSOX_QTC")).unwrap()).unwrap();
        assert_eq!((view.direction.as_str(), view.series.as_str(), view.call.as_str(), view.serial.as_str()), ("S", "1/2", "DL2BBB", "2"));
        assert!(qtc_view(&log.qsos[0]).is_none());
        // The QTCs score as points, and aren't contacts.
        let e = log.evaluation(&cty).clone();
        assert_eq!((e.score.qsos, e.score.qtcs), (5, 2));
    }

    #[test]
    fn decodes_a_percent_encoded_path() {
        assert_eq!(percent_decode("C%3A%5CUsers%5Ce%5CVideos%5Clog.webm"), r"C:\Users\e\Videos\log.webm");
        // Non-ASCII, as encodeURIComponent writes it (UTF-8 bytes).
        assert_eq!(percent_decode("caf%C3%A9.webm"), "café.webm");
        // A stray % is left as it is.
        assert_eq!(percent_decode("100%.webm"), "100%.webm");
    }

    #[test]
    fn several_contacts_are_deleted_at_once_and_stay_in_the_file() {
        let log = general_log(&["JA1AA", "JA2BB", "W1AW", "K1ZZ"]);
        let ids: Vec<i64> = log.qsos.iter().map(|q| q.id).collect();
        log.store.delete_many(&ids[1..3]).unwrap();
        let left: Vec<String> = log.store.qsos().unwrap().into_iter().map(|q| q.call).collect();
        assert_eq!(left, ["JA1AA", "K1ZZ"]);
    }

    #[test]
    fn countries_are_stored_once() {
        let cty = Cty::parse(CTY);
        let mut log = general_log(&["JA1AA", "W1AW", "ZZ9ZZ"]);
        // ZZ9ZZ is in no country, so it stays unknown.
        assert_eq!(log.fill_in_countries(&cty).unwrap(), 2);
        assert_eq!(log.fill_in_countries(&cty).unwrap(), 0);
        let reopened = log.store.qsos().unwrap();
        let stored: Vec<Option<u32>> = reopened.iter().map(|q| q.details.dxcc).collect();
        assert_eq!(stored, vec![Some(339), Some(291), None]);
    }

    #[test]
    fn deleting_moves_the_new_badge() {
        let cty = Cty::parse(CTY);
        let mut log = general_log(&["JA1AA", "JA2BB", "W1AW"]);
        log.fill_in_countries(&cty).unwrap();
        let before = first_of_country(&log, &cty);
        let first = log.qsos[0].id;
        log.qsos.retain(|q| q.id != first);
        // JA2BB is now the first Japan contact; W1AW is unchanged and not sent.
        let (rows, removed) = ids(&changed_rows(&log, &cty, &before, None, Some(first)));
        assert_eq!(rows, vec![("JA2BB".to_string(), true)]);
        assert_eq!(removed, Some(first));
    }

    #[test]
    fn editing_a_call_sends_the_rows_it_changes() {
        let cty = Cty::parse(CTY);
        let mut log = general_log(&["W1AW", "JA1AA", "W2XX"]);
        log.fill_in_countries(&cty).unwrap();
        let before = first_of_country(&log, &cty);
        // W1AW becomes a Japanese call: it's now the first Japan contact, JA1AA
        // loses its NEW badge and W2XX gains the United States one.
        let id = log.qsos[0].id;
        log.qsos[0].call = "JA9ZZ".into();
        log.qsos[0].details.dxcc = Some(339);
        let (rows, _) = ids(&changed_rows(&log, &cty, &before, Some(id), None));
        assert_eq!(
            rows,
            vec![("JA9ZZ".to_string(), true), ("JA1AA".to_string(), false), ("W2XX".to_string(), true)]
        );
    }

    #[test]
    fn scoring_is_kept_until_the_log_changes() {
        let mut log = general_log(&["JA1AA"]);
        assert_eq!(log.evaluation(&Cty::default()).score.qsos, 1);
        log.qsos.push(log.qsos[0].clone());
        // Still the kept scoring until told the log changed.
        assert_eq!(log.evaluation(&Cty::default()).score.qsos, 1);
        log.changed();
        assert_eq!(log.evaluation(&Cty::default()).score.qsos, 2);
    }

    #[test]
    fn a_hunted_zlota_place_or_bunker_goes_in_sig() {
        let mut adif = std::collections::BTreeMap::new();
        set_hunted_parks(&mut adif, &["ZLH/WK-008".into()]);
        assert_eq!((adif.get("SIG").map(String::as_str), adif.get("SIG_INFO").map(String::as_str)), (Some("ZLOTA"), Some("ZLH/WK-008")));
        assert!(!adif.contains_key("POTA_REF"), "not taken for a POTA park");
        assert_eq!(hunted_parks(&adif), ["ZLH/WK-008"]);
        set_hunted_parks(&mut adif, &["B/G-2055".into()]);
        assert_eq!((adif.get("SIG").map(String::as_str), adif.get("SIG_INFO").map(String::as_str)), (Some("WWBOTA"), Some("B/G-2055")));
        // With a POTA park too, POTA's has SIG, as before.
        set_hunted_parks(&mut adif, &["NZ-0053".into(), "ZLP/WC-0145".into()]);
        assert_eq!((adif.get("SIG").map(String::as_str), adif.get("POTA_REF").map(String::as_str)), (Some("POTA"), Some("NZ-0053")));
    }

    #[test]
    fn spotting_yourself_on_the_cluster_names_every_park() {
        let spot = |r: &str, spotter: &str| crate::parks::SelfSpot {
            activator: "vk2yi".into(),
            spotter: spotter.into(),
            reference: r.into(),
            freq_khz: 14244.0,
            mode: "SSB".into(),
            comment: "cq cq".into(),
        };
        let (freq, call, comment) = cluster_self_spot(&[spot("AU-1961", ""), spot("VKFF-0195", "")]).unwrap();
        assert_eq!((freq, call.as_str(), comment.as_str()), (14244.0, "VK2YI", "POTA AU-1961 VKFF-0195 cq cq"));
        // A long comment is cut to the cluster's 30 characters.
        let mut long = spot("AU-1961", "");
        long.comment = "calling CQ on 20m all afternoon".into();
        assert_eq!(cluster_self_spot(&[long]).unwrap().2.chars().count(), 30);
        // Another activator's spot (the spot box) isn't sent this way, nor none at all.
        assert!(cluster_self_spot(&[spot("AU-1961", "VK3ABC")]).is_none());
        assert!(cluster_self_spot(&[]).is_none());
    }

    #[test]
    fn a_wrong_imported_country_is_put_right_in_the_edit_window() {
        let cty = Cty::parse(
            "VK,Australia,150,OC,30,59,-23.70,-132.33,-10.0,VK;\nA3,Tonga,160,OC,32,62,-21.22,175.13,-13.0,A3;\n",
        );
        let template = general_log(&["A35TV"]).qsos.remove(0);
        // HRD Logbook's import (#54): A35TV as Australia, with Australia's zones.
        let mut q = Qso {
            call: "A35TV".into(),
            details: crate::model::QsoDetails {
                dxcc: Some(150),
                adif: [("COUNTRY", "Australia"), ("CQZ", "30"), ("ITUZ", "59"), ("CONT", "OC"), ("NAME", "Tevita")]
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                ..Default::default()
            },
            ..template
        };
        assert_eq!(country_of(&cty, &q).map(|c| (c.country, c.cqz)), Some(("Australia".into(), 30)));
        set_country(&mut q.details, 160, &cty, &q.call).unwrap();
        // Tonga, with Tonga's zones: the imported ones were Australia's.
        assert_eq!(country_of(&cty, &q).map(|c| (c.country, c.cqz, c.ituz)), Some(("Tonga".into(), 32, 62)));
        assert!(!q.details.adif.contains_key("COUNTRY") && !q.details.adif.contains_key("CQZ"));
        assert_eq!(q.details.adif.get("NAME").map(String::as_str), Some("Tevita"), "the rest is kept");
        // Back to the call's own (0), and a number the file doesn't know is refused.
        q.details.dxcc = Some(150);
        set_country(&mut q.details, 0, &cty, &q.call).unwrap();
        assert_eq!(q.details.dxcc, Some(160));
        assert!(set_country(&mut q.details, 999, &cty, &q.call).unwrap_err().starts_with("Country"));
    }

    #[test]
    fn a_contacts_zones_come_from_its_call_then_its_own_fields() {
        let cty = Cty::parse("VK,Australia,150,OC,30,59,-23.70,-132.33,-10.0,VK VK6(29)[58];\n");
        let template = general_log(&["VK2ZZ"]).qsos.remove(0);
        let qso = |call: &str, adif: &[(&str, &str)]| Qso {
            call: call.into(),
            details: crate::model::QsoDetails {
                dxcc: Some(150),
                adif: adif.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                ..Default::default()
            },
            ..template.clone()
        };
        let zones = |q: &Qso| country_of(&cty, q).map(|c| (c.cqz, c.ituz));
        // A stored DXCC number no longer loses the prefix's zones.
        assert_eq!(zones(&qso("VK6ABC", &[])), Some((29, 58)));
        assert_eq!(zones(&qso("VK2ABC", &[])), Some((30, 59)));
        // The contact's own zones win, and nonsense ones are ignored.
        assert_eq!(zones(&qso("VK2ABC", &[("CQZ", "29"), ("ITUZ", "58")])), Some((29, 58)));
        assert_eq!(zones(&qso("VK2ABC", &[("CQZ", "41"), ("ITUZ", "x")])), Some((30, 59)));
        // A call the file places elsewhere keeps the stored country.
        assert_eq!(country_of(&cty, &qso("JA1AA", &[])).map(|c| (c.dxcc, c.cqz)), Some((150, 30)));
    }

    #[test]
    fn award_places_come_from_the_contacts_adif_fields() {
        assert_eq!(iota_ref("oc-001"), "OC-001");
        assert_eq!(iota_ref("OC001"), "OC-001");
        assert_eq!(iota_ref("eu-5"), "EU-005");
        for bad in ["", "XX-001", "OC-0000", "OC-000", "OC", "ÖC-001", "OÜ1"] {
            assert_eq!(iota_ref(bad), "", "{bad}");
        }
        let mut q = general_log(&["W1AW"]).qsos.remove(0);
        q.details.adif.insert("STATE".into(), " ct ".into());
        q.details.adif.insert("IOTA".into(), "na-046".into());
        let p = places(&q);
        assert_eq!((p.state.as_str(), p.iota.as_str()), ("CT", "NA-046"));
        q.details.adif.insert("STATE".into(), "Connecticut".into());
        assert_eq!(places(&q).state, "", "only a code");
    }

    #[test]
    fn a_contacts_state_and_iota_from_a_lookup_or_an_edit() {
        // A call of its own: each test's log is a file named after its calls.
        let log = general_log(&["K1ZZ"]);
        let draft = |state: &str, iota: &str| {
            draft_qso(&log, &QsoInput { call: "W1AW".into(), band: "20m".into(), mode: "SSB".into(), state: state.into(), iota: iota.into(), ..Default::default() })
        };
        let q = draft("ct", "na-46");
        assert_eq!((q.details.adif["STATE"].as_str(), q.details.adif["IOTA"].as_str()), ("CT", "NA-046"));
        // A lookup's odd value is left out, not refused.
        assert!(draft("Connecticut", "").details.adif.is_empty());

        let mut adif = std::collections::BTreeMap::from([("STATE".to_string(), "CT".to_string()), ("CNTY".to_string(), "CT,HARTFORD".to_string())]);
        set_places(&mut adif, &PlaceEdit { state: "ma".into(), iota: "oc001".into(), ..Default::default() }).unwrap();
        assert_eq!((adif["STATE"].as_str(), adif["IOTA"].as_str(), adif["CNTY"].as_str()), ("MA", "OC-001", "CT,HARTFORD"));
        set_places(&mut adif, &PlaceEdit::default()).unwrap();
        assert!(!adif.contains_key("STATE") && !adif.contains_key("IOTA"), "blank clears them");
        // Typed: a mistake is said, and nothing changes.
        assert!(set_places(&mut adif, &PlaceEdit { state: "M4".into(), ..Default::default() }).unwrap_err().starts_with("State"));
        assert!(set_places(&mut adif, &PlaceEdit { iota: "XX-1".into(), ..Default::default() }).unwrap_err().starts_with("IOTA"));
    }

    #[test]
    fn a_field_computer_leaves_the_uploads_to_its_main_logger() {
        let dir = std::env::temp_dir().join(format!("qsox-sends-home-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(&dir, &dir);
        assert!(!sends_home(&state), "no database open");
        let db = Database::create(&dir.join("laptop.qsodb")).unwrap();
        *state.database.guard() = Some(db);
        assert!(!sends_home(&state), "a computer that isn't paired uploads as it logs, as before");
        let (key, _) = crate::handoff::new_key().unwrap();
        crate::handoff::set_paired_with(
            state.database.guard().as_ref().unwrap(),
            &crate::handoff::PairedWith {
                desktop_id: String::new(),
                desktop_name: String::new(),
                device_name: "Field laptop".into(),
                key,
                address: String::new(),
                desktop_key: String::new(),
                paired: "2026-12-26T00:00:00Z".into(),
            },
        )
        .unwrap();
        assert!(sends_home(&state), "paired, even by file: the main logger uploads");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_park_activation_shares_its_upload_files_and_the_whole_log() {
        let dir = std::env::temp_dir().join(format!("qsox-share-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cty.csv"), CTY).unwrap();
        let state = AppState::new(&dir, &dir);
        let setup: LogSetup = serde_json::from_str(
            r#"{"contest_id":"pota","start":"2026-12-15T00:00:00Z","station":{"callsign":"VK2YI"},"sent_number":"AU-1961, VKFF-0195"}"#,
        )
        .unwrap();
        let db = Database::create(&dir.join("t.qsodb")).unwrap();
        let id = db.create_log("AU-1961, VKFF-0195 2026-12-15", &setup).unwrap();
        start_log(&state, &db, id).unwrap();
        assert!(files_to_share(&state).is_err(), "nothing to share before a contact");
        let input = QsoInput { call: "W4AAA".into(), band: "20m".into(), mode: "SSB".into(), sent_rst: "59".into(), rcvd_rst: "59".into(), ..Default::default() };
        log_qso_inner(&state, None, input, None, true).unwrap();
        let (_, files) = files_to_share(&state).unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        // One for POTA's park, one for the WWFF reference, and the whole log.
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.iter().any(|n| n.contains("AU-1961")) && names.iter().any(|n| n.contains("VKFF-0195")), "{names:?}");
        assert_eq!(*names.last().unwrap(), "AU-1961_VKFF-0195_2026-12-15.adi");
        assert!(files.last().unwrap().1.contains("W4AAA"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn settings_saved_from_a_page_loaded_before_the_database_keep_it() {
        let dir = std::env::temp_dir().join(format!("qsox-keep-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(&dir, &dir);
        // The page loaded its settings at start, with no database yet; then one was made.
        let mut page = state.settings.guard().clone();
        state.remember_database(&dir.join("QSOXchange.qsodb"));
        page.station.callsign = "VK2YI".into();
        keep_app_owned(&state, &mut page);
        assert_eq!(page.database, Some(dir.join("QSOXchange.qsodb").display().to_string()));
        assert_eq!(page.station.callsign, "VK2YI", "the page's own changes stay");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_activation_logs_new_rows_are_checked_for_dupes_and_warnings() {
        for (contest, mine, theirs, warning) in [("pota", "US-0034", "", ""), ("sota", "W4C/CM-001", "Mt Mitchell", "not a summit reference")] {
            let dir = std::env::temp_dir().join(format!("qsox-activation-rows-{}-{contest}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("cty.csv"), CTY).unwrap();
            let state = AppState::new(&dir, &dir);
            let setup: LogSetup = serde_json::from_str(&format!(
                r#"{{"contest_id":"{contest}","start":"2026-12-15T00:00:00Z","station":{{"callsign":"KQ4WLR"}},"sent_number":"{mine}"}}"#
            ))
            .unwrap();
            let db = Database::create(&dir.join("t.qsodb")).unwrap();
            let id = db.create_log("Test", &setup).unwrap();
            start_log(&state, &db, id).unwrap();
            let input = |call: &str, rcvd: &str| QsoInput {
                call: call.into(),
                band: "20m".into(),
                mode: "SSB".into(),
                sent_rst: "59".into(),
                rcvd_rst: "59".into(),
                rcvd_exch: rcvd.into(),
                ..Default::default()
            };
            let rows = |l: Logged| match l {
                Logged::Delta { rows, .. } => serde_json::to_value(&rows).unwrap(),
                Logged::Row { row } => serde_json::json!([row]),
                Logged::View { view } => serde_json::from_str(view.qsos.get()).unwrap(),
            };
            let newest = |v: serde_json::Value| v.as_array().unwrap().iter().max_by_key(|r| r["id"].as_i64()).cloned().unwrap();
            // Sent back scored, it still has its country, and is the first with it.
            let first = newest(rows(log_qso_inner(&state, None, input("W4AAA", ""), None, true).unwrap()));
            assert_eq!((first["country"].as_str(), first["new_dxcc"].as_bool()), (Some("United States"), Some(true)), "{contest}: {first}");
            // The same station on the same band and mode that day: a dupe, shown as soon as it's logged.
            let again = newest(rows(log_qso_inner(&state, None, input("W4AAA", ""), None, true).unwrap()));
            assert_eq!(again["dupe"], true, "{contest}: {again}");
            // And said as it's typed, before it's logged a third time; on another band it counts.
            assert!(check_qso_inner(&state, input("W4AAA", "")).unwrap().result.dupe, "{contest}");
            assert!(!check_qso_inner(&state, QsoInput { band: "40m".into(), ..input("W4AAA", "") }).unwrap().result.dupe, "{contest}");
            if !warning.is_empty() {
                let odd = newest(rows(log_qso_inner(&state, None, input("K4BBB", theirs), None, true).unwrap()));
                assert!(odd["warning"].as_str().unwrap_or_default().contains(warning), "{contest}: {odd}");
            }
        }
    }

    #[test]
    fn spots_in_a_contest_are_judged_as_dupes_new_mults_or_contacts_that_count() {
        let dir = std::env::temp_dir().join(format!("qsox-spot-status-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cty.csv"), CTY).unwrap();
        let state = AppState::new(&dir, &dir);
        let setup: LogSetup =
            serde_json::from_str(r#"{"contest_id":"cqwpx-ssb","start":"2026-12-15T00:00:00Z","station":{"callsign":"W1AW"}}"#).unwrap();
        let db = Database::create(&dir.join("t.qsodb")).unwrap();
        let id = db.create_log("WPX", &setup).unwrap();
        start_log(&state, &db, id).unwrap();
        let input = |call: &str| QsoInput {
            call: call.into(),
            band: "20m".into(),
            mode: "PH".into(),
            time: Some("2026-12-15T01:00:00Z".parse().unwrap()),
            sent_rst: "59".into(),
            rcvd_rst: "59".into(),
            rcvd_nr: "1".into(),
            ..Default::default()
        };
        log_qso_inner(&state, None, input("JA1ABC"), None, true).unwrap();
        // Spots come in the cluster's everyday modes (SSB), or none at all.
        let later = |call: &str, mode: &str| QsoInput {
            time: Some("2026-12-15T02:00:00Z".parse().unwrap()),
            mode: mode.into(),
            ..input(call)
        };
        let got = spot_status_inner(&state, vec![later("JA1ABC", "SSB"), later("JA1XYZ", "SSB"), later("JA2XYZ", "")]).unwrap();
        assert!(got.iter().all(|s| !s.invalid), "phone spots count in a phone contest: {got:?}");
        // Worked already on 20m: a dupe.
        assert!(got[0].dupe, "{:?}", got[0]);
        // A new station with a prefix already worked (JA1): it counts, but isn't a new multiplier.
        assert!(!got[1].dupe && !got[1].new_mult && got[1].points > 0.0, "{:?}", got[1]);
        // JA2 is a prefix not worked yet: a new multiplier.
        assert!(!got[2].dupe && got[2].new_mult && got[2].mult == "JA2", "{:?}", got[2]);
    }

    #[test]
    fn a_chased_summit_is_kept_in_the_adif_and_read_back() {
        let mut adif = std::collections::BTreeMap::new();
        set_places(&mut adif, &PlaceEdit { summit: "w4c/cm001".into(), ..Default::default() }).unwrap();
        assert_eq!(adif["SOTA_REF"], "W4C/CM-001");
        assert_eq!(chased_summit(&adif), "W4C/CM-001");
        assert!(set_places(&mut adif, &PlaceEdit { summit: "Mt Mitchell".into(), ..Default::default() }).unwrap_err().starts_with("Summit"));
        set_places(&mut adif, &PlaceEdit::default()).unwrap();
        assert!(!adif.contains_key("SOTA_REF"), "blank clears it");
        // From another logger: SIG SOTA with SIG_INFO.
        let imported = std::collections::BTreeMap::from([("SIG".to_string(), "sota".to_string()), ("SIG_INFO".to_string(), "VK2/HU-093".to_string())]);
        assert_eq!(chased_summit(&imported), "VK2/HU-093");
    }

    #[test]
    fn a_hunted_park_is_kept_in_the_adif_and_read_back() {
        let mut adif = std::collections::BTreeMap::new();
        // A POTA park and a WWFF reference (a two-fer): POTA takes SIG, WWFF its own field.
        set_places(&mut adif, &PlaceEdit { park: "au1961, vkff0195".into(), ..Default::default() }).unwrap();
        assert_eq!(
            (adif["POTA_REF"].as_str(), adif["SIG"].as_str(), adif["SIG_INFO"].as_str(), adif["WWFF_REF"].as_str()),
            ("AU-1961", "POTA", "AU-1961", "VKFF-0195")
        );
        assert_eq!(hunted_parks(&adif), ["AU-1961", "VKFF-0195"]);
        // A WWFF reference alone takes SIG too.
        set_places(&mut adif, &PlaceEdit { park: "VKFF-0232".into(), ..Default::default() }).unwrap();
        assert_eq!((adif["SIG"].as_str(), adif["SIG_INFO"].as_str()), ("WWFF", "VKFF-0232"));
        assert!(!adif.contains_key("POTA_REF"));
        // From another logger: SIG_INFO alone, when SIG says POTA.
        let imported = std::collections::BTreeMap::from([("SIG".to_string(), "pota".to_string()), ("SIG_INFO".to_string(), "US-0001".to_string())]);
        assert_eq!(hunted_parks(&imported), ["US-0001"]);
        // Blank clears them, and leaves another SIG (SOTA, say) alone.
        let mut other = std::collections::BTreeMap::from([("SIG".to_string(), "SOTA".to_string())]);
        set_places(&mut other, &PlaceEdit::default()).unwrap();
        assert_eq!(other.get("SIG").map(String::as_str), Some("SOTA"));
        set_places(&mut adif, &PlaceEdit::default()).unwrap();
        assert!(hunted_parks(&adif).is_empty() && !adif.contains_key("SIG"));
        assert!(set_places(&mut adif, &PlaceEdit { park: "park".into(), ..Default::default() }).unwrap_err().starts_with("Park"));
    }

    /// Every contest in real N1MM+ databases, imported as Log › Import does and scored, against N1MM's own points and
    /// multipliers, contact by contact. Run by hand:
    /// `QSOX_S3DB=folder QSOX_CTY=cty.csv cargo test n1mm_databases -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn n1mm_databases() {
        let (Ok(folder), Ok(cty)) = (std::env::var("QSOX_S3DB"), std::env::var("QSOX_CTY")) else {
            println!("QSOX_S3DB and QSOX_CTY are needed");
            return;
        };
        let mut files: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("s3db"))).collect();
        files.sort();
        for file in files {
            let contests = match crate::n1mm::read(&file, &std::env::temp_dir()) {
                Ok(c) => c,
                Err(e) => {
                    println!("{}: {e}", file.display());
                    continue;
                }
            };
            for c in contests.into_iter().filter(|c| !c.records.is_empty()) {
                let dir = std::env::temp_dir().join(format!("qsox-n1mm-{}-{}", std::process::id(), rand_suffix()));
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::copy(&cty, dir.join("cty.csv")).unwrap();
                let state = AppState::new(&dir, &dir);
                *state.database.guard() = Some(Database::create(&dir.join("t.qsodb")).unwrap());
                let label = format!("{} / {} ({} contacts)", file.file_name().unwrap().to_string_lossy(), c.name, c.records.len());
                let done = match log_from_records(&state, b"", &c.records, c.station_call.clone(), c.cq_zone.clone(), c.sent_exchange.clone()) {
                    Ok(d) => d,
                    Err(e) => {
                        println!("\n{label}\n  not imported: {e}");
                        std::fs::remove_dir_all(&dir).ok();
                        continue;
                    }
                };
                let guard = state.log.guard();
                let log = guard.as_ref().unwrap();
                let eval = contest::engine::evaluate(&log.def, &log.setup, &log.qsos, &state.cty.guard());
                // N1MM's figures for each contact, by call and time to the second.
                let key = |call: &str, t: &str| format!("{}|{}", call.to_ascii_uppercase(), t);
                let theirs: std::collections::HashMap<String, (f64, u32)> = c
                    .records
                    .iter()
                    .filter(|r| !r.contains_key("APP_QSOX_QTC"))
                    .map(|r| {
                        let g = |k: &str| r.get(k).cloned().unwrap_or_default();
                        let m = |k: &str| u32::from(g(k).parse::<i64>().unwrap_or(0) > 0);
                        (key(&g("CALL"), &format!("{}{}", g("QSO_DATE"), g("TIME_ON"))), (g("APP_N1MM_POINTS").parse().unwrap_or(0.0), m("APP_N1MM_MULT1") + m("APP_N1MM_MULT2")))
                    })
                    .collect();
                let (mut n1_points, mut n1_mults, mut our_points, mut our_mults, mut matched) = (0.0, 0u32, 0.0, 0u32, 0usize);
                let mut differ = Vec::new();
                for (q, r) in log.qsos.iter().zip(&eval.results) {
                    if crate::contest::engine::qtc_series(q).is_some() {
                        continue;
                    }
                    let Some(&(p, m)) = theirs.get(&key(&q.call, &q.time.format("%Y%m%d%H%M%S").to_string())) else { continue };
                    matched += 1;
                    n1_points += p;
                    n1_mults += m;
                    let ours = if r.dupe || r.invalid.is_some() { 0.0 } else { r.points };
                    our_points += ours;
                    our_mults += r.new_mults;
                    if (ours - p).abs() > 0.001 || r.new_mults != m {
                        differ.push(format!(
                            "{} {} {} {}: N1MM {p} pts {m} mult, ours {ours} pts {} mult{}",
                            q.time.format("%m-%d %H:%M"),
                            q.band,
                            q.call,
                            q.rcvd_exch,
                            r.new_mults,
                            r.invalid.as_ref().or(r.warning.as_ref()).map_or(String::new(), |w| format!(" ({w})"))
                        ));
                    }
                }
                println!("\n{label} -> {} ({}), sent {:?}, {:?}", done.contest, log.def.id, log.setup.sent_number, done.summary);
                println!(
                    "  {} imported, {matched} matched. Points: N1MM {n1_points}, ours {our_points}. Mults: N1MM {n1_mults}, ours {our_mults}. Score ours {}. {} differ",
                    log.qsos.len(),
                    eval.score.total,
                    differ.len()
                );
                for d in differ.iter().take(8) {
                    println!("    {d}");
                }
                drop(guard);
                std::fs::remove_dir_all(&dir).ok();
            }
        }
    }

    fn rand_suffix() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        N.fetch_add(1, Ordering::Relaxed)
    }
}
