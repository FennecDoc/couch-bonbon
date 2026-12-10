//! Turns a game crate into a Couch Bonbon package: builds it, assembles the package
//! folder (`manifest.toml`, `bin/`, `assets/`, `metadata/`) and writes `.couch` files.
//! Shared by `cargo couch` and `cargo xtask`.
//!
//! A game crate keeps its package template in `<crate>/package/` (`manifest.toml`,
//! `metadata/`) and its assets in `<crate>/assets/`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use couch_archive::{Limits, Summary};
use couch_contract::{CONTRACT_VERSION, Manifest, Package};

pub type Result<T> = std::result::Result<T, String>;

/// Which operating system a build is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
}

impl Platform {
    pub fn for_target(target: Option<&str>) -> Self {
        match target {
            Some(t) if t.contains("windows") => Platform::Windows,
            Some(_) => Platform::Linux,
            None if cfg!(windows) => Platform::Windows,
            None => Platform::Linux,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::Linux => "linux",
        }
    }

    pub fn entrypoint(self, m: &Manifest) -> Option<&str> {
        match self {
            Platform::Windows => m.entrypoint.windows.as_deref(),
            Platform::Linux => m.entrypoint.linux.as_deref(),
        }
    }
}

/// A game crate in a Cargo workspace.
#[derive(Clone, Debug)]
pub struct GameCrate {
    pub name: String,
    pub version: String,
    pub dir: PathBuf,
    pub workspace_root: PathBuf,
    pub target_dir: PathBuf,
}

fn cargo() -> PathBuf {
    std::env::var_os("CARGO").map(PathBuf::from).unwrap_or_else(|| "cargo".into())
}

/// Find a workspace member by name (or, with `None`, the member whose folder contains
/// `cwd`) using `cargo metadata`.
pub fn find_crate(cwd: &Path, name: Option<&str>) -> Result<GameCrate> {
    let out = Command::new(cargo())
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("could not run cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let root = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
    let target_dir = PathBuf::from(meta["target_directory"].as_str().unwrap_or_default());
    let cwd = std::path::absolute(cwd).map_err(|e| e.to_string())?;
    let members = meta["packages"].as_array().cloned().unwrap_or_default();
    let found = members.iter().find(|p| match name {
        Some(n) => p["name"] == n,
        None => p["manifest_path"]
            .as_str()
            .and_then(|m| Path::new(m).parent())
            .is_some_and(|dir| cwd.starts_with(dir) && dir != root),
    });
    let p = found.ok_or_else(|| match name {
        Some(n) => format!("no crate named `{n}` in this workspace"),
        None => "run this inside a game crate's folder, or pass -p <crate>".to_string(),
    })?;
    Ok(GameCrate {
        name: p["name"].as_str().unwrap_or_default().to_string(),
        version: p["version"].as_str().unwrap_or_default().to_string(),
        dir: Path::new(p["manifest_path"].as_str().unwrap_or_default()).parent().unwrap_or(&root).to_path_buf(),
        workspace_root: root,
        target_dir,
    })
}

/// Keep only `platform`'s line in the manifest's `[entrypoint]` table, so a package
/// declares exactly the programs it contains. Comments and layout are kept.
pub fn manifest_for_platform(text: &str, platform: Platform) -> String {
    let other = match platform {
        Platform::Windows => "linux",
        Platform::Linux => "windows",
    };
    let mut in_entry = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            in_entry = t.trim_start_matches('[').trim_end_matches(']').trim() == "entrypoint";
        } else if in_entry && t.split('=').next().map(str::trim) == Some(other) {
            continue;
        }
        out.push_str(line);
    }
    out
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

/// Options for [`assemble`].
#[derive(Clone, Debug)]
pub struct BuildOptions {
    pub target: Option<String>,
    pub debug: bool,
}

/// An assembled package folder.
#[derive(Clone, Debug)]
pub struct Assembled {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub platform: Platform,
}

/// Build `game` and assemble its package folder at `out`.
pub fn assemble(game: &GameCrate, opts: &BuildOptions, out: &Path) -> Result<Assembled> {
    let src_manifest = game.dir.join("package").join("manifest.toml");
    let text = fs::read_to_string(&src_manifest).map_err(|e| format!("{}: {e}", src_manifest.display()))?;
    let manifest = Manifest::from_toml_str(&text).map_err(|e| format!("{}: {e}", src_manifest.display()))?;
    if manifest.package.version.to_string() != game.version {
        return Err(format!(
            "manifest version {} differs from the crate version {}; update {}",
            manifest.package.version,
            game.version,
            src_manifest.display()
        ));
    }
    let platform = Platform::for_target(opts.target.as_deref());
    let entry = platform
        .entrypoint(&manifest)
        .ok_or_else(|| format!("the manifest has no {} entrypoint", platform.name()))?
        .to_string();

    let mut cmd = Command::new(cargo());
    cmd.current_dir(&game.workspace_root).args(["build", "-p", &game.name]);
    if !opts.debug {
        cmd.arg("--release");
    }
    if let Some(t) = &opts.target {
        cmd.args(["--target", t]);
    }
    let status = cmd.status().map_err(|e| format!("could not run cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build -p {} failed", game.name));
    }
    let mut bin_dir = game.target_dir.clone();
    if let Some(t) = &opts.target {
        bin_dir.push(t);
    }
    bin_dir.push(if opts.debug { "debug" } else { "release" });
    let exe =
        bin_dir.join(if platform == Platform::Windows { format!("{}.exe", game.name) } else { game.name.clone() });

    if out.exists() {
        fs::remove_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    fs::write(out.join("manifest.toml"), manifest_for_platform(&text, platform)).map_err(|e| e.to_string())?;
    let dest_exe = entry.split(['/', '\\']).fold(out.to_path_buf(), |acc, c| acc.join(c));
    fs::create_dir_all(dest_exe.parent().unwrap_or(out)).map_err(|e| e.to_string())?;
    fs::copy(&exe, &dest_exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let assets = game.dir.join("assets");
    if assets.is_dir() {
        copy_dir(&assets, &out.join("assets"))?;
    }
    let metadata = game.dir.join("package").join("metadata");
    if metadata.is_dir() {
        copy_dir(&metadata, &out.join("metadata"))?;
    }
    let report = check_folder(out);
    if !report.passed() {
        return Err(format!("the assembled package failed its check:\n{}", report.render()));
    }
    let manifest = Package::load(out).map_err(|e| e.to_string())?.manifest;
    Ok(Assembled { dir: out.to_path_buf(), manifest, platform })
}

/// The file name a `.couch` for this package gets.
pub fn couch_file_name(m: &Manifest, platform: Platform) -> String {
    format!("{}-{}-{}.{}", m.package.id, m.package.version, platform.name(), couch_archive::EXTENSION)
}

/// Write an assembled package to `<out_dir>/<id>-<version>-<platform>.couch`.
pub fn write_couch(assembled: &Assembled, out_dir: &Path) -> Result<(PathBuf, Summary)> {
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let path = out_dir.join(couch_file_name(&assembled.manifest, assembled.platform));
    let summary = couch_archive::pack_dir(&assembled.dir, &path).map_err(|e| e.to_string())?;
    Ok((path, summary))
}

/// Result of checking a package folder or `.couch` file.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// (ok, line)
    pub lines: Vec<(bool, String)>,
    pub warnings: Vec<String>,
}

impl Report {
    fn ok(&mut self, s: impl Into<String>) {
        self.lines.push((true, s.into()));
    }
    fn fail(&mut self, s: impl Into<String>) {
        self.lines.push((false, s.into()));
    }
    pub fn passed(&self) -> bool {
        self.lines.iter().all(|(ok, _)| *ok)
    }
    pub fn render(&self) -> String {
        let mut s = String::new();
        for (ok, line) in &self.lines {
            s.push_str(&format!("{} {line}\n", if *ok { "[ OK ]" } else { "[FAIL]" }));
        }
        for w in &self.warnings {
            s.push_str(&format!("[WARN] {w}\n"));
        }
        s.push_str(if self.passed() { "package check passed\n" } else { "package check FAILED\n" });
        s
    }
}

fn check_manifest_common(m: &Manifest, report: &mut Report) {
    report.ok(format!("manifest: {} {} ({})", m.package.name, m.package.version, m.package.id));
    let platforms: Vec<&str> = [("windows", &m.entrypoint.windows), ("linux", &m.entrypoint.linux)]
        .into_iter()
        .filter(|(_, e)| e.is_some())
        .map(|(n, _)| n)
        .collect();
    report.ok(format!("for: {}", platforms.join(", ")));
    if m.is_compatible_with(&CONTRACT_VERSION) {
        report.ok(format!(
            "works with this Couch Bonbon (needs {}, this is {CONTRACT_VERSION})",
            m.package.runtime_version_req
        ));
    } else {
        report.fail(format!("needs Couch Bonbon {}, this is {CONTRACT_VERSION}", m.package.runtime_version_req));
    }
}

/// Check a package folder: manifest, every declared program present, art (warning).
pub fn check_folder(dir: &Path) -> Report {
    let mut report = Report::default();
    let pkg = match Package::load(dir) {
        Ok(p) => p,
        Err(e) => {
            report.fail(format!("{}: {e}", dir.display()));
            return report;
        }
    };
    check_manifest_common(&pkg.manifest, &mut report);
    for program in
        [pkg.manifest.entrypoint.windows.as_deref(), pkg.manifest.entrypoint.linux.as_deref()].into_iter().flatten()
    {
        if pkg.resolve(program).is_file() {
            report.ok(format!("program {program} present"));
        } else {
            report.fail(format!("the manifest names {program}, which is missing"));
        }
    }
    for media in [pkg.manifest.media.hero.as_deref(), pkg.manifest.media.icon.as_deref()].into_iter().flatten() {
        if !pkg.resolve(media).is_file() {
            report.warnings.push(format!("{media} is missing (the launcher shows a placeholder)"));
        }
    }
    report
}

/// Check a `.couch` file without unpacking it.
pub fn check_couch(path: &Path) -> Report {
    let mut report = Report::default();
    match couch_archive::inspect(path, &Limits::default()) {
        Ok(summary) => {
            report.ok(format!(
                "archive: {} files, {:.1} MB unpacked, all paths safe",
                summary.files,
                summary.unpacked_bytes as f64 / 1e6
            ));
            check_manifest_common(&summary.manifest, &mut report);
            report.ok("every program the manifest names is in the archive");
            for m in summary.missing_media {
                report.warnings.push(format!("{m} is missing (the launcher shows a placeholder)"));
            }
        }
        Err(e) => report.fail(e.to_string()),
    }
    report
}

/// Check a folder or a `.couch` file.
pub fn check(path: &Path) -> Report {
    if path.is_dir() { check_folder(path) } else { check_couch(path) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# comment\n[package]\nid = \"a.b\"\n\n[entrypoint]\nwindows = \"bin/g.exe\"\nlinux = \"bin/g\"\n\n[media]\nhero = \"x\"\n";

    #[test]
    fn manifest_keeps_only_the_built_platform() {
        let w = manifest_for_platform(TEXT, Platform::Windows);
        assert!(w.contains("windows = \"bin/g.exe\"") && !w.contains("linux ="), "{w}");
        assert!(w.contains("# comment") && w.contains("[media]"));
        let l = manifest_for_platform(TEXT, Platform::Linux);
        assert!(l.contains("linux = \"bin/g\"") && !l.contains("windows ="), "{l}");
    }

    #[test]
    fn platform_from_target() {
        assert_eq!(Platform::for_target(Some("x86_64-pc-windows-msvc")), Platform::Windows);
        assert_eq!(Platform::for_target(Some("x86_64-unknown-linux-gnu")), Platform::Linux);
    }

    fn write_game(dir: &Path, with_program: bool) {
        let real = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/comfort_lab/package/manifest.toml"),
        )
        .unwrap();
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("manifest.toml"), manifest_for_platform(&real, Platform::Linux)).unwrap();
        if with_program {
            fs::write(dir.join("bin").join("comfort_lab"), b"\x7fELF").unwrap();
        }
    }

    #[test]
    fn check_folder_and_couch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("pkg");
        write_game(&dir, true);
        let r = check_folder(&dir);
        assert!(r.passed(), "{}", r.render());
        assert_eq!(r.warnings.len(), 2, "both art files missing: {:?}", r.warnings);

        let a =
            Assembled { manifest: Package::load(&dir).unwrap().manifest, dir: dir.clone(), platform: Platform::Linux };
        let (path, summary) = write_couch(&a, &tmp.path().join("out")).unwrap();
        assert!(path.ends_with("org.couchbonbon.comfort_lab-0.1.0-linux.couch"));
        assert_eq!(summary.files, 2);
        let r = check(&path);
        assert!(r.passed(), "{}", r.render());

        let broken = tmp.path().join("broken");
        write_game(&broken, false);
        assert!(!check_folder(&broken).passed());
    }
}
