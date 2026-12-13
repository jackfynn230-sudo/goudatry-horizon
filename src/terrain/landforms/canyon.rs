//! Grand Canyon: an inland drainage province with one trunk gorge, joining
//! tributaries and resistant benches (Java `EpicGrandCanyon`).
//!
//! Provinces sit on a 12,288-block grid, three in four cells, on dry plateau
//! land between Y 135 and 520. Each is an ellipse 7 km by 4.6 km along a seeded
//! axis: a meandering trunk river 7 blocks under its banks, four tributaries
//! whose beds rise away from their confluences, stepped walls up to a plateau
//! about 285 blocks above the river, and three flat-capped buttes on the
//! benches. The rim fades into the land over the outer 18%.
//!
//! The canyon has no solids or voids: its gorge, benches and buttes are all
//! column height. Its decoration (`details`, Java `details`) sits on dry ground
//! inside the faded rim: a dead bush on one column in 149; a 2-3 block cactus
//! in a quarter of the 32-block cells, on a level bench at least 110 blocks
//! from the water course and alone in its column; and small scrub oaks in 47%
//! of the 64-block cells, on benches and plateau at least 200 blocks from the
//! water: a 2-block log under a leaf mound of radius 2.

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::{bound, cell, dry, key, smooth, wet, Band};

pub const GRID: i32 = 12_288;
/// `strata`: layered terracotta and sandstone walls under red sand;
/// `river`: the gorge's river bed (gravel).
pub const MATERIALS: &[&str] = &["strata", "river"];

#[derive(Clone, Copy, Debug)]
pub struct Province {
    pub x: i32,
    pub z: i32,
    pub base: i32,
    pub angle: f64,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub province: Province,
    pub fade: f64,
    pub distance: f64,
    pub river_y: i32,
    pub height: f64,
    pub wet: bool,
}

pub struct GrandCanyon {
    seed: u64,
    host: Geography,
    sites: Memo<(i32, i32), Option<Province>>,
}

impl GrandCanyon {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, sites: Memo::new(512) }
    }

    pub fn province(&self, gx: i32, gz: i32) -> Option<Province> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Province> {
        let h = mix(
            self.seed
                ^ 0x4752_414E_4443_414E
                ^ mix((gx as i64).wrapping_mul(293_471) as u64)
                ^ mix((gz as i64).wrapping_mul(710_233) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 4300 + bound(h, 3688);
        let zz = gz as i64 * GRID as i64 + 4300 + bound(mix(h), 3688);
        if bound(h >> 12, 100) >= 75 || xx.abs() >= 29_980_000 || zz.abs() >= 29_980_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.surface_y <= 135.0 || centre.surface_y >= 520.0 {
            return None;
        }
        let angle = bound(h >> 19, 6283) as f64 / 1000.0;
        let (co, si) = (angle.pcos(), angle.psin());
        let mut u = -3300;
        while u <= 3300 {
            let mut w = -1800;
            while w <= 1800 {
                let px = x + (u as f64 * co - w as f64 * si) as i32;
                let pz = z + (u as f64 * si + w as f64 * co) as i32;
                let s = self.host.column(px as f64, pz as f64);
                if s.ocean || s.surface_y < 112.0 || s.surface_y > 740.0 {
                    return None;
                }
                w += 900;
            }
            u += 1100;
        }
        Some(Province { x, z, base: centre.surface_y.clamp(170.0, 340.0) as i32, angle, salt: h })
    }

    pub fn at(&self, x: i32, z: i32) -> Option<Province> {
        self.province(cell(x, GRID), cell(z, GRID))
    }

    /// Trunk river centre line, across the province axis, at `u` along it.
    pub fn centre(angle: f64, u: f64) -> f64 {
        210.0 * (u / 910.0 + angle).psin() + 70.0 * (u / 330.0 + angle * 0.7).psin()
    }

    /// Trunk river water height: one block lower every 250 blocks downstream (+u).
    pub fn river_level(base: i32, u: f64) -> f64 {
        base as f64 + 10.0 - u * 0.004
    }

    pub fn trunk_width(angle: f64, u: f64) -> f64 {
        42.0 + 9.0 * (u / 450.0 + angle).psin()
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let p = self.at(x, z)?;
        let (dx, dz) = ((x - p.x) as f64, (z - p.z) as f64);
        let (co, si) = (p.angle.pcos(), p.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let q = (u / 3500.0).phypot(w / 2300.0);
        if q >= 1.0 {
            return None;
        }
        let fade = smooth((1.0 - q) / 0.18);
        let main = (w - Self::centre(p.angle, u)).abs();
        let mut distance = main;
        let mut river = Self::river_level(p.base, u);
        let bed = river - 7.0;
        let mut width = Self::trunk_width(p.angle, u);
        let plateau = p.base as f64 + 285.0 + 18.0 * (u / 730.0).psin() + 9.0 * (w / 410.0).pcos();
        let mut height = valley(main, width, bed, plateau, x, z, p.salt);
        // Each tributary meets the exact trunk centre at its mouth; its bed rises
        // away from that confluence, and every branch carves the same plateau.
        for i in 0..4 {
            let join = -1900.0 + i as f64 * 1200.0;
            let sign = if i & 1 == 0 { 1.0 } else { -1.0 };
            let reach = sign * (w - Self::centre(p.angle, join));
            if !(0.0..=1700.0).contains(&reach) {
                continue;
            }
            let branch_u = join + sign * 0.42 * reach + 65.0 * (reach / 330.0).psin() * smooth(reach / 180.0);
            let d = (u - branch_u).abs() / 1.10;
            let branch_bed = p.base as f64 + 10.0 - join * 0.004 - 7.0 + 55.0 * (reach / 1700.0).ppow(1.4);
            let branch_width = 15.0 + reach * 0.008;
            let h = valley(d, branch_width, branch_bed, plateau, x, z, p.salt.wrapping_add(i as u64 * 131));
            if h < height {
                height = h;
                distance = d;
                river = branch_bed + 7.0;
                width = branch_width;
            }
        }
        // Resistant buttes on the middle benches, clear of the main water course:
        // broad bases tapering into small layered flat caps.
        for i in 0..3 {
            let bu = -1400.0 + i as f64 * 1350.0;
            let side = if i & 1 == 0 { 1.0 } else { -1.0 };
            let bw = Self::centre(p.angle, bu) + side * (650.0 + 70.0 * i as f64);
            let r = ((u - bu) / 1.2).phypot(w - bw);
            let prominence = smooth((190.0 - r) / 75.0);
            if main > 220.0 && distance > 120.0 {
                height = height.max(bed + (plateau - bed - 32.0) * prominence);
            }
        }
        let wet = distance < width && height < river;
        Some(Profile { province: p, fade, distance, river_y: river.floor() as i32, height, wet })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let y = s.floor_y + (p.height - s.floor_y) * p.fade;
        if p.fade < 0.98 {
            return dry(&s, y);
        }
        if p.wet {
            wet(&s, y, p.river_y as f64, 1.0, false, 0.4, 0.7)
        } else {
            dry(&s, y)
        }
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.profile(x, z).is_some_and(|p| p.fade > 0.98)
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || !self.owns(x, z) {
            return None;
        }
        Some(if s.water_depth() > 0.0 { 1 } else { 0 })
    }
}

fn valley(distance: f64, width: f64, bed: f64, plateau: f64, x: i32, z: i32, salt: u64) -> f64 {
    if distance < width {
        return bed + (distance / width).powi(2) * 2.0;
    }
    let (x, z) = (x as f64, z as f64);
    let flutes = 24.0
        * (x / 61.0 + (salt % 97) as f64).psin()
        * (z / 83.0 + (salt % 173) as f64).pcos()
        * smooth((distance - width) / 80.0);
    let t = ((distance + flutes - width) / (950.0 + 70.0 * (x / 370.0 + z / 510.0).psin())).clamp(0.0, 1.0);
    let rise = (plateau - bed - 9.0).max(0.0) * t.ppow(0.64);
    // Sloping scree alternates with resistant near-vertical risers; the first dry
    // bench stands clear of the bed + 7 water.
    let step = (rise / 52.0).floor() * 52.0;
    let within = rise - step;
    bed + 9.0 + step + within * 0.10 + 46.8 * smooth((within - 50.0) / 2.0)
}

const DEAD_BUSH: &str = "minecraft:dead_bush";
const CACTUS: &str = "minecraft:cactus";
const OAK_LOG: &str = "minecraft:oak_log[axis=y]";
const OAK_LEAVES: &str = "minecraft:oak_leaves[persistent=true]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[DEAD_BUSH, CACTUS, OAK_LOG, OAK_LEAVES];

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

impl super::Features for GrandCanyon {
    /// Dead bushes, cacti on level benches and small plateau scrub on dry
    /// ground inside the faded rim (Java `details`).
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(p) = self.profile(x, z) else { return };
        if p.fade < 0.98 || p.wet {
            return;
        }
        let salt = p.province.salt;
        let start = out.len();
        let h = mix(salt ^ (x as i64).wrapping_mul(73_856_093) as u64 ^ (z as i64).wrapping_mul(19_349_663) as u64);
        if bound(h, 149) == 0 {
            band(out, floor + 1, floor + 1, DEAD_BUSH);
        }
        // One cactus in a quarter of the 32-block cells, on a level bench away
        // from the water course; it stands alone in its column.
        let (gx, gz) = (cell(x, 32), cell(z, 32));
        let c = mix(salt ^ mix((gx as i64).wrapping_mul(3911) as u64) ^ mix((gz as i64).wrapping_mul(7129) as u64));
        if bound(c, 100) < 25
            && x == gx * 32 + 8 + bound(c >> 12, 16) as i32
            && z == gz * 32 + 8 + bound(c >> 31, 16) as i32
            && p.distance > 110.0
        {
            let level = |o: Option<Profile>| o.is_some_and(|o| (o.height - p.height).abs() < 1.0);
            if level(self.profile(x + 2, z)) && level(self.profile(x, z + 2)) {
                out.truncate(start);
                band(out, floor + 1, floor + 2 + bound(c >> 44, 2) as i32, CACTUS);
                return;
            }
        }
        // Small, discontinuous plateau scrub; never in the river corridor.
        for a in cell(x - 3, 64)..=cell(x + 3, 64) {
            for b in cell(z - 3, 64)..=cell(z + 3, 64) {
                let q = mix(salt ^ mix((a as i64).wrapping_mul(1297) as u64) ^ mix((b as i64).wrapping_mul(7879) as u64));
                if bound(q, 100) > 46 {
                    continue;
                }
                let tx = a * 64 + 12 + bound(q >> 9, 40) as i32;
                let tz = b * 64 + 12 + bound(q >> 25, 40) as i32;
                let (dx, dz) = (x - tx, z - tz);
                if dx * dx + dz * dz > 8 {
                    continue;
                }
                let Some(root) = self.profile(tx, tz) else { continue };
                if root.fade < 0.98 || root.wet || root.distance < 200.0 {
                    continue;
                }
                let y = top(root.height);
                if (floor - y).abs() > 1 {
                    continue;
                }
                if dx == 0 && dz == 0 {
                    band(out, y + 1, y + 2, OAK_LOG);
                } else {
                    band(out, (floor + 1).max(y + 1), y + 2, OAK_LEAVES);
                }
            }
        }
    }
}
