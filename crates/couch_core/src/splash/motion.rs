//! The movement of "The Flop", as pure functions of time, so it can be tested without a
//! window. Units are the mark's (see `docs/brand/source/mark.js`): y points down.
//!
//! An empty sofa; the pink sweet drops in, bounces and leans on the arm ("Bon"); the mint
//! one lands on its end ("bon"), teeters, and tips over onto the pink one.

use bevy::math::{Affine2, Vec2};

use super::atlas::{self, Part};

/// The last moment anything moves; the picture then holds until [`FADE`].
#[cfg(test)]
pub const SETTLED: f32 = 3.4;
/// Fade to black, start and end, in seconds.
pub const FADE: (f32, f32) = (3.55, 3.92);

/// Fall starts, first hit, up again, second hit.
const PINK: [f32; 4] = [0.30, 0.66, 0.77, 1.06];
const MINT: [f32; 4] = [1.08, 1.42, 1.51, 1.72];
/// Mint starts to tip over, and lands on pink.
const TIP: [f32; 2] = [1.88, 2.56];
/// "Bon" and "bon" appear, with their notes.
const NOTES: [f32; 2] = [PINK[3], MINT[1]];

/// Where the finished logo has the sweets: x, y, angle in degrees, size.
const PINK_REST: [f32; 4] = [112.0, -10.0, -52.0, 0.94];
const MINT_REST: [f32; 4] = [-22.0, 6.0, -24.0, 0.86];
/// How deep the cushion is pressed in, and where, in the finished logo.
const DENT_REST: f32 = 14.0;
const DENT_CENTRE: f32 = 46.0;

/// The mark on the 1920 × 1080 stage.
const STAGE_AT: Vec2 = Vec2::new(960.0, 455.0);
const STAGE_SCALE: f32 = 1.42;
/// Where a sweet's shadow falls, and how dark it is, as in the drawing.
const SHADOW_AT: Vec2 = Vec2::new(9.0, 13.0);
const SHADOW: f32 = 0.5;
/// The glint crosses the finished logo.
const GLINT: [f32; 2] = [2.62, 3.34];
const WORDS_AT: Vec2 = Vec2::new(960.0, 890.0);
/// Points along the cushion's top edge, from x = -200 to 200.
pub const DENT_POINTS: usize = 64;

/// How the shader draws a layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Picture,
    /// The cushion: its top edge follows [`Frame::dent`].
    Cushion,
    /// A sweet's body in foil: the studio's lights stay put however far it has turned
    /// (radians), so they slide over it as it tumbles.
    Body {
        turn: f32,
        mint: bool,
    },
    /// A pleated wrapper end, which is the same part mirrored on the left.
    End {
        turn: f32,
        mint: bool,
        left: bool,
    },
    /// A soft shadow, on the sofa and on the sweet behind only.
    Shadow,
}

pub struct Layer {
    pub part: &'static Part,
    /// From the part's own units to the 1920 × 1080 stage.
    pub place: Affine2,
    pub opacity: f32,
    pub kind: Kind,
}

pub struct Frame {
    /// Lamplight and artwork, 0 (black) to 1.
    pub light: f32,
    /// How far down the cushion's top edge is, along its width.
    pub dent: [f32; DENT_POINTS],
    /// A bar of light that crosses the foil once: how far along it is, and how strong.
    pub glint: (f32, f32),
    /// Back to front.
    pub layers: Vec<Layer>,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let t = ((t - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A wobble that starts at `q` = 0 and dies away.
fn wobble(q: f32, size: f32, fade: f32, speed: f32) -> f32 {
    if q < 0.0 { 0.0 } else { size * (-fade * q).exp() * (speed * q).sin() }
}

/// Half the height of a sweet turned by `degrees`.
fn half_height(degrees: f32, size: f32) -> f32 {
    let (s, c) = degrees.to_radians().sin_cos();
    size * Vec2::new(78.0 * s, 62.0 * c).length()
}

struct Drop {
    /// Height above resting; negative = pressed into the cushion.
    height: f32,
    /// Squash (positive) or stretch (negative).
    squash: f32,
    /// Speed, for the fluttering wrapper.
    flutter: f32,
}

fn drop(t: f32, [fall, hit, up, again]: [f32; 4], bounce: f32, press: f32) -> Drop {
    if t < fall {
        Drop { height: 900.0, squash: 0.0, flutter: 0.0 }
    } else if t < hit {
        let u = (t - fall) / (hit - fall);
        Drop { height: 900.0 * (1.0 - u * u), squash: -0.10 * u, flutter: u }
    } else if t < up {
        let s = (std::f32::consts::PI * (t - hit) / (up - hit)).sin();
        Drop { height: -press * s, squash: 0.2 * s, flutter: 0.0 }
    } else if t < again {
        let u = (t - up) / (again - up);
        Drop { height: 4.0 * bounce * u * (1.0 - u), squash: -0.03, flutter: (2.0 * u - 1.0) * 0.5 }
    } else {
        let d = wobble(t - again, 1.0, 9.0, 19.0);
        Drop { height: -press * 0.4 * d, squash: 0.09 * d, flutter: 0.0 }
    }
}

fn scale_about(centre: Vec2, scale: Vec2) -> Affine2 {
    Affine2::from_translation(centre) * Affine2::from_scale(scale) * Affine2::from_translation(-centre)
}

/// The cushion's top edge: two curves meeting at the deepest point, as in the drawing.
fn dent_curve(depth: f32, centre: f32) -> [f32; DENT_POINTS] {
    let right = 178.0 - centre;
    let left = [Vec2::new(-182.0, 0.0), Vec2::new(centre - 120.0, -0.1 * depth), Vec2::new(centre - 92.0, depth)];
    let mid = Vec2::new(centre, depth);
    let last = [
        Vec2::new(centre + right * 0.55, depth),
        Vec2::new(centre + right * 0.72, -0.1 * depth),
        Vec2::new(182.0, 0.0),
    ];
    let curve = |p: [Vec2; 4], x: f32| {
        // Find the curve's parameter for this x by halving; x only ever grows along it.
        let at = |t: f32| {
            let s = 1.0 - t;
            p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..16 {
            let m = (lo + hi) * 0.5;
            if at(m).x < x { lo = m } else { hi = m }
        }
        at(lo).y
    };
    std::array::from_fn(|i| {
        let x = -200.0 + 400.0 * i as f32 / (DENT_POINTS - 1) as f32;
        if x.abs() >= 182.0 {
            0.0
        } else if x < centre {
            curve([left[0], left[1], left[2], mid], x)
        } else {
            curve([mid, last[0], last[1], last[2]], x)
        }
    })
}

struct Sweet {
    at: Vec2,
    degrees: f32,
    size: f32,
    squash: f32,
    flutter: f32,
    /// Size of the lower wrapper end (tucked behind the cushion once pink has settled).
    tail: f32,
}

fn add_sweet(layers: &mut Vec<Layer>, base: Affine2, s: &Sweet, mint: bool) {
    let foot = s.at + Vec2::Y * half_height(s.degrees, s.size);
    let turn = s.degrees.to_radians();
    let place = base
        * scale_about(foot, Vec2::new(1.0 + s.squash, 1.0 - s.squash))
        * Affine2::from_scale_angle_translation(Vec2::splat(s.size), turn, s.at);
    let open = Vec2::new(1.0, 1.0 + s.flutter);
    let shadow = Affine2::from_translation(base.transform_vector2(SHADOW_AT)) * place;
    layers.push(Layer { part: &atlas::SHADOW, place: shadow, opacity: SHADOW, kind: Kind::Shadow });
    let mut add = |part: &'static Part, local: Affine2, kind| {
        layers.push(Layer { part, place: place * local, opacity: 1.0, kind })
    };
    if s.tail > 0.01 {
        let tuck = scale_about(Vec2::new(-60.0, 0.0), Vec2::splat(s.tail));
        let left = tuck * Affine2::from_scale(Vec2::new(-1.0, 1.0) * open);
        add(&atlas::FAN, left, Kind::End { turn, mint, left: true });
    }
    add(&atlas::FAN, Affine2::from_scale(open), Kind::End { turn, mint, left: false });
    add(&atlas::BODY, Affine2::IDENTITY, Kind::Body { turn, mint });
}

/// The whole picture, `t` seconds in.
pub fn frame(t: f32) -> Frame {
    let pink = drop(t, PINK, 62.0, 24.0);
    let mint = drop(t, MINT, 18.0, 17.0);
    let touch = t - TIP[1];

    // Pink tumbles in, rolls against the arm, and gets a nudge when mint arrives.
    let lean = smooth(PINK[1], PINK[3] + 0.12, t);
    let nudge = wobble(touch, 1.0, 7.0, 16.0);
    let fall = ((t - PINK[0]) / (PINK[1] - PINK[0])).clamp(0.0, 1.0);
    let pink_deg =
        mix(mix(24.0, -22.0, fall), PINK_REST[2], lean) - wobble(t - PINK[3] - 0.1, 5.0, 8.0, 17.0) - 2.2 * nudge;
    let pink_x = mix(78.0, PINK_REST[0], lean) + 2.5 * nudge + wobble(t - MINT[1], 1.5, 9.0, 22.0);
    let pink_foot = PINK_REST[1] + half_height(PINK_REST[2], PINK_REST[3]);
    let pink_y = pink_foot - half_height(pink_deg, PINK_REST[3]) - pink.height - wobble(t - MINT[1], 4.0, 8.0, 20.0);

    // Mint lands on its end, teeters, then slowly tips onto pink.
    let u = ((t - TIP[0]) / (TIP[1] - TIP[0])).clamp(0.0, 1.0);
    let tip = u.powf(2.5);
    let teeter = wobble(t - MINT[1], 9.0, 2.6, 13.0) * (1.0 - u);
    let rebound = if touch > 0.0 { -5.0 * (-7.0 * touch).exp() * (13.0 * touch).sin().abs() } else { 0.0 };
    let upright = mix(-116.0, -94.0, ((t - MINT[0]) / (MINT[1] - MINT[0])).clamp(0.0, 1.0));
    let mint_deg = mix(upright, MINT_REST[2], tip) + teeter + rebound;
    let mint_x = mix(-50.0, MINT_REST[0], tip) - teeter * 0.35;
    let mint_foot = MINT_REST[1] + half_height(MINT_REST[2], MINT_REST[3]);
    let mint_y = mint_foot - half_height(mint_deg, MINT_REST[3]) - mint.height;

    // The sofa gives a little with every landing.
    let shake: f32 = [(PINK[1], 1.0), (PINK[3], 0.45), (MINT[1], 0.6), (TIP[1], 0.16)]
        .iter()
        .map(|&(a, s)| wobble(t - a, s, 6.0, 20.0))
        .sum();
    let from_pink = if t < PINK[1] {
        0.0
    } else if pink.height <= 2.0 {
        9.0 - pink.height.min(0.0) * 0.9
    } else {
        9.0 * (-13.0 * (t - PINK[2])).exp() * (28.0 * (t - PINK[2])).cos()
    };
    let from_mint = if t < MINT[1] {
        0.0
    } else {
        5.0 * smooth(MINT[1], MINT[1] + 0.05, t) + if mint.height <= 2.0 { -mint.height.min(0.0) * 0.7 } else { 0.0 }
    };
    let centre = mix(100.0, DENT_CENTRE, smooth(MINT[1] - 0.02, MINT[1] + 0.12, t));
    debug_assert!((9.0 + 5.0 - DENT_REST).abs() < 1e-6);
    let splay = (0.84 * shake + wobble(t - PINK[3] - 0.02, 1.1, 8.0, 18.0) + 0.7 * nudge).to_radians();

    let stage = Affine2::from_scale_angle_translation(Vec2::splat(STAGE_SCALE), 0.0, STAGE_AT);
    let sofa = stage * scale_about(Vec2::new(0.0, 170.0), Vec2::new(1.0 + 0.03 * shake, 1.0 - 0.055 * shake));
    let picture = |part, place, opacity| Layer { part, place, opacity, kind: Kind::Picture };

    let mut layers = Vec::with_capacity(20);
    layers.push(picture(&atlas::BACK, sofa, 1.0));
    if t > PINK[0] {
        let s = Sweet {
            at: Vec2::new(pink_x, pink_y),
            degrees: pink_deg,
            size: PINK_REST[3],
            squash: pink.squash,
            flutter: 0.5 * pink.flutter.abs() + 0.3 * nudge.abs(),
            tail: 1.0 - smooth(PINK[3] - 0.08, PINK[3] + 0.08, t),
        };
        add_sweet(&mut layers, sofa, &s, false);
    }
    if t > MINT[0] {
        let s = Sweet {
            at: Vec2::new(mint_x, mint_y),
            degrees: mint_deg,
            size: MINT_REST[3],
            squash: mint.squash,
            flutter: 0.5 * mint.flutter.abs() + 0.25 * (-6.0 * touch.max(0.0)).exp() * tip,
            tail: 1.0,
        };
        add_sweet(&mut layers, sofa, &s, true);
    }
    layers.push(picture(&atlas::BASE, sofa, 1.0));
    layers.push(Layer { part: &atlas::SEAT, place: sofa, opacity: 1.0, kind: Kind::Cushion });
    let arm = scale_about(Vec2::ZERO, Vec2::ONE)
        * Affine2::from_translation(Vec2::new(220.0, 150.0))
        * Affine2::from_angle(splay)
        * Affine2::from_translation(Vec2::new(-220.0, -150.0));
    layers.push(picture(&atlas::ARM, sofa * Affine2::from_scale(Vec2::new(-1.0, 1.0)) * arm, 1.0));
    layers.push(picture(&atlas::ARM, sofa * arm, 1.0));

    // "A Bonbon Game": the two halves of "Bonbon" pop up with their notes.
    let [a, bon1, bon2, game, space] = atlas::ADVANCE;
    let gap = space * 1.15;
    let start = -(a + gap + bon1 + bon2 + gap + game) / 2.0;
    let word = |part, x: f32, scale: f32, opacity: f32| {
        picture(part, Affine2::from_scale_angle_translation(Vec2::splat(scale), 0.0, WORDS_AT + Vec2::X * x), opacity)
    };
    for (part, note, x) in [
        (&atlas::WORD_BON1, NOTES[0], start + a + gap + bon1 / 2.0),
        (&atlas::WORD_BON2, NOTES[1], start + a + gap + bon1 + bon2 / 2.0),
    ] {
        let q = t - note;
        if q > 0.0 {
            let pop = 1.0 - (-9.0 * q).exp() * (15.0 * q).cos();
            layers.push(word(part, x, mix(0.7, 1.0, pop), (q / 0.07).min(1.0)));
        }
    }
    let side = smooth(2.42, 2.74, t);
    if side > 0.0 {
        let slide = 18.0 * (1.0 - side);
        layers.push(word(&atlas::WORD_A, start + a / 2.0 - slide, 1.0, side));
        layers.push(word(&atlas::WORD_GAME, -start - game / 2.0 + slide, 1.0, side));
    }

    Frame {
        light: smooth(0.0, 0.35, t) * (1.0 - smooth(FADE.0, FADE.1, t)),
        dent: dent_curve(from_pink + from_mint, centre),
        glint: {
            let u = ((t - GLINT[0]) / (GLINT[1] - GLINT[0])).clamp(0.0, 1.0);
            (mix(800.0, 1330.0, u), 0.9 * (std::f32::consts::PI * u).sin().max(0.0))
        },
        layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(f: &'a Frame, part: &Part) -> Vec<&'a Layer> {
        f.layers.iter().filter(|l| std::ptr::eq(l.part, part)).collect()
    }

    #[test]
    fn it_starts_with_an_empty_sofa_in_the_dark() {
        let f = frame(0.0);
        assert_eq!(f.light, 0.0);
        assert!(find(&f, &atlas::BODY).is_empty());
        assert!(f.dent.iter().all(|d| d.abs() < 1e-4));
        assert_eq!(f.layers.len(), 5); // back, base, cushion, two arms
    }

    #[test]
    fn it_ends_on_the_logo() {
        let f = frame(SETTLED);
        assert_eq!(f.light, 1.0);
        let bodies = find(&f, &atlas::BODY);
        assert_eq!(bodies.len(), 2);
        for (layer, rest) in bodies.iter().zip([PINK_REST, MINT_REST]) {
            let want = STAGE_AT + Vec2::new(rest[0], rest[1]) * STAGE_SCALE;
            let got = layer.place.transform_point2(Vec2::ZERO);
            assert!(got.distance(want) < 0.5, "{got} is not {want}");
            let (scale, angle, _) = layer.place.to_scale_angle_translation();
            assert!((angle.to_degrees() - rest[2]).abs() < 0.3);
            assert!((scale.x - rest[3] * STAGE_SCALE).abs() < 0.01);
        }
        // pink's lower wrapper end is tucked away; mint shows both
        let ends = |of_mint: bool| {
            let is = |l: &&&Layer| matches!(l.kind, Kind::End { mint, .. } if mint == of_mint);
            find(&f, &atlas::FAN).iter().filter(is).count()
        };
        assert_eq!((ends(false), ends(true)), (1, 2));
        // the glint has passed
        assert!(f.glint.1 < 1e-3);
        let deepest = f.dent.iter().cloned().fold(0.0, f32::max);
        assert!((deepest - DENT_REST).abs() < 0.2, "{deepest}");
        for word in [&atlas::WORD_A, &atlas::WORD_BON1, &atlas::WORD_BON2, &atlas::WORD_GAME] {
            assert_eq!(find(&f, word)[0].opacity, 1.0);
        }
    }

    #[test]
    fn nothing_jumps_between_frames() {
        // Once in view, a sweet never moves further in 1/240 s than its fastest fall and
        // the squash as it hits.
        let mut before: Option<Vec<Vec2>> = None;
        for i in 0..1000 {
            let f = frame(i as f32 / 240.0);
            assert!(f.layers.len() <= super::super::MAX_LAYERS);
            assert!(f.dent.iter().all(|d| d.is_finite() && *d < 46.0));
            let now: Vec<Vec2> = find(&f, &atlas::BODY).iter().map(|l| l.place.transform_point2(Vec2::ZERO)).collect();
            if let Some(b) = &before {
                for (a, b) in now.iter().zip(b) {
                    assert!(a.is_finite() && a.distance(*b) < 40.0, "jump at {} s", i as f32 / 240.0);
                }
            }
            before = Some(now);
        }
    }

    #[test]
    fn it_ends_in_black() {
        assert_eq!(frame(FADE.1).light, 0.0);
    }
}
