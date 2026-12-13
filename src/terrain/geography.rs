//! Macro geography: continents, ocean floors, mountains and the snowline.
//!
//! Design kept from GoudaTry's Wild Overworld: a tall world (Y -1024 to 1536,
//! sea at 96), about 60% ocean, broad shelves falling to deep basins with rare
//! trenches, coasts rising through plains and foothills, and only some inland
//! provinces lifted into mountains up to about 1,400 blocks, with wide glacial
//! troughs cut through the highest ranges. Rivers and lakes are carved later
//! by the drainage model; this is the uncarved land.

use super::noise::{clamp01, field, field01, ramp, salt, smooth, value};
use super::fmath::Portable;

/// Lowest block of the Overworld.
pub const MIN_Y: i32 = -1024;
/// One past the highest block of the Overworld.
pub const MAX_Y: i32 = 1536;
/// Still-water surface of the sea.
pub const SEA_LEVEL: i32 = 96;

/// Continentalness below this is ocean. Chosen so about 60% of the world is sea.
const COAST: f64 = 0.090;

/// One column of uncarved geography.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// Solid ground (or sea floor) height, fractional.
    pub surface_y: f64,
    /// Whether this column is open sea.
    pub ocean: bool,
    /// Continental field in roughly [-1, 1]; `COAST` is the shoreline.
    pub continentalness: f64,
    /// 0..1 strength of the mountain-building province here.
    pub uplift: f64,
    /// 0..1 strength of an ocean trench here.
    pub trench: f64,
}

impl Column {
    /// Water depth above the floor (0 on land).
    pub fn water_depth(&self) -> f64 {
        if self.ocean { (SEA_LEVEL as f64 - self.surface_y).max(0.0) } else { 0.0 }
    }
}

/// Field ids, hashed with the world seed so each field is independent.
mod fields {
    pub const CONTINENT_A: u64 = 0x5A12_B13F_921;
    pub const CONTINENT_B: u64 = 0x31DC_B33A_81;
    pub const CONTINENT_C: u64 = 0x764B_15E1_D1;
    pub const BATHYMETRY: u64 = 0x4C41_D3D9_B2;
    pub const TRENCH_AXIS: u64 = 0x9EA7_4AC3_4B;
    pub const TRENCH_PROVINCE: u64 = 0x54B8_7B12_7A;
    pub const LOWLAND_RELIEF: u64 = 0x6312_D189_13;
    pub const PROVINCE: u64 = 0x724A_51FA_73;
    pub const RIDGE: u64 = 0x4279_B1E6_43;
    pub const SHOULDER: u64 = 0x27C3_43DA_1E;
    pub const TROUGH_MEANDER: u64 = 0x6B4C_2D81_3A74;
    pub const SNOW_BROAD: u64 = 0x1983_DA4F_EAF2;
    pub const SNOW_LOCAL: u64 = 0x47A8_C323_5B15;
}

/// The macro geography of one world. Cheap to build and copy; holds only salts.
#[derive(Clone, Copy, Debug)]
pub struct Geography {
    continent: [u64; 3],
    bathymetry: u64,
    trench_axis: u64,
    trench_province: u64,
    lowland_relief: u64,
    province: u64,
    ridge: u64,
    shoulder: u64,
    trough_meander: u64,
    snow_broad: u64,
    snow_local: u64,
}

impl Geography {
    pub fn new(seed: u64) -> Self {
        use fields::*;
        Self {
            continent: [salt(seed, CONTINENT_A), salt(seed, CONTINENT_B), salt(seed, CONTINENT_C)],
            bathymetry: salt(seed, BATHYMETRY),
            trench_axis: salt(seed, TRENCH_AXIS),
            trench_province: salt(seed, TRENCH_PROVINCE),
            lowland_relief: salt(seed, LOWLAND_RELIEF),
            province: salt(seed, PROVINCE),
            ridge: salt(seed, RIDGE),
            shoulder: salt(seed, SHOULDER),
            trough_meander: salt(seed, TROUGH_MEANDER),
            snow_broad: salt(seed, SNOW_BROAD),
            snow_local: salt(seed, SNOW_LOCAL),
        }
    }

    /// Continental field: three octaves at 17 km, 6.4 km and 2.1 km.
    pub fn continentalness(&self, x: f64, z: f64) -> f64 {
        0.72 * field(self.continent[0], x, z, 17_000.0)
            + 0.21 * field(self.continent[1], x, z, 6_400.0)
            + 0.07 * field(self.continent[2], x, z, 2_100.0)
    }

    /// The uncarved column at (x, z).
    pub fn column(&self, x: f64, z: f64) -> Column {
        let continentalness = self.continentalness(x, z);
        let signed = continentalness - COAST;
        if signed < 0.0 {
            self.ocean(x, z, continentalness, signed)
        } else {
            self.land(x, z, continentalness, signed)
        }
    }

    /// Broad shelves, then slopes, then deep basins, with rare trenches.
    fn ocean(&self, x: f64, z: f64, continentalness: f64, signed: f64) -> Column {
        let offshore = smooth(clamp01(-signed * 3.2));
        let variation = field01(self.bathymetry, x, z, 2_900.0);
        let mut depth = 2.0 + 595.0 * offshore * offshore + 100.0 * offshore * offshore * variation;

        // Thin trench axes, only inside active trench provinces, far offshore.
        let axis = field(self.trench_axis, x, z, 8_500.0).abs();
        let province = field(self.trench_province, x, z, 12_000.0);
        let trench = smooth(clamp01((0.10 - axis) * 10.0))
            * smooth(clamp01((province - 0.22) * 4.0))
            * offshore;
        depth += 340.0 * trench * offshore;

        let floor = (SEA_LEVEL as f64 - depth).max(MIN_Y as f64 + 70.0);
        Column { surface_y: floor, ocean: true, continentalness, uplift: 0.0, trench }
    }

    /// Coast to plains to foothills; some provinces become great ranges.
    fn land(&self, x: f64, z: f64, continentalness: f64, signed: f64) -> Column {
        let inland = smooth(clamp01(signed * 3.3));
        let relief = field01(self.lowland_relief, x, z, 920.0);
        let mut y = SEA_LEVEL as f64 + 2.0 + 200.0 * inland + 57.0 * inland * relief;

        let province = field01(self.province, x, z, 9_500.0);
        let uplift = smooth(clamp01((province - 0.48) * 2.5)) * inland;
        // Ridges are stretched (1.75 km by 2.35 km) so ranges have a grain.
        let ridge = smooth(clamp01(1.0 - value(self.ridge, x / 1_750.0, z / 2_350.0).abs()));
        let shoulder = field01(self.shoulder, x, z, 3_600.0);
        y += 1_190.0 * uplift * uplift * ridge * ridge * shoulder;

        // Wide, meandering glacial troughs through the highest ranges only.
        let glaciated = ramp(y, 430.0, 850.0) * ramp(uplift, 0.24, 0.70);
        if glaciated > 1e-4 {
            let meander = 350.0 * field(self.trough_meander, x, z, 7_400.0);
            let axis = (0.68 * z + 0.42 * x + meander) / 1_580.0;
            let lateral = axis.psin().abs();
            let floor = 1.0 - ramp(lateral, 0.32, 0.75);
            y -= 112.0 * glaciated * floor;
        }

        let surface_y = y.clamp(SEA_LEVEL as f64 + 1.0, MAX_Y as f64 - 24.0);
        Column { surface_y, ocean: false, continentalness, uplift, trench: 0.0 }
    }

    /// Alpine snowline: about Y 750, drifting slowly by region.
    pub fn snowline_y(&self, x: f64, z: f64) -> f64 {
        750.0 + 135.0 * field(self.snow_broad, x, z, 11_600.0) + 45.0 * field(self.snow_local, x, z, 2_300.0)
    }

    /// Steepest rise per block, by central differences over 12 blocks.
    pub fn slope(&self, x: f64, z: f64) -> f64 {
        const D: f64 = 12.0;
        let h = |x, z| self.column(x, z).surface_y;
        let dx = (h(x + D, z) - h(x - D, z)) / (2.0 * D);
        let dz = (h(x, z + D) - h(x, z - D)) / (2.0 * D);
        dx.phypot(dz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_sixty_percent_ocean() {
        let geo = Geography::new(20261211);
        let (mut ocean, mut total) = (0, 0);
        for i in -60..60 {
            for j in -60..60 {
                total += 1;
                if geo.column(i as f64 * 1_031.0, j as f64 * 997.0).ocean {
                    ocean += 1;
                }
            }
        }
        let share = ocean as f64 / total as f64;
        assert!((0.45..0.75).contains(&share), "ocean share {share}");
    }

    #[test]
    fn columns_stay_inside_the_world() {
        let geo = Geography::new(1);
        for i in 0..20_000 {
            let c = geo.column(i as f64 * 613.0 - 6e6, i as f64 * 389.0 - 4e6);
            assert!(c.surface_y >= MIN_Y as f64 + 70.0 && c.surface_y < MAX_Y as f64 - 23.0);
            if !c.ocean {
                assert!(c.surface_y > SEA_LEVEL as f64);
            }
        }
    }
}
