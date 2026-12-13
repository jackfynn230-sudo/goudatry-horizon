//! The regions' 3-D shapes as density functions: `{"type": "goudatry:wild_solid"}`
//! and `{"type": "goudatry:wild_air"}`.
//!
//! A column height can't hold an arch, a floating terrace or a cave gallery. The
//! regions name them per column as runs of blocks (`landforms::Features::solids`
//! and `voids`), and these two functions turn the runs into density:
//!
//! - `wild_solid` is 1 inside a solid run and -1 elsewhere;
//! - `wild_air` is -1 inside an air run and 1 elsewhere.
//!
//! `data/goudatry/worldgen/noise_settings/wild_overworld.json` folds them in as
//! `min(max(land, wild_solid), wild_air)`: a solid run fills whatever the land and
//! caves left open, an air run cuts through anything, and elsewhere the land is
//! unchanged (its values beyond ±1 only clamp to ±1, keeping their sign). Both sit
//! outside the `interpolated` cave term, so they are exact per block, and like the
//! land they reach chunk fill, far terrain and structure heights alike.

use std::sync::Arc;

use mod_api::{DensityFunction, DensityFunctionType};

use super::horizon::world;

/// Registered ids of the density function types.
pub const WILD_SOLID: &str = "goudatry:wild_solid";
pub const WILD_AIR: &str = "goudatry:wild_air";

#[derive(Clone, Copy)]
enum Kind {
    Solid,
    Air,
}

pub struct ShapesType(Kind);

impl ShapesType {
    pub fn solid() -> Self {
        Self(Kind::Solid)
    }

    pub fn air() -> Self {
        Self(Kind::Air)
    }
}

impl DensityFunctionType for ShapesType {
    fn decode(&self, _json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        Ok(Arc::new(Shapes(self.0)))
    }
}

struct Shapes(Kind);

impl Shapes {
    /// The runs of column (x, z).
    fn runs(&self, seed: i64, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        out.clear();
        let w = world(seed);
        match self.0 {
            Kind::Solid => w.landforms.solids(x, z, out),
            Kind::Air => w.landforms.voids(x, z, out),
        }
    }

    fn value(&self, runs: &[(i32, i32)], y: i32) -> f32 {
        let inside = runs.iter().any(|&(from, to)| from <= y && y <= to);
        match (self.0, inside) {
            (Kind::Solid, true) | (Kind::Air, false) => 1.0,
            (Kind::Solid, false) | (Kind::Air, true) => -1.0,
        }
    }
}

impl DensityFunction for Shapes {
    fn range(&self) -> [f32; 2] {
        [-1.0, 1.0]
    }

    fn sample(&self, p: [i32; 3], seed: i64) -> f32 {
        let mut runs = Vec::new();
        self.runs(seed, p[0], p[2], &mut runs);
        self.value(&runs, p[1])
    }

    /// The runs once per column.
    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], seed: i64, out: &mut [f32]) {
        let at = |axis: usize, i: usize| origin[axis].wrapping_add((i as i32).wrapping_mul(step[axis]));
        let mut runs = Vec::new();
        let mut index = 0;
        for k in 0..count[2] {
            for i in 0..count[0] {
                self.runs(seed, at(0, i), at(2, k), &mut runs);
                for j in 0..count[1] {
                    out[index] = self.value(&runs, at(1, j));
                    index += 1;
                }
            }
        }
    }
}
