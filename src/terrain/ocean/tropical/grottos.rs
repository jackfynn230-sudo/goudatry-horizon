//! Flooded limestone side grottos off a blue hole (Java `EpicBlueHoleGrottos`).
//!
//! One blue hole in two has a pair of grottos, on seeded sides of the shaft
//! (its phase plus 0.72 and 3.58 radians), 53 blocks out from its wall and 43%
//! and 71% of the hole's depth down. Each is a flat ellipsoid along its side,
//! 51 to 67 blocks long, 36 to 48 wide and 22 to 30 blocks half-height, whose
//! middle ring of floor steps up 4 blocks, joined to the shaft by a round
//! entrance tunnel (radius 10) from 55% of the hole's radius out.
//!
//! In each grotto three calcite ribs hang from the roof (each as far as 3
//! blocks over the room's middle; the one whose axis a column sits on ends in
//! two sea lanterns), and three calcite mounds rise from the stepped bed
//! opposite them, capped with pearlescent froglight. None of them stands in
//! the shaft, the entrance, the galleries or the sea tunnel.
//!
//! The rooms and entrances are voids less the formations; the formations are
//! solids (so far terrain sees them) and `details` give them their calcite and
//! luminous minerals.

use super::super::super::fmath::Portable;
use super::super::super::geography::SEA_LEVEL;
use super::super::super::landforms::{bound, Band};
use super::super::super::noise::mix;
use super::{round, MUL, PHI};

pub(super) const CALCITE: &str = "minecraft:calcite";
pub(super) const SEA_LANTERN: &str = "minecraft:sea_lantern";
pub(super) const FROGLIGHT: &str = "minecraft:pearlescent_froglight";

/// One flooded side chamber.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grotto {
    x: i32,
    y: i32,
    z: i32,
    co: f64,
    si: f64,
    radius: i32,
    width: i32,
    half_height: i32,
    entrance_x: i32,
    entrance_z: i32,
}

pub(super) const NO_GROTTO: Grotto = Grotto {
    x: 0,
    y: 0,
    z: 0,
    co: 1.0,
    si: 0.0,
    radius: 1,
    width: 1,
    half_height: 0,
    entrance_x: 0,
    entrance_z: 0,
};

/// A hole's blue hole, as the grottos see it.
pub(super) struct Hole {
    pub atoll_x: i32,
    pub atoll_z: i32,
    pub phase: f64,
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub depth: i32,
}

/// The grottos of one blue hole: none, or two.
pub(super) fn rooms(hole: &Hole) -> ([Grotto; 2], usize) {
    let h = mix(
        (hole.atoll_x as i64 as u64).wrapping_mul(PHI)
            ^ (hole.atoll_z as i64 as u64).wrapping_mul(MUL)
            ^ hole.phase.to_bits(),
    );
    let mut out = [NO_GROTTO; 2];
    if h & 1 != 0 {
        return (out, 0);
    }
    let hr = hole.radius as f64;
    for (i, room) in out.iter_mut().enumerate() {
        let angle = hole.phase + if i == 0 { 0.72 } else { 3.58 };
        let (co, si) = (angle.pcos(), angle.psin());
        let salt = mix(h.wrapping_add((i as u64).wrapping_mul(PHI)));
        *room = Grotto {
            x: hole.x + round((hr + 53.0) * co),
            y: SEA_LEVEL - round(hole.depth as f64 * if i == 0 { 0.43 } else { 0.71 }),
            z: hole.z + round((hr * 0.90 + 53.0) * si),
            co,
            si,
            radius: 51 + bound(salt >> 12, 17) as i32,
            width: 36 + bound(salt >> 25, 13) as i32,
            half_height: 22 + bound(salt >> 39, 9) as i32,
            entrance_x: hole.x + round(hr * 0.55 * co),
            entrance_z: hole.z + round(hr * 0.90 * 0.55 * si),
        };
    }
    (out, 2)
}

/// A grotto's formations in one column: solid runs and their blocks.
pub(super) struct Formations {
    pub solids: [(i32, i32); 6],
    pub solid_count: usize,
    pub bands: [Band; 12],
    pub band_count: usize,
}

impl Formations {
    pub fn new() -> Self {
        let none = Band { from: 0, to: -1, block: CALCITE };
        Self { solids: [(0, -1); 6], solid_count: 0, bands: [none; 12], band_count: 0 }
    }

    pub fn solids(&self) -> &[(i32, i32)] {
        &self.solids[..self.solid_count]
    }

    pub fn bands(&self) -> &[Band] {
        &self.bands[..self.band_count]
    }

    fn solid(&mut self, from: i32, to: i32) {
        if from <= to && self.solid_count < self.solids.len() {
            self.solids[self.solid_count] = (from, to);
            self.solid_count += 1;
        }
    }

    fn band(&mut self, from: i32, to: i32, block: &'static str) {
        if from <= to && self.band_count < self.bands.len() {
            self.bands[self.band_count] = Band { from, to, block };
            self.band_count += 1;
        }
    }
}

impl Grotto {
    /// (x, z) along and across the room, and its ellipse distance squared.
    fn frame(&self, x: i32, z: i32) -> (f64, f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        let (u, w) = (dx * self.co + dz * self.si, -dx * self.si + dz * self.co);
        let (r, wd) = (self.radius as f64, self.width as f64);
        (u, w, u * u / (r * r) + w * w / (wd * wd))
    }

    /// Distance from the entrance tunnel's axis, in the horizontal plane.
    fn entrance_distance(&self, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((self.x - self.entrance_x) as f64, (self.z - self.entrance_z) as f64);
        let (px, pz) = ((x - self.entrance_x) as f64, (z - self.entrance_z) as f64);
        let t = ((px * dx + pz * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        let (ex, ez) = (px - t * dx, pz - t * dz);
        (ex * ex + ez * ez).sqrt()
    }

    /// Inclusive block box `(min_x, min_z, max_x, max_z)` of the room and its entrance.
    pub fn bbox(&self) -> (i32, i32, i32, i32) {
        let reach = self.radius.max(self.width) + 1;
        (
            (self.x - reach).min(self.entrance_x - 11),
            (self.z - reach).min(self.entrance_z - 11),
            (self.x + reach).max(self.entrance_x + 11),
            (self.z + reach).max(self.entrance_z + 11),
        )
    }

    /// The flooded runs of column (x, z), inclusive, before the formations.
    pub fn envelopes(&self, x: i32, z: i32, f: &mut dyn FnMut(i32, i32)) {
        let (_, _, q) = self.frame(x, z);
        if q < 1.0 {
            let half = (self.half_height as f64 * (1.0 - q).sqrt()).floor() as i32;
            if half > 0 {
                f(self.y - half + step(q), self.y + half);
            }
        }
        let d = self.entrance_distance(x, z);
        if d < 10.0 {
            let half = ((9.0 * (1.0 - d * d / 100.0).sqrt()).floor() as i32).max(1);
            f(self.y - half, self.y + half);
        }
    }

    /// The formations of column (x, z), which the caller has checked lies clear
    /// of the shaft, galleries and sea tunnel (Java `reserved`, less this
    /// room's own entrance, checked here).
    pub fn formations(&self, x: i32, z: i32, out: &mut Formations) {
        let (u, w, q) = self.frame(x, z);
        if q >= 0.95 || self.entrance_distance(x, z) < 13.0 {
            return;
        }
        let half = (self.half_height as f64 * (1.0 - q).sqrt()).floor() as i32;
        let (bed, roof) = (self.y - half + step(q), self.y + half);
        let (r, wd) = (self.radius as f64, self.width as f64);
        const PU: [f64; 3] = [-0.25, 0.30, 0.02];
        const PW: [f64; 3] = [0.48, -0.50, 0.62];
        for i in 0..3 {
            let (pu, pw) = (PU[i] * r, PW[i] * wd);
            // A rib hanging from the roof, tipped with sea lanterns on its axis.
            let (a, b) = (u - pu, w - pw);
            let distance = (a * a + b * b).sqrt();
            let radius = if i == 1 { 4.5 } else { 3.5 };
            if distance < radius {
                let reach = (8 + 3 * i as i32) as f64 * (1.0 - distance * distance / (radius * radius)).sqrt();
                let length = (reach as i32).max(2);
                let bottom = (self.y + 3).max(roof - length);
                let top = roof + 2;
                out.solid(bottom, top);
                if distance < 1.65 {
                    out.band(bottom, (bottom + 1).min(top), SEA_LANTERN);
                    out.band(bottom + 2, top, CALCITE);
                } else {
                    out.band(bottom, top, CALCITE);
                }
            }
            // Its companion mound on the bed opposite, capped with froglight.
            let (a, b) = (u + pu, w + pw);
            let d = (a * a + b * b).sqrt();
            const FR: f64 = 4.5;
            if d < FR {
                let rise = ((6 + 2 * i as i32) as f64 * (1.0 - d * d / (FR * FR)).sqrt()) as i32;
                let top = (self.y - 5).min(bed + rise.max(2));
                if top > bed {
                    let split = if d < 1.4 { bed.max(top - 1) } else { top + 1 };
                    out.solid(bed, top);
                    out.band(bed, split - 1, CALCITE);
                    out.band(split, top, FROGLIGHT);
                }
            }
        }
    }
}

/// The room's middle ring of floor stands 4 blocks higher.
#[inline]
fn step(q: f64) -> i32 {
    if q > 0.35 && q < 0.68 { 4 } else { 0 }
}
