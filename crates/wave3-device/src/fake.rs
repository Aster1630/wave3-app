//! A simulated Wave:3 for tests and for `wave3d --fake`.

use crate::{Connector, Device, DeviceError};
use std::sync::{Arc, Mutex};
use wave3_proto::{Config, Version};

/// What a freshly powered mic reports: gain 40 dB, everything else neutral.
const POWER_ON: [u8; 16] = [0, 0x28, 0, 0xec, 0, 0, 0, 0, 0xf6, 0, 0, 0x32, 1, 0, 0, 0];

struct State {
    config: [u8; 16],
    api: (u8, u8),
    plugged: bool,
    denied: bool,
    ignore_writes: bool,
    writes: usize,
    held: bool,
}

#[derive(Clone)]
pub struct FakeMic(Arc<Mutex<State>>);

impl Default for FakeMic {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMic {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(State {
            config: POWER_ON,
            api: (5, 4),
            plugged: true,
            denied: false,
            ignore_writes: false,
            writes: 0,
            held: false,
        })))
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }

    pub fn connector(&self) -> FakeConnector {
        FakeConnector(self.clone())
    }
    pub fn unplug(&self) {
        self.with(|s| s.plugged = false);
    }
    /// Plugging in resets settings, like the real mic.
    pub fn plug_in(&self) {
        self.with(|s| (s.plugged, s.config) = (true, POWER_ON));
    }
    /// Lose settings without disappearing from USB, as after suspend.
    pub fn power_cycle(&self) {
        self.with(|s| s.config = POWER_ON);
    }
    pub fn set_denied(&self, denied: bool) {
        self.with(|s| s.denied = denied);
    }
    pub fn set_api(&self, major: u8, minor: u8) {
        self.with(|s| s.api = (major, minor));
    }
    pub fn ignore_writes(&self, ignore: bool) {
        self.with(|s| s.ignore_writes = ignore);
    }
    /// Change a byte behind the app's back, like turning the dial.
    pub fn poke(&self, offset: usize, byte: u8) {
        self.with(|s| s.config[offset] = byte);
    }
    pub fn write_count(&self) -> usize {
        self.with(|s| s.writes)
    }
}

pub struct FakeConnector(FakeMic);

impl Connector for FakeConnector {
    fn connect(&mut self) -> Result<Box<dyn Device>, DeviceError> {
        self.0.with(|s| match (s.plugged, s.denied) {
            (false, _) => Err(DeviceError::Absent),
            (true, true) => Err(DeviceError::Denied),
            _ => Ok(()),
        })?;
        let version = Version { api: self.0.with(|s| s.api), firmware: Some((0, 0, 0)) };
        Ok(Box::new(FakeDevice { mic: self.0.clone(), version }))
    }
}

struct FakeDevice {
    mic: FakeMic,
    version: Version,
}

impl Device for FakeDevice {
    fn read_config(&mut self) -> Result<Config, DeviceError> {
        self.mic.with(|s| {
            if !s.plugged {
                return Err(DeviceError::Absent);
            }
            Ok(Config::from_bytes(&s.config)?)
        })
    }

    fn write_config(&mut self, config: &Config) -> Result<(), DeviceError> {
        self.mic.with(|s| {
            if !s.plugged {
                return Err(DeviceError::Absent);
            }
            s.writes += 1;
            if !s.ignore_writes {
                s.config = *config.bytes();
            }
            Ok(())
        })
    }

    fn version(&self) -> &Version {
        &self.version
    }

    fn hold(&mut self) -> Result<(), DeviceError> {
        while self.mic.with(|s| std::mem::replace(&mut s.held, true)) {
            std::thread::yield_now();
        }
        Ok(())
    }

    fn let_go(&mut self) {
        self.mic.with(|s| s.held = false);
    }
}
