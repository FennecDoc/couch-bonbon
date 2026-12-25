# Couch Bonbon

A Rust + Bevy game runtime and 10-foot launcher for playing self-contained games on a living-room TV with DualSense / Switch Pro controllers.

- Specification: [`docs/SPEC.md`](docs/SPEC.md)
- Decisions (override the spec): [`docs/DECISIONS.md`](docs/DECISIONS.md)
- Phase plans: [`docs/plans/`](docs/plans/)
- Package manifest reference: [`docs/MANIFEST.md`](docs/MANIFEST.md)
- Phase 1 digest: [`docs/Phase-1-Digest.pdf`](docs/Phase-1-Digest.pdf) · Phase 1 + 2 test guide: [`docs/Phase-2-Digest.pdf`](docs/Phase-2-Digest.pdf) · Phases 1–3 test guide: [`docs/Phase-3-Digest.pdf`](docs/Phase-3-Digest.pdf) · Phases 1–4 test guide: [`docs/Phase-4-Digest.pdf`](docs/Phase-4-Digest.pdf) · Phases 1–5 test guide: [`docs/Phase-5-Digest.pdf`](docs/Phase-5-Digest.pdf)
- Logo, icon and the "A Bonbon Game" opening: [`docs/brand/`](docs/brand/README.md)
- Making `.couch` game files: [`docs/PACKAGING.md`](docs/PACKAGING.md)

## Workspace

| Crate | What it is |
|---|---|
| `crates/couch_contract` | Bevy-free contract: `manifest.toml`, `comfort.toml`, platform paths, `COUCH_LAUNCH` protocol |
| `crates/couch_core` | Bevy runtime plugin used by every game and the launcher |
| `crates/couch_launcher` | The 10-foot launcher: finds game packages, library carousel, starts games as separate processes |
| `apps/comfort_lab` | Phase 1 demo, now also a game package: TV display, controller prompts, comfort filters |
| `apps/bonbon_rover` | Phase 2 game package: a 1–2 player arena game (source + `package/manifest.toml`) |
| `apps/firefly_meadow` | Phase 5 example 2D game: a calm co-op game for 1–4 players |
| `crates/couch_archive` | Bevy-free `.couch` (zip) reader and writer with the safety checks |
| `crates/couch_pack` | Builds, assembles and checks game packages (used by `cargo couch` and `xtask`) |
| `tools/cargo-couch` | `cargo couch pack / check / unpack` ([`docs/PACKAGING.md`](docs/PACKAGING.md)) |
| `xtask` | `cargo xtask package / self-check / smoke / bundle / check-bundle / check-imports / release / installer` — assemble and verify packages, the bundle, the release zip and the Windows installer |
| `installer` | Phase 9 Windows installer: the Inno Setup script and its CI test (`test.ps1`) |

## Running on the Windows 10 TV laptop

### Option A — the installer (recommended)
1. On GitHub, open **Actions → CI**, pick the latest green run on the branch, and download
   `couch-bonbon-setup-windows-x64`. Unzip it to get `couch-bonbon-setup-<version>-windows-x64.exe`.
   It contains the launcher plus three games (Bonbon Rover, Comfort Lab, Firefly Meadow).
   Nothing else needs installing: no Visual C++ runtime, no Rust. The laptop needs a GPU with
   DirectX 12 or Vulkan.
2. Double-click the setup file. It installs for you only, **without an admin password**, into
   `%LOCALAPPDATA%\Programs\Couch Bonbon\`. A desktop shortcut is offered (off by default).
   At the end, "Start Couch Bonbon now" is ticked.
   - **"Windows protected your PC"**: the installer and programs aren't signed, so SmartScreen
     warns. Click **More info → Run anyway**. Antivirus may scan them once, so the first start
     can be slow.
3. Afterwards: **Couch Bonbon** is in the Start menu and in Settings → Apps → Installed apps, and
   `.couch` files open with it (unless you turned that off in its Settings). Explorer may keep
   showing an old generic icon on `.couch` files until it refreshes (sign out and in again).
4. **Updating:** run a newer setup file. Settings, saves and installed games are kept. If Couch
   Bonbon is running, the installer offers to close it. An older setup file over a newer install
   says so and stops.
5. **Uninstalling:** from Installed apps. Close Couch Bonbon first. It asks whether to also remove
   your saves, settings and installed games; the default is **No**, which keeps them for a later
   install (or a portable copy). A silent uninstall (`unins000.exe /VERYSILENT` in the install folder) keeps them unless
   given `/REMOVEDATA`.
6. If the launcher can't start at all (for example no suitable GPU), it should show a Windows
   message saying so and where its `panic.log` is (not yet seen on real hardware).

### Option B — the portable zip
For a USB stick, or to try it without installing.
1. From the same CI run, download `couch-bonbon-windows-x64`. Unzip it anywhere and keep the
   folder together. Double-click **`couch_launcher.exe`**. `README.txt` in the folder repeats
   these steps. (The games are in `games\`; each can still be started on its own from its `bin\`
   folder.) SmartScreen may warn as above.
2. It uses the same settings, saves and installed games as an installed copy (in
   `%APPDATA%\couch_bonbon\`), unless `COUCH_BONBON_HOME` is set. Whichever copy you started
   last opens `.couch` files on double-click.
3. Optional checks without the TV, in PowerShell inside the folder (or the install folder):
   - `.\couch_launcher.exe --self-check > check.txt` lists the games it found;
   - `.\couch_launcher.exe --check-launch > check.txt` starts each game the way the launcher
     does (in check mode, no window) and reports whether it started correctly.
   (The release launcher has no console window, so redirect its output to a file to read it.)

### Option C — build from source
1. Install Rust from <https://rustup.rs> (accept the default MSVC toolchain; it installs the Visual Studio C++ Build Tools if missing).
2. In PowerShell:
   ```powershell
   git clone https://github.com/FennecDoc/couch-bonbon
   cd couch-bonbon
   cargo xtask bundle                   # → dist\couch_bonbon\ (launcher + games)
   .\dist\couch_bonbon\couch_launcher.exe
   ```
   The first build takes 10–20 minutes (Bevy is large); later builds are quick.
   `cargo xtask installer` builds the setup file too (needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)).

### Option D — offline git bundle
If you have a `couch-bonbon.bundle` file: `git clone couch-bonbon.bundle couch-bonbon`, then build as in Option C.

### Using it
- Opens borderless fullscreen on the **primary** display. Set the TV as the main display in Windows (Settings → System → Display → "Make this my main display"), or use `--windowed` for a desktop window.
- **Options / + / Menu**: pause & comfort menu. D-pad or left stick moves, **Cross / A / A** (Confirm) changes or selects, **Circle / B / B** (Back) closes. Confirm is the bottom button, except on a Switch Pro, where it is **A** (right) and Back is **B** (bottom), as on a Switch.
- In the menu, **L1 / R1** (L / R, LB / RB) switch between the two columns; Left/Right change the focused setting.
- **Hold Create / − / View for 1.5 s** (or start with `--diagnostics`): diagnostics overlay (controller name and USB ids, detected family, last button pressed, monitor, refresh rate, scale factor).
- If prompts don't match your controller, set **Button prompts** in the menu manually.
- Comfort settings are saved to `%APPDATA%\couch_bonbon\config\comfort.toml`; a session log is written to `%APPDATA%\couch_bonbon\saves\comfort_lab\logs\couch.log`.
- Keyboard as a backup (D-031): arrows/WASD move, Enter/Space confirm, Backspace back, Esc pause, Tab select, Q/E tabs, X/Y extra buttons, F3 diagnostics. The keyboard can also join as a player. Switch it off with `keyboard = false` under `[input]` in `comfort.toml`.
- **Graphics and frame cap (D-033, D-034):** Settings → **Graphics** is Auto, Low, Medium or High. Auto picks a tier
  from the graphics chip and screen each game runs on (a separate graphics card → High; a built-in chip → Medium at
  1080p or below, Low above), says once which tier it chose, and lowers it by itself if a game keeps missing frames.
  Choosing Auto again detects again. (On Low, glow is off, so the Glow limit setting has no effect.) **Frame cap** (Auto = about 60 fps, always an even share of the screen's refresh
  rate) keeps the laptop cool; Off with "Low latency" V-Sync has no limit at all. The launcher draws about 30 times a
  second when nothing moves, and uses the power-saving graphics chip.
- **Switch Pro Controller on Windows:** connect it by **Bluetooth**. By USB cable it may send nothing (it needs a start-up signal that usually only Steam sends). The launcher says so when a connected controller stays silent.

### The launcher
- Opens fullscreen with your games in a row at the bottom and the focused game's picture,
  description and badges above. **Left/Right** pick a game, **Cross / B / A** plays it.
- Games you've played appear under **Recently played** in the top-right corner (Up moves there, Down comes back).
- **Options / +**: the same comfort & settings menu as in the games, plus a **System** panel
  (display, versions, the folders it looks in) and a live stick view showing the deadzone.
- **Circle / A / B** (right button) on the library asks whether to quit.
- While a game runs the launcher waits in the background and ignores the controllers. When the
  game ends it comes back to the front; settings changed in the game are picked up. If a game
  crashes or can't start, a notice says so and where its log is
  (`%APPDATA%\couch_bonbon\saves\launcher\logs\games\<game>-last.log`).
- If a game crashes, the launcher comes back with a notice saying what happened (the game's
  last error, or its exit code in plain words) and offers **Back to library** or **Try again**.
  Comfort Lab's menu has a **Crash test** item to see this on purpose.
- **If a game freezes** (the picture stops), hold **Select + Pause** together for 3 seconds
  (Create + Options on a DualSense, − and + on a Switch controller). The game closes and the
  launcher says "You closed … with the controller." A game that is still running ignores this
  (use its pause menu to quit). Comfort Lab's menu has a **Freeze test** item to try it. If a
  game is so stuck that even this doesn't work, press Alt+F4 on the keyboard, or Ctrl+Shift+Esc to open Task Manager and end it there. To switch
  this off, set `lifeline = false` under `[input]` in `comfort.toml` (the keyboard backup has its own switch,
  `keyboard = false`, in the same place).
- More games: choose **Add games** at the end of the library row. Pick where to look
  (Downloads, Desktop, recent folders, drives and USB sticks), open folders with Confirm, and
  choose a `.couch` file: each shows its cover, version, size and whether it is **New**, an
  **Update**, a **Reinstall** or why it can't be installed. Confirm copies it into the library
  with a progress bar. On Windows a `.couch` file can also be **double-clicked** (Settings row
  "Open .couch files with Couch Bonbon" turns this off), and with a mouse a file or folder can
  be **dropped** on the window. Each way only opens the confirmation; nothing installs until
  you press Confirm. An update replaces the old version once the new one is ready.
- To remove a game, press the left face button (Square on a DualSense, Y on a Switch Pro, X on an Xbox-style pad) on its card for **Game
  options → Remove from library**. Its saves are kept.
- Copying a `.couch` file (or a package folder with `manifest.toml`) into
  `%APPDATA%\couch_bonbon\packages\` by hand still works. A new `.couch` file shows as
  **Getting ready…** for a moment while it's checked and unpacked
  ([`docs/PACKAGING.md`](docs/PACKAGING.md)). Damaged files, and games made for another version
  of Couch Bonbon (**Needs update** / **Too old**), are shown greyed out with the reason.

### Bonbon Rover
- **Title:** press Confirm (Cross / A / A) to play.
- **Who's playing?** Each controller presses Confirm to join, pushes left or right to
  pick Player 1 or Player 2, and presses it again when ready. (Alone: press it three times.)
  Back (Circle / B / B) un-readies, steps back, then leaves.
- **Driving:** tilt the left stick towards where you want to go; Confirm boosts.
  Collect bonbons (gold ones are worth 3). In two-player, ramming the other rover hard knocks a
  bonbon loose. Rounds last 90 seconds.
- **Options / +:** pause and settings (now including **Volume**). If a controller disconnects, the
  game pauses until any free controller presses Confirm.
- Saves (`records.json`) and the log: `%APPDATA%\couch_bonbon\saves\bonbon_rover\`.
  The diagnostics overlay now also shows frame pacing (median / 99% / worst frame time, late frames).

### Firefly Meadow
- An original, calm 2D game for 1 to 4 players together. Each player steers a glowing lantern
  with the left stick; fireflies that come close are caught into the shared jar. Gusts of wind
  scatter the fireflies near them. Rounds last 90 seconds; nobody loses.
- Joining works as in Bonbon Rover (up to four players). The fullest jar for each number of
  players is saved in `%APPDATA%\couch_bonbon\saves\firefly_meadow\records.json`.

### Please report back (hardware sign-off)
See `docs/Phase-5-Digest.pdf` for the full combined Phases 1–5 checklist.
1. Does it fill the TV at native resolution, without tearing or stutter?
2. With a DualSense, then a Switch Pro: do the prompts switch to shapes/letters automatically? Which family does the diagnostics overlay show, and what vendor/product ids?
3. Does Cross confirm on the DualSense and **A** on the Switch Pro, and do the prompts show those buttons?
4. Do gamma, brightness limit, night dimming and blue-light filter visibly change the whole picture, including the menu?
5. Is the text comfortably readable from the couch at 100% UI size?
6. If anything looks wrong, attach `couch.log` (it also lists every monitor's name; to force a monitor, set `monitor = "<name>"` under `[display]` in `comfort.toml`).

## Development

```bash
cargo test --workspace
cargo run -p comfort_lab -- --windowed
cargo run -p bonbon_rover -- --windowed
cargo run -p firefly_meadow -- --windowed
cargo run -p couch_launcher -- --windowed   # scans target/debug/games (empty) and the user packages folder
cargo xtask bundle --debug                  # dist/couch_bonbon: launcher + games/ (use this to try the launcher)
cargo xtask check-bundle dist/couch_bonbon  # launcher --self-check and --check-launch, clean data home and minimal PATH
cargo xtask release                         # release bundle, DLL import check, dist/couch-bonbon-<version>-<os>-x64.zip
cargo xtask installer                       # Windows: dist/couch-bonbon-setup-<version>-windows-x64.exe (Inno Setup 6; test: installer/test.ps1)
cargo couch pack -p comfort_lab             # dist/<id>-<version>-<platform>.couch (install: cargo install --path tools/cargo-couch)
cargo xtask package bonbon_rover            # assemble dist/packages/bonbon_rover
cargo xtask self-check dist/packages/bonbon_rover
xvfb-run -a cargo xtask smoke dist/packages/bonbon_rover             # read-only copy, clean env
xvfb-run -a cargo xtask smoke dist/packages/bonbon_rover --negative  # must detect a missing asset
```

Debug builds only: `COUCH_FAKE_PADS=playstation,nintendo` connects simulated controllers and
`COUCH_SCRIPT="3 0 tap South; 5 1 axis LeftStickX 0.8"` drives them (see `crates/couch_core/src/script.rs`);
`COUCH_AUTOSHOT_SECS=12` takes the screenshot after 12 s; `BONBON_ROUND_SECS` / `FIREFLY_ROUND_SECS`
shorten rounds; `FIREFLY_PHOTO=1` hides Firefly Meadow's UI (package art);
`COUCH_LIFELINE_SIMULATE=1` (via `COUCH_CHILD_ENV`) simulates the close-from-controller hold in a
launched game. `comfort_lab --freeze-test[=hold]` freezes on purpose (all builds).
`COUCH_SPLASH_AT=3` holds the opening at 3 s. `COUCH_NO_SPLASH=1` leaves the opening out (all builds).
The launcher removes these variables before starting a game; in debug builds
`COUCH_CHILD_ENV="COUCH_AUTOSHOT=g.png|COUCH_AUTOSHOT_SECS=40"` passes chosen ones through.
`COUCH_UNPACK_DELAY_SECS=20` holds new `.couch` files at "Getting ready…" for that long.

Linux needs `libudev-dev libasound2-dev libx11-dev libxkbcommon-x11-0 libwayland-dev pkg-config`.

Headless screenshot (used for verification without a display):

```bash
COUCH_AUTOSHOT=shot.png COUCH_AUTOSHOT_FRAME=240 xvfb-run -a -s "-screen 0 1920x1080x24" cargo run -p comfort_lab -- --windowed
```

## Licences
Code licence: MIT OR Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`).
Bundled font: Atkinson Hyperlegible, SIL Open Font License 1.1 (`crates/couch_core/assets/fonts/`).
The words "A Bonbon Game" and "Couch Bonbon" are drawn with Bagel Fat One, also OFL 1.1; the pictures
ship, the font does not (`docs/brand/source/BagelFatOne-OFL.txt`).
