# Phase 4 Plan — Packaging, Compatibility & Distribution Readiness

Branch: `phase-4/packaging`. Hardware testing of Phases 1–4 is done together after Phase 4 is built (D-024).

## Status (build done, awaiting owner approval)
| Exit criterion | Result | Evidence |
|---|---|---|
| `cargo couch pack` / `check` | Done | Comfort Lab → one `.couch` file (4 files, 54.6 MB, check passed); Windows CI packs and checks it and uploads `couch-files` |
| Launcher picks up `.couch` files; bad ones greyed out | Done | `getting-ready-card.png`, `damaged-couch-file.png`; packed game unpacked and played end to end; 11 archive safety tests |
| Version checks at scan, launch and game start | Done | `version_matrix`, `version_gate_at_scan`, `launch_preflight_rereads_the_package`, `a_game_built_for_another_contract_refuses`; `--check-launch` runs a game with contract 0.99.0 → exit 78, "It refused to start" |
| Crash → recovery notice with the panic message, Try again / Back | Done on Linux (Xvfb + openbox) | in-game Crash test end to end; Try again relaunches; focus back in ~1 s; `crash-recovery-notice.png`, `crash-recovery-ui-size-175.png`; `--check-launch` crash case (exit 101) on Linux and in Windows CI |
| Release zip; no VC++ runtime; DLL allowlist; stripped environment | Done (Linux and Windows CI) | `cargo xtask release`; static CRT; `check-imports` (“3 programs need only Windows system DLLs”); release zip unpacked into “Couch Bonbón test” and `check-bundle` run with a minimal PATH — passed on Linux and in Windows CI |
| Size measured, trimmed where safe | Done | see "Size" below |
| Tests, clippy, fmt, Windows cross-check | Done | 132 tests (Linux and Windows CI); clippy clean for Linux and the Windows target |
| Windows CI on the final commit | Done | run 48531867127 (commit db5ea5d): both jobs green; launch checks: failing game reported (exit 1), contract 0.99.0 refused (exit 78, “It refused to start: the launcher uses contract 0.99.0, but this game was built for contract 0.1.0”), crash test reached the notice (exit 101); Comfort Lab `.couch` packed (28.4 MB), checked, unpacked and self-checked |
| Clean Windows laptop, SmartScreen, native-crash dialogs, second laptop's GPU | **Not verified** | hardware test (D-024) |

Screenshots: `docs/screenshots/phase-4/`.

### Size
- Linux release bundle before the trim: 371 MB (three programs of ~123 MB each, plus about 3 MB of pictures).
  About 37 MB of each program was the symbol table. With `strip = "symbols"` in the release profile each
  program is about 84 MB (measured on the real launcher binary).
- Windows: symbols already go into `.pdb` files, which are refused from the release, so the trim changes little
  there. Measured in Windows CI (run 48531867127): release zip **85.0 MB**, 251.7 MB unpacked (20 files);
  `couch_launcher.exe` 83.4 MB, `bonbon_rover.exe` 83.4 MB, `comfort_lab.exe` 82.1 MB, pictures about 2.5 MB.
  Comfort Lab as a `.couch` file: 28.4 MB (83.4 MB unpacked).
- Not done: removing unused Bevy features per program. Most of each program is Bevy itself (three
  copies, one per program); trimming features risks breaking rendering on hardware we haven't tested, so
  it waits until after the hardware test.

### Deviations found while building
- A game given a launch contract it wasn't built for quits at once with exit code 78 and a one-line reason on
  its output, instead of showing its own error screen. The launcher turns that into "It refused to start: …".
  (A screen in a game that can't trust its launch details would need input and display code to run first.)
- `cargo couch pack` rewrites the manifest inside the `.couch` file to keep only the target platform's
  entrypoint (comments kept), so the other platform's launcher says "no version for this computer".
- `.couch` and release zips use a fixed 1980 timestamp for every entry so the same input gives the same file.
- Unpacked games live in the OS cache folder (`%LOCALAPPDATA%\couch_bonbon\unpacked\`), not next to the
  packages, so they can be deleted any time and are not roamed.
- Fixed on the way: the launcher could crash when the library was rebuilt twice in quick succession (the
  background unpack finishing right after startup): the button-prompt update now skips pictures that were
  already removed.
- Debug-only test hook `COUCH_UNPACK_DELAY_SECS` holds the "Getting ready…" state so it can be seen and captured.
- The release `README.txt` gives the logs, settings and packages folders and the SmartScreen steps.

## Exit criteria (adapted per D-001)
Build side:
- `cargo couch pack` turns a game crate into a single `.couch` file (compressed archive). `cargo couch check <file|folder>` validates a package without running it.
- The launcher picks up `.couch` files dropped into the packages folder, unpacks them safely and shows the game. Bad or hostile archives are greyed out with a reason and never unpacked outside their own folder.
- Version checks happen at three points: scan (greyed out), launch (the launcher refuses) and game start (the game refuses an incompatible launcher). An automated matrix of version cases covers all three.
- Crash isolation: a real Bevy game that panics brings the user back to the launcher with a recovery notice that says what happened (the panic message), offers **Try again** / **Back to library**, and points to the log. The in-game panic (inside a running Bevy system) is tested end to end here on Linux with a virtual screen; Windows CI has no GPU, so there the game panics in check mode, before any window, through the real launcher path.
- A release download (`couch-bonbon-windows-x64.zip`) that runs on a clean Windows 10 machine: no Visual C++ runtime needed, no Rust, first start creates its own folders. CI checks the program's DLL list and runs the bundle checks with a stripped environment.
- Tests, clippy, fmt, Windows cross-check and Windows CI are clean.

Owner side (hardware, combined Phases 1–4): the Phase 3 checklist (focus return first), then: unzip the release on a **second laptop with no developer tools**, connect it to a TV, plug in a controller, play both games, trigger the crash test, add a `.couch` game.

## 1. `.couch` package format (`couch_archive` crate, Bevy-free)
- A `.couch` file is a **zip archive** (deflate) with the package folder's contents at its root (`manifest.toml` first, then `bin/`, `assets/`, `metadata/`). Zip because Windows can open it by hand when something goes wrong; the extension keeps it from being mistaken for a random zip.
- Reading rules (shared by the CLI check and the launcher):
  - entries must be relative paths without `..`, drive letters, UNC or absolute paths (zip-slip), no symlinks;
  - Windows-safe names: no backslashes, no `:`, no reserved names (`CON`, `NUL`, `COM1`…), no trailing dot or space, no two names that differ only in letter case;
  - limits: total unpacked size (default 4 GB), entry count (100 000), compression ratio per entry (zip bombs);
  - `manifest.toml` must parse and pass the same validation as a folder package (D-013), and the entrypoint for this platform must be in the archive.
- The reader lives in its own small crate, `couch_archive` (zip + SHA-256), used by the launcher and the packager. Games don't depend on it, so they don't compile zip code.
- After unpacking on Linux, the entrypoint gets its executable bit (zip doesn't keep it reliably).
- A small `couch_contract` version bump is **not** needed: the folder layout and manifest are unchanged; `.couch` is only a container. (`CONTRACT_VERSION` stays 0.1.0.)

## 2. `cargo couch` CLI (`tools/cargo-couch`, installed as a cargo subcommand)
- `cargo couch pack [-p <crate>] [--target <triple>] [--out <dir>]`: builds the game in release, assembles the package folder (as `xtask package` does today) and writes `<id>-<version>-<platform>.couch`. Reads the package template from `<crate>/package/` (`manifest.toml`, `metadata/`, `assets/`).
- `cargo couch check <path>`: validates a folder or `.couch` (manifest, paths, the entrypoint of **every platform the manifest declares** is present, art present, size limits, version against this launcher) and prints a pass/fail report. Only the launcher says "not for this computer".
- `cargo couch unpack <file> <dir>`: for debugging; uses the same safe reader.
- `xtask package` and `xtask bundle` call the same library code, so there is one packager. The `pack` logic lives in a library crate (`crates/couch_pack`) that the launcher does not depend on (it only needs the reader, `couch_archive`).

## 3. Launcher: `.couch` support
- The scan also looks for `*.couch` in the user packages folder and the bundled `games/` folder.
- An index (`unpacked/index.toml`: path, size, modified time, hash, folder) means unchanged archives are not even hashed: the library rescans after every game, and that must stay instant. Only a new or changed `.couch` (size or modified time differs) is hashed and unpacked, all off the main thread. It is unpacked to `%LOCALAPPDATA%\couch_bonbon\unpacked\<id>-<hash8>\` (Linux: `~/.cache/couch_bonbon/unpacked/`; `id` is safe in a folder name because the manifest already restricts it to lowercase reverse-DNS), into a temporary folder renamed into place when complete; the card shows "Unpacking…" meanwhile. Old unpacked copies of the same id are removed after a successful unpack.
- The unpacked folder is then treated exactly like a folder package (same scan, same supervisor). Archives are never run in place and never modified.
- Duplicate rule extended: folder vs `.couch` copy of the same id → the higher version wins; on a tie the folder wins (it is what a developer is editing).
- A broken archive shows greyed out with the reason ("damaged package", "unsafe path in package", "too large").

## 4. Version enforcement (three gates)
- Scan: already greys out `Incompatible` games (Phase 3). Messages split into "Needs a newer Couch Bonbon" and "Made for an older Couch Bonbon (0.1 → this is 0.2)".
- Launch: the supervisor refuses to start a package whose manifest is incompatible even if the UI let it through (defence in depth), returning `GameEnded::FailedToStart`.
- Game start: `couch_core` already checks `LaunchContext` against its own contract (`launch.rs`); add a test that an incompatible `COUCH_LAUNCH` makes the game show a readable error screen and exit non-zero, and the launcher shows that as "couldn't start".
- The gates take the contract version as a parameter, so "made for an older Couch Bonbon" can be tested while the real version is still 0.1.0.
- A table-driven test covers `^0.1`, `>=0.1, <0.2`, `^0.2`, `=0.1.0`, pre-release, and an unparseable requirement (manifest error, not a crash).

## 5. Crash isolation and the recovery notice
- **Crash test trigger:** Comfort Lab gets a menu item **"Crash test (closes the game)"** that panics from inside a running Bevy system. Comfort Lab is our test room, so no shipping game carries this. For tests, the same panic is reachable with `comfort_lab --crash-test` (all builds): with a screen it panics inside a Bevy system after the first frame (verified end to end here with a virtual screen, screenshot of the notice); in check mode it panics before any window (what Windows CI, which has no GPU, can run).
- **Panic details:** the launcher already captures each game's output in `logs/games/<id>-last.log`, and Rust prints the panic message there ("thread 'main' panicked at …"). The launcher reads the panic line from the end of that file after a non-zero exit. This works for every game, including ones built on an older couch_core, so no new game-to-launcher file is needed.
- **Native crashes on Windows:** a hard crash (not a Rust panic) can open a Windows error-reporting dialog that keeps the dead game on screen while the launcher waits. Games started by the launcher call `SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX)` at startup so they just exit; the launcher then shows its notice. On the hardware checklist.
- **Windows crash codes:** exit codes such as `0xC0000005` (access violation), `0xC0000409` (stack buffer overrun / fail-fast) and `0xC000013A` (closed with Ctrl+C / console close) get plain-language text; Rust's panic exit (101) says "the game hit an error".
- **Recovery notice** (replaces the Phase 3 single-button notice): title "Comfort Lab closed unexpectedly", one line of what happened (panic message or exit-code text), the log path, and two buttons: **Try again** (relaunch) and **Back to library** (default). Big enough to read from the couch; fits at 175%.
- **Crash loop guard:** if the same game crashes within 10 s of starting three times in a row, Try again is hidden and the notice says so.
- The launcher's own panic path is unchanged (it can't show a notice about itself); its `panic.log` is in the launcher's save folder.

## 6. Clean-machine readiness (Windows)
- **No Visual C++ runtime dependency:** build Windows release binaries with the static CRT (`-C target-feature=+crt-static` for `x86_64-pc-windows-msvc`, in `.cargo/config.toml`). `cargo xtask check-imports` reads each `.exe`'s DLL imports with a Rust PE parser (no Visual Studio tools needed, unit-testable here) and fails on anything outside a small allowlist of Windows system DLLs; CI runs it.
- **Release zip:** `cargo xtask release` builds the bundle in release mode and zips it as `couch-bonbon-<version>-windows-x64.zip`, with `README.txt` (unzip, run `couch_launcher.exe`, SmartScreen "More info → Run anyway" note for unsigned programs, where logs are, how to add `.couch` games). CI uploads this zip.
- **Fresh-profile run in CI:** `check-bundle` already uses an empty temporary home. Add: run it with `PATH` reduced to `C:\Windows\System32;C:\Windows`, no `CARGO_*`/`RUST*` variables, from a copy of the unzipped release in a folder with spaces and non-ASCII characters (`C:\Temp\Couch Bonbón test\`).
- **Size:** first measure what fills today's 80 MB zip (three copies of Bevy in three programs, assets, any stray debug files; no `.pdb` may ship). Then trim only where it is safe (unused Bevy features per program); before/after sizes go in the status table. No size target is promised; correctness wins.
- **GPU fallback note:** Bevy needs DirectX 12 or Vulkan. If the clean laptop's GPU can't start Bevy, a launched game exits non-zero and the launcher shows the notice. The launcher itself would fail before showing anything, so its startup failure is written to `logs/couch.log` and shown in a Windows message box. The message box is only for the launcher and for games run directly: a game started by the launcher must never sit on a dialog the controller can't close, so it only logs and exits.

## couch_core changes
- `--crash-test` flag handled in `couch_app` (panics inside a system after the first frame; in self-check mode, at once).
- Windows: `SetErrorMode` at startup when started by the launcher.
- Windows release, launcher or game run directly: a message box if the app fails before a window exists (renderer start failure), since there is no console (D-021).

## Carry-overs / not changing
- Focus return and input handover (Phase 3) are not changed in Phase 4, so the first hardware test checks the code as built.
- Games run directly still show their console window (D-016/D-021) until the first hardware pass.

## Tests
- `couch_archive`: zip-slip paths, Windows-unsafe names (backslash, `:`, `CON`, trailing dot, case clash), exec bit, absolute/UNC/drive paths, symlink entries, zip bomb ratio, size limit, missing manifest, missing entrypoint, valid round trip.
- `couch_pack`: packs Comfort Lab and Bonbon Rover templates into `.couch` and reads them back (file list and manifest equal the folder package).
- Launcher registry: `.couch` discovered, unpacked once (second scan doesn't unpack again), changed archive re-unpacked, old copy removed, broken archive greyed with reason, duplicate rule.
- Version matrix (scan / launch / game start).
- Supervisor: launches a real panicking program; launcher check `--check-launch` adds a real Comfort Lab `--crash-test` run and expects the panic message in the notice text (runs in Windows CI).
- End to end here (virtual screen): launcher → Comfort Lab → Crash test menu item → notice with the panic message; screenshot.
- Recovery notice: Try again relaunches; crash-loop guard after three quick crashes.
- `check-imports`: PE import parsing on a known binary.
- CI Windows: DLL import allowlist; release zip; clean-environment run from a path with spaces and non-ASCII characters.

## Docs
- `docs/PACKAGING.md`: making a `.couch` with `cargo couch`, the archive rules, where to drop it.
- README: release zip download, clean-machine steps, SmartScreen, `.couch` games.
- `docs/Phase-4-Digest.pdf`: combined Phases 1–4 test guide (Phase 3's focus-return check first, then the clean-laptop install).
- Screenshots: unpacking card, broken archive, recovery notice (panic message), recovery at 175%.

## Build order (risk first)
1. Static CRT + DLL allowlist + release zip in CI (cheapest way to find clean-machine blockers early).
2. Archive reader with its safety tests (`couch_archive`).
3. Crash test path + `last-panic.txt` + recovery notice + Windows CI crash check.
4. `couch_pack` + `cargo couch` CLI; `xtask` switched to it.
5. Launcher `.couch` discovery and unpacking.
6. Version gates and matrix.
7. Size trim (measured), clean-environment CI run, docs, screenshots, digest.

## Open questions for the owner (proposed defaults)
1. **How `.couch` games get in:** the launcher unpacks `.couch` files from the packages folder automatically into a private folder (proposed), or you unzip them yourself.
2. **Crash test:** a menu item in Comfort Lab only (proposed), rather than a secret button combination in every game.

## Advisor review (pre-execution) — folded in
1. Message box only for the launcher and games run directly; a launched game never waits on a dialog.
2. CI can't panic inside a running Bevy system (no GPU): said so; the in-system panic is tested end to end here.
3. Native crashes may open an error dialog → `SetErrorMode` + hardware checklist + risk.
4. Unpack folder named by `id`: safe, the manifest already restricts `id` to lowercase reverse-DNS.
5. No hashing of unchanged archives on every rescan (index of size + modified time); work stays off the main thread.
6. No new `last-panic.txt` convention: the panic line comes from the game output the launcher already captures.
7. Archive reader in its own crate so games don't compile zip code.
8. Windows-unsafe entry names rejected.  9. Exec bit restored on Linux.  10. `check` judges declared platforms, not the host.
11. Version gates take the contract version as a parameter.  12. PE imports read in Rust, not `dumpbin`.  13. Size: measure first, no promise.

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
- **Native crashes** may still show a Windows dialog if `SetErrorMode` isn't enough (e.g. Windows Error Reporting settings on that laptop). Checked on hardware.
- **Unpack cost:** a large game unpacks on first scan (seconds to minutes). The card shows progress; unpacking runs in the background.
