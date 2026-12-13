//! Thunderroot Escarpment: a weathered rock ridge with a sloping spine trail,
//! stepped side shelves, three sheltered landings and two stone-lipped catch
//! basins (Java `EpicThunderroot`).
//!
//! Ridges sit on a 4,096-block grid, two cells in five, with up to five site
//! attempts per cell, each 590 blocks or more inside the cell's edges. A site
//! needs dry land with its centre between Y 759 and 1,194 (old 155 and 590), no sea under the ridge
//! (sampled every 104 x 72 blocks inside 1.04 of the ellipse) or under its
//! trail and landings, and no earlier region (Moonwake back to the Grand
//! Canyon) on the ridge samples. Each ridge is an ellipse 836 blocks long and
//! 354 wide along a seeded cardinal axis. It reshapes columns inside the
//! ellipse, fades into the land over its outer 25% and away from riparian
//! banks, and owns the surface inside 94% of it (96% for the biome).
//!
//! The spine trail wanders up to 12 blocks off the axis and climbs one block in
//! nine along it with an 8-block swell (about 93 blocks end to end). Off the
//! trail the ground falls in three shelves (14 blocks from 12 to 23 blocks out,
//! 18 from 32 to 50, 12 from 81 to 115), with 9-block shoulders rolling across
//! them. Three landings (at -166, 0 and +166 along the axis, on seeded sides,
//! centred 15 blocks off the spine) are 17 by 11 block yards levelled to the
//! trail height, blended over 7 more blocks. Two circular catch basins (at
//! -98 and +94, 48 blocks off the spine on the side away from the landing)
//! hold water 32 blocks under the trail height: radius 8, floor 1 to 5 blocks
//! under the water, a stone lip 2 blocks above it out to radius 11, faded out
//! by radius 15.
//!
//! Surfaces: a tuff trail within 3 blocks of the spine, copper ore scattered
//! through the near shelves, grass and moss bands on the outer slopes, basalt
//! elsewhere and clay under the basins.
//!
//! **Decoration** (`details`, Java `details`), inside 88% of the ellipse on dry
//! ground. Each landing holds a spruce shelter whose footprint matches the
//! levelled yard, 11 blocks along the trail and 10 to 20 blocks off the spine:
//! a spruce plank roof 4 blocks over the trail height, stripped spruce log
//! walls 3 high along the back and both ends, posts at the front corners, and
//! an oxidized copper block under a lightning rod at the back of the roof. It
//! stands only where the ground is within a block of the trail height. Away
//! from the landings and 8 or more blocks off the trail, one rock spot per
//! 23-block cell (seeded within its cell) is a smooth-basalt standing stone, a
//! rounded tor up to 5 blocks tall; one in seven holds a spruce log cross at
//! its heart, a 6-block stripped spruce post with upright spruce log stubs on
//! its four arms. Ferns grow on the grassy outer bands, one column in 17. The basins'
//! water holds none of it. The thunderstorm over the storm core (`storm_core`,
//! Java `CosmicBiomeEnvironmentService` TEMPEST) is a runtime feature, not
//! terrain.

use super::super::fmath::Portable;
use super::super::geography::{yf, Column, Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::{basins, canyon, cosmic, dunes, frontier, fungal, karst, moonwake, shattered, spires, starfall, storm_coast, thermal};
use super::{bound, cell, dry, key, smooth, wet, Band};

pub const GRID: i32 = 4096;
const HALF_LENGTH: i32 = 418;
const HALF_WIDTH: i32 = 177;
const STOPS: [i32; 3] = [-166, 0, 166];

/// `rock`: basalt; `trail`: tuff; `moss`: moss block; `copper`: copper ore;
/// `silt`: clay under water; `grass`: grass block.
pub const MATERIALS: &[&str] = &["rock", "trail", "moss", "copper", "silt", "grass"];
const ROCK: u8 = 0;
const TRAIL: u8 = 1;
const MOSS: u8 = 2;
const COPPER: u8 = 3;
const SILT: u8 = 4;
const GRASS: u8 = 5;

/// Java `Math.round` on a double.
#[inline]
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

#[derive(Clone, Copy, Debug)]
pub struct Ridge {
    pub x: i32,
    pub z: i32,
    pub elevation: i32,
    /// 0: +x, 1: +z, 2: -x, 3: -z.
    pub direction: i32,
    pub salt: u64,
}

impl Ridge {
    fn dx(&self) -> i32 {
        match self.direction {
            0 => 1,
            2 => -1,
            _ => 0,
        }
    }

    fn dz(&self) -> i32 {
        match self.direction {
            1 => 1,
            3 => -1,
            _ => 0,
        }
    }

    /// Distance along the axis.
    pub fn u(&self, px: i32, pz: i32) -> i32 {
        (px - self.x) * self.dx() + (pz - self.z) * self.dz()
    }

    /// Distance across the axis.
    pub fn v(&self, px: i32, pz: i32) -> i32 {
        (pz - self.z) * self.dx() - (px - self.x) * self.dz()
    }

    pub fn x_at(&self, u: i32, v: i32) -> i32 {
        self.x + self.dx() * u - self.dz() * v
    }

    pub fn z_at(&self, u: i32, v: i32) -> i32 {
        self.z + self.dz() * u + self.dx() * v
    }

    /// The trail's offset across the axis at `u`.
    pub fn spine(&self, u: i32) -> i32 {
        let u = u as f64;
        round(8.0 * (u / 54.0).psin() + 4.0 * (u / 29.0).psin())
    }

    /// The trail's ground height at `u`.
    pub fn path_height(&self, u: i32) -> i32 {
        self.elevation + cell(u, 9) + round(8.0 * (u as f64 / 66.0).psin())
    }

    /// The side (+1 or -1) of the landing at `stop`.
    pub fn shelter_side(&self, stop: i32) -> i32 {
        let bit = if stop == STOPS[0] { 5 } else { 8 };
        if (self.salt >> bit) & 1 == 0 { 1 } else { -1 }
    }
}

fn closest_stop(u: i32) -> i32 {
    STOPS[if u < -83 {
        0
    } else if u > 83 {
        2
    } else {
        1
    }]
}

fn normalized(u: i32, v: i32) -> f64 {
    (u as f64 / HALF_LENGTH as f64).phypot(v as f64 / HALF_WIDTH as f64)
}

/// A plain geography column as a dry (or sea) sample, for region checks that
/// read a sample.
fn plain(col: Column) -> Sample {
    Sample {
        base: col,
        floor_y: col.surface_y,
        water_y: if col.ocean { Some(SEA_LEVEL as f64) } else { None },
        river: 0.0,
        lake: false,
        sediment: 0.0,
        delta: false,
        riparian: 0.0,
        ravine: 0.0,
        falling_from: None,
    }
}

/// The regions a second-generation site keeps clear of: Java
/// `EpicResourceBiomes.surface(..., EpicMoonwake.VERSION)` naming a custom
/// biome (Moonwake back to the Grand Canyon).
pub struct EarlierRegions {
    canyon: canyon::GrandCanyon,
    basins: basins::PrimevalBasins,
    spires: spires::StoneSpires,
    thermal: thermal::ThermalTerraces,
    storm_coast: storm_coast::StormCoast,
    fungal: fungal::FungalChasms,
    dunes: dunes::DuneSeas,
    shattered: shattered::ShatteredHighlands,
    karst: karst::KarstCenotes,
    starfall: starfall::StarfallBasins,
    cosmic: cosmic::CosmicRegions,
    frontier: frontier::FrontierRegions,
    moonwake: moonwake::Moonwake,
}

impl EarlierRegions {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            canyon: canyon::GrandCanyon::new(seed, host),
            basins: basins::PrimevalBasins::new(seed, host),
            spires: spires::StoneSpires::new(seed, host),
            thermal: thermal::ThermalTerraces::new(seed, host),
            storm_coast: storm_coast::StormCoast::new(seed, host),
            fungal: fungal::FungalChasms::new(seed, host),
            dunes: dunes::DuneSeas::new(seed, host),
            shattered: shattered::ShatteredHighlands::new(seed, host),
            karst: karst::KarstCenotes::new(seed, host),
            starfall: starfall::StarfallBasins::new(seed, host),
            cosmic: cosmic::CosmicRegions::new(seed, host),
            frontier: frontier::FrontierRegions::new(seed, host),
            moonwake: moonwake::Moonwake::new(seed, host),
        }
    }

    /// Whether an earlier region claims the plain column `col` at (x, z). The
    /// regions without an `owns` check answer through `material` on the plain
    /// column.
    pub fn claims(&self, col: Column, x: i32, z: i32) -> bool {
        let s = plain(col);
        if self.moonwake.material(&s, x, z).is_some() || self.storm_coast.owns(x, z) {
            return true;
        }
        if col.ocean {
            return false;
        }
        self.frontier.material(&s, x, z).is_some()
            || self.cosmic.material(&s, x, z).is_some()
            || self.starfall.owns(x, z)
            || self.karst.owns(x, z)
            || self.shattered.owns(x, z)
            || self.dunes.owns(x, z)
            || self.fungal.owns(x, z)
            || self.thermal.owns(x, z)
            || self.spires.owns(x, z)
            || self.basins.owns(x, z)
            || self.canyon.owns(x, z)
    }
}

pub struct Thunderroot {
    seed: u64,
    host: Geography,
    earlier: EarlierRegions,
    sites: Memo<(i32, i32), Option<Ridge>>,
}

impl Thunderroot {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, earlier: EarlierRegions::new(seed, host), sites: Memo::new(256) }
    }

    /// The earlier regions this one keeps clear of.
    pub fn earlier(&self) -> &EarlierRegions {
        &self.earlier
    }

    pub fn ridge(&self, gx: i32, gz: i32) -> Option<Ridge> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Ridge> {
        let roll = mix(
            self.seed
                ^ (gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ 0x0054_4855_4E44_4552, // "THUNDER"
        );
        if bound(roll, 5) > 1 {
            return None;
        }
        for attempt in 0..5u64 {
            let site = mix(roll.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let lx = gx as i64 * GRID as i64 + 590 + bound(site, (GRID - 1180) as u64);
            let lz = gz as i64 * GRID as i64 + 590 + bound(site >> 18, (GRID - 1180) as u64);
            if lx.abs() > 29_990_000 || lz.abs() > 29_990_000 {
                continue;
            }
            let (x, z) = (lx as i32, lz as i32);
            let centre = self.host.column(x as f64, z as f64);
            if centre.ocean || centre.surface_y < yf(155.0) || centre.surface_y > yf(590.0) {
                continue;
            }
            let ridge = Ridge {
                x,
                z,
                elevation: centre.surface_y.floor() as i32,
                direction: ((site >> 39) & 3) as i32,
                salt: site,
            };
            if self.admitted(&ridge) {
                return Some(ridge);
            }
        }
        None
    }

    // The Java checks read the river-carved sample (no water, riparian <= 0.45
    // over the ridge, <= 0.015 under the trail and landings); the plain
    // geography has no rivers, so only the sea and earlier regions rule a site
    // out here.
    fn admitted(&self, r: &Ridge) -> bool {
        let mut along = -HALF_LENGTH;
        while along <= HALF_LENGTH {
            let mut across = -144;
            while across <= 144 {
                if normalized(along, across) <= 1.04 {
                    let (x, z) = (r.x_at(along, across), r.z_at(along, across));
                    let col = self.host.column(x as f64, z as f64);
                    if col.ocean || self.earlier.claims(col, x, z) {
                        return false;
                    }
                }
                across += 72;
            }
            along += 104;
        }
        // Keep the whole access corridor on dry ground.
        let mut u = -258;
        while u <= 247 {
            for offset in [-6, 0, 6] {
                if !self.dry_footing(r, u, r.spine(u) + offset) {
                    return false;
                }
            }
            u += 13;
        }
        for stop in STOPS {
            let side = r.shelter_side(stop);
            for u in [stop - 5, stop, stop + 5] {
                for v in [10, 15, 20] {
                    if !self.dry_footing(r, u, r.spine(stop) + v * side) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn dry_footing(&self, r: &Ridge, u: i32, v: i32) -> bool {
        !self.host.column(r.x_at(u, v) as f64, r.z_at(u, v) as f64).ocean
    }

    /// The ridge whose ellipse, scaled by `limit`, holds (x, z).
    pub fn at(&self, x: i32, z: i32, limit: f64) -> Option<Ridge> {
        self.ridge(cell(x, GRID), cell(z, GRID)).filter(|r| normalized(r.u(x, z), r.v(x, z)) < limit)
    }

    /// Whether the Thunderroot biome covers (x, z).
    pub fn biome_at(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.96).is_some()
    }

    /// The storm core: inside 78% of the ridge and within 80 blocks of the trail.
    pub fn storm_core(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.78).is_some_and(|r| (r.v(x, z) - r.spine(r.u(x, z))).abs() < 80)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(r) = self.at(x, z, 1.0) else { return s };
        let (u, v) = (r.u(x, z), r.v(x, z));
        let fade = smooth((1.0 - normalized(u, v)) / 0.25) * (1.0 - smooth(s.riparian / 0.48));
        if fade <= 0.0 {
            return s;
        }

        let off_path = (v - r.spine(u)).abs() as f64;
        let shelf = 14.0 * smooth((off_path - 12.0) / 11.0)
            + 18.0 * smooth((off_path - 32.0) / 18.0)
            + 12.0 * smooth((off_path - 81.0) / 34.0);
        let shoulders = (u as f64 / 47.0 + v as f64 / 57.0).psin() * 9.0 * smooth((off_path - 10.0) / 28.0);
        let mut target = r.path_height(u) as f64 - shelf + shoulders;
        let stop = closest_stop(u);
        let relative_v = v - r.spine(stop) - r.shelter_side(stop) * 15;
        let yard = ((u - stop).abs() - 8).max(relative_v.abs() - 5);
        if yard < 7 {
            target += (r.path_height(stop) as f64 - target) * (1.0 - smooth(yard as f64 / 7.0));
        }
        let mut floor = s.floor_y + (target - s.floor_y) * fade;
        let mut water = floor;

        // Circular catch basins, separated from the trail by a raised stone lip.
        let pool_u = if u < 0 { -98 } else { 94 };
        let pool_v = r.spine(pool_u) - r.shelter_side(closest_stop(pool_u)) * 48;
        let bowl = ((u - pool_u) as f64).phypot((v - pool_v) as f64 * 1.14);
        if bowl < 15.0 && fade > 0.94 {
            let pool_y = r.path_height(pool_u) as f64 - 32.0;
            if bowl <= 8.0 {
                water = pool_y;
                floor = pool_y - 1.0 - 4.0 * smooth((8.0 - bowl) / 8.0);
            } else {
                let rim = floor.max(pool_y + 2.0);
                floor = if bowl <= 11.0 { rim } else { floor + (rim - floor) * (1.0 - smooth((bowl - 11.0) / 4.0)) };
                water = floor;
            }
        }
        let mut out = if water > floor {
            // Java's top water block was `water`; Rust water fills y < water_y.
            wet(&s, floor, water + 1.0, 0.0, true, s.sediment, s.riparian)
        } else {
            // Dry ground that keeps the river bookkeeping of the column under it.
            let mut out = dry(&s, floor);
            out.river = s.river;
            out.sediment = s.sediment;
            out.riparian = s.riparian;
            out
        };
        out.delta = s.delta;
        out.ravine = s.ravine;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        let r = self.at(x, z, 0.94)?;
        if s.ocean() {
            return None;
        }
        if s.water_depth() > 0.0 {
            return Some(SILT);
        }
        let (u, v) = (r.u(x, z), r.v(x, z));
        let side = (v - r.spine(u)).abs();
        if side <= 3 {
            return Some(TRAIL);
        }
        let scatter = mix(
            r.salt
                ^ (cell(u, 4) as i64).wrapping_mul(710_233) as u64
                ^ (cell(v, 4) as i64).wrapping_mul(293_471) as u64,
        );
        if side > 10 && side < 30 && bound(scatter, 17) == 0 {
            return Some(COPPER);
        }
        let band = (u as f64 / 36.0 + v as f64 / 19.0).psin();
        Some(if side > 16 && band > 0.74 {
            GRASS
        } else if side > 12 && band > 0.52 {
            MOSS
        } else {
            ROCK
        })
    }
}

const PLANKS: &str = "minecraft:spruce_planks";
const STRIPPED_LOG: &str = "minecraft:stripped_spruce_log[axis=y]";
const LOG: &str = "minecraft:spruce_log[axis=y]";
const OXIDIZED_COPPER: &str = "minecraft:oxidized_copper";
const LIGHTNING_ROD: &str = "minecraft:lightning_rod[facing=up]";
const SMOOTH_BASALT: &str = "minecraft:smooth_basalt";
const FERN: &str = "minecraft:fern";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[PLANKS, STRIPPED_LOG, LOG, OXIDIZED_COPPER, LIGHTNING_ROD, SMOOTH_BASALT, FERN];

/// Pushes Java's half-open run `[from, to)` as an inclusive band.
fn run(out: &mut Vec<Band>, from: i32, to: i32, block: &'static str) {
    if to > from {
        out.push(Band { from, to: to - 1, block });
    }
}

impl super::Features for Thunderroot {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.at(x, z, 0.88) else { return };
        let (u, v) = (r.u(x, z), r.v(x, z));
        // Java skips wet columns: here, the water of a catch basin.
        let pool_u = if u < 0 { -98 } else { 94 };
        let pool_v = r.spine(pool_u) - r.shelter_side(closest_stop(pool_u)) * 48;
        let bowl = ((u - pool_u) as f64).phypot((v - pool_v) as f64 * 1.14);
        if bowl <= 8.0 && smooth((1.0 - normalized(u, v)) / 0.25) > 0.94 {
            return;
        }

        let stop = closest_stop(u);
        let side = r.shelter_side(stop);
        let (a, b) = (u - stop, (v - r.spine(stop)) * side);
        if a.abs() <= 5 && (10..=20).contains(&b) {
            let base = r.path_height(stop);
            if (floor - base).abs() > 1 {
                return;
            }
            let back = b == 20 || a.abs() == 5;
            let post = (b == 10 || b == 19) && a.abs() == 4;
            if a == 0 && b == 19 {
                run(out, base + 4, base + 5, OXIDIZED_COPPER);
                run(out, base + 5, base + 6, LIGHTNING_ROD);
            } else if back || post {
                run(out, base + 1, base + 4, STRIPPED_LOG);
                run(out, base + 4, base + 5, PLANKS);
            } else {
                run(out, base + 4, base + 5, PLANKS);
            }
            return;
        }
        if (a.abs() <= 11 && (b - 15).abs() <= 11) || (v - r.spine(u)).abs() < 8 {
            return;
        }
        let (gu, gv) = (cell(u, 23), cell(v, 23));
        let knot = mix(
            r.salt ^ (gu as i64).wrapping_mul(8123) as u64 ^ (gv as i64).wrapping_mul(71_033) as u64,
        );
        let off_u = u - gu * 23 - 6 - bound(knot, 11) as i32;
        let off_v = v - gv * 23 - 6 - bound(knot >> 16, 11) as i32;
        let rock = (off_u as f64 * 0.8).phypot(off_v as f64);
        if rock >= 4.8 {
            let grassy = (u as f64 / 36.0 + v as f64 / 19.0).psin() > 0.78;
            let roll = knot ^ (u as i64).wrapping_mul(71_933) as u64 ^ (v as i64).wrapping_mul(39_317) as u64;
            if (v - r.spine(u)).abs() > 16 && grassy && bound(roll, 17) == 0 {
                run(out, floor + 1, floor + 2, FERN);
            }
            return;
        }
        let cross = bound(knot, 7) == 0;
        if cross && off_u == 0 && off_v == 0 {
            run(out, floor + 1, floor + 7, STRIPPED_LOG);
        } else if cross && rock < 3.0 && (off_u == 0 || off_v == 0) {
            run(out, floor + 1, floor + 2, LOG);
        } else {
            run(out, floor + 1, floor + 2 + ((4.8 - rock) * 0.86) as i32, SMOOTH_BASALT);
        }
    }
}
