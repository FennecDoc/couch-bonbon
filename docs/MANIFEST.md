# `manifest.toml` — package manifest reference

Every game package has a `manifest.toml` at its root. The launcher reads it to list the
game; the runtime (`couch_core`) reads it to find the game's assets and save folder.
Parsed and validated by `couch_contract::Manifest` (contract version **0.1**, D-005, D-013).
Unknown keys are rejected, so typos are caught.

## Package layout

```
bonbon_rover/
├── manifest.toml
├── bin/
│   ├── bonbon_rover.exe      (Windows)
│   └── bonbon_rover          (Linux)
├── assets/                   loaded by the game; the runtime points Bevy's asset root here
└── metadata/
    ├── hero.png              launcher banner, 16:9 (1920×1080 recommended)
    └── icon.png              square (512×512 recommended)
```

A package is read-only to the game: saves and logs go to the platform save folder (D-012),
never into the package.

## Example

```toml
[package]
id = "org.couchbonbon.bonbon_rover"
version = "0.1.0"
name = "Bonbon Rover"
synopsis = "Drive a chunky little rover around the arena and scoop up glowing bonbons."
runtime_version_req = "^0.1"

[entrypoint]
windows = "bin/bonbon_rover.exe"
linux = "bin/bonbon_rover"

[media]
hero = "metadata/hero.png"
icon = "metadata/icon.png"

[capabilities]
players = { min = 1, max = 2 }
supported_controllers = ["DualSense", "SwitchPro", "GenericGamepad"]
save_namespace = "bonbon_rover"
target_fps = 60
```

## Fields

### `[package]` (required)
| Key | Type | Rules |
|---|---|---|
| `id` | string | Reverse-DNS, lowercase: at least two dot-separated parts of `a-z 0-9 _ -`; max 128 chars. Unique per game. |
| `version` | semver | The game's version, e.g. `"1.0.4"`. `cargo xtask package` checks it equals the crate version. |
| `name` | string | Display name; not empty. |
| `synopsis` | string | Optional one or two sentences for the launcher's hero banner. |
| `runtime_version_req` | semver requirement | Contract versions this game works with, e.g. `"^0.1"`. The launcher refuses incompatible packages (Phase 4). |

### `[entrypoint]` (required, at least one key)
| Key | Type | Rules |
|---|---|---|
| `windows` | relative path | Executable for Windows. |
| `linux` | relative path | Executable for Linux. |

### `[media]` (optional)
| Key | Type | Rules |
|---|---|---|
| `hero` | relative path | 16:9 banner image (PNG). |
| `icon` | relative path | Square icon (PNG). |

### `[capabilities]` (required)
| Key | Type | Rules |
|---|---|---|
| `players` | `{ min, max }` | `1 ≤ min ≤ max ≤ 8`. With `max > 1` the shared join screen is used (D-009). |
| `supported_controllers` | list of strings | Informational badges: `"DualSense"`, `"SwitchPro"`, `"GenericGamepad"`. |
| `save_namespace` | string | Save folder name: `a-z 0-9 _ -`, max 64 chars. Overrides the name compiled into the game. |
| `target_fps` | integer | Optional badge ("60 FPS"). |
| `custom_player_assignment` | bool | Default `false`. `true`: the game assigns controllers itself instead of using the join screen. |

**Relative paths** must stay inside the package: no absolute paths, drive letters, UNC
paths, `..` or `.` components. `/` and `\` are both accepted as separators.

## How the runtime uses it
1. When started by the launcher, `COUCH_LAUNCH.package_dir` names the package.
   Otherwise the runtime looks for `manifest.toml` next to the executable and one folder up.
2. The manifest is validated and checked against the contract version; problems are
   logged and shown in the diagnostics overlay, not fatal.
3. Bevy's asset root becomes `<package>/assets` (absolute), so the game never depends on
   the working directory or the build tree.
4. Saves go to `saves/<save_namespace>/` in the platform data folder.
5. `<game> --self-check` verifies all of this without opening a window.
