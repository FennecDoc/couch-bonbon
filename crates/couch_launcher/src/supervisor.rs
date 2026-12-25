//! Starting a game as its own process and waiting for it to end (no Bevy).
//!
//! The game gets the launch contract in `COUCH_LAUNCH`, runs with its package folder as
//! working directory, and writes stdout/stderr to a log file. A background thread waits
//! for it and reports the exit over a channel, then calls `wake` so the launcher's event
//! loop reacts at once instead of on its next low-power tick.
//!
//! The thread checks for the exit every 50 ms (instead of blocking in `wait`) so that
//! [`RunningGame::kill`] can end a game that must not run any longer (checks that
//! overran their time limit).

use std::{
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use couch_contract::{LaunchContext, launch::LAUNCH_ENV};

/// How often the waiting thread checks whether the game has ended.
const POLL_EVERY: Duration = Duration::from_millis(50);

/// Development and build variables that must not leak from the launcher into a game.
/// An explicit list (not a prefix match), so real configuration such as
/// `COUCH_BONBON_HOME` still reaches the game.
pub const STRIPPED_ENV: &[&str] = &[
    LAUNCH_ENV,
    "COUCH_AUTOSHOT",
    "COUCH_AUTOSHOT_FRAME",
    "COUCH_AUTOSHOT_SECS",
    "COUCH_DIAGNOSTICS",
    "COUCH_FAKE_PADS",
    "COUCH_PERF_LOG",
    "COUCH_SCRIPT",
    "COUCH_WINDOWED",
    "COUCH_CHILD_ENV",
    "COUCH_LIFELINE_SIMULATE",
    "COUCH_NO_SPLASH",
    "COUCH_SPLASH_AT",
    "BONBON_PHOTO",
    "BONBON_ROUND_SECS",
    "COMFORT_LAB_PHOTO",
    "FIREFLY_PHOTO",
    "FIREFLY_ROUND_SECS",
    "BEVY_ASSET_ROOT",
    "CARGO_MANIFEST_DIR",
    "CARGO_PKG_NAME",
    "CARGO_TARGET_DIR",
];

/// Debug builds only: `COUCH_CHILD_ENV="NAME=value|NAME2=value"` is passed to the game
/// (used to script the game in end-to-end runs). `|` separates, because scripts use `;`.
pub const CHILD_ENV: &str = "COUCH_CHILD_ENV";

/// What to start.
#[derive(Clone, Debug)]
pub struct LaunchSpec {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    pub context: LaunchContext,
    /// Where the game's console output goes.
    pub log_path: PathBuf,
    /// Extra variables for the child (applied after stripping).
    pub extra_env: Vec<(String, String)>,
}

/// How a game ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameExit {
    pub success: bool,
    pub code: Option<i32>,
    /// Human-readable cause: "exit code 3", "terminated by signal 9", or a wait error.
    pub detail: String,
    pub ran_for: Duration,
}

/// A game that has been started.
pub struct RunningGame {
    pub pid: u32,
    pub log_path: PathBuf,
    pub started: Instant,
    rx: Mutex<mpsc::Receiver<GameExit>>,
    kill: Arc<AtomicBool>,
}

impl RunningGame {
    /// The exit, once the game has ended.
    pub fn poll(&self) -> Option<GameExit> {
        self.rx.lock().ok()?.try_recv().ok()
    }

    /// Block until the game ends (checks and tests).
    pub fn wait(&self, timeout: Duration) -> Option<GameExit> {
        self.rx.lock().ok()?.recv_timeout(timeout).ok()
    }

    /// Ask the waiting thread to end the game at once. Its exit still arrives through
    /// [`Self::poll`] / [`Self::wait`] as usual (with `success: false`).
    pub fn kill(&self) {
        self.kill.store(true, Ordering::SeqCst);
    }

    /// Wait up to `limit`; if the game is still running then, end it and return its exit
    /// with `Err` (it overran). Used by checks so a stuck game fails a run instead of hanging it.
    pub fn wait_or_kill(&self, limit: Duration) -> Result<GameExit, GameExit> {
        if let Some(exit) = self.wait(limit) {
            return Ok(exit);
        }
        self.kill();
        Err(self.wait(Duration::from_secs(10)).unwrap_or(GameExit {
            success: false,
            code: None,
            detail: "could not be ended".into(),
            ran_for: self.started.elapsed(),
        }))
    }
}

/// Where the launcher keeps game logs: `<launcher logs>/games/<id>-last.log`.
pub fn game_log_path(launcher_logs: &Path, package_id: &str) -> PathBuf {
    launcher_logs.join("games").join(format!("{package_id}-last.log"))
}

/// Last check just before starting, in case the package changed on disk since the
/// library scan (defence in depth: the library should not offer such a game at all).
/// Re-reads the manifest, checks it fits this launcher's contract and that the
/// program file is there. Errors are user-facing reasons.
pub fn preflight(package: &couch_contract::Package) -> Result<couch_contract::Package, String> {
    let fresh = couch_contract::Package::load(&package.root).map_err(|e| format!("its package can't be read ({e})"))?;
    if let Err(m) = fresh.manifest.compatibility(&couch_contract::CONTRACT_VERSION) {
        return Err(match m {
            couch_contract::Mismatch::NeedsNewer => "it needs a newer Couch Bonbon".into(),
            couch_contract::Mismatch::NeedsOlder => "it was made for an older Couch Bonbon".into(),
        });
    }
    match fresh.executable() {
        Some(exe) if exe.is_file() => Ok(fresh),
        Some(exe) => Err(format!("the program file is missing ({})", exe.display())),
        None => Err("no version for this computer".into()),
    }
}

/// Build the launch for a ready package: launch contract, working dir, log file.
pub fn spec_for(
    package: &couch_contract::Package,
    paths: &couch_contract::CouchPaths,
    comfort_path: &Path,
    monitor: Option<String>,
    launcher_logs: &Path,
) -> Option<LaunchSpec> {
    let exe = package.executable()?;
    let m = &package.manifest;
    Some(LaunchSpec {
        exe,
        args: Vec::new(),
        working_dir: package.root.clone(),
        context: LaunchContext {
            contract_version: couch_contract::CONTRACT_VERSION,
            package_id: m.package.id.clone(),
            package_dir: package.root.clone(),
            comfort_path: comfort_path.to_path_buf(),
            save_dir: paths.save_dir(&m.capabilities.save_namespace),
            monitor,
            launcher_pid: Some(std::process::id()),
        },
        log_path: game_log_path(launcher_logs, &m.package.id),
        extra_env: Vec::new(),
    })
}

/// Parse `COUCH_CHILD_ENV`.
pub fn parse_child_env(s: &str) -> Vec<(String, String)> {
    s.split('|')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Start the game. Errors are user-facing reasons ("program file not found", …).
pub fn launch(spec: &LaunchSpec, wake: impl Fn() + Send + 'static) -> Result<RunningGame, String> {
    if !spec.exe.is_file() {
        return Err(format!("the program file is missing ({})", spec.exe.display()));
    }
    let log = open_log(&spec.log_path).map_err(|e| format!("could not create its log file: {e}"))?;
    let log_err = log.try_clone().map_err(|e| format!("could not create its log file: {e}"))?;

    let mut cmd = Command::new(&spec.exe);
    cmd.args(&spec.args)
        .current_dir(&spec.working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    for var in STRIPPED_ENV {
        cmd.env_remove(var);
    }
    cmd.env(LAUNCH_ENV, spec.context.to_env_value());
    for (k, v) in &spec.extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window on the TV; output already goes to the log file.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| format!("it could not be started ({e})"))?;
    let pid = child.id();
    let started = Instant::now();
    let (tx, rx) = mpsc::channel();
    let kill = Arc::new(AtomicBool::new(false));
    let kill_flag = kill.clone();
    std::thread::Builder::new()
        .name(format!("wait-game-{pid}"))
        .spawn(move || {
            let mut killed = false;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => {}
                    Err(e) => break Err(e),
                }
                if !killed && kill_flag.load(Ordering::SeqCst) {
                    killed = true;
                    let _ = child.kill();
                }
                std::thread::sleep(POLL_EVERY);
            };
            let exit = match status {
                Ok(status) => GameExit {
                    success: status.success() && !killed,
                    code: status.code(),
                    detail: if killed { "ended by the launcher".into() } else { describe(&status) },
                    ran_for: started.elapsed(),
                },
                Err(e) => GameExit {
                    success: false,
                    code: None,
                    detail: format!("lost track of the game ({e})"),
                    ran_for: started.elapsed(),
                },
            };
            let _ = tx.send(exit);
            wake();
        })
        .map_err(|e| format!("could not watch the game ({e})"))?;
    Ok(RunningGame { pid, log_path: spec.log_path.clone(), started, rx: Mutex::new(rx), kill })
}

fn open_log(path: &Path) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    File::create(path)
}

fn describe(status: &std::process::ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exit code {code}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return format!("terminated by signal {sig}");
        }
    }
    status.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    fn ctx(dir: &Path) -> LaunchContext {
        LaunchContext {
            contract_version: couch_contract::CONTRACT_VERSION,
            package_id: "org.test.game".into(),
            package_dir: dir.to_path_buf(),
            comfort_path: dir.join("comfort.toml"),
            save_dir: dir.join("saves"),
            monitor: None,
            launcher_pid: Some(std::process::id()),
        }
    }

    /// A shell that runs `script` (`sh -c` / `cmd /C`).
    fn shell(dir: &Path, script: &str) -> LaunchSpec {
        let (exe, flag) = if cfg!(windows) {
            (PathBuf::from(std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into())), "/C")
        } else {
            (PathBuf::from("/bin/sh"), "-c")
        };
        LaunchSpec {
            exe,
            args: vec![flag.into(), script.into()],
            working_dir: dir.to_path_buf(),
            context: ctx(dir),
            log_path: dir.join("logs").join("game-last.log"),
            extra_env: Vec::new(),
        }
    }

    #[test]
    fn reports_exit_codes_and_wakes() {
        let tmp = tempfile::tempdir().unwrap();
        let woke = Arc::new(AtomicBool::new(false));
        let w = woke.clone();
        let game = launch(&shell(tmp.path(), "exit 3"), move || w.store(true, Ordering::SeqCst)).unwrap();
        let exit = game.wait(Duration::from_secs(20)).expect("child ended");
        assert!(!exit.success);
        assert_eq!(exit.code, Some(3));
        assert_eq!(exit.detail, "exit code 3");
        // The wake call happens right after the send.
        for _ in 0..100 {
            if woke.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(woke.load(Ordering::SeqCst));

        let ok = launch(&shell(tmp.path(), "exit 0"), || {}).unwrap();
        assert!(ok.wait(Duration::from_secs(20)).unwrap().success);
    }

    #[test]
    fn a_stuck_game_can_be_ended_and_still_reports_its_exit() {
        let tmp = tempfile::tempdir().unwrap();
        // Long enough to be "stuck" for this test; short enough that a broken kill can't hang the run.
        let script = if cfg!(windows) { "ping -n 30 127.0.0.1 > nul" } else { "exec sleep 30" };
        let woke = Arc::new(AtomicBool::new(false));
        let w = woke.clone();
        let game = launch(&shell(tmp.path(), script), move || w.store(true, Ordering::SeqCst)).unwrap();
        let t = Instant::now();
        let exit = game.wait_or_kill(Duration::from_millis(300)).expect_err("still running at the limit");
        assert!(!exit.success);
        assert_eq!(exit.detail, "ended by the launcher");
        assert!(t.elapsed() < Duration::from_secs(10), "ended promptly ({:?})", t.elapsed());
        for _ in 0..100 {
            if woke.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(woke.load(Ordering::SeqCst), "the launcher is woken for a killed game too");

        // A game that ends in time is unaffected.
        let ok = launch(&shell(tmp.path(), "exit 0"), || {}).unwrap();
        assert!(ok.wait_or_kill(Duration::from_secs(20)).unwrap().success);
    }

    #[test]
    fn missing_program_is_a_clear_error() {
        let tmp = tempfile::tempdir().unwrap();
        let mut spec = shell(tmp.path(), "exit 0");
        spec.exe = tmp.path().join("bin").join("nope");
        let err = launch(&spec, || {}).err().unwrap();
        assert!(err.contains("missing"), "{err}");
    }

    #[test]
    fn child_gets_the_contract_and_a_clean_environment_and_its_output_is_logged() {
        let tmp = tempfile::tempdir().unwrap();
        let script = if cfg!(windows) { "set" } else { "env; pwd" };
        let mut spec = shell(tmp.path(), script);
        spec.extra_env = vec![("BONBON_TEST_EXTRA".into(), "yes".into())];
        // `cargo test` runs this process with CARGO_MANIFEST_DIR set; the child must not see it.
        let game = launch(&spec, || {}).unwrap();
        game.wait(Duration::from_secs(20)).unwrap();
        let out = std::fs::read_to_string(&spec.log_path).unwrap();
        let launch_line = out.lines().find(|l| l.starts_with("COUCH_LAUNCH=")).expect("COUCH_LAUNCH passed");
        let parsed = LaunchContext::from_env_value(launch_line.trim_start_matches("COUCH_LAUNCH=")).unwrap();
        assert_eq!(parsed.package_id, "org.test.game");
        assert!(out.contains("BONBON_TEST_EXTRA=yes"));
        assert!(!out.lines().any(|l| l.starts_with("CARGO_MANIFEST_DIR=")), "build variables are stripped");
        if !cfg!(windows) {
            assert!(out.contains(&tmp.path().display().to_string()), "runs in the package folder");
        }
    }

    #[test]
    fn child_env_parsing() {
        assert_eq!(
            parse_child_env("A=1| B=x=y; z||=bad"),
            vec![("A".into(), "1".into()), ("B".into(), "x=y; z".into())]
        );
    }
}
