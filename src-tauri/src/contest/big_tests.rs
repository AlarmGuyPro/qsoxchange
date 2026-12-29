//! CQ WW, ARRL DX and Sweepstakes: points, multipliers, dupes and exchanges, with a
//! small country file of the places the tests need.
use super::engine::{Evaluation, evaluate};
use super::*;
use crate::dxcc::Cty;
use crate::export::cabrillo;
use crate::model::{LogSetup, Qso, Station};
use chrono::{DateTime, Duration, TimeZone, Utc};

const CTY: &str = "\
K,United States,291,NA,5,8,37.60,91.87,5.0,K W N AA =W1AW;
VE,Canada,1,NA,5,9,44.00,79.00,5.0,VE VA;
KH6,Hawaii,110,OC,31,61,21.12,157.48,10.0,AH6 KH6 NH6 WH6;
KL7,Alaska,6,NA,1,1,64.00,150.00,9.0,KL7 AL7 NL7 WL7;
VK,Australia,150,OC,30,59,-23.70,-132.33,-10.0,AX VI VJ VK;
ZL,New Zealand,170,OC,32,60,-41.00,-174.00,-12.0,ZL ZM;
JA,Japan,339,AS,25,45,36.40,-138.38,-9.0,JA 7J 7K;
DL,Germany,230,EU,14,28,51.00,-10.00,-1.0,DL DA DB DC DD DF DG DH DJ DK DM;
G,England,223,EU,14,27,52.77,1.47,0.0,G M 2E;
ZS,South Africa,462,AF,38,57,-29.00,-24.00,-2.0,ZS;
PY,Brazil,108,SA,11,15,-12.00,53.00,3.0,PY PP PU;
JD/o,Ogasawara,192,AS,27,45,27.05,-142.20,-9.0,JD1;
BY,China,318,AS,24,44,36.00,-103.00,-8.0,BY BA BD;
UA9,Asiatic Russia,15,AS,17,30,55.88,-84.08,-7.0,R8 R9 UA9 UA0;
YB,Indonesia,327,OC,28,51,-2.00,-110.00,-7.0,YB YC YD;
XE,Mexico,50,NA,6,10,23.00,102.00,6.0,XE XF;
YU,Serbia,296,EU,15,28,44.00,-21.00,-1.0,YT YU;
ON,Belgium,209,EU,14,27,50.70,-4.85,-1.0,ON OO OP OQ OR OS OT;
PA,Netherlands,263,EU,14,27,52.28,-5.47,-1.0,PA PB PC PD PE PF PG PH PI;
SP,Poland,269,EU,15,28,52.28,-18.67,-1.0,SP SQ SO SN HF 3Z;
EA,Spain,281,EU,14,37,40.37,4.88,-1.0,EA EB EC ED EE EF EG EH;
GM,Scotland,279,EU,14,27,56.82,4.18,0.0,GM MM 2M;
F,France,227,EU,14,27,46.00,-2.00,-1.0,F;
EU,Belarus,27,EU,16,29,53.88,-28.03,-2.0,EU EV EW;
OZ,Denmark,221,EU,14,18,56.00,-10.00,-1.0,OZ OU OV 5P 5Q;
SM,Sweden,284,EU,14,18,61.20,-14.57,-1.0,SM SA SB SC SD SE SF SG SH SI SJ SK SL 7S 8S;
LA,Norway,266,EU,14,18,61.00,-9.00,-1.0,LA LB LC LG LI LJ LN;
9A,Croatia,497,EU,15,28,45.18,-15.30,-1.0,9A;
HA,Hungary,239,EU,15,28,47.12,-19.28,-1.0,HA HG;
4X,Israel,336,AS,20,39,31.32,-34.82,-2.0,4X 4Z;
LZ,Bulgaria,212,EU,20,28,42.83,-25.08,-2.0,LZ;
";

fn def(id: &str) -> ContestDef {
    let (defs, errors) = load_all(None);
    assert!(errors.is_empty(), "{errors:?}");
    defs.into_iter().find(|d| d.id == id).unwrap()
}

fn start() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 24, 0, 0, 0).unwrap()
}

fn setup(id: &str, call: &str, sent: &str) -> LogSetup {
    LogSetup {
        contest_id: id.into(),
        start: start(),
        station: Station {
            callsign: call.into(),
            ..Default::default()
        },
        sent_number: sent.into(),
        serial_per_band: false,
        utc_offset_minutes: 0,
        location: String::new(),
        categories: Default::default(),
        bonus_bands: Default::default(),
        soapbox: String::new(),
        generic: Default::default(),
    }
}

fn qso(id: i64, minute: i64, call: &str, band: &str, mode: &str, sent: &str, rcvd: &str) -> Qso {
    Qso {
        id,
        time: start() + Duration::minutes(minute),
        call: call.into(),
        band: band.into(),
        mode: mode.into(),
        freq_khz: None,
        sent_rst: "59".into(),
        sent_nr: id.to_string(),
        sent_locator: String::new(),
        rcvd_rst: "59".into(),
        rcvd_nr: String::new(),
        rcvd_locator: String::new(),
        operator: String::new(),
        sent_exch: sent.into(),
        rcvd_exch: rcvd.into(),
        details: Default::default(),
    }
}

/// A Cabrillo line with its column padding squeezed to single spaces.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn run(d: &ContestDef, s: &LogSetup, qsos: &[Qso]) -> Evaluation {
    evaluate(d, s, qsos, &Cty::parse(CTY))
}

#[test]
fn cqww_scores_points_by_country_and_continent() {
    let d = def("cqww-ssb");
    let s = setup("cqww-ssb", "VK3AAA", "30");
    let q = [
        qso(1, 1, "JA1ABC", "20m", "PH", "30", "25"),  // another continent: 3
        qso(2, 2, "VK2XYZ", "20m", "PH", "30", "30"),  // own country: 0
        qso(3, 3, "ZL1ABC", "20m", "PH", "30", "32"),  // same continent: 1
        qso(4, 4, "DL1ABC", "20m", "PH", "30", "14"),  // 3
        qso(5, 5, "DL1ABC", "40m", "PH", "30", "14"),  // another band: not a dupe, 3
        qso(6, 6, "DL1ABC", "20m", "PH", "30", "14"),  // a dupe
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 0.0, 1.0, 3.0, 3.0, 0.0]);
    assert!(e.results[5].dupe && !e.results[4].dupe);
    // 20m: zones 25, 30, 32, 14 and countries Japan, Australia, NZ, Germany = 8.
    // 40m: zone 14 and Germany = 2. Ten band multipliers.
    assert_eq!(e.score.groups[0].mults, 10);
    assert_eq!(e.score.total, (3.0 + 0.0 + 1.0 + 3.0 + 3.0) * 10.0);
    // The own-country contact still counts for its zone and country.
    assert!(e.results[1].new_mult && e.results[1].mult.contains("Zone 30") && e.results[1].mult.contains("Australia"));
    assert!(!e.results[4].mult.is_empty() && e.results[4].new_mult);
}

#[test]
fn the_multipliers_still_to_work_and_the_run() {
    let d = def("cqww-ssb");
    let s = setup("cqww-ssb", "VK3AAA", "30");
    let q = [qso(1, 10, "JA1ABC", "20m", "PH", "30", "25"), qso(2, 70, "DL1ABC", "20m", "PH", "30", "14"), qso(3, 80, "DL1ABC", "20m", "PH", "30", "14")];
    let cty = Cty::parse(CTY);
    let missing = super::progress::missing(&d, &s, &q, &cty);
    let zones20 = missing.iter().find(|m| m.name == "CQ zones" && m.band.as_deref() == Some("20m")).unwrap();
    assert_eq!((zones20.worked, zones20.total), (2, 40));
    assert!(!zones20.missing.iter().any(|(v, _)| v == "Zone 25" || v == "Zone 14"));
    assert!(zones20.missing.iter().any(|(v, _)| v == "Zone 1"));
    let zones40 = missing.iter().find(|m| m.name == "CQ zones" && m.band.as_deref() == Some("40m")).unwrap();
    assert_eq!(zones40.worked, 0);
    let countries20 = missing.iter().find(|m| m.name == "Countries" && m.band.as_deref() == Some("20m")).unwrap();
    assert_eq!(countries20.worked, 2);
    assert!(!countries20.missing.iter().any(|(v, _)| v == "Japan"));

    // The run: the dupe left out; minutes from the start, and the score along the way.
    let r = super::progress::run(&d, &s, &q, &cty, 1, "CQ WW", true);
    assert_eq!(r.points.iter().map(|p| (p.0, p.1, p.2)).collect::<Vec<_>>(), [(10, 1, 2), (70, 2, 4)]);
    assert_eq!(r.points[1].3, 6.0 * 4.0);
}

#[test]
fn cqww_north_america_scores_two_within_the_continent() {
    let d = def("cqww-cw");
    let s = setup("cqww-cw", "W1AW", "5");
    let q = [
        qso(1, 1, "VE3ABC", "20m", "CW", "5", "5"),   // NA, other country: 2
        qso(2, 2, "K1ABC", "20m", "CW", "5", "5"),    // own country: 0
        qso(3, 3, "PY2ABC", "20m", "CW", "5", "11"),  // South America: 3
        qso(4, 4, "G3ABC", "20m", "CW", "5", "14"),   // 3
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 0.0, 3.0, 3.0]);
}

#[test]
fn cqww_checks_the_zone_and_the_mode() {
    let d = def("cqww-ssb");
    let s = setup("cqww-ssb", "VK3AAA", "30");
    let e = run(
        &d,
        &s,
        &[
            qso(1, 1, "JA1ABC", "20m", "PH", "30", ""),
            qso(2, 2, "JA1ABC", "15m", "PH", "30", "41"),
            qso(3, 3, "JA2ABC", "20m", "CW", "30", "25"),  // CW in the SSB contest
            qso(4, 4, "JA3ABC", "30m", "PH", "30", "25"),  // 30 m isn't a CQ WW band
        ],
    );
    assert!(e.results[0].warning.as_deref().unwrap().contains("CQ zone"));
    assert!(e.results[1].warning.as_deref().unwrap().contains("CQ zone"));
    // A contact with a bad zone still scores its points and country, not the zone.
    assert_eq!(e.results[0].points, 3.0);
    assert_eq!(e.results[0].mult, "Japan");
    assert!(e.results[2].invalid.is_some() && e.results[3].invalid.is_some());
}

#[test]
fn cqww_needs_the_country_file_to_score() {
    let d = def("cqww-ssb");
    let s = setup("cqww-ssb", "VK3AAA", "30");
    let e = evaluate(&d, &s, &[qso(1, 1, "JA1ABC", "20m", "PH", "30", "25")], &Cty::default());
    assert!(e.results[0].warning.as_deref().unwrap().contains("ountry file"));
}

#[test]
fn arrl_dx_from_the_united_states() {
    let d = def("arrl-dx-cw");
    let s = setup("arrl-dx-cw", "W1AW", "CT");
    let q = [
        qso(1, 1, "JA1ABC", "20m", "CW", "CT", "100"),
        qso(2, 2, "JA1ABC", "40m", "CW", "CT", "100"),   // another band: counts, and the country again
        qso(3, 3, "DL1ABC", "20m", "CW", "CT", "KW"),
        qso(4, 4, "K1ABC", "20m", "CW", "CT", "MA"),     // W/VE doesn't work W/VE
        qso(5, 5, "KH6ABC", "20m", "CW", "CT", "100"),   // Hawaii is DX
        qso(6, 6, "DL1ABC", "20m", "CW", "CT", ""),      // a dupe
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 3.0, 3.0, 0.0, 3.0, 0.0]);
    assert!(e.results[3].invalid.as_deref().unwrap().contains("DX stations only"));
    assert!(e.results[5].dupe);
    // 20m: Japan, Germany, Hawaii; 40m: Japan.
    assert_eq!(e.score.groups[0].mults, 4);
    assert_eq!(e.score.total, 12.0 * 4.0);
    assert!(e.results[0].warning.is_none());
}

#[test]
fn arrl_dx_from_australia() {
    let d = def("arrl-dx-ssb");
    let s = setup("arrl-dx-ssb", "VK3AAA", "100");
    let q = [
        qso(1, 1, "W1ABC", "20m", "PH", "100", "CT"),
        qso(2, 2, "W2ABC", "20m", "PH", "100", "CT"),   // CT again on 20m: no new multiplier
        qso(3, 3, "W3ABC", "40m", "PH", "100", "ct"),   // CT on 40 m is new
        qso(4, 4, "VE3ABC", "20m", "PH", "100", "ON"),
        qso(5, 5, "W4ABC", "20m", "PH", "100", "MD"),
        qso(6, 6, "W5ABC", "20m", "PH", "100", "DC"),   // DC is not Maryland
        qso(7, 7, "JA1ABC", "20m", "PH", "100", "100"), // DX works W/VE only
        qso(8, 8, "W6ABC", "20m", "PH", "100", "100"),  // a W station sending power
        qso(9, 9, "KL7ABC", "20m", "PH", "100", "100"), // Alaska is DX
    ];
    let e = run(&d, &s, &q);
    assert_eq!(e.results[6].invalid.as_deref(), Some("DX stations work W/VE stations only"));
    assert!(e.results[8].invalid.is_some());
    // CT (20m), CT (40m), ON, MD, DC = 5; the W6 with power has no state.
    assert_eq!(e.score.groups[0].mults, 5);
    assert!(e.results[7].warning.as_deref().unwrap().contains("state or province"));
    assert!(!e.results[1].new_mult && e.results[2].new_mult);
    // Seven contacts count: W1 W2 W3 VE3 W4 W5 W6.
    assert_eq!(e.score.total, 7.0 * 3.0 * 5.0);
}

#[test]
fn sweepstakes_scores_sections_once_for_the_contest() {
    let d = def("arrl-ss-cw");
    let mut s = setup("arrl-ss-cw", "W1AW", "A 72 CT");
    let q = [
        {
            let mut x = qso(1, 1, "K5ZD", "20m", "CW", "A 72 CT", "B 69 EMA");
            x.rcvd_nr = "1".into();
            x
        },
        {
            let mut x = qso(2, 2, "K5ZD", "40m", "CW", "A 72 CT", "B 69 EMA"); // dupe on another band
            x.rcvd_nr = "2".into();
            x
        },
        {
            let mut x = qso(3, 3, "W6AAA", "40m", "CW", "A 72 CT", "U 55 SV"); // a new section
            x.rcvd_nr = "3".into();
            x
        },
        {
            let mut x = qso(4, 4, "W6BBB", "15m", "CW", "A 72 CT", "a 20 sv"); // the same section on another band
            x.rcvd_nr = "4".into();
            x
        },
        {
            let mut x = qso(5, 5, "DL1ABC", "15m", "CW", "A 72 CT", "B 80 DX"); // DX: points, no multiplier
            x.rcvd_nr = "5".into();
            x
        },
        {
            let mut x = qso(6, 6, "W7AAA", "10m", "CW", "A 72 CT", "B 69 XX"); // not a section
            x.rcvd_nr = "6".into();
            x
        },
    ];
    let e = run(&d, &s, &q);
    assert!(e.results[1].dupe);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 0.0, 2.0, 2.0, 2.0, 2.0]);
    assert_eq!(e.results[0].mult, "EMA");
    assert!(e.results[3].mult == "SV" && !e.results[3].new_mult);
    assert!(e.results[4].mult.is_empty() && e.results[4].warning.is_none());
    assert!(e.results[5].warning.as_deref().unwrap().contains("XX"));
    // EMA and SV: 2 sections, 5 counted contacts of 2 points.
    assert_eq!(e.score.groups[0].mults, 2);
    assert_eq!(e.score.total, 10.0 * 2.0);
    // QRP doubles it.
    s.categories.insert("CATEGORY-POWER".into(), "QRP".into());
    assert_eq!(run(&d, &s, &q).score.total, 40.0);
}

#[test]
fn sweepstakes_cabrillo_line() {
    let d = def("arrl-ss-ssb");
    let mut x = qso(1, 1, "K5ZD", "20m", "PH", "A 72 CT", "B 69 EMA");
    x.rcvd_nr = "17".into();
    x.sent_nr = "1".into();
    let line = squeeze(&cabrillo::qso_line(&d, "W1AW", &x));
    assert!(line.ends_with("W1AW 1 A W1AW 72 CT K5ZD 17 B K5ZD 69 EMA"), "{line}");
}

#[test]
fn cqww_and_arrl_dx_cabrillo_lines() {
    let cq = qso(1, 1, "JA1ABC", "20m", "PH", "5", "25");
    let line = squeeze(&cabrillo::qso_line(&def("cqww-ssb"), "VK3AAA", &cq));
    assert!(line.ends_with("VK3AAA 59 05 JA1ABC 59 25"), "{line}");
    let dx = qso(1, 1, "W1ABC", "20m", "PH", "100", "ct");
    let line = squeeze(&cabrillo::qso_line(&def("arrl-dx-ssb"), "VK3AAA", &dx));
    assert!(line.ends_with("VK3AAA 59 100 W1ABC 59 CT"), "{line}");
}

/// Compares the engine with a real N1MM export. Run with
/// `QSOX_ADI=file.adi QSOX_CTY=cty.csv QSOX_CALL=VK2YI QSOX_ZONE=30 QSOX_CONTEST=cqww-ssb cargo test n1mm_cqww -- --ignored --nocapture`.
#[test]
#[ignore]
fn n1mm_cqww() {
    let (Ok(adi), Ok(cty)) = (std::env::var("QSOX_ADI"), std::env::var("QSOX_CTY")) else {
        return;
    };
    let text = std::fs::read_to_string(adi).unwrap();
    let call = std::env::var("QSOX_CALL").unwrap();
    let zone = std::env::var("QSOX_ZONE").unwrap_or_default();
    let id = std::env::var("QSOX_CONTEST").unwrap_or("cqww-ssb".into());
    let body = &text[text.to_ascii_uppercase().find("<EOH>").unwrap() + 5..];
    let mut qsos = Vec::new();
    let mut n1mm: Vec<(f64, bool, bool)> = Vec::new();
    for rec in body.split("<EOR>").filter(|r| r.contains('<')) {
        let mut f = std::collections::HashMap::new();
        let mut rest = rec;
        while let Some(i) = rest.find('<') {
            let tag = &rest[i + 1..];
            let Some(j) = tag.find('>') else { break };
            let mut p = tag[..j].split(':');
            let name = p.next().unwrap().to_ascii_uppercase();
            let len: usize = p.next().and_then(|l| l.parse().ok()).unwrap_or(0);
            let val: String = tag[j + 1..].chars().take(len).collect();
            rest = &tag[j + 1 + val.len()..];
            f.insert(name, val);
        }
        let g = |k: &str| f.get(k).cloned().unwrap_or_default();
        let t = chrono::NaiveDateTime::parse_from_str(&format!("{}{}", g("QSO_DATE"), g("TIME_ON")), "%Y%m%d%H%M%S").unwrap();
        let mut q = qso(qsos.len() as i64 + 1, 0, &g("CALL"), &g("BAND").to_lowercase(), if id.ends_with("cw") { "CW" } else { "PH" }, &zone, if id.starts_with("cqww") { g("CQZ") } else { String::new() }.as_str());
        q.rcvd_nr = g("SRX");
        q.time = Utc.from_utc_datetime(&t);
        qsos.push(q);
        n1mm.push((g("APP_N1MM_POINTS").parse().unwrap_or(0.0), g("APP_N1MM_MULT1").parse::<u32>().unwrap_or(0) > 0, g("APP_N1MM_MULT2").parse::<u32>().unwrap_or(0) > 0));
    }
    let d = def(&id);
    let mut s = setup(&id, &call, &zone);
    // The contacts as the import makes them, exchange included, in the file's order.
    let records = crate::import::parse(text.as_bytes());
    s.start = crate::import::start_of(&d, &records).unwrap();
    let (imported, _) = crate::import::select(&records, &d, &s, &[], None, None);
    assert_eq!(imported.len(), qsos.len(), "the import dropped contacts");
    let qsos = imported;
    let e = evaluate(&d, &s, &qsos, &Cty::load(std::path::Path::new(&cty)));
    let mut pts_diff: Vec<String> = Vec::new();
    let mut mult_diff: Vec<String> = Vec::new();
    let (mut n_z, mut n_c, mut n_p, mut my_p) = (0, 0, 0.0, 0.0);
    for (i, (r, n)) in e.results.iter().zip(&n1mm).enumerate() {
        n_p += n.0;
        my_p += r.points;
        n_z += n.1 as u32;
        n_c += n.2 as u32;
        let line = |what: &str| format!("#{} {} {} {what}: mine pts {} mult {:?} new {} | N1MM pts {} zone {} country {} | warn {:?} inv {:?} dupe {}", i + 1, qsos[i].call, qsos[i].band, r.points, r.mult, r.new_mult, n.0, n.1, n.2, r.warning, r.invalid, r.dupe);
        if r.points != n.0 {
            pts_diff.push(line("points"));
        }
        if r.new_mult != (n.1 || n.2) {
            mult_diff.push(line("mult"));
        }
    }
    println!("{} contacts, dupes {}, invalid {}", qsos.len(), e.score.dupes, e.score.invalid);
    println!("points: mine {my_p} N1MM {n_p}; {} contacts differ", pts_diff.len());
    for l in pts_diff.iter().take(20) {
        println!("  {l}");
    }
    println!("N1MM multipliers: zones {n_z} countries {n_c} = {}; mine {}; {} contacts differ", n_z + n_c, e.score.groups[0].mults, mult_diff.len());
    for l in mult_diff.iter().take(20) {
        println!("  {l}");
    }
    println!("score: mine {} N1MM {}", e.score.total, n_p * (n_z + n_c) as f64);
    let mut per_band: std::collections::BTreeMap<String, (u32, u32, u32)> = Default::default();
    for (i, r) in e.results.iter().enumerate() {
        let b = per_band.entry(qsos[i].band.clone()).or_default();
        b.0 += r.new_mult as u32;
        b.1 += n1mm[i].1 as u32;
        b.2 += n1mm[i].2 as u32;
    }
    println!("per band (my new mults, N1MM flag1, flag2): {per_band:?}");
    if let Ok(list) = std::env::var("QSOX_SHOW") {
        let cty = Cty::load(std::path::Path::new(&cty));
        for (i, q) in qsos.iter().enumerate().take(list.parse().unwrap_or(0)) {
            if q.band == "20m" {
                let c = cty.lookup(&q.call).map(|c| c.country).unwrap_or_default();
                println!("  .{} {} -> {} | N1MM zone {} country {} | mine {:?} new {}", i + 1, q.call, c, n1mm[i].1, n1mm[i].2, e.results[i].mult, e.results[i].new_mult);
            }
        }
    }
}

#[test]
fn oceania_dx_points_by_band_prefixes_and_who_can_work_whom() {
    // The 2026 rules, and N1MM+'s scoring of a real log: points by band, WPX prefixes once per band.
    let d = def("oceania-dx-ssb");
    let s = setup("oceania-dx-ssb", "VK3AAA", "");
    let q = [
        qso(1, 1, "VK2XYZ", "40m", "PH", "", ""),  // Oceania too: 5 on 40 m, prefix VK2
        qso(2, 2, "ZL1ABC", "40m", "PH", "", ""),  // 5, ZL1
        qso(3, 3, "DL1ABC", "20m", "PH", "", ""),  // 1 on 20 m, DL1
        qso(4, 4, "DL1XYZ", "20m", "PH", "", ""),  // DL1 again on 20 m: no new multiplier
        qso(5, 5, "DL1XYZ", "10m", "PH", "", ""),  // 3 on 10 m, DL1 on another band counts
        qso(6, 6, "G3ABC", "160m", "PH", "", ""),  // 20 on 160 m
        qso(7, 7, "G3ABC", "80m", "PH", "", ""),   // 10 on 80 m
        qso(8, 8, "G3ABC", "15m", "PH", "", ""),   // 2 on 15 m
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [5.0, 5.0, 1.0, 1.0, 3.0, 20.0, 10.0, 2.0]);
    assert_eq!(e.results.iter().map(|r| r.new_mults).sum::<u32>(), 7);
    // Outside Oceania, only Oceania can be worked.
    let outside = setup("oceania-dx-ssb", "DL9AAA", "");
    let e = run(&d, &outside, &[qso(1, 1, "G3ABC", "20m", "PH", "", ""), qso(2, 2, "ZL1ABC", "20m", "PH", "", "")]);
    assert!(e.results[0].invalid.as_deref().unwrap().contains("Oceania"));
    assert_eq!(e.results[1].points, 1.0);
}

/// The ADIF import as the "Import log file" button does it: contest and start from the
/// file, then the contacts into a log of that contest.
fn import_adif(bytes: &[u8], call: &str) -> (ContestDef, LogSetup, Vec<Qso>, crate::import::ImportSummary) {
    let (defs, _) = load_all(None);
    let records = crate::import::parse(bytes);
    let d = crate::import::find_contest(&defs, bytes, &records).expect("contest").clone();
    let mut s = setup(&d.id, call, "30");
    s.start = crate::import::start_of(&d, &records).unwrap();
    let (qsos, summary) = crate::import::select(&records, &d, &s, &[], None, None);
    (d, s, qsos, summary)
}

#[test]
fn imports_an_n1mm_cqww_log() {
    let adi = "ADIF Export from N1MMLogger.net\nContest Name: CQWWSSB - 2025-10-25\n<EOH>\n\
 <CALL:5>KW7MM <QSO_DATE:8>20251025 <TIME_ON:6>013301 <BAND:3>10M <STATION_CALLSIGN:5>VK2YI <FREQ:8>28.53980 <CONTEST_ID:9>CQ-WW-SSB <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <CQZ:1>3 <STX:1>1 <EOR>\n\
 <CALL:6>DL1ABC <QSO_DATE:8>20251025 <TIME_ON:6>013350 <BAND:3>20M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <CQZ:2>15 <STX:1>2 <CONTEST_ID:9>CQ-WW-SSB <EOR>\n";
    let (d, s, qsos, summary) = import_adif(adi.as_bytes(), "VK2YI");
    assert_eq!(d.id, "cqww-ssb");
    assert_eq!(s.start, Utc.with_ymd_and_hms(2025, 10, 25, 0, 0, 0).unwrap());
    assert_eq!((summary.imported, summary.not_in_contest, summary.unreadable), (2, 0, 0));
    assert_eq!(qsos[0].rcvd_exch, "3");
    assert_eq!(qsos[1].rcvd_exch, "15");
    let e = run(&d, &s, &qsos);
    assert_eq!(e.score.groups[0].points, 6.0);
}

#[test]
fn finds_contests_by_name_or_id() {
    let (defs, _) = load_all(None);
    let find = |text: &str| {
        let records = crate::import::parse(text.as_bytes());
        crate::import::find_contest(&defs, text.as_bytes(), &records).map(|d| d.id.clone())
    };
    assert_eq!(find("<EOH> <CALL:3>K1A <CONTEST_ID:14>Oceania-DX-SSB <EOR>").as_deref(), Some("oceania-dx-ssb"));
    assert_eq!(find("Contest Name: ARRL-SS-CW - 2025-11-01\n<EOH> <CALL:3>K1A <EOR>").as_deref(), Some("arrl-ss-cw"));
    assert_eq!(find("<EOH> <CALL:3>K1A <CONTEST_ID:7>NO-SUCH <EOR>"), None);
    assert_eq!(find("<EOH> <CALL:3>K1A <EOR>"), None);
}

/// Imports real N1MM exports end to end. Run with
/// `QSOX_ADI=file.adi QSOX_CALL=VK2YI QSOX_ZONE=30 cargo test imports_real -- --ignored --nocapture`.
#[test]
#[ignore]
fn imports_real_n1mm_logs() {
    let (Ok(adi), Ok(cty)) = (std::env::var("QSOX_ADI"), std::env::var("QSOX_CTY")) else { return };
    let (d, mut s, qsos, summary) = import_adif(&std::fs::read(adi).unwrap(), "VK2YI");
    s.sent_number = std::env::var("QSOX_ZONE").unwrap_or_default();
    let e = evaluate(&d, &s, &qsos, &Cty::load(std::path::Path::new(&cty)));
    println!("{}: {summary:?} start {} -> score {} ({} contacts, {} dupes)", d.name, s.start, e.score.total, e.score.qsos, e.score.dupes);
}

#[test]
fn cqwpx_points_double_on_the_low_bands_and_prefixes_count_once() {
    let d = def("cqwpx-ssb");
    let s = setup("cqwpx-ssb", "VK3AAA", "");
    let q = [
        qso(1, 1, "JA1ABC", "20m", "PH", "", ""),  // another continent, high band: 3
        qso(2, 2, "JA1ABC", "40m", "PH", "", ""),  // low band: 6, and the prefix isn't new
        qso(3, 3, "ZL1ABC", "20m", "PH", "", ""),  // own continent: 1
        qso(4, 4, "ZL1ABC", "40m", "PH", "", ""),  // 2
        qso(5, 5, "VK2XYZ", "20m", "PH", "", ""),  // own country: 1 on any band
        qso(6, 6, "VK2XYZ", "40m", "PH", "", ""),  // 1
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 6.0, 1.0, 2.0, 1.0, 1.0]);
    // Prefixes JA1, ZL1 and VK2, each once for the contest.
    assert_eq!(e.score.groups[0].mults, 3);
    assert!(e.results[0].new_mult && !e.results[1].new_mult);
    assert_eq!(e.score.total, 14.0 * 3.0);
    // In North America, another country on the continent is 2, and 4 on the low bands.
    let na = setup("cqwpx-ssb", "W1AW", "");
    let e = run(&d, &na, &[qso(1, 1, "VE3ABC", "20m", "PH", "", ""), qso(2, 2, "VE3ABC", "40m", "PH", "", ""), qso(3, 3, "K1ABC", "20m", "PH", "", "")]);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 4.0, 1.0]);
}

/// Timing of scoring a big log, as happens when a contact is logged or while typing a
/// call. Run with `QSOX_CTY=cty.csv cargo test --release timing -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_of_scoring() {
    let Ok(cty) = std::env::var("QSOX_CTY") else { return };
    let cty = Cty::load(std::path::Path::new(&cty));
    let calls = ["JA1ABC", "DL1ABC", "W1AW", "VK2XYZ", "ZL1ABC", "G3ABC", "PY2ABC", "ZS6XYZ", "VE3ABC", "K5ZD", "OK1ABC", "UA3ABC"];
    for (id, n) in [("cqww-ssb", 2_000), ("cqwpx-ssb", 20_000), ("oceania-dx-ssb", 20_000)] {
        let d = def(id);
        let s = setup(id, "VK3AAA", "30");
        let qsos: Vec<Qso> = (0..n)
            .map(|i| qso(i as i64 + 1, i as i64 / 10, &format!("{}{}", &calls[i % calls.len()][..calls[i % calls.len()].len() - 1], char::from(b'A' + (i / calls.len() % 26) as u8)), ["20m", "40m", "15m", "10m"][i % 4], "PH", "30", "14"))
            .collect();
        let t = std::time::Instant::now();
        let e = evaluate(&d, &s, &qsos, &cty);
        let full = t.elapsed();
        let t = std::time::Instant::now();
        let mut draft = qsos[0].clone();
        draft.id = -1;
        draft.call = "JA9ZZZ".into();
        let _ = super::engine::check(&d, &s, &qsos, &draft, &cty);
        println!("{id}: {n} contacts: score {:.0}; evaluate {:?}; check (per keystroke) {:?}", e.score.total, full, t.elapsed());
    }
}

/// Writes the contacts of real ADIF exports into an N1MM-style database, reads that back as an
/// N1MM+ import does, and checks it scores the same. Run with
/// `QSOX_ADI=file.adi QSOX_CTY=cty.csv QSOX_CALL=VK2YI QSOX_ZONE=30 cargo test s3db -- --ignored --nocapture`.
#[test]
#[ignore]
fn n1mm_database_scores_like_the_adif() {
    let (Ok(adi), Ok(cty)) = (std::env::var("QSOX_ADI"), std::env::var("QSOX_CTY")) else { return };
    let bytes = std::fs::read(adi).unwrap();
    let records = crate::import::parse(&bytes);
    let dir = std::env::temp_dir().join(format!("qsoxchange-s3db-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log.s3db");
    let c = rusqlite::Connection::open(&path).unwrap();
    c.execute_batch(
        "CREATE TABLE DXLOG (TS DATETIME, Call TEXT, Freq DOUBLE, Mode TEXT, SNT TEXT, RCV TEXT, NR INTEGER, Sect TEXT, Prec TEXT, CK INTEGER, ZN INTEGER, SentNr INTEGER, Band FLOAT, Exchange1 TEXT, Operator TEXT, Name TEXT, QTH TEXT, Comment TEXT, GridSquare TEXT, ContestNR INTEGER);
         CREATE TABLE ContestInstance (ContestID INTEGER PRIMARY KEY, ContestName TEXT, StartDate DATETIME, ContestNR INT);
         CREATE TABLE Station (Call TEXT PRIMARY KEY, CQZone SMALLINT);",
    )
    .unwrap();
    let call = std::env::var("QSOX_CALL").unwrap();
    let name = records[0]["CONTEST_ID"].clone();
    c.execute("INSERT INTO Station VALUES (?1, 30)", [&call]).unwrap();
    c.execute("INSERT INTO ContestInstance (ContestName, StartDate, ContestNR) VALUES (?1, '2025-01-01 00:00:00', 1)", [&name]).unwrap();
    for r in &records {
        let g = |k: &str| r.get(k).cloned().unwrap_or_default();
        let ts = format!("{}-{}-{} {}:{}:{}", &g("QSO_DATE")[..4], &g("QSO_DATE")[4..6], &g("QSO_DATE")[6..], &g("TIME_ON")[..2], &g("TIME_ON")[2..4], &g("TIME_ON")[4..6]);
        let freq: f64 = g("FREQ").parse::<f64>().unwrap() * 100_000.0;
        c.execute(
            "INSERT INTO DXLOG (TS, Call, Freq, Mode, SNT, RCV, NR, ZN, SentNr, ContestNR) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,1)",
            rusqlite::params![ts, g("CALL"), freq, "USB", g("RST_SENT"), g("RST_RCVD"), g("SRX").parse::<i64>().unwrap_or(0), g("CQZ").parse::<i64>().unwrap_or(0), g("STX").parse::<i64>().unwrap_or(0)],
        )
        .unwrap();
    }
    drop(c);
    let read = crate::n1mm::read(&path, &dir).unwrap();
    let (defs, _) = load_all(None);
    let from_db = &read[0];
    let def = crate::import::find_contest(&defs, b"", &from_db.records).unwrap().clone();
    let mut s = setup(&def.id, &call, &std::env::var("QSOX_ZONE").unwrap_or_default());
    s.start = crate::import::start_of(&def, &from_db.records).unwrap();
    let cty = Cty::load(std::path::Path::new(&cty));
    let (a, _) = crate::import::select(&from_db.records, &def, &s, &[], None, None);
    let (b, _) = crate::import::select(&records, &def, &s, &[], None, None);
    let (ea, eb) = (evaluate(&def, &s, &a, &cty), evaluate(&def, &s, &b, &cty));
    println!("{}: database {} contacts score {}; adif {} contacts score {}", def.name, a.len(), ea.score.total, b.len(), eb.score.total);
    assert_eq!(ea.score.total, eb.score.total);
    assert_eq!(a.len(), b.len());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn jidx_scores_prefectures_for_a_dx_station() {
    let d = def("jidx-ssb");
    let s = setup("jidx-ssb", "VK3AAA", "30");
    let q = [
        qso(1, 1, "JA1ABC", "15m", "PH", "30", "13"),    // prefecture 13, 1 point on 15 m
        qso(2, 2, "JA3ABC", "15m", "PH", "30", "25"),    // another prefecture
        qso(3, 3, "JA2ABC", "15m", "PH", "30", "13"),    // the same prefecture on the same band: no new multiplier
        qso(4, 4, "JA1XYZ", "80m", "PH", "30", "13"),    // 2 points on 80 m, and 13 counts again on a new band
        qso(5, 5, "JD1ABC", "160m", "PH", "30", "49"),   // the JD1 islands are Japanese: 4 points, prefecture 49
        qso(6, 6, "DL1ABC", "15m", "PH", "30", "14"),    // DX to DX: not a JIDX contact
        qso(7, 7, "JA4ABC", "15m", "PH", "30", ""),      // no prefecture sent: a warning, no multiplier
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 1.0, 1.0, 2.0, 4.0, 0.0, 1.0]);
    assert_eq!(e.results[5].invalid.as_deref(), Some("DX stations work Japanese stations only"));
    assert!(e.results[6].warning.as_deref().unwrap().contains("prefecture"));
    // 15 m: 13, 25; 80 m: 13; 160 m: 49.
    assert_eq!(e.score.groups[0].mults, 4);
    assert_eq!(e.score.total, 10.0 * 4.0);
    assert_eq!(e.results[0].mult, "13");
    // A Japanese station works DX only, and counts countries and zones.
    let ja = setup("jidx-ssb", "JA1ZZZ", "13");
    let e = run(&d, &ja, &[qso(1, 1, "DL1ABC", "15m", "PH", "13", "14"), qso(2, 2, "JA3ABC", "15m", "PH", "13", "25")]);
    assert_eq!(e.results[0].points, 1.0);
    assert_eq!(e.results[0].mult, "Germany, Zone 14");
    assert!(e.results[1].invalid.as_deref().unwrap().contains("Japanese stations work DX"));
}

#[test]
fn all_asian_scores_only_asian_contacts_and_counts_prefixes_per_band() {
    let d = def("aadx-ssb");
    let s = setup("aadx-ssb", "VK3AAA", "44");
    let q = [
        qso(1, 1, "JA1ABC", "15m", "PH", "44", "50"),   // Asian: 1 point, prefix JA1
        qso(2, 2, "JA1XYZ", "15m", "PH", "44", "33"),   // the same prefix on the same band: no new multiplier
        qso(3, 3, "JA1XYZ", "10m", "PH", "44", "33"),   // 10 m is 2 points and JA1 counts again there
        qso(4, 4, "BY1AB", "80m", "PH", "44", "20"),    // 80 m: 2 points
        qso(5, 5, "R9XYZ", "20m", "PH", "44", "45"),    // Asiatic Russia is Asian
        qso(6, 6, "YB1ABC", "10m", "PH", "44", "30"),   // Indonesia is in Oceania: a contact for no points
        qso(7, 7, "JD1ABC", "20m", "PH", "44", "31"),   // Ogasawara is Asian
        qso(8, 8, "JA2ABC", "15m", "PH", "44", ""),     // no age sent: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 1.0, 2.0, 2.0, 1.0, 0.0, 1.0, 1.0]);
    // All eight count as contacts, the Indonesian one for nothing.
    assert_eq!(e.score.qsos, 8);
    assert!(e.results[5].mult.is_empty() && !e.results[5].new_mult);
    assert!(e.results[7].warning.as_deref().unwrap().contains("age"));
    // Prefixes: JA1 on 15 m and 10 m, BY1 on 80 m, R9 on 20 m, JD1 on 20 m, JA2 on 15 m.
    assert_eq!(e.score.groups[0].mults, 6);
    assert_eq!(e.score.total, 9.0 * 6.0);
}

#[test]
fn imports_n1mm_jidx_and_all_asian_exchanges() {
    let jidx = "Contest Name: JIDXSSB - 2025-11-08\n<EOH>\n <CALL:6>JA6FEG <QSO_DATE:8>20251108 <TIME_ON:6>120824 <BAND:3>15M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <CQZ:2>25 <STX:1>1 <APP_N1MM_EXCHANGE1:2>43 <CONTEST_ID:8>JIDX-SSB <EOR>\n";
    let (d, s, qsos, summary) = import_adif(jidx.as_bytes(), "VK2YI");
    assert_eq!(d.id, "jidx-ssb");
    assert_eq!(s.start, Utc.with_ymd_and_hms(2025, 11, 8, 7, 0, 0).unwrap());
    assert_eq!(summary.imported, 1);
    assert_eq!(qsos[0].rcvd_exch, "43");
    let aadx = "Contest Name: ALLASIASSB - 2025-09-06\n<EOH>\n <CALL:6>JM7SKE <QSO_DATE:8>20250906 <TIME_ON:6>010011 <BAND:3>15M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <AGE:2>46 <CQZ:2>25 <STX:1>2 <CONTEST_ID:8>AADX-SSB <EOR>\n";
    let (d, _, qsos, _) = import_adif(aadx.as_bytes(), "VK2YI");
    assert_eq!(d.id, "aadx-ssb");
    assert_eq!(qsos[0].rcvd_exch, "46");
}

#[test]
fn jidx_and_all_asian_cabrillo_lines() {
    let jidx = qso(1, 1, "JA1ABC", "15m", "PH", "30", "7");
    let line = squeeze(&cabrillo::qso_line(&def("jidx-ssb"), "VK3AAA", &jidx));
    assert!(line.ends_with("VK3AAA 59 30 JA1ABC 59 07"), "{line}");
    let aadx = qso(1, 1, "JA1ABC", "15m", "PH", "44", "50");
    let line = squeeze(&cabrillo::qso_line(&def("aadx-ssb"), "VK3AAA", &aadx));
    assert!(line.ends_with("VK3AAA 59 44 JA1ABC 59 50"), "{line}");
}

#[test]
fn iaru_scores_by_zone_and_counts_zones_and_societies_per_band() {
    let d = def("iaru-hf");
    let s = setup("iaru-hf", "VK3AAA", "59");
    let q = [
        qso(1, 1, "VK2XYZ", "20m", "PH", "59", "59"),   // your own ITU zone: 1 point
        qso(2, 2, "ZL1ABC", "20m", "PH", "59", "60"),   // another zone on your continent: 3
        qso(3, 3, "JA1ABC", "20m", "PH", "59", "45"),   // another continent: 5
        qso(4, 4, "DL1HQ", "20m", "PH", "59", "ARRL"),  // a headquarters station: 1, and a society multiplier
        qso(5, 5, "JA1ABC", "20m", "CW", "59", "45"),   // the same station on another mode: a contact, but the zone is already counted
        qso(6, 6, "JA2ABC", "40m", "PH", "59", "45"),   // zone 45 counts again on a new band
        qso(7, 7, "JA3ABC", "20m", "PH", "59", "100"),  // not a zone
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(&points[..6], &[1.0, 3.0, 5.0, 1.0, 5.0, 5.0]);
    assert!(e.results[6].warning.as_deref().unwrap().contains("ITU zone"));
    // 20m: zones 59, 60, 45 and society ARRL; 40m: zone 45.
    assert_eq!(e.score.groups[0].mults, 5);
    assert!(e.results[3].new_mult && e.results[3].mult == "ARRL");
    assert!(!e.results[4].new_mult);
}

#[test]
fn cq160_scores_by_country_and_counts_states_and_countries() {
    let d = def("cq160-ssb");
    let s = setup("cq160-ssb", "W1AW", "CT");
    let q = [
        qso(1, 1, "K1ABC", "160m", "PH", "CT", "MA"),    // your own country: 2, and the state MA
        qso(2, 2, "VE3ABC", "160m", "PH", "CT", "ON"),   // another country, same continent: 5, and the province ON
        qso(3, 3, "DL1ABC", "160m", "PH", "CT", "14"),   // another continent: 10, and the country Germany
        qso(4, 4, "KL7ABC", "160m", "PH", "CT", "1"),    // Alaska is a DX country: 5 (North America), and a country multiplier
        qso(5, 5, "K2ABC", "160m", "PH", "CT", "MA"),    // MA again: no new multiplier
        qso(6, 6, "JA1ABC", "160m", "PH", "CT", ""),     // no zone sent: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 5.0, 10.0, 5.0, 2.0, 10.0]);
    // MA, ON, Germany, Alaska, Japan.
    assert_eq!(e.score.groups[0].mults, 5);
    assert!(e.results[5].warning.as_deref().unwrap().contains("CQ zone"));
    // From Australia: W is a state, not a country, and anyone can be worked.
    let vk = setup("cq160-ssb", "VK3AAA", "30");
    let e = run(&d, &vk, &[qso(1, 1, "K1ABC", "160m", "PH", "30", "CT"), qso(2, 2, "ZL1ABC", "160m", "PH", "30", "32"), qso(3, 3, "VK2XYZ", "160m", "PH", "30", "30")]);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [10.0, 5.0, 2.0]);
    assert_eq!(e.score.groups[0].mults, 3);
}

#[test]
fn arrl_10_counts_states_countries_and_modes() {
    let d = def("arrl-10");
    let s = setup("arrl-10", "VK3AAA", "");
    let with_serial = |id: i64, minute: i64, call: &str, mode: &str, exch: &str, nr: &str| {
        let mut x = qso(id, minute, call, "10m", mode, "", exch);
        x.rcvd_nr = nr.into();
        x
    };
    let q = [
        with_serial(1, 1, "K1ABC", "PH", "CT", ""),     // a state: 2 points on phone, and CT
        with_serial(2, 2, "K2ABC", "PH", "CT", ""),     // CT again on phone: no new multiplier
        with_serial(3, 3, "K1XYZ", "CW", "CT", ""),     // CT on CW is another multiplier, and 4 points
        with_serial(4, 4, "KH6ABC", "PH", "HI", ""),    // Hawaii is a state here
        with_serial(5, 5, "XE1ABC", "PH", "JAL", ""),   // a Mexican state
        with_serial(6, 6, "JA1ABC", "PH", "", "1"),     // DX to DX counts: 2 points, and Japan
        with_serial(7, 7, "VE3ABC", "PH", "", ""),      // no state sent: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 2.0, 4.0, 2.0, 2.0, 2.0, 2.0]);
    assert!(e.results[5].invalid.is_none() && e.results[5].mult == "Japan", "{:?}", e.results[5]);
    assert!(e.results[6].warning.as_deref().unwrap().contains("state"));
    // CT (phone), CT (CW), HI, XE JAL and Japan: W, VE and XE aren't counted as countries, KH6 neither.
    assert_eq!(e.score.groups[0].mults, 5);
    // A W station works DX stations, which send a serial number, and counts their countries.
    let w = setup("arrl-10", "W1AW", "CT");
    let mut x = qso(1, 1, "JA1ABC", "10m", "PH", "CT", "");
    x.rcvd_nr = "7".into();
    let e = run(&d, &w, &[x, qso(2, 2, "JA2ABC", "10m", "PH", "CT", "")]);
    assert!(e.results[0].warning.is_none() && e.results[0].mult == "Japan");
    assert!(e.results[1].warning.as_deref().unwrap().contains("serial"));
}

#[test]
fn arrl_10_cabrillo_sends_a_state_or_a_serial() {
    let d = def("arrl-10");
    let mut x = qso(1, 1, "K1ABC", "10m", "PH", "", "CT");
    x.sent_nr = "12".into();
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &x));
    assert!(line.ends_with("VK3AAA 59 12 K1ABC 59 CT"), "{line}");
    let mut y = qso(2, 2, "JA1ABC", "10m", "PH", "CT", "");
    y.rcvd_nr = "7".into();
    let line = squeeze(&cabrillo::qso_line(&d, "W1AW", &y));
    assert!(line.ends_with("W1AW 59 CT JA1ABC 59 7"), "{line}");
}

#[test]
fn field_day_scores_by_mode_and_power() {
    let d = def("arrl-fd");
    let mut s = setup("arrl-fd", "W1AW", "3A CT");
    s.categories.insert("CATEGORY-POWER".into(), "QRP".into());
    let q = [
        qso(1, 1, "K1ABC", "20m", "PH", "3A CT", "2B EMA"),  // phone: 1
        qso(2, 2, "K2ABC", "20m", "CW", "3A CT", "1D ENY"),  // CW: 2
        qso(3, 3, "K3ABC", "40m", "RY", "3A CT", "5A EPA"),  // digital: 2
        qso(4, 4, "K3ABC", "40m", "DG", "3A CT", "5A EPA"),  // RTTY and other digital are one group: a dupe
        qso(5, 5, "K4ABC", "40m", "PH", "3A CT", "XX"),      // a bad exchange: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    // QRP multiplies by 5.
    assert_eq!(points, [5.0, 10.0, 10.0, 0.0, 5.0]);
    assert!(e.results[3].dupe);
    assert!(e.results[4].warning.as_deref().unwrap().contains("class and section"));
    assert_eq!(e.score.total, 30.0);
    // A station running more than 100 W scores 1 a phone contact, and 2 with 100 W or less.
    s.categories.insert("CATEGORY-POWER".into(), "HIGH".into());
    assert_eq!(run(&d, &s, &q).score.total, 6.0);
    s.categories.insert("CATEGORY-POWER".into(), "LOW".into());
    assert_eq!(run(&d, &s, &q).score.total, 12.0);
}

#[test]
fn cwt_counts_each_call_once_as_a_multiplier() {
    let d = def("cwops-cwt");
    let s = setup("cwops-cwt", "VK3AAA", "TOM 1234");
    let q = [
        qso(1, 1, "K1ABC", "20m", "CW", "TOM 1234", "BOB 2222"),
        qso(2, 2, "K1ABC", "40m", "CW", "TOM 1234", "BOB 2222"),  // the same call on another band: points, not a multiplier
        qso(3, 3, "K1ABC", "40m", "CW", "TOM 1234", "BOB 2222"),  // a dupe
        qso(4, 4, "DL1ABC", "20m", "CW", "TOM 1234", "HANS DL"),
        qso(5, 5, "JA1ABC", "20m", "CW", "TOM 1234", "5555"),     // no name: a warning
    ];
    let e = run(&d, &s, &q);
    assert!(e.results[2].dupe);
    assert!(e.results[4].warning.as_deref().unwrap().contains("name"));
    // Four contacts count, and three different calls.
    assert_eq!(e.score.qsos, 4);
    assert_eq!(e.score.groups[0].mults, 3);
    assert_eq!(e.score.total, 4.0 * 3.0);
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &q[0]));
    assert!(line.ends_with("VK3AAA TOM 1234 K1ABC BOB 2222"), "{line}");
}

#[test]
fn imports_n1mm_iaru_exchanges() {
    let adi = "Contest Name: IARU - 2026-07-11\n<EOH>\n <CALL:5>DA0HQ <QSO_DATE:8>20260711 <TIME_ON:6>233133 <ITUZ:2>28 <BAND:3>20M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <STX:1>1 <CONTEST_ID:7>IARU-HF <EOR>\n <CALL:5>K1HQ <QSO_DATE:8>20260711 <TIME_ON:6>233233 <APP_N1MM_EXCHANGE1:4>ARRL <ITUZ:2>8 <BAND:3>20M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <STX:1>2 <CONTEST_ID:7>IARU-HF <EOR>\n";
    let (d, s, qsos, _) = import_adif(adi.as_bytes(), "VK2YI");
    assert_eq!(d.id, "iaru-hf");
    assert_eq!(s.start, Utc.with_ymd_and_hms(2026, 7, 11, 12, 0, 0).unwrap());
    assert_eq!(qsos[0].rcvd_exch, "28");
    assert_eq!(qsos[1].rcvd_exch, "ARRL");
}

/// Scratch check of a pasted CQ 160 log: scores it and shows the Cabrillo written for it.
#[test]
#[ignore]
fn pasted_cq160_log() {
    let Ok(cty) = std::env::var("QSOX_CTY") else { return };
    let cty = Cty::load(std::path::Path::new(&cty));
    let d = def("cq160-ssb");
    let mut s = setup("cq160-ssb", "VK2XYZ", "30");
    s.start = Utc.with_ymd_and_hms(2027, 2, 26, 22, 0, 0).unwrap();
    let mut a = qso(1, 0, "K1ABC", "160m", "PH", "30", "MA");
    a.time = Utc.with_ymd_and_hms(2027, 2, 27, 11, 15, 0).unwrap();
    a.freq_khz = Some(1845.0);
    let mut b = qso(2, 0, "JA1XYZ", "160m", "PH", "30", "25");
    b.time = Utc.with_ymd_and_hms(2027, 2, 27, 11, 22, 0).unwrap();
    b.freq_khz = Some(1852.0);
    let qsos = [a, b];
    let e = evaluate(&d, &s, &qsos, &cty);
    for (q, r) in qsos.iter().zip(&e.results) {
        println!("{} points {} mult {:?} warn {:?} invalid {:?}", q.call, r.points, r.mult, r.warning, r.invalid);
    }
    println!("score {:?}", e.score);
    println!("{}", cabrillo::render(&d, &s, &qsos, &e.score, "test"));
}

#[test]
fn iota_scores_island_and_world_stations_differently() {
    let d = def("rsgb-iota");
    // An island station on OC-001.
    let island = setup("rsgb-iota", "VK4SN", "OC-001");
    let mut n = 0;
    let mut mk = |call: &str, band: &str, mode: &str, sent: &str, rcvd: &str| {
        n += 1;
        let mut x = qso(n, n, call, band, mode, sent, rcvd);
        x.rcvd_nr = n.to_string();
        x
    };
    let q = [
        mk("DL1ABC", "20m", "PH", "OC-001", ""),         // a world station: 5
        mk("ZL1ABC", "20m", "PH", "OC-001", "OC-001"),   // the same reference as yours: 5
        mk("VK9XY", "20m", "PH", "OC-001", "oc003"),     // another reference: 15, typed without the hyphen
        mk("VK9XY", "20m", "CW", "OC-001", "OC-003"),    // the same station on CW: 15, and OC-003 counts again on CW
        mk("JA1ABC", "40m", "PH", "OC-001", "AS-007"),   // 15, a new band
        mk("JA2ABC", "40m", "PH", "OC-001", "AS-007"),   // the same reference on the same band and mode: points, no new multiplier
        mk("DL2ABC", "20m", "PH", "OC-001", "XX-9"),     // not a reference: a warning
    ];
    let e = run(&d, &island, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [5.0, 5.0, 15.0, 15.0, 15.0, 15.0, 5.0]);
    assert!(e.results[6].warning.as_deref().unwrap().contains("IOTA reference"));
    // 20m phone: OC-001, OC-003; 20m CW: OC-003; 40m phone: AS-007.
    assert_eq!(e.score.groups[0].mults, 4);
    assert_eq!(e.results[2].mult, "OC-003");
    assert!(!e.results[5].new_mult);
    // A world station scores 2 for a world station and 15 for any island station.
    let world = setup("rsgb-iota", "VK3AAA", "");
    let mut a = qso(1, 1, "DL1ABC", "20m", "PH", "", "");
    a.rcvd_nr = "1".into();
    let mut b = qso(2, 2, "VK9XY", "20m", "PH", "", "OC-003");
    b.rcvd_nr = "2".into();
    let e = run(&d, &world, &[a, b]);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 15.0]);
    assert!(e.results[0].warning.is_none());
}

#[test]
fn iota_cabrillo_and_import() {
    let d = def("rsgb-iota");
    let mut x = qso(1, 1, "VK9XY", "20m", "PH", "OC-001", "oc003");
    x.sent_nr = "12".into();
    x.rcvd_nr = "34".into();
    let line = squeeze(&cabrillo::qso_line(&d, "VK4SN", &x));
    assert!(line.ends_with("VK4SN 59 0012 OC-001 VK9XY 59 0034 OC-003"), "{line}");
    let adi = "Contest Name: IOTA - 2025-07-26\n<EOH>\n <CALL:5>VK9XY <QSO_DATE:8>20250726 <TIME_ON:6>130000 <BAND:3>20M <STATION_CALLSIGN:5>VK4SN <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <SRX:2>34 <STX:2>12 <SECTION:5>OC003 <CONTEST_ID:4>IOTA <EOR>\n <CALL:6>DL1ABC <QSO_DATE:8>20250726 <TIME_ON:6>130100 <BAND:3>20M <STATION_CALLSIGN:5>VK4SN <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <SRX:2>35 <STX:2>13 <CONTEST_ID:4>IOTA <EOR>\n";
    let (def, s, qsos, summary) = import_adif(adi.as_bytes(), "VK4SN");
    assert_eq!(def.id, "rsgb-iota");
    assert_eq!(s.start, Utc.with_ymd_and_hms(2025, 7, 26, 12, 0, 0).unwrap());
    assert_eq!(summary.imported, 2);
    assert_eq!(qsos[0].rcvd_exch, "OC-003");
    assert_eq!(qsos[0].rcvd_nr, "34");
    assert_eq!(qsos[1].rcvd_exch, "");
}

/// Reads a real N1MM+ database as the import does and compares each contact's points and
/// multipliers with N1MM's own. Run with
/// `QSOX_S3DB=file.s3db QSOX_CTY=cty.csv cargo test real_s3db -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_s3db_scores_like_n1mm() {
    let (Ok(db), Ok(cty)) = (std::env::var("QSOX_S3DB"), std::env::var("QSOX_CTY")) else { return };
    let cty = Cty::load(std::path::Path::new(&cty));
    let (defs, _) = load_all(None);
    let scratch = std::env::temp_dir();
    let only = std::env::var("QSOX_ONLY").ok();
    for c in crate::n1mm::read(std::path::Path::new(&db), &scratch).unwrap() {
        if c.records.is_empty() || only.as_deref().is_some_and(|o| !c.name.eq_ignore_ascii_case(o)) {
            continue;
        }
        let Some(d) = crate::import::find_contest(&defs, b"", &c.records) else {
            println!("{}: no such contest here ({} contacts)", c.name, c.records.len());
            continue;
        };
        let sent = c
            .sent_exchange
            .as_deref()
            .and_then(|s| s.split_whitespace().find_map(crate::contest::rules::iota_ref))
            .unwrap_or_default();
        let mut s = setup(&d.id, c.station_call.as_deref().unwrap_or("VK2YI"), &sent);
        s.start = crate::import::start_of(d, &c.records).unwrap();
        let (qsos, summary) = crate::import::select(&c.records, d, &s, &[], None, None);
        println!("{} -> {}: {} contacts read, {summary:?}", c.name, d.name, c.records.len());
        assert_eq!(qsos.len(), c.records.len(), "contacts were dropped");
        let e = evaluate(d, &s, &qsos, &cty);
        let (mut theirs_pts, mut mine_pts, mut flags, mut diff) = (0.0, 0.0, 0, Vec::new());
        for (i, (r, rec)) in e.results.iter().zip(&c.records).enumerate() {
            let n: f64 = rec.get("APP_N1MM_POINTS").and_then(|p| p.parse().ok()).unwrap_or(0.0);
            theirs_pts += n;
            mine_pts += r.points;
            // N1MM's multiplier flag is what the multiplier is worth (1, or 2 to 4 in WAE).
            flags += rec.get("APP_N1MM_MULT1").and_then(|f| f.parse::<u32>().ok()).unwrap_or(0);
            if r.points != n {
                diff.push(format!("#{} {} mine {} N1MM {n} exch {:?}", i + 1, qsos[i].call, r.points, qsos[i].rcvd_exch));
            }
        }
        println!("  points: mine {mine_pts} N1MM {theirs_pts}; {} contacts differ", diff.len());
        for l in diff.iter().take(10) {
            println!("    {l}");
        }
        println!("  multipliers: mine {} N1MM {flags}; score mine {} N1MM {}", e.score.groups[0].mults, e.score.total, theirs_pts * flags as f64);
        println!("  QSOs {} QTCs {} dupes {}", e.score.qsos, e.score.qtcs, e.score.dupes);
        let mut per_band: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
        for ((r, rec), q) in e.results.iter().zip(&c.records).zip(&qsos) {
            let b = per_band.entry(q.band.clone()).or_default();
            b.0 += r.new_mult as u32;
            b.1 += rec.get("APP_N1MM_MULT1").and_then(|f| f.parse::<u32>().ok()).is_some_and(|f| f > 0) as u32;
        }
        println!("  per band (my new mults, N1MM new mults): {per_band:?}");
        for ((r, rec), q) in e.results.iter().zip(&c.records).zip(&qsos) {
            let n1 = rec.get("APP_N1MM_MULT1").and_then(|f| f.parse::<u32>().ok()).unwrap_or(0) > 0;
            if r.new_mult != n1 && !r.mult.starts_with("QTC") {
                println!("    mult differs: {} {} mine {:?} new {} | N1MM new {} | inv {:?}", q.call, q.band, r.mult, r.new_mult, n1, r.invalid);
            }
        }
    }
}

fn qtc_row(id: i64, minute: i64, to: &str, series: &str, index: &str, time: &str, call: &str, serial: &str) -> Qso {
    let mut x = qso(id, minute, to, "20m", "PH", "", "");
    x.sent_rst.clear();
    x.rcvd_rst.clear();
    for (k, v) in [
        ("APP_QSOX_QTC", "S"),
        ("APP_QSOX_QTC_SERIES", series),
        ("APP_QSOX_QTC_INDEX", index),
        ("APP_QSOX_QTC_TIME", time),
        ("APP_QSOX_QTC_CALL", call),
        ("APP_QSOX_QTC_SERIAL", serial),
    ] {
        x.details.adif.insert(k.into(), v.into());
    }
    x
}

#[test]
fn wae_scores_qsos_qtcs_and_band_weighted_countries() {
    let d = def("wae-ssb");
    let s = setup("wae-ssb", "VK2YI", "");
    let eu = |id: i64, minute: i64, call: &str, band: &str| {
        let mut x = qso(id, minute, call, band, "PH", "", "");
        x.rcvd_nr = id.to_string();
        x
    };
    let mut q = vec![
        eu(1, 1, "DL1ABC", "20m"),   // Germany on 20m: worth 2
        eu(2, 2, "DL2ABC", "20m"),   // the same country on the same band: a contact only
        eu(3, 3, "DL3ABC", "40m"),   // Germany on 40m: worth 3
        eu(4, 4, "G3ABC", "80m"),    // England on 80m: worth 4
        eu(5, 5, "DL1ABC", "20m"),   // a repeat
        eu(6, 6, "JA1ABC", "20m"),   // Japan to Australia: not a WAE contact
    ];
    // A series of three QTCs to DL1ABC: each a point, no multiplier, and none are repeats of each other.
    for (n, (t, c, sn)) in [("0001", "DL2ABC", "2"), ("0002", "DL3ABC", "3"), ("0003", "G3ABC", "4")].iter().enumerate() {
        q.push(qtc_row(7 + n as i64, 10, "DL1ABC", "1/3", &(n + 1).to_string(), t, c, sn));
    }
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    assert!(e.results[4].dupe);
    assert!(e.results[5].invalid.as_deref().unwrap().contains("Europe"));
    assert_eq!(e.results[6].mult, "QTC 1/3");
    // 4 contacts and 3 QTCs make 7 points. Multipliers: Germany 20m 2, Germany 40m 3, England 80m 4 = 9.
    assert_eq!((e.score.qsos, e.score.qtcs), (4, 3));
    assert_eq!(e.score.groups[0].mults, 9);
    assert_eq!(e.score.total, 7.0 * 9.0);
    assert!(e.results[0].new_mult && !e.results[1].new_mult);
}

#[test]
fn wae_counts_african_italy_and_cabrillo_writes_qtc_lines() {
    let d = def("wae-ssb");
    let s = setup("wae-ssb", "VK2YI", "");
    let line = squeeze(&cabrillo::qtc_line("VK2YI", &qtc_row(1, 1, "DL1ABC", "1/10", "1", "0814", "S56B", "7")));
    assert!(line.ends_with("VK2YI DL1ABC 1/10 0814 S56B 7"), "{line}");
    let text = cabrillo::render(&d, &s, &[qtc_row(1, 1, "DL1ABC", "1/10", "1", "0814", "S56B", "7")], &run(&d, &s, &[]).score, "test");
    assert!(text.contains("QTC: "));
    // QTC rows stay out of the ADIF export.
    let adif = crate::export::adif::render(&d, &s, &[qtc_row(1, 1, "DL1ABC", "1/10", "1", "0814", "S56B", "7")], &Cty::parse(CTY), "test");
    assert!(!adif.contains("DL1ABC"));
}

#[test]
fn yudx_scores_by_country_and_counts_countries_and_counties_per_band() {
    let d = def("yudx");
    let s = setup("yudx", "VK3AAA", "");
    let mut n = 0;
    let mut mk = |call: &str, band: &str, mode: &str, county: &str| {
        n += 1;
        let mut x = qso(n, n, call, band, mode, "", county);
        if county.is_empty() {
            x.rcvd_nr = n.to_string();
        }
        x
    };
    let q = [
        mk("YT1AAA", "20m", "PH", "SBB"),   // a YU or YT station: 10, and the county SBB
        mk("YU2BBB", "20m", "PH", "ZAJ"),   // another county
        mk("YT3CCC", "20m", "CW", "SBB"),   // SBB on the same band: the multiplier counts whatever the mode, so no new one
        mk("DL1ABC", "20m", "PH", ""),      // another continent: 4, and Germany
        mk("ZL1ABC", "20m", "PH", ""),      // your continent, another country: 2
        mk("VK2XYZ", "20m", "PH", ""),      // your own country: 1
        mk("DL1ABC", "20m", "PH", ""),      // a repeat on the same band and mode
        mk("DL1ABC", "20m", "CW", ""),      // the same station on CW is allowed: 4, and Germany isn't new
        mk("YT4DDD", "40m", "PH", "SBB"),   // SBB on another band counts again
        mk("YT5EEE", "40m", "PH", "XYZ"),   // a county not in the list: flagged, and it still counts
        mk("YT6FFF", "40m", "PH", ""),      // no county sent
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [10.0, 10.0, 10.0, 4.0, 2.0, 1.0, 0.0, 4.0, 10.0, 10.0, 10.0]);
    assert!(e.results[6].dupe);
    assert!(e.results[9].warning.as_deref().unwrap().contains("XYZ"));
    assert!(e.results[10].warning.as_deref().unwrap().contains("county"));
    // The YU stations send a county and no serial, so they don't need one.
    assert!(e.results[0].warning.is_none());
    // 20m: SBB, ZAJ, Germany, New Zealand, Australia; 40m: SBB and XYZ.
    assert_eq!(e.score.groups[0].mults, 7);
    assert!(e.results[2].mult == "YU SBB" && !e.results[2].new_mult);
    assert_eq!(e.results[0].mult, "YU SBB");
    // A station outside Serbia must send a serial number.
    let e = run(&d, &s, &[qso(1, 1, "DL2ABC", "20m", "PH", "", "")]);
    assert!(e.results[0].warning.as_deref().unwrap().contains("serial"));
}

#[test]
fn yudx_cabrillo_sends_a_serial_and_gets_a_county() {
    let d = def("yudx");
    let mut x = qso(1, 1, "YT1AAA", "20m", "PH", "", "sbb");
    x.sent_nr = "7".into();
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &x));
    assert!(line.ends_with("VK3AAA 59 7 YT1AAA 59 SBB"), "{line}");
    let mut y = qso(2, 2, "DL1ABC", "20m", "PH", "", "");
    y.sent_nr = "8".into();
    y.rcvd_nr = "33".into();
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &y));
    assert!(line.ends_with("VK3AAA 59 8 DL1ABC 59 33"), "{line}");
}

#[test]
fn imports_a_yudx_county_from_n1mm() {
    let adi = "Contest Name: YUDX - 2025-09-27\n<EOH>\n <CALL:6>YT1AAA <QSO_DATE:8>20250927 <TIME_ON:6>130000 <BAND:3>20M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <SECTION:3>SBB <STX:1>1 <CONTEST_ID:4>YUDX <EOR>\n <CALL:6>DL1ABC <QSO_DATE:8>20250927 <TIME_ON:6>130100 <BAND:3>20M <STATION_CALLSIGN:5>VK2YI <MODE:3>SSB <RST_RCVD:2>59 <RST_SENT:2>59 <SRX:2>33 <STX:1>2 <CONTEST_ID:4>YUDX <EOR>\n";
    let (d, s, qsos, _) = import_adif(adi.as_bytes(), "VK2YI");
    assert_eq!(d.id, "yudx");
    assert_eq!(s.start, Utc.with_ymd_and_hms(2025, 9, 27, 12, 0, 0).unwrap());
    assert_eq!((qsos[0].rcvd_exch.as_str(), qsos[0].rcvd_nr.as_str()), ("SBB", ""));
    assert_eq!((qsos[1].rcvd_exch.as_str(), qsos[1].rcvd_nr.as_str()), ("", "33"));
}

#[test]
fn yudx_from_a_station_in_serbia() {
    let d = def("yudx");
    // A YT station in the SBB county.
    let s = setup("yudx", "YT1AAA", "SBB");
    let mut n = 0;
    let mut mk = |call: &str, band: &str, rcvd_exch: &str, rcvd_nr: &str| {
        n += 1;
        let mut x = qso(n, n, call, band, "PH", "SBB", rcvd_exch);
        x.rcvd_nr = rcvd_nr.into();
        x
    };
    let q = [
        mk("YU2BBB", "20m", "ZAJ", ""),   // another YU station: 1 point, and no county or country multiplier
        mk("DL1ABC", "20m", "", "12"),    // another country in Europe: 2, and Germany
        mk("DL2ABC", "20m", "", "13"),    // Germany again on this band: points only
        mk("JA1ABC", "20m", "", "14"),    // another continent: 4, and Japan
        mk("DL3ABC", "40m", "", "15"),    // Germany on a new band counts again
        mk("DL4ABC", "40m", "", ""),      // no serial number sent: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 2.0, 2.0, 4.0, 2.0, 2.0]);
    // Counties don't count for a station in Serbia: Germany and Japan on 20m, Germany on 40m.
    assert!(e.results[0].mult.is_empty());
    assert_eq!(e.score.groups[0].mults, 3);
    assert!(e.results[0].warning.is_none());
    assert!(e.results[5].warning.as_deref().unwrap().contains("serial"));
    // What it sends is its county, and it says so if that isn't set.
    let unset = setup("yudx", "YT1AAA", "");
    let e = run(&d, &unset, &[qso(1, 1, "DL1ABC", "20m", "PH", "", "")]);
    assert!(e.results[0].warning.as_deref().unwrap().contains("county isn't set"));
    // Cabrillo: its county, then a serial number from a station outside Serbia and a county from a YU one.
    let mut x = qso(1, 1, "DL1ABC", "20m", "PH", "SBB", "");
    x.rcvd_nr = "12".into();
    let line = squeeze(&cabrillo::qso_line(&d, "YT1AAA", &x));
    assert!(line.ends_with("YT1AAA 59 SBB DL1ABC 59 12"), "{line}");
    let line = squeeze(&cabrillo::qso_line(&d, "YT1AAA", &qso(2, 2, "YU2BBB", "20m", "PH", "SBB", "zaj")));
    assert!(line.ends_with("YT1AAA 59 SBB YU2BBB 59 ZAJ"), "{line}");
}

#[test]
fn pota_park_references() {
    use super::rules::{park_ref, park_refs};
    for (typed, want) in [("US-1234", "US-1234"), ("us1234", "US-1234"), ("VK-0123", "VK-0123"), ("K-10050", "K-10050"), ("9a 0001", "9A-0001"), (" ca-0005 ", "CA-0005")] {
        assert_eq!(park_ref(typed).as_deref(), Some(want), "{typed}");
    }
    for bad in ["", "1234", "US-12", "US-123456", "USA12-1234", "12-1234", "US_1234"] {
        assert_eq!(park_ref(bad), None, "{bad}");
    }
    assert_eq!(park_refs("us-1234, US5678").unwrap(), ["US-1234", "US-5678"]);
    assert_eq!(park_refs("US 1234").unwrap(), ["US-1234"]);
    assert_eq!(park_refs("").unwrap(), Vec::<String>::new());
    assert!(park_refs("US-1234, nope").is_none());
}

#[test]
fn pota_counts_each_station_once_per_band_mode_and_utc_day() {
    let d = def("pota");
    let s = setup("pota", "VK2YI", "VK-0123");
    let day = 24 * 60;
    let qsos = [
        qso(1, 10, "VK3AAA", "20m", "SSB", "VK-0123", ""),
        qso(2, 20, "VK3AAA", "20m", "FM", "VK-0123", ""),      // phone again on 20m: a dupe
        qso(3, 30, "VK3AAA", "20m", "CW", "VK-0123", ""),      // CW: counts
        qso(4, 40, "VK3AAA", "40m", "SSB", "VK-0123", ""),     // another band: counts
        qso(5, 50, "VK4BBB", "20m", "FT8", "VK-0123", ""),
        qso(6, 60, "VK4BBB", "20m", "FT4", "VK-0123", ""),     // data again: a dupe
        qso(7, day + 5, "VK3AAA", "20m", "SSB", "VK-0123", ""), // the next UTC day: counts
        qso(8, 70, "VK5CCC", "20m", "SSB", "VK-0123", "vk1234"), // park to park
        qso(9, 80, "VK6DDD", "20m", "SSB", "VK-0123", "nowhere"),
    ];
    let e: Evaluation = evaluate(&d, &s, &qsos, &Cty::default());
    let dupes: Vec<i64> = qsos.iter().zip(&e.results).filter(|(_, r)| r.dupe).map(|(q, _)| q.id).collect();
    assert_eq!(dupes, [2, 6]);
    assert_eq!((e.score.qsos, e.score.dupes), (7, 2));
    let next = e.results[1].next_ok.unwrap();
    assert_eq!(next, start() + Duration::days(1), "workable again from 00:00 UTC");
    assert!(e.results[7].warning.is_none());
    assert!(e.results[8].warning.as_deref().unwrap().contains("not a park reference"));
}

#[test]
fn pota_adif_has_the_parks() {
    let d = def("pota");
    let s = setup("pota", "VK2YI", "VK-0123,VK-0456");
    let mut one = qso(1, 10, "VK3AAA", "20m", "SSB", "VK-0123,VK-0456", "VK-1234");
    one.details.adif.clear();
    let hunter = qso(2, 20, "VK4BBB", "20m", "SSB", "VK-0123,VK-0456", "");
    let adi = crate::export::adif::render(&d, &s, &[one, hunter], &Cty::default(), "test");
    let records: Vec<&str> = adi.split("<EOR>").collect();
    for field in ["<MY_SIG:4>POTA", "<MY_SIG_INFO:7>VK-0123", "<MY_POTA_REF:15>VK-0123,VK-0456", "<SIG:4>POTA", "<SIG_INFO:7>VK-1234"] {
        assert!(records[0].contains(field), "{field} in {}", records[0]);
    }
    assert!(records[1].contains("<MY_SIG_INFO:7>VK-0123") && !records[1].contains("<SIG:"), "{}", records[1]);
    assert!(!adi.contains("CONTEST_ID"));
}

#[test]
fn pota_upload_files_one_per_park_and_utc_day_without_dupes() {
    let d = def("pota");
    let s = setup("pota", "VK2YI/P", "VK-0123,VK-0456");
    let day = 24 * 60;
    let both = "VK-0123,VK-0456";
    let qsos = [
        qso(1, 10, "VK3AAA", "20m", "SSB", both, ""),
        qso(2, 20, "VK3AAA", "20m", "SSB", both, ""), // a dupe: left out
        qso(3, 30, "VK4BBB", "40m", "CW", both, ""),
        qso(4, day + 10, "VK5CCC", "20m", "SSB", "VK-0123", ""), // the next day, from one park
    ];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let files = crate::export::pota::files(&d, &s, &qsos, &e.results, &Cty::default(), "test");
    let names: Vec<(&str, usize)> = files.iter().map(|f| (f.name.as_str(), f.contacts)).collect();
    assert_eq!(
        names,
        [("VK2YI_P@VK-0123-20261024.adi", 2), ("VK2YI_P@VK-0123-20261025.adi", 1), ("VK2YI_P@VK-0456-20261024.adi", 2)]
    );
    let second = &files[2];
    assert_eq!((second.park.as_str(), second.day.as_str()), ("VK-0456", "2026-10-24"));
    assert!(second.text.contains("<MY_SIG_INFO:7>VK-0456") && !second.text.contains("MY_POTA_REF") && !second.text.contains("VK-0123"));
    assert!(second.text.contains("<STATION_CALLSIGN:7>VK2YI/P"));
}

#[test]
fn wwff_references_and_upload_files_beside_pota() {
    use super::rules::is_wwff;
    assert!(is_wwff("VKFF-0123") && is_wwff("KFF-1234") && is_wwff("ONFF-0001"));
    assert!(!is_wwff("VK-0123") && !is_wwff("US-1234") && !is_wwff("K-1234"));

    let d = def("pota");
    let s = setup("pota", "VK2YI/P", "VK-0123,VKFF-0123");
    let mine = "VK-0123,VKFF-0123";
    let day = 24 * 60;
    let qsos = [
        qso(1, 10, "VK3AAA", "20m", "SSB", mine, "VK-0456,VKFF-0456"), // park to park, both programs
        qso(2, 20, "VK4BBB", "40m", "CW", mine, ""),
        qso(3, day + 10, "VK5CCC", "20m", "SSB", mine, ""),
    ];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let files = crate::export::pota::files(&d, &s, &qsos, &e.results, &Cty::default(), "test");
    let names: Vec<(&str, &str, usize)> = files.iter().map(|f| (f.program, f.name.as_str(), f.contacts)).collect();
    assert_eq!(
        names,
        [
            ("POTA", "VK2YI_P@VK-0123-20261024.adi", 2),
            ("POTA", "VK2YI_P@VK-0123-20261025.adi", 1),
            ("WWFF", "VK2YI-P@VKFF-0123 20261024.adi", 3),
        ]
    );
    let pota = &files[0].text;
    assert!(pota.contains("<MY_SIG:4>POTA") && pota.contains("<SIG_INFO:7>VK-0456") && !pota.contains("VKFF-") && !pota.contains("WWFF_REF"), "{pota}");
    let wwff = &files[2].text;
    for field in ["<MY_SIG:4>WWFF", "<MY_SIG_INFO:9>VKFF-0123", "<MY_WWFF_REF:9>VKFF-0123", "<SIG:4>WWFF", "<SIG_INFO:9>VKFF-0456", "<WWFF_REF:9>VKFF-0456"] {
        assert!(wwff.contains(field), "{field} in {wwff}");
    }
    assert!(!wwff.contains("VK-0123") && !wwff.contains("<MY_SIG:4>POTA") && !wwff.contains("POTA_REF"), "{wwff}");
    // The whole log's ADIF: POTA in MY_SIG, WWFF in its own fields.
    let all = crate::export::adif::render(&d, &s, &qsos[..1], &Cty::default(), "test");
    assert!(all.contains("<MY_SIG:4>POTA") && all.contains("<MY_WWFF_REF:9>VKFF-0123") && all.contains("<WWFF_REF:9>VKFF-0456"), "{all}");
}

#[test]
fn ausparks_references_beside_pota_and_wwff() {
    use super::rules::{is_ausparks, is_wwff, park_program, park_ref};
    assert!(is_ausparks("AUS-0133") && !is_ausparks("AU-0133") && !is_ausparks("VKFF-0133"));
    assert_eq!(park_ref("aus 0133").as_deref(), Some("AUS-0133"));
    assert_eq!([park_program("AUS-0133"), park_program("VKFF-0123"), park_program("VK-0123")], ["AUSPARKS", "WWFF", "POTA"]);
    assert!(!is_wwff("AUS-0133"));

    // A three-fer: POTA and WWFF files as before, none for AUSParks yet; its reference never in POTA's fields.
    let d = def("pota");
    let mine = "VK-0123,VKFF-0123,AUS-0133";
    let s = setup("pota", "VK2YI/P", mine);
    let qsos = [qso(1, 10, "VK3AAA", "20m", "SSB", mine, "AUS-0456")];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let files = crate::export::pota::files(&d, &s, &qsos, &e.results, &Cty::default(), "test");
    assert_eq!(files.iter().map(|f| f.program).collect::<Vec<_>>(), ["POTA", "WWFF"]);
    assert!(files.iter().all(|f| !f.text.contains("AUS-")), "{}", files[0].text);
    // AUSParks alone: MY_SIG and SIG say AUSPARKS.
    let s = setup("pota", "VK2YI/P", "AUS-0133");
    let qsos = [qso(1, 10, "VK3AAA", "20m", "SSB", "AUS-0133", "AUS-0456")];
    let all = crate::export::adif::render(&d, &s, &qsos, &Cty::default(), "test");
    for field in ["<MY_SIG:8>AUSPARKS", "<MY_SIG_INFO:8>AUS-0133", "<SIG:8>AUSPARKS", "<SIG_INFO:8>AUS-0456"] {
        assert!(all.contains(field), "{field} in {all}");
    }
    assert!(!all.contains("<MY_SIG:4>POTA") && !all.contains("POTA_REF"), "{all}");
}

#[test]
fn siota_silos_beside_parks() {
    use super::rules::{is_siota, park_program, park_ref, park_refs};
    for (typed, want) in [("VK-YND2", "VK-YND2"), ("vkynd2", "VK-YND2"), ("vk ynd2", "VK-YND2"), ("VK-PNO5", "VK-PNO5")] {
        assert_eq!(park_ref(typed).as_deref(), Some(want), "{typed}");
    }
    // Not silos: a POTA park of VK's old numbering, a silo code without its state, or with two.
    assert_eq!(park_ref("VK-0123").as_deref(), Some("VK-0123"));
    assert!(!is_siota("VK-0123") && park_ref("VK-YND").is_none() && park_ref("VK-YND22").is_none());
    assert_eq!(park_program("VK-YND2"), "SIOTA");
    assert_eq!(park_refs("AU-1961, vkynd2").unwrap(), ["AU-1961", "VK-YND2"]);

    // A park and a silo: a file for each, the silo's with MY_SIG SIOTA and only the other station's silo.
    let d = def("pota");
    let mine = "AU-1961,VK-YND2";
    let s = setup("pota", "VK2YI/P", mine);
    let qsos = [qso(1, 10, "VK3AAA", "20m", "SSB", mine, "AU-0001,VK-PNO5")];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let files = crate::export::pota::files(&d, &s, &qsos, &e.results, &Cty::default(), "test");
    assert_eq!(files.iter().map(|f| f.program).collect::<Vec<_>>(), ["POTA", "SIOTA"]);
    let silo = &files[1];
    assert!(silo.name.starts_with("VK2YI-P@VK-YND2 "), "{}", silo.name);
    for field in ["<MY_SIG:5>SIOTA", "<MY_SIG_INFO:7>VK-YND2", "<SIG:5>SIOTA", "<SIG_INFO:7>VK-PNO5"] {
        assert!(silo.text.contains(field), "{field} in {}", silo.text);
    }
    assert!(!files[0].text.contains("VK-PNO5") && !files[0].text.contains("VK-YND2"), "{}", files[0].text);
}

#[test]
fn siota_silos_from_parksnpeaks() {
    // As ParksnPeaks lists them (asset_type=silo); a WWFF park in the same form isn't a silo.
    let text = r#"[{"id":48160,"asset_type":"silo","code":"VK-YND2","name":"Yenda 2","location":"POINT (146.20115 -34.250321)","is_active":true,"region":"VK2-RI"},
        {"id":1,"asset_type":"silo","code":"VK-OLD3","name":"Gone","location":"POINT (145 -36)","is_active":false,"region":"VK3-VU"},
        {"id":2,"asset_type":"wwff park","code":"VKFF-0195","name":"Georges River","location":"POINT (151 -34)","is_active":true}]"#;
    let list = crate::parks::parse_siota_list(text);
    assert_eq!(list.len(), 1);
    let silo = &list["VK-YND2"];
    assert_eq!((silo.name.as_str(), silo.program.as_str(), silo.location.as_str()), ("Yenda 2", "SIOTA", "VK2-RI"));
    assert_eq!((silo.latitude, silo.longitude), (Some(-34.250321), Some(146.20115)));
}

#[test]
fn the_built_in_ausparks_list() {
    let list = crate::parks::parse_ausparks_list(include_str!("../../data/ausparks.csv"));
    assert!(list.len() > 9000, "{}", list.len());
    let p = &list["AUS-0133"];
    assert_eq!((p.name.as_str(), p.location.as_str(), p.kind.as_str(), p.program.as_str()), ("Aranda Bushland Nature Reserve", "ACT", "Nature Reserve", "AUSPARKS"));
    assert_eq!(p.grid, "QF44mr");
}

#[test]
fn alara_scores_by_what_the_other_station_is() {
    let d = def("alara");
    let with_nr = |id: i64, minute: i64, call: &str, band: &str, mode: &str, exch: &str| {
        let mut q = qso(id, minute, call, band, mode, "", exch);
        q.rcvd_nr = "1".into();
        q
    };
    // A YL: 5 for a member, 4 for a YL, 3 for an OM; CW double.
    let yl = setup("alara", "VK2ABC", "SUE YL");
    let q = [
        with_nr(1, 1, "VK3AAA", "40m", "PH", "JENNY ALARA"),
        with_nr(2, 2, "VK4BBB", "40m", "PH", "YL ANN"),     // either order
        with_nr(3, 3, "VK5CCC", "40m", "PH", "BOB OM"),
        with_nr(4, 4, "VK6DDD", "40m", "CW", "MARY ALARA"),
        with_nr(5, 30, "VK3AAA", "40m", "PH", "JENNY ALARA"), // within the hour: a dupe
        with_nr(6, 70, "VK3AAA", "40m", "PH", "JENNY ALARA"), // after more than an hour: counts again
        with_nr(7, 71, "VK7EEE", "40m", "PH", "KATE"),        // no ALARA, YL or OM: a warning
    ];
    let e = run(&d, &yl, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [5.0, 4.0, 3.0, 10.0, 0.0, 5.0, 0.0]);
    assert!(e.results[4].dupe && !e.results[5].dupe);
    assert!(e.results[6].warning.as_deref().unwrap().contains("ALARA, YL or OM"));
    assert_eq!(e.score.total, 27.0, "no multipliers: the points");
    // An OM works YLs only: another OM scores nothing.
    let om = setup("alara", "VK2XYZ", "BOB OM");
    let e = run(&d, &om, &[with_nr(1, 1, "VK3AAA", "40m", "PH", "JENNY ALARA"), with_nr(2, 2, "VK5CCC", "40m", "PH", "TOM OM")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [5.0, 0.0]);
    assert!(e.results[1].warning.as_deref().unwrap().contains("OMs work YLs only"));
}

#[test]
fn naqp_counts_states_provinces_and_north_american_countries_on_each_band() {
    let d = def("naqp-cw");
    let s = setup("naqp-cw", "W1AW", "HIRAM CT");
    let q = [
        qso(1, 1, "K1ABC", "20m", "CW", "", "TREY CA"),   // a state: 1 point, CA
        qso(2, 2, "VE3ABC", "20m", "CW", "", "BOB ON"),   // a province: ON
        qso(3, 3, "XE1ABC", "20m", "CW", "", "JUAN XE"),  // another North American country: Mexico
        qso(4, 4, "KH6ABC", "20m", "CW", "", "LLOYD HI"), // Hawaii is a state here
        qso(5, 5, "DL1ABC", "20m", "CW", "", "HANS"),     // outside North America: a point, not a multiplier
        qso(6, 6, "K2ABC", "40m", "CW", "", "TREY CA"),   // CA again, on another band
        qso(7, 7, "K3ABC", "20m", "CW", "", "AL"),        // a name only from a W station: a warning
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    assert!(e.results[4].mult.is_empty() && e.results[4].invalid.is_none());
    assert!(e.results[6].warning.as_deref().unwrap().contains("state or province"), "{:?}", e.results[6].warning);
    // 20 m: CA, ON, Mexico, HI; 40 m: CA.
    assert_eq!(e.score.groups[0].mults, 5);
    // Outside North America, only North American stations count; Hawaii counts as North America.
    let dx = setup("naqp-cw", "VK2YI", "TREY");
    let e = run(&d, &dx, &[qso(1, 1, "JA1ABC", "20m", "CW", "", "TARO"), qso(2, 2, "KH6ABC", "20m", "CW", "", "LLOYD HI")]);
    assert!(e.results[0].invalid.as_deref().unwrap().contains("North America"));
    assert!(e.results[1].invalid.is_none());
    // Cabrillo: the name and location, and DX for a name alone.
    let line = squeeze(&cabrillo::qso_line(&d, "W1AW", &q[4]));
    assert!(line.ends_with("DL1ABC HANS DX"), "{line}");
}

#[test]
fn sac_scores_each_side_by_its_own_rules() {
    let d = def("sac-cw");
    let with_nr = |id: i64, minute: i64, call: &str, band: &str| {
        let mut q = qso(id, minute, call, band, "CW", "", "");
        q.rcvd_nr = "1".into();
        q
    };
    // A Scandinavian station: 2 for Europe, 3 outside it, DXCC countries on each band; Scandinavia scores nothing.
    let oz = setup("sac-cw", "OZ1ABC", "");
    let e = run(&d, &oz, &[with_nr(1, 1, "DL1ABC", "20m"), with_nr(2, 2, "W1AW", "20m"), with_nr(3, 3, "SM5ABC", "20m"), with_nr(4, 4, "DL2XYZ", "40m")]);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 3.0, 0.0, 2.0]);
    assert!(e.results[2].invalid.as_deref().unwrap().contains("Scandinavian"), "{:?}", e.results[2].invalid);
    assert_eq!(e.score.groups[0].mults, 3, "Germany and the USA on 20 m, Germany on 40 m");
    // From outside Europe: 3 on 80 and 40 m, 1 higher up; Scandinavian call areas, by the first digit, on each band.
    let vk = setup("sac-cw", "VK2YI", "");
    let q = [
        with_nr(1, 1, "OZ1ABC", "20m"),
        with_nr(2, 2, "SM5ABC", "40m"),
        with_nr(3, 3, "OZ150A", "20m"),   // OZ1 again on 20 m
        with_nr(4, 4, "LA/G3XYZ", "20m"), // no digit: LA0
        with_nr(5, 5, "SK5XYZ", "40m"),   // SK5 is SM5 again on 40 m
        with_nr(6, 6, "DL1ABC", "20m"),   // not Scandinavian: doesn't count
    ];
    let e = run(&d, &vk, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 3.0, 1.0, 1.0, 3.0, 0.0]);
    assert_eq!(e.results[3].mult, "Norway 0");
    assert!(!e.results[2].new_mult && !e.results[4].new_mult);
    assert_eq!(e.score.groups[0].mults, 3, "Denmark 1 and Norway 0 on 20 m, Sweden 5 on 40 m");
    // From Europe: 1 point on any band.
    let dl = setup("sac-cw", "DL1ABC", "");
    assert_eq!(run(&d, &dl, &[with_nr(1, 1, "SM5ABC", "40m")]).results[0].points, 1.0);
}

#[test]
fn ft_challenge_scores_as_ww_digi_on_80_to_10() {
    let d = def("ft-challenge");
    let s = setup("ft-challenge", "VK2YI", "");
    let grid = |id, minute, call: &str, band: &str, rcvd: &str| {
        let mut q = qso(id, minute, call, band, "DG", "", "");
        q.sent_locator = "QF56od".into();
        q.rcvd_locator = rcvd.into();
        q
    };
    let q = [
        grid(1, 1, "JA1ABC", "20m", "PM95"),  // about 7800 km: 3 points, field PM
        grid(2, 2, "JA1ABC", "40m", "PM95"),  // another band: PM again
        grid(3, 3, "JA1ABC", "20m", "PM95"),  // the same band: a dupe
        grid(4, 4, "W1AW", "160m", "FN31"),   // no 160 m in this one
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 3.0, 0.0, 0.0]);
    assert!(e.results[2].dupe);
    assert!(e.results[3].invalid.as_deref().unwrap().contains("not a contest band"));
    assert_eq!(e.score.groups[0].mults, 2);
    assert_eq!(d.cabrillo_name, "FT-CHALLENGE");
}

#[test]
fn ww_digi_scores_distance_and_grid_fields() {
    let d = def("ww-digi");
    let s = setup("ww-digi", "VK2YI", "");
    let grid = |id, minute, call: &str, band: &str, rcvd: &str| {
        let mut q = qso(id, minute, call, band, "DG", "", "");
        // Your own locator in full: the contest uses its grid square, QF56.
        q.sent_locator = "QF56od".into();
        q.rcvd_locator = rcvd.into();
        q
    };
    let q = [
        grid(1, 1, "VK3ABC", "20m", "QF22"), // Melbourne, about 700 km: 1 point
        grid(2, 2, "JA1ABC", "20m", "PM95"), // Tokyo, about 7800 km: 3 points
        grid(3, 3, "W1AW", "20m", "FN31"),   // New England, about 16,000 km: 6 points
        grid(4, 4, "JA2XYZ", "20m", "PM84"), // another square in field PM: no new multiplier
        grid(5, 5, "JA1ABC", "40m", "PM95"), // another band: not a dupe, and PM again on 40 m
        grid(6, 6, "JA1ABC", "20m", "PM95"), // FT4 or FT8, the same band: a dupe
    ];
    let e = run(&d, &s, &q);
    let expect = |rcvd: &str| 1.0 + (crate::geo::distance_km("QF56", rcvd).unwrap() / 3000.0).floor();
    assert_eq!(expect("QF22"), 1.0);
    assert_eq!(expect("PM95"), 3.0);
    assert_eq!(expect("FN31"), 6.0);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [1.0, 3.0, 6.0, expect("PM84"), 3.0, 0.0]);
    assert!(e.results.iter().take(5).all(|r| r.invalid.is_none()), "a 4-character grid square is enough");
    assert!(e.results[5].dupe);
    assert!(e.results[1].new_mult && !e.results[3].new_mult && e.results[4].new_mult);
    // 20 m: QF, PM and FN; 40 m: PM. Four in all.
    assert_eq!(e.score.groups[0].mults, 4);
    assert_eq!(e.score.total, (1.0 + 3.0 + 6.0 + expect("PM84") + 3.0) * 4.0);
    // The Cabrillo line has the grid squares, 4 characters each.
    let line = squeeze(&cabrillo::qso_line(&d, "VK2YI", &q[1]));
    assert!(line.ends_with("VK2YI QF56 JA1ABC PM95"), "{line}");
}

/// A contact with a received exchange and a sent one, as most of the new contests have them.
fn with(mut q: Qso, rcvd_nr: &str, sent_loc: &str, rcvd_loc: &str) -> Qso {
    q.rcvd_nr = rcvd_nr.into();
    q.sent_locator = sent_loc.into();
    q.rcvd_locator = rcvd_loc.into();
    q
}

#[test]
fn cqww_rtty_scores_zones_countries_and_states() {
    let d = def("cqww-rtty");
    let s = setup("cqww-rtty", "VK3AAA", "30");
    let q = [
        qso(1, 1, "JA1ABC", "20m", "RY", "30", "25"),    // another continent: 3
        qso(2, 2, "ZL1ABC", "20m", "RY", "30", "32"),    // same continent: 2
        qso(3, 3, "VK2XYZ", "20m", "RY", "30", "30"),    // own country: 1
        qso(4, 4, "W1AW", "20m", "RY", "30", "05 MA"),   // 3, and Massachusetts
        qso(5, 5, "K1ABC", "40m", "RY", "30", "05"),     // a W station without its state
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 2.0, 1.0, 3.0, 3.0]);
    assert!(e.results[3].mult.contains("Zone 5") && e.results[3].mult.contains("MA"), "{}", e.results[3].mult);
    assert!(e.results[4].warning.as_deref().is_some_and(|w| w.contains("state")));
    assert!(e.results[0].warning.is_none());
    // 20 m: zones 25, 32, 30, 5; Japan, NZ, Australia, USA; MA. 40 m: zone 5, USA.
    assert_eq!(e.score.groups[0].mults, 11);
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &q[3]));
    assert!(line.ends_with("VK3AAA 59 30 DX W1AW 59 05 MA"), "{line}");
}

#[test]
fn cqwpx_rtty_doubles_the_low_bands() {
    let d = def("cqwpx-rtty");
    let s = setup("cqwpx-rtty", "VK3AAA", "");
    let q = [qso(1, 1, "JA1ABC", "20m", "RY", "", ""), qso(2, 2, "JA1ABC", "40m", "RY", "", ""), qso(3, 3, "ZL1ABC", "80m", "RY", "", "")];
    let e = run(&d, &s, &[with(q[0].clone(), "1", "", ""), with(q[1].clone(), "2", "", ""), with(q[2].clone(), "3", "", "")]);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [3.0, 6.0, 4.0]);
    // JA1 once, ZL1: two prefixes.
    assert_eq!(e.score.total, 13.0 * 2.0);
}

#[test]
fn rtty_roundup_counts_states_and_countries_once() {
    let d = def("arrl-rtty");
    let s = setup("arrl-rtty", "VK3AAA", "");
    let q = [
        with(qso(1, 1, "W1AW", "20m", "RY", "", "CT"), "", "", ""),
        with(qso(2, 2, "W1AW", "40m", "RY", "", "CT"), "", "", ""), // CT again on another band: no new multiplier
        with(qso(3, 3, "VE3ABC", "20m", "RY", "", "ON"), "", "", ""),
        with(qso(4, 4, "JA1ABC", "20m", "RY", "", ""), "12", "", ""),
        with(qso(5, 5, "KH6ABC", "20m", "RY", "", ""), "7", "", ""),  // Hawaii is a country here
        with(qso(6, 6, "K1ABC", "20m", "RY", "", ""), "", "", ""),     // a W station that sent no state
        with(qso(7, 7, "VK2XYZ", "20m", "RY", "", ""), "", "", ""),    // a DX station that sent no serial
    ];
    let e = run(&d, &s, &q);
    assert!(e.results.iter().all(|r| r.invalid.is_none()), "anyone works anyone");
    assert!(e.results[0].new_mult && !e.results[1].new_mult);
    assert!(e.results[5].warning.as_deref().is_some_and(|w| w.contains("state or province")));
    assert!(e.results[6].warning.as_deref().is_some_and(|w| w.contains("serial")));
    // CT, ON, Japan, Hawaii and Australia; not the US or Canada.
    assert_eq!(e.score.groups[0].mults, 5);
    assert_eq!(e.score.total, 7.0 * 5.0);
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &q[3]));
    assert!(line.ends_with("JA1ABC 59 12"), "{line}");
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &q[0]));
    assert!(line.ends_with("W1AW 59 CT"), "{line}");
}

#[test]
fn arrl_digital_and_stew_perry_score_steps_of_distance() {
    let km = |a: &str, b: &str| crate::geo::distance_km(a, b).unwrap();
    let d = def("arrl-digi");
    let s = setup("arrl-digi", "VK3AAA", "");
    let q = [
        with(qso(1, 1, "VK2ABC", "20m", "DG", "", ""), "", "QF22le", "QF56"),
        with(qso(2, 2, "W1AW", "20m", "DG", "", ""), "", "QF22le", "FN31"),
        with(qso(3, 3, "VK3ABC", "40m", "DG", "", ""), "", "QF22le", "QF22"), // the same square: still 2
    ];
    let e = run(&d, &s, &q);
    let up = |k: f64| 1.0 + (k / 500.0).ceil().max(1.0);
    assert_eq!(e.results[0].points, up(km("QF22", "QF56")));
    assert_eq!(e.results[1].points, up(km("QF22", "FN31")));
    assert_eq!(e.results[2].points, 2.0);
    assert_eq!(e.score.total, e.results.iter().map(|r| r.points).sum::<f64>());

    let d = def("stew-perry");
    let mut s = setup("stew-perry", "VK3AAA", "");
    let q = [with(qso(1, 1, "W1AW", "160m", "CW", "", ""), "", "QF22", "FN31")];
    let down = 1.0 + (km("QF22", "FN31") / 500.0).floor();
    assert_eq!(run(&d, &s, &q).results[0].points, down);
    s.categories.insert("CATEGORY-POWER".into(), "LOW".into());
    assert_eq!(run(&d, &s, &q).score.total, (down * 1.5).ceil());
}

#[test]
fn arrl_160_scores_w_ve_and_dx() {
    let d = def("arrl-160");
    let w = setup("arrl-160", "W1AW", "CT");
    let q = [
        qso(1, 1, "K1ABC", "160m", "CW", "CT", "EMA"),   // W to W: 2
        qso(2, 2, "VE3ABC", "160m", "CW", "CT", "ONS"),  // 2
        qso(3, 3, "VK2ABC", "160m", "CW", "CT", ""),     // DX: 5, and Australia
        qso(4, 4, "KH6ABC", "160m", "CW", "CT", "PAC"),  // Hawaii is a W/VE station here: 2
    ];
    let e = run(&d, &w, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [2.0, 2.0, 5.0, 2.0]);
    // EMA, ONS, PAC and Australia.
    assert_eq!(e.score.groups[0].mults, 4);
    let vk = setup("arrl-160", "VK3AAA", "");
    let e = run(&d, &vk, &[qso(1, 1, "W1AW", "160m", "CW", "", "CT"), qso(2, 2, "ZL1ABC", "160m", "CW", "", "")]);
    assert_eq!(e.results[0].points, 5.0);
    assert!(e.results[1].invalid.is_some(), "two DX stations can't work each other");
    // A DX station counts sections only.
    assert_eq!(e.score.groups[0].mults, 1);
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &qso(1, 1, "W1AW", "160m", "CW", "", "CT")));
    assert!(line.ends_with("VK3AAA 59 W1AW 59 CT"), "{line}");
}

#[test]
fn rdxc_scores_russian_stations_ten_and_counts_oblasts() {
    let d = def("rdxc");
    let s = setup("rdxc", "VK3AAA", "");
    let q = [
        with(qso(1, 1, "UA9ABC", "20m", "CW", "", "NS"), "", "", ""), // Russia: 10, NS and Asiatic Russia
        with(qso(2, 2, "UA9ABC", "20m", "PH", "", "NS"), "", "", ""), // the other mode: not a dupe, no new multiplier
        with(qso(3, 3, "JA1ABC", "20m", "CW", "", ""), "5", "", ""),   // another continent: 5
        with(qso(4, 4, "ZL1ABC", "20m", "CW", "", ""), "9", "", ""),   // same continent: 3
        with(qso(5, 5, "UA9XYZ", "40m", "CW", "", "XX"), "", "", ""), // not an oblast
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [10.0, 10.0, 5.0, 3.0, 10.0]);
    assert!(!e.results[1].dupe && !e.results[1].new_mult);
    assert!(e.results[0].mult.contains("NS"), "{}", e.results[0].mult);
    assert!(e.results[4].warning.as_deref().is_some_and(|w| w.contains("oblast")));
    // A Russian station's own contacts.
    let ru = setup("rdxc", "UA9AAA", "NS");
    let e = run(&d, &ru, &[with(qso(1, 1, "UA9ABC", "20m", "CW", "NS", "OM"), "", "", ""), with(qso(2, 2, "DL1ABC", "20m", "CW", "NS", ""), "3", "", "")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [2.0, 5.0]);
}

#[test]
fn apsprint_needs_an_asia_pacific_station() {
    let d = def("apsprint");
    let dl = setup("apsprint", "DL1AAA", "");
    let e = run(
        &d,
        &dl,
        &[
            with(qso(1, 1, "JA1ABC", "20m", "CW", "", ""), "1", "", ""),
            with(qso(2, 2, "G3ABC", "20m", "CW", "", ""), "2", "", ""),
            with(qso(3, 3, "UA0ABC", "20m", "CW", "", ""), "3", "", ""), // UA0 is Asia-Pacific
            with(qso(4, 4, "R9ABC", "20m", "CW", "", ""), "4", "", ""),  // UA9 isn't
        ],
    );
    assert!(e.results[0].invalid.is_none() && e.results[2].invalid.is_none());
    assert!(e.results[1].invalid.is_some() && e.results[3].invalid.is_some());
    let vk = setup("apsprint", "VK3AAA", "");
    let e = run(&d, &vk, &[with(qso(1, 1, "G3ABC", "20m", "CW", "", ""), "1", "", ""), with(qso(2, 2, "G4XYZ", "40m", "CW", "", ""), "2", "", "")]);
    assert!(e.results.iter().all(|r| r.invalid.is_none()), "an Asia-Pacific station works anyone");
    // Two contacts times two prefixes.
    assert_eq!(e.score.total, 4.0);
}

#[test]
fn ross_hull_takes_the_best_seven_days() {
    let d = def("wia-rosshull");
    let s = setup("wia-rosshull", "VK3AAA", "");
    // 1 point per 100 km or part of it (so 50 km is 1, 150 km is 2), times 3 on 2 m.
    let km = crate::geo::distance_km("QF22le", "QF22pe").unwrap();
    let per = (1.0 + (km / 100.0).floor()) * 3.0;
    let mut q = Vec::new();
    for day in 0..9 {
        // One contact a day for nine days, and on the first day a second one in another mode.
        q.push(with(qso(day * 10, day * 1440, "VK3ABC", "2m", "PH", "", ""), "1", "QF22le", "QF22pe"));
    }
    q.push(with(qso(99, 5, "VK3ABC", "2m", "CW", "", ""), "2", "QF22le", "QF22pe"));
    q.push(with(qso(98, 6, "VK3ABC", "2m", "PH", "", ""), "3", "QF22le", "QF22pe")); // same band, mode and day: a dupe
    let e = run(&d, &s, &q);
    assert!(e.results[10].dupe && !e.results[9].dupe);
    assert_eq!(e.results[0].points, per);
    // The first day has two contacts; the best seven days are it and six more.
    assert_eq!(e.score.total, (per * 8.0).ceil());
}

#[test]
fn commonwealth_scores_continents_and_call_area_bonuses() {
    let d = def("rsgb-commonwealth");
    let s = setup("rsgb-commonwealth", "VK3AAA", "");
    let c = |id, call: &str, x: &str| with(qso(id, id, call, "20m", "CW", "", x), &id.to_string(), "", "");
    let q = [
        c(1, "VK2ABC", ""),  // own continent 5, and the first with VK2: +20
        c(2, "VK2XYZ", ""),  // second: +20
        c(3, "VK2QQQ", ""),  // third: +20
        c(4, "VK2RRR", ""),  // fourth: no bonus
        c(5, "VK3ABC", ""),  // own call area: nothing
        c(6, "G3ABC", ""),   // another continent 10, +20
        c(7, "VE3ABC", ""),  // 10, +20
        c(8, "JA1ABC", ""),  // not in the Commonwealth
        c(9, "ZL1ABC", "HQ"),   // an HQ station: a call area of its own, 5 + 20
        c(10, "VK3HQ", "HQ"),   // an HQ station in your own call area still scores
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    assert_eq!(points, [25.0, 25.0, 25.0, 5.0, 0.0, 30.0, 30.0, 0.0, 25.0, 25.0]);
    assert!(e.results[7].invalid.is_some());
    assert!(e.results[0].new_mult && !e.results[1].new_mult);
    assert_eq!(e.score.total, points.iter().sum::<f64>());
    // Between the UK's call areas: nothing, unless it's an HQ station.
    let g = setup("rsgb-commonwealth", "G3AAA", "");
    let e = run(&d, &g, &[c(1, "GM3ABC", ""), c(2, "GM4HQ", "HQ")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [0.0, 25.0]);
    let line = squeeze(&cabrillo::qso_line(&d, "VK3AAA", &q[8]));
    assert!(line.ends_with("VK3AAA 59 9 -- ZL1ABC 59 9 HQ"), "{line}");
}

#[test]
fn wag_counts_districts_and_scores_german_stations() {
    let d = def("wag");
    let vk = setup("wag", "VK3AAA", "");
    let q = [
        qso(1, 1, "DL1ABC", "20m", "CW", "", "H08"),
        qso(2, 2, "DL2ABC", "20m", "CW", "", "H12"), // district H again: no new multiplier
        qso(3, 3, "DL3ABC", "20m", "PH", "", "H12"), // the other mode: H again, new
        qso(4, 4, "DL4ABC", "20m", "CW", "", "NM"),  // a non-member: no multiplier
        with(qso(5, 5, "JA1ABC", "20m", "CW", "", ""), "5", "", ""), // two non-German stations
    ];
    let e = run(&d, &vk, &q);
    assert_eq!(e.results.iter().take(4).map(|r| r.points).collect::<Vec<_>>(), [3.0, 3.0, 3.0, 3.0]);
    assert!(e.results[4].invalid.is_some());
    assert!(e.results[0].new_mult && !e.results[1].new_mult && e.results[2].new_mult && !e.results[3].new_mult);
    assert_eq!(e.score.groups[0].mults, 2);
    let dl = setup("wag", "DL1AAA", "H08");
    let e = run(&d, &dl, &[qso(1, 1, "DL2ABC", "20m", "CW", "H08", "C10"), with(qso(2, 2, "F5ABC", "20m", "CW", "H08", ""), "1", "", ""), with(qso(3, 3, "JA1ABC", "20m", "CW", "H08", ""), "1", "", "")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [1.0, 3.0, 5.0]);
    // Germany, France and Japan.
    assert_eq!(e.score.groups[0].mults, 3);
}

#[test]
fn sp_dx_scores_poland_and_provinces() {
    let d = def("spdx");
    let vk = setup("spdx", "VK3AAA", "");
    let e = run(&d, &vk, &[qso(1, 1, "SP1ABC", "20m", "CW", "", "B"), qso(2, 2, "SQ9ABC", "20m", "PH", "", "B"), with(qso(3, 3, "JA1ABC", "20m", "CW", "", ""), "1", "", "")]);
    assert_eq!(e.results[0].points, 3.0);
    assert!(!e.results[1].dupe && !e.results[1].new_mult, "province B once per band, whatever the mode");
    assert!(e.results[2].invalid.is_some());
    let sp = setup("spdx", "SP1AAA", "B");
    let e = run(&d, &sp, &[with(qso(1, 1, "G3ABC", "20m", "CW", "B", ""), "1", "", ""), with(qso(2, 2, "JA1ABC", "20m", "CW", "B", ""), "1", "", ""), qso(3, 3, "SP2ABC", "20m", "CW", "B", "C")]);
    assert_eq!(e.results[0].points, 1.0);
    assert_eq!(e.results[1].points, 3.0);
    assert!(e.results[2].invalid.is_some(), "Polish stations don't score each other");
}

#[test]
fn king_of_spain_scores_by_home_and_away() {
    let d = def("ea-majestad-cw");
    let vk = setup("ea-majestad-cw", "VK3AAA", "");
    let e = run(&d, &vk, &[qso(1, 1, "EA3ABC", "20m", "CW", "", "B"), with(qso(2, 2, "G3ABC", "20m", "CW", "", ""), "1", "", ""), qso(3, 3, "EF0F", "20m", "CW", "", "SMR")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [3.0, 1.0, 3.0]);
    // B, SMR, Spain and England.
    assert_eq!(e.score.groups[0].mults, 4);
    let ea = setup("ea-majestad-cw", "EA4AAA", "M");
    let e = run(&d, &ea, &[qso(1, 1, "EA3ABC", "20m", "CW", "M", "B"), with(qso(2, 2, "G3ABC", "20m", "CW", "M", ""), "1", "", "")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [2.0, 1.0]);
    assert!(run(&d, &vk, &[qso(1, 1, "EA3ABC", "20m", "CW", "", "XQ")]).results[0].warning.is_some());
}

#[test]
fn uba_scores_belgium_the_eu_and_the_rest() {
    let d = def("uba-dx-cw");
    let vk = setup("uba-dx-cw", "VK3AAA", "");
    let q = [
        with(qso(1, 1, "ON4ABC", "20m", "CW", "", "ACC"), "12", "", ""), // Belgium: 10; ACC and ON4
        with(qso(2, 2, "F5ABC", "20m", "CW", "", ""), "3", "", ""),       // EU: 3, and France
        with(qso(3, 3, "JA1ABC", "20m", "CW", "", ""), "4", "", ""),      // the rest: 1
        with(qso(4, 4, "R9ABC", "20m", "CW", "", ""), "5", "", ""),       // Russia: nothing
        with(qso(5, 5, "EW1ABC", "20m", "CW", "", ""), "6", "", ""),      // Belarus: nothing
        with(qso(6, 6, "OO6ABC", "20m", "CW", "", "XXX"), "7", "", ""),   // a non-member: 10, the prefix but not XXX
    ];
    let e = run(&d, &vk, &q);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [10.0, 3.0, 1.0, 0.0, 0.0, 10.0]);
    // ACC, ON4, France, OO6.
    assert_eq!(e.score.groups[0].mults, 4);
    let on = setup("uba-dx-cw", "ON4AAA", "ACC");
    let e = run(&d, &on, &[with(qso(1, 1, "ON5ABC", "20m", "CW", "ACC", "LGE"), "1", "", ""), with(qso(2, 2, "F5ABC", "20m", "CW", "ACC", ""), "1", "", ""), with(qso(3, 3, "JA1ABC", "20m", "CW", "ACC", ""), "1", "", "")]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [1.0, 2.0, 3.0]);
    // A Belgian station sends its serial number as well as its section.
    let mut sent = with(qso(1, 1, "F5ABC", "20m", "CW", "ACC", ""), "9", "", "");
    sent.sent_nr = "17".into();
    let line = squeeze(&cabrillo::qso_line(&d, "ON4AAA", &sent));
    assert!(line.contains("ON4AAA 59 17 ACC F5ABC 59 9"), "{line}");
}

#[test]
fn pacc_counts_provinces_and_call_areas() {
    let d = def("pacc");
    let vk = setup("pacc", "VK3AAA", "");
    let e = run(&d, &vk, &[qso(1, 1, "PA3ABC", "20m", "CW", "", "NH"), qso(2, 2, "PA3ABC", "20m", "PH", "", "NH"), with(qso(3, 3, "JA1ABC", "20m", "CW", "", ""), "1", "", "")]);
    assert_eq!(e.results[0].points, 1.0);
    assert!(!e.results[1].dupe && e.results[1].new_mult, "NH again in the other mode");
    assert!(e.results[2].invalid.is_some());
    let pa = setup("pacc", "PA3AAA", "NH");
    let e = run(
        &d,
        &pa,
        &[
            with(qso(1, 1, "K1ABC", "20m", "CW", "NH", ""), "1", "", ""),
            with(qso(2, 2, "W2ABC", "20m", "CW", "NH", ""), "1", "", ""),
            with(qso(3, 3, "K1XYZ", "20m", "CW", "NH", ""), "1", "", ""),
            with(qso(4, 4, "G3ABC", "20m", "CW", "NH", ""), "1", "", ""),
            qso(5, 5, "PA2ABC", "20m", "CW", "NH", "ZH"),
        ],
    );
    assert!(e.results[0].mult.contains("United States 1") && e.results[1].mult.contains("United States 2"), "{}", e.results[1].mult);
    assert!(!e.results[2].new_mult);
    // W1, W2, England and the Netherlands.
    assert_eq!(e.score.groups[0].mults, 4);
}

#[test]
fn sota_summit_references() {
    use super::rules::summit_ref;
    for (typed, want) in [
        ("W4C/CM-001", "W4C/CM-001"),
        ("w4c/cm001", "W4C/CM-001"),
        ("W4C/CM 001", "W4C/CM-001"),
        ("VK2/HU-093", "VK2/HU-093"),
        ("G/LD-001", "G/LD-001"),
        ("GW/NW-001", "GW/NW-001"),
        ("HB/BE-151", "HB/BE-151"),
        ("9A/DH-001", "9A/DH-001"),
        ("ZL1/WK-001", "ZL1/WK-001"),
        (" w7a/ap-001 ", "W7A/AP-001"),
    ] {
        assert_eq!(summit_ref(typed).as_deref(), Some(want), "{typed}");
    }
    for bad in ["", "W4C", "W4C-CM-001", "W4C/CM-01", "W4C/CM-0001", "W4C/C-001", "W4C/CMX-001", "12/CM-001", "W4CXY/CM-001", "US-1234", "W4C/CMé01", "W4C/Cé-001"] {
        assert_eq!(summit_ref(bad), None, "{bad}");
    }
}

#[test]
fn sota_counts_each_station_once_per_band_mode_and_utc_day() {
    let d = def("sota");
    let s = setup("sota", "KQ4WLR/P", "W4C/CM-001");
    let qsos = [
        qso(1, 10, "W4AAA", "20m", "SSB", "W4C/CM-001", ""),
        qso(2, 20, "W4AAA", "20m", "FM", "W4C/CM-001", ""), // phone again on 20m: a dupe
        qso(3, 30, "W4AAA", "40m", "CW", "W4C/CM-001", ""), // another band and mode: counts
        qso(4, 40, "K4BBB", "20m", "SSB", "W4C/CM-001", "w4g/ng001"), // summit to summit
        qso(5, 50, "N4CCC", "20m", "SSB", "W4C/CM-001", "nowhere"),
    ];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let dupes: Vec<i64> = qsos.iter().zip(&e.results).filter(|(_, r)| r.dupe).map(|(q, _)| q.id).collect();
    assert_eq!(dupes, [2]);
    assert_eq!((e.score.qsos, e.score.dupes), (4, 1));
    assert_eq!(e.results[1].next_ok.unwrap(), start() + Duration::days(1), "workable again from 00:00 UTC");
    assert!(e.results[3].warning.is_none());
    assert!(e.results[4].warning.as_deref().unwrap().contains("not a summit reference"));
}

#[test]
fn sota_adif_has_the_summits() {
    let d = def("sota");
    let s = setup("sota", "KQ4WLR/P", "W4C/CM-001");
    let mut s2s = qso(1, 10, "K4BBB", "20m", "SSB", "W4C/CM-001", "W4G/NG-001");
    s2s.details.adif.clear();
    let chaser = qso(2, 20, "W4AAA", "20m", "SSB", "W4C/CM-001", "");
    let adi = crate::export::adif::render(&d, &s, &[s2s, chaser], &Cty::default(), "test");
    let records: Vec<&str> = adi.split("<EOR>").collect();
    for field in ["<MY_SOTA_REF:10>W4C/CM-001", "<SOTA_REF:10>W4G/NG-001"] {
        assert!(records[0].contains(field), "{field} in {}", records[0]);
    }
    assert!(records[1].contains("<MY_SOTA_REF:10>W4C/CM-001") && !records[1].contains("<SOTA_REF:"), "{}", records[1]);
    assert!(!adi.contains("CONTEST_ID") && !adi.contains("MY_SIG") && !adi.contains("STX_STRING"));
}

#[test]
fn nine_a_dx_from_outside_9a() {
    // VK2YI (Oceania, ITU 59), the clock from 0000 UTC: 0900 is daytime, 0030 the night bonus's.
    let d = def("9adx");
    let s = setup("9adx", "VK2YI", "59");
    let q = [
        qso(1, 900, "9A1AA", "20m", "CW", "59", "ZG"),
        qso(2, 30, "9A2BB", "80m", "CW", "59", "ST"),
        qso(3, 905, "JA1AAA", "40m", "CW", "59", "45"),
        qso(4, 910, "VK3AAA", "20m", "CW", "59", "59"),
        qso(5, 915, "VK3AAA", "40m", "CW", "59", "59"),
        qso(6, 920, "9A1AA", "20m", "PH", "59", "ZG"),
        qso(7, 925, "9A1AA", "20m", "CW", "59", "ZG"),
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    // 9A on 20 m 6; 9A on 80 m 10, +2 in the night; Japan on 40 m (another continent) 6; own country 1 on 20 m and
    // 2 on 40 m; 9A again on SSB, a new band-mode, 6; the CW repeat a dupe.
    assert_eq!(&points[..6], &[6.0, 12.0, 6.0, 1.0, 2.0, 6.0]);
    assert!(e.results[6].dupe);
    // Multipliers on 20 m CW from the first contact: the plate, 9A's ITU zone from the country file, and Croatia.
    assert_eq!(e.results[0].new_mults, 3);
    // The same three again on SSB: each band and mode counts.
    assert_eq!(e.results[5].new_mults, 3);
    // Japan's zone 45 as it was sent.
    assert!(e.mult_keys.iter().any(|k| k.contains("ITU 45")));
}

#[test]
fn nine_a_dx_from_9a() {
    let d = def("9adx");
    let s = setup("9adx", "9A1AA", "ZG");
    let q = [
        qso(1, 900, "9A2BB", "20m", "CW", "59", "ST"),
        qso(2, 905, "DL1ABC", "80m", "CW", "59", "28"),
        qso(3, 910, "DL1ABC", "20m", "CW", "59", "28"),
        qso(4, 915, "JA1AAA", "80m", "CW", "59", "45"),
        qso(5, 920, "JA1AAA", "40m", "CW", "59", "45"),
        qso(6, 925, "JA1AAA", "15m", "CW", "59", "45"),
        qso(7, 1380, "JA1AAA", "15m", "PH", "59", "45"),
    ];
    let e = run(&d, &s, &q);
    let points: Vec<f64> = e.results.iter().map(|r| r.points).collect();
    // Another 9A 1; Europe 4 on 80 m and 2 on 20 m; outside Europe 10 on 80 m, 8 on 40 m, 6 on 15 m; and 2300 UTC is
    // the night bonus's: 6 + 2.
    assert_eq!(points, [1.0, 4.0, 2.0, 10.0, 8.0, 6.0, 8.0]);
}

#[test]
fn nine_a_dx_exchange_checks() {
    let d = def("9adx");
    let s = setup("9adx", "VK2YI", "59");
    let q = [
        qso(1, 900, "9A1AA", "20m", "CW", "59", "XX"),
        qso(2, 905, "JA1AAA", "20m", "CW", "59", "95"),
        qso(3, 910, "JA2AAA", "20m", "CW", "59", "ZG"),
        qso(4, 915, "9A2BB", "20m", "CW", "59", "zd"),
    ];
    let e = run(&d, &s, &q);
    let w = |i: usize| e.results[i].warning.clone().unwrap_or_default();
    assert!(w(0).contains("is not a county"), "{}", w(0));
    assert!(w(1).contains("ITU zone"), "{}", w(1));
    assert!(w(2).contains("ITU zone"), "{}", w(2));
    assert!(e.results[3].warning.is_none(), "{:?}", e.results[3].warning);
}

#[test]
fn nine_a_dx_cabrillo_lines() {
    // A DX station sends its ITU zone, a 9A station its plate.
    let mut dx = qso(1, 900, "9A1AA", "20m", "CW", "59", "zg");
    dx.sent_rst = "599".into();
    dx.rcvd_rst = "599".into();
    dx.sent_exch = "59".into();
    assert_eq!(squeeze(&cabrillo::qso_line(&def("9adx"), "VK2YI", &dx)), "QSO: 14000 CW 2026-10-24 1500 VK2YI 599 59 9A1AA 599 ZG");
}

#[test]
fn k1usn_sst() {
    let d = def("k1usn-sst");
    let s = setup("k1usn-sst", "VK2YI", "TOM DX");
    let q = [
        qso(1, 1, "W1ABC", "20m", "CW", "", "BOB MA"),
        qso(2, 2, "VE3ABC", "20m", "CW", "", "SAM ON"),
        qso(3, 3, "DL1ABC", "20m", "CW", "", "JOE DX"),
        qso(4, 4, "W1ABC", "40m", "CW", "", "BOB MA"),
        qso(5, 5, "W1ABC", "40m", "CW", "", "BOB MA"),
        qso(6, 6, "W2ABC", "40m", "CW", "", "AL"),
    ];
    let e = run(&d, &s, &q);
    // 1 point each; MA, ON and Germany are multipliers once each (no country for the USA or Canada); W1ABC again on
    // another band is a point, not a multiplier; the dupe and the station with no state count nothing more.
    assert_eq!(e.results.iter().map(|r| r.new_mults).collect::<Vec<_>>(), [1, 1, 1, 0, 0, 0]);
    assert!(e.results[4].dupe);
    assert!(e.results[5].warning.as_deref().unwrap_or("").contains("state"));
}

#[test]
fn icwc_mst() {
    let d = def("icwc-mst");
    let s = setup("icwc-mst", "VK2YI", "TOM");
    let mut q = [qso(1, 1, "W1ABC", "20m", "CW", "", "BOB"), qso(2, 2, "W1ABC", "40m", "CW", "", "BOB"), qso(3, 3, "DL1ABC", "40m", "CW", "", "")];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    let e = run(&d, &s, &q);
    assert_eq!(e.results.iter().map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(1.0, 1), (1.0, 0), (1.0, 1)]);
    assert!(e.results[2].warning.as_deref().unwrap_or("").contains("name"));
}

#[test]
fn nccc_sprint() {
    let d = def("nccc-sprint");
    let s = setup("nccc-sprint", "VK2YI", "TOM DX");
    let mut q = [qso(1, 1, "W1ABC", "20m", "CW", "", "BOB MA"), qso(2, 2, "DL1ABC", "20m", "CW", "", "JOE DX")];
    q[0].rcvd_nr = "1".into();
    q[1].rcvd_nr = "2".into();
    let e = run(&d, &s, &q);
    assert_eq!((e.results[0].points, e.results[0].new_mults), (1.0, 1));
    // Outside North America, only North America.
    assert!(e.results[1].invalid.is_some());
}

#[test]
fn ha_dx() {
    let d = def("hadx");
    let s = setup("hadx", "VK2YI", "");
    let mut q = [
        qso(1, 1, "HA1ABC", "20m", "CW", "", "BP"),
        qso(2, 2, "DL1ABC", "20m", "CW", "", ""),
        qso(3, 3, "VK3ABC", "20m", "CW", "", ""),
        qso(4, 4, "HA1ABC", "20m", "PH", "", "BP"),
    ];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    let e = run(&d, &s, &q);
    // A Hungarian station 10 (its county a multiplier, Hungary not), another continent 5, your own country 2; the same
    // station on SSB is points again, but its county counted on 20 m already.
    assert_eq!(e.results.iter().map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(10.0, 1), (5.0, 1), (2.0, 1), (10.0, 0)]);
}

#[test]
fn eu_dx() {
    let d = def("eudx");
    // From outside the EU: an EU station 10, with its region and country; another continent 5; your own country 2.
    let e = run(&d, &setup("eudx", "VK2YI", "59"), &[
        qso(1, 1, "DL1ABC", "20m", "CW", "", "DE01"),
        qso(2, 2, "JA1ABC", "20m", "CW", "", "45"),
        qso(3, 3, "VK3ABC", "20m", "CW", "", "59"),
    ]);
    assert_eq!(e.results.iter().map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(10.0, 2), (5.0, 1), (2.0, 1)]);
    // From the EU: another EU country 10, your own 2, Europe outside the EU 3, another continent 5.
    let e = run(&d, &setup("eudx", "DL1XYZ", "DE01"), &[
        qso(1, 1, "F1ABC", "20m", "CW", "", "FR08"),
        qso(2, 2, "DL2ABC", "20m", "CW", "", "DE02"),
        qso(3, 3, "G3ABC", "20m", "CW", "", "27"),
        qso(4, 4, "VK3ABC", "20m", "CW", "", "59"),
    ]);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [10.0, 2.0, 3.0, 5.0]);
    // A region that isn't one is flagged.
    let e = run(&d, &setup("eudx", "VK2YI", "59"), &[qso(1, 1, "DL1ABC", "20m", "CW", "", "XX99")]);
    assert!(e.results[0].warning.is_some());
}

#[test]
fn holyland() {
    let d = def("holyland");
    let mut q = [
        qso(1, 1, "4X1ABC", "20m", "CW", "", "F15RH"),
        qso(2, 2, "JA1ABC", "20m", "CW", "", ""),
        qso(3, 3, "VK3ABC", "20m", "CW", "", ""),
    ];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    // From outside Israel: an Israeli station 8 (its Area and Israel multipliers), another continent 4, own country 1.
    let e = run(&d, &setup("holyland", "VK2YI", ""), &q);
    assert_eq!(e.results.iter().map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(8.0, 2), (4.0, 1), (1.0, 1)]);
    // From Israel: DX 8, Asia 2, another Israeli station 1.
    let mut q = [qso(1, 1, "DL1ABC", "20m", "CW", "", ""), qso(2, 2, "JA1ABC", "20m", "CW", "", ""), qso(3, 3, "4X1XYZ", "20m", "CW", "", "E14TA")];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    let e = run(&d, &setup("holyland", "4X1ABC", "F15RH"), &q);
    assert_eq!(e.results.iter().map(|r| r.points).collect::<Vec<_>>(), [8.0, 2.0, 1.0]);
}

#[test]
fn lz_dx() {
    let d = def("lzdx");
    // From outside Bulgaria: a Bulgarian station 10 (its ITU zone from the country file, and its district), another
    // continent 3 (its zone).
    let e = run(&d, &setup("lzdx", "VK2YI", "59"), &[qso(1, 1, "LZ1ABC", "20m", "CW", "", "SO"), qso(2, 2, "JA1ABC", "20m", "CW", "", "45")]);
    assert_eq!(e.results.iter().map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(10.0, 2), (3.0, 1)]);
    // From Bulgaria: your continent 1, with the zone and the country.
    let e = run(&d, &setup("lzdx", "LZ1XYZ", "SO"), &[qso(1, 1, "DL1ABC", "20m", "CW", "", "28")]);
    assert_eq!((e.results[0].points, e.results[0].new_mults), (1.0, 2));
}

#[test]
fn wae_rtty() {
    let d = def("wae-rtty");
    let s = setup("wae-rtty", "VK2YI", "");
    let mut q = [
        qso(1, 1, "DL1ABC", "20m", "RY", "", ""),
        qso(2, 2, "VK3ABC", "20m", "RY", "", ""),
        qso(3, 3, "W1ABC", "20m", "RY", "", ""),
        qso(4, 4, "W2ABC", "20m", "RY", "", ""),
        qso(5, 5, "W1XYZ", "20m", "RY", "", ""),
    ];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    let e = run(&d, &s, &q);
    // Everyone works everyone; VK3, W1 and W2 are multipliers by call area, W1 once.
    assert!(e.results.iter().all(|r| r.invalid.is_none()));
    assert_eq!(e.results.iter().map(|r| r.new_mults).collect::<Vec<_>>(), [1, 1, 1, 1, 0]);
}

#[test]
fn ref_contest() {
    let d = def("ref-cw");
    let mut q = [
        qso(1, 1, "F1ABC", "20m", "CW", "", "75"),
        qso(2, 2, "F1XYZ", "20m", "CW", "", "75"),
        qso(3, 3, "DL1ABC", "20m", "CW", "", ""),
        qso(4, 4, "F1ABC", "40m", "CW", "", "75"),
        qso(5, 5, "F2ABC", "40m", "CW", "", "99"),
    ];
    for (i, x) in q.iter_mut().enumerate() {
        x.rcvd_nr = (i + 1).to_string();
    }
    let e = run(&d, &setup("ref-cw", "VK2YI", ""), &q);
    // A French station on another continent 3, its department a multiplier once per band; a German station can't be
    // worked from outside France; a department that isn't one is flagged.
    assert_eq!(e.results.iter().take(2).map(|r| (r.points, r.new_mults)).collect::<Vec<_>>(), [(3.0, 1), (3.0, 0)]);
    assert!(e.results[2].invalid.is_some());
    assert_eq!(e.results[3].new_mults, 1);
    assert!(e.results[4].warning.is_some());
}

#[test]
fn a_zlota_hut_has_its_own_upload_file_named_without_its_slash() {
    let d = def("pota");
    let mine = "NZ-0053,ZLH/BP-029";
    let s = setup("pota", "ZL2ABC/P", mine);
    let qsos = [qso(1, 10, "ZL1AAA", "40m", "SSB", mine, "")];
    let e = evaluate(&d, &s, &qsos, &Cty::default());
    let files = crate::export::pota::files(&d, &s, &qsos, &e.results, &Cty::default(), "test");
    assert_eq!(files.iter().map(|f| f.program).collect::<Vec<_>>(), ["POTA", "ZLOTA"]);
    let hut = &files[1];
    // A slash in a file name is a folder: the hut's goes to an underscore.
    assert!(hut.name.starts_with("ZL2ABC-P@ZLH_BP-029 ") && !hut.name.contains('/'), "{}", hut.name);
    for field in ["<MY_SIG:5>ZLOTA", "<MY_SIG_INFO:10>ZLH/BP-029"] {
        assert!(hut.text.contains(field), "{field} in {}", hut.text);
    }
}

#[test]
fn the_mult_trace_agrees_with_the_score() {
    let d = def("cqww-ssb");
    let s = setup("cqww-ssb", "VK3AAA", "30");
    let q = [
        qso(1, 1, "JA1ABC", "20m", "PH", "30", "25"),
        qso(2, 2, "JA2XYZ", "20m", "PH", "30", "25"), // Japan and zone 25 again: nothing new
        qso(3, 3, "DL1ABC", "20m", "PH", "30", "14"),
        qso(4, 4, "DL1ABC", "40m", "PH", "30", "14"), // per band: new on 40m
        qso(5, 5, "DL1ABC", "20m", "PH", "30", "14"), // a dupe: none
    ];
    let e = run(&d, &s, &q);
    let trace = crate::contest::engine::mult_trace(&d, &s, &q, &Cty::parse(CTY), &e.results);
    assert_eq!(trace.len(), 5);
    for (id, steps) in &trace {
        let r = &e.results[(*id - 1) as usize];
        // New in the trace exactly where the engine says new.
        let new = steps.iter().any(|st| st.value.is_some() && st.first.is_none());
        assert_eq!(new, r.new_mult, "contact {id}");
    }
    let second = &trace.iter().find(|(id, _)| *id == 2).unwrap().1;
    assert!(second.iter().all(|st| st.first == Some(1)), "{second:?}");
    assert!(second.iter().any(|st| st.kind == "CQ zone" && st.per == "per band"));
    assert!(trace.iter().find(|(id, _)| *id == 5).unwrap().1.is_empty());
}
