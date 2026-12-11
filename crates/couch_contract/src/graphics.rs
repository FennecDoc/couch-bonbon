//! Graphics quality and frame-cap settings (`[graphics]` in `comfort.toml`), added in
//! contract 0.1.3 (Phase 7, D-034).
//!
//! Every value deserialises leniently: a value this version doesn't know (written by a
//! newer launcher or game) falls back to `auto` instead of making the whole file invalid.
//! Per-hardware memory is stored as arrays, because `ComfortSettings::save` merges
//! tables key by key but replaces arrays whole, so an entry can be removed.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How many hardware entries to remember (oldest dropped first).
pub const MAX_REMEMBERED: usize = 16;

/// A graphics quality tier. Ordered from lightest to heaviest.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityTier {
    Low,
    #[default]
    Medium,
    High,
}

impl QualityTier {
    pub const ALL: [QualityTier; 3] = [QualityTier::Low, QualityTier::Medium, QualityTier::High];

    pub fn label(self) -> &'static str {
        match self {
            QualityTier::Low => "Low",
            QualityTier::Medium => "Medium",
            QualityTier::High => "High",
        }
    }

    /// One tier lighter, or `None` at Low.
    pub fn lower(self) -> Option<QualityTier> {
        match self {
            QualityTier::Low => None,
            QualityTier::Medium => Some(QualityTier::Low),
            QualityTier::High => Some(QualityTier::Medium),
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "low" => Some(QualityTier::Low),
            "medium" => Some(QualityTier::Medium),
            "high" => Some(QualityTier::High),
            _ => None,
        }
    }
}

/// The player's quality choice. `Auto` follows detection (and the automatic step-down).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum QualityPref {
    #[default]
    Auto,
    Fixed(QualityTier),
}

impl Serialize for QualityPref {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            QualityPref::Auto => s.serialize_str("auto"),
            QualityPref::Fixed(t) => t.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for QualityPref {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        Ok(v.as_str().and_then(QualityTier::parse).map(QualityPref::Fixed).unwrap_or(QualityPref::Auto))
    }
}

/// Frame-rate limit. `Auto` picks an even divisor of the refresh rate near 60 (see
/// [`FrameCap::effective_fps`]); `Off` renders at the display's refresh (or uncapped with
/// "Low latency" V-Sync).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FrameCap {
    #[default]
    Auto,
    Fps(u32),
    Off,
}

impl FrameCap {
    /// The choices offered in the settings menu, in order.
    pub const CHOICES: [FrameCap; 5] =
        [FrameCap::Auto, FrameCap::Fps(30), FrameCap::Fps(60), FrameCap::Fps(120), FrameCap::Off];

    /// Frames per second to cap at for a display refreshing at `refresh_hz`, or `None` for
    /// no cap. The cap always divides the refresh rate evenly so frames land on a steady
    /// rhythm: `Auto` = refresh ÷ the largest whole number that keeps it at 50 fps or more
    /// (60 → 60, 75 → 75, 120 → 60, 144 → 72, 165 → 55); a number rounds to the nearest
    /// even divisor. With an unknown refresh rate, `Auto` is 60 and a number is used as is.
    pub fn effective_fps(self, refresh_hz: Option<f32>) -> Option<f32> {
        let refresh = refresh_hz.filter(|r| r.is_finite() && *r >= 20.0);
        match (self, refresh) {
            (FrameCap::Off, _) => None,
            (FrameCap::Auto, None) => Some(60.0),
            (FrameCap::Fps(n), None) => Some(n as f32),
            (FrameCap::Auto, Some(r)) => {
                let n = (r / 50.0).floor().max(1.0);
                Some(r / n)
            }
            (FrameCap::Fps(want), Some(r)) => {
                let want = want.max(1) as f32;
                let n = (r / want).round().max(1.0);
                Some(r / n)
            }
        }
    }

    pub fn label(self) -> String {
        match self {
            FrameCap::Auto => "Auto".into(),
            FrameCap::Fps(n) => format!("{n} fps"),
            FrameCap::Off => "Off".into(),
        }
    }
}

impl Serialize for FrameCap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            FrameCap::Auto => s.serialize_str("auto"),
            FrameCap::Off => s.serialize_str("off"),
            FrameCap::Fps(n) => s.serialize_u32(*n),
        }
    }
}

impl<'de> Deserialize<'de> for FrameCap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        Ok(match v {
            toml::Value::String(s) if s == "off" => FrameCap::Off,
            toml::Value::Integer(n) if (10..=1000).contains(&n) => FrameCap::Fps(n as u32),
            _ => FrameCap::Auto,
        })
    }
}

/// What a game detected for one piece of hardware (written by games, shown by the
/// launcher, which runs on a different GPU on dual-GPU laptops).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Detected {
    /// Hardware fingerprint: GPU vendor + device + backend + monitor resolution and refresh.
    pub fingerprint: String,
    #[serde(deserialize_with = "lenient_tier")]
    pub tier: QualityTier,
    /// Short human description, e.g. "Intel(R) Iris(R) Xe Graphics, 3840×2160".
    pub summary: String,
}

/// A tier the automatic step-down settled on for one piece of hardware.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SteppedDown {
    pub fingerprint: String,
    #[serde(deserialize_with = "lenient_tier")]
    pub tier: QualityTier,
}

fn lenient_tier<'de, D: Deserializer<'de>>(d: D) -> Result<QualityTier, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str().and_then(QualityTier::parse).unwrap_or_default())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct GraphicsSettings {
    pub quality: QualityPref,
    pub frame_cap: FrameCap,
    /// Most recent first. Also tells a game whether this hardware is new (first-launch line).
    pub detected: Vec<Detected>,
    pub stepped_down: Vec<SteppedDown>,
}

impl GraphicsSettings {
    /// The tier to use: the player's choice, else the step-down for this hardware, else
    /// the detected tier.
    pub fn effective_tier(&self, fingerprint: &str, detected: QualityTier) -> QualityTier {
        match self.quality {
            QualityPref::Fixed(t) => t,
            QualityPref::Auto => self.stepped_down_for(fingerprint).map_or(detected, |s| s.min(detected)),
        }
    }

    pub fn stepped_down_for(&self, fingerprint: &str) -> Option<QualityTier> {
        self.stepped_down.iter().find(|s| s.fingerprint == fingerprint).map(|s| s.tier)
    }

    pub fn detected_for(&self, fingerprint: &str) -> Option<&Detected> {
        self.detected.iter().find(|d| d.fingerprint == fingerprint)
    }

    /// Record a detection (most recent first). Returns `true` if this hardware is new.
    pub fn record_detected(&mut self, d: Detected) -> bool {
        let before = self.detected.len();
        self.detected.retain(|e| e.fingerprint != d.fingerprint);
        let new = self.detected.len() == before;
        self.detected.insert(0, d);
        self.detected.truncate(MAX_REMEMBERED);
        new
    }

    pub fn record_step_down(&mut self, fingerprint: &str, tier: QualityTier) {
        self.stepped_down.retain(|s| s.fingerprint != fingerprint);
        self.stepped_down.insert(0, SteppedDown { fingerprint: fingerprint.to_string(), tier });
        self.stepped_down.truncate(MAX_REMEMBERED);
    }

    /// "Detect again": forget the step-down for this hardware.
    pub fn forget_step_down(&mut self, fingerprint: &str) {
        self.stepped_down.retain(|s| s.fingerprint != fingerprint);
    }
}

impl fmt::Display for QualityPref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QualityPref::Auto => f.write_str("Auto"),
            QualityPref::Fixed(t) => f.write_str(t.label()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize, Deserialize, Debug, PartialEq, Default)]
    #[serde(default)]
    struct Wrap {
        graphics: GraphicsSettings,
    }

    fn parse(s: &str) -> GraphicsSettings {
        toml::from_str::<Wrap>(s).unwrap().graphics
    }

    #[test]
    fn auto_cap_divides_the_refresh_rate() {
        let a = |hz: f32| FrameCap::Auto.effective_fps(Some(hz)).unwrap();
        assert_eq!(a(60.0), 60.0);
        assert_eq!(a(75.0), 75.0);
        assert_eq!(a(120.0), 60.0);
        assert_eq!(a(144.0), 72.0);
        assert_eq!(a(165.0), 55.0);
        assert_eq!(a(240.0), 60.0);
        assert!((a(59.94) - 59.94).abs() < 1e-3);
        assert_eq!(FrameCap::Auto.effective_fps(None), Some(60.0));
    }

    #[test]
    fn chosen_cap_rounds_to_an_even_divisor() {
        assert_eq!(FrameCap::Fps(60).effective_fps(Some(144.0)), Some(72.0));
        assert_eq!(FrameCap::Fps(30).effective_fps(Some(60.0)), Some(30.0));
        assert_eq!(FrameCap::Fps(120).effective_fps(Some(60.0)), Some(60.0));
        assert_eq!(FrameCap::Fps(30).effective_fps(Some(165.0)), Some(27.5));
        assert_eq!(FrameCap::Fps(45).effective_fps(None), Some(45.0));
        assert_eq!(FrameCap::Off.effective_fps(Some(144.0)), None);
    }

    #[test]
    fn values_round_trip() {
        let mut g = GraphicsSettings {
            quality: QualityPref::Fixed(QualityTier::High),
            frame_cap: FrameCap::Fps(120),
            ..Default::default()
        };
        g.record_detected(Detected { fingerprint: "a".into(), tier: QualityTier::Low, summary: "x".into() });
        g.record_step_down("a", QualityTier::Low);
        let w = Wrap { graphics: g };
        let back: Wrap = toml::from_str(&toml::to_string(&w).unwrap()).unwrap();
        assert_eq!(back, w);
        for cap in FrameCap::CHOICES {
            let w = Wrap { graphics: GraphicsSettings { frame_cap: cap, ..Default::default() } };
            assert_eq!(toml::from_str::<Wrap>(&toml::to_string(&w).unwrap()).unwrap(), w);
        }
    }

    #[test]
    fn unknown_values_fall_back_to_auto() {
        let g = parse("[graphics]\nquality = \"ultra\"\nframe_cap = \"vrr\"\n");
        assert_eq!(g.quality, QualityPref::Auto);
        assert_eq!(g.frame_cap, FrameCap::Auto);
        let g = parse(
            "[graphics]\nquality = 3\nframe_cap = 5\n[[graphics.stepped_down]]\nfingerprint = \"a\"\ntier = \"epic\"\n",
        );
        assert_eq!(g.quality, QualityPref::Auto);
        assert_eq!(g.frame_cap, FrameCap::Auto);
        assert_eq!(g.stepped_down[0].tier, QualityTier::Medium);
        assert_eq!(parse("").quality, QualityPref::Auto);
    }

    #[test]
    fn the_players_choice_beats_detection_and_step_down() {
        let mut g = GraphicsSettings::default();
        assert_eq!(g.effective_tier("fp", QualityTier::High), QualityTier::High);
        g.record_step_down("fp", QualityTier::Medium);
        assert_eq!(g.effective_tier("fp", QualityTier::High), QualityTier::Medium);
        // Step-down is per hardware.
        assert_eq!(g.effective_tier("other", QualityTier::High), QualityTier::High);
        // A step-down never raises a lower detection.
        assert_eq!(g.effective_tier("fp", QualityTier::Low), QualityTier::Low);
        g.quality = QualityPref::Fixed(QualityTier::High);
        assert_eq!(g.effective_tier("fp", QualityTier::Low), QualityTier::High);
        g.quality = QualityPref::Auto;
        g.forget_step_down("fp");
        assert_eq!(g.effective_tier("fp", QualityTier::High), QualityTier::High);
    }

    #[test]
    fn memory_is_most_recent_first_and_bounded() {
        let mut g = GraphicsSettings::default();
        for i in 0..20 {
            assert!(g.record_detected(Detected { fingerprint: format!("{i}"), ..Default::default() }));
        }
        assert_eq!(g.detected.len(), MAX_REMEMBERED);
        assert_eq!(g.detected[0].fingerprint, "19");
        assert!(!g.record_detected(Detected { fingerprint: "19".into(), ..Default::default() }));
        assert_eq!(g.detected.len(), MAX_REMEMBERED);
    }
}
