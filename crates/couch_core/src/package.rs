//! Which game package this process belongs to, so assets and saves come from the
//! package and the platform directories — never from the build tree (Phase 2 exit criterion).
//!
//! Resolution order:
//! 1. `COUCH_LAUNCH.package_dir` when started by the launcher;
//! 2. otherwise `manifest.toml` next to the executable or one folder up (`bin/`);
//! 3. otherwise none (e.g. `cargo run`): Bevy's default asset root, compiled-in namespace.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use couch_contract::{CONTRACT_VERSION, LaunchContext, Package, find_package_root};

/// Folder inside a package that holds the game's assets.
pub const ASSETS_DIR: &str = "assets";

/// The package this process runs from, if any. Inserted by [`crate::couch_app`].
#[derive(Resource, Clone, Debug, Default)]
pub struct PackageContext {
    pub package: Option<Package>,
    /// Absolute asset root handed to Bevy's `AssetPlugin`, when running from a package.
    pub asset_root: Option<PathBuf>,
}

impl PackageContext {
    /// `capabilities.players` (min, max) from the manifest, when running from a package.
    pub fn players(&self) -> Option<(u8, u8)> {
        self.package.as_ref().map(|p| (p.manifest.capabilities.players.min, p.manifest.capabilities.players.max))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Resolution {
    pub package: Option<Package>,
    pub asset_root: Option<PathBuf>,
    /// Save namespace to use when not launched by the launcher.
    pub namespace: String,
    pub warnings: Vec<String>,
}

pub(crate) fn resolve(launch: Option<&LaunchContext>, exe: Option<&Path>, compiled_namespace: &str) -> Resolution {
    let mut r = Resolution { namespace: compiled_namespace.to_string(), ..default() };

    let root = match (launch, exe) {
        (Some(l), _) => Some(l.package_dir.clone()),
        (None, Some(exe)) => find_package_root(exe),
        (None, None) => None,
    };
    let Some(root) = root else { return r };

    let package = match Package::load(&root) {
        Ok(p) => p,
        Err(e) => {
            r.warnings.push(format!("package at {} is unusable: {e}", root.display()));
            return r;
        }
    };
    let m = &package.manifest;

    if let Err(e) = m.check_compatible(&CONTRACT_VERSION) {
        r.warnings.push(format!("package {}: {e}", m.package.id));
    }
    if let Some(l) = launch
        && l.package_id != m.package.id
    {
        r.warnings.push(format!("launcher says package `{}`, manifest says `{}`", l.package_id, m.package.id));
    }
    if let Some(exe) = exe
        && !package.is_entrypoint(exe)
    {
        r.warnings.push(format!(
            "running {} but the manifest's entrypoint is {:?}",
            exe.display(),
            m.entrypoint_for_current_platform()
        ));
    }
    if m.capabilities.save_namespace != compiled_namespace {
        r.warnings.push(format!(
            "manifest save_namespace `{}` differs from the game's `{compiled_namespace}`; using the manifest's",
            m.capabilities.save_namespace
        ));
    }
    r.namespace = m.capabilities.save_namespace.clone();

    // No assets folder is fine for games that need none; `--self-check` reports required assets.
    let assets = package.root.join(ASSETS_DIR);
    if assets.is_dir() {
        r.asset_root = Some(absolute(&assets));
    }
    r.package = Some(package);
    r
}

/// Make a path absolute without resolving symlinks (no `canonicalize`, which yields
/// `\\?\` paths on Windows).
fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const MANIFEST: &str = r#"
[package]
id = "org.couchbonbon.test"
version = "0.1.0"
name = "Test"
runtime_version_req = "^0.1"
[entrypoint]
windows = "bin/test.exe"
linux = "bin/test"
[capabilities]
players = { min = 1, max = 2 }
save_namespace = "test_game"
"#;

    fn make_package(dir: &Path, with_assets: bool) -> PathBuf {
        let root = dir.join("pkg");
        fs::create_dir_all(root.join("bin")).unwrap();
        if with_assets {
            fs::create_dir_all(root.join(ASSETS_DIR)).unwrap();
        }
        fs::write(root.join("manifest.toml"), MANIFEST).unwrap();
        root
    }

    fn exe_in(root: &Path) -> PathBuf {
        root.join("bin").join(if cfg!(windows) { "test.exe" } else { "test" })
    }

    #[test]
    fn standalone_without_package_uses_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let r = resolve(None, Some(&dir.path().join("game")), "mine");
        assert!(r.package.is_none() && r.asset_root.is_none());
        assert_eq!(r.namespace, "mine");
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn package_next_to_exe_sets_asset_root_and_namespace() {
        let dir = tempfile::tempdir().unwrap();
        let root = make_package(dir.path(), true);
        let r = resolve(None, Some(&exe_in(&root)), "test_game");
        assert_eq!(r.asset_root.as_deref(), Some(root.join(ASSETS_DIR).as_path()));
        assert!(r.asset_root.unwrap().is_absolute());
        assert_eq!(r.namespace, "test_game");
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn manifest_namespace_wins_with_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let root = make_package(dir.path(), true);
        let r = resolve(None, Some(&exe_in(&root)), "other");
        assert_eq!(r.namespace, "test_game");
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn wrong_exe_warns_and_a_missing_assets_folder_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = make_package(dir.path(), false);
        let r = resolve(None, Some(&root.join("bin").join("renamed")), "test_game");
        assert!(r.package.is_some() && r.asset_root.is_none());
        assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
        assert!(r.warnings[0].contains("entrypoint"));
    }

    #[test]
    fn launch_context_package_dir_takes_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let root = make_package(dir.path(), true);
        let launch = LaunchContext {
            contract_version: CONTRACT_VERSION,
            package_id: "org.couchbonbon.other".into(),
            package_dir: root.clone(),
            comfort_path: dir.path().join("comfort.toml"),
            save_dir: dir.path().join("saves"),
            monitor: None,
            launcher_pid: None,
        };
        // The executable is somewhere unrelated, e.g. a debugger copy.
        let r = resolve(Some(&launch), Some(&exe_in(&root)), "test_game");
        assert!(r.package.is_some());
        assert!(r.warnings.iter().any(|w| w.contains("launcher says")), "{:?}", r.warnings);
    }

    #[test]
    fn broken_manifest_is_a_warning_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let root = make_package(dir.path(), true);
        fs::write(root.join("manifest.toml"), "not toml [").unwrap();
        let r = resolve(None, Some(&exe_in(&root)), "test_game");
        assert!(r.package.is_none() && r.asset_root.is_none());
        assert_eq!(r.namespace, "test_game");
        assert_eq!(r.warnings.len(), 1);
    }
}
