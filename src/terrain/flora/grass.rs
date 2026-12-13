//! Short grass, ferns and tall-plant pairs: Java `EpicGrassField` /
//! `EpicGrassNative`, plus the seeded habitat patches of
//! `EpicGroundcoverPatches` (`cover::patch_plant`) in meadows and Cloud Canopy
//! glades.
//!
//! - **Scatter.** One candidate column per 3x3 cell. Its biome's roles (the
//!   vanilla `patch_grass_*`, `patch_tall_grass*` and `patch_large_fern` roots it
//!   carries, see `cover`) are tried rarest first, each with its own draw: large
//!   fern 2.4%, tall grass 2.5%, then the short grass and fern roles at 10 to 46%.
//! - **Patches.** Meadows and Cloud Canopy glades grow only patches: irregular
//!   ellipses on a 12- or 14-block grid, denser towards the middle, of short grass,
//!   tall grass or ferns, with flower colonies sharing one palette per patch (one
//!   plant in twelve an accent). The patch flowers are placed here too, so one
//!   lookup serves the whole patch; the `flowers` family skips patch biomes.
//! - **Placement.** Air only, on green ground ([`Bed::green`]), never in water;
//!   two-block plants whole. Region biomes are not touched. The Cloud Canopy's own
//!   trees are not consulted (Java left their shaded floor to the canopy family):
//!   air-only placement keeps a plant from replacing any log or leaf.


use super::cover::{self, Bed, PatchKind, Profile, Roles, Scatter};
use super::super::noise::mix;
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const SHORT_GRASS: &str = "minecraft:short_grass";
const FERN: &str = "minecraft:fern";
const TALL_GRASS_LOWER: &str = "minecraft:tall_grass[half=lower]";
const TALL_GRASS_UPPER: &str = "minecraft:tall_grass[half=upper]";
const LARGE_FERN_LOWER: &str = "minecraft:large_fern[half=lower]";
const LARGE_FERN_UPPER: &str = "minecraft:large_fern[half=upper]";

/// The meadow patches' flowers: vanilla `flower_meadow` without its grasses.
const MEADOW_FLOWERS: &[&str] = &[
    "minecraft:allium",
    "minecraft:poppy",
    "minecraft:azure_bluet",
    "minecraft:dandelion",
    "minecraft:cornflower",
    "minecraft:oxeye_daisy",
];
/// The Cloud Canopy glades' flowers (Java `EpicFlowerSources`).
const GLADE_FLOWERS: &[&str] = &["minecraft:blue_orchid", "minecraft:azure_bluet", "minecraft:lily_of_the_valley"];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    SHORT_GRASS,
    FERN,
    TALL_GRASS_LOWER,
    TALL_GRASS_UPPER,
    LARGE_FERN_LOWER,
    LARGE_FERN_UPPER,
    "minecraft:allium",
    "minecraft:poppy",
    "minecraft:azure_bluet",
    "minecraft:dandelion",
    "minecraft:cornflower",
    "minecraft:oxeye_daisy",
    "minecraft:blue_orchid",
    "minecraft:lily_of_the_valley",
    cover::GRASS_BLOCK,
];

pub const ENTRY: Entry = Entry { name: "grass", blocks: BLOCKS, new: |w| Box::new(Grass::new(w)) };

// Roles, in Java's `EpicGrassField.Role` order (the ordinal salts each draw).
const GRASS_BADLANDS: u32 = 0;
const GRASS_FOREST: u32 = 1;
const GRASS_JUNGLE: u32 = 2;
const GRASS_MEADOW: u32 = 3;
const GRASS_NORMAL: u32 = 4;
const GRASS_PLAIN: u32 = 5;
const GRASS_SAVANNA: u32 = 6;
const GRASS_TAIGA: u32 = 7;
const GRASS_TAIGA_2: u32 = 8;
const LARGE_FERN: u32 = 9;
const TALL_GRASS: u32 = 10;
const TALL_GRASS_2: u32 = 11;

/// The vanilla biomes carrying each role's root, in role order (from
/// `tools/gen_terrain_data.py --strips`, cave biomes left out).
const ROLES: &[&[&str]] = &[
    // patch_grass_badlands
    &[
        "badlands", "beach", "cold_ocean", "deep_cold_ocean", "deep_frozen_ocean", "deep_lukewarm_ocean",
        "deep_ocean", "desert", "eroded_badlands", "flower_forest", "frozen_ocean", "frozen_river", "ice_spikes",
        "lukewarm_ocean", "ocean", "river", "snowy_beach", "snowy_plains", "stony_shore", "warm_ocean",
        "windswept_forest", "windswept_gravelly_hills", "windswept_hills", "wooded_badlands",
    ],
    // patch_grass_forest
    &["birch_forest", "dark_forest", "forest", "old_growth_birch_forest", "pale_garden"],
    // patch_grass_jungle
    &["bamboo_jungle", "jungle", "sparse_jungle"],
    // patch_grass_meadow
    &["meadow"],
    // patch_grass_normal
    &["mangrove_swamp", "swamp", "windswept_savanna"],
    // patch_grass_plain
    &["cherry_grove", "plains", "sunflower_plains"],
    // patch_grass_savanna
    &["savanna", "savanna_plateau"],
    // patch_grass_taiga
    &["old_growth_pine_taiga", "old_growth_spruce_taiga"],
    // patch_grass_taiga_2
    &["snowy_taiga", "taiga"],
    // patch_large_fern
    &["old_growth_pine_taiga", "old_growth_spruce_taiga", "snowy_taiga", "taiga"],
    // patch_tall_grass
    &["savanna", "savanna_plateau"],
    // patch_tall_grass_2
    &["cherry_grove", "meadow", "plains", "sunflower_plains"],
];

/// Rarer, distinct two-block plants are tried before common short grass.
const ORDER: [u32; 12] = [
    LARGE_FERN,
    TALL_GRASS_2,
    TALL_GRASS,
    GRASS_JUNGLE,
    GRASS_TAIGA,
    GRASS_TAIGA_2,
    GRASS_FOREST,
    GRASS_MEADOW,
    GRASS_PLAIN,
    GRASS_SAVANNA,
    GRASS_BADLANDS,
    GRASS_NORMAL,
];

/// Each role's chance in 10,000.
fn rate(role: u32) -> u32 {
    match role {
        LARGE_FERN => 240,
        TALL_GRASS | TALL_GRASS_2 => 250,
        GRASS_JUNGLE => 4100,
        GRASS_TAIGA | GRASS_TAIGA_2 => 3000,
        GRASS_FOREST => 3600,
        GRASS_MEADOW => 4600,
        GRASS_PLAIN => 4300,
        GRASS_SAVANNA => 2700,
        GRASS_BADLANDS => 1000,
        _ => 2900, // GRASS_NORMAL
    }
}

/// Java's `EpicGrassField` grid: 3-block cells, salt "R2SGRASS".
const GRID: Scatter = Scatter { salt: 0x5232_5347_5241_5353, cell: 3, jitter: 3, shift_x: 8, shift_z: 20 };

pub struct Grass {
    seed: u64,
    roles: Roles,
}

impl Grass {
    pub fn new(world: &World) -> Self {
        Self { seed: world.seed, roles: Roles::new(ROLES) }
    }

    /// The grid plant of a candidate column with cell hash `h`, as (lower, upper).
    fn grid_plant(&self, h: u64, biome: u16) -> Option<(&'static str, Option<&'static str>)> {
        let mask = self.roles.of(biome);
        if mask == 0 {
            return None;
        }
        for role in ORDER {
            if mask & (1 << role) == 0 {
                continue;
            }
            let decision = mix(h ^ mix(role as u64 + 1));
            if cover::bound(decision, 10_000) >= rate(role) {
                continue;
            }
            return Some(match role {
                LARGE_FERN => (LARGE_FERN_LOWER, Some(LARGE_FERN_UPPER)),
                TALL_GRASS | TALL_GRASS_2 => (TALL_GRASS_LOWER, Some(TALL_GRASS_UPPER)),
                GRASS_JUNGLE if cover::bound(decision >> 8, 4) == 0 => (FERN, None),
                GRASS_TAIGA | GRASS_TAIGA_2 if cover::bound(decision >> 8, 5) != 0 => (FERN, None),
                _ => (SHORT_GRASS, None),
            });
        }
        None
    }

    /// The patch plant of column (x, z) in `profile`'s biome, as (lower, upper).
    fn patch_plant(&self, profile: Profile, x: i32, z: i32) -> Option<(&'static str, Option<&'static str>)> {
        let p = cover::patch_plant(self.seed, profile, x, z)?;
        Some(match p.kind {
            PatchKind::ShortGrass => (SHORT_GRASS, None),
            PatchKind::Fern => (FERN, None),
            PatchKind::TallGrass => (TALL_GRASS_LOWER, Some(TALL_GRASS_UPPER)),
            PatchKind::LargeFern => (LARGE_FERN_LOWER, Some(LARGE_FERN_UPPER)),
            PatchKind::Flower => {
                let palette = match profile {
                    Profile::Meadow => MEADOW_FLOWERS,
                    Profile::CloudGlade => GLADE_FLOWERS,
                };
                let i = cover::bound(mix(p.palette ^ cover::PATCH_COLOUR), palette.len() as u32);
                (palette[i as usize], None)
            }
        })
    }
}

impl Family for Grass {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk) || chunk.any_biome(|b| Profile::of(b).is_some())
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let bed = Bed::of(column.biome);
        if column.wet || !bed.green() || !cover::room(floor, 2) {
            return;
        }
        let plant = match Profile::of(column.biome) {
            // Meadows grow patches only (Java requires the meadow grass role there).
            Some(Profile::Meadow) if !self.roles.has(column.biome, GRASS_MEADOW) => None,
            Some(profile) => self.patch_plant(profile, x, z),
            None => GRID.at(self.seed, x, z).and_then(|h| self.grid_plant(h, column.biome)),
        };
        if let Some((lower, upper)) = plant {
            cover::plant(out, floor, bed, lower, upper);
        }
    }
}
