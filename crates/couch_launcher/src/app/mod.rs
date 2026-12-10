//! The Bevy front end: library screen, settings, launching and returning.

use std::path::PathBuf;

use bevy::prelude::*;
use couch_contract::{CONTRACT_VERSION, CouchPaths};
use couch_core::{display::DisplayInfo, prelude::*};

use crate::{
    checks,
    registry::{self, GameEntry, ScanRoots},
    state::{self, LauncherState},
};

pub mod art;
pub mod handover;
pub mod library;

/// The games found on disk.
#[derive(Resource, Debug)]
pub struct Library {
    pub entries: Vec<GameEntry>,
    pub roots: ScanRoots,
}

impl Library {
    pub fn scan(roots: ScanRoots) -> Self {
        let entries = registry::scan(&roots);
        for e in &entries {
            for w in &e.warnings {
                warn!("{w}");
            }
            match e.status_text() {
                None => info!("game: {} ({}) at {}", e.title, e.id, e.dir.display()),
                Some(s) => warn!("game: {} ({}) at {}: {s}", e.title, e.id, e.dir.display()),
            }
        }
        if entries.is_empty() {
            warn!("no games found in {:?}", roots.describe());
        }
        Self { entries, roots }
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }
}

/// Launcher paths and the state kept between runs.
#[derive(Resource, Debug)]
pub struct LauncherData {
    pub paths: CouchPaths,
    pub state: LauncherState,
    pub state_path: PathBuf,
}

impl LauncherData {
    pub fn record_played(&mut self, id: &str) {
        self.state.played(id, state::now_secs());
        self.save();
    }

    pub fn save(&self) {
        if let Err(e) = self.state.save(&self.state_path) {
            warn!("could not save launcher state: {e}");
        }
    }
}

/// Entry point for the launcher binary.
pub fn run() -> AppExit {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-check") {
        std::process::exit(checks::self_check());
    }
    if args.iter().any(|a| a == "--check-launch") {
        std::process::exit(checks::check_launch());
    }
    let mut app = couch_app(CouchAppConfig::new("Couch Bonbon", checks::LAUNCHER_NAMESPACE));
    app.add_plugins(LauncherPlugin);
    app.run()
}

pub struct LauncherPlugin;

impl Plugin for LauncherPlugin {
    fn build(&self, app: &mut App) {
        let paths = CouchPaths::discover().unwrap_or_else(|e| {
            warn!("{e}; using ./couch_bonbon_data");
            CouchPaths::portable(&PathBuf::from("couch_bonbon_data"))
        });
        let exe = std::env::current_exe().ok();
        let roots = ScanRoots::discover(exe.as_deref(), Some(paths.packages_dir()));
        let state_path = paths.config_dir.join(state::STATE_FILE);
        let (state, warning) = LauncherState::load(&state_path);
        if let Some(w) = warning {
            warn!("{w}");
        }
        app.insert_resource(MenuConfig::launcher())
            .insert_resource(Library::scan(roots))
            .insert_resource(LauncherData { paths, state, state_path })
            .add_plugins((art::ArtPlugin, handover::HandoverPlugin, library::LibraryPlugin))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Camera2d);
            })
            .add_systems(Update, update_system_lines);
    }
}

/// The settings menu's read-only "System" panel.
fn update_system_lines(display: Res<DisplayInfo>, library: Res<Library>, mut config: ResMut<MenuConfig>) {
    if !display.is_changed() && !library.is_changed() {
        return;
    }
    let mut lines = Vec::new();
    let size = display.monitor_size;
    let screen = if size.x > 0 { format!("{}\u{00D7}{}", size.x, size.y) } else { "unknown".into() };
    let hz = display.refresh_hz.map(|h| format!(" @ {h:.0} Hz")).unwrap_or_default();
    lines.push(format!(
        "Display: {}{screen}{hz}",
        display.monitor_name.as_ref().map(|n| format!("{n}, ")).unwrap_or_default()
    ));
    lines.push(format!("Couch Bonbon {} \u{00B7} runtime {CONTRACT_VERSION}", env!("CARGO_PKG_VERSION")));
    lines.push(format!("Games: {}", library.entries.len()));
    for root in library.roots.describe() {
        lines.push(format!("Looks in: {root}"));
    }
    if config.system_lines != lines {
        config.system_lines = lines;
    }
}
