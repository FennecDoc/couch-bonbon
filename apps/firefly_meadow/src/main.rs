//! Firefly Meadow — the Phase 5 2D example game (see `docs/plans/phase-5.md`).
//!
//! An original, calm co-op game for 1–4 players: at night in a meadow each player steers a
//! glowing lantern with the left stick; fireflies drift on slow paths and are caught into a
//! shared jar when a lantern comes close. Gusts of wind scatter the fireflies near them.
//! A round lasts 90 seconds; the jar's count is the score. Nobody loses, nothing flashes.
//!
//! It exists to prove that a 2D game (`Camera2d`) gets everything the 3D games get from
//! `couch_core`: TV fullscreen and UI scaling, button prompts, the pause menu, the comfort
//! filters, saves and packaging.

mod sim;

use bevy::{camera::ScalingMode, prelude::*};
use couch_core::{
    join::{JoinOutcome, JoinRequest, PlayerSlots, ReconnectNeeded, device_label, player_color},
    prelude::*,
    ui::{bold_text, hint_bar, text},
};

use sim::{Field, Firefly, Gust, Lantern, Records, Rng};

#[derive(States, Default, Clone, Copy, Eq, PartialEq, Hash, Debug)]
enum AppState {
    /// One frame, so `Startup` (records, meadow) is done before the title shows.
    #[default]
    Loading,
    Title,
    Joining,
    Countdown,
    Playing,
    Results,
}

const COUNTDOWN_SECS: f32 = 3.0;
const SKY: Color = Color::srgb(0.025, 0.035, 0.08);
const FIREFLY_COLOR: Color = Color::srgb(1.0, 0.92, 0.45);
/// At most this many gusts on screen (visual pool size).
const MAX_GUSTS: usize = 3;

fn main() {
    let mut app = couch_app(CouchAppConfig::new("Firefly Meadow", "firefly_meadow"));
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    app.insert_resource(ClearColor(SKY))
        .insert_resource(GameRng(Rng::new(seed)))
        .init_state::<AppState>()
        .add_systems(Startup, (spawn_camera, spawn_meadow, load_records))
        .add_systems(Update, finish_loading.run_if(in_state(AppState::Loading)))
        .add_systems(OnEnter(AppState::Title), (leave_game, spawn_title))
        .add_systems(Update, title_input.run_if(in_state(AppState::Title)).run_if(not_paused))
        .add_systems(Update, join_result.run_if(in_state(AppState::Joining)))
        .add_systems(OnEnter(AppState::Countdown), (start_round, spawn_hud).chain())
        .add_systems(Update, run_countdown.run_if(in_state(AppState::Countdown)).run_if(game_running))
        .add_systems(
            Update,
            (steer_lanterns, drift_and_catch, run_clock)
                .chain()
                .run_if(in_state(AppState::Playing))
                .run_if(game_running),
        )
        .add_systems(OnEnter(AppState::Results), (finish_round, spawn_results).chain())
        .add_systems(Update, results_input.run_if(in_state(AppState::Results)).run_if(not_paused))
        // A player who reconnects with another controller: show its name on their chip.
        .add_systems(
            Update,
            spawn_hud
                .run_if(resource_exists_and_changed::<PlayerSlots>)
                .run_if(in_state(AppState::Countdown).or_else(in_state(AppState::Playing))),
        )
        .add_systems(Update, (sway_grass, sync_visuals, update_hud, photo_mode));
    app.run();
}

// ---------------------------------------------------------------------------------------
// Resources and components

#[derive(Resource)]
struct GameRng(Rng);

#[derive(Resource, Default)]
struct SavedRecords(Records);

/// A firefly in flight, or a gap waiting for a new one.
enum FlySlot {
    Flying(Firefly),
    Waiting(f32),
}

struct LanternState {
    /// Player index; the controller is looked up in [`PlayerSlots`] each frame, so a player
    /// who reconnects with another controller keeps their lantern.
    slot: usize,
    lantern: Lantern,
    caught: u32,
}

/// The round in progress.
#[derive(Resource)]
struct Meadow {
    /// Where lanterns and fireflies may go; leaves room for the HUD at this text size.
    field: Field,
    lanterns: Vec<LanternState>,
    flies: Vec<FlySlot>,
    gusts: Vec<Gust>,
    gust_timer: f32,
    time_left: f32,
    countdown: f32,
    jar: u32,
    new_best: bool,
}

#[derive(Component)]
struct LanternVisual(usize);
#[derive(Component)]
struct FlyVisual(usize);
#[derive(Component)]
struct FlyGlow(usize);
#[derive(Component)]
struct GustVisual(usize);
#[derive(Component)]
struct Blade {
    phase: f32,
    base: f32,
}

#[derive(Component)]
struct HudRoot;
#[derive(Component)]
struct JarText;
#[derive(Component)]
struct TimerText;
#[derive(Component)]
struct CountdownText;
#[derive(Component)]
struct CaughtText(usize);

/// Gameplay advances only when not paused and nobody needs to reconnect.
fn game_running(paused: Res<CouchPaused>, missing: Option<Res<ReconnectNeeded>>) -> bool {
    !paused.0 && missing.is_none_or(|m| m.slots.is_empty())
}

/// Menu screens take input only on frames that did not start with the pause menu open.
fn not_paused(paused: Res<CouchPaused>, input: Res<CouchInput>) -> bool {
    !paused.0 && !input.menu_open_this_frame()
}

// ---------------------------------------------------------------------------------------
// Setup

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin { min_width: 1920.0, min_height: 1080.0 },
            ..OrthographicProjection::default_2d()
        }),
    ));
}

/// The meadow itself: moon, grass and the (hidden until used) shapes for the round.
fn spawn_meadow(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ColorMaterial>>,
    mut rng: ResMut<GameRng>,
) {
    let rng = &mut rng.0;
    // Moon, low and soft, top right.
    commands.spawn((
        Mesh2d(meshes.add(Circle::new(140.0))),
        MeshMaterial2d(mats.add(Color::srgba(0.85, 0.88, 1.0, 0.012))),
        Transform::from_xyz(560.0, 240.0, -3.0),
    ));
    commands.spawn((
        Mesh2d(meshes.add(Circle::new(62.0))),
        MeshMaterial2d(mats.add(Color::srgb(0.78, 0.80, 0.88))),
        Transform::from_xyz(560.0, 240.0, -2.9),
    ));
    // Ground band and grass blades.
    commands.spawn((
        Mesh2d(meshes.add(Rectangle::new(2400.0, 420.0))),
        MeshMaterial2d(mats.add(Color::srgb(0.03, 0.07, 0.06))),
        Transform::from_xyz(0.0, -420.0, -2.0),
    ));
    // Anchored at its foot, so it sways from the ground.
    let blade = meshes.add(Rectangle::new(6.0, 60.0).mesh().build().translated_by(Vec3::new(0.0, 30.0, 0.0)));
    let greens = [Color::srgb(0.06, 0.16, 0.10), Color::srgb(0.08, 0.20, 0.12), Color::srgb(0.05, 0.13, 0.11)];
    let green_mats: Vec<_> = greens.iter().map(|c| mats.add(*c)).collect();
    for i in 0..340 {
        let x = rng.range(-1000.0, 1000.0);
        // Mostly along the ground, a few further up the meadow.
        let y = if i % 5 == 0 { rng.range(-330.0, -150.0) } else { rng.range(-580.0, -330.0) };
        let scale = rng.range(0.6, 1.8);
        let base = rng.range(-0.15, 0.15);
        commands.spawn((
            Blade { phase: rng.range(0.0, std::f32::consts::TAU), base },
            Mesh2d(blade.clone()),
            MeshMaterial2d(green_mats[i % green_mats.len()].clone()),
            Transform::from_xyz(x, y, -1.0 + y * -0.0001).with_scale(Vec3::new(1.0, scale, 1.0)),
        ));
    }
    // Fireflies: a soft glow and a bright core each.
    let glow = meshes.add(Circle::new(34.0));
    let core = meshes.add(Circle::new(9.0));
    let glow_mat = mats.add(FIREFLY_COLOR.with_alpha(0.07));
    let core_mat = mats.add(FIREFLY_COLOR);
    for i in 0..sim::FIREFLIES {
        commands.spawn((
            FlyGlow(i),
            Mesh2d(glow.clone()),
            MeshMaterial2d(glow_mat.clone()),
            Transform::from_xyz(0.0, 0.0, 2.0),
            Visibility::Hidden,
        ));
        commands.spawn((
            FlyVisual(i),
            Mesh2d(core.clone()),
            MeshMaterial2d(core_mat.clone()),
            Transform::from_xyz(0.0, 0.0, 2.1),
            Visibility::Hidden,
        ));
    }
    // Gusts: a few long, faint streaks.
    let streak = meshes.add(Rectangle::new(320.0, 8.0));
    let streak_mat = mats.add(Color::srgba(0.75, 0.85, 0.95, 0.035));
    for i in 0..MAX_GUSTS {
        commands.spawn((GustVisual(i), Transform::from_xyz(0.0, 0.0, 1.0), Visibility::Hidden)).with_children(|g| {
            for (dx, dy) in [(-60.0, 50.0), (40.0, 0.0), (-20.0, -55.0), (110.0, 95.0), (90.0, -100.0)] {
                g.spawn((Mesh2d(streak.clone()), MeshMaterial2d(streak_mat.clone()), Transform::from_xyz(dx, dy, 0.0)));
            }
        });
    }
}

fn load_records(mut commands: Commands, store: Res<SaveStore>) {
    let records = match store.load::<Records>(sim::RECORDS_FILE) {
        Ok(l) => l.unwrap_or_default(),
        Err(e) => {
            warn!("could not read records: {e}");
            Records::default()
        }
    };
    commands.insert_resource(SavedRecords(records));
}

fn finish_loading(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Title);
}

// ---------------------------------------------------------------------------------------
// Title and joining

fn spawn_title(mut commands: Commands, fonts: Res<CouchFonts>, records: Res<SavedRecords>) {
    let best = records.0.best(1);
    commands.spawn((
        DespawnOnExit(AppState::Title),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(26),
            ..default()
        },
        Children::spawn((
            Spawn(bold_text("Firefly Meadow", 120.0, FIREFLY_COLOR, &fonts)),
            Spawn(text(
                "Catch drifting fireflies into the jar — alone or together.",
                theme::FONT_BODY + 4.0,
                theme::TEXT,
            )),
            Spawn((Node { height: px(30), ..default() },)),
            Spawn(hint_bar(&[(CouchAction::Confirm, "Play"), (CouchAction::Pause, "Settings")])),
            SpawnIter(
                (best > 0)
                    .then(|| text(format!("Fullest jar alone: {best}"), theme::FONT_BODY, theme::TEXT_DIM))
                    .into_iter(),
            ),
        )),
    ));
}

/// A device that pressed Confirm this frame.
fn confirming_device(input: &CouchInput) -> Option<PadId> {
    input.pad_ids().into_iter().find(|id| input.device(*id).is_some_and(|d| d.just_pressed(CouchAction::Confirm)))
}

fn title_input(
    mut commands: Commands,
    input: Res<CouchInput>,
    mut next: ResMut<NextState<AppState>>,
    package: Res<PackageContext>,
) {
    if let Some(pad) = confirming_device(&input) {
        let (min, max) = package.players().unwrap_or((1, 4));
        let max = (max as usize).clamp(1, 4);
        let min = (min as usize).clamp(1, max);
        commands.insert_resource(JoinRequest { first: Some(pad), ..JoinRequest::new(min, max) });
        next.set(AppState::Joining);
    }
}

fn join_result(mut outcomes: MessageReader<JoinOutcome>, mut next: ResMut<NextState<AppState>>) {
    for o in outcomes.read() {
        next.set(match o {
            JoinOutcome::Ready => AppState::Countdown,
            JoinOutcome::Cancelled => AppState::Title,
        });
    }
}

fn leave_game(mut commands: Commands, hud: Query<Entity, Or<(With<HudRoot>, With<LanternVisual>)>>) {
    for e in &hud {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<PlayerSlots>();
    commands.remove_resource::<Meadow>();
}

// ---------------------------------------------------------------------------------------
// Round

fn start_round(
    mut commands: Commands,
    slots: Res<PlayerSlots>,
    mut rng: ResMut<GameRng>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ColorMaterial>>,
    old: Query<Entity, With<LanternVisual>>,
    comfort: Res<Comfort>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let rng = &mut rng.0;
    let players: Vec<(usize, PadId)> = slots.players().collect();
    let field = Field::for_ui_scale(comfort.settings.ui_scale);
    let spots = sim::start_spots(players.len(), &field);
    let lanterns: Vec<LanternState> = players
        .iter()
        .zip(spots)
        .map(|(&(slot, _), pos)| LanternState { slot, lantern: Lantern::new(pos), caught: 0 })
        .collect();
    let glow = meshes.add(Circle::new(sim::CATCH_RADIUS + 30.0));
    let ring = meshes.add(Annulus::new(sim::CATCH_RADIUS - 6.0, sim::CATCH_RADIUS));
    let core = meshes.add(Circle::new(24.0));
    for (i, l) in lanterns.iter().enumerate() {
        let color = player_color(l.slot);
        commands
            .spawn((LanternVisual(i), Transform::from_xyz(l.lantern.pos.x, l.lantern.pos.y, 3.0), Visibility::Visible))
            .with_children(|p| {
                p.spawn((
                    Mesh2d(glow.clone()),
                    MeshMaterial2d(mats.add(Color::srgba(1.0, 0.85, 0.55, 0.035))),
                    Transform::from_xyz(0.0, 0.0, -0.2),
                ));
                p.spawn((
                    Mesh2d(ring.clone()),
                    MeshMaterial2d(mats.add(color.with_alpha(0.55))),
                    Transform::from_xyz(0.0, 0.0, -0.1),
                ));
                p.spawn((Mesh2d(core.clone()), MeshMaterial2d(mats.add(color)), Transform::default()));
            });
    }
    commands.insert_resource(Meadow {
        field,
        lanterns,
        flies: (0..sim::FIREFLIES).map(|_| FlySlot::Flying(Firefly::new(rng, &field))).collect(),
        gusts: Vec::new(),
        gust_timer: sim::GUST_EVERY * 0.6,
        time_left: round_secs(),
        countdown: COUNTDOWN_SECS,
        jar: 0,
        new_best: false,
    });
}

/// Round length; debug builds can shorten it with `FIREFLY_ROUND_SECS` (end-to-end runs).
fn round_secs() -> f32 {
    if cfg!(debug_assertions)
        && let Some(s) = std::env::var("FIREFLY_ROUND_SECS").ok().and_then(|v| v.parse::<f32>().ok())
    {
        return s.clamp(3.0, 600.0);
    }
    sim::ROUND_SECS
}

fn run_countdown(time: Res<Time>, mut meadow: ResMut<Meadow>, mut next: ResMut<NextState<AppState>>) {
    meadow.countdown -= time.delta_secs();
    if meadow.countdown <= 0.0 {
        next.set(AppState::Playing);
    }
}

fn pad_of(slots: &PlayerSlots, slot: usize) -> Option<PadId> {
    slots.slots.get(slot).copied().flatten()
}

fn steer_lanterns(time: Res<Time>, input: Res<CouchInput>, slots: Res<PlayerSlots>, mut meadow: ResMut<Meadow>) {
    let dt = time.delta_secs().min(0.1);
    let field = meadow.field;
    for l in &mut meadow.lanterns {
        let stick = pad_of(&slots, l.slot).and_then(|pad| input.player(pad)).map(|p| p.move_stick).unwrap_or_default();
        l.lantern.steer(stick, dt, &field);
    }
}

fn drift_and_catch(time: Res<Time>, mut meadow: ResMut<Meadow>, mut rng: ResMut<GameRng>) {
    let dt = time.delta_secs().min(0.1);
    let rng = &mut rng.0;
    let m = &mut *meadow;
    // Gusts come and go.
    m.gust_timer -= dt;
    if m.gust_timer <= 0.0 && m.gusts.len() < MAX_GUSTS {
        m.gusts.push(Gust::new(rng, &m.field));
        m.gust_timer = sim::GUST_EVERY * rng.range(0.7, 1.3);
    }
    for g in &mut m.gusts {
        g.advance(dt);
    }
    m.gusts.retain(|g| !g.gone());

    let mut flying: Vec<Firefly> = Vec::new();
    let mut index: Vec<usize> = Vec::new();
    for (i, slot) in m.flies.iter_mut().enumerate() {
        match slot {
            FlySlot::Waiting(t) => {
                *t -= dt;
                if *t <= 0.0 {
                    *slot = FlySlot::Flying(Firefly::new(rng, &m.field));
                }
            }
            FlySlot::Flying(f) => {
                f.drift(rng, dt, &m.field);
                f.phase += dt;
                flying.push(f.clone());
                index.push(i);
            }
        }
    }
    for g in &m.gusts {
        g.scatter(&mut flying, dt);
    }
    // Write the pushes back, then catch.
    for (f, &i) in flying.iter().zip(&index) {
        if let FlySlot::Flying(slot) = &mut m.flies[i] {
            slot.push = f.push;
        }
    }
    let lanterns: Vec<Lantern> = m.lanterns.iter().map(|l| l.lantern.clone()).collect();
    for (fi, li) in sim::catches(&lanterns, &flying) {
        m.flies[index[fi]] = FlySlot::Waiting(sim::RESPAWN_SECS);
        m.lanterns[li].caught += 1;
        m.jar += 1;
    }
}

fn run_clock(time: Res<Time>, mut meadow: ResMut<Meadow>, mut next: ResMut<NextState<AppState>>) {
    meadow.time_left -= time.delta_secs();
    if meadow.time_left <= 0.0 {
        meadow.time_left = 0.0;
        next.set(AppState::Results);
    }
}

fn finish_round(mut meadow: ResMut<Meadow>, mut records: ResMut<SavedRecords>, store: Res<SaveStore>) {
    let players = meadow.lanterns.len();
    meadow.new_best = records.0.record_round(players, meadow.jar);
    if let Err(e) = store.save(sim::RECORDS_FILE, &records.0) {
        warn!("could not save records: {e}");
    }
}

fn results_input(
    input: Res<CouchInput>,
    mut next: ResMut<NextState<AppState>>,
    mut since: Local<f32>,
    time: Res<Time>,
    state: Res<State<AppState>>,
) {
    // Ignore buttons for a moment so a last-second press doesn't skip the results.
    if state.is_changed() {
        *since = 0.0;
    }
    *since += time.delta_secs();
    if *since < 1.0 {
        return;
    }
    if input.just_pressed(CouchAction::Confirm) {
        next.set(AppState::Countdown);
    } else if input.just_pressed(CouchAction::Back) {
        next.set(AppState::Title);
    }
}

// ---------------------------------------------------------------------------------------
// Presentation

fn sway_grass(time: Res<Time>, comfort: Res<Comfort>, mut blades: Query<(&Blade, &mut Transform)>) {
    // Gentle sway; calmer still with "reduce camera shake" (less motion on screen).
    let amount = if comfort.settings.flags.reduce_camera_shake { 0.03 } else { 0.08 };
    let t = time.elapsed_secs();
    for (b, mut tf) in &mut blades {
        tf.rotation = Quat::from_rotation_z(b.base + (t * 0.9 + b.phase).sin() * amount);
    }
}

fn sync_visuals(
    meadow: Option<Res<Meadow>>,
    comfort: Res<Comfort>,
    mut lanterns: Query<(&LanternVisual, &mut Transform), (Without<FlyVisual>, Without<FlyGlow>, Without<GustVisual>)>,
    mut cores: Query<(&FlyVisual, &mut Transform, &mut Visibility), (Without<FlyGlow>, Without<GustVisual>)>,
    mut glows: Query<(&FlyGlow, &mut Transform, &mut Visibility), (Without<FlyVisual>, Without<GustVisual>)>,
    mut gusts: Query<(&GustVisual, &mut Transform, &mut Visibility), (Without<FlyVisual>, Without<FlyGlow>)>,
) {
    let Some(m) = meadow else {
        for (_, _, mut v) in &mut cores {
            v.set_if_neq(Visibility::Hidden);
        }
        for (_, _, mut v) in &mut glows {
            v.set_if_neq(Visibility::Hidden);
        }
        for (_, _, mut v) in &mut gusts {
            v.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    for (lv, mut tf) in &mut lanterns {
        if let Some(l) = m.lanterns.get(lv.0) {
            tf.translation.x = l.lantern.pos.x;
            tf.translation.y = l.lantern.pos.y;
        }
    }
    // A slow glow (period ≈ 3 s), never a flash; smaller still with "suppress flashes".
    let pulse = if comfort.settings.flags.suppress_flashes { 0.08 } else { 0.25 };
    let place = |i: usize, tf: &mut Transform, vis: &mut Mut<Visibility>, glow: bool| match m.flies.get(i) {
        Some(FlySlot::Flying(f)) => {
            tf.translation.x = f.pos.x;
            tf.translation.y = f.pos.y;
            if glow {
                tf.scale = Vec3::splat(1.0 + pulse * (f.phase * 2.1).sin());
            }
            vis.set_if_neq(Visibility::Visible);
        }
        _ => {
            vis.set_if_neq(Visibility::Hidden);
        }
    };
    for (fv, mut tf, mut vis) in &mut cores {
        place(fv.0, &mut tf, &mut vis, false);
    }
    for (fg, mut tf, mut vis) in &mut glows {
        place(fg.0, &mut tf, &mut vis, true);
    }
    for (gv, mut tf, mut vis) in &mut gusts {
        match m.gusts.get(gv.0) {
            Some(g) => {
                tf.translation.x = g.pos.x;
                tf.translation.y = g.pos.y;
                tf.rotation = Quat::from_rotation_z(g.dir.to_angle());
                vis.set_if_neq(Visibility::Visible);
            }
            None => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Debug builds: `FIREFLY_PHOTO=1` hides all UI (package art is made from the meadow).
fn photo_mode(mut nodes: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>) {
    if cfg!(debug_assertions) && std::env::var("FIREFLY_PHOTO").is_ok_and(|v| v == "1") {
        for mut v in &mut nodes {
            v.set_if_neq(Visibility::Hidden);
        }
    }
}

fn spawn_hud(
    mut commands: Commands,
    fonts: Res<CouchFonts>,
    meadow: Res<Meadow>,
    input: Res<CouchInput>,
    slots: Res<PlayerSlots>,
    old: Query<Entity, With<HudRoot>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let chips: Vec<_> = meadow
        .lanterns
        .iter()
        .map(|l| {
            // While a player's controller is unplugged, their slot is empty until they reconnect.
            let label = match pad_of(&slots, l.slot) {
                Some(pad) => device_label(pad, input.device(pad).map(|d| d.family).unwrap_or_default()),
                None => "No controller",
            };
            let color = player_color(l.slot);
            (
                Node {
                    column_gap: px(14),
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(22), px(10)),
                    border: UiRect::all(px(4)),
                    border_radius: BorderRadius::all(px(20)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.05, 0.09, 0.80)),
                BorderColor::all(color),
                Children::spawn((
                    Spawn(bold_text(format!("P{}", l.slot + 1), theme::FONT_BODY, color, &fonts)),
                    Spawn(text(label, theme::FONT_MIN, theme::TEXT_DIM)),
                    Spawn((CaughtText(l.slot), bold_text("0", theme::FONT_BODY + 8.0, theme::TEXT, &fonts))),
                )),
            )
        })
        .collect();
    commands.spawn((
        HudRoot,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            padding: UiRect::all(px(32)),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() },
                Children::spawn((
                    Spawn((
                        Node { column_gap: px(14), flex_wrap: FlexWrap::Wrap, max_width: percent(55), ..default() },
                        Children::spawn(SpawnIter(chips.into_iter())),
                    )),
                    Spawn((JarText, bold_text("Jar 0", 72.0, FIREFLY_COLOR, &fonts))),
                    Spawn((TimerText, bold_text("1:30", 72.0, theme::TEXT, &fonts))),
                )),
            )),
            Spawn((
                Node { justify_content: JustifyContent::Center, ..default() },
                Children::spawn(Spawn((CountdownText, bold_text("", 160.0, FIREFLY_COLOR, &fonts)))),
            )),
            Spawn((
                Node { justify_content: JustifyContent::Center, ..default() },
                Children::spawn(Spawn(hint_bar(&[(CouchAction::Pause, "Pause")]))),
            )),
        )),
    ));
}

fn update_hud(
    meadow: Option<Res<Meadow>>,
    state: Res<State<AppState>>,
    mut jar: Query<&mut Text, (With<JarText>, Without<TimerText>, Without<CountdownText>, Without<CaughtText>)>,
    mut timer: Query<&mut Text, (With<TimerText>, Without<JarText>, Without<CountdownText>, Without<CaughtText>)>,
    mut countdown: Query<&mut Text, (With<CountdownText>, Without<JarText>, Without<TimerText>, Without<CaughtText>)>,
    mut caught: Query<(&CaughtText, &mut Text), (Without<JarText>, Without<TimerText>, Without<CountdownText>)>,
) {
    let Some(m) = meadow else { return };
    // Write only real changes, so the HUD isn't laid out again every frame.
    for mut t in &mut jar {
        t.set_if_neq(Text(format!("Jar {}", m.jar)));
    }
    let secs = m.time_left.ceil().max(0.0) as u32;
    for mut t in &mut timer {
        t.set_if_neq(Text(format!("{}:{:02}", secs / 60, secs % 60)));
    }
    for mut t in &mut countdown {
        t.set_if_neq(Text(match state.get() {
            AppState::Countdown => format!("{}", m.countdown.ceil().max(1.0) as u32),
            _ => String::new(),
        }));
    }
    for (c, mut t) in &mut caught {
        if let Some(l) = m.lanterns.iter().find(|l| l.slot == c.0) {
            t.set_if_neq(Text(l.caught.to_string()));
        }
    }
}

/// "1 firefly", "5 fireflies".
fn fireflies(n: u32) -> String {
    if n == 1 { "1 firefly".into() } else { format!("{n} fireflies") }
}

fn spawn_results(mut commands: Commands, fonts: Res<CouchFonts>, meadow: Res<Meadow>, records: Res<SavedRecords>) {
    let players = meadow.lanterns.len();
    let count = fireflies(meadow.jar);
    let headline =
        if meadow.new_best { format!("{count} — the fullest jar yet!") } else { format!("{count} in the jar") };
    let lines: Vec<_> = meadow
        .lanterns
        .iter()
        .map(|l| {
            text(format!("Player {} caught {}", l.slot + 1, l.caught), theme::FONT_BODY + 4.0, player_color(l.slot))
        })
        .collect();
    let best = records.0.best(players);
    let who = if players == 1 { "alone".to_string() } else { format!("with {players} players") };
    commands.spawn((
        DespawnOnExit(AppState::Results),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(22),
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.06, 0.88)),
        GlobalZIndex(10),
        Children::spawn((
            Spawn(bold_text(headline, 88.0, FIREFLY_COLOR, &fonts)),
            SpawnIter(lines.into_iter()),
            Spawn(text(format!("Fullest jar {who}: {best}"), theme::FONT_BODY, theme::TEXT_DIM)),
            Spawn((Node { height: px(24), ..default() },)),
            Spawn(hint_bar(&[(CouchAction::Confirm, "Play again"), (CouchAction::Back, "Title")])),
        )),
    ));
}
