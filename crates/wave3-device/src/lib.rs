//! Access to a Wave:3: over USB (`usb`), through the system service (`system`),
//! or simulated (`fake`).

pub mod fake;
pub mod system;
pub mod usb;

use std::fmt;
use wave3_proto::{Config, Field, ProtoError, Value, Version};

/// udev rule that lets the logged-in user reach the mic's controls.
pub const UDEV_RULE: &str = include_str!("../../../packaging/70-wave3.rules");
pub const UDEV_RULE_PATH: &str = "/etc/udev/rules.d/70-wave3.rules";
/// Run as root after installing the rule, to apply it without a replug.
pub const UDEV_RELOAD: &str = "udevadm control --reload && \
    udevadm trigger --action=add --subsystem-match=usb --attr-match=idVendor=0fd9";

#[derive(Debug, Clone, PartialEq)]
pub enum DeviceError {
    Absent,
    /// The USB node is there but this user may not open it.
    Denied,
    /// The firmware uses a layout we don't know, so writing is refused.
    ReadOnly(String),
    VerifyFailed { wanted: String, got: String },
    Proto(ProtoError),
    Usb(String),
    /// The system service had something to say, such as "not you".
    Service(String),
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absent => f.write_str("no Wave:3 is plugged in"),
            Self::Denied => f.write_str(
                "the Wave:3 is plugged in, but your user isn't allowed to control it yet; \
                 run 'wave3ctl setup' to see the one-time fix",
            ),
            Self::ReadOnly(why) => write!(f, "not changing anything: {why}"),
            Self::VerifyFailed { wanted, got } => {
                write!(f, "the mic didn't keep the change (sent {wanted}, read back {got})")
            }
            Self::Proto(e) => e.fmt(f),
            Self::Usb(e) => write!(f, "USB error: {e}"),
            Self::Service(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for DeviceError {}

impl From<ProtoError> for DeviceError {
    fn from(e: ProtoError) -> Self {
        Self::Proto(e)
    }
}

/// The three transfers the app needs. Everything else builds on these.
pub trait Device: Send {
    fn read_config(&mut self) -> Result<Config, DeviceError>;
    fn write_config(&mut self, config: &Config) -> Result<(), DeviceError>;
    fn version(&self) -> &Version;
    /// Keep other programs from changing the mic until `let_go`.
    fn hold(&mut self) -> Result<(), DeviceError>;
    fn let_go(&mut self);
    /// Have someone else make the whole change, if they hold the mic for us.
    fn delegate(&mut self, _changes: &[(Field, Value)]) -> Option<Result<Config, DeviceError>> {
        None
    }
}

/// Finds and opens a mic. Called again after every unplug.
pub trait Connector: Send {
    fn connect(&mut self) -> Result<Box<dyn Device>, DeviceError>;
}

/// Why writes are refused for this mic, if they are.
pub fn read_only_reason(version: &Version, config: &Config) -> Option<String> {
    if !version.is_known() {
        let (major, minor) = version.api;
        return Some(format!(
            "this mic reports control version {major}.{minor}, and only 5.3 and 5.4 are known"
        ));
    }
    let odd = config.implausible_fields();
    (!odd.is_empty()).then(|| {
        let names: Vec<_> = odd.iter().map(|f| f.name()).collect();
        format!("the mic's settings look wrong for a Wave:3 ({})", names.join(", "))
    })
}

/// Read the block, change the given fields, write it, read it back.
/// Skips the write when nothing would change.
///
/// The mic is held throughout. Otherwise two programs could read the same
/// block, and the second to write would undo what the first one changed.
pub fn update(
    device: &mut dyn Device,
    changes: &[(Field, Value)],
) -> Result<Config, DeviceError> {
    if let Some(result) = device.delegate(changes) {
        return result;
    }
    device.hold()?;
    let result = update_held(device, changes);
    device.let_go();
    result
}

fn update_held(
    device: &mut dyn Device,
    changes: &[(Field, Value)],
) -> Result<Config, DeviceError> {
    let before = device.read_config()?;
    if let Some(why) = read_only_reason(device.version(), &before) {
        return Err(DeviceError::ReadOnly(why));
    }
    let mut wanted = before;
    for (field, value) in changes {
        wanted.set(*field, *value)?;
    }
    if wanted == before {
        return Ok(before);
    }
    device.write_config(&wanted)?;
    let after = device.read_config()?;
    // Compare only what we asked for: someone may be turning the dial.
    let kept = changes.iter().all(|(f, _)| after.get(*f) == wanted.get(*f));
    if !kept {
        return Err(DeviceError::VerifyFailed { wanted: wanted.hex(), got: after.hex() });
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::FakeMic;

    #[test]
    fn update_writes_once_and_verifies() {
        let mic = FakeMic::new();
        let mut dev = mic.connector().connect().unwrap();
        let after = update(&mut *dev, &[(Field::Gain, Value::Number(12.0))]).unwrap();
        assert_eq!(after.get(Field::Gain), Some(Value::Number(12.0)));
        assert_eq!(mic.write_count(), 1);
        update(&mut *dev, &[(Field::Gain, Value::Number(12.0))]).unwrap();
        assert_eq!(mic.write_count(), 1, "no-op must not write");
    }

    #[test]
    fn two_programs_never_undo_each_other() {
        let mic = FakeMic::new();
        let turn = |field, on, off| {
            let mut dev = mic.connector().connect().unwrap();
            move || {
                for i in 0..200 {
                    update(&mut *dev, &[(field, if i % 2 == 0 { on } else { off })]).unwrap();
                    // Nobody else touches this field, so it must still be there.
                    let kept = dev.read_config().unwrap().get(field);
                    assert_eq!(kept, Some(if i % 2 == 0 { on } else { off }));
                }
            }
        };
        std::thread::scope(|s| {
            s.spawn(turn(Field::Gain, Value::Number(12.0), Value::Number(30.0)));
            s.spawn(turn(Field::Mute, Value::Bool(true), Value::Bool(false)));
        });
    }

    #[test]
    fn unknown_firmware_is_never_written() {
        let mic = FakeMic::new();
        mic.set_api(5, 9);
        let mut dev = mic.connector().connect().unwrap();
        assert!(dev.read_config().is_ok());
        let err = update(&mut *dev, &[(Field::Mute, Value::Bool(true))]).unwrap_err();
        assert!(matches!(err, DeviceError::ReadOnly(_)));
        assert_eq!(mic.write_count(), 0);
    }

    #[test]
    fn implausible_config_is_never_written() {
        let mic = FakeMic::new();
        mic.poke(5, 0xff);
        let mut dev = mic.connector().connect().unwrap();
        let err = update(&mut *dev, &[(Field::Mute, Value::Bool(true))]).unwrap_err();
        assert!(matches!(err, DeviceError::ReadOnly(_)));
        assert_eq!(mic.write_count(), 0);
    }

    #[test]
    fn ignored_write_is_reported() {
        let mic = FakeMic::new();
        mic.ignore_writes(true);
        let mut dev = mic.connector().connect().unwrap();
        let err = update(&mut *dev, &[(Field::Mute, Value::Bool(true))]).unwrap_err();
        assert!(matches!(err, DeviceError::VerifyFailed { .. }));
    }
}
