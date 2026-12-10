//! `cargo xtask <command>` — build helpers for Couch Bonbon game packages.
//!
//! - `package <app> [--target <triple>] [--debug]` builds the game and assembles
//!   `dist/packages/<app>/` (manifest, `bin/`, `assets/`, `metadata/`).
//! - `self-check <package_dir>` runs the packaged game with `--self-check` (no window, no
//!   GPU) from an unrelated folder with a temporary data home.
//! - `smoke <package_dir> [--negative]` copies the package to a temporary folder, makes it
//!   read-only, runs it (needs a display) and checks that every asset loaded from inside
//!   the package and that nothing was written outside the temporary data home.
//!   `--negative` deletes one asset first and expects the check to catch it.
//! - `bundle [--target <triple>] [--debug]` packages every game and assembles
//!   `dist/couch_bonbon/` (the launcher plus `games/<app>/`).
//! - `check-bundle <bundle_dir>` runs the launcher's `--self-check` and `--check-launch`
//!   (starts every game through the launcher's real supervisor) with a temporary data home.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant, SystemTime},
};

use couch_contract::{Manifest, Package};

type Result<T> = std::result::Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("package") => package(&args[1..]),
        Some("self-check") => self_check(&args[1..]),
        Some("smoke") => smoke(&args[1..]),
        Some("bundle") => bundle(&args[1..]),
        Some("check-bundle") => check_bundle(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  cargo xtask package <app> [--target <triple>] [--debug]
  cargo xtask self-check <package_dir>
  cargo xtask smoke <package_dir> [--negative]
  cargo xtask bundle [--target <triple>] [--debug]
  cargo xtask check-bundle <bundle_dir>";

/// Apps that are game packages (have `package/manifest.toml`), in library order.
const GAMES: &[&str] = &["bonbon_rover", "comfort_lab"];
const LAUNCHER: &str = "couch_launcher";

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().map_err(|e| format!("could not run {cmd:?}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{cmd:?} failed with {status}")) }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let dest = to.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), &dest).map_err(|e| format!("{}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                files_under(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// package

fn crate_version(app: &str) -> Result<String> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace_root())
        .output()
        .map_err(|e| e.to_string())?;
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    meta["packages"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["name"] == app))
        .and_then(|p| p["version"].as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("no crate named `{app}` in the workspace"))
}

fn package(args: &[String]) -> Result<()> {
    let app = args.first().filter(|a| !a.starts_with("--")).ok_or(USAGE)?;
    let target = flag_value(args, "--target");
    let debug = args.iter().any(|a| a == "--debug");
    let root = workspace_root();
    let app_dir = root.join("apps").join(app);
    let src_manifest = app_dir.join("package").join("manifest.toml");
    let text = fs::read_to_string(&src_manifest).map_err(|e| format!("{}: {e}", src_manifest.display()))?;
    let manifest = Manifest::from_toml_str(&text).map_err(|e| format!("{}: {e}", src_manifest.display()))?;

    let version = crate_version(app)?;
    if manifest.package.version.to_string() != version {
        return Err(format!(
            "manifest version {} differs from the crate version {version}; update {}",
            manifest.package.version,
            src_manifest.display()
        ));
    }

    let windows = match &target {
        Some(t) => t.contains("windows"),
        None => cfg!(windows),
    };
    let entry = if windows { &manifest.entrypoint.windows } else { &manifest.entrypoint.linux };
    let entry = entry.as_ref().ok_or("the manifest has no entrypoint for this platform")?;

    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(&root).args(["build", "-p", app]);
    if !debug {
        cmd.arg("--release");
    }
    if let Some(t) = &target {
        cmd.args(["--target", t]);
    }
    run(&mut cmd)?;

    let mut bin_dir = root.join("target");
    if let Some(t) = &target {
        bin_dir.push(t);
    }
    bin_dir.push(if debug { "debug" } else { "release" });
    let exe = bin_dir.join(if windows { format!("{app}.exe") } else { app.to_string() });

    let out = root.join("dist").join("packages").join(app);
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    fs::copy(&src_manifest, out.join("manifest.toml")).map_err(|e| e.to_string())?;
    let dest_exe = entry.split(['/', '\\']).fold(out.clone(), |acc, c| acc.join(c));
    fs::create_dir_all(dest_exe.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::copy(&exe, &dest_exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let assets = app_dir.join("assets");
    if assets.is_dir() {
        copy_dir(&assets, &out.join("assets"))?;
    }
    let metadata = app_dir.join("package").join("metadata");
    if metadata.is_dir() {
        copy_dir(&metadata, &out.join("metadata"))?;
    }

    // Validate the assembled package.
    let pkg = Package::load(&out).map_err(|e| e.to_string())?;
    let mut missing: Vec<String> = pkg.missing_files().into_iter().filter(|m| !m.starts_with("bin/")).collect();
    if !dest_exe.is_file() {
        missing.push(entry.clone());
    }
    if !missing.is_empty() {
        return Err(format!("package is missing {missing:?}"));
    }
    let mut files = Vec::new();
    files_under(&out, &mut files);
    let bytes: u64 = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    println!(
        "packaged {} {} -> {} ({} files, {:.1} MB)",
        manifest.package.id,
        manifest.package.version,
        out.display(),
        files.len(),
        bytes as f64 / 1e6
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// bundle

fn bundle(args: &[String]) -> Result<()> {
    let target = flag_value(args, "--target");
    let debug = args.iter().any(|a| a == "--debug");
    let root = workspace_root();
    let mut pass: Vec<String> = Vec::new();
    if let Some(t) = &target {
        pass.extend(["--target".into(), t.clone()]);
    }
    if debug {
        pass.push("--debug".into());
    }
    for game in GAMES {
        let mut a = vec![game.to_string()];
        a.extend(pass.iter().cloned());
        package(&a)?;
    }

    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(&root).args(["build", "-p", LAUNCHER]);
    if !debug {
        cmd.arg("--release");
    }
    if let Some(t) = &target {
        cmd.args(["--target", t]);
    }
    run(&mut cmd)?;
    let windows = match &target {
        Some(t) => t.contains("windows"),
        None => cfg!(windows),
    };
    let mut bin_dir = root.join("target");
    if let Some(t) = &target {
        bin_dir.push(t);
    }
    bin_dir.push(if debug { "debug" } else { "release" });
    let exe_name = if windows { format!("{LAUNCHER}.exe") } else { LAUNCHER.to_string() };

    let out = root.join("dist").join("couch_bonbon");
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    fs::create_dir_all(out.join("games")).map_err(|e| e.to_string())?;
    fs::copy(bin_dir.join(&exe_name), out.join(&exe_name)).map_err(|e| format!("{exe_name}: {e}"))?;
    for game in GAMES {
        copy_dir(&root.join("dist").join("packages").join(game), &out.join("games").join(game))?;
    }
    fs::write(
        out.join("README.txt"),
        format!(
            "Couch Bonbon\r\n\r\nStart {exe_name}. Games live in the games folder; more can be added to the\r\n\
             packages folder in your Couch Bonbon data folder (see the settings menu, System panel).\r\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    files_under(&out, &mut files);
    let bytes: u64 = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    println!("bundle -> {} ({} files, {:.1} MB)", out.display(), files.len(), bytes as f64 / 1e6);
    Ok(())
}

fn check_bundle(args: &[String]) -> Result<()> {
    let dir = std::path::absolute(PathBuf::from(args.first().ok_or(USAGE)?)).map_err(|e| e.to_string())?;
    let exe = [LAUNCHER.to_string(), format!("{LAUNCHER}.exe")]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("no {LAUNCHER} in {}", dir.display()))?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (home, cwd) = (tmp.path().join("home"), tmp.path().join("cwd"));
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    let before = snapshot(&dir, &home);
    run(clean_command(&exe, &home, &cwd).arg("--self-check"))?;
    run(clean_command(&exe, &home, &cwd).arg("--check-launch"))?;
    // Games and launcher write only to the data home, never into the bundle.
    if snapshot(&dir, &home) != before {
        return Err(format!("files inside {} changed during the check", dir.display()));
    }
    println!("bundle check passed");
    Ok(())
}

// ---------------------------------------------------------------------------------------
// self-check and smoke

fn package_exe(dir: &Path) -> Result<(Package, PathBuf)> {
    let pkg = Package::load(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let exe = pkg.executable().ok_or("the manifest has no entrypoint for this platform")?;
    Ok((pkg, exe))
}

/// A command for the packaged game with no development environment leaking in.
fn clean_command(exe: &Path, home: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd).env("COUCH_BONBON_HOME", home);
    for (k, _) in std::env::vars() {
        if k.starts_with("CARGO") || k == "BEVY_ASSET_ROOT" || k == "COUCH_LAUNCH" || k.starts_with("COUCH_SCRIPT") {
            cmd.env_remove(k);
        }
    }
    cmd
}

fn self_check(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(args.first().ok_or(USAGE)?);
    let (_, exe) = package_exe(&dir)?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (home, cwd) = (tmp.path().join("home"), tmp.path().join("cwd"));
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    run(clean_command(&std::path::absolute(&exe).unwrap_or(exe), &home, &cwd).arg("--self-check"))
}

type Snapshot = BTreeMap<PathBuf, (u64, Option<SystemTime>)>;

fn snapshot(dir: &Path, skip: &Path) -> Snapshot {
    let mut files = Vec::new();
    files_under(dir, &mut files);
    files
        .into_iter()
        .filter(|f| !f.starts_with(skip))
        .map(|f| {
            let m = f.metadata().ok();
            let key = f.clone();
            (key, (m.as_ref().map_or(0, |m| m.len()), m.and_then(|m| m.modified().ok())))
        })
        .collect()
}

fn set_tree_readonly(dir: &Path, readonly: bool) {
    let mut files = Vec::new();
    files_under(dir, &mut files);
    let mut dirs = vec![dir.to_path_buf()];
    let mut i = 0;
    while i < dirs.len() {
        if let Ok(rd) = fs::read_dir(&dirs[i]) {
            dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        }
        i += 1;
    }
    for p in files.iter().chain(dirs.iter()) {
        if let Ok(meta) = p.metadata() {
            let mut perm = meta.permissions();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = perm.mode();
                perm.set_mode(if readonly { mode & !0o222 } else { mode | 0o200 });
            }
            #[cfg(not(unix))]
            perm.set_readonly(readonly);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

fn smoke(args: &[String]) -> Result<()> {
    let src = PathBuf::from(args.first().ok_or(USAGE)?);
    let negative = args.iter().any(|a| a == "--negative");
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let pkg_dir = tmp.path().join("pkg");
    copy_dir(&src, &pkg_dir)?;
    let (pkg, exe) = package_exe(&pkg_dir)?;

    if negative {
        let mut assets = Vec::new();
        files_under(&pkg_dir.join("assets"), &mut assets);
        assets.sort();
        let victim = assets.first().ok_or("package has no assets to remove")?;
        println!("negative control: removing {}", victim.display());
        fs::remove_file(victim).map_err(|e| e.to_string())?;
    }

    let home = tmp.path().join("home");
    let cwd = tmp.path().join("cwd");
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    set_tree_readonly(&pkg_dir, true);
    let before = snapshot(tmp.path(), &home);

    let shot = home.join("smoke.png");
    let mut cmd = clean_command(&exe, &home, &cwd);
    cmd.env("COUCH_WINDOWED", "1").env("COUCH_AUTOSHOT", &shot);
    let started = Instant::now();
    let mut child = cmd.spawn().map_err(|e| format!("could not start {}: {e}", exe.display()))?;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if started.elapsed() > Duration::from_secs(180) {
            let _ = child.kill();
            set_tree_readonly(&pkg_dir, false);
            return Err("the game did not exit within 180 s".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let after = snapshot(tmp.path(), &home);
    set_tree_readonly(&pkg_dir, false);

    let log_path = home.join("saves").join(&pkg.manifest.capabilities.save_namespace).join("logs").join("couch.log");
    let log = fs::read_to_string(&log_path).map_err(|e| format!("no session log at {}: {e}", log_path.display()))?;
    let mut problems = Vec::new();
    if !status.success() {
        problems.push(format!("exit status {status}"));
    }
    if !shot.is_file() {
        problems.push("no screenshot was written".into());
    }
    if !log.contains("required assets: all") {
        problems.push("not every required asset loaded".into());
    }
    for line in log.lines().filter(|l| l.contains("asset failed") || l.starts_with("WARNING")) {
        problems.push(format!("log: {line}"));
    }
    if !log.contains(&format!("asset root: {}", pkg_dir.join("assets").display())) {
        problems.push("assets were not loaded from the package folder".into());
    }
    if before != after {
        let changed: Vec<_> = after
            .keys()
            .filter(|k| before.get(*k) != after.get(*k))
            .chain(before.keys().filter(|k| !after.contains_key(*k)))
            .collect();
        problems.push(format!("files changed outside the data home: {changed:?}"));
    }

    if negative {
        return if problems.iter().any(|p| p.contains("asset")) {
            println!("negative control: the missing asset was detected ({} problem(s)) — OK", problems.len());
            Ok(())
        } else {
            Err("negative control: a missing asset was NOT detected".into())
        };
    }
    if problems.is_empty() {
        println!(
            "smoke test passed: {} ran from a read-only copy, loaded all assets from {}, wrote only to the data home",
            pkg.manifest.package.id,
            pkg_dir.join("assets").display()
        );
        println!("screenshot: {}", shot.display());
        if let Some(keep) = flag_value(args, "--keep-shot") {
            fs::copy(&shot, &keep).map_err(|e| e.to_string())?;
        }
        Ok(())
    } else {
        Err(format!("smoke test failed:\n  {}", problems.join("\n  ")))
    }
}
