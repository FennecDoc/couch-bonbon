//! Turning a game's exit into words for the recovery notice (no Bevy).

use std::time::Duration;

use crate::supervisor::GameExit;

/// Longest "what happened" text shown on the TV.
const MAX_CHARS: usize = 300;
/// A crash this soon after starting counts towards the crash-loop guard.
pub const QUICK_CRASH: Duration = Duration::from_secs(10);
/// After this many quick crashes in a row, "Try again" is no longer offered.
pub const MAX_QUICK_CRASHES: u32 = 3;

fn shorten(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= MAX_CHARS {
        return s.to_string();
    }
    let mut out: String = s.chars().take(MAX_CHARS - 1).collect();
    out.push('\u{2026}');
    out
}

/// The message of the last Rust panic in a game's captured output, if any.
///
/// Rust prints `thread 'main' (…) panicked at src/x.rs:1:2:` followed by the message
/// on the next line(s), then `note: …` or a backtrace.
pub fn panic_message(log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().collect();
    let start = lines.iter().rposition(|l| l.contains(" panicked at "))?;
    let header = lines[start];
    // Older format: "thread 'main' panicked at 'message', src/x.rs:1:2".
    if let Some(rest) = header.split(" panicked at '").nth(1) {
        return Some(shorten(rest.rsplit_once("', ").map_or(rest, |(m, _)| m)));
    }
    let msg: Vec<&str> = lines[start + 1..]
        .iter()
        .take_while(|l| !l.starts_with("note:") && !l.starts_with("stack backtrace:") && !l.contains(" panicked at "))
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(4)
        .collect();
    (!msg.is_empty()).then(|| shorten(&msg.join(" ")))
}

/// Plain words for an exit code.
pub fn exit_code_text(exit: &GameExit) -> String {
    let Some(code) = exit.code else { return format!("It stopped ({}).", exit.detail) };
    match code as u32 {
        101 => "It hit an error it couldn't recover from.".into(),
        0xC000_0005 => "It crashed: it tried to use memory it wasn't allowed to (access violation).".into(),
        0xC000_0409 => "It stopped itself after detecting a serious problem.".into(),
        0xC000_00FD => "It crashed: it ran out of stack space.".into(),
        0xC000_0374 => "It crashed: its memory got corrupted.".into(),
        0xC000_013A => "It was closed from the keyboard, or its console window was closed.".into(),
        0xC000_0135 | 0xC000_007B => "Windows couldn't load a file the game needs (a DLL).".into(),
        1 => "It stopped with an error (exit code 1).".into(),
        c if c >= 0xC000_0000 => format!("It crashed (Windows error {c:#010X})."),
        _ => format!("It stopped with exit code {code}."),
    }
}

/// Whether the player closed a frozen game from the controller (D-028).
pub fn closed_by_player(exit: &GameExit) -> bool {
    exit.code == Some(couch_contract::CLOSED_BY_PLAYER_EXIT)
}

/// Title of the notice after a game ended badly.
pub fn notice_title(game: &str, exit: &GameExit) -> String {
    if closed_by_player(exit) {
        format!("You closed {game} with the controller")
    } else {
        format!("{game} closed unexpectedly")
    }
}

/// One line saying what happened: the panic message if the game printed one, otherwise
/// what the exit code means.
pub fn what_happened(exit: &GameExit, log: &str) -> String {
    if closed_by_player(exit) {
        return "It had stopped responding, so holding Select + Pause closed it.".into();
    }
    if exit.code == Some(couch_contract::LAUNCH_REFUSED_EXIT)
        && let Some(line) = log.lines().rev().find(|l| l.starts_with("couch: launch refused:"))
    {
        let why = line.trim_start_matches("couch: launch refused:").trim();
        return shorten(&format!("It refused to start: {why}"));
    }
    match panic_message(log) {
        Some(msg) => format!("It hit an error: {msg}"),
        None => exit_code_text(exit),
    }
}

/// Counts quick crashes of the same game in a row.
#[derive(Debug, Default, Clone)]
pub struct CrashStreak {
    id: Option<String>,
    count: u32,
}

impl CrashStreak {
    /// Record how a game ended; returns whether "Try again" should still be offered.
    pub fn record(&mut self, id: &str, exit: &GameExit) -> bool {
        if exit.success || exit.ran_for >= QUICK_CRASH {
            self.id = None;
            self.count = 0;
            return true;
        }
        if self.id.as_deref() == Some(id) {
            self.count += 1;
        } else {
            self.id = Some(id.to_string());
            self.count = 1;
        }
        self.count < MAX_QUICK_CRASHES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exit(code: Option<i32>, secs: u64) -> GameExit {
        GameExit {
            success: code == Some(0),
            code,
            detail: code.map_or("terminated by signal 9".into(), |c| format!("exit code {c}")),
            ran_for: Duration::from_secs(secs),
        }
    }

    #[test]
    fn finds_the_panic_message() {
        let log = "INFO starting\n\nthread 'main' (4242) panicked at apps/comfort_lab/src/main.rs:12:5:\nCrash test: asked to crash\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";
        assert_eq!(panic_message(log).unwrap(), "Crash test: asked to crash");
        let multi = "thread 'main' panicked at src/a.rs:1:1:\nfirst line\nsecond line\nstack backtrace:\n  0: x";
        assert_eq!(panic_message(multi).unwrap(), "first line second line");
        let old = "thread 'main' panicked at 'old style', src/a.rs:1:1\n";
        assert_eq!(panic_message(old).unwrap(), "old style");
        assert!(panic_message("all fine\n").is_none());
        let long = format!("thread 'main' panicked at a.rs:1:1:\n{}\n", "x".repeat(1000));
        assert_eq!(panic_message(&long).unwrap().chars().count(), MAX_CHARS);
    }

    #[test]
    fn closing_from_the_controller_is_not_called_a_crash() {
        let e = exit(Some(couch_contract::CLOSED_BY_PLAYER_EXIT), 40);
        assert_eq!(notice_title("Comfort Lab", &e), "You closed Comfort Lab with the controller");
        assert_eq!(
            what_happened(&e, "couch: closed by the player (Select + Pause held) after 12.0 s without a frame\n"),
            "It had stopped responding, so holding Select + Pause closed it."
        );
        assert_eq!(notice_title("Comfort Lab", &exit(Some(3), 40)), "Comfort Lab closed unexpectedly");
    }

    #[test]
    fn last_panic_wins() {
        let log = "thread 'a' panicked at a.rs:1:1:\nfirst\nthread 'main' panicked at b.rs:2:2:\nsecond\n";
        assert_eq!(panic_message(log).unwrap(), "second");
    }

    #[test]
    fn exit_codes_in_words() {
        assert!(exit_code_text(&exit(Some(101), 1)).contains("error"));
        assert!(exit_code_text(&exit(Some(0xC000_0005_u32 as i32), 1)).contains("access violation"));
        assert!(exit_code_text(&exit(Some(0xC000_0135_u32 as i32), 1)).contains("DLL"));
        assert!(exit_code_text(&exit(Some(0xC0AB_0001_u32 as i32), 1)).contains("0xC0AB0001"));
        assert_eq!(exit_code_text(&exit(Some(3), 1)), "It stopped with exit code 3.");
        assert!(exit_code_text(&exit(None, 1)).contains("signal 9"));
        assert!(what_happened(&exit(Some(101), 1), "thread 'main' panicked at a.rs:1:1:\nboom\n").contains("boom"));
        let refused =
            "couch: launch refused: the launcher uses contract 0.99.0, but this game was built for contract 0.1.0\n";
        assert_eq!(
            what_happened(&exit(Some(78), 0), refused),
            "It refused to start: the launcher uses contract 0.99.0, but this game was built for contract 0.1.0"
        );
    }

    #[test]
    fn crash_loop_guard() {
        let mut s = CrashStreak::default();
        assert!(s.record("a", &exit(Some(1), 2)));
        assert!(s.record("a", &exit(Some(1), 2)));
        assert!(!s.record("a", &exit(Some(1), 2)), "third quick crash in a row");
        assert!(s.record("b", &exit(Some(1), 2)), "another game starts a new streak");
        assert!(s.record("b", &exit(Some(1), 60)), "a crash after a while resets");
        assert!(s.record("b", &exit(Some(1), 2)));
        assert!(s.record("b", &exit(Some(0), 2)), "a clean exit resets");
    }
}
