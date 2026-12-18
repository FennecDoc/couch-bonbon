//! Headless launcher worlds for the screens' state tests (no window, no drawing).

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use couch_contract::CouchPaths;
use couch_core::prelude::CouchPaused;

use super::{LauncherData, Library, UnpackWorker, add_games, art::ArtCache, handover::Running, library::Selected};
use crate::registry::ScanRoots;
use crate::state::LauncherState;

/// A launcher world with its data under `home`, and no bundled games.
pub fn app(home: &Path) -> App {
    let paths = CouchPaths::portable(&home.join("couch"));
    let roots = ScanRoots { bundled: None, user: Some(paths.packages_dir()), unpacked: Some(paths.unpacked_dir()) };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<add_games::OpenAddGames>()
        .init_resource::<add_games::AddGames>()
        .init_resource::<UnpackWorker>()
        .init_resource::<Running>()
        .init_resource::<CouchPaused>()
        .init_resource::<Selected>()
        .init_resource::<ArtCache>()
        .insert_resource(Library::scan(roots))
        .insert_resource(LauncherData {
            state_path: paths.config_dir.join("launcher.toml"),
            paths,
            state: LauncherState::default(),
        });
    app
}

/// A small valid `.couch` file at `out`.
pub fn couch_file(out: &Path, id: &str, version: &str, name: &str) -> PathBuf {
    let src = out.with_extension(format!("src-{version}"));
    std::fs::create_dir_all(src.join("bin")).unwrap();
    std::fs::write(
        src.join("manifest.toml"),
        format!(
            r#"[package]
id = "{id}"
version = "{version}"
name = "{name}"
synopsis = "A test game."
runtime_version_req = "^0.1"

[entrypoint]
windows = "bin/game.exe"
linux = "bin/game"

[capabilities]
players = {{ min = 1, max = 1 }}
save_namespace = "test"
"#
        ),
    )
    .unwrap();
    std::fs::write(src.join("bin/game.exe"), "MZ").unwrap();
    std::fs::write(src.join("bin/game"), "ELF").unwrap();
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    couch_archive::pack_dir(&src, out).unwrap();
    std::fs::remove_dir_all(&src).unwrap();
    out.to_path_buf()
}

/// Update until `done` holds (background threads reply in between), or panic.
pub fn update_until(app: &mut App, what: &str, done: impl Fn(&World) -> bool) {
    for _ in 0..500 {
        app.update();
        if done(app.world()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}
