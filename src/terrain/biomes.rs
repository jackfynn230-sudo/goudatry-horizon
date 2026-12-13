//! Biome choice: from climate, height and water at the surface, and by 3-D cave
//! zone underground (`caves::cave_biome`).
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
//! **Biome families** (pass 2, the Java Wild Overworld's later ecology versions)
//! follow the region biomes in index order ([`FAMILIES`], then the ground-class
//! variants of [`FAMILY_LAND`]), so every earlier index stays put. Regions win
//! over them; they win over the plain land choice. In Java's order of precedence:
//!
//! - **Volcanoes** (`EpicVolcanicRegions`): a column on a cone
//!   (`Geography::volcanoes`) takes `goudatry:volcanic_caldera` (basalt) or its
//!   blackstone, magma or ash biome, so the surface rules can lay that ground.
//! - **Cloud Canopy Highlands** (`EpicMegaBiomeRegions.cloud`): wet temperate
//!   uplands 340 to 1,210 above the sea where `Geography::cloud_highland` is over
//!   0.37. Their snowline is raised to old Y 1,210 (`y(1210)`), as in Java.
//! - **Titan Redwood Valley** (`EpicMegaBiomeRegions.redwood`): humid temperate
//!   forest provinces 24 to 290 above the sea, from a 5,500-block field.
//! - **Habitat variants** (`EpicHabitatBiomes`): each base biome splits into its
//!   vanilla relatives by an irregular cell about 2,048 blocks across
//!   ([`habitat_cell`], Java `EpicNaturalLayout.patch`, 12 kinds of cell): forest
//!   into birch, flower, old-growth birch and windswept forest; plains into
//!   sunflower plains (and mushroom fields in one cell of twelve); snowy plains
//!   into ice spikes; desert into the three badlands; savanna into plateau and
//!   windswept; jungle into sparse jungle; the cold uplands into windswept and
//!   gravelly hills; peaks into frozen and stony peaks by temperature; cold
//!   beaches into snowy beach.
//! - **Resource rules** (`EpicResourceBiomes` v2-v3), in the land choice itself:
//!   mangrove swamp on hot wet lowland margins, cherry grove in mild meadows,
//!   old-growth pine taiga in wet taiga, snowy taiga in wet cold land.
//! - **Seas**: cold and lukewarm oceans and their deep forms by temperature, and
//!   the **Colossal Arctic** (`EpicArcticRegions`) in broad provinces of the cold
//!   and frozen seas at least 28 deep (icebergs come later).
//!
//! Every biome here is GoudaTry's own copy of a vanilla one
//! (`tools/gen_terrain_data.py`), so the mod can change them without touching other
//! world types: the copies leave out vanilla's ores (`ores` places its own), and the
//! water and ore structures may only start in them. The rivers (which also cover
//! lakes) and the deep oceans (and the Colossal Arctic) mark the columns whose
//! water the noise generator can't place: the `goudatry:wild_water` structure
//! starts only there.

use std::sync::OnceLock;

use super::density::floor_top;
use super::geography::{yf, SEA_LEVEL};
use super::landforms::{Material, Region};
use super::noise::{field01, mix, salt, value};
use super::volcanic::VolcanicGround;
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

/// The biome families, in [`Family`] order: their index is the first index after
/// the region biomes plus their place here (see [`family`]). Keep in step with
/// `HABITATS` and `PROVINCES` in `tools/gen_terrain_data.py`, which checks it.
pub const FAMILIES: &[&str] = &[
    "goudatry:mangrove_swamp",              // MangroveSwamp
    "goudatry:cherry_grove",                // CherryGrove
    "goudatry:old_growth_pine_taiga",       // OldGrowthPineTaiga
    "goudatry:old_growth_spruce_taiga",     // OldGrowthSpruceTaiga
    "goudatry:mushroom_fields",             // MushroomFields
    "goudatry:flower_forest",               // FlowerForest
    "goudatry:old_growth_birch_forest",     // OldGrowthBirchForest
    "goudatry:windswept_forest",            // WindsweptForest
    "goudatry:sunflower_plains",            // SunflowerPlains
    "goudatry:ice_spikes",                  // IceSpikes
    "goudatry:snowy_taiga",                 // SnowyTaiga
    "goudatry:sparse_jungle",               // SparseJungle
    "goudatry:savanna_plateau",             // SavannaPlateau
    "goudatry:windswept_savanna",           // WindsweptSavanna
    "goudatry:badlands",                    // Badlands
    "goudatry:eroded_badlands",             // ErodedBadlands
    "goudatry:wooded_badlands",             // WoodedBadlands
    "goudatry:windswept_hills",             // WindsweptHills
    "goudatry:windswept_gravelly_hills",    // WindsweptGravellyHills
    "goudatry:frozen_peaks",                // FrozenPeaks
    "goudatry:stony_peaks",                 // StonyPeaks
    "goudatry:snowy_beach",                 // SnowyBeach
    "goudatry:cold_ocean",                  // ColdOcean
    "goudatry:lukewarm_ocean",              // LukewarmOcean
    "goudatry:deep_cold_ocean",             // DeepColdOcean
    "goudatry:deep_lukewarm_ocean",         // DeepLukewarmOcean
    "goudatry:titan_redwood_valley",        // TitanRedwoodValley
    "goudatry:cloud_canopy_highlands",      // CloudCanopyHighlands
    "goudatry:colossal_arctic",             // ColossalArctic
    "goudatry:volcanic_caldera",            // VolcanicCaldera (basalt)
    "goudatry:volcanic_caldera_blackstone", // VolcanicCalderaBlackstone
    "goudatry:volcanic_caldera_magma",      // VolcanicCalderaMagma
    "goudatry:volcanic_caldera_ash",        // VolcanicCalderaAsh
];

/// A biome family (see the module docs), in [`FAMILIES`] order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum Family {
    MangroveSwamp,
    CherryGrove,
    OldGrowthPineTaiga,
    OldGrowthSpruceTaiga,
    MushroomFields,
    FlowerForest,
    OldGrowthBirchForest,
    WindsweptForest,
    SunflowerPlains,
    IceSpikes,
    SnowyTaiga,
    SparseJungle,
    SavannaPlateau,
    WindsweptSavanna,
    Badlands,
    ErodedBadlands,
    WoodedBadlands,
    WindsweptHills,
    WindsweptGravellyHills,
    FrozenPeaks,
    StonyPeaks,
    SnowyBeach,
    ColdOcean,
    LukewarmOcean,
    DeepColdOcean,
    DeepLukewarmOcean,
    TitanRedwoodValley,
    CloudCanopyHighlands,
    ColossalArctic,
    VolcanicCaldera,
    VolcanicCalderaBlackstone,
    VolcanicCalderaMagma,
    VolcanicCalderaAsh,
}

impl Family {
    pub const ALL: [Family; 33] = [
        Family::MangroveSwamp,
        Family::CherryGrove,
        Family::OldGrowthPineTaiga,
        Family::OldGrowthSpruceTaiga,
        Family::MushroomFields,
        Family::FlowerForest,
        Family::OldGrowthBirchForest,
        Family::WindsweptForest,
        Family::SunflowerPlains,
        Family::IceSpikes,
        Family::SnowyTaiga,
        Family::SparseJungle,
        Family::SavannaPlateau,
        Family::WindsweptSavanna,
        Family::Badlands,
        Family::ErodedBadlands,
        Family::WoodedBadlands,
        Family::WindsweptHills,
        Family::WindsweptGravellyHills,
        Family::FrozenPeaks,
        Family::StonyPeaks,
        Family::SnowyBeach,
        Family::ColdOcean,
        Family::LukewarmOcean,
        Family::DeepColdOcean,
        Family::DeepLukewarmOcean,
        Family::TitanRedwoodValley,
        Family::CloudCanopyHighlands,
        Family::ColossalArctic,
        Family::VolcanicCaldera,
        Family::VolcanicCalderaBlackstone,
        Family::VolcanicCalderaMagma,
        Family::VolcanicCalderaAsh,
    ];

    /// The biome id, `goudatry:<name>`.
    pub fn id(self) -> &'static str {
        FAMILIES[self as usize]
    }
}

/// Families that come in ground-class variants. Keep in step with `FAMILY_LAND`
/// in `tools/gen_terrain_data.py`, which checks it. The seas, the snowy beach
/// and the volcanoes have none: a volcano's ground is its own.
pub const FAMILY_LAND: &[Family] = &[
    Family::MangroveSwamp,
    Family::CherryGrove,
    Family::OldGrowthPineTaiga,
    Family::OldGrowthSpruceTaiga,
    Family::MushroomFields,
    Family::FlowerForest,
    Family::OldGrowthBirchForest,
    Family::WindsweptForest,
    Family::SunflowerPlains,
    Family::IceSpikes,
    Family::SnowyTaiga,
    Family::SparseJungle,
    Family::SavannaPlateau,
    Family::WindsweptSavanna,
    Family::Badlands,
    Family::ErodedBadlands,
    Family::WoodedBadlands,
    Family::WindsweptHills,
    Family::WindsweptGravellyHills,
    Family::FrozenPeaks,
    Family::StonyPeaks,
    Family::TitanRedwoodValley,
    Family::CloudCanopyHighlands,
];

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

const GROUND_ALL: [Ground; 4] = [Ground::Cliffs, Ground::Scree, Ground::Banks, Ground::Riverside];

/// Suffix of each ground class's biome ids, in `Ground` order. Keep in step with
/// `GROUNDS` in `tools/gen_terrain_data.py`.
pub const GROUNDS: &[&str] = &["cliffs", "scree", "banks", "riverside"];

/// First index of the region biomes.
const REGIONS_START: usize = BIOMES.len() + GROUNDS.len() * LAND.len();

/// First index of the families: just past the region biomes.
fn families_start() -> usize {
    static START: OnceLock<usize> = OnceLock::new();
    *START.get_or_init(|| REGIONS_START + Region::ALL.iter().map(|r| r.materials().len()).sum::<usize>())
}

/// First index of the families' ground-class variants.
fn family_grounds_start() -> usize {
    families_start() + FAMILIES.len()
}

/// Every biome id this source can place, in index order: the bases, then each
/// ground class's variants of the land biomes, the region biomes, the families
/// and each ground class's variants of the land families.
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
    ids.extend(FAMILIES.iter().map(|f| f.to_string()));
    for g in GROUNDS {
        for f in FAMILY_LAND {
            ids.push(format!("{}_{g}", f.id()));
        }
    }
    ids
}

/// The index of a family's biome.
pub fn family(f: Family) -> u16 {
    (families_start() + f as usize) as u16
}

/// The family of index `b`, if it is a family's own biome (not a ground variant).
pub fn family_of(b: u16) -> Option<Family> {
    let i = (b as usize).checked_sub(families_start())?;
    Family::ALL.get(i).copied()
}

/// Whether biome index `b` is a region's (see [`region_biome`]).
pub fn is_region(b: u16) -> bool {
    (REGIONS_START..families_start()).contains(&(b as usize))
}

/// The index of a region's biome for one of its materials.
pub fn region_biome(m: Material) -> u16 {
    let mut i = REGIONS_START;
    for r in Region::ALL {
        if r == m.region {
            return (i + m.index as usize) as u16;
        }
        i += r.materials().len();
    }
    unreachable!("every region is in Region::ALL")
}

/// The base biome of index `b`: a ground-class variant's land biome or land
/// family, else `b` itself (bases, region biomes and families).
pub fn base_of(b: u16) -> u16 {
    let i = b as usize;
    if (BIOMES.len()..REGIONS_START).contains(&i) {
        return LAND[(i - BIOMES.len()) % LAND.len()];
    }
    let first = family_grounds_start();
    if (first..first + GROUNDS.len() * FAMILY_LAND.len()).contains(&i) {
        return family(FAMILY_LAND[(i - first) % FAMILY_LAND.len()]);
    }
    b
}

/// The ground class of index `b`, if it is a ground-class variant.
pub fn ground_of(b: u16) -> Option<Ground> {
    let i = b as usize;
    if (BIOMES.len()..REGIONS_START).contains(&i) {
        return Some(GROUND_ALL[(i - BIOMES.len()) / LAND.len()]);
    }
    let i = i.checked_sub(family_grounds_start())?;
    GROUND_ALL.get(i / FAMILY_LAND.len()).copied()
}

/// The index of `base`'s variant for ground class `g` (`base` itself when it has none).
pub fn variant(base: u16, g: Ground) -> u16 {
    if let Some(i) = LAND.iter().position(|&b| b == base) {
        return (BIOMES.len() + g as usize * LAND.len() + i) as u16;
    }
    match family_of(base).and_then(|f| FAMILY_LAND.iter().position(|&l| l == f)) {
        Some(i) => (family_grounds_start() + g as usize * FAMILY_LAND.len() + i) as u16,
        None => base,
    }
}

/// Whether biome index `b` comes in ground-class variants.
pub fn has_grounds(b: u16) -> bool {
    LAND.contains(&b) || family_of(b).is_some_and(|f| FAMILY_LAND.contains(&f))
}

pub const OCEAN: u16 = 0;
pub const DEEP_OCEAN: u16 = 1;
pub const FROZEN_OCEAN: u16 = 2;
pub const WARM_OCEAN: u16 = 3;
pub const BEACH: u16 = 4;
pub const RIVER: u16 = 5;
pub const PLAINS: u16 = 6;
pub const FOREST: u16 = 7;
pub const BIRCH_FOREST: u16 = 8;
pub const DARK_FOREST: u16 = 9;
pub const TAIGA: u16 = 10;
pub const SNOWY_PLAINS: u16 = 11;
pub const DESERT: u16 = 12;
pub const SAVANNA: u16 = 13;
pub const JUNGLE: u16 = 14;
pub const BAMBOO_JUNGLE: u16 = 15;
pub const SWAMP: u16 = 16;
pub const MEADOW: u16 = 17;
pub const GROVE: u16 = 18;
pub const SNOWY_SLOPES: u16 = 19;
pub const JAGGED_PEAKS: u16 = 20;
pub const STONY_SHORE: u16 = 21;
pub const PALE_GARDEN: u16 = 22;
pub const FROZEN_RIVER: u16 = 23;
pub const DEEP_FROZEN_OCEAN: u16 = 24;
pub const LUSH_CAVES: u16 = 25;
pub const DRIPSTONE_CAVES: u16 = 26;
pub const DEEP_DARK: u16 = 27;

/// Below this y, open fluid from the noise generator is lava (vanilla's global
/// fluid rule, `min(-54, sea level)`), so the water structure replaces it with
/// sea. Since the Dec 13 raise no sea floor goes below `SEA_FLOOR_MIN` (Y -48),
/// so this never happens in chunk fill any more; it stays as a cheap guard.
/// Horizon's far terrain uses the same rule and has no such fix, which is why
/// the world was raised.
pub const LAVA_LINE: i32 = -54;
/// Oceans whose floor is below this get a deep-ocean biome of ours: 40 blocks of
/// margin above the lava line, so every column that needs fixing is covered.
/// Only squeezed trench floors (Y -48 to -14) reach it now; they would be deep
/// variants anyway.
const DEEP_FLOOR: i32 = LAVA_LINE + 40;
/// Water this cold gets the frozen variants, which freeze their surface.
const COLD: f64 = 0.18;
/// Seas this cold (and warmer than `COLD`) are cold oceans (Java habitat .38).
const CHILLY: f64 = 0.38;
/// Seas warmer than this (up to the warm ocean's 0.8) are lukewarm (Java .70).
const LUKEWARM: f64 = 0.70;
/// Seas deeper than this get the deep variants.
const DEEP_WATER: f64 = 160.0;
/// The Java cloud highlands' raised snowline (absolute: old Y 1,210).
const CLOUD_SNOWLINE: f64 = yf(1210.0);

/// Field salts.
const HABITAT: u64 = 0x4841_4249_5441_5434; // "HABITAT4"
const REDWOOD: u64 = 0x5245_4457_4F4F_4453; // "REDWOODS"
const ARCTIC: u64 = 0x4152_4354_4943_3135; // "ARCTIC15"

/// Whether a biome index is one of the water-structure biomes.
pub fn is_wild_water(biome: u16) -> bool {
    matches!(biome, RIVER | FROZEN_RIVER | DEEP_OCEAN | DEEP_FROZEN_OCEAN)
        || matches!(
            family_of(biome),
            Some(Family::DeepColdOcean | Family::DeepLukewarmOcean | Family::ColossalArctic)
        )
}

/// A land column with a river or lake surface above its floor.
pub fn land_water(s: &Sample) -> bool {
    !s.ocean() && s.water_y.is_some_and(|w| w > floor_top(s) as f64)
}

/// The water-structure biome a column needs, if any: a deep sea biome where the
/// sea floor is too low for the noise generator's water, a river biome where a
/// river or lake runs.
fn wild_water_biome(world: &World, s: &Sample, x: f64, z: f64) -> Option<u16> {
    if s.ocean() && floor_top(s) < DEEP_FLOOR {
        return Some(ocean_biome(world, s, x, z, world.climate.temperature(x, z), true));
    }
    if !land_water(s) {
        return None;
    }
    Some(if world.climate.temperature(x, z) < COLD { FROZEN_RIVER } else { RIVER })
}

/// The sea's biome by temperature and depth (Java `EpicTerrainRules.biome` and
/// `EpicHabitatBiomes`): frozen, cold, plain, lukewarm and warm, deep below
/// [`DEEP_WATER`] or where the water structure must fill the sea (`needs_water`,
/// so every such column gets a water-structure biome). Cold and frozen seas at
/// least 28 deep are the Colossal Arctic in its provinces (`EpicArcticRegions`:
/// a 5,200-block field over 0.18 in frozen seas, over 0.41 in cold ones).
fn ocean_biome(world: &World, s: &Sample, x: f64, z: f64, t: f64, needs_water: bool) -> u16 {
    let depth = s.water_depth();
    if t < CHILLY && depth >= 28.0 {
        let province = field01(salt(world.seed, ARCTIC), x, z, 5200.0);
        if province > if t < COLD { 0.18 } else { 0.41 } {
            return family(Family::ColossalArctic);
        }
    }
    let deep = needs_water || depth > DEEP_WATER;
    if t < COLD {
        return if deep { DEEP_FROZEN_OCEAN } else { FROZEN_OCEAN };
    }
    if t < CHILLY {
        return family(if deep { Family::DeepColdOcean } else { Family::ColdOcean });
    }
    if t > 0.8 && !deep {
        return WARM_OCEAN;
    }
    if t > LUKEWARM {
        return family(if deep { Family::DeepLukewarmOcean } else { Family::LukewarmOcean });
    }
    if deep { DEEP_OCEAN } else { OCEAN }
}

/// Biome of the quart column (qx, qz): its centre column's, widened so that a
/// quart any of whose corner columns needs the water structure gets its biome.
/// That way a chunk with water to place almost always has a quart the structure
/// can start in. Then a region's biome where a region owns the centre, else the
/// centre's own biome ([`surface_biome`]), as the variant of its ground class
/// when it has them.
pub fn quart_biome(world: &World, qx: i32, qz: i32) -> u16 {
    let (x0, z0) = ((qx * 4) as f64, (qz * 4) as f64);
    let (cx, cz) = (x0 + 2.0, z0 + 2.0);
    let s = world.sample(cx, cz);
    if let Some(b) = wild_water_biome(world, &s, cx, cz) {
        return b;
    }
    for (dx, dz) in [(0.0, 0.0), (3.0, 0.0), (0.0, 3.0), (3.0, 3.0)] {
        let (x, z) = (x0 + dx, z0 + dz);
        if let Some(b) = wild_water_biome(world, &world.sample(x, z), x, z) {
            return b;
        }
    }
    if let Some(m) = world.landforms.material(&s, cx, cz) {
        return region_biome(m);
    }
    let b = surface_biome(world, &s, cx, cz);
    if !has_grounds(b) {
        return b;
    }
    let mut snowline = world.geography.snowline_y(cx, cz);
    if b == family(Family::CloudCanopyHighlands) {
        snowline = snowline.max(CLOUD_SNOWLINE);
    }
    match ground_under(world, &s, cx, cz, snowline) {
        Some(g) => variant(b, g),
        None => b,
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
    ground_under(world, s, x, z, world.geography.snowline_y(x, z))
}

/// [`ground`] under a given snowline (the Cloud Canopy raises it).
fn ground_under(world: &World, s: &Sample, x: f64, z: f64, snowline: f64) -> Option<Ground> {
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
    let above_snow = y - snowline;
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

/// Biome index of the column at block (x, z), without regions or ground classes:
/// the water-structure biome where the column needs one, else [`surface_biome`].
pub fn biome_at(world: &World, x: f64, z: f64) -> u16 {
    let s = world.sample(x, z);
    wild_water_biome(world, &s, x, z).unwrap_or_else(|| surface_biome(world, &s, x, z))
}

/// The biome of a column that needs no water structure, before regions and
/// ground classes: the sea's by temperature and depth; on land a volcano's, the
/// Redwood Valley or Cloud Canopy, else the land choice with its habitat variant.
pub fn surface_biome(world: &World, s: &Sample, x: f64, z: f64) -> u16 {
    let t = world.climate.temperature(x, z);
    if s.ocean() {
        return ocean_biome(world, s, x, z, t, false);
    }
    if let Some(v) = world.geography.volcanoes.at(x, z) {
        return family(match v.ground {
            VolcanicGround::Basalt => Family::VolcanicCaldera,
            VolcanicGround::Blackstone => Family::VolcanicCalderaBlackstone,
            VolcanicGround::Magma => Family::VolcanicCalderaMagma,
            VolcanicGround::Ash => Family::VolcanicCalderaAsh,
        });
    }
    let m = world.climate.moisture(x, z);
    let b = habitat(world, s, x, z, t, land_biome(world, s, x, z, t, m));
    if redwood(world, s, x, z, t, m, b) {
        return family(Family::TitanRedwoodValley);
    }
    if cloud_canopy(world, s, x, z, t, m, b) {
        return family(Family::CloudCanopyHighlands);
    }
    b
}

/// The land choice by height, climate and shore, with Java's resource rules
/// (`EpicResourceBiomes` v2-v3) folded in:
///
/// - mangrove swamp: hot (over 0.70) and wet (over 0.72) ground under 140 above
///   the sea, on river margins (riparian over 0.3), alluvial flats, low coasts
///   (under 25) and where the swamp would be;
/// - cherry grove: meadows of mild temperature (0.40 to 0.65) and moisture
///   (0.42 to 0.78);
/// - old-growth pine taiga: taiga wetter than 0.76, at least 25 above the sea;
/// - snowy taiga: cold land wetter than 0.38 (Java's cold wet forest is taiga, and
///   cold taiga snowy taiga); drier cold land stays snowy plains.
///
/// Java's savanna, swamp and desert rules differ from these in their numbers only
/// (Java: hot from 0.70, swamps 0.42 to 0.75 and up to 160 above the sea); the
/// Rust land keeps its own, which select comparable shares on its flattened
/// climate fields.
fn land_biome(world: &World, s: &Sample, x: f64, z: f64, t: f64, m: f64) -> u16 {
    let y = s.floor_y;
    let altitude = y - SEA_LEVEL as f64;
    let snowline = world.geography.snowline_y(x, z);
    if y > snowline + 120.0 {
        return JAGGED_PEAKS;
    }
    if y > snowline {
        return SNOWY_SLOPES;
    }
    if y > snowline - 140.0 {
        return if t < 0.4 {
            GROVE
        } else if t < 0.65 && m > 0.42 && m < 0.78 {
            family(Family::CherryGrove)
        } else {
            MEADOW
        };
    }
    if altitude < 4.0 && s.base.continentalness < 0.12 {
        return if world.geography.slope(x, z) > 1.0 { STONY_SHORE } else { BEACH };
    }
    if t < COLD {
        return if m > 0.38 { family(Family::SnowyTaiga) } else { SNOWY_PLAINS };
    }
    if t < 0.35 {
        return if m > 0.76 && altitude >= 25.0 { family(Family::OldGrowthPineTaiga) } else { TAIGA };
    }
    if t > LUKEWARM
        && m > 0.72
        && altitude < 140.0
        && (s.riparian > 0.3 || s.sediment > 0.48 || altitude < 25.0 || (t <= 0.78 && altitude < 40.0))
    {
        return family(Family::MangroveSwamp);
    }
    if t > 0.78 {
        return if m > 0.6 {
            if world.climate.bamboo(x, z) > 0.55 { BAMBOO_JUNGLE } else { JUNGLE }
        } else if m > 0.35 {
            SAVANNA
        } else {
            DESERT
        };
    }
    if m > 0.72 && altitude < 40.0 {
        return SWAMP;
    }
    if m > 0.62 {
        return if world.climate.pale(x, z) > 0.7 { PALE_GARDEN } else { DARK_FOREST };
    }
    if m > 0.45 {
        return FOREST;
    }
    if m > 0.33 {
        return BIRCH_FOREST;
    }
    PLAINS
}

/// The habitat variant of land biome `base` (Java `EpicHabitatBiomes.biome`, the
/// natural layout), by the column's [`habitat_cell`] `p` (0 to 11):
///
/// - mushroom fields: plains, forest and birch forest 25 to 160 above the sea, in
///   cell 0 (one cell in twelve);
/// - forest: `p % 5` 1 birch, 2 flower, 3 old-growth birch, 4 windswept forest;
/// - plains: `p % 3 == 1` sunflower plains; snowy plains: `p % 3 == 0` ice spikes;
/// - old-growth pine taiga: even cells old-growth spruce taiga;
/// - jungle: `p % 3 == 1` sparse jungle; savanna: `p % 3` 1 plateau, 2 windswept;
/// - desert: `p % 4` 1 badlands, 2 eroded badlands, 3 wooded badlands;
/// - grove (cold uplands under the snowline): `p % 3` 1 windswept hills, 2
///   windswept gravelly hills;
/// - jagged peaks: frozen peaks below 0.3, stony peaks above 0.7;
/// - beach: snowy beach below 0.2.
fn habitat(world: &World, s: &Sample, x: f64, z: f64, t: f64, base: u16) -> u16 {
    let altitude = s.floor_y - SEA_LEVEL as f64;
    let p = || habitat_cell(world, x, z);
    match base {
        BEACH if t < 0.2 => family(Family::SnowyBeach),
        JAGGED_PEAKS if t < 0.3 => family(Family::FrozenPeaks),
        JAGGED_PEAKS if t > 0.7 => family(Family::StonyPeaks),
        PLAINS | FOREST | BIRCH_FOREST => {
            let p = p();
            if p == 0 && altitude > 25.0 && altitude < 160.0 {
                return family(Family::MushroomFields);
            }
            match base {
                FOREST => match p % 5 {
                    1 => BIRCH_FOREST,
                    2 => family(Family::FlowerForest),
                    3 => family(Family::OldGrowthBirchForest),
                    4 => family(Family::WindsweptForest),
                    _ => base,
                },
                PLAINS if p % 3 == 1 => family(Family::SunflowerPlains),
                _ => base,
            }
        }
        SNOWY_PLAINS if p() % 3 == 0 => family(Family::IceSpikes),
        JUNGLE if p() % 3 == 1 => family(Family::SparseJungle),
        SAVANNA => match p() % 3 {
            1 => family(Family::SavannaPlateau),
            2 => family(Family::WindsweptSavanna),
            _ => base,
        },
        DESERT => match p() % 4 {
            1 => family(Family::Badlands),
            2 => family(Family::ErodedBadlands),
            3 => family(Family::WoodedBadlands),
            _ => base,
        },
        GROVE => match p() % 3 {
            1 => family(Family::WindsweptHills),
            2 => family(Family::WindsweptGravellyHills),
            _ => base,
        },
        b if b == family(Family::OldGrowthPineTaiga) && p() % 2 == 0 => family(Family::OldGrowthSpruceTaiga),
        _ => base,
    }
}

/// Size of the habitat cells, in blocks.
const HABITAT_CELL: f64 = 2048.0;
/// Kinds of habitat cell.
const HABITAT_KINDS: u64 = 12;

/// Which habitat cell kind (0 to 11) the column at (x, z) is in: Java
/// `EpicNaturalLayout.patch` with 2,048-block cells. A jittered Voronoi cell
/// (nearest of the 3x3 jittered points) of a domain-warped position, so cell
/// borders run along wavy lines; each cell takes one of 12 kinds by hash. Pure:
/// two value-noise lookups and ten hashes.
pub fn habitat_cell(world: &World, x: f64, z: f64) -> u64 {
    let s = salt(world.seed, HABITAT);
    let cell = HABITAT_CELL;
    let warp = cell * 0.45;
    let size = cell * 0.9;
    let wx = x + warp * value(s ^ 0x57_4152_5058, x / size, z / size);
    let wz = z + warp * value(s ^ 0x57_4152_505A, x / size, z / size);
    let (gx, gz) = ((wx / cell).floor() as i64, (wz / cell).floor() as i64);
    let hash = |cx: i64, cz: i64, extra: u64| {
        mix(s ^ extra ^ (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
    };
    let jitter = |h: u64| 0.1 + 0.8 * ((h & 0xF_FFFF) as f64 / 1_048_576.0);
    let (mut best, mut bx, mut bz) = (f64::INFINITY, gx, gz);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let (cx, cz) = (gx + dx, gz + dz);
            let h = hash(cx, cz, 0);
            let px = (cx as f64 + jitter(h >> 11)) * cell;
            let pz = (cz as f64 + jitter(h >> 33)) * cell;
            let d = (px - wx) * (px - wx) + (pz - wz) * (pz - wz);
            if d < best {
                (best, bx, bz) = (d, cx, cz);
            }
        }
    }
    hash(bx, bz, 0x5041_5443_4848) % HABITAT_KINDS
}

/// Titan Redwood Valley (Java `EpicMegaBiomeRegions.redwood`): forest, birch,
/// old-growth birch and dark forest 24 to 290 above the sea, uplift at most 0.56,
/// away from rivers (riparian 0.63) and ravines (0.22), temperature 0.31 to 0.73,
/// moisture at least 0.67, where a 5,500-block field is over 0.57.
fn redwood(world: &World, s: &Sample, x: f64, z: f64, t: f64, m: f64, b: u16) -> bool {
    if !(b == FOREST || b == BIRCH_FOREST || b == DARK_FOREST || b == family(Family::OldGrowthBirchForest)) {
        return false;
    }
    let altitude = s.floor_y - SEA_LEVEL as f64;
    if s.riparian > 0.63 || s.ravine > 0.22 || !(24.0..=290.0).contains(&altitude) || s.base.uplift > 0.56 {
        return false;
    }
    if !(0.31..=0.73).contains(&t) || m < 0.67 {
        return false;
    }
    field01(salt(world.seed, REDWOOD), x, z, 5500.0) > 0.57
}

/// Cloud Canopy Highlands (Java `EpicMegaBiomeRegions.cloud`): land 340 to 1,210
/// above the sea, away from rivers (riparian 0.62) and ravines (0.30), moisture
/// at least 0.52, temperature 0.22 to 0.84, not desert, badlands or shore, where
/// the cloud-highland province (`Geography::cloud_highland`) is over 0.37.
fn cloud_canopy(world: &World, s: &Sample, x: f64, z: f64, t: f64, m: f64, b: u16) -> bool {
    let altitude = s.floor_y - SEA_LEVEL as f64;
    if !(340.0..=1210.0).contains(&altitude) || s.riparian > 0.62 || s.ravine > 0.30 {
        return false;
    }
    if m < 0.52 || !(0.22..=0.84).contains(&t) {
        return false;
    }
    if matches!(b, BEACH | STONY_SHORE | DESERT)
        || matches!(
            family_of(b),
            Some(Family::SnowyBeach | Family::Badlands | Family::ErodedBadlands | Family::WoodedBadlands)
        )
    {
        return false;
    }
    world.geography.cloud_highland(x, z) > 0.37
}
