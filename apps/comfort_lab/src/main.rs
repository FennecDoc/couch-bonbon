//! Comfort Lab — the Phase 1 exit demo.
//!
//! A lit 3D scene with bright, glowing objects and a TV UI that shows the live button
//! prompts for whichever controller was used last. Everything is driven by gamepad:
//!
//! - Pause (Options / + / Menu): comfort & settings menu (gamma, brightness, night dim,
//!   blue light, UI size, prompts, deadzones, accessibility flags).
//! - Confirm: camera shake (scaled to zero by "Reduce camera shake").
//! - Alt: screen flash (replaced by a gentle pulse when "Reduce flashing" is on).
//! - Hold Select: diagnostics overlay (controller ids, monitor, refresh rate).
//!
//! Flags: `--windowed` (desktop window), `--open-menu` (start with the menu open),
//! `--crash-test` (crash on purpose after the first frames, to test the launcher),
//! `--freeze-test` (stop responding after the first frames; `=hold` also simulates the
//! controller hold that closes it).

use bevy::{core_pipeline::tonemapping::Tonemapping, post_process::bloom::Bloom, prelude::*};
use couch_core::{
    glyphs::ButtonGlyph,
    prelude::*,
    ui::{bold_text, hint_bar, text},
};

fn main() {
    let mut app = couch_app(CouchAppConfig::new("Comfort Lab", "comfort_lab"));
    if std::env::args().any(|a| a == "--open-menu") {
        app.insert_resource(CouchPaused(true));
    }
    // Comfort Lab is the test room: its menu also offers a crash test (Phase 4) and a freeze
    // test (Phase 5), so the launcher's notices can be checked on the TV.
    app.insert_resource(couch_core::MenuConfig { crash_test: true, ..default() });
    app.insert_resource(ClearColor(Color::srgb(0.02, 0.025, 0.05)))
        .init_resource::<Effects>()
        .add_systems(Startup, setup_scene)
        .add_systems(Startup, setup_ui.run_if(|| !photo_mode()))
        .add_systems(Update, (spin, trigger_effects, apply_shake, apply_flash, update_controller_label))
        .run();
}

/// Debug builds: `COMFORT_LAB_PHOTO=1` hides the UI (package art is made from the scene).
fn photo_mode() -> bool {
    cfg!(debug_assertions) && std::env::var("COMFORT_LAB_PHOTO").is_ok_and(|v| v == "1")
}

#[derive(Component)]
struct Spin(f32);

#[derive(Component)]
struct MainCamera {
    base: Transform,
}

#[derive(Component)]
struct Flash;

#[derive(Component)]
struct ControllerLabel;

#[derive(Resource, Default)]
struct Effects {
    shake: f32,
    flash: f32,
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let base = Transform::from_xyz(-2.5, 3.2, 9.0).looking_at(Vec3::new(-2.5, 0.6, 0.0), Vec3::Y);
    commands.spawn((Camera3d::default(), base, MainCamera { base }, Tonemapping::TonyMcMapface, Bloom::NATURAL));

    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.2, 0.26),
            perceptual_roughness: 0.9,
            ..default()
        })),
    ));

    let palette = [
        Color::srgb(0.95, 0.35, 0.30),
        Color::srgb(0.30, 0.75, 0.95),
        Color::srgb(0.98, 0.80, 0.30),
        Color::srgb(0.45, 0.90, 0.50),
        Color::srgb(0.75, 0.45, 0.95),
    ];
    for (i, color) in palette.iter().enumerate() {
        let x = -6.0 + i as f32 * 2.2;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(1.2, 1.2, 1.2))),
            MeshMaterial3d(materials.add(StandardMaterial { base_color: *color, ..default() })),
            Transform::from_xyz(x, 0.9, -1.0 - (i % 2) as f32 * 1.5),
            Spin(0.3 + i as f32 * 0.15),
        ));
    }
    // Bright emissive objects: exercise the brightness cap and glow limit.
    for (i, emissive) in [LinearRgba::rgb(12.0, 9.0, 4.0), LinearRgba::rgb(3.0, 8.0, 14.0)].into_iter().enumerate() {
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(0.6).mesh().uv(48, 24))),
            MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::WHITE, emissive, ..default() })),
            Transform::from_xyz(-4.0 + i as f32 * 4.5, 2.6, -3.0),
        ));
    }
    commands.spawn((
        DirectionalLight { illuminance: 9_000.0, shadow_maps_enabled: true, ..default() },
        Transform::from_xyz(4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn setup_ui(mut commands: Commands, fonts: Res<CouchFonts>) {
    let actions = [
        (CouchAction::Confirm, "Confirm"),
        (CouchAction::Back, "Back"),
        (CouchAction::Alt, "Alt"),
        (CouchAction::Extra, "Extra"),
        (CouchAction::Pause, "Pause"),
        (CouchAction::Select, "Select"),
        (CouchAction::TabLeft, "Tab left"),
        (CouchAction::TabRight, "Tab right"),
    ];
    let rows: Vec<_> = actions
        .iter()
        .map(|(a, label)| {
            (
                Node { align_items: AlignItems::Center, column_gap: px(16), ..default() },
                Children::spawn((Spawn(ButtonGlyph(*a)), Spawn(text(*label, theme::FONT_BODY, theme::TEXT)))),
            )
        })
        .collect();

    commands.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::all(px(64)),
            ..default()
        },
        children![
            (
                Node { flex_direction: FlexDirection::Column, row_gap: px(18), ..default() },
                children![
                    bold_text("Comfort Lab", 64.0, theme::TEXT, &fonts),
                    (ControllerLabel, text("No controller connected", theme::FONT_BODY, theme::TEXT_DIM)),
                ]
            ),
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(14),
                    padding: UiRect::all(px(28)),
                    border_radius: BorderRadius::all(px(18)),
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.09, 0.78)),
                Children::spawn((
                    Spawn(bold_text("Button prompts", theme::FONT_BODY, theme::TEXT_DIM, &fonts)),
                    Spawn((
                        Node {
                            display: Display::Grid,
                            grid_template_columns: RepeatedGridTrack::auto(2),
                            column_gap: px(48),
                            row_gap: px(12),
                            ..default()
                        },
                        Children::spawn(SpawnIter(rows.into_iter())),
                    )),
                )),
            ),
            hint_bar(&[
                (CouchAction::Pause, "Comfort settings"),
                (CouchAction::Confirm, "Camera shake"),
                (CouchAction::Alt, "Screen flash"),
                (CouchAction::Select, "Hold: diagnostics"),
            ]),
        ],
    ));

    // Full-screen flash layer (below the menu).
    commands.spawn((
        Flash,
        GlobalZIndex(500),
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundColor(Color::NONE),
    ));
}

fn spin(time: Res<Time>, paused: Res<CouchPaused>, mut q: Query<(&Spin, &mut Transform)>) {
    if paused.0 {
        return;
    }
    for (spin, mut t) in &mut q {
        t.rotate_y(spin.0 * time.delta_secs());
    }
}

fn trigger_effects(input: Res<CouchInput>, paused: Res<CouchPaused>, mut fx: ResMut<Effects>) {
    if paused.0 {
        return;
    }
    if input.just_pressed(CouchAction::Confirm) {
        fx.shake = 1.0;
    }
    if input.just_pressed(CouchAction::Alt) {
        fx.flash = 1.0;
    }
}

fn apply_shake(
    time: Res<Time>,
    comfort: Res<Comfort>,
    mut fx: ResMut<Effects>,
    mut cam: Query<(&MainCamera, &mut Transform)>,
) {
    fx.shake = (fx.shake - time.delta_secs() * 1.8).max(0.0);
    let amp = fx.shake * fx.shake * 0.35 * comfort.camera_shake_scale();
    let t = time.elapsed_secs() * 47.0;
    for (cam, mut transform) in &mut cam {
        let offset = Vec3::new(t.sin(), (t * 1.31).cos(), 0.0) * amp;
        transform.translation = cam.base.translation + offset;
    }
}

fn apply_flash(
    time: Res<Time>,
    comfort: Res<Comfort>,
    mut fx: ResMut<Effects>,
    mut q: Query<&mut BackgroundColor, With<Flash>>,
) {
    fx.flash = (fx.flash - time.delta_secs() * 2.5).max(0.0);
    // Cooperative flag: a soft, slow tint instead of a white strobe.
    let color = if comfort.suppress_flashes() {
        Color::srgba(1.0, 0.85, 0.6, fx.flash * 0.12)
    } else {
        Color::srgba(1.0, 1.0, 1.0, fx.flash * 0.9)
    };
    for mut bg in &mut q {
        bg.0 = color;
    }
}

fn update_controller_label(input: Res<CouchInput>, mut q: Query<&mut Text, With<ControllerLabel>>) {
    if !input.is_changed() {
        return;
    }
    let label = match input.active_pad.and_then(|e| input.pads.iter().find(|p| p.entity == e)) {
        Some(pad) => format!("Controller: {}  \u{2014}  prompts: {:?}", pad.name, input.glyph_family),
        None => format!("No controller connected  \u{2014}  prompts: {:?}", input.glyph_family),
    };
    for mut text in &mut q {
        if text.0 != label {
            text.0 = label.clone();
        }
    }
}
