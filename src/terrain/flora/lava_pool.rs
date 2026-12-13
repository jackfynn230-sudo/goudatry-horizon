//! Surface lava pools: seeded, one-in-ten 256-block cells hold a small round pool
//! of lava in a basalt rim on flat plains or meadow grass (Java
//! `EpicSharedLavaPool`, revision `epic_surface_lava_1`, written by
//! `EpicNativeSceneryDecorator`).
//!
//! - **Sites:** one candidate per 256-block cell, kept one cell in ten, its
//!   centre 64-191 blocks into the cell along each axis (so the pool never
//!   leaves its cell). Radius 3-6.
//! - **Ground:** the centre and eight probes (the four arms at radius + 2 and
//!   the four diagonals at radius) are dry plains or meadow (not their
//!   habitat variants: sunflower plains and cherry groves stay clear) on grass,
//!   dirt or moss (the biome's own soil or the riverside band; never cliffs,
//!   scree or banks), at least 8 over the sea and 24 under the world's top, and
//!   each probe within 1 block of the centre's height.
//! - **Shape:** the lava's surface is one block under the centre's ground.
//!   Columns within radius - 1 of the centre are lava, opened to the sky above
//!   it; columns out to radius + 1 are the rim, their top block turned to
//!   basalt.
//! - **Whole or absent:** every column of the pool (to radius + 1) must be dry
//!   land with its ground within 1 block of the lava's surface + 1 (Java's
//!   per-column test), or there is no pool at all. Java tested each column on
//!   its own, so a pool could lose a few columns; here it is one verdict, pure
//!   in seed and cell.
//! - **Placement:** each lava column clears its soil from the lava's surface up
//!   (a whole `Soil` run of air) and then puts lava into the opened cell (an
//!   `Air` run), so a column whose ground is not all soil keeps it and gets no
//!   lava (Java's all-or-nothing preflight over natural ground). The rim's top
//!   block turns to basalt only where it is soil.
//!
//! Register this family before the ground-cover families, so grass and flowers
//! test the opened cells. Java kept vanilla's `lake_lava_surface`; nothing needs
//! stripping for this family.


use super::super::biomes::{base_of, MEADOW, PLAINS};
use super::super::geography::{MAX_Y, SEA_LEVEL};
use super::super::memo::Memo;
use super::broadleaf::{bound, cell_hash, dry};
use super::cover::Bed;
use super::sites::Probe;
use super::super::World;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Run};

const LAVA: &str = "minecraft:lava";
const AIR: &str = "minecraft:air";
const BASALT: &str = "minecraft:basalt[axis=y]";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[LAVA, AIR, BASALT];

pub const ENTRY: Entry = Entry { name: "lava_pool", blocks: BLOCKS, new: |w| Box::new(LavaPools::new(w)) };

/// Java's salt ("GOUDALAV") and cell.
const SALT: u64 = 0x474F_5544_414C_4156;
const CELL: i32 = 256;

/// One planned pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pool {
    x: i32,
    z: i32,
    /// The lava's surface: one under the centre's ground.
    lava_y: i32,
    radius: i32,
}

impl Pool {
    fn distance2(&self, x: i32, z: i32) -> i64 {
        let (dx, dz) = ((x - self.x) as i64, (z - self.z) as i64);
        dx * dx + dz * dz
    }

    /// The rim's outer radius.
    fn outer(&self) -> i32 {
        self.radius + 1
    }

    /// Whether a column's ground suits the pool (Java `sample`'s column test).
    fn holds(&self, p: &Probe) -> bool {
        dry(p) && (p.floor - (self.lava_y + 1)).abs() <= 1
    }
}

pub struct LavaPools {
    world: World,
    pools: Memo<(i32, i32), Option<Pool>>,
}

impl LavaPools {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), pools: Memo::new(256) }
    }

    /// The cell's hash and its candidate centre, when it is one cell in ten.
    fn anchor(&self, cx: i32, cz: i32) -> Option<(u64, i32, i32)> {
        let h = cell_hash(self.world.seed, SALT, cx, cz);
        if bound(h, 10) != 0 {
            return None;
        }
        let x = cx as i64 * CELL as i64 + 64 + bound(h >> 9, 128) as i64;
        let z = cz as i64 * CELL as i64 + 64 + bound(h >> 24, 128) as i64;
        let ok = |v: i64| v > i32::MIN as i64 + 16 && v < i32::MAX as i64 - 16;
        (ok(x) && ok(z)).then_some((h, x as i32, z as i32))
    }

    /// Java `land`: dry plains or meadow on its own grass, dirt or moss, 8 over
    /// the sea and 24 under the top.
    fn land(p: &Probe) -> bool {
        let base = base_of(p.biome);
        (base == PLAINS || base == MEADOW)
            && Bed::of(p.biome).green()
            && dry(p)
            && p.floor >= SEA_LEVEL + 8
            && p.floor <= MAX_Y - 24
    }

    /// The pool of cell (cx, cz), if any: pure in seed and cell.
    fn plan(&self, cx: i32, cz: i32) -> Option<Pool> {
        let (h, x, z) = self.anchor(cx, cz)?;
        let centre = probe(&self.world, x, z);
        if !Self::land(&centre) {
            return None;
        }
        let r = 3 + bound(h >> 41, 4);
        let y = centre.floor;
        let arms = [(r + 2, 0), (-r - 2, 0), (0, r + 2), (0, -r - 2), (r, r), (-r, r), (r, -r), (-r, -r)];
        for (dx, dz) in arms {
            let edge = probe(&self.world, x + dx, z + dz);
            if !Self::land(&edge) || (edge.floor - y).abs() > 1 {
                return None;
            }
        }
        let pool = Pool { x, z, lava_y: y - 1, radius: r };
        // Whole or absent: every column of the pool and its rim holds.
        let outer = pool.outer();
        let reach = (outer as i64) * (outer as i64);
        for pz in z - outer..=z + outer {
            for px in x - outer..=x + outer {
                if pool.distance2(px, pz) <= reach && !pool.holds(&probe(&self.world, px, pz)) {
                    return None;
                }
            }
        }
        Some(pool)
    }

    /// The pool of the cell holding (x, z), memoised.
    fn pool(&self, cx: i32, cz: i32) -> Option<Pool> {
        self.anchor(cx, cz)?;
        self.pools.get_or_compute((cx, cz), || self.plan(cx, cz))
    }
}

impl Family for LavaPools {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        // A pool never leaves its cell, and a chunk lies in one cell.
        let (cx, cz) = (chunk.min_x.div_euclid(CELL), chunk.min_z.div_euclid(CELL));
        let Some((_, x, z)) = self.anchor(cx, cz) else { return false };
        // The largest rim (radius 7) must reach the chunk before any sampling.
        if !chunk.area().overlaps(&Footprint::around(x, z, 7)) {
            return false;
        }
        self.pool(cx, cz).is_some_and(|p| chunk.area().overlaps(&Footprint::around(p.x, p.z, p.outer())))
    }

    fn details(&self, x: i32, z: i32, floor: i32, _column: &ColumnInfo, out: &mut Vec<Run>) {
        let Some(pool) = self.pool(x.div_euclid(CELL), z.div_euclid(CELL)) else { return };
        let d = pool.distance2(x, z);
        let (inner, outer) = ((pool.radius - 1) as i64, pool.outer() as i64);
        if d > outer * outer {
            return;
        }
        if d <= inner * inner {
            let y = pool.lava_y;
            // Clear the soil from the lava's surface up, all or nothing; the lava
            // then goes only into the opened cell.
            out.push(Run::soil(y, floor, AIR).whole());
            out.push(Run::air(y, y, LAVA));
        } else {
            out.push(Run::soil(floor, floor, BASALT));
        }
    }
}
