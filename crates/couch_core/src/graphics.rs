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
//! chips. Debug builds can pretend with `COUCH_FAKE_GPU=discrete|integrated`, and
//! `COUCH_FORCE_LATE=1` makes every frame count as late (to see the step-down). The tier is
//! applied when it changes and when a camera or light appears, so a
//! game that changes these afterwards on purpose keeps its change.

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
    render::renderer::RenderAdapterInfo,
};
use couch_contract::{Detected, QualityPref, QualityTier};

use crate::display::DisplayInfo;
use crate::menu::CouchPaused;
use crate::perf::FramePacing;
use crate::settings::Comfort;
use crate::ui::{text, theme};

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
/// - Low: a CPU or virtual adapter, or an integrated chip on more pixels than 1920×1200;
/// - Medium: an integrated chip on 1920×1200 pixels or fewer, or an unknown kind;
/// - High: a discrete graphics card.
///
/// Returns the tier and a short reason for the log.
pub fn detect_tier(kind: GpuKind, screen: UVec2) -> (QualityTier, &'static str) {
    // By pixel count, so a 1920×1200 laptop panel counts as "1080p" and 2560×1440 doesn't.
    let above_1080p = screen.x as u64 * screen.y as u64 > 1920 * 1200;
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

/// Inserted by the launcher: it runs on the power-saving GPU, so it neither records what it
/// detects (games do, for the launcher's settings row) nor steps quality down.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct LauncherGraphics;

/// Late frames (share of the last 10 s) that make a game on Auto step down one tier.
pub const STEP_DOWN_LATE_SHARE: f32 = 0.2;
/// Seconds after start or any tier change before a game is judged again (the pacing window
/// is 10 s, so a whole window at the new tier).
pub const SETTLE_SECS: f32 = 15.0;
/// How long a notice stays on screen.
const NOTICE_SECS: f32 = 6.0;

/// Show a short line at the top of the screen for a few seconds.
#[derive(Message, Clone, Debug)]
pub struct GraphicsNotice(pub String);

pub(crate) struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GraphicsTier>()
            .init_resource::<ShadowReach>()
            .init_resource::<StepDown>()
            .add_message::<GraphicsNotice>()
            .add_systems(PostUpdate, (detect, record_detection, step_down, choose_tier, apply_tier).chain())
            .add_systems(Update, show_notice);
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
    let mut kind = GpuKind::from_report(&format!("{:?}", adapter.device_type), adapter.vendor);
    // Development: pretend to be another kind of GPU (the virtual screen is a software renderer).
    if cfg!(debug_assertions) {
        match std::env::var("COUCH_FAKE_GPU").as_deref() {
            Ok("discrete") => kind = GpuKind::Discrete,
            Ok("integrated") => kind = GpuKind::Integrated,
            _ => {}
        }
    }
    let (tier, reason) = detect_tier(kind, screen);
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
fn choose_tier(comfort: Res<Comfort>, mut state: ResMut<GraphicsTier>, mut logged: Local<bool>) {
    if !(comfort.is_changed() || state.is_changed()) {
        return;
    }
    let g = &comfort.settings.graphics;
    let tier = match (g.quality, state.detected) {
        (QualityPref::Fixed(t), _) => t,
        (QualityPref::Auto, Some(d)) => g.effective_tier(&state.fingerprint, d),
        (QualityPref::Auto, None) => QualityTier::Medium,
    };
    // Log every change, and once after detection even if the tier stayed the same.
    if state.tier != tier || (state.detected.is_some() && !*logged) {
        *logged = state.detected.is_some();
        let lowered = state.detected.is_some_and(|d| tier < d);
        let why = match g.quality {
            QualityPref::Fixed(_) => "chosen in Settings",
            QualityPref::Auto if lowered => "auto, lowered earlier on this hardware",
            QualityPref::Auto => "auto",
        };
        info!("graphics quality: {} ({why})", tier.label());
        if state.tier != tier {
            state.tier = tier;
        }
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

/// Games record what they detected (most recent first) for the launcher's settings row,
/// and say once, the first time on this hardware, which tier Auto chose.
fn record_detection(
    launcher: Option<Res<LauncherGraphics>>,
    state: Res<GraphicsTier>,
    mut comfort: ResMut<Comfort>,
    mut notice: MessageWriter<GraphicsNotice>,
) {
    if launcher.is_some() || !state.is_changed() {
        return;
    }
    let Some(tier) = state.detected else { return };
    let entry = Detected { fingerprint: state.fingerprint.clone(), tier, summary: state.summary.clone() };
    if comfort.settings.graphics.detected.first() == Some(&entry) {
        return;
    }
    let new = comfort.settings.graphics.record_detected(entry);
    if new && comfort.settings.graphics.quality == QualityPref::Auto {
        let effective = comfort.settings.graphics.effective_tier(&state.fingerprint, tier);
        notice.write(GraphicsNotice(format!(
            "Graphics set to {} for this computer — change it in Settings",
            effective.label()
        )));
    }
}

#[derive(Resource, Default)]
struct StepDown {
    /// Real time from which the game may be judged (after start or a tier change).
    judge_from: f32,
    last_tier: Option<QualityTier>,
}

/// Whether a game should step down: enough frames in the window, and too many of them late.
pub fn should_step_down(late: usize, frames: usize) -> bool {
    // The 15 s settle already guarantees a full 10 s window; a slow game has few frames in
    // it (6 fps = 60 frames), which is exactly when it should step down.
    frames >= MIN_JUDGED_FRAMES && late as f32 > frames as f32 * STEP_DOWN_LATE_SHARE
}

/// Fewer frames than this in the window is too little to judge.
const MIN_JUDGED_FRAMES: usize = 30;

/// Automatic step-down (Phase 7): on Auto, a game that keeps missing frames drops one tier,
/// says so once, and remembers it for this hardware. Never in the launcher, on a software
/// renderer, at Low, while paused or unfocused, or within 15 s of a tier change.
#[allow(clippy::too_many_arguments)]
fn step_down(
    time: Res<Time<Real>>,
    launcher: Option<Res<LauncherGraphics>>,
    state: Res<GraphicsTier>,
    pacing: Option<Res<FramePacing>>,
    paused: Option<Res<CouchPaused>>,
    perf_paused: Option<Res<crate::perf::PerfPaused>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut comfort: ResMut<Comfort>,
    mut judge: ResMut<StepDown>,
    mut notice: MessageWriter<GraphicsNotice>,
) {
    let now = time.elapsed_secs();
    let force = cfg!(debug_assertions) && std::env::var("COUCH_FORCE_LATE").is_ok_and(|v| v == "1");
    let focused = windows.single().map_or(true, |w| w.focused);
    let held = paused.is_some_and(|p| p.0) || perf_paused.is_some_and(|p| p.0) || !focused;
    if held {
        // A fresh 10-second window once play resumes.
        judge.judge_from = judge.judge_from.max(now + 10.0);
        return;
    }
    if judge.last_tier != Some(state.tier) {
        judge.last_tier = Some(state.tier);
        judge.judge_from = now + SETTLE_SECS;
        return;
    }
    if launcher.is_some()
        || comfort.settings.graphics.quality != QualityPref::Auto
        || (state.kind == Some(GpuKind::Cpu) && !force)
        || state.detected.is_none()
        || now < judge.judge_from
    {
        return;
    }
    let Some(lower) = state.tier.lower() else { return };
    let Some(pacing) = pacing else { return };
    let (late, frames) = if force {
        let all = pacing.frames.max(1000);
        (all, all)
    } else {
        (pacing.late, pacing.frames)
    };
    if !should_step_down(late, frames) {
        return;
    }
    warn!(
        "graphics: {late} of {frames} frames late in the last 10 s at {}; lowering to {} for this hardware",
        state.tier.label(),
        lower.label()
    );
    comfort.settings.graphics.record_step_down(&state.fingerprint, lower);
    notice.write(GraphicsNotice(format!("Graphics lowered to {} to keep the game smooth", lower.label())));
    judge.judge_from = now + SETTLE_SECS;
}

#[derive(Component)]
struct NoticeNode {
    until: f32,
}

fn show_notice(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut notices: MessageReader<GraphicsNotice>,
    shown: Query<(Entity, &NoticeNode)>,
) {
    let now = time.elapsed_secs();
    if let Some(GraphicsNotice(line)) = notices.read().last() {
        info!("notice: {line}");
        for (e, _) in &shown {
            commands.entity(e).despawn();
        }
        commands
            .spawn((
                NoticeNode { until: now + NOTICE_SECS },
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(5),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                GlobalZIndex(80),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(28), px(14)),
                        border_radius: BorderRadius::all(px(14)),
                        ..default()
                    },
                    BackgroundColor(theme::BG_PANEL),
                ))
                .with_child(text(line.clone(), theme::FONT_BODY, theme::TEXT));
            });
        return;
    }
    for (e, n) in &shown {
        if now >= n.until {
            commands.entity(e).despawn();
        }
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
        let t = |k, w, h| detect_tier(k, UVec2::new(w, h)).0;
        assert_eq!(t(Cpu, 1920, 1080), Low);
        assert_eq!(t(Virtual, 1280, 720), Low);
        assert_eq!(t(Integrated, 3840, 2160), Low);
        assert_eq!(t(Integrated, 2560, 1440), Low);
        assert_eq!(t(Integrated, 2560, 1600), Low);
        assert_eq!(t(Integrated, 1920, 1200), Medium, "a 16:10 laptop panel");
        assert_eq!(t(Integrated, 1920, 1080), Medium);
        assert_eq!(t(Integrated, 1366, 768), Medium);
        assert_eq!(t(Unknown, 3840, 2160), Medium);
        assert_eq!(t(Discrete, 3840, 2160), High);
        assert_eq!(t(Discrete, 1920, 1080), High);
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
        assert!(
            !w.get::<DirectionalLight>(unlit).unwrap().shadow_maps_enabled,
            "a light without shadows never gets them"
        );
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

    /// A game on Auto whose every frame is late, 1 s per update; returns the remembered
    /// step-down for its hardware after `secs`.
    fn run_slow_game(
        kind: GpuKind,
        detected: QualityTier,
        setup: impl FnOnce(&mut App),
        secs: u32,
    ) -> Option<QualityTier> {
        let mut app = app(QualityPref::Auto);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs(1)))
            .insert_resource(FramePacing { late: 60, frames: 60, target_hz: Some(60.0), ..default() })
            .init_resource::<CouchPaused>();
        {
            let mut t = app.world_mut().resource_mut::<GraphicsTier>();
            t.detected = Some(detected);
            t.kind = Some(kind);
            t.fingerprint = "fp".into();
        }
        setup(&mut app);
        for _ in 0..secs {
            app.update();
        }
        app.world().resource::<Comfort>().settings.graphics.stepped_down_for("fp")
    }

    #[test]
    fn a_slow_game_steps_down_after_settling_and_only_where_allowed() {
        use QualityTier::*;
        assert_eq!(run_slow_game(GpuKind::Discrete, High, |_| {}, 10), None, "waits 15 s after a tier change");
        assert_eq!(run_slow_game(GpuKind::Discrete, High, |_| {}, 20), Some(Medium));
        assert_eq!(run_slow_game(GpuKind::Discrete, High, |_| {}, 40), Some(Low), "one tier at a time, 15 s apart");
        assert_eq!(run_slow_game(GpuKind::Integrated, Low, |_| {}, 40), None, "nothing below Low");
        assert_eq!(run_slow_game(GpuKind::Cpu, Medium, |_| {}, 40), None, "never on a software renderer");
        let launcher = |app: &mut App| {
            app.insert_resource(LauncherGraphics);
        };
        assert_eq!(run_slow_game(GpuKind::Discrete, High, launcher, 40), None, "never in the launcher");
        let paused = |app: &mut App| app.world_mut().resource_mut::<CouchPaused>().0 = true;
        assert_eq!(run_slow_game(GpuKind::Discrete, High, paused, 40), None, "never while paused");
        let chosen = |app: &mut App| {
            app.world_mut().resource_mut::<Comfort>().settings.graphics.quality = QualityPref::Fixed(High);
        };
        assert_eq!(run_slow_game(GpuKind::Discrete, High, chosen, 40), None, "a chosen tier is never changed");
    }

    #[test]
    fn step_down_needs_many_late_frames() {
        assert!(should_step_down(60, 60), "a game at 6 fps, every frame late, steps down");
        assert!(should_step_down(400, 400));
        assert!(!should_step_down(100, 600), "17% late is tolerated");
        assert!(should_step_down(130, 600));
        assert!(!should_step_down(20, 20), "too few frames to judge");
        assert!(!should_step_down(0, 0));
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
