//! Changing volumes, devices and where an app plays.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Pause between rounds, so dragging a slider doesn't start a flood of commands.
const BETWEEN_CHANGES: Duration = Duration::from_millis(50);

/// A program that is stopped when the thread starting it ends, even if that is
/// because this program crashed.
pub(crate) fn tied(program: &str) -> Command {
    let mut command = Command::new("setpriv");
    command.args(["--pdeathsig", "TERM", program]);
    command
}

/// A program that is stopped if it takes longer than this.
pub fn limited(program: &str, seconds: u32) -> Command {
    let mut command = Command::new("timeout");
    command.args(["--kill-after=1", &seconds.to_string(), program]);
    command
}

pub fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = limited(program, 5)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run {program}: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(124 | 137) | None => Err(format!("{program} didn't answer")),
        Some(127) => Err(format!("{program} isn't installed")),
        _ => Err(format!("{program} failed: {}", String::from_utf8_lossy(&output.stderr).trim())),
    }
}

/// `volume` is 0 to 1. Never louder than full, whatever is passed in.
pub fn set_volume(node: u32, volume: f64) -> Result<(), String> {
    run("wpctl", &["set-volume", &node.to_string(), &format!("{:.3}", volume.clamp(0.0, 1.0))])
}

pub fn set_mute(node: u32, mute: bool) -> Result<(), String> {
    run("wpctl", &["set-mute", &node.to_string(), if mute { "1" } else { "0" }])
}

pub fn set_default(device: u32) -> Result<(), String> {
    run("wpctl", &["set-default", &device.to_string()])
}

/// Send an app's stream to a device, or with `None` back to the default one.
pub fn set_target(stream: u32, device: Option<&str>) -> Result<(), String> {
    let stream = stream.to_string();
    match device {
        Some(device) => run("pw-metadata", &[&stream, "target.object", device]),
        None => run("pw-metadata", &["-d", &stream, "target.object"]),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Volume(f64),
    Mute(bool),
    Default,
}

/// Makes changes on its own thread. Of several waiting changes to the same
/// thing, only the newest is made.
#[derive(Clone)]
pub struct Controls(Sender<(u32, Change)>);

impl Controls {
    pub fn start(on_error: impl Fn(String) + Send + 'static) -> Self {
        let (sender, changes) = channel();
        std::thread::spawn(move || {
            while let Ok(first) = changes.recv() {
                for (node, change) in latest(first, &changes) {
                    let result = match change {
                        Change::Volume(v) => set_volume(node, v),
                        Change::Mute(m) => set_mute(node, m),
                        Change::Default => set_default(node),
                    };
                    if let Err(why) = result {
                        on_error(why);
                    }
                }
                std::thread::sleep(BETWEEN_CHANGES);
            }
        });
        Self(sender)
    }

    pub fn change(&self, node: u32, change: Change) {
        // Fails only if the thread died, and then there is nobody to tell.
        let _ = self.0.send((node, change));
    }
}

fn latest(first: (u32, Change), waiting: &Receiver<(u32, Change)>) -> Vec<(u32, Change)> {
    let mut newest = BTreeMap::new();
    for (node, change) in std::iter::once(first).chain(waiting.try_iter()) {
        let what = match change {
            Change::Volume(_) => 0,
            Change::Mute(_) => 1,
            Change::Default => 2,
        };
        newest.insert((what, node), change);
    }
    newest.into_iter().map(|((_, node), change)| (node, change)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_say_what_went_wrong() {
        assert_eq!(run("true", &[]), Ok(()));
        assert_eq!(run("no-such-program", &[]).unwrap_err(), "no-such-program isn't installed");
        assert_eq!(limited("sleep", 1).arg("30").status().unwrap().code(), Some(124));
    }

    #[test]
    fn only_the_newest_of_waiting_changes_counts() {
        let (tx, rx) = channel();
        for i in 1..=9 {
            tx.send((7, Change::Volume(f64::from(i) / 10.0))).unwrap();
        }
        tx.send((8, Change::Volume(0.5))).unwrap();
        tx.send((7, Change::Mute(true))).unwrap();
        let made = latest((7, Change::Volume(0.0)), &rx);
        assert_eq!(made, [(7, Change::Volume(0.9)), (8, Change::Volume(0.5)), (7, Change::Mute(true))]);
    }
}
