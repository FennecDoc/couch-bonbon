//! Game rules, free of rendering, so they can be tested.
//!
//! The meadow is a 1920 × 1080 field centred on the origin (world units = pixels at 1080p).
//! Each player steers a lantern; fireflies drift on slow, wandering paths and are caught
//! into the shared jar when a lantern comes close. Gusts of wind drift across the meadow
//! and push nearby fireflies away. A round lasts [`ROUND_SECS`]; nobody can lose.

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

/// Half the meadow's size.
pub const HALF: Vec2 = Vec2::new(960.0, 540.0);
/// Lanterns and fireflies keep this far from the side edges.
pub const MARGIN: f32 = 90.0;
/// Height of the HUD at the top at 100 % text size (two rows of player chips with 4 players).
pub const HUD_TOP: f32 = 185.0;
/// Height of the button hints at the bottom at 100 % text size.
pub const HUD_BOTTOM: f32 = 75.0;
/// Space kept between a lantern's ring and the HUD.
const HUD_GAP: f32 = 12.0;

pub const ROUND_SECS: f32 = 90.0;
/// Fireflies in the meadow at once; a caught one is replaced after a short while.
pub const FIREFLIES: usize = 14;
pub const RESPAWN_SECS: f32 = 1.5;

pub const CATCH_RADIUS: f32 = 70.0;
pub const LANTERN_SPEED: f32 = 560.0;
/// How quickly a lantern reaches the stick's speed (per second).
const LANTERN_RESPONSE: f32 = 8.0;

const FIREFLY_SPEED: f32 = 90.0;
/// How fast a firefly's heading wanders (radians per second, at most).
const WANDER: f32 = 1.6;

pub const GUST_RADIUS: f32 = 220.0;
const GUST_PUSH: f32 = 340.0;
pub const GUST_SPEED: f32 = 420.0;
/// Seconds between gusts.
pub const GUST_EVERY: f32 = 7.0;

pub const RECORDS_FILE: &str = "records.json";

/// Small deterministic random numbers (xorshift).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

/// Where lanterns and fireflies may be: the meadow minus room for the HUD.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub lo: Vec2,
    pub hi: Vec2,
}

impl Default for Field {
    fn default() -> Self {
        Self::for_ui_scale(1.0)
    }
}

impl Field {
    /// The HUD grows with the player's text size (comfort `ui_scale`); keep whole lanterns
    /// (centre plus ring) clear of it, at the top and at the bottom.
    pub fn for_ui_scale(ui_scale: f32) -> Self {
        let s = ui_scale.clamp(1.0, 2.0);
        let top = HUD_TOP * s + CATCH_RADIUS + HUD_GAP;
        let bottom = HUD_BOTTOM * s + CATCH_RADIUS + HUD_GAP;
        Self { lo: Vec2::new(-HALF.x + MARGIN, -HALF.y + bottom), hi: Vec2::new(HALF.x - MARGIN, HALF.y - top) }
    }
    fn bounds(&self) -> (Vec2, Vec2) {
        (self.lo, self.hi)
    }
}

pub fn random_spot(rng: &mut Rng, field: &Field) -> Vec2 {
    let (lo, hi) = field.bounds();
    Vec2::new(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lantern {
    pub pos: Vec2,
    pub vel: Vec2,
}

impl Lantern {
    pub fn new(pos: Vec2) -> Self {
        Self { pos, vel: Vec2::ZERO }
    }

    /// Move towards the stick's direction and speed (stick already past the deadzone).
    pub fn steer(&mut self, stick: Vec2, dt: f32, field: &Field) {
        let target = stick.clamp_length_max(1.0) * LANTERN_SPEED;
        let k = (LANTERN_RESPONSE * dt).min(1.0);
        self.vel += (target - self.vel) * k;
        self.pos += self.vel * dt;
        let (lo, hi) = field.bounds();
        let clamped = self.pos.clamp(lo, hi);
        if clamped.x != self.pos.x {
            self.vel.x = 0.0;
        }
        if clamped.y != self.pos.y {
            self.vel.y = 0.0;
        }
        self.pos = clamped;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Firefly {
    pub pos: Vec2,
    pub heading: f32,
    /// Extra velocity from gusts; fades out.
    pub push: Vec2,
    /// For the glow's slow pulse.
    pub phase: f32,
}

impl Firefly {
    pub fn new(rng: &mut Rng, field: &Field) -> Self {
        Self {
            pos: random_spot(rng, field),
            heading: rng.range(0.0, std::f32::consts::TAU),
            push: Vec2::ZERO,
            phase: rng.range(0.0, std::f32::consts::TAU),
        }
    }

    pub fn drift(&mut self, rng: &mut Rng, dt: f32, field: &Field) {
        self.heading += rng.range(-WANDER, WANDER) * dt;
        let vel = Vec2::from_angle(self.heading) * FIREFLY_SPEED + self.push;
        self.pos += vel * dt;
        self.push *= (1.0 - 2.0 * dt).max(0.0);
        // Turn back at the edges.
        let (lo, hi) = field.bounds();
        if self.pos.x < lo.x || self.pos.x > hi.x {
            self.heading = std::f32::consts::PI - self.heading;
            self.push.x = -self.push.x;
        }
        if self.pos.y < lo.y || self.pos.y > hi.y {
            self.heading = -self.heading;
            self.push.y = -self.push.y;
        }
        self.pos = self.pos.clamp(lo, hi);
    }
}

/// A gust of wind crossing the meadow.
#[derive(Clone, Debug, PartialEq)]
pub struct Gust {
    pub pos: Vec2,
    pub dir: Vec2,
}

impl Gust {
    /// A gust entering from the left or right edge at a random height.
    pub fn new(rng: &mut Rng, field: &Field) -> Self {
        let from_left = rng.f32() < 0.5;
        let (lo, hi) = field.bounds();
        let y = rng.range(lo.y, hi.y);
        let x = if from_left { -HALF.x - GUST_RADIUS } else { HALF.x + GUST_RADIUS };
        let dir = Vec2::new(if from_left { 1.0 } else { -1.0 }, rng.range(-0.25, 0.25)).normalize();
        Self { pos: Vec2::new(x, y), dir }
    }

    pub fn advance(&mut self, dt: f32) {
        self.pos += self.dir * GUST_SPEED * dt;
    }

    /// Whether it has crossed the whole meadow.
    pub fn gone(&self) -> bool {
        self.pos.x.abs() > HALF.x + GUST_RADIUS * 1.5
    }

    /// Push fireflies near the gust along its direction and away from its middle.
    pub fn scatter(&self, fireflies: &mut [Firefly], dt: f32) {
        for f in fireflies {
            let off = f.pos - self.pos;
            let d = off.length();
            if d < GUST_RADIUS {
                let strength = 1.0 - d / GUST_RADIUS;
                let away = if d > 1.0 { off / d } else { self.dir.perp() };
                f.push += (self.dir + away) * GUST_PUSH * strength * dt * 4.0;
            }
        }
    }
}

/// Which fireflies are caught this step: `(firefly index, lantern index)`, nearest lantern
/// wins, each firefly at most once.
pub fn catches(lanterns: &[Lantern], fireflies: &[Firefly]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (fi, f) in fireflies.iter().enumerate() {
        let nearest = lanterns
            .iter()
            .enumerate()
            .map(|(li, l)| (li, l.pos.distance(f.pos)))
            .filter(|(_, d)| *d <= CATCH_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((li, _)) = nearest {
            out.push((fi, li));
        }
    }
    out
}

/// Starting spots for 1–4 lanterns, spread across the meadow.
pub fn start_spots(players: usize, field: &Field) -> Vec<Vec2> {
    let n = players.clamp(1, 4);
    let (lo, hi) = field.bounds();
    let y = (lo.y + hi.y) * 0.5;
    (0..n).map(|i| Vec2::new(lo.x + (hi.x - lo.x) * (i as f32 + 1.0) / (n as f32 + 1.0), y)).collect()
}

/// Best jar per number of players.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Records {
    /// Index = players − 1.
    pub best_jar: [u32; 4],
}

impl Records {
    pub fn best(&self, players: usize) -> u32 {
        self.best_jar[players.clamp(1, 4) - 1]
    }

    /// Record a finished round; returns whether it is a new best (and not zero).
    pub fn record_round(&mut self, players: usize, jar: u32) -> bool {
        let slot = &mut self.best_jar[players.clamp(1, 4) - 1];
        if jar > *slot {
            *slot = jar;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> Field {
        Field::default()
    }

    #[test]
    fn the_field_keeps_whole_lanterns_clear_of_a_bigger_hud() {
        for scale in [1.0, 1.75, 2.0] {
            let field = Field::for_ui_scale(scale);
            assert!(HALF.y - (field.hi.y + CATCH_RADIUS) >= HUD_TOP * scale, "ring below the top HUD at {scale}");
            assert!((field.lo.y - CATCH_RADIUS) + HALF.y >= HUD_BOTTOM * scale, "ring above the hints at {scale}");
            assert!(field.hi.y - field.lo.y > 350.0, "still room to play at {scale}");
        }
        assert_eq!(Field::for_ui_scale(0.5), field(), "never less than the default");
    }

    #[test]
    fn a_lantern_reaches_full_speed_and_stays_in_the_meadow() {
        let mut l = Lantern::new(Vec2::ZERO);
        for _ in 0..60 {
            l.steer(Vec2::X, 1.0 / 60.0, &field());
        }
        assert!(l.vel.x > LANTERN_SPEED * 0.95, "{}", l.vel.x);
        for _ in 0..600 {
            l.steer(Vec2::new(1.0, 1.0), 1.0 / 60.0, &field());
        }
        let (_, hi) = field().bounds();
        assert_eq!(l.pos, hi, "stops at the corner, below the HUD");
        // Letting go slows it down.
        for _ in 0..120 {
            l.steer(Vec2::ZERO, 1.0 / 60.0, &field());
        }
        assert!(l.vel.length() < 1.0);
    }

    #[test]
    fn a_strong_stick_is_capped() {
        let mut l = Lantern::new(Vec2::ZERO);
        for _ in 0..120 {
            l.steer(Vec2::new(3.0, 0.0), 1.0 / 60.0, &field());
        }
        assert!(l.vel.length() <= LANTERN_SPEED + 0.01);
    }

    #[test]
    fn catching_needs_the_lantern_close_and_the_nearest_lantern_gets_it() {
        let mut rng = Rng::new(7);
        let mut f = Firefly::new(&mut rng, &field());
        f.pos = Vec2::new(100.0, 0.0);
        let near = Lantern::new(Vec2::new(100.0 + CATCH_RADIUS - 1.0, 0.0));
        let nearer = Lantern::new(Vec2::new(110.0, 0.0));
        let far = Lantern::new(Vec2::new(100.0 + CATCH_RADIUS + 1.0, 0.0));
        assert_eq!(catches(std::slice::from_ref(&far), std::slice::from_ref(&f)), vec![]);
        assert_eq!(catches(std::slice::from_ref(&near), std::slice::from_ref(&f)), vec![(0, 0)]);
        assert_eq!(catches(&[near, far, nearer], std::slice::from_ref(&f)), vec![(0, 2)]);
    }

    #[test]
    fn fireflies_wander_but_never_leave_the_meadow() {
        let mut rng = Rng::new(42);
        let mut flies: Vec<Firefly> = (0..FIREFLIES).map(|_| Firefly::new(&mut rng, &field())).collect();
        let start: Vec<Vec2> = flies.iter().map(|f| f.pos).collect();
        let (lo, hi) = field().bounds();
        for _ in 0..(60 * 60) {
            for f in &mut flies {
                f.drift(&mut rng, 1.0 / 60.0, &field());
                assert!(f.pos.cmpge(lo).all() && f.pos.cmple(hi).all(), "{:?}", f.pos);
            }
        }
        assert!(flies.iter().zip(start).all(|(f, s)| f.pos != s), "they move");
    }

    #[test]
    fn a_gust_pushes_nearby_fireflies_and_leaves_far_ones_alone() {
        let mut rng = Rng::new(3);
        let gust = Gust { pos: Vec2::ZERO, dir: Vec2::X };
        let mut flies = vec![Firefly::new(&mut rng, &field()), Firefly::new(&mut rng, &field())];
        flies[0].pos = Vec2::new(-50.0, 40.0);
        flies[1].pos = Vec2::new(0.0, GUST_RADIUS + 10.0);
        gust.scatter(&mut flies, 0.1);
        assert!(flies[0].push.x > 0.0, "pushed along the wind");
        assert!(flies[0].push.y > 0.0, "and away from the gust's middle");
        assert_eq!(flies[1].push, Vec2::ZERO);
    }

    #[test]
    fn gusts_cross_the_meadow_and_go() {
        let mut rng = Rng::new(9);
        let mut g = Gust::new(&mut rng, &field());
        assert!(g.pos.x.abs() > HALF.x);
        let mut secs = 0.0;
        while !g.gone() {
            g.advance(1.0 / 60.0);
            secs += 1.0 / 60.0;
            assert!(secs < 10.0, "a gust crosses in a few seconds");
        }
        assert!(secs > 3.0);
    }

    #[test]
    fn start_spots_are_spread_and_inside() {
        for n in 1..=4 {
            let spots = start_spots(n, &field());
            assert_eq!(spots.len(), n);
            let (lo, hi) = field().bounds();
            assert!(spots.iter().all(|p| p.cmpge(lo).all() && p.cmple(hi).all()));
            assert!(spots.windows(2).all(|w| w[1].x - w[0].x > 200.0));
        }
    }

    #[test]
    fn records_per_player_count() {
        let mut r = Records::default();
        assert!(!r.record_round(1, 0), "an empty jar is never a best");
        assert!(r.record_round(1, 12));
        assert!(!r.record_round(1, 10));
        assert!(r.record_round(2, 5));
        assert_eq!((r.best(1), r.best(2), r.best(3)), (12, 5, 0));
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Records>(&json).unwrap(), r);
        assert_eq!(serde_json::from_str::<Records>("{}").unwrap(), Records::default(), "old or empty files load");
    }

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let (mut a, mut b) = (Rng::new(5), Rng::new(5));
        for _ in 0..1000 {
            let (x, y) = (a.f32(), b.f32());
            assert_eq!(x, y);
            assert!((0.0..1.0).contains(&x));
        }
    }
}
