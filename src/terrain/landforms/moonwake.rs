//! Moonwake: a sea inlet cut into a basalt coast, its shore climbing in shelves
//! towards a raised hinterland with perched rock pools (Java `EpicMoonwake`).
//!
//! Sites sit on a 6,144-block grid, one per cell at most, from up to 14 seeded
//! positions 540 blocks clear of the cell edges. A site needs plain geography
//! between Y 96 - 150 and 96 + 95 at its mouth, and one of the four cardinal
//! directions (starting from a seeded one) where the ground 126 blocks seaward is
//! open sea 9 to 125 blocks deep and 204 blocks inland is dry land no higher
//! than Y 96 + 115. It keeps clear of every site of the six-family region layout,
//! at the mouth and 294 blocks inland. The inlet's frame runs `u` inland along
//! that direction and `v` across it: 152 blocks seaward to 294 inland and 139 to
//! each side, fading in over 33 blocks at sea, 47 at the head and 42 at the
//! flanks.
//!
//! A meandering channel line (13 blocks of sway plus 4 of ripple) runs up the
//! middle. The ground rises from Y 96 + 8 at the mouth to about 96 + 45 inland,
//! 18 blocks more away from the channel, with a 5-block swell. An open cove 9
//! blocks under the sea fills the mouth within about 15 to 32 blocks of the
//! channel, and the coast eases out to a sea floor of Y 96 - 8 over the seaward
//! 107 blocks. More than 38 blocks off the channel the ground steps up in
//! 5-block shelves, except along two winding walkways 57 blocks either side.
//! Rock pools sit on a 38 by 36 block grid (three cells in four, 39 or more
//! blocks off the channel): radius 4 to 8, 2 to 4 deep, their water 17 blocks
//! above the sea plus 4 for every 27 blocks inland, ringed by a dry rim two
//! blocks over the water. Rivers and lakes survive in the outer 9% of the fade.
//!
//! Surfaces where the blend passes 0.38: gravel shingle on wet ground and below
//! Y 96 + 8; moss patches on high shelves 49 or more blocks off the channel;
//! otherwise basalt with deepslate shale bands (4 rows in 13, offset every 34
//! blocks inland).

use super::super::fmath::Portable;
use super::super::geography::{Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::thermal::{Family, RegionLayout};
use super::{bound, cell, dry, key, smooth};

pub const GRID: i32 = 6144;
/// `rock`: basalt; `shale`: deepslate bands; `moss`: moss over basalt;
/// `shingle`: gravel beaches and sea floor.
pub const MATERIALS: &[&str] = &["rock", "shale", "moss", "shingle"];
const ROCK: u8 = 0;
const SHALE: u8 = 1;
const MOSS: u8 = 2;
const SHINGLE: u8 = 3;

const SEA: i32 = SEA_LEVEL;
const BEFORE: i32 = 152;
const AFTER: i32 = 294;
const FLANK: i32 = 139;
const SIDE_TRANSITION: i32 = 42;
const MAX_POOL_RADIUS: i32 = 8;
const POOL_TRANSITION: i32 = 3;

/// One inlet: its mouth, the cardinal direction inland, and its seeded shape.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub x: i32,
    pub z: i32,
    pub dx: i32,
    pub dz: i32,
    pub salt: u64,
    pub bend: f64,
    pub shelf_on_right: bool,
}

impl Site {
    /// Distance inland from the mouth.
    pub fn inward(&self, x: i32, z: i32) -> i32 {
        (x - self.x) * self.dx + (z - self.z) * self.dz
    }

    /// Distance across the inlet axis.
    pub fn across(&self, x: i32, z: i32) -> i32 {
        (z - self.z) * self.dx - (x - self.x) * self.dz
    }

    pub fn world_x(&self, u: i32, v: i32) -> i32 {
        self.x + u * self.dx - v * self.dz
    }

    pub fn world_z(&self, u: i32, v: i32) -> i32 {
        self.z + u * self.dz + v * self.dx
    }
}

/// A perched rock pool, in the inlet's (u, v) frame.
#[derive(Clone, Copy, Debug)]
struct Pool {
    u: i32,
    v: i32,
    radius: i32,
    depth: i32,
}

impl Pool {
    fn distance(&self, u: i32, v: i32) -> f64 {
        ((u - self.u) as f64).phypot((v - self.v) as f64 * 1.11)
    }
}

pub struct Moonwake {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    sites: Memo<(i32, i32), Option<Site>>,
}

impl Moonwake {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host), sites: Memo::new(192) }
    }

    /// The inlet of one grid cell, if it has one.
    pub fn site(&self, gx: i32, gz: i32) -> Option<Site> {
        self.sites.get_or_compute(key(gx, gz), || self.pick_site(gx, gz))
    }

    fn pick_site(&self, gx: i32, gz: i32) -> Option<Site> {
        let cell_hash = mix(
            self.seed
                ^ 0x6D6F_6F6E_7761_6B65 // "moonwake"
                ^ mix((gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                ^ mix((gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)),
        );
        let sea = SEA as f64;
        for attempt in 0..14u64 {
            let h = mix(cell_hash.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let lx = gx as i64 * GRID as i64 + 540 + bound(h, (GRID - 1080) as u64);
            let lz = gz as i64 * GRID as i64 + 540 + bound(mix(h), (GRID - 1080) as u64);
            if lx.abs() > 29_990_000 || lz.abs() > 29_990_000 {
                continue;
            }
            let (x, z) = (lx as i32, lz as i32);
            let centre = self.host.column(x as f64, z as f64);
            if centre.surface_y > sea + 95.0 || centre.surface_y < sea - 150.0 {
                continue;
            }
            let direction = bound(h >> 7, 4) as i32;
            for offset in 0..4 {
                let (dx, dz) = match (direction + offset) & 3 {
                    0 => (1, 0),
                    1 => (0, 1),
                    2 => (-1, 0),
                    _ => (0, -1),
                };
                let outside = self.host.column((x - dx * 126) as f64, (z - dz * 126) as f64);
                let inside = self.host.column((x + dx * 204) as f64, (z + dz * 204) as f64);
                if !outside.ocean
                    || outside.water_depth() < 9.0
                    || outside.water_depth() > 125.0
                    || inside.ocean
                    || inside.surface_y > sea + 115.0
                {
                    continue;
                }
                // Keep clear of the sculpted coasts and the other layout regions.
                let overlap = Family::ALL.iter().any(|&family| {
                    self.layout.at(family, x, z).is_some()
                        || self.layout.at(family, x + dx * AFTER, z + dz * AFTER).is_some()
                });
                if !overlap {
                    return Some(Site {
                        x,
                        z,
                        dx,
                        dz,
                        salt: h,
                        bend: bound(h >> 34, 63) as f64 * 0.1,
                        shelf_on_right: h & 1 != 0,
                    });
                }
            }
        }
        None
    }

    /// The inlet whose frame covers (x, z), if any.
    pub fn at(&self, x: i32, z: i32) -> Option<Site> {
        let site = self.site(cell(x, GRID), cell(z, GRID))?;
        if (x - site.x).abs() > AFTER || (z - site.z).abs() > AFTER {
            return None;
        }
        let (u, v) = (site.inward(x, z), site.across(x, z));
        (u > -BEFORE && u < AFTER && v.abs() < FLANK).then_some(site)
    }

    /// Whether (x, z) is far enough inside an inlet to take its surface.
    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|site| blend(site.inward(x, z), site.across(x, z)) > 0.38)
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        let Some(site) = self.at(x, z) else { return s };
        let (u, v) = (site.inward(x, z), site.across(x, z));
        let (fu, fv) = (u as f64, v as f64);
        let sea = SEA as f64;
        let influence = blend(u, v);
        let distance = (fv - channel(&site, u)).abs();
        let mut height = sea + 8.0
            + 37.0 * smooth((fu + 68.0) / 137.0)
            + 18.0 * smooth((distance - 25.0) / 71.0)
            + 5.0 * (fv / 21.0).psin() * (fu / 27.0).psin();
        // Open cove at the mouth; its seabed meets the original ocean through the blend.
        let inlet = (1.0 - smooth((distance - 15.0) / 17.0)) * (1.0 - smooth((fu + 43.0) / 27.0));
        height = lerp(inlet, height, sea - 9.0 - 3.0 * (fu / 23.0).pcos());
        let coast = smooth((fu + 127.0) / 107.0);
        height = lerp(coast, sea - 8.0, height);
        // Off-axis shelves step upwards, leaving two winding walkways smooth.
        if distance > 38.0 {
            let stepped = (height / 5.0).floor() * 5.0;
            let walk = window(v, 57 + (13.0 * (fu / 43.0).psin()) as i32, 13)
                .max(window(v, -57 + (13.0 * (fu / 47.0).psin()) as i32, 13));
            height = lerp(
                smooth((distance - 38.0) / 15.0) * (1.0 - walk),
                height,
                stepped + (fv * 0.23 + fu * 0.06).psin(),
            );
        }
        // Rust water fills y < water_y: the sea keeps SEA_LEVEL, and a pool whose
        // top water block is Java's `poolWater` takes `poolWater + 1`.
        let mut pool_water_y: Option<i32> = None;
        if let Some(pool) = pool(&site, cell(u, 38), cell(v, 36)) {
            let q = pool.distance(u, v);
            if q < (pool.radius + POOL_TRANSITION) as f64 {
                let pool_water = SEA + 17 + cell(pool.u + 57, 27) * 4;
                if q < (pool.radius - 1) as f64 {
                    pool_water_y = Some(pool_water + 1);
                    height = (pool_water - pool.depth) as f64;
                } else {
                    // A continuous dry rim before the rock eases back into the shore.
                    let rim = 1.0 - smooth((q - pool.radius as f64 - 1.0) / 2.0);
                    height = lerp(rim, height, (pool_water + 2) as f64);
                }
            }
        }
        let height = lerp(influence, s.floor_y, height);
        if influence < 0.91 && s.water_depth() > 0.0 && !s.ocean() {
            return s;
        }
        let surface = pool_water_y.map_or(sea, f64::from);
        let depth = (surface - height.floor()).max(0.0);
        let mut out = dry(&s, height);
        out.sediment = s.sediment;
        // Only the open sea stays ocean; raised ground and rock pools are land.
        out.base.ocean = depth > 0.0 && pool_water_y.is_none();
        if depth > 0.0 {
            out.water_y = Some(surface);
            out.lake = pool_water_y.is_some();
        }
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        let site = self.at(x, z)?;
        let (u, v) = (site.inward(x, z), site.across(x, z));
        if blend(u, v) <= 0.38 {
            return None;
        }
        let floor = s.floor_y.floor() as i32;
        if s.water_depth() > 0.0 || floor <= SEA + 7 {
            return Some(SHINGLE);
        }
        let side = (v as f64 - channel(&site, u)).abs();
        if side > 49.0 && floor >= SEA + 23 && (u as f64 / 21.0).psin() + (v as f64 / 16.0).pcos() > 0.3 {
            return Some(MOSS);
        }
        Some(if (floor + cell(u, 34)).rem_euclid(13) < 4 { SHALE } else { ROCK })
    }
}

/// How strongly the inlet replaces the land at (u, v): 1 well inside.
fn blend(u: i32, v: i32) -> f64 {
    smooth((u + BEFORE) as f64 / 33.0)
        * smooth((AFTER - u) as f64 / 47.0)
        * smooth((FLANK - v.abs()) as f64 / SIDE_TRANSITION as f64)
}

/// The channel line's offset across the inlet at `u` inland.
fn channel(site: &Site, u: i32) -> f64 {
    let u = u as f64;
    13.0 * (u / 36.0 + site.bend).psin() + 4.0 * (u / 15.0).psin()
}

fn pool(site: &Site, cell_u: i32, cell_v: i32) -> Option<Pool> {
    let h = mix(
        site.salt
            ^ mix((cell_u as i64).wrapping_mul(6121) as u64)
            ^ mix((cell_v as i64).wrapping_mul(9941) as u64),
    );
    let u = cell_u * 38 + 12 + bound(h, 14) as i32;
    let v = cell_v * 36 + 12 + bound(h >> 17, 12) as i32;
    if !(-57..=122).contains(&u)
        || (v as f64 - channel(site, u)).abs() < 39.0
        || v.abs() > FLANK - SIDE_TRANSITION - MAX_POOL_RADIUS - POOL_TRANSITION
        || bound(h >> 31, 4) == 0
    {
        return None;
    }
    Some(Pool {
        u,
        v,
        radius: 4 + bound(h >> 47, (MAX_POOL_RADIUS - 3) as u64) as i32,
        depth: 2 + bound(h >> 41, 3) as i32,
    })
}

fn window(x: i32, centre: i32, width: i32) -> f64 {
    smooth(1.0 - (x - centre).abs() as f64 / width as f64)
}

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
