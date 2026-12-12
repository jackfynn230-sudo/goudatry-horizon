//! Regional climate: temperature, moisture and two sub-biome selectors.
//!
//! Climate zones are irregular warped regions, not stripes. Each field is
//! flattened so a given threshold always selects the same share of the world,
//! which keeps biome proportions predictable while shapes stay natural.

use super::noise::{regional, salt};

/// Feature sizes in blocks: a hot or wet zone spans tens of kilometres.
const TEMPERATURE_SIZE: f64 = 40_000.0;
const MOISTURE_SIZE: f64 = 12_000.0;
const BAMBOO_SIZE: f64 = 4_000.0;
const PALE_SIZE: f64 = 8_000.0;

mod fields {
    pub const TEMPERATURE: u64 = 0x5445_4D50_4552_4154; // "TEMPERAT"
    pub const MOISTURE: u64 = 0x4D4F_4953_5455_5245; // "MOISTURE"
    pub const BAMBOO: u64 = 0x4241_4D42_4F4F_4A4E; // "BAMBOOJN"
    pub const PALE: u64 = 0x5041_4C45_4741_5244; // "PALEGARD"
}

/// The climate of one world. Holds only salts; no global state.
#[derive(Clone, Copy, Debug)]
pub struct Climate {
    temperature: u64,
    moisture: u64,
    bamboo: u64,
    pale: u64,
}

impl Climate {
    pub fn new(seed: u64) -> Self {
        Self {
            temperature: salt(seed, fields::TEMPERATURE),
            moisture: salt(seed, fields::MOISTURE),
            bamboo: salt(seed, fields::BAMBOO),
            pale: salt(seed, fields::PALE),
        }
    }

    /// Regional temperature in [0, 1].
    pub fn temperature(&self, x: f64, z: f64) -> f64 {
        0.5 + 0.5 * regional(self.temperature, x, z, TEMPERATURE_SIZE)
    }

    /// Regional moisture in [0, 1].
    pub fn moisture(&self, x: f64, z: f64) -> f64 {
        0.5 + 0.5 * regional(self.moisture, x, z, MOISTURE_SIZE)
    }

    /// Bamboo selector in [-1, 1], used inside warm wet jungle.
    pub fn bamboo(&self, x: f64, z: f64) -> f64 {
        regional(self.bamboo, x, z, BAMBOO_SIZE)
    }

    /// Pale garden selector in [-1, 1], used inside wet dark forest.
    pub fn pale(&self, x: f64, z: f64) -> f64 {
        regional(self.pale, x, z, PALE_SIZE)
    }
}
