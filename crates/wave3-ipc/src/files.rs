//! Small settings files in the user's home folder.

use serde::de::DeserializeOwned;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The app's folder below `variable`, or below `fallback` in the home folder.
pub fn folder(variable: &str, fallback: &str) -> Option<PathBuf> {
    let absolute = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = absolute(variable).or_else(|| absolute("HOME").map(|home| home.join(fallback)))?;
    Some(base.join("wave3"))
}

/// Write a file only its owner can read. The new file is swapped in whole, so
/// a crash can't leave half of one.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    create_folder(path.parent().unwrap_or(Path::new(".")))?;
    write_file(path, text)
}

/// Create a folder only its owner can open, if it isn't there.
pub fn create_folder(folder: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// Like `write`, for a folder that must exist already.
pub fn write_file(path: &Path, text: &str) -> io::Result<()> {
    // A name of our own, in case another program is writing the same file.
    let temp = path.with_extension(format!("{}.new", std::process::id()));
    let written = write_new(&temp, text).and_then(|()| std::fs::rename(&temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

fn write_new(temp: &Path, text: &str) -> io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Call before reading a file that will be written again later. One that can't
/// be used is moved aside, so saving doesn't destroy it, and `Ok` says so.
/// After an `Err` it is still there, and nothing may be saved.
pub fn rescue<T: DeserializeOwned>(path: &Path) -> Result<Option<String>, String> {
    let why = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<T>(&text) {
            Ok(_) => return Ok(None),
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => e.to_string(),
    };
    let aside = path.with_extension("json.damaged");
    std::fs::rename(path, &aside)
        .map_err(|e| format!("{} can't be read ({why}) or moved ({e})", path.display()))?;
    Ok(Some(format!("{} couldn't be read ({why}). It is now {}.", path.display(), aside.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn unusable_files_are_moved_not_lost() {
        type Any = BTreeMap<String, String>;
        let folder = std::env::temp_dir().join(format!("wave3-files-{}", std::process::id()));
        let path = folder.join("some.json");
        assert_eq!(rescue::<Any>(&path), Ok(None), "missing is fine");
        write(&path, "{}").unwrap();
        assert_eq!(rescue::<Any>(&path), Ok(None));
        assert!(path.exists());

        for bad in [&b"{ not json"[..], b"\xff\xfe"] {
            std::fs::write(&path, bad).unwrap();
            assert!(rescue::<Any>(&path).unwrap().is_some());
            assert!(!path.exists());
            assert_eq!(std::fs::read(folder.join("some.json.damaged")).unwrap(), bad);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing left lying around");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
