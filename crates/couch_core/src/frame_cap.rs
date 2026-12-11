//! Frame cap (Phase 7, D-033): every app built on `couch_core` renders at most
//! `[graphics] frame_cap` frames per second, in both V-Sync modes.
//!
//! The cap always divides the refresh rate evenly (see
//! [`couch_contract::FrameCap::effective_fps`]). At the end of each frame the main thread
//! sleeps until the next frame's start, waking ~1.5 ms early and spinning the rest so a
//! coarse OS timer doesn't make frames late. Under strict V-Sync (Fifo), a cap within 5% of
//! the refresh rate does nothing: V-Sync already paces frames there.

use std::time::{Duration, Instant};

use bevy::{prelude::*, window::PrimaryWindow};
use couch_contract::PresentModePref;

use crate::display::DisplayInfo;
use crate::settings::Comfort;

/// Wake this long before the deadline and spin the rest.
const SPIN: Duration = Duration::from_micros(1500);

/// The cap in effect, for diagnostics and frame-pacing stats.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct FrameCapState {
    /// Frames per second the limiter holds to, or `None` when it isn't limiting.
    pub fps: Option<f32>,
}

#[derive(Resource, Default)]
struct Limiter {
    deadline: Option<Instant>,
}

pub(crate) struct FrameCapPlugin;

impl Plugin for FrameCapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameCapState>()
            .init_resource::<Limiter>()
            .add_systems(PostUpdate, update_cap)
            .add_systems(Last, limit.after(crate::perf::PerfSystems));
    }
}

/// Frames per second to limit to, or `None` to leave pacing to V-Sync / the display.
pub fn limiter_fps(
    cap: couch_contract::FrameCap,
    refresh_hz: Option<f32>,
    present_mode: PresentModePref,
) -> Option<f32> {
    let fps = cap.effective_fps(refresh_hz)?;
    match (present_mode, refresh_hz) {
        (PresentModePref::Fifo, Some(r)) if fps >= r * 0.95 => None,
        _ => Some(fps),
    }
}

fn update_cap(comfort: Res<Comfort>, display: Res<DisplayInfo>, mut state: ResMut<FrameCapState>) {
    let fps =
        limiter_fps(comfort.settings.graphics.frame_cap, display.refresh_hz, comfort.settings.display.present_mode);
    if state.fps != fps {
        info!("frame cap: {}", fps.map_or("none (V-Sync paces frames)".into(), |f| format!("{f:.1} fps")));
        state.fps = fps;
    }
}

/// How long to wait at `now`, and the next frame's start. A frame that is already past
/// its deadline (a slow frame, or the app idling in a low-power update mode) starts a
/// new rhythm instead of trying to catch up.
pub fn next_wait(now: Instant, deadline: Option<Instant>, period: Duration) -> (Duration, Instant) {
    match deadline {
        Some(d) if d > now => (d - now, d + period),
        _ => (Duration::ZERO, now + period),
    }
}

fn limit(state: Res<FrameCapState>, mut limiter: ResMut<Limiter>, window: Query<(), With<PrimaryWindow>>) {
    let Some(fps) = state.fps.filter(|f| *f > 0.0) else {
        limiter.deadline = None;
        return;
    };
    // Headless (tests, no window): nothing is presented, so nothing to pace.
    if window.is_empty() {
        return;
    }
    let period = Duration::from_secs_f64(1.0 / fps as f64);
    let (wait, next) = next_wait(Instant::now(), limiter.deadline, period);
    limiter.deadline = Some(next);
    if wait.is_zero() {
        return;
    }
    let until = Instant::now() + wait;
    if wait > SPIN {
        std::thread::sleep(wait - SPIN);
    }
    while Instant::now() < until {
        std::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use couch_contract::FrameCap;

    #[test]
    fn fifo_at_the_refresh_rate_needs_no_limiter() {
        assert_eq!(limiter_fps(FrameCap::Auto, Some(60.0), PresentModePref::Fifo), None);
        assert_eq!(limiter_fps(FrameCap::Fps(60), Some(59.94), PresentModePref::Fifo), None);
        assert_eq!(limiter_fps(FrameCap::Auto, Some(144.0), PresentModePref::Fifo), Some(72.0));
        assert_eq!(limiter_fps(FrameCap::Off, Some(144.0), PresentModePref::Fifo), None);
    }

    #[test]
    fn low_latency_is_always_capped_unless_off() {
        assert_eq!(limiter_fps(FrameCap::Auto, Some(60.0), PresentModePref::Mailbox), Some(60.0));
        assert_eq!(limiter_fps(FrameCap::Auto, None, PresentModePref::Mailbox), Some(60.0));
        assert_eq!(limiter_fps(FrameCap::Off, Some(60.0), PresentModePref::Mailbox), None);
    }

    #[test]
    fn waits_keep_a_steady_rhythm_and_never_catch_up() {
        let t0 = Instant::now();
        let p = Duration::from_millis(16);
        let (w, d1) = next_wait(t0, None, p);
        assert_eq!((w, d1), (Duration::ZERO, t0 + p));
        // A quick frame waits for the rest of its period.
        let (w, d2) = next_wait(t0 + Duration::from_millis(5), Some(d1), p);
        assert_eq!(w, Duration::from_millis(11));
        assert_eq!(d2, t0 + 2 * p);
        // A slow frame doesn't wait and starts a new rhythm.
        let late = t0 + Duration::from_millis(100);
        assert_eq!(next_wait(late, Some(d2), p), (Duration::ZERO, late + p));
    }

    /// Measures how precisely this OS sleeps for 1 ms (printed; run with `--nocapture`).
    /// Decides whether Windows needs a finer timer (plan risk: coarse sleeps).
    #[test]
    fn sleep_precision_is_reported() {
        let mut over = Vec::new();
        for _ in 0..50 {
            let t = Instant::now();
            std::thread::sleep(Duration::from_millis(1));
            over.push(t.elapsed().as_secs_f64() * 1000.0 - 1.0);
        }
        over.sort_by(f64::total_cmp);
        println!("sleep(1 ms) overshoot: median {:.2} ms, 90% {:.2} ms, worst {:.2} ms", over[25], over[45], over[49]);
    }
}
