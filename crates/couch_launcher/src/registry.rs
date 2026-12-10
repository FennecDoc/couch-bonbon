//! Finding game packages on disk (no Bevy).
//!
//! The launcher looks in two places (D-012): `games/` next to its own executable
//! (bundled) and the user packages folder. Every folder with a `manifest.toml` becomes an
//! entry. Broken and incompatible packages are kept, with a reason, so they can be shown
//! greyed out instead of silently disappearing.

use std::path::{Path, PathBuf};

use couch_contract::{CONTRACT_VERSION, ContractError, Package};

pub const MANIFEST_FILE: &str = "manifest.toml";
pub const BUNDLED_DIR: &str = "games";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Bundled,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    /// Needs a different runtime contract than this launcher provides.
    Incompatible { needs: String },
    /// Can't be started: unreadable manifest, no entrypoint for this platform, missing exe.
    Broken { reason: String },
}

#[derive(Clone, Debug)]
pub struct GameEntry {
    /// Package id, or the folder name when the manifest can't be read.
    pub id: String,
    pub title: String,
    pub dir: PathBuf,
    pub source: Source,
    pub status: Status,
    pub package: Option<Package>,
    /// Non-fatal problems (missing art, duplicates), for the log.
    pub warnings: Vec<String>,
}

impl GameEntry {
    pub fn is_ready(&self) -> bool {
        self.status == Status::Ready
    }

    /// Short reason shown under a greyed-out card.
    pub fn status_text(&self) -> Option<String> {
        match &self.status {
            Status::Ready => None,
            Status::Incompatible { needs } => {
                Some(format!("Needs a newer Couch Bonbon (runtime {needs}, this is {CONTRACT_VERSION})"))
            }
            Status::Broken { reason } => Some(format!("Can't start: {reason}")),
        }
    }
}

/// Folders to scan, in priority order for display.
#[derive(Clone, Debug)]
pub struct ScanRoots {
    pub bundled: Option<PathBuf>,
    pub user: Option<PathBuf>,
}

impl ScanRoots {
    /// `games/` beside the launcher executable, and the user packages folder.
    pub fn discover(launcher_exe: Option<&Path>, user_packages: Option<PathBuf>) -> Self {
        Self { bundled: launcher_exe.and_then(Path::parent).map(|d| d.join(BUNDLED_DIR)), user: user_packages }
    }

    pub fn describe(&self) -> Vec<String> {
        [&self.bundled, &self.user].into_iter().flatten().map(|p| p.display().to_string()).collect()
    }
}

/// Inspect one package folder.
pub fn inspect(dir: &Path, source: Source) -> GameEntry {
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut entry = GameEntry {
        id: folder.clone(),
        title: folder,
        dir: dir.to_path_buf(),
        source,
        status: Status::Ready,
        package: None,
        warnings: Vec::new(),
    };
    let package = match Package::load(dir) {
        Ok(p) => p,
        Err(e) => {
            entry.status = Status::Broken {
                reason: match e {
                    ContractError::InvalidManifest(m) => format!("invalid manifest ({m})"),
                    other => other.to_string(),
                },
            };
            return entry;
        }
    };
    let m = &package.manifest;
    entry.id = m.package.id.clone();
    entry.title = m.package.name.clone();
    if let Err(ContractError::Incompatible { required, .. }) = m.check_compatible(&CONTRACT_VERSION) {
        entry.status = Status::Incompatible { needs: required };
    } else if m.entrypoint_for_current_platform().is_none() {
        entry.status = Status::Broken { reason: "no version for this computer's operating system".into() };
    } else {
        let missing = package.missing_files();
        let exe = m.entrypoint_for_current_platform().unwrap_or_default();
        if missing.iter().any(|f| f == exe) {
            entry.status = Status::Broken { reason: format!("program file {exe} is missing") };
        }
        for f in missing.iter().filter(|f| *f != exe) {
            entry.warnings.push(format!("{}: {f} is missing (a placeholder is shown)", entry.id));
        }
    }
    entry.package = Some(package);
    entry
}

fn scan_dir(root: &Path, source: Source, out: &mut Vec<GameEntry>) {
    let Ok(read) = std::fs::read_dir(root) else { return };
    let mut dirs: Vec<PathBuf> =
        read.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join(MANIFEST_FILE).is_file()).collect();
    dirs.sort();
    out.extend(dirs.iter().map(|d| inspect(d, source)));
}

/// Scan both roots. When two packages share an id, one entry is kept: a ready one beats a
/// broken one, then the higher version, then the user-installed copy.
pub fn scan(roots: &ScanRoots) -> Vec<GameEntry> {
    let mut all = Vec::new();
    if let Some(b) = &roots.bundled {
        scan_dir(b, Source::Bundled, &mut all);
    }
    if let Some(u) = &roots.user {
        scan_dir(u, Source::User, &mut all);
    }
    let mut kept: Vec<GameEntry> = Vec::new();
    for entry in all {
        match kept.iter().position(|k| k.id == entry.id) {
            None => kept.push(entry),
            Some(i) => {
                let (winner, loser) = if prefer(&entry, &kept[i]) { (entry, kept[i].clone()) } else { (kept[i].clone(), entry) };
                let mut winner = winner;
                winner.warnings.push(format!(
                    "{}: two copies found; using {} and ignoring {}",
                    winner.id,
                    winner.dir.display(),
                    loser.dir.display()
                ));
                kept[i] = winner;
            }
        }
    }
    kept
}

fn prefer(a: &GameEntry, b: &GameEntry) -> bool {
    let rank = |e: &GameEntry| {
        (
            e.is_ready(),
            e.package.as_ref().map(|p| p.manifest.package.version.clone()),
            e.source == Source::User,
        )
    };
    rank(a) > rank(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, version: &str, req: &str) -> String {
        format!(
            r#"[package]
id = "{id}"
version = "{version}"
name = "Game {id}"
synopsis = "A test game."
runtime_version_req = "{req}"

[entrypoint]
windows = "bin/game.exe"
linux = "bin/game"

[media]
hero = "metadata/hero.png"

[capabilities]
players = {{ min = 1, max = 2 }}
save_namespace = "game"
"#
        )
    }

    fn make(root: &Path, folder: &str, manifest_text: &str, with_exe: bool) -> PathBuf {
        let dir = root.join(folder);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join(MANIFEST_FILE), manifest_text).unwrap();
        if with_exe {
            let exe = if cfg!(windows) { "bin/game.exe" } else { "bin/game" };
            std::fs::write(dir.join(exe), b"").unwrap();
        }
        dir
    }

    #[test]
    fn classifies_packages() {
        let tmp = tempfile::tempdir().unwrap();
        let games = tmp.path().join("games");
        make(&games, "good", &manifest("org.test.good", "1.0.0", "^0.1"), true);
        make(&games, "future", &manifest("org.test.future", "1.0.0", "^9.0"), true);
        make(&games, "noexe", &manifest("org.test.noexe", "1.0.0", "^0.1"), false);
        make(&games, "garbage", "this is not toml [", true);
        std::fs::create_dir_all(games.join("not_a_package")).unwrap();
        let list = scan(&ScanRoots { bundled: Some(games), user: None });
        assert_eq!(list.len(), 4);
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert!(by("org.test.good").is_ready());
        assert!(by("org.test.good").warnings.iter().any(|w| w.contains("hero.png")), "missing art is a warning");
        assert!(matches!(by("org.test.future").status, Status::Incompatible { .. }));
        assert!(by("org.test.future").status_text().unwrap().contains("^9.0"));
        assert!(matches!(&by("org.test.noexe").status, Status::Broken { reason } if reason.contains("missing")));
        assert!(matches!(by("garbage").status, Status::Broken { .. }));
        assert_eq!(by("garbage").title, "garbage");
    }

    #[test]
    fn duplicates_keep_the_best_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = tmp.path().join("games");
        let user = tmp.path().join("packages");
        make(&bundled, "a", &manifest("org.test.a", "1.0.0", "^0.1"), true);
        make(&user, "a", &manifest("org.test.a", "1.1.0", "^0.1"), true);
        make(&bundled, "b", &manifest("org.test.b", "2.0.0", "^0.1"), true);
        make(&user, "b", &manifest("org.test.b", "1.0.0", "^0.1"), true);
        make(&bundled, "c", &manifest("org.test.c", "1.0.0", "^0.1"), true);
        make(&user, "c", &manifest("org.test.c", "3.0.0", "^0.1"), false);
        let list = scan(&ScanRoots { bundled: Some(bundled), user: Some(user) });
        assert_eq!(list.len(), 3);
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert_eq!(by("org.test.a").source, Source::User, "newer user copy wins");
        assert_eq!(by("org.test.b").source, Source::Bundled, "newer bundled copy wins");
        assert!(by("org.test.c").is_ready(), "a working copy beats a broken newer one");
        assert!(by("org.test.a").warnings.iter().any(|w| w.contains("two copies")));
    }

    #[test]
    fn missing_folders_are_fine() {
        let list = scan(&ScanRoots { bundled: Some("/no/such/dir".into()), user: None });
        assert!(list.is_empty());
    }
}
