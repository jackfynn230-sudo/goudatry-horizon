//! Shared helpers of the warm and wet families (pass 3, agent 3): jungle,
//! bamboo, savanna, mangrove, shore trees, island fungi and small mushrooms.
//!
//! - [`Col`] / [`col`]: one column as the Java plans read it (`EpicLodSurface.Column`):
//!   floor, visible top (the water surface over a wet floor), biome, ocean.
//! - [`soil`] and [`firm`]: the Java bed-block tests (`grass_block`, `dirt`,
//!   `podzol`... ) answered from the ground class, since the surface rules'
//!   patches can't be read before the blocks exist: a ground-class variant's
//!   ground is rock (cliffs), gravel (scree) or sand and clay (banks).
//! - [`owned_near`]: the cheap `touches` test, the chunk's quart biomes and a
//!   ring of quarts as wide as the family's reach (a tree rooted in an owned biome
//!   next door can still lean into the chunk).
//! - [`ChunkTrees`]: a family's trees overlapping one chunk, looked up once per
//!   chunk instead of once per column (a cache only).
//! - [`Cell`] and [`emit`]: one block per height in a column, the highest rank
//!   winning (Java's `merge` / `resolveOverlap`), written as runs.
//! - [`Lattice`]: a 5 by 5 grid of probes under a large footprint, for its low,
//!   high and water-cover heights and a conservative local top (Java sampled all
//!   289 columns of a mangrove or shore tree; this samples 25).

use std::sync::Arc;

use super::{probe, ChunkInfo, Footprinted, Place, Run, Site, Trees};
use super::super::biomes::{base_of, ground_of, is_region, Ground};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;

/// `n`-way draw from a hash (Java `Long.remainderUnsigned`).
#[inline]
pub fn bound(h: u64, n: u32) -> i32 {
    (h % n.max(1) as u64) as i32
}

/// The hash of integer point (x, z) under `salt` (Java's per-field `hash(x, z)`).
#[inline]
pub fn hash2(salt: u64, x: i32, z: i32) -> u64 {
    mix(salt
        ^ mix((x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ mix((z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)))
}

/// Java's `(long)x << 32 ^ z` position key.
#[inline]
pub fn xz(x: i32, z: i32) -> u64 {
    (((x as i64) << 32) ^ (z as i64)) as u64
}

/// One column as a plan reads it.
#[derive(Clone, Copy, Debug)]
pub struct Col {
    /// The top solid block.
    pub floor: i32,
    /// The visible top: the top water block over a wet floor, else the floor.
    pub top: i32,
    /// Surface biome index (with ground variants and region biomes).
    pub biome: u16,
    pub wet: bool,
    pub ocean: bool,
}

impl Col {
    /// Water depth over the floor (0 when dry).
    pub fn depth(&self) -> i32 {
        self.top - self.floor
    }
}

/// Column (x, z) from the terrain core.
pub fn col(world: &World, x: i32, z: i32) -> Col {
    let p = probe(world, x, z);
    let top = if p.wet { p.sample.water_y.map_or(p.floor, |w| w.ceil() as i32 - 1).max(p.floor) } else { p.floor };
    Col { floor: p.floor, top, biome: p.biome, wet: p.wet, ocean: p.sample.ocean() }
}

/// A vegetated soil top (Java's `grass_block`, `dirt`, `coarse_dirt`, `podzol`,
/// `moss_block` beds): the biome's own soil or the riverside's moss and dirt;
/// never cliffs, scree or banks, and never a region.
pub fn soil(b: u16) -> bool {
    !is_region(b) && matches!(ground_of(b), None | Some(Ground::Riverside))
}

/// Loose or soft ground (bamboo, mangrove propagules): anything but the cliffs'
/// rock and the scree's stone; never a region.
pub fn firm(b: u16) -> bool {
    !is_region(b) && !matches!(ground_of(b), Some(Ground::Cliffs | Ground::Scree))
}

/// Whether a quart of the chunk, or of the ring `reach` blocks around it, has a
/// biome whose base passes `owned`: true whenever a tree rooted in an owned
/// biome could reach the chunk. Quart biomes are memoised per world.
pub fn owned_near(chunk: &ChunkInfo, reach: i32, owned: impl Fn(u16) -> bool) -> bool {
    if chunk.any_biome(|b| owned(base_of(b))) {
        return true;
    }
    if reach <= 0 {
        return false;
    }
    let (x0, z0) = ((chunk.min_x - reach) >> 2, (chunk.min_z - reach) >> 2);
    let (x1, z1) = ((chunk.min_x + 15 + reach) >> 2, (chunk.min_z + 15 + reach) >> 2);
    let (cx0, cz0) = (chunk.min_x >> 2, chunk.min_z >> 2);
    for qz in z0..=z1 {
        for qx in x0..=x1 {
            if (cx0..cx0 + 4).contains(&qx) && (cz0..cz0 + 4).contains(&qz) {
                continue;
            }
            if owned(base_of(super::biome(chunk.world, qx * 4, qz * 4))) {
                return true;
            }
        }
    }
    false
}

/// A family's planned trees overlapping each chunk, by chunk corner: one grid
/// search per chunk, then each column filters the short list.
pub struct ChunkTrees<T> {
    memo: Memo<(i32, i32), Arc<Vec<Arc<T>>>>,
}

impl<T: Footprinted + Send + Sync> ChunkTrees<T> {
    pub fn new() -> Self {
        Self { memo: Memo::new(256) }
    }

    /// Every tree of `trees` whose footprint overlaps the chunk.
    pub fn get(&self, chunk: &ChunkInfo, trees: &Trees<T>, plan: impl Fn(&Site) -> Option<T>) -> Arc<Vec<Arc<T>>> {
        self.memo.get_or_compute((chunk.min_x, chunk.min_z), || {
            let area = chunk.area();
            let found = trees
                .grid
                .cells(area, trees.reach())
                .filter_map(|(cx, cz)| trees.tree(cx, cz, &plan))
                .filter(|t| t.footprint().overlaps(&area))
                .collect();
            Arc::new(found)
        })
    }
}

impl<T: Footprinted + Send + Sync> Default for ChunkTrees<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// One block a family wants at height `y` of a column; `rank` settles two
/// blocks wanting the same height (higher wins, then the lower block id).
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub y: i32,
    pub rank: u8,
    pub block: &'static str,
    pub place: Place,
}

impl Cell {
    pub const fn new(y: i32, rank: u8, block: &'static str, place: Place) -> Self {
        Self { y, rank, block, place }
    }
}

/// Resolves `cells` to one block per height and appends them to `out` as runs
/// (equal neighbours merged). Leaves `cells` empty.
pub fn emit(cells: &mut Vec<Cell>, out: &mut Vec<Run>) {
    if cells.is_empty() {
        return;
    }
    cells.sort_unstable_by(|a, b| a.y.cmp(&b.y).then(b.rank.cmp(&a.rank)).then(a.block.cmp(b.block)));
    cells.dedup_by_key(|c| c.y);
    let mut i = 0;
    while i < cells.len() {
        let c = cells[i];
        let mut j = i + 1;
        while j < cells.len() && cells[j].y == cells[j - 1].y + 1 && cells[j].block == c.block && cells[j].place == c.place {
            j += 1;
        }
        out.push(Run::new(c.y, cells[j - 1].y, c.block, c.place));
        i = j;
    }
    cells.clear();
}

/// Six leaf states of one species, by distance 1 to 6, all persistent.
macro_rules! leaves {
    ($s:literal) => {
        [
            concat!("minecraft:", $s, "_leaves[distance=1,persistent=true]"),
            concat!("minecraft:", $s, "_leaves[distance=2,persistent=true]"),
            concat!("minecraft:", $s, "_leaves[distance=3,persistent=true]"),
            concat!("minecraft:", $s, "_leaves[distance=4,persistent=true]"),
            concat!("minecraft:", $s, "_leaves[distance=5,persistent=true]"),
            concat!("minecraft:", $s, "_leaves[distance=6,persistent=true]"),
        ]
    };
}
pub(super) use leaves;

/// The leaf state of distance `d` (clamped to 1..=6) from a [`leaves!`] table.
#[inline]
pub fn leaf(table: &[&'static str; 6], d: i32) -> &'static str {
    table[(d.clamp(1, 6) - 1) as usize]
}

/// Probes on a 5 by 5 lattice over the square of radius `r` around (x, z):
/// offsets `-r, -r/2, 0, r/2, r` on each axis.
pub struct Lattice {
    x: i32,
    z: i32,
    offsets: [i32; 5],
    cols: [Col; 25],
}

impl Lattice {
    pub fn new(world: &World, x: i32, z: i32, r: i32) -> Self {
        let offsets = [-r, -(r / 2), 0, r / 2, r];
        let cols = std::array::from_fn(|i| col(world, x + offsets[i % 5], z + offsets[i / 5]));
        Self { x, z, offsets, cols }
    }

    pub fn cols(&self) -> &[Col; 25] {
        &self.cols
    }

    /// The lowest and highest floor, and the highest visible top.
    pub fn low(&self) -> i32 {
        self.cols.iter().map(|c| c.floor).min().unwrap_or(0)
    }

    pub fn high(&self) -> i32 {
        self.cols.iter().map(|c| c.floor).max().unwrap_or(0)
    }

    pub fn cover(&self) -> i32 {
        self.cols.iter().map(|c| c.top).max().unwrap_or(0)
    }

    fn bracket(&self, d: i32) -> (usize, usize) {
        let o = &self.offsets;
        if d <= o[0] {
            return (0, 0);
        }
        if d >= o[4] {
            return (4, 4);
        }
        let mut i = 0;
        while i < 4 && o[i + 1] < d {
            i += 1;
        }
        if o[i + 1] == d { (i + 1, i + 1) } else { (i, i + 1) }
    }

    /// A conservative visible top at (x, z): the highest of the lattice probes
    /// around it.
    pub fn top_near(&self, x: i32, z: i32) -> i32 {
        let (xa, xb) = self.bracket(x - self.x);
        let (za, zb) = self.bracket(z - self.z);
        [(xa, za), (xb, za), (xa, zb), (xb, zb)].iter().map(|&(i, k)| self.cols[i + 5 * k].top).max().unwrap_or(i32::MIN)
    }
}
