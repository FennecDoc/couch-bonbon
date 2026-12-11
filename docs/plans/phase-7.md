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

## Exit criteria
- **A. Frame cap.** `couch_core` caps every app (launcher and games) at **60 fps by default**, in both V-Sync modes.
  New setting `frame_cap` under `[graphics]`: `auto` (= 60, or the tier's value), `30`, `60`, `120`, `off`
  (off = the display's refresh under Fifo; uncapped under "Low latency", shown with a warning line). Fix the
  `display.rs:30` comment. Frame-pacing stats (`perf.rs`) don't count a capped frame as late.
- **B. Calm launcher.** While the launcher is in front and nothing changes on screen, it stops redrawing at full rate:
  continuous for 2 s after any input or animation, then about 10 updates per second (controller input doesn't wake
  winit, so input is still polled at that rate and the first press after a pause may wait up to 100 ms; the next 2 s
  are continuous again). `Msaa::Off` on the launcher's camera. The launcher asks for the **low-power GPU**
  (`WgpuSettings.power_preference = LowPower`). Games keep the default (high performance) so a laptop with a real
  graphics card still uses it for games.
- **C. Graphics quality tiers** (`Low`, `Medium`, `High`), applied by `couch_core` to every game without game code:

  | Setting | Low | Medium | High |
  |---|---|---|---|
  | MSAA on 3D cameras | Off | Off | 4x |
  | Directional-light shadows | Off | 2 cascades, 1024², shorter distance | 4 cascades, 2048² (today) |
  | Bloom | Off (multiplies the glow limit by 0) | On | On |
  | Frame cap when `auto` | 60 | 60 | 60 |

  The frame cap stays 60 on every tier by default (heat is the problem); a player can raise it. New settings under
  `[graphics]` in `comfort.toml`: `quality = "auto" | "low" | "medium" | "high"` (default `auto`). A value the player
  picks always wins over detection. Games can read `Comfort::graphics_tier()` for their own extras (particle counts);
  none need it this phase. 2D cameras (Firefly Meadow, the launcher) get `Msaa::Off` on every tier.
- **D. Hardware detection.** Each app works out its own tier at start, from **its own** graphics adapter
  (`RenderAdapterInfo`: name, vendor, device id, device type, backend) and the monitor's resolution and refresh
  (`DisplayInfo`). Each game detects for itself, because the launcher (low-power GPU) and a game (high-performance
  GPU) can use different chips on the same laptop. Rule (to be calibrated against the owner's laptop log):
  - **Low:** CPU or virtual adapter; or an integrated chip at more than 1080p.
  - **Medium:** an integrated chip at 1080p or below; or an unknown device type (DX12 can report `Other`; vendor id
    Intel 0x8086 counts as integrated, NVIDIA 0x10DE as discrete, AMD stays unknown).
  - **High:** a discrete graphics card.
  Detection is recomputed at every start and when the monitor changes, so a new TV or docking re-detects by itself.
  The log records the full adapter, the monitor and the chosen tier with its reason.
- **E. Automatic step-down.** On `auto`, if a game misses frames (more than 20% of frames late over 10 s, using the
  existing `FramePacing` stats, ignoring loading, unfocused and paused time), it drops one tier, says so once in a
  quiet line ("Graphics lowered to Medium to keep the game smooth"), logs it, and remembers it for this hardware
  (`[graphics] stepped_down` keyed by a hardware fingerprint: vendor + device id + backend + monitor resolution and
  refresh). It never steps up by itself; choosing "Detect again" in Settings clears the memory.
- **F. Settings menu.** Two new rows: **Graphics** ("Auto — Medium (Intel Iris Xe, 3840×2160)" / Low / Medium /
  High; Activate on Auto runs "Detect again") and **Frame cap** (Auto 60 / 30 / 60 / 120 / Off). Both apply at once.
- **G. Contract 0.1.3.** `[graphics]` is additive with serde defaults; every 0.1.x accepts every other (tested both
  ways); older binaries keep the new keys when they save (existing `save` merge, tested). `COMFORT_SCHEMA` and the
  manifest are unchanged (the manifest denies unknown fields).
- **Tests:** tier rule table (each device type × resolution, vendor fallback); quality override beats detection;
  step-down (triggers at the threshold, not during loading/pause, once per 10 s window, remembered per fingerprint,
  cleared by Detect again); frame cap (`auto`/30/60/120/off mapping, capped frames not counted late); tier application
  (a 3D camera gets the tier's `Msaa`, a light gets the tier's cascades, bloom 0 on Low; a game's own later change is
  overwritten only for these components); launcher update-mode switching; contract 0.1.0–0.1.3 compatibility; settings
  round-trip with unknown keys. Clippy and fmt clean (Linux and the Windows target). Windows CI green.
- **Measured here (CPU side only, Linux; software rendering makes GPU numbers meaningless):** launcher updates per
  second idle on the library (before ~60, after ≤10 once idle), frames per second in Rover with the cap, main-thread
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
- **Tier application:** one system in `couch_core` (`Update`, after game systems) sets `Msaa` on every camera (3D gets the
  tier's value, 2D gets `Off`), `CascadeShadowConfig` and `shadow_maps_enabled` on `DirectionalLight`s, and the
  `DirectionalLightShadowMap` size. It runs when the tier changes or a camera or light is added. Bloom folds the tier
  into `enforce_bloom_ceiling` (Low = 0). Cascades use `CascadeShadowConfigBuilder` (2 cascades, maximum distance 80)
  on Medium.
- **Detection timing:** `RenderAdapterInfo` reaches the main world when the renderer is ready; the tier starts as
  Medium until then (the first frames), then switches. Low-power preference is set before the renderer starts, so the
  launcher's choice is fixed (not detected).
- **Launcher calm mode:** a launcher system tracks the last input or animation time (`CouchInput` activity, focus pulse
  start, row scroll, toasts) and sets `WinitSettings` focused mode to `Continuous` or `reactive(100 ms)`. The focus
  pulse stops after 2 s of idle (border stays at the focused colour). Waiting mode during a game (`handover.rs`) is
  unchanged and takes priority.

## Risks
- **A strong integrated chip rated Low or Medium:** a visible quality loss, but a safe one (cooler); the player can
  pick High, and the step-down never raises quality by itself.
- **Detection reported as `Other` on DX12:** the vendor fallback covers Intel and NVIDIA; AMD lands on Medium.
- **The sleep-based cap can judder on Windows** if the system timer is coarse (15.6 ms default). Mitigation: request 1 ms
  timer resolution while running (`timeBeginPeriod`, one more reviewed `unsafe` call in `platform.rs`, released on
  exit), plus the short spin at the end; tested by the frame-pacing stats on the laptop.
- **Launcher input feels slower after idle:** at most 100 ms on the first press, then continuous. If the owner notices,
  raise the idle rate to 20–30 per second.
- **Changing MSAA live recompiles pipelines:** a one-time hitch when the tier changes (detection or step-down), not
  during normal play.
- **Old games** built before 0.1.3 ignore `[graphics]` (still run hot until rebuilt); the bundled games are rebuilt.

## Build order
1. Contract 0.1.3: `[graphics]` settings and tests.
2. Frame cap and Windows timer resolution (+ tests), fix the Low latency comment.
3. Tier application in `couch_core` (+ tests, screenshots per tier).
4. Detection, fingerprint, logging (+ rule tests).
5. Step-down (+ tests, forced with a debug-only override that marks frames late).
6. Launcher calm mode, launcher `Msaa::Off` and low-power GPU (+ updates-per-second measurement).
7. Settings rows (+ screenshots at 100% and 175%).
8. C (fairer joining) only if the owner confirmed the cause.
9. Docs, digest, CI.

## Out of scope
- Battery mode (lower cap on battery), rendering below native resolution on 4K (needs a prototype: Bevy's
  `MainPassResolutionOverride` doesn't cover post-processing), a GPU benchmark, per-setting overrides beyond Graphics and
  Frame cap, and changes to how games pick their GPU.
