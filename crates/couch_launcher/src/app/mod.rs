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
#[cfg(test)]
pub(crate) mod testkit;
pub mod window_icon;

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
    // For the installer (Phase 9): set or remove the .couch file type, then exit.
    if args.iter().any(|a| a == "--register-filetype") {
        std::process::exit(register_filetype());
    }
    if args.iter().any(|a| a == "--unregister-filetype") {
        std::process::exit(unregister_filetype());
    }
    // One launcher at a time (Phase 8): a second one hands its file to the first and exits.
    let paths = launcher_paths();
    let install = crate::handoff::install_arg(&args);
    let lock = match crate::handoff::claim(&paths.data_dir) {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => match install {
            Some(file) => match crate::handoff::send(&paths.data_dir, &file) {
                Ok(_) => {
                    eprintln!("Couch Bonbon is already running; asked it to open {}", file.display());
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("Couch Bonbon is already running, but {} couldn't be passed to it: {e}", file.display());
                    std::process::exit(1);
                }
            },
            None => {
                eprintln!("Couch Bonbon is already running");
                std::process::exit(0);
            }
        },
        Err(e) => {
            eprintln!("could not take the launcher lock ({e}); carrying on");
            None
        }
    };
    // Requests left from an earlier run (sent while a game ran, then the launcher was quit)
    // are old news: only this start's own file is opened.
    if lock.is_some() {
        for stale in crate::handoff::take(&paths.data_dir) {
            eprintln!("dropping an old request to open {}", stale.display());
        }
    }
    if let Some(file) = &install
        && let Err(e) = crate::handoff::send(&paths.data_dir, file)
    {
        eprintln!("could not queue {}: {e}", file.display());
    }
    let mut app = couch_app(CouchAppConfig::new("Couch Bonbon", checks::LAUNCHER_NAMESPACE).with_low_power_gpu());
    app.insert_resource(Instance(lock));
    app.add_plugins(LauncherPlugin);
    app.run()
}

/// `--register-filetype`: apply the saved "Open .couch files" setting exactly as a normal
/// start does (on by default), without opening a window.
fn register_filetype() -> i32 {
    let paths = launcher_paths();
    let (state, warning) = LauncherState::load(&paths.config_dir.join(state::STATE_FILE));
    if let Some(w) = warning {
        eprintln!("{w}");
    }
    let exe = std::env::current_exe().ok();
    #[cfg(windows)]
    {
        let result = match (&exe, state.open_couch_files) {
            (Some(exe), true) => crate::filetype::register(crate::filetype::CLASSES, exe).map(|_| "registered"),
            (None, true) => return fail("could not find this program's own path"),
            (_, false) => crate::filetype::unregister(crate::filetype::CLASSES).map(|()| "off in Settings; removed"),
        };
        match result {
            Ok(what) => {
                println!(".couch file type: {what}");
                0
            }
            Err(e) => fail(&format!("could not update the .couch file type: {e}")),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, state);
        println!(".couch file type: only registered on Windows");
        0
    }
}

/// `--unregister-filetype`: remove the .couch file type if it opens files with this program.
fn unregister_filetype() -> i32 {
    #[cfg(windows)]
    {
        let Some(exe) = std::env::current_exe().ok() else {
            return fail("could not find this program's own path");
        };
        match crate::filetype::unregister_if_ours(crate::filetype::CLASSES, &exe) {
            Ok(true) => {
                println!(".couch file type: removed");
                0
            }
            Ok(false) => {
                println!(".couch file type: not ours, left alone");
                0
            }
            Err(e) => fail(&format!("could not remove the .couch file type: {e}")),
        }
    }
    #[cfg(not(windows))]
    {
        println!(".couch file type: only registered on Windows");
        0
    }
}

#[cfg(windows)]
fn fail(message: &str) -> i32 {
    eprintln!("{message}");
    1
}

fn launcher_paths() -> CouchPaths {
    CouchPaths::discover().unwrap_or_else(|e| {
        warn!("{e}; using ./couch_bonbon_data");
        CouchPaths::portable(&PathBuf::from("couch_bonbon_data"))
    })
}

/// The launcher lock, held until the launcher exits (`None` if it couldn't be taken).
#[derive(Resource)]
pub struct Instance(#[allow(dead_code)] Option<crate::handoff::InstanceLock>);

/// The Settings row for double-clicking `.couch` files.
pub const OPEN_COUCH_FILES: &str = "open_couch_files";

pub struct LauncherPlugin;

impl Plugin for LauncherPlugin {
    fn build(&self, app: &mut App) {
        let paths = launcher_paths();
        let exe = std::env::current_exe().ok();
        let roots = ScanRoots::discover(exe.as_deref(), Some(paths.packages_dir()), Some(paths.unpacked_dir()));
        crate::install::clean_leftovers(&paths.packages_dir());
        let state_path = paths.config_dir.join(state::STATE_FILE);
        let (state, warning) = LauncherState::load(&state_path);
        if let Some(w) = warning {
            warn!("{w}");
        }
        let mut menu = MenuConfig::launcher();
        if crate::filetype::OFFERED {
            menu.app_toggles.push(AppToggle {
                id: OPEN_COUCH_FILES,
                label: "Open .couch files with Couch Bonbon".into(),
                on: state.open_couch_files,
            });
        }
        crate::filetype::sync(state.open_couch_files, exe.as_deref());
        app.insert_resource(menu)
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
                window_icon::WindowIconPlugin,
            ))
            .add_systems(Startup, |mut commands: Commands| {
                // Flat UI gains nothing from multisampling (Phase 7: less GPU work).
                commands.spawn((Camera2d, Msaa::Off, couch_core::graphics::KeepMsaa));
            })
            .init_resource::<UnpackWorker>()
            .init_resource::<InboxTimer>()
            .add_systems(Update, (update_system_lines, unpack_in_background, poll_inbox, on_app_toggle));
    }
}

/// How often the inbox is looked at (a double-clicked file passed on by a second launcher).
#[derive(Resource)]
struct InboxTimer(Timer);

impl Default for InboxTimer {
    fn default() -> Self {
        Self(Timer::from_seconds(0.5, TimerMode::Repeating))
    }
}

/// Open the newest waiting file's install confirmation. Waits while a game runs, a copy is
/// under way or Settings is open; brings the window forward (best effort).
fn poll_inbox(
    time: Res<Time>,
    mut timer: ResMut<InboxTimer>,
    running: Res<handover::Running>,
    paused: Res<CouchPaused>,
    add: Res<add_games::AddGames>,
    data: Res<LauncherData>,
    mut open: MessageWriter<add_games::OpenAddGames>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if !timer.0.tick(time.delta()).just_finished() || running.0.is_some() || paused.0 || !add.can_open() {
        return;
    }
    let Some(file) = crate::handoff::take(&data.paths.data_dir).pop() else { return };
    info!("asked to open {}", file.display());
    open.write(add_games::OpenAddGames { file: Some(file), folder: None });
    for mut w in &mut windows {
        w.set_minimized(false);
        w.focused = true;
    }
}

fn on_app_toggle(mut changed: MessageReader<AppToggleChanged>, mut data: ResMut<LauncherData>) {
    for c in changed.read() {
        if c.id == OPEN_COUCH_FILES {
            data.state.open_couch_files = c.on;
            data.save();
            crate::filetype::sync(c.on, std::env::current_exe().ok().as_deref());
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    #[derive(Resource, Default)]
    struct Opened(Vec<add_games::OpenAddGames>);

    fn collect(mut r: MessageReader<add_games::OpenAddGames>, mut out: ResMut<Opened>) {
        out.0.extend(r.read().cloned());
    }

    #[test]
    fn a_handed_over_file_opens_once_settings_is_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = testkit::app(tmp.path());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(300)))
            .init_resource::<InboxTimer>()
            .init_resource::<Opened>()
            .add_systems(Update, (poll_inbox, collect).chain());
        let data_dir = app.world().resource::<LauncherData>().paths.data_dir.clone();
        let file = tmp.path().join("Downloads").join("game.couch");
        crate::handoff::send(&data_dir, &file).unwrap();

        app.world_mut().resource_mut::<CouchPaused>().0 = true;
        for _ in 0..6 {
            app.update();
        }
        assert!(app.world().resource::<Opened>().0.is_empty(), "waits while Settings is open");
        app.world_mut().resource_mut::<CouchPaused>().0 = false;
        for _ in 0..6 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<Opened>().0,
            [add_games::OpenAddGames { file: Some(file), folder: None }],
            "opened once, as a confirmation only"
        );
        assert!(crate::handoff::take(&data_dir).is_empty());
    }
}
