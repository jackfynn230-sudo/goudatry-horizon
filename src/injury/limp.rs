//! Broken limbs hanging limp (`LimpLimbMotion`, JAVA_VISUALS_SPEC 5.2): each client runs its own
//! small spring pendulum per broken limb from how the player moves, so the limb swings with steps,
//! starts and turns. How loose a limb is comes from the synced body (broken, integrity, splint).

use super::body::{Body, Region};
use std::f32::consts::PI;

/// Which limb, in the order arrays below use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limb {
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

pub const LIMBS: [Limb; 4] = [Limb::RightArm, Limb::LeftArm, Limb::RightLeg, Limb::LeftLeg];

impl Limb {
    pub fn regions(self) -> (Region, Region) {
        match self {
            Limb::RightArm => (Region::RightUpperArm, Region::RightForearm),
            Limb::LeftArm => (Region::LeftUpperArm, Region::LeftForearm),
            Limb::RightLeg => (Region::RightThigh, Region::RightShin),
            Limb::LeftLeg => (Region::LeftThigh, Region::LeftShin),
        }
    }
    pub fn leg(self) -> bool {
        matches!(self, Limb::RightLeg | Limb::LeftLeg)
    }
    pub fn right(self) -> bool {
        matches!(self, Limb::RightArm | Limb::RightLeg)
    }
}

/// How firm a part is, 0 limp .. 1 sound (`LimbFunction.support`): a broken part firms up as it
/// mends back to 60%, and a splint holds it at least at 40%.
pub fn support(body: &Body, r: Region) -> f32 {
    if body.missing(r) {
        return 0.0;
    }
    if !body.is_broken(r) {
        return 1.0;
    }
    let splint = if body.r(r).wound.splinted { 0.40 } else { 0.0 };
    // Quantized as the Java sends it, so every client agrees.
    let s = (body.integrity(r) / 0.60).max(splint).clamp(0.0, 1.0);
    (s * 15.0).round() / 15.0
}

/// How mended a wrecked part must be before its torn flesh and splinters stop showing.
pub const WRECK_CLEARS: f32 = 0.25;

/// A destroyed limb: broken, under 25% and not splinted. The Java showed it only under 2%
/// (`WreckedLimbLayer`), but natural healing lifts a part past that within a second, so the gore
/// flashed and vanished (Jack's play-test, Dec 12). It now stays while the limb is badly broken,
/// and hangs limp at the same time.
pub fn wrecked(body: &Body, r: Region) -> bool {
    !body.missing(r) && body.is_broken(r) && !body.r(r).wound.splinted && body.integrity(r) < WRECK_CLEARS
}

#[derive(Clone, Copy, Default, Debug)]
struct Spring {
    a: f32,
    v: f32,
}

impl Spring {
    fn step(&mut self, target: f32, lo: f32, hi: f32, k: f32, damping: f32) {
        self.v = (self.v + (target.clamp(lo, hi) - self.a) * k) * damping;
        let next = self.a + self.v;
        if next < lo || next > hi {
            self.v = 0.0;
        }
        self.a = next.clamp(lo, hi);
    }
}

#[derive(Clone, Copy, Debug)]
struct Side {
    s_upper: f32,
    s_lower: f32,
    pitch: Spring,
    roll: Spring,
    bend: Spring,
}

impl Default for Side {
    fn default() -> Side {
        Side { s_upper: 1.0, s_lower: 1.0, pitch: Spring::default(), roll: Spring { a: 0.10, v: 0.0 }, bend: Spring::default() }
    }
}

/// What a limb's pose becomes this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hang {
    /// 0 sound .. 1 hanging limp from the shoulder or hip.
    pub upper_loose: f32,
    /// 0 sound .. 1 swinging limp from the elbow or knee.
    pub lower_loose: f32,
    pub pitch: f32,
    pub roll: f32,
    pub bend: f32,
    pub lower_splinted: bool,
}

impl Hang {
    pub fn active(&self) -> bool {
        self.upper_loose >= 0.002 || self.lower_loose >= 0.002
    }
    /// The elbow or knee angle (radians) given the shoulder's animated pitch `x_rot`.
    pub fn bend_angle(&self, leg: bool, x_rot: f32) -> f32 {
        if self.lower_loose < 0.002 {
            return 0.0;
        }
        let upper = x_rot + (self.pitch - x_rot) * self.upper_loose;
        let desired = if self.lower_splinted { if leg { 0.10 } else { -0.14 } } else { self.bend - upper };
        let (lo, hi) = if leg { (-0.18, 1.12) } else { (-1.05, 0.28) };
        let a = desired.clamp(lo, hi) * self.lower_loose;
        if a.abs() < 0.002 { 0.0 } else { a }
    }
}

/// One player's pendulums.
#[derive(Clone, Debug, Default)]
pub struct Sim {
    sides: [Side; 4],
    last_pos: Option<[f64; 3]>,
    last_yaw: f32,
    velocity: [f64; 3],
    stride: f32,
    prev: [Hang; 4],
    now: [Hang; 4],
    pub epoch: u64,
}

fn wrap_deg(d: f32) -> f32 {
    let mut d = d % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

impl Sim {
    /// Whether any limb is loose (the sim can be dropped otherwise).
    pub fn needed(body: &Body) -> bool {
        LIMBS.iter().any(|l| {
            let (u, lo) = l.regions();
            support(body, u) < 0.995 || support(body, lo) < 0.995
        })
    }

    /// One client tick.
    pub fn tick(&mut self, body: &Body, pos: [f64; 3], yaw_deg: f32) {
        let travel = self.last_pos.map(|p| [pos[0] - p[0], pos[1] - p[1], pos[2] - p[2]]);
        let mut velocity = travel.unwrap_or([0.0; 3]);
        if velocity.iter().map(|v| v * v).sum::<f64>() > 9.0 || !yaw_deg.is_finite() {
            velocity = [0.0; 3];
        }
        let accel = [velocity[0] - self.velocity[0], velocity[1] - self.velocity[1], velocity[2] - self.velocity[2]];
        let turn = (wrap_deg(yaw_deg - self.last_yaw) / 30.0).clamp(-1.0, 1.0);
        self.velocity = velocity;
        self.last_pos = Some(pos);
        self.last_yaw = yaw_deg;
        let (s, c) = yaw_deg.to_radians().sin_cos();
        let forward = [f64::from(-s), 0.0, f64::from(c)];
        // forward x up.
        let side = [-forward[2], 0.0, forward[0]];
        let along = |a: [f64; 3], b: [f64; 3]| (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) as f32;
        let forward_pull = (along(accel, forward) * 2.2).clamp(-1.0, 1.0);
        let side_pull = (along(accel, side) * 2.2).clamp(-1.0, 1.0);
        let rise = (accel[1] as f32).clamp(-0.4, 0.4);
        let speed = ((velocity[0] * velocity[0] + velocity[2] * velocity[2]).sqrt() as f32).min(0.8);
        self.stride = (self.stride + 2.5 * speed) % (2.0 * PI);
        self.prev = self.now;
        for (k, limb) in LIMBS.into_iter().enumerate() {
            let (ur, lr) = limb.regions();
            let st = &mut self.sides[k];
            st.s_upper += (support(body, ur) - st.s_upper) * 0.32;
            st.s_lower += (support(body, lr) - st.s_lower) * 0.32;
            let sign = if limb.right() { 1.0 } else { -1.0 };
            let sway = (self.stride + if limb.right() { PI } else { 0.0 }).sin() * speed;
            let splint_up = body.r(ur).wound.splinted;
            let splint_low = body.r(lr).wound.splinted;
            let up_drive = if splint_up { 0.12 } else { 1.0 };
            let low_drive = if splint_low { 0.08 } else { 1.0 };
            st.pitch.step(up_drive * (0.50 * forward_pull + 0.28 * sway + 0.30 * rise), -0.45, 0.45, 0.21, 0.73);
            let roll_max = if limb.leg() { 0.19 } else { 0.29 };
            st.roll.step(0.10 + up_drive * (0.14 * sign * side_pull + 0.11 * sign * turn), 0.025, roll_max, 0.24, 0.70);
            let (rest, lo, hi) = if limb.leg() { (0.20, -0.16, 1.0) } else { (-0.18, -0.90, 0.26) };
            st.bend.step(rest + low_drive * (0.68 * forward_pull - 0.46 * sway + 0.12 * turn * sign), lo, hi, 0.15, 0.76);
            let upper_loose = (1.0 - st.s_upper).clamp(0.0, 1.0);
            let lower = if splint_low { st.s_lower } else { st.s_upper.min(st.s_lower) };
            self.now[k] = Hang {
                upper_loose: if body.missing(ur) { 0.0 } else { upper_loose },
                lower_loose: if body.missing(lr) { 0.0 } else { (1.0 - lower).clamp(0.0, 1.0) },
                pitch: st.pitch.a,
                roll: st.roll.a * sign,
                bend: st.bend.a,
                lower_splinted: splint_low,
            };
        }
    }

    /// The pose for a frame, between the last two ticks.
    pub fn sample(&self, limb: Limb, partial: f32) -> Hang {
        let k = LIMBS.iter().position(|&l| l == limb).unwrap_or(0);
        let (a, b) = (self.prev[k], self.now[k]);
        let l = |x: f32, y: f32| x + (y - x) * partial;
        Hang {
            upper_loose: l(a.upper_loose, b.upper_loose),
            lower_loose: l(a.lower_loose, b.lower_loose),
            pitch: l(a.pitch, b.pitch),
            roll: l(a.roll, b.roll),
            bend: l(a.bend, b.bend),
            lower_splinted: b.lower_splinted,
        }
    }
}

// ---- rotations -------------------------------------------------------------------------------

type Quat = [f32; 4];

/// `Quaternionf.rotationZYX(z, y, x)`: x first, then y, then z.
pub fn rot_zyx(z: f32, y: f32, x: f32) -> Quat {
    let (sx, cx) = (x * 0.5).sin_cos();
    let (sy, cy) = (y * 0.5).sin_cos();
    let (sz, cz) = (z * 0.5).sin_cos();
    let cycz = cy * cz;
    let sysz = sy * sz;
    let sycz = sy * cz;
    let cysz = cy * sz;
    [sx * cycz - cx * sysz, cx * sycz + sx * cysz, cx * cysz - sx * sycz, cx * cycz + sx * sysz]
}

pub fn slerp(a: Quat, mut b: Quat, t: f32) -> Quat {
    let mut d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if d < 0.0 {
        b = b.map(|v| -v);
        d = -d;
    }
    let (wa, wb) = if d > 0.9995 {
        (1.0 - t, t)
    } else {
        let th = d.clamp(-1.0, 1.0).acos();
        let s = th.sin();
        (((1.0 - t) * th).sin() / s, (t * th).sin() / s)
    };
    let q = [0, 1, 2, 3].map(|k| a[k] * wa + b[k] * wb);
    let n = (q.iter().map(|v| v * v).sum::<f32>()).sqrt().max(1e-9);
    q.map(|v| v / n)
}

/// Back to ZYX angles (x, y, z), as a model part's pose holds them.
pub fn to_zyx(q: Quat) -> (f32, f32, f32) {
    let [x, y, z, w] = q;
    // Rotation matrix entries for R = Rz Ry Rx.
    let m20 = 2.0 * (x * z - w * y);
    let m21 = 2.0 * (y * z + w * x);
    let m22 = 1.0 - 2.0 * (x * x + y * y);
    let m10 = 2.0 * (x * y + w * z);
    let m00 = 1.0 - 2.0 * (y * y + z * z);
    let ry = (-m20).clamp(-1.0, 1.0).asin();
    (m21.atan2(m22), ry, m10.atan2(m00))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zyx_round_trips() {
        for (x, y, z) in [(0.3, -0.2, 0.1), (-1.2, 0.4, -0.7), (0.0, 0.0, 0.0)] {
            let (a, b, c) = to_zyx(rot_zyx(z, y, x));
            assert!((a - x).abs() < 1e-4 && (b - y).abs() < 1e-4 && (c - z).abs() < 1e-4, "{x} {y} {z} -> {a} {b} {c}");
        }
    }

    #[test]
    fn a_broken_arm_hangs_and_firms_up_as_it_mends() {
        let mut body = Body::fresh(1);
        let mut tissue = [0.0f32; 10];
        tissue[Region::LeftUpperArm.idx()] = 100.0;
        body.injure(&tissue, 20.0, super::super::body::Impact::Blunt, None, None, 0.0, Default::default());
        assert!(body.is_broken(Region::LeftUpperArm));
        assert_eq!(support(&body, Region::LeftUpperArm), 0.0);
        assert!(wrecked(&body, Region::LeftUpperArm));
        let mut sim = Sim::default();
        for t in 0..40 {
            sim.tick(&body, [f64::from(t) * 0.2, 64.0, 0.0], 0.0);
        }
        let h = sim.sample(Limb::LeftArm, 1.0);
        assert!(h.upper_loose > 0.9, "{h:?}");
        assert!(h.roll < 0.0, "the left arm splays out to its own side: {h:?}");
    }
}
