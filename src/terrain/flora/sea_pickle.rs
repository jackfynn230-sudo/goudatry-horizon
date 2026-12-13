//! Sea pickle colonies in the warm ocean: Java `EpicSeaPickleField` /
//! `EpicSeaPickleNative`.
//!
//! One candidate column per 4x4 cell (in its first 3x3 columns), 26% of them,
//! salt "R2WDPICK", in the warm ocean (vanilla's `sea_pickle` biome): a colony
//! of 1 to 4 pickles on the sea floor under at least 2 blocks of water,
//! waterlogged, so it glows. Only into a water source.


use super::super::biomes::is_region;
use super::super::noise::mix;
use super::super::World;
use super::cover::{bound, Roles, Scatter};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

/// A colony by its pickle count less one.
const COLONIES: [&str; 4] = [
    "minecraft:sea_pickle[pickles=1,waterlogged=true]",
    "minecraft:sea_pickle[pickles=2,waterlogged=true]",
    "minecraft:sea_pickle[pickles=3,waterlogged=true]",
    "minecraft:sea_pickle[pickles=4,waterlogged=true]",
];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &COLONIES;

pub const ENTRY: Entry = Entry { name: "sea_pickles", blocks: BLOCKS, new: |w| Box::new(SeaPickles::new(w)) };

/// Vanilla's `sea_pickle` biome (`tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[&["warm_ocean"]];

/// Java's colony grid: 4-block cells, candidates in the first 3x3, salt "R2WDPICK".
const GRID: Scatter = Scatter { salt: 0x5232_5744_5049_434B, cell: 4, jitter: 3, shift_x: 10, shift_z: 24 };

pub struct SeaPickles {
    seed: u64,
    roles: Roles,
}

impl SeaPickles {
    pub fn new(world: &World) -> Self {
        Self { seed: world.seed, roles: Roles::new(ROLES) }
    }
}

impl Family for SeaPickles {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !column.wet || !column.sample.ocean() || self.roles.of(column.biome) == 0 {
            return;
        }
        let Some(h) = GRID.at(self.seed, x, z) else { return };
        if bound(h, 10_000) >= 2600 || column.water_depth() < 2 {
            return;
        }
        let colony = COLONIES[bound(mix(h ^ 0xC_A773), 4) as usize];
        out.push(Run::water(floor + 1, floor + 1, colony));
    }
}
