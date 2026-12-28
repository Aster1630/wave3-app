//! The window.

mod autogain;
mod colors;
mod draw;
mod echo;
mod meter;
mod style;
mod view;

use autogain::Advice;
use draw::FLOOR;
use futures_lite::{Stream, StreamExt};
use iced::futures::channel::mpsc;
use iced::theme::Mode;
use iced::widget::operation::{AbsoluteOffset, scroll_to};
use iced::{Subscription, Task};
use meter::Reading;
use std::path::PathBuf;
use std::process::Command;
use view::view;
use wave3_device::{UDEV_RELOAD, UDEV_RULE, UDEV_RULE_PATH};
use wave3_ipc::client::{Client, Event};
use wave3_ipc::prefs::Prefs;
use wave3_ipc::{Snapshot, files, launch, portal};
use wave3_proto::Field;
use wave3_sound::control::{Change, Controls};
use wave3_sound::graph::{Graph, watch};
use wave3_sound::backup;
use wave3_sound::prefs::{AppLevels, Effects, SoundPrefs};
use wave3_sound::presets::{self, Presets};
use wave3_sound::{EFFECTS_MIC, MIC_SEND, hear, send};

/// This many 50 ms readings of pure zeros mean the mic is stuck.
const SILENT_READINGS: u32 = 30;
/// How many readings a peak stays marked: 1.5 seconds.
const HOLD: u32 = 30;
/// How long the sound helper may take before something must be wrong.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(6);
/// The scrolling part of the window.
const PAGE: &str = "page";

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Page {
    #[default]
    Mic,
    Mixer,
    Effects,
    Settings,
}

/// What the level meter is being used for.
#[derive(Debug, Clone, PartialEq, Default)]
enum Listening {
    #[default]
    No,
    Test,
    /// Collecting levels to work out a good gain.
    AutoGain(Vec<f32>),
}

/// One of the two volumes an app has in the stream mix.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Hear,
    Stream,
}

/// Whose volume is meant in the mixer.
#[derive(Debug, Clone, PartialEq)]
enum Channel {
    /// The mic, which only has a stream volume.
    Mic,
    App(String, Side),
}

#[derive(Default)]
struct App {
    page: Page,
    prefs: Prefs,
    /// `None` in tests, so they can't touch the user's files.
    prefs_path: Option<PathBuf>,
    /// Whether the desktop is light or dark.
    desktop: Mode,

    client: Option<Client>,
    /// `None` until the background service answers.
    state: Option<Snapshot>,
    service_stopped: bool,
    /// The slider being dragged. Updates from the mic mustn't move it.
    dragging: Option<Field>,
    notice: Option<String>,
    busy: bool,

    listening: Listening,
    level: f32,
    /// The loudest recent level, and for how many readings it has stood.
    peak: f32,
    peak_age: u32,
    silent_for: u32,
    /// What came of the last auto gain.
    advice: Option<String>,
    echo: Option<echo::Step>,

    presets: Presets,
    presets_path: Option<PathBuf>,
    preset_name: String,

    sound: SoundPrefs,
    /// What was in the file when we last read or wrote it.
    sound_on_disk: SoundPrefs,
    sound_path: Option<PathBuf>,
    controls: Option<Controls>,
    /// What is playing. Only kept up to date on the pages that show it.
    graph: Option<Graph>,
    /// A mixer slider is being dragged; the newest picture waits here.
    mixing: bool,
    waiting: Option<Graph>,
    noise_plugin: bool,
    /// Counts what we waited for, so an old wait can't end a new one.
    waits: u32,
    /// The sound helper has had long enough to start.
    overdue: bool,
    /// Which keyboard shortcuts work, in words.
    shortcuts: String,
    /// How the last backup went, when it went well.
    backup: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Go(Page),
    Prefer(Prefs),
    Desktop(Mode),
    Dismiss,
    Connected(Client),
    Service(Event),
    Slide(Field, f64),
    SlideDone,
    Switch(Field, bool),
    Dial(&'static str),
    Save,
    Forget,
    Test(bool),
    AutoGain,
    Meter(Reading),
    Echo,
    EchoStep(echo::Step),
    PresetName(String),
    SavePreset,
    UsePreset(String),
    DeletePreset(String),
    Sound(Option<Box<Graph>>),
    Volume(Channel, f64),
    Mute(Channel, bool),
    MixDone,
    UseDevice(u32),
    StreamMix(bool),
    ForgetClosedApps,
    Effects(Effects),
    /// The same, but while a slider moves: don't save yet.
    EffectsMoving(Effects),
    EffectsDone,
    Overdue(u32),
    GrantAccess,
    StartService,
    CommandDone(Result<(), String>),
    /// The tray, `wave3ctl` or someone else wrote one of our files.
    FilesChanged,
    ChangeShortcuts,
    SaveBackup,
    RestoreBackup,
    /// `None` means the user changed their mind.
    BackupDone(Result<Option<String>, String>),
    Open(&'static str),
}

/// Show the tray icon without waiting for the next login. Does nothing when it
/// is already there, or when the desktop has no tray.
fn start_tray() -> zbus::Result<()> {
    let has_tray = zbus::block_on(async {
        let bus = zbus::Connection::session().await?;
        let names = zbus::fdo::DBusProxy::new(&bus).await?;
        let watcher = "org.kde.StatusNotifierWatcher".try_into().expect("a valid name");
        zbus::Result::Ok(names.name_has_owner(watcher).await?)
    })?;
    if has_tray {
        launch("wave3-tray")?;
    }
    Ok(())
}

fn show_tray() {
    std::thread::spawn(|| {
        if let Err(e) = start_tray() {
            eprintln!("could not start the tray icon: {e}");
        }
    });
}

fn load() -> App {
    let mut trouble = Vec::new();
    let prefs_path = usable::<Prefs>(Prefs::path(), &mut trouble);
    let sound_path = usable::<SoundPrefs>(SoundPrefs::path(), &mut trouble);
    let mut app = App {
        prefs: Prefs::load(),
        prefs_path,
        sound_path,
        controls: Some(Controls::start(|why| eprintln!("{why}"))),
        noise_plugin: wave3_sound::helper::noise_plugin().is_some(),
        ..Default::default()
    };
    app.sound = app.sound_path.as_deref().map(SoundPrefs::load).unwrap_or_default();
    app.sound_on_disk = app.sound.clone();
    if let Some(path) = presets::path() {
        match presets::load(&path) {
            Ok(presets) => (app.presets, app.presets_path) = (presets, Some(path)),
            // Without a path nothing is saved, so the damaged file stays as it is.
            Err(e) => trouble.push(format!("Your presets couldn't be read: {e}")),
        }
    }
    app.notice = (!trouble.is_empty()).then(|| trouble.join("\n"));
    app
}

/// The path of a file with choices, or `None` if saving would destroy it.
fn usable<T: serde::de::DeserializeOwned>(
    path: Option<PathBuf>,
    trouble: &mut Vec<String>,
) -> Option<PathBuf> {
    let path = path?;
    match files::rescue::<T>(&path) {
        Ok(moved) => {
            trouble.extend(moved);
            Some(path)
        }
        Err(why) => {
            trouble.push(format!("{why}. Changes won't be saved."));
            None
        }
    }
}

fn main() -> iced::Result {
    if Prefs::load().tray {
        show_tray();
    }
    iced::application(|| (load(), iced::system::theme().map(Message::Desktop)), update, view)
        .title("Wave:3")
        .subscription(subscription)
        .theme(|app: &App| colors::theme(app.prefs.colors, app.dark()))
        .scale_factor(|app| app.prefs.size.scale())
        .settings(iced::Settings { default_text_size: view::TEXT.into(), ..Default::default() })
        .window(iced::window::Settings {
            size: (980.0, 640.0).into(),
            min_size: Some((640.0, 420.0).into()),
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "org.aetherassembly.Wave3".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

fn subscription(app: &App) -> Subscription<Message> {
    let mut all = vec![
        Subscription::run(service_events),
        Subscription::run(file_changes),
        iced::system::theme_changes().map(Message::Desktop),
    ];
    if app.listening != Listening::No {
        all.push(Subscription::run(meter::readings).map(Message::Meter));
    }
    if matches!(app.page, Page::Mixer | Page::Effects) {
        all.push(Subscription::run(sound_events));
    }
    Subscription::batch(all)
}

fn service_events() -> impl Stream<Item = Message> {
    let (sender, receiver) = mpsc::unbounded();
    let events = sender.clone();
    let client = Client::start(move |event| {
        let _ = events.unbounded_send(Message::Service(event));
    });
    let _ = sender.unbounded_send(Message::Connected(client));
    receiver
}

/// Says when any of our settings files was written, by whomever.
fn file_changes() -> impl Stream<Item = Message> {
    let (sender, receiver) = mpsc::unbounded();
    std::thread::spawn(move || {
        let files = [Prefs::path(), SoundPrefs::path(), presets::path()];
        let look = || {
            files.each_ref().map(|path| std::fs::metadata(path.as_ref()?).ok()?.modified().ok())
        };
        let mut seen = look();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let now = look();
            if now != seen {
                seen = now;
                if sender.unbounded_send(Message::FilesChanged).is_err() {
                    return;
                }
            }
        }
    });
    receiver
}

fn sound_events() -> impl Stream<Item = Message> {
    let (sender, receiver) = mpsc::unbounded();
    let events = sender.clone();
    let watching = watch(move |graph| {
        let graph = graph.map(|g| Box::new(g.clone()));
        events.unbounded_send(Message::Sound(graph)).is_ok()
    });
    if let Err(why) = &watching {
        eprintln!("{why}");
        let _ = sender.unbounded_send(Message::Sound(None));
    }
    receiver.inspect(move |_| {
        // Owned here, so it stops together with the stream.
        let _ = &watching;
    })
}

fn update(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Go(page) => {
            app.page = page;
            app.notice = None;
            app.advice = None;
            // The mic shouldn't stay open where nobody can see it.
            app.listening = Listening::No;
            (app.graph, app.waiting, app.mixing) = (None, None, false);
            let top = scroll_to(PAGE, AbsoluteOffset { x: 0.0, y: 0.0 });
            return Task::batch([top, app.wait()]);
        }
        Message::Prefer(prefs) => app.prefer(prefs),
        // "None" only means the desktop didn't say, so keep what is known.
        Message::Desktop(Mode::None) => {}
        Message::Desktop(mode) => app.desktop = mode,
        Message::Dismiss => app.notice = None,
        Message::Connected(client) => app.client = Some(client),
        Message::Service(Event::State(mut new)) => {
            app.service_stopped = false;
            if let (Some(field), Some(shown)) = (app.dragging, &app.state) {
                *number(&mut new, field) = *number(&mut shown.clone(), field);
            }
            if !new.has_settings() {
                app.listening = Listening::No;
            }
            app.state = Some(new);
        }
        Message::Service(Event::ServiceStopped) => {
            app.service_stopped = true;
            app.listening = Listening::No;
            app.state = None;
        }
        Message::Service(Event::Shortcuts(text)) => app.shortcuts = text,
        Message::Service(Event::Failed(why)) => app.notice = Some(why),
        Message::Slide(field, value) => {
            app.dragging = Some(field);
            if let Some(state) = &mut app.state {
                *number(state, field) = value;
            }
            app.send(|c| c.set(field, value));
        }
        Message::SlideDone => app.dragging = None,
        Message::Switch(field, on) => app.send(|c| c.set(field, if on { "on" } else { "off" })),
        Message::Dial(target) => app.send(|c| c.set(Field::Dial, target)),
        Message::Save => app.send(Client::save),
        Message::Forget => app.send(Client::forget),
        Message::ChangeShortcuts => app.send(Client::change_shortcuts),
        Message::Test(on) => app.listen(if on { Listening::Test } else { Listening::No }),
        Message::AutoGain => app.listen(Listening::AutoGain(Vec::new())),
        Message::Meter(Reading::Peak(peak)) => app.hear(peak),
        Message::Meter(Reading::Failed(why)) => {
            app.listening = Listening::No;
            app.notice = Some(why);
        }
        Message::Echo => {
            app.listening = Listening::No;
            app.notice = None;
            app.echo = Some(echo::Step::Recording);
            let mic = app.sound.effects.on.then(|| EFFECTS_MIC.to_string());
            return Task::run(echo::run(mic), Message::EchoStep);
        }
        Message::EchoStep(echo::Step::Done(result)) => {
            app.echo = None;
            app.notice = result.err();
        }
        Message::EchoStep(step) => app.echo = Some(step),
        Message::PresetName(name) => app.preset_name = name,
        Message::SavePreset => {
            let name = app.preset_name.trim().to_string();
            if let (Some(state), false) = (&app.state, name.is_empty()) {
                app.presets.insert(name, presets::capture(state, &app.sound.effects));
                app.preset_name.clear();
                app.save_presets();
            }
        }
        Message::UsePreset(name) => {
            let Some(preset) = app.presets.get(&name).cloned() else { return Task::none() };
            app.send(|c| presets::apply_to_mic(c, &preset));
            if let Some(effects) = presets::effects(&preset) {
                return app.use_effects(effects);
            }
        }
        Message::DeletePreset(name) => {
            app.presets.remove(&name);
            app.save_presets();
        }
        Message::Sound(graph) if app.mixing => app.waiting = graph.map(|g| *g),
        Message::Sound(graph) => {
            app.graph = graph.map(|g| *g);
            if app.graph.is_none() {
                app.notice =
                    Some("PipeWire stopped answering. Open this page again to retry.".into());
            }
        }
        Message::Volume(channel, volume) => {
            app.mixing = true;
            app.set_level(channel, Change::Volume(volume));
        }
        Message::Mute(channel, mute) => {
            app.set_level(channel, Change::Mute(mute));
            app.save_mix();
        }
        Message::MixDone => {
            app.mixing = false;
            if let Some(graph) = app.waiting.take() {
                app.graph = Some(graph);
            }
            app.save_mix();
        }
        Message::UseDevice(id) => app.control(id, Change::Default),
        Message::StreamMix(on) => {
            app.sound.mix.on = on;
            app.save_sound();
            return app.wait();
        }
        // Not the ones that are playing: they would suddenly get louder.
        Message::ForgetClosedApps => {
            let closed = app.closed_apps();
            app.sound.mix.apps.retain(|name, _| !closed.contains(name));
            app.save_sound();
        }
        Message::Effects(effects) => return app.use_effects(effects),
        Message::EffectsMoving(effects) => app.sound.effects = effects,
        Message::EffectsDone => app.save_sound(),
        Message::Overdue(wait) => app.overdue = wait == app.waits,
        Message::GrantAccess => return app.run(grant_access),
        Message::StartService => {
            return app.run(|| run("systemctl", &["--user", "start", "wave3d.service"]));
        }
        Message::CommandDone(result) => {
            app.busy = false;
            app.notice = result.err();
        }
        Message::FilesChanged => return app.read_again(),
        Message::SaveBackup => {
            return app.back_up(|| {
                let Some(path) = portal::pick_file("Save a backup", Some("wave3-backup.json"))? else {
                    return Ok(None);
                };
                backup::save(&path).map(|()| Some(format!("Saved to {}.", path.display())))
            });
        }
        Message::RestoreBackup => {
            return app.back_up(|| {
                let Some(path) = portal::pick_file("Restore a backup", None)? else { return Ok(None) };
                let undo = backup::restore(&path)?;
                Ok(Some(format!("Restored. What you had before is in {}.", undo.display())))
            });
        }
        Message::BackupDone(result) => {
            app.busy = false;
            match result {
                Ok(said) => app.backup = said,
                Err(why) => app.notice = Some(why),
            }
            return app.read_again();
        }
        Message::Open(link) => app.notice = open(link).err(),
    }
    Task::none()
}

impl App {
    fn dark(&self) -> bool {
        style::is_dark(self.prefs.look, self.desktop)
    }

    /// Use the new choices at once and keep them. The tray icon and the service
    /// read the same file, so they follow by themselves.
    fn prefer(&mut self, new: Prefs) {
        self.notice = None;
        let old = std::mem::replace(&mut self.prefs, new);
        let Some(path) = &self.prefs_path else { return };
        if let Err(e) = new.save(path) {
            self.notice = Some(format!("Your choice couldn't be saved: {e}"));
        } else if new.tray && !old.tray {
            show_tray();
        }
    }

    /// Give the sound helper some time before calling it a failure.
    fn wait(&mut self) -> Task<Message> {
        self.waits += 1;
        self.overdue = false;
        let wait = self.waits;
        if !self.sound.wants_helper() {
            return Task::none();
        }
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            std::thread::sleep(PATIENCE);
            let _ = sender.send(());
        });
        Task::perform(receiver, move |_| Message::Overdue(wait))
    }

    fn save_presets(&mut self) {
        let Some(path) = &self.presets_path else {
            self.notice = Some("Presets can't be saved, because the old ones couldn't be read.".into());
            return;
        };
        self.notice = presets::save(path, &self.presets)
            .err()
            .map(|e| format!("Your presets couldn't be saved: {e}"));
    }

    fn save_sound(&mut self) {
        let Some(path) = &self.sound_path else { return };
        self.notice =
            self.sound.save(path).err().map(|e| format!("Your choice couldn't be saved: {e}"));
        self.sound_on_disk = SoundPrefs::load(path);
    }

    fn use_effects(&mut self, effects: Effects) -> Task<Message> {
        let switched = self.sound.effects.on != effects.on;
        self.sound.effects = effects;
        self.save_sound();
        if switched { self.wait() } else { Task::none() }
    }

    /// Take over what others wrote to our files. Our own changes are saved at
    /// once, so all that can get lost here is a slider in the middle of a move.
    fn read_again(&mut self) -> Task<Message> {
        let old = self.prefs;
        if let Some(prefs) = self.prefs_path.as_deref().and_then(read) {
            self.prefs = prefs;
        }
        if self.prefs.tray && !old.tray {
            show_tray();
        }
        if let Some(presets) = self.presets_path.as_deref().and_then(read) {
            self.presets = presets;
        }
        let Some(sound) = self.sound_path.as_deref().and_then(read::<SoundPrefs>) else {
            return Task::none();
        };
        let sound = sound.sane();
        if sound == self.sound_on_disk {
            return Task::none();
        }
        let ran = self.sound.wants_helper();
        self.sound = sound.clone();
        self.sound_on_disk = sound;
        if self.sound.wants_helper() && !ran { self.wait() } else { Task::none() }
    }

    /// Run something that opens a file dialog.
    fn back_up(&mut self, work: fn() -> Result<Option<String>, String>) -> Task<Message> {
        (self.busy, self.notice, self.backup) = (true, None, None);
        in_background(work, Message::BackupDone)
    }

    /// Apps with a stream mix volume that aren't playing right now.
    fn closed_apps(&self) -> Vec<String> {
        let Some(graph) = &self.graph else { return Vec::new() };
        let playing = graph.apps();
        let saved = self.sound.mix.apps.iter().filter(|(_, l)| **l != AppLevels::default());
        saved.map(|(name, _)| name).filter(|n| playing.iter().all(|a| a.name != **n)).cloned().collect()
    }

    /// Without the stream mix, volumes belong to the apps and the desktop
    /// remembers them.
    fn save_mix(&mut self) {
        if self.sound.mix.on {
            self.save_sound();
        }
    }

    fn control(&self, node: u32, change: Change) {
        if let Some(controls) = &self.controls {
            controls.change(node, change);
        }
    }

    fn set_level(&mut self, channel: Channel, change: Change) {
        let Some(graph) = &mut self.graph else { return };
        let (level, nodes) = match &channel {
            Channel::Mic => (Some(&mut self.sound.mix.mic), graph.node(MIC_SEND).map(|n| n.id).into_iter().collect()),
            Channel::App(name, side) => {
                let Some(app) = graph.apps().into_iter().find(|a| a.name == *name) else { return };
                match graph.slot_of(&app).filter(|_| self.sound.mix.on) {
                    Some(slot) => {
                        let levels = self.sound.mix.apps.entry(name.clone()).or_default();
                        let (level, node) = match side {
                            Side::Hear => (&mut levels.hear, hear(slot)),
                            Side::Stream => (&mut levels.stream, send(slot)),
                        };
                        (Some(level), graph.node(&node).map(|n| n.id).into_iter().collect())
                    }
                    None => (None, app.streams),
                }
            }
        };
        let (volume, mute) = match change {
            Change::Volume(v) => (Some(v), None),
            Change::Mute(m) => (None, Some(m)),
            Change::Default => return,
        };
        if let Some(level) = level {
            level.volume = volume.unwrap_or(level.volume);
            level.mute = mute.unwrap_or(level.mute);
        }
        for node in &nodes {
            graph.expect(*node, volume, mute);
        }
        for node in nodes {
            self.control(node, change);
        }
    }

    fn listen(&mut self, to: Listening) {
        self.listening = to;
        self.notice = None;
        self.advice = None;
        (self.level, self.peak, self.peak_age, self.silent_for) = (FLOOR, FLOOR, 0, 0);
    }

    /// One reading from the meter.
    fn hear(&mut self, peak: Option<f32>) {
        self.silent_for = if peak.is_none() { self.silent_for + 1 } else { 0 };
        let now = peak.unwrap_or(FLOOR);
        // Jump up at once, fall back gently, so peaks can be read.
        self.level = now.max(self.level - 2.0).clamp(FLOOR, 0.0);
        self.peak_age += 1;
        if self.level >= self.peak || self.peak_age > HOLD {
            self.peak = self.level;
            self.peak_age = 0;
        }
        let Listening::AutoGain(readings) = &mut self.listening else { return };
        readings.push(now);
        if readings.len() < autogain::READINGS {
            return;
        }
        let readings = std::mem::take(readings);
        let Some(before) = self.state.as_ref().map(|s| s.gain) else { return };
        let advice = autogain::advise(before, &readings);
        self.listen(Listening::No);
        let (gain, said) = match advice {
            Advice::NotHeard => {
                self.advice = Some("I couldn't hear enough talking. Try again a bit closer.".into());
                return;
            }
            Advice::Set(g) if g == before => (g, format!("{g:.1} dB is already right.")),
            Advice::Set(g) => (g, format!("Gain changed from {before:.1} to {g:.1} dB.")),
            Advice::SetAndRepeat(g) => {
                (g, format!("That was very loud. Gain is now {g:.1} dB. Run it once more."))
            }
        };
        self.send(|c| c.set(Field::Gain, gain));
        self.advice = Some(said);
    }

    fn send(&mut self, action: impl FnOnce(&Client)) {
        self.notice = None;
        if let Some(client) = &self.client {
            action(client);
        }
    }

    /// Run a slow command without freezing the window.
    fn run(&mut self, work: fn() -> Result<(), String>) -> Task<Message> {
        self.busy = true;
        self.notice = None;
        in_background(work, Message::CommandDone)
    }
}

fn in_background<T: Send + 'static>(
    work: fn() -> Result<T, String>,
    done: fn(Result<T, String>) -> Message,
) -> Task<Message> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    Task::perform(receiver, move |result| {
        done(result.unwrap_or_else(|_| Err("The command crashed.".into())))
    })
}

/// One of our files, if it can be used. Missing means the defaults.
fn read<T: serde::de::DeserializeOwned + Default>(path: &std::path::Path) -> Option<T> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).ok(),
        Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(T::default),
    }
}

/// The value behind a slider.
fn number(state: &mut Snapshot, field: Field) -> &mut f64 {
    match field {
        Field::Gain => &mut state.gain,
        Field::HeadphoneVolume => &mut state.headphone_volume,
        Field::MonitorMix => &mut state.monitor_mix,
        other => unreachable!("{other} has no slider"),
    }
}

/// Ask for the admin password once and install the udev rule. The script and
/// the rule are compiled in, so root never runs a file a user could change.
fn grant_access() -> Result<(), String> {
    let script = format!("umask 022 && printf %s \"$1\" > {UDEV_RULE_PATH} && {UDEV_RELOAD}");
    run("pkexec", &["/bin/sh", "-c", &script, "wave3", UDEV_RULE])
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("Could not run {program}: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        // pkexec: 126 is "dialog dismissed", 127 is "not authorized".
        Some(126 | 127) if program == "pkexec" => Err("Permission wasn't given.".into()),
        _ => Err(format!("{program} failed: {}", String::from_utf8_lossy(&output.stderr).trim())),
    }
}

/// Open a web page in the user's browser. The app itself never goes online.
fn open(link: &str) -> Result<(), String> {
    let mut child = Command::new("xdg-open")
        .arg(link)
        .spawn()
        .map_err(|e| format!("Could not open {link}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests;
