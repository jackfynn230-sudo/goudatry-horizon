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
pub mod moonwake;
pub mod ocean_passages;
pub mod shattered;
pub mod spires;
pub mod starfall;
pub mod storm_coast;
pub mod thermal;
pub mod thunderroot;

use super::geography::Geography;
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
}

impl Landforms {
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
        self.mirrorglass.reshape(s, x, z)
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
