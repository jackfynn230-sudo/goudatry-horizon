//! Ocean resources (Java `oceanresources/OceanResourceField`,
//! `OceanResourceShapes`, `OceanResourceNative`): finite, geographically
//! admitted deposits on the deep sea bed. Sizes and odds are in `super`'s docs.
//!
//! - *Nodule fields* (2,048-block cells): ellipses of `abyssal_mineral_nodules`
//!   on quiet basin floors 400 to 720 deep (Java 800).
//! - *Ore pockets* (192-block cells): buried ellipsoids under the bed, each
//!   betrayed by a patch of clay and gravel over it, and seams in steep deep
//!   slopes.
//! - *Vent pockets*: copper, iron, redstone or gold through the apron and
//!   ground beside some black smokers.
//! - *Riftstone lodes* (6,144-block cells): a connected body of
//!   `abyssal_riftstone` grown from an exposed face on remote rift and vent
//!   floors over 725 deep (Java 850).
//!
//! Depth gates past 697 (the plain deepest floor) are lowered from Java's:
//! the world raise (Dec 13) squeezes floors below Y -40 into 8 blocks, so
//! final depths stop near 748.
//!
//! Every plan is memoised per cell. Hidden ore only replaces ground (at or
//! under the column's top block, or a chimney apron for vent pockets) and
//! never a chimney's core box.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::f64::consts::PI;
use std::sync::Arc;

use super::super::super::fmath::Portable;
use super::super::super::geography::y as raised;
use super::super::super::landforms::{cell, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::mix;
use super::fields::{deep, top, Sea};
use super::vents::{self, Kind, Stack, Vents};
use super::super::super::geography::SEA_LEVEL;
use super::{CLAY, GRAVEL, NODULES, RIFTSTONE};

pub const FIELD_GRID: i32 = 2048;
pub const POCKET_GRID: i32 = 192;
pub const WARP_GRID: i32 = 6144;

/// Java's salts: nodule fields ("OCEANNOD"), pockets ("OCEANPOC"), lodes
/// ("OCEANWAR") and the rich-diamond roll ("DIAMOND").
const FIELD_TAG: u64 = 0x4F43_4541_4E4E_4F44;
const POCKET_TAG: u64 = 0x4F43_4541_4E50_4F43;
const LODE_TAG: u64 = 0x4F43_4541_4E57_4152;
const DIAMOND_TAG: u64 = 0x4449_414D_4F4E_44;

/// Java `OceanResourceField.n`: `h` mod `bound`, unsigned.
fn n(h: u64, bound: u64) -> i64 {
    (h % bound) as i64
}

/// Java `unit`: the top 53 bits as [0, 1).
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// `x * k` as Java's `int * long`, as bits.
fn times(x: i32, k: i64) -> u64 {
    (x as i64).wrapping_mul(k) as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ore {
    Coal,
    Iron,
    Copper,
    Gold,
    Redstone,
    Lapis,
    Diamond,
}

impl Ore {
    /// Java `EpicOreField.Kind.block`: the deepslate ore below old Y 0 (`y(0)`).
    pub fn block(self, y: i32) -> &'static str {
        let deep = y < raised(0);
        match (self, deep) {
            (Ore::Coal, false) => "minecraft:coal_ore",
            (Ore::Coal, true) => "minecraft:deepslate_coal_ore",
            (Ore::Iron, false) => "minecraft:iron_ore",
            (Ore::Iron, true) => "minecraft:deepslate_iron_ore",
            (Ore::Copper, false) => "minecraft:copper_ore",
            (Ore::Copper, true) => "minecraft:deepslate_copper_ore",
            (Ore::Gold, false) => "minecraft:gold_ore",
            (Ore::Gold, true) => "minecraft:deepslate_gold_ore",
            (Ore::Redstone, false) => "minecraft:redstone_ore",
            (Ore::Redstone, true) => "minecraft:deepslate_redstone_ore",
            (Ore::Lapis, false) => "minecraft:lapis_ore",
            (Ore::Lapis, true) => "minecraft:deepslate_lapis_ore",
            (Ore::Diamond, false) => "minecraft:diamond_ore",
            (Ore::Diamond, true) => "minecraft:deepslate_diamond_ore",
        }
    }
}

/// Every ore block a pocket may name.
pub const ORE_BLOCKS: &[&str] = &[
    "minecraft:coal_ore",
    "minecraft:deepslate_coal_ore",
    "minecraft:iron_ore",
    "minecraft:deepslate_iron_ore",
    "minecraft:copper_ore",
    "minecraft:deepslate_copper_ore",
    "minecraft:gold_ore",
    "minecraft:deepslate_gold_ore",
    "minecraft:redstone_ore",
    "minecraft:deepslate_redstone_ore",
    "minecraft:lapis_ore",
    "minecraft:deepslate_lapis_ore",
    "minecraft:diamond_ore",
    "minecraft:deepslate_diamond_ore",
];

/// A nodule field: an ellipse whose patchy floor holds about `target` nodules.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub x: i32,
    pub z: i32,
    pub rx: i32,
    pub rz: i32,
    pub target: i32,
    pub grade: i32,
    pub salt: u64,
}

impl Field {
    fn area(&self) -> f64 {
        PI * self.rx as f64 * self.rz as f64
    }

    fn reach_x(&self) -> i32 {
        (self.rx as f64 * 1.06).ceil() as i32
    }

    fn reach_z(&self) -> i32 {
        (self.rz as f64 * 1.06).ceil() as i32
    }

    /// Java `nodule`: whether column (px, pz) holds a nodule.
    pub fn nodule(&self, px: i32, pz: i32) -> bool {
        let dx = (px - self.x) as f64 / self.rx as f64;
        let dz = (pz - self.z) as f64 / self.rz as f64;
        let d = dx * dx + dz * dz;
        // Java's `salt % k` on a signed long.
        let rem = |k: i64| ((self.salt as i64) % k) as f64;
        if d > 1.0 + 0.12 * (dz.patan2(dx) * 5.0 + rem(11)).psin() {
            return false;
        }
        let (ox, oz) = ((px - self.x) as f64, (pz - self.z) as f64);
        let patch = (ox / 23.0 + (oz / 43.0).psin() * 2.0 + rem(17)).psin() + (oz / 31.0 + rem(13)).pcos();
        patch > 0.4
            && unit(mix(self.salt ^ times(px, 71933) ^ times(pz, 39317)))
                < 0.5f64.min(self.target as f64 / (self.area() * 0.35))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deposit {
    Buried,
    Seam,
    Vent,
}

/// An ore ellipsoid.
#[derive(Clone, Copy, Debug)]
pub struct Pocket {
    pub kind: Deposit,
    pub ore: Ore,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub rx: f64,
    pub ry: f64,
    pub rz: f64,
    co: f64,
    si: f64,
    pub salt: u64,
}

impl Pocket {
    #[allow(clippy::too_many_arguments)]
    fn new(kind: Deposit, ore: Ore, x: i32, y: i32, z: i32, r: [f64; 3], angle: f64, salt: u64) -> Self {
        Self { kind, ore, x, y, z, rx: r[0], ry: r[1], rz: r[2], co: angle.pcos(), si: angle.psin(), salt }
    }

    pub fn reach(&self) -> i32 {
        self.rx.max(self.rz).ceil() as i32 + 1
    }

    /// Java `contains`: inside the ellipsoid, its outer shell ragged.
    pub fn contains(&self, px: i32, py: i32, pz: i32) -> bool {
        let (dx, dz) = ((px - self.x) as f64, (pz - self.z) as f64);
        let u = (dx * self.co + dz * self.si) / self.rx;
        let v = (-dx * self.si + dz * self.co) / self.rz;
        let w = (py - self.y) as f64 / self.ry;
        let q = u * u + v * v + w * w;
        q < 1.0
            && (q < 0.70 || n(mix(self.salt ^ times(px, 7319) ^ times(py, 8317) ^ times(pz, 39317)), 100) < 70)
    }
}

/// A riftstone lode: its blocks, grown from one exposed face.
#[derive(Debug)]
pub struct Lode {
    pub x: i32,
    pub z: i32,
    pub blocks: Vec<(i32, i32, i32)>,
    pub rich: bool,
}

pub struct Resources {
    sea: Sea,
    fields: Memo<(i32, i32), Option<Field>>,
    pockets: Memo<(i32, i32), Arc<[Pocket]>>,
    vents: Memo<(i32, i32, i32), Option<Pocket>>,
    lodes: Memo<(i32, i32), Option<Arc<Lode>>>,
}

impl Resources {
    pub fn new(sea: Sea) -> Self {
        Self { sea, fields: Memo::new(256), pockets: Memo::new(512), vents: Memo::new(512), lodes: Memo::new(128) }
    }

    /// Java `salt(tag, x, z)`.
    fn cell_salt(&self, tag: u64, gx: i32, gz: i32) -> u64 {
        mix(self.sea.seed ^ tag ^ mix(times(gx, 71933)) ^ mix(times(gz, 39317)))
    }

    /// Java `field`: up to nine tries for a quiet basin floor 400 to 720 deep
    /// (Java 800).
    pub fn field(&self, gx: i32, gz: i32) -> Option<Field> {
        self.fields.get_or_compute((gx, gz), || {
            let h = self.cell_salt(FIELD_TAG, gx, gz);
            for i in 0..9u64 {
                let q = mix(h.wrapping_add(i.wrapping_mul(7919)));
                let x = gx * FIELD_GRID + 128 + n(q, 1792) as i32;
                let z = gz * FIELD_GRID + 128 + n(q >> 27, 1792) as i32;
                let (fx, fz) = (x as f64, z as f64);
                let s = self.sea.column(x, z);
                if !deep(&s, 400.0)
                    || s.water_depth() > 720.0
                    || self.sea.basin(fx, fz) < 0.5
                    || self.sea.rift(fx, fz) > 0.4
                {
                    continue;
                }
                let roll = n(q >> 39, 100);
                let grade = if roll < 80 { 0 } else if roll < 95 { 1 } else { 2 };
                let rx = match grade {
                    0 => 90 + n(q >> 12, 136),
                    1 => 240 + n(q >> 12, 161),
                    _ => 420 + n(q >> 12, 281),
                } as i32;
                let rz = (rx as f64 * (0.55 + n(q >> 48, 40) as f64 / 100.0)) as i32;
                let target = match grade {
                    0 => 200 + n(q >> 33, 301),
                    1 => 800 + n(q >> 33, 1001),
                    _ => 2200 + n(q >> 33, 1801),
                } as i32;
                return Some(Field { x, z, rx, rz, target, grade, salt: q });
            }
            None
        })
    }

    /// Java `pockets`: a buried ore pocket (15%) and, on steep floors 600 or
    /// more deep, a seam (22%), in each 192-block cell of sea 450 deep.
    pub fn pockets(&self, gx: i32, gz: i32) -> Arc<[Pocket]> {
        let h = self.cell_salt(POCKET_TAG, gx, gz);
        let buried = n(h >> 41, 100) < 15;
        let seam = n(h >> 49, 100) < 22;
        if !buried && !seam {
            return Arc::from([]);
        }
        self.pockets.get_or_compute((gx, gz), || {
            let x = gx * POCKET_GRID + 32 + n(h, 128) as i32;
            let z = gz * POCKET_GRID + 32 + n(h >> 21, 128) as i32;
            let s = self.sea.column(x, z);
            if !deep(&s, 450.0) {
                return Arc::from([]);
            }
            let depth = s.water_depth();
            let floor = top(&s);
            let mut out = Vec::new();
            let rich_roll = |h: u64| n(mix(h ^ DIAMOND_TAG), 8) == 0;
            if buried {
                let ore = if depth > 700.0 && n(h >> 8, 100) < 6 {
                    Ore::Diamond
                } else {
                    match n(h >> 17, 10) {
                        0 | 1 => Ore::Gold,
                        2..=4 => Ore::Coal,
                        _ => Ore::Iron,
                    }
                };
                let diamond = ore == Ore::Diamond;
                let rich = diamond && rich_roll(h);
                let r = if diamond {
                    if rich { [2.5, 1.5, 2.3] } else { [1.8, 1.3, 1.9] }
                } else {
                    [(5 + n(h >> 12, 4)) as f64, 1.5, (3 + n(h >> 24, 3)) as f64]
                };
                let y = floor - 4 - n(h >> 36, 6) as i32;
                out.push(Pocket::new(Deposit::Buried, ore, x, y, z, r, n(h >> 45, 6283) as f64 / 1000.0, h));
            }
            if seam && depth >= 600.0 {
                let surface = |dx: i32, dz: i32| self.sea.column(x + dx, z + dz).surface_y;
                let (px, nx, pz, nz) = (surface(8, 0), surface(-8, 0), surface(0, 8), surface(0, -8));
                let hi = px.max(nx).max(pz.max(nz));
                let lo = px.min(nx).min(pz.min(nz));
                if hi - lo >= 12.0 {
                    let angle = (pz - nz).patan2(px - nx) + PI / 2.0;
                    let ore = if depth >= 700.0 && n(h >> 15, 100) < 12 {
                        Ore::Diamond
                    } else {
                        match n(h >> 24, 10) {
                            0 | 1 => Ore::Gold,
                            2..=4 => Ore::Redstone,
                            5 | 6 => Ore::Lapis,
                            _ => Ore::Iron,
                        }
                    };
                    let diamond = ore == Ore::Diamond;
                    let rich = diamond && rich_roll(h);
                    let r = if diamond {
                        if rich { [2.8, 1.7, 2.2] } else { [2.0, 1.4, 1.8] }
                    } else {
                        [(12 + n(h >> 31, 13)) as f64, 2.0, 2.5]
                    };
                    out.push(Pocket::new(Deposit::Seam, ore, x, floor - 2, z, r, angle, mix(h)));
                }
            }
            out.into()
        })
    }

    /// Java `view`'s vent pocket beside a black smoker: one smoker in three
    /// (one in two in a rich 2,048-block cell).
    fn vent(&self, s: &Stack) -> Option<Pocket> {
        if s.kind != Kind::Chimney {
            return None;
        }
        let h = mix(self.sea.seed ^ times(s.x, 71933) ^ times(s.z, 39317));
        let rich = n(mix(((s.x as i64 / 2048) ^ (s.z as i64 / 2048)) as u64), 8) == 0;
        if n(h, if rich { 2 } else { 3 }) != 0 {
            return None;
        }
        self.vents.get_or_compute((s.x, s.z, s.floor), || {
            let angle = n(h >> 11, 6283) as f64 / 1000.0;
            let r = s.radius as f64 * 1.6 + 6.0;
            let x = s.x + super::round(angle.pcos() * r);
            let z = s.z + super::round(angle.psin() * r);
            let c = self.sea.column(x, z);
            if !deep(&c, 360.0) {
                return None;
            }
            let ore = match n(h >> 24, 10) {
                0 | 1 => Ore::Gold,
                2 | 3 => Ore::Redstone,
                4 | 5 => Ore::Iron,
                _ => Ore::Copper,
            };
            let rx = if rich { 7.0 } else { (3 + n(h >> 31, 3)) as f64 };
            Some(Pocket::new(Deposit::Vent, ore, x, top(&c) + 1, z, [rx, 2.0, 3.0], angle, h))
        })
    }

    /// Java `lode`: up to twelve tries for a remote rift or vent floor over
    /// 725 deep (Java 850; 650 for 256 blocks round), growing a connected body from the
    /// exposed face nearest the centre, through the floor and up to three
    /// blocks under it, in the order of a hash.
    pub fn lode(&self, vents: &Vents, gx: i32, gz: i32) -> Option<Arc<Lode>> {
        self.lodes.get_or_compute((gx, gz), || {
            let h = self.cell_salt(LODE_TAG, gx, gz);
            for i in 0..12u64 {
                let q = mix(h.wrapping_add(i.wrapping_mul(39317)));
                let x = gx * WARP_GRID + 128 + n(q, 5888) as i32;
                let z = gz * WARP_GRID + 128 + n(q >> 23, 5888) as i32;
                let (fx, fz) = (x as f64, z as f64);
                let s = self.sea.column(x, z);
                if !deep(&s, 725.0) || (self.sea.rift(fx, fz) < 0.45 && self.sea.thermal(fx, fz) < 0.35) {
                    continue;
                }
                let remote = [(256, 0), (-256, 0), (0, 256), (0, -256)]
                    .iter()
                    .all(|&(dx, dz)| deep(&self.sea.column(x + dx, z + dz), 650.0));
                if !remote {
                    continue;
                }
                let rich = n(q >> 43, 10) == 0;
                let count = if rich { 64 + n(q >> 11, 33) } else { 18 + n(q >> 11, 19) } as usize;
                let radius = if rich { 6 } else { 4 };
                let mut scene = Vec::new();
                vents.near(x - radius, z - radius, x + radius, z + radius, false, &mut scene);
                let mut candidates = HashSet::new();
                let mut exposed = Vec::new();
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx * dx + dz * dz > radius * radius {
                            continue;
                        }
                        let c = self.sea.column(x + dx, z + dz);
                        if !deep(&c, 715.0) {
                            continue;
                        }
                        let floor = top(&c);
                        for dy in 0..=3 {
                            let p = (x + dx, floor - dy, z + dz);
                            if vents::core(&scene, p.0, p.1, p.2) {
                                continue;
                            }
                            candidates.insert(p);
                            if dy == 0 {
                                exposed.push(p);
                            }
                        }
                    }
                }
                if exposed.is_empty() {
                    continue;
                }
                exposed.sort_by_key(|p| {
                    let (ax, az) = ((p.0 - x) as i64, (p.2 - z) as i64);
                    ax * ax + az * az
                });
                // Grow a connected body from a visible face: finding one piece
                // leads to more.
                let order = |p: &(i32, i32, i32)| {
                    mix(q ^ times(p.0, 7319) ^ times(p.1, 8317) ^ times(p.2, 39317)) as i64
                };
                let first = exposed[0];
                let mut open = BinaryHeap::from([Reverse((order(&first), first))]);
                let mut queued = HashSet::from([first]);
                let mut blocks = Vec::new();
                while blocks.len() < count {
                    let Some(Reverse((_, p))) = open.pop() else { break };
                    blocks.push(p);
                    for d in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                        let next = (p.0 + d.0, p.1 + d.1, p.2 + d.2);
                        if candidates.contains(&next) && queued.insert(next) {
                            open.push(Reverse((order(&next), next)));
                        }
                    }
                }
                if blocks.len() < count {
                    continue;
                }
                return Some(Arc::new(Lode { x, z, blocks, rich }));
            }
            None
        })
    }

    /// The resource runs of sea column (x, z), whose top block is `floor`,
    /// into `out`: hidden ore and riftstone, then the visible clue patches and
    /// nodules (Java `OceanResourceNative.decorate`, in its order). `stacks`
    /// are the vents near the column, `prior` the runs the other set pieces
    /// already wrote here and `aprons` the vents' own among them.
    #[allow(clippy::too_many_arguments)]
    pub fn column(
        &self,
        vents: &Vents,
        stacks: &[Stack],
        x: i32,
        z: i32,
        floor: i32,
        prior: &[Band],
        aprons: &[Band],
        out: &mut Vec<Band>,
    ) {
        let depth = (SEA_LEVEL - 1 - floor) as f64;
        if depth < 350.0 {
            return;
        }
        let holds = |bands: &[Band], y: i32| bands.iter().any(|b| b.from <= y && y <= b.to);
        let core = |y: i32| vents::core(stacks, x, y, z);
        let start = out.len();

        // Hidden ore: buried and seam pockets, then vent pockets. (Pockets
        // within 8 blocks are kept for the clue patches too.)
        let near = |p: &Pocket| {
            let e = p.reach().max(8);
            (p.x - x).abs() <= e && (p.z - z).abs() <= e
        };
        let mut pockets: Vec<Pocket> = Vec::new();
        for gx in cell(x - 28, POCKET_GRID)..=cell(x + 28, POCKET_GRID) {
            for gz in cell(z - 28, POCKET_GRID)..=cell(z + 28, POCKET_GRID) {
                pockets.extend(self.pockets(gx, gz).iter().filter(|p| near(p)));
            }
        }
        pockets.extend(stacks.iter().filter_map(|s| self.vent(s)).filter(|p| near(p)));
        for p in &pockets {
            let low = (p.y as f64 - p.ry).floor() as i32;
            let high = (p.y as f64 + p.ry).ceil() as i32;
            for y in low..=high {
                if !p.contains(x, y, z) || core(y) {
                    continue;
                }
                // Ground, or for a vent pocket the smoker's own apron.
                if y <= floor || (p.kind == Deposit::Vent && holds(aprons, y)) {
                    out.push(Band { from: y, to: y, block: p.ore.block(y) });
                }
            }
        }

        // Riftstone lodes, in ground over 715 deep (Java 830).
        if depth >= 715.0 {
            for gx in cell(x - 6, WARP_GRID)..=cell(x + 6, WARP_GRID) {
                for gz in cell(z - 6, WARP_GRID)..=cell(z + 6, WARP_GRID) {
                    let Some(lode) = self.lode(vents, gx, gz) else { continue };
                    if (lode.x - x).abs() > 6 || (lode.z - z).abs() > 6 {
                        continue;
                    }
                    for &(bx, by, bz) in &lode.blocks {
                        if bx == x && bz == z && by <= floor && !core(by) {
                            out.push(Band { from: by, to: by, block: RIFTSTONE });
                        }
                    }
                }
            }
        }

        // The visible clues: clay and gravel over a buried pocket, on the bed
        // where nothing else was written.
        if !holds(prior, floor) && !holds(&out[start..], floor) && !core(floor) {
            for p in pockets.iter().filter(|p| p.kind == Deposit::Buried) {
                let (dx, dz) = (x - p.x, z - p.z);
                if dx * dx + dz * dz < 64 && n(mix(p.salt ^ times(x, 7319) ^ times(z, 8317)), 5) < 2 {
                    out.push(Band { from: floor, to: floor, block: if (dx + dz) % 3 == 0 { CLAY } else { GRAVEL } });
                }
            }
        }

        // Nodules, into open water on the bed.
        if (400.0..=720.0).contains(&depth) && !holds(prior, floor + 1) && !core(floor + 1) {
            for gx in cell(x - 750, FIELD_GRID)..=cell(x + 750, FIELD_GRID) {
                for gz in cell(z - 750, FIELD_GRID)..=cell(z + 750, FIELD_GRID) {
                    let Some(f) = self.field(gx, gz) else { continue };
                    if (f.x - x).abs() <= f.reach_x() && (f.z - z).abs() <= f.reach_z() && f.nodule(x, z) {
                        out.push(Band { from: floor + 1, to: floor + 1, block: NODULES });
                        return;
                    }
                }
            }
        }
    }
}
