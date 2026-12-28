use super::*;
use iced::{Point, Settings, Size as Area};
use iced_test::Simulator;
use wave3_ipc::Status;
use wave3_ipc::prefs::{Colors, Look, Size, TrayClick};
use wave3_sound::prefs::{Level, LowCut};

const WINDOW: Area = Area::new(980.0, 640.0);

fn ready() -> Snapshot {
    Snapshot {
        status: Status::Ready,
        api: "5.4".into(),
        firmware: "1.2.4".into(),
        gain: 24.0,
        clipguard: true,
        headphone_volume: -18.0,
        monitor_mix: 50.0,
        dial: "mic".into(),
        remembered: 3,
        ..Default::default()
    }
}

fn on(page: Page, state: Snapshot) -> App {
    let presets = Presets::from([
        ("Calls".into(), presets::capture(&ready(), &Effects::default())),
        ("Streaming".into(), presets::capture(&Snapshot { gain: 30.0, ..ready() }, &Effects::default())),
    ]);
    App { page, state: Some(state), presets, noise_plugin: true, ..Default::default() }
}

/// Discord and a browser are playing. Both are in the stream mix.
fn mixer(mix_on: bool) -> App {
    let node = |id: u32, class: &str, name: &str, label: &str, factor: f64| {
        format!(
            r#"{{"id":{id},"type":"PipeWire:Interface:Node","info":{{"props":{{"media.class":"{class}",
            "node.name":"{name}","node.description":"{label}","application.name":"{label}"}},
            "params":{{"Props":[{{"mute":false,"channelVolumes":[{factor}]}}]}}}}}}"#
        )
    };
    let mut all = vec![
        node(1, "Audio/Sink", "headset", "HyperX Cloud Alpha S", 1.0),
        node(2, "Audio/Sink", "speakers", "Built-in Audio", 1.0),
        node(3, "Audio/Source", "alsa_input.usb-Elgato_Wave_3", "Elgato Wave 3 Mono", 1.0),
        node(10, "Stream/Output/Audio", "a", "Discord", 0.216),
        node(11, "Stream/Output/Audio", "b", "Zen", 1.0),
        node(12, "Stream/Output/Audio", "c", "Zen", 1.0),
    ];
    let mut metadata = vec![
        r#"{"subject":0,"key":"default.audio.sink","value":{"name":"headset"}}"#.to_string(),
        r#"{"subject":0,"key":"default.audio.source","value":{"name":"alsa_input.usb-Elgato_Wave_3"}}"#.into(),
    ];
    if mix_on {
        all.push(node(20, "Audio/Source", "wave3.mix", "Wave:3 Stream Mix", 1.0));
        for (slot, stream) in [(1, 10), (2, 11), (2, 12)] {
            all.push(node(20 + slot, "Stream/Output/Audio", &hear(slot as usize), "x", 1.0));
            all.push(node(30 + slot, "Stream/Output/Audio", &send(slot as usize), "x", 1.0));
            metadata.push(format!(
                r#"{{"subject":{stream},"key":"target.object","value":"wave3.slot.{slot}"}}"#
            ));
        }
    }
    all.push(format!(
        r#"{{"id":40,"type":"PipeWire:Interface:Metadata","props":{{"metadata.name":"default"}},"metadata":[{}]}}"#,
        metadata.join(",")
    ));
    let mut app = on(Page::Mixer, ready());
    app.graph = Some(Graph::parse(&format!("[{}]", all.join(","))).unwrap());
    app.sound.mix.on = mix_on;
    app
}

fn show(app: &App, area: Area) -> Simulator<'_, Message> {
    // The simulator's own font has no bold, which would mix two fonts.
    let settings = Settings {
        default_font: iced::Font::with_name("Open Sans"),
        default_text_size: view::TEXT.into(),
        ..Settings::default()
    };
    Simulator::with_size(settings, area, view(app))
}

/// Click a button or a switch's row by its label.
fn click(app: &App, label: &str) -> Vec<Message> {
    let mut ui = show(app, Area::new(980.0, 1400.0));
    ui.click(label).unwrap_or_else(|e| panic!("{label}: {e}"));
    ui.into_messages().collect()
}

/// Click a label, then let the app deal with what comes of it.
fn press(app: &mut App, label: &str) {
    for message in click(app, label) {
        let _ = update(app, message);
    }
}

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("wave3-window-{name}-{}", std::process::id()))
}

#[test]
fn buttons_and_switches_ask_for_the_right_change() {
    let (mic, settings) = (on(Page::Mic, ready()), on(Page::Settings, ready()));
    for (app, label, field, to) in [
        (&mic, "Clipguard", Field::Clipguard, false),
        (&mic, "Low cut", Field::LowCut, true),
        (&mic, "Gain lock", Field::GainLock, true),
        (&mic, "Mute headphones", Field::HeadphoneMute, true),
        (&settings, "Flip lights", Field::LedFlip, true),
        (&settings, "Live", Field::Mute, true),
    ] {
        let got = click(app, label);
        assert!(
            matches!(got[..], [Message::Switch(f, v)] if f == field && v == to),
            "{label}: {got:?}"
        );
    }
    assert!(matches!(click(&mic, "Mix")[..], [Message::Dial("mix")]));
    assert!(matches!(click(&settings, "Forget")[..], [Message::Forget]));
    assert!(matches!(click(&settings, "Save a backup")[..], [Message::SaveBackup]));
    assert!(matches!(click(&settings, "Restore one")[..], [Message::RestoreBackup]));
}

/// The switch sits inside a clickable row. One click must not count twice.
#[test]
fn clicking_the_switch_itself_flips_it_once() {
    let app = on(Page::Mic, ready());
    let mut ui = show(&app, WINDOW);
    let label = ui.find("Clipguard").unwrap().bounds();
    // The left column ends half way between the sidebar and the edge.
    let right_edge = 191.0 + 20.0 + (980.0 - 191.0 - 40.0 - 16.0) / 2.0;
    ui.point_at(Point::new(right_edge - 14.0 - 12.0, label.center_y() + 8.0));
    ui.simulate(iced_test::simulator::click());
    let got: Vec<_> = ui.into_messages().collect();
    assert!(matches!(got[..], [Message::Switch(Field::Clipguard, false)]), "{got:?}");
}

#[test]
fn every_page_fits_the_window_and_opens_from_every_other() {
    for (label, page, last) in [
        ("Microphone", Page::Mic, "Save current"),
        ("Mixer", Page::Mixer, "Zen"),
        ("Voice effects", Page::Effects, "Reset all effects"),
        ("Settings", Page::Settings, "Source code"),
    ] {
        for from in [Page::Mic, Page::Mixer, Page::Effects, Page::Settings] {
            let got = click(&on(from, ready()), label);
            assert!(matches!(got[..], [Message::Go(to)] if to == page), "{label}: {got:?}");
        }
        let app = if page == Page::Mixer { mixer(true) } else { on(page, ready()) };
        let end = show(&app, WINDOW).find(last).unwrap().bounds();
        assert!(end.y + end.height + 12.0 < WINDOW.height, "{label} needs scrolling: {end:?}");
    }
}

#[test]
fn preferences_change_one_thing_and_are_kept() {
    let path = folder("prefs").join("settings.json");
    // Works without a mic too.
    let mut app = on(Page::Settings, Snapshot::default());
    app.prefs_path = Some(path.clone());
    let was = Prefs::default();
    for (label, now) in [
        ("Dark", Prefs { look: Look::Dark, ..was }),
        ("Dracula", Prefs { colors: Colors::Dracula, ..was }),
        ("Larger", Prefs { size: Size::Larger, ..was }),
        ("Mute mic", Prefs { tray_click: TrayClick::Mute, ..was }),
        ("Put them back automatically", Prefs { restore: false, ..was }),
        ("Show the tray icon", Prefs { tray: false, ..was }),
        ("Use keyboard shortcuts", Prefs { shortcuts: true, ..was }),
    ] {
        app.prefs = was;
        press(&mut app, label);
        assert_eq!((app.prefs, Prefs::load_from(&path)), (now, now), "{label}");
    }
    std::fs::remove_dir_all(folder("prefs")).unwrap();
}

#[test]
fn the_theme_follows_the_desktop_until_told_otherwise() {
    let name = |look, desktop| {
        colors::theme(Colors::Standard, style::is_dark(look, desktop)).to_string()
    };
    assert_eq!(name(Look::System, Mode::Dark), "Standard dark");
    assert_eq!(name(Look::System, Mode::None), "Standard light");
    assert_eq!(name(Look::Light, Mode::Dark), "Standard light");
    let mut app = App::default();
    let _ = update(&mut app, Message::Desktop(Mode::Dark));
    let _ = update(&mut app, Message::Desktop(Mode::None));
    assert_eq!(app.desktop, Mode::Dark);
}

#[test]
fn nothing_on_the_mic_can_be_changed_in_read_only_mode() {
    let app = on(Page::Mic, Snapshot { status: Status::ReadOnly, ..ready() });
    for label in ["Clipguard", "Live", "Mix", "Auto gain", "Streaming"] {
        assert!(click(&app, label).is_empty(), "{label}");
    }
}

#[test]
fn missing_permission_and_stopped_service_offer_the_fix() {
    let denied = on(Page::Mic, Snapshot { status: Status::Denied, ..Default::default() });
    assert!(matches!(click(&denied, "Allow access")[..], [Message::GrantAccess]));
    let stopped = App { service_stopped: true, ..Default::default() };
    assert!(matches!(click(&stopped, "Start it")[..], [Message::StartService]));
}

#[test]
fn a_dragged_slider_is_not_pulled_back_by_the_mic() {
    let mut app = on(Page::Mic, ready());
    let _ = update(&mut app, Message::Slide(Field::Gain, 30.0));
    let stale = Snapshot { gain: 25.0, mute: true, ..ready() };
    let _ = update(&mut app, Message::Service(Event::State(stale.clone())));
    let shown = app.state.as_ref().unwrap();
    assert_eq!((shown.gain, shown.mute), (30.0, true));
    let _ = update(&mut app, Message::SlideDone);
    let _ = update(&mut app, Message::Service(Event::State(stale)));
    assert_eq!(app.state.unwrap().gain, 25.0);
}

#[test]
fn meter_notices_a_stuck_mic_and_stops_when_it_is_unplugged() {
    let mut app = on(Page::Mic, ready());
    press(&mut app, "Test");
    for _ in 0..SILENT_READINGS {
        let _ = update(&mut app, Message::Meter(Reading::Peak(None)));
    }
    assert!(show(&app, WINDOW)
        .find("The mic is sending pure silence. Unplug it, plug it back in, and test again.")
        .is_ok());
    let _ = update(&mut app, Message::Meter(Reading::Peak(Some(-14.0))));
    assert_eq!((app.level, app.silent_for), (-14.0, 0));
    // The marked peak stays a while after the level has dropped.
    let _ = update(&mut app, Message::Meter(Reading::Peak(Some(-40.0))));
    assert_eq!((app.level, app.peak), (-16.0, -14.0));
    let _ = update(&mut app, Message::Service(Event::State(Snapshot::default())));
    assert_eq!(app.listening, Listening::No);
    let _ = update(&mut app, Message::Test(true));
    let _ = update(&mut app, Message::Go(Page::Settings));
    assert_eq!(app.listening, Listening::No, "nothing may listen while the meter is hidden");
}

#[test]
fn auto_gain_listens_then_stops_and_says_what_it_did() {
    let mut app = on(Page::Mic, ready());
    press(&mut app, "Auto gain");
    for i in 0..autogain::READINGS {
        assert!(matches!(app.listening, Listening::AutoGain(_)), "stopped early at {i}");
        let _ = update(&mut app, Message::Meter(Reading::Peak(Some(-20.0))));
    }
    assert_eq!(app.listening, Listening::No);
    assert_eq!(app.advice.as_deref(), Some("Gain changed from 24.0 to 32.0 dB."));
}

#[test]
fn presets_can_be_saved_used_and_deleted() {
    let path = folder("presets").join("presets.json");
    let mut app = on(Page::Mic, Snapshot { gain: 11.0, ..ready() });
    app.presets_path = Some(path.clone());
    assert!(click(&app, "Save current").is_empty(), "it needs a name first");
    let _ = update(&mut app, Message::PresetName("  Late night ".into()));
    press(&mut app, "Save current");
    let saved = presets::load(&path).unwrap();
    assert_eq!((saved["Late night"]["gain"].as_str(), saved.len()), ("11", 3));
    assert!(matches!(&click(&app, "Streaming")[..], [Message::UsePreset(n)] if n == "Streaming"));
    let _ = update(&mut app, Message::DeletePreset("Late night".into()));
    assert_eq!(presets::load(&path).unwrap().len(), 2);
    std::fs::remove_dir_all(folder("presets")).unwrap();
}

#[test]
fn without_the_stream_mix_the_slider_moves_the_app_itself() {
    let mut app = mixer(false);
    app.sound_path = Some(folder("plain").join("sound.json"));
    let zen = Channel::App("Zen".into(), Side::Hear);
    let _ = update(&mut app, Message::Volume(zen.clone(), 0.3));
    let _ = update(&mut app, Message::MixDone);
    let _ = update(&mut app, Message::Mute(zen, true));
    let zen = &app.graph.as_ref().unwrap().apps()[1];
    assert_eq!((zen.volume, zen.mute, zen.streams.len()), (0.3, true, 2));
    assert!(!folder("plain").exists(), "the desktop remembers these, not us");
}

#[test]
fn in_the_stream_mix_both_volumes_are_separate_and_kept() {
    let path = folder("mix").join("sound.json");
    let mut app = mixer(true);
    app.sound_path = Some(path.clone());
    let zen = |side| Channel::App("Zen".into(), side);
    let _ = update(&mut app, Message::Volume(zen(Side::Stream), 0.2));
    let _ = update(&mut app, Message::MixDone);
    let _ = update(&mut app, Message::Mute(zen(Side::Hear), true));
    let _ = update(&mut app, Message::Volume(Channel::Mic, 0.7));
    let _ = update(&mut app, Message::MixDone);
    let kept = SoundPrefs::load(&path).mix;
    assert_eq!(kept, app.sound.mix);
    let levels = kept.apps["Zen"];
    assert_eq!((levels.hear.volume, levels.hear.mute), (1.0, true));
    assert_eq!((levels.stream.volume, levels.stream.mute), (0.2, false));
    assert_eq!(kept.mic.volume, 0.7);
    let graph = app.graph.as_ref().unwrap();
    assert_eq!(graph.apps()[1].volume, 1.0, "the app's own volume isn't touched");
    std::fs::remove_dir_all(folder("mix")).unwrap();
}

#[test]
fn only_closed_apps_are_forgotten() {
    let path = folder("forget").join("sound.json");
    let mut app = mixer(true);
    app.sound_path = Some(path.clone());
    assert!(show(&app, WINDOW).find("Forget closed apps").is_err(), "nothing to forget");
    let quiet = AppLevels { hear: Level { volume: 0.2, mute: false }, ..Default::default() };
    for name in ["Zen", "Old game", "Old player"] {
        app.sound.mix.apps.insert(name.into(), quiet);
    }
    assert!(show(&app, WINDOW).find("2 closed apps have saved volumes.").is_ok());
    press(&mut app, "Forget closed apps");
    let kept = SoundPrefs::load(&path).mix.apps;
    assert_eq!(kept.keys().collect::<Vec<_>>(), ["Zen"], "it's playing, so it stays quiet");
    std::fs::remove_dir_all(folder("forget")).unwrap();
}

#[test]
fn effects_are_saved_when_the_slider_is_let_go() {
    let path = folder("effects").join("sound.json");
    let mut app = on(Page::Effects, ready());
    app.sound_path = Some(path.clone());
    let _ = update(&mut app, Message::EffectsMoving(Effects { bass: 4.0, ..Default::default() }));
    assert!(!path.exists());
    let _ = update(&mut app, Message::EffectsDone);
    press(&mut app, "80 Hz");
    press(&mut app, "Use voice effects");
    let kept = SoundPrefs::load(&path).effects;
    assert_eq!((kept.on, kept.bass, kept.low_cut), (true, 4.0, LowCut::Gentle));
    press(&mut app, "Reset all effects");
    assert_eq!(SoundPrefs::load(&path).effects, Effects { on: true, ..Default::default() });
    app.noise_plugin = false;
    assert!(click(&app, "Remove background noise").is_empty());
    std::fs::remove_dir_all(folder("effects")).unwrap();
}

#[test]
fn a_helper_that_never_starts_is_reported() {
    let mut app = mixer(false);
    let _ = update(&mut app, Message::StreamMix(true));
    let old = app.waits;
    let _ = update(&mut app, Message::StreamMix(true));
    let failed = "It couldn't start. To see why, run: journalctl --user -u wave3d -n 50";
    let _ = update(&mut app, Message::Overdue(old));
    assert!(show(&app, WINDOW).find("Starting…").is_ok());
    let now = app.waits;
    let _ = update(&mut app, Message::Overdue(now));
    assert!(show(&app, WINDOW).find(failed).is_ok());
}

#[test]
fn author_and_links_show_in_every_state() {
    for state in [ready(), Snapshot::default()] {
        let app = on(Page::Settings, state);
        assert!(show(&app, WINDOW).find("Made by Aster (AetherAssembly). MIT License.").is_ok());
        for (label, link) in [
            ("Website", "https://aetherassembly.org"),
            ("Source code", "https://github.com/Aster1630/wave3-app"),
        ] {
            let got = click(&app, label);
            assert!(matches!(got[..], [Message::Open(to)] if to == link), "{label}: {got:?}");
        }
    }
}

fn states(look: Look) -> Vec<(&'static str, Area, App)> {
    let testing =
        App { listening: Listening::Test, level: -21.0, peak: -14.0, ..on(Page::Mic, ready()) };
    let stopped = App {
        service_stopped: true,
        notice: Some("systemctl failed: Unit wave3d.service not found.".into()),
        ..Default::default()
    };
    let read_only = Snapshot {
        status: Status::ReadOnly,
        detail: "this mic reports control version 5.9, and only 5.3 and 5.4 are known".into(),
        ..ready()
    };
    let running = r#"[{"id":1,"type":"PipeWire:Interface:Node","info":{"props":{
        "media.class":"Audio/Source","node.name":"wave3.mic"}}}]"#;
    let mut effects =
        App { graph: Some(Graph::parse(running).unwrap()), ..on(Page::Effects, ready()) };
    effects.sound.effects =
        Effects { on: true, bass: -2.0, treble: 3.5, compressor: 40.0, ..Default::default() };
    let mut closed = mixer(true);
    let quiet = AppLevels { hear: Level { volume: 0.2, mute: false }, ..Default::default() };
    closed.sound.mix.apps.insert("Old game".into(), quiet);
    let narrow = Area::new(640.0, 900.0);
    let mut shortcuts = on(Page::Settings, ready());
    shortcuts.prefs.shortcuts = true;
    shortcuts.shortcuts = "Mute or unmute: Ctrl+Alt+M. Talk while held: no key yet.".into();
    shortcuts.backup = Some("Saved to /home/alex/Documents/wave3-backup.json.".into());
    let colored = |page, colors| {
        let mut app = on(page, Snapshot { mute: page == Page::Effects, ..ready() });
        app.prefs.colors = colors;
        app
    };
    let mut states = vec![
        ("mic", WINDOW, on(Page::Mic, ready())),
        ("testing", WINDOW, testing),
        ("muted", WINDOW, on(Page::Mic, Snapshot { mute: true, ..ready() })),
        ("read-only", WINDOW, on(Page::Mic, read_only)),
        ("denied", WINDOW, on(Page::Mic, Snapshot { status: Status::Denied, ..Default::default() })),
        ("stopped", WINDOW, stopped),
        ("mixer", WINDOW, mixer(false)),
        ("mixer-stream", WINDOW, mixer(true)),
        ("effects", WINDOW, effects),
        ("settings", WINDOW, on(Page::Settings, ready())),
        ("shortcuts", WINDOW, shortcuts),
        ("nord", WINDOW, colored(Page::Mic, Colors::Nord)),
        ("dracula", WINDOW, colored(Page::Settings, Colors::Dracula)),
        ("catppuccin", WINDOW, colored(Page::Mic, Colors::Catppuccin)),
        ("gruvbox", WINDOW, colored(Page::Effects, Colors::Gruvbox)),
        ("narrow-settings", narrow, on(Page::Settings, ready())),
        ("narrow", narrow, on(Page::Mic, ready())),
        ("narrow-mixer", narrow, closed),
    ];
    for (_, _, app) in &mut states {
        app.prefs.look = look;
    }
    states
}

/// Draws every state. Set WAVE3_SHOTS=<folder> to keep the pictures.
#[test]
fn every_state_draws() {
    let all = [("light", states(Look::Light)), ("dark", states(Look::Dark))];
    let folder = std::env::var_os("WAVE3_SHOTS").map(PathBuf::from);
    // Drawing is slow without optimization, so share it between a few threads.
    let (next, count) = (std::sync::atomic::AtomicUsize::new(0), all[0].1.len() * 2);
    let draw = || {
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= count {
                return;
            }
            let (tone, states) = &all[i % 2];
            let (name, area, app) = &states[i / 2];
            let theme = colors::theme(app.prefs.colors, app.dark());
            let picture = show(app, *area).snapshot(&theme).unwrap();
            if let Some(folder) = &folder {
                assert!(picture.matches_image(folder.join(format!("{name}-{tone}.png"))).unwrap());
            }
        }
    };
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(draw);
        }
    });
}

/// The window's own sound code against a running PipeWire. Only does anything
/// on a test system with an output called "test.headset", never on a real one.
#[test]
#[ignore = "needs a private PipeWire with test devices"]
fn sound_controls_work_on_a_test_system() {
    use futures_lite::future::block_on;
    let mut events = Box::pin(sound_events());
    let mut app = App { page: Page::Mixer, ..Default::default() };
    app.controls = Some(Controls::start(|why| panic!("{why}")));
    let mut until = |app: &mut App, what: &str, done: &dyn Fn(&Graph) -> bool| {
        let start = std::time::Instant::now();
        while !app.graph.as_ref().is_some_and(done) {
            assert!(start.elapsed().as_secs() < 5, "never happened: {what}");
            let _ = update(app, block_on(events.next()).unwrap());
        }
        println!("{what}: {} ms", start.elapsed().as_millis());
    };
    until(&mut app, "found the app", &|g| g.apps().iter().any(|a| a.name == "Music"));
    assert!(app.graph.as_ref().unwrap().node("test.headset").is_some(), "not a test system");

    let music = Channel::App("Music".into(), Side::Hear);
    let _ = update(&mut app, Message::Volume(music.clone(), 0.5));
    let _ = update(&mut app, Message::MixDone);
    let _ = update(&mut app, Message::Mute(music, true));
    app.graph = None;
    until(&mut app, "volume and mute confirmed", &|g| {
        g.apps().iter().any(|a| a.name == "Music" && a.mute && (a.volume - 0.5).abs() < 0.01)
    });
    let speakers = app.graph.as_ref().unwrap().node("test.speakers").unwrap().id;
    let _ = update(&mut app, Message::UseDevice(speakers));
    until(&mut app, "output switched", &|g| g.default_output == "test.speakers");

    let level = block_on(Box::pin(meter::readings()).nth(20)).unwrap();
    println!("meter: {level:?}");
    assert!(matches!(level, Reading::Peak(Some(db)) if db > -40.0));
    let steps: Vec<_> = block_on(echo::run(None).collect());
    assert_eq!(steps, [echo::Step::Recording, echo::Step::Playing, echo::Step::Done(Ok(()))]);

    drop(events);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let left = Command::new("pgrep").args(["-x", "pw-dump|pw-record|pw-play"]).output().unwrap();
    println!("sound tools still open: {}", String::from_utf8_lossy(&left.stdout).lines().count());
}

#[test]
fn what_others_write_to_our_files_shows_up_and_isnt_overwritten() {
    let folder = folder("others");
    let (sound, prefs) = (folder.join("sound.json"), folder.join("settings.json"));
    let mut app = on(Page::Effects, ready());
    (app.sound_path, app.prefs_path) = (Some(sound.clone()), Some(prefs.clone()));
    SoundPrefs::change(&sound, |s| s.effects.bass = 4.0).unwrap();
    Prefs { size: Size::Large, ..Prefs::default() }.save(&prefs).unwrap();
    let _ = update(&mut app, Message::FilesChanged);
    assert_eq!((app.sound.effects.bass, app.prefs.size), (4.0, Size::Large));

    // A slider in the middle of a move isn't saved yet, and stays put.
    let moving = Effects { bass: 5.0, ..app.sound.effects };
    let _ = update(&mut app, Message::EffectsMoving(moving));
    let _ = update(&mut app, Message::FilesChanged);
    assert_eq!(app.sound.effects.bass, 5.0);
    // Half a file, or damage, changes nothing.
    std::fs::write(&prefs, "{").unwrap();
    let _ = update(&mut app, Message::FilesChanged);
    assert_eq!(app.prefs.size, Size::Large);
    std::fs::remove_dir_all(folder).unwrap();
}
