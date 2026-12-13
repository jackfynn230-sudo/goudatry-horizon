//! Pumpkin and melon clusters: Java `EpicGroundCropField` / `EpicGroundCropNative`.
//!
//! The world is cut into 32-block cells. Per cell and role (melons in jungles,
//! sparse melons in sparse jungles, pumpkins nearly everywhere) one draw decides a
//! cluster (60%, 6% and 1.3%): an anchor in the cell's middle 16 blocks, whose
//! own biome must carry the role, and 2 to 8 pumpkins or 4 to 10 melons scattered
//! within 6 blocks of it. Each crop stands on a dry grass column whose biome
//! carries the role. A column in two clusters takes pumpkin, then melon, then
//! sparse melon, as in Java.
//!
//! A column only ever belongs to its own cell (clusters reach 2 to 29 blocks into
//! the cell), so the per-column work is one hash per role its biome carries, and
//! the cluster's points only where that draw succeeds. Air only.


use super::cover::{self, Bed, Roles};
use super::super::noise::mix;
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const MELON: &str = "minecraft:melon";
const PUMPKIN: &str = "minecraft:pumpkin";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[MELON, PUMPKIN, cover::GRASS_BLOCK];

pub const ENTRY: Entry = Entry { name: "ground_crops", blocks: BLOCKS, new: |w| Box::new(Crops::new(w)) };

// Roles, in Java's `EpicGroundCropField.Role` order (the ordinal salts each cell).
const MELONS: u32 = 0;
const SPARSE_MELONS: u32 = 1;
const PUMPKINS: u32 = 2;

/// The vanilla biomes carrying each role's root (from `tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[
    // patch_melon
    &["bamboo_jungle", "jungle"],
    // patch_melon_sparse
    &["sparse_jungle"],
    // patch_pumpkin
    &[
        "badlands", "bamboo_jungle", "beach", "birch_forest", "cold_ocean", "dark_forest", "deep_cold_ocean",
        "deep_frozen_ocean", "deep_lukewarm_ocean", "deep_ocean", "desert", "eroded_badlands", "flower_forest",
        "forest", "frozen_ocean", "frozen_river", "grove", "ice_spikes", "jungle", "lukewarm_ocean", "ocean",
        "old_growth_birch_forest", "old_growth_pine_taiga", "old_growth_spruce_taiga", "pale_garden", "plains",
        "river", "savanna", "savanna_plateau", "snowy_beach", "snowy_plains", "snowy_slopes", "snowy_taiga",
        "sparse_jungle", "stony_shore", "sunflower_plains", "swamp", "taiga", "warm_ocean", "windswept_forest",
        "windswept_gravelly_hills", "windswept_hills", "windswept_savanna", "wooded_badlands",
    ],
];

/// A column in two clusters takes the first of these.
const ORDER: [u32; 3] = [PUMPKINS, MELONS, SPARSE_MELONS];

const CELL: i32 = 32;
/// Salt "R2PCROPS".
const SALT: u64 = 0x5232_5043_524F_5053;
const STEP: u64 = 0x9E37_79B9_7F4A_7C15;

pub struct Crops {
    world: World,
    roles: Roles,
}

impl Crops {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), roles: Roles::new(ROLES) }
    }

    /// Whether cell (cx, cz)'s `role` cluster puts a crop at (x, z).
    fn in_cluster(&self, role: u32, cx: i32, cz: i32, x: i32, z: i32) -> bool {
        let h = cover::hash(self.world.seed ^ mix(role as u64 + 1), SALT, cx, cz);
        let chance = match role {
            MELONS => 600,
            SPARSE_MELONS => 60,
            _ => 13,
        };
        if cover::bound(h, 1000) >= chance {
            return false;
        }
        let ax = cx * CELL + 8 + cover::bound(h >> 8, 16) as i32;
        let az = cz * CELL + 8 + cover::bound(h >> 20, 16) as i32;
        let count = (if role == PUMPKINS { 2 } else { 4 }) + cover::bound(h >> 40, 7);
        let hit = (0..count as u64).any(|i| {
            let point = mix(h.wrapping_add(i.wrapping_mul(STEP)));
            ax + cover::bound(point, 13) as i32 - 6 == x && az + cover::bound(point >> 20, 13) as i32 - 6 == z
        });
        hit && self.roles.has(super::biome(&self.world, ax, az), role)
    }
}

impl Family for Crops {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let mask = self.roles.of(column.biome);
        let bed = Bed::of(column.biome);
        if mask == 0 || column.wet || !bed.green() || !cover::room(floor, 1) {
            return;
        }
        let (cx, cz) = (x.div_euclid(CELL), z.div_euclid(CELL));
        for role in ORDER {
            if mask & (1 << role) != 0 && self.in_cluster(role, cx, cz, x, z) {
                cover::plant(out, floor, bed, if role == PUMPKINS { PUMPKIN } else { MELON }, None);
                return;
            }
        }
    }
}
