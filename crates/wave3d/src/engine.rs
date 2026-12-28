//! Keeps one mic connected, its state current and its settings restored.
//! No D-Bus and no clock in here, so all of it can be tested.

use crate::store::{Raw, Store};
use std::time::{Duration, Instant};
use wave3_device::{Connector, Device, DeviceError, read_only_reason, update};
use wave3_ipc::{Snapshot, Status};
use wave3_proto::{Config, Field, Value};

/// The desktop restores its own idea of the mic volume a moment after the mic
/// appears, which overwrites the gain. So check again after these delays.
const RECHECK: [Duration; 2] = [Duration::from_millis(2500), Duration::from_millis(5000)];

pub struct Engine {
    connector: Box<dyn Connector>,
    device: Option<Box<dyn Device>>,
    store: Store,
    /// Whether the user wants settings put back without asking.
    may_restore: Box<dyn Fn() -> bool + Send>,
    restore_at: Vec<Instant>,
    snapshot: Snapshot,
    /// The last reading made no sense, although the ones before did.
    doubtful: bool,
}

impl Engine {
    pub fn new(
        connector: Box<dyn Connector>,
        store: Store,
        may_restore: impl Fn() -> bool + Send + 'static,
    ) -> Self {
        Self {
            connector,
            device: None,
            store,
            may_restore: Box::new(may_restore),
            restore_at: Vec::new(),
            snapshot: Snapshot::default(),
            doubtful: false,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot { remembered: self.store.len() as u32, ..self.snapshot.clone() }
    }

    /// Call regularly. Connects, restores and polls as needed.
    pub fn tick(&mut self, now: Instant) {
        if let Err(e) = self.try_tick(now) {
            self.lost(e);
        }
        if let Err(e) = self.store.write_if_due() {
            eprintln!("could not save settings: {e}");
        }
    }

    fn try_tick(&mut self, now: Instant) -> Result<(), DeviceError> {
        if self.device.is_none() {
            self.device = Some(self.connector.connect()?);
            self.schedule_restore(now);
        }
        if self.restore_at.iter().any(|t| *t <= now) {
            self.restore_at.retain(|t| *t > now);
            match self.write(&self.store.settings()) {
                Ok(_) => {}
                // Not fatal: the mic is still readable, and it is retried.
                Err(e @ (DeviceError::ReadOnly(_) | DeviceError::VerifyFailed { .. })) => {
                    eprintln!("could not restore settings: {e}");
                }
                Err(e) => return Err(e),
            }
        }
        let config = self.connected()?.read_config()?;
        self.observe(&config);
        Ok(())
    }

    /// The computer slept, and the mic may have lost power and its settings.
    pub fn woke_up(&mut self, now: Instant) {
        self.schedule_restore(now);
    }

    /// Call before exiting.
    pub fn finish(&mut self) {
        if let Err(e) = self.store.write_now() {
            eprintln!("could not save settings: {e}");
        }
    }

    fn schedule_restore(&mut self, now: Instant) {
        self.restore_at.clear();
        if !(self.may_restore)() {
            return;
        }
        self.restore_at.push(now);
        self.restore_at.extend(RECHECK.map(|d| now + d));
    }

    pub fn set(&mut self, name: &str, text: &str) -> Result<Value, String> {
        let field: Field = name.parse().map_err(|e| format!("{e}"))?;
        let value = field.parse_value(text).map_err(|e| e.to_string())?;
        let config = self.write(&[(field, value)]).map_err(|e| self.report(e))?;
        self.store
            .remember(&[(field, value)])
            .map_err(|e| format!("changed on the mic, but could not be remembered: {e}"))?;
        Ok(config.get(field).unwrap_or(value))
    }

    pub fn save(&mut self) -> Result<u32, String> {
        let config =
            self.connected().and_then(|d| d.read_config()).map_err(|e| self.report(e))?;
        if self.snapshot.status != Status::Ready {
            return Err(self.snapshot.detail.clone());
        }
        let all: Vec<_> =
            Field::ALL.into_iter().filter_map(|f| Some((f, config.get(f)?))).collect();
        self.store.remember(&all).and_then(|()| self.store.write_now()).map_err(|e| e.to_string())?;
        Ok(self.store.len() as u32)
    }

    pub fn restore(&mut self) -> Result<(), String> {
        self.write(&self.store.settings()).map(|_| ()).map_err(|e| self.report(e))
    }

    pub fn forget(&mut self) -> Result<(), String> {
        self.restore_at.clear();
        self.store.forget().map_err(|e| e.to_string())
    }

    pub fn remembered(&self) -> Raw {
        self.store.raw()
    }

    /// For restoring a backup. Without a mic, the settings wait for one.
    pub fn set_remembered(&mut self, settings: Raw) -> Result<u32, String> {
        self.restore_at.clear();
        self.store.replace(settings).map_err(|e| e.to_string())?;
        if self.device.is_some() {
            self.restore()?;
        }
        Ok(self.store.len() as u32)
    }

    fn connected(&mut self) -> Result<&mut dyn Device, DeviceError> {
        match &mut self.device {
            Some(d) => Ok(&mut **d),
            // Say why it isn't connected, not just that it isn't.
            None if self.snapshot.status == Status::Denied => Err(DeviceError::Denied),
            None => Err(DeviceError::Absent),
        }
    }

    fn write(&mut self, changes: &[(Field, Value)]) -> Result<Config, DeviceError> {
        let config = update(self.connected()?, changes)?;
        self.observe(&config);
        Ok(config)
    }

    /// Turn an error into text, dropping the connection if it is dead.
    fn report(&mut self, e: DeviceError) -> String {
        let text = e.to_string();
        if matches!(e, DeviceError::Absent | DeviceError::Denied | DeviceError::Usb(_) | DeviceError::Service(_)) {
            self.lost(e);
        }
        text
    }

    fn observe(&mut self, config: &Config) {
        let Some(device) = &self.device else { return };
        let version = device.version();
        let reason = read_only_reason(version, config);
        // A mic that was fine a moment ago gets a second look. Changes aren't
        // affected: `update` checks the block itself, every time.
        if let Some(why) = &reason
            && self.snapshot.status == Status::Ready
            && !self.doubtful
        {
            self.doubtful = true;
            eprintln!("odd reading, looking again: {why} [{}]", config.hex());
            return;
        }
        self.doubtful = false;
        let status = if reason.is_some() { Status::ReadOnly } else { Status::Ready };
        self.snapshot.fill(version, config);
        self.snapshot.status = status;
        self.snapshot.detail = reason.unwrap_or_default();
    }

    fn lost(&mut self, e: DeviceError) {
        self.device = None;
        let status = match e {
            DeviceError::Absent => Status::Absent,
            DeviceError::Denied => Status::Denied,
            _ => Status::Error,
        };
        self.snapshot = Snapshot { status, detail: e.to_string(), ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wave3_device::fake::FakeMic;

    struct Rig {
        mic: FakeMic,
        engine: Engine,
        now: Instant,
    }

    impl Rig {
        fn new() -> Self {
            let mic = FakeMic::new();
            let engine = Engine::new(Box::new(mic.connector()), Store::default(), || true);
            let mut rig = Self { mic, engine, now: Instant::now() };
            rig.tick_after(0);
            rig
        }
        fn tick_after(&mut self, ms: u64) -> Snapshot {
            self.now += Duration::from_millis(ms);
            self.engine.tick(self.now);
            self.engine.snapshot()
        }
    }

    #[test]
    fn settings_come_back_after_a_replug() {
        let mut rig = Rig::new();
        rig.engine.set("gain", "18").unwrap();
        rig.engine.set("clipguard", "on").unwrap();
        rig.engine.set("headphone-volume", "-22.5").unwrap();
        rig.engine.set("monitor-mix", "35").unwrap();
        rig.mic.unplug();
        assert_eq!(rig.tick_after(200).status, Status::Absent);
        rig.mic.plug_in();
        let s = rig.tick_after(200);
        assert_eq!(s.status, Status::Ready);
        assert_eq!(
            (s.gain, s.clipguard, s.headphone_volume, s.monitor_mix),
            (18.0, true, -22.5, 35.0)
        );
    }

    #[test]
    fn settings_stay_away_when_the_user_turned_restoring_off() {
        let mic = FakeMic::new();
        let mut engine = Engine::new(Box::new(mic.connector()), Store::default(), || false);
        let now = Instant::now();
        engine.tick(now);
        engine.set("gain", "18").unwrap();
        mic.unplug();
        engine.tick(now);
        mic.plug_in();
        engine.tick(now);
        engine.woke_up(now);
        engine.tick(now + Duration::from_secs(6));
        assert_eq!((engine.snapshot().gain, engine.snapshot().remembered), (40.0, 1));
        engine.restore().unwrap();
        assert_eq!(engine.snapshot().gain, 18.0, "asking for it still works");
    }

    #[test]
    fn mute_and_dial_are_not_restored() {
        let mut rig = Rig::new();
        rig.engine.set("mute", "on").unwrap();
        rig.engine.set("dial", "mix").unwrap();
        assert_eq!(rig.engine.snapshot().remembered, 0);
        rig.mic.plug_in();
        rig.engine.woke_up(rig.now);
        let s = rig.tick_after(0);
        assert_eq!((s.mute, s.dial.as_str()), (false, "mic"));
    }

    #[test]
    fn late_desktop_volume_restore_is_undone_then_left_alone() {
        let mut rig = Rig::new();
        rig.engine.set("gain", "18").unwrap();
        rig.mic.unplug();
        rig.tick_after(200);
        rig.mic.plug_in();
        rig.tick_after(200);
        rig.mic.poke(1, 40);
        assert_eq!(rig.tick_after(500).gain, 40.0);
        assert_eq!(rig.tick_after(2100).gain, 18.0);
        rig.tick_after(3000);
        // From here on it's the user's dial, and it must win.
        rig.mic.poke(1, 25);
        assert_eq!(rig.tick_after(60_000).gain, 25.0);
    }

    #[test]
    fn dial_changes_show_up_but_are_not_remembered() {
        let mut rig = Rig::new();
        rig.engine.set("gain", "18").unwrap();
        rig.tick_after(10_000);
        rig.mic.poke(1, 30);
        assert_eq!(rig.tick_after(200).gain, 30.0);
        rig.mic.plug_in();
        rig.engine.woke_up(rig.now);
        assert_eq!(rig.tick_after(0).gain, 18.0);
    }

    #[test]
    fn settings_come_back_after_sleep_without_a_replug() {
        let mut rig = Rig::new();
        rig.engine.set("low-cut", "on").unwrap();
        rig.tick_after(10_000);
        rig.mic.power_cycle();
        assert!(!rig.tick_after(200).low_cut);
        rig.engine.woke_up(rig.now);
        assert!(rig.tick_after(0).low_cut);
    }

    #[test]
    fn save_keeps_everything_restorable() {
        let mut rig = Rig::new();
        rig.mic.poke(1, 7);
        assert_eq!(rig.engine.save(), Ok(8));
        rig.mic.power_cycle();
        rig.engine.restore().unwrap();
        assert_eq!(rig.engine.snapshot().gain, 7.0);
        rig.engine.forget().unwrap();
        assert_eq!(rig.engine.snapshot().remembered, 0);
    }

    #[test]
    fn a_backup_is_used_now_or_when_the_mic_comes_back() {
        let raw = |gain: &str| Raw::from([("gain", gain), ("mute", "on"), ("low-cut", "?")].map(|(n, v)| (n.into(), v.into())));
        let mut rig = Rig::new();
        rig.engine.set("clipguard", "on").unwrap();
        assert_eq!(rig.engine.set_remembered(raw("12")), Ok(1));
        let s = rig.engine.snapshot();
        assert_eq!((s.gain, s.mute, s.remembered), (12.0, false, 1), "it replaces what was there");
        rig.mic.unplug();
        rig.tick_after(200);
        assert_eq!(rig.engine.set_remembered(raw("15")), Ok(1));
        assert_eq!(rig.engine.remembered(), Raw::from([("gain".into(), "15".into())]));
        rig.mic.plug_in();
        assert_eq!(rig.tick_after(200).gain, 15.0);
    }

    #[test]
    fn missing_permission_is_explained_and_recovers() {
        let mic = FakeMic::new();
        mic.set_denied(true);
        let mut engine = Engine::new(Box::new(mic.connector()), Store::default(), || true);
        let now = Instant::now();
        engine.tick(now);
        assert_eq!(engine.snapshot().status, Status::Denied);
        assert!(engine.set("gain", "10").unwrap_err().contains("wave3ctl setup"));
        mic.set_denied(false);
        engine.tick(now);
        assert_eq!(engine.snapshot().status, Status::Ready);
    }

    #[test]
    fn unknown_firmware_shows_values_but_refuses_changes() {
        let mic = FakeMic::new();
        mic.set_api(5, 9);
        let mut engine = Engine::new(Box::new(mic.connector()), Store::default(), || true);
        engine.tick(Instant::now());
        let s = engine.snapshot();
        assert_eq!((s.status, s.gain), (Status::ReadOnly, 40.0));
        assert!(engine.set("gain", "10").is_err());
        assert!(engine.save().is_err());
        assert_eq!(mic.write_count(), 0);
    }

    #[test]
    fn one_odd_reading_is_not_shown_but_never_written_over() {
        let mut rig = Rig::new();
        // Headphone volume, far above its 0 dB limit.
        rig.mic.poke(8, 0x7f);
        assert_eq!(rig.tick_after(500).status, Status::Ready);
        assert!(rig.engine.set("gain", "10").is_err());
        assert_eq!(rig.mic.write_count(), 0);
        assert_eq!(rig.tick_after(500).status, Status::ReadOnly);
        rig.mic.poke(8, 0xf6);
        assert_eq!(rig.tick_after(500).status, Status::Ready);
        rig.mic.poke(8, 0x7f);
        assert_eq!(rig.tick_after(500).status, Status::Ready, "each time gets a second look");
    }

    #[test]
    fn a_failed_change_is_not_remembered() {
        let mut rig = Rig::new();
        rig.mic.ignore_writes(true);
        assert!(rig.engine.set("gain", "10").is_err());
        assert!(rig.engine.set("gain", "999").is_err());
        assert!(rig.engine.set("nonsense", "1").is_err());
        assert_eq!(rig.engine.snapshot().remembered, 0);
    }

    #[test]
    fn a_dragged_slider_is_not_written_to_disk_every_time() {
        let dir = std::env::temp_dir().join(format!("wave3-drag-{}", std::process::id()));
        let path = dir.join("state.json");
        let on_disk = || Store::load(path.clone()).settings();
        let mut store = Store::load(path.clone());
        for gain in 1..=20 {
            store.remember(&[(Field::Gain, Value::Number(gain.into()))]).unwrap();
        }
        assert_eq!(on_disk(), [(Field::Gain, Value::Number(1.0))]);
        store.write_now().unwrap();
        assert_eq!(on_disk(), [(Field::Gain, Value::Number(20.0))]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn store_survives_a_restart_and_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("wave3-store-{}", std::process::id()));
        let path = dir.join("wave3/state.json");
        let mut store = Store::load(path.clone());
        store.remember(&[(Field::Gain, Value::Number(12.5)), (Field::Mute, Value::Bool(true))]).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(Store::load(path.clone()).settings(), [(Field::Gain, Value::Number(12.5))]);
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Store::load(path.clone()).len(), 0);
        assert!(path.with_extension("json.damaged").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
