//! One file with everything the user chose, for another computer or a reinstall.

use crate::prefs::SoundPrefs;
use crate::presets::{self, Presets};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use wave3_ipc::prefs::Prefs;
use wave3_ipc::{Wave3Proxy, explain, files};

/// Raised when an older app could no longer read the file.
const FORMAT: u32 = 1;
/// Ours are a few kilobytes. Anything this big is the wrong file.
const TOO_BIG: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// Also how a backup is told from any other JSON file.
    #[serde(rename = "wave3-backup")]
    format: u32,
    settings: Prefs,
    sound: SoundPrefs,
    presets: Presets,
    /// The remembered mic settings, by name.
    mic: BTreeMap<String, String>,
}

/// Where the user's files are.
pub struct Places {
    pub settings: PathBuf,
    pub sound: PathBuf,
    pub presets: PathBuf,
    /// Gets a backup of what was there before each restore.
    pub undo: PathBuf,
}

impl Places {
    pub fn usual() -> Option<Self> {
        Some(Self {
            settings: Prefs::path()?,
            sound: SoundPrefs::path()?,
            presets: presets::path()?,
            undo: files::folder("XDG_STATE_HOME", ".local/state")?.join("before-restore.json"),
        })
    }
}

/// What is in one of our files. None yet means the defaults, but damage is an
/// error: a backup without the user's presets would be a nasty surprise.
fn read<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

impl Backup {
    fn collect(places: &Places, mic: BTreeMap<String, String>) -> Result<Self, String> {
        Ok(Self {
            format: FORMAT,
            settings: read(&places.settings)?,
            sound: read::<SoundPrefs>(&places.sound)?.sane(),
            presets: read(&places.presets)?,
            mic,
        })
    }

    fn open(path: &Path) -> Result<Self, String> {
        let said = |e: io::Error| format!("{}: {e}", path.display());
        if std::fs::metadata(path).map_err(said)?.len() > TOO_BIG {
            return Err("That file is far too big to be a Wave:3 backup.".into());
        }
        let text = std::fs::read_to_string(path).map_err(said)?;
        let any: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| "That file isn't a Wave:3 backup.")?;
        match any.get("wave3-backup").and_then(|n| n.as_u64()) {
            None => Err("That file isn't a Wave:3 backup.".into()),
            Some(n) if n > FORMAT.into() => {
                Err("That backup was made by a newer version of this app.".into())
            }
            Some(_) => serde_json::from_value::<Self>(any)
                .map(|b| Self { sound: b.sound.sane(), ..b })
                .map_err(|e| format!("That backup is damaged: {e}")),
        }
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        files::write_file(path, &text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn put_back(&self, places: &Places) -> Result<(), String> {
        let said = |e: io::Error| format!("Only part of the backup was restored: {e}");
        self.settings.save(&places.settings).map_err(said)?;
        self.sound.save(&places.sound).map_err(said)?;
        presets::save(&places.presets, &self.presets).map_err(said)
    }
}

/// Save everything to a file. Don't call this from a thread that uses zbus.
pub fn save(to: &Path) -> Result<(), String> {
    let places = Places::usual().ok_or("HOME is not set")?;
    zbus::block_on(async {
        let bus = zbus::Connection::session().await.map_err(|e| explain(&e))?;
        let service = Wave3Proxy::new(&bus).await.map_err(|e| explain(&e))?;
        let mic = service.remembered().await.map_err(|e| explain(&e))?;
        Backup::collect(&places, mic)?.write(to)
    })
}

/// Replace everything with what is in a file. What was there before is kept in
/// a backup of its own, whose path this returns.
pub fn restore(from: &Path) -> Result<PathBuf, String> {
    let places = Places::usual().ok_or("HOME is not set")?;
    let new = Backup::open(from)?;
    zbus::block_on(async {
        let bus = zbus::Connection::session().await.map_err(|e| explain(&e))?;
        let service = Wave3Proxy::new(&bus).await.map_err(|e| explain(&e))?;
        let mic = service.remembered().await.map_err(|e| explain(&e))?;
        let folder = places.undo.parent().unwrap_or(Path::new("."));
        files::create_folder(folder).map_err(|e| e.to_string())?;
        Backup::collect(&places, mic)?.write(&places.undo)?;
        new.put_back(&places)?;
        service.set_remembered(new.mic.clone()).await.map_err(|e| explain(&e))?;
        Ok(places.undo.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::{AppLevels, Level};
    use wave3_ipc::prefs::Colors;

    #[test]
    fn everything_comes_back_and_other_files_are_refused() {
        let folder = std::env::temp_dir().join(format!("wave3-backup-{}", std::process::id()));
        let places = |name: &str| Places {
            settings: folder.join(name).join("settings.json"),
            sound: folder.join(name).join("sound.json"),
            presets: folder.join(name).join("presets.json"),
            undo: folder.join(name).join("undo.json"),
        };
        let (old, new) = (places("old"), places("new"));
        Prefs { colors: Colors::Nord, tray: false, ..Prefs::default() }.save(&old.settings).unwrap();
        let mut sound = SoundPrefs::default();
        sound.effects.bass = 3.0;
        let quiet = AppLevels { hear: Level { volume: 0.2, mute: false }, ..Default::default() };
        sound.mix.apps.insert("Zen".into(), quiet);
        sound.save(&old.sound).unwrap();
        let calls = Presets::from([("Calls".into(), [("gain".into(), "11".into())].into())]);
        presets::save(&old.presets, &calls).unwrap();
        let mic = BTreeMap::from([("gain".into(), "18".into())]);

        let file = folder.join("my backup.json");
        let backup = Backup::collect(&old, mic).unwrap();
        backup.write(&file).unwrap();
        let read_back = Backup::open(&file).unwrap();
        assert_eq!(read_back, backup);
        read_back.put_back(&new).unwrap();
        for (a, b) in [(&old.settings, &new.settings), (&old.sound, &new.sound), (&old.presets, &new.presets)] {
            assert_eq!(std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
        }

        for (text, why) in [
            ("hello", "isn't a Wave:3 backup"),
            (r#"{"gain": "11"}"#, "isn't a Wave:3 backup"),
            (r#"{"wave3-backup": 99}"#, "newer version"),
            (r#"{"wave3-backup": 1}"#, "damaged"),
        ] {
            std::fs::write(&file, text).unwrap();
            assert!(Backup::open(&file).unwrap_err().contains(why), "{text}");
        }
        std::fs::write(&old.presets, "{ not json").unwrap();
        assert!(Backup::collect(&old, BTreeMap::new()).is_err(), "damage is never left out quietly");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
