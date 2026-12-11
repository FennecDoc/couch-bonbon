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

/// The label printed on `button` on a controller of `family`.
pub fn button_face(family: ControllerFamily, button: GamepadButton) -> GlyphFace {
    use GamepadButton as B;
    use GlyphFace::*;
    match family {
        ControllerFamily::PlayStation => match button {
            B::South => Shape(GlyphShape::Cross),
            B::East => Shape(GlyphShape::Circle),
            B::West => Shape(GlyphShape::Square),
            B::North => Shape(GlyphShape::Triangle),
            B::Start => Text("Options"),
            B::Select => Text("Create"),
            B::LeftTrigger => Text("L1"),
            B::RightTrigger => Text("R1"),
            _ => Text("?"),
        },
        ControllerFamily::Nintendo => match button {
            B::South => Text("B"),
            B::East => Text("A"),
            B::West => Text("Y"),
            B::North => Text("X"),
            B::Start => Text("+"),
            B::Select => Text("-"),
            B::LeftTrigger => Text("L"),
            B::RightTrigger => Text("R"),
            _ => Text("?"),
        },
        ControllerFamily::Generic => match button {
            B::South => Text("A"),
            B::East => Text("B"),
            B::West => Text("X"),
            B::North => Text("Y"),
            B::Start => Text("Menu"),
            B::Select => Text("View"),
            B::LeftTrigger => Text("LB"),
            B::RightTrigger => Text("RB"),
            _ => Text("?"),
        },
    }
}

/// What a prompt shows for `action`: the label (in `labels` style) of the button the action
/// is bound to on a controller of `pad` family. Deriving it from the binding keeps the two
/// from drifting apart (on a Switch Pro, Confirm is A).
pub fn glyph_face(labels: ControllerFamily, pad: ControllerFamily, action: CouchAction) -> GlyphFace {
    button_face(labels, action.gamepad_button(pad))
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
pub(crate) struct GlyphRendered(ControllerFamily, ControllerFamily);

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
        // Labels follow the setting; the binding follows the controller itself.
        let (labels, pad) = family_override.map_or((input.glyph_family, input.detected_family), |o| (o.0, o.0));
        if rendered.is_some_and(|r| (r.0, r.1) == (labels, pad)) {
            continue;
        }
        let face = glyph_face(labels, pad, glyph.0);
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
            e.insert(GlyphRendered(labels, pad));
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
    fn prompts_name_the_button_each_controller_confirms_with() {
        use ControllerFamily::*;
        let face = |labels, pad, action| glyph_face(labels, pad, action);
        assert_eq!(face(PlayStation, PlayStation, CouchAction::Confirm), GlyphFace::Shape(GlyphShape::Cross));
        // A Switch Pro confirms with A and goes back with B, as on a Switch (D-036).
        assert_eq!(face(Nintendo, Nintendo, CouchAction::Confirm), GlyphFace::Text("A"));
        assert_eq!(face(Nintendo, Nintendo, CouchAction::Back), GlyphFace::Text("B"));
        assert_eq!(face(Nintendo, Nintendo, CouchAction::Alt), GlyphFace::Text("Y"));
        assert_eq!(face(Nintendo, Nintendo, CouchAction::Extra), GlyphFace::Text("X"));
        assert_eq!(face(Generic, Generic, CouchAction::Confirm), GlyphFace::Text("A"));
        // Switch labels chosen in Settings on a pad that confirms with the bottom button:
        // the prompt names that bottom button (B), not the Switch habit.
        assert_eq!(face(Nintendo, Generic, CouchAction::Confirm), GlyphFace::Text("B"));
        // PlayStation labels on a Switch Pro: Confirm is the right button, drawn as a circle.
        assert_eq!(face(PlayStation, Nintendo, CouchAction::Confirm), GlyphFace::Shape(GlyphShape::Circle));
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
