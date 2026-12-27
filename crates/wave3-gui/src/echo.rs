//! "Hear yourself": records a few seconds and plays them back. The clip only
//! ever exists in memory.

use crate::meter::mic_name;
use futures_lite::Stream;
use iced::futures::channel::mpsc;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;
use wave3_sound::control::limited;

const FORMAT: [&str; 4] = ["--raw", "--format=s16", "--channels=1", "--rate=48000"];
pub const SECONDS: usize = 5;
const CLIP: usize = SECONDS * 48_000 * 2;
/// How much longer than the clip recording or playing it may take.
const SPARE: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Recording,
    Playing,
    Done(Result<(), String>),
}

/// `mic` is the name to record from, or `None` for the plain Wave:3.
pub fn run(mic: Option<String>) -> impl Stream<Item = Step> {
    let (sender, steps) = mpsc::unbounded();
    std::thread::spawn(move || {
        let say = |step| {
            let _ = sender.unbounded_send(step);
        };
        say(Step::Recording);
        let result = record(mic).and_then(|clip| {
            say(Step::Playing);
            play(&clip)
        });
        say(Step::Done(result));
    });
    steps
}

fn record(mic: Option<String>) -> Result<Vec<u8>, String> {
    let mic = mic.map_or_else(mic_name, Ok)?;
    let mut child = Command::new("pw-record")
        .args(FORMAT)
        .args(["-P", "{ node.name = wave3.meter }", "--target", &mic, "-"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start pw-record: {e}"))?;
    let mut audio = child.stdout.take().expect("stdout is piped");
    let (sender, recorded) = channel();
    std::thread::spawn(move || {
        let mut clip = vec![0; CLIP];
        let _ = sender.send(audio.read_exact(&mut clip).map(|()| clip));
    });
    let recorded = recorded.recv_timeout(Duration::from_secs((SECONDS + SPARE) as u64));
    let _ = child.kill();
    let _ = child.wait();
    let clip = recorded
        .map_err(|_| "The mic isn't sending any sound.".to_string())?
        .map_err(|_| "The recording stopped early.".to_string())?;
    if clip.iter().all(|b| *b == 0) {
        return Err("The mic only sent silence. Is it muted?".into());
    }
    Ok(clip)
}

fn play(clip: &[u8]) -> Result<(), String> {
    let mut child = limited("pw-play", (SECONDS + SPARE) as u32)
        .args(FORMAT)
        .args(["-P", "{ node.name = wave3.playback }", "-"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start pw-play: {e}"))?;
    let sent = child.stdin.take().expect("stdin is piped").write_all(clip);
    let status = child.wait().map_err(|e| e.to_string())?;
    match sent {
        Ok(()) if status.success() => Ok(()),
        _ => Err("The clip couldn't be played.".into()),
    }
}
