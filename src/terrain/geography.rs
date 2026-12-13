//! Macro geography: continents, ocean floors, mountains and the snowline.
//!
//! Design kept from GoudaTry's Wild Overworld: a tall world (Y -1024 to 2032,
//! sea at 700; raised by [`RAISE`] on Dec 13 from Java's -1024 to 1536 with the
//! sea at 96), about 60% ocean, broad shelves falling to deep basins with rare
//! trenches, coasts rising through plains and foothills, and only some inland
//! provinces lifted into mountains up to about Y 2,000 (old 1,400), with
//! wide glacial troughs cut through the highest ranges. Rivers and lakes are
//! carved later by the drainage model; this is the uncarved land.
//!
//! Sea floors stop above vanilla's lava line: [`soft_floor`] squeezes anything
//! deeper than Y -40 into the 8 blocks over [`SEA_FLOOR_MIN`] (Y -48). Open
//! ocean (up to 697 deep) keeps its full depth; trenches and the deepest
//! geology lose theirs.
//!
//! Two provinces are part of the land itself, so drainage, regions and far
//! terrain all see them:
//!
//! - **Cloud Highlands** (Java `EpicCloudHighlands`): wet temperate uplands on
//!   mountain provinces, lifted a further 390 to 850 blocks (less hanging-basin
//!   incision of up to 160) over transitions several kilometres wide, so they
//!   stand 340 to 1,210 above the sea. Gated by a 5.4 km province field,
//!   moisture, uplift and distance inland, exactly as Java. [`Geography::cloud_highland`]
//!   is the province strength; inside strong temperate provinces the snowline
//!   rises to old Y 1,210 (`y(1210)`, Java `EpicCloudCanopyEcology` via the contract), so the
//!   canopy highlands stay green.
//! - **Volcanoes** (`super::volcanic`): dormant cones and calderas added on top
//!   of the finished relief.

use super::climate::Climate;
use super::noise::{clamp01, field, field01, ramp, salt, smooth, value};
use super::fmath::Portable;
use super::ocean::Seafloor;
use super::volcanic::Volcanoes;

/// Lowest block of the Overworld.
pub const MIN_Y: i32 = -1024;
/// One past the highest block of the Overworld (the game's own limit: the top
/// block is 2031). The world is 3,056 blocks tall, a multiple of 16.
pub const MAX_Y: i32 = 2032;
/// Still-water surface of the sea.
pub const SEA_LEVEL: i32 = 700;

/// How far the world was raised on Dec 13 (sea level 96 to 700), so that even
/// the deepest sea floor sits above vanilla's lava line (Y -54): Horizon's far
/// terrain fills open space below it with lava. Heights the Java design (and
/// this port before the raise) gave as absolute Y are written `y(N)`/`yf(N)`,
/// "Y N in the old world", so the familiar numbers stay readable.
pub const RAISE: i32 = 604;

/// Old-world absolute height `old`, in the raised world.
pub const fn y(old: i32) -> i32 {
    old + RAISE
}

/// Old-world absolute height `old`, in the raised world.
pub const fn yf(old: f64) -> f64 {
    old + RAISE as f64
}

/// No sea floor, and no void under the sea, opens below this: 6 blocks over
/// vanilla's lava line (Y -54), which the far terrain fills with lava.
pub const SEA_FLOOR_MIN: i32 = -48;
/// Sea floors deeper than this are squeezed into the [`SOFT_FLOOR_SPAN`] blocks
/// under it ([`soft_floor`]). Open ocean (up to 697 deep, floor Y 3) never gets
/// here; trenches and the deepest geology do.
const SOFT_FLOOR_KNEE: f64 = -40.0;
/// How many blocks under [`SOFT_FLOOR_KNEE`] the squeezed floors may use.
const SOFT_FLOOR_SPAN: f64 = (SOFT_FLOOR_KNEE as i32 - SEA_FLOOR_MIN) as f64;

/// A sea floor kept above [`SEA_FLOOR_MIN`]: unchanged down to the knee, then
/// the excess depth compressed exponentially into the last 8 blocks, so deep
/// shapes keep a hint of their relief instead of a flat cut.
pub fn soft_floor(floor: f64) -> f64 {
    if floor >= SOFT_FLOOR_KNEE {
        return floor;
    }
    let excess = SOFT_FLOOR_KNEE - floor;
    SOFT_FLOOR_KNEE - SOFT_FLOOR_SPAN * (1.0 - (-excess / SOFT_FLOOR_SPAN).pexp())
}

/// Continentalness below this is ocean. Chosen so about 60% of the world is sea.
const COAST: f64 = 0.090;

/// Cloud Highland strength from which the snowline starts to rise (Java's
/// cloud biome needs more than 0.37), and the snowline it rises to.
const CLOUD_SNOW_FROM: f64 = 0.30;
const CLOUD_SNOW_FULL: f64 = 0.44;
const CLOUD_SNOWLINE: f64 = yf(1_210.0);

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
    pub const CLOUD_PROVINCE: u64 = 0x434C_4F55_4448_4947; // "CLOUDHIG"
    pub const CLOUD_RIDGE: u64 = 0x434C_4F55_4452_4944; // "CLOUDRID"
    pub const CLOUD_SHELVES: u64 = 0x5348_454C_5645_5331; // "SHELVES1"
    pub const CLOUD_BASIN: u64 = 0x4841_4E47_494E_4731; // "HANGING1"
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
    cloud_province: u64,
    cloud_ridge: u64,
    cloud_shelves: u64,
    cloud_basin: u64,
    /// Moisture gates the Cloud Highlands, temperature their snowline.
    climate: Climate,
    /// The sea floor's own geology (see `ocean`).
    pub seafloor: Seafloor,
    /// The volcanoes (see `volcanic`).
    pub volcanoes: Volcanoes,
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
            cloud_province: salt(seed, CLOUD_PROVINCE),
            cloud_ridge: salt(seed, CLOUD_RIDGE),
            cloud_shelves: salt(seed, CLOUD_SHELVES),
            cloud_basin: salt(seed, CLOUD_BASIN),
            climate: Climate::new(seed),
            seafloor: Seafloor::new(seed),
            volcanoes: Volcanoes::new(seed),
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

        // The sea floor geology works on the unsqueezed floor; only the result
        // is kept off the lava line.
        let floor = SEA_LEVEL as f64 - depth;
        let floor = soft_floor(self.seafloor.reshape(x, z, floor, offshore, continentalness));
        Column { surface_y: floor, ocean: true, continentalness, uplift: 0.0, trench }
    }

    /// Coast to plains to foothills; some provinces become great ranges, some
    /// cloud highlands, and a few carry a volcano.
    fn land(&self, x: f64, z: f64, continentalness: f64, signed: f64) -> Column {
        let (natural, uplift) = self.relief(x, z, signed);
        let surface_y = natural + self.volcanoes.lift(x, z, natural);
        Column { surface_y, ocean: false, continentalness, uplift, trench: 0.0 }
    }

    /// The land's height before any volcano, and its uplift. `signed` is the
    /// continental field past the coast (at least 0).
    fn relief(&self, x: f64, z: f64, signed: f64) -> (f64, f64) {
        let inland = smooth(clamp01(signed * 3.3));
        let relief = field01(self.lowland_relief, x, z, 920.0);
        let mut y = SEA_LEVEL as f64 + 2.0 + 200.0 * inland + 57.0 * inland * relief;

        let uplift = self.uplift(x, z, inland);
        // Ridges are stretched (1.75 km by 2.35 km) so ranges have a grain.
        let ridge = smooth(clamp01(1.0 - value(self.ridge, x / 1_750.0, z / 2_350.0).abs()));
        let shoulder = field01(self.shoulder, x, z, 3_600.0);
        y += 1_190.0 * uplift * uplift * ridge * ridge * shoulder;

        // Wide, meandering glacial troughs through the highest ranges only.
        let glaciated = ramp(y, yf(430.0), yf(850.0)) * ramp(uplift, 0.24, 0.70);
        if glaciated > 1e-4 {
            let meander = 350.0 * field(self.trough_meander, x, z, 7_400.0);
            let axis = (0.68 * z + 0.42 * x + meander) / 1_580.0;
            let lateral = axis.psin().abs();
            let floor = 1.0 - ramp(lateral, 0.32, 0.75);
            y -= 112.0 * glaciated * floor;
        }

        // Cloud Highlands lift real rock before drainage sees it.
        let y = self.cloud_lift(x, z, inland, uplift, y);
        (y.clamp(SEA_LEVEL as f64 + 1.0, MAX_Y as f64 - 24.0), uplift)
    }

    /// 0..1 strength of the mountain-building province, given how far inland.
    fn uplift(&self, x: f64, z: f64, inland: f64) -> f64 {
        let province = field01(self.province, x, z, 9_500.0);
        smooth(clamp01((province - 0.48) * 2.5)) * inland
    }

    /// The land height of a column without its volcano, or `None` at sea. The
    /// volcanoes choose their sites on this, so they never see each other.
    pub(crate) fn uplands(&self, x: f64, z: f64) -> Option<f64> {
        let signed = self.continentalness(x, z) - COAST;
        (signed >= 0.0).then(|| self.relief(x, z, signed).0)
    }

    /// Java `EpicCloudHighlands.influence`: a 5.4 km province field, wet
    /// climate, a mountain province and distance inland, each with a broad ramp.
    /// The cheap gates go first; moisture (the dearest field) is read last.
    fn cloud_influence(&self, x: f64, z: f64, inland: f64, uplift: f64) -> f64 {
        if uplift <= 0.14 || inland <= 0.22 {
            return 0.0;
        }
        let province = field01(self.cloud_province, x, z, 5_400.0);
        if province <= 0.44 {
            return 0.0;
        }
        let wet = self.climate.moisture(x, z);
        ramp(province, 0.44, 0.65) * ramp(wet, 0.49, 0.73) * ramp(uplift, 0.14, 0.39) * ramp(inland, 0.22, 0.52)
    }

    /// Java `EpicCloudHighlands.elevation`: mountain shoulders 390 to 850 above
    /// the midlands with undulating forest shelves, less up to 160 of hanging
    /// basins. Never lowers the land.
    fn cloud_lift(&self, x: f64, z: f64, inland: f64, uplift: f64, y: f64) -> f64 {
        let impact = self.cloud_influence(x, z, inland, uplift);
        if impact < 1e-5 {
            return y;
        }
        let ridge = field01(self.cloud_ridge, x, z, 1_800.0);
        let shelves = field01(self.cloud_shelves, x, z, 1_250.0);
        let bench = ramp(shelves, 0.43, 0.52);
        let lift = impact * (390.0 + 150.0 * ridge + 310.0 * bench);
        let basin = field01(self.cloud_basin, x, z, 2_800.0);
        let incision = impact * 160.0 * smooth(clamp01((0.51 - basin) / 0.35));
        y.max((y + lift - incision).min(MAX_Y as f64 - 56.0))
    }

    /// 0..1 strength of a Cloud Highland province at (x, z): wet temperate
    /// uplands lifted 340 to 1,210 above the sea (Java `EpicCloudHighlands`).
    /// The biome source puts the Cloud Canopy biomes where this is strong
    /// (Java: above 0.37, with temperature 0.22 to 0.84, moisture at least 0.52
    /// and the ground 340 to 1,210 above the sea). 0 at sea.
    pub fn cloud_highland(&self, x: f64, z: f64) -> f64 {
        let signed = self.continentalness(x, z) - COAST;
        if signed < 0.0 {
            return 0.0;
        }
        let inland = smooth(clamp01(signed * 3.3));
        self.cloud_influence(x, z, inland, self.uplift(x, z, inland))
    }

    /// Alpine snowline: about old Y 750 (`y(750)`), drifting slowly by region.
    /// Inside strong, temperate Cloud Highlands it rises to old Y 1,210, so the
    /// canopy stays green.
    pub fn snowline_y(&self, x: f64, z: f64) -> f64 {
        let line = yf(750.0) + 135.0 * field(self.snow_broad, x, z, 11_600.0) + 45.0 * field(self.snow_local, x, z, 2_300.0);
        let cloud = self.cloud_highland(x, z);
        if cloud <= CLOUD_SNOW_FROM {
            return line;
        }
        // Java raises it only under the Cloud Canopy biome (temperature 0.22 to 0.84).
        let temperature = self.climate.temperature(x, z);
        let temperate = ramp(temperature, 0.20, 0.24) * (1.0 - ramp(temperature, 0.82, 0.86));
        let raise = ramp(cloud, CLOUD_SNOW_FROM, CLOUD_SNOW_FULL) * temperate;
        line + (line.max(CLOUD_SNOWLINE) - line) * raise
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
            assert!(c.surface_y >= SEA_FLOOR_MIN as f64 && c.surface_y < MAX_Y as f64 - 23.0);
            if !c.ocean {
                assert!(c.surface_y > SEA_LEVEL as f64);
            }
        }
    }
}
