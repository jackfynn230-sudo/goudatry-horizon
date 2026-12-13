//! Primeval Basins: humid bowl provinces of moss and fern litter (Java
//! `EpicPrimevalBasins`).
//!
//! Basins sit on an 8,192-block grid, about three cells in four, in warm wet
//! climate (temperature above 0.57, moisture above 0.53) on dry land between
//! Y 739 and 1,084 (old Y 135 and 480, `yf`), and at least 3,650 blocks plus their radius from any Grand
//! Canyon. Each is an ellipse 1,450 to 1,900 blocks in radius (0.84 of that
//! across a seeded axis). The floor lies 42 blocks under the centre's ground,
//! rising 155 blocks to the rim along `q^1.9` with a ±5 block ripple; the bowl
//! fades into the land over the outer 20% and leaves river and lake beds, and
//! their riparian banks, alone. Inside 92% of the radius the surface is moss in
//! seven-block patches (72%), else forest litter.
//!
//! The basin has no solids or voids. Its decoration (`details`, Java `fern`,
//! `fallen` and `column`) is all blocks: tree ferns on a 36-block grid inside
//! 87% of the radius (70% ± 22% of the cells, on dry ground off the riparian
//! band with under 4 blocks of slope): a jungle-log stem 7 to 42 blocks tall
//! (small ferns 7-13, young crowns 15-27, giants 28-42 with mangrove-root
//! buttresses), and 8 to 10 radiating fronds of jungle leaves 10 to 31 blocks
//! long that arch up and droop, round a small leaf crown. Fallen jungle logs
//! 6 to 12 blocks long lie on level dry ground in 46% of the 96-block cells.
//! Dry columns get ground cover on 24%: flowering azalea (2%), azalea (4%) and
//! fern. Stems and logs win over fronds and cover. The fern and log sites read
//! the river-carved, basin-shaped ground through the region's own copy of the
//! drainage (pure in the seed, like the world's), and a column checks its own
//! water only when it would get cover or a log.

use super::super::climate::Climate;
use super::super::drainage::Drainage;
use super::super::fmath::Portable;
use super::super::geography::{yf, Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::canyon::{self, GrandCanyon};
use super::{bound, cell, dry, key, smooth, Band};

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

/// Most fronds a tree fern has.
const MAX_ARMS: usize = 10;

/// A tree fern: a stem `height` blocks over its ground block `floor`, with
/// `count` fronds `radius` long along the unit vectors `arms`.
#[derive(Clone, Copy, Debug)]
pub struct Fern {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub height: i32,
    pub radius: i32,
    pub arms: [(f64, f64); MAX_ARMS],
    pub count: usize,
    pub angle: f64,
}

/// A fallen log lying east (+x) or south (+z) from (x, z) on ground block `floor`.
#[derive(Clone, Copy, Debug)]
pub struct Fallen {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub length: i32,
    pub east: bool,
}

pub struct PrimevalBasins {
    seed: u64,
    host: Geography,
    climate: Climate,
    canyon: GrandCanyon,
    /// The world's rivers and lakes, for the ground under fern and log sites.
    drainage: Drainage,
    basins: Memo<(i32, i32), Option<Basin>>,
    ferns: Memo<(i32, i32), Option<Fern>>,
    logs: Memo<(i32, i32), Option<Fallen>>,
}

impl PrimevalBasins {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            climate: Climate::new(seed),
            canyon: GrandCanyon::new(seed, host),
            drainage: Drainage::new(seed, host),
            basins: Memo::new(512),
            ferns: Memo::new(8192),
            logs: Memo::new(1024),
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
            || centre.surface_y <= yf(135.0)
            || centre.surface_y >= yf(480.0)
            || self.climate.temperature(x as f64, z as f64) <= 0.57
            || self.climate.moisture(x as f64, z as f64) <= 0.53
        {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                let c = self.host.column((x + dx) as f64, (z + dz) as f64);
                if c.ocean || c.surface_y < yf(115.0) || c.surface_y > yf(620.0) || c.water_depth() > 0.0 {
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
            base: centre.surface_y.clamp(yf(175.0), yf(380.0)) as i32,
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

// ---- tree ferns, fallen logs and ground cover ------------------------------------

impl PrimevalBasins {
    /// The finished column at (x, z) as far as this region: rivers and lakes
    /// carved in (as `World::carved`), then the basin's own reshape. No other
    /// region shares a basin's ground.
    fn ground(&self, x: i32, z: i32) -> Sample {
        let (fx, fz) = (x as f64, z as f64);
        let base = self.host.column(fx, fz);
        let carved = if base.ocean {
            Sample {
                base,
                floor_y: base.surface_y,
                water_y: Some(SEA_LEVEL as f64),
                river: 0.0,
                lake: false,
                sediment: 0.0,
                delta: false,
                riparian: 0.0,
                ravine: 0.0,
                falling_from: None,
            }
        } else {
            let s = self.drainage.shape(fx, fz, base.surface_y);
            Sample {
                base,
                floor_y: s.floor_y,
                water_y: s.water_y,
                river: s.river,
                lake: s.lake,
                sediment: s.sediment,
                delta: s.delta,
                riparian: s.riparian,
                ravine: s.ravine,
                falling_from: s.falling_from,
            }
        };
        self.reshape(carved, x, z)
    }

    /// The tree fern of 36-block cell (gx, gz), if any.
    pub fn fern(&self, gx: i32, gz: i32) -> Option<Fern> {
        self.ferns.get_or_compute(key(gx, gz), || self.fern_site(gx, gz))
    }

    fn fern_site(&self, gx: i32, gz: i32) -> Option<Fern> {
        let h = mix(
            self.seed
                ^ 0x4645_524E_4352_4F57
                ^ mix((gx as i64).wrapping_mul(3329) as u64)
                ^ mix((gz as i64).wrapping_mul(7927) as u64),
        );
        let x = gx * 36 + 8 + bound(h >> 11, 20) as i32;
        let z = gz * 36 + 8 + bound(h >> 27, 20) as i32;
        let b = self.at(x, z)?;
        if Self::radial(&b, x, z) >= 0.87 {
            return None;
        }
        let density = 0.70 + 0.22 * (x as f64 / 145.0 + b.angle).psin() * (z as f64 / 173.0).pcos();
        if bound(h, 100) as f64 >= density * 100.0 {
            return None;
        }
        let s = self.ground(x, z);
        if s.water_depth() > 0.0 || s.riparian >= 0.55 {
            return None;
        }
        let slope = (self.ground(x + 3, z).floor_y - s.floor_y)
            .abs()
            .max((self.ground(x, z + 3).floor_y - s.floor_y).abs());
        if slope >= 4.0 {
            return None;
        }
        let style = bound(h >> 41, 10);
        let (height, radius) = match style {
            0..=1 => (7 + bound(h >> 47, 7), 10 + bound(h >> 35, 6)),
            2..=4 => (28 + bound(h >> 47, 15), 24 + bound(h >> 35, 8)),
            _ => (15 + bound(h >> 47, 13), 18 + bound(h >> 35, 8)),
        };
        let count = 8 + bound(h >> 53, 3) as usize;
        let angle = bound(h >> 16, 6283) as f64 / 1000.0;
        let mut arms = [(0.0, 0.0); MAX_ARMS];
        for (arm, slot) in arms.iter_mut().enumerate().take(count) {
            let a = angle
                + arm as f64 * std::f64::consts::TAU / count as f64
                + 0.06 * (arm as f64 + (h as i64 % 47) as f64).psin();
            *slot = (a.pcos(), a.psin());
        }
        Some(Fern {
            x,
            z,
            floor: top(s.floor_y),
            height: height as i32,
            radius: radius as i32,
            arms,
            count,
            angle,
        })
    }

    /// The fallen log of 96-block cell (gx, gz), if any.
    pub fn fallen(&self, gx: i32, gz: i32) -> Option<Fallen> {
        self.logs.get_or_compute(key(gx, gz), || self.fallen_site(gx, gz))
    }

    fn fallen_site(&self, gx: i32, gz: i32) -> Option<Fallen> {
        let h = mix(
            self.seed
                ^ 0x4641_4C4C_454E_4C4F
                ^ mix((gx as i64).wrapping_mul(1297) as u64)
                ^ mix((gz as i64).wrapping_mul(7879) as u64),
        );
        let x = gx * 96 + 24 + bound(h >> 12, 48) as i32;
        let z = gz * 96 + 24 + bound(h >> 28, 48) as i32;
        if bound(h, 100) >= 46 || !self.owns(x, z) {
            return None;
        }
        let s = self.ground(x, z);
        if s.water_depth() > 0.0 {
            return None;
        }
        let east = bound(h >> 44, 2) == 0;
        let length = 6 + bound(h >> 49, 7) as i32;
        let floor = top(s.floor_y);
        for i in 1..length {
            let c = if east { self.ground(x + i, z) } else { self.ground(x, z + i) };
            if c.water_depth() > 0.0 || top(c.floor_y) != floor {
                return None;
            }
        }
        Some(Fallen { x, z, floor, length, east })
    }
}

const JUNGLE_LOG: &str = "minecraft:jungle_log[axis=y]";
const JUNGLE_LOG_X: &str = "minecraft:jungle_log[axis=x]";
const JUNGLE_LOG_Z: &str = "minecraft:jungle_log[axis=z]";
const JUNGLE_LEAVES: &str = "minecraft:jungle_leaves[persistent=true]";
const MANGROVE_ROOTS: &str = "minecraft:mangrove_roots";
const FLOWERING_AZALEA: &str = "minecraft:flowering_azalea";
const AZALEA: &str = "minecraft:azalea";
const FERN: &str = "minecraft:fern";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] =
    &[JUNGLE_LOG, JUNGLE_LOG_X, JUNGLE_LOG_Z, JUNGLE_LEAVES, MANGROVE_ROOTS, FLOWERING_AZALEA, AZALEA, FERN];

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

impl super::Features for PrimevalBasins {
    /// Tree ferns, fallen logs and ground cover (Java `column`). Fronds and
    /// cover go first, then stems and logs over them; nothing below `floor + 1`.
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if !self.owns(x, z) {
            return;
        }
        let low = floor + 1;
        let mut wood = Vec::new();
        for gx in cell(x - 33, 36)..=cell(x + 33, 36) {
            for gz in cell(z - 33, 36)..=cell(z + 33, 36) {
                let Some(f) = self.fern(gx, gz) else { continue };
                let (dx, dz) = (x - f.x, z - f.z);
                let reach = f.radius + 2;
                if dx * dx + dz * dz > reach * reach {
                    continue;
                }
                let crown = f.floor + f.height;
                if dx == 0 && dz == 0 {
                    band(&mut wood, low.max(f.floor + 1), crown + 1, JUNGLE_LOG);
                }
                if f.height >= 28 && dx.abs() + dz.abs() == 1 {
                    band(&mut wood, low.max(f.floor + 1), f.floor + 4, MANGROVE_ROOTS);
                }
                let (fdx, fdz, radius) = (dx as f64, dz as f64, f.radius as f64);
                for &(co, si) in &f.arms[..f.count] {
                    let along = fdx * co + fdz * si;
                    let cross = (-fdx * si + fdz * co).abs();
                    if !(0.0..=radius).contains(&along) {
                        continue;
                    }
                    let t = along / radius;
                    let width = 0.8 + 3.8 * (1.0 - t) * (along * 1.03 + f.angle).psin().abs();
                    if cross > width {
                        continue;
                    }
                    let lift = 4.0 * (t * std::f64::consts::PI).psin() - radius * 0.22 * t * t;
                    let y = crown + (lift + 0.5).floor() as i32;
                    band(out, low.max(y - 1), y, JUNGLE_LEAVES);
                }
                if dx.abs() <= 1 && dz.abs() <= 1 {
                    band(out, low.max(crown), crown + 2, JUNGLE_LEAVES);
                }
            }
        }
        // Ground cover and fallen logs need a dry column; read it only if asked.
        let mut dry_column: Option<bool> = None;
        let mut is_dry = || *dry_column.get_or_insert_with(|| self.ground(x, z).water_depth() <= 0.0);
        let h = mix(self.seed ^ (x as i64).wrapping_mul(73_856_093) as u64 ^ (z as i64).wrapping_mul(19_349_663) as u64);
        let cover = bound(h, 100);
        if cover < 24 && is_dry() {
            let plant = match cover {
                0..=1 => FLOWERING_AZALEA,
                2..=5 => AZALEA,
                _ => FERN,
            };
            band(out, low, low, plant);
        }
        for gx in cell(x - 13, 96)..=cell(x, 96) {
            for gz in cell(z - 13, 96)..=cell(z, 96) {
                let Some(log) = self.fallen(gx, gz) else { continue };
                let (along, cross) = if log.east { (x - log.x, z - log.z) } else { (z - log.z, x - log.x) };
                if cross == 0 && (0..log.length).contains(&along) && (floor - log.floor).abs() <= 1 && is_dry() {
                    band(&mut wood, low.max(log.floor + 1), log.floor + 1, if log.east { JUNGLE_LOG_X } else { JUNGLE_LOG_Z });
                }
            }
        }
        out.append(&mut wood);
    }
}
