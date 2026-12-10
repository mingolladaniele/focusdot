use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("storage io error: {0}")]
    Io(#[from] io::Error),
    #[error("storage json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writes `value` as pretty JSON. The data goes to a temporary file first and replaces the
/// original only once fully written, so a crash or a full disk never leaves half a file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(value)?;
    let tmp = sibling(path, "tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T, StorageError> {
    if !path.exists() {
        return Ok(T::default());
    }

    let json = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&json)?)
}

/// Loads `path`, falling back to the default value. A file that exists but cannot be read is
/// moved aside as `<name>.corrupt-<stamp>` first, so the next save cannot overwrite the only
/// copy of the user's data.
pub fn load_or_preserve<T: DeserializeOwned + Default>(path: &Path, stamp: &str) -> T {
    match load_json(path) {
        Ok(value) => value,
        Err(_) => {
            let _ = fs::rename(path, sibling(path, &format!("corrupt-{stamp}")));
            T::default()
        }
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    path.with_file_name(name)
}
