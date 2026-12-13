//! Lily pads on real water: Java `EpicWaterlilyField` / `EpicWaterlilyNative`.
//!
//! One candidate column per 4x4 cell (in its first 3x3 columns), 78% of them,
//! in swamps and mangrove swamps: a pad on the water surface where still inland
//! water (a lake, pond or river, never the sea, never a waterfall) stands 1 to 12
//! blocks deep over the floor. The pad goes into the air cell above the top water
//! block, so it only ever floats on water.


use super::cover::{self, Roles, Scatter};
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const LILY_PAD: &str = "minecraft:lily_pad";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[LILY_PAD];

pub const ENTRY: Entry = Entry { name: "waterlilies", blocks: BLOCKS, new: |w| Box::new(Lilies::new(w)) };

/// The vanilla biomes carrying `patch_waterlily` (from `tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[&["mangrove_swamp", "swamp"]];

/// Java's lily grid: 4-block cells, candidates in the first 3x3, salt "R2WATLIL".
const GRID: Scatter = Scatter { salt: 0x5232_5741_544C_494C, cell: 4, jitter: 3, shift_x: 9, shift_z: 23 };

pub struct Lilies {
    seed: u64,
    roles: Roles,
}

impl Lilies {
    pub fn new(world: &World) -> Self {
        Self { seed: world.seed, roles: Roles::new(ROLES) }
    }
}

impl Family for Lilies {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if !column.wet || column.sample.ocean() || column.sample.falling_from.is_some() {
            return;
        }
        let Some(h) = GRID.at(self.seed, x, z) else { return };
        if cover::bound(h, 10_000) >= 7800 || self.roles.of(column.biome) == 0 {
            return;
        }
        let Some(top) = column.water_top() else { return };
        if !(1..=12).contains(&column.water_depth()) || !cover::room(top, 1) {
            return;
        }
        out.push(Run::air(top + 1, top + 1, LILY_PAD));
    }
}
