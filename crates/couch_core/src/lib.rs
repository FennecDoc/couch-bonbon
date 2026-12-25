//! Couch Bonbon TV runtime for Bevy.
//!
//! Games and the launcher start with [`couch_app`], which configures the window for the
//! TV and adds [`CouchCorePlugin`]:
//!
//! ```no_run
//! couch_core::couch_app(couch_core::CouchAppConfig::new("My Game", "my_game")).run();
//! ```
//!
//! What every game gets:
//! - borderless fullscreen on the TV, V-Sync, 1080p-relative UI scaling ([`display`]);
//! - positional gamepad actions, deadzones and controller-aware button prompts ([`input`], [`glyphs`]);
//! - the platform comfort pass (gamma, brightness cap, night dim, blue light) over the whole frame
//!   ([`comfort_pass`]) and cooperative comfort flags in [`Comfort`];
//! - the pause/comfort menu on the Pause button ([`menu`]);
//! - a TV UI kit with focus ring and navigation ([`ui`]);
//! - the "A Bonbon Game" opening, for games that ask for it ([`splash`]);
//! - diagnostics overlay (hold Select) and a session log ([`diagnostics`]).

use bevy::{app::PluginGroupBuilder, post_process::bloom::Bloom, prelude::*};

pub mod assets;
pub mod comfort_pass;
pub mod diagnostics;
pub mod display;
pub mod frame_cap;
pub mod glyphs;
pub mod graphics;
pub mod input;
pub mod join;
pub mod lifeline;
pub mod menu;
pub mod package;
pub mod perf;
pub mod platform;
pub mod saves;
#[cfg(debug_assertions)]
mod script;
pub mod self_check;
pub mod settings;
pub mod splash;
pub mod ui;

pub use couch_contract;
pub use input::{ControllerFamily, CouchAction, CouchInput, GameplayGate, InputSuspension, PadId, PadState};
pub use menu::{AppToggle, AppToggleChanged, CouchPaused, MenuBlocked, MenuConfig, MenuQuitRequested};
pub use package::PackageContext;
pub use saves::SaveStore;
pub use settings::{Comfort, CouchSession, ReloadComfort};

pub mod prelude {
    pub use crate::assets::{AssetStatus, assets_ready};
    pub use crate::glyphs::ButtonGlyph;
    pub use crate::input::{ControllerFamily, CouchAction, CouchInput, GameplayGate, InputSuspension, PadId, PadState};
    pub use crate::join::{JoinOutcome, JoinRequest, PlayerSlots, ReconnectNeeded, player_color};
    pub use crate::menu::{AppToggle, AppToggleChanged, CouchPaused, MenuBlocked, MenuConfig, MenuQuitRequested};
    pub use crate::package::PackageContext;
    pub use crate::saves::{Loaded, SaveStore};
    pub use crate::settings::{Comfort, CouchSession, ReloadComfort};
    pub use crate::splash::splash_over;
    pub use crate::ui::{
        Activate, Adjust, Adjustable, CouchFonts, DefaultFocus, FocusOrder, Focusable, ModalScope, theme,
    };
    pub use crate::{CouchAppConfig, CouchCorePlugin, CouchSystems, couch_app};
}

/// Configuration for a Couch Bonbon application.
#[derive(Clone, Debug)]
pub struct CouchAppConfig {
    pub title: String,
    /// Save namespace used when the game runs standalone (the launcher provides one otherwise).
    pub save_namespace: String,
    /// Asset paths the game needs; preloaded at startup and verified by `--self-check`.
    pub required_assets: Vec<String>,
    /// Ask for the power-saving GPU (the launcher, Phase 7). Games keep the default
    /// (high performance), so a laptop's graphics card still runs games.
    pub low_power_gpu: bool,
    /// Open with the "A Bonbon Game" splash ([`splash`]).
    pub splash: bool,
}

impl CouchAppConfig {
    pub fn new(title: impl Into<String>, save_namespace: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            save_namespace: save_namespace.into(),
            required_assets: Vec::new(),
            low_power_gpu: false,
            splash: false,
        }
    }

    /// Ask for the power-saving GPU on laptops with two (`WGPU_POWER_PREF` still wins).
    pub fn with_low_power_gpu(mut self) -> Self {
        self.low_power_gpu = true;
        self
    }

    /// Open with the "A Bonbon Game" splash (D-043). The game loads underneath it.
    pub fn with_splash(mut self) -> Self {
        self.splash = true;
        self
    }

    /// Declare the assets this game loads (paths relative to its `assets/` folder).
    pub fn with_assets(mut self, paths: &[&str]) -> Self {
        self.required_assets.extend(paths.iter().map(|p| p.to_string()));
        self
    }
}

/// System sets for ordering game systems relative to the runtime.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CouchSystems {
    /// `PreUpdate`: [`CouchInput`] is refreshed. Read input after this.
    Input,
}

/// Build an `App` with `DefaultPlugins` configured for the TV and [`CouchCorePlugin`] added.
///
/// `--self-check` runs [`self_check::run`] instead (no window, no GPU) and exits.
pub fn couch_app(config: CouchAppConfig) -> App {
    diagnostics::install_panic_hook();
    let boot = settings::boot(&config.save_namespace);
    diagnostics::set_panic_log_dir(&boot.session.logs_dir);
    diagnostics::set_launcher_pid(boot.session.launch.as_ref().and_then(|l| l.launcher_pid));
    diagnostics::set_app_title(&config.title);
    if boot.session.launch.is_some() {
        platform::suppress_crash_dialogs();
        platform::disable_window_ghosting();
    }
    let self_check = std::env::args().any(|a| a == "--self-check");
    let crash = std::env::args().any(|a| a == "--crash-test");
    let freeze = std::env::args().find_map(|a| match a.as_str() {
        "--freeze-test" => Some(false),
        "--freeze-test=hold" => Some(true),
        _ => None,
    });
    // Games started by the launcher can be closed from the controller when they freeze (D-028).
    if boot.session.launch.is_some() && boot.comfort.input.lifeline {
        lifeline::start(lifeline::LifelineOptions {
            log_path: &boot.session.logs_dir.join("couch.log"),
            simulate_hold: freeze == Some(true)
                || (cfg!(debug_assertions) && std::env::var("COUCH_LIFELINE_SIMULATE").is_ok_and(|v| v == "1")),
            launcher_pid: boot.session.launch.as_ref().and_then(|l| l.launcher_pid),
        });
    }
    if self_check && crash {
        crash_test();
    }
    if self_check && freeze.is_some() {
        lifeline::freeze_forever();
    }
    if self_check {
        std::process::exit(self_check::run(&config, &boot));
    }
    let mut app = App::new();
    let mut plugins = couch_default_plugins(&config.title, &boot);
    if config.low_power_gpu && std::env::var_os("WGPU_POWER_PREF").is_none() {
        use bevy::render::{
            RenderPlugin,
            settings::{PowerPreference, WgpuSettings},
        };
        plugins = plugins.set(RenderPlugin {
            render_creation: WgpuSettings { power_preference: PowerPreference::LowPower, ..default() }.into(),
            ..default()
        });
    }
    app.add_plugins(plugins);
    app.insert_resource(saves::SaveStore::new(&boot.session.save_dir))
        .insert_resource(assets::RequiredAssets(config.required_assets))
        .insert_resource(boot.package)
        .insert_resource(boot.session)
        .insert_resource(Comfort { settings: boot.comfort });
    app.add_plugins(CouchCorePlugin { title: config.title });
    if config.splash && std::env::var_os("COUCH_NO_SPLASH").is_none() {
        app.add_plugins(splash::SplashPlugin);
    }
    if crash {
        app.add_systems(Update, crash_after_first_frames);
    }
    if freeze.is_some() {
        app.add_systems(Update, freeze_after_first_frames);
    }
    app
}

/// `--freeze-test` with a window: stop drawing for good once frames render.
fn freeze_after_first_frames(mut frames: Local<u32>) {
    *frames += 1;
    if *frames == 30 {
        freeze_test();
    }
}

/// Stop the game for good, as a frozen game would, so closing it from the controller can
/// be checked (Comfort Lab's "Freeze test" menu item and `--freeze-test`).
pub fn freeze_test() -> ! {
    bevy::log::warn!("Freeze test: this game stops responding now; hold Select + Pause for 3 seconds to close it");
    lifeline::freeze_forever()
}

/// Panic on purpose, so the launcher's crash notice can be checked (Comfort Lab's
/// "Crash test" menu item and `--crash-test`). Only test games offer this.
pub fn crash_test() -> ! {
    panic!("Crash test: this game was asked to crash, to check that the launcher recovers")
}

/// `--crash-test` with a window: crash from inside a running system once frames render.
fn crash_after_first_frames(mut frames: Local<u32>) {
    *frames += 1;
    if *frames == 30 {
        crash_test();
    }
}

/// `DefaultPlugins` with the primary window configured from the session and comfort settings.
pub fn couch_default_plugins(title: &str, boot: &settings::Boot) -> PluginGroupBuilder {
    let plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(display::initial_window(title, &boot.session, &boot.comfort)),
        ..default()
    });
    match &boot.package.asset_root {
        // Absolute: Bevy joins it onto its base path, which an absolute path replaces.
        Some(root) => plugins.set(AssetPlugin { file_path: root.to_string_lossy().into_owned(), ..default() }),
        None => plugins,
    }
}

/// The runtime plugin. Prefer [`couch_app`], which also configures the window and loads settings.
pub struct CouchCorePlugin {
    pub title: String,
}

impl Plugin for CouchCorePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<CouchSession>() {
            let boot = settings::boot("default");
            app.insert_resource(saves::SaveStore::new(&boot.session.save_dir))
                .insert_resource(boot.package)
                .insert_resource(boot.session)
                .insert_resource(Comfort { settings: boot.comfort });
        }
        ui::install_fonts(app);
        app.add_plugins(input::CouchInputPlugin)
            .init_resource::<display::DisplayInfo>()
            .init_resource::<settings::PendingSave>()
            .add_message::<settings::ReloadComfort>()
            .add_plugins((
                comfort_pass::ComfortPassPlugin,
                ui::UiKitPlugin,
                menu::MenuPlugin,
                diagnostics::DiagnosticsPlugin { title: self.title.clone() },
                assets::AssetPreloadPlugin,
                join::JoinPlugin,
                perf::PerfPlugin,
                frame_cap::FrameCapPlugin,
                graphics::GraphicsPlugin,
            ))
            .add_systems(Startup, glyphs::create_glyph_images)
            .add_systems(
                Update,
                (
                    display::update_ui_scale,
                    display::apply_display_settings,
                    display::update_display_info,
                    glyphs::update_glyphs,
                    enforce_bloom_ceiling,
                    apply_volume,
                ),
            )
            .add_systems(Update, settings::reload_comfort.before(display::update_ui_scale))
            .add_systems(
                Last,
                (settings::persist_comfort, hand_focus_back_on_exit, diagnostics::mark_first_frame, lifeline::beat),
            );
        #[cfg(debug_assertions)]
        app.add_plugins(script::ScriptPlugin);
    }
}

/// On exit, let the launcher take the foreground again (Windows focus rules).
fn hand_focus_back_on_exit(mut exit: MessageReader<AppExit>, session: Res<CouchSession>) {
    if exit.read().count() > 0 {
        platform::allow_launcher_foreground(session.launch.as_ref().and_then(|l| l.launcher_pid));
    }
}

/// Master volume from the comfort settings (D-017). Applies to sounds started afterwards.
fn apply_volume(comfort: Res<Comfort>, volume: Option<ResMut<GlobalVolume>>) {
    if let Some(mut v) = volume
        && (comfort.is_changed() || v.is_added())
    {
        v.volume = bevy::audio::Volume::Linear(comfort.settings.volume);
    }
}

/// The bloom intensity a game authored, before the user's glow limit is applied.
/// Inserted automatically the first time a `Bloom` is seen. Games that animate bloom
/// should write their intended value here instead of `Bloom::intensity`.
#[derive(Component, Clone, Copy, Debug)]
pub struct AuthoredBloom(pub f32);

/// Scale Bevy `Bloom` intensity by the user's glow limit (D-007: a cooperative flag the
/// runtime can enforce for Bevy's built-in bloom).
fn enforce_bloom_ceiling(
    mut commands: Commands,
    comfort: Res<Comfort>,
    tier: Option<Res<graphics::GraphicsTier>>,
    mut blooms: Query<(Entity, &mut Bloom, Option<&AuthoredBloom>)>,
) {
    // The graphics tier can switch bloom off (Low, Phase 7).
    let ceiling = comfort.settings.flags.bloom_ceiling * tier.map_or(1.0, |t| graphics::bloom_factor(t.tier));
    for (entity, mut bloom, authored) in &mut blooms {
        let base = match authored {
            Some(a) => a.0,
            None => {
                commands.entity(entity).insert(AuthoredBloom(bloom.intensity));
                bloom.intensity
            }
        };
        let target = base * ceiling;
        if (bloom.intensity - target).abs() > 1e-6 {
            bloom.intensity = target;
        }
    }
}

impl Comfort {
    /// Multiplier games should apply to camera shake amplitude.
    pub fn camera_shake_scale(&self) -> f32 {
        if self.settings.flags.reduce_camera_shake { 0.0 } else { 1.0 }
    }

    /// Whether full-screen flashes / strobing effects should be suppressed.
    pub fn suppress_flashes(&self) -> bool {
        self.settings.flags.suppress_flashes
    }
}
