//! Procedural low-poly models: rovers, bonbons and pickup sparkles (D-010).

use bevy::prelude::*;

use crate::sim::{BONBON_RADIUS, Rng};

/// Shared meshes and materials, built once.
#[derive(Resource)]
pub struct Models {
    body: Handle<Mesh>,
    cabin: Handle<Mesh>,
    wheel: Handle<Mesh>,
    antenna: Handle<Mesh>,
    beacon: Handle<Mesh>,
    bonbon_core: Handle<Mesh>,
    bonbon_wrap: Handle<Mesh>,
    sparkle: Handle<Mesh>,
    tyre: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    trim: Handle<StandardMaterial>,
}

/// Candy colours (base, glow) for ordinary bonbons.
const CANDY: [(Color, LinearRgba); 4] = [
    (Color::srgb(1.0, 0.45, 0.65), LinearRgba::rgb(4.0, 0.8, 1.8)),
    (Color::srgb(0.45, 0.85, 1.0), LinearRgba::rgb(0.6, 2.6, 4.2)),
    (Color::srgb(0.75, 1.0, 0.45), LinearRgba::rgb(1.6, 4.0, 0.6)),
    (Color::srgb(1.0, 0.75, 0.35), LinearRgba::rgb(4.2, 2.2, 0.5)),
];
const GOLD: (Color, LinearRgba) = (Color::srgb(1.0, 0.85, 0.3), LinearRgba::rgb(7.0, 5.0, 1.0));

pub fn build_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let flat = |c: Color, rough: f32| StandardMaterial { base_color: c, perceptual_roughness: rough, ..default() };
    commands.insert_resource(Models {
        body: meshes.add(Cuboid::new(2.1, 0.6, 1.45)),
        cabin: meshes.add(Cuboid::new(0.95, 0.5, 1.05)),
        wheel: meshes.add(Cylinder::new(0.38, 0.3).mesh().resolution(8)),
        antenna: meshes.add(Cylinder::new(0.04, 0.9)),
        beacon: meshes.add(Sphere::new(0.17).mesh().ico(1).unwrap()),
        bonbon_core: meshes.add(Sphere::new(BONBON_RADIUS * 0.75).mesh().ico(1).unwrap()),
        bonbon_wrap: meshes.add(Cone { radius: BONBON_RADIUS * 0.6, height: BONBON_RADIUS * 0.8 }.mesh().resolution(6)),
        sparkle: meshes.add(Cuboid::new(0.18, 0.18, 0.18)),
        tyre: mats.add(flat(Color::srgb(0.08, 0.08, 0.1), 0.9)),
        glass: mats.add(flat(Color::srgb(0.85, 0.92, 1.0), 0.25)),
        trim: mats.add(flat(Color::srgb(0.9, 0.9, 0.94), 0.5)),
    });
}

/// Visual wheel, spun by the rover's speed.
#[derive(Component)]
pub struct Wheel;

/// The rover's model root (child of the rover entity) — tilted on bumps.
#[derive(Component)]
pub struct RoverBody;

pub fn spawn_rover_model(
    parent: &mut ChildSpawnerCommands,
    models: &Models,
    mats: &mut Assets<StandardMaterial>,
    color: Color,
) {
    let paint = mats.add(StandardMaterial { base_color: color, perceptual_roughness: 0.45, ..default() });
    let glow = mats.add(StandardMaterial { base_color: color, emissive: LinearRgba::from(color) * 6.0, ..default() });
    parent.spawn((RoverBody, Transform::default(), Visibility::default())).with_children(|b| {
        b.spawn((Mesh3d(models.body.clone()), MeshMaterial3d(paint.clone()), Transform::from_xyz(0.0, 0.62, 0.0)));
        b.spawn((
            Mesh3d(models.cabin.clone()),
            MeshMaterial3d(models.glass.clone()),
            Transform::from_xyz(-0.25, 1.15, 0.0),
        ));
        // Bumper in trim colour at the front (+x).
        b.spawn((
            Mesh3d(models.cabin.clone()),
            MeshMaterial3d(models.trim.clone()),
            Transform::from_xyz(1.05, 0.5, 0.0).with_scale(Vec3::new(0.2, 0.45, 1.35)),
        ));
        for (x, z) in [(0.7, 0.8), (0.7, -0.8), (-0.7, 0.8), (-0.7, -0.8)] {
            b.spawn((
                Wheel,
                Mesh3d(models.wheel.clone()),
                MeshMaterial3d(models.tyre.clone()),
                Transform::from_xyz(x, 0.38, z).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
        }
        b.spawn((
            Mesh3d(models.antenna.clone()),
            MeshMaterial3d(models.trim.clone()),
            Transform::from_xyz(-0.6, 1.6, 0.35),
        ));
        b.spawn((Mesh3d(models.beacon.clone()), MeshMaterial3d(glow), Transform::from_xyz(-0.6, 2.08, 0.35)));
    });
}

#[derive(Component)]
pub struct BonbonModel;

/// Spawn a bonbon's model as children of `parent`.
pub fn spawn_bonbon_model(
    parent: &mut ChildSpawnerCommands,
    models: &Models,
    mats: &mut Assets<StandardMaterial>,
    golden: bool,
    rng: &mut Rng,
) {
    let (base, glow) = if golden { GOLD } else { CANDY[(rng.next_u32() % CANDY.len() as u32) as usize] };
    let core = mats.add(StandardMaterial { base_color: base, emissive: glow, ..default() });
    let wrap = mats.add(StandardMaterial { base_color: base.lighter(0.1), emissive: glow * 0.35, ..default() });
    let scale = if golden { 1.35 } else { 1.0 };
    parent.spawn((BonbonModel, Transform::from_scale(Vec3::splat(scale)), Visibility::default())).with_children(|b| {
        b.spawn((Mesh3d(models.bonbon_core.clone()), MeshMaterial3d(core)));
        for side in [-1.0f32, 1.0] {
            b.spawn((
                Mesh3d(models.bonbon_wrap.clone()),
                MeshMaterial3d(wrap.clone()),
                Transform::from_xyz(side * BONBON_RADIUS * 0.85, 0.0, 0.0)
                    .with_rotation(Quat::from_rotation_z(side * std::f32::consts::FRAC_PI_2)),
            ));
        }
    });
}

/// Short-lived particle from a pickup.
#[derive(Component)]
pub struct Sparkle {
    pub vel: Vec3,
    pub life: f32,
}

pub fn spawn_sparkles(
    commands: &mut Commands,
    models: &Models,
    mats: &mut Assets<StandardMaterial>,
    at: Vec3,
    color: Color,
    rng: &mut Rng,
) {
    let mat = mats.add(StandardMaterial { base_color: color, emissive: LinearRgba::from(color) * 4.0, ..default() });
    for _ in 0..10 {
        let dir = rng.in_disc(1.0);
        commands.spawn((
            Sparkle { vel: Vec3::new(dir.x * 5.0, 4.0 + rng.f32() * 3.0, dir.y * 5.0), life: 0.6 },
            Mesh3d(models.sparkle.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at),
        ));
    }
}

pub fn update_sparkles(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Sparkle, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut s, mut t) in &mut q {
        s.life -= dt;
        if s.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        s.vel.y -= 14.0 * dt;
        t.translation += s.vel * dt;
        t.scale = Vec3::splat((s.life / 0.6).max(0.05));
    }
}
