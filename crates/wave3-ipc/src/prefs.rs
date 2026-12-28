//! How the user likes the app itself, as opposed to the mic's settings.
//! The window writes these and the tray only reads them. The service writes one
//! thing: it switches `shortcuts` off when the user tells the desktop no.

use crate::files;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Look {
    /// Follow the desktop.
    #[default]
    System,
    Light,
    Dark,
}

/// A color theme. Each has a light and a dark version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colors {
    #[default]
    Standard,
    Nord,
    Dracula,
    Catppuccin,
    Gruvbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    #[default]
    Normal,
    Large,
    Larger,
}

impl Size {
    pub fn scale(self) -> f32 {
        match self {
            Self::Normal => 1.0,
            Self::Large => 1.15,
            Self::Larger => 1.3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrayClick {
    #[default]
    Open,
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct Prefs {
    pub look: Look,
    pub colors: Colors,
    pub size: Size,
    pub tray: bool,
    /// What a normal click does. A middle click does the other thing.
    pub tray_click: TrayClick,
    /// Put the remembered settings back when the mic appears or the computer
    /// wakes up.
    pub restore: bool,
    /// Keyboard shortcuts for muting and for push-to-talk.
    pub shortcuts: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            look: Look::default(),
            colors: Colors::default(),
            size: Size::default(),
            tray: true,
            tray_click: TrayClick::default(),
            restore: true,
            shortcuts: false,
        }
    }
}

impl Prefs {
    pub fn path() -> Option<PathBuf> {
        Some(files::folder("XDG_CONFIG_HOME", ".config")?.join("settings.json"))
    }

    /// The user's choices, or the defaults if there are none.
    pub fn load() -> Self {
        Self::path().map(|path| Self::load_from(&path)).unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("{} is damaged ({e}); using the defaults", path.display());
                Self::default()
            }),
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("could not read {}: {e}", path.display());
                }
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        files::write(path, &serde_json::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_and_gaps_or_damage_mean_defaults() {
        let folder = std::env::temp_dir().join(format!("wave3-prefs-{}", std::process::id()));
        let path = folder.join("wave3/settings.json");
        assert_eq!(Prefs::load_from(&path), Prefs::default());

        let mine = Prefs { look: Look::Dark, tray: false, restore: false, ..Prefs::default() };
        mine.save(&path).unwrap();
        assert_eq!(Prefs::load_from(&path), mine);

        std::fs::write(&path, r#"{"size": "large", "from-a-newer-version": 1}"#).unwrap();
        assert_eq!(Prefs::load_from(&path), Prefs { size: Size::Large, ..Prefs::default() });
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Prefs::load_from(&path), Prefs::default());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
