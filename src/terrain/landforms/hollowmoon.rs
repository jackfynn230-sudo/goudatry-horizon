//! Hollowmoon Highlands: a high crescent rim around a sheltered inner bowl,
//! breached twice by a marked track, with a small tarn (Java `EpicHollowmoon`).
//!
//! Bowls sit on a 4,608-block grid, two cells in five, with up to six site
//! attempts per cell, each 400 blocks or more inside the cell's edges. A site
//! needs dry land with its centre between Y 844 and 1,334 (old 240 and 730), no sea under the bowl
//! (sampled every 94 x 97 blocks inside the ellipse) or under its track, and
//! no Thunderroot or earlier region (Moonwake back to the Grand Canyon) on the
//! bowl samples. Each bowl is an ellipse 634 by 454 blocks along a seeded
//! cardinal axis, cut away wherever a Thunderroot biome lies. It reshapes
//! columns inside the ellipse, fades into the land over its outer 22% and away
//! from riparian banks, and owns the surface inside 94% of it.
//!
//! The bowl floor sits 5 blocks above the centre's ground, rising 7 blocks to
//! the edge with a 3-block ripple. Between 40% and about 89% of the radius a
//! crescent rim rises 26 to 52 blocks (its height swings twice around the bowl
//! with a seeded phase), peaking near 61% to 70%. A track wanders up to 11
//! blocks off the long axis, rising one block in fourteen from the centre
//! outward (with a 2-block swell); the ground within 5 blocks of it is set to
//! that height, blended over 16 more, so it breaches the rim at both ends. A
//! tarn at (29, -63) in the bowl's frame, an ellipse with radii about 17 by
//! 12.5 blocks,
//! holds water 2 blocks above the centre's ground over a floor 1 to 4 blocks
//! deep, behind a lip up to 2 blocks above the water that fades out by 22.
//!
//! Surfaces: a tuff track within 3 blocks of the track's centre and along a
//! rim-trail ring at 64% to 67% of the radius, then grass, calcite chalk or
//! smooth sandstone limestone in broad patches, and clay under the tarn.
//!
//! Decoration (`details`, inside 86% of the radius, off the track and its
//! 7-block margin and off the rim trail): two arches span the lower bowl,
//! centred at (-73, 53) and (106, -57), 37 blocks long (|du| <= 18) and 9 wide
//! (|dv| <= 4). The crown peaks at the centre's ground + 32 - du²/26 - dv/2;
//! the legs (|du| >= 14) stand solid from the ground, and between them only the
//! top 5 blocks of the crown hang over open air. They are smooth sandstone where
//! (u + v) mod 4 = 0, calcite elsewhere, so they stay `details`, not `solids`.
//! Calcite boulders (one chance in three per 33-block cell, up to 7 blocks tall
//! and about 8 across) have amethyst cores in one cell in seven, and short grass
//! scatters one column in thirteen over the strongest grass patches. Java
//! skipped wet columns; `details` has no water flag, so columns lying more than
//! 2.5 blocks under the bowl's own shape where it is at full strength (the tarn,
//! a river channel or its lowered banks) get nothing.
//!
//! The low-gravity drift inside 43% of the bowl (`gravity_basin`, Java
//! `CosmicBiomeEnvironmentService` DRIFT) is a runtime feature, not terrain.

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::thunderroot::Thunderroot;
use super::{bound, cell, dry, key, smooth, wet, Band};

pub const GRID: i32 = 4608;
const LONG_RADIUS: i32 = 317;
const SHORT_RADIUS: i32 = 227;

/// `limestone`: smooth sandstone; `chalk`: calcite; `path`: tuff;
/// `grass`: grass block; `clay`: clay under water.
pub const MATERIALS: &[&str] = &["limestone", "chalk", "path", "grass", "clay"];
const LIMESTONE: u8 = 0;
const CHALK: u8 = 1;
const PATH: u8 = 2;
const GRASS: u8 = 3;
const CLAY: u8 = 4;

#[derive(Clone, Copy, Debug)]
pub struct Bowl {
    pub x: i32,
    pub z: i32,
    pub elevation: i32,
    /// 0: +x, 1: +z, 2: -x, 3: -z.
    pub direction: i32,
    pub salt: u64,
}

impl Bowl {
    fn dx(&self) -> i32 {
        match self.direction {
            0 => 1,
            2 => -1,
            _ => 0,
        }
    }

    fn dz(&self) -> i32 {
        match self.direction {
            1 => 1,
            3 => -1,
            _ => 0,
        }
    }

    /// Distance along the long axis.
    pub fn u(&self, px: i32, pz: i32) -> i32 {
        (px - self.x) * self.dx() + (pz - self.z) * self.dz()
    }

    /// Distance across the long axis.
    pub fn v(&self, px: i32, pz: i32) -> i32 {
        (pz - self.z) * self.dx() - (px - self.x) * self.dz()
    }

    pub fn x_at(&self, u: i32, v: i32) -> i32 {
        self.x + self.dx() * u - self.dz() * v
    }

    pub fn z_at(&self, u: i32, v: i32) -> i32 {
        self.z + self.dz() * u + self.dx() * v
    }

    /// The track's offset across the axis at `u` (Java `Math.round`).
    pub fn path(&self, u: i32) -> i32 {
        let u = u as f64;
        (7.0 * (u / 38.0).psin() + 4.0 * (u / 22.0).psin() + 0.5).floor() as i32
    }
}

fn radius(u: i32, v: i32) -> f64 {
    (u as f64 / LONG_RADIUS as f64).phypot(v as f64 / SHORT_RADIUS as f64)
}

fn rim_trail(u: i32, v: i32) -> bool {
    (radius(u, v) - 0.657).abs() < 0.014
}

/// The bowl's ground at (u, v) before the fade and the tarn: floor, crescent
/// rim and the track that breaches it.
fn target(b: &Bowl, u: i32, v: i32) -> f64 {
    let (fu, fv) = (u as f64, v as f64);
    let r = radius(u, v);
    let angle = fv.patan2(fu);
    let arcuate = 39.0 + 13.0 * (angle * 2.0 + (b.salt & 7) as f64).psin();
    let rise = smooth((r - 0.40) / 0.21) * (1.0 - smooth((r - 0.70) / 0.19));
    let target = b.elevation as f64 + 5.0 + r * 7.0 + rise * arcuate + 3.0 * (fu / 32.0 + fv / 37.0).psin();
    // The rim's spillways and a marked central track give clear routes
    // across the otherwise high walls, with gradual height changes.
    let walk = (v - b.path(u)).abs() as f64;
    let path_height = b.elevation as f64 + 5.0 + fu.abs() / 14.0 + 2.0 * (fu / 57.0).psin();
    target + (path_height - target) * (1.0 - smooth((walk - 5.0) / 16.0))
}

/// The bowl's fade into the land over the outer 22% of its radius.
fn edge_fade(r: f64) -> f64 {
    smooth((1.0 - r) / 0.22)
}

/// Java's `EpicCavePlan.hash(salt ^ a*ka ^ b*kb)`, with its sign-extended long
/// products.
fn hash(salt: u64, a: i32, ka: i64, b: i32, kb: i64) -> u64 {
    mix(salt ^ (a as i64).wrapping_mul(ka) as u64 ^ (b as i64).wrapping_mul(kb) as u64)
}

pub struct Hollowmoon {
    seed: u64,
    host: Geography,
    thunderroot: Thunderroot,
    sites: Memo<(i32, i32), Option<Bowl>>,
}

impl Hollowmoon {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, thunderroot: Thunderroot::new(seed, host), sites: Memo::new(256) }
    }

    pub fn bowl(&self, gx: i32, gz: i32) -> Option<Bowl> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Bowl> {
        let roll = mix(
            self.seed
                ^ (gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ 0x484F_4C4C_4F57_4D4F, // "HOLLOWMO"
        );
        if bound(roll, 5) > 1 {
            return None;
        }
        for i in 0..6u64 {
            let site = mix(roll.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let lx = gx as i64 * GRID as i64 + 400 + bound(site, (GRID - 800) as u64);
            let lz = gz as i64 * GRID as i64 + 400 + bound(site >> 17, (GRID - 800) as u64);
            if lx.abs() > 29_990_000 || lz.abs() > 29_990_000 {
                continue;
            }
            let (x, z) = (lx as i32, lz as i32);
            let centre = self.host.column(x as f64, z as f64);
            if centre.ocean || centre.surface_y < yf(240.0) || centre.surface_y > yf(730.0) {
                continue;
            }
            let bowl = Bowl {
                x,
                z,
                elevation: centre.surface_y.floor() as i32,
                direction: ((site >> 43) & 3) as i32,
                salt: site,
            };
            if self.admitted(&bowl) {
                return Some(bowl);
            }
        }
        None
    }

    // The Java checks read the river-carved sample (no water, riparian <= 0.22
    // over the bowl, <= 0.025 under the track); the plain geography has no
    // rivers, so only the sea, Thunderroot and earlier regions rule a site out
    // here.
    fn admitted(&self, b: &Bowl) -> bool {
        let mut u = -282;
        while u <= 282 {
            let mut v = -194;
            while v <= 194 {
                if radius(u, v) <= 1.0 {
                    let (x, z) = (b.x_at(u, v), b.z_at(u, v));
                    let col = self.host.column(x as f64, z as f64);
                    if col.ocean || self.thunderroot.biome_at(x, z) || self.thunderroot.earlier().claims(col, x, z) {
                        return false;
                    }
                }
                v += 97;
            }
            u += 94;
        }
        let mut u = -245;
        while u <= 245 {
            for side in [-6, 0, 6] {
                let v = b.path(u) + side;
                if self.host.column(b.x_at(u, v) as f64, b.z_at(u, v) as f64).ocean {
                    return false;
                }
            }
            u += 14;
        }
        true
    }

    /// The bowl whose ellipse, scaled by `max`, holds (x, z), unless a
    /// Thunderroot biome covers it.
    pub fn at(&self, x: i32, z: i32, max: f64) -> Option<Bowl> {
        let b = self.bowl(cell(x, GRID), cell(z, GRID))?;
        if radius(b.u(x, z), b.v(x, z)) >= max || self.thunderroot.biome_at(x, z) {
            return None;
        }
        Some(b)
    }

    /// Whether the Hollowmoon biome covers (x, z).
    pub fn biome_at(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.94).is_some()
    }

    /// The low-gravity inner bowl, inside 43% of the radius.
    pub fn gravity_basin(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.43).is_some()
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(b) = self.at(x, z, 1.0) else { return s };
        let (u, v) = (b.u(x, z), b.v(x, z));
        let (fu, fv) = (u as f64, v as f64);
        let r = radius(u, v);
        let target = target(&b, u, v);
        let fade = edge_fade(r) * (1.0 - smooth(s.riparian / 0.46));
        let mut floor = s.floor_y + (target - s.floor_y) * fade;
        let mut water = floor;
        let tarn = ((fu - 29.0) * 0.84).phypot((fv + 63.0) * 1.12);
        if tarn < 22.0 && fade > 0.94 {
            let level = b.elevation as f64 + 2.0;
            if tarn <= 14.0 {
                water = level;
                floor = level - 1.0 - 3.0 * smooth((14.0 - tarn) / 14.0);
            } else {
                floor = floor.max(level + 2.0 * (1.0 - smooth((tarn - 17.0) / 5.0)));
                water = floor;
            }
        }
        let mut out = if water > floor {
            // Java's top water block was `water`; Rust water fills y < water_y.
            wet(&s, floor, water + 1.0, 0.0, true, s.sediment, s.riparian)
        } else {
            // Dry ground that keeps the river bookkeeping of the column under it.
            let mut out = dry(&s, floor);
            out.river = s.river;
            out.sediment = s.sediment;
            out.riparian = s.riparian;
            out
        };
        out.delta = s.delta;
        out.ravine = s.ravine;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        let b = self.at(x, z, 0.94)?;
        if s.ocean() {
            return None;
        }
        if s.water_depth() > 0.0 {
            return Some(CLAY);
        }
        let (u, v) = (b.u(x, z), b.v(x, z));
        if (v - b.path(u)).abs() <= 3 || rim_trail(u, v) {
            return Some(PATH);
        }
        let (fu, fv) = (u as f64, v as f64);
        let patch = (fu / 28.0 + (fv / 16.0).psin()).psin() + 0.6 * (fv / 24.0).pcos();
        Some(if patch > 1.20 {
            GRASS
        } else if patch > 0.08 {
            CHALK
        } else {
            LIMESTONE
        })
    }
}

/// The two arch spans, one in each half of the bowl: centre (u, v).
const ARCHES: [(i32, i32); 2] = [(-73, 53), (106, -57)];

const SANDSTONE: &str = "minecraft:smooth_sandstone";
const CALCITE: &str = "minecraft:calcite";
const AMETHYST: &str = "minecraft:amethyst_block";
const SHORT_GRASS: &str = "minecraft:short_grass";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[SANDSTONE, CALCITE, AMETHYST, SHORT_GRASS];

impl super::Features for Hollowmoon {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(b) = self.at(x, z, 0.86) else { return };
        let (u, v) = (b.u(x, z), b.v(x, z));
        // Java skips wet columns; `details` has no water flag, so treat ground
        // well under the bowl's own shape where it is at full strength (the tarn,
        // a river channel or its banks) as wet.
        if edge_fade(radius(u, v)) > 0.99 && (floor as f64) < target(&b, u, v) - 2.5 {
            return;
        }
        if (v - b.path(u)).abs() <= 7 || rim_trail(u, v) {
            return;
        }

        // Two arches rise across the lower bowl: solid legs at the ends, a
        // 5-block crown over open air between them.
        let (arch_u, arch_v) = if u < 0 { ARCHES[0] } else { ARCHES[1] };
        let (du, dv) = (u - arch_u, (v - arch_v).abs());
        if du.abs() <= 18 && dv <= 4 {
            let peak = b.elevation + 32 - du * du / 26 - dv / 2;
            let lower = if du.abs() >= 14 { floor + 1 } else { peak - 4 };
            if peak > floor && lower > floor {
                let block = if (u + v).rem_euclid(4) == 0 { SANDSTONE } else { CALCITE };
                out.push(Band { from: lower, to: peak, block });
                return;
            }
        }

        // Calcite boulders, one chance per 33-block cell, some with amethyst cores.
        let (gu, gv) = (u.div_euclid(33), v.div_euclid(33));
        let boulder = hash(b.salt, gu, 71933, gv, 39317);
        let ox = u - gu * 33 - 9 - bound(boulder, 13) as i32;
        let oz = v - gv * 33 - 9 - bound(boulder >> 17, 13) as i32;
        let distance = (ox as f64).phypot(oz as f64 * 1.12);
        if distance < 4.0 && bound(boulder, 3) != 0 {
            let height = 1 + ((4.0 - distance) * 1.5).floor() as i32;
            let block = if bound(boulder, 7) == 0 && distance < 2.0 { AMETHYST } else { CALCITE };
            out.push(Band { from: floor + 1, to: floor + height, block });
            return;
        }

        // Short grass over the grass patches.
        let (fu, fv) = (u as f64, v as f64);
        let patch = (fu / 28.0 + (fv / 16.0).psin()).psin() + 0.6 * (fv / 24.0).pcos();
        if patch > 1.25 && bound(hash(boulder, u, 8123, v, 71033), 13) == 0 {
            out.push(Band { from: floor + 1, to: floor + 1, block: SHORT_GRASS });
        }
    }
}
