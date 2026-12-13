//! Shared machinery for the giant tree families (`redwood`, `redwood_ground`,
//! `cloud_canopy`): trees 20 to 290 blocks tall whose crowns span up to 140
//! columns, far too much to recompute per column.
//!
//! - [`Shape`]: one tree's runs, built once per tree from its plan (the pure
//!   per-voxel rules of the Java `Epic*Field.bands`), stored compactly per column
//!   and looked up by column. A shape is a function of the tree alone, so the
//!   same builder serves worldgen and, later, sapling growth.
//! - [`Cache`]: a small bounded cache of built shapes by tree cell, shared by
//!   every worldgen worker (a cache only: shapes are pure).
//! - [`per_chunk`]: a per-thread memo of the trees overlapping the chunk being
//!   decorated. The decoration engine asks a family for every column of one chunk
//!   in a row on one thread, so the tree list and its shapes are found once per
//!   chunk and each column only scans that short list.
//! - [`footing`]: a trunk standing on uneven ground is planned on its highest
//!   corner (Java did the same and left the downhill side floating); the
//!   footing carries each trunk column down to its own ground, at most
//!   [`MAX_FOOTING`] blocks.

use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use super::{Footprint, Place, Run};

/// The deepest footing a trunk column gets; lower ground (a gully under the
/// trunk) stays open.
pub const MAX_FOOTING: i32 = 8;

/// Java's `bound`: an unsigned hash reduced to `0..n`.
#[inline]
pub fn bound(h: u64, n: i32) -> i32 {
    (h % n.max(1) as u64) as i32
}

/// Java's `Math.round` for doubles: half rounds up, also below zero.
#[inline]
pub fn jround(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// A block coordinate as Java's sign-extended `long`, for hashing.
#[inline]
pub fn long(v: i32) -> u64 {
    v as i64 as u64
}

/// One run of a shape's column: `from..=to` (absolute y) of palette entry `block`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    pub from: i16,
    pub to: i16,
    pub block: u8,
}

impl Seg {
    /// A segment from `from` to `to` inclusive (any order, clamped to `i16`).
    pub fn new(from: i32, to: i32, block: u8) -> Self {
        let (lo, hi) = (from.min(to), from.max(to));
        let c = |v: i32| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        Self { from: c(lo), to: c(hi), block }
    }

    pub fn low(&self) -> i32 {
        self.from as i32
    }

    pub fn high(&self) -> i32 {
        self.to as i32
    }

    pub fn covers(&self, y: i32) -> bool {
        (self.low()..=self.high()).contains(&y)
    }
}

/// Appends `seg` to `out`, merging it into the last segment when that one is
/// the same block and overlaps or touches it. Push segments of one block in
/// ascending order to coalesce them.
pub fn push_merged(out: &mut Vec<Seg>, seg: Seg) {
    if let Some(last) = out.last_mut() {
        if last.block == seg.block && seg.low() <= last.high() + 1 && seg.high() >= last.low() - 1 {
            last.from = last.from.min(seg.from);
            last.to = last.to.max(seg.to);
            return;
        }
    }
    out.push(seg);
}

/// One tree's runs per column over its footprint. Within a column the
/// segments are in placement order (wood first, then leaves), so with
/// [`Place::Soft`] leaves never replace the tree's own wood.
pub struct Shape {
    pub area: Footprint,
    palette: &'static [&'static str],
    /// Offsets into `segs` of each column (x fastest), then the end.
    starts: Vec<u32>,
    segs: Vec<Seg>,
}

impl Shape {
    /// Builds the shape over `area`: `column(x, z, out)` appends the column's
    /// segments (palette indices into `palette`) in placement order.
    pub fn build(area: Footprint, palette: &'static [&'static str], mut column: impl FnMut(i32, i32, &mut Vec<Seg>)) -> Self {
        let (w, h) = ((area.max_x - area.min_x + 1).max(0) as usize, (area.max_z - area.min_z + 1).max(0) as usize);
        let mut starts = Vec::with_capacity(w * h + 1);
        let mut segs = Vec::new();
        let mut buf = Vec::new();
        for z in area.min_z..=area.max_z {
            for x in area.min_x..=area.max_x {
                starts.push(segs.len() as u32);
                buf.clear();
                column(x, z, &mut buf);
                debug_assert!(buf.iter().all(|s| (s.block as usize) < palette.len()));
                segs.extend_from_slice(&buf);
            }
        }
        starts.push(segs.len() as u32);
        segs.shrink_to_fit();
        Self { area, palette, starts, segs }
    }

    /// The segments of column (x, z) (none outside the area).
    pub fn column(&self, x: i32, z: i32) -> &[Seg] {
        if !self.area.contains(x, z) {
            return &[];
        }
        let w = self.area.max_x - self.area.min_x + 1;
        let i = ((x - self.area.min_x) + w * (z - self.area.min_z)) as usize;
        &self.segs[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    /// The block string of a segment.
    pub fn block(&self, s: &Seg) -> &'static str {
        self.palette[s.block as usize]
    }

    /// Appends column (x, z) as runs placed by `place`.
    pub fn runs(&self, x: i32, z: i32, place: Place, out: &mut Vec<Run>) {
        for s in self.column(x, z) {
            out.push(Run::new(s.low(), s.high(), self.block(s), place));
        }
    }
}

/// Carries a trunk column down to its own ground: when column (x, z) of
/// `shape` has a wood segment (`wood(block)`) starting on the tree's planned
/// ground (`tree_floor + 1`) and the column's own top block `floor` lies
/// lower, by at most [`MAX_FOOTING`], appends a soft run of that block from
/// `floor + 1` to `tree_floor`.
pub fn footing(shape: &Shape, x: i32, z: i32, tree_floor: i32, floor: i32, wood: impl Fn(u8) -> bool, out: &mut Vec<Run>) {
    if floor >= tree_floor || tree_floor - floor > MAX_FOOTING {
        return;
    }
    if let Some(s) = shape.column(x, z).iter().find(|s| s.low() == tree_floor + 1 && wood(s.block)) {
        out.push(Run::soft(floor + 1, tree_floor, shape.block(s)));
    }
}

/// A bounded cache of built values (shapes) by tree cell, oldest out first.
/// Values are built outside the lock; two workers may build the same one, and
/// the first stored wins.
pub struct Cache<V> {
    slots: Mutex<VecDeque<((i32, i32), Arc<V>)>>,
    capacity: usize,
}

impl<V> Cache<V> {
    pub fn new(capacity: usize) -> Self {
        Self { slots: Mutex::new(VecDeque::new()), capacity: capacity.max(1) }
    }

    pub fn get_or_build(&self, key: (i32, i32), build: impl FnOnce() -> V) -> Arc<V> {
        let find = |slots: &VecDeque<((i32, i32), Arc<V>)>| slots.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone());
        if let Some(v) = find(&self.slots.lock().unwrap_or_else(|e| e.into_inner())) {
            return v;
        }
        let built = Arc::new(build());
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = find(&slots) {
            return v;
        }
        if slots.len() >= self.capacity {
            slots.pop_front();
        }
        slots.push_back((key, built.clone()));
        built
    }
}

thread_local! {
    /// The last chunk's value per family tag on this thread.
    static CHUNKS: RefCell<Vec<(u64, u64, i32, i32, Rc<dyn Any>)>> = const { RefCell::new(Vec::new()) };
}

/// The value `build` makes for the chunk whose corner is `corner`, memoised per
/// thread for the most recent chunk of each family `tag` (and world `seed`).
/// A cache only: `build` must be pure in seed and chunk.
pub fn per_chunk<V: 'static>(tag: u64, seed: u64, corner: (i32, i32), build: impl FnOnce() -> V) -> Rc<V> {
    let hit = CHUNKS.with(|c| {
        c.borrow()
            .iter()
            .find(|e| e.0 == tag && e.1 == seed && (e.2, e.3) == corner)
            .and_then(|e| e.4.clone().downcast::<V>().ok())
    });
    if let Some(v) = hit {
        return v;
    }
    // Built with the table released: a builder may consult another family's.
    let v = Rc::new(build());
    CHUNKS.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|e| e.0 != tag);
        c.push((tag, seed, corner.0, corner.1, v.clone() as Rc<dyn Any>));
    });
    v
}
