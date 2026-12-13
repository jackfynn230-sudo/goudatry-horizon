//! Savanna trees (Java `EpicSavannaField` / `EpicSavannaNative`): forked
//! acacias, ordinary oaks and fallen oaks.
//!
//! One site per 16-block cell (92 in 100, spacing 8/13/19), in savanna, savanna
//! plateau and windswept savanna; outside the windswept savanna only 78 in 100
//! sites grow. Acacias 80 in 100, oaks 14, fallen oaks 6. A site loses to a
//! lower-hashed viable neighbour whose footprint overlaps; the footprint's corners
//! must be owned soil within 8 blocks of relief for an acacia (5 for an oak, 1 for
//! a fallen log).
//!
//! - **Acacia**: a trunk to 5 below its height (10 to 15, raised by the slope it
//!   stands on), then two diagonal limbs in opposite directions, 3 and 2 steps
//!   long, each ending in a flat crown (radius 4, 3, 1).
//! - **Oak**: 9 to 14 tall, one rounded crown eight layers deep.
//! - **Fallen oak**: a 2-high stump and a 4 to 7 long log lying east or south,
//!   a red and a brown mushroom on it and a vine on the stump's west side.
//!
//! Leaf distances are measured to the real logs. Everything is [`Place::Soft`].


use super::lush::{bound, col, emit, leaf, leaves, owned_near, soil, Cell, ChunkTrees};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, is_region, Family as Biome, SAVANNA};
use super::super::geography::MAX_Y;
use super::super::World;

const ACACIA_LOG: [&str; 3] =
    ["minecraft:acacia_log[axis=x]", "minecraft:acacia_log[axis=y]", "minecraft:acacia_log[axis=z]"];
const OAK_LOG: [&str; 3] = ["minecraft:oak_log[axis=x]", "minecraft:oak_log[axis=y]", "minecraft:oak_log[axis=z]"];
const ACACIA_LEAVES: [&str; 6] = leaves!("acacia");
const OAK_LEAVES: [&str; 6] = leaves!("oak");
const RED_MUSHROOM: &str = "minecraft:red_mushroom";
const BROWN_MUSHROOM: &str = "minecraft:brown_mushroom";
const VINE: &str = "minecraft:vine[east=true]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    ACACIA_LOG[0], ACACIA_LOG[1], ACACIA_LOG[2], OAK_LOG[0], OAK_LOG[1], OAK_LOG[2],
    ACACIA_LEAVES[0], ACACIA_LEAVES[1], ACACIA_LEAVES[2], ACACIA_LEAVES[3], ACACIA_LEAVES[4], ACACIA_LEAVES[5],
    OAK_LEAVES[0], OAK_LEAVES[1], OAK_LEAVES[2], OAK_LEAVES[3], OAK_LEAVES[4], OAK_LEAVES[5],
    RED_MUSHROOM, BROWN_MUSHROOM, VINE,
];

pub const ENTRY: Entry = Entry { name: "savanna", blocks: BLOCKS, new: |w| Box::new(Savanna::new(w)) };

const TAG: u64 = 0x5232_4453_4156_414E; // "R2DSAVAN"
const AXIS_X: u8 = 0;
const AXIS_Y: u8 = 1;
const AXIS_Z: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Acacia,
    Oak,
    FallenOak,
}

/// One planned tree: its logs (axis by `AXIS_*`) and crown centres.
#[derive(Clone, Debug)]
struct Tree {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    kind: Kind,
    direction: i32,
    length: i32,
    logs: Vec<(i32, i32, i32, u8)>,
    crowns: Vec<(i32, i32, i32)>,
}

impl Tree {
    fn fallen(&self) -> bool {
        self.kind == Kind::FallenOak
    }

    fn along_x(&self) -> bool {
        self.direction & 1 == 0
    }

    fn top(&self) -> i32 {
        self.floor + if self.fallen() { 3 } else { self.height + if self.kind == Kind::Oak { 3 } else { 1 } }
    }
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        footprint(self.x, self.z, self.kind, self.direction, self.length)
    }
}

fn kind_of(h: u64) -> Kind {
    match bound(h >> 32, 100) {
        0..80 => Kind::Acacia,
        80..94 => Kind::Oak,
        _ => Kind::FallenOak,
    }
}

fn footprint(x: i32, z: i32, kind: Kind, direction: i32, length: i32) -> Footprint {
    let (fallen, along_x) = (kind == Kind::FallenOak, direction & 1 == 0);
    let r = if kind == Kind::Acacia { 7 } else { 4 };
    if fallen {
        let max_x = x + if along_x { length + 1 } else { 1 };
        let max_z = z + if along_x { 1 } else { length + 1 };
        Footprint::new(x - 1, z - 1, max_x, max_z)
    } else {
        Footprint::new(x - r, z - r, x + r, z + r)
    }
}

/// Kind, height, direction and length from the site's hash (Java `descriptor`).
fn shape(h: u64) -> (Kind, i32, i32, i32) {
    let kind = kind_of(h);
    let height = if kind == Kind::Acacia { 10 } else { 9 } + bound(h >> 40, 6);
    (kind, height, bound(h >> 48, 4), 4 + bound(h >> 53, 4))
}

/// The tree's logs and crowns (Java `descriptor` with geometry).
fn build(x: i32, z: i32, floor: i32, h: u64, terrain_high: i32) -> Tree {
    let (kind, mut height, direction, length) = shape(h);
    if kind == Kind::Acacia {
        height += 0.max(terrain_high - floor - (height - 6));
    }
    let mut logs: Vec<(i32, i32, i32, u8)> = Vec::new();
    let mut put = |x: i32, y: i32, z: i32, axis: u8| {
        if !logs.iter().any(|l| (l.0, l.1, l.2) == (x, y, z)) {
            logs.push((x, y, z, axis));
        }
    };
    let mut crowns = Vec::with_capacity(2);
    match kind {
        Kind::FallenOak => {
            for y in floor + 1..floor + 3 {
                put(x, y, z, AXIS_Y);
            }
            for i in 0..length {
                if direction & 1 == 0 {
                    put(x + i + 2, floor + 1, z, AXIS_X);
                } else {
                    put(x, floor + 1, z + i + 2, AXIS_Z);
                }
            }
        }
        Kind::Oak => {
            for y in floor + 1..floor + height {
                put(x, y, z, AXIS_Y);
            }
            crowns.push((x, floor + height, z));
        }
        Kind::Acacia => {
            let (dx, dz) = match direction {
                0 => (1, 0),
                1 => (0, 1),
                2 => (-1, 0),
                _ => (0, -1),
            };
            let split = floor + height - 5;
            for y in floor + 1..=split {
                put(x, y, z, AXIS_Y);
            }
            for side in [1, -1] {
                let steps = if side == 1 { 3 } else { 2 };
                for step in 1..=steps {
                    let (xx, zz) = (x + dx * step * side, z + dz * step * side);
                    put(xx, split + step - 1, zz, if dx == 0 { AXIS_Z } else { AXIS_X });
                    put(xx, split + step, zz, AXIS_Y);
                }
                crowns.push((x + dx * steps * side, split + steps, z + dz * steps * side));
            }
        }
    }
    Tree { x, z, floor, height, kind, direction, length, logs, crowns }
}

pub struct Savanna {
    world: World,
    windswept: u16,
    plateau: u16,
    trees: Trees<Tree>,
    chunks: ChunkTrees<Tree>,
}

impl Savanna {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, 16, Spacing::new(8, 13, 19));
        Self {
            world: world.clone(),
            windswept: family(Biome::WindsweptSavanna),
            plateau: family(Biome::SavannaPlateau),
            trees: Trees::new(grid, 8, 2048),
            chunks: ChunkTrees::new(),
        }
    }

    fn owns(&self, base: u16) -> bool {
        base == SAVANNA || base == self.plateau || base == self.windswept
    }

    /// Owned, soil, and (outside the windswept savanna) in the 78 in 100 that grow.
    fn grows(&self, b: u16, h: u64) -> bool {
        !is_region(b) && self.owns(base_of(b)) && soil(b) && (base_of(b) == self.windswept || bound(h, 100) < 78)
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        let h = s.hash;
        if bound(h, 100) >= 92 || !self.grows(super::biome(&self.world, s.x, s.z), h) {
            return None;
        }
        if !self.trees.grid.accept(s, |_| true) {
            return None;
        }
        let root = col(&self.world, s.x, s.z);
        if root.wet || root.ocean {
            return None;
        }
        let (kind, height, direction, length) = shape(h);
        let fp = footprint(s.x, s.z, kind, direction, length);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let n = self.trees.grid.site(s.cx + dx, s.cz + dz);
                if bound(n.hash, 100) >= 92 || n.hash >= h {
                    continue;
                }
                if !self.grows(super::biome(&self.world, n.x, n.z), n.hash) {
                    continue;
                }
                let (nk, _, nd, nl) = shape(n.hash);
                if footprint(n.x, n.z, nk, nd, nl).overlaps(&fp) {
                    return None;
                }
            }
        }
        let relief = admit(&self.world, fp, 0, |p| {
            !is_region(p.biome) && self.owns(base_of(p.biome)) && soil(p.biome) && !p.wet && !p.sample.ocean()
        })?;
        let (low, high) = (relief.low.min(root.floor), relief.high.max(root.floor));
        let span = match kind {
            Kind::FallenOak => 1,
            Kind::Acacia => 8,
            Kind::Oak => 5,
        };
        if high - low > span || high + height + 4 >= MAX_Y {
            return None;
        }
        let floor = if kind == Kind::FallenOak { high } else { root.floor };
        Some(build(s.x, s.z, floor, h, high))
    }

    /// The tree's cells over column (x, z), whose ground is `ground`.
    fn bands(t: &Tree, x: i32, z: i32, ground: i32, out: &mut Vec<Cell>) {
        let acacia = t.kind == Kind::Acacia;
        let (logs, leaves) = if acacia { (&ACACIA_LOG, &ACACIA_LEAVES) } else { (&OAK_LOG, &OAK_LEAVES) };
        for y in ground + 1..t.top() {
            if let Some(l) = t.logs.iter().find(|l| (l.0, l.1, l.2) == (x, y, z)) {
                out.push(Cell::new(y, 3, logs[l.3 as usize], Place::Soft));
                continue;
            }
            if !t.fallen() {
                let mut placed = false;
                for &(cx, cy, cz) in &t.crowns {
                    let (r, offset) = ((x - cx).abs() + (z - cz).abs(), y - cy);
                    let radius = if acacia {
                        match offset {
                            0 => 4,
                            1 => 3,
                            2 => 1,
                            _ => -1,
                        }
                    } else {
                        match offset {
                            -5 => 1,
                            -4 => 3,
                            -3..=-1 => 4,
                            0 => 3,
                            1 => 1,
                            2 => 0,
                            _ => -1,
                        }
                    };
                    if r > radius {
                        continue;
                    }
                    let d = t.logs.iter().map(|l| (l.0 - x).abs() + (l.1 - y).abs() + (l.2 - z).abs()).min().unwrap_or(7);
                    if d <= 6 {
                        out.push(Cell::new(y, 2, leaf(leaves, d), Place::Soft));
                        placed = true;
                        break;
                    }
                }
                if placed {
                    continue;
                }
            } else {
                let (dx, dz) = (x - t.x, z - t.z);
                let index = if t.along_x() { dx - 2 } else { dz - 2 };
                let on_log = if t.along_x() { dz == 0 } else { dx == 0 };
                if on_log && (0..t.length).contains(&index) && y == t.floor + 2 && (index == 1 || index == t.length - 2) {
                    out.push(Cell::new(y, 1, if index == 1 { RED_MUSHROOM } else { BROWN_MUSHROOM }, Place::Soft));
                } else if dx == -1 && dz == 0 && y == t.floor + 1 {
                    out.push(Cell::new(y, 1, VINE, Place::Soft));
                }
            }
        }
    }
}

impl Family for Savanna {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        owned_near(chunk, 8, |b| self.owns(b)) && self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let trees = self.chunks.get(column.chunk, &self.trees, |s| self.plan(s));
        let mut cells = Vec::new();
        for t in trees.iter() {
            if t.footprint().contains(x, z) {
                Self::bands(t, x, z, floor, &mut cells);
            }
        }
        emit(&mut cells, out);
    }
}
