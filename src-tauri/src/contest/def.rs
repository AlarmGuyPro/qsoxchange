use chrono::{DateTime, Duration, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A contest's rules, loaded from a TOML file so they can be changed without a rebuild.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContestDef {
    pub id: String,
    pub name: String,
    /// A general log for everyday and DX operating: no contest period, scoring or dupes.
    #[serde(default)]
    pub general: bool,
    /// The operator names it and chooses the exchange. No dupes and no score.
    #[serde(default)]
    pub generic: bool,
    pub cabrillo_name: String,
    /// Where the contest comes from, for grouping the list: "Worldwide", "North America", "Asia",
    /// "Europe", "Australia & Oceania". Empty for contests that don't belong to one.
    #[serde(default)]
    pub region: String,
    /// Other names loggers call this contest, e.g. N1MM's "OCEANIASSB".
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub rules_url: String,
    pub duration_minutes: i64,
    /// UTC time of day the contest normally starts, "HH:MM".
    pub default_start_utc: String,
    pub bands: Vec<String>,
    /// Cabrillo modes accepted in this contest: PH, CW, RY, DG.
    pub modes: Vec<String>,
    /// Modes that are treated as the same mode for dupes and multipliers, e.g. RY = "CW".
    #[serde(default)]
    pub mode_groups: BTreeMap<String, String>,
    pub exchange: Vec<ExchField>,
    /// Name of the `number` field, e.g. "Branch".
    #[serde(default = "default_number_label")]
    pub number_label: String,
    /// Prefixes of stations that send the `number` field. Empty means everyone.
    #[serde(default)]
    pub number_from: Vec<String>,
    /// An official list of codes for the `number` field, e.g. VK Shires codes like
    /// "BU4". With a list, the field takes letters as well as digits.
    #[serde(default)]
    pub number_list: Option<NumberList>,
    /// The listed codes and what they stand for, read from `number_list` when the
    /// contests load. Empty when there is no list or it couldn't be read.
    #[serde(default, skip_deserializing)]
    pub number_names: BTreeMap<String, String>,
    /// Why `number_list` couldn't be read.
    #[serde(default, skip_deserializing)]
    pub number_list_error: Option<String>,
    /// New logs default to a separate serial number series on each band.
    /// When true the setup dialog has no checkbox: every log uses one series per band.
    #[serde(default)]
    pub serial_per_band: bool,
    /// When the chosen categories match, the setup dialog ticks separate serials per band.
    /// Off unless a contest's rules restart the serial for some multi-operator entries.
    #[serde(default)]
    pub serial_per_band_when: SerialPerBandWhen,
    /// Prefixes (e.g. "VK", "ZL") of stations that may be worked. Empty means anyone.
    #[serde(default)]
    pub workable: Vec<String>,
    pub rework: Rework,
    #[serde(default)]
    pub blocks: Option<Blocks>,
    /// Operating periods within the contest, for contests with breaks. Empty means
    /// the whole contest is one period.
    #[serde(default)]
    pub sessions: Vec<Session>,
    pub scoring: Scoring,
    #[serde(default)]
    pub multiplier: Option<Multiplier>,
    /// Further multipliers, counted together with `multiplier`: CQ WW has zones and
    /// countries, each once per band.
    #[serde(default)]
    pub multipliers: Vec<Multiplier>,
    /// How the `number` field is read and checked, for contests whose exchange has a
    /// fixed shape (a CQ zone, a state or a power, or the Sweepstakes parts).
    #[serde(default)]
    pub number_rules: NumberRules,
    /// Who may work whom, when stations are home or away.
    #[serde(default)]
    pub trade: Trade,
    /// A continent ("OC") at least one of the two stations must be on: Oceania DX
    /// stations work anyone, and everyone else works only Oceania.
    #[serde(default)]
    pub one_station_on: String,
    /// DXCC entities that count as on `one_station_on` too (NAQP: Hawaii, which is in Oceania, counts as North
    /// America).
    #[serde(default)]
    pub one_station_on_also: Vec<u32>,
    /// How long single operators may be on the air, in minutes (NAQP: 600 of the 720), shown against the time
    /// used in Contest info. None where there's no limit.
    #[serde(default)]
    pub max_on_minutes: Option<u32>,
    /// How long a gap between contacts must be to count as off time (30 minutes unless the rules say longer, as
    /// CQ WPX RTTY's 60).
    #[serde(default)]
    pub min_off_minutes: Option<u32>,
    /// Bands scored as separate entries, e.g. HF and VHF+ in the John Moyle Field Day.
    #[serde(default)]
    pub score_groups: Vec<ScoreGroup>,
    #[serde(default)]
    pub categories: Vec<CategoryField>,
    /// Stations that move between `number` areas during the contest, e.g. VK Shires rovers.
    #[serde(default)]
    pub rover: Option<Rover>,
    /// For `number_rules = "home"`: the countries whose stations send a code (a state, a section, an
    /// oblast), and what the code can be. Everyone else sends a serial number, or nothing.
    #[serde(default)]
    pub home: Option<HomeArea>,
    /// Places at least one of the two stations must be in, as DXCC entity numbers ("339" for Japan), or a
    /// number and a call area ("15:0" for Asiatic Russia's 0 district), as in the Asia-Pacific Sprint.
    #[serde(default)]
    pub one_station_in: Vec<String>,
    /// When the contest runs, for the contests on now and coming up: a rule for each time of year it's held (NAQP
    /// twice, the Asia-Pacific Sprint three times). Empty for logs that aren't contests, and contests without one.
    #[serde(default)]
    pub schedule: Vec<Schedule>,
}

/// One rule for when a contest runs. The day it counts from is one of: a full weekend of `month` (both its Saturday
/// and Sunday in the month; the day is the Saturday), the `nth` `day` of `month`, the Saturday nearest `near` (a
/// day of `month`), the `date` of `month`, or every `day` (`weekly`). The contest starts `offset_days` from that day
/// at each of the `at` times, and runs `minutes` (or the contest's `duration_minutes`). One-offs set in each year's
/// rules are `dates`, exact starts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    /// 1 to 12.
    pub month: Option<u32>,
    /// "first", "second", "third", "fourth" or "last".
    pub weekend: Option<String>,
    pub nth: Option<String>,
    /// "sun" to "sat".
    pub day: Option<String>,
    /// The day of the month the Saturday is nearest to (the WIA Remembrance Day: the weekend closest to 15 August).
    pub near: Option<u32>,
    /// A day of the month (1 for the 1st).
    pub date: Option<u32>,
    pub weekly: bool,
    pub offset_days: i64,
    /// UTC start times, "HH:MM", from 00:00 to 47:59 (past 24:00 is the next day: CWT's 0300 the day after). The
    /// contest's `default_start_utc` when empty.
    pub at: Vec<String>,
    pub minutes: Option<i64>,
    /// Never on the 1st of the month: a week later if it would be (ARRL RTTY Roundup, never on 1 January).
    pub not_first: bool,
    /// Exact starts, "YYYY-MM-DD HH:MM" UTC, for contests whose dates are set each year (Stew Perry, WW Digi).
    pub dates: Vec<String>,
}

const NTHS: [&str; 5] = ["first", "second", "third", "fourth", "last"];
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

impl Schedule {
    fn validate(&self, id: &str) -> Result<(), String> {
        let bad = |what: &str| Err(format!("{id}: schedule: {what}"));
        if !self.dates.is_empty() {
            for d in &self.dates {
                if chrono::NaiveDateTime::parse_from_str(d, "%Y-%m-%d %H:%M").is_err() {
                    return bad(&format!("date \"{d}\" isn't YYYY-MM-DD HH:MM"));
                }
            }
            return Ok(());
        }
        let kinds = [self.weekend.is_some(), self.nth.is_some(), self.near.is_some(), self.date.is_some(), self.weekly];
        if kinds.iter().filter(|k| **k).count() != 1 {
            return bad("needs one of weekend, nth, near, date, weekly or dates");
        }
        if !self.weekly && !matches!(self.month, Some(1..=12)) {
            return bad("month must be 1 to 12");
        }
        if let Some(w) = self.weekend.as_ref().or(self.nth.as_ref()) {
            if !NTHS.contains(&w.as_str()) {
                return bad(&format!("\"{w}\" isn't first, second, third, fourth or last"));
            }
        }
        if (self.nth.is_some() || self.weekly) && !self.day.as_deref().is_some_and(|d| DAYS.contains(&d)) {
            return bad("day must be sun, mon, tue, wed, thu, fri or sat");
        }
        if matches!(self.date.or(self.near), Some(0) | Some(32..)) {
            return bad("the day of the month must be 1 to 31");
        }
        for t in &self.at {
            let ok = t.split_once(':').is_some_and(|(h, m)| {
                h.len() == 2 && m.len() == 2 && h.parse::<u32>().is_ok_and(|h| h < 48) && m.parse::<u32>().is_ok_and(|m| m < 60)
            });
            if !ok {
                return bad(&format!("time \"{t}\" isn't HH:MM"));
            }
        }
        Ok(())
    }
}

/// The stations that send a code of their own in place of a serial number, and the codes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HomeArea {
    /// DXCC entity numbers of the countries whose stations send a code, e.g. [291, 1] for W and VE.
    pub dxcc: Vec<u32>,
    /// What one code is called, e.g. "State or province", "Oblast". Not needed where the home stations send no code
    /// of their own (SAC).
    #[serde(default)]
    pub label: String,
    /// What the home stations are called in messages, e.g. "Scandinavian" ("W/VE" if not given).
    #[serde(default)]
    pub name: String,
    /// The valid codes. Empty takes any letters and digits.
    #[serde(default)]
    pub codes: Vec<String>,
    /// The codes are the 48 states, DC and the Canadian provinces and territories, as ARRL DX has them.
    #[serde(default)]
    pub arrl_states: bool,
    /// The codes are the ARRL/RAC sections (TER, for the northern territories, counts as NT).
    #[serde(default)]
    pub sections: bool,
    /// Everyone else sends their ITU zone (the 9A DX Contest), not a serial number.
    #[serde(default)]
    pub others_send_itu_zone: bool,
    /// Everyone else sends nothing beyond the report (ARRL 160), not a serial number.
    #[serde(default)]
    pub others_send_nothing: bool,
    /// Home stations send a serial number as well as their code (UBA: "599 001 ACC").
    #[serde(default)]
    pub home_sends_serial: bool,
    /// Only the first this many characters of a code are the multiplier (WAG: a DOK's first letter, its district).
    #[serde(default)]
    pub mult_chars: Option<usize>,
    /// Codes that are valid but not multipliers (WAG's NM for a non-member, UBA's XXX).
    #[serde(default)]
    pub not_mult: Vec<String>,
}

impl HomeArea {
    /// A code as it's counted: in capitals, and checked against the list where there is one. None if it
    /// isn't one.
    pub fn code(&self, s: &str) -> Option<String> {
        let s = s.trim().to_ascii_uppercase();
        if s.is_empty() {
            return None;
        }
        if self.arrl_states {
            return crate::contest::rules::arrl_state(&s);
        }
        if self.sections {
            let s = if s == "TER" { "NT".to_string() } else { s };
            return crate::contest::rules::SS_SECTIONS.contains(&s.as_str()).then_some(s);
        }
        if !self.codes.is_empty() {
            return self.codes.iter().any(|c| c.eq_ignore_ascii_case(&s)).then_some(s);
        }
        s.chars().all(|c| c.is_ascii_alphanumeric()).then_some(s)
    }
}

fn default_number_label() -> String {
    "Nr".into()
}

/// A file of valid `number` codes in the user's contests folder, so it can be
/// replaced whenever the organisers publish a new one. Read in the layout of the
/// WIA's `Shire.db3` for VKCL: an SQLite table `shireTbl` with
/// `shire_shireCode`, `shire_shireName` and `shire_stateName`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NumberList {
    /// File name within the contests folder, e.g. "Shire.db3".
    pub file: String,
    /// What one code is called, for messages, e.g. "shire".
    #[serde(default = "default_list_item")]
    pub item: String,
    /// CQ zones 1 to 40 are valid too (sent by stations outside the listed area).
    #[serde(default)]
    pub cq_zones: bool,
    /// Where to download the current list.
    #[serde(default)]
    pub url: String,
}

/// Rovers send the `number` of wherever they are now, so it can change from one
/// contact to the next. A rover in a new area is a new contact for everyone, and
/// counts its multipliers again there.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rover {
    /// The setup category that makes the log a rover's, e.g. CATEGORY-STATION = ROVER.
    pub category: String,
    pub value: String,
    /// Minutes a rover must wait after moving before its next contact.
    #[serde(default)]
    pub move_minutes: i64,
}

fn default_list_item() -> String {
    "code".into()
}

/// A received code as compared and logged: trimmed and in capitals.
pub fn norm_code(s: &str) -> String {
    s.trim().to_ascii_uppercase()
}

/// Which category choices should tick "separate serial numbers on each band".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerialPerBandWhen {
    #[default]
    Never,
    /// Any `CATEGORY-OPERATOR` of `MULTI-OP`, including multi-single.
    MultiOp,
    /// `MULTI-OP` with `CATEGORY-TRANSMITTER` of `TWO` or `UNLIMITED`.
    /// Single-op and multi-one keep one series across all bands.
    MultiTx,
}

/// What the `number` field holds, when it has a fixed shape.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberRules {
    /// A number or code the contest file describes (the default).
    #[default]
    Plain,
    /// A CQ zone, 1 to 40.
    CqZone,
    /// ARRL International DX: a US state or Canadian province from W/VE stations,
    /// and the power in watts from everyone else.
    ArrlDx,
    /// ARRL Sweepstakes: precedence, check and section, as in "A 72 CT".
    Sweepstakes,
    /// JIDX: a Japanese station sends its prefecture number (1 to 50), everyone else their CQ zone.
    Jidx,
    /// All Asian DX: the operator's age, two digits.
    Age,
    /// CQ 160: a US state or Canadian province from W/VE stations, a CQ zone from everyone else.
    Cq160,
    /// IARU HF: an ITU zone, or an IARU member society's abbreviation from its headquarters station.
    Iaru,
    /// ARRL 10 Meter: a state, province or Mexican state from W/VE/XE stations, a serial number from the rest.
    Arrl10,
    /// ARRL Field Day: class and section, as in "3A CT".
    FieldDay,
    /// CWops CWT: a name, then a member number (or, for a non-member, state, province or prefix).
    Cwt,
    /// A name alone (ICWC MST: the name, with a serial number in its own box).
    Name,
    /// RSGB IOTA: an island station's IOTA reference (OC-001); world stations send none.
    Iota,
    /// YUDX: a YU or YT station sends its county (SBB); everyone else sends a serial number.
    Yudx,
    /// Parks on the Air: the park or parks you're activating (US-1234), and the other station's for a
    /// park-to-park contact (none from a hunter at home).
    Pota,
    /// Summits on the Air: the summit you're activating (W4C/CM-001), and the other station's for a
    /// summit-to-summit contact (none from a chaser at home).
    Sota,
    /// CQ WW RTTY: a CQ zone, and from a station in the 48 states or Canada its state or province too ("05 MA").
    CqWwRtty,
    /// RSGB Commonwealth: the received box is empty, or HQ from a society's headquarters station. Each call area
    /// (VK2, VE3, G, GM ...; HQ stations each one of their own) gives a bonus for the first contacts on each band;
    /// contacts within your own call area, and between the UK's, don't score.
    Commonwealth,
    /// A code from the stations of the contest's home countries (`[home]`), a serial number (or nothing) from the
    /// rest: a state in the RTTY Roundup, a section in ARRL 160, an oblast in the Russian DX Contest.
    Home,
    /// NAQP: the operator's name, and from a North American station its location: a state (Alaska and Hawaii
    /// included), DC, a Canadian province or territory, or another North American country's prefix ("TREY CA").
    /// Stations outside North America send the name only ("AKI", logged as "AKI DX").
    Naqp,
    /// The ALARA Contest: the operator's name and whether they're an ALARA member, another YL or an OM ("JENNY
    /// ALARA", "SUE YL", "BOB OM"), in either order.
    Alara,
}

/// Who may work whom, in contests where stations are "home" or "away" (W/VE and the rest, or Japan and DX).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trade {
    /// Home stations work only away stations and the other way round (ARRL DX, JIDX).
    #[default]
    Cross,
    /// Anyone works anyone (CQ 160).
    Any,
    /// Only two away stations can't work each other (WAG: stations outside Germany work only German ones).
    NoAwayToAway,
}

impl NumberRules {
    /// Entered as capitals, with letters and spaces allowed.
    pub fn is_structured(self) -> bool {
        self != NumberRules::Plain
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExchField {
    Rst,
    Serial,
    /// A fixed number chosen at setup, e.g. years licensed in the Remembrance Day
    /// contest or an NZART branch number. Stored apart from the serial, so a
    /// contest can use both.
    Number,
    Locator,
    /// Free text, such as an air temperature or a shire code. Not checked.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dim {
    Band,
    Mode,
    Block,
    /// The UTC day: POTA counts each station once per band and mode on each day.
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReworkKind {
    /// Each station once per `per` for the whole contest.
    Never,
    /// Every contact counts. Nothing is a dupe.
    Off,
    /// Once per `per` in each time block.
    Block,
    /// Again after `minutes` have passed.
    Interval,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rework {
    pub kind: ReworkKind,
    #[serde(default)]
    pub minutes: i64,
    #[serde(default)]
    pub per: Vec<Dim>,
    /// Either station moving to a new 4-character grid square allows an immediate rework.
    #[serde(default)]
    pub new_square_resets: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Blocks {
    pub minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Minutes after the contest start.
    pub start_minute: i64,
    pub minutes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Formula {
    SumPoints,
    PointsTimesMults,
    /// Sum over blocks of (points in block x multipliers in block).
    BlockPointsTimesMults,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scoring {
    pub formula: Formula,
    pub points: Points,
    /// Prefixes whose contacts score points. Empty means all workable stations.
    #[serde(default)]
    pub count_only: Vec<String>,
    /// Points for each QTC sent or received, in contests with QTC traffic (WAE).
    #[serde(default)]
    pub qtc_points: f64,
    /// A continent ("AS") the other station must be on for the contact to score points
    /// and multipliers; other contacts still count as contacts, as in All Asian DX.
    #[serde(default)]
    pub only_continent: String,
    /// Rounding of each contact's basic distance score, and of its points after
    /// mode factors and bonuses.
    #[serde(default)]
    pub round: Round,
    /// Factors applied to every contact when a setup category has a given value,
    /// e.g. x1.5 for CATEGORY-POWER = QRP, or to the bands ticked in the setup for
    /// per-band bonuses.
    #[serde(default)]
    pub bonus: Vec<Bonus>,
    /// The score is the points of the best this many UTC days (Ross Hull: 7), for `sum_points`.
    #[serde(default)]
    pub best_days: Option<usize>,
    /// Bonus points for each of the first `area_bonus_first` scoring contacts with a call area on each band
    /// (Commonwealth: 20 for each of the first three).
    #[serde(default)]
    pub area_bonus: f64,
    #[serde(default)]
    pub area_bonus_first: u32,
    /// Points added to each scoring contact made between two UTC times (the 9A DX Contest: 2, from 2300 to 0459).
    #[serde(default)]
    pub utc_bonus: Option<UtcBonus>,
    /// DXCC entities whose contacts score nothing and count for no multiplier (UBA: Russia and Belarus).
    #[serde(default)]
    pub no_score_dxcc: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Round {
    #[default]
    None,
    Nearest,
    Up,
}

impl Round {
    pub fn apply(self, x: f64) -> f64 {
        // Products like 37.5 x 1.5 x 1.2 land a hair below .5; snap before rounding.
        let x = if self == Round::None { x } else { (x * 1e9).round() / 1e9 };
        match self {
            Round::None => x,
            Round::Nearest => x.round(),
            Round::Up => x.ceil(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bonus {
    pub category: String,
    pub value: String,
    pub factor: f64,
    /// Claimed band by band (`LogSetup::bonus_bands`) rather than through the category.
    #[serde(default)]
    pub per_band: bool,
    /// Shown next to the band checkboxes for per-band bonuses.
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Points {
    Fixed {
        #[serde(default = "one")]
        base: f64,
        /// Per-band points; bands not listed score `base`.
        #[serde(default)]
        band: BTreeMap<String, f64>,
        /// Per-mode points, used instead of `base`, e.g. PH 3 and CW 5.
        #[serde(default)]
        mode_points: BTreeMap<String, f64>,
        /// Contacts between a home-country station and an overseas one score differently.
        #[serde(default)]
        foreign: Option<Foreign>,
        /// Per-mode multiplying factor.
        #[serde(default)]
        mode: BTreeMap<String, f64>,
        #[serde(default)]
        local_time: Option<LocalTimeBonus>,
        /// Points for a contact between a home station and an away one (`[home]`), e.g. 5 in ARRL 160,
        /// where two home stations score `base`.
        #[serde(default)]
        home_away: Option<f64>,
    },
    Distance {
        /// Points per kilometre on each band.
        #[serde(default)]
        band_factor: BTreeMap<String, f64>,
        /// Stepped scores: rows of [up to km, points], checked in order. Takes
        /// precedence over `band_factor`.
        #[serde(default)]
        band_table: BTreeMap<String, Vec<(f64, f64)>>,
        /// Per-mode multiplying factor, e.g. machine modes.
        #[serde(default)]
        mode: BTreeMap<String, f64>,
        /// Beyond this distance, kilometres count at 1/`taper_divisor` on `taper_bands`.
        #[serde(default)]
        taper_km: Option<f64>,
        #[serde(default = "hundred")]
        taper_divisor: f64,
        #[serde(default)]
        taper_bands: Vec<String>,
        /// Measure between the centres of locators truncated to this many characters.
        #[serde(default)]
        max_locator_chars: Option<usize>,
        /// Points in steps of this many kilometres: `step_base`, plus one for each step, counted down
        /// (whole steps) or, with `step_up`, up (part of a step counts). At least `step_min` steps.
        /// Takes precedence over `band_table` and `band_factor`.
        #[serde(default)]
        step_km: Option<f64>,
        #[serde(default)]
        step_up: bool,
        #[serde(default)]
        step_base: f64,
        #[serde(default)]
        step_min: f64,
        /// What stepped points are multiplied by on each band (Ross Hull: 6 m x2, 2 m x3, ...). Bands not listed x1.
        #[serde(default)]
        step_band: BTreeMap<String, f64>,
    },
    /// Points by where the other station is, as in CQ WW: one score for the same
    /// country, one for the same continent and one for another continent.
    Region {
        #[serde(default)]
        same_country: f64,
        same_continent: f64,
        other_continent: f64,
        /// Points for a station in the home countries (YU and YT in YUDX) when you are not one yourself, in place
        /// of the others. Zero means no such rule.
        #[serde(default)]
        home_points: f64,
        /// Same-continent points that differ by continent, e.g. NA = 2.
        #[serde(default)]
        continent_points: BTreeMap<String, f64>,
        /// Factors for the points of contacts outside your own country on some bands,
        /// e.g. x2 on 40, 80 and 160 m in CQ WPX.
        #[serde(default)]
        band_factor: BTreeMap<String, f64>,
        /// A home station scores `home_points` with another home country too (the EU DX Contest: 10 between two EU
        /// countries), not only stations outside the home countries.
        #[serde(default)]
        home_to_home: bool,
        /// What a home station scores with another continent, where it differs from `other_continent` (Holyland: an
        /// Israeli station scores 8 for DX, everyone else 4).
        #[serde(default)]
        home_other_continent: Option<f64>,
    },
    /// IARU HF: by ITU zone. The same zone as yours is one point, another zone on your continent
    /// three, another continent five, and a headquarters station one.
    ItuZone {
        own_zone: f64,
        same_continent: f64,
        other_continent: f64,
        headquarters: f64,
    },
    /// RSGB IOTA: points by whether you and the other station are on islands. An island station
    /// (one that sends an IOTA reference) scores for a world station, for another station on its
    /// own reference, and for one on a different reference; a world station scores for another
    /// world station and for any island station.
    Island {
        island_to_world: f64,
        island_same_ref: f64,
        island_other_ref: f64,
        world_to_world: f64,
        world_to_island: f64,
    },
    /// Points by whether you and the other station are in the contest's home countries (`[home]`), as in the
    /// King of Spain: a Spanish station scores 2 for another and 1 for DX, a DX station 3 for a Spanish one and 1
    /// for DX.
    HomeAway {
        home_home: f64,
        home_away: f64,
        away_home: f64,
        away_away: f64,
        /// A group of countries scored apart, with the points for a home and an away station working one (UBA:
        /// the European Union's, 2 and 3).
        #[serde(default)]
        group_dxcc: Vec<u32>,
        #[serde(default)]
        home_group: f64,
        #[serde(default)]
        away_group: f64,
    },
    /// The Scandinavian Activity Contest: a home (Scandinavian) station scores 2 for a European station outside
    /// Scandinavia and 3 for one outside Europe; a station outside Scandinavia scores for Scandinavian ones only, 1
    /// from Europe, and from outside Europe 3 on 80 and 40 m and 1 on the higher bands. Contacts within either side
    /// score nothing.
    Sac,
    /// The ALARA Contest: by what the other station is (the exchange says), 5 for an ALARA member, 4 for another YL
    /// and, for a YL, 3 for an OM; OMs work YLs only. CW counts double.
    Alara,
    /// The 9A DX Contest: by band, and by whether you and the other station are in 9A (`[home]`). A 9A station
    /// scores 1 for another 9A station; for Europe 4 on 160 and 80 m, 2 higher; outside Europe 10 on 160 and 80 m, 8
    /// on 40 and 6 higher. A station outside 9A scores for a 9A station 10 on 160 to 40 m and 6 higher; for another
    /// continent 6 and 3; for its own continent (its own country too) 2 and 1.
    NineA,
    /// Contacts are counted and not scored.
    None,
}

fn one() -> f64 {
    1.0
}

fn hundred() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Foreign {
    /// Prefixes of the home country, e.g. ["ZL", "ZM"].
    pub home: Vec<String>,
    pub points: f64,
}

/// Points added to contacts made between `from` and `to` UTC ("HH:MM"; across midnight when `to` is the earlier).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtcBonus {
    pub from: String,
    pub to: String,
    pub points: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalTimeBonus {
    pub from: String,
    pub to: String,
    pub factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultKind {
    /// WPX-style callsign prefix.
    Prefix,
    /// The received `number` field, e.g. NZART branch.
    Number,
    /// The DXCC country of the call.
    Country,
    /// The CQ zone: the one sent in a CQ WW exchange, otherwise the country file's zone for the call.
    CqZone,
    /// The US state or Canadian province in an ARRL DX exchange.
    State,
    /// The ARRL section in a Sweepstakes exchange.
    Section,
    /// The Japanese prefecture, 01 to 50, in a JIDX exchange.
    Prefecture,
    /// An ITU zone sent in an IARU HF exchange.
    ItuZone,
    /// An IARU member society (or official) sent in place of a zone by its headquarters station.
    Society,
    /// Each different callsign worked, as in CWT.
    Callsign,
    /// An IOTA reference, as in the RSGB IOTA contest.
    Iota,
    /// A Serbian county in a YUDX exchange.
    County,
    /// The grid field (the locator's first two letters, such as QF) received, as in WW Digi.
    GridField,
    /// The code a home station sends (`number_rules = "home"`): a state, a section, an oblast.
    HomeArea,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Multiplier {
    pub kind: MultKind,
    #[serde(default)]
    pub per: Vec<Dim>,
    /// Prefixes of stations that count as multipliers. Empty means all.
    #[serde(default)]
    pub only: Vec<String>,
    /// Values that never count, e.g. branch "00" for home stations.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Your own `number` (e.g. your own branch) doesn't count.
    #[serde(default)]
    pub not_own: bool,
    /// Counts only when your own station is in a home country (true) or outside
    /// them (false), for contests where each side has different multipliers.
    #[serde(default)]
    pub when_home: Option<bool>,
    /// What a multiplier is worth on some bands, as in WAE (80 m 4, 40 m 3, 20, 15 and 10 m 2). Bands not
    /// listed are worth 1. The multiplier total is the sum of what's been worked.
    #[serde(default)]
    pub band_value: BTreeMap<String, f64>,
    /// For country multipliers: stations in the home countries don't count (W and VE are
    /// counted by state and province in CQ 160 and ARRL 10 Meter).
    #[serde(default)]
    pub exclude_home: bool,
    /// For country multipliers: WAE countries such as Sicily and Shetland count
    /// separately from the DXCC country they're in, as in CQ WW.
    #[serde(default)]
    pub wae: bool,
    /// For country multipliers: only these DXCC entities count (UBA: the European Union's).
    #[serde(default)]
    pub only_dxcc: Vec<u32>,
    /// For country multipliers: only countries on these continents count (NAQP: North America's).
    #[serde(default)]
    pub only_cont: Vec<String>,
    /// For country multipliers: these DXCC entities count by call area (PACC: W1, W2 ... VE1, VO1, VY1 ...).
    #[serde(default)]
    pub call_areas: Vec<u32>,
    /// For `call_areas`: the area is the prefix's first digit, and a call with none is area 0 (SAC: OZ150A is OZ1,
    /// LA/G3XYZ is LA0). Otherwise it's the prefix's last digit, and a call with none isn't a multiplier.
    #[serde(default)]
    pub first_digit_area: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreGroup {
    pub name: String,
    pub bands: Vec<String>,
}

/// A Cabrillo CATEGORY-* header choice. An empty option means the header is omitted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryField {
    pub key: String,
    /// Shown in the setup dialog instead of the Cabrillo key.
    #[serde(default)]
    pub label: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub default: String,
}

impl ContestDef {
    /// Every multiplier this contest counts.
    pub fn all_multipliers(&self) -> impl Iterator<Item = &Multiplier> {
        self.multiplier.iter().chain(self.multipliers.iter())
    }

    /// What the home side is called, for messages.
    pub fn home_name(&self) -> String {
        match (self.home.as_ref().map(|h| h.name.as_str()), self.number_rules) {
            (Some(name), _) if !name.is_empty() => name.to_string(),
            (_, NumberRules::Jidx) => "Japanese".into(),
            _ => "W/VE".into(),
        }
    }

    /// Whether scoring needs the country file: points by country or continent,
    /// country multipliers, or home countries.
    pub fn needs_countries(&self) -> bool {
        matches!(self.scoring.points, Points::Region { .. })
            || !self.home_dxcc().is_empty()
            || !self.scoring.only_continent.is_empty()
            || !self.one_station_in.is_empty()
            || self.all_multipliers().any(|m| matches!(m.kind, MultKind::Country | MultKind::State))
    }

    /// DXCC numbers of the "home" countries for contests where they trade with
    /// everyone else: the 48 states and Canada for ARRL DX.
    pub fn home_dxcc(&self) -> &[u32] {
        match self.number_rules {
            NumberRules::Home => self.home.as_ref().map_or(&[], |h| h.dxcc.as_slice()),
            NumberRules::CqWwRtty => &[291, 1],
            NumberRules::ArrlDx => &[291, 1],
            // Japan, and the JD1 islands (Ogasawara and Minami Torishima), whose prefectures are 48 to 50.
            NumberRules::Jidx => &[339, 192, 177],
            NumberRules::Cq160 => &[291, 1],
            // W, VE and XE send a state or province; Hawaii and Alaska count as states here too.
            NumberRules::Arrl10 => &[291, 1, 50, 110, 6],
            // Serbia: YU and YT stations, which send a county.
            NumberRules::Yudx => &[296],
            // NAQP: the states (Alaska and Hawaii too) and Canada send a state or province.
            NumberRules::Naqp => &[291, 1, 6, 110],
            // Any other: the countries `[home]` names, which needn't send a code of their own (SAC).
            _ => self.home.as_ref().map_or(&[], |h| h.dxcc.as_slice()),
        }
    }

    pub fn mode_group(&self, mode: &str) -> String {
        self.mode_groups
            .get(mode)
            .cloned()
            .unwrap_or_else(|| mode.to_string())
    }

    pub fn has_field(&self, f: ExchField) -> bool {
        self.exchange.contains(&f)
    }

    /// How many characters of a locator the exchange takes: 6, or fewer where the contest measures between
    /// shorter ones (4 in WW Digi, a grid square). Longer locators are cut to this.
    pub fn locator_chars(&self) -> usize {
        match &self.scoring.points {
            Points::Distance { max_locator_chars: Some(n), .. } => (*n).min(6),
            _ => 6,
        }
    }

    /// A Parks on the Air log: the parks are the `number` field, sent and received.
    pub fn is_pota(&self) -> bool {
        self.number_rules == NumberRules::Pota
    }

    /// A Summits on the Air log: the summits are the `number` field, sent and received.
    pub fn is_sota(&self) -> bool {
        self.number_rules == NumberRules::Sota
    }

    /// An activation in the field (a park or a summit): usually out of reach of the internet, so nothing is sent
    /// to the online logs as it's logged.
    pub fn is_activation(&self) -> bool {
        self.is_pota() || self.is_sota()
    }

    /// A generic contest takes its name, length, bands and exchange from the log.
    pub fn prepare(mut self, setup: &crate::model::LogSetup) -> Self {
        if !self.generic {
            return self;
        }
        let chosen = &setup.generic;
        let name = chosen.name.trim();
        if !name.is_empty() {
            self.name = name.to_string();
            self.cabrillo_name = name.to_string();
        }
        if chosen.duration_minutes > 0 {
            self.duration_minutes = chosen.duration_minutes;
        }
        if !chosen.bands.is_empty() {
            self.bands = chosen.bands.clone();
        }
        self.exchange.clear();
        if chosen.include_rst {
            self.exchange.push(ExchField::Rst);
        }
        match chosen.cipher.as_str() {
            "serial" => self.exchange.push(ExchField::Serial),
            "locator" => self.exchange.push(ExchField::Locator),
            "text" => {
                self.exchange.push(ExchField::Text);
                let label = chosen.cipher_label.trim();
                self.number_label = if label.is_empty() { "Cipher".into() } else { label.to_string() };
            }
            _ => {}
        }
        self.rework.kind = ReworkKind::Off;
        self.scoring.points = Points::None;
        self
    }

    /// What a `number` code stands for: a listed code's name, or "CQ zone N".
    pub fn number_meaning(&self, code: &str) -> Option<String> {
        let list = self.number_list.as_ref()?;
        let code = norm_code(code);
        if let Some(name) = self.number_names.get(&code) {
            return Some(name.clone());
        }
        let zone = code.parse::<u32>().ok().filter(|z| (1..=40).contains(z));
        zone.filter(|_| list.cq_zones).map(|z| format!("CQ zone {z}"))
    }

    /// Whether a `number` code is on the list (or a CQ zone, if those count).
    /// `None` when there is no list, or it couldn't be read, so nothing can be said.
    pub fn number_valid(&self, code: &str) -> Option<bool> {
        if self.number_list.is_none() || self.number_names.is_empty() {
            return None;
        }
        Some(self.number_meaning(code).is_some())
    }

    /// Whether this log is a rover's.
    pub fn is_rover(&self, setup: &crate::model::LogSetup) -> bool {
        self.rover
            .as_ref()
            .is_some_and(|r| setup.categories.get(&r.category) == Some(&r.value))
    }

    pub fn block_of(&self, start: DateTime<Utc>, t: DateTime<Utc>) -> i64 {
        match &self.blocks {
            Some(b) if b.minutes > 0 => (t - start).num_minutes().div_euclid(b.minutes).max(0),
            _ => 0,
        }
    }

    pub fn block_start(&self, start: DateTime<Utc>, block: i64) -> Option<DateTime<Utc>> {
        self.blocks
            .as_ref()
            .map(|b| start + Duration::minutes(block * b.minutes))
    }

    pub fn end(&self, start: DateTime<Utc>) -> DateTime<Utc> {
        start + Duration::minutes(self.duration_minutes)
    }

    /// Whether `t` falls within the contest's operating periods.
    pub fn in_session(&self, start: DateTime<Utc>, t: DateTime<Utc>) -> bool {
        // No set length (a POTA activation): any time.
        if self.duration_minutes <= 0 && self.sessions.is_empty() {
            return true;
        }
        if self.sessions.is_empty() {
            return t >= start && t < self.end(start);
        }
        self.sessions.iter().any(|s| {
            let from = start + Duration::minutes(s.start_minute);
            t >= from && t < from + Duration::minutes(s.minutes)
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.bands.is_empty() || self.modes.is_empty() {
            return Err(format!("{}: bands and modes must not be empty", self.id));
        }
        NaiveTime::parse_from_str(&self.default_start_utc, "%H:%M")
            .map_err(|e| format!("{}: default_start_utc: {e}", self.id))?;
        for s in &self.schedule {
            s.validate(&self.id)?;
        }
        if self.rework.kind == ReworkKind::Interval && self.rework.minutes <= 0 {
            return Err(format!("{}: interval rework needs minutes", self.id));
        }
        if self.rework.kind == ReworkKind::Block && self.blocks.is_none() {
            return Err(format!("{}: block rework needs [blocks]", self.id));
        }
        for m in self.all_multipliers() {
            let needs_number = matches!(
                m.kind,
                MultKind::Number
                    | MultKind::State
                    | MultKind::Section
                    | MultKind::Prefecture
                    | MultKind::ItuZone
                    | MultKind::Society
                    | MultKind::Iota
                    | MultKind::County
            );
            if needs_number && !self.has_field(ExchField::Number) {
                return Err(format!("{}: this kind of multiplier needs a number in the exchange", self.id));
            }
            if m.kind == MultKind::HomeArea && self.number_rules != NumberRules::Home {
                return Err(format!("{}: home area multipliers need number_rules = \"home\"", self.id));
            }
            if m.kind == MultKind::GridField && !self.has_field(ExchField::Locator) {
                return Err(format!("{}: grid field multipliers need a locator in the exchange", self.id));
            }
            if m.kind == MultKind::State
                && !matches!(
                    self.number_rules,
                    NumberRules::ArrlDx | NumberRules::Cq160 | NumberRules::Arrl10 | NumberRules::CqWwRtty | NumberRules::Naqp
                )
            {
                return Err(format!("{}: state multipliers need number_rules arrl_dx, cq160, arrl10, cq_ww_rtty or naqp", self.id));
            }
            if m.kind == MultKind::County && self.number_rules != NumberRules::Yudx {
                return Err(format!("{}: county multipliers need number_rules = \"yudx\"", self.id));
            }
            if m.kind == MultKind::Iota && self.number_rules != NumberRules::Iota {
                return Err(format!("{}: IOTA multipliers need number_rules = \"iota\"", self.id));
            }
            // ITU zones are sent in IARU HF, and by everyone outside the home countries in the 9A DX Contest.
            let zones_sent = self.number_rules == NumberRules::Home && self.home.as_ref().is_some_and(|h| h.others_send_itu_zone);
            if matches!(m.kind, MultKind::ItuZone | MultKind::Society)
                && self.number_rules != NumberRules::Iaru
                && !(m.kind == MultKind::ItuZone && zones_sent)
            {
                return Err(format!("{}: zone and society multipliers need number_rules = \"iaru\"", self.id));
            }
            if m.kind == MultKind::Prefecture && self.number_rules != NumberRules::Jidx {
                return Err(format!("{}: prefecture multipliers need number_rules = \"jidx\"", self.id));
            }
            if m.kind == MultKind::Section && self.number_rules != NumberRules::Sweepstakes {
                return Err(format!("{}: section multipliers need number_rules = \"sweepstakes\"", self.id));
            }
        }
        if self.number_rules == NumberRules::Home && self.home.is_none() {
            return Err(format!("{}: number_rules = \"home\" needs [home]", self.id));
        }
        if self.number_rules.is_structured() && !self.has_field(ExchField::Number) {
            return Err(format!("{}: number_rules needs a number in the exchange", self.id));
        }
        if self.number_list.is_some() && !self.has_field(ExchField::Number) {
            return Err(format!("{}: number_list needs a number in the exchange", self.id));
        }
        if let Some(r) = &self.rover {
            if !self.has_field(ExchField::Number) {
                return Err(format!("{}: rover needs a number in the exchange", self.id));
            }
            let listed = self.categories.iter().any(|c| c.key == r.category && c.options.contains(&r.value));
            if !listed {
                return Err(format!("{}: rover needs {} = {} among the categories", self.id, r.category, r.value));
            }
        }
        for s in &self.sessions {
            if s.start_minute < 0 || s.minutes <= 0 || s.start_minute + s.minutes > self.duration_minutes {
                return Err(format!("{}: sessions must lie within the contest", self.id));
            }
        }
        if let Points::Distance { band_table, .. } = &self.scoring.points {
            for (band, rows) in band_table {
                if rows.is_empty() || rows.windows(2).any(|w| w[0].0 >= w[1].0) {
                    return Err(format!("{}: band_table for {band} must list increasing distances", self.id));
                }
            }
        }
        if let Points::Fixed {
            local_time: Some(lt),
            ..
        } = &self.scoring.points
        {
            for t in [&lt.from, &lt.to] {
                NaiveTime::parse_from_str(t, "%H:%M")
                    .map_err(|e| format!("{}: local_time: {e}", self.id))?;
            }
        }
        Ok(())
    }
}
