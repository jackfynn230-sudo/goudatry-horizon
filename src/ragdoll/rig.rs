//! The bodies the solver steps: a humanoid's fifteen joints (players and humanoid mobs), and a
//! rigid box for every other mob. Built standing at a body's feet, turned to its yaw, sized by
//! its scale; joint numbers are fixed so the server, the clients and the drawing agree.

use super::verlet::{Anchor, Body, Kind, Point};
use crate::math::*;

pub const HEAD: usize = 0;
pub const NECK: usize = 1;
pub const PELVIS: usize = 2;
pub const R_SHOULDER: usize = 3;
pub const R_ELBOW: usize = 4;
pub const R_HAND: usize = 5;
pub const L_SHOULDER: usize = 6;
pub const L_ELBOW: usize = 7;
pub const L_HAND: usize = 8;
pub const R_HIP: usize = 9;
pub const R_KNEE: usize = 10;
pub const R_FOOT: usize = 11;
pub const L_HIP: usize = 12;
pub const L_KNEE: usize = 13;
pub const L_FOOT: usize = 14;
pub const JOINTS: usize = 15;

/// The way a body facing `yaw` (degrees, vanilla's: 0 south, 90 west) looks, and its left.
pub fn facing(yaw: f64) -> (V3, V3) {
    let r = yaw.to_radians();
    ([-r.sin(), 0.0, r.cos()], [r.cos(), 0.0, r.sin()])
}

/// A standing humanoid's joints, relative to its feet: (sideways to its left, up), in blocks at
/// scale 1, from the vanilla model (shoulder pivots 5 texels out and 22 up, elbows 4 texels down
/// the arm, hands at its end, hips 1.9 out at 12 up, knees halfway down the leg).
const STAND: [(f64, f64, f64); JOINTS] = [
    (0.0, 1.75, 0.22),     // head (its centre)
    (0.0, 1.5, 0.12),      // neck
    (0.0, 0.75, 0.13),     // pelvis
    (-0.3125, 1.375, 0.12), // right shoulder
    (-0.3125, 1.125, 0.1), // right elbow
    (-0.3125, 0.75, 0.09), // right hand
    (0.3125, 1.375, 0.12), // left shoulder
    (0.3125, 1.125, 0.1),  // left elbow
    (0.3125, 0.75, 0.09),  // left hand
    (-0.12, 0.75, 0.11),   // right hip
    (-0.12, 0.375, 0.1),   // right knee
    (-0.12, 0.1, 0.1),     // right foot
    (0.12, 0.75, 0.11),    // left hip
    (0.12, 0.375, 0.1),    // left knee
    (0.12, 0.1, 0.1),      // left foot
];

/// A humanoid standing at `feet`, facing `yaw`, `size` times a player's height.
pub fn humanoid(feet: V3, yaw: f64, size: f64) -> Body {
    let (_, left) = facing(yaw);
    let mut b = Body::default();
    for (side, up, r) in STAND {
        let p = add(feet, add(scale(left, side * size), [0.0, up * size, 0.0]));
        b.points.push(Point::new(p, r * size));
    }
    // The torso: every pair of its six points, so it holds its shape.
    let torso = [NECK, PELVIS, R_SHOULDER, L_SHOULDER, R_HIP, L_HIP];
    for i in 0..torso.len() {
        for j in i + 1..torso.len() {
            b.stick(torso[i], torso[j], 1.0, Kind::Equal);
        }
    }
    // The head on the neck, a little loose on the shoulders.
    b.stick(HEAD, NECK, 1.0, Kind::Equal);
    b.stick(HEAD, R_SHOULDER, 0.4, Kind::Equal);
    b.stick(HEAD, L_SHOULDER, 0.4, Kind::Equal);
    b.stick(HEAD, PELVIS, 0.5, Kind::Equal);
    for (s, e, h) in [(R_SHOULDER, R_ELBOW, R_HAND), (L_SHOULDER, L_ELBOW, L_HAND)] {
        b.stick(s, e, 1.0, Kind::Equal);
        b.stick(e, h, 1.0, Kind::Equal);
        // The elbow folds, but not flat.
        let rest = 0.22 * size;
        b.sticks.push(super::verlet::Stick { a: s, b: h, rest, stiffness: 0.8, kind: Kind::Min });
    }
    for (hip, k, f) in [(R_HIP, R_KNEE, R_FOOT), (L_HIP, L_KNEE, L_FOOT)] {
        b.stick(hip, k, 1.0, Kind::Equal);
        b.stick(k, f, 1.0, Kind::Equal);
        let rest = 0.3 * size;
        b.sticks.push(super::verlet::Stick { a: hip, b: f, rest, stiffness: 0.8, kind: Kind::Min });
    }
    // The legs stay apart a little, and can't cross through each other at the knees.
    let knees = 0.12 * size;
    b.sticks.push(super::verlet::Stick { a: R_KNEE, b: L_KNEE, rest: knees, stiffness: 0.5, kind: Kind::Min });
    b.sticks.push(super::verlet::Stick { a: R_FOOT, b: L_FOOT, rest: knees, stiffness: 0.5, kind: Kind::Min });
    b
}

/// A rigid box (a mob's hit box): its eight corners held by every pair, standing at `feet`.
pub fn rigid_box(feet: V3, yaw: f64, width: f64, height: f64) -> Body {
    let (fwd, left) = facing(yaw);
    let mut b = Body::default();
    let r = 0.04;
    for k in 0..8 {
        let sx = if k & 1 == 0 { -0.5 } else { 0.5 };
        let sy = if k & 2 == 0 { 0.0 } else { 1.0 };
        let sz = if k & 4 == 0 { -0.5 } else { 0.5 };
        let p = add(feet, add(add(scale(left, sx * width), scale(fwd, sz * width)), [0.0, sy * height + r, 0.0]));
        b.points.push(Point::new(p, r));
    }
    for i in 0..8 {
        for j in i + 1..8 {
            b.stick(i, j, 1.0, Kind::Equal);
        }
    }
    b
}

/// Tip a standing body over towards `dir` (horizontal): every point gets the velocity of the
/// body turning about its leading bottom edge, the top moving at `speed`.
pub fn topple(b: &mut Body, dir: V3, speed: f64) {
    let d = norm([dir[0], 0.0, dir[2]]);
    let (lo, hi) = b.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.pos[1]), hi.max(p.pos[1])));
    let front = b.points.iter().map(|p| dot(p.pos, d)).fold(f64::MIN, f64::max);
    let c = b.centre();
    // A point on the edge it tips over: the front of its footprint, at its feet.
    let pivot = add([c[0], lo, c[2]], scale(d, front - dot(c, d)));
    let spin = scale(cross([0.0, 1.0, 0.0], d), speed / (hi - lo).max(0.1));
    for i in 0..b.points.len() {
        let r = sub(b.points[i].pos, pivot);
        b.push(i, cross(spin, r));
    }
}

/// Hold a body near where its entity is: the pelvis (or the box's centre corner) is pulled to
/// `at`, softly, so the body lies where the game moves the entity.
pub fn anchor(b: &mut Body, point: usize, at: V3, pull: f64) {
    b.anchor = Some(Anchor { point, at, pull });
}

#[cfg(test)]
mod tests {
    use super::super::verlet::Floor;
    use super::*;

    fn lengths(b: &Body) -> Vec<f64> {
        b.sticks.iter().filter(|s| s.kind == Kind::Equal).map(|s| len(sub(b.points[s.a].pos, b.points[s.b].pos))).collect()
    }

    #[test]
    fn a_pushed_humanoid_falls_flat_in_one_piece() {
        let mut b = humanoid([0.0, 0.0, 0.0], 0.0, 1.0);
        let before = lengths(&b);
        topple(&mut b, [0.0, 0.0, 1.0], 0.12);
        for _ in 0..140 {
            b.step(&Floor(0.0));
        }
        let head = b.points[HEAD].pos;
        let pelvis = b.points[PELVIS].pos;
        assert!(head[1] < 0.45, "head lies low ({:.2})", head[1]);
        assert!(pelvis[1] < 0.45, "pelvis lies low ({:.2})", pelvis[1]);
        assert!(head[2] > 0.5, "it fell the way it was pushed ({:.2})", head[2]);
        assert!(b.points.iter().all(|p| p.pos[1] >= p.radius - 0.03), "nothing sinks into the floor");
        for (a, z) in before.iter().zip(lengths(&b)) {
            assert!((a - z).abs() < 0.06, "a bone stretched from {a:.2} to {z:.2}");
        }
        assert!(b.speed() < 0.02, "it comes to rest ({:.3})", b.speed());
    }

    #[test]
    fn the_rig_faces_its_yaw() {
        let b = humanoid([0.0, 0.0, 0.0], 90.0, 1.0);
        // Facing west (-x): its left is south (+z)... vanilla's yaw 90 faces west, its left is -z.
        let (fwd, left) = facing(90.0);
        assert!(fwd[0] < -0.99);
        let across = sub(b.points[L_SHOULDER].pos, b.points[R_SHOULDER].pos);
        assert!(dot(norm(across), left) > 0.99);
    }

    #[test]
    fn a_toppled_box_lands_on_its_side() {
        let mut b = rigid_box([0.0, 0.0, 0.0], 0.0, 0.9, 1.4);
        topple(&mut b, [1.0, 0.0, 0.0], 0.3);
        for _ in 0..140 {
            b.step(&Floor(0.0));
        }
        let top = b.points.iter().map(|p| p.pos[1]).fold(f64::MIN, f64::max);
        assert!(top < 1.1, "lying, its top is low ({top:.2})");
        assert!(b.speed() < 0.02);
    }
}
