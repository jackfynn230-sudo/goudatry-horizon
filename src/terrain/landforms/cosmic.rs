//! Cosmic regions: four otherworldly provinces, Tempest Crown, Violet Drift,
//! Eclipse Gardens and Aurora Reach (Java `EpicCosmicRegions`).
//!
//! Provinces sit on a 12,288-block grid, one candidate per cell 1,800-10,499
//! blocks into it along both axes, each kind with equal odds. A site is a
//! circle 850-1,200 blocks in radius whose centre is dry land between Y 230 and
//! 650 with no sea on any of its nine rim samples. It keeps clear of every
//! Grand Canyon (radius + 4,200 blocks), Stone Spires and Primeval Basin
//! province, and of the region layout sites, karst province and starfall basin
//! of its own cell (all radii + 100). It owns columns inside 94% of its radius
//! and fades into the land over its outer 23% and away from riparian banks.
//!
//! - Tempest Crown: a dome rising 290 blocks above the centre height at its
//!   middle, topped by sharp crags up to 115 blocks; tempest stone with
//!   charged fulgurite spots.
//! - Violet Drift: a basin sunk 45 blocks with +/-24 block swells; drift stone
//!   with anchor crystal spots.
//! - Eclipse Gardens: a hollow sunk 18 blocks with +/-22 block swells; grass,
//!   with bare calcite inside 18% of the radius and on the boulders.
//! - Aurora Reach: a plateau 35 blocks up, cut into 24-block terraces by a
//!   +/-185 block wave field; aurora opalstone with null prism spots.
//!
//! Every kind adds its theme's relief (rolling hills, shoulders, grain and
//! embedded 6-13 block boulders) faded out within 65-161 blocks of the centre,
//! where the Java landmark stood. Mineral spots are discs 5 blocks across: one
//! candidate per 96-block cell, one cell in eleven.
//!
//! Not ported: the Java `details` (Tempest's 29-block stone ring, fulgurite
//! spires and bolt marks; Drift's four suspended terraces with clay-lined
//! lakes, hanging roots and the spiral causeway up to them; Eclipse's walled,
//! lantern-lit spring and its bark-and-leaf trees and tulips; Aurora's opal
//! arch with a floating null prism lens, and the prism crystals on the spots)
//! is decoration, and the suspended pieces are true 3-D shapes a column
//! height cannot hold. Sky-island and volcanic-region exclusions are dropped.

use std::f64::consts::PI;

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::karst::KarstCenotes;
use super::spires::{self, StoneSpires};
use super::starfall::StarfallBasins;
use super::thermal::RegionLayout;
use super::{basins, bound, canyon, cell, dry, key, smooth};

pub const GRID: i32 = 12_288;
/// In Java code order (120-127), two per kind: `tempest_stone` and its
/// `fulgurite` spots; `drift_stone` and its `anchor_crystal` spots;
/// `eclipse_grass` and its exposed `eclipse_calcite`; `aurora_opal` and its
/// `null_prism` spots.
pub const MATERIALS: &[&str] = &[
    "tempest_stone",
    "fulgurite",
    "drift_stone",
    "anchor_crystal",
    "eclipse_grass",
    "eclipse_calcite",
    "aurora_opal",
    "null_prism",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tempest,
    Drift,
    Eclipse,
    Aurora,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Tempest, Kind::Drift, Kind::Eclipse, Kind::Aurora];

    /// The Java biome path of the kind.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Tempest => "tempest_crown",
            Kind::Drift => "violet_drift",
            Kind::Eclipse => "eclipse_gardens",
            Kind::Aurora => "aurora_reach",
        }
    }

    fn theme(self) -> Theme {
        match self {
            Kind::Tempest => Theme::Tempest,
            Kind::Drift => Theme::Drift,
            Kind::Eclipse => Theme::Eclipse,
            Kind::Aurora => Theme::Aurora,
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

pub struct CosmicRegions {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    spires: StoneSpires,
    karst: KarstCenotes,
    starfall: StarfallBasins,
    sites: Memo<(i32, i32), Option<Region>>,
}

impl CosmicRegions {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            spires: StoneSpires::new(seed, host),
            karst: KarstCenotes::new(seed, host),
            starfall: StarfallBasins::new(seed, host),
            sites: Memo::new(256),
        }
    }

    /// The older provinces cosmic sites keep clear of, shared with the
    /// frontier regions.
    pub fn layout(&self) -> &RegionLayout {
        &self.layout
    }

    pub fn spires(&self) -> &StoneSpires {
        &self.spires
    }

    pub fn karst(&self) -> &KarstCenotes {
        &self.karst
    }

    pub fn starfall(&self) -> &StarfallBasins {
        &self.starfall
    }

    pub fn cell(&self, gx: i32, gz: i32) -> Option<Region> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Region> {
        let h = mix(
            self.seed
                ^ 0x434F_534D_4943_4249
                ^ mix((gx as i64).wrapping_mul(713_927) as u64)
                ^ mix((gz as i64).wrapping_mul(293_701) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 1800 + bound(h, 8700);
        let zz = gz as i64 * GRID as i64 + 1800 + bound(h >> 23, 8700);
        if xx.abs() > 29_970_000 || zz.abs() > 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 850 + bound(h >> 42, 351) as i32;
        // The Java centre check read the river-carved sample; the plain
        // geography has no rivers, so only the sea rules a site out here.
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.water_depth() > 0.0 || centre.surface_y < 230.0 || centre.surface_y > 650.0 {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        let near = |ox: i32, oz: i32, limit: i32| ((ox - x) as f64).phypot((oz - z) as f64) < limit as f64;
        if self.layout.cell(gx, gz).into_iter().flatten().any(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if self.karst.province(gx, gz).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if self.starfall.basin(gx, gz).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if !clear_of_first_generation(&self.spires, x, z, radius) {
            return None;
        }
        let kind = Kind::ALL[bound(h >> 13, 4) as usize];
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
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let base = r.base_y as f64;
        let mut target = match r.kind {
            Kind::Tempest => {
                base + 290.0 * (1.0 - d).max(0.0).ppow(0.65)
                    + 115.0 * ((u / 83.0).psin() * (w / 109.0).pcos()).abs().powi(3)
            }
            Kind::Drift => base - 45.0 + 24.0 * (u / 175.0).psin() * (w / 190.0).pcos(),
            Kind::Eclipse => base - 18.0 + 22.0 * (u / 210.0).psin() * (w / 245.0).pcos(),
            Kind::Aurora => {
                base + 35.0 + ((110.0 * (u / 220.0).psin() + 75.0 * (w / 270.0).pcos()) / 24.0).floor() * 24.0
            }
        };
        target += relief(r.kind.theme(), r.salt, x, z, u, w, dx.phypot(dz) - 65.0);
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
        let first = 2 * r.kind as u8;
        if r.kind == Kind::Eclipse {
            let exposed = r.radial(x, z) < 0.18 || boulder(r.salt, x, z) > 2.5;
            return Some(first + exposed as u8);
        }
        let (gx, gz) = (cell(x, 96), cell(z, 96));
        let h = mix(
            self.seed
                ^ 0x434F_534D_4943_4F52
                ^ mix((gx as i64).wrapping_mul(31_723) as u64)
                ^ mix((gz as i64).wrapping_mul(71_933) as u64),
        );
        let px = gx * 96 + 16 + bound(h, 64) as i32;
        let pz = gz * 96 + 16 + bound(h >> 28, 64) as i32;
        let spot = bound(h, 11) == 0 && ((x - px) as f64).phypot((z - pz) as f64) < 2.5;
        Some(first + spot as u8)
    }
}

/// Whether a site of `radius` at (x, z) keeps clear of every Grand Canyon
/// (radius + 4,200), Stone Spires and Primeval Basin province (radii + 100).
pub(crate) fn clear_of_first_generation(spires: &StoneSpires, x: i32, z: i32, radius: i32) -> bool {
    let near = |ox: i32, oz: i32, limit: i32| ((ox - x) as f64).phypot((oz - z) as f64) < limit as f64;
    let canyons = spires.basins().canyon();
    let reach = radius + 4200;
    for a in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
        for b in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
            if canyons.province(a, b).is_some_and(|p| near(p.x, p.z, reach)) {
                return false;
            }
        }
    }
    let reach = radius + 2400;
    for a in cell(x - reach, spires::GRID)..=cell(x + reach, spires::GRID) {
        for b in cell(z - reach, spires::GRID)..=cell(z + reach, spires::GRID) {
            if spires.province(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
                return false;
            }
        }
    }
    let reach = radius + 2100;
    for a in cell(x - reach, basins::GRID)..=cell(x + reach, basins::GRID) {
        for b in cell(z - reach, basins::GRID)..=cell(z + reach, basins::GRID) {
            if spires.basins().basin(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
                return false;
            }
        }
    }
    true
}

/// Java `EpicMysticalLandforms.Theme`, without Starfall (ported in
/// `starfall.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Tempest,
    Drift,
    Eclipse,
    Aurora,
    Cometveil,
    Resonant,
}

/// Java `EpicMysticalLandforms.relief`: rolling hills, shoulders, grain and
/// boulders relative to the authored surface, faded out within 96 blocks of
/// a landmark (`clearance` <= 0 at it).
pub fn relief(theme: Theme, salt: u64, x: i32, z: i32, u: f64, v: f64, clearance: f64) -> f64 {
    let phase = (salt & 1023) as f64 * (PI / 512.0);
    let hills = (u / 116.0 + phase).psin() * (v / 131.0 - phase).pcos();
    let shoulders = ((u + v) / 65.0 - phase).psin() * ((v - u) / 82.0).pcos();
    let grain = (u / 27.0 + phase).psin() * (v / 33.0).psin();
    let height = match theme {
        Theme::Tempest => 51.0 * hills.abs() + 34.0 * shoulders + 8.0 * grain,
        Theme::Drift => 36.0 * hills + 20.0 * shoulders + 5.0 * grain,
        Theme::Eclipse => 27.0 * hills + 15.0 * shoulders + 4.0 * grain,
        Theme::Aurora => 39.0 * shoulders + 16.0 * hills.abs() + 6.0 * grain,
        Theme::Cometveil => {
            27.0 * (u / 103.0 + 0.8 * (v / 95.0).psin() + phase).psin() + 14.0 * shoulders + 5.0 * grain
        }
        Theme::Resonant => 43.0 * hills + 19.0 * shoulders + 6.0 * grain,
    };
    smooth(clearance / 96.0) * (height + boulder(salt, x, z))
}

/// Java `EpicMysticalLandforms.boulder`: an embedded, irregular rock mass whose
/// envelope stays inside its 48-block cell.
pub fn boulder(salt: u64, x: i32, z: i32) -> f64 {
    let hash = mix(
        salt ^ 0x4D59_5354_4943_524F
            ^ (cell(x, 48) as i64).wrapping_mul(71_933) as u64
            ^ (cell(z, 48) as i64).wrapping_mul(39_317) as u64,
    );
    if hash & 3 == 0 {
        return 0.0;
    }
    let dx = x.rem_euclid(48) as f64 - 14.0 - ((hash >> 3) & 15) as f64;
    let dz = z.rem_euclid(48) as f64 - 14.0 - ((hash >> 11) & 15) as f64;
    if dx.abs() > 12.0 || dz.abs() > 12.0 {
        return 0.0;
    }
    let u = (dx + dz * 0.34) / (7 + ((hash >> 21) & 3)) as f64;
    let v = (dz - dx * 0.28) / (5 + ((hash >> 25) & 3)) as f64;
    let radius = u.abs().max(v.abs()) + 0.18 * u.abs().min(v.abs());
    (6 + ((hash >> 31) & 7)) as f64 * smooth(1.0 - radius)
}
