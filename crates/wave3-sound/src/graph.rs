//! What is playing and recording right now, from `pw-dump --monitor`. It only
//! speaks up when something changes, so watching costs next to nothing.

use crate::control::tied;
use crate::OURS;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::BufReader;
use std::process::{Child, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Headphones or speakers.
    Output,
    Mic,
    /// An app playing sound.
    Playing,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub kind: Kind,
    pub name: String,
    /// The app's name or the device's description.
    pub label: String,
    /// 0 to 1 on the desktop's volume scale. Can be more for boosted apps.
    pub volume: f64,
    pub mute: bool,
    /// The app was set to play on a certain device, in its own settings.
    own_device: bool,
}

impl Node {
    pub fn is_ours(&self) -> bool {
        self.name.starts_with(OURS)
    }
}

/// An app can have several streams, such as one per browser tab.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub streams: Vec<u32>,
    pub volume: f64,
    pub mute: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Graph {
    nodes: BTreeMap<u32, Node>,
    pub default_output: String,
    pub default_mic: String,
    /// Streams that were sent to a certain device.
    pub targets: BTreeMap<u32, String>,
}

#[derive(Deserialize)]
struct Object {
    id: u32,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    info: Value,
    #[serde(default)]
    props: Value,
    #[serde(default)]
    metadata: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    subject: u32,
    key: String,
    value: Value,
}

impl Graph {
    /// From one batch of `pw-dump` output.
    pub fn parse(json: &str) -> serde_json::Result<Self> {
        let mut graph = Self::default();
        graph.merge(serde_json::from_str(json)?);
        Ok(graph)
    }

    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.values().find(|n| n.name == name)
    }

    /// Outputs or mics to choose from. Our own mics are real choices; the
    /// outputs we make are only plumbing.
    pub fn devices(&self, kind: Kind) -> Vec<&Node> {
        let mut found: Vec<_> = self
            .nodes
            .values()
            .filter(|n| n.kind == kind && !(kind == Kind::Output && n.is_ours()))
            .collect();
        found.sort_by(|a, b| a.label.cmp(&b.label));
        found
    }

    /// Whether the user sent this stream to a device of their choice. The
    /// stream mix leaves those alone.
    pub fn has_own_device(&self, stream: u32) -> bool {
        match self.targets.get(&stream) {
            Some(target) => !target.starts_with(OURS) && target != "-1",
            None => self.nodes.get(&stream).is_some_and(|n| n.own_device),
        }
    }

    pub fn wave3_mic(&self) -> Option<&Node> {
        self.nodes.values().find(|n| n.kind == Kind::Mic && n.name.contains("Elgato_Wave_3"))
    }

    /// Apps that are playing sound, by name.
    pub fn apps(&self) -> Vec<App> {
        let mut apps: BTreeMap<&str, App> = BTreeMap::new();
        for n in self.nodes.values().filter(|n| n.kind == Kind::Playing && !n.is_ours()) {
            apps.entry(&n.label)
                .or_insert_with(|| App {
                    name: n.label.clone(),
                    streams: Vec::new(),
                    volume: n.volume,
                    mute: n.mute,
                })
                .streams
                .push(n.id);
        }
        apps.into_values().collect()
    }

    /// Show a change at once, before PipeWire confirms it.
    pub fn expect(&mut self, node: u32, volume: Option<f64>, mute: Option<bool>) {
        if let Some(node) = self.nodes.get_mut(&node) {
            node.volume = volume.unwrap_or(node.volume);
            node.mute = mute.unwrap_or(node.mute);
        }
    }

    /// The stream mix slot an app is in.
    pub fn slot_of(&self, app: &App) -> Option<usize> {
        app.streams.iter().find_map(|stream| {
            self.targets.get(stream)?.strip_prefix(&format!("{OURS}slot."))?.parse().ok()
        })
    }

    fn merge(&mut self, objects: Vec<Object>) {
        for object in objects {
            if object.kind.ends_with(":Metadata") {
                if object.props["metadata.name"] == "default" {
                    self.read_metadata(object.metadata);
                }
            } else if let Some(node) = node(&object) {
                self.nodes.insert(object.id, node);
            } else if object.info.is_null() {
                self.nodes.remove(&object.id);
                self.targets.remove(&object.id);
            }
        }
    }

    /// Only holds what changed. Deleted entries aren't mentioned at all, so a
    /// target can be out of date here, but never missing.
    fn read_metadata(&mut self, entries: Vec<Entry>) {
        let name = |v: &Value| v["name"].as_str().unwrap_or_default().to_string();
        for entry in entries {
            match entry.key.as_str() {
                "default.audio.sink" => self.default_output = name(&entry.value),
                "default.audio.source" => self.default_mic = name(&entry.value),
                "target.object" => {
                    let target = match &entry.value {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    self.targets.insert(entry.subject, target);
                }
                _ => {}
            }
        }
    }
}

fn node(object: &Object) -> Option<Node> {
    if !object.kind.ends_with(":Node") {
        return None;
    }
    let props = object.info.get("props")?;
    let text = |key: &str| props[key].as_str().filter(|s| !s.is_empty()).map(String::from);
    let kind = match props["media.class"].as_str()? {
        "Audio/Sink" => Kind::Output,
        "Audio/Source" | "Audio/Source/Virtual" => Kind::Mic,
        "Stream/Output/Audio" => Kind::Playing,
        _ => Kind::Other,
    };
    let name = text("node.name").unwrap_or_default();
    let label = match kind {
        Kind::Playing => text("application.name").or_else(|| text("application.process.binary")),
        _ => text("node.description").or_else(|| text("node.nick")),
    };
    // Volumes are sent as factors. Sliders everywhere show the cube root.
    let state = &object.info["params"]["Props"][0];
    let loudest = state["channelVolumes"]
        .as_array()
        .and_then(|v| v.iter().filter_map(Value::as_f64).reduce(f64::max));
    Some(Node {
        id: object.id,
        kind,
        label: label.unwrap_or_else(|| name.clone()),
        name,
        volume: loudest.unwrap_or(1.0).cbrt(),
        mute: state["mute"].as_bool().unwrap_or(false),
        own_device: !props["target.object"].is_null(),
    })
}

/// Stops watching when dropped.
pub struct Watch(Child);

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Calls `on_change` with the whole picture after every change, and with `None`
/// if PipeWire goes away. Return false to stop.
pub fn watch(
    mut on_change: impl FnMut(Option<&Graph>) -> bool + Send + 'static,
) -> Result<Watch, String> {
    let mut child = tied("pw-dump")
        .args(["--monitor", "--no-colors"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not ask PipeWire what is playing: {e}"))?;
    let output = BufReader::new(child.stdout.take().expect("stdout is piped"));
    std::thread::spawn(move || {
        let mut graph = Graph::default();
        for batch in serde_json::Deserializer::from_reader(output).into_iter::<Vec<Object>>() {
            let Ok(batch) = batch else { break };
            let before = graph.clone();
            graph.merge(batch);
            if graph != before && !on_change(Some(&graph)) {
                return;
            }
        }
        on_change(None);
    });
    Ok(Watch(child))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(id: u32, app: &str, name: &str, factor: f64) -> String {
        format!(
            r#"{{"id":{id},"type":"PipeWire:Interface:Node","info":{{"props":{{"media.class":
            "Stream/Output/Audio","node.name":"{name}","application.name":"{app}"}},"params":
            {{"Props":[{{"mute":false,"channelVolumes":[{factor},0.0]}},{{"params":[]}}]}}}}}}"#
        )
    }

    fn merge(graph: &mut Graph, json: &str) {
        graph.merge(serde_json::from_str(json).unwrap());
    }

    #[test]
    fn groups_streams_by_app_and_forgets_closed_ones() {
        let mut g = Graph::default();
        let all = [
            stream(5, "Zen", "Zen", 0.125),
            stream(6, "Zen", "Zen", 0.5),
            stream(7, "Discord", "x", 1.0),
            stream(8, "PipeWire", "wave3.hear.1", 1.0),
        ];
        merge(&mut g, &format!("[{}]", all.join(",")));
        let apps = g.apps();
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Discord", "Zen"]);
        assert_eq!((apps[1].streams.clone(), apps[1].volume), (vec![5, 6], 0.5));
        merge(&mut g, r#"[{"id":7,"info":null}]"#);
        assert_eq!(g.apps().len(), 1);
    }

    #[test]
    fn reads_devices_defaults_and_targets() {
        let mut g = Graph::default();
        merge(
            &mut g,
            r#"[{"id":1,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Sink",
              "node.name":"headset","node.description":"My Headset"}}},
             {"id":2,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Sink",
              "node.name":"wave3.slot.1"}}},
             {"id":3,"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"default"},
              "metadata":[{"subject":0,"key":"default.audio.sink","value":{"name":"headset"}},
                          {"subject":9,"key":"target.object","value":"wave3.slot.1"}]}]"#,
        );
        let outputs = g.devices(Kind::Output);
        assert_eq!((outputs.len(), outputs[0].label.as_str()), (1, "My Headset"));
        assert_eq!(g.default_output, "headset");
        assert_eq!(g.targets[&9], "wave3.slot.1");
        merge(
            &mut g,
            r#"[{"id":3,"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"default"},
              "metadata":[{"subject":8,"key":"target.object","value":"headset"}]}]"#,
        );
        assert_eq!(g.targets.len(), 2, "an update only holds what changed");
        assert!(g.has_own_device(8) && !g.has_own_device(9));
    }
}
