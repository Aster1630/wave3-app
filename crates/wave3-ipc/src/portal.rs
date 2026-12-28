//! The desktop's own file dialog and keyboard shortcuts, through its portal
//! (org.freedesktop.portal.Desktop).

use futures_lite::{StreamExt, future};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use zbus::{DynamicType, OwnedVariant, Variant};
use zbus::{Connection, MatchRule, MessageStream, message};

pub const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

pub type Options<'a> = HashMap<&'a str, Variant<'a>>;
pub type Answer = HashMap<String, OwnedVariant>;

/// A name the portal hasn't seen from us yet.
pub fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("wave3_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Ask for something the user may have to answer. `token` must also be in the
/// body, as `handle_token`. `Ok(None)` means the user said no.
pub async fn ask<B: Serialize + DynamicType>(
    bus: &Connection,
    interface: &str,
    method: &str,
    token: &str,
    body: &B,
) -> zbus::Result<Option<Answer>> {
    let me = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_"));
    let path = format!("{PORTAL_PATH}/request/{}/{token}", me.unwrap_or_default());
    // Listen first: the answer can come before the call returns.
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(PORTAL)
        .interface("org.freedesktop.portal.Request")
        .member("Response")
        .path(path)
        .build()?;
    let mut answers = MessageStream::for_match_rule(rule, bus, None).await?;
    let mut gone = portal_gone(bus).await?;
    bus.call_method(Some(PORTAL), PORTAL_PATH, Some(interface), method, body).await?;
    let answer = future::or(async { answers.next().await }, async {
        gone.next().await;
        None
    })
    .await;
    let Some(message) = answer else {
        return Err(zbus::Error::Failure("the desktop's portal stopped".into()));
    };
    let (code, results): (u32, Answer) = message?.body().deserialize()?;
    match code {
        0 => Ok(Some(results)),
        1 => Ok(None),
        _ => Err(zbus::Error::Failure("the desktop didn't allow it".into())),
    }
}

/// Yields when the portal stops or is replaced.
pub async fn portal_gone(bus: &Connection) -> zbus::Result<zbus::fdo::NameOwnerChangedStream> {
    let names = zbus::fdo::DBusProxy::new(bus).await?;
    names.receive_name_owner_changed_with_args(&[(0, PORTAL)]).await
}

/// Let the user pick a file to open, or a new one with this name to save.
/// Don't call this from a thread that uses zbus.
pub fn pick_file(title: &str, save_as: Option<&str>) -> Result<Option<PathBuf>, String> {
    let answer = zbus::block_on(async {
        let bus = Connection::session().await?;
        let token = token();
        let filter = ("Wave:3 backup", vec![(0u32, "*.json")]);
        let mut options = Options::from([
            ("handle_token", Variant::from(token.as_str())),
            ("filters", Variant::from(vec![filter])),
        ]);
        if let Some(name) = save_as {
            options.insert("current_name", Variant::from(name));
        }
        let method = if save_as.is_some() { "SaveFile" } else { "OpenFile" };
        ask(&bus, "org.freedesktop.portal.FileChooser", method, &token, &("", title, options)).await
    });
    let answer = answer.map_err(|e| {
        format!("The file dialog didn't open ({e}). In a terminal, 'wave3ctl backup' and 'wave3ctl restore-backup' do the same.")
    })?;
    let Some(answer) = answer else { return Ok(None) };
    let uris = answer.get("uris").and_then(|v| Vec::<String>::try_from(v.clone()).ok());
    let path = uris.and_then(|all| all.first().and_then(|uri| path_of(uri)));
    path.map(Some).ok_or_else(|| "That isn't a file on this computer.".into())
}

/// The path in a `file://` address.
fn path_of(uri: &str) -> Option<PathBuf> {
    let coded = uri.strip_prefix("file://").filter(|p| p.starts_with('/'))?.as_bytes();
    let mut path = Vec::with_capacity(coded.len());
    let mut i = 0;
    while i < coded.len() {
        if coded[i] == b'%' {
            let digits = std::str::from_utf8(coded.get(i + 1..i + 3)?).ok()?;
            path.push(u8::from_str_radix(digits, 16).ok()?);
            i += 3;
        } else {
            path.push(coded[i]);
            i += 1;
        }
    }
    Some(OsString::from_vec(path).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_addresses_become_paths() {
        let path = |uri| path_of(uri).map(|p| p.display().to_string());
        assert_eq!(path("file:///home/a/My%20b%C3%A4ckup.json").as_deref(), Some("/home/a/My bäckup.json"));
        for bad in ["https://example.org/a.json", "file://server/a", "file:///a%2", "file:///a%zz"] {
            assert_eq!(path(bad), None, "{bad}");
        }
    }
}
