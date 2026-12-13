//! Dune Seas: wind-aligned asymmetric dunes, a broad salt pan and a rare
//! contained palm oasis (Java `EpicDuneSeas`).
//!
//! Provinces are the `Dunes` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, kept where the climate is hot (temperature above 0.5) and not wet
//! (moisture below 0.65) on dry land between Y 734 and 1,324 (old 130 and 720). Each is an ellipse
//! 1,600-1,900 blocks in radius (0.85 of that north to south) that owns columns
//! inside 90% of it and fades into the land over its outer 15% and away from
//! riparian banks.
//!
//! The dunes rise from the province base (its centre height, clamped to
//! Y 779-1,064, old 175-460) as ridges every 150-200 blocks along the seeded wind axis: a long
//! gentle windward slope over 74% of the wavelength and a short steep slip face,
//! 21-49 blocks high, rippled by +/-8 and +/-3 block swells. Sinuous sandstone
//! ribs stand up to 12 blocks proud along the wind. A salt pan, an ellipse 29%
//! by 21% of the radius set a fifth of the radius along the wind axis, flattens to 30
//! blocks under the base. 85% of provinces hold an oasis inside the pan: a lobed
//! pool 15-21 by 11-15 blocks with water 3 blocks deep 2 blocks over the pan
//! floor, a grassy rim out to 1.3 times its size, blending back into the pan.
//!
//! **Decoration** (`details`; nothing here needs `solids` or `voids`). An
//! oasis grows three leaning palms just outside its water's edge (93% of its
//! size, at seeded angles 2.3 radians apart), 11, 13 and 15 blocks tall: a
//! jungle-log trunk leaning 4 blocks outward over its height, under a crown of
//! seven drooping jungle-leaf fronds 9 blocks long. Every 32-block cell of open
//! dune sand has one seeded cactus spot, which grows a cactus 2-4 blocks tall
//! unless its foot sits lower than a neighbour; one other sand column in 73
//! holds a dead bush. The oasis water itself is part of the column (`reshape`),
//! not decoration.

use super::super::density::floor_top;
use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::fungal::{column_hash, plain, round, run, wmul};
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, key, smooth, wet, Band};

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

/// An oasis palm rooted on the ground's top block `y`, leaning along `angle`.
#[derive(Clone, Copy, Debug)]
pub struct Palm {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub height: i32,
    pub angle: f64,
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
    palms: Memo<(i32, i32), [Option<Palm>; 3]>,
}

impl DuneSeas {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host), oases: Memo::new(64), palms: Memo::new(64) }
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

    /// The top block of this region's ground at (x, z) over the plain
    /// geography (Java `floor(x, z)`).
    fn ground(&self, x: i32, z: i32) -> i32 {
        floor_top(&self.reshape(plain(&self.host, x, z), x, z)) - 1
    }

    /// The three palms around a province's oasis (none without one).
    pub fn palms(&self, r: &Site) -> [Option<Palm>; 3] {
        self.palms.get_or_compute(key(r.x, r.z), || {
            let mut out = [None; 3];
            let Some(p) = self.oasis(r) else { return out };
            for (i, slot) in out.iter_mut().enumerate() {
                let a = (p.salt & 65_535) as f64 / 10_430.0 + i as f64 * 2.3;
                let x = p.x + round(a.pcos() * p.rx as f64 * 0.93);
                let z = p.z + round(a.psin() * p.rz as f64 * 0.93);
                // Never in the pool itself (the Java skipped wet columns).
                if Self::oasis_q(&p, x, z) < 0.72 || self.host.column(x as f64, z as f64).ocean {
                    continue;
                }
                *slot = Some(Palm { x, z, y: self.ground(x, z), height: 11 + i as i32 * 2, angle: a });
            }
            out
        })
    }

    /// One palm's trunk and fronds in column (x, z).
    fn palm(p: &Palm, x: i32, z: i32, out: &mut Vec<Band>) {
        let (co, si) = (p.angle.pcos(), p.angle.psin());
        let lean = |h: i32| {
            let f = 4.0 * h as f64 / p.height as f64;
            (p.x + round(co * f), p.z + round(si * f))
        };
        for h in 1..=p.height {
            let (cx, cz) = lean(h);
            let (px, pz) = lean(h - 1);
            if (x == cx && z == cz) || (x == px && z == pz) || (x == cx && z == pz) {
                run(out, p.y + h, p.y + h + 1, PALM_LOG);
            }
        }
        let (top_x, top_z) = (p.x + round(co * 4.0), p.z + round(si * 4.0));
        let top_y = p.y + p.height;
        for arm in 0..7 {
            let a = p.angle + arm as f64 * std::f64::consts::PI * 2.0 / 7.0;
            let (ca, sa) = (a.pcos(), a.psin());
            for d in 0..=9 {
                let cx = top_x + round(ca * d as f64);
                let cz = top_z + round(sa * d as f64);
                if (x - cx).abs() + (z - cz).abs() > 1 {
                    continue;
                }
                let y = top_y + 2 - (d * d) / 19;
                run(out, y, y + 2, PALM_LEAVES);
            }
        }
    }
}

const PALM_LOG: &str = "minecraft:jungle_log[axis=y]";
const PALM_LEAVES: &str = "minecraft:jungle_leaves[persistent=true]";
const CACTUS: &str = "minecraft:cactus";
const DEAD_BUSH: &str = "minecraft:dead_bush";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[PALM_LOG, PALM_LEAVES, CACTUS, DEAD_BUSH];

impl super::Features for DuneSeas {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.region(x, z) else { return };
        if RegionLayout::radial(&r, x, z) >= 0.9 {
            return;
        }
        if let Some(o) = self.oasis(&r) {
            if (x - o.x).abs() < 45 && (z - o.z).abs() < 45 {
                for p in self.palms(&r).into_iter().flatten() {
                    Self::palm(&p, x, z, out);
                }
            }
        }
        let Some(p) = self.profile(x, z) else { return };
        if p.material != SAND {
            return;
        }
        let cactus = mix(self.seed ^ mix(wmul(x.div_euclid(32), 3329)) ^ mix(wmul(z.div_euclid(32), 7927)));
        let root = x.rem_euclid(32) == 8 + bound(cactus >> 12, 16) as i32
            && z.rem_euclid(32) == 8 + bound(cactus >> 34, 16) as i32
            && {
                // A cactus never stands in a hollow: compare like with like on
                // the plain-geography ground.
                let here = self.ground(x, z);
                [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().all(|(dx, dz)| self.ground(x + dx, z + dz) <= here)
            };
        if root {
            let height = 2 + bound(cactus >> 19, 3) as i32;
            run(out, floor + 1, floor + height + 1, CACTUS);
        } else if bound(column_hash(self.seed, x, z), 73) == 0 {
            run(out, floor + 1, floor + 2, DEAD_BUSH);
        }
    }
}
