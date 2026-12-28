//! The D-Bus contract between `wave3d` and the CLI, tray and window.

pub mod client;
pub mod files;
pub mod portal;
pub mod prefs;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wave3_proto::{Config, Field, Value, Version};
use zbus::zvariant::Type;

pub const BUS_NAME: &str = "org.aetherassembly.Wave3";
/// Held by the tray icon, so there is only ever one.
pub const TRAY_NAME: &str = "org.aetherassembly.Wave3.Tray";
pub const PATH: &str = "/org/aetherassembly/Wave3";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[zvariant(signature = "s")]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Working, and settings can be changed.
    Ready,
    /// Readable, but this firmware's layout isn't known well enough to write.
    ReadOnly,
    /// Plugged in, but the udev rule is missing.
    Denied,
    #[default]
    Absent,
    Error,
}

/// Everything a client needs to draw itself.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Snapshot {
    pub status: Status,
    /// Plain-language reason when `status` isn't `Ready`.
    pub detail: String,
    pub api: String,
    pub firmware: String,
    pub gain: f64,
    pub mute: bool,
    pub clipguard: bool,
    pub low_cut: bool,
    pub headphone_volume: f64,
    pub headphone_mute: bool,
    pub monitor_mix: f64,
    pub dial: String,
    pub led_flip: bool,
    pub gain_lock: bool,
    /// The config block as hex, for bug reports.
    pub raw: String,
    /// How many settings will be restored on the next plug-in.
    pub remembered: u32,
}

impl Snapshot {
    pub fn has_settings(&self) -> bool {
        matches!(self.status, Status::Ready | Status::ReadOnly)
    }

    pub fn fill(&mut self, version: &Version, config: &Config) {
        let flag = |f| config.get(f) == Some(Value::Bool(true));
        let number = |f| match config.get(f) {
            Some(Value::Number(n)) => n,
            _ => 0.0,
        };
        self.api = format!("{}.{}", version.api.0, version.api.1);
        self.firmware =
            version.firmware.map(|(a, b, c)| format!("{a}.{b}.{c}")).unwrap_or_default();
        self.gain = number(Field::Gain);
        self.mute = flag(Field::Mute);
        self.clipguard = flag(Field::Clipguard);
        self.low_cut = flag(Field::LowCut);
        self.headphone_volume = number(Field::HeadphoneVolume);
        self.headphone_mute = flag(Field::HeadphoneMute);
        self.monitor_mix = number(Field::MonitorMix);
        self.dial = config.get(Field::Dial).map(|v| v.to_string()).unwrap_or_default();
        self.led_flip = flag(Field::LedFlip);
        self.gain_lock = flag(Field::GainLock);
        self.raw = config.hex();
    }

    /// The value of one setting as text, in the form `Set` accepts.
    pub fn text(&self, field: Field) -> String {
        let flag = |b| Value::Bool(b).to_string();
        match field {
            Field::Gain => self.gain.to_string(),
            Field::Mute => flag(self.mute),
            Field::Clipguard => flag(self.clipguard),
            Field::LowCut => flag(self.low_cut),
            Field::HeadphoneVolume => self.headphone_volume.to_string(),
            Field::HeadphoneMute => flag(self.headphone_mute),
            Field::MonitorMix => self.monitor_mix.to_string(),
            Field::Dial => self.dial.clone(),
            Field::LedFlip => flag(self.led_flip),
            Field::GainLock => flag(self.gain_lock),
        }
    }
}

#[zbus::proxy(
    interface = "org.aetherassembly.Wave3",
    default_service = "org.aetherassembly.Wave3",
    default_path = "/org/aetherassembly/Wave3"
)]
pub trait Wave3 {
    fn get_state(&self) -> zbus::Result<Snapshot>;
    /// Change one setting and remember it. Returns the value the mic kept.
    fn set(&self, setting: &str, value: &str) -> zbus::Result<String>;
    /// Remember the mic's current settings. Returns how many.
    fn save(&self) -> zbus::Result<u32>;
    /// Write the remembered settings to the mic now.
    fn restore(&self) -> zbus::Result<()>;
    /// Forget all remembered settings.
    fn forget(&self) -> zbus::Result<()>;
    /// The remembered settings by name, for a backup.
    fn remembered(&self) -> zbus::Result<BTreeMap<String, String>>;
    /// Replace the remembered settings, and write them to the mic if it is
    /// there. Returns how many are remembered now.
    fn set_remembered(&self, settings: BTreeMap<String, String>) -> zbus::Result<u32>;
    /// Which keys do what, in words for the user. Empty when switched off.
    #[zbus(property)]
    fn shortcuts(&self) -> zbus::Result<String>;
    /// Open the desktop's window for choosing other keys.
    fn change_shortcuts(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn state_changed(&self, state: Snapshot) -> zbus::Result<()>;
}

/// What happened to this program's file while it was running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    Same,
    /// The app was updated. The new version is here.
    Replaced(std::path::PathBuf),
    /// The app was uninstalled.
    Removed,
}

/// Uninstalling only deletes files, so programs left running must notice.
pub fn installed() -> Installed {
    let link = std::fs::read_link("/proc/self/exe").unwrap_or_default();
    match link.to_string_lossy().strip_suffix(" (deleted)").map(std::path::PathBuf::from) {
        None => Installed::Same,
        Some(path) if path.exists() => Installed::Replaced(path),
        Some(_) => Installed::Removed,
    }
}

/// Start another of our programs. Prefers the copy next to this one, so a
/// build tree works too.
pub fn launch(program: &str) -> std::io::Result<()> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name(program));
    let path = beside.filter(|p| p.exists()).unwrap_or_else(|| program.into());
    let mut child = std::process::Command::new(path).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The useful part of a D-Bus error, for showing to people.
pub fn explain(error: &zbus::Error) -> String {
    use zbus::fdo;
    match error {
        zbus::Error::FDO(e) => match &**e {
            fdo::Error::Failed(text) => text.clone(),
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => {
                "the Wave:3 background service isn't running; start it with \
                 'systemctl --user start wave3d'"
                    .into()
            }
            other => other.to_string(),
        },
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_matches_what_the_mic_layer_prints() {
        let bytes = [0x80, 0x15, 0, 0xec, 0, 1, 0, 0x80, 0xee, 0, 0, 0x37, 2, 0, 0, 1];
        let config = Config::from_bytes(&bytes).unwrap();
        let mut snap = Snapshot::default();
        snap.fill(&Version { api: (5, 4), firmware: None }, &config);
        for f in Field::ALL {
            assert_eq!(snap.text(f), config.get(f).unwrap().to_string(), "{f}");
        }
    }
}
