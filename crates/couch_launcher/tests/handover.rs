//! Headless handover test: the launcher starts a real child process, switches input off
//! while it runs, and on exit re-reads comfort settings, reports the failure and switches
//! input back on (after a clean frame).

use std::{path::Path, time::Duration};

use bevy::{input::InputPlugin, prelude::*, window::WindowFocused};
use couch_core::{
    Comfort, CouchSession, InputSuspension, ReloadComfort,
    couch_contract::{ComfortSettings, CouchPaths},
    display::DisplayInfo,
    input::CouchInputPlugin,
    perf::PerfPaused,
};
use couch_launcher::{
    app::{
        LauncherData, Library,
        handover::{GameEnded, HandoverPlugin, Running, StartGame},
    },
    registry::ScanRoots,
    state::LauncherState,
};

#[derive(Resource, Default)]
struct Seen {
    ended: Vec<GameEnded>,
    reloads: usize,
}

fn collect(mut ended: MessageReader<GameEnded>, mut reloads: MessageReader<ReloadComfort>, mut seen: ResMut<Seen>) {
    seen.ended.extend(ended.read().cloned());
    seen.reloads += reloads.read().count();
}

fn make_package(games: &Path) {
    let dir = games.join("crashy");
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(
        dir.join("manifest.toml"),
        r#"[package]
id = "org.test.crashy"
version = "1.0.0"
name = "Crashy"
runtime_version_req = "^0.1"
[entrypoint]
windows = "bin/game.cmd"
linux = "bin/game"
[capabilities]
players = { min = 1, max = 1 }
save_namespace = "crashy"
"#,
    )
    .unwrap();
    if cfg!(windows) {
        std::fs::write(dir.join("bin/game.cmd"), "@exit /b 3\r\n").unwrap();
    } else {
        let exe = dir.join("bin/game");
        std::fs::write(&exe, "#!/bin/sh\nsleep 0.3\nexit 3\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[test]
fn launch_wait_and_return() {
    let tmp = tempfile::tempdir().unwrap();
    let games = tmp.path().join("games");
    make_package(&games);
    let paths = CouchPaths::portable(&tmp.path().join("home"));
    let comfort_path = paths.comfort_file();

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, CouchInputPlugin, HandoverPlugin))
        .add_message::<WindowFocused>()
        .add_message::<ReloadComfort>()
        .init_resource::<PerfPaused>()
        .init_resource::<DisplayInfo>()
        .init_resource::<Seen>()
        .insert_resource(Comfort { settings: ComfortSettings::default() })
        .insert_resource(CouchSession {
            launch: None,
            comfort_path: comfort_path.clone(),
            save_dir: paths.save_dir("launcher"),
            save_namespace: "launcher".into(),
            logs_dir: paths.save_dir("launcher").join("logs"),
            windowed: true,
            warnings: Vec::new(),
        })
        .insert_resource(Library::scan(ScanRoots { bundled: Some(games), user: None, unpacked: None }))
        .insert_resource(LauncherData {
            state_path: paths.config_dir.join("launcher.toml"),
            paths,
            state: LauncherState::default(),
        })
        .add_systems(Last, collect);
    app.update();
    assert!(app.world().resource::<Library>().entries[0].is_ready());

    app.world_mut().write_message(StartGame(0));
    app.update();
    assert!(app.world().resource::<Running>().0.is_some(), "game started");
    assert!(app.world().resource::<InputSuspension>().is_suspended());
    assert!(app.world().resource::<PerfPaused>().0);
    assert!(comfort_path.is_file(), "comfort settings flushed before launch");
    assert_eq!(app.world().resource::<LauncherData>().state.recent[0].id, "org.test.crashy");

    for _ in 0..400 {
        app.update();
        if app.world().resource::<Running>().0.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(app.world().resource::<Running>().0.is_none(), "game ended");
    app.update();
    let seen = app.world().resource::<Seen>();
    assert_eq!(seen.reloads, 1, "comfort.toml re-read on return");
    match &seen.ended[..] {
        [GameEnded::Finished { id, exit, log, .. }] => {
            assert_eq!(id, "org.test.crashy");
            assert_eq!(exit.code, Some(3));
            assert!(log.ends_with("org.test.crashy-last.log"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(!app.world().resource::<PerfPaused>().0);
    // Nothing held: input is live again after one clean frame.
    app.update();
    assert!(!app.world().resource::<InputSuspension>().is_suspended());
}

#[test]
fn not_ready_games_are_reported_not_started() {
    let tmp = tempfile::tempdir().unwrap();
    let games = tmp.path().join("games");
    make_package(&games);
    std::fs::remove_dir_all(games.join("crashy/bin")).unwrap();
    let paths = CouchPaths::portable(&tmp.path().join("home"));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, CouchInputPlugin, HandoverPlugin))
        .add_message::<WindowFocused>()
        .add_message::<ReloadComfort>()
        .init_resource::<PerfPaused>()
        .init_resource::<DisplayInfo>()
        .init_resource::<Seen>()
        .insert_resource(Comfort { settings: ComfortSettings::default() })
        .insert_resource(CouchSession {
            launch: None,
            comfort_path: paths.comfort_file(),
            save_dir: paths.save_dir("launcher"),
            save_namespace: "launcher".into(),
            logs_dir: paths.save_dir("launcher").join("logs"),
            windowed: true,
            warnings: Vec::new(),
        })
        .insert_resource(Library::scan(ScanRoots { bundled: Some(games), user: None, unpacked: None }))
        .insert_resource(LauncherData {
            state_path: paths.config_dir.join("launcher.toml"),
            paths,
            state: LauncherState::default(),
        })
        .add_systems(Last, collect);
    app.update();
    app.world_mut().write_message(StartGame(0));
    app.update();
    assert!(app.world().resource::<Running>().0.is_none());
    assert!(!app.world().resource::<InputSuspension>().is_suspended());
    assert!(matches!(
        &app.world().resource::<Seen>().ended[..],
        [GameEnded::FailedToStart { reason, .. }] if reason.contains("missing")
    ));
}
