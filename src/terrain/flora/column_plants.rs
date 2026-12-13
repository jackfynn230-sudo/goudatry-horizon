//! Cacti and sugar cane: Java `EpicColumnPlantField` / `EpicColumnPlantNative`.
//!
//! One candidate column per 4x4 cell (in its first 2x2 columns). The biome's
//! roles (the vanilla `patch_cactus_*` and `patch_sugar_cane*` roots it carries)
//! are tried cane first, so a rare watered desert spot grows cane, each with its
//! own draw (cane 20 to 100% of candidates by biome, cacti 1.2 to 2.5%).
//!
//! - **Sugar cane**, 2 to 4 tall, needs real shoreline: water in a side
//!   neighbour at the height of its soil, read from the terrain core (Java's
//!   `waterBeside`; the only neighbour probes, and only at a drawn candidate). On
//!   shore mixes (banks, river and beach ground, where gravel and clay patch the
//!   sand) it lays sand, or red sand in the badlands, under itself.
//! - **Cacti**, 1 to 3 tall with a flower on one in four, need sand or red sand
//!   and no ground in a side neighbour at their foot, nor a slope steep enough for
//!   the surface rules to face the spot with sandstone.
//!
//! Each stalk is placed whole, into air only, on a dry column.


use super::cover::{self, Bed, Roles, Scatter};
use super::super::noise::mix;
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const CACTUS: &str = "minecraft:cactus[age=0]";
const CACTUS_FLOWER: &str = "minecraft:cactus_flower";
const CANE: &str = "minecraft:sugar_cane[age=0]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[CACTUS, CACTUS_FLOWER, CANE, cover::SAND, cover::RED_SAND];

pub const ENTRY: Entry = Entry { name: "column_plants", blocks: BLOCKS, new: |w| Box::new(ColumnPlants::new(w)) };

// Roles, in Java's `EpicColumnPlantField.Role` order (the ordinal salts each draw).
const CACTUS_DECORATED: u32 = 0;
const CACTUS_DESERT: u32 = 1;
const CANE_COMMON: u32 = 2;
const CANE_BADLANDS: u32 = 3;
const CANE_DESERT: u32 = 4;
const CANE_SWAMP: u32 = 5;

/// The vanilla biomes carrying each role's root (from `tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[
    // patch_cactus_decorated
    &["badlands", "eroded_badlands", "wooded_badlands"],
    // patch_cactus_desert
    &["desert"],
    // patch_sugar_cane
    &[
        "bamboo_jungle", "beach", "birch_forest", "cold_ocean", "dark_forest", "deep_cold_ocean",
        "deep_frozen_ocean", "deep_lukewarm_ocean", "deep_ocean", "flower_forest", "forest", "frozen_ocean",
        "frozen_river", "ice_spikes", "jungle", "lukewarm_ocean", "mushroom_fields", "ocean",
        "old_growth_birch_forest", "old_growth_pine_taiga", "old_growth_spruce_taiga", "pale_garden", "plains",
        "river", "savanna", "savanna_plateau", "snowy_beach", "snowy_plains", "snowy_taiga", "sparse_jungle",
        "stony_shore", "sunflower_plains", "taiga", "warm_ocean", "windswept_forest", "windswept_gravelly_hills",
        "windswept_hills", "windswept_savanna",
    ],
    // patch_sugar_cane_badlands
    &["badlands", "eroded_badlands", "wooded_badlands"],
    // patch_sugar_cane_desert
    &["desert"],
    // patch_sugar_cane_swamp
    &["swamp"],
];

const ORDER: [u32; 6] = [CANE_DESERT, CANE_SWAMP, CANE_BADLANDS, CANE_COMMON, CACTUS_DESERT, CACTUS_DECORATED];

/// Each role's chance in 1,000.
fn rate(role: u32) -> u32 {
    match role {
        CACTUS_DESERT => 25,
        CACTUS_DECORATED => 12,
        CANE_COMMON => 200,
        CANE_BADLANDS => 250,
        CANE_DESERT => 1000,
        _ => 400, // CANE_SWAMP
    }
}

/// Java's column-plant grid: 4-block cells, candidates in the first 2x2, salt "R2QCOLUM".
const GRID: Scatter = Scatter { salt: 0x5232_5143_4F4C_554D, cell: 4, jitter: 2, shift_x: 8, shift_z: 20 };

pub struct ColumnPlants {
    world: World,
    roles: Roles,
}

impl ColumnPlants {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), roles: Roles::new(ROLES) }
    }
}

impl Family for ColumnPlants {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let Some(h) = GRID.at(self.world.seed, x, z) else { return };
        let mask = self.roles.of(column.biome);
        if mask == 0 || column.wet {
            return;
        }
        let bed = Bed::of(column.biome);
        for role in ORDER {
            if mask & (1 << role) == 0 {
                continue;
            }
            let choice = mix(h ^ mix(role as u64 + 1));
            if cover::bound(choice, 1000) >= rate(role) {
                continue;
            }
            let cactus = role <= CACTUS_DESERT;
            if cactus {
                if !bed.cactus() || !cover::clear_around(&self.world, x, z, floor) {
                    continue;
                }
            } else if !bed.cane() || !cover::water_beside(&self.world, x, z, floor) {
                continue;
            }
            let minimum = if cactus { 1 } else { 2 };
            let height = minimum + cover::bound(choice >> 32, 1 + cover::bound(choice >> 42, 3)) as i32;
            let flower = cactus && cover::bound(choice >> 52, 4) == 0;
            if !cover::room(floor, height + 1) {
                return;
            }
            if cactus {
                let top = floor + height + flower as i32;
                let stalk = Run::air(floor + 1, top, CACTUS).whole();
                out.push(if flower { stalk.capped(CACTUS_FLOWER) } else { stalk });
            } else {
                if let Some(soil) = bed.cane_fix() {
                    out.push(Run::soil(floor, floor, soil));
                }
                out.push(Run::air(floor + 1, floor + height, CANE).whole());
            }
            return;
        }
    }
}
