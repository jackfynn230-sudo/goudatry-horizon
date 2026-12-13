//! Old-growth conifers: the Java `EpicOldGrowthField` / `EpicOldGrowthNative`
//! pair with `EpicOldGrowthMushroomField` / `EpicOldGrowthMushroomNative`.
//!
//! In old-growth pine and spruce taiga (replacing vanilla's
//! `trees_old_growth_pine_taiga` and `trees_old_growth_spruce_taiga`): one
//! jittered site per 14-block cell (88 in 100 tried), spaced 8, 11 or 16 blocks.
//!
//! - **Kinds** (by the site's biome): pine taiga 35% giant pine, 5% giant spruce,
//!   25% pine, 27% spruce, 8% fallen; spruce taiga 40% giant spruce, 25% pine,
//!   27% spruce, 8% fallen.
//! - **Sizes:** giant pine 28 to 43 tall with a 10 to 14 crown, giant spruce 26 to
//!   41 with 18 to 23, pine 15 to 23 with 7 to 10, spruce 12 to 20 with 10 to 14.
//!   Giants have 2x2 trunks and crowns up to radius 5 (others 4); the trunk is
//!   lengthened so the lowest tier clears the highest ground under the trunk.
//! - **Fallen spruce:** a 3-high stump and a log 6 to 9 long lying beside it
//!   (from two blocks out), with a red and a brown mushroom.
//! - **Podzol caps:** each giant turns the soil within 5 blocks (Manhattan from
//!   its trunk; 6 blocks in two columns of three) to podzol.
//! - **Under-canopy fungi:** one candidate per 4-block cell (58 in 100), placed
//!   where four or more old-growth leaves hang 2 to 55 above the ground; 43% red,
//!   the rest brown. Java required podzol under it (vanilla's mushroom soil, which
//!   keeps it alive in daylight); here each mushroom gets its own podzol cap.
//!
//! Admission is Java's: the trunk's corners (or the fallen log's ends) on dry
//! owned soil, at most 4 uneven (6 for giants, 1 fallen). Ground is the biome's
//! own soil or its riverside band; footprints stay clear of region biomes.
//! Leaves are persistent.
//!
//! Left out: the LOD projection, the registry audit (`EpicOldGrowthSources`) and
//! its live podzol-tag capture (Soil placement plays that part). The vanilla
//! strip is `old_growth` in `tools/gen_terrain_data.py`.


use super::super::biomes::{base_of, family_of, is_region, Family as Habitat};
use super::super::geography::MAX_Y;
use super::super::noise::{mix, salt};
use super::super::World;
use super::conifer::{bound, cell_hash, clear_of_regions, column_key, soil, LEAVES};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Run, Site, Spacing, Trees};

const LOG_Y: &str = "minecraft:spruce_log[axis=y]";
const LOG_X: &str = "minecraft:spruce_log[axis=x]";
const LOG_Z: &str = "minecraft:spruce_log[axis=z]";
const RED: &str = "minecraft:red_mushroom";
const BROWN: &str = "minecraft:brown_mushroom";
const PODZOL: &str = "minecraft:podzol";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[LOG_Y, LOG_X, LOG_Z, LEAVES, RED, BROWN, PODZOL];

pub const ENTRY: Entry = Entry { name: "old_growth", blocks: BLOCKS, new: |w| Box::new(OldGrowth::new(w)) };

/// Grid tag, "OLDGROWT".
const TAG: u64 = 0x4F4C_4447_524F_5754;
/// Mushroom grid salt tag, "OGMUSHRM".
const MUSHROOMS: u64 = 0x4F47_4D55_5348_524D;
/// Java `GRID`.
const CELL: i32 = 14;
/// The farthest a footprint reaches from its site: a fallen log's end, 10 out.
const REACH: i32 = 10;
/// The mushroom grid (Java `EpicOldGrowthMushroomField.GRID`).
const MUSHROOM_CELL: i32 = 4;

/// Old-growth pine or spruce taiga (any ground class).
fn owns(b: u16) -> bool {
    matches!(family_of(base_of(b)), Some(Habitat::OldGrowthPineTaiga | Habitat::OldGrowthSpruceTaiga))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Spruce,
    Pine,
    MegaSpruce,
    MegaPine,
    Fallen,
}

/// One planned old-growth tree.
#[derive(Clone, Copy, Debug)]
pub struct OldTree {
    x: i32,
    z: i32,
    floor: i32,
    height: i32,
    crown: i32,
    kind: Kind,
    along_x: bool,
    length: i32,
    hash: u64,
}

impl OldTree {
    fn giant(&self) -> bool {
        matches!(self.kind, Kind::MegaPine | Kind::MegaSpruce)
    }

    fn fallen(&self) -> bool {
        self.kind == Kind::Fallen
    }

    fn width(&self) -> i32 {
        if self.giant() { 2 } else { 1 }
    }

    fn radius(&self) -> i32 {
        if self.giant() { 6 } else { 4 }
    }

    /// One past the highest block.
    fn top(&self) -> i32 {
        self.floor + if self.fallen() { 3 } else { self.height + 2 }
    }

    /// Manhattan distance from the trunk's square.
    fn radial(&self, x: i32, z: i32) -> i32 {
        let (dx, dz, w) = (x - self.x, z - self.z, self.width());
        (-dx).max(dx - w + 1).max(0) + (-dz).max(dz - w + 1).max(0)
    }

    /// Whether a giant turns column (x, z) to podzol.
    fn podzol(&self, x: i32, z: i32) -> bool {
        if !self.giant() {
            return false;
        }
        let r = self.radial(x, z);
        r <= 5 || (r == 6 && bound(mix(self.hash ^ column_key(x, z)), 3) != 0)
    }

    /// The tree's runs over column (x, z) whose ground is `ground` (Java
    /// `EpicOldGrowthField.bands`), none at or below the ground.
    fn runs(&self, x: i32, z: i32, ground: i32, out: &mut Vec<Run>) {
        if !self.footprint().contains(x, z) {
            return;
        }
        let mut open: Option<(i32, &'static str)> = None;
        let flush = |open: &mut Option<(i32, &'static str)>, y: i32, out: &mut Vec<Run>| {
            if let Some((from, block)) = open.take() {
                if block == RED || block == BROWN {
                    out.push(Run::air(from, y - 1, block));
                } else {
                    out.push(Run::soft(from, y - 1, block));
                }
            }
        };
        let top = self.floor + self.height;
        for y in ground + 1..self.top() {
            let block = if self.fallen() {
                let (dx, dz) = (x - self.x, z - self.z);
                let index = if self.along_x { dx - 2 } else { dz - 2 };
                if dx == 0 && dz == 0 && y < self.floor + 3 {
                    Some(LOG_Y)
                } else if (if self.along_x { dz == 0 } else { dx == 0 }) && (0..self.length).contains(&index) {
                    if y == self.floor + 1 {
                        Some(if self.along_x { LOG_X } else { LOG_Z })
                    } else if y == self.floor + 2 && (index == 1 || index == self.length - 2) {
                        Some(if index == 1 { RED } else { BROWN })
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                let r = self.radial(x, z);
                if r == 0 && y < top {
                    Some(LOG_Y)
                } else if y >= top - self.crown {
                    let mut radius = ((top - y + 1) / 2).clamp(0, if self.giant() { 5 } else { 4 });
                    if (top - y) & 3 == 0 && radius > 1 {
                        radius -= 1;
                    }
                    (r <= radius).then_some(LEAVES)
                } else {
                    None
                }
            };
            match (block, open) {
                (Some(b), Some((_, o))) if b == o => {}
                (b, _) => {
                    flush(&mut open, y, out);
                    open = b.map(|b| (y, b));
                }
            }
        }
        flush(&mut open, self.top(), out);
    }
}

impl Footprinted for OldTree {
    fn footprint(&self) -> Footprint {
        if self.fallen() {
            let (dx, dz) = if self.along_x { (self.length + 1, 0) } else { (0, self.length + 1) };
            Footprint::new(self.x, self.z, self.x + dx, self.z + dz)
        } else {
            let (r, w) = (self.radius(), self.width());
            Footprint::new(self.x - r, self.z - r, self.x + w - 1 + r, self.z + w - 1 + r)
        }
    }
}

/// The old-growth family: trees, podzol caps and under-canopy mushrooms.
pub struct OldGrowth {
    world: World,
    trees: Trees<OldTree>,
    mushrooms: u64,
}

impl OldGrowth {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, TAG, CELL, Spacing::new(8, 11, 16));
        Self { world: world.clone(), trees: Trees::new(grid, REACH, 4096), mushrooms: salt(world.seed, MUSHROOMS) }
    }

    /// The one-level test `accept` asks of neighbours: the density draw (88 in
    /// 100) and owned soil under the site.
    fn viable(&self, s: &Site) -> bool {
        bound(s.hash, 100) < 88 && {
            let b = super::biome(&self.world, s.x, s.z);
            owns(b) && soil(b)
        }
    }

    /// The pure plan of one site (Java `EpicOldGrowthField.create`).
    fn plan(&self, s: &Site) -> Option<OldTree> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let h = s.hash;
        let pine = family_of(base_of(super::biome(&self.world, s.x, s.z))) == Some(Habitat::OldGrowthPineTaiga);
        let c = bound(h >> 32, 100);
        let kind = match c {
            _ if pine && c < 35 => Kind::MegaPine,
            _ if pine && c < 40 => Kind::MegaSpruce,
            _ if !pine && c < 40 => Kind::MegaSpruce,
            0..65 => Kind::Pine,
            65..92 => Kind::Spruce,
            _ => Kind::Fallen,
        };
        let (height, crown) = match kind {
            Kind::MegaPine => (28 + bound(h >> 40, 16), 10 + bound(h >> 47, 5)),
            Kind::MegaSpruce => (26 + bound(h >> 40, 16), 18 + bound(h >> 47, 6)),
            Kind::Pine => (15 + bound(h >> 40, 9), 7 + bound(h >> 47, 4)),
            Kind::Spruce => (12 + bound(h >> 40, 9), 10 + bound(h >> 47, 5)),
            Kind::Fallen => (2, 0),
        };
        let mut t = OldTree {
            x: s.x,
            z: s.z,
            floor: 0,
            height,
            crown,
            kind,
            along_x: h & 1 == 0,
            length: 6 + bound(h >> 52, 4),
            hash: h,
        };
        // Java probes the trunk's corners, or the fallen tree's two ends.
        let trunk = if t.fallen() {
            t.footprint()
        } else {
            Footprint::new(s.x, s.z, s.x + t.width() - 1, s.z + t.width() - 1)
        };
        let mut site_floor = 0;
        let relief = admit(&self.world, trunk, 0, |p| {
            if (p.x, p.z) == (s.x, s.z) {
                site_floor = p.floor;
            }
            owns(p.biome) && soil(p.biome) && !p.wet
        })?;
        if relief.span() > if t.fallen() { 1 } else if t.giant() { 6 } else { 4 } {
            return None;
        }
        if t.fallen() {
            t.floor = relief.high;
        } else {
            // Keep the lowest tier above the highest ground under the trunk.
            t.height = t.height.max(t.crown + relief.high - site_floor + 2);
            t.floor = site_floor;
        }
        if relief.high + t.height + 3 >= MAX_Y || !clear_of_regions(&self.world, t.footprint()) {
            return None;
        }
        Some(t)
    }

    /// Whether column (x, z) is its mushroom cell's candidate, and its colour
    /// (`true`: red). The cell's draw and position only; shade is checked after.
    fn mushroom_site(&self, x: i32, z: i32) -> Option<bool> {
        let (gx, gz) = (x.div_euclid(MUSHROOM_CELL), z.div_euclid(MUSHROOM_CELL));
        let h = cell_hash(self.mushrooms, gx, gz);
        if bound(h, 10_000) >= 5800 {
            return None;
        }
        let (px, pz) = (gx * MUSHROOM_CELL + bound(h >> 9, 3), gz * MUSHROOM_CELL + bound(h >> 23, 3));
        ((px, pz) == (x, z)).then(|| bound(mix(h ^ 0x1F_E814), 100) < 43)
    }
}

impl Family for OldGrowth {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(owns) || self.trees.any_in(chunk.area(), |s| self.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let ground = owns(column.biome) && soil(column.biome) && !column.wet;
        let mut podzol = false;
        let first = out.len();
        self.trees.covering(x, z, |s| self.plan(s), |t| {
            t.runs(x, z, floor, out);
            podzol |= ground && t.podzol(x, z);
        });
        if !ground {
            return;
        }
        // Mushrooms where four or more leaves hang 2 to 55 above the ground.
        let red = self.mushroom_site(x, z).filter(|_| floor + 58 < MAX_Y).filter(|_| {
            let (lo, hi) = (floor + 2, floor + 55);
            let depth: i32 = out[first..]
                .iter()
                .filter(|r| r.block == LEAVES)
                .map(|r| (r.high().min(hi) - r.low().max(lo) + 1).max(0))
                .sum();
            depth >= 4
        });
        if podzol || red.is_some() {
            out.push(Run::soil(floor, floor, PODZOL));
        }
        if let Some(red) = red {
            out.push(Run::air(floor + 1, floor + 1, if red { RED } else { BROWN }));
        }
    }
}
