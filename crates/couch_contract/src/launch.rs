//! Launch protocol: how the launcher hands context to a game process (D-005).
//!
//! The launcher sets the `COUCH_LAUNCH` environment variable to a JSON-encoded
//! [`LaunchContext`]. A game started without it (e.g. from a terminal) runs standalone
//! and resolves paths itself via [`crate::CouchPaths::discover`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::ContractError;

pub const LAUNCH_ENV: &str = "COUCH_LAUNCH";

/// Exit code of a game that refuses a launch context it can't accept (sysexits EX_CONFIG).
pub const LAUNCH_REFUSED_EXIT: i32 = 78;

/// Exit code of a game the player closed from the controller because it had stopped
/// responding (hold Select + Pause, D-028). Added in contract 0.1.1.
pub const CLOSED_BY_PLAYER_EXIT: i32 = 79;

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
        Self::from_env_value_for(s, &crate::CONTRACT_VERSION)
    }

    /// As [`Self::from_env_value`], checked against `ours` instead of this build's contract.
    pub fn from_env_value_for(s: &str, ours: &semver::Version) -> Result<Self, ContractError> {
        let ctx: Self = serde_json::from_str(s).map_err(|e| ContractError::InvalidLaunch(e.to_string()))?;
        // Same major (or same minor while 0.x) as this build of the contract.
        let theirs = &ctx.contract_version;
        let compatible =
            if ours.major == 0 { theirs.major == 0 && theirs.minor == ours.minor } else { theirs.major == ours.major };
        if !compatible {
            return Err(ContractError::LaunchMismatch { launcher: theirs.to_string(), game: ours.to_string() });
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
    fn every_0_1_x_contract_accepts_every_other() {
        let versions: Vec<_> = (0..=2).map(|p| semver::Version::new(0, 1, p)).collect();
        for launcher in &versions {
            for game in &versions {
                let mut c = ctx();
                c.contract_version = launcher.clone();
                assert!(LaunchContext::from_env_value_for(&c.to_env_value(), game).is_ok(), "{launcher} -> {game}");
            }
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(LaunchContext::from_env_value("{nope").is_err());
    }

    #[test]
    fn a_game_built_for_another_contract_refuses() {
        let c = ctx();
        let newer_game = semver::Version::new(0, 2, 0);
        let err = LaunchContext::from_env_value_for(&c.to_env_value(), &newer_game).unwrap_err().to_string();
        assert_eq!(
            err,
            format!("the launcher uses contract {}, but this game was built for contract 0.2.0", c.contract_version)
        );
        let same_minor = semver::Version::new(0, 1, 9);
        assert!(LaunchContext::from_env_value_for(&c.to_env_value(), &same_minor).is_ok());
    }
}
