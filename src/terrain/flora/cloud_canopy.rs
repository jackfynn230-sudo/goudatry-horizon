//! Broadleaf giants of the Cloud Canopy Highlands: the Java
//! `EpicCloudCanopyField` (revision `cloud_layered_crowns_cc3b_01158`), its
//! static ecology `EpicCloudCanopyEcology` (CC3) and `EpicCloudCanopyNative`.
//!
//! - **Sites:** one candidate per 32-block cell ([`Grid`]), every cell a
//!   candidate, in five cohorts: saplings (10 in 100: 18 to 45 tall, trunks 1
//!   to 2, crown radius 5 to 9), young trees (20: 45 to 95, 2 to 3, 12 to 19),
//!   giants (52: 150 to 205, 3 to 5, 25 to 34), great giants (15: 206 to 255,
//!   6 to 9, 34 to 43) and emergents (3: 270 to 285, 10 to 12, 44 to 51).
//! - **Ground:** the site and the trunk's corners (two blocks past it) are dry
//!   Cloud Canopy soil (no cliff, scree or bank variant), at most 6 blocks
//!   uneven, standing on the centre's ground; [`giants::footing`] carries the
//!   downhill trunk to the ground.
//! - **Spacing:** Java's own rule over four cells round: trunks keep
//!   `(w1 + w2) / 2 + 7` apart, and trees of similar height keep 0.46 of their
//!   two crown envelopes apart; a tree under 62 % of its neighbour's height may
//!   grow under its crown. The higher-ranked of a crowded pair stays.
//! - **Shape:** a square trunk tapering from 45 % of the height to a leader
//!   ending inside the crown at 86 %, buttress ribs, three-segment limbs (5 to 8
//!   for young trees; three tiers of 6 to 8 for giants) and ellipsoid leaf
//!   lobes: one crown plus a lobe per limb for young trees; for giants three
//!   broad leaf decks at 46, 67 and 86 % of the height with petal lobes, and a
//!   leaf-capped leader. Leaf edges are ragged in two-block patches. Trunk and
//!   limb logs carry their axis; some columns' logs are mossy up to 8 blocks.
//! - **Ecology (CC3):** a hanging-moss strand (6 to 32 long, at least 3 above
//!   the ground or water) under each lobe, climbing vines on 3 trunk faces in 4
//!   (from 5 blocks up over a quarter of the height, at most 38), epiphytes on
//!   every third limb's top, a fallen mossy log by 1 tree in 4 of 45 or more,
//!   and under the crowns moss caps (a 39-block field over 0.48), ferns, large
//!   ferns, brown mushrooms and epiphytes on clear ground.
//! - **Placement:** wood first, then leaves ([`Place::Soft`]: never into
//!   terrain, leaves never over wood), then moss, vines and floor plants
//!   ([`Place::Air`]), Java's priority wood > leaves > growth > floor plants.
//!   Every chunk a tree spans computes the same plan and writes its own part;
//!   a region's column is left to the region.
//!
//! Each tree's runs and ecology are built once ([`CanopyTree::shape`]) and
//! cached by cell. [`CanopyTree::planted`] makes the same tree from a chosen
//! size, for sapling growth.
//!
//! Dropped from Java: the LOD projector and preview (`project`,
//! `EpicCloudCanopyPreview`), whose Distant Horizons columns read the real
//! blocks here.


use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

use super::giants::{self, bound, jround, long, push_merged, Cache, Seg, Shape};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, ground_of, is_region, Family as Biome, Ground};
use super::super::fmath::Portable;
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::noise::{field01, mix, salt};
use super::super::World;

const LOG_X: &str = "goudatry:cloud_canopy_log[axis=x]";
const LOG_Y: &str = "goudatry:cloud_canopy_log[axis=y]";
const LOG_Z: &str = "goudatry:cloud_canopy_log[axis=z]";
const MOSSY_X: &str = "goudatry:mossy_cloud_canopy_log[axis=x]";
const MOSSY_Y: &str = "goudatry:mossy_cloud_canopy_log[axis=y]";
const MOSSY_Z: &str = "goudatry:mossy_cloud_canopy_log[axis=z]";
const LEAVES: &str = "goudatry:cloud_canopy_leaves[distance=1,persistent=true]";
const MOSS_TIP: &str = "goudatry:cloud_canopy_hanging_moss[tip=true]";
const MOSS_BODY: &str = "goudatry:cloud_canopy_hanging_moss[tip=false]";
const VINE_WEST: &str = "goudatry:cloud_canopy_vine[west=true]";
const VINE_EAST: &str = "goudatry:cloud_canopy_vine[east=true]";
const VINE_NORTH: &str = "goudatry:cloud_canopy_vine[north=true]";
const VINE_SOUTH: &str = "goudatry:cloud_canopy_vine[south=true]";
const EPIPHYTE: &str = "goudatry:cloud_canopy_epiphyte";
const FERN: &str = "goudatry:cloud_canopy_fern";
const LARGE_LOWER: &str = "minecraft:large_fern[half=lower]";
const LARGE_UPPER: &str = "minecraft:large_fern[half=upper]";
const MUSHROOM: &str = "minecraft:brown_mushroom";
const MOSS_BLOCK: &str = "minecraft:moss_block";

/// Every block the family's runs name. The first seven are the shapes' palette.
pub const BLOCKS: &[&str] = &[
    LOG_X, LOG_Y, LOG_Z, MOSSY_X, MOSSY_Y, MOSSY_Z, LEAVES, MOSS_TIP, MOSS_BODY, VINE_WEST, VINE_EAST, VINE_NORTH,
    VINE_SOUTH, EPIPHYTE, FERN, LARGE_LOWER, LARGE_UPPER, MUSHROOM, MOSS_BLOCK,
];
const PALETTE: &[&str] = &[LOG_X, LOG_Y, LOG_Z, MOSSY_X, MOSSY_Y, MOSSY_Z, LEAVES];
const P_LOG: u8 = 0;
const P_MOSSY: u8 = 3;
const P_LEAVES: u8 = 6;

pub const ENTRY: Entry = Entry { name: "cloud_canopy", blocks: BLOCKS, new: |w| Box::new(CloudCanopy::new(w)) };

/// Grid cell (Java `GRID`).
pub const GRID: i32 = 32;
/// The widest footprint: an emergent's 51-block radius, times 1.28, plus 2.
const REACH: i32 = 68;

const SITES: u64 = 0x434C_4F55_4454_5245; // "CLOUDTRE"
const FLOOR_MOSS: u64 = 0x464C_4F4F_524D_4F53; // "FLOORMOS"
const FLOOR_PLANTS: u64 = 0x464C_4F4F_5250_4C41; // "FLOORPLA"
/// Per-thread chunk memo tag.
const LOCAL: u64 = 0x434C_4F55_4C4F_4341; // "CLOULOCA"

/// A log's axis, as a palette offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X = 0,
    Y = 1,
    Z = 2,
}

/// One straight limb segment, relative to the trunk's base (Java `Limb`).
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    pub x0: f64,
    pub y0: f64,
    pub z0: f64,
    pub x1: f64,
    pub y1: f64,
    pub z1: f64,
    pub radius: f64,
    pub axis: Axis,
}

/// One ellipsoid leaf lobe, relative to the trunk's base (Java `Lobe`).
#[derive(Clone, Copy, Debug)]
pub struct Lobe {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub rx: f64,
    pub ry: f64,
    pub rz: f64,
}

/// One planned tree: its trunk, limbs and lobes. `radius` is the footprint's.
#[derive(Clone, Debug)]
pub struct CanopyTree {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub height: i32,
    pub width: i32,
    pub radius: i32,
    pub hash: u64,
    pub limbs: Vec<Limb>,
    pub crowns: Vec<Lobe>,
}

impl Footprinted for CanopyTree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.radius)
    }
}

/// A cohort draw (Java `Candidate`): size, crown radius, footprint and rank.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    height: i32,
    width: i32,
    radius: i32,
    footprint: i32,
    rank: u64,
}

impl Candidate {
    fn of(hash: u64) -> Self {
        let h = hash;
        let (height, width, radius) = match bound(mix(h ^ 31), 100) {
            0..10 => (18 + bound(mix(h ^ 41), 28), 1 + bound(mix(h ^ 43), 2), 5 + bound(mix(h ^ 47), 5)),
            10..30 => (45 + bound(mix(h ^ 41), 51), 2 + bound(mix(h ^ 43), 2), 12 + bound(mix(h ^ 47), 8)),
            30..82 => (150 + bound(mix(h ^ 41), 56), 3 + bound(mix(h ^ 43), 3), 25 + bound(mix(h ^ 47), 10)),
            82..97 => (206 + bound(mix(h ^ 41), 50), 6 + bound(mix(h ^ 43), 4), 34 + bound(mix(h ^ 47), 10)),
            _ => (270 + bound(mix(h ^ 41), 16), 10 + bound(mix(h ^ 43), 3), 44 + bound(mix(h ^ 47), 8)),
        };
        Self { height, width, radius, footprint: envelope(height, radius), rank: mix(h ^ 0x5241_4E4B) }
    }
}

/// The footprint radius: every crown deck of a giant stays inside 1.28 times
/// its nominal radius; young trees keep their single crown's.
fn envelope(height: i32, radius: i32) -> i32 {
    let e = if height >= 150 { radius as f64 * 1.28 } else { radius as f64 };
    e.ceil() as i32 + 2
}

/// A rooted candidate (Java `Root`): the cohort draw on admitted ground.
#[derive(Clone, Copy, Debug)]
struct Root {
    x: i32,
    z: i32,
    floor: i32,
    hash: u64,
    c: Candidate,
}

/// What hangs, climbs or lies around one tree (Java `EpicCloudCanopyEcology.Feature`).
#[derive(Clone, Copy, Debug)]
pub enum Growth {
    /// A hanging-moss strand `from..=to`, its tip at `from`.
    Moss { from: i32, to: i32 },
    /// A vine `from..=to` on one face.
    Vine { from: i32, to: i32, block: &'static str },
    /// An epiphyte at `y`, on a limb's top.
    Epiphyte { y: i32 },
    /// A fallen mossy log on each column's own ground.
    Fallen { block: &'static str },
}

/// A tree's built runs and growth.
pub struct CanopyShape {
    pub shape: Shape,
    pub growth: Vec<(Footprint, Growth)>,
}

impl CanopyTree {
    /// A tree of a chosen size, for sapling growth (Java `planted`): `None`
    /// outside the grammar's sizes (height 18 to 285, trunk 1 to 12, crown
    /// radius 5 to 51) or the world's height.
    pub fn planted(x: i32, z: i32, floor: i32, height: i32, width: i32, radius: i32, hash: u64) -> Option<Self> {
        if !(18..=285).contains(&height) || !(1..=12).contains(&width) || !(5..=51).contains(&radius) || floor + height + 2 >= MAX_Y {
            return None;
        }
        Some(Self::geometry(x, z, floor, height, width, radius, envelope(height, radius), hash))
    }

    /// Java `geometry`: limbs and lobes from the size and hash.
    #[allow(clippy::too_many_arguments)]
    fn geometry(x: i32, z: i32, floor: i32, height: i32, width: i32, radius: i32, footprint: i32, hash: u64) -> Self {
        let (h, w, r) = (height as f64, width as f64, radius as f64);
        let mut limbs = Vec::new();
        let mut crowns = Vec::new();
        let limb = |limbs: &mut Vec<Limb>, x: f64, z: f64, start_y: f64, end_y: f64| {
            let axis = if x.abs() > z.abs() { Axis::X } else { Axis::Z };
            for segment in 0..3 {
                let (a, b) = (segment as f64 / 3.0, (segment + 1) as f64 / 3.0);
                limbs.push(Limb {
                    x0: x * a,
                    y0: start_y + (end_y - start_y) * a,
                    z0: z * a,
                    x1: x * b,
                    y1: start_y + (end_y - start_y) * b,
                    z1: z * b,
                    radius: (w * 0.40 * (1.0 - a)).max(0.7),
                    axis,
                });
            }
        };
        let phase = bound(mix(hash ^ 61), 4096) as f64 * PI / 2048.0;
        if height < 150 {
            crowns.push(Lobe { x: 0.0, y: h * 0.85, z: 0.0, rx: r * 0.61, ry: h * 0.15, rz: r * 0.58 });
            let count = 5 + bound(mix(hash ^ 59), 4);
            for i in 0..count {
                let angle = phase + i as f64 * PI * 2.0 / count as f64;
                let salt = mix(hash ^ ((i + 1) as u64).wrapping_mul(9973));
                let reach = r * (0.48 + bound(salt, 13) as f64 / 100.0);
                let (lx, lz) = (angle.pcos() * reach, angle.psin() * reach);
                let end_y = h * (0.72 + bound(salt >> 11, 15) as f64 / 100.0);
                let start_y = h * (0.49 + bound(salt >> 19, 10) as f64 / 100.0);
                limb(&mut limbs, lx, lz, start_y, end_y);
                let ry = (h * (0.060 + bound(salt >> 27, 30) as f64 / 1000.0)).max(4.0);
                crowns.push(Lobe { x: lx, y: end_y + ry * 0.25, z: lz, rx: r * 0.38, ry, rz: r * 0.34 });
            }
        } else {
            // Three broad, vertically separated leaf decks of staggered petal
            // lobes, filling the limbs' span instead of one broccoli crown.
            for tier in 0..3u64 {
                let level = [0.46, 0.67, 0.86][tier as usize];
                let spread = [1.0, 1.0, 0.78][tier as usize];
                let ry = h * if tier == 2 { 0.070 } else { 0.052 };
                crowns.push(Lobe { x: 0.0, y: h * level, z: 0.0, rx: r * 0.78 * spread, ry, rz: r * 0.74 * spread });
                let count = 6 + bound(mix(hash ^ 59 ^ tier.wrapping_mul(31337)), 3);
                for i in 0..count {
                    let salt = mix(hash ^ ((i + 1) as u64).wrapping_mul(9973) ^ (tier + 1).wrapping_mul(0x4341_4E4F_5059));
                    let angle = phase + tier as f64 * 0.71 + i as f64 * PI * 2.0 / count as f64;
                    let reach = r * spread * (0.64 + bound(salt, 15) as f64 / 100.0);
                    let (lx, lz) = (angle.pcos() * reach, angle.psin() * reach);
                    let end_y = h * (level + (bound(salt >> 11, 9) - 4) as f64 / 100.0);
                    let start_y = h * (level - 0.14);
                    limb(&mut limbs, lx, lz, start_y, end_y);
                    crowns.push(Lobe { x: lx, y: end_y + ry * 0.25, z: lz, rx: r * 0.48 * spread, ry, rz: r * 0.44 * spread });
                }
            }
            // A leaf-capped emergent leader keeps the full height.
            crowns.push(Lobe { x: 0.0, y: h * 0.945, z: 0.0, rx: r * 0.36, ry: h * 0.055, rz: r * 0.34 });
        }
        Self { x, z, floor, height, width, radius: footprint, hash, limbs, crowns }
    }

    /// One past the highest block the tree writes (Java `top`).
    fn top(&self) -> i32 {
        self.floor + self.height + 1
    }

    /// Java `interval`: `low..high` (high exclusive) clipped to the tree, as an
    /// inclusive pair.
    fn interval(&self, low: i32, high: i32) -> Option<(i32, i32)> {
        let (lo, hi) = (low.max(self.floor + 1), high.min(self.top()));
        (hi > lo).then_some((lo, hi - 1))
    }

    /// Column (x, z)'s wood (with axis) and leaf intervals (Java `bands` before
    /// merging), wood in Java's order: trunk, buttress, limbs.
    fn column(&self, x: i32, z: i32, wood: &mut Vec<(i32, i32, Axis)>, leaves: &mut Vec<(i32, i32)>) {
        let (dx, dz) = (x - self.x, z - self.z);
        let (h, w) = (self.height as f64, self.width);
        let floor = self.floor;
        // A square tapered trunk with raised buttress ribs; the leader ends
        // inside the central crown.
        if dx.abs() <= w && dz.abs() <= w {
            let limit = (h * 0.86) as i32;
            let mut begin = -1;
            for y in 1..=limit + 1 {
                let taper = ((y as f64 - h * 0.45) / (h * 0.41)).max(0.0);
                let width = ((w as f64 * (1.0 - 0.76 * taper)).ceil() as i32).max(1);
                let lo = -width / 2;
                let hi = lo + width - 1;
                let trunk = y <= limit && (lo..=hi).contains(&dx) && (lo..=hi).contains(&dz);
                if trunk && begin < 0 {
                    begin = y;
                }
                if !trunk && begin >= 0 {
                    if let Some((a, b)) = self.interval(floor + begin, floor + y) {
                        wood.push((a, b, Axis::Y));
                    }
                    begin = -1;
                }
            }
            let root = dx.abs() + dz.abs();
            if (dx.abs() <= 1 || dz.abs() <= 1) && root <= w {
                if let Some((a, b)) = self.interval(floor + 1, floor + 2.max(12 - root)) {
                    wood.push((a, b, Axis::Y));
                }
            }
        }
        let (fx, fz) = (dx as f64, dz as f64);
        for limb in &self.limbs {
            let (vx, vy, vz) = (limb.x1 - limb.x0, limb.y1 - limb.y0, limb.z1 - limb.z0);
            let (wx, wz) = (fx - limb.x0, fz - limb.z0);
            let length = vx * vx + vy * vy + vz * vz;
            let dot = vx * wx + vz * wz;
            let a = 1.0 - vy * vy / length;
            if a < 1e-8 {
                continue;
            }
            let b = -2.0 * vy * dot / length;
            let c = wx * wx + wz * wz - dot * dot / length - limb.radius * limb.radius;
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                continue;
            }
            let (mut low, mut high) = ((-b - disc.sqrt()) / (2.0 * a), (-b + disc.sqrt()) / (2.0 * a));
            if vy > 1e-8 {
                low = low.max(-dot / vy);
                high = high.min((length - dot) / vy);
            } else if dot < 0.0 || dot > length {
                continue;
            }
            if let Some((a, b)) = self.interval(floor + (limb.y0 + low).ceil() as i32, floor + (limb.y0 + high).floor() as i32 + 1) {
                wood.push((a, b, limb.axis));
            }
        }
        for crown in &self.crowns {
            let (nx, nz) = ((fx - crown.x) / crown.rx, (fz - crown.z) / crown.rz);
            let d = nx * nx + nz * nz;
            if d > 1.0 {
                continue;
            }
            let ragged = mix(self.hash ^ long(x.div_euclid(2)).wrapping_mul(31337) ^ long(z.div_euclid(2)).wrapping_mul(9973)) & 7 == 0;
            if d > 0.92 && ragged {
                continue;
            }
            let half = crown.ry * (1.0 - d).sqrt();
            if let Some(i) = self.interval(floor + (crown.y - half).ceil() as i32, floor + (crown.y + half).floor() as i32 + 1) {
                leaves.push(i);
            }
        }
    }

    /// The tree's runs and growth (Java `bands`, `enrich` and the ecology's
    /// `make`): pure in the tree and `visible_top(x, z)`, the top block (ground
    /// or water) of a column, which hanging moss keeps 3 blocks above. Worldgen
    /// passes the terrain core's; sapling growth would pass the world's.
    pub fn shape(&self, visible_top: impl Fn(i32, i32) -> i32) -> CanopyShape {
        let w = self.width;
        let mut wood = Vec::new();
        let mut leaves = Vec::new();
        let shape = Shape::build(self.footprint(), PALETTE, |x, z, out| {
            wood.clear();
            leaves.clear();
            self.column(x, z, &mut wood, &mut leaves);
            // Mossy logs low on some columns away from the trunk's core.
            let (dx, dz) = ((x - self.x).abs(), (z - self.z).abs());
            let mossy = dx + dz >= 2.max(w / 2) && mix(self.hash ^ long(x).wrapping_mul(9973) ^ long(z).wrapping_mul(31337)) & 3 == 0;
            let split = self.floor + 8;
            for &(lo, hi, axis) in wood.iter() {
                let a = axis as u8;
                if mossy && lo <= split {
                    push_merged(out, Seg::new(lo, hi.min(split), P_MOSSY + a));
                    if hi > split {
                        push_merged(out, Seg::new(split + 1, hi, P_LOG + a));
                    }
                } else {
                    push_merged(out, Seg::new(lo, hi, P_LOG + a));
                }
            }
            leaves.sort_unstable();
            for &(lo, hi) in leaves.iter() {
                push_merged(out, Seg::new(lo, hi, P_LEAVES));
            }
        });
        let growth = self.growth(&shape, visible_top);
        CanopyShape { shape, growth }
    }

    /// Java `EpicCloudCanopyEcology.make`.
    fn growth(&self, shape: &Shape, visible_top: impl Fn(i32, i32) -> i32) -> Vec<(Footprint, Growth)> {
        let mut out = Vec::new();
        // Every hanging strand starts just under a real leaf band.
        for (i, crown) in self.crowns.iter().enumerate() {
            let h = mix(self.hash ^ ((i + 1) as u64).wrapping_mul(0x4D4F_5353));
            let angle = bound(h, 1024) as f64 * PI / 512.0;
            let x = self.x + jround(crown.x + angle.pcos() * crown.rx * 0.48);
            let z = self.z + jround(crown.z + angle.psin() * crown.rz * 0.48);
            let Some(top) = shape.column(x, z).iter().filter(|s| s.block == P_LEAVES).map(|s| s.low()).min() else {
                continue;
            };
            let length = 6 + bound(h >> 12, 27);
            let low = (visible_top(x, z) + 3).max(top - length);
            if top - low >= 3 {
                out.push((Footprint::column(x, z), Growth::Moss { from: low, to: top - 1 }));
            }
        }
        // Climbable vines on the untapered trunk's faces, each beside its log.
        let (w, h) = (self.width, self.height);
        let (lo, hi) = (-w / 2, -w / 2 + w - 1);
        let top = self.floor + 12.max((h as f64 * 0.32) as i32);
        let low = (self.floor + 5).max(top - 38.min(h / 4));
        let sides = [(hi + 1, 0, VINE_WEST), (lo - 1, 0, VINE_EAST), (0, hi + 1, VINE_NORTH), (0, lo - 1, VINE_SOUTH)];
        for (i, &(sx, sz, block)) in sides.iter().enumerate() {
            if mix(self.hash ^ ((i + 1) as u64).wrapping_mul(331)) & 3 != 0 && top > low {
                out.push((Footprint::column(self.x + sx, self.z + sz), Growth::Vine { from: low, to: top - 1, block }));
            }
        }
        // Epiphytes perch on the tops of horizontal and diagonal limbs.
        for branch in self.limbs.iter().skip(1).step_by(3) {
            let x = self.x + jround((branch.x0 + branch.x1) * 0.5);
            let z = self.z + jround((branch.z0 + branch.z1) * 0.5);
            let segs = shape.column(x, z);
            let mut limbs: Vec<&Seg> = segs.iter().filter(|s| s.block < P_LEAVES && s.block % 3 != Axis::Y as u8).collect();
            limbs.sort_unstable_by_key(|s| s.low());
            for s in limbs {
                let y = s.high() + 1;
                if y >= MAX_Y || segs.iter().any(|o| o.covers(y)) {
                    continue;
                }
                out.push((Footprint::column(x, z), Growth::Epiphyte { y }));
                break;
            }
        }
        // Fallen twigs and nurse wood inside the tree's own envelope.
        if h >= 45 && mix(self.hash ^ 0x4445_4144_574F_4F44) & 3 == 0 {
            let offset = (self.radius as f64 * 0.38) as i32;
            let length = 3.max(14.min((self.radius as f64 * 0.35) as i32));
            let (x, z) = (self.x + offset, self.z + offset);
            let along_x = self.hash & 1 == 0;
            let area = Footprint::new(x, z, x + if along_x { length } else { 0 }, z + if along_x { 0 } else { length });
            out.push((area, Growth::Fallen { block: if along_x { MOSSY_X } else { MOSSY_Z } }));
        }
        out
    }
}

/// The `cloud_canopy` family.
pub struct CloudCanopy {
    world: World,
    trees: Trees<CanopyTree>,
    /// Each cell's root: the one-level lookups of [`Self::plan`]'s spacing.
    roots: Memo<(i32, i32), Option<Root>>,
    shapes: Cache<CanopyShape>,
    biome: u16,
    floor_moss: u64,
    floor_plants: u64,
}

impl CloudCanopy {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, SITES, GRID, Spacing::uniform(0));
        Self {
            world: world.clone(),
            trees: Trees::new(grid, REACH, 4096),
            roots: Memo::new(8192),
            shapes: Cache::new(48),
            biome: family(Biome::CloudCanopyHighlands),
            floor_moss: salt(world.seed, FLOOR_MOSS),
            floor_plants: salt(world.seed, FLOOR_PLANTS),
        }
    }

    /// Dry highland soil: the Cloud Canopy (no cliff, scree or bank variant),
    /// with no water over it. Java: the biome, dry, and grass, dirt, coarse
    /// dirt, podzol or moss on top.
    fn soil(&self, p: &Probe) -> bool {
        base_of(p.biome) == self.biome && !p.wet && !p.sample.ocean() && matches!(ground_of(p.biome), None | Some(Ground::Riverside))
    }

    /// Java `root`: the cell's cohort draw, if its trunk has ground.
    fn root(&self, cx: i32, cz: i32) -> Option<Root> {
        self.roots.get_or_compute((cx, cz), || {
            let s = self.trees.grid.site(cx, cz);
            if base_of(super::biome(&self.world, s.x, s.z)) != self.biome {
                return None;
            }
            let c = Candidate::of(s.hash);
            let centre = probe(&self.world, s.x, s.z);
            if !self.soil(&centre) {
                return None;
            }
            let (mut low, mut high) = (centre.floor, centre.floor);
            let edge = c.width / 2 + 2;
            for (dx, dz) in [(-edge, -edge), (-edge, edge), (edge, -edge), (edge, edge)] {
                let corner = probe(&self.world, s.x + dx, s.z + dz);
                if !self.soil(&corner) {
                    return None;
                }
                low = low.min(corner.floor);
                high = high.max(corner.floor);
            }
            (high - low <= 6 && centre.floor + c.height + 9 < MAX_Y).then_some(Root { x: s.x, z: s.z, floor: centre.floor, hash: s.hash, c })
        })
    }

    /// The pure plan for one site (Java `create`): rooted, and not crowded by
    /// a higher-ranked rooted neighbour.
    fn plan(&self, s: &Site) -> Option<CanopyTree> {
        let root = self.root(s.cx, s.cz)?;
        let p = root.c;
        for dz in -4..=4 {
            for dx in -4..=4 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let Some(other) = self.root(s.cx.wrapping_add(dx), s.cz.wrapping_add(dz)) else { continue };
                let q = other.c;
                // A shorter cohort may recruit under a giant's high crown;
                // similar trees overlap leaf edges, trunks keep clear.
                let understory = (p.height.min(q.height) as f64) < p.height.max(q.height) as f64 * 0.62;
                let trunks = (p.width + q.width) as f64 * 0.5 + 7.0;
                let min = if understory { trunks } else { trunks.max(0.46 * (p.footprint + q.footprint) as f64) };
                let (ox, oz) = ((root.x - other.x) as f64, (root.z - other.z) as f64);
                if ox * ox + oz * oz >= min * min {
                    continue;
                }
                if q.rank > p.rank || (q.rank == p.rank && (dx < 0 || (dx == 0 && dz < 0))) {
                    return None;
                }
            }
        }
        Some(CanopyTree::geometry(root.x, root.z, root.floor, p.height, p.width, p.radius, p.footprint, root.hash))
    }

    /// The top block (ground or water) of a column, from the terrain core.
    fn visible_top(&self, x: i32, z: i32) -> i32 {
        let p = probe(&self.world, x, z);
        if p.wet { p.sample.water_y.map_or(p.floor, |w| w.ceil() as i32 - 1) } else { p.floor }
    }

    /// The trees overlapping the chunk with their shapes, per thread.
    fn near(&self, chunk: &ChunkInfo) -> Rc<Vec<(Arc<CanopyTree>, Arc<CanopyShape>)>> {
        giants::per_chunk(LOCAL, self.world.seed, (chunk.min_x, chunk.min_z), || {
            let area = chunk.area();
            let mut out = Vec::new();
            for (cx, cz) in self.trees.grid.cells(area, self.trees.reach()) {
                if let Some(t) = self.trees.tree(cx, cz, |s| self.plan(s)) {
                    if t.footprint().overlaps(&area) {
                        let shape = self.shapes.get_or_build((cx, cz), || t.shape(|x, z| self.visible_top(x, z)));
                        out.push((t, shape));
                    }
                }
            }
            out
        })
    }
}

impl Family for CloudCanopy {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let near = self.near(column.chunk);
        let start = out.len();
        let mut inside = false;
        let mut shaded = false;
        // Wood and leaves of every tree first, then the growth: wood over
        // leaves over growth, whichever tree they belong to.
        for (t, cs) in near.iter() {
            if !cs.shape.area.contains(x, z) {
                continue;
            }
            inside = true;
            cs.shape.runs(x, z, Place::Soft, out);
            shaded |= cs.shape.column(x, z).iter().any(|s| s.block == P_LEAVES);
            giants::footing(&cs.shape, x, z, t.floor, floor, |b| b < P_LEAVES, out);
        }
        if !inside {
            return;
        }
        let soil = base_of(column.biome) == self.biome
            && !column.wet
            && !column.sample.ocean()
            && matches!(ground_of(column.biome), None | Some(Ground::Riverside));
        for (_, cs) in near.iter() {
            if !cs.shape.area.contains(x, z) {
                continue;
            }
            for (area, g) in &cs.growth {
                if !area.contains(x, z) {
                    continue;
                }
                match *g {
                    Growth::Moss { from, to } => {
                        out.push(Run::air(from, from, MOSS_TIP));
                        if to > from {
                            out.push(Run::air(from + 1, to, MOSS_BODY));
                        }
                    }
                    Growth::Vine { from, to, block } => out.push(Run::air(from, to, block)),
                    Growth::Epiphyte { y } => out.push(Run::air(y, y, EPIPHYTE)),
                    Growth::Fallen { block } => {
                        if soil {
                            out.push(Run::soft(floor + 1, floor + 1, block));
                        }
                    }
                }
            }
        }
        // The shaded forest floor: moss caps, ferns, mushrooms, epiphytes.
        if !soil || !shaded {
            return;
        }
        if field01(self.floor_moss, x as f64, z as f64, 39.0) > 0.48 {
            out.push(Run::soil(floor, floor, MOSS_BLOCK));
        }
        let y = floor + 1;
        if out[start..].iter().any(|r| r.low() <= y + 2 && r.high() >= y) {
            return;
        }
        let n = bound(mix(self.floor_plants ^ long(x).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ long(z).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)), 53);
        match n {
            0..8 => out.push(Run::air(y, y, FERN)),
            8..11 => out.push(Run::pair(y, LARGE_LOWER, LARGE_UPPER, Place::Air)),
            11 => out.push(Run::air(y, y, MUSHROOM)),
            12 => out.push(Run::air(y, y, EPIPHYTE)),
            _ => {}
        }
    }
}
