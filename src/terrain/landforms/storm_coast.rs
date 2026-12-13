//! Storm Coast: a coastal erosion province of basalt cliffs, drowned bays,
//! gravel beaches and contained rock pools (Java `EpicStormCoast`).
//!
//! Provinces are the `Coast` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): two candidate slots per 12,288-block
//! cell, each one of six families, so about one slot in six is a coast. A coast
//! site must straddle the shoreline (land and sea both among its nine rim
//! samples) with its centre within 180 blocks of sea level. Each is an ellipse
//! 1,000-1,300 blocks in radius (0.85 of that north to south) and fades into
//! the land over its outer 16%; it owns columns inside 90% of it that lie
//! within 155 blocks of sea level.
//!
//! Within about 135 blocks of sea level the ground is reworked: basalt cliff
//! bands up to 23 blocks high run along the province axis, rounded bays cut up
//! to 26 blocks down, and the strand up to 13 blocks above the sea flattens
//! into a gravel beach 2-6 blocks over the water. Anything under 9 over the
//! sea is beach. On the benches 4 to 38 over the sea sit rock pools on a 96-block
//! grid (55% of the cells inside 78% of the radius): lobed ovals 7-11 by 6-9
//! blocks holding water 2 blocks deep inside a flat rim one block above it.
//! Rivers keep their banks, and columns more than 150 blocks from sea level are
//! left alone.
//!
//! The Java sea arches and stacks (its `details`, plain basalt) are big rock,
//! so here they are `solids`, which far terrain shows. Arch sites sit on a
//! 256-block grid (28% of the cells, inside 80% of the radius, along a seeded
//! bearing within 1.2 radians of the province axis) where the sea is 18 to 155
//! blocks deep at both feet and the middle: a span of 116 to 152 blocks and a
//! deck 26 to 38 wide, its soffit rising from 5 blocks over the sea at the
//! feet to 55 to 79 at the crown, 13 to 23 blocks thick with 5-block joints;
//! open water and air stay under it, and the outer 12% of each half span are
//! legs down to the sea floor. Stacks sit on a 128-block grid (49% of the
//! cells, inside 84% of the radius, in 12 to 145 blocks of sea, kept 120
//! blocks clear of every arch): lobed columns 16 to 30 blocks in radius
//! standing about 40 to 107 blocks over the sea, domed, with 6-block joints.
//! Solids are dressed by the column's surface material, which over the sea
//! floor is the gravel beach, so `details` caps each arch and stack top with
//! one basalt block, as the Java built them. A leg or stack starts three
//! blocks under this region's own estimate of the sea floor. No voids.
//!
//! **Shore scenes** (Java `EpicWetMarginScenes`, through the engine in
//! `super::canyon::margin`). A chunk gets one scene try in 28%, rooted 5-10
//! blocks into it along both axes. The root must be dry ground this coast
//! owns (beach gravel, basalt or blackstone, all of which the Java allowed),
//! its four neighbours within 2 blocks of it, with the sea, a rock pool or a
//! river within 4 blocks (diamond, radius 5 at the corners) whose surface is
//! within 2 blocks of the root. Then 35% of scenes are spruce driftwood, a log
//! 3-6 blocks long lying along x or z on level ground; 40% basalt rocks and
//! 25% blackstone rocks, the 13 columns within 2 blocks (two high in the
//! middle five, one elsewhere, a sixth of the outer ones left out), each
//! within 1 block of the root. No scene column may hold an arch or stack. The
//! ground is the river-carved column (this region's own copy of the drainage,
//! as `basins.rs` does) under this coast's reshape: the coast is the only
//! region that reshapes its columns. Each try reads at most the 81 columns
//! within 4 blocks of its root, once each.

use super::super::density::floor_top;
use super::super::drainage::Drainage;
use super::super::fmath::Portable;
use super::super::geography::{Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::canyon::margin::{self, Column, Scene, Shape};
use super::mystical::carved;
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, cell, dry, key, smooth, Band};

/// `basalt`: basalt cliffs and benches; `beach`: gravel strand and sea floor;
/// `pool`: blackstone rock-pool beds and blackstone patches on the benches.
pub const MATERIALS: &[&str] = &["basalt", "beach", "pool"];
const BASALT: u8 = 0;
const BEACH: u8 = 1;
const POOL: u8 = 2;

/// Rock-pool site grid, in blocks.
const POOL_GRID: i32 = 96;

#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub x: i32,
    pub z: i32,
    pub rx: i32,
    pub rz: i32,
    /// Highest water block of the pool.
    pub water_y: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub height: f64,
    /// Water surface over the column: the sea, or a rock pool.
    pub water_y: Option<i32>,
    pub material: u8,
}

/// A sea arch centred on (x, z), spanning ±`half_span` along the bearing
/// (`co`, `si`) and ±`half_width` across it, its soffit `rise` over the sea at
/// the crown.
#[derive(Clone, Copy, Debug)]
pub struct Arch {
    pub x: i32,
    pub z: i32,
    pub half_span: i32,
    pub half_width: i32,
    pub rise: i32,
    pub co: f64,
    pub si: f64,
    pub salt: u64,
}

impl Arch {
    /// (along, across) of (x, z) in the arch's frame.
    fn frame(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        (dx * self.co + dz * self.si, -dx * self.si + dz * self.co)
    }
}

/// A sea stack centred on (x, z), `radius` across and `height` over the sea.
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub height: i32,
    pub salt: u64,
}

/// Arch site grid, in blocks.
const ARCH_GRID: i32 = 256;
/// Stack site grid, in blocks.
const STACK_GRID: i32 = 128;

/// A site cell of one province: the cell, then the province centre.
type SiteKey = ((i32, i32), (i32, i32));

pub struct StormCoast {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    pools: Memo<(i32, i32), Option<Pool>>,
    arches: Memo<SiteKey, Option<Arch>>,
    stacks: Memo<SiteKey, Option<Stack>>,
    /// The world's rivers and lakes, for the shore scenes' ground.
    drainage: Drainage,
    /// Shore scenes by chunk.
    scenes: Memo<(i32, i32), Option<Scene>>,
}

impl StormCoast {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            pools: Memo::new(1024),
            arches: Memo::new(1024),
            stacks: Memo::new(2048),
            drainage: Drainage::new(seed, host),
            scenes: Memo::new(1024),
        }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Coast, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| {
            RegionLayout::radial(&r, x, z) < 0.9
                && (self.host.column(x as f64, z as f64).surface_y - SEA_LEVEL as f64).abs() < 155.0
        })
    }

    /// The reworked coast over natural ground at `surface` with riparian band
    /// `riparian`.
    fn ground(r: &Site, surface: f64, riparian: f64, x: i32, z: i32) -> f64 {
        let sea = SEA_LEVEL as f64;
        let coast = surface - sea;
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let fringe = 1.0 - smooth((coast.abs() - 30.0) / 105.0);
        let bay = ((u + 70.0 * (w / 240.0).psin()) / 190.0).pcos();
        let cliff = 23.0 * ((w + 30.0 * (u / 85.0).psin()) / 52.0).psin().max(0.0).powi(3);
        let mut y = surface + (cliff - 26.0 * bay.max(0.0).powi(4)) * fringe;
        if (0.0..13.0).contains(&coast) && bay < 0.35 {
            y = sea + 2.0 + coast * 0.3 + 2.0 * (u / 33.0).psin();
        }
        let fade = smooth((1.0 - RegionLayout::radial(r, x, z)) / 0.16) * (1.0 - smooth(riparian / 0.45));
        surface + (y - surface) * fade
    }

    pub fn pool(&self, gx: i32, gz: i32) -> Option<Pool> {
        self.pools.get_or_compute(key(gx, gz), || self.pool_site(gx, gz))
    }

    fn pool_site(&self, gx: i32, gz: i32) -> Option<Pool> {
        let h = mix(
            self.seed
                ^ 0x5354_4F52_4D50_4F4F
                ^ mix((gx as i64).wrapping_mul(3329) as u64)
                ^ mix((gz as i64).wrapping_mul(7927) as u64),
        );
        let x = gx * POOL_GRID + 24 + bound(h, 48) as i32;
        let z = gz * POOL_GRID + 24 + bound(h >> 20, 48) as i32;
        let r = self.region(x, z)?;
        if RegionLayout::radial(&r, x, z) >= 0.78 || bound(h >> 40, 100) >= 55 {
            return None;
        }
        // The Java checks read the river-carved sample; the plain geography
        // has no rivers, so only the sea rules a pool out here.
        let sea = SEA_LEVEL as f64;
        let s = self.host.column(x as f64, z as f64);
        let g = Self::ground(&r, s.surface_y, 0.0, x, z);
        if s.ocean || g <= sea + 4.0 || g >= sea + 38.0 {
            return None;
        }
        for dx in [-14, 0, 14] {
            for dz in [-14, 0, 14] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        Some(Pool {
            x,
            z,
            rx: 7 + bound(h >> 28, 5) as i32,
            rz: 6 + bound(h >> 49, 4) as i32,
            water_y: g.floor() as i32 - 1,
        })
    }

    /// The column over natural ground at `surface`.
    pub fn profile(&self, r: &Site, surface: f64, riparian: f64, x: i32, z: i32) -> Profile {
        self.finish(Self::ground(r, surface, riparian, x, z), x, z)
    }

    /// Material, sea and rock pools for reworked coast at height `y`.
    fn finish(&self, mut y: f64, x: i32, z: i32) -> Profile {
        let sea = SEA_LEVEL as f64;
        let mut water = (y < sea).then_some(SEA_LEVEL);
        let mut material = if y < sea + 9.0 { BEACH } else { BASALT };
        let (fx, fz) = (x as f64, z as f64);
        if material == BASALT
            && 0.65 * (fx / 39.0).psin() + 0.65 * (fz / 43.0).pcos() + 0.4 * ((x + z) as f64 / 17.0).psin() > 0.85
        {
            material = POOL;
        }
        for gx in cell(x - 16, POOL_GRID)..=cell(x + 16, POOL_GRID) {
            for gz in cell(z - 16, POOL_GRID)..=cell(z + 16, POOL_GRID) {
                let Some(p) = self.pool(gx, gz) else { continue };
                let dx = (x - p.x) as f64 / p.rx as f64;
                let dz = (z - p.z) as f64 / p.rz as f64;
                let a = dz.patan2(dx);
                let phase = (mix(
                    self.seed
                        ^ (p.x as i64).wrapping_mul(73_856_093) as u64
                        ^ (p.z as i64).wrapping_mul(19_349_663) as u64,
                ) & 65535) as f64
                    / 10430.0;
                let q = dx.phypot(dz) / (1.0 + 0.07 * (3.0 * a + phase).psin() + 0.035 * (7.0 * a - phase).pcos());
                if q >= 1.35 {
                    continue;
                }
                if q < 0.8 {
                    y = (p.water_y - 2) as f64;
                    water = Some(p.water_y);
                    material = POOL;
                } else {
                    // A flat rim one block over the water, easing back into the bench.
                    let rim = (p.water_y + 1) as f64;
                    y = if q < 1.03 { rim } else { rim + (y - rim) * smooth((q - 1.03) / 0.32) };
                    water = None;
                    material = BASALT;
                }
            }
        }
        Profile { height: y, water_y: water, material }
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        let Some(r) = self.region(x, z) else { return s };
        if (s.floor_y - SEA_LEVEL as f64).abs() > 150.0 || s.riparian > 0.45 || (s.water_depth() > 0.0 && !s.ocean()) {
            return s;
        }
        // The incoming column is the river-carved ground (no earlier region
        // shares a coast site), which is what the Java profile sampled.
        let p = self.profile(&r, s.floor_y, s.riparian, x, z);
        let depth = p.water_y.map_or(0.0, |w| (w as f64 - p.height.floor()).max(0.0));
        let mut out = dry(&s, p.height);
        out.sediment = s.sediment;
        // Only the open sea stays ocean; raised ground and rock pools are land.
        out.base.ocean = depth > 0.0 && p.water_y == Some(SEA_LEVEL);
        if depth > 0.0 {
            out.water_y = p.water_y.map(f64::from);
        }
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if !self.owns(x, z) {
            return None;
        }
        // The reshaped floor is the profile height outside the rock pools, and
        // the pools pick their own material, so no second natural sample is needed.
        Some(self.finish(s.floor_y, x, z).material)
    }
}

// ---- sea arches and stacks -------------------------------------------------------

impl StormCoast {
    /// The sea arch of `r` in 256-block cell (gx, gz), if any.
    pub fn arch(&self, r: &Site, gx: i32, gz: i32) -> Option<Arch> {
        self.arches.get_or_compute((key(gx, gz), key(r.x, r.z)), || self.arch_site(r, gx, gz))
    }

    fn arch_site(&self, r: &Site, gx: i32, gz: i32) -> Option<Arch> {
        let h = mix(r.salt ^ mix((gx as i64).wrapping_mul(3329) as u64) ^ mix((gz as i64).wrapping_mul(7927) as u64));
        if bound(h, 100) > 27 {
            return None;
        }
        let x = gx * ARCH_GRID + 70 + bound(h >> 12, 110) as i32;
        let z = gz * ARCH_GRID + 70 + bound(h >> 28, 110) as i32;
        if RegionLayout::radial(r, x, z) > 0.8 {
            return None;
        }
        // Both feet and the middle stand in real sea, 18 to 155 blocks deep.
        let angle = r.angle + bound(h >> 33, 1200) as f64 / 1000.0;
        let (co, si) = (angle.pcos(), angle.psin());
        for u in [-70.0, 0.0, 70.0] {
            let s = self.host.column(x as f64 + u * co, z as f64 + u * si);
            if !s.ocean || !(18.0..=155.0).contains(&s.water_depth()) {
                return None;
            }
        }
        Some(Arch {
            x,
            z,
            half_span: 58 + bound(h >> 42, 19) as i32,
            half_width: 13 + bound(h >> 53, 7) as i32,
            rise: 50 + bound(h >> 22, 25) as i32,
            co,
            si,
            salt: h,
        })
    }

    /// The sea stack of `r` in 128-block cell (gx, gz), if any.
    pub fn stack(&self, r: &Site, gx: i32, gz: i32) -> Option<Stack> {
        self.stacks.get_or_compute((key(gx, gz), key(r.x, r.z)), || self.stack_site(r, gx, gz))
    }

    fn stack_site(&self, r: &Site, gx: i32, gz: i32) -> Option<Stack> {
        let h = mix(
            r.salt
                ^ 0x53_5441_434B
                ^ mix((gx as i64).wrapping_mul(1297) as u64)
                ^ mix((gz as i64).wrapping_mul(7879) as u64),
        );
        if bound(h, 100) > 48 {
            return None;
        }
        let x = gx * STACK_GRID + 30 + bound(h >> 10, 68) as i32;
        let z = gz * STACK_GRID + 30 + bound(h >> 29, 68) as i32;
        if RegionLayout::radial(r, x, z) >= 0.84 {
            return None;
        }
        let s = self.host.column(x as f64, z as f64);
        if !s.ocean || !(12.0..=145.0).contains(&s.water_depth()) {
            return None;
        }
        // Keep 120 blocks clear of every arch round the stack.
        for ax in cell(x - 250, ARCH_GRID)..=cell(x + 250, ARCH_GRID) {
            for az in cell(z - 250, ARCH_GRID)..=cell(z + 250, ARCH_GRID) {
                let Some(a) = self.arch(r, ax, az) else { continue };
                let (u, w) = a.frame(x, z);
                if u.abs() < (a.half_span + 120) as f64 && w.abs() < (a.half_width + 120) as f64 {
                    return None;
                }
            }
        }
        Some(Stack {
            x,
            z,
            radius: 16 + bound(h >> 41, 15) as i32,
            height: 40 + bound(h >> 49, 61) as i32,
            salt: h,
        })
    }

    /// This region's sea floor block under (x, z): its own rework of the plain
    /// geography (the sea has no rivers).
    fn sea_floor(&self, r: &Site, x: i32, z: i32) -> i32 {
        let s = self.host.column(x as f64, z as f64);
        let y = if (s.surface_y - SEA_LEVEL as f64).abs() > 150.0 {
            s.surface_y
        } else {
            self.profile(r, s.surface_y, 0.0, x, z).height
        };
        y.ceil() as i32 - 1
    }

    /// Every stack and arch run over column (x, z), with its province:
    /// `(bottom, top)`, inclusive, with `None` for a bottom on the sea floor.
    fn rock(&self, x: i32, z: i32, mut each: impl FnMut(&Site, Option<i32>, i32)) {
        let Some(r) = self.region(x, z) else { return };
        let sea = SEA_LEVEL;
        for gx in cell(x - 45, STACK_GRID)..=cell(x + 45, STACK_GRID) {
            for gz in cell(z - 45, STACK_GRID)..=cell(z + 45, STACK_GRID) {
                let Some(s) = self.stack(&r, gx, gz) else { continue };
                let (dx, dz) = ((x - s.x) as f64, (z - s.z) as f64);
                let a = dz.patan2(dx);
                let radius = s.radius as f64 * (1.0 + 0.12 * (a * 5.0 + (s.salt as i64 % 31) as f64).psin());
                let q = dx.phypot(dz) / radius;
                if q >= 1.0 {
                    continue;
                }
                let joint = mix(
                    s.salt
                        ^ mix((cell(x, 6) as i64).wrapping_mul(3329) as u64)
                        ^ mix((cell(z, 6) as i64).wrapping_mul(7927) as u64),
                );
                let top = sea + (s.height as f64 * (0.58 + 0.42 * (1.0 - q * q).sqrt())) as i32 + bound(joint, 8) as i32;
                each(&r, None, top);
            }
        }
        for gx in cell(x - 100, ARCH_GRID)..=cell(x + 100, ARCH_GRID) {
            for gz in cell(z - 100, ARCH_GRID)..=cell(z + 100, ARCH_GRID) {
                let Some(a) = self.arch(&r, gx, gz) else { continue };
                let (u, w) = a.frame(x, z);
                let t = u / a.half_span as f64;
                let width = a.half_width as f64 * (1.0 + 0.08 * (u / 13.0).psin());
                if t.abs() >= 1.0 || w.abs() > width {
                    continue;
                }
                let soffit = sea + 5 + (a.rise as f64 * (1.0 - t * t).max(0.0).sqrt()) as i32;
                let joint = mix(
                    a.salt
                        ^ mix((cell(x, 5) as i64).wrapping_mul(3329) as u64)
                        ^ mix((cell(z, 5) as i64).wrapping_mul(7927) as u64),
                );
                let top = soffit + 13 + (6.0 * (1.0 - w.abs() / width)) as i32 + bound(joint, 5) as i32;
                // The outer ends of the span are legs down to the sea floor.
                each(&r, if t.abs() > 0.88 { None } else { Some(soffit) }, top);
            }
        }
    }
}

const BASALT_BLOCK: &str = "minecraft:basalt[axis=y]";
const BLACKSTONE: &str = "minecraft:blackstone";
const SPRUCE_LOG_X: &str = "minecraft:spruce_log[axis=x]";
const SPRUCE_LOG_Z: &str = "minecraft:spruce_log[axis=z]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[BASALT_BLOCK, BLACKSTONE, SPRUCE_LOG_X, SPRUCE_LOG_Z];

// ---- shore scenes -----------------------------------------------------------------

impl StormCoast {
    /// A column as a shore scene sees it: the river-carved ground under this
    /// coast's reshape; dry ground only where the coast owns it and no arch
    /// or stack stands.
    fn margin_column(&self, x: i32, z: i32) -> Column {
        let s = self.reshape(carved(&self.host, &self.drainage, x, z), x, z);
        if s.water_depth() > 0.0 {
            return Column { ground: None, water: s.water_y.map(|w| w.floor() as i32) };
        }
        if s.ocean() || !self.owns(x, z) {
            return Column::NONE;
        }
        let mut rock = false;
        self.rock(x, z, |_, _, _| rock = true);
        Column { ground: (!rock).then(|| floor_top(&s) - 1), water: None }
    }

    /// The shore scene of chunk (cx, cz), if any.
    pub fn scene(&self, cx: i32, cz: i32) -> Option<Scene> {
        self.scenes.get_or_compute(key(cx, cz), || {
            margin::plan(
                self.seed,
                cx,
                cz,
                |x, z| self.margin_column(x, z),
                |_, _, _, pick| {
                    Some(if pick < 35 {
                        Shape::Log { x: SPRUCE_LOG_X, z: SPRUCE_LOG_Z }
                    } else if pick < 75 {
                        Shape::Rocks(BASALT_BLOCK)
                    } else {
                        Shape::Rocks(BLACKSTONE)
                    })
                },
                // The coast's only other decoration caps arches and stacks,
                // whose columns are not ground here.
                |_, _, _, _, _| true,
            )
        })
    }
}

impl super::Features for StormCoast {
    /// Sea stacks and sea arches (the Java `details` basalt runs).
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let mut floor = None;
        self.rock(x, z, |r, bottom, top| {
            let from = bottom.unwrap_or_else(|| *floor.get_or_insert_with(|| self.sea_floor(r, x, z)) - 3);
            if top >= from {
                out.push((from, top));
            }
        });
    }

    /// One basalt block on each arch and stack top, over the surface rules'
    /// gravel beach cap, and the shore scenes.
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if self.region(x, z).is_none() {
            return;
        }
        self.rock(x, z, |_, _, top| {
            if top > floor {
                out.push(Band { from: top, to: top, block: BASALT_BLOCK });
            }
        });
        if let Some(scene) = self.scene(x.div_euclid(16), z.div_euclid(16)) {
            scene.details(x, z, floor, out);
        }
    }
}
