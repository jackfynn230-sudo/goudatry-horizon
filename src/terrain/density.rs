//! The land shape as a density function: `{"type": "goudatry:wild_floor"}`.
//!
//! Its value is the first non-solid block height of the column at (x, z): the
//! ground below it is solid, and everything from it upwards is air or water.
//! `data/goudatry/worldgen/noise_settings/wild_overworld.json` turns it into the
//! world's final density, `(floor - y) / 32` plus the beardifier. Chunk fill, far
//! terrain (Horizon's LOD), structure heights, aquifers and spawn finding all read
//! that same graph, so they all see the same land.
//!
//! A pure function of seed and position: it runs on any worldgen worker, and the
//! maths underneath is portable (see `fmath`), so a Linux server and a Windows
//! client get identical bits.

use std::sync::Arc;

use mod_api::{DensityFunction, DensityFunctionType};

use super::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use super::horizon::world;
use super::Sample;

/// Registered id of the density function type.
pub const WILD_FLOOR: &str = "goudatry:wild_floor";

/// First non-solid y of a sampled column: blocks with `y < floor_top` are ground.
/// The density function and the water structure both use this, so water always
/// sits directly on the ground the generator made.
pub fn floor_top(s: &Sample) -> i32 {
    let f = s.floor_y;
    if f.is_finite() {
        (f.ceil() as i32).clamp(MIN_Y + 1, MAX_Y)
    } else {
        SEA_LEVEL + 1
    }
}

pub struct FloorType;

impl DensityFunctionType for FloorType {
    fn decode(&self, _json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        Ok(Arc::new(Floor))
    }
}

struct Floor;

impl Floor {
    fn at(seed: i64, x: i32, z: i32) -> f32 {
        floor_top(&world(seed).sample(x as f64, z as f64)) as f32
    }
}

impl DensityFunction for Floor {
    fn range(&self) -> [f32; 2] {
        [MIN_Y as f32, MAX_Y as f32]
    }

    fn varies_with_y(&self) -> bool {
        false
    }

    fn sample(&self, position: [i32; 3], seed: i64) -> f32 {
        Self::at(seed, position[0], position[2])
    }

    /// One column sample serves every y of that column.
    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], seed: i64, out: &mut [f32]) {
        let at = |axis: usize, i: usize| origin[axis].wrapping_add((i as i32).wrapping_mul(step[axis]));
        let mut index = 0;
        for k in 0..count[2] {
            for i in 0..count[0] {
                let v = Self::at(seed, at(0, i), at(2, k));
                for _ in 0..count[1] {
                    out[index] = v;
                    index += 1;
                }
            }
        }
    }
}

/// Registered id of the dry-land density function type.
pub const WILD_LAND: &str = "goudatry:wild_land";

/// How much a column is dry land, in [-1, 1]: -1 under any water (sea, river or
/// lake) and in volcano calderas, else the height above sea level over 32 blocks.
/// The noise settings' `spawn_target` asks for at least 0.2 (dry ground about 7
/// blocks above the sea), so the game's own spawn search lands on dry land.
pub fn land(world: &super::World, x: f64, z: f64) -> f32 {
    let s = world.sample(x, z);
    if s.ocean() || s.water_depth() > 0.0 || world.geography.volcanoes.at(x, z).is_some() {
        return -1.0;
    }
    ((floor_top(&s) - SEA_LEVEL) as f32 / 32.0).clamp(-1.0, 1.0)
}

pub struct LandType;

impl DensityFunctionType for LandType {
    fn decode(&self, _json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        Ok(Arc::new(Land))
    }
}

struct Land;

impl DensityFunction for Land {
    fn range(&self) -> [f32; 2] {
        [-1.0, 1.0]
    }

    fn varies_with_y(&self) -> bool {
        false
    }

    fn sample(&self, position: [i32; 3], seed: i64) -> f32 {
        land(&world(seed), position[0] as f64, position[2] as f64)
    }
}
