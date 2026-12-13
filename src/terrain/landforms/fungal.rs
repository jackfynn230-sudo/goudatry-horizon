//! Fungal Chasms: branching open ravines cut into a mossy plateau (Java
//! `EpicFungalChasms`).
//!
//! Sites come from the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, on dry land between Y 130 and 720 with no sea under it, clear of
//! Grand Canyons, Primeval Basins and Stone Spires. Each is an ellipse 1,100 to
//! 1,400 blocks in radius (0.85 of that north to south). A plateau at the
//! centre's height (±14 blocks of swell) is cut by one meandering trunk chasm
//! up to 185 blocks deep along a seeded axis (a floor about 60 blocks across,
//! flaring to about 220 at the rim), and two branches up to 158 deep (floor 41,
//! rim 150) crossing it at about ±40 degrees; every cut shallows out between 64
//! and 89% of the radius along its length. Walls carry
//! 3-block ledges between 30 and 165 blocks down. The region fades into the
//! land over the outer 15% and away from riparian banks.
//!
//! Inside 90% of the radius steep ground (slope above 1.2) is bare banded rock;
//! the rest is moss or mycelium in broad wavy patches. Giant mushrooms, wall
//! grottos and ground cover (Java `mushroom`, `grotto`, `details`) are
//! decoration and come in a later pass.

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::Sample;
use super::thermal::{Family, RegionLayout, Site};
use super::{dry, smooth};

/// `moss` and `mycelium` caps over dirt, then rock; `rock`: banded calcite,
/// deepslate and tuff.
pub const MATERIALS: &[&str] = &["moss", "mycelium", "rock"];
const MOSS: u8 = 0;
const MYCELIUM: u8 = 1;
const ROCK: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub region: Site,
    pub height: f64,
    pub cut: f64,
    pub slope: f64,
}

pub struct FungalChasms {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
}

impl FungalChasms {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host) }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Fungal, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| RegionLayout::radial(&r, x, z) < 0.9)
    }

    /// Depth of one chasm at (u along, w across) its own axis.
    fn depth(r: &Site, u: f64, w: f64, width: f64, max: f64) -> f64 {
        let d = (w - 44.0 * (u / 230.0).psin() - 16.0 * (u / 77.0).psin()).abs();
        let cross = 1.0 - smooth((d - width * 0.48) / (width * 1.25));
        let radius = r.radius as f64;
        max * cross * (1.0 - smooth((u.abs() - radius * 0.64) / (radius * 0.25)))
    }

    /// Ground height and chasm depth at (x, z).
    fn land(r: &Site, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let mut cut = Self::depth(r, u, w, 63.0 + 12.0 * (u / 180.0).psin(), 185.0);
        for angle in [-0.68f64, 0.73] {
            let (c, s) = (angle.pcos(), angle.psin());
            cut = cut.max(Self::depth(r, u * c + w * s, -u * s + w * c, 43.0, 158.0));
        }
        let plateau = r.base as f64 + 14.0 * (u / 310.0).psin() * (w / 370.0).pcos();
        let mut y = plateau - cut + 2.5 * (x as f64 / 29.0).psin() * (z as f64 / 37.0).pcos();
        if cut > 30.0 && cut < 165.0 {
            y += 3.0 * (cut / 8.0).psin();
        }
        (y, cut)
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
        out.ravine = p.cut / 185.0;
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
        if p.slope > 1.2 {
            return Some(ROCK);
        }
        Some(if (x as f64 / 53.0).psin() + (z as f64 / 61.0).pcos() > 0.25 { MOSS } else { MYCELIUM })
    }
}
