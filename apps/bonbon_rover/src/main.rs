//! Bonbon Rover — the Phase 2 game package (see `docs/plans/phase-2.md`).
//!
//! An original low-poly arena game for 1–2 players: drive a rover with the left stick
//! ("point to go"), boost with Confirm, scoop up glowing bonbons before the clock runs
//! out. Bump the other rover hard to knock a bonbon loose.

mod arena;
mod game;
mod hud;
mod sfx;
mod sim;
mod visuals;

use bevy::prelude::*;
use couch_core::prelude::*;

use arena::{ARENA_PATH, ArenaLayout, ArenaLoader};
use game::{AppState, Arena, Fx, GameRng, game_running, not_paused};

/// Every asset the game loads; preloaded at startup and checked by `--self-check`.
fn assets() -> Vec<&'static str> {
    std::iter::once(ARENA_PATH).chain(sfx::SOUNDS.iter().copied()).collect()
}

#[derive(Resource)]
struct ArenaHandle(Handle<ArenaLayout>);

fn main() {
    let mut app = couch_app(CouchAppConfig::new("Bonbon Rover", "bonbon_rover").with_assets(&assets()).with_splash());
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    app.init_asset::<ArenaLayout>()
        .register_asset_loader(ArenaLoader)
        .init_state::<AppState>()
        .init_resource::<Fx>()
        .insert_resource(GameRng(sim::Rng::new(seed)))
        .add_systems(
            Startup,
            (load_arena, sfx::load_sfx, game::load_records, visuals::build_models, game::spawn_camera_and_light),
        )
        .add_systems(Update, finish_loading.run_if(in_state(AppState::Loading)).run_if(assets_ready))
        .add_systems(OnEnter(AppState::Title), (game::leave_game, hud::despawn_hud, hud::spawn_title))
        .add_systems(Update, game::title_input.run_if(in_state(AppState::Title)).run_if(not_paused))
        .add_systems(Update, game::join_result.run_if(in_state(AppState::Joining)))
        .add_systems(OnEnter(AppState::Countdown), (game::start_round, hud::spawn_hud).chain())
        .add_systems(Update, game::run_countdown.run_if(in_state(AppState::Countdown)).run_if(game_running))
        .add_systems(
            Update,
            (game::drive_rovers, game::collide_and_collect, game::run_clock)
                .chain()
                .run_if(in_state(AppState::Playing))
                .run_if(game_running),
        )
        .add_systems(OnEnter(AppState::Results), (game::finish_round, hud::spawn_results).chain())
        .add_systems(Update, game::results_input.run_if(in_state(AppState::Results)).run_if(not_paused))
        .add_systems(
            Update,
            (
                game::sync_rovers,
                game::animate_bonbons,
                visuals::update_sparkles,
                game::frame_camera,
                game::apply_flash,
                hud::update_hud,
                hud::show_gameplay_hints,
            ),
        );
    app.run();
}

fn load_arena(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(ArenaHandle(server.load(ARENA_PATH)));
}

fn finish_loading(
    mut commands: Commands,
    handle: Res<ArenaHandle>,
    layouts: Res<Assets<ArenaLayout>>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some(layout) = layouts.get(&handle.0) else { return };
    commands.insert_resource(Arena(layout.clone()));
    commands.run_system_cached(game::build_arena);
    next.set(AppState::Title);
}
