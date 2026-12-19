//! Where this computer is, from its own location service. On a Mac that's Location Services (Core Location), and
//! on Windows its location service (Windows.Devices.Geolocation): neither web view passes the page's location
//! request on, so it's asked for here. On Linux it's GeoClue, the desktop's location service: WebKitGTK refuses the
//! page's request without asking. A plugged-in GPS is read by `gps`.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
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
        // Asking for access is meant for an app's UI thread and can fail off it: only a clear Denied counts, and
        // otherwise the position is asked for anyway (it fails with E_ACCESSDENIED when location is off).
        match Geolocator::RequestAccessAsync().and_then(|op| op.join()) {
            Ok(GeolocationAccessStatus::Denied) => return Here::Denied,
            Ok(_) => {}
            Err(e) => eprintln!("Location: asking Windows for access: {e}"),
        }
        let locator = match Geolocator::new() {
            Ok(l) => l,
            Err(e) => {
                eprintln!("Location: Windows' location service: {e}");
                return Here::None;
            }
        };
        // A position from the last minute will do; otherwise wait for a new one.
        let found = locator
            .GetGeopositionAsyncWithAgeAndTimeout(span(Duration::from_secs(60)), span(wait))
            .and_then(|op| op.join());
        let position = match found {
            Ok(p) => p,
            Err(e) if e.code().0 == ACCESS_DENIED => return Here::Denied,
            Err(e) => {
                eprintln!("Location: no position from Windows: {e}");
                return Here::None;
            }
        };
        let Ok(coordinate) = position.Coordinate() else { return Here::None };
        let Ok(point) = coordinate.Point().and_then(|p| p.Position()) else { return Here::None };
        Here::Fix { latitude: point.Latitude, longitude: point.Longitude, accuracy_m: coordinate.Accuracy().unwrap_or(1000.0) }
    }
}

/// GeoClue, the location service of most Linux desktops (Settings › Privacy › Location), over the system D-Bus.
#[cfg(target_os = "linux")]
mod linux {
    use super::Here;
    use std::time::{Duration, Instant};
    use zbus::blocking::Proxy;
    use zbus::zvariant::OwnedObjectPath;

    const SERVICE: &str = "org.freedesktop.GeoClue2";
    /// GeoClue's "exact" accuracy level: it gives the best it has (GPS, Wi-Fi, or the internet address).
    const EXACT: u32 = 8;

    /// Blocks for up to `wait`: run it off the async runtime.
    pub fn look(wait: Duration) -> Here {
        match ask(wait) {
            Ok(here) => here,
            Err(e) => {
                let denied = matches!(&e, zbus::Error::MethodError(name, _, _) if name.as_str().ends_with("AccessDenied"));
                eprintln!("Location: no position from GeoClue: {e}");
                if denied { Here::Denied } else { Here::None }
            }
        }
    }

    fn ask(wait: Duration) -> zbus::Result<Here> {
        // Without a location agent (GNOME's and some others' desktops have one) GeoClue holds GetClient waiting for
        // one: no call may take longer than we'd wait anyway.
        let bus = zbus::blocking::connection::Builder::system()?.method_timeout(wait).build()?;
        let manager = Proxy::new(&bus, SERVICE, "/org/freedesktop/GeoClue2/Manager", "org.freedesktop.GeoClue2.Manager")?;
        let path: OwnedObjectPath = manager.call("GetClient", &())?;
        let client = Proxy::new(&bus, SERVICE, path, "org.freedesktop.GeoClue2.Client")?;
        // GeoClue names the app to the person, and checks it against what they've allowed, by its desktop id.
        client.set_property("DesktopId", "com.qsoxchange.app").map_err(zbus::Error::from)?;
        client.set_property("RequestedAccuracyLevel", EXACT).map_err(zbus::Error::from)?;
        client.call_method("Start", &())?;
        let until = Instant::now() + wait;
        let found = loop {
            let at: OwnedObjectPath = client.get_property("Location")?;
            if at.as_str() != "/" {
                let fix = Proxy::new(&bus, SERVICE, at, "org.freedesktop.GeoClue2.Location")?;
                break Here::Fix {
                    latitude: fix.get_property("Latitude")?,
                    longitude: fix.get_property("Longitude")?,
                    accuracy_m: fix.get_property("Accuracy")?,
                };
            }
            if Instant::now() >= until {
                break Here::None;
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        let _ = client.call_method("Stop", &());
        Ok(found)
    }
}

/// This computer's position from its location service, within about `wait`: Core Location on a Mac, Windows'
/// location service, or GeoClue on Linux.
pub async fn here<R: tauri::Runtime>(_app: &tauri::AppHandle<R>, _wait: std::time::Duration) -> Here {
    #[cfg(target_os = "macos")]
    return mac::here(_app, _wait).await;
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || win::look(_wait)).await.unwrap_or(Here::None);
    #[cfg(target_os = "linux")]
    return tauri::async_runtime::spawn_blocking(move || linux::look(_wait)).await.unwrap_or(Here::None);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    Here::None
}
