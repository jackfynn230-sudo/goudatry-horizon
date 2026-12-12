//! Where a posed humanoid's arms are in the world. The server sweeps these points for hits and
//! the client draws the arms, the held weapon and the trail through the same maths, so what you
//! see swing is what can hit you.
//!
//! The model frame is vanilla's: texels, +y down from the neck (the feet 24 down), the front
//! towards -z, the right arm at x = -5. `LivingEntityRenderer` turns it into the entity's frame
//! with `scale(1, -1, -1)` and a 1.501-block lift, and that frame into the world by the body yaw.

use super::moves::{Arm, Move, Pose, Side, Window};
use crate::math::*;

/// The elbow's height in an arm's own frame (texels below the shoulder pivot).
pub const ELBOW: f64 = 4.0;
/// Between a body's hips (texels, model frame): a player's lean turns the upper body about it.
pub const HIPS: [f64; 3] = [0.0, 12.0, 0.0];
/// The point a player's aim turns the upper body about: between the shoulder pivots.
pub const AIM_PIVOT: [f64; 3] = [0.0, 2.0, 0.0];
/// The grip: where a held item sits in the arm (`ItemInHandLayer`), texels.
pub const GRIP: [f64; 3] = [0.0, 10.0, -1.0];
/// Fingertips, for a bare-handed swipe.
pub const FINGERS: [f64; 3] = [0.0, 12.5, -0.5];

/// A mob's body in the world: its feet, the way it faces, its size.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub feet: V3,
    pub yaw_deg: f64,
    pub scale: f64,
    /// How much lower its arms are aimed (`moves::arm_drop`).
    pub drop: f32,
    /// A player's whole swing turned down (positive) or up about the shoulders' line, radians:
    /// the swing goes where they look, or at their target.
    pub aim: f64,
    /// A player's body: its lean tips the whole upper body (head, shoulders, arms) about the
    /// hips, as a body bends, rather than only the torso about the neck as vanilla's mob models
    /// do; the legs stay joined to it.
    pub hips: bool,
}

impl Frame {
    pub fn forward(&self) -> V3 {
        let y = self.yaw_deg.to_radians();
        [-y.sin(), 0.0, y.cos()]
    }
    pub fn left(&self) -> V3 {
        let y = self.yaw_deg.to_radians();
        [y.cos(), 0.0, y.sin()]
    }
    /// An upper-body point (texels, model frame) turned by `aim` about the shoulders' line.
    pub fn aimed(&self, m: [f64; 3]) -> [f64; 3] {
        if self.aim == 0.0 {
            return m;
        }
        let r = rot_zyx(sub(m, AIM_PIVOT), 0.0, 0.0, self.aim);
        add(r, AIM_PIVOT)
    }
    /// An upper-body point of `pose` (texels, model frame): aimed, then for a player leaned about
    /// the hips.
    pub fn upper(&self, pose: &Pose, m: [f64; 3]) -> [f64; 3] {
        let m = self.aimed(m);
        if !self.hips || pose.lean == 0.0 {
            return m;
        }
        add(HIPS, rot_zyx(sub(m, HIPS), 0.0, 0.0, f64::from(pose.lean)))
    }
    /// A model-frame point (texels) to the world.
    pub fn world(&self, m: [f64; 3]) -> V3 {
        let (x, y, z) = (m[0] / 16.0 * self.scale, (1.501 - m[1] / 16.0) * self.scale, -m[2] / 16.0 * self.scale);
        add(add(add(self.feet, scale(self.left(), x)), [0.0, y, 0.0]), scale(self.forward(), z))
    }
}

/// `rotationZYX(z, y, x)` applied to a vector: x first, then y, then z.
pub fn rot_zyx(v: [f64; 3], z: f64, y: f64, x: f64) -> [f64; 3] {
    let (sx, cx) = x.sin_cos();
    let v = [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx];
    let (sy, cy) = y.sin_cos();
    let v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy];
    let (sz, cz) = z.sin_cos();
    [v[0] * cz - v[1] * sz, v[0] * sz + v[1] * cz, v[2]]
}

/// `bodymesh::bend` for one point: below the joint, turned about x by up to `angle`.
pub fn bend_point(p: [f64; 3], joint: f64, angle: f64) -> [f64; 3] {
    let t = ((p[1] - joint + 1.0) / 2.0).clamp(0.0, 1.0);
    let a = angle * t * t * (3.0 - 2.0 * t);
    if a == 0.0 {
        return p;
    }
    let (s, c) = a.sin_cos();
    let dy = p[1] - joint;
    [p[0], joint + dy * c - p[2] * s, dy * s + p[2] * c]
}

fn arm_of(pose: &Pose, right: bool) -> Arm {
    if right { pose.right } else { pose.left }
}

/// An arm's shoulder pivot in the model frame, carried round by the torso's twist (as vanilla's
/// attack animation moves it).
pub fn shoulder(pose: &Pose, right: bool, extra_twist: f64) -> [f64; 3] {
    let sx = if right { -5.0 } else { 5.0 };
    let t = f64::from(pose.twist) + extra_twist;
    [sx * t.cos(), 2.0, -sx * t.sin()]
}

/// The arm's absolute rotations (x, y, z) with the twist added to its yaw.
pub fn arm_rotation(pose: &Pose, right: bool, extra_twist: f64) -> [f64; 3] {
    let a = arm_of(pose, right);
    [f64::from(a.pitch), f64::from(a.yaw) + f64::from(pose.twist) + extra_twist, f64::from(a.roll)]
}

/// A point of the arm's own frame (texels) to the model frame, with the elbow bent.
pub fn arm_point(pose: &Pose, right: bool, local: [f64; 3], extra_twist: f64) -> [f64; 3] {
    let a = arm_of(pose, right);
    let q = bend_point(local, ELBOW, f64::from(a.elbow));
    let [x, y, z] = arm_rotation(pose, right, extra_twist);
    let r = rot_zyx(q, z, y, x);
    let p = shoulder(pose, right, extra_twist);
    [p[0] + r[0], p[1] + r[1], p[2] + r[2]]
}

/// What a strike is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// Weapon length in texels (0 bare-handed).
    pub blade: f64,
    /// How far the weapon is tipped from straight out of the fist (across the grip, 0) toward
    /// along the forearm (a thrust, pi/2), radians.
    pub tilt: f64,
}

impl Reach {
    pub const BARE: Reach = Reach { blade: 0.0, tilt: 0.0 };
    /// A weapon across the grip, or along the forearm (`along`).
    pub fn new(blade: f64, along: bool) -> Reach {
        Reach { blade, tilt: if along { std::f64::consts::FRAC_PI_2 } else { 0.0 } }
    }
    pub fn tip(&self) -> [f64; 3] {
        if self.blade <= 0.0 { FINGERS } else { add(GRIP, scale(blade_dir(self.tilt), self.blade)) }
    }
}

/// A held blade's direction in the forearm's frame, tipped `tilt` from across the grip toward
/// along the forearm.
pub fn blade_dir(tilt: f64) -> [f64; 3] {
    [0.0, tilt.sin(), -tilt.cos()]
}

/// A flat item held in the hand (a sword's or axe's sprite, `item/handheld`'s third-person
/// transform under `ItemInHandLayer`) points this far from across the grip: its blade runs
/// (0, 0.17, -0.98) in the forearm's frame, its flat faces the arm's side, its edges up and down
/// the arm.
pub const HELD_TILT: f64 = 0.1745;

/// Where that held sprite's handle sits in the fist (forearm frame, texels; worked out from
/// `item/handheld`'s transform under `ItemInHandLayer`): a held item is turned about this point,
/// so its blade stays coming out of the fist whichever way it is tipped.
pub const HANDLE: [f64; 3] = [-1.0, 8.5, -0.3];

/// The turn of a two-edged blade about its own length (radians) that puts an edge, not the flat,
/// in front of where its tip is going at move tick `t`: the tip's way between `t - 0.5` and
/// `t + 0.5`, seen in the forearm's frame. Fades to none as the blade stops moving.
pub fn edge_roll(pose_at: &dyn Fn(f32) -> Pose, t: f32, blade: f64, tilt: f64) -> f64 {
    let d = blade_dir(tilt);
    let tip = add(GRIP, scale(d, blade.max(6.0)));
    let p = pose_at(t);
    let g = arm_point(&p, true, GRIP, 0.0);
    let axis = |v: [f64; 3]| sub(arm_point(&p, true, add(GRIP, v), 0.0), g);
    let (ex, ey, ez) = (axis([1.0, 0.0, 0.0]), axis([0.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0]));
    let m = sub(arm_point(&pose_at(t + 0.5), true, tip, 0.0), arm_point(&pose_at(t - 0.5), true, tip, 0.0));
    let ml = [dot(m, ex), dot(m, ey), dot(m, ez)];
    let perp = sub(ml, scale(d, dot(ml, d)));
    let speed = len(perp);
    if speed < 1e-6 {
        return 0.0;
    }
    // The edge as held: up the arm, square to the blade.
    let e = [0.0, -tilt.cos(), -tilt.sin()];
    let mut phi = dot(perp, cross(d, e)).atan2(dot(perp, e));
    // Either edge will do.
    let half = std::f64::consts::FRAC_PI_2;
    if phi > half {
        phi -= std::f64::consts::PI;
    } else if phi < -half {
        phi += std::f64::consts::PI;
    }
    phi * (speed / 2.0).min(1.0)
}

/// One arm's elbow, hand and weapon tip in the world.
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    pub elbow: V3,
    pub hand: V3,
    pub tip: V3,
}

pub fn limb(frame: &Frame, pose: &Pose, right: bool, reach: Reach) -> Limb {
    let w = |p: [f64; 3]| frame.world(frame.upper(pose, arm_point(pose, right, p, 0.0)));
    Limb { elbow: w([0.0, ELBOW, 0.0]), hand: w(GRIP), tip: w(reach.tip()) }
}

/// A posed player's 15 joints in the world (the ragdoll rig's, `ragdoll::rig`), for drawing the
/// body through the ragdoll's player drawing: the arms by the arcs' own maths, the torso and
/// head leaning about the neck as the mobs' bodies do.
pub fn player_rig(frame: &Frame, pose: &Pose) -> [V3; 15] {
    let twist = f64::from(pose.twist);
    // The upper body leans about the hips (`Frame::upper`), so the legs stay joined to it.
    let frame = &Frame { hips: true, ..*frame };
    let up = |m: [f64; 3]| frame.world(frame.upper(pose, m));
    let arm = |right: bool, y: f64| up(arm_point(pose, right, [0.0, y, 0.0], 0.0));
    let leg = |right: bool, y: f64| frame.world(leg_point(pose, right, [0.0, y, 0.0]));
    // The head nods a little with the aim (it leans with the body already).
    let nod = frame.aim * 0.5;
    [
        up(rot_zyx([0.0, -4.0, 0.0], 0.0, twist * 0.6, nod)),
        up([0.0, 0.0, 0.0]),
        frame.world(rot_zyx(HIPS, 0.0, twist, 0.0)),
        up(shoulder(pose, true, 0.0)),
        arm(true, ELBOW),
        arm(true, 10.0),
        up(shoulder(pose, false, 0.0)),
        arm(false, ELBOW),
        arm(false, 10.0),
        leg(true, 0.0),
        leg(true, KNEE),
        leg(true, 10.4),
        leg(false, 0.0),
        leg(false, KNEE),
        leg(false, 10.4),
    ]
}

/// The leg's knee (texels below the hip pivot), and the heel and toes in the leg's frame.
pub const KNEE: f64 = 6.0;
pub const HEEL: [f64; 3] = [0.0, 11.5, 1.0];
pub const TOE: [f64; 3] = [0.0, 12.0, -2.5];

/// A point of a leg's own frame (texels) to the model frame: its hip pitch, its knee bent.
pub fn leg_point(pose: &Pose, right: bool, local: [f64; 3]) -> [f64; 3] {
    let l = if right { pose.right_leg } else { pose.left_leg };
    let q = bend_point(local, KNEE, f64::from(l.knee));
    let r = rot_zyx(q, 0.0, 0.0, f64::from(l.hip));
    [if right { -1.9 } else { 1.9 } + r[0], 12.0 + r[1], r[2]]
}

/// One leg's knee, heel and toes in the world (as a [`Limb`]: elbow, hand, tip).
pub fn foot(frame: &Frame, pose: &Pose, right: bool) -> Limb {
    let w = |p: [f64; 3]| frame.world(leg_point(pose, right, p));
    Limb { elbow: w([0.0, KNEE, 0.0]), hand: w(HEEL), tip: w(TOE) }
}

/// A body strike's line (pass 4): from the chest, `h` tenths of a block up (tipped forward with
/// the body's lean), out `reach` tenths, at the frame's scale. As a [`Limb`]: chest, middle, tip.
pub fn body_line(frame: &Frame, pose: &Pose, h: u8, reach: u8) -> Limb {
    let s = frame.scale;
    let (h, r) = (f64::from(h) / 10.0 * s, f64::from(reach) / 10.0 * s);
    let fwd = frame.forward();
    let lean = f64::from(pose.lean);
    let chest = add(frame.feet, [0.0, h, 0.0]);
    let dir = add(scale(fwd, lean.cos()), [0.0, -lean.sin() * 0.6, 0.0]);
    let tip = add(chest, scale(norm(dir), r));
    Limb { elbow: chest, hand: scale(add(chest, tip), 0.5), tip }
}

/// What a window strikes with on side `right`: an arm, or for a stomp the foot.
pub fn striker(frame: &Frame, pose: &Pose, side: Side, right: bool, reach: Reach) -> Limb {
    match side {
        Side::RightFoot => foot(frame, pose, true),
        Side::Body { h, reach } => body_line(frame, pose, h, reach),
        _ => limb(frame, pose, right, reach),
    }
}

pub fn sides(side: Side) -> &'static [bool] {
    match side {
        Side::Right | Side::RightFoot | Side::Body { .. } => &[true],
        Side::Left => &[false],
        Side::Both => &[true, false],
    }
}

/// A piece of the swept arc: a segment that can hit, and the blow's direction there.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub a: V3,
    pub b: V3,
    pub dir: V3,
}

/// The segments a window sweeps between move ticks `t0` and `t1` (sampled four times a tick):
/// each arm's forearm and weapon at each sample, and the paths the hand and the tip took.
pub fn sweep(m: &Move, w: &Window, t0: f32, t1: f32, frame: &Frame, reach: Reach) -> Vec<Piece> {
    let (lo, hi) = (t0.max(w.from), t1.min(w.to));
    if hi <= lo {
        return Vec::new();
    }
    let steps = ((hi - lo) * 4.0).ceil().max(1.0) as usize;
    let mut out = Vec::new();
    for &right in sides(w.side) {
        let mut prev = striker(frame, &m.aimed_at(lo, frame.drop), w.side, right, reach);
        for i in 1..=steps {
            let t = lo + (hi - lo) * i as f32 / steps as f32;
            let now = striker(frame, &m.aimed_at(t, frame.drop), w.side, right, reach);
            let travel = sub(now.tip, prev.tip);
            let dir = if len(travel) > 1e-4 { norm(travel) } else { norm(sub(now.tip, now.hand)) };
            for (a, b) in [(now.elbow, now.hand), (now.hand, now.tip), (prev.tip, now.tip), (prev.hand, now.hand)] {
                out.push(Piece { a, b, dir });
            }
            // A body is thick: its line again, a little to each side and up and down.
            if let Side::Body { .. } = w.side {
                let side = scale(frame.left(), 0.3 * frame.scale);
                let up = [0.0, 0.25 * frame.scale, 0.0];
                for off in [side, scale(side, -1.0), up, scale(up, -1.0)] {
                    out.push(Piece { a: add(now.elbow, off), b: add(now.tip, off), dir });
                }
            }
            prev = now;
        }
    }
    out
}

/// Where segment a-b first enters the box (lo, hi), as its fraction along the segment.
pub fn segment_box(a: V3, b: V3, lo: V3, hi: V3) -> Option<f64> {
    let d = sub(b, a);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if a[k] < lo[k] || a[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (p, q) = ((lo[k] - a[k]) / d[k], (hi[k] - a[k]) / d[k]);
        t0 = t0.max(p.min(q));
        t1 = t1.min(p.max(q));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// The first piece that meets a body's box (grown by `pad`), and where: the point, clamped onto
/// the unpadded box, and the blow's direction.
pub fn first_contact(pieces: &[Piece], bbox: [V3; 2], pad: f64) -> Option<(V3, V3)> {
    let lo = sub(bbox[0], [pad; 3]);
    let hi = add(bbox[1], [pad; 3]);
    for p in pieces {
        if let Some(t) = segment_box(p.a, p.b, lo, hi) {
            let at = add(p.a, scale(sub(p.b, p.a), t));
            let clamped = [at[0].clamp(bbox[0][0], bbox[1][0]), at[1].clamp(bbox[0][1], bbox[1][1]), at[2].clamp(bbox[0][2], bbox[1][2])];
            return Some((clamped, p.dir));
        }
    }
    None
}

/// Mix the vanilla pose `a` towards ours by `t` (move start and end blend in and out).
pub fn blend_weight(t: f32, length: f32) -> f32 {
    let fade_in = (t / 3.0).clamp(0.0, 1.0);
    let fade_out = ((length - t) / 4.0).clamp(0.0, 1.0);
    let w = fade_in.min(fade_out);
    w * w * (3.0 - 2.0 * w)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sideways_slash_turns_the_edge_to_lead_and_a_chop_doesnt() {
        use crate::combat::moves::lerp_pose;
        use crate::combat::pmoves::STAND;
        let level = |yaw: f32, pitch: f32| {
            let mut p = STAND;
            p.right.pitch = pitch;
            p.right.yaw = yaw;
            p
        };
        // Across the body, level: as held, the flat would lead.
        let slash = |s: f32| level(0.6 - 0.12 * s, -1.5);
        let roll = edge_roll(&slash, 5.0, 13.0, 1.0);
        assert!(roll.abs() > 1.2, "a level slash turns the blade about a quarter turn: {roll}");
        // Straight down from overhead: the edge already leads.
        let chop = |s: f32| level(0.0, -2.8 + 0.2 * s);
        let roll = edge_roll(&chop, 5.0, 13.0, 1.0);
        assert!(roll.abs() < 0.15, "a chop stays as held: {roll}");
        // Standing still: no turn.
        let still = |_s: f32| lerp_pose(&STAND, &STAND, 1.0);
        assert_eq!(edge_roll(&still, 5.0, 13.0, 1.0), 0.0);
    }

    #[test]
    fn a_leaning_player_stays_in_one_piece() {
        use crate::combat::pmoves::PLAYER_SCALE;
        use crate::ragdoll::rig;
        let frame = Frame { feet: [0.0; 3], yaw_deg: 30.0, scale: PLAYER_SCALE, drop: 0.0, aim: 0.0, hips: true };
        let mut p = crate::combat::pmoves::STAND;
        for lean in [0.0f32, 0.7, -0.5, 1.4] {
            p.lean = lean;
            let j = player_rig(&frame, &p);
            let hips = scale(add(j[rig::R_HIP], j[rig::L_HIP]), 0.5);
            // The torso's bottom at the hips; the shoulders a torso's length from them.
            assert!(len(sub(j[rig::PELVIS], hips)) < 1e-6, "lean {lean}: pelvis off the hips");
            let torso = len(sub(j[rig::NECK], j[rig::PELVIS])) * 16.0 / PLAYER_SCALE;
            assert!((torso - 12.0).abs() < 1e-6, "lean {lean}: torso {torso}");
        }
    }

    #[test]
    fn a_standing_player_rig_matches_the_ragdolls() {
        use crate::combat::pmoves;
        let frame = Frame { feet: [3.0, 64.0, -2.0], yaw_deg: 37.0, scale: pmoves::PLAYER_SCALE, drop: 0.0, aim: 0.0, hips: false };
        let ours = player_rig(&frame, &pmoves::STAND);
        let theirs = crate::ragdoll::rig::humanoid(frame.feet, frame.yaw_deg, pmoves::PLAYER_SCALE);
        for (i, (a, b)) in ours.iter().zip(&theirs.points).enumerate() {
            assert!(len(sub(*a, b.pos)) < 0.02, "joint {i}: {a:?} vs {:?}", b.pos);
        }
    }

    use super::super::moves::{self, REST};
    use super::*;

    const SOUTH: Frame = Frame { feet: [0.0, 64.0, 0.0], yaw_deg: 0.0, scale: 1.0, drop: 0.0, aim: 0.0, hips: false };

    /// Every move reaches the far end of the range it is chosen from: its arc, plus the ground
    /// its lunge covers (a push of v blocks a tick slides about 2.1 v on the ground).
    #[test]
    fn every_move_reaches_its_range() {
        use super::super::moves::MoveId::*;
        for id in [Swipe, SwipeBack, Slam, Grab, Thrust, Flail] {
            let m = moves::get(id);
            let blades: &[f64] = if id == Thrust { &[24.0] } else { &[0.0, 13.0] };
            for &blade in blades {
                let r = Reach::new(blade, m.item_pitch != 0.0 && blade > 0.0);
                let mut reach = 0.0;
                for i in 0..80 {
                    let d = f64::from(i) * 0.05;
                    let bx = [[-0.3, 64.0, d - 0.3], [0.3, 65.8, d + 0.3]];
                    if m.windows.iter().any(|w| first_contact(&sweep(m, w, w.from, w.to, &SOUTH, r), bx, 0.1).is_some()) {
                        reach = d;
                    }
                }
                let total = reach + m.lunge * 2.1;
                assert!(total + 0.05 >= m.range.1, "{id:?} blade {blade}: reaches {total:.2}, chosen up to {}", m.range.1);
            }
        }
    }

    /// How far a move swung at a standing player reaches (feet to feet, before its lunge), with
    /// the arms aimed at the chest as the server aims them, and the first window that hit.
    pub(crate) fn reach_of(m: &moves::Move, blade: f64, scale_: f64) -> f64 {
        let drop = moves::arm_drop(moves::SHOULDER * scale_, moves::CHEST * 1.8, moves::ARM_REACH * scale_) * m.aim;
        let frame = Frame { feet: [0.0, 64.0, 0.0], yaw_deg: 0.0, scale: scale_, drop, aim: 0.0, hips: false };
        let r = Reach::new(blade, m.item_pitch != 0.0 && blade > 0.0);
        let mut reach = 0.0;
        for i in 0..90 {
            let d = f64::from(i) * 0.05;
            let bx = [[-0.3, 64.0, d - 0.3], [0.3, 65.8, d + 0.3]];
            if m.windows.iter().any(|w| first_contact(&sweep(m, w, w.from, w.to, &frame, r), bx, 0.1).is_some()) {
                reach = d;
            }
        }
        reach
    }

    /// Pass 2: each humanoid move, with the weapon it is drawn with and at its mob's size,
    /// reaches the far end of the range it is chosen from, counting its lunge.
    #[test]
    fn every_humanoid_move_reaches_its_range() {
        use super::super::moves::MoveId::*;
        // (move, blade texels, scale): a skeleton's bow, its foot; a wither skeleton's sword at
        // 1.2; a brute's axe.
        let cases = [
            (BowBash, 8.0, 1.0),
            (BowBash, 0.0, 1.0),
            (Kick, 0.0, 1.0),
            (SwordSlash, 13.0, 1.2),
            (SwordCombo, 13.0, 1.2),
            (SwordThrust, 13.0, 1.2),
            (AxeChop, 11.0, 1.0),
            (AxeCombo, 11.0, 1.0),
            (AxeSlam, 11.0, 1.0),
        ];
        for (id, blade, s) in cases {
            let m = moves::get(id);
            let total = reach_of(m, blade, s) + m.lunge * 2.1;
            assert!(total + 0.05 >= m.range.1, "{id:?} blade {blade}: reaches {total:.2}, chosen up to {}", m.range.1);
        }
    }

    /// Pass 2b: the families that borrow a moveset reach the ranges `choose` scales for their
    /// size (a piglin's gold sword at 1.0, a vindicator's axe and a pillager's crossbow at 15/16).
    #[test]
    fn borrowed_movesets_reach_their_scaled_ranges() {
        use super::super::moves::{Family, MoveId::*};
        let cases = [
            (Family::Piglin, SwordSlash, 13.0, 1.0),
            (Family::Piglin, SwordCombo, 13.0, 1.0),
            (Family::Piglin, SwordThrust, 13.0, 1.0),
            (Family::ZombifiedPiglin, SwordThrust, 13.0, 1.0),
            (Family::Vindicator, AxeChop, 11.0, 0.9375),
            (Family::Vindicator, AxeCombo, 11.0, 0.9375),
            (Family::Pillager, CrossbowShove, 8.0, 0.9375),
        ];
        for (f, id, blade, s) in cases {
            let m = moves::get(id);
            let total = reach_of(m, blade, s) + m.lunge * 2.1;
            let wanted = m.range.1 * f.reach_scale();
            assert!(total + 0.05 >= wanted, "{f:?} {id:?}: reaches {total:.2}, chosen up to {wanted:.2}");
        }
    }

    /// Every window of a combo can land on a player standing at the near end of its range.
    #[test]
    fn every_combo_hit_lands_up_close() {
        use super::super::moves::MoveId::*;
        for (id, blade, s) in [(SwordCombo, 13.0, 1.2), (AxeChop, 11.0, 1.0), (AxeCombo, 11.0, 1.0)] {
            let m = moves::get(id);
            let drop = moves::arm_drop(moves::SHOULDER * s, moves::CHEST * 1.8, moves::ARM_REACH * s) * m.aim;
            let frame = Frame { feet: [0.0, 64.0, 0.0], yaw_deg: 0.0, scale: s, drop, aim: 0.0, hips: false };
            let r = Reach::new(blade, false);
            let bx = [[-0.3, 64.0, 0.7], [0.3, 65.8, 1.3]];
            for (i, w) in m.windows.iter().enumerate() {
                assert!(first_contact(&sweep(m, w, w.from, w.to, &frame, r), bx, 0.1).is_some(), "{id:?} window {i}");
            }
        }
    }

    /// A lunge now stops touching its target, so a grab must close its arms on a player from
    /// touching distance (0.6) out to its arms' own reach (1.0); the lunge brings it there.
    #[test]
    fn the_grab_closes_on_a_player_it_lunged_up_to() {
        let m = &moves::GRAB;
        for s in [1.0, 1.0625] {
            let drop = moves::arm_drop(moves::SHOULDER * s, moves::CHEST * 1.8, moves::ARM_REACH * s) * m.aim;
            let frame = Frame { feet: [0.0, 64.0, 0.0], yaw_deg: 0.0, scale: s, drop, aim: 0.0, hips: false };
            for i in 0..=4 {
                let d = 0.6 + f64::from(i) * 0.1;
                let bx = [[-0.3, 64.0, d - 0.3], [0.3, 65.8, d + 0.3]];
                let hit = m.windows.iter().any(|w| first_contact(&sweep(m, w, w.from, w.to, &frame, Reach::new(0.0, false)), bx, 0.1).is_some());
                assert!(hit, "scale {s}: misses a player {d:.1} blocks away");
            }
        }
    }

    #[test]
    fn the_brute_slam_comes_down_in_front() {
        let m = &moves::AXE_SLAM;
        let r = Reach::new(11.0, false);
        let drop = moves::arm_drop(moves::SHOULDER, moves::CHEST * 1.8, moves::ARM_REACH) * m.aim;
        let frame = Frame { drop, ..SOUTH };
        let top = limb(&frame, &m.aimed_at(28.0, drop), true, r);
        let low = limb(&frame, &m.aimed_at(32.0, drop), true, r);
        assert!(top.tip[1] > 65.9 && top.hand[1] > 65.8, "overhead: {:?}", top);
        assert!(low.hand[1] < top.hand[1] - 0.8 && low.tip[2] > 0.6, "down in front: {:?}", low);
        let behind = [[-0.3, 64.0, -1.6], [0.3, 65.8, -1.0]];
        assert!(first_contact(&sweep(m, &m.windows[0], 28.0, 32.0, &frame, r), behind, 0.1).is_none());
    }

    #[test]
    fn the_kick_drives_the_foot_forward() {
        let m = &moves::KICK;
        let chambered = foot(&SOUTH, &m.pose_at(11.0), true);
        let out = foot(&SOUTH, &m.pose_at(14.0), true);
        assert!(out.tip[2] > chambered.tip[2] + 0.3, "{:?} -> {:?}", chambered.tip, out.tip);
        assert!(out.tip[1] > 64.6, "a push kick, not a sweep at the shins: {:?}", out.tip);
    }

    #[test]
    fn rest_arms_reach_forward_at_shoulder_height() {
        let r = limb(&SOUTH, &REST, true, Reach::BARE);
        // Facing south (+z): the hand is in front, a little to the zombie's right (-x... its
        // left is +x when facing south), at about shoulder height.
        assert!(r.hand[2] > 0.5, "{:?}", r.hand);
        assert!(r.hand[0] < 0.0, "{:?}", r.hand);
        assert!((r.hand[1] - 65.375).abs() < 0.15, "{:?}", r.hand);
    }

    #[test]
    fn the_swipe_crosses_from_right_to_left() {
        let start = limb(&SOUTH, &moves::SWIPE.pose_at(14.0), true, Reach::BARE);
        let end = limb(&SOUTH, &moves::SWIPE.pose_at(18.0), true, Reach::BARE);
        // Its right is -x facing south; it ends on its left (+x).
        assert!(start.tip[0] < -0.3, "{:?}", start.tip);
        assert!(end.tip[0] > 0.2, "{:?}", end.tip);
    }

    #[test]
    fn the_slam_comes_down() {
        let top = limb(&SOUTH, &moves::SLAM.pose_at(22.0), true, Reach::BARE);
        let low = limb(&SOUTH, &moves::SLAM.pose_at(26.0), true, Reach::BARE);
        assert!(top.tip[1] > 66.0, "{:?}", top.tip);
        assert!(low.tip[1] < 65.2, "{:?}", low.tip);
    }

    #[test]
    fn a_body_in_front_is_hit_and_one_behind_is_not() {
        let m = &moves::SWIPE;
        let pieces = sweep(m, &m.windows[0], 13.0, 19.0, &SOUTH, Reach::BARE);
        assert!(!pieces.is_empty());
        let front = [[-0.3, 64.0, 0.5], [0.3, 65.8, 1.1]];
        let behind = [[-0.3, 64.0, -1.6], [0.3, 65.8, -1.0]];
        assert!(first_contact(&pieces, front, 0.1).is_some());
        assert!(first_contact(&pieces, behind, 0.1).is_none());
    }

    #[test]
    fn the_stomp_comes_down_on_a_body_lying_in_front() {
        let m = &moves::STOMP;
        let top = foot(&SOUTH, &m.pose_at(16.0), true);
        let down = foot(&SOUTH, &m.pose_at(20.0), true);
        assert!(top.hand[1] > down.hand[1] + 0.2, "the heel comes down: {:?} -> {:?}", top.hand, down.hand);
        assert!(down.hand[1] < 64.2, "it reaches the ground: {:?}", down.hand);
        // A body lying in front (the lying box, 0.65 tall) is hit out to the stomp's range,
        // counting the lunge; one standing behind is not.
        let mut reach = 0.0;
        for i in 0..60 {
            let d = f64::from(i) * 0.05;
            let lying = [[-0.3, 64.0, d - 0.3], [0.3, 64.65, d + 0.3]];
            if first_contact(&sweep(m, &m.windows[0], 16.0, 20.0, &SOUTH, Reach::BARE), lying, 0.1).is_some() {
                reach = d;
            }
        }
        assert!(reach + m.lunge * 2.1 + 0.05 >= m.range.1, "reaches {reach:.2}");
        let behind = [[-0.3, 64.0, -1.6], [0.3, 64.65, -1.0]];
        assert!(first_contact(&sweep(m, &m.windows[0], 16.0, 20.0, &SOUTH, Reach::BARE), behind, 0.1).is_none());
    }

    #[test]
    fn a_rest_leg_stands_straight() {
        let f = foot(&SOUTH, &REST, true);
        assert!((f.elbow[1] - 64.376).abs() < 0.01, "{:?}", f.elbow);
        assert!(f.hand[1] < 64.1 && f.hand[1] > 63.9, "{:?}", f.hand);
    }

    #[test]
    fn segments_enter_boxes() {
        assert_eq!(segment_box([0.0, 0.0, -2.0], [0.0, 0.0, 2.0], [-1.0; 3], [1.0; 3]), Some(0.25));
        assert_eq!(segment_box([2.0, 0.0, -2.0], [2.0, 0.0, 2.0], [-1.0; 3], [1.0; 3]), None);
    }

    #[test]
    fn the_bend_matches_bodymesh() {
        let p = bend_point([0.0, 10.0, 0.0], ELBOW, -0.8);
        assert!(p[2] < -2.0, "{p:?}");
        assert_eq!(bend_point([0.0, 2.0, 0.0], ELBOW, -0.8), [0.0, 2.0, 0.0]);
    }

    #[test]
    fn blending_fades_in_and_out() {
        assert_eq!(blend_weight(0.0, 30.0), 0.0);
        assert_eq!(blend_weight(15.0, 30.0), 1.0);
        assert_eq!(blend_weight(30.0, 30.0), 0.0);
    }
}

#[cfg(test)]
mod probe {
    use super::super::moves::{self, MoveId};
    use super::*;
    use crate::injury::anatomy::{Frame as Body, Posture};

    /// The first contact of a move swung at a standing player `d` blocks in front, and the region
    /// it lands on.
    fn land(id: MoveId, scale_: f64, d: f64) -> Option<crate::injury::body::Region> {
        let mv = moves::get(id);
        let drop = moves::arm_drop(moves::SHOULDER * scale_, moves::CHEST * 1.8, moves::ARM_REACH * scale_);
        let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: scale_, drop, aim: 0.0, hips: false };
        let bbox = [[-0.3, 0.0, d - 0.3], [0.3, 1.8, d + 0.3]];
        let body = Body::new([0.0, 0.0, d], 180.0, [0.0, 0.0, -1.0], [0.6, 1.8], Posture::Standing).unwrap();
        for w in mv.windows {
            let mut t = w.from.floor();
            while t <= w.to + 1.0 {
                let pieces = sweep(mv, w, (t - 1.0).max(0.0), t, &frame, Reach::new(0.0, false));
                if let Some((p, dir)) = first_contact(&pieces, bbox, 0.1) {
                    let d2 = norm(dir);
                    return body.raycast(sub(p, scale(d2, 1.2)), add(p, scale(d2, 1.2)), 0);
                }
                t += 1.0;
            }
        }
        None
    }

    #[test]
    fn zombie_swipes_and_thrusts_land_on_the_chest_not_the_head() {
        use crate::injury::body::Region;
        for scale_ in [1.0, 1.0625] {
            for id in [MoveId::Swipe, MoveId::SwipeBack, MoveId::Thrust] {
                assert_eq!(land(id, scale_, 0.7), Some(Region::Torso), "{id:?} at scale {scale_}");
            }
        }
    }

    /// Where pass 2's blows land on a standing player `d` blocks in front, per window: the
    /// region (None for a miss).
    pub(crate) fn land_window(id: MoveId, wi: usize, blade: f64, scale_: f64, d: f64) -> Option<crate::injury::body::Region> {
        let mv = moves::get(id);
        let w = &mv.windows[wi];
        let drop = moves::arm_drop(moves::SHOULDER * scale_, moves::CHEST * 1.8, moves::ARM_REACH * scale_) * mv.aim;
        let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: scale_, drop, aim: 0.0, hips: false };
        let r = Reach::new(blade, mv.item_pitch != 0.0 && blade > 0.0);
        let bbox = [[-0.3, 0.0, d - 0.3], [0.3, 1.8, d + 0.3]];
        let body = Body::new([0.0, 0.0, d], 180.0, [0.0, 0.0, -1.0], [0.6, 1.8], Posture::Standing).unwrap();
        let mut t = w.from.floor();
        while t <= w.to + 1.0 {
            let pieces = sweep(mv, w, (t - 1.0).max(0.0), t, &frame, r);
            if let Some((p, dir)) = first_contact(&pieces, bbox, 0.1) {
                let d2 = norm(dir);
                return body.raycast(sub(p, scale(d2, 1.2)), add(p, scale(d2, 1.2)), 0);
            }
            t += 1.0;
        }
        None
    }

    #[test]
    #[ignore]
    fn where_humanoid_blows_land() {
        use MoveId::*;
        for (id, blade, s) in [(BowBash, 8.0, 1.0), (Kick, 0.0, 1.0), (SwordSlash, 13.0, 1.2), (SwordCombo, 13.0, 1.2), (SwordThrust, 13.0, 1.2), (AxeChop, 11.0, 1.0), (AxeCombo, 11.0, 1.0), (AxeSlam, 11.0, 1.0)] {
            let m = moves::get(id);
            let drop = moves::arm_drop(moves::SHOULDER * s, moves::CHEST * 1.8, moves::ARM_REACH * s) * m.aim;
            let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: s, drop, aim: 0.0, hips: false };
            let r = Reach::new(blade, m.item_pitch != 0.0 && blade > 0.0);
            for wi in 0..m.windows.len() {
                let w = &m.windows[wi];
                let mut line = format!("{id:?} w{wi} drop {drop:.2} tips:");
                for i in 0..6 {
                    let t = w.from + (w.to - w.from) * i as f32 / 5.0;
                    let l = striker(&frame, &m.aimed_at(t, drop), w.side, true, r);
                    line += &format!(" [{:.2} {:.2} {:.2}]", l.tip[0], l.tip[1], l.tip[2]);
                }
                println!("{line}");
                let mut regions = String::new();
                for d in [0.5, 0.8, 1.1, 1.4, 1.7, 2.0] {
                    regions += &format!(" d{d}:{:?}", land_window(id, wi, blade, s, d));
                }
                println!("   {regions}");
            }
        }
    }

    #[test]
    #[ignore]
    fn where_zombie_blows_land() {
        for scale_ in [1.0, 1.0625] {
            for id in [MoveId::Swipe, MoveId::SwipeBack, MoveId::Slam, MoveId::Thrust, MoveId::Flail] {
                let mv = moves::get(id);
                for d in [0.7, 0.9, 1.1, 1.3, 1.5, 1.7] {
                    let drop = moves::arm_drop(moves::SHOULDER * scale_, moves::CHEST * 1.8, moves::ARM_REACH * scale_);
                    let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: scale_, drop, aim: 0.0, hips: false };
                    let feet = [0.0, 0.0, d];
                    let bbox = [[-0.3, 0.0, d - 0.3], [0.3, 1.8, d + 0.3]];
                    let body = Body::new(feet, 180.0, [0.0, 0.0, -1.0], [0.6, 1.8], Posture::Standing).unwrap();
                    let mut out = None;
                    'w: for w in mv.windows {
                        let mut t = w.from.floor();
                        while t <= w.to + 1.0 {
                            let pieces = sweep(mv, w, (t - 1.0).max(0.0), t, &frame, Reach::new(0.0, false));
                            if let Some((p, dir)) = first_contact(&pieces, bbox, 0.1) {
                                let d2 = norm(dir);
                                let r = body.raycast(sub(p, scale(d2, 1.2)), add(p, scale(d2, 1.2)), 0);
                                out = Some((p, dir, r));
                                break 'w;
                            }
                            t += 1.0;
                        }
                    }
                    match out {
                        Some((p, dir, r)) => println!("s{scale_} {id:?} d{d}: y {:.2} dir [{:.2} {:.2} {:.2}] -> {r:?}", p[1], dir[0], dir[1], dir[2]),
                        None => println!("s{scale_} {id:?} d{d}: miss"),
                    }
                }
            }
        }
    }
}
