//! Mirrorglass Reach: a chain of shallow stepped pools on either side of a dry
//! slate spine (Java `EpicMirrorglass`).
//!
//! Reaches sit on a 4,384-block grid, two cells in five, at a seeded point at
//! least 440 blocks inside the cell (six tries). A site needs dry land with its
//! centre between Y 726 and 1,094 (old 122 and 490), faces one of the four compass directions, and
//! is an ellipse 321 blocks long by 216 wide (half-axes). Every sample of a
//! 72 by 84-block lattice inside 96% of it must be dry land that no earlier
//! region (the Ember Orchard included) claims, and so must the ground around
//! each pool and along the spine trail. The reach gives way to a Thunderroot
//! ridge, a Hollowmoon bowl or an Ember Orchard over the same column.
//!
//! A trail winds ±7 blocks across the long axis and climbs one block in 24
//! along it (±2 blocks of swell). Away from the trail the ground rolls ±12
//! blocks, and beyond 76 blocks from it the flanks rise 8 more. Five pools
//! alternate across the spine at u = -151, -83, -13, 64 and 143: ellipses 27
//! to 39 blocks by 19 to 24 (half-axes), their water 4 blocks under the trail
//! at the pool's centre, and their floors 2 blocks under the water at the edge
//! sinking to 9 in the middle. A rim holds 2 blocks above the water out to
//! 1.12 of the pool radius and blends down to the water line by 1.25. Pools
//! only form where the reach is at full strength (fade above 0.93). The reach
//! fades into the land over its outer 25% and away from riparian banks;
//! rivers and lakes crossing it are left as they are.
//!
//! Surfaces inside 94% of the radius: clay silt under the pools, a polished
//! andesite trail along the spine, a calcite shingle shore out to 1.19 of a
//! pool's radius, and grass bands across tuff slate elsewhere.
//!
//! Decoration (`details`, inside 88% of the radius): three glass fins stand on
//! the dry flanks at u = -139, 0 and 145 (each serving the stretch u < -93,
//! -93..95 and u >= 95), centred at v = 21, -24 and -29. Each runs diagonally,
//! drifting one block across for every two along, 15 blocks long and 3 thick,
//! and only clear of the pools (beyond 1.06 of a pool's radius): two calcite
//! blocks under light-blue stained glass, amethyst where (u + v) mod 5 = 0, 5
//! blocks tall at the ends rising to 8 in the middle. Ferns dot the shore band
//! (1.14 to 1.30 of a pool's radius) where the grass pattern is strong, one
//! column in seven, and seagrass grows on the pool floors between 0.60 and 0.93
//! of the radius, one column in thirteen. Nothing goes within 7 blocks of the
//! spine trail. Java passed a `wet` flag; `details` has none, so a column is
//! wet when it lies under a pool's water, and a column more than 2.5 blocks
//! under the reach's own shape where it is at full strength (a river channel
//! or its lowered banks) gets nothing.

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::ember::{ground, round, EmberOrchard};
use super::{bound, cell, key, smooth, wet, Band};

pub const GRID: i32 = 4384;
const LENGTH: f64 = 321.0;
const WIDTH: f64 = 216.0;

/// `slate`: tuff; `trail`: polished andesite; `grass`: grass over dirt;
/// `silt`: clay under the pools; `shingle`: calcite shores. All over tuff.
pub const MATERIALS: &[&str] = &["slate", "trail", "grass", "silt", "shingle"];
const SLATE: u8 = 0;
const TRAIL: u8 = 1;
const GRASS: u8 = 2;
const SILT: u8 = 3;
const SHINGLE: u8 = 4;

/// One pool, in reach coordinates: centre (`u`, `v`) and half-axes.
#[derive(Clone, Copy, Debug)]
struct Pool {
    u: i32,
    v: i32,
    width: i32,
    depth: i32,
}

impl Pool {
    /// Elliptical distance from the pool's centre: 1 at its edge.
    fn edge(&self, u: i32, v: i32) -> f64 {
        ((u - self.u) as f64 / self.width as f64).phypot((v - self.v) as f64 / self.depth as f64)
    }

    /// The top water block of the pool.
    fn water(&self, reach: &Reach) -> f64 {
        reach.path_y(self.u).floor() - 4.0
    }
}

const POOLS: [Pool; 5] = [
    Pool { u: -151, v: 43, width: 31, depth: 19 },
    Pool { u: -83, v: -43, width: 27, depth: 22 },
    Pool { u: -13, v: 53, width: 36, depth: 24 },
    Pool { u: 64, v: -54, width: 39, depth: 24 },
    Pool { u: 143, v: 40, width: 31, depth: 20 },
];

/// One reach, axis-aligned in one of four directions: `u` runs along it, `v`
/// across.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub x: i32,
    pub z: i32,
    pub elevation: i32,
    pub direction: i32,
    pub salt: u64,
}

impl Reach {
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

    pub fn u(&self, px: i32, pz: i32) -> i32 {
        (px - self.x) * self.dx() + (pz - self.z) * self.dz()
    }

    pub fn v(&self, px: i32, pz: i32) -> i32 {
        (pz - self.z) * self.dx() - (px - self.x) * self.dz()
    }

    pub fn x_at(&self, u: i32, v: i32) -> i32 {
        self.x + self.dx() * u - self.dz() * v
    }

    pub fn z_at(&self, u: i32, v: i32) -> i32 {
        self.z + self.dz() * u + self.dx() * v
    }

    /// The trail's offset across the reach at `u`.
    pub fn path(&self, u: i32) -> i32 {
        round(7.0 * (u as f64 / 46.0).psin())
    }

    /// The trail's height at `u`.
    pub fn path_y(&self, u: i32) -> f64 {
        self.elevation as f64 + u as f64 / 24.0 + 2.0 * (u as f64 / 47.0).psin()
    }

    /// The reach's ground at (u, v) before the fade and the pools: the trail,
    /// rolling ground away from it and the raised flanks.
    pub fn height(&self, u: i32, v: i32) -> f64 {
        let (fu, fv) = (u as f64, v as f64);
        let across = (v - self.path(u)).abs() as f64;
        let hill = (7.0 * (fu / 58.0 + fv / 26.0).psin() + 5.0 * (fv / 29.0).pcos()) * smooth((across - 7.0) / 26.0);
        self.path_y(u) + hill + 8.0 * smooth((across - 76.0) / 44.0)
    }
}

pub struct Mirrorglass {
    seed: u64,
    host: Geography,
    ember: EmberOrchard,
    sites: Memo<(i32, i32), Option<Reach>>,
}

impl Mirrorglass {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, ember: EmberOrchard::new(seed, host), sites: Memo::new(160) }
    }

    pub fn reach(&self, gx: i32, gz: i32) -> Option<Reach> {
        self.sites.get_or_compute(key(gx, gz), || self.select(gx, gz))
    }

    fn select(&self, gx: i32, gz: i32) -> Option<Reach> {
        let roll = mix(
            self.seed
                ^ (gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ 0x4D_4952_524F_5247,
        );
        if bound(roll, 5) > 1 {
            return None;
        }
        for attempt in 0..6u64 {
            let choice = mix(roll.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let span = (GRID - 880) as u64;
            let lx = gx as i64 * GRID as i64 + 440 + bound(choice, span);
            let lz = gz as i64 * GRID as i64 + 440 + bound(choice >> 19, span);
            if lx.abs() > 29_990_000 || lz.abs() > 29_990_000 {
                continue;
            }
            let (x, z) = (lx as i32, lz as i32);
            let centre = self.host.column(x as f64, z as f64);
            if centre.ocean || centre.surface_y < yf(122.0) || centre.surface_y > yf(490.0) {
                continue;
            }
            let reach = Reach {
                x,
                z,
                elevation: centre.surface_y.floor() as i32,
                direction: ((choice >> 38) & 3) as i32,
                salt: choice,
            };
            if self.admitted(&reach) {
                return Some(reach);
            }
        }
        None
    }

    fn admitted(&self, reach: &Reach) -> bool {
        for u in (-251..=251).step_by(72) {
            for v in (-168..=168).step_by(84) {
                if radius(u, v) > 0.96 {
                    continue;
                }
                let (x, z) = (reach.x_at(u, v), reach.z_at(u, v));
                if self.host.column(x as f64, z as f64).ocean
                    || self.ember.claims().any(x, z)
                    || self.ember.biome_at(x, z)
                {
                    return false;
                }
            }
        }
        for pool in POOLS {
            for u in (pool.u - pool.width - 4..=pool.u + pool.width + 4).step_by(9) {
                for v in (pool.v - pool.depth - 4..=pool.v + pool.depth + 4).step_by(9) {
                    if pool.edge(u, v) < 1.22 && !self.dry(reach, u, v) {
                        return false;
                    }
                }
            }
        }
        (-222..=222).step_by(14).all(|u| self.dry(reach, u, reach.path(u)))
    }

    fn dry(&self, reach: &Reach, u: i32, v: i32) -> bool {
        !self.host.column(reach.x_at(u, v) as f64, reach.z_at(u, v) as f64).ocean
    }

    fn at(&self, x: i32, z: i32, limit: f64) -> Option<Reach> {
        let reach = self.reach(cell(x, GRID), cell(z, GRID))?;
        if radius(reach.u(x, z), reach.v(x, z)) >= limit {
            return None;
        }
        let taken = self.ember.within(x, z, 0.94).is_some() || self.ember.claims().ridge_or_bowl(x, z);
        (!taken).then_some(reach)
    }

    /// Java `biomeAt`: the reach biome covers (x, z).
    pub fn biome_at(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.94).is_some()
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(reach) = self.at(x, z, 1.0) else { return s };
        let (u, v) = (reach.u(x, z), reach.v(x, z));
        let fade = edge_fade(u, v) * (1.0 - smooth(s.riparian / 0.48));
        let mut floor = s.floor_y + (reach.height(u, v) - s.floor_y) * fade;
        let mut water = floor;
        if fade > 0.93 {
            if let Some(pool) = pool_at(&reach, u, v) {
                let edge = pool.edge(u, v);
                let level = pool.water(&reach);
                if edge <= 1.0 {
                    water = level;
                    floor = level - 2.0 - 7.0 * smooth((1.0 - edge) / 0.70);
                } else {
                    let rim = level + 2.0 * (1.0 - smooth((edge - 1.12) / 0.13));
                    floor = floor.max(rim);
                    water = floor;
                }
            }
        }
        if water > floor {
            // Java's top water block is `water`; Rust water fills below its level.
            let mut out = wet(&s, floor, water + 1.0, 0.0, true, s.sediment, s.riparian);
            out.delta = s.delta;
            out.ravine = s.ravine;
            out
        } else {
            ground(&s, floor)
        }
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() {
            return None;
        }
        let reach = self.at(x, z, 0.94)?;
        if s.water_depth() > 0.0 {
            return Some(SILT);
        }
        let (u, v) = (reach.u(x, z), reach.v(x, z));
        if (v - reach.path(u)).abs() <= 3 {
            return Some(TRAIL);
        }
        if pool_edge(u, v) < 1.19 {
            return Some(SHINGLE);
        }
        Some(if (u as f64 / 31.0 + v as f64 / 21.0).psin() > 0.30 { GRASS } else { SLATE })
    }
}

/// The pool whose water or rim holds (u, v), off the trail.
fn pool_at(reach: &Reach, u: i32, v: i32) -> Option<&'static Pool> {
    if (v - reach.path(u)).abs() <= 7 {
        return None;
    }
    POOLS.iter().find(|p| p.edge(u, v) < 1.25)
}

/// The reach's fade into the land over the outer 25% of its radius.
fn edge_fade(u: i32, v: i32) -> f64 {
    smooth((1.0 - radius(u, v)) / 0.25)
}

fn pool_edge(u: i32, v: i32) -> f64 {
    POOLS.iter().map(|p| p.edge(u, v)).fold(f64::INFINITY, f64::min)
}

fn radius(u: i32, v: i32) -> f64 {
    (u as f64 / LENGTH).phypot(v as f64 / WIDTH)
}

const CALCITE: &str = "minecraft:calcite";
const GLASS: &str = "minecraft:light_blue_stained_glass";
const AMETHYST: &str = "minecraft:amethyst_block";
const SEAGRASS: &str = "minecraft:seagrass";
const FERN: &str = "minecraft:fern";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[CALCITE, GLASS, AMETHYST, SEAGRASS, FERN];

impl super::Features for Mirrorglass {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(reach) = self.at(x, z, 0.88) else { return };
        let (u, v) = (reach.u(x, z), reach.v(x, z));
        let scatter =
            mix(reach.salt ^ (u as i64).wrapping_mul(79133) as u64 ^ (v as i64).wrapping_mul(39317) as u64);
        let shore = pool_edge(u, v);
        // Java's `wet`: under a pool's water (its top block is `water`), or
        // well under the reach's own shape where it is at full strength.
        let pooled = pool_at(&reach, u, v).is_some_and(|p| p.edge(u, v) <= 1.0 && (floor as f64) < p.water(&reach));
        if pooled {
            if shore > 0.60 && shore < 0.93 && bound(scatter, 13) == 0 {
                out.push(Band { from: floor + 1, to: floor + 1, block: SEAGRASS });
            }
            return;
        }
        if edge_fade(u, v) > 0.99 && (floor as f64) < reach.height(u, v) - 2.5 {
            return;
        }
        if (v - reach.path(u)).abs() <= 7 {
            return;
        }

        // Glass fins: diagonal walls 15 long and 3 thick, one per stretch.
        let fin_u = if u < -93 {
            -139
        } else if u < 95 {
            0
        } else {
            145
        };
        let fin_v = match fin_u {
            0 => -24,
            145 => -29,
            _ => 21,
        };
        let offset = u - fin_u;
        let face = v - fin_v - offset / 2;
        if offset.abs() <= 7 && face.abs() <= 1 && shore > 1.06 {
            let height = 5 + (7 - offset.abs()) / 2;
            let shine = if (u + v).rem_euclid(5) == 0 { AMETHYST } else { GLASS };
            out.push(Band { from: floor + 1, to: floor + 2, block: CALCITE });
            out.push(Band { from: floor + 3, to: floor + height, block: shine });
            return;
        }

        if shore > 1.14
            && shore < 1.30
            && (u as f64 / 31.0 + v as f64 / 21.0).psin() > 0.4
            && bound(scatter, 7) == 0
        {
            out.push(Band { from: floor + 1, to: floor + 1, block: FERN });
        }
    }
}
