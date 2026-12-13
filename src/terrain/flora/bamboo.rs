//! Bamboo stands (Java `EpicBambooField` / `EpicBambooNative`).
//!
//! One candidate stalk per 3-block cell, jittered by up to one block: 85 in 100
//! cells in bamboo jungle (vanilla's dense `bamboo`), 1 in 100 in jungle (its
//! `bamboo_light`). A stalk stands on dry firm ground (not cliff rock or scree),
//! 6 to 17 blocks tall, with vanilla's natural states: `age=1`, bare below,
//! `leaves=small` three from the top, `leaves=large` above, and the top block at
//! `stage=1`. A stalk never grows through the jungle: it is dropped when any of the
//! jungle family's cells (trees, vines or ground cover, `jungle::model`) fills its
//! column between the ground and its top. One dense stalk in five lays a podzol
//! disk (radius 1 to 4) on the soil around it, but not under the jungle's cells.
//!
//! Stalks are [`Place::Air`] (Java placed them only into air); podzol is
//! [`Place::Soil`].


use std::sync::Arc;

use super::jungle::{model, JungleModel};
use super::lush::{bound, col, firm, owned_near, soil, ChunkTrees};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, is_region, BAMBOO_JUNGLE, JUNGLE};
use super::super::geography::MAX_Y;
use super::super::World;

const STALK: &str = "minecraft:bamboo[age=1,leaves=none,stage=0]";
const SMALL: &str = "minecraft:bamboo[age=1,leaves=small,stage=0]";
const LARGE: &str = "minecraft:bamboo[age=1,leaves=large,stage=0]";
const TIP: &str = "minecraft:bamboo[age=1,leaves=large,stage=1]";
const PODZOL: &str = "minecraft:podzol";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[STALK, SMALL, LARGE, TIP, PODZOL];

pub const ENTRY: Entry = Entry { name: "bamboo", blocks: BLOCKS, new: |w| Box::new(Bamboo::new(w)) };

const TAG: u64 = 0x5232_4F42_414D_424F; // "R2OBAMBO"
const GRID: i32 = 3;
/// The widest podzol disk.
const REACH: i32 = 4;

/// One planned stalk at (x, z), standing on `floor`.
#[derive(Clone, Copy, Debug)]
struct Stalk {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    /// Podzol disk radius (0: none).
    patch: i32,
}

impl Stalk {
    /// One above the stalk's top block.
    fn top(&self) -> i32 {
        self.floor + self.height + 1
    }
}

impl Footprinted for Stalk {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.patch)
    }
}

pub struct Bamboo {
    world: World,
    jungle: Arc<JungleModel>,
    stalks: Trees<Stalk>,
    chunks: ChunkTrees<Stalk>,
}

impl Bamboo {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, GRID, Spacing::uniform(0));
        Self { world: world.clone(), jungle: model(world), stalks: Trees::new(grid, REACH, 8192), chunks: ChunkTrees::new() }
    }

    /// Whether the jungle has any cell over column (x, z) between `from` and `to`.
    fn jungle_in(&self, x: i32, z: i32, floor: i32, biome: u16, wet: bool, from: i32, to: i32) -> bool {
        let mut cells = Vec::new();
        self.jungle.cells(x, z, floor, biome, wet, None, &mut cells);
        cells.iter().any(|c| (from..=to).contains(&c.y))
    }

    /// The pure plan of one cell (Java `create`).
    fn plan(&self, s: &Site) -> Option<Stalk> {
        let h = s.hash;
        let (x, z) = (s.cx * GRID + bound(h >> 8, 2), s.cz * GRID + bound(h >> 20, 2));
        let b = super::biome(&self.world, x, z);
        if is_region(b) {
            return None;
        }
        let dense = match base_of(b) {
            BAMBOO_JUNGLE => true,
            JUNGLE => false,
            _ => return None,
        };
        if bound(h, 100) >= if dense { 85 } else { 1 } || !firm(b) {
            return None;
        }
        let c = col(&self.world, x, z);
        if c.wet || c.ocean {
            return None;
        }
        let height = 6 + bound(h >> 40, 12);
        if c.floor + height + 1 >= MAX_Y || self.jungle_in(x, z, c.floor, c.biome, c.wet, c.floor + 1, c.floor + height) {
            return None;
        }
        let patch = if dense && bound(h >> 32, 5) == 0 { 1 + bound(h >> 48, 4) } else { 0 };
        Some(Stalk { x, z, floor: c.floor, height, patch })
    }
}

impl Family for Bamboo {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        owned_near(chunk, REACH, |b| b == BAMBOO_JUNGLE || b == JUNGLE)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let stalks = self.chunks.get(column.chunk, &self.stalks, |s| self.plan(s));
        let mut podzol = false;
        for s in stalks.iter() {
            if (s.x, s.z) == (x, z) {
                let top = s.top();
                out.push(Run::air(s.floor + 1, top - 4, STALK));
                out.push(Run::air(top - 3, top - 3, SMALL));
                out.push(Run::air(top - 2, top - 2, LARGE));
                out.push(Run::air(top - 1, top - 1, TIP));
            }
            let (dx, dz) = ((x - s.x) as i64, (z - s.z) as i64);
            if s.patch > 0 && dx * dx + dz * dz <= (s.patch * s.patch) as i64 {
                podzol = true;
            }
        }
        // Podzol on exposed soil only: never under the jungle's own cells.
        if podzol && !column.wet && soil(column.biome) && !self.jungle_in(x, z, floor, column.biome, column.wet, i32::MIN, i32::MAX) {
            out.insert(0, Run::soil(floor, floor, PODZOL));
        }
    }
}
