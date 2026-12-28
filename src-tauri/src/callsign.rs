const PORTABLE_SUFFIXES: &[&str] = &["P", "M", "MM", "AM", "QRP", "A", "B", "LH", "R"];

pub fn normalize(call: &str) -> String {
    call.trim().to_ascii_uppercase()
}

/// The station's own call, without where it's operating from: VK2ABC for VK2ABC/P, ZL/VK2ABC or VK2ABC/QRP. The
/// longest part with a digit and a letter (a prefix or suffix of a few characters is shorter); the call as typed if
/// none.
pub fn station(call: &str) -> String {
    let call = normalize(call);
    call.split('/')
        .filter(|p| p.chars().any(|c| c.is_ascii_digit()) && p.chars().any(|c| c.is_ascii_alphabetic()))
        .max_by_key(|p| p.len())
        .map(str::to_string)
        .unwrap_or(call)
}

/// Rough sanity check for a callsign: letters and digits with optional slashes,
/// containing at least one of each.
pub fn is_plausible(call: &str) -> bool {
    let call = normalize(call);
    call.len() >= 3
        && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/')
        && call.chars().any(|c| c.is_ascii_digit())
        && call.chars().any(|c| c.is_ascii_alphabetic())
        && !call.starts_with('/')
        && !call.ends_with('/')
}

fn base_prefix(call: &str) -> String {
    match call.rfind(|c: char| c.is_ascii_digit()) {
        Some(i) => call[..=i].to_string(),
        // By character: what's typed needn't be ASCII, and cutting inside a character would panic.
        None => format!("{}0", call.chars().take(2).collect::<String>()),
    }
}

/// The call area: the digit of the call's WPX prefix, 0 for UA0ABC (or for a portable call, of where it's
/// operating). None if the prefix has no digit.
pub fn area_digit(call: &str) -> Option<char> {
    wpx_prefix(call).chars().last().filter(|c| c.is_ascii_digit())
}

/// CQ WPX style prefix: VK4ABC -> VK4, VK2/VK4ABC -> VK2, VK4ABC/3 -> VK3, VK4ABC/P -> VK4.
pub fn wpx_prefix(call: &str) -> String {
    let call = normalize(call);
    let parts: Vec<&str> = call.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => return String::new(),
        1 => return base_prefix(parts[0]),
        _ => {}
    }
    let mut rest: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !PORTABLE_SUFFIXES.contains(p))
        .collect();
    if let Some(i) = rest
        .iter()
        .position(|p| p.len() == 1 && p.chars().all(|c| c.is_ascii_digit()))
    {
        let digit = rest.remove(i);
        let base = rest.first().map(|c| base_prefix(c)).unwrap_or_default();
        let letters = base.trim_end_matches(|c: char| c.is_ascii_digit());
        return format!("{letters}{digit}");
    }
    match rest.len() {
        0 => base_prefix(parts[0]),
        1 => base_prefix(rest[0]),
        _ => {
            let p = if rest[0].len() <= rest[1].len() {
                rest[0]
            } else {
                rest[1]
            };
            if p.chars().any(|c| c.is_ascii_digit()) {
                base_prefix(p)
            } else {
                format!("{p}0")
            }
        }
    }
}

/// True if the call's prefix starts with any of `prefixes` (e.g. "VK", "ZL"), or the list is empty.
pub fn matches_any(call: &str, prefixes: &[String]) -> bool {
    if prefixes.is_empty() {
        return true;
    }
    let p = wpx_prefix(call);
    prefixes.iter().any(|x| p.starts_with(x.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_is_its_own_call_wherever_it_operates() {
        assert_eq!(station("vk2abc/p"), "VK2ABC");
        assert_eq!(station("ZL/VK2ABC"), "VK2ABC");
        assert_eq!(station("VK2ABC/QRP"), "VK2ABC");
        assert_eq!(station("W1AW/4"), "W1AW");
        assert_eq!(station("VK2ABC"), "VK2ABC");
    }

    #[test]
    fn a_call_that_isnt_ascii_gives_a_prefix_not_a_panic() {
        for call in ["F\u{c9}", "D\u{dc}", "\u{c9}", "\u{416}\u{416}\u{416}"] {
            let _ = wpx_prefix(call);
        }
    }

    #[test]
    fn prefixes() {
        assert_eq!(wpx_prefix("vk4abc"), "VK4");
        assert_eq!(wpx_prefix("VK4ABC/P"), "VK4");
        assert_eq!(wpx_prefix("VK4ABC/3"), "VK3");
        assert_eq!(wpx_prefix("VK2/VK4ABC"), "VK2");
        assert_eq!(wpx_prefix("ZL/VK4ABC"), "ZL0");
        assert_eq!(wpx_prefix("P29ZX"), "P29");
        assert_eq!(wpx_prefix("VK100ANZAC"), "VK100");
        assert_eq!(wpx_prefix("ZM1A"), "ZM1");
    }

    #[test]
    fn workable() {
        let vkzl = vec!["VK".to_string(), "ZL".to_string()];
        assert!(matches_any("VK3ABC", &vkzl));
        assert!(matches_any("ZL2XY", &vkzl));
        assert!(!matches_any("JA1ABC", &vkzl));
        assert!(matches_any("JA1ABC", &[]));
    }

    #[test]
    fn plausible() {
        assert!(is_plausible("VK4ABC"));
        assert!(is_plausible("VK2/VK4ABC"));
        assert!(!is_plausible("VK"));
        assert!(!is_plausible("VKABC"));
        assert!(!is_plausible("VK4 ABC"));
    }
}
