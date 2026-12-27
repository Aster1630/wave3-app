//! Live level from the Wave:3, read through PipeWire's own `pw-record`.
//! Runs only while the user has the test switched on. Audio is measured and
//! thrown away; nothing is stored.

use futures_lite::{Stream, StreamExt};
use iced::futures::channel::mpsc;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use wave3_sound::control::limited;

const RATE: usize = 48_000;
/// 50 ms of 16-bit mono.
const CHUNK: usize = RATE / 20 * 2;

#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// Loudest sample of the last 50 ms in dB below full scale.
    /// `None` when every sample was exactly zero, which a live mic never sends.
    Peak(Option<f32>),
    Failed(String),
}

/// Stops the recording when the stream is dropped.
struct Recorder(Child);

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn readings() -> impl Stream<Item = Reading> {
    let (sender, receiver) = mpsc::unbounded();
    let recorder = match start(sender.clone()) {
        Ok(recorder) => Some(recorder),
        Err(why) => {
            let _ = sender.unbounded_send(Reading::Failed(why));
            None
        }
    };
    receiver.inspect(move |_| {
        // Owns the recorder, so it lives exactly as long as the stream.
        let _ = &recorder;
    })
}

fn start(sender: mpsc::UnboundedSender<Reading>) -> Result<Recorder, String> {
    let target = mic_name()?;
    let mut child = Command::new("pw-record")
        .args(["--raw", "--format=s16", "--channels=1", "--latency=50ms"])
        .args(["-P", "{ node.name = wave3.meter }"])
        .args([format!("--rate={RATE}"), format!("--target={target}"), "-".into()])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start pw-record: {e}"))?;
    let mut audio = child.stdout.take().expect("stdout is piped");
    std::thread::spawn(move || {
        let mut chunk = vec![0; CHUNK];
        while audio.read_exact(&mut chunk).is_ok() {
            if sender.unbounded_send(Reading::Peak(peak(&chunk))).is_err() {
                return;
            }
        }
        let _ = sender.unbounded_send(Reading::Failed("The recording stopped.".into()));
    });
    Ok(Recorder(child))
}

/// PipeWire's name for the mic.
pub fn mic_name() -> Result<String, String> {
    let dump = limited("pw-dump", 5)
        .output()
        .map_err(|e| format!("Could not ask PipeWire for the mic: {e}"))?;
    find_source(&dump.stdout)
        .ok_or_else(|| "PipeWire doesn't list the Wave:3 as a microphone right now.".into())
}

fn find_source(pw_dump: &[u8]) -> Option<String> {
    let objects: serde_json::Value = serde_json::from_slice(pw_dump).ok()?;
    objects.as_array()?.iter().find_map(|object| {
        let props = &object["info"]["props"];
        let name = props["node.name"].as_str()?;
        let is_mic = props["media.class"] == "Audio/Source" && name.contains("Elgato_Wave_3");
        is_mic.then(|| name.to_string())
    })
}

fn peak(samples: &[u8]) -> Option<f32> {
    let loudest = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b).unsigned_abs())
        .max()?;
    (loudest > 0).then(|| 20.0 * (f32::from(loudest) / 32768.0).log10())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_peaks_and_spots_dead_silence() {
        assert_eq!(peak(&[0; 8]), None);
        assert_eq!(peak(&i16::MIN.to_le_bytes()), Some(0.0));
        let half = peak(&16384i16.to_le_bytes()).unwrap();
        assert!((half + 6.02).abs() < 0.01);
    }

    #[test]
    fn finds_the_mic_but_not_its_headphone_output() {
        let dump = br#"[
          {"type":"PipeWire:Interface:Core"},
          {"info":{"props":{"media.class":"Audio/Sink","node.name":"alsa_output.usb-Elgato_Systems_Elgato_Wave_3_X"}}},
          {"info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.usb-Webcam"}}},
          {"info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.usb-Elgato_Systems_Elgato_Wave_3_X"}}}
        ]"#;
        assert_eq!(find_source(dump).unwrap(), "alsa_input.usb-Elgato_Systems_Elgato_Wave_3_X");
        assert_eq!(find_source(b"garbage"), None);
    }
}
