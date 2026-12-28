//! A background D-Bus connection for programs with their own main loop.

use crate::{Snapshot, Wave3Proxy, explain};
use async_channel::{Receiver, Sender};
use futures_lite::{StreamExt, stream};
use std::collections::BTreeMap;
use std::time::Duration;
use wave3_proto::Field;

/// Pause after each change, so dragging a slider sends the mic a few values a
/// second instead of a flood. The last position always gets sent.
const BETWEEN_CHANGES: Duration = Duration::from_millis(80);

#[derive(Debug, Clone)]
pub enum Event {
    State(Snapshot),
    /// Which keyboard shortcuts work, in words for the user.
    Shortcuts(String),
    /// wave3d isn't running. A `State` follows when it starts.
    ServiceStopped,
    /// Something the user asked for didn't work.
    Failed(String),
}

#[derive(Debug, Clone)]
enum Command {
    Set(Field, String),
    Save,
    Forget,
    ChangeShortcuts,
}

/// Cheap to clone. The connection closes when the last clone is dropped.
#[derive(Debug, Clone)]
pub struct Client(Sender<Command>);

impl Client {
    /// `on_event` runs on the client's own thread. It must not block or use zbus.
    pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Self {
        let (sender, commands) = async_channel::unbounded();
        std::thread::spawn(move || {
            if let Err(e) = zbus::block_on(run(commands, &on_event)) {
                on_event(Event::Failed(explain(&e)));
            }
        });
        Self(sender)
    }

    pub fn set(&self, field: Field, value: impl ToString) {
        self.send(Command::Set(field, value.to_string()));
    }
    pub fn save(&self) {
        self.send(Command::Save);
    }
    pub fn forget(&self) {
        self.send(Command::Forget);
    }
    pub fn change_shortcuts(&self) {
        self.send(Command::ChangeShortcuts);
    }

    fn send(&self, command: Command) {
        // Fails only if the bus connection died, which was already reported.
        let _ = self.0.try_send(command);
    }
}

enum Input {
    Changed(Snapshot),
    Shortcuts(String),
    Service { running: bool },
    Do(Command),
    Quit,
}

async fn run(commands: Receiver<Command>, on_event: &impl Fn(Event)) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    let mic = Wave3Proxy::new(&bus).await?;

    // Listen before asking for the state, so no change can slip between.
    let changes = mic.receive_state_changed().await?.filter_map(|signal| {
        signal.args().ok().map(|args| Input::Changed(args.state().clone()))
    });
    let owners = mic
        .inner()
        .receive_owner_changed()
        .await?
        .map(|owner| Input::Service { running: owner.is_some() });
    let shortcuts = mic
        .receive_shortcuts_changed()
        .await
        .then(|change| async move { change.get().await })
        .filter_map(|text| text.ok().map(Input::Shortcuts));
    let changes = stream::race(changes, shortcuts);
    let requests =
        commands.clone().map(Input::Do).chain(stream::once(Input::Quit));
    let mut inputs = Box::pin(stream::race(requests, stream::race(changes, owners)));

    match mic.get_state().await {
        Ok(state) => on_event(Event::State(state)),
        Err(_) => on_event(Event::ServiceStopped),
    }

    while let Some(input) = inputs.next().await {
        match input {
            Input::Changed(state) => on_event(Event::State(state)),
            Input::Shortcuts(text) => on_event(Event::Shortcuts(text)),
            Input::Service { running: false } => on_event(Event::ServiceStopped),
            Input::Service { running: true } => {
                if let Ok(state) = mic.get_state().await {
                    on_event(Event::State(state));
                }
            }
            Input::Do(first) => {
                for command in latest(first, &commands) {
                    let result = match command {
                        Command::Set(field, value) => {
                            mic.set(field.name(), &value).await.map(drop)
                        }
                        Command::Save => mic.save().await.map(drop),
                        Command::Forget => mic.forget().await,
                        Command::ChangeShortcuts => mic.change_shortcuts().await,
                    };
                    if let Err(e) = result {
                        on_event(Event::Failed(explain(&e)));
                    }
                }
                // This thread does nothing else, so it may sleep.
                std::thread::sleep(BETWEEN_CHANGES);
            }
            Input::Quit => break,
        }
    }
    Ok(())
}

/// Take everything that is waiting, keeping only the newest value per setting,
/// so dragging a slider doesn't build up a backlog.
fn latest(first: Command, waiting: &Receiver<Command>) -> Vec<Command> {
    let mut sets = BTreeMap::new();
    let mut others = Vec::new();
    for command in std::iter::once(first).chain(std::iter::from_fn(|| waiting.try_recv().ok())) {
        match command {
            Command::Set(field, value) => {
                sets.insert(field, value);
            }
            other => others.push(other),
        }
    }
    sets.into_iter().map(|(f, v)| Command::Set(f, v)).chain(others).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_slider_sends_only_its_last_position() {
        let (tx, rx) = async_channel::unbounded();
        for v in 2..=9 {
            tx.try_send(Command::Set(Field::Gain, v.to_string())).unwrap();
        }
        tx.try_send(Command::Save).unwrap();
        tx.try_send(Command::Set(Field::Mute, "on".into())).unwrap();
        let sent = latest(Command::Set(Field::Gain, "1".into()), &rx);
        assert_eq!(
            format!("{sent:?}"),
            r#"[Set(Gain, "9"), Set(Mute, "on"), Save]"#
        );
    }
}
