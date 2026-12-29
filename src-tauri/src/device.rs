//! The phone itself, on Android (gen/android/.../DevicePlugin.kt): the screen kept on through an activation, its font
//! size, and the microphone asked for before a voice message is recorded. Elsewhere there's nothing to do: a
//! computer's screen and microphone are its own settings' business.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
struct Device<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("device")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                _app.manage(Device(_api.register_android_plugin("com.qsoxchange.app", "DevicePlugin")?));
            }
            Ok(())
        })
        .build()
}

/// Keep the screen on while QSOXchange is in front (or let it sleep again).
pub fn keep_awake<R: Runtime>(app: &AppHandle<R>, on: bool) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        app.state::<Device<R>>()
            .0
            .run_mobile_plugin::<()>("keepAwake", serde_json::json!({ "on": on }))
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, on);
        Ok(())
    }
}

/// QSOXchange behind the other apps, as Home does (Back with nothing open to close): nothing on a computer.
pub fn to_back<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        app.state::<Device<R>>().0.run_mobile_plugin::<()>("toBack", serde_json::json!({})).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

/// The phone's own font size as a scale (1 is the standard size): 1 on a computer.
pub fn font_scale<R: Runtime>(app: &AppHandle<R>) -> f64 {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[derive(serde::Deserialize)]
        struct Scale {
            scale: f64,
        }
        app.state::<Device<R>>()
            .0
            .run_mobile_plugin::<Scale>("fontScale", serde_json::json!({}))
            .map(|s| s.scale)
            .unwrap_or(1.0)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        1.0
    }
}

/// Whether QSOXchange may reach devices on your own network (the main logger at home, a radio's TCI, FLRig, rigctld or
/// FlexRadio), asking (Android's own question, "Nearby devices") the first time. Android 17 on stops every connection to
/// the home network without it, silently: "no answer at all". Before 17 there's no such permission, and nothing to ask.
pub fn local_network<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[derive(serde::Deserialize)]
        struct Sdk {
            sdk: i64,
        }
        let plugin = &app.state::<Device<R>>().0;
        let sdk = plugin.run_mobile_plugin::<Sdk>("sdk", serde_json::json!({})).map(|s| s.sdk).unwrap_or(0);
        if sdk < 37 {
            return Ok(());
        }
        let states = plugin
            .run_mobile_plugin::<std::collections::HashMap<String, tauri::plugin::PermissionState>>(
                "requestPermissions",
                serde_json::json!({ "permissions": ["localNetwork"] }),
            )
            .map_err(|e| e.to_string())?;
        match states.get("localNetwork") {
            Some(tauri::plugin::PermissionState::Granted) => Ok(()),
            _ => Err("QSOXchange may not reach devices on your network: allow Nearby devices in Android's Settings › Apps › \
                      QSOXchange › Permissions"
                .into()),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

/// local_network, from an async command: Android's question waits on the person, so off the async threads.
pub async fn local_network_async<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || local_network(&app)).await.map_err(|e| e.to_string())?
}

/// Whether the microphone may be used, asking (Android's own question) the first time.
pub fn microphone<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let states = app
            .state::<Device<R>>()
            .0
            .run_mobile_plugin::<std::collections::HashMap<String, tauri::plugin::PermissionState>>(
                "requestPermissions",
                serde_json::json!({ "permissions": ["microphone"] }),
            )
            .map_err(|e| e.to_string())?;
        match states.get("microphone") {
            Some(tauri::plugin::PermissionState::Granted) => Ok(()),
            _ => Err("QSOXchange may not use the microphone: allow it in Android's Settings › Apps › QSOXchange › Permissions".into()),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}
