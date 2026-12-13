//! A complete example family to copy: oak shrubs with tall grass around them, in
//! plains. It compiles against the real API but is **not** in `FAMILIES`, so it
//! places nothing. To try it, add `example::ENTRY,` to `FAMILIES`.
//!
//! It shows the usual tree-family shape: a [`Grid`] of sites with inhibition, a
//! footprint admitted whole-or-absent from the land under it, a [`Trees`] memo,
//! `touches` from planned trees plus biomes, and runs with placement rules
//! (`Soft` wood and leaves, a whole two-block plant).

use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::noise::mix;
use super::super::World;

const LOG: &str = "minecraft:oak_log[axis=y]";
const LEAVES: &str = "minecraft:oak_leaves[distance=1,persistent=false]";
const GRASS_LOWER: &str = "minecraft:tall_grass[half=lower]";
const GRASS_UPPER: &str = "minecraft:tall_grass[half=upper]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[LOG, LEAVES, GRASS_LOWER, GRASS_UPPER];

pub const ENTRY: Entry = Entry { name: "example_shrubs", blocks: BLOCKS, new: |w| Box::new(Shrubs::new(w)) };

/// `goudatry:plains`.
const PLAINS: u16 = 6;

/// One planned shrub: a log at (x, z) on the ground at `floor`, leaves around it.
#[derive(Clone, Copy, Debug)]
struct Shrub {
    x: i32,
    z: i32,
    floor: i32,
}

impl Footprinted for Shrub {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, 1)
    }
}

pub struct Shrubs {
    world: World,
    trees: Trees<Shrub>,
}

impl Shrubs {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5348_5255_4245_5853, 7, Spacing::new(4, 5, 7)); // "SHRUBEXS"
        Self { world: world.clone(), trees: Trees::new(grid, 1, 4096) }
    }

    /// The cheap one-level test `accept` asks of neighbours: density draw and biome.
    fn viable(&self, s: &Site) -> bool {
        mix(s.hash) % 100 < 35 && super::biome(&self.world, s.x, s.z) == PLAINS
    }

    /// The pure plan for one site: viable, not crowded, and the whole footprint
    /// on dry plains no more than one block uneven.
    fn plan(&self, s: &Site) -> Option<Shrub> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let relief = admit(&self.world, Footprint::around(s.x, s.z, 1), 0, |p| p.biome == PLAINS && !p.wet)?;
        (relief.span() <= 1).then_some(Shrub { x: s.x, z: s.z, floor: super::probe(&self.world, s.x, s.z).floor })
    }
}

impl Family for Shrubs {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| b == PLAINS) || self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let mut shaded = false;
        self.trees.covering(x, z, |s| self.plan(s), |t| {
            shaded = true;
            let top = t.floor + 2;
            if (x, z) == (t.x, t.z) {
                out.push(Run::soft(t.floor + 1, top - 1, LOG));
                out.push(Run::soft(top, top + 1, LEAVES));
            } else {
                out.push(Run::soft(top - 1, top, LEAVES));
            }
        });
        // Tall grass in the open, one column in 11, never under a shrub.
        if !shaded && column.biome == PLAINS && !column.wet && mix(self.world.seed ^ mix((x as u64) << 32 ^ z as u32 as u64)) % 11 == 0 {
            out.push(Run::pair(floor + 1, GRASS_LOWER, GRASS_UPPER, Place::Air));
        }
    }
}
