# Phase 7 Plan — Cooler Running & Automatic Graphics Quality

Branch: `phase-7/graphics-tiers`. Comes from the owner's laptop test (December 2026): **the laptop runs hot while
Couch Bonbon runs**, and the owner asked for **a hardware detection step that tunes the defaults on first launch**.

A read-only review (Fable, checked by me at file:line) found no CPU waste: main threads use about 1–2% of a core, and
the launcher already drops to about one update per second while a game runs. The heat is the graphics chip:

1. **3D games use Bevy's heaviest defaults at native resolution, with no quality setting.** No `Msaa` is set anywhere,
   so cameras get 4x MSAA on an HDR (Rgba16Float) target, plus bloom, plus a directional light with 4 shadow cascades
   at 2048² (`apps/bonbon_rover/src/game.rs:117-124`, `apps/comfort_lab/src/main.rs:71,107`).
2. **"Low latency" V-Sync is uncapped.** `PresentModePref::Mailbox` → Bevy falls back Mailbox → Immediate, not Fifo
   (`bevy_render-0.20.1/src/view/window/mod.rs:486-490`); our comment at `crates/couch_core/src/display.rs:30` is wrong.
   There is no frame limiter, and 120/144 Hz screens render at full refresh.
3. **The launcher redraws a still library continuously while focused** (Bevy's `WinitSettings::game()` default;
   `handover.rs:213` restores it after a game), with 4x MSAA on its `Camera2d`.
4. **Everything asks for the high-performance GPU** (`bevy_render-0.20.1/src/settings.rs:86-87`), which wakes the
   discrete chip on dual-GPU laptops, even for the launcher.

The owner agreed to this scope: heat fixes as the baseline, automatic graphics tiers with the owner's overrides,
hardware detection with re-detection when the hardware changes, and an automatic step-down. Battery mode and
lower-resolution rendering are later. **C (fairer joining) from Phase 6 joins this phase only if the owner's
join-order check confirms the cause**; its plan is unchanged (`phase-6.md`).

## Status (A–G built; C and H wait for the owner)
| Item | Result | Evidence |
|---|---|---|
| Contract 0.1.3 `[graphics]` | Done | 8 tests (cap divides the refresh rate, round trip, unknown values → Auto, the player's choice wins, memory bounded); save merge keeps removals; 0.1.0–0.1.3 accept each other |
| A. Frame cap | Done | 4 tests (Fifo at refresh = no limiter, Low latency always capped, steady rhythm, lateness against the cap); log `frame cap: 60.0 fps`; Windows CI: `sleep(1 ms)` overshoots 0.53 ms median, 0.54 ms worst (run 48759212556), inside the 1.5 ms early wake, so no `timeBeginPeriod` |
| B. Calm launcher | Done | ~31 updates/s when idle on the virtual screen (full rate before: ~40 there, 60 on a 60 Hz TV); a stick flick and a D-pad tap while calm both moved the selection; flick test fails without the fix; letting go of a held stick is not another step (test, found in review); a flick in the first update after a game doesn't reach the launcher (test); calm switching tested headless (idle → calm, input or a visible change → full rate) |
| C. Tiers | Done | 3 app tests (cameras, lights, shadow map; a game's later change kept; Auto = Medium until detected); `rover-tiers.png`, `comfortlab-low-vs-high.png`; Firefly MSAA comparison `firefly-medium-vs-high.png`. On Low the Glow limit row has no effect (glow is off). |
| D. Detection | Done (rule provisional; by pixel count, so 1920×1200 counts as 1080p) | rule and vendor-fallback tests; log line with adapter, screen, tier and reason (here: llvmpipe → Low, "software renderer") |
| D2. First launch line | Done | "Graphics set to High for this computer — change it in Settings" on first run, not on the next |
| E. Step-down | Done | headless test of every guard (fires after the 15 s settle, one tier at a time; never at Low, on a software renderer, in the launcher, while paused, or on a chosen tier); end to end **without forcing** (`COUCH_FAKE_GPU=discrete`, Rover at ~6 fps): High → Medium → Low, 15 s apart, each with its notice; remembered on the next start (`rover-step-down-notice.png`) |
| F. Settings rows | Done | test; `game-settings-graphics.png` (100%, 175%), `launcher-settings-graphics.png` (shows the last game's detection) |
| Small per-frame savings | Done | Firefly HUD writes only changes; display info compared directly; perf env var read once |
| Measured here (CPU stands in for drawing: software renderer) | Done | Rover with one player, 15 s: Phase 6 ~5.8 fps vs Phase 7 Auto (Low here) ~17 fps for the same CPU time (about a third of the work per frame); Phase 7 High ~6.3 fps (about 8% less per frame). Idle launcher in a window, 15 s: 50 → 37 CPU-s (−27%), steady at 31 updates a second. At full screen both launchers are limited to ~40 frames a second by software drawing, so no difference shows there. |
| C (Phase 6, fairer joining) | Waiting | owner's join-order check |
| H. Lower-resolution rendering | Waiting | the laptop log (4K on a built-in chip?) |

### Deviations
- "Detect again" is choosing Auto again in the Graphics row (Confirm cycles values as on every row); it forgets the
  step-down for the hardware in use.
- Reset to defaults keeps what is known about the hardware (detections and step-downs).
- The tiers' frame cap row was dropped from the table: the cap is the same on every tier (A).
- **High is only a little lighter than before** (about 8% less work per frame here): on a laptop with a graphics card
  and a 60 Hz screen, where the cap changes nothing, games on Auto (High) run about as hot as in Phase 6. Medium and
  Low are much lighter. The laptop log decides whether Auto should pick Medium there.
- Found in the advisor's review and fixed: the step-down needed 480 frames in its window, so a game below 48 fps could
  never step down (now 30 frames; the 15 s settle guarantees a full window); letting go of a held stick could move the
  selection again in calm mode (a flick now counts only from a centred stick).
- Debug-only `COUCH_FAKE_GPU=discrete|integrated` and `COUCH_FORCE_LATE=1` were added to check detection and the
  step-down on the software renderer.

## Exit criteria
- **A. Frame cap.** `couch_core` caps every app (launcher and games) by default, in both V-Sync modes. New setting
  `frame_cap` under `[graphics]`: `auto`, `30`, `60`, `120`, `off` (off = the display's refresh under Fifo; uncapped
  under "Low latency", shown with a warning line). **The cap always divides the refresh rate evenly**, so frames don't
  judder: `auto` = refresh ÷ the largest whole number that keeps it at 50 fps or more (60 → 60, 75 → 75, 120 → 60,
  144 → 72, 165 → 55); a chosen number rounds to the nearest even divisor. Under Fifo, when the cap is within 5% of the
  refresh rate, no sleep happens at all. Frame-pacing stats (`perf.rs`) measure lateness against the effective frame
  period (the cap), not the refresh. Fix the `display.rs:30` comment.
- **B. Calm launcher.** While the launcher is in front and nothing changes on screen, it stops redrawing at full rate:
  continuous for 2 s after any input or animation, then about **30 updates per second** (controller input doesn't wake
  winit, so input is polled at that rate; the first press after a pause may wait up to 33 ms; the next 2 s are
  continuous again). A **scripted stick flick and D-pad tap shorter than one idle update** must still move the
  selection (the Phase 6 key-tap class of bug); if they are lost, the idle rate goes up or input wakes the loop.
  Frame-pacing stats pause in calm mode. `Msaa::Off` on the launcher's camera. The launcher asks for the **low-power GPU**
  (`WgpuSettings.power_preference = LowPower`). Games keep the default (high performance) so a laptop with a real
  graphics card still uses it for games.
- **C. Graphics quality tiers** (`Low`, `Medium`, `High`), applied by `couch_core` to every game without game code:

  | Setting | Low | Medium | High |
  |---|---|---|---|
  | MSAA on 3D cameras | Off | Off | 4x |
  | Directional-light shadows | Off | 1 cascade, 1024² | 2 cascades, 2048² |
  | Bloom | Off (multiplies the glow limit by 0) | On | On |

  **Every tier is lighter than today** (today = 4x MSAA and 4 cascades at 2048² out to 150 m): shadows reach only as far
  as the game needs, set by a `ShadowReach` resource a game may insert (default 80 m; Rover's fixed camera needs less).
  So even a laptop with a separate graphics card and a 60 Hz screen, where the cap does nothing, runs cooler. The frame
  cap is the same on every tier (A); a player can raise it. New settings under
  `[graphics]` in `comfort.toml`: `quality = "auto" | "low" | "medium" | "high"` (default `auto`). A value the player
  picks always wins over detection. An unknown value (from a newer version) falls back to `auto` instead of failing
  the load (tested). Games can read `Comfort::graphics_tier()` for their own extras (particle counts);
  none need it this phase. The launcher's camera gets `Msaa::Off`; Firefly Meadow's 2D camera follows the tier's MSAA
  (it draws meshes whose edges would roughen), checked by comparing screenshots.
- **D. Hardware detection.** Each app works out its own tier at start, from **its own** graphics adapter
  (`RenderAdapterInfo`: name, vendor, device id, device type, backend) and the monitor's resolution and refresh
  (`DisplayInfo`). Each game detects for itself, because the launcher (low-power GPU) and a game (high-performance
  GPU) can use different chips on the same laptop. Rule (to be calibrated against the owner's laptop log):
  - **Low:** CPU or virtual adapter; or an integrated chip at more than 1080p.
  - **Medium:** an integrated chip at 1080p or below; or an unknown device type (DX12 can report `Other`; vendor id
    Intel 0x8086 counts as integrated, NVIDIA 0x10DE as discrete, AMD stays unknown).
  - **High:** a discrete graphics card.
  Detection is recomputed at every start and when the monitor changes, so a new TV or docking re-detects by itself.
  The log records the full adapter, the monitor and the chosen tier with its reason. **The rule is calibrated with the
  owner's laptop log before D is built** (see "Data needed from the laptop").
- **D2. First launch.** The first time a game detects a tier for this hardware, it shows one quiet line for a few
  seconds: "Graphics set to Medium for this computer — change it in Settings".
- **E. Automatic step-down.** On `auto`, in a game (never the launcher), not on a CPU adapter, not already at Low, if a game misses frames (more than 20% of frames late over 10 s, using the
  existing `FramePacing` stats, ignoring loading, unfocused and paused time), it drops one tier, says so once in a
  quiet line ("Graphics lowered to Medium to keep the game smooth"), logs it, and remembers it for this hardware
  (`[graphics] stepped_down` keyed by a hardware fingerprint: vendor + device id + backend + monitor resolution and
  refresh). It never steps up by itself; choosing "Detect again" in Settings clears the memory. After any tier change
  it waits 15 s before judging again. CI runs on a software renderer that is always late: the CPU-adapter guard keeps
  step-down out of the launch checks (tested). The launcher reloads `comfort.toml` when a game exits, so it never
  writes back an old copy over the game's `stepped_down` (tested).
- **F. Settings menu.** Two new rows: **Graphics** (Auto / Low / Medium / High; Activate on Auto runs "Detect
  again"). In a game the row shows what that game detected ("Auto — Medium (Intel Iris Xe, 3840×2160)"). The launcher
  uses the low-power chip, so it never shows its own detection: it shows what the last game recorded
  (`[graphics] last_detected`, written by games), or plain "Auto" before any game has run and **Frame cap** (Auto 60 / 30 / 60 / 120 / Off). Both apply at once.
- **G. Contract 0.1.3.** `[graphics]` is additive with serde defaults; every 0.1.x accepts every other (tested both
  ways); older binaries keep the new keys when they save (existing `save` merge, tested). `COMFORT_SCHEMA` and the
  manifest are unchanged (the manifest denies unknown fields).
- **Tests:** tier rule table (each device type × resolution, vendor fallback); quality override beats detection;
  step-down (triggers at the threshold, not during loading/pause, once per 10 s window, remembered per fingerprint,
  cleared by Detect again); frame cap (`auto`/30/60/120/off mapping, capped frames not counted late); tier application
  (a 3D camera gets the tier's `Msaa`, a light gets the tier's cascades, bloom 0 on Low; applied when the tier changes
  or a camera or light is added, so a game that changes these afterwards on purpose keeps its change); launcher update-mode switching; contract 0.1.0–0.1.3 compatibility; settings
  round-trip with unknown keys. Clippy and fmt clean (Linux and the Windows target). Windows CI green.
- **Measured here (CPU side only, Linux; software rendering makes GPU numbers meaningless):** launcher updates per
  second idle on the library (before ~60, after about 30 once idle), frames per second in Rover with the cap, main-thread
  CPU before/after. Screenshots of each tier in Rover and Comfort Lab, and of the Settings rows.
- **Docs:** D-033 (frame cap and calm launcher; amends D-006's "Mailbox optional" with the cap), D-034 (graphics
  tiers, detection, step-down; contract 0.1.3); README and release `README.txt` (Graphics and Frame cap); Phase 7
  digest with a short laptop test (feel the heat, Task Manager GPU column before/after, the detected tier line).

Not verifiable here: real GPU load and temperature, Windows' device-type reporting on the laptop, whether the low-power
GPU request picks the integrated chip on the laptop.

## Design notes
- **Frame cap:** a `Last`-schedule system in `couch_core` sleeps until the next frame deadline (sleep to ~1.5 ms before,
  then spin briefly), so it works with any present mode. Under Fifo at 60 Hz the cap is a no-op. On a 120 Hz screen
  with a 60 cap, frames land on every other refresh. `bevy_framepace` is not used (no Bevy 0.20 release confirmed;
  a ~40-line limiter is easy to test).
- **Tier application:** one system in `couch_core` (`Update`, after game systems), running only when the tier changes
  or a camera or light is added, sets `Msaa` on every camera (3D gets the
  tier's value, 2D gets `Off`), `CascadeShadowConfig` and `shadow_maps_enabled` on `DirectionalLight`s, and the
  `DirectionalLightShadowMap` size. It runs when the tier changes or a camera or light is added. Bloom folds the tier
  into `enforce_bloom_ceiling` (Low = 0). Cascades use `CascadeShadowConfigBuilder` (2 cascades, maximum distance 80)
  (High: 2 cascades; Medium: 1 cascade; maximum distance from `ShadowReach`).
- **Detection timing:** `RenderAdapterInfo` reaches the main world when the renderer is ready; the tier starts as
  Medium until then (the first frames), then switches. Low-power preference is set before the renderer starts, so the
  launcher's choice is fixed (not detected).
- **Launcher calm mode:** a launcher system tracks the last input or animation time (`CouchInput` activity, focus pulse
  start, row scroll, toasts) and sets `WinitSettings` focused mode to `Continuous` or `reactive(33 ms)`. The focus
  pulse stops after 2 s of idle (border stays at the focused colour). Waiting mode during a game (`handover.rs`) is
  unchanged and takes priority.

## Risks
- **A strong integrated chip rated Low or Medium:** a visible quality loss, but a safe one (cooler); the player can
  pick High, and the step-down never raises quality by itself.
- **Detection reported as `Other` on DX12:** the vendor fallback covers Intel and NVIDIA; AMD lands (High: 2 cascades; Medium: 1 cascade; maximum distance from `ShadowReach`).
- **The sleep-based cap can judder on Windows** if the system timer is coarse. First measure `sleep(1 ms)` precision in
  Windows CI (a small test that logs the spread); only if it is coarse, request 1 ms timer resolution while running
  (`timeBeginPeriod`, one more reviewed `unsafe` call in `platform.rs`, released on exit). The short spin at the end
  covers the rest; checked with the frame-pacing stats on the laptop.
- **4K on a built-in chip:** even Low shades four times the pixels of 1080p, and step-down has nowhere to go below
  Low. If the laptop log shows this case, rendering below native resolution moves into this phase as item H
  (prototype first) — decided with the owner when the log arrives.
- **Launcher input feels slower after idle:** at most 33 ms on the first press, then continuous. If the owner notices, wake
  the loop on controller input instead.
- **Changing MSAA live recompiles pipelines:** a one-time hitch when the tier changes (detection or step-down), not
  during normal play.
- **Old games** built before 0.1.3 ignore `[graphics]` (still run hot until rebuilt); the bundled games are rebuilt.

## Data needed from the laptop (before D is built)
From the current build (Phase 6), so it is also the "before" baseline:
- `%APPDATA%\couch_bonbon\saves\launcher\logs\games\org.couchbonbon.bonbon_rover-last.log` (the GPU adapter line:
  name, device type, backend) and `…\saves\launcher\logs\couch.log` (the `display:` line: resolution, refresh rate).
- `present_mode` in `%APPDATA%\couch_bonbon\config\comfort.toml`.
- Task Manager → Details, GPU column: the launcher alone on the library for 2 minutes, then Bonbon Rover running.

A, B and C don't depend on it and are built first. D's rule, and whether H is needed, wait for it.

## Build order
1. Contract 0.1.3: `[graphics]` settings and tests (including unknown values → `auto`).
2. Frame cap (+ tests; Windows sleep-precision measurement in CI), fix the Low latency comment.
3. Launcher calm mode, launcher `Msaa::Off` and low-power GPU (+ flick/tap test, updates-per-second measurement).
4. Tier application in `couch_core` with lighter shadows on every tier (+ tests, screenshots per tier, Firefly
   comparison).
5. Detection, fingerprint, logging, first-launch line (rule calibrated with the laptop log).
6. Step-down (+ tests, forced with a debug-only override that marks frames late).
7. Settings rows (+ screenshots at 100% and 175%).
8. C (fairer joining) only if the owner confirmed the cause; H only if the log shows 4K on a built-in chip.
9. Docs, digest, CI.

## Out of scope
- Battery mode (lower cap on battery), rendering below native resolution on 4K (needs a prototype: Bevy's
  `MainPassResolutionOverride` doesn't cover post-processing), a GPU benchmark, per-setting overrides beyond Graphics and
  Frame cap, and changes to how games pick their GPU.

## Advisor review (pre-execution) — folded in
- High was today's rendering, so a laptop with a graphics card and a 60 Hz screen would have run just as hot: every
  tier is now lighter than today (shadows reach only as far as the game needs; High has 2 cascades).
- A fixed 60 cap judders on 75/144/165 Hz panels: the cap now always divides the refresh rate, skips sleeping when at
  the refresh rate, and lateness is measured against the cap.
- The launcher uses the low-power chip, so its Settings row would name the wrong chip: games record what they detected
  and the launcher shows that.
- 10 updates per second in calm mode could lose a quick stick flick: 30 per second, with a scripted flick/tap test;
  pacing stats pause in calm mode.
- Step-down guards: never in the launcher, on a CPU adapter (CI) or at Low; 15 s settle after a change; the launcher
  reloads settings after a game so it doesn't overwrite `stepped_down`.
- 4K on a built-in chip may need lower-resolution rendering (H), decided when the laptop log arrives; the laptop log
  and Task Manager numbers are requested now as the "before" baseline, and D's rule waits for them.
- Smaller: Firefly keeps the tier's MSAA (mesh edges); tier application runs on change only (a game's deliberate change
  stays); `timeBeginPeriod` only if CI shows coarse sleeps; unknown setting values fall back to `auto`; a one-time
  first-launch line says what was chosen.
