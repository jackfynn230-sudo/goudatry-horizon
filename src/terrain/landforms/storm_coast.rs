//! Storm Coast: a coastal erosion province of basalt cliffs, drowned bays,
//! gravel beaches and contained rock pools (Java `EpicStormCoast`).
//!
//! Provinces are the `Coast` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): two candidate slots per 12,288-block
//! cell, each one of six families, so about one slot in six is a coast. A coast
//! site must straddle the shoreline (land and sea both among its nine rim
//! samples) with its centre within 180 blocks of sea level. Each is an ellipse
//! 1,000-1,300 blocks in radius (0.85 of that north to south) and fades into
//! the land over its outer 16%; it owns columns inside 90% of it that lie
//! within 155 blocks of sea level.
//!
//! Within about 135 blocks of sea level the ground is reworked: basalt cliff
//! bands up to 23 blocks high run along the province axis, rounded bays cut up
//! to 26 blocks down, and the strand up to 13 blocks above the sea flattens
//! into a gravel beach 2-6 blocks over the water. Anything under Y 105 is
//! beach. On the benches between Y 100 and 134 sit rock pools on a 96-block
//! grid (55% of the cells inside 78% of the radius): lobed ovals 7-11 by 6-9
//! blocks holding water 2 blocks deep inside a flat rim one block above it.
//! Rivers keep their banks, and columns more than 150 blocks from sea level are
//! left alone.
//!
//! The sea arches and stacks (Java `details`) are decoration and come later.

use super::super::fmath::Portable;
use super::super::geography::{Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, cell, dry, key, smooth};

/// `basalt`: basalt cliffs and benches; `beach`: gravel strand and sea floor;
/// `pool`: blackstone rock-pool beds and blackstone patches on the benches.
pub const MATERIALS: &[&str] = &["basalt", "beach", "pool"];
const BASALT: u8 = 0;
const BEACH: u8 = 1;
const POOL: u8 = 2;

/// Rock-pool site grid, in blocks.
const POOL_GRID: i32 = 96;

#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub x: i32,
    pub z: i32,
    pub rx: i32,
    pub rz: i32,
    /// Highest water block of the pool.
    pub water_y: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub height: f64,
    /// Water surface over the column: the sea, or a rock pool.
    pub water_y: Option<i32>,
    pub material: u8,
}

pub struct StormCoast {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    pools: Memo<(i32, i32), Option<Pool>>,
}

impl StormCoast {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host), pools: Memo::new(1024) }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Coast, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| {
            RegionLayout::radial(&r, x, z) < 0.9
                && (self.host.column(x as f64, z as f64).surface_y - SEA_LEVEL as f64).abs() < 155.0
        })
    }

    /// The reworked coast over natural ground at `surface` with riparian band
    /// `riparian`.
    fn ground(r: &Site, surface: f64, riparian: f64, x: i32, z: i32) -> f64 {
        let sea = SEA_LEVEL as f64;
        let coast = surface - sea;
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let fringe = 1.0 - smooth((coast.abs() - 30.0) / 105.0);
        let bay = ((u + 70.0 * (w / 240.0).psin()) / 190.0).pcos();
        let cliff = 23.0 * ((w + 30.0 * (u / 85.0).psin()) / 52.0).psin().max(0.0).powi(3);
        let mut y = surface + (cliff - 26.0 * bay.max(0.0).powi(4)) * fringe;
        if (0.0..13.0).contains(&coast) && bay < 0.35 {
            y = sea + 2.0 + coast * 0.3 + 2.0 * (u / 33.0).psin();
        }
        let fade = smooth((1.0 - RegionLayout::radial(r, x, z)) / 0.16) * (1.0 - smooth(riparian / 0.45));
        surface + (y - surface) * fade
    }

    pub fn pool(&self, gx: i32, gz: i32) -> Option<Pool> {
        self.pools.get_or_compute(key(gx, gz), || self.pool_site(gx, gz))
    }

    fn pool_site(&self, gx: i32, gz: i32) -> Option<Pool> {
        let h = mix(
            self.seed
                ^ 0x5354_4F52_4D50_4F4F
                ^ mix((gx as i64).wrapping_mul(3329) as u64)
                ^ mix((gz as i64).wrapping_mul(7927) as u64),
        );
        let x = gx * POOL_GRID + 24 + bound(h, 48) as i32;
        let z = gz * POOL_GRID + 24 + bound(h >> 20, 48) as i32;
        let r = self.region(x, z)?;
        if RegionLayout::radial(&r, x, z) >= 0.78 || bound(h >> 40, 100) >= 55 {
            return None;
        }
        // The Java checks read the river-carved sample; the plain geography
        // has no rivers, so only the sea rules a pool out here.
        let sea = SEA_LEVEL as f64;
        let s = self.host.column(x as f64, z as f64);
        let g = Self::ground(&r, s.surface_y, 0.0, x, z);
        if s.ocean || g <= sea + 4.0 || g >= sea + 38.0 {
            return None;
        }
        for dx in [-14, 0, 14] {
            for dz in [-14, 0, 14] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        Some(Pool {
            x,
            z,
            rx: 7 + bound(h >> 28, 5) as i32,
            rz: 6 + bound(h >> 49, 4) as i32,
            water_y: g.floor() as i32 - 1,
        })
    }

    /// The column over natural ground at `surface`.
    pub fn profile(&self, r: &Site, surface: f64, riparian: f64, x: i32, z: i32) -> Profile {
        self.finish(Self::ground(r, surface, riparian, x, z), x, z)
    }

    /// Material, sea and rock pools for reworked coast at height `y`.
    fn finish(&self, mut y: f64, x: i32, z: i32) -> Profile {
        let sea = SEA_LEVEL as f64;
        let mut water = (y < sea).then_some(SEA_LEVEL);
        let mut material = if y < sea + 9.0 { BEACH } else { BASALT };
        let (fx, fz) = (x as f64, z as f64);
        if material == BASALT
            && 0.65 * (fx / 39.0).psin() + 0.65 * (fz / 43.0).pcos() + 0.4 * ((x + z) as f64 / 17.0).psin() > 0.85
        {
            material = POOL;
        }
        for gx in cell(x - 16, POOL_GRID)..=cell(x + 16, POOL_GRID) {
            for gz in cell(z - 16, POOL_GRID)..=cell(z + 16, POOL_GRID) {
                let Some(p) = self.pool(gx, gz) else { continue };
                let dx = (x - p.x) as f64 / p.rx as f64;
                let dz = (z - p.z) as f64 / p.rz as f64;
                let a = dz.patan2(dx);
                let phase = (mix(
                    self.seed
                        ^ (p.x as i64).wrapping_mul(73_856_093) as u64
                        ^ (p.z as i64).wrapping_mul(19_349_663) as u64,
                ) & 65535) as f64
                    / 10430.0;
                let q = dx.phypot(dz) / (1.0 + 0.07 * (3.0 * a + phase).psin() + 0.035 * (7.0 * a - phase).pcos());
                if q >= 1.35 {
                    continue;
                }
                if q < 0.8 {
                    y = (p.water_y - 2) as f64;
                    water = Some(p.water_y);
                    material = POOL;
                } else {
                    // A flat rim one block over the water, easing back into the bench.
                    let rim = (p.water_y + 1) as f64;
                    y = if q < 1.03 { rim } else { rim + (y - rim) * smooth((q - 1.03) / 0.32) };
                    water = None;
                    material = BASALT;
                }
            }
        }
        Profile { height: y, water_y: water, material }
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        let Some(r) = self.region(x, z) else { return s };
        if (s.floor_y - SEA_LEVEL as f64).abs() > 150.0 || s.riparian > 0.45 || (s.water_depth() > 0.0 && !s.ocean()) {
            return s;
        }
        // The incoming column is the river-carved ground (no earlier region
        // shares a coast site), which is what the Java profile sampled.
        let p = self.profile(&r, s.floor_y, s.riparian, x, z);
        let depth = p.water_y.map_or(0.0, |w| (w as f64 - p.height.floor()).max(0.0));
        let mut out = dry(&s, p.height);
        out.sediment = s.sediment;
        // Only the open sea stays ocean; raised ground and rock pools are land.
        out.base.ocean = depth > 0.0 && p.water_y == Some(SEA_LEVEL);
        if depth > 0.0 {
            out.water_y = p.water_y.map(f64::from);
        }
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if !self.owns(x, z) {
            return None;
        }
        // The reshaped floor is the profile height outside the rock pools, and
        // the pools pick their own material, so no second natural sample is needed.
        Some(self.finish(s.floor_y, x, z).material)
    }
}
