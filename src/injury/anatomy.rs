//! Our own hit volumes for a player, and ray tests against them (`PlayerAnatomy`).
//!
//! Boxes are in model pixels in the body's local frame: x = the body's right, y = up from the
//! root (the feet), z = forward. One pixel is 0.9375/16 block scaled by the bounding box, so the
//! 32-pixel model fills a 1.8-block player.

use super::body::Region;
use super::site::{self, Site};
use crate::math::*;

struct Vol {
    region: Region,
    min: [f64; 3],
    max: [f64; 3],
}

const fn v(region: Region, min: [f64; 3], max: [f64; 3]) -> Vol {
    Vol { region, min, max }
}

/// Neutral standing volumes (`PlayerAnatomy.java:279-303`), in region order so ties go to the
/// earlier region (the head first).
const NEUTRAL: [Vol; 10] = [
    v(Region::Head, [-4.0, 24.0, -4.0], [4.0, 32.0, 4.0]),
    v(Region::Torso, [-4.0, 12.0, -2.0], [4.0, 24.0, 2.0]),
    v(Region::LeftUpperArm, [-8.0, 18.0, -2.0], [-4.0, 24.0, 2.0]),
    v(Region::LeftForearm, [-8.0, 12.0, -2.0], [-4.0, 18.0, 2.0]),
    v(Region::RightUpperArm, [4.0, 18.0, -2.0], [8.0, 24.0, 2.0]),
    v(Region::RightForearm, [4.0, 12.0, -2.0], [8.0, 18.0, 2.0]),
    v(Region::LeftThigh, [-3.9, 6.0, -2.0], [0.1, 12.0, 2.0]),
    v(Region::LeftShin, [-3.9, 0.0, -2.0], [0.1, 6.0, 2.0]),
    v(Region::RightThigh, [-0.1, 6.0, -2.0], [3.9, 12.0, 2.0]),
    v(Region::RightShin, [-0.1, 0.0, -2.0], [3.9, 6.0, 2.0]),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Posture {
    Standing,
    Crouching,
    /// Swimming or crawling: the body lies along the look direction.
    Prone,
    /// Sleeping, gliding and other poses we have no volumes for: hits fall back to the torso.
    Unsupported,
}

pub fn posture_of(pose: &str) -> Posture {
    match pose {
        "standing" => Posture::Standing,
        "crouching" => Posture::Crouching,
        "swimming" => Posture::Prone,
        _ => Posture::Unsupported,
    }
}

/// Where a body stands and how it is oriented.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    origin: V3,
    right: V3,
    up: V3,
    fwd: V3,
    px: f64,
    py: f64,
    crouch: bool,
}

impl Frame {
    /// `feet`: entity position. `yaw`: body yaw in degrees. `look`: view vector.
    /// `size`: bounding box [width, height].
    pub fn new(feet: V3, yaw: f64, look: V3, size: [f64; 2], posture: Posture) -> Option<Frame> {
        let (s, c) = yaw.to_radians().sin_cos();
        let fwd_h = [-s, 0.0, c];
        let right_h = [-c, 0.0, -s];
        let px = 0.9375 / 16.0 * size[0].max(0.1) / 0.6;
        match posture {
            Posture::Standing | Posture::Crouching => {
                // A crouching box is 1.5 tall; the model keeps standing proportions.
                let py = 0.9375 / 16.0 * if posture == Posture::Crouching { 1.0 } else { size[1].max(0.1) / 1.8 };
                Some(Frame { origin: feet, right: right_h, up: [0.0, 1.0, 0.0], fwd: fwd_h, px, py, crouch: posture == Posture::Crouching })
            }
            Posture::Prone => {
                // Root = box centre - look * 0.9, the body's up along the look.
                let up = norm(look);
                let centre = add(feet, [0.0, size[1] * 0.5, 0.0]);
                let mut right = sub(right_h, scale(up, dot(right_h, up)));
                if len(right) < 1e-6 {
                    right = [1.0, 0.0, 0.0];
                }
                let right = norm(right);
                let fwd = cross(up, right);
                let py = 0.9375 / 16.0; // a full-height body lying down
                Some(Frame { origin: sub(centre, scale(up, 0.9)), right, up, fwd, px, py, crouch: false })
            }
            Posture::Unsupported => None,
        }
    }

    fn to_local(&self, p: V3) -> V3 {
        let d = sub(p, self.origin);
        [dot(d, self.right) / self.px, dot(d, self.up) / self.py, dot(d, self.fwd) / self.px]
    }

    /// A point in the world at local height `h` blocks on the body's vertical axis.
    pub fn axis_point(&self, h: f64) -> V3 {
        add(self.origin, scale(self.up, h))
    }

    /// A volume in local pixels, with the crouch's drop and lean.
    fn local_box(&self, vol: &Vol) -> ([f64; 3], [f64; 3]) {
        let (mut lo, mut hi) = (vol.min, vol.max);
        if self.crouch {
            // Vanilla crouch: the root sinks 2 px, everything above the hips drops 3.2 px more
            // and leans forward (torso pitch 0.5 rad); the legs angle back.
            let upper = vol.min[1] >= 12.0;
            let dy = if upper { -5.2 } else { -2.0 };
            let dz = if upper { 2.5 } else { -1.5 };
            lo[1] += dy;
            hi[1] += dy;
            lo[2] += dz;
            hi[2] += dz;
        }
        (lo, hi)
    }

    /// The region a world segment `a -> b` first enters.
    /// The nearest region the segment `a`..`b` crosses; `missing` (a region bitmask) can't be
    /// hit and doesn't block.
    pub fn raycast(&self, a: V3, b: V3, missing: u16) -> Option<Region> {
        self.raycast_site(a, b, missing).map(|(r, _)| r)
    }

    /// The same, with where on the region's segment it landed, as a wound site.
    pub fn raycast_site(&self, a: V3, b: V3, missing: u16) -> Option<(Region, Site)> {
        let o = self.to_local(a);
        let d = sub(self.to_local(b), o);
        let mut best: Option<(f64, Region, V3)> = None;
        for vol in &NEUTRAL {
            if missing & (1 << vol.region.idx()) != 0 {
                continue;
            }
            let (lo, hi) = self.local_box(vol);
            if let Some(t) = ray_box(o, d, lo, hi) {
                if best.is_none_or(|(bt, _, _)| t < bt) {
                    let p = add(o, scale(d, t));
                    let frac = [0, 1, 2].map(|k| ((p[k] - lo[k]) / (hi[k] - lo[k]).max(1e-9)).clamp(0.0, 1.0));
                    best = Some((t, vol.region, frac));
                }
            }
        }
        best.map(|(_, r, frac)| {
            // Local x runs to the body's right, y up and z forward; a model part's x runs to its
            // own left, y down and its front is -z: every axis flips.
            let (lo, hi) = site::segment_box(r, false);
            let at = [0, 1, 2].map(|k| hi[k] - frac[k] as f32 * (hi[k] - lo[k]));
            (r, Site::at((lo, hi), at))
        })
    }
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Segment-box slab clip over t in [0, 1]; an origin inside the box hits at 0.
fn ray_box(o: V3, d: V3, lo: V3, hi: V3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
        } else {
            let a = (lo[k] - o[k]) / d[k];
            let b = (hi[k] - o[k]) / d[k];
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 {
                return None;
            }
        }
    }
    Some(t0)
}
