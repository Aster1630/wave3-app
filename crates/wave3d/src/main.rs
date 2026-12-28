//! wave3d: owns the mic, publishes its state on the session bus.

mod engine;
mod shortcuts;
mod sound;
mod store;

use async_signal::{Signal, Signals};
use engine::Engine;
use futures_lite::StreamExt;
use shortcuts::{Action, Keys, Shortcuts};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use store::{Raw, Store};
use wave3_device::{Connector, fake::FakeMic, system::AnyConnector, usb::UsbConnector};
use wave3_ipc::prefs::Prefs;
use wave3_ipc::{BUS_NAME, Installed, PATH, Snapshot, installed};
use zbus::object_server::SignalEmitter;
use zbus::{block_on, connection, fdo, interface};

const POLL: Duration = Duration::from_millis(500);
/// Looking for an unplugged mic needn't be as quick.
const POLL_ABSENT: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct Shared(Arc<Mutex<Engine>>);

impl Shared {
    fn engine(&self) -> MutexGuard<'_, Engine> {
        self.0.lock().expect("engine lock")
    }
}

struct Service(Shared, Keys);

#[interface(name = "org.aetherassembly.Wave3")]
impl Service {
    fn get_state(&self) -> Snapshot {
        self.0.engine().snapshot()
    }

    async fn set(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        setting: String,
        value: String,
    ) -> fdo::Result<String> {
        let result = self.0.engine().set(&setting, &value);
        self.announce(&emitter).await;
        result.map(|v| v.to_string()).map_err(fdo::Error::Failed)
    }

    async fn save(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<u32> {
        let result = self.0.engine().save();
        self.announce(&emitter).await;
        result.map_err(fdo::Error::Failed)
    }

    async fn restore(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        let result = self.0.engine().restore();
        self.announce(&emitter).await;
        result.map_err(fdo::Error::Failed)
    }

    async fn forget(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        let result = self.0.engine().forget();
        self.announce(&emitter).await;
        result.map_err(fdo::Error::Failed)
    }

    #[zbus(property)]
    fn shortcuts(&self) -> String {
        self.1.text()
    }

    fn change_shortcuts(&self) -> fdo::Result<()> {
        self.1.change().map_err(fdo::Error::Failed)
    }

    fn remembered(&self) -> Raw {
        self.0.engine().remembered()
    }

    async fn set_remembered(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        settings: Raw,
    ) -> fdo::Result<u32> {
        let result = self.0.engine().set_remembered(settings);
        self.announce(&emitter).await;
        result.map_err(fdo::Error::Failed)
    }

    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, state: Snapshot) -> zbus::Result<()>;
}

impl Service {
    /// The change is already made by now, so trouble here isn't the caller's.
    async fn announce(&self, emitter: &SignalEmitter<'_>) {
        let snapshot = self.0.engine().snapshot();
        if let Err(e) = Self::state_changed(emitter, snapshot).await {
            eprintln!("could not announce a change: {e}");
        }
    }
}

/// The user told their desktop that they don't want the shortcuts.
fn switch_shortcuts_off() {
    let Some(path) = Prefs::path() else { return };
    let prefs = Prefs { shortcuts: false, ..Prefs::load_from(&path) };
    if let Err(e) = prefs.save(&path) {
        eprintln!("could not switch the keyboard shortcuts off: {e}");
    }
}

/// Says when the service is asked to stop, so it can tidy up first.
fn stop_requests() -> std::io::Result<Receiver<()>> {
    let mut signals = Signals::new([Signal::Term, Signal::Int])?;
    let (sender, requests) = channel();
    std::thread::spawn(move || {
        block_on(signals.next());
        let _ = sender.send(());
    });
    Ok(requests)
}

/// True if much more wall time than awake time passed between two moments.
fn slept(awake: Duration, wall: Duration) -> bool {
    wall > awake + Duration::from_secs(5)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sound_too = std::env::args().nth(2).as_deref() == Some("--sound");
    let (connector, simulated): (Box<dyn Connector>, _) = match std::env::args().nth(1).as_deref() {
        None => (Box::new(AnyConnector::new(UsbConnector)), false),
        Some("--fake") => {
            eprintln!("using a simulated mic");
            (Box::new(FakeMic::new().connector()), true)
        }
        Some(_) => {
            eprintln!("usage: wave3d [--fake [--sound]]\n\n  --fake   use a simulated mic instead of a real one\n  --sound  allow effects and the stream mix with a simulated mic too");
            std::process::exit(2);
        }
    };
    let store = Store::load(Store::default_path(simulated).ok_or("HOME is not set")?);
    let shared = Shared(Arc::new(Mutex::new(Engine::new(connector, store, || {
        Prefs::load().restore
    }))));
    shared.engine().tick(Instant::now());

    let keys = Keys::default();
    // zbus keeps answering calls from its own thread between `block_on`s.
    let builder = connection::Builder::session()
        .serve_at(PATH, Service(shared.clone(), keys.clone()))
        .name(BUS_NAME)
        // By default a second copy would silently push out the first.
        .allow_name_replacements(false)
        .replace_existing_names(false);
    let connection = block_on(builder.build()).map_err(|e| match e {
        zbus::Error::NameTaken => "wave3d is already running".into(),
        e => Box::<dyn std::error::Error>::from(e),
    })?;
    let emitter = SignalEmitter::new(&connection, PATH)?;

    let stop = stop_requests()?;
    // Dropped, and with that stopped, whenever this function returns.
    let _sound = (!simulated || sound_too).then(sound::Sound::start);

    // The loop below announces what these change.
    let engine = shared.clone();
    let mut shortcuts = Shortcuts::new(keys.clone(), move |action| {
        let mut engine = engine.engine();
        let mute = match action {
            Action::Toggle => !engine.snapshot().mute,
            Action::Mute(mute) => mute,
        };
        if let Err(e) = engine.set("mute", if mute { "on" } else { "off" }) {
            eprintln!("a keyboard shortcut didn't work: {e}");
        }
    });
    let service = block_on(connection.object_server().interface::<_, Service>(PATH))?;
    let mut last_keys = keys.text();

    let mut last = shared.engine().snapshot();
    eprintln!("{:?} {}", last.status, last.detail);
    let mut before = (Instant::now(), SystemTime::now());
    loop {
        if shortcuts.follow(Prefs::load().shortcuts, Instant::now()) {
            switch_shortcuts_off();
        }
        if keys.text() != last_keys {
            last_keys = keys.text();
            block_on(async { service.get().await.shortcuts_changed(&emitter).await })?;
        }
        if stop.recv_timeout(if last.has_settings() { POLL } else { POLL_ABSENT }).is_ok() {
            shortcuts.stop();
            shared.engine().finish();
            return Ok(());
        }
        match installed() {
            Installed::Same => {}
            Installed::Removed => {
                shortcuts.stop();
                shared.engine().finish();
                eprintln!("the app was uninstalled; stopping");
                return Ok(());
            }
            Installed::Replaced(_) => {
                shortcuts.stop();
                shared.engine().finish();
                // A failure exit makes systemd start the new version.
                return Err("the app was updated; restarting".into());
            }
        }
        let now = Instant::now();
        let wall = before.1.elapsed().unwrap_or_default();
        let snapshot = {
            let mut engine = shared.engine();
            if slept(now - before.0, wall) {
                engine.woke_up(now);
            }
            engine.tick(now);
            engine.snapshot()
        };
        before = (now, SystemTime::now());
        if snapshot != last {
            if (snapshot.status, &snapshot.detail) != (last.status, &last.detail) {
                eprintln!("{:?} {}", snapshot.status, snapshot.detail);
            }
            block_on(Service::state_changed(&emitter, snapshot.clone()))?;
            last = snapshot;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simulated_mic_never_shares_the_real_settings_file() {
        let (real, simulated) = (Store::default_path(false), Store::default_path(true));
        assert!(real.is_some() && simulated.is_some());
        assert_ne!(real, simulated);
    }

    #[test]
    fn notices_sleep_but_not_a_slow_loop() {
        let s = Duration::from_secs;
        assert!(slept(s(1), s(600)));
        assert!(!slept(s(1), s(1)));
        assert!(!slept(s(30), s(30)));
    }
}
