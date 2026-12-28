//! Everything that touches the computer's sound.
//!
//! It drives the tools that come with PipeWire and WirePlumber instead of
//! linking to them. Voice effects and the stream mix live in one helper process
//! (see `helper`). When that process ends, for whatever reason, its virtual
//! devices are gone and every app plays normally again.

pub mod backup;
pub mod control;
pub mod graph;
pub mod helper;
pub mod prefs;
pub mod presets;

/// All our own devices and streams have names starting with this.
pub const OURS: &str = "wave3.";
/// The mic with voice effects.
pub const EFFECTS_MIC: &str = "wave3.mic";
/// What a streaming app records.
pub const STREAM_MIX: &str = "wave3.mix";
/// How many apps can be in the stream mix at once.
pub const SLOTS: usize = 8;

/// The part of a slot that you hear.
pub fn hear(slot: usize) -> String {
    format!("{OURS}hear.{slot}")
}
/// The part of a slot that goes to the stream.
pub fn send(slot: usize) -> String {
    format!("{OURS}send.{slot}")
}
/// The device an app plays to while it is in the stream mix.
pub fn slot(slot: usize) -> String {
    format!("{OURS}slot.{slot}")
}
pub const MIC_SEND: &str = "wave3.micsend";
