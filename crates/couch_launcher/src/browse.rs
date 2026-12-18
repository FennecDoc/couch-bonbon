//! The "Add games" folder browser's model (Phase 8; no Bevy).
//!
//! The player chooses where to look: nothing is searched automatically. Every disk read
//! happens on a short-lived background thread tagged with a request number, and a reply
//! whose number is no longer current is dropped. So a slow or disconnected drive never
//! blocks the screen, never holds up the next folder, and `Back` always leaves at once.
//!
//! - **Places** (the first page): Downloads, Desktop, recent install folders, then every
//!   drive, each appearing as it answers ([`spawn_places`]).
//! - **A folder:** its subfolders, then the `.couch` files in it ([`list_dir`]); each file's
//!   details ([`crate::install::Candidate`]) follow one by one ([`spawn_listing`]).

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

use couch_archive::Limits;
use couch_contract::CONTRACT_VERSION;

use crate::{
    install::{self, Candidate},
    registry::{self, ScanRoots},
};

/// Most entries listed for one folder.
pub const MAX_ENTRIES: usize = 500;
/// Most recent install folders remembered.
pub const RECENT_FOLDERS_MAX: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Downloads,
    Desktop,
    Recent,
    Drive,
}

/// A starting point on the Places page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
    pub kind: PlaceKind,
}

/// What one folder holds, as shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Subfolders, alphabetical (letter case ignored).
    pub folders: Vec<PathBuf>,
    /// `.couch` files in any letter case, alphabetical.
    pub files: Vec<PathBuf>,
    /// Entries left out because of [`MAX_ENTRIES`].
    pub more: usize,
    /// Why the folder couldn't be read (plain words).
    pub error: Option<String>,
}

impl Listing {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.files.is_empty()
    }
}

/// Read one folder (call from a background thread).
pub fn list_dir(path: &Path) -> Listing {
    let read = match fs::read_dir(path) {
        Ok(r) => r,
        Err(e) => {
            return Listing {
                error: Some(match e.kind() {
                    std::io::ErrorKind::PermissionDenied => "This folder can't be opened (no permission).".into(),
                    std::io::ErrorKind::NotFound => "This folder isn't there any more.".into(),
                    _ => format!("This folder can't be opened ({e})."),
                }),
                ..Listing::default()
            };
        }
    };
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for entry in read.flatten() {
        if is_hidden(&entry) {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        let p = entry.path();
        // Follow links to folders, but only list real folders and .couch files.
        let is_dir = kind.is_dir() || (kind.is_symlink() && p.is_dir());
        if is_dir {
            folders.push(p);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case(couch_archive::EXTENSION)) {
            files.push(p);
        }
    }
    let key = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    folders.sort_by_key(key);
    files.sort_by_key(key);
    let total = folders.len() + files.len();
    let more = total.saturating_sub(MAX_ENTRIES);
    // Keep the files when cutting: they are what the player is looking for.
    let keep_folders = MAX_ENTRIES.saturating_sub(files.len().min(MAX_ENTRIES));
    folders.truncate(keep_folders);
    files.truncate(MAX_ENTRIES - folders.len());
    Listing { folders, files, more, error: None }
}

#[cfg(windows)]
fn is_hidden(entry: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    entry.metadata().is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(not(windows))]
fn is_hidden(entry: &fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

/// Where the browser is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Places,
    Folder(PathBuf),
}

/// Work for a background thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Places { request: u64 },
    Folder { request: u64, path: PathBuf },
}

/// A background thread's answer.
#[derive(Clone, Debug)]
pub enum Reply {
    Place { request: u64, place: Place },
    PlacesDone { request: u64 },
    Listing { request: u64, path: PathBuf, listing: Listing },
    Details { request: u64, candidate: Box<Candidate> },
    DetailsDone { request: u64 },
}

impl Reply {
    fn request(&self) -> u64 {
        match self {
            Reply::Place { request, .. }
            | Reply::PlacesDone { request }
            | Reply::Listing { request, .. }
            | Reply::Details { request, .. }
            | Reply::DetailsDone { request } => *request,
        }
    }
}

/// The browser's state. The screen draws from it; [`Browser::accept`] applies replies.
#[derive(Debug)]
pub struct Browser {
    pub location: Location,
    request: u64,
    pub places: Vec<Place>,
    /// Still finding places (drives that haven't answered).
    pub places_loading: bool,
    pub listing: Option<Listing>,
    /// The open folder hasn't answered yet.
    pub loading: bool,
    /// Files whose details are still being read.
    pub details_loading: bool,
    pub details: HashMap<PathBuf, Candidate>,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            location: Location::Places,
            request: 0,
            places: Vec::new(),
            places_loading: false,
            listing: None,
            loading: false,
            details_loading: false,
            details: HashMap::new(),
        }
    }
}

impl Browser {
    /// The current request number (replies carrying another are dropped).
    pub fn request(&self) -> u64 {
        self.request
    }

    /// Show the Places page (reads drives again).
    pub fn open_places(&mut self) -> Job {
        self.request += 1;
        self.location = Location::Places;
        self.places.clear();
        self.places_loading = true;
        self.clear_folder();
        Job::Places { request: self.request }
    }

    /// Open a folder.
    pub fn open(&mut self, path: PathBuf) -> Job {
        self.request += 1;
        self.location = Location::Folder(path.clone());
        self.clear_folder();
        self.loading = true;
        Job::Folder { request: self.request, path }
    }

    /// Read the open folder again (a USB stick plugged in after opening it).
    pub fn refresh(&mut self) -> Job {
        match self.location.clone() {
            Location::Places => self.open_places(),
            Location::Folder(p) => self.open(p),
        }
    }

    /// Go up one level: from a drive's top folder to Places. `None` on Places (leave the screen).
    pub fn up(&mut self) -> Option<Job> {
        match self.location.clone() {
            Location::Places => None,
            Location::Folder(p) => Some(match p.parent() {
                Some(parent) if parent != p && !parent.as_os_str().is_empty() => self.open(parent.to_path_buf()),
                _ => self.open_places(),
            }),
        }
    }

    fn clear_folder(&mut self) {
        self.listing = None;
        self.loading = false;
        self.details_loading = false;
        self.details.clear();
    }

    /// Apply a reply; stale ones (from a folder already left) are dropped. Returns whether
    /// anything changed.
    pub fn accept(&mut self, reply: Reply) -> bool {
        if reply.request() != self.request {
            return false;
        }
        match reply {
            Reply::Place { place, .. } => {
                if !self.places.iter().any(|p| p.path == place.path) {
                    self.places.push(place);
                }
            }
            Reply::PlacesDone { .. } => self.places_loading = false,
            Reply::Listing { path, listing, .. } => {
                if self.location != Location::Folder(path) {
                    return false;
                }
                self.details_loading = !listing.files.is_empty();
                self.listing = Some(listing);
                self.loading = false;
            }
            Reply::Details { candidate, .. } => {
                self.details.insert(candidate.path.clone(), *candidate);
            }
            Reply::DetailsDone { .. } => self.details_loading = false,
        }
        true
    }
}

/// Downloads and Desktop first (no disk access), then recent folders and drives that exist.
fn place_list(recent: &[PathBuf]) -> (Vec<Place>, Vec<PathBuf>, Vec<(String, PathBuf)>) {
    let mut first = Vec::new();
    if let Some(dirs) = directories::UserDirs::new() {
        if let Some(d) = dirs.download_dir() {
            first.push(Place { label: "Downloads".into(), path: d.to_path_buf(), kind: PlaceKind::Downloads });
        }
        if let Some(d) = dirs.desktop_dir() {
            first.push(Place { label: "Desktop".into(), path: d.to_path_buf(), kind: PlaceKind::Desktop });
        }
    }
    (first, recent.to_vec(), drive_candidates())
}

#[cfg(windows)]
fn drive_candidates() -> Vec<(String, PathBuf)> {
    // A: and B: are floppy letters; probing them can stall.
    (b'C'..=b'Z').map(|c| (format!("Drive {}:", c as char), PathBuf::from(format!("{}:\\", c as char)))).collect()
}

#[cfg(not(windows))]
fn drive_candidates() -> Vec<(String, PathBuf)> {
    let mut out = vec![("Computer (/)".to_string(), PathBuf::from("/"))];
    if let Some(home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()) {
        out.push(("Home".into(), home));
    }
    let user = std::env::var("USER").unwrap_or_default();
    for base in [PathBuf::from("/media").join(&user), PathBuf::from("/run/media").join(&user)] {
        if let Ok(read) = fs::read_dir(&base) {
            let mut mounts: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
            mounts.sort();
            out.extend(
                mounts.into_iter().map(|m| (m.file_name().unwrap_or_default().to_string_lossy().into_owned(), m)),
            );
        }
    }
    out
}

/// Label for a recent folder: its name, then its parent's for context.
pub fn recent_label(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
    match path.parent().filter(|p| p.file_name().is_some()) {
        Some(parent) => format!("{name}  ({})", parent.display()),
        None => name,
    }
}

/// Find the places on a background thread; each is sent as soon as it answers.
pub fn spawn_places(request: u64, recent: Vec<PathBuf>, tx: Sender<Reply>) {
    let _ = std::thread::Builder::new().name("places".into()).spawn(move || {
        let (first, recent, drives) = place_list(&recent);
        for place in first {
            let _ = tx.send(Reply::Place { request, place });
        }
        for path in recent.into_iter().take(RECENT_FOLDERS_MAX) {
            if path.is_dir() {
                let place = Place { label: recent_label(&path), path, kind: PlaceKind::Recent };
                let _ = tx.send(Reply::Place { request, place });
            }
        }
        for (label, path) in drives {
            if path.is_dir() {
                let _ = tx.send(Reply::Place { request, place: Place { label, path, kind: PlaceKind::Drive } });
            }
        }
        let _ = tx.send(Reply::PlacesDone { request });
    });
}

/// Read a folder on a background thread: its listing, then each file's details.
pub fn spawn_listing(request: u64, path: PathBuf, roots: ScanRoots, tx: Sender<Reply>) {
    spawn_listing_with(request, path, roots, tx, list_dir);
}

/// [`spawn_listing`] with another lister (tests).
pub fn spawn_listing_with(
    request: u64,
    path: PathBuf,
    roots: ScanRoots,
    tx: Sender<Reply>,
    lister: impl FnOnce(&Path) -> Listing + Send + 'static,
) {
    let _ = std::thread::Builder::new().name("browse".into()).spawn(move || {
        let listing = lister(&path);
        let files = listing.files.clone();
        if tx.send(Reply::Listing { request, path, listing }).is_err() {
            return;
        }
        if !files.is_empty() {
            let all = registry::scan_all(&roots);
            for f in files {
                let mut candidate = install::assess_with(&f, &roots, &all, &CONTRACT_VERSION, &Limits::default());
                candidate.preview = extract_preview(&candidate, &roots);
                // The screen has gone: stop reading.
                if tx.send(Reply::Details { request, candidate: Box::new(candidate) }).is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(Reply::DetailsDone { request });
    });
}

/// Largest cover image copied out for a preview.
const PREVIEW_MAX: u64 = 8 << 20;

/// Copy a file's icon (or hero) out of the archive into `<cache>/previews/`, so the screen
/// can show it without unpacking the game.
pub fn extract_preview(c: &Candidate, roots: &ScanRoots) -> Option<PathBuf> {
    let summary = c.summary.as_ref()?;
    let media = &summary.manifest.media;
    let name = media.icon.as_deref().or(media.hero.as_deref())?.replace('\\', "/");
    if summary.missing_media.contains(&name) {
        return None;
    }
    let ext = Path::new(&name).extension()?.to_string_lossy().to_ascii_lowercase();
    let dir = roots.unpacked.as_ref()?.parent()?.join("previews");
    let id = c.id.as_deref()?;
    let version = c.version.as_ref()?;
    let out = dir.join(format!("{id}-{version}.{ext}"));
    if out.is_file() {
        return Some(out);
    }
    let bytes = couch_archive::read_file(&c.path, &name, PREVIEW_MAX, &Limits::default()).ok()?;
    fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!(".{id}-{version}.{ext}.tmp"));
    fs::write(&tmp, bytes).ok()?;
    fs::rename(&tmp, &out).ok()?;
    Some(out)
}

/// Put `folder` first in the recent list (no duplicates, at most [`RECENT_FOLDERS_MAX`]).
pub fn remember_folder(recent: &mut Vec<PathBuf>, folder: &Path) {
    recent.retain(|p| p != folder);
    recent.insert(0, folder.to_path_buf());
    recent.truncate(RECENT_FOLDERS_MAX);
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    fn names(paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn lists_folders_then_couch_files() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        for f in ["beta", "Alpha", "zeta"] {
            fs::create_dir(d.join(f)).unwrap();
        }
        for f in ["b.couch", "A.COUCH", "notes.txt", "game.couch.part", "c.Couch"] {
            fs::write(d.join(f), b"x").unwrap();
        }
        #[cfg(not(windows))]
        {
            fs::create_dir(d.join(".hidden")).unwrap();
            fs::write(d.join(".secret.couch"), b"x").unwrap();
        }
        let l = list_dir(d);
        assert_eq!(names(&l.folders), ["Alpha", "beta", "zeta"]);
        assert_eq!(names(&l.files), ["A.COUCH", "b.couch", "c.Couch"]);
        assert_eq!((l.more, l.error.clone()), (0, None));
    }

    #[test]
    fn long_folders_are_cut_keeping_the_files() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..MAX_ENTRIES {
            fs::create_dir(tmp.path().join(format!("f{i:04}"))).unwrap();
        }
        for i in 0..20 {
            fs::write(tmp.path().join(format!("g{i:02}.couch")), b"x").unwrap();
        }
        let l = list_dir(tmp.path());
        assert_eq!(l.files.len(), 20);
        assert_eq!(l.folders.len() + l.files.len(), MAX_ENTRIES);
        assert_eq!(l.more, 20);
    }

    #[test]
    fn an_unreadable_folder_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let l = list_dir(&tmp.path().join("gone"));
        assert!(l.is_empty());
        assert_eq!(l.error.as_deref(), Some("This folder isn't there any more."));
    }

    #[test]
    fn up_goes_to_the_parent_then_places() {
        let mut b = Browser::default();
        let root = if cfg!(windows) { PathBuf::from("E:\\") } else { PathBuf::from("/") };
        let deep = root.join("games").join("new");
        b.open(deep);
        assert_eq!(b.up(), Some(Job::Folder { request: 2, path: root.join("games") }));
        b.up();
        assert_eq!(b.location, Location::Folder(root.clone()));
        assert!(matches!(b.up(), Some(Job::Places { .. })));
        assert_eq!(b.location, Location::Places);
        assert_eq!(b.up(), None, "Back on Places leaves the screen");
    }

    #[test]
    fn stale_replies_are_dropped() {
        let mut b = Browser::default();
        let Job::Folder { request: slow, .. } = b.open(PathBuf::from("/slow")) else { panic!() };
        let Job::Folder { request: fast, .. } = b.open(PathBuf::from("/fast")) else { panic!() };
        let listing = Listing { files: vec![PathBuf::from("/fast/a.couch")], ..Listing::default() };
        assert!(b.accept(Reply::Listing { request: fast, path: PathBuf::from("/fast"), listing }));
        assert!(!b.loading);
        // The slow folder answers late: ignored.
        let late = Listing { files: vec![PathBuf::from("/slow/x.couch")], ..Listing::default() };
        assert!(!b.accept(Reply::Listing { request: slow, path: PathBuf::from("/slow"), listing: late }));
        assert_eq!(names(&b.listing.as_ref().unwrap().files), ["a.couch"]);
        assert!(!b.accept(Reply::PlacesDone { request: slow }));
    }

    #[test]
    fn a_listing_that_never_returns_does_not_block_the_next() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("found.couch"), b"x").unwrap();
        let roots = ScanRoots { bundled: None, user: None, unpacked: None };
        let (tx, rx) = mpsc::channel();
        let mut b = Browser::default();

        // A drive that hangs until the test ends.
        let (_hold, hang) = mpsc::channel::<()>();
        let Job::Folder { request, path } = b.open(PathBuf::from("Z:/dead")) else { panic!() };
        spawn_listing_with(request, path, roots.clone(), tx.clone(), move |_| {
            let _ = hang.recv_timeout(Duration::from_secs(30));
            Listing::default()
        });
        // The player gives up and opens another folder.
        let Job::Folder { request, path } = b.open(tmp.path().to_path_buf()) else { panic!() };
        spawn_listing(request, path, roots, tx);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while b.details_loading || b.listing.is_none() {
            let reply = rx.recv_timeout(deadline - std::time::Instant::now()).expect("second folder answered");
            b.accept(reply);
        }
        assert_eq!(names(&b.listing.as_ref().unwrap().files), ["found.couch"]);
        let c = &b.details[&tmp.path().join("found.couch")];
        assert!(!c.can_install(), "junk file is reported, not offered");
    }

    #[test]
    fn places_include_recent_folders_that_exist() {
        let tmp = tempfile::tempdir().unwrap();
        let usb = tmp.path().join("usb games");
        fs::create_dir(&usb).unwrap();
        let (tx, rx) = mpsc::channel();
        let mut b = Browser::default();
        let Job::Places { request } = b.open_places() else { panic!() };
        spawn_places(request, vec![tmp.path().join("gone"), usb.clone()], tx);
        while b.places_loading {
            b.accept(rx.recv_timeout(Duration::from_secs(30)).unwrap());
        }
        let recent: Vec<&Place> = b.places.iter().filter(|p| p.kind == PlaceKind::Recent).collect();
        assert_eq!(recent.len(), 1, "a missing folder is dropped");
        assert_eq!(recent[0].path, usb);
        assert!(recent[0].label.starts_with("usb games  ("));
        assert!(b.places.iter().any(|p| p.kind == PlaceKind::Drive));
    }

    #[test]
    fn previews_are_copied_out_of_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(src.join("bin")).unwrap();
        fs::create_dir_all(src.join("metadata")).unwrap();
        fs::write(
            src.join("manifest.toml"),
            "[package]\nid = \"org.test.art\"\nversion = \"1.0.0\"\nname = \"Art\"\nruntime_version_req = \"^0.1\"\n\n[entrypoint]\nwindows = \"bin/g.exe\"\nlinux = \"bin/g\"\n\n[media]\nicon = \"metadata/icon.png\"\n\n[capabilities]\nplayers = { min = 1, max = 1 }\nsave_namespace = \"art\"\n",
        )
        .unwrap();
        fs::write(src.join("bin/g.exe"), b"MZ").unwrap();
        fs::write(src.join("bin/g"), b"ELF").unwrap();
        fs::write(src.join("metadata/icon.png"), b"ICON").unwrap();
        let file = tmp.path().join("dl").join("art.couch");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        couch_archive::pack_dir(&src, &file).unwrap();
        let roots = ScanRoots { bundled: None, user: None, unpacked: Some(tmp.path().join("cache").join("unpacked")) };
        let c = install::assess(&file, &roots, &Limits::default());
        let preview = extract_preview(&c, &roots).expect("preview");
        assert_eq!(preview, tmp.path().join("cache/previews/org.test.art-1.0.0.png"));
        assert_eq!(fs::read(&preview).unwrap(), b"ICON");
    }

    #[test]
    fn recent_folders_are_capped_and_deduplicated() {
        let mut r = Vec::new();
        for i in 0..7 {
            remember_folder(&mut r, Path::new(&format!("/f{i}")));
        }
        remember_folder(&mut r, Path::new("/f3"));
        assert_eq!(r.len(), RECENT_FOLDERS_MAX);
        assert_eq!(r[0], PathBuf::from("/f3"));
        assert_eq!(r.iter().filter(|p| p.as_path() == Path::new("/f3")).count(), 1);
    }
}
