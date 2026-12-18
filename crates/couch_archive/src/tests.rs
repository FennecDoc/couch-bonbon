use super::*;

const MANIFEST: &str = r#"
[package]
id = "org.test.game"
version = "1.2.3"
name = "Test Game"
synopsis = "A test."
runtime_version_req = "^0.1"

[entrypoint]
windows = "bin/game.exe"
linux = "bin/game"

[media]
hero = "metadata/hero.png"

[capabilities]
players = { min = 1, max = 2 }
save_namespace = "test_game"
"#;

/// Write a zip with arbitrary entries, bypassing the writer's own name checks.
fn raw_zip(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join("t.couch");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        if name.ends_with('/') {
            zip.add_directory(*name, opts).unwrap();
        } else {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
    }
    zip.finish().unwrap();
    path
}

fn good_entries() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("manifest.toml", MANIFEST.as_bytes()),
        ("bin/game.exe", b"MZ fake"),
        ("bin/game", b"\x7fELF fake"),
        ("metadata/hero.png", b"png"),
        ("assets/a.txt", b"hello"),
    ]
}

fn with(extra: &[(&'static str, &'static [u8])]) -> Vec<(&'static str, &'static [u8])> {
    let mut v = good_entries();
    v.extend_from_slice(extra);
    v
}

#[test]
fn entry_names() {
    for ok in ["manifest.toml", "bin/game.exe", "assets/models/x.glb", "assets/", "a.b.c", "Ünïcode/ñ.txt"] {
        assert!(check_entry_name(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "/etc/passwd",
        "../x",
        "a/../../x",
        "a/./b",
        "a//b",
        "C:/x",
        "c:x",
        "a\\b",
        "\\\\server\\share",
        "con",
        "CON.txt",
        "assets/nul.png",
        "com1",
        "LPT9.log",
        "dir./x",
        "trailing ",
        "a/b.",
        "q?.txt",
        "a\u{0}b",
        "line\nbreak",
    ] {
        assert!(check_entry_name(bad).is_err(), "{bad:?} should be rejected");
    }
    // Not devices: COM0, COMX, CONSOLE.
    for ok in ["com0", "comx", "console.txt"] {
        assert!(check_entry_name(ok).is_ok(), "{ok}");
    }
}

#[test]
fn round_trip_pack_inspect_unpack() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    for (name, data) in good_entries() {
        let p = name.split('/').fold(src.clone(), |p, c| p.join(c));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }
    let out = tmp.path().join("game.couch");
    let summary = pack_dir(&src, &out).unwrap();
    assert_eq!(summary.manifest.package.id, "org.test.game");
    assert_eq!(summary.files, 5);
    assert!(summary.missing_media.is_empty());

    // Manifest is the first entry.
    let mut zip = open(&out).unwrap();
    assert_eq!(zip.by_index(0).unwrap().name().unwrap(), "manifest.toml");

    let dest = tmp.path().join("unpacked").join("org.test.game-x");
    unpack(&out, &dest, &Limits::default()).unwrap();
    assert_eq!(fs::read(dest.join("assets").join("a.txt")).unwrap(), b"hello");
    assert!(!tmp.path().join("unpacked").join(".partial-org.test.game-x").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dest.join("bin").join("game")).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "linux entrypoint is executable");
    }
    // Same bytes give the same hash; packing is reproducible.
    let again = tmp.path().join("again.couch");
    pack_dir(&src, &again).unwrap();
    assert_eq!(sha256_file(&out).unwrap(), sha256_file(&again).unwrap());
}

#[test]
fn unpack_replaces_an_old_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let a = raw_zip(tmp.path(), &good_entries());
    let dest = tmp.path().join("d");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("stale.txt"), b"old").unwrap();
    unpack(&a, &dest, &Limits::default()).unwrap();
    assert!(!dest.join("stale.txt").exists());
    assert!(dest.join("manifest.toml").is_file());
}

#[test]
fn hostile_names_are_rejected_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    for bad in ["../escape.txt", "/abs.txt", "bin/CON", "assets\\win.txt", "C:/x.txt"] {
        let dir = tempfile::tempdir().unwrap();
        let a = raw_zip(dir.path(), &with(&[(bad, b"x")]));
        let dest = tmp.path().join("out");
        let err = unpack(&a, &dest, &Limits::default()).unwrap_err();
        assert!(matches!(err, ArchiveError::Unsafe(_) | ArchiveError::Damaged(_)), "{bad}: {err}");
        assert!(!dest.exists(), "{bad}: nothing unpacked");
        assert!(!tmp.path().join("escape.txt").exists());
    }
}

#[test]
fn case_clash_and_file_folder_clash() {
    let tmp = tempfile::tempdir().unwrap();
    let a = raw_zip(tmp.path(), &with(&[("assets/A.txt", b"x")]));
    assert!(matches!(inspect(&a, &Limits::default()), Err(ArchiveError::Unsafe(_))));
    let dir = tempfile::tempdir().unwrap();
    let b = raw_zip(dir.path(), &with(&[("assets/a.txt/inner", b"x")]));
    assert!(matches!(inspect(&b, &Limits::default()), Err(ArchiveError::Unsafe(_))));
}

#[test]
fn symlinks_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("s.couch");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let opts = SimpleFileOptions::default();
    for (name, data) in good_entries() {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.add_symlink("assets/link", "/etc/passwd", opts).unwrap();
    zip.finish().unwrap();
    let err = inspect(&path, &Limits::default()).unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
}

#[test]
fn size_limits_and_zip_bombs() {
    let tmp = tempfile::tempdir().unwrap();
    let zeros = vec![0u8; 4 << 20];
    let path = tmp.path().join("bomb.couch");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in good_entries() {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.start_file("assets/zeros.bin", opts).unwrap();
    zip.write_all(&zeros).unwrap();
    zip.finish().unwrap();
    assert!(matches!(inspect(&path, &Limits::default()), Err(ArchiveError::TooLarge(_))));

    let small = raw_zip(tmp.path(), &good_entries());
    let tight = Limits { max_total_bytes: 10, ..Limits::default() };
    assert!(matches!(inspect(&small, &tight), Err(ArchiveError::TooLarge(_))));
    let few = Limits { max_entries: 2, ..Limits::default() };
    assert!(matches!(inspect(&small, &few), Err(ArchiveError::TooLarge(_))));
}

#[test]
fn manifest_and_programs_must_be_present() {
    let tmp = tempfile::tempdir().unwrap();
    let no_manifest: Vec<_> = good_entries().into_iter().filter(|(n, _)| *n != "manifest.toml").collect();
    let a = raw_zip(tmp.path(), &no_manifest);
    assert!(inspect(&a, &Limits::default()).unwrap_err().to_string().contains("no manifest.toml"));

    let dir = tempfile::tempdir().unwrap();
    let no_linux: Vec<_> = good_entries().into_iter().filter(|(n, _)| *n != "bin/game").collect();
    let b = raw_zip(dir.path(), &no_linux);
    let err = inspect(&b, &Limits::default()).unwrap_err();
    assert!(err.to_string().contains("bin/game"), "every declared platform is checked: {err}");

    let dir = tempfile::tempdir().unwrap();
    let nested: Vec<_> = good_entries()
        .into_iter()
        .map(|(n, d)| if n == "manifest.toml" { ("game/manifest.toml", d) } else { (n, d) })
        .collect();
    let c = raw_zip(dir.path(), &nested);
    assert!(inspect(&c, &Limits::default()).is_err(), "manifest must be at the top");
}

#[test]
fn missing_art_is_a_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let no_art: Vec<_> = good_entries().into_iter().filter(|(n, _)| !n.starts_with("metadata")).collect();
    let a = raw_zip(tmp.path(), &no_art);
    let s = inspect(&a, &Limits::default()).unwrap();
    assert_eq!(s.missing_media, vec!["metadata/hero.png".to_string()]);
}

#[test]
fn not_a_zip_is_damaged() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("junk.couch");
    fs::write(&p, b"this is not a zip").unwrap();
    assert!(matches!(inspect(&p, &Limits::default()), Err(ArchiveError::Damaged(_))));
}

#[test]
fn zip_dir_puts_everything_under_one_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("bundle");
    fs::create_dir_all(src.join("games").join("g")).unwrap();
    fs::write(src.join("launcher"), b"x").unwrap();
    fs::write(src.join("games").join("g").join("f.txt"), b"y").unwrap();
    let out = tmp.path().join("r.zip");
    zip_dir(&src, "couch_bonbon", &out, &["launcher"]).unwrap();
    let mut zip = open(&out).unwrap();
    let names: Vec<String> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned()).collect();
    assert_eq!(names, vec!["couch_bonbon/games/g/f.txt", "couch_bonbon/launcher"]);
    assert_eq!(zip.by_index(1).unwrap().unix_mode().unwrap() & 0o111, 0o111);
}

#[test]
fn reads_one_file_for_a_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let path = raw_zip(tmp.path(), &with(&[("metadata/icon.png", b"PNGDATA")]));
    assert_eq!(read_file(&path, "metadata/icon.png", 1024, &Limits::default()).unwrap(), b"PNGDATA");
    assert_eq!(read_file(&path, "metadata\\icon.png", 1024, &Limits::default()).unwrap(), b"PNGDATA");
    assert!(matches!(read_file(&path, "metadata/icon.png", 3, &Limits::default()), Err(ArchiveError::TooLarge(_))));
    assert!(matches!(
        read_file(&path, "metadata/missing.png", 1024, &Limits::default()),
        Err(ArchiveError::Package(_))
    ));
    // Hostile archives are refused before anything is read.
    let bad = raw_zip(tmp.path(), &with(&[("../evil.png", b"x")]));
    assert!(matches!(read_file(&bad, "../evil.png", 1024, &Limits::default()), Err(ArchiveError::Unsafe(_))));
}
