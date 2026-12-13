//! Deep and polar sea floors: quiet sediment basins, continuous hadal rifts
//! and brine depressions (Java `EpicDeepOceanTerrain`), and submerged polar
//! ridgelines with glacial scours (Java `EpicPolarOceanTerrain`), with their
//! beds. Sizes are in `super`'s docs. Every function is a few value-noise
//! samples, behind a depth test.

use std::f64::consts::PI;

use super::super::super::fmath::Portable;
use super::super::super::geography::yf;
use super::super::super::noise::{field, ramp, salt};
use super::{Bed, LOWEST, SEA};

/// Field ids (the Java salts), hashed with the seed.
mod ids {
    pub const BASIN: u64 = 0x4142_5953_5350_4C41; // "ABYSSPLA"
    pub const BASIN_BED: u64 = 0x4142_5953_5342_4544; // "ABYSSBED"
    pub const BASIN_HILLS: u64 = 0x4142_5953_5348_494C; // "ABYSSHIL"
    pub const THERMAL: u64 = 0x4859_4452_4F54_4845; // "HYDROTHE"
    pub const VENT_RIDGE: u64 = 0x4859_4452_4F52_4944; // "HYDRORID"
    pub const RIFT_WARP: u64 = 0x4841_4441_4C57_4152; // "HADALWAR"
    pub const RIFT_AXIS: u64 = 0x4841_4441_4C41_5849; // "HADALAXI"
    pub const RIFT_PROVINCE: u64 = 0x4841_4441_4C50_524F; // "HADALPRO"
    pub const POCKET: u64 = 0x4252_494E_4550_4F43; // "BRINEPOC"
    pub const POLAR_WARP: u64 = 0x504F_4C41_5257_4152; // "POLARWAR"
    pub const POLAR_RIDGE: u64 = 0x504F_4C41_5252_4944; // "POLARRID"
    pub const POLAR_BED: u64 = 0x504F_4C41_5242_4544; // "POLARBED"
}

#[derive(Clone, Copy, Debug)]
pub struct Deep {
    basin: u64,
    basin_bed: u64,
    basin_hills: u64,
    thermal: u64,
    vent_ridge: u64,
    rift_warp: u64,
    rift_axis: u64,
    rift_province: u64,
    pocket: u64,
    polar_warp: u64,
    polar_ridge: u64,
    polar_bed: u64,
}

impl Deep {
    pub fn new(seed: u64) -> Self {
        Self {
            basin: salt(seed, ids::BASIN),
            basin_bed: salt(seed, ids::BASIN_BED),
            basin_hills: salt(seed, ids::BASIN_HILLS),
            thermal: salt(seed, ids::THERMAL),
            vent_ridge: salt(seed, ids::VENT_RIDGE),
            rift_warp: salt(seed, ids::RIFT_WARP),
            rift_axis: salt(seed, ids::RIFT_AXIS),
            rift_province: salt(seed, ids::RIFT_PROVINCE),
            pocket: salt(seed, ids::POCKET),
            polar_warp: salt(seed, ids::POLAR_WARP),
            polar_ridge: salt(seed, ids::POLAR_RIDGE),
            polar_bed: salt(seed, ids::POLAR_BED),
        }
    }

    /// 0..1: a quiet abyssal basin.
    fn basin(&self, x: f64, z: f64) -> f64 {
        ramp(field(self.basin, x, z, 7_600.0), -0.06, 0.50)
    }

    /// -1..1: hydrothermal activity.
    fn thermal(&self, x: f64, z: f64) -> f64 {
        field(self.thermal, x, z, 8_200.0)
    }

    /// 0..1: on a hadal rift.
    fn rift(&self, x: f64, z: f64) -> f64 {
        let warp = field(self.rift_warp, x, z, 3_300.0) * 600.0;
        let axis = field(self.rift_axis, x + warp, z - warp, 5_900.0).abs();
        let province = ramp(field(self.rift_province, x, z, 12_000.0), -0.10, 0.42);
        (1.0 - ramp(axis, 0.018, 0.16)) * province
    }

    /// -1..1: brine pockets where high.
    fn pocket(&self, x: f64, z: f64) -> f64 {
        field(self.pocket, x, z, 190.0)
    }

    /// Basins, rifts and brine pockets under 350 blocks of water or more
    /// (Java `EpicDeepOceanTerrain.floor`). `fade` is the temperate fade-in;
    /// `trench` is how far the geography's own trench already cut, which the
    /// basins don't fill and the rifts don't add to.
    pub fn floor(&self, floor: f64, x: f64, z: f64, fade: f64, trench: f64) -> f64 {
        let depth = SEA - floor;
        if depth < 350.0 || fade <= 0.0 {
            return floor;
        }
        let calm = 1.0 - ramp(trench, 0.0, 120.0);
        let quiet = self.basin(x, z) * ramp(depth, 350.0, 540.0) * fade * calm;
        let mut floor = floor;
        if quiet > 0.0 {
            let basin_y =
                yf(-450.0) + 58.0 * field(self.basin_bed, x, z, 5_100.0) + 9.0 * field(self.basin_hills, x, z, 730.0);
            floor += (basin_y - floor) * quiet * 0.86;
        }
        let rift = self.rift(x, z) * ramp(depth, 380.0, 560.0) * fade;
        if rift > 0.0 {
            let cut = rift * (235.0 + 220.0 * ramp(self.thermal(x, z), -0.3, 0.5));
            floor -= (cut - trench).max(0.0);
            // Java 750. This is the unsqueezed floor, but anything deeper than
            // 740 is squeezed into 8 blocks by `geography::soft_floor`, so the
            // pockets start at 690, where they still show.
            if rift > 0.35 && SEA - floor > 690.0 {
                let pocket = self.pocket(x, z);
                if pocket > 0.30 {
                    floor -= 8.0 + 30.0 * ramp(pocket, 0.30, 0.70);
                }
            }
        }
        floor.max(LOWEST)
    }

    /// The deep beds (Java `EpicDeepOceanTerrain.material`), for 0.40 and warmer.
    pub fn bed(&self, depth: f64, x: f64, z: f64) -> Option<Bed> {
        if depth < 350.0 {
            return None;
        }
        let rift = self.rift(x, z);
        // Java 750, 830 and 760: the world raise (Dec 13) squeezes floors below
        // Y -40 into 8 blocks, so final depths stop near 748. Brine starts at
        // 690, hadal rock at 720, and silt stops at 720.
        if depth > 690.0 && rift > 0.35 && self.pocket(x, z) > 0.40 {
            return Some(Bed::Brine);
        }
        if depth > 720.0 && rift > 0.55 {
            return Some(Bed::HadalRock);
        }
        if depth > 400.0 && self.thermal(x, z) > 0.22 && field(self.vent_ridge, x, z, 1_500.0).abs() < 0.28 {
            return Some(Bed::VentRock);
        }
        if depth < 720.0 && self.basin(x, z) > 0.62 {
            return Some(Bed::Silt);
        }
        None
    }

    /// 0..1: on a polar ridgeline.
    fn polar_ridge(&self, x: f64, z: f64) -> f64 {
        let warp = field(self.polar_warp, x, z, 2_600.0) * 270.0;
        let axis = field(self.polar_ridge, x + warp, z - warp, 1_100.0).abs();
        1.0 - ramp(axis, 0.07, 0.30)
    }

    /// Ridgelines and scours under 340 blocks of cold water or more (Java
    /// `EpicPolarOceanTerrain.floor`); `t` is the temperature.
    pub fn polar_floor(&self, floor: f64, x: f64, z: f64, t: f64) -> f64 {
        let depth = SEA - floor;
        if depth < 340.0 {
            return floor;
        }
        let fade = (1.0 - ramp(t, 0.29, 0.40)) * ramp(depth, 340.0, 500.0);
        if fade <= 0.0 {
            return floor;
        }
        let r = self.polar_ridge(x, z);
        let province = ramp(field(self.polar_bed, x, z, 3_100.0), -0.15, 0.48);
        let shoulder = (r * PI).psin();
        let shift = province * (r * r * (28.0 + 25.0 * province) - shoulder * 35.0);
        (floor + shift * fade).min(SEA - 300.0).max(LOWEST)
    }

    /// The polar beds (Java `EpicPolarOceanTerrain.material`).
    pub fn polar_bed(&self, depth: f64, x: f64, z: f64, t: f64) -> Option<Bed> {
        if depth < 130.0 || t > 0.35 {
            return None;
        }
        Some(if self.polar_ridge(x, z) > 0.58 { Bed::PolarRock } else { Bed::Drift })
    }
}
