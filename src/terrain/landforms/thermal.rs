//! Thermal Terraces: travertine hills stepped with enclosed shallow mineral
//! pools of ordinary water (Java `EpicThermalTerraces`), plus the shared
//! six-family region layout (Java `EpicNewRegionLayout`) it and the Fungal
//! Chasms are placed by.
//!
//! The layout cuts the world into a 12,288-block grid with two site slots per
//! cell, each a seeded one of six families (so about one slot in six is
//! thermal). A thermal site needs temperature above 0.45, dry land between
//! Y 734 and 1,324 (old 130 and 720) with no sea under its radius, and room clear of Grand Canyons,
//! Primeval Basins and Stone Spires. It is an ellipse 800 to 1,050 blocks in
//! radius (0.85 of that north to south). The ground tilts one block in ten
//! along a seeded axis with a ±12 block swell, broken into 10-block travertine
//! steps: a gentle tread and a 9-block riser. Pools sit on a 192-block grid
//! (88% of cells, inside 80% of the radius): lobed ellipses 43 to 65 by 34 to
//! 56 blocks, water two blocks above the local step, a floor 2 to 3 blocks
//! deep, and rims stepping up a block every tenth of a radius before they blend
//! back into the terraces. The region fades into the land over the outer 15%
//! and away from riparian banks.
//!
//! Surfaces inside 90% of the radius: calcite, pale rims, yellow then ochre
//! bands in the shallow pool margins, and winding ochre and yellow mineral
//! runnels across the dry terraces.
//!
//! The Java region has no 3-D parts and no `details` of its own: terraces,
//! pools and rims are all column height and the pool water is ordinary water
//! from the reshape, so there are no solids or voids. Its one decoration came
//! from the shared Java scene pass (`EpicWetMarginScenes`, thermal branch),
//! ported here as `details`: in 28% of chunks, one low calcite ridge on gentle
//! dry terrace ground well inside the region (full fade, inside 85% of the
//! radius), never within about two blocks of pool water: a 5 by 3 block cross,
//! two blocks high along its spine and one block at the shoulders, with a
//! sixth of its outer blocks weathered away. Each block stands on its own
//! column's ground and the ridge is dropped when its footprint is not level to
//! within a block.

use super::super::climate::Climate;
use super::super::fmath::Portable;
use super::super::geography::{yf, Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::basins;
use super::canyon;
use super::spires::{self, StoneSpires};
use super::{bound, cell, dry, key, smooth, wet, Band};

/// `calcite`, `ochre` (orange terracotta), `yellow` (yellow terracotta) and
/// `pale` (white terracotta) caps over calcite.
pub const MATERIALS: &[&str] = &["calcite", "ochre", "yellow", "pale"];
const CALCITE: u8 = 0;
const OCHRE: u8 = 1;
const YELLOW: u8 = 2;
const PALE: u8 = 3;

// ---- the shared region layout ---------------------------------------------------

/// The six region families of the Java October 27 layout, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Thermal,
    Crystal,
    Coast,
    Fungal,
    Dunes,
    Shattered,
}

impl Family {
    pub const ALL: [Family; 6] =
        [Family::Thermal, Family::Crystal, Family::Coast, Family::Fungal, Family::Dunes, Family::Shattered];
}

/// One placed site of the region layout.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub family: Family,
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base: i32,
    pub angle: f64,
    pub salt: u64,
}

/// Non-overlapping seeded sites for the six region families: two slots per
/// 12,288-block cell, each one family, kept clear of the Grand Canyon, Primeval
/// Basins and Stone Spires. Pure in seed and position.
pub struct RegionLayout {
    seed: u64,
    host: Geography,
    climate: Climate,
    spires: StoneSpires,
    cells: Memo<(i32, i32), [Option<Site>; 2]>,
}

impl RegionLayout {
    pub const GRID: i32 = 12_288;

    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, climate: Climate::new(seed), spires: StoneSpires::new(seed, host), cells: Memo::new(512) }
    }

    /// Elliptical distance from a site's centre: 1 at its edge.
    pub fn radial(r: &Site, x: i32, z: i32) -> f64 {
        let radius = r.radius as f64;
        ((x - r.x) as f64 / radius).phypot((z - r.z) as f64 / (radius * 0.85))
    }

    pub fn cell(&self, gx: i32, gz: i32) -> [Option<Site>; 2] {
        self.cells.get_or_compute(key(gx, gz), || [self.slot(gx, gz, 0), self.slot(gx, gz, 1)])
    }

    fn slot(&self, gx: i32, gz: i32, slot: u64) -> Option<Site> {
        let h = mix(
            self.seed
                ^ 0x4E45_5752_4547_494F
                ^ mix((gx as i64).wrapping_mul(710_233) as u64)
                ^ mix((gz as i64).wrapping_mul(293_471) as u64)
                ^ mix(slot.wrapping_mul(1297)),
        );
        let family = Family::ALL[bound(h >> 13, 6) as usize];
        let offset = if slot == 0 { 2800 } else { 8200 };
        let xx = gx as i64 * Self::GRID as i64 + offset + bound(h, 1100);
        let zz = gz as i64 * Self::GRID as i64 + offset + bound(h >> 29, 1100);
        if xx.abs() > 29_970_000 || zz.abs() > 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let spread = bound(h >> 41, 301) as i32;
        let radius = match family {
            Family::Thermal => 800 + bound(h >> 41, 251) as i32,
            Family::Crystal | Family::Fungal => 1100 + spread,
            Family::Coast => 1000 + spread,
            Family::Dunes => 1600 + spread,
            Family::Shattered => 1450 + spread,
        };
        let s = self.host.column(x as f64, z as f64);
        let (mut land, mut water) = (false, false);
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                let p = self.host.column((x + dx) as f64, (z + dz) as f64);
                land |= !p.ocean;
                water |= p.ocean;
            }
        }
        let valid = if family == Family::Coast {
            land && water && (s.surface_y - SEA_LEVEL as f64).abs() < 180.0
        } else {
            !s.ocean && !water && s.surface_y > yf(130.0) && s.surface_y < yf(720.0)
        };
        if !valid {
            return None;
        }
        let (fx, fz) = (x as f64, z as f64);
        match family {
            Family::Thermal if self.climate.temperature(fx, fz) <= 0.45 => return None,
            Family::Dunes if self.climate.temperature(fx, fz) <= 0.5 || self.climate.moisture(fx, fz) >= 0.65 => {
                return None;
            }
            _ => {}
        }
        let near = |ox: i32, oz: i32, limit: f64| ((ox - x) as f64).phypot((oz - z) as f64) < limit;
        let canyons = self.spires.basins().canyon();
        let reach = radius + 4200;
        for a in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
            for b in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
                if canyons.province(a, b).is_some_and(|p| near(p.x, p.z, (radius + 4200) as f64)) {
                    return None;
                }
            }
        }
        let reach = radius + 2100;
        for a in cell(x - reach, basins::GRID)..=cell(x + reach, basins::GRID) {
            for b in cell(z - reach, basins::GRID)..=cell(z + reach, basins::GRID) {
                if self.spires.basins().basin(a, b).is_some_and(|p| near(p.x, p.z, (radius + p.radius + 30) as f64)) {
                    return None;
                }
            }
        }
        let reach = radius + 2400;
        for a in cell(x - reach, spires::GRID)..=cell(x + reach, spires::GRID) {
            for b in cell(z - reach, spires::GRID)..=cell(z + reach, spires::GRID) {
                if self.spires.province(a, b).is_some_and(|p| near(p.x, p.z, (radius + p.radius + 30) as f64)) {
                    return None;
                }
            }
        }
        Some(Site {
            family,
            x,
            z,
            radius,
            base: s.surface_y.clamp(yf(175.0), yf(460.0)) as i32,
            angle: bound(h >> 19, 6283) as f64 / 1000.0,
            salt: h,
        })
    }

    /// The site of `family` covering (x, z), if any.
    pub fn at(&self, family: Family, x: i32, z: i32) -> Option<Site> {
        self.cell(cell(x, Self::GRID), cell(z, Self::GRID))
            .into_iter()
            .flatten()
            .find(|r| r.family == family && Self::radial(r, x, z) < 1.0)
    }
}

// ---- the thermal terraces --------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub x: i32,
    pub z: i32,
    pub water_y: i32,
    pub rx: i32,
    pub rz: i32,
    pub co: f64,
    pub si: f64,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub region: Site,
    pub q: f64,
    pub height: f64,
    /// Pool water surface, when the column is inside a pool.
    pub water_y: Option<i32>,
    pub material: u8,
}

/// A calcite ridge: centred on (x, z), whose ground block is `floor`, its spine
/// along x or z, with `salt` picking its weathered blocks.
#[derive(Clone, Copy, Debug)]
pub struct Ridge {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub along_x: bool,
    pub salt: u64,
}

pub struct ThermalTerraces {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    pools: Memo<(i32, i32), Option<Pool>>,
    ridges: Memo<(i32, i32), Option<Ridge>>,
}

impl ThermalTerraces {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            pools: Memo::new(4096),
            ridges: Memo::new(1024),
        }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Thermal, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| RegionLayout::radial(&r, x, z) < 0.9)
    }

    /// Stepped travertine ground: tilted along the axis, cut into 10-block steps.
    fn ground(r: &Site, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let y = r.base as f64 + u * 0.10 + 12.0 * (w / 210.0).psin();
        let step = (y / 10.0).floor() * 10.0;
        let within = y - step;
        step + within * 0.10 + 9.0 * smooth(within - 9.0)
    }

    pub fn pool(&self, gx: i32, gz: i32) -> Option<Pool> {
        self.pools.get_or_compute(key(gx, gz), || self.place_pool(gx, gz))
    }

    fn place_pool(&self, gx: i32, gz: i32) -> Option<Pool> {
        let h = mix(
            self.seed
                ^ 0x5448_4552_4D50_4F4F
                ^ mix((gx as i64).wrapping_mul(3329) as u64)
                ^ mix((gz as i64).wrapping_mul(7927) as u64),
        );
        let x = gx * 192 + 80 + bound(h, 25) as i32;
        let z = gz * 192 + 80 + bound(h >> 21, 25) as i32;
        let r = self.region(x, z)?;
        if RegionLayout::radial(&r, x, z) >= 0.8 || bound(h >> 43, 100) >= 88 {
            return None;
        }
        let rx = 43 + bound(h >> 31, 23) as i32;
        let rz = 34 + bound(h >> 49, 23) as i32;
        for dx in [-rx, 0, rx] {
            for dz in [-rz, 0, rz] {
                let s = self.host.column((x + dx) as f64, (z + dz) as f64);
                if s.ocean || s.water_depth() > 0.0 {
                    return None;
                }
            }
        }
        let angle = r.angle + bound(h >> 13, 1400) as f64 / 1000.0 - 0.7;
        Some(Pool {
            x,
            z,
            water_y: Self::ground(&r, x, z).floor() as i32 + 2,
            rx,
            rz,
            co: angle.pcos(),
            si: angle.psin(),
            salt: h,
        })
    }

    /// Lobed elliptical distance from a pool's centre: 1 at its edge.
    pub fn pool_radial(p: &Pool, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((x - p.x) as f64, (z - p.z) as f64);
        let u = (dx * p.co + dz * p.si) / p.rx as f64;
        let w = (-dx * p.si + dz * p.co) / p.rz as f64;
        let a = w.patan2(u);
        let phase = (p.salt & 65535) as f64 / 10430.0;
        u.phypot(w) / (1.0 + 0.05 * (a * 3.0 + phase).psin() + 0.02 * (a * 7.0 + phase * 0.7).psin())
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let r = self.region(x, z)?;
        let mut height = Self::ground(&r, x, z);
        let mut q = f64::INFINITY;
        let mut chosen = None;
        for gx in cell(x - 80, 192)..=cell(x + 80, 192) {
            for gz in cell(z - 80, 192)..=cell(z + 80, 192) {
                let Some(p) = self.pool(gx, gz) else { continue };
                let d = Self::pool_radial(&p, x, z);
                if d < q {
                    chosen = Some(p);
                    q = d;
                }
            }
        }
        let mut material = CALCITE;
        let mut water = None;
        if let Some(p) = chosen.filter(|_| q < 1.2) {
            if q < 0.80 {
                water = Some(p.water_y);
                height = p.water_y as f64 - 3.0 + (q * q * 2.0).floor();
                material = if q > 0.64 {
                    if q > 0.72 { OCHRE } else { YELLOW }
                } else {
                    CALCITE
                };
            } else {
                let rim = p.water_y as f64 + 1.0 + ((q - 0.8) * 10.0).floor();
                height = if q < 1.02 { rim } else { rim + (height - rim) * smooth((q - 1.02) / 0.18) };
                material = if q < 0.86 { PALE } else { CALCITE };
            }
        }
        if water.is_none() {
            let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
            let (co, si) = (r.angle.pcos(), r.angle.psin());
            let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
            let flow = ((w + 18.0 * (u / 65.0 + r.angle).psin() + 9.0 * (u / 29.0).psin()) / 31.0).psin().abs();
            if flow > 0.97 {
                material = if flow > 0.997 { YELLOW } else { OCHRE };
            }
        }
        Some(Profile { region: r, q, height, water_y: water, material })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let fade = smooth((1.0 - RegionLayout::radial(&p.region, x, z)) / 0.15) * (1.0 - smooth(s.riparian / 0.4));
        let y = s.floor_y + (p.height - s.floor_y) * fade;
        match p.water_y {
            Some(water) if fade > 0.999 => wet(&s, y, water as f64, 0.0, false, 0.0, 0.0),
            _ => dry(&s, y),
        }
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() {
            return None;
        }
        let p = self.profile(x, z)?;
        (RegionLayout::radial(&p.region, x, z) < 0.9).then_some(p.material)
    }
}

// ---- calcite ridges -------------------------------------------------------------

const CALCITE_BLOCK: &str = "minecraft:calcite";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[CALCITE_BLOCK];

/// The top solid block of ground at height `h` (`density::floor_top` - 1).
fn top(h: f64) -> i32 {
    h.ceil() as i32 - 1
}

/// The candidate ridge of chunk (cx, cz): its seed and centre, if the chunk
/// rolls one (28%).
fn ridge_seat(seed: u64, cx: i32, cz: i32) -> Option<(u64, i32, i32)> {
    let h = mix(
        seed ^ 0x5343_454E_4553_3139
            ^ mix((cx as i64).wrapping_mul(3329) as u64)
            ^ mix((cz as i64).wrapping_mul(7927) as u64),
    );
    if bound(h, 100) >= 28 {
        return None;
    }
    let x = cx * 16 + 5 + bound(mix(h ^ 11), 6) as i32;
    let z = cz * 16 + 5 + bound(mix(h ^ 23), 6) as i32;
    Some((h, x, z))
}

/// Blocks of ridge `salt` at (dx, dz) from its centre: 2 on the spine, 1 on
/// the shoulders, `None` outside it or where it is weathered away.
fn ridge_height(salt: u64, along_x: bool, dx: i32, dz: i32) -> Option<i32> {
    let (u, v) = if along_x { (dx, dz) } else { (dz, dx) };
    if u.abs() > 2 || v.abs() > 1 || (u.abs() == 2 && v != 0) {
        return None;
    }
    let reach = dx.abs() + dz.abs();
    let weathered = mix(salt ^ (dx as i64).wrapping_mul(71_933) as u64 ^ (dz as i64).wrapping_mul(39_317) as u64);
    if reach > 1 && bound(weathered, 6) == 0 {
        return None;
    }
    Some(if reach < 2 { 2 } else { 1 })
}

impl ThermalTerraces {
    /// The calcite ridge of chunk (cx, cz), if it has one.
    pub fn ridge(&self, cx: i32, cz: i32) -> Option<Ridge> {
        self.ridges.get_or_compute(key(cx, cz), || self.place_ridge(cx, cz))
    }

    fn place_ridge(&self, cx: i32, cz: i32) -> Option<Ridge> {
        let (salt, x, z) = ridge_seat(self.seed, cx, cz)?;
        let r = self.region(x, z)?;
        if RegionLayout::radial(&r, x, z) >= 0.85 {
            return None;
        }
        let along_x = bound(mix(salt ^ 71), 2) == 0;
        let floor = top(self.profile(x, z)?.height);
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                if dx.abs() + dz.abs() > 3 {
                    continue;
                }
                let p = self.profile(x + dx, z + dz)?;
                // No pool water near the ridge, gentle ground round its centre,
                // and every block of it on level ground.
                if p.water_y.is_some() {
                    return None;
                }
                let step = (top(p.height) - floor).abs();
                if dx.abs() + dz.abs() == 1 && step > 2 {
                    return None;
                }
                if ridge_height(salt, along_x, dx, dz).is_some() && step > 1 {
                    return None;
                }
            }
        }
        Some(Ridge { x, z, floor, along_x, salt })
    }
}

impl super::Features for ThermalTerraces {
    /// A low calcite ridge on dry terrace ground (the Java scene pass).
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (cx, cz) = (cell(x, 16), cell(z, 16));
        let Some((_, rx, rz)) = ridge_seat(self.seed, cx, cz) else { return };
        if (x - rx).abs() > 2 || (z - rz).abs() > 2 {
            return;
        }
        let Some(ridge) = self.ridge(cx, cz) else { return };
        let Some(height) = ridge_height(ridge.salt, ridge.along_x, x - rx, z - rz) else { return };
        // The column's own ground: a river or riparian bank leaves it off level.
        if (floor - ridge.floor).abs() > 1 {
            return;
        }
        out.push(Band { from: floor + 1, to: floor + height, block: CALCITE_BLOCK });
    }
}
