use crate::bands;
use crate::contest::ContestDef;
use crate::contest::def::{ExchField, NumberRules};
use crate::contest::rules;
use crate::dxcc::Cty;
use crate::model::{LogSetup, Qso};
use crate::modes;
use std::collections::HashSet;
use std::fmt::Write;

/// Writes `<NAME:len>value` fields, each name at most once per record.
struct Record<'a> {
    out: &'a mut String,
    written: HashSet<String>,
}

impl Record<'_> {
    fn field(&mut self, name: &str, value: &str) {
        if !value.is_empty() && self.written.insert(name.to_string()) {
            let _ = write!(self.out, "<{name}:{}>{value} ", value.len());
        }
    }
}

fn header(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, "<{name}:{}>{value} ", value.len());
}

pub fn render(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], cty: &Cty, version: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "QSOXchange export: {}", def.name);
    header(&mut out, "ADIF_VER", "3.1.4");
    header(&mut out, "PROGRAMID", "QSOXchange");
    header(&mut out, "PROGRAMVERSION", version);
    out.push_str("<EOH>\n");

    let mycall = setup.station.callsign.to_ascii_uppercase();
    let serial = def.has_field(ExchField::Serial);
    // A QTC (WAE) reports earlier contacts and isn't one itself: it's not in the ADIF.
    for q in qsos.iter().filter(|q| crate::contest::engine::qtc_series(q).is_none()) {
        let d = &q.details;
        let mut r = Record {
            out: &mut out,
            written: HashSet::new(),
        };
        r.field("CALL", &q.call.to_ascii_uppercase());
        r.field("QSO_DATE", &q.time.format("%Y%m%d").to_string());
        r.field("TIME_ON", &q.time.format("%H%M%S").to_string());
        r.field("BAND", &bands::adif_band(&q.band));
        let (mode, submode) = modes::to_adif(&q.mode);
        r.field("MODE", mode);
        r.field("SUBMODE", submode);
        if let Some(f) = q.freq_khz {
            r.field("FREQ", &format!("{:.4}", f / 1000.0));
        }
        r.field("RST_SENT", &q.sent_rst);
        r.field("RST_RCVD", &q.rcvd_rst);
        if serial || def.general {
            r.field("STX", &q.sent_nr);
            r.field("SRX", &q.rcvd_nr);
        }
        if def.is_pota() {
            // Your park (or parks, for an n-fer), and the other station's for a park-to-park contact. POTA's take
            // MY_SIG and SIG, as POTA reads them; a WWFF reference goes in MY_WWFF_REF and WWFF_REF, and in
            // MY_SIG and SIG too when there's no POTA park (as in a WWFF upload file); an AUSParks reference goes in
            // MY_SIG and SIG (as AUSPARKS) when there's neither, and a SiOTA silo (as SIOTA) when there's none of those.
            for (mine, parks) in [(true, &q.sent_exch), (false, &q.rcvd_exch)] {
                let (sig, info, pota_list, wwff_ref) =
                    if mine { ("MY_SIG", "MY_SIG_INFO", "MY_POTA_REF", "MY_WWFF_REF") } else { ("SIG", "SIG_INFO", "POTA_REF", "WWFF_REF") };
                let all = rules::park_refs(parks).unwrap_or_default();
                let pota: Vec<String> = all.iter().filter(|p| rules::park_program(p) == "POTA").cloned().collect();
                let wwff: Vec<String> = all.iter().filter(|p| rules::is_wwff(p)).cloned().collect();
                let aus: Vec<String> = all.iter().filter(|p| rules::is_ausparks(p)).cloned().collect();
                let silos: Vec<String> = all.iter().filter(|p| rules::is_siota(p)).cloned().collect();
                // ZLOTA's places (ZLP/WC-0145) and WWBOTA's bunkers (B/G-2055), each by its own program's name.
                let other = all.iter().find(|p| matches!(rules::park_program(p), "ZLOTA" | "WWBOTA"));
                if let Some(first) = pota.first() {
                    r.field(sig, "POTA");
                    r.field(info, first);
                    if pota.len() > 1 {
                        r.field(pota_list, &pota.join(","));
                    }
                } else if let Some(first) = wwff.first() {
                    r.field(sig, "WWFF");
                    r.field(info, first);
                } else if let Some(first) = aus.first() {
                    r.field(sig, "AUSPARKS");
                    r.field(info, first);
                } else if let Some(first) = silos.first() {
                    // SiOTA reads MY_SIG SIOTA (and its upload file has the silo alone, so it's always there).
                    r.field(sig, "SIOTA");
                    r.field(info, first);
                } else if let Some(first) = other {
                    r.field(sig, rules::park_program(first));
                    r.field(info, first);
                }
                if let Some(first) = wwff.first() {
                    r.field(wwff_ref, first);
                }
            }
        } else if def.is_sota() {
            // Your summit, and the other station's for a summit-to-summit contact, as the SOTA database takes them.
            if let Some(mine) = rules::summit_ref(&q.sent_exch) {
                r.field("MY_SOTA_REF", &mine);
            }
            if let Some(theirs) = rules::summit_ref(&q.rcvd_exch) {
                r.field("SOTA_REF", &theirs);
            }
        } else if def.general {
            r.field("STX_STRING", &q.sent_exch);
            r.field("SRX_STRING", &q.rcvd_exch);
        } else {
            let info = |nr: &str, exch: &str| if exch.is_empty() { nr.to_string() } else { exch.to_string() };
            r.field("STX_STRING", &info(&q.sent_nr, &q.sent_exch));
            r.field("SRX_STRING", &info(&q.rcvd_nr, &q.rcvd_exch));
        }
        match def.number_rules {
            NumberRules::Sweepstakes => {
                if let Some(x) = rules::parse_sweepstakes(&q.rcvd_exch) {
                    r.field("PRECEDENCE", &x.precedence.to_string());
                    r.field("CHECK", &x.check);
                    r.field("ARRL_SECT", &x.section);
                }
            }
            NumberRules::CqZone => r.field("CQZ", q.rcvd_exch.trim()),
            _ => {}
        }
        r.field("GRIDSQUARE", &q.rcvd_locator.to_ascii_uppercase());
        r.field("MY_GRIDSQUARE", &q.sent_locator.to_ascii_uppercase());
        r.field("OPERATOR", &q.operator.to_ascii_uppercase());
        if !def.general {
            r.field("CONTEST_ID", &def.cabrillo_name);
        }
        r.field("NAME", &d.name);
        r.field("QTH", &d.qth);
        r.field("COMMENT", &d.comment);
        r.field("QSL_SENT", &d.qsl_sent);
        r.field("QSL_RCVD", &d.qsl_rcvd);
        r.field("LOTW_QSL_SENT", &d.lotw_sent);
        r.field("LOTW_QSL_RCVD", &d.lotw_rcvd);
        r.field("EQSL_QSL_SENT", &d.eqsl_sent);
        r.field("EQSL_QSL_RCVD", &d.eqsl_rcvd);
        // Imported fields, including any STATION_CALLSIGN or zones the file gave.
        for (k, v) in &d.adif {
            r.field(k, v);
        }
        r.field(crate::import::RECORD_ID, &d.record_id);
        r.field("STATION_CALLSIGN", &mycall);
        let country = d.dxcc.and_then(|n| cty.by_number(n)).or_else(|| cty.lookup(&q.call));
        if let Some(n) = d.dxcc.or(country.as_ref().map(|c| c.dxcc)) {
            r.field("DXCC", &n.to_string());
        }
        if let Some(c) = country {
            r.field("COUNTRY", &c.country);
            r.field("CONT", &c.cont);
            if c.cqz > 0 {
                r.field("CQZ", &c.cqz.to_string());
            }
            if c.ituz > 0 {
                r.field("ITUZ", &c.ituz.to_string());
            }
        }
        out.push_str("<EOR>\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contest::load_all;
    use crate::import;
    use crate::model::Station;
    use chrono::{TimeZone, Utc};

    #[test]
    fn round_trip() {
        let def = load_all(None).0.into_iter().find(|d| d.id == "general").unwrap();
        let setup = LogSetup {
            contest_id: "general".into(),
            start: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
            station: Station {
                callsign: "VK3AAA".into(),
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
        let file = "<EOH><CALL:6>JA1ABC <QSO_DATE:8>20260105 <TIME_ON:6>083015 <BAND:3>20m <MODE:4>MFSK \
                    <SUBMODE:3>FT4 <NAME:4>Taro <LOTW_QSL_RCVD:1>Y <TX_PWR:3>100 \
                    <STATION_CALLSIGN:8>VK3AAA/P <DXCC:3>339 <APP_QSOX_RECORD_ID:14>0a1b2c3d4e5f-7 <EOR>";
        let (qsos, _) = import::select(&import::parse(file.as_bytes()), &def, &setup, &[], None, None);
        let cty = Cty::parse("JA,Japan,339,AS,25,45,36.40,-138.38,-9.0,JA;\n");
        let text = render(&def, &setup, &qsos, &cty, "1.0");
        for f in [
            "<CALL:6>JA1ABC ",
            "<MODE:4>MFSK <SUBMODE:3>FT4 ",
            "<NAME:4>Taro ",
            "<LOTW_QSL_RCVD:1>Y ",
            "<TX_PWR:3>100 ",
            "<STATION_CALLSIGN:8>VK3AAA/P ",
            "<DXCC:3>339 <COUNTRY:5>Japan <CONT:2>AS <CQZ:2>25 <ITUZ:2>45 ",
            "<APP_QSOX_RECORD_ID:14>0a1b2c3d4e5f-7 ",
        ] {
            assert!(text.contains(f), "{f} missing from {text}");
        }
        assert!(!text.contains("CONTEST_ID"));
        assert_eq!(text.matches("STATION_CALLSIGN").count(), 1);
        let (again, _) = import::select(&import::parse(text.as_bytes()), &def, &setup, &[], None, None);
        assert_eq!(again[0].mode, "FT4");
        assert_eq!(again[0].details.name, "Taro");
        assert_eq!(again[0].details.dxcc, Some(339));
        // The record ID goes with the contact, not among its other fields.
        assert_eq!(qsos[0].details.record_id, "0a1b2c3d4e5f-7");
        assert!(!qsos[0].details.adif.contains_key("APP_QSOX_RECORD_ID"));
        assert_eq!(text.matches("APP_QSOX_RECORD_ID").count(), 1);
        assert_eq!(again[0].details.record_id, "0a1b2c3d4e5f-7");
    }
}
