//! Regional landforms: provinces that reshape the land after rivers and lakes.
//!
//! The Java Wild Overworld's column chain (`EpicWorldgenContract.sample`), first
//! generation: Grand Canyon, Primeval Basins, Stone Spires, Thermal Terraces,
//! Storm Coast, Fungal Chasms, Dune Seas, Shattered Highlands, Karst Cenotes and
//! Starfall Basins, then the second generation: Cosmic and Frontier regions,
//! ocean passages, Moonwake, Thunderroot, Hollowmoon, Ember Orchard and
//! Mirrorglass. They run in that order, each applied on top of the one before. Every
//! region sits on its own seeded grid of possible sites and checks the plain
//! geography (never the reshaped land) before it claims one, so the chain has no
//! recursion. Sites the Java project kept clear for systems not ported yet (sky
//! islands, volcanic regions) are not reserved here.
//!
//! A region that owns a column also picks its surface: [`Landforms::material`]
//! names a region and one of its materials, in the Java priority order (Moonwake,
//! Thunderroot, Hollowmoon, Ember Orchard, Mirrorglass, Frontier, Cosmic, Starfall
//! first, Grand Canyon last). Ocean passages only reshape the sea floor. The biome source turns that into the region's
//! biome for the material (`grand_canyon_strata`, `dune_sea_oasis`, ...), and the
//! data pack's surface rules lay the blocks for that biome.
//!
//! **3-D shapes and decoration** ([`Features`]). A column height can't hold an
//! arch, a floating terrace or a cave gallery, so each region can also name, per
//! column, runs of extra solid ground (`solids`) and of air (`voids`), which the
//! density functions `goudatry:wild_solid` and `goudatry:wild_air` (`super::shapes`)
//! add to the land: far terrain shows them, the surface rules dress solids like any
//! ground, and voids below sea level flood. Smaller things (trees, boulders,
//! rings, fins, crystal clusters) are `details`: runs of named blocks over the
//! column's top block, placed by the structure `goudatry:wild_decor`
//! (`super::decor`). These follow the Java `details(x, z, floor)` band lists.
//!
//! Every function is pure in seed and position; caches only save time.

pub mod basins;
pub mod canyon;
pub mod cosmic;
pub mod dunes;
pub mod ember;
pub mod frontier;
pub mod fungal;
pub mod hollowmoon;
pub mod karst;
pub mod mirrorglass;
pub mod mystical;
pub mod moonwake;
pub mod ocean_passages;
pub mod shattered;
pub mod spires;
pub mod starfall;
pub mod storm_coast;
pub mod thermal;
pub mod thunderroot;

use super::geography::{Geography, SEA_FLOOR_MIN};
use super::Sample;

/// Java's `EpicDrownedCathedrals.bound`: `h` mod `n`, unsigned.
#[inline]
pub(crate) fn bound(h: u64, n: u64) -> i64 {
    (h % n) as i64
}

/// Java's `Math.floorDiv` for a site grid.
#[inline]
pub(crate) fn cell(v: i32, grid: i32) -> i32 {
    v.div_euclid(grid)
}

/// Java's `smooth(t)`: clamp to [0, 1], then smoothstep.
#[inline]
pub(crate) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Key of one site grid cell.
#[inline]
pub(crate) fn key(gx: i32, gz: i32) -> (i32, i32) {
    (gx, gz)
}

/// The column reshaped to dry ground at `y`: no river, lake or water over it.
pub(crate) fn dry(s: &Sample, y: f64) -> Sample {
    let mut base = s.base;
    base.surface_y = y;
    Sample {
        base,
        floor_y: y,
        water_y: None,
        river: 0.0,
        lake: false,
        sediment: 0.0,
        delta: false,
        riparian: 0.0,
        ravine: 0.0,
        falling_from: None,
    }
}

/// The column reshaped to ground at `y` under water at `water` (a river when
/// `river > 0`, else a pool or lake), with alluvium `sediment` and the riparian
/// band `riparian`.
pub(crate) fn wet(s: &Sample, y: f64, water: f64, river: f64, lake: bool, sediment: f64, riparian: f64) -> Sample {
    let mut out = dry(s, y);
    if water.floor() > y.floor() {
        out.water_y = Some(water);
    }
    out.river = river;
    out.lake = lake;
    out.sediment = sediment;
    out.riparian = riparian;
    out
}

/// A run of one block in a column, `from..=to`, placed by `goudatry:wild_decor`.
/// `block` is a block id with optional properties, `minecraft:oak_log[axis=x]`
/// style, and must be listed in its module's `DECOR_BLOCKS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub from: i32,
    pub to: i32,
    pub block: &'static str,
}

/// A region's 3-D shapes and decoration, per column. Each method appends to `out`
/// and must be pure in seed and position. The defaults add nothing.
pub trait Features: Send + Sync {
    /// Runs `(from, to)` (inclusive) of extra solid ground: arches, bridges,
    /// floating terraces, crowns. The surface rules dress them like the land.
    fn solids(&self, _x: i32, _z: i32, _out: &mut Vec<(i32, i32)>) {}
    /// Runs `(from, to)` (inclusive) of air cut out of the land: galleries,
    /// rooms, tunnels, grottos. Below sea level they fill with water.
    fn voids(&self, _x: i32, _z: i32, _out: &mut Vec<(i32, i32)>) {}
    /// Decoration over the column, whose top solid block is at `floor` (after
    /// `solids` and `voids`: the land's own top, not a terrace's).
    fn details(&self, _x: i32, _z: i32, _floor: i32, _out: &mut Vec<Band>) {}
}

/// Every block any region's `details` may name, for registration.
pub fn decor_blocks() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = [
        canyon::DECOR_BLOCKS,
        basins::DECOR_BLOCKS,
        spires::DECOR_BLOCKS,
        thermal::DECOR_BLOCKS,
        storm_coast::DECOR_BLOCKS,
        fungal::DECOR_BLOCKS,
        dunes::DECOR_BLOCKS,
        shattered::DECOR_BLOCKS,
        karst::DECOR_BLOCKS,
        starfall::DECOR_BLOCKS,
        cosmic::DECOR_BLOCKS,
        frontier::DECOR_BLOCKS,
        ocean_passages::DECOR_BLOCKS,
        moonwake::DECOR_BLOCKS,
        thunderroot::DECOR_BLOCKS,
        hollowmoon::DECOR_BLOCKS,
        ember::DECOR_BLOCKS,
        mirrorglass::DECOR_BLOCKS,
        mystical::DECOR_BLOCKS,
        super::volcanic::DECOR_BLOCKS,
        super::ocean::DECOR_BLOCKS[0],
        super::ocean::DECOR_BLOCKS[1],
        super::ocean::abyss::DECOR_BLOCKS,
        super::ocean::arctic::DECOR_BLOCKS,
    ]
    .concat();
    all.sort_unstable();
    all.dedup();
    all
}

/// The block id of a band's block, without its properties.
pub fn block_id(block: &str) -> &str {
    block.split('[').next().unwrap_or(block)
}

/// The `(name, value)` properties of a band's block.
pub fn block_properties(block: &str) -> Vec<(&str, &str)> {
    match block.split_once('[') {
        Some((_, rest)) => rest
            .trim_end_matches(']')
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.trim(), v.trim()))
            .collect(),
        None => Vec::new(),
    }
}

/// A region that owns a column's surface, with one of its materials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Material {
    pub region: Region,
    /// Index into the region's [`Region::materials`].
    pub index: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    GrandCanyon,
    PrimevalBasins,
    StoneSpires,
    ThermalTerraces,
    StormCoast,
    FungalChasms,
    DuneSeas,
    ShatteredHighlands,
    KarstCenotes,
    StarfallBasins,
    Cosmic,
    Frontier,
    Moonwake,
    Thunderroot,
    Hollowmoon,
    EmberOrchard,
    Mirrorglass,
}

impl Region {
    pub const ALL: [Region; 17] = [
        Region::GrandCanyon,
        Region::PrimevalBasins,
        Region::StoneSpires,
        Region::ThermalTerraces,
        Region::StormCoast,
        Region::FungalChasms,
        Region::DuneSeas,
        Region::ShatteredHighlands,
        Region::KarstCenotes,
        Region::StarfallBasins,
        Region::Cosmic,
        Region::Frontier,
        Region::Moonwake,
        Region::Thunderroot,
        Region::Hollowmoon,
        Region::EmberOrchard,
        Region::Mirrorglass,
    ];

    /// The region's id stem; its biomes are `<name>_<material>`.
    pub fn name(self) -> &'static str {
        match self {
            Region::GrandCanyon => "grand_canyon",
            Region::PrimevalBasins => "primeval_basin",
            Region::StoneSpires => "stone_spires",
            Region::ThermalTerraces => "thermal_terraces",
            Region::StormCoast => "storm_coast",
            Region::FungalChasms => "fungal_chasm",
            Region::DuneSeas => "dune_sea",
            Region::ShatteredHighlands => "shattered_highlands",
            Region::KarstCenotes => "karst_cenotes",
            Region::StarfallBasins => "starfall_basin",
            Region::Cosmic => "cosmic",
            Region::Frontier => "frontier",
            Region::Moonwake => "moonwake",
            Region::Thunderroot => "thunderroot",
            Region::Hollowmoon => "hollowmoon",
            Region::EmberOrchard => "ember_orchard",
            Region::Mirrorglass => "mirrorglass",
        }
    }

    /// The region's surface materials, in the order its `material` returns
    /// them. `tools/gen_terrain_data.py` mirrors these names.
    pub fn materials(self) -> &'static [&'static str] {
        match self {
            Region::GrandCanyon => canyon::MATERIALS,
            Region::PrimevalBasins => basins::MATERIALS,
            Region::StoneSpires => spires::MATERIALS,
            Region::ThermalTerraces => thermal::MATERIALS,
            Region::StormCoast => storm_coast::MATERIALS,
            Region::FungalChasms => fungal::MATERIALS,
            Region::DuneSeas => dunes::MATERIALS,
            Region::ShatteredHighlands => shattered::MATERIALS,
            Region::KarstCenotes => karst::MATERIALS,
            Region::StarfallBasins => starfall::MATERIALS,
            Region::Cosmic => cosmic::MATERIALS,
            Region::Frontier => frontier::MATERIALS,
            Region::Moonwake => moonwake::MATERIALS,
            Region::Thunderroot => thunderroot::MATERIALS,
            Region::Hollowmoon => hollowmoon::MATERIALS,
            Region::EmberOrchard => ember::MATERIALS,
            Region::Mirrorglass => mirrorglass::MATERIALS,
        }
    }
}

/// Every region of one world.
pub struct Landforms {
    canyon: canyon::GrandCanyon,
    basins: basins::PrimevalBasins,
    spires: spires::StoneSpires,
    thermal: thermal::ThermalTerraces,
    storm_coast: storm_coast::StormCoast,
    fungal: fungal::FungalChasms,
    dunes: dunes::DuneSeas,
    shattered: shattered::ShatteredHighlands,
    karst: karst::KarstCenotes,
    starfall: starfall::StarfallBasins,
    cosmic: cosmic::CosmicRegions,
    frontier: frontier::FrontierRegions,
    ocean_passages: ocean_passages::OceanPassages,
    moonwake: moonwake::Moonwake,
    thunderroot: thunderroot::Thunderroot,
    hollowmoon: hollowmoon::Hollowmoon,
    ember: ember::EmberOrchard,
    mirrorglass: mirrorglass::Mirrorglass,
    mystical: mystical::MysticalPools,
    lava: super::volcanic::Lava,
    ocean: super::ocean::Ocean,
    abyss: super::ocean::abyss::Abyss,
    arctic: super::ocean::arctic::Arctic,
}

impl Landforms {
    fn features(&self) -> [&dyn Features; 23] {
        [
            &self.canyon,
            &self.basins,
            &self.spires,
            &self.thermal,
            &self.storm_coast,
            &self.fungal,
            &self.dunes,
            &self.shattered,
            &self.karst,
            &self.starfall,
            &self.cosmic,
            &self.frontier,
            &self.ocean_passages,
            &self.moonwake,
            &self.thunderroot,
            &self.hollowmoon,
            &self.ember,
            &self.mirrorglass,
            &self.mystical,
            &self.lava,
            &self.ocean,
            &self.abyss,
            &self.arctic,
        ]
    }

    /// Every region's extra solid runs in column (x, z).
    pub fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        for f in self.features() {
            f.solids(x, z, out);
        }
    }

    /// Every region's air runs in column (x, z). No run opens below
    /// [`SEA_FLOOR_MIN`]: the noise generator fills air under vanilla's lava line
    /// with lava, so a run is cut short there (and dropped if nothing is left).
    pub fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let start = out.len();
        for f in self.features() {
            f.voids(x, z, out);
        }
        let mut i = start;
        while i < out.len() {
            out[i].0 = out[i].0.max(SEA_FLOOR_MIN);
            if out[i].0 > out[i].1 {
                out.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Every region's decoration over column (x, z), whose top block is `floor`.
    pub fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        for f in self.features() {
            f.details(x, z, floor, out);
        }
    }

    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            canyon: canyon::GrandCanyon::new(seed, host),
            basins: basins::PrimevalBasins::new(seed, host),
            spires: spires::StoneSpires::new(seed, host),
            thermal: thermal::ThermalTerraces::new(seed, host),
            storm_coast: storm_coast::StormCoast::new(seed, host),
            fungal: fungal::FungalChasms::new(seed, host),
            dunes: dunes::DuneSeas::new(seed, host),
            shattered: shattered::ShatteredHighlands::new(seed, host),
            karst: karst::KarstCenotes::new(seed, host),
            starfall: starfall::StarfallBasins::new(seed, host),
            cosmic: cosmic::CosmicRegions::new(seed, host),
            frontier: frontier::FrontierRegions::new(seed, host),
            ocean_passages: ocean_passages::OceanPassages::new(seed, host),
            moonwake: moonwake::Moonwake::new(seed, host),
            thunderroot: thunderroot::Thunderroot::new(seed, host),
            hollowmoon: hollowmoon::Hollowmoon::new(seed, host),
            ember: ember::EmberOrchard::new(seed, host),
            mirrorglass: mirrorglass::Mirrorglass::new(seed, host),
            mystical: mystical::MysticalPools::new(seed, host),
            lava: super::volcanic::Lava::new(seed, host),
            ocean: super::ocean::Ocean::new(seed, host),
            // After the geology, so its bands overwrite the sea-floor beds.
            abyss: super::ocean::abyss::Abyss::new(seed, host)
                .with_icebergs(Box::new(super::ocean::arctic::PolarIcebergs::new(seed, host))),
            arctic: super::ocean::arctic::Arctic::new(seed, host),
        }
    }

    /// The column after every region's reshape, in the Java order.
    pub fn reshape(&self, s: Sample, fx: f64, fz: f64) -> Sample {
        let (x, z) = (fx.floor() as i32, fz.floor() as i32);
        let s = self.canyon.reshape(s, x, z);
        let s = self.basins.reshape(s, x, z);
        let s = self.spires.reshape(s, x, z);
        let s = self.thermal.reshape(s, x, z);
        let s = self.storm_coast.reshape(s, x, z);
        let s = self.fungal.reshape(s, x, z);
        let s = self.dunes.reshape(s, x, z);
        let s = self.shattered.reshape(s, x, z);
        let s = self.karst.reshape(s, x, z);
        let s = self.starfall.reshape(s, x, z);
        let s = self.cosmic.reshape(s, x, z);
        let s = self.frontier.reshape(s, x, z);
        let s = if s.ocean() { self.ocean_passages.reshape(s, fx, fz) } else { s };
        let s = self.moonwake.reshape(s, x, z);
        let s = self.thunderroot.reshape(s, x, z);
        let s = self.hollowmoon.reshape(s, x, z);
        let s = self.ember.reshape(s, x, z);
        let s = self.mirrorglass.reshape(s, x, z);
        let mut s = self.mystical.reshape(s, x, z);
        // Nothing may carve the land below the sea floor's limit (the
        // geography's `soft_floor` already keeps the plain sea floor above it).
        if s.floor_y < SEA_FLOOR_MIN as f64 {
            s.floor_y = SEA_FLOOR_MIN as f64;
        }
        s
    }

    /// The region surface of a reshaped column, if a region owns it: the Java
    /// `EpicWorldgenContract.material` order.
    pub fn material(&self, s: &Sample, x: f64, z: f64) -> Option<Material> {
        let (x, z) = (x.floor() as i32, z.floor() as i32);
        let pick = |region: Region, index: Option<u8>| index.map(|index| Material { region, index });
        pick(Region::Moonwake, self.moonwake.material(s, x, z))
            .or_else(|| pick(Region::Thunderroot, self.thunderroot.material(s, x, z)))
            .or_else(|| pick(Region::Hollowmoon, self.hollowmoon.material(s, x, z)))
            .or_else(|| pick(Region::EmberOrchard, self.ember.material(s, x, z)))
            .or_else(|| pick(Region::Mirrorglass, self.mirrorglass.material(s, x, z)))
            .or_else(|| pick(Region::Frontier, self.frontier.material(s, x, z)))
            .or_else(|| pick(Region::Cosmic, self.cosmic.material(s, x, z)))
            .or_else(|| pick(Region::StarfallBasins, self.starfall.material(s, x, z)))
            .or_else(|| pick(Region::KarstCenotes, self.karst.material(s, x, z)))
            .or_else(|| pick(Region::ShatteredHighlands, self.shattered.material(s, x, z)))
            .or_else(|| pick(Region::DuneSeas, self.dunes.material(s, x, z)))
            .or_else(|| pick(Region::FungalChasms, self.fungal.material(s, x, z)))
            .or_else(|| pick(Region::StormCoast, self.storm_coast.material(s, x, z)))
            .or_else(|| pick(Region::ThermalTerraces, self.thermal.material(s, x, z)))
            .or_else(|| pick(Region::StoneSpires, self.spires.material(s, x, z)))
            .or_else(|| pick(Region::PrimevalBasins, self.basins.material(s, x, z)))
            .or_else(|| pick(Region::GrandCanyon, self.canyon.material(s, x, z)))
    }
}
