//! `.couch` game packages: a zip archive holding a package folder (`manifest.toml`,
//! `bin/`, `assets/`, `metadata/`) at its root.
//!
//! Reading is defensive: every entry name is checked before anything is written
//! (no `..`, absolute, drive or UNC paths, no names Windows can't store, no symlinks,
//! no two names that differ only in letter case), sizes are bounded, and unpacking
//! goes to a temporary folder that is renamed into place only when complete.
//! The launcher and `cargo couch` share this code; games don't depend on it.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
};

use couch_contract::Manifest;
use sha2::{Digest, Sha256};
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// File extension of a game package archive.
pub const EXTENSION: &str = "couch";

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("{0}")]
    Io(#[from] io::Error),
    /// Not a readable zip, or its contents don't match what it declares.
    #[error("damaged package: {0}")]
    Damaged(String),
    /// A name that could write outside the package or that Windows can't store.
    #[error("unsafe path in package: {0}")]
    Unsafe(String),
    #[error("package too large: {0}")]
    TooLarge(String),
    /// Missing or invalid `manifest.toml`, or a declared program not in the archive.
    #[error("{0}")]
    Package(String),
}

/// Bounds applied while reading an archive.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Total unpacked size of all entries.
    pub max_total_bytes: u64,
    pub max_entries: usize,
    /// Highest unpacked/compressed ratio allowed for an entry larger than 1 MiB.
    pub max_ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_total_bytes: 4 << 30, max_entries: 100_000, max_ratio: 500 }
    }
}

/// What an archive holds, after all checks passed.
#[derive(Clone, Debug)]
pub struct Summary {
    pub manifest: Manifest,
    pub files: usize,
    pub unpacked_bytes: u64,
    /// Media files the manifest names but the archive lacks (a warning, not an error).
    pub missing_media: Vec<String>,
}

const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// Check one archive entry name (forward slashes; a trailing `/` marks a folder).
pub fn check_entry_name(name: &str) -> Result<(), String> {
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    if trimmed.is_empty() {
        return Err("empty name".into());
    }
    if trimmed.starts_with('/') {
        return Err(format!("`{name}` is an absolute path"));
    }
    if let Some(c) =
        trimmed.chars().find(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(format!("`{name}` contains {c:?}, which Windows can't store"));
    }
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." {
            return Err(format!("`{name}` has an empty, `.` or `..` part"));
        }
        if comp.ends_with('.') || comp.ends_with(' ') {
            return Err(format!("`{name}`: `{comp}` ends with a dot or space"));
        }
        let stem = comp.split('.').next().unwrap_or(comp).to_ascii_uppercase();
        let device = RESERVED.contains(&stem.as_str())
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit()
                && stem.as_bytes()[3] != b'0');
        if device {
            return Err(format!("`{name}`: `{comp}` is a reserved device name on Windows"));
        }
    }
    Ok(())
}

struct Entry {
    index: usize,
    name: String,
    is_dir: bool,
    size: u64,
}

fn open(path: &Path) -> Result<ZipArchive<BufReader<File>>, ArchiveError> {
    let file = File::open(path)?;
    ZipArchive::new(BufReader::new(file)).map_err(|e| ArchiveError::Damaged(e.to_string()))
}

/// Check every entry's name, type and size without unpacking anything.
fn scan_entries(zip: &mut ZipArchive<BufReader<File>>, limits: &Limits) -> Result<Vec<Entry>, ArchiveError> {
    if zip.len() > limits.max_entries {
        return Err(ArchiveError::TooLarge(format!("{} entries (limit {})", zip.len(), limits.max_entries)));
    }
    let mut entries = Vec::with_capacity(zip.len());
    let mut seen = HashSet::new();
    let mut total: u64 = 0;
    for index in 0..zip.len() {
        let f = zip.by_index(index).map_err(|e| ArchiveError::Damaged(e.to_string()))?;
        let name = f.name().map_err(|e| ArchiveError::Damaged(e.to_string()))?.into_owned();
        check_entry_name(&name).map_err(ArchiveError::Unsafe)?;
        if f.is_symlink() {
            return Err(ArchiveError::Unsafe(format!("`{name}` is a symbolic link")));
        }
        let is_dir = f.is_dir();
        let key = name.trim_end_matches('/').to_lowercase();
        if !seen.insert(key) {
            return Err(ArchiveError::Unsafe(format!(
                "`{name}` appears twice (names differing only in case count as the same)"
            )));
        }
        let size = f.size();
        if size > (1 << 20) && size / f.compressed_size().max(1) > limits.max_ratio {
            return Err(ArchiveError::TooLarge(format!("`{name}` expands {}x", size / f.compressed_size().max(1))));
        }
        total = total.saturating_add(size);
        if total > limits.max_total_bytes {
            return Err(ArchiveError::TooLarge(format!(
                "more than {} MB unpacked",
                limits.max_total_bytes / 1_000_000
            )));
        }
        entries.push(Entry { index, name, is_dir, size });
    }
    // A file can't also be a folder ("bin" and "bin/x").
    let files: HashSet<String> = entries.iter().filter(|e| !e.is_dir).map(|e| e.name.to_lowercase()).collect();
    for e in &entries {
        let lower = e.name.trim_end_matches('/').to_lowercase();
        let mut prefix = String::new();
        for comp in lower.split('/').take(lower.split('/').count().saturating_sub(1)) {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(comp);
            if files.contains(&prefix) {
                return Err(ArchiveError::Unsafe(format!("`{prefix}` is both a file and a folder")));
            }
        }
    }
    Ok(entries)
}

fn read_manifest(zip: &mut ZipArchive<BufReader<File>>, entries: &[Entry]) -> Result<Manifest, ArchiveError> {
    let entry = entries
        .iter()
        .find(|e| e.name == "manifest.toml")
        .ok_or_else(|| ArchiveError::Package("no manifest.toml at the top of the package".into()))?;
    if entry.size > 256 * 1024 {
        return Err(ArchiveError::TooLarge("manifest.toml is larger than 256 KB".into()));
    }
    let mut text = String::new();
    zip.by_index(entry.index)
        .map_err(|e| ArchiveError::Damaged(e.to_string()))?
        .take(entry.size + 1)
        .read_to_string(&mut text)
        .map_err(|e| ArchiveError::Damaged(format!("manifest.toml: {e}")))?;
    Manifest::from_toml_str(&text).map_err(|e| ArchiveError::Package(format!("manifest.toml: {e}")))
}

/// Every program the manifest declares, for every platform, as archive names.
fn declared_programs(m: &Manifest) -> Vec<&str> {
    [m.entrypoint.windows.as_deref(), m.entrypoint.linux.as_deref()].into_iter().flatten().collect()
}

fn summarise(manifest: Manifest, entries: &[Entry]) -> Result<Summary, ArchiveError> {
    let names: HashSet<&str> = entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
    for program in declared_programs(&manifest) {
        let program = program.replace('\\', "/");
        if !names.contains(program.as_str()) {
            return Err(ArchiveError::Package(format!("the manifest names `{program}`, which is not in the package")));
        }
    }
    let missing_media = [manifest.media.hero.as_deref(), manifest.media.icon.as_deref()]
        .into_iter()
        .flatten()
        .map(|m| m.replace('\\', "/"))
        .filter(|m| !names.contains(m.as_str()))
        .collect();
    Ok(Summary { files: names.len(), unpacked_bytes: entries.iter().map(|e| e.size).sum(), missing_media, manifest })
}

/// Check an archive (names, sizes, manifest, declared programs) without unpacking it.
pub fn inspect(path: &Path, limits: &Limits) -> Result<Summary, ArchiveError> {
    let mut zip = open(path)?;
    let entries = scan_entries(&mut zip, limits)?;
    let manifest = read_manifest(&mut zip, &entries)?;
    summarise(manifest, &entries)
}

/// Read one file from an archive into memory (cover art for a preview), at most `max`
/// bytes. The whole archive is checked first, as for [`inspect`].
pub fn read_file(path: &Path, name: &str, max: u64, limits: &Limits) -> Result<Vec<u8>, ArchiveError> {
    let mut zip = open(path)?;
    let entries = scan_entries(&mut zip, limits)?;
    let wanted = name.replace('\\', "/");
    let entry = entries
        .iter()
        .find(|e| !e.is_dir && e.name == wanted)
        .ok_or_else(|| ArchiveError::Package(format!("`{wanted}` is not in the package")))?;
    if entry.size > max {
        return Err(ArchiveError::TooLarge(format!("`{wanted}` is larger than {} KB", max / 1024)));
    }
    let mut buf = Vec::with_capacity(entry.size as usize);
    zip.by_index(entry.index)
        .map_err(|e| ArchiveError::Damaged(e.to_string()))?
        .take(entry.size + 1)
        .read_to_end(&mut buf)
        .map_err(|e| ArchiveError::Damaged(format!("`{wanted}`: {e}")))?;
    if buf.len() as u64 != entry.size {
        return Err(ArchiveError::Damaged(format!("`{wanted}` is not the size it declares")));
    }
    Ok(buf)
}

/// Unpack `archive` into `dest` (which is replaced if it exists). Everything is checked
/// first; files go to a temporary sibling folder that is renamed to `dest` at the end,
/// so `dest` is either complete or absent.
pub fn unpack(archive: &Path, dest: &Path, limits: &Limits) -> Result<Summary, ArchiveError> {
    let mut zip = open(archive)?;
    let entries = scan_entries(&mut zip, limits)?;
    let manifest = read_manifest(&mut zip, &entries)?;
    let summary = summarise(manifest, &entries)?;

    let parent = dest.parent().ok_or_else(|| ArchiveError::Package("destination has no parent folder".into()))?;
    fs::create_dir_all(parent)?;
    let leaf = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = parent.join(format!(".partial-{leaf}"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;
    let result = (|| {
        for e in &entries {
            let target = e.name.trim_end_matches('/').split('/').fold(tmp.clone(), |p, c| p.join(c));
            if e.is_dir {
                fs::create_dir_all(&target)?;
                continue;
            }
            if let Some(dir) = target.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut f = zip.by_index(e.index).map_err(|err| ArchiveError::Damaged(err.to_string()))?;
            let mut out = File::create(&target)?;
            let written = io::copy(&mut (&mut f).take(e.size + 1), &mut out)
                .map_err(|err| ArchiveError::Damaged(format!("`{}`: {err}", e.name)))?;
            if written != e.size {
                return Err(ArchiveError::Damaged(format!("`{}` is not the size it declares", e.name)));
            }
        }
        #[cfg(unix)]
        if let Some(program) = summary.manifest.entrypoint.linux.as_deref() {
            use std::os::unix::fs::PermissionsExt;
            let p = program.split(['/', '\\']).fold(tmp.clone(), |p, c| p.join(c));
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    fs::rename(&tmp, dest)?;
    Ok(summary)
}

/// Lowercase hex SHA-256 of a file.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut f = BufReader::new(File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn files_sorted(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    let mut items: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel_name = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let ft = e.file_type()?;
        if ft.is_dir() {
            files_sorted(&e.path(), &rel_name, out)?;
        } else if ft.is_file() {
            out.push((rel_name, e.path()));
        }
    }
    Ok(())
}

/// Write `files` (archive name, source path, executable?) to a zip at `out`, atomically.
fn write_zip(files: &[(String, PathBuf, bool)], out: &Path) -> Result<u64, ArchiveError> {
    for (name, ..) in files {
        check_entry_name(name).map_err(ArchiveError::Unsafe)?;
    }
    let tmp = out.with_extension("partial");
    let result = (|| {
        let mut zip = ZipWriter::new(io::BufWriter::new(File::create(&tmp)?));
        let base = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .large_file(false)
            // Always "made on Unix": keeps the exec bit for Linux programs and makes the
            // file identical whichever OS built it (Windows ignores these bits).
            .system(zip::System::Unix);
        for (name, src, exec) in files {
            let opts = base.unix_permissions(if *exec { 0o755 } else { 0o644 });
            let opts = if fs::metadata(src)?.len() >= 0xFFFF_FFFF { opts.large_file(true) } else { opts };
            zip.start_file(name.as_str(), opts).map_err(|e| ArchiveError::Damaged(e.to_string()))?;
            io::copy(&mut BufReader::new(File::open(src)?), &mut zip)?;
        }
        let mut w = zip.finish().map_err(|e| ArchiveError::Damaged(e.to_string()))?;
        w.flush()?;
        Ok::<(), ArchiveError>(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, out)?;
    Ok(fs::metadata(out)?.len())
}

/// Pack a package folder into a `.couch` file (manifest first). The folder must hold a
/// valid package; the result is checked with [`inspect`] before returning.
pub fn pack_dir(dir: &Path, out: &Path) -> Result<Summary, ArchiveError> {
    let text = fs::read_to_string(dir.join("manifest.toml"))
        .map_err(|e| ArchiveError::Package(format!("{}: {e}", dir.join("manifest.toml").display())))?;
    let manifest = Manifest::from_toml_str(&text).map_err(|e| ArchiveError::Package(format!("manifest.toml: {e}")))?;
    let mut files = Vec::new();
    files_sorted(dir, "", &mut files)?;
    let linux = manifest.entrypoint.linux.as_deref().map(|p| p.replace('\\', "/"));
    let mut list: Vec<(String, PathBuf, bool)> =
        files.into_iter().map(|(n, p)| (n.clone(), p, Some(&n) == linux.as_ref())).collect();
    list.sort_by_key(|(n, ..)| (n != "manifest.toml", n.clone()));
    write_zip(&list, out)?;
    inspect(out, &Limits::default())
}

/// Zip a whole folder under a top-level folder name (for release downloads).
/// Files whose names are listed in `executables` (relative, `/`-separated) get the exec bit.
pub fn zip_dir(dir: &Path, top: &str, out: &Path, executables: &[&str]) -> Result<u64, ArchiveError> {
    let mut files = Vec::new();
    files_sorted(dir, "", &mut files)?;
    let list: Vec<(String, PathBuf, bool)> =
        files.into_iter().map(|(n, p)| (format!("{top}/{n}"), p, executables.contains(&n.as_str()))).collect();
    write_zip(&list, out)
}

#[cfg(test)]
mod tests;
