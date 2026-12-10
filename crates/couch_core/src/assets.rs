//! Preloading of the assets a game declares in [`crate::CouchAppConfig::with_assets`].
//!
//! Everything is requested at startup, so a missing or broken file is reported at once
//! (log, session log, diagnostics) instead of when it is first needed mid-game. Games
//! gate their first screen on [`assets_ready`].

use bevy::{asset::LoadedUntypedAsset, asset::RecursiveDependencyLoadState, prelude::*};

use crate::diagnostics::SessionLog;

/// Asset paths (relative to the asset root) the game needs.
#[derive(Resource, Clone, Debug, Default)]
pub struct RequiredAssets(pub Vec<String>);

/// Progress of the startup preload.
#[derive(Resource, Debug, Default)]
pub struct AssetStatus {
    handles: Vec<(String, Handle<LoadedUntypedAsset>)>,
    pub loaded: usize,
    pub failed: Vec<String>,
    /// Every asset has either loaded or failed.
    pub settled: bool,
}

impl AssetStatus {
    pub fn total(&self) -> usize {
        self.handles.len()
    }
}

/// Run condition: every required asset has loaded (none failed).
pub fn assets_ready(status: Res<AssetStatus>) -> bool {
    status.settled && status.failed.is_empty()
}

pub(crate) struct AssetPreloadPlugin;

impl Plugin for AssetPreloadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RequiredAssets>()
            .init_resource::<AssetStatus>()
            .add_systems(PreStartup, start_preload)
            .add_systems(PreUpdate, track_preload);
    }
}

fn start_preload(required: Res<RequiredAssets>, server: Res<AssetServer>, mut status: ResMut<AssetStatus>) {
    status.handles = required.0.iter().map(|p| (p.clone(), server.load_builder().load_untyped(p.clone()))).collect();
    if status.handles.is_empty() {
        status.settled = true;
    }
}

fn track_preload(server: Res<AssetServer>, mut status: ResMut<AssetStatus>, mut log: ResMut<SessionLog>) {
    if status.settled {
        return;
    }
    let mut loaded = 0;
    let mut failed = Vec::new();
    let mut pending = 0;
    for (path, handle) in &status.handles {
        match server.recursive_dependency_load_state(handle.id()) {
            RecursiveDependencyLoadState::Loaded => loaded += 1,
            RecursiveDependencyLoadState::Failed(e) => failed.push(format!("{path}: {e}")),
            _ => pending += 1,
        }
    }
    status.loaded = loaded;
    if pending > 0 {
        return;
    }
    status.settled = true;
    let total = status.total();
    if failed.is_empty() {
        let line = format!("required assets: all {total} loaded");
        info!("{line}");
        log.line(&line);
    } else {
        let line = format!("required assets: {} of {total} FAILED", failed.len());
        error!("{line}");
        log.line(&line);
        for f in &failed {
            error!("asset failed: {f}");
            log.line(&format!("asset failed: {f}"));
        }
    }
    status.failed = failed;
}
