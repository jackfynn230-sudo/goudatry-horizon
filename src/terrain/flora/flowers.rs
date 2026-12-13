//! Flowers, petals and wildflowers (Java `EpicFlowerField` / `EpicFlowerNative`)
//! and the special plants: sunflowers, leaf litter and firefly bushes (Java
//! `EpicSpecialField` / `EpicSpecialNative`).
//!
//! - **Flowers.** One candidate column per 3x3 cell. The biome's flower roles
//!   (the vanilla `flower_*`, `pale_garden_flowers` and `wildflowers_*` roots it
//!   carries) are tried in Java's order, cherry petals first and the default
//!   poppies last, each with its own draw (11% to 59%), and the plant is picked
//!   from the role's vanilla palette: oriented, counted petals and wildflowers
//!   included. Meadows and Cloud Canopy glades grow their flowers in the grass
//!   family's patches instead.
//! - **Special plants.** One candidate per 4x4 cell (in its first 3x3 columns, as
//!   in Java): sunflower pairs in sunflower plains, leaf litter on grass in dark
//!   forests, and firefly bushes in swamps and, beside real water, almost
//!   everywhere (the only place this family probes neighbour columns).
//! - **Placement.** Air only, on green ground, never in water; sunflowers whole.
//!   Closed eyeblossoms are placed as they are (Java scheduled a tick to open them
//!   at night; their random tick does that here).


use super::cover::{self, Bed, Profile, Roles, Scatter};
use super::super::noise::mix;
use super::super::World;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

/// Declares each palette and `BLOCKS`, every block of every palette.
macro_rules! palettes {
    ($($name:ident = [$($block:literal),* $(,)?];)*) => {
        $(const $name: &[&str] = &[$($block),*];)*
        /// Every block the family's runs name.
        pub const BLOCKS: &[&str] = &[$($($block,)*)* "minecraft:grass_block"];
    };
}

palettes! {
    PETALS = [
        "minecraft:pink_petals[facing=north,flower_amount=1]", "minecraft:pink_petals[facing=east,flower_amount=1]",
        "minecraft:pink_petals[facing=south,flower_amount=1]", "minecraft:pink_petals[facing=west,flower_amount=1]",
        "minecraft:pink_petals[facing=north,flower_amount=2]", "minecraft:pink_petals[facing=east,flower_amount=2]",
        "minecraft:pink_petals[facing=south,flower_amount=2]", "minecraft:pink_petals[facing=west,flower_amount=2]",
        "minecraft:pink_petals[facing=north,flower_amount=3]", "minecraft:pink_petals[facing=east,flower_amount=3]",
        "minecraft:pink_petals[facing=south,flower_amount=3]", "minecraft:pink_petals[facing=west,flower_amount=3]",
        "minecraft:pink_petals[facing=north,flower_amount=4]", "minecraft:pink_petals[facing=east,flower_amount=4]",
        "minecraft:pink_petals[facing=south,flower_amount=4]", "minecraft:pink_petals[facing=west,flower_amount=4]",
    ];
    WILDFLOWERS = [
        "minecraft:wildflowers[facing=north,flower_amount=1]", "minecraft:wildflowers[facing=east,flower_amount=1]",
        "minecraft:wildflowers[facing=south,flower_amount=1]", "minecraft:wildflowers[facing=west,flower_amount=1]",
        "minecraft:wildflowers[facing=north,flower_amount=2]", "minecraft:wildflowers[facing=east,flower_amount=2]",
        "minecraft:wildflowers[facing=south,flower_amount=2]", "minecraft:wildflowers[facing=west,flower_amount=2]",
        "minecraft:wildflowers[facing=north,flower_amount=3]", "minecraft:wildflowers[facing=east,flower_amount=3]",
        "minecraft:wildflowers[facing=south,flower_amount=3]", "minecraft:wildflowers[facing=west,flower_amount=3]",
        "minecraft:wildflowers[facing=north,flower_amount=4]", "minecraft:wildflowers[facing=east,flower_amount=4]",
        "minecraft:wildflowers[facing=south,flower_amount=4]", "minecraft:wildflowers[facing=west,flower_amount=4]",
    ];
    LITTER = [
        "minecraft:leaf_litter[facing=north,segment_amount=1]", "minecraft:leaf_litter[facing=east,segment_amount=1]",
        "minecraft:leaf_litter[facing=south,segment_amount=1]", "minecraft:leaf_litter[facing=west,segment_amount=1]",
        "minecraft:leaf_litter[facing=north,segment_amount=2]", "minecraft:leaf_litter[facing=east,segment_amount=2]",
        "minecraft:leaf_litter[facing=south,segment_amount=2]", "minecraft:leaf_litter[facing=west,segment_amount=2]",
        "minecraft:leaf_litter[facing=north,segment_amount=3]", "minecraft:leaf_litter[facing=east,segment_amount=3]",
        "minecraft:leaf_litter[facing=south,segment_amount=3]", "minecraft:leaf_litter[facing=west,segment_amount=3]",
    ];
    DEFAULT_FLOWERS = ["minecraft:poppy", "minecraft:poppy", "minecraft:dandelion"];
    FOREST_FLOWERS = [
        "minecraft:dandelion", "minecraft:poppy", "minecraft:allium", "minecraft:azure_bluet",
        "minecraft:red_tulip", "minecraft:orange_tulip", "minecraft:white_tulip", "minecraft:pink_tulip",
        "minecraft:oxeye_daisy", "minecraft:cornflower", "minecraft:lily_of_the_valley",
    ];
    PLAINS_FLOWERS = [
        "minecraft:dandelion", "minecraft:poppy", "minecraft:azure_bluet", "minecraft:oxeye_daisy",
        "minecraft:cornflower", "minecraft:orange_tulip", "minecraft:red_tulip", "minecraft:pink_tulip",
        "minecraft:white_tulip",
    ];
    EYEBLOSSOMS = ["minecraft:closed_eyeblossom"];
    SWAMP_FLOWERS = ["minecraft:blue_orchid"];
    SUNFLOWER = ["minecraft:sunflower[half=lower]", "minecraft:sunflower[half=upper]"];
    FIREFLY = ["minecraft:firefly_bush"];
}

pub const ENTRY: Entry = Entry { name: "flowers", blocks: BLOCKS, new: |w| Box::new(Flowers::new(w)) };

// Flower roles, in Java's `EpicFlowerField.Role` order (the ordinal salts each
// draw). The meadow roles (`flower_meadow`, `wildflowers_meadow`) only ever
// colour the meadow patches, which the grass family places.
const CHERRY: u32 = 0;
const DEFAULT: u32 = 1;
const FLOWER_FOREST: u32 = 2;
const PALE_GARDEN: u32 = 4;
const PLAINS: u32 = 5;
const SWAMP: u32 = 6;
const WARM: u32 = 7;
const PALE_GARDEN_FLOWERS: u32 = 8;
const WILDFLOWERS_BIRCH_FOREST: u32 = 9;

/// The vanilla biomes carrying each flower role's root, by role ordinal (from
/// `tools/gen_terrain_data.py --strips`); the meadow roles are left empty.
const FLOWER_ROLES: &[&[&str]] = &[
    // flower_cherry
    &["cherry_grove"],
    // flower_default
    &[
        "beach", "birch_forest", "cold_ocean", "dark_forest", "deep_cold_ocean", "deep_frozen_ocean",
        "deep_lukewarm_ocean", "deep_ocean", "desert", "forest", "frozen_ocean", "frozen_river", "ice_spikes",
        "lukewarm_ocean", "ocean", "old_growth_birch_forest", "old_growth_pine_taiga", "old_growth_spruce_taiga",
        "river", "snowy_beach", "snowy_plains", "snowy_taiga", "stony_shore", "taiga", "warm_ocean",
        "windswept_forest", "windswept_gravelly_hills", "windswept_hills", "windswept_savanna",
    ],
    // flower_flower_forest
    &["flower_forest"],
    // flower_meadow (patches only)
    &[],
    // flower_pale_garden
    &["pale_garden"],
    // flower_plains
    &["plains", "sunflower_plains"],
    // flower_swamp
    &["swamp"],
    // flower_warm
    &["bamboo_jungle", "jungle", "savanna", "savanna_plateau", "sparse_jungle"],
    // pale_garden_flowers
    &["pale_garden"],
    // wildflowers_birch_forest
    &["birch_forest", "old_growth_birch_forest"],
];

const FLOWER_ORDER: [u32; 9] = [
    CHERRY,
    PALE_GARDEN_FLOWERS,
    WILDFLOWERS_BIRCH_FOREST,
    FLOWER_FOREST,
    PLAINS,
    SWAMP,
    PALE_GARDEN,
    WARM,
    DEFAULT,
];

/// A flower role's chance in 10,000 and its palette.
fn flower(role: u32) -> (u32, &'static [&'static str]) {
    match role {
        CHERRY => (5300, PETALS),
        WILDFLOWERS_BIRCH_FOREST => (3800, WILDFLOWERS),
        FLOWER_FOREST => (5900, FOREST_FLOWERS),
        PLAINS => (3300, PLAINS_FLOWERS),
        PALE_GARDEN_FLOWERS => (3600, EYEBLOSSOMS),
        PALE_GARDEN => (1100, EYEBLOSSOMS),
        SWAMP => (2300, SWAMP_FLOWERS),
        WARM => (1800, DEFAULT_FLOWERS),
        _ => (1600, DEFAULT_FLOWERS), // DEFAULT
    }
}

// Special roles, in Java's `EpicSpecialField.Role` order.
const SUNFLOWERS: u32 = 0;
const LEAF_LITTER: u32 = 1;
const FIREFLY_WATER: u32 = 2;
const FIREFLY_WATER_SWAMP: u32 = 3;
const FIREFLY_SWAMP: u32 = 4;

const SPECIAL_ROLES: &[&[&str]] = &[
    // patch_sunflower
    &["sunflower_plains"],
    // patch_leaf_litter
    &["dark_forest"],
    // patch_firefly_bush_near_water
    &[
        "badlands", "bamboo_jungle", "beach", "birch_forest", "cold_ocean", "dark_forest", "deep_cold_ocean",
        "deep_frozen_ocean", "deep_lukewarm_ocean", "deep_ocean", "eroded_badlands", "flower_forest", "forest",
        "frozen_ocean", "frozen_river", "ice_spikes", "jungle", "lukewarm_ocean", "mangrove_swamp",
        "mushroom_fields", "ocean", "old_growth_birch_forest", "old_growth_pine_taiga", "old_growth_spruce_taiga",
        "pale_garden", "plains", "river", "savanna", "savanna_plateau", "snowy_beach", "snowy_plains",
        "snowy_taiga", "sparse_jungle", "stony_shore", "sunflower_plains", "taiga", "warm_ocean",
        "windswept_forest", "windswept_gravelly_hills", "windswept_hills", "windswept_savanna", "wooded_badlands",
    ],
    // patch_firefly_bush_near_water_swamp
    &["swamp"],
    // patch_firefly_bush_swamp
    &["swamp"],
];

const SPECIAL_ORDER: [u32; 5] = [SUNFLOWERS, LEAF_LITTER, FIREFLY_WATER_SWAMP, FIREFLY_WATER, FIREFLY_SWAMP];

/// A special role's chance in 10,000.
fn special_rate(role: u32) -> u32 {
    match role {
        SUNFLOWERS => 1200,
        LEAF_LITTER => 3400,
        FIREFLY_WATER | FIREFLY_WATER_SWAMP => 6500,
        _ => 1700, // FIREFLY_SWAMP
    }
}

/// Java's flower grid: 3-block cells, salt "R2TFLOWE".
const FLOWER_GRID: Scatter = Scatter { salt: 0x5232_5446_4C4F_5745, cell: 3, jitter: 3, shift_x: 10, shift_z: 25 };
/// Java's special grid: 4-block cells (candidates in the first 3x3), salt "R2USPECL".
const SPECIAL_GRID: Scatter = Scatter { salt: 0x5232_5553_5045_434C, cell: 4, jitter: 3, shift_x: 10, shift_z: 25 };
/// Salt of a palette pick.
const PICK: u64 = 0x5151_5ABC;

pub struct Flowers {
    world: World,
    flowers: Roles,
    specials: Roles,
}

impl Flowers {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), flowers: Roles::new(FLOWER_ROLES), specials: Roles::new(SPECIAL_ROLES) }
    }

    /// The grid flower of a candidate column with cell hash `h`.
    fn flower(&self, h: u64, biome: u16) -> Option<&'static str> {
        let mask = self.flowers.of(biome);
        for role in FLOWER_ORDER {
            if mask & (1 << role) == 0 {
                continue;
            }
            let (chance, palette) = flower(role);
            let decision = mix(h ^ mix(role as u64 + 10));
            if cover::bound(decision, 10_000) >= chance {
                continue;
            }
            return Some(palette[cover::bound(mix(decision ^ PICK), palette.len() as u32) as usize]);
        }
        None
    }

    /// The special plant of a candidate column with cell hash `h`, as (lower, upper).
    fn special(&self, h: u64, column: &ColumnInfo) -> Option<(&'static str, Option<&'static str>)> {
        let mask = self.specials.of(column.biome);
        for role in SPECIAL_ORDER {
            if mask & (1 << role) == 0 {
                continue;
            }
            let decision = mix(h ^ mix(role as u64 + 10));
            if cover::bound(decision, 10_000) >= special_rate(role) {
                continue;
            }
            // Leaf litter wants a grass block: a mixed bed may be sand.
            if role == LEAF_LITTER && Bed::of(column.biome) != Bed::Green {
                continue;
            }
            if matches!(role, FIREFLY_WATER | FIREFLY_WATER_SWAMP)
                && !cover::water_beside(&self.world, column.x, column.z, column.floor)
            {
                continue;
            }
            return Some(match role {
                SUNFLOWERS => (SUNFLOWER[0], Some(SUNFLOWER[1])),
                LEAF_LITTER => (LITTER[cover::bound(mix(decision ^ PICK), LITTER.len() as u32) as usize], None),
                _ => (FIREFLY[0], None),
            });
        }
        None
    }
}

impl Family for Flowers {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.flowers.any(chunk) || self.specials.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let bed = Bed::of(column.biome);
        if column.wet || !bed.green() || !cover::room(floor, 2) {
            return;
        }
        let seed = self.world.seed;
        if Profile::of(column.biome).is_none() {
            if let Some(f) = FLOWER_GRID.at(seed, x, z).and_then(|h| self.flower(h, column.biome)) {
                cover::plant(out, floor, bed, f, None);
                return;
            }
        }
        if let Some((lower, upper)) = SPECIAL_GRID.at(seed, x, z).and_then(|h| self.special(h, column)) {
            cover::plant(out, floor, bed, lower, upper);
        }
    }
}
