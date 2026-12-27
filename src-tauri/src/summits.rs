//! SOTA's summits: the official list (storage.sota.org.uk/summitslist.csv, about 25 MB, every summit in the world
//! with its name, height, points and position), downloaded once and kept for the field, where there's often no
//! internet. For the summits near you when starting a summit activation, and a summit's name and grid.

use crate::lock::LockExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const SUMMITS_URL: &str = "https://storage.sota.org.uk/summitslist.csv";

/// Not fetched until SOTA has approved QSOXchange, as its API terms ask and as agreed on #13 and #14: until then a
/// summit log takes references as typed, and nothing is asked of SOTA. The one switch, with SOTA_DATA_ALLOWED in
/// src/lib/sota.ts.
pub const SUMMITS_ALLOWED: bool = false;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summit {
    /// W4C/CM-001.
    pub reference: String,
    pub name: String,
    pub association: String,
    pub region: String,
    pub altitude_m: i32,
    pub points: u32,
    pub latitude: f64,
    pub longitude: f64,
}

/// The list kept: how many summits, and when it was fetched.
#[derive(Debug, Clone, Serialize)]
pub struct SummitsStatus {
    pub count: usize,
    pub updated: Option<String>,
}

pub struct Summits {
    path: PathBuf,
    list: Mutex<Option<Arc<Vec<Summit>>>>,
}

impl Summits {
    pub fn new(config_dir: &Path) -> Self {
        Summits { path: config_dir.join("summits").join("summitslist.csv"), list: Mutex::new(None) }
    }

    fn list(&self) -> Arc<Vec<Summit>> {
        let mut guard = self.list.guard();
        if let Some(list) = guard.as_ref() {
            return list.clone();
        }
        let today = chrono::Utc::now().date_naive();
        let list = Arc::new(std::fs::read_to_string(&self.path).map(|t| parse(&t, today)).unwrap_or_default());
        *guard = Some(list.clone());
        list
    }

    pub fn status(&self) -> SummitsStatus {
        let updated = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        SummitsStatus { count: self.list().len(), updated }
    }

    /// Keep a newly downloaded list, if it reads as one.
    pub fn install(&self, text: &str) -> Result<SummitsStatus, String> {
        let list = parse(text, chrono::Utc::now().date_naive());
        if list.len() < 10_000 {
            return Err("SOTA's summit list didn't download properly: try again later".into());
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&self.path, text).map_err(|e| format!("Couldn't keep SOTA's summit list: {e}"))?;
        *self.list.guard() = Some(Arc::new(list));
        Ok(self.status())
    }

    /// The summits nearest a position, closest first, within `within_km`, at most `limit`: each with how far it is.
    pub fn near(&self, lat: f64, lon: f64, within_km: f64, limit: usize) -> Vec<(Summit, f64)> {
        let list = self.list();
        // A cheap box first (a degree of latitude is 111 km), then the distance for the few inside it.
        let dlat = within_km / 111.0;
        let dlon = within_km / (111.0 * lat.to_radians().cos().abs().max(0.05));
        let mut out: Vec<(Summit, f64)> = list
            .iter()
            .filter(|s| (s.latitude - lat).abs() <= dlat && (s.longitude - lon).abs() <= dlon)
            .filter_map(|s| {
                let km = crate::geo::distance_between(lat, lon, s.latitude, s.longitude);
                (km <= within_km).then(|| (s.clone(), km))
            })
            .collect();
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out.truncate(limit);
        out
    }

    /// A summit by its reference (W4C/CM-001), if it's in the list and still valid.
    pub fn lookup(&self, reference: &str) -> Option<Summit> {
        let r = crate::contest::rules::summit_ref(reference)?;
        self.list().iter().find(|s| s.reference == r).cloned()
    }
}

/// The summits in SOTA's list that are valid on `today` (summits are retired, and new ones added from a date).
/// The list's first line is its title ("SOTA Summits List (Date=…)"), the second its columns.
pub fn parse(text: &str, today: chrono::NaiveDate) -> Vec<Summit> {
    let mut lines = text.lines();
    let header = lines.by_ref().take(3).find(|l| l.starts_with("SummitCode,"));
    let Some(header) = header else { return Vec::new() };
    let cols = crate::parks::csv_fields(header);
    let col = |name: &str| cols.iter().position(|c| c.trim() == name);
    let (Some(code), Some(name), Some(assoc), Some(region), Some(alt), Some(lon), Some(lat), Some(points), Some(from), Some(to)) = (
        col("SummitCode"),
        col("SummitName"),
        col("AssociationName"),
        col("RegionName"),
        col("AltM"),
        col("Longitude"),
        col("Latitude"),
        col("Points"),
        col("ValidFrom"),
        col("ValidTo"),
    ) else {
        return Vec::new();
    };
    let date = |s: &str| chrono::NaiveDate::parse_from_str(s.trim(), "%d/%m/%Y").ok();
    lines
        .filter_map(|line| {
            let f = crate::parks::csv_fields(line);
            let get = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or_default();
            if date(get(from)).is_some_and(|d| d > today) || date(get(to)).is_some_and(|d| d < today) {
                return None;
            }
            Some(Summit {
                reference: crate::contest::rules::summit_ref(get(code))?,
                name: get(name).to_string(),
                association: get(assoc).to_string(),
                region: get(region).to_string(),
                altitude_m: get(alt).parse().unwrap_or(0),
                points: get(points).parse().unwrap_or(0),
                latitude: get(lat).parse().ok()?,
                longitude: get(lon).parse().ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "SOTA Summits List (Date=26/12/2026)
SummitCode,AssociationName,RegionName,SummitName,AltM,AltFt,GridRef1,GridRef2,Longitude,Latitude,Points,BonusPoints,ValidFrom,ValidTo,ActivationCount,ActivationDate,ActivationCall
VK2/HU-001,\"Australia - NSW\",\"Hunter\",\"Woolooma Range\",1410,4626,151.4,-32.0,151.4,-32.0,8,0,01/01/2010,31/12/2099,10,01/01/2026,VK2YI
VK2/HU-002,\"Australia (New South Wales)\",\"Hunter\",\"Sample Peak, North\",1586,5203,151.5,-31.9,151.5,-31.9,10,3,01/01/2010,31/12/2099,0,,
VK2/HU-099,\"Australia (New South Wales)\",\"Hunter\",\"Retired Hill\",500,1640,151.45,-32.0,151.45,-32.0,1,0,01/01/2010,31/12/2020,0,,
";

    #[test]
    fn reads_the_list_leaving_out_retired_summits() {
        let list = parse(SAMPLE, chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap());
        assert_eq!(list.iter().map(|s| s.reference.as_str()).collect::<Vec<_>>(), ["VK2/HU-001", "VK2/HU-002"]);
        let s = &list[1];
        assert_eq!((s.name.as_str(), s.altitude_m, s.points, s.region.as_str()), ("Sample Peak, North", 1586, 10, "Hunter"));
        assert_eq!((s.latitude, s.longitude), (-31.9, 151.5));
    }

    #[test]
    fn the_nearest_summits_first() {
        let dir = std::env::temp_dir().join(format!("qsox-summits-{}", std::process::id()));
        let summits = Summits::new(&dir);
        *summits.list.guard() = Some(Arc::new(parse(SAMPLE, chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap())));
        let near = summits.near(-31.95, 151.48, 30.0, 5);
        assert_eq!(near.iter().map(|(s, _)| s.reference.as_str()).collect::<Vec<_>>(), ["VK2/HU-002", "VK2/HU-001"]);
        assert!(near[0].1 < 10.0);
        assert!(summits.near(-20.0, 140.0, 30.0, 5).is_empty());
        assert_eq!(summits.lookup("vk2/hu001").map(|s| s.name), Some("Woolooma Range".into()));
    }
}

