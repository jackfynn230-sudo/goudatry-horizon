//! Grand Canyon: an inland drainage province with one trunk gorge, joining
//! tributaries and resistant benches (Java `EpicGrandCanyon`).
//!
//! Provinces sit on a 12,288-block grid, three in four cells, on dry plateau
//! land between Y 739 and 1,124 (old Y 135 and 520). Each is an ellipse 7 km by 4.6 km along a seeded
//! axis: a meandering trunk river 7 blocks under its banks, four tributaries
//! whose beds rise away from their confluences, stepped walls up to a plateau
//! about 285 blocks above the river, and three flat-capped buttes on the
//! benches. The rim fades into the land over the outer 18%.
//!
//! The canyon has no solids or voids: its gorge, benches and buttes are all
//! column height. Its decoration (`details`, Java `details`) sits on dry ground
//! inside the faded rim: a dead bush on one column in 149; a 2-3 block cactus
//! in a quarter of the 32-block cells, on a level bench at least 110 blocks
//! from the water course and alone in its column; and small scrub oaks in 47%
//! of the 64-block cells, on benches and plateau at least 200 blocks from the
//! water: a 2-block log under a leaf mound of radius 2.
//!
//! **River-margin scenes** (Java `EpicWetMarginScenes`, the shared engine in
//! [`margin`], which the Storm Coast uses too). A chunk gets one scene try in
//! 28%, rooted 5-10 blocks into it along both axes. In the canyon the root
//! must be dry owned ground within 7 blocks of the river level, with its four
//! neighbours within 2 blocks of it, and river water within 4 blocks
//! (diamond, radius 5 at the corners) whose surface is within 2 blocks of the
//! root. Then 55% of scenes are gravel bars (a 21-column disc of radius
//! sqrt(5), one block high, a sixth of the outer columns skipped, each column
//! within 1 block of the root), and the rest an oak log 3-6 blocks long lying
//! along x or z on level ground. Every column of a scene must be dry owned
//! ground clear of the canyon's other decoration, or the scene is dropped.
//! The Java azalea-crowned "tree" variant needed fertile soil, which the
//! canyon (red sand over strata) never has, so it is left out, and so is the
//! Java soil check (sand, gravel or grass), which the region surface would
//! always fail. The canyon's ground and water come from its own profile: an
//! owned column is entirely the canyon's, river included.

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::{bound, cell, dry, key, smooth, wet, Band};
use margin::{Column, Scene, Shape};

pub const GRID: i32 = 12_288;
/// `strata`: layered terracotta and sandstone walls under red sand;
/// `river`: the gorge's river bed (gravel).
pub const MATERIALS: &[&str] = &["strata", "river"];

#[derive(Clone, Copy, Debug)]
pub struct Province {
    pub x: i32,
    pub z: i32,
    pub base: i32,
    pub angle: f64,
    pub salt: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub province: Province,
    pub fade: f64,
    pub distance: f64,
    pub river_y: i32,
    pub height: f64,
    pub wet: bool,
}

pub struct GrandCanyon {
    seed: u64,
    host: Geography,
    sites: Memo<(i32, i32), Option<Province>>,
    /// River-margin scenes by chunk.
    scenes: Memo<(i32, i32), Option<Scene>>,
}

impl GrandCanyon {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, sites: Memo::new(512), scenes: Memo::new(1024) }
    }

    pub fn province(&self, gx: i32, gz: i32) -> Option<Province> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Province> {
        let h = mix(
            self.seed
                ^ 0x4752_414E_4443_414E
                ^ mix((gx as i64).wrapping_mul(293_471) as u64)
                ^ mix((gz as i64).wrapping_mul(710_233) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 4300 + bound(h, 3688);
        let zz = gz as i64 * GRID as i64 + 4300 + bound(mix(h), 3688);
        if bound(h >> 12, 100) >= 75 || xx.abs() >= 29_980_000 || zz.abs() >= 29_980_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.surface_y <= yf(135.0) || centre.surface_y >= yf(520.0) {
            return None;
        }
        let angle = bound(h >> 19, 6283) as f64 / 1000.0;
        let (co, si) = (angle.pcos(), angle.psin());
        let mut u = -3300;
        while u <= 3300 {
            let mut w = -1800;
            while w <= 1800 {
                let px = x + (u as f64 * co - w as f64 * si) as i32;
                let pz = z + (u as f64 * si + w as f64 * co) as i32;
                let s = self.host.column(px as f64, pz as f64);
                if s.ocean || s.surface_y < yf(112.0) || s.surface_y > yf(740.0) {
                    return None;
                }
                w += 900;
            }
            u += 1100;
        }
        Some(Province { x, z, base: centre.surface_y.clamp(yf(170.0), yf(340.0)) as i32, angle, salt: h })
    }

    pub fn at(&self, x: i32, z: i32) -> Option<Province> {
        self.province(cell(x, GRID), cell(z, GRID))
    }

    /// Trunk river centre line, across the province axis, at `u` along it.
    pub fn centre(angle: f64, u: f64) -> f64 {
        210.0 * (u / 910.0 + angle).psin() + 70.0 * (u / 330.0 + angle * 0.7).psin()
    }

    /// Trunk river water height: one block lower every 250 blocks downstream (+u).
    pub fn river_level(base: i32, u: f64) -> f64 {
        base as f64 + 10.0 - u * 0.004
    }

    pub fn trunk_width(angle: f64, u: f64) -> f64 {
        42.0 + 9.0 * (u / 450.0 + angle).psin()
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let p = self.at(x, z)?;
        let (dx, dz) = ((x - p.x) as f64, (z - p.z) as f64);
        let (co, si) = (p.angle.pcos(), p.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let q = (u / 3500.0).phypot(w / 2300.0);
        if q >= 1.0 {
            return None;
        }
        let fade = smooth((1.0 - q) / 0.18);
        let main = (w - Self::centre(p.angle, u)).abs();
        let mut distance = main;
        let mut river = Self::river_level(p.base, u);
        let bed = river - 7.0;
        let mut width = Self::trunk_width(p.angle, u);
        let plateau = p.base as f64 + 285.0 + 18.0 * (u / 730.0).psin() + 9.0 * (w / 410.0).pcos();
        let mut height = valley(main, width, bed, plateau, x, z, p.salt);
        // Each tributary meets the exact trunk centre at its mouth; its bed rises
        // away from that confluence, and every branch carves the same plateau.
        for i in 0..4 {
            let join = -1900.0 + i as f64 * 1200.0;
            let sign = if i & 1 == 0 { 1.0 } else { -1.0 };
            let reach = sign * (w - Self::centre(p.angle, join));
            if !(0.0..=1700.0).contains(&reach) {
                continue;
            }
            let branch_u = join + sign * 0.42 * reach + 65.0 * (reach / 330.0).psin() * smooth(reach / 180.0);
            let d = (u - branch_u).abs() / 1.10;
            let branch_bed = p.base as f64 + 10.0 - join * 0.004 - 7.0 + 55.0 * (reach / 1700.0).ppow(1.4);
            let branch_width = 15.0 + reach * 0.008;
            let h = valley(d, branch_width, branch_bed, plateau, x, z, p.salt.wrapping_add(i as u64 * 131));
            if h < height {
                height = h;
                distance = d;
                river = branch_bed + 7.0;
                width = branch_width;
            }
        }
        // Resistant buttes on the middle benches, clear of the main water course:
        // broad bases tapering into small layered flat caps.
        for i in 0..3 {
            let bu = -1400.0 + i as f64 * 1350.0;
            let side = if i & 1 == 0 { 1.0 } else { -1.0 };
            let bw = Self::centre(p.angle, bu) + side * (650.0 + 70.0 * i as f64);
            let r = ((u - bu) / 1.2).phypot(w - bw);
            let prominence = smooth((190.0 - r) / 75.0);
            if main > 220.0 && distance > 120.0 {
                height = height.max(bed + (plateau - bed - 32.0) * prominence);
            }
        }
        let wet = distance < width && height < river;
        Some(Profile { province: p, fade, distance, river_y: river.floor() as i32, height, wet })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let y = s.floor_y + (p.height - s.floor_y) * p.fade;
        if p.fade < 0.98 {
            return dry(&s, y);
        }
        if p.wet {
            wet(&s, y, p.river_y as f64, 1.0, false, 0.4, 0.7)
        } else {
            dry(&s, y)
        }
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.profile(x, z).is_some_and(|p| p.fade > 0.98)
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || !self.owns(x, z) {
            return None;
        }
        Some(if s.water_depth() > 0.0 { 1 } else { 0 })
    }
}

fn valley(distance: f64, width: f64, bed: f64, plateau: f64, x: i32, z: i32, salt: u64) -> f64 {
    if distance < width {
        return bed + (distance / width).powi(2) * 2.0;
    }
    let (x, z) = (x as f64, z as f64);
    let flutes = 24.0
        * (x / 61.0 + (salt % 97) as f64).psin()
        * (z / 83.0 + (salt % 173) as f64).pcos()
        * smooth((distance - width) / 80.0);
    let t = ((distance + flutes - width) / (950.0 + 70.0 * (x / 370.0 + z / 510.0).psin())).clamp(0.0, 1.0);
    let rise = (plateau - bed - 9.0).max(0.0) * t.ppow(0.64);
    // Sloping scree alternates with resistant near-vertical risers; the first dry
    // bench stands clear of the bed + 7 water.
    let step = (rise / 52.0).floor() * 52.0;
    let within = rise - step;
    bed + 9.0 + step + within * 0.10 + 46.8 * smooth((within - 50.0) / 2.0)
}

const DEAD_BUSH: &str = "minecraft:dead_bush";
const CACTUS: &str = "minecraft:cactus";
const OAK_LOG: &str = "minecraft:oak_log[axis=y]";
const OAK_LEAVES: &str = "minecraft:oak_leaves[persistent=true]";
const GRAVEL: &str = "minecraft:gravel";
const OAK_LOG_X: &str = "minecraft:oak_log[axis=x]";
const OAK_LOG_Z: &str = "minecraft:oak_log[axis=z]";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[DEAD_BUSH, CACTUS, OAK_LOG, OAK_LEAVES, GRAVEL, OAK_LOG_X, OAK_LOG_Z];

/// The top solid block of ground at height `h` (`density::floor_top` - 1).
fn top(h: f64) -> i32 {
    h.ceil() as i32 - 1
}

/// Adds `from..=to` of `block` when the run is not empty.
fn band(out: &mut Vec<Band>, from: i32, to: i32, block: &'static str) {
    if to >= from {
        out.push(Band { from, to, block });
    }
}

impl GrandCanyon {
    /// Dead bushes, cacti on level benches and small plateau scrub on a dry,
    /// owned column (Java `details`).
    fn scatter(&self, p: &Profile, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let salt = p.province.salt;
        let start = out.len();
        let h = mix(salt ^ (x as i64).wrapping_mul(73_856_093) as u64 ^ (z as i64).wrapping_mul(19_349_663) as u64);
        if bound(h, 149) == 0 {
            band(out, floor + 1, floor + 1, DEAD_BUSH);
        }
        // One cactus in a quarter of the 32-block cells, on a level bench away
        // from the water course; it stands alone in its column.
        let (gx, gz) = (cell(x, 32), cell(z, 32));
        let c = mix(salt ^ mix((gx as i64).wrapping_mul(3911) as u64) ^ mix((gz as i64).wrapping_mul(7129) as u64));
        if bound(c, 100) < 25
            && x == gx * 32 + 8 + bound(c >> 12, 16) as i32
            && z == gz * 32 + 8 + bound(c >> 31, 16) as i32
            && p.distance > 110.0
        {
            let level = |o: Option<Profile>| o.is_some_and(|o| (o.height - p.height).abs() < 1.0);
            if level(self.profile(x + 2, z)) && level(self.profile(x, z + 2)) {
                out.truncate(start);
                band(out, floor + 1, floor + 2 + bound(c >> 44, 2) as i32, CACTUS);
                return;
            }
        }
        // Small, discontinuous plateau scrub; never in the river corridor.
        for a in cell(x - 3, 64)..=cell(x + 3, 64) {
            for b in cell(z - 3, 64)..=cell(z + 3, 64) {
                let q = mix(salt ^ mix((a as i64).wrapping_mul(1297) as u64) ^ mix((b as i64).wrapping_mul(7879) as u64));
                if bound(q, 100) > 46 {
                    continue;
                }
                let tx = a * 64 + 12 + bound(q >> 9, 40) as i32;
                let tz = b * 64 + 12 + bound(q >> 25, 40) as i32;
                let (dx, dz) = (x - tx, z - tz);
                if dx * dx + dz * dz > 8 {
                    continue;
                }
                let Some(root) = self.profile(tx, tz) else { continue };
                if root.fade < 0.98 || root.wet || root.distance < 200.0 {
                    continue;
                }
                let y = top(root.height);
                if (floor - y).abs() > 1 {
                    continue;
                }
                if dx == 0 && dz == 0 {
                    band(out, y + 1, y + 2, OAK_LOG);
                } else {
                    band(out, (floor + 1).max(y + 1), y + 2, OAK_LEAVES);
                }
            }
        }
    }

    /// An owned column as a scene sees it: its top block when dry, its river
    /// level when under water (the canyon's reshape, Java's `wet` depth test).
    fn margin_column(&self, x: i32, z: i32) -> Column {
        match self.profile(x, z) {
            Some(p) if p.fade >= 0.98 => {
                if p.wet && p.river_y as f64 > p.height.floor() {
                    Column { ground: None, water: Some(p.river_y) }
                } else {
                    Column { ground: Some(top(p.height)), water: None }
                }
            }
            _ => Column::NONE,
        }
    }

    /// The river-margin scene of chunk (cx, cz), if any.
    pub fn scene(&self, cx: i32, cz: i32) -> Option<Scene> {
        self.scenes.get_or_compute(key(cx, cz), || {
            margin::plan(
                self.seed,
                cx,
                cz,
                |x, z| self.margin_column(x, z),
                |x, z, floor, pick| {
                    let p = self.profile(x, z)?;
                    if (floor - p.river_y).abs() > 7 {
                        return None;
                    }
                    Some(if pick < 55 { Shape::Bar(GRAVEL) } else { Shape::Log { x: OAK_LOG_X, z: OAK_LOG_Z } })
                },
                |x, z, floor, from, to| {
                    let Some(p) = self.profile(x, z) else { return true };
                    if p.wet {
                        return true;
                    }
                    let mut others = Vec::new();
                    self.scatter(&p, x, z, floor, &mut others);
                    margin::clear(&others, from, to)
                },
            )
        })
    }
}

impl super::Features for GrandCanyon {
    /// Dead bushes, cacti on level benches and small plateau scrub on dry
    /// ground inside the faded rim (Java `details`), and the river-margin
    /// scenes.
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(p) = self.profile(x, z) else { return };
        if p.fade < 0.98 {
            return;
        }
        if !p.wet {
            self.scatter(&p, x, z, floor, out);
        }
        if let Some(scene) = self.scene(x.div_euclid(16), z.div_euclid(16)) {
            scene.details(x, z, floor, out);
        }
    }
}

/// Java `EpicWetMarginScenes`: small natural scenes by the water, one try per
/// chunk, shared by the Grand Canyon and the Storm Coast. A region supplies
/// its columns (dry ground it owns, and water surfaces), picks a shape for
/// the root, and says whether its own decoration leaves a run clear; the
/// geometry, odds and checks are the Java ones.
///
/// - One chunk in four (28%) tries a scene, rooted at 5-10 blocks into the
///   chunk along both axes (all of it stays inside the chunk).
/// - The root must be dry ground with its four neighbours within 2 blocks of
///   it, and water within 4 blocks of it (a diamond with radius 5 at the
///   corners) whose surface is within 2 blocks of the root.
/// - Shapes: a log 3-6 blocks long one block over level ground along x or z;
///   a bar (the 21 columns within sqrt(5)) or rocks (the 13 within 2), one
///   block high (rocks: two in the middle five), each column within 1 block
///   of the root, a sixth of the outer columns left out.
/// - Every column must be ground the region owns, and every run clear of the
///   region's other decoration, or the whole scene is dropped.
///
/// A scene's runs are placed only on a column whose top block is still the
/// planned one, so a later region's change never leaves one floating.
pub(crate) mod margin {
    use std::cell::Cell;

    use super::super::super::noise::mix;
    use super::super::fungal::wmul;
    use super::super::{bound, Band};

    /// Most runs a scene has (a bar).
    const MAX: usize = 21;
    /// Scene lookups reach this far from the root.
    const REACH: i32 = 4;
    const SPAN: usize = (2 * REACH + 1) as usize;

    /// A column as a scene sees it: the top block of dry ground the region
    /// owns, and the surface level of water over it (Java `visibleTopY`).
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Column {
        pub ground: Option<i32>,
        pub water: Option<i32>,
    }

    impl Column {
        pub const NONE: Column = Column { ground: None, water: None };
    }

    /// A scene's shape and blocks.
    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Shape {
        /// A log lying along x or z, with the block for each axis.
        Log { x: &'static str, z: &'static str },
        Bar(&'static str),
        Rocks(&'static str),
    }

    /// `from..=to` of `block` over column (x, z), whose top block is `ground`.
    #[derive(Clone, Copy, Debug)]
    struct Run {
        x: i32,
        z: i32,
        ground: i32,
        from: i32,
        to: i32,
        block: &'static str,
    }

    impl Run {
        const EMPTY: Run = Run { x: 0, z: 0, ground: 0, from: 0, to: -1, block: "" };
    }

    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Scene {
        runs: [Run; MAX],
        len: usize,
    }

    impl Scene {
        fn push(&mut self, run: Run) -> Option<()> {
            *self.runs.get_mut(self.len)? = run;
            self.len += 1;
            Some(())
        }

        /// The scene's bands over column (x, z), whose top block is `floor`.
        pub(crate) fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
            for r in &self.runs[..self.len] {
                if r.x == x && r.z == z && r.ground == floor {
                    out.push(Band { from: r.from, to: r.to, block: r.block });
                }
            }
        }
    }

    /// Whether no band of `others` meets `from..=to`.
    pub(crate) fn clear(others: &[Band], from: i32, to: i32) -> bool {
        !others.iter().any(|b| b.from <= to && b.to >= from)
    }

    /// The columns round a root, each looked up once.
    struct Window<F> {
        x: i32,
        z: i32,
        get: F,
        cache: [Cell<Option<Column>>; SPAN * SPAN],
    }

    impl<F: Fn(i32, i32) -> Column> Window<F> {
        fn at(&self, x: i32, z: i32) -> Column {
            let (i, k) = (x - self.x + REACH, z - self.z + REACH);
            if !(0..SPAN as i32).contains(&i) || !(0..SPAN as i32).contains(&k) {
                return (self.get)(x, z);
            }
            let slot = &self.cache[i as usize * SPAN + k as usize];
            if let Some(c) = slot.get() {
                return c;
            }
            let c = (self.get)(x, z);
            slot.set(Some(c));
            c
        }

        fn ground(&self, x: i32, z: i32) -> Option<i32> {
            self.at(x, z).ground
        }
    }

    /// The scene of chunk (cx, cz), if it gets one. `column` reads the
    /// region's columns; `choose` gets the root and its top block and a
    /// percentile, and picks a shape or refuses; `clear` says whether
    /// `from..=to` over column (x, z) with top block `floor` misses the
    /// region's other decoration.
    pub(crate) fn plan(
        seed: u64,
        cx: i32,
        cz: i32,
        column: impl Fn(i32, i32) -> Column,
        choose: impl FnOnce(i32, i32, i32, i64) -> Option<Shape>,
        clear: impl Fn(i32, i32, i32, i32, i32) -> bool,
    ) -> Option<Scene> {
        let h = mix(seed ^ 0x5343_454E_4553_3139 ^ mix(wmul(cx, 3329)) ^ mix(wmul(cz, 7927)));
        if bound(h, 100) >= 28 {
            return None;
        }
        let x = cx * 16 + 5 + bound(mix(h ^ 11), 6) as i32;
        let z = cz * 16 + 5 + bound(mix(h ^ 23), 6) as i32;
        let w = Window { x, z, get: column, cache: std::array::from_fn(|_| Cell::new(None)) };
        let floor = w.ground(x, z)?;
        let shape = choose(x, z, floor, bound(mix(h ^ 37), 100))?;
        // Gentle: the four neighbours within 2 blocks.
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if w.ground(x + dx, z + dz).is_none_or(|g| (g - floor).abs() > 2) {
                return None;
            }
        }
        if !near_water(&w, x, z, floor) {
            return None;
        }
        let scene = geometry(&w, h, x, z, floor, shape)?;
        scene.runs[..scene.len].iter().all(|r| clear(r.x, r.z, r.ground, r.from, r.to)).then_some(scene)
    }

    /// Java `nearWater(x, floor, z, 4)`.
    fn near_water<F: Fn(i32, i32) -> Column>(w: &Window<F>, x: i32, z: i32, floor: i32) -> bool {
        for dx in -REACH..=REACH {
            for dz in -REACH..=REACH {
                if dx.abs() + dz.abs() > REACH + 1 {
                    continue;
                }
                if w.at(x + dx, z + dz).water.is_some_and(|level| (level - floor).abs() <= 2) {
                    return true;
                }
            }
        }
        false
    }

    /// Java `geometry` for the log, bar and rocks shapes.
    fn geometry<F: Fn(i32, i32) -> Column>(
        w: &Window<F>,
        h: u64,
        x: i32,
        z: i32,
        floor: i32,
        shape: Shape,
    ) -> Option<Scene> {
        let mut scene = Scene { runs: [Run::EMPTY; MAX], len: 0 };
        let along_x = bound(mix(h ^ 71), 2) == 0;
        match shape {
            Shape::Log { x: block_x, z: block_z } => {
                let length = 3 + bound(mix(h ^ 61), 4) as i32;
                let block = if along_x { block_x } else { block_z };
                for i in -2..length - 2 {
                    let (xx, zz) = if along_x { (x + i, z) } else { (x, z + i) };
                    if w.ground(xx, zz)? != floor {
                        return None;
                    }
                    scene.push(Run { x: xx, z: zz, ground: floor, from: floor + 1, to: floor + 1, block })?;
                }
            }
            Shape::Bar(block) | Shape::Rocks(block) => {
                let bar = matches!(shape, Shape::Bar(_));
                for dx in -2..=2_i32 {
                    for dz in -2..=2_i32 {
                        let include = if bar { dx * dx + dz * dz <= 5 } else { dx * dx + dz * dz <= 4 };
                        let skip = dx.abs() + dz.abs() > 1
                            && bound(mix(h ^ wmul(dx, 71_933) ^ wmul(dz, 39_317)), 6) == 0;
                        if !include || skip {
                            continue;
                        }
                        let g = w.ground(x + dx, z + dz)?;
                        if (g - floor).abs() > 1 {
                            return None;
                        }
                        let height = if !bar && dx.abs() + dz.abs() < 2 { 2 } else { 1 };
                        scene.push(Run { x: x + dx, z: z + dz, ground: g, from: g + 1, to: g + height, block })?;
                    }
                }
            }
        }
        (scene.len > 0).then_some(scene)
    }
}
