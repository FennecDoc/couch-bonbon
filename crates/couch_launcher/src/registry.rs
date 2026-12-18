//! Finding game packages on disk (no Bevy).
//!
//! The launcher looks in two places (D-012): `games/` next to its own executable
//! (bundled) and the user packages folder. Every folder with a `manifest.toml` becomes an
//! entry, and so does every `.couch` file (unpacked into the cache by [`crate::unpack`]).
//! Broken and incompatible packages are kept, with a reason, so they can be shown
//! greyed out instead of silently disappearing.

use std::path::{Path, PathBuf};

use couch_contract::{CONTRACT_VERSION, ContractError, Mismatch, Package};
use semver::Version;

use crate::unpack;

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
    Incompatible {
        needs: String,
        /// `true`: needs a newer Couch Bonbon; `false`: made for an older one.
        newer: bool,
    },
    /// Can't be started: unreadable manifest, no entrypoint for this platform, missing exe.
    Broken {
        reason: String,
    },
    /// A new or changed `.couch` file that is being unpacked.
    Unpacking,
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
    /// The `.couch` file this entry comes from, if any (`dir` is then its unpacked copy).
    pub archive: Option<PathBuf>,
}

impl GameEntry {
    pub fn is_ready(&self) -> bool {
        self.status == Status::Ready
    }

    /// Short reason shown under a greyed-out card.
    pub fn status_text(&self) -> Option<String> {
        match &self.status {
            Status::Ready => None,
            Status::Incompatible { needs, newer: true } => {
                Some(format!("Needs a newer Couch Bonbon (runtime {needs}, this is {CONTRACT_VERSION})"))
            }
            Status::Incompatible { needs, newer: false } => {
                Some(format!("Made for an older Couch Bonbon (runtime {needs}, this is {CONTRACT_VERSION})"))
            }
            Status::Broken { reason } => Some(format!("Can't start: {reason}")),
            Status::Unpacking => Some("Getting ready\u{2026} (unpacking the game file)".into()),
        }
    }
}

/// Folders to scan, in priority order for display.
#[derive(Clone, Debug)]
pub struct ScanRoots {
    pub bundled: Option<PathBuf>,
    pub user: Option<PathBuf>,
    /// Where `.couch` files are unpacked (`None`: `.couch` files are ignored).
    pub unpacked: Option<PathBuf>,
}

impl ScanRoots {
    /// `games/` beside the launcher executable, the user packages folder, and the cache
    /// folder `.couch` files are unpacked into.
    pub fn discover(launcher_exe: Option<&Path>, user_packages: Option<PathBuf>, unpacked: Option<PathBuf>) -> Self {
        Self {
            bundled: launcher_exe.and_then(Path::parent).map(|d| d.join(BUNDLED_DIR)),
            user: user_packages,
            unpacked,
        }
    }

    pub fn describe(&self) -> Vec<String> {
        [&self.bundled, &self.user].into_iter().flatten().map(|p| p.display().to_string()).collect()
    }
}

/// Inspect one package folder against this launcher's contract.
pub fn inspect(dir: &Path, source: Source) -> GameEntry {
    inspect_for(dir, source, &CONTRACT_VERSION)
}

/// Inspect one package folder against `contract` (tests use other versions).
pub fn inspect_for(dir: &Path, source: Source, contract: &Version) -> GameEntry {
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut entry = GameEntry {
        id: folder.clone(),
        title: folder,
        dir: dir.to_path_buf(),
        source,
        status: Status::Ready,
        package: None,
        warnings: Vec::new(),
        archive: None,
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
    if let Err(mismatch) = m.compatibility(contract) {
        entry.status = Status::Incompatible {
            needs: m.package.runtime_version_req.to_string(),
            newer: mismatch == Mismatch::NeedsNewer,
        };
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

fn scan_dir(root: &Path, source: Source, contract: &Version, out: &mut Vec<GameEntry>) {
    let Ok(read) = std::fs::read_dir(root) else { return };
    let mut dirs: Vec<PathBuf> =
        read.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join(MANIFEST_FILE).is_file()).collect();
    dirs.sort();
    out.extend(dirs.iter().map(|d| inspect_for(d, source, contract)));
}

/// Scan both roots. When two packages share an id, one entry is kept: a ready one beats a
/// broken one, then the higher version, then the user-installed copy.
pub fn scan(roots: &ScanRoots) -> Vec<GameEntry> {
    scan_for(roots, &CONTRACT_VERSION)
}

/// [`scan`] against `contract` (tests use other versions).
pub fn scan_for(roots: &ScanRoots, contract: &Version) -> Vec<GameEntry> {
    dedup(scan_all_for(roots, contract))
}

/// Every copy of every game, before duplicates are merged (the install check needs them all).
pub fn scan_all(roots: &ScanRoots) -> Vec<GameEntry> {
    scan_all_for(roots, &CONTRACT_VERSION)
}

/// [`scan_all`] against `contract`.
pub fn scan_all_for(roots: &ScanRoots, contract: &Version) -> Vec<GameEntry> {
    let mut all = Vec::new();
    if let Some(b) = &roots.bundled {
        scan_dir(b, Source::Bundled, contract, &mut all);
    }
    if let Some(u) = &roots.user {
        scan_dir(u, Source::User, contract, &mut all);
    }
    if let Some(unpacked) = &roots.unpacked {
        scan_archives(roots, unpacked, contract, &mut all);
    }
    all
}

/// [`scan`], plus whether any `.couch` file is waiting to be unpacked, including one hidden
/// behind a working copy of the same game (an update being installed, Phase 8).
pub fn scan_with_pending(roots: &ScanRoots) -> (Vec<GameEntry>, bool) {
    let all = scan_all(roots);
    let pending = has_pending_archives(&all);
    (dedup(all), pending)
}

/// Keep one entry per id (see [`scan`]).
fn dedup(all: Vec<GameEntry>) -> Vec<GameEntry> {
    let mut kept: Vec<GameEntry> = Vec::new();
    for entry in all {
        match kept.iter().position(|k| k.id == entry.id) {
            None => kept.push(entry),
            Some(i) => {
                let (winner, loser) =
                    if prefer(&entry, &kept[i]) { (entry, kept[i].clone()) } else { (kept[i].clone(), entry) };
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

/// One entry per `.couch` file: its unpacked copy, a failure, or "getting ready".
fn scan_archives(roots: &ScanRoots, unpacked: &Path, contract: &Version, out: &mut Vec<GameEntry>) {
    let index = unpack::Index::load(unpacked);
    for a in unpack::find_archives(roots) {
        let mut entry = match unpack::classify(&a, &index, unpacked) {
            unpack::State::Ready(dir) => inspect_for(&dir, a.source, contract),
            other => {
                // Title from the manifest inside (cheap: no hashing, no unpacking).
                let peek = couch_archive::inspect(&a.path, &couch_archive::Limits::default()).ok();
                let stem = a.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                GameEntry {
                    id: peek.as_ref().map_or(stem.clone(), |s| s.manifest.package.id.clone()),
                    title: peek.as_ref().map_or(stem, |s| s.manifest.package.name.clone()),
                    dir: a.path.clone(),
                    source: a.source,
                    status: match other {
                        unpack::State::Failed(reason) => Status::Broken { reason },
                        _ => Status::Unpacking,
                    },
                    package: None,
                    warnings: Vec::new(),
                    archive: None,
                }
            }
        };
        entry.archive = Some(a.path);
        out.push(entry);
    }
}

/// Whether there is work for the unpack worker.
pub fn has_pending_archives(entries: &[GameEntry]) -> bool {
    entries.iter().any(|e| e.status == Status::Unpacking)
}

fn prefer(a: &GameEntry, b: &GameEntry) -> bool {
    // Ready first, then the higher version; on a tie a folder beats a .couch copy (it is
    // what a developer is editing), then the user-installed copy.
    let rank = |e: &GameEntry| {
        (
            e.is_ready(),
            e.package.as_ref().map(|p| p.manifest.package.version.clone()),
            e.archive.is_none(),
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
    fn launch_preflight_rereads_the_package() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = make(tmp.path(), "g", &manifest("org.test.g", "1.0.0", "^0.1"), true);
        let package = couch_contract::Package::load(&dir).unwrap();
        assert!(crate::supervisor::preflight(&package).is_ok());
        // Changed on disk after the scan: now wants a future contract.
        std::fs::write(dir.join(MANIFEST_FILE), manifest("org.test.g", "1.0.0", "^9.0")).unwrap();
        assert_eq!(crate::supervisor::preflight(&package).unwrap_err(), "it needs a newer Couch Bonbon");
        // Program file removed after the scan.
        std::fs::write(dir.join(MANIFEST_FILE), manifest("org.test.g", "1.0.0", "^0.1")).unwrap();
        std::fs::remove_file(dir.join(if cfg!(windows) { "bin/game.exe" } else { "bin/game" })).unwrap();
        assert!(crate::supervisor::preflight(&package).unwrap_err().contains("program file is missing"));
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
        let list = scan(&ScanRoots { bundled: Some(games), user: None, unpacked: None });
        assert_eq!(list.len(), 4);
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert!(by("org.test.good").is_ready());
        assert!(by("org.test.good").warnings.iter().any(|w| w.contains("hero.png")), "missing art is a warning");
        assert!(matches!(by("org.test.future").status, Status::Incompatible { newer: true, .. }));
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
        let list = scan(&ScanRoots { bundled: Some(bundled), user: Some(user), unpacked: None });
        assert_eq!(list.len(), 3);
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert_eq!(by("org.test.a").source, Source::User, "newer user copy wins");
        assert_eq!(by("org.test.b").source, Source::Bundled, "newer bundled copy wins");
        assert!(by("org.test.c").is_ready(), "a working copy beats a broken newer one");
        assert!(by("org.test.a").warnings.iter().any(|w| w.contains("two copies")));
    }

    #[test]
    fn couch_files_show_up_and_folders_win_ties() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("packages");
        let unpacked = tmp.path().join("unpacked");
        // Packed copies of org.test.a 1.0.0 and org.test.b 2.0.0.
        for (id, version) in [("org.test.a", "1.0.0"), ("org.test.b", "2.0.0")] {
            let src = make(&tmp.path().join("src"), id, &manifest(id, version, "^0.1"), true);
            std::fs::write(src.join("bin").join(if cfg!(windows) { "game" } else { "game.exe" }), b"").unwrap();
            std::fs::create_dir_all(&user).unwrap();
            couch_archive::pack_dir(&src, &user.join(format!("{id}.couch"))).unwrap();
        }
        // Folder copies: a at the same version (folder wins), b older (archive wins).
        make(&user, "a", &manifest("org.test.a", "1.0.0", "^0.1"), true);
        make(&user, "b", &manifest("org.test.b", "1.0.0", "^0.1"), true);
        let roots = ScanRoots { bundled: None, user: Some(user), unpacked: Some(unpacked.clone()) };

        let before = scan(&roots);
        assert!(has_pending_archives(&before) || before.iter().all(|e| e.archive.is_none()));
        crate::unpack::process(&roots, &unpacked, &couch_archive::Limits::default());
        let list = scan(&roots);
        assert_eq!(list.len(), 2);
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert!(by("org.test.a").archive.is_none(), "same version: the folder wins");
        assert!(by("org.test.b").archive.is_some(), "newer .couch wins");
        assert!(by("org.test.b").is_ready());
        assert!(by("org.test.b").dir.starts_with(&unpacked));
    }

    #[test]
    fn pending_couch_files_show_as_getting_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("packages");
        let src = make(&tmp.path().join("src"), "c", &manifest("org.test.c", "1.0.0", "^0.1"), true);
        std::fs::write(src.join("bin").join(if cfg!(windows) { "game" } else { "game.exe" }), b"").unwrap();
        std::fs::create_dir_all(&user).unwrap();
        couch_archive::pack_dir(&src, &user.join("c.couch")).unwrap();
        let roots = ScanRoots { bundled: None, user: Some(user), unpacked: Some(tmp.path().join("u")) };
        let list = scan(&roots);
        assert_eq!(list[0].status, Status::Unpacking);
        assert_eq!(list[0].title, "Game org.test.c", "title read from the archive");
        assert!(has_pending_archives(&list));
    }

    #[test]
    fn an_update_hidden_behind_the_working_copy_still_counts_as_pending() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("packages");
        let unpacked = tmp.path().join("u");
        std::fs::create_dir_all(&user).unwrap();
        for version in ["1.0.0", "1.2.0"] {
            let src =
                make(&tmp.path().join(format!("src-{version}")), "d", &manifest("org.test.d", version, "^0.1"), true);
            std::fs::write(src.join("bin").join(if cfg!(windows) { "game" } else { "game.exe" }), b"").unwrap();
            couch_archive::pack_dir(&src, &user.join(format!("d-{version}.couch"))).unwrap();
            if version == "1.0.0" {
                let roots = ScanRoots { bundled: None, user: Some(user.clone()), unpacked: Some(unpacked.clone()) };
                crate::unpack::process(&roots, &unpacked, &couch_archive::Limits::default());
            }
        }
        let roots = ScanRoots { bundled: None, user: Some(user), unpacked: Some(unpacked) };
        let (shown, pending) = scan_with_pending(&roots);
        // The library shows the working 1.0.0 ...
        assert_eq!(shown.len(), 1);
        assert!(shown[0].is_ready());
        assert!(!has_pending_archives(&shown));
        // ... but the new 1.2.0 still has to be unpacked.
        assert!(pending);
    }

    #[test]
    fn version_gate_at_scan() {
        let tmp = tempfile::tempdir().unwrap();
        let games = tmp.path().join("games");
        make(&games, "cur", &manifest("org.test.cur", "1.0.0", "^0.1"), true);
        make(&games, "range", &manifest("org.test.range", "1.0.0", ">=0.1, <0.3"), true);
        make(&games, "new", &manifest("org.test.new", "1.0.0", "^0.3"), true);
        let roots = ScanRoots { bundled: Some(games), user: None, unpacked: None };
        // As if this launcher were contract 0.2.0.
        let list = scan_for(&roots, &Version::new(0, 2, 0));
        let by = |id: &str| list.iter().find(|e| e.id == id).unwrap();
        assert_eq!(by("org.test.cur").status, Status::Incompatible { needs: "^0.1".into(), newer: false });
        assert!(by("org.test.cur").status_text().unwrap().starts_with("Made for an older Couch Bonbon"));
        assert!(by("org.test.range").is_ready());
        assert_eq!(by("org.test.new").status, Status::Incompatible { needs: "^0.3".into(), newer: true });
        assert!(by("org.test.new").status_text().unwrap().starts_with("Needs a newer Couch Bonbon"));
    }

    #[test]
    fn missing_folders_are_fine() {
        let list = scan(&ScanRoots { bundled: Some("/no/such/dir".into()), user: None, unpacked: None });
        assert!(list.is_empty());
    }
}
