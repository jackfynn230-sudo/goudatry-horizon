//! Woodland: oak and birch broadleaf trees with bee nests, fallen logs and leaf
//! litter in the forest and birch forest (Java `EpicWoodlandField` /
//! `EpicWoodlandNative`, revision `owned_woodland_r2b_1_density01173`).
//!
//! - **Sites:** a 9-block grid, 86 sites in 100 viable, rooms of 4, 7 and 11
//!   blocks with priority inhibition between viable neighbours.
//! - **Trees:** birch in the birch forest and one in four elsewhere, else oak.
//!   Standing trees are 9-15 blocks tall (birch 11-17) under a five-layer crown
//!   (radius 1, 3, 4, 4, 4, 3, 1 for oak; birch one narrower in the broad
//!   layers); one in 48 carries a south-facing bee nest beside the trunk six
//!   under its top. One in 13 is a fallen log instead: a 2-block stump and a
//!   4-7 block log two blocks off it along x or z, with a red and a brown
//!   mushroom on it and a vine on an oak stump's west face.
//! - **Ground:** the root column (and a fallen log's four corners) on the
//!   biomes' own soil, dry; a fallen log's ground at most one block uneven.
//! - **Litter:** three columns in five within 4 blocks (Manhattan) of the trunk
//!   get a four-segment leaf-litter pile on the ground.
//!
//! Left out: Java filled the nests with two or three bees (a block entity);
//! runs place block states only, so the nests are empty.


use super::super::biomes::{base_of, is_region, BIRCH_FOREST, FOREST};
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{
    bound, corners, dry, emit, fits, join, near, spot, standard, survey, sx, tree_soil, Axis, Local, Part, BEE_NEST,
    BIRCH_LEAVES, BIRCH_LOG, BROWN_MUSHROOM, LITTER, OAK_LEAVES, OAK_LOG, RED_MUSHROOM, VINE_EAST,
};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};

const ALL: [&str; 26] = join(&[
    &OAK_LOG,
    &BIRCH_LOG,
    &OAK_LEAVES,
    &BIRCH_LEAVES,
    &LITTER,
    &[BEE_NEST, VINE_EAST, RED_MUSHROOM, BROWN_MUSHROOM],
]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "woodland", blocks: BLOCKS, new: |w| Box::new(Woodland::new(w)) };

const GRID: i32 = 9;
/// Farthest a footprint reaches from its site, per axis.
const REACH: i32 = 8;

/// One planned woodland tree (Java `EpicWoodlandField.Tree`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Tree {
    pub x: i32,
    pub z: i32,
    /// The root column's top block (a fallen log: the highest corner's).
    pub floor: i32,
    pub height: i32,
    pub birch: bool,
    pub fallen: bool,
    pub along_x: bool,
    pub length: i32,
    pub nest: bool,
    pub hash: u64,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        let (x, z) = (self.x, self.z);
        if self.fallen {
            Footprint::new(
                x - 1,
                z - 4,
                if self.along_x { x + self.length + 1 } else { x + 4 },
                if self.along_x { z + 4 } else { z + self.length + 1 },
            )
        } else {
            Footprint::around(x, z, 4)
        }
    }
}

impl Tree {
    /// The tree's parts in column (x, z), whose top block is `ground` (Java
    /// `bands(t, x, z, ground)`); with `litter` false the litter piles are left
    /// out (the habitat scenes reuse the trunk and crown only).
    pub fn parts(&self, x: i32, z: i32, ground: i32, litter: bool, out: &mut Vec<(i32, i32, Part)>) {
        if !self.footprint().contains(x, z) {
            return;
        }
        let (dx, dz) = (x - self.x, z - self.z);
        let r = dx.abs() + dz.abs();
        let top = self.floor + self.height;
        let first = out.len();
        if self.fallen {
            let index = if self.along_x { dx - 2 } else { dz - 2 };
            if dx == 0 && dz == 0 {
                out.push((ground + 1, self.floor + 2, Part::Log(Axis::Y)));
            } else if (if self.along_x { dz == 0 } else { dx == 0 }) && index >= 0 && index < self.length {
                out.push((self.floor + 1, self.floor + 1, Part::Log(if self.along_x { Axis::X } else { Axis::Z })));
                if index == 1 || index == self.length - 2 {
                    let m = if index == 1 { Part::RedMushroom } else { Part::BrownMushroom };
                    out.push((self.floor + 2, self.floor + 2, m));
                }
            } else if !self.birch && dx == -1 && dz == 0 {
                out.push((self.floor + 1, self.floor + 1, Part::Vine));
            }
        } else {
            if r == 0 {
                out.push((self.floor + 1, top - 1, Part::Log(Axis::Y)));
            }
            if self.nest && dx == 1 && dz == 0 {
                out.push((top - 6, top - 6, Part::Nest));
            }
            for y in top - 5..=top + 2 {
                if r == 0 && y < top {
                    continue;
                }
                let offset = y - top;
                let radius = match offset {
                    -5 => 1,
                    -4 => 3,
                    -3..=-1 => {
                        if self.birch {
                            3
                        } else {
                            4
                        }
                    }
                    0 => {
                        if self.birch {
                            2
                        } else {
                            3
                        }
                    }
                    1 => 1,
                    _ => 0,
                };
                if r <= radius {
                    out.push((y, y, Part::Leaves((r + (y - top + 1).max(0)).min(6))));
                }
            }
        }
        // Four-segment piles, never under the tree's own blocks.
        if litter && r > 0 && r <= 4 && bound(mix(spot(self.hash, x, z)), 5) < 3 {
            let y = ground + 1;
            if !out[first..].iter().any(|&(lo, hi, _)| lo <= y && y <= hi) {
                out.push((y, y, Part::Litter(bound(self.hash ^ sx(x) ^ sx(z), 4) as usize)));
            }
        }
    }
}

pub struct Woodland {
    world: World,
    forest: u16,
    birch_forest: u16,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl Woodland {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4257_4F4F_444C, GRID, Spacing::new(4, 7, 11)); // "R2BWOODL"
        Self {
            world: world.clone(),
            forest: FOREST,
            birch_forest: BIRCH_FOREST,
            trees: Trees::new(grid, REACH, 4096),
            local: Local::new(),
        }
    }

    fn owns(&self, biome: u16) -> bool {
        let b = base_of(biome);
        b == self.forest || b == self.birch_forest
    }

    fn ground(&self, p: &Probe) -> bool {
        self.owns(p.biome) && tree_soil(p.biome) && dry(p)
    }

    /// The cheap one-level test `accept` asks of neighbours: density and biome.
    fn viable(&self, s: &Site) -> bool {
        if bound(s.hash, 100) >= 86 {
            return false;
        }
        let b = super::biome(&self.world, s.x, s.z);
        self.owns(b) && tree_soil(b)
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let h = s.hash;
        let root = probe(&self.world, s.x, s.z);
        let birch = base_of(root.biome) == self.birch_forest || bound(h >> 32, 4) == 0;
        let fallen = bound(h >> 37, 13) == 0;
        let mut t = Tree {
            x: s.x,
            z: s.z,
            floor: root.floor,
            height: if birch { 11 } else { 9 } + bound(h >> 47, 7),
            birch,
            fallen,
            along_x: h & 1 == 0,
            length: 4 + bound(h >> 44, 4),
            nest: !fallen && bound(h >> 54, 48) == 0,
            hash: h,
        };
        let cols = if fallen { corners(t.footprint()).to_vec() } else { Vec::new() };
        let relief = survey(&self.world, &root, cols, |p| self.ground(p))?;
        if relief.span() > if fallen { 1 } else { 4 } || !fits(relief.high, t.height) {
            return None;
        }
        if fallen {
            t.floor = relief.high;
        }
        Some(t)
    }
}

impl Family for Woodland {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        near(chunk, REACH, |b| self.owns(b))
            && !self.local.get(&self.trees, chunk.min_x, chunk.min_z, |s| self.plan(s)).is_empty()
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let trees = self.local.get(&self.trees, column.chunk.min_x, column.chunk.min_z, |s| self.plan(s));
        let mut parts = Vec::new();
        for t in trees.iter() {
            parts.clear();
            t.parts(x, z, floor, true, &mut parts);
            let (log, leaves) = if t.birch { (&BIRCH_LOG, &BIRCH_LEAVES) } else { (&OAK_LOG, &OAK_LEAVES) };
            emit(&mut parts, out, |p| standard(p, log, leaves));
        }
    }
}
