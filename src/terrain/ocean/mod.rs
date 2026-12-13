//! The open sea's own geology, under the geography's shelves, slopes and basins:
//!
//! - `geology`: submarine trunk canyons with tributaries and stepped shoulders,
//!   rises and plateaus, polar ridges and glacial scours, quiet sediment basins,
//!   hadal rifts and brine depressions, flooded terrace undercuts and crystal
//!   fractures off the canyons, and the canyon rock bridges (Java
//!   `EpicOceanGeology`, `EpicSubmarineTerrain`, `EpicPolarOceanTerrain`,
//!   `EpicDeepOceanTerrain`, `EpicOceanCaverns`, `EpicOceanRockField` bridges);
//! - `tropical`: carbonate atolls with lagoons, blue holes with a sea tunnel and
//!   flooded limestone grottos (Java `EpicTropicalOcean`, `EpicBlueHoleGrottos`).
//!
//! The floor shape is part of the geography ([`Seafloor::reshape`], called from
//! `Geography::ocean`), so rivers, regions and far terrain all see it. Enclosed
//! shapes are `landforms::Features` solids and voids, and the sea-floor bed
//! materials are `details` runs over the floor's top blocks (far terrain doesn't
//! need them: they sit under the sea).

use super::geography::Geography;
use super::landforms::{Band, Features};

pub mod abyss;
pub mod arctic;
pub mod geology;
pub mod tropical;

/// The sea floor's shape. Cheap to copy: it holds only salts, like `Geography`.
#[derive(Clone, Copy, Debug)]
pub struct Seafloor {
    geology: geology::Shape,
    tropical: tropical::Shape,
}

impl Seafloor {
    pub fn new(seed: u64) -> Self {
        Self { geology: geology::Shape::new(seed), tropical: tropical::Shape::new(seed) }
    }

    /// The sea floor at (x, z), given the geography's own `floor` there.
    /// `offshore` is 0 at the coast and 1 far out; `continentalness` is the
    /// continental field (the coast is at `geography::COAST`). Pure.
    pub fn reshape(&self, x: f64, z: f64, floor: f64, offshore: f64, continentalness: f64) -> f64 {
        let floor = self.geology.reshape(x, z, floor, offshore, continentalness);
        self.tropical.reshape(x, z, floor, offshore, continentalness)
    }
}

/// The sea's enclosed shapes and bed materials, as a landform.
pub struct Ocean {
    geology: geology::Features,
    tropical: tropical::Features,
}

impl Ocean {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { geology: geology::Features::new(seed, host), tropical: tropical::Features::new(seed, host) }
    }
}

/// Every block the sea's `details` may name.
pub const DECOR_BLOCKS: &[&[&str]] = &[geology::DECOR_BLOCKS, tropical::DECOR_BLOCKS];

impl Features for Ocean {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        self.geology.solids(x, z, out);
        self.tropical.solids(x, z, out);
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        self.geology.voids(x, z, out);
        self.tropical.voids(x, z, out);
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        self.geology.details(x, z, floor, out);
        self.tropical.details(x, z, floor, out);
    }
}
