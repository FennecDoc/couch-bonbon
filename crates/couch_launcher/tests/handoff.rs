//! A second launcher started with `--install <file>` (a double-clicked `.couch` file) passes
//! the file to the running one and exits, without opening a window (Phase 8, E).

use std::process::Command;
use std::time::{Duration, Instant};

use couch_contract::CouchPaths;
use couch_launcher::handoff;

#[test]
fn a_second_launcher_hands_its_file_over_and_exits() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let paths = CouchPaths::portable(&home);
    // This test plays the running launcher.
    let _lock = handoff::claim(&paths.data_dir).unwrap().expect("lock free at first");

    let file = tmp.path().join("Downloads").join("A game.couch");
    let start = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_couch_launcher"))
        .arg("--install")
        .arg(&file)
        .env("COUCH_BONBON_HOME", &home)
        .output()
        .unwrap();
    assert!(out.status.success(), "second launcher failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(start.elapsed() < Duration::from_secs(30), "it exits instead of starting");
    assert_eq!(handoff::take(&paths.data_dir), [file]);

    // A plain second start just exits, leaving nothing behind.
    let out = Command::new(env!("CARGO_BIN_EXE_couch_launcher")).env("COUCH_BONBON_HOME", &home).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already running"));
    assert!(handoff::take(&paths.data_dir).is_empty());
}
