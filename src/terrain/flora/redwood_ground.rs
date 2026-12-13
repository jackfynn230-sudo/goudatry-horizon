//! The Titan Redwood Valley's forest floor: the Java `EpicRedwoodGroundField` /
//! `EpicRedwoodGroundNative` (revision `redwood_floor_g5b_01154`).
//!
//! Four kinds of feature, each on its own seeded grid ([`Grid`], one candidate
//! per cell, Java's odds), kept off the giant redwoods' trunks by the shared
//! [`RedwoodPlans`]:
//!
//! - **Boulders** (24-block cells, 74 in 100): elliptical stone, andesite and
//!   mossy cobblestone mounds, 2 to 4 across (70 in 100) or 5 to 9, faceted
//!   edges; their four edge columns must be valley ground within 5 blocks of
//!   the centre's height.
//! - **Nurse logs** (64-block cells, 58 in 100): fallen redwood trunks 14 to 37
//!   long along x, z or a diagonal, 2 to 5 high, of redwood wood, stripped and
//!   mossy redwood logs (lying along their axis; Java stood them upright).
//! - **Tree ferns** (48-block cells, 67 in 100): an 8 to 12 tall jungle-log stem
//!   under a disc of redwood fern fronds.
//! - **Juvenile redwoods** (32-block cells, 63 in 100): 17 to 39 tall, a 1x1
//!   trunk with overlapping leaf whorls 3 to 6 wide.
//!
//! Boulders and nurse logs hug each column's own ground and stop at columns
//! that leave the dry valley or lie more than 6 blocks off the centre's height,
//! as in Java. Tree ferns and juveniles are trees: admitted whole on dry valley
//! ground (at most 6 blocks uneven) and drawn from their centre's ground
//! (Java drew each column from its own ground, which tore them on slopes).
//!
//! Every dry valley column also gets its soil cap (moss in 19 of 100 nine-block
//! patches, podzol in 43) and understory: large ferns (5 in 100), ferns (17),
//! brown mushrooms (1) and redwood saplings (1), never under a feature or in
//! a redwood's root square. Region columns are left to the regions.
//!
//! Dropped from Java: the LOD projector and band merging.


use std::rc::Rc;
use std::sync::Arc;

use super::giants::{self, bound, jround, long};
use super::redwood::{RedwoodPlans, RedwoodTree, LEAVES as REDWOOD_LEAVES, LOG as REDWOOD_LOG};
use super::sites::Probe;
use super::{admit, probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, ground_of, is_region, Ground};
use super::super::fmath::Portable;
use super::super::noise::mix;
use super::super::World;

const STONE: &str = "minecraft:stone";
const ANDESITE: &str = "minecraft:andesite";
const MOSSY: &str = "minecraft:mossy_cobblestone";
const WOOD: &str = "goudatry:redwood_wood[axis=y]";
const STRIPPED_X: &str = "goudatry:stripped_redwood_log[axis=x]";
const STRIPPED_Z: &str = "goudatry:stripped_redwood_log[axis=z]";
const MOSS_LOG_X: &str = "goudatry:mossy_redwood_log[axis=x]";
const MOSS_LOG_Z: &str = "goudatry:mossy_redwood_log[axis=z]";
const FERN_STEM: &str = "minecraft:jungle_log[axis=y]";
const FRONDS: &str = "goudatry:redwood_fern_fronds[distance=1,persistent=true]";
const FERN: &str = "minecraft:fern";
const LARGE_LOWER: &str = "minecraft:large_fern[half=lower]";
const LARGE_UPPER: &str = "minecraft:large_fern[half=upper]";
const MUSHROOM: &str = "minecraft:brown_mushroom";
const SEEDLING: &str = "goudatry:redwood_sapling[stage=0]";
const MOSS_BLOCK: &str = "minecraft:moss_block";
const PODZOL: &str = "minecraft:podzol[snowy=false]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    STONE, ANDESITE, MOSSY, WOOD, STRIPPED_X, STRIPPED_Z, MOSS_LOG_X, MOSS_LOG_Z, FERN_STEM, FRONDS, FERN,
    LARGE_LOWER, LARGE_UPPER, MUSHROOM, SEEDLING, MOSS_BLOCK, PODZOL, REDWOOD_LOG, REDWOOD_LEAVES,
];

pub const ENTRY: Entry = Entry { name: "redwood_ground", blocks: BLOCKS, new: |w| Box::new(RedwoodGround::new(w)) };

/// Java's salts.
const FEATURES: u64 = 0x5245_4457_4F4F_4446; // "REDWOODF"
const SOIL_PATCH: u64 = 0x534F_494C_4D4F_5353; // "SOILMOSS"
const SOIL_PIXEL: u64 = 0x534F_494C_5049_584C; // "SOILPIXL"
const UNDERSTORY: u64 = 0x4645_524E_5041_5443; // "FERNPATC"
/// Per-thread chunk memo tag.
const LOCAL: u64 = 0x5245_4447_4C4F_4341; // "REDGLOCA"

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Boulder,
    NurseLog,
    TreeFern,
    Juvenile,
}

const KINDS: [Kind; 4] = [Kind::Boulder, Kind::NurseLog, Kind::TreeFern, Kind::Juvenile];

impl Kind {
    /// Grid cell, odds in 100 and footprint reach.
    fn grid(self) -> (i32, i32, i32) {
        match self {
            Kind::Boulder => (24, 74, 10),
            Kind::NurseLog => (64, 58, 43),
            Kind::TreeFern => (48, 67, 3),
            Kind::Juvenile => (32, 63, 7),
        }
    }
}

/// One planned feature (Java `Feature`).
#[derive(Clone, Copy, Debug)]
struct Feature {
    kind: Kind,
    x: i32,
    z: i32,
    floor: i32,
    rx: i32,
    rz: i32,
    height: i32,
    length: i32,
    axis: i32,
    hash: u64,
}

impl Feature {
    fn range(&self) -> i32 {
        match self.kind {
            Kind::Boulder => self.rx.max(self.rz),
            Kind::NurseLog => self.length + self.rx + 3,
            Kind::TreeFern => 3,
            Kind::Juvenile => self.rx + 1,
        }
    }

    /// The log's direction: along x, along z, or one of the two diagonals.
    fn direction(&self) -> (f64, f64) {
        match self.axis {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (0.7071, 0.7071),
            _ => (0.7071, -0.7071),
        }
    }
}

impl Footprinted for Feature {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.range())
    }
}

/// What a chunk's columns consult: the features and redwoods over it.
struct Near {
    features: Vec<Arc<Feature>>,
    trees: Vec<RedwoodTree>,
}

/// The `redwood_ground` family.
pub struct RedwoodGround {
    world: World,
    plans: Arc<RedwoodPlans>,
    /// One set of sites per kind, in [`KINDS`] order.
    kinds: [Trees<Feature>; 4],
}

impl RedwoodGround {
    pub fn new(world: &World) -> Self {
        let trees = |k: Kind| {
            let (cell, _, reach) = k.grid();
            let tag = FEATURES.wrapping_add((k as u64) * 10993);
            Trees::new(Grid::new(world.seed, tag, cell, Spacing::uniform(0)), reach, 4096)
        };
        Self { world: world.clone(), plans: RedwoodPlans::of(world), kinds: KINDS.map(trees) }
    }

    /// Java `random(x, z, salt)`.
    fn random(&self, x: i32, z: i32, salt: u64) -> u64 {
        mix(self.world.seed ^ salt ^ mix(long(x).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ mix(long(z).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)))
    }

    /// Java `owns`: the valley, dry.
    fn owns(&self, p: &Probe) -> bool {
        base_of(p.biome) == self.plans.biome() && !p.wet && !p.sample.ocean()
    }

    /// The pure plan of one feature site (Java `create`).
    fn plan(&self, kind: Kind, s: &Site) -> Option<Feature> {
        let hash = s.hash;
        let (_, chance, _) = kind.grid();
        if bound(hash, 100) >= chance {
            return None;
        }
        let (x, z) = (s.x, s.z);
        if base_of(super::biome(&self.world, x, z)) != self.plans.biome() {
            return None;
        }
        let centre = probe(&self.world, x, z);
        if !self.plans.soil(&centre) {
            return None;
        }
        let radius = match kind {
            Kind::Boulder if bound(hash >> 14, 100) < 70 => 2 + bound(hash >> 19, 3),
            Kind::Boulder => 5 + bound(hash >> 22, 5),
            Kind::Juvenile => 3 + bound(hash >> 20, 4),
            _ => 3,
        };
        let height = match kind {
            Kind::Boulder if radius <= 4 => 2 + bound(hash >> 29, 3),
            Kind::Boulder => 3 + bound(hash >> 29, 6),
            Kind::NurseLog => 2 + bound(hash >> 29, 4),
            Kind::Juvenile => 17 + bound(hash >> 29, 23),
            Kind::TreeFern => 8 + bound(hash >> 29, 5),
        };
        let length = if kind == Kind::NurseLog { 14 + bound(hash >> 38, 24) } else { 0 };
        let rz = if kind == Kind::Boulder { 2.max(radius - 1 + bound(hash >> 35, 3)) } else { 3 };
        let axis = bound(hash >> 47, 4);
        let f = Feature { kind, x, z, floor: centre.floor, rx: radius, rz, height, length, axis, hash };

        // Keep off the giants: the whole footprint, not just the root point (a
        // 37-block nurse log must not run through a standing 8x8 titan).
        let reach = if kind == Kind::NurseLog { length + radius + 16 } else { radius + 16 };
        let (ux, uz) = f.direction();
        let mut blocked = false;
        self.plans.each_in(Footprint::around(x, z, reach), |t| {
            let (dx, dz) = ((t.x - x) as f64, (t.z - z) as f64);
            let protect = t.width as f64 / 2.0 + 3.0;
            blocked |= if kind == Kind::NurseLog {
                let along = dx * ux + dz * uz;
                let across = (-dx * uz + dz * ux).abs();
                along >= -protect && along <= length as f64 + protect && across <= height as f64 * 0.55 + protect
            } else {
                let spacing = protect + radius as f64 + if kind == Kind::Juvenile { 5.0 } else { 0.0 };
                dx * dx + dz * dz < spacing * spacing
            };
        });
        if blocked {
            return None;
        }
        match kind {
            Kind::Boulder => {
                for (dx, dz) in [(-radius, -rz), (-radius, rz), (radius, -rz), (radius, rz)] {
                    let edge = probe(&self.world, x + dx, z + dz);
                    if !self.owns(&edge) || (edge.floor - centre.floor).abs() > 5 {
                        return None;
                    }
                }
            }
            Kind::TreeFern | Kind::Juvenile => {
                // Trees: whole or absent, on the valley's own soil.
                let relief = admit(&self.world, f.footprint(), 0, |p| self.plans.soil(p))?;
                if relief.span() > 6 {
                    return None;
                }
            }
            Kind::NurseLog => {}
        }
        Some(f)
    }

    /// The features and redwoods overlapping the chunk, per thread.
    fn near(&self, chunk: &ChunkInfo) -> Rc<Near> {
        giants::per_chunk(LOCAL, self.world.seed, (chunk.min_x, chunk.min_z), || {
            let area = chunk.area();
            let mut features = Vec::new();
            for (i, kind) in KINDS.iter().enumerate() {
                let trees = &self.kinds[i];
                for (cx, cz) in trees.grid.cells(area, trees.reach()) {
                    if let Some(f) = trees.tree(cx, cz, |s| self.plan(*kind, s)) {
                        if f.footprint().overlaps(&area) {
                            features.push(f);
                        }
                    }
                }
            }
            let mut trees = Vec::new();
            self.plans.each_in(area, |t| trees.push(*t));
            Near { features, trees }
        })
    }

    /// Feature `f`'s runs in column (x, z), whose own top block is `floor` and
    /// which is dry valley (`owned`). Answers whether a run stands on the ground.
    fn shape(&self, f: &Feature, x: i32, z: i32, floor: i32, owned: bool, out: &mut Vec<Run>) -> bool {
        let (dx, dz) = (x - f.x, z - f.z);
        match f.kind {
            Kind::Boulder | Kind::NurseLog => {
                if !owned || (floor - f.floor).abs() > 6 {
                    return false;
                }
                let (high, block) = if f.kind == Kind::Boulder {
                    let r = (dx * dx) as f64 / (f.rx * f.rx) as f64 + (dz * dz) as f64 / (f.rz * f.rz) as f64;
                    let facet = mix(f.hash ^ long(x).wrapping_mul(1_000_003) ^ long(z).wrapping_mul(7829));
                    if r >= 1.0 - (facet & 3) as f64 * 0.045 {
                        return false;
                    }
                    let kind = bound(facet >> 7, 100);
                    (jround(f.height as f64 * (1.0 - 0.54 * r.sqrt())).max(1), if kind < 20 { ANDESITE } else if kind < 48 { MOSSY } else { STONE })
                } else {
                    let (ux, uz) = f.direction();
                    let (fx, fz) = (dx as f64, dz as f64);
                    let along = fx * ux + fz * uz;
                    let across = (-fx * uz + fz * ux).abs();
                    if along < 0.0 || along > f.length as f64 || across > f.height as f64 * 0.55 {
                        return false;
                    }
                    let high = (f.height - (across * 0.65).floor() as i32).max(1);
                    let weather = bound(mix(f.hash ^ long(x).wrapping_mul(31).wrapping_add(long(z))), 100);
                    let along_x = f.axis != 1;
                    let block = if weather < 22 {
                        if along_x { MOSS_LOG_X } else { MOSS_LOG_Z }
                    } else if weather < 30 {
                        if along_x { STRIPPED_X } else { STRIPPED_Z }
                    } else {
                        WOOD
                    };
                    (high, block)
                };
                out.push(Run::soft(floor + 1, floor + high, block));
                true
            }
            Kind::Juvenile => {
                // A compact young redwood: narrow leader, overlapping whorls.
                let from = f.floor + 1;
                let top = from + f.height;
                let centre = dx == 0 && dz == 0;
                if centre {
                    out.push(Run::soft(from, top - 2, REDWOOD_LOG));
                }
                let ring = dx.abs().max(dz.abs());
                let mut leaves: Option<(i32, i32)> = None;
                for dy in f.height / 2..=f.height {
                    let u = dy as f64 / f.height as f64;
                    let band = if u < 0.82 {
                        f.rx as f64 * (0.75 + 0.15 * (dy as f64 * 1.2).pcos())
                    } else {
                        (f.rx as f64 * (1.0 - (u - 0.82) / 0.20)).max(1.0)
                    };
                    if ring as f64 > band || (dx * dx + dz * dz) as f64 > band * band + 1.0 {
                        continue;
                    }
                    let y = from + dy;
                    if centre && y < top - 1 {
                        continue;
                    }
                    leaves = match leaves {
                        Some((lo, hi)) if hi + 1 == y => Some((lo, y)),
                        Some((lo, hi)) => {
                            out.push(Run::soft(lo, hi, REDWOOD_LEAVES));
                            Some((y, y))
                        }
                        None => Some((y, y)),
                    };
                }
                if let Some((lo, hi)) = leaves {
                    out.push(Run::soft(lo, hi, REDWOOD_LEAVES));
                }
                centre
            }
            Kind::TreeFern => {
                let y = f.floor + f.height;
                if dx == 0 && dz == 0 {
                    out.push(Run::soft(f.floor + 1, y - 1, FERN_STEM));
                    out.push(Run::soft(y, y, FRONDS));
                    return true;
                }
                if dx.abs().max(dz.abs()) <= 3 && dx.abs() + dz.abs() <= 4 {
                    out.push(Run::soft(y, y, FRONDS));
                }
                false
            }
        }
    }
}

impl Family for RedwoodGround {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        let valley = self.plans.biome();
        if chunk.any_biome(|b| base_of(b) == valley) {
            return true;
        }
        // Tree ferns and juveniles are drawn whole: they may lean out of the valley.
        let area = chunk.area();
        [Kind::TreeFern, Kind::Juvenile].iter().any(|&k| self.kinds[k as usize].any_in(area, |s| self.plan(k, s)))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let owned = base_of(column.biome) == self.plans.biome() && !column.wet && !column.sample.ocean();
        let soil = owned && matches!(ground_of(column.biome), None | Some(Ground::Riverside));
        let near = self.near(column.chunk);
        let mut covered = false;
        for f in &near.features {
            if f.footprint().contains(x, z) {
                covered |= self.shape(f, x, z, floor, owned, out);
            }
        }
        if !soil {
            return;
        }
        // Soil cap: moss and podzol patches over the valley's grass and dirt.
        let patch = bound(self.random(x.div_euclid(9), z.div_euclid(9), SOIL_PATCH), 100);
        let pixel = bound(self.random(x, z, SOIL_PIXEL), 100);
        if patch < 19 && pixel < 83 {
            out.push(Run::soil(floor, floor, MOSS_BLOCK));
        } else if patch < 62 && pixel < 87 {
            out.push(Run::soil(floor, floor, PODZOL));
        }
        if covered || near.trees.iter().any(|t: &RedwoodTree| t.rooted(x, z)) {
            return;
        }
        let y = floor + 1;
        match bound(self.random(x, z, UNDERSTORY), 100) {
            0..5 => out.push(Run::pair(y, LARGE_LOWER, LARGE_UPPER, Place::Air)),
            5..22 => out.push(Run::air(y, y, FERN)),
            25 => out.push(Run::air(y, y, MUSHROOM)),
            // Seedlings: real redwood saplings, which grow like planted ones.
            26 => out.push(Run::air(y, y, SEEDLING)),
            _ => {}
        }
    }
}
