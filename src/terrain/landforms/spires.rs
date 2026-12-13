//! Stone Spires: related rock towers, low connecting ribs and open valleys
//! within inland provinces (Java `EpicStoneSpires`).
//!
//! Provinces sit on a 12,288-block grid, four cells in five, on dry land between
//! Y 734 and 1,194 (old 130 and 590), clear of Grand Canyons (by 4,200 blocks plus the radius) and
//! of Primeval Basins. Each is an ellipse 1,750 to 2,250 blocks in radius (0.86
//! of that north to south). Folded ribs up to 85 blocks high wind along a seeded
//! axis, leaving broad low lanes between them. Towers sit on a 240-block grid
//! (79% of cells, inside 84% of the radius): 145 to 300 blocks tall and 35 to 68
//! in radius, with a 44-block skirt, lobed walls, blunt stepped caps and one
//! shoulder at 57% of their height. The province fades into the land over the
//! outer 12% and away from riparian banks. Inside 88% of the radius gentle
//! ground is grassy soil, moderate low slopes are scree and the rest bare
//! banded rock.
//!
//! The towers need no solids or voids: in the Java they are pure column height
//! (lobed walls, blunt caps and a shoulder, no overhangs), and so are the ribs.
//! Decoration (`details`, Java `details`) is on gentle dry ground (slope under
//! 0.8) inside 86% of the radius: short grass on 12% of columns, and small oaks
//! in 35% of the 64-block cells on near-flat ground (slope up to 0.45) inside
//! 84% of the radius: a 4-7 block log under a four-block leaf crown of radius
//! about 3.6. Without the river-carved sample here, a column counts as dry
//! when its top block is within one of the province's own ground, which leaves
//! out river beds and the blended riparian banks.

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::basins::{self, PrimevalBasins};
use super::canyon;
use super::{bound, cell, dry, key, smooth, Band};

pub const GRID: i32 = 12_288;
/// `rock`: banded calcite, andesite, tuff and stone; `soil`: grass over dirt;
/// `scree`: gravel over the banded rock.
pub const MATERIALS: &[&str] = &["rock", "soil", "scree"];

#[derive(Clone, Copy, Debug)]
pub struct Province {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base: i32,
    pub angle: f64,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Tower {
    pub x: i32,
    pub z: i32,
    pub height: i32,
    pub radius: i32,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub province: Province,
    pub q: f64,
    pub height: f64,
    pub slope: f64,
    pub prominence: f64,
}

pub struct StoneSpires {
    seed: u64,
    host: Geography,
    basins: PrimevalBasins,
    sites: Memo<(i32, i32), Option<Province>>,
}

impl StoneSpires {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, basins: PrimevalBasins::new(seed, host), sites: Memo::new(512) }
    }

    /// The Primeval Basins field (and through it the Grand Canyon field) this
    /// region keeps clear of.
    pub fn basins(&self) -> &PrimevalBasins {
        &self.basins
    }

    pub fn province(&self, gx: i32, gz: i32) -> Option<Province> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Province> {
        let h = mix(
            self.seed
                ^ 0x5354_4F4E_4553_5049
                ^ mix((gx as i64).wrapping_mul(710_233) as u64)
                ^ mix((gz as i64).wrapping_mul(293_471) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 3300 + bound(h, 5688);
        let zz = gz as i64 * GRID as i64 + 3300 + bound(mix(h), 5688);
        if bound(h >> 12, 100) >= 80 || xx.abs() >= 29_970_000 || zz.abs() >= 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 1750 + bound(h >> 37, 501) as i32;
        let s = self.host.column(x as f64, z as f64);
        if s.ocean || s.surface_y <= yf(130.0) || s.surface_y >= yf(590.0) {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                let c = self.host.column((x + dx) as f64, (z + dz) as f64);
                if c.ocean || c.surface_y < yf(110.0) {
                    return None;
                }
            }
        }
        let canyons = self.basins.canyon();
        let reach = radius + 4200;
        for cx in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
            for cz in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
                if let Some(c) = canyons.province(cx, cz) {
                    if ((c.x - x) as f64).phypot((c.z - z) as f64) < radius as f64 + 4200.0 {
                        return None;
                    }
                }
            }
        }
        let reach = radius + 2000;
        for cx in cell(x - reach, basins::GRID)..=cell(x + reach, basins::GRID) {
            for cz in cell(z - reach, basins::GRID)..=cell(z + reach, basins::GRID) {
                if let Some(b) = self.basins.basin(cx, cz) {
                    if ((b.x - x) as f64).phypot((b.z - z) as f64) < (radius + b.radius + 30) as f64 {
                        return None;
                    }
                }
            }
        }
        Some(Province {
            x,
            z,
            radius,
            base: s.surface_y.clamp(yf(170.0), yf(400.0)) as i32,
            angle: bound(h >> 24, 6283) as f64 / 1000.0,
            salt: h,
        })
    }

    pub fn at(&self, x: i32, z: i32) -> Option<Province> {
        self.province(cell(x, GRID), cell(z, GRID))
    }

    /// Elliptical distance from the province centre: 1 at the edge.
    pub fn radial(p: &Province, x: i32, z: i32) -> f64 {
        let r = p.radius as f64;
        ((x - p.x) as f64 / r).phypot((z - p.z) as f64 / (r * 0.86))
    }

    pub fn tower(p: &Province, gx: i32, gz: i32) -> Option<Tower> {
        let h = mix(
            p.salt ^ mix((gx as i64).wrapping_mul(3329) as u64) ^ mix((gz as i64).wrapping_mul(7927) as u64),
        );
        if bound(h, 100) > 78 {
            return None;
        }
        let x = gx * 240 + 70 + bound(h >> 10, 100) as i32;
        let z = gz * 240 + 70 + bound(h >> 28, 100) as i32;
        if Self::radial(p, x, z) > 0.84 {
            return None;
        }
        Some(Tower {
            x,
            z,
            height: 145 + bound(h >> 45, 156) as i32,
            radius: 35 + bound(h >> 36, 34) as i32,
            salt: h,
        })
    }

    /// Ground height of the province at (x, z), before the edge fade.
    pub fn height(p: &Province, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((x - p.x) as f64, (z - p.z) as f64);
        let (co, si) = (p.angle.pcos(), p.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let (fx, fz) = (x as f64, z as f64);
        // Continuous folded ribs make saddles between the independently eroded
        // towers; broad low lanes stay navigable through the province.
        let rib = ((w + 65.0 * (u / 330.0).psin()) / 360.0).psin().abs();
        let mut rise = 85.0 * (1.0 - rib / 0.30).max(0.0).powi(2) + 5.0 * (fx / 137.0).psin() * (fz / 173.0).pcos();
        for gx in cell(x - 220, 240)..=cell(x + 220, 240) {
            for gz in cell(z - 220, 240)..=cell(z + 220, 240) {
                let Some(t) = Self::tower(p, gx, gz) else { continue };
                let (tx, tz) = ((x - t.x) as f64, (z - t.z) as f64);
                let a = tz.patan2(tx);
                let r = t.radius as f64
                    * (1.0 + 0.085 * (a * 5.0 + (t.salt % 31) as f64).psin() + 0.045 * (a * 9.0).pcos());
                let d = tx.phypot(tz);
                let skirt = 44.0 * (1.0 - (d - r * 0.7).max(0.0) / (r * 2.0)).max(0.0).powi(2);
                let wall = 1.0 - smooth((d - r * 0.54) / (r * 0.94));
                // A small cap slope and blunt, resistant tops rather than needles.
                let mut tower = skirt + t.height as f64 * wall
                    - 5.0 * (d / r).min(1.0)
                    - 3.0 * (wall * std::f64::consts::PI * 7.0).psin();
                let shoulder_angle = (t.salt & 65535) as f64 / 10430.0;
                let shoulder_distance =
                    (tx - r * 0.88 * shoulder_angle.pcos()).phypot(tz - r * 0.88 * shoulder_angle.psin());
                let shoulder = t.height as f64 * 0.57 * (1.0 - smooth((shoulder_distance - r * 0.34) / (r * 0.78)));
                tower = tower.max(shoulder);
                rise = rise.max(tower);
            }
        }
        p.base as f64 + rise
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let p = self.at(x, z)?;
        let q = Self::radial(&p, x, z);
        if q >= 1.0 {
            return None;
        }
        let h = Self::height(&p, x, z);
        let slope = (Self::height(&p, x + 2, z) - h).abs().max((Self::height(&p, x, z + 2) - h).abs()) / 2.0;
        Some(Profile { province: p, q, height: h, slope, prominence: h - p.base as f64 })
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|p| Self::radial(&p, x, z) < 0.88)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.at(x, z) else { return s };
        let q = Self::radial(&p, x, z);
        if q >= 1.0 {
            return s;
        }
        let blend = smooth((1.0 - q) / 0.12) * (1.0 - smooth(s.riparian / 0.45));
        let y = s.floor_y + (Self::height(&p, x, z) - s.floor_y) * blend;
        let mut out = dry(&s, y);
        out.river = s.river;
        out.sediment = s.sediment;
        out.delta = s.delta;
        out.riparian = s.riparian;
        out.ravine = s.ravine;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let p = self.profile(x, z)?;
        if p.q >= 0.88 {
            return None;
        }
        Some(if p.slope < 0.8 {
            1
        } else if p.slope < 2.4 && p.prominence < 65.0 {
            2
        } else {
            0
        })
    }
}

const SHORT_GRASS: &str = "minecraft:short_grass";
const OAK_LOG: &str = "minecraft:oak_log[axis=y]";
const OAK_LEAVES: &str = "minecraft:oak_leaves[persistent=true]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[SHORT_GRASS, OAK_LOG, OAK_LEAVES];

/// The top solid block of ground at height `h` (`density::floor_top` - 1).
fn top(h: f64) -> i32 {
    h.ceil() as i32 - 1
}

/// Adds `from..=to` of `block` when the run is not empty.
fn band(out: &mut Vec<Band>, from: i32, to: i32, block: &'static str) {
    if to >= from {
        out.push(Band { from, to, block });
    }
}

impl super::Features for StoneSpires {
    /// Short grass and small oaks on gentle valley ground (Java `details`).
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(p) = self.profile(x, z) else { return };
        // The Java ran only on dry columns; river beds and riparian banks keep
        // their own floor, away from the province's ground.
        if p.q > 0.86 || p.slope >= 0.8 || (floor - top(p.height)).abs() > 1 {
            return;
        }
        let h = mix(self.seed ^ (x as i64).wrapping_mul(73_856_093) as u64 ^ (z as i64).wrapping_mul(19_349_663) as u64);
        if bound(h, 100) < 12 {
            band(out, floor + 1, floor + 1, SHORT_GRASS);
        }
        let salt = p.province.salt;
        for gx in cell(x - 4, 64)..=cell(x + 4, 64) {
            for gz in cell(z - 4, 64)..=cell(z + 4, 64) {
                let a = mix(salt ^ mix((gx as i64).wrapping_mul(1297) as u64) ^ mix((gz as i64).wrapping_mul(7879) as u64));
                if bound(a, 100) > 34 {
                    continue;
                }
                let tx = gx * 64 + 12 + bound(a >> 10, 40) as i32;
                let tz = gz * 64 + 12 + bound(a >> 28, 40) as i32;
                let (dx, dz) = (x - tx, z - tz);
                if dx * dx + dz * dz > 13 {
                    continue;
                }
                let Some(root) = self.profile(tx, tz) else { continue };
                if root.q > 0.84 || root.slope > 0.45 || (root.height - floor as f64).abs() > 2.0 {
                    continue;
                }
                let y = top(root.height);
                let height = 4 + bound(a >> 44, 4) as i32;
                if dx == 0 && dz == 0 {
                    band(out, floor + 1, y + height, OAK_LOG);
                } else {
                    let far = i32::from(dx.abs() + dz.abs() > 3);
                    band(out, (floor + 1).max(y + height - 2), y + height + 1 - far, OAK_LEAVES);
                }
            }
        }
    }
}
