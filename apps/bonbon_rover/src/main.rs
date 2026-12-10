//! Bonbon Rover — the Phase 2 game package (see `docs/plans/phase-2.md`).

mod arena;

use bevy::prelude::*;
use couch_core::prelude::*;

use arena::{ARENA_PATH, ArenaLayout, ArenaLoader};

/// Every asset the game loads; preloaded at startup and checked by `--self-check`.
pub const ASSETS: &[&str] = &[ARENA_PATH];

#[derive(Resource)]
struct ArenaHandle(Handle<ArenaLayout>);

fn main() {
    let mut app = couch_app(CouchAppConfig::new("Bonbon Rover", "bonbon_rover").with_assets(ASSETS));
    app.init_asset::<ArenaLayout>()
        .register_asset_loader(ArenaLoader)
        .add_systems(Startup, load)
        .add_systems(Update, build_world.run_if(assets_ready).run_if(not(resource_exists::<WorldBuilt>)));
    app.run();
}

#[derive(Resource)]
struct WorldBuilt;

fn load(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(ArenaHandle(server.load(ARENA_PATH)));
}

fn build_world(
    mut commands: Commands,
    handle: Res<ArenaHandle>,
    layouts: Res<Assets<ArenaLayout>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(layout) = layouts.get(&handle.0) else { return };
    arena::spawn_arena(&mut commands, layout, &mut meshes, &mut materials);
    commands.spawn((Camera3d::default(), Transform::from_xyz(0.0, 34.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((
        DirectionalLight { illuminance: 9000.0, shadow_maps_enabled: true, ..default() },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.6, -0.9, 0.0)),
    ));
    commands.insert_resource(WorldBuilt);
}
