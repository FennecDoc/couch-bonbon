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
//!   (starts every game through the launcher's real supervisor) with a temporary data home
//!   and a minimal environment (no developer tools on `PATH`).
//! - `check-imports <dir>` lists the DLLs every `.exe` under `dir` needs and fails if one
//!   isn't part of Windows 10 (e.g. the Visual C++ runtime).
//! - `release [--target <triple>]` builds the release bundle, checks its imports (Windows)
//!   and zips it to `dist/couch-bonbon-<version>-<os>-x64.zip`.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant, SystemTime},
};

mod pe;

use couch_contract::Package;

type Result<T> = std::result::Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("package") => package(&args[1..]),
        Some("self-check") => self_check(&args[1..]),
        Some("smoke") => smoke(&args[1..]),
        Some("bundle") => bundle(&args[1..]),
        Some("check-bundle") => check_bundle(&args[1..]),
        Some("check-imports") => check_imports(&args[1..]),
        Some("release") => release(&args[1..]),
        Some("installer") => installer(&args[1..]),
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
  cargo xtask check-bundle <bundle_dir>
  cargo xtask check-imports <dir>
  cargo xtask release [--target <triple>] [--debug]
  cargo xtask installer [--version <x.y.z>]   (Windows, after release; needs Inno Setup 6)";

/// Apps that are game packages (have `package/manifest.toml`), in library order.
const GAMES: &[&str] = &["bonbon_rover", "comfort_lab", "firefly_meadow"];
const LAUNCHER: &str = "couch_launcher";
/// Licence files shipped in `licences/` of the bundle, as (workspace path, name there).
const LICENCES: &[(&str, &str)] = &[
    ("LICENSE-MIT", "LICENSE-MIT.txt"),
    ("LICENSE-APACHE", "LICENSE-APACHE.txt"),
    ("crates/couch_core/assets/fonts/OFL.txt", "Atkinson-Hyperlegible-OFL.txt"),
];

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
    let opts =
        couch_pack::BuildOptions { target: flag_value(args, "--target"), debug: args.iter().any(|a| a == "--debug") };
    let root = workspace_root();
    let game = couch_pack::find_crate(&root, Some(app))?;
    let out = root.join("dist").join("packages").join(app);
    let assembled = couch_pack::assemble(&game, &opts, &out)?;
    let mut files = Vec::new();
    files_under(&out, &mut files);
    let bytes: u64 = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    println!(
        "packaged {} {} -> {} ({} files, {:.1} MB)",
        assembled.manifest.package.id,
        assembled.manifest.package.version,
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
    fs::write(out.join("README.txt"), readme_txt(&exe_name).replace('\n', "\r\n")).map_err(|e| e.to_string())?;
    // The code's licences, and the font's (the OFL asks for it to travel with the font).
    fs::create_dir_all(out.join("licences")).map_err(|e| e.to_string())?;
    for (from, to) in LICENCES {
        fs::copy(root.join(from), out.join("licences").join(to)).map_err(|e| format!("{from}: {e}"))?;
    }
    let mut files = Vec::new();
    files_under(&out, &mut files);
    let bytes: u64 = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    println!("bundle -> {} ({} files, {:.1} MB)", out.display(), files.len(), bytes as f64 / 1e6);
    Ok(())
}

/// The README.txt that ships next to the launcher (Windows line endings added by the caller).
fn readme_txt(exe: &str) -> String {
    format!(
        "Couch Bonbon
============

Couch Bonbon comes two ways, and both use the same settings, saves and installed games:
- installed, with couch-bonbon-setup-<version>-windows-x64.exe: Start menu, Installed
  apps, and updates that keep your saves. Uninstall it from Settings > Apps.
- portable, from the zip: nothing to install, it runs from its folder (a USB stick is
  fine). To remove it, delete the folder.

Start
-----
1. Keep this folder together (the launcher and the games folder belong side by side).
2. Double-click {exe}. It opens fullscreen on the main display.
   Use a controller: Left/Right pick a game, Confirm (Cross, or A on a Switch Pro) plays
   it, Options / + opens the settings menu, Back (Circle, or B on a Switch Pro) quits.
   The keyboard works too: arrows move, Enter plays, Esc opens the settings menu,
   Backspace goes back. (To switch the keyboard off: keyboard = false under [input]
   in comfort.toml.)

Controllers
-----------
A DualSense works by USB cable or Bluetooth. On a Switch Pro Controller, A confirms and
B goes back, as on a Switch. A Switch Pro Controller may not work by
USB cable on Windows (it needs a start-up signal that usually only Steam sends):
connect it by Bluetooth instead - hold the small sync button on top until the lights
run, then add it in Settings > Bluetooth & devices > Add device > Bluetooth.

Graphics
--------
Settings > Graphics: Auto picks Low, Medium or High for your graphics chip and screen,
and lowers it by itself if a game can't keep up. Settings > Frame cap: Auto keeps games
at about 60 frames a second, which keeps a laptop cool.

\"Windows protected your PC\"
---------------------------
These programs are not signed, so Windows SmartScreen may warn the first time.
Click \"More info\", then \"Run anyway\". Antivirus may also scan them once, which can
make the first start slow.

More games
----------
Choose \"Add games\" at the end of the library row, find the game's .couch file (in
Downloads, on the Desktop or on a USB stick) and press Confirm. Or double-click the
.couch file, or drop it on the launcher window: the launcher asks before installing.
(Settings > \"Open .couch files with Couch Bonbon\" turns double-click off.)
To remove a game: the left face button (Square, or Y on a Switch Pro) on its card,
then Remove from library. Its saves are kept.
Copying a .couch file (or a game's unpacked folder) into
    %APPDATA%\\couch_bonbon\\packages\\
by hand still works; it shows as \"Getting ready\" for a moment.
Damaged files and games made for another version of Couch Bonbon are shown greyed out
with the reason.
Only one launcher runs at a time: starting it again while it is open does nothing.

If something goes wrong
-----------------------
If a game crashes, the launcher comes back and says what happened.
If a game freezes (the picture stops), hold Select + Pause together for 3 seconds
(Create + Options on a DualSense, - and + on a Switch controller) to close it.
If even that doesn't work, press Alt+F4 on the keyboard, or Ctrl+Shift+Esc
to open Task Manager and end the game there.
Logs:
    %APPDATA%\\couch_bonbon\\saves\\launcher\\logs\\         the launcher (couch.log, panic.log)
    %APPDATA%\\couch_bonbon\\saves\\launcher\\logs\\games\\   each game's last run
Settings: %APPDATA%\\couch_bonbon\\config\\comfort.toml
Prepared .couch games: %LOCALAPPDATA%\\couch_bonbon\\unpacked\\ (safe to delete)

Checks without a TV (PowerShell, in this folder):
    .\\{exe} --self-check > check.txt
    .\\{exe} --check-launch > check.txt
"
    )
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
    run(minimal_env(clean_command(&exe, &home, &cwd)).arg("--self-check"))?;
    run(minimal_env(clean_command(&exe, &home, &cwd)).arg("--check-launch"))?;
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

/// Strip the environment down to what a freshly installed system has: no Rust, cargo or
/// developer tools on `PATH`, no leftover variables. Keeps the data home.
fn minimal_env(mut cmd: Command) -> Command {
    let keep: &[&str] = if cfg!(windows) {
        &[
            "SystemRoot",
            "windir",
            "SystemDrive",
            "TEMP",
            "TMP",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "ComSpec",
            "NUMBER_OF_PROCESSORS",
            "PROCESSOR_ARCHITECTURE",
            "OS",
            "USERNAME",
        ]
    } else {
        &["HOME", "TMPDIR", "USER", "LANG"]
    };
    let kept: Vec<(String, String)> =
        std::env::vars().filter(|(k, _)| keep.iter().any(|w| w.eq_ignore_ascii_case(k))).collect();
    let home = cmd.get_envs().find(|(k, _)| *k == "COUCH_BONBON_HOME").and_then(|(_, v)| v.map(|v| v.to_os_string()));
    cmd.env_clear().envs(kept);
    if let Some(h) = home {
        cmd.env("COUCH_BONBON_HOME", h);
    }
    let path = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        format!(r"{root}\System32;{root}")
    } else {
        "/usr/bin:/bin".to_string()
    };
    cmd.env("PATH", path);
    cmd
}

fn exes_under(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    files_under(dir, &mut files);
    files.retain(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    files.sort();
    files
}

fn check_imports(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(args.first().ok_or(USAGE)?);
    let exes = exes_under(&dir);
    if exes.is_empty() {
        return Err(format!("no .exe files under {}", dir.display()));
    }
    let mut problems = Vec::new();
    for exe in &exes {
        let bytes = fs::read(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
        let dlls = pe::imported_dlls(&bytes).map_err(|e| format!("{}: {e}", exe.display()))?;
        println!("{}: {}", exe.display(), dlls.join(", "));
        problems.extend(dlls.iter().filter_map(|d| pe::problem(d)).map(|p| format!("{}: {p}", exe.display())));
    }
    if problems.is_empty() {
        println!("imports check passed ({} programs need only Windows system DLLs)", exes.len());
        Ok(())
    } else {
        Err(format!("imports check failed:\n  {}", problems.join("\n  ")))
    }
}

fn release(args: &[String]) -> Result<()> {
    let target = flag_value(args, "--target");
    let mut a: Vec<String> = Vec::new();
    if let Some(t) = &target {
        a.extend(["--target".into(), t.clone()]);
    }
    if args.iter().any(|x| x == "--debug") {
        a.push("--debug".into()); // for testing the zip step only
    }
    bundle(&a)?;
    let root = workspace_root();
    let dir = root.join("dist").join("couch_bonbon");
    let windows = match &target {
        Some(t) => t.contains("windows"),
        None => cfg!(windows),
    };
    if windows {
        check_imports(&[dir.to_string_lossy().into_owned()])?;
    }
    // No debug files in a release download.
    let mut files = Vec::new();
    files_under(&dir, &mut files);
    if let Some(f) = files.iter().find(|f| f.extension().is_some_and(|e| e == "pdb" || e == "d")) {
        return Err(format!("{} must not ship", f.display()));
    }
    let version = crate_version(LAUNCHER)?;
    let os = if windows { "windows" } else { "linux" };
    let out = root.join("dist").join(format!("couch-bonbon-{version}-{os}-x64.zip"));
    let mut executables = vec![LAUNCHER.to_string()];
    executables.extend(GAMES.iter().map(|g| format!("games/{g}/bin/{g}")));
    let exec_refs: Vec<&str> = executables.iter().map(String::as_str).collect();
    let bytes = couch_archive::zip_dir(&dir, "couch_bonbon", &out, &exec_refs).map_err(|e| e.to_string())?;
    let mut sizes: Vec<(u64, String)> = files
        .iter()
        .filter_map(|f| Some((f.metadata().ok()?.len(), f.strip_prefix(&dir).ok()?.display().to_string())))
        .collect();
    sizes.sort_by(|a, b| b.cmp(a));
    println!("largest files:");
    for (len, name) in sizes.iter().take(6) {
        println!("  {:>7.1} MB  {name}", *len as f64 / 1e6);
    }
    println!("release -> {} ({:.1} MB)", out.display(), bytes as f64 / 1e6);
    Ok(())
}

/// Build the Windows installer from `dist/couch_bonbon` (made by `release`) with Inno Setup's
/// compiler, ISCC. `--version` overrides the launcher's version (the CI install test builds a
/// "newer" installer this way).
fn installer(args: &[String]) -> Result<()> {
    if !cfg!(windows) {
        println!("the installer is Windows-only (Inno Setup); nothing to do here");
        return Ok(());
    }
    let root = workspace_root();
    let source = root.join("dist").join("couch_bonbon");
    if !source.join(format!("{LAUNCHER}.exe")).is_file() {
        return Err(format!("{} has no {LAUNCHER}.exe: run `cargo xtask release` first", source.display()));
    }
    let version = match flag_value(args, "--version") {
        Some(v) => v,
        None => crate_version(LAUNCHER)?,
    };
    let iscc = find_iscc().ok_or("Inno Setup 6's ISCC.exe not found (set ISCC, or install Inno Setup 6)")?;
    let out_dir = root.join("dist");
    let mut cmd = Command::new(&iscc);
    cmd.current_dir(&root)
        .arg("/Q")
        .arg(format!("/DAppVersion={version}"))
        .arg(format!("/DSourceDir={}", source.display()))
        .arg(format!("/DOutputDir={}", out_dir.display()))
        .arg(format!("/DIconFile={}", root.join("crates/couch_launcher/assets/icon/couch_bonbon.ico").display()))
        .arg(root.join("installer").join("couch_bonbon.iss"));
    run(&mut cmd)?;
    let exe = out_dir.join(format!("couch-bonbon-setup-{version}-windows-x64.exe"));
    let len = exe.metadata().map_err(|e| format!("{}: {e}", exe.display()))?.len();
    println!("installer -> {} ({:.1} MB)", exe.display(), len as f64 / 1e6);
    Ok(())
}

/// `ISCC` from the environment, then the usual install folders, then PATH.
fn find_iscc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ISCC").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let mut candidates = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base);
            candidates.push(base.join("Inno Setup 6").join("ISCC.exe"));
            candidates.push(base.join("Programs").join("Inno Setup 6").join("ISCC.exe"));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join("ISCC.exe")));
    }
    candidates.into_iter().find(|p| p.is_file())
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
    // The screenshot should show the game, not its opening.
    cmd.env("COUCH_WINDOWED", "1").env("COUCH_NO_SPLASH", "1").env("COUCH_AUTOSHOT", &shot);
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

#[cfg(test)]
mod tests {
    #[test]
    fn readme_txt_reads_well() {
        let t = super::readme_txt("couch_launcher.exe");
        println!("{t}");
        assert!(t.contains(r"%APPDATA%\couch_bonbon\packages\"));
        assert!(t.contains(r#""More info", then "Run anyway""#));
        assert!(t.contains(r".\couch_launcher.exe --check-launch"));
        assert!(t.contains("hold Select + Pause together for 3 seconds"));
        assert!(t.contains("Ctrl+Shift+Esc"));
        assert!(t.contains("The keyboard works too"));
        assert!(t.contains("connect it by Bluetooth"));
        assert!(t.contains("Settings > Graphics: Auto picks Low, Medium or High"));
        assert!(!t.contains(r"\\"));
    }
}
