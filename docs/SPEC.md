# Couch Bonbon — TV Game Engine & Launcher Specification

> Repository copy of the owner's specification (Google Doc). Small corrections are applied inline and marked *(→ D-xxx)*; see `docs/DECISIONS.md`, which takes precedence over this document.

High-Performance Rust/Bevy Architecture for Living-Room TV Environments and Out-of-Process Game Distribution
# 1. Problem Statement & Vision
Modern PC gaming setups tether players to desks, high-DPI monitors, and keyboard/mouse peripherals. While modern operating systems allow plugging laptops into living room TVs via HDMI, the resulting experience suffers from small UI text, missing controller navigation in OS shells, irregular frame pacing, and disparate controller bindings across custom game prototypes.
## Core Goal
The primary objective is to engineer a repeatable, lightweight game ecosystem implemented in Rust and the Bevy Engine. This platform enables developing, launching, and playing self-contained 2D and 3D games on an HDMI-connected television using mainstream console gamepads (specifically Sony PlayStation 5 DualSense and Nintendo Switch Pro / Joy-Con controllers).
## Ergonomic & Living-Room UX Requirements
- Zero Keyboard/Mouse Dependency: Once the launcher is initiated, all actions—navigation, game selection, gameplay, settings adjustment, and game termination—must be entirely operable via gamepad.
- 10-Foot Viewing Readability: All user interfaces, debug metrics, and game HUD layers must adhere to 10-foot viewing guidelines, implementing strict minimum typography thresholds and high-contrast navigational indicators.
- Global Visual Comfort & Eye-Strain Mitigation: Late-night living room sessions require platform-wide visual comfort adjustments. The runtime must enforce persistent system-wide display adaptations including dynamic UI magnification, brightness/gamma capping, blue-light reduction, tonemapping bounds, and accessibility toggles for motion sickness and screen-flash dampening.
## Long-Term Platform Vision
Beyond a local arcade launcher, the platform enforces a clean operational boundary between the platform supervisor and individual games. By standardizing execution contracts, configuration synchronization, and asset encapsulation, creators can export standalone game packages that seamlessly execute on any host running the baseline runtime/launcher environment.
# 2. Architectural Options Considered & Chosen Approach
Selecting the foundation for a living-room runtime necessitates balancing ecosystem access, developer iteration speed, long-term stability, and execution safety.
| Architectural Option | Primary Advantages | Disqualifying Factors / Trade-Offs | Evaluation Status |
| Official Console Dev (PS Partners / Nintendo Dev) | Direct native access to consumer hardware; hardware-guaranteed 10-foot experience. | Gated behind formal commercial entity registration, NDA-bound SDKs, costly target devkits, and inability to run on retail hardware without approval. | Rejected: Incompatible with open, self-hosted, personal developer workflows. |
| Monolithic / Single-Game Engine | Direct binary embedding; zero cross-process orchestration; straightforward single-binary release. | Forces reinvention of controller normalization, TV scaling, comfort presets, and window management per title; fragments ecosystem. | Rejected: Prohibits scalable multi-game library model and slows down rapid prototyping. |
| Custom Rust Engine from Scratch | Minimal binary overhead; complete low-level control over Vulkan/wgpu and thread scheduling. | Enormous upfront time investment in writing scene graphs, PBR pipelines, audio mixers, and UI toolkits before game development can begin. | Rejected: Diverts focus from gameplay development and ergonomic TV layer creation. |
| In-Process Dynamic Plugins (libloading / .dylib) | Shared memory space; zero IPC serialization overhead; ultra-fast state handoff. | Rust lacks a stable ABI; compiler/Bevy version mismatches trigger UB; engine panics or GPU device-lost events crash the entire shell. | Rejected: Fragile lifecycle management and complex dependency alignment. |
| Out-of-Process Package Execution (Subprocess) | Total process and memory isolation; binary stability across Rust toolchains; clean crash recovery; easy packaging. | Requires lightweight IPC or CLI initialization for configuration handoff; negligible process start overhead (~150ms). | Chosen: Optimal resilience, modularity, and distribution design. |
## Chosen Architecture & Architectural Rationale
The platform adopts a Modular Rust + Bevy Architecture with Out-of-Process Package Execution.
- Bevy's Modular ECS & wgpu: Provides a modern data-driven architecture, cross-platform graphics pipeline, parallel scheduling, and a rich ecosystem while avoiding legacy C++ toolchain complexities.
- Subprocess Isolation: Each game compiles to an independent executable. If a game encounters an unhandled panic, memory exhaustion, or Vulkan driver failure, the host shell intercepts the exit code and safely restores the 10-foot launcher interface without session corruption.
- The Dual Nature of couch_core: couch_core functions at two levels:
- Static/Dynamic Library Dependency: Linked directly into the launcher and individual games to provide common schemas, controller layouts, and rendering filters.
- Runtime Supervisor: Instantiated as an orchestration service embedded inside the launcher to supervise subprocess lifecycles, monitor hardware hot-plug events, coordinate display ergonomics, and manage IPC synchronization.
# 3. Key Architectural Modules & Components
```
+-------------------------------------------------------------------------+
|                              COUCH LAUNCHER                             |
|  +------------------------+  +-------------------+  +----------------+  |
|  | Package Discovery/Reg  |  | Netflix-Style UI  |  | Global Config  |  |
|  +------------------------+  +-------------------+  +----------------+  |
+-------------------------------------------------------------------------+
                                    |
                             (Supervisor IPC)
                                    v
+-------------------------------------------------------------------------+
|                        COUCH RUNTIME (couch_core)                       |
|  +-----------------------+ +--------------------+ +-------------------+ |
|  | Display & HDMI Engine | | Visual Comfort / FX| | Input Normalizer  | |
|  +-----------------------+ +--------------------+ +-------------------+ |
|  +-----------------------+ +--------------------+ +-------------------+ |
|  | TV-First UI Focus Ring| | Process Supervisor | | Save Sandboxing   | |
|  +-----------------------+ +--------------------+ +-------------------+ |
+-------------------------------------------------------------------------+
                                    |
                         (Spawns Isolated Child)
                                    v
+-------------------------------------------------------------------------+
|                        GAME PACKAGE (couch_package)                     |
|  [ manifest.toml ] <--> [ Game Executable ] <--> [ assets/ Bundle ]    |
|  (Linked with couch_core types: inherits TV comfort, inputs, & scales)   |
+-------------------------------------------------------------------------+
```
## 3.1 Couch TV Runtime (couch_core)
The operational backbone of the ecosystem. It provides the shared algorithms and systems required to adapt desktop software into a resilient TV platform.
- Display & HDMI Ergonomics Manager:
- Enforces borderless fullscreen matching the primary TV display's native desktop resolution (typically 3840x2160 or 1920x1080).
- Uses the display's current desktop mode (no resolution/refresh switching) with strict V-Sync (FIFO presentation mode) or optional Mailbox mode to eliminate screen tearing on large panels. *(→ D-006)*
- Provides a deterministic dynamic scaling factor: base layouts scale relative to a 1080p reference baseline, auto-adjusting for 4K TV scaling thresholds.
- Visual Comfort & Eye-Strain Profile Engine (TvComfortSettings):
- Maintains a thread-safe, persistent configuration (`comfort.toml` in the platform config dir) applied across both the launcher and running games. *(→ D-012)*
- Dynamic post-processing parameters: UI scale multiplier (1.0x to 1.75x), gamma correction, global illumination/bloom ceiling clamping, and nighttime blue-light attenuation filters.
- Accessibility toggles: Global flags to disable camera shake systems and suppress high-frequency screen-flashing shaders. These are cooperative flags games must respect; gamma/brightness/dimming/blue-light are enforced by the runtime. *(→ D-007)*
- Controller Normalization Layer:
- Wraps bevy_input and gilrs into an abstracted CouchAction mapping layer.
- Harmonizes physical differences between PS5 DualSense (Cross/Circle/Square/Triangle, symmetric sticks) and Nintendo Switch (A/B/X/Y layout inversion, offset sticks).
- Implements customizable inner/outer radial deadzones and response curves (linear vs. exponential).
- Dynamic Glyph Swap: Automatically pushes runtime button hint assets matching the currently active device (e.g., swapping DualSense Circle for Nintendo B on the fly).
- TV-First UI Kit:
- Directional navigation engine (D-Pad/Left Analog) maintaining focus states through a strict 2D spatial graph.
- High-visibility focus indicators (animated accent borders, scale-pops, and drop-shadow elevations).
- Standardized button bindings: Bottom Face = Select/Confirm, Right Face = Back/Cancel, Start/Options = Global Pause Menu.
  Exception: on a Switch Pro, A (right) confirms and B (bottom) goes back, as on a Switch (D-036).
- Package Lifecycle & IPC Supervisor:
- Manages the execution lifecycle of game binaries via std::process::Command / asynchronous process streams.
- Passes a launch context (contract version, comfort file path, save dir, package dir) to the game via the `COUCH_LAUNCH` environment variable (JSON), defined in the Bevy-free `couch_contract` crate. *(→ D-005)*
- Intercepts OS signals and window focus events, restoring the primary launcher interface seamlessly upon child exit.
## 3.2 Game Package (couch_package)
A standardized directory structure containing all data and logic required to run a game under the runtime.
```
/MyGamePackage/
├── manifest.toml
├── bin/
│   └── game_executable(s) (x86_64 PE and/or ELF)
├── assets/
│   ├── models/
│   ├── textures/
│   └── audio/
└── metadata/
    ├── cover_hero.png
    └── icon.png
```

- Game Contract & Manifest (manifest.toml):
- Defines the boundary parameters required by the launcher and supervisor.
- Structure:
```toml
[package]
id = "org.couchbonbon.spacewar"
version = "1.0.4"
name = "Deep Space TV"
synopsis = "A fast-paced local arcade space combat game."
runtime_version_req = ">=0.1.0, <0.2.0"
[entrypoint]
windows = "bin/spacewar.exe"   # per-platform, at least one (→ D-013)
linux = "bin/spacewar"
[media]
hero = "metadata/cover_hero.png"
icon = "metadata/icon.png"
[capabilities]
players = { min = 1, max = 2 }   # (→ D-009)
target_fps = 60                 # optional badge (→ D-013)
supported_controllers = ["DualSense", "SwitchPro", "GenericGamepad"]  # Joy-Con deferred (→ D-008)
save_namespace = "spacewar"
```

- Game Executable & Bevy Systems:
- Standalone binary referencing bevy and couch_core.
- Integrates CouchCorePlugin, which automatically initializes the display profile, comfort overlay shaders, and input normalization systems specified by the supervisor.
- Asset Bundle (assets/):
- Bundled assets resolving relative to the package executable or active working directory, avoiding absolute system path dependencies.
- Sandboxed User Data Convention:
- To guarantee package immutability (enabling read-only shares and network drive execution), games must store save files, logs, and user keymaps in a sandboxed host directory determined by the supervisor:
- Linux: ~/.local/share/couch_bonbon/saves/<save_namespace>/
- Windows: %APPDATA%\couch_bonbon\saves\<save_namespace>\
- This is a directory convention, not a security boundary. *(→ D-012, D-013)*
## 3.3 Couch Launcher (couch_launcher)
The 10-foot, controller-driven front-end application presenting an integrated console experience on the living-room television.
- Package Discovery & Registry Scanner:
- Asynchronously monitors predefined library directories (the launcher's `games/` folder and the user packages dir) *(→ D-012)*.
- Parses and validates each manifest.toml against the `couch_contract` version (`runtime_version_req`). *(→ D-005)*
- Generates an in-memory game registry indexing cached metadata and cover artwork.
- Netflix-Style TV Library UI:
- Horizontal carousels with smooth snapping interpolation.
- Dynamic Hero Banner updating background imagery, synopsis, and game badges (e.g., "60 FPS", "2 Players", "DualSense Verified") when a title is focused.
- Dedicated "Quick Resume / Recently Played" row providing one-touch access to the latest games.
- Global Settings Overlay:
- Accessible inside games via the pause menu provided by CouchCorePlugin (→ D-003) and in the launcher via a controller menu chord (e.g., DualSense Options or Switch + button).
- Provides real-time sliders for TV UI scaling, night dimming, maximum bloom luminance, and controller deadzone visualizers.
- Displays host machine telemetry: active display resolution, refresh rate, and runtime version details. (CPU/GPU temps deferred → D-014.)
- Launch Orchestrator Client:
- When a game is selected, the launcher persists state, suspends Bevy rendering/audio loops (or minimises process CPU priority), and delegates execution to couch_core's process supervisor.
- Upon receiving the child process termination signal (exit code 0 or crash code), the launcher revives its rendering pipeline, refreshes game telemetry, and regains full controller focus.
# 4. High-Level Implementation Roadmap
The implementation plan is structured into four sequential, milestone-driven phases.
## Phase 1: Foundation & TV Ergonomics (couch_core MVP)
- Establish Cargo workspace containing couch_core, couch_launcher, and shared test crates.
- Configure optimized compilation profiles (lld linker, Bevy dynamic linking for debug, cranelift optional).
- Build the CouchCorePlugin for Bevy implementing borderless TV fullscreen, dynamic UI scaling reference logic, and gilrs controller mapping for PS5 DualSense and Switch Pro controllers.
- Implement the TvComfortSettings data structure with persistent TOML disk serialization.
- Exit Criteria: A baseline Bevy window renders on an HDMI-connected TV at native resolution, demonstrating switchable controller button glyphs (PS5 vs. Switch) and interactive toggle of eye-strain/dimming post-processing filters driven entirely via gamepad.
## Phase 2: First Playable 3D Game Package (couch_package Prototype)
- Formalize the manifest.toml specification and parser within couch_core.
- Build a functional 3D prototype game (e.g., low-poly arena rover/space flight) that consumes couch_core.
- Enforce sandboxed file saves writing to platform-appropriate user data directories.
- Test HDMI display performance, locking render framerates to display refresh rates without stuttering.
- Exit Criteria: A standalone game executable runs directly from the terminal, correctly consumes TvComfortSettings, honors controller deadzones, and reads all assets locally without ambient workspace dependencies.
## Phase 3: Out-of-Process Execution & Couch Launcher (couch_launcher MVP)
- Develop the couch_launcher frontend application utilizing Bevy and couch_core's TV UI Kit.
- Implement directory scanning to discover local game packages and parse manifests into memory.
- Build the horizontal browsing carousel with focus-ring navigation, hero banners, and dynamic art rendering.
- Implement subprocess orchestration: spawn the Phase 2 game package, place launcher in suspended wait mode, and safely handle focus return on game exit.
- Integrate the Global Settings Overlay for real-time comfort adjustments.
- Exit Criteria: The user powers on the laptop, launches couch_launcher, navigates the library, launches the 3D game using only a DualSense or Switch controller, plays the game, exits back to the launcher, and adjusts visual comfort settings without keyboard/mouse intervention.
## Phase 4: Packaging, Compatibility Enforcement & Distribution Readiness
- Develop packaging CLI tooling (cargo couch pack) to bundle game executables, manifests, and assets into compressed .couch packages or standalone zip bundles.
- Implement runtime semantic version checks to reject or flag incompatible game manifests before execution.
- Validate complete process crash isolation: intentionally trigger a panic within a game package and verify the launcher gracefully catches the exit signal and displays an informative 10-foot recovery notification.
- Perform deployment testing on a clean, secondary machine with no Rust or development toolchains installed.
- Exit Criteria: Clean installation and execution of the launcher and games on an unprovisioned secondary laptop connected to an external TV, maintaining seamless plug-and-play controller experience and robust out-of-process isolation.
