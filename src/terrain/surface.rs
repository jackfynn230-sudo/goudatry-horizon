//! River and lake beds, which the water structure (`water`) lays under the water
//! it places. Every other ground material comes from the surface rules
//! (`goudatry:overworld/ground`, written by `tools/gen_terrain_data.py`), driven by
//! the biome and its ground class (`biomes::ground`); far terrain runs those too.
//! The bed palette here matches the rules' river-bed mosaic, but per block rather
//! than per 4x4 quart.

use super::noise::{field, salt};
use super::{Sample, World};

/// Top-down layers of one column, as material codes the water structure maps to blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Grass,
    Dirt,
    Sand,
    Sandstone,
    Gravel,
    Clay,
    Mud,
    Snow,
    Stone,
}

/// The top material and how many blocks deep it and its subsoil go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub top: Material,
    pub under: Material,
    /// Blocks of `top` (at least 1).
    pub top_depth: i32,
    /// Blocks of `under` beneath the top.
    pub under_depth: i32,
}

const MOSAIC: u64 = 0x4245_444D_4F53; // "BEDMOS"
/// Water this cold gets gravelly beds (as the frozen rivers do in the rules).
const COLD: f64 = 0.18;

/// The bed under a river or lake column: sand, gravel and clay in patches a few
/// blocks across. Sandy on alluvial reaches and deltas, clay in still shallows,
/// gravel in cold water.
pub fn bed(world: &World, s: &Sample, x: f64, z: f64) -> Surface {
    let layer = |top, under, top_depth, under_depth| Surface { top, under, top_depth, under_depth };
    let p = field(salt(world.seed, MOSAIC), x, z, 7.0);
    let cold = world.climate.temperature(x, z) < COLD;
    let shallow = s.water_depth() <= 6.0;

    if cold {
        return if p > 0.45 {
            layer(Material::Sand, Material::Gravel, 1, 2)
        } else {
            layer(Material::Gravel, Material::Stone, 2, 1)
        };
    }
    if s.delta || s.sediment > 0.4 {
        return if p > 0.5 {
            layer(Material::Gravel, Material::Sand, 1, 2)
        } else {
            layer(Material::Sand, Material::Sand, 2, 2)
        };
    }
    if s.lake {
        return if p < -0.2 || (shallow && p < 0.1) {
            layer(Material::Clay, Material::Dirt, 1, 2)
        } else if p > 0.4 {
            layer(Material::Sand, Material::Sand, 2, 1)
        } else {
            layer(Material::Gravel, Material::Clay, 1, 2)
        };
    }
    if p > if shallow { 0.2 } else { 0.35 } {
        layer(Material::Sand, Material::Gravel, 2, 1)
    } else if shallow && p < -0.5 {
        layer(Material::Clay, Material::Gravel, 1, 1)
    } else {
        layer(Material::Gravel, Material::Stone, 2, 1)
    }
}
