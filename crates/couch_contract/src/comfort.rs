//! Persistent, platform-wide visual comfort and input settings (`comfort.toml`).
//!
//! Shared by the launcher and every game. Values are always clamped to safe ranges
//! after loading, so a hand-edited or corrupt file can never produce an unusable screen.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::ContractError;
use crate::graphics::GraphicsSettings;

/// Current on-disk schema version of `comfort.toml`.
pub const COMFORT_SCHEMA: u32 = 1;

/// Inclusive ranges for every tunable value.
pub mod limits {
    pub const UI_SCALE: (f32, f32) = (1.0, 1.75);
    pub const GAMMA: (f32, f32) = (0.7, 1.5);
    pub const BRIGHTNESS_CAP: (f32, f32) = (0.3, 1.0);
    pub const NIGHT_DIM: (f32, f32) = (0.0, 0.6);
    pub const BLUE_LIGHT: (f32, f32) = (0.0, 1.0);
    pub const BLOOM_CEILING: (f32, f32) = (0.0, 1.0);
    pub const INNER_DEADZONE: (f32, f32) = (0.0, 0.5);
    pub const OUTER_DEADZONE: (f32, f32) = (0.5, 1.0);
    pub const VOLUME: (f32, f32) = (0.0, 1.0);
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ComfortSettings {
    pub schema: u32,
    /// Multiplier on top of the automatic 1080p-relative UI scale.
    pub ui_scale: f32,
    /// Display gamma. 1.0 is neutral; >1.0 brightens mid-tones.
    pub gamma: f32,
    /// Hard ceiling on output brightness (1.0 = no cap).
    pub brightness_cap: f32,
    /// Additional uniform dimming for late-night sessions (0 = off).
    pub night_dim: f32,
    /// Blue-light reduction strength (0 = off, 1 = strongest warm shift).
    pub blue_light: f32,
    /// Master volume for the game and launcher (0 = mute). Added in Phase 2 (D-017).
    pub volume: f32,
    pub flags: ComfortFlags,
    pub input: InputSettings,
    pub display: DisplaySettings,
    /// Graphics quality and frame cap (contract 0.1.3, D-034).
    pub graphics: GraphicsSettings,
}

/// Cooperative accessibility flags: games are expected to honour these (D-007).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ComfortFlags {
    pub reduce_camera_shake: bool,
    pub suppress_flashes: bool,
    /// Maximum bloom intensity games should use (0..=1).
    pub bloom_ceiling: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct InputSettings {
    pub inner_deadzone: f32,
    pub outer_deadzone: f32,
    pub response_curve: ResponseCurve,
    /// Button-prompt style. `Auto` follows the last-used controller.
    pub glyph_style: GlyphStyle,
    /// Let the player close a game that stopped responding by holding Select + Pause for
    /// 3 seconds (D-028). `false` switches the game's extra controller reader off entirely.
    pub lifeline: bool,
    /// Keyboard as a backup to the controller (arrows/WASD, Enter/Space, Backspace, Esc),
    /// in the launcher and games (contract 0.1.2, D-031). `false` ignores the keyboard.
    pub keyboard: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResponseCurve {
    #[default]
    Linear,
    Exponential,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlyphStyle {
    #[default]
    Auto,
    PlayStation,
    Nintendo,
    Generic,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DisplaySettings {
    /// Preferred monitor name. `None` = primary monitor (D-006).
    pub monitor: Option<String>,
    pub present_mode: PresentModePref,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PresentModePref {
    /// Strict V-Sync.
    #[default]
    Fifo,
    /// Low-latency V-Sync without tearing, where supported.
    Mailbox,
}

impl Default for ComfortSettings {
    fn default() -> Self {
        Self {
            schema: COMFORT_SCHEMA,
            ui_scale: 1.0,
            gamma: 1.0,
            brightness_cap: 1.0,
            night_dim: 0.0,
            blue_light: 0.0,
            volume: 0.8,
            flags: ComfortFlags::default(),
            input: InputSettings::default(),
            display: DisplaySettings::default(),
            graphics: GraphicsSettings::default(),
        }
    }
}

impl Default for ComfortFlags {
    fn default() -> Self {
        Self { reduce_camera_shake: false, suppress_flashes: false, bloom_ceiling: 1.0 }
    }
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            inner_deadzone: 0.12,
            outer_deadzone: 0.95,
            response_curve: ResponseCurve::Linear,
            glyph_style: GlyphStyle::Auto,
            lifeline: true,
            keyboard: true,
        }
    }
}

fn clamp(v: f32, (lo, hi): (f32, f32), fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

/// Result of [`ComfortSettings::load`].
#[derive(Debug, Clone)]
pub struct LoadOutcome {
    pub settings: ComfortSettings,
    /// Set when the file was unreadable/corrupt and defaults were used instead.
    pub warning: Option<String>,
}

impl ComfortSettings {
    /// Force every value into its safe range. Non-finite values fall back to defaults.
    pub fn clamped(mut self) -> Self {
        use limits::*;
        let d = Self::default();
        self.ui_scale = clamp(self.ui_scale, UI_SCALE, d.ui_scale);
        self.gamma = clamp(self.gamma, GAMMA, d.gamma);
        self.brightness_cap = clamp(self.brightness_cap, BRIGHTNESS_CAP, d.brightness_cap);
        self.night_dim = clamp(self.night_dim, NIGHT_DIM, d.night_dim);
        self.blue_light = clamp(self.blue_light, BLUE_LIGHT, d.blue_light);
        self.volume = clamp(self.volume, VOLUME, d.volume);
        self.flags.bloom_ceiling = clamp(self.flags.bloom_ceiling, BLOOM_CEILING, d.flags.bloom_ceiling);
        self.input.inner_deadzone = clamp(self.input.inner_deadzone, INNER_DEADZONE, d.input.inner_deadzone);
        self.input.outer_deadzone = clamp(self.input.outer_deadzone, OUTER_DEADZONE, d.input.outer_deadzone);
        if self.input.outer_deadzone <= self.input.inner_deadzone + 0.05 {
            self.input.inner_deadzone = d.input.inner_deadzone;
            self.input.outer_deadzone = d.input.outer_deadzone;
        }
        self.schema = COMFORT_SCHEMA;
        self
    }

    pub fn from_toml_str(s: &str) -> Result<Self, toml::de::Error> {
        toml::from_str::<Self>(s).map(Self::clamped)
    }

    pub fn to_toml_string(&self) -> String {
        toml::to_string_pretty(self).expect("ComfortSettings always serialises")
    }

    /// Load settings, never failing: a missing file yields defaults; a corrupt file is
    /// moved aside to `<name>.corrupt` and defaults are returned with a warning.
    pub fn load(path: &Path) -> LoadOutcome {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return LoadOutcome { settings: Self::default(), warning: None };
            }
            Err(e) => {
                return LoadOutcome {
                    settings: Self::default(),
                    warning: Some(format!("could not read {}: {e}; using defaults", path.display())),
                };
            }
        };
        match Self::from_toml_str(&text) {
            Ok(settings) => LoadOutcome { settings, warning: None },
            Err(e) => {
                let backup = corrupt_backup_path(path);
                let moved = fs::rename(path, &backup).is_ok();
                LoadOutcome {
                    settings: Self::default(),
                    warning: Some(format!(
                        "{} is invalid ({}); using defaults{}",
                        path.display(),
                        e.message(),
                        if moved { format!(", old file kept as {}", backup.display()) } else { String::new() }
                    )),
                }
            }
        }
    }

    /// Atomically write settings (temp file + rename), creating parent directories.
    ///
    /// Keys in the existing file that this version doesn't know (written by a newer
    /// launcher or game) are kept, so older binaries don't erase newer settings.
    pub fn save(&self, path: &Path) -> Result<(), ContractError> {
        let ours: toml::Table =
            toml::Table::try_from(self.clone().clamped()).expect("ComfortSettings always serialises");
        let merged = match fs::read_to_string(path).ok().and_then(|t| t.parse::<toml::Table>().ok()) {
            Some(mut existing) => {
                merge_tables(&mut existing, ours);
                existing
            }
            None => ours,
        };
        let text = toml::to_string_pretty(&merged).expect("a TOML table always serialises");
        atomic_write(path, text.as_bytes())
    }
}

/// Overlay `new` onto `base`: values from `new` win, keys only in `base` are kept.
fn merge_tables(base: &mut toml::Table, new: toml::Table) {
    for (k, v) in new {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(n)) => merge_tables(b, n),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".corrupt");
    path.with_file_name(name)
}

/// Write `bytes` to `path` via a temporary file and rename, so readers never see a
/// half-written file. Creates the parent directory.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), ContractError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ContractError::io(parent, e))?;
    }
    let mut tmp_name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| ContractError::io(&tmp, e))?;
        f.write_all(bytes).map_err(|e| ContractError::io(&tmp, e))?;
        f.sync_all().map_err(|e| ContractError::io(&tmp, e))?;
    }
    // `rename` replaces an existing destination on both Windows and Unix.
    fs::rename(&tmp, path).map_err(|e| ContractError::io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip() {
        let s = ComfortSettings::default();
        let back = ComfortSettings::from_toml_str(&s.to_toml_string()).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn unknown_keys_are_tolerated() {
        // A newer runtime may add fields; older binaries must not treat the file as corrupt.
        let s = ComfortSettings::from_toml_str(
            "gamma = 1.1\nfuture_knob = 3\n[flags]\nfuture_flag = true\n[future_section]\nx = 1\n",
        )
        .unwrap();
        assert_eq!(s.gamma, 1.1);
    }

    #[test]
    fn files_without_volume_get_the_default() {
        let s = ComfortSettings::from_toml_str("gamma = 1.0\n").unwrap();
        assert_eq!(s.volume, 0.8);
        let loud = ComfortSettings::from_toml_str("volume = 7.0\n").unwrap();
        assert_eq!(loud.volume, 1.0);
    }

    #[test]
    fn partial_file_fills_defaults() {
        let s = ComfortSettings::from_toml_str("gamma = 1.2\n[input]\nglyph_style = \"nintendo\"\n").unwrap();
        assert_eq!(s.gamma, 1.2);
        assert_eq!(s.ui_scale, 1.0);
        assert_eq!(s.input.glyph_style, GlyphStyle::Nintendo);
        assert_eq!(s.input.inner_deadzone, InputSettings::default().inner_deadzone);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let s = ComfortSettings::from_toml_str("ui_scale = 9.0\ngamma = 0.1\nbrightness_cap = 0.0\nnight_dim = -1\n")
            .unwrap();
        assert_eq!(s.ui_scale, 1.75);
        assert_eq!(s.gamma, 0.7);
        assert_eq!(s.brightness_cap, 0.3);
        assert_eq!(s.night_dim, 0.0);
    }

    #[test]
    fn inverted_deadzones_reset() {
        let s = ComfortSettings::from_toml_str("[input]\ninner_deadzone = 0.5\nouter_deadzone = 0.5\n").unwrap();
        assert_eq!(s.input, InputSettings::default());
    }

    #[test]
    fn non_finite_falls_back() {
        let s = ComfortSettings { gamma: f32::NAN, ..Default::default() }.clamped();
        assert_eq!(s.gamma, 1.0);
    }

    #[test]
    fn load_missing_is_default_without_warning() {
        let dir = tempfile::tempdir().unwrap();
        let out = ComfortSettings::load(&dir.path().join("comfort.toml"));
        assert_eq!(out.settings, ComfortSettings::default());
        assert!(out.warning.is_none());
    }

    #[test]
    fn load_corrupt_moves_file_aside() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("comfort.toml");
        fs::write(&p, "gamma = [not valid").unwrap();
        let out = ComfortSettings::load(&p);
        assert_eq!(out.settings, ComfortSettings::default());
        assert!(out.warning.is_some());
        assert!(dir.path().join("comfort.toml.corrupt").exists());
        assert!(!p.exists());
    }

    #[test]
    fn save_then_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested/comfort.toml");
        let s = ComfortSettings { blue_light: 0.5, ..Default::default() };
        s.save(&p).unwrap();
        s.save(&p).unwrap(); // overwrite works
        assert_eq!(ComfortSettings::load(&p).settings, s);
    }

    #[test]
    fn save_keeps_keys_from_newer_versions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("comfort.toml");
        std::fs::write(&path, "future_top = 7\nui_scale = 1.2\n[flags]\nfuture_flag = true\n").unwrap();
        let mut s = ComfortSettings::load(&path).settings;
        assert!((s.ui_scale - 1.2).abs() < 1e-6);
        s.ui_scale = 1.5;
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["future_top"].as_integer(), Some(7));
        assert_eq!(t["flags"]["future_flag"].as_bool(), Some(true));
        assert!((ComfortSettings::load(&path).settings.ui_scale - 1.5).abs() < 1e-6);
    }

    #[test]
    fn forgetting_a_step_down_survives_the_save_merge() {
        // Tables merge key by key on save; per-hardware memory is an array, so a removed
        // entry stays removed ("Detect again").
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("comfort.toml");
        let mut s = ComfortSettings::default();
        s.graphics.record_step_down("a", crate::QualityTier::Low);
        s.graphics.record_step_down("b", crate::QualityTier::Medium);
        s.save(&path).unwrap();
        let mut s = ComfortSettings::load(&path).settings;
        s.graphics.forget_step_down("a");
        s.save(&path).unwrap();
        let back = ComfortSettings::load(&path).settings;
        assert_eq!(back.graphics.stepped_down_for("a"), None);
        assert_eq!(back.graphics.stepped_down_for("b"), Some(crate::QualityTier::Medium));
    }

    #[test]
    fn files_without_graphics_get_the_defaults() {
        let s = ComfortSettings::from_toml_str(
            "gamma = 1.1
[input]
keyboard = false
",
        )
        .unwrap();
        assert_eq!(s.graphics, crate::GraphicsSettings::default());
    }
}
