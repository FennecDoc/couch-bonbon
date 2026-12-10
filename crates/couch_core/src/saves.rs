//! Sandboxed saves: every game file lives in the session's save directory
//! (`saves/<save_namespace>/`, D-012). A directory convention, not a security boundary
//! (D-013), but [`SaveStore`] refuses names that would leave the directory.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Serialize, de::DeserializeOwned};

/// Reads and writes JSON save files in the game's save directory.
#[derive(Resource, Clone, Debug)]
pub struct SaveStore {
    dir: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("invalid save name `{0}`: use letters, digits, `_`, `-` and `.` only")]
    InvalidName(String),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{0}")]
    Encode(#[from] serde_json::Error),
}

/// Result of [`SaveStore::load`].
#[derive(Debug)]
pub enum Loaded<T> {
    Found(T),
    /// No file yet (first run).
    Missing,
    /// The file could not be parsed; it was moved aside to `<name>.corrupt`.
    Corrupt {
        error: String,
    },
}

impl<T> Loaded<T> {
    pub fn unwrap_or_default(self) -> T
    where
        T: Default,
    {
        match self {
            Loaded::Found(t) => t,
            _ => T::default(),
        }
    }
}

/// A save name is a single plain file name (`best_scores.json`). No separators,
/// no `..`, no drive letters, nothing hidden.
pub fn is_valid_save_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.contains("..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

impl SaveStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, name: &str) -> Result<PathBuf, SaveError> {
        if is_valid_save_name(name) { Ok(self.dir.join(name)) } else { Err(SaveError::InvalidName(name.into())) }
    }

    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), SaveError> {
        let path = self.path(name)?;
        let bytes = serde_json::to_vec_pretty(value)?;
        couch_contract::comfort::atomic_write(&path, &bytes)
            .map_err(|e| SaveError::Io { path: path.clone(), source: std::io::Error::other(e.to_string()) })
    }

    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Loaded<T>, SaveError> {
        let path = self.path(name)?;
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Loaded::Missing),
            Err(e) => return Err(SaveError::Io { path, source: e }),
        };
        match serde_json::from_slice(&bytes) {
            Ok(v) => Ok(Loaded::Found(v)),
            Err(e) => {
                let mut aside = path.clone().into_os_string();
                aside.push(".corrupt");
                let _ = std::fs::rename(&path, &aside);
                warn!("save {} was corrupt ({e}); moved aside", path.display());
                Ok(Loaded::Corrupt { error: e.to_string() })
            }
        }
    }

    pub fn delete(&self, name: &str) -> Result<(), SaveError> {
        let path = self.path(name)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SaveError::Io { path, source: e }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Default)]
    struct Best {
        score: u32,
    }

    #[test]
    fn round_trip_and_missing() {
        let dir = tempfile::tempdir().unwrap();
        let store = SaveStore::new(dir.path().join("ns"));
        assert!(matches!(store.load::<Best>("best.json").unwrap(), Loaded::Missing));
        store.save("best.json", &Best { score: 7 }).unwrap();
        assert!(matches!(store.load::<Best>("best.json").unwrap(), Loaded::Found(Best { score: 7 })));
        store.delete("best.json").unwrap();
        assert!(matches!(store.load::<Best>("best.json").unwrap(), Loaded::Missing));
    }

    #[test]
    fn names_cannot_escape_the_directory() {
        let store = SaveStore::new("saves");
        for bad in ["", "../x.json", "a/b.json", "a\\b.json", "C:x.json", ".hidden", "x..json", "/abs.json"] {
            assert!(store.path(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(store.path("best_scores-v1.json").is_ok());
    }

    #[test]
    fn corrupt_file_is_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        let store = SaveStore::new(dir.path());
        std::fs::write(dir.path().join("best.json"), b"{ nope").unwrap();
        assert!(matches!(store.load::<Best>("best.json").unwrap(), Loaded::Corrupt { .. }));
        assert!(dir.path().join("best.json.corrupt").exists());
        assert!(matches!(store.load::<Best>("best.json").unwrap(), Loaded::Missing));
    }
}
