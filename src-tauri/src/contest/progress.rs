//! How a contest is going, for contest logs only: the multipliers still to work, and the run so far as a line to
//! set beside the same contest in other years (from the other logs of it in the database), as VK Contest Analyzer's
//! Missing Mults and Pace / Year on Year have them.

use super::def::{ContestDef, Dim, Formula, MultKind};
use super::{engine, rules};
use crate::dxcc::Cty;
use crate::model::{LogSetup, Qso};
use serde::Serialize;

/// One kind of multiplier, on one band or mode where the contest counts it so: how many there are, how many are
/// worked, and the ones still to work.
#[derive(Debug, Clone, Serialize)]
pub struct MissingMults {
    /// What they are: "CQ zones", "Countries", "Shires".
    pub name: String,
    /// The band they count on, for a contest that counts them on each band.
    pub band: Option<String>,
    /// The mode they count on, likewise.
    pub mode: Option<String>,
    pub worked: usize,
    pub total: usize,
    /// Each one still to work: its value as the log shows it ("Zone 5", "BU4"), and its name where it has one.
    pub missing: Vec<(String, String)>,
}

/// The values a multiplier can take, where they're a known list; None where they aren't (prefixes, calls, IOTA).
fn domain(def: &ContestDef, kind: MultKind, cty: &Cty, m: &super::def::Multiplier) -> Option<(String, Vec<(String, String)>)> {
    let plain = |v: Vec<String>| v.into_iter().map(|v| (v, String::new())).collect::<Vec<_>>();
    let list = match kind {
        MultKind::CqZone => ("CQ zones".to_string(), plain((1..=40).map(|z| format!("Zone {z}")).collect())),
        MultKind::ItuZone => ("ITU zones".to_string(), plain((1..=90).map(|z| format!("ITU {z}")).collect())),
        MultKind::Prefecture => ("Prefectures".to_string(), plain((1..=50).map(|p| format!("{p:02}")).collect())),
        MultKind::Section => ("Sections".to_string(), plain(rules::SS_SECTIONS.iter().map(|s| s.to_string()).collect())),
        MultKind::State => ("States and provinces".to_string(), plain(rules::ARRL_STATES.iter().map(|s| s.to_string()).collect())),
        MultKind::HomeArea => {
            let home = def.home.as_ref()?;
            let codes: Vec<String> = if !home.codes.is_empty() {
                home.codes.clone()
            } else if home.arrl_states {
                rules::ARRL_STATES.iter().map(|s| s.to_string()).collect()
            } else if home.sections {
                rules::SS_SECTIONS.iter().map(|s| s.to_string()).collect()
            } else {
                return None;
            };
            let mut values: Vec<String> = codes
                .into_iter()
                .map(|c| c.to_ascii_uppercase())
                .filter(|c| !home.not_mult.iter().any(|n| n.eq_ignore_ascii_case(c)))
                .map(|c| match home.mult_chars {
                    Some(n) => c.chars().take(n).collect(),
                    None => c,
                })
                .collect();
            values.sort();
            values.dedup();
            let name = if home.label.is_empty() { "Areas".to_string() } else { home.label.clone() };
            (name, plain(values))
        }
        MultKind::Number => {
            if def.number_names.is_empty() {
                return None;
            }
            let item = def.number_list.as_ref().map_or("code".to_string(), |l| l.item.clone());
            let mut name = item.clone();
            if let Some(first) = name.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            (format!("{name}s"), def.number_names.iter().map(|(c, n)| (c.clone(), n.clone())).collect())
        }
        MultKind::Country => {
            if cty.is_empty() {
                return None;
            }
            let home = def.home_dxcc();
            let values = cty
                .entities_with(m.wae)
                .into_iter()
                .filter(|e| !(m.exclude_home && home.contains(&e.dxcc)))
                .filter(|e| m.only_dxcc.is_empty() || m.only_dxcc.contains(&e.dxcc))
                .filter(|e| m.only_cont.is_empty() || m.only_cont.contains(&e.cont))
                .filter(|e| !m.call_areas.contains(&e.dxcc))
                .map(|e| (e.name.clone(), e.prefix.clone()))
                .collect();
            ("Countries".to_string(), values)
        }
        _ => return None,
    };
    let excluded = |v: &str| m.exclude.iter().any(|x| x.eq_ignore_ascii_case(v));
    Some((list.0, list.1.into_iter().filter(|(v, _)| !excluded(v)).collect()))
}

/// The multipliers still to work in a contest log: for each kind with a known list, on each band or mode it counts
/// on. Kinds that are open-ended (prefixes, calls, IOTA references, grid fields) aren't listed.
pub fn missing(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], cty: &Cty) -> Vec<MissingMults> {
    if def.general || def.is_pota() || def.is_sota() || def.is_rover(setup) {
        return Vec::new();
    }
    let eval = engine::evaluate(def, setup, qsos, cty);
    let mut modes: Vec<String> = def.modes.iter().map(|m| def.mode_group(m)).collect();
    modes.sort();
    modes.dedup();
    let mut out = Vec::new();
    for (index, m) in def.all_multipliers().enumerate() {
        // Per block or per day starts again each time: not a list to work through.
        if m.per.iter().any(|d| matches!(d, Dim::Block | Dim::Day)) {
            continue;
        }
        let Some((name, values)) = domain(def, m.kind, cty, m) else { continue };
        let bands: Vec<Option<&String>> = if m.per.contains(&Dim::Band) { def.bands.iter().map(Some).collect() } else { vec![None] };
        let mode_list: Vec<Option<&String>> = if m.per.contains(&Dim::Mode) { modes.iter().map(Some).collect() } else { vec![None] };
        for band in &bands {
            for mode in &mode_list {
                let key = |v: &str| {
                    let mut k = format!("{index}:{v}");
                    for dim in &m.per {
                        k.push('|');
                        match dim {
                            Dim::Band => k.push_str(band.map_or("", |b| b.as_str())),
                            Dim::Mode => k.push_str(mode.map_or("", |m| m.as_str())),
                            _ => {}
                        }
                    }
                    k
                };
                let still: Vec<(String, String)> = values.iter().filter(|(v, _)| !eval.mult_keys.contains(&key(v))).cloned().collect();
                out.push(MissingMults {
                    name: name.clone(),
                    band: band.cloned(),
                    mode: mode.cloned(),
                    worked: values.len() - still.len(),
                    total: values.len(),
                    missing: still,
                });
            }
        }
    }
    out
}

/// A run of the contest, as it went: after each scoring contact, the minutes since the contest started, and the
/// contacts, multipliers and score by then.
#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub log_id: i64,
    pub name: String,
    /// When that contest started (UTC).
    pub start: String,
    /// The log being written now.
    pub current: bool,
    pub points: Vec<(i64, u32, u32, f64)>,
}

/// The run so far of a log of the contest. The score along the way is the points times the multipliers by then
/// (or the points, where they're summed alone): close to the contest's own, and exact at the end for most.
pub fn run(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], cty: &Cty, log_id: i64, name: &str, current: bool) -> Run {
    let eval = engine::evaluate(def, setup, qsos, cty);
    let mut order: Vec<usize> = (0..qsos.len()).collect();
    order.sort_by_key(|&i| (qsos[i].time, qsos[i].id));
    let (mut n, mut mults, mut points) = (0u32, 0u32, 0.0f64);
    let mut out = Vec::new();
    for i in order {
        let r = &eval.results[i];
        if r.dupe || r.invalid.is_some() {
            continue;
        }
        n += 1;
        points += r.points;
        mults += r.new_mults;
        let score = match def.scoring.formula {
            Formula::SumPoints => points,
            _ => points * f64::from(mults.max(1)),
        };
        out.push(((qsos[i].time - setup.start).num_minutes(), n, mults, score));
    }
    Run { log_id, name: name.to_string(), start: setup.start.to_rfc3339(), current, points: out }
}
