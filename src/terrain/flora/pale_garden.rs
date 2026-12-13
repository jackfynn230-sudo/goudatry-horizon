//! Pale garden: pale oaks with natural creaking hearts, hanging pale moss and
//! moss ground with carpets and grass under them (Java `EpicPaleGardenField` /
//! `EpicPaleGardenNative`, revision
//! `owned_pale_garden_r2j_1_ground_reservation_1_density01173`).
//!
//! - **Sites:** a 13-block grid, 94 sites in 100 viable, rooms of 7, 11 and 16.
//! - **Shape:** a voxel model 17 blocks square. A 2x2 pale-oak stem from each
//!   column's ground to the fork (6 under the top, the top 15-22 over the
//!   highest ground); four arms of 2-4 logs at the fork's foot, each turning up
//!   into a crown, plus two crowns over the stem: ragged discs of radius 3, 3,
//!   3, 2, 1, one leaf in 16 left out. Leaves are kept within six steps of
//!   wood, at that distance.
//! - **Creaking heart:** one tree in ten encloses a natural, dormant creaking
//!   heart (`creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]`,
//!   vanilla's own worldgen state) in a 3x3x3 knot of logs five over the
//!   highest ground. It wakes at night and makes its creaking itself: the run
//!   spawns no entity.
//! - **Hanging moss:** under one log cell in five and one leaf cell in seven,
//!   1-5 blocks of pale hanging moss (stopping two over the ground), the
//!   lowest a tip.
//! - **Ground moss:** four trees in five turn the ground within about 4 blocks
//!   of the stem to pale moss (four columns in five); over three in ten of
//!   those a pale moss carpet, short grass or tall grass (25:25:10). Carpets
//!   beside the stem or a rise grow side moss, sometimes a second, topping
//!   carpet over it.
//! - **Ground:** the 3x3 around the stem in the garden on its own soil, dry;
//!   the 17x17 footprint at most 12 uneven.
//!
//! Left out: nothing of the plan. The heart's block entity is the block's own;
//! no creaking is placed.


use super::super::biomes::{base_of, ground_of, is_region, Ground, PALE_GARDEN};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{
    bound, dry, join, leaf, near, sx, tree_soil, Cells, Local, Voxels, PALE_OAK_LEAVES, PALE_OAK_LOG, SHORT_GRASS,
    TALL_GRASS_LOWER, TALL_GRASS_UPPER,
};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};

/// Pale moss carpets by `(bottom ? 81 : 0) + north + 3 east + 9 south + 27 west`,
/// each side 0 none, 1 low, 2 tall.
pub(super) const CARPETS: [&str; 162] = [
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=none,north=tall,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=low,north=tall,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=false,east=tall,north=tall,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=none,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=low,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=tall,west=none]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=none,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=low,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=tall,west=low]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=none,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=low,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=none,north=tall,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=low,north=tall,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=none,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=low,south=tall,west=tall]",
    "minecraft:pale_moss_carpet[bottom=true,east=tall,north=tall,south=tall,west=tall]",
];

pub(super) const HEART: &str = "minecraft:creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]";
pub(super) const HANGING_MOSS: &str = "minecraft:pale_hanging_moss[tip=false]";
pub(super) const HANGING_TIP: &str = "minecraft:pale_hanging_moss[tip=true]";
pub(super) const MOSS_BLOCK: &str = "minecraft:pale_moss_block";

const ALL: [&str; 178] = join(&[
    &PALE_OAK_LOG,
    &PALE_OAK_LEAVES,
    &CARPETS,
    &[HEART, HANGING_MOSS, HANGING_TIP, MOSS_BLOCK, SHORT_GRASS, TALL_GRASS_LOWER, TALL_GRASS_UPPER],
]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "pale_garden", blocks: BLOCKS, new: |w| Box::new(PaleGarden::new(w)) };

const GRID: i32 = 13;
const RADIUS: i32 = 8;
const SIDE: i32 = 17;

/// Voxel codes (Java's): 1..3 log axis y, x, z; 4 heart; 5/6 hanging moss and
/// its tip; 7 ground moss; 8 short grass; 9/10 tall grass lower and upper;
/// 16..21 leaves at distance 1..6; 128 and up a carpet, two bits per side
/// (north, east, south, west; 1 low, 2 tall) plus 256 for a bottom carpet.
const LOG_Y: u16 = 1;
const LOG_X: u16 = 2;
const LOG_Z: u16 = 3;
const HEART_CODE: u16 = 4;
const MOSS: u16 = 5;
const TIP: u16 = 6;
const GROUND: u16 = 7;
const GRASS: u16 = 8;
const TALL_LOWER: u16 = 9;
const TALL_UPPER: u16 = 10;
const CARPET: u16 = 128;
const BASE: u16 = 256;
const LEAF: u16 = 64;

/// Whether ground can turn to pale moss (vanilla's `moss_replaceable`: stone,
/// dirt, grass, mud, moss): dry land that is not a region's, a bank or scree.
pub(super) fn moss_ground(p: &Probe) -> bool {
    dry(p) && !is_region(p.biome) && !matches!(ground_of(p.biome), Some(Ground::Banks | Ground::Scree))
}

/// The carpet block of a carpet code (128 and up).
pub(super) fn carpet(code: u16) -> &'static str {
    let c = code - CARPET;
    let mut i = if c & BASE != 0 { 81 } else { 0 };
    let mut m = 1;
    for d in 0..4 {
        i += ((c >> (d * 2)) & 3).min(2) as usize * m;
        m *= 3;
    }
    CARPETS[i]
}

struct Tree {
    x: i32,
    z: i32,
    voxels: Voxels,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, RADIUS)
    }
}

pub struct PaleGarden {
    world: World,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl PaleGarden {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4A50_414C_4547, GRID, Spacing::new(7, 11, 16)); // "R2JPALEG"
        Self { world: world.clone(), trees: Trees::new(grid, RADIUS, 2048), local: Local::new() }
    }

    fn owns(&self, biome: u16) -> bool {
        base_of(biome) == PALE_GARDEN
    }

    /// Java `domain`: the garden's own dry soil.
    fn domain(&self, p: &Probe) -> bool {
        self.owns(p.biome) && tree_soil(p.biome) && dry(p)
    }

    fn viable(&self, s: &Site) -> bool {
        if bound(s.hash, 100) >= 94 {
            return false;
        }
        let b = super::biome(&self.world, s.x, s.z);
        self.owns(b) && tree_soil(b)
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let (x, z, h) = (s.x, s.z, s.hash);
        let root = probe(&self.world, x, z);
        if !self.domain(&root) {
            return None;
        }
        let (min_x, min_z) = (x - RADIUS, z - RADIUS);
        let n = (SIDE * SIDE) as usize;
        let mut floors = vec![0; n];
        let mut mossy = vec![false; n];
        let (mut low, mut high) = (root.floor, root.floor);
        for dx in -RADIUS..=RADIUS {
            for dz in -RADIUS..=RADIUS {
                let p = if dx == 0 && dz == 0 { root } else { probe(&self.world, x + dx, z + dz) };
                if !self.domain(&p) && dx.abs().max(dz.abs()) <= 1 {
                    return None;
                }
                let i = ((dz + RADIUS) * SIDE + dx + RADIUS) as usize;
                floors[i] = p.floor;
                mossy[i] = moss_ground(&p);
                low = low.min(p.floor);
                high = high.max(p.floor);
            }
        }
        if high - low > 12 {
            return None;
        }
        let col = |xx: i32, zz: i32| ((zz - min_z) * SIDE + xx - min_x) as usize;
        let top = high + 15 + bound(h >> 32, 8);
        let fork = top - 6;
        let heart_y = high + 5;
        let heart = bound(h >> 43, 10) == 0;
        let ground_moss = bound(h >> 51, 5) != 0;
        if top >= MAX_Y {
            return None;
        }
        let mut v = Voxels::new(min_x, low, min_z, SIDE, top - low);
        // The 2x2 stem, each column from its own ground.
        for dx in 0..=1 {
            for dz in 0..=1 {
                for y in floors[col(x + dx, z + dz)] + 1..=fork {
                    v.put(x + dx, y, z + dz, LOG_Y);
                }
            }
        }
        if heart {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for y in heart_y - 1..=heart_y + 1 {
                        v.put(x + dx, y, z + dz, LOG_Y);
                    }
                }
            }
            v.put(x, heart_y, z, HEART_CODE);
        }
        let mut crowns = vec![(x, fork + 3, z), (x + 1, fork + 3, z + 1)];
        for d in 0..4u64 {
            let (dx, dz) = match d {
                0 => (1, 0),
                1 => (0, 1),
                2 => (-1, 0),
                _ => (0, -1),
            };
            let length = 2 + bound(mix(h.wrapping_add(d * 71)), 3);
            let (sx0, sz0) = (x + if dx > 0 { 1 } else { 0 }, z + if dz > 0 { 1 } else { 0 });
            for step in 1..=length {
                v.put(sx0 + dx * step, fork - 1, sz0 + dz * step, if dx == 0 { LOG_Z } else { LOG_X });
                if step == length {
                    v.put(sx0 + dx * step, fork, sz0 + dz * step, LOG_Y);
                }
            }
            crowns.push((sx0 + dx * length, fork + 2, sz0 + dz * length));
        }
        for &(cx, cy, cz) in &crowns {
            for dy in -2..=2 {
                let radius = match dy {
                    2 => 1,
                    1 => 2,
                    _ => 3,
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx * dx + dz * dz > radius * radius + 2 {
                            continue;
                        }
                        let (xx, yy, zz) = (cx + dx, cy + dy, cz + dz);
                        let draw = h ^ ((xx as i64) << 32) as u64 ^ sx(zz) ^ sx(yy);
                        if v.index(xx, yy, zz).is_some() && v.at(xx, yy, zz) == 0 && bound(mix(draw), 16) != 0 {
                            v.put(xx, yy, zz, LEAF);
                        }
                    }
                }
            }
        }
        v.grow(|c| (LOG_Y..=LOG_Z).contains(&c), LEAF, |d| 15 + d as u16);
        // Hanging moss, in cell order (the cells it writes never trigger more).
        for i in 0..v.data.len() {
            let code = v.data[i];
            let structural = (LOG_Y..=LOG_Z).contains(&code) || (16..=21).contains(&code);
            if !structural || bound(mix(h.wrapping_add(i as u64)), if code <= LOG_Z { 5 } else { 7 }) != 0 {
                continue;
            }
            let (xx, y0, zz) = v.pos(i);
            let yy = y0 - 1;
            let ground = floors[col(xx, zz)];
            let length = 1 + bound(mix(h.wrapping_sub(i as u64)), 5);
            let mut written = 0;
            while written < length && yy - written > ground + 2 {
                match v.index(xx, yy - written, zz) {
                    Some(at) if v.data[at] == 0 => v.data[at] = MOSS,
                    _ => break,
                }
                written += 1;
            }
            if written > 0 {
                v.put(xx, yy - written + 1, zz, TIP);
            }
        }
        if ground_moss {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    if dx * dx + dz * dz > 18 {
                        continue;
                    }
                    let (xx, zz) = (x + dx, z + dz);
                    let noise = mix(h ^ ((xx as i64) << 32) as u64 ^ sx(zz));
                    if !mossy[col(xx, zz)] || bound(noise, 5) == 0 {
                        continue;
                    }
                    let y = floors[col(xx, zz)];
                    v.put(xx, y, zz, GROUND);
                    if v.at(xx, y + 1, zz) != 0 || bound(noise >> 8, 10) >= 3 {
                        continue;
                    }
                    let choice = bound(noise >> 16, 60);
                    if choice < 25 {
                        v.put(xx, y + 1, zz, CARPET + BASE);
                    } else if choice < 50 {
                        v.put(xx, y + 1, zz, GRASS);
                    } else if v.index(xx, y + 2, zz).is_some() && v.at(xx, y + 2, zz) == 0 {
                        v.put(xx, y + 1, zz, TALL_LOWER);
                        v.put(xx, y + 2, zz, TALL_UPPER);
                    }
                }
            }
        }
        // Side moss on carpets beside the stem or a rise, and toppers over it.
        let wood = |c: u16| (LOG_Y..=HEART_CODE).contains(&c);
        for i in 0..v.data.len() {
            if v.data[i] != CARPET + BASE {
                continue;
            }
            let (xx, yy, zz) = v.pos(i);
            let (mut packed, mut topper) = (0u16, 0u16);
            let up_free = v.index(xx, yy + 1, zz).is_some() && v.at(xx, yy + 1, zz) == 0;
            for d in 0..4u16 {
                let (dx, dz) = match d {
                    0 => (0, -1),
                    1 => (1, 0),
                    2 => (0, 1),
                    _ => (-1, 0),
                };
                let ground = floors[col(xx + dx, zz + dz)];
                let support = yy <= ground || wood(v.at(xx + dx, yy, zz + dz));
                if support {
                    let mut side = 1;
                    let rise = yy + 1 <= ground || wood(v.at(xx + dx, yy + 1, zz + dz));
                    if up_free && rise && bound(mix(h.wrapping_add(i as u64).wrapping_add(d as u64)), 2) == 0 {
                        side = 2;
                        topper |= 1 << (d * 2);
                    }
                    packed |= side << (d * 2);
                }
            }
            v.data[i] = CARPET + BASE + packed;
            if topper != 0 {
                v.put(xx, yy + 1, zz, CARPET + topper);
            }
        }
        Some(Tree { x, z, voxels: v })
    }
}

impl Family for PaleGarden {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        near(chunk, RADIUS, |b| self.owns(b))
            && !self.local.get(&self.trees, chunk.min_x, chunk.min_z, |s| self.plan(s)).is_empty()
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let trees = self.local.get(&self.trees, column.chunk.min_x, column.chunk.min_z, |s| self.plan(s));
        for t in trees.iter() {
            if !t.footprint().contains(x, z) {
                continue;
            }
            let v = &t.voxels;
            let mut cells = Cells::new(out);
            let mut y = v.min_y;
            while y < v.min_y + v.height {
                let code = v.at(x, y, z);
                let next = v.at(x, y + 1, z);
                let (block, place) = match code {
                    LOG_Y => (PALE_OAK_LOG[1], Place::Soft),
                    LOG_X => (PALE_OAK_LOG[0], Place::Soft),
                    LOG_Z => (PALE_OAK_LOG[2], Place::Soft),
                    HEART_CODE => (HEART, Place::Soft),
                    MOSS => (HANGING_MOSS, Place::Soft),
                    TIP => (HANGING_TIP, Place::Soft),
                    GROUND => (MOSS_BLOCK, Place::Soil),
                    GRASS => (SHORT_GRASS, Place::Air),
                    TALL_LOWER if next == TALL_UPPER => {
                        cells.run(Run::pair(y, TALL_GRASS_LOWER, TALL_GRASS_UPPER, Place::Air));
                        y += 2;
                        continue;
                    }
                    c @ 16..=21 => (leaf(&PALE_OAK_LEAVES, c as i32 - 15), Place::Soft),
                    c if c >= CARPET && c & BASE != 0 => {
                        if next >= CARPET && next & BASE == 0 {
                            // A topping carpet needs its bottom carpet: both or neither.
                            cells.run(Run::air(y, y + 1, carpet(c)).capped(carpet(next)).whole());
                            y += 2;
                            continue;
                        }
                        (carpet(c), Place::Air)
                    }
                    _ => {
                        y += 1;
                        continue;
                    }
                };
                cells.put(y, block, place);
                y += 1;
            }
        }
    }
}
