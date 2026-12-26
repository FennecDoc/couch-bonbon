# Decisions Log

Decisions that refine or override `docs/SPEC.md`. Newest at the bottom. Each entry: context → decision → consequence.

## D-001 Verification responsibility
- **Context:** All phase exit criteria require an HDMI TV and physical controllers; the build environment has neither.
- **Decision:** "Done" from the build side = compiles (Linux + Windows), automated tests pass, headless screenshots look right. Hardware sign-off (TV, DualSense, Switch Pro) is done by the project owner on the target laptop.
- **Target platform:** Windows 10 laptop over HDMI. Owner pulls builds/binaries to test.

## D-002 Keyboard fallback (replaced by D-031)
- A keyboard fallback is allowed in **debug builds only** (`cfg(debug_assertions)`). Release builds remain gamepad-only.

## D-003 In-game settings & pause live in the game process
- **Context:** Spec passes settings once at launch but also promises live sliders and a global pause menu while games run, while the launcher is suspended.
- **Decision:** The pause menu and comfort overlay live inside each game via `CouchCorePlugin`. Changes are written to `comfort.toml`. No live launcher↔game IPC in v1; the launcher re-reads `comfort.toml` when the game exits.

## D-004 Hung games
- No gamepad force-kill in v1. If a game freezes, the user closes it with the laptop keyboard/mouse (e.g. Alt+F4 / Task Manager). The launcher must handle the resulting non-zero exit gracefully.

## D-005 Compatibility contract is a Bevy-free crate
- **Context:** Games statically link Bevy and `couch_core`, so versioning games against the `couch_core` crate would couple them to the launcher's Bevy version, defeating process isolation.
- **Decision:** A separate crate, `couch_contract`, with **no Bevy dependency**, defines the manifest schema, comfort settings schema, platform paths, and launch protocol. It carries its own `CONTRACT_VERSION`; `runtime_version_req` in manifests is checked against it. The launch contract is fixed in Phases 1–2 (before the Phase 2 game consumes it).

## D-006 Display mode
- Borderless fullscreen at the monitor's current desktop mode. No resolution/refresh-rate switching (not possible in borderless; exclusive mode avoided). Present mode FIFO (V-Sync) by default, Mailbox optional.
- Monitor choice: a saved preference if set, otherwise the primary monitor. (A largest-monitor heuristic may be added if the primary is the laptop panel in practice.)

## D-007 Comfort "enforcement" scope
- **Enforced by the runtime** (applies to every game using `CouchCorePlugin`): UI scale, gamma/brightness cap, night dimming, blue-light reduction.
- **Cooperative flags** (games must respect them): disable camera shake, suppress screen flashes, bloom/luminance ceiling. Exposed as a resource games read.

## D-008 Controllers
- v1 supports **DualSense** and **Switch Pro**. Joy-Cons deferred (a pair appears as two devices).
- "Bottom face = Confirm, Right face = Back" is **positional**: on Switch the bottom button (labelled B) confirms. Glyphs show the label printed on the physical button.
  (Superseded for the Switch Pro by D-036: A confirms.)

## D-009 Player assignment (2+ players)
- Shared "Join" screen provided by `couch_core` (FIFA-style): each pad presses Confirm to join, then moves its icon left/right into a player slot; everyone confirms to start. The result is a `PlayerSlots` resource mapping slot → gamepad.
- Games declare `players` (min/max) in the manifest. Single-player games skip the screen: the pad that pressed Confirm first is Player 1. Games may opt out and do their own assignment.
- Built in Phase 2 alongside the first game.

## D-010 Art, glyphs & licensing
- No trademarked console glyph art. Button prompts are a CC0 icon pack or drawn procedurally. Game art is CC0, procedural, or original art made for the game (D-042). Fonts are OFL.
- Repo licence: **MIT OR Apache-2.0** (Rust ecosystem convention). Confirmed by the owner on 2026-12-18, when the repo was made public (so CI runs on free GitHub runners); `LICENSE-MIT` and `LICENSE-APACHE` added, copyright "The Couch Bonbon Contributors".

## D-011 Naming
- Product: **Couch Bonbon**. Crates: `couch_contract`, `couch_core`, `couch_launcher`, …. Data/config folder name: `couch_bonbon`. Package IDs: reverse-DNS chosen by each creator (example: `org.couchbonbon.<game>`). Default, owner may override.

## D-012 Paths (resolved via the `directories`-style platform conventions)
| Purpose | Windows | Linux |
|---|---|---|
| Config (`comfort.toml`, launcher settings) | `%APPDATA%\couch_bonbon\config\` | `~/.config/couch_bonbon/` |
| Saves | `%APPDATA%\couch_bonbon\saves\<save_namespace>\` | `~/.local/share/couch_bonbon/saves/<save_namespace>/` |
| User-installed packages | `%APPDATA%\couch_bonbon\packages\` | `~/.local/share/couch_bonbon/packages/` |
| Bundled packages | `<launcher dir>\games\` | `<launcher dir>/games/` |

## D-013 Manifest hardening
- `entrypoint` binary is per-platform (`windows`, `linux`); both optional, at least one required.
- `binary`, media paths and `save_namespace` are validated: relative, no `..`, no absolute/drive/UNC paths; `save_namespace` is `[a-z0-9_-]+`.
- Optional badge fields (e.g. `target_fps`) feed launcher badges.
- "Sandboxed saves" is a directory convention, not a security boundary.

## D-014 Deferred
- CPU/GPU temperature telemetry (platform-specific).
- Gamepad-driven force-kill of a hung game (see D-004).

## D-015 Phase 1 approved pending hardware test
- **Date:** 2026-12-10.
- **Decision:** The owner approved Phase 1 before testing on Windows. Fixes found in hardware testing (checklist in `docs/Phase-1-Digest.pdf`) are carried into Phase 2 rather than reopening Phase 1.

## D-016 Combined hardware testing for Phases 1 and 2
- **Date:** 2026-12-10.
- **Context:** The owner can't test Phase 1 on the TV yet and wants to proceed.
- **Decision:** Phase 2 starts now. Hardware testing of Phases 1 and 2 is done together after Phase 2; fixes from it go into **Phase 3**. This supersedes D-015's "fixes go into Phase 2".
- **Consequence:** Phase 2 adds Windows CI runtime checks (a GPU-free `--self-check` of the packaged game, headless input tests) to catch platform problems before the hardware pass. The Windows console window stays visible until after the first hardware pass.

## D-017 Master volume as a comfort setting (confirmed by owner)
- **Decision:** `ComfortSettings` gains `volume` (0–1, default 0.8), applied to Bevy's global volume and shown in the comfort menu. It is an additive field with a serde default, so contract 0.1.x is unchanged and older `comfort.toml` files still load.
- **Known gap (Phase 3):** older binaries drop unknown keys when they re-save `comfort.toml`.

## D-018 Phase 2 game: *Bonbon Rover* (confirmed by owner)
- An original low-poly arena game for 1–2 players: drive a rover and collect glowing bonbons in a 90 s round. Procedural meshes and synthesised audio only (D-010). It uses the D-009 join screen; when the second player is in, both share one camera (no split screen).

## D-019 Phase 2 approved
- **Date:** 2026-12-10.
- **Decision:** The owner approved Phase 2 and it was merged into `main`, now the repository's default branch. The owner kept the defaults: D-017 (volume), D-018 (Bonbon Rover), and solo play through the join screen (three presses).
- **Consequence:** Phase 1 and Phase 2 hardware testing is still pending (D-016). Its fixes go into Phase 3.

## D-020 Phase 3 starts; hardware testing of Phases 1–3 combined
- **Date:** 2026-12-10.
- **Decision:** The owner asked to plan and build Phase 3 (launcher) before any hardware testing. Phases 1, 2 and 3 are tested together once Phase 3 is built; fixes from that test follow it. This supersedes D-016/D-019's "fixes go into Phase 3".

## D-021 Console windows with the launcher (confirmed by owner)
- **Date:** 2026-12-10.
- **Decision:** The release launcher has no console window (`windows_subsystem = "windows"`); debug builds keep one. Games started by the launcher get no console (`CREATE_NO_WINDOW`); their output goes to `logs/games/<id>-last.log` in the launcher's data folder. Games run directly still show their console until after the first hardware pass (D-016).
- **Why:** a visible console can be the window Windows activates when a game exits, which would leave the launcher without focus (and, with the Windows.Gaming.Input backend, possibly without controller input).

## D-022 Launcher library details (default, owner can veto)
- **Date:** 2026-12-10.
- **Decision:**
  - A package with missing card or hero art still plays; the launcher shows a coloured card with the game's initials and logs a warning.
  - "Recently played" is a small corner list (top right, up to 3), not a second full row, so the library never moves off screen. It is hidden on narrow screens.
  - At large Text & UI sizes the launcher hides the brand line and the game description, then shrinks the whole screen just enough to fit.
- **Details:** `docs/plans/phase-3.md`, "Deviations from the spec".

## D-023 Phase 3 approved
- **Date:** 2026-12-10.
- **Decision:** The owner approved Phase 3 (launcher) and it was merged into `main`. D-022's library defaults stand unless the owner vetoes them.
- **Consequence:** Combined hardware testing of Phases 1–3 is next (`docs/Phase-3-Digest.pdf`); fixes from it follow before Phase 4.

## D-024 Hardware testing moves after Phase 4
- **Date:** 2026-12-10.
- **Decision:** The owner cannot test yet and asked to postpone hardware testing until Phase 4 is built. Phases 1–4 are then tested together on the TV laptop (and the Phase 4 clean secondary machine); fixes follow that test. Supersedes D-020/D-023's "fixes before Phase 4".
- **Consequence:** Phase 4 builds on behaviour no one has seen on Windows hardware yet, above all focus return after a game (Phase 3 checklist item 1). Phase 4 avoids changing that path, and the combined checklist keeps it first.

## D-025 Phase 4 plan approved (confirmed by owner)
- **Date:** 2026-12-10.
- **Decision:** The owner approved `docs/plans/phase-4.md` with both proposed defaults: the launcher unpacks `.couch` files from the packages folder automatically into a private folder; the crash test is a Comfort Lab menu item only. Hardware testing of Phases 1–4 follows Phase 4 (D-024).

## D-026 Phase 4 build defaults (default, owner can veto)
- **Date:** 2026-12-10.
- **Decision:**
  - A game given a launch contract it wasn't built for quits at once with exit code 78 and a one-line reason; the launcher shows "It refused to start: …". No in-game error screen.
  - Release programs drop their symbol table (`strip = "symbols"`): smaller downloads; panic messages and their file:line stay, backtraces lose function names. Unused Bevy features are not trimmed until after the hardware test.
  - Unpacked `.couch` games live in the OS cache folder (`%LOCALAPPDATA%\couch_bonbon\unpacked\`) and can be deleted at any time.
  - A release program that fails before its first frame shows a Windows message box only when the user started it directly; never for a game the launcher started, and never during `--self-check` / `--check-launch`.
  - Debug-only test hook `COUCH_UNPACK_DELAY_SECS`.
- **Details:** `docs/plans/phase-4.md`, "Status" and "Deviations found while building".

## D-027 Phase 4 approved
- **Date:** 2026-12-10.
- **Decision:** The owner approved Phase 4 (packaging, compatibility, release) and it was merged into `main` after CI passed on the final commit. D-026's build defaults stand unless the owner vetoes them.
- **Consequence:** Combined hardware testing of Phases 1–4 is next (`docs/Phase-4-Digest.pdf`, D-024); fixes from it follow before the next phase.

## D-028 Phase 5 plan approved: close a frozen game from the controller; 2D example game
- **Date:** 2026-12-10.
- **Decision:** The owner approved `docs/plans/phase-5.md` with both proposed defaults:
  - Holding Select + Pause for 3 seconds closes a game only when it has stopped drawing for 2 seconds (a game thread in `couch_core` watches for it). Healthy games ignore the hold. **Replaces D-004** (keyboard only) and D-014's force-kill line.
  - The launcher-side backup (for a game whose whole process is stuck) waits for the hardware test, which shows whether the launcher gets controller input in the background on Windows.
  - Firefly Meadow, an original 2D co-op game, ships in the release zip.

## D-029 Phase 5 build defaults (default, owner can veto)
- **Date:** 2026-12-10.
- **Decision:**
  - Contract **0.1.1**: exit code 79 means "closed by the player"; comfort `[input] lifeline` (default on). Additions only, so 0.1.0 and 0.1.1 launchers and games accept each other.
  - The game's watcher writes one line to the game's own log and its last-run log, then ends the process at once (no exit handlers); it only runs in games started by the launcher.
  - Windows: games started by the launcher switch off "Not Responding" window ghosting, so the frozen window keeps the focus and the controller input.
  - The launcher logs how many controller button changes reached it while a game was in front (diagnostics only).
  - Debug-only hooks: `COUCH_LIFELINE_SIMULATE`, `FIREFLY_ROUND_SECS`, `FIREFLY_PHOTO`. Test flag `--freeze-test[=hold]` in all builds, like `--crash-test`.
- **Details:** `docs/plans/phase-5.md`, "Status" and "Deviations found while building".

## D-030 — Phase 5 approved and merged (2026-12-11)
- The owner asked to merge Phase 5 into main once CI passed. The merge is a fast-forward to the commit that adds this
  entry, made only after CI (Linux and Windows) is green on that exact commit. Earlier runs on the branch: 48608645385
  (468d15a) and 48685066180 (8b09344, review fixes), both green.
- That last commit also holds the final review fixes: lantern rings stay clear of the HUD at every text size, and an
  unplugged player's chip reads "No controller".
- Still waiting for the hardware test (D-024): real controllers closing a frozen game on Windows, two controller
  readers in one process on Windows, whether the launcher receives controller input in the background while a game
  runs, the lifeline's foreground hand-back with a real window, and reconnecting with real controllers.

## D-031 — Phase 6 approved: keyboard backup in release builds (2026-12-11)
- **Context:** first test on a real laptop: a Switch Pro Controller by USB sent nothing on Windows, and with the
  release launcher ignoring the keyboard (D-002) the owner was stuck on the library page.
- **Decision:** replaces D-002. The keyboard works in every build, in the launcher and in `couch_core` games
  (arrows/WASD, Enter/Space, Backspace, Esc, Tab, Q/E, X/Y, F3), and can join as a player. Mouse stays unsupported.
  `[input] keyboard = false` in `comfort.toml` switches it off; this setting makes the contract **0.1.2** (additions
  only; every 0.1.x accepts every other).
- The controller stays the main way to play (spec: zero keyboard/mouse *dependency*); prompts keep showing controller
  buttons.
- Also in Phase 6: the launcher hint for a missing or silent controller, and extra log lines (D in the plan). The
  join countdown (C) waits for the owner's join-order check.


## D-032 — Phase 6 approved and merged (2026-12-11)
- The owner asked to merge Phase 6 into main. The merge is a fast-forward to the commit that adds this entry, made only
  after CI (Linux and Windows) is green on that exact commit. The previous branch head 0861f5f was green (run
  48706666085).
- Merged: A (keyboard backup in release builds), B (controller hint), D (log lines for the "screen flash"). C (fairer
  joining) is not built; it waits for the owner's join-order check and can follow in a later phase.
- Still waiting for the hardware test: the keyboard on the Windows release build, the hint with a USB Pro Controller,
  the 2-second grace at start, the flash, and the Phase 5 checks (D-030).
- Next: Phase 7 (laptop heat, first-launch hardware detection), planned separately.

## D-033 — Phase 7 approved: frame cap and a calm launcher (2026-12-11)
- **Context:** the owner's laptop runs hot while Couch Bonbon runs. A review (checked at file:line) found no CPU waste;
  the graphics chip does the work: Bevy's heaviest defaults at native resolution, "Low latency" V-Sync rendering
  uncapped (Bevy falls back Mailbox → Immediate, not Fifo), and the launcher redrawing a still screen at full rate.
- **Decision:** every app built on `couch_core` caps frames (`[graphics] frame_cap`, default Auto). The cap always
  divides the refresh rate evenly (Auto: 60 → 60, 75 → 75, 120 → 60, 144 → 72, 165 → 55); under Fifo a cap at the
  refresh rate does nothing. Amends D-006: "Low latency" stays available but is capped too unless the cap is Off.
- The launcher draws about 30 times a second after 2 s without input or visible change, asks for the power-saving GPU,
  and its UI camera has no MSAA. Quick taps and stick flicks between two updates still count.
- The owner approved the Phase 7 plan (heat fixes, automatic graphics tiers with the owner's overrides, detection,
  automatic step-down) and that the build may go ahead before the laptop log arrives; the detection rule is
  calibrated with it afterwards.

## D-034 — Graphics quality tiers, detection and step-down; contract 0.1.3 (2026-12-11)
- **Decision:** `[graphics] quality` = Auto / Low / Medium / High, applied by `couch_core` to every game: MSAA
  (Off / Off / 4x), directional-light shadows (off / 1 cascade 1024² / 2 cascades 2048², reaching `ShadowReach`,
  default 80 m), bloom (off / on / on). Every tier is lighter than Bevy's defaults. The player's choice always wins.
- Each app detects its own tier from its own GPU adapter and monitor (the launcher and a game can use different chips).
  Provisional rule: software or virtual GPU, or a built-in chip on more pixels than 1920×1200 → Low; a built-in chip
  on 1920×1200 or fewer, or an unknown kind → Medium; a graphics card → High. Medium and Low are much lighter than
  before; High only a little (about 8% here), so a graphics-card laptop on a 60 Hz screen runs about as before on Auto.
  Re-detected at every start and when the monitor changes.
- Games record what they detected (shown in the launcher's settings) and say once per new hardware which tier Auto
  chose. On Auto, a game with more than 20% late frames over a full 10 s window (at least 30 frames) drops one tier
  and remembers it for that hardware; never in the launcher, on a software renderer, at Low, while paused or unfocused, or within 15 s of a
  change. Choosing Auto again in Settings forgets the step-down ("detect again").
- `[graphics]` is additive; unknown values fall back to Auto; per-hardware memory is stored as arrays so removals
  survive the save merge. Contract **0.1.3**; every 0.1.x accepts every other.

## D-035 — Phase 7 approved and merged (2026-12-11)
- The owner asked to merge Phase 7 into main. The merge is a fast-forward to the commit that adds this entry, made only
  after CI (Linux and Windows) is green on that exact commit. The previous branch head fd57095 was green (run
  48759212556).
- Merged: A (frame cap), B (calm launcher), D (graphics tiers and first-launch detection), E (step-down on Auto),
  settings rows, contract 0.1.3. Not built: C (fairer joining, waits for the join-order check) and H (drawing below
  full resolution, waits for the laptop log).
- Windows CI measured `sleep(1 ms)` overshoot at 0.53 ms median, 0.54 ms worst: inside the cap's 1.5 ms early wake,
  so no finer Windows timer (`timeBeginPeriod`) is needed.
- Still waiting for the laptop test: GPU % and temperature before and after, the Rover log (how Windows reports the
  chip, which calibrates the detection rule), `present_mode`, and the Phase 5 and 6 hardware checks (D-030, D-032).

## D-036 — A confirms on Switch Pro controllers (2026-12-11)
- Supersedes D-008's positional rule for the Switch Pro only: the owner asked for "A confirm on Pro Controllers, like
  a Switch". On a Nintendo-family controller Confirm is A (right face button) and Back is B (bottom); other buttons
  and all other controllers are unchanged. The binding follows the controller's own detected family, never the
  button-label setting, and prompts are derived from the binding.
- Detection by name only counts "Nintendo", "Switch", "Joy-Con" or a bare "Pro Controller" as Switch layout; the USB
  vendor id still decides first.
- The join screen redraws only on a real change and never shows a frame at full size before it is scaled (the Firefly
  Meadow flicker). From the owner's test, joining worked in Bonbon Rover, so the Phase 6 join-order trap (C) was not
  seen; C stays unbuilt unless it comes back.
- Plan and evidence: `docs/plans/phase-7-fixes.md`. Unverified on hardware until the owner's laptop check.

## D-037 — Phase 7 fixes approved and merged (2026-12-11)
- The owner asked to merge the fixes (Switch Pro: A confirms, D-036; join screen flicker) into main. The merge is a
  fast-forward to the commit that adds this entry, made only after CI (Linux and Windows) is green on that exact
  commit. The previous branch head 4cc5433 was green (run 48828110893).
- Still waiting for the laptop check (`docs/plans/phase-7-fixes.md`): A confirms and the prompt shows A, two Pro
  Controllers each join with A in Firefly Meadow without flicker, A boosts in Bonbon Rover; plus GPU % before and
  after for the benchmarking and optimization work that follows.

## D-038 — Phase 8 plan approved: install and remove games from the launcher (2026-12-18)
- The owner approved `docs/plans/phase-8.md`, including double-click install on Windows (E: a per-user `.couch` file
  type and one launcher at a time).
- Changed at approval: **the player chooses where to look** with a controller-driven folder browser (Recent folders,
  Downloads, Desktop, drives) instead of an automatic search of fixed places.
- Defaults kept: no downgrades; saves are always kept on Remove; the original file is never moved or deleted; a
  double-clicked file only opens the confirmation. `.couch` files copied into the packages folder by hand still work
  (D-025).

## D-039 — Phase 8 approved and merged (2026-12-18)
- The owner asked to merge Phase 8 into main. The merge is a fast-forward to the commit that adds this entry, made only
  after CI (Linux and Windows) is green on that exact commit. Commit 03f60b7 was green (run 50264276119).
- Merged: the Add games tile and controller folder browser, install with a copy check and progress (updates replace
  the older version, no downgrades), Game options with Remove (saves kept), drag and drop, and on Windows double-click
  install through a per-user `.couch` file type with one launcher at a time and a Settings switch (on by default).
- Deviations are listed in `docs/plans/phase-8.md`: the folder list draws at most 500 rows, cancelling a copy does not
  ask first, the update arrow is written as "Update from X to Y", and `.couch` files use a generic Explorer icon.
- The repo was made public the same day so CI runs on free GitHub runners; licence confirmed (D-010). The Windows CI
  job's limit is 240 minutes, for runs that start without a build cache.
- Still waiting for the laptop check (`docs/Phase-8-Digest.pdf`): install from Downloads and a USB stick, Explorer
  double-click with and without the launcher open, Remove, and the Settings switch; plus the Phase 7 checks (D-037).

## D-040 — Phase 9 plan approved: installing Couch Bonbon itself (2026-12-18)
- The owner approved `docs/plans/phase-9.md` with **Inno Setup 6** as the installer tool: a per-user Windows installer
  (no admin password) into `%LOCALAPPDATA%\Programs\Couch Bonbon\`, a Start menu shortcut, an installed-apps entry,
  in-place updates that keep settings, saves and installed games, no downgrades, and an uninstall that keeps data
  unless the player says otherwise. Couch Bonbon gets its own icon; the owner picks it from three candidates.
- Defaults kept: desktop shortcut off, "Start Couch Bonbon now" on, publisher "Couch Bonbon", same-version reinstall
  allowed as a repair. The `.couch` file type stays in `filetype.rs`; the installer calls the launcher to set or
  remove it. The zip stays as the portable option.
- The installer can be built and tested only on Windows (CI and the owner's laptop), not in the Linux build
  environment. It is unsigned, so SmartScreen warns.

## D-041 — Phase 9 approved and merged (2026-12-19)
- The owner asked to merge Phase 9 into main. The merge is a fast-forward to the commit that adds this entry, made only
  after CI (Linux and Windows) is green on that exact commit. Commit a136292 was green with the full install test (run
  50323766671).
- Merged: Couch Bonbon's icon (B, a sofa with a sweet; a simpler drawing below 32 px) on the launcher exe, its window,
  the Start menu, Installed apps, the installer and `.couch` files; a per-user Inno Setup installer (no admin password,
  Start menu, Installed apps entry, updates and same-version repairs that keep your data, downgrades refused, uninstall
  refused while Couch Bonbon runs, "remove your data?" defaulting to No, `/REMOVEDATA` for silent runs); the launcher
  flags `--register-filetype` / `--unregister-filetype`; `cargo xtask installer`; and an eight-step install test in
  Windows CI. The zip stays as the portable option.
- Deviations are listed in `docs/plans/phase-9.md`: CI uses the runner's Inno Setup (6.7.1) with a pinned fallback,
  `README.txt` describes both the zip and the installer, and every build is still version 0.1.0.
- Still waiting for the laptop check (`docs/Phase-9-Digest.pdf`, page 2): the installer's pages, the icon on a real
  desktop, the "close it first" prompt, the uninstall question and SmartScreen; plus the Phase 7 and 8 checks.

## D-042 — Original art allowed in games (2026-12-24)
- The owner widened the art rule in D-010: game art may be CC0, procedural, **or original art made for the game**, such as
  models and textures built in Blender. Before this, only the first two were allowed.
- Why: games with modelled, animated characters need art that can't be drawn in code.
- Unchanged: no trademarked console art, fonts are OFL, and art taken from elsewhere must be CC0.

## D-043 — The logo, and "A Bonbon Game" (2026-12-25)
- The owner chose a new logo, **The Lean**: a pink sweet leaning on the arm of an amber sofa, and a mint one leaning on it
  (two people playing together). It replaces the D-041 icon on the launcher, its window, the Start menu, the installer and
  `.couch` files. At 32 px and below the icon is a close-up of the two sweets.
- Games can open with a shared splash, **"A Bonbon Game"**: the two sweets flop onto the sofa, "Bon", "bon". It is off
  unless a game calls `with_splash()`. Bonbon Rover has it as the example. The launcher itself doesn't show it.
- It is drawn live from 4K artwork rather than played as a video: it stays sharp on any TV, takes about 240 KB, and the
  comfort filters and the volume setting apply. Any button skips it.
- The lettering is Bagel Fat One (OFL 1.1), shipped only as pictures. All sounds are our own, made in code.
- The logo and the name have not been checked against existing brands. Do that before a public release.

## D-044 — Foil sweets in the logo (2026-12-26)
- The owner asked for a realistic, premium shine and chose, from three versions, **foil wrappers with silver stripes** on a
  softer, satin sofa. The shapes and poses of The Lean (D-043) are unchanged.
- The foil is worked out by our own code (`docs/brand/source/foil.py`): creases and pleats that reflect a small photo studio.
- The splash lights the same foil live, so the lights slide over the sweets as they land, and one glint crosses the finished
  logo. The artwork grows from about 240 to 650 KB.
- Icons of 64 px and below keep the flat drawing, because the foil gets busy there.
