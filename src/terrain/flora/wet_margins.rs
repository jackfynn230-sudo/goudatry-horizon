//! Wet margins: small connected patches of bank plants by the water, ferns in
//! the great forests and a little habitat continuity in the otherworldly
//! regions (Java `EpicWetMargins`, revision `wet_banks_and_habitat_links_192_4`,
//! placed by `EpicTerrainEcologyNative`).
//!
//! - **Candidates:** sixteen per chunk, one per 4 by 4 cell at 1-2 blocks into
//!   it, each kept 72 times in 100, and only inside the seeded habitat patches
//!   (one per 24-block cell: an ellipse 10 by 7 blocks with a wavy edge).
//! - **Banks** (plains, forest, birch forest, meadow, swamp, savanna, river,
//!   beach, taiga, jungle, sparse jungle, desert and badlands, with their ground
//!   classes, and the Grand Canyon, the Storm Coast's beaches, the Dune Sea and
//!   the cenote gardens of the karst): dry ground whose four neighbours are
//!   ground or water within 2 blocks of it, with water at its level within 4
//!   blocks. With water in a side neighbour at its height, sugar cane 1-3 tall
//!   48 times in 100 on dirt-like or sandy ground; else on fertile ground a fern
//!   (22 in 100) or short grass; else a dead bush (25 in 100) on sand,
//!   red sand, terracotta or dirt; else moss carpet (24 in 100) on the Storm
//!   Coast's gravel.
//! - **Forests** (the Titan Redwood Valley and the Primeval Basins): a fern 40
//!   times in 100 on fertile ground with its four neighbours within 2 blocks.
//! - **Otherworldly regions**, on the same gentle ground: the Eclipse Gardens'
//!   grass and the Resonant Wilds' moss grow their flower (azure bluet, allium)
//!   35 in 100, else moss carpet 40 in 100, else short grass; the Starfall
//!   Basins' silver star moss takes moss carpet 42 in 100; the Cometveil
//!   Tundra's froststone a snow layer 32 in 100.
//! - **Region decoration** wins: a region candidate is skipped where the
//!   region's own bands cover its ground or the plant's cells.
//! - **Placement:** into air only, the cane stalk whole. Outside the regions
//!   the ground is predicted from the biome and its ground class
//!   ([`super::cover::Bed`]); where it is a mix (river banks, the dry
//!   riversides) the family names Java's choices in order and the decoration
//!   engine's ground check under each plant picks the one the real soil holds.
//!
//! Left out: Java's sky islands (not ported), the Violet Drift (its fertile
//! ground was on the sky-island terraces, which carry drift stone here), the
//! Tempest Crown and Aurora Reach (their ground is never fertile here), and the
//! Java structure-box and water-source witnesses, which read live blocks.


use std::collections::HashMap;
use std::sync::Arc;

use super::super::biomes::{
    base_of, biome_ids, family, is_region, region_biome, Family as Biome, BEACH, BIRCH_FOREST, DESERT, FOREST, JUNGLE,
    MEADOW, PLAINS, RIVER, SAVANNA, SWAMP, TAIGA,
};
use super::super::fmath::Portable;
use super::super::geography::{MAX_Y, MIN_Y};
use super::super::landforms::karst::KarstCenotes;
use super::super::landforms::{block_id, Band, Material, Region};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{bound, dry};
use super::cover::{water_beside, Bed};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Run};

const CANE: &str = "minecraft:sugar_cane[age=0]";
const FERN: &str = "minecraft:fern";
const GRASS: &str = "minecraft:short_grass";
const DEAD_BUSH: &str = "minecraft:dead_bush";
const MOSS_CARPET: &str = "minecraft:moss_carpet";
const AZURE_BLUET: &str = "minecraft:azure_bluet";
const ALLIUM: &str = "minecraft:allium";
const SNOW: &str = "minecraft:snow[layers=1]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[CANE, FERN, GRASS, DEAD_BUSH, MOSS_CARPET, AZURE_BLUET, ALLIUM, SNOW];

pub const ENTRY: Entry = Entry { name: "wet_margins", blocks: BLOCKS, new: |w| Box::new(WetMargins::new(w)) };

/// Java's salts: the candidates ("WETBANK2") and the habitat patches ("HABITAT2").
const SCENE: u64 = 0x5745_5442_414E_4B32;
const PATCH: u64 = 0x4841_4249_5441_5432;

const GRASS_BLOCK: &str = "minecraft:grass_block";
const MOSS_BLOCK: &str = "minecraft:moss_block";
const COARSE_DIRT: &str = "minecraft:coarse_dirt";
const SAND: &str = "minecraft:sand";
const RED_SAND: &str = "minecraft:red_sand";
const GRAVEL: &str = "minecraft:gravel";
const SILVER_STAR_MOSS: &str = "goudatry:silver_star_moss";
const COMET_FROSTSTONE: &str = "goudatry:comet_froststone";

/// The otherworldly kinds that grow anything here (Java `CosmicLifeShapes.Kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cosmic {
    Eclipse,
    Resonant,
    Starfall,
    Cometveil,
}

/// What a candidate's biome asks of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Habit {
    /// Bank plants by the water; `storm` on the Storm Coast.
    Bank { storm: bool },
    Forest,
    Cosmic(Cosmic),
}

/// The ground under a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Soil {
    /// A region's top block, known exactly.
    Block(&'static str),
    /// A plain biome's bed, predicted.
    Bed(Bed),
}

/// One biome's part in the family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Role {
    habit: Habit,
    soil: Soil,
    /// The karst's moss: only inside the cenote gardens.
    garden: bool,
}

/// Java `fertile`.
fn fertile(id: &str) -> bool {
    matches!(
        id,
        "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:podzol"
            | "minecraft:moss_block"
            | "minecraft:rooted_dirt"
    )
}

/// Java `caneSoil`.
fn cane_soil(id: &str) -> bool {
    (fertile(id) && id != MOSS_BLOCK) || id == SAND || id == RED_SAND
}

/// Java `dryBushSoil`.
fn dry_bush_soil(id: &str) -> bool {
    id == SAND || id == RED_SAND || id.ends_with("terracotta") || id == "minecraft:dirt" || id == COARSE_DIRT
}

/// The Java `n(h, bound)` draw.
#[inline]
fn n(h: u64, b: u64) -> i32 {
    bound(h, b)
}

/// One kept candidate: its column and runs.
struct Spot {
    x: i32,
    z: i32,
    runs: Vec<Run>,
}

pub struct WetMargins {
    world: World,
    karst: KarstCenotes,
    /// By biome index.
    roles: Box<[Option<Role>]>,
    chunks: Memo<(i32, i32), Arc<Vec<Spot>>>,
}

impl WetMargins {
    pub fn new(world: &World) -> Self {
        let mut roles: Vec<Option<Role>> = vec![None; biome_ids().len()];
        // Plain biomes, with their ground classes.
        let banks = [
            PLAINS,
            FOREST,
            BIRCH_FOREST,
            MEADOW,
            SWAMP,
            SAVANNA,
            RIVER,
            BEACH,
            TAIGA,
            JUNGLE,
            family(Biome::SparseJungle),
            DESERT,
            family(Biome::Badlands),
        ];
        let redwood = family(Biome::TitanRedwoodValley);
        for (b, role) in roles.iter_mut().enumerate() {
            let b = b as u16;
            if is_region(b) {
                continue;
            }
            let base = base_of(b);
            let soil = Soil::Bed(Bed::of(b));
            if banks.contains(&base) {
                *role = Some(Role { habit: Habit::Bank { storm: false }, soil, garden: false });
            } else if base == redwood {
                *role = Some(Role { habit: Habit::Forest, soil, garden: false });
            }
        }
        // Region materials, with their top blocks.
        let regional: [(Region, &str, Habit, &'static str, bool); 12] = [
            (Region::GrandCanyon, "strata", Habit::Bank { storm: false }, RED_SAND, false),
            (Region::GrandCanyon, "river", Habit::Bank { storm: false }, GRAVEL, false),
            (Region::StormCoast, "beach", Habit::Bank { storm: true }, GRAVEL, false),
            (Region::DuneSeas, "sand", Habit::Bank { storm: false }, SAND, false),
            (Region::DuneSeas, "oasis", Habit::Bank { storm: false }, GRASS_BLOCK, false),
            (Region::DuneSeas, "bed", Habit::Bank { storm: false }, SAND, false),
            (Region::KarstCenotes, "moss", Habit::Bank { storm: false }, MOSS_BLOCK, true),
            (Region::PrimevalBasins, "moss", Habit::Forest, MOSS_BLOCK, false),
            (Region::PrimevalBasins, "litter", Habit::Forest, COARSE_DIRT, false),
            (Region::Cosmic, "eclipse_grass", Habit::Cosmic(Cosmic::Eclipse), GRASS_BLOCK, false),
            (Region::Frontier, "resonant_moss", Habit::Cosmic(Cosmic::Resonant), MOSS_BLOCK, false),
            (Region::Frontier, "comet_froststone", Habit::Cosmic(Cosmic::Cometveil), COMET_FROSTSTONE, false),
        ];
        let starfall = (Region::StarfallBasins, "moss", Habit::Cosmic(Cosmic::Starfall), SILVER_STAR_MOSS, false);
        for (region, name, habit, soil, garden) in regional.into_iter().chain([starfall]) {
            let Some(index) = region.materials().iter().position(|m| *m == name) else { continue };
            let b = region_biome(Material { region, index: index as u8 });
            roles[b as usize] = Some(Role { habit, soil: Soil::Block(soil), garden });
        }
        Self {
            world: world.clone(),
            karst: KarstCenotes::new(world.seed, world.geography),
            roles: roles.into_boxed_slice(),
            chunks: Memo::new(1024),
        }
    }

    fn role(&self, b: u16) -> Option<Role> {
        self.roles.get(b as usize).copied().flatten()
    }

    /// Java `patch(x, z, HABITAT2, 24, 10)`: inside a seeded habitat ellipse.
    fn patch(&self, x: i32, z: i32) -> bool {
        const GRID: i32 = 24;
        const RADIUS: f64 = 10.0;
        let (gx, gz) = (x.div_euclid(GRID), z.div_euclid(GRID));
        for dx in -1..=1 {
            for dz in -1..=1 {
                let (cx, cz) = ((gx + dx) as i64, (gz + dz) as i64);
                let h = mix(self.world.seed ^ PATCH ^ mix(cx.wrapping_mul(71_933) as u64) ^ mix(cz.wrapping_mul(39_317) as u64));
                let px = (gx + dx) * GRID + n(h, GRID as u64);
                let pz = (gz + dz) * GRID + n(mix(h), GRID as u64);
                let a = (x - px) as f64 / RADIUS;
                let b = (z - pz) as f64 / (RADIUS * 0.7);
                let wave = (x.wrapping_add(z) as f64 * 0.31 + (h & 31) as f64).psin();
                if a * a + b * b < 0.85 + 0.14 * wave {
                    return true;
                }
            }
        }
        false
    }

    /// The region's own bands over (x, z), for region columns only.
    fn bands(&self, p: &Probe) -> Vec<Band> {
        let mut out = Vec::new();
        if is_region(p.biome) {
            self.world.landforms.details(p.x, p.z, p.floor, &mut out);
        }
        out
    }

    /// Java `ground`: dry, in the world's bounds, and not under a region band
    /// of another block (`soil`, when known).
    fn ground(&self, p: &Probe, soil: Option<&str>) -> bool {
        dry(p)
            && p.floor >= MIN_Y + 4
            && p.floor <= MAX_Y - 16
            && self.bands(p).iter().all(|b| !(b.from <= p.floor && p.floor <= b.to) || soil == Some(block_id(b.block)))
    }

    /// Java `water`: sea, river or lake water stands over the column, not a falling curtain.
    fn water(p: &Probe) -> Option<i32> {
        if p.wet && p.sample.falling_from.is_none() { p.sample.water_y.map(|w| w.ceil() as i32 - 1) } else { None }
    }

    /// The runs of one candidate, or `None`.
    fn spot(&self, h: u64, x: i32, z: i32, probes: &mut HashMap<(i32, i32), Probe>) -> Option<Vec<Run>> {
        let biome = super::biome(&self.world, x, z);
        let role = self.role(biome)?;
        if role.garden {
            let c = self.karst.nearest_cenote(x, z)?;
            if ((x - c.x) as f64).phypot((z - c.z) as f64) >= c.radius as f64 * 1.1 {
                return None;
            }
        }
        if !self.patch(x, z) {
            return None;
        }
        let world = &self.world;
        let mut at = |x: i32, z: i32| *probes.entry((x, z)).or_insert_with(|| probe(world, x, z));
        let g = at(x, z);
        let known = match role.soil {
            Soil::Block(b) => Some(b),
            Soil::Bed(_) => None,
        };
        if !self.ground(&g, known) {
            return None;
        }
        let y = g.floor;
        // Java `gentleBank` / `gentle(g, 2)`.
        let bank = matches!(role.habit, Habit::Bank { .. });
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let p = at(x + dx, z + dz);
            match Self::water(&p) {
                Some(top) if bank => {
                    if (top - y).abs() > 2 {
                        return None;
                    }
                }
                _ => {
                    if !self.ground(&p, None) || (p.floor - y).abs() > 2 {
                        return None;
                    }
                }
            }
        }
        let roll = n(h >> 18, 100);
        let mut runs = Vec::new();
        let plant = |block: &'static str| Run::air(y + 1, y + 1, block);
        match role.habit {
            Habit::Bank { storm } => {
                // Java `nearWater(x, floor, z, 4)`, nearest rings first.
                let mut near = false;
                'scan: for ring in 1..=5 {
                    for dx in -4i32..=4 {
                        for dz in -4i32..=4 {
                            if dx.abs() + dz.abs() != ring {
                                continue;
                            }
                            if Self::water(&at(x + dx, z + dz)).is_some_and(|top| (top - y).abs() <= 2) {
                                near = true;
                                break 'scan;
                            }
                        }
                    }
                }
                if !near {
                    return None;
                }
                let witness = water_beside(world, x, z, y);
                let cane = Run::air(y + 1, y + 1 + n(mix(h ^ 51), 3), CANE).whole();
                let fern = plant(if roll < 22 { FERN } else { GRASS });
                match role.soil {
                    Soil::Block(soil) => {
                        if witness && cane_soil(soil) && roll < 48 {
                            runs.push(cane);
                        } else if fertile(soil) {
                            runs.push(fern);
                        } else if dry_bush_soil(soil) && roll < 25 {
                            runs.push(plant(DEAD_BUSH));
                        } else if storm && soil == GRAVEL && roll < 24 {
                            runs.push(plant(MOSS_CARPET));
                        }
                    }
                    // Java's choices in order; the engine's ground check under
                    // each plant keeps only the one the real soil holds.
                    Soil::Bed(bed) => {
                        let mixed = matches!(bed, Bed::Shore | Bed::RedShore);
                        if witness && roll < 48 && bed.cane() {
                            runs.push(cane);
                        }
                        if bed.green() || mixed {
                            runs.push(fern);
                        }
                        if roll < 25 && (bed.dry() || mixed) {
                            runs.push(plant(DEAD_BUSH));
                        }
                    }
                }
            }
            Habit::Forest => {
                let ok = match role.soil {
                    Soil::Block(soil) => fertile(soil),
                    Soil::Bed(bed) => bed.green(),
                };
                if ok && roll < 40 {
                    runs.push(plant(FERN));
                }
            }
            Habit::Cosmic(kind) => {
                let Soil::Block(soil) = role.soil else { return None };
                let block = match kind {
                    Cosmic::Eclipse | Cosmic::Resonant if fertile(soil) => Some(if roll < 35 {
                        if kind == Cosmic::Eclipse { AZURE_BLUET } else { ALLIUM }
                    } else if n(h >> 26, 100) < 40 {
                        MOSS_CARPET
                    } else {
                        GRASS
                    }),
                    Cosmic::Starfall if soil == SILVER_STAR_MOSS && roll < 42 => Some(MOSS_CARPET),
                    Cosmic::Cometveil if soil == COMET_FROSTSTONE && roll < 32 => Some(SNOW),
                    _ => None,
                };
                runs.extend(block.map(plant));
            }
        }
        // Region decoration wins over the plant's cells (Java `clear`).
        let high = runs.iter().map(Run::high).max()?;
        let clear = self.bands(&g).iter().all(|b| b.to < y + 1 || b.from > high);
        (clear && high < MAX_Y - 2).then_some(runs)
    }

    /// The kept candidates of chunk (cx, cz) (Java `scenes(cx, cz)`), memoised.
    fn spots(&self, cx: i32, cz: i32) -> Arc<Vec<Spot>> {
        self.chunks.get_or_compute((cx, cz), || {
            let mut out = Vec::new();
            let mut probes = HashMap::new();
            for a in 0..4i64 {
                for b in 0..4i64 {
                    let (gx, gz) = ((cx as i64) * 4 + a, (cz as i64) * 4 + b);
                    let h = mix(self.world.seed
                        ^ SCENE
                        ^ mix(gx.wrapping_mul(73_856_093) as u64)
                        ^ mix(gz.wrapping_mul(19_349_663) as u64));
                    if n(h, 100) >= 72 {
                        continue;
                    }
                    let x = cx * 16 + a as i32 * 4 + 1 + n(mix(h ^ 11), 2);
                    let z = cz * 16 + b as i32 * 4 + 1 + n(mix(h ^ 23), 2);
                    if let Some(runs) = self.spot(h, x, z, &mut probes) {
                        out.push(Spot { x, z, runs });
                    }
                }
            }
            Arc::new(out)
        })
    }
}

impl Family for WetMargins {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| self.role(b).is_some()) && !self.spots(chunk.min_x >> 4, chunk.min_z >> 4).is_empty()
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if self.role(column.biome).is_none() {
            return;
        }
        let spots = self.spots(column.chunk.min_x >> 4, column.chunk.min_z >> 4);
        if let Some(s) = spots.iter().find(|s| s.x == x && s.z == z) {
            out.extend_from_slice(&s.runs);
        }
    }
}
