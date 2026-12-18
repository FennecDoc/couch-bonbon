//! TV-first UI kit: theme, fonts, focus ring, gamepad navigation, activation events,
//! modal focus scopes and a button-hint bar.
//!
//! Layout values are authored for a 1080p screen; [`crate::display`] scales them.

use bevy::{
    ecs::relationship::Relationship,
    input_focus::{
        FocusCause, InputFocus, InputFocusVisible,
        directional_navigation::{AutoNavigationConfig, DirectionalNavigationPlugin},
    },
    math::CompassOctant,
    prelude::*,
    ui::auto_directional_navigation::{AutoDirectionalNavigation, AutoDirectionalNavigator},
};

use crate::glyphs::ButtonGlyph;
use crate::input::{CouchAction, CouchInput};

pub mod theme {
    use bevy::prelude::*;

    /// Minimum text size at 1080p for 10-foot viewing.
    pub const FONT_MIN: f32 = 28.0;
    pub const FONT_BODY: f32 = 32.0;
    pub const FONT_TITLE: f32 = 52.0;
    pub const GLYPH_SIZE: f32 = 44.0;
    pub const GLYPH_FONT: f32 = 26.0;

    pub const BG_PANEL: Color = Color::srgba(0.06, 0.07, 0.10, 0.94);
    pub const BG_ITEM: Color = Color::srgb(0.13, 0.15, 0.20);
    pub const BG_ITEM_FOCUSED: Color = Color::srgb(0.20, 0.23, 0.32);
    pub const ACCENT: Color = Color::srgb(1.0, 0.72, 0.25);
    pub const TEXT: Color = Color::srgb(0.96, 0.96, 0.98);
    pub const TEXT_DIM: Color = Color::srgb(0.70, 0.72, 0.78);
    pub const GLYPH_BG: Color = Color::srgb(0.22, 0.24, 0.30);
    pub const FOCUS_BORDER: f32 = 4.0;
    pub const FOCUS_SCALE: f32 = 1.04;
}

/// Bold variant of the platform font. The regular weight replaces Bevy's default font,
/// so plain `TextFont::default()` already uses it.
#[derive(Resource, Clone)]
pub struct CouchFonts {
    pub regular: Handle<Font>,
    pub bold: Handle<Font>,
}

pub(crate) fn install_fonts(app: &mut App) {
    let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
    let regular_font = Font::from_bytes(include_bytes!("../assets/fonts/AtkinsonHyperlegible-Regular.otf").to_vec());
    let regular = Handle::<Font>::default();
    if fonts.insert(regular.id(), regular_font).is_err() {
        warn!("could not install the default UI font");
    }
    let bold = fonts.add(Font::from_bytes(include_bytes!("../assets/fonts/AtkinsonHyperlegible-Bold.otf").to_vec()));
    app.insert_resource(CouchFonts { regular, bold });
}

/// Something the focus ring can land on. Requires a sized `Node`.
#[derive(Component, Clone, Copy, Debug, Default)]
#[require(Node, BorderColor, UiTransform)]
pub struct Focusable;

/// Focus this entity when it appears (if nothing in scope is focused).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DefaultFocus;

/// Initial-focus priority among focusables without [`DefaultFocus`]: lower wins.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct FocusOrder(pub i32);

/// Fired on a focused [`Focusable`] when Confirm is pressed.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct Activate {
    pub entity: Entity,
}

/// Fired on a focused [`Focusable`] with [`Adjustable`] when Left/Right is pressed.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct Adjust {
    pub entity: Entity,
    /// -1 for left, +1 for right.
    pub delta: i32,
}

/// Marks a focusable that consumes Left/Right (sliders, option pickers) instead of navigating.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Adjustable;

/// System set containing UI navigation/activation (runs in `PreUpdate`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct UiNavSystems;

/// While set, navigation is confined to descendants of this entity (menus, dialogs).
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct ModalScope(pub Option<Entity>);

pub(crate) struct UiKitPlugin;

impl Plugin for UiKitPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DirectionalNavigationPlugin>() {
            app.add_plugins(DirectionalNavigationPlugin);
        }
        app.insert_resource(InputFocusVisible(true))
            .insert_resource(AutoNavigationConfig {
                min_alignment_factor: 0.1,
                max_search_distance: None,
                prefer_aligned: true,
            })
            .init_resource::<ModalScope>()
            .add_systems(
                PreUpdate,
                (sync_nav_scope, ensure_focus, navigate_and_activate)
                    .chain()
                    .in_set(UiNavSystems)
                    .after(crate::CouchSystems::Input),
            )
            .add_systems(Update, (style_focus, fit_to_screen, keep_focus_in_view));
    }
}

fn in_scope(entity: Entity, scope: Option<Entity>, parents: &Query<&ChildOf>) -> bool {
    let Some(root) = scope else { return true };
    let mut current = entity;
    loop {
        if current == root {
            return true;
        }
        match parents.get(current) {
            Ok(p) => current = p.get(),
            Err(_) => return false,
        }
    }
}

/// Only focusables inside the modal scope take part in automatic navigation.
fn sync_nav_scope(
    mut commands: Commands,
    scope: Res<ModalScope>,
    added: Query<(), Added<Focusable>>,
    focusables: Query<(Entity, Has<AutoDirectionalNavigation>), With<Focusable>>,
    parents: Query<&ChildOf>,
) {
    if !scope.is_changed() && added.is_empty() {
        return;
    }
    for (entity, has_nav) in &focusables {
        let want = in_scope(entity, scope.0, &parents);
        if want && !has_nav {
            commands.entity(entity).insert(AutoDirectionalNavigation::default());
        } else if !want && has_nav {
            commands.entity(entity).remove::<AutoDirectionalNavigation>();
        }
    }
}

/// Keep focus on a visible focusable inside the current scope.
fn ensure_focus(
    mut focus: ResMut<InputFocus>,
    scope: Res<ModalScope>,
    focusables: Query<(Entity, &InheritedVisibility, Has<DefaultFocus>, Option<&FocusOrder>), With<Focusable>>,
    parents: Query<&ChildOf>,
) {
    let valid = focus
        .get()
        .is_some_and(|e| focusables.get(e).is_ok_and(|(_, vis, _, _)| vis.get()) && in_scope(e, scope.0, &parents));
    if valid {
        return;
    }
    // Prefer DefaultFocus, then FocusOrder, then spawn order.
    let best = focusables
        .iter()
        .filter(|(e, vis, _, _)| vis.get() && in_scope(*e, scope.0, &parents))
        .min_by_key(|(e, _, d, o)| (!*d, o.map_or(0, |o| o.0), e.index()));
    match best {
        Some((e, ..)) => focus.set(e, FocusCause::Navigated),
        None => {
            if focus.get().is_some() {
                focus.clear();
            }
        }
    }
}

fn navigate_and_activate(
    mut commands: Commands,
    mut input: ResMut<CouchInput>,
    mut navigator: AutoDirectionalNavigator,
    adjustable: Query<(), With<Adjustable>>,
) {
    let focused = navigator.input_focus();
    if let Some(dir) = input.nav() {
        let horizontal = matches!(dir, CompassOctant::East | CompassOctant::West);
        if let Some(entity) = focused.filter(|e| horizontal && adjustable.contains(*e)) {
            commands.trigger(Adjust { entity, delta: if dir == CompassOctant::East { 1 } else { -1 } });
            input.consume_nav();
        } else if navigator.navigate(dir).is_ok() {
            input.consume_nav();
        }
    }
    // Shoulder buttons always move horizontally, so focus can leave adjustable rows
    // (e.g. switch between menu columns).
    for (action, dir) in [(CouchAction::TabLeft, CompassOctant::West), (CouchAction::TabRight, CompassOctant::East)] {
        if focused.is_some() && input.just_pressed(action) && navigator.navigate(dir).is_ok() {
            input.consume(action);
        }
    }
    if let Some(entity) = focused
        && input.just_pressed(CouchAction::Confirm)
    {
        commands.trigger(Activate { entity });
        input.consume(CouchAction::Confirm);
    }
}

/// A vertical list that scrolls to keep the focused row in view (Phase 8: the launcher's
/// folder browser). Put it on a node with `overflow: Overflow::scroll_y()` and a limited
/// height; its focusable rows can be any depth inside it.
#[derive(Component, Clone, Copy, Debug, Default)]
#[require(ScrollPosition)]
pub struct ScrollIntoView;

/// Space kept above and below the focused row, in layout pixels.
const SCROLL_MARGIN: f32 = 24.0;

/// New scroll offset (layout pixels) that brings a row into view, scrolling as little as
/// possible. `row_top`/`row_bottom` are relative to the list's visible top, in layout pixels.
pub fn scroll_to_show(scroll: f32, row_top: f32, row_bottom: f32, view_height: f32) -> f32 {
    if row_top < SCROLL_MARGIN {
        (scroll + row_top - SCROLL_MARGIN).max(0.0)
    } else if row_bottom > view_height - SCROLL_MARGIN {
        scroll + row_bottom - (view_height - SCROLL_MARGIN)
    } else {
        scroll
    }
}

fn keep_focus_in_view(
    focus: Res<InputFocus>,
    parents: Query<&ChildOf>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut lists: Query<(&mut ScrollPosition, &ComputedNode, &UiGlobalTransform), With<ScrollIntoView>>,
) {
    let Some(focused) = focus.get() else { return };
    let Ok((row, row_t)) = nodes.get(focused) else { return };
    let mut current = focused;
    let list = loop {
        let Ok(parent) = parents.get(current) else { return };
        current = parent.get();
        if lists.contains(current) {
            break current;
        }
    };
    let Ok((mut scroll, view, view_t)) = lists.get_mut(list) else { return };
    if view.size.y <= 0.0 || row.size.y <= 0.0 {
        return;
    }
    // Screen pixels include any scaling above (FitToScreen); convert to layout pixels.
    let (scale, _, view_center) = view_t.to_scale_angle_translation();
    let to_layout = view.inverse_scale_factor / scale.y.max(1e-3);
    let row_center = row_t.to_scale_angle_translation().2;
    let view_h = view.size.y * view.inverse_scale_factor;
    let row_h = row.size.y * row.inverse_scale_factor;
    let top = (row_center.y - view_center.y) * to_layout + view_h / 2.0 - row_h / 2.0;
    let want = scroll_to_show(scroll.y, top, top + row_h, view_h);
    if (want - scroll.y).abs() > 0.5 {
        scroll.y = want;
    }
}

/// Set by an app that idles at a low update rate (the launcher's calm mode, Phase 7): the
/// focus ring stops pulsing and holds its full colour, so nothing on screen changes and
/// there is nothing to redraw.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiCalm(pub bool);

/// Animated focus ring: accent border with a gentle pulse and a scale pop.
fn style_focus(
    focus: Res<InputFocus>,
    time: Res<Time<Real>>,
    calm: Option<Res<UiCalm>>,
    mut q: Query<(Entity, &mut BorderColor, &mut UiTransform, Option<&mut BackgroundColor>), With<Focusable>>,
) {
    let pulse = if calm.is_some_and(|c| c.0) { 1.0 } else { 0.75 + 0.25 * (time.elapsed_secs() * 4.0).sin() };
    let dt = time.delta_secs();
    for (entity, mut border, mut transform, bg) in &mut q {
        let focused = focus.get() == Some(entity);
        let target_scale = if focused { theme::FOCUS_SCALE } else { 1.0 };
        let s = transform.scale.x + (target_scale - transform.scale.x) * (1.0 - (-dt * 18.0).exp());
        if (transform.scale.x - s).abs() > 1e-4 {
            transform.scale = Vec2::splat(s);
        }
        let color = if focused { theme::ACCENT.with_alpha(pulse) } else { Color::NONE };
        let want = BorderColor::all(color);
        if *border != want {
            *border = want;
        }
        if let Some(mut bg) = bg {
            let want = if focused { theme::BG_ITEM_FOCUSED } else { theme::BG_ITEM };
            if bg.0 != want && (bg.0 == theme::BG_ITEM || bg.0 == theme::BG_ITEM_FOCUSED) {
                bg.0 = want;
            }
        }
    }
}

/// Uniformly shrink this node (via `UiTransform` scale) so it never exceeds `margin`
/// (fraction) of the window, e.g. menus at large "Text & UI size" settings.
/// Use on a centred, non-shrinking panel.
#[derive(Component, Clone, Copy, Debug)]
#[require(UiTransform)]
pub struct FitToScreen {
    pub margin: f32,
}

impl Default for FitToScreen {
    fn default() -> Self {
        Self { margin: 0.94 }
    }
}

/// Keeps a new [`FitToScreen`] panel hidden until it has been measured and scaled, so it is
/// never drawn for a frame at full size (spilling off the screen): spawn the panel with
/// `Visibility::Hidden` and this marker, and it is shown once scaled. A panel that replaces
/// one already on screen can instead start visible at that panel's scale (`UiTransform`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HideUntilFitted;

/// Scale factor that fits `content` inside `margin * available` (never enlarges).
pub fn fit_scale(content: Vec2, available: Vec2, margin: f32) -> f32 {
    if content.x <= 0.0 || content.y <= 0.0 {
        return 1.0;
    }
    (available.x * margin / content.x).min(available.y * margin / content.y).min(1.0)
}

fn fit_to_screen(
    mut commands: Commands,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut q: Query<(
        Entity,
        &FitToScreen,
        &ComputedNode,
        &mut UiTransform,
        Option<&mut Visibility>,
        Has<HideUntilFitted>,
    )>,
) {
    let Ok(window) = window.single() else { return };
    let available = Vec2::new(window.resolution.physical_width() as f32, window.resolution.physical_height() as f32);
    for (entity, fit, computed, mut transform, visibility, waiting) in &mut q {
        if computed.size.x <= 0.0 || computed.size.y <= 0.0 {
            continue; // not measured yet (spawned this frame)
        }
        let s = fit_scale(computed.size, available, fit.margin);
        if (transform.scale.x - s).abs() > 1e-3 {
            transform.scale = Vec2::splat(s);
        }
        if waiting {
            if let Some(mut v) = visibility {
                *v = Visibility::Inherited;
            }
            commands.entity(entity).remove::<HideUntilFitted>();
        }
    }
}

// ---------- widget helpers ----------

/// Standard node for a focusable row/button.
pub fn item_node() -> Node {
    Node {
        padding: UiRect::axes(px(28), px(14)),
        border: UiRect::all(px(theme::FOCUS_BORDER)),
        border_radius: BorderRadius::all(px(14)),
        align_items: AlignItems::Center,
        column_gap: px(24),
        min_height: px(72),
        ..default()
    }
}

pub fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(value), TextFont { font_size: FontSize::Px(size.max(theme::FONT_MIN)), ..default() }, TextColor(color))
}

pub fn bold_text(value: impl Into<String>, size: f32, color: Color, fonts: &CouchFonts) -> impl Bundle {
    (
        Text::new(value),
        TextFont { font: fonts.bold.clone().into(), font_size: FontSize::Px(size.max(theme::FONT_MIN)), ..default() },
        TextColor(color),
    )
}

/// A row of button prompts, e.g. `[Confirm] Select  [Back] Back`.
/// An empty label groups that glyph with the next hint (`[L1][R1] Switch column`).
pub fn hint_bar(hints: &[(CouchAction, &str)]) -> impl Bundle {
    let children: Vec<_> = hints
        .iter()
        .map(|(action, label)| {
            let grouped = label.is_empty();
            (
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(10),
                    // Pull the next hint close (bar gap is 36).
                    margin: UiRect::right(px(if grouped { -28.0 } else { 0.0 })),
                    ..default()
                },
                Children::spawn((
                    Spawn(ButtonGlyph(*action)),
                    Spawn((
                        text(*label, theme::FONT_MIN, theme::TEXT_DIM),
                        TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                        if grouped { Node { display: Display::None, ..default() } } else { Node::default() },
                    )),
                )),
            )
        })
        .collect();
    (
        Node {
            column_gap: px(36),
            row_gap: px(12),
            align_items: AlignItems::Center,
            flex_wrap: FlexWrap::Wrap,
            ..default()
        },
        Children::spawn(SpawnIter(children.into_iter())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_shows_the_row_and_moves_as_little_as_possible() {
        // Visible already: no change.
        assert_eq!(scroll_to_show(100.0, 200.0, 272.0, 600.0), 100.0);
        // Below the bottom: scroll down just enough (plus the margin).
        assert_eq!(scroll_to_show(0.0, 560.0, 632.0, 600.0), 632.0 - 576.0);
        // Above the top: scroll up, never past the start.
        assert_eq!(scroll_to_show(300.0, -72.0, 0.0, 600.0), 300.0 - 96.0);
        assert_eq!(scroll_to_show(10.0, -72.0, 0.0, 600.0), 0.0);
    }

    #[test]
    fn fit_scale_only_shrinks() {
        assert_eq!(fit_scale(Vec2::new(100.0, 100.0), Vec2::new(1920.0, 1080.0), 0.94), 1.0);
        let s = fit_scale(Vec2::new(2625.0, 1580.0), Vec2::new(1920.0, 1080.0), 0.94);
        assert!(s * 2625.0 <= 1920.0 * 0.94 + 0.01 && s * 1580.0 <= 1080.0 * 0.94 + 0.01);
        assert_eq!(fit_scale(Vec2::ZERO, Vec2::new(1920.0, 1080.0), 0.94), 1.0);
    }
}
