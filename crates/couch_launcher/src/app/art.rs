//! Package art (hero and icon PNGs). They live in each package, outside the launcher's
//! asset folder, so they are read and decoded on the I/O pool and added as images.

use std::path::{Path, PathBuf};

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    platform::collections::HashMap,
    prelude::*,
    tasks::{IoTaskPool, Task, block_on, futures_lite::future::poll_once},
    ui::widget::NodeImageMode,
};

pub struct ArtPlugin;

impl Plugin for ArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ArtCache>().add_systems(Update, (poll_art, apply_art).chain());
    }
}

enum ArtState {
    Loading(Task<Result<Image, String>>),
    Ready(Handle<Image>),
    Failed,
}

#[derive(Resource, Default)]
pub struct ArtCache {
    states: HashMap<PathBuf, ArtState>,
}

enum Lookup {
    Ready(Handle<Image>),
    Pending,
    Failed,
}

impl ArtCache {
    fn lookup(&mut self, path: &Path) -> Lookup {
        let state = self.states.entry(path.to_path_buf()).or_insert_with(|| {
            let p = path.to_path_buf();
            ArtState::Loading(IoTaskPool::get().spawn(async move { decode(&p) }))
        });
        match state {
            ArtState::Loading(_) => Lookup::Pending,
            ArtState::Ready(h) => Lookup::Ready(h.clone()),
            ArtState::Failed => Lookup::Failed,
        }
    }

    /// Forget everything (after a rescan, files may have changed).
    pub fn clear(&mut self) {
        self.states.clear();
    }
}

fn decode(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    Image::from_buffer(
        &bytes,
        ImageType::Extension(&ext),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .map_err(|e| e.to_string())
}

/// An `ImageNode` that shows a package image once it's loaded, and a flat colour until
/// then (or if the file is missing or broken).
#[derive(Component, Clone, Debug)]
#[require(ImageNode = ImageNode { image_mode: NodeImageMode::Stretch, ..default() }, BackgroundColor)]
pub struct ArtSlot {
    pub path: Option<PathBuf>,
    pub placeholder: Color,
    /// Colour multiplied over the loaded image (greyed-out cards use a dark grey).
    pub tint: Color,
    applied: bool,
}

impl ArtSlot {
    pub fn new(path: Option<PathBuf>, placeholder: Color) -> Self {
        Self { path, placeholder, tint: Color::WHITE, applied: false }
    }
    pub fn tinted(mut self, tint: Color) -> Self {
        self.tint = tint;
        self
    }
    /// Point the slot at another image (the hero banner changes with focus).
    pub fn set(&mut self, path: Option<PathBuf>, placeholder: Color, tint: Color) {
        if self.path != path || self.placeholder != placeholder || self.tint != tint {
            *self = Self { path, placeholder, tint, applied: false };
        }
    }
}

fn poll_art(mut cache: ResMut<ArtCache>, mut images: ResMut<Assets<Image>>) {
    for (path, state) in cache.states.iter_mut() {
        if let ArtState::Loading(task) = state
            && let Some(result) = block_on(poll_once(task))
        {
            *state = match result {
                Ok(image) => ArtState::Ready(images.add(image)),
                Err(e) => {
                    warn!("could not load {}: {e}", path.display());
                    ArtState::Failed
                }
            };
        }
    }
}

fn apply_art(mut cache: ResMut<ArtCache>, mut slots: Query<(&mut ArtSlot, &mut ImageNode, &mut BackgroundColor)>) {
    for (mut slot, mut node, mut bg) in &mut slots {
        if slot.applied {
            continue;
        }
        let lookup = match &slot.path {
            Some(p) => cache.lookup(p),
            None => Lookup::Failed,
        };
        match lookup {
            Lookup::Ready(handle) => {
                node.image = handle;
                node.color = slot.tint;
                bg.0 = Color::NONE;
                slot.applied = true;
            }
            // Placeholder as a background colour: an empty image would keep a square aspect.
            other => {
                node.image = Handle::default();
                node.color = Color::NONE;
                bg.0 = slot.placeholder;
                // Keep checking while it loads; stop once it has failed.
                slot.applied = matches!(other, Lookup::Failed);
            }
        }
    }
}
