//! The library screen: hero banner for the focused game, a "Recently played" row and the
//! library carousel, plus the running card and dialogs (notices, quit).

use bevy::{
    input_focus::{FocusCause, InputFocus},
    math::CompassOctant,
    prelude::*,
};
use couch_contract::Manifest;
use couch_core::{
    InputSuspension, MenuQuitRequested,
    prelude::*,
    ui::{FitToScreen, ModalScope, bold_text, hint_bar, item_node, text},
};

use super::{
    LauncherData, Library,
    art::{ArtCache, ArtSlot},
    handover::{GameEnded, Running, StartGame},
};
use crate::registry::Status;

const CARD: f32 = 280.0;
const RECENT_CARD: f32 = 180.0;
const CARD_GAP: f32 = 36.0;
/// Recently played cards shown (they share the top band with the banner text).
const RECENT_SHOWN: usize = 3;
const ROW_LEFT: f32 = 96.0;
const GREYED: Color = Color::srgba(0.35, 0.35, 0.38, 1.0);
const WARN: Color = Color::srgb(1.0, 0.55, 0.45);

pub struct LibraryPlugin;

impl Plugin for LibraryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .add_message::<LibraryNotice>()
            .add_message::<RemoveGame>()
            .init_resource::<DialogState>()
            .init_resource::<Crashes>()
            .init_resource::<LayoutMode>()
            .add_systems(Startup, init_selection)
            .add_systems(
                PreUpdate,
                jump_between_rows.after(couch_core::CouchSystems::Input).before(couch_core::ui::UiNavSystems),
            )
            .add_systems(
                Update,
                (
                    update_layout_mode,
                    rebuild_library,
                    remember_focus,
                    update_hero,
                    update_confirm_hint,
                    open_game_options,
                    remove_game,
                    scroll_rows,
                    on_back,
                    on_game_ended,
                    show_notices,
                    close_dialog_for_add_games,
                    show_dialog,
                    show_running_card,
                    block_menu,
                )
                    .chain(),
            )
            .add_observer(on_activate);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Recent,
    Library,
}

/// Id of the game the focus ring is on (survives rebuilds and restarts).
#[derive(Resource, Default, Debug)]
pub(crate) struct Selected(pub(crate) Option<String>);

#[derive(Component)]
struct LibraryRoot;

#[derive(Component)]
struct LibraryCanvas;

/// How much fits at the current window size and UI scale (in 1080p layout units).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
struct LayoutMode {
    /// Short screen: no brand line or synopsis.
    compact: bool,
    /// Narrow screen: no "Recently played" corner (it would cover the banner).
    narrow: bool,
}

fn update_layout_mode(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    comfort: Res<Comfort>,
    mut mode: ResMut<LayoutMode>,
) {
    let Ok(w) = windows.single() else { return };
    // UI px are scaled by (window height / 1080) × UI size; layout units available:
    let ui = comfort.settings.ui_scale.max(0.1);
    let units_w = 1080.0 * w.width() / w.height().max(1.0) / ui;
    let units_h = 1080.0 / ui;
    let want = LayoutMode { compact: units_h < 950.0, narrow: units_w < 1700.0 };
    if *mode != want {
        *mode = want;
    }
}

#[derive(Component, Clone, Copy)]
struct Card {
    entry: usize,
    row: Row,
    position: usize,
}

#[derive(Component)]
struct RowStrip {
    row: Row,
    index: usize,
}

#[derive(Component)]
struct HeroImage;
#[derive(Component)]
struct HeroTitle;
#[derive(Component)]
struct HeroSynopsis;
#[derive(Component)]
struct HeroBadges;
#[derive(Component)]
struct HeroStatus;

#[derive(Component)]
struct RunningCard;

/// A notice to show over the library (e.g. an installed game that couldn't be unpacked).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LibraryNotice {
    pub title: String,
    pub body: String,
}

/// Remove an installed game (confirmed in the Game options dialog).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct RemoveGame(pub String);

/// The "Add games" tile at the end of the library row (Phase 8); its position in the row.
#[derive(Component)]
struct AddGamesTile(usize);

/// [`Selected`] while the "Add games" tile has focus (no package id is empty).
pub(crate) const ADD_GAMES_SELECTED: &str = "";

fn add_games_tile(position: usize, default_focus: bool) -> impl Bundle {
    (
        AddGamesTile(position),
        Focusable,
        FocusOrder(if default_focus { -10 } else { 1 }),
        Node {
            flex_direction: FlexDirection::Column,
            width: px(CARD),
            flex_shrink: 0.0,
            row_gap: px(10),
            padding: UiRect::all(px(8)),
            border: UiRect::all(px(theme::FOCUS_BORDER)),
            border_radius: BorderRadius::all(px(20)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        children![
            (
                Node {
                    width: percent(100),
                    aspect_ratio: Some(1.0),
                    border_radius: BorderRadius::all(px(14)),
                    border: UiRect::all(px(4)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(theme::TEXT_DIM),
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.04)),
                children![text("+", CARD * 0.4, theme::TEXT_DIM)],
            ),
            (text("Add games", theme::FONT_BODY, theme::TEXT), Node { margin: UiRect::left(px(6)), ..default() },),
        ],
    )
}

#[derive(Clone, Debug, PartialEq)]
enum Dialog {
    Notice {
        title: String,
        body: String,
    },
    /// A game ended badly: what happened, where its log is, and whether to offer a retry.
    Crash {
        title: String,
        what: String,
        log: String,
        id: String,
        retry: bool,
    },
    ConfirmQuit,
    /// `<Alt>` on a game card. `blocked` says why it can't be removed, if it can't.
    GameOptions {
        id: String,
        title: String,
        blocked: Option<String>,
    },
    ConfirmRemove {
        id: String,
        title: String,
    },
}

/// Quick crashes in a row (the crash-loop guard).
#[derive(Resource, Default)]
struct Crashes(crate::crash::CrashStreak);

#[derive(Resource, Default)]
struct DialogState {
    current: Option<Dialog>,
    shown: Option<Entity>,
    dirty: bool,
}

impl DialogState {
    fn open(&mut self, d: Dialog) {
        self.current = Some(d);
        self.dirty = true;
    }
    fn close(&mut self) {
        self.current = None;
        self.dirty = true;
    }
}

#[derive(Component, Clone, PartialEq, Eq, Debug)]
enum DialogButton {
    Ok,
    Quit,
    Stay,
    TryAgain(String),
    AskRemove(String),
    Remove(String),
}

/// Badges shown in the hero banner.
pub fn badges(m: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(fps) = m.capabilities.target_fps {
        out.push(format!("{fps} FPS"));
    }
    let p = m.capabilities.players;
    out.push(match (p.min, p.max) {
        (1, 1) => "1 Player".into(),
        (a, b) if a == b => format!("{a} Players"),
        (a, b) => format!("{a}\u{2013}{b} Players"),
    });
    let names: Vec<&str> = m
        .capabilities
        .supported_controllers
        .iter()
        .filter_map(|c| match c.to_ascii_lowercase().as_str() {
            "dualsense" => Some("DualSense"),
            "switchpro" | "switch_pro" => Some("Switch Pro"),
            _ => None,
        })
        .collect();
    if !names.is_empty() {
        out.push(names.join(" \u{00B7} "));
    }
    out
}

/// A stable, muted colour per game for placeholders.
fn placeholder(id: &str, dark: bool) -> Color {
    let h = id.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let hue = (h % 360) as f32;
    if dark { Color::hsl(hue, 0.35, 0.16) } else { Color::hsl(hue, 0.45, 0.38) }
}

fn initials(title: &str) -> String {
    title.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase()
}

fn init_selection(data: Res<LauncherData>, library: Res<Library>, mut selected: ResMut<Selected>) {
    selected.0 =
        data.state.last_focused.clone().filter(|id| library.find(id).is_some()).or_else(|| {
            library.entries.iter().find(|e| e.is_ready()).or(library.entries.first()).map(|e| e.id.clone())
        });
}

fn card(library: &Library, entry: usize, row: Row, position: usize, size: f32, default_focus: bool) -> impl Bundle {
    let e = &library.entries[entry];
    let icon = e.package.as_ref().and_then(|p| p.manifest.media.icon.as_ref().map(|i| p.resolve(i)));
    let has_icon = icon.as_ref().is_some_and(|p| p.is_file());
    let ready = e.is_ready();
    let art = ArtSlot::new(icon, placeholder(&e.id, false)).tinted(if ready { Color::WHITE } else { GREYED });
    let badge = match &e.status {
        Status::Ready => None,
        Status::Incompatible { newer: true, .. } => Some("Needs update"),
        Status::Incompatible { newer: false, .. } => Some("Too old"),
        Status::Broken { .. } => Some("Can't start"),
        Status::Unpacking => Some("Getting ready\u{2026}"),
    };
    let title_size = if row == Row::Library { theme::FONT_BODY } else { theme::FONT_MIN };
    (
        Card { entry, row, position },
        Focusable,
        Node {
            flex_direction: FlexDirection::Column,
            width: px(size),
            flex_shrink: 0.0,
            row_gap: px(10),
            padding: UiRect::all(px(8)),
            border: UiRect::all(px(theme::FOCUS_BORDER)),
            border_radius: BorderRadius::all(px(20)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        // Initial focus: the remembered game, else the first library card.
        FocusOrder(match (default_focus, row) {
            (true, _) => -10,
            (false, Row::Library) => 0,
            (false, Row::Recent) => 5,
        }),
        children![
            (
                Node {
                    width: percent(100),
                    aspect_ratio: Some(1.0),
                    border_radius: BorderRadius::all(px(14)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                art,
                children![
                    (
                        text(if has_icon { String::new() } else { initials(&e.title) }, size * 0.3, theme::TEXT),
                        Node { position_type: PositionType::Absolute, ..default() },
                    ),
                    (
                        Node {
                            position_type: PositionType::Absolute,
                            bottom: px(10),
                            padding: UiRect::axes(px(12), px(4)),
                            border_radius: BorderRadius::all(px(10)),
                            display: if badge.is_some() { Display::Flex } else { Display::None },
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
                        children![text(badge.unwrap_or_default(), theme::FONT_MIN, WARN)],
                    ),
                ]
            ),
            (
                text(e.title.clone(), title_size, if ready { theme::TEXT } else { theme::TEXT_DIM }),
                TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                Node { margin: UiRect::left(px(6)), max_width: percent(100), overflow: Overflow::clip(), ..default() },
            ),
        ],
    )
}

fn strip(row: Row, cards: Vec<impl Bundle>) -> impl Bundle {
    (
        RowStrip { row, index: 0 },
        Node {
            column_gap: px(CARD_GAP),
            left: px(ROW_LEFT),
            align_items: AlignItems::FlexStart,
            flex_shrink: 0.0,
            ..default()
        },
        Children::spawn(SpawnIter(cards.into_iter())),
    )
}

fn rebuild_library(
    mut commands: Commands,
    library: Res<Library>,
    data: Res<LauncherData>,
    selected: Res<Selected>,
    fonts: Res<CouchFonts>,
    roots: Query<Entity, With<LibraryRoot>>,
    mut focus: ResMut<InputFocus>,
    mode: Res<LayoutMode>,
) {
    if !library.is_changed() && !data.is_changed() && !mode.is_changed() && !roots.is_empty() {
        return;
    }
    // Only the recently-played list matters from `data`; rebuilding on any change is cheap.
    for e in &roots {
        commands.entity(e).despawn();
    }
    focus.clear();

    let sel = selected.0.as_deref();
    let lib_cards: Vec<_> = (0..library.entries.len())
        .map(|i| card(&library, i, Row::Library, i, CARD, Some(library.entries[i].id.as_str()) == sel))
        .collect();
    let recent: Vec<usize> = data.state.recent.iter().filter_map(|r| library.find(&r.id)).take(RECENT_SHOWN).collect();
    let recent_cards: Vec<_> =
        recent.iter().enumerate().map(|(pos, &i)| card(&library, i, Row::Recent, pos, RECENT_CARD, false)).collect();
    let has_recent = !recent_cards.is_empty() && !mode.narrow;
    let empty = library.entries.is_empty();

    let mut root = commands.spawn((
        LibraryRoot,
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            // Centred, so the canvas shrinks around the middle of the screen when it must.
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgb(0.04, 0.045, 0.06)),
    ));
    root.with_children(|r| {
        // Hero art behind everything, darkened so text stays readable.
        r.spawn((
            HeroImage,
            ArtSlot::new(None, Color::srgb(0.08, 0.09, 0.12)),
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ));
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        ));
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(58),
                left: px(0),
                bottom: px(0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.72)),
        ));

        // Everything else sits on a canvas that shrinks only if it doesn't fit (large UI sizes).
        r.spawn((
            LibraryCanvas,
            // Centred by hand (top 50%, moved up by half its own height): flex centring
            // pins an overflowing child to the top, and FitToScreen scales around the centre.
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: percent(50),
                width: percent(100),
                min_height: percent(100),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            UiTransform { translation: Val2::new(px(0), percent(-50)), ..default() },
            FitToScreen { margin: 1.0 },
        ))
        .with_children(|r| {
            // Banner text.
            r.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(18),
                padding: UiRect { left: px(ROW_LEFT), top: px(56), bottom: px(12), ..default() },
                max_width: px(if has_recent { 1100.0 } else { 1300.0 }),
                // When space runs out (recent row + long synopsis + large UI size) the banner
                // gives way, not the rows or the button hints.
                flex_shrink: 1.0,
                min_height: px(0),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_children(|b| {
                if !mode.compact {
                    b.spawn(bold_text("COUCH BONBON", theme::FONT_MIN, theme::ACCENT, &fonts));
                }
                b.spawn((HeroTitle, bold_text("", 68.0, theme::TEXT, &fonts)));
                b.spawn((
                    HeroBadges,
                    Node { column_gap: px(14), flex_wrap: FlexWrap::Wrap, row_gap: px(10), ..default() },
                ));
                b.spawn((
                    HeroSynopsis,
                    text("", theme::FONT_BODY, theme::TEXT),
                    Node { display: if mode.compact { Display::None } else { Display::Flex }, ..default() },
                ));
                b.spawn((HeroStatus, text("", theme::FONT_BODY, WARN), Node { display: Display::None, ..default() }));
            });

            r.spawn(Node { flex_grow: 1.0, ..default() });
            r.spawn(super::controller_hint::hint_node());

            if empty {
                r.spawn((
                    Node { margin: UiRect { left: px(ROW_LEFT), bottom: px(24), ..default() }, ..default() },
                    text(
                        "No games yet. Choose Add games to install one from a .couch file.",
                        theme::FONT_BODY,
                        theme::TEXT,
                    ),
                ));
            }
            if has_recent {
                // Top-right corner, so it never pushes the library off the bottom of the screen.
                r.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(56),
                        right: px(ROW_LEFT),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        row_gap: px(10),
                        ..default()
                    },
                    children![
                        bold_text("Recently played", theme::FONT_BODY, theme::TEXT_DIM, &fonts),
                        (
                            Node { column_gap: px(24), ..default() },
                            Children::spawn(SpawnIter(recent_cards.into_iter())),
                        ),
                    ],
                ));
            }
            r.spawn((
                Node { margin: UiRect { left: px(ROW_LEFT), top: px(20), bottom: px(10), ..default() }, ..default() },
                bold_text("Library", theme::FONT_BODY, theme::TEXT_DIM, &fonts),
            ));
            let tile_focus = empty || sel == Some(ADD_GAMES_SELECTED);
            r.spawn(strip(Row::Library, lib_cards)).with_children(|s| {
                s.spawn(add_games_tile(library.entries.len(), tile_focus));
            });
            r.spawn((
                LibraryHints,
                Node { margin: UiRect { left: px(ROW_LEFT), top: px(22), bottom: px(34), ..default() }, ..default() },
                children![hint_bar(&[
                    (CouchAction::Confirm, if tile_focus { "Open" } else { "Play" }),
                    (CouchAction::Alt, GAME_OPTIONS),
                    (CouchAction::Pause, "Settings"),
                    (CouchAction::Back, "Quit")
                ])],
            ));
        });
    });
}

/// Up from the library goes to "Recently played" and Down comes back. The corner sits far
/// to the right, outside the cone the automatic navigation searches.
fn jump_between_rows(
    mut input: ResMut<CouchInput>,
    modal: Res<ModalScope>,
    mut focus: ResMut<InputFocus>,
    cards: Query<(Entity, &Card)>,
    strips: Query<&RowStrip>,
) {
    if modal.0.is_some() {
        return;
    }
    let Some(dir) = input.nav() else { return };
    let Some(current) = focus.get().and_then(|e| cards.get(e).ok()).map(|(_, c)| c.row) else { return };
    let target_row = match (current, dir) {
        (Row::Library, CompassOctant::North) => Row::Recent,
        (Row::Recent, CompassOctant::South) => Row::Library,
        _ => return,
    };
    let remembered = strips.iter().find(|s| s.row == target_row).map_or(0, |s| s.index);
    let mut in_row: Vec<_> = cards.iter().filter(|(_, c)| c.row == target_row).collect();
    in_row.sort_by_key(|(_, c)| c.position);
    let target = in_row.iter().find(|(_, c)| c.position == remembered).or(in_row.first());
    if let Some((entity, _)) = target {
        focus.set(*entity, FocusCause::Navigated);
        input.consume_nav();
    }
}

fn remember_focus(
    focus: Res<InputFocus>,
    cards: Query<&Card>,
    tiles: Query<&AddGamesTile>,
    library: Res<Library>,
    mut selected: ResMut<Selected>,
    mut strips: Query<&mut RowStrip>,
) {
    if !focus.is_changed() {
        return;
    }
    if let Some(AddGamesTile(position)) = focus.get().and_then(|e| tiles.get(e).ok()) {
        if selected.0.as_deref() != Some(ADD_GAMES_SELECTED) {
            selected.0 = Some(ADD_GAMES_SELECTED.to_string());
        }
        for mut s in &mut strips {
            if s.row == Row::Library && s.index != *position {
                s.index = *position;
            }
        }
        return;
    }
    let Some(card) = focus.get().and_then(|e| cards.get(e).ok()) else { return };
    let id = library.entries.get(card.entry).map(|e| e.id.clone());
    if selected.0 != id {
        selected.0 = id;
    }
    for mut s in &mut strips {
        if s.row == card.row && s.index != card.position {
            s.index = card.position;
        }
    }
}

/// The library's button hints, so Confirm can read "Open" on the Add games tile.
#[derive(Component)]
struct LibraryHints;

const GAME_OPTIONS: &str = "Game options";

fn update_confirm_hint(
    selected: Res<Selected>,
    library: Res<Library>,
    hints: Query<Entity, With<LibraryHints>>,
    added: Query<(), Added<LibraryHints>>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    mut texts: Query<&mut Text>,
    mut nodes: Query<&mut Node>,
) {
    if !selected.is_changed() && !library.is_changed() && added.is_empty() {
        return;
    }
    let tile = selected.0.as_deref() == Some(ADD_GAMES_SELECTED) || library.entries.is_empty();
    let (from, to) = if tile { ("Play", "Open") } else { ("Open", "Play") };
    for root in &hints {
        for e in children.iter_descendants(root) {
            let Ok(mut t) = texts.get_mut(e) else { continue };
            if t.0 == from {
                t.0 = to.into();
            } else if t.0 == GAME_OPTIONS
                && let Ok(group) = parents.get(e)
                && let Ok(mut node) = nodes.get_mut(group.parent())
            {
                // Game options only applies to a game, not the Add games tile.
                let display = if tile { Display::None } else { Display::Flex };
                if node.display != display {
                    node.display = display;
                }
            }
        }
    }
}

fn update_hero(
    selected: Res<Selected>,
    library: Res<Library>,
    roots: Query<(), Added<LibraryRoot>>,
    mut hero: Query<&mut ArtSlot, With<HeroImage>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<HeroTitle>>,
        Query<&mut Text, With<HeroSynopsis>>,
        Query<(&mut Text, &mut Node), With<HeroStatus>>,
    )>,
    badges_q: Query<Entity, With<HeroBadges>>,
    mut commands: Commands,
) {
    if !selected.is_changed() && roots.is_empty() && !library.is_changed() {
        return;
    }
    if selected.0.as_deref() == Some(ADD_GAMES_SELECTED) || library.entries.is_empty() {
        // The "Add games" tile.
        for mut slot in &mut hero {
            slot.set(None, Color::srgb(0.08, 0.09, 0.12), Color::WHITE);
        }
        for mut t in &mut texts.p0() {
            t.0 = "Add games".into();
        }
        for mut t in &mut texts.p1() {
            t.0 = "Install a game from a .couch file in Downloads, on the Desktop or on a USB stick.".into();
        }
        for (_, mut node) in &mut texts.p2() {
            node.display = Display::None;
        }
        for e in &badges_q {
            commands.entity(e).despawn_children();
        }
        return;
    }
    let Some(entry) = selected.0.as_deref().and_then(|id| library.find(id)).map(|i| &library.entries[i]) else {
        return;
    };
    let manifest = entry.package.as_ref().map(|p| &p.manifest);
    let hero_path = entry.package.as_ref().and_then(|p| p.manifest.media.hero.as_ref().map(|h| p.resolve(h)));
    for mut slot in &mut hero {
        let tint = if entry.is_ready() { Color::WHITE } else { GREYED };
        slot.set(hero_path.clone(), placeholder(&entry.id, true), tint);
    }
    for mut t in &mut texts.p0() {
        t.0 = entry.title.clone();
    }
    for mut t in &mut texts.p1() {
        t.0 = manifest.map(|m| m.package.synopsis.clone()).unwrap_or_default();
    }
    let status = entry.status_text();
    for (mut t, mut node) in &mut texts.p2() {
        node.display = if status.is_some() { Display::Flex } else { Display::None };
        t.0 = status.clone().unwrap_or_default();
    }
    let chips = manifest.map(badges).unwrap_or_default();
    for e in &badges_q {
        commands.entity(e).despawn_children();
        commands.entity(e).with_children(|b| {
            for chip in &chips {
                b.spawn((
                    Node {
                        padding: UiRect::axes(px(18), px(6)),
                        border_radius: BorderRadius::all(px(12)),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BorderColor::all(theme::TEXT_DIM),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                    children![text(chip.clone(), theme::FONT_MIN, theme::TEXT)],
                ));
            }
        });
    }
}

/// Scroll a row only when the focused card would leave the screen (console-style carousel).
fn scroll_rows(
    time: Res<Time<Real>>,
    roots: Query<&ComputedNode, With<LibraryCanvas>>,
    mut strips: Query<(&RowStrip, &mut Node)>,
) {
    let Some(width) = roots.iter().next().map(|c| c.size().x * c.inverse_scale_factor()) else { return };
    let k = 1.0 - (-time.delta_secs() * 14.0).exp();
    for (strip, mut node) in &mut strips {
        let size = if strip.row == Row::Library { CARD } else { RECENT_CARD };
        let target = scroll_target(strip.index, size, width);
        let Val::Px(current) = node.left else {
            node.left = px(target);
            continue;
        };
        let next = current + (target - current) * k;
        if (next - current).abs() > 0.1 {
            node.left = px(next);
        } else if current != target {
            node.left = px(target);
        }
    }
}

/// Row offset that keeps card `index` fully on screen, scrolling as little as possible.
fn scroll_target(index: usize, card: f32, screen_width: f32) -> f32 {
    let right_edge = ROW_LEFT + (index as f32 + 1.0) * (card + CARD_GAP);
    let overflow = right_edge - (screen_width - ROW_LEFT);
    if overflow > 0.0 { ROW_LEFT - overflow } else { ROW_LEFT }
}

/// `<Alt>` on a game card opens its Game options.
#[allow(clippy::too_many_arguments)]
fn open_game_options(
    mut input: ResMut<CouchInput>,
    paused: Res<CouchPaused>,
    running: Res<Running>,
    add: Res<super::add_games::AddGames>,
    focus: Res<InputFocus>,
    cards: Query<&Card>,
    library: Res<Library>,
    mut dialog: ResMut<DialogState>,
) {
    if paused.0
        || add.is_open()
        || running.0.is_some()
        || dialog.current.is_some()
        || input.menu_open_this_frame()
        || !input.just_pressed(CouchAction::Alt)
    {
        return;
    }
    let Some(card) = focus.get().and_then(|e| cards.get(e).ok()) else { return };
    let Some(entry) = library.entries.get(card.entry) else { return };
    input.consume(CouchAction::Alt);
    dialog.open(Dialog::GameOptions {
        id: entry.id.clone(),
        title: entry.title.clone(),
        blocked: crate::install::removable(entry, &library.roots).err(),
    });
}

/// Remove a game's files from the packages folder, with their unpacked copies; saves stay.
fn remove_game(
    mut requests: MessageReader<RemoveGame>,
    worker: Res<super::UnpackWorker>,
    mut add: ResMut<super::add_games::AddGames>,
    mut library: ResMut<Library>,
    mut data: ResMut<LauncherData>,
    mut dialog: ResMut<DialogState>,
    mut art: ResMut<ArtCache>,
) {
    let Some(RemoveGame(id)) = requests.read().last().cloned() else { return };
    let shown = library.find(&id).map(|i| &library.entries[i]);
    let title = shown.map_or_else(|| id.clone(), |e| e.title.clone());
    let archive = shown.and_then(|e| e.archive.clone());
    if worker.busy() || add.copying() {
        dialog.open(Dialog::Notice {
            title: format!("{title} wasn't removed"),
            body: "A game is being installed or unpacked. Try again in a moment.".into(),
        });
        return;
    }
    match crate::install::remove(&id, archive.as_deref(), &data.paths.packages_dir(), &data.paths.unpacked_dir()) {
        Ok(files) => {
            info!("removed {id}: {} file(s)", files.len());
            add.forget_pending(&id);
            data.forget(&id);
            let roots = library.roots.clone();
            *library = Library::scan(roots);
            art.clear();
            let body = match library.find(&id) {
                Some(_) => "Your saves are kept. Another copy of it is still here, so it stays in the library.",
                None => "Your saves are kept.",
            };
            dialog.open(Dialog::Notice { title: format!("{title} was removed"), body: body.into() });
        }
        Err(e) => {
            warn!("could not remove {id}: {e}");
            let roots = library.roots.clone();
            *library = Library::scan(roots);
            dialog
                .open(Dialog::Notice { title: format!("{title} couldn't be removed"), body: format!("Because {e}.") });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn on_activate(
    ev: On<Activate>,
    cards: Query<&Card>,
    tiles: Query<(), With<AddGamesTile>>,
    mut open_add: MessageWriter<super::add_games::OpenAddGames>,
    buttons: Query<&DialogButton>,
    library: Res<Library>,
    mut start: MessageWriter<StartGame>,
    mut dialog: ResMut<DialogState>,
    mut exit: MessageWriter<AppExit>,
    mut remove: MessageWriter<RemoveGame>,
) {
    if let Ok(button) = buttons.get(ev.entity) {
        match button {
            DialogButton::Quit => {
                exit.write(AppExit::Success);
            }
            DialogButton::Ok | DialogButton::Stay => dialog.close(),
            DialogButton::TryAgain(id) => {
                dialog.close();
                if let Some(i) = library.find(id) {
                    start.write(StartGame(i));
                }
            }
            DialogButton::AskRemove(id) => {
                let title = library.find(id).map(|i| library.entries[i].title.clone()).unwrap_or_default();
                dialog.open(Dialog::ConfirmRemove { id: id.clone(), title });
            }
            DialogButton::Remove(id) => {
                dialog.close();
                remove.write(RemoveGame(id.clone()));
            }
        }
        return;
    }
    if tiles.contains(ev.entity) {
        open_add.write(super::add_games::OpenAddGames::default());
        return;
    }
    if let Ok(card) = cards.get(ev.entity) {
        let e = &library.entries[card.entry];
        match e.status_text() {
            None => {
                start.write(StartGame(card.entry));
            }
            Some(reason) => dialog.open(Dialog::Notice { title: e.title.clone(), body: reason }),
        }
    }
}

fn on_back(
    mut input: ResMut<CouchInput>,
    paused: Res<CouchPaused>,
    running: Res<Running>,
    add: Res<super::add_games::AddGames>,
    mut dialog: ResMut<DialogState>,
    mut quit: MessageReader<MenuQuitRequested>,
) {
    if quit.read().count() > 0 {
        dialog.open(Dialog::ConfirmQuit);
        return;
    }
    if paused.0
        || add.is_open()
        || input.menu_open_this_frame()
        || running.0.is_some()
        || !input.just_pressed(CouchAction::Back)
    {
        return;
    }
    input.consume(CouchAction::Back);
    match dialog.current {
        Some(_) => dialog.close(),
        None => dialog.open(Dialog::ConfirmQuit),
    }
}

fn on_game_ended(
    mut ended: MessageReader<GameEnded>,
    mut dialog: ResMut<DialogState>,
    mut library: ResMut<Library>,
    mut art: ResMut<ArtCache>,
    mut crashes: ResMut<Crashes>,
) {
    let Some(ev) = ended.read().last().cloned() else { return };
    match ev {
        GameEnded::Finished { id, title, exit, log } => {
            let retry = crashes.0.record(&id, &exit);
            if !exit.success {
                let text = read_tail(&log, 64 * 1024);
                dialog.open(Dialog::Crash {
                    title: crate::crash::notice_title(&title, &exit),
                    what: crate::crash::what_happened(&exit, &text),
                    log: log.display().to_string(),
                    id,
                    retry,
                });
            }
        }
        GameEnded::FailedToStart { title, reason } => {
            dialog
                .open(Dialog::Notice { title: format!("{title} couldn't start"), body: format!("Because {reason}.") });
        }
    }
    // Packages may have changed while the game ran (updates, art): look again.
    let roots = library.roots.clone();
    *library = Library::scan(roots);
    art.clear();
}

/// A dropped file (or a later double-click) opens Add games over any open dialog: close it.
fn close_dialog_for_add_games(
    mut opens: MessageReader<super::add_games::OpenAddGames>,
    running: Res<Running>,
    mut dialog: ResMut<DialogState>,
) {
    if opens.read().count() > 0 && running.0.is_none() && dialog.current.is_some() {
        dialog.close();
    }
}

fn show_notices(mut notices: MessageReader<LibraryNotice>, mut dialog: ResMut<DialogState>) {
    if let Some(n) = notices.read().last() {
        dialog.open(Dialog::Notice { title: n.title.clone(), body: n.body.clone() });
    }
}

/// The last `max` bytes of a text file (lossy), or empty.
fn read_tail(path: &std::path::Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(max)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn show_dialog(
    mut commands: Commands,
    mut dialog: ResMut<DialogState>,
    mut scope: ResMut<ModalScope>,
    fonts: Res<CouchFonts>,
) {
    if !dialog.dirty {
        return;
    }
    dialog.dirty = false;
    if let Some(e) = dialog.shown.take() {
        commands.entity(e).despawn();
        // Only if still the dialog's: Add games may have taken the focus scope meanwhile.
        if scope.0 == Some(e) {
            scope.0 = None;
        }
    }
    let Some(d) = dialog.current.clone() else { return };
    let (title, body, buttons): (String, String, Vec<(DialogButton, &str)>) = match d {
        Dialog::Notice { title, body } => (title, body, vec![(DialogButton::Ok, "OK")]),
        Dialog::Crash { title, what, log, id, retry } => {
            let mut body = format!("{what}\nYou're back in the library.");
            if !retry {
                body.push_str("\nIt crashed several times right after starting, so it isn't offered again for now.");
            }
            body.push_str(&format!("\nIts log is in {log}"));
            let mut buttons = vec![(DialogButton::Ok, "Back to library")];
            if retry {
                buttons.push((DialogButton::TryAgain(id), "Try again"));
            }
            (title, body, buttons)
        }
        Dialog::ConfirmQuit => (
            "Quit Couch Bonbon?".into(),
            "You can start it again from the desktop.".into(),
            vec![(DialogButton::Stay, "Stay"), (DialogButton::Quit, "Quit")],
        ),
        Dialog::GameOptions { id, title, blocked } => match blocked {
            None => (
                title,
                "Game options".into(),
                vec![(DialogButton::AskRemove(id), "Remove from library"), (DialogButton::Stay, "Cancel")],
            ),
            Some(reason) => (title, reason, vec![(DialogButton::Ok, "OK")]),
        },
        Dialog::ConfirmRemove { id, title } => (
            format!("Remove {title}?"),
            "Your saves are kept, so you can carry on if you add it again.".into(),
            vec![(DialogButton::Stay, "Keep it"), (DialogButton::Remove(id), "Remove")],
        ),
    };
    let button_nodes: Vec<_> = buttons
        .into_iter()
        .enumerate()
        .map(|(i, (kind, label))| {
            (
                kind,
                Focusable,
                FocusOrder(i as i32),
                Node { justify_content: JustifyContent::Center, min_width: px(260), ..item_node() },
                BackgroundColor(theme::BG_ITEM),
                children![text(label, theme::FONT_BODY, theme::TEXT)],
            )
        })
        .collect();
    let root = commands
        .spawn((
            GlobalZIndex(500),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            children![(
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(28),
                    padding: UiRect::all(px(56)),
                    width: px(1200),
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::all(px(24)),
                    ..default()
                },
                FitToScreen::default(),
                BackgroundColor(theme::BG_PANEL),
                children![
                    bold_text(title, theme::FONT_TITLE, theme::TEXT, &fonts),
                    text(body, theme::FONT_BODY, theme::TEXT_DIM),
                    (
                        Node {
                            column_gap: px(24),
                            justify_content: JustifyContent::Center,
                            width: percent(100),
                            ..default()
                        },
                        Children::spawn(SpawnIter(button_nodes.into_iter())),
                    ),
                ]
            )],
        ))
        .id();
    scope.0 = Some(root);
    dialog.shown = Some(root);
}

fn show_running_card(
    mut commands: Commands,
    running: Res<Running>,
    fonts: Res<CouchFonts>,
    cards: Query<Entity, With<RunningCard>>,
) {
    if !running.is_changed() {
        return;
    }
    for e in &cards {
        commands.entity(e).despawn();
    }
    let Some(title) = running.title() else { return };
    commands.spawn((
        RunningCard,
        GlobalZIndex(800),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(24),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.92)),
        children![
            bold_text(format!("{title} is running"), theme::FONT_TITLE, theme::TEXT, &fonts),
            text("Quit the game to come back here.", theme::FONT_BODY, theme::TEXT_DIM),
        ],
    ));
}

/// The settings menu stays closed while a dialog is up or a game runs.
fn block_menu(
    dialog: Res<DialogState>,
    add: Res<super::add_games::AddGames>,
    running: Res<Running>,
    suspension: Res<InputSuspension>,
    mut blocked: ResMut<MenuBlocked>,
) {
    let want = dialog.current.is_some() || add.is_open() || running.0.is_some() || suspension.is_suspended();
    if blocked.0 != want {
        blocked.0 = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testkit;

    #[test]
    fn removing_a_played_game_deletes_it_keeps_saves_and_leaves_recently_played() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = testkit::app(tmp.path());
        app.add_message::<RemoveGame>().init_resource::<DialogState>().add_systems(Update, remove_game);
        let (packages, unpacked, saves) = {
            let d = app.world().resource::<LauncherData>();
            (d.paths.packages_dir(), d.paths.unpacked_dir(), d.paths.save_dir("test"))
        };
        let file = testkit::couch_file(&packages.join("org.test.star-1.0.0.couch"), "org.test.star", "1.0.0", "Star");
        testkit::couch_file(&packages.join("org.test.other-1.0.0.couch"), "org.test.other", "1.0.0", "Other");
        let roots = app.world().resource::<Library>().roots.clone();
        crate::unpack::process(&roots, &unpacked, &couch_archive::Limits::default());
        *app.world_mut().resource_mut::<Library>() = Library::scan(roots);
        assert!(app.world().resource::<Library>().entries.iter().all(|e| e.is_ready()));
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.toml"), "x").unwrap();
        {
            let mut d = app.world_mut().resource_mut::<LauncherData>();
            d.state.played("org.test.other", 1);
            d.state.played("org.test.star", 2);
        }

        app.world_mut().write_message(RemoveGame("org.test.star".into()));
        app.update();
        assert!(!file.exists());
        let library = app.world().resource::<Library>();
        assert!(library.find("org.test.star").is_none());
        assert!(library.find("org.test.other").is_some());
        let data = app.world().resource::<LauncherData>();
        let recent: Vec<&str> = data.state.recent.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(recent, ["org.test.other"]);
        assert!(saves.join("slot.toml").is_file(), "saves kept");
        assert_eq!(
            app.world().resource::<DialogState>().current,
            Some(Dialog::Notice { title: "Star was removed".into(), body: "Your saves are kept.".into() })
        );
        let saved = crate::state::LauncherState::load(&data.state_path).0;
        assert_eq!(saved.recent.len(), 1, "written to launcher.toml");
    }

    #[test]
    fn badges_from_manifest() {
        let m = Manifest::from_toml_str(
            r#"[package]
id = "org.t.g"
version = "1.0.0"
name = "G"
runtime_version_req = "^0.1"
[entrypoint]
linux = "bin/g"
[capabilities]
players = { min = 1, max = 2 }
supported_controllers = ["DualSense", "SwitchPro", "GenericGamepad"]
save_namespace = "g"
target_fps = 60
"#,
        )
        .unwrap();
        assert_eq!(badges(&m), ["60 FPS", "1\u{2013}2 Players", "DualSense \u{00B7} Switch Pro"]);
    }

    #[test]
    fn rows_scroll_only_when_needed() {
        assert_eq!(scroll_target(0, CARD, 1920.0), ROW_LEFT);
        assert_eq!(scroll_target(4, CARD, 1920.0), ROW_LEFT);
        let t = scroll_target(9, CARD, 1920.0);
        assert!(t < ROW_LEFT);
        // The focused card's right edge lands at the right margin.
        assert!((t + 10.0 * (CARD + CARD_GAP) - (1920.0 - ROW_LEFT)).abs() < 1e-3);
    }

    #[test]
    fn initials_and_placeholders() {
        assert_eq!(initials("Bonbon Rover"), "BR");
        assert_eq!(initials("comfort"), "C");
        assert_eq!(placeholder("a", true), placeholder("a", true));
    }
}
