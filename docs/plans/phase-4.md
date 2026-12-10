# Phase 4 Plan — Packaging, Compatibility & Distribution Readiness

Branch: `phase-4/packaging`. Hardware testing of Phases 1–4 is done together after Phase 4 is built (D-024).

## Exit criteria (adapted per D-001)
Build side:
- `cargo couch pack` turns a game crate into a single `.couch` file (compressed archive). `cargo couch check <file|folder>` validates a package without running it.
- The launcher picks up `.couch` files dropped into the packages folder, unpacks them safely and shows the game. Bad or hostile archives are greyed out with a reason and never unpacked outside their own folder.
- Version checks happen at three points: scan (greyed out), launch (the launcher refuses) and game start (the game refuses an incompatible launcher). An automated matrix of version cases covers all three.
- Crash isolation: a real Bevy game that panics brings the user back to the launcher with a recovery notice that says what happened (the panic message), offers **Try again** / **Back to library**, and points to the log. Tested on Windows in CI with a real panicking game.
- A release download (`couch-bonbon-windows-x64.zip`) that runs on a clean Windows 10 machine: no Visual C++ runtime needed, no Rust, first start creates its own folders. CI checks the program's DLL list and runs the bundle checks with a stripped environment.
- Tests, clippy, fmt, Windows cross-check and Windows CI are clean.

Owner side (hardware, combined Phases 1–4): the Phase 3 checklist (focus return first), then: unzip the release on a **second laptop with no developer tools**, connect it to a TV, plug in a controller, play both games, trigger the crash test, add a `.couch` game.

## 1. `.couch` package format (`couch_contract::archive`, Bevy-free)
- A `.couch` file is a **zip archive** (deflate) with the package folder's contents at its root (`manifest.toml` first, then `bin/`, `assets/`, `metadata/`). Zip because Windows can open it by hand when something goes wrong; the extension keeps it from being mistaken for a random zip.
- Reading rules (shared by the CLI check and the launcher):
  - entries must be relative paths without `..`, drive letters, UNC or absolute paths (zip-slip), no symlinks;
  - limits: total unpacked size (default 4 GB), entry count (100 000), compression ratio per entry (zip bombs);
  - `manifest.toml` must parse and pass the same validation as a folder package (D-013), and the entrypoint for this platform must be in the archive.
- A small `couch_contract` version bump is **not** needed: the folder layout and manifest are unchanged; `.couch` is only a container. (`CONTRACT_VERSION` stays 0.1.0.)

## 2. `cargo couch` CLI (`tools/cargo-couch`, installed as a cargo subcommand)
- `cargo couch pack [-p <crate>] [--target <triple>] [--out <dir>]`: builds the game in release, assembles the package folder (as `xtask package` does today) and writes `<id>-<version>-<platform>.couch`. Reads the package template from `<crate>/package/` (`manifest.toml`, `metadata/`, `assets/`).
- `cargo couch check <path>`: validates a folder or `.couch` (manifest, paths, entrypoint present, art present, size limits, version against this launcher) and prints a pass/fail report.
- `cargo couch unpack <file> <dir>`: for debugging; uses the same safe reader.
- `xtask package` and `xtask bundle` call the same library code, so there is one packager. The `pack` logic lives in a library crate (`crates/couch_pack`) that the launcher does not depend on (it only needs the reader, in `couch_contract`).

## 3. Launcher: `.couch` support
- The scan also looks for `*.couch` in the user packages folder and the bundled `games/` folder.
- A new or changed `.couch` (by size + modified time + SHA-256) is unpacked to `%LOCALAPPDATA%\couch_bonbon\unpacked\<id>-<hash8>\` (Linux: `~/.cache/couch_bonbon/unpacked/`) on a background task, into a temporary folder renamed into place when complete; the card shows "Unpacking…" meanwhile. Old unpacked copies of the same id are removed after a successful unpack.
- The unpacked folder is then treated exactly like a folder package (same scan, same supervisor). Archives are never run in place and never modified.
- Duplicate rule extended: folder vs `.couch` copy of the same id → the higher version wins; on a tie the folder wins (it is what a developer is editing).
- A broken archive shows greyed out with the reason ("damaged package", "unsafe path in package", "too large").

## 4. Version enforcement (three gates)
- Scan: already greys out `Incompatible` games (Phase 3). Messages split into "Needs a newer Couch Bonbon" and "Made for an older Couch Bonbon (0.1 → this is 0.2)".
- Launch: the supervisor refuses to start a package whose manifest is incompatible even if the UI let it through (defence in depth), returning `GameEnded::FailedToStart`.
- Game start: `couch_core` already checks `LaunchContext` against its own contract (`launch.rs`); add a test that an incompatible `COUCH_LAUNCH` makes the game show a readable error screen and exit non-zero, and the launcher shows that as "couldn't start".
- A table-driven test covers `^0.1`, `>=0.1, <0.2`, `^0.2`, `=0.1.0`, pre-release, and an unparseable requirement (manifest error, not a crash).

## 5. Crash isolation and the recovery notice
- **Crash test trigger:** Comfort Lab gets a menu item **"Crash test (closes the game)"** that panics from inside a running Bevy system. Comfort Lab is our test room, so no shipping game carries this. For CI, the same panic is reachable with `comfort_lab --crash-test` (all builds), which panics after the first rendered frame, or in self-check mode before any window when there is no GPU.
- **Panic details:** the game's panic hook (Phase 1) already appends to `panic.log` in its save folder; it also writes a one-line `last-panic.txt` (message + location, truncated to 300 characters). The launcher reads it after a non-zero exit (only if it is newer than the launch time).
- **Windows crash codes:** exit codes such as `0xC0000005` (access violation), `0xC0000409` (stack buffer overrun / fail-fast) and `0xC000013A` (closed with Ctrl+C / console close) get plain-language text; Rust's panic exit (101) says "the game hit an error".
- **Recovery notice** (replaces the Phase 3 single-button notice): title "Comfort Lab closed unexpectedly", one line of what happened (panic message or exit-code text), the log path, and two buttons: **Try again** (relaunch) and **Back to library** (default). Big enough to read from the couch; fits at 175%.
- **Crash loop guard:** if the same game crashes within 10 s of starting three times in a row, Try again is hidden and the notice says so.
- The launcher's own panic path is unchanged (it can't show a notice about itself); its `panic.log` is in the launcher's save folder.

## 6. Clean-machine readiness (Windows)
- **No Visual C++ runtime dependency:** build Windows release binaries with the static CRT (`-C target-feature=+crt-static` for `x86_64-pc-windows-msvc`, in `.cargo/config.toml`). CI lists each `.exe`'s DLL imports (`dumpbin /dependents`) and fails on anything outside a small allowlist of Windows system DLLs.
- **Release zip:** `cargo xtask release` builds the bundle in release mode and zips it as `couch-bonbon-<version>-windows-x64.zip`, with `README.txt` (unzip, run `couch_launcher.exe`, SmartScreen "More info → Run anyway" note for unsigned programs, where logs are, how to add `.couch` games). CI uploads this zip.
- **Fresh-profile run in CI:** `check-bundle` already uses an empty temporary home. Add: run it with `PATH` reduced to `C:\Windows\System32;C:\Windows`, no `CARGO_*`/`RUST*` variables, from a copy of the unzipped release in a folder with spaces and non-ASCII characters (`C:\Temp\Couch Bonbón test\`).
- **Size trim:** release profile `strip = true`, `opt-level = 3`, keep `lto = "thin"`; drop unused Bevy features per binary where safe (measured, before/after sizes in the status table). Target: noticeably smaller than today's 80 MB zip, but correctness wins over size.
- **GPU fallback note:** Bevy needs DirectX 12 or Vulkan. If the clean laptop's GPU can't start Bevy, the game exits non-zero and the launcher shows the notice; the launcher itself would fail before showing anything, so its startup failure is written to `logs/couch.log` and to a message box (release builds only, Windows).

## couch_core changes
- `last-panic.txt` written by the panic hook.
- `--crash-test` flag handled in `couch_app` (panics after the first frame; in self-check mode, at once).
- Release Windows: a message box if the app fails before a window exists (renderer start failure), since there is no console (D-021).

## Carry-overs / not changing
- Focus return and input handover (Phase 3) are not changed in Phase 4, so the first hardware test checks the code as built.
- Games run directly still show their console window (D-016/D-021) until the first hardware pass.

## Tests
- `couch_contract::archive`: zip-slip paths, absolute/UNC/drive paths, symlink entries, zip bomb ratio, size limit, missing manifest, missing entrypoint, valid round trip.
- `couch_pack`: packs Comfort Lab and Bonbon Rover templates into `.couch` and reads them back (file list and manifest equal the folder package).
- Launcher registry: `.couch` discovered, unpacked once (second scan doesn't unpack again), changed archive re-unpacked, old copy removed, broken archive greyed with reason, duplicate rule.
- Version matrix (scan / launch / game start).
- Supervisor: launches a real panicking program; launcher check `--check-launch` adds a real Comfort Lab `--crash-test` run and expects the panic message in the notice text.
- Recovery notice: Try again relaunches; crash-loop guard after three quick crashes.
- CI Windows: DLL import allowlist; release zip; clean-environment run from a path with spaces and non-ASCII characters.

## Docs
- `docs/PACKAGING.md`: making a `.couch` with `cargo couch`, the archive rules, where to drop it.
- README: release zip download, clean-machine steps, SmartScreen, `.couch` games.
- `docs/Phase-4-Digest.pdf`: combined Phases 1–4 test guide (Phase 3's focus-return check first, then the clean-laptop install).
- Screenshots: unpacking card, broken archive, recovery notice (panic message), recovery at 175%.

## Build order (risk first)
1. Static CRT + DLL allowlist + release zip in CI (cheapest way to find clean-machine blockers early).
2. Archive reader with its safety tests (`couch_contract::archive`).
3. Crash test path + `last-panic.txt` + recovery notice + Windows CI crash check.
4. `couch_pack` + `cargo couch` CLI; `xtask` switched to it.
5. Launcher `.couch` discovery and unpacking.
6. Version gates and matrix.
7. Size trim (measured), clean-environment CI run, docs, screenshots, digest.

## Open questions for the owner (proposed defaults)
1. **How `.couch` games get in:** the launcher unpacks `.couch` files from the packages folder automatically into a private folder (proposed), or you unzip them yourself.
2. **Crash test:** a menu item in Comfort Lab only (proposed), rather than a secret button combination in every game.

## Deviations from the spec
- The spec mentions "compressed .couch packages or standalone zip bundles": both are zip files here; `.couch` is one game, the release zip is the launcher plus bundled games.
- `cargo couch` is a separate tool crate (`tools/cargo-couch`) plus a library (`crates/couch_pack`), not part of the launcher.

## Out of scope
Code signing (needs a paid certificate), an installer (MSI/MSIX) or Start-menu entry, auto-start on boot, automatic updates, downloading games from the internet, Linux release zip polish, Joy-Con (D-008), force-kill of hung games (D-004).

## Risks
- **Untested foundations** (D-024): Phases 1–3 haven't run on the TV laptop; Phase 4 adds a release path on top. Mitigation: no changes to focus/input handover; combined checklist keeps those items first.
- **Static CRT and Bevy dependencies:** some crates may pull a DLL that isn't on a clean machine. The CI import check catches it.
- **SmartScreen / antivirus** may warn about or quarantine unsigned programs, or slow the first unpack. Documented; signing is out of scope.
- **GPU on the second laptop** might not support DirectX 12/Vulkan; then nothing Bevy-based can run there. Only the hardware test can tell.
- **Unpack cost:** a large game unpacks on first scan (seconds to minutes). The card shows progress; unpacking runs in the background.
