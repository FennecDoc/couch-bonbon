//! Platform directories (D-012).
//!
//! | Purpose  | Windows                                   | Linux                                  |
//! |----------|-------------------------------------------|----------------------------------------|
//! | config   | `%APPDATA%\couch_bonbon\config\`          | `~/.config/couch_bonbon/`              |
//! | saves    | `%APPDATA%\couch_bonbon\saves\<ns>\`      | `~/.local/share/couch_bonbon/saves/<ns>/` |
//! | packages | `%APPDATA%\couch_bonbon\packages\`        | `~/.local/share/couch_bonbon/packages/`   |
//! | cache    | `%LOCALAPPDATA%\couch_bonbon\`             | `~/.cache/couch_bonbon/`                  |
//!
//! The cache holds unpacked `.couch` games (`unpacked/`); it is local to the computer and
//! can be deleted at any time.
//!
//! Setting `COUCH_BONBON_HOME` overrides everything (portable installs and tests):
//! config = `$HOME/config`, data = `$HOME`, cache = `$HOME/cache`.

use std::path::{Path, PathBuf};

use crate::APP_DIR_NAME;
use crate::error::ContractError;

pub const HOME_ENV: &str = "COUCH_BONBON_HOME";
pub const COMFORT_FILE: &str = "comfort.toml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CouchPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl CouchPaths {
    /// Resolve from `COUCH_BONBON_HOME` if set, otherwise from the OS conventions.
    pub fn discover() -> Result<Self, ContractError> {
        if let Some(home) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
            return Ok(Self::portable(Path::new(&home)));
        }
        let base = directories::BaseDirs::new().ok_or(ContractError::NoHomeDir)?;
        Ok(Self::from_base(base.config_dir(), base.data_dir()).with_cache_base(base.cache_dir()))
    }

    /// Layout rooted at a single directory.
    pub fn portable(home: &Path) -> Self {
        Self { config_dir: home.join("config"), data_dir: home.to_path_buf(), cache_dir: home.join("cache") }
    }

    /// Layout given the OS config and data base directories.
    /// On Windows both are `%APPDATA%`, so config gets its own subfolder.
    /// The cache defaults to `<data>/cache`; [`Self::with_cache_base`] sets the OS one.
    pub fn from_base(config_base: &Path, data_base: &Path) -> Self {
        let data_dir = data_base.join(APP_DIR_NAME);
        let config_dir = if cfg!(windows) { data_dir.join("config") } else { config_base.join(APP_DIR_NAME) };
        let cache_dir = data_dir.join("cache");
        Self { config_dir, data_dir, cache_dir }
    }

    /// Use the OS cache base (`%LOCALAPPDATA%`, `~/.cache`).
    pub fn with_cache_base(mut self, cache_base: &Path) -> Self {
        self.cache_dir = cache_base.join(APP_DIR_NAME);
        self
    }

    /// Where `.couch` games are unpacked.
    pub fn unpacked_dir(&self) -> PathBuf {
        self.cache_dir.join("unpacked")
    }

    pub fn comfort_file(&self) -> PathBuf {
        self.config_dir.join(COMFORT_FILE)
    }

    pub fn saves_root(&self) -> PathBuf {
        self.data_dir.join("saves")
    }

    /// Save directory for a (validated) namespace.
    pub fn save_dir(&self, namespace: &str) -> PathBuf {
        self.saves_root().join(namespace)
    }

    pub fn packages_dir(&self) -> PathBuf {
        self.data_dir.join("packages")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_layout() {
        let p = CouchPaths::portable(Path::new("/h"));
        assert_eq!(p.comfort_file(), PathBuf::from("/h/config/comfort.toml"));
        assert_eq!(p.save_dir("spacewar"), PathBuf::from("/h/saves/spacewar"));
        assert_eq!(p.packages_dir(), PathBuf::from("/h/packages"));
        assert_eq!(p.unpacked_dir(), PathBuf::from("/h/cache/unpacked"));
    }

    #[test]
    fn os_layout_matches_d012() {
        if cfg!(windows) {
            let appdata = Path::new(r"C:\Users\u\AppData\Roaming");
            let p = CouchPaths::from_base(appdata, appdata);
            assert_eq!(p.comfort_file(), appdata.join("couch_bonbon").join("config").join("comfort.toml"));
            assert_eq!(p.save_dir("x"), appdata.join("couch_bonbon").join("saves").join("x"));
        } else {
            let p = CouchPaths::from_base(Path::new("/home/u/.config"), Path::new("/home/u/.local/share"));
            assert_eq!(p.comfort_file(), PathBuf::from("/home/u/.config/couch_bonbon/comfort.toml"));
            assert_eq!(p.save_dir("x"), PathBuf::from("/home/u/.local/share/couch_bonbon/saves/x"));
            assert_eq!(p.packages_dir(), PathBuf::from("/home/u/.local/share/couch_bonbon/packages"));
        }
    }
}
