//! Runs voice effects and the stream mix on a thread of its own, so trouble
//! with sound can never hold up the mic's settings.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};
use wave3_sound::graph::{Graph, Watch, watch};
use wave3_sound::helper::Helper;
use wave3_sound::prefs::SoundPrefs;

/// How often to look for changed choices.
const LOOK: Duration = Duration::from_millis(500);

enum Input {
    Changed(Box<Graph>),
    PipeWireGone,
    Quit,
}

pub struct Sound {
    sender: Sender<Input>,
    thread: Option<JoinHandle<()>>,
}

impl Sound {
    pub fn start() -> Self {
        let (sender, inputs) = channel();
        let events = sender.clone();
        let thread = std::thread::spawn(move || {
            if let Some(path) = SoundPrefs::path() {
                run(path, &events, &inputs);
            }
        });
        Self { sender, thread: Some(thread) }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.sender.send(Input::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(path: PathBuf, events: &Sender<Input>, inputs: &Receiver<Input>) {
    let mut prefs = SoundPrefs::default();
    let mut read: Option<SystemTime> = None;
    let mut watching: Option<Watch> = None;
    let mut graph: Option<Graph> = None;
    let mut helper = Helper::default();
    let mut said = String::new();
    loop {
        match inputs.recv_timeout(LOOK) {
            Ok(Input::Changed(new)) => graph = Some(*new),
            Ok(Input::PipeWireGone) => (graph, watching) = (None, None),
            Ok(Input::Quit) => {
                helper.stop(&graph.unwrap_or_default());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if written != read {
            read = written;
            prefs = SoundPrefs::load(&path);
            helper.try_again();
        }
        let result = if !prefs.wants_helper() {
            helper.stop(&graph.take().unwrap_or_default());
            watching = None;
            Ok(())
        } else if let Some(graph) = &graph {
            helper.follow(&prefs, graph)
        } else if watching.is_none() {
            let events = events.clone();
            watch(move |graph| {
                let input = graph.map_or(Input::PipeWireGone, |g| Input::Changed(Box::new(g.clone())));
                events.send(input).is_ok()
            })
            .map(|started| watching = Some(started))
        } else {
            Ok(())
        };
        // Say each problem once, not twice a second.
        let problem = result.err().unwrap_or_default();
        if problem != said && !problem.is_empty() {
            eprintln!("sound: {problem}");
        }
        said = problem;
    }
}
