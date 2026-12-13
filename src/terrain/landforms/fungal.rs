//! Fungal Chasms: branching open ravines cut into a mossy plateau (Java
//! `EpicFungalChasms`).
//!
//! Sites come from the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, on dry land between Y 734 and 1,324 (old 130 and 720) with no sea under it, clear of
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
//! the rest is moss or mycelium in broad wavy patches.
//!
//! **Shapes and decoration.** Wall grottos (one candidate per 96-block cell, 60%
//! kept) sit on steep chasm walls (slope above 1, cut 32-150 blocks, inside 78%
//! of the radius) 22 blocks under the wall's top, where the ground 32 blocks
//! away drops more than 12 blocks below them so the pocket opens onto the
//! chasm: each is an ellipsoid of air (`voids`) 33 by 29 blocks across and up to
//! 38 tall, floored with moss, lit by scattered shroomlights and hung with
//! berried cave vines. Giant mushrooms (one candidate per 56-block cell, 82%
//! kept) stand on gentle chasm floors cut over 65 blocks deep inside 84% of the
//! radius: a 5-by-5 stem 23-48 blocks tall under a red or brown domed cap 12-21
//! blocks in radius with a wavy five-lobed edge, shroomlights and vines hanging
//! under it and a verdant froglight at its foot. One deep, gentle chasm-floor
//! column in ten carries a fern or a brown mushroom. All of these are
//! `details` except the grotto air.

use super::super::density::floor_top;
use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, dry, key, smooth, Band};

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

/// A giant mushroom: stem foot `y` (the ground's top block), stem `height`
/// and cap `radius`.
#[derive(Clone, Copy, Debug)]
pub struct Mushroom {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub height: i32,
    pub radius: i32,
    pub red: bool,
    pub salt: u64,
}

/// A wall grotto centred at (x, y, z).
#[derive(Clone, Copy, Debug)]
pub struct Grotto {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub salt: u64,
}

pub struct FungalChasms {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    mushrooms: Memo<(i32, i32), Option<Mushroom>>,
    grottos: Memo<(i32, i32), Option<Grotto>>,
}

impl FungalChasms {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            mushrooms: Memo::new(2048),
            grottos: Memo::new(1024),
        }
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

    /// The top block of this region's ground at (x, z) over the plain
    /// geography (Java `floor(x, z)`).
    fn ground(&self, x: i32, z: i32) -> i32 {
        floor_top(&self.reshape(plain(&self.host, x, z), x, z)) - 1
    }

    /// The giant mushroom of 56-block cell (gx, gz), if any.
    pub fn mushroom(&self, gx: i32, gz: i32) -> Option<Mushroom> {
        self.mushrooms.get_or_compute(key(gx, gz), || {
            let h = mix(self.seed ^ 0x4655_4E47_414C ^ mix(wmul(gx, 3329)) ^ mix(wmul(gz, 7927)));
            let x = gx * 56 + 15 + bound(h, 25) as i32;
            let z = gz * 56 + 15 + bound(h >> 24, 25) as i32;
            let p = self.profile(x, z)?;
            let keep = p.cut > 65.0
                && p.slope < 1.0
                && RegionLayout::radial(&p.region, x, z) < 0.84
                && bound(h >> 42, 100) < 82
                && !self.host.column(x as f64, z as f64).ocean;
            keep.then(|| Mushroom {
                x,
                y: self.ground(x, z),
                z,
                height: 23 + bound(h >> 32, 26) as i32,
                radius: 12 + bound(h >> 49, 10) as i32,
                red: h & 1 == 0,
                salt: h,
            })
        })
    }

    /// The wall grotto of 96-block cell (gx, gz), if any.
    pub fn grotto(&self, gx: i32, gz: i32) -> Option<Grotto> {
        self.grottos.get_or_compute(key(gx, gz), || {
            let h = mix(self.seed ^ 0x4752_4F54_544F ^ mix(wmul(gx, 1297)) ^ mix(wmul(gz, 7879)));
            let x = gx * 96 + 25 + bound(h, 46) as i32;
            let z = gz * 96 + 25 + bound(h >> 23, 46) as i32;
            let p = self.profile(x, z)?;
            if !(p.cut > 32.0
                && p.cut < 150.0
                && p.slope > 1.0
                && RegionLayout::radial(&p.region, x, z) < 0.78
                && bound(h >> 43, 100) < 60)
            {
                return None;
            }
            let y = self.ground(x, z) - 22;
            // Only a pocket that opens onto lower ground is kept.
            let opens = [(32, 0), (-32, 0), (0, 32), (0, -32)].into_iter().any(|(dx, dz)| self.ground(x + dx, z + dz) < y - 12);
            opens.then_some(Grotto { x, y, z, salt: h })
        })
    }

    /// The air span `(lo, hi)` (half-open) of a grotto over column (x, z).
    fn grotto_span(g: &Grotto, x: i32, z: i32) -> Option<(i32, i32)> {
        let q = ((x - g.x) as f64 / 33.0).powi(2) + ((z - g.z) as f64 / 29.0).powi(2);
        if q >= 1.0 {
            return None;
        }
        let span = (19.0 * (1.0 - q).sqrt()) as i32;
        Some((g.y - span, g.y + span))
    }

    /// Every grotto whose pocket may reach column (x, z).
    fn near_grottos(&self, x: i32, z: i32) -> impl Iterator<Item = Grotto> + '_ {
        let (gx0, gx1) = ((x - 34).div_euclid(96), (x + 34).div_euclid(96));
        let (gz0, gz1) = ((z - 34).div_euclid(96), (z + 34).div_euclid(96));
        (gx0..=gx1).flat_map(move |gx| (gz0..=gz1).filter_map(move |gz| self.grotto(gx, gz)))
    }

    /// Every mushroom whose cap may reach column (x, z).
    fn near_mushrooms(&self, x: i32, z: i32) -> impl Iterator<Item = Mushroom> + '_ {
        let (gx0, gx1) = ((x - 24).div_euclid(56), (x + 24).div_euclid(56));
        let (gz0, gz1) = ((z - 24).div_euclid(56), (z + 24).div_euclid(56));
        (gx0..=gx1).flat_map(move |gx| (gz0..=gz1).filter_map(move |gz| self.mushroom(gx, gz)))
    }
}

/// `v * k` as Java's `long` product, for hashing.
#[inline]
pub(crate) fn wmul(v: i32, k: i64) -> u64 {
    (v as i64).wrapping_mul(k) as u64
}

/// Java's per-column hash `mix(seed ^ x * 73856093 ^ z * 19349663)`.
#[inline]
pub(crate) fn column_hash(seed: u64, x: i32, z: i32) -> u64 {
    mix(seed ^ wmul(x, 73_856_093) ^ wmul(z, 19_349_663))
}

/// Java `Math.round` for the small values used here.
#[inline]
pub(crate) fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// The plain geography at (x, z) as a column with no rivers or lakes: the
/// ground a site's own floor is estimated on (Java `floor(x, z)` reshaped its
/// host sample the same way). A sea column stays sea, so a reshape leaves it.
pub(crate) fn plain(host: &Geography, x: i32, z: i32) -> Sample {
    let base = host.column(x as f64, z as f64);
    Sample {
        base,
        floor_y: base.surface_y,
        water_y: None,
        river: 0.0,
        lake: false,
        sediment: 0.0,
        delta: false,
        riparian: 0.0,
        ravine: 0.0,
        falling_from: None,
    }
}

/// Java's half-open `band(out, low, high, id)`: blocks `low..high`, kept only
/// when not empty, as an inclusive [`Band`].
#[inline]
pub(crate) fn run(out: &mut Vec<Band>, low: i32, high: i32, block: &'static str) {
    if high > low {
        out.push(Band { from: low, to: high - 1, block });
    }
}

const MOSS_BLOCK: &str = "minecraft:moss_block";
const SHROOMLIGHT: &str = "minecraft:shroomlight";
const VINES: &str = "minecraft:cave_vines_plant[berries=true]";
const STEM: &str = "minecraft:mushroom_stem";
const RED_CAP: &str = "minecraft:red_mushroom_block";
const BROWN_CAP: &str = "minecraft:brown_mushroom_block";
const FROGLIGHT: &str = "minecraft:verdant_froglight[axis=y]";
const FERN: &str = "minecraft:fern";
const BROWN_MUSHROOM: &str = "minecraft:brown_mushroom";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] =
    &[MOSS_BLOCK, SHROOMLIGHT, VINES, STEM, RED_CAP, BROWN_CAP, FROGLIGHT, FERN, BROWN_MUSHROOM];

impl super::Features for FungalChasms {
    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        if !self.owns(x, z) {
            return;
        }
        for g in self.near_grottos(x, z) {
            if let Some((lo, hi)) = Self::grotto_span(&g, x, z) {
                if hi > lo {
                    out.push((lo, hi - 1));
                }
            }
        }
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if !self.owns(x, z) {
            return;
        }
        for g in self.near_grottos(x, z) {
            let Some((lo, hi)) = Self::grotto_span(&g, x, z) else { continue };
            let gx = (x as i64).wrapping_add(g.salt as i64);
            if floor >= lo - 1 {
                run(out, lo - 1, lo, MOSS_BLOCK);
                if gx.rem_euclid(11) == 0 && z.rem_euclid(9) == 0 {
                    run(out, lo, lo + 1, SHROOMLIGHT);
                }
            }
            if floor >= hi && gx.rem_euclid(7) == 0 && z.rem_euclid(6) == 0 {
                run(out, (lo + 3).max(hi - 7), hi, VINES);
            }
        }
        for m in self.near_mushrooms(x, z) {
            let (dx, dz) = (x - m.x, z - m.z);
            let (fx, fz) = (dx as f64, dz as f64);
            let angle = fz.patan2(fx);
            let edge = m.radius as f64 * (1.0 + 0.08 * (5.0 * angle + (m.salt & 31) as f64).psin());
            let q = (fx * fx + fz * fz).sqrt() / edge;
            if q >= 1.0 {
                continue;
            }
            let crown = m.y + m.height;
            let top = crown + (5.0 * (1.0 - q * q).sqrt()) as i32;
            let bottom = crown - 3 + (2.0 * (1.0 - q)) as i32;
            if dx.abs() <= 2 && dz.abs() <= 2 {
                run(out, floor + 1, crown + 1, STEM);
            }
            run(out, bottom, top + 1, if m.red { RED_CAP } else { BROWN_CAP });
            let mx = (x as i64).wrapping_add(m.salt as i64);
            if q < 0.85 && mx.rem_euclid(7) == 0 && z.rem_euclid(7) == 0 {
                run(out, bottom - 1, bottom, SHROOMLIGHT);
                let length = 5 + bound(mix(m.salt ^ wmul(x, 3329) ^ wmul(z, 7927)), 10) as i32;
                run(out, (floor + 2).max(bottom - 1 - length), bottom - 1, VINES);
            }
            if dx == 6 && dz == 0 {
                run(out, floor + 1, floor + 2, FROGLIGHT);
            }
        }
        let h = column_hash(self.seed, x, z);
        if let Some(p) = self.profile(x, z) {
            if p.cut > 60.0 && p.slope < 0.8 && bound(h, 100) < 10 {
                run(out, floor + 1, floor + 2, if h & 1 == 0 { FERN } else { BROWN_MUSHROOM });
            }
        }
    }
}
