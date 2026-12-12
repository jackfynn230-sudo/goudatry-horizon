//! A small Verlet solver: points with a last position, stick constraints, block collision through
//! ray clips, and a soft pull towards an anchor. Pure maths over a [`Solid`] world, so the same
//! code steps a body on the server (for hits) and on every client (for drawing), and tests run it
//! over a flat floor.
//!
//! One step is one game tick. Units are blocks.

use crate::math::*;

/// What the bodies collide with: a ray clip against block colliders.
pub trait Solid {
    /// The first collider face the segment `from`→`to` meets: the point and the face's outward
    /// normal. None when the way is clear.
    fn clip(&self, from: V3, to: V3) -> Option<(V3, V3)>;
}

/// Vanilla's gravity (blocks per tick per tick).
pub const GRAVITY: f64 = 0.08;
/// Air drag per tick.
pub const DRAG: f64 = 0.98;
/// Of a point's sliding speed, what a contact takes away each tick.
pub const FRICTION: f64 = 0.45;
/// Constraint passes per step.
const PASSES: usize = 6;
/// The fastest a point may move in a tick (a launched body still collides).
const MAX_STEP: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub pos: V3,
    pub prev: V3,
    /// How far its surface sits from its centre: it rests this far off a face.
    pub radius: f64,
    /// Whether it touched something this step.
    pub touching: bool,
    /// The face it last touched (its outward normal).
    pub normal: V3,
}

impl Point {
    pub fn new(pos: V3, radius: f64) -> Point {
        Point { pos, prev: pos, radius, touching: false, normal: [0.0, 1.0, 0.0] }
    }
    pub fn velocity(&self) -> V3 {
        sub(self.pos, self.prev)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Held at its rest length.
    Equal,
    /// Pushed apart when closer than the rest length (a fold limit).
    Min,
    /// Pulled together when further than the rest length.
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stick {
    pub a: usize,
    pub b: usize,
    pub rest: f64,
    /// 0..1: the share of the error fixed each pass.
    pub stiffness: f64,
    pub kind: Kind,
}

/// A body: its points, its sticks, and an optional anchor the `anchored` point is pulled to.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub points: Vec<Point>,
    pub sticks: Vec<Stick>,
    pub anchor: Option<Anchor>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub point: usize,
    pub at: V3,
    /// 0..1 per pass.
    pub pull: f64,
}

impl Body {
    /// A stick at the points' current distance.
    pub fn stick(&mut self, a: usize, b: usize, stiffness: f64, kind: Kind) {
        let rest = len(sub(self.points[a].pos, self.points[b].pos));
        self.sticks.push(Stick { a, b, rest, stiffness, kind });
    }

    /// Give every point a velocity (the next step moves it that far).
    pub fn set_velocity(&mut self, v: V3) {
        for p in &mut self.points {
            p.prev = sub(p.pos, v);
        }
    }

    /// Add `v` to one point's velocity.
    pub fn push(&mut self, i: usize, v: V3) {
        let p = &mut self.points[i];
        p.prev = sub(p.prev, v);
    }

    /// Move the whole body by `d`, velocities kept.
    pub fn shift(&mut self, d: V3) {
        for p in &mut self.points {
            p.pos = add(p.pos, d);
            p.prev = add(p.prev, d);
        }
    }

    pub fn centre(&self) -> V3 {
        let n = self.points.len().max(1) as f64;
        scale(self.points.iter().fold([0.0; 3], |a, p| add(a, p.pos)), 1.0 / n)
    }

    /// The fastest point's speed.
    pub fn speed(&self) -> f64 {
        self.points.iter().map(|p| len(p.velocity())).fold(0.0, f64::max)
    }

    pub fn touching(&self) -> bool {
        self.points.iter().any(|p| p.touching)
    }

    /// One tick: move every point by its velocity and gravity, collide it, then hold the sticks
    /// and the anchor, colliding each correction too.
    pub fn step(&mut self, world: &dyn Solid) {
        for p in &mut self.points {
            let mut v = scale(p.velocity(), DRAG);
            v[1] -= GRAVITY;
            let l = len(v);
            if l > MAX_STEP {
                v = scale(v, MAX_STEP / l);
            }
            p.prev = p.pos;
            p.touching = false;
            let to = add(p.pos, v);
            move_point(p, to, world);
        }
        for _ in 0..PASSES {
            for k in 0..self.sticks.len() {
                let s = self.sticks[k];
                let (pa, pb) = (self.points[s.a].pos, self.points[s.b].pos);
                let d = sub(pb, pa);
                let l = len(d);
                if l < 1e-9 {
                    continue;
                }
                let wrong = match s.kind {
                    Kind::Equal => true,
                    Kind::Min => l < s.rest,
                    Kind::Max => l > s.rest,
                };
                if !wrong {
                    continue;
                }
                let fix = scale(d, (l - s.rest) / l * 0.5 * s.stiffness);
                let to_a = add(pa, fix);
                let to_b = sub(pb, fix);
                move_point(&mut self.points[s.a], to_a, world);
                move_point(&mut self.points[s.b], to_b, world);
            }
            if let Some(a) = self.anchor {
                let p = self.points[a.point].pos;
                let to = add(p, scale(sub(a.at, p), a.pull));
                move_point(&mut self.points[a.point], to, world);
            }
        }
        // Contacts, on the velocity the sticks left: nothing keeps moving into a face, and the
        // slide along it loses its friction share. A body barely moving settles.
        for p in &mut self.points {
            if !p.touching {
                continue;
            }
            let v = p.velocity();
            let n = p.normal;
            let vn = dot(v, n);
            let along = sub(v, scale(n, vn));
            let keep = add(scale(along, 1.0 - FRICTION), scale(n, vn.max(0.0) * 0.3));
            p.prev = sub(p.pos, keep);
        }
        if self.speed() < 0.006 {
            for p in &mut self.points {
                p.prev = p.pos;
            }
        }
    }
}

/// Move a point to `to`, stopping it at the first face on the way.
fn move_point(p: &mut Point, to: V3, world: &dyn Solid) {
    let from = p.pos;
    let d = sub(to, from);
    let l = len(d);
    if l < 1e-9 {
        return;
    }
    // Reach a radius further, so the surface stops at the face rather than the centre.
    let dir = scale(d, 1.0 / l);
    let probe = add(to, scale(dir, p.radius));
    match world.clip(from, probe) {
        None => p.pos = to,
        Some((hit, normal)) => {
            p.touching = true;
            p.normal = normal;
            // Stopped at the face, keeping the part of the move along it.
            let rest = add(hit, scale(normal, p.radius.max(0.01)));
            let left = sub(to, rest);
            p.pos = add(rest, sub(left, scale(normal, dot(left, normal).min(0.0))));
        }
    }
}

/// A flat floor at `y`, for tests.
pub struct Floor(pub f64);

impl Solid for Floor {
    fn clip(&self, from: V3, to: V3) -> Option<(V3, V3)> {
        if from[1] < self.0 {
            // Already under it: out the top.
            return Some(([from[0], self.0, from[2]], [0.0, 1.0, 0.0]));
        }
        if to[1] >= self.0 {
            return None;
        }
        let t = (from[1] - self.0) / (from[1] - to[1]);
        Some((add(from, scale(sub(to, from), t)), [0.0, 1.0, 0.0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_point_lands_and_stays_on_the_floor() {
        let mut b = Body { points: vec![Point::new([0.0, 3.0, 0.0], 0.1)], ..Body::default() };
        for _ in 0..80 {
            b.step(&Floor(0.0));
        }
        let y = b.points[0].pos[1];
        assert!((y - 0.1).abs() < 0.02, "rests a radius up, not {y}");
        assert!(b.speed() < 0.01);
    }

    #[test]
    fn a_sliding_point_slows_on_the_ground() {
        let mut b = Body { points: vec![Point::new([0.0, 0.1, 0.0], 0.1)], ..Body::default() };
        b.set_velocity([0.5, 0.0, 0.0]);
        for _ in 0..40 {
            b.step(&Floor(0.0));
        }
        assert!(b.speed() < 0.01, "friction stops it");
        assert!(b.points[0].pos[0] > 0.3 && b.points[0].pos[0] < 3.0);
    }

    #[test]
    fn sticks_hold_their_length_through_a_fall() {
        let mut b = Body { points: vec![Point::new([0.0, 2.0, 0.0], 0.05), Point::new([0.0, 2.5, 0.3], 0.05)], ..Body::default() };
        b.stick(0, 1, 1.0, Kind::Equal);
        let rest = b.sticks[0].rest;
        for _ in 0..80 {
            b.step(&Floor(0.0));
        }
        let l = len(sub(b.points[0].pos, b.points[1].pos));
        assert!((l - rest).abs() < 0.02, "{l} vs {rest}");
        assert!(b.points.iter().all(|p| p.pos[1] > 0.0));
    }

    #[test]
    fn the_anchor_pulls_its_point_along() {
        let mut b = Body { points: vec![Point::new([0.0, 0.1, 0.0], 0.1)], ..Body::default() };
        b.anchor = Some(Anchor { point: 0, at: [2.0, 0.1, 0.0], pull: 0.3 });
        for _ in 0..30 {
            b.step(&Floor(0.0));
        }
        assert!(b.points[0].pos[0] > 1.9);
    }
}
