//! What the user chose for effects and the stream mix. The window writes this
//! file and the service follows it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use wave3_ipc::files;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LowCut {
    #[default]
    Off,
    /// 80 Hz, for talking close to the mic.
    Gentle,
    /// 120 Hz, for talking from further away.
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct Effects {
    pub on: bool,
    /// Needs the RNNoise plugin, which not everyone has.
    pub noise_removal: bool,
    pub low_cut: LowCut,
    /// In dB, -12 to 12.
    pub bass: f64,
    pub mid: f64,
    pub treble: f64,
    /// 0 to 100.
    pub compressor: f64,
}

impl Effects {
    /// A hand-edited file mustn't be able to blast anyone's ears.
    pub fn sane(mut self) -> Self {
        for gain in [&mut self.bass, &mut self.mid, &mut self.treble] {
            *gain = gain.clamp(-12.0, 12.0);
        }
        self.compressor = self.compressor.clamp(0.0, 100.0);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Level {
    /// 0 to 1, on the same scale as the desktop's volume sliders.
    pub volume: f64,
    pub mute: bool,
}

impl Default for Level {
    fn default() -> Self {
        Self { volume: 1.0, mute: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppLevels {
    pub hear: Level,
    pub stream: Level,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mix {
    pub on: bool,
    pub mic: Level,
    /// By app name. Apps that aren't listed are at full volume in both.
    pub apps: BTreeMap<String, AppLevels>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundPrefs {
    pub effects: Effects,
    pub mix: Mix,
}

impl SoundPrefs {
    pub fn path() -> Option<PathBuf> {
        Some(files::folder("XDG_CONFIG_HOME", ".config")?.join("sound.json"))
    }

    /// A missing or damaged file means everything is off.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .map(Self::sane)
                .inspect_err(|e| eprintln!("{} is damaged: {e}", path.display()))
                .unwrap_or_default(),
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("could not read {}: {e}", path.display());
                }
                Self::default()
            }
        }
    }

    /// Apps at full volume aren't listed, so they are left out.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut tidy = self.clone();
        tidy.mix.apps.retain(|_, levels| *levels != AppLevels::default());
        files::write(path, &serde_json::to_string_pretty(&tidy)?)
    }

    pub fn wants_helper(&self) -> bool {
        self.effects.on || self.mix.on
    }

    /// Change something in the file and leave the rest as it is.
    pub fn change(path: &Path, change: impl FnOnce(&mut Self)) -> Result<(), String> {
        if let Some(moved) = files::rescue::<Self>(path)? {
            eprintln!("{moved}");
        }
        let before = Self::load(path);
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return Ok(());
        }
        after.save(path).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn sane(mut self) -> Self {
        self.effects = self.effects.sane();
        let levels = self.mix.apps.values_mut().flat_map(|a| [&mut a.hear, &mut a.stream]);
        for level in levels.chain([&mut self.mix.mic]) {
            level.volume = level.volume.clamp(0.0, 1.0);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_what_it_saved_and_limits_what_it_didnt() {
        let folder = std::env::temp_dir().join(format!("wave3-sound-{}", std::process::id()));
        let path = folder.join("sound.json");
        assert_eq!(SoundPrefs::load(&path), SoundPrefs::default());
        assert!(!SoundPrefs::default().wants_helper());

        let mut mine = SoundPrefs::default();
        mine.effects = Effects { on: true, low_cut: LowCut::Strong, bass: -3.0, ..mine.effects };
        let quiet = Level { volume: 0.25, mute: true };
        mine.mix.apps.insert("Zen".into(), AppLevels { stream: quiet, ..Default::default() });
        let mut more = mine.clone();
        more.mix.apps.insert("At full volume".into(), AppLevels::default());
        more.save(&path).unwrap();
        assert_eq!(SoundPrefs::load(&path), mine);

        std::fs::write(&path, r#"{"effects":{"bass":900},"mix":{"mic":{"volume":50}}}"#).unwrap();
        let loud = SoundPrefs::load(&path);
        assert_eq!((loud.effects.bass, loud.mix.mic.volume), (12.0, 1.0));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
