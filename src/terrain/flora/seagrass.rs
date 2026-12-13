//! Seagrass in the seas, rivers and swamps: Java `EpicSeagrassField` /
//! `EpicSeagrassNative`.
//!
//! **Sites.** One candidate column per 4x4 cell (in its first 3x3 columns), 68%
//! of them, salt "R2WBSEAG", wherever vanilla's `seagrass_*` features grew (every
//! ocean but the frozen ones, rivers, swamps and mangrove swamps), on a floor
//! under at least 2 blocks of water.
//!
//! **Tall seagrass.** Vanilla's own odds by role: 30% in the ocean, cold, warm
//! and lukewarm seas, 80% in the deep ones, 40% in rivers and 60% in swamps,
//! only under 3 blocks of water or more. It is a whole two-block plant
//! ([`Run::pair`]).
//!
//! **Depth.** Past 80 blocks of sea it thins (64 draws, `144 - depth` of them
//! kept), and none grows under 144 or more. Rivers and swamp water never thin.
//!
//! Only into water sources, so no seagrass on a waterfall. The Moonwake and
//! Mirrorglass regions place their own.


use super::super::biomes::is_region;
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::cover::{bound, Roles, Scatter};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Place, Run};

const SEAGRASS: &str = "minecraft:seagrass";
const TALL_LOWER: &str = "minecraft:tall_seagrass[half=lower]";
const TALL_UPPER: &str = "minecraft:tall_seagrass[half=upper]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[SEAGRASS, TALL_LOWER, TALL_UPPER];

pub const ENTRY: Entry = Entry { name: "seagrass", blocks: BLOCKS, new: |w| Box::new(Seagrass::new(w)) };

/// Vanilla's `seagrass_*` roles and their biomes (`tools/gen_terrain_data.py
/// --strips`), with each role's tall seagrass per thousand (its
/// `ProbabilityFeatureConfiguration`).
const ROLES: &[&[&str]] = &[
    &["cold_ocean"],                     // seagrass_cold
    &["deep_ocean"],                     // seagrass_deep
    &["deep_cold_ocean"],                // seagrass_deep_cold
    &["deep_lukewarm_ocean"],            // seagrass_deep_warm
    &["ocean"],                          // seagrass_normal
    &["river"],                          // seagrass_river
    &["mangrove_swamp", "swamp"],        // seagrass_swamp
    &["lukewarm_ocean", "warm_ocean"],   // seagrass_warm
];
const TALL_PER_THOUSAND: [u32; 8] = [300, 800, 800, 800, 300, 400, 600, 300];

/// Java's seagrass grid: 4-block cells, candidates in the first 3x3, salt "R2WBSEAG".
const GRID: Scatter = Scatter { salt: 0x5232_5742_5345_4147, cell: 4, jitter: 3, shift_x: 9, shift_z: 23 };

const DEPTH: u64 = 0x4445_5054_4846_4144; // "DEPTHFAD"

pub struct Seagrass {
    seed: u64,
    roles: Roles,
}

impl Seagrass {
    pub fn new(world: &World) -> Self {
        Self { seed: world.seed, roles: Roles::new(ROLES) }
    }
}

impl Family for Seagrass {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !column.wet {
            return;
        }
        let roles = self.roles.of(column.biome);
        if roles == 0 {
            return;
        }
        let Some(h) = GRID.at(self.seed, x, z) else { return };
        if bound(h, 10_000) >= 6800 {
            return;
        }
        let depth = column.water_depth();
        if depth < 2 || floor + 3 >= MAX_Y {
            return;
        }
        if column.sample.ocean() && depth > 80 && bound(mix(h ^ DEPTH), 64) as i32 >= (144 - depth).max(0) {
            return;
        }
        let role = roles.trailing_zeros() as usize;
        let tall = bound(mix(h ^ 0xAF_17B0), 1000) < TALL_PER_THOUSAND[role] && depth >= 3;
        let y = floor + 1;
        out.push(if tall {
            Run::pair(y, TALL_LOWER, TALL_UPPER, Place::Water)
        } else {
            Run::water(y, y, SEAGRASS)
        });
    }
}
