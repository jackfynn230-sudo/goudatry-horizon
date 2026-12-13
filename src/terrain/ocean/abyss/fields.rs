//! Read-only sea queries shared by the abyss set pieces: the open-sea test, the
//! geography's column, temperature, the atoll platforms and the deep-sea fields
//! (quiet basins, hadal rifts, hydrothermal activity, brine pockets) with the
//! quiet-basin silt bed.
//!
//! The deep fields mirror `super::super::geology::deep` (private there), with
//! the same salts and sizes, so these answers agree with the floor that
//! geology shaped and the beds it laid. Keep them in step with `deep.rs` (or
//! replace this file with a public query there).

use super::super::super::climate::Climate;
use super::super::super::geography::{Column, Geography, MIN_Y, SEA_LEVEL};
use super::super::super::noise::{field, field01, ramp, salt};
use super::super::tropical;

/// Mirrors of `geology::deep`'s private field ids, `geography::COAST` and
/// `biomes::ARCTIC`.
mod ids {
    pub const BASIN: u64 = 0x4142_5953_5350_4C41; // "ABYSSPLA"
    pub const THERMAL: u64 = 0x4859_4452_4F54_4845; // "HYDROTHE"
    pub const VENT_RIDGE: u64 = 0x4859_4452_4F52_4944; // "HYDRORID"
    pub const RIFT_WARP: u64 = 0x4841_4441_4C57_4152; // "HADALWAR"
    pub const RIFT_AXIS: u64 = 0x4841_4441_4C41_5849; // "HADALAXI"
    pub const RIFT_PROVINCE: u64 = 0x4841_4441_4C50_524F; // "HADALPRO"
    pub const POCKET: u64 = 0x4252_494E_4550_4F43; // "BRINEPOC"
    pub const ARCTIC: u64 = 0x4152_4354_4943_3135; // "ARCTIC15"
    pub const COAST: f64 = 0.090;
}

/// The sea, as the set pieces ask about it. Salts only, cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct Sea {
    pub seed: u64,
    host: Geography,
    climate: Climate,
    tropical: tropical::Shape,
    basin: u64,
    thermal: u64,
    vent_ridge: u64,
    rift_warp: u64,
    rift_axis: u64,
    rift_province: u64,
    pocket: u64,
    arctic: u64,
}

impl Sea {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            climate: Climate::new(seed),
            tropical: tropical::Shape::new(seed),
            basin: salt(seed, ids::BASIN),
            thermal: salt(seed, ids::THERMAL),
            vent_ridge: salt(seed, ids::VENT_RIDGE),
            rift_warp: salt(seed, ids::RIFT_WARP),
            rift_axis: salt(seed, ids::RIFT_AXIS),
            rift_province: salt(seed, ids::RIFT_PROVINCE),
            pocket: salt(seed, ids::POCKET),
            arctic: salt(seed, ids::ARCTIC),
        }
    }

    /// Whether (x, z) is open sea: the geography's continental test alone.
    pub fn ocean(&self, x: i32, z: i32) -> bool {
        self.host.continentalness(x as f64, z as f64) < ids::COAST
    }

    /// The geography's column (its sea floor already reshaped by the geology).
    pub fn column(&self, x: i32, z: i32) -> Column {
        self.host.column(x as f64, z as f64)
    }

    pub fn temperature(&self, x: f64, z: f64) -> f64 {
        self.climate.temperature(x, z)
    }

    /// Whether (x, z) is on a tropical atoll platform.
    pub fn platform(&self, x: i32, z: i32) -> bool {
        self.tropical.platform(x as f64, z as f64)
    }

    /// 0..1: a quiet abyssal basin (`deep::Deep::basin`).
    pub fn basin(&self, x: f64, z: f64) -> f64 {
        ramp(field(self.basin, x, z, 7_600.0), -0.06, 0.50)
    }

    /// -1..1: hydrothermal activity (`deep::Deep::thermal`).
    pub fn thermal(&self, x: f64, z: f64) -> f64 {
        field(self.thermal, x, z, 8_200.0)
    }

    /// 0..1: on a hadal rift (`deep::Deep::rift`).
    pub fn rift(&self, x: f64, z: f64) -> f64 {
        let warp = field(self.rift_warp, x, z, 3_300.0) * 600.0;
        let axis = field(self.rift_axis, x + warp, z - warp, 5_900.0).abs();
        let province = ramp(field(self.rift_province, x, z, 12_000.0), -0.10, 0.42);
        (1.0 - ramp(axis, 0.018, 0.16)) * province
    }

    /// Whether a sea column whose top block is `top` has geology's quiet-basin
    /// silt bed (Java `materialRule() == EpicDeepOceanTerrain.SILT`): the deep
    /// bed order of `deep::Deep::bed`, in seas at 0.40 and warmer.
    pub fn silt(&self, x: f64, z: f64, top: i32) -> bool {
        let depth = (SEA_LEVEL - 1 - top) as f64;
        // As `deep::Deep::bed` (Java 760, 750 and 830): the world raise (Dec 13)
        // squeezes floors below Y -40 into 8 blocks, so final depths stop near 748.
        if !(350.0..720.0).contains(&depth) || self.temperature(x, z) < 0.40 {
            return false;
        }
        let rift = self.rift(x, z);
        if depth > 690.0 && rift > 0.35 && field(self.pocket, x, z, 190.0) > 0.40 {
            return false;
        }
        if depth > 720.0 && rift > 0.55 {
            return false;
        }
        if depth > 400.0 && self.thermal(x, z) > 0.22 && field(self.vent_ridge, x, z, 1_500.0).abs() < 0.28 {
            return false;
        }
        self.basin(x, z) > 0.62
    }

    /// Whether a sea column is in the Colossal Arctic (`biomes::ocean_biome`).
    pub fn arctic(&self, x: i32, z: i32, c: &Column) -> bool {
        let (fx, fz) = (x as f64, z as f64);
        let t = self.temperature(fx, fz);
        t < 0.38
            && c.water_depth() >= 28.0
            && field01(self.arctic, fx, fz, 5_200.0) > if t < 0.18 { 0.18 } else { 0.41 }
    }
}

/// The top solid block of a column (Java `floorY()`).
pub fn top(c: &Column) -> i32 {
    c.surface_y.ceil() as i32 - 1
}

/// Java `OceanResourceField.deep`: sea at least `depth` deep, its floor clear
/// of the world's bottom.
pub fn deep(c: &Column, depth: f64) -> bool {
    c.ocean && c.water_depth() >= depth && c.surface_y > (MIN_Y + 16) as f64
}
