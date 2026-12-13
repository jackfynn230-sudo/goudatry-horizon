//! Karst Cenotes: seeded limestone provinces with broad karst ridges, steep
//! collapse bowls and enclosed spring-water cenotes (Java `EpicKarstCenotes`).
//!
//! Provinces sit on a 12,288-block grid, offset diagonally from the other
//! regions (centre 2,850-3,499 blocks into the cell along x, 8,150-8,799 along
//! z). Every cell is a candidate; a site is kept when its centre is dry land
//! between Y 794 and 1,254 (old 190 and 650) in a warm (temperature > 0.43), wet (moisture > 0.43)
//! climate, and none of the eight rim points one radius away is sea. Each is an
//! ellipse 1,350-1,699 blocks in radius (squashed to 94% across z) that owns
//! columns out to 94% of that ellipse and fades into the land over its outer 22%.
//!
//! Inside, the land rises about 52 blocks, rolled by +/-39-block folds and cut
//! into sharp limestone ribs up to 147 blocks high. Three cenotes sit at fixed
//! offsets about 380-430 blocks from the centre, turned by the province's seeded
//! angle: collapse bowls 110-155 blocks in radius and up to 164 blocks deep. Each
//! holds a pool at most 34 blocks deep whose surface stays 7 blocks under the
//! lowest point of the bowl's shoreline; a bowl that can't hold 8 blocks of
//! water stays a dry sinkhole. Pools fill only the inner 72% of a bowl.
//!
//! **Decoration** (`details`; the pools are part of the column, so nothing
//! here needs `solids` or `voids`). Mossy and clay ground over the waterline
//! carries ferns (one column in 5) and moss carpet (one in 17) in the cenote
//! gardens, short grass (one in 41) and moss carpet (one in 101) elsewhere.
//! Trees take one seeded spot per 64-block cell on gentle ground (slope up to
//! 1.15) outside the collapse bowls, rooted at least 5 blocks over the pool:
//! within the cenote gardens (0.62-1.12 of a bowl's radius) every spot is a
//! low azalea grove, an oak trunk 15-21 blocks tall sunk 8 blocks into the
//! ground under a flattened azalea-leaf dome 11.5 blocks in radius; on the open
//! limestone one spot in 13 is a wind-bent cliff spruce 17-27 blocks tall,
//! its bole drifting 2 blocks downwind with height, with buried roots, ragged
//! tiered leaf whorls on the lee side from a third of its height up and short
//! dead-wood spurs at each whorl.

use super::super::climate::Climate;
use super::super::density::floor_top;
use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::fungal::{column_hash, plain, run, wmul};
use super::{bound, cell, dry, key, smooth, wet, Band};

pub const GRID: i32 = 12_288;
/// `rock`: exposed banded limestone (stone, diorite, calcite);
/// `moss`: mossy sheltered benches and garden lips (moss over dirt);
/// `silt`: clay-bottomed collapse bowls.
pub const MATERIALS: &[&str] = &["rock", "moss", "silt"];
const ROCK: u8 = 0;
const MOSS: u8 = 1;
const SILT: u8 = 2;

/// Deepest collapse of a cenote bowl, in blocks.
const COLLAPSE: f64 = 164.0;

#[derive(Clone, Copy, Debug)]
pub struct Cenote {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    /// Highest water block of the pool; below the bowl's bottom when dry.
    pub water_y: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Province {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub salt: u64,
    pub angle: f64,
    pub cenotes: [Cenote; 3],
}

/// A tree rooted on the ground's top block `root`: an azalea grove or,
/// when `pine`, a cliff spruce.
#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub x: i32,
    pub z: i32,
    pub root: i32,
    pub height: i32,
    pub pine: bool,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub province: Province,
    /// Height added to the land.
    pub delta: f64,
    /// Depth of the cenote collapse here (0 outside every bowl).
    pub collapse: f64,
    pub slope: f64,
}

pub struct KarstCenotes {
    seed: u64,
    host: Geography,
    climate: Climate,
    sites: Memo<(i32, i32), Option<Province>>,
    trees: Memo<(i32, i32), Option<Tree>>,
}

impl KarstCenotes {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, climate: Climate::new(seed), sites: Memo::new(256), trees: Memo::new(1024) }
    }

    pub fn province(&self, gx: i32, gz: i32) -> Option<Province> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Province> {
        let salt = mix(
            self.seed
                ^ 0x4B41_5253_5443_454E
                ^ mix((gx as i64).wrapping_mul(863_119) as u64)
                ^ mix((gz as i64).wrapping_mul(519_349) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 2850 + bound(salt, 650);
        let zz = gz as i64 * GRID as i64 + 8150 + bound(salt >> 23, 650);
        if xx.abs() >= 29_970_000 || zz.abs() >= 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 1350 + bound(salt >> 39, 350) as i32;
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean
            || centre.water_depth() > 0.0
            || centre.surface_y <= yf(190.0)
            || centre.surface_y >= yf(650.0)
            || self.climate.temperature(x as f64, z as f64) <= 0.43
            || self.climate.moisture(x as f64, z as f64) <= 0.43
        {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        let angle = bound(salt >> 11, 6283) as f64 / 1000.0;
        let (co, si) = (angle.pcos(), angle.psin());
        const OFFSETS: [(f64, f64); 3] = [(-350.0, -160.0), (300.0, 270.0), (55.0, -420.0)];
        let mut cenotes = [Cenote { x, z, radius: 0, water_y: i32::MIN }; 3];
        for (i, (u, w)) in OFFSETS.into_iter().enumerate() {
            cenotes[i] = Cenote {
                x: x + round(u * co - w * si),
                z: z + round(u * si + w * co),
                radius: 110 + bound(mix(salt ^ (i as u64 + 1) * 30_011), 46) as i32,
                // The pool height waits until the whole finished basin exists.
                water_y: i32::MIN,
            };
        }
        let provisional = Province { x, z, radius, salt, angle, cenotes };
        let mut pools = cenotes;
        for pool in &mut pools {
            let bottom = self.projected_floor(&provisional, pool.x, pool.z);
            // Sample the whole shoreline, not just the centre: a sloping or
            // open bowl stays dry rather than holding a cylinder of water.
            let mut lowest_rim = i32::MAX;
            for fraction in [0.60, 0.72, 0.84, 0.96] {
                for step in 0..48 {
                    let a = step as f64 * (std::f64::consts::PI * 2.0 / 48.0);
                    let px = pool.x + round(a.pcos() * pool.radius as f64 * fraction);
                    let pz = pool.z + round(a.psin() * pool.radius as f64 * fraction);
                    lowest_rim = lowest_rim.min(self.projected_floor(&provisional, px, pz));
                }
            }
            let mut water_y = (bottom + 34).min(lowest_rim - 7);
            // Less than eight blocks of enclosed depth is a dry sinkhole.
            if water_y < bottom + 8 {
                water_y = bottom - 1;
            }
            pool.water_y = water_y;
        }
        Some(Province { x, z, radius, salt, angle, cenotes: pools })
    }

    pub fn at(&self, x: i32, z: i32) -> Option<Province> {
        self.province(cell(x, GRID), cell(z, GRID))
    }

    /// Elliptical distance from the province centre: 1 at its edge.
    pub fn radial(p: &Province, x: i32, z: i32) -> f64 {
        ((x - p.x) as f64 / p.radius as f64).phypot((z - p.z) as f64 / (p.radius as f64 * 0.94))
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|p| Self::radial(&p, x, z) < 0.94)
    }

    /// The cenote whose bowl (out to 112% of its radius) holds (x, z).
    pub fn nearest_cenote(&self, x: i32, z: i32) -> Option<Cenote> {
        let p = self.at(x, z)?;
        let mut nearest = None;
        let mut distance = f64::INFINITY;
        for c in p.cenotes {
            let d = relative(&c, x, z);
            if d < distance {
                distance = d;
                nearest = Some(c);
            }
        }
        if distance < 1.12 { nearest } else { None }
    }

    /// The finished land height near a cenote, estimated on the plain geography
    /// so site construction never re-enters the site table.
    fn projected_floor(&self, p: &Province, x: i32, z: i32) -> i32 {
        let s = self.host.column(x as f64, z as f64);
        if s.ocean || s.water_depth() > 0.0 {
            return i32::MIN / 8;
        }
        (s.surface_y + shape(p, x, z).0).floor() as i32
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let p = self.at(x, z)?;
        if Self::radial(&p, x, z) >= 1.0 {
            return None;
        }
        let (delta, collapse) = shape(&p, x, z);
        let slope = (shape(&p, x + 2, z).0 - delta).abs().max((shape(&p, x, z + 2).0 - delta).abs()) / 2.0;
        Some(Profile { province: p, delta, collapse, slope })
    }

    /// The cenote pool over (x, z), if any: the inner 72% of a wet bowl whose
    /// floor `floor` lies under the pool's top water block.
    fn pool(&self, x: i32, z: i32, floor: i32) -> Option<Cenote> {
        let c = self.nearest_cenote(x, z)?;
        let d = ((x - c.x) as f64).phypot((z - c.z) as f64);
        (d < c.radius as f64 * 0.72 && floor < c.water_y).then_some(c)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let fade = 1.0 - smooth(s.riparian / 0.40);
        let y = s.floor_y + p.delta * fade;
        let mut out = match self.pool(x, z, y.floor() as i32) {
            // Water fills y < water_y, so the pool's top block sits at water_y.
            Some(c) => wet(&s, y, c.water_y as f64 + 1.0, 0.0, true, s.sediment, 0.0),
            None => {
                let mut out = dry(&s, y);
                out.sediment = s.sediment;
                out
            }
        };
        out.ravine = p.collapse / COLLAPSE;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        // The Java chain asked only dry land columns; its cenote pools were a
        // decoration over dry ground, so a pool floor still counts as dry here.
        if s.ocean() || (s.water_depth() > 0.0 && self.pool(x, z, s.floor_y.floor() as i32).is_none()) {
            return None;
        }
        if !self.owns(x, z) {
            return None;
        }
        let p = self.profile(x, z)?;
        Some(self.cover(&p, x, z))
    }

    /// The surface material of an owned column with profile `p`.
    fn cover(&self, p: &Profile, x: i32, z: i32) -> u8 {
        // Verdant garden lips surround clay-bottomed collapse bowls; far karst
        // is exposed pale limestone with narrow mossy sheltered benches.
        if let Some(c) = self.nearest_cenote(x, z) {
            if relative(&c, x, z) < 1.15 {
                if p.collapse > 25.0 {
                    return SILT;
                }
                return if p.slope > 1.35 { ROCK } else { MOSS };
            }
        }
        let exposed = ((x as i64 + (self.seed % 997) as i64) as f64 / 48.0).psin()
            * ((z as i64 - (self.seed % 991) as i64) as f64 / 62.0).pcos();
        if p.slope > 0.54 || exposed > -0.16 { ROCK } else { MOSS }
    }

    /// The top block of this region's ground at (x, z) over the plain
    /// geography (Java `floor(x, z)`).
    fn ground(&self, x: i32, z: i32) -> i32 {
        floor_top(&self.reshape(plain(&self.host, x, z), x, z)) - 1
    }

    /// The seeded salt and spot of the tree of 64-block cell (gx, gz).
    fn tree_spot(&self, gx: i32, gz: i32) -> (u64, i32, i32) {
        let a = mix(self.seed ^ 0x4B41_5253_544C_4541 ^ mix(wmul(gx, 7193)) ^ mix(wmul(gz, 9931)));
        (a, gx * 64 + 12 + bound(a, 41) as i32, gz * 64 + 12 + bound(a >> 27, 41) as i32)
    }

    /// The tree of 64-block cell (gx, gz), if its spot grows one.
    pub fn tree(&self, gx: i32, gz: i32) -> Option<Tree> {
        self.trees.get_or_compute(key(gx, gz), || {
            let (a, x, z) = self.tree_spot(gx, gz);
            if !self.owns(x, z) {
                return None;
            }
            let p = self.profile(x, z)?;
            if p.slope > 1.15 || p.collapse > 20.0 {
                return None;
            }
            let root = self.ground(x, z);
            let hole = self.nearest_cenote(x, z);
            let dist = hole.map_or(99.0, |c| relative(&c, x, z));
            let grove = (0.62..1.22).contains(&dist);
            if !grove && bound(a, 13) != 0 {
                return None;
            }
            if hole.is_some_and(|c| root < c.water_y + 5) {
                return None;
            }
            let pine = !grove;
            let height = if pine { 17 + bound(a >> 41, 11) } else { 15 + bound(a >> 41, 7) } as i32;
            Some(Tree { x, z, root, height, pine, salt: a })
        })
    }

    /// An azalea grove in column (x, z), `d` from its trunk.
    fn grove(t: &Tree, d: f64, floor: i32, out: &mut Vec<Band>) {
        let crown = t.root + t.height;
        if d <= 1.6 {
            // The trunk sinks into the actual ground, never floats over it.
            run(out, floor.min(t.root) - 8, crown + 1, OAK_LOG);
        }
        let canopy = (1.0 - d / 12.0).max(0.0).ppow(0.45);
        let low = crown - 5 + (4.0 * (1.0 - canopy)) as i32;
        let high = crown + 4 - (2.0 * (1.0 - canopy)) as i32;
        if d <= 11.5 {
            run(out, (floor + 1).max(low), high + 1, AZALEA_LEAVES);
        }
    }

    /// A wind-bent cliff spruce in column (x, z).
    fn pine(t: &Tree, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let a = t.salt;
        let wind_x = if a & 1 == 0 { 1 } else { -1 };
        let wind_z = if a & 2 == 0 { 1 } else { -1 };
        let first = (t.root.min(floor) - 12).max(floor - 12);
        for y in first..=t.root + t.height {
            let rise = (y - t.root).max(0);
            let drift = if rise > t.height * 2 / 3 {
                2
            } else if rise > t.height / 3 {
                1
            } else {
                0
            };
            let (cx, cz) = (t.x + wind_x * drift, t.z + (wind_z * drift) / 2);
            let (sx, sz) = ((x - cx) as f64, (z - cz) as f64);
            let stem = (sx * sx + sz * sz).sqrt();
            if stem <= 0.9 + if rise < 3 { 0.7 } else { 0.0 } {
                run(out, y, y + 1, SPRUCE_LOG);
            }
            if rise < t.height / 3 || rise >= t.height + 2 || y <= floor {
                continue;
            }
            // Leaves sit in connected, lopsided whorls at the branch heights.
            let tier = rise.rem_euclid(4);
            let terrace = rise.div_euclid(4);
            let mut span = 7.4 - 0.32 * terrace as f64;
            if tier == 0 {
                span += 0.6;
            }
            if tier == 3 {
                span -= 2.6;
            }
            let lee = 1.5 + 1.6 * (terrace as f64 * 2.3 + a as i64 as f64 * 0.000_001).psin();
            let dx = sx - wind_x as f64 * lee;
            let dz = (sz - wind_z as f64 * 0.65) * 1.22;
            let reach = (dx * dx + dz * dz).sqrt();
            let grain = mix(a ^ wmul(x, 19_349_663) ^ wmul(z, 73_856_093) ^ wmul(y, 83_492_791));
            let ragged = (grain & 7) as f64 * 0.19;
            if reach < span - ragged && bound(grain, 13) != 0 {
                run(out, y, y + 1, SPRUCE_LEAVES);
            }
            // Dead-wood spurs join the bole to the widest lee-side branches.
            if tier == 0 && stem < 4.2 && (x - cx) * wind_x >= 0 && (z - cz).abs() <= 1 {
                run(out, y, y + 1, SPRUCE_SPUR);
            }
        }
    }
}

/// Java `Math.round` for the site offsets.
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Distance from a cenote's centre in units of its radius.
fn relative(c: &Cenote, x: i32, z: i32) -> f64 {
    ((x - c.x) as f64).phypot((z - c.z) as f64) / c.radius as f64
}

/// The province's height change at (x, z), and the cenote collapse depth there.
fn shape(p: &Province, x: i32, z: i32) -> (f64, f64) {
    let (dx, dz) = ((x - p.x) as f64, (z - p.z) as f64);
    let (co, si) = (p.angle.pcos(), p.angle.psin());
    let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
    let fade = smooth((1.0 - KarstCenotes::radial(p, x, z)) / 0.22);
    // Karst plateaus carry high, sharp limestone ribs rather than grassy hills.
    let folds = 39.0 * (u / 144.0).psin() * (w / 196.0).pcos();
    let ribs = 147.0
        * (((u + 23.0 * (w / 140.0).psin()) / 97.0).psin() * ((w - 19.0 * (u / 155.0).psin()) / 133.0).pcos())
            .max(0.0)
            .powi(5);
    let mut collapse: f64 = 0.0;
    for c in &p.cenotes {
        let d = relative(c, x, z);
        if d < 1.0 {
            collapse = collapse.max(COLLAPSE * (1.0 - smooth(d)).ppow(1.28));
        }
    }
    ((52.0 + folds + ribs - collapse) * fade, collapse)
}

const FERN: &str = "minecraft:fern";
const SHORT_GRASS: &str = "minecraft:short_grass";
const MOSS_CARPET: &str = "minecraft:moss_carpet";
const OAK_LOG: &str = "minecraft:oak_log[axis=y]";
const AZALEA_LEAVES: &str = "minecraft:azalea_leaves[persistent=true]";
const SPRUCE_LOG: &str = "minecraft:spruce_log[axis=y]";
const SPRUCE_SPUR: &str = "minecraft:spruce_log[axis=x]";
const SPRUCE_LEAVES: &str = "minecraft:spruce_leaves[persistent=true]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] =
    &[FERN, SHORT_GRASS, MOSS_CARPET, OAK_LOG, AZALEA_LEAVES, SPRUCE_LOG, SPRUCE_SPUR, SPRUCE_LEAVES];

impl super::Features for KarstCenotes {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if !self.owns(x, z) {
            return;
        }
        let Some(p) = self.profile(x, z) else { return };
        let hole = self.nearest_cenote(x, z);
        let h = column_hash(self.seed, x, z);
        let mat = self.cover(&p, x, z);
        let garden = hole.is_some_and(|c| relative(&c, x, z) < 1.2);
        if (mat == MOSS || mat == SILT) && hole.is_none_or(|c| floor >= c.water_y + 2) {
            if bound(h, if garden { 5 } else { 41 }) == 0 {
                run(out, floor + 1, floor + 2, if garden { FERN } else { SHORT_GRASS });
            }
            if bound(h, if garden { 17 } else { 101 }) == 0 {
                run(out, floor + 1, floor + 2, MOSS_CARPET);
            }
        }
        for gx in (x - 13).div_euclid(64)..=(x + 13).div_euclid(64) {
            for gz in (z - 13).div_euclid(64)..=(z + 13).div_euclid(64) {
                let (_, tx, tz) = self.tree_spot(gx, gz);
                let (dx, dz) = ((x - tx) as f64, (z - tz) as f64);
                let d = (dx * dx + dz * dz).sqrt();
                if d > 12.0 {
                    continue;
                }
                let Some(t) = self.tree(gx, gz) else { continue };
                if floor >= t.root + t.height + 6 {
                    continue;
                }
                if t.pine {
                    Self::pine(&t, x, z, floor, out);
                } else {
                    Self::grove(&t, d, floor, out);
                }
            }
        }
    }
}
