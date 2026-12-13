//! The terrain survey (spec §1.3.2), the 128-block smoothing lattice (§2.2 a) and
//! coast detection (§1.5 "Coast"). All read natural ground (`World::natural`).

use crate::city::types::{Natural, Rot, MAX_REACH};
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use crate::terrain::World;

/// The survey's answers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Survey {
    /// The centre sample's surface height.
    pub centre_y: i32,
    /// How many of the 9 samples were water (§3.1's WATERFRONT rule reads it).
    pub water_samples: u32,
}

/// The surface (water top where wet, else the ground): Java's `WORLD_SURFACE_WG − 1`.
pub fn surface(n: Natural) -> i32 {
    n.water.map_or(n.ground, |w| w.max(n.ground))
}

/// Spec §1.3.2: 3x3 samples at {−96, 0, 96}. Passes unless the site is all water,
/// too rough (relief over 96) or out of the world's height.
pub fn survey(world: &World, cx: i32, cz: i32) -> Option<Survey> {
    let (mut lo, mut hi, mut water, mut centre) = (i32::MAX, i32::MIN, 0, 0);
    for oz in [-96, 0, 96] {
        for ox in [-96, 0, 96] {
            let n = Natural::of(world, cx + ox, cz + oz);
            let y = surface(n);
            lo = lo.min(y);
            hi = hi.max(y);
            if n.wet() {
                water += 1;
            }
            if ox == 0 && oz == 0 {
                centre = y;
            }
        }
    }
    let ok = hi - lo <= 96 && water <= 8 && lo >= MIN_Y + 8 && hi <= MAX_Y - 32;
    ok.then_some(Survey { centre_y: centre, water_samples: water })
}

/// Natural surface heights on a 128-block lattice over the city's reach.
#[derive(Clone, Debug, Default)]
pub struct Lattice {
    /// Samples per side on each side of the centre.
    half: i32,
    raw: Vec<f64>,
    /// The survey datum the clamped reading is held to (±40).
    centre_y: f64,
}

impl Lattice {
    pub const STEP: i32 = 128;
    /// How far a clamped sample may stray from the datum (spec §2.2 a).
    pub const CLAMP: f64 = 40.0;

    pub fn build(world: &World, cx: i32, cz: i32, centre_y: i32) -> Self {
        let half = (MAX_REACH + 2 * Self::STEP) / Self::STEP + 1;
        let n = 2 * half + 1;
        let mut raw = Vec::with_capacity((n * n) as usize);
        for j in -half..=half {
            for i in -half..=half {
                raw.push(surface(Natural::of(world, cx + i * Self::STEP, cz + j * Self::STEP)) as f64);
            }
        }
        Self { half, raw, centre_y: centre_y as f64 }
    }

    fn get(&self, i: i32, j: i32, clamp: bool) -> f64 {
        let n = 2 * self.half + 1;
        let (i, j) = ((i + self.half).clamp(0, n - 1), (j + self.half).clamp(0, n - 1));
        let v = self.raw.get((i + n * j) as usize).copied().unwrap_or(self.centre_y);
        if clamp {
            v.clamp(self.centre_y - Self::CLAMP, self.centre_y + Self::CLAMP)
        } else {
            v
        }
    }

    /// The smoothed surface at offset (dx, dz): bilinear over the lattice, each
    /// sample clamped to the datum ±40 when `clamp`.
    pub fn at(&self, dx: i32, dz: i32, clamp: bool) -> f64 {
        if self.raw.is_empty() {
            return self.centre_y;
        }
        let (i, j) = (dx.div_euclid(Self::STEP), dz.div_euclid(Self::STEP));
        let tx = (dx - i * Self::STEP) as f64 / Self::STEP as f64;
        let tz = (dz - j * Self::STEP) as f64 / Self::STEP as f64;
        let a = self.get(i, j, clamp) + (self.get(i + 1, j, clamp) - self.get(i, j, clamp)) * tx;
        let b = self.get(i, j + 1, clamp) + (self.get(i + 1, j + 1, clamp) - self.get(i, j + 1, clamp)) * tx;
        a + (b - a) * tz
    }
}

/// Spec §1.5 "Coast": the seaward quarter turn, if the city is coastal. Per turn,
/// 25 samples (5 distances × 5 tangents) score when deep water (floor ≤ sea − 4);
/// a turn needs 7 hits in the outer two rings and 14 in all. Rivers, ponds and
/// narrow lakes never qualify.
pub fn coast(world: &World, cx: i32, cz: i32) -> Option<Rot> {
    let mut best: Option<(u32, Rot)> = None;
    for rot in Rot::ALL {
        let (mut score, mut outer) = (0, 0);
        for (ring, d) in [1250, 1450, 1650, 1850, 2050].into_iter().enumerate() {
            for t in [-240, -120, 0, 120, 240] {
                let (ox, oz) = rot.to_world(t, d + 816);
                let n = Natural::of(world, cx + ox, cz + oz);
                if n.wet() && n.ground <= SEA_LEVEL - 4 {
                    score += 1;
                    if ring >= 3 {
                        outer += 1;
                    }
                }
            }
        }
        if outer >= 7 && score >= 14 && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, rot));
        }
    }
    best.map(|(_, r)| r)
}
