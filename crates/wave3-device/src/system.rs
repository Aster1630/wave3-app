//! The mic through `wave3-usbd`, the one program that packages let near its USB
//! side. It runs as root, but all it offers is reading the settings and changing
//! them by name.

use crate::{Connector, Device, DeviceError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use wave3_proto::{Config, Field, Value, Version};
use zbus::Type;

pub const USB_NAME: &str = "org.aetherassembly.Wave3.Usb";
pub const USB_PATH: &str = "/org/aetherassembly/Wave3/Usb";

/// The mic's settings, and how to tell it from one that was plugged in later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Reading {
    /// Counts how often a mic was found.
    pub connection: u32,
    pub api: (u8, u8),
    /// Three numbers, or none.
    pub firmware: Vec<u8>,
    pub config: Vec<u8>,
}

#[zbus::proxy(
    interface = "org.aetherassembly.Wave3.Usb",
    default_service = "org.aetherassembly.Wave3.Usb",
    default_path = "/org/aetherassembly/Wave3/Usb"
)]
trait Usb {
    fn read(&self) -> zbus::Result<Reading>;
    /// Change settings, by name and value as in `wave3ctl set`.
    fn change(&self, settings: BTreeMap<String, String>) -> zbus::Result<Reading>;
}

/// How a `DeviceError` travels over D-Bus.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.aetherassembly.Wave3.Usb.Error")]
pub enum Fault {
    #[zbus(error)]
    ZBus(zbus::Error),
    Absent(String),
    ReadOnly(String),
    /// What was sent and what was read back, with a space between.
    NotKept(String),
    Usb(String),
    NotAllowed(String),
    BadRequest(String),
}

impl From<DeviceError> for Fault {
    fn from(e: DeviceError) -> Self {
        let text = e.to_string();
        match e {
            DeviceError::Absent => Self::Absent(text),
            DeviceError::ReadOnly(why) => Self::ReadOnly(why),
            DeviceError::VerifyFailed { wanted, got } => Self::NotKept(format!("{wanted} {got}")),
            DeviceError::Usb(why) => Self::Usb(why),
            DeviceError::Proto(_) => Self::BadRequest(text),
            DeviceError::Denied | DeviceError::Service(_) => Self::Usb(text),
        }
    }
}

/// `None` means there is no `wave3-usbd` on this computer.
fn understood(e: zbus::Error) -> Option<DeviceError> {
    match e {
        zbus::Error::MethodError(name, text, _) => {
            let text = text.unwrap_or_default();
            let kind = name.as_str().rsplit('.').next().unwrap_or_default();
            Some(match kind {
                "ServiceUnknown" | "NameHasNoOwner" => return None,
                "Absent" => DeviceError::Absent,
                "ReadOnly" => DeviceError::ReadOnly(text),
                "NotKept" => {
                    let (wanted, got) = text.split_once(' ').unwrap_or_default();
                    DeviceError::VerifyFailed { wanted: wanted.into(), got: got.into() }
                }
                "Usb" => DeviceError::Usb(text),
                _ => DeviceError::Service(text),
            })
        }
        zbus::Error::FDO(e) => match *e {
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_) => None,
            other => Some(DeviceError::Service(format!("the USB service failed: {other}"))),
        },
        // No system bus at all, such as in a container.
        zbus::Error::InputOutput(_) | zbus::Error::Address(_) => None,
        other => Some(DeviceError::Service(format!("the USB service failed: {other}"))),
    }
}

type Question = (Option<BTreeMap<String, String>>, Sender<Result<Reading, Option<DeviceError>>>);

/// Talks to `wave3-usbd` on a thread of its own, because `wave3d` asks from
/// inside D-Bus calls, where zbus can't wait for another answer.
#[derive(Clone)]
struct Line(Sender<Question>);

impl Line {
    fn open() -> Self {
        let (sender, questions) = channel();
        std::thread::spawn(move || answer(questions));
        Self(sender)
    }

    fn ask(
        &self,
        change: Option<BTreeMap<String, String>>,
    ) -> Result<Reading, Option<DeviceError>> {
        let (sender, answer) = channel();
        let gone = || Some(DeviceError::Service("the USB connection crashed".into()));
        self.0.send((change, sender)).map_err(|_| gone())?;
        answer.recv().map_err(|_| gone())?
    }
}

fn answer(questions: Receiver<Question>) {
    let mut bus = None;
    for (change, sender) in questions {
        let result = zbus::block_on(async {
            if bus.is_none() {
                bus = Some(zbus::Connection::system().await?);
            }
            let usb = UsbProxy::new(bus.as_ref().expect("just connected")).await?;
            match change {
                None => usb.read().await,
                Some(settings) => usb.change(settings).await,
            }
        });
        let result = result.map_err(understood);
        if matches!(result, Err(None | Some(DeviceError::Service(_)))) {
            bus = None;
        }
        let _ = sender.send(result);
    }
}

/// Uses `wave3-usbd` where a package installed it, and USB itself otherwise.
pub struct AnyConnector {
    line: Option<Line>,
    direct: Box<dyn Connector>,
}

impl AnyConnector {
    pub fn new(direct: impl Connector + 'static) -> Self {
        Self { line: None, direct: Box::new(direct) }
    }
}

impl Connector for AnyConnector {
    fn connect(&mut self) -> Result<Box<dyn Device>, DeviceError> {
        let line = self.line.get_or_insert_with(Line::open).clone();
        match line.ask(None) {
            Ok(first) => {
                let firmware = <[u8; 3]>::try_from(&first.firmware[..]).ok();
                let version = Version { api: first.api, firmware: firmware.map(|[a, b, c]| (a, b, c)) };
                Ok(Box::new(SystemMic { line, version, connection: first.connection }))
            }
            Err(Some(e)) => Err(e),
            Err(None) => self.direct.connect(),
        }
    }
}

/// Whether `wave3-usbd` takes care of access here.
pub fn available() -> bool {
    !matches!(Line::open().ask(None), Err(None))
}

struct SystemMic {
    line: Line,
    version: Version,
    connection: u32,
}

impl SystemMic {
    fn ask(&self, change: Option<BTreeMap<String, String>>) -> Result<Reading, DeviceError> {
        // Gone in the middle of things, such as when the app is uninstalled.
        self.line.ask(change).map_err(|e| e.unwrap_or(DeviceError::Absent))
    }
}

impl Device for SystemMic {
    fn read_config(&mut self) -> Result<Config, DeviceError> {
        let reading = self.ask(None)?;
        if reading.connection != self.connection {
            // Someone unplugged it since, and this one has lost its settings.
            return Err(DeviceError::Absent);
        }
        Ok(Config::from_bytes(&reading.config)?)
    }

    fn delegate(&mut self, changes: &[(Field, Value)]) -> Option<Result<Config, DeviceError>> {
        if changes.is_empty() {
            // Nothing to restore yet: `update` then only reads.
            return None;
        }
        let settings = changes.iter().map(|(f, v)| (f.name().into(), v.to_string())).collect();
        Some(self.ask(Some(settings)).and_then(|r| Ok(Config::from_bytes(&r.config)?)))
    }

    /// Never called: every change is delegated.
    fn write_config(&mut self, _: &Config) -> Result<(), DeviceError> {
        Err(DeviceError::Service("only wave3-usbd writes to the mic".into()))
    }

    fn version(&self) -> &Version {
        &self.version
    }

    fn hold(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn let_go(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_mean_the_same_on_both_sides() {
        for error in [
            DeviceError::Absent,
            DeviceError::ReadOnly("this mic is new".into()),
            DeviceError::VerifyFailed { wanted: "00ff".into(), got: "0000".into() },
            DeviceError::Usb("Pipe error".into()),
        ] {
            let fault = Fault::from(error.clone());
            let (name, text) = (zbus::DBusError::name(&fault), zbus::DBusError::description(&fault));
            let message = zbus::Message::method_call(USB_PATH, "Read").build(&()).unwrap();
            let arrived = zbus::Error::MethodError(name.into(), text.map(Into::into), message);
            assert_eq!(understood(arrived), Some(error));
        }
    }
}
