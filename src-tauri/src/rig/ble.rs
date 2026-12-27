//! Bluetooth Low Energy to a radio, on Android (gen/android/.../BlePlugin.kt): finding Icom radios, connecting, and
//! the bytes each way. Each call waits for Android, so it's made off the async threads (`call`). On a computer there's
//! none: a radio there is on its USB port, through Hamlib.

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
struct Ble<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("ble")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                _app.manage(Ble(_api.register_android_plugin("com.qsoxchange.app", "BlePlugin")?));
            }
            Ok(())
        })
        .build()
}

/// A radio found nearby.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub address: String,
    #[serde(default)]
    pub name: String,
}

#[cfg(not(target_os = "android"))]
const OFF_ANDROID: &str = "A radio over Bluetooth is for the Android app: on a computer, connect it by USB through Hamlib";

/// One call to the Android side, waited for on a thread of its own.
#[allow(unused_variables)]
async fn call<R: Runtime, T: serde::de::DeserializeOwned + Send + 'static>(
    app: &AppHandle<R>,
    command: &'static str,
    args: serde_json::Value,
) -> Result<T, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let app = app.clone();
        tokio::task::spawn_blocking(move || {
            app.state::<Ble<R>>().0.run_mobile_plugin::<T>(command, args).map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Bluetooth refused".into()),
                e => e.to_string(),
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        Err(OFF_ANDROID.into())
    }
}

#[derive(Deserialize)]
struct Ready {
    granted: bool,
    enabled: bool,
}

/// Bluetooth may be used (asking Android 12 on for "nearby devices" the first time) and is on.
pub async fn ensure<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let mut ready: Ready = call(app, "ready", serde_json::json!({})).await?;
    if !ready.granted {
        let _: serde_json::Value = call(app, "requestPermissions", serde_json::json!({ "permissions": ["bluetooth"] })).await?;
        ready = call(app, "ready", serde_json::json!({})).await?;
    }
    if !ready.granted {
        return Err("QSOXchange may not use Bluetooth: allow Nearby devices in Android's Settings › Apps › QSOXchange › Permissions".into());
    }
    if !ready.enabled {
        return Err("Bluetooth is off: turn it on, then try again".into());
    }
    Ok(())
}

/// The Icom radios nearby (and those paired before), after looking for a few seconds.
pub async fn scan<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<Device>, String> {
    ensure(app).await?;
    #[derive(Deserialize)]
    struct Found {
        devices: Vec<Device>,
    }
    let found: Found = call(app, "scan", serde_json::json!({ "seconds": 6 })).await?;
    Ok(found.devices)
}

pub async fn connect<R: Runtime>(app: &AppHandle<R>, address: &str) -> Result<(), String> {
    ensure(app).await?;
    let _: serde_json::Value = call(app, "connect", serde_json::json!({ "address": address })).await?;
    Ok(())
}

pub async fn write<R: Runtime>(app: &AppHandle<R>, bytes: &[u8]) -> Result<(), String> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    call::<R, serde_json::Value>(app, "write", serde_json::json!({ "data": data })).await.map(|_| ())
}

/// What the radio has sent since the last read, and whether it's still connected.
pub async fn read<R: Runtime>(app: &AppHandle<R>) -> Result<(Vec<u8>, bool), String> {
    use base64::Engine;
    #[derive(Deserialize)]
    struct Read {
        data: String,
        connected: bool,
    }
    let r: Read = call(app, "read", serde_json::json!({})).await?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(r.data).map_err(|e| e.to_string())?;
    Ok((bytes, r.connected))
}

pub async fn disconnect<R: Runtime>(app: &AppHandle<R>) {
    let _ = call::<R, serde_json::Value>(app, "disconnect", serde_json::json!({})).await;
}
