//! Frontier regions: two wide wilderness provinces, Cometveil Tundra and
//! Resonant Wilds (Java `EpicFrontierRegions`).
//!
//! Provinces sit on a 16,384-block grid, one candidate per cell 1,600-14,599
//! blocks into it along both axes, each kind with equal odds. A site is a
//! circle 1,100-1,450 blocks in radius whose centre is dry land between Y 220
//! and 660 with no sea on any of its nine rim samples. It keeps clear of every
//! region layout site, karst province, starfall basin and cosmic region in
//! reach (radii + 100), every Grand Canyon (radius + 4,200 blocks) and every
//! Stone Spires and Primeval Basin province (radii + 100). It owns columns
//! inside 94% of its radius and fades into the land over its outer 23% and
//! away from riparian banks.
//!
//! - Cometveil Tundra: a frozen upland 90 blocks above the centre height with
//!   +/-38 block swells, split by a trough up to 70 blocks deep and 160 wide
//!   that snakes +/-80 blocks across the province axis; comet froststone with
//!   rime crystal spots.
//! - Resonant Wilds: a lowland 25 blocks down with +/-24 block swells; moss
//!   with resonant crystal spots.
//!
//! Each adds its theme's relief (hills or meandering ridges, shoulders, grain
//! and 6-13 block boulders) faded out within 85-181 blocks of the centre, and
//! the centre levels to a plaza (20 blocks up on Cometveil, 25 down on
//! Resonant) flat within 45 blocks and blended out by 110. Crystal spots are
//! discs 5 blocks across: one candidate per 96-block cell, one cell in nine.
//!
//! Not ported: the Java `details` (`FrontierShapes`): Cometveil's two crossing
//! blue-ice arches 80 blocks long with an open floor beneath, the broken
//! froststone ring and comet tail floating 72 blocks above them, the blue-ice
//! frost ribs and snow; Resonant's 43-block chiming-bark circle with nine
//! crystal-tipped pillars, the chiming trees with amethyst crystal fans, and
//! the crystal clusters on the spots. They are decoration, and the arches and
//! floating ring are true 3-D shapes a column height cannot hold. Sky-island
//! and volcanic-region exclusions are dropped.

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::cosmic::{clear_of_first_generation, relief, CosmicRegions, Theme};
use super::thermal::RegionLayout;
use super::{bound, cell, dry, key, smooth};

pub const GRID: i32 = 16_384;
/// In Java code order (128-131): `comet_froststone` and its `rime_crystal`
/// spots; `resonant_moss` and its `resonant_crystal` spots.
pub const MATERIALS: &[&str] = &["comet_froststone", "rime_crystal", "resonant_moss", "resonant_crystal"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cometveil,
    Resonant,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Cometveil, Kind::Resonant];

    /// The Java biome path of the kind.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Cometveil => "cometveil_tundra",
            Kind::Resonant => "resonant_wilds",
        }
    }

    /// Height of the levelled centre above the site's centre height.
    fn plaza(self) -> f64 {
        match self {
            Kind::Cometveil => 20.0,
            Kind::Resonant => -25.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub kind: Kind,
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base_y: i32,
    pub salt: u64,
    pub angle: f64,
}

impl Region {
    /// Distance from the centre: 1 at the edge.
    pub fn radial(&self, x: i32, z: i32) -> f64 {
        ((x - self.x) as f64).phypot((z - self.z) as f64) / self.radius as f64
    }
}

pub struct FrontierRegions {
    seed: u64,
    host: Geography,
    cosmic: CosmicRegions,
    sites: Memo<(i32, i32), Option<Region>>,
}

impl FrontierRegions {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, cosmic: CosmicRegions::new(seed, host), sites: Memo::new(256) }
    }

    pub fn cell(&self, gx: i32, gz: i32) -> Option<Region> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Region> {
        let h = mix(
            self.seed
                ^ 0x4652_4F4E_5449_4552
                ^ mix((gx as i64).wrapping_mul(719_377) as u64)
                ^ mix((gz as i64).wrapping_mul(291_731) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 1600 + bound(h, 13_000);
        let zz = gz as i64 * GRID as i64 + 1600 + bound(h >> 24, 13_000);
        if xx.abs() > 29_965_000 || zz.abs() > 29_965_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 1100 + bound(h >> 41, 351) as i32;
        // The Java centre check read the river-carved sample (and refused
        // riparian banks); the plain geography has no rivers, so only the sea
        // rules a site out here.
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.water_depth() > 0.0 || centre.surface_y < 220.0 || centre.surface_y > 660.0 {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        // Whether a site of radius `other` at (ox, oz) comes within 100 blocks.
        let near = |ox: i32, oz: i32, other: i32| {
            ((ox - x) as f64).phypot((oz - z) as f64) < (radius + other + 100) as f64
        };
        // The older 12,288-block grids differ from this one: check every
        // overlapping cell, neighbours included.
        let reach = radius + 2400;
        for a in cell(x - reach, RegionLayout::GRID)..=cell(x + reach, RegionLayout::GRID) {
            for b in cell(z - reach, RegionLayout::GRID)..=cell(z + reach, RegionLayout::GRID) {
                let clash = self.cosmic.layout().cell(a, b).into_iter().flatten().any(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.karst().province(a, b).is_some_and(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.starfall().basin(a, b).is_some_and(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.cell(a, b).is_some_and(|p| near(p.x, p.z, p.radius));
                if clash {
                    return None;
                }
            }
        }
        if !clear_of_first_generation(self.cosmic.spires(), x, z, radius) {
            return None;
        }
        let kind = Kind::ALL[bound(h >> 13, 2) as usize];
        let angle = bound(h >> 19, 6283) as f64 / 1000.0;
        Some(Region { kind, x, z, radius, base_y: centre.surface_y as i32, salt: h, angle })
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Region> {
        self.cell(cell(x, GRID), cell(z, GRID))
    }

    /// The region owning (x, z): inside 94% of its radius.
    pub fn at(&self, x: i32, z: i32) -> Option<Region> {
        self.region(x, z).filter(|r| r.radial(x, z) < 0.94)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some()
    }

    /// The cosmic regions these sites keep clear of.
    pub fn cosmic(&self) -> &CosmicRegions {
        &self.cosmic
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(r) = self.region(x, z) else { return s };
        let d = r.radial(x, z);
        if d >= 1.0 {
            return s;
        }
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, v) = (dx * co + dz * si, -dx * si + dz * co);
        let base = r.base_y as f64;
        let (mut target, theme) = match r.kind {
            Kind::Cometveil => {
                let trough = 1.0 - smooth((u - 80.0 * (v / 190.0).psin()).abs() / 80.0);
                (base + 90.0 + 38.0 * (u / 165.0).psin() * (v / 225.0).pcos() - 70.0 * trough, Theme::Cometveil)
            }
            Kind::Resonant => (base - 25.0 + 24.0 * (u / 190.0).psin() * (v / 230.0).pcos(), Theme::Resonant),
        };
        let distance = dx.phypot(dz);
        target += relief(theme, r.salt, x, z, u, v, distance - 85.0);
        let plaza = 1.0 - smooth((distance - 45.0) / 65.0);
        target += (base + r.kind.plaza() - target) * plaza;
        let blend = smooth((1.0 - d) / 0.23) * (1.0 - smooth(s.riparian / 0.55));
        let y = s.floor_y + (target - s.floor_y) * blend;
        // Dry ground that keeps the river bookkeeping of the column under it.
        let mut out = dry(&s, y);
        out.river = s.river;
        out.sediment = s.sediment;
        out.delta = s.delta;
        out.riparian = s.riparian;
        out.ravine = s.ravine;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let r = self.at(x, z)?;
        let (gx, gz) = (cell(x, 96), cell(z, 96));
        let h = mix(
            self.seed
                ^ 0x4652_4F4E_544F_5245
                ^ mix((gx as i64).wrapping_mul(37_319) as u64)
                ^ mix((gz as i64).wrapping_mul(91_271) as u64),
        );
        let px = gx * 96 + 16 + bound(h, 64) as i32;
        let pz = gz * 96 + 16 + bound(h >> 28, 64) as i32;
        let spot = bound(h, 9) == 0 && ((x - px) as f64).phypot((z - pz) as f64) < 2.5;
        Some(2 * r.kind as u8 + spot as u8)
    }
}
