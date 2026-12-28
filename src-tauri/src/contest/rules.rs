//! The fixed exchanges of the big ARRL and CQ contests: the codes they use and how
//! a typed exchange is read.

/// ARRL Sweepstakes sections: 83 of them, counted once each in the whole contest.
pub const SS_SECTIONS: &[&str] = &[
    // New England
    "CT", "EMA", "ME", "NH", "RI", "VT", "WMA", // Hudson
    "ENY", "NLI", "NNJ", // Atlantic
    "DE", "EPA", "MDC", "NNY", "SNJ", "WNY", "WPA", // Roanoke
    "NC", "SC", "VA", "WV", // Southeastern
    "AL", "GA", "NFL", "SFL", "WCF", "PR", "VI", // Delta
    "AR", "LA", "MS", "TN", // Great Lakes
    "KY", "MI", "OH", // Central
    "IL", "IN", "WI", // Dakota
    "MN", "ND", "SD", // Midwest
    "IA", "KS", "MO", "NE", // West Gulf
    "NTX", "OK", "STX", "WTX", // Rocky Mountain
    "CO", "NM", "UT", "WY", // Southwestern
    "AZ", "LAX", "ORG", "SB", "SDG", // Pacific
    "EB", "NV", "PAC", "SCV", "SF", "SJV", "SV", // Northwestern
    "AK", "EWA", "ID", "MT", "OR", "WWA", // Canada
    "MAR", "NL", "QC", "ONE", "ONN", "ONS", "GH", "MB", "SK", "AB", "BC", "NT",
];

/// Stations outside the United States and Canada send this as their section. It is
/// a valid exchange but not a multiplier.
pub const SS_DX: &str = "DX";

/// Sweepstakes precedences: QRP, low power, high power, unlimited, multi-operator, school.
pub const SS_PRECEDENCES: &[char] = &['Q', 'A', 'B', 'U', 'M', 'S'];

/// The 48 contiguous states, DC and the Canadian provinces and territories for ARRL
/// DX, which DX stations count as multipliers. Maryland and DC are separate, and so
/// are Newfoundland ("NL", also typed "NF") and Labrador ("LB"). Alaska and Hawaii are
/// DX stations in this contest, so they send power and aren't listed.
pub const ARRL_STATES: &[&str] = &[
    "AL", "AZ", "AR", "CA", "CO", "CT", "DC", "DE", "FL", "GA", "ID", "IL", "IN", "IA", "KS", "KY", "LA", "ME", "MD",
    "MA", "MI", "MN", "MS", "MO", "MT", "NE", "NV", "NH", "NJ", "NM", "NY", "NC", "ND", "OH", "OK", "OR", "PA", "RI",
    "SC", "SD", "TN", "TX", "UT", "VT", "VA", "WA", "WV", "WI", "WY", // Canada
    "AB", "BC", "LB", "MB", "NB", "NL", "NS", "NT", "NU", "ON", "PE", "QC", "SK", "YT",
];

/// What was sent in a Sweepstakes exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsExchange {
    pub precedence: char,
    /// The two digits of the year first licensed.
    pub check: String,
    pub section: String,
}

/// Reads "A 72 CT" (any case, any spaces) as a precedence, check and section.
/// Sections are returned as typed in capitals, and may not be on the list.
pub fn parse_sweepstakes(s: &str) -> Option<SsExchange> {
    let parts: Vec<String> = s.split_whitespace().map(|p| p.to_ascii_uppercase()).collect();
    let [prec, check, section] = parts.as_slice() else {
        return None;
    };
    let precedence = prec.chars().next().filter(|c| prec.len() == 1 && SS_PRECEDENCES.contains(c))?;
    if check.len() != 2 || !check.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(SsExchange {
        precedence,
        check: check.clone(),
        section: section.clone(),
    })
}

/// Why a Sweepstakes exchange can't be used, in words.
pub fn sweepstakes_problem(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 3 {
        return Some("enter precedence, check and section, like A 72 CT".into());
    }
    let Some(x) = parse_sweepstakes(s) else {
        return Some(format!("{} is not a precedence (Q A B U M S) and a two-digit check", parts[..2].join(" ").to_ascii_uppercase()));
    };
    (!is_ss_section(&x.section)).then(|| format!("{} is not a Sweepstakes section", x.section))
}

pub fn is_ss_section(s: &str) -> bool {
    let s = s.to_ascii_uppercase();
    s == SS_DX || SS_SECTIONS.contains(&s.as_str())
}

/// The ARRL DX multiplier for a state or province, as typed.
pub fn arrl_state(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    let s = match s.as_str() {
        "NF" => "NL",
        "PEI" => "PE",
        "PQ" => "QC",
        other => other,
    };
    ARRL_STATES.contains(&s).then(|| s.to_string())
}

/// Power as sent in ARRL DX: watts, or "KW" for a kilowatt.
pub fn is_power(s: &str) -> bool {
    let s = s.trim().to_ascii_uppercase();
    !s.is_empty() && (s.chars().all(|c| c.is_ascii_digit()) || s == "KW")
}

/// A JIDX prefecture number, 1 to 50, as the two digits it's logged with ("07").
pub fn prefecture(s: &str) -> Option<String> {
    s.trim().parse::<u8>().ok().filter(|n| (1..=50).contains(n)).map(|n| format!("{n:02}"))
}

/// An All Asian DX age: one or two digits (YLs send 00).
pub fn age(s: &str) -> bool {
    let s = s.trim();
    (1..=2).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit())
}

/// A state, province or territory for the ARRL 10 Meter Contest: the 50 states and DC (Hawaii
/// and Alaska count as states), and the Canadian provinces and territories, with Newfoundland and
/// Labrador as one ("NL"). Mexican states are checked by `mexican_state`.
pub fn ten_state(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    let s = match s.as_str() {
        "LB" | "NF" => "NL",
        "PEI" => "PE",
        "PQ" => "QC",
        other => other,
    };
    (s == "AK" || s == "HI" || ARRL_STATES.contains(&s) && s != "LB").then(|| s.to_string())
}

/// A Mexican state abbreviation as a Mexican station sends it: letters only, two to four of them.
pub fn mexican_state(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    ((2..=4).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphabetic())).then_some(s)
}

/// What an IARU HF exchange holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IaruExchange {
    /// An ITU zone, 1 to 90.
    Zone(u8),
    /// A society (or official) abbreviation: "ARRL", "WIA", "R1".
    Society(String),
}

pub fn iaru(s: &str) -> Option<IaruExchange> {
    let s = s.trim().to_ascii_uppercase();
    if let Ok(z) = s.parse::<u8>() {
        return (1..=90).contains(&z).then_some(IaruExchange::Zone(z));
    }
    let ok = (2..=6).contains(&s.len())
        && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some(IaruExchange::Society(s))
}

/// An IOTA reference as "OC-001": a continent group (AF AN AS EU NA OC SA) and three digits, typed
/// with or without the hyphen. Returns it in the form with the hyphen.
pub fn iota_ref(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    let (group, number) = s.split_at_checked(2)?;
    let number = number.strip_prefix('-').unwrap_or(number);
    (["AF", "AN", "AS", "EU", "NA", "OC", "SA"].contains(&group)
        && number.len() == 3
        && number.chars().all(|c| c.is_ascii_digit()))
    .then(|| format!("{group}-{number}"))
}

/// A Parks on the Air reference in its usual form, US-1234, from US-1234, us1234 or US 1234: the program's
/// prefix (up to four letters and digits, with a letter) and the park's number (four or five digits).
pub fn park_ref(s: &str) -> Option<String> {
    let s: String = s.split_whitespace().collect::<String>().to_ascii_uppercase();
    let (prefix, number) = match s.split_once('-') {
        Some(parts) => parts,
        // No hyphen: the number is the digits at the end.
        None => s.split_at(s.trim_end_matches(|c: char| c.is_ascii_digit()).len()),
    };
    let prefix_ok = (1..=4).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_alphanumeric())
        && prefix.chars().any(|c| c.is_ascii_alphabetic());
    let number_ok = (4..=5).contains(&number.len()) && number.chars().all(|c| c.is_ascii_digit());
    (prefix_ok && number_ok)
        .then(|| format!("{prefix}-{number}"))
        .or_else(|| siota_ref(&s))
        .or_else(|| zlota_ref(&s))
        .or_else(|| bunker_ref(&s))
}

/// The kinds of ZLOTA (ZL On The Air, ontheair.nz) place, by the letter after ZL: a park, an island, a hut, a
/// beacon (lighthouse), a volcano, or a lake.
const ZLOTA_KINDS: &[u8] = b"PIHBVL";

/// A ZLOTA reference in its usual form, from it typed in any case: ZLP/WC-0145 (a park), ZLI/OT-038 (an island),
/// ZLH/BP-029 (a hut), ZLB/XX-001 (a lighthouse), ZLV/ROT-002 (a volcano), ZLL/0228 (a lake). Its region is two or
/// three letters (a lake has none), and its number three or four digits.
pub fn zlota_ref(s: &str) -> Option<String> {
    let s: String = s.split_whitespace().collect::<String>().to_ascii_uppercase();
    let (head, rest) = s.split_once('/')?;
    let kind = *head.strip_prefix("ZL")?.as_bytes().first()?;
    if head.len() != 3 || !ZLOTA_KINDS.contains(&kind) {
        return None;
    }
    let digits = |n: &str| (3..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
    if kind == b'L' {
        return digits(rest).then(|| format!("{head}/{rest}"));
    }
    let (region, number) = match rest.split_once('-') {
        Some(p) => p,
        None => rest.split_at(rest.trim_end_matches(|c: char| c.is_ascii_digit()).len()),
    };
    ((2..=3).contains(&region.len()) && region.bytes().all(|b| b.is_ascii_uppercase()) && digits(number))
        .then(|| format!("{head}/{region}-{number}"))
}

/// A ZLOTA reference (ZLP/WC-0145), as park_ref writes it.
pub fn is_zlota(reference: &str) -> bool {
    zlota_ref(reference).is_some_and(|r| r == reference.to_ascii_uppercase())
}

/// A WWBOTA (World Wide Bunkers On The Air) bunker in its usual form, B/G-2055, from b/g2055 or B/G 2055: B, a slash,
/// the national scheme's prefix (G, 9A, CA…), a hyphen and four digits.
pub fn bunker_ref(s: &str) -> Option<String> {
    let s: String = s.split_whitespace().collect::<String>().to_ascii_uppercase();
    let rest = s.strip_prefix("B/")?;
    let (scheme, number) = match rest.split_once('-') {
        Some(p) => p,
        None => rest.split_at(rest.trim_end_matches(|c: char| c.is_ascii_digit()).len()),
    };
    ((1..=3).contains(&scheme.len())
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric())
        && scheme.bytes().any(|b| b.is_ascii_uppercase())
        && number.len() == 4
        && number.bytes().all(|b| b.is_ascii_digit()))
    .then(|| format!("B/{scheme}-{number}"))
}

/// A WWBOTA bunker (B/G-2055), as park_ref writes it.
pub fn is_wwbota(reference: &str) -> bool {
    bunker_ref(reference).is_some_and(|r| r == reference.to_ascii_uppercase())
}

/// A Silos on the Air reference in its usual form, VK-YND2, from VK-YND2, vkynd2 or VK YND2: VK, a hyphen, the
/// silo's three letters and its state's digit. Taken wherever a park reference is: a silo is activated as a park
/// is, and often with one.
pub fn siota_ref(s: &str) -> Option<String> {
    let s: String = s.split_whitespace().collect::<String>().to_ascii_uppercase();
    let rest = s.strip_prefix("VK-").or_else(|| s.strip_prefix("VK"))?;
    let b = rest.as_bytes();
    (b.len() == 4 && b[..3].iter().all(u8::is_ascii_uppercase) && b[3].is_ascii_digit()).then(|| format!("VK-{rest}"))
}

/// A SiOTA silo (VK-YND2), as park_ref writes it.
pub fn is_siota(reference: &str) -> bool {
    siota_ref(reference).is_some_and(|r| r == reference.to_ascii_uppercase())
}

/// A WWFF reference (VKFF-0123, KFF-1234, ONFF-0001): a park reference whose prefix ends in FF. The rest
/// (US-1234, VK-0123) are POTA's, but for AUSParks' (AUS-0133).
pub fn is_wwff(reference: &str) -> bool {
    reference.split_once('-').is_some_and(|(prefix, _)| prefix.len() >= 3 && prefix.ends_with("FF"))
}

/// An AUSParks reference (AUS-0133): Australia's own park program, from 1 January 2027. POTA's Australian parks
/// are AU-, so AUS- is never one of theirs.
pub fn is_ausparks(reference: &str) -> bool {
    reference.split_once('-').is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case("AUS"))
}

/// The program a park reference belongs to: "POTA", "WWFF", "AUSPARKS", "SIOTA", "ZLOTA" or "WWBOTA".
pub fn park_program(reference: &str) -> &'static str {
    if is_zlota(reference) {
        "ZLOTA"
    } else if is_wwbota(reference) {
        "WWBOTA"
    } else if is_siota(reference) {
        "SIOTA"
    } else if is_ausparks(reference) {
        "AUSPARKS"
    } else if is_wwff(reference) {
        "WWFF"
    } else {
        "POTA"
    }
}

/// One or more park references (several for an n-fer), separated by commas, slashes or spaces; empty for
/// none, and None if any of them isn't one.
pub fn park_refs(s: &str) -> Option<Vec<String>> {
    // ZLOTA's and WWBOTA's references have a slash of their own (ZLP/WC-0145, B/G-2055), so a slash only separates
    // references inside a part that isn't one of those.
    let each = || -> Option<Vec<String>> {
        let mut out = Vec::new();
        for part in s.split([',', ';', ' ']).filter(|p| !p.trim().is_empty()) {
            if let Some(r) = zlota_ref(part).or_else(|| bunker_ref(part)) {
                out.push(r);
                continue;
            }
            for p in part.split('/').filter(|p| !p.trim().is_empty()) {
                out.push(park_ref(p)?);
            }
        }
        Some(out)
    };
    // Or "US 1234", a space inside one reference.
    each().or_else(|| park_ref(s).map(|r| vec![r]))
}

/// A SOTA summit reference in its usual form, W4C/CM-001, from W4C/CM-001, w4c/cm001 or W4C/CM 001: the association
/// (one to four letters and digits, with a letter), a slash, the region (two letters, or a letter and a digit) and
/// the summit's three-digit number.
pub fn summit_ref(s: &str) -> Option<String> {
    // A ZLOTA hut or island (ZLH/WK-008, ZLI/OT-038) is written as a summit is, but isn't one: New Zealand's SOTA
    // associations are ZL1, ZL3 and so on.
    if zlota_ref(s).is_some() {
        return None;
    }
    let s: String = s.split_whitespace().collect::<String>().to_ascii_uppercase();
    // Only letters, digits and the separators: anything else isn't a summit, and the cut below counts bytes.
    if !s.is_ascii() {
        return None;
    }
    let (association, rest) = s.split_once('/')?;
    let (region, number) = match rest.split_once('-') {
        Some(parts) => parts,
        // No hyphen: the number is the three digits at the end.
        None => rest.split_at(rest.len().checked_sub(3)?),
    };
    let association_ok = (1..=4).contains(&association.len())
        && association.chars().all(|c| c.is_ascii_alphanumeric())
        && association.chars().any(|c| c.is_ascii_alphabetic());
    let region_ok = region.len() == 2
        && region.chars().all(|c| c.is_ascii_alphanumeric())
        && region.starts_with(|c: char| c.is_ascii_alphabetic());
    let number_ok = number.len() == 3 && number.chars().all(|c| c.is_ascii_digit());
    (association_ok && region_ok && number_ok).then(|| format!("{association}/{region}-{number}"))
}

/// The Serbian counties (districts) a YU or YT station sends in YUDX. This is a best effort from the contest's
/// published examples: a county not on it still counts, and is flagged as unknown.
pub const YU_COUNTIES: &[&str] = &[
    "BGD", "BOR", "BRA", "JAB", "JBB", "JBN", "KMO", "KOL", "KPO", "MAC", "MOR", "NIS", "PCI", "PEC", "PIR", "POD", "POM", "PRI", "RAN",
    "RAS", "SBB", "SBN", "SBT", "SRM", "SUM", "TOP", "ZAJ", "ZBB", "ZLA",
];

/// A county as a YU or YT station sends it: three letters (or two, like BG for Belgrade in older logs).
pub fn county(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    ((2..=3).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphabetic())).then_some(s)
}

/// An ARRL Field Day exchange, "3A CT": the class (transmitters and category) and the section.
pub fn field_day(s: &str) -> Option<(String, String)> {
    let parts: Vec<String> = s.split_whitespace().map(|p| p.to_ascii_uppercase()).collect();
    let [class, section] = parts.as_slice() else {
        return None;
    };
    // Counted in bytes below: a class is digits and a letter, all ASCII, or it isn't one.
    if !class.is_ascii() {
        return None;
    }
    let digits = class.len() - 1;
    let ok = (1..=2).contains(&digits)
        && class[..digits].chars().all(|c| c.is_ascii_digit())
        && class[digits..].chars().all(|c| ('A'..='G').contains(&c))
        && class[..digits].parse::<u8>().is_ok_and(|n| n >= 1);
    (ok && is_ss_section(section)).then(|| (class.clone(), section.clone()))
}

/// A CWT exchange, "BOB 1234": a name, then a member number, state, province or prefix.
pub fn cwt(s: &str) -> Option<(String, String)> {
    let parts: Vec<String> = s.split_whitespace().map(|p| p.to_ascii_uppercase()).collect();
    let [name, other] = parts.as_slice() else {
        return None;
    };
    let ok = name.chars().all(|c| c.is_ascii_alphabetic() || c == '-') && other.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then(|| (name.clone(), other.clone()))
}

/// A name alone, as ICWC's MST sends with its serial number: letters (and a hyphen).
pub fn name(s: &str) -> Option<String> {
    let n = s.trim().to_ascii_uppercase();
    (!n.is_empty() && n.chars().all(|c| c.is_ascii_alphabetic() || c == '-')).then_some(n)
}

/// An NAQP exchange: the name, and the location a North American station sends (a state, province or prefix;
/// none, or "DX", from outside North America).
pub fn naqp(s: &str) -> Option<(String, Option<String>)> {
    let parts: Vec<String> = s.split_whitespace().map(|p| p.to_ascii_uppercase()).collect();
    let (name, place) = match parts.as_slice() {
        [name] => (name, None),
        [name, place] => (name, Some(place)),
        _ => return None,
    };
    let ok = name.chars().all(|c| c.is_ascii_alphabetic() || c == '-') && place.is_none_or(|p| p.chars().all(|c| c.is_ascii_alphanumeric()));
    ok.then(|| (name.clone(), place.filter(|p| *p != "DX").cloned()))
}

/// What an ALARA Contest exchange says the station is: an ALARA member, another YL or an OM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlaraStatus {
    Member,
    Yl,
    Om,
}

/// An ALARA Contest exchange: the name, and ALARA, YL or OM, in either order ("JENNY ALARA", "OM BOB").
pub fn alara(s: &str) -> Option<(String, AlaraStatus)> {
    let words: Vec<String> = s.split_whitespace().map(|w| w.to_ascii_uppercase()).collect();
    let status_of = |w: &str| match w {
        "ALARA" | "MEMBER" | "MBR" => Some(AlaraStatus::Member),
        "YL" => Some(AlaraStatus::Yl),
        "OM" => Some(AlaraStatus::Om),
        _ => None,
    };
    let [a, b] = words.as_slice() else {
        return None;
    };
    let (name, status) = match (status_of(a), status_of(b)) {
        (None, Some(s)) => (a, s),
        (Some(s), None) => (b, s),
        _ => return None,
    };
    name.chars().all(|c| c.is_ascii_alphabetic() || c == '-').then(|| (name.clone(), status))
}

/// A CQ zone, 1 to 40.
pub fn cq_zone(s: &str) -> Option<u8> {
    s.trim().parse::<u8>().ok().filter(|z| (1..=40).contains(z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zlota_references_of_every_kind() {
        assert_eq!(zlota_ref("zlp/wc-0145").as_deref(), Some("ZLP/WC-0145"));
        assert_eq!(zlota_ref("ZLP/WC0145").as_deref(), Some("ZLP/WC-0145"));
        assert_eq!(zlota_ref("ZLI/OT-038").as_deref(), Some("ZLI/OT-038"));
        assert_eq!(zlota_ref("ZLH/BP-029").as_deref(), Some("ZLH/BP-029"));
        assert_eq!(zlota_ref("ZLV/ROT-002").as_deref(), Some("ZLV/ROT-002"));
        assert_eq!(zlota_ref("zll/0228").as_deref(), Some("ZLL/0228"));
        for not in ["ZLX/WC-0145", "ZL1/WK-034", "ZLP/W-0145", "ZLL/WC-0228", "ZLP/WC-01"] {
            assert_eq!(zlota_ref(not), None, "{not}");
        }
        assert_eq!(park_program("ZLH/BP-029"), "ZLOTA");
        // A hut is written as a summit is, but isn't one; New Zealand's summits still are.
        assert_eq!(summit_ref("ZLH/WK-008"), None);
        assert_eq!(summit_ref("ZL1/WK-034").as_deref(), Some("ZL1/WK-034"));
    }

    #[test]
    fn wwbota_bunkers() {
        assert_eq!(bunker_ref("b/g2055").as_deref(), Some("B/G-2055"));
        assert_eq!(bunker_ref("B/9A-0001").as_deref(), Some("B/9A-0001"));
        assert_eq!(bunker_ref("B/G-205"), None);
        assert_eq!(park_program("B/G-2055"), "WWBOTA");
    }

    #[test]
    fn references_with_a_slash_of_their_own_are_kept_whole() {
        assert_eq!(park_refs("ZLP/WC-0145, NZ-0053").unwrap(), ["ZLP/WC-0145", "NZ-0053"]);
        assert_eq!(park_refs("B/G-2055 B/G-2634").unwrap(), ["B/G-2055", "B/G-2634"]);
        // A slash between POTA parks still separates them.
        assert_eq!(park_refs("US-1234/US-5678").unwrap(), ["US-1234", "US-5678"]);
        assert_eq!(park_refs("AU-1961, VKFF-0195").unwrap(), ["AU-1961", "VKFF-0195"]);
        assert_eq!(park_refs("VK 0123").unwrap(), ["VK-0123"]);
    }

    #[test]
    fn a_field_day_class_that_isnt_ascii_is_refused_not_a_panic() {
        assert!(field_day("3A CT").is_some());
        assert_eq!(field_day("3\u{410} CT"), None);
        assert_eq!(field_day("\u{ff13}\u{ff21} \u{ff23}\u{ff34}"), None);
    }

    #[test]
    fn sweepstakes_has_83_unique_sections() {
        assert_eq!(SS_SECTIONS.len(), 83);
        let mut sorted = SS_SECTIONS.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 83);
    }

    #[test]
    fn reads_sweepstakes_exchanges() {
        let x = parse_sweepstakes(" a  72 ct ").unwrap();
        assert_eq!((x.precedence, x.check.as_str(), x.section.as_str()), ('A', "72", "CT"));
        assert!(parse_sweepstakes("A 72").is_none());
        assert!(parse_sweepstakes("X 72 CT").is_none());
        assert!(parse_sweepstakes("A 7 CT").is_none());
        assert!(sweepstakes_problem("A 72 CT").is_none());
        assert!(sweepstakes_problem("A 72 XX").unwrap().contains("XX"));
        assert!(sweepstakes_problem("B 99 DX").is_none());
    }

    #[test]
    fn reads_states_powers_and_zones() {
        assert_eq!(arrl_state("dc").as_deref(), Some("DC"));
        assert_eq!(arrl_state("MD").as_deref(), Some("MD"));
        assert_eq!(arrl_state("nf").as_deref(), Some("NL"));
        assert_eq!(arrl_state("LB").as_deref(), Some("LB"));
        assert_eq!(arrl_state("on").as_deref(), Some("ON"));
        assert!(arrl_state("ZZ").is_none());
        assert_eq!(ARRL_STATES.len(), 48 + 1 + 14);
        assert!(arrl_state("AK").is_none() && arrl_state("HI").is_none());
        assert!(is_power("100") && is_power("kw") && !is_power("CT"));
        assert_eq!(prefecture("7").as_deref(), Some("07"));
        assert_eq!(prefecture("50").as_deref(), Some("50"));
        assert!(prefecture("0").is_none() && prefecture("51").is_none() && prefecture("CT").is_none());
        assert!(age("44") && age("00") && !age("") && !age("123") && !age("4x"));
        assert_eq!(iota_ref("oc001").as_deref(), Some("OC-001"));
        assert_eq!(iota_ref(" EU-005 ").as_deref(), Some("EU-005"));
        assert!(iota_ref("XX-001").is_none() && iota_ref("OC-01").is_none() && iota_ref("OC--001").is_none() && iota_ref("").is_none());
        assert_eq!(county("sbb").as_deref(), Some("SBB"));
        assert!(county("S").is_none() && county("SBBB").is_none() && county("12").is_none());
        assert_eq!(cq_zone("05"), Some(5));
        assert_eq!(cq_zone("41"), None);
        assert_eq!(cq_zone("0"), None);
    }
}

/// A CQ WW RTTY exchange, "05 MA" or "25": the CQ zone, and a W/VE station's state or province.
pub fn cqww_rtty(s: &str) -> Option<(u8, Option<String>)> {
    let mut parts = s.split_whitespace();
    let zone = cq_zone(parts.next()?)?;
    let state = parts.next().map(|p| p.to_ascii_uppercase()).filter(|p| p != "DX");
    if parts.next().is_some() {
        return None;
    }
    Some((zone, state))
}

/// The UK's call areas in the Commonwealth Contest (England, Scotland, Wales, Northern Ireland, the Isle of Man,
/// Jersey and Guernsey): contacts between any two of them don't score.
pub const UK_AREAS: &[u32] = &[223, 279, 294, 265, 114, 122, 106];

/// A station's Commonwealth call area: Australia, Canada, New Zealand and South Africa by their call districts
/// (VK2, VE3, VO1, VY2, ZL1, ZS6), everywhere else by its DXCC entity. An HQ station is an area of its own.
pub fn commonwealth_area(call: &str, dxcc: u32, country: &str, hq: bool) -> String {
    if hq {
        return format!("HQ {}", crate::callsign::normalize(call));
    }
    let digit = crate::callsign::area_digit(call);
    let prefix = crate::callsign::wpx_prefix(call);
    match (dxcc, digit) {
        (150, Some(d)) => format!("VK{d}"),
        (170, Some(d)) => format!("ZL{d}"),
        (462, Some(d)) => format!("ZS{d}"),
        (1, Some(d)) if prefix.starts_with("VO") || prefix.starts_with("VY") => format!("{}{d}", &prefix[..2]),
        (1, Some(d)) => format!("VE{d}"),
        _ => country.to_string(),
    }
}

/// An HQ station's exchange: "HQ" after the serial number.
pub fn is_hq(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case("HQ")
}
