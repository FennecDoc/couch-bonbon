//! Window-less checks for CI and new machines (no Bevy, no GPU).
//!
//! - `--self-check`: scan the game folders and report each package.
//! - `--check-launch`: start every ready game through the real supervisor with
//!   `--self-check` and the launch contract, as the launcher would, and check that each
//!   one accepted the contract. Also starts a missing program and expects a clean error.

use std::time::Duration;

use couch_contract::{CONTRACT_VERSION, CouchPaths};

use crate::registry::{self, ScanRoots, Status};
use crate::supervisor;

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
    let roots = ScanRoots::discover(exe.as_deref(), Some(paths.packages_dir()));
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
            game.wait(Duration::from_secs(180)).ok_or_else(|| "did not finish within 3 minutes".to_string())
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
        let exit = supervisor::launch(&spec, || {}).ok().and_then(|g| g.wait(Duration::from_secs(180)));
        r.check(
            exit.as_ref().is_some_and(|e| !e.success),
            format!(
                "failing game reported as failed ({})",
                exit.map(|e| e.detail).unwrap_or_else(|| "no exit status".into())
            ),
        );
    }
    finish(r)
}

fn describe(status: &Status) -> String {
    match status {
        Status::Ready => "ready".into(),
        Status::Incompatible { needs } => format!("incompatible (needs runtime {needs})"),
        Status::Broken { reason } => format!("broken ({reason})"),
    }
}

fn finish(r: Report) -> i32 {
    println!("{}", if r.ok { "launcher check passed" } else { "launcher check FAILED" });
    if r.ok { 0 } else { 1 }
}
