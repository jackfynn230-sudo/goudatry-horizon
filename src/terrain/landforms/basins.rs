//! Primeval Basins: humid bowl provinces of moss and fern litter (Java
//! `EpicPrimevalBasins`).
//!
//! Basins sit on an 8,192-block grid, about three cells in four, in warm wet
//! climate (temperature above 0.57, moisture above 0.53) on dry land between
//! Y 135 and 480, and at least 3,650 blocks plus their radius from any Grand
//! Canyon. Each is an ellipse 1,450 to 1,900 blocks in radius (0.84 of that
//! across a seeded axis). The floor lies 42 blocks under the centre's ground,
//! rising 155 blocks to the rim along `q^1.9` with a ±5 block ripple; the bowl
//! fades into the land over the outer 20% and leaves river and lake beds, and
//! their riparian banks, alone. Inside 92% of the radius the surface is moss in
//! seven-block patches (72%), else forest litter.
//!
//! Tree ferns, young crowns and fallen logs (Java `fern`, `fallen`, `column`)
//! are decoration and come in a later pass.

use super::super::climate::Climate;
use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::canyon::{self, GrandCanyon};
use super::{bound, cell, dry, key, smooth};

pub const GRID: i32 = 8192;
/// `moss`: moss over dirt; `litter`: coarse-dirt forest litter over dirt.
pub const MATERIALS: &[&str] = &["moss", "litter"];

#[derive(Clone, Copy, Debug)]
pub struct Basin {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base: i32,
    pub angle: f64,
    pub salt: u64,
}

pub struct PrimevalBasins {
    seed: u64,
    host: Geography,
    climate: Climate,
    canyon: GrandCanyon,
    basins: Memo<(i32, i32), Option<Basin>>,
}

impl PrimevalBasins {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            climate: Climate::new(seed),
            canyon: GrandCanyon::new(seed, host),
            basins: Memo::new(512),
        }
    }

    /// The Grand Canyon field this region keeps clear of.
    pub fn canyon(&self) -> &GrandCanyon {
        &self.canyon
    }

    pub fn basin(&self, gx: i32, gz: i32) -> Option<Basin> {
        self.basins.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Basin> {
        let h = mix(
            self.seed
                ^ 0x5052_494D_4556_414C
                ^ mix((gx as i64).wrapping_mul(710_233) as u64)
                ^ mix((gz as i64).wrapping_mul(393_919) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 2200 + bound(h, 3792);
        let zz = gz as i64 * GRID as i64 + 2200 + bound(mix(h), 3792);
        if bound(h >> 15, 100) >= 74 || xx.abs() >= 29_980_000 || zz.abs() >= 29_980_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 1450 + bound(h >> 33, 451) as i32;
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean
            || centre.surface_y <= 135.0
            || centre.surface_y >= 480.0
            || self.climate.temperature(x as f64, z as f64) <= 0.57
            || self.climate.moisture(x as f64, z as f64) <= 0.53
        {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                let c = self.host.column((x + dx) as f64, (z + dz) as f64);
                if c.ocean || c.surface_y < 115.0 || c.surface_y > 620.0 || c.water_depth() > 0.0 {
                    return None;
                }
            }
        }
        // Separate terrain families rather than truncating a canyon at a biome
        // boundary halfway across its drainage.
        let reach = radius + 3600;
        for cx in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
            for cz in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
                if let Some(c) = self.canyon.province(cx, cz) {
                    if ((c.x - x) as f64).phypot((c.z - z) as f64) < radius as f64 + 3650.0 {
                        return None;
                    }
                }
            }
        }
        Some(Basin {
            x,
            z,
            radius,
            base: centre.surface_y.clamp(175.0, 380.0) as i32,
            angle: bound(h >> 20, 6283) as f64 / 1000.0,
            salt: h,
        })
    }

    pub fn at(&self, x: i32, z: i32) -> Option<Basin> {
        self.basin(cell(x, GRID), cell(z, GRID))
    }

    /// Elliptical distance from the basin centre: 1 at the rim.
    pub fn radial(b: &Basin, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((x - b.x) as f64, (z - b.z) as f64);
        let (co, si) = (b.angle.pcos(), b.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let r = b.radius as f64;
        (u / r).phypot(w / (r * 0.84))
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|b| Self::radial(&b, x, z) < 0.92)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(b) = self.at(x, z) else { return s };
        let q = Self::radial(&b, x, z);
        if q >= 1.0 {
            return s;
        }
        // Keep supplied river and lake beds and a broad riparian transition.
        let influence = smooth((1.0 - q) / 0.20) * (1.0 - smooth(s.riparian / 0.40));
        if influence < 0.00001 {
            return s;
        }
        let target = b.base as f64 - 42.0
            + 155.0 * q.ppow(1.9)
            + 5.0 * (x as f64 / 73.0).psin() * (z as f64 / 91.0).pcos();
        let y = s.floor_y + (target - s.floor_y) * influence;
        lifted(&s, y)
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let b = self.at(x, z)?;
        if Self::radial(&b, x, z) >= 0.92 {
            return None;
        }
        let patch = mix(
            b.salt
                ^ mix((cell(x, 7) as i64).wrapping_mul(313) as u64)
                ^ mix((cell(z, 7) as i64).wrapping_mul(719) as u64),
        );
        Some(if bound(patch, 100) < 72 { 0 } else { 1 })
    }
}

/// Dry ground at `y` that keeps the column's river, alluvium and riparian
/// signals, as the Java reshape did.
fn lifted(s: &Sample, y: f64) -> Sample {
    let mut out = dry(s, y);
    out.river = s.river;
    out.sediment = s.sediment;
    out.delta = s.delta;
    out.riparian = s.riparian;
    out.ravine = s.ravine;
    out
}
