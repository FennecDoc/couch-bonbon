//! Starting a game and handing the TV over to it, then taking it back (SPEC §3.3).
//!
//! While a game runs the launcher:
//! - ignores every controller input at the source ([`InputSuspension`]), because both
//!   processes read the same controllers;
//! - redraws about once a second (`WinitSettings` low power) and stops frame-pacing stats;
//! - keeps its window open, so focus has somewhere to come back to.
//!
//! When the game ends the waiter thread wakes the event loop at once. The launcher
//! re-reads `comfort.toml`, asks for focus (with a minimise/restore fallback on Windows),
//! and reports a non-zero exit with a 10-foot notice (D-004).

use std::{path::PathBuf, time::Duration};

use bevy::{
    input::gamepad::GamepadButtonChangedEvent,
    prelude::*,
    window::{PrimaryWindow, WindowFocused},
    winit::{EventLoopProxyWrapper, UpdateMode, WinitSettings, WinitUserEvent},
};
use couch_core::{InputSuspension, ReloadComfort, display::DisplayInfo, perf::PerfPaused, prelude::*};

use super::{LauncherData, Library};
use crate::supervisor::{self, GameExit, RunningGame};

pub const SUSPEND_REASON: &str = "game running";

/// Ask to start the library entry with this index.
#[derive(Message, Clone, Copy, Debug)]
pub struct StartGame(pub usize);

/// A game ended, or could not be started.
#[derive(Message, Clone, Debug)]
pub enum GameEnded {
    Finished { id: String, title: String, exit: GameExit, log: PathBuf },
    FailedToStart { title: String, reason: String },
}

pub struct RunningInfo {
    pub game: RunningGame,
    pub id: String,
    pub title: String,
    /// Controller button changes the launcher saw while the game was in front. Logged when
    /// the game ends, so the hardware test shows whether Windows gives a background window
    /// controller input (decides the launcher-side close backup, D-028). Not acted on.
    pub background_input: u32,
}

/// The game currently running, if any.
#[derive(Resource, Default)]
pub struct Running(pub Option<RunningInfo>);

impl Running {
    pub fn title(&self) -> Option<&str> {
        self.0.as_ref().map(|r| r.title.as_str())
    }
}

/// Whether the launcher window really has focus (from window events, not `Window::focused`,
/// which Bevy also uses to *request* focus).
#[derive(Resource, Debug)]
pub struct WindowHasFocus(pub bool);

impl Default for WindowHasFocus {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Resource, Default, Debug)]
struct FocusReturn {
    since: Option<f32>,
    restore_next: bool,
    attempts: u8,
}

pub struct HandoverPlugin;

impl Plugin for HandoverPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartGame>()
            .add_message::<GameEnded>()
            .init_resource::<Running>()
            .init_resource::<WindowHasFocus>()
            .init_resource::<FocusReturn>()
            .add_systems(First, track_focus)
            .add_systems(Update, (start_game, count_background_input, poll_game, return_focus).chain());
    }
}

fn track_focus(mut events: MessageReader<WindowFocused>, mut focus: ResMut<WindowHasFocus>) {
    if let Some(e) = events.read().last()
        && focus.0 != e.focused
    {
        info!("launcher window {} focus", if e.focused { "gained" } else { "lost" });
        focus.0 = e.focused;
    }
}

fn waiting_mode() -> WinitSettings {
    let low = UpdateMode::reactive_low_power(Duration::from_secs(1));
    WinitSettings { focused_mode: low, unfocused_mode: low }
}

fn start_game(
    mut requests: MessageReader<StartGame>,
    library: Res<Library>,
    mut data: ResMut<LauncherData>,
    comfort: Res<Comfort>,
    session: Res<CouchSession>,
    display: Res<DisplayInfo>,
    proxy: Option<Res<EventLoopProxyWrapper>>,
    mut running: ResMut<Running>,
    mut suspension: ResMut<InputSuspension>,
    mut perf: ResMut<PerfPaused>,
    winit: Option<ResMut<WinitSettings>>,
    mut ended: MessageWriter<GameEnded>,
) {
    let Some(StartGame(index)) = requests.read().last().copied() else { return };
    if running.0.is_some() {
        return;
    }
    let Some(entry) = library.entries.get(index) else { return };
    let title = entry.title.clone();
    let Some(package) = entry.package.as_ref().filter(|_| entry.is_ready()) else {
        let reason = entry.status_text().unwrap_or_else(|| "it isn't ready".into());
        ended.write(GameEnded::FailedToStart { title, reason });
        return;
    };

    // The game reads comfort.toml at start: make sure the latest values are on disk.
    if let Err(e) = comfort.settings.save(&session.comfort_path) {
        warn!("could not save comfort settings before launch: {e}");
    }
    let package = match supervisor::preflight(package) {
        Ok(p) => p,
        Err(reason) => {
            ended.write(GameEnded::FailedToStart { title, reason });
            return;
        }
    };
    let monitor = display.monitor_name.clone();
    let Some(mut spec) = supervisor::spec_for(&package, &data.paths, &session.comfort_path, monitor, &session.logs_dir)
    else {
        ended.write(GameEnded::FailedToStart { title, reason: "no version for this computer".into() });
        return;
    };
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var(supervisor::CHILD_ENV) {
        spec.extra_env = supervisor::parse_child_env(&v);
    }
    #[cfg(not(debug_assertions))]
    let _ = &mut spec;

    let wake: Box<dyn Fn() + Send> = match proxy {
        Some(p) => {
            let p = (**p).clone();
            Box::new(move || {
                let _ = p.send_event(WinitUserEvent::WakeUp);
            })
        }
        None => Box::new(|| {}),
    };
    match supervisor::launch(&spec, wake) {
        Ok(game) => {
            info!("started {} (pid {}), log: {}", entry.id, game.pid, game.log_path.display());
            suspension.set(SUSPEND_REASON, true);
            perf.0 = true;
            if let Some(mut w) = winit {
                *w = waiting_mode();
            }
            let id = entry.id.clone();
            data.record_played(&id);
            running.0 = Some(RunningInfo { game, id, title, background_input: 0 });
        }
        Err(reason) => {
            warn!("could not start {}: {reason}", entry.id);
            ended.write(GameEnded::FailedToStart { title, reason });
        }
    }
}

fn count_background_input(mut running: ResMut<Running>, mut buttons: MessageReader<GamepadButtonChangedEvent>) {
    let n = buttons.read().count() as u32;
    if let Some(info) = running.0.as_mut() {
        info.background_input = info.background_input.saturating_add(n);
    }
}

fn poll_game(
    mut running: ResMut<Running>,
    mut suspension: ResMut<InputSuspension>,
    mut perf: ResMut<PerfPaused>,
    winit: Option<ResMut<WinitSettings>>,
    mut reload: MessageWriter<ReloadComfort>,
    mut ended: MessageWriter<GameEnded>,
    mut focus_return: ResMut<FocusReturn>,
    has_focus: Res<WindowHasFocus>,
    time: Res<Time<Real>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Some(exit) = running.0.as_ref().and_then(|r| r.game.poll()) else { return };
    let Some(info) = running.0.take() else { return };
    info!("{} ended: {} after {:.0?}", info.id, exit.detail, exit.ran_for);
    info!(
        "while {} ran, {} controller button change(s) reached the launcher in the background",
        info.id, info.background_input
    );

    suspension.set(SUSPEND_REASON, false);
    perf.0 = false;
    if let Some(mut w) = winit {
        *w = WinitSettings::game();
    }
    reload.write(ReloadComfort);
    ended.write(GameEnded::Finished { id: info.id, title: info.title, exit, log: info.game.log_path.clone() });

    if let Ok(mut window) = windows.single_mut() {
        if !has_focus.0 {
            // Bevy asks winit for focus when `focused` goes from false to true.
            window.focused = true;
        }
        *focus_return = FocusReturn { since: Some(time.elapsed_secs()), ..default() };
    }
}

/// Wait up to a second for focus; on Windows, minimise and restore the window if it didn't
/// come back (the foreground lock can refuse a plain request).
fn return_focus(
    mut focus_return: ResMut<FocusReturn>,
    has_focus: Res<WindowHasFocus>,
    time: Res<Time<Real>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Some(since) = focus_return.since else { return };
    let Ok(mut window) = windows.single_mut() else { return };
    let now = time.elapsed_secs();
    if has_focus.0 {
        info!("launcher has focus again after {:.2}s", now - since);
        *focus_return = FocusReturn::default();
        return;
    }
    if focus_return.restore_next {
        window.set_minimized(false);
        window.focused = true;
        focus_return.restore_next = false;
        return;
    }
    if now - since < 1.0 {
        return;
    }
    if cfg!(windows) && focus_return.attempts < 2 {
        warn!("focus did not come back; minimising and restoring the launcher window");
        window.set_minimized(true);
        focus_return.restore_next = true;
        focus_return.attempts += 1;
        focus_return.since = Some(now);
    } else {
        warn!("the launcher window did not get focus back; controllers may not respond until it is clicked");
        *focus_return = FocusReturn::default();
    }
}
