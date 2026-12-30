//! Parks: what a POTA park or WWFF reference is and where (its name, type, state, position and grid square), and
//! a small map around it, kept on this computer so they're there in the field, out of reach of the internet.
//!
//! - Looked up online when a park log is set up or opened with a connection: POTA's from api.pota.app, WWFF's
//!   from GMA (gma.rocks), which keeps WWFF's directory. Kept in `parks/parks.json`.
//! - The map: OpenStreetMap's tiles around the park (3 × 3 at zoom 12, about 25 km across at 34° south), kept in
//!   `parks/tiles`. OpenStreetMap asks for a few tiles at a time and an app that says who it is, as here.
//! - POTA's whole list of parks (pota.app/all_parks_ext.csv, about 10 MB), downloaded weekly like the country file,
//!   so any park typed for a park-to-park contact is named offline. WWFF's (25 MB, slowly) isn't.
//! - AUSParks' list (AUS-0133), built in from its directory's CSV export, and replaced by a newer one when loaded
//!   from a file (`parks/ausparks.csv`). AUSParks has no lookup online, so its parks come from the list alone.

use crate::contest::rules;
use crate::lock::LockExt;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const POTA_LIST_URL: &str = "https://pota.app/all_parks_ext.csv";
/// VKFF's parks (WWFF in Australia), from ParksnPeaks: names and positions.
pub const VKFF_LIST_URL: &str = "https://parksnpeaks.org/api/assets?asset_type=wwff%20park";
/// SiOTA's silos, from ParksnPeaks likewise: codes, names and positions.
pub const SIOTA_LIST_URL: &str = "https://parksnpeaks.org/api/assets?asset_type=silo";
/// ZLOTA's places (ontheair.nz): New Zealand's parks, islands, huts, lakes, lighthouses and volcanoes, about 8,000.
pub const ZLOTA_LIST_URL: &str = "https://ontheair.nz/api/assets/";
/// ZLOTA's spots: the activators on the air now, from ontheair.nz.
const ZLOTA_SPOTS_URL: &str = "https://ontheair.nz/api/spots/";
/// WWBOTA's spots (World Wide Bunkers On The Air): bunkers on the air now, from the last hour.
const WWBOTA_SPOTS_URL: &str = "https://api.wwbota.org/spots/?age=1";
/// Where a WWBOTA spot is posted (no account needed).
const WWBOTA_SPOT_URL: &str = "https://api.wwbota.org/spots/";
/// AUSParks' active parks: what its directory's Download CSV gives with no filters, in the same form as the one built in.
pub const AUSPARKS_LIST_URL: &str = "https://ausparks.com/parks.php?status=active&download=csv";
const POTA_SPOT_URL: &str = "https://api.pota.app/spot/";
const POTA_SPOTS_URL: &str = "https://api.pota.app/spot/activator";
const PNP_SPOTS_URL: &str = "https://parksnpeaks.org/api/spots";
const PNP_SPOT_URL: &str = "https://parksnpeaks.org/api/spots";
const POTA_PARK_URL: &str = "https://api.pota.app/park/";
/// POTA's spots of an activation so far, people's and the Reverse Beacon Network's: /{call}/{park}.
const POTA_SPOT_HISTORY_URL: &str = "https://api.pota.app/spot/comments/";
const WWFF_REF_URL: &str = "https://www.gma.rocks/api/ref/?";
const TILE_URL: &str = "https://tile.openstreetmap.org";
pub const MAP_ZOOM: u32 = 12;
/// The map of the area around you in a new park log: one step out (about 50 km across), so the parks near you
/// (within 25 km) fit on it.
pub const AREA_ZOOM: u32 = 11;
const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParkInfo {
    pub reference: String,
    /// "POTA", "WWFF", "AUSPARKS", "SIOTA", "ZLOTA", "WWBOTA" or "SOTA" (a summit, from ParksnPeaks).
    pub program: String,
    pub name: String,
    /// "National Park", where the program says.
    pub kind: String,
    /// The state or region: "AU-NSW", "New South Wales".
    pub location: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub grid: String,
    pub website: String,
}

/// The map around a park: its tiles (PNG, as base64), each one's place in the 3 × 3, and where the park is on it
/// (0 to 1 across and down).
#[derive(Debug, Clone, Serialize)]
pub struct ParkMap {
    pub tiles: Vec<MapTile>,
    pub x: f64,
    pub y: f64,
    /// The map's top left corner in world pixels at `zoom`, so anywhere else (you, say) can be put on it too.
    pub left: f64,
    pub top: f64,
    pub zoom: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapTile {
    pub col: u32,
    pub row: u32,
    pub png: String,
}

/// The downloaded POTA list: how many parks, and when.
#[derive(Debug, Clone, Serialize)]
pub struct ListStatus {
    pub count: usize,
    pub updated: Option<String>,
    /// SiOTA's silos (counted in `count` too): none until their list is fetched, which an older copy hadn't.
    #[serde(default)]
    pub silos: usize,
    /// ZLOTA's places (counted in `count` too): none until their list is fetched.
    #[serde(default)]
    pub zlota: usize,
}

pub struct Parks {
    dir: PathBuf,
    /// Parks looked up online, by reference.
    known: Mutex<BTreeMap<String, ParkInfo>>,
    /// POTA's whole list, read from its file the first time it's wanted.
    list: Mutex<Option<Arc<HashMap<String, ParkInfo>>>>,
    /// VKFF's list, likewise.
    vkff: Mutex<Option<Arc<HashMap<String, ParkInfo>>>>,
    /// AUSParks' list: the one loaded from a file, else the one built in.
    aus: Mutex<Option<Arc<HashMap<String, ParkInfo>>>>,
    /// SiOTA's silos, from their file the first time they're wanted.
    silos: Mutex<Option<Arc<HashMap<String, ParkInfo>>>>,
    /// ZLOTA's places, likewise.
    zlota: Mutex<Option<Arc<HashMap<String, ParkInfo>>>>,
}

/// AUSParks' directory as built in (its "Download CSV" of active parks).
const AUSPARKS_BUILT_IN: &str = include_str!("../data/ausparks.csv");

impl Parks {
    pub fn new(config_dir: &Path) -> Self {
        let dir = config_dir.join("parks");
        let known = std::fs::read_to_string(dir.join("parks.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Parks { dir, known: Mutex::new(known), list: Mutex::new(None), vkff: Mutex::new(None), aus: Mutex::new(None), silos: Mutex::new(None), zlota: Mutex::new(None) }
    }

    pub fn aus_path(&self) -> PathBuf {
        self.dir.join("ausparks.csv")
    }

    fn aus_list(&self) -> Arc<HashMap<String, ParkInfo>> {
        let mut guard = self.aus.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let loaded = std::fs::read_to_string(self.aus_path()).map(|t| parse_ausparks_list(&t)).unwrap_or_default();
        let list = Arc::new(if loaded.len() >= 1000 { loaded } else { parse_ausparks_list(AUSPARKS_BUILT_IN) });
        *guard = Some(list.clone());
        list
    }

    /// How many AUSParks parks are known, and when the list was loaded from a file (None: the one built in).
    pub fn ausparks_status(&self) -> ListStatus {
        let updated = std::fs::metadata(self.aus_path())
            .and_then(|m| m.modified())
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        ListStatus { count: self.aus_list().len(), updated, silos: 0, zlota: 0 }
    }

    /// Keep a newer AUSParks list, from its directory's Download CSV, if it reads as one.
    pub fn install_ausparks(&self, text: &str) -> Result<ListStatus, String> {
        let list = parse_ausparks_list(text);
        if list.len() < 1000 {
            return Err("That isn't AUSParks' park list: download it from ausparks.com/parks.php with Download CSV".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.aus_path(), text).map_err(|e| format!("Couldn't keep the AUSParks list: {e}"))?;
        *self.aus.guard() = Some(Arc::new(list));
        Ok(self.ausparks_status())
    }

    /// The list a reference's program keeps.
    fn list_for(&self, program: &str) -> Arc<HashMap<String, ParkInfo>> {
        match program {
            "AUSPARKS" => self.aus_list(),
            "WWFF" => self.vkff_list(),
            "SIOTA" => self.silo_list(),
            "ZLOTA" => self.zlota_list(),
            // WWBOTA's bunkers aren't kept here: none to check against (so none is called unknown).
            "WWBOTA" => Arc::new(HashMap::new()),
            _ => self.pota_list(),
        }
    }

    pub fn list_path(&self) -> PathBuf {
        self.dir.join("all_parks_ext.csv")
    }

    fn pota_list(&self) -> Arc<HashMap<String, ParkInfo>> {
        let mut guard = self.list.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let list = Arc::new(std::fs::read_to_string(self.list_path()).map(|t| parse_pota_list(&t)).unwrap_or_default());
        *guard = Some(list.clone());
        list
    }

    pub fn vkff_path(&self) -> PathBuf {
        self.dir.join("vkff_parks.json")
    }

    fn vkff_list(&self) -> Arc<HashMap<String, ParkInfo>> {
        let mut guard = self.vkff.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let list = Arc::new(std::fs::read_to_string(self.vkff_path()).map(|t| parse_vkff_list(&t)).unwrap_or_default());
        *guard = Some(list.clone());
        list
    }

    pub fn silo_path(&self) -> PathBuf {
        self.dir.join("siota_silos.json")
    }

    fn silo_list(&self) -> Arc<HashMap<String, ParkInfo>> {
        let mut guard = self.silos.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let list = Arc::new(std::fs::read_to_string(self.silo_path()).map(|t| parse_siota_list(&t)).unwrap_or_default());
        *guard = Some(list.clone());
        list
    }

    pub fn zlota_path(&self) -> PathBuf {
        self.dir.join("zlota_places.json")
    }

    fn zlota_list(&self) -> Arc<HashMap<String, ParkInfo>> {
        let mut guard = self.zlota.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let list = Arc::new(std::fs::read_to_string(self.zlota_path()).map(|t| parse_zlota_list(&t)).unwrap_or_default());
        *guard = Some(list.clone());
        list
    }

    /// Keep a newly downloaded list of ZLOTA's places, if it reads as one.
    pub fn install_zlota(&self, text: &str) -> Result<(), String> {
        let list = parse_zlota_list(text);
        if list.len() < 1000 {
            return Err("ZLOTA's list of places didn't download properly: try again later".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.zlota_path(), text).map_err(|e| format!("Couldn't keep ZLOTA's list: {e}"))?;
        *self.zlota.guard() = Some(Arc::new(list));
        Ok(())
    }

    /// Keep a newly downloaded list of SiOTA's silos, if it reads as one.
    pub fn install_siota(&self, text: &str) -> Result<(), String> {
        let list = parse_siota_list(text);
        if list.len() < 100 {
            return Err("The SiOTA silo list didn't download properly: try again later".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.silo_path(), text).map_err(|e| format!("Couldn't keep the SiOTA silo list: {e}"))?;
        *self.silos.guard() = Some(Arc::new(list));
        Ok(())
    }

    /// The downloaded lists: how many parks (POTA's, VKFF's and AUSParks', not counting the AUSParks list built in),
    /// and when the oldest was fetched (None until all three are here).
    pub fn list_status(&self) -> ListStatus {
        let when = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let aus = when(self.aus_path());
        let updated = match (when(self.list_path()), when(self.vkff_path()), aus) {
            (Some(a), Some(b), Some(c)) => Some(a.min(b).min(c)),
            _ => None,
        }
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        let aus_count = if aus.is_some() { self.aus_list().len() } else { 0 };
        let silos = self.silo_list().len();
        let zlota = self.zlota_list().len();
        ListStatus { count: self.pota_list().len() + self.vkff_list().len() + aus_count + silos + zlota, updated, silos, zlota }
    }

    /// Keep a newly downloaded VKFF list, if it reads as one.
    pub fn install_vkff(&self, text: &str) -> Result<(), String> {
        let list = parse_vkff_list(text);
        if list.len() < 100 {
            return Err("The VKFF park list didn't download properly: try again later".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.vkff_path(), text).map_err(|e| format!("Couldn't keep the VKFF park list: {e}"))?;
        *self.vkff.guard() = Some(Arc::new(list));
        Ok(())
    }

    /// The same park in the other programs: a POTA park's VKFF and AUSParks references, and so on, matched by name
    /// or by being within a kilometre. For a two-fer or three-fer.
    pub fn twins(&self, reference: &str) -> Vec<ParkInfo> {
        let Some(r) = rules::park_ref(reference) else { return Vec::new() };
        let Some(me) = self.lookup(std::slice::from_ref(&r)).pop().flatten() else { return Vec::new() };
        let mine = rules::park_program(&r);
        let others: Vec<_> = ["POTA", "WWFF", "AUSPARKS", "SIOTA", "ZLOTA"].into_iter().filter(|p| *p != mine).map(|p| self.list_for(p)).collect();
        let name = simple_name(&me.name);
        let mut out: Vec<(f64, ParkInfo)> = others
            .iter()
            .flat_map(|l| l.values())
            .filter_map(|p| {
                let km = match (me.latitude, me.longitude, p.latitude, p.longitude) {
                    (Some(a), Some(b), Some(c), Some(d)) => crate::geo::distance_between(a, b, c, d),
                    _ => f64::INFINITY,
                };
                (km <= 1.0 || (!name.is_empty() && simple_name(&p.name) == name && km <= 50.0)).then(|| (km, p.clone()))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, p)| p).take(4).collect()
    }

    /// The parks nearest a position, closest first, from the POTA, VKFF and AUSParks lists kept on this computer:
    /// each with how far its listed position is, in km. Only those within `within_km`, and at most `limit` from each
    /// program, so AUSParks' many small parks don't crowd out the others.
    pub fn near(&self, lat: f64, lon: f64, within_km: f64, limit: usize) -> Vec<(ParkInfo, f64)> {
        let mut out = Vec::new();
        for list in [self.pota_list(), self.vkff_list(), self.aus_list(), self.silo_list(), self.zlota_list()] {
            let mut some: Vec<(ParkInfo, f64)> = list
                .values()
                .filter_map(|p| {
                    let km = crate::geo::distance_between(lat, lon, p.latitude?, p.longitude?);
                    (km <= within_km).then(|| (p.clone(), km))
                })
                .collect();
            some.sort_by(|a, b| a.1.total_cmp(&b.1));
            some.truncate(limit);
            out.extend(some);
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    /// Whether a park list that could hold this reference is kept on this computer: POTA's for a POTA park, VKFF's
    /// for a VKFF reference. Without one, a reference can't be checked offline.
    pub fn can_check(&self, reference: &str) -> bool {
        !self.list_for(rules::park_program(reference)).is_empty()
    }

    /// Keep a newly downloaded POTA list, if it reads as one.
    pub fn install_list(&self, text: &str) -> Result<ListStatus, String> {
        let list = parse_pota_list(text);
        if list.len() < 1000 {
            return Err("The POTA park list didn't download properly: try again later".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.list_path(), text).map_err(|e| format!("Couldn't keep the POTA park list: {e}"))?;
        *self.list.guard() = Some(Arc::new(list));
        Ok(self.list_status())
    }

    /// What's known about each reference, without going online: looked up before, or in POTA's list.
    pub fn lookup(&self, references: &[String]) -> Vec<Option<ParkInfo>> {
        let known = self.known.guard().clone();
        let list = self.pota_list();
        references
            .iter()
            .map(|r| {
                let r = rules::park_ref(r)?;
                known
                    .get(&r)
                    .cloned()
                    .or_else(|| list.get(&r).cloned())
                    .or_else(|| self.vkff_list().get(&r).cloned())
                    .or_else(|| self.aus_list().get(&r).cloned())
                    .or_else(|| self.silo_list().get(&r).cloned())
                    .or_else(|| self.zlota_list().get(&r).cloned())
            })
            .collect()
    }

    fn remember(&self, info: &ParkInfo) {
        let mut known = self.known.guard();
        known.insert(info.reference.clone(), info.clone());
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(text) = serde_json::to_string_pretty(&*known) {
            let _ = std::fs::write(self.dir.join("parks.json"), text);
        }
    }

    fn tile_path(&self, zoom: u32, x: u32, y: u32) -> PathBuf {
        self.dir.join("tiles").join(zoom.to_string()).join(x.to_string()).join(format!("{y}.png"))
    }

    /// The map kept for a park, if it has a position and its tiles are here.
    pub fn map(&self, reference: &str) -> Option<ParkMap> {
        let info = self.lookup(&[reference.to_string()]).pop()??;
        self.map_of(info.latitude?, info.longitude?, MAP_ZOOM, false)
    }

    /// The map around any position (a silo, a summit, where you are): the tiles not kept yet fetched first, if
    /// there's internet. Without them, what's kept, with blanks.
    pub async fn map_at(&self, lat: f64, lon: f64, agent: &str) -> Option<ParkMap> {
        self.map_at_zoom(lat, lon, MAP_ZOOM, agent).await
    }

    /// The same, at another zoom (`AREA_ZOOM`, say).
    pub async fn map_at_zoom(&self, lat: f64, lon: f64, zoom: u32, agent: &str) -> Option<ParkMap> {
        let client = crate::http::builder().user_agent(agent).timeout(TIMEOUT).build().unwrap_or_default();
        self.fetch_tiles(&client, lat, lon, zoom).await;
        self.map_of(lat, lon, zoom, true)
    }

    /// The 3 × 3 tiles around a position, from those kept: all of them, or (`gaps`) what's there.
    fn map_of(&self, lat: f64, lon: f64, zoom: u32, gaps: bool) -> Option<ParkMap> {
        let (px, py) = world_pixel(lat, lon, zoom);
        let (tx, ty) = ((px / 256.0).floor() as u32, (py / 256.0).floor() as u32);
        let mut tiles = Vec::new();
        for (col, x) in (tx.saturating_sub(1)..=tx + 1).enumerate() {
            for (row, y) in (ty.saturating_sub(1)..=ty + 1).enumerate() {
                let Ok(png) = std::fs::read(self.tile_path(zoom, x, y)) else {
                    if gaps {
                        continue;
                    }
                    return None;
                };
                tiles.push(MapTile { col: col as u32, row: row as u32, png: base64::engine::general_purpose::STANDARD.encode(png) });
            }
        }
        let left = f64::from(tx.saturating_sub(1)) * 256.0;
        let top = f64::from(ty.saturating_sub(1)) * 256.0;
        if tiles.is_empty() {
            return None;
        }
        Some(ParkMap { tiles, x: (px - left) / 768.0, y: (py - top) / 768.0, left, top, zoom })
    }

    /// Look the references up online, and keep what's found and the tiles for its map. Each one's result: what was
    /// found, or why not.
    pub async fn prepare(&self, references: &[String], agent: &str) -> Vec<Result<ParkInfo, String>> {
        let client = crate::http::builder().user_agent(agent).timeout(TIMEOUT).build().unwrap_or_default();
        let mut out = Vec::new();
        for r in references {
            let Some(r) = rules::park_ref(r) else {
                out.push(Err(format!("{r} isn't a park reference")));
                continue;
            };
            let found = match rules::park_program(&r) {
                // No lookup online: the list is all there is.
                "AUSPARKS" => self.aus_list().get(&r).cloned().ok_or_else(|| format!("{r} isn't in the AUSParks park list")),
                "SIOTA" => self.silo_list().get(&r).cloned().ok_or_else(|| format!("{r} isn't in the SiOTA silo list")),
                "ZLOTA" => self.zlota_list().get(&r).cloned().ok_or_else(|| format!("{r} isn't in ZLOTA's list (download the park lists)")),
                "WWBOTA" => Err(format!("{r}: WWBOTA's bunkers aren't kept here")),
                "WWFF" => fetch_wwff(&client, &r).await,
                _ => fetch_pota(&client, &r).await,
            };
            match found {
                Ok(info) => {
                    self.remember(&info);
                    if let (Some(lat), Some(lon)) = (info.latitude, info.longitude) {
                        self.fetch_tiles(&client, lat, lon, MAP_ZOOM).await;
                    }
                    out.push(Ok(info));
                }
                Err(e) => out.push(Err(e)),
            }
        }
        out
    }

    /// The 3 × 3 tiles around a position that aren't kept yet. One that won't download is left out of the map.
    async fn fetch_tiles(&self, client: &reqwest::Client, lat: f64, lon: f64, zoom: u32) {
        let (px, py) = world_pixel(lat, lon, zoom);
        let (tx, ty) = ((px / 256.0).floor() as u32, (py / 256.0).floor() as u32);
        for x in tx.saturating_sub(1)..=tx + 1 {
            for y in ty.saturating_sub(1)..=ty + 1 {
                let path = self.tile_path(zoom, x, y);
                if path.exists() {
                    continue;
                }
                let url = format!("{TILE_URL}/{zoom}/{x}/{y}.png");
                let Ok(resp) = client.get(&url).send().await.and_then(|r| r.error_for_status()) else { continue };
                let Ok(bytes) = resp.bytes().await else { continue };
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&path, &bytes);
            }
        }
    }
}

/// ParksnPeaks: the user ID (your callsign, as you log in with) and the API key from your profile there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PnpConfig {
    pub user_id: String,
    pub api_key: String,
}

/// A spot of an activator at a park, yourself or a station you hear: where, on what, and a word for the hunters.
#[derive(Debug, Clone, Deserialize)]
pub struct SelfSpot {
    pub activator: String,
    /// Who's spotting: empty when it's the activator spotting themselves.
    #[serde(default)]
    pub spotter: String,
    pub reference: String,
    pub freq_khz: f64,
    pub mode: String,
    pub comment: String,
}

/// Spot an activator (yourself, or a station you hear): a POTA park to POTA, a WWFF reference to ParksnPeaks. What
/// happened, as a sentence.
pub async fn spot(s: &SelfSpot, pnp: &PnpConfig) -> Result<String, String> {
    let client = crate::commands::shared_http();
    let reference = rules::park_ref(&s.reference).ok_or_else(|| format!("{} isn't a park reference", s.reference))?;
    let activator = s.activator.trim().to_ascii_uppercase();
    if activator.is_empty() {
        return Err("Set your callsign in the log setup first".into());
    }
    let spotter = match s.spotter.trim().to_ascii_uppercase() {
        own if own.is_empty() => activator.clone(),
        own => own,
    };
    let freq = format!("{:.1}", s.freq_khz);
    // ZLOTA's spots go on ontheair.nz, which takes them signed in (an account's PIN): not from here yet.
    if rules::is_zlota(&reference) {
        return Err(format!(
            "{reference}: spot yourself on ontheair.nz (or on the DX cluster, with Spot me there chosen in Settings › DX cluster)"
        ));
    }
    // WWBOTA's spots: open to all, in MHz, with the bunker in the comment, as its spots are filtered on.
    if rules::is_wwbota(&reference) {
        let body = serde_json::json!({
            "spotter": spotter,
            "call": activator,
            "freq": (s.freq_khz / 1000.0 * 10_000.0).round() / 10_000.0,
            "mode": s.mode.trim().to_ascii_uppercase(),
            "comment": format!("{reference} {}", s.comment.trim()).trim(),
            "type": "Live",
        });
        let resp = client.post(WWBOTA_SPOT_URL).json(&body).send().await.map_err(|e| crate::http::describe("WWBOTA", e))?;
        let status = resp.status();
        return if status.is_success() {
            Ok(format!("Spotted on WWBOTA: {activator} at {reference}, {freq} kHz"))
        } else {
            let text = resp.text().await.unwrap_or_default();
            Err(format!("WWBOTA didn't take the spot ({status}): {}", text.chars().take(200).collect::<String>()))
        };
    }
    // ParksnPeaks takes WWFF's spots and SiOTA's.
    if rules::is_wwff(&reference) || rules::is_siota(&reference) {
        if pnp.user_id.trim().is_empty() || pnp.api_key.trim().is_empty() {
            return Err(format!(
                "Add your ParksnPeaks user ID and API key in Settings › Integrations › ParksnPeaks to spot {}",
                if rules::is_siota(&reference) { "a silo" } else { "a WWFF reference" }
            ));
        }
        let body = serde_json::json!({
            "userID": pnp.user_id.trim(),
            "APIKey": pnp.api_key.trim(),
            "activator": activator,
            "spotter": spotter,
            "reference": reference,
            "frequency": freq,
            "mode": s.mode,
            "comments": s.comment,
        });
        let resp = client.post(PNP_SPOT_URL).json(&body).send().await.map_err(|e| crate::http::describe("ParksnPeaks", e))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("ParksnPeaks refused the spot ({status}): {}", text.trim().chars().take(200).collect::<String>()));
        }
        Ok(format!("Spotted on ParksnPeaks: {activator} at {reference}, {freq} kHz {}", s.mode))
    } else {
        // As pota.app's own page posts it: no account, the spotter is you.
        let body = serde_json::json!({
            "activator": activator,
            "spotter": spotter,
            "frequency": freq,
            "reference": reference,
            "mode": s.mode,
            "source": "QSOXchange",
            "comments": s.comment,
        });
        let resp = client
            .post(pota_spot_url())
            .header("origin", "https://pota.app")
            .header("referer", "https://pota.app/")
            .json(&body)
            .send()
            .await
            .map_err(|e| crate::http::describe("POTA", e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("POTA refused the spot ({status}): {}", text.trim().chars().take(200).collect::<String>()));
        }
        Ok(format!("Spotted on POTA: {activator} at {reference}, {freq} kHz {}", s.mode))
    }
}

/// How long to wait to hear whether a spotting service can be reached: a new log's operator is waiting to log.
const REACH_TIMEOUT: Duration = Duration::from_secs(8);

/// POTA's spotting address. The end-to-end tests stand in for it, so they never post a real spot.
fn pota_spot_url() -> String {
    #[cfg(debug_assertions)] // Only in debug (test) builds, never in a release.
    if let Ok(base) = std::env::var("QSOXCHANGE_TEST_POTA") {
        return format!("{}/spot/", base.trim_end_matches('/'));
    }
    POTA_SPOT_URL.to_string()
}

/// The service that takes a reference's spots, if this station can use it: POTA for its parks, ParksnPeaks for a
/// WWFF reference or a silo once there's an API key, WWBOTA for its bunkers. None for AUSParks and ZLOTA, which take
/// them only on their websites.
fn spot_service(reference: &str, pnp: &PnpConfig) -> Option<&'static str> {
    match rules::park_program(reference) {
        "POTA" => Some("POTA"),
        "WWBOTA" => Some("WWBOTA"),
        "WWFF" | "SIOTA" if !pnp.user_id.trim().is_empty() && !pnp.api_key.trim().is_empty() => Some("ParksnPeaks"),
        _ => None,
    }
}

/// The references that can be spotted right now: their service answers from here. Nothing is posted.
pub async fn spottable(references: &[String], pnp: &PnpConfig) -> Vec<String> {
    let refs: Vec<(String, &'static str)> =
        references.iter().filter_map(|r| rules::park_ref(r)).filter_map(|r| spot_service(&r, pnp).map(|s| (r, s))).collect();
    let answers = |service: &'static str, url: String| {
        let wanted = refs.iter().any(|(_, s)| *s == service);
        async move {
            wanted
                && crate::commands::shared_http()
                    .get(url)
                    .timeout(REACH_TIMEOUT)
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
        }
    };
    let (pota, pnp_up, wwbota) = tokio::join!(
        answers("POTA", format!("{}activator", pota_spot_url())),
        answers("ParksnPeaks", PNP_SPOTS_URL.to_string()),
        answers("WWBOTA", WWBOTA_SPOTS_URL.to_string())
    );
    refs.iter().filter(|(_, s)| match *s {
        "POTA" => pota,
        "WWBOTA" => wwbota,
        _ => pnp_up,
    }).map(|(r, _)| r.clone()).collect()
}

/// An activator on the air now, from POTA's or ParksnPeaks' spots.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParkSpot {
    pub activator: String,
    /// The park or reference (US-1234, VKFF-0232).
    pub reference: String,
    /// "POTA" or "WWFF".
    pub program: String,
    pub park_name: String,
    pub freq_khz: f64,
    pub mode: String,
    /// When it was spotted, UTC (ISO 8601).
    pub time: String,
    pub spotter: String,
    pub comments: String,
    /// Where it came from: "POTA" or "ParksnPeaks".
    pub source: String,
}

/// The activators on the air now: POTA's spots and ParksnPeaks' (for VKFF), newest first. A feed that can't be
/// reached is left out; an activator spotted on both, at the same reference, is listed once.
pub async fn activator_spots() -> Result<Vec<ParkSpot>, String> {
    // The end-to-end tests give POTA's spots from a file, so they don't need the internet.
    #[cfg(debug_assertions)] // Only in debug (test) builds, never in a release.
    if let Ok(path) = std::env::var("QSOXCHANGE_TEST_SPOTS") {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        return Ok(parse_pota_spots(&text));
    }
    let client = crate::commands::shared_http();
    let (pota, pnp, zlota, bunkers) = tokio::join!(
        fetch_text(&client, POTA_SPOTS_URL, "POTA"),
        fetch_text(&client, PNP_SPOTS_URL, "ParksnPeaks"),
        fetch_text(&client, ZLOTA_SPOTS_URL, "ontheair.nz"),
        fetch_text(&client, WWBOTA_SPOTS_URL, "WWBOTA")
    );
    if let (Err(a), Err(_)) = (&pota, &pnp) {
        return Err(a.clone());
    }
    let mut out = pota.map(|t| parse_pota_spots(&t)).unwrap_or_default();
    // ZLOTA's and WWBOTA's are extra: either one down, the rest are still there.
    let more = pnp.map(|t| parse_pnp_spots(&t)).unwrap_or_default().into_iter()
        .chain(zlota.map(|t| parse_zlota_spots(&t)).unwrap_or_default())
        .chain(bunkers.map(|t| parse_wwbota_spots(&t)).unwrap_or_default());
    for s in more {
        if !out.iter().any(|o| o.activator == s.activator && o.reference == s.reference) {
            out.push(s);
        }
    }
    out.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(out)
}

/// The spots of `call`'s activation at `references`, newest first: POTA's history of each POTA park's (by people and
/// by the RBN's skimmers), and ParksnPeaks' current ones for the rest. For the activator to see they're being heard,
/// and where. A feed that can't be reached is left out; none reached is an error.
pub async fn spots_of(call: &str, references: &[String]) -> Result<Vec<ParkSpot>, String> {
    let call = call.trim().to_ascii_uppercase();
    if call.is_empty() {
        return Ok(Vec::new());
    }
    let client = crate::commands::shared_http();
    let pota: Vec<&String> = references.iter().filter(|r| rules::park_program(r) == "POTA").collect();
    // A park or two, three at most: one after the other.
    let mut histories = Vec::new();
    for r in pota {
        let url = format!("{POTA_SPOT_HISTORY_URL}{call}/{r}");
        histories.push(fetch_text(&client, &url, "POTA").await.map(|t| parse_pota_history(&t, &call, r)));
    }
    let pnp = fetch_text(&client, PNP_SPOTS_URL, "ParksnPeaks").await;
    // ZLOTA's places (ontheair.nz) and WWBOTA's bunkers: their spots now, when the activation has any.
    let zlota = if references.iter().any(|r| rules::is_zlota(r)) { fetch_text(&client, ZLOTA_SPOTS_URL, "ontheair.nz").await.ok() } else { None };
    let bunkers = if references.iter().any(|r| rules::is_wwbota(r)) { fetch_text(&client, WWBOTA_SPOTS_URL, "WWBOTA").await.ok() } else { None };
    let extra: Vec<ParkSpot> = zlota.map(|t| parse_zlota_spots(&t)).unwrap_or_default().into_iter()
        .chain(bunkers.map(|t| parse_wwbota_spots(&t)).unwrap_or_default())
        .filter(|s| same_station(&s.activator, &call) && references.contains(&s.reference))
        .collect();
    let mut errors = Vec::new();
    let mut out = Vec::new();
    for h in histories {
        match h {
            Ok(s) => out.extend(s),
            Err(e) => errors.push(e),
        }
    }
    match pnp {
        Ok(t) => out.extend(parse_pnp_spots(&t).into_iter().filter(|s| same_station(&s.activator, &call) && references.contains(&s.reference))),
        Err(e) => errors.push(e),
    }
    out.extend(extra);
    if out.is_empty() && let Some(e) = errors.into_iter().next() {
        return Err(e);
    }
    out.sort_by(|a, b| b.time.cmp(&a.time));
    out.dedup_by(|a, b| a.time == b.time && a.spotter == b.spotter && a.reference == b.reference);
    Ok(out)
}

/// Whether two calls are the one station: VK2ABC and VK2ABC/P are.
fn same_station(a: &str, b: &str) -> bool {
    let base = |c: &str| c.trim().to_ascii_uppercase().split('/').max_by_key(|p| (p.chars().any(|ch| ch.is_ascii_digit()), p.len())).unwrap_or_default().to_string();
    base(a) == base(b)
}

/// POTA's history of one activation's spots (`call` at `reference`).
pub fn parse_pota_history(text: &str, call: &str, reference: &str) -> Vec<ParkSpot> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        #[serde(default)]
        frequency: String,
        #[serde(default)]
        mode: String,
        #[serde(default)]
        spot_time: String,
        #[serde(default)]
        spotter: String,
        #[serde(default)]
        comments: Option<String>,
        #[serde(default)]
        source: Option<String>,
    }
    let raw: Vec<Raw> = serde_json::from_str(text).unwrap_or_default();
    raw.into_iter()
        .filter_map(|r| {
            Some(ParkSpot {
                activator: call.to_string(),
                reference: reference.to_string(),
                program: "POTA".into(),
                park_name: String::new(),
                freq_khz: r.frequency.trim().parse().ok().filter(|f: &f64| *f > 0.0)?,
                mode: r.mode.trim().to_ascii_uppercase(),
                time: utc_time(&r.spot_time),
                spotter: r.spotter.trim().to_string(),
                comments: r.comments.unwrap_or_default(),
                // "RBN" for a skimmer's, "Web" (or the app's name) for a person's.
                source: r.source.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "POTA".into()),
            })
        })
        .collect()
}

async fn fetch_text(client: &reqwest::Client, url: &str, service: &str) -> Result<String, String> {
    client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe(service, e))?
        .text()
        .await
        .map_err(|e| crate::http::describe(service, e))
}

/// A time as UTC ISO 8601, whether it came with a Z or without (POTA's have none, and are UTC).
fn utc_time(t: &str) -> String {
    let t = t.trim();
    if t.ends_with('Z') || t.contains('+') { t.to_string() } else { format!("{t}Z") }
}

pub fn parse_pota_spots(text: &str) -> Vec<ParkSpot> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        #[serde(default)]
        activator: String,
        #[serde(default)]
        reference: String,
        #[serde(default)]
        frequency: String,
        #[serde(default)]
        mode: String,
        #[serde(default)]
        spot_time: String,
        #[serde(default)]
        spotter: String,
        #[serde(default)]
        comments: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        invalid: Option<serde_json::Value>,
    }
    let raw: Vec<Raw> = serde_json::from_str(text).unwrap_or_default();
    raw.into_iter()
        .filter(|r| r.invalid.as_ref().is_none_or(|v| v.is_null() || v == &serde_json::Value::Bool(false)))
        .filter_map(|r| {
            Some(ParkSpot {
                activator: r.activator.trim().to_ascii_uppercase(),
                reference: rules::park_ref(&r.reference)?,
                program: "POTA".into(),
                park_name: r.name.unwrap_or_default(),
                freq_khz: r.frequency.trim().parse().ok().filter(|f: &f64| *f > 0.0)?,
                mode: r.mode.trim().to_ascii_uppercase(),
                time: utc_time(&r.spot_time),
                spotter: r.spotter,
                comments: r.comments.unwrap_or_default(),
                source: "POTA".into(),
            })
        })
        .collect()
}

pub fn parse_pnp_spots(text: &str) -> Vec<ParkSpot> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        activator: String,
        #[serde(default)]
        reference: String,
        #[serde(default)]
        frequency: String,
        #[serde(default)]
        mode: String,
        #[serde(default)]
        referenced_time: String,
        #[serde(default)]
        spotter: String,
        #[serde(default)]
        comments: Option<String>,
        #[serde(default)]
        name: String,
    }
    let raw: Vec<Raw> = serde_json::from_str(text).unwrap_or_default();
    raw.into_iter()
        .filter_map(|r| {
            // A park, or a summit: ParksnPeaks spots VK's SOTA summits too (VK2/HU-001), as SOTA's own spots
            // aren't read until SOTA has approved QSOXchange.
            let (reference, program) = match rules::park_ref(&r.reference) {
                Some(p) => {
                    let program = rules::park_program(&p);
                    (p, program)
                }
                None => (rules::summit_ref(&r.reference)?, "SOTA"),
            };
            // "Heathcote National Park [VKFF-0232] {QF55lv}": the name alone.
            let name = r.name.split(['[', '{']).next().unwrap_or_default().trim().to_string();
            Some(ParkSpot {
                activator: r.activator.trim().to_ascii_uppercase(),
                // ParksnPeaks spots AUSParks parks (AUS-0133) as well as WWFF ones: each by its own program.
                program: program.into(),
                reference,
                park_name: name,
                freq_khz: r.frequency.trim().parse().ok().filter(|f: &f64| *f > 0.0)?,
                mode: r.mode.trim().to_ascii_uppercase(),
                time: utc_time(&r.referenced_time),
                spotter: r.spotter,
                comments: r.comments.unwrap_or_default(),
                source: "ParksnPeaks".into(),
            })
        })
        .collect()
}

/// ZLOTA's spots, from ontheair.nz: each one's ZLOTA place, which is in its name ("Lake Roundabout [ZLL/0694]
/// {RE56nj}; Lake Roundabout [LLNZ-0694] …") when its reference is another program's. Spots of places that aren't
/// ZLOTA's (POTA's, LLOTA's alone) are POTA's or ParksnPeaks' to give, and are left out.
pub fn parse_zlota_spots(text: &str) -> Vec<ParkSpot> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        activator: String,
        #[serde(default)]
        reference: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        frequency: serde_json::Value,
        #[serde(default)]
        mode: String,
        #[serde(default)]
        referenced_time: String,
        #[serde(default)]
        spotter: String,
        #[serde(default)]
        comments: Option<String>,
    }
    let raw: Vec<Raw> = serde_json::from_str(text).unwrap_or_default();
    raw.into_iter()
        .filter_map(|r| {
            let in_name = || {
                r.name.split('[').skip(1).filter_map(|p| p.split(']').next()).find_map(|code| rules::zlota_ref(code))
            };
            let reference = rules::zlota_ref(&r.reference).or_else(in_name)?;
            // The place's own name, before its code.
            let park_name = r.name.split(';').find(|p| p.contains(&format!("[{reference}]"))).unwrap_or(&r.name);
            let park_name = park_name.split(['[', '{']).next().unwrap_or_default().trim().to_string();
            let khz = match &r.frequency {
                serde_json::Value::Number(n) => n.as_f64(),
                serde_json::Value::String(s) => s.trim().parse().ok(),
                _ => None,
            }?;
            // ontheair.nz now takes MHz (7.090); its older spots are in kHz (7090.0).
            let freq_khz = if khz < 1000.0 { khz * 1000.0 } else { khz };
            (freq_khz > 0.0).then(|| ParkSpot {
                activator: r.activator.trim().to_ascii_uppercase(),
                reference,
                program: "ZLOTA".into(),
                park_name,
                freq_khz,
                mode: r.mode.trim().to_ascii_uppercase(),
                time: utc_time(&r.referenced_time),
                spotter: r.spotter.trim().to_string(),
                comments: r.comments.unwrap_or_default(),
                source: "ontheair.nz".into(),
            })
        })
        .collect()
}

/// WWBOTA's spots: the bunkers on the air now (Live ones: a QRT or a test isn't), one for each bunker a spot names.
pub fn parse_wwbota_spots(text: &str) -> Vec<ParkSpot> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        call: String,
        #[serde(default)]
        spotter: String,
        /// MHz.
        #[serde(default)]
        freq: Option<f64>,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        comment: String,
        #[serde(default, rename = "type")]
        kind: String,
        #[serde(default)]
        time: String,
        #[serde(default)]
        references: Vec<serde_json::Value>,
    }
    let raw: Vec<Raw> = serde_json::from_str(text).unwrap_or_default();
    raw.into_iter()
        .filter(|r| r.kind.eq_ignore_ascii_case("live"))
        .flat_map(|r| {
            let freq_khz = r.freq.filter(|f| *f > 0.0).map(|f| f * 1000.0);
            // A reference is given as its code, or as an object with one.
            let codes: Vec<String> = r
                .references
                .iter()
                .filter_map(|v| match v {
                    serde_json::Value::String(s) => Some(s.clone()),
                    serde_json::Value::Object(o) => o.get("reference").and_then(|x| x.as_str()).map(str::to_string),
                    _ => None,
                })
                .filter_map(|c| rules::bunker_ref(&c))
                .collect();
            codes
                .into_iter()
                .filter_map(|reference| {
                    Some(ParkSpot {
                        activator: r.call.trim().to_ascii_uppercase(),
                        reference,
                        program: "WWBOTA".into(),
                        park_name: String::new(),
                        freq_khz: freq_khz?,
                        mode: r.mode.clone().unwrap_or_default().trim().to_ascii_uppercase(),
                        time: utc_time(&r.time),
                        spotter: r.spotter.trim().to_string(),
                        comments: r.comment.clone(),
                        source: "WWBOTA".into(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Where a position is on the world map at `zoom`, in pixels of 256-pixel tiles (Web Mercator, as OpenStreetMap).
pub fn world_pixel(lat: f64, lon: f64, zoom: u32) -> (f64, f64) {
    let size = 256.0 * f64::from(1u32 << zoom);
    let lat = lat.clamp(-85.05, 85.05).to_radians();
    let x = (lon + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * size;
    (x, y)
}

async fn fetch_pota(client: &reqwest::Client, reference: &str) -> Result<ParkInfo, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Park {
        #[serde(default)]
        name: String,
        latitude: Option<f64>,
        longitude: Option<f64>,
        #[serde(default)]
        grid6: String,
        #[serde(default)]
        parktype_desc: String,
        #[serde(default)]
        location_name: String,
        #[serde(default)]
        website: Option<String>,
    }
    let text = client
        .get(format!("{POTA_PARK_URL}{reference}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe("POTA", e))?
        .text()
        .await
        .map_err(|e| crate::http::describe("POTA", e))?;
    // An unknown park comes back as null.
    let park: Option<Park> = serde_json::from_str(&text).map_err(|_| format!("POTA sent something unexpected for {reference}"))?;
    let p = park.filter(|p| !p.name.is_empty()).ok_or_else(|| format!("POTA doesn't know {reference}"))?;
    let kind = p.parktype_desc;
    // POTA gives "Georges River" and "National Park" apart.
    let name = if !kind.is_empty() && !p.name.contains(&kind) { format!("{} {kind}", p.name) } else { p.name };
    Ok(ParkInfo {
        reference: reference.into(),
        program: "POTA".into(),
        name,
        kind,
        location: p.location_name,
        latitude: p.latitude,
        longitude: p.longitude,
        grid: p.grid6,
        website: p.website.unwrap_or_default(),
    })
}

async fn fetch_wwff(client: &reqwest::Client, reference: &str) -> Result<ParkInfo, String> {
    #[derive(Deserialize)]
    struct Ref {
        #[serde(default)]
        name: String,
        latitude: Option<String>,
        longitude: Option<String>,
        #[serde(default)]
        locator: Option<String>,
        #[serde(default)]
        wikipedia: Option<String>,
    }
    let text = client
        .get(format!("{WWFF_REF_URL}{reference}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe("GMA (WWFF)", e))?
        .text()
        .await
        .map_err(|e| crate::http::describe("GMA (WWFF)", e))?;
    let r: Ref = serde_json::from_str(&text).map_err(|_| format!("GMA doesn't know {reference}"))?;
    if r.name.is_empty() {
        return Err(format!("GMA doesn't know {reference}"));
    }
    let num = |s: Option<String>| s.and_then(|s| s.trim().parse::<f64>().ok());
    Ok(ParkInfo {
        reference: reference.into(),
        program: "WWFF".into(),
        name: r.name,
        latitude: num(r.latitude),
        longitude: num(r.longitude),
        grid: r.locator.unwrap_or_default(),
        website: r.wikipedia.unwrap_or_default(),
        ..Default::default()
    })
}

/// POTA's list of parks: "reference","name","active","entityId","locationDesc","latitude","longitude","grid".
pub fn parse_pota_list(text: &str) -> HashMap<String, ParkInfo> {
    let mut out = HashMap::new();
    for line in text.lines().skip(1) {
        let f = csv_fields(line);
        if f.len() < 8 {
            continue;
        }
        let Some(reference) = rules::park_ref(&f[0]) else { continue };
        out.insert(
            reference.clone(),
            ParkInfo {
                reference,
                program: "POTA".into(),
                name: f[1].clone(),
                location: f[4].clone(),
                latitude: f[5].parse().ok(),
                longitude: f[6].parse().ok(),
                grid: f[7].clone(),
                ..Default::default()
            },
        );
    }
    out
}

/// AUSParks' directory export: reference_code,name,state_code,category,latitude,longitude,status. Active parks only.
pub fn parse_ausparks_list(text: &str) -> HashMap<String, ParkInfo> {
    let mut out = HashMap::new();
    for line in text.trim_start_matches('\u{feff}').lines().skip(1) {
        let f = csv_fields(line);
        if f.len() < 6 || f.get(6).is_some_and(|s| !s.trim().is_empty() && !s.trim().eq_ignore_ascii_case("active")) {
            continue;
        }
        let Some(reference) = rules::park_ref(&f[0]).filter(|r| rules::is_ausparks(r)) else { continue };
        let (latitude, longitude) = (f[4].trim().parse().ok(), f[5].trim().parse().ok());
        let grid = match (latitude, longitude) {
            (Some(la), Some(lo)) => crate::geo::locator_from(la, lo, 6).unwrap_or_default(),
            _ => String::new(),
        };
        out.insert(
            reference.clone(),
            ParkInfo {
                reference: reference.clone(),
                program: "AUSPARKS".into(),
                name: f[1].clone(),
                kind: f[3].clone(),
                location: f[2].clone(),
                latitude,
                longitude,
                grid,
                website: format!("https://ausparks.com/park.php?ref={reference}"),
            },
        );
    }
    out
}

/// A park's name for matching: lower case, letters and digits, "national park" and the like as they are.
fn simple_name(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// ParksnPeaks' VKFF parks: [{"code":"VKFF-0195","name":"…","location":"POINT (151.0051 -33.9852)","region":"VK2-SY",…}].
pub fn parse_vkff_list(text: &str) -> HashMap<String, ParkInfo> {
    parse_pnp_assets(text, "WWFF")
}

/// SiOTA's silos, as ParksnPeaks lists them (asset_type silo): the same form as its WWFF parks.
/// ZLOTA's places, as ontheair.nz gives them (its assets: the same shape as ParksnPeaks').
pub fn parse_zlota_list(text: &str) -> HashMap<String, ParkInfo> {
    parse_pnp_assets(text, "ZLOTA")
}

pub fn parse_siota_list(text: &str) -> HashMap<String, ParkInfo> {
    parse_pnp_assets(text, "SIOTA")
}

/// ParksnPeaks' assets of one program: each one's code, name, region and "POINT (lon lat)".
fn parse_pnp_assets(text: &str, program: &'static str) -> HashMap<String, ParkInfo> {
    #[derive(Deserialize)]
    struct Asset {
        #[serde(default)]
        code: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        location: Option<String>,
        #[serde(default)]
        region: Option<String>,
        #[serde(default)]
        is_active: Option<bool>,
        /// ontheair.nz's kind of place: "park", "hut", "volcano"…
        #[serde(default)]
        asset_type: Option<String>,
    }
    let assets: Vec<Asset> = serde_json::from_str(text).unwrap_or_default();
    assets
        .into_iter()
        .filter(|a| a.is_active != Some(false))
        .filter_map(|a| {
            let reference = rules::park_ref(&a.code).filter(|r| rules::park_program(r) == program)?;
            // "POINT (lon lat)".
            let (lon, lat) = a
                .location
                .as_deref()
                .and_then(|p| p.trim().strip_prefix("POINT")?.trim().strip_prefix('(')?.strip_suffix(')').map(str::to_string))
                .and_then(|xy| {
                    let mut it = xy.split_whitespace().map(|v| v.parse::<f64>().ok());
                    Some((it.next()??, it.next()??))
                })
                .map_or((None, None), |(x, y)| (Some(x), Some(y)));
            Some((
                reference.clone(),
                ParkInfo {
                    reference,
                    program: program.into(),
                    name: a.name,
                    kind: a.asset_type.map(|k| {
                        let mut c = k.chars();
                        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
                    }).unwrap_or_default(),
                    location: a.region.unwrap_or_default(),
                    latitude: lat,
                    longitude: lon,
                    ..Default::default()
                },
            ))
        })
        .collect()
}

/// A line of CSV whose fields may be quoted (with "" for a quote inside one).
pub(crate) fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn zlota_spots_from_ontheair() {
        let text = r#"[{"id":21292,"comments":"Lake roundabout","referenced_time":"2026-12-28T00:38:01.809Z","name":"Lake Roundabout [ZLL/0694] {RE56nj}; Lake Roundabout [LLNZ-0694] {RE56nj}","reference":"LLNZ-0694","frequency":"7095.0","mode":"SSB","activator":"zl3yf","spotter":"ZL4KD"},
            {"id":2,"referenced_time":"2026-12-28T00:30:00Z","name":"Some Park [NZ-0053]","reference":"NZ-0053","frequency":"14.244","mode":"SSB","activator":"ZL1AA","spotter":"ZL1AA"},
            {"id":3,"referenced_time":"2026-12-28T00:20:00Z","name":"Hut","reference":"ZLH/WK-008","frequency":7.09,"mode":"cw","activator":"ZL1BB","spotter":"ZL1BB"}]"#;
        let s = parse_zlota_spots(text);
        assert_eq!(s.len(), 2, "a POTA park alone is POTA's to give");
        assert_eq!((s[0].reference.as_str(), s[0].park_name.as_str(), s[0].freq_khz, s[0].activator.as_str()), ("ZLL/0694", "Lake Roundabout", 7095.0, "ZL3YF"));
        assert_eq!((s[1].reference.as_str(), s[1].freq_khz, s[1].mode.as_str(), s[1].program.as_str()), ("ZLH/WK-008", 7090.0, "CW", "ZLOTA"));
    }

    #[test]
    fn wwbota_spots_live_only_one_for_each_bunker() {
        let text = r#"[{"spotter":"G4ABC","call":"G4XYZ/P","freq":7.155,"mode":"SSB","comment":"B/G-2055 B/G-2634","type":"Live","time":"2026-12-28T10:00:00","references":["B/G-2055","B/G-2634"]},
            {"spotter":"G4ABC","call":"G4QRT","freq":7.1,"mode":"CW","comment":"B/G-1000","type":"QRT","time":"2026-12-28T09:00:00","references":["B/G-1000"]}]"#;
        let s = parse_wwbota_spots(text);
        assert_eq!(s.len(), 2, "two bunkers, and the QRT left out");
        assert_eq!((s[0].reference.as_str(), s[0].freq_khz, s[0].activator.as_str()), ("B/G-2055", 7155.0, "G4XYZ/P"));
        assert_eq!((s[1].reference.as_str(), s[1].program.as_str(), s[1].time.as_str()), ("B/G-2634", "WWBOTA", "2026-12-28T10:00:00Z"));
    }

    #[test]
    fn zlota_places_from_ontheair() {
        let text = r#"[{"code":"ZLP/WC-0145","name":"Paparoa National Park","asset_type":"park","location":"POINT (171.4 -42.1)","region":"WC","is_active":true},
            {"code":"ZLH/BP-029","name":"Some Hut","asset_type":"hut","location":"POINT (176.1 -38.5)","is_active":true},
            {"code":"NZ-0053","name":"A POTA park","asset_type":"pota park","is_active":true},
            {"code":"ZLL/0001","name":"Gone","asset_type":"lake","is_active":false}]"#;
        let l = parse_zlota_list(text);
        assert_eq!(l.len(), 2, "ZLOTA's own, and active");
        let p = &l["ZLP/WC-0145"];
        assert_eq!((p.name.as_str(), p.kind.as_str(), p.latitude, p.longitude), ("Paparoa National Park", "Park", Some(-42.1), Some(171.4)));
        assert_eq!(l["ZLH/BP-029"].kind, "Hut");
    }

    #[test]
    fn an_activations_spots_from_potas_history() {
        let text = r#"[{"spotId": 2, "spotTime": "2026-12-27T02:40:45", "spotter": "W1NT-6-#", "mode": "FT8", "frequency": "7074", "band": "40m", "source": "RBN", "comments": "RBN -7 dB via W1NT-6-#"},
            {"spotId": 1, "spotTime": "2026-12-27T02:30:00", "spotter": "VK3ABC", "mode": "SSB", "frequency": "14244", "source": "Web", "comments": "thanks, 5/9"},
            {"spotId": 0, "spotTime": "2026-12-27T02:20:00", "spotter": "VK3ABC", "mode": "SSB", "frequency": "", "source": "Web"}]"#;
        let s = parse_pota_history(text, "VK2XYZ", "AU-1961");
        assert_eq!(s.len(), 2, "one with no frequency left out");
        assert_eq!((s[0].source.as_str(), s[0].freq_khz, s[0].time.as_str()), ("RBN", 7074.0, "2026-12-27T02:40:45Z"));
        assert_eq!((s[1].spotter.as_str(), s[1].comments.as_str(), s[1].reference.as_str()), ("VK3ABC", "thanks, 5/9", "AU-1961"));
    }

    #[test]
    fn a_portable_call_is_the_same_station() {
        assert!(same_station("VK2XYZ/P", "VK2XYZ"));
        assert!(same_station("vk2xyz", "VK2XYZ/P"));
        assert!(same_station("ZL/VK2XYZ", "VK2XYZ"));
        assert!(!same_station("VK2XY", "VK2XYZ"));
    }

    use super::*;

    #[test]
    fn spots_go_only_to_a_service_this_station_can_use() {
        let none = PnpConfig::default();
        let key = PnpConfig { user_id: "VK2ABC".into(), api_key: "k".into() };
        assert_eq!(spot_service("US-0034", &none), Some("POTA"));
        assert_eq!(spot_service("VKFF-0195", &none), None, "ParksnPeaks needs its API key");
        assert_eq!(spot_service("VKFF-0195", &key), Some("ParksnPeaks"));
        assert_eq!(spot_service("AUS-0133", &key), None, "AUSParks takes spots only on its website");
        assert_eq!(spot_service("B/G-2055", &none), Some("WWBOTA"));
        assert_eq!(spot_service("ZLP/WC-0145", &key), None, "ontheair.nz needs its own sign-in");
    }

    #[test]
    fn reads_both_spot_feeds() {
        let pota = r#"[{"spotId":1,"activator":"k8omb","frequency":"14080","mode":"FT4","reference":"US-2335","spotTime":"2026-12-12T00:00:26","spotter":"K3GMQ-#","comments":"RBN -17 dB","name":"Eisenhower State Park","invalid":null},
                       {"activator":"X1X","frequency":"0","mode":"SSB","reference":"US-1","spotTime":"2026-12-12T00:00:00"}]"#;
        let s = parse_pota_spots(pota);
        assert_eq!(s.len(), 1, "a spot without a frequency or a park is left out");
        assert_eq!((s[0].activator.as_str(), s[0].reference.as_str(), s[0].freq_khz, s[0].time.as_str()), ("K8OMB", "US-2335", 14080.0, "2026-12-12T00:00:26Z"));
        assert_eq!(s[0].park_name, "Eisenhower State Park");
        let pnp = r#"[{"id":20892,"comments":"","referenced_time":"2026-12-11T23:49:50.529Z","name":"Heathcote National Park [VKFF-0232] {QF55lv}","reference":"VKFF-0232","frequency":"7144.0","mode":"SSB","activator":"VK2HBG","spotter":"VK2BYF"}]"#;
        let p = parse_pnp_spots(pnp);
        assert_eq!((p[0].program.as_str(), p[0].park_name.as_str(), p[0].freq_khz), ("WWFF", "Heathcote National Park", 7144.0));
        // An AUSParks park spotted there is AUSParks', not POTA's.
        let aus = r#"[{"referenced_time":"2026-12-11T23:49:50Z","name":"Aranda Bushland Nature Reserve [AUS-0133]","reference":"AUS-0133","frequency":"7144.0","mode":"SSB","activator":"VK1AO"}]"#;
        assert_eq!(parse_pnp_spots(aus)[0].program, "AUSPARKS");
        // A summit spotted there is SOTA's.
        let summit = r#"[{"referenced_time":"2026-12-11T23:49:50Z","name":"Mount Canobolas [VK2/CW-001] {QF46}","reference":"vk2/cw-001","frequency":"7090","mode":"SSB","activator":"VK2XYZ"}]"#;
        let s = parse_pnp_spots(summit);
        assert_eq!((s[0].program.as_str(), s[0].reference.as_str(), s[0].park_name.as_str()), ("SOTA", "VK2/CW-001", "Mount Canobolas"));
    }

    #[test]
    fn finds_the_parks_nearest_a_position() {
        let dir = std::env::temp_dir().join(format!("qsox-near-{}", std::process::id()));
        let parks = Parks::new(&dir);
        let csv = "\"reference\",\"name\",\"active\",\"entityId\",\"locationDesc\",\"latitude\",\"longitude\",\"grid\"\n\
                   \"US-0034\",\"Great Smoky Mountains\",\"1\",\"291\",\"US-NC,US-TN\",\"35.6\",\"-83.5\",\"EM85\"\n\
                   \"US-0033\",\"Blue Ridge Parkway\",\"1\",\"291\",\"US-NC,US-VA\",\"35.76\",\"-82.27\",\"EM85\"\n\
                   \"US-1234\",\"Far Away\",\"1\",\"291\",\"US-CA\",\"36.0\",\"-120.0\",\"CM96\"\n";
        *parks.list.guard() = Some(Arc::new(parse_pota_list(csv)));
        // Mount Mitchell: the parkway is closest, the Smokies next, California too far.
        let near = parks.near(35.765, -82.265, 150.0, 5);
        assert_eq!(near.iter().map(|(p, _)| p.reference.as_str()).collect::<Vec<_>>(), ["US-0033", "US-0034"]);
        assert!(near[0].1 < 1.0);
        assert!(parks.can_check("US-0034") && !parks.can_check("VKFF-0195"));
    }

    #[test]
    fn reads_vkff_and_finds_the_twin_park() {
        let vkff = r#"[{"code":"VKFF-0195","name":"Georges River National Park","location":"POINT (151.0051 -33.9852)","region":"VK2-SY","is_active":true},
                       {"code":"VKFF-0232","name":"Heathcote National Park","location":"POINT (150.98 -34.13)","region":"VK2-SY","is_active":true},
                       {"code":"VKFF-9999","name":"Gone","location":"POINT (1 1)","is_active":false}]"#;
        let list = parse_vkff_list(vkff);
        assert_eq!(list.len(), 2);
        let g = &list["VKFF-0195"];
        assert_eq!((g.latitude, g.longitude, g.location.as_str()), (Some(-33.9852), Some(151.0051), "VK2-SY"));

        let dir = std::env::temp_dir().join(format!("qsox-twins-{}", std::process::id()));
        let parks = Parks::new(&dir);
        *parks.vkff.guard() = Some(Arc::new(list));
        let pota = "\"reference\",\"name\",\"active\",\"entityId\",\"locationDesc\",\"latitude\",\"longitude\",\"grid\"\n\
                    \"AU-1961\",\"Georges River National Park\",\"1\",\"150\",\"AU-NSW\",\"-33.9852\",\"151.005\",\"QF56ma\"\n";
        *parks.list.guard() = Some(Arc::new(parse_pota_list(pota)));
        // And AUSParks' Georges River, from the list built in: a three-fer.
        assert_eq!(parks.twins("AU-1961").iter().map(|p| p.reference.as_str()).collect::<Vec<_>>(), ["VKFF-0195", "AUS-2733"]);
        assert_eq!(parks.twins("vkff0195").iter().map(|p| p.reference.as_str()).collect::<Vec<_>>(), ["AU-1961", "AUS-2733"]);
        // No POTA Heathcote in this list: only its AUSParks twin.
        assert!(parks.twins("VKFF-0232").iter().all(|p| p.program == "AUSPARKS"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_potas_list() {
        let text = "\"reference\",\"name\",\"active\",\"entityId\",\"locationDesc\",\"latitude\",\"longitude\",\"grid\"\n\
                    \"AU-1961\",\"Georges River National Park\",\"1\",\"150\",\"AU-NSW\",\"-33.9852\",\"151.005\",\"QF56ma\"\n\
                    \"US-0001\",\"Acadia, \"\"the\"\" park\",\"1\",\"291\",\"US-ME\",\"44.31\",\"-68.2034\",\"FN54vh\"\n";
        let list = parse_pota_list(text);
        let p = &list["AU-1961"];
        assert_eq!((p.name.as_str(), p.location.as_str(), p.latitude, p.grid.as_str()), ("Georges River National Park", "AU-NSW", Some(-33.9852), "QF56ma"));
        assert_eq!(list["US-0001"].name, "Acadia, \"the\" park");
    }

    #[test]
    fn places_a_position_on_the_tiles() {
        // Georges River: tile 3766, 2459 at zoom 12 (as OpenStreetMap numbers them: Alfords Point, Revesby Heights).
        let (x, y) = world_pixel(-33.9852, 151.005, 12);
        assert_eq!(((x / 256.0) as u32, (y / 256.0) as u32), (3766, 2459));
        // The equator and the prime meridian are the middle of the world.
        assert_eq!(world_pixel(0.0, 0.0, 1), (256.0, 256.0));
    }

    /// Goes online: `cargo test -- --ignored prepares_parks_online`.
    #[test]
    #[ignore]
    fn prepares_parks_online() {
        let dir = std::env::temp_dir().join(format!("qsox-parks-{}", std::process::id()));
        let parks = Parks::new(&dir);
        let refs = ["AU-1961".to_string(), "vkff0195".to_string()];
        let got = tauri::async_runtime::block_on(parks.prepare(&refs, "QSOXchange/test"));
        let pota = got[0].as_ref().unwrap();
        let wwff = got[1].as_ref().unwrap();
        assert_eq!(pota.name, "Georges River National Park");
        assert_eq!((wwff.reference.as_str(), wwff.name.as_str()), ("VKFF-0195", "Georges River National Park"));
        // Offline from here: what was kept.
        let again = Parks::new(&dir);
        assert_eq!(again.lookup(&refs)[1].as_ref().unwrap().grid, "QF56MA");
        let map = again.map("AU-1961").unwrap();
        assert_eq!(map.tiles.len(), 9);
        assert!((0.33..0.67).contains(&map.x) && (0.33..0.67).contains(&map.y), "{} {}", map.x, map.y);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
