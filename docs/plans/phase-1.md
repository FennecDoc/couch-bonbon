# Phase 1 Plan — Foundation & TV Ergonomics

Target: Bevy 0.20.1 (MSRV 1.97.1), Windows 10 primary, Linux secondary.

## Exit criteria (adapted per D-001)
Build side: workspace compiles for Linux and `x86_64-pc-windows-*`, tests pass, headless screenshot of the demo (Xvfb + lavapipe) shows the comfort menu and glyphs.
Owner side (hardware): demo runs borderless on the TV at native res; glyphs switch DualSense↔Switch Pro when the other pad is used; comfort filters toggled entirely by gamepad.

## Workspace
```
Cargo.toml                 (workspace, profiles)
.cargo/config.toml         (lld on Linux; nothing exotic for Windows)
crates/couch_contract      (no Bevy) manifest, comfort schema, paths, launch protocol, CONTRACT_VERSION
crates/couch_core          (Bevy) CouchCorePlugin: display, input, comfort, ui kit
crates/couch_launcher      stub binary (real work in Phase 3)
examples/ or apps/comfort_lab  Phase-1 exit demo
assets/fonts               OFL font (Atkinson Hyperlegible or Inter)
.github/workflows/ci.yml   Linux test + Windows (MSVC) build, upload artifact
```

## couch_contract
- `ComfortSettings` (serde, TOML): ui_scale 1.0–1.75, gamma, brightness cap, night dim, blue-light 0–1, flags (no_shake, no_flash, bloom_ceiling), deadzones (inner/outer), response curve. `clamp()`; load/save with atomic write; defaults on missing/corrupt file (keep backup of corrupt file).
- `Manifest` per D-013 + `validate()` and `is_compatible(CONTRACT_VERSION)` (semver).
- `paths` per D-012 (via `directories` crate) + env override `COUCH_BONBON_HOME` for tests/portable.
- `LaunchContext` (JSON in env var `COUCH_LAUNCH`): contract version, comfort file path, save dir, package dir, preferred monitor, launcher pid. Games run standalone when absent.
- Unit tests for all of the above.

## couch_core::CouchCorePlugin
- **display:** borderless fullscreen on chosen monitor, PresentMode Fifo; `UiScale = (window_height / 1080) * comfort.ui_scale`, recomputed on resize/setting change. `--windowed` flag for dev.
- **input:** `CouchAction` (Confirm, Back, Pause, Up/Down/Left/Right, Tab L/R, …) from positional `GamepadButton`s + left stick/D-pad; radial inner/outer deadzone + linear/exponential curve helpers (pure fns, unit tested); repeat-on-hold for navigation. `ControllerFamily` from vendor id (Sony 0x054C, Nintendo 0x057E, else Generic) → `ActiveGlyphSet` resource switches to the pad that last produced input. Debug-only keyboard fallback (D-002). Feeds `bevy_input_focus` directional navigation.
- **comfort:** load `ComfortSettings` (from `COUCH_LAUNCH` or default path) into a resource; persist on change (debounced). Enforced visuals (D-007):
  - Scene: `ColorGrading` on cameras (exposure/gain for brightness cap, gamma, temperature for blue light).
  - Global incl. UI: final full-screen pass. Preferred: custom post-process shader after UI (gamma, brightness cap, warm tint via multiply). Fallback if render-graph ordering after UI proves impractical in 0.20: top-most full-screen UI overlay for dimming + warm tint.
  - `ComfortFlags` resource for cooperative flags.
- **ui kit:** focus-ring styling (accent border + scale pop) on `bevy_input_focus` focused entity; widgets: button, toggle, slider (left/right adjusts), glyph hint bar ("[Confirm] Select  [Back] Back"). Minimum font size 28px @1080p reference.
- **glyphs:** procedural (UI shapes/text) per family: Sony → cross/circle/square/triangle drawn shapes; Nintendo/Generic → letters. No trademarked artwork.

## comfort_lab (exit demo)
Simple 3D scene (lit primitives, bright emissive objects) + right-side comfort panel: UI scale, gamma, brightness cap, night dim, blue light, flags. Hint bar shows live glyphs. Pause button opens/closes panel.

## Build/CI
- Profiles: dev `opt-level=1`, deps `opt-level=3`; release `lto="thin"`, `codegen-units=1`. Optional `dev` feature for `bevy/dynamic_linking` (Linux only).
- Local cross-check: `cargo build --target x86_64-pc-windows-gnu` via mingw.
- GitHub Actions: ubuntu (fmt, clippy, test) + windows-latest (build release, upload `comfort_lab.exe` + assets as artifact).

## Git
- `main`: docs (spec, decisions) — initial commit (repo is empty).
- `phase-1/foundation`: Phase 1 work; owner approves at phase end before merge to main.

## Risks to verify on hardware (flag to owner)
- gilrs on Windows: DualSense/Switch Pro detection & positional mapping (Steam Input may present pads as Xbox).
- Post-process after UI in Bevy 0.20 render graph.
- Lavapipe screenshots ≠ real GPU perf.

## Status — approved by owner (D-015); hardware test combined with Phase 2, fixes go into Phase 3 (D-016)

| Check | Result |
|---|---|
| `cargo test --workspace` | 37 tests pass (contract 18, core 13 unit + 5 headless gamepad, + doctest) |
| `cargo clippy --workspace --all-targets`, `cargo fmt --check` | clean |
| Windows target (`cargo check --target x86_64-pc-windows-gnu`, full Bevy cross-build of a spike) | compiles; **not run on Windows** — needs owner test |
| Headless render (Xvfb + lavapipe) | 3D scene, UI, glyphs render — see `docs/screenshots/phase-1/` |
| Comfort pass covers UI | pixel check on the menu title (UI-only): mean blue 93 → 20, peak 740 → 320 with night dim 40% + blue-light 100% |
| Borderless fullscreen at 3840×2160 | window fills monitor, UI scale 2.0 (layout identical to 1080p) |
| End-to-end via debug keyboard | Pause → navigate to Night dimming → adjust ×4 → value 0.20 persisted to `comfort.toml` |
| Gamepad pipeline (simulated DualSense 054C / Switch Pro 057E via Bevy raw gamepad events) | family detection, prompt flip to last-used pad, positional Confirm/Back, D-pad repeat, stick deadzone, disconnect fallback — all pass |
| Comfort pass on every main-texture path | sRGB-encoded (default LDR), linear LDR, HDR: near-neutral setting matches unfiltered within 1 level; filtered differs |
| Glow limit | halo beside the emissive sphere: mean RGB (90,104,123) at 100% → (73,77,92) at 0% |
| Menu at 175% UI size | panel shrinks to fit the screen (`FitToScreen`); Comfort Lab layout fits — screenshots committed |
| OS scale factor 1.5 at 4K | UI scale 1.33 → frame identical to scale 1.0 (title region diff 0) |
| Real controllers on Windows (gilrs backend, Steam Input interference) | **untested** — owner sign-off |

Deviations from the plan:
- Font: Atkinson Hyperlegible taken from the Ubuntu package (`fonts-atkinson-hyperlegible`, OFL-1.1) because GitHub downloads are blocked in the build environment. It replaces Bevy's default font handle, so all text uses it.
- The comfort shader is import-free WGSL with two entry points (linear vs sRGB-encoded main texture); Bevy 0.20 does not preprocess `#import` in `.wgsl`.
- Initial focus uses `DefaultFocus` / `FocusOrder` components. L1/R1 always move focus horizontally (needed to leave adjustable rows, e.g. menu columns).
- Glow limit scales the game's authored `Bloom` intensity (`AuthoredBloom`).
- The comfort pass picks its shader path from the view's resolved compositing space, not just the texture format.
- `--diagnostics` shows the overlay from start; every monitor is logged.
- Diagnostics also writes `<save_dir>/logs/couch.log`; `COUCH_AUTOSHOT` enables headless screenshots.
