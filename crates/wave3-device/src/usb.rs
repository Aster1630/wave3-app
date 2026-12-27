//! The real mic, over USB control transfers.
//!
//! SAFETY OF THE HARDWARE: only class requests (0xA1 / 0x21) to the message
//! IDs below are ever sent. Vendor requests (0xC1 / 0x41) have put a Wave:3
//! into firmware-update mode, so there is deliberately no way to send one.

use crate::{Connector, Device, DeviceError};
use rusb::{DeviceHandle, GlobalContext};
use std::time::Duration;
use wave3_proto::{CONFIG_LEN, Config, Version};

const VENDOR_ID: u16 = 0x0fd9;
const PRODUCT_ID: u16 = 0x0070;

const REQUEST_IN: u8 = 0xA1;
const REQUEST_OUT: u8 = 0x21;
const GET_MEM: u8 = 0x85;
const SET_MEM: u8 = 0x05;
/// Entity 0x33 on interface 3. No kernel driver uses interface 3, so the
/// audio driver stays attached and sound keeps working.
const INTERFACE: u8 = 3;
const INDEX: u16 = 0x3300 | INTERFACE as u16;

const MSG_CONFIG: u16 = 0;
const MSG_VERSION: u16 = 10;

const TIMEOUT: Duration = Duration::from_millis(500);

impl From<rusb::Error> for DeviceError {
    fn from(e: rusb::Error) -> Self {
        match e {
            rusb::Error::NoDevice | rusb::Error::NotFound => DeviceError::Absent,
            rusb::Error::Access => DeviceError::Denied,
            other => DeviceError::Usb(other.to_string()),
        }
    }
}

pub struct UsbConnector;

impl Connector for UsbConnector {
    fn connect(&mut self) -> Result<Box<dyn Device>, DeviceError> {
        let device = rusb::devices()?
            .iter()
            .find(|d| {
                d.device_descriptor()
                    .is_ok_and(|d| d.vendor_id() == VENDOR_ID && d.product_id() == PRODUCT_ID)
            })
            .ok_or(DeviceError::Absent)?;
        let mut mic = UsbMic {
            handle: device.open()?,
            version: Version { api: (0, 0), firmware: None },
            held: false,
        };
        // Ask for the two version bytes first; the full length depends on them.
        mic.version = Version::from_bytes(&mic.read(MSG_VERSION, 2)?)?;
        if let Some(len) = Version::message_len(mic.version.api) {
            mic.version = Version::from_bytes(&mic.read(MSG_VERSION, len)?)?;
        }
        Ok(Box::new(mic))
    }
}

struct UsbMic {
    handle: DeviceHandle<GlobalContext>,
    version: Version,
    /// Interface 3 is claimed for several transfers in a row.
    held: bool,
}

impl UsbMic {
    /// Waits a moment if another program has interface 3. Only one can.
    fn claim(&self) -> Result<(), DeviceError> {
        let mut attempts = 0;
        while let Err(e) = self.handle.claim_interface(INTERFACE) {
            attempts += 1;
            if e != rusb::Error::Busy || attempts > 25 {
                return Err(e.into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn release(&self) {
        // Failing to release only matters if the mic is gone, and then the
        // next transfer reports it.
        let _ = self.handle.release_interface(INTERFACE);
    }

    /// Claims interface 3 just for this transfer, unless it is held already, so
    /// the daemon and `wave3ctl --direct` can both be used.
    fn claimed<T>(
        &self,
        transfer: impl FnOnce(&DeviceHandle<GlobalContext>) -> rusb::Result<T>,
    ) -> Result<T, DeviceError> {
        if self.held {
            return Ok(transfer(&self.handle)?);
        }
        self.claim()?;
        let result = transfer(&self.handle);
        self.release();
        Ok(result?)
    }

    fn read(&self, message: u16, len: usize) -> Result<Vec<u8>, DeviceError> {
        let mut buf = vec![0; len];
        let got = self.claimed(|h| {
            h.read_control(REQUEST_IN, GET_MEM, message, INDEX, &mut buf, TIMEOUT)
        })?;
        buf.truncate(got);
        Ok(buf)
    }
}

impl Device for UsbMic {
    fn read_config(&mut self) -> Result<Config, DeviceError> {
        Ok(Config::from_bytes(&self.read(MSG_CONFIG, CONFIG_LEN)?)?)
    }

    fn write_config(&mut self, config: &Config) -> Result<(), DeviceError> {
        let sent = self.claimed(|h| {
            h.write_control(REQUEST_OUT, SET_MEM, MSG_CONFIG, INDEX, config.bytes(), TIMEOUT)
        })?;
        if sent != CONFIG_LEN {
            return Err(DeviceError::Usb(format!("only {sent} of {CONFIG_LEN} bytes were sent")));
        }
        Ok(())
    }

    fn version(&self) -> &Version {
        &self.version
    }

    fn hold(&mut self) -> Result<(), DeviceError> {
        self.claim()?;
        self.held = true;
        Ok(())
    }

    fn let_go(&mut self) {
        self.held = false;
        self.release();
    }
}
