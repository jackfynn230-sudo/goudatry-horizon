//! Submarine trunk canyons with tributaries and stepped shoulders (Java
//! `EpicSubmarineTerrain`), and the terrace caves along them (the layout of
//! Java `EpicOceanCaverns`). Sizes are in `super`'s docs.
//!
//! **Speed.** A canyon reaches at most 4,200 blocks from its centre, which lies
//! 2,048 to 4,095 blocks into its 6,144-block cell, so a column only ever sees
//! the 3 by 3 cells round its own. Each thread keeps its last such window of
//! nine canyons (a cache only), so a column in the same cell as the previous one
//! costs one thread-local look and nine bounding checks; a new cell costs nine
//! lookups in a process-wide memo, and a canyon not built yet seven plain
//! sea-floor samples and three temperatures.
//!
//! **No recursion.** A canyon is planned on the geography's plain sea floor
//! ([`Canyons::plain`]), never on `Geography::column`, whose sea floor runs
//! this very reshape.

use std::cell::RefCell;
use std::sync::OnceLock;

use super::super::super::climate::Climate;
use super::super::super::fmath::Portable;
use super::super::super::geography::{Geography, MIN_Y, SEA_LEVEL};
use super::super::super::landforms::bound;
use super::super::super::memo::Memo;
use super::super::super::noise::{clamp01, field, field01, mix, ramp, salt, smooth};
use super::{LOWEST, SEA};

/// Size of one canyon cell in blocks (Java `EpicSubmarineTerrain.GRID`).
pub const GRID: i32 = 6144;
/// A canyon touches no column further than this from its centre, on either axis.
const REACH: i64 = 4200;
const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// Mirrors of `geography`'s private sea-floor constants, for [`Canyons::plain`].
/// Keep them in step with `Geography::ocean` (or replace `plain` with a public
/// plain-floor function there).
mod plain {
    /// `geography::COAST`.
    pub const COAST: f64 = 0.090;
    pub const BATHYMETRY: u64 = 0x4C41_D3D9_B2;
    pub const TRENCH_AXIS: u64 = 0x9EA7_4AC3_4B;
    pub const TRENCH_PROVINCE: u64 = 0x54B8_7B12_7A;
}

/// Whether (x, z) is open sea: the geography's continental test, without its
/// column (no sea-floor reshape).
pub fn ocean(geo: &Geography, x: f64, z: f64) -> bool {
    geo.continentalness(x, z) < plain::COAST
}

/// One tributary: a straight reach from its head (`b`) to its join, in the
/// canyon frame.
#[derive(Clone, Copy, Debug)]
struct Join {
    bx: f64,
    by: f64,
    sx: f64,
    sy: f64,
    len2: f64,
    /// The trunk's floor at the join.
    route: f64,
}

/// One terrace cave along a canyon wall.
#[derive(Clone, Copy, Debug)]
pub struct Cave {
    /// Along the canyon, from its centre.
    pub u: f64,
    /// 1 or -1: which wall.
    pub side: f64,
    pub length: f64,
    pub height: i32,
    /// Lined with crystal (Java: every cave but the middle one).
    pub crystal: bool,
    pub x: i32,
    pub z: i32,
}

/// One submarine canyon (Java `EpicSubmarineTerrain.Province`).
#[derive(Clone, Copy, Debug)]
pub struct Province {
    /// Its grid cell.
    pub gx: i32,
    pub gz: i32,
    pub x: i32,
    pub z: i32,
    pub angle: f64,
    co: f64,
    si: f64,
    pub half_length: f64,
    pub half_width: f64,
    pub head_y: i32,
    drop: f64,
    phase: f64,
    joins: [Join; 3],
    pub caves: [Cave; 3],
}

impl Province {
    /// The canyon's sideways meander at `u` along it.
    pub fn bend(&self, u: f64) -> f64 {
        let s = u / self.half_length;
        130.0 * (s * 3.1 + self.phase).psin() + 55.0 * (s * 6.8 + self.phase * 0.7).psin()
    }

    /// The trunk's floor at `u` along it.
    pub fn route(&self, u: f64) -> f64 {
        self.head_y as f64 - self.drop * ((u / self.half_length + 1.0) * 0.5).clamp(0.0, 1.0)
    }

    /// (x, z) in the canyon frame: along and across.
    pub fn frame(&self, x: f64, z: f64) -> (f64, f64) {
        let (dx, dz) = (x - self.x as f64, z - self.z as f64);
        (dx * self.co + dz * self.si, -dx * self.si + dz * self.co)
    }

    /// The block at (u, v) in the canyon frame.
    pub fn world(&self, u: f64, v: f64) -> (i32, i32) {
        (self.x + round(u * self.co - v * self.si), self.z + round(u * self.si + v * self.co))
    }

    fn holds(&self, x: f64, z: f64) -> bool {
        let (ix, iz) = (x.floor() as i64, z.floor() as i64);
        (ix - self.x as i64).abs() < REACH && (iz - self.z as i64).abs() < REACH
    }

    /// The floor this canyon and its tributaries carve out of `background` at
    /// (x, z) (Java `shape`, one province).
    fn carve(&self, background: f64, x: f64, z: f64) -> f64 {
        let (u, v) = self.frame(x, z);
        // Trunk and tributaries all lie within |u| < half length, and within
        // 185 + 1,330 + 166 blocks of the axis.
        if u.abs() >= self.half_length || v.abs() > 1_800.0 {
            return background;
        }
        let hw = self.half_width;
        let fade = 1.0 - ramp(u.abs() / self.half_length, 0.86, 1.0);
        let mut floor = carve(background, self.route(u), v - self.bend(u), hw, fade, self.head_y);
        for j in &self.joins {
            let t = (((u - j.bx) * j.sx + (v - j.by) * j.sy) / j.len2).clamp(0.0, 1.0);
            let (du, dv) = (u - (j.bx + t * j.sx), v - (j.by + t * j.sy));
            let dist = (du * du + dv * dv).sqrt();
            let route = j.route + 175.0 * (1.0 - t);
            floor = floor.min(carve(background, route, dist, hw * 0.55, ramp(t, 0.0, 0.12), self.head_y));
        }
        floor
    }

    /// Every terrace cave holding (u, v): `f(cave, from, to)`, `to` exclusive
    /// (Java `EpicOceanCaverns.raw`).
    pub fn caves_at(&self, u: f64, v: f64, mut f: impl FnMut(usize, i32, i32)) {
        // A cave lies within 0.66 + 1.12 half widths of the axis, which
        // meanders at most 185 blocks.
        if v.abs() >= 185.0 + 1.78 * self.half_width || !self.caves.iter().any(|c| (u - c.u).abs() < c.length) {
            return;
        }
        let across = v - self.bend(u);
        for (i, c) in self.caves.iter().enumerate() {
            if let Some((from, to)) = self.cave_run(c, u, across) {
                f(i, from, to);
            }
        }
    }

    /// One cave's run at (u, v), `to` exclusive.
    pub fn cave_at(&self, i: usize, u: f64, v: f64) -> Option<(i32, i32)> {
        let c = &self.caves[i];
        if (u - c.u).abs() >= c.length {
            return None;
        }
        self.cave_run(c, u, v - self.bend(u))
    }

    /// `across` is the distance from the canyon's axis.
    fn cave_run(&self, c: &Cave, u: f64, across: f64) -> Option<(i32, i32)> {
        let du = (u - c.u) / c.length;
        let dv = (across - c.side * self.half_width * 0.66) / (self.half_width * 1.12);
        let q = du * du + dv * dv;
        if q >= 1.0 {
            return None;
        }
        let centre = self.route(u) + 60.0 + 4.0 * (du * 3.1).psin();
        let half = (c.height as f64 * (1.0 - q).sqrt()).floor() as i32;
        if half < 3 {
            return None;
        }
        let from = (MIN_Y + 72).max(centre.floor() as i32 - half);
        let to = (SEA_LEVEL - 8).min(centre.floor() as i32 + half + 1);
        (to > from).then_some((from, to))
    }
}

/// Java `Math.round` on a double.
#[inline]
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Java `stepped`: 44-block steps, flat ledges with steep risers.
fn stepped(y: f64, offset: i32) -> f64 {
    let q = (y - offset as f64) / 44.0;
    let cell = q.floor();
    offset as f64 + 44.0 * (cell + ramp(q - cell, 0.70, 1.0))
}

/// Java `carve`: a canyon cross-section `width` wide round `route`, terraced
/// on its shoulders, cut into `background`.
fn carve(background: f64, route: f64, distance: f64, width: f64, fade: f64, offset: i32) -> f64 {
    let r = distance.abs() / width;
    if r >= 1.0 || fade <= 0.0 {
        return background;
    }
    let raw = route + 260.0 * r.ppow(1.65);
    let terrace = raw + (stepped(raw, offset) - raw) * ramp(r, 0.20, 0.48);
    let weight = fade * (1.0 - ramp(r, 0.78, 1.0));
    background - (background - terrace).max(0.0) * weight
}

/// The last nine-cell window of canyons a thread looked at (a cache only).
#[derive(Clone, Copy)]
struct Window {
    key: (u64, i32, i32),
    provinces: [Option<Province>; 9],
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

/// Every world's canyons, by (world key, cell).
fn memo() -> &'static Memo<(u64, i32, i32), Option<Province>> {
    static PROVINCES: OnceLock<Memo<(u64, i32, i32), Option<Province>>> = OnceLock::new();
    PROVINCES.get_or_init(|| Memo::new(512))
}

/// One world's canyons: salts only.
#[derive(Clone, Copy, Debug)]
pub struct Canyons {
    seed: u64,
    key: u64,
    bathymetry: u64,
    trench_axis: u64,
    trench_province: u64,
}

impl Canyons {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            key: salt(seed, 0x4341_4E59_4F4E_5332), // "CANYONS2"
            bathymetry: salt(seed, plain::BATHYMETRY),
            trench_axis: salt(seed, plain::TRENCH_AXIS),
            trench_province: salt(seed, plain::TRENCH_PROVINCE),
        }
    }

    /// The geography's plain sea floor at (x, z) (`Geography::ocean` before
    /// the sea-floor reshape), or `None` on land.
    fn plain(&self, geo: &Geography, x: f64, z: f64) -> Option<f64> {
        let signed = geo.continentalness(x, z) - plain::COAST;
        if signed >= 0.0 {
            return None;
        }
        let offshore = smooth(clamp01(-signed * 3.2));
        let variation = field01(self.bathymetry, x, z, 2_900.0);
        let mut depth = 2.0 + 595.0 * offshore * offshore + 100.0 * offshore * offshore * variation;
        let axis = field(self.trench_axis, x, z, 8_500.0).abs();
        let province = field(self.trench_province, x, z, 12_000.0);
        let trench =
            smooth(clamp01((0.10 - axis) * 10.0)) * smooth(clamp01((province - 0.22) * 4.0)) * offshore;
        depth += 340.0 * trench * offshore;
        Some((SEA - depth).max(LOWEST))
    }

    /// The canyon of cell (gx, gz), if it has one.
    fn province(&self, geo: &Geography, climate: &Climate, gx: i32, gz: i32) -> Option<Province> {
        memo().get_or_compute((self.key, gx, gz), || self.build(geo, climate, gx, gz))
    }

    /// Java `buildProvince`, on the plain sea floor.
    fn build(&self, geo: &Geography, climate: &Climate, gx: i32, gz: i32) -> Option<Province> {
        let h = mix(self.key ^ mix((gx as i64 as u64).wrapping_mul(PHI)) ^ mix((gz as i64 as u64).wrapping_mul(MUL)));
        let px = gx as i64 * GRID as i64 + 2048 + bound(h >> 13, 2048);
        let pz = gz as i64 * GRID as i64 + 2048 + bound(h >> 29, 2048);
        if px.abs() > 29_990_000 || pz.abs() > 29_990_000 {
            return None;
        }
        let (x, z) = (px as i32, pz as i32);
        let (fx, fz) = (x as f64, z as f64);
        let floor = self.plain(geo, fx, fz)?;
        let depth = SEA - floor;
        if depth <= 135.0 || depth >= 690.0 || climate.temperature(fx, fz) < 0.53 {
            return None;
        }
        // Downslope, by the plain floor 256 blocks either side (land counts as
        // just above the sea).
        let height = |x: f64, z: f64| self.plain(geo, x, z).unwrap_or(SEA + 2.0);
        let dx = height(fx + 256.0, fz) - height(fx - 256.0, fz);
        let dz = height(fx, fz + 256.0) - height(fx, fz - 256.0);
        let angle =
            if (dx * dx + dz * dz).sqrt() < 1.0 { bound(h, 6283) as f64 / 1000.0 } else { (-dz).patan2(-dx) };
        let length = 2050 + bound(h >> 7, 950) as i32;
        let width = 185 + bound(h >> 19, 116) as i32;
        let (co, si) = (angle.pcos(), angle.psin());
        let reach = length as f64;
        let (hx, hz) = (fx - reach * co, fz - reach * si);
        let (ex, ez) = (fx + reach * co, fz + reach * si);
        // No canyon ends on land.
        let head = self.plain(geo, hx, hz)?;
        let end = self.plain(geo, ex, ez)?;
        if climate.temperature(hx, hz) < 0.48 || climate.temperature(ex, ez) < 0.48 {
            return None;
        }
        let head_y = (SEA - 90.0).min(head - 150.0).floor() as i32;
        let end_y = (MIN_Y as f64 + 100.0).max(((head_y - 220) as f64).min(end - 320.0)) as i32;
        if head_y - end_y <= 120 {
            return None;
        }
        let mut p = Province {
            gx,
            gz,
            x,
            z,
            angle,
            co,
            si,
            half_length: length as f64,
            half_width: width as f64,
            head_y,
            drop: (head_y - end_y) as f64,
            phase: bound(h >> 23, 6283) as f64 / 1000.0,
            joins: [Join { bx: 0.0, by: 0.0, sx: 1.0, sy: 0.0, len2: 1.0, route: 0.0 }; 3],
            caves: [Cave { u: 0.0, side: 1.0, length: 1.0, height: 0, crystal: false, x: 0, z: 0 }; 3],
        };
        for i in 0..3 {
            let join = p.half_length * (-0.46 + i as f64 * 0.39);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let (bx, by) = (join - 700.0, p.bend(join) + side * (1050.0 + 140.0 * i as f64));
            let (sx, sy) = (join - bx, p.bend(join) - by);
            p.joins[i] = Join { bx, by, sx, sy, len2: sx * sx + sy * sy, route: p.route(join) };

            let u = p.half_length * (-0.42 + i as f64 * 0.45);
            let (cx, cz) = p.world(u, p.bend(u) + side * p.half_width * 0.66);
            p.caves[i] = Cave {
                u,
                side,
                length: 220.0 + 42.0 * i as f64,
                height: 28 + 5 * i as i32,
                crystal: i != 1,
                x: cx,
                z: cz,
            };
        }
        Some(p)
    }

    /// Calls `f` with every canyon within reach of (x, z). `f` must not sample
    /// the geography (the window is borrowed while it runs).
    pub fn each_near(&self, climate: &Climate, x: f64, z: f64, mut f: impl FnMut(&Province)) {
        let gx = (x.floor() as i32).div_euclid(GRID);
        let gz = (z.floor() as i32).div_euclid(GRID);
        let key = (self.key, gx, gz);
        let stale = WINDOW.with(|w| w.borrow().as_ref().is_none_or(|w| w.key != key));
        if stale {
            let geo = Geography::new(self.seed);
            let mut provinces = [None; 9];
            for (i, slot) in provinces.iter_mut().enumerate() {
                *slot = self.province(&geo, climate, gx + i as i32 % 3 - 1, gz + i as i32 / 3 - 1);
            }
            WINDOW.with(|w| *w.borrow_mut() = Some(Window { key, provinces }));
        }
        WINDOW.with(|w| {
            if let Some(w) = w.borrow().as_ref() {
                for p in w.provinces.iter().flatten() {
                    if p.holds(x, z) {
                        f(p);
                    }
                }
            }
        });
    }

    /// The floor every canyon near (x, z) carves out of `background` (Java
    /// `EpicSubmarineTerrain.shape`): the lowest of their cuts, never their sum.
    pub fn carve(&self, climate: &Climate, background: f64, x: f64, z: f64) -> f64 {
        let mut floor = background;
        self.each_near(climate, x, z, |p| floor = floor.min(p.carve(background, x, z)));
        floor.max(LOWEST)
    }

    /// Java `EpicOceanCaverns.floor`: where a terrace cave holds the floor's
    /// top block, the floor drops to the cave's own floor.
    pub fn undercut(&self, climate: &Climate, floor: f64, x: f64, z: f64) -> f64 {
        let mut floor = floor;
        self.each_near(climate, x, z, |p| {
            let (u, v) = p.frame(x, z);
            p.caves_at(u, v, |_, from, to| {
                let top = floor.ceil() as i32 - 1;
                if from <= top && top < to {
                    floor = from as f64;
                }
            });
        });
        floor
    }
}
