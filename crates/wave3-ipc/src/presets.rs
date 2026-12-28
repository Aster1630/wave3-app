//! Named sets of mic settings: ~/.config/wave3/presets.json.

use crate::client::Client;
use crate::{Snapshot, files};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use wave3_proto::Field;

/// Setting names and values, in the form `Client::set` takes.
pub type Preset = BTreeMap<String, String>;
pub type Presets = BTreeMap<String, Preset>;

pub fn path() -> Option<PathBuf> {
    Some(files::folder("XDG_CONFIG_HOME", ".config")?.join("presets.json"))
}

pub fn load(path: &Path) -> io::Result<Presets> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Presets::new()),
        Err(e) => Err(e),
    }
}

pub fn save(path: &Path, presets: &Presets) -> io::Result<()> {
    files::write(path, &serde_json::to_string_pretty(presets)?)
}

/// Everything about the mic except mute and the dial, which are for the moment.
pub fn capture(state: &Snapshot) -> Preset {
    Field::ALL
        .into_iter()
        .filter(|f| f.is_remembered())
        .map(|f| (f.name().to_string(), state.text(f)))
        .collect()
}

/// What a preset may change. The file could have been edited by hand.
pub fn settings(preset: &Preset) -> impl Iterator<Item = (Field, &str)> {
    preset.iter().filter_map(|(name, value)| match name.parse::<Field>() {
        Ok(field) if field.is_remembered() => Some((field, value.as_str())),
        _ => {
            eprintln!("ignoring '{name}' in a preset");
            None
        }
    })
}

pub fn apply(client: &Client, preset: &Preset) {
    for (field, value) in settings(preset) {
        client.set(field, value);
    }
}

/// Whether the mic is set up like this right now.
pub fn matches(state: &Snapshot, preset: &Preset) -> bool {
    capture(state) == *preset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_holds_the_settings_but_not_mute_or_dial() {
        let mut state = Snapshot { gain: 23.5, clipguard: true, dial: "mic".into(), ..Default::default() };
        let calls = capture(&state);
        assert_eq!((calls["gain"].as_str(), calls["clipguard"].as_str()), ("23.5", "on"));
        assert!(!calls.contains_key("mute") && !calls.contains_key("dial"));
        state.mute = true;
        assert!(matches(&state, &calls));
        state.gain = 10.0;
        assert!(!matches(&state, &calls));

        let edited = Preset::from(["gain", "mute", "dial", "?"].map(|n| (n.into(), "1".into())));
        assert_eq!(settings(&edited).collect::<Vec<_>>(), [(Field::Gain, "1")]);

        let folder = std::env::temp_dir().join(format!("wave3-presets-{}", std::process::id()));
        let path = folder.join("presets.json");
        assert!(load(&path).unwrap().is_empty());
        let all = Presets::from([("Calls".into(), calls)]);
        save(&path, &all).unwrap();
        assert_eq!(load(&path).unwrap(), all);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err(), "damage must be noticed, not saved over");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
