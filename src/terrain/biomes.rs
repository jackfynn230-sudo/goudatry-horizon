//! Biome choice for the vertical slice: vanilla biome ids from climate,
//! height and water. GoudaTry's own biome families (Redwood, Cloud Canopy,
//! the regional landforms) replace and extend this list later.
//!
//! Four biomes are GoudaTry's own copies of vanilla ones: the rivers (which also
//! cover lakes) and the deep oceans. They mark the columns whose water the noise
//! generator can't place, and the `goudatry:wild_water` structure may only start
//! in them, so it never runs in a world of another preset.

use super::density::floor_top;
use super::geography::SEA_LEVEL;
use super::{Sample, World};

/// Every biome this source can place, in index order.
pub const BIOMES: &[&str] = &[
    "minecraft:ocean",              // 0
    "minecraft:deep_ocean",         // 1
    "minecraft:frozen_ocean",       // 2
    "minecraft:warm_ocean",         // 3
    "minecraft:beach",              // 4
    "goudatry:river",               // 5
    "minecraft:plains",             // 6
    "minecraft:forest",             // 7
    "minecraft:birch_forest",       // 8
    "minecraft:dark_forest",        // 9
    "minecraft:taiga",              // 10
    "minecraft:snowy_plains",       // 11
    "minecraft:desert",             // 12
    "minecraft:savanna",            // 13
    "minecraft:jungle",             // 14
    "minecraft:bamboo_jungle",      // 15
    "minecraft:swamp",              // 16
    "minecraft:meadow",             // 17
    "minecraft:grove",              // 18
    "minecraft:snowy_slopes",       // 19
    "minecraft:jagged_peaks",       // 20
    "minecraft:stony_shore",        // 21
    "minecraft:pale_garden",        // 22
    "goudatry:frozen_river",        // 23
    "goudatry:deep_ocean",          // 24
    "goudatry:deep_frozen_ocean",   // 25
];

pub const RIVER: u16 = 5;
pub const FROZEN_RIVER: u16 = 23;
pub const DEEP_OCEAN: u16 = 24;
pub const DEEP_FROZEN_OCEAN: u16 = 25;

/// Below this y, open fluid from the noise generator is lava (vanilla's global
/// fluid rule), so the water structure replaces it with sea.
pub const LAVA_LINE: i32 = -54;
/// Oceans whose floor is below this get a deep-ocean biome of ours: 40 blocks of
/// margin above the lava line, so every column that needs fixing is covered.
const DEEP_FLOOR: i32 = LAVA_LINE + 40;
/// Water this cold gets the frozen variants, which freeze their surface.
const COLD: f64 = 0.18;

/// Whether a biome index is one of the water-structure biomes.
pub fn is_wild_water(biome: u16) -> bool {
    matches!(biome, RIVER | FROZEN_RIVER | DEEP_OCEAN | DEEP_FROZEN_OCEAN)
}

/// A land column with a river or lake surface above its floor.
pub fn land_water(s: &Sample) -> bool {
    !s.ocean() && s.water_y.is_some_and(|w| w > floor_top(s) as f64)
}

/// The water-structure biome a column needs, if any.
fn wild_water_biome(world: &World, s: &Sample, x: f64, z: f64) -> Option<u16> {
    let deep = s.ocean() && floor_top(s) < DEEP_FLOOR;
    if !deep && !land_water(s) {
        return None;
    }
    let cold = world.climate.temperature(x, z) < COLD;
    Some(match (deep, cold) {
        (true, true) => DEEP_FROZEN_OCEAN,
        (true, false) => DEEP_OCEAN,
        (false, true) => FROZEN_RIVER,
        (false, false) => RIVER,
    })
}

/// Biome of the quart column (qx, qz): its centre column's, widened so that a
/// quart any of whose corner columns needs the water structure gets its biome.
/// That way a chunk with water to place almost always has a quart the structure
/// can start in.
pub fn quart_biome(world: &World, qx: i32, qz: i32) -> u16 {
    let (x0, z0) = ((qx * 4) as f64, (qz * 4) as f64);
    let centre = biome_at(world, x0 + 2.0, z0 + 2.0);
    if is_wild_water(centre) {
        return centre;
    }
    for (dx, dz) in [(0.0, 0.0), (3.0, 0.0), (0.0, 3.0), (3.0, 3.0)] {
        let (x, z) = (x0 + dx, z0 + dz);
        if let Some(b) = wild_water_biome(world, &world.sample(x, z), x, z) {
            return b;
        }
    }
    centre
}

/// Index into [`BIOMES`] for the column at block (x, z).
pub fn biome_at(world: &World, x: f64, z: f64) -> u16 {
    let s = world.sample(x, z);
    let t = world.climate.temperature(x, z);
    let m = world.climate.moisture(x, z);
    let y = s.floor_y;

    if let Some(b) = wild_water_biome(world, &s, x, z) {
        return b;
    }
    if s.ocean() {
        return if t < COLD {
            2
        } else if s.water_depth() > 160.0 {
            1
        } else if t > 0.8 {
            3
        } else {
            0
        };
    }
    let snowline = world.geography.snowline_y(x, z);
    if y > snowline + 120.0 {
        return 20;
    }
    if y > snowline {
        return 19;
    }
    if y > snowline - 140.0 {
        return if t < 0.4 { 18 } else { 17 };
    }
    if y < SEA_LEVEL as f64 + 4.0 && s.base.continentalness < 0.12 {
        return if world.geography.slope(x, z) > 1.0 { 21 } else { 4 };
    }
    if t < 0.18 {
        return 11;
    }
    if t < 0.35 {
        return 10;
    }
    if t > 0.78 {
        return if m > 0.6 {
            if world.climate.bamboo(x, z) > 0.55 { 15 } else { 14 }
        } else if m > 0.35 {
            13
        } else {
            12
        };
    }
    if m > 0.72 && y < SEA_LEVEL as f64 + 40.0 {
        return 16;
    }
    if m > 0.62 {
        return if world.climate.pale(x, z) > 0.7 { 22 } else { 9 };
    }
    if m > 0.45 {
        return 7;
    }
    if m > 0.33 {
        return 8;
    }
    6
}
