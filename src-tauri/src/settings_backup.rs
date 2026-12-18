//! All of QSOXchange's settings in one file, to keep or to take to another computer: settings.json (with its
//! passwords and keys), the window's size and place, your own contest files and voice keyer recordings, and the
//! window's own preferences (panel layout, spectrum colours, filters), which the page hands over as JSON. Files
//! QSOXchange downloads again by itself (MASTER.SCP, cty.csv, park lists) and the cloud backups' sign-in are left out.
//!
//! It's a zip, so it can be looked into. Restoring puts the files back, keeping the settings it replaces beside them
//! as settings-before-restore.json, and gives the page its preferences back.

use std::io::{Read, Write};
use std::path::{Component, Path};
use zip::write::SimpleFileOptions;

/// What's kept: files, and folders kept whole.
const FILES: [&str; 2] = ["settings.json", ".window-state.json"];
const FOLDERS: [&str; 2] = ["contests", "voice"];
/// The window's preferences, in the zip.
const BROWSER: &str = "browser.json";

fn wanted(name: &Path) -> bool {
    let mut parts = name.components();
    let first = match parts.next() {
        Some(Component::Normal(p)) => p.to_string_lossy().into_owned(),
        _ => return false,
    };
    let rest = parts.next().is_some();
    if !name.components().all(|c| matches!(c, Component::Normal(_))) {
        return false;
    }
    if rest { FOLDERS.contains(&first.as_str()) } else { FILES.contains(&first.as_str()) }
}

fn add_dir(zip: &mut zip::ZipWriter<std::fs::File>, root: &Path, dir: &Path, opts: SimpleFileOptions, count: &mut usize) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            add_dir(zip, root, &path, opts, count)?;
        } else if let Ok(bytes) = std::fs::read(&path) {
            let name = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
            *count += 1;
        }
    }
    Ok(())
}

/// Save the settings to `to`, with the window's preferences (`browser`, JSON). Returns how many files went in.
pub fn export(config_dir: &Path, browser: &str, to: &Path) -> Result<usize, String> {
    let tmp = to.with_extension("zip.part");
    let file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut count = 0;
    let result = (|| {
        for name in FILES {
            if let Ok(bytes) = std::fs::read(config_dir.join(name)) {
                zip.start_file(name, opts).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
        for name in FOLDERS {
            add_dir(&mut zip, config_dir, &config_dir.join(name), opts, &mut count)?;
        }
        zip.start_file(BROWSER, opts).map_err(|e| e.to_string())?;
        zip.write_all(browser.as_bytes()).map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    })();
    if let Err(e) = result.and_then(|_| std::fs::rename(&tmp, to).map_err(|e| format!("{}: {e}", to.display()))) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(count)
}

/// Put back the settings saved in `from`. Returns the window's preferences (JSON) for the page to restore.
pub fn import(config_dir: &Path, from: &Path) -> Result<String, String> {
    let file = std::fs::File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "That isn't a QSOXchange settings file".to_string())?;
    // Read it all first: nothing is changed unless the whole file is good.
    let mut files: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
    let mut browser = String::from("{}");
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = entry.enclosed_name() else { continue };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if name == Path::new(BROWSER) {
            browser = String::from_utf8_lossy(&bytes).into_owned();
        } else if wanted(&name) {
            files.push((name, bytes));
        }
    }
    let settings = files.iter().find(|(n, _)| n == Path::new("settings.json")).ok_or("That file has no QSOXchange settings in it")?;
    serde_json::from_slice::<crate::settings::Settings>(&settings.1).map_err(|e| format!("Its settings couldn't be read: {e}"))?;

    let current = config_dir.join("settings.json");
    if current.exists() {
        std::fs::copy(&current, config_dir.join("settings-before-restore.json")).map_err(|e| e.to_string())?;
    }
    for (name, bytes) in files {
        let path = config_dir.join(&name);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if name == Path::new("settings.json") {
            let tmp = path.with_extension("json.tmp");
            crate::settings::write_private(&tmp, &bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        } else {
            std::fs::File::create(&path).and_then(|mut f| f.write_all(&bytes)).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(browser)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_restores_the_settings_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("qsox-settings-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("contests")).unwrap();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        std::fs::write(dir.join("contests/mine.toml"), "id = \"mine\"").unwrap();
        std::fs::write(dir.join("cty.csv"), "downloaded").unwrap();
        std::fs::write(dir.join("cloud.json"), "sign-in").unwrap();
        let zip = dir.join("saved.zip");
        assert_eq!(export(&dir, r#"{"qsoxchange.theme":"dark"}"#, &zip).unwrap(), 2);

        std::fs::remove_file(dir.join("contests/mine.toml")).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"call":"changed"}"#).unwrap();
        assert_eq!(import(&dir, &zip).unwrap(), r#"{"qsoxchange.theme":"dark"}"#);
        assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), "{}");
        assert!(dir.join("contests/mine.toml").exists());
        assert!(dir.join("settings-before-restore.json").exists());
        assert!(!wanted(Path::new("cloud.json")) && !wanted(Path::new("../settings.json")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
