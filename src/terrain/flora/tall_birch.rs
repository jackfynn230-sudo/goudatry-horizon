//! Tall birch: normal and tall birches, short and long fallen birch logs and
//! bee nests in the old-growth birch forest (Java `EpicTallBirchField` /
//! `EpicTallBirchNative`, revision `owned_tall_birch_r2f_1_density01173`).
//!
//! - **Sites:** a 12-block grid, 90 sites in 100 viable, rooms of 6, 9 and 14.
//! - **Kinds:** half are tall birches (18-27 blocks, crown radius 4), 40 in 100
//!   normal ones (11-15, radius 3), 5 a fallen birch 5-8 long and 5 a fallen
//!   tall birch 9-15 long. The crown is five layers under the top (radius 1, 3,
//!   then the full radius for three layers, one less at the top, then 1 and a
//!   leader). One standing birch in 128 has a south-facing nest six under its top.
//! - **Fallen logs:** a 2-block stump, the log two blocks off it along x or z,
//!   a red and a brown mushroom on it; ground at most one block uneven under
//!   the four corners, the log at the highest corner.
//!
//! Left out: the nests' bees (block entities; the nests are empty).


use super::super::biomes::{family, is_region, Family as Biome};
use super::super::World;
use super::broadleaf::{
    bound, corners, dry, emit, fits, join, near, standard, survey, tree_soil, Axis, Local, Part, BEE_NEST, BIRCH_LEAVES,
    BIRCH_LOG, BROWN_MUSHROOM, RED_MUSHROOM,
};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};

const ALL: [&str; 12] = join(&[&BIRCH_LOG, &BIRCH_LEAVES, &[BEE_NEST, RED_MUSHROOM, BROWN_MUSHROOM]]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "tall_birch", blocks: BLOCKS, new: |w| Box::new(TallBirch::new(w)) };

const GRID: i32 = 12;
/// The longest fallen tall birch (15) plus its stump gap.
const REACH: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Normal,
    Tall,
    Fallen,
    FallenTall,
}

#[derive(Clone, Copy, Debug)]
struct Tree {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    kind: Kind,
    along_x: bool,
    length: i32,
    nest: bool,
}

impl Tree {
    /// Java `descriptor(x, z, floor, h)`.
    fn new(x: i32, z: i32, floor: i32, h: u64) -> Self {
        let choice = bound(h >> 32, 100);
        let kind = match choice {
            0..50 => Kind::Tall,
            50..90 => Kind::Normal,
            90..95 => Kind::Fallen,
            _ => Kind::FallenTall,
        };
        let fallen = matches!(kind, Kind::Fallen | Kind::FallenTall);
        let tall = matches!(kind, Kind::Tall | Kind::FallenTall);
        Tree {
            x,
            z,
            floor,
            height: if tall { 18 + bound(h >> 40, 10) } else { 11 + bound(h >> 40, 5) },
            kind,
            along_x: h & 1 == 0,
            length: if tall { 9 + bound(h >> 48, 7) } else { 5 + bound(h >> 48, 4) },
            nest: !fallen && bound(h >> 54, 128) == 0,
        }
    }

    fn fallen(&self) -> bool {
        matches!(self.kind, Kind::Fallen | Kind::FallenTall)
    }

    fn radius(&self) -> i32 {
        if matches!(self.kind, Kind::Tall | Kind::FallenTall) { 4 } else { 3 }
    }

    /// One past the highest block.
    fn top(&self) -> i32 {
        self.floor + if self.fallen() { 3 } else { self.height + 3 }
    }

    /// Java `bands(t, x, z, ground)`.
    fn parts(&self, x: i32, z: i32, ground: i32, out: &mut Vec<(i32, i32, Part)>) {
        if !self.footprint().contains(x, z) {
            return;
        }
        let (dx, dz) = (x - self.x, z - self.z);
        let r = dx.abs() + dz.abs();
        let top = self.floor + self.height;
        for y in ground + 1..self.top() {
            let mut part = None;
            if self.fallen() {
                let index = if self.along_x { dx - 2 } else { dz - 2 };
                if dx == 0 && dz == 0 && y < self.floor + 3 {
                    part = Some(Part::Log(Axis::Y));
                } else if (if self.along_x { dz == 0 } else { dx == 0 }) && index >= 0 && index < self.length {
                    if y == self.floor + 1 {
                        part = Some(Part::Log(if self.along_x { Axis::X } else { Axis::Z }));
                    } else if y == self.floor + 2 && (index == 1 || index == self.length - 2) {
                        part = Some(if index == 1 { Part::RedMushroom } else { Part::BrownMushroom });
                    }
                }
            } else {
                if r == 0 && y < top {
                    part = Some(Part::Log(Axis::Y));
                }
                if self.nest && dx == 1 && dz == 0 && y == top - 6 {
                    part = Some(Part::Nest);
                }
                let offset = y - top;
                let radius = match offset {
                    -5 => 1,
                    -4 => 3,
                    -3..=-1 => self.radius(),
                    0 => self.radius() - 1,
                    1 => 1,
                    2 => 0,
                    _ => -1,
                };
                if part.is_none() && r <= radius {
                    part = Some(Part::Leaves((r + (offset + 1).max(0)).max(1)));
                }
            }
            if let Some(p) = part {
                out.push((y, y, p));
            }
        }
    }
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        let (x, z) = (self.x, self.z);
        if self.fallen() {
            Footprint::new(
                x - 1,
                z - 1,
                if self.along_x { x + self.length + 1 } else { x + 1 },
                if self.along_x { z + 1 } else { z + self.length + 1 },
            )
        } else {
            Footprint::around(x, z, self.radius())
        }
    }
}

pub struct TallBirch {
    world: World,
    biome: u16,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl TallBirch {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4642_4952_4348, GRID, Spacing::new(6, 9, 14)); // "R2FBIRCH"
        Self {
            world: world.clone(),
            biome: family(Biome::OldGrowthBirchForest),
            trees: Trees::new(grid, REACH, 4096),
            local: Local::new(),
        }
    }

    fn owns(&self, biome: u16) -> bool {
        super::super::biomes::base_of(biome) == self.biome
    }

    fn ground(&self, p: &Probe) -> bool {
        self.owns(p.biome) && tree_soil(p.biome) && dry(p)
    }

    fn viable(&self, s: &Site) -> bool {
        if bound(s.hash, 100) >= 90 {
            return false;
        }
        let b = super::biome(&self.world, s.x, s.z);
        self.owns(b) && tree_soil(b)
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let root = probe(&self.world, s.x, s.z);
        let mut t = Tree::new(s.x, s.z, root.floor, s.hash);
        let cols = if t.fallen() { corners(t.footprint()).to_vec() } else { Vec::new() };
        let relief = survey(&self.world, &root, cols, |p| self.ground(p))?;
        if relief.span() > if t.fallen() { 1 } else { 4 } || !fits(relief.high, t.height) {
            return None;
        }
        if t.fallen() {
            t.floor = relief.high;
        }
        Some(t)
    }
}

impl Family for TallBirch {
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
            t.parts(x, z, floor, &mut parts);
            emit(&mut parts, out, |p| standard(p, &BIRCH_LOG, &BIRCH_LEAVES));
        }
    }
}
