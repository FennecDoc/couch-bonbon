# Phase 5 Plan — Close a Frozen Game from the Controller & a 2D Example Game

Branch: `phase-5/close-and-2d`. Not in the original spec's four phases: the owner asked for work that isn't blocked by
the hardware test (D-024). Two items: (1) close a frozen game with the controller, replacing D-004's "use the keyboard";
(2) a small original 2D game, because the spec promises 2D and 3D games and both current games are 3D.

## Status (build done; owner approved the merge, D-030)
| Exit criterion | Result | Evidence |
|---|---|---|
| Hold Select + Pause 3 s closes a game that stopped drawing; calm notice | Done (Linux and Windows CI) | `lifeline` unit tests (hold timer, stale heartbeat); `--check-launch` freeze case: exit 79 after about 4 s, notice "You closed Comfort Lab with the controller"; end to end on a virtual screen: Comfort Lab ran normally for 13 s with the hold simulated (ignored), Freeze test → closed 2.0 s later → notice, focus back at once; `closed-with-controller-notice.png` |
| A running game ignores the hold | Done | unit test `only_a_game_that_stopped_drawing_closes`; the end-to-end run above |
| Freeze tests can't hang CI | Done | `wait_or_kill` with limits (180 s per game, 30 s for the freeze test); supervisor test `a_stuck_game_can_be_ended_and_still_reports_its_exit` |
| Firefly Meadow: 2D game on `couch_core`, packaged, listed, in the release, self-checked | Done | 9 rule tests; bundle + `--check-launch` with three games; `cargo couch pack/check` for it in Windows CI; screenshots below |
| Comfort filters on 2D, 175% text | Done | `firefly-night-dim-blue-light.png`, `firefly-ui-size-175.png`, `firefly-four-players-175.png`: lanterns pushed into the corners stay clear of the HUD at 100 % and 175 % (the playfield's edges allow for the lantern's ring and grow with the text size) |
| Firefly Meadow: 4 players, reconnect, back to title | Done (simulated controllers) | `firefly-four-players.png`; `firefly-controller-unplugged.png` (player 2's chip reads "No controller" while the game waits), `firefly-reconnect.png` (continues on another controller; chip relabels); `firefly-back-to-title.png` (lanterns removed) |
| Tests, clippy, fmt, Windows cross-check | Done | 151 tests (Linux and Windows CI); clippy clean for Linux and the Windows target |
| Windows CI on the code commit | Done | the final commit (the one that records D-030) is green before the merge; run 48685066180 on 8b09344 (review fixes, before the HUD-room fix) and run 48608645385 on 468d15a: both jobs green; `couch-files` artifact holds both `.couch` files; freeze test closed with exit 79 after 4.1 s, from the bundle and from the unzipped release; 4 programs need only Windows system DLLs; release zip **112.4 MB** (was 85.0 MB; 334.7 MB unpacked); Firefly Meadow `.couch` 27.4 MB |
| Background-input counter works | Done (simulated controllers, Linux) | launcher → Comfort Lab → launcher-side taps while the game ran → log: "8 controller button change(s) reached the launcher in the background" → exit 79, focus back after 0.00 s |
| Real controllers closing a frozen game on Windows; whether Windows delivers controller input to the launcher in the background | **Not verified** | hardware test; the launcher logs the count when a game ends |

Screenshots: `docs/screenshots/phase-5/`.

### Deviations found while building
- Comfort Lab's menu offers both test items (Crash test, Freeze test) under the same switch (`MenuConfig::crash_test`).
- Debug-only `COUCH_LIFELINE_SIMULATE=1` simulates the hold in any launched game, so the close can be checked end to
  end through the real menu (and shows that a running game ignores it). Stripped by the launcher like the other hooks.
- The launcher logs how many controller button changes reached it while a game was in front. Nothing acts on it; it
  answers on the hardware test whether a launcher-side backup is possible.
- Firefly Meadow's glows needed much lower opacity than planned (colours blend in linear space, so 6% looked like
  20%); the moon moved to the right so the launcher's title stays readable over the game's picture.
- The release `README.txt` gets the freeze line and "Alt+F4, or Task Manager (Ctrl+Shift+Esc), if even that doesn't work".
- Windows CI job time limit raised from 120 to 150 minutes for the fourth program.
- After the post-build review: the lifeline lets the launcher take the foreground back before it closes the game (as
  the crash path does); Firefly Meadow looks each player's controller up every frame (reconnect), removes lanterns on
  the way back to the title, and keeps lanterns below the HUD at large text; the debug input script gained a
  `disconnect` step for the reconnect check. A corner test then showed lantern rings could still overlap the chips,
  timer and hints, so the playfield now allows for the ring and the HUD's height at the top and bottom; an unplugged
  player's chip reads "No controller".

## Exit criteria
Build side:
- **Close a frozen game:** when a game stops drawing frames, holding **Select + Pause** (DualSense: Create + Options;
  Switch: − and +) on any controller for **3 seconds** closes it. The launcher comes back with a calm notice
  ("You closed Comfort Lab with the controller."), not the crash notice. A game that is still running normally ignores the hold (its pause menu has Quit).
- Tested here: Comfort Lab gets a **Freeze test** menu item (like the Crash test) that freezes the game for good. End
  to end on Linux with a virtual screen; in Windows CI through `--check-launch` (no GPU, so the game freezes in check
  mode, before any window).
- **2D example game** "Firefly Meadow" (below): built on `couch_core` like the others, packaged with
  `cargo couch pack`, checked, listed by the launcher, in the release bundle, self-checked in CI.
- Screenshots of the 2D game here with comfort filters off and on (night dim, blue light) and at 175% Text & UI size.
- Tests, clippy, fmt, Windows cross-check and Windows CI are clean.

Owner side: added to the combined hardware test (the Phase 5 digest replaces the Phase 4 digest as the test guide,
with focus return still item 1): close a frozen Comfort Lab with each controller; play Firefly Meadow on the TV.

## 1. Closing a frozen game from the controller

### Where the hold is detected (the key question)
Input has to be read while the **game** has focus and its main thread is stuck, so the Bevy systems in the game
can't see it, and the launcher's window is in the background.

- On Windows, gilrs 0.11.2 reads controllers through Windows.Gaming.Input (WGI) by default. gilrs itself has no
  focus check (read in `gilrs-core-0.6.8/src/platform/windows_wgi`), but Windows may not deliver controller readings
  to a window that isn't in front. This can't be checked without hardware, and the Phase 3 code already assumes
  input reaches both processes. So the plan does **not** rely on the launcher seeing the hold.
- **In the game:** `couch_core` starts a small **lifeline thread** in every game started by the
  launcher. It has its own gilrs reader (separate from Bevy's), so it keeps running when the main thread is stuck,
  and the game window has focus, so Windows delivers input to it.
  - The game's main loop writes a heartbeat (a timestamp, one atomic store per frame, in `Last`).
  - When the heartbeat is older than **2 seconds** and Select + Pause are held together on one pad for 3 seconds,
    the lifeline thread ends the process at once with exit code **79** ("closed by the player").
  - It never waits on anything the stuck thread might hold: it owns its own handle to the game's log file (opened
    when it starts) and writes one line with a non-blocking attempt, skipped if it can't be written at once; it doesn't
    use stdout, `tracing` or Bevy.
  - It ends the process with the operating system's immediate exit (`TerminateProcess` on Windows, `_exit` on
    Linux), in `couch_core::platform` (the one module allowed `unsafe`), so it can't hang on locks or graphics-driver
    shutdown code that the stuck thread holds.
  - A healthy game (heartbeat fresh) ignores the hold, so a long press can't throw away progress by accident.
- **Launcher-side backup: not in Phase 5.** A watcher in the launcher could cover a game whose whole process is
  stuck, but it can't tell a frozen game from a healthy one without a liveness signal from the game, and on Windows
  it may get no controller input at all while in the background. It waits for the hardware test (logged in D-028);
  if Windows does give the background launcher input, a later phase adds it with a heartbeat file from the game.
- **Off switch:** `lifeline = false` under `[input]` in `comfort.toml` turns the lifeline thread off in every game,
  so if anything about the second controller reader misbehaves on the laptops it can be ruled out at once.

### Changes this touches (said plainly)
- `supervisor.rs`: today the waiting thread owns the game process and blocks in `wait()`, so nothing else can kill
  it. It changes to shared ownership: the thread checks for exit every 50 ms (`try_wait`), and a `kill()` call is
  added. Normal exits still go through the same channel and wake the launcher at once.
- `supervisor.rs` `kill()` is used in Phase 5 only by the checks, to end a test game that overran its time limit.
- `handover.rs` gets only a counter of controller input that reaches the launcher in the background while a game
  runs, written to the log when the game ends (the exit-79 notice text lives in `crash.rs` and `library.rs`).
  **The focus-return code (window focus request,
  minimise/restore fallback) is not changed**, so the hardware test still checks it as built in Phase 3 (D-024).
  Input suspension is unchanged: the launcher's normal input stays off while the game runs and still waits for one
  clean frame (nothing held) after the game ends, so the held buttons don't act in the library.
- Exit code 79 is added to `couch_contract` next to 78 ("launch refused"). The contract becomes **0.1.1**: an
  addition only, compatible both ways (0.1.x launchers and games accept each other); an older launcher would show
  "exit code 79" as a failure, which is acceptable.
- Notice: exit 79 → "You closed <game> with the controller." with **Back to library** / **Try again**, pointing to
  the game's log. It counts as a failed run for the crash-loop guard, so a game that freezes every time still gets
  the guard's help.
- The game's log gets one line from the lifeline thread before it exits ("closed by the player after N s without a
  frame") so a freeze report has something to read.

### Tests
- Unit: the hold timer (3 s of both buttons; releasing either resets; two different pads don't combine; a fresh
  heartbeat blocks; a stale heartbeat allows), with a fake clock.
- Unit: supervisor `kill()` on a real child process; a normal exit still arrives and wakes.
- Comfort Lab gets **"Freeze test (stops the game)"** in its menu: the main thread stops for good. For tests,
  `comfort_lab --freeze-test` (all builds, Comfort Lab only, like `--crash-test`): with a screen it freezes after the
  first frame; in check mode it freezes before any window.
- Simulated hold: Comfort Lab only, `--freeze-test=hold` also feeds the lifeline thread a simulated 3-second hold.
  The simulated source works even if gilrs can't start (no controllers or no input service on the CI runner).
- `--check-launch` gains a case (Linux and Windows CI): `--freeze-test=hold` → exit 79 and the calm notice text.
- **Every freeze test has a hard time limit:** the check kills the game after 30 s and fails with "the freeze test
  did not close"; unit tests with a child process kill it after 10 s; the end-to-end run is wrapped in a timeout. A
  broken lifeline must fail the job, not hang it.
- End to end here with a virtual screen: launcher → Comfort Lab → Freeze test → simulated hold → back in the
  library with the notice; screenshot.
- Hardware checklist: Freeze test, **wait 10 seconds or more** (so Windows has marked the window "Not Responding"),
  then hold with a DualSense and with a Switch Pro. Also whether the launcher in the background receives controller
  input at all (decides the launcher-side backup).
- Not verified before hardware: the real controller path (the simulated hold skips gilrs) and two readers in one
  process on Windows.

## 2. Firefly Meadow (2D example game)
An original, calm 2D game for the TV, small on purpose (about the size of Comfort Lab plus game logic).

- **Idea:** at night in a meadow, each player steers a glowing lantern. Fireflies drift in slow, gentle paths; moving
  the lantern close catches them into a shared jar. Gusts of wind (shown as soft drifting grass streaks) scatter
  fireflies near them. A round lasts 90 seconds; the jar's count is the score. Co-op only, no losing, no flashing.
- **Players:** 1 to 4, with the existing join screen (`couch_core::join`) and per-player colours; a player whose
  controller disconnects is paused out as in Bonbon Rover.
- **What it proves for 2D:** a `Camera2d` game gets the TV fullscreen, UI scaling, controller glyphs (PS / Switch),
  the pause menu with Back to library, and the comfort post-process (night dim, blue light, brightness cap, flash
  dampening). `comfort_pass` already hooks the 2D render graph (`Core2d`), but no real game has used it yet.
- **Art:** drawn in code (circles, soft glows, simple grass shapes) plus a hero and icon picture for the launcher,
  made here. No external assets.
- **Save:** best score per player count in its save folder (`saves/firefly_meadow/`), proving the save convention for
  a second game.
- **Package:** `apps/firefly_meadow/` with `package/manifest.toml` (contract `^0.1`), added to `xtask`'s game list, so
  it goes into the bundle, release zip, `check-imports` (four programs) and `check-launch`.
- **Tests:** unit tests for the game rules (catching radius, gust scatter, round timer, score save/load); self-check
  in CI; `cargo couch pack`/`check` for it in CI alongside Comfort Lab.
- **Screenshots:** gameplay with 1 and 2 players, filters off/on, 175% Text & UI, launcher library with three games.

## Open questions for the owner (proposed defaults)
1. **When does the hold close a game?** Only when the game has stopped drawing for 2 seconds (proposed), or always
   (also closes a working game, losing unsaved progress).
2. **Firefly Meadow in the release zip?** Yes (proposed): it's part of the hardware test, and costs about +28 MB in the
   zip (about +83 MB unpacked) and a few more minutes of Windows CI. Or only as a separate `.couch` download.

## Risks
- **Window ghosting on Windows:** about 5 s after a window stops answering, Windows replaces it with a "Not
  Responding" ghost window. Whether the game process still gets controller readings then is unknown, and the lifeline
  depends on it. Mitigation: call `DisableProcessWindowsGhosting` at startup in games started by the launcher (in
  `couch_core::platform`), and the checklist waits 10 s before holding.
- **Two gilrs readers in one process** (Bevy's and the lifeline's): fine on Linux (evdev allows several readers); on
  Windows WGI it should be fine but is only proven on hardware. If it fails, the lifeline logs it and the game runs
  normally (no close from the controller, as today).
- **A game frozen inside the graphics driver** may also stop its other threads; then only the keyboard helps (as
  today). Said so in the README.
- **No feedback while holding:** a frozen game can't draw a countdown. The README and the notice text explain the
  hold; a rumble when the close happens is left out (DualSense rumble support through WGI is uncertain).
- Bigger download and longer CI from a fourth program (see open question 2).

## Docs
- `docs/DECISIONS.md`: **D-028** replaces D-004 (keyboard only) and D-014's force-kill line, and records that the
  launcher-side backup waits for the hardware test; D-029 for any build defaults found while building.
- README: "If a game freezes: hold Select + Pause (Create + Options / − and +) for 3 seconds."; Firefly Meadow in
  the games list; the release `README.txt` gets the same line.
- `docs/Phase-5-Digest.pdf`: the combined test guide for Phases 1–5 (focus return first, then clean laptop, crash
  test, `.couch` game, then the new freeze-close and Firefly Meadow items).

## Build order (risk first)
1. Supervisor: shared ownership, `kill()`, tests (touches the waiting path, so first and small).
2. `couch_core` lifeline thread, heartbeat, immediate exit in `platform`, hold timer tests.
3. Comfort Lab Freeze test, `--check-launch` cases, notices; Windows CI green.
4. Firefly Meadow: rules + tests, then visuals, join, save, art.
5. Packaging, bundle and CI wiring for the fourth program; size measured.
6. Screenshots, README, decisions, digest.

## Advisor review (pre-execution) — folded in
1. A launcher-side watcher can't tell a frozen game from a healthy one, so it would close healthy games: left out
   until the hardware test shows background input works, then added with a liveness signal.
2. The lifeline must not block on locks the frozen thread holds: own log handle, non-blocking write, immediate exit.
3. Freeze tests get hard time limits so a failure fails CI instead of hanging it.
4. Window ghosting on Windows: `DisableProcessWindowsGhosting`, plus a 10-second wait in the checklist.
5. The simulated hold skips the real controller path: said in the "not verified" list; the simulated source works
   without gilrs.
6. An off switch for the lifeline, since every game gains a second controller reader before hardware testing.
7. Contract 0.1.1: check tests, CI and docs for hard-coded `0.1.0`.
8. The plan says plainly which handover files change (`supervisor.rs`, notice text in `handover.rs`) and that focus
   return does not.

## Out of scope
Joy-Con (D-008), Bevy feature trimming (D-026, after the hardware test), code signing, temperature display (D-014),
rumble feedback, online play, changes to focus return,
the launcher-side close backup (after the hardware test).
