# Couch Bonbon

A Rust + Bevy game runtime and 10-foot launcher for playing self-contained games on a living-room TV with DualSense / Switch Pro controllers.

- Specification: [`docs/SPEC.md`](docs/SPEC.md)
- Decisions (override the spec): [`docs/DECISIONS.md`](docs/DECISIONS.md)
- Phase plans: [`docs/plans/`](docs/plans/)
- Phase 1 digest and test checklist: [`docs/Phase-1-Digest.pdf`](docs/Phase-1-Digest.pdf)

## Workspace

| Crate | What it is |
|---|---|
| `crates/couch_contract` | Bevy-free contract: `manifest.toml`, `comfort.toml`, platform paths, `COUCH_LAUNCH` protocol |
| `crates/couch_core` | Bevy runtime plugin used by every game and the launcher |
| `crates/couch_launcher` | The launcher (placeholder until Phase 3) |
| `apps/comfort_lab` | Phase 1 demo: TV display, controller prompts, comfort filters |

## Running Comfort Lab on the Windows 10 TV laptop

> **GitHub access is not working yet from the build environment** (push returns 403), so the branch is not on GitHub and CI has not run. Until that is fixed, use **Option C**. Options A and B work once the `phase-1/foundation` branch is pushed.

### Option A — download the CI build
1. On GitHub, open **Actions → CI**, pick the latest green run on the branch, and download the `couch-bonbon-windows-x64` artifact.
2. Unzip it anywhere and double-click `comfort_lab.exe`. Fonts and shaders are built in; no other files are needed.

### Option B — build from source
1. Install Rust from <https://rustup.rs> (accept the default MSVC toolchain; it installs the Visual Studio C++ Build Tools if missing).
2. In PowerShell:
   ```powershell
   git clone https://github.com/FennecDoc/couch-bonbon
   cd couch-bonbon
   git checkout phase-1/foundation
   cargo run --release -p comfort_lab
   ```
   The first build takes 10–20 minutes (Bevy is large); later builds are quick.

### Option C — build from the git bundle (works today)
1. Save `couch-bonbon.bundle` (sent in the chat) somewhere, e.g. `Downloads`.
2. Install Rust as in Option B, then in PowerShell:
   ```powershell
   git clone -b phase-1/foundation $HOME\Downloads\couch-bonbon.bundle couch-bonbon
   cd couch-bonbon
   cargo run --release -p comfort_lab
   ```

### Using it
- Opens borderless fullscreen on the **primary** display. Set the TV as the main display in Windows (Settings → System → Display → "Make this my main display"), or use `--windowed` for a desktop window.
- **Options / + / Menu**: pause & comfort menu. D-pad or left stick moves, **Cross / B / A** (bottom button) changes or selects, **Circle / A / B** (right button) closes.
- In the menu, **L1 / R1** (L / R, LB / RB) switch between the two columns; Left/Right change the focused setting.
- **Hold Create / − / View for 1.5 s** (or start with `--diagnostics`): diagnostics overlay (controller name and USB ids, detected family, last button pressed, monitor, refresh rate, scale factor).
- If prompts don't match your controller, set **Button prompts** in the menu manually.
- Comfort settings are saved to `%APPDATA%\couch_bonbon\config\comfort.toml`; a session log is written to `%APPDATA%\couch_bonbon\saves\comfort_lab\logs\couch.log`.
- Debug builds only: keyboard fallback (arrows/WASD, Enter, Backspace, Esc, Tab, Q/E, F3).

### Please report back (hardware sign-off)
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
```

Linux needs `libudev-dev libasound2-dev libx11-dev libxkbcommon-x11-0 libwayland-dev pkg-config`.

Headless screenshot (used for verification without a display):

```bash
COUCH_AUTOSHOT=shot.png COUCH_AUTOSHOT_FRAME=240 xvfb-run -a -s "-screen 0 1920x1080x24" cargo run -p comfort_lab -- --windowed
```

## Licences
Code licence: to be confirmed by the owner (proposed: MIT OR Apache-2.0).
Bundled font: Atkinson Hyperlegible, SIL Open Font License 1.1 (`crates/couch_core/assets/fonts/`).
