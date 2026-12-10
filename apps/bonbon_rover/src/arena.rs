//! Arena layout (loaded from `assets/arena.toml`) and the arena's scenery.

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    prelude::*,
};
use serde::Deserialize;

pub const ARENA_PATH: &str = "arena.toml";

#[derive(Asset, TypePath, Debug, Clone, Deserialize)]
pub struct ArenaLayout {
    pub radius: f32,
    pub wall_height: f32,
    pub round_seconds: u32,
    pub bonbons_on_field: usize,
    pub floor_color: [f32; 3],
    pub wall_color: [f32; 3],
    #[serde(default)]
    pub pillars: Vec<Pillar>,
    pub spawns: Vec<Spawn>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pillar {
    pub pos: [f32; 2],
    pub radius: f32,
    pub height: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct Spawn {
    pub pos: [f32; 2],
    pub heading_deg: f32,
}

#[derive(Default, TypePath)]
pub struct ArenaLoader;

#[derive(Debug, thiserror::Error)]
pub enum ArenaLoadError {
    #[error("could not read arena: {0}")]
    Io(#[from] std::io::Error),
    #[error("arena.toml is not valid UTF-8")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("arena.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("arena.toml: {0}")]
    Invalid(String),
}

impl ArenaLayout {
    pub fn parse(text: &str) -> Result<Self, ArenaLoadError> {
        let layout: ArenaLayout = toml::from_str(text)?;
        if layout.spawns.len() < 2 {
            return Err(ArenaLoadError::Invalid("needs at least 2 spawns".into()));
        }
        if !(8.0..=80.0).contains(&layout.radius) {
            return Err(ArenaLoadError::Invalid("radius must be 8–80 m".into()));
        }
        Ok(layout)
    }
}

impl AssetLoader for ArenaLoader {
    type Asset = ArenaLayout;
    type Settings = ();
    type Error = ArenaLoadError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _ctx: &mut LoadContext<'_>,
    ) -> Result<ArenaLayout, ArenaLoadError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        ArenaLayout::parse(std::str::from_utf8(&bytes)?)
    }

    fn extensions(&self) -> &[&str] {
        &["toml"]
    }
}

pub fn rgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

/// Marker for everything spawned by [`spawn_arena`].
#[derive(Component)]
pub struct ArenaScenery;

pub fn spawn_arena(
    commands: &mut Commands,
    layout: &ArenaLayout,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let floor =
        materials.add(StandardMaterial { base_color: rgb(layout.floor_color), perceptual_roughness: 0.9, ..default() });
    commands.spawn((
        ArenaScenery,
        Mesh3d(meshes.add(Circle::new(layout.radius + 0.5).mesh().resolution(48))),
        MeshMaterial3d(floor),
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
    ));
    // Outer ground so the camera never sees the void.
    let outer = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.08, 0.12),
        perceptual_roughness: 1.0,
        ..default()
    });
    commands.spawn((
        ArenaScenery,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))),
        MeshMaterial3d(outer),
        Transform::from_xyz(0.0, -0.02, 0.0),
    ));

    // Low-poly wall: a ring of chunky segments.
    let segments = 36;
    let wall =
        materials.add(StandardMaterial { base_color: rgb(layout.wall_color), perceptual_roughness: 0.7, ..default() });
    let seg_len = std::f32::consts::TAU * (layout.radius + 0.6) / segments as f32 + 0.15;
    let seg_mesh = meshes.add(Cuboid::new(seg_len, layout.wall_height, 1.2));
    for i in 0..segments {
        let a = i as f32 / segments as f32 * std::f32::consts::TAU;
        let pos = Vec3::new(a.cos() * (layout.radius + 0.6), layout.wall_height / 2.0, a.sin() * (layout.radius + 0.6));
        commands.spawn((
            ArenaScenery,
            Mesh3d(seg_mesh.clone()),
            MeshMaterial3d(wall.clone()),
            Transform::from_translation(pos).looking_at(Vec3::new(0.0, pos.y, 0.0), Vec3::Y),
        ));
    }

    for p in &layout.pillars {
        let mat = materials.add(StandardMaterial { base_color: rgb(p.color), perceptual_roughness: 0.6, ..default() });
        commands.spawn((
            ArenaScenery,
            Mesh3d(meshes.add(Cylinder::new(p.radius, p.height).mesh().resolution(7))),
            MeshMaterial3d(mat),
            Transform::from_xyz(p.pos[0], p.height / 2.0, p.pos[1]),
        ));
        // A cap in a lighter tint for a toy-like look.
        let cap = materials.add(StandardMaterial {
            base_color: rgb(p.color).lighter(0.15),
            perceptual_roughness: 0.5,
            ..default()
        });
        commands.spawn((
            ArenaScenery,
            Mesh3d(meshes.add(Cylinder::new(p.radius * 1.12, 0.25).mesh().resolution(7))),
            MeshMaterial3d(cap),
            Transform::from_xyz(p.pos[0], p.height + 0.12, p.pos[1]),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_arena_parses() {
        let text = include_str!("../assets/arena.toml");
        let layout = ArenaLayout::parse(text).unwrap();
        assert!(layout.pillars.len() >= 3);
        for p in &layout.pillars {
            assert!(Vec2::from(p.pos).length() + p.radius < layout.radius, "pillar outside the arena");
        }
        for s in &layout.spawns {
            assert!(Vec2::from(s.pos).length() < layout.radius - 1.0);
        }
    }

    #[test]
    fn rejects_broken_layouts() {
        assert!(ArenaLayout::parse("radius = 3").is_err());
        let text = include_str!("../assets/arena.toml").replace("radius = 26.0", "radius = 2.0");
        assert!(ArenaLayout::parse(&text).is_err());
    }
}
