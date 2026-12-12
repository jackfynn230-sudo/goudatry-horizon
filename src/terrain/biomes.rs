//! Biome choice for the vertical slice: vanilla biome ids from climate,
//! height and water. GoudaTry's own biome families (Redwood, Cloud Canopy,
//! the regional landforms) replace and extend this list later.

use super::geography::SEA_LEVEL;
use super::World;

/// Every biome this source can place, in index order.
pub const BIOMES: &[&str] = &[
    "minecraft:ocean",              // 0
    "minecraft:deep_ocean",         // 1
    "minecraft:frozen_ocean",       // 2
    "minecraft:warm_ocean",         // 3
    "minecraft:beach",              // 4
    "minecraft:river",              // 5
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
    "minecraft:frozen_river",       // 23
];

/// Index into [`BIOMES`] for the column at block (x, z).
pub fn biome_at(world: &World, x: f64, z: f64) -> u16 {
    let s = world.sample(x, z);
    let t = world.climate.temperature(x, z);
    let m = world.climate.moisture(x, z);
    let y = s.floor_y;

    if s.ocean() {
        return if t < 0.18 {
            2
        } else if s.water_depth() > 160.0 {
            1
        } else if t > 0.8 {
            3
        } else {
            0
        };
    }
    if s.water_y.is_some() && !s.lake && s.river > 0.0 {
        return if t < 0.18 { 23 } else { 5 };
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
