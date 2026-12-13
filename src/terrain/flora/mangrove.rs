//! Mangroves (Java `EpicMangroveField` / `EpicMangroveNative`): roots reaching
//! into the soil and the water column.
//!
//! One site per 13-block cell (94 in 100, spacing 7/10/15 against viable
//! neighbours) in the mangrove swamp, on firm ground under at most 5 blocks of
//! water; the 3x3 around the root must be the same, and the 17x17 footprint
//! within 9 blocks of relief. The tree is built as Java built it, voxel by voxel:
//!
//! - **Roots**: a centre root from the ground to the trunk's base, which stands 3
//!   to 7 (tall trees, 85 in 100) or 1 to 3 blocks up, and at least 2 above the
//!   highest water or ground under the footprint; four buttresses flare 3 to 5
//!   steps out, stepping down to just above the highest ground, then straight down
//!   into the soil. Roots in the water column are waterlogged (the engine
//!   waterlogs them); the ground block under each root end becomes muddy roots.
//!   Moss carpets half the dry root tops.
//! - **Trunk and crowns**: 13 to 19 (or 7 to 11) tall, forking 4 below its top
//!   into 3 (or 2) diagonal arms, each ending in a crown (radius 3, 2, 1), plus one
//!   over the trunk; leaf distances are measured over the real wood graph.
//! - **Hanging propagules** (one leaf underside in 7, spaced apart, at least 3
//!   above the water or ground) at every age 0 to 4, short vines beside one leaf
//!   in 8, and a bee nest on one tree in 100.
//!
//! Java read all 289 footprint columns; this reads the root's 3x3, the buttress
//! columns and a 5x5 lattice ([`Lattice`]): the propagules and vines use the
//! lattice's conservative local top. Wood, roots, leaves and the nest are
//! [`Place::Soft`]; muddy roots [`Place::Soil`]; moss, propagules and vines
//! [`Place::Air`].


use std::collections::HashMap;
use std::collections::VecDeque;

use super::lush::{bound, col, emit, firm, leaf, leaves, owned_near, xz, Cell, ChunkTrees, Col, Lattice};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, is_region, Family as Biome};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;

const LOG: [&str; 3] = [
    "minecraft:mangrove_log[axis=y]",
    "minecraft:mangrove_log[axis=x]",
    "minecraft:mangrove_log[axis=z]",
];
const ROOTS: &str = "minecraft:mangrove_roots";
const MUDDY_ROOTS: &str = "minecraft:muddy_mangrove_roots[axis=y]";
const MOSS: &str = "minecraft:moss_carpet";
const NEST: &str = "minecraft:bee_nest[facing=south]";
const LEAVES: [&str; 6] = leaves!("mangrove");
const PROPAGULE: [&str; 5] = [
    "minecraft:mangrove_propagule[age=0,hanging=true,stage=0]",
    "minecraft:mangrove_propagule[age=1,hanging=true,stage=0]",
    "minecraft:mangrove_propagule[age=2,hanging=true,stage=0]",
    "minecraft:mangrove_propagule[age=3,hanging=true,stage=0]",
    "minecraft:mangrove_propagule[age=4,hanging=true,stage=0]",
];
/// Vines by the face they hang on: east, south, west, north.
const VINE: [&str; 4] = [
    "minecraft:vine[east=true]",
    "minecraft:vine[south=true]",
    "minecraft:vine[west=true]",
    "minecraft:vine[north=true]",
];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    LOG[0], LOG[1], LOG[2], ROOTS, MUDDY_ROOTS, MOSS, NEST,
    LEAVES[0], LEAVES[1], LEAVES[2], LEAVES[3], LEAVES[4], LEAVES[5],
    PROPAGULE[0], PROPAGULE[1], PROPAGULE[2], PROPAGULE[3], PROPAGULE[4],
    VINE[0], VINE[1], VINE[2], VINE[3],
];

pub const ENTRY: Entry = Entry { name: "mangrove", blocks: BLOCKS, new: |w| Box::new(Mangroves::new(w)) };

const TAG: u64 = 0x5232_494D_414E_4752; // "R2IMANGR"
const GRID: i32 = 13;
const RADIUS: i32 = 8;
const SIDE: i32 = RADIUS * 2 + 1;
const STEPS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

// Voxel codes (Java's): 0 air; 1..3 log axes y, x, z; 4 dry root; 5 wet root;
// 6 muddy root; 7 moss; 8 nest; 16..21 leaf distance 1..6; 24..28 propagule
// age 0..4; 32..35 vine face east, south, west, north.
const LEAF_MARK: u8 = 21;

/// One planned mangrove: its voxels over the 17x17 footprint, from `low` up.
#[derive(Clone, Debug)]
struct Tree {
    x: i32,
    z: i32,
    low: i32,
    height: i32,
    cells: Vec<u8>,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, RADIUS)
    }
}

/// The voxel grid under construction.
struct Voxels {
    min_x: i32,
    min_z: i32,
    low: i32,
    height: i32,
    cells: Vec<u8>,
}

impl Voxels {
    fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let (dx, dy, dz) = (x - self.min_x, y - self.low, z - self.min_z);
        if dx < 0 || dx >= SIDE || dz < 0 || dz >= SIDE || dy < 0 || dy >= self.height {
            return None;
        }
        Some(((dy * SIDE + dz) * SIDE + dx) as usize)
    }

    fn at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.index(x, y, z).map_or(0, |i| self.cells[i])
    }

    fn put(&mut self, x: i32, y: i32, z: i32, code: u8) {
        if let Some(i) = self.index(x, y, z) {
            self.cells[i] = code;
        }
    }

    /// The position of cell `i`.
    fn pos(&self, i: usize) -> (i32, i32, i32) {
        let i = i as i32;
        (self.min_x + i % SIDE, self.low + i / (SIDE * SIDE), self.min_z + (i / SIDE) % SIDE)
    }
}

/// Columns probed while planning one tree.
struct Cols<'a> {
    world: &'a World,
    map: HashMap<(i32, i32), Col>,
}

impl Cols<'_> {
    fn get(&mut self, x: i32, z: i32) -> Col {
        let world = self.world;
        *self.map.entry((x, z)).or_insert_with(|| col(world, x, z))
    }
}

pub struct Mangroves {
    world: World,
    biome: u16,
    trees: Trees<Tree>,
    chunks: ChunkTrees<Tree>,
}

impl Mangroves {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, GRID, Spacing::new(7, 10, 15));
        Self { world: world.clone(), biome: family(Biome::MangroveSwamp), trees: Trees::new(grid, RADIUS, 512), chunks: ChunkTrees::new() }
    }

    fn owned(&self, b: u16) -> bool {
        !is_region(b) && base_of(b) == self.biome
    }

    /// Java `domain`: owned, not the sea, at most 5 deep, firm ground.
    fn domain(&self, c: &Col) -> bool {
        self.owned(c.biome) && !c.ocean && c.depth() <= 5 && firm(c.biome)
    }

    /// Java `viable`: the density draw and the neighbour's domain.
    fn viable(&self, s: &Site) -> bool {
        bound(s.hash, 100) < 94 && self.owned(super::biome(&self.world, s.x, s.z)) && self.domain(&col(&self.world, s.x, s.z))
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        if bound(h, 100) >= 94 || !self.owned(super::biome(&self.world, s.x, s.z)) {
            return None;
        }
        if !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let (x, z) = (s.x, s.z);
        let mut cols = Cols { world: &self.world, map: HashMap::new() };
        let root = cols.get(x, z);
        if !self.domain(&root) {
            return None;
        }
        let (mut low, mut high, mut cover) = (root.floor, root.floor, root.top);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let c = cols.get(x + dx, z + dz);
                if !self.domain(&c) {
                    return None;
                }
                (low, high, cover) = (low.min(c.floor), high.max(c.floor), cover.max(c.top));
            }
        }
        let lattice = Lattice::new(&self.world, x, z, RADIUS);
        (low, high, cover) = (low.min(lattice.low()), high.max(lattice.high()), cover.max(lattice.cover()));
        // The four buttresses' columns, read exactly: their roots end in the soil.
        let arm = |d: i32| -> (i32, i32, i32) {
            let (dx, dz) = dir(d);
            (dx, dz, 3 + bound(mix(h.wrapping_add(d as u64)), 3))
        };
        for d in 0..4 {
            let (dx, dz, length) = arm(d);
            for step in 1..=length {
                let c = cols.get(x + dx * step, z + dz * step);
                (low, high, cover) = (low.min(c.floor), high.max(c.floor), cover.max(c.top));
            }
        }
        if high - low > 9 {
            return None;
        }
        let tall = bound(h >> 32, 100) < 85;
        let nest = bound(h >> 48, 100) == 0;
        let offset = if tall { 3 + bound(h >> 36, 5) } else { 1 + bound(h >> 36, 3) };
        let base = (root.floor + offset).max(cover + 2);
        let trunk = if tall { 13 + bound(h >> 42, 7) } else { 7 + bound(h >> 42, 5) };
        let (fork, top, nest_y) = (base + trunk - 4, base + trunk + 3, (base + 1).max(cover + 3));
        if top >= MAX_Y {
            return None;
        }
        let height = top - low;
        let mut v = Voxels { min_x: x - RADIUS, min_z: z - RADIUS, low, height, cells: vec![0; (SIDE * SIDE * height) as usize] };

        // The centre root and four flaring, face-connected buttresses ending in the soil.
        let root_at = |v: &mut Voxels, cols: &mut Cols, px: i32, py: i32, pz: i32| {
            let c = cols.get(px, pz);
            let code = if py == c.floor {
                6
            } else if py < c.floor {
                return;
            } else if py <= c.top {
                5
            } else {
                4
            };
            v.put(px, py, pz, code);
        };
        for y in root.floor + 1..base {
            root_at(&mut v, &mut cols, x, y, z);
        }
        root_at(&mut v, &mut cols, x, root.floor, z);
        for d in 0..4 {
            let (dx, dz, length) = arm(d);
            let mut y = base - 1;
            for step in 1..=length {
                let (px, pz) = (x + dx * step, z + dz * step);
                let target = (high + 1).max(base - 1 - step);
                // The horizontal turn comes before the descent, so the root stays connected.
                for py in (target..=y).rev() {
                    root_at(&mut v, &mut cols, px, py, pz);
                }
                y = target;
                if step == length {
                    let floor = cols.get(px, pz).floor;
                    for py in (floor..y).rev() {
                        root_at(&mut v, &mut cols, px, py, pz);
                    }
                }
            }
        }
        for y in base..=fork {
            v.put(x, y, z, 1);
        }
        let mut crowns = vec![(x, fork + 3, z)];
        let (direction, arms) = (bound(h >> 55, 4), if tall { 3 } else { 2 });
        for a in 0..arms {
            let d = (direction + if a == 1 { 2 } else { a }) & 3;
            let (dx, dz) = dir(d);
            let length = 2 + bound(mix(h.wrapping_add((a * 43) as u64)), 2);
            for step in 1..=length {
                v.put(x + dx * step, fork + step - 1, z + dz * step, if dx == 0 { 3 } else { 2 });
                v.put(x + dx * step, fork + step, z + dz * step, 1);
            }
            crowns.push((x + dx * length, fork + length + 1, z + dz * length));
        }
        for &(cx, cy, cz) in &crowns {
            for dy in -2..=2 {
                let r = match dy {
                    2 => 1,
                    1 | -2 => 2,
                    _ => 3,
                };
                for dx in -r..=r {
                    for dz in -r..=r {
                        if dx * dx + dz * dz > r * r + 1 {
                            continue;
                        }
                        let (px, py, pz) = (cx + dx, cy + dy, cz + dz);
                        if let Some(i) = v.index(px, py, pz) {
                            if v.cells[i] == 0 && bound(mix(h ^ xz(px, pz) ^ (py as i64 as u64)), 12) != 0 {
                                v.cells[i] = LEAF_MARK;
                            }
                        }
                    }
                }
            }
        }
        // Leaf distances over the actual trunk and branch graph.
        let mut distance = vec![-1i8; v.cells.len()];
        let mut queue = VecDeque::new();
        for (i, &c) in v.cells.iter().enumerate() {
            if (1..=3).contains(&c) {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let d = distance[i];
            if d == 6 {
                continue;
            }
            let (px, py, pz) = v.pos(i);
            for (sx, sy, sz) in STEPS {
                if let Some(j) = v.index(px + sx, py + sy, pz + sz) {
                    if v.cells[j] == LEAF_MARK && distance[j] < 0 {
                        distance[j] = d + 1;
                        queue.push_back(j);
                    }
                }
            }
        }
        for (c, &d) in v.cells.iter_mut().zip(&distance) {
            if *c == LEAF_MARK {
                *c = if d > 0 { (15 + d) as u8 } else { 0 };
            }
        }
        // Moss only on dry exposed roots.
        for i in 0..v.cells.len() {
            if v.cells[i] == 4 && bound(mix(h.wrapping_add(i as u64)), 2) == 0 {
                let (px, py, pz) = v.pos(i);
                if let Some(up) = v.index(px, py + 1, pz) {
                    if v.cells[up] == 0 {
                        v.cells[up] = 7;
                    }
                }
            }
        }
        let top_at = |cols: &Cols, px: i32, pz: i32| cols.map.get(&(px, pz)).map_or_else(|| lattice.top_near(px, pz), |c| c.top);
        // Hanging propagules at every age, spaced apart.
        for pz in v.min_z..v.min_z + SIDE {
            for px in v.min_x..v.min_x + SIDE {
                for py in top_at(&cols, px, pz) + 3..top - 1 {
                    let (Some(i), Some(up), Some(down)) = (v.index(px, py, pz), v.index(px, py + 1, pz), v.index(px, py - 1, pz)) else {
                        continue;
                    };
                    if !(16..=21).contains(&v.cells[up]) || v.cells[i] != 0 || v.cells[down] != 0 || bound(mix(h ^ i as u64), 7) != 0 {
                        continue;
                    }
                    let spaced = (-1..=1).all(|dx| (-1..=1).all(|dz| !(24..=28).contains(&v.at(px + dx, py, pz + dz))));
                    if spaced {
                        v.cells[i] = 24 + bound(mix(h.wrapping_add((i as u64).wrapping_mul(31))), 5) as u8;
                    }
                }
            }
        }
        // Short vines beside a real leaf, each cell hanging from the one above.
        for i in 0..v.cells.len() {
            if !(16..=21).contains(&v.cells[i]) || bound(mix(h.wrapping_add(i as u64)), 8) != 0 {
                continue;
            }
            let (px, py, pz) = v.pos(i);
            let d = bound(mix(h.wrapping_sub(i as u64)), 4);
            let (dx, dz) = dir(d);
            let (vx, vz) = (px + dx, pz + dz);
            let ground = top_at(&cols, vx, vz);
            let mut length = 0;
            while length < 3 && py - length > ground + 1 {
                let Some(at) = v.index(vx, py - length, vz) else { break };
                if v.cells[at] != 0 || (24..=28).contains(&v.at(vx, py - length + 1, vz)) {
                    break;
                }
                v.cells[at] = 32 + ((d + 2) & 3) as u8;
                length += 1;
            }
        }
        if nest {
            v.put(x + 1, nest_y, z, 8);
            // Keep the nest's entrance clear.
            v.put(x + 1, nest_y, z + 1, 0);
        }
        Some(Tree { x, z, low, height, cells: v.cells })
    }

    /// The tree's cells over column (x, z).
    fn bands(t: &Tree, x: i32, z: i32, out: &mut Vec<Cell>) {
        let (dx, dz) = (x - (t.x - RADIUS), z - (t.z - RADIUS));
        if !(0..SIDE).contains(&dx) || !(0..SIDE).contains(&dz) {
            return;
        }
        for dy in 0..t.height {
            let code = t.cells[((dy * SIDE + dz) * SIDE + dx) as usize];
            let (rank, block, place) = match code {
                0 => continue,
                1..=3 => (4, LOG[code as usize - 1], Place::Soft),
                4 | 5 => (4, ROOTS, Place::Soft),
                6 => (5, MUDDY_ROOTS, Place::Soil),
                7 => (1, MOSS, Place::Air),
                8 => (4, NEST, Place::Soft),
                16..=21 => (3, leaf(&LEAVES, code as i32 - 15), Place::Soft),
                24..=28 => (1, PROPAGULE[code as usize - 24], Place::Air),
                32..=35 => (1, VINE[code as usize - 32], Place::Air),
                _ => continue,
            };
            out.push(Cell::new(t.low + dy, rank, block, place));
        }
    }
}

/// Direction `d` (0 east, 1 south, 2 west, 3 north) as (dx, dz).
fn dir(d: i32) -> (i32, i32) {
    match d & 3 {
        0 => (1, 0),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (0, -1),
    }
}

impl Family for Mangroves {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        owned_near(chunk, RADIUS, |b| b == self.biome) && self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let trees = self.chunks.get(column.chunk, &self.trees, |s| self.plan(s));
        let mut cells = Vec::new();
        for t in trees.iter() {
            if t.footprint().contains(x, z) {
                Self::bands(t, x, z, &mut cells);
            }
        }
        emit(&mut cells, out);
    }
}
