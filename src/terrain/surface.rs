//! What a column is made of: a first, simple material pass for the vertical
//! slice. The full GoudaTry material set (habitat soils, deep soils on gentle
//! ground, scree, regional palettes) replaces this in a later pass.

use super::geography::SEA_LEVEL;
use super::Sample;

/// Top-down layers of one column, as material codes the generator maps to blocks.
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

/// Choose the surface for a finished column. `slope` is rise per block,
/// `snowline` the regional alpine snowline, `temperature` 0..1.
pub fn surface(s: &Sample, slope: f64, snowline: f64, temperature: f64) -> Surface {
    let y = s.floor_y;
    let wet = s.water_depth() > 0.0;
    let layer = |top, under, top_depth, under_depth| Surface { top, under, top_depth, under_depth };

    if s.ocean() {
        let depth = s.water_depth();
        return if depth < 12.0 {
            layer(Material::Sand, Material::Sand, 3, 3)
        } else if depth < 60.0 {
            layer(Material::Sand, Material::Gravel, 1, 3)
        } else {
            layer(Material::Gravel, Material::Stone, 2, 0)
        };
    }
    if wet {
        return if s.lake {
            layer(Material::Clay, Material::Dirt, 1, 2)
        } else if s.sediment > 0.4 {
            layer(Material::Sand, Material::Gravel, 2, 2)
        } else {
            layer(Material::Gravel, Material::Stone, 2, 0)
        };
    }
    if y > snowline {
        return layer(Material::Snow, Material::Stone, 2, 0);
    }
    if slope > 1.4 || (y > 430.0 && slope > 0.9) {
        return layer(Material::Stone, Material::Stone, 1, 0);
    }
    if y < SEA_LEVEL as f64 + 4.0 || s.delta || s.sediment > 0.6 {
        return layer(Material::Sand, Material::Sandstone, 3, 3);
    }
    if temperature > 0.82 && s.riparian < 0.2 {
        return layer(Material::Sand, Material::Sandstone, 4, 6);
    }
    if s.riparian > 0.5 && temperature > 0.55 {
        return layer(Material::Mud, Material::Dirt, 1, 3);
    }
    let soil = if slope < 0.35 { 4 } else { 2 };
    layer(Material::Grass, Material::Dirt, 1, soil)
}
