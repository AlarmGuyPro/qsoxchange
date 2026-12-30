//! The lightning relay for QSOXchange's storm watch: Blitzortung.org's strikes near a station.
//!
//! Blitzortung's terms ask that apps don't fetch its data from its own servers, so this sits between: it takes in the
//! feed Blitzortung gives approved projects, keeps only the last 15 minutes of strikes, in memory, and answers each
//! QSOXchange's one question, "any strikes within N km of this point?". There's no bulk download and a limit on how
//! often one address may ask, so the data can't be scraped or served again from here. The data stays Blitzortung.org's
//! and its contributors', under CC BY-SA 4.0, and is credited in QSOXchange wherever it's shown.
//!
//! Settings (environment):
//! - `QSOX_STRIKES_ADDR`: address and port to listen on (default 0.0.0.0:8081).
//! - `QSOX_STRIKES_FEED`: the feed's address (ws:// or wss://), as Blitzortung gives it. None: nothing comes in.
//! - `QSOX_STRIKES_FEED_HELLO`: a message to send when the feed connects, if it wants one.
//! - `QSOX_STRIKES_PER_MINUTE`: questions from one address in a minute (default 20).
//! - `QSOX_STRIKES_PER_SECOND`: questions from everyone together in a second (default 50), so many addresses at once
//!   (a botnet, say) can't keep it busy.
//! - `QSOX_STRIKES_TRUST_PROXY`: take the asker's address from the proxy's `X-Forwarded-For` (default 1).
//! - `QSOX_STRIKES_PATH`: the path the strikes are asked at (default `/strikes`): one hard to guess keeps casual
//!   probing away, on the usual port, so it still works on networks that allow only 443.

use axum::Router;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a strike is kept: QSOXchange looks at the last 15 minutes.
const KEEP_MS: i64 = 15 * 60_000;
/// The most kept at once: a busy storm season worldwide, with room to spare.
const MAX_KEPT: usize = 300_000;
/// The furthest a question may reach, and the most strikes in an answer (the nearest first).
const MAX_RADIUS_KM: f64 = 100.0;
const MAX_ANSWER: usize = 500;
const EARTH_RADIUS_KM: f64 = 6371.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct Strike {
    /// Milliseconds since 1970 (UTC).
    time: i64,
    lat: f64,
    lon: f64,
}

/// A strike as the feed gives it: a time in seconds, milliseconds or nanoseconds, and a position.
#[derive(Deserialize)]
struct Incoming {
    time: f64,
    lat: f64,
    lon: f64,
}

fn millis(t: f64) -> i64 {
    match t {
        t if t > 1e17 => (t / 1e6) as i64,
        t if t > 1e11 => t as i64,
        t => (t * 1000.0) as i64,
    }
}

/// The strikes in one message from the feed: one object, or a list of them. Anything else is passed over.
fn read_feed(text: &str) -> Vec<Strike> {
    let parsed: Vec<Incoming> = match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Array(a)) => a.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        Ok(v) => serde_json::from_value(v).ok().into_iter().collect(),
        Err(_) => Vec::new(),
    };
    parsed
        .into_iter()
        .filter(|s| (-90.0..=90.0).contains(&s.lat) && (-180.0..=180.0).contains(&s.lon))
        .map(|s| Strike { time: millis(s.time), lat: s.lat, lon: s.lon })
        .collect()
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn distance_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().asin()
}

/// The strikes of the last 15 minutes, oldest first.
#[derive(Default)]
struct Store {
    strikes: VecDeque<Strike>,
}

impl Store {
    fn add(&mut self, new: impl IntoIterator<Item = Strike>, now: i64) {
        for s in new {
            if s.time > now - KEEP_MS && s.time <= now + 60_000 {
                self.strikes.push_back(s);
            }
        }
        self.prune(now);
    }

    fn prune(&mut self, now: i64) {
        while self.strikes.front().is_some_and(|s| s.time <= now - KEEP_MS) || self.strikes.len() > MAX_KEPT {
            self.strikes.pop_front();
        }
    }

    /// Those within `radius_km` of a point, the nearest first, at most MAX_ANSWER.
    fn near(&self, lat: f64, lon: f64, radius_km: f64, now: i64) -> Vec<Strike> {
        // A quick box around the point first (a degree of latitude is 111 km; of longitude, less towards the poles), so
        // only the few strikes inside it have their distance worked out: a busy season worldwide can be 300,000.
        let dlat = radius_km / 111.0;
        let dlon = (radius_km / (111.0 * lat.to_radians().cos().abs().max(0.01))).min(180.0);
        let in_box = |s: &&Strike| {
            (s.lat - lat).abs() <= dlat && {
                let d = (s.lon - lon).abs();
                d.min(360.0 - d) <= dlon
            }
        };
        let mut found: Vec<(f64, Strike)> = self
            .strikes
            .iter()
            .filter(in_box)
            .filter(|s| s.time > now - KEEP_MS)
            .map(|s| (distance_km(lat, lon, s.lat, s.lon), *s))
            .filter(|(km, _)| *km <= radius_km)
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().take(MAX_ANSWER).map(|(_, s)| s).collect()
    }
}

/// Questions from each address in the last minute, and from everyone in the last second.
struct Limits {
    per_minute: usize,
    asked: HashMap<IpAddr, VecDeque<Instant>>,
    per_second: usize,
    everyone: VecDeque<Instant>,
}

impl Limits {
    fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        while self.everyone.front().is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1)) {
            self.everyone.pop_front();
        }
        if self.everyone.len() >= self.per_second {
            return false;
        }
        let times = self.asked.entry(ip).or_default();
        while times.front().is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60)) {
            times.pop_front();
        }
        if times.len() >= self.per_minute {
            return false;
        }
        times.push_back(now);
        self.everyone.push_back(now);
        // Addresses not heard from in a minute are forgotten, so the map doesn't grow.
        if self.asked.len() > 10_000 {
            self.asked.retain(|_, t| t.back().is_some_and(|l| now.duration_since(*l) < Duration::from_secs(60)));
        }
        true
    }
}

struct App {
    store: Mutex<Store>,
    limits: Mutex<Limits>,
    trust_proxy: bool,
    feed_connected: std::sync::atomic::AtomicBool,
}

#[derive(Deserialize)]
struct Ask {
    lat: f64,
    lon: f64,
    radius: Option<f64>,
}

/// The asker's address: the one the proxy (Caddy) puts last in `X-Forwarded-For` when it's trusted.
fn client_ip(headers: &HeaderMap, peer: SocketAddr, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok())
    {
        return ip;
    }
    peer.ip()
}

async fn strikes(
    State(app): State<Arc<App>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(ask): Query<Ask>,
) -> axum::response::Response {
    let ip = client_ip(&headers, peer, app.trust_proxy);
    if !app.limits.lock().unwrap_or_else(|e| e.into_inner()).allow(ip, Instant::now()) {
        return (StatusCode::TOO_MANY_REQUESTS, "Too many questions from here: once every few minutes is plenty").into_response();
    }
    if !(-90.0..=90.0).contains(&ask.lat) || !(-180.0..=180.0).contains(&ask.lon) {
        return (StatusCode::BAD_REQUEST, "lat and lon are a position in degrees").into_response();
    }
    let radius = ask.radius.unwrap_or(30.0).clamp(1.0, MAX_RADIUS_KM);
    let found = app.store.lock().unwrap_or_else(|e| e.into_inner()).near(ask.lat, ask.lon, radius, now_ms());
    Json(found).into_response()
}

async fn health(State(app): State<Arc<App>>) -> String {
    let kept = app.store.lock().unwrap_or_else(|e| e.into_inner()).strikes.len();
    let feed = if app.feed_connected.load(std::sync::atomic::Ordering::Relaxed) { "connected" } else { "not connected" };
    format!("ok: {kept} strikes kept, feed {feed}")
}

/// Take in the feed, again and again: when it drops, wait (longer each time, up to a minute) and connect again.
async fn feed(app: Arc<App>, url: String, hello: Option<String>) {
    let mut wait = Duration::from_secs(2);
    loop {
        match tokio_tungstenite::connect_async(url.as_str()).await {
            Ok((mut ws, _)) => {
                eprintln!("Feed connected");
                app.feed_connected.store(true, std::sync::atomic::Ordering::Relaxed);
                wait = Duration::from_secs(2);
                if let Some(h) = &hello {
                    let _ = ws.send(tokio_tungstenite::tungstenite::Message::text(h.clone())).await;
                }
                while let Some(Ok(msg)) = ws.next().await {
                    if let Ok(text) = msg.to_text() {
                        let got = read_feed(text);
                        if !got.is_empty() {
                            app.store.lock().unwrap_or_else(|e| e.into_inner()).add(got, now_ms());
                        }
                    }
                }
                app.feed_connected.store(false, std::sync::atomic::Ordering::Relaxed);
                eprintln!("Feed closed: connecting again in {}s", wait.as_secs());
            }
            Err(e) => eprintln!("Feed didn't connect ({e}): trying again in {}s", wait.as_secs()),
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

/// The path the strikes are asked at: as set (a leading `/` added if it's missing), or `/strikes`. Only letters, digits,
/// `-` and `_` after the slash, so it can't be mistaken for a route pattern.
fn strikes_path(set: Option<String>) -> String {
    let p = set.unwrap_or_default();
    let p = p.trim().trim_start_matches('/');
    if !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        format!("/{p}")
    } else {
        "/strikes".into()
    }
}

#[tokio::main]
async fn main() {
    let addr = std::env::var("QSOX_STRIKES_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".into());
    let per_minute = std::env::var("QSOX_STRIKES_PER_MINUTE").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    let per_second = std::env::var("QSOX_STRIKES_PER_SECOND").ok().and_then(|v| v.parse().ok()).unwrap_or(50);
    let trust_proxy = std::env::var("QSOX_STRIKES_TRUST_PROXY").map(|v| v != "0").unwrap_or(true);
    let app = Arc::new(App {
        store: Mutex::new(Store::default()),
        limits: Mutex::new(Limits { per_minute, asked: HashMap::new(), per_second, everyone: VecDeque::new() }),
        trust_proxy,
        feed_connected: false.into(),
    });
    match std::env::var("QSOX_STRIKES_FEED") {
        Ok(url) if !url.trim().is_empty() => {
            tokio::spawn(feed(app.clone(), url.trim().to_string(), std::env::var("QSOX_STRIKES_FEED_HELLO").ok()));
        }
        _ => eprintln!("No QSOX_STRIKES_FEED: nothing comes in, so every answer is empty"),
    }
    // Strikes older than 15 minutes go, even when no new ones come in.
    let pruning = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            pruning.store.lock().unwrap_or_else(|e| e.into_inner()).prune(now_ms());
        }
    });
    let path = strikes_path(std::env::var("QSOX_STRIKES_PATH").ok());
    eprintln!("Strikes asked at {path}");
    let router = Router::new().route(&path, get(strikes)).route("/health", get(health)).with_state(app);
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("can't listen there");
    eprintln!("Listening on {addr}");
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("the server stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feed_one_strike_or_a_list_in_any_time_unit() {
        let one = read_feed(r#"{"time":1798600000000000000,"lat":-35.0,"lon":138.6,"pol":1}"#);
        assert_eq!(one, vec![Strike { time: 1_798_600_000_000, lat: -35.0, lon: 138.6 }]);
        let list = read_feed(r#"[{"time":1798600000,"lat":10,"lon":20},{"time":1798600000000,"lat":95,"lon":0},{"x":1}]"#);
        assert_eq!(list.len(), 1, "an impossible latitude and a stranger are passed over");
        assert!(read_feed("not json").is_empty());
    }

    #[test]
    fn only_the_last_15_minutes_and_the_nearest_first() {
        let now = 1_798_600_000_000;
        let mut store = Store::default();
        store.add(
            [
                Strike { time: now - 60_000, lat: -35.2, lon: 138.6 },     // 22 km S
                Strike { time: now - 120_000, lat: -35.05, lon: 138.6 },   // 6 km S
                Strike { time: now - 20 * 60_000, lat: -35.0, lon: 138.6 }, // too old: not kept
                Strike { time: now, lat: -36.0, lon: 138.6 },              // 111 km: kept, not near
            ],
            now,
        );
        assert_eq!(store.strikes.len(), 3);
        let near = store.near(-35.0, 138.6, 30.0, now);
        assert_eq!(near.len(), 2);
        assert!(near[0].lat > near[1].lat, "the nearest first");
        store.prune(now + KEEP_MS);
        assert!(store.near(-35.0, 138.6, 30.0, now + KEEP_MS).is_empty(), "gone after 15 minutes");
    }

    #[test]
    fn each_address_asks_only_so_often() {
        let mut limits = Limits { per_minute: 3, asked: HashMap::new(), per_second: 100, everyone: VecDeque::new() };
        let ip: IpAddr = "203.0.113.9".parse().unwrap();
        let other: IpAddr = "203.0.113.10".parse().unwrap();
        let t = Instant::now();
        assert!((0..3).all(|_| limits.allow(ip, t)));
        assert!(!limits.allow(ip, t), "the fourth in a minute is refused");
        assert!(limits.allow(other, t), "another address isn't held up");
        assert!(limits.allow(ip, t + Duration::from_secs(61)), "a minute later it can ask again");
    }

    #[test]
    fn the_path_as_set_or_strikes() {
        assert_eq!(strikes_path(None), "/strikes");
        assert_eq!(strikes_path(Some("strikes-7f3k9".into())), "/strikes-7f3k9");
        assert_eq!(strikes_path(Some("/strikes-7f3k9".into())), "/strikes-7f3k9");
        assert_eq!(strikes_path(Some("/a/{b}".into())), "/strikes", "anything but a plain name falls back");
    }

    #[test]
    fn everyone_together_asks_only_so_often() {
        let mut limits = Limits { per_minute: 20, asked: HashMap::new(), per_second: 3, everyone: VecDeque::new() };
        let t = Instant::now();
        for i in 0..3u8 {
            assert!(limits.allow(IpAddr::from([203, 0, 113, i]), t));
        }
        assert!(!limits.allow(IpAddr::from([203, 0, 113, 9]), t), "a fourth address in the same second waits");
        assert!(limits.allow(IpAddr::from([203, 0, 113, 9]), t + Duration::from_secs(1)));
    }

    #[test]
    fn the_box_finds_the_same_strikes_as_the_distance() {
        let now = 1_798_600_000_000;
        let mut store = Store::default();
        // A ring of strikes at 10 to 60 km around Adelaide, and some across the date line from Fiji.
        let mut all = Vec::new();
        for km in [10.0, 25.0, 29.0, 31.0, 60.0] {
            for b in 0..8 {
                let a = (b as f64) * std::f64::consts::FRAC_PI_4;
                all.push(Strike { time: now - 60_000, lat: -34.93 + km / 111.0 * a.cos(), lon: 138.6 + km / 91.0 * a.sin() });
            }
        }
        all.push(Strike { time: now - 60_000, lat: -17.7, lon: -179.9 });
        store.add(all.clone(), now);
        let near = store.near(-34.93, 138.6, 30.0, now);
        let by_distance = all.iter().filter(|s| distance_km(-34.93, 138.6, s.lat, s.lon) <= 30.0).count();
        assert_eq!(near.len(), by_distance);
        assert_eq!(store.near(-17.7, 179.95, 30.0, now).len(), 1, "across the date line");
    }
}
