//! Launcher state kept between runs: `launcher.toml` in the config folder (no Bevy).

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const STATE_FILE: &str = "launcher.toml";
pub const RECENT_MAX: usize = 5;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct LauncherState {
    /// Most recent first.
    pub recent: Vec<RecentGame>,
    /// Package id that had focus last time.
    pub last_focused: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecentGame {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub played_at: u64,
}

impl LauncherState {
    /// Load, never failing: missing or unreadable files give the defaults.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(format!("could not read {}: {e}", path.display()))),
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(s) => (s, None),
                Err(e) => {
                    (Self::default(), Some(format!("{} is invalid ({}); starting fresh", path.display(), e.message())))
                }
            },
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), couch_contract::ContractError> {
        let text = toml::to_string_pretty(self).expect("launcher state always serialises");
        couch_contract::comfort::atomic_write(path, text.as_bytes())
    }

    /// Record that a game was started.
    pub fn played(&mut self, id: &str, now: u64) {
        self.recent.retain(|r| r.id != id);
        self.recent.insert(0, RecentGame { id: id.to_string(), played_at: now });
        self.recent.truncate(RECENT_MAX);
        self.last_focused = Some(id.to_string());
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_list_orders_dedups_and_caps() {
        let mut s = LauncherState::default();
        for (i, id) in ["a", "b", "c", "d", "e", "f"].iter().enumerate() {
            s.played(id, i as u64);
        }
        s.played("c", 100);
        let ids: Vec<&str> = s.recent.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["c", "f", "e", "d", "b"]);
        assert_eq!(s.last_focused.as_deref(), Some("c"));
    }

    #[test]
    fn round_trip_and_corrupt_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(STATE_FILE);
        assert_eq!(LauncherState::load(&path), (LauncherState::default(), None));
        let mut s = LauncherState::default();
        s.played("org.x.y", 42);
        s.save(&path).unwrap();
        assert_eq!(LauncherState::load(&path).0, s);
        std::fs::write(&path, "recent = 5 [[").unwrap();
        let (loaded, warning) = LauncherState::load(&path);
        assert_eq!(loaded, LauncherState::default());
        assert!(warning.is_some());
        // Unknown keys from a newer launcher are tolerated.
        std::fs::write(&path, "future = 1\nlast_focused = \"q\"\n").unwrap();
        assert_eq!(LauncherState::load(&path).0.last_focused.as_deref(), Some("q"));
    }
}
