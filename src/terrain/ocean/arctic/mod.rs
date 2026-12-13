//! Sea ice: the Colossal Arctic's giant icebergs, ice caves, flooded vaults,
//! fractured shelf and crown accents, and the vanilla-shaped icebergs of the
//! frozen oceans (Java `EpicArcticGiantField/Native`, `EpicArcticIceCaves`,
//! `EpicPolarIceVaults`, `EpicArcticShelfField`, `EpicArcticAccents`,
//! `EpicIcebergField/Native`, `EpicIcebergShape`).
//!
//! - [`giants`]: families of giant bergs on a 264-block grid in the Colossal
//!   Arctic, each a giant up to 285 blocks high and 125 in radius ringed by
//!   medium bergs and small shards, with arches, galleries, skyline crevasses
//!   and blue-lined flooded keel rooms in the largest;
//! - [`shelf`]: the fractured shelf, coast pack and floes between them;
//! - [`accents`]: snow drifts and pressure ridges on the berg crowns;
//! - [`bergs`] and [`shape`]: complete vanilla icebergs on 48-block cells in the
//!   frozen oceans (they replace vanilla's `iceberg_packed` and `iceberg_blue`).
//!
//! **Where.** The Colossal Arctic is the province biome `colossal_arctic`
//! (`biomes::Family::ColossalArctic`): cold seas (temperature under 0.38) at
//! least 28 deep where a 5,200-block province field is over 0.41, or over 0.18
//! in frozen seas (under 0.18). [`Province`] repeats that test per column
//! (`biomes::ocean_biome`), as Java's fields checked the column's biome. Giant
//! families and their satellites stand only on Colossal Arctic columns at
//! least 22 deep, the shelf on Colossal Arctic columns at least 8 deep; their
//! hulls then reach wherever their shapes do. Small bergs need their whole
//! footprint on frozen ocean (`frozen_ocean`, `deep_frozen_ocean`) at least 18
//! deep.
//!
//! **How.** Ice is never `solids` (the surface rules would dress it as rock):
//! every berg, slab and accent is a `details` band of exact blocks, written
//! over the sea and air above the column's sea bed and never into it. Hull
//! openings are left out of the bands, so the air or sea already there fills
//! them: every arch, gallery and crevasse lies above the water and every
//! vault below it. Java's `y <= SEA_LEVEL` water is one block higher than ours
//! (our top water block is `SEA_LEVEL - 1`), so [`SEA`], the Java sea level,
//! is our top water block: the bergs meet the water exactly as in Java.
//!
//! Where shapes meet: the tallest giant wins a column; the shelf fills only
//! water, air and sea ice (never a giant's packed, blue or snow ice); small
//! bergs win over both, as in Java, where they were placed first.
//!
//! **Speed.** Families and small bergs are memoised by cell; the decoration
//! engine asks for a whole chunk's columns in a row on one thread, so the bergs
//! that reach the chunk, its small bergs and its accent scene are found once
//! per chunk (`flora::giants::per_chunk`). A column then checks that short list.
//! Chunks well away from cold seas skip the shelf, accents and small bergs.
//!
//! **Left out.** `EpicArcticGlacialField/Native` (crevasses, seracs and arches
//! in kilometre-scale glacier ice) only ever served the floating ice
//! continents (`EpicArcticContinents`, `EpicArcticFloatingField`), which Java
//! switched off: the native pass was never called and its far-terrain overlay
//! was never applied, so it placed nothing. The Colossal Arctic is open sea
//! with berg archipelagos.
//!
//! Every function is pure in seed and position; caches only save time.


pub mod accents;
pub mod bergs;
pub mod giants;
pub mod jrandom;
pub mod shape;
pub mod shelf;

use std::sync::Arc;

use crate::terrain::climate::Climate;
use crate::terrain::flora::giants::per_chunk;
use crate::terrain::geography::{Geography, SEA_LEVEL};
use crate::terrain::landforms::{Band, Features};
use crate::terrain::noise::{field01, salt};

use accents::Cell;
use bergs::Berg;
use giants::Giant;

/// Java's sea level: our top water block.
pub const SEA: i32 = SEA_LEVEL - 1;

/// `biomes`' cold-sea thresholds: frozen under `COLD`, cold under `CHILLY`.
const COLD: f64 = 0.18;
const CHILLY: f64 = 0.38;
/// `biomes`' Colossal Arctic province salt ("ARCTIC15").
const ARCTIC: u64 = 0x4152_4354_4943_3135;
/// `geography`'s coast: continentalness below this is sea.
const COAST: f64 = 0.090;
/// Chunks whose centre is this much warmer than a threshold skip what needs it.
const MARGIN: f64 = 0.03;

const PACKED: &str = "minecraft:packed_ice";
const BLUE: &str = "minecraft:blue_ice";
const SEA_ICE: &str = "minecraft:ice";
const SNOW: &str = "minecraft:snow_block";
const AIR: &str = "minecraft:air";

/// Every block `details` may name.
pub const DECOR_BLOCKS: &[&str] = &[PACKED, BLUE, SEA_ICE, SNOW, AIR];

/// Java `unit`: the top 53 bits of `h` in [0, 1).
#[inline]
pub(crate) fn unit(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// What a segment of a berg or slab holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ice {
    Packed,
    Blue,
    /// `minecraft:ice`.
    Sea,
    Snow,
    /// An opening above the water.
    Air,
    /// A flooded room.
    Water,
}

impl Ice {
    /// Whether this is ice or snow (placed), not an opening.
    pub fn solid(self) -> bool {
        !matches!(self, Ice::Air | Ice::Water)
    }

    /// The block of a placed segment.
    pub fn block(self) -> &'static str {
        match self {
            Ice::Packed => PACKED,
            Ice::Blue => BLUE,
            Ice::Sea => SEA_ICE,
            Ice::Snow => SNOW,
            Ice::Air | Ice::Water => AIR,
        }
    }
}

/// A segment of a column, `from..to` (`to` exclusive, as in Java).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    pub from: i32,
    pub to: i32,
    pub ice: Ice,
}

impl Seg {
    pub const EMPTY: Seg = Seg { from: 0, to: 0, ice: Ice::Air };
}

/// The sea's biome class, as far as the ice cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sea {
    /// `colossal_arctic`.
    Arctic,
    /// `frozen_ocean` or `deep_frozen_ocean`.
    Frozen,
    Other,
}

/// One sea column of the plain geography.
#[derive(Clone, Copy, Debug)]
pub struct SeaColumn {
    /// Top solid block.
    pub floor: i32,
    pub sea: Sea,
    pub arctic: bool,
}

/// The sea biome test of `biomes::ocean_biome`, per column.
#[derive(Clone, Copy, Debug)]
pub struct Province {
    host: Geography,
    climate: Climate,
    arctic: u64,
}

impl Province {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { host, climate: Climate::new(seed), arctic: salt(seed, ARCTIC) }
    }

    /// The class of a sea column at (x, z) with `depth` blocks of water (the
    /// biome source's `water_depth`).
    fn class(&self, x: f64, z: f64, depth: f64) -> Sea {
        let t = self.climate.temperature(x, z);
        if t < CHILLY && depth >= 28.0 {
            let threshold = if t < COLD { 0.18 } else { 0.41 };
            if field01(self.arctic, x, z, 5200.0) > threshold {
                return Sea::Arctic;
            }
        }
        if t < COLD { Sea::Frozen } else { Sea::Other }
    }

    /// The plain geography's sea column at (x, z); `None` on land.
    pub fn column(&self, x: i32, z: i32) -> Option<SeaColumn> {
        let (xf, zf) = (x as f64, z as f64);
        let c = self.host.column(xf, zf);
        if !c.ocean {
            return None;
        }
        let floor = c.surface_y.ceil() as i32 - 1;
        let sea = self.class(xf, zf, (SEA_LEVEL as f64 - c.surface_y.floor()).max(0.0));
        Some(SeaColumn { floor, sea, arctic: sea == Sea::Arctic })
    }

    /// The class of the finished column at (x, z) whose top solid block is
    /// `floor`, or `None` on land.
    pub fn at(&self, x: i32, z: i32, floor: i32) -> Option<Sea> {
        let (xf, zf) = (x as f64, z as f64);
        if self.host.continentalness(xf, zf) >= COAST {
            return None;
        }
        Some(self.class(xf, zf, (SEA_LEVEL - floor).max(0) as f64))
    }

    /// Temperature at (x, z), for the chunk prefilter.
    fn temperature(&self, x: i32, z: i32) -> f64 {
        self.climate.temperature(x as f64, z as f64)
    }
}

/// What one chunk needs, found once.
struct Chunk {
    /// The giant bergs that reach the chunk, in Java's search order.
    giants: Vec<Giant>,
    /// The chunk may hold Colossal Arctic columns (shelf).
    arctic: bool,
    /// Small bergs whose cells overlap the chunk.
    bergs: Vec<Arc<Berg>>,
    /// The chunk's accent scene.
    accents: Vec<Cell>,
}

/// Tag of the per-chunk memo ("ARCTICCH").
const TAG: u64 = 0x4152_4354_4943_4348;

/// The sea ice of one world, as a landform.
pub struct Arctic {
    seed: u64,
    province: Province,
    giants: giants::Giants,
    bergs: bergs::Bergs,
    shelf: shelf::Shelf,
}

impl Arctic {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            province: Province::new(seed, host),
            giants: giants::Giants::new(seed),
            bergs: bergs::Bergs::new(seed),
            shelf: shelf::Shelf::new(seed),
        }
    }

    fn chunk(&self, (x0, z0): (i32, i32)) -> Chunk {
        let giants = self.giants.near(&self.province, x0, z0, x0 + 15, z0 + 15);
        let t = self.province.temperature(x0 + 8, z0 + 8);
        let arctic = t < CHILLY + MARGIN;
        let mut bergs = Vec::new();
        if t < COLD + MARGIN {
            for cz in z0.div_euclid(bergs::GRID)..=(z0 + 15).div_euclid(bergs::GRID) {
                for cx in x0.div_euclid(bergs::GRID)..=(x0 + 15).div_euclid(bergs::GRID) {
                    bergs.extend(self.bergs.berg(&self.province, cx, cz));
                }
            }
        }
        let accents = if arctic && !giants.is_empty() { self.accents(&giants, x0, z0) } else { Vec::new() };
        Chunk { giants, arctic, bergs, accents }
    }

    /// Java `EpicArcticAccents.scenes` for the chunk at (x0, z0).
    fn accents(&self, giants: &[Giant], x0: i32, z0: i32) -> Vec<Cell> {
        let crown = |x: i32, z: i32| {
            if !self.province.column(x, z).is_some_and(|c| c.arctic) {
                return None;
            }
            let mut segs = Vec::new();
            giants::column(giants, x, z, &mut segs);
            segs.iter().rev().find(|s| accents::crown_block(s.ice, s.to)).map(|s| (s.to - 1, s.ice))
        };
        let free = |x: i32, z: i32, y: i32| {
            let Some(c) = self.province.column(x, z).filter(|c| c.arctic) else { return true };
            let mut shelf = Vec::new();
            self.shelf.column(x, z, c.floor, &mut shelf);
            !shelf.iter().any(|s| s.from <= y && y < s.to)
        };
        accents::scene(self.seed, x0 >> 4, z0 >> 4, crown, |x, y, z| free(x, z, y))
    }
}

/// Appends `from..to` (exclusive), less the runs `hard` (exclusive), to `out`
/// as inclusive bands of `block`.
fn minus(from: i32, to: i32, hard: &[Seg], block: &'static str, out: &mut Vec<Band>) {
    let mut start = from;
    for h in hard {
        if h.to <= start || h.from >= to {
            continue;
        }
        if h.from > start {
            out.push(Band { from: start, to: h.from - 1, block });
        }
        start = start.max(h.to);
    }
    if start < to {
        out.push(Band { from: start, to: to - 1, block });
    }
}

impl Features for Arctic {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let corner = (x.div_euclid(16) * 16, z.div_euclid(16) * 16);
        let chunk = per_chunk(TAG, self.seed, corner, || self.chunk(corner));
        let mut hull = Vec::new();

        // Giant bergs: the winning hull's ice, over the sea bed only.
        if !chunk.giants.is_empty() {
            giants::column(&chunk.giants, x, z, &mut hull);
            for s in hull.iter().filter(|s| s.ice.solid()) {
                let from = s.from.max(floor + 1);
                if from < s.to {
                    out.push(Band { from, to: s.to - 1, block: s.ice.block() });
                }
            }
        }

        // The shelf, into water, air and the hulls' sea ice only.
        if chunk.arctic && self.province.at(x, z, floor) == Some(Sea::Arctic) {
            let mut slabs = Vec::new();
            self.shelf.column(x, z, floor, &mut slabs);
            if !slabs.is_empty() {
                hull.retain(|s| matches!(s.ice, Ice::Packed | Ice::Blue | Ice::Snow));
                for s in &slabs {
                    minus(s.from, s.to, &hull, s.ice.block(), out);
                }
            }
        }

        // Small bergs: a column whole, or not where it would reach the sea bed.
        for berg in &chunk.bergs {
            let cells = berg.column(x, z);
            if cells.is_empty() || cells.iter().any(|&(y, _)| y <= floor) {
                continue;
            }
            let mut i = 0;
            while i < cells.len() {
                let (from, mat) = cells[i];
                let mut to = from;
                while i + 1 < cells.len() && cells[i + 1] == (to + 1, mat) {
                    to += 1;
                    i += 1;
                }
                i += 1;
                if mat != shape::Mat::Water {
                    out.push(Band { from, to, block: mat.block() });
                }
            }
        }

        for c in chunk.accents.iter().filter(|c| (c.x, c.z) == (x, z)) {
            out.push(Band { from: c.y, to: c.y, block: c.ice.block() });
        }
    }
}

/// The giant icebergs as the deep sea's polar rock gardens see them
/// (`abyss::polar::Icebergs`): every giant whose centre lies in the box.
pub struct PolarIcebergs {
    province: Province,
    giants: giants::Giants,
}

impl PolarIcebergs {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { province: Province::new(seed, host), giants: giants::Giants::new(seed) }
    }
}

impl super::abyss::polar::Icebergs for PolarIcebergs {
    fn near(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32, out: &mut Vec<super::abyss::polar::Iceberg>) {
        for g in self.giants.near(&self.province, min_x, min_z, max_x, max_z) {
            if (min_x..=max_x).contains(&g.x) && (min_z..=max_z).contains(&g.z) {
                out.push(super::abyss::polar::Iceberg {
                    x: g.x,
                    z: g.z,
                    angle: g.angle,
                    salt: g.salt,
                    keel: g.keel,
                    major: g.major,
                    minor: g.minor,
                });
            }
        }
    }
}
