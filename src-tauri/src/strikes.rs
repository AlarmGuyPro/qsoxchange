//! Lightning detected near you, for the storm watch: strikes within a set distance of your position in the last
//! minutes, how far and which way the nearest is, and whether they're getting closer. From Blitzortung.org, the
//! volunteer lightning network.
//!
//! Blitzortung's terms ask that apps don't fetch its data from its own servers, so QSOXchange asks its own relay
//! (lightning-relay/, beside the chat server), which takes in Blitzortung's feed and keeps the last 15 minutes. The
//! data is Blitzortung.org's and its contributors', under CC BY-SA 4.0, and is credited wherever it's shown.
//!
//! Switched off until Blitzortung has agreed to QSOXchange using its data, as its terms ask (a request has gone to
//! it): until then nothing is asked, and the storm watch warns from the forecast alone. When it says yes, this is the
//! one switch (with LIGHTNING_ALLOWED in src/lib/lightning.ts), and STRIKES_URL is the relay's address.
//!
//! The relay answers with a JSON list of `{"time", "lat", "lon"}`, the time in Unix seconds, milliseconds or
//! nanoseconds.

use serde::{Deserialize, Serialize};

/// Off until Blitzortung has approved QSOXchange using its strike data.
pub const STRIKES_ALLOWED: bool = false;
/// Where the strikes near a position are read: QSOXchange's own relay (lightning-relay/), with its hard-to-guess path.
/// It's not written here: the release build is given it (the QSOX_STRIKES_URL secret, in release.yml), so it stays out
/// of the source and the pull requests. A build without it has none, and lightning stays off.
const STRIKES_URL: &str = match option_env!("QSOX_STRIKES_URL") {
    Some(url) => url,
    None => "",
};

/// The address asked, with `lat`, `lon` and `radius_km`. In a debug (test) build, `QSOXCHANGE_TEST_STRIKES` points
/// it at a stand-in, so tests never touch the real network.
fn url(lat: f64, lon: f64, radius_km: f64) -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("QSOXCHANGE_TEST_STRIKES") {
        return Some(format!("{}?lat={lat:.3}&lon={lon:.3}&radius={radius_km:.0}", base.trim_end_matches('/')));
    }
    (!STRIKES_URL.is_empty()).then(|| format!("{STRIKES_URL}?lat={lat:.3}&lon={lon:.3}&radius={radius_km:.0}"))
}

#[derive(Deserialize)]
struct Strike {
    time: f64,
    lat: f64,
    lon: f64,
}

/// The lightning near you: the nearest strike's distance and direction (from you to it), how long ago, how many
/// within the distance in the last minutes looked at, and whether they're getting closer (the latest five minutes'
/// nearest against the minutes before; None when there's nothing to compare).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Near {
    pub km: f64,
    pub bearing: f64,
    pub compass: &'static str,
    pub minutes_ago: i64,
    pub count: usize,
    pub closing: Option<bool>,
}

/// The direction from one position to another, in degrees from north.
fn bearing(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dl = (lon2 - lon1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

fn compass(degrees: f64) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((degrees.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// A strike's time in milliseconds, whatever unit it came in.
fn millis(t: f64) -> i64 {
    match t {
        t if t > 1e17 => (t / 1e6) as i64, // nanoseconds
        t if t > 1e11 => t as i64,         // milliseconds
        t => (t * 1000.0) as i64,          // seconds
    }
}

/// What the strikes say near `lat`, `lon`: those within `radius_km` in the last `minutes` before `now` (ms).
fn summarise(strikes: &[Strike], lat: f64, lon: f64, radius_km: f64, now: i64, minutes: i64) -> Option<Near> {
    let since = now - minutes * 60_000;
    let recent = now - 5 * 60_000;
    let near: Vec<(f64, i64, &Strike)> = strikes
        .iter()
        .map(|s| (crate::geo::distance_between(lat, lon, s.lat, s.lon), millis(s.time), s))
        .filter(|(km, t, _)| *km <= radius_km && *t >= since && *t <= now + 60_000)
        .collect();
    let (km, t, s) = near.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    let nearest = |from: i64, to: i64| near.iter().filter(|(_, t, _)| *t >= from && *t < to).map(|n| n.0).min_by(f64::total_cmp);
    let closing = match (nearest(recent, now + 60_000), nearest(since, recent)) {
        (Some(now_km), Some(before_km)) => Some(now_km < before_km - 1.0),
        _ => None,
    };
    let bearing = bearing(lat, lon, s.lat, s.lon);
    Some(Near {
        km: (km * 10.0).round() / 10.0,
        bearing: bearing.round(),
        compass: compass(bearing),
        minutes_ago: ((now - t) / 60_000).max(0),
        count: near.len(),
        closing,
    })
}

/// The lightning within `radius_km` of `lat`, `lon` in the last 15 minutes, or None when there's none. An error
/// while it's switched off (nothing is asked of Blitzortung), or when the strikes can't be read.
pub async fn near(lat: f64, lon: f64, radius_km: f64) -> Result<Option<Near>, String> {
    let test = cfg!(debug_assertions) && std::env::var("QSOXCHANGE_TEST_STRIKES").is_ok();
    if !STRIKES_ALLOWED && !test {
        return Err("Lightning near you is waiting on Blitzortung's agreement: the storm watch warns from the forecast for now".into());
    }
    let Some(url) = url(lat, lon, radius_km) else {
        return Err("No address for the lightning data yet".into());
    };
    let text = crate::commands::shared_http()
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe("the lightning relay", e))?
        .text()
        .await
        .map_err(|e| crate::http::describe("the lightning relay", e))?;
    let strikes: Vec<Strike> = serde_json::from_str(&text).map_err(|_| "The lightning data came in an unexpected shape".to_string())?;
    Ok(summarise(&strikes, lat, lon, radius_km.clamp(5.0, 100.0), chrono::Utc::now().timestamp_millis(), 15))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strike(km_north: f64, km_east: f64, minutes_ago: i64, now: i64) -> Strike {
        // About 111 km to a degree of latitude; longitude scaled for -35°.
        Strike { time: ((now - minutes_ago * 60_000) * 1_000_000) as f64, lat: -35.0 + km_north / 111.0, lon: 138.6 + km_east / 91.0 }
    }

    #[test]
    fn switched_off_asks_nothing() {
        assert!(!STRIKES_ALLOWED);
        assert!(option_env!("QSOX_STRIKES_URL").is_some() || STRIKES_URL.is_empty(), "no address unless the build is given one");
    }

    #[test]
    fn the_nearest_strike_its_direction_and_whether_they_re_closing() {
        let now = 1_798_600_000_000;
        let strikes = [
            strike(-20.0, -20.0, 12, now), // 28 km SW, 12 minutes ago
            strike(-12.0, -12.0, 2, now),  // 17 km SW, 2 minutes ago: the nearest, and nearer than before
            strike(40.0, 0.0, 1, now),     // 40 km N: beyond 30
            strike(-5.0, 0.0, 40, now),    // near, but 40 minutes ago
        ];
        let n = summarise(&strikes, -35.0, 138.6, 30.0, now, 15).unwrap();
        assert!((n.km - 17.0).abs() < 1.0, "{n:?}");
        assert_eq!((n.compass, n.minutes_ago, n.count, n.closing), ("SW", 2, 2, Some(true)));
        assert!(summarise(&strikes[2..3], -35.0, 138.6, 30.0, now, 15).is_none(), "none within the distance");
    }

    #[test]
    fn times_in_any_unit_and_bearings() {
        assert_eq!(millis(1_798_600_000.0), 1_798_600_000_000);
        assert_eq!(millis(1_798_600_000_000.0), 1_798_600_000_000);
        assert_eq!(millis(1_798_600_000_000_000_000.0), 1_798_600_000_000);
        assert_eq!(compass(bearing(0.0, 0.0, 1.0, 0.0)), "N");
        assert_eq!(compass(bearing(0.0, 0.0, 0.0, 1.0)), "E");
        assert_eq!(compass(bearing(0.0, 0.0, -1.0, -1.0)), "SW");
    }

    #[test]
    fn read_from_a_stand_in_server_never_the_real_one() {
        use std::io::{Read, Write};
        // A stand-in for the lightning data, on this computer: one strike 17 km SW, a minute ago.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let now = chrono::Utc::now().timestamp_millis();
        let body = format!(r#"[{{"time":{},"lat":{},"lon":{}}}]"#, (now - 60_000) * 1_000_000, -35.0 - 12.0 / 111.0, 138.6 - 12.0 / 91.0);
        let asked = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = [0u8; 2048];
            let n = s.read(&mut req).unwrap();
            let line = String::from_utf8_lossy(&req[..n]).lines().next().unwrap_or_default().to_string();
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            line
        });
        // SAFETY: only this test reads the variable, and it's set before the request.
        unsafe { std::env::set_var("QSOXCHANGE_TEST_STRIKES", format!("http://127.0.0.1:{port}/strikes")) };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let near = rt.block_on(super::near(-35.0, 138.6, 30.0)).unwrap().unwrap();
        unsafe { std::env::remove_var("QSOXCHANGE_TEST_STRIKES") };
        assert!(asked.join().unwrap().starts_with("GET /strikes?lat=-35.000&lon=138.600&radius=30"));
        assert_eq!((near.compass, near.minutes_ago, near.count), ("SW", 1, 1));
        assert!((near.km - 17.0).abs() < 1.0);
    }
}
