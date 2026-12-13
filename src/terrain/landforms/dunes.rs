//! Dune Seas: wind-aligned asymmetric dunes, a broad salt pan and a rare
//! contained palm oasis (Java `EpicDuneSeas`).
//!
//! Provinces are the `Dunes` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, kept where the climate is hot (temperature above 0.5) and not wet
//! (moisture below 0.65) on dry land between Y 130 and 720. Each is an ellipse
//! 1,600-1,900 blocks in radius (0.85 of that north to south) that owns columns
//! inside 90% of it and fades into the land over its outer 15% and away from
//! riparian banks.
//!
//! The dunes rise from the province base (its centre height, clamped to
//! Y 175-460) as ridges every 150-200 blocks along the seeded wind axis: a long
//! gentle windward slope over 74% of the wavelength and a short steep slip face,
//! 21-49 blocks high, rippled by +/-8 and +/-3 block swells. Sinuous sandstone
//! ribs stand up to 12 blocks proud along the wind. A salt pan, an ellipse 29%
//! by 21% of the radius set a fifth of the radius along the wind axis, flattens to 30
//! blocks under the base. 85% of provinces hold an oasis inside the pan: a lobed
//! pool 15-21 by 11-15 blocks with water 3 blocks deep 2 blocks over the pan
//! floor, a grassy rim out to 1.3 times its size, blending back into the pan.
//!
//! The palms, cacti and dead bushes (Java `details`) are decoration and come
//! later.

use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::Sample;
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, key, smooth, wet};

/// `sand`: dune sand; `salt`: the calcite salt pan; `rib`: red sandstone rock
/// ribs; `oasis`: the grassy oasis rim; `bed`: the oasis pool's sand bed.
pub const MATERIALS: &[&str] = &["sand", "salt", "rib", "oasis", "bed"];
const SAND: u8 = 0;
const SALT: u8 = 1;
const RIB: u8 = 2;
const OASIS: u8 = 3;
const BED: u8 = 4;

/// The salt pan of a province.
#[derive(Clone, Copy, Debug)]
pub struct Basin {
    pub x: i32,
    pub z: i32,
    pub rx: i32,
    pub rz: i32,
    pub floor: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Oasis {
    pub x: i32,
    pub z: i32,
    pub rx: i32,
    pub rz: i32,
    /// Highest water block of the pool.
    pub water_y: i32,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub region: Site,
    pub height: f64,
    /// Oasis water surface, when the column is inside the pool.
    pub water_y: Option<i32>,
    pub material: u8,
}

pub struct DuneSeas {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    oases: Memo<(i32, i32), Option<Oasis>>,
}

impl DuneSeas {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host), oases: Memo::new(64) }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Dunes, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| RegionLayout::radial(&r, x, z) < 0.9)
    }

    pub fn basin(r: &Site) -> Basin {
        let radius = r.radius as f64;
        Basin {
            x: r.x + (r.angle.pcos() * radius * 0.2) as i32,
            z: r.z + (r.angle.psin() * radius * 0.2) as i32,
            rx: (radius * 0.29) as i32,
            rz: (radius * 0.21) as i32,
            floor: r.base - 30,
        }
    }

    pub fn oasis(&self, r: &Site) -> Option<Oasis> {
        self.oases.get_or_compute(key(r.x, r.z), || self.oasis_site(r))
    }

    fn oasis_site(&self, r: &Site) -> Option<Oasis> {
        if bound(r.salt >> 35, 100) > 84 {
            return None;
        }
        let b = Self::basin(r);
        let p = Oasis {
            x: b.x - (b.rx as f64 * 0.35) as i32,
            z: b.z + (b.rz as f64 * 0.17) as i32,
            rx: 15 + bound(r.salt >> 14, 7) as i32,
            rz: 11 + bound(r.salt >> 43, 5) as i32,
            water_y: b.floor + 2,
            salt: r.salt,
        };
        // The Java checks read the river-carved sample; the plain geography
        // has no rivers, so only the sea rules an oasis out here.
        for dx in [-32, 0, 32] {
            for dz in [-32, 0, 32] {
                if self.host.column((p.x + dx) as f64, (p.z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        Some(p)
    }

    /// Lobed elliptical distance from an oasis centre: 1 at its water's edge scale.
    fn oasis_q(p: &Oasis, x: i32, z: i32) -> f64 {
        let dx = (x - p.x) as f64 / p.rx as f64;
        let dz = (z - p.z) as f64 / p.rz as f64;
        let a = dz.patan2(dx);
        dx.phypot(dz) / (1.0 + 0.055 * (3.0 * a + (p.salt & 31) as f64).psin() + 0.025 * (7.0 * a).pcos())
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let r = self.region(x, z)?;
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let wavelength = 150.0 + bound(r.salt >> 23, 51) as f64;
        let phase = (u + 26.0 * (w / 230.0).psin() + 11.0 * (w / 83.0).psin()) / wavelength;
        let t = phase - phase.floor();
        // A long windward slope, then a short steep slip face.
        let ridge = if t < 0.74 { smooth(t / 0.74) } else { 1.0 - smooth((t - 0.74) / 0.26) };
        let mut y = r.base as f64
            + ridge * (35.0 + 14.0 * (w / 390.0).psin())
            + 8.0 * (w / 470.0).psin()
            + 3.0 * (u / 41.0 + w / 71.0).psin();
        let mut material = SAND;
        let mut water = None;
        let rock = ((w + 30.0 * (u / 290.0).psin()) / 305.0).psin().abs();
        if rock < 0.045 {
            y += 12.0 * (1.0 - rock / 0.045);
            material = RIB;
        }
        let b = Self::basin(&r);
        let q = ((x - b.x) as f64 / b.rx as f64).phypot((z - b.z) as f64 / b.rz as f64);
        let pan = 1.0 - smooth((q - 0.72) / 0.3);
        y += (b.floor as f64 + 0.6 * ((x + z) as f64 / 110.0).psin() - y) * pan;
        if q < 0.94 {
            material = SALT;
        }
        if let Some(p) = self.oasis(&r) {
            let oq = Self::oasis_q(&p, x, z);
            if oq < 1.7 {
                if oq < 0.72 {
                    y = (p.water_y - 3) as f64;
                    water = Some(p.water_y);
                    material = BED;
                } else {
                    let rim = (p.water_y + 1) as f64;
                    y = rim + (y - rim) * smooth((oq - 1.03) / 0.67);
                    if oq < 1.30 {
                        material = OASIS;
                    }
                }
            }
        }
        Some(Profile { region: r, height: y, water_y: water, material })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let fade = smooth((1.0 - RegionLayout::radial(&p.region, x, z)) / 0.15) * (1.0 - smooth(s.riparian / 0.4));
        let y = s.floor_y + (p.height - s.floor_y) * fade;
        // The oasis only holds water where the province is at full strength.
        let water = match p.water_y {
            Some(w) if fade > 0.999 => w as f64,
            _ => y.floor(),
        };
        wet(&s, y, water, 0.0, false, 0.0, 0.0)
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || !self.owns(x, z) {
            return None;
        }
        self.profile(x, z).map(|p| p.material)
    }
}
