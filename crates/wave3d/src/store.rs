//! Remembered settings: ~/.local/state/wave3/state.json, private to the user.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wave3_ipc::files;
use wave3_proto::{Field, Value};

/// Shortest time between two writes to disk.
const BETWEEN_WRITES: Duration = Duration::from_secs(2);

/// Setting names and values, as they are in the file.
pub type Raw = BTreeMap<String, String>;

#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    settings: BTreeMap<Field, Value>,
    written: Option<Instant>,
    unwritten: bool,
}

impl Store {
    /// A simulated mic gets its own file, so trying things out can never
    /// change what is restored to the real one.
    pub fn default_path(simulated: bool) -> Option<PathBuf> {
        let file = if simulated { "simulated.json" } else { "state.json" };
        Some(files::folder("XDG_STATE_HOME", ".local/state")?.join(file))
    }

    /// A damaged file is set aside rather than overwritten.
    pub fn load(path: PathBuf) -> Self {
        match files::rescue::<Raw>(&path) {
            Ok(None) => {}
            Ok(Some(moved)) => eprintln!("{moved}"),
            Err(why) => {
                eprintln!("{why}; nothing will be remembered");
                return Self::default();
            }
        }
        let raw = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Raw>(&text).ok())
            .unwrap_or_default();
        Self { path: Some(path), settings: parse(raw), ..Default::default() }
    }

    pub fn settings(&self) -> Vec<(Field, Value)> {
        self.settings.iter().map(|(f, v)| (*f, *v)).collect()
    }

    pub fn len(&self) -> usize {
        self.settings.len()
    }

    /// The settings by name, as they are in the file.
    pub fn raw(&self) -> Raw {
        self.settings.iter().map(|(f, v)| (f.name().to_string(), v.to_string())).collect()
    }

    /// Settings that make no sense are left out.
    pub fn replace(&mut self, raw: Raw) -> io::Result<()> {
        self.settings = parse(raw);
        self.write()
    }

    /// Fields that are never restored are skipped.
    pub fn remember(&mut self, values: &[(Field, Value)]) -> io::Result<()> {
        let before = self.settings.clone();
        self.settings.extend(values.iter().copied().filter(|(f, _)| f.is_remembered()));
        self.unwritten |= self.settings != before;
        self.write_if_due()
    }

    /// Writes changes, but not more than once every two seconds. Call regularly,
    /// so the last change of a burst is written too.
    pub fn write_if_due(&mut self) -> io::Result<()> {
        let recent = self.written.is_some_and(|t| t.elapsed() < BETWEEN_WRITES);
        if self.unwritten && !recent { self.write() } else { Ok(()) }
    }

    pub fn write_now(&mut self) -> io::Result<()> {
        if self.unwritten { self.write() } else { Ok(()) }
    }

    pub fn forget(&mut self) -> io::Result<()> {
        self.settings.clear();
        self.write()
    }

    fn write(&mut self) -> io::Result<()> {
        // Counts even if it fails, so a full disk isn't retried in a tight loop.
        self.written = Some(Instant::now());
        self.write_file()?;
        self.unwritten = false;
        Ok(())
    }

    fn write_file(&self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        files::write(path, &serde_json::to_string_pretty(&self.raw())?)
    }
}

fn parse(raw: Raw) -> BTreeMap<Field, Value> {
    let mut settings = BTreeMap::new();
    for (name, text) in raw {
        let parsed = name.parse::<Field>().and_then(|f| Ok((f, f.parse_value(&text)?)));
        match parsed {
            Ok((f, v)) if f.is_remembered() => {
                settings.insert(f, v);
            }
            Ok(_) => {}
            Err(e) => eprintln!("ignoring a remembered setting: {e}"),
        }
    }
    settings
}
