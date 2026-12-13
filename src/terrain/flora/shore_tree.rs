//! Swamp and bank oaks (Java `EpicShoreTreeField` / `EpicShoreTreeNative`), with
//! vines overhanging the water.
//!
//! One site per 11-block cell (spacing 5/8/11 against viable neighbours), in two
//! families, as vanilla's `trees_swamp` and `trees_water` roots were:
//!
//! - **Swamp** (the swamp biome): 85 in 100 sites, on soil dry or under up to 2
//!   blocks of water. Swamp oaks 12 to 17 tall with a wide crown (radius 5) and
//!   vines, 2 to 5 long, hanging beside one leaf in four.
//! - **Shore** (the river and ocean biomes): 15 in 100 sites, on dry ground only.
//!   Oaks 10 to 15 tall (radius 4); one in ten a fancy oak 15 to 23 tall with four
//!   2 or 3 step limbs, each with its own crown (radius 3).
//!
//! The trunk always rises at least 7 above the highest water or ground under the
//! crown; the crown may overhang other biomes and the water but never fills it
//! (leaves start above each column's water or ground). A dry root gets a dirt
//! block under it, as vanilla trees do. A tree is dropped when the ground under its
//! crown rises more than 12 above its root, or the water more than 10.
//!
//! The rivers' and oceans' own ground is gravel and sand, where Java's soil test
//! would refuse every bank oak; here a dry column of those biomes takes a shore
//! oak, and its dirt block makes the ground under it good. Java read every column
//! of the crown; this reads a 5x5 [`Lattice`] and uses its conservative local top.
//! Wood and leaves are [`Place::Soft`] (a swamp trunk stands in the water), the
//! dirt [`Place::Soil`], vines [`Place::Air`].


use std::collections::VecDeque;

use super::lush::{bound, col, emit, leaf, leaves, owned_near, soil, xz, Cell, ChunkTrees, Lattice};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{
    base_of, family, is_region, Family as Biome, DEEP_FROZEN_OCEAN, DEEP_OCEAN, FROZEN_OCEAN, FROZEN_RIVER, OCEAN,
    RIVER, SWAMP, WARM_OCEAN,
};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;

const LOG: [&str; 3] = ["minecraft:oak_log[axis=y]", "minecraft:oak_log[axis=x]", "minecraft:oak_log[axis=z]"];
const DIRT: &str = "minecraft:dirt";
const LEAVES: [&str; 6] = leaves!("oak");
/// Vines by the face they hang on: north, east, south, west.
const VINE: [&str; 4] = [
    "minecraft:vine[north=true]",
    "minecraft:vine[east=true]",
    "minecraft:vine[south=true]",
    "minecraft:vine[west=true]",
];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    LOG[0], LOG[1], LOG[2], DIRT,
    LEAVES[0], LEAVES[1], LEAVES[2], LEAVES[3], LEAVES[4], LEAVES[5],
    VINE[0], VINE[1], VINE[2], VINE[3],
];

pub const ENTRY: Entry = Entry { name: "shore_tree", blocks: BLOCKS, new: |w| Box::new(ShoreTrees::new(w)) };

const TAG: u64 = 0x5232_4D53_484F_5245; // "R2MSHORE"
const GRID: i32 = 11;
const RADIUS: i32 = 8;
const SIDE: i32 = RADIUS * 2 + 1;
const STEPS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
const LEAF_MARK: u8 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Swamp,
    Shore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    SwampOak,
    Oak,
    FancyOak,
}

impl Kind {
    fn radius(self) -> i32 {
        match self {
            Kind::FancyOak => 6,
            Kind::SwampOak => 5,
            Kind::Oak => 4,
        }
    }
}

/// One planned tree: voxels over the 17x17 square, from its root's floor up.
/// Codes: 1..3 log axes y, x, z; 4 dirt; 16..21 leaf distance 1..6; 32..35 vine
/// face north, east, south, west.
#[derive(Clone, Debug)]
struct Tree {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    radius: i32,
    cells: Vec<u8>,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.radius)
    }
}

pub struct ShoreTrees {
    world: World,
    shore: [u16; 4],
    trees: Trees<Tree>,
    chunks: ChunkTrees<Tree>,
}

impl ShoreTrees {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, GRID, Spacing::new(5, 8, 11));
        let shore = [
            family(Biome::ColdOcean),
            family(Biome::LukewarmOcean),
            family(Biome::DeepColdOcean),
            family(Biome::DeepLukewarmOcean),
        ];
        Self { world: world.clone(), shore, trees: Trees::new(grid, 6, 2048), chunks: ChunkTrees::new() }
    }

    /// The family of a base biome: the swamp, or the waters `trees_water` grew in.
    fn group(&self, base: u16) -> Option<Group> {
        match base {
            SWAMP => Some(Group::Swamp),
            OCEAN | DEEP_OCEAN | FROZEN_OCEAN | WARM_OCEAN | RIVER | FROZEN_RIVER | DEEP_FROZEN_OCEAN => Some(Group::Shore),
            b if self.shore.contains(&b) => Some(Group::Shore),
            _ => None,
        }
    }

    /// Group, density draw and ground of a site (Java `viable`).
    fn rooted(&self, s: &Site) -> Option<Group> {
        let b = super::biome(&self.world, s.x, s.z);
        if is_region(b) {
            return None;
        }
        let g = self.group(base_of(b))?;
        let (odds, deep) = match g {
            Group::Swamp => (85, 2),
            Group::Shore => (15, 0),
        };
        if bound(s.hash, 100) >= odds || (g == Group::Swamp && !soil(b)) {
            return None;
        }
        let c = col(&self.world, s.x, s.z);
        (0..=deep).contains(&c.depth()).then_some(g)
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        let group = self.rooted(s)?;
        if !self.trees.grid.accept(s, |n| self.rooted(n).is_some()) {
            return None;
        }
        let (x, z) = (s.x, s.z);
        let root = col(&self.world, x, z);
        let kind = match group {
            Group::Swamp => Kind::SwampOak,
            Group::Shore if bound(h >> 32, 10) == 0 => Kind::FancyOak,
            Group::Shore => Kind::Oak,
        };
        let radius = kind.radius();
        let lattice = Lattice::new(&self.world, x, z, radius);
        let floor = root.floor;
        let (high, cover) = (lattice.high().max(floor), lattice.cover().max(root.top));
        if high - floor > 12 || cover - floor > 10 {
            return None;
        }
        let nominal = match kind {
            Kind::FancyOak => 15 + bound(h >> 42, 9),
            Kind::SwampOak => 12 + bound(h >> 42, 6),
            Kind::Oak => 10 + bound(h >> 42, 6),
        };
        let stem_top = (floor + nominal).max(cover + 7);
        let top = stem_top + 3;
        if top >= MAX_Y {
            return None;
        }
        let height = top - floor;
        let (gx, gz) = (x - RADIUS, z - RADIUS);
        let index = |px: i32, py: i32, pz: i32| -> Option<usize> {
            let (dx, dy, dz) = (px - gx, py - floor, pz - gz);
            if dx < 0 || dx >= SIDE || dz < 0 || dz >= SIDE || dy < 0 || dy >= height {
                return None;
            }
            Some(((dy * SIDE + dz) * SIDE + dx) as usize)
        };
        let pos = |i: usize| -> (i32, i32, i32) {
            let i = i as i32;
            (gx + i % SIDE, floor + i / (SIDE * SIDE), gz + (i / SIDE) % SIDE)
        };
        let top_at = |px: i32, pz: i32| if (px, pz) == (x, z) { root.top } else { lattice.top_near(px, pz) };
        let mut data = vec![0u8; (SIDE * SIDE * height) as usize];
        let put = |data: &mut Vec<u8>, px: i32, py: i32, pz: i32, code: u8| {
            if let Some(i) = index(px, py, pz) {
                data[i] = code;
            }
        };
        for y in floor + 1..stem_top {
            put(&mut data, x, y, z, 1);
        }
        // A dry root's ground becomes dirt, as under vanilla trees (wet beds are mud).
        if !root.wet {
            put(&mut data, x, floor, z, 4);
        }
        let mut crowns = vec![(x, stem_top, z)];
        if kind == Kind::FancyOak {
            let fork = stem_top - 4;
            for d in 0..4i32 {
                let (dx, dz) = match d {
                    0 => (1, 0),
                    1 => (0, 1),
                    2 => (-1, 0),
                    _ => (0, -1),
                };
                let length = 2 + bound(mix(h.wrapping_add(d as u64)), 2);
                for step in 1..=length {
                    put(&mut data, x + dx * step, fork + step - 1, z + dz * step, if dx == 0 { 3 } else { 2 });
                    put(&mut data, x + dx * step, fork + step, z + dz * step, 1);
                }
                crowns.push((x + dx * length, stem_top - 1, z + dz * length));
            }
        }
        let crown_r = match kind {
            Kind::FancyOak => 3,
            Kind::SwampOak => 5,
            Kind::Oak => 4,
        };
        for &(cx, cy, cz) in &crowns {
            for dy in -4..=2 {
                let r = match dy {
                    -4 => 1,
                    -3 => 3,
                    1 => 2,
                    2 => 1,
                    _ => crown_r,
                };
                for dx in -r..=r {
                    for dz in -r..=r {
                        if dx * dx + dz * dz > r * r + 1 {
                            continue;
                        }
                        let (xx, yy, zz) = (cx + dx, cy + dy, cz + dz);
                        if xx < x - radius || xx > x + radius || zz < z - radius || zz > z + radius {
                            continue;
                        }
                        let Some(i) = index(xx, yy, zz) else { continue };
                        if data[i] != 0 || yy <= top_at(xx, zz) {
                            continue;
                        }
                        if bound(mix(h ^ xz(xx, zz) ^ (yy as i64 as u64)), 20) != 0 {
                            data[i] = LEAF_MARK;
                        }
                    }
                }
            }
        }
        // Leaf distances over the real wood.
        let mut distance = vec![-1i8; data.len()];
        let mut queue = VecDeque::new();
        for (i, &c) in data.iter().enumerate() {
            if (1..=3).contains(&c) {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let d = distance[i];
            if d >= 6 {
                continue;
            }
            let (xx, yy, zz) = pos(i);
            for (sx, sy, sz) in STEPS {
                if let Some(j) = index(xx + sx, yy + sy, zz + sz) {
                    if data[j] == LEAF_MARK && distance[j] < 0 {
                        distance[j] = d + 1;
                        queue.push_back(j);
                    }
                }
            }
        }
        for (c, &d) in data.iter_mut().zip(&distance) {
            if *c == LEAF_MARK {
                *c = if d > 0 { (15 + d) as u8 } else { 0 };
            }
        }
        // Swamp vines beside one leaf in four, hanging toward the water.
        if kind == Kind::SwampOak {
            for i in 0..data.len() {
                if !(16..=21).contains(&data[i]) || bound(mix(h.wrapping_add(i as u64)), 4) != 0 {
                    continue;
                }
                let (xx, yy, zz) = pos(i);
                let d = bound(mix(h.wrapping_sub(i as u64)), 4);
                let dx = match d {
                    1 => 1,
                    3 => -1,
                    _ => 0,
                };
                let dz = match d {
                    2 => 1,
                    0 => -1,
                    _ => 0,
                };
                let (vx, vz) = (xx + dx, zz + dz);
                if vx < x - radius || vx > x + radius || vz < z - radius || vz > z + radius {
                    continue;
                }
                let ground = top_at(vx, vz);
                let length = 2 + bound(mix(h.wrapping_add((i as u64).wrapping_mul(31))), 4);
                let mut step = 0;
                while step < length && yy - step > ground {
                    let Some(at) = index(vx, yy - step, vz) else { break };
                    if data[at] != 0 {
                        break;
                    }
                    data[at] = 32 + ((d + 2) & 3) as u8;
                    step += 1;
                }
            }
        }
        Some(Tree { x, z, floor, height, radius, cells: data })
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
                1..=3 => (3, LOG[code as usize - 1], Place::Soft),
                4 => (4, DIRT, Place::Soil),
                16..=21 => (2, leaf(&LEAVES, code as i32 - 15), Place::Soft),
                32..=35 => (1, VINE[code as usize - 32], Place::Air),
                _ => continue,
            };
            out.push(Cell::new(t.floor + dy, rank, block, place));
        }
    }
}

impl Family for ShoreTrees {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        owned_near(chunk, 6, |b| self.group(b).is_some()) && self.trees.any_in(chunk.area(), |s| self.plan(s))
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
