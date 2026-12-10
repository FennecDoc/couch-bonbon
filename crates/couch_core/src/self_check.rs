//! `--self-check`: verify a packaged game without opening a window or touching the GPU.
//!
//! Used by CI on Windows (where nothing can render) and useful on a new machine:
//! it checks the package, its assets, the comfort file and the save directory, prints a
//! report and exits with 0 (all good) or 1.

use std::fmt::Write as _;

use couch_contract::{CONTRACT_VERSION, ComfortSettings};

use crate::CouchAppConfig;
use crate::saves::{Loaded, SaveStore};
use crate::settings::Boot;

const PROBE: &str = "self_check_probe.json";

/// Run the checks, print the report to stdout and return the process exit code.
pub fn run(config: &CouchAppConfig, boot: &Boot) -> i32 {
    let (report, ok) = check(config, boot);
    print!("{report}");
    if ok { 0 } else { 1 }
}

#[derive(Default)]
struct Report {
    out: String,
    ok: bool,
}

impl Report {
    fn check(&mut self, pass: bool, msg: String) {
        self.ok &= pass;
        let _ = writeln!(self.out, "[{}] {msg}", if pass { " OK " } else { "FAIL" });
    }
    fn note(&mut self, msg: String) {
        let _ = writeln!(self.out, "       {msg}");
    }
}

fn check(config: &CouchAppConfig, boot: &Boot) -> (String, bool) {
    let mut r = Report { ok: true, ..Default::default() };

    let _ = writeln!(r.out, "Couch Bonbon self-check: {} (contract {CONTRACT_VERSION})", config.title);
    if let Ok(exe) = std::env::current_exe() {
        r.note(format!("executable: {}", exe.display()));
    }
    for w in &boot.session.warnings {
        r.check(false, format!("startup warning: {w}"));
    }

    if let Some(l) = &boot.session.launch {
        // Started by the launcher: the context must point at this package, with plain paths.
        let verbatim: Vec<String> = [&l.package_dir, &l.comfort_path, &l.save_dir]
            .iter()
            .map(|p| p.display().to_string())
            .filter(|p| p.starts_with(r"\\?\"))
            .collect();
        let same_package = boot.package.package.as_ref().is_some_and(|p| p.manifest.package.id == l.package_id);
        r.check(
            same_package && verbatim.is_empty(),
            format!(
                "started by the launcher (contract {}, package {}, saves in {}){}",
                l.contract_version,
                l.package_id,
                l.save_dir.display(),
                if verbatim.is_empty() { String::new() } else { format!("; verbatim paths: {verbatim:?}") }
            ),
        );
    }

    match &boot.package.package {
        Some(p) => {
            r.check(
                true,
                format!("package {} {} at {}", p.manifest.package.id, p.manifest.package.version, p.root.display()),
            );
            let missing = p.missing_files();
            r.check(missing.is_empty(), format!("manifest files present (missing: {missing:?})"));
        }
        None => r.check(false, "not running from a package (no manifest.toml next to the executable)".into()),
    }

    match &boot.package.asset_root {
        Some(root) => {
            let missing: Vec<&String> = config
                .required_assets
                .iter()
                .filter(|a| !a.split('/').fold(root.clone(), |acc, c| acc.join(c)).is_file())
                .collect();
            r.check(
                missing.is_empty(),
                format!(
                    "{} required assets under {} (missing: {missing:?})",
                    config.required_assets.len(),
                    root.display()
                ),
            );
        }
        None if config.required_assets.is_empty() && boot.package.package.is_some() => {
            r.check(true, "no assets needed (package has no assets folder)".into())
        }
        None => r.check(false, "no package asset folder".into()),
    }

    let comfort = ComfortSettings::load(&boot.session.comfort_path);
    r.check(
        comfort.warning.is_none(),
        format!(
            "comfort settings read from {} ({})",
            boot.session.comfort_path.display(),
            comfort.warning.as_deref().unwrap_or("ok")
        ),
    );

    let store = SaveStore::new(&boot.session.save_dir);
    let probe = serde_json::json!({ "check": "save round trip" });
    let round_trip = store
        .save(PROBE, &probe)
        .map_err(|e| e.to_string())
        .and_then(|_| store.load::<serde_json::Value>(PROBE).map_err(|e| e.to_string()))
        .and_then(|l| match l {
            Loaded::Found(v) if v == probe => Ok(()),
            other => Err(format!("read back {other:?}")),
        });
    let _ = store.delete(PROBE);
    r.check(
        round_trip.is_ok(),
        format!(
            "save directory {} writable ({})",
            boot.session.save_dir.display(),
            round_trip.err().unwrap_or_else(|| "ok".into())
        ),
    );

    let verdict = if r.ok { "self-check passed" } else { "self-check FAILED" };
    let _ = writeln!(r.out, "{verdict}");
    (r.out, r.ok)
}
