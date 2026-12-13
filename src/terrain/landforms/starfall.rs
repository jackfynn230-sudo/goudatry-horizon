//! Starfall Basins: old impact provinces, a central crater ringed by five
//! smaller ones, on silvery regolith upland (Java `EpicStarfallBasins`).
//!
//! Provinces sit on a 12,288-block grid, one candidate per cell in its
//! south-east quadrant (8,400-9,099 blocks into the cell along x, 2,900-3,599
//! along z), clear of the six-family region slots and the karst cenotes. A site
//! needs dry land with its centre between Y 864 and 1,284 (old 260 and 680) and no sea on any of
//! its nine rim samples, and keeps clear of every Grand Canyon (radius + 4,200
//! blocks), Primeval Basin and Stone Spires province (both radii + 30), region
//! layout site and karst province (both radii + 100). Each is a circle
//! 950-1,200 blocks in radius that owns columns inside 94% of it and fades
//! into the land over its outer 22% and away from riparian banks.
//!
//! The land settles to the centre's height with +/-18 block swells. The main
//! crater, 330-420 blocks in radius, sinks 125 blocks; five more, 95-160 blocks
//! in radius and 35-62 deep, ring it at about half the province radius. Every
//! crater has a raised rim up to 24 blocks high from 0.72 to 1.2 of its radius.
//! Rolling hills (+/-32), shoulders (up to 18) and embedded boulders (6-13
//! blocks in a 48-block cell, three cells in four) roughen the ground but fade
//! out on the craters' inner walls and near the centre. Crater floors (inside
//! 64% of a crater) are impact glass; the outer province is patched with
//! silver star moss.
//!
//! **Decoration** (`details`, inside 90% of the radius; no `solids` or
//! `voids`). 100 blocks over the province base, above the main crater, hangs
//! a broken halo: a vertical ring of starfall impact glass 42-48 blocks in
//! radius and 9 blocks thick, set across the province axis, with two
//! permanent gaps in it. A four-pointed amethyst star, 26 blocks wide, 34 tall
//! and 5 thick, floats at its centre. Faceted amethyst ejecta (one 64-block
//! cell in five) jut up to 9 blocks from the ground in 4-block cones sunk 5
//! blocks in, and one silver-star-moss column in 29 holds a closed eyeblossom.
//! The craters' low gravity and floating star fragments
//! (`EpicStarfallGravity`, `StarfallClient`) are runtime features, not
//! terrain.

use std::f64::consts::PI;

use super::super::density::floor_top;
use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::fungal::{column_hash, plain, run, wmul};
use super::karst::KarstCenotes;
use super::spires::{self, StoneSpires};
use super::thermal::RegionLayout;
use super::{basins, bound, canyon, cell, dry, key, smooth, Band};

pub const GRID: i32 = 12_288;
/// `regolith`: starfall regolith; `glass`: impact glass on the crater floors;
/// `moss`: silver star moss patches.
pub const MATERIALS: &[&str] = &["regolith", "glass", "moss"];
const REGOLITH: u8 = 0;
const GLASS: u8 = 1;
const MOSS: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Crater {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub depth: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Basin {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base_y: i32,
    pub angle: f64,
    pub salt: u64,
    /// The main crater first, then the five around it.
    pub craters: [Crater; 6],
}

impl Basin {
    /// Distance from the centre: 1 at the edge.
    pub fn radial(&self, x: i32, z: i32) -> f64 {
        ((x - self.x) as f64).phypot((z - self.z) as f64) / self.radius as f64
    }
}

pub struct StarfallBasins {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    spires: StoneSpires,
    karst: KarstCenotes,
    sites: Memo<(i32, i32), Option<Basin>>,
}

impl StarfallBasins {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            spires: StoneSpires::new(seed, host),
            karst: KarstCenotes::new(seed, host),
            sites: Memo::new(256),
        }
    }

    pub fn basin(&self, gx: i32, gz: i32) -> Option<Basin> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Basin> {
        let salt = mix(
            self.seed
                ^ 0x5354_4152_4641_4C4C
                ^ mix((gx as i64).wrapping_mul(719_233) as u64)
                ^ mix((gz as i64).wrapping_mul(963_119) as u64),
        );
        // The unused south-east quadrant, apart from the layout and karst slots.
        let xx = gx as i64 * GRID as i64 + 8400 + bound(salt, 700);
        let zz = gz as i64 * GRID as i64 + 2900 + bound(salt >> 21, 700);
        if xx.abs() > 29_970_000 || zz.abs() > 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 950 + bound(salt >> 40, 251) as i32;
        // The Java centre check read the river-carved sample; the plain
        // geography has no rivers, so only the sea rules a site out here.
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.surface_y < yf(260.0) || centre.surface_y > yf(680.0) {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        let near = |ox: i32, oz: i32, limit: i32| ((ox - x) as f64).phypot((oz - z) as f64) < limit as f64;
        let reach = radius + 4200;
        for a in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
            for b in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
                if self.spires.basins().canyon().province(a, b).is_some_and(|p| near(p.x, p.z, reach)) {
                    return None;
                }
            }
        }
        let reach = radius + 2400;
        for a in cell(x - reach, spires::GRID)..=cell(x + reach, spires::GRID) {
            for b in cell(z - reach, spires::GRID)..=cell(z + reach, spires::GRID) {
                if self.spires.province(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 30)) {
                    return None;
                }
            }
        }
        let reach = radius + 2100;
        for a in cell(x - reach, basins::GRID)..=cell(x + reach, basins::GRID) {
            for b in cell(z - reach, basins::GRID)..=cell(z + reach, basins::GRID) {
                if self.spires.basins().basin(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 30)) {
                    return None;
                }
            }
        }
        if self.layout.cell(gx, gz).into_iter().flatten().any(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        // Karst shares this grid; its province of the same cell is the only one in reach.
        if self.karst.province(gx, gz).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        let angle = bound(salt >> 11, 6283) as f64 / 1000.0;
        let mut craters = [Crater { x, z, radius: 330 + bound(salt >> 30, 91) as i32, depth: 125 }; 6];
        for (i, crater) in craters.iter_mut().skip(1).enumerate() {
            let a = angle + i as f64 * PI * 2.0 / 5.0;
            let distance = radius as f64 * (0.48 + 0.07 * (i % 2) as f64);
            let i = i as u64;
            *crater = Crater {
                x: x + (a.pcos() * distance) as i32,
                z: z + (a.psin() * distance) as i32,
                radius: 95 + bound(mix(salt.wrapping_add(i * 17_713)), 66) as i32,
                depth: 35 + bound(mix(salt.wrapping_add(i * 991)), 28) as i32,
            };
        }
        Some(Basin { x, z, radius, base_y: centre.surface_y as i32, angle, salt, craters })
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Basin> {
        self.basin(cell(x, GRID), cell(z, GRID))
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| r.radial(x, z) < 0.94)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(r) = self.region(x, z) else { return s };
        let radial = r.radial(x, z);
        if radial >= 1.0 {
            return s;
        }
        let (u, v) = ((x - r.x) as f64, (z - r.z) as f64);
        let mut target = r.base_y as f64 + 18.0 * (u / 137.0).psin() * (v / 153.0).psin();
        let mut clearance = u.phypot(v) - 65.0;
        for c in &r.craters {
            let d = ((x - c.x) as f64).phypot((z - c.z) as f64) / c.radius as f64;
            clearance = clearance.min((d - 0.74) * c.radius as f64);
            if d < 1.0 {
                target -= c.depth as f64 * (1.0 - smooth(d)).ppow(0.85);
            }
            if d > 0.72 && d < 1.20 {
                target += 24.0 * ((d - 0.72) / 0.48 * PI).psin().powi(2);
            }
        }
        target += relief(r.salt, x, z, u, v, clearance);
        let blend = smooth((1.0 - radial) / 0.22) * (1.0 - smooth(s.riparian / 0.55));
        let y = s.floor_y + (target - s.floor_y) * blend;
        // Dry ground that keeps the river bookkeeping of the column under it.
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
        let r = self.region(x, z)?;
        let radial = r.radial(x, z);
        if radial >= 0.94 {
            return None;
        }
        Some(self.cover(&r, x, z))
    }

    /// The surface material of an owned column of province `r`.
    fn cover(&self, r: &Basin, x: i32, z: i32) -> u8 {
        if r.craters.iter().any(|c| ((x - c.x) as f64).phypot((z - c.z) as f64) < c.radius as f64 * 0.64) {
            return GLASS;
        }
        let seed = self.seed as i64;
        let patch = ((x as i64 + seed % 997) as f64 / 29.0).psin() * ((z as i64 - seed % 991) as f64 / 37.0).pcos();
        if r.radial(x, z) > 0.38 && patch > 0.15 { MOSS } else { REGOLITH }
    }

    /// The halo and star block at height `y` of a column (u along, w across
    /// the province axis), with `cy` the halo's centre height.
    fn halo(u: f64, w: f64, y: i32, cy: i32) -> Option<&'static str> {
        let v = (y - cy) as f64;
        // The star sits inside the ring and wins where they meet.
        if w.abs() <= 2.0 && u.abs() / 13.0 + v.abs() / 17.0 <= 1.0 {
            return Some(AMETHYST);
        }
        let d = (u * u + v * v).sqrt();
        let a = v.patan2(u);
        let gap = (a - 0.65).abs() < 0.24 || (a + 2.35).abs() < 0.18;
        (!gap && (42.0..=48.0).contains(&d)).then_some(HALO_GLASS)
    }
}

/// Java `EpicMysticalLandforms.relief` for the Starfall theme: rolling hills,
/// shoulders, grain and boulders relative to the authored surface, faded out
/// within 96 blocks of a landmark (`clearance` <= 0 at a crater's inner wall).
fn relief(salt: u64, x: i32, z: i32, u: f64, v: f64, clearance: f64) -> f64 {
    let phase = (salt & 1023) as f64 * (PI / 512.0);
    let hills = (u / 116.0 + phase).psin() * (v / 131.0 - phase).pcos();
    let shoulders = ((u + v) / 65.0 - phase).psin() * ((v - u) / 82.0).pcos();
    let grain = (u / 27.0 + phase).psin() * (v / 33.0).psin();
    let height = 32.0 * hills + 18.0 * shoulders.abs() + 5.0 * grain;
    smooth(clearance / 96.0) * (height + boulder(salt, x, z))
}

/// Java `EpicMysticalLandforms.boulder`: an embedded, irregular rock mass whose
/// envelope stays inside its 48-block cell.
fn boulder(salt: u64, x: i32, z: i32) -> f64 {
    let hash = mix(
        salt ^ 0x4D59_5354_4943_524F
            ^ (cell(x, 48) as i64).wrapping_mul(71_933) as u64
            ^ (cell(z, 48) as i64).wrapping_mul(39_317) as u64,
    );
    if hash & 3 == 0 {
        return 0.0;
    }
    let dx = x.rem_euclid(48) as f64 - 14.0 - ((hash >> 3) & 15) as f64;
    let dz = z.rem_euclid(48) as f64 - 14.0 - ((hash >> 11) & 15) as f64;
    if dx.abs() > 12.0 || dz.abs() > 12.0 {
        return 0.0;
    }
    let u = (dx + dz * 0.34) / (7 + ((hash >> 21) & 3)) as f64;
    let v = (dz - dx * 0.28) / (5 + ((hash >> 25) & 3)) as f64;
    let radius = u.abs().max(v.abs()) + 0.18 * u.abs().min(v.abs());
    (6 + ((hash >> 31) & 7)) as f64 * smooth(1.0 - radius)
}

/// Starfall impact glass (`super::super::blocks::regions`).
const HALO_GLASS: &str = "goudatry:starfall_glass";
const AMETHYST: &str = "minecraft:amethyst_block";
const EYEBLOSSOM: &str = "minecraft:closed_eyeblossom";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[HALO_GLASS, AMETHYST, EYEBLOSSOM];

impl super::Features for StarfallBasins {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.region(x, z) else { return };
        if r.radial(x, z) >= 0.90 {
            return;
        }
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        if w.abs() <= 4.0 && u.abs() <= 49.0 {
            // A vertical broken halo: its gaps are geometry, never particles.
            let cy = r.base_y + 100;
            let mut start = (floor + 1).max(cy - 49);
            let mut current: Option<&'static str> = None;
            for y in start..=cy + 50 {
                let block = if y <= cy + 49 { Self::halo(u, w, y, cy) } else { None };
                if block != current {
                    if let Some(b) = current {
                        run(out, start, y, b);
                    }
                    (start, current) = (y, block);
                }
            }
        }
        let grain = column_hash(self.seed, x, z);
        if bound(grain, 29) == 0 && self.cover(&r, x, z) == MOSS && !self.host.column(x as f64, z as f64).ocean {
            run(out, floor + 1, floor + 2, EYEBLOSSOM);
        }
        // Sparse, faceted amethyst ejecta anchored to the ground.
        for gx in (x - 5).div_euclid(64)..=(x + 5).div_euclid(64) {
            for gz in (z - 5).div_euclid(64)..=(z + 5).div_euclid(64) {
                let h = mix(self.seed ^ 0x5354_4152_4348_4950 ^ mix(wmul(gx, 7193)) ^ mix(wmul(gz, 9931)));
                if bound(h, 5) != 0 {
                    continue;
                }
                let tx = gx * 64 + 12 + bound(h, 40) as i32;
                let tz = gz * 64 + 12 + bound(h >> 24, 40) as i32;
                let (ex, ez) = ((x - tx) as f64, (z - tz) as f64);
                let d = (ex * ex + ez * ez).sqrt();
                if d > 4.0 || !self.owns(tx, tz) {
                    continue;
                }
                let s = plain(&self.host, tx, tz);
                if s.ocean() {
                    continue;
                }
                let root = floor_top(&self.reshape(s, tx, tz)) - 1;
                let high = root + 2 + ((4.0 - d) * 2.0) as i32;
                if high > floor {
                    run(out, floor.max(root - 5), high, AMETHYST);
                }
            }
        }
    }
}
