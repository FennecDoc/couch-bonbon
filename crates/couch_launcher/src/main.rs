//! Couch Bonbon launcher. See `couch_launcher::app`.
// Release builds have no console window (D-021): it could take focus when a game exits.
// Logs go to the session log, panics to logs/panic.log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> bevy::app::AppExit {
    couch_launcher::app::run()
}
