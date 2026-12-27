//! The helper: a second `pipewire` process, run as an ordinary client, that
//! holds the voice effects and the stream mix.
//!
//! ```text
//! mic ── effects ── "Wave:3 with effects"
//!                          │
//! app ── slot ─┬─ hear ──────── your headphones
//!              └─ send ─── stream mix ── "Wave:3 Stream Mix"
//! ```

use crate::control::{run, set_mute, set_target, set_volume, tied};
use crate::graph::Graph;
use crate::prefs::{Effects, Level, LowCut, SoundPrefs};
use crate::{EFFECTS_MIC, MIC_SEND, OURS, SLOTS, STREAM_MIX, hear, send, slot};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// The effects' controls are set on this side of the filter.
const EFFECTS_INPUT: &str = "wave3.effects";
const MIX_INPUT: &str = "wave3.mix.in";
/// After the helper stops by itself, wait this long, and longer each time.
const RETRY: Duration = Duration::from_secs(3);
const TRIES: u32 = 4;
/// After running this long, an exit counts as the first one again.
const STEADY: Duration = Duration::from_secs(60);

/// Noise removal is done by a plugin that some systems have installed.
pub fn noise_plugin() -> Option<PathBuf> {
    ["/usr/lib/ladspa", "/usr/lib64/ladspa", "/usr/lib/x86_64-linux-gnu/ladspa",
     "/usr/lib/aarch64-linux-gnu/ladspa", "/usr/local/lib/ladspa"]
        .iter()
        .map(|folder| Path::new(folder).join("librnnoise_ladspa.so"))
        .find(|plugin| plugin.exists())
}

/// Every effect's settings, by the names used in the filter below.
fn controls(e: &Effects) -> Vec<(&'static str, f64)> {
    // The compressor works on logarithms: 1.0 here is 20 dB.
    // Speech above -32 dB is turned down by up to 4:1, and everything is then
    // turned up a little to make up for it.
    let squeeze = 0.0001 + e.compressor / 100.0 * 0.75;
    let makeup = 0.3 * squeeze;
    vec![
        // Nobody can hear 5 Hz, so that's "off".
        ("low_cut:Freq", match e.low_cut {
            LowCut::Off => 5.0,
            LowCut::Gentle => 80.0,
            LowCut::Strong => 120.0,
        }),
        ("bass:Gain", e.bass),
        ("mid:Gain", e.mid),
        ("treble:Gain", e.treble),
        ("amount:Mult", -squeeze),
        ("amount:Add", -1.6 * squeeze + makeup),
        ("bounds:Max", makeup),
    ]
}

/// The filter, as nodes and the cables between them.
fn effects(mic: &str, e: &Effects, noise: Option<&Path>) -> String {
    let value = |name: &str| controls(e).iter().find(|(n, _)| *n == name).expect("known").1;
    let mut nodes = String::new();
    let mut add = |name: &str, label: &str, control: String| {
        let _ = writeln!(
            nodes,
            "        {{ type = builtin name = {name} label = {label} control = {{ {control} }} }}"
        );
    };
    add("low_cut", "bq_highpass", format!("Freq = {:.1} Q = 0.707", value("low_cut:Freq")));
    add("bass", "bq_lowshelf", format!("Freq = 150.0 Q = 0.7 Gain = {:.2}", e.bass));
    add("mid", "bq_peaking", format!("Freq = 1200.0 Q = 0.8 Gain = {:.2}", e.mid));
    add("treble", "bq_highshelf", format!("Freq = 5000.0 Q = 0.7 Gain = {:.2}", e.treble));
    // Compressor: measure how loud it is, turn that into a volume, apply it.
    add("split", "copy", String::new());
    add("size", "abs", String::new());
    add("loudness", "bq_lowpass", "Freq = 8.0 Q = 0.5".into());
    add("log", "log", "Base = 10.0 M1 = 1.0 M2 = 1.0".into());
    add("amount", "linear", format!(
        "Mult = {:.5} Add = {:.5}", value("amount:Mult"), value("amount:Add")
    ));
    add("bounds", "clamp", format!("Min = -2.0 Max = {:.5}", value("bounds:Max")));
    add("volume", "exp", "Base = 10.0".into());
    add("apply", "mult", String::new());
    add("limit", "clamp", "Min = -0.98 Max = 0.98".into());

    let mut chain = vec![];
    if let Some(plugin) = noise {
        let _ = writeln!(
            nodes,
            "        {{ type = ladspa name = noise plugin = {} label = noise_suppressor_mono \
             control = {{ \"VAD Threshold (%)\" = 50.0 }} }}",
            quoted(&plugin.to_string_lossy())
        );
        chain.push(("noise:Output", "low_cut:In"));
    }
    chain.extend([
        ("low_cut:Out", "bass:In"),
        ("bass:Out", "mid:In"),
        ("mid:Out", "treble:In"),
        ("treble:Out", "split:In"),
        ("split:Out", "apply:In 1"),
        ("split:Out", "size:In"),
        ("size:Out", "loudness:In"),
        ("loudness:Out", "log:In"),
        ("log:Out", "amount:In"),
        ("amount:Out", "bounds:In"),
        ("bounds:Out", "volume:In"),
        ("volume:Out", "apply:In 2"),
        ("apply:Out", "limit:In"),
    ]);
    let links: String = chain
        .iter()
        .map(|(from, to)| format!("        {{ output = \"{from}\" input = \"{to}\" }}\n"))
        .collect();
    let input = if noise.is_some() { "noise:Input" } else { "low_cut:In" };
    format!(
        "  {{ name = libpipewire-module-filter-chain args = {{
      node.description = \"Wave:3 with effects\"
      audio.rate = 48000 audio.channels = 1 audio.position = [ MONO ]
      filter.graph = {{
      nodes = [\n{nodes}      ]
      links = [\n{links}      ]
      inputs = [ \"{input}\" ] outputs = [ \"limit:Out\" ]
      }}
      capture.props = {{ node.name = {EFFECTS_INPUT} target.object = {mic} {QUIET} }}
      playback.props = {{ node.name = {EFFECTS_MIC} media.class = Audio/Source priority.session = 1 }}
  }} }}\n",
        mic = quoted(mic),
    )
}

/// For streams between our own parts: don't keep devices awake, never connect
/// to anything but the named target, and don't let the desktop bring back an
/// old volume.
const QUIET: &str = "node.passive = true node.dont-fallback = true node.linger = true \
                     state.restore-props = false state.restore-target = false";
/// Hidden from volume controls, and never picked as the default device.
const PLUMBING: &str = "media.class = Audio/Sink node.virtual = true priority.session = 1 \
                        state.restore-props = false";

fn cable(capture: &str, playback: &str) -> String {
    format!(
        "  {{ name = libpipewire-module-loopback args = {{ audio.position = [ FL FR ]\n      \
         capture.props = {{ {capture} }}\n      playback.props = {{ {playback} }} }} }}\n"
    )
}

fn mix(mic: Option<&str>) -> String {
    let mut all = cable(
        &format!("node.name = {MIX_INPUT} {PLUMBING}"),
        &format!(
            "node.name = {STREAM_MIX} node.description = \"Wave:3 Stream Mix\" \
             media.class = Audio/Source priority.session = 1"
        ),
    );
    let to_mix = |name: &str| format!("node.name = {name} target.object = {MIX_INPUT} {QUIET}");
    for i in 1..=SLOTS {
        // This one has no target, so it follows the user's default output.
        let heard = format!(
            "node.name = {} node.passive = true state.restore-props = false \
             state.restore-target = false",
            hear(i)
        );
        all += &cable(&format!("node.name = {} {PLUMBING}", slot(i)), &heard);
        all += &cable(
            &format!(
                "node.name = {OURS}tap.{i} target.object = {} stream.capture.sink = true {QUIET}",
                slot(i)
            ),
            &to_mix(&send(i)),
        );
    }
    if let Some(mic) = mic {
        all += &cable(
            &format!("node.name = {OURS}mictap target.object = {} {QUIET}", quoted(mic)),
            &to_mix(MIC_SEND),
        );
    }
    all
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// What the helper has to be restarted for. Everything else changes live.
#[derive(Debug, Clone, PartialEq)]
struct Shape {
    mic: Option<String>,
    effects: bool,
    noise: Option<PathBuf>,
    mix: bool,
}

impl Shape {
    fn config(&self, prefs: &SoundPrefs) -> String {
        let mic = self.mic.as_deref();
        let with_effects = mic.filter(|_| self.effects);
        let mut modules = String::new();
        if let Some(mic) = with_effects {
            modules += &effects(mic, &prefs.effects, self.noise.as_deref());
        }
        if self.mix {
            modules += &mix(with_effects.map(|_| EFFECTS_MIC).or(mic));
        }
        format!(
            "# Written by wave3d each time it starts the helper. Changes here are lost.
context.properties = {{ log.level = 1 }}
context.spa-libs = {{
  audio.convert.* = audioconvert/libspa-audioconvert
  support.* = support/libspa-support
}}
context.modules = [
  {{ name = libpipewire-module-rt args = {{ }} flags = [ ifexists nofail ] }}
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
{modules}]\n"
        )
    }
}

/// Keeps the helper in line with what the user chose.
#[derive(Default)]
pub struct Helper {
    running: Option<(Shape, Child)>,
    /// Which app is in which slot.
    slots: [Option<String>; SLOTS],
    /// The last level given to each of our nodes, and the node's id then.
    levels: BTreeMap<String, (u32, Level)>,
    effects: Option<(u32, Effects)>,
    /// Streams we already sent to a slot, so it isn't tried twice.
    routed: BTreeMap<u32, usize>,
    mic: Option<String>,
    started: Option<Instant>,
    failed: u32,
    retry_at: Option<Instant>,
}

impl Helper {
    /// Call after every change, and now and then.
    pub fn follow(&mut self, prefs: &SoundPrefs, graph: &Graph) -> Result<(), String> {
        // Keep the name while the mic is unplugged, so nothing has to restart
        // when it comes back.
        if let Some(mic) = graph.wave3_mic() {
            self.mic = Some(mic.name.clone());
        }
        let shape = Shape {
            mic: self.mic.clone(),
            effects: prefs.effects.on && self.mic.is_some(),
            noise: noise_plugin().filter(|_| prefs.effects.on && prefs.effects.noise_removal),
            mix: prefs.mix.on,
        };
        if !shape.effects && !shape.mix {
            self.stop(graph);
            return Ok(());
        }
        if let Some((_, child)) = &mut self.running
            && let Ok(Some(status)) = child.try_wait()
        {
            self.running = None;
            self.release(graph);
            self.forget_nodes();
            if self.started.is_some_and(|t| t.elapsed() > STEADY) {
                self.failed = 0;
            }
            self.retry_later();
            return Err(format!("the sound helper stopped by itself ({status})"));
        }
        if self.running.as_ref().is_none_or(|(now, _)| *now != shape) {
            if self.failed >= TRIES || self.retry_at.is_some_and(|t| Instant::now() < t) {
                return Ok(());
            }
            self.stop(graph);
            let child = start(&shape.config(prefs)).inspect_err(|_| self.retry_later())?;
            self.running = Some((shape, child));
            self.started = Some(Instant::now());
        }
        self.set_effects(prefs, graph)?;
        if prefs.mix.on {
            self.set_level(graph, MIC_SEND, prefs.mix.mic)?;
            self.place_apps(prefs, graph)?;
        }
        Ok(())
    }

    /// The user changed something, so it's worth trying again.
    pub fn try_again(&mut self) {
        self.failed = 0;
        self.retry_at = None;
    }

    fn retry_later(&mut self) {
        self.failed += 1;
        self.retry_at = Some(Instant::now() + RETRY * self.failed);
    }

    /// Let go of the apps first, so they never play into a missing device.
    pub fn stop(&mut self, graph: &Graph) {
        let released = self.release(graph);
        let Some((_, mut child)) = self.running.take() else { return };
        if released {
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = child.kill();
        let _ = child.wait();
        self.forget_nodes();
    }

    /// Send every app in a slot back to the default output. True if any was.
    fn release(&self, graph: &Graph) -> bool {
        let ours = |target: &String| target.starts_with(OURS);
        let streams: Vec<_> = graph.targets.iter().filter(|(_, t)| ours(t)).collect();
        for (stream, _) in &streams {
            if let Err(why) = set_target(**stream, None) {
                eprintln!("{why}");
            }
        }
        !streams.is_empty()
    }

    fn forget_nodes(&mut self) {
        self.levels.clear();
        self.routed.clear();
        self.effects = None;
    }

    fn set_effects(&mut self, prefs: &SoundPrefs, graph: &Graph) -> Result<(), String> {
        let Some(node) = graph.node(EFFECTS_INPUT) else { return Ok(()) };
        if self.effects == Some((node.id, prefs.effects)) {
            return Ok(());
        }
        let list: String =
            controls(&prefs.effects).iter().map(|(n, v)| format!("\"{n}\" {v:.5} ")).collect();
        run("pw-cli", &["set-param", &node.id.to_string(), "Props", &format!("{{ params = [ {list}] }}")])?;
        self.effects = Some((node.id, prefs.effects));
        Ok(())
    }

    /// Compares with what was set last, not with what is there now. The window
    /// moves these volumes itself while a slider is dragged.
    fn set_level(&mut self, graph: &Graph, name: &str, level: Level) -> Result<bool, String> {
        let Some(node) = graph.node(name) else { return Ok(false) };
        if self.levels.get(name) != Some(&(node.id, level)) {
            set_volume(node.id, level.volume)?;
            set_mute(node.id, level.mute)?;
            self.levels.insert(name.into(), (node.id, level));
        }
        Ok(true)
    }

    fn place_apps(&mut self, prefs: &SoundPrefs, graph: &Graph) -> Result<(), String> {
        let apps = graph.apps();
        self.routed.retain(|stream, _| apps.iter().any(|a| a.streams.contains(stream)));
        for app in &apps {
            let Some(i) = self.slot_for(&app.name, |name| apps.iter().any(|a| a.name == name)) else {
                continue; // All slots are taken. The app plays normally.
            };
            let levels = prefs.mix.apps.get(&app.name).copied().unwrap_or_default();
            // Volumes first, so the app is never too loud for a moment.
            if !(self.set_level(graph, &hear(i), levels.hear)?
                && self.set_level(graph, &send(i), levels.stream)?
                && graph.node(&slot(i)).is_some())
            {
                continue; // The helper is still starting.
            }
            for stream in &app.streams {
                let chosen = graph.has_own_device(*stream);
                if !chosen && self.routed.get(stream) != Some(&i) {
                    set_target(*stream, Some(&slot(i)))?;
                    self.routed.insert(*stream, i);
                }
            }
        }
        Ok(())
    }

    /// Keep an app where it is, or use a free slot, or one whose app is gone.
    fn slot_for(&mut self, app: &str, playing: impl Fn(&str) -> bool) -> Option<usize> {
        let find = |slots: &[Option<String>], f: &dyn Fn(Option<&str>) -> bool| {
            slots.iter().position(|s| f(s.as_deref()))
        };
        let i = find(&self.slots, &|s| s == Some(app))
            .or_else(|| find(&self.slots, &|s| s.is_none()))
            .or_else(|| find(&self.slots, &|s| s.is_some_and(|s| !playing(s))))?;
        self.slots[i] = Some(app.into());
        Some(i + 1)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        if let Some((_, child)) = &mut self.running {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn start(config: &str) -> Result<Child, String> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    let path = Path::new(&folder).join("wave3/helper.conf");
    wave3_ipc::files::write(&path, config)
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    tied("pipewire")
        .arg("-c")
        .arg(&path)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start the sound helper: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_keep_their_slot_and_take_over_unused_ones() {
        let mut helper = Helper::default();
        let everyone = |_: &str| true;
        for i in 1..=SLOTS {
            assert_eq!(helper.slot_for(&format!("app{i}"), everyone), Some(i));
        }
        assert_eq!(helper.slot_for("app3", everyone), Some(3));
        assert_eq!(helper.slot_for("one too many", everyone), None);
        assert_eq!(helper.slot_for("new", |name| name != "app5"), Some(5));
    }

    #[test]
    fn effects_that_are_off_change_nothing() {
        let off = controls(&Effects::default());
        let get = |name| off.iter().find(|(n, _)| *n == name).unwrap().1;
        assert_eq!((get("bass:Gain"), get("mid:Gain"), get("treble:Gain")), (0.0, 0.0, 0.0));
        assert!(get("bounds:Max").abs() < 0.0001 && get("amount:Mult").abs() < 0.001);
    }

    #[test]
    fn device_names_cannot_break_out_of_the_config() {
        let text = effects(r#"evil" } bad = { "x"#, &Effects::default(), None);
        assert!(text.contains(r#"target.object = "evil\" } bad = { \"x""#));
    }
}
