//! Keyboard shortcuts that work in every app, through the desktop's portal:
//! one to mute or unmute, and one to talk only while it is held.
//!
//! The desktop asks the user which keys to use, watches them, and tells us
//! nothing but "pressed" and "released" for these two.

use async_channel::{Receiver, Sender};
use futures_lite::{StreamExt, stream};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wave3_ipc::portal::{Options, PORTAL, PORTAL_PATH, ask, portal_gone, token};
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Variant,
    message,
};

const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
/// The name of our .desktop file, which is how desktops know an app.
const APP: &str = "org.aetherassembly.Wave3";
const MUTE: &str = "mute";
const TALK: &str = "talk";
const NAMES: [(&str, &str); 2] =
    [(MUTE, "Mute or unmute the mic"), (TALK, "Talk while held (push-to-talk)")];
const RETRY: Duration = Duration::from_secs(30);

type Triggers = Vec<(String, HashMap<String, OwnedVariant>)>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Toggle,
    Mute(bool),
}

/// Why it stopped working.
#[derive(Debug)]
enum End {
    /// We were asked to stop.
    Stopped,
    /// The user said no in the desktop's dialog.
    Declined,
    /// Asking again may open the dialog again, so wait for the user instead.
    Refused(String),
    /// Trying again later can't bother anyone.
    Broken(String),
}

impl From<zbus::Error> for End {
    fn from(e: zbus::Error) -> Self {
        Self::Broken(e.to_string())
    }
}

/// What the rest of the service sees. Cheap to clone.
#[derive(Clone, Default)]
pub struct Keys(Arc<Mutex<Shown>>);

#[derive(Default)]
struct Shown {
    text: String,
    change: Option<Sender<()>>,
}

impl Keys {
    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.0.lock().expect("shortcuts lock")
    }

    /// For the user: which keys do what, or why none do. Empty when off.
    pub fn text(&self) -> String {
        self.shown().text.clone()
    }

    fn say(&self, text: impl Into<String>) {
        self.shown().text = text.into();
    }

    /// Open the desktop's window for choosing other keys.
    pub fn change(&self) -> Result<(), String> {
        let shown = self.shown();
        let sender = shown.change.as_ref().ok_or("The keyboard shortcuts aren't working yet.")?;
        sender.try_send(()).map_err(|e| e.to_string())
    }
}

pub struct Shortcuts {
    keys: Keys,
    act: Arc<dyn Fn(Action) + Send + Sync>,
    running: Option<JoinHandle<End>>,
    /// Not before this, if it has to be tried again.
    retry_at: Option<Instant>,
    /// Leave the user alone until they switch it off and on again.
    given_up: bool,
}

impl Shortcuts {
    pub fn new(keys: Keys, act: impl Fn(Action) + Send + Sync + 'static) -> Self {
        Self { keys, act: Arc::new(act), running: None, retry_at: None, given_up: false }
    }

    /// Call regularly. Returns true if the user said no, and so the choice in
    /// the settings should be switched off again.
    pub fn follow(&mut self, on: bool, now: Instant) -> bool {
        if !on {
            self.stop();
            (self.retry_at, self.given_up) = (None, false);
            return false;
        }
        if self.running.as_ref().is_some_and(|thread| thread.is_finished()) {
            match self.join() {
                End::Stopped => {}
                End::Declined => {
                    self.given_up = true;
                    return true;
                }
                End::Refused(why) => {
                    self.keys.say(why);
                    self.given_up = true;
                }
                End::Broken(why) => {
                    eprintln!("keyboard shortcuts: {why}");
                    self.keys.say("Your desktop doesn't offer these shortcuts right now.");
                    self.retry_at = Some(now + RETRY);
                }
            }
        }
        if self.running.is_none() && !self.given_up && self.retry_at.is_none_or(|at| at <= now) {
            self.start();
        }
        false
    }

    fn start(&mut self) {
        let (sender, requests) = async_channel::unbounded();
        self.keys.shown().change = Some(sender);
        self.keys.say("Your desktop is asking which keys to use.");
        let (keys, act) = (self.keys.clone(), self.act.clone());
        self.running = Some(std::thread::spawn(move || {
            zbus::block_on(run(&keys, &*act, requests)).unwrap_or_else(|end| end)
        }));
    }

    fn join(&mut self) -> End {
        let Some(thread) = self.running.take() else { return End::Stopped };
        self.keys.shown().change = None;
        thread.join().unwrap_or_else(|_| End::Broken("crashed".into()))
    }

    /// Returns once a mic opened by the "talk" key is muted again.
    pub fn stop(&mut self) {
        // Without a sender, the thread's requests end, and so does it.
        self.keys.shown().change = None;
        self.join();
        self.keys.say("");
    }
}

/// Mutes the mic again however this ends, if the "talk" key opened it.
struct Talk<'a> {
    held: bool,
    act: &'a dyn Fn(Action),
}

impl Talk<'_> {
    fn key(&mut self, name: &str, pressed: bool) {
        match (name, pressed) {
            (MUTE, true) => (self.act)(Action::Toggle),
            (TALK, _) if pressed != self.held => {
                self.held = pressed;
                (self.act)(Action::Mute(!pressed));
            }
            _ => {}
        }
    }
}

impl Drop for Talk<'_> {
    fn drop(&mut self) {
        self.key(TALK, false);
    }
}

enum Input {
    Portal(zbus::Result<zbus::Message>),
    SessionClosed,
    PortalGone,
    ChangeKeys,
    Stop,
}

async fn run(
    keys: &Keys,
    act: &(dyn Fn(Action) + Send + Sync),
    requests: Receiver<()>,
) -> Result<End, End> {
    // A connection of its own, because an app may name itself only once on each.
    let bus = Connection::session().await?;
    let nothing = Options::new();
    let named = bus
        .call_method(
            Some(PORTAL),
            PORTAL_PATH,
            Some("org.freedesktop.host.portal.Registry"),
            "Register",
            &(APP, &nothing),
        )
        .await;
    if let Err(e) = named {
        // Older portals work it out by themselves.
        eprintln!("keyboard shortcuts: the desktop didn't take our name: {e}");
    }

    let signals = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(PORTAL)
        .path(PORTAL_PATH)
        .interface(INTERFACE)
        .build()?;
    let signals = MessageStream::for_match_rule(signals, &bus, None).await?;
    let gone = portal_gone(&bus).await?;

    let (asked, name) = (token(), token());
    let options = Options::from([
        ("handle_token", Variant::from(asked.as_str())),
        ("session_handle_token", Variant::from(name.as_str())),
    ]);
    let created = ask(&bus, INTERFACE, "CreateSession", &asked, &(options,)).await?;
    let session = created
        .and_then(|answer| String::try_from(answer.get("session_handle")?.clone()).ok())
        .and_then(|path| ObjectPath::try_from(path).ok())
        .ok_or_else(|| End::Broken("the desktop didn't start a session".into()))?;
    let closed = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(PORTAL)
        .path(session.clone())
        .interface("org.freedesktop.portal.Session")
        .member("Closed")
        .build()?;
    let closed = MessageStream::for_match_rule(closed, &bus, None).await?;

    let wanted: Vec<_> = NAMES
        .iter()
        .map(|(id, about)| {
            let mut options = Options::from([("description", Variant::from(*about))]);
            if *id == MUTE {
                options.insert("preferred_trigger", Variant::from("CTRL+ALT+m"));
            }
            (*id, options)
        })
        .collect();
    let asked = token();
    let options = Options::from([("handle_token", Variant::from(asked.as_str()))]);
    let body = (&session, wanted, "", options);
    let bind = ask(&bus, INTERFACE, "BindShortcuts", &asked, &body);
    // Switching it off must work while the dialog is open.
    let stopped = async {
        while requests.recv().await.is_ok() {}
        Err(End::Stopped)
    };
    let bound = futures_lite::future::or(stopped, async {
        bind.await.map_err(|e| End::Refused(format!("Your desktop didn't set up the shortcuts: {e}")))
    })
    .await?
    .ok_or(End::Declined)?;
    let triggers = bound.get("shortcuts").and_then(|v| Triggers::try_from(v.clone()).ok());
    keys.say(describe(&triggers.unwrap_or_default()));

    let requests = requests.map(|()| Input::ChangeKeys).chain(stream::once(Input::Stop));
    let events = stream::race(
        signals.map(Input::Portal),
        stream::race(closed.map(|_| Input::SessionClosed), gone.map(|_| Input::PortalGone)),
    );
    let mut inputs = Box::pin(stream::race(requests, events));
    let mut talk = Talk { held: false, act };
    while let Some(input) = inputs.next().await {
        match input {
            Input::Portal(message) => {
                let message = message?;
                let (header, body) = (message.header(), message.body());
                let member = header.member().map(|m| m.as_str()).unwrap_or_default();
                if member == "ShortcutsChanged" {
                    if let Ok((of, all)) = body.deserialize::<(OwnedObjectPath, Triggers)>()
                        && *of == session
                    {
                        keys.say(describe(&all));
                    }
                } else if let Ok((of, name, _, _)) =
                    body.deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedVariant>)>()
                    && *of == session
                {
                    match member {
                        "Activated" => talk.key(&name, true),
                        "Deactivated" => talk.key(&name, false),
                        _ => {}
                    }
                }
            }
            Input::ChangeKeys => {
                let options = Options::new();
                let opened = bus
                    .call_method(
                        Some(PORTAL),
                        PORTAL_PATH,
                        Some(INTERFACE),
                        "ConfigureShortcuts",
                        &(&session, "", options),
                    )
                    .await;
                if let Err(e) = opened {
                    eprintln!("keyboard shortcuts: {e}");
                    keys.say("Change the keys in your desktop's own keyboard settings.");
                }
            }
            Input::SessionClosed => {
                return Err(End::Refused("Your desktop switched the shortcuts off.".into()));
            }
            Input::PortalGone => return Err(End::Broken("the desktop's portal stopped".into())),
            Input::Stop => break,
        }
    }
    Ok(End::Stopped)
}

/// Such as "Mute or unmute: Ctrl+Alt+M. Talk while held: no key yet."
fn describe(triggers: &Triggers) -> String {
    let key = |id: &str| {
        triggers
            .iter()
            .find(|(name, _)| name == id)
            .and_then(|(_, about)| String::try_from(about.get("trigger_description")?.clone()).ok())
            .filter(|keys| !keys.is_empty())
            .unwrap_or_else(|| "no key yet".into())
    };
    format!("Mute or unmute: {}. Talk while held: {}.", key(MUTE), key(TALK))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_talk_key_opens_the_mic_only_while_it_is_held() {
        let done = RefCell::new(Vec::new());
        let act = |action| done.borrow_mut().push(action);
        let took = || std::mem::take(&mut *done.borrow_mut());
        let mut talk = Talk { held: false, act: &act };
        talk.key(TALK, true);
        talk.key(TALK, true);
        assert_eq!(took(), [Action::Mute(false)], "a repeated key counts once");
        talk.key(TALK, false);
        assert_eq!(took(), [Action::Mute(true)]);
        talk.key(MUTE, true);
        talk.key(MUTE, false);
        talk.key("other", true);
        assert_eq!(took(), [Action::Toggle]);
        drop(talk);
        assert_eq!(took(), [], "it wasn't open");

        let mut talk = Talk { held: false, act: &act };
        talk.key(TALK, true);
        took();
        drop(talk);
        assert_eq!(took(), [Action::Mute(true)], "losing the desktop mustn't leave the mic open");
    }

    #[test]
    fn keys_are_described_and_missing_ones_are_said() {
        let about = HashMap::from([(
            "trigger_description".to_string(),
            OwnedVariant::try_from(Variant::from("Ctrl+Alt+M")).unwrap(),
        )]);
        assert_eq!(
            describe(&vec![(MUTE.into(), about)]),
            "Mute or unmute: Ctrl+Alt+M. Talk while held: no key yet."
        );
    }
}
