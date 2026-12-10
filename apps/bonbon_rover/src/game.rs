//! Game flow and round logic: Title → Join (D-009) → Countdown → Playing → Results.

use bevy::prelude::*;
use couch_core::{
    join::{JoinOutcome, JoinRequest, PlayerSlots, ReconnectNeeded, player_color},
    prelude::*,
};

use crate::arena::ArenaLayout;
use crate::sfx::{Sfx, play};
use crate::sim::{self, Contact, Records, Rng, Rover};
use crate::visuals::{self, Models, RoverBody, Wheel};

#[derive(States, Default, Clone, Copy, Eq, PartialEq, Hash, Debug)]
pub enum AppState {
    #[default]
    Loading,
    Title,
    Joining,
    Countdown,
    Playing,
    Results,
}

/// The loaded arena layout (copied out of the asset once ready).
#[derive(Resource, Clone)]
pub struct Arena(pub ArenaLayout);

#[derive(Resource)]
pub struct GameRng(pub Rng);

/// Saved records, loaded from the game's save directory.
#[derive(Resource, Default)]
pub struct SavedRecords(pub Records);

pub const COUNTDOWN_SECS: f32 = 3.0;
/// Every n-th bonbon is golden (worth 3).
const GOLDEN_EVERY: u32 = 6;

#[derive(Resource, Debug)]
pub struct Round {
    pub round_secs: f32,
    pub time_left: f32,
    pub countdown: f32,
    /// Score per player slot (index = player number − 1).
    pub scores: Vec<u32>,
    pub spawned: u32,
    pub new_best: bool,
}

#[derive(Component)]
pub struct Player {
    pub slot: usize,
    pub pad: PadId,
}

#[derive(Component)]
pub struct RoverSim(pub Rover);

#[derive(Component)]
pub struct Bonbon {
    pub golden: bool,
    /// Seconds before a dropped bonbon can be collected.
    pub arming: f32,
    pub phase: f32,
}

/// Screen effects, honouring the comfort flags (D-007).
#[derive(Resource, Default)]
pub struct Fx {
    pub shake: f32,
    pub flash: f32,
    pub flash_color: Color,
}

#[derive(Component)]
pub struct MainCamera {
    pub focus: Vec3,
    pub height: f32,
}

#[derive(Component)]
pub struct FlashLayer;

/// Gameplay advances only when not paused and nobody needs to reconnect.
pub fn game_running(paused: Res<CouchPaused>, missing: Option<Res<ReconnectNeeded>>) -> bool {
    !paused.0 && missing.is_none_or(|m| m.slots.is_empty())
}

/// Menu screens (title, results) take input only on frames that did not start with the
/// pause menu open, so the button that closes the menu doesn't also act here.
pub fn not_paused(paused: Res<CouchPaused>, input: Res<CouchInput>) -> bool {
    !paused.0 && !input.menu_open_this_frame()
}

fn pillars(arena: &ArenaLayout) -> Vec<(Vec2, f32)> {
    arena.pillars.iter().map(|p| (Vec2::from(p.pos), p.radius)).collect()
}

// ---------------------------------------------------------------------------------------
// Setup

pub fn load_records(mut commands: Commands, store: Res<SaveStore>) {
    let records = match store.load::<Records>(sim::RECORDS_FILE) {
        Ok(l) => l.unwrap_or_default(),
        Err(e) => {
            warn!("could not read records: {e}");
            Records::default()
        }
    };
    commands.insert_resource(SavedRecords(records));
}

pub fn spawn_camera_and_light(mut commands: Commands) {
    use bevy::{core_pipeline::tonemapping::Tonemapping, post_process::bloom::Bloom};
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 36.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
        MainCamera { focus: Vec3::ZERO, height: 34.0 },
        Tonemapping::TonyMcMapface,
        Bloom::NATURAL,
    ));
    commands.spawn((
        DirectionalLight { illuminance: 11_000.0, shadow_maps_enabled: true, ..default() },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, -0.95, 0.0)),
    ));
    commands.insert_resource(GlobalAmbientLight { brightness: 220.0, ..default() });
    // Full-screen flash layer, below the HUD and menus.
    commands.spawn((
        FlashLayer,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundColor(Color::NONE),
        GlobalZIndex(5),
        Pickable::IGNORE,
    ));
}

// ---------------------------------------------------------------------------------------
// Title / join / results flow

/// Players to ask the join screen for: the manifest's range, limited to what this game
/// supports (1–2). Without a package (`cargo run`), 1–2.
pub fn player_range(manifest: Option<(u8, u8)>) -> (usize, usize) {
    let (min, max) = manifest.unwrap_or((1, 2));
    let max = (max as usize).clamp(1, 2);
    ((min as usize).clamp(1, max), max)
}

/// A device that pressed Confirm this frame (ignores the gameplay gate).
fn confirming_device(input: &CouchInput) -> Option<PadId> {
    input.pad_ids().into_iter().find(|id| input.device(*id).is_some_and(|d| d.just_pressed(CouchAction::Confirm)))
}

pub fn title_input(
    mut commands: Commands,
    input: Res<CouchInput>,
    mut next: ResMut<NextState<AppState>>,
    sfx: Res<Sfx>,
    package: Res<PackageContext>,
) {
    if let Some(pad) = confirming_device(&input) {
        play(&mut commands, &sfx.select);
        let (min, max) = player_range(package.players());
        commands.insert_resource(JoinRequest { first: Some(pad), ..JoinRequest::new(min, max) });
        next.set(AppState::Joining);
    }
}

pub fn join_result(
    mut outcomes: MessageReader<JoinOutcome>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
    sfx: Res<Sfx>,
) {
    for o in outcomes.read() {
        play(&mut commands, &sfx.select);
        next.set(match o {
            JoinOutcome::Ready => AppState::Countdown,
            JoinOutcome::Cancelled => AppState::Title,
        });
    }
}

pub fn results_input(
    mut commands: Commands,
    input: Res<CouchInput>,
    mut next: ResMut<NextState<AppState>>,
    sfx: Res<Sfx>,
    mut since: Local<f32>,
    time: Res<Time>,
    state: Res<State<AppState>>,
) {
    // Ignore buttons for a moment so a frantic last-second press doesn't skip the results.
    if state.is_changed() {
        *since = 0.0;
    }
    *since += time.delta_secs();
    if *since < 1.0 {
        return;
    }
    if input.just_pressed(CouchAction::Confirm) {
        play(&mut commands, &sfx.select);
        next.set(AppState::Countdown);
    } else if input.just_pressed(CouchAction::Back) {
        play(&mut commands, &sfx.select);
        next.set(AppState::Title);
    }
}

pub fn leave_game(mut commands: Commands, rovers: Query<Entity, With<Player>>, bonbons: Query<Entity, With<Bonbon>>) {
    for e in rovers.iter().chain(bonbons.iter()) {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<PlayerSlots>();
    commands.remove_resource::<Round>();
}

// ---------------------------------------------------------------------------------------
// Round

pub fn start_round(
    mut commands: Commands,
    slots: Res<PlayerSlots>,
    arena: Res<Arena>,
    models: Res<Models>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    rovers: Query<Entity, With<Player>>,
    bonbons: Query<Entity, With<Bonbon>>,
    mut rng: ResMut<GameRng>,
    sfx: Res<Sfx>,
) {
    for e in rovers.iter().chain(bonbons.iter()) {
        commands.entity(e).despawn();
    }
    let arena = &arena.0;
    for (slot, pad) in slots.players() {
        let spawn = &arena.spawns[slot % arena.spawns.len()];
        // 0° = up the screen (−z), clockwise.
        let heading = spawn.heading_deg.to_radians() - std::f32::consts::FRAC_PI_2;
        let rover = Rover::new(Vec2::from(spawn.pos), heading);
        let color = player_color(slot);
        commands
            .spawn((Player { slot, pad }, RoverSim(rover), Transform::default(), Visibility::default()))
            .with_children(|p| visuals::spawn_rover_model(p, &models, &mut mats, color));
    }
    let secs = debug_round_secs().unwrap_or(arena.round_seconds as f32);
    let mut round = Round {
        round_secs: secs,
        time_left: secs,
        countdown: COUNTDOWN_SECS,
        scores: vec![0; slots.slots.len()],
        spawned: 0,
        new_best: false,
    };
    let rover_spots: Vec<Vec2> =
        slots.players().map(|(s, _)| Vec2::from(arena.spawns[s % arena.spawns.len()].pos)).collect();
    let mut placed = rover_spots.clone();
    for _ in 0..arena.bonbons_on_field {
        spawn_bonbon(&mut commands, arena, &models, &mut mats, &mut rng.0, &mut round, &mut placed, None);
    }
    commands.insert_resource(round);
    play(&mut commands, &sfx.beep);
}

/// Development only: `BONBON_ROUND_SECS` shortens rounds for headless screenshots.
fn debug_round_secs() -> Option<f32> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("BONBON_ROUND_SECS").ok().and_then(|v| v.parse().ok())
}

/// Place a bonbon in a free spot (or at `at` for a dropped one).
#[allow(clippy::too_many_arguments)]
fn spawn_bonbon(
    commands: &mut Commands,
    arena: &ArenaLayout,
    models: &Models,
    mats: &mut Assets<StandardMaterial>,
    rng: &mut Rng,
    round: &mut Round,
    avoid: &mut Vec<Vec2>,
    at: Option<Vec2>,
) {
    let pillars = pillars(arena);
    let pos = at.unwrap_or_else(|| {
        (0..40)
            .map(|_| rng.in_disc(arena.radius - 2.0))
            .find(|p| sim::spot_is_free(*p, arena.radius, &pillars, avoid, 4.0))
            .unwrap_or_else(|| rng.in_disc(arena.radius * 0.5))
    });
    let golden = at.is_none() && {
        round.spawned += 1;
        round.spawned.is_multiple_of(GOLDEN_EVERY)
    };
    avoid.push(pos);
    commands
        .spawn((
            Bonbon { golden, arming: if at.is_some() { 0.6 } else { 0.0 }, phase: rng.f32() * 6.0 },
            Transform::from_xyz(pos.x, 0.9, pos.y),
            Visibility::default(),
        ))
        .with_children(|b| visuals::spawn_bonbon_model(b, models, mats, golden, rng));
}

pub fn run_countdown(
    mut commands: Commands,
    mut round: ResMut<Round>,
    time: Res<Time>,
    mut next: ResMut<NextState<AppState>>,
    sfx: Res<Sfx>,
) {
    let before = round.countdown.ceil();
    round.countdown -= time.delta_secs().min(sim::MAX_DT);
    if round.countdown <= 0.0 {
        play(&mut commands, &sfx.go);
        next.set(AppState::Playing);
    } else if round.countdown.ceil() < before {
        play(&mut commands, &sfx.beep);
    }
}

pub fn drive_rovers(
    mut commands: Commands,
    input: Res<CouchInput>,
    time: Res<Time>,
    mut rovers: Query<(&Player, &mut RoverSim)>,
    sfx: Res<Sfx>,
) {
    let dt = time.delta_secs();
    for (player, mut rover) in &mut rovers {
        let (stick, boost) = match input.player(player.pad) {
            Some(p) => (p.move_stick, p.just_pressed(CouchAction::Confirm)),
            None => (Vec2::ZERO, false),
        };
        if sim::drive(&mut rover.0, sim::stick_to_world(stick), boost, dt) {
            play(&mut commands, &sfx.boost);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn collide_and_collect(
    mut commands: Commands,
    arena: Res<Arena>,
    mut round: ResMut<Round>,
    mut rovers: Query<(&Player, &mut RoverSim)>,
    mut bonbons: Query<(Entity, &mut Bonbon, &Transform)>,
    models: Res<Models>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut rng: ResMut<GameRng>,
    mut fx: ResMut<Fx>,
    sfx: Res<Sfx>,
    time: Res<Time>,
) {
    let arena = &arena.0;
    let pillars = pillars(arena);
    let dt = time.delta_secs().min(sim::MAX_DT);

    // Static scenery.
    for (_, mut r) in &mut rovers {
        let mut hit = sim::collide_wall(&mut r.0, arena.radius);
        for (c, rad) in &pillars {
            hit = hit.max(sim::collide_pillar(&mut r.0, *c, *rad));
        }
        if hit > 7.0 {
            fx.shake = fx.shake.max(0.35);
        }
    }

    // Rover pairs.
    let mut drops: Vec<(usize, Vec2)> = Vec::new();
    let mut combos = rovers.iter_combinations_mut();
    while let Some([(pa, mut ra), (pb, mut rb)]) = combos.fetch_next() {
        if let Contact::Bump { victim, speed } = sim::collide_rovers(&mut ra.0, &mut rb.0) {
            let (slot, pos) = if victim == 0 { (pa.slot, ra.0.pos) } else { (pb.slot, rb.0.pos) };
            fx.shake = fx.shake.max((speed / 14.0).min(1.0));
            play(&mut commands, &sfx.bump);
            if round.scores[slot] > 0 {
                round.scores[slot] -= 1;
                drops.push((slot, pos));
            }
        }
    }
    let mut avoid: Vec<Vec2> = bonbons.iter().map(|(_, _, t)| t.translation.xz()).collect();
    for (_, pos) in drops {
        let off = Vec2::from_angle(rng.0.f32() * std::f32::consts::TAU) * 2.6;
        let at = (pos + off).clamp_length_max(arena.radius - 2.0);
        spawn_bonbon(&mut commands, arena, &models, &mut mats, &mut rng.0, &mut round, &mut avoid, Some(at));
        play(&mut commands, &sfx.drop);
    }

    // Pickups.
    let mut collected = 0;
    for (entity, mut bonbon, t) in &mut bonbons {
        if bonbon.arming > 0.0 {
            bonbon.arming -= dt;
            continue;
        }
        let at = t.translation.xz();
        if let Some((player, _)) = rovers.iter().find(|(_, r)| sim::touches_bonbon(&r.0, at)) {
            round.scores[player.slot] += if bonbon.golden { 3 } else { 1 };
            commands.entity(entity).despawn();
            collected += 1;
            let color = if bonbon.golden { Color::srgb(1.0, 0.85, 0.3) } else { player_color(player.slot) };
            visuals::spawn_sparkles(&mut commands, &models, &mut mats, t.translation, color, &mut rng.0);
            if bonbon.golden {
                play(&mut commands, &sfx.golden);
                fx.flash = 1.0;
                fx.flash_color = Color::srgb(1.0, 0.9, 0.55);
            } else {
                play(&mut commands, &sfx.pickup);
            }
        }
    }
    // Keep the field stocked.
    let on_field = bonbons.iter().count() - collected;
    let mut avoid: Vec<Vec2> = rovers.iter().map(|(_, r)| r.0.pos).chain(avoid).collect();
    for _ in on_field..arena.bonbons_on_field {
        spawn_bonbon(&mut commands, arena, &models, &mut mats, &mut rng.0, &mut round, &mut avoid, None);
    }
}

pub fn run_clock(
    mut commands: Commands,
    mut round: ResMut<Round>,
    time: Res<Time>,
    mut next: ResMut<NextState<AppState>>,
    sfx: Res<Sfx>,
) {
    let before = round.time_left.ceil();
    round.time_left = (round.time_left - time.delta_secs().min(sim::MAX_DT)).max(0.0);
    if round.time_left <= 0.0 {
        play(&mut commands, &sfx.round_end);
        next.set(AppState::Results);
    } else if round.time_left <= 5.0 && round.time_left.ceil() < before {
        play(&mut commands, &sfx.beep);
    }
}

pub fn finish_round(
    mut round: ResMut<Round>,
    slots: Res<PlayerSlots>,
    mut records: ResMut<SavedRecords>,
    store: Res<SaveStore>,
    mut fx: ResMut<Fx>,
) {
    let scores: Vec<u32> = slots.players().map(|(s, _)| round.scores[s]).collect();
    round.new_best = records.0.record_round(scores.len(), &scores);
    if let Err(e) = store.save(sim::RECORDS_FILE, &records.0) {
        warn!("could not save records: {e}");
    }
    fx.flash = 0.6;
    fx.flash_color = Color::WHITE;
}

// ---------------------------------------------------------------------------------------
// Presentation

pub fn sync_rovers(
    time: Res<Time>,
    rovers: Query<(&RoverSim, &mut Transform, &Children), Without<Wheel>>,
    mut bodies: Query<(&mut Transform, &Children), (With<RoverBody>, Without<RoverSim>, Without<Wheel>)>,
    mut wheels: Query<&mut Transform, (With<Wheel>, Without<RoverSim>, Without<RoverBody>)>,
) {
    let dt = time.delta_secs().min(sim::MAX_DT);
    for (sim, mut t, children) in rovers {
        let r = &sim.0;
        t.translation = Vec3::new(r.pos.x, 0.0, r.pos.y);
        t.rotation = Quat::from_rotation_y(-r.heading);
        let forward_speed = r.vel.dot(r.forward());
        for child in children {
            if let Ok((mut body, body_children)) = bodies.get_mut(*child) {
                // Lean back when boosting, forward when braking.
                let lean = (forward_speed / sim::BOOST_SPEED * 0.12).clamp(-0.12, 0.12);
                body.rotation = body.rotation.slerp(Quat::from_rotation_z(lean), 1.0 - (-8.0 * dt).exp());
                for wc in body_children {
                    if let Ok(mut w) = wheels.get_mut(*wc) {
                        w.rotate_local_y(-forward_speed / 0.38 * dt);
                    }
                }
            }
        }
    }
}

pub fn animate_bonbons(time: Res<Time>, mut q: Query<(&Bonbon, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (b, mut tr) in &mut q {
        tr.translation.y = 0.9 + (t * 2.2 + b.phase).sin() * 0.18;
        tr.rotation = Quat::from_rotation_y(t * 1.6 + b.phase) * Quat::from_rotation_z(0.35);
    }
}

pub fn frame_camera(
    time: Res<Time<Real>>,
    state: Res<State<AppState>>,
    rovers: Query<&RoverSim>,
    arena: Option<Res<Arena>>,
    mut fx: ResMut<Fx>,
    comfort: Res<Comfort>,
    mut cams: Query<(&mut MainCamera, &mut Transform)>,
) {
    let Ok((mut cam, mut t)) = cams.single_mut() else { return };
    let dt = time.delta_secs().min(0.1);
    let radius = arena.map_or(26.0, |a| a.0.radius);
    let (target, height) = match state.get() {
        AppState::Countdown | AppState::Playing | AppState::Results if !rovers.is_empty() => {
            let pts: Vec<Vec2> = rovers.iter().map(|r| r.0.pos).collect();
            let mean = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
            let spread = pts.iter().map(|p| p.distance(mean)).fold(0.0, f32::max);
            // Stay mostly centred so the whole arena reads; lean towards the action.
            let focus = mean * 0.35;
            (Vec3::new(focus.x, 0.0, focus.y), (radius * 1.05 + spread * 0.25).clamp(24.0, 40.0))
        }
        _ => {
            let a = time.elapsed_secs() * 0.08;
            (Vec3::new(a.cos() * 3.0, 0.0, a.sin() * 3.0), radius * 1.15)
        }
    };
    let k = 1.0 - (-2.5 * dt).exp();
    cam.focus = cam.focus.lerp(target, k);
    cam.height += (height - cam.height) * k;
    let base = cam.focus + Vec3::new(0.0, cam.height, cam.height * 0.78);
    let mut transform = Transform::from_translation(base).looking_at(cam.focus, Vec3::Y);

    // Camera shake, scaled to zero by "Reduce camera shake".
    fx.shake = (fx.shake - dt * 2.2).max(0.0);
    let amp = fx.shake * fx.shake * 0.6 * comfort.camera_shake_scale();
    if amp > 0.0 {
        let e = time.elapsed_secs() * 47.0;
        transform.translation += Vec3::new(e.sin(), (e * 1.3).cos(), (e * 0.7).sin()) * amp;
    }
    *t = transform;
}

pub fn apply_flash(
    time: Res<Time<Real>>,
    mut fx: ResMut<Fx>,
    comfort: Res<Comfort>,
    mut layer: Query<&mut BackgroundColor, With<FlashLayer>>,
) {
    fx.flash = (fx.flash - time.delta_secs() * 3.0).max(0.0);
    let Ok(mut bg) = layer.single_mut() else { return };
    // With "Reduce flashing", a faint tint instead of a bright flash (D-007).
    let alpha = if comfort.suppress_flashes() { fx.flash * 0.08 } else { fx.flash * fx.flash * 0.55 };
    bg.0 = fx.flash_color.with_alpha(alpha);
}

/// Spawn the arena scenery once the layout is available.
pub fn build_arena(
    mut commands: Commands,
    arena: Res<Arena>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    crate::arena::spawn_arena(&mut commands, &arena.0, &mut meshes, &mut materials);
    // Spawn pads: subtle rings in the players' colours.
    for (i, s) in arena.0.spawns.iter().enumerate().take(2) {
        let c = player_color(i);
        commands.spawn((
            Mesh3d(meshes.add(Annulus::new(1.4, 1.7).mesh().resolution(24))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: c.with_alpha(0.6),
                emissive: LinearRgba::from(c) * 0.6,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })),
            Transform::from_xyz(s.pos[0], 0.02, s.pos[1])
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::player_range;

    #[test]
    fn players_come_from_the_manifest_within_what_the_game_supports() {
        assert_eq!(player_range(None), (1, 2));
        assert_eq!(player_range(Some((1, 2))), (1, 2));
        assert_eq!(player_range(Some((1, 1))), (1, 1));
        assert_eq!(player_range(Some((2, 4))), (2, 2));
    }
}
