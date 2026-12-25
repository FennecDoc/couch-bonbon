# Packaging games

A Couch Bonbon game ships as a **`.couch` file**: an ordinary zip archive holding one game
package (its `manifest.toml`, its programs, its assets and its pictures). Drop the file in
the packages folder and the launcher does the rest.

## Making a `.couch` with `cargo couch`

`cargo couch` is a cargo subcommand in this workspace (`tools/cargo-couch`). Install it once:

```bash
cargo install --path tools/cargo-couch
```

Or run it without installing: `cargo run -p cargo-couch -- couch pack -p comfort_lab`.

A game crate keeps its package template next to its code:

```text
apps/comfort_lab/
  Cargo.toml
  src/
  assets/              copied into the package as assets/
  package/
    manifest.toml      the manifest (docs/MANIFEST.md); entrypoints point into bin/
    metadata/          hero.png, icon.png and any other pictures the manifest names
```

Then:

```bash
cargo couch pack -p comfort_lab
```

This builds the game in release mode, assembles the package in `target/couch/comfort_lab/`,
checks it, and writes `dist/org.couchbonbon.comfort_lab-0.1.0-linux.couch` (or `-windows`
when built for Windows). Options:

| Option | Meaning |
| --- | --- |
| `-p <crate>` | Which game crate (not needed inside the crate's own folder) |
| `--target <triple>` | Build for another target, e.g. `x86_64-pc-windows-msvc` |
| `--debug` | Debug build (faster to build, much larger, slower) |
| `--out <dir>` | Where to write the `.couch` file (default `dist/`) |

A `.couch` file holds the program for **one** platform. The manifest inside it keeps only
that platform's entrypoint, so the launcher on the other platform shows it as "no version
for this computer" instead of failing to start it.

### Checking a package

```bash
cargo couch check dist/org.couchbonbon.comfort_lab-0.1.0-windows.couch
cargo couch check target/couch/comfort_lab
```

`check` reads the package without running anything and prints a line per check: manifest,
programs for each platform the manifest declares, entry names, sizes, pictures, and whether
this version of Couch Bonbon can run it. It exits non-zero if any check fails.

`cargo couch unpack <file.couch> <folder>` unpacks a file with the same safety checks the
launcher uses.

## The "A Bonbon Game" opening

A game built on `couch_core` can open with our four-second splash:

```rust
let mut app = couch_app(CouchAppConfig::new("My Game").with_assets(&assets()).with_splash());
```

The game loads underneath while it plays. Any button skips it, and that press never reaches the
game. It follows the volume and night-dimming settings. Start title music with the run condition
`splash_over` (it is also true in a game without the splash). See `docs/brand/README.md`.

## Archive rules

The launcher refuses an archive (and shows it greyed out with the reason) unless:

- `manifest.toml` is at the top level of the zip (not inside a folder), and under 256 KB;
- every program the manifest names, for every platform it lists, is in the archive;
- entry names are safe on Windows and Linux: relative, forward slashes only, no `..` or `.`
  parts, no `\ : < > " | ? *` or control characters, no name ending in a dot or space, no
  reserved Windows names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, …);
- no symbolic links, no two names that differ only in letter case, and no name used both as
  a file and as a folder;
- it stays within the size limits: 4 GiB unpacked, 100 000 entries, and no entry over 1 MiB
  that unpacks to more than 500 times its packed size.

Pictures named in `[media]` but missing are only a warning: the launcher shows a plain card.
Any zip tool can make a valid `.couch` as long as it follows these rules; `cargo couch pack`
always does, and its output is reproducible (fixed timestamps, fixed order).

## Installing it

Players install a `.couch` file from the launcher: **Add games** (the last tile in the library
row) browses Downloads, the Desktop, recent folders, drives and USB sticks; on Windows a
double-clicked `.couch` file, and a file dropped on the window, open the same confirmation.
The launcher checks the file, copies it into the packages folder below as
`<id>-<version>.couch`, and unpacks it. An update keeps the old version until the new one is
unpacked; a version older than the installed one is shown but not offered. **Game options →
Remove from library** deletes every installed file of that game (saves are kept); bundled
games and package folders are not removed by the launcher.

## Where to put it by hand

| | Folder |
| --- | --- |
| Windows | `%APPDATA%\couch_bonbon\packages\` |
| Linux | `~/.local/share/couch_bonbon/packages/` |

The launcher's **System** panel (Options / + → System) shows the exact folders.

The launcher looks for new `.couch` files when it starts and after each game. A new file
shows as **"Getting ready…"** while it is checked and unpacked in the background into a
private folder (`%LOCALAPPDATA%\couch_bonbon\unpacked\` on Windows,
`~/.cache/couch_bonbon/unpacked/` on Linux). An unchanged file is not unpacked again;
replacing it with a new version unpacks the new one, and deleting it removes its unpacked
copy. The unpacked folder can be deleted at any time; the launcher rebuilds it.

A plain package folder (with `manifest.toml` at its top) can go in the same packages folder.
If the same game is there twice, the launcher shows the newest version; at the same version,
the folder wins over the `.couch` file.

## Versions

A manifest's `runtime_version_req` says which Couch Bonbon versions the game was built for
(e.g. `^0.1`). The launcher checks it three times:

1. **In the library:** a game for a newer Couch Bonbon shows **"Needs update"**; one made for
   an older version shows **"Too old"**. Both are greyed out with the reason.
2. **Just before starting:** the launcher reads the manifest again, in case the package
   changed since it was listed.
3. **In the game:** a game given a launch contract it wasn't built for stops at once with
   exit code 78 and a one-line reason; the launcher's notice says "It refused to start".

## Exit codes the launcher understands

| Code | Meaning | Launcher shows |
|---|---|---|
| 0 | Normal quit | Nothing, back to the library |
| 78 | Refused the launch contract (contract 0.1.0) | "It refused to start: …" |
| 79 | Closed by the player from the controller after freezing (contract 0.1.1, D-028) | "You closed … with the controller" |
| 101 | Rust panic | "… closed unexpectedly" with the panic message |
| other | Any other failure | "… closed unexpectedly" with the code in plain words |

Games built with `couch_core` get 78 and 79 for free. A game that isn't built with
`couch_core` can't be closed from the controller; Alt+F4 or Task Manager (Ctrl+Shift+Esc) still works.
