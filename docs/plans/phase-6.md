# Phase 6 Plan — Keyboard Backup, Controller Hint & Fairer Joining

Branch: `phase-6/keyboard-and-join`. Comes from the owner's first test on a real Windows laptop (December 2026):

1. A Switch Pro Controller plugged in by **USB** sends nothing on Windows (joy.cpl shows no response either): it needs
   a start-up signal that normally only Steam sends. Couch Bonbon saw it connect (Nintendo button labels) but got no
   input. Over **Bluetooth** both Pro Controllers work in the launcher.
2. The release launcher ignores keyboard and mouse by design (D-002), so with no working controller the owner was stuck
   on the library page.
3. In Bonbon Rover only one player got in with two controllers. Likely cause (a hypothesis until the owner checks
   the join order on the laptop): the join screen starts the game the moment every player who has joined is ready,
   so if Player 1 presses B three times before the second controller presses B once, the game starts alone.
   Reproduced here with two simulated Pro Controllers: three B presses on the first start Rover with
   `players ready: [Some(pad), None]`.
4. The second controller's stick made "the screen flash" in the game while Player 1's rover stayed in place. Not
   reproduced here: with two simulated controllers, the second one's stick changes nothing on screen. Probably
   Windows- or controller-specific; see item D.

The owner agreed to the direction for A and B ("that sounds good"); this plan adds C and D. **C is built only if
the owner's join-order check confirms the trap** (press B on the second controller before Player 1's last press: a
card should appear under "Not playing"). If no card appears, the game isn't getting that controller's buttons, C is
dropped and D becomes the main item.

## Status (A, B, D built; C waits for the owner's join-order check)
| Item | Result | Evidence |
|---|---|---|
| A. Keyboard backup | Done | 5 tests (`couch_core/tests/keyboard.rs`: keys work, switched off, held key after a game, off doesn't block, tap within one frame); **release launcher with real key events** (`xdotool`): arrows pick Firefly Meadow, Enter starts it, the keyboard joins as Player 1, Esc opens the pause menu (`release-keyboard-*.png`). Found and fixed: a key tapped within one frame didn't move. Contract 0.1.2, every 0.1.x accepts every other (tested). |
| B. Controller hint | Done | 3 rule tests; `launcher-hint-controller-silent.png` (100%), `launcher-hint-no-controller-175.png`; no hint once a controller answers (log) |
| C. Fairer joining | **Waiting** | trap reproduced with two simulated Pro Controllers (`players ready: [Some(pad), None]`); built after the owner's check |
| D. Log lines | Done | Rover run with two simulated pads: connection count, each button once per pad, first stick movement per pad, input from a non-player, pause menu open/close with the pad and button behind it, game window focus lost/gained (when the launcher starts the game) all logged. The flash wasn't reproduced here. |
| Tests, clippy, fmt | Done | 159 tests; clippy clean (Linux; Windows target in CI) |
| Windows CI | Runs on every push | The merge waits for a green run on the final head; recorded with the merge approval in D-032. |

Screenshots: `docs/screenshots/phase-6/`.

### Deviations found while building
- The hint sits in the library layout above the "Library" row (a fixed position overlapped the cards at 175%).
- Keyboard arrow taps count like D-pad taps (found with real key events on the release build).
- F3 (diagnostics) works whenever the keyboard is on, not only in debug builds.
- The connection count is per session, not per pad (with the pad id beside it, a pad that keeps dropping out still shows).
- After the advisor's review: every distinct button is logged once per pad (not only the first), plus the first stick
  movement per pad, the pad and button behind each pause-menu change, and the game window's focus. The hint's
  15-second wait restarts while a game runs, so it can't appear the moment the launcher returns.

## Exit criteria
- **A. Keyboard backup in release builds** (launcher and every `couch_core` game): arrow keys / WASD move, **Enter** or
  **Space** confirm, **Backspace** back, **Esc** pause/menu (as in debug builds today, D-002's keys). The keyboard
  shows up as its own device ("Keyboard") on join screens, so it can play as a player. Mouse stays unsupported.
  Switch: `keyboard = false` under `[input]` in `comfort.toml` (default on); this is a contract addition, so the
  contract becomes **0.1.2** (0.1.0–0.1.2 accept each other, tested both ways). The controller stays the main way to
  play; button prompts keep showing controller buttons. **Checked on a release build**: real key presses sent to the
  release launcher on the virtual screen (`xdotool`), since scripted controllers only exist in debug builds.
- **B. Hint when no controller answers:** today the launcher says nothing when no controller is connected. New: a
  calm line under the library when **no controller is connected**, or when controllers are connected but **none has
  sent input for 15 seconds** since start (or since the last connect):
  "No controller connected — or not responding? A Switch Pro Controller may not work by USB cable on Windows; try
  Bluetooth. You can also use the keyboard: arrows and Enter." (Wording adapts: "No controller connected." when
  there is none.) It goes away on the first controller input. Logged once.
- **C. Fairer joining** (if confirmed): when every joined player is ready **and** another connected **gamepad**
  (the keyboard doesn't count, or every solo start would wait) hasn't joined while
  there is still a free player slot, the join screen shows "Starting in 3…" instead of starting at once. Any
  controller pressing B during the countdown joins (and stops the countdown); Back from a ready player stops it.
  With no other controller (or no free slot) the game starts at once, as now. The hint line names it:
  "Everyone who wants to play: press B" (button glyph per family).
- **D. The "flash":** find out what it is before changing anything. The game log already lists every controller it
  sees (`gamepad connected: …`) and the `players ready` line. Add log lines for: controller connect/disconnect
  flapping (count per pad), pause menu opening/closing, the first button from each pad, and the first input from a
  controller that isn't a player. The owner's description and logs decide the fix.
- Tests: unit tests for the countdown rules (starts at once / waits / a join stops it / a slot-less extra controller
  doesn't block / **the keyboard alone doesn't trigger a wait**), the keyboard switch (on: keyboard actions count;
  off: ignored), the hint rules (no controller; silent controller; goes away on input), and contract 0.1.2
  compatibility. Clippy and fmt clean (Linux and the Windows target). Windows CI green.
- Docs: D-031 (replaces D-002: keyboard backup in release builds; contract 0.1.2), D-032 (join countdown, if built); README, release
  `README.txt` (Bluetooth line, keyboard keys), Phase 6 digest with a short test list.

Not verifiable here: real Bluetooth controllers, the USB Pro Controller hint on the real laptop, the flash.

## Design notes
- A reuses the debug keyboard path in `couch_core::input` (`debug_keys`, the `keys` parameter, the
  `PadId::Keyboard` device, **and the key check in the suspension's clean-frame wait**): all their
  `cfg(debug_assertions)` gates become a runtime check of `comfort.input.keyboard`. Bevy's `ButtonInput<KeyCode>`
  is always available. Keys only count while the game's window has focus, which is the normal Windows behaviour.
- Esc in the launcher library maps to Pause = Settings, as the Pause button does; Backspace = Back = the existing Quit
  dialog (it asks first, so a stray key can't close the launcher).
- B needs no transport detection (gilrs doesn't report USB vs Bluetooth): silence plus a connected controller is the
  trigger, and the text covers both causes.
- C changes only `couch_core::join` (`JoinState` gains the countdown; `run_join` ticks it); both games get it.

## Risks
- A key held in the launcher when a game starts or ends: covered once the clean-frame key check is no longer
  debug-only (tested).
- The countdown could feel slow for a group that is complete; it only runs when an extra controller is connected and
  idle, and lasts 3 s.
- B could show for a player who is simply idle with a working controller; it is a hint, not a dialog, and disappears
  on the first input.

## Build order
1. Keyboard switch and release keyboard path (+ tests).
2. Join countdown (+ tests, screenshots with 2 and 3 simulated controllers).
3. Launcher hint (+ screenshot).
4. Logging for item D.
5. Docs, digest, CI.

## Out of scope
- Making the Switch Pro Controller work over USB (sending the start-up signal ourselves): bigger, and untestable until
  the next hardware session; revisit if Bluetooth proves unreliable.
- Mouse support.

## Advisor review (pre-execution) — folded in
- Context item 3 is a hypothesis until the owner's join-order check; C depends on it.
- The keyboard must not count as an idle device for C's countdown (else every solo start waits) — tested.
- The clean-frame key check is also debug-only today; it moves to the runtime switch with the rest.
- A is checked on a release binary with real key events (`xdotool`), not only in debug runs.
- `[input] keyboard` makes the contract 0.1.2, with the compatibility test extended.
- B's text no longer says "only works over Bluetooth" (USB works with Steam running) and covers the no-controller case.
- D: tried locally first (not reproduced); logging covers flapping connections, the pause menu and first inputs.

