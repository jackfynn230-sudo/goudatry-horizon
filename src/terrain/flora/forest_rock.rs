//! Forest rocks: vanilla's three-lobe mossy-cobblestone boulders in the
//! old-growth taigas, planned per chunk from the seed (Java
//! `EpicForestRockField` / `EpicForestRockNative`, revision `shared_forest_rock_1`).
//!
//! - **Rocks:** two tries per chunk, each 3-14 blocks into it. A rock is three
//!   lobes of 1-3 blocks across (vanilla's ellipsoids of radius
//!   `(xr + yr + zr) / 3 + 0.5`), each lobe drifting 0-1 block west or north and
//!   0-1 down from the last, starting one over the ground: all of it stays
//!   inside its chunk.
//! - **Ground:** the root and every voxel column in an old-growth taiga, dry,
//!   on soil or rock (vanilla `forest_rock_can_place_on`: not banks or scree),
//!   within 2 blocks of the root's height. A second rock that would stand on
//!   the first's blocks is dropped.
//! - **Placement:** voxels over the ground replace air, plants and leaves;
//!   voxels in the ground replace soil only.
//!
//! [`rocks`] is shared with the habitat scenes (`super::habitat_scenes`), which
//! reuse the lobe grammar on their own ground.
//!
//! Left out: Java dropped a rock that crossed an old-growth tree's planned
//! blocks (`EpicOldGrowthField`). Here the trees' and rocks' non-destructive
//! placements keep each other whole wherever the first one written stands, so
//! register this family after the old-growth trees. Java's draws came from
//! `java.util.Random`; these come from a seeded SplitMix stream (same odds).


use std::collections::HashMap;
use std::sync::Arc;

use super::super::biomes::{base_of, family, ground_of, is_region, Family as Biome, Ground};
use super::super::geography::{MAX_Y, MIN_Y};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{bound, cell_hash, dry, join, near};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Place, Run};

const STONE: &str = "minecraft:mossy_cobblestone";

const ALL: [&str; 1] = join(&[&[STONE]]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "forest_rock", blocks: BLOCKS, new: |w| Box::new(ForestRock::new(w)) };

/// One boulder: its root column, the root's ground and its voxels.
#[derive(Clone, Debug)]
pub(super) struct Rock {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub voxels: Vec<(i32, i32, i32)>,
}

/// A seeded SplitMix stream (Java's per-attempt `Random`).
struct Draws(u64);

impl Draws {
    fn int(&mut self, n: u64) -> i32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        bound(mix(self.0), n)
    }
}

/// The rocks of chunk (cx, cz) (Java `EpicForestRockField.create`): two tries,
/// each kept when its root and every voxel column pass `ok` and stand within 2
/// blocks of the root's ground.
pub(super) fn rocks(world: &World, cx: i32, cz: i32, ok: impl Fn(&Probe) -> bool) -> Vec<Rock> {
    let (bx, bz) = (cx.wrapping_mul(16), cz.wrapping_mul(16));
    let mut out: Vec<Rock> = Vec::new();
    let mut columns: HashMap<(i32, i32), Option<i32>> = HashMap::new();
    let mut column = |x: i32, z: i32| {
        *columns.entry((x, z)).or_insert_with(|| {
            let p = probe(world, x, z);
            ok(&p).then_some(p.floor)
        })
    };
    for attempt in 0..2u64 {
        let mut draw = Draws(cell_hash(world.seed, 0x5052_4556_4945_5752, cx, cz) ^ attempt); // "PREVIEWR"
        let x = bx + 3 + draw.int(12);
        let z = bz + 3 + draw.int(12);
        let Some(floor) = column(x, z) else { continue };
        let (mut px, mut py, mut pz) = (x, floor + 1, z);
        let mut voxels: Vec<(i32, i32, i32)> = Vec::new();
        for _ in 0..3 {
            let (xr, yr, zr) = (draw.int(2), draw.int(2), draw.int(2));
            let radius = (xr + yr + zr) as f32 * 0.333 + 0.5;
            for dx in -xr..=xr {
                for dy in -yr..=yr {
                    for dz in -zr..=zr {
                        let v = (px + dx, py + dy, pz + dz);
                        if ((dx * dx + dy * dy + dz * dz) as f32) <= radius * radius && !voxels.contains(&v) {
                            voxels.push(v);
                        }
                    }
                }
            }
            px += -1 + draw.int(2);
            py -= draw.int(2);
            pz += -1 + draw.int(2);
        }
        let clear = voxels.iter().all(|&(vx, vy, vz)| {
            column(vx, vz).is_some_and(|f| (f - floor).abs() <= 2) && vy > MIN_Y + 3 && vy < MAX_Y
        });
        // A second rock standing on the first one's blocks is dropped.
        let supported = out.iter().all(|r| !r.voxels.contains(&(x, floor, z)));
        if clear && supported {
            out.push(Rock { x, z, floor, voxels });
        }
    }
    out
}

pub struct ForestRock {
    world: World,
    pine: u16,
    spruce: u16,
    chunks: Memo<(i32, i32), Arc<Vec<Rock>>>,
}

impl ForestRock {
    pub fn new(world: &World) -> Self {
        Self {
            world: world.clone(),
            pine: family(Biome::OldGrowthPineTaiga),
            spruce: family(Biome::OldGrowthSpruceTaiga),
            chunks: Memo::new(1024),
        }
    }

    fn owns(&self, biome: u16) -> bool {
        let b = base_of(biome);
        b == self.pine || b == self.spruce
    }

    fn rocks(&self, cx: i32, cz: i32) -> Arc<Vec<Rock>> {
        self.chunks.get_or_compute((cx, cz), || {
            Arc::new(rocks(&self.world, cx, cz, |p| {
                self.owns(p.biome) && dry(p) && !matches!(ground_of(p.biome), Some(Ground::Banks | Ground::Scree))
            }))
        })
    }
}

impl Family for ForestRock {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        near(chunk, 0, |b| self.owns(b)) && !self.rocks(chunk.min_x >> 4, chunk.min_z >> 4).is_empty()
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let rocks = self.rocks(column.chunk.min_x >> 4, column.chunk.min_z >> 4);
        for r in rocks.iter() {
            let mut ys: Vec<i32> = r.voxels.iter().filter(|v| (v.0, v.2) == (x, z)).map(|v| v.1).collect();
            ys.sort_unstable();
            for y in ys {
                out.push(Run::new(y, y, STONE, if y > floor { Place::Soft } else { Place::Soil }));
            }
        }
    }
}
