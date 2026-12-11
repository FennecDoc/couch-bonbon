//! The contract between the Couch Bonbon launcher and game packages.
//!
//! This crate deliberately has **no Bevy dependency** (see `docs/DECISIONS.md`, D-005):
//! games statically link their own Bevy, and compatibility between a launcher and a
//! game is decided solely by [`CONTRACT_VERSION`] against a manifest's
//! `runtime_version_req`.

pub mod comfort;
pub mod error;
pub mod graphics;
pub mod launch;
pub mod manifest;
pub mod paths;

pub use comfort::{
    ComfortFlags, ComfortSettings, DisplaySettings, GlyphStyle, InputSettings, PresentModePref, ResponseCurve,
};
pub use error::ContractError;
pub use graphics::{Detected, FrameCap, GraphicsSettings, QualityPref, QualityTier, SteppedDown};
pub use launch::{CLOSED_BY_PLAYER_EXIT, LAUNCH_REFUSED_EXIT, LaunchContext};
pub use manifest::{Manifest, Mismatch, Package, find_package_root, mismatch};
pub use paths::CouchPaths;

/// Version of this contract. Bump the minor version (while 0.x) on any breaking change
/// to the manifest schema, comfort schema, paths or launch protocol.
///
/// - 0.1.1: exit code 79, "closed by the player" ([`CLOSED_BY_PLAYER_EXIT`]); comfort
///   `[input] lifeline`. Additions only: 0.1.0 and 0.1.1 accept each other.
/// - 0.1.2: comfort `[input] keyboard` (keyboard backup in release builds, D-031). Additions
///   only: every 0.1.x accepts every other.
/// - 0.1.3: comfort `[graphics]` (quality tier, frame cap, per-hardware detection and
///   step-down, D-034). Additions only: every 0.1.x accepts every other.
pub const CONTRACT_VERSION: semver::Version = semver::Version::new(0, 1, 3);

/// Folder name used under the platform config/data directories.
pub const APP_DIR_NAME: &str = "couch_bonbon";
