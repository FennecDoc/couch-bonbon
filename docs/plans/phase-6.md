# Phase 6 Plan — Keyboard Backup, Controller Hint & Fairer Joining

Branch: `phase-6/keyboard-and-join`. Comes from the owner's first test on a real Windows laptop (December 2026):

1. A Switch Pro Controller plugged in by **USB** sends nothing on Windows (joy.cpl shows no response either): it needs
   a start-up signal that normally only Steam sends. Couch Bonbon saw it connect (Nintendo button labels) but got no
   input. Over **Bluetooth** both Pro Controllers work in the launcher.
2. The release launcher ignores keyboard and mouse by design (D-002), so with no working controller the owner was stuck
   on the library page.
3. In Bonbon Rover only one player got in with two controllers. The join screen starts the game the moment every
   player who has joined is ready, so if Player 1 presses B twice before the second controller presses B once, the
   game starts alone. A design trap, not hardware.
4. The second controller's stick made "the screen flash" in the game while Player 1's rover stayed in place. Not yet
   explained; see item 4.

The owner approved the direction for items A and B ("that sounds good"); this plan adds the join fix and the flash
investigation for approval.

## Exit criteria
- **A. Keyboard backup in release builds** (launcher and every `couch_core` game): arrow keys / WASD move, **Enter** or
  **Space** confirm, **Backspace** back, **Esc** pause/menu (as in debug builds today, D-002's keys). The keyboard
  shows up as its own device ("Keyboard") on join screens, so it can play as a player. Mouse stays unsupported.
  Switch: `keyboard = false` under `[input]` in `comfort.toml` (default on). The controller stays the main way to
  play; button prompts keep showing controller buttons.
- **B. Hint when no controller answers:** if the launcher sees a controller connected but has had **no input from any
  controller for 15 seconds** since start (or since the last connect), it shows a calm line under the library:
  "Controller not responding? On Windows, a Switch Pro Controller only works over Bluetooth — not by USB cable.
  You can also use the keyboard: arrows and Enter." It goes away on the first controller input. Logged once.
- **C. Fairer joining:** when every joined player is ready **and** another connected controller hasn't joined while
  there is still a free player slot, the join screen shows "Starting in 3…" instead of starting at once. Any
  controller pressing B during the countdown joins (and stops the countdown); Back from a ready player stops it.
  With no other controller (or no free slot) the game starts at once, as now. The hint line names it:
  "Everyone who wants to play: press B" (button glyph per family).
- **D. The "flash":** find out what it is before changing anything. The game log already lists every controller it
  sees (`gamepad connected: …`). Add: a log line the first time a controller that isn't a player moves its stick or
  presses a button in a game (`input from <pad> (not a player)`), and in the launcher's log the background-input
  count already exists (Phase 5). The owner's logs from the next test decide the fix.
- Tests: unit tests for the countdown rules (starts at once / waits / a join stops it / a slot-less extra controller
  doesn't block), the keyboard switch (on: keyboard actions count in a release-style build; off: ignored), and the
  hint timer. Clippy and fmt clean (Linux and the Windows target). Windows CI green.
- Docs: D-031 (replaces D-002: keyboard backup in release builds), D-032 (join countdown); README, release
  `README.txt` (Bluetooth line, keyboard keys), Phase 6 digest with a short test list.

Not verifiable here: real Bluetooth controllers, the USB Pro Controller hint on the real laptop, the flash.

## Design notes
- A reuses the debug keyboard path in `couch_core::input` (`debug_keys`, the `PadId::Keyboard` device): the
  `cfg(debug_assertions)` gates become a runtime check of `comfort.input.keyboard`. Bevy's `ButtonInput<KeyCode>`
  is always available. Keys only count while the game's window has focus, which is the normal Windows behaviour.
- The launcher's input suspension while a game runs already covers the keyboard (the clean-frame wait looks at keys).
- Esc in the launcher library maps to Pause = Settings, as the Pause button does; Backspace = Back = the existing Quit
  dialog (it asks first, so a stray key can't close the launcher).
- B needs no transport detection (gilrs doesn't report USB vs Bluetooth): silence plus a connected controller is the
  trigger, and the text covers both causes.
- C changes only `couch_core::join` (`JoinState` gains the countdown; `run_join` ticks it); both games get it.

## Risks
- A key held in the launcher when a game starts: the existing suspension/clean-frame logic covers keys already.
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
