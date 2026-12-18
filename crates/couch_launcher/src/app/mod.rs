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

pub mod add_games;
pub mod art;
pub mod calm;
pub mod controller_hint;
pub mod handover;
pub mod library;

/// The games found on disk.
#[derive(Resource, Debug)]
pub struct Library {
    pub entries: Vec<GameEntry>,
    pub roots: ScanRoots,
    /// A `.couch` file is waiting to be unpacked (possibly hidden behind a working copy).
    pub pending_archives: bool,
}

impl Library {
    pub fn scan(roots: ScanRoots) -> Self {
        let (entries, pending_archives) = registry::scan_with_pending(&roots);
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
        Self { entries, roots, pending_archives }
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

    pub fn forget(&mut self, id: &str) {
        self.state.forget(id);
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
    let mut app = couch_app(CouchAppConfig::new("Couch Bonbon", checks::LAUNCHER_NAMESPACE).with_low_power_gpu());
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
        let roots = ScanRoots::discover(exe.as_deref(), Some(paths.packages_dir()), Some(paths.unpacked_dir()));
        crate::install::clean_leftovers(&paths.packages_dir());
        let state_path = paths.config_dir.join(state::STATE_FILE);
        let (state, warning) = LauncherState::load(&state_path);
        if let Some(w) = warning {
            warn!("{w}");
        }
        app.insert_resource(MenuConfig::launcher())
            .insert_resource(couch_core::graphics::LauncherGraphics)
            .insert_resource(Library::scan(roots))
            .insert_resource(LauncherData { paths, state, state_path })
            .add_plugins((
                art::ArtPlugin,
                handover::HandoverPlugin,
                library::LibraryPlugin,
                controller_hint::ControllerHintPlugin,
                calm::CalmPlugin,
                add_games::AddGamesPlugin,
            ))
            .add_systems(Startup, |mut commands: Commands| {
                // Flat UI gains nothing from multisampling (Phase 7: less GPU work).
                commands.spawn((Camera2d, Msaa::Off, couch_core::graphics::KeepMsaa));
            })
            .init_resource::<UnpackWorker>()
            .add_systems(Update, (update_system_lines, unpack_in_background));
    }
}

/// The background thread that unpacks new or changed `.couch` files.
#[derive(Resource, Default)]
pub(crate) struct UnpackWorker(Option<std::sync::Mutex<std::sync::mpsc::Receiver<usize>>>);

impl UnpackWorker {
    /// Unpacking now: the index must not be changed by anything else (installs, removals).
    pub(crate) fn busy(&self) -> bool {
        self.0.is_some()
    }
}

/// Start the worker when the library shows games that are "getting ready" (and no game is
/// running, so it never competes with one); rescan when it's done.
fn unpack_in_background(
    mut worker: ResMut<UnpackWorker>,
    mut library: ResMut<Library>,
    running: Res<handover::Running>,
    add: Res<add_games::AddGames>,
    proxy: Option<Res<bevy::winit::EventLoopProxyWrapper>>,
) {
    if let Some(rx) = &worker.0 {
        let result = rx.lock().map_or(Err(std::sync::mpsc::TryRecvError::Disconnected), |rx| rx.try_recv());
        match result {
            Ok(n) => {
                info!("unpacked {n} game file(s); looking for games again");
                worker.0 = None;
                let roots = library.roots.clone();
                *library = Library::scan(roots);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                warn!("the unpack worker stopped unexpectedly");
                worker.0 = None;
            }
        }
        return;
    }
    // Never while an install is copying or changing the index (Phase 8).
    if running.0.is_some() || add.copying() || !library.pending_archives {
        return;
    }
    let Some(unpacked) = library.roots.unpacked.clone() else { return };
    let roots = library.roots.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let wake = proxy.map(|p| (**p).clone());
    let spawned = std::thread::Builder::new().name("unpack".into()).spawn(move || {
        // Debug builds only: hold the "Getting ready…" state long enough to see it.
        #[cfg(debug_assertions)]
        if let Some(secs) = std::env::var("COUCH_UNPACK_DELAY_SECS").ok().and_then(|v| v.parse::<f32>().ok()) {
            std::thread::sleep(std::time::Duration::from_secs_f32(secs.clamp(0.0, 60.0)));
        }
        let n = crate::unpack::process(&roots, &unpacked, &couch_archive::Limits::default());
        let _ = tx.send(n);
        if let Some(p) = wake {
            let _ = p.send_event(bevy::winit::WinitUserEvent::WakeUp);
        }
    });
    match spawned {
        Ok(_) => {
            info!("unpacking new game files in the background");
            worker.0 = Some(std::sync::Mutex::new(rx));
        }
        Err(e) => warn!("could not start the unpack worker: {e}"),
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
