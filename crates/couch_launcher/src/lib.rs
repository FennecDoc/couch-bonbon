//! Couch Bonbon launcher: finds game packages, shows them in a 10-foot library and starts
//! them as separate processes (SPEC §3.3, Phase 3).
//!
//! The process-level parts ([`registry`], [`supervisor`], [`state`]) have no Bevy
//! dependency and are tested on their own; [`app`] is the Bevy front end.

pub mod app;
pub mod browse;
pub mod checks;
pub mod crash;
pub mod filetype;
pub mod handoff;
pub mod install;
pub mod registry;
pub mod state;
pub mod supervisor;
pub mod unpack;
