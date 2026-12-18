//! In-game pause & comfort menu (D-003). Provided by `CouchCorePlugin` to every game:
//! the Pause button opens it, changes apply live and are saved to `comfort.toml`.

use bevy::prelude::*;
use couch_contract::{
    ComfortSettings, FrameCap, GlyphStyle, GraphicsSettings, PresentModePref, QualityPref, QualityTier, ResponseCurve,
    comfort::limits,
};

use crate::input::{CouchAction, CouchInput};
use crate::settings::{Comfort, CouchSession};
use crate::ui::{
    Activate, Adjust, Adjustable, CouchFonts, FitToScreen, FocusOrder, Focusable, ModalScope, bold_text, hint_bar,
    item_node, text, theme,
};

/// Whether the pause menu is open. Games should pause gameplay while this is `true`.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CouchPaused(pub bool);

/// Set by games to stop the Pause button from opening the menu (e.g. during a cutscene).
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct MenuBlocked(pub bool);

/// How the settings menu presents itself. Games keep the default; the launcher uses
/// [`MenuConfig::launcher`].
#[derive(Resource, Clone, Debug)]
pub struct MenuConfig {
    pub title: String,
    pub resume_label: String,
    /// `None`: the label depends on whether a launcher started the game.
    pub quit_label: Option<String>,
    /// `true`: Quit exits the app. `false`: Quit sends [`MenuQuitRequested`] and closes the
    /// menu, so the app can ask first.
    pub quit_exits: bool,
    /// Read-only "System" lines shown under the settings (empty: hidden).
    pub system_lines: Vec<String>,
    /// Offer "Crash test (closes the game)" and "Freeze test (stops the game)": only for
    /// test games (Comfort Lab).
    pub crash_test: bool,
    /// On/Off rows the app adds under "Controls & accessibility" (the launcher's
    /// "Open .couch files with Couch Bonbon"). Changing one sends [`AppToggleChanged`].
    pub app_toggles: Vec<AppToggle>,
}

/// An app's own On/Off setting in the settings menu. The app stores it; the menu shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppToggle {
    pub id: &'static str,
    pub label: String,
    pub on: bool,
}

/// An [`AppToggle`] was switched in the menu.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppToggleChanged {
    pub id: &'static str,
    pub on: bool,
}

impl Default for MenuConfig {
    fn default() -> Self {
        Self {
            title: "Paused \u{2014} Comfort & Settings".into(),
            resume_label: "Resume".into(),
            quit_label: None,
            quit_exits: true,
            system_lines: Vec::new(),
            crash_test: false,
            app_toggles: Vec::new(),
        }
    }
}

impl MenuConfig {
    pub fn launcher() -> Self {
        Self {
            title: "Settings".into(),
            resume_label: "Back to Library".into(),
            quit_label: Some("Quit Couch Bonbon".into()),
            quit_exits: false,
            system_lines: Vec::new(),
            crash_test: false,
            app_toggles: Vec::new(),
        }
    }
}

/// Sent when Quit is chosen and [`MenuConfig::quit_exits`] is `false`.
#[derive(Message, Clone, Copy, Debug)]
pub struct MenuQuitRequested;

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct StickDot;

#[derive(Component)]
struct DeadzoneRing;

const STICK_BOX: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKey {
    UiScale,
    Gamma,
    BrightnessCap,
    NightDim,
    BlueLight,
    PresentMode,
    BloomCeiling,
    ReduceShake,
    SuppressFlashes,
    GlyphStyle,
    Deadzone,
    ResponseCurve,
    Volume,
    Graphics,
    FrameCap,
}

impl SettingKey {
    const DISPLAY: [SettingKey; 8] = [
        SettingKey::UiScale,
        SettingKey::Gamma,
        SettingKey::BrightnessCap,
        SettingKey::NightDim,
        SettingKey::BlueLight,
        SettingKey::Graphics,
        SettingKey::FrameCap,
        SettingKey::PresentMode,
    ];
    const OTHER: [SettingKey; 7] = [
        SettingKey::Volume,
        SettingKey::GlyphStyle,
        SettingKey::Deadzone,
        SettingKey::ResponseCurve,
        SettingKey::ReduceShake,
        SettingKey::SuppressFlashes,
        SettingKey::BloomCeiling,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingKey::UiScale => "Text & UI size",
            SettingKey::Gamma => "Gamma",
            SettingKey::BrightnessCap => "Brightness limit",
            SettingKey::NightDim => "Night dimming",
            SettingKey::BlueLight => "Blue-light filter",
            SettingKey::PresentMode => "V-Sync",
            SettingKey::BloomCeiling => "Glow limit",
            SettingKey::ReduceShake => "Reduce camera shake",
            SettingKey::SuppressFlashes => "Reduce flashing",
            SettingKey::GlyphStyle => "Button prompts",
            SettingKey::Deadzone => "Stick deadzone",
            SettingKey::ResponseCurve => "Stick response",
            SettingKey::Volume => "Volume",
            SettingKey::Graphics => "Graphics",
            SettingKey::FrameCap => "Frame cap",
        }
    }

    pub fn value_text(self, s: &ComfortSettings) -> String {
        let pct = |v: f32| format!("{:.0}%", v * 100.0);
        let on_off = |b: bool| if b { "On" } else { "Off" }.to_string();
        match self {
            SettingKey::UiScale => pct(s.ui_scale),
            SettingKey::Gamma => format!("{:.2}", s.gamma),
            SettingKey::BrightnessCap => pct(s.brightness_cap),
            SettingKey::NightDim => {
                if s.night_dim <= 0.0 {
                    "Off".into()
                } else {
                    pct(s.night_dim)
                }
            }
            SettingKey::BlueLight => {
                if s.blue_light <= 0.0 {
                    "Off".into()
                } else {
                    pct(s.blue_light)
                }
            }
            SettingKey::PresentMode => match s.display.present_mode {
                PresentModePref::Fifo => "Standard".into(),
                PresentModePref::Mailbox => "Low latency".into(),
            },
            SettingKey::BloomCeiling => pct(s.flags.bloom_ceiling),
            SettingKey::Volume => pct(s.volume),
            SettingKey::ReduceShake => on_off(s.flags.reduce_camera_shake),
            SettingKey::SuppressFlashes => on_off(s.flags.suppress_flashes),
            SettingKey::GlyphStyle => match s.input.glyph_style {
                GlyphStyle::Auto => "Automatic".into(),
                GlyphStyle::PlayStation => "PlayStation".into(),
                GlyphStyle::Nintendo => "Nintendo".into(),
                GlyphStyle::Generic => "Generic".into(),
            },
            SettingKey::Deadzone => pct(s.input.inner_deadzone),
            SettingKey::ResponseCurve => match s.input.response_curve {
                ResponseCurve::Linear => "Linear".into(),
                ResponseCurve::Exponential => "Precise".into(),
            },
            SettingKey::Graphics => graphics_text(&s.graphics),
            SettingKey::FrameCap => match (s.graphics.frame_cap, s.display.present_mode) {
                // Low latency with no cap renders as fast as the computer can.
                (FrameCap::Off, PresentModePref::Mailbox) => "Off — no limit, runs hot".into(),
                (cap, _) => cap.label(),
            },
        }
    }

    /// Change the setting by `delta` steps (negative = left).
    pub fn adjust(self, s: &mut ComfortSettings, delta: i32) {
        let d = delta as f32;
        let step = |v: &mut f32, step: f32, (lo, hi): (f32, f32)| {
            *v = ((*v + step * d) / step).round() * step;
            *v = v.clamp(lo, hi);
        };
        match self {
            SettingKey::UiScale => step(&mut s.ui_scale, 0.05, limits::UI_SCALE),
            SettingKey::Gamma => step(&mut s.gamma, 0.05, limits::GAMMA),
            SettingKey::BrightnessCap => step(&mut s.brightness_cap, 0.05, limits::BRIGHTNESS_CAP),
            SettingKey::NightDim => step(&mut s.night_dim, 0.05, limits::NIGHT_DIM),
            SettingKey::BlueLight => step(&mut s.blue_light, 0.1, limits::BLUE_LIGHT),
            SettingKey::BloomCeiling => step(&mut s.flags.bloom_ceiling, 0.1, limits::BLOOM_CEILING),
            SettingKey::Volume => step(&mut s.volume, 0.1, limits::VOLUME),
            SettingKey::Deadzone => step(&mut s.input.inner_deadzone, 0.02, (0.0, 0.4)),
            SettingKey::PresentMode => {
                s.display.present_mode = match s.display.present_mode {
                    PresentModePref::Fifo => PresentModePref::Mailbox,
                    PresentModePref::Mailbox => PresentModePref::Fifo,
                }
            }
            SettingKey::ReduceShake => s.flags.reduce_camera_shake = !s.flags.reduce_camera_shake,
            SettingKey::SuppressFlashes => s.flags.suppress_flashes = !s.flags.suppress_flashes,
            SettingKey::ResponseCurve => {
                s.input.response_curve = match s.input.response_curve {
                    ResponseCurve::Linear => ResponseCurve::Exponential,
                    ResponseCurve::Exponential => ResponseCurve::Linear,
                }
            }
            SettingKey::Graphics => {
                const ORDER: [QualityPref; 4] = [
                    QualityPref::Auto,
                    QualityPref::Fixed(QualityTier::Low),
                    QualityPref::Fixed(QualityTier::Medium),
                    QualityPref::Fixed(QualityTier::High),
                ];
                let i = ORDER.iter().position(|q| *q == s.graphics.quality).unwrap_or(0) as i32;
                s.graphics.quality = ORDER[(i + delta).rem_euclid(ORDER.len() as i32) as usize];
                // Choosing Auto again detects again: forget the step-down for this hardware
                // (the most recent detection is the hardware in use).
                if s.graphics.quality == QualityPref::Auto
                    && let Some(fp) = s.graphics.detected.first().map(|d| d.fingerprint.clone())
                {
                    s.graphics.forget_step_down(&fp);
                }
            }
            SettingKey::FrameCap => {
                let order = FrameCap::CHOICES;
                let i = order.iter().position(|c| *c == s.graphics.frame_cap).unwrap_or(0) as i32;
                s.graphics.frame_cap = order[(i + delta).rem_euclid(order.len() as i32) as usize];
            }
            SettingKey::GlyphStyle => {
                const ORDER: [GlyphStyle; 4] =
                    [GlyphStyle::Auto, GlyphStyle::PlayStation, GlyphStyle::Nintendo, GlyphStyle::Generic];
                let i = ORDER.iter().position(|g| *g == s.input.glyph_style).unwrap_or(0) as i32;
                s.input.glyph_style = ORDER[(i + delta).rem_euclid(ORDER.len() as i32) as usize];
            }
        }
    }
}

/// "Auto — Medium (Intel Iris Xe, 3840×2160)": Auto shows the tier in use on the hardware
/// detected last (in a game, its own; in the launcher, the last game's).
fn graphics_text(g: &GraphicsSettings) -> String {
    match (g.quality, g.detected.first()) {
        (QualityPref::Fixed(t), _) => t.label().into(),
        (QualityPref::Auto, None) => "Auto".into(),
        (QualityPref::Auto, Some(d)) => {
            format!("Auto — {} ({})", g.effective_tier(&d.fingerprint, d.tier).label(), short_gpu(&d.summary))
        }
    }
}

/// Shorten a GPU summary for the menu: drop trademark marks and parenthesised details.
fn short_gpu(summary: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in summary.replace("(R)", "").replace("(TM)", "").replace("(tm)", "").chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",")
}

#[derive(Component, Clone, Copy)]
struct SettingRow(SettingKey);

#[derive(Component, Clone, Copy)]
struct SettingValue(SettingKey);

/// Index into [`MenuConfig::app_toggles`].
#[derive(Component, Clone, Copy)]
struct AppToggleRow(usize);

#[derive(Component, Clone, Copy)]
struct AppToggleValue(usize);

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MenuButton {
    Resume,
    Reset,
    Quit,
    CrashTest,
    FreezeTest,
}

pub(crate) struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CouchPaused>()
            .init_resource::<MenuBlocked>()
            .init_resource::<MenuConfig>()
            .add_message::<MenuQuitRequested>()
            .add_message::<AppToggleChanged>()
            .add_systems(PreUpdate, toggle_menu.after(crate::CouchSystems::Input).before(crate::ui::UiNavSystems))
            .add_systems(
                Update,
                (refresh_values, refresh_app_toggles, update_stick_view, log_pause_menu, log_window_focus),
            )
            .add_observer(on_adjust)
            .add_observer(on_activate);
    }
}

/// Open the pause menu programmatically.
pub fn open_menu(paused: &mut CouchPaused) {
    paused.0 = true;
}

fn toggle_menu(
    mut commands: Commands,
    mut input: ResMut<CouchInput>,
    mut paused: ResMut<CouchPaused>,
    blocked: Res<MenuBlocked>,
    roots: Query<Entity, With<MenuRoot>>,
    mut scope: ResMut<ModalScope>,
    fonts: Res<CouchFonts>,
    comfort: Res<Comfort>,
    session: Res<CouchSession>,
    config: Res<MenuConfig>,
) {
    let open = !roots.is_empty();
    if open && (input.just_pressed(CouchAction::Pause) || input.just_pressed(CouchAction::Back)) {
        input.consume(CouchAction::Pause);
        input.consume(CouchAction::Back);
        paused.0 = false;
    } else if !open && input.just_pressed(CouchAction::Pause) && !blocked.0 {
        input.consume(CouchAction::Pause);
        paused.0 = true;
    }
    match (paused.0, open) {
        (true, false) => {
            let root = spawn_menu(&mut commands, &fonts, &comfort.settings, &session, &config);
            scope.0 = Some(root);
        }
        (false, true) => {
            for e in &roots {
                commands.entity(e).despawn();
            }
            scope.0 = None;
        }
        _ => {}
    }
}

fn setting_row(key: SettingKey, settings: &ComfortSettings, first: bool) -> impl Bundle {
    (
        Focusable,
        Adjustable,
        SettingRow(key),
        FocusOrder(if first { -1 } else { 0 }),
        Node { justify_content: JustifyContent::SpaceBetween, width: percent(100), ..item_node() },
        BackgroundColor(theme::BG_ITEM),
        children![
            text(key.label(), theme::FONT_BODY, theme::TEXT),
            (
                Node { align_items: AlignItems::Center, column_gap: px(14), ..default() },
                children![
                    text("\u{2039}", theme::FONT_BODY, theme::TEXT_DIM),
                    (SettingValue(key), text(key.value_text(settings), theme::FONT_BODY, theme::ACCENT)),
                    text("\u{203A}", theme::FONT_BODY, theme::TEXT_DIM),
                ]
            ),
        ],
    )
}

fn app_toggle_row(index: usize, toggle: &AppToggle) -> impl Bundle {
    (
        Focusable,
        Adjustable,
        AppToggleRow(index),
        FocusOrder(0),
        Node { justify_content: JustifyContent::SpaceBetween, width: percent(100), ..item_node() },
        BackgroundColor(theme::BG_ITEM),
        children![
            text(toggle.label.clone(), theme::FONT_BODY, theme::TEXT),
            (
                Node { align_items: AlignItems::Center, column_gap: px(14), ..default() },
                children![
                    text("\u{2039}", theme::FONT_BODY, theme::TEXT_DIM),
                    (AppToggleValue(index), text(on_off(toggle.on), theme::FONT_BODY, theme::ACCENT)),
                    text("\u{203A}", theme::FONT_BODY, theme::TEXT_DIM),
                ]
            ),
        ],
    )
}

fn column(
    title: &'static str,
    keys: &[SettingKey],
    settings: &ComfortSettings,
    first: bool,
    toggles: &[AppToggle],
    fonts: &CouchFonts,
) -> impl Bundle {
    let rows: Vec<_> = keys.iter().enumerate().map(|(i, k)| setting_row(*k, settings, first && i == 0)).collect();
    let extra: Vec<_> = toggles.iter().enumerate().map(|(i, t)| app_toggle_row(i, t)).collect();
    (
        Node { flex_direction: FlexDirection::Column, row_gap: px(12), flex_basis: px(0), flex_grow: 1.0, ..default() },
        Children::spawn((
            Spawn(bold_text(title, theme::FONT_BODY, theme::TEXT_DIM, fonts)),
            SpawnIter(rows.into_iter()),
            SpawnIter(extra.into_iter()),
        )),
    )
}

fn menu_button(kind: MenuButton, label: String) -> impl Bundle {
    (
        Focusable,
        kind,
        Node { justify_content: JustifyContent::Center, min_width: px(280), ..item_node() },
        BackgroundColor(theme::BG_ITEM),
        children![text(label, theme::FONT_BODY, theme::TEXT)],
    )
}

fn spawn_menu(
    commands: &mut Commands,
    fonts: &CouchFonts,
    settings: &ComfortSettings,
    session: &CouchSession,
    config: &MenuConfig,
) -> Entity {
    let quit_label = config
        .quit_label
        .clone()
        .unwrap_or_else(|| if session.launched_by_launcher() { "Quit to Library" } else { "Quit Game" }.into());
    let mut buttons = vec![
        menu_button(MenuButton::Resume, config.resume_label.clone()),
        menu_button(MenuButton::Reset, "Reset to defaults".into()),
        menu_button(MenuButton::Quit, quit_label),
    ];
    if config.crash_test {
        buttons.push(menu_button(MenuButton::CrashTest, "Crash test (closes the game)".into()));
        buttons.push(menu_button(MenuButton::FreezeTest, "Freeze test (stops the game)".into()));
    }
    let system = (!config.system_lines.is_empty()).then(|| system_panel(&config.system_lines, fonts));
    commands
        .spawn((
            MenuRoot,
            GlobalZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            children![(
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(28),
                    padding: UiRect::all(px(48)),
                    width: px(1500),
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::all(px(24)),
                    ..default()
                },
                FitToScreen::default(),
                BackgroundColor(theme::BG_PANEL),
                children![
                    bold_text(config.title.clone(), theme::FONT_TITLE, theme::TEXT, fonts),
                    (
                        Node { column_gap: px(40), width: percent(100), ..default() },
                        children![
                            column("Display & eye comfort", &SettingKey::DISPLAY, settings, true, &[], fonts),
                            column(
                                "Controls & accessibility",
                                &SettingKey::OTHER,
                                settings,
                                false,
                                &config.app_toggles,
                                fonts
                            ),
                        ]
                    ),
                    (
                        Node { column_gap: px(40), width: percent(100), align_items: AlignItems::Center, ..default() },
                        Children::spawn((Spawn(stick_view(settings)), SpawnIter(system.into_iter()))),
                    ),
                    (
                        Node {
                            column_gap: px(24),
                            justify_content: JustifyContent::Center,
                            width: percent(100),
                            ..default()
                        },
                        Children::spawn(SpawnIter(buttons.into_iter())),
                    ),
                    (
                        Node { justify_content: JustifyContent::Center, width: percent(100), ..default() },
                        children![hint_bar(&[
                            (CouchAction::Confirm, "Select"),
                            (CouchAction::TabLeft, ""),
                            (CouchAction::TabRight, "Switch column"),
                            (CouchAction::Back, "Close"),
                        ])]
                    ),
                ]
            )],
        ))
        .id()
}

/// Live view of the left stick with the deadzone ring, so the deadzone setting can be seen.
fn stick_view(settings: &ComfortSettings) -> impl Bundle {
    let ring = STICK_BOX * settings.input.inner_deadzone;
    (
        Node { align_items: AlignItems::Center, column_gap: px(20), ..default() },
        children![
            (
                Node {
                    width: px(STICK_BOX),
                    height: px(STICK_BOX),
                    flex_shrink: 0.0,
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::MAX,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(theme::TEXT_DIM),
                BackgroundColor(theme::BG_ITEM),
                children![
                    (
                        DeadzoneRing,
                        Node {
                            position_type: PositionType::Absolute,
                            width: px(ring),
                            height: px(ring),
                            border: UiRect::all(px(2)),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BorderColor::all(theme::ACCENT),
                    ),
                    (
                        StickDot,
                        Node {
                            position_type: PositionType::Absolute,
                            width: px(22),
                            height: px(22),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(theme::TEXT),
                    ),
                ]
            ),
            (
                Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() },
                children![
                    text("Left stick", theme::FONT_MIN, theme::TEXT_DIM),
                    text("Ring = deadzone", theme::FONT_MIN, theme::TEXT_DIM),
                ]
            ),
        ],
    )
}

fn system_panel(lines: &[String], fonts: &CouchFonts) -> impl Bundle {
    let rows: Vec<_> = lines.iter().map(|l| text(l.clone(), theme::FONT_MIN, theme::TEXT)).collect();
    (
        Node { flex_direction: FlexDirection::Column, row_gap: px(6), flex_grow: 1.0, ..default() },
        Children::spawn((
            Spawn(bold_text("System", theme::FONT_BODY, theme::TEXT_DIM, fonts)),
            SpawnIter(rows.into_iter()),
        )),
    )
}

fn update_stick_view(
    input: Res<CouchInput>,
    comfort: Res<Comfort>,
    mut dots: Query<(&mut Node, &mut BackgroundColor), (With<StickDot>, Without<DeadzoneRing>)>,
    mut rings: Query<&mut Node, (With<DeadzoneRing>, Without<StickDot>)>,
) {
    let inner = comfort.settings.input.inner_deadzone;
    for (mut node, mut color) in &mut dots {
        let v = input.raw_move_stick.clamp_length_max(1.0);
        let half = STICK_BOX / 2.0 - 3.0;
        node.left = px(half + v.x * half - 11.0);
        node.top = px(half - v.y * half - 11.0);
        let live = v.length() > inner;
        color.0 = if live { theme::ACCENT } else { theme::TEXT };
    }
    for mut node in &mut rings {
        let d = px(STICK_BOX * inner);
        if node.width != d {
            node.width = d;
            node.height = d;
        }
    }
}

fn on_adjust(
    ev: On<Adjust>,
    rows: Query<&SettingRow>,
    toggles: Query<&AppToggleRow>,
    mut comfort: ResMut<Comfort>,
    mut config: ResMut<MenuConfig>,
    mut changed: MessageWriter<AppToggleChanged>,
) {
    if let Ok(row) = rows.get(ev.entity) {
        row.0.adjust(&mut comfort.settings, ev.delta);
    } else if let Ok(row) = toggles.get(ev.entity) {
        flip(&mut config, row.0, &mut changed);
    }
}

fn flip(config: &mut MenuConfig, index: usize, changed: &mut MessageWriter<AppToggleChanged>) {
    if let Some(t) = config.app_toggles.get_mut(index) {
        t.on = !t.on;
        changed.write(AppToggleChanged { id: t.id, on: t.on });
    }
}

fn refresh_app_toggles(config: Res<MenuConfig>, mut values: Query<(&AppToggleValue, &mut Text)>) {
    if !config.is_changed() {
        return;
    }
    for (value, mut text) in &mut values {
        if let Some(t) = config.app_toggles.get(value.0)
            && text.0 != on_off(t.on)
        {
            text.0 = on_off(t.on).into();
        }
    }
}

fn on_activate(
    ev: On<Activate>,
    rows: Query<&SettingRow>,
    buttons: Query<&MenuButton>,
    mut comfort: ResMut<Comfort>,
    mut paused: ResMut<CouchPaused>,
    mut exit: MessageWriter<AppExit>,
    mut quit_requested: MessageWriter<MenuQuitRequested>,
    mut config: ResMut<MenuConfig>,
    toggles: Query<&AppToggleRow>,
    mut changed: MessageWriter<AppToggleChanged>,
) {
    if let Ok(row) = rows.get(ev.entity) {
        row.0.adjust(&mut comfort.settings, 1);
        return;
    }
    if let Ok(row) = toggles.get(ev.entity) {
        flip(&mut config, row.0, &mut changed);
        return;
    }
    match buttons.get(ev.entity) {
        Ok(MenuButton::Resume) => paused.0 = false,
        Ok(MenuButton::Reset) => {
            // Keep the chosen monitor and what is known about the hardware; reset the rest.
            let monitor = comfort.settings.display.monitor.clone();
            let detected = std::mem::take(&mut comfort.settings.graphics.detected);
            let stepped_down = std::mem::take(&mut comfort.settings.graphics.stepped_down);
            comfort.settings = ComfortSettings::default();
            comfort.settings.display.monitor = monitor;
            comfort.settings.graphics.detected = detected;
            comfort.settings.graphics.stepped_down = stepped_down;
        }
        Ok(MenuButton::Quit) if config.quit_exits => {
            exit.write(AppExit::Success);
        }
        Ok(MenuButton::Quit) => {
            paused.0 = false;
            quit_requested.write(MenuQuitRequested);
        }
        Ok(MenuButton::CrashTest) => crate::crash_test(),
        Ok(MenuButton::FreezeTest) => crate::freeze_test(),
        Err(_) => {}
    }
}

fn refresh_values(comfort: Res<Comfort>, mut values: Query<(&SettingValue, &mut Text)>) {
    if !comfort.is_changed() {
        return;
    }
    for (value, mut text) in &mut values {
        let t = value.0.value_text(&comfort.settings);
        if text.0 != t {
            text.0 = t;
        }
    }
}

/// For the log (Phase 6, D): when the pause menu opens and closes.
/// Log the pause menu opening or closing, with the pad and button that last pressed
/// anything (Phase 6, D: a stick read as Start would show up here).
fn log_pause_menu(paused: Res<CouchPaused>, input: Res<CouchInput>) {
    if paused.is_changed() && !paused.is_added() {
        let pad = input.active_pad.map_or_else(|| "none".to_string(), |e| e.to_string());
        info!(
            "pause menu {} (last pad {pad}, last button {})",
            if paused.0 { "opened" } else { "closed" },
            input.last_raw.as_deref().unwrap_or("none")
        );
    }
}

/// Log the game window gaining or losing focus (Phase 6, D: a flashing window). Only
/// in a game the launcher started; the launcher logs its own window's focus.
fn log_window_focus(mut events: MessageReader<bevy::window::WindowFocused>, session: Res<CouchSession>) {
    for ev in events.read() {
        if session.launch.is_none() {
            continue;
        }
        info!("game window {} focus", if ev.focused { "gained" } else { "lost" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_rows_cycle_and_auto_detects_again() {
        let mut s = ComfortSettings::default();
        s.graphics.record_detected(couch_contract::Detected {
            fingerprint: "fp".into(),
            tier: QualityTier::High,
            summary: "Intel(R) Iris(R) Xe Graphics (DX12), 3840×2160".into(),
        });
        s.graphics.record_step_down("fp", QualityTier::Medium);
        assert_eq!(SettingKey::Graphics.value_text(&s), "Auto — Medium (Intel Iris Xe Graphics, 3840×2160)");
        SettingKey::Graphics.adjust(&mut s, 1);
        assert_eq!(SettingKey::Graphics.value_text(&s), "Low");
        assert_eq!(s.graphics.stepped_down_for("fp"), Some(QualityTier::Medium), "kept while a tier is chosen");
        SettingKey::Graphics.adjust(&mut s, -1);
        assert_eq!(s.graphics.quality, QualityPref::Auto);
        assert_eq!(s.graphics.stepped_down_for("fp"), None, "choosing Auto again detects again");
        assert_eq!(SettingKey::Graphics.value_text(&s), "Auto — High (Intel Iris Xe Graphics, 3840×2160)");

        assert_eq!(SettingKey::FrameCap.value_text(&s), "Auto");
        for want in ["30 fps", "60 fps", "120 fps", "Off", "Auto"] {
            SettingKey::FrameCap.adjust(&mut s, 1);
            assert_eq!(SettingKey::FrameCap.value_text(&s), want);
        }
        s.graphics.frame_cap = FrameCap::Off;
        s.display.present_mode = PresentModePref::Mailbox;
        assert_eq!(SettingKey::FrameCap.value_text(&s), "Off — no limit, runs hot");
        assert_eq!(short_gpu("llvmpipe (LLVM 20.1.2, 256 bits), 1920×1080"), "llvmpipe, 1920×1080");
    }

    #[test]
    fn adjust_steps_and_clamps() {
        let mut s = ComfortSettings::default();
        SettingKey::UiScale.adjust(&mut s, -1);
        assert_eq!(s.ui_scale, 1.0);
        for _ in 0..30 {
            SettingKey::UiScale.adjust(&mut s, 1);
        }
        assert!((s.ui_scale - 1.75).abs() < 1e-5);
        SettingKey::NightDim.adjust(&mut s, 1);
        assert!((s.night_dim - 0.05).abs() < 1e-5);
        assert_eq!(SettingKey::NightDim.value_text(&s), "5%");
    }

    #[test]
    fn cycles_wrap_both_ways() {
        let mut s = ComfortSettings::default();
        SettingKey::GlyphStyle.adjust(&mut s, -1);
        assert_eq!(s.input.glyph_style, GlyphStyle::Generic);
        SettingKey::GlyphStyle.adjust(&mut s, 1);
        assert_eq!(s.input.glyph_style, GlyphStyle::Auto);
        SettingKey::ReduceShake.adjust(&mut s, 1);
        assert!(s.flags.reduce_camera_shake);
    }

    #[test]
    fn adjusted_values_survive_clamping() {
        let mut s = ComfortSettings::default();
        for key in SettingKey::DISPLAY.into_iter().chain(SettingKey::OTHER) {
            key.adjust(&mut s, 3);
        }
        assert_eq!(s.clone().clamped(), s);
    }
}
