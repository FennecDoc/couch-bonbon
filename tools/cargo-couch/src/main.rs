//! `cargo couch` — make and check Couch Bonbon game packages.
//!
//! Install: `cargo install --path tools/cargo-couch` (then `cargo couch …` works anywhere),
//! or run in this repository with `cargo run -p cargo-couch -- couch …`.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "cargo couch — Couch Bonbon game packages

usage:
  cargo couch pack [-p <crate>] [--target <triple>] [--debug] [--out <dir>]
      Build the game in release mode and write <id>-<version>-<platform>.couch
      (default folder: dist/ in the workspace). The game crate keeps its package
      template in package/ (manifest.toml, metadata/) and its assets in assets/.
  cargo couch check <folder | file.couch>
      Check a package without running it: manifest, programs, paths, sizes, and
      whether this Couch Bonbon can run it.
  cargo couch unpack <file.couch> <folder>
      Unpack a package (with the same safety checks the launcher uses).";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // As a cargo subcommand, cargo passes "couch" first.
    if args.first().map(String::as_str) == Some("couch") {
        args.remove(0);
    }
    let result = match args.first().map(String::as_str) {
        Some("pack") => pack(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("unpack") => unpack(&args[1..]),
        Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn pack(args: &[String]) -> Result<(), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let game = couch_pack::find_crate(&cwd, flag(args, "-p").as_deref())?;
    let opts = couch_pack::BuildOptions { target: flag(args, "--target"), debug: args.iter().any(|a| a == "--debug") };
    let staging = game.target_dir.join("couch").join(&game.name);
    let assembled = couch_pack::assemble(&game, &opts, &staging)?;
    let out = flag(args, "--out").map(PathBuf::from).unwrap_or_else(|| game.workspace_root.join("dist"));
    let (path, summary) = couch_pack::write_couch(&assembled, &out)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    println!(
        "packed {} {} -> {} ({} files, {:.1} MB, {:.1} MB unpacked)",
        summary.manifest.package.id,
        summary.manifest.package.version,
        path.display(),
        summary.files,
        size as f64 / 1e6,
        summary.unpacked_bytes as f64 / 1e6
    );
    Ok(())
}

fn check(args: &[String]) -> Result<(), String> {
    let path = Path::new(args.first().ok_or(USAGE)?);
    let report = couch_pack::check(path);
    print!("{}", report.render());
    if report.passed() { Ok(()) } else { Err(String::new()) }
}

fn unpack(args: &[String]) -> Result<(), String> {
    let (Some(file), Some(dest)) = (args.first(), args.get(1)) else { return Err(USAGE.into()) };
    let summary = couch_archive::unpack(Path::new(file), Path::new(dest), &couch_archive::Limits::default())
        .map_err(|e| e.to_string())?;
    println!("unpacked {} {} -> {dest}", summary.manifest.package.id, summary.manifest.package.version);
    Ok(())
}
