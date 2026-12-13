//! Berry bushes, bushes, dead bushes and dry grass: Java `EpicShrubField` /
//! `EpicShrubNative`.
//!
//! One candidate column per 3x3 cell. The biome's shrub roles (the vanilla
//! `patch_berry_*`, `patch_bush`, `patch_dead_bush*` and `patch_dry_grass_*`
//! roots it carries) are tried in Java's order, each with its own draw: berries
//! in taigas (3%, ripe, and 0.25% in snowy taiga), bushes in temperate woods and
//! by rivers (35%), dead bushes in swamps, old-growth taigas, deserts and
//! badlands (10 to 60%), and short or tall dry grass in deserts and badlands.
//! Berries and bushes need green ground; dead bushes and dry grass also take
//! sand and red sand. Air only, never in water.


use super::cover::{self, Bed, Roles, Scatter};
use super::super::noise::mix;
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const BERRIES: &str = "minecraft:sweet_berry_bush[age=3]";
const BUSH: &str = "minecraft:bush";
const DEAD_BUSH: &str = "minecraft:dead_bush";
const SHORT_DRY: &str = "minecraft:short_dry_grass";
const TALL_DRY: &str = "minecraft:tall_dry_grass";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[BERRIES, BUSH, DEAD_BUSH, SHORT_DRY, TALL_DRY, cover::GRASS_BLOCK];

pub const ENTRY: Entry = Entry { name: "shrubs", blocks: BLOCKS, new: |w| Box::new(Shrubs::new(w)) };

// Roles, in Java's `EpicShrubField.Role` order (the ordinal salts each draw).
const BERRY_COMMON: u32 = 0;
const BERRY_RARE: u32 = 1;
const BUSHES: u32 = 2;
const DEAD: u32 = 3;
const DEAD_DOUBLE: u32 = 4;
const DEAD_BADLANDS: u32 = 5;
const DRY_BADLANDS: u32 = 6;
const DRY_DESERT: u32 = 7;

/// The vanilla biomes carrying each role's root (from `tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[
    // patch_berry_common
    &["old_growth_pine_taiga", "old_growth_spruce_taiga", "taiga"],
    // patch_berry_rare
    &["snowy_taiga"],
    // patch_bush
    &[
        "birch_forest", "forest", "frozen_river", "old_growth_birch_forest", "plains", "river", "windswept_forest",
        "windswept_gravelly_hills", "windswept_hills",
    ],
    // patch_dead_bush
    &["mangrove_swamp", "old_growth_pine_taiga", "old_growth_spruce_taiga", "swamp"],
    // patch_dead_bush_2
    &["desert"],
    // patch_dead_bush_badlands
    &["badlands", "eroded_badlands", "wooded_badlands"],
    // patch_dry_grass_badlands
    &["badlands", "eroded_badlands", "wooded_badlands"],
    // patch_dry_grass_desert
    &["desert"],
];

const ORDER: [u32; 8] = [BERRY_COMMON, BERRY_RARE, BUSHES, DEAD_BADLANDS, DEAD_DOUBLE, DEAD, DRY_DESERT, DRY_BADLANDS];

/// Each role's chance in 10,000.
fn rate(role: u32) -> u32 {
    match role {
        BERRY_COMMON => 300,
        BERRY_RARE => 25,
        BUSHES => 3500,
        DEAD => 1000,
        DEAD_DOUBLE => 2000,
        DEAD_BADLANDS => 6000,
        DRY_BADLANDS => 2000,
        _ => 4000, // DRY_DESERT
    }
}

/// Java's shrub grid: 3-block cells, salt "R2RSHRUB".
const GRID: Scatter = Scatter { salt: 0x5232_5253_4852_5542, cell: 3, jitter: 3, shift_x: 8, shift_z: 20 };

pub struct Shrubs {
    seed: u64,
    roles: Roles,
}

impl Shrubs {
    pub fn new(world: &World) -> Self {
        Self { seed: world.seed, roles: Roles::new(ROLES) }
    }
}

impl Family for Shrubs {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let Some(h) = GRID.at(self.seed, x, z) else { return };
        let mask = self.roles.of(column.biome);
        let bed = Bed::of(column.biome);
        if mask == 0 || column.wet || !bed.dry() || !cover::room(floor, 1) {
            return;
        }
        for role in ORDER {
            if mask & (1 << role) == 0 {
                continue;
            }
            let choice = mix(h ^ mix(role as u64 + 1));
            if cover::bound(choice, 10_000) >= rate(role) {
                continue;
            }
            let (block, green) = match role {
                BERRY_COMMON | BERRY_RARE => (BERRIES, true),
                BUSHES => (BUSH, true),
                DEAD | DEAD_DOUBLE | DEAD_BADLANDS => (DEAD_BUSH, false),
                _ if choice & 1 == 0 => (SHORT_DRY, false),
                _ => (TALL_DRY, false),
            };
            if green && !bed.green() {
                continue;
            }
            if green {
                cover::plant(out, floor, bed, block, None);
            } else {
                // Dry plants take sand too: no soil fix.
                out.push(Run::air(floor + 1, floor + 1, block));
            }
            return;
        }
    }
}
