# Phase 3 Plan — Couch Launcher & Out-of-Process Execution

Branch: `phase-3/launcher`. Hardware testing of Phases 1, 2 and 3 is done together after Phase 3 is built; fixes from it follow (D-020).

## Status (build done, awaiting owner approval)
| Exit criterion | Result | Evidence |
|---|---|---|
| Bundle for Linux and Windows | Done | `cargo xtask bundle`; Windows CI uploads `couch-bonbon-windows-x64` |
| Finds packages, shows them, launches, waits, comes back with input | Done on Linux (Xvfb + openbox) | `--check-launch`; end-to-end run; `tests/handover.rs`; screenshots below |
| Crash → 10-foot notice | Done | `crash-notice.png` (exit code 3 + log path) |
| Comfort round trip | Done | game → launcher: game set night dim 15 %, launcher reloaded it (`comfort-change-carried-back.png`); launcher → game: settings saved before launch (`tests/handover.rs`) |
| Tests, clippy, fmt, Windows cross-check | Done | 99 tests; clippy clean for Linux and the Windows target |
| Windows CI (`check-bundle` launches both games through the real supervisor) | Done | run 48500985586 on 21f0672: both games "[ OK ] started by the launcher", "launcher check passed", 80 MB artifact |
| Focus return on Windows | **Not verified** — top hardware-test item | needs a real Windows PC + TV |

Screenshots: `docs/screenshots/phase-3/`.

## Exit criteria (adapted per D-001)
Build side:
- `cargo xtask bundle` produces `dist/couch_bonbon/` (launcher exe + `games/bonbon_rover/` + `games/comfort_lab/`) for Linux and Windows (CI artifact).
- The launcher finds both packages, shows them in a carousel with hero art, launches the selected game as a separate process, waits, and comes back to the front when the game exits, with input working again.
- A failing or crashing game (non-zero exit) brings the user back to the launcher with a 10-foot notice, never a dead screen.
- Comfort changes made inside a game show up in the launcher when it returns; changes made in the launcher's settings overlay apply to the next game.
- Tests cover the registry scan, the supervisor (real child processes), recent-games persistence and the launcher's input handover. clippy, fmt, Windows cross-check and Windows CI are clean.

Owner side (hardware, combined Phases 1–3): power on, start the launcher, browse, launch Bonbon Rover, play, quit back, change a comfort setting — DualSense or Switch Pro only.

## Launcher app (`crates/couch_launcher`, Bevy + couch_core)
The placeholder binary becomes a real Bevy app built with `couch_app` (it gets the TV window, comfort filters, glyphs, pause/settings menu and logging for free).

1. **Registry (`registry.rs`, pure, no Bevy).**
   - Scan `<launcher exe dir>/games/*/manifest.toml` (bundled) and `CouchPaths::packages_dir()/*/manifest.toml` (user-installed, D-012).
   - Each entry: `Package` (validated with `couch_contract`), source (bundled/user), and a status: `Ready`, `Incompatible { needs }` (contract version check), `Broken { reason }` (bad manifest, missing entrypoint for this platform, missing files).
   - Duplicate package ids: the user-installed copy wins if its version is higher; otherwise bundled; a warning is logged.
   - Broken and incompatible games are still listed, greyed, with a reason, so the user is not left wondering where a game went.
2. **Library screen (`library.rs`).**
   - Horizontal carousel of cards (icon + title) with a focus ring; D-pad/stick left/right with repeat (existing per-pad nav), wraps at neither end; smooth scroll to keep focus centred.
   - Hero banner behind it: the focused game's `hero.png`, title, synopsis, badges from the manifest (`60 FPS`, `1–2 Players`, `DualSense · Switch Pro`).
   - "Recently played" row above the library (up to 5) from launcher state; Up/Down moves between rows. Hidden when empty.
   - Hero and icon PNGs are outside the launcher's asset root, so they are read off-thread and turned into images with `Image::from_buffer`. A missing or bad image falls back to a procedural placeholder card.
   - Confirm = launch; the pause/menu chord opens the comfort settings overlay; Back on the library asks "Quit Couch Bonbon?" (Confirm/Back).
   - Empty library: a 10-foot message naming the folders it looked in.
3. **Settings overlay.** Reuse the `couch_core` comfort menu (D-003): same rows, saved to `comfort.toml`. Add a read-only "System" panel: display resolution, refresh rate, runtime/contract version, package folders.
4. **Launch & supervise (`supervisor.rs`, pure std).**
   - Before spawning: save comfort and launcher state; build `LaunchContext` (contract version, package id/dir, comfort path, save dir, monitor name, launcher pid) and pass it in `COUCH_LAUNCH`.
   - Spawn the entrypoint with the package dir as working directory and a clean environment for our own variables: dev-only `COUCH_*` / `BONBON_*` / `BEVY_ASSET_ROOT` / `CARGO_*` variables are removed (debug builds may pass some through with `COUCH_CHILD_ENV`). stdout/stderr go to `logs/<package>-last.log` under the launcher's log dir.
   - A background thread waits on the child, sends the exit status over a channel and wakes the event loop at once (winit proxy / redraw request), so return doesn't wait for the next low-power tick.
   - Environment: our variables are removed by an explicit list (not a prefix match), and a test checks that a launched child writes only under the `LaunchContext` directories.
   - On Windows the child is started with `CREATE_NO_WINDOW` so no console appears on the TV; its output already goes to the log.
   - Spawn failure (missing exe, permissions) shows the same notice as a crash, with the reason.
5. **Waiting mode (`handover.rs`).**
   - While a game runs: all launcher input is suspended at the source (`CouchInput::suspend`, below; `GameplayGate` alone would not stop menu navigation or the menu chord), so the launcher never reacts to presses meant for the game; `WinitSettings` switches to `reactive_low_power` (≈1 redraw/s), audio paused, a "Bonbon Rover is running…" card is shown in case the launcher is ever visible.
   - The launcher window stays open (not hidden) so focus has a place to return to.
   - On exit: re-read `comfort.toml` (the game may have changed it); restore `WinitSettings::game()`; request focus. Buttons held at the moment of return are suppressed until released (existing gating), so the Confirm that quit the game can't launch it again.
   - Focus return: set `Window.focused`-request via winit's `focus_window`; on Windows, if focus doesn't arrive within ~1 s, minimise + restore as a fallback. **Risk:** Windows foreground-lock rules; this is the top hardware-test item.
   - Non-zero exit or signal: a 10-foot notice "Bonbon Rover closed unexpectedly (code 3). Its log is in …", Confirm to dismiss. (Full crash-recovery polish is Phase 4.)
6. **Launcher state (`state.rs`).** `launcher.toml` in the config dir: recently played (id + timestamp), last focused game. Atomic write; unknown keys tolerated; corrupt file → defaults.

## Packages and bundle
- Comfort Lab becomes a package too (manifest, metadata art from its own screenshots), so the library has two entries and the carousel is real.
- `cargo xtask bundle [--target] [--debug]` packages every app and assembles `dist/couch_bonbon/{couch_launcher(.exe), games/<name>/…}`; `cargo xtask self-check` runs against each game in it; a new launcher `--self-check` scans the registry and reports each game's status.
- `xtask package` handles an app with no `assets/` (Comfort Lab).
- **Spawn check (GPU-free, runs in Windows CI):** `couch_launcher --check-launch` uses the real supervisor to start every bundled game with `--self-check` under `COUCH_LAUNCH`, and asserts exit code 0, the log redirect, and that the game accepted the context (package id/entrypoint cross-check, Windows paths, no `\\?\` prefixes). It also launches one deliberately failing child and expects the failure to be reported. This is the only Windows evidence for the launch path before hardware testing.
- CI (Windows): `cargo test` adds `-p couch_launcher`; builds the bundle, runs the launcher self-check, the spawn check and the games' self-checks, uploads `couch-bonbon-windows-x64` (now the full bundle). The separate Bonbon Rover artifact is dropped.

## couch_core changes
- **Input suspension:** `CouchInput::suspend(reason)` drops every input at the source (per-pad, aggregate nav, menu chord, join). After resuming, input stays dead until one frame in which no button is held, so a press+release landing in the return frame can't act (the `dpad_tap` lesson).
- **Launcher mode for the menu:** launcher wording ("Settings" rather than "Paused"; "Quit Couch Bonbon" asks first), plus a read-only System panel and a stick visualiser (deadzone ring + live stick dot), which SPEC §3.3 asks for and the menu lacks today.
- **Comfort reload:** `ComfortSettings` can be re-read from disk on request and re-applied (filters, UI scale, volume).
- **Perf stats pause** while the launcher waits, so the game's run doesn't show up as launcher stutter.
- **Windows focus hand-back:** on a clean exit a game calls `AllowSetForegroundWindow(launcher_pid)` (Windows-only, from `LaunchContext.launcher_pid`) so the launcher may take the foreground. The launcher's minimise/restore fallback stays for crashes.

## Phase 1–2 carry-overs
- `comfort.toml` keeps unknown keys on save (the gap from D-017): store a `toml::Table` of extras and write them back.
- Bonbon Rover reads min/max players from its manifest via `PackageContext` instead of hard-coding 1–2.
- Hardware-test fixes for Phases 1–2 are not here: they wait for the combined test (D-020).

## Tests
- Registry: temp dirs with good, incompatible, broken (bad TOML, missing exe, missing art), and duplicate packages.
- Supervisor: spawn real processes (`sh -c "exit 3"` / `cmd /C exit 3`, and a missing exe); exit codes come back over the channel; env stripping verified by a child that prints its environment.
- State: recent list ordering, cap, corrupt file.
- Comfort: unknown keys survive a load/save round trip.
- Handover (headless Bevy app): input gated while a child runs; a held button at return is swallowed; settings re-read on return.
- End to end (local, Xvfb): the launcher starts the debug Bonbon Rover with a script that quits after a few seconds; screenshots of the library, the running card, the return, and the crash notice (a test package whose exe exits 3).

## Docs
- D-020: Phase 3 starts; Phases 1–3 tested together after it.
- README: running the launcher and the bundle; `docs/plans/phase-3.md` status table.
- Phases 1–3 combined test digest PDF at the end of the phase.

## Build order (risk first)
1. Supervisor + input suspension + handover on a bare text list, with the Windows CI spawn check.
2. Registry + bundle + Comfort Lab package.
3. Carousel, hero banner, art loading, settings overlay additions.
4. Recently played row, carry-overs, docs.
Commit before every two-process end-to-end run (lavapipe has killed the worker once).

## Advisor review (pre-execution) — folded in
1. Windows CI must exercise the real spawn path → `--check-launch` above, plus `-p couch_launcher` in the Windows test list.
2. `GameplayGate` doesn't stop menu nav or the chord → input suspension at the source, with a clean-frame rule on return.
3. Focus return may be all-or-nothing: gilrs 0.11 uses the Windows.Gaming.Input backend by default, which may only deliver controller input to a focused window → `AllowSetForegroundWindow` from the game, minimise/restore fallback, instant wake on exit; still the top hardware-test item.
4. Console windows can steal focus → `CREATE_NO_WINDOW` for the child; the launcher's own console is an owner question (below).
5. Gaps written down: couch_core changes section, supervisor placement deviation, stick visualiser, explicit env list, no-assets packaging.
6. Risk-first build order; commit before end-to-end runs.

## Owner decision (was the open question) — D-021
Confirmed: proposed default below.

D-016 keeps the Windows console window visible until the first hardware pass. For the launcher that console can take focus when a game exits. **Proposed default:** the launcher keeps its console in debug builds only; the release launcher has no console (logs go to the log file, panics to `logs/panic.log`); games keep theirs when run directly but are started by the launcher without one.

## Deviations from the spec
- The spec puts the process supervisor in `couch_core`; it lives in the launcher crate because only the launcher spawns processes and it needs no Bevy. Easy to move later if a second host needs it.
- Missing card or hero art is a warning, not a broken package: the launcher draws a coloured placeholder with the game's initials.
- "Recently played" sits in the top-right corner (up to 3) rather than as a second full row, so it never pushes the library off screen; it is hidden on narrow screens.
- Responsive layout: at large Text & UI sizes the brand line and synopsis are hidden, then the whole library shrinks just enough to fit.
- A package with no `assets/` folder and no required assets is valid (Comfort Lab has none).
- `COUCH_CHILD_ENV` (debug builds only) separates variables with `|`, because `COUCH_SCRIPT` itself uses `;`.
- Debug builds keep line tables only (`[profile.dev]`): full debug info made each debug binary about 2 GB.
- Focus return has only been verified on Linux/openbox.
- Found and fixed during the end-to-end runs: Up from the library never reached the recent corner (automatic navigation only looks in a narrow cone), so the launcher moves between the two rows itself.

## Out of scope
`.couch` archives, `cargo couch pack`, compatibility UX beyond greying out, full crash-recovery screen, clean-machine test (Phase 4); force-kill of hung games (D-004); hiding the console window (after the first hardware pass).

## Risks
- **Focus return on Windows** (foreground lock). Mitigation: keep the launcher window open, request focus, minimise/restore fallback; test on hardware first.
- **Controllers follow focus**: with the WGI backend, a launcher that fails to get focus back may get no controller input at all.
- **Both processes see the controllers** (gilrs in each). The launcher gates all input while a game runs; on return, held buttons are swallowed.
- **Two fullscreen windows on one TV**: the game opens on the launcher's monitor (`LaunchContext.monitor`); needs the hardware check.
- Bundle size (~2 × 120 MB of Bevy); trimming is Phase 4.
