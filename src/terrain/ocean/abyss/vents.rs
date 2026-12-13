//! Black-smoker chimney forests, monolith groups and abyssal rock nodules
//! (Java `EpicDeepOceanField`). Sizes are in `super`'s docs.
//!
//! A forest or group is planned per 2,048-block cell and memoised; a column
//! looks at the cells within 512 blocks after a hash roll, so a cell without a
//! site costs one hash. Nodules sit on their own 32-block grid.

use std::f64::consts::PI;
use std::sync::Arc;

use super::super::super::fmath::Portable;
use super::super::super::landforms::{bound, cell, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::mix;
use super::fields::{top, Sea};
use super::{cell_hash, round, scan, BASALT, BLACKSTONE, CALCITE, DEEPSLATE, MAGMA, MUL, PHI, SEA_LANTERN, TERRACOTTA, TUFF};

pub const GRID: i32 = 2048;
const PEBBLE_GRID: i32 = 32;
/// Java's cluster salt, "DEEPFORE".
const TAG: u64 = 0x4445_4550_464F_5245;
/// Java's nodule salt, "ABYSSPEB".
const PEBBLE: u64 = 0x4142_5953_5350_4542;
/// How far from a cell a stack of its cluster may stand (Java `near`'s margin).
const REACH: i32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Chimney,
    Monolith,
    Nodule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Pillar,
    Fused,
    Broken,
}

/// One chimney, monolith or nodule.
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    pub x: i32,
    pub z: i32,
    /// The top solid block under its centre.
    pub floor: i32,
    pub radius: i32,
    pub height: i32,
    pub angle: f64,
    pub kind: Kind,
    pub glow: bool,
}

impl Stack {
    pub fn top(&self) -> i32 {
        self.floor + self.height
    }

    /// Java `style`.
    pub fn style(&self) -> Style {
        if self.kind == Kind::Chimney && self.height < 48 {
            return Style::Broken;
        }
        if self.radius >= 16 && self.height >= 135 {
            return Style::Fused;
        }
        let h = mix(
            (self.x as i64).wrapping_mul(31) as u64
                ^ (self.z as i64 as u64).wrapping_mul(PHI)
                ^ self.floor as i64 as u64,
        );
        if h & 3 == 0 { Style::Fused } else { Style::Pillar }
    }

    /// Java `active`: a smoking chimney.
    pub fn active(&self) -> bool {
        self.kind == Kind::Chimney && self.style() != Style::Broken
    }

    /// Java `near`'s box half-size round a stack.
    fn extent(&self) -> i32 {
        if self.kind == Kind::Chimney { 72 } else { 52 }
    }

    /// Whether (x, y, z) is in a chimney's core box, which the ocean resources
    /// keep clear (Java `OceanResourceField.chimneyCore`).
    pub fn core(&self, x: i32, y: i32, z: i32) -> bool {
        if self.kind != Kind::Chimney {
            return false;
        }
        let r = self.radius as f64 * 1.6 + 4.0;
        ((x - self.x) as f64).abs() <= r
            && ((z - self.z) as f64).abs() <= r
            && y >= self.floor - 2
            && y <= self.top() + 1
    }
}

/// One forest or monolith group.
#[derive(Debug)]
pub struct Cluster {
    pub x: i32,
    pub z: i32,
    pub kind: Kind,
    pub stacks: Vec<Stack>,
    /// Its stacks' `near` boxes, joined: (min x, min z, max x, max z).
    bounds: (i32, i32, i32, i32),
}

pub struct Vents {
    sea: Sea,
    clusters: Memo<(i32, i32), Option<Arc<Cluster>>>,
    pebbles: Memo<(i32, i32), Option<Stack>>,
}

impl Vents {
    pub fn new(sea: Sea) -> Self {
        Self { sea, clusters: Memo::new(512), pebbles: Memo::new(1024) }
    }

    fn hash(&self, gx: i32, gz: i32) -> u64 {
        cell_hash(self.sea.seed, TAG, gx, gz)
    }

    /// The cluster of cell (gx, gz), if any (Java `cluster`).
    pub fn cluster(&self, gx: i32, gz: i32) -> Option<Arc<Cluster>> {
        if bound(self.hash(gx, gz), 100) >= 38 {
            return None;
        }
        self.clusters.get_or_compute((gx, gz), || self.plan(gx, gz).map(Arc::new))
    }

    fn plan(&self, gx: i32, gz: i32) -> Option<Cluster> {
        let sea = &self.sea;
        let h = self.hash(gx, gz);
        let roll = bound(h, 100);
        let x = gx * GRID + 600 + bound(h >> 11, 848) as i32;
        let z = gz * GRID + 600 + bound(h >> 27, 848) as i32;
        let (fx, fz) = (x as f64, z as f64);
        let c = sea.column(x, z);
        let depth = c.water_depth();
        if !(c.ocean && depth > 400.0 && depth < 1060.0) || sea.temperature(fx, fz) < 0.48 || sea.platform(x, z) {
            return None;
        }
        let kind = if roll < 25 { Kind::Chimney } else { Kind::Monolith };
        let chimney = kind == Kind::Chimney;
        let region = if chimney {
            sea.thermal(fx, fz) > 0.02 || sea.rift(fx, fz) > 0.12
        } else {
            sea.basin(fx, fz) > 0.30
        };
        if !region {
            return None;
        }
        let count = if chimney { 26 + bound(h >> 34, 18) } else { 3 + bound(h >> 34, 5) } as i32;
        let angle = bound(h >> 18, 6283) as f64 / 1000.0;
        let mut strike = angle;
        if chimney {
            // Forests line up along the rift.
            let ax = sea.rift(fx + 96.0, fz) - sea.rift(fx - 96.0, fz);
            let az = sea.rift(fx, fz + 96.0) - sea.rift(fx, fz - 96.0);
            if ax.abs() + az.abs() > 0.0001 {
                strike = az.patan2(ax) + PI / 2.0;
            }
        }
        let (cs, ss) = (strike.pcos(), strike.psin());
        let mut stacks = Vec::new();
        for i in 0..count {
            let a = mix(h.wrapping_add((i as u64).wrapping_mul(PHI)));
            let spread = if chimney { 280.0 } else { 220.0 };
            let rad = if i == 0 { 0.0 } else { spread * (i as f64 / count as f64).sqrt() };
            let mut theta = angle + i as f64 * 2.399963;
            let mut sx = x + (theta.pcos() * rad) as i32;
            let mut sz = z + (theta.psin() * rad) as i32;
            if chimney && i > 0 {
                let along = (((i - 1) / 3) as f64 - (count - 1) as f64 / 6.0) * 44.0 + bound(a >> 12, 25) as f64 - 12.0;
                let cross = (((i - 1) % 3) - 1) as f64 * 68.0 + 24.0 * (along / 110.0 + angle).psin()
                    + bound(a >> 27, 21) as f64
                    - 10.0;
                sx = x + round(along * cs - cross * ss);
                sz = z + round(along * ss + cross * cs);
                theta = strike + (bound(a >> 39, 101) - 50) as f64 / 90.0;
            }
            let sc = sea.column(sx, sz);
            if !sc.ocean || sc.water_depth() < 360.0 {
                continue;
            }
            let mut height = if chimney {
                if i == 0 { 135 + bound(a, 16) } else { 50 + bound(a, 91) }
            } else {
                140 + bound(a, 141)
            } as i32;
            if chimney && i > 0 && i % 9 == 5 {
                height = 22 + bound(a >> 43, 24) as i32;
            }
            height = height.min(sc.water_depth() as i32 - 35);
            let radius = if chimney {
                if i == 0 { 16 + bound(a >> 12, 7) } else { 6 + bound(a >> 12, 8) }
            } else {
                10 + bound(a >> 12, 12)
            } as i32;
            stacks.push(Stack { x: sx, z: sz, floor: top(&sc), radius, height, angle: theta, kind, glow: chimney && i % 11 == 0 });
        }
        if stacks.len() < if chimney { 16 } else { 3 } {
            return None;
        }
        let bounds = stacks.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, s| {
            let e = s.extent();
            (b.0.min(s.x - e), b.1.min(s.z - e), b.2.max(s.x + e), b.3.max(s.z + e))
        });
        Some(Cluster { x, z, kind, stacks, bounds })
    }

    /// The nodule of 32-block cell (gx, gz), if any (Java `pebble`).
    fn pebble(&self, gx: i32, gz: i32) -> Option<Stack> {
        let h = mix(
            self.sea.seed
                ^ PEBBLE
                ^ (gx as i64 as u64).wrapping_mul(PHI)
                ^ (gz as i64 as u64).wrapping_mul(MUL),
        );
        if bound(h, 100) >= 9 {
            return None;
        }
        self.pebbles.get_or_compute((gx, gz), || {
            let sea = &self.sea;
            let x = gx * PEBBLE_GRID + bound(h >> 13, 25) as i32;
            let z = gz * PEBBLE_GRID + bound(h >> 29, 25) as i32;
            let (fx, fz) = (x as f64, z as f64);
            let c = sea.column(x, z);
            let depth = c.water_depth();
            (c.ocean
                && depth > 350.0
                // Java 760: the soft sea floor (Dec 13) puts trench floors at
                // 740-748, so quiet basins stop at 720, as the silt does.
                && depth < 720.0
                && sea.temperature(fx, fz) > 0.48
                && sea.basin(fx, fz) > 0.60)
                .then(|| Stack {
                    x,
                    z,
                    floor: top(&c),
                    radius: 1 + bound(h >> 38, 3) as i32,
                    height: 1 + bound(h >> 45, 4) as i32,
                    angle: 0.0,
                    kind: Kind::Nodule,
                    glow: false,
                })
        })
    }

    /// The stacks whose boxes reach the area (Java `near`); nodules only when
    /// `nodules`.
    pub fn near(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32, nodules: bool, out: &mut Vec<Stack>) {
        for gx in cell(min_x - REACH, GRID)..=cell(max_x + REACH, GRID) {
            for gz in cell(min_z - REACH, GRID)..=cell(max_z + REACH, GRID) {
                let Some(c) = self.cluster(gx, gz) else { continue };
                let b = c.bounds;
                if b.0 > max_x || b.2 < min_x || b.1 > max_z || b.3 < min_z {
                    continue;
                }
                for s in &c.stacks {
                    let e = s.extent();
                    if s.x + e >= min_x && s.x - e <= max_x && s.z + e >= min_z && s.z - e <= max_z {
                        out.push(*s);
                    }
                }
            }
        }
        if !nodules {
            return;
        }
        for gx in cell(min_x - 4, PEBBLE_GRID)..=cell(max_x + 4, PEBBLE_GRID) {
            for gz in cell(min_z - 4, PEBBLE_GRID)..=cell(max_z + 4, PEBBLE_GRID) {
                if let Some(s) = self.pebble(gx, gz) {
                    out.push(s);
                }
            }
        }
    }
}

/// Java `block`: the stack's block at (x, y, z).
pub fn block(s: &Stack, x: i32, y: i32, z: i32) -> Option<&'static str> {
    if y < s.floor - 2 || y > s.top() {
        return None;
    }
    let t = ((y - s.floor) as f64 / s.height as f64).max(0.0);
    let (co, si) = (s.angle.pcos(), s.angle.psin());
    let r = s.radius as f64;
    let cx = s.x as f64 + co * r * 0.55 * t * t;
    let cz = s.z as f64 + si * r * 0.55 * t * t;
    let (dx, dz) = (x as f64 - cx, z as f64 - cz);
    match s.kind {
        Kind::Nodule => {
            let w = (y - s.floor) as f64 / s.height as f64;
            let q = (dx * dx + dz * dz) / (r * r) + w * w;
            (y > s.floor && q <= 1.0).then_some(BLACKSTONE)
        }
        Kind::Monolith => {
            let u = (dx * co + dz * si) / r;
            let v = (-dx * si + dz * co) / (r * 0.43);
            if u.abs().max(v.abs()) > 1.0 - 0.27 * t || t + 0.16 * u.abs() + 0.08 * v > 1.0 {
                return None;
            }
            Some(match (y + s.x).div_euclid(29).rem_euclid(11) {
                0 => CALCITE,
                1 | 2 => TUFF,
                _ => DEEPSLATE,
            })
        }
        Kind::Chimney => {
            // Sealed under rock, never open to the water.
            if x == s.x && z == s.z && y == s.floor - 1 {
                return Some(MAGMA);
            }
            let main = chimney_part(s, x, y, z, false);
            let side = if s.style() == Style::Fused { chimney_part(s, x, y, z, true) } else { None };
            if main == Some(SEA_LANTERN) || side == Some(SEA_LANTERN) {
                return Some(SEA_LANTERN);
            }
            main.or(side)
        }
    }
}

/// Java `chimneyPart`: the main stack, or (`side`) a fused chimney's lower
/// lobe: a fluted, tapering, notched-rim tube with a bore, banded basalt and
/// blackstone with calcite flutes and rust stripes, and sea-lantern windows
/// near the mouth of a glowing smoker.
fn chimney_part(s: &Stack, x: i32, y: i32, z: i32, side: bool) -> Option<&'static str> {
    let height = if side { round(s.height as f64 * 0.74) } else { s.height };
    if y > s.floor + height {
        return None;
    }
    let t = ((y - s.floor) as f64 / height as f64).max(0.0);
    let angle = s.angle + if side { 0.9 } else { 0.0 };
    let r = if side { s.radius as f64 * 0.60 } else { s.radius as f64 };
    let offset = if side { s.radius as f64 * 0.86 } else { 0.0 };
    let cx = s.x as f64 + angle.pcos() * (offset + r * 0.55 * t * t);
    let cz = s.z as f64 + angle.psin() * (offset + r * 0.55 * t * t);
    let (dx, dz) = (x as f64 - cx, z as f64 - cz);
    let d = dx.phypot(dz);
    let theta = dz.patan2(dx);
    let flute = (t * 11.0 + angle).psin();
    let radius = r * (0.94 - 0.48 * t) + 1.7 * flute * flute + 0.65 * (theta * 5.0 + angle).psin();
    if d > radius {
        return None;
    }
    let notch = (2.0 + 2.8 * (theta * 3.0 + angle).psin()).floor().max(0.0) as i32;
    if y > s.floor + height - notch {
        return None;
    }
    if s.style() == Style::Broken && t > 0.5 && (theta - s.angle).pcos() > 0.35 {
        return None;
    }
    if t > 0.18 && d < 2.1 + 1.4 * t {
        return None;
    }
    if s.glow && s.active() && (y == s.floor + height - 8 || y == s.floor + height - 9) {
        let fz = round(cz);
        let fx = (cx + (radius * radius - (fz as f64 - cz).powi(2)).max(0.0).sqrt()).floor() as i32;
        let zx = round(cx);
        let zz = (cz + (radius * radius - (zx as f64 - cx).powi(2)).max(0.0).sqrt()).floor() as i32;
        if (x == fx && z == fz) || (x == zx && z == zz) {
            return Some(SEA_LANTERN);
        }
    }
    let layer = (y + s.x + s.z).div_euclid(11).rem_euclid(12);
    if d > radius - 1.4 {
        if (theta * 3.0 + angle + t * 0.6).psin().abs() < 0.12 || layer == 0 {
            return Some(CALCITE);
        }
        if layer == 1 {
            return Some(TERRACOTTA);
        }
    }
    Some(if layer % 3 == 0 { BLACKSTONE } else { BASALT })
}

/// Java `deposits`: a chimney's mineral apron and, round a broken one, three
/// rubble lobes. Runs over the column's top block `floor`.
fn deposits(s: &Stack, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    let (dx, dz) = ((x - s.x) as f64, (z - s.z) as f64);
    let angle = dz.patan2(dx);
    let distance = dx.phypot(dz);
    let r = s.radius as f64;
    let radius = (r * 2.4 + 8.0) * (0.88 + 0.12 * (angle * 5.0 + s.angle).psin());
    if distance > r * 0.90 && distance < radius {
        let height = (((1.0 - distance / radius) * 5.0) as i32).max(1);
        let block = if (angle * 4.0 + s.angle).psin().abs() < 0.20 {
            CALCITE
        } else if (distance.floor() as i32 + s.floor).rem_euclid(9) < 2 {
            TERRACOTTA
        } else {
            BLACKSTONE
        };
        out.push(Band { from: floor + 1, to: floor + height, block });
    }
    if s.style() == Style::Broken {
        for i in 0..3 {
            let a = s.angle + (i - 1) as f64 * 0.65;
            let (ca, sa) = (a.pcos(), a.psin());
            let reach = r + 8.0 + i as f64 * 6.0;
            let (cx, cz) = (s.x as f64 + ca * reach, s.z as f64 + sa * reach);
            let (px, pz) = (x as f64 - cx, z as f64 - cz);
            let u = px * ca + pz * sa;
            let v = -px * sa + pz * ca;
            let q = u * u / 64.0 + v * v / 12.0;
            if q < 1.0 {
                let height = (((3 + i) as f64 * (1.0 - q).sqrt()) as i32).max(1);
                out.push(Band { from: floor + 1, to: floor + height, block: if i == 1 { TUFF } else { BASALT } });
            }
        }
    }
}

/// How far from its centre a stack's runs reach (Java `column`'s box).
fn reach(s: &Stack) -> f64 {
    let r = s.radius as f64;
    let mut extent = r * 2.5 + if s.kind == Kind::Chimney { 12.0 } else { 2.0 };
    if s.kind == Kind::Chimney && s.style() == Style::Broken {
        extent = extent.max(r + 36.0);
    }
    extent
}

/// Whether column (x, z) lies outside the square of half-size `e` round `s`.
fn outside(s: &Stack, x: i32, z: i32, e: f64) -> bool {
    ((x - s.x) as f64).abs() > e || ((z - s.z) as f64).abs() > e
}

/// Java `column`: the stacks' runs in column (x, z), whose top block is
/// `floor`; aprons first, then the bodies.
pub fn column(stacks: &[Stack], x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    for s in stacks {
        if outside(s, x, z, reach(s)) {
            continue;
        }
        if s.kind == Kind::Chimney {
            deposits(s, x, z, floor, out);
            // Even the fused lobe lies within 1.466 r + 2.35; aprons and
            // rubble reach further but hold no tall body.
            if outside(s, x, z, s.radius as f64 * 1.6 + 4.0) {
                continue;
            }
        }
        scan((floor - 2).max(s.floor - 2), s.top(), |y| block(s, x, y, z), out);
    }
}

/// The chimney and monolith bodies' solid runs in column (x, z), for the
/// density (`solids`): the same blocks `column` writes, from each base.
pub fn solids(stacks: &[Stack], x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
    let mut bands = Vec::new();
    for s in stacks {
        if s.kind == Kind::Nodule || outside(s, x, z, s.radius as f64 * 1.6 + 4.0) {
            continue;
        }
        bands.clear();
        scan(s.floor - 2, s.top(), |y| block(s, x, y, z), &mut bands);
        out.extend(bands.iter().map(|b| (b.from, b.to)));
    }
}

/// Whether (x, y, z) is in any chimney's core box.
pub fn core(stacks: &[Stack], x: i32, y: i32, z: i32) -> bool {
    stacks.iter().any(|s| s.core(x, y, z))
}
