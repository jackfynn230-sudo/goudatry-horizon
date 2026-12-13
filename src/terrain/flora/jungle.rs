//! Jungle trees (Java `EpicJungleField` / `EpicDenseJungleField` / `EpicJungleNative`):
//! two cohorts and an understory.
//!
//! - **Sparse cohort** (`EpicJungleField`), rooted in sparse jungle only: one site
//!   per 14-block cell (88 in 100, spacing 9/15/21), oaks 10 in 100, bushes 40,
//!   fallen jungle logs 6, jungle trees (13 to 22 tall) the rest. A site loses to
//!   a lower-hashed neighbour whose footprint overlaps its own; the footprint's
//!   corners must be jungle soil (any jungle biome) within 5 blocks of relief (1
//!   for a fallen log).
//! - **Dense cohort** (`EpicDenseJungleField`), rooted in jungle and bamboo
//!   jungle: one site per 10-block cell (94 in 100, 78 in bamboo jungle), outside
//!   seeded clearings (12 in 100 80-block cells, radius 13 to 22). Jungle:
//!   megas 23 in 100 (2x2 trunk, 34 to 50 tall), jungle trees 49 (18 to 32),
//!   oaks 12, bushes 13, fallen logs 3; bamboo jungle: megas 45, jungle trees 20,
//!   bushes 19, fallen logs 3, understory gaps 13. Only the roots need level owned
//!   soil (and a fallen log its whole length); crowns overhang anything. A root
//!   gives way to a higher-hashed neighbour closer than their separation (6 for
//!   megas, 5 jungle trees and logs, 4 oaks, 3 bushes). Extra bushes on a 7-block
//!   grid (24 in 100). Jungle and mega crowns are layered: branch logs at the top
//!   core (and a lower core, 54% up, for megas and one jungle tree in three), with
//!   leaf distances measured to the real wood. Cocoa at 2 and 4 above the floor on
//!   the west side, vines down the trunk and from the crown's west edge.
//! - **Understory**: fern and short grass (one in three) on 25 in 100 owned soil
//!   columns, 62 in 100 under leaves more than 4 blocks up, never in clearings;
//!   the small trees also tuft a quarter of their footprint.
//!
//! Every column's cells are merged as Java does: wood over leaves over cocoa,
//! vines and mushrooms over ground cover. Wood, leaves and attachments are
//! [`Place::Soft`]; ground cover [`Place::Air`]. The model is shared per seed
//! ([`model`]) because the bamboo family must keep its stalks out of it.


use std::sync::{Arc, Mutex, OnceLock};

use super::lush::{bound, col, emit, hash2, leaf, leaves, owned_near, soil, xz, Cell, ChunkTrees};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, is_region, Family as Biome, BAMBOO_JUNGLE, JUNGLE};
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::noise::{mix, salt};
use super::super::World;

const JUNGLE_LOG_Y: &str = "minecraft:jungle_log[axis=y]";
const JUNGLE_LOG_X: &str = "minecraft:jungle_log[axis=x]";
const JUNGLE_LOG_Z: &str = "minecraft:jungle_log[axis=z]";
const OAK_LOG: &str = "minecraft:oak_log[axis=y]";
const JUNGLE_LEAVES: [&str; 6] = leaves!("jungle");
const OAK_LEAVES: [&str; 6] = leaves!("oak");
const COCOA: [&str; 3] = [
    "minecraft:cocoa[age=0,facing=east]",
    "minecraft:cocoa[age=1,facing=east]",
    "minecraft:cocoa[age=2,facing=east]",
];
const VINE: &str = "minecraft:vine[east=true]";
const RED_MUSHROOM: &str = "minecraft:red_mushroom";
const BROWN_MUSHROOM: &str = "minecraft:brown_mushroom";
const FERN: &str = "minecraft:fern";
const SHORT_GRASS: &str = "minecraft:short_grass";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    JUNGLE_LOG_Y, JUNGLE_LOG_X, JUNGLE_LOG_Z, OAK_LOG,
    JUNGLE_LEAVES[0], JUNGLE_LEAVES[1], JUNGLE_LEAVES[2], JUNGLE_LEAVES[3], JUNGLE_LEAVES[4], JUNGLE_LEAVES[5],
    OAK_LEAVES[0], OAK_LEAVES[1], OAK_LEAVES[2], OAK_LEAVES[3], OAK_LEAVES[4], OAK_LEAVES[5],
    COCOA[0], COCOA[1], COCOA[2], VINE, RED_MUSHROOM, BROWN_MUSHROOM, FERN, SHORT_GRASS,
];

pub const ENTRY: Entry = Entry { name: "jungle", blocks: BLOCKS, new: |w| Box::new(Jungle::new(w)) };

const SPARSE_TAG: u64 = 0x5232_434A_554E_474C; // "R2CJUNGL"
const DENSE_TAG: u64 = 0x4A55_4E47_4C45_3137; // "JUNGLE17"
const SHRUB_TAG: u64 = 0x5348_5255_4253_3137; // "SHRUBS17"
const CLEARING: u64 = 0x434C_4541_5249_4E47; // "CLEARING"
const UNDERGROWTH: u64 = 0x554E_4445_5247_524F; // "UNDERGRO"

/// Ranks for the column merge: wood, leaves, attachments, ground cover.
const WOOD: u8 = 4;
const LEAF: u8 = 3;
const ATTACHED: u8 = 2;
const COVER: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Oak,
    Bush,
    Jungle,
    Mega,
    Fallen,
    Understory,
}

/// One planned tree of either cohort.
#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub height: i32,
    pub kind: Kind,
    pub along_x: bool,
    pub length: i32,
    pub hash: u64,
    /// A dense-cohort tree (jungle trees and megas take the layered crown).
    pub dense: bool,
    fp: Footprint,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        self.fp
    }
}

impl Tree {
    fn width(&self) -> i32 {
        if self.kind == Kind::Mega { 2 } else { 1 }
    }

    fn top(&self) -> i32 {
        self.floor + self.height
    }

    /// The crown radius the small-tree bands use (Java `EpicJungleField.Tree.radius`).
    fn small_radius(&self) -> i32 {
        small_radius(self.kind)
    }

    /// The dense cohort's crown radius.
    fn dense_radius(&self) -> i32 {
        dense_radius(self.kind)
    }
}

fn small_radius(kind: Kind) -> i32 {
    match kind {
        Kind::Mega => 5,
        Kind::Bush => 3,
        _ => 4,
    }
}

fn dense_radius(kind: Kind) -> i32 {
    match kind {
        Kind::Mega => 8,
        Kind::Jungle => 6,
        Kind::Oak => 4,
        _ => 3,
    }
}

fn length_of(h: u64) -> i32 {
    5 + bound(h >> 48, 6)
}

/// The sparse cohort's footprint (Java `EpicJungleField.Tree`).
fn sparse_footprint(x: i32, z: i32, kind: Kind, along_x: bool, length: i32) -> Footprint {
    let (r, w) = (small_radius(kind), if kind == Kind::Mega { 2 } else { 1 });
    let fallen = kind == Kind::Fallen;
    let max_x = if fallen { x + if along_x { length + 1 } else { 4 } } else { x + w - 1 + r };
    let max_z = if fallen { z + if along_x { 4 } else { length + 1 } } else { z + w - 1 + r };
    Footprint::new(x - r, z - r, max_x, max_z)
}

/// The dense cohort's footprint (Java `EpicDenseJungleField.Tree`).
fn dense_footprint(x: i32, z: i32, kind: Kind, along_x: bool, length: i32) -> Footprint {
    let (r, w) = (dense_radius(kind), if kind == Kind::Mega { 2 } else { 1 });
    let fallen = kind == Kind::Fallen;
    let max_x = x + w - 1 + if fallen && along_x { length + 1 } else { r };
    let max_z = z + w - 1 + if fallen && !along_x { length + 1 } else { r };
    Footprint::new(x - r, z - r, max_x, max_z)
}

/// The sparse cohort's kind in sparse jungle.
fn sparse_kind(h: u64) -> Kind {
    match bound(h >> 31, 100) {
        0..10 => Kind::Oak,
        10..50 => Kind::Bush,
        50..56 => Kind::Fallen,
        _ => Kind::Jungle,
    }
}

#[inline]
fn dist(p: i32, lo: i32, hi: i32) -> i32 {
    if p < lo {
        lo - p
    } else if p > hi {
        p - hi
    } else {
        0
    }
}

/// The jungle trees of one world, shared by the jungle and bamboo families.
pub struct JungleModel {
    world: World,
    sparse_biome: u16,
    sparse: Trees<Tree>,
    dense: Trees<Tree>,
    dense_plans: Memo<(i32, i32), Option<Tree>>,
    shrubs: Trees<Tree>,
    clearing: u64,
    undergrowth: u64,
    sparse_chunks: ChunkTrees<Tree>,
    dense_chunks: ChunkTrees<Tree>,
    shrub_chunks: ChunkTrees<Tree>,
}

/// The jungle model of `world`, shared per seed.
pub fn model(world: &World) -> Arc<JungleModel> {
    static MODELS: OnceLock<Mutex<Vec<(u64, Arc<JungleModel>)>>> = OnceLock::new();
    let models = MODELS.get_or_init(|| Mutex::new(Vec::new()));
    if let Some((_, m)) = models.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(s, _)| *s == world.seed) {
        return m.clone();
    }
    let built = Arc::new(JungleModel::new(world));
    let mut list = models.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, m)) = list.iter().find(|(s, _)| *s == world.seed) {
        return m.clone();
    }
    if list.len() >= 4 {
        list.remove(0);
    }
    list.push((world.seed, built.clone()));
    built
}

impl JungleModel {
    fn new(world: &World) -> Self {
        let sparse = Grid::new(world.seed, SPARSE_TAG, 14, Spacing::new(9, 15, 21));
        let dense = Grid::new(world.seed, DENSE_TAG, 10, Spacing::uniform(0));
        let shrubs = Grid::new(world.seed, SHRUB_TAG, 7, Spacing::uniform(0));
        Self {
            world: world.clone(),
            sparse_biome: family(Biome::SparseJungle),
            sparse: Trees::new(sparse, 11, 4096),
            dense: Trees::new(dense, 11, 4096),
            dense_plans: Memo::new(4096),
            shrubs: Trees::new(shrubs, 3, 4096),
            clearing: salt(world.seed, CLEARING),
            undergrowth: salt(world.seed, UNDERGROWTH),
            sparse_chunks: ChunkTrees::new(),
            dense_chunks: ChunkTrees::new(),
            shrub_chunks: ChunkTrees::new(),
        }
    }

    /// Any jungle biome (the family's own), by base index.
    pub fn owns(&self, base: u16) -> bool {
        base == JUNGLE || base == BAMBOO_JUNGLE || base == self.sparse_biome
    }

    /// Roots of the dense cohort: jungle and bamboo jungle.
    fn dense_owns(&self, b: u16) -> bool {
        !is_region(b) && matches!(base_of(b), JUNGLE | BAMBOO_JUNGLE)
    }

    /// Any jungle biome, by surface index.
    fn any_jungle(&self, b: u16) -> bool {
        !is_region(b) && self.owns(base_of(b))
    }

    fn sparse_owns(&self, b: u16) -> bool {
        !is_region(b) && base_of(b) == self.sparse_biome
    }

    /// Java `clearing`: seeded open glades in the dense jungle.
    fn clearing(&self, x: i32, z: i32) -> bool {
        let (cx, cz) = (x.div_euclid(80), z.div_euclid(80));
        let h = hash2(self.clearing, cx, cz);
        if bound(h, 100) >= 12 {
            return false;
        }
        let dx = x as i64 - (cx as i64 * 80 + 20 + bound(h >> 13, 40) as i64);
        let dz = z as i64 - (cz as i64 * 80 + 20 + bound(h >> 29, 40) as i64);
        let r = 13 + bound(h >> 45, 10) as i64;
        dx * dx + dz * dz < r * r
    }

    // ---- sparse cohort ----

    fn sparse_plan(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        if bound(h, 100) >= 88 {
            return None;
        }
        let b = super::biome(&self.world, s.x, s.z);
        if !self.sparse_owns(b) || !soil(b) || !self.sparse.grid.accept(s, |_| true) {
            return None;
        }
        let root = col(&self.world, s.x, s.z);
        if root.wet || root.ocean {
            return None;
        }
        let (kind, along_x, length) = (sparse_kind(h), h & 1 == 0, length_of(h));
        let fp = sparse_footprint(s.x, s.z, kind, along_x, length);
        // A lower-hashed viable neighbour whose footprint overlaps wins.
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let n = self.sparse.grid.site(s.cx + dx, s.cz + dz);
                if bound(n.hash, 100) >= 88 || n.hash >= h {
                    continue;
                }
                let nb = super::biome(&self.world, n.x, n.z);
                if !self.any_jungle(nb) || !soil(nb) {
                    continue;
                }
                let nk = sparse_kind(n.hash);
                if sparse_footprint(n.x, n.z, nk, n.hash & 1 == 0, length_of(n.hash)).overlaps(&fp) {
                    return None;
                }
            }
        }
        let height = match kind {
            Kind::Jungle => 13 + bound(h >> 40, 10),
            Kind::Oak => 10 + bound(h >> 40, 8),
            Kind::Bush => 2 + bound(h >> 40, 2),
            Kind::Fallen => 2,
            _ => 0,
        };
        // The footprint may reach into any jungle biome (Java `owns`); the root is sparse jungle.
        let relief = admit(&self.world, fp, 0, |p| self.any_jungle(p.biome) && soil(p.biome) && !p.wet && !p.sample.ocean())?;
        let (low, high) = (relief.low.min(root.floor), relief.high.max(root.floor));
        if high - low > if kind == Kind::Fallen { 1 } else { 5 } || high + height + 4 >= MAX_Y {
            return None;
        }
        let floor = if kind == Kind::Fallen { high } else { root.floor };
        Some(Tree { x: s.x, z: s.z, floor, height, kind, along_x, length, hash: h, dense: false, fp })
    }

    // ---- dense cohort ----

    /// A dense root's plan before inhibition (Java `createPlan`), memoised.
    fn dense_plan(&self, cx: i32, cz: i32) -> Option<Tree> {
        self.dense_plans.get_or_compute((cx, cz), || self.make_dense_plan(&self.dense.grid.site(cx, cz)))
    }

    fn make_dense_plan(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        let b = super::biome(&self.world, s.x, s.z);
        if !self.dense_owns(b) || !soil(b) {
            return None;
        }
        let bamboo = base_of(b) == BAMBOO_JUNGLE;
        if bound(h, 100) >= if bamboo { 78 } else { 94 } || self.clearing(s.x, s.z) {
            return None;
        }
        let n = bound(h >> 24, 100);
        let kind = if bamboo {
            match n {
                0..45 => Kind::Mega,
                45..65 => Kind::Jungle,
                65..84 => Kind::Bush,
                84..87 => Kind::Fallen,
                _ => Kind::Understory,
            }
        } else {
            match n {
                0..23 => Kind::Mega,
                23..72 => Kind::Jungle,
                72..84 => Kind::Oak,
                84..97 => Kind::Bush,
                _ => Kind::Fallen,
            }
        };
        let height = match kind {
            Kind::Mega => 34 + bound(h >> 40, 17),
            Kind::Jungle => 18 + bound(h >> 40, 15),
            Kind::Oak => 10 + bound(h >> 40, 9),
            Kind::Bush => 2 + bound(h >> 40, 3),
            Kind::Fallen => 2,
            Kind::Understory => 0,
        };
        let width = if kind == Kind::Mega { 2 } else { 1 };
        // Only the roots need owned, level soil; leaves may overhang hillsides.
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        for dx in 0..width {
            for dz in 0..width {
                let c = col(&self.world, s.x + dx, s.z + dz);
                if !self.dense_owns(c.biome) || !soil(c.biome) || c.wet || c.ocean {
                    return None;
                }
                low = low.min(c.floor);
                high = high.max(c.floor);
            }
        }
        if high - low > 1 || high + height + 4 >= MAX_Y {
            return None;
        }
        let (along_x, length) = (h & 1 == 0, length_of(h));
        if kind == Kind::Fallen {
            for i in 0..length + 2 {
                let (x, z) = if along_x { (s.x + i, s.z) } else { (s.x, s.z + i) };
                let c = col(&self.world, x, z);
                if !self.dense_owns(c.biome) || !soil(c.biome) || c.wet || c.ocean || (c.floor - high).abs() > 1 {
                    return None;
                }
            }
        }
        let fp = dense_footprint(s.x, s.z, kind, along_x, length);
        Some(Tree { x: s.x, z: s.z, floor: high, height, kind, along_x, length, hash: h, dense: true, fp })
    }

    fn separation(kind: Kind) -> i64 {
        match kind {
            Kind::Mega => 6,
            Kind::Jungle | Kind::Fallen => 5,
            Kind::Oak => 4,
            Kind::Bush => 3,
            Kind::Understory => 2,
        }
    }

    /// A dense root after inhibition (Java `tree`): it gives way to a
    /// higher-hashed planned neighbour closer than their separation.
    fn dense_tree(&self, s: &Site) -> Option<Tree> {
        let t = self.dense_plan(s.cx, s.cz)?;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let Some(o) = self.dense_plan(s.cx + dx, s.cz + dz) else { continue };
                let (xx, zz) = ((t.x - o.x) as i64, (t.z - o.z) as i64);
                let gap = Self::separation(t.kind).max(Self::separation(o.kind));
                if xx * xx + zz * zz < gap * gap && o.hash > t.hash {
                    return None;
                }
            }
        }
        Some(t)
    }

    /// The extra understory bushes (Java `shrub`).
    fn shrub(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        if bound(h, 100) >= 24 {
            return None;
        }
        let b = super::biome(&self.world, s.x, s.z);
        if !self.dense_owns(b) || !soil(b) || self.clearing(s.x, s.z) {
            return None;
        }
        let c = col(&self.world, s.x, s.z);
        if c.wet || c.ocean {
            return None;
        }
        let fp = dense_footprint(s.x, s.z, Kind::Bush, h & 1 == 0, length_of(h));
        let height = 2 + bound(h >> 42, 2);
        Some(Tree { x: s.x, z: s.z, floor: c.floor, height, kind: Kind::Bush, along_x: h & 1 == 0, length: length_of(h), hash: h, dense: true, fp })
    }

    /// Whether any jungle tree reaches the chunk.
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        if !owned_near(chunk, 11, |b| self.owns(b)) {
            return false;
        }
        let area = chunk.area();
        chunk.any_biome(|b| self.dense_owns(b))
            || self.sparse.any_in(area, |s| self.sparse_plan(s))
            || self.dense.any_in(area, |s| self.dense_tree(s))
            || self.shrubs.any_in(area, |s| self.shrub(s))
    }

    /// The jungle's cells over column (x, z) whose top solid block is `floor`,
    /// with the trees of `chunk` (or found afresh when `chunk` is `None`).
    pub fn cells(&self, x: i32, z: i32, floor: i32, biome: u16, wet: bool, chunk: Option<&ChunkInfo>, out: &mut Vec<Cell>) {
        let small = |t: &Tree, out: &mut Vec<Cell>| {
            if t.fp.contains(x, z) {
                if t.dense && matches!(t.kind, Kind::Jungle | Kind::Mega) {
                    big_bands(t, x, z, floor, out);
                } else {
                    small_bands(t, x, z, floor, out);
                }
            }
        };
        match chunk {
            Some(chunk) => {
                for t in self.sparse_chunks.get(chunk, &self.sparse, |s| self.sparse_plan(s)).iter() {
                    small(t, out);
                }
                for t in self.dense_chunks.get(chunk, &self.dense, |s| self.dense_tree(s)).iter() {
                    small(t, out);
                }
                for t in self.shrub_chunks.get(chunk, &self.shrubs, |s| self.shrub(s)).iter() {
                    small(t, out);
                }
            }
            None => {
                self.sparse.covering(x, z, |s| self.sparse_plan(s), |t| small(t, out));
                self.dense.covering(x, z, |s| self.dense_tree(s), |t| small(t, out));
                self.shrubs.covering(x, z, |s| self.shrub(s), |t| small(t, out));
            }
        }
        // Undergrowth on owned soil outside the clearings.
        if self.dense_owns(biome) && soil(biome) && !wet && !self.clearing(x, z) {
            let h = hash2(self.undergrowth, x, z);
            let shaded = out.iter().any(|c| c.rank == LEAF && c.y > floor + 4);
            if bound(h, 100) < if shaded { 62 } else { 25 } {
                let block = if bound(h >> 20, 3) == 0 { SHORT_GRASS } else { FERN };
                out.push(Cell::new(floor + 1, COVER, block, Place::Air));
            }
        }
    }
}

/// Java `EpicJungleField.bands`: oaks, bushes, fallen logs and the sparse
/// cohort's jungle trees, over a column whose ground is `ground`.
fn small_bands(t: &Tree, x: i32, z: i32, ground: i32, out: &mut Vec<Cell>) {
    let (dx, dz, w) = (x - t.x, z - t.z, t.width());
    let r = 0.max((-dx).max(dx - w + 1)) + 0.max((-dz).max(dz - w + 1));
    let top = t.top();
    let wood = if t.kind == Kind::Oak { OAK_LOG } else { JUNGLE_LOG_Y };
    let leaves = if matches!(t.kind, Kind::Oak | Kind::Bush) { &OAK_LEAVES } else { &JUNGLE_LEAVES };
    let radius_of = t.small_radius();
    for y in ground + 1..=(top + 3).max(ground + 1) {
        let mut b: Option<(&'static str, u8)> = None;
        if t.kind == Kind::Fallen {
            let index = if t.along_x { dx - 2 } else { dz - 2 };
            if dx == 0 && dz == 0 && y < t.floor + 3 {
                b = Some((JUNGLE_LOG_Y, WOOD));
            } else if (if t.along_x { dz == 0 } else { dx == 0 }) && (0..t.length).contains(&index) {
                if y == t.floor + 1 {
                    b = Some((if t.along_x { JUNGLE_LOG_X } else { JUNGLE_LOG_Z }, WOOD));
                } else if y == t.floor + 2 && (index == 1 || index == t.length - 2) {
                    b = Some((if index == 1 { RED_MUSHROOM } else { BROWN_MUSHROOM }, ATTACHED));
                }
            } else if dx == -1 && dz == 0 && y == t.floor + 1 {
                b = Some((VINE, ATTACHED));
            }
        } else if t.kind != Kind::Understory {
            if r == 0 && y > t.floor && y < top {
                b = Some((wood, WOOD));
            }
            let offset = y - top;
            let radius = if t.kind == Kind::Bush {
                match offset {
                    -1..=1 => 1.max(3 - offset.abs()),
                    2 => 1,
                    _ => -1,
                }
            } else {
                match offset {
                    -6 => 1,
                    -5 => 3,
                    -4..=-1 => radius_of,
                    0 => radius_of - 1,
                    1 => 1,
                    2 => 0,
                    _ => -1,
                }
            };
            if b.is_none() && r <= radius {
                b = Some((leaf(leaves, r + 0.max(offset + 1)), LEAF));
            }
            if matches!(t.kind, Kind::Jungle | Kind::Mega) {
                if t.kind == Kind::Jungle && dx == -1 && dz == 0 && (y == t.floor + 2 || y == t.floor + 4) {
                    let age = if y == t.floor + 2 { 2 } else { bound(t.hash >> 52, 3) };
                    b = Some((COCOA[age as usize], ATTACHED));
                } else if b.is_none() && dx == -1 && dz == 0 && y > t.floor && y < top - 3 {
                    b = Some((VINE, ATTACHED));
                }
                // A chain hanging from the crown's outer west leaf.
                if b.is_none() && dx == -radius_of.min(4) && dz == 0 && y >= top - 9 && y <= top - 5 {
                    b = Some((VINE, ATTACHED));
                }
            }
        }
        if b.is_none() && y == ground + 1 && r > 0 && bound(mix(t.hash ^ xz(x, z)), 4) == 0 {
            let fern = bound(t.hash ^ (x as i64 as u64) ^ (z as i64 as u64), 4) == 0;
            out.push(Cell::new(y, COVER, if fern { FERN } else { SHORT_GRASS }, Place::Air));
            continue;
        }
        if let Some((block, rank)) = b {
            out.push(Cell::new(y, rank, block, Place::Soft));
        }
    }
}

fn layered(t: &Tree) -> bool {
    t.kind == Kind::Mega || (t.kind == Kind::Jungle && bound(t.hash >> 15, 3) == 0)
}

fn lower_core(t: &Tree) -> i32 {
    t.floor + (t.height as f64 * 0.54 + 0.5).floor() as i32
}

fn extent(radius: i32) -> i32 {
    1.max(radius - 3)
}

fn crown_radius(base: i32, dy: i32) -> i32 {
    match dy {
        -4 => base - 4,
        -3 => base - 3,
        -2 => base - 1,
        -1..=1 => base,
        2 => base - 1,
        3 => base - 2,
        4 => base - 4,
        5 => 1,
        _ => -1,
    }
}

fn trunk_r(t: &Tree, x: i32, z: i32) -> i32 {
    let w = t.width();
    dist(x, t.x, t.x + w - 1) + dist(z, t.z, t.z + w - 1)
}

/// The branch log's axis at (x, y, z) for the core at `core` of crown `radius`.
fn branch(t: &Tree, x: i32, y: i32, z: i32, core: i32, radius: i32) -> Option<&'static str> {
    if y != core {
        return None;
    }
    let (e, w) = (extent(radius), t.width());
    if z >= t.z && z < t.z + w && x >= t.x - e && x < t.x + w + e {
        return Some(JUNGLE_LOG_X);
    }
    if x >= t.x && x < t.x + w && z >= t.z - e && z < t.z + w + e {
        return Some(JUNGLE_LOG_Z);
    }
    None
}

/// Manhattan distance to the nearest wood (trunk or branch), for leaf distances.
fn log_distance(t: &Tree, x: i32, y: i32, z: i32) -> i32 {
    let w = t.width();
    let mut d = trunk_r(t, x, z) + dist(y, t.floor + 1, t.top() - 1);
    let cores = [t.top() - 3, if layered(t) { lower_core(t) } else { t.top() - 3 }];
    for (i, &core) in cores.iter().enumerate() {
        let r = if i == 0 || core == t.top() - 3 { t.dense_radius() } else { 3.max(t.dense_radius() - 2) };
        let e = extent(r);
        d = d.min(dist(x, t.x - e, t.x + w - 1 + e) + dist(z, t.z, t.z + w - 1) + (y - core).abs());
        d = d.min(dist(z, t.z - e, t.z + w - 1 + e) + dist(x, t.x, t.x + w - 1) + (y - core).abs());
    }
    d
}

/// Java `EpicDenseJungleField.bands` for jungle trees and megas.
fn big_bands(t: &Tree, x: i32, z: i32, ground: i32, out: &mut Vec<Cell>) {
    let r = trunk_r(t, x, z);
    let (core, radius) = (t.top() - 3, t.dense_radius());
    let low_radius = 3.max(radius - 2);
    for y in ground + 1..=t.top() + 2 {
        let mut b: Option<(&'static str, u8)> = None;
        let axis = if r == 0 && y < t.top() {
            Some(JUNGLE_LOG_Y)
        } else {
            branch(t, x, y, z, core, radius).or_else(|| if layered(t) { branch(t, x, y, z, lower_core(t), low_radius) } else { None })
        };
        if let Some(a) = axis {
            b = Some((a, WOOD));
        } else if r <= crown_radius(radius, y - core) || (layered(t) && r <= crown_radius(low_radius, y - lower_core(t))) {
            let d = log_distance(t, x, y, z);
            if d <= 6 {
                b = Some((leaf(&JUNGLE_LEAVES, d), LEAF));
            }
        }
        if b.is_none() && x == t.x - 1 && z == t.z && y > t.floor && y < core {
            b = Some((if y == t.floor + 2 || y == t.floor + 4 { COCOA[2] } else { VINE }, ATTACHED));
        }
        if b.is_none() && x == t.x - radius && z == t.z && y >= core - 8 - bound(t.hash >> 18, 7) && y <= core - 2 {
            b = Some((VINE, ATTACHED));
        }
        if let Some((block, rank)) = b {
            out.push(Cell::new(y, rank, block, Place::Soft));
        }
    }
}

/// The jungle family: both cohorts and the understory.
pub struct Jungle {
    model: Arc<JungleModel>,
}

impl Jungle {
    pub fn new(world: &World) -> Self {
        Self { model: model(world) }
    }
}

impl Family for Jungle {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.model.touches(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let mut cells = Vec::new();
        self.model.cells(x, z, floor, column.biome, column.wet, Some(column.chunk), &mut cells);
        emit(&mut cells, out);
    }
}
