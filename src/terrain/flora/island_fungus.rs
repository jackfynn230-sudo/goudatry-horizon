//! Giant mushrooms of the mushroom fields (Java `EpicIslandFungusField` /
//! `EpicIslandFungusNative`).
//!
//! One candidate per 18-block cell (85 in 100), placed 4 to 7 blocks into the
//! cell, half red and half brown, on the dry mycelium of the mushroom fields. The
//! stem is 7 to 12 tall. Red caps are vanilla's dome: a 3x3 top and three-high
//! walls two out; brown caps are a flat 7x7 slab without its corners. Every
//! mushroom block carries vanilla's face properties: a cap block shows its pore
//! side only toward its own cap (red walls face outward and their top row up;
//! brown caps face up and out at their rims), stems show bark on the four sides
//! and pores up and down. The ground under the cap may rise at most 3 above the
//! root, and no water may stand there. Runs are [`Place::Soft`].


use super::lush::{bound, col, emit, owned_near, soil, Cell, ChunkTrees};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, is_region, Family as Biome};
use super::super::geography::MAX_Y;
use super::super::World;

const STEM: &str = "minecraft:mushroom_stem[down=false,east=true,north=true,south=true,up=false,west=true]";
/// Cap states by face mask: 1 north, 2 east, 4 south, 8 west, 16 up (never down).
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

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    STEM,
    RED_CAP[0], RED_CAP[1], RED_CAP[2], RED_CAP[3], RED_CAP[4], RED_CAP[5], RED_CAP[6], RED_CAP[7], RED_CAP[8],
    RED_CAP[9], RED_CAP[10], RED_CAP[11], RED_CAP[12], RED_CAP[13], RED_CAP[14], RED_CAP[15], RED_CAP[16],
    RED_CAP[17], RED_CAP[18], RED_CAP[19], RED_CAP[20], RED_CAP[21], RED_CAP[22], RED_CAP[23], RED_CAP[24],
    RED_CAP[25], RED_CAP[26], RED_CAP[27], RED_CAP[28], RED_CAP[29], RED_CAP[30], RED_CAP[31],
    BROWN_CAP[0], BROWN_CAP[1], BROWN_CAP[2], BROWN_CAP[3], BROWN_CAP[4], BROWN_CAP[5], BROWN_CAP[6],
    BROWN_CAP[7], BROWN_CAP[8], BROWN_CAP[9], BROWN_CAP[10], BROWN_CAP[11], BROWN_CAP[12], BROWN_CAP[13],
    BROWN_CAP[14], BROWN_CAP[15], BROWN_CAP[16], BROWN_CAP[17], BROWN_CAP[18], BROWN_CAP[19], BROWN_CAP[20],
    BROWN_CAP[21], BROWN_CAP[22], BROWN_CAP[23], BROWN_CAP[24], BROWN_CAP[25], BROWN_CAP[26], BROWN_CAP[27],
    BROWN_CAP[28], BROWN_CAP[29], BROWN_CAP[30], BROWN_CAP[31],
];

pub const ENTRY: Entry = Entry { name: "island_fungus", blocks: BLOCKS, new: |w| Box::new(IslandFungi::new(w)) };

const TAG: u64 = 0x5232_4E46_554E_4749; // "R2NFUNGI"
const GRID: i32 = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mat {
    Stem,
    Red,
    Brown,
}

/// One planned giant mushroom.
#[derive(Clone, Copy, Debug)]
struct Fungus {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    red: bool,
}

impl Fungus {
    fn radius(&self) -> i32 {
        if self.red { 2 } else { 3 }
    }

    fn cap_y(&self) -> i32 {
        self.floor + self.height
    }

    /// Java `material`.
    fn material(&self, x: i32, y: i32, z: i32) -> Option<Mat> {
        let (dx, dz) = ((x - self.x).abs(), (z - self.z).abs());
        let r = dx.max(dz);
        let cap = self.cap_y();
        if dx == 0 && dz == 0 && y > self.floor && y < cap {
            return Some(Mat::Stem);
        }
        if !self.red {
            return (y == cap && r <= 3 && !(dx == 3 && dz == 3)).then_some(Mat::Brown);
        }
        if y == cap {
            return (r <= 1).then_some(Mat::Red);
        }
        (y >= cap - 3 && y < cap && ((dx == 2) ^ (dz == 2)) && r <= 2).then_some(Mat::Red)
    }

    /// Java `faces`: the face mask of a cap block.
    fn faces(&self, x: i32, y: i32, z: i32, m: Mat) -> usize {
        let (dx, dz) = (x - self.x, z - self.z);
        let mut mask = 0;
        if self.red {
            if dz < 0 {
                mask |= 1;
            }
            if dx > 0 {
                mask |= 2;
            }
            if dz > 0 {
                mask |= 4;
            }
            if dx < 0 {
                mask |= 8;
            }
            if y >= self.cap_y() - 1 {
                mask |= 16;
            }
        } else {
            let other = |x: i32, z: i32| self.material(x, y, z) != Some(m);
            if dz <= 0 && other(x, z - 1) {
                mask |= 1;
            }
            if dx >= 0 && other(x + 1, z) {
                mask |= 2;
            }
            if dz >= 0 && other(x, z + 1) {
                mask |= 4;
            }
            if dx <= 0 && other(x - 1, z) {
                mask |= 8;
            }
            mask |= 16;
        }
        mask
    }
}

impl Footprinted for Fungus {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.radius())
    }
}

pub struct IslandFungi {
    world: World,
    biome: u16,
    trees: Trees<Fungus>,
    chunks: ChunkTrees<Fungus>,
}

impl IslandFungi {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, GRID, Spacing::uniform(0));
        Self { world: world.clone(), biome: family(Biome::MushroomFields), trees: Trees::new(grid, 3, 1024), chunks: ChunkTrees::new() }
    }

    fn owned(&self, b: u16) -> bool {
        !is_region(b) && base_of(b) == self.biome
    }

    fn plan(&self, s: &Site) -> Option<Fungus> {
        let h = s.hash;
        if bound(h, 100) >= 85 {
            return None;
        }
        let (x, z) = (s.cx * GRID + 4 + bound(h >> 8, 4), s.cz * GRID + 4 + bound(h >> 20, 4));
        let b = super::biome(&self.world, x, z);
        if !self.owned(b) || !soil(b) {
            return None;
        }
        let root = col(&self.world, x, z);
        if root.wet || root.ocean {
            return None;
        }
        let t = Fungus { x, z, floor: root.floor, height: 7 + bound(h >> 40, 6), red: h & 1 == 0 };
        if t.cap_y() + 1 >= MAX_Y {
            return None;
        }
        // The cap must clear the ground and any water under it.
        let ceiling = t.floor + 3;
        admit(&self.world, t.footprint(), 2, |p| {
            let top = if p.wet { p.sample.water_y.map_or(p.floor, |w| w.ceil() as i32 - 1) } else { p.floor };
            top <= ceiling
        })?;
        Some(t)
    }

    fn bands(t: &Fungus, x: i32, z: i32, out: &mut Vec<Cell>) {
        for y in t.floor + 1..=t.cap_y() {
            let Some(m) = t.material(x, y, z) else { continue };
            let block = match m {
                Mat::Stem => STEM,
                Mat::Red => RED_CAP[t.faces(x, y, z, m)],
                Mat::Brown => BROWN_CAP[t.faces(x, y, z, m)],
            };
            out.push(Cell::new(y, if m == Mat::Stem { 2 } else { 1 }, block, Place::Soft));
        }
    }
}

impl Family for IslandFungi {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        owned_near(chunk, 3, |b| b == self.biome) && self.trees.any_in(chunk.area(), |s| self.plan(s))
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
