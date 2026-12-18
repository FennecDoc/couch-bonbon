//! One launcher at a time, and handing a game file to it (Phase 8, E).
//!
//! The running launcher holds a lock on `<data>/launcher.lock`. A second launcher started
//! with `--install <file>` (a double-clicked `.couch` file) finds the lock taken, leaves the
//! path in `<data>/inbox/` and exits; the running launcher picks it up and opens that file's
//! install confirmation. Nothing is ever installed without the player confirming. The OS
//! releases the lock when the launcher exits or crashes, so it never goes stale.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const LOCK_FILE: &str = "launcher.lock";
pub const INBOX_DIR: &str = "inbox";
const REQUEST_EXT: &str = "request";

/// Held for as long as this launcher runs.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

/// Take the launcher lock in `data_dir`. `Ok(None)`: another launcher holds it.
pub fn claim(data_dir: &Path) -> io::Result<Option<InstanceLock>> {
    fs::create_dir_all(data_dir)?;
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(data_dir.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(InstanceLock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// The file after `--install`, made absolute (the running launcher has another working
/// folder).
pub fn install_arg(args: &[String]) -> Option<PathBuf> {
    let i = args.iter().position(|a| a == "--install")?;
    let path = PathBuf::from(args.get(i + 1)?);
    Some(std::path::absolute(&path).unwrap_or(path))
}

/// Leave a request for the running launcher. Written under a temporary name and renamed,
/// so the launcher never reads half a path.
pub fn send(data_dir: &Path, file: &Path) -> io::Result<PathBuf> {
    let inbox = data_dir.join(INBOX_DIR);
    fs::create_dir_all(&inbox)?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let name = format!("{nanos:032}-{}", std::process::id());
    let tmp = inbox.join(format!("{name}.tmp"));
    let done = inbox.join(format!("{name}.{REQUEST_EXT}"));
    {
        let mut f = File::create(&tmp)?;
        f.write_all(file.as_os_str().to_string_lossy().as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, &done)?;
    Ok(done)
}

/// Take every waiting request, oldest first, deleting them. Unfinished ones (still under
/// their temporary name) are left for the next look.
pub fn take(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir(data_dir.join(INBOX_DIR)) else { return Vec::new() };
    let mut requests: Vec<PathBuf> =
        dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == REQUEST_EXT)).collect();
    requests.sort();
    requests
        .into_iter()
        .filter_map(|r| {
            let text = fs::read_to_string(&r).ok();
            let _ = fs::remove_file(&r);
            let text = text?;
            let text = text.trim();
            (!text.is_empty()).then(|| PathBuf::from(text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_launcher_holds_the_lock_and_it_frees_on_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let first = claim(tmp.path()).unwrap();
        assert!(first.is_some());
        assert!(claim(tmp.path()).unwrap().is_none(), "a second launcher is turned away");
        drop(first);
        assert!(claim(tmp.path()).unwrap().is_some(), "free again once the first has gone");
    }

    #[test]
    fn requests_arrive_in_order_once() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(take(tmp.path()).is_empty(), "no inbox yet is fine");
        let a = tmp.path().join("Downloads").join("a game.couch");
        let b = PathBuf::from("/media/USB stick/b.couch");
        send(tmp.path(), &a).unwrap();
        send(tmp.path(), &b).unwrap();
        // Half-written: ignored and left alone.
        fs::write(tmp.path().join(INBOX_DIR).join("zzz.tmp"), "partial").unwrap();
        assert_eq!(take(tmp.path()), [a, b]);
        assert!(take(tmp.path()).is_empty(), "taken requests are gone");
        assert!(tmp.path().join(INBOX_DIR).join("zzz.tmp").exists());
    }

    #[test]
    fn install_argument_is_made_absolute() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(install_arg(&args(&["launcher"])), None);
        assert_eq!(install_arg(&args(&["launcher", "--install"])), None);
        let p = install_arg(&args(&["launcher", "--install", "game.couch"])).unwrap();
        assert!(p.is_absolute());
        assert!(p.ends_with("game.couch"));
    }
}
