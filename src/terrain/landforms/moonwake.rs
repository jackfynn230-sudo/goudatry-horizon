//! Moonwake: a sea inlet cut into a basalt coast, its shore climbing in shelves
//! towards a raised hinterland with perched rock pools (Java `EpicMoonwake`).
//!
//! Sites sit on a 6,144-block grid, one per cell at most, from up to 14 seeded
//! positions 540 blocks clear of the cell edges. A site needs plain geography
//! from 150 under to 95 over sea level at its mouth, and one of the four cardinal
//! directions (starting from a seeded one) where the ground 126 blocks seaward is
//! open sea 9 to 125 blocks deep and 204 blocks inland is dry land no higher
//! than 115 over the sea. It keeps clear of every site of the six-family region layout,
//! at the mouth and 294 blocks inland. The inlet's frame runs `u` inland along
//! that direction and `v` across it: 152 blocks seaward to 294 inland and 139 to
//! each side, fading in over 33 blocks at sea, 47 at the head and 42 at the
//! flanks.
//!
//! A meandering channel line (13 blocks of sway plus 4 of ripple) runs up the
//! middle. The ground rises from 8 over the sea at the mouth to about 45 inland,
//! 18 blocks more away from the channel, with a 5-block swell. An open cove 9
//! blocks under the sea fills the mouth within about 15 to 32 blocks of the
//! channel, and the coast eases out to a sea floor 8 under the sea over the seaward
//! 107 blocks. More than 38 blocks off the channel the ground steps up in
//! 5-block shelves, except along two winding walkways 57 blocks either side.
//! Rock pools sit on a 38 by 36 block grid (three cells in four, 39 or more
//! blocks off the channel): radius 4 to 8, 2 to 4 deep, their water 17 blocks
//! above the sea plus 4 for every 27 blocks inland, ringed by a dry rim two
//! blocks over the water. Rivers and lakes survive in the outer 9% of the fade.
//!
//! Surfaces where the blend passes 0.38: gravel shingle on wet ground and below
//! 8 over the sea; moss patches on high shelves 49 or more blocks off the channel;
//! otherwise basalt with deepslate shale bands (4 rows in 13, offset every 34
//! blocks inland).
//!
//! **Caves and shore** (Java `EpicMoonwake.column`, placed by
//! `EpicMoonwakeNative`), where the blend reaches 0.91. An upper stream gallery
//! follows the channel line from 77 blocks seaward to 226 inland (`voids`),
//! about 13 blocks either side of it (4 + 3 of sway), narrowing out over its
//! last 31 blocks, its roof 10 to 23 over the sea and always 2 blocks under the ground.
//! Its stream steps up one block every 23 blocks past u = 94; the outer bank is
//! a dry calcite and tuff shelf a block above the water (a pearlescent
//! froglight under calcite now and then at the wall), and the stream bed is
//! gravel, clay or, deep inland, iron ore (`details`, with the terraced water
//! above the sea). Near u = 58 a skylight shaft opens the gallery to the sky
//! with a falling-water seep down its wall. Between u = -31 and 12 a basalt
//! crown 5 blocks thick arches over the water opening, on basalt feet from
//! u = -35 to -13 (`solids`). A flooded bypass 7 blocks either side of its line
//! swings up to 27 blocks round the narrows from u = 3 to 155, floored 16 under the sea
//! (plus or minus 4) in tuff and deepslate with gold and copper ore lumps by its
//! walls, and domes up to 6 over the sea at u = 45 and 105 (`voids`). On the shore
//! (`details`): calcite and tuff rims round the rock pools, sea pickles and
//! seagrass in shallows up to 6 deep, and on dry shelves 33 or more blocks off
//! the channel basalt boulders up to 9 high (some moss-capped) and moss patches
//! under azalea bushes.

use super::super::fmath::Portable;
use super::super::geography::{Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::thermal::{Family, RegionLayout};
use super::{bound, cell, dry, key, smooth, Band};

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
/// How far inland the upper gallery reaches.
const CAVE_BACK: i32 = 226;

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
        let sea = SEA as f64;
        let influence = blend(u, v);
        let (height, pool_water) = ground(&site, u, v);
        // Rust water fills y < water_y: the sea keeps SEA_LEVEL, and a pool whose
        // top water block is Java's `poolWater` takes `poolWater + 1`.
        let pool_water_y = pool_water.map(|w| w + 1);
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

    /// The top block of the inlet's ground at (x, z), Java's `floor(surfaceY)`.
    /// Inside the cave's reach the blend is 1, so the host is rarely sampled.
    fn surface(&self, site: &Site, x: i32, z: i32, u: i32, v: i32) -> i32 {
        let own = ground(site, u, v).0;
        let influence = blend(u, v);
        let height = if influence < 1.0 {
            lerp(influence, self.host.column(x as f64, z as f64).surface_y, own)
        } else {
            own
        };
        height.floor() as i32
    }

    /// The upper gallery, skylight, arch and flooded bypass of column (x, z), in
    /// the Java `cave` band order (Java's half-open `[from, to)` runs).
    fn cave(&self, site: &Site, x: i32, z: i32, emit: &mut dyn FnMut(Part)) {
        let (u, v) = (site.inward(x, z), site.across(x, z));
        if !(-77..=CAVE_BACK).contains(&u) || blend(u, v) < 0.91 {
            return;
        }
        let offset = v as f64 - channel(site, u);
        // Past the bypass bend (27 + 7) and the arch feet (20 + 4) nothing is cut.
        if offset.abs() >= 35.0 {
            return;
        }
        let fu = u as f64;
        let side = offset.abs();
        let sign = if site.shelf_on_right { 1.0 } else { -1.0 };
        let progress = 1.0 - smooth((fu - 195.0) / 31.0);
        let width = (13.0 + 4.0 * (fu / 19.0).psin() + 3.0 * (fu / 9.0).pcos()) * progress;
        let bypass_bend = 27.0 * smooth((fu - 5.0) / 39.0) * (1.0 - smooth((fu - 119.0) / 36.0));
        let bypass = (offset - sign * bypass_bend).abs();
        let near_bypass = (3..=155).contains(&u) && bypass < 7.0;
        let near_foot = (-35..=-13).contains(&u) && side >= width - 3.0 && side <= width + 4.0;
        if !near_bypass && !near_foot && (side >= width || width < 2.0) {
            return;
        }
        let surface = self.surface(site, x, z, u, v);

        // The flooded bypass: a 7-block tunnel round the narrows, domed at u 45 and 105.
        if near_bypass && surface >= SEA + 14 {
            let lower = SEA - 16 - (4.0 * (fu / 16.0).psin()) as i32;
            let roof = SEA - 3
                + (9.0 * smooth((7.0 - bypass) / 4.0) * window(u, 45, 12).max(window(u, 105, 11))) as i32;
            let wall = (u + (offset * 2.0) as i32).rem_euclid(27);
            if bypass > 5.0 && wall <= 7 && u > 36 && u < 129 {
                emit(Part::Block(lower + 1, lower + 3, if wall < 3 { GOLD_ORE } else { COPPER_ORE }));
            }
            emit(Part::Block(lower, lower + 1, if wall < 9 { TUFF } else { SLATE }));
            emit(Part::Void(lower + 1, roof));
        }
        // Basalt feet under the arch, on both banks of the water opening.
        let mut foot = None;
        if near_foot {
            let top = SEA + 13 + (3.0 * (fu / 9.0).psin()) as i32;
            if top > surface - 1 {
                foot = Some((surface - 1, top));
                emit(Part::Solid(surface - 1, top));
            }
        }
        if side >= width || width < 2.0 {
            return;
        }
        let step = (u - 94).div_euclid(23).max(0);
        let stream = SEA + step;
        // The inner banks taper into the narrows; the wider outside bank stays
        // walkable above the current and climbs one block per terrace.
        let dry_edge = width - if offset * sign > 0.0 { 6.25 } else { 3.8 };
        let shelf = side > dry_edge.max(3.0);
        let mut bed = if shelf { stream + 1 } else { stream - 3 - (4.0 * smooth((4.0 - side) / 4.0)) as i32 };
        if (-7..=195).contains(&u) {
            bed = bed.min(surface - 3);
        }
        let roof = SEA + 10 + ((10.0 + 3.0 * (fu / 14.0).psin()) * smooth((width - side) / 5.5)) as i32;
        // The daylight skylight near the inner stepped pool.
        let (shaft_u, shaft_v) = ((fu - 58.0) / 9.0, (offset + sign * 3.0) / 4.5);
        let daylight = shaft_u * shaft_u + shaft_v * shaft_v < 1.0;
        let mut top = if daylight { surface + 1 } else { roof.min(surface - 2) };
        if top <= bed + 2 || (u > -10 && surface < SEA + 11) {
            return;
        }
        // The arch: a continuous solid crown over the water opening.
        if u < 12 && u > -31 && width - side > 2.0 {
            let underside = top.max(SEA + 5 + (13.0 * smooth((width - side) / (width + 0.1))) as i32);
            emit(Part::Solid(underside, underside + 5));
            top = underside;
        }
        // The feet come first in the Java order, so later runs keep clear of them.
        let mut put = |part: Part| match (part, foot) {
            (Part::Void(a, b), Some((fa, fb))) if a < fb && b > fa => {
                emit(Part::Void(a, fa));
                emit(Part::Void(fb, b));
            }
            (Part::Block(a, b, block), Some((fa, fb))) if a < fb && b > fa => {
                emit(Part::Block(a, fa, block));
                emit(Part::Block(fb, b, block));
            }
            _ => emit(part),
        };

        let h = mix(
            site.salt
                ^ (cell(u, 9) as i64).wrapping_mul(311) as u64
                ^ ((offset as i32).div_euclid(3) as i64).wrapping_mul(107) as u64,
        );
        if shelf {
            put(Part::Block(bed, bed + 1, if bound(h, 10) < 3 { CALCITE } else { TUFF }));
            if side > width - 1.6 && top - bed > 5 && bound(h, 9) == 0 {
                put(Part::Block(bed + 3, bed + 4, FROGLIGHT));
                put(Part::Block(bed + 4, bed + 6, CALCITE));
            }
        } else {
            let mut sediment = if bound(h, 7) == 0 { CLAY } else { GRAVEL };
            if u > 120 && side > 3.0 && bound(h, 17) == 0 {
                sediment = IRON_ORE;
            }
            put(Part::Block(bed, bed + 1, sediment));
        }
        // A narrow seep follows the skylight wall without closing the passage.
        if daylight && offset * sign < -5.0 && ((u - 58) & 7) < 3 {
            put(Part::Block((bed + 1).max(stream), top - 1, FALLING_WATER));
            put(Part::Block(top - 1, top, WATER));
        }
        // The stream: below the sea the void floods by itself; each terrace above
        // it holds water up to one block under its `stream` level, so the lowest
        // reach meets the sea (Java filled up to `stream` itself).
        if !shelf {
            put(Part::Block((bed + 1).max(SEA), top.min(stream), WATER));
        }
        put(Part::Void(bed + 1, top));
    }

    /// Pool rims, shallows and the boulders and groundcover of the dry shelves:
    /// the Java `coast` bands (half-open).
    fn coast(&self, site: &Site, u: i32, v: i32, floor: i32, emit: &mut dyn FnMut(Part)) {
        let offset = v as f64 - channel(site, u);
        let (_, pool_water) = ground(site, u, v);
        if let Some(pool) = pool(site, cell(u, 38), cell(v, 36)) {
            let q = pool.distance(u, v);
            if q >= (pool.radius - 1) as f64 && q < (pool.radius + 1) as f64 {
                let rim = if (u + 2 * v).rem_euclid(7) < 4 { CALCITE } else { TUFF };
                emit(Part::Block(floor, floor + 1, rim));
                return;
            }
        }
        // Java's water level over the column (the sea's or a pool's top block),
        // and the Rust water top: the sea fills y < SEA, a pool up to its level.
        let water = pool_water.unwrap_or(SEA);
        let water_top = pool_water.unwrap_or(SEA - 1);
        if floor >= SEA - 6 && floor < water_top && water - floor <= 6 && offset.abs() > 12.0 {
            let (cell_u, cell_v) = (cell(u, 7), cell(v, 7));
            let h = mix(
                site.salt
                    ^ (cell_u as i64).wrapping_mul(31_337) as u64
                    ^ mix((cell_v as i64).wrapping_mul(619) as u64),
            );
            let (mu, mv) = (u.rem_euclid(7), v.rem_euclid(7));
            if bound(h, 4) == 0 && (2..=4).contains(&mu) && (2..=4).contains(&mv) {
                emit(Part::Block(floor + 1, floor + 2, SEA_PICKLE));
            } else if bound(h >> 16, 3) == 0 && mu > 3 && mv < 3 {
                emit(Part::Block(floor + 1, floor + 2, SEAGRASS));
            }
        }
        if floor < water || floor < SEA + 10 || offset.abs() < 33.0 {
            return;
        }
        let (tile_u, tile_v) = (cell(u, 17), cell(v, 17));
        let h = mix(
            site.salt
                ^ mix((tile_u as i64).wrapping_mul(563) as u64)
                ^ (tile_v as i64).wrapping_mul(941) as u64,
        );
        let q = ((u.rem_euclid(17) - 8) as f64).phypot((v.rem_euclid(17) - 8) as f64);
        if q < 5.0 && bound(h, 5) == 0 {
            let height = (((4 + bound(h >> 37, 6)) as f64 * (1.0 - q * q / 25.0).sqrt()) as i32).max(1);
            emit(Part::Block(floor + 1, floor + height + 1, BASALT));
            if height < 4 && bound(h >> 21, 3) == 0 {
                emit(Part::Block(floor + height + 1, floor + height + 2, MOSS_BLOCK));
            }
        } else if q < 3.0 && bound(h, 8) == 3 {
            // Wind-pruned groundcover hides in pockets behind the rock shelves.
            emit(Part::Block(floor, floor + 1, MOSS_BLOCK));
            emit(Part::Block(floor + 1, floor + if q < 1.0 { 3 } else { 2 }, AZALEA_LEAVES));
        }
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

/// The inlet's own ground at (u, v), before the blend into the land, and the
/// top water block of a rock pool over it (Java `poolWater`), if any.
fn ground(site: &Site, u: i32, v: i32) -> (f64, Option<i32>) {
    let (fu, fv) = (u as f64, v as f64);
    let sea = SEA as f64;
    let distance = (fv - channel(site, u)).abs();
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
    let mut pool_water = None;
    if let Some(pool) = pool(site, cell(u, 38), cell(v, 36)) {
        let q = pool.distance(u, v);
        if q < (pool.radius + POOL_TRANSITION) as f64 {
            let water = SEA + 17 + cell(pool.u + 57, 27) * 4;
            if q < (pool.radius - 1) as f64 {
                pool_water = Some(water);
                height = (water - pool.depth) as f64;
            } else {
                // A continuous dry rim before the rock eases back into the shore.
                let rim = 1.0 - smooth((q - pool.radius as f64 - 1.0) / 2.0);
                height = lerp(rim, height, (water + 2) as f64);
            }
        }
    }
    (height, pool_water)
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

/// One run of the cave or shore, as Java's half-open `[from, to)`.
#[derive(Clone, Copy)]
enum Part {
    Solid(i32, i32),
    Void(i32, i32),
    Block(i32, i32, &'static str),
}

const BASALT: &str = "minecraft:basalt[axis=y]";
const SLATE: &str = "minecraft:deepslate[axis=y]";
const TUFF: &str = "minecraft:tuff";
const CALCITE: &str = "minecraft:calcite";
const WATER: &str = "minecraft:water";
const FALLING_WATER: &str = "minecraft:water[level=8]";
const FROGLIGHT: &str = "minecraft:pearlescent_froglight[axis=y]";
const GOLD_ORE: &str = "minecraft:gold_ore";
const COPPER_ORE: &str = "minecraft:copper_ore";
const IRON_ORE: &str = "minecraft:iron_ore";
const CLAY: &str = "minecraft:clay";
const GRAVEL: &str = "minecraft:gravel";
const SEA_PICKLE: &str = "minecraft:sea_pickle[waterlogged=true]";
const SEAGRASS: &str = "minecraft:seagrass";
const MOSS_BLOCK: &str = "minecraft:moss_block";
const AZALEA_LEAVES: &str = "minecraft:azalea_leaves[persistent=true]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[
    BASALT,
    SLATE,
    TUFF,
    CALCITE,
    WATER,
    FALLING_WATER,
    FROGLIGHT,
    GOLD_ORE,
    COPPER_ORE,
    IRON_ORE,
    CLAY,
    GRAVEL,
    SEA_PICKLE,
    SEAGRASS,
    MOSS_BLOCK,
    AZALEA_LEAVES,
];

impl super::Features for Moonwake {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let Some(site) = self.at(x, z) else { return };
        self.cave(&site, x, z, &mut |part| {
            if let Part::Solid(from, to) = part {
                if to > from {
                    out.push((from, to - 1));
                }
            }
        });
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let Some(site) = self.at(x, z) else { return };
        self.cave(&site, x, z, &mut |part| {
            if let Part::Void(from, to) = part {
                if to > from {
                    out.push((from, to - 1));
                }
            }
        });
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(site) = self.at(x, z) else { return };
        let (u, v) = (site.inward(x, z), site.across(x, z));
        if blend(u, v) < 0.91 {
            return;
        }
        let start = out.len();
        let mut put = |part: Part| {
            if let Part::Block(from, to, block) = part {
                if to > from {
                    out.push(Band { from, to: to - 1, block });
                }
            }
        };
        self.cave(&site, x, z, &mut put);
        self.coast(&site, u, v, floor, &mut put);
        // Java's first band owns an overlap; here the last one placed does.
        out[start..].reverse();
    }
}
