//! Launch protocol: how the launcher hands context to a game process (D-005).
//!
//! The launcher sets the `COUCH_LAUNCH` environment variable to a JSON-encoded
//! [`LaunchContext`]. A game started without it (e.g. from a terminal) runs standalone
//! and resolves paths itself via [`crate::CouchPaths::discover`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::ContractError;

pub const LAUNCH_ENV: &str = "COUCH_LAUNCH";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LaunchContext {
    /// Contract version of the launcher that started this game.
    pub contract_version: semver::Version,
    pub package_id: String,
    pub package_dir: PathBuf,
    /// `comfort.toml` the game must read (and write when the user changes settings).
    pub comfort_path: PathBuf,
    /// Directory the game must use for saves, logs and keymaps.
    pub save_dir: PathBuf,
    /// Monitor the launcher is on, so the game opens on the same TV.
    #[serde(default)]
    pub monitor: Option<String>,
    #[serde(default)]
    pub launcher_pid: Option<u32>,
}

impl LaunchContext {
    pub fn to_env_value(&self) -> String {
        serde_json::to_string(self).expect("LaunchContext always serialises")
    }

    pub fn from_env_value(s: &str) -> Result<Self, ContractError> {
        let ctx: Self = serde_json::from_str(s).map_err(|e| ContractError::InvalidLaunch(e.to_string()))?;
        // Same major (or same minor while 0.x) as this build of the contract.
        let ours = &crate::CONTRACT_VERSION;
        let theirs = &ctx.contract_version;
        let compatible =
            if ours.major == 0 { theirs.major == 0 && theirs.minor == ours.minor } else { theirs.major == ours.major };
        if !compatible {
            return Err(ContractError::Incompatible { required: ours.to_string(), provided: theirs.to_string() });
        }
        Ok(ctx)
    }

    /// Read from the process environment. `Ok(None)` when not launched by the launcher.
    pub fn from_env() -> Result<Option<Self>, ContractError> {
        match std::env::var(LAUNCH_ENV) {
            Ok(v) if !v.trim().is_empty() => Self::from_env_value(&v).map(Some),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LaunchContext {
        LaunchContext {
            contract_version: crate::CONTRACT_VERSION,
            package_id: "org.couchbonbon.test".into(),
            package_dir: "/pkgs/test".into(),
            comfort_path: "/cfg/comfort.toml".into(),
            save_dir: "/data/saves/test".into(),
            monitor: Some("HDMI-1".into()),
            launcher_pid: Some(42),
        }
    }

    #[test]
    fn roundtrip() {
        let c = ctx();
        assert_eq!(LaunchContext::from_env_value(&c.to_env_value()).unwrap(), c);
    }

    #[test]
    fn rejects_incompatible_version() {
        let mut c = ctx();
        c.contract_version = semver::Version::new(0, 9, 0);
        assert!(LaunchContext::from_env_value(&c.to_env_value()).is_err());
    }

    #[test]
    fn rejects_garbage() {
        assert!(LaunchContext::from_env_value("{nope").is_err());
    }
}
