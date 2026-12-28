//! Tray icon: shows and toggles mute, opens the window.

use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, Submenu};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;
use wave3_ipc::client::{Client, Event};
use wave3_ipc::prefs::{Prefs, TrayClick};
use wave3_ipc::{Installed, Snapshot, Status, TRAY_NAME, installed, launch};
use wave3_proto::Field;
use wave3_sound::prefs::SoundPrefs;
use wave3_sound::presets::{self, Preset, Presets};

struct Tray {
    client: Client,
    /// `None` while the background service is stopped.
    state: Option<Snapshot>,
    presets: Presets,
}

enum Input {
    Service(Event),
    Presets(Presets),
}

/// The user's presets. Trouble with the file is for the window to report.
fn read_presets() -> Presets {
    presets::path().and_then(|path| presets::load(&path).ok()).unwrap_or_default()
}

impl Tray {
    fn ready(&self) -> Option<&Snapshot> {
        self.state.as_ref().filter(|s| s.status == Status::Ready)
    }

    fn muted(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.has_settings() && s.mute)
    }

    fn summary(&self) -> String {
        match &self.state {
            None => "Background service isn't running".into(),
            Some(s) => match s.status {
                Status::Ready | Status::ReadOnly if s.mute => "Muted".into(),
                Status::Ready | Status::ReadOnly => "Live".into(),
                Status::Denied => "Needs permission; open the window to fix".into(),
                Status::Absent => "Not plugged in".into(),
                Status::Error => s.detail.clone(),
            },
        }
    }

    fn clicked(&mut self, action: TrayClick) {
        match action {
            TrayClick::Open => open_window(),
            TrayClick::Mute => self.toggle_mute(),
        }
    }

    fn use_preset(&self, preset: &Preset) {
        presets::apply_to_mic(&self.client, preset);
        let done = SoundPrefs::path().map(|path| presets::apply_effects(&path, preset));
        if let Some(Err(why)) = done {
            eprintln!("the voice effects weren't changed: {why}");
        }
    }

    fn toggle_mute(&mut self) {
        if let Some(s) = self.ready() {
            self.client.set(Field::Mute, if s.mute { "off" } else { "on" });
        }
    }
}

fn open_window() {
    if let Err(e) = launch("wave3-gui") {
        eprintln!("could not open the window: {e}");
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "wave3".into()
    }
    fn title(&self) -> String {
        "Wave:3".into()
    }
    fn icon_name(&self) -> String {
        if self.muted() || self.ready().is_none() {
            "microphone-sensitivity-muted"
        } else {
            "microphone-sensitivity-high"
        }
        .into()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Wave:3".into(),
            description: self.summary(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.clicked(Prefs::load().tray_click);
    }
    /// Middle click.
    fn secondary_activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.clicked(match Prefs::load().tray_click {
            TrayClick::Open => TrayClick::Mute,
            TrayClick::Mute => TrayClick::Open,
        });
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem { label: self.summary(), enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Mute microphone".into(),
                checked: self.muted(),
                enabled: self.ready().is_some(),
                activate: Box::new(|tray: &mut Self, _| tray.toggle_mute()),
                ..Default::default()
            }
            .into(),
            Submenu {
                label: "Presets".into(),
                enabled: self.ready().is_some(),
                visible: !self.presets.is_empty(),
                submenu: self
                    .presets
                    .iter()
                    .map(|(name, preset)| {
                        let preset = preset.clone();
                        StandardItem {
                            // An underscore would mark a shortcut key.
                            label: name.replace('_', "__"),
                            activate: Box::new(move |tray: &mut Self, _| {
                                tray.use_preset(&preset);
                            }),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect(),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Open Wave:3".into(),
                icon_name: "configure".into(),
                activate: Box::new(|_, _| open_window()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit tray icon".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_, _| std::process::exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !Prefs::load().tray {
        return Ok(());
    }
    // The window starts the tray too, so make sure there is only one.
    let name = zbus::connection::Builder::session()
        .name(TRAY_NAME)
        .allow_name_replacements(false)
        .replace_existing_names(false);
    let _only_one = match zbus::block_on(name.build()) {
        Err(zbus::Error::NameTaken) => return Ok(()),
        connection => connection?,
    };

    let (sender, inputs) = mpsc::channel();
    let changes = sender.clone();
    let mut known = read_presets();
    let first = known.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        // Switched off in the settings.
        if !Prefs::load().tray {
            std::process::exit(0);
        }
        let presets = read_presets();
        if presets != known {
            known = presets.clone();
            let _ = changes.send(Input::Presets(presets));
        }
        match installed() {
            Installed::Same => {}
            Installed::Removed => std::process::exit(0),
            Installed::Replaced(new) => {
                // Become the new version. Only returns if that failed.
                let e = Command::new(new).exec();
                eprintln!("could not restart: {e}");
                std::process::exit(1);
            }
        }
    });

    let client = Client::start(move |event| {
        let _ = sender.send(Input::Service(event));
    });
    let tray = Tray { client, state: None, presets: first }.assume_sni_available(true).spawn()?;
    let mut shown = None;
    for input in inputs {
        let event = match input {
            Input::Service(event) => event,
            Input::Presets(presets) => {
                tray.update(|t| t.presets = presets);
                continue;
            }
        };
        match event {
            // Every update makes the desktop reload the menu, so skip those that
            // wouldn't look any different, such as a moving slider.
            Event::State(state) => {
                let looks = (state.status, state.mute, state.detail.clone());
                if shown.as_ref() == Some(&looks) {
                    continue;
                }
                shown = Some(looks);
                tray.update(|t| t.state = Some(state))
            }
            Event::Shortcuts(_) => Some(()),
            Event::ServiceStopped => {
                shown = None;
                tray.update(|t| t.state = None)
            }
            Event::Failed(why) => {
                eprintln!("{why}");
                continue;
            }
        };
    }
    Ok(())
}
