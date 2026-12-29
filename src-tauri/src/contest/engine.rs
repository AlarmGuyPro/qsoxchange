use super::def::{Bonus, ContestDef, Dim, ExchField, Formula, MultKind, Multiplier, NumberRules, Points, ReworkKind, Trade, norm_code};
use super::rules;
use crate::dxcc::{Country, Cty};
use crate::model::{LogSetup, Qso};
use crate::{callsign, geo};
use chrono::{DateTime, Duration, NaiveTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
// Defaults are left out when sent to the UI, which fills them back in: most
// contacts in a long general log have nothing but defaults here.
pub struct QsoResult {
    #[serde(skip_serializing_if = "is_false")]
    pub dupe: bool,
    /// Why the contact can't count at all (wrong band, unworkable station...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid: Option<String>,
    /// Problems with the exchange; the contact still counts as worked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub points: f64,
    #[serde(skip_serializing_if = "is_false")]
    pub new_mult: bool,
    /// How many multipliers it's the first of (a new zone and a new country are two), for pace over a contest.
    #[serde(skip_serializing)]
    pub new_mults: u32,
    /// The multiplier this contact counts towards (prefix or branch), if any.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mult: String,
    #[serde(skip_serializing)]
    pub block: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<f64>,
    /// For dupes, when this station can next be worked on this band and mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_ok: Option<DateTime<Utc>>,
    /// For the latest counted contact with a station on a band and mode, when
    /// it can be worked again there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rework_at: Option<DateTime<Utc>>,
}

pub fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct GroupScore {
    pub name: String,
    pub qsos: u32,
    pub points: f64,
    pub mults: u32,
    pub score: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Score {
    pub groups: Vec<GroupScore>,
    pub total: f64,
    pub qsos: u32,
    pub dupes: u32,
    pub invalid: u32,
    pub by_band: Vec<(String, u32)>,
    /// QTCs sent or received, in contests with QTC traffic.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub qtcs: u32,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Evaluation {
    /// Same order as the QSOs passed to `evaluate`.
    pub results: Vec<QsoResult>,
    pub score: Score,
    /// Each multiplier worked, as it's counted: its index among the contest's multipliers, its value and the band
    /// or mode it counts on ("0:Zone 5|20m"). For the multipliers still to work.
    #[serde(skip)]
    pub mult_keys: HashSet<String>,
}

#[derive(Default)]
struct Tally {
    qsos: u32,
    points: f64,
    /// The multipliers worked, each with what it's worth (1, unless the contest weights it by band).
    mults: HashMap<String, f64>,
    qtcs: u32,
    blocks: BTreeMap<i64, (f64, HashSet<String>)>,
    /// Points on each UTC day, for contests scored on the best days.
    days: BTreeMap<String, f64>,
}

/// The QTC series ("1/10") a QTC row belongs to, or None for an ordinary contact. A QTC is a record of
/// earlier contacts sent to another station, as in WAE; it's kept as a row of its own in the log.
pub fn qtc_series(q: &Qso) -> Option<String> {
    q.details.adif.get("APP_QSOX_QTC").map(|_| q.details.adif.get("APP_QSOX_QTC_SERIES").cloned().unwrap_or_default())
}

/// Where the stations are, for contests that score by country, continent or zone.
struct Places<'a> {
    cty: &'a Cty,
    /// Your own country, from your callsign.
    me: Option<Country>,
    my_call: String,
}

/// Whether a station is in one of `places`: DXCC numbers, or a number and a call area ("15:0").
fn in_places(places: &[String], dxcc: u32, call: &str) -> bool {
    places.iter().any(|p| match p.split_once(':') {
        Some((n, area)) => n.trim().parse() == Ok(dxcc) && callsign::area_digit(call).map(|d| d.to_string()) == Some(area.trim().to_string()),
        None => p.trim().parse() == Ok(dxcc),
    })
}

impl<'a> Places<'a> {
    fn new(cty: &'a Cty, setup: &LogSetup) -> Self {
        Places {
            cty,
            me: cty.lookup(&setup.station.callsign),
            my_call: setup.station.callsign.clone(),
        }
    }

    fn of(&self, call: &str) -> Option<Country> {
        self.cty.lookup(call)
    }

    /// Whether your own station is in one of the contest's home countries.
    fn me_home(&self, def: &ContestDef) -> Option<bool> {
        self.me.as_ref().map(|c| def.home_dxcc().contains(&c.dxcc))
    }
}

fn group_of(def: &ContestDef, band: &str) -> usize {
    def.score_groups
        .iter()
        .position(|g| g.bands.iter().any(|b| b == band))
        .unwrap_or(0)
}

fn station_invalid(def: &ContestDef, q: &Qso, places: &Places) -> Option<String> {
    if !callsign::is_plausible(&q.call) {
        return Some("Not a valid callsign".into());
    }
    if !def.bands.iter().any(|b| b == &q.band) {
        return Some(format!("{} is not a contest band", q.band));
    }
    if !def.modes.iter().any(|m| m == &q.mode) {
        return Some(format!("{} is not a contest mode", q.mode));
    }
    if !callsign::matches_any(&q.call, &def.workable) {
        return Some("Station is not workable in this contest".into());
    }
    if !def.one_station_on.is_empty()
        && let (Some(mine), Some(theirs)) = (&places.me, places.of(&q.call))
        && mine.cont != def.one_station_on
        && !def.one_station_on_also.contains(&mine.dxcc)
        && !def.one_station_on_also.contains(&theirs.dxcc)
        // African Italy and other WAE-only countries count as Europe in WAE.
        && (theirs.cont != def.one_station_on && !(def.one_station_on == "EU" && !theirs.wae.is_empty()))
    {
        let name = match def.one_station_on.as_str() {
            "OC" => "Oceania",
            "EU" => "Europe",
            "NA" => "North America",
            "SA" => "South America",
            "AS" => "Asia",
            "AF" => "Africa",
            other => other,
        };
        return Some(format!("One of the two stations must be in {name}"));
    }
    // Asia-Pacific Sprint: one of the two must be in the region.
    if !def.one_station_in.is_empty()
        && let (Some(mine), Some(theirs)) = (&places.me, places.of(&q.call))
        && !in_places(&def.one_station_in, mine.dxcc, &places.my_call)
        && !in_places(&def.one_station_in, theirs.dxcc, &q.call)
    {
        return Some("One of the two stations must be in the contest's region".into());
    }
    // ARRL DX: stations in the 48 states and Canada work only the rest of the world,
    // and the rest of the world works only them.
    if let (Some(mine), Some(theirs)) = (places.me_home(def), places.of(&q.call))
        && !def.home_dxcc().is_empty()
    {
        let theirs_home = def.home_dxcc().contains(&theirs.dxcc);
        let home = def.home_name();
        match def.trade {
            Trade::Any => {}
            Trade::Cross if mine == theirs_home => {
                return Some(if mine {
                    format!("{home} stations work DX stations only")
                } else {
                    format!("DX stations work {home} stations only")
                });
            }
            Trade::NoAwayToAway if !mine && !theirs_home => {
                return Some("Two DX stations can't work each other".into());
            }
            _ => {}
        }
    }
    None
}

fn exchange_warning(def: &ContestDef, setup: &LogSetup, q: &Qso, places: &Places) -> Option<String> {
    let mut problems = Vec::new();
    let numeric = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    // ARRL 10 Meter: only the stations outside W/VE/XE send a serial number.
    let sends_state = matches!(def.number_rules, NumberRules::Arrl10 | NumberRules::Yudx | NumberRules::Home)
        && !def.home.as_ref().is_some_and(|h| h.home_sends_serial)
        && places.of(&q.call).is_some_and(|c| def.home_dxcc().contains(&c.dxcc));
    if def.has_field(ExchField::Serial) && !numeric(&q.rcvd_nr) && !sends_state {
        problems.push("received serial number missing".to_string());
    }
    if def.has_field(ExchField::Number) && def.number_rules.is_structured() {
        if let Some(p) = structured_problem(def, q, places) {
            problems.push(p);
        }
        // ALARA: OMs work YLs only.
        if def.number_rules == NumberRules::Alara
            && rules::alara(&setup.sent_number).is_some_and(|(_, s)| s == rules::AlaraStatus::Om)
            && rules::alara(&q.rcvd_exch).is_some_and(|(_, s)| s == rules::AlaraStatus::Om)
        {
            problems.push("OMs work YLs only: no points".to_string());
        }
    } else if def.has_field(ExchField::Number) && callsign::matches_any(&q.call, &def.number_from) {
        let missing = format!("received {} missing", def.number_label.to_lowercase());
        match &def.number_list {
            // Listed codes can have letters (e.g. shire "BU4"); check them against the list.
            Some(list) => {
                let code = norm_code(&q.rcvd_exch);
                if code.is_empty() {
                    problems.push(missing);
                } else if def.number_valid(&code) == Some(false) {
                    let zones = if list.cq_zones { " or a CQ zone" } else { "" };
                    problems.push(format!("{code} is not a listed {}{zones}", list.item));
                }
            }
            None if !numeric(&q.rcvd_exch) => problems.push(missing),
            None => {}
        }
    }
    if def.has_field(ExchField::Locator) && !def.generic {
        let n = def.locator_chars();
        if q.rcvd_locator.len() < n || !geo::is_valid(&q.rcvd_locator) {
            problems.push(format!("received locator must be at least {n} characters"));
        }
        if q.sent_locator.len() < n || !geo::is_valid(&q.sent_locator) {
            problems.push(format!("own locator must be at least {n} characters"));
        }
    }
    // A YU or YT station sends its county, so it has to be set in the log setup.
    if def.number_rules == NumberRules::Yudx && places.me_home(def) == Some(true) && rules::county(&setup.sent_number).is_none() {
        problems.push("your county isn't set: add it in the log setup".to_string());
    }
    // A station in a home country sends its code, so it has to be set in the log setup.
    if let Some(home) = def.home.as_ref().filter(|_| def.number_rules == NumberRules::Home)
        && places.me_home(def) == Some(true)
        && home.code(&setup.sent_number).is_none()
    {
        problems.push(format!("your {} isn't set: add it in the log setup", home.label.to_lowercase()));
    }
    if def.needs_countries() && places.cty.is_empty() {
        problems.push("country file not loaded (Settings, Lookups)".to_string());
    }
    if !def.in_session(setup.start, q.time) {
        problems.push("outside the contest operating periods".to_string());
    }
    (!problems.is_empty()).then(|| {
        // A capital to start, by character: the first problem can begin with what was typed, which needn't be ASCII.
        let s = problems.join(", ");
        let mut chars = s.chars();
        chars.next().map_or(s.clone(), |first| first.to_uppercase().chain(chars).collect())
    })
}

/// What's wrong with the received exchange of a contest whose exchange has a fixed shape.
fn structured_problem(def: &ContestDef, q: &Qso, places: &Places) -> Option<String> {
    let x = q.rcvd_exch.trim();
    match def.number_rules {
        NumberRules::Plain => None,
        NumberRules::CqZone => rules::cq_zone(x)
            .is_none()
            .then(|| "received CQ zone missing or not 1 to 40".to_string()),
        NumberRules::ArrlDx => {
            let theirs_home = places.of(&q.call).map(|c| def.home_dxcc().contains(&c.dxcc));
            match theirs_home {
                Some(true) => rules::arrl_state(x)
                    .is_none()
                    .then(|| "received state or province missing".to_string()),
                Some(false) => (!rules::is_power(x)).then(|| "received power missing".to_string()),
                None => (rules::arrl_state(x).is_none() && !rules::is_power(x))
                    .then(|| "received state, province or power missing".to_string()),
            }
        }
        NumberRules::Sweepstakes => rules::sweepstakes_problem(x).map(|p| format!("received exchange: {p}")),
        NumberRules::Jidx => {
            let theirs_home = places.of(&q.call).map(|c| def.home_dxcc().contains(&c.dxcc));
            match theirs_home {
                Some(true) => rules::prefecture(x)
                    .is_none()
                    .then(|| "received prefecture missing or not 1 to 50".to_string()),
                Some(false) => rules::cq_zone(x)
                    .is_none()
                    .then(|| "received CQ zone missing or not 1 to 40".to_string()),
                None => (rules::prefecture(x).is_none() && rules::cq_zone(x).is_none())
                    .then(|| "received prefecture or CQ zone missing".to_string()),
            }
        }
        NumberRules::Age => (!rules::age(x)).then(|| "received age missing".to_string()),
        NumberRules::Cq160 => {
            let theirs_home = places.of(&q.call).map(|c| def.home_dxcc().contains(&c.dxcc));
            match theirs_home {
                Some(true) => rules::arrl_state(x)
                    .is_none()
                    .then(|| "received state or province missing".to_string()),
                Some(false) => rules::cq_zone(x)
                    .is_none()
                    .then(|| "received CQ zone missing or not 1 to 40".to_string()),
                None => (rules::arrl_state(x).is_none() && rules::cq_zone(x).is_none())
                    .then(|| "received state, province or CQ zone missing".to_string()),
            }
        }
        NumberRules::Iaru => rules::iaru(x)
            .is_none()
            .then(|| "received ITU zone (1 to 90) or society missing".to_string()),
        // A state, province or Mexican state from W/VE/XE; the rest send a serial number, checked above.
        NumberRules::Arrl10 => {
            let theirs = places.of(&q.call);
            match theirs {
                Some(c) if def.home_dxcc().contains(&c.dxcc) => {
                    let ok = if c.dxcc == 50 { rules::mexican_state(x).is_some() } else { rules::ten_state(x).is_some() };
                    (!ok).then(|| "received state or province missing".to_string())
                }
                _ => None,
            }
        }
        // A YU or YT station sends its county; everyone else sends a serial number, checked above.
        NumberRules::Yudx => match places.of(&q.call) {
            Some(c) if def.home_dxcc().contains(&c.dxcc) => match rules::county(x) {
                None => Some("received county missing, like SBB".to_string()),
                Some(k) if !rules::YU_COUNTIES.contains(&k.as_str()) => Some(format!("{k} isn't a county I know: check it")),
                Some(_) => None,
            },
            _ => None,
        },
        NumberRules::FieldDay => rules::field_day(x)
            .is_none()
            .then(|| "received class and section missing, like 3A CT".to_string()),
        // Island stations send a reference and world stations nothing, so empty is fine.
        NumberRules::Iota => (!x.is_empty() && rules::iota_ref(x).is_none())
            .then(|| format!("{} is not an IOTA reference, like OC-001", x.to_ascii_uppercase())),
        // Most stations aren't in a park, so empty is fine.
        NumberRules::Pota => (!x.is_empty() && rules::park_refs(x).is_none())
            .then(|| format!("{} is not a park reference, like US-1234", x.to_ascii_uppercase())),
        // Most stations aren't on a summit, so empty is fine.
        NumberRules::Sota => (!x.is_empty() && rules::summit_ref(x).is_none())
            .then(|| format!("{} is not a summit reference, like W4C/CM-001", x.to_ascii_uppercase())),
        NumberRules::Cwt => rules::cwt(x)
            .is_none()
            .then(|| "received name and number missing, like BOB 1234".to_string()),
        NumberRules::Name => rules::name(x).is_none().then(|| "received name missing, like BOB".to_string()),
        NumberRules::Alara => rules::alara(x)
            .is_none()
            .then(|| "received name, and ALARA, YL or OM, missing, like JENNY YL".to_string()),
        NumberRules::Naqp => match rules::naqp(x) {
            None => Some("received name missing, like TREY CA".to_string()),
            // A station in the states or Canada sends where it is.
            Some((_, place)) if places.of(&q.call).is_some_and(|c| def.home_dxcc().contains(&c.dxcc)) => {
                place.and_then(|p| rules::ten_state(&p)).is_none().then(|| "received state or province missing, like TREY CA".to_string())
            }
            Some(_) => None,
        },
        NumberRules::Commonwealth => (!x.is_empty() && !rules::is_hq(x))
            .then(|| format!("{} isn't HQ: leave it empty unless the station sent HQ", x.to_ascii_uppercase())),
        NumberRules::CqWwRtty => {
            let theirs_home = places.of(&q.call).map(|c| def.home_dxcc().contains(&c.dxcc));
            match (rules::cqww_rtty(x), theirs_home) {
                (None, _) => Some("received CQ zone missing or not 1 to 40".to_string()),
                (Some((_, None)), Some(true)) => Some("received state or province missing, like 05 MA".to_string()),
                (Some((_, Some(st))), Some(true)) if rules::arrl_state(&st).is_none() => {
                    Some(format!("{st} is not a state or province"))
                }
                _ => None,
            }
        }
        // A home station sends its code; everyone else a serial number (checked above), their ITU zone, or nothing.
        NumberRules::Home => {
            let home = def.home.as_ref()?;
            match places.of(&q.call) {
                Some(c) if home.dxcc.contains(&c.dxcc) => match home.code(x) {
                    Some(_) => None,
                    None if x.is_empty() => Some(format!("received {} missing", home.label.to_lowercase())),
                    None => Some(format!("{} is not a {} I know", x.to_ascii_uppercase(), home.label.to_lowercase())),
                },
                _ if home.others_send_itu_zone => (!matches!(rules::iaru(x), Some(rules::IaruExchange::Zone(_))))
                    .then(|| "received ITU zone missing or not 1 to 90".to_string()),
                _ => None,
            }
        }
    }
}

fn local_time_factor(setup: &LogSetup, t: DateTime<Utc>, from: &str, to: &str, factor: f64) -> f64 {
    let parse = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").ok();
    let (Some(from), Some(to)) = (parse(from), parse(to)) else {
        return 1.0;
    };
    let local = (t + Duration::minutes(setup.utc_offset_minutes as i64)).time();
    let inside = if from <= to {
        local >= from && local < to
    } else {
        local >= from || local < to
    };
    if inside { factor } else { 1.0 }
}

fn category_is(def: &ContestDef, setup: &LogSetup, b: &Bonus) -> bool {
    let chosen = setup.categories.get(&b.category).cloned().or_else(|| {
        def.categories
            .iter()
            .find(|c| c.key == b.category)
            .map(|c| c.default.clone())
    });
    chosen.as_deref() == Some(b.value.as_str())
}

/// A bonus that applies to this log; `bands` lists where, for per-band bonuses.
pub struct AppliedBonus<'a> {
    pub bonus: &'a Bonus,
    pub bands: Option<Vec<String>>,
}

/// Bonuses that apply to this log, from its setup categories (or their defaults) and,
/// for per-band bonuses, the bands ticked in the setup.
pub fn applied_bonuses<'a>(def: &'a ContestDef, setup: &LogSetup) -> Vec<AppliedBonus<'a>> {
    def.scoring
        .bonus
        .iter()
        .filter_map(|b| {
            if !b.per_band {
                return category_is(def, setup, b).then_some(AppliedBonus { bonus: b, bands: None });
            }
            let bands: Vec<String> = match setup.bonus_bands.get(&b.category) {
                Some(ticked) => def.bands.iter().filter(|x| ticked.contains(x)).cloned().collect(),
                // Logs from before per-band bonuses claimed them on every band.
                None if category_is(def, setup, b) => def.bands.clone(),
                None => Vec::new(),
            };
            (!bands.is_empty()).then_some(AppliedBonus { bonus: b, bands: Some(bands) })
        })
        .collect()
}

fn bonus_factor(bonuses: &[AppliedBonus], band: &str) -> f64 {
    bonuses
        .iter()
        .filter(|a| a.bands.as_ref().is_none_or(|bands| bands.iter().any(|b| b == band)))
        .map(|a| a.bonus.factor)
        .product()
}

/// Points for a valid, non-dupe contact, plus distance for distance-scored contests.
/// Whether a contact can score points and multipliers: in contests such as All Asian DX only
/// contacts with a station on `only_continent` do, though the others are still contacts.
fn scores(def: &ContestDef, q: &Qso, places: &Places) -> bool {
    if !def.scoring.no_score_dxcc.is_empty() && places.of(&q.call).is_some_and(|c| def.scoring.no_score_dxcc.contains(&c.dxcc)) {
        return false;
    }
    def.scoring.only_continent.is_empty()
        || places.of(&q.call).is_some_and(|c| c.cont == def.scoring.only_continent)
}

fn points(def: &ContestDef, setup: &LogSetup, bonuses: &[AppliedBonus], q: &Qso, places: &Places) -> (f64, Option<f64>) {
    if !scores(def, q, places) {
        return (0.0, None);
    }
    if def.number_rules == NumberRules::Commonwealth && !commonwealth(q, places).is_some_and(|(_, scores)| scores) {
        return (0.0, None);
    }
    let (p, dist) = basic_points(def, setup, q, places);
    let p = def.scoring.round.apply(p * bonus_factor(bonuses, &q.band));
    // Points added for contacts at some UTC times (the 9A DX Contest's night hours).
    let extra = def.scoring.utc_bonus.as_ref().filter(|_| p > 0.0).map_or(0.0, |b| utc_bonus(q.time, b));
    (p + extra, dist)
}

fn utc_bonus(t: DateTime<Utc>, b: &super::def::UtcBonus) -> f64 {
    let parse = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").ok();
    let (Some(from), Some(to)) = (parse(&b.from), parse(&b.to)) else {
        return 0.0;
    };
    let now = t.time();
    let inside = if from <= to { now >= from && now < to } else { now >= from || now < to };
    if inside { b.points } else { 0.0 }
}

fn basic_points(def: &ContestDef, setup: &LogSetup, q: &Qso, places: &Places) -> (f64, Option<f64>) {
    match &def.scoring.points {
        Points::Region {
            same_country,
            same_continent,
            other_continent,
            home_points,
            continent_points,
            band_factor,
            home_to_home,
            home_other_continent,
        } => {
            let (Some(me), Some(them)) = (&places.me, places.of(&q.call)) else {
                return (0.0, None);
            };
            let me_home = def.home_dxcc().contains(&me.dxcc);
            let p = if me.dxcc == them.dxcc {
                *same_country
            } else if *home_points > 0.0 && def.home_dxcc().contains(&them.dxcc) && (!me_home || *home_to_home) {
                // YU and YT stations score 10 for everyone outside Serbia (and, in the EU DX, EU stations for each other).
                *home_points
            } else {
                let p = if me.cont == them.cont {
                    continent_points.get(&me.cont).copied().unwrap_or(*same_continent)
                } else if me_home {
                    home_other_continent.unwrap_or(*other_continent)
                } else {
                    *other_continent
                };
                p * band_factor.get(&q.band).copied().unwrap_or(1.0)
            };
            (p, None)
        }
        Points::Fixed {
            base,
            band,
            mode_points,
            foreign,
            mode,
            local_time,
            home_away,
        } => {
            let by_mode = mode_points
                .get(&q.mode)
                .or_else(|| mode_points.get(&def.mode_group(&q.mode)));
            let mut p = band.get(&q.band).or(by_mode).copied().unwrap_or(*base);
            if let Some(f) = foreign
                && callsign::matches_any(&setup.station.callsign, &f.home)
                    != callsign::matches_any(&q.call, &f.home)
            {
                p = f.points;
            }
            if let Some(away) = home_away
                && let (Some(mine), Some(theirs)) = (places.me_home(def), places.of(&q.call))
                && mine != def.home_dxcc().contains(&theirs.dxcc)
            {
                p = *away;
            }
            p *= mode
                .get(&q.mode)
                .or_else(|| mode.get(&def.mode_group(&q.mode)))
                .copied()
                .unwrap_or(1.0);
            if let Some(lt) = local_time {
                p *= local_time_factor(setup, q.time, &lt.from, &lt.to, lt.factor);
            }
            (p, None)
        }
        Points::Distance {
            band_factor,
            band_table,
            mode,
            taper_km,
            taper_divisor,
            taper_bands,
            max_locator_chars,
            step_km,
            step_up,
            step_base,
            step_min,
            step_band,
        } => {
            let n = def.locator_chars();
            if q.rcvd_locator.len() < n || q.sent_locator.len() < n {
                return (0.0, None);
            }
            let Some(d) = geo::distance_km_limited(&q.sent_locator, &q.rcvd_locator, *max_locator_chars)
            else {
                return (0.0, None);
            };
            let basic = if let Some(step) = step_km.filter(|s| *s > 0.0) {
                let steps = if *step_up { (d / step).ceil() } else { (d / step).floor() };
                (step_base + steps.max(*step_min)) * step_band.get(&q.band).copied().unwrap_or(1.0)
            } else if let Some(rows) = band_table.get(&q.band) {
                rows.iter()
                    .find(|(upto, _)| d < *upto)
                    .or(rows.last())
                    .map_or(0.0, |(_, p)| *p)
            } else {
                let mut km = d;
                if let Some(t) = taper_km
                    && taper_bands.iter().any(|b| b == &q.band)
                    && km > *t
                {
                    km = t + (km - t) / taper_divisor;
                }
                km * band_factor.get(&q.band).copied().unwrap_or(0.0)
            };
            let basic = def.scoring.round.apply(basic);
            let mode_factor = mode
                .get(&q.mode)
                .or_else(|| mode.get(&def.mode_group(&q.mode)))
                .copied()
                .unwrap_or(1.0);
            (basic * mode_factor, Some(d))
        }
        Points::ItuZone {
            own_zone,
            same_continent,
            other_continent,
            headquarters,
        } => {
            let (Some(me), Some(them)) = (&places.me, places.of(&q.call)) else {
                return (0.0, None);
            };
            // Your zone is the one you send, or the country file's for your callsign if you're a society.
            let mine = rules::iaru(&setup.sent_number)
                .and_then(|x| if let rules::IaruExchange::Zone(z) = x { Some(z) } else { None })
                .unwrap_or(me.ituz);
            let p = match rules::iaru(&q.rcvd_exch) {
                Some(rules::IaruExchange::Society(_)) => *headquarters,
                Some(rules::IaruExchange::Zone(z)) if z == mine => *own_zone,
                Some(rules::IaruExchange::Zone(_)) if me.cont == them.cont => *same_continent,
                Some(rules::IaruExchange::Zone(_)) => *other_continent,
                None => 0.0,
            };
            (p, None)
        }
        Points::Island {
            island_to_world,
            island_same_ref,
            island_other_ref,
            world_to_world,
            world_to_island,
        } => {
            let mine = rules::iota_ref(&setup.sent_number);
            let theirs = rules::iota_ref(&q.rcvd_exch);
            let p = match (&mine, &theirs) {
                (Some(_), None) => *island_to_world,
                (Some(a), Some(b)) if a == b => *island_same_ref,
                (Some(_), Some(_)) => *island_other_ref,
                (None, None) => *world_to_world,
                (None, Some(_)) => *world_to_island,
            };
            (p, None)
        }
        Points::HomeAway {
            home_home,
            home_away,
            away_home,
            away_away,
            group_dxcc,
            home_group,
            away_group,
        } => {
            let (Some(mine), Some(theirs)) = (places.me_home(def), places.of(&q.call)) else {
                return (0.0, None);
            };
            let theirs_home = def.home_dxcc().contains(&theirs.dxcc);
            let p = match (mine, theirs_home) {
                (true, true) => home_home,
                (false, true) => away_home,
                (true, false) if group_dxcc.contains(&theirs.dxcc) => home_group,
                (false, false) if group_dxcc.contains(&theirs.dxcc) => away_group,
                (true, false) => home_away,
                (false, false) => away_away,
            };
            (*p, None)
        }
        Points::Alara => {
            use rules::AlaraStatus::*;
            let mine = rules::alara(&setup.sent_number).map(|(_, s)| s);
            let p = match rules::alara(&q.rcvd_exch).map(|(_, s)| s) {
                Some(Member) => 5.0,
                Some(Yl) => 4.0,
                Some(Om) if mine != Some(Om) => 3.0,
                _ => 0.0,
            };
            (if q.mode == "CW" { p * 2.0 } else { p }, None)
        }
        Points::Sac => {
            let (Some(mine), Some(me), Some(theirs)) = (places.me_home(def), places.me.as_ref(), places.of(&q.call)) else {
                return (0.0, None);
            };
            let theirs_home = def.home_dxcc().contains(&theirs.dxcc);
            let p = match (mine, theirs_home) {
                (true, false) if theirs.cont == "EU" => 2.0,
                (true, false) => 3.0,
                (false, true) if me.cont != "EU" && matches!(q.band.as_str(), "80m" | "40m") => 3.0,
                (false, true) => 1.0,
                _ => 0.0,
            };
            (p, None)
        }
        Points::NineA => {
            let (Some(mine), Some(me), Some(theirs)) = (places.me_home(def), places.me.as_ref(), places.of(&q.call)) else {
                return (0.0, None);
            };
            let low = matches!(q.band.as_str(), "160m" | "80m");
            let theirs_home = def.home_dxcc().contains(&theirs.dxcc);
            let p = match (mine, theirs_home) {
                (true, true) => 1.0,
                (true, false) if theirs.cont == "EU" => {
                    if low {
                        4.0
                    } else {
                        2.0
                    }
                }
                (true, false) if low => 10.0,
                (true, false) if q.band == "40m" => 8.0,
                (true, false) => 6.0,
                (false, true) if low || q.band == "40m" => 10.0,
                (false, true) => 6.0,
                (false, false) if theirs.cont != me.cont => {
                    if low || q.band == "40m" {
                        6.0
                    } else {
                        3.0
                    }
                }
                (false, false) if low || q.band == "40m" => 2.0,
                (false, false) => 1.0,
            };
            (p, None)
        }
        Points::None => (0.0, None),
    }
}

/// A country's call area as a multiplier (PACC): its name and the call's digit; Canada's VO and VY districts
/// apart from the VE ones. None for a call with no digit.
fn call_area(call: &str, dxcc: u32, country: &str) -> Option<String> {
    let d = callsign::area_digit(call)?;
    let prefix = callsign::wpx_prefix(call);
    Some(match dxcc {
        1 if prefix.starts_with("VO") || prefix.starts_with("VY") => format!("{}{d}", &prefix[..2]),
        1 => format!("VE{d}"),
        _ => format!("{country} {d}"),
    })
}

/// The other station's Commonwealth call area, and whether a contact with it scores: not within your own call
/// area, and not between two of the UK's, unless it's an HQ station.
fn commonwealth(q: &Qso, places: &Places) -> Option<(String, bool)> {
    let (me, them) = (places.me.as_ref()?, places.of(&q.call)?);
    let hq = rules::is_hq(&q.rcvd_exch);
    let theirs = rules::commonwealth_area(&q.call, them.dxcc, &them.country, hq);
    let mine = rules::commonwealth_area(&places.my_call, me.dxcc, &me.country, false);
    let uk = rules::UK_AREAS.contains(&me.dxcc) && rules::UK_AREAS.contains(&them.dxcc);
    Some((theirs.clone(), hq || (theirs != mine && !uk)))
}

fn dupe_key(def: &ContestDef, setup: &LogSetup, q: &Qso, block: i64) -> String {
    let mut key = callsign::normalize(&q.call);
    for dim in &def.rework.per {
        key.push('|');
        match dim {
            Dim::Band => key.push_str(&q.band),
            Dim::Mode => key.push_str(&def.mode_group(&q.mode)),
            Dim::Block => key.push_str(&block.to_string()),
            Dim::Day => key.push_str(&q.time.format("%Y%m%d").to_string()),
        }
    }
    if def.rework.kind == ReworkKind::Block && !def.rework.per.contains(&Dim::Block) {
        key.push_str(&format!("|b{block}"));
    }
    if def.rework.new_square_resets {
        key.push_str(&format!(
            "|{}|{}",
            geo::square(&q.sent_locator),
            geo::square(&q.rcvd_locator)
        ));
    }
    // A rover in a new area is a new contact: the other station may be one, and
    // so may this log.
    if def.rover.is_some() {
        key.push_str(&format!("|{}", norm_number(&q.rcvd_exch)));
        if def.is_rover(setup) {
            key.push_str(&format!("|{}", norm_number(&q.sent_exch)));
        }
    }
    key
}

/// "007" -> "7", "00" -> "0", "bu4" -> "BU4", so numbers and codes compare
/// however they were typed.
fn norm_number(s: &str) -> String {
    let s = norm_code(s);
    let t = s.trim_start_matches('0');
    if t.is_empty() && !s.is_empty() { "0".into() } else { t.to_string() }
}

/// The multiplier a contact counts towards, before splitting by band/mode/block.
fn mult_value(def: &ContestDef, m: &Multiplier, setup: &LogSetup, q: &Qso, prefix: &str, places: &Places) -> Option<String> {
    if !callsign::matches_any(&q.call, &m.only) || !scores(def, q, places) {
        return None;
    }
    if let Some(home) = m.when_home
        && places.me_home(def) != Some(home)
    {
        return None;
    }
    let value = match m.kind {
        MultKind::Prefix => prefix.to_string(),
        MultKind::Number => {
            let n = norm_number(&q.rcvd_exch);
            let well_formed = match def.number_list {
                // Codes not on the list don't count; with no list loaded, take any code.
                Some(_) => n.chars().all(|c| c.is_ascii_alphanumeric()) && def.number_valid(&n) != Some(false),
                None => n.chars().all(|c| c.is_ascii_digit()),
            };
            if n.is_empty() || !well_formed {
                return None;
            }
            if m.not_own && n == norm_number(&setup.sent_number) {
                return None;
            }
            n
        }
        MultKind::Country => {
            let c = places.of(&q.call)?;
            if m.exclude_home && def.home_dxcc().contains(&c.dxcc) {
                return None;
            }
            if !m.only_dxcc.is_empty() && !m.only_dxcc.contains(&c.dxcc) {
                return None;
            }
            if !m.only_cont.is_empty() && !m.only_cont.contains(&c.cont) {
                return None;
            }
            if m.call_areas.contains(&c.dxcc) {
                if m.first_digit_area {
                    let d = callsign::wpx_prefix(&q.call).chars().find(|c| c.is_ascii_digit()).unwrap_or('0');
                    return Some(format!("{} {d}", c.country));
                }
                return Some(call_area(&q.call, c.dxcc, &c.country)?);
            }
            if m.wae && !c.wae.is_empty() { c.wae } else { c.country }
        }
        MultKind::CqZone => {
            // CQ WW sends the zone; elsewhere it's the country file's zone for the call.
            let zone = if matches!(def.number_rules, NumberRules::CqZone | NumberRules::Jidx) {
                rules::cq_zone(&q.rcvd_exch)?
            } else if def.number_rules == NumberRules::CqWwRtty {
                rules::cqww_rtty(&q.rcvd_exch)?.0
            } else {
                places.of(&q.call)?.cqz
            };
            format!("Zone {zone}")
        }
        MultKind::State => {
            // Only the 48 states and Canada send a state; everyone else sends power.
            let theirs = places.of(&q.call)?;
            if !def.home_dxcc().contains(&theirs.dxcc) {
                return None;
            }
            match def.number_rules {
                NumberRules::Arrl10 if theirs.dxcc == 50 => format!("XE {}", rules::mexican_state(&q.rcvd_exch)?),
                NumberRules::Arrl10 => rules::ten_state(&q.rcvd_exch)?,
                NumberRules::CqWwRtty => rules::arrl_state(&rules::cqww_rtty(&q.rcvd_exch)?.1?)?,
                NumberRules::Naqp => rules::ten_state(&rules::naqp(&q.rcvd_exch)?.1?)?,
                _ => rules::arrl_state(&q.rcvd_exch)?,
            }
        }
        // A home station that sends a code in place of its zone (9A: a licence plate) is in its country file's zone.
        MultKind::ItuZone if def.number_rules == NumberRules::Home && places.of(&q.call).is_some_and(|c| def.home_dxcc().contains(&c.dxcc)) => {
            format!("ITU {}", places.of(&q.call)?.ituz)
        }
        MultKind::ItuZone => match rules::iaru(&q.rcvd_exch)? {
            rules::IaruExchange::Zone(z) => format!("ITU {z}"),
            rules::IaruExchange::Society(_) => return None,
        },
        MultKind::Society => match rules::iaru(&q.rcvd_exch)? {
            rules::IaruExchange::Society(s) => s,
            rules::IaruExchange::Zone(_) => return None,
        },
        MultKind::Callsign => callsign::normalize(&q.call),
        MultKind::Iota => rules::iota_ref(&q.rcvd_exch)?,
        MultKind::County => {
            // Only a YU or YT station sends a county.
            let theirs = places.of(&q.call)?;
            if !def.home_dxcc().contains(&theirs.dxcc) {
                return None;
            }
            format!("YU {}", rules::county(&q.rcvd_exch)?)
        }
        MultKind::Prefecture => {
            // Only a Japanese station sends a prefecture; everyone else sends their zone.
            let theirs = places.of(&q.call)?;
            if !def.home_dxcc().contains(&theirs.dxcc) {
                return None;
            }
            rules::prefecture(&q.rcvd_exch)?
        }
        MultKind::HomeArea => {
            let home = def.home.as_ref()?;
            if !home.dxcc.contains(&places.of(&q.call)?.dxcc) {
                return None;
            }
            let code = home.code(&q.rcvd_exch)?;
            if home.not_mult.iter().any(|n| n.eq_ignore_ascii_case(&code)) {
                return None;
            }
            match home.mult_chars {
                Some(n) => code.chars().take(n).collect(),
                None => code,
            }
        }
        MultKind::GridField => {
            let loc = q.rcvd_locator.trim();
            if loc.len() < 4 || !geo::is_valid(loc) {
                return None;
            }
            loc[..2].to_ascii_uppercase()
        }
        MultKind::Section => {
            let section = rules::parse_sweepstakes(&q.rcvd_exch)?.section;
            // A DX "section" is a valid exchange, but not one of the 83.
            if !rules::SS_SECTIONS.contains(&section.as_str()) {
                return None;
            }
            section
        }
    };
    let excluded = m.exclude.iter().any(|x| match m.kind {
        MultKind::Number => norm_number(x) == value,
        _ => x.eq_ignore_ascii_case(&value),
    });
    (!excluded).then_some(value)
}

fn mult_key(def: &ContestDef, m: &Multiplier, index: usize, setup: &LogSetup, q: &Qso, value: &str, block: i64) -> String {
    // Each kind of multiplier is counted on its own: a zone and a country can share a name.
    let mut key = format!("{index}:{value}");
    for dim in &m.per {
        key.push('|');
        match dim {
            Dim::Band => key.push_str(&q.band),
            Dim::Mode => key.push_str(&def.mode_group(&q.mode)),
            Dim::Block => key.push_str(&block.to_string()),
            Dim::Day => key.push_str(&q.time.format("%Y%m%d").to_string()),
        }
    }
    // A rover counts each multiplier again from each area it operates in.
    if def.is_rover(setup) {
        key.push_str(&format!("|from {}", norm_number(&q.sent_exch)));
    }
    key
}

pub fn evaluate(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], cty: &Cty) -> Evaluation {
    if def.general {
        return evaluate_general(def, setup, qsos);
    }
    let mut order: Vec<usize> = (0..qsos.len()).collect();
    order.sort_by_key(|&i| (qsos[i].time, qsos[i].id));

    let groups = def.score_groups.len().max(1);
    let mut tallies: Vec<Tally> = (0..groups).map(|_| Tally::default()).collect();
    let mut last_worked: HashMap<String, DateTime<Utc>> = HashMap::new();
    // The result index of the contact each `last_worked` entry came from.
    let mut last_index: HashMap<String, usize> = HashMap::new();
    let mut results = vec![QsoResult::default(); qsos.len()];
    let mut dupes = 0;
    let mut qtc_count = 0;
    let mut invalid_count = 0;
    let mut by_band: BTreeMap<String, u32> = BTreeMap::new();
    let bonuses = applied_bonuses(def, setup);
    let places = Places::new(cty, setup);
    let rover_wait = def.rover.as_ref().filter(|_| def.is_rover(setup)).map(|r| r.move_minutes);
    // The rover's last contact: when, and from which area.
    let mut last_from: Option<(DateTime<Utc>, String)> = None;
    // Commonwealth: scoring contacts with each call area on each band.
    let mut area_counts: HashMap<String, u32> = HashMap::new();

    for i in order {
        let q = &qsos[i];
        let block = def.block_of(setup.start, q.time);
        let prefix = callsign::wpx_prefix(&q.call);
        let mut r = QsoResult {
            block,
            ..Default::default()
        };

        // A QTC reports earlier contacts: it scores its points and nothing else.
        if let Some(series) = qtc_series(q) {
            r.points = def.scoring.qtc_points;
            r.mult = format!("QTC {series}");
            let tally = &mut tallies[group_of(def, &q.band)];
            tally.points += r.points;
            tally.qtcs += 1;
            qtc_count += 1;
            results[i] = r;
            continue;
        }
        if let Some(reason) = station_invalid(def, q, &places) {
            r.invalid = Some(reason);
            invalid_count += 1;
            results[i] = r;
            continue;
        }
        r.warning = exchange_warning(def, setup, q, &places);
        if let Some(wait) = rover_wait {
            let from = norm_number(&q.sent_exch);
            if let Some((t, prev)) = &last_from
                && *prev != from
                && q.time < *t + Duration::minutes(wait)
            {
                let moved = format!("ess than {wait} minutes after the last contact from {prev}");
                r.warning = Some(match r.warning.take() {
                    Some(w) => format!("{w}, l{moved}"),
                    None => format!("L{moved}"),
                });
            }
            last_from = Some((q.time, from));
        }

        if def.rework.kind != ReworkKind::Off {
            let key = dupe_key(def, setup, q, block);
            match def.rework.kind {
                ReworkKind::Never => r.dupe = last_worked.contains_key(&key),
                ReworkKind::Block => {
                    r.dupe = last_worked.contains_key(&key);
                    if r.dupe {
                        r.next_ok = def.block_start(setup.start, block + 1);
                    }
                }
                ReworkKind::Interval => {
                    if let Some(t) = last_worked.get(&key) {
                        let next = *t + Duration::minutes(def.rework.minutes);
                        if q.time < next {
                            r.dupe = true;
                            r.next_ok = Some(next);
                        }
                    }
                }
                ReworkKind::Off => {}
            }
            if r.dupe {
                dupes += 1;
                results[i] = r;
                continue;
            }
            last_worked.insert(key.clone(), q.time);
            // Only the latest contact with this station shows when it can be worked again.
            if let Some(prev) = last_index.insert(key, i) {
                results[prev].rework_at = None;
            }
            r.rework_at = match def.rework.kind {
                ReworkKind::Never | ReworkKind::Off => None,
                ReworkKind::Block => def.block_start(setup.start, block + 1),
                ReworkKind::Interval => Some(q.time + Duration::minutes(def.rework.minutes)),
            };
        }
        *by_band.entry(q.band.clone()).or_default() += 1;

        let tally = &mut tallies[group_of(def, &q.band)];
        tally.qsos += 1;
        let (p, dist) = points(def, setup, &bonuses, q, &places);
        r.distance_km = dist;
        if callsign::matches_any(&q.call, &def.scoring.count_only) {
            r.points = p;
        }
        // Commonwealth: a bonus for each of the first few scoring contacts with a call area on each band.
        if def.scoring.area_bonus > 0.0
            && r.points > 0.0
            && let Some((area, _)) = commonwealth(q, &places)
        {
            let n = area_counts.entry(format!("{area}|{}", q.band)).or_insert(0u32);
            *n += 1;
            if *n <= def.scoring.area_bonus_first {
                r.points += def.scoring.area_bonus;
                r.mult = format!("{area} bonus");
                r.new_mult = *n == 1;
            }
        }
        tally.points += r.points;
        *tally.days.entry(q.time.format("%Y%m%d").to_string()).or_default() += r.points;
        let block_tally = tally.blocks.entry(block).or_default();
        block_tally.0 += r.points;
        let mut counted = Vec::new();
        for (index, m) in def.all_multipliers().enumerate() {
            if let Some(value) = mult_value(def, m, setup, q, &prefix, &places) {
                let mk = mult_key(def, m, index, setup, q, &value, block);
                block_tally.1.insert(mk.clone());
                let weight = m.band_value.get(&q.band).copied().unwrap_or(1.0);
                if tally.mults.insert(mk, weight).is_none() {
                    r.new_mult = true;
                    r.new_mults += 1;
                }
                counted.push(value);
            }
        }
        if !counted.is_empty() {
            r.mult = counted.join(", ");
        }
        results[i] = r;
    }

    let mut score = Score {
        dupes,
        invalid: invalid_count,
        by_band: by_band.into_iter().collect(),
        qtcs: qtc_count,
        ..Default::default()
    };
    for (gi, t) in tallies.iter().enumerate() {
        let name = def
            .score_groups
            .get(gi)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Total".into());
        let value = match def.scoring.formula {
            Formula::SumPoints => match def.scoring.best_days {
                Some(n) => {
                    let mut days: Vec<f64> = t.days.values().copied().collect();
                    days.sort_by(|a, b| b.total_cmp(a));
                    days.iter().take(n).sum()
                }
                None => t.points,
            },
            Formula::PointsTimesMults => t.points * t.mults.values().sum::<f64>(),
            Formula::BlockPointsTimesMults => t
                .blocks
                .values()
                .map(|(p, m)| p * m.len() as f64)
                .sum(),
        }
        .ceil();
        score.qsos += t.qsos;
        score.total += value;
        score.groups.push(GroupScore {
            name,
            qsos: t.qsos,
            points: t.points,
            mults: t.mults.values().sum::<f64>().round() as u32,
            score: value,
        });
    }
    let mult_keys = tallies.iter().flat_map(|t| t.mults.keys().cloned()).collect();
    Evaluation { results, score, mult_keys }
}

/// One of the contest's multipliers, for one contact: what it gives (if anything), and whether that was new then or which
/// contact had it first. For Debug mults.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MultStep {
    /// The kind of multiplier ("Country", "CQ zone", "Shire").
    pub kind: String,
    /// Where it counts again ("per band"), or empty when once in the contest.
    pub per: String,
    /// What the contact gives towards it, or None when it gives nothing (not in the exchange, not counted for it).
    pub value: Option<String>,
    /// The ID of the earlier contact that first counted it, or None when this one is the first (a new multiplier).
    pub first: Option<i64>,
}

fn kind_name(def: &ContestDef, kind: MultKind) -> String {
    match kind {
        MultKind::Prefix => "Prefix".into(),
        MultKind::Number => {
            let item = def.number_list.as_ref().map_or("Number".to_string(), |l| l.item.clone());
            let mut name = item;
            if let Some(first) = name.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            name
        }
        MultKind::Country => "Country".into(),
        MultKind::CqZone => "CQ zone".into(),
        MultKind::ItuZone => "ITU zone".into(),
        MultKind::State => "State or province".into(),
        MultKind::Section => "Section".into(),
        MultKind::Prefecture => "Prefecture".into(),
        MultKind::Society => "Society".into(),
        MultKind::Callsign => "Callsign".into(),
        MultKind::Iota => "IOTA".into(),
        MultKind::County => "County".into(),
        MultKind::GridField => "Grid field".into(),
        MultKind::HomeArea => "Home area".into(),
        #[allow(unreachable_patterns)]
        other => format!("{other:?}"),
    }
}

fn per_name(per: &[Dim]) -> String {
    let parts: Vec<&str> = per
        .iter()
        .map(|d| match d {
            Dim::Band => "band",
            Dim::Mode => "mode",
            Dim::Block => "period",
            Dim::Day => "day",
        })
        .collect();
    if parts.is_empty() { String::new() } else { format!("per {}", parts.join(" and ")) }
}

/// For each contact (by ID), each of the contest's multipliers: what it gives, and whether that's new or which contact
/// first had it. Worked out as `evaluate` does, from its results: dupes, invalid contacts and QTCs count for none, so
/// they have none here.
pub fn mult_trace(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], cty: &Cty, results: &[QsoResult]) -> Vec<(i64, Vec<MultStep>)> {
    if def.general {
        return Vec::new();
    }
    let places = Places::new(cty, setup);
    let mut order: Vec<usize> = (0..qsos.len()).collect();
    order.sort_by_key(|&i| (qsos[i].time, qsos[i].id));
    let mut seen: HashMap<(usize, String), i64> = HashMap::new();
    let mut out = Vec::with_capacity(qsos.len());
    for i in order {
        let q = &qsos[i];
        let r = results.get(i).cloned().unwrap_or_default();
        if r.dupe || r.invalid.is_some() || qtc_series(q).is_some() {
            out.push((q.id, Vec::new()));
            continue;
        }
        let block = def.block_of(setup.start, q.time);
        let prefix = callsign::wpx_prefix(&q.call);
        let group = group_of(def, &q.band);
        let steps = def
            .all_multipliers()
            .enumerate()
            .map(|(index, m)| {
                let value = mult_value(def, m, setup, q, &prefix, &places);
                let first = value.as_ref().and_then(|v| {
                    let key = (group, mult_key(def, m, index, setup, q, v, block));
                    match seen.get(&key) {
                        Some(id) => Some(*id),
                        None => {
                            seen.insert(key, q.id);
                            None
                        }
                    }
                });
                MultStep { kind: kind_name(def, m.kind), per: per_name(&m.per), value, first }
            })
            .collect();
        out.push((q.id, steps));
    }
    out
}

/// A general log: every contact counts, with no dupes, points or contest rules.
fn evaluate_general(def: &ContestDef, setup: &LogSetup, qsos: &[Qso]) -> Evaluation {
    // A POTA log counts each station once per band and mode on each UTC day; any other general log counts all.
    if def.is_activation() {
        return evaluate_pota(def, setup, qsos);
    }
    let mut by_band: BTreeMap<String, u32> = BTreeMap::new();
    let results = qsos
        .iter()
        .map(|q| {
            *by_band.entry(q.band.clone()).or_default() += 1;
            QsoResult::default()
        })
        .collect();
    Evaluation {
        mult_keys: HashSet::new(),
        results,
        score: Score {
            qsos: qsos.len() as u32,
            by_band: by_band.into_iter().collect(),
            ..Default::default()
        },
    }
}

/// A POTA log: a second contact with a station on the same band and mode (CW, phone or data) on the same UTC
/// day is a dupe, workable again from 00:00 UTC.
fn evaluate_pota(def: &ContestDef, setup: &LogSetup, qsos: &[Qso]) -> Evaluation {
    let mut order: Vec<usize> = (0..qsos.len()).collect();
    order.sort_by_key(|&i| (qsos[i].time, qsos[i].id));
    let mut results = vec![QsoResult::default(); qsos.len()];
    let mut worked: HashMap<String, usize> = HashMap::new();
    let mut by_band: BTreeMap<String, u32> = BTreeMap::new();
    let (mut counted, mut dupes) = (0u32, 0u32);
    for i in order {
        let q = &qsos[i];
        let key = dupe_key(def, setup, q, 0);
        let next_day = (q.time.date_naive() + Duration::days(1)).and_hms_opt(0, 0, 0).map(|t| t.and_utc());
        if worked.contains_key(&key) {
            results[i].dupe = true;
            results[i].next_ok = next_day;
            dupes += 1;
            continue;
        }
        // Only the latest contact with the station shows when it can be worked again.
        if let Some(prev) = worked.insert(key, i) {
            results[prev].rework_at = None;
        }
        results[i].rework_at = next_day;
        results[i].points = 1.0;
        // A park or summit mistyped: the contact still counts.
        let theirs = q.rcvd_exch.trim();
        if !theirs.is_empty() {
            if def.is_sota() {
                if rules::summit_ref(theirs).is_none() {
                    results[i].warning = Some(format!("{} is not a summit reference, like W4C/CM-001", theirs.to_ascii_uppercase()));
                }
            } else if rules::park_refs(theirs).is_none() {
                results[i].warning = Some(format!("{} is not a park reference, like US-1234", theirs.to_ascii_uppercase()));
            }
        }
        counted += 1;
        *by_band.entry(q.band.clone()).or_default() += 1;
    }
    Evaluation {
        mult_keys: HashSet::new(),
        results,
        score: Score {
            qsos: counted,
            dupes,
            by_band: by_band.into_iter().collect(),
            ..Default::default()
        },
    }
}

/// Evaluate a contact that hasn't been logged yet, as if it were logged now.
pub fn check(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], draft: &Qso, cty: &Cty) -> QsoResult {
    let mut all: Vec<Qso> = qsos.to_vec();
    all.push(draft.clone());
    evaluate(def, setup, &all, cty).results.pop().unwrap_or_default()
}
