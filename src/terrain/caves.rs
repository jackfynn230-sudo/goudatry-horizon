//! Noise caves through the whole stone column, and the cave biomes.
//!
//! The Java Wild Overworld's design (ecology 33), rewritten:
//!
//! - **Caverns** ("cheese"): big rooms where two scales of 3-D noise rise above a
//!   threshold that swells and shrinks with depth, so some depth bands are
//!   cavernous and others mostly solid.
//! - **Tunnels** ("spaghetti") and **crawlways** ("noodles"): where two independent
//!   noise sheets are both near zero, giving long winding tubes.
//! - They run from 24 blocks under the ground (so they never open at the surface
//!   or thin a river bed) down to Y -960 (near the world's floor), under
//!   mountains too. Vanilla's cave and canyon carvers, raised with the world
//!   (`goudatry:cave` and friends), still add their tunnels with mouths, up to
//!   Y 784 (old 180).
//! - Underground water and lava come from the noise settings' aquifers.
//! - **Cave biomes** by 3-D zone: lush caves and dripstone caves anywhere above
//!   Y 124 (old -480), and the deep dark below Y 84 (old -520, where GoudaTry's
//!   ancient cities start). Absolute heights from before the Dec 13 raise are
//!   written `y(N)` (`geography::RAISE`).
//!
//! The caves are the density function `{"type": "goudatry:wild_caves"}`: rock is
//! positive, air negative. The noise settings take the minimum of it and the land
//! (`goudatry:wild_floor`), inside vanilla's `interpolated` (one sample per 4x8x4
//! cell), so chunk fill and far terrain agree. Pure in seed and position.

use std::sync::Arc;

use mod_api::{DensityFunction, DensityFunctionType};

use super::biomes::{DEEP_DARK, DRIPSTONE_CAVES, LUSH_CAVES};
use super::density::floor_top;
use super::fmath::Portable;
use super::geography::{y, RAISE};
use super::horizon::world;
use super::noise::{field, field3, salt, smooth};
use super::World;

/// Registered id of the density function type.
pub const WILD_CAVES: &str = "goudatry:wild_caves";
/// No noise cave reaches below this.
pub const CAVE_BOTTOM: i32 = -960;
/// Solid blocks kept between a cave and the ground above it.
pub const COVER: i32 = 24;
/// The deep dark is below this (old Y -520); `goudatry:ancient_city` starts
/// 100 to 360 blocks under it (`tools/gen_terrain_data.py`).
pub const DEEP_DARK_BELOW: i32 = y(-520);
/// Lush caves are above this (old Y -480).
pub const LUSH_ABOVE: i32 = y(-480);

const CHEESE: u64 = 0x4348_4545_5345;
const CHEESE_DETAIL: u64 = 0x4348_4545_5344;
const TUBE_A: u64 = 0x5455_4245_41;
const TUBE_B: u64 = 0x5455_4245_42;
const NOODLE_A: u64 = 0x4E4F_4F44_4C41;
const NOODLE_B: u64 = 0x4E4F_4F44_4C42;
const WIDTH: u64 = 0x5749_4454_48;
const DENSITY: u64 = 0x4445_4E53_49;
const LUSH: u64 = 0x4C55_5348;
const DRIP: u64 = 0x4452_4950;
const DARK: u64 = 0x4441_524B;

/// How cavernous a region is, in [-1, 1]: one value per column, 700-block features.
fn region(seed: u64, x: f64, z: f64) -> f64 {
    field(salt(seed, DENSITY), x, z, 700.0)
}

/// How cavernous a depth band is, in [0, 1]. The bands keep their old-world
/// heights: `y` is lowered by the world's raise first.
fn band(y: f64) -> f64 {
    let y = y - RAISE as f64;
    0.5 + 0.5 * (y / 170.0 + 1.3).psin() * (y / 61.0).pcos()
}

/// Air where positive.
fn openness(seed: u64, x: f64, y: f64, z: f64, region: f64) -> f64 {
    let n = |field: u64, size: f64, tall: f64| field3(salt(seed, field), x, y, z, size, tall);
    let cheese = n(CHEESE, 96.0, 56.0) * 0.72 + n(CHEESE_DETAIL, 38.0, 24.0) * 0.28;
    let cheese_air = cheese - (0.60 - 0.13 * band(y) - 0.06 * region);
    let width = 0.052 + 0.022 * n(WIDTH, 180.0, 90.0) + 0.012 * region;
    let tube = width - n(TUBE_A, 72.0, 46.0).abs().max(n(TUBE_B, 72.0, 46.0).abs());
    let noodle_width = 0.030 + 0.008 * region;
    let noodle = noodle_width - n(NOODLE_A, 30.0, 22.0).abs().max(n(NOODLE_B, 30.0, 22.0).abs());
    cheese_air.max((tube * 2.2).max(noodle * 1.6))
}

/// Cave density at one block of a column whose highest carvable block is `top`
/// and whose region value is `region`: positive rock, negative air, in [-1, 1].
fn density(seed: u64, x: f64, y: i32, z: f64, top: i32, region: f64) -> f32 {
    if y > top || y < CAVE_BOTTOM {
        return 1.0;
    }
    let mut v = openness(seed, x, y as f64, z, region);
    // Fade in over the top 16 blocks, so caverns never thin the cover.
    if top - y < 16 {
        v -= 0.10 * (1.0 - smooth(((top - y) as f64 / 16.0).clamp(0.0, 1.0)));
    }
    (-4.0 * v).clamp(-1.0, 1.0) as f32
}

/// Highest block a noise cave may open in, for one column.
fn top(world: &World, x: f64, z: f64) -> i32 {
    floor_top(&world.sample(x, z)) - 1 - COVER
}

/// The cave biome at a block, if it is in one. `floor` is the column's
/// [`floor_top`].
pub fn cave_biome(world: &World, x: i32, at: i32, z: i32, floor: i32) -> Option<u16> {
    if at > floor - 20 || at < CAVE_BOTTOM - 20 {
        return None;
    }
    let (fx, fy, fz) = (x as f64, at as f64, z as f64);
    let n = |field: u64, size: f64, tall: f64| field3(salt(world.seed, field), fx, fy, fz, size, tall);
    if at < DEEP_DARK_BELOW && n(DARK, 300.0, 160.0) > 0.15 {
        return Some(DEEP_DARK);
    }
    if at > LUSH_ABOVE && n(LUSH, 260.0, 140.0) > 0.40 {
        return Some(LUSH_CAVES);
    }
    if n(DRIP, 240.0, 130.0) > 0.38 {
        return Some(DRIPSTONE_CAVES);
    }
    None
}

pub struct CavesType;

impl DensityFunctionType for CavesType {
    fn decode(&self, _json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        Ok(Arc::new(Caves))
    }
}

struct Caves;

impl DensityFunction for Caves {
    fn range(&self) -> [f32; 2] {
        [-1.0, 1.0]
    }

    fn sample(&self, p: [i32; 3], seed: i64) -> f32 {
        let w = world(seed);
        let (x, z) = (p[0] as f64, p[2] as f64);
        density(w.seed, x, p[1], z, top(&w, x, z), region(w.seed, x, z))
    }

    /// The column terms (its cover height and region) once per column.
    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], seed: i64, out: &mut [f32]) {
        let w = world(seed);
        let at = |axis: usize, i: usize| origin[axis].wrapping_add((i as i32).wrapping_mul(step[axis]));
        let mut index = 0;
        for k in 0..count[2] {
            for i in 0..count[0] {
                let (x, z) = (at(0, i) as f64, at(2, k) as f64);
                let top = top(&w, x, z);
                let region = region(w.seed, x, z);
                for j in 0..count[1] {
                    out[index] = density(w.seed, x, at(1, j), z, top, region);
                    index += 1;
                }
            }
        }
    }
}
