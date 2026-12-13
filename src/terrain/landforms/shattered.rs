//! Shattered Highlands: broken erosion plateaus with a deep trunk gorge,
//! hanging tributary valleys and stepped benches (Java
//! `EpicShatteredHighlands`).
//!
//! Provinces are the `Shattered` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, on dry land between Y 130 and 720. Each is an ellipse 1,450-1,750
//! blocks in radius (0.85 of that north to south) that owns columns inside 90%
//! of it and fades into the land over its outer 15% and away from riparian
//! banks.
//!
//! The plateau stands 175 blocks over the province base (its centre height,
//! clamped to Y 175-460), tilted along a seeded axis and folded by +/-18 and
//! +/-10 block swells, broken into 20-block benches with 4-block steps. A
//! meandering trunk gorge up to 235 blocks deep runs along the axis through the
//! middle 68% of the province (fading out over the next 22%), 64 blocks wide at
//! the floor and opening over 80 more. Two hanging tributary valleys cross it
//! at about 36 and 39 degrees, up to 78 blocks deep and 36 blocks wide at the
//! floor. Gorge walls are fluted by gullies up to 9 blocks deep. A cut column
//! carries the gorge depth as its ravine strength (0..1).
//!
//! Gentle slopes are grassy soil, moderate slopes in the valleys scree, and
//! everything steeper banded bare rock. The rock bridges, caverns, boulders
//! and plants (Java `details`) are decoration and come later.

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::Sample;
use super::thermal::{Family, RegionLayout, Site};
use super::{dry, smooth};

/// `rock`: banded calcite, andesite, tuff and stone; `soil`: grass over dirt;
/// `scree`: gravel slopes in the valleys.
pub const MATERIALS: &[&str] = &["rock", "soil", "scree"];
const ROCK: u8 = 0;
const SOIL: u8 = 1;
const SCREE: u8 = 2;

/// Deepest cut of the trunk gorge, in blocks.
const GORGE: f64 = 235.0;

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub region: Site,
    pub height: f64,
    /// Depth of the valley cut here.
    pub cut: f64,
    pub slope: f64,
}

pub struct ShatteredHighlands {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
}

impl ShatteredHighlands {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host) }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Shattered, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| RegionLayout::radial(&r, x, z) < 0.9)
    }

    /// The trunk gorge's centre line, across the axis, at `u` along it.
    pub fn bend(u: f64) -> f64 {
        32.0 * (u / 180.0).psin() + 18.0 * (u / 71.0).psin()
    }

    /// Ground height and valley cut at (x, z).
    fn land(r: &Site, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let radius = r.radius as f64;
        let fold = u * 0.035 + w * 0.025 + 18.0 * (u / 350.0).psin() + 10.0 * (w / 240.0).pcos();
        let bench = (fold / 20.0).floor() * 20.0;
        let within = fold - bench;
        let plateau = r.base as f64 + 175.0 + bench + 4.0 * smooth(within / 20.0);
        let mut cut = GORGE
            * (1.0 - smooth(((w - Self::bend(u)).abs() - 32.0) / 80.0))
            * (1.0 - smooth((u.abs() - radius * 0.68) / (radius * 0.22)));
        // Hanging tributaries: shallower valleys crossing the trunk gorge.
        for angle in [-0.63_f64, 0.68] {
            let (ca, sa) = (angle.pcos(), angle.psin());
            let a = u * ca + w * sa;
            let b = -u * sa + w * ca;
            let upper = 78.0
                * (1.0 - smooth(((b - 25.0 * (a / 210.0).psin()).abs() - 18.0) / 52.0))
                * (1.0 - smooth((a.abs() - radius * 0.60) / (radius * 0.25)));
            cut = cut.max(upper);
        }
        let gullies =
            ((u + 17.0 * (w / 80.0).psin()) / 33.0).psin().max(0.0).powi(6) * 9.0 * (cut / 80.0).min(1.0);
        let height = plateau - cut - gullies + 2.0 * (x as f64 / 47.0).psin() * (z as f64 / 39.0).pcos();
        (height, cut)
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let r = self.region(x, z)?;
        let (height, cut) = Self::land(&r, x, z);
        let slope = (Self::land(&r, x + 2, z).0 - height).abs().max((Self::land(&r, x, z + 2).0 - height).abs()) / 2.0;
        Some(Profile { region: r, height, cut, slope })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let fade = smooth((1.0 - RegionLayout::radial(&p.region, x, z)) / 0.15) * (1.0 - smooth(s.riparian / 0.45));
        let y = s.floor_y + (p.height - s.floor_y) * fade;
        let mut out = dry(&s, y);
        out.sediment = s.sediment;
        out.ravine = p.cut / GORGE;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let p = self.profile(x, z)?;
        if RegionLayout::radial(&p.region, x, z) >= 0.9 {
            return None;
        }
        Some(if p.slope < 0.6 {
            SOIL
        } else if p.slope < 1.8 && p.cut > 30.0 {
            SCREE
        } else {
            ROCK
        })
    }
}
