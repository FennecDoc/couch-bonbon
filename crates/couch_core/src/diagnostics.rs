//! On-screen diagnostics and a session log file, so hardware problems on the TV can be
//! reported without a debugger.
//!
//! - Toggle the overlay by holding Select (Create / − / View) for 1.5 s (or press F3 on the keyboard).
//!   Start with `--diagnostics` (or `COUCH_DIAGNOSTICS=1`) to show it from the first frame.
//! - Log file: `<save_dir>/logs/couch.log` (overwritten each run).
//! - `COUCH_AUTOSHOT=<file.png>` saves a screenshot after `COUCH_AUTOSHOT_FRAME` frames
//!   (default 120; or after `COUCH_AUTOSHOT_SECS` seconds) and then exits — used for headless
//!   verification.

use std::fs::{self, File};
use std::io::Write;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use crate::display::DisplayInfo;
use crate::input::{CouchAction, CouchInput};
use crate::settings::{Comfort, CouchSession};
use crate::ui::theme;

const HOLD_TO_TOGGLE_SECS: f32 = 1.5;

use std::sync::atomic::{AtomicBool, Ordering};

static PANIC_LOG_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Install a panic hook that also appends the panic to `<logs>/panic.log`, so a crash on
/// the TV leaves a trace even when no console is visible. Idempotent.
pub fn install_panic_hook() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(dir) = PANIC_LOG_DIR.get() {
                let _ = fs::create_dir_all(dir);
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("panic.log")) {
                    let bt = std::backtrace::Backtrace::force_capture();
                    let _ = writeln!(f, "{info}\n{bt}\n");
                }
            }
            crate::platform::allow_launcher_foreground(LAUNCHER_PID.get().copied());
            previous(info);
            // A release program the user started (the launcher, or a game run directly) has
            // no console: if it fails before its first frame (e.g. no usable graphics), say
            // so in a message box. Never for a game the launcher started (D-021, Phase 4 plan).
            // Never during a check run (CI, scripts): nobody is there to close the box.
            if !cfg!(debug_assertions)
                && LAUNCHER_PID.get().is_none()
                && !FIRST_FRAME.load(Ordering::Relaxed)
                && !is_check_run(std::env::args())
            {
                let what = info.payload_as_str().unwrap_or("unknown error");
                let log = PANIC_LOG_DIR.get().map(|d| d.join("panic.log").display().to_string()).unwrap_or_default();
                let title = APP_TITLE.get().map(String::as_str).unwrap_or("Couch Bonbon");
                crate::platform::show_error_box(
                    title,
                    &format!("{title} could not start.\n\n{what}\n\nDetails were written to:\n{log}"),
                );
            }
        }));
    });
}

/// `--self-check` / `--check-launch`: an unattended run that must never wait on a dialog.
fn is_check_run(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|a| a == "--self-check" || a == "--check-launch")
}

static LAUNCHER_PID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
static APP_TITLE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
static FIRST_FRAME: AtomicBool = AtomicBool::new(false);

/// Name used in the startup-failure message box.
pub fn set_app_title(title: &str) {
    let _ = APP_TITLE.set(title.to_string());
}

/// Runs in `Last`: from now on a panic is no longer a startup failure.
pub(crate) fn mark_first_frame() {
    FIRST_FRAME.store(true, Ordering::Relaxed);
}

/// Remember the launcher's process id so a panicking game can hand focus back.
pub fn set_launcher_pid(pid: Option<u32>) {
    if let Some(pid) = pid {
        let _ = LAUNCHER_PID.set(pid);
    }
}

/// Where [`install_panic_hook`] writes, once the session's directories are known.
pub fn set_panic_log_dir(dir: &std::path::Path) {
    let _ = PANIC_LOG_DIR.set(dir.to_path_buf());
}

#[derive(Resource, Default)]
pub struct DiagnosticsVisible(pub bool);

#[derive(Resource)]
pub(crate) struct SessionLog(Option<File>);

impl SessionLog {
    pub(crate) fn line(&mut self, msg: &str) {
        if let Some(f) = &mut self.0 {
            let _ = writeln!(f, "{msg}");
        }
    }
}

#[derive(Component)]
struct DiagnosticsOverlay;

#[derive(Component)]
struct DiagnosticsText;

pub(crate) struct DiagnosticsPlugin {
    pub title: String,
}

impl Plugin for DiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        let session = app.world().resource::<CouchSession>().clone();
        let file =
            fs::create_dir_all(&session.logs_dir).and_then(|_| File::create(session.logs_dir.join("couch.log"))).ok();
        let mut log = SessionLog(file);
        log.line(&format!(
            "{} — couch_core {} / contract {}",
            self.title,
            env!("CARGO_PKG_VERSION"),
            couch_contract::CONTRACT_VERSION
        ));
        log.line(&format!("launched by launcher: {}", session.launched_by_launcher()));
        log.line(&format!("comfort file: {}", session.comfort_path.display()));
        log.line(&format!("save dir: {}", session.save_dir.display()));
        if let Some(pkg) = app.world().get_resource::<crate::package::PackageContext>() {
            match &pkg.package {
                Some(p) => log.line(&format!(
                    "package: {} {} at {}",
                    p.manifest.package.id,
                    p.manifest.package.version,
                    p.root.display()
                )),
                None => log.line("package: none (development run)"),
            }
            if let Some(root) = &pkg.asset_root {
                log.line(&format!("asset root: {}", root.display()));
            }
        }
        for w in &session.warnings {
            warn!("{w}");
            log.line(&format!("WARNING: {w}"));
        }
        app.insert_resource(log)
            .insert_resource(DiagnosticsVisible(
                std::env::args().any(|a| a == "--diagnostics")
                    || std::env::var("COUCH_DIAGNOSTICS").is_ok_and(|v| v == "1"),
            ))
            .add_systems(Startup, spawn_overlay)
            .add_systems(Update, (toggle_overlay, update_overlay, log_changes, log_monitors, autoshot));
    }
}

fn spawn_overlay(mut commands: Commands, visible: Res<DiagnosticsVisible>) {
    commands.spawn((
        DiagnosticsOverlay,
        GlobalZIndex(2000),
        if visible.0 { Visibility::Visible } else { Visibility::Hidden },
        Node {
            position_type: PositionType::Absolute,
            left: px(24),
            top: px(24),
            padding: UiRect::all(px(20)),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.82)),
        children![(DiagnosticsText, crate::ui::text("", theme::FONT_MIN, theme::TEXT))],
    ));
}

fn toggle_overlay(
    input: Res<CouchInput>,
    keys: Res<ButtonInput<KeyCode>>,
    comfort: Res<crate::settings::Comfort>,
    time: Res<Time<Real>>,
    mut held: Local<f32>,
    mut visible: ResMut<DiagnosticsVisible>,
    mut overlay: Query<&mut Visibility, With<DiagnosticsOverlay>>,
) {
    let mut toggle = false;
    if input.pressed(CouchAction::Select) {
        let before = *held;
        *held += time.delta_secs();
        toggle = before < HOLD_TO_TOGGLE_SECS && *held >= HOLD_TO_TOGGLE_SECS;
    } else {
        *held = 0.0;
    }
    toggle |= comfort.settings.input.keyboard && keys.just_pressed(KeyCode::F3);
    if toggle {
        visible.0 = !visible.0;
    }
    if visible.is_changed() {
        for mut v in &mut overlay {
            *v = if visible.0 { Visibility::Visible } else { Visibility::Hidden };
        }
    }
}

fn describe(input: &CouchInput, display: &DisplayInfo, comfort: &Comfort, session: &CouchSession) -> String {
    let mut s = String::new();
    s += &format!("couch_core {}  contract {}\n", env!("CARGO_PKG_VERSION"), couch_contract::CONTRACT_VERSION);
    s += &format!(
        "Monitor: {}  {}x{}  {}\n",
        display.monitor_name.as_deref().unwrap_or("?"),
        display.monitor_size.x,
        display.monitor_size.y,
        display.refresh_hz.map(|h| format!("{h:.2} Hz")).unwrap_or_else(|| "? Hz".into())
    );
    s += &format!(
        "Window: {}x{}  scale factor {:.2}  UI scale {:.2}  present {:?}\n",
        display.window_size.x,
        display.window_size.y,
        display.scale_factor,
        display.ui_scale,
        display.present_mode.unwrap_or_default()
    );
    s += &format!("Gamepads: {}\n", input.pads.len());
    for pad in &input.pads {
        let active = if Some(pad.entity) == input.active_pad { " (active)" } else { "" };
        s += &format!(
            "  {}  vid {}  pid {}  -> {:?}{}\n",
            pad.name,
            pad.vendor_id.map(|v| format!("{v:04x}")).unwrap_or_else(|| "?".into()),
            pad.product_id.map(|v| format!("{v:04x}")).unwrap_or_else(|| "?".into()),
            pad.family,
            active
        );
    }
    s += &format!(
        "Prompts: {:?} (setting {:?})\nLast button: {}\n",
        input.glyph_family,
        comfort.settings.input.glyph_style,
        input.last_raw.as_deref().unwrap_or("-")
    );
    s += &format!("Stick: {:.2}, {:.2}\n", input.move_stick.x, input.move_stick.y);
    s += &format!("Comfort file: {}", session.comfort_path.display());
    s
}

fn update_overlay(
    visible: Res<DiagnosticsVisible>,
    input: Res<CouchInput>,
    display: Res<DisplayInfo>,
    comfort: Res<Comfort>,
    session: Res<CouchSession>,
    pacing: Res<crate::perf::FramePacing>,
    mut text: Query<&mut Text, With<DiagnosticsText>>,
) {
    if !visible.0 {
        return;
    }
    let mut t = describe(&input, &display, &comfort, &session);
    t += &format!(
        "\nFrames: median {:.1} ms  99% {:.1} ms  worst {:.1} ms  late {}/{}",
        pacing.p50_ms, pacing.p99_ms, pacing.max_ms, pacing.late, pacing.frames
    );
    for mut text in &mut text {
        if text.0 != t {
            text.0 = t.clone();
        }
    }
}

fn log_changes(
    display: Res<DisplayInfo>,
    input: Res<CouchInput>,
    mut log: ResMut<SessionLog>,
    mut last_pads: Local<usize>,
    mut last_raw: Local<Option<String>>,
) {
    if display.is_changed() && display.window_size != UVec2::ZERO {
        log.line(&format!("display: {:?}", *display));
    }
    if input.pads.len() != *last_pads {
        *last_pads = input.pads.len();
        for p in &input.pads {
            log.line(&format!("pad: {:?} vid={:?} pid={:?} family={:?}", p.name, p.vendor_id, p.product_id, p.family));
        }
    }
    if input.last_raw != *last_raw {
        *last_raw = input.last_raw.clone();
        if let Some(raw) = &*last_raw {
            log.line(&format!("button: {raw} (prompts {:?})", input.glyph_family));
        }
    }
}

/// Log every monitor (name, size, refresh, scale) so the `[display] monitor` setting can be filled in.
fn log_monitors(monitors: Query<&bevy::window::Monitor, Added<bevy::window::Monitor>>, mut log: ResMut<SessionLog>) {
    for m in &monitors {
        let line = format!(
            "monitor: name={:?} {}x{} refresh={:?}mHz scale={:.2}",
            m.name, m.physical_width, m.physical_height, m.refresh_rate_millihertz, m.scale_factor
        );
        info!("{line}");
        log.line(&line);
    }
}

fn autoshot(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut shot_at: Local<Option<u32>>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(path) = std::env::var("COUCH_AUTOSHOT") else { return };
    *frame += 1;
    // `COUCH_AUTOSHOT_SECS` (real time, for scripted input) wins over `COUCH_AUTOSHOT_FRAME`.
    let due = match std::env::var("COUCH_AUTOSHOT_SECS").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(secs) => time.elapsed_secs() >= secs,
        None => *frame >= std::env::var("COUCH_AUTOSHOT_FRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(120),
    };
    if due && shot_at.is_none() {
        *shot_at = Some(*frame);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if shot_at.is_some_and(|f| *frame == f + 30) {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn check_runs_never_show_dialogs() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter();
        assert!(super::is_check_run(args(&["game.exe", "--self-check"])));
        assert!(super::is_check_run(args(&["couch_launcher.exe", "--check-launch"])));
        assert!(!super::is_check_run(args(&["game.exe", "--windowed"])));
    }
}
