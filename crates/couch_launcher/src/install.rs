//! Installing and removing `.couch` games from the launcher (Phase 8; no Bevy).
//!
//! Installing puts a checked file into the packages folder; the existing background
//! unpacker ([`crate::unpack`]) does the rest. In order:
//! 1. [`assess`]: read the file's manifest without unpacking it and compare it with every
//!    copy of that game already present (bundled, developer folders, installed files).
//! 2. [`install`]: copy it in as `.installing-<id>.tmp`, check the copy again (a USB stick
//!    pulled out, a download still being written), then rename it to `<id>-<version>.couch`.
//!    The original file is never changed, moved or deleted, and nothing in it is run.
//! 3. [`settle`]: once the new copy is unpacked and ready, older files of the same game are
//!    removed. Until then the old version stays playable; if unpacking fails, it stays.
//!
//! [`remove`] deletes every installed file of a game, with its unpacked copy. Saves are
//! never touched. Bundled games and developer folders are never deleted ([`removable`]).

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use couch_archive::{Limits, Summary};
use couch_contract::{CONTRACT_VERSION, Mismatch};
use semver::Version;

use crate::{
    registry::{self, GameEntry, ScanRoots, Source, Status},
    unpack,
};

/// Prefix of the temporary file a copy is written to.
pub const PARTIAL_PREFIX: &str = ".installing-";
const CHUNK: usize = 1 << 20;

/// What installing this file would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    New,
    Update {
        from: Version,
    },
    /// The same version is installed; installing again unpacks it from scratch.
    Reinstall,
}

/// Why this file can't be installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The file is in the packages folder, `games/` or the unpack cache already.
    AlreadyInLibrary,
    /// The same or a newer version comes with Couch Bonbon.
    Bundled {
        version: Version,
    },
    /// A developer's package folder with this id, at the same or a newer version, is in use.
    DeveloperCopy {
        dir: PathBuf,
    },
    /// A newer version is installed (no downgrades: remove it first).
    Older {
        installed: Version,
    },
    Incompatible {
        needs: String,
        newer: bool,
    },
    NotForThisComputer,
    /// Damaged, unsafe, too large or an invalid manifest (plain words).
    Invalid(String),
}

/// A `.couch` file the player might install, with everything the screen shows.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: PathBuf,
    /// Size of the file itself.
    pub size: u64,
    pub id: Option<String>,
    pub title: String,
    pub version: Option<Version>,
    pub summary: Option<Summary>,
    pub verdict: Result<Offer, Blocked>,
    /// Cover art copied out of the file for the screen ([`crate::browse`]), if any.
    pub preview: Option<PathBuf>,
}

impl Candidate {
    pub fn can_install(&self) -> bool {
        self.verdict.is_ok()
    }

    /// Bytes needed on disk: the file plus its unpacked copy.
    pub fn space_needed(&self) -> u64 {
        self.size + self.summary.as_ref().map_or(0, |s| s.unpacked_bytes)
    }

    /// One line for the screen.
    pub fn status_text(&self) -> String {
        match &self.verdict {
            Ok(Offer::New) => "New".into(),
            Ok(Offer::Update { from }) => {
                format!("Update from {from} to {}", self.version.as_ref().map(|v| v.to_string()).unwrap_or_default())
            }
            Ok(Offer::Reinstall) => "Already installed \u{2014} reinstall to repair it".into(),
            Err(Blocked::AlreadyInLibrary) => "Already in your library".into(),
            Err(Blocked::Bundled { version }) => format!("Comes with Couch Bonbon ({version})"),
            Err(Blocked::DeveloperCopy { dir }) => format!("A developer copy is in use ({})", dir.display()),
            Err(Blocked::Older { installed }) => format!("A newer version is installed ({installed})"),
            Err(Blocked::Incompatible { needs, newer: true }) => {
                format!("Needs a newer Couch Bonbon (runtime {needs}, this is {CONTRACT_VERSION})")
            }
            Err(Blocked::Incompatible { needs, newer: false }) => {
                format!("Made for an older Couch Bonbon (runtime {needs}, this is {CONTRACT_VERSION})")
            }
            Err(Blocked::NotForThisComputer) => "Not made for this computer's operating system".into(),
            Err(Blocked::Invalid(reason)) => format!("Can't be installed: {reason}"),
        }
    }

    /// The confirm button's label, when the file can be installed.
    pub fn action_label(&self) -> Option<&'static str> {
        match self.verdict {
            Ok(Offer::New) => Some("Install"),
            Ok(Offer::Update { .. }) => Some("Update"),
            Ok(Offer::Reinstall) => Some("Reinstall"),
            Err(_) => None,
        }
    }
}

/// Check a file against what is on disk now.
pub fn assess(path: &Path, roots: &ScanRoots, limits: &Limits) -> Candidate {
    assess_for(path, roots, &CONTRACT_VERSION, limits)
}

/// [`assess`] against `contract` (tests use other versions).
pub fn assess_for(path: &Path, roots: &ScanRoots, contract: &Version, limits: &Limits) -> Candidate {
    assess_with(path, roots, &registry::scan_all_for(roots, contract), contract, limits)
}

/// [`assess`] with the library already scanned (`all` from [`registry::scan_all`]), so a
/// folder of many files reads the library once.
pub fn assess_with(
    path: &Path,
    roots: &ScanRoots,
    all: &[GameEntry],
    contract: &Version,
    limits: &Limits,
) -> Candidate {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut c = Candidate {
        path: path.to_path_buf(),
        size,
        id: None,
        title: stem,
        version: None,
        summary: None,
        verdict: Ok(Offer::New),
        preview: None,
    };
    let summary = match couch_archive::inspect(path, limits) {
        Ok(s) => s,
        Err(e) => {
            c.verdict = Err(Blocked::Invalid(unpack::friendly(&e)));
            return c;
        }
    };
    let m = &summary.manifest;
    c.id = Some(m.package.id.clone());
    c.title = m.package.name.clone();
    c.version = Some(m.package.version.clone());
    c.verdict = verdict(path, &summary, roots, all, contract);
    c.summary = Some(summary);
    c
}

fn verdict(
    path: &Path,
    summary: &Summary,
    roots: &ScanRoots,
    all: &[GameEntry],
    contract: &Version,
) -> Result<Offer, Blocked> {
    if is_inside_library(path, roots) {
        return Err(Blocked::AlreadyInLibrary);
    }
    let m = &summary.manifest;
    if let Err(mismatch) = m.compatibility(contract) {
        return Err(Blocked::Incompatible {
            needs: m.package.runtime_version_req.to_string(),
            newer: mismatch == Mismatch::NeedsNewer,
        });
    }
    if m.entrypoint_for_current_platform().is_none() {
        return Err(Blocked::NotForThisComputer);
    }
    let id = &m.package.id;
    let version = &m.package.version;
    let copies: Vec<&GameEntry> = all.iter().filter(|e| &e.id == id).collect();
    if let Some(v) = copies.iter().filter(|e| e.source == Source::Bundled).filter_map(|e| copy_version(e)).max()
        && &v >= version
    {
        return Err(Blocked::Bundled { version: v });
    }
    if let Some(dev) = copies
        .iter()
        .filter(|e| e.source == Source::User && e.archive.is_none())
        .find(|e| copy_version(e).is_some_and(|v| &v >= version))
    {
        return Err(Blocked::DeveloperCopy { dir: dev.dir.clone() });
    }
    let installed =
        copies.iter().filter(|e| e.source == Source::User && e.archive.is_some()).filter_map(|e| copy_version(e)).max();
    match installed {
        Some(v) if &v > version => Err(Blocked::Older { installed: v }),
        Some(v) if &v == version => Ok(Offer::Reinstall),
        Some(v) => Ok(Offer::Update { from: v }),
        None => match copies.iter().filter_map(|e| copy_version(e)).max() {
            // Only a lower bundled or developer copy: installing replaces it in the library.
            Some(from) => Ok(Offer::Update { from }),
            None => Ok(Offer::New),
        },
    }
}

/// A copy's version: from its manifest, or from inside its archive while it is unpacking or broken.
fn copy_version(e: &GameEntry) -> Option<Version> {
    if let Some(p) = &e.package {
        return Some(p.manifest.package.version.clone());
    }
    let archive = e.archive.as_ref()?;
    couch_archive::inspect(archive, &Limits::default()).ok().map(|s| s.manifest.package.version)
}

fn is_inside_library(path: &Path, roots: &ScanRoots) -> bool {
    let Some(parent) = path.parent().and_then(|p| p.canonicalize().ok()) else { return false };
    [&roots.user, &roots.bundled, &roots.unpacked]
        .into_iter()
        .flatten()
        .filter_map(|r| r.canonicalize().ok())
        .any(|r| parent.starts_with(r))
}

/// Shared between the copying thread and the screen.
#[derive(Debug, Default)]
pub struct Progress {
    pub copied: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    /// 0.0 to 1.0.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { (self.copied.load(Ordering::Relaxed) as f64 / total as f64).min(1.0) as f32 }
    }
}

/// A game that was copied in and is waiting to be unpacked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub title: String,
    /// The new file in the packages folder.
    pub archive: PathBuf,
    /// The folder it was installed from (for "Recent folders").
    pub from_folder: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InstallError {
    #[error("the install was cancelled")]
    Cancelled,
    #[error("{0}")]
    NotInstallable(String),
    #[error("the game file changed while it was being copied: {0}")]
    Changed(String),
    #[error("not enough space on this computer (needs {needed})")]
    NoSpace { needed: String },
    #[error("it couldn't be copied ({0})")]
    Io(String),
}

/// Copy a checked file into the packages folder (call from a background thread).
/// On any failure the temporary file is deleted and the library is as it was.
pub fn install(
    c: &Candidate,
    packages_dir: &Path,
    unpacked: &Path,
    progress: &Progress,
    limits: &Limits,
) -> Result<Installed, InstallError> {
    let offer = c.verdict.clone().map_err(|_| InstallError::NotInstallable(c.status_text()))?;
    let (Some(id), Some(version)) = (c.id.clone(), c.version.clone()) else {
        return Err(InstallError::NotInstallable(c.status_text()));
    };
    let io_err = |e: io::Error| {
        if e.kind() == io::ErrorKind::StorageFull {
            InstallError::NoSpace { needed: human_size(c.space_needed()) }
        } else {
            InstallError::Io(e.to_string())
        }
    };
    fs::create_dir_all(packages_dir).map_err(io_err)?;
    let tmp = packages_dir.join(format!("{PARTIAL_PREFIX}{id}.tmp"));
    let result = (|| {
        copy_with_progress(&c.path, &tmp, progress).map_err(|e| match e {
            CopyError::Cancelled => InstallError::Cancelled,
            CopyError::Io(e) => io_err(e),
        })?;
        let again = couch_archive::inspect(&tmp, limits).map_err(|e| InstallError::Changed(unpack::friendly(&e)))?;
        if again.manifest.package.id != id || again.manifest.package.version != version {
            return Err(InstallError::Changed("it is now a different game or version".into()));
        }
        if offer == Offer::Reinstall {
            // Same contents map to the same unpacked folder, which would count as done:
            // forget this game's unpacked copies so the unpacker starts fresh.
            unpack::forget(unpacked, |e| e.id == id).map_err(io_err)?;
        }
        let target = packages_dir.join(format!("{id}-{version}.{}", couch_archive::EXTENSION));
        fs::rename(&tmp, &target).map_err(io_err)?;
        Ok(Installed {
            id: id.clone(),
            title: c.title.clone(),
            archive: target,
            from_folder: c.path.parent().map(Path::to_path_buf),
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

enum CopyError {
    Cancelled,
    Io(io::Error),
}

fn copy_with_progress(from: &Path, to: &Path, progress: &Progress) -> Result<(), CopyError> {
    let mut src = File::open(from).map_err(CopyError::Io)?;
    let total = src.metadata().map_err(CopyError::Io)?.len();
    progress.total.store(total, Ordering::Relaxed);
    progress.copied.store(0, Ordering::Relaxed);
    let mut dst = File::create(to).map_err(CopyError::Io)?;
    let mut buf = vec![0u8; CHUNK];
    let mut copied = 0u64;
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::Cancelled);
        }
        let n = src.read(&mut buf).map_err(CopyError::Io)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).map_err(CopyError::Io)?;
        copied += n as u64;
        progress.copied.store(copied, Ordering::Relaxed);
    }
    dst.sync_all().map_err(CopyError::Io)
}

/// "1.2 GB", "340 MB", "12 KB".
pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KB * KB * KB {
        format!("{:.1} GB", b / (KB * KB * KB))
    } else if b >= KB * KB {
        format!("{:.0} MB", b / (KB * KB))
    } else {
        format!("{:.0} KB", (b / KB).ceil())
    }
}

/// Delete copies left behind by an install that was interrupted (call at launcher start).
pub fn clean_leftovers(packages_dir: &Path) {
    let Ok(read) = fs::read_dir(packages_dir) else { return };
    for e in read.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(PARTIAL_PREFIX) && name.ends_with(".tmp") && e.path().is_file() {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// What became of a game waiting to be unpacked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    /// Unpacked and ready; older files of the same game were removed.
    Ready(Installed),
    /// Unpacking failed; any older version was kept.
    Failed(Installed, String),
}

/// Check games waiting to be unpacked against a fresh [`registry::scan_all`]; finish the
/// ones that are ready (removing older files of the same game) or failed. Games still
/// unpacking stay in `pending`. Call only while the unpack worker is idle.
pub fn settle(pending: &mut Vec<Installed>, all: &[GameEntry], packages_dir: &Path, unpacked: &Path) -> Vec<Settled> {
    let mut done = Vec::new();
    pending.retain(|inst| {
        let Some(entry) = all.iter().find(|e| e.archive.as_deref() == Some(inst.archive.as_path())) else {
            return false; // the file is gone (removed by hand)
        };
        match &entry.status {
            Status::Unpacking => true,
            Status::Broken { reason } => {
                done.push(Settled::Failed(inst.clone(), reason.clone()));
                false
            }
            _ => {
                if let Err(e) = remove_files_of(&inst.id, Some(&inst.archive), packages_dir, unpacked) {
                    bevy::log::warn!("could not remove the older copy of {}: {e}", inst.id);
                }
                done.push(Settled::Ready(inst.clone()));
                false
            }
        }
    });
    done
}

/// Whether the launcher may remove this game, or why not (plain words).
pub fn removable(entry: &GameEntry, roots: &ScanRoots) -> Result<(), String> {
    if entry.source == Source::Bundled {
        return Err("It comes with Couch Bonbon and can't be removed.".into());
    }
    match &entry.archive {
        Some(a) if a.parent() == roots.user.as_deref() => Ok(()),
        Some(a) => Err(format!("Its game file is at {}; remove it there.", a.display())),
        None => Err(format!("This game is a folder at {}; remove it there.", entry.dir.display())),
    }
}

/// Remove every installed file of a game from the packages folder, with their unpacked
/// copies, and the card's own file (`archive`: a damaged file has no readable id). Saves are
/// kept. Returns the files removed. Call only while the unpack worker is idle.
pub fn remove(id: &str, archive: Option<&Path>, packages_dir: &Path, unpacked: &Path) -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    if let Some(a) = archive.filter(|a| a.parent() == Some(packages_dir) && a.is_file()) {
        fs::remove_file(a)?;
        removed.push(a.to_path_buf());
    }
    removed.extend(remove_files_of(id, None, packages_dir, unpacked)?);
    unpack::forget(unpacked, |e| removed.contains(&e.archive))?;
    if removed.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "its game file wasn't in the games folder any more"));
    }
    Ok(removed)
}

fn remove_files_of(id: &str, keep: Option<&Path>, packages_dir: &Path, unpacked: &Path) -> io::Result<Vec<PathBuf>> {
    let index = unpack::Index::load(unpacked);
    let roots = ScanRoots { bundled: None, user: Some(packages_dir.to_path_buf()), unpacked: None };
    let mut removed = Vec::new();
    for a in unpack::find_archives(&roots) {
        if Some(a.path.as_path()) == keep {
            continue;
        }
        let file_id = match index.id_of(&a.path) {
            Some(i) => Some(i.to_string()),
            None => couch_archive::inspect(&a.path, &Limits::default()).ok().map(|s| s.manifest.package.id),
        };
        if file_id.as_deref() == Some(id) {
            fs::remove_file(&a.path)?;
            removed.push(a.path);
        }
    }
    unpack::forget(unpacked, |e| removed.contains(&e.archive))?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::unpack::{Index, process};

    const ID: &str = "org.test.deep_space";

    fn manifest(id: &str, version: &str, req: &str, platforms: &str) -> String {
        format!(
            r#"[package]
id = "{id}"
version = "{version}"
name = "Deep Space TV"
synopsis = "A test game."
runtime_version_req = "{req}"

[entrypoint]
{platforms}

[capabilities]
players = {{ min = 1, max = 2 }}
save_namespace = "deep_space"
"#
        )
    }

    const BOTH: &str = "windows = \"bin/game.exe\"\nlinux = \"bin/game\"";

    fn folder(at: &Path, id: &str, version: &str, req: &str, platforms: &str) -> PathBuf {
        fs::create_dir_all(at.join("bin")).unwrap();
        fs::write(at.join("manifest.toml"), manifest(id, version, req, platforms)).unwrap();
        fs::write(at.join("bin").join("game.exe"), format!("MZ {version}")).unwrap();
        fs::write(at.join("bin").join("game"), format!("ELF {version}")).unwrap();
        at.to_path_buf()
    }

    fn couch(work: &Path, out: &Path, id: &str, version: &str) -> PathBuf {
        couch_with(work, out, id, version, "^0.1", BOTH)
    }

    fn couch_with(work: &Path, out: &Path, id: &str, version: &str, req: &str, platforms: &str) -> PathBuf {
        let src = folder(&work.join(format!("src-{id}-{version}-{}", rand_suffix())), id, version, req, platforms);
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        couch_archive::pack_dir(&src, out).unwrap();
        out.to_path_buf()
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    struct Env {
        tmp: tempfile::TempDir,
        roots: ScanRoots,
    }

    impl Env {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let roots = ScanRoots {
                bundled: Some(tmp.path().join("games")),
                user: Some(tmp.path().join("packages")),
                unpacked: Some(tmp.path().join("cache").join("unpacked")),
            };
            Self { tmp, roots }
        }
        fn p(&self, rel: &str) -> PathBuf {
            self.tmp.path().join(rel)
        }
        fn packages(&self) -> PathBuf {
            self.roots.user.clone().unwrap()
        }
        fn unpacked(&self) -> PathBuf {
            self.roots.unpacked.clone().unwrap()
        }
        fn assess(&self, file: &Path) -> Candidate {
            assess(file, &self.roots, &Limits::default())
        }
        fn install(&self, file: &Path) -> Result<Installed, InstallError> {
            install(&self.assess(file), &self.packages(), &self.unpacked(), &Progress::default(), &Limits::default())
        }
        fn unpack_all(&self) {
            process(&self.roots, &self.unpacked(), &Limits::default());
        }
        fn settle(&self, pending: &mut Vec<Installed>) -> Vec<Settled> {
            settle(pending, &registry::scan_all(&self.roots), &self.packages(), &self.unpacked())
        }
        /// The entry the library shows for `ID`.
        fn shown(&self) -> GameEntry {
            registry::scan(&self.roots).into_iter().find(|e| e.id == ID).expect("game shown")
        }
        fn files_in_packages(&self) -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(self.packages())
                .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            v.sort();
            v
        }
    }

    #[test]
    fn every_status() {
        let env = Env::new();
        let dl = env.p("Downloads");
        let v1 = couch(env.tmp.path(), &dl.join("deep-1.0.couch"), ID, "1.0.0");
        let v2 = couch(env.tmp.path(), &dl.join("deep-2.0.couch"), ID, "2.0.0");
        assert_eq!(env.assess(&v1).verdict, Ok(Offer::New));
        assert_eq!(env.assess(&v1).title, "Deep Space TV");

        env.install(&v1).unwrap();
        assert_eq!(env.assess(&v1).verdict, Ok(Offer::Reinstall));
        assert_eq!(env.assess(&v2).verdict, Ok(Offer::Update { from: Version::new(1, 0, 0) }));
        assert_eq!(env.assess(&v2).status_text(), "Update from 1.0.0 to 2.0.0");

        env.install(&v2).unwrap();
        env.unpack_all();
        assert_eq!(env.assess(&v1).verdict, Err(Blocked::Older { installed: Version::new(2, 0, 0) }));
        assert!(env.assess(&v1).action_label().is_none());

        // A file already in the packages folder isn't offered again.
        let inside = env.packages().join(format!("{ID}-2.0.0.couch"));
        assert_eq!(env.assess(&inside).verdict, Err(Blocked::AlreadyInLibrary));

        // Contract, platform, damage.
        let future = couch_with(env.tmp.path(), &dl.join("future.couch"), "org.test.future", "1.0.0", ">=9.0", BOTH);
        assert!(matches!(env.assess(&future).verdict, Err(Blocked::Incompatible { newer: true, .. })));
        let other_os = if cfg!(windows) { "linux = \"bin/game\"" } else { "windows = \"bin/game.exe\"" };
        let foreign =
            couch_with(env.tmp.path(), &dl.join("foreign.couch"), "org.test.foreign", "1.0.0", "^0.1", other_os);
        assert_eq!(env.assess(&foreign).verdict, Err(Blocked::NotForThisComputer));
        fs::write(dl.join("junk.couch"), b"not a zip").unwrap();
        let junk = env.assess(&dl.join("junk.couch"));
        assert!(matches!(&junk.verdict, Err(Blocked::Invalid(r)) if r.contains("damaged")), "{junk:?}");
        assert_eq!(junk.title, "junk");
    }

    #[test]
    fn bundled_and_developer_copies_block_same_or_older() {
        let env = Env::new();
        let dl = env.p("Downloads");
        folder(&env.p("games/deep"), ID, "1.5.0", "^0.1", BOTH);
        let v1 = couch(env.tmp.path(), &dl.join("v1.couch"), ID, "1.0.0");
        let v2 = couch(env.tmp.path(), &dl.join("v2.couch"), ID, "2.0.0");
        assert_eq!(env.assess(&v1).verdict, Err(Blocked::Bundled { version: Version::new(1, 5, 0) }));
        assert_eq!(env.assess(&v2).verdict, Ok(Offer::Update { from: Version::new(1, 5, 0) }));

        let dev = folder(&env.p("packages/deep-dev"), ID, "3.0.0", "^0.1", BOTH);
        assert_eq!(env.assess(&v2).verdict, Err(Blocked::DeveloperCopy { dir: dev.clone() }));
        assert!(
            install(&env.assess(&v2), &env.packages(), &env.unpacked(), &Progress::default(), &Limits::default())
                .is_err()
        );
        assert!(dev.join("manifest.toml").is_file(), "developer folder untouched");
    }

    #[test]
    fn copies_checks_and_renames_without_touching_the_original() {
        let env = Env::new();
        let src = couch(env.tmp.path(), &env.p("USB/deep.couch"), ID, "1.0.0");
        let before = (fs::read(&src).unwrap(), fs::metadata(&src).unwrap().modified().unwrap());
        let progress = Progress::default();
        let c = env.assess(&src);
        let inst = install(&c, &env.packages(), &env.unpacked(), &progress, &Limits::default()).unwrap();
        assert_eq!(inst.archive, env.packages().join(format!("{ID}-1.0.0.couch")));
        assert_eq!(inst.from_folder.as_deref(), Some(env.p("USB").as_path()));
        assert_eq!(progress.fraction(), 1.0);
        assert_eq!(env.files_in_packages(), vec![format!("{ID}-1.0.0.couch")], "no temporary file left");
        assert_eq!((fs::read(&src).unwrap(), fs::metadata(&src).unwrap().modified().unwrap()), before);
        assert_eq!(fs::read(&inst.archive).unwrap(), before.0);

        // Shows up as "getting ready", then ready.
        assert_eq!(env.shown().status, Status::Unpacking);
        env.unpack_all();
        assert!(env.shown().is_ready());
    }

    #[test]
    fn update_keeps_the_old_version_until_the_new_one_is_ready() {
        let env = Env::new();
        let v1 = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        let v2 = couch(env.tmp.path(), &env.p("dl/v2.couch"), ID, "2.0.0");
        env.install(&v1).unwrap();
        env.unpack_all();
        let old_dir = env.shown().dir;

        let mut pending = vec![env.install(&v2).unwrap()];
        // Both files present; the library keeps showing the working old version.
        assert_eq!(env.files_in_packages().len(), 2);
        let shown = env.shown();
        assert!(shown.is_ready());
        assert_eq!(shown.package.unwrap().manifest.package.version, Version::new(1, 0, 0));
        assert!(env.settle(&mut pending).is_empty(), "still unpacking");
        assert_eq!(pending.len(), 1);
        assert_eq!(env.files_in_packages().len(), 2, "old file kept while the new one unpacks");
        assert!(old_dir.join("manifest.toml").is_file(), "old unpacked copy kept while the new one unpacks");

        env.unpack_all();
        let done = env.settle(&mut pending);
        assert!(matches!(&done[..], [Settled::Ready(i)] if i.id == ID));
        assert!(pending.is_empty());
        assert_eq!(env.files_in_packages(), vec![format!("{ID}-2.0.0.couch")]);
        assert!(!old_dir.exists(), "old unpacked copy removed");
        assert_eq!(env.shown().package.unwrap().manifest.package.version, Version::new(2, 0, 0));
        assert_eq!(Index::load(&env.unpacked()).entries.len(), 1);
    }

    #[test]
    fn a_failed_unpack_keeps_the_old_version() {
        let env = Env::new();
        let v1 = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        let v2 = couch(env.tmp.path(), &env.p("dl/v2.couch"), ID, "2.0.0");
        env.install(&v1).unwrap();
        env.unpack_all();
        let mut pending = vec![env.install(&v2).unwrap()];
        // The new file can't be unpacked (as if the disk were full).
        process(&env.roots, &env.unpacked(), &Limits { max_total_bytes: 1, ..Limits::default() });
        let done = env.settle(&mut pending);
        assert!(matches!(&done[..], [Settled::Failed(i, _)] if i.id == ID), "{done:?}");
        assert!(env.packages().join(format!("{ID}-1.0.0.couch")).is_file(), "old file kept");
        let shown = env.shown();
        assert!(shown.is_ready());
        assert_eq!(shown.package.unwrap().manifest.package.version, Version::new(1, 0, 0));
    }

    #[test]
    fn reinstall_really_unpacks_again() {
        let env = Env::new();
        let v1 = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        env.install(&v1).unwrap();
        env.unpack_all();
        let exe = env.shown().dir.join("bin").join(if cfg!(windows) { "game.exe" } else { "game" });
        fs::remove_file(&exe).unwrap();
        assert!(!env.shown().is_ready(), "damaged copy");

        let c = env.assess(&v1);
        assert_eq!(c.verdict, Ok(Offer::Reinstall));
        let mut pending =
            vec![install(&c, &env.packages(), &env.unpacked(), &Progress::default(), &Limits::default()).unwrap()];
        env.unpack_all();
        assert!(exe.is_file(), "repaired");
        assert!(matches!(&env.settle(&mut pending)[..], [Settled::Ready(_)]));
        assert_eq!(env.files_in_packages(), vec![format!("{ID}-1.0.0.couch")], "the file just installed is kept");
    }

    #[test]
    fn reinstall_over_a_hand_copied_file_keeps_one() {
        let env = Env::new();
        let v1 = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        fs::create_dir_all(env.packages()).unwrap();
        fs::copy(&v1, env.packages().join("hand-copied.couch")).unwrap();
        env.unpack_all();
        let mut pending = vec![env.install(&v1).unwrap()];
        env.unpack_all();
        assert!(matches!(&env.settle(&mut pending)[..], [Settled::Ready(_)]));
        assert_eq!(env.files_in_packages(), vec![format!("{ID}-1.0.0.couch")]);
        assert!(env.shown().is_ready(), "shared unpacked folder kept for the file that stays");
    }

    #[test]
    fn a_file_that_changes_after_checking_is_not_installed() {
        let env = Env::new();
        let src = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        let c = env.assess(&src);
        fs::write(&src, b"half a download").unwrap();
        let err = install(&c, &env.packages(), &env.unpacked(), &Progress::default(), &Limits::default()).unwrap_err();
        assert!(matches!(err, InstallError::Changed(_)), "{err:?}");
        assert!(env.files_in_packages().is_empty(), "nothing left behind");
    }

    #[test]
    fn a_cancelled_copy_leaves_nothing() {
        let env = Env::new();
        let src = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let err =
            install(&env.assess(&src), &env.packages(), &env.unpacked(), &progress, &Limits::default()).unwrap_err();
        assert_eq!(err, InstallError::Cancelled);
        assert!(env.files_in_packages().is_empty());
    }

    #[test]
    fn leftovers_are_cleaned() {
        let env = Env::new();
        fs::create_dir_all(env.packages()).unwrap();
        fs::write(env.packages().join(format!("{PARTIAL_PREFIX}{ID}.tmp")), b"partial").unwrap();
        fs::write(env.packages().join("keep.couch"), b"x").unwrap();
        clean_leftovers(&env.packages());
        assert_eq!(env.files_in_packages(), vec!["keep.couch".to_string()]);
    }

    #[test]
    fn remove_deletes_every_installed_file_and_its_unpacked_copy() {
        let env = Env::new();
        let v1 = couch(env.tmp.path(), &env.p("dl/v1.couch"), ID, "1.0.0");
        let v2 = couch(env.tmp.path(), &env.p("dl/v2.couch"), ID, "2.0.0");
        let other = couch(env.tmp.path(), &env.p("dl/other.couch"), "org.test.other", "1.0.0");
        fs::create_dir_all(env.packages()).unwrap();
        fs::copy(&v1, env.packages().join("old-hand-copy.couch")).unwrap();
        env.install(&v2).unwrap();
        env.install(&other).unwrap();
        env.unpack_all();
        let saves = env.p("saves/deep_space");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("slot1.toml"), "x").unwrap();

        let shown = env.shown();
        assert_eq!(removable(&shown, &env.roots), Ok(()));
        let dir = shown.dir.clone();
        let removed = remove(ID, shown.archive.as_deref(), &env.packages(), &env.unpacked()).unwrap();
        assert_eq!(removed.len(), 2, "the hand-copied older file too");
        // Cleaned up without the unpack worker running.
        assert!(!dir.exists());
        assert!(Index::load(&env.unpacked()).entries.iter().all(|e| e.id != ID));
        assert!(registry::scan(&env.roots).iter().all(|e| e.id != ID));
        assert!(registry::scan(&env.roots).iter().any(|e| e.id == "org.test.other" && e.is_ready()));
        assert!(saves.join("slot1.toml").is_file(), "saves kept");
    }

    #[test]
    fn a_damaged_file_can_be_removed_and_removing_nothing_fails() {
        let env = Env::new();
        fs::create_dir_all(env.packages()).unwrap();
        let broken = env.packages().join("half-downloaded.couch");
        fs::write(&broken, b"not a zip").unwrap();
        env.unpack_all();
        let all = registry::scan(&env.roots);
        let entry = all.iter().find(|e| e.archive.as_deref() == Some(broken.as_path())).unwrap();
        assert!(!entry.is_ready());
        assert_eq!(removable(entry, &env.roots), Ok(()));
        let removed = remove(&entry.id, entry.archive.as_deref(), &env.packages(), &env.unpacked()).unwrap();
        assert_eq!(removed, std::slice::from_ref(&broken));
        assert!(!broken.exists());
        assert!(remove(&entry.id, entry.archive.as_deref(), &env.packages(), &env.unpacked()).is_err());
    }

    #[test]
    fn bundled_and_folder_games_are_not_removable() {
        let env = Env::new();
        folder(&env.p("games/bundled"), "org.test.bundled", "1.0.0", "^0.1", BOTH);
        folder(&env.p("packages/dev"), "org.test.dev", "1.0.0", "^0.1", BOTH);
        let all = registry::scan(&env.roots);
        let get = |id: &str| all.iter().find(|e| e.id == id).unwrap();
        assert!(removable(get("org.test.bundled"), &env.roots).unwrap_err().contains("comes with Couch Bonbon"));
        assert!(removable(get("org.test.dev"), &env.roots).unwrap_err().contains("is a folder at"));
    }

    #[test]
    fn sizes_in_plain_words() {
        assert_eq!(human_size(1300), "2 KB");
        assert_eq!(human_size(340 << 20), "340 MB");
        assert_eq!(human_size((12 << 30) / 10), "1.2 GB");
    }
}
