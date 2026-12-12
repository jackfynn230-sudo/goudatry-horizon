//! Hit volumes for a body lying as a ragdoll (`docs/PHASE3.md`: a hit on a downed body lands on
//! the limb it touches). Each region is a capsule along its bones, from the server's own copy of
//! the ragdoll (`ragdoll::server::lying_joints`); a hit's point maps onto the region's segment
//! box in the part's own frame (x its left, y down, z back) as a wound site.

use super::body::Region;
use super::site::{self, Site};
use crate::math::*;
use crate::ragdoll::rig::*;

/// One region's bone: from joint `a` to joint `b`, how far down its part `a` sits (texels),
/// and its thickness (blocks at size 1).
struct Bone {
    region: Region,
    a: usize,
    b: usize,
    from: f64,
    radius: f64,
}

const BONES: [Bone; 10] = [
    Bone { region: Region::Head, a: HEAD, b: HEAD, from: 0.0, radius: 0.27 },
    Bone { region: Region::Torso, a: NECK, b: PELVIS, from: 0.0, radius: 0.21 },
    Bone { region: Region::LeftUpperArm, a: L_SHOULDER, b: L_ELBOW, from: 0.0, radius: 0.13 },
    Bone { region: Region::LeftForearm, a: L_ELBOW, b: L_HAND, from: 4.0, radius: 0.13 },
    Bone { region: Region::RightUpperArm, a: R_SHOULDER, b: R_ELBOW, from: 0.0, radius: 0.13 },
    Bone { region: Region::RightForearm, a: R_ELBOW, b: R_HAND, from: 4.0, radius: 0.13 },
    Bone { region: Region::LeftThigh, a: L_HIP, b: L_KNEE, from: 0.0, radius: 0.13 },
    Bone { region: Region::LeftShin, a: L_KNEE, b: L_FOOT, from: 6.0, radius: 0.13 },
    Bone { region: Region::RightThigh, a: R_HIP, b: R_KNEE, from: 0.0, radius: 0.13 },
    Bone { region: Region::RightShin, a: R_KNEE, b: R_FOOT, from: 6.0, radius: 0.13 },
];

/// A body lying down: its joints (the rig's order) and size (1 is the vanilla model's height).
pub struct Lying<'a> {
    pub joints: &'a [V3],
    pub size: f64,
}

fn closest_on(a: V3, b: V3, p: V3) -> V3 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    if l2 < 1e-12 {
        return a;
    }
    add(a, scale(ab, (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)))
}

impl Lying<'_> {
    fn ok(&self) -> bool {
        self.joints.len() >= JOINTS
    }

    fn live(&self, missing: u16) -> impl Iterator<Item = &'static Bone> + '_ {
        BONES.iter().filter(move |b| missing & (1 << b.region.idx()) == 0)
    }

    /// How deep `p` is in a bone: under 1 inside it.
    fn depth(&self, bone: &Bone, p: V3) -> f64 {
        let c = closest_on(self.joints[bone.a], self.joints[bone.b], p);
        len(sub(p, c)) / (bone.radius * self.size)
    }

    /// The region the segment `a`..`b` first enters, and where on it, as a wound site.
    pub fn raycast_site(&self, a: V3, b: V3, missing: u16) -> Option<(Region, Site)> {
        if !self.ok() {
            return None;
        }
        let d = sub(b, a);
        let steps = ((len(d) / 0.02).ceil() as usize).clamp(1, 1000);
        for i in 0..=steps {
            let p = add(a, scale(d, i as f64 / steps as f64));
            let best = self.live(missing).map(|bone| (self.depth(bone, p), bone)).filter(|(k, _)| *k <= 1.0).min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((_, bone)) = best {
                return Some((bone.region, self.site(bone, p)));
            }
        }
        None
    }

    /// The point of the body nearest `from` (aim for a blow with no contact of its own).
    pub fn nearest(&self, from: V3, missing: u16) -> Option<V3> {
        if !self.ok() {
            return None;
        }
        self.live(missing)
            .map(|bone| closest_on(self.joints[bone.a], self.joints[bone.b], from))
            .min_by(|x, y| len(sub(*x, from)).total_cmp(&len(sub(*y, from))))
    }

    /// A blow from `from` with no contact of its own: through the nearest part of the body.
    pub fn toward(&self, from: V3, missing: u16) -> Option<(Region, Site)> {
        let aim = self.nearest(from, missing)?;
        let dir = sub(aim, from);
        let reach = len(dir);
        if reach < 1e-6 {
            return self.raycast_site(from, add(from, [0.0, -0.5, 0.0]), missing);
        }
        let dir = scale(dir, 1.0 / reach);
        let start = if reach > 1.0 { sub(aim, scale(dir, 1.0)) } else { from };
        self.raycast_site(start, add(aim, scale(dir, 0.5)), missing)
    }

    /// Where `p` lies on the bone's region, in its part's frame.
    fn site(&self, bone: &Bone, p: V3) -> Site {
        let j = self.joints;
        let texel = self.size / 16.0;
        let side = norm_or(add(sub(j[L_SHOULDER], j[R_SHOULDER]), sub(j[L_HIP], j[R_HIP])), [1.0, 0.0, 0.0]);
        // The head hangs up from the neck; every other part down from its top joint.
        let (origin, down, from) = if bone.region == Region::Head {
            (j[NECK], norm_or(sub(j[NECK], j[HEAD]), [0.0, -1.0, 0.0]), 0.0)
        } else {
            (j[bone.a], norm_or(sub(j[bone.b], j[bone.a]), [0.0, -1.0, 0.0]), bone.from)
        };
        let mut left = sub(side, scale(down, dot(side, down)));
        left = norm_or(left, [1.0, 0.0, 0.0]);
        let back = cross(left, down);
        let r = sub(p, origin);
        let (lo, hi) = site::segment_box(bone.region, false);
        let centre = |k: usize| f64::from(lo[k] + hi[k]) / 2.0;
        let local = [
            centre(0) + dot(r, left) / texel,
            from + dot(r, down) / texel,
            centre(2) + dot(r, back) / texel,
        ];
        let at = [0, 1, 2].map(|k| (local[k] as f32).clamp(lo[k], hi[k]));
        Site::at((lo, hi), at)
    }
}

fn norm_or(v: V3, fallback: V3) -> V3 {
    if len(v) < 1e-9 { fallback } else { norm(v) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ragdoll::rig;

    /// A body lying on its back, feet south (+z), head north: turn the standing rig over.
    fn on_back() -> Vec<V3> {
        let b = rig::humanoid([0.0, 0.0, 0.0], 0.0, 1.0);
        // Standing faces south (+z) with its left to +x. Lay it down: up becomes -z (head
        // north), forward becomes up.
        b.points.iter().map(|p| [p.pos[0], 0.15 + p.pos[2], -p.pos[1]]).collect()
    }

    #[test]
    fn a_stomp_on_a_lying_shin_hits_the_shin() {
        let j = on_back();
        let body = Lying { joints: &j, size: 1.0 };
        // Straight down onto the right shin's middle.
        let shin = scale(add(j[R_KNEE], j[R_FOOT]), 0.5);
        let hit = body.raycast_site(add(shin, [0.0, 1.0, 0.0]), sub(shin, [0.0, 1.0, 0.0]), 0);
        assert_eq!(hit.map(|h| h.0), Some(Region::RightShin));
        // Onto the chest: the torso.
        let chest = scale(add(j[NECK], j[PELVIS]), 0.5);
        let hit = body.raycast_site(add(chest, [0.0, 1.0, 0.0]), sub(chest, [0.0, 1.0, 0.0]), 0);
        assert_eq!(hit.map(|h| h.0), Some(Region::Torso));
        // The head, from the north.
        let hit = body.raycast_site(add(j[HEAD], [0.0, 0.0, -2.0]), add(j[HEAD], [0.0, 0.0, 1.0]), 0);
        assert_eq!(hit.map(|h| h.0), Some(Region::Head));
    }

    #[test]
    fn a_missing_limb_is_passed_through() {
        let j = on_back();
        let body = Lying { joints: &j, size: 1.0 };
        let shin = scale(add(j[R_KNEE], j[R_FOOT]), 0.5);
        let gone = 1 << Region::RightShin.idx();
        assert_eq!(body.raycast_site(add(shin, [0.0, 1.0, 0.0]), sub(shin, [0.0, 1.0, 0.0]), gone), None);
    }

    #[test]
    fn a_blow_with_no_contact_lands_on_the_nearest_part() {
        let j = on_back();
        let body = Lying { joints: &j, size: 1.0 };
        // A zombie standing by the feet.
        let hit = body.toward([0.0, 1.0, 1.6], 0);
        assert!(matches!(hit.map(|h| h.0), Some(Region::LeftShin | Region::RightShin)), "{hit:?}");
        // One standing by the head.
        let hit = body.toward([0.0, 1.0, -2.6], 0);
        assert_eq!(hit.map(|h| h.0), Some(Region::Head));
    }
}
