//! `.couch` files in the game folders (no Bevy ECS; logs through `bevy::log`).
//!
//! Each archive is unpacked once into `<cache>/unpacked/<id>-<hash8>/` and then treated
//! like any package folder. An index (`unpacked/index.toml`) remembers each archive's
//! path, size and modification time, so the launcher's rescan after every game never
//! re-reads unchanged archives. New or changed archives are hashed, checked and unpacked
//! on a background thread ([`process`]); archives are never run in place or modified.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use couch_archive::Limits;
use serde::{Deserialize, Serialize};

use crate::registry::{ScanRoots, Source};

pub const INDEX_FILE: &str = "index.toml";

/// One archive the launcher has looked at.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub archive: PathBuf,
    pub size: u64,
    /// Modification time, nanoseconds since 1970.
    pub modified: u128,
    pub sha256: String,
    /// Folder name under `unpacked/` (empty when unpacking failed).
    pub folder: String,
    pub id: String,
    /// Why the archive can't be used, if it can't.
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Index {
    #[serde(default, rename = "archive")]
    pub entries: Vec<IndexEntry>,
}

impl Index {
    pub fn load(unpacked: &Path) -> Self {
        fs::read_to_string(unpacked.join(INDEX_FILE)).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    /// Written to a temporary file and renamed, so a reader never sees half a file.
    pub fn save(&self, unpacked: &Path) -> std::io::Result<()> {
        fs::create_dir_all(unpacked)?;
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        let tmp = unpacked.join(format!("{INDEX_FILE}.tmp"));
        fs::write(&tmp, text)?;
        fs::rename(tmp, unpacked.join(INDEX_FILE))
    }

    /// The id recorded for an archive, if it has been looked at.
    pub fn id_of(&self, archive: &Path) -> Option<&str> {
        self.find(archive).map(|e| e.id.as_str()).filter(|id| !id.is_empty())
    }

    fn find(&self, archive: &Path) -> Option<&IndexEntry> {
        self.entries.iter().find(|e| e.archive == archive)
    }

    fn upsert(&mut self, entry: IndexEntry) {
        self.entries.retain(|e| e.archive != entry.archive);
        self.entries.push(entry);
    }
}

/// Forget index entries chosen by `drop`, and delete their unpacked folders unless a kept
/// entry still uses the same folder (two files with the same contents share one).
/// The unpack worker must not be running (the launcher only calls this when it is idle).
pub fn forget(unpacked: &Path, drop: impl Fn(&IndexEntry) -> bool) -> std::io::Result<()> {
    let mut index = Index::load(unpacked);
    let (gone, kept): (Vec<IndexEntry>, Vec<IndexEntry>) = index.entries.drain(..).partition(|e| drop(e));
    index.entries = kept;
    index.save(unpacked)?;
    let in_use: HashSet<&str> = index.entries.iter().map(|e| e.folder.as_str()).collect();
    for e in gone.iter().filter(|e| !e.folder.is_empty() && !in_use.contains(e.folder.as_str())) {
        let dir = unpacked.join(&e.folder);
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
    }
    Ok(())
}

/// Size and modification time: the cheap "has this file changed" check.
fn stamp(path: &Path) -> Option<(u64, u128)> {
    let m = fs::metadata(path).ok()?;
    let modified = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some((m.len(), modified))
}

/// A `.couch` file found in a game folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    pub path: PathBuf,
    pub source: Source,
}

/// Every `*.couch` file directly inside the scan roots.
pub fn find_archives(roots: &ScanRoots) -> Vec<Archive> {
    let mut out = Vec::new();
    for (root, source) in [(&roots.bundled, Source::Bundled), (&roots.user, Source::User)] {
        let Some(root) = root else { continue };
        let Ok(read) = fs::read_dir(root) else { continue };
        let mut found: Vec<PathBuf> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case(couch_archive::EXTENSION)))
            .collect();
        found.sort();
        out.extend(found.into_iter().map(|path| Archive { path, source }));
    }
    out
}

/// What the scan should show for an archive right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Unpacked and unchanged: use this folder.
    Ready(PathBuf),
    /// Can't be used (damaged, unsafe, too large, bad manifest).
    Failed(String),
    /// New or changed: waiting for the background worker.
    Pending,
}

/// Decide each archive's state from the index alone (no hashing, no unzip).
pub fn classify(archive: &Archive, index: &Index, unpacked: &Path) -> State {
    let Some(entry) = index.find(&archive.path) else { return State::Pending };
    if stamp(&archive.path) != Some((entry.size, entry.modified)) {
        return State::Pending;
    }
    if let Some(e) = &entry.error {
        return State::Failed(e.clone());
    }
    let dir = unpacked.join(&entry.folder);
    if dir.join("manifest.toml").is_file() { State::Ready(dir) } else { State::Pending }
}

/// Plain words for the greyed-out card; the technical detail goes to the log.
pub fn friendly(e: &couch_archive::ArchiveError) -> String {
    use couch_archive::ArchiveError::*;
    match e {
        Damaged(_) => "the game file is damaged or incomplete (copy it again)".into(),
        Unsafe(_) => "the game file contains unsafe file names, so it was not unpacked".into(),
        TooLarge(d) => format!("the game file is too large ({d})"),
        Package(m) => m.clone(),
        Io(err) => format!("it couldn't be unpacked ({err})"),
    }
}

/// Hash, check and unpack one archive. Never fails: problems are recorded in the entry.
fn unpack_one(path: &Path, unpacked: &Path, limits: &Limits) -> IndexEntry {
    let (size, modified) = stamp(path).unwrap_or((0, 0));
    let mut entry = IndexEntry {
        archive: path.to_path_buf(),
        size,
        modified,
        sha256: String::new(),
        folder: String::new(),
        id: String::new(),
        error: None,
    };
    let result = (|| -> Result<(), couch_archive::ArchiveError> {
        entry.sha256 = couch_archive::sha256_file(path)?;
        let summary = couch_archive::inspect(path, limits)?;
        entry.id = summary.manifest.package.id.clone();
        // The id is lowercase reverse-DNS (validated by the manifest), safe as a folder name.
        entry.folder = format!("{}-{}", entry.id, &entry.sha256[..8]);
        let dest = unpacked.join(&entry.folder);
        if !dest.join("manifest.toml").is_file() {
            couch_archive::unpack(path, &dest, limits)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        bevy::log::warn!("{}: {e}", path.display());
        entry.folder.clear();
        entry.error = Some(friendly(&e));
    }
    entry
}

/// Unpack every pending archive (call from a background thread), then forget archives
/// that are gone and delete unpacked folders nothing refers to any more.
/// Returns how many archives were processed.
pub fn process(roots: &ScanRoots, unpacked: &Path, limits: &Limits) -> usize {
    let mut index = Index::load(unpacked);
    let archives = find_archives(roots);
    let mut done = 0;
    for a in &archives {
        if classify(a, &index, unpacked) == State::Pending {
            let entry = unpack_one(&a.path, unpacked, limits);
            if entry.error.is_none() {
                bevy::log::info!("unpacked {} into {}", a.path.display(), unpacked.join(&entry.folder).display());
            }
            index.upsert(entry);
            let _ = index.save(unpacked);
            done += 1;
        }
    }
    // Forget archives that were removed, and their folders.
    let present: HashSet<&Path> = archives.iter().map(|a| a.path.as_path()).collect();
    index.entries.retain(|e| present.contains(e.archive.as_path()));
    let _ = index.save(unpacked);
    let keep: HashSet<&str> = index.entries.iter().map(|e| e.folder.as_str()).filter(|f| !f.is_empty()).collect();
    if let Ok(read) = fs::read_dir(unpacked) {
        for e in read.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && !keep.contains(name.as_str()) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"[package]
id = "org.test.packed"
version = "VERSION"
name = "Packed Game"
synopsis = "From a .couch file."
runtime_version_req = "^0.1"

[entrypoint]
windows = "bin/game.exe"
linux = "bin/game"

[capabilities]
players = { min = 1, max = 1 }
save_namespace = "packed"
"#;

    pub fn make_couch(dir: &Path, version: &str, out: &Path) {
        let src = dir.join(format!("src-{version}"));
        fs::create_dir_all(src.join("bin")).unwrap();
        fs::write(src.join("manifest.toml"), MANIFEST.replace("VERSION", version)).unwrap();
        fs::write(src.join("bin").join("game.exe"), b"MZ").unwrap();
        fs::write(src.join("bin").join("game"), b"\x7fELF").unwrap();
        couch_archive::pack_dir(&src, out).unwrap();
    }

    #[test]
    fn unpacks_once_and_follows_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("packages");
        let unpacked = tmp.path().join("cache").join("unpacked");
        fs::create_dir_all(&user).unwrap();
        let file = user.join("packed.couch");
        make_couch(tmp.path(), "1.0.0", &file);
        let roots = ScanRoots { bundled: None, user: Some(user.clone()), unpacked: None };
        let archive = find_archives(&roots).remove(0);
        assert_eq!(archive.source, Source::User);

        assert_eq!(classify(&archive, &Index::load(&unpacked), &unpacked), State::Pending);
        assert_eq!(process(&roots, &unpacked, &Limits::default()), 1);
        let State::Ready(dir) = classify(&archive, &Index::load(&unpacked), &unpacked) else { panic!("not ready") };
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with("org.test.packed-"));
        assert!(dir.join("bin").join("game").is_file());

        // Unchanged: nothing to do, not even hashing.
        assert_eq!(process(&roots, &unpacked, &Limits::default()), 0);

        // Replaced by a new version: unpacked again, the old folder removed.
        let tmp2 = tempfile::tempdir().unwrap();
        make_couch(tmp2.path(), "1.1.0", &file);
        let index = Index::load(&unpacked);
        // Same size is possible; make sure the stamp differs.
        let _ = fs::File::options().append(true).open(&file).map(|f| f.set_modified(std::time::SystemTime::now()));
        assert_eq!(classify(&archive, &index, &unpacked), State::Pending);
        assert_eq!(process(&roots, &unpacked, &Limits::default()), 1);
        let State::Ready(dir2) = classify(&archive, &Index::load(&unpacked), &unpacked) else { panic!("not ready") };
        assert_ne!(dir, dir2);
        assert!(!dir.exists(), "old unpacked copy removed");

        // Archive deleted: forgotten and its folder removed.
        fs::remove_file(&file).unwrap();
        process(&roots, &unpacked, &Limits::default());
        assert!(Index::load(&unpacked).entries.is_empty());
        assert!(!dir2.exists());
    }

    #[test]
    fn broken_archives_are_remembered_as_failed() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("packages");
        fs::create_dir_all(&user).unwrap();
        fs::write(user.join("junk.couch"), b"not a zip").unwrap();
        let unpacked = tmp.path().join("unpacked");
        let roots = ScanRoots { bundled: None, user: Some(user), unpacked: None };
        process(&roots, &unpacked, &Limits::default());
        let a = find_archives(&roots).remove(0);
        match classify(&a, &Index::load(&unpacked), &unpacked) {
            State::Failed(reason) => assert!(reason.contains("damaged or incomplete"), "{reason}"),
            other => panic!("expected failure, got {other:?}"),
        }
        // A failed archive isn't retried until it changes.
        assert_eq!(process(&roots, &unpacked, &Limits::default()), 0);
    }

    #[test]
    fn a_half_written_index_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(INDEX_FILE), "[[archive]]\nthis is broken").unwrap();
        assert!(Index::load(tmp.path()).entries.is_empty());
    }
}
