//! QRZ.com XML callsign lookups. Full details need a QRZ XML subscription;
//! free accounts get name and country only.

use crate::lock::LockExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

const API_URL: &str = "https://xmldata.qrz.com/xml/current/";
const LOGBOOK_URL: &str = "https://logbook.qrz.com/api";
/// Records asked for per Logbook API request.
const LOGBOOK_PAGE: usize = 250;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QrzConfig {
    pub enabled: bool,
    pub username: String,
    pub password: String,
    /// The API key from the QRZ Logbook's settings page, for fetching confirmations.
    pub logbook_key: String,
    /// Send each contact to the QRZ Logbook as it's logged.
    pub realtime: bool,
    /// HamQTH lookups (hamqth.com, free with an account): on their own, or after QRZ.com's for what it didn't find.
    /// Kept here with QRZ.com's, as both are the callsign lookups.
    pub hamqth: bool,
    pub hamqth_username: String,
    pub hamqth_password: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct QrzInfo {
    pub call: String,
    pub name: String,
    pub city: String,
    pub state: String,
    pub country: String,
    pub grid: String,
    pub email: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

pub struct Qrz {
    /// Held only to read or update the session and cache, never across a
    /// request, so a slow lookup doesn't hold up the next one.
    inner: Mutex<Inner>,
    /// One client for every request, so its connection to QRZ.com is reused.
    client: reqwest::Client,
}

impl Default for Qrz {
    fn default() -> Self {
        // The app's own client: on Android it trusts Mozilla's root certificates, which reqwest's default doesn't
        // reach there, so every QRZ.com lookup on a phone failed to connect.
        Qrz { inner: Mutex::default(), client: crate::http::client() }
    }
}

#[derive(Default)]
struct Inner {
    /// Session key, and the credentials it was issued for.
    session: Option<(String, String, String)>,
    /// Lookups this run; `None` means QRZ has no record.
    cache: HashMap<String, Option<QrzInfo>>,
}

/// Text of the first `<tag>…</tag>` in `xml`, entity-decoded.
pub(crate) fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = xml.find(&open)? + open.len();
    let len = xml[start..].find(&close)?;
    let text = xml[start..start + len]
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    Some(text.trim().to_string())
}

fn parse_info(xml: &str) -> Option<QrzInfo> {
    let rec = tag(xml, "Callsign")?;
    let get = |n: &str| tag(&rec, n).unwrap_or_default();
    let name = [get("fname"), get("name")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Some(QrzInfo {
        call: get("call").to_ascii_uppercase(),
        name,
        city: get("addr2"),
        state: get("state"),
        country: get("country"),
        grid: get("grid"),
        email: get("email"),
        lat: get("lat").parse().ok(),
        lon: get("lon").parse().ok(),
    })
}

async fn get(client: &reqwest::Client, params: &[(&str, &str)]) -> Result<String, String> {
    let resp = client
        .get(API_URL)
        .query(params)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("QRZ.com: {}", e.without_url()))?;
    resp.text().await.map_err(|e| format!("QRZ.com: {}", e.without_url()))
}

async fn login(client: &reqwest::Client, cfg: &QrzConfig, agent: &str) -> Result<String, String> {
    if cfg.username.trim().is_empty() || cfg.password.is_empty() {
        return Err("Enter your QRZ.com username and password in Settings".into());
    }
    let xml = get(client, &[
        ("username", cfg.username.trim()),
        ("password", cfg.password.as_str()),
        ("agent", agent),
    ])
    .await?;
    match tag(&xml, "Key") {
        Some(key) if !key.is_empty() => Ok(key),
        _ => Err(format!(
            "QRZ.com login failed: {}",
            tag(&xml, "Error").unwrap_or_else(|| "no session key returned".into())
        )),
    }
}

impl Qrz {
    /// Log in and report the subscription expiry, to check the settings.
    pub async fn test(&self, cfg: &QrzConfig, agent: &str) -> Result<String, String> {
        let key = login(&self.client, cfg, agent).await?;
        {
            let mut inner = self.inner.guard();
            inner.session = Some((cfg.username.clone(), cfg.password.clone(), key.clone()));
            inner.cache.clear();
        }
        let xml = get(&self.client, &[("s", key.as_str())]).await?;
        Ok(match tag(&xml, "SubExp") {
            Some(exp) if exp != "non-subscriber" => format!("Logged in; XML subscription expires {exp}"),
            _ => "Logged in without an XML subscription: lookups give name and country only".into(),
        })
    }

    /// The session key for `cfg`: the one held, or a new one from logging in.
    async fn key(&self, cfg: &QrzConfig, agent: &str) -> Result<String, String> {
        let held = match &self.inner.guard().session {
            Some((u, p, k)) if *u == cfg.username && *p == cfg.password => Some(k.clone()),
            _ => None,
        };
        if let Some(k) = held {
            return Ok(k);
        }
        let k = login(&self.client, cfg, agent).await?;
        self.inner.guard().session = Some((cfg.username.clone(), cfg.password.clone(), k.clone()));
        Ok(k)
    }

    /// Log in ahead of the first lookup, and open the connection, so the first
    /// call typed doesn't wait for both.
    pub async fn warm_up(&self, cfg: &QrzConfig, agent: &str) {
        if cfg.enabled {
            let _ = self.key(cfg, agent).await;
        }
    }

    pub async fn lookup(&self, cfg: &QrzConfig, agent: &str, call: &str) -> Result<Option<QrzInfo>, String> {
        let call = call.trim().to_ascii_uppercase();
        if let Some(hit) = self.inner.guard().cache.get(&call) {
            return Ok(hit.clone());
        }
        for attempt in 0..2 {
            let key = self.key(cfg, agent).await?;
            let xml = get(&self.client, &[("s", key.as_str()), ("callsign", call.as_str())]).await?;
            if let Some(info) = parse_info(&xml) {
                self.inner.guard().cache.insert(call, Some(info.clone()));
                return Ok(Some(info));
            }
            let err = tag(&xml, "Error").unwrap_or_default();
            if err.starts_with("Not found") {
                self.inner.guard().cache.insert(call, None);
                return Ok(None);
            }
            // An expired or invalid session has no key; log in again once.
            if tag(&xml, "Key").is_some_and(|k| !k.is_empty()) || attempt == 1 {
                return Err(format!("QRZ.com: {}", if err.is_empty() { "unexpected reply" } else { &err }));
            }
            self.inner.guard().session = None;
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_record() {
        let xml = r#"<?xml version="1.0" ?>
<QRZDatabase version="1.34" xmlns="http://xmldata.qrz.com">
<Callsign><call>vk4abc</call><fname>Jo &amp; Sam</fname><name>Citizen</name>
<addr2>Brisbane</addr2><state>QLD</state><country>Australia</country>
<grid>QG62lm</grid><lat>-27.47</lat><lon>153.02</lon></Callsign>
<Session><Key>abc123</Key></Session></QRZDatabase>"#;
        let i = parse_info(xml).unwrap();
        assert_eq!(i.call, "VK4ABC");
        assert_eq!(i.name, "Jo & Sam Citizen");
        assert_eq!(i.city, "Brisbane");
        assert_eq!(i.grid, "QG62lm");
        assert_eq!(i.lat, Some(-27.47));
        assert_eq!(tag(xml, "Key").as_deref(), Some("abc123"));
    }

    #[test]
    fn no_record() {
        let xml = "<QRZDatabase><Session><Error>Not found: VK9ZZZ</Error><Key>k</Key></Session></QRZDatabase>";
        assert!(parse_info(xml).is_none());
        assert_eq!(tag(xml, "Error").as_deref(), Some("Not found: VK9ZZZ"));
    }
}

/// A value from a Logbook API reply: `KEY=value` pairs joined by `&`. The ADIF
/// value holds `&lt;` and the like, so a pair ends only at `&` followed by
/// another upper-case `NAME=`.
fn reply_field(reply: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=");
    let start = if reply.starts_with(&pat) {
        pat.len()
    } else {
        reply.find(&format!("&{pat}"))? + pat.len() + 1
    };
    let rest = &reply[start..];
    let mut end = rest.len();
    for (i, _) in rest.match_indices('&') {
        let after = &rest[i + 1..];
        let name_len = after.bytes().take_while(|b| b.is_ascii_uppercase() || *b == b'_').count();
        if name_len > 0 && after.as_bytes().get(name_len) == Some(&b'=') {
            end = i;
            break;
        }
    }
    let raw = &rest[..end];
    let text = if raw.contains("%3C") || raw.contains("%3c") {
        percent_decode(raw)
    } else {
        raw.to_string()
    };
    Some(
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&"),
    )
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                Some(b) => {
                    out.push(b);
                    i += 3;
                    continue;
                }
                None => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A form-encoded request body.
pub fn form(pairs: &[(&str, &str)]) -> String {
    let enc = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// The ADIF field that says a contact has been sent to the QRZ Logbook.
pub const SENT_FIELD: &str = "QRZCOM_QSO_UPLOAD_STATUS";

/// Marks a record as a contact the QRZ Logbook holds.
pub const ON_QRZ: &str = "APP_QSOX_ON_QRZ";

/// Whether this contact is in the QRZ Logbook (sent from here, or found there).
pub fn was_sent(q: &crate::model::Qso) -> bool {
    q.details.adif.get(SENT_FIELD).is_some_and(|v| v.eq_ignore_ascii_case("Y"))
}

/// Mark a contact as in the QRZ Logbook, today.
pub fn mark_sent(q: &mut crate::model::Qso) {
    q.details.adif.insert(SENT_FIELD.into(), "Y".into());
    q.details.adif.insert("QRZCOM_QSO_UPLOAD_DATE".into(), chrono::Utc::now().format("%Y%m%d").to_string());
}

/// What the QRZ Logbook made of one contact sent to it.
#[derive(Debug, PartialEq)]
pub enum Inserted {
    /// Added to the logbook.
    Added,
    /// The logbook already had it.
    Already,
    /// Refused, for a reason that's only this contact's.
    Refused(String),
}

/// Read an INSERT reply. An error is one that every other contact would get too (the key, or
/// the logbook being for another callsign), so sending should stop.
fn inserted(reply: &str) -> Result<Inserted, String> {
    let result = reply_field(reply, "RESULT").unwrap_or_default();
    let reason = reply_field(reply, "REASON").unwrap_or_default();
    let lower = reason.to_ascii_lowercase();
    match result.as_str() {
        "OK" | "REPLACE" => Ok(Inserted::Added),
        _ if lower.contains("duplicate") => Ok(Inserted::Already),
        "AUTH" => Err("the QRZ Logbook didn't accept the API key: copy it again from the logbook's Settings".into()),
        _ if lower.contains("station_callsign") || lower.contains("api key") || lower.contains("invalid key") => {
            Err(format!("the QRZ Logbook refused it: {reason}"))
        }
        _ if reason.is_empty() => Ok(Inserted::Refused("refused, with no reason given".into())),
        _ => Ok(Inserted::Refused(reason)),
    }
}

/// Send one contact (an ADIF record) to the QRZ Logbook that `key` opens.
pub async fn insert(client: &reqwest::Client, key: &str, agent: &str, record: &str) -> Result<Inserted, String> {
    let reply = client
        .post(LOGBOOK_URL)
        .header(reqwest::header::USER_AGENT, agent)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form(&[("KEY", key.trim()), ("ACTION", "INSERT"), ("ADIF", record)]))
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("QRZ Logbook: {}", e.without_url()))?
        .text()
        .await
        .map_err(|e| format!("QRZ Logbook: {}", e.without_url()))?;
    inserted(&reply).map_err(|e| format!("QRZ Logbook: {e}"))
}

/// Every contact in the QRZ Logbook that `key` opens, as ADIF records marked as in the
/// logbook, with QRZ's confirmation where there is one.
pub async fn fetch_log(key: &str, agent: &str, progress: &(dyn Fn(String) + Send + Sync)) -> Result<Vec<crate::import::Record>, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Enter your QRZ Logbook API key in Settings".into());
    }
    let client = crate::http::client();
    let mut records = Vec::new();
    let mut after: u64 = 0;
    loop {
        progress(if records.is_empty() {
            "Downloading the QRZ Logbook…".into()
        } else {
            format!("Downloading the QRZ Logbook: {} contacts so far…", records.len())
        });
        let option = format!("ALL,MAX:{LOGBOOK_PAGE},AFTERLOGID:{after}");
        let reply = client
            .post(LOGBOOK_URL)
            .header(reqwest::header::USER_AGENT, agent)
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form(&[("KEY", key), ("ACTION", "FETCH"), ("OPTION", option.as_str())]))
            .timeout(std::time::Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| format!("QRZ Logbook: {}", e.without_url()))?
            .text()
            .await
            .map_err(|e| format!("QRZ Logbook: {}", e.without_url()))?;
        if reply_field(&reply, "RESULT").as_deref() != Some("OK") {
            let reason = reply_field(&reply, "REASON").unwrap_or_default();
            // Asking past the last record (after a full page) is answered with a
            // failure saying there's nothing more; any other failure is an error,
            // not the end of the log.
            let lower = reason.to_ascii_lowercase();
            if !records.is_empty() && (lower.is_empty() || lower.contains("no ") || lower.contains("not found")) {
                break;
            }
            let partial = if records.is_empty() { String::new() } else { format!(" after {} records", records.len()) };
            return Err(format!("QRZ Logbook{partial}: {}", if reason.is_empty() { "request refused" } else { &reason }));
        }
        let mut page = crate::import::parse(reply_field(&reply, "ADIF").unwrap_or_default().as_bytes());
        let last = page
            .iter()
            .filter_map(|r| r.get("APP_QRZLOG_LOGID")?.parse::<u64>().ok())
            .max();
        let full = page.len() >= LOGBOOK_PAGE;
        for r in &mut page {
            r.insert(ON_QRZ.into(), "Y".into());
            // What a logbook says was sent to LoTW is only what someone typed into it.
            r.remove("LOTW_QSL_SENT");
        }
        records.extend(page);
        match last {
            Some(id) if full && id >= after => after = id + 1,
            _ => break,
        }
    }
    Ok(records)
}

#[cfg(test)]
mod logbook_tests {
    use super::*;

    #[test]
    fn reads_insert_replies() {
        assert_eq!(inserted("RESULT=OK&LOGID=130877825&COUNT=1"), Ok(Inserted::Added));
        assert_eq!(
            inserted("RESULT=FAIL&REASON=Unable to add QSO to database: duplicate&EXTENDED="),
            Ok(Inserted::Already)
        );
        assert_eq!(inserted("RESULT=FAIL&REASON=missing band&EXTENDED="), Ok(Inserted::Refused("missing band".into())));
        assert!(inserted("RESULT=AUTH&REASON=invalid api key").unwrap_err().contains("API key"));
        assert!(inserted("RESULT=FAIL&REASON=wrong station_callsign for this logbook VK2YI").is_err());
    }

    #[test]
    fn reads_logbook_reply() {
        let reply = "RESULT=OK&COUNT=1&ADIF=&lt;call:6&gt;JA1ABC&lt;app_qrzlog_status:1&gt;C&lt;comment:4&gt;A&amp;B!&lt;eor&gt;&LOGIDS=12";
        assert_eq!(reply_field(reply, "RESULT").as_deref(), Some("OK"));
        assert_eq!(reply_field(reply, "LOGIDS").as_deref(), Some("12"));
        let recs = crate::import::parse(reply_field(reply, "ADIF").unwrap().as_bytes());
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0]["CALL"], "JA1ABC");
        assert_eq!(recs[0]["APP_QRZLOG_STATUS"], "C");
        assert_eq!(recs[0]["COMMENT"], "A&B!");
    }

    #[test]
    fn reads_url_encoded_reply() {
        let reply = "RESULT=OK&COUNT=1&ADIF=%3Ccall%3A4%3EW1AW%3Ceor%3E";
        let recs = crate::import::parse(reply_field(reply, "ADIF").unwrap().as_bytes());
        assert_eq!(recs[0]["CALL"], "W1AW");
    }

    #[test]
    fn percent_decoding_survives_non_ascii() {
        assert_eq!(percent_decode("5%é"), "5%é");
        assert_eq!(percent_decode("%3Ccall%3E"), "<call>");
    }
}
