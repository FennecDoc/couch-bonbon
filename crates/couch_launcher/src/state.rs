//! Launcher state kept between runs: `launcher.toml` in the config folder (no Bevy).

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const STATE_FILE: &str = "launcher.toml";
pub const RECENT_MAX: usize = 5;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct LauncherState {
    /// Most recent first.
    pub recent: Vec<RecentGame>,
    /// Package id that had focus last time.
    pub last_focused: Option<String>,
    /// Folders games were installed from, most recent first (Phase 8, "Add games").
    pub recent_folders: Vec<std::path::PathBuf>,
    /// Double-clicking a `.couch` file opens it here (Windows; Phase 8). On by default.
    pub open_couch_files: bool,
}

impl Default for LauncherState {
    fn default() -> Self {
        Self { recent: Vec::new(), last_focused: None, recent_folders: Vec::new(), open_couch_files: true }
    }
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

impl LauncherState {
    /// Forget a removed game: it leaves "Recently played" and is no longer the focus to return to.
    pub fn forget(&mut self, id: &str) {
        self.recent.retain(|r| r.id != id);
        if self.last_focused.as_deref() == Some(id) {
            self.last_focused = None;
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_game_leaves_recently_played() {
        let mut s = LauncherState::default();
        s.played("a", 1);
        s.played("b", 2);
        s.forget("b");
        let ids: Vec<&str> = s.recent.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a"]);
        assert_eq!(s.last_focused, None);
        s.played("a", 3);
        s.forget("b");
        assert_eq!(s.last_focused.as_deref(), Some("a"));
    }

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

    #[test]
    fn recent_folders_round_trip_and_old_files_load() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(STATE_FILE);
        // A file from before Phase 8 has no recent_folders.
        std::fs::write(&path, "last_focused = \"q\"\n[[recent]]\nid = \"q\"\nplayed_at = 1\n").unwrap();
        let (old, warning) = LauncherState::load(&path);
        assert!(warning.is_none());
        assert!(old.recent_folders.is_empty());
        assert!(old.open_couch_files, "double-click is on unless turned off");
        assert_eq!(old.recent.len(), 1);
        let mut s = old;
        s.recent_folders.push(std::path::PathBuf::from("/media/usb/games"));
        s.save(&path).unwrap();
        assert_eq!(LauncherState::load(&path).0, s);
    }
}
