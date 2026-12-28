//! wave3-usbd: the only program that touches the mic's USB side.
//!
//! It runs as root, so it does as little as possible. It has no settings, opens
//! no files, and offers two things on the system bus: reading the mic's
//! settings, and changing them by name within their normal limits. polkit
//! decides who may ask: whoever sits at this computer.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wave3_device::system::{Fault, Reading, USB_NAME, USB_PATH};
use wave3_device::{Connector, Device, DeviceError, fake::FakeMic, update, usb::UsbConnector};
use wave3_ipc::{Installed, installed};
use wave3_proto::{Field, Value};
use zbus::message::Header;
use zbus::{Connection, Variant, block_on, connection, interface};

const ACTION: &str = "org.aetherassembly.wave3.control";
/// How long an answer from polkit counts. Two readings a second shouldn't all
/// have to ask, but switching users should soon take effect.
const TRUST: Duration = Duration::from_secs(10);
/// D-Bus starts this program again when it is needed.
const IDLE: Duration = Duration::from_secs(60);

struct Mic {
    connector: Box<dyn Connector>,
    device: Option<Box<dyn Device>>,
    connections: u32,
    last_used: Instant,
}

impl Mic {
    fn new(connector: Box<dyn Connector>) -> Self {
        // Not zero, or the mic would seem to be the same one after a restart.
        let connections = std::process::id().wrapping_mul(1000);
        Self { connector, device: None, connections, last_used: Instant::now() }
    }

    fn ask(&mut self, changes: &[(Field, Value)]) -> Result<Reading, DeviceError> {
        self.last_used = Instant::now();
        if self.device.is_none() {
            self.device = Some(self.connector.connect()?);
            self.connections = self.connections.wrapping_add(1);
        }
        let device = self.device.as_deref_mut().expect("just connected");
        let config = if changes.is_empty() { device.read_config() } else { update(device, changes) };
        match config {
            Ok(config) => {
                let version = device.version();
                Ok(Reading {
                    connection: self.connections,
                    api: version.api,
                    firmware: version.firmware.map(|(a, b, c)| vec![a, b, c]).unwrap_or_default(),
                    config: config.bytes().to_vec(),
                })
            }
            Err(e) => {
                if matches!(e, DeviceError::Absent | DeviceError::Denied | DeviceError::Usb(_)) {
                    self.device = None;
                }
                Err(e)
            }
        }
    }
}

struct Usb {
    mic: Arc<Mutex<Mic>>,
    /// Who asked lately, what polkit said, and when.
    known: Mutex<HashMap<String, (bool, Instant)>>,
}

impl Usb {
    fn mic(&self) -> MutexGuard<'_, Mic> {
        self.mic.lock().expect("mic lock")
    }

    async fn check(&self, bus: &Connection, header: &Header<'_>) -> Result<(), Fault> {
        let refused = || {
            Fault::NotAllowed("Only the person using this computer can control the mic.".into())
        };
        let sender = header.sender().ok_or_else(refused)?.to_string();
        let known = {
            let mut known = self.known.lock().expect("callers lock");
            known.retain(|_, (_, when)| when.elapsed() < TRUST);
            known.get(&sender).map(|(allowed, _)| *allowed)
        };
        let allowed = match known {
            Some(allowed) => allowed,
            None => {
                let allowed = ask_polkit(bus, &sender).await.unwrap_or_else(|e| {
                    eprintln!("polkit didn't answer, so nobody is let in: {e}");
                    false
                });
                let mut known = self.known.lock().expect("callers lock");
                known.insert(sender, (allowed, Instant::now()));
                allowed
            }
        };
        if allowed { Ok(()) } else { Err(refused()) }
    }
}

async fn ask_polkit(bus: &Connection, sender: &str) -> zbus::Result<bool> {
    let subject = ("system-bus-name", HashMap::from([("name", Variant::from(sender))]));
    let details = HashMap::<&str, &str>::new();
    // No flags: never ask for a password, just say yes or no.
    let answer = bus
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "CheckAuthorization",
            &(subject, ACTION, details, 0u32, ""),
        )
        .await?;
    let (allowed, _, _): (bool, bool, HashMap<String, String>) = answer.body().deserialize()?;
    Ok(allowed)
}

/// Only settings that exist, within their limits, get anywhere near the mic.
fn parse(settings: &BTreeMap<String, String>) -> Result<Vec<(Field, Value)>, Fault> {
    if settings.is_empty() {
        return Err(Fault::BadRequest("no settings were given".into()));
    }
    let bad = |e: &dyn std::fmt::Display| Fault::BadRequest(e.to_string());
    settings
        .iter()
        .map(|(name, text)| {
            let field: Field = name.parse().map_err(|e| bad(&e))?;
            Ok((field, field.parse_value(text).map_err(|e| bad(&e))?))
        })
        .collect()
}

#[interface(name = "org.aetherassembly.Wave3.Usb")]
impl Usb {
    async fn read(
        &self,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Reading, Fault> {
        self.check(bus, &header).await?;
        Ok(self.mic().ask(&[])?)
    }

    async fn change(
        &self,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
        settings: BTreeMap<String, String>,
    ) -> Result<Reading, Fault> {
        self.check(bus, &header).await?;
        let changes = parse(&settings)?;
        Ok(self.mic().ask(&changes)?)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let connector: Box<dyn Connector> = match std::env::args().nth(1).as_deref() {
        None => Box::new(UsbConnector),
        Some("--fake") => {
            eprintln!("using a simulated mic");
            Box::new(FakeMic::new().connector())
        }
        Some(_) => {
            eprintln!("usage: wave3-usbd [--fake]\n\nStarted by D-Bus when it is needed.");
            std::process::exit(2);
        }
    };
    let mic = Arc::new(Mutex::new(Mic::new(connector)));
    let usb = Usb { mic: mic.clone(), known: Mutex::default() };
    let builder = connection::Builder::system()
        .serve_at(USB_PATH, usb)
        .name(USB_NAME)
        .allow_name_replacements(false)
        .replace_existing_names(false);
    // Kept, because calls are only answered while it is there.
    let _bus = block_on(builder.build())?;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let idle = mic.lock().expect("mic lock").last_used.elapsed() > IDLE;
        if idle || installed() != Installed::Same {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mic_that_was_replugged_is_told_apart() {
        let fake = FakeMic::new();
        let mut mic = Mic::new(Box::new(fake.connector()));
        let first = mic.ask(&[]).unwrap();
        assert_eq!(mic.ask(&[]).unwrap(), first);
        let changed = mic.ask(&[(Field::Mute, Value::Bool(true))]).unwrap();
        assert_eq!(changed.connection, first.connection);
        assert_ne!(changed.config, first.config);
        fake.unplug();
        assert_eq!(mic.ask(&[]), Err(DeviceError::Absent));
        fake.plug_in();
        assert_eq!(mic.ask(&[]).unwrap().connection, first.connection + 1);
    }

    #[test]
    fn only_real_settings_within_their_limits_are_accepted() {
        let ask = |name: &str, value: &str| parse(&BTreeMap::from([(name.into(), value.into())]));
        assert_eq!(ask("gain", "12").unwrap(), [(Field::Gain, Value::Number(12.0))]);
        for (name, value) in [("gain", "9000"), ("gain", "NaN"), ("firmware", "on"), ("mute", "")] {
            assert!(matches!(ask(name, value), Err(Fault::BadRequest(_))), "{name} {value}");
        }
        assert!(parse(&BTreeMap::new()).is_err());
    }
}
