//! Window-less checks for CI and new machines (no Bevy, no GPU).
//!
//! - `--self-check`: scan the game folders and report each package.
//! - `--check-launch`: start every ready game through the real supervisor with
//!   `--self-check` and the launch contract, as the launcher would, and check that each
//!   one accepted the contract. Also starts a missing program and expects a clean error,
//!   and runs Comfort Lab's crash test, expecting its panic message for the notice, and
//!   its freeze test with a simulated controller hold, expecting "closed by the player".
//!
//! Every game started here has a time limit: one that overruns is ended and the check
//! fails, so a broken game fails CI instead of hanging it.

use std::time::Duration;

use couch_contract::{CONTRACT_VERSION, CouchPaths};

use crate::registry::{self, ScanRoots, Status};
use crate::{crash, supervisor};

/// Namespace the launcher uses for its own saves and logs.
pub const LAUNCHER_NAMESPACE: &str = "launcher";

struct Report {
    ok: bool,
}

impl Report {
    fn check(&mut self, pass: bool, msg: impl AsRef<str>) {
        self.ok &= pass;
        println!("[{}] {}", if pass { " OK " } else { "FAIL" }, msg.as_ref());
    }
}

fn setup(r: &mut Report) -> Option<(CouchPaths, ScanRoots)> {
    println!("Couch Bonbon launcher check (contract {CONTRACT_VERSION})");
    let paths = match CouchPaths::discover() {
        Ok(p) => p,
        Err(e) => {
            r.check(false, format!("data folders: {e}"));
            return None;
        }
    };
    let exe = std::env::current_exe().ok();
    let roots = ScanRoots::discover(exe.as_deref(), Some(paths.packages_dir()), Some(paths.unpacked_dir()));
    for root in roots.describe() {
        println!("       looking in {root}");
    }
    Some((paths, roots))
}

/// `--self-check`. Returns the process exit code.
pub fn self_check() -> i32 {
    let mut r = Report { ok: true };
    let Some((_, roots)) = setup(&mut r) else { return 1 };
    let games = registry::scan(&roots);
    r.check(!games.is_empty(), format!("{} game(s) found", games.len()));
    for g in &games {
        for w in &g.warnings {
            println!("       warning: {w}");
        }
        r.check(g.is_ready(), format!("{} ({}) at {}: {}", g.title, g.id, g.dir.display(), describe(&g.status)));
    }
    finish(r)
}

/// `--check-launch`. Returns the process exit code.
pub fn check_launch() -> i32 {
    let mut r = Report { ok: true };
    let Some((paths, roots)) = setup(&mut r) else { return 1 };
    let logs = paths.save_dir(LAUNCHER_NAMESPACE).join("logs");
    let comfort = paths.comfort_file();
    let games: Vec<_> = registry::scan(&roots).into_iter().filter(|g| g.is_ready()).collect();
    r.check(!games.is_empty(), format!("{} ready game(s) to launch", games.len()));

    for g in &games {
        let Some(package) = &g.package else { continue };
        let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs) else {
            r.check(false, format!("{}: no entrypoint", g.id));
            continue;
        };
        spec.args.push("--self-check".into());
        let result = supervisor::launch(&spec, || {}).and_then(|game| {
            game.wait_or_kill(LIMIT).map_err(|_| "did not finish within 3 minutes (ended)".to_string())
        });
        match result {
            Err(e) => r.check(false, format!("{}: {e}", g.id)),
            Ok(exit) => {
                let log = std::fs::read_to_string(&spec.log_path).unwrap_or_default();
                for line in log.lines().filter(|l| l.starts_with('[')) {
                    println!("       | {line}");
                }
                r.check(exit.success, format!("{}: game process ended with {}", g.id, exit.detail));
                r.check(
                    log.contains("self-check passed"),
                    format!("{}: game self-check output captured in {}", g.id, spec.log_path.display()),
                );
                r.check(
                    log.lines().any(|l| l.starts_with("[ OK ] started by the launcher")),
                    format!("{}: game accepted the launch contract", g.id),
                );
            }
        }
    }

    // A program that doesn't exist must give a clear error, not a hang or a crash.
    if let Some(package) = games.first().and_then(|g| g.package.as_ref())
        && let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs)
    {
        spec.exe = spec.working_dir.join("bin").join("does-not-exist");
        let err = supervisor::launch(&spec, || {}).err();
        r.check(err.is_some(), format!("missing program reported: {}", err.unwrap_or_else(|| "NOT REPORTED".into())));
    }

    // A game that fails must come back as a failure: run one with an invalid launch contract.
    if let Some(package) = games.first().and_then(|g| g.package.as_ref())
        && let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs)
    {
        spec.args.push("--self-check".into());
        spec.context.package_id = "org.couchbonbon.wrong_package".into();
        spec.log_path = spec.log_path.with_file_name("failing-child-last.log");
        let exit = supervisor::launch(&spec, || {}).ok().and_then(|g| g.wait_or_kill(LIMIT).ok());
        r.check(
            exit.as_ref().is_some_and(|e| !e.success),
            format!(
                "failing game reported as failed ({})",
                exit.map(|e| e.detail).unwrap_or_else(|| "no exit status".into())
            ),
        );
    }
    // A game handed a launch contract it wasn't built for must refuse with its own exit
    // code and say why, and the launcher must show that as "refused to start".
    if let Some(package) = games.first().and_then(|g| g.package.as_ref())
        && let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs)
    {
        spec.args.push("--self-check".into());
        spec.context.contract_version = semver::Version::new(0, 99, 0);
        spec.log_path = spec.log_path.with_file_name("refused-launch-last.log");
        let exit = supervisor::launch(&spec, || {}).ok().and_then(|g| g.wait_or_kill(LIMIT).ok());
        let log = std::fs::read_to_string(&spec.log_path).unwrap_or_default();
        match exit {
            Some(exit) => {
                let what = crash::what_happened(&exit, &log);
                println!("       | notice would say: {what}");
                r.check(
                    exit.code == Some(couch_contract::LAUNCH_REFUSED_EXIT) && what.starts_with("It refused to start"),
                    format!("incompatible launch contract refused ({})", exit.detail),
                );
            }
            None => r.check(false, "incompatible launch contract: the game did not finish"),
        }
    }
    // A game that panics must come back with its panic message for the recovery notice:
    // Comfort Lab's crash test, through the real supervisor (no window: it panics at once).
    if let Some(package) = games.iter().find(|g| g.id == CRASH_TEST_GAME).and_then(|g| g.package.as_ref())
        && let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs)
    {
        spec.args.extend(["--self-check".into(), "--crash-test".into()]);
        spec.log_path = spec.log_path.with_file_name("crash-test-last.log");
        let exit = supervisor::launch(&spec, || {}).ok().and_then(|g| g.wait_or_kill(LIMIT).ok());
        let log = std::fs::read_to_string(&spec.log_path).unwrap_or_default();
        match exit {
            Some(exit) => {
                let what = crash::what_happened(&exit, &log);
                println!("       | notice would say: {what}");
                r.check(
                    !exit.success && what.contains("Crash test"),
                    format!("crash test: the panic ({}) reached the recovery notice", exit.detail),
                );
            }
            None => r.check(false, "crash test: the game did not finish"),
        }
    }
    // A frozen game must close when the player holds Select + Pause (D-028): Comfort Lab's
    // freeze test with a simulated hold. It must end on its own well within the limit.
    if let Some(package) = games.iter().find(|g| g.id == CRASH_TEST_GAME).and_then(|g| g.package.as_ref())
        && let Some(mut spec) = supervisor::spec_for(package, &paths, &comfort, None, &logs)
    {
        spec.args.extend(["--self-check".into(), "--freeze-test=hold".into()]);
        spec.log_path = spec.log_path.with_file_name("freeze-test-last.log");
        match supervisor::launch(&spec, || {}) {
            Err(e) => r.check(false, format!("freeze test: {e}")),
            Ok(game) => match game.wait_or_kill(FREEZE_LIMIT) {
                Ok(exit) => {
                    let log = std::fs::read_to_string(&spec.log_path).unwrap_or_default();
                    let title = crash::notice_title("Comfort Lab", &exit);
                    println!("       | notice would say: {title}. {}", crash::what_happened(&exit, &log));
                    r.check(
                        crash::closed_by_player(&exit) && log.contains("couch: closed by the player"),
                        format!(
                            "freeze test: closed by the controller hold ({}, after {:.1} s)",
                            exit.detail,
                            exit.ran_for.as_secs_f32()
                        ),
                    );
                }
                Err(exit) => r.check(
                    false,
                    format!("freeze test did not close within {} s ({})", FREEZE_LIMIT.as_secs(), exit.detail),
                ),
            },
        }
    }
    finish(r)
}

/// Time limit for each game started by the check.
const LIMIT: Duration = Duration::from_secs(180);
/// The freeze test closes after about 4 s (1 s until the simulated hold, then 3 s of hold).
const FREEZE_LIMIT: Duration = Duration::from_secs(30);

/// The test game that can crash on purpose (`--crash-test`).
pub const CRASH_TEST_GAME: &str = "org.couchbonbon.comfort_lab";

fn describe(status: &Status) -> String {
    match status {
        Status::Ready => "ready".into(),
        Status::Incompatible { needs, .. } => format!("incompatible (needs runtime {needs})"),
        Status::Broken { reason } => format!("broken ({reason})"),
        Status::Unpacking => "not unpacked yet".into(),
    }
}

fn finish(r: Report) -> i32 {
    println!("{}", if r.ok { "launcher check passed" } else { "launcher check FAILED" });
    if r.ok { 0 } else { 1 }
}
