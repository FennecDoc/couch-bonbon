//! Session bootstrap (launch context, paths) and the live [`Comfort`] resource.

use std::path::PathBuf;

use bevy::prelude::*;
use couch_contract::{ComfortSettings, CouchPaths, LaunchContext};

use crate::package::{self, PackageContext};

/// How this process was started and where it must keep its files.
#[derive(Resource, Clone, Debug)]
pub struct CouchSession {
    /// Present when started by the launcher.
    pub launch: Option<LaunchContext>,
    pub comfort_path: PathBuf,
    /// Where this game must store saves, logs and keymaps.
    pub save_dir: PathBuf,
    /// Save namespace in effect (manifest's when running from a package).
    pub save_namespace: String,
    pub logs_dir: PathBuf,
    /// `--windowed` / `COUCH_WINDOWED=1`: run in a desktop window (development).
    pub windowed: bool,
    /// Problems found while starting (shown in diagnostics and logged).
    pub warnings: Vec<String>,
}

impl CouchSession {
    pub fn launched_by_launcher(&self) -> bool {
        self.launch.is_some()
    }
}

/// Live comfort settings. Mutate through `ResMut<Comfort>`; changes are persisted
/// to `comfort.toml` shortly after the last edit.
#[derive(Resource, Clone, Debug)]
pub struct Comfort {
    pub settings: ComfortSettings,
}

/// Bootstrap result used to configure the window before Bevy starts.
pub struct Boot {
    pub session: CouchSession,
    pub comfort: ComfortSettings,
    pub package: PackageContext,
}

pub(crate) fn boot(compiled_namespace: &str) -> Boot {
    let mut warnings = Vec::new();
    let args: Vec<String> = std::env::args().collect();
    let windowed = args.iter().any(|a| a == "--windowed")
        || std::env::var("COUCH_WINDOWED").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

    let launch = match LaunchContext::from_env() {
        Ok(l) => l,
        // A launcher started us with a context we can't accept (another contract version,
        // or garbage): refuse at once, before any window, so the launcher reports it.
        Err(e) => {
            eprintln!(
                "couch: launch refused: {e}. This game was built for Couch Bonbon contract {}.",
                couch_contract::CONTRACT_VERSION
            );
            std::process::exit(couch_contract::LAUNCH_REFUSED_EXIT);
        }
    };

    let paths = CouchPaths::discover().unwrap_or_else(|e| {
        warnings.push(format!("{e}; using ./couch_bonbon_data"));
        CouchPaths::portable(&PathBuf::from("couch_bonbon_data"))
    });

    let exe = std::env::current_exe().ok();
    let resolved = package::resolve(launch.as_ref(), exe.as_deref(), compiled_namespace);
    warnings.extend(resolved.warnings);
    let save_namespace = resolved.namespace;

    let (comfort_path, save_dir) = match &launch {
        Some(l) => (l.comfort_path.clone(), l.save_dir.clone()),
        None => (paths.comfort_file(), paths.save_dir(&save_namespace)),
    };
    let logs_dir = save_dir.join("logs");

    let outcome = ComfortSettings::load(&comfort_path);
    warnings.extend(outcome.warning);
    if let Err(e) = std::fs::create_dir_all(&save_dir) {
        warnings.push(format!("could not create save dir {}: {e}", save_dir.display()));
    }

    Boot {
        session: CouchSession { launch, comfort_path, save_dir, save_namespace, logs_dir, windowed, warnings },
        comfort: outcome.settings,
        package: PackageContext { package: resolved.package, asset_root: resolved.asset_root },
    }
}

/// Debounce for writing `comfort.toml`.
const SAVE_DELAY_SECS: f32 = 0.75;

#[derive(Resource, Default)]
pub(crate) struct PendingSave {
    since: Option<f32>,
    /// The last change came from disk ([`ReloadComfort`]): don't write it back.
    from_disk: bool,
}

/// Re-read `comfort.toml` and apply it (the launcher sends this when a game exits,
/// since the game may have changed settings).
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct ReloadComfort;

pub(crate) fn reload_comfort(
    mut requests: MessageReader<ReloadComfort>,
    mut comfort: ResMut<Comfort>,
    session: Res<CouchSession>,
    mut pending: ResMut<PendingSave>,
) {
    if requests.read().count() == 0 {
        return;
    }
    let outcome = ComfortSettings::load(&session.comfort_path);
    if let Some(w) = outcome.warning {
        warn!("{w}");
    }
    if outcome.settings != comfort.settings {
        info!("comfort settings reloaded from {}", session.comfort_path.display());
        comfort.settings = outcome.settings;
        pending.from_disk = true;
    }
}

pub(crate) fn persist_comfort(
    mut comfort: ResMut<Comfort>,
    session: Res<CouchSession>,
    time: Res<Time<Real>>,
    mut pending: ResMut<PendingSave>,
    mut exit: MessageReader<AppExit>,
) {
    let now = time.elapsed_secs();
    if std::mem::take(&mut pending.from_disk) {
        // Applied from disk; nothing to write.
    } else if comfort.is_changed() && !comfort.is_added() {
        // Keep values in range no matter who changed them.
        let clamped = comfort.settings.clone().clamped();
        if clamped != comfort.settings {
            comfort.bypass_change_detection().settings = clamped;
        }
        pending.since = Some(now);
    }
    let exiting = exit.read().count() > 0;
    if let Some(since) = pending.since
        && (exiting || now - since >= SAVE_DELAY_SECS)
    {
        pending.since = None;
        match comfort.settings.save(&session.comfort_path) {
            Ok(()) => info!("saved comfort settings to {}", session.comfort_path.display()),
            Err(e) => warn!("could not save comfort settings: {e}"),
        }
    }
}
