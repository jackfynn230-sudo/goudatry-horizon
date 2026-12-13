//! Taiga conifers: the Java `EpicConiferField` / `EpicConiferNative` pair.
//!
//! Spruces and pines in taiga and snowy taiga (the biomes whose vanilla copies
//! carry `trees_taiga`, which this family replaces), plus the odd fallen spruce
//! with a red and a brown mushroom on it. One jittered site per 9-block cell
//! (82 in 100 tried), spaced 4, 7 or 10 blocks by priority inhibition.
//!
//! - **Standing:** a spruce trunk 11 to 19 tall, a cone crown 7 to 10 deep of
//!   alternating tiers (Java's diamond rings, radius at most 4) and a two-leaf
//!   leader. The trunk column alone is admitted, as in Java: dry soil of an
//!   owned biome.
//! - **Fallen** (1 in 13): a spruce log 6 to 9 long along x or z, lying on the
//!   higher of its two ends (they may differ by one block).
//!
//! Ground: Java required grass, dirt, coarse dirt, podzol or snow block under
//! the trunk. Here that is the biome's own soil or its riverside band (moss,
//! podzol and coarse dirt among the grass); cliffs, scree and banks grow none.
//! Footprints must stay clear of region biomes (regions decorate themselves).
//! Leaves are persistent (Java placed decaying leaves with exact distances).
//!
//! Left out: the LOD projection (`project`), the village guard
//! (`EpicVillageField.permitsConifer`) and the registry audit
//! (`EpicConiferSources`); the vanilla strip is `conifer` in
//! `tools/gen_terrain_data.py`.
//!
//! Also the shared helpers of the cold and old-growth conifer families
//! (`old_growth`, `cold_tree`, `taiga_fungi`): [`bound`], [`soil`],
//! [`clear_of_regions`] and [`cell_hash`].


use super::super::biomes::{base_of, family_of, ground_of, is_region, Family as Habitat, Ground, TAIGA};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};

const LOG_Y: &str = "minecraft:spruce_log[axis=y]";
const LOG_X: &str = "minecraft:spruce_log[axis=x]";
const LOG_Z: &str = "minecraft:spruce_log[axis=z]";
pub(super) const LEAVES: &str = "minecraft:spruce_leaves[persistent=true]";
const RED: &str = "minecraft:red_mushroom";
const BROWN: &str = "minecraft:brown_mushroom";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[LOG_Y, LOG_X, LOG_Z, LEAVES, RED, BROWN];

pub const ENTRY: Entry = Entry { name: "conifer", blocks: BLOCKS, new: |w| Box::new(Conifers::new(w)) };

/// Grid tag, "CONIFERS".
const TAG: u64 = 0x434F_4E49_4645_5253;
/// Java `GRID`.
const CELL: i32 = 9;
/// The farthest a footprint reaches from its site (a fallen log 9 long).
const REACH: i32 = 9;

/// `Long.remainderUnsigned(h, n)`.
#[inline]
pub(super) fn bound(h: u64, n: u32) -> i32 {
    (h % n.max(1) as u64) as i32
}

/// Whether a biome index is on its own soil: the base biome or its riverside
/// band (grass with moss, podzol or coarse dirt), not cliffs, scree or banks.
#[inline]
pub(super) fn soil(b: u16) -> bool {
    matches!(ground_of(b), None | Some(Ground::Riverside))
}

/// Whether no quart under `fp` has a region biome: a lattice every 4 blocks
/// (one per quart) including both edges, on the memoised quart biomes.
pub(super) fn clear_of_regions(world: &World, fp: Footprint) -> bool {
    let axis = |lo: i32, hi: i32| {
        let mut v = Vec::with_capacity(8);
        let mut p = lo;
        while p < hi {
            v.push(p);
            p += 4;
        }
        v.push(hi);
        v
    };
    let xs = axis(fp.min_x, fp.max_x);
    axis(fp.min_z, fp.max_z).into_iter().all(|z| xs.iter().all(|&x| !is_region(super::biome(world, x, z))))
}

/// The hash of cell (gx, gz) of a small fixed grid (mushrooms), Java style.
#[inline]
pub(super) fn cell_hash(salt: u64, gx: i32, gz: i32) -> u64 {
    mix(salt
        ^ mix((gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ mix((gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)))
}

/// `(x << 32) ^ z` as Java's `((long)x << 32) ^ z`, for per-column draws.
#[inline]
pub(super) fn column_key(x: i32, z: i32) -> u64 {
    ((x as i64 as u64) << 32) ^ (z as i64 as u64)
}

/// Taiga and snowy taiga (any ground class).
fn owns(b: u16) -> bool {
    let b = base_of(b);
    b == TAIGA || family_of(b) == Some(Habitat::SnowyTaiga)
}

/// One planned conifer.
#[derive(Clone, Copy, Debug)]
pub struct Conifer {
    pub x: i32,
    pub z: i32,
    /// The ground the trunk (or the fallen log) stands on.
    pub floor: i32,
    pub height: i32,
    pub crown: i32,
    pub fallen: bool,
    pub along_x: bool,
    pub length: i32,
}

impl Footprinted for Conifer {
    fn footprint(&self) -> Footprint {
        if self.fallen {
            let (dx, dz) = if self.along_x { (self.length - 1, 0) } else { (0, self.length - 1) };
            Footprint::new(self.x, self.z, self.x + dx, self.z + dz)
        } else {
            Footprint::around(self.x, self.z, 4)
        }
    }
}

impl Conifer {
    /// The tree's runs over column (x, z), none at or below `ground` (Java
    /// `EpicConiferField.bands`).
    pub fn runs(&self, x: i32, z: i32, ground: i32, out: &mut Vec<Run>) {
        if !self.footprint().contains(x, z) {
            return;
        }
        if self.fallen {
            let index = if self.along_x { x - self.x } else { z - self.z };
            let y = self.floor + 1;
            if y > ground {
                out.push(Run::soft(y, y, if self.along_x { LOG_X } else { LOG_Z }));
            }
            if index == 1 || index == self.length - 2 {
                out.push(Run::air(y + 1, y + 1, if index == 1 { RED } else { BROWN }));
            }
            return;
        }
        let r = (x - self.x).abs() + (z - self.z).abs();
        if r > 4 {
            return;
        }
        let top = self.floor + self.height;
        if r == 0 {
            out.push(Run::soft(self.floor + 1, top - 1, LOG_Y));
            out.push(Run::soft(top, top + 1, LEAVES));
            return;
        }
        // Alternating cone tiers: a tier's radius drops by one every fourth row.
        let mut open: Option<i32> = None;
        for y in (top - self.crown)..=top + 1 {
            let leaf = y <= top && y > ground && {
                let mut radius = ((top - y + 1) / 2).clamp(0, 4);
                if (top - y) & 3 == 0 && radius > 1 {
                    radius -= 1;
                }
                r <= radius
            };
            match (leaf, open) {
                (true, None) => open = Some(y),
                (false, Some(from)) => {
                    out.push(Run::soft(from, y - 1, LEAVES));
                    open = None;
                }
                _ => {}
            }
        }
    }
}

/// The taiga conifer family.
pub struct Conifers {
    world: World,
    trees: Trees<Conifer>,
}

impl Conifers {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, CELL, Spacing::new(4, 7, 10));
        Self { world: world.clone(), trees: Trees::new(grid, REACH, 4096) }
    }

    /// The one-level test `accept` asks of neighbours: the density draw (82 in
    /// 100) and owned soil under the site.
    fn viable(&self, s: &Site) -> bool {
        bound(s.hash, 100) < 82 && {
            let b = super::biome(&self.world, s.x, s.z);
            owns(b) && soil(b)
        }
    }

    /// The pure plan of one site (Java `EpicConiferField.create`).
    fn plan(&self, s: &Site) -> Option<Conifer> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let h = s.hash;
        let mut t = Conifer {
            x: s.x,
            z: s.z,
            floor: 0,
            height: 11 + bound(h >> 42, 9),
            crown: 7 + bound(h >> 51, 4),
            fallen: bound(h >> 28, 13) == 0,
            along_x: h & 1 == 0,
            length: 6 + bound(h >> 36, 4),
        };
        // Java probes the trunk alone, or the fallen log's two ends.
        let trunk = if t.fallen { t.footprint() } else { Footprint::column(s.x, s.z) };
        let relief = admit(&self.world, trunk, 0, |p| owns(p.biome) && soil(p.biome) && !p.wet)?;
        if relief.span() > if t.fallen { 1 } else { 4 } {
            return None;
        }
        t.floor = if t.fallen { relief.high } else { relief.low };
        if t.floor + 24 >= MAX_Y || !clear_of_regions(&self.world, t.footprint()) {
            return None;
        }
        Some(t)
    }

    /// Spruce leaves over column (x, z) from `floor + 2` to `floor + 27` (Java
    /// `EpicCanopyMushroomField.leafDepth`): four or more shade the ground
    /// enough for mushrooms.
    pub fn leaf_depth(&self, x: i32, z: i32, floor: i32) -> i32 {
        let mut runs = Vec::new();
        self.trees.covering(x, z, |s| self.plan(s), |t| t.runs(x, z, i32::MIN, &mut runs));
        let (lo, hi) = (floor + 2, floor + 27);
        runs.iter()
            .filter(|r| r.block == LEAVES)
            .map(|r| (r.high().min(hi) - r.low().max(lo) + 1).max(0))
            .sum()
    }
}

impl Family for Conifers {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(owns) || self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        self.trees.covering(x, z, |s| self.plan(s), |t| t.runs(x, z, floor, out));
    }
}
