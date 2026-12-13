//! Biome choice: from climate, height and water at the surface, and by 3-D cave
//! zone underground (`caves::cave_biome`). GoudaTry's own biome families (Redwood,
//! Cloud Canopy, the regional landforms) replace and extend this list later.
//!
//! **Ground classes.** Vanilla's surface rules can read a block's biome but none of
//! our column data (slope, river banks, sediment). So each land biome also comes in
//! four ground-class variants, `goudatry:<biome>_cliffs`, `_scree`, `_banks` and
//! `_riverside`, chosen per quart by [`ground`]. They are exact copies of the base
//! biome (same trees, mobs and colours, same tags), and the surface rules
//! (`goudatry:overworld/ground`, written by `tools/gen_terrain_data.py`) give each
//! class its own ground. Far terrain runs the same rules, so it shows them too.
//!
//! **Regional landforms.** Where a region of `landforms` owns the surface, the
//! quart takes that region's biome for its material, `goudatry:<region>_<material>`
//! (`grand_canyon_strata`, `dune_sea_oasis`, ...): the same channel, so the data
//! pack's surface rules can lay each region's own ground. They follow the ground
//! variants in index order.
//!
//! Every biome here is GoudaTry's own copy of a vanilla one
//! (`tools/gen_terrain_data.py`), so the mod can change them without touching other
//! world types: the copies leave out vanilla's ores (`ores` places its own), and the
//! water and ore structures may only start in them. The rivers (which also cover
//! lakes) and the deep oceans mark the columns whose water the noise generator
//! can't place: the `goudatry:wild_water` structure starts only there.

use super::density::floor_top;
use super::landforms::{Material, Region};
use super::geography::SEA_LEVEL;
use super::{Sample, World};

/// The base biomes, in index order. Ground-class variants follow them
/// (see [`biome_ids`]).
pub const BIOMES: &[&str] = &[
    "goudatry:ocean",               // 0
    "goudatry:deep_ocean",          // 1
    "goudatry:frozen_ocean",        // 2
    "goudatry:warm_ocean",          // 3
    "goudatry:beach",               // 4
    "goudatry:river",               // 5
    "goudatry:plains",              // 6
    "goudatry:forest",              // 7
    "goudatry:birch_forest",        // 8
    "goudatry:dark_forest",         // 9
    "goudatry:taiga",               // 10
    "goudatry:snowy_plains",        // 11
    "goudatry:desert",              // 12
    "goudatry:savanna",             // 13
    "goudatry:jungle",              // 14
    "goudatry:bamboo_jungle",       // 15
    "goudatry:swamp",               // 16
    "goudatry:meadow",              // 17
    "goudatry:grove",               // 18
    "goudatry:snowy_slopes",        // 19
    "goudatry:jagged_peaks",        // 20
    "goudatry:stony_shore",         // 21
    "goudatry:pale_garden",         // 22
    "goudatry:frozen_river",        // 23
    "goudatry:deep_frozen_ocean",   // 24
    "goudatry:lush_caves",          // 25
    "goudatry:dripstone_caves",     // 26
    "goudatry:deep_dark",           // 27
];

/// Land biomes that come in ground-class variants, by base index. Keep in step
/// with `LAND` in `tools/gen_terrain_data.py`.
pub const LAND: &[u16] = &[6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22];

/// What a land column's ground is like, beyond its biome's own soils.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Bare rock faces: steep slopes and the high mountain walls.
    Cliffs = 0,
    /// Loose stone and gravel on the high, middling slopes.
    Scree = 1,
    /// Sand, gravel and clay at river and lake edges and on alluvial flats.
    Banks = 2,
    /// Moss, coarse dirt and mud in the wet band beside rivers.
    Riverside = 3,
}

/// Suffix of each ground class's biome ids, in `Ground` order. Keep in step with
/// `GROUNDS` in `tools/gen_terrain_data.py`.
pub const GROUNDS: &[&str] = &["cliffs", "scree", "banks", "riverside"];

/// Every biome id this source can place, in index order: the bases, then each
/// ground class's variants of the land biomes.
pub fn biome_ids() -> Vec<String> {
    let mut ids: Vec<String> = BIOMES.iter().map(|b| b.to_string()).collect();
    for g in GROUNDS {
        for &b in LAND {
            ids.push(format!("{}_{g}", BIOMES[b as usize]));
        }
    }
    for r in Region::ALL {
        for m in r.materials() {
            ids.push(format!("goudatry:{}_{m}", r.name()));
        }
    }
    ids
}

/// Whether biome index `b` is a region's (see [`region_biome`]).
pub fn is_region(b: u16) -> bool {
    b as usize >= BIOMES.len() + GROUNDS.len() * LAND.len()
}

/// The index of a region's biome for one of its materials.
pub fn region_biome(m: Material) -> u16 {
    let mut i = BIOMES.len() + GROUNDS.len() * LAND.len();
    for r in Region::ALL {
        if r == m.region {
            return (i + m.index as usize) as u16;
        }
        i += r.materials().len();
    }
    unreachable!("every region is in Region::ALL")
}

/// The base biome of index `b`: a ground-class variant's land biome, else `b`
/// itself (bases and region biomes).
pub fn base_of(b: u16) -> u16 {
    let i = b as usize;
    let first = BIOMES.len();
    if (first..first + GROUNDS.len() * LAND.len()).contains(&i) { LAND[(i - first) % LAND.len()] } else { b }
}

/// The ground class of index `b`, if it is a ground-class variant.
pub fn ground_of(b: u16) -> Option<Ground> {
    let i = (b as usize).checked_sub(BIOMES.len())?;
    match i / LAND.len() {
        0 => Some(Ground::Cliffs),
        1 => Some(Ground::Scree),
        2 => Some(Ground::Banks),
        3 => Some(Ground::Riverside),
        _ => None,
    }
}

/// The index of `base`'s variant for ground class `g` (`base` itself when it has none).
pub fn variant(base: u16, g: Ground) -> u16 {
    match LAND.iter().position(|&b| b == base) {
        Some(i) => (BIOMES.len() + g as usize * LAND.len() + i) as u16,
        None => base,
    }
}

pub const DEEP_OCEAN: u16 = 1;
pub const RIVER: u16 = 5;
pub const SNOWY_SLOPES: u16 = 19;
pub const JAGGED_PEAKS: u16 = 20;
pub const FROZEN_RIVER: u16 = 23;
pub const DEEP_FROZEN_OCEAN: u16 = 24;
pub const LUSH_CAVES: u16 = 25;
pub const DRIPSTONE_CAVES: u16 = 26;
pub const DEEP_DARK: u16 = 27;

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
/// can start in. A land biome then takes the variant of its centre column's
/// ground class.
pub fn quart_biome(world: &World, qx: i32, qz: i32) -> u16 {
    let (x0, z0) = ((qx * 4) as f64, (qz * 4) as f64);
    let (cx, cz) = (x0 + 2.0, z0 + 2.0);
    let centre = biome_at(world, cx, cz);
    if is_wild_water(centre) {
        return centre;
    }
    for (dx, dz) in [(0.0, 0.0), (3.0, 0.0), (0.0, 3.0), (3.0, 3.0)] {
        let (x, z) = (x0 + dx, z0 + dz);
        if let Some(b) = wild_water_biome(world, &world.sample(x, z), x, z) {
            return b;
        }
    }
    let s = world.sample(cx, cz);
    if let Some(m) = world.landforms.material(&s, cx, cz) {
        return region_biome(m);
    }
    if !LAND.contains(&centre) {
        return centre;
    }
    match ground(world, &s, cx, cz) {
        Some(g) => variant(centre, g),
        None => centre,
    }
}

/// The ground class of a dry land column, if it has one; `None` is the biome's
/// own soil. The Java Wild Overworld's rules (`EpicTerrainRules.material` and
/// `EpicSurfaceVariety`), with heights above sea level:
///
/// - banks: up to 4 blocks past a river (3+ wide) or lake edge and at most 3.5
///   above its water, and sandy or gravelly alluvial flats;
/// - riverside: the wet vegetation band beside rivers;
/// - snowfields: above the snowline, gentle ground keeps its snow biome's ground;
/// - cliffs: slopes steeper than 0.83, or 0.46 above 490, or 0.25 just under the
///   snowline above 660;
/// - scree: slopes over 0.28 above 290, and lowland slopes over 0.70.
pub fn ground(world: &World, s: &Sample, x: f64, z: f64) -> Option<Ground> {
    if s.ocean() || land_water(s) {
        return None;
    }
    let y = s.floor_y;
    let altitude = y - SEA_LEVEL as f64;
    if altitude < 320.0 {
        if let Some(b) = world.drainage.bank(x, z, 6.0) {
            if b.gap < 4.0 && y - b.water_y <= 3.5 {
                return Some(Ground::Banks);
            }
        }
    }
    if !s.delta && s.riparian > 0.63 && s.sediment < 0.47 {
        return Some(Ground::Riverside);
    }
    if s.sediment > 0.48 && altitude < 275.0 {
        return Some(Ground::Banks);
    }
    let slope = world.geography.slope(x, z);
    let above_snow = y - world.geography.snowline_y(x, z);
    if above_snow > 0.0 && (slope < 0.67 || (above_snow > 175.0 && slope < 1.08)) {
        return None;
    }
    if slope > 0.83 || (altitude > 490.0 && slope > 0.46) {
        return Some(Ground::Cliffs);
    }
    if altitude > 290.0 && slope > 0.28 {
        return Some(Ground::Scree);
    }
    if altitude > 660.0 && above_snow > -65.0 && slope > 0.25 {
        return Some(Ground::Cliffs);
    }
    if slope > 0.70 {
        return Some(Ground::Scree);
    }
    None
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
            DEEP_OCEAN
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
