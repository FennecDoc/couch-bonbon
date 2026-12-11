//! Shared player-assignment screen (D-009), FIFA-style.
//!
//! A game inserts [`JoinRequest`] to start assignment:
//! - Each controller presses Confirm to join and appears in the middle column.
//! - Left/right moves it to a player column (one controller per player).
//! - Confirm marks it ready. Back un-readies, then returns to the middle, then leaves.
//! - When every joined controller sits in a player column and is ready, and at least
//!   `min` players are in, [`PlayerSlots`] is inserted and [`JoinOutcome::Ready`] sent.
//! - Back with nobody joined sends [`JoinOutcome::Cancelled`].
//!
//! With `max == 1` there is no screen: the first controller to press Confirm is Player 1.
//!
//! While [`PlayerSlots`] exists (and no join is running), a player whose controller
//! disconnects is asked to press Confirm on any free controller to continue; gameplay
//! input is gated meanwhile ([`ReconnectNeeded`]).

use bevy::{math::CompassOctant, prelude::*};

use crate::glyphs::{ButtonGlyph, GlyphFamilyOverride};
use crate::input::{ControllerFamily, CouchAction, CouchInput, GameplayGate, PadId};
use crate::menu::CouchPaused;
use crate::ui::{CouchFonts, FitToScreen, HideUntilFitted, bold_text, hint_bar, text, theme};

/// Start player assignment. Removed when it finishes.
#[derive(Resource, Clone, Copy, Debug)]
pub struct JoinRequest {
    pub min: usize,
    pub max: usize,
    /// A controller that already pressed Confirm to get here (e.g. on a title screen);
    /// it starts out joined.
    pub first: Option<PadId>,
}

impl JoinRequest {
    pub fn new(min: usize, max: usize) -> Self {
        Self { min, max, first: None }
    }
}

/// Which controller plays which player. Index = player number − 1.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct PlayerSlots {
    pub slots: Vec<Option<PadId>>,
}

impl PlayerSlots {
    /// Filled slots as `(player index, pad)`.
    pub fn players(&self) -> impl Iterator<Item = (usize, PadId)> + '_ {
        self.slots.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p)))
    }
    pub fn count(&self) -> usize {
        self.slots.iter().flatten().count()
    }
}

/// Result of a [`JoinRequest`].
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinOutcome {
    Ready,
    Cancelled,
}

/// Players whose controller disconnected mid-game (gameplay is gated until they're back).
#[derive(Resource, Clone, Debug, Default)]
pub struct ReconnectNeeded {
    pub slots: Vec<usize>,
}

/// Player colours, used by the join screen and recommended for games.
pub fn player_color(slot: usize) -> Color {
    const COLORS: [Color; 4] = [
        Color::srgb(1.0, 0.47, 0.42),
        Color::srgb(0.36, 0.72, 1.0),
        Color::srgb(0.48, 0.88, 0.52),
        Color::srgb(0.80, 0.58, 1.0),
    ];
    COLORS[slot % COLORS.len()]
}

pub fn device_label(id: PadId, family: ControllerFamily) -> &'static str {
    match (id, family) {
        (PadId::Keyboard, _) => "Keyboard",
        (_, ControllerFamily::PlayStation) => "DualSense",
        (_, ControllerFamily::Nintendo) => "Switch Pro",
        (_, ControllerFamily::Generic) => "Controller",
    }
}

// ---------------------------------------------------------------------------------------
// Pure assignment logic (unit tested)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// The middle "not assigned yet" column.
    Tray,
    Slot(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub pad: PadId,
    pub family: ControllerFamily,
    pub column: Column,
    pub ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinInput {
    Confirm,
    Back,
    Left,
    Right,
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct JoinState {
    pub min: usize,
    pub max: usize,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Continue,
    Cancel,
}

impl JoinState {
    pub fn new(min: usize, max: usize) -> Self {
        let max = max.max(1);
        Self { min: min.clamp(1, max), max, entries: Vec::new() }
    }

    /// Columns from left to right: the first half of the players, the tray, the rest.
    pub fn columns(&self) -> Vec<Column> {
        let k = self.max / 2;
        (0..k).map(Column::Slot).chain([Column::Tray]).chain((k..self.max).map(Column::Slot)).collect()
    }

    fn occupied(&self, slot: usize) -> bool {
        self.entries.iter().any(|e| e.column == Column::Slot(slot))
    }

    fn first_free_slot(&self) -> Option<usize> {
        (0..self.max).find(|s| !self.occupied(*s))
    }

    pub fn apply(&mut self, pad: PadId, family: ControllerFamily, input: JoinInput) -> Step {
        let Some(i) = self.entries.iter().position(|e| e.pad == pad) else {
            match input {
                JoinInput::Confirm => {
                    self.entries.push(Entry { pad, family, column: Column::Tray, ready: false });
                }
                JoinInput::Back if self.entries.is_empty() => return Step::Cancel,
                _ => {}
            }
            return Step::Continue;
        };
        let columns = self.columns();
        let entry = self.entries[i].clone();
        match input {
            JoinInput::Confirm => match entry.column {
                // Shortcut for people who don't know to move: take the first free side.
                Column::Tray => {
                    if let Some(s) = self.first_free_slot() {
                        self.entries[i].column = Column::Slot(s);
                    }
                }
                Column::Slot(_) => self.entries[i].ready = true,
            },
            JoinInput::Back => {
                if entry.ready {
                    self.entries[i].ready = false;
                } else if entry.column != Column::Tray {
                    self.entries[i].column = Column::Tray;
                } else {
                    self.entries.remove(i);
                }
            }
            JoinInput::Left | JoinInput::Right if !entry.ready => {
                let pos = columns.iter().position(|c| *c == entry.column).unwrap_or(0) as isize;
                let step = if input == JoinInput::Left { -1 } else { 1 };
                let mut p = pos + step;
                while p >= 0 && (p as usize) < columns.len() {
                    let target = columns[p as usize];
                    let free = match target {
                        Column::Tray => true,
                        Column::Slot(s) => !self.occupied(s),
                    };
                    if free {
                        self.entries[i].column = target;
                        break;
                    }
                    p += step;
                }
            }
            _ => {}
        }
        Step::Continue
    }

    pub fn remove_pad(&mut self, pad: PadId) {
        self.entries.retain(|e| e.pad != pad);
    }

    pub fn can_start(&self) -> bool {
        let slotted = self.entries.iter().filter(|e| matches!(e.column, Column::Slot(_))).count();
        !self.entries.is_empty()
            && slotted >= self.min
            && self.entries.iter().all(|e| matches!(e.column, Column::Slot(_)) && e.ready)
    }

    pub fn slots(&self) -> PlayerSlots {
        let mut slots = vec![None; self.max];
        for e in &self.entries {
            if let Column::Slot(s) = e.column {
                slots[s] = Some(e.pad);
            }
        }
        PlayerSlots { slots }
    }
}

// ---------------------------------------------------------------------------------------
// Plugin

/// Added by `CouchCorePlugin`. Usable on its own with `CouchInputPlugin` for headless tests
/// (the screens are drawn only when the UI kit's fonts are present).
pub struct JoinPlugin;

/// Systems that drive the join and reconnect screens (in `Update`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct JoinSystems;

impl Plugin for JoinPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<JoinOutcome>().init_resource::<CouchPaused>().add_systems(
            Update,
            (
                start_join,
                run_join,
                watch_disconnects,
                run_reconnect,
                update_gate,
                log_non_player_input,
                (rebuild_join_ui, rebuild_reconnect_ui).run_if(resource_exists::<CouchFonts>),
            )
                .chain()
                .in_set(JoinSystems),
        );
    }
}

/// For the log (Phase 6, D): the first input in a game from a controller that isn't a
/// player, once per controller.
fn log_non_player_input(
    slots: Option<Res<PlayerSlots>>,
    request: Option<Res<JoinRequest>>,
    input: Res<CouchInput>,
    mut logged: Local<bevy::platform::collections::HashSet<PadId>>,
) {
    let Some(slots) = slots.filter(|_| request.is_none()) else { return };
    for id in input.pad_ids() {
        if slots.slots.contains(&Some(id)) || logged.contains(&id) {
            continue;
        }
        if input.device(id).is_some_and(|d| d.any_input()) {
            logged.insert(id);
            info!("input from {id:?}, which isn't a player (players: {:?})", slots.slots);
        }
    }
}

#[derive(Component)]
struct JoinRoot;

/// The join screen's scaled panel (inside [`JoinRoot`]).
#[derive(Component)]
struct JoinPanel;

#[derive(Component)]
struct ReconnectRoot;

fn start_join(
    mut commands: Commands,
    request: Option<Res<JoinRequest>>,
    state: Option<Res<JoinState>>,
    input: Res<CouchInput>,
) {
    if let Some(r) = request
        && state.is_none()
    {
        let mut state = JoinState::new(r.min, r.max);
        if let Some(first) = r.first
            && state.max > 1
            && let Some(dev) = input.device(first)
        {
            state.apply(first, dev.family, JoinInput::Confirm);
        }
        if let (Some(first), 1) = (r.first, state.max) {
            // Single player: whoever pressed Confirm to get here is Player 1.
            commands.insert_resource(PlayerSlots { slots: vec![Some(first)] });
            commands.remove_resource::<JoinRequest>();
            commands.write_message(JoinOutcome::Ready);
            return;
        }
        commands.insert_resource(state);
        commands.remove_resource::<PlayerSlots>();
        commands.remove_resource::<ReconnectNeeded>();
    }
}

fn run_join(
    mut commands: Commands,
    input: Res<CouchInput>,
    paused: Res<CouchPaused>,
    state: Option<ResMut<JoinState>>,
    request: Option<Res<JoinRequest>>,
    mut outcome: MessageWriter<JoinOutcome>,
    mut strays: Local<bevy::platform::collections::HashSet<PadId>>,
) {
    let (Some(mut current), Some(_)) = (state, request) else { return };
    if current.is_added() {
        strays.clear();
    }
    // Drop controllers that disconnected.
    let live = input.pad_ids();
    if current.entries.iter().any(|e| !live.contains(&e.pad)) {
        current.entries.retain(|e| live.contains(&e.pad));
    }
    if paused.0 || input.menu_open_this_frame() {
        return;
    }
    // Work on a copy and store it only if something changed: a press that changes nothing
    // (Back or a direction from a controller that hasn't joined) must not redraw the screen.
    let mut state = current.clone();
    let mut finish = None;
    for id in live {
        let Some(dev) = input.device(id) else { continue };
        // For the log: a controller that presses something other than Confirm before joining.
        if !state.entries.iter().any(|e| e.pad == id)
            && !dev.just_pressed(CouchAction::Confirm)
            && dev.any_input()
            && strays.insert(id)
        {
            info!("join screen: {id:?} ({:?}) pressed a button but hasn't joined (Confirm joins)", dev.family);
        }
        let mut events = Vec::new();
        if dev.just_pressed(CouchAction::Confirm) {
            events.push(JoinInput::Confirm);
        }
        if dev.just_pressed(CouchAction::Back) {
            events.push(JoinInput::Back);
        }
        match dev.nav() {
            Some(CompassOctant::West) => events.push(JoinInput::Left),
            Some(CompassOctant::East) => events.push(JoinInput::Right),
            _ => {}
        }
        for ev in events {
            // Single-player: the first Confirm starts the game.
            if state.max == 1 && ev == JoinInput::Confirm {
                finish = Some((JoinOutcome::Ready, PlayerSlots { slots: vec![Some(id)] }));
                break;
            }
            if state.apply(id, dev.family, ev) == Step::Cancel {
                finish = Some((JoinOutcome::Cancelled, PlayerSlots::default()));
                break;
            }
        }
        if finish.is_some() {
            break;
        }
    }
    current.set_if_neq(state.clone());
    if finish.is_none() && state.can_start() {
        finish = Some((JoinOutcome::Ready, state.slots()));
    }
    if let Some((result, slots)) = finish {
        if result == JoinOutcome::Ready {
            info!("players ready: {:?}", slots.slots);
            commands.insert_resource(slots);
        }
        commands.remove_resource::<JoinRequest>();
        commands.remove_resource::<JoinState>();
        outcome.write(result);
    }
}

fn watch_disconnects(
    mut commands: Commands,
    input: Res<CouchInput>,
    slots: Option<Res<PlayerSlots>>,
    request: Option<Res<JoinRequest>>,
    missing: Option<ResMut<ReconnectNeeded>>,
) {
    let (Some(slots), None) = (slots, request) else { return };
    let live = input.pad_ids();
    let gone: Vec<usize> = slots.players().filter(|(_, p)| !live.contains(p)).map(|(i, _)| i).collect();
    if gone.is_empty() {
        return;
    }
    let mut slots_now = slots.clone();
    for i in &gone {
        warn!("player {} controller disconnected", i + 1);
        slots_now.slots[*i] = None;
    }
    commands.insert_resource(slots_now);
    match missing {
        Some(mut m) => {
            m.slots.extend(gone);
            m.slots.sort_unstable();
            m.slots.dedup();
        }
        None => commands.insert_resource(ReconnectNeeded { slots: gone }),
    }
}

fn run_reconnect(
    mut commands: Commands,
    input: Res<CouchInput>,
    paused: Res<CouchPaused>,
    slots: Option<ResMut<PlayerSlots>>,
    missing: Option<ResMut<ReconnectNeeded>>,
) {
    let (Some(mut slots), Some(mut missing)) = (slots, missing) else { return };
    if paused.0 || input.menu_open_this_frame() {
        return;
    }
    for id in input.pad_ids() {
        if missing.slots.is_empty() {
            break;
        }
        let taken = slots.slots.contains(&Some(id));
        if !taken && input.device(id).is_some_and(|d| d.just_pressed(CouchAction::Confirm)) {
            let slot = missing.slots.remove(0);
            info!("player {} continues on {id:?}", slot + 1);
            slots.slots[slot] = Some(id);
        }
    }
    if missing.slots.is_empty() {
        commands.remove_resource::<ReconnectNeeded>();
    }
}

fn update_gate(
    mut gate: ResMut<GameplayGate>,
    request: Option<Res<JoinRequest>>,
    missing: Option<Res<ReconnectNeeded>>,
) {
    gate.set("join", request.is_some());
    gate.set("reconnect", missing.is_some_and(|m| !m.slots.is_empty()));
}

// ---------------------------------------------------------------------------------------
// UI

fn rebuild_join_ui(
    mut commands: Commands,
    state: Option<Res<JoinState>>,
    roots: Query<Entity, With<JoinRoot>>,
    panels: Query<(&UiTransform, &Visibility), With<JoinPanel>>,
    fonts: Res<CouchFonts>,
) {
    let Some(state) = state.filter(|s| s.max > 1) else {
        for r in &roots {
            commands.entity(r).despawn();
        }
        return;
    };
    if !state.is_changed() && !roots.is_empty() {
        return;
    }
    // The new panel starts at the scale (and visibility) of the one it replaces, so it is
    // never drawn for a frame at full size (four players are wider than a 1080p screen). On
    // first open, or while the panel it replaces is still waiting to be measured, it stays
    // hidden until measured.
    let previous = panels.iter().next().map(|(t, v)| (t.scale, *v));
    for r in &roots {
        commands.entity(r).despawn();
    }

    let columns: Vec<_> = state
        .columns()
        .into_iter()
        .map(|col| {
            let (title, color) = match col {
                Column::Tray => ("Not playing".to_string(), theme::TEXT_DIM),
                Column::Slot(s) => (format!("PLAYER {}", s + 1), player_color(s)),
            };
            let cards: Vec<_> = state.entries.iter().filter(|e| e.column == col).map(|e| card(e, col)).collect();
            let empty_hint = match col {
                Column::Tray if state.entries.is_empty() => Some("Press Confirm to join".to_string()),
                Column::Slot(_) if cards.is_empty() => Some("Empty".to_string()),
                _ => None,
            };
            (
                Node {
                    width: px(if col == Column::Tray { 400 } else { 440 }),
                    min_height: px(460),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(18),
                    padding: UiRect::all(px(24)),
                    border: UiRect::all(px(4)),
                    border_radius: BorderRadius::all(px(22)),
                    ..default()
                },
                BackgroundColor(if col == Column::Tray { Color::srgba(1.0, 1.0, 1.0, 0.04) } else { theme::BG_ITEM }),
                BorderColor::all(if col == Column::Tray { Color::NONE } else { color.with_alpha(0.7) }),
                Children::spawn((
                    Spawn(bold_text(title, theme::FONT_BODY + 4.0, color, &fonts)),
                    SpawnIter(cards.into_iter()),
                    SpawnIter(empty_hint.into_iter().map(|h| text(h, theme::FONT_MIN, theme::TEXT_DIM))),
                )),
            )
        })
        .collect();

    let status = if state.entries.is_empty() {
        "Every player: press Confirm on your controller".to_string()
    } else if state.entries.iter().any(|e| e.column == Column::Tray) {
        "Move left or right to pick a player".to_string()
    } else if state.entries.iter().filter(|e| matches!(e.column, Column::Slot(_))).count() < state.min {
        format!("Waiting for at least {} players", state.min)
    } else {
        "Press Confirm when you're ready".to_string()
    };

    commands.spawn((
        JoinRoot,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.05, 0.72)),
        GlobalZIndex(50),
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(30),
                flex_shrink: 0.0,
                ..default()
            },
            FitToScreen::default(),
            JoinPanel,
            UiTransform { scale: previous.map_or(Vec2::ONE, |(scale, _)| scale), ..default() },
            previous.map_or(Visibility::Hidden, |(_, visibility)| visibility),
            HideUntilFitted,
            Children::spawn((
                Spawn(bold_text("Who's playing?", theme::FONT_TITLE, theme::TEXT, &fonts)),
                Spawn((
                    Node { column_gap: px(28), align_items: AlignItems::Stretch, ..default() },
                    Children::spawn(SpawnIter(columns.into_iter())),
                )),
                Spawn(text(status, theme::FONT_BODY, theme::ACCENT)),
                Spawn(hint_bar(&[(CouchAction::Confirm, "Join / Ready"), (CouchAction::Back, "Back / Leave")])),
            )),
        ))),
    ));
}

fn card(e: &Entry, col: Column) -> impl Bundle {
    let border = match col {
        Column::Slot(s) => player_color(s),
        Column::Tray => theme::TEXT_DIM,
    };
    let status = if e.ready {
        "READY"
    } else if col == Column::Tray {
        "Move left or right"
    } else {
        "to get ready"
    };
    (
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(10),
            padding: UiRect::all(px(16)),
            border: UiRect::all(px(if e.ready { 6 } else { 3 })),
            border_radius: BorderRadius::all(px(16)),
            ..default()
        },
        BackgroundColor(if e.ready { border.with_alpha(0.28) } else { theme::BG_PANEL }),
        BorderColor::all(border),
        Children::spawn((
            Spawn(text(device_label(e.pad, e.family), theme::FONT_BODY, theme::TEXT)),
            Spawn((
                Node { column_gap: px(10), align_items: AlignItems::Center, ..default() },
                Children::spawn((
                    SpawnIter(
                        (!e.ready && col != Column::Tray)
                            .then_some((ButtonGlyph(CouchAction::Confirm), GlyphFamilyOverride(e.family)))
                            .into_iter(),
                    ),
                    Spawn(text(status, theme::FONT_MIN, if e.ready { theme::TEXT } else { theme::TEXT_DIM })),
                )),
            )),
        )),
    )
}

fn rebuild_reconnect_ui(
    mut commands: Commands,
    missing: Option<Res<ReconnectNeeded>>,
    roots: Query<Entity, With<ReconnectRoot>>,
    fonts: Res<CouchFonts>,
) {
    let Some(missing) = missing.filter(|m| !m.slots.is_empty()) else {
        for r in &roots {
            commands.entity(r).despawn();
        }
        return;
    };
    if !missing.is_changed() && !roots.is_empty() {
        return;
    }
    for r in &roots {
        commands.entity(r).despawn();
    }
    let slot = missing.slots[0];
    commands.spawn((
        ReconnectRoot,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.05, 0.7)),
        GlobalZIndex(60),
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(22),
                padding: UiRect::all(px(48)),
                border: UiRect::all(px(4)),
                border_radius: BorderRadius::all(px(24)),
                ..default()
            },
            BackgroundColor(theme::BG_PANEL),
            BorderColor::all(player_color(slot)),
            Children::spawn((
                Spawn(bold_text(
                    format!("Player {}'s controller disconnected", slot + 1),
                    theme::FONT_TITLE - 8.0,
                    player_color(slot),
                    &fonts,
                )),
                Spawn(text("Turn it back on, or use any free controller:", theme::FONT_BODY, theme::TEXT)),
                Spawn(hint_bar(&[(CouchAction::Confirm, "Continue as this player")])),
            )),
        ))),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(n: u32) -> PadId {
        PadId::Gamepad(Entity::from_raw_u32(n).unwrap())
    }
    const PS: ControllerFamily = ControllerFamily::PlayStation;
    const NS: ControllerFamily = ControllerFamily::Nintendo;

    #[test]
    fn two_players_pick_sides_and_ready_up() {
        let mut s = JoinState::new(1, 2);
        assert_eq!(s.columns(), vec![Column::Slot(0), Column::Tray, Column::Slot(1)]);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(2), NS, JoinInput::Confirm);
        assert!(!s.can_start(), "both still in the middle");
        s.apply(pad(1), PS, JoinInput::Right); // DualSense → Player 2
        s.apply(pad(2), NS, JoinInput::Left); // Switch Pro → Player 1
        s.apply(pad(1), PS, JoinInput::Confirm);
        assert!(!s.can_start(), "player 1 not ready");
        s.apply(pad(2), NS, JoinInput::Confirm);
        assert!(s.can_start());
        assert_eq!(s.slots().slots, vec![Some(pad(2)), Some(pad(1))]);
    }

    #[test]
    fn a_slot_holds_one_controller() {
        let mut s = JoinState::new(1, 2);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(2), NS, JoinInput::Confirm);
        s.apply(pad(1), PS, JoinInput::Left);
        s.apply(pad(2), NS, JoinInput::Left); // blocked: player 1 is taken
        assert_eq!(s.entries[1].column, Column::Tray);
        s.apply(pad(2), NS, JoinInput::Right);
        assert_eq!(s.entries[1].column, Column::Slot(1));
    }

    #[test]
    fn back_unreadies_then_returns_then_leaves_then_cancels() {
        let mut s = JoinState::new(1, 2);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(1), PS, JoinInput::Confirm); // shortcut: takes the first free side
        assert_eq!(s.entries[0].column, Column::Slot(0));
        s.apply(pad(1), PS, JoinInput::Confirm);
        assert!(s.entries[0].ready);
        s.apply(pad(1), PS, JoinInput::Left); // ready players can't move
        assert_eq!(s.entries[0].column, Column::Slot(0));
        s.apply(pad(1), PS, JoinInput::Back);
        assert!(!s.entries[0].ready);
        s.apply(pad(1), PS, JoinInput::Back);
        assert_eq!(s.entries[0].column, Column::Tray);
        assert_eq!(s.apply(pad(1), PS, JoinInput::Back), Step::Continue);
        assert!(s.entries.is_empty());
        assert_eq!(s.apply(pad(1), PS, JoinInput::Back), Step::Cancel);
    }

    #[test]
    fn minimum_players_is_enforced() {
        let mut s = JoinState::new(2, 2);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(1), PS, JoinInput::Confirm);
        assert!(!s.can_start());
    }

    #[test]
    fn four_player_layout_moves_past_taken_slots() {
        let mut s = JoinState::new(1, 4);
        assert_eq!(s.columns(), vec![Column::Slot(0), Column::Slot(1), Column::Tray, Column::Slot(2), Column::Slot(3)]);
        s.apply(pad(1), PS, JoinInput::Confirm);
        s.apply(pad(1), PS, JoinInput::Right); // → P3
        s.apply(pad(2), NS, JoinInput::Confirm);
        s.apply(pad(2), NS, JoinInput::Right); // P3 taken → P4
        assert_eq!(s.entries[1].column, Column::Slot(3));
    }
}
