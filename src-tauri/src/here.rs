//! Where this computer is, from its own location service. On a Mac that's Location Services (Core Location), and
//! on Windows its location service (Windows.Devices.Geolocation): neither web view passes the page's location
//! request on, so it's asked for here. On Linux the page asks through the web view, and a plugged-in GPS is read
//! by `gps`.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub enum Here {
    /// A position, in degrees north and east, and how close it is, in metres.
    Fix { latitude: f64, longitude: f64, accuracy_m: f64 },
    /// Location is turned off for QSOXchange (or for the whole computer) in the system settings.
    Denied,
    /// Nothing within the time allowed: no Wi-Fi to place it by, or nothing to ask on this system.
    None,
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Here;
    use objc2::rc::Retained;
    use objc2_core_location::{CLAuthorizationStatus, CLLocationManager};
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Runtime};

    thread_local! {
        // Core Location wants its manager made and used on the main thread, and kept while it works.
        static MANAGER: RefCell<Option<Retained<CLLocationManager>>> = const { RefCell::new(None) };
    }

    enum Seen {
        Waiting,
        Denied,
        Fix(f64, f64, f64),
    }

    /// Look once, on the main thread: start the manager if it isn't, asking permission the first time.
    fn look(stop: bool) -> Seen {
        MANAGER.with(|m| {
            let mut m = m.borrow_mut();
            let manager = m.get_or_insert_with(|| unsafe {
                let manager = CLLocationManager::new();
                // A grid square is kilometres across: a rough fix comes much sooner than a precise one.
                manager.setDesiredAccuracy(1000.0);
                if manager.authorizationStatus() == CLAuthorizationStatus::NotDetermined {
                    manager.requestWhenInUseAuthorization();
                }
                manager.startUpdatingLocation();
                manager
            });
            unsafe {
                let status = manager.authorizationStatus();
                let seen = if status == CLAuthorizationStatus::Denied || status == CLAuthorizationStatus::Restricted {
                    Seen::Denied
                } else if let Some(at) = manager.location() {
                    let c = at.coordinate();
                    Seen::Fix(c.latitude, c.longitude, at.horizontalAccuracy())
                } else {
                    Seen::Waiting
                };
                #[cfg(debug_assertions)]
                eprintln!(
                    "location: status {}, {}",
                    status.0,
                    match &seen {
                        Seen::Waiting => "waiting".to_string(),
                        Seen::Denied => "denied".to_string(),
                        Seen::Fix(a, b, acc) => format!("fix {a:.3},{b:.3} ±{acc:.0} m"),
                    }
                );
                if stop || !matches!(seen, Seen::Waiting) {
                    manager.stopUpdatingLocation();
                    *m = None;
                }
                seen
            }
        })
    }

    pub async fn here<R: Runtime>(app: &AppHandle<R>, wait: Duration) -> Here {
        let start = Instant::now();
        loop {
            let last = start.elapsed() >= wait;
            let (tx, rx) = std::sync::mpsc::channel();
            if app.run_on_main_thread(move || _ = tx.send(look(last))).is_err() {
                return Here::None;
            }
            let seen = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2)).ok())
                .await
                .ok()
                .flatten();
            match seen {
                Some(Seen::Fix(latitude, longitude, accuracy_m)) if accuracy_m >= 0.0 => {
                    return Here::Fix { latitude, longitude, accuracy_m }
                }
                Some(Seen::Denied) => return Here::Denied,
                _ if last => return Here::None,
                _ => tokio_sleep(Duration::from_millis(500)).await,
            }
        }
    }

    async fn tokio_sleep(d: Duration) {
        let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
    }
}

/// Windows' location service (Settings › Privacy & security › Location), asked directly: WebView2 doesn't pass the
/// page's request on, so without this Windows never hears of it.
#[cfg(windows)]
mod win {
    use super::Here;
    use std::time::Duration;
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    use windows::Foundation::TimeSpan;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// `E_ACCESSDENIED`: location is off for desktop apps, or for the whole computer.
    const ACCESS_DENIED: i32 = 0x8007_0005_u32 as i32;

    fn span(d: Duration) -> TimeSpan {
        TimeSpan { Duration: (d.as_nanos() / 100).min(i64::MAX as u128) as i64 }
    }

    /// Blocks for up to `wait`: run it off the async runtime.
    pub fn look(wait: Duration) -> Here {
        // WinRT on this worker thread. Already initialised (S_FALSE) is fine too.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        match Geolocator::RequestAccessAsync().and_then(|op| op.join()) {
            Ok(GeolocationAccessStatus::Denied) => return Here::Denied,
            Ok(_) => {}
            Err(_) => return Here::None,
        }
        let Ok(locator) = Geolocator::new() else { return Here::None };
        // A position from the last minute will do; otherwise wait for a new one.
        let found = locator
            .GetGeopositionAsyncWithAgeAndTimeout(span(Duration::from_secs(60)), span(wait))
            .and_then(|op| op.join());
        let position = match found {
            Ok(p) => p,
            Err(e) if e.code().0 == ACCESS_DENIED => return Here::Denied,
            Err(_) => return Here::None,
        };
        let Ok(coordinate) = position.Coordinate() else { return Here::None };
        let Ok(point) = coordinate.Point().and_then(|p| p.Position()) else { return Here::None };
        Here::Fix { latitude: point.Latitude, longitude: point.Longitude, accuracy_m: coordinate.Accuracy().unwrap_or(1000.0) }
    }
}

/// This computer's position from its location service, within about `wait`. A Mac and Windows answer here; on
/// Linux the page asks through the web view.
pub async fn here<R: tauri::Runtime>(_app: &tauri::AppHandle<R>, _wait: std::time::Duration) -> Here {
    // The automated tests give a fixed position ("35.5952,-84.2241"), or "denied", so every run is the same.
    #[cfg(debug_assertions)] // Only in debug (test) builds, never in a release.
    if let Ok(v) = std::env::var("QSOXCHANGE_TEST_POSITION") {
        return match v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))) {
            Some((latitude, longitude)) => Here::Fix { latitude, longitude, accuracy_m: 10.0 },
            None if v == "denied" => Here::Denied,
            None => Here::None,
        };
    }
    #[cfg(target_os = "macos")]
    return mac::here(_app, _wait).await;
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || win::look(_wait)).await.unwrap_or(Here::None);
    #[cfg(not(any(target_os = "macos", windows)))]
    Here::None
}
