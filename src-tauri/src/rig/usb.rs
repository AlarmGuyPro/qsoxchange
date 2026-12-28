//! A radio on the phone's USB port, on Android (gen/android/.../UsbSerialPlugin.kt): its USB serial chip found,
//! opened at a baud rate, and the bytes each way, as rig/ble.rs does over Bluetooth. Each call waits for Android, so
//! it's made off the async threads (`call`). On a computer a radio on USB goes through Hamlib instead.

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
struct Usb<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("usbserial")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                _app.manage(Usb(_api.register_android_plugin("com.qsoxchange.app", "UsbSerialPlugin")?));
            }
            Ok(())
        })
        .build()
}

/// A USB serial device plugged in: its vendor and product IDs ("10c4:ea60", a Silicon Labs CP210x), and its name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[cfg(not(target_os = "android"))]
const OFF_ANDROID: &str = "A radio on USB this way is for the Android app: on a computer, connect it through Hamlib";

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
            app.state::<Usb<R>>().0.run_mobile_plugin::<T>(command, args).map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "USB refused".into()),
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

/// The USB serial devices plugged in.
pub async fn list<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<Device>, String> {
    #[derive(Deserialize)]
    struct Found {
        devices: Vec<Device>,
    }
    let found: Found = call(app, "list", serde_json::json!({})).await?;
    Ok(found.devices)
}

/// Open the device `id` at `baud` (Android asks for permission the first time).
pub async fn open<R: Runtime>(app: &AppHandle<R>, id: &str, baud: u32) -> Result<(), String> {
    let _: serde_json::Value = call(app, "open", serde_json::json!({ "device": id, "baud": baud })).await?;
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

pub async fn close<R: Runtime>(app: &AppHandle<R>) {
    let _ = call::<R, serde_json::Value>(app, "close", serde_json::json!({})).await;
}
