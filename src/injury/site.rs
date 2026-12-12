//! Where a wound sits on a body part, shared by the server (which places marks) and every client
//! (which draws them): the six faces of a part's box, a site on a face, each region's segment box,
//! and the seeded noise that shapes wounds, wrecks and stains the same on every client
//! (`InjurySite`, `InjuryWoundMesh.noise`, `RegrowthShapes.hash01`; JAVA_VISUALS_SPEC 1.3-1.4).
//!
//! Space: a vanilla model part's own, in model pixels: +y runs down the limb from its pivot, the
//! front is -z, +x is the model's own left.

use super::body::Region;

pub type Aabb = ([f32; 3], [f32; 3]);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Face {
    #[default]
    Front = 0,
    Back = 1,
    NegX = 2,
    PosX = 3,
    Top = 4,
    Bottom = 5,
}

pub const FACES: [Face; 6] = [Face::Front, Face::Back, Face::NegX, Face::PosX, Face::Top, Face::Bottom];

impl Face {
    pub fn from_u8(v: u8) -> Face {
        FACES[usize::from(v.min(5))]
    }
    /// The face a polygon with this outward normal lies on.
    pub fn from_normal(n: [f32; 3]) -> Face {
        let a = [n[0].abs(), n[1].abs(), n[2].abs()];
        if a[2] >= a[0] && a[2] >= a[1] {
            if n[2] < 0.0 { Face::Front } else { Face::Back }
        } else if a[0] >= a[1] {
            if n[0] < 0.0 { Face::NegX } else { Face::PosX }
        } else if n[1] < 0.0 {
            Face::Top
        } else {
            Face::Bottom
        }
    }
    /// Turn this face onto the front (-z) plane: x and y lie across it, z runs inward from it.
    pub fn plane(self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = p;
        match self {
            Face::Front => [x, y, z],
            Face::Back => [-x, y, -z],
            Face::NegX => [-z, y, x],
            Face::PosX => [z, y, -x],
            Face::Top => [x, -z, y],
            Face::Bottom => [x, z, -y],
        }
    }
    /// The inverse of `plane`.
    pub fn model(self, p: [f32; 3]) -> [f32; 3] {
        match self {
            Face::Front => p,
            Face::Back => Face::Back.plane(p),
            Face::NegX => Face::PosX.plane(p),
            Face::PosX => Face::NegX.plane(p),
            Face::Top => Face::Bottom.plane(p),
            Face::Bottom => Face::Top.plane(p),
        }
    }
    /// A direction (no translation) from plane space back to the model.
    pub fn model_dir(self, d: [f32; 3]) -> [f32; 3] {
        self.model(d)
    }
    pub fn plane_box(self, b: Aabb) -> Aabb {
        let a = self.plane(b.0);
        let c = self.plane(b.1);
        ([a[0].min(c[0]), a[1].min(c[1]), a[2].min(c[2])], [a[0].max(c[0]), a[1].max(c[1]), a[2].max(c[2])])
    }
    /// Whether this face runs along a limb (its plane y is the part's y).
    pub fn is_side(self) -> bool {
        matches!(self, Face::Front | Face::Back | Face::NegX | Face::PosX)
    }
}

/// A point on a part: its face and where on it, 0..255 across and down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Site {
    pub face: Face,
    pub u: u8,
    pub v: u8,
}

impl Site {
    /// The face nearest `p` (ties to the earlier face) and `p` mapped onto it (`InjurySite.at`).
    pub fn at(b: Aabb, p: [f32; 3]) -> Site {
        let d = [p[2] - b.0[2], b.1[2] - p[2], p[0] - b.0[0], b.1[0] - p[0], p[1] - b.0[1], b.1[1] - p[1]];
        let mut best = 0;
        for k in 1..6 {
            if d[k].abs() < d[best].abs() {
                best = k;
            }
        }
        let face = FACES[best];
        let pb = face.plane_box(b);
        let pp = face.plane(p);
        let along = |v: f32, lo: f32, hi: f32| -> u8 {
            let t = if hi - lo > 1e-6 { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.5 };
            (255.0 * t).round() as u8
        };
        Site { face, u: along(pp[0], pb.0[0], pb.1[0]), v: along(pp[1], pb.0[1], pb.1[1]) }
    }
    /// A seeded spot in the face's middle (`InjurySite.exposed`).
    pub fn exposed(face: Face, seed: i32) -> Site {
        Site {
            face,
            u: (72 + seed.rem_euclid(112)) as u8,
            v: (72 + (((seed as u32) >> 8) as i32).rem_euclid(112)) as u8,
        }
    }
}

/// A mark's seed from its hit's seed and region (`InjuryTrauma.java:60`).
pub fn mark_seed(hit_seed: i32, r: Region) -> i32 {
    hit_seed.wrapping_mul(31).wrapping_add((r.idx() as i32).wrapping_mul(7349)) & 0x7fff_ffff
}

/// Where a mark goes with no contact point (falls, fire, blasts): burns low on a shin, blasts and
/// burns on a seeded side, the rest on the front (`InjuryTrauma.java:57-72`).
pub fn fallback_site(kind: super::body::MarkKind, r: Region, seed: i32) -> Site {
    use super::body::MarkKind;
    if kind == MarkKind::Burn && matches!(r, Region::LeftShin | Region::RightShin) {
        return Site { face: Face::Front, u: (82 + seed % 92) as u8, v: (208 + seed % 30) as u8 };
    }
    let face = if matches!(kind, MarkKind::Blast | MarkKind::Burn) { FACES[(seed % 4) as usize] } else { Face::Front };
    Site::exposed(face, seed)
}

/// Whether a region is an upper or lower half of an arm or leg, and the y of its joint.
pub fn joint_y(r: Region) -> Option<f32> {
    match r {
        Region::LeftUpperArm | Region::LeftForearm | Region::RightUpperArm | Region::RightForearm => Some(4.0),
        Region::LeftThigh | Region::LeftShin | Region::RightThigh | Region::RightShin => Some(6.0),
        _ => None,
    }
}

pub fn is_lower(r: Region) -> bool {
    matches!(r, Region::LeftForearm | Region::RightForearm | Region::LeftShin | Region::RightShin)
}

/// The whole box of the vanilla part a region belongs to.
pub fn part_box(r: Region, slim: bool) -> Aabb {
    let w = if slim { 3.0 } else { 4.0 };
    match r {
        Region::Head => ([-4.0, -8.0, -4.0], [4.0, 0.0, 4.0]),
        Region::Torso => ([-4.0, 0.0, -2.0], [4.0, 12.0, 2.0]),
        Region::RightUpperArm | Region::RightForearm => ([1.0 - w, -2.0, -2.0], [1.0, 10.0, 2.0]),
        Region::LeftUpperArm | Region::LeftForearm => ([-1.0, -2.0, -2.0], [w - 1.0, 10.0, 2.0]),
        _ => ([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0]),
    }
}

/// A region's own segment of its part's box: arms and legs cut at the elbow or knee.
pub fn segment_box(r: Region, slim: bool) -> Aabb {
    let (mut lo, mut hi) = part_box(r, slim);
    if let Some(j) = joint_y(r) {
        if is_lower(r) {
            lo[1] = j;
        } else {
            hi[1] = j;
        }
    }
    (lo, hi)
}

/// Seeded noise 0..1 (`InjuryWoundMesh.noise`, Java int arithmetic).
pub fn noise(seed: i32, salt: i32) -> f32 {
    let mut n = seed ^ salt.wrapping_mul(0x045d_9f3b);
    n ^= ((n as u32) >> 16) as i32;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= ((n as u32) >> 15) as i32;
    (n & 0x7fff_ffff) as f32 / 2_147_483_647.0
}

/// Seeded noise 0..1 over a seed, a face and a cell (`RegrowthShapes.hash01`).
pub fn hash01(seed: i32, face: i32, i: i32, j: i32) -> f32 {
    let mut n = seed ^ face.wrapping_mul(0x045d_9f3b) ^ i.wrapping_mul(0x119d_e1f3) ^ j.wrapping_mul(0x27d4_eb2d);
    n ^= ((n as u32) >> 16) as i32;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= ((n as u32) >> 15) as i32;
    n = n.wrapping_mul(0x846c_a68b_u32 as i32);
    n ^= ((n as u32) >> 16) as i32;
    (n & 0x7fff_ffff) as f32 / 2_147_483_647.0
}

/// A small seeded random stream (splitmix64), the same on every client for the same seed.
#[derive(Clone, Debug)]
pub struct Seeded(u64);

impl Seeded {
    pub fn new(seed: i64) -> Seeded {
        Seeded(seed as u64)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// 0..1.
    pub fn f(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// 0..n.
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 { 0 } else { (self.next_u64() % u64::from(n)) as u32 }
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
    /// Roughly normal, mean 0, deviation 1.
    pub fn gauss(&mut self) -> f32 {
        (self.f() + self.f() + self.f() + self.f() - 2.0) * 1.732
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_round_trip() {
        let p = [1.25, -3.5, 0.75];
        for f in FACES {
            let q = f.model(f.plane(p));
            assert!((q[0] - p[0]).abs() < 1e-6 && (q[1] - p[1]).abs() < 1e-6 && (q[2] - p[2]).abs() < 1e-6, "{f:?}");
        }
    }

    #[test]
    fn site_picks_the_nearest_face() {
        let b = segment_box(Region::LeftThigh, false);
        let s = Site::at(b, [0.0, 3.0, -1.9]);
        assert_eq!(s.face, Face::Front);
        assert_eq!(s.v, 128);
        let s = Site::at(b, [1.95, 1.0, 0.0]);
        assert_eq!(s.face, Face::PosX);
    }

    #[test]
    fn noise_is_java_int_maths() {
        // Two salts differ, and the same inputs give the same value.
        assert_eq!(noise(12345, 6), noise(12345, 6));
        assert_ne!(noise(12345, 6), noise(12345, 7));
        let v = hash01(-77, 3, 2, 9);
        assert!((0.0..=1.0).contains(&v));
    }
}
