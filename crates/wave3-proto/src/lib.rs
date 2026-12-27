//! Elgato Wave:3 (0fd9:0070) control messages. Pure data, no I/O.
//!
//! The layout is the one three independent projects agree on (Pipemic,
//! LibreWave, abduldotdev/wave3); see docs/protocol.md.

use std::fmt;
use std::str::FromStr;

pub const CONFIG_LEN: usize = 16;

/// API versions whose config layout is known. Anything else is read-only.
pub const KNOWN_APIS: [(u8, u8); 2] = [(5, 3), (5, 4)];

#[derive(Debug, Clone, PartialEq)]
pub enum ProtoError {
    UnknownField(String),
    BadValue { field: Field, value: String, expected: &'static str },
    BadLength { expected: usize, got: usize },
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownField(name) => {
                write!(f, "unknown setting '{name}'; use one of: ")?;
                f.write_str(&Field::ALL.map(Field::name).join(", "))
            }
            Self::BadValue { field, value, expected } => {
                write!(f, "'{value}' is not valid for {field}; expected {expected}")
            }
            Self::BadLength { expected, got } => {
                write!(f, "the mic sent {got} bytes where {expected} were expected")
            }
        }
    }
}

impl std::error::Error for ProtoError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Gain,
    Mute,
    Clipguard,
    LowCut,
    HeadphoneVolume,
    HeadphoneMute,
    MonitorMix,
    Dial,
    LedFlip,
    GainLock,
}

/// How a field is stored in the config block.
enum Kind {
    Bool,
    /// Signed little-endian 8.8 fixed point.
    Number { min: f64, max: f64, step: f64 },
    Dial,
}

impl Field {
    pub const ALL: [Field; 10] = [
        Field::Gain,
        Field::Mute,
        Field::Clipguard,
        Field::LowCut,
        Field::HeadphoneVolume,
        Field::HeadphoneMute,
        Field::MonitorMix,
        Field::Dial,
        Field::LedFlip,
        Field::GainLock,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Field::Gain => "gain",
            Field::Mute => "mute",
            Field::Clipguard => "clipguard",
            Field::LowCut => "low-cut",
            Field::HeadphoneVolume => "headphone-volume",
            Field::HeadphoneMute => "headphone-mute",
            Field::MonitorMix => "monitor-mix",
            Field::Dial => "dial",
            Field::LedFlip => "led-flip",
            Field::GainLock => "gain-lock",
        }
    }

    /// Mute and dial mode are never restored: a mic that comes back muted is
    /// easy to miss, and the mic changes its dial mode by itself.
    pub fn is_remembered(self) -> bool {
        !matches!(self, Field::Mute | Field::Dial)
    }

    pub fn is_bool(self) -> bool {
        matches!(self.kind(), Kind::Bool)
    }

    fn offset(self) -> usize {
        match self {
            Field::Gain => 0,
            Field::Mute => 4,
            Field::Clipguard => 5,
            Field::LowCut => 6,
            Field::HeadphoneVolume => 7,
            Field::HeadphoneMute => 9,
            Field::MonitorMix => 10,
            Field::Dial => 12,
            Field::LedFlip => 14,
            Field::GainLock => 15,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Field::Gain => Kind::Number { min: 0.0, max: 40.0, step: 0.5 },
            Field::HeadphoneVolume => Kind::Number { min: -60.0, max: 0.0, step: 0.5 },
            Field::MonitorMix => Kind::Number { min: 0.0, max: 100.0, step: 5.0 },
            Field::Dial => Kind::Dial,
            _ => Kind::Bool,
        }
    }

    fn expected(self) -> &'static str {
        match self {
            Field::Gain => "a number from 0 to 40 (dB)",
            Field::HeadphoneVolume => "a number from -60 to 0 (dB)",
            Field::MonitorMix => "a number from 0 (mic only) to 100 (computer only)",
            Field::Dial => "mic, headphone or mix",
            _ => "on or off",
        }
    }

    /// Parse user text. Numbers are rounded to the step the mic supports;
    /// values outside the range are rejected.
    pub fn parse_value(self, text: &str) -> Result<Value, ProtoError> {
        let bad = || ProtoError::BadValue {
            field: self,
            value: text.to_string(),
            expected: self.expected(),
        };
        let word = text.trim().to_ascii_lowercase();
        match self.kind() {
            Kind::Bool => match word.as_str() {
                "on" | "true" | "yes" | "1" => Ok(Value::Bool(true)),
                "off" | "false" | "no" | "0" => Ok(Value::Bool(false)),
                _ => Err(bad()),
            },
            Kind::Number { min, max, step } => {
                let n: f64 = word.parse().map_err(|_| bad())?;
                if !(min..=max).contains(&n) {
                    return Err(bad());
                }
                // `+ 0.0` turns -0.0 into 0.0 so it prints cleanly.
                Ok(Value::Number((n / step).round() * step + 0.0))
            }
            Kind::Dial => match word.as_str() {
                "mic" => Ok(Value::Dial(Dial::Mic)),
                "headphone" => Ok(Value::Dial(Dial::Headphone)),
                "mix" => Ok(Value::Dial(Dial::Mix)),
                _ => Err(bad()),
            },
        }
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Field {
    type Err = ProtoError;
    fn from_str(s: &str) -> Result<Self, ProtoError> {
        let wanted = s.trim().to_ascii_lowercase().replace('_', "-");
        Field::ALL
            .into_iter()
            .find(|f| f.name() == wanted)
            .ok_or_else(|| ProtoError::UnknownField(s.to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dial {
    Mic,
    Headphone,
    Mix,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Dial(Dial),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(true) => f.write_str("on"),
            Value::Bool(false) => f.write_str("off"),
            Value::Number(n) => write!(f, "{n}"),
            Value::Dial(Dial::Mic) => f.write_str("mic"),
            Value::Dial(Dial::Headphone) => f.write_str("headphone"),
            Value::Dial(Dial::Mix) => f.write_str("mix"),
        }
    }
}

/// The 16-byte config block. Edits patch only the bytes of one field, so
/// reserved bytes always go back to the mic exactly as they were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config([u8; CONFIG_LEN]);

impl Config {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        <[u8; CONFIG_LEN]>::try_from(bytes)
            .map(Self)
            .map_err(|_| ProtoError::BadLength { expected: CONFIG_LEN, got: bytes.len() })
    }

    pub fn bytes(&self) -> &[u8; CONFIG_LEN] {
        &self.0
    }

    /// `None` when the stored bytes are outside what the layout allows.
    pub fn get(&self, field: Field) -> Option<Value> {
        let at = field.offset();
        match field.kind() {
            Kind::Bool => match self.0[at] {
                0 => Some(Value::Bool(false)),
                1 => Some(Value::Bool(true)),
                _ => None,
            },
            Kind::Number { min, max, .. } => {
                let raw = i16::from_le_bytes([self.0[at], self.0[at + 1]]);
                let n = f64::from(raw) / 256.0;
                (min..=max).contains(&n).then_some(Value::Number(n))
            }
            Kind::Dial => match self.0[at] {
                1 => Some(Value::Dial(Dial::Mic)),
                2 => Some(Value::Dial(Dial::Headphone)),
                3 => Some(Value::Dial(Dial::Mix)),
                _ => None,
            },
        }
    }

    /// Goes through `parse_value` so a value can't skip range checks.
    pub fn set(&mut self, field: Field, value: Value) -> Result<(), ProtoError> {
        let at = field.offset();
        match field.parse_value(&value.to_string())? {
            Value::Bool(b) => self.0[at] = u8::from(b),
            Value::Number(n) => {
                let raw = (n * 256.0).round() as i16;
                self.0[at..at + 2].copy_from_slice(&raw.to_le_bytes());
            }
            Value::Dial(d) => {
                self.0[at] = match d {
                    Dial::Mic => 1,
                    Dial::Headphone => 2,
                    Dial::Mix => 3,
                }
            }
        }
        Ok(())
    }

    /// Fields holding impossible values. If there are any, the layout is not
    /// what we think it is and writing would be unsafe.
    pub fn implausible_fields(&self) -> Vec<Field> {
        Field::ALL.into_iter().filter(|f| self.get(*f).is_none()).collect()
    }

    pub fn hex(&self) -> String {
        self.0.map(|b| format!("{b:02x}")).join(" ")
    }
}

/// The parts of the version message we use. The serial number is left out on
/// purpose; nothing here needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub api: (u8, u8),
    pub firmware: Option<(u8, u8, u8)>,
}

impl Version {
    /// Length of the full version message for a known API.
    pub fn message_len(api: (u8, u8)) -> Option<usize> {
        match api {
            (5, 3) => Some(52),
            (5, 4) => Some(54),
            _ => None,
        }
    }

    pub fn from_bytes(b: &[u8]) -> Result<Self, ProtoError> {
        if b.len() < 2 {
            return Err(ProtoError::BadLength { expected: 2, got: b.len() });
        }
        let firmware = (b.len() >= 24).then(|| (b[21], b[22], b[23]));
        Ok(Self { api: (b[0], b[1]), firmware })
    }

    pub fn is_known(&self) -> bool {
        KNOWN_APIS.contains(&self.api)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured from a real Wave:3 while Wave Link showed gain 21.5 dB,
    /// Clipguard on, headphones -17.5 dB, mix 0 %, dial on headphones.
    /// Source: Pipemic docs/wave3-config-watch.log (MIT).
    const CAPTURED: [u8; 16] =
        [0x80, 0x15, 0x00, 0xec, 0, 1, 0, 0x80, 0xee, 0, 0, 0, 2, 0, 0, 0];

    #[test]
    fn decodes_the_captured_block() {
        let c = Config(CAPTURED);
        assert_eq!(c.get(Field::Gain), Some(Value::Number(21.5)));
        assert_eq!(c.get(Field::Mute), Some(Value::Bool(false)));
        assert_eq!(c.get(Field::Clipguard), Some(Value::Bool(true)));
        assert_eq!(c.get(Field::HeadphoneVolume), Some(Value::Number(-17.5)));
        assert_eq!(c.get(Field::MonitorMix), Some(Value::Number(0.0)));
        assert_eq!(c.get(Field::Dial), Some(Value::Dial(Dial::Headphone)));
        assert!(c.implausible_fields().is_empty());
    }

    #[test]
    fn every_field_changes_only_its_own_bytes() {
        let cases = [
            (Field::Gain, "33", vec![0, 1]),
            (Field::Mute, "on", vec![4]),
            (Field::Clipguard, "off", vec![5]),
            (Field::LowCut, "on", vec![6]),
            (Field::HeadphoneVolume, "-41", vec![7, 8]),
            (Field::HeadphoneMute, "on", vec![9]),
            (Field::MonitorMix, "55", vec![11]), // byte 10 is the fraction, 0 both ways
            (Field::Dial, "mix", vec![12]),
            (Field::LedFlip, "on", vec![14]),
            (Field::GainLock, "on", vec![15]),
        ];
        assert_eq!(cases.len(), Field::ALL.len());
        for (field, text, expected) in cases {
            let mut c = Config(CAPTURED);
            let value = field.parse_value(text).unwrap();
            c.set(field, value).unwrap();
            assert_eq!(c.get(field), Some(value), "{field}");
            let changed: Vec<usize> = (0..16).filter(|&i| c.0[i] != CAPTURED[i]).collect();
            assert_eq!(changed, expected, "{field}");
        }
    }

    #[test]
    fn monitor_mix_encoding_matches_wave_link() {
        let mut c = Config(CAPTURED);
        c.set(Field::MonitorMix, Value::Number(55.0)).unwrap();
        assert_eq!(c.0[10..12], [0x00, 0x37]);
    }

    #[test]
    fn dial_gain_between_steps_survives_other_edits() {
        // 18.4609375 dB, a value the dial can really produce.
        let mut bytes = CAPTURED;
        bytes[..2].copy_from_slice(&4726i16.to_le_bytes());
        let mut c = Config(bytes);
        c.set(Field::Clipguard, Value::Bool(false)).unwrap();
        assert_eq!(c.0[..2], bytes[..2]);
    }

    #[test]
    fn rejects_out_of_range_and_garbage() {
        for (field, text) in [
            (Field::Gain, "40.5"),
            (Field::Gain, "-1"),
            (Field::Gain, "NaN"),
            (Field::Gain, "loud"),
            (Field::HeadphoneVolume, "1"),
            (Field::MonitorMix, "101"),
            (Field::Dial, "2"),
            (Field::Mute, "maybe"),
        ] {
            assert!(field.parse_value(text).is_err(), "{field} {text}");
        }
        assert!(Config(CAPTURED).set(Field::Gain, Value::Number(99.0)).is_err());
        assert!(Config(CAPTURED).set(Field::Gain, Value::Bool(true)).is_err());
    }

    #[test]
    fn rounds_to_the_supported_step() {
        assert_eq!(Field::Gain.parse_value("20.3"), Ok(Value::Number(20.5)));
        assert_eq!(Field::MonitorMix.parse_value("52"), Ok(Value::Number(50.0)));
        assert_eq!(Field::HeadphoneVolume.parse_value("-0.1").unwrap().to_string(), "0");
    }

    #[test]
    fn flags_a_layout_that_makes_no_sense() {
        let mut bytes = CAPTURED;
        bytes[5] = 0xff;
        bytes[12] = 9;
        assert_eq!(Config(bytes).implausible_fields(), [Field::Clipguard, Field::Dial]);
    }

    #[test]
    fn names_round_trip_and_accept_underscores() {
        for f in Field::ALL {
            assert_eq!(f.name().parse::<Field>(), Ok(f));
        }
        assert_eq!("low_cut".parse::<Field>(), Ok(Field::LowCut));
        assert!("brightness".parse::<Field>().is_err());
    }

    #[test]
    fn version_parsing() {
        let mut b = vec![0u8; 54];
        (b[0], b[1], b[21], b[22], b[23]) = (5, 4, 1, 2, 4);
        let v = Version::from_bytes(&b).unwrap();
        assert_eq!((v.api, v.firmware), ((5, 4), Some((1, 2, 4))));
        assert!(v.is_known());
        assert!(!Version::from_bytes(&[6, 0]).unwrap().is_known());
        assert!(Version::from_bytes(&[5]).is_err());
    }
}
