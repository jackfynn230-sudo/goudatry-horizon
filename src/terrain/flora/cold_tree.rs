//! Cold trees: the Java `EpicColdTreeField` / `EpicColdTreeNative` pair.
//!
//! Snowy, grove and windswept trees, replacing vanilla's `trees_grove`,
//! `trees_snowy`, `trees_windswept_forest` and `trees_windswept_hills`. One
//! jittered site per 13-block cell, spaced 5, 8 or 12 blocks. Each owned biome
//! is a stand with its own density and mix:
//!
//! | Stand | Biomes | Sites tried | Trees |
//! |---|---|---|---|
//! | grove | grove (on its snow) | 95 in 100 | 1/3 pines, 2/3 spruces |
//! | snowy | snowy plains | 18 in 100 | spruces, 1.3% fallen spruce |
//! | windswept forest | windswept forest | 85 in 100 | 66.6% spruce, 10% fancy oak, 20.8% oak, 1.3% each fallen spruce and fallen oak |
//! | windswept hills | windswept hills, gravelly hills | 15 in 100 | as windswept forest |
//!
//! - **Spruce** 16 to 24 tall (pine 18 to 27), a cone crown 12 to 16 deep (pine 6
//!   to 9) of radius up to 4 with a 3-high leader.
//! - **Oak** 10 to 15 tall with a round crown; **fancy oak** 15 to 23 with four
//!   arms 2 to 3 long each ending in its own crown. Oak crowns are ragged (one
//!   leaf in 20 missing).
//! - Leaves more than 6 steps (through leaves) from a log are dropped, as vanilla
//!   decay would; the rest are placed persistent.
//! - **Fallen:** a stump up to two above the highest ground and a log 6 to 10
//!   (oak 4 to 7) long starting two blocks out, with a red and a brown mushroom,
//!   and a vine on a fallen oak's stump.
//! - **Snow-root dirt:** the block under a standing trunk becomes dirt (vanilla's
//!   below-trunk rule), so a grove spruce never stands on snow.
//!
//! Admission: the trunk's soil (grove: its snow; others: the biome's own soil or
//! its riverside band), the 3x3 around the trunk dry and in the same stand, the
//! footprint at most 12 uneven (fallen: 1), on a 2-block lattice of terrain
//! samples, and clear of region biomes. Gravelly hills are gravel with grass
//! patches (Java grew trees only on the grass): one site in four is kept there.
//!
//! Left out: the LOD projection, the village guard, the registry audit
//! (`EpicColdTreeSources`) and its live tags (sapling soils, Soil placement for
//! the below-trunk rule: the dirt also replaces podzol or moss, which vanilla's
//! `cannot_replace_below_tree_trunk` would keep). Java did not place leaves below
//! a column's ground; that clip is applied per column after the decay pass
//! rather than before it. The vanilla strip is `cold_tree` in
//! `tools/gen_terrain_data.py`.


use std::collections::VecDeque;

use super::super::biomes::{base_of, family_of, ground_of, is_region, Family as Habitat, GROVE, SNOWY_PLAINS};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::conifer::{bound, clear_of_regions, column_key, soil};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};

const SPRUCE_Y: &str = "minecraft:spruce_log[axis=y]";
const SPRUCE_X: &str = "minecraft:spruce_log[axis=x]";
const SPRUCE_Z: &str = "minecraft:spruce_log[axis=z]";
const SPRUCE_LEAVES: &str = "minecraft:spruce_leaves[persistent=true]";
const OAK_Y: &str = "minecraft:oak_log[axis=y]";
const OAK_X: &str = "minecraft:oak_log[axis=x]";
const OAK_Z: &str = "minecraft:oak_log[axis=z]";
const OAK_LEAVES: &str = "minecraft:oak_leaves[persistent=true]";
const DIRT: &str = "minecraft:dirt";
const VINE: &str = "minecraft:vine[east=true]";
const RED: &str = "minecraft:red_mushroom";
const BROWN: &str = "minecraft:brown_mushroom";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    SPRUCE_Y, SPRUCE_X, SPRUCE_Z, SPRUCE_LEAVES, OAK_Y, OAK_X, OAK_Z, OAK_LEAVES, DIRT, VINE, RED, BROWN,
];

pub const ENTRY: Entry = Entry { name: "cold_tree", blocks: BLOCKS, new: |w| Box::new(ColdTrees::new(w)) };

/// Grid tag, "COLDTREE".
const TAG: u64 = 0x434F_4C44_5452_4545;
/// Gravelly-hills draw salt, "GRAVELLY".
const GRAVELLY: u64 = 0x4752_4156_454C_4C59;
/// Java `GRID`.
const CELL: i32 = 13;
/// Java `RADIUS` (and `SIDE`, 2 * 11 + 1): the voxel box around a site.
const RADIUS: i32 = 11;
const SIDE: i32 = 2 * RADIUS + 1;
/// The farthest a footprint reaches from its site (a fallen spruce 10 long).
const REACH: i32 = 11;

/// Voxel codes (Java's): 1..3 log along y, x, z; 4 dirt; 5 vine; 6 red and 7
/// brown mushroom; 16 leaves (Java 16..21, a leaf's decay distance).
const LOG_Y: u8 = 1;
const LOG_X: u8 = 2;
const LOG_Z: u8 = 3;
const SOIL_DIRT: u8 = 4;
const STUMP_VINE: u8 = 5;
const RED_MUSHROOM: u8 = 6;
const BROWN_MUSHROOM: u8 = 7;
const LEAF: u8 = 16;
/// A leaf before the decay pass.
const RAW_LEAF: u8 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stand {
    Grove,
    Snowy,
    WindForest,
    WindHills,
}

impl Stand {
    /// Sites tried, in 100.
    fn chance(self) -> i32 {
        match self {
            Stand::Grove => 95,
            Stand::Snowy => 18,
            Stand::WindForest => 85,
            Stand::WindHills => 15,
        }
    }
}

/// The stand of a biome index (any ground class).
fn stand(b: u16) -> Option<Stand> {
    let b = base_of(b);
    if b == GROVE {
        return Some(Stand::Grove);
    }
    if b == SNOWY_PLAINS {
        return Some(Stand::Snowy);
    }
    match family_of(b) {
        Some(Habitat::WindsweptForest) => Some(Stand::WindForest),
        Some(Habitat::WindsweptHills | Habitat::WindsweptGravellyHills) => Some(Stand::WindHills),
        _ => None,
    }
}

/// Whether the trunk of a site hashed `h` may root on biome `b` of stand `st`.
fn root_ground(st: Stand, b: u16, h: u64) -> bool {
    match st {
        // Grove trees root in the snow: its own ground only.
        Stand::Grove => ground_of(b).is_none(),
        _ => {
            soil(b)
                && (family_of(base_of(b)) != Some(Habitat::WindsweptGravellyHills)
                    || bound(mix(h ^ GRAVELLY), 4) == 0)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Spruce,
    Pine,
    Oak,
    FancyOak,
    FallenSpruce,
    FallenOak,
}

/// One run of a voxel code in a column.
#[derive(Clone, Copy, Debug)]
struct Seg {
    from: i32,
    to: i32,
    code: u8,
}

/// One planned cold tree, as its columns' runs of voxel codes.
#[derive(Debug)]
pub struct ColdTree {
    fp: Footprint,
    spruce: bool,
    /// By `(z - fp.min_z) * width + (x - fp.min_x)`.
    columns: Vec<Vec<Seg>>,
}

impl Footprinted for ColdTree {
    fn footprint(&self) -> Footprint {
        self.fp
    }
}

impl ColdTree {
    fn runs(&self, x: i32, z: i32, ground: i32, out: &mut Vec<Run>) {
        if !self.fp.contains(x, z) {
            return;
        }
        let width = self.fp.max_x - self.fp.min_x + 1;
        let (logs, leaves) = if self.spruce {
            ([SPRUCE_Y, SPRUCE_X, SPRUCE_Z], SPRUCE_LEAVES)
        } else {
            ([OAK_Y, OAK_X, OAK_Z], OAK_LEAVES)
        };
        for s in &self.columns[((z - self.fp.min_z) * width + (x - self.fp.min_x)) as usize] {
            match s.code {
                LOG_Y | LOG_X | LOG_Z => out.push(Run::soft(s.from, s.to, logs[(s.code - 1) as usize])),
                SOIL_DIRT => out.push(Run::soil(s.from, s.to, DIRT)),
                STUMP_VINE => out.push(Run::air(s.from, s.to, VINE)),
                RED_MUSHROOM => out.push(Run::air(s.from, s.to, RED)),
                BROWN_MUSHROOM => out.push(Run::air(s.from, s.to, BROWN)),
                _ => {
                    // Java never put leaves at or below a column's ground.
                    let from = s.from.max(ground + 1);
                    if from <= s.to {
                        out.push(Run::soft(from, s.to, leaves));
                    }
                }
            }
        }
    }
}

/// The voxel box of one tree under construction: `SIDE` square around the
/// site, from `base` up `height` blocks.
struct Voxels {
    min_x: i32,
    min_z: i32,
    base: i32,
    height: i32,
    data: Vec<u8>,
}

impl Voxels {
    fn new(x: i32, z: i32, base: i32, top: i32) -> Self {
        let height = (top - base).max(1);
        Self { min_x: x - RADIUS, min_z: z - RADIUS, base, height, data: vec![0; (SIDE * SIDE * height) as usize] }
    }

    fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let (dx, dy, dz) = (x - self.min_x, y - self.base, z - self.min_z);
        ((0..SIDE).contains(&dx) && (0..SIDE).contains(&dz) && (0..self.height).contains(&dy))
            .then(|| ((dy * SIDE + dz) * SIDE + dx) as usize)
    }

    fn put(&mut self, x: i32, y: i32, z: i32, code: u8) {
        if let Some(i) = self.index(x, y, z) {
            self.data[i] = code;
        }
    }

    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        self.index(x, y, z).map_or(0, |i| self.data[i])
    }

    /// Vanilla leaf decay: keep raw leaves within 6 steps (through leaves) of a
    /// log, drop the rest.
    fn decay(&mut self) {
        let mut distance = vec![u8::MAX; self.data.len()];
        let mut queue = VecDeque::new();
        for (i, &c) in self.data.iter().enumerate() {
            if (LOG_Y..=LOG_Z).contains(&c) {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
        let (side, layer) = (SIDE as usize, (SIDE * SIDE) as usize);
        while let Some(i) = queue.pop_front() {
            let d = distance[i];
            if d == 6 {
                continue;
            }
            let (dx, dz, dy) = (i % side, (i / side) % side, i / layer);
            let mut visit = |j: usize| {
                if self.data[j] == RAW_LEAF && distance[j] == u8::MAX {
                    distance[j] = d + 1;
                    queue.push_back(j);
                }
            };
            if dx > 0 {
                visit(i - 1);
            }
            if dx + 1 < side {
                visit(i + 1);
            }
            if dz > 0 {
                visit(i - side);
            }
            if dz + 1 < side {
                visit(i + side);
            }
            if dy > 0 {
                visit(i - layer);
            }
            if dy + 1 < self.height as usize {
                visit(i + layer);
            }
        }
        for (c, &d) in self.data.iter_mut().zip(&distance) {
            if *c == RAW_LEAF {
                *c = if d != u8::MAX && d > 0 { LEAF } else { 0 };
            }
        }
    }

    /// The runs of every column of `fp`.
    fn columns(&self, fp: Footprint) -> Vec<Vec<Seg>> {
        let mut out = Vec::new();
        for z in fp.min_z..=fp.max_z {
            for x in fp.min_x..=fp.max_x {
                let mut segs: Vec<Seg> = Vec::new();
                for y in self.base..self.base + self.height {
                    let code = self.get(x, y, z);
                    if code == 0 {
                        continue;
                    }
                    match segs.last_mut() {
                        Some(s) if s.code == code && s.to == y - 1 => s.to = y,
                        _ => segs.push(Seg { from: y, to: y, code }),
                    }
                }
                out.push(segs);
            }
        }
        out
    }
}

/// The cold-tree family.
pub struct ColdTrees {
    world: World,
    trees: Trees<ColdTree>,
}

impl ColdTrees {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, CELL, Spacing::new(5, 8, 12));
        Self { world: world.clone(), trees: Trees::new(grid, REACH, 2048) }
    }

    /// The site's stand, if it is viable: a cold stand, root ground and the
    /// stand's density draw (the one-level test `accept` asks of neighbours).
    fn viable(&self, s: &Site) -> Option<Stand> {
        let b = super::biome(&self.world, s.x, s.z);
        let st = stand(b)?;
        (root_ground(st, b, s.hash) && bound(s.hash, 100) < st.chance()).then_some(st)
    }

    /// The pure plan of one site (Java `EpicColdTreeField.create`).
    fn plan(&self, s: &Site) -> Option<ColdTree> {
        let st = self.viable(s)?;
        if !self.trees.grid.accept(s, |n| self.viable(n).is_some()) {
            return None;
        }
        let (h, x, z) = (s.hash, s.x, s.z);
        let choice = bound(h >> 32, 1000);
        let kind = match st {
            Stand::Grove => if choice < 333 { Kind::Pine } else { Kind::Spruce },
            Stand::Snowy => if choice < 13 { Kind::FallenSpruce } else { Kind::Spruce },
            Stand::WindForest | Stand::WindHills => match choice {
                0..13 => Kind::FallenSpruce,
                13..26 => Kind::FallenOak,
                26..692 => Kind::Spruce,
                692..792 => Kind::FancyOak,
                _ => Kind::Oak,
            },
        };
        let fallen = matches!(kind, Kind::FallenSpruce | Kind::FallenOak);
        let spruce = matches!(kind, Kind::Spruce | Kind::Pine | Kind::FallenSpruce);
        let along_x = h & 1 == 0;
        let length = if kind == Kind::FallenSpruce { 6 + bound(h >> 42, 5) } else { 4 + bound(h >> 42, 4) };
        let fp = if fallen {
            let (dx, dz) = if along_x { (length + 1, 1) } else { (1, length + 1) };
            Footprint::new(x - 1, z - 1, x + dx, z + dz)
        } else {
            Footprint::around(x, z, if kind == Kind::FancyOak { 6 } else { 4 })
        };

        // The 3x3 round the trunk dry and in the same stand; the root's ground.
        let mut root = 0;
        let core = admit(&self.world, Footprint::around(x, z, 1), 1, |p| {
            if (p.x, p.z) == (x, z) {
                root = p.floor;
            }
            stand(p.biome) == Some(st) && !p.wet
        })?;
        let land = admit(&self.world, fp, 2, |_| true)?;
        let (low, high) = (core.low.min(land.low), core.high.max(land.high));
        if high - low > if fallen { 1 } else { 12 } {
            return None;
        }
        let nominal = match kind {
            Kind::FancyOak => 15 + bound(h >> 45, 9),
            Kind::Pine => 18 + bound(h >> 45, 10),
            Kind::Spruce => 16 + bound(h >> 45, 9),
            _ => 10 + bound(h >> 45, 6),
        };
        let top = if fallen { high + 3 } else { high + nominal + 3 };
        let stem_top = top - 3;
        if top >= MAX_Y || !clear_of_regions(&self.world, fp) {
            return None;
        }

        let mut v = Voxels::new(x, z, root, top);
        if fallen {
            for y in root + 1..high + 3 {
                v.put(x, y, z, LOG_Y);
            }
            for step in 0..length {
                let (xx, zz) = if along_x { (x + step + 2, z) } else { (x, z + step + 2) };
                v.put(xx, high + 1, zz, if along_x { LOG_X } else { LOG_Z });
                if step == 1 || step == length - 2 {
                    v.put(xx, high + 2, zz, if step == 1 { RED_MUSHROOM } else { BROWN_MUSHROOM });
                }
            }
            if !spruce {
                v.put(x - 1, high + 1, z, STUMP_VINE);
            }
        } else {
            for y in root + 1..stem_top {
                v.put(x, y, z, LOG_Y);
            }
            let mut crowns = vec![(x, stem_top, z)];
            if kind == Kind::FancyOak {
                for (d, (dx, dz)) in [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().enumerate() {
                    let arm = 2 + bound(mix(h.wrapping_add(d as u64)), 2);
                    let fork = stem_top - 4;
                    for step in 1..=arm {
                        let (xx, zz) = (x + dx * step, z + dz * step);
                        v.put(xx, fork + step - 1, zz, if dx == 0 { LOG_Z } else { LOG_X });
                        v.put(xx, fork + step, zz, LOG_Y);
                    }
                    crowns.push((x + dx * arm, stem_top - 1, z + dz * arm));
                }
            }
            if spruce {
                let crown = if kind == Kind::Pine { 6 + bound(h >> 52, 4) } else { 12 + bound(h >> 52, 5) };
                for yy in stem_top - crown..top {
                    let mut r = if yy >= stem_top { (2 - (yy - stem_top)).max(0) } else { ((stem_top - yy + 1) / 2).clamp(1, 4) };
                    if (stem_top - yy) & 3 == 0 && r > 1 {
                        r -= 1;
                    }
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx.abs() + dz.abs() > r + 1 {
                                continue;
                            }
                            if v.index(x + dx, yy, z + dz).is_some() && v.get(x + dx, yy, z + dz) == 0 {
                                v.put(x + dx, yy, z + dz, RAW_LEAF);
                            }
                        }
                    }
                }
            } else {
                for &(cx, cy, cz) in &crowns {
                    for dy in -4..=2 {
                        let r = match dy {
                            -4 => 1,
                            -3 => 3,
                            1 => 2,
                            2 => 1,
                            _ if kind == Kind::FancyOak => 3,
                            _ => 4,
                        };
                        for dx in -r..=r {
                            for dz in -r..=r {
                                if dx * dx + dz * dz > r * r + 1 {
                                    continue;
                                }
                                let (xx, yy, zz) = (cx + dx, cy + dy, cz + dz);
                                if !fp.contains(xx, zz) || v.index(xx, yy, zz).is_none() || v.get(xx, yy, zz) != 0 {
                                    continue;
                                }
                                if bound(mix(h ^ column_key(xx, zz) ^ (yy as i64 as u64)), 20) != 0 {
                                    v.put(xx, yy, zz, RAW_LEAF);
                                }
                            }
                        }
                    }
                }
            }
            // Vanilla's below-trunk rule: the root becomes dirt.
            v.put(x, root, z, SOIL_DIRT);
            v.decay();
        }
        Some(ColdTree { fp, spruce, columns: v.columns(fp) })
    }
}

impl Family for ColdTrees {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| stand(b).is_some()) || self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        self.trees.covering(x, z, |s| self.plan(s), |t| t.runs(x, z, floor, out));
    }
}
