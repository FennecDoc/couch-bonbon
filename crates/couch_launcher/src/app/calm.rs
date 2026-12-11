//! Calm mode (Phase 7, D-033): when the launcher is in front and nothing on screen has
//! changed for 2 seconds, it stops redrawing at full rate and updates about 30 times a
//! second instead; the focus ring holds still. Any input or visible change brings it back
//! to full rate at once.
//!
//! Controller input doesn't wake the event loop, so it is polled at that rate: the first
//! press after a pause may wait up to 33 ms. Quick taps and stick flicks between two
//! updates still count (`couch_core::input`). While a game runs, the handover's waiting
//! mode (one update a second) takes priority and this does nothing.

use std::time::Duration;

use bevy::{
    prelude::*,
    window::{WindowFocused, WindowResized},
    winit::{UpdateMode, WinitSettings},
};
use couch_core::{CouchInput, input::CouchAction, perf::PerfPaused, ui::UiCalm};

use super::handover::Running;

/// Seconds without input or visible change before calming down.
pub const IDLE_SECS: f32 = 2.0;
/// Time between updates while calm (~30 per second).
pub const CALM_WAIT: Duration = Duration::from_millis(33);

pub struct CalmPlugin;

impl Plugin for CalmPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiCalm>().init_resource::<CalmState>().add_systems(PostUpdate, update_calm);
    }
}

#[derive(Resource, Default, Debug)]
pub struct CalmState {
    last_active: f32,
    /// Updates counted in the current second, and the last full second's count (for the log
    /// and measurements).
    updates: u32,
    second_start: f32,
    pub updates_last_second: u32,
}

/// The update mode while calm.
pub fn calm_mode() -> WinitSettings {
    WinitSettings {
        focused_mode: UpdateMode::reactive(CALM_WAIT),
        unfocused_mode: UpdateMode::reactive_low_power(CALM_WAIT),
    }
}

fn input_active(input: &CouchInput) -> bool {
    CouchAction::ALL.iter().any(|a| input.pressed(*a) || input.just_pressed(*a))
        || input.nav().is_some()
        || input.raw_move_stick.length() > 0.2
        || input.look_stick != Vec2::ZERO
}

#[allow(clippy::too_many_arguments)]
fn update_calm(
    time: Res<Time<Real>>,
    input: Res<CouchInput>,
    running: Res<Running>,
    changed_nodes: Query<(), Or<(Changed<Node>, Changed<UiTransform>, Changed<Visibility>)>>,
    changed_looks: Query<(), Or<(Changed<Text>, Changed<TextColor>, Changed<BackgroundColor>, Changed<ImageNode>)>>,
    mut resized: MessageReader<WindowResized>,
    mut focused: MessageReader<WindowFocused>,
    mut state: ResMut<CalmState>,
    mut calm: ResMut<UiCalm>,
    mut perf: ResMut<PerfPaused>,
    winit: Option<ResMut<WinitSettings>>,
) {
    let now = time.elapsed_secs();
    state.updates += 1;
    if now - state.second_start >= 1.0 {
        state.updates_last_second = state.updates;
        debug!("launcher updates in the last second: {}{}", state.updates, if calm.0 { " (calm)" } else { "" });
        state.updates = 0;
        state.second_start = now;
    }
    let window_event = resized.read().count() > 0 || focused.read().count() > 0;
    if running.0.is_some() {
        // The handover owns the update mode while a game runs.
        state.last_active = now;
        if calm.0 {
            calm.0 = false;
        }
        return;
    }
    if window_event || input_active(&input) || !changed_nodes.is_empty() || !changed_looks.is_empty() {
        state.last_active = now;
    }
    let want = now - state.last_active > IDLE_SECS;
    if want == calm.0 {
        return;
    }
    calm.0 = want;
    perf.0 = want;
    if let Some(mut w) = winit {
        *w = if want { calm_mode() } else { WinitSettings::game() };
    }
    debug!("launcher {}", if want { "calm (about 30 updates a second)" } else { "active (full rate)" });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .init_resource::<CouchInput>()
            .init_resource::<Running>()
            .init_resource::<PerfPaused>()
            .insert_resource(WinitSettings::game())
            .add_message::<WindowResized>()
            .add_message::<WindowFocused>()
            .add_plugins(CalmPlugin);
        app
    }

    fn calm(app: &App) -> bool {
        app.world().resource::<UiCalm>().0
    }

    fn mode(app: &App) -> String {
        format!("{:?}", app.world().resource::<WinitSettings>().focused_mode)
    }

    fn run(app: &mut App, secs: f32) {
        for _ in 0..(secs * 10.0) as u32 {
            app.update();
        }
    }

    #[test]
    fn idles_into_calm_and_wakes_on_input_or_change() {
        let mut app = app();
        let full = format!("{:?}", WinitSettings::game().focused_mode);
        run(&mut app, 1.5);
        assert!(!calm(&app));
        assert_eq!(mode(&app), full);
        run(&mut app, 1.0);
        assert!(calm(&app), "calm after 2 s without input or change");
        assert_eq!(mode(&app), format!("{:?}", calm_mode().focused_mode));
        assert!(app.world().resource::<PerfPaused>().0, "pacing stats pause while calm");

        // Input wakes it at once.
        app.world_mut().resource_mut::<CouchInput>().raw_move_stick = Vec2::X;
        app.update();
        assert!(!calm(&app));
        assert_eq!(mode(&app), full);
        assert!(!app.world().resource::<PerfPaused>().0);
        app.world_mut().resource_mut::<CouchInput>().raw_move_stick = Vec2::ZERO;

        // Something visible changing keeps it awake.
        run(&mut app, 2.5);
        assert!(calm(&app));
        app.world_mut().spawn((Node::default(), Text::new("hint")));
        app.update();
        assert!(!calm(&app), "a new or changed node wakes it");
    }
}
