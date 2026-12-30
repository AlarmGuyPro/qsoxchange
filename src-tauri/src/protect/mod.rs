//! Protecting the station when a storm comes: its power switched off at a smart plug, and its radios' antennas
//! disconnected at the antenna switch. Asked for from the storm watch's warning (a thunderstorm on its way, or
//! lightning near), or done by itself when the storm is close, as each is set (Settings › Weather alerts). Putting
//! things back is always asked for: nothing is switched back on by itself.
//!
//! - A TP-Link Tapo plug (P100 and its kin), on the network (`plug`).
//! - A 4O3A Antenna Genius (the 8x2 and its kin), on the network (`genius`).
//! - An UltimaRF antenna selector, on the network (`ultima`).

pub mod genius;
pub mod plug;
pub mod ultima;

use serde::{Deserialize, Serialize};

/// What's done when a storm comes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// Nothing.
    #[default]
    Off,
    /// A button on the storm warning.
    Ask,
    /// Done by itself when a thunderstorm is due within the minutes set (`within_minutes`), or lightning is near.
    Auto,
}

/// The smart plugs the station's power comes through.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlugConfig {
    pub act: Act,
    /// The plugs' addresses on the network, separated by commas or spaces.
    pub addresses: String,
    /// The Tapo account's email and password: the plugs sign in with them.
    pub username: String,
    pub password: String,
}

/// Which antenna switch the station has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchKind {
    /// A 4O3A Antenna Genius.
    #[default]
    Genius,
    /// An UltimaRF antenna selector.
    Ultima,
}

/// The antenna switch (its settings are kept as `genius`, the first there was).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeniusConfig {
    pub act: Act,
    pub kind: SwitchKind,
    /// What it's called here ("Shack 8x2"): blank for its kind.
    pub name: String,
    /// Its address on the network (the Antenna Genius's port 9007, or the UltimaRF's 5005, unless another is given).
    pub address: String,
    /// The radio ports disconnected: A and B.
    pub port_a: bool,
    pub port_b: bool,
    /// The antenna port they're switched to: 0 for none (nothing connected), or a spare port with nothing on it.
    pub antenna: u8,
    /// The UltimaRF's port switched to in a storm, 1 to 4 (0: not chosen): it can't leave them all disconnected.
    pub storm_port: u8,
}

impl Default for GeniusConfig {
    fn default() -> Self {
        GeniusConfig { act: Act::Off, kind: SwitchKind::Genius, name: String::new(), address: String::new(), port_a: true, port_b: true, antenna: 0, storm_port: 0 }
    }
}

impl GeniusConfig {
    /// The radio ports to switch, by number (A is 1, B is 2).
    pub fn ports(&self) -> Vec<u8> {
        [(self.port_a, 1), (self.port_b, 2)].into_iter().filter(|(on, _)| *on).map(|(_, p)| p).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProtectConfig {
    pub plug: PlugConfig,
    /// The one antenna switch there was before there could be several: moved into `switches` by the app.
    pub genius: GeniusConfig,
    /// The antenna switches, each disconnected in a storm.
    pub switches: Vec<GeniusConfig>,
    /// What's done with them when a storm comes.
    pub antennas_act: Act,
    /// Done by itself when a thunderstorm is due within this many minutes (or lightning is seen).
    pub within_minutes: u32,
}

impl Default for ProtectConfig {
    fn default() -> Self {
        ProtectConfig {
            plug: PlugConfig::default(),
            genius: GeniusConfig::default(),
            switches: Vec::new(),
            antennas_act: Act::Off,
            within_minutes: 30,
        }
    }
}
