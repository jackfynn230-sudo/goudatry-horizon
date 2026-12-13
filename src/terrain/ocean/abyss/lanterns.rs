//! Lantern gardens: rooted mineral stalks forking into branches that end in
//! luminous pods (Java `EpicOceanLanternField`). Sizes are in `super`'s docs.
//! One possible plant per 64-block cell, memoised, behind a hash roll.
//!
//! A column first keeps only the stems and pods whose outline covers it (a
//! stem's distance in the horizontal plane is never more than its distance in
//! space), so most columns near a plant test nothing per block.

use std::sync::Arc;

use super::super::super::fmath::Portable;
use super::super::super::landforms::{bound, cell, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::{field, salt};
use super::fields::{top, Sea};
use super::{cell_hash, round, scan, CALCITE, DARK_PRISMARINE, PEARLESCENT, VERDANT};

pub const GRID: i32 = 64;
/// Java's salts: the plant ("LANTERN1"), the patch field ("LANTERNP") and the
/// light colour field ("LANTERNC").
const TAG: u64 = 0x4C41_4E54_4552_4E31;
const PATCH: u64 = 0x4C41_4E54_4552_4E50;
const COLOUR: u64 = 0x4C41_4E54_4552_4E43;
/// How far from its centre a plant may reach (Java's box).
const REACH: i32 = 32;

#[derive(Clone, Copy, Debug)]
pub struct Stem {
    a: [f64; 3],
    b: [f64; 3],
    radius: f64,
}

impl Stem {
    /// Distance from (x, y, z) to the segment.
    fn distance(&self, x: f64, y: f64, z: f64) -> f64 {
        let (a, b) = (self.a, self.b);
        let (ax, ay, az) = (x - a[0], y - a[1], z - a[2]);
        let (bx, by, bz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let t = ((ax * bx + ay * by + az * bz) / (bx * bx + by * by + bz * bz)).clamp(0.0, 1.0);
        let (ex, ey, ez) = (ax - bx * t, ay - by * t, az - bz * t);
        (ex * ex + ey * ey + ez * ez).sqrt()
    }

    /// Whether the stem may reach column (x, z): its plan-view distance.
    fn covers(&self, x: f64, z: f64) -> bool {
        let (a, b) = (self.a, self.b);
        let (ax, az) = (x - a[0], z - a[2]);
        let (bx, bz) = (b[0] - a[0], b[2] - a[2]);
        let len = bx * bx + bz * bz;
        let t = if len > 0.0 { ((ax * bx + az * bz) / len).clamp(0.0, 1.0) } else { 0.0 };
        let (ex, ez) = (ax - bx * t, az - bz * t);
        ex * ex + ez * ez <= self.radius * self.radius
    }

    fn low(&self) -> i32 {
        (self.a[1].min(self.b[1]) - self.radius).floor() as i32
    }

    fn high(&self) -> i32 {
        (self.a[1].max(self.b[1]) + self.radius).ceil() as i32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pod {
    x: i32,
    y: i32,
    z: i32,
    radius: i32,
    half: i32,
    light: &'static str,
}

impl Pod {
    fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        let (u, w, v) = (
            (x - self.x) as f64 / self.radius as f64,
            (y - self.y) as f64 / self.half as f64,
            (z - self.z) as f64 / self.radius as f64,
        );
        u * u + w * w + v * v <= 1.0
    }

    /// Java `block`'s pod part: a dark prismarine shell on a calcite base, with
    /// light windows in a cross at its waist and over its crown.
    fn block(&self, x: i32, y: i32, z: i32) -> &'static str {
        let exposed = !self.inside(x + 1, y, z)
            || !self.inside(x - 1, y, z)
            || !self.inside(x, y + 1, z)
            || !self.inside(x, y - 1, z)
            || !self.inside(x, y, z + 1)
            || !self.inside(x, y, z - 1);
        let window = ((y - self.y).abs() <= 1 && ((z == self.z && x >= self.x) || (x == self.x && z >= self.z)))
            || y >= self.y + self.half - 1;
        if exposed && window {
            self.light
        } else if y < self.y - self.half + 2 {
            CALCITE
        } else {
            DARK_PRISMARINE
        }
    }
}

#[derive(Debug)]
pub struct Plant {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub height: i32,
    stems: Vec<Stem>,
    pods: Vec<Pod>,
}

impl Plant {
    /// Java `block`: pods first, then the stems (calcite every 13th layer).
    fn block(&self, stems: &[&Stem], pods: &[&Pod], x: i32, y: i32, z: i32) -> Option<&'static str> {
        for p in pods {
            if p.inside(x, y, z) {
                return Some(p.block(x, y, z));
            }
        }
        let (fx, fy, fz) = (x as f64, y as f64, z as f64);
        for s in stems {
            if s.distance(fx, fy, fz) <= s.radius {
                return Some(if (y + self.x).rem_euclid(13) == 0 { CALCITE } else { DARK_PRISMARINE });
            }
        }
        None
    }

    /// The plant's runs in column (x, z), from `from` up (Java `column`).
    fn runs(&self, x: i32, z: i32, from: i32, out: &mut Vec<Band>) {
        if (x - self.x).abs() > REACH || (z - self.z).abs() > REACH {
            return;
        }
        let (fx, fz) = (x as f64, z as f64);
        let stems: Vec<&Stem> = self.stems.iter().filter(|s| s.covers(fx, fz)).collect();
        let pods: Vec<&Pod> = self
            .pods
            .iter()
            .filter(|p| {
                let (u, v) = ((x - p.x) as f64 / p.radius as f64, (z - p.z) as f64 / p.radius as f64);
                u * u + v * v <= 1.0
            })
            .collect();
        if stems.is_empty() && pods.is_empty() {
            return;
        }
        let low = stems.iter().map(|s| s.low()).chain(pods.iter().map(|p| p.y - p.half)).min().unwrap_or(from);
        let high = stems.iter().map(|s| s.high()).chain(pods.iter().map(|p| p.y + p.half)).max().unwrap_or(from);
        let from = from.max(low).max(self.floor - 1);
        let to = high.min(self.floor + self.height + 7);
        scan(from, to, |y| self.block(&stems, &pods, x, y, z), out);
    }
}

pub struct Lanterns {
    sea: Sea,
    patch: u64,
    colour: u64,
    plants: Memo<(i32, i32), Option<Arc<Plant>>>,
}

impl Lanterns {
    pub fn new(sea: Sea) -> Self {
        Self { sea, patch: salt(sea.seed, PATCH), colour: salt(sea.seed, COLOUR), plants: Memo::new(1024) }
    }

    /// The plant of cell (gx, gz), if any (Java `plant`).
    pub fn plant(&self, gx: i32, gz: i32) -> Option<Arc<Plant>> {
        let h = cell_hash(self.sea.seed, TAG, gx, gz);
        if bound(h, 100) >= 64 {
            return None;
        }
        self.plants.get_or_compute((gx, gz), || self.plan(h, gx, gz).map(Arc::new))
    }

    fn plan(&self, h: u64, gx: i32, gz: i32) -> Option<Plant> {
        let x = gx * GRID + 10 + bound(h >> 10, 43) as i32;
        let z = gz * GRID + 10 + bound(h >> 26, 43) as i32;
        let (fx, fz) = (x as f64, z as f64);
        if field(self.patch, fx, fz, 560.0) <= 0.25 {
            return None;
        }
        let c = self.sea.column(x, z);
        let depth = c.water_depth();
        if !(c.ocean && depth > 110.0 && depth < 540.0) || self.sea.temperature(fx, fz) < 0.40 {
            return None;
        }
        let floor = top(&c);
        let height = 26 + bound(h >> 35, 31) as i32;
        let angle = bound(h >> 43, 6283) as f64 / 1000.0;
        let root = [fx, (floor - 1) as f64, fz];
        let fork = [fx + angle.pcos() * 4.0, floor as f64 + height as f64 * 0.55, fz + angle.psin() * 4.0];
        let mut stems = vec![Stem { a: root, b: fork, radius: 2.2 }];
        let mut pods = Vec::new();
        let light = if field(self.colour, fx, fz, 1_900.0) > 0.18 { PEARLESCENT } else { VERDANT };
        let count = 3 + bound(h >> 52, 2) as i32;
        for i in 0..count {
            let a = angle + i as f64 * 2.399963;
            let r = if i == 0 { 4.0 } else { 11.0 + 3.0 * i as f64 };
            let px = x + round(a.pcos() * r);
            let pz = z + round(a.psin() * r);
            let py = floor + height - i * 6;
            let tip = [px as f64, (py - 2) as f64, pz as f64];
            stems.push(Stem { a: fork, b: tip, radius: if i == 0 { 1.8 } else { 1.4 } });
            pods.push(Pod { x: px, y: py, z: pz, radius: 3 + i % 2, half: 4 + if i == 0 { 2 } else { 0 }, light });
        }
        Some(Plant { x, z, floor, height, stems, pods })
    }

    /// The plants within reach of column (x, z).
    pub fn near(&self, x: i32, z: i32, out: &mut Vec<Arc<Plant>>) {
        for gx in cell(x - REACH, GRID)..=cell(x + REACH, GRID) {
            for gz in cell(z - REACH, GRID)..=cell(z + REACH, GRID) {
                if let Some(p) = self.plant(gx, gz) {
                    if (p.x - x).abs() <= REACH && (p.z - z).abs() <= REACH {
                        out.push(p);
                    }
                }
            }
        }
    }
}

/// Java `column`: the plants' runs over the column's top block `floor`.
pub fn column(plants: &[Arc<Plant>], x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    for p in plants {
        p.runs(x, z, (floor + 1).max(p.floor + 1), out);
    }
}

/// The plants' solid runs in column (x, z), for the density (`solids`): the
/// same blocks `column` writes, from each plant's own base.
pub fn solids(plants: &[Arc<Plant>], x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
    let mut bands = Vec::new();
    for p in plants {
        bands.clear();
        p.runs(x, z, p.floor + 1, &mut bands);
        out.extend(bands.iter().map(|b| (b.from, b.to)));
    }
}
