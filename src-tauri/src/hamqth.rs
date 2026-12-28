//! HamQTH callsign lookups (hamqth.com): free with an account, and with the grid and address that a QRZ.com account
//! without an XML subscription doesn't give. Used on its own, or after QRZ.com for what it didn't find.

use crate::lock::LockExt;
use crate::qrz::{QrzInfo, tag};
use std::collections::HashMap;
use std::sync::Mutex;

const API_URL: &str = "https://www.hamqth.com/xml.php";
/// The program's name, as HamQTH asks lookups to give.
const PROGRAM: &str = "QSOXchange";

pub struct HamQth {
    /// The session (and the account it's for), and this run's lookups (`None`: HamQTH has no record). Held only to
    /// read or update them, never across a request.
    inner: Mutex<Inner>,
    client: reqwest::Client,
}

#[derive(Default)]
struct Inner {
    session: Option<(String, String, String)>,
    cache: HashMap<String, Option<QrzInfo>>,
}

impl Default for HamQth {
    fn default() -> Self {
        HamQth { inner: Mutex::default(), client: crate::http::client() }
    }
}

/// A HamQTH record, as QRZ.com's are kept: the name, city, state, country, grid, email and position.
fn parse_info(xml: &str) -> Option<QrzInfo> {
    let rec = tag(xml, "search")?;
    let get = |n: &str| tag(&rec, n).unwrap_or_default();
    // Its full name if given (adr_name), else the name it goes by (nick).
    let name = Some(get("adr_name")).filter(|n| !n.is_empty()).unwrap_or_else(|| get("nick"));
    let city = Some(get("adr_city")).filter(|c| !c.is_empty()).unwrap_or_else(|| get("qth"));
    Some(QrzInfo {
        call: get("callsign").to_ascii_uppercase(),
        name,
        city,
        state: get("us_state"),
        country: get("country"),
        grid: get("grid").to_ascii_uppercase(),
        email: get("email"),
        lat: get("latitude").parse().ok(),
        lon: get("longitude").parse().ok(),
    })
}

/// The error HamQTH sent, if any.
fn error(xml: &str) -> Option<String> {
    tag(xml, "error").filter(|e| !e.is_empty())
}

impl HamQth {
    async fn get(&self, params: &[(&str, &str)]) -> Result<String, String> {
        let resp = self
            .client
            .get(API_URL)
            .query(params)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| format!("HamQTH: {}", e.without_url()))?;
        resp.text().await.map_err(|e| format!("HamQTH: {}", e.without_url()))
    }

    async fn login(&self, user: &str, password: &str) -> Result<String, String> {
        if user.trim().is_empty() || password.is_empty() {
            return Err("Enter your HamQTH user name and password in Settings".into());
        }
        let xml = self.get(&[("u", user.trim()), ("p", password)]).await?;
        match tag(&xml, "session_id") {
            Some(id) if !id.is_empty() => {
                self.inner.guard().session = Some((user.to_string(), password.to_string(), id.clone()));
                Ok(id)
            }
            _ => Err(format!("HamQTH login failed: {}", error(&xml).unwrap_or_else(|| "no session returned".into()))),
        }
    }

    /// Log in, to check the settings.
    pub async fn test(&self, user: &str, password: &str) -> Result<String, String> {
        self.inner.guard().cache.clear();
        self.login(user, password).await.map(|_| "Logged in to HamQTH".into())
    }

    /// `call`'s record, or None if HamQTH has none.
    pub async fn lookup(&self, user: &str, password: &str, call: &str) -> Result<Option<QrzInfo>, String> {
        let call = call.trim().to_ascii_uppercase();
        if let Some(hit) = self.inner.guard().cache.get(&call) {
            return Ok(hit.clone());
        }
        for attempt in 0..2 {
            let held = match &self.inner.guard().session {
                Some((u, p, id)) if u == user && p == password => Some(id.clone()),
                _ => None,
            };
            let id = match held {
                Some(id) => id,
                None => self.login(user, password).await?,
            };
            let xml = self.get(&[("id", id.as_str()), ("callsign", call.as_str()), ("prg", PROGRAM)]).await?;
            if let Some(info) = parse_info(&xml) {
                self.inner.guard().cache.insert(call, Some(info.clone()));
                return Ok(Some(info));
            }
            let err = error(&xml).unwrap_or_default();
            if err.to_ascii_lowercase().contains("not found") {
                self.inner.guard().cache.insert(call, None);
                return Ok(None);
            }
            // A session HamQTH has let lapse (they last an hour): log in again, once.
            if attempt == 0 && err.to_ascii_lowercase().contains("session") {
                self.inner.guard().session = None;
                continue;
            }
            return Err(format!("HamQTH: {}", if err.is_empty() { "unexpected reply" } else { &err }));
        }
        Err("HamQTH: couldn't log in again".into())
    }
}

/// QRZ.com's record with HamQTH's filling what it left blank (a QRZ.com account without the XML subscription gives
/// the name and country only), or HamQTH's alone.
pub fn merge(qrz: Option<QrzInfo>, hamqth: Option<QrzInfo>) -> Option<QrzInfo> {
    match (qrz, hamqth) {
        (Some(mut q), Some(h)) => {
            for (mine, theirs) in [
                (&mut q.name, h.name),
                (&mut q.city, h.city),
                (&mut q.state, h.state),
                (&mut q.country, h.country),
                (&mut q.grid, h.grid),
                (&mut q.email, h.email),
            ] {
                if mine.trim().is_empty() {
                    *mine = theirs;
                }
            }
            if q.lat.is_none() || q.lon.is_none() {
                q.lat = h.lat;
                q.lon = h.lon;
            }
            Some(q)
        }
        (q, h) => q.or(h),
    }
}

/// Whether HamQTH is worth asking after QRZ.com: it found nothing, or nothing of where the station is.
pub fn wanted_after(qrz: &Option<QrzInfo>) -> bool {
    qrz.as_ref().is_none_or(|q| q.grid.trim().is_empty() || q.city.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK1RR: &str = r#"<?xml version="1.0"?>
<HamQTH version="2.8" xmlns="https://www.hamqth.com">
<search>
<callsign>ok1rr</callsign><nick>Martin</nick><qth>Praha</qth><country>Czech Republic</country>
<grid>jo70fb</grid><adr_name>Martin Huml</adr_name><adr_city>Praha &amp; okoli</adr_city>
<email>ok1rr@example.org</email><latitude>50.05</latitude><longitude>14.46</longitude>
</search>
</HamQTH>"#;

    #[test]
    fn reads_a_record() {
        let i = parse_info(OK1RR).unwrap();
        assert_eq!((i.call.as_str(), i.name.as_str(), i.city.as_str()), ("OK1RR", "Martin Huml", "Praha & okoli"));
        assert_eq!((i.grid.as_str(), i.lat, i.lon), ("JO70FB", Some(50.05), Some(14.46)));
    }

    #[test]
    fn says_what_went_wrong() {
        let xml = r#"<HamQTH version="2.8"><session><error>Session does not exist or expired</error></session></HamQTH>"#;
        assert!(parse_info(xml).is_none());
        assert_eq!(error(xml).as_deref(), Some("Session does not exist or expired"));
        assert_eq!(error("<HamQTH><session><session_id>abc</session_id></session></HamQTH>"), None);
    }

    #[test]
    fn fills_what_qrz_left_blank() {
        let qrz = QrzInfo { call: "OK1RR".into(), name: "Martin H".into(), country: "Czech Republic".into(), ..Default::default() };
        let m = merge(Some(qrz.clone()), parse_info(OK1RR)).unwrap();
        assert_eq!(m.name, "Martin H", "QRZ.com's kept");
        assert_eq!((m.grid.as_str(), m.city.as_str(), m.lat), ("JO70FB", "Praha & okoli", Some(50.05)), "HamQTH's for the blanks");
        assert!(wanted_after(&Some(qrz)));
        assert!(!wanted_after(&Some(m)));
        assert!(wanted_after(&None));
        assert_eq!(merge(None, None).map(|i| i.call), None);
    }
}
