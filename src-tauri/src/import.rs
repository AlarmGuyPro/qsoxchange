//! Reading ADIF (.adi) files into a log.

use crate::bands;
use crate::contest::ContestDef;
use crate::contest::def::{ExchField, NumberRules};
use crate::model::{LogSetup, Qso, QsoDetails};
use crate::{callsign, geo, modes};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// One ADIF record: field names in upper case, and their values.
pub type Record = BTreeMap<String, String>;

/// Fields read into the log's own columns; everything else is kept as-is.
const MAPPED: &[&str] = &[
    "CALL", "QSO_DATE", "TIME_ON", "BAND", "FREQ", "MODE", "SUBMODE", "RST_SENT", "RST_RCVD", "STX", "SRX",
    "STX_STRING", "SRX_STRING", "GRIDSQUARE", "MY_GRIDSQUARE", "OPERATOR", "NAME", "QTH", "COMMENT", "DXCC",
    "QSL_SENT", "QSL_RCVD", "LOTW_QSL_SENT", "LOTW_QSL_RCVD", "EQSL_QSL_SENT", "EQSL_QSL_RCVD", "CONTEST_ID",
    RECORD_ID,
];

/// The ADIF field carrying a contact's record ID (`QsoDetails::record_id`).
pub const RECORD_ID: &str = "APP_QSOX_RECORD_ID";

/// Latin-1 if the bytes aren't UTF-8, as older loggers write.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn find_ci(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle))
}

/// Whether a value can end at `at`: the end of the file, white space, or the next tag.
fn field_ends_at(bytes: &[u8], at: usize) -> bool {
    bytes.get(at).is_none_or(|&b| b.is_ascii_whitespace() || b == b'<')
}

/// Where `chars` UTF-8 characters from `from` end, if the bytes there are UTF-8.
fn chars_end(bytes: &[u8], from: usize, chars: usize) -> Option<usize> {
    let rest = &bytes[from..bytes.len().min(from + chars * 4)];
    let text = match std::str::from_utf8(rest) {
        Ok(t) => t,
        Err(e) => std::str::from_utf8(&rest[..e.valid_up_to()]).ok()?,
    };
    match text.char_indices().nth(chars) {
        Some((i, _)) => Some(from + i),
        None if text.chars().count() == chars => Some(from + text.len()),
        None => None,
    }
}

/// Parse ADIF records. Text before `<EOH>` is the header and is skipped.
pub fn parse(bytes: &[u8]) -> Vec<Record> {
    let mut pos = find_ci(bytes, b"<EOH>").map_or(0, |i| i + 5);
    let mut records = Vec::new();
    let mut rec = Record::new();
    while let Some(lt) = bytes[pos..].iter().position(|&b| b == b'<') {
        let start = pos + lt + 1;
        let Some(gt) = bytes[start..].iter().position(|&b| b == b'>') else { break };
        let tag = decode(&bytes[start..start + gt]);
        pos = start + gt + 1;
        let mut parts = tag.split(':');
        let name = parts.next().unwrap_or("").trim().to_ascii_uppercase();
        if name == "EOR" {
            if !rec.is_empty() {
                records.push(std::mem::take(&mut rec));
            }
            continue;
        }
        let Some(len) = parts.next().and_then(|l| l.trim().parse::<usize>().ok()) else {
            continue;
        };
        let mut end = (pos + len).min(bytes.len());
        // The length is bytes, as most loggers count it; some count characters, and a value with letters past ASCII
        // (Zoë) then comes up short. Where the bytes don't end at a field's end (a space, the next tag) and the same
        // number of characters does, it's the characters.
        if bytes[pos..end].iter().any(|&b| b >= 0x80)
            && !field_ends_at(bytes, end)
            && let Some(by_chars) = chars_end(bytes, pos, len)
            && field_ends_at(bytes, by_chars)
        {
            end = by_chars;
        }
        let value = decode(&bytes[pos..end]).trim().to_string();
        pos = end;
        if !name.is_empty() && !value.is_empty() {
            rec.insert(name, value);
        }
    }
    records
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportSummary {
    pub imported: usize,
    /// Already in the log, or repeated in the file.
    pub duplicates: usize,
    /// Outside the chosen dates.
    pub out_of_range: usize,
    /// Outside the contest period, or on a band or mode the contest doesn't use.
    pub not_in_contest: usize,
    /// Missing a callsign, date, time or band.
    pub unreadable: usize,
}

enum Skip {
    Unreadable,
    NotInContest,
}

pub fn time_of(rec: &Record) -> Option<DateTime<Utc>> {
    let date = NaiveDate::parse_from_str(rec.get("QSO_DATE")?, "%Y%m%d").ok()?;
    let t = rec.get("TIME_ON")?;
    let time = match t.len() {
        4 => NaiveTime::parse_from_str(t, "%H%M").ok()?,
        6 => NaiveTime::parse_from_str(t, "%H%M%S").ok()?,
        _ => return None,
    };
    Some(date.and_time(time).and_utc())
}

fn get(rec: &Record, name: &str) -> String {
    rec.get(name).cloned().unwrap_or_default()
}

/// A contact from an ADIF record, made to fit the log's contest (or general log).
fn to_qso(rec: &Record, def: &ContestDef, setup: &LogSetup) -> Result<Qso, Skip> {
    let call = callsign::normalize(&get(rec, "CALL"));
    let time = time_of(rec).ok_or(Skip::Unreadable)?;
    if !callsign::is_plausible(&call) {
        return Err(Skip::Unreadable);
    }
    let freq_mhz = rec.get("FREQ").and_then(|f| f.trim().parse::<f64>().ok());
    let freq_khz = freq_mhz.map(|f| f * 1000.0);
    let band = rec
        .get("BAND")
        .and_then(|b| bands::by_name(b))
        .or_else(|| freq_khz.and_then(bands::from_khz))
        .ok_or(Skip::Unreadable)?
        .name
        .to_string();
    let mode = modes::from_adif(&get(rec, "MODE"), &get(rec, "SUBMODE"));
    if mode.is_empty() {
        return Err(Skip::Unreadable);
    }
    let mode = if def.general { mode } else { modes::contest(&mode).to_string() };
    if !def.general
        && (!def.bands.contains(&band) || !def.modes.contains(&mode) || time < setup.start || time >= def.end(setup.start))
    {
        return Err(Skip::NotInContest);
    }

    let mut sent_exch = get(rec, "STX_STRING");
    let mut rcvd_exch = get(rec, "SRX_STRING");
    if rcvd_exch.is_empty() {
        rcvd_exch = n1mm_exchange(rec, def);
    }
    // Only a contest with nowhere to keep them drops them: a number or a text exchange is kept in these.
    if !def.general && !def.has_field(ExchField::Number) && !def.has_field(ExchField::Text) {
        sent_exch.clear();
        rcvd_exch.clear();
    }
    // A summit log: the summit each contact was made from, where the file says.
    if def.is_sota() {
        if let Some(mine) = crate::contest::rules::summit_ref(&get(rec, "MY_SOTA_REF")) {
            sent_exch = mine;
        }
    }
    if def.has_field(ExchField::Number) && sent_exch.is_empty() {
        sent_exch = setup.sent_number.clone();
    }
    let mut sent_locator = geo::normalize_locator(&get(rec, "MY_GRIDSQUARE"));
    if def.has_field(ExchField::Locator) && sent_locator.is_empty() {
        sent_locator = geo::normalize_locator(&setup.station.locator);
    }
    let adif: BTreeMap<String, String> = rec
        .iter()
        .filter(|(k, _)| !MAPPED.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Ok(Qso {
        id: 0,
        time,
        call,
        band,
        mode,
        freq_khz,
        sent_rst: get(rec, "RST_SENT"),
        sent_nr: get(rec, "STX"),
        sent_locator,
        rcvd_rst: get(rec, "RST_RCVD"),
        rcvd_nr: get(rec, "SRX"),
        rcvd_locator: geo::normalize_locator(&get(rec, "GRIDSQUARE")),
        operator: get(rec, "OPERATOR").to_ascii_uppercase(),
        sent_exch,
        rcvd_exch,
        details: QsoDetails {
            name: get(rec, "NAME"),
            qth: get(rec, "QTH"),
            comment: get(rec, "COMMENT"),
            dxcc: rec.get("DXCC").and_then(|d| d.trim().parse().ok()).filter(|&d| d > 0),
            qsl_sent: get(rec, "QSL_SENT").to_ascii_uppercase(),
            qsl_rcvd: crate::confirm::received(&get(rec, "QSL_RCVD")),
            lotw_sent: get(rec, "LOTW_QSL_SENT").to_ascii_uppercase(),
            lotw_rcvd: crate::confirm::received(&get(rec, "LOTW_QSL_RCVD")),
            eqsl_sent: get(rec, "EQSL_QSL_SENT").to_ascii_uppercase(),
            eqsl_rcvd: crate::confirm::received(&get(rec, "EQSL_QSL_RCVD")),
            adif,
            record_id: get(rec, RECORD_ID).trim().to_string(),
        },
    })
}

/// The received exchange of a contest with a fixed-shape exchange, from the fields N1MM
/// and other loggers write it in when there's no SRX_STRING.
fn n1mm_exchange(rec: &Record, def: &ContestDef) -> String {
    match def.number_rules {
        NumberRules::CqZone => get(rec, "CQZ"),
        // An HQ station's "HQ", wherever the logger kept it.
        NumberRules::Commonwealth => ["APP_N1MM_EXCHANGE1", "SRX_STRING"].iter().map(|k| get(rec, k)).find(|s| s.trim().eq_ignore_ascii_case("HQ")).unwrap_or_default(),
        // The zone, and a W/VE station's state or province after it.
        NumberRules::CqWwRtty => [get(rec, "CQZ"), ["STATE", "VE_PROV"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty()).unwrap_or_default()]
            .iter()
            .filter(|p| !p.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        // A home station's state, section or oblast, wherever the logger kept it.
        NumberRules::Home => ["STATE", "VE_PROV", "ARRL_SECT", "APP_N1MM_EXCHANGE1", "SRX_STRING"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty() && !s.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or_default(),
        NumberRules::Sweepstakes => {
            let section = ["ARRL_SECT", "APP_N1MM_SECTION"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty());
            [get(rec, "PRECEDENCE"), get(rec, "CHECK"), section.unwrap_or_default()]
                .iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        }
        NumberRules::ArrlDx => ["STATE", "VE_PROV", "APP_N1MM_EXCHANGE1", "SRX_STRING"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        // A Japanese station's prefecture, as N1MM keeps it, or a DX station's zone.
        NumberRules::Jidx => ["APP_N1MM_EXCHANGE1", "SECTION", "CQZ"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        NumberRules::Age => ["AGE", "APP_N1MM_EXCHANGE1"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        // State or province from W/VE, or the zone N1MM keeps in its zone column from the rest.
        NumberRules::Cq160 => ["STATE", "VE_PROV", "SECTION", "APP_N1MM_EXCHANGE1", "CQZ"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        // N1MM keeps an IARU HQ's abbreviation as text, and the ITU zone in its zone column (ITUZ in ADIF).
        NumberRules::Iaru => {
            let text = ["APP_N1MM_EXCHANGE1", "SECTION"]
                .iter()
                .map(|k| get(rec, k))
                .find(|s| !s.is_empty() && s.parse::<u32>().is_err());
            text.or_else(|| ["ITUZ", "CQZ"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty()))
                .unwrap_or_default()
        }
        // A state or province from W/VE/XE; DX stations' serial numbers come in as SRX.
        NumberRules::Arrl10 => ["STATE", "VE_PROV", "SECTION"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty())
            .or_else(|| Some(get(rec, "APP_N1MM_EXCHANGE1")).filter(|s| !s.is_empty() && s.parse::<u32>().is_err()))
            .unwrap_or_default(),
        NumberRules::FieldDay => {
            let class = ["CLASS", "APP_N1MM_EXCHANGE1"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty());
            let section = ["ARRL_SECT", "SECTION"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty());
            [class.unwrap_or_default(), section.unwrap_or_default()]
                .iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        }
        // A YU or YT station's county, where N1MM keeps it; the serial numbers of the rest come in as SRX.
        NumberRules::Yudx => ["SECTION", "STATE", "ARRL_SECT", "APP_N1MM_EXCHANGE1", "COMMENT"]
            .iter()
            .map(|k| get(rec, k))
            .find(|s| !s.is_empty() && s.parse::<u32>().is_err() && crate::contest::rules::county(s).is_some())
            .unwrap_or_default(),
        // The other station's park, for a park-to-park contact: POTA_REF (several, for an n-fer), or SIG_INFO when
        // SIG says POTA. Empty for a hunter, who isn't in a park.
        NumberRules::Pota => {
            let refs = |k: &str| crate::contest::rules::park_refs(&get(rec, k)).filter(|r| !r.is_empty()).map(|r| r.join(","));
            let pota = refs("POTA_REF").or_else(|| get(rec, "SIG").eq_ignore_ascii_case("POTA").then(|| refs("SIG_INFO")).flatten());
            let wwff = refs("WWFF_REF").or_else(|| get(rec, "SIG").eq_ignore_ascii_case("WWFF").then(|| refs("SIG_INFO")).flatten());
            [pota, wwff].into_iter().flatten().collect::<Vec<_>>().join(",")
        }
        // The other station's summit, for a summit-to-summit contact: SOTA_REF, or SIG_INFO when SIG says SOTA.
        // Empty for a chaser, who isn't on a summit.
        NumberRules::Sota => [get(rec, "SOTA_REF"), get(rec, "SIG").eq_ignore_ascii_case("SOTA").then(|| get(rec, "SIG_INFO")).unwrap_or_default()]
            .iter()
            .find_map(|s| crate::contest::rules::summit_ref(s))
            .unwrap_or_default(),
        // The reference an island station sent: ADIF's IOTA field, or where N1MM keeps it ("OC001").
        NumberRules::Iota => ["IOTA", "SECTION", "ARRL_SECT", "APP_N1MM_EXCHANGE1", "COMMENT"]
            .iter()
            .map(|k| get(rec, k))
            .find_map(|s| s.split_whitespace().find_map(crate::contest::rules::iota_ref))
            .unwrap_or_default(),
        // The name: N1MM keeps it in NAME; the serial is SRX, read on its own.
        NumberRules::Name => get(rec, "NAME"),
        NumberRules::Cwt => {
            let other = ["SRX_STRING", "APP_N1MM_EXCHANGE1", "SRX"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty());
            [get(rec, "NAME"), other.unwrap_or_default()]
                .iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        }
        // ALARA: the name, and ALARA, YL or OM, wherever the logger kept it.
        NumberRules::Alara => [get(rec, "NAME"), ["APP_N1MM_EXCHANGE1", "COMMENT"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty()).unwrap_or_default()]
            .iter()
            .filter(|p| !p.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        // NAQP: the name, and the state or province N1MM keeps apart.
        NumberRules::Naqp => {
            let place = ["STATE", "VE_PROV", "APP_N1MM_EXCHANGE1"].iter().map(|k| get(rec, k)).find(|s| !s.is_empty());
            [get(rec, "NAME"), place.unwrap_or_default()]
                .iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        }
        // A contest's own code or number (a VK shire, years licensed in the Remembrance Day): N1MM's Exchange1.
        NumberRules::Plain => get(rec, "APP_N1MM_EXCHANGE1"),
    }
}

/// What a contest is called in a file: letters and digits only, in lower case, so
/// "CQ-WW-SSB", "CQWWSSB" and "cq ww ssb" are the same.
fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

/// The contest an ADIF file is a log of, from its CONTEST_ID (or the header's
/// "Contest Name:" line, as N1MM writes it).
pub fn find_contest<'a>(defs: &'a [ContestDef], bytes: &[u8], records: &[Record]) -> Option<&'a ContestDef> {
    let header = decode(&bytes[..find_ci(bytes, b"<EOH>").unwrap_or(0)]);
    let from_header = header
        .lines()
        .find_map(|l| l.strip_prefix("Contest Name:"))
        .map(|n| n.split(" - ").next().unwrap_or(n).trim().to_string());
    let ids = records.iter().find_map(|r| r.get("CONTEST_ID").cloned()).into_iter().chain(from_header);
    for id in ids {
        let id = squash(&id);
        if let Some(d) = defs.iter().find(|d| !d.general && !d.generic && (squash(&d.cabrillo_name) == id || squash(&d.id) == id || d.aliases.iter().any(|a| squash(a) == id))) {
            return Some(d);
        }
        // N1MM+'s "DX" is its everyday logging: a general log here.
        if id == "dx" {
            return defs.iter().find(|d| d.id == "general");
        }
    }
    None
}

/// Where the contest began, for a log made from `records`: the contest's usual start time on the
/// day of the first contact (or the day before, if the contact came before that time).
pub fn start_of(def: &ContestDef, records: &[Record]) -> Option<DateTime<Utc>> {
    let first = records.iter().filter_map(time_of).min()?;
    let at = NaiveTime::parse_from_str(&def.default_start_utc, "%H:%M").ok()?;
    let start = first.date_naive().and_time(at).and_utc();
    Some(if start > first { start - chrono::Duration::days(1) } else { start })
}

/// The callsign the log was made with, as the first record has it.
pub fn station_call(records: &[Record]) -> Option<String> {
    records
        .iter()
        .find_map(|r| r.get("STATION_CALLSIGN").or_else(|| r.get("OPERATOR")))
        .map(|c| callsign::normalize(c))
}

/// Same station, minute, band and mode: the same contact.
fn dupe_key(q: &Qso) -> (String, i64, String, String) {
    // The QTCs of a series, all to one station within a minute or two, are not the same contact.
    let qtc = q.details.adif.get("APP_QSOX_QTC_INDEX").cloned().unwrap_or_default();
    let series = q.details.adif.get("APP_QSOX_QTC_SERIES").cloned().unwrap_or_default();
    (format!("{}|{series}|{qtc}", q.call), q.time.timestamp() / 60, q.band.clone(), q.mode.clone())
}

/// The contacts in `records` to add to a log already holding `existing`, between
/// `from` and `to` (inclusive, either open-ended), with counts of what was skipped.
pub fn select(
    records: &[Record],
    def: &ContestDef,
    setup: &LogSetup,
    existing: &[Qso],
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
) -> (Vec<Qso>, ImportSummary) {
    let mut seen: HashSet<_> = existing.iter().map(dupe_key).collect();
    // The contacts taken from this file, by key: a copy of one further on can still confirm it.
    let mut taken: HashMap<_, usize> = HashMap::new();
    let mut summary = ImportSummary::default();
    let mut out: Vec<Qso> = Vec::new();
    for rec in records {
        match to_qso(rec, def, setup) {
            Err(Skip::Unreadable) => summary.unreadable += 1,
            Err(Skip::NotInContest) => summary.not_in_contest += 1,
            Ok(q) if from.is_some_and(|f| q.time < f) || to.is_some_and(|t| q.time > t) => {
                summary.out_of_range += 1
            }
            Ok(q) => {
                let key = dupe_key(&q);
                if seen.insert(key.clone()) {
                    taken.insert(key, out.len());
                    out.push(q);
                } else {
                    // A logger that wrote a contact twice may have its confirmation on the second copy only.
                    if let Some(&i) = taken.get(&key) {
                        crate::confirm::apply(&mut out[i], rec);
                    }
                    summary.duplicates += 1;
                }
            }
        }
    }
    summary.imported = out.len();
    (out, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_in_bytes_or_in_characters() {
        // Bytes, as QSOXchange and most loggers write it.
        let r = parse("<EOH><CALL:5>F1ABC <NAME:4>Zoë <QTH:5>Paris <EOR>".as_bytes());
        assert_eq!((r[0]["NAME"].as_str(), r[0]["QTH"].as_str()), ("Zoë", "Paris"));
        // Characters, as some write it: the same, rather than "Zo" and a stray byte.
        let r = parse("<EOH><CALL:5>F1ABC <NAME:9>Zoë Smith<QTH:7>Orléans <EOR>".as_bytes());
        assert_eq!((r[0]["NAME"].as_str(), r[0]["QTH"].as_str()), ("Zoë Smith", "Orléans"));
        // Latin-1 (an older logger): a byte a letter, as it always was.
        let latin1: Vec<u8> = b"<EOH><CALL:5>F1ABC <NAME:3>Zo\xEB <EOR>".to_vec();
        assert_eq!(parse(&latin1)[0]["NAME"], "Zoë");
    }
    use crate::contest::load_all;
    use crate::model::Station;
    use chrono::TimeZone;

    const FILE: &str = "Exported by some logger
<ADIF_VER:5>3.1.4 <PROGRAMID:4>Test
<EOH>
<CALL:6>JA1ABC <QSO_DATE:8>20260105 <TIME_ON:6>083015 <BAND:3>20m <FREQ:9>14.074000
<MODE:4>MFSK <SUBMODE:3>FT4 <RST_SENT:3>-10 <RST_RCVD:3>-05 <NAME:4>Taro <LOTW_QSL_RCVD:1>Y
<DXCC:3>339 <TX_PWR:3>100 <STATION_CALLSIGN:6>VK3AAA <eor>
<call:6>JA1ABC <qso_date:8>20260105 <time_on:4>0830 <band:3>20M <mode:4>MFSK <submode:3>FT4 <eor>
<CALL:5>VK2AB <QSO_DATE:8>19991231 <TIME_ON:4>2359 <FREQ:5>7.090 <MODE:3>SSB <EOR>
<CALL:5>VK2AB <QSO_DATE:8>20260815 <TIME_ON:4>0310 <BAND:3>40m <MODE:3>SSB <RST_SENT:2>59
<RST_RCVD:2>57 <SRX_STRING:2>30 <STX_STRING:2>12 <EOR>
<CALL:5>VK2CD <QSO_DATE:8>20260815 <TIME_ON:4>0311 <BAND:3>30m <MODE:3>SSB <EOR>
<CALL:5>VK2EF <QSO_DATE:8>20260815 <TIME_ON:4>0312 <BAND:3>40m <MODE:3>FT8 <EOR>
<CALL:2>?? <QSO_DATE:8>20260815 <TIME_ON:4>0312 <BAND:3>40m <MODE:3>SSB <EOR>
<CALL:5>VK2GH <QSO_DATE:8>20260815 <BAND:3>40m <MODE:3>SSB <EOR>
";

    fn def(id: &str) -> ContestDef {
        load_all(None).0.into_iter().find(|d| d.id == id).unwrap()
    }

    fn setup(id: &str) -> LogSetup {
        LogSetup {
            contest_id: id.into(),
            start: Utc.with_ymd_and_hms(2026, 8, 15, 3, 0, 0).unwrap(),
            station: Station {
                callsign: "VK3AAA".into(),
                ..Default::default()
            },
            sent_number: "12".into(),
            serial_per_band: false,
            utc_offset_minutes: 600,
            location: String::new(),
            categories: Default::default(),
            bonus_bands: Default::default(),
            soapbox: String::new(),
            generic: Default::default(),
        }
    }

    #[test]
    fn general_log() {
        let records = parse(FILE.as_bytes());
        assert_eq!(records.len(), 8);
        let d = def("general");
        let (qsos, s) = select(&records, &d, &setup("general"), &[], None, None);
        assert_eq!((s.imported, s.duplicates, s.unreadable, s.not_in_contest), (5, 1, 2, 0));
        let ja = &qsos[0];
        assert_eq!(ja.time, Utc.with_ymd_and_hms(2026, 1, 5, 8, 30, 15).unwrap());
        assert_eq!((ja.band.as_str(), ja.mode.as_str()), ("20m", "FT4"));
        assert_eq!(ja.freq_khz, Some(14074.0));
        assert_eq!((ja.sent_rst.as_str(), ja.rcvd_rst.as_str()), ("-10", "-05"));
        assert_eq!(ja.details.name, "Taro");
        assert_eq!(ja.details.lotw_rcvd, "Y");
        assert_eq!(ja.details.dxcc, Some(339));
        assert_eq!(ja.details.adif.get("TX_PWR").map(String::as_str), Some("100"));
        assert!(!ja.details.adif.contains_key("SUBMODE"));
        // Band from frequency.
        assert_eq!(qsos[1].band, "40m");

        // Only from 1 January 2026; the repeat of an existing contact is a duplicate.
        let from = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let (again, s) = select(&records, &d, &setup("general"), &qsos[..1], Some(from), None);
        assert_eq!((s.imported, s.duplicates, s.out_of_range), (3, 2, 1));
        assert!(again.iter().all(|q| q.time >= from));
    }

    /// DXKeeper's "V" (verified) is a confirmation, and a contact written twice keeps the confirmation of
    /// either copy: here the first is only requested.
    #[test]
    fn confirmations_from_verified_and_repeated_contacts() {
        let file = "<EOH>
<CALL:5>ZL3AB <QSO_DATE:8>20190130 <TIME_ON:6>020200 <BAND:3>20M <MODE:3>FT8 <LOTW_QSL_RCVD:1>R <EOR>
<CALL:5>ZL3AB <QSO_DATE:8>20190130 <TIME_ON:6>020200 <BAND:3>20M <MODE:3>FT8 <LOTW_QSL_RCVD:1>Y <EOR>
<CALL:5>JA1AB <QSO_DATE:8>20190130 <TIME_ON:6>030000 <BAND:3>20M <MODE:2>CW <QSL_RCVD:1>V <LOTW_QSL_RCVD:1>v <EOR>
";
        let (qsos, s) = select(&parse(file.as_bytes()), &def("general"), &setup("general"), &[], None, None);
        assert_eq!((s.imported, s.duplicates), (2, 1));
        assert_eq!(qsos[0].details.lotw_rcvd, "Y");
        assert_eq!((qsos[1].details.qsl_rcvd.as_str(), qsos[1].details.lotw_rcvd.as_str()), ("Y", "Y"));
        assert!(qsos.iter().all(crate::confirm::confirmed));
    }

    /// A summit log takes the summits from MY_SOTA_REF and SOTA_REF (or SIG SOTA), the way other loggers write them.
    #[test]
    fn summit_log_reads_the_summits() {
        let file = "<EOH>
<CALL:5>K4BBB <QSO_DATE:8>20261024 <TIME_ON:6>150000 <BAND:3>20M <MODE:3>SSB <MY_SOTA_REF:9>w4c/cm001 <SOTA_REF:10>W4G/NG-001 <EOR>
<CALL:5>N4CCC <QSO_DATE:8>20261024 <TIME_ON:6>151000 <BAND:3>20M <MODE:2>CW <SIG:4>SOTA <SIG_INFO:10>VK2/HU-093 <EOR>
<CALL:5>W4AAA <QSO_DATE:8>20261024 <TIME_ON:6>152000 <BAND:3>20M <MODE:3>SSB <EOR>
";
        let mut s = setup("sota");
        s.sent_number = "W4C/CM-002".into();
        let (qsos, sum) = select(&parse(file.as_bytes()), &def("sota"), &s, &[], None, None);
        assert_eq!(sum.imported, 3);
        let got: Vec<(&str, &str)> = qsos.iter().map(|q| (q.sent_exch.as_str(), q.rcvd_exch.as_str())).collect();
        assert_eq!(got, [("W4C/CM-001", "W4G/NG-001"), ("W4C/CM-002", "VK2/HU-093"), ("W4C/CM-002", "")]);
    }

    #[test]
    fn contest_log() {
        let records = parse(FILE.as_bytes());
        let (qsos, s) = select(&records, &def("wia-rd"), &setup("wia-rd"), &[], None, None);
        // VK2AB in the contest; VK2EF's FT8 counts as DG, which RD doesn't use.
        assert_eq!((s.imported, s.not_in_contest, s.unreadable), (1, 5, 2));
        let q = &qsos[0];
        assert_eq!((q.mode.as_str(), q.rcvd_exch.as_str(), q.sent_exch.as_str()), ("PH", "30", "12"));
    }
}
