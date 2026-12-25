//! What a user can send the developers when something goes wrong: QSOXchange's own messages
//! (kept in a log file, as a released app has no console to show them), a record of the last
//! crash, and a report that gathers those with the app's state and its settings, less every
//! password, key and token.

use chrono::Utc;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// QSOXchange's messages, in its settings folder.
pub const LOG_FILE: &str = "qsoxchange.log";
/// The last crashes, in its settings folder.
pub const CRASH_FILE: &str = "crash.log";
/// A log file bigger than this is started afresh (the old one kept as .old) at startup.
const LOG_MAX: u64 = 1024 * 1024;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// When QSOXchange started, for the start-up's timings in the diagnostics.
pub static STARTED: OnceLock<std::time::Instant> = OnceLock::new();

/// Keep QSOXchange's messages in `config_dir`'s log file, and record a crash there before it
/// takes the app down. Called once, early at startup.
pub fn init(config_dir: &Path) {
    let _ = std::fs::create_dir_all(config_dir);
    let _ = DIR.set(config_dir.to_path_buf());
    redirect_stderr(&config_dir.join(LOG_FILE));
    eprintln!("=== QSOXchange {} started {} ===", env!("CARGO_PKG_VERSION"), Utc::now().format("%Y-%m-%d %H:%M:%SZ"));

    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Panics abort the app: this is the only chance to say why.
        if let Some(dir) = DIR.get() {
            let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
            let what = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "(no message)".into());
            let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
            let entry = format!(
                "{} QSOXchange {} crashed in thread '{thread}'{place}: {what}\n",
                Utc::now().format("%Y-%m-%d %H:%M:%SZ"),
                env!("CARGO_PKG_VERSION")
            );
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(CRASH_FILE)) {
                let _ = f.write_all(entry.as_bytes());
            }
        }
        before(info);
    }));
}

/// A released Windows app has no console: what it writes to stderr (its `eprintln!`s) goes to
/// the log file instead, which is started afresh when it gets big.
#[cfg(all(windows, not(debug_assertions)))]
fn redirect_stderr(path: &Path) {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_MAX) {
        let _ = std::fs::rename(path, path.with_extension("log.old"));
    }
    if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        // The handle stays open for as long as the app runs: stderr is written through it.
        unsafe {
            SetStdHandle(STD_ERROR_HANDLE, file.into_raw_handle() as _);
        }
    }
}

/// Elsewhere (and while developing) stderr is where it's seen already.
#[cfg(not(all(windows, not(debug_assertions))))]
fn redirect_stderr(_path: &Path) {
    let _ = LOG_MAX;
}

/// The last `max` bytes of a file, from the start of a line; none if it isn't there.
pub fn tail(path: &Path, max: u64) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(max);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(if start > 0 { text.split_once('\n').map_or(text.clone(), |(_, rest)| rest.to_string()) } else { text })
}

/// Words that mark a setting as a secret: its value is left out of the report. Whole words of the
/// setting's name ("logbook_key", "keys"), not any text in it: "keyer" isn't a key.
const SECRET: [&str; 12] = [
    "password", "passwords", "key", "keys", "token", "tokens", "secret", "secrets", "passphrase", "email", "api", "apikey",
];

fn is_secret(name: &str) -> bool {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| SECRET.contains(&word))
}

/// Settings as JSON, with every secret's value replaced by whether it's set.
pub fn redact(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (name, v) in map.iter_mut() {
                if is_secret(name) {
                    let set = match v {
                        Value::Null => false,
                        Value::String(s) => !s.trim().is_empty(),
                        Value::Object(m) => !m.is_empty(),
                        Value::Array(a) => !a.is_empty(),
                        _ => true,
                    };
                    *v = Value::String(if set { "(set, not shown)".into() } else { "(not set)".into() });
                } else {
                    redact(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact),
        _ => {}
    }
}

/// The values of every secret in settings-like JSON (passwords, keys, tokens…), to keep them out of anything in
/// the report that isn't the settings: an error a service sent back, say, quoting the address it was asked.
pub fn secrets(value: &Value, out: &mut Vec<String>) {
    fn all_strings(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Object(m) => m.iter().for_each(|(k, v)| {
                out.push(k.clone());
                all_strings(v, out)
            }),
            Value::Array(a) => a.iter().for_each(|v| all_strings(v, out)),
            _ => {}
        }
    }
    match value {
        Value::Object(map) => {
            for (name, v) in map {
                if is_secret(name) {
                    let mut found = Vec::new();
                    all_strings(v, &mut found);
                    // Short values ("", "on") would hide ordinary words: a real secret is longer.
                    out.extend(found.into_iter().map(|s| s.trim().to_string()).filter(|s| s.chars().count() >= 6));
                } else {
                    secrets(v, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| secrets(v, out)),
        _ => {}
    }
}

/// The station's personal details (name, email, street address, city, postcode) replaced by whether they're set,
/// and their values added to `found`, to be hidden wherever else they turn up as words of their own.
pub fn personal(settings: &mut Value, found: &mut Vec<String>) {
    let Some(station) = settings.get_mut("station").and_then(Value::as_object_mut) else { return };
    for field in ["name", "email", "address", "city", "postcode"] {
        if let Some(v) = station.get_mut(field) {
            let text = v.as_str().unwrap_or_default().trim().to_string();
            if text.chars().count() >= 4 {
                found.push(text.clone());
            }
            *v = Value::String(if text.is_empty() { "(not set)".into() } else { "(set, not shown)".into() });
        }
    }
}

/// Words that, before an `=`, name a secret in an address or form: `?password=…`, `&KEY=…`, `s=…` (a session).
const SECRET_PARAMS: [&str; 14] = [
    "password", "pass", "pwd", "key", "api_key", "apikey", "token", "secret", "passphrase", "session", "s", "auth",
    "access_token", "code",
];

/// `text` with the `secrets` given, the `personal` details where they're words of their own, and any value given to
/// a secret-named parameter, replaced by "(hidden)".
pub fn scrub(text: &str, secrets: &[String], personal: &[String]) -> String {
    let mut out = text.to_string();
    let mut known: Vec<&String> = secrets.iter().filter(|s| !s.is_empty()).collect();
    // Longest first, so a secret inside another goes with it.
    known.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for s in known {
        out = out.replace(s.as_str(), "(hidden)");
    }
    let mut known: Vec<&String> = personal.iter().filter(|s| !s.is_empty()).collect();
    known.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for s in known {
        out = replace_words(&out, s);
    }
    // name=value, where name follows the start, a space, ? or & (or a quote or bracket), and the value runs to the
    // next separator.
    let mut result = String::with_capacity(out.len());
    let bytes = out.as_bytes();
    let mut i = 0;
    while i < out.len() {
        let at_start = i == 0 || matches!(bytes[i - 1], b' ' | b'?' | b'&' | b'"' | b'\'' | b'(' | b'\n' | b'\t' | b',');
        if at_start && bytes[i].is_ascii_alphabetic() {
            let name_end = out[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(out.len(), |n| i + n);
            if bytes.get(name_end) == Some(&b'=')
                && SECRET_PARAMS.contains(&out[i..name_end].to_ascii_lowercase().as_str())
            {
                let value_end = out[name_end + 1..]
                    .find(|c: char| matches!(c, '&' | ' ' | '"' | '\'' | ')' | '\n' | '\t' | ','))
                    .map_or(out.len(), |n| name_end + 1 + n);
                result.push_str(&out[i..=name_end]);
                if value_end > name_end + 1 {
                    result.push_str("(hidden)");
                }
                i = value_end;
                continue;
            }
        }
        let c = out[i..].chars().next().unwrap_or(' ');
        result.push(c);
        i += c.len_utf8();
    }
    result
}

/// `text` with `word` replaced by "(hidden)" where it's not part of a longer word or number: a postcode of 2026 is
/// hidden, not the year in 2026-12-26; a city of Sale, not the start of Sales.
fn replace_words(text: &str, word: &str) -> String {
    let joined = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    let mut from = 0;
    while let Some(n) = text[from..].find(word) {
        let at = from + n;
        let end = at + word.len();
        if !joined(text[..at].chars().next_back()) && !joined(text[end..].chars().next()) && !next_to_dash_digit(text, at, end) {
            out.push_str(&text[rest..at]);
            out.push_str("(hidden)");
            rest = end;
        }
        from = at + word.chars().next().map_or(1, char::len_utf8);
    }
    out.push_str(&text[rest..]);
    out
}

/// Whether a number found at `at..end` runs on into a date or a range (2026-12-26, 12-2026): part of something else.
fn next_to_dash_digit(text: &str, at: usize, end: usize) -> bool {
    let digits = text[at..end].chars().all(|c| c.is_ascii_digit());
    let after = text[end..].starts_with('-') && text[end + 1..].chars().next().is_some_and(|c| c.is_ascii_digit());
    let before = text[..at].ends_with('-') && text[..at - 1].chars().next_back().is_some_and(|c| c.is_ascii_digit());
    digits && (after || before)
}

/// Which Windows (or other system) this is.
pub fn system() -> String {
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(out) = std::process::Command::new("cmd").args(["/C", "ver"]).creation_flags(0x0800_0000).output() {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !ver.is_empty() {
                return format!("{base} ({ver})");
            }
        }
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_secrets_out() {
        let mut v = serde_json::json!({
            "station": {"callsign": "VK2YI", "locator": "QF56"},
            "qrz": {"enabled": true, "username": "vk2yi", "password": "hunter2", "logbook_key": "", "realtime": true},
            "clublog": {"token": "abc"},
            "chat": {"server": "wss://x", "keys": {"wss://x|VK2YI": "k"}},
        });
        redact(&mut v);
        let text = v.to_string();
        assert!(!text.contains("hunter2") && !text.contains("\"abc\"") && !text.contains("\"k\""));
        assert_eq!(v["qrz"]["password"], "(set, not shown)");
        assert_eq!(v["qrz"]["logbook_key"], "(not set)");
        assert_eq!(v["station"]["callsign"], "VK2YI");
        assert_eq!(v["qrz"]["realtime"], true);
    }

    #[test]
    fn a_keyer_is_not_a_key() {
        let mut v = serde_json::json!({
            "keyer": {"output": "COM3", "ptt": true},
            "rig": {"api_key": "x", "apiKey": "y", "poll_ms": 500},
            "capital": "Canberra",
        });
        redact(&mut v);
        assert_eq!(v["keyer"]["output"], "COM3", "the keyer's settings are shown");
        assert_eq!(v["capital"], "Canberra", "'api' inside another word isn't a secret");
        assert_eq!(v["rig"]["api_key"], "(set, not shown)");
        assert_eq!(v["rig"]["poll_ms"], 500);
    }

    #[test]
    fn secrets_are_hidden_wherever_they_turn_up() {
        let v = serde_json::json!({
            "qrz": {"username": "n0call", "password": "hunter22", "logbook_key": "ABCD-1234-EFGH", "realtime": true},
            "chat": {"keys": {"wss://x|N0CALL": "chat-key-998877"}},
            "callsign": "N0CALL"
        });
        let mut found = Vec::new();
        secrets(&v, &mut found);
        assert!(found.contains(&"hunter22".to_string()) && found.contains(&"ABCD-1234-EFGH".to_string()));
        assert!(found.contains(&"chat-key-998877".to_string()));
        assert!(!found.contains(&"N0CALL".to_string()), "the callsign isn't a secret");
        let report = "QRZ said: bad KEY=ABCD-1234-EFGH; eQSL https://eqsl.cc/x?user=N0CALL&password=hunter22&x=1 \
                      key=zzzz9999 s=0123abcd keyer=COM3 password=";
        let clean = scrub(report, &found, &[]);
        assert!(!clean.contains("ABCD-1234") && !clean.contains("hunter22") && !clean.contains("zzzz9999") && !clean.contains("0123abcd"), "{clean}");
        assert!(clean.contains("user=N0CALL") && clean.contains("keyer=COM3") && clean.contains("x=1"), "{clean}");
    }

    #[test]
    fn who_and_where_you_are_is_left_out_but_not_the_callsign() {
        let mut v = serde_json::json!({"station": {"callsign": "N0CALL", "name": "Pat Example", "address": "1 Test St",
            "city": "Maryville", "postcode": "37801", "state": "TN", "locator": "EM75WN"}});
        let mut found = Vec::new();
        personal(&mut v, &mut found);
        assert_eq!(v["station"]["name"], "(set, not shown)");
        assert_eq!(v["station"]["postcode"], "(set, not shown)");
        assert_eq!(v["station"]["callsign"], "N0CALL");
        assert_eq!(v["station"]["state"], "TN");
        let clean = scrub("Opened C:/Users/x/Maryville/log for Pat Example at 1 Test St", &[], &found);
        assert!(!clean.contains("Maryville") && !clean.contains("Pat Example") && !clean.contains("1 Test St"), "{clean}");
    }

    #[test]
    fn a_postcode_or_city_is_hidden_only_where_its_a_word_of_its_own() {
        let mut v = serde_json::json!({"station": {"callsign": "VK2YI", "email": "vk2yi@example.com", "city": "Sale",
            "postcode": "2026"}});
        let mut found = Vec::new();
        personal(&mut v, &mut found);
        assert_eq!(v["station"]["email"], "(set, not shown)");
        let report = "Made 2026-12-26 03:00:00Z\nQRZ said: no such user vk2yi@example.com\n\
                      14026.5 kHz, 12026 bytes, Sales, Sale 2026, (2026)";
        let clean = scrub(report, &[], &found);
        assert!(clean.contains("Made 2026-12-26 03:00:00Z"), "a date isn't a postcode: {clean}");
        assert!(clean.contains("14026.5 kHz, 12026 bytes, Sales,"), "{clean}");
        assert!(clean.contains(", (hidden) (hidden), ((hidden))"), "{clean}");
        assert!(!clean.contains("vk2yi@example.com"), "{clean}");
    }
}
