//! Shared pieces of the broadleaf families (woodland, tall birch, dark forest,
//! open land, cherry, pale garden, pale moss, forest rocks and the habitat
//! scenes): Java-style hashing, the ground a tree may root in, block-state
//! tables, a voxel box with leaf-distance growth (Java's breadth-first
//! `distances` pass), a per-chunk list of planned trees and a run builder that
//! merges a column's cells into runs.
//!
//! Every leaf these families place is `persistent=true` with the distance the
//! Java model computed (its breadth-first pass still decides which leaves are
//! kept: a leaf more than six steps from wood is dropped, as in Java).

use std::collections::VecDeque;
use std::sync::Arc;

use super::super::biomes::{ground_of, is_region, Ground};
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::World;
use super::sites::{Probe, Relief};
use super::{probe, ChunkInfo, Footprint, Footprinted, Place, Run, Site, Trees};

/// Java `Long.remainderUnsigned(h, n)`.
#[inline]
pub(super) fn bound(h: u64, n: u64) -> i32 {
    (h % n.max(1)) as i32
}

/// Java's sign-extended `(long) v`.
#[inline]
pub(super) fn sx(v: i32) -> u64 {
    v as i64 as u64
}

/// Java `(long) v * k`.
#[inline]
pub(super) fn lmul(v: i32, k: u64) -> u64 {
    sx(v).wrapping_mul(k)
}

/// Java `h ^ ((long) x << 32) ^ z`: the per-column draw of a tree's hash.
#[inline]
pub(super) fn spot(h: u64, x: i32, z: i32) -> u64 {
    h ^ ((x as i64) << 32) as u64 ^ sx(z)
}

/// A family's cell hash, Java style: `mix(seed ^ salt ^ mix(x * K1) ^ mix(z * K2))`.
#[inline]
pub(super) fn cell_hash(seed: u64, salt: u64, x: i32, z: i32) -> u64 {
    use super::super::noise::mix;
    mix(seed ^ salt ^ mix(lmul(x, 0x9E37_79B9_7F4A_7C15)) ^ mix(lmul(z, 0xC2B2_AE3D_27D4_EB4F)))
}

/// Ground a tree may root in, by the column's biome: not a region's, and the
/// biome's own soil (grass, dirt, coarse dirt, podzol) or the riverside band
/// (moss, coarse dirt and mud among the grass), never cliffs, scree or banks.
pub(super) fn tree_soil(biome: u16) -> bool {
    !is_region(biome) && matches!(ground_of(biome), None | Some(Ground::Riverside))
}

/// A dry land column: no sea, river, lake or waterfall over its floor.
pub(super) fn dry(p: &Probe) -> bool {
    !p.wet && !p.sample.ocean() && p.sample.falling_from.is_none()
}

/// A tree `height` tall on ground no higher than `high` stays under the world top.
pub(super) fn fits(high: i32, height: i32) -> bool {
    high + height + 4 < MAX_Y
}

/// The relief under `root` and the columns `cols`, or `None` as soon as one
/// fails `ok` (Java's root-plus-corners footprint survey).
pub(super) fn survey(world: &World, root: &Probe, cols: impl IntoIterator<Item = (i32, i32)>, mut ok: impl FnMut(&Probe) -> bool) -> Option<Relief> {
    if !ok(root) {
        return None;
    }
    let mut relief = Relief { low: root.floor, high: root.floor };
    for (x, z) in cols {
        let p = probe(world, x, z);
        if !ok(&p) {
            return None;
        }
        relief.low = relief.low.min(p.floor);
        relief.high = relief.high.max(p.floor);
    }
    Some(relief)
}

/// The four corners of a footprint.
pub(super) fn corners(f: Footprint) -> [(i32, i32); 4] {
    [(f.min_x, f.min_z), (f.max_x, f.min_z), (f.min_x, f.max_z), (f.max_x, f.max_z)]
}

/// Whether any quart within `reach` blocks of the chunk has a biome passing `f`:
/// the cheap test before planning trees that may reach in from a neighbour.
/// The quart biomes are memoised, so this costs no terrain samples once the
/// neighbours are known.
pub(super) fn near(chunk: &ChunkInfo, reach: i32, f: impl Fn(u16) -> bool) -> bool {
    if chunk.any_biome(&f) {
        return true;
    }
    let (qx0, qx1) = ((chunk.min_x - reach) >> 2, (chunk.min_x + 15 + reach) >> 2);
    let (qz0, qz1) = ((chunk.min_z - reach) >> 2, (chunk.min_z + 15 + reach) >> 2);
    let inside = |qx: i32, qz: i32| (chunk.min_x >> 2..=(chunk.min_x + 15) >> 2).contains(&qx) && (chunk.min_z >> 2..=(chunk.min_z + 15) >> 2).contains(&qz);
    for qz in qz0..=qz1 {
        for qx in qx0..=qx1 {
            if !inside(qx, qz) && f(super::biome(chunk.world, qx * 4, qz * 4)) {
                return true;
            }
        }
    }
    false
}

/// The planned trees whose footprints overlap each chunk, memoised per chunk so
/// a column's lookup is one memo hit and a few rectangle tests.
pub(super) struct Local<T> {
    chunks: Memo<(i32, i32), Arc<Vec<Arc<T>>>>,
}

impl<T: Footprinted + Send + Sync> Local<T> {
    pub fn new() -> Self {
        Self { chunks: Memo::new(2048) }
    }

    /// The trees overlapping the chunk whose lowest corner is (min_x, min_z).
    pub fn get(&self, trees: &Trees<T>, min_x: i32, min_z: i32, plan: impl Fn(&Site) -> Option<T>) -> Arc<Vec<Arc<T>>> {
        self.chunks.get_or_compute((min_x, min_z), || {
            let area = Footprint::new(min_x, min_z, min_x + 15, min_z + 15);
            let mut v = Vec::new();
            for (cx, cz) in trees.grid.cells(area, trees.reach()) {
                if let Some(t) = trees.tree(cx, cz, &plan) {
                    if t.footprint().overlaps(&area) {
                        v.push(t);
                    }
                }
            }
            Arc::new(v)
        })
    }
}

/// Builds a column's runs from cells given bottom to top, merging neighbours
/// with the same block and placement. Flushes on drop.
pub(super) struct Cells<'a> {
    out: &'a mut Vec<Run>,
    cur: Option<Run>,
}

impl<'a> Cells<'a> {
    pub fn new(out: &'a mut Vec<Run>) -> Self {
        Self { out, cur: None }
    }

    /// One cell of `block` at `y`.
    pub fn put(&mut self, y: i32, block: &'static str, place: Place) {
        if let Some(c) = &mut self.cur {
            if c.to + 1 == y && c.block == block && c.place == place && c.cap.is_none() && !c.whole {
                c.to = y;
                return;
            }
        }
        self.flush();
        self.cur = Some(Run::new(y, y, block, place));
    }

    /// A finished run (two-block plants, capped runs).
    pub fn run(&mut self, r: Run) {
        self.flush();
        self.out.push(r);
    }

    fn flush(&mut self) {
        if let Some(c) = self.cur.take() {
            self.out.push(c);
        }
    }
}

impl Drop for Cells<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

/// The six face neighbours.
const STEPS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

/// A tree's voxel box: `side` by `side` columns from (min_x, min_z), `height`
/// layers from `min_y`, one code per cell (0 is empty), laid out as Java's
/// `(dy * side + dz) * side + dx`.
pub(super) struct Voxels {
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub side: i32,
    pub height: i32,
    pub data: Vec<u16>,
}

impl Voxels {
    pub fn new(min_x: i32, min_y: i32, min_z: i32, side: i32, height: i32) -> Self {
        let n = (side * side * height.max(0)) as usize;
        Self { min_x, min_y, min_z, side, height: height.max(0), data: vec![0; n] }
    }

    #[inline]
    pub fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let (dx, dy, dz) = (x - self.min_x, y - self.min_y, z - self.min_z);
        if dx < 0 || dx >= self.side || dz < 0 || dz >= self.side || dy < 0 || dy >= self.height {
            return None;
        }
        Some(((dy * self.side + dz) * self.side + dx) as usize)
    }

    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> u16 {
        self.index(x, y, z).map_or(0, |i| self.data[i])
    }

    #[inline]
    pub fn put(&mut self, x: i32, y: i32, z: i32, code: u16) {
        if let Some(i) = self.index(x, y, z) {
            self.data[i] = code;
        }
    }

    /// The block position of cell `i`.
    #[inline]
    pub fn pos(&self, i: usize) -> (i32, i32, i32) {
        let i = i as i32;
        let s = self.side;
        (self.min_x + i % s, self.min_y + i / (s * s), self.min_z + (i / s) % s)
    }

    /// Java's leaf-distance pass: breadth first from every `source` cell through
    /// cells holding `leaf`, at most six steps; each reached leaf becomes
    /// `code(distance)`, every unreached one empty.
    pub fn grow(&mut self, source: impl Fn(u16) -> bool, leaf: u16, code: impl Fn(i32) -> u16) {
        let n = self.data.len();
        let mut dist = vec![-1i8; n];
        let mut queue = VecDeque::new();
        for i in 0..n {
            if source(self.data[i]) {
                dist[i] = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let d = dist[i];
            if d >= 6 {
                continue;
            }
            let (x, y, z) = self.pos(i);
            for (sx, sy, sz) in STEPS {
                if let Some(j) = self.index(x + sx, y + sy, z + sz) {
                    if self.data[j] == leaf && dist[j] < 0 {
                        dist[j] = d + 1;
                        queue.push_back(j);
                    }
                }
            }
        }
        for i in 0..n {
            if self.data[i] == leaf {
                self.data[i] = if dist[i] > 0 { code(dist[i] as i32) } else { 0 };
            }
        }
    }
}

/// One piece of a broadleaf tree, before its species picks the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Log(Axis),
    /// Leaves at this distance from wood (1..6).
    Leaves(i32),
    /// Leaf litter facing `LITTER[i]`.
    Litter(usize),
    Nest,
    Vine,
    RedMushroom,
    BrownMushroom,
}

/// Writes a tree's parts in one column (`(from, to, part)`, inclusive, in any
/// order) as runs, each part's block and placement from `block`.
pub(super) fn emit(parts: &mut [(i32, i32, Part)], out: &mut Vec<Run>, block: impl Fn(Part) -> (&'static str, Place)) {
    parts.sort_by_key(|p| p.0);
    let mut cells = Cells::new(out);
    for &(from, to, part) in parts.iter() {
        let (b, place) = block(part);
        for y in from..=to {
            cells.put(y, b, place);
        }
    }
}

/// The usual block and placement of a part: wood, leaves and nests soft;
/// litter, vines and mushrooms only into air.
pub(super) fn standard(part: Part, log: &[&'static str; 3], leaves: &[&'static str; 6]) -> (&'static str, Place) {
    match part {
        Part::Log(a) => (log[a as usize], Place::Soft),
        Part::Leaves(d) => (leaf(leaves, d), Place::Soft),
        Part::Litter(i) => (LITTER[i & 3], Place::Air),
        Part::Nest => (BEE_NEST, Place::Soft),
        Part::Vine => (VINE_EAST, Place::Air),
        Part::RedMushroom => (RED_MUSHROOM, Place::Air),
        Part::BrownMushroom => (BROWN_MUSHROOM, Place::Air),
    }
}

/// Log axes, the index into a `log3!` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    X = 0,
    Y = 1,
    Z = 2,
}

macro_rules! log3 {
    ($name:literal) => {
        [
            concat!("minecraft:", $name, "[axis=x]"),
            concat!("minecraft:", $name, "[axis=y]"),
            concat!("minecraft:", $name, "[axis=z]"),
        ]
    };
}

macro_rules! leaves6 {
    ($name:literal) => {
        [
            concat!("minecraft:", $name, "[distance=1,persistent=true]"),
            concat!("minecraft:", $name, "[distance=2,persistent=true]"),
            concat!("minecraft:", $name, "[distance=3,persistent=true]"),
            concat!("minecraft:", $name, "[distance=4,persistent=true]"),
            concat!("minecraft:", $name, "[distance=5,persistent=true]"),
            concat!("minecraft:", $name, "[distance=6,persistent=true]"),
        ]
    };
}

pub(super) const OAK_LOG: [&str; 3] = log3!("oak_log");
pub(super) const BIRCH_LOG: [&str; 3] = log3!("birch_log");
pub(super) const DARK_OAK_LOG: [&str; 3] = log3!("dark_oak_log");
pub(super) const CHERRY_LOG: [&str; 3] = log3!("cherry_log");
pub(super) const PALE_OAK_LOG: [&str; 3] = log3!("pale_oak_log");
pub(super) const SPRUCE_LOG: [&str; 3] = log3!("spruce_log");

pub(super) const OAK_LEAVES: [&str; 6] = leaves6!("oak_leaves");
pub(super) const BIRCH_LEAVES: [&str; 6] = leaves6!("birch_leaves");
pub(super) const DARK_OAK_LEAVES: [&str; 6] = leaves6!("dark_oak_leaves");
pub(super) const CHERRY_LEAVES: [&str; 6] = leaves6!("cherry_leaves");
pub(super) const PALE_OAK_LEAVES: [&str; 6] = leaves6!("pale_oak_leaves");
pub(super) const SPRUCE_LEAVES: [&str; 6] = leaves6!("spruce_leaves");
pub(super) const AZALEA_LEAVES: [&str; 6] = leaves6!("azalea_leaves");
pub(super) const FLOWERING_AZALEA_LEAVES: [&str; 6] = leaves6!("flowering_azalea_leaves");

/// A leaf of `set` at distance `d` (clamped to 1..6).
#[inline]
pub(super) fn leaf(set: &[&'static str; 6], d: i32) -> &'static str {
    set[(d.clamp(1, 6) - 1) as usize]
}

/// Four-segment leaf litter piles, facing north, east, south, west.
pub(super) const LITTER: [&str; 4] = [
    "minecraft:leaf_litter[facing=north,segment_amount=4]",
    "minecraft:leaf_litter[facing=east,segment_amount=4]",
    "minecraft:leaf_litter[facing=south,segment_amount=4]",
    "minecraft:leaf_litter[facing=west,segment_amount=4]",
];
/// A south-facing bee nest (empty: worldgen runs here place block states only).
pub(super) const BEE_NEST: &str = "minecraft:bee_nest[facing=south,honey_level=0]";
/// A vine hanging on its east face (the stump of a fallen oak to its east).
pub(super) const VINE_EAST: &str = "minecraft:vine[east=true,north=false,south=false,up=false,west=false]";
pub(super) const RED_MUSHROOM: &str = "minecraft:red_mushroom";
pub(super) const BROWN_MUSHROOM: &str = "minecraft:brown_mushroom";
pub(super) const SHORT_GRASS: &str = "minecraft:short_grass";
pub(super) const TALL_GRASS_LOWER: &str = "minecraft:tall_grass[half=lower]";
pub(super) const TALL_GRASS_UPPER: &str = "minecraft:tall_grass[half=upper]";

/// Concatenates block tables into one `BLOCKS` array of exactly `N` names
/// (a compile-time error otherwise).
pub(super) const fn join<const N: usize>(parts: &[&[&'static str]]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut k = 0;
    let mut i = 0;
    while i < parts.len() {
        let p = parts[i];
        let mut j = 0;
        while j < p.len() {
            assert!(k < N, "join: more names than N");
            out[k] = p[j];
            k += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(k == N, "join: fewer names than N");
    out
}
