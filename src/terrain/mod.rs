//! GoudaTry's Wild Overworld terrain, rewritten for Horizon.
//!
//! The core (this module's pure submodules) is plain Rust with no SDK types:
//! every function is a deterministic answer for a world seed and a position,
//! so it is safe on Horizon's worldgen worker threads (`Send + Sync`, no
//! `Host`). Internal caches never change an answer. The Horizon-facing pieces
//! (chunk generator, biome source, density function, hooks) will sit on top of
//! [`World`].
//!
//! Plan and design notes: `TERRAIN_HORIZON_PORT_AUDIT_20261211.md` in the
//! Java project.
#![allow(dead_code)] // The core lands before the generator that calls it.

pub mod biomes;
pub mod blocks;
pub mod caves;
pub mod climate;
pub mod decor;
pub mod density;
pub mod drainage;
pub mod flora;
pub(crate) mod fmath;
pub mod geography;
pub mod horizon;
pub mod landforms;
pub mod locate;
pub(crate) mod memo;
pub mod noise;
pub mod ocean;
pub mod ores;
pub mod shapes;
pub mod spawn;
pub mod surface;
pub mod volcanic;
pub mod water;

use std::sync::Arc;

use geography::SEA_LEVEL;

pub use horizon::register;

/// Everything the terrain needs to know about one world, derived from its seed.
/// Cheap to clone; share one per world.
#[derive(Clone)]
pub struct World {
    pub seed: u64,
    pub geography: geography::Geography,
    pub climate: climate::Climate,
    pub drainage: Arc<drainage::Drainage>,
    pub landforms: Arc<landforms::Landforms>,
    /// The world's metropolises (`crate::city`), which reshape the land in [`World::sample`].
    pub cities: Arc<crate::city::Cities>,
}

/// One finished column of terrain: geography with rivers and lakes carved in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub base: geography::Column,
    /// Carved ground (or sea floor) height.
    pub floor_y: f64,
    /// Water surface over this column, if any (the sea, a river or a lake).
    pub water_y: Option<f64>,
    pub river: f64,
    pub lake: bool,
    pub sediment: f64,
    pub delta: bool,
    pub riparian: f64,
    pub ravine: f64,
    /// Water at or above this height falls (a waterfall curtain), if any.
    pub falling_from: Option<i32>,
}

impl Sample {
    pub fn ocean(&self) -> bool {
        self.base.ocean
    }

    /// Water depth above the floor (0 when dry).
    pub fn water_depth(&self) -> f64 {
        self.water_y.map_or(0.0, |w| (w.floor() - self.floor_y.floor()).max(0.0))
    }
}

impl World {
    pub fn new(world_seed: i64) -> Self {
        // One extra mix so the terrain never reuses vanilla's own seed streams.
        let seed = noise::mix(world_seed as u64 ^ 0x476F_7564_6154_7279); // "GoudaTry"
        let geography = geography::Geography::new(seed);
        Self {
            seed,
            geography,
            climate: climate::Climate::new(seed),
            drainage: Arc::new(drainage::Drainage::new(seed, geography)),
            landforms: Arc::new(landforms::Landforms::new(seed, geography)),
            cities: Arc::new(crate::city::Cities::new(seed, world_seed)),
        }
    }

    /// The finished column at (x, z): the natural land, reshaped by a city where
    /// one stands (`city::grade`). Every land consumer reads this one: the density
    /// function, water, decor, biomes, spawn.
    pub fn sample(&self, x: f64, z: f64) -> Sample {
        let s = self.natural(x, z);
        match crate::city::grade(self, x, z) {
            Some(floor) => crate::city::reshape(s, floor),
            None => s,
        }
    }

    /// The natural column at (x, z), without any city: rivers and lakes, then the
    /// regional landforms on top. The city reads this one (its survey and
    /// smoothing), so its own reshape never recurses.
    pub fn natural(&self, x: f64, z: f64) -> Sample {
        self.landforms.reshape(self.carved(x, z), x, z)
    }

    /// The column with rivers and lakes carved in, before any regional landform.
    pub fn carved(&self, x: f64, z: f64) -> Sample {
        let base = self.geography.column(x, z);
        if base.ocean {
            return Sample {
                base,
                floor_y: base.surface_y,
                water_y: Some(SEA_LEVEL as f64),
                river: 0.0,
                lake: false,
                sediment: 0.0,
                delta: false,
                riparian: 0.0,
                ravine: 0.0,
                falling_from: None,
            };
        }
        let s = self.drainage.shape(x, z, base.surface_y);
        Sample {
            base,
            floor_y: s.floor_y,
            water_y: s.water_y,
            river: s.river,
            lake: s.lake,
            sediment: s.sediment,
            delta: s.delta,
            riparian: s.riparian,
            ravine: s.ravine,
            falling_from: s.falling_from,
        }
    }
}
