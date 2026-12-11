//! TV display handling (D-006): borderless fullscreen on the chosen monitor, V-Sync,
//! and 1080p-relative UI scaling that is independent of the OS DPI setting.

use bevy::{
    prelude::*,
    window::{Monitor, MonitorSelection, OnMonitor, PresentMode, PrimaryWindow, WindowMode, WindowResolution},
};
use couch_contract::{ComfortSettings, PresentModePref};

use crate::settings::{Comfort, CouchSession};

/// Height (in physical pixels) at which UI layouts are authored.
pub const REFERENCE_HEIGHT: f32 = 1080.0;

/// UI scale such that a layout authored for a 1080-pixel-tall screen covers the same
/// fraction of the screen at any resolution, regardless of the OS scale factor.
///
/// Bevy multiplies UI sizes by `UiScale * window_scale_factor` to get physical pixels,
/// so the OS factor is divided out here (a 4K TV at 150% Windows scaling gets 2160/1080 = 2x,
/// not 3x).
pub fn ui_scale_for(physical_height: u32, os_scale_factor: f32, user_multiplier: f32) -> f32 {
    let h = physical_height.max(1) as f32;
    let sf = if os_scale_factor.is_finite() && os_scale_factor > 0.0 { os_scale_factor } else { 1.0 };
    (h / (REFERENCE_HEIGHT * sf)) * user_multiplier
}

pub fn present_mode(pref: PresentModePref) -> PresentMode {
    match pref {
        PresentModePref::Fifo => PresentMode::Fifo,
        // Where the surface lacks Mailbox, Bevy tries Immediate (tearing, uncapped) before
        // Fifo; the frame cap (frame_cap.rs) keeps this mode from rendering flat out.
        PresentModePref::Mailbox => PresentMode::Mailbox,
    }
}

/// The primary window configuration used at startup.
pub(crate) fn initial_window(title: &str, session: &CouchSession, comfort: &ComfortSettings) -> Window {
    let mut window =
        Window { title: title.to_string(), present_mode: present_mode(comfort.display.present_mode), ..default() };
    if session.windowed {
        window.resolution = WindowResolution::new(1280, 720);
        window.mode = WindowMode::Windowed;
    } else {
        // The saved monitor (if any) is applied once monitors are enumerated.
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
    }
    window
}

/// Display facts for diagnostics.
#[derive(Resource, Default, Clone, Debug)]
pub struct DisplayInfo {
    pub monitor_name: Option<String>,
    pub monitor_size: UVec2,
    pub refresh_hz: Option<f32>,
    pub window_size: UVec2,
    pub scale_factor: f32,
    pub present_mode: Option<PresentMode>,
    pub ui_scale: f32,
}

pub(crate) fn update_ui_scale(
    comfort: Res<Comfort>,
    window: Query<Ref<Window>, With<PrimaryWindow>>,
    mut ui_scale: ResMut<UiScale>,
) {
    let Ok(window) = window.single() else { return };
    if !(comfort.is_changed() || window.is_changed()) {
        return;
    }
    let s =
        ui_scale_for(window.resolution.physical_height(), window.resolution.scale_factor(), comfort.settings.ui_scale);
    if (ui_scale.0 - s).abs() > 1e-4 {
        ui_scale.0 = s;
    }
}

pub(crate) fn apply_display_settings(
    comfort: Res<Comfort>,
    session: Res<CouchSession>,
    monitors: Query<(Entity, &Monitor)>,
    added: Query<(), Added<Monitor>>,
    mut window: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !(comfort.is_changed() || !added.is_empty()) {
        return;
    }
    let Ok(mut window) = window.single_mut() else { return };
    let mode = present_mode(comfort.settings.display.present_mode);
    if window.present_mode != mode {
        window.present_mode = mode;
    }
    if session.windowed {
        return;
    }
    let wanted =
        comfort.settings.display.monitor.as_deref().or(session.launch.as_ref().and_then(|l| l.monitor.as_deref()));
    let selection = wanted
        .and_then(|name| monitors.iter().find(|(_, m)| m.name.as_deref() == Some(name)))
        .map(|(e, _)| MonitorSelection::Entity(e))
        .unwrap_or(MonitorSelection::Primary);
    let target = WindowMode::BorderlessFullscreen(selection);
    if window.mode != target {
        window.mode = target;
    }
}

pub(crate) fn update_display_info(
    window: Query<(&Window, Option<&OnMonitor>), With<PrimaryWindow>>,
    monitors: Query<&Monitor>,
    ui_scale: Res<UiScale>,
    mut info: ResMut<DisplayInfo>,
) {
    let Ok((window, on_monitor)) = window.single() else { return };
    let monitor = on_monitor.and_then(|m| monitors.get(m.0).ok());
    let next = DisplayInfo {
        monitor_name: monitor.and_then(|m| m.name.clone()),
        monitor_size: monitor.map(|m| UVec2::new(m.physical_width, m.physical_height)).unwrap_or_default(),
        refresh_hz: monitor.and_then(|m| m.refresh_rate_millihertz).map(|mhz| mhz as f32 / 1000.0),
        window_size: UVec2::new(window.resolution.physical_width(), window.resolution.physical_height()),
        scale_factor: window.resolution.scale_factor(),
        present_mode: Some(window.present_mode),
        ui_scale: ui_scale.0,
    };
    if format!("{next:?}") != format!("{:?}", *info) {
        *info = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_scale_is_resolution_relative_and_dpi_independent() {
        assert!((ui_scale_for(1080, 1.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((ui_scale_for(2160, 1.0, 1.0) - 2.0).abs() < 1e-6);
        // 4K TV with 150% Windows scaling: total physical multiplier must still be 2x.
        let s = ui_scale_for(2160, 1.5, 1.0);
        assert!((s * 1.5 - 2.0).abs() < 1e-6);
        // 1080p with 125% scaling.
        assert!((ui_scale_for(1080, 1.25, 1.0) * 1.25 - 1.0).abs() < 1e-6);
        // User multiplier stacks.
        assert!((ui_scale_for(1080, 1.0, 1.5) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn ui_scale_guards_bad_input() {
        assert!(ui_scale_for(0, 0.0, 1.0).is_finite());
        assert!(ui_scale_for(1080, f32::NAN, 1.0).is_finite());
    }
}
