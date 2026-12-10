//! Button prompts. PlayStation-style face buttons are drawn as generic geometric
//! shapes rasterised at startup; other families use letters. No trademarked artwork (D-010).

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::input::{ControllerFamily, CouchAction, CouchInput};
use crate::ui::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlyphShape {
    Cross,
    Circle,
    Square,
    Triangle,
}

/// What a prompt shows for an action on a controller family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphFace {
    Shape(GlyphShape),
    Text(&'static str),
}

/// Positional mapping from action to the label printed on that physical button.
pub fn glyph_face(family: ControllerFamily, action: CouchAction) -> GlyphFace {
    use CouchAction::*;
    use GlyphFace::*;
    match family {
        ControllerFamily::PlayStation => match action {
            Confirm => Shape(GlyphShape::Cross),
            Back => Shape(GlyphShape::Circle),
            Alt => Shape(GlyphShape::Square),
            Extra => Shape(GlyphShape::Triangle),
            Pause => Text("Options"),
            Select => Text("Create"),
            TabLeft => Text("L1"),
            TabRight => Text("R1"),
        },
        // Switch Pro: positional, so the bottom button (Confirm) is labelled B.
        ControllerFamily::Nintendo => match action {
            Confirm => Text("B"),
            Back => Text("A"),
            Alt => Text("Y"),
            Extra => Text("X"),
            Pause => Text("+"),
            Select => Text("-"),
            TabLeft => Text("L"),
            TabRight => Text("R"),
        },
        ControllerFamily::Generic => match action {
            Confirm => Text("A"),
            Back => Text("B"),
            Alt => Text("X"),
            Extra => Text("Y"),
            Pause => Text("Menu"),
            Select => Text("View"),
            TabLeft => Text("LB"),
            TabRight => Text("RB"),
        },
    }
}

/// Rasterise an anti-aliased white outline of `shape` into an RGBA8 buffer.
pub fn rasterize(shape: GlyphShape, size: u32) -> Vec<u8> {
    let s = size as f32;
    let c = Vec2::splat(s / 2.0);
    let r = s * 0.34;
    let half_w = s * 0.055;
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let tri = [c + Vec2::new(0.0, -r * 1.05), c + Vec2::new(r * 1.0, r * 0.68), c + Vec2::new(-r * 1.0, r * 0.68)];
    for y in 0..size {
        for x in 0..size {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let d = match shape {
                GlyphShape::Circle => ((p - c).length() - r).abs(),
                GlyphShape::Square => {
                    let q = (p - c).abs() - Vec2::splat(r * 0.85);
                    (q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0)).abs()
                }
                GlyphShape::Cross => {
                    let a = r * 0.9;
                    seg_dist(p, c + Vec2::new(-a, -a), c + Vec2::new(a, a)).min(seg_dist(
                        p,
                        c + Vec2::new(-a, a),
                        c + Vec2::new(a, -a),
                    ))
                }
                GlyphShape::Triangle => {
                    seg_dist(p, tri[0], tri[1]).min(seg_dist(p, tri[1], tri[2])).min(seg_dist(p, tri[2], tri[0]))
                }
            };
            let alpha = (half_w - d + 0.5).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            buf[i..i + 4].copy_from_slice(&[255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    buf
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

#[derive(Resource)]
pub struct GlyphImages {
    pub cross: Handle<Image>,
    pub circle: Handle<Image>,
    pub square: Handle<Image>,
    pub triangle: Handle<Image>,
}

impl GlyphImages {
    pub fn get(&self, shape: GlyphShape) -> Handle<Image> {
        match shape {
            GlyphShape::Cross => self.cross.clone(),
            GlyphShape::Circle => self.circle.clone(),
            GlyphShape::Square => self.square.clone(),
            GlyphShape::Triangle => self.triangle.clone(),
        }
    }
}

pub(crate) fn create_glyph_images(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    const SIZE: u32 = 96;
    let mut make = |shape| {
        images.add(Image::new(
            Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
            TextureDimension::D2,
            rasterize(shape, SIZE),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        ))
    };
    commands.insert_resource(GlyphImages {
        cross: make(GlyphShape::Cross),
        circle: make(GlyphShape::Circle),
        square: make(GlyphShape::Square),
        triangle: make(GlyphShape::Triangle),
    });
}

/// A button prompt badge that follows the active controller family.
/// Spawn it on an empty `Node`; the badge contents are managed automatically.
#[derive(Component, Clone, Copy, Debug)]
#[require(Node)]
pub struct ButtonGlyph(pub CouchAction);

/// Show a [`ButtonGlyph`] for a specific controller family instead of the active pad's
/// (e.g. on a join screen card belonging to one player).
#[derive(Component, Clone, Copy, Debug)]
pub struct GlyphFamilyOverride(pub ControllerFamily);

#[derive(Component)]
pub(crate) struct GlyphRendered(ControllerFamily);

pub(crate) fn update_glyphs(
    mut commands: Commands,
    input: Res<CouchInput>,
    images: Option<Res<GlyphImages>>,
    mut glyphs: Query<(
        Entity,
        &ButtonGlyph,
        &mut Node,
        &mut BackgroundColor,
        Option<&GlyphRendered>,
        Option<&GlyphFamilyOverride>,
    )>,
) {
    let Some(images) = images else { return };
    for (entity, glyph, mut node, mut bg, rendered, family_override) in &mut glyphs {
        let family = family_override.map_or(input.glyph_family, |o| o.0);
        if rendered.is_some_and(|r| r.0 == family) {
            continue;
        }
        let face = glyph_face(family, glyph.0);
        let wide = matches!(face, GlyphFace::Text(t) if t.chars().count() > 2);
        node.min_width = px(theme::GLYPH_SIZE);
        node.height = px(theme::GLYPH_SIZE);
        node.padding = UiRect::horizontal(px(if wide { 12.0 } else { 0.0 }));
        node.justify_content = JustifyContent::Center;
        node.align_items = AlignItems::Center;
        node.border_radius = BorderRadius::all(px(theme::GLYPH_SIZE / 2.0));
        *bg = BackgroundColor(theme::GLYPH_BG);
        // Applied as one world command that first checks the glyph still exists: the UI
        // around it may be rebuilt (despawned) in the same frame, e.g. the launcher's
        // library after a rescan.
        let image = match face {
            GlyphFace::Shape(shape) => Some(images.get(shape)),
            GlyphFace::Text(_) => None,
        };
        let label = match face {
            GlyphFace::Text(t) => t,
            GlyphFace::Shape(_) => "",
        };
        commands.queue(move |world: &mut World| {
            let Ok(mut e) = world.get_entity_mut(entity) else { return };
            e.despawn_related::<Children>();
            e.insert(GlyphRendered(family));
            match image {
                Some(image) => {
                    e.with_child((
                        ImageNode::new(image),
                        Node { width: px(theme::GLYPH_SIZE * 0.8), height: px(theme::GLYPH_SIZE * 0.8), ..default() },
                    ));
                }
                None => {
                    e.with_child((
                        Text::new(label),
                        TextFont { font_size: FontSize::Px(theme::GLYPH_FONT), ..default() },
                        TextColor(theme::TEXT),
                    ));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_is_positional() {
        assert_eq!(
            glyph_face(ControllerFamily::PlayStation, CouchAction::Confirm),
            GlyphFace::Shape(GlyphShape::Cross)
        );
        assert_eq!(glyph_face(ControllerFamily::Nintendo, CouchAction::Confirm), GlyphFace::Text("B"));
        assert_eq!(glyph_face(ControllerFamily::Nintendo, CouchAction::Back), GlyphFace::Text("A"));
        assert_eq!(glyph_face(ControllerFamily::Generic, CouchAction::Confirm), GlyphFace::Text("A"));
    }

    #[test]
    fn rasterized_shapes_have_ink_and_transparent_corners() {
        for shape in [GlyphShape::Cross, GlyphShape::Circle, GlyphShape::Square, GlyphShape::Triangle] {
            let buf = rasterize(shape, 64);
            assert_eq!(buf.len(), 64 * 64 * 4);
            let ink = buf.chunks(4).filter(|p| p[3] > 128).count();
            assert!(ink > 100, "{shape:?} has too little ink: {ink}");
            assert_eq!(buf[3], 0, "{shape:?} corner should be transparent");
        }
    }
}
