//! Closing a frozen game from the controller (D-028).
//!
//! A game started by the launcher runs a small **lifeline thread** next to Bevy. It has
//! its own controller reader, so it keeps working when the game's main thread is stuck
//! (and the game window has focus, so Windows delivers controller input to it).
//!
//! - Every frame the game writes a heartbeat ([`beat`], in `Last`).
//! - When no frame has been drawn for [`STALE_AFTER`] and Select + Pause are held together
//!   on one controller for [`HOLD`], the thread writes one line to the game's logs and ends
//!   the process at once with [`CLOSED_BY_PLAYER_EXIT`]. The launcher then says "You closed
//!   … with the controller."
//! - A game that is still drawing ignores the hold, so a long press never throws away
//!   progress in a working game (its pause menu has Quit).
//!
//! The thread never waits on anything the stuck main thread might hold: it writes through
//! file handles it opened itself (not stdout, `tracing` or Bevy) and ends the process with
//! the operating system's immediate exit ([`crate::platform::exit_now`]), skipping
//! shutdown code such as graphics drivers' exit handlers.
//!
//! Off switch: `lifeline = false` under `[input]` in `comfort.toml`.
//!
//! Tests: `--freeze-test` stops the game for good (after the first frames with a window,
//! at once in `--self-check` mode). `--freeze-test=hold` also feeds the thread a simulated
//! hold one second after start, so the close can be checked without a controller.
//! Debug builds: `COUCH_LIFELINE_SIMULATE=1` simulates the same hold in any launched game
//! (a running game must ignore it; it closes once the menu's Freeze test stops it).

use std::{
    collections::HashMap,
    fs::File,
    io::Write,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use couch_contract::CLOSED_BY_PLAYER_EXIT;

/// How long Select + Pause must be held.
pub const HOLD: Duration = Duration::from_secs(3);
/// How long without a frame before the game counts as stopped.
pub const STALE_AFTER: Duration = Duration::from_secs(2);
/// How often the thread looks at the controllers.
const TICK: Duration = Duration::from_millis(50);
/// When the simulated hold (`--freeze-test=hold`) starts, after the lifeline starts.
const SIMULATED_HOLD_FROM: Duration = Duration::from_secs(1);

static START: OnceLock<Instant> = OnceLock::new();
/// Milliseconds after [`START`] of the last frame; 0 = no frame yet.
static LAST_FRAME_MS: AtomicU64 = AtomicU64::new(0);

fn start_time() -> Instant {
    *START.get_or_init(Instant::now)
}

/// Heartbeat: the game drew a frame (system in `Last`).
pub fn beat() {
    let ms = start_time().elapsed().as_millis().max(1) as u64;
    LAST_FRAME_MS.store(ms, Ordering::Relaxed);
}

/// Time since the last frame (or since start, before the first frame).
fn heartbeat_age(now: Instant) -> Duration {
    let start = start_time();
    let last = Duration::from_millis(LAST_FRAME_MS.load(Ordering::Relaxed));
    now.saturating_duration_since(start + last)
}

/// Tracks how long each controller has held the close buttons.
#[derive(Default, Debug)]
pub struct HoldTimer {
    held_since: HashMap<u64, Instant>,
}

impl HoldTimer {
    /// Feed the controllers seen now: `(pad, both buttons held)`. Returns whether any one
    /// pad has held both buttons for [`HOLD`] without letting go. Pads not listed (gone)
    /// start over.
    pub fn update(&mut self, now: Instant, pads: impl IntoIterator<Item = (u64, bool)>) -> bool {
        let mut seen = HashMap::new();
        for (pad, held) in pads {
            if held {
                let since = self.held_since.get(&pad).copied().unwrap_or(now);
                seen.insert(pad, since);
            }
        }
        self.held_since = seen;
        self.held_since.values().any(|since| now.saturating_duration_since(*since) >= HOLD)
    }
}

/// Whether the lifeline closes the game now.
pub fn should_close(held_long_enough: bool, heartbeat_age: Duration) -> bool {
    held_long_enough && heartbeat_age >= STALE_AFTER
}

/// Options for [`start`].
pub struct LifelineOptions<'a> {
    /// The game's own log (`couch.log`); the lifeline opens its own handle to it.
    pub log_path: &'a Path,
    /// `--freeze-test=hold`: pretend a controller holds the buttons from one second after start.
    pub simulate_hold: bool,
    /// The launcher's process, allowed to take the foreground back before the game ends.
    pub launcher_pid: Option<u32>,
}

/// Start the lifeline thread. Errors are logged and leave the game running as before.
pub fn start(opts: LifelineOptions) {
    let started = start_time();
    let mut outputs: Vec<File> = Vec::new();
    if let Some(dir) = opts.log_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match File::options().create(true).append(true).open(opts.log_path) {
        Ok(f) => outputs.push(f),
        Err(e) => eprintln!("lifeline: can't open {}: {e}", opts.log_path.display()),
    }
    // Our own copy of stderr (the launcher saves it as the game's last-run log): writing
    // through it doesn't take the lock Rust's `stderr()` uses, which a stuck thread may hold.
    if let Some(f) = own_stderr() {
        outputs.push(f);
    }
    let simulate = opts.simulate_hold;
    let launcher_pid = opts.launcher_pid;
    let spawned = std::thread::Builder::new().name("couch-lifeline".into()).spawn(move || {
        let mut pads = match gilrs::GilrsBuilder::new().build() {
            Ok(g) => Some(g),
            Err(e) => {
                write_line(
                    &mut outputs,
                    &format!("lifeline: no controller reader ({e}); closing from the controller is off"),
                );
                None
            }
        };
        let mut timer = HoldTimer::default();
        loop {
            let now = Instant::now();
            let mut held = Vec::new();
            if let Some(g) = pads.as_mut() {
                while g.next_event().is_some() {}
                for (id, pad) in g.gamepads() {
                    let both = pad.is_pressed(gilrs::Button::Select) && pad.is_pressed(gilrs::Button::Start);
                    held.push((usize::from(id) as u64, both));
                }
            }
            if simulate && now.saturating_duration_since(started) >= SIMULATED_HOLD_FROM {
                held.push((u64::MAX, true));
            }
            let age = heartbeat_age(now);
            if should_close(timer.update(now, held), age) {
                write_line(
                    &mut outputs,
                    &format!(
                        "couch: closed by the player (Select + Pause held) after {:.1} s without a frame",
                        age.as_secs_f32()
                    ),
                );
                // As after a crash: let the launcher bring its window back to the front.
                crate::platform::allow_launcher_foreground(launcher_pid);
                crate::platform::exit_now(CLOSED_BY_PLAYER_EXIT);
            }
            // Nothing held and no reader: nothing more to watch.
            if pads.is_none() && !simulate {
                return;
            }
            std::thread::sleep(TICK);
        }
    });
    if let Err(e) = spawned {
        eprintln!("lifeline: could not start ({e})");
    }
}

fn write_line(outputs: &mut [File], line: &str) {
    for f in outputs.iter_mut() {
        let _ = writeln!(f, "{line}");
        let _ = f.flush();
    }
}

fn own_stderr() -> Option<File> {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        std::io::stderr().as_fd().try_clone_to_owned().ok().map(File::from)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        std::io::stderr().as_handle().try_clone_to_owned().ok().map(File::from)
    }
    #[cfg(not(any(unix, windows)))]
    None
}

/// `--freeze-test`: stop this thread for good, as a frozen game would.
pub fn freeze_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn three_seconds_of_both_buttons_on_one_pad() {
        let t0 = Instant::now();
        let mut timer = HoldTimer::default();
        assert!(!timer.update(t0, [(1, true)]));
        assert!(!timer.update(at(t0, 2_900), [(1, true)]));
        assert!(timer.update(at(t0, 3_000), [(1, true)]));
    }

    #[test]
    fn letting_go_starts_over() {
        let t0 = Instant::now();
        let mut timer = HoldTimer::default();
        timer.update(t0, [(1, true)]);
        assert!(!timer.update(at(t0, 2_000), [(1, false)]));
        assert!(!timer.update(at(t0, 2_100), [(1, true)]));
        assert!(!timer.update(at(t0, 5_000), [(1, true)]));
        assert!(timer.update(at(t0, 5_100), [(1, true)]));
    }

    #[test]
    fn a_pad_that_disappears_starts_over() {
        let t0 = Instant::now();
        let mut timer = HoldTimer::default();
        timer.update(t0, [(1, true)]);
        assert!(!timer.update(at(t0, 1_000), []));
        assert!(!timer.update(at(t0, 3_500), [(1, true)]));
    }

    #[test]
    fn two_pads_do_not_combine() {
        let t0 = Instant::now();
        let mut timer = HoldTimer::default();
        // Pad 1 holds for 2 s, then pad 2 takes over: neither reaches 3 s on its own.
        timer.update(t0, [(1, true), (2, false)]);
        timer.update(at(t0, 2_000), [(1, false), (2, true)]);
        assert!(!timer.update(at(t0, 4_000), [(1, false), (2, true)]));
        assert!(timer.update(at(t0, 5_000), [(1, false), (2, true)]));
    }

    #[test]
    fn only_a_game_that_stopped_drawing_closes() {
        assert!(!should_close(true, Duration::from_millis(100)), "a healthy game ignores the hold");
        assert!(!should_close(true, Duration::from_millis(1_900)));
        assert!(should_close(true, STALE_AFTER));
        assert!(!should_close(false, Duration::from_secs(60)), "a frozen game without the hold keeps running");
    }

    #[test]
    fn heartbeat_age_follows_frames() {
        beat();
        assert!(heartbeat_age(Instant::now()) < Duration::from_millis(500));
        assert!(heartbeat_age(Instant::now() + Duration::from_secs(5)) >= Duration::from_secs(4));
    }
}
