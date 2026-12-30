//! The weather where you're operating, for the field view's WEATHER: now, and the next six hours' rain and storms
//! (a storm is what ends an activation). From Open-Meteo, which needs no key.
//!
//! And the storm watch: a thunderstorm or a strong gust coming at your position (the station's grid square, or the
//! phone's), from Open-Meteo's forecast in 15-minute steps, for a warning before it arrives. It's a forecast, not
//! lightning seen: strikes detected near you are a later step, from a lightning network that allows it.

use serde::{Deserialize, Serialize};

const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    #[serde(default)]
    hourly: Option<Hourly>,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: u32,
    wind_speed_10m: f64,
    wind_direction_10m: f64,
    wind_gusts_10m: f64,
}

#[derive(Deserialize)]
struct Hourly {
    /// Local times, "2026-12-27T14:00".
    time: Vec<String>,
    precipitation_probability: Vec<Option<u32>>,
    weather_code: Vec<Option<u32>>,
}

/// The weather at a position, said in a line: "29°C (feels 33), drizzle, wind NE 2 km/h gusting 18; rain likely (71%)
/// by 16:00".
pub async fn at(latitude: f64, longitude: f64) -> Result<String, String> {
    let url = format!(
        "{FORECAST_URL}?latitude={latitude:.3}&longitude={longitude:.3}&current=temperature_2m,apparent_temperature,weather_code,\
         wind_speed_10m,wind_direction_10m,wind_gusts_10m&hourly=precipitation_probability,weather_code&forecast_hours=6&timezone=auto"
    );
    let text = crate::commands::shared_http()
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe("Open-Meteo", e))?
        .text()
        .await
        .map_err(|e| crate::http::describe("Open-Meteo", e))?;
    let f: Forecast = serde_json::from_str(&text).map_err(|_| "Open-Meteo sent something unexpected".to_string())?;
    Ok(describe(&f))
}

fn describe(f: &Forecast) -> String {
    let c = &f.current;
    let mut out = format!(
        "{:.0}°C (feels {:.0}), {}, wind {} {:.0} km/h",
        c.temperature_2m,
        c.apparent_temperature,
        sky(c.weather_code),
        compass(c.wind_direction_10m),
        c.wind_speed_10m
    );
    if c.wind_gusts_10m >= c.wind_speed_10m + 10.0 {
        out.push_str(&format!(" gusting {:.0}", c.wind_gusts_10m));
    }
    if let Some(h) = &f.hourly {
        let at = |i: usize| h.time.get(i).map(|t| t.get(11..16).unwrap_or(t).to_string()).unwrap_or_default();
        // Storms first: they're what sends you home.
        if let Some(i) = h.weather_code.iter().position(|w| w.is_some_and(|w| w >= 95)) {
            out.push_str(&format!("; ⚡ thunderstorms possible {}", if i == 0 { "now".into() } else { format!("from {}", at(i)) }));
        } else if let Some((i, p)) = h.precipitation_probability.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p))).max_by_key(|(_, p)| *p)
            && p >= 30
        {
            let likely = if p >= 60 { "likely" } else { "possible" };
            out.push_str(&format!("; rain {likely} ({p}%) {}", if i == 0 { "now".into() } else { format!("by {}", at(i)) }));
        } else {
            out.push_str("; no rain in the next six hours");
        }
    }
    out
}

#[derive(Deserialize)]
struct Steps {
    minutely_15: Quarter,
}

#[derive(Deserialize)]
struct Quarter {
    /// Unix seconds (UTC), each 15 minutes.
    time: Vec<i64>,
    weather_code: Vec<Option<u32>>,
    wind_gusts_10m: Vec<Option<f64>>,
}

/// Something coming at your position: when (Unix seconds, UTC) and how strong (a gust's km/h; a storm's WMO code:
/// 95 thunderstorm, 96 and 99 with hail).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Coming {
    pub at: i64,
    pub value: f64,
}

/// What the storm watch found in the hours looked at: the first thunderstorm, and the first gust at or over the limit.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Watch {
    pub storm: Option<Coming>,
    pub gust: Option<Coming>,
}

/// Look `hours` ahead (1 to 6) at `latitude`, `longitude` for a thunderstorm, and for a gust of `gust_kmh` or more.
pub async fn watch(latitude: f64, longitude: f64, hours: u32, gust_kmh: f64) -> Result<Watch, String> {
    // A debug (test) build only: `QSOXCHANGE_TEST_STORM=5` makes a thunderstorm due 5 minutes after QSOXchange
    // started, coming nearer as a real one would, so the warning and protecting the station can be tried without
    // waiting for one. Release builds never read it.
    #[cfg(debug_assertions)]
    if let Some(minutes) = std::env::var("QSOXCHANGE_TEST_STORM").ok().and_then(|m| m.trim().parse::<i64>().ok()) {
        static DUE: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
        let at = *DUE.get_or_init(|| chrono::Utc::now().timestamp() + minutes * 60);
        return Ok(Watch { storm: Some(Coming { at, value: 95.0 }), gust: None });
    }
    let steps = hours.clamp(1, 6) * 4;
    let url = format!(
        "{FORECAST_URL}?latitude={latitude:.3}&longitude={longitude:.3}&minutely_15=weather_code,wind_gusts_10m\
         &forecast_minutely_15={steps}&timeformat=unixtime&timezone=GMT"
    );
    let text = crate::commands::shared_http()
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::http::describe("Open-Meteo", e))?
        .text()
        .await
        .map_err(|e| crate::http::describe("Open-Meteo", e))?;
    let s: Steps = serde_json::from_str(&text).map_err(|_| "Open-Meteo sent something unexpected".to_string())?;
    Ok(found(&s.minutely_15, gust_kmh))
}

fn found(q: &Quarter, gust_kmh: f64) -> Watch {
    let storm = q
        .weather_code
        .iter()
        .zip(&q.time)
        .find_map(|(w, t)| w.filter(|w| *w >= 95).map(|w| Coming { at: *t, value: w as f64 }));
    let gust = q
        .wind_gusts_10m
        .iter()
        .zip(&q.time)
        .find_map(|(g, t)| g.filter(|g| *g >= gust_kmh).map(|g| Coming { at: *t, value: g.round() }));
    Watch { storm, gust }
}

/// A WMO weather code in words.
fn sky(code: u32) -> &'static str {
    match code {
        0 => "clear",
        1 => "mostly clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61 | 63 | 66 | 80 | 81 => "rain",
        65 | 67 | 82 => "heavy rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "thunderstorms",
        _ => "unsettled",
    }
}

/// Where the wind comes from, as a compass point.
fn compass(degrees: f64) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((degrees.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forecast(text: &str) -> Forecast {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn the_weather_in_a_line() {
        let f = forecast(
            r#"{"current":{"temperature_2m":29.0,"apparent_temperature":33.1,"weather_code":51,"cloud_cover":26,"wind_speed_10m":1.7,"wind_direction_10m":32,"wind_gusts_10m":18.0},
                "hourly":{"time":["2026-12-27T13:00","2026-12-27T14:00","2026-12-27T15:00","2026-12-27T16:00"],"precipitation_probability":[43,61,69,71],"weather_code":[51,51,51,51]}}"#,
        );
        assert_eq!(describe(&f), "29°C (feels 33), drizzle, wind NE 2 km/h gusting 18; rain likely (71%) by 16:00");
    }

    #[test]
    fn a_storm_coming_is_said_first() {
        let f = forecast(
            r#"{"current":{"temperature_2m":20.0,"apparent_temperature":20.0,"weather_code":0,"wind_speed_10m":10,"wind_direction_10m":180,"wind_gusts_10m":12},
                "hourly":{"time":["2026-12-27T13:00","2026-12-27T14:00","2026-12-27T15:00"],"precipitation_probability":[0,90,90],"weather_code":[0,3,95]}}"#,
        );
        assert_eq!(describe(&f), "20°C (feels 20), clear, wind S 10 km/h; ⚡ thunderstorms possible from 15:00");
    }

    #[test]
    fn the_wind_from_the_compass() {
        assert_eq!((compass(0.0), compass(350.0), compass(91.0), compass(225.0)), ("N", "N", "E", "SW"));
    }

    #[test]
    fn the_watch_finds_the_first_storm_and_strong_gust() {
        let q: Quarter = serde_json::from_str(
            r#"{"time":[1798600000,1798600900,1798601800,1798602700],"weather_code":[3,61,95,99],"wind_gusts_10m":[30.2,48.0,71.6,80.0]}"#,
        )
        .unwrap();
        let w = found(&q, 60.0);
        assert_eq!(w.storm, Some(Coming { at: 1798601800, value: 95.0 }));
        assert_eq!(w.gust, Some(Coming { at: 1798601800, value: 72.0 }));
        assert_eq!(found(&q, 90.0).gust, None);
        let calm: Quarter = serde_json::from_str(r#"{"time":[1],"weather_code":[0],"wind_gusts_10m":[null]}"#).unwrap();
        assert_eq!(found(&calm, 60.0), Watch::default());
    }
}
