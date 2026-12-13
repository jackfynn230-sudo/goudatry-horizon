//! Horizon side of the terrain, registered once at startup:
//!
//! - the density function types `goudatry:wild_floor` (the land shape),
//!   `goudatry:wild_caves` (the noise caves) and `goudatry:wild_solid` /
//!   `goudatry:wild_air` (the regions' 3-D shapes, see `shapes`);
//! - the biome source `goudatry:wild`, with ground-class variants of the land
//!   biomes (see `biomes::ground`) and cave biomes underground;
//! - the structure types `goudatry:wild_water`, for the water the noise generator
//!   can't place (see `water`), and `goudatry:wild_ores`, ores by depth below the
//!   ground (see `ores`), and `goudatry:wild_decor`, the decoration of the
//!   whole Overworld: the regions' details and the flora families (see `decor`
//!   and `flora`).
//!
//! The world preset `data/goudatry/worldgen/world_preset/wild_overworld.json`
//! gives the Overworld vanilla's noise generator with the noise settings
//! `goudatry:wild_overworld` (built on `goudatry:wild_floor`) and this biome
//! source. Because the land is a density function, Horizon's far terrain, structure
//! placement, aquifers, ores and features all read the same land as chunk fill.
//! The Nether and End stems stay vanilla (the Nether is Juiceter's).
//!
//! Everything here runs on worldgen worker threads with no `Host`: it reads only
//! the seed and position, and shares one [`World`] per seed.

use std::sync::{Mutex, OnceLock};

use mod_api::{BiomeSource, Registrar};

use super::biomes::{biome_ids, quart_biome};
use super::caves::{cave_biome, CavesType, WILD_CAVES};
use super::decor::{self, WildDecor, WILD_DECOR};
use super::density::{FloorType, LandType, WILD_FLOOR, WILD_LAND, floor_top};
use super::memo::Memo;
use super::ores::{self, WildOres, WILD_ORES};
use super::shapes::{ShapesType, WILD_AIR, WILD_SOLID};
use super::water::{self, WildWater, WILD_WATER};
use super::World;

/// Registered id of the biome source.
pub const WILD: &str = "goudatry:wild";

pub fn register(r: &mut dyn Registrar) {
    let water_keys = water::Keys::request(r);
    let ore_keys = ores::Keys::request(r);
    let decor_keys = decor::Keys::request(r);
    r.register_density_function_type(WILD_FLOOR, FloorType);
    r.register_density_function_type(WILD_LAND, LandType);
    r.register_density_function_type(WILD_CAVES, CavesType);
    r.register_density_function_type(WILD_SOLID, ShapesType::solid());
    r.register_density_function_type(WILD_AIR, ShapesType::air());
    r.register_biome_source(WILD, WildBiomes { columns: Memo::new(1 << 16) });
    r.register_structure_type(WILD_WATER, WildWater { keys: water_keys });
    r.register_structure_type(WILD_ORES, WildOres { keys: ore_keys });
    r.register_structure_type(WILD_DECOR, WildDecor { keys: decor_keys });
    monument::register(r);
    portal::register(r);
}

/// The ocean monument on the deep-sea floor (`src/terrain/monument.rs`) and the
/// ruined portals inside the mountains (`src/terrain/portal.rs`), declared here so
/// `terrain/mod.rs` stays untouched; they may move there as `pub mod`.
#[path = "monument.rs"]
mod monument;
#[path = "portal.rs"]
mod portal;

/// The terrain of one world seed, shared by every worker. A few seeds at most
/// are live at once (single player plus a server, say).
pub fn world(seed: i64) -> World {
    static WORLDS: OnceLock<Mutex<Vec<(i64, World)>>> = OnceLock::new();
    let worlds = WORLDS.get_or_init(|| Mutex::new(Vec::new()));
    let mut list = worlds.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, w)) = list.iter().find(|(s, _)| *s == seed) {
        return w.clone();
    }
    let w = World::new(seed);
    if list.len() >= 4 {
        list.remove(0);
    }
    list.push((seed, w.clone()));
    w
}

struct WildBiomes {
    /// Per quart column: its surface biome and the floor height at its centre.
    columns: Memo<(i64, i32, i32), (u16, i32)>,
}

impl BiomeSource for WildBiomes {
    fn possible_biomes(&self) -> Vec<String> {
        biome_ids()
    }

    fn noise_biome(&self, quart: [i32; 3], seed: i64) -> u16 {
        let (qx, qz) = (quart[0], quart[2]);
        let (surface, floor) = self.columns.get_or_compute((seed, qx, qz), || {
            let w = world(seed);
            let floor = floor_top(&w.sample((qx * 4 + 2) as f64, (qz * 4 + 2) as f64));
            (quart_biome(&w, qx, qz), floor)
        });
        let (x, y, z) = (qx * 4 + 2, quart[1] * 4 + 2, qz * 4 + 2);
        if y > floor - 20 {
            return surface;
        }
        cave_biome(&world(seed), x, y, z, floor).unwrap_or(surface)
    }
}

#[allow(dead_code)]
fn _assert_shareable() {
    fn shareable<T: Send + Sync + 'static>() {}
    shareable::<WildBiomes>();
    shareable::<WildWater>();
    shareable::<FloorType>();
    shareable::<CavesType>();
    shareable::<WildOres>();
}
