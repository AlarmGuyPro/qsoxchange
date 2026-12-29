//! Handing files to another app: on Android, its share sheet (email, Drive, a browser to upload them from), through
//! the app's own SharePlugin (gen/android/.../SharePlugin.kt). A computer has folders for that instead.

use std::path::PathBuf;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
struct Share<R: Runtime>(tauri::plugin::PluginHandle<R>);

/// The app, for what's done away from a command (a backup made on the hour): set once at startup.
pub static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// How many backups the phone keeps in Downloads/QSOXchange/Backups: the oldest past this are removed.
#[cfg(target_os = "android")]
const KEEP_IN_DOWNLOADS: u32 = 10;

/// A backup just made on a phone (`path`, in the app's own storage, which goes with it), copied into the phone's
/// Downloads/QSOXchange/Backups too, where Files sees it and clearing or reinstalling the app doesn't reach. The newest
/// KEEP_IN_DOWNLOADS are kept there. Nothing on a computer, whose backups are in a folder chosen for them.
pub fn keep_backup(path: &std::path::Path) {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let Some(app) = APP.get() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let kept = app.state::<Share<tauri::Wry>>().0.run_mobile_plugin::<serde_json::Value>(
            "keepBackup",
            serde_json::json!({ "path": path.display().to_string(), "name": name, "keep": KEEP_IN_DOWNLOADS }),
        );
        if let Err(e) = kept {
            eprintln!("The backup wasn't copied to Downloads: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = path;
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("share")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                _app.manage(Share(_api.register_android_plugin("com.qsoxchange.app", "SharePlugin")?));
            }
            Ok(())
        })
        .build()
}

/// Offer `paths` to another app, with `title` as the subject (of an email, say).
pub fn share<R: Runtime>(app: &AppHandle<R>, paths: &[PathBuf], title: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let paths: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<()>("share", serde_json::json!({ "paths": paths, "title": title }))
            .map_err(|e| format!("Couldn't share the files: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, paths, title);
        Err("Sharing files is for a phone or tablet: here, use Log › Export.".into())
    }
}

/// Save a file written to share (`path`, in the cache's share folder) into the phone's Downloads/QSOXchange as `name`:
/// where it went, as the phone's Files shows it.
pub fn save_to_downloads<R: Runtime>(app: &AppHandle<R>, path: &str, name: &str, mime: &str) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[derive(serde::Deserialize)]
        struct Saved {
            r#where: String,
        }
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<Saved>("saveToDownloads", serde_json::json!({ "path": path, "name": name, "mime": mime }))
            .map(|s| s.r#where)
            .map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Couldn't save to Downloads".into()),
                e => e.to_string(),
            })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, path, name, mime);
        Err("Saving to Downloads is a phone's: here, a save window chooses where".into())
    }
}

/// A file written to share, saved where the user chooses in Android's Save as window: where it went, or None if the
/// window was closed without saving.
pub fn save_as<R: Runtime>(app: &AppHandle<R>, path: &str, name: &str, mime: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[derive(serde::Deserialize)]
        struct Saved {
            r#where: Option<String>,
        }
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<Saved>("saveAs", serde_json::json!({ "path": path, "name": name, "mime": mime }))
            .map(|s| s.r#where)
            .map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Couldn't save it".into()),
                e => e.to_string(),
            })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, path, name, mime);
        Err("Save as here is a phone's: on a computer, a save window chooses where".into())
    }
}

/// A file chosen in a phone's open window (a content:// address), copied where it can be read as a file: its path. A
/// path is given back as it is, and on a computer it always is one.
pub fn copy_in<R: Runtime>(app: &AppHandle<R>, uri: &str) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        #[derive(serde::Deserialize)]
        struct In {
            path: String,
        }
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<In>("copyIn", serde_json::json!({ "uri": uri }))
            .map(|i| i.path)
            .map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Couldn't open that file".into()),
                e => e.to_string(),
            })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(uri.to_string())
    }
}

/// A file name from a log's name: letters, digits and hyphens, the rest as underscores ("AU-1961, VKFF-0195
/// 2026-12-26" is "AU-1961_VKFF-0195_2026-12-26").
pub fn file_stem(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    if out.is_empty() { "log".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::file_stem;

    #[test]
    fn a_log_name_makes_a_tidy_file_name() {
        assert_eq!(file_stem("AU-1961, VKFF-0195, AUS-2733 2026-12-26"), "AU-1961_VKFF-0195_AUS-2733_2026-12-26");
        assert_eq!(file_stem("VK2/HU-001 2026-12-26"), "VK2_HU-001_2026-12-26");
        assert_eq!(file_stem("  ??  "), "log");
    }
}
