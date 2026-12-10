//! Pure game rules: rover driving, collisions, pickups and bumps. No Bevy systems here,
//! so the rules are unit tested directly.
//!
//! Coordinates are the arena floor: `Vec2(x, z)` in metres.

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

pub const ROVER_RADIUS: f32 = 1.15;
pub const BONBON_RADIUS: f32 = 0.6;
pub const MAX_SPEED: f32 = 11.0;
pub const BOOST_SPEED: f32 = 19.0;
pub const BOOST_SECS: f32 = 0.55;
pub const BOOST_COOLDOWN: f32 = 2.2;
/// Steering response (rad/s) at standstill and at full speed.
pub const TURN_RATE_SLOW: f32 = 7.5;
pub const TURN_RATE_FAST: f32 = 4.5;
/// How quickly velocity follows the wheels (1/s): higher = more grip.
pub const GRIP: f32 = 5.0;
/// Relative impact speed above which a collision between rovers is a "bump".
pub const BUMP_SPEED: f32 = 6.0;
pub const BUMP_COOLDOWN: f32 = 1.0;
/// Largest simulation step; longer frames (a hitch, a breakpoint) are clamped.
pub const MAX_DT: f32 = 1.0 / 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rover {
    pub pos: Vec2,
    pub vel: Vec2,
    /// Facing angle: forward = (cos, sin) in (x, z).
    pub heading: f32,
    pub boost_left: f32,
    pub boost_cooldown: f32,
    pub bump_cooldown: f32,
}

impl Rover {
    pub fn new(pos: Vec2, heading: f32) -> Self {
        Self { pos, vel: Vec2::ZERO, heading, boost_left: 0.0, boost_cooldown: 0.0, bump_cooldown: 0.0 }
    }

    pub fn forward(&self) -> Vec2 {
        Vec2::from_angle(self.heading)
    }

    pub fn boost_ready(&self) -> bool {
        self.boost_cooldown <= 0.0
    }
}

/// Convert a stick (x right, y up the screen) to an arena direction for a camera that
/// looks towards −z.
pub fn stick_to_world(stick: Vec2) -> Vec2 {
    Vec2::new(stick.x, -stick.y)
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

/// One driving step: "point to go". The stick direction is where the rover wants to
/// face; its tilt is the throttle. Returns true when a boost started this step.
pub fn drive(r: &mut Rover, stick_world: Vec2, boost_pressed: bool, dt: f32) -> bool {
    let dt = dt.min(MAX_DT);
    r.boost_cooldown = (r.boost_cooldown - dt).max(0.0);
    r.boost_left = (r.boost_left - dt).max(0.0);
    r.bump_cooldown = (r.bump_cooldown - dt).max(0.0);

    let mut started = false;
    if boost_pressed && r.boost_ready() {
        r.boost_left = BOOST_SECS;
        r.boost_cooldown = BOOST_COOLDOWN;
        started = true;
    }

    let throttle = stick_world.length().min(1.0);
    if throttle > 0.0 {
        let desired = stick_world.y.atan2(stick_world.x);
        let diff = wrap_angle(desired - r.heading);
        let speed_frac = (r.vel.length() / MAX_SPEED).min(1.0);
        let rate = TURN_RATE_SLOW + (TURN_RATE_FAST - TURN_RATE_SLOW) * speed_frac;
        let step = rate * dt;
        r.heading = wrap_angle(r.heading + diff.clamp(-step, step));
    }

    // Drive harder when facing roughly where the stick points.
    let facing = if throttle > 0.0 { r.forward().dot(stick_world / throttle).max(0.0) } else { 0.0 };
    let mut target = r.forward() * MAX_SPEED * throttle * (0.35 + 0.65 * facing);
    if r.boost_left > 0.0 {
        target = r.forward() * BOOST_SPEED;
    }
    let k = 1.0 - (-GRIP * dt).exp();
    r.vel += (target - r.vel) * k;
    r.pos += r.vel * dt;
    started
}

/// Keep a rover inside a round arena; bounce off the wall. Returns the impact speed.
pub fn collide_wall(r: &mut Rover, arena_radius: f32) -> f32 {
    let limit = arena_radius - ROVER_RADIUS;
    let d = r.pos.length();
    if d <= limit || d == 0.0 {
        return 0.0;
    }
    let n = r.pos / d;
    r.pos = n * limit;
    let into = r.vel.dot(n);
    if into > 0.0 {
        r.vel -= n * into * 1.5;
        into
    } else {
        0.0
    }
}

/// Push a rover out of a round pillar. Returns the impact speed.
pub fn collide_pillar(r: &mut Rover, center: Vec2, radius: f32) -> f32 {
    let delta = r.pos - center;
    let min = radius + ROVER_RADIUS;
    let d = delta.length();
    if d >= min {
        return 0.0;
    }
    let n = if d > 1e-4 { delta / d } else { Vec2::X };
    r.pos = center + n * min;
    let into = -r.vel.dot(n);
    if into > 0.0 {
        r.vel += n * into * 1.5;
        into
    } else {
        0.0
    }
}

/// Outcome of two rovers touching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contact {
    None,
    /// Touching or nudging.
    Nudge,
    /// A hard hit: `victim` (0 = a, 1 = b) drops a bonbon.
    Bump {
        victim: usize,
        speed: f32,
    },
}

/// Separate two rovers and exchange momentum. A hard enough hit is a bump; the rover
/// that was moving slower into the contact is the victim.
pub fn collide_rovers(a: &mut Rover, b: &mut Rover) -> Contact {
    let delta = b.pos - a.pos;
    let min = 2.0 * ROVER_RADIUS;
    let d = delta.length();
    if d >= min {
        return Contact::None;
    }
    let n = if d > 1e-4 { delta / d } else { Vec2::X };
    let overlap = min - d;
    a.pos -= n * overlap / 2.0;
    b.pos += n * overlap / 2.0;

    let va = a.vel.dot(n); // a moving towards b
    let vb = b.vel.dot(n); // positive = b moving away from a
    let closing = va - vb;
    if closing <= 0.0 {
        return Contact::Nudge;
    }
    // Equal masses, slightly elastic.
    let impulse = closing * 0.9;
    a.vel -= n * impulse;
    b.vel += n * impulse;

    if closing < BUMP_SPEED || a.bump_cooldown > 0.0 || b.bump_cooldown > 0.0 {
        return Contact::Nudge;
    }
    a.bump_cooldown = BUMP_COOLDOWN;
    b.bump_cooldown = BUMP_COOLDOWN;
    // Whoever drove into the other harder is the attacker.
    let victim = if va >= -vb { 1 } else { 0 };
    Contact::Bump { victim, speed: closing }
}

pub fn touches_bonbon(r: &Rover, bonbon: Vec2) -> bool {
    r.pos.distance(bonbon) < ROVER_RADIUS + BONBON_RADIUS
}

/// Whether a spot is clear for a new bonbon.
pub fn spot_is_free(p: Vec2, arena_radius: f32, pillars: &[(Vec2, f32)], avoid: &[Vec2], min_gap: f32) -> bool {
    p.length() < arena_radius - 2.0
        && pillars.iter().all(|(c, r)| p.distance(*c) > r + 1.5)
        && avoid.iter().all(|a| p.distance(*a) > min_gap)
}

/// Tiny deterministic RNG (xorshift), so tests and replays are reproducible.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    pub fn next_u32(&mut self) -> u32 {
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
    pub fn in_disc(&mut self, radius: f32) -> Vec2 {
        let a = self.f32() * std::f32::consts::TAU;
        let r = radius * self.f32().sqrt();
        Vec2::from_angle(a) * r
    }
}

/// Saved between sessions in the game's save directory.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Records {
    pub best_solo: u32,
    pub rounds_played: u32,
}

pub const RECORDS_FILE: &str = "records.json";

impl Records {
    /// Record a finished round. Returns true for a new solo best.
    pub fn record_round(&mut self, players: usize, scores: &[u32]) -> bool {
        self.rounds_played += 1;
        if players == 1
            && let Some(&s) = scores.first()
            && s > self.best_solo
        {
            self.best_solo = s;
            return true;
        }
        false
    }
}

/// Results of a two-player round: winner index, or `None` for a draw.
pub fn winner(scores: &[u32]) -> Option<usize> {
    let max = *scores.iter().max()?;
    let mut leaders = scores.iter().enumerate().filter(|(_, s)| **s == max);
    let first = leaders.next()?.0;
    if leaders.next().is_some() { None } else { Some(first) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn rover_turns_towards_the_stick_and_accelerates() {
        let mut r = Rover::new(Vec2::ZERO, 0.0); // facing +x
        let up_screen = stick_to_world(Vec2::new(0.0, 1.0)); // −z
        for _ in 0..60 {
            drive(&mut r, up_screen, false, DT);
        }
        assert!(r.forward().dot(Vec2::new(0.0, -1.0)) > 0.99, "should face −z, heading {}", r.heading);
        assert!(r.vel.length() > MAX_SPEED * 0.6);
        assert!(r.pos.y < -2.0);
    }

    #[test]
    fn releasing_the_stick_coasts_to_a_stop() {
        let mut r = Rover::new(Vec2::ZERO, 0.0);
        for _ in 0..60 {
            drive(&mut r, Vec2::X, false, DT);
        }
        for _ in 0..120 {
            drive(&mut r, Vec2::ZERO, false, DT);
        }
        assert!(r.vel.length() < 0.1);
    }

    #[test]
    fn boost_has_a_cooldown() {
        let mut r = Rover::new(Vec2::ZERO, 0.0);
        assert!(drive(&mut r, Vec2::X, true, DT));
        assert!(!drive(&mut r, Vec2::X, true, DT), "second boost too soon");
        for _ in 0..20 {
            drive(&mut r, Vec2::X, false, DT);
        }
        assert!(r.vel.length() > MAX_SPEED, "boost goes faster than the top speed");
        for _ in 0..(BOOST_COOLDOWN / DT) as usize + 1 {
            drive(&mut r, Vec2::X, false, DT);
        }
        assert!(drive(&mut r, Vec2::X, true, DT));
    }

    #[test]
    fn long_frames_are_clamped() {
        let mut a = Rover::new(Vec2::ZERO, 0.0);
        a.vel = Vec2::new(10.0, 0.0);
        drive(&mut a, Vec2::ZERO, false, 2.0);
        assert!(a.pos.x <= 10.0 * MAX_DT + 1e-3);
    }

    #[test]
    fn wall_keeps_rover_inside_and_bounces() {
        let mut r = Rover::new(Vec2::new(30.0, 0.0), 0.0);
        r.vel = Vec2::new(8.0, 0.0);
        let hit = collide_wall(&mut r, 26.0);
        assert!(hit > 7.9);
        assert!(r.pos.length() <= 26.0 - ROVER_RADIUS + 1e-4);
        assert!(r.vel.x < 0.0, "bounced back");
    }

    #[test]
    fn pillar_pushes_rover_out() {
        let mut r = Rover::new(Vec2::new(2.0, 0.0), 0.0);
        r.vel = Vec2::new(-5.0, 0.0);
        let hit = collide_pillar(&mut r, Vec2::ZERO, 2.6);
        assert!(hit > 4.9);
        assert!(r.pos.x >= 2.6 + ROVER_RADIUS - 1e-4);
        assert!(r.vel.x > 0.0);
    }

    #[test]
    fn ramming_makes_the_other_rover_the_victim() {
        let mut a = Rover::new(Vec2::new(0.0, 0.0), 0.0);
        let mut b = Rover::new(Vec2::new(2.0, 0.0), 0.0);
        a.vel = Vec2::new(12.0, 0.0);
        assert_eq!(collide_rovers(&mut a, &mut b), Contact::Bump { victim: 1, speed: 12.0 });
        assert!(b.vel.x > 0.0, "victim is shoved");
        // Cooldown: an immediate second hit is only a nudge.
        b.pos = a.pos + Vec2::new(2.0, 0.0);
        a.vel = Vec2::new(12.0, 0.0);
        b.vel = Vec2::ZERO;
        assert_eq!(collide_rovers(&mut a, &mut b), Contact::Nudge);
    }

    #[test]
    fn rammed_from_the_other_side_too() {
        let mut a = Rover::new(Vec2::new(0.0, 0.0), 0.0);
        let mut b = Rover::new(Vec2::new(2.0, 0.0), 0.0);
        b.vel = Vec2::new(-12.0, 0.0);
        assert!(matches!(collide_rovers(&mut a, &mut b), Contact::Bump { victim: 0, .. }));
    }

    #[test]
    fn gentle_contact_is_not_a_bump() {
        let mut a = Rover::new(Vec2::ZERO, 0.0);
        let mut b = Rover::new(Vec2::new(2.0, 0.0), 0.0);
        a.vel = Vec2::new(3.0, 0.0);
        assert_eq!(collide_rovers(&mut a, &mut b), Contact::Nudge);
        assert!(a.pos.distance(b.pos) >= 2.0 * ROVER_RADIUS - 1e-4);
    }

    #[test]
    fn pickups_and_free_spots() {
        let r = Rover::new(Vec2::ZERO, 0.0);
        assert!(touches_bonbon(&r, Vec2::new(1.5, 0.0)));
        assert!(!touches_bonbon(&r, Vec2::new(2.0, 0.0)));
        let pillars = [(Vec2::ZERO, 2.6)];
        assert!(!spot_is_free(Vec2::new(3.0, 0.0), 26.0, &pillars, &[], 4.0));
        assert!(!spot_is_free(Vec2::new(25.0, 0.0), 26.0, &pillars, &[], 4.0));
        assert!(!spot_is_free(Vec2::new(10.0, 0.0), 26.0, &pillars, &[Vec2::new(11.0, 0.0)], 4.0));
        assert!(spot_is_free(Vec2::new(10.0, 0.0), 26.0, &pillars, &[], 4.0));
    }

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            let (x, y) = (a.f32(), b.f32());
            assert_eq!(x, y);
            assert!((0.0..1.0).contains(&x));
            assert!(a.in_disc(5.0).length() <= 5.0 && b.in_disc(5.0).length() <= 5.0);
        }
    }

    #[test]
    fn records_and_winner() {
        let mut rec = Records::default();
        assert!(rec.record_round(1, &[7]));
        assert!(!rec.record_round(1, &[5]));
        assert!(!rec.record_round(2, &[30, 2]), "two-player rounds don't set the solo best");
        assert_eq!(rec.best_solo, 7);
        assert_eq!(rec.rounds_played, 3);
        assert_eq!(winner(&[3, 5]), Some(1));
        assert_eq!(winner(&[4, 4]), None);
        assert_eq!(winner(&[2]), Some(0));
    }
}
