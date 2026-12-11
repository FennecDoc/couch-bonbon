//! `manifest.toml`: the contract each game package declares to the launcher.

use std::path::{Path, PathBuf};

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

use crate::error::ContractError;

pub const MANIFEST_FILE: &str = "manifest.toml";
pub const MAX_PLAYERS: u8 = 8;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub package: PackageInfo,
    pub entrypoint: Entrypoint,
    #[serde(default)]
    pub media: Media,
    pub capabilities: Capabilities,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PackageInfo {
    /// Reverse-DNS identifier, e.g. `org.couchbonbon.spacewar`.
    pub id: String,
    pub version: Version,
    pub name: String,
    #[serde(default)]
    pub synopsis: String,
    /// Requirement on [`crate::CONTRACT_VERSION`].
    pub runtime_version_req: VersionReq,
}

/// Per-platform executable paths, relative to the package root (D-013).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Entrypoint {
    pub windows: Option<String>,
    pub linux: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub hero: Option<String>,
    pub icon: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    pub players: Players,
    #[serde(default)]
    pub supported_controllers: Vec<String>,
    /// Folder name for this game's saves (`[a-z0-9_-]+`).
    pub save_namespace: String,
    /// Optional badge for the launcher ("60 FPS").
    #[serde(default)]
    pub target_fps: Option<u32>,
    /// Game performs its own player assignment instead of the shared join screen (D-009).
    #[serde(default)]
    pub custom_player_assignment: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Players {
    pub min: u8,
    pub max: u8,
}

/// Check that `p` is a safe path relative to a package root: non-empty, not absolute,
/// no drive letters / UNC prefixes, and no `..` or `.` components.
pub fn validate_relative_path(p: &str) -> Result<(), String> {
    if p.trim().is_empty() {
        return Err("path is empty".into());
    }
    if p.starts_with('/') || p.starts_with('\\') {
        return Err(format!("`{p}` must be relative"));
    }
    if p.len() >= 2 && p.as_bytes()[1] == b':' {
        return Err(format!("`{p}` must not contain a drive letter"));
    }
    if p.contains('\0') {
        return Err(format!("`{p}` contains a NUL byte"));
    }
    for comp in p.split(['/', '\\']) {
        match comp {
            "" => return Err(format!("`{p}` contains an empty path component")),
            "." | ".." => return Err(format!("`{p}` must not contain `.` or `..`")),
            _ => {}
        }
    }
    Ok(())
}

fn is_valid_namespace(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn is_valid_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 2
        && s.len() <= 128
        && parts.iter().all(|p| {
            !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        })
}

impl Manifest {
    pub fn from_toml_str(s: &str) -> Result<Self, ContractError> {
        let m: Manifest = toml::from_str(s).map_err(|e| ContractError::InvalidManifest(e.message().to_string()))?;
        m.validate()?;
        Ok(m)
    }

    /// Structural validation (independent of the running platform/contract version).
    pub fn validate(&self) -> Result<(), ContractError> {
        let bad = |m: String| Err(ContractError::InvalidManifest(m));
        if !is_valid_id(&self.package.id) {
            return bad(format!(
                "package.id `{}` must be reverse-DNS, lowercase (e.g. org.example.game)",
                self.package.id
            ));
        }
        if self.package.name.trim().is_empty() {
            return bad("package.name must not be empty".into());
        }
        if self.entrypoint.windows.is_none() && self.entrypoint.linux.is_none() {
            return bad("entrypoint needs at least one of `windows` or `linux`".into());
        }
        for (field, path) in [
            ("entrypoint.windows", &self.entrypoint.windows),
            ("entrypoint.linux", &self.entrypoint.linux),
            ("media.hero", &self.media.hero),
            ("media.icon", &self.media.icon),
        ] {
            if let Some(p) = path
                && let Err(e) = validate_relative_path(p)
            {
                return bad(format!("{field}: {e}"));
            }
        }
        if !is_valid_namespace(&self.capabilities.save_namespace) {
            return bad(format!(
                "capabilities.save_namespace `{}` must match [a-z0-9_-]+ (max 64 chars)",
                self.capabilities.save_namespace
            ));
        }
        let Players { min, max } = self.capabilities.players;
        if min == 0 || min > max || max > MAX_PLAYERS {
            return bad(format!("capabilities.players must satisfy 1 <= min <= max <= {MAX_PLAYERS}"));
        }
        Ok(())
    }

    /// Whether this package can run against the given contract version.
    pub fn is_compatible_with(&self, contract: &Version) -> bool {
        self.package.runtime_version_req.matches(contract)
    }

    pub fn check_compatible(&self, contract: &Version) -> Result<(), ContractError> {
        if self.is_compatible_with(contract) {
            Ok(())
        } else {
            Err(ContractError::Incompatible {
                required: self.package.runtime_version_req.to_string(),
                provided: contract.to_string(),
            })
        }
    }

    /// Why this package can't run against `contract`, or `Ok` if it can.
    pub fn compatibility(&self, contract: &Version) -> Result<(), Mismatch> {
        if self.is_compatible_with(contract) {
            Ok(())
        } else {
            Err(mismatch(&self.package.runtime_version_req, contract))
        }
    }

    /// Entrypoint for the platform this code was compiled for.
    pub fn entrypoint_for_current_platform(&self) -> Option<&str> {
        if cfg!(windows) { self.entrypoint.windows.as_deref() } else { self.entrypoint.linux.as_deref() }
    }
}

/// Which way a version requirement misses a contract version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// The package needs a newer launcher/runtime than this one.
    NeedsNewer,
    /// The package was made for an older launcher/runtime.
    NeedsOlder,
}

/// For a requirement that doesn't match `v`: if any of its lower bounds is above `v`, the
/// package needs something newer; otherwise its upper bound excludes `v` (made for older).
pub fn mismatch(req: &VersionReq, v: &Version) -> Mismatch {
    use semver::Op;
    let base = Version::new(v.major, v.minor, v.patch);
    let newer = req.comparators.iter().any(|c| {
        let has_lower = matches!(c.op, Op::Exact | Op::Greater | Op::GreaterEq | Op::Tilde | Op::Caret | Op::Wildcard);
        let lower = Version::new(c.major, c.minor.unwrap_or(0), c.patch.unwrap_or(0));
        has_lower && (lower > base || (c.op == Op::Greater && lower == base))
    });
    if newer { Mismatch::NeedsNewer } else { Mismatch::NeedsOlder }
}

/// A manifest together with the directory it was loaded from.
#[derive(Clone, Debug)]
pub struct Package {
    pub root: PathBuf,
    pub manifest: Manifest,
}

impl Package {
    pub fn load(root: &Path) -> Result<Self, ContractError> {
        let path = root.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&path).map_err(|e| ContractError::io(&path, e))?;
        let manifest = Manifest::from_toml_str(&text)?;
        Ok(Self { root: root.to_path_buf(), manifest })
    }

    /// Resolve a validated relative path against the package root.
    pub fn resolve(&self, rel: &str) -> PathBuf {
        rel.split(['/', '\\']).fold(self.root.clone(), |acc, c| acc.join(c))
    }

    pub fn executable(&self) -> Option<PathBuf> {
        self.manifest.entrypoint_for_current_platform().map(|p| self.resolve(p))
    }
}

/// Find the package that contains a running executable: the directory holding
/// `manifest.toml`, searched in the executable's own folder and its parent (packages put
/// binaries in `bin/`). The path is not canonicalised, so Windows paths stay in their
/// ordinary form.
pub fn find_package_root(exe: &Path) -> Option<PathBuf> {
    let exe_dir = exe.parent()?;
    [Some(exe_dir), exe_dir.parent()]
        .into_iter()
        .flatten()
        .find(|d| d.join(MANIFEST_FILE).is_file())
        .map(Path::to_path_buf)
}

impl Package {
    /// Whether `exe` is this package's entrypoint for the current platform (compared by
    /// path components, so `bin/game.exe` matches `<root>\\bin\\game.exe`).
    pub fn is_entrypoint(&self, exe: &Path) -> bool {
        let Some(expected) = self.executable() else { return false };
        let norm = |p: &Path| -> Vec<String> {
            p.components()
                .filter(|c| !matches!(c, std::path::Component::CurDir))
                .map(|c| {
                    let s = c.as_os_str().to_string_lossy().to_string();
                    if cfg!(windows) { s.to_ascii_lowercase() } else { s }
                })
                .collect()
        };
        norm(&expected) == norm(exe)
    }

    /// Paths referenced by the manifest that must exist in the package.
    pub fn missing_files(&self) -> Vec<String> {
        let m = &self.manifest;
        [m.entrypoint_for_current_platform(), m.media.hero.as_deref(), m.media.icon.as_deref()]
            .into_iter()
            .flatten()
            .filter(|rel| !self.resolve(rel).is_file())
            .map(str::to_string)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const EXAMPLE: &str = r#"
[package]
id = "org.couchbonbon.spacewar"
version = "1.0.4"
name = "Deep Space TV"
synopsis = "A fast-paced local arcade space combat game."
runtime_version_req = ">=0.1.0, <0.2.0"

[entrypoint]
windows = "bin/spacewar.exe"
linux = "bin/spacewar"

[media]
hero = "metadata/cover_hero.png"
icon = "metadata/icon.png"

[capabilities]
players = { min = 1, max = 2 }
supported_controllers = ["DualSense", "SwitchPro", "GenericGamepad"]
save_namespace = "spacewar"
target_fps = 60
"#;

    #[test]
    fn parses_example() {
        let m = Manifest::from_toml_str(EXAMPLE).unwrap();
        assert_eq!(m.package.id, "org.couchbonbon.spacewar");
        assert_eq!(m.capabilities.players, Players { min: 1, max: 2 });
        assert!(m.is_compatible_with(&crate::CONTRACT_VERSION));
        assert!(!m.is_compatible_with(&Version::new(0, 2, 0)));
        assert!(m.check_compatible(&Version::new(1, 0, 0)).is_err());
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        for bad in
            ["../evil", "bin/../../x", "/usr/bin/x", "\\\\server\\share\\x", "C:\\x.exe", "c:x", "", "bin//x", "./bin"]
        {
            assert!(validate_relative_path(bad).is_err(), "{bad:?} should be rejected");
        }
        for ok in ["bin/game", "bin\\game.exe", "metadata/icon.png", "a..b/c"] {
            assert!(validate_relative_path(ok).is_ok(), "{ok:?} should be accepted");
        }
    }

    #[test]
    fn rejects_bad_fields() {
        let cases = [
            EXAMPLE.replace("bin/spacewar.exe", "../spacewar.exe"),
            EXAMPLE.replace("save_namespace = \"spacewar\"", "save_namespace = \"../x\""),
            EXAMPLE.replace("save_namespace = \"spacewar\"", "save_namespace = \"Space War\""),
            EXAMPLE.replace("org.couchbonbon.spacewar", "spacewar"),
            EXAMPLE.replace("{ min = 1, max = 2 }", "{ min = 0, max = 2 }"),
            EXAMPLE.replace("{ min = 1, max = 2 }", "{ min = 3, max = 2 }"),
            EXAMPLE.replace("windows = \"bin/spacewar.exe\"\nlinux = \"bin/spacewar\"", ""),
            EXAMPLE.replace(">=0.1.0, <0.2.0", "not a req"),
            EXAMPLE.replace("target_fps = 60", "target_fps = 60\nunknown_key = 1"),
        ];
        for (i, c) in cases.iter().enumerate() {
            assert!(Manifest::from_toml_str(c).is_err(), "case {i} should fail");
        }
    }

    #[test]
    fn resolve_uses_native_separators() {
        let pkg = Package { root: PathBuf::from("root"), manifest: Manifest::from_toml_str(EXAMPLE).unwrap() };
        assert_eq!(pkg.resolve("bin\\x.exe"), PathBuf::from("root").join("bin").join("x.exe"));
    }

    #[test]
    fn package_load_from_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MANIFEST_FILE), EXAMPLE).unwrap();
        let pkg = Package::load(dir.path()).unwrap();
        assert!(pkg.executable().unwrap().starts_with(dir.path()));
    }

    #[test]
    fn finds_package_from_exe_in_bin_or_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pkg");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join(MANIFEST_FILE), EXAMPLE).unwrap();
        let exe = root.join("bin").join("spacewar");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(find_package_root(&exe), Some(root.clone()));
        assert_eq!(find_package_root(&root.join("spacewar")), Some(root.clone()));
        assert_eq!(find_package_root(&dir.path().join("elsewhere").join("x")), None);

        let pkg = Package::load(&root).unwrap();
        let native = if cfg!(windows) { root.join("bin").join("spacewar.exe") } else { exe.clone() };
        assert!(pkg.is_entrypoint(&native));
        assert!(!pkg.is_entrypoint(&root.join("bin").join("other")));
        // The entrypoint exists only on the current platform's side; media are missing.
        let missing = pkg.missing_files();
        assert!(missing.contains(&"metadata/cover_hero.png".to_string()));
        assert_eq!(missing.iter().any(|m| m.starts_with("bin/")), cfg!(windows));
    }

    #[test]
    fn version_matrix() {
        use Mismatch::*;
        let cases: &[(&str, &str, Option<Mismatch>)] = &[
            ("^0.1", "0.1.0", None),
            ("^0.1", "0.1.1", None),
            (">=0.1.0, <0.2.0", "0.1.1", None),
            ("^0.1", "0.1.2", None),
            ("^0.1", "0.1.3", None),
            (">=0.1.0, <0.2.0", "0.1.3", None),
            (">=0.1, <0.2", "0.1.7", None),
            ("=0.1.0", "0.1.0", None),
            ("^0.1.0-alpha.1", "0.1.0", None),
            ("^0.2", "0.1.0", Some(NeedsNewer)),
            ("^1", "0.9.0", Some(NeedsNewer)),
            (">0.1.0", "0.1.0", Some(NeedsNewer)),
            ("^0.1", "0.2.0", Some(NeedsOlder)),
            ("=0.1.0", "0.1.1", Some(NeedsOlder)),
            (">=0.1, <0.2", "0.2.0", Some(NeedsOlder)),
            ("<0.1", "0.1.0", Some(NeedsOlder)),
        ];
        for (req, v, want) in cases {
            let req = VersionReq::parse(req).unwrap();
            let v = Version::parse(v).unwrap();
            let got = if req.matches(&v) { None } else { Some(mismatch(&req, &v)) };
            assert_eq!(got, *want, "{req} vs {v}");
        }
    }

    #[test]
    fn unparseable_requirement_is_a_manifest_error() {
        let text = include_str!("../../../apps/comfort_lab/package/manifest.toml").replace("^0.1", "not a version");
        assert!(Manifest::from_toml_str(&text).is_err());
    }
}
