# Couch Bonbon

A Rust + Bevy game runtime and 10-foot launcher for playing self-contained games on a living-room TV with DualSense / Switch Pro controllers.

- Specification: [`docs/SPEC.md`](docs/SPEC.md)
- Decisions (override the spec): [`docs/DECISIONS.md`](docs/DECISIONS.md)
- Phase plans: [`docs/plans/`](docs/plans/)
- Package manifest reference: [`docs/MANIFEST.md`](docs/MANIFEST.md)
- Phase 1 digest: [`docs/Phase-1-Digest.pdf`](docs/Phase-1-Digest.pdf) · Phase 1 + 2 test guide: [`docs/Phase-2-Digest.pdf`](docs/Phase-2-Digest.pdf)

## Workspace

| Crate | What it is |
|---|---|
| `crates/couch_contract` | Bevy-free contract: `manifest.toml`, `comfort.toml`, platform paths, `COUCH_LAUNCH` protocol |
| `crates/couch_core` | Bevy runtime plugin used by every game and the launcher |
| `crates/couch_launcher` | The launcher (placeholder until Phase 3) |
| `apps/comfort_lab` | Phase 1 demo: TV display, controller prompts, comfort filters |
| `apps/bonbon_rover` | Phase 2 game package: a 1–2 player arena game (source + `package/manifest.toml`) |
| `xtask` | `cargo xtask package / self-check / smoke` — assemble and verify game packages |

## Running on the Windows 10 TV laptop

### Option A — download the CI build
1. On GitHub, open **Actions → CI**, pick the latest green run on the branch, and download:
   - `bonbon-rover-windows-x64` — the Bonbon Rover game package (Phase 2);
   - `couch-bonbon-windows-x64` — Comfort Lab (Phase 1).
2. Unzip each anywhere. Comfort Lab: double-click `comfort_lab.exe`. Bonbon Rover: open the
   unzipped folder and double-click `bin\bonbon_rover.exe` (keep the folder together: the game
   reads `manifest.toml` and `assets\` from it).
3. Optional check without the TV: in PowerShell, `.\bin\bonbon_rover.exe --self-check` prints a
   pass/fail report of the package, comfort file and save folder.

### Option B — build from source
1. Install Rust from <https://rustup.rs> (accept the default MSVC toolchain; it installs the Visual Studio C++ Build Tools if missing).
2. In PowerShell:
   ```powershell
   git clone https://github.com/FennecDoc/couch-bonbon
   cd couch-bonbon
   cargo run --release -p comfort_lab
   cargo xtask package bonbon_rover     # → dist\packages\bonbon_rover\
   ```
   The first build takes 10–20 minutes (Bevy is large); later builds are quick.

### Option C — offline git bundle
If you have a `couch-bonbon.bundle` file: `git clone couch-bonbon.bundle couch-bonbon`, then build as in Option B.

### Using it
- Opens borderless fullscreen on the **primary** display. Set the TV as the main display in Windows (Settings → System → Display → "Make this my main display"), or use `--windowed` for a desktop window.
- **Options / + / Menu**: pause & comfort menu. D-pad or left stick moves, **Cross / B / A** (bottom button) changes or selects, **Circle / A / B** (right button) closes.
- In the menu, **L1 / R1** (L / R, LB / RB) switch between the two columns; Left/Right change the focused setting.
- **Hold Create / − / View for 1.5 s** (or start with `--diagnostics`): diagnostics overlay (controller name and USB ids, detected family, last button pressed, monitor, refresh rate, scale factor).
- If prompts don't match your controller, set **Button prompts** in the menu manually.
- Comfort settings are saved to `%APPDATA%\couch_bonbon\config\comfort.toml`; a session log is written to `%APPDATA%\couch_bonbon\saves\comfort_lab\logs\couch.log`.
- Debug builds only: keyboard fallback (arrows/WASD, Enter, Backspace, Esc, Tab, Q/E, F3).

### Bonbon Rover
- **Title:** press the bottom button (Cross / B / A) to play.
- **Who's playing?** Each controller presses the bottom button to join, pushes left or right to
  pick Player 1 or Player 2, and presses it again when ready. (Alone: press it three times.)
  Back (right button) un-readies, steps back, then leaves.
- **Driving:** tilt the left stick towards where you want to go; the bottom button boosts.
  Collect bonbons (gold ones are worth 3). In two-player, ramming the other rover hard knocks a
  bonbon loose. Rounds last 90 seconds.
- **Options / +:** pause and settings (now including **Volume**). If a controller disconnects, the
  game pauses until any free controller presses the bottom button.
- Saves (`records.json`) and the log: `%APPDATA%\couch_bonbon\saves\bonbon_rover\`.
  The diagnostics overlay now also shows frame pacing (median / 99% / worst frame time, late frames).

### Please report back (hardware sign-off)
See `docs/Phase-2-Digest.pdf` for the full combined Phase 1 + 2 checklist.
1. Does it fill the TV at native resolution, without tearing or stutter?
2. With a DualSense, then a Switch Pro: do the prompts switch to shapes/letters automatically? Which family does the diagnostics overlay show, and what vendor/product ids?
3. Is the **bottom** face button "confirm" on both pads? (If Switch Pro A/B feel swapped, note it.)
4. Do gamma, brightness limit, night dimming and blue-light filter visibly change the whole picture, including the menu?
5. Is the text comfortably readable from the couch at 100% UI size?
6. If anything looks wrong, attach `couch.log` (it also lists every monitor's name; to force a monitor, set `monitor = "<name>"` under `[display]` in `comfort.toml`).

## Development

```bash
cargo test --workspace
cargo run -p comfort_lab -- --windowed
cargo run -p bonbon_rover -- --windowed
cargo xtask package bonbon_rover            # assemble dist/packages/bonbon_rover
cargo xtask self-check dist/packages/bonbon_rover
xvfb-run -a cargo xtask smoke dist/packages/bonbon_rover             # read-only copy, clean env
xvfb-run -a cargo xtask smoke dist/packages/bonbon_rover --negative  # must detect a missing asset
```

Debug builds only: `COUCH_FAKE_PADS=playstation,nintendo` connects simulated controllers and
`COUCH_SCRIPT="3 0 tap South; 5 1 axis LeftStickX 0.8"` drives them (see `crates/couch_core/src/script.rs`);
`COUCH_AUTOSHOT_SECS=12` takes the screenshot after 12 s; `BONBON_ROUND_SECS` shortens rounds.

Linux needs `libudev-dev libasound2-dev libx11-dev libxkbcommon-x11-0 libwayland-dev pkg-config`.

Headless screenshot (used for verification without a display):

```bash
COUCH_AUTOSHOT=shot.png COUCH_AUTOSHOT_FRAME=240 xvfb-run -a -s "-screen 0 1920x1080x24" cargo run -p comfort_lab -- --windowed
```

## Licences
Code licence: to be confirmed by the owner (proposed: MIT OR Apache-2.0).
Bundled font: Atkinson Hyperlegible, SIL Open Font License 1.1 (`crates/couch_core/assets/fonts/`).
