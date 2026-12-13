//! Dark forest: a mixed forest of dark oaks, oaks, fancy oaks and birches with
//! huge red and brown mushrooms, fallen logs and leaf litter (Java
//! `EpicDarkForestField` / `EpicDarkForestNative`, revision
//! `owned_dark_forest_r2g_1_density01173`).
//!
//! - **Sites:** an 11-block grid, 92 sites in 100 viable, rooms of 6, 9 and 14.
//! - **Kinds (of 100):** 55 dark oaks (2x2 trunk, 15-23 tall, crown radius 6,
//!   two 3-block limbs four under the top with an upright tip), 13 birches
//!   (12-18, radius 3), 10 oaks (11-16, radius 4), 7 fancy oaks (14-22, radius
//!   5, two 2-block limbs), 5 huge brown and 5 huge red mushrooms (7-11 and
//!   8-12 tall), 3 fallen oaks and 2 fallen birches (4-7 and 5-8 long).
//! - **Crowns:** layers from six under the top to two over it (radius 1, 3, the
//!   canopy for four layers, one less, 2, 1); leaves within six of the trunk or
//!   a limb, at their real distance.
//! - **Mushrooms:** a stem with vanilla's cap shapes (a flat 9x9 brown cap
//!   without corners; a red dome of rings 2, 3, 4, 4) and their faces: outer
//!   faces showing, undersides and touching faces inside.
//! - **Ground:** the trunk columns on the biome's own soil, dry, at most 4 (3
//!   for mushrooms, 1 for fallen logs) uneven. Three columns in five near a
//!   standing tree get a leaf-litter pile.
//!
//! Left out: nothing of the plan; the fallen oaks' stump vines come along.


use super::super::biomes::{base_of, is_region, DARK_FOREST};
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{
    bound, corners, dry, emit, fits, join, near, spot, standard, survey, sx, tree_soil, Axis, Local, Part, BIRCH_LEAVES,
    BIRCH_LOG, BROWN_MUSHROOM, DARK_OAK_LEAVES, DARK_OAK_LOG, LITTER, OAK_LEAVES, OAK_LOG, RED_MUSHROOM, VINE_EAST,
};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};

/// Red mushroom blocks by face mask (bit 0 north, 1 east, 2 south, 3 west, 4 up).
const RED_CAP: [&str; 32] = [
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=false,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=false,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=false,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=false,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=true,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=true,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=true,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=true,up=false,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=false,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=false,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=false,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=false,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=true,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=true,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=true,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=true,up=false,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=false,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=false,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=false,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=false,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=true,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=true,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=true,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=true,up=true,west=false]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=false,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=false,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=false,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=false,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=false,south=true,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=false,north=true,south=true,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=false,south=true,up=true,west=true]",
    "minecraft:red_mushroom_block[down=false,east=true,north=true,south=true,up=true,west=true]",
];
/// Brown mushroom blocks by face mask.
const BROWN_CAP: [&str; 32] = [
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=false,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=false,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=false,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=false,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=true,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=true,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=true,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=true,up=false,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=false,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=false,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=false,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=false,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=true,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=true,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=true,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=true,up=false,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=false,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=false,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=false,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=false,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=true,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=true,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=true,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=true,up=true,west=false]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=false,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=false,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=false,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=false,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=false,south=true,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=false,north=true,south=true,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=false,south=true,up=true,west=true]",
    "minecraft:brown_mushroom_block[down=false,east=true,north=true,south=true,up=true,west=true]",
];
const STEM: &str = "minecraft:mushroom_stem[down=false,east=true,north=true,south=true,up=false,west=true]";

const ALL: [&str; 99] = join(&[
    &OAK_LOG,
    &BIRCH_LOG,
    &DARK_OAK_LOG,
    &OAK_LEAVES,
    &BIRCH_LEAVES,
    &DARK_OAK_LEAVES,
    &LITTER,
    &RED_CAP,
    &BROWN_CAP,
    &[STEM, VINE_EAST, RED_MUSHROOM, BROWN_MUSHROOM],
]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "dark_forest", blocks: BLOCKS, new: |w| Box::new(DarkForest::new(w)) };

const GRID: i32 = 11;
/// The longest fallen birch (8) plus its stump gap; a dark oak's crown reaches 7.
const REACH: i32 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    DarkOak,
    Oak,
    FancyOak,
    Birch,
    FallenOak,
    FallenBirch,
    HugeRed,
    HugeBrown,
}

/// A limb log.
#[derive(Clone, Copy, Debug)]
struct Limb {
    x: i32,
    y: i32,
    z: i32,
    axis: Axis,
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
    hash: u64,
    limbs: [Option<Limb>; 8],
}

/// What a cap or stem cell of a huge mushroom is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fungus {
    Stem,
    Red,
    Brown,
}

impl Tree {
    /// Java `descriptor(x, z, floor, h, geometry)`.
    fn new(x: i32, z: i32, floor: i32, h: u64, geometry: bool) -> Self {
        let kind = match bound(h >> 32, 100) {
            0..55 => Kind::DarkOak,
            55..68 => Kind::Birch,
            68..78 => Kind::Oak,
            78..85 => Kind::FancyOak,
            85..90 => Kind::HugeBrown,
            90..95 => Kind::HugeRed,
            95..98 => Kind::FallenOak,
            _ => Kind::FallenBirch,
        };
        let height = match kind {
            Kind::DarkOak => 15 + bound(h >> 40, 9),
            Kind::FancyOak => 14 + bound(h >> 40, 9),
            Kind::Oak => 11 + bound(h >> 40, 6),
            Kind::Birch => 12 + bound(h >> 40, 7),
            Kind::HugeBrown => 7 + bound(h >> 40, 5),
            Kind::HugeRed => 8 + bound(h >> 40, 5),
            _ => 2,
        };
        let mut limbs = [None; 8];
        let top = floor + height;
        let mut n = 0;
        let mut add = |l: Limb| {
            limbs[n] = Some(l);
            n += 1;
        };
        if geometry && kind == Kind::DarkOak {
            for side in [-1, 1] {
                let lz = z + if side < 0 { 0 } else { 1 };
                for i in 1..=3 {
                    add(Limb { x: x + if side < 0 { -i } else { 1 + i }, y: top - 4, z: lz, axis: Axis::X });
                }
                add(Limb { x: x + if side < 0 { -3 } else { 4 }, y: top - 3, z: lz, axis: Axis::Y });
            }
        }
        if geometry && kind == Kind::FancyOak {
            for side in [-1, 1] {
                for i in 1..=2 {
                    add(Limb { x, y: top - 4, z: z + i * side, axis: Axis::Z });
                }
                add(Limb { x, y: top - 3, z: z + 2 * side, axis: Axis::Y });
            }
        }
        Tree {
            x,
            z,
            floor,
            height,
            kind,
            along_x: h & 1 == 0,
            length: if kind == Kind::FallenBirch { 5 } else { 4 } + bound(h >> 49, 4),
            hash: h,
            limbs,
        }
    }

    fn fallen(&self) -> bool {
        matches!(self.kind, Kind::FallenOak | Kind::FallenBirch)
    }

    fn fungus(&self) -> bool {
        matches!(self.kind, Kind::HugeRed | Kind::HugeBrown)
    }

    fn birch(&self) -> bool {
        matches!(self.kind, Kind::Birch | Kind::FallenBirch)
    }

    fn width(&self) -> i32 {
        if self.kind == Kind::DarkOak { 2 } else { 1 }
    }

    fn radius(&self) -> i32 {
        match self.kind {
            Kind::DarkOak => 6,
            Kind::FancyOak => 5,
            _ => 4,
        }
    }

    /// One past the highest block.
    fn top(&self) -> i32 {
        self.floor
            + if self.fallen() {
                3
            } else {
                self.height + if self.fungus() { 1 } else { 3 }
            }
    }

    fn wood(&self) -> (&'static [&'static str; 3], &'static [&'static str; 6]) {
        if self.kind == Kind::DarkOak {
            (&DARK_OAK_LOG, &DARK_OAK_LEAVES)
        } else if self.birch() {
            (&BIRCH_LOG, &BIRCH_LEAVES)
        } else {
            (&OAK_LOG, &OAK_LEAVES)
        }
    }

    /// Manhattan distance from the trunk's columns.
    fn radial(&self, x: i32, z: i32) -> i32 {
        let (dx, dz, w) = (x - self.x, z - self.z, self.width());
        0.max((-dx).max(dx - w + 1)) + 0.max((-dz).max(dz - w + 1))
    }

    /// Java `fungusMaterial`.
    fn fungus_at(&self, x: i32, y: i32, z: i32) -> Option<Fungus> {
        if !self.fungus() {
            return None;
        }
        let (dx, dz) = ((x - self.x).abs(), (z - self.z).abs());
        let r = dx.max(dz);
        let top = self.floor + self.height;
        if x == self.x && z == self.z && y > self.floor && y < top {
            return Some(Fungus::Stem);
        }
        if self.kind == Kind::HugeBrown {
            return (y == top && r <= 4 && !(dx == 4 && dz == 4)).then_some(Fungus::Brown);
        }
        let offset = y - top;
        let radius = match offset {
            0 => 2,
            -1 => 3,
            -2 | -3 => 4,
            _ => -1,
        };
        let inner = match offset {
            0 => 0,
            -1 => 2,
            -2 => 3,
            _ => 4,
        };
        (radius >= 0 && r <= radius && r >= inner && !(dx == radius && dz == radius)).then_some(Fungus::Red)
    }

    /// Java `faces`: north, east, south, west and up bits of a cap block.
    fn faces(&self, x: i32, y: i32, z: i32, m: Fungus) -> usize {
        let (dx, dz) = (x - self.x, z - self.z);
        let other = |x: i32, y: i32, z: i32| self.fungus_at(x, y, z) != Some(m);
        let mut mask = 0;
        if dz <= 0 && other(x, y, z - 1) {
            mask |= 1;
        }
        if dx >= 0 && other(x + 1, y, z) {
            mask |= 2;
        }
        if dz >= 0 && other(x, y, z + 1) {
            mask |= 4;
        }
        if dx <= 0 && other(x - 1, y, z) {
            mask |= 8;
        }
        if other(x, y + 1, z) {
            mask |= 16;
        }
        mask
    }

    /// Java `bands(t, x, z, ground)` without the mushroom faces: those are
    /// written by [`DarkForest::details`] from [`Self::fungus_at`].
    fn parts(&self, x: i32, z: i32, ground: i32, out: &mut Vec<(i32, i32, Part)>) {
        let (dx, dz) = (x - self.x, z - self.z);
        let r = self.radial(x, z);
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
                } else if !self.birch() && dx == -1 && dz == 0 && y == self.floor + 1 {
                    part = Some(Part::Vine);
                }
            } else {
                if r == 0 && y < top {
                    part = Some(Part::Log(Axis::Y));
                }
                if part.is_none() {
                    part = self.limbs.iter().flatten().find(|l| (l.x, l.y, l.z) == (x, y, z)).map(|l| Part::Log(l.axis));
                }
                let offset = y - top;
                let canopy = match self.kind {
                    Kind::DarkOak => 6,
                    Kind::FancyOak => 5,
                    _ if self.birch() => 3,
                    _ => 4,
                };
                let radius = match offset {
                    -6 => 1,
                    -5 => 3,
                    -4..=-1 => canopy,
                    0 => canopy - 1,
                    1 => 2,
                    2 => 1,
                    _ => -1,
                };
                if part.is_none() && r <= radius {
                    let mut d = r + (y - top + 1).max(0);
                    for l in self.limbs.iter().flatten() {
                        d = d.min((x - l.x).abs() + (y - l.y).abs() + (z - l.z).abs());
                    }
                    if d <= 6 {
                        part = Some(Part::Leaves(d.max(1)));
                    }
                }
                if part.is_none()
                    && y == ground + 1
                    && r > 0
                    && r <= 4
                    && bound(mix(spot(self.hash, x, z)), 5) < 3
                {
                    part = Some(Part::Litter(bound(self.hash ^ sx(x) ^ sx(z), 4) as usize));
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
            let (r, w) = (self.radius(), self.width());
            Footprint::new(x - r, z - r, x + w - 1 + r, z + w - 1 + r)
        }
    }
}

pub struct DarkForest {
    world: World,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl DarkForest {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4744_4152_4B46, GRID, Spacing::new(6, 9, 14)); // "R2GDARKF"
        Self { world: world.clone(), trees: Trees::new(grid, REACH, 4096), local: Local::new() }
    }

    fn owns(&self, biome: u16) -> bool {
        base_of(biome) == DARK_FOREST
    }

    fn ground(&self, p: &Probe) -> bool {
        self.owns(p.biome) && tree_soil(p.biome) && dry(p)
    }

    /// Java `viable`: density, biome and soil (the huge mushrooms' substrates,
    /// vanilla's `huge_*_mushroom_can_place_on`, cover every soil here).
    fn viable(&self, s: &Site) -> bool {
        if bound(s.hash, 100) >= 92 {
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
        let t = Tree::new(s.x, s.z, root.floor, s.hash, false);
        let cols: Vec<(i32, i32)> = if t.fallen() {
            corners(t.footprint()).to_vec()
        } else {
            let w = t.width() - 1;
            vec![(s.x + w, s.z), (s.x, s.z + w), (s.x + w, s.z + w)]
        };
        let relief = survey(&self.world, &root, cols, |p| self.ground(p))?;
        let limit = if t.fallen() {
            1
        } else if t.fungus() {
            3
        } else {
            4
        };
        if relief.span() > limit || !fits(relief.high, t.height) {
            return None;
        }
        Some(Tree::new(s.x, s.z, if t.fallen() { relief.high } else { root.floor }, s.hash, true))
    }
}

impl Family for DarkForest {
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
            if !t.footprint().contains(x, z) {
                continue;
            }
            if t.fungus() {
                let mut cells = super::broadleaf::Cells::new(out);
                for y in floor + 1..t.top() {
                    let block = match t.fungus_at(x, y, z) {
                        Some(Fungus::Stem) => STEM,
                        Some(m @ Fungus::Red) => RED_CAP[t.faces(x, y, z, m)],
                        Some(m @ Fungus::Brown) => BROWN_CAP[t.faces(x, y, z, m)],
                        None => continue,
                    };
                    cells.put(y, block, Place::Soft);
                }
                continue;
            }
            parts.clear();
            t.parts(x, z, floor, &mut parts);
            let (log, leaves) = t.wood();
            emit(&mut parts, out, |p| standard(p, log, leaves));
        }
    }
}
