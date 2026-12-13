//! Sparse ruined towers: the broken stone-brick rings Java's scenery layer
//! wrote on open plains and meadows (Java `EpicFeaturePlacement.sample`'s
//! landmark branch, written by `EpicNativeSceneryDecorator`).
//!
//! - **Sites:** one candidate per 256-block cell, kept one cell in 22, its
//!   centre 48-207 blocks into the cell along each axis.
//! - **Shape:** the rim of a 9 by 9 square, two blocks thick around an open 5
//!   by 5 centre (56 columns). Its wall stands 9-17 blocks over each column's
//!   own ground, less 0-4 blocks chipped off per column, so the top is ragged
//!   and the ring follows the land.
//! - **Ground:** every rim column is dry plains or meadow (not their habitat
//!   variants) on the biome's own grass, dirt or moss or its riverside band,
//!   never cliffs, scree, banks or sand, and the wall's top stays 5 under the
//!   world's top. Java tested each column on its own (a tower at a biome edge
//!   lost columns); here every rim column must pass or there is no tower, one
//!   verdict pure in seed and cell, so a tower is never cut at a chunk line.
//! - **Placement:** bricks go into air only, as Java's yielded to every block
//!   but air and grass; register this family before the ground-cover families.
//!
//! Left out: the aggregate trees of the same Java layer (11-block-grid crowns),
//! which were the far-LOD canopy written as blocks; the tree families own the
//! forests now.


use super::super::biomes::{base_of, MEADOW, PLAINS};
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{bound, dry, lmul};
use super::cover::Bed;
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Run};

const BRICKS: &str = "minecraft:stone_bricks";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[BRICKS];

pub const ENTRY: Entry = Entry { name: "ruins", blocks: BLOCKS, new: |w| Box::new(Ruins::new(w)) };

/// Java's seed salt ("LOD3STRU") and per-column chip salt.
const SALT: u64 = 0x4C4F_4433_5354_5255;
const CHIP: u64 = 12347;
const CELL: i32 = 256;
/// Half the ring's width, and the open centre's half width + 1.
const HALF: i32 = 4;
const INNER: i32 = 3;

/// Java `EpicFeaturePlacement.hash`: `mix(seed ^ mix(x * K1) ^ mix(z * K2))`.
#[inline]
fn hash(seed: u64, x: i32, z: i32) -> u64 {
    mix(seed ^ mix(lmul(x, 0x9E37_79B9_7F4A_7C15)) ^ mix(lmul(z, 0xD6E8_FEB8_6659_FD93)))
}

/// Whether (dx, dz) from the centre is a rim column.
fn rim(dx: i32, dz: i32) -> bool {
    let (dx, dz) = (dx.abs(), dz.abs());
    dx <= HALF && dz <= HALF && (dx >= INNER || dz >= INNER)
}

/// One planned tower.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tower {
    x: i32,
    z: i32,
    /// Full wall height over the ground, before chipping.
    wall: i32,
}

pub struct Ruins {
    world: World,
    towers: Memo<(i32, i32), Option<Tower>>,
}

impl Ruins {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), towers: Memo::new(256) }
    }

    /// The cell's hash and its candidate centre, when it is one cell in 22.
    fn anchor(&self, cx: i32, cz: i32) -> Option<(u64, i32, i32)> {
        let h = hash(self.world.seed ^ SALT, cx, cz);
        if bound(h, 22) != 0 {
            return None;
        }
        let x = cx.wrapping_mul(CELL).wrapping_add(48 + bound(h >> 7, 160));
        let z = cz.wrapping_mul(CELL).wrapping_add(48 + bound(h >> 23, 160));
        Some((h, x, z))
    }

    /// The wall's top (exclusive) over a column whose ground is `floor`.
    fn top(&self, tower: &Tower, x: i32, z: i32, floor: i32) -> i32 {
        let chipped = bound(hash(self.world.seed ^ CHIP, x, z), 5);
        floor + 1 + tower.wall - chipped
    }

    /// Java's ruin test for one column (its `density` and biome checks).
    fn ground(p: &Probe) -> bool {
        let base = base_of(p.biome);
        (base == PLAINS || base == MEADOW) && Bed::of(p.biome).green() && dry(p)
    }

    /// The tower of cell (cx, cz), if any: pure in seed and cell.
    fn plan(&self, cx: i32, cz: i32) -> Option<Tower> {
        let (h, x, z) = self.anchor(cx, cz)?;
        let tower = Tower { x, z, wall: 9 + bound(h >> 37, 9) };
        for dz in -HALF..=HALF {
            for dx in -HALF..=HALF {
                if !rim(dx, dz) {
                    continue;
                }
                let p = probe(&self.world, x + dx, z + dz);
                if !Self::ground(&p) || self.top(&tower, p.x, p.z, p.floor) >= MAX_Y - 5 {
                    return None;
                }
            }
        }
        Some(tower)
    }

    fn tower(&self, cx: i32, cz: i32) -> Option<Tower> {
        self.anchor(cx, cz)?;
        self.towers.get_or_compute((cx, cz), || self.plan(cx, cz))
    }
}

impl Family for Ruins {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        // A tower never leaves its cell, and a chunk lies in one cell.
        let (cx, cz) = (chunk.min_x.div_euclid(CELL), chunk.min_z.div_euclid(CELL));
        let Some((_, x, z)) = self.anchor(cx, cz) else { return false };
        chunk.area().overlaps(&Footprint::around(x, z, HALF)) && self.tower(cx, cz).is_some()
    }

    fn details(&self, x: i32, z: i32, floor: i32, _column: &ColumnInfo, out: &mut Vec<Run>) {
        let Some(t) = self.tower(x.div_euclid(CELL), z.div_euclid(CELL)) else { return };
        if !rim(x - t.x, z - t.z) {
            return;
        }
        let top = self.top(&t, x, z, floor);
        if top > floor + 1 {
            out.push(Run::air(floor + 1, top - 1, BRICKS));
        }
    }
}
