//! The small mushrooms of the mushroom fields (Java `EpicSmallMushroomField` /
//! `EpicSmallMushroomNative`).
//!
//! One candidate per 4-block cell (42 in 100), placed up to 2 blocks into the
//! cell, on dry mycelium (or riverside ground) of the mushroom fields; brown 53 in
//! 100, red the rest. A single block on the ground, [`Place::Air`]. A column needs
//! only its own cell, so there is no plan to remember.
//!
//! Java replaced vanilla's `brown_mushroom_taiga` / `red_mushroom_taiga` in the
//! mushroom fields only; their taiga placements stayed vanilla.


use super::lush::{bound, hash2, soil};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Place, Run};
use super::super::biomes::{base_of, family, is_region, Family as Biome};
use super::super::geography::MAX_Y;
use super::super::noise::{mix, salt};
use super::super::World;

const BROWN: &str = "minecraft:brown_mushroom";
const RED: &str = "minecraft:red_mushroom";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[BROWN, RED];

pub const ENTRY: Entry = Entry { name: "small_mushroom", blocks: BLOCKS, new: |w| Box::new(SmallMushrooms::new(w)) };

const TAG: u64 = 0x5232_564D_5553_4846; // "R2VMUSHF"
const GRID: i32 = 4;

pub struct SmallMushrooms {
    biome: u16,
    salt: u64,
}

impl SmallMushrooms {
    pub fn new(world: &World) -> Self {
        Self { biome: family(Biome::MushroomFields), salt: salt(world.seed, TAG) }
    }
}

impl Family for SmallMushrooms {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| !is_region(b) && base_of(b) == self.biome)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let b = column.biome;
        if is_region(b) || base_of(b) != self.biome || column.wet || !soil(b) || floor + 2 >= MAX_Y {
            return;
        }
        let (cx, cz) = (x.div_euclid(GRID), z.div_euclid(GRID));
        let h = hash2(self.salt, cx, cz);
        if bound(h, 10_000) >= 4200 {
            return;
        }
        if (cx * GRID + bound(h >> 8, 3), cz * GRID + bound(h >> 22, 3)) != (x, z) {
            return;
        }
        let block = if bound(mix(h ^ 0xAB129), 100) < 53 { BROWN } else { RED };
        out.push(Run::new(floor + 1, floor + 1, block, Place::Air));
    }
}
