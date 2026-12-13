//! Carbonate atolls, blue holes and flooded limestone grottos in warm seas
//! (Java `EpicTropicalOcean`, with `EpicBlueHoleGrottos` in [`grottos`]).
//!
//! **Sites.** One possible atoll per 4,096-block cell, 72 cells in 100, placed
//! 1,200 to 2,895 blocks into the cell. It stands where the temperature
//! (`Climate`) is over 0.80 (about 30% of the world), on open sea 35 to 720
//! blocks deep, and only if eight points round a ring 1.25 times its radius
//! out (1.05 along z) are all sea, so no ring crosses a coast. The check reads
//! the geography without the atolls (see `PLAIN`); its answer is memoised per
//! cell.
//!
//! **Platform** ([`Shape::reshape`], part of the geography). An atoll is 660 to
//! 1,100 blocks in radius, squashed to 83% along z, its edge wobbling by 6.5%
//! (3 lobes) and 3.5% (7 lobes). From 0.60 to 0.85 of its radius a reef rim
//! rises to a crest at old Y 86 to 92 (`yf(89.0)` ± 3, 4 to 10 blocks under the sea), easing off
//! from 1.04 to 1.20; two passes cut the rim on opposite sides along the
//! atoll's seeded axis. Inside lies a lagoon 24 to 39 blocks deep (old Y 57 to 72,
//! rippling by 3). The platform lifts the sea floor (never lowers it) fully to
//! 1.13 radii, then its steep outer wall blends into the sea floor by 1.55.
//! Like Java's, the rim never breaks the surface: the floor stays 3 blocks
//! under the sea.
//!
//! **Blue hole** (`voids`). Every atoll has one, 28% (along x) and 23% (along
//! z) of its radius out from its centre: 85 to 170 blocks in radius (90% along
//! z), 220 to 470 deep, with a bowl at the bottom (9 blocks higher at the wall)
//! and a lip funnelling in from 1.05 to 0.78 hole radii. Below a throat 30% of
//! the way down it bells out to about 1.3 hole radii under a rock roof. Two
//! flooded galleries cross the shaft 97 under the sea (old Y -1; up to 29 blocks tall, a sixth of
//! the hole's radius wide, 1.85 hole radii long). One atoll in three whose
//! route is all sea at least 32 deep has a sea tunnel, 12 blocks in radius,
//! from the shaft at old Y 12 rising to old Y 84 (`y(12)` to `y(84)`) at an exit 1.82 radii out along the
//! atoll's axis (1.5 along z), in open water past the reef. Where any void
//! reaches the sea floor, the floor drops to the void's bottom, so the column
//! height matches what is built: the shaft reads as a hole from afar, and
//! other features' details land at its bottom. One hole in two has two side
//! grottos ([`grottos`]).
//!
//! **Bed** (`details`). Out to 1.18 radii, outside the shaft, the floor's top
//! three blocks become calcite limestone on the rim and reef flats (beyond
//! 0.72 radii, on about 70% of patches 72 blocks across) and sand on the lagoon
//! floor and elsewhere. A column whose top three blocks sit on a void is left
//! alone.
//!
//! Every function is pure in seed and position; caches only save time.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::sync::OnceLock;

use super::super::climate::Climate;
use super::super::fmath::Portable;
use super::super::geography::{y, yf, Geography, SEA_LEVEL};
use super::super::landforms::{bound, Band, Features as Hooks};
use super::super::memo::Memo;
use super::super::noise::{field, mix, ramp, salt};

mod grottos;

use grottos::{Formations, Grotto, Hole, CALCITE, FROGLIGHT, SEA_LANTERN};

/// Side of an atoll site cell.
pub const GRID: i32 = 4096;

const SEA: i32 = SEA_LEVEL;
const SEA_F: f64 = SEA_LEVEL as f64;
const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;
/// A site lies this many blocks into its cell, inclusive.
const SITE_LO: i32 = 1200;
const SITE_HI: i32 = 1200 + 1695;
const MAX_RADIUS: f64 = 1100.0;
/// Site reach `(radii, blocks)`: the platform ends at 1.55 normalised radii,
/// and the edge wobble adds up to 10%.
const SHAPE_REACH: (f64, f64) = (1.71, 2.0);
/// Site reach of the voids, formations and bed: the sea tunnel's exit lies
/// 1.82 radii out, its reserved band 16 blocks round it.
const FEATURE_REACH: (f64, f64) = (1.86, 20.0);

const SAND: &str = "minecraft:sand";

/// Every block `details` may name.
pub const DECOR_BLOCKS: &[&str] = &[SAND, CALCITE, SEA_LANTERN, FROGLIGHT];

type Key = (u64, i32, i32);
type Recent = (Key, Option<Atoll>);

thread_local! {
    /// Set while an atoll's site is checked against the geography: the atolls
    /// then leave the floor alone, so the check sees the sea without them
    /// (Java's `original.sampleBase`) and never asks for itself.
    static PLAIN: Cell<bool> = const { Cell::new(false) };
    /// The last few site cells this thread looked up, ahead of the shared memo.
    static RECENT: RefCell<([Option<Recent>; 4], usize)> = const { RefCell::new(([None; 4], 0)) };
}

/// Restores `PLAIN` when the site check ends, even by unwinding.
struct Plain(bool);

impl Plain {
    fn enter() -> Self {
        Plain(PLAIN.with(|p| p.replace(true)))
    }
}

impl Drop for Plain {
    fn drop(&mut self) {
        let old = self.0;
        PLAIN.with(|p| p.set(old));
    }
}

/// Every checked site of every world, by seed and cell.
fn atolls() -> &'static Memo<Key, Option<Atoll>> {
    static ATOLLS: OnceLock<Memo<Key, Option<Atoll>>> = OnceLock::new();
    ATOLLS.get_or_init(|| Memo::new(1024))
}

/// Java `Math.round` on a double.
#[inline]
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// A possible atoll: what its cell's hash says before any terrain check.
#[derive(Clone, Copy)]
struct Site {
    h: u64,
    x: i32,
    z: i32,
    radius: i32,
    phase: f64,
}

/// One atoll with its blue hole, sea tunnel and grottos.
#[derive(Clone, Copy, Debug)]
struct Atoll {
    x: i32,
    z: i32,
    radius: i32,
    lagoon_y: i32,
    phase: f64,
    co: f64,
    si: f64,
    hole_x: i32,
    hole_z: i32,
    hole_radius: i32,
    hole_depth: i32,
    sea_tunnel: bool,
    exit_x: i32,
    exit_z: i32,
    grottos: [Grotto; 2],
    grotto_count: usize,
    /// Inclusive block box `(min_x, min_z, max_x, max_z)` of every void and
    /// formation.
    bbox: (i32, i32, i32, i32),
}

impl Atoll {
    /// The normalised radius of (x, z) (1 at the wobbling edge) and its angle.
    fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let dx = x - self.x as f64;
        let dz = (z - self.z as f64) / 0.83;
        let angle = dz.patan2(dx);
        let edge = 1.0 + 0.065 * (angle * 3.0 + self.phase).psin() + 0.035 * (angle * 7.0 - self.phase).psin();
        ((dx * dx + dz * dz).sqrt() / (self.radius as f64 * edge), angle)
    }

    /// The platform's own floor at (x, z): lagoon, rim crest and passes.
    fn target(&self, x: f64, z: f64, r: f64, angle: f64) -> f64 {
        let rim = ramp(r, 0.60, 0.85) * (1.0 - ramp(r, 1.04, 1.20));
        let channel = 1.0 - ramp((angle - self.phase).psin().abs(), 0.055, 0.16);
        let crest = yf(89.0) + 3.0 * (angle * 5.0 + self.phase).psin();
        let lagoon = self.lagoon_y as f64
            + 3.0 * ((x - self.x as f64) / 140.0).psin() * ((z - self.z as f64) / 170.0).pcos();
        lagoon + (crest - lagoon) * rim * (1.0 - channel * 0.95)
    }

    fn grottos(&self) -> &[Grotto] {
        &self.grottos[..self.grotto_count]
    }

    fn in_box(&self, x: i32, z: i32) -> bool {
        x >= self.bbox.0 && z >= self.bbox.1 && x <= self.bbox.2 && z <= self.bbox.3
    }

    /// The hole's normalised radius at (x, z).
    fn hole_q(&self, x: i32, z: i32) -> f64 {
        let (dx, dz) = ((x - self.hole_x) as f64, (z - self.hole_z) as f64 / 0.90);
        (dx * dx + dz * dz).sqrt() / self.hole_radius as f64
    }

    /// Java `inWell`: inside the shaft and its lip.
    fn in_well(&self, x: i32, z: i32) -> bool {
        self.hole_q(x, z) < 1.12
    }

    /// The galleries' frame at (x, z): (along, across), in hole radii.
    fn gallery(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - self.hole_x) as f64, (z - self.hole_z) as f64);
        let hr = self.hole_radius as f64;
        let u = ((dx * self.co + dz * self.si) / hr).abs();
        let v = ((-dx * self.si + dz * self.co) / hr).abs();
        (u.max(v), u.min(v))
    }

    /// The sea tunnel at (x, z): how far along it (0 at the hole, 1 at the
    /// exit) and how far from its axis.
    fn tunnel(&self, x: i32, z: i32) -> Option<(f64, f64)> {
        if !self.sea_tunnel {
            return None;
        }
        let (dx, dz) = ((x - self.hole_x) as f64, (z - self.hole_z) as f64);
        let (sx, sz) = ((self.exit_x - self.hole_x) as f64, (self.exit_z - self.hole_z) as f64);
        let t = ((dx * sx + dz * sz) / (sx * sx + sz * sz)).clamp(0.0, 1.0);
        let (ex, ez) = (dx - t * sx, dz - t * sz);
        Some((t, (ex * ex + ez * ez).sqrt()))
    }

    /// Java `reserved`, less a grotto's own entrance: the shaft, galleries and
    /// sea tunnel, where no formation stands.
    fn reserved(&self, x: i32, z: i32) -> bool {
        if self.in_well(x, z) {
            return true;
        }
        let (length, lane) = self.gallery(x, z);
        if length < 1.9 && lane < 0.20 {
            return true;
        }
        matches!(self.tunnel(x, z), Some((_, d)) if d < 16.0)
    }

    /// The flooded runs of column (x, z), inclusive, but the grottos': the
    /// blue hole's lip and bell, the galleries and the sea tunnel.
    fn shaft(&self, x: i32, z: i32, f: &mut dyn FnMut(i32, i32)) {
        let hd = self.hole_depth as f64;
        let q = self.hole_q(x, z);
        if q < 1.05 {
            // Java's lowered floor, as a void up to the sea.
            let (r, angle) = self.local(x as f64, z as f64);
            let top = self.target(x as f64, z as f64, r, angle);
            let deep = SEA_F - hd + 9.0 * q * q;
            let lip = top - (top - deep).max(0.0) * (1.0 - ramp(q, 0.78, 1.05));
            let from = lip.ceil() as i32;
            if from < top.ceil() as i32 {
                f(from, SEA - 1);
            }
        }
        if (0.78..1.30).contains(&q) {
            // The bell: wider below a throat 30% of the way down.
            let throat = 0.30 * hd;
            let s = (q - 0.78) / 0.52;
            let ceiling = SEA_F - throat - (hd - throat) * 0.6 * s;
            let bottom = SEA_F - hd + 9.0 * q * q + s * s * 0.4 * (hd - throat);
            if ceiling >= bottom {
                f(bottom.ceil() as i32, ceiling.floor() as i32);
            }
        }
        let (length, lane) = self.gallery(x, z);
        if length < 1.85 && lane < 0.17 {
            let fall = (1.0 - lane * lane / (0.17 * 0.17)).max(0.0).sqrt() * (1.0 - ramp(length, 1.40, 1.85)).sqrt();
            let half = round(14.0 * fall);
            let centre = SEA - 97;
            f(centre - half, centre + half);
        }
        if let Some((t, d)) = self.tunnel(x, z)
            && d < 12.0
            && t < 1.0
        {
            let half = round(12.0 * (1.0 - d * d / 144.0).sqrt());
            let centre = y(12) + round(72.0 * ramp(t, 0.05, 1.0));
            let (from, to) = (centre - half, (centre + half).min(y(89)));
            if to >= from {
                f(from, to);
            }
        }
    }

    /// Every flooded run of column (x, z), inclusive, with the grottos' rooms
    /// whole (before their formations).
    fn envelopes(&self, x: i32, z: i32, f: &mut dyn FnMut(i32, i32)) {
        if !self.in_box(x, z) {
            return;
        }
        self.shaft(x, z, f);
        for g in self.grottos() {
            g.envelopes(x, z, f);
        }
    }

    /// The floor at (x, z) once every void that reaches it has opened it.
    fn open(&self, x: i32, z: i32, mut floor: f64) -> f64 {
        for _ in 0..6 {
            let top = floor.ceil() as i32 - 1;
            let mut lowest = None::<i32>;
            self.envelopes(x, z, &mut |from, to| {
                if from <= top && top <= to {
                    lowest = Some(lowest.map_or(from, |l| l.min(from)));
                }
            });
            match lowest {
                Some(from) => floor = from as f64,
                None => break,
            }
        }
        floor
    }

    /// Whether any void of column (x, z) touches `lo..=hi`.
    fn void_in(&self, x: i32, z: i32, lo: i32, hi: i32) -> bool {
        let mut hit = false;
        self.envelopes(x, z, &mut |from, to| hit |= from <= hi && to >= lo);
        hit
    }
}

/// The atoll platforms as the sea floor's shape. Salts only, cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    seed: u64,
    climate: Climate,
}

impl Shape {
    pub fn new(seed: u64) -> Self {
        Self { seed, climate: Climate::new(seed) }
    }

    /// The sea floor at (x, z) with any atoll platform and blue hole, given
    /// the floor after the ocean geology. Pure.
    pub fn reshape(&self, x: f64, z: f64, floor: f64, _offshore: f64, _continentalness: f64) -> f64 {
        let mut out = floor;
        let mut hits = [None::<Atoll>; 4];
        let mut count = 0;
        self.each_near(x, z, SHAPE_REACH, |a| {
            let (r, angle) = a.local(x, z);
            if r >= 1.55 {
                return;
            }
            let target = a.target(x, z, r, angle);
            let blend = 1.0 - ramp(r, 1.13, 1.55);
            out += (out.max(target) - out) * blend;
            if count < hits.len() {
                hits[count] = Some(*a);
                count += 1;
            }
        });
        if count == 0 {
            return floor;
        }
        out = out.min(SEA_F - 3.0);
        let (xi, zi) = (x.floor() as i32, z.floor() as i32);
        for a in hits.iter().flatten() {
            out = a.open(xi, zi, out);
        }
        out
    }

    /// Whether (x, z) is on an atoll platform (Java's `Shape.platform`), for
    /// other sea features that keep off the atolls.
    pub fn platform(&self, x: f64, z: f64) -> bool {
        let mut on = false;
        self.each_near(x, z, SHAPE_REACH, |a| on |= a.local(x, z).0 < 1.16);
        on
    }

    /// Whether (x, z) is in a blue hole's shaft (Java's `inWell`), for other
    /// sea features that leave the shaft clear.
    pub fn in_blue_hole(&self, x: i32, z: i32) -> bool {
        let mut inside = false;
        self.each_near(x as f64, z as f64, FEATURE_REACH, |a| inside |= a.in_box(x, z) && a.in_well(x, z));
        inside
    }

    /// The site of cell (gx, gz), from its hash alone.
    fn site(&self, gx: i32, gz: i32) -> Option<Site> {
        let h = mix(
            self.seed
                ^ 0x4154_4F4C_4C53_3331 // "ATOLLS31"
                ^ mix((gx as i64 as u64).wrapping_mul(PHI))
                ^ mix((gz as i64 as u64).wrapping_mul(MUL)),
        );
        if bound(h, 100) >= 72 {
            return None;
        }
        let px = gx as i64 * GRID as i64 + SITE_LO as i64 + bound(h >> 11, 1696);
        let pz = gz as i64 * GRID as i64 + SITE_LO as i64 + bound(h >> 27, 1696);
        if px.abs() > 29_990_000 || pz.abs() > 29_990_000 {
            return None;
        }
        Some(Site {
            h,
            x: px as i32,
            z: pz as i32,
            radius: 660 + bound(h >> 18, 441) as i32,
            phase: bound(h >> 7, 6283) as f64 / 1000.0,
        })
    }

    /// Every atoll whose site lies within `radii` of its radius plus `blocks`
    /// of (x, z). Finds none while a site is being checked (`PLAIN`).
    fn each_near(&self, x: f64, z: f64, (radii, blocks): (f64, f64), mut f: impl FnMut(&Atoll)) {
        let reach = (radii * MAX_RADIUS + blocks).ceil() as i32;
        let cells = |v: f64| {
            let v = v.floor() as i32;
            (v - reach - SITE_HI + GRID - 1).div_euclid(GRID)..=(v + reach - SITE_LO).div_euclid(GRID)
        };
        let zs = cells(z);
        for gx in cells(x) {
            for gz in zs.clone() {
                let Some(site) = self.site(gx, gz) else { continue };
                let (dx, dz) = (x - site.x as f64, z - site.z as f64);
                let limit = radii * site.radius as f64 + blocks;
                if dx * dx + dz * dz >= limit * limit {
                    continue;
                }
                if PLAIN.with(Cell::get) {
                    return;
                }
                if let Some(a) = self.atoll(gx, gz, &site) {
                    f(&a);
                }
            }
        }
    }

    /// The atoll of a cell, if its site passes the terrain checks. Memoised.
    fn atoll(&self, gx: i32, gz: i32, site: &Site) -> Option<Atoll> {
        let key = (self.seed, gx, gz);
        let hit = RECENT.with_borrow(|(slots, _)| slots.iter().flatten().find(|(k, _)| *k == key).map(|e| e.1));
        if let Some(a) = hit {
            return a;
        }
        let a = atolls().get_or_compute(key, || self.build(site));
        RECENT.with_borrow_mut(|(slots, next)| {
            slots[*next] = Some((key, a));
            *next = (*next + 1) % slots.len();
        });
        a
    }

    /// Java `atoll(gx, gz)`: the temperature, depth and clear-ring checks,
    /// then the hole, sea tunnel and grottos.
    fn build(&self, s: &Site) -> Option<Atoll> {
        let (x, z) = (s.x as f64, s.z as f64);
        if self.climate.temperature(x, z) <= 0.80 {
            return None;
        }
        let _plain = Plain::enter();
        let geo = Geography::new(self.seed);
        let centre = geo.column(x, z);
        let depth = centre.water_depth();
        if !centre.ocean || depth <= 35.0 || depth >= 720.0 {
            return None;
        }
        let r = s.radius as f64;
        for i in 0..8 {
            let t = i as f64 * PI / 4.0;
            if !geo.column(x + t.pcos() * r * 1.25, z + t.psin() * r * 1.05).ocean {
                return None;
            }
        }
        let h = s.h;
        let turn = s.phase + 0.8;
        let hole_x = s.x + (turn.pcos() * r * 0.28) as i32;
        let hole_z = s.z + (turn.psin() * r * 0.23) as i32;
        let hole_radius = 85 + bound(h >> 42, 86) as i32;
        let hole_depth = 220 + bound(h >> 49, 251) as i32;
        let (co, si) = (s.phase.pcos(), s.phase.psin());
        let exit_x = round(x + co * r * 1.82);
        let exit_z = round(z + si * r * 1.50);
        // Java `clearExit`: the whole route is sea at least 32 deep.
        let sea_tunnel = bound(h >> 36, 3) == 0
            && (0..=8).all(|i| {
                let t = i as f64 / 8.0;
                let c = geo.column(
                    hole_x as f64 + (exit_x - hole_x) as f64 * t,
                    hole_z as f64 + (exit_z - hole_z) as f64 * t,
                );
                c.ocean && c.water_depth() >= 32.0
            });
        let (grottos, grotto_count) = grottos::rooms(&Hole {
            atoll_x: s.x,
            atoll_z: s.z,
            phase: s.phase,
            x: hole_x,
            z: hole_z,
            radius: hole_radius,
            depth: hole_depth,
        });

        // The box holding every void and formation: the hole's bell and
        // galleries (1.91 hole radii at most), the grottos, the sea tunnel.
        let reach = (1.92 * hole_radius as f64).ceil() as i32 + 2;
        let mut bbox = (hole_x - reach, hole_z - reach, hole_x + reach, hole_z + reach);
        let mut grow = |b: (i32, i32, i32, i32)| {
            bbox = (bbox.0.min(b.0), bbox.1.min(b.1), bbox.2.max(b.2), bbox.3.max(b.3));
        };
        for g in &grottos[..grotto_count] {
            grow(g.bbox());
        }
        if sea_tunnel {
            grow((hole_x.min(exit_x) - 17, hole_z.min(exit_z) - 17, hole_x.max(exit_x) + 17, hole_z.max(exit_z) + 17));
        }

        Some(Atoll {
            x: s.x,
            z: s.z,
            radius: s.radius,
            lagoon_y: y(57) + bound(h >> 34, 16) as i32,
            phase: s.phase,
            co,
            si,
            hole_x,
            hole_z,
            hole_radius,
            hole_depth,
            sea_tunnel,
            exit_x,
            exit_z,
            grottos,
            grotto_count,
            bbox,
        })
    }
}

/// The atolls' voids, grotto formations and bed materials.
pub struct Features {
    shape: Shape,
    carbonate: u64,
}

impl Features {
    pub fn new(seed: u64, _host: Geography) -> Self {
        Self { shape: Shape::new(seed), carbonate: salt(seed, 0x4341_5242_4F4E_4154) } // "CARBONAT"
    }
}

/// Appends `from..=to` less the runs `holes`, sorted by start.
fn minus(from: i32, to: i32, holes: &[(i32, i32)], out: &mut Vec<(i32, i32)>) {
    let mut start = from;
    for &(lo, hi) in holes {
        if hi < start || lo > to {
            continue;
        }
        if lo > start {
            out.push((start, lo - 1));
        }
        start = start.max(hi + 1);
        if start > to {
            return;
        }
    }
    out.push((start, to));
}

impl Hooks for Features {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        self.shape.each_near(x as f64, z as f64, FEATURE_REACH, |a| {
            if !a.in_box(x, z) || a.reserved(x, z) {
                return;
            }
            for g in a.grottos() {
                let mut f = Formations::new();
                g.formations(x, z, &mut f);
                out.extend_from_slice(f.solids());
            }
        });
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        self.shape.each_near(x as f64, z as f64, FEATURE_REACH, |a| {
            if !a.in_box(x, z) {
                return;
            }
            a.shaft(x, z, &mut |from, to| out.push((from, to)));
            // Each grotto's rooms less its own formations, as in Java.
            let reserved = a.reserved(x, z);
            for g in a.grottos() {
                let mut f = Formations::new();
                if !reserved {
                    g.formations(x, z, &mut f);
                }
                let count = f.solid_count;
                let holes = &mut f.solids[..count];
                holes.sort_unstable();
                g.envelopes(x, z, &mut |from, to| minus(from, to, holes, out));
            }
        });
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (xf, zf) = (x as f64, z as f64);
        let mut bed = false;
        self.shape.each_near(xf, zf, FEATURE_REACH, |a| {
            let (dx, dz) = (xf - a.x as f64, zf - a.z as f64);
            let reach = 1.30 * a.radius as f64;
            if !bed && dx * dx + dz * dz < reach * reach && !a.in_well(x, z) {
                let (r, _) = a.local(xf, zf);
                if r <= 1.18 && !a.void_in(x, z, floor - 3, floor) {
                    let patch = field(self.carbonate, xf, zf, 72.0);
                    let block = if r > 0.72 && patch > -0.14 { CALCITE } else { SAND };
                    out.push(Band { from: floor - 2, to: floor, block });
                    bed = true;
                }
            }
            if !a.in_box(x, z) || a.reserved(x, z) {
                return;
            }
            for g in a.grottos() {
                let mut f = Formations::new();
                g.formations(x, z, &mut f);
                out.extend_from_slice(f.bands());
            }
        });
    }
}
