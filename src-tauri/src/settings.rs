use crate::cluster::ClusterConfig;
use crate::clublog::ClubLogConfig;
use crate::model::Station;
use crate::qrz::QrzConfig;
use crate::rig::RigConfig;
use crate::keyer::KeyerConfig;
use crate::backup::BackupConfig;
use crate::wsjtx::WsjtxConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Whether to look for updates at startup: on unless turned off, settings from before included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CheckUpdates(pub bool);

impl Default for CheckUpdates {
    fn default() -> Self {
        CheckUpdates(true)
    }
}

/// The chat server a new install talks on, until it's changed: on the usual HTTPS port, so a hotel's or a field
/// network's firewall lets it through.
pub const DEFAULT_CHAT_SERVER: &str = "wss://chat.vk2yi.com/ws";
/// The default before: the same server on its own port, which still answers. Settings still on it are moved to the
/// new one, with the keys it gave.
const OLD_CHAT_SERVER: &str = "wss://chat.vk2yi.com:23755/ws";

/// The QSOXchange chat server to talk on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConfig {
    pub enabled: bool,
    /// The server's WebSocket address, e.g. wss://chat.example.org/ws.
    pub server: String,
    /// A notification of a message from someone else, when it may not have been seen.
    pub notify: bool,
    /// A soft ping for a message from someone else while QSOXchange isn't in front.
    pub ping: bool,
    /// Open the chat in its own window when QSOXchange starts.
    pub pop_out: bool,
    /// The key each chat server gave this station's callsign when it registered it, by
    /// `server|CALLSIGN`: what proves it's this station. Kept only here, in this private
    /// file, and changed only by the chat (`chat_key_set`), never by saving settings.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub keys: std::collections::BTreeMap<String, String>,
}

impl Default for ChatConfig {
    fn default() -> Self {
        ChatConfig { enabled: false, server: DEFAULT_CHAT_SERVER.into(), notify: true, ping: true, pop_out: true, keys: Default::default() }
    }
}

impl ChatConfig {
    /// Where a server's key for a callsign is kept.
    pub fn key_name(server: &str, call: &str) -> String {
        format!("{}|{}", server.trim().to_ascii_lowercase(), call.trim().to_ascii_uppercase())
    }

    /// Still on the old default address (the same server on its own port): moved to the new one, and the keys the
    /// server gave are kept under it too, as they're what proves it's this station. The old ones stay, for going back.
    pub fn move_from_old_default(&mut self) {
        let old = OLD_CHAT_SERVER.to_ascii_lowercase();
        let moved: Vec<(String, String)> = self
            .keys
            .iter()
            .filter_map(|(k, v)| k.strip_prefix(&format!("{old}|")).map(|call| (Self::key_name(DEFAULT_CHAT_SERVER, call), v.clone())))
            .collect();
        for (k, v) in moved {
            self.keys.entry(k).or_insert(v);
        }
        if self.server.trim().eq_ignore_ascii_case(OLD_CHAT_SERVER) {
            self.server = DEFAULT_CHAT_SERVER.into();
        }
    }
}

/// App-wide preferences, kept separately from any one log.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Station details used to pre-fill new logs.
    pub station: Station,
    pub rig: RigConfig,
    /// The antenna rotator.
    pub rotator: crate::rotator::RotatorConfig,
    /// An UltraBeam antenna's controller.
    pub antenna: crate::antenna::AntennaConfig,
    /// The station's power and antennas, switched off and disconnected when a storm comes (Settings › Weather alerts).
    pub protect: crate::protect::ProtectConfig,
    pub keyer: KeyerConfig,
    pub qrz: QrzConfig,
    pub cluster: ClusterConfig,
    pub clublog: ClubLogConfig,
    pub chat: ChatConfig,
    /// Contacts logged in WSJT-X (or JTDX), logged here too.
    pub wsjtx: WsjtxConfig,
    /// Backups of the database.
    pub backup: BackupConfig,
    /// ARRL Logbook of The World.
    pub lotw: crate::lotw::LotwConfig,
    /// eQSL.cc.
    pub eqsl: crate::eqsl::EqslConfig,
    /// ParksnPeaks, for spotting yourself on a WWFF (VKFF) activation.
    pub pnp: crate::parks::PnpConfig,
    /// pota.app, for uploading an activation (switched off until POTA approves: see pota_upload.rs).
    pub pota: crate::pota_upload::PotaConfig,
    /// Look for a new version when QSOXchange starts.
    pub check_updates: CheckUpdates,
    /// The first-launch setup guide has been gone through (or skipped). False only for a
    /// new install: settings saved before the guide existed count as set up already.
    #[serde(default = "already_set_up")]
    pub welcome_done: bool,
    /// The database used last time.
    pub database: Option<String>,
    /// Open that database (and its most recent log) when QSOXchange starts. Unset is the
    /// platform's own way: yes, but not on macOS, which asks before an app opens Documents.
    pub open_database: Option<bool>,
    /// The log open before databases (a single file), until it's been imported.
    pub last_log: Option<String>,
}

/// Settings from before the setup guide: whoever saved them has set QSOXchange up.
fn already_set_up() -> bool {
    true
}

impl Settings {
    /// The saved settings, or the defaults if there are none. A file that can't be read
    /// (damaged by a crash or edited by hand) is kept beside it as `.bad` rather than
    /// written over, so nothing is lost silently.
    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Settings::default();
        };
        let mut settings: Settings = serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::copy(path, path.with_extension("json.bad"));
            Settings::default()
        });
        // No chat server is never what's wanted (settings saved before there was a default,
        // or brought from OpenVKCL): the default it is.
        if settings.chat.server.trim().is_empty() {
            settings.chat.server = DEFAULT_CHAT_SERVER.into();
        }
        settings.chat.move_from_old_default();
        settings
    }

    /// Saved whole or not at all: written beside the file and moved into place, so a crash
    /// part way can't leave half a file. It holds passwords and tokens, so only you can read it.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        write_private(&tmp, text.as_bytes()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })
    }
}

/// Write a file only its owner can read (on Windows, the user's own folder already is). It's for the temporary file
/// a save is written to before it's moved into place: one left by a crash is removed first, as the permissions are
/// only set on a file made afresh, and a leftover one could be readable by others.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_chat_address_moves_with_its_keys() {
        let mut chat = ChatConfig { server: OLD_CHAT_SERVER.into(), ..ChatConfig::default() };
        chat.keys.insert(ChatConfig::key_name(OLD_CHAT_SERVER, "vk2yi"), "k1".into());
        chat.keys.insert(ChatConfig::key_name("wss://other.example/ws", "VK2YI"), "k2".into());
        chat.move_from_old_default();
        assert_eq!(chat.server, DEFAULT_CHAT_SERVER);
        assert_eq!(chat.keys.get(&ChatConfig::key_name(DEFAULT_CHAT_SERVER, "VK2YI")).map(String::as_str), Some("k1"));
        assert_eq!(chat.keys.len(), 3, "the old key kept, the other server's untouched");
        // Another server set by hand is left as it is.
        let mut own = ChatConfig { server: "wss://other.example/ws".into(), ..ChatConfig::default() };
        own.move_from_old_default();
        assert_eq!(own.server, "wss://other.example/ws");
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("qsoxchange-settings-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_blank_chat_server_is_the_default() {
        let dir = scratch("chat-default");
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path).chat.server, DEFAULT_CHAT_SERVER);
        std::fs::write(&path, r#"{"chat":{"enabled":true,"server":""}}"#).unwrap();
        assert_eq!(Settings::load(&path).chat.server, DEFAULT_CHAT_SERVER);
        // One that's been set is kept.
        std::fs::write(&path, r#"{"chat":{"server":"wss://chat.example.org/ws"}}"#).unwrap();
        assert_eq!(Settings::load(&path).chat.server, "wss://chat.example.org/ws");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn setup_guide_only_for_a_new_install() {
        let dir = scratch("welcome");
        let path = dir.join("settings.json");
        // No settings yet: a new install, which the guide is for.
        assert!(!Settings::load(&path).welcome_done);
        // Settings saved before the guide existed: already set up.
        std::fs::write(&path, r#"{"station":{"callsign":"VK2YI"}}"#).unwrap();
        assert!(Settings::load(&path).welcome_done);
        // Saved after the guide: as saved.
        let mut s = Settings::default();
        s.save(&path).unwrap();
        assert!(!Settings::load(&path).welcome_done);
        s.welcome_done = true;
        s.save(&path).unwrap();
        assert!(Settings::load(&path).welcome_done);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saves_whole_and_privately() {
        let dir = scratch("save");
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        s.station.callsign = "VK2YI".into();
        s.save(&path).unwrap();
        s.station.callsign = "VK3AAA".into();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).station.callsign, "VK3AAA");
        // Nothing is left beside it, and only its owner can read it.
        assert!(!path.with_extension("json.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[cfg(unix)]
    fn a_leftover_temporary_file_doesnt_keep_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("leftover");
        let path = dir.join("settings.json");
        // A crash left the temporary file behind, readable by everyone.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, "{}").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
        Settings::default().save(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn keeps_a_damaged_file_instead_of_losing_it() {
        let dir = scratch("bad");
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ half a file").unwrap();
        assert_eq!(Settings::load(&path).station.callsign, "");
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bad")).unwrap(), "{ half a file");
        std::fs::remove_dir_all(&dir).ok();
    }
}
