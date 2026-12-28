//! Named sets of mic settings and voice effects: ~/.config/wave3/presets.json.

use crate::prefs::{Effects, SoundPrefs};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use wave3_ipc::client::Client;
use wave3_ipc::{Snapshot, files};
use wave3_proto::Field;

/// Starts the name of every voice effect in a preset, such as `effects-bass`.
const EFFECTS: &str = "effects-";

/// Names and values. Those of the mic are in the form `Client::set` takes.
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
fn capture_mic(state: &Snapshot) -> Preset {
    Field::ALL
        .into_iter()
        .filter(|f| f.is_remembered())
        .map(|f| (f.name().to_string(), state.text(f)))
        .collect()
}

/// The mic and the voice effects as they are now.
pub fn capture(state: &Snapshot, effects: &Effects) -> Preset {
    let mut preset = capture_mic(state);
    for (name, value) in table(effects) {
        let text = match value {
            Value::Bool(on) => if on { "on" } else { "off" }.to_string(),
            Value::String(text) => text,
            other => other.to_string(),
        };
        preset.insert(format!("{EFFECTS}{name}"), text);
    }
    preset
}

fn table(effects: &Effects) -> Map<String, Value> {
    match serde_json::to_value(effects) {
        Ok(Value::Object(table)) => table,
        _ => unreachable!("effects are plain values with names"),
    }
}

/// The voice effects in a preset. `None` for one from before they were in there,
/// which leaves the effects alone.
pub fn effects(preset: &Preset) -> Option<Effects> {
    let mut found = false;
    let mut all = table(&Effects::default());
    for (name, value) in &mut all {
        let Some(text) = preset.get(&format!("{EFFECTS}{name}")) else { continue };
        found = true;
        let new = match value {
            Value::Bool(_) => Value::Bool(text == "on"),
            Value::Number(_) => text.parse::<f64>().map_or(value.clone(), Value::from),
            _ => Value::from(text.as_str()),
        };
        *value = new;
    }
    if !found {
        return None;
    }
    serde_json::from_value::<Effects>(Value::Object(all))
        .map(Effects::sane)
        .inspect_err(|e| eprintln!("ignoring the voice effects in a preset: {e}"))
        .ok()
}

/// What a preset may change. The file could have been edited by hand.
pub fn settings(preset: &Preset) -> impl Iterator<Item = (Field, &str)> {
    let mic = preset.iter().filter(|(name, _)| !name.starts_with(EFFECTS));
    mic.filter_map(|(name, value)| match name.parse::<Field>() {
        Ok(field) if field.is_remembered() => Some((field, value.as_str())),
        _ => {
            eprintln!("ignoring '{name}' in a preset");
            None
        }
    })
}

pub fn apply_to_mic(client: &Client, preset: &Preset) {
    for (field, value) in settings(preset) {
        client.set(field, value);
    }
}

/// Use a preset's voice effects. The service and the window follow the file.
pub fn apply_effects(sound: &Path, preset: &Preset) -> Result<(), String> {
    match effects(preset) {
        Some(effects) => SoundPrefs::change(sound, |prefs| prefs.effects = effects),
        None => Ok(()),
    }
}

/// Whether the mic and the effects are set up like this right now.
pub fn matches(state: &Snapshot, now: &Effects, preset: &Preset) -> bool {
    let mic: Preset = settings(preset).map(|(f, v)| (f.name().into(), v.into())).collect();
    mic == capture_mic(state) && effects(preset).is_none_or(|e| e == *now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::LowCut;

    #[test]
    fn a_preset_holds_the_settings_but_not_mute_or_dial() {
        let effects_now = Effects { on: true, bass: -2.5, low_cut: LowCut::Gentle, ..Default::default() };
        let mut state = Snapshot { gain: 23.5, clipguard: true, dial: "mic".into(), ..Default::default() };
        let calls = capture(&state, &effects_now);
        assert_eq!((calls["gain"].as_str(), calls["clipguard"].as_str()), ("23.5", "on"));
        assert_eq!((calls["effects-on"].as_str(), calls["effects-bass"].as_str()), ("on", "-2.5"));
        assert!(!calls.contains_key("mute") && !calls.contains_key("dial"));
        assert_eq!(effects(&calls), Some(effects_now));
        state.mute = true;
        assert!(matches(&state, &effects_now, &calls));
        assert!(!matches(&state, &Effects::default(), &calls));
        state.gain = 10.0;
        assert!(!matches(&state, &effects_now, &calls));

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

    #[test]
    fn presets_from_before_leave_the_effects_alone_and_edited_ones_are_limited() {
        let old = capture_mic(&Snapshot::default());
        assert_eq!(effects(&old), None);
        let now = Effects { on: true, ..Default::default() };
        assert!(matches(&Snapshot::default(), &now, &old));

        let folder = std::env::temp_dir().join(format!("wave3-preset-fx-{}", std::process::id()));
        let path = folder.join("sound.json");
        let mut mine = SoundPrefs::default();
        mine.mix.mic.volume = 0.5;
        mine.save(&path).unwrap();
        let loud = Preset::from([("effects-bass", "900"), ("effects-on", "on"), ("effects-mid", "?")]
            .map(|(name, value)| (name.into(), value.into())));
        apply_effects(&path, &loud).unwrap();
        let after = SoundPrefs::load(&path);
        assert_eq!((after.effects.bass, after.effects.mid, after.effects.on), (12.0, 0.0, true));
        assert_eq!(after.mix.mic.volume, 0.5, "the rest stays");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
