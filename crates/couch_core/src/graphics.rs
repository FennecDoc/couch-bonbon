//! Graphics quality tiers (Phase 7, D-034): detection, and applying the tier to every
//! game's cameras, lights and bloom without game code.
//!
//! | Setting                   | Low | Medium           | High              |
//! |---------------------------|-----|------------------|-------------------|
//! | MSAA (game cameras)       | Off | Off              | 4x                |
//! | Directional-light shadows | Off | 1 cascade, 1024² | 2 cascades, 2048² |
//! | Bloom                     | Off | On               | On                |
//!
//! Every tier is lighter than Bevy's defaults (4x MSAA, 4 cascades at 2048² out to
//! 150 m): shadows reach only as far as [`ShadowReach`] (default 80 m).
//!
//! Each app detects its own tier from **its own** GPU adapter and monitor, because the
//! launcher (power-saving GPU) and a game (high-performance GPU) can run on different
//! chips. The tier is applied when it changes and when a camera or light appears, so a
//! game that changes these afterwards on purpose keeps its change.

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
    render::renderer::RenderAdapterInfo,
};
use couch_contract::{QualityPref, QualityTier};

use crate::display::DisplayInfo;
use crate::settings::Comfort;

/// Kind of graphics adapter, as wgpu reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuKind {
    Integrated,
    Discrete,
    Virtual,
    Cpu,
    Unknown,
}

const VENDOR_INTEL: u32 = 0x8086;
const VENDOR_NVIDIA: u32 = 0x10DE;

impl GpuKind {
    /// From wgpu's `DeviceType` name and the PCI vendor id. DX12 can report `Other`: Intel
    /// then counts as integrated and NVIDIA as discrete; anything else stays unknown.
    pub fn from_report(device_type: &str, vendor: u32) -> Self {
        match device_type {
            "IntegratedGpu" => GpuKind::Integrated,
            "DiscreteGpu" => GpuKind::Discrete,
            "VirtualGpu" => GpuKind::Virtual,
            "Cpu" => GpuKind::Cpu,
            _ if vendor == VENDOR_INTEL => GpuKind::Integrated,
            _ if vendor == VENDOR_NVIDIA => GpuKind::Discrete,
            _ => GpuKind::Unknown,
        }
    }
}

/// The detection rule (provisional until calibrated with the owner's laptop log):
/// - Low: a CPU or virtual adapter, or an integrated chip above 1080p;
/// - Medium: an integrated chip at 1080p or below, or an unknown kind;
/// - High: a discrete graphics card.
///
/// Returns the tier and a short reason for the log.
pub fn detect_tier(kind: GpuKind, screen_height: u32) -> (QualityTier, &'static str) {
    let above_1080p = screen_height > 1080;
    match kind {
        GpuKind::Cpu => (QualityTier::Low, "software renderer"),
        GpuKind::Virtual => (QualityTier::Low, "virtual GPU"),
        GpuKind::Integrated if above_1080p => (QualityTier::Low, "built-in GPU above 1080p"),
        GpuKind::Integrated => (QualityTier::Medium, "built-in GPU at 1080p or below"),
        GpuKind::Unknown => (QualityTier::Medium, "unknown GPU type"),
        GpuKind::Discrete => (QualityTier::High, "graphics card"),
    }
}

/// Hardware fingerprint: what the tier depends on. A new TV or docking changes it.
pub fn fingerprint(vendor: u32, device: u32, backend: &str, screen: UVec2, refresh_hz: Option<f32>) -> String {
    format!(
        "{vendor:04x}:{device:04x}:{backend}:{}x{}@{}",
        screen.x,
        screen.y,
        refresh_hz.map_or(0, |r| r.round() as u32)
    )
}

/// What this app detected, and the tier in effect.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct GraphicsTier {
    /// The tier applied now (the player's choice, else step-down, else detection).
    pub tier: QualityTier,
    /// What detection chose, once the GPU and monitor are known.
    pub detected: Option<QualityTier>,
    pub kind: Option<GpuKind>,
    pub fingerprint: String,
    /// GPU name and screen size, for the settings menu ("Intel Iris Xe, 3840×2160").
    pub summary: String,
    pub reason: &'static str,
}

impl Default for GraphicsTier {
    fn default() -> Self {
        Self {
            tier: QualityTier::Medium,
            detected: None,
            kind: None,
            fingerprint: String::new(),
            summary: String::new(),
            reason: "not detected yet",
        }
    }
}

/// How far (m) directional-light shadows reach. Insert a smaller value when the camera
/// never sees further (a fixed top-down arena); the default suits most scenes.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct ShadowReach(pub f32);

impl Default for ShadowReach {
    fn default() -> Self {
        Self(80.0)
    }
}

/// Keeps this camera's own `Msaa` (the launcher's flat UI camera uses `Msaa::Off`).
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct KeepMsaa;

/// A light's shadow setting as the game made it (tiers can only switch shadows off).
#[derive(Component, Debug, Clone, Copy)]
struct AuthoredShadows(bool);

pub struct TierSettings {
    pub msaa: Msaa,
    pub shadows: bool,
    pub cascades: usize,
    pub shadow_map: usize,
    pub bloom: bool,
}

pub fn tier_settings(tier: QualityTier) -> TierSettings {
    match tier {
        QualityTier::Low => {
            TierSettings { msaa: Msaa::Off, shadows: false, cascades: 1, shadow_map: 1024, bloom: false }
        }
        QualityTier::Medium => {
            TierSettings { msaa: Msaa::Off, shadows: true, cascades: 1, shadow_map: 1024, bloom: true }
        }
        QualityTier::High => {
            TierSettings { msaa: Msaa::Sample4, shadows: true, cascades: 2, shadow_map: 2048, bloom: true }
        }
    }
}

pub(crate) struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GraphicsTier>()
            .init_resource::<ShadowReach>()
            .add_systems(PostUpdate, (detect, choose_tier, apply_tier).chain());
    }
}

/// Detect once the renderer is up and whenever the monitor changes.
fn detect(adapter: Option<Res<RenderAdapterInfo>>, display: Res<DisplayInfo>, mut state: ResMut<GraphicsTier>) {
    let Some(adapter) = adapter else { return };
    if !(display.is_changed() || adapter.is_added()) || display.monitor_size == UVec2::ZERO {
        return;
    }
    let screen = display.monitor_size;
    let backend = format!("{:?}", adapter.backend);
    let fp = fingerprint(adapter.vendor, adapter.device, &backend, screen, display.refresh_hz);
    if fp == state.fingerprint {
        return;
    }
    let refresh = display.refresh_hz.map_or("? Hz".into(), |r| format!("{r:.0} Hz"));
    let kind = GpuKind::from_report(&format!("{:?}", adapter.device_type), adapter.vendor);
    let (tier, reason) = detect_tier(kind, screen.y);
    info!(
        "graphics: {:?} ({:?}, vendor {:04x}, device {:04x}, {backend}, driver {:?}) on {}x{} @ {} → {} ({reason})",
        adapter.name,
        adapter.device_type,
        adapter.vendor,
        adapter.device,
        adapter.driver,
        screen.x,
        screen.y,
        refresh,
        tier.label(),
    );
    state.detected = Some(tier);
    state.kind = Some(kind);
    state.fingerprint = fp;
    state.summary = format!("{}, {}×{}", adapter.name, screen.x, screen.y);
    state.reason = reason;
}

/// The tier in effect: the player's choice, else the step-down for this hardware, else
/// detection (Medium until detection has run).
fn choose_tier(comfort: Res<Comfort>, mut state: ResMut<GraphicsTier>) {
    if !(comfort.is_changed() || state.is_changed()) {
        return;
    }
    let g = &comfort.settings.graphics;
    let tier = match (g.quality, state.detected) {
        (QualityPref::Fixed(t), _) => t,
        (QualityPref::Auto, Some(d)) => g.effective_tier(&state.fingerprint, d),
        (QualityPref::Auto, None) => QualityTier::Medium,
    };
    if state.tier != tier {
        info!(
            "graphics quality: {} ({})",
            tier.label(),
            if g.quality == QualityPref::Auto { "auto" } else { "chosen" }
        );
        state.tier = tier;
    }
}

#[allow(clippy::type_complexity)]
fn apply_tier(
    mut commands: Commands,
    state: Res<GraphicsTier>,
    reach: Res<ShadowReach>,
    shadow_map: Option<ResMut<DirectionalLightShadowMap>>,
    mut cameras: Query<(Ref<Camera>, &mut Msaa), Without<KeepMsaa>>,
    mut lights: Query<(Entity, &mut DirectionalLight, Option<&AuthoredShadows>)>,
    mut applied: Local<Option<(QualityTier, f32)>>,
) {
    let key = (state.tier, reach.0);
    let all = *applied != Some(key);
    *applied = Some(key);
    let t = tier_settings(state.tier);
    if let Some(mut map) = shadow_map
        && all
        && map.size != t.shadow_map
    {
        map.size = t.shadow_map;
    }
    for (camera, mut msaa) in &mut cameras {
        if (all || camera.is_added()) && *msaa != t.msaa {
            *msaa = t.msaa;
        }
    }
    for (entity, mut light, authored) in &mut lights {
        if !(all || light.is_added()) {
            continue;
        }
        let authored = match authored {
            Some(a) => a.0,
            None => {
                commands.entity(entity).insert(AuthoredShadows(light.shadow_maps_enabled));
                light.shadow_maps_enabled
            }
        };
        let on = authored && t.shadows;
        if light.shadow_maps_enabled != on {
            light.shadow_maps_enabled = on;
        }
        commands.entity(entity).insert(
            CascadeShadowConfigBuilder {
                num_cascades: t.cascades,
                maximum_distance: reach.0.max(1.0),
                first_cascade_far_bound: (reach.0 * 0.25).max(1.0),
                ..default()
            }
            .build(),
        );
    }
}

/// Bloom allowed by the tier (0 on Low): folded into the glow limit.
pub fn bloom_factor(tier: QualityTier) -> f32 {
    if tier_settings(tier).bloom { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_table() {
        use GpuKind::*;
        use QualityTier::*;
        let t = |k, h| detect_tier(k, h).0;
        assert_eq!(t(Cpu, 1080), Low);
        assert_eq!(t(Virtual, 720), Low);
        assert_eq!(t(Integrated, 2160), Low);
        assert_eq!(t(Integrated, 1440), Low);
        assert_eq!(t(Integrated, 1080), Medium);
        assert_eq!(t(Integrated, 720), Medium);
        assert_eq!(t(Unknown, 2160), Medium);
        assert_eq!(t(Discrete, 2160), High);
        assert_eq!(t(Discrete, 1080), High);
    }

    #[test]
    fn device_type_with_vendor_fallback() {
        assert_eq!(GpuKind::from_report("IntegratedGpu", 0x10DE), GpuKind::Integrated);
        assert_eq!(GpuKind::from_report("DiscreteGpu", 0x8086), GpuKind::Discrete);
        assert_eq!(GpuKind::from_report("Cpu", 0), GpuKind::Cpu);
        assert_eq!(GpuKind::from_report("Other", 0x8086), GpuKind::Integrated);
        assert_eq!(GpuKind::from_report("Other", 0x10DE), GpuKind::Discrete);
        assert_eq!(GpuKind::from_report("Other", 0x1002), GpuKind::Unknown);
    }

    #[test]
    fn fingerprint_changes_with_the_screen() {
        let a = fingerprint(0x8086, 0x9a49, "Dx12", UVec2::new(3840, 2160), Some(60.0));
        let b = fingerprint(0x8086, 0x9a49, "Dx12", UVec2::new(1920, 1080), Some(60.0));
        let c = fingerprint(0x8086, 0x9a49, "Dx12", UVec2::new(3840, 2160), Some(59.94));
        assert_ne!(a, b);
        assert_eq!(a, c, "59.94 and 60 Hz are the same screen");
        assert_eq!(a, "8086:9a49:Dx12:3840x2160@60");
    }

    fn app(quality: QualityPref) -> App {
        let mut app = App::new();
        let mut settings = couch_contract::ComfortSettings::default();
        settings.graphics.quality = quality;
        app.add_plugins(MinimalPlugins)
            .init_resource::<DisplayInfo>()
            .init_resource::<DirectionalLightShadowMap>()
            .insert_resource(Comfort { settings })
            .add_plugins(GraphicsPlugin);
        app
    }

    fn set_quality(app: &mut App, q: QualityPref) {
        app.world_mut().resource_mut::<Comfort>().settings.graphics.quality = q;
        app.update();
    }

    #[test]
    fn tiers_reach_cameras_lights_and_the_shadow_map() {
        let mut app = app(QualityPref::Fixed(QualityTier::High));
        let cam = app.world_mut().spawn((Camera3d::default(), Msaa::Sample8)).id();
        let ui = app.world_mut().spawn((Camera2d, Msaa::Off, KeepMsaa)).id();
        let light = app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: true, ..default() }).id();
        let unlit = app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: false, ..default() }).id();
        app.update();
        let w = app.world();
        assert_eq!(*w.get::<Msaa>(cam).unwrap(), Msaa::Sample4);
        assert_eq!(*w.get::<Msaa>(ui).unwrap(), Msaa::Off, "KeepMsaa cameras keep theirs");
        assert!(w.get::<DirectionalLight>(light).unwrap().shadow_maps_enabled);
        assert_eq!(w.get::<bevy::light::CascadeShadowConfig>(light).unwrap().bounds.len(), 2);
        assert_eq!(w.resource::<DirectionalLightShadowMap>().size, 2048);

        set_quality(&mut app, QualityPref::Fixed(QualityTier::Low));
        let w = app.world();
        assert_eq!(*w.get::<Msaa>(cam).unwrap(), Msaa::Off);
        assert!(!w.get::<DirectionalLight>(light).unwrap().shadow_maps_enabled);
        assert_eq!(w.resource::<DirectionalLightShadowMap>().size, 1024);

        set_quality(&mut app, QualityPref::Fixed(QualityTier::Medium));
        let w = app.world();
        assert!(w.get::<DirectionalLight>(light).unwrap().shadow_maps_enabled, "shadows come back");
        assert!(!w.get::<DirectionalLight>(unlit).unwrap().shadow_maps_enabled, "a light without shadows never gets them");
        assert_eq!(w.get::<bevy::light::CascadeShadowConfig>(light).unwrap().bounds.len(), 1);
    }

    #[test]
    fn a_games_own_later_change_is_kept() {
        let mut app = app(QualityPref::Fixed(QualityTier::Medium));
        let cam = app.world_mut().spawn((Camera3d::default(), Msaa::default())).id();
        app.update();
        assert_eq!(*app.world().get::<Msaa>(cam).unwrap(), Msaa::Off);
        *app.world_mut().get_mut::<Msaa>(cam).unwrap() = Msaa::Sample2;
        app.update();
        app.update();
        assert_eq!(*app.world().get::<Msaa>(cam).unwrap(), Msaa::Sample2);
    }

    #[test]
    fn auto_is_medium_until_detected() {
        let mut app = app(QualityPref::Auto);
        app.update();
        assert_eq!(app.world().resource::<GraphicsTier>().tier, QualityTier::Medium);
        // Detection result plus a remembered step-down for this hardware.
        {
            let mut t = app.world_mut().resource_mut::<GraphicsTier>();
            t.detected = Some(QualityTier::High);
            t.fingerprint = "fp".into();
        }
        app.update();
        assert_eq!(app.world().resource::<GraphicsTier>().tier, QualityTier::High);
        app.world_mut().resource_mut::<Comfort>().settings.graphics.record_step_down("fp", QualityTier::Medium);
        app.update();
        assert_eq!(app.world().resource::<GraphicsTier>().tier, QualityTier::Medium);
    }

    #[test]
    fn every_tier_is_lighter_than_bevys_defaults() {
        for tier in QualityTier::ALL {
            let t = tier_settings(tier);
            assert!(t.cascades < 4 && t.shadow_map <= 2048, "{tier:?}");
        }
        assert_eq!(bloom_factor(QualityTier::Low), 0.0);
        assert_eq!(bloom_factor(QualityTier::Medium), 1.0);
    }
}
