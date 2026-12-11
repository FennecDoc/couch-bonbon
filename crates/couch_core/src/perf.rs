//! Frame-pacing measurement: is the game presenting one frame per TV refresh?
//!
//! Frame intervals over the last 10 seconds give median / 99th-percentile / worst frame
//! times and a count of "late" frames (longer than 1.5 frame periods: a visible stutter).
//! The frame period is the refresh period, or the frame cap's when it is lower (Phase 7). Shown in the diagnostics overlay; a summary goes to the session
//! log every 30 s and at exit. `COUCH_PERF_LOG=1` also logs every second.
//!
//! The first 2 s and the second after a focus change are ignored (loading, alt-tab).

use std::collections::VecDeque;

use bevy::{prelude::*, window::WindowFocused};

use crate::diagnostics::SessionLog;
use crate::display::DisplayInfo;

const WINDOW_SECS: f32 = 10.0;
const SETTLE_SECS: f32 = 2.0;
const LATE_FACTOR: f32 = 1.5;

/// Current frame-pacing statistics.
#[derive(Resource, Debug, Default, Clone)]
pub struct FramePacing {
    pub refresh_hz: Option<f32>,
    /// Frames per second the app aims for: the refresh rate, or the frame cap if lower.
    pub target_hz: Option<f32>,
    pub p50_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
    /// Late frames within the window.
    pub late: usize,
    pub frames: usize,
    /// Late frames since start (after settling).
    pub late_total: u64,
    pub frames_total: u64,
}

impl FramePacing {
    pub fn summary(&self) -> String {
        format!(
            "frame pacing: {}{} | median {:.1} ms, 99% {:.1} ms, worst {:.1} ms | late {}/{} (last {WINDOW_SECS:.0} s), {}/{} overall",
            self.refresh_hz.map_or("refresh ?".into(), |h| format!("{h:.2} Hz")),
            match (self.target_hz, self.refresh_hz) {
                (Some(t), Some(r)) if (t - r).abs() > 0.01 => format!(", capped at {t:.1} fps"),
                (Some(t), None) => format!(", capped at {t:.1} fps"),
                _ => String::new(),
            },
            self.p50_ms,
            self.p99_ms,
            self.max_ms,
            self.late,
            self.frames,
            self.late_total,
            self.frames_total
        )
    }
}

/// Summary statistics of frame intervals (ms): (p50, p99, max, late count).
pub fn stats(intervals_ms: &[f32], refresh_hz: Option<f32>) -> (f32, f32, f32, usize) {
    if intervals_ms.is_empty() {
        return (0.0, 0.0, 0.0, 0);
    }
    let mut v = intervals_ms.to_vec();
    v.sort_by(f32::total_cmp);
    let pick = |q: f32| v[((v.len() - 1) as f32 * q).round() as usize];
    let late = refresh_hz.map_or(0, |hz| {
        let limit = 1000.0 / hz * LATE_FACTOR;
        intervals_ms.iter().filter(|d| **d > limit).count()
    });
    (pick(0.5), pick(0.99), *v.last().unwrap(), late)
}

#[derive(Resource, Default)]
struct Samples {
    /// (time, interval ms)
    buf: VecDeque<(f32, f32)>,
    settle_until: f32,
    last_publish: f32,
    last_log: f32,
    last_verbose: f32,
}

/// The frame-pacing sampler (in `Last`). The frame cap's sleep runs after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PerfSystems;

/// The frame rate frames are judged against: the refresh rate, or the cap if lower.
pub fn target_hz(refresh_hz: Option<f32>, cap_fps: Option<f32>) -> Option<f32> {
    match (refresh_hz, cap_fps) {
        (Some(r), Some(c)) => Some(r.min(c)),
        (r, c) => r.or(c),
    }
}

pub(crate) struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FramePacing>()
            .init_resource::<PerfPaused>()
            .insert_resource(Samples { settle_until: SETTLE_SECS, ..default() })
            .add_systems(Last, (sample, log_on_exit).in_set(PerfSystems));
    }
}

/// Stop collecting frame-pacing samples (the launcher sets this while a game runs, so
/// the game's run doesn't count as launcher stutter). Sampling resumes 1 s after clearing.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct PerfPaused(pub bool);

fn sample(
    time: Res<Time<Real>>,
    paused: Res<PerfPaused>,
    display: Res<DisplayInfo>,
    cap: Res<crate::frame_cap::FrameCapState>,
    mut focus: MessageReader<WindowFocused>,
    mut samples: ResMut<Samples>,
    mut pacing: ResMut<FramePacing>,
    mut log: ResMut<SessionLog>,
    mut verbose: Local<Option<bool>>,
) {
    let now = time.elapsed_secs();
    if focus.read().count() > 0 || paused.0 {
        samples.settle_until = samples.settle_until.max(now + 1.0);
    }
    let dt_ms = time.delta_secs() * 1000.0;
    let refresh = target_hz(display.refresh_hz, cap.fps);
    if now >= samples.settle_until && dt_ms > 0.0 {
        samples.buf.push_back((now, dt_ms));
        pacing.frames_total += 1;
        if refresh.is_some_and(|hz| dt_ms > 1000.0 / hz * LATE_FACTOR) {
            pacing.late_total += 1;
        }
    }
    while samples.buf.front().is_some_and(|(t, _)| now - t > WINDOW_SECS) {
        samples.buf.pop_front();
    }
    if now - samples.last_publish >= 0.5 {
        samples.last_publish = now;
        let ms: Vec<f32> = samples.buf.iter().map(|(_, d)| *d).collect();
        let (p50, p99, max, late) = stats(&ms, refresh);
        pacing.refresh_hz = display.refresh_hz;
        pacing.target_hz = refresh;
        pacing.p50_ms = p50;
        pacing.p99_ms = p99;
        pacing.max_ms = max;
        pacing.late = late;
        pacing.frames = ms.len();
    }
    let verbose = *verbose.get_or_insert_with(|| std::env::var("COUCH_PERF_LOG").is_ok_and(|v| v == "1"));
    if (verbose && now - samples.last_verbose >= 1.0) || now - samples.last_log >= 30.0 {
        samples.last_verbose = now;
        if now - samples.last_log >= 30.0 {
            samples.last_log = now;
        }
        let line = pacing.summary();
        info!("{line}");
        log.line(&line);
    }
}

fn log_on_exit(mut exit: MessageReader<AppExit>, pacing: Res<FramePacing>, mut log: ResMut<SessionLog>) {
    if exit.read().count() > 0 {
        log.line(&format!("at exit: {}", pacing.summary()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_60hz_has_no_late_frames() {
        let ms = vec![16.7; 600];
        let (p50, p99, max, late) = stats(&ms, Some(60.0));
        assert!((p50 - 16.7).abs() < 1e-3 && (p99 - 16.7).abs() < 1e-3 && (max - 16.7).abs() < 1e-3);
        assert_eq!(late, 0);
    }

    #[test]
    fn missed_vblanks_are_counted() {
        let mut ms = vec![16.7; 600];
        ms[100] = 33.4;
        ms[200] = 50.0;
        let (p50, _, max, late) = stats(&ms, Some(60.0));
        assert!((p50 - 16.7).abs() < 1e-3);
        assert_eq!(max, 50.0);
        assert_eq!(late, 2);
        assert_eq!(stats(&ms, None).3, 0, "unknown refresh: nothing is called late");
        assert_eq!(stats(&[], Some(60.0)), (0.0, 0.0, 0.0, 0));
    }

    #[test]
    fn capped_frames_are_judged_against_the_cap() {
        // 144 Hz screen capped at 72: a steady 13.9 ms frame is on time, not late.
        let ms = vec![13.9; 600];
        let t = target_hz(Some(144.0), Some(72.0));
        assert_eq!(t, Some(72.0));
        assert_eq!(stats(&ms, t).3, 0);
        assert_eq!(stats(&ms, Some(144.0)).3, 600, "judged against 144 Hz every frame would be late");
        assert_eq!(target_hz(None, Some(60.0)), Some(60.0));
        assert_eq!(target_hz(Some(60.0), None), Some(60.0));
    }
}
