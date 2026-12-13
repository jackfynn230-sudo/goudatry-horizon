//! Open land: sparse oaks and fancy oaks on the plains, fancy oaks and super
//! birches in meadows, the oak and birch mix of the flower forest and the
//! wooded badlands' oaks with leaf litter (Java `EpicOpenLandField` /
//! `EpicOpenLandNative`, revision `owned_open_land_r2k_1_flower_reservation_1_density01174`).
//!
//! - **Sites:** a 10-block grid with rooms of 5, 8 and 11; a site is viable
//!   when its biome's chance passes: plains (and sunflower plains) 8 in 100,
//!   meadow 2, flower forest 95, wooded badlands 70.
//! - **Kinds (of 1,000):** plains 333 fancy oaks, 13 fallen oaks, the rest oaks;
//!   meadow half fancy oaks, half super birches; flower forest 20 fallen birches,
//!   200 birches, 100 fancy oaks, the rest oaks; wooded badlands 13 fallen oaks,
//!   the rest oaks.
//! - **Shapes:** a voxel model 19 blocks square: a straight stem (oak 10-15
//!   tall, birch 12-17, fancy oak 15-23, super birch 18-27) under a crown of
//!   ragged disc layers (radius 1, 3, 4 (fancy 3) for three layers, 2, 1); a
//!   fancy oak adds four rising 2-3 block arms with their own crowns. Leaves
//!   never sit in the ground, stay in the footprint and are kept only within
//!   six steps of wood, at that distance. Every meadow tree, 5 plains trees in
//!   100 and 2 flower-forest trees in 100 carry a nest. Fallen trees: a stump,
//!   a 4-8 block log with two mushrooms, a vine on an oak stump.
//! - **Ground:** the 3x3 around the root in the same biome kind, dry and on
//!   its own soil; the footprint at most 12 uneven (fallen 1); the stem grows
//!   from the root to the highest ground's height.
//! - **Wooded badlands:** three columns in five within 4 of a standing oak get
//!   a leaf-litter pile.
//!
//! Left out: the nests' bees (block entities) and Java's village guard (the
//! village family isn't ported).


use super::super::biomes::{base_of, family, is_region, Family as Biome, MEADOW, PLAINS};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{
    bound, dry, join, leaf, near, sx, tree_soil, Cells, Local, Voxels, BEE_NEST, BIRCH_LEAVES, BIRCH_LOG, BROWN_MUSHROOM,
    LITTER, OAK_LEAVES, OAK_LOG, RED_MUSHROOM, VINE_EAST,
};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};

const ALL: [&str; 26] = join(&[
    &OAK_LOG,
    &BIRCH_LOG,
    &OAK_LEAVES,
    &BIRCH_LEAVES,
    &LITTER,
    &[BEE_NEST, VINE_EAST, RED_MUSHROOM, BROWN_MUSHROOM],
]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "open_land", blocks: BLOCKS, new: |w| Box::new(OpenLand::new(w)) };

const GRID: i32 = 10;
const SIDE: i32 = 19;
const RADIUS: i32 = 9;
/// A fancy oak's crown reaches 6, the longest fallen birch 9.
const REACH: i32 = 9;

/// Voxel codes: logs by axis, nest, vine, mushrooms, leaves 16..21 (distance
/// 1..6), litter 32..35 (facing), and the leaf marker before distances.
const LOG_Y: u16 = 1;
const LOG_X: u16 = 2;
const LOG_Z: u16 = 3;
const NEST: u16 = 4;
const VINE: u16 = 5;
const RED: u16 = 6;
const BROWN: u16 = 7;
const LEAF: u16 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Oak,
    FancyOak,
    Birch,
    SuperBirch,
    FallenOak,
    FallenBirch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Land {
    Plain,
    Meadow,
    Flower,
    Badlands,
}

impl Land {
    fn chance(self) -> i32 {
        match self {
            Land::Plain => 8,
            Land::Meadow => 2,
            Land::Flower => 95,
            Land::Badlands => 70,
        }
    }

    fn kind(self, h: u64) -> Kind {
        let choice = bound(h >> 32, 1000);
        match self {
            Land::Meadow => {
                if choice < 500 {
                    Kind::FancyOak
                } else {
                    Kind::SuperBirch
                }
            }
            Land::Plain => match choice {
                0..333 => Kind::FancyOak,
                333..346 => Kind::FallenOak,
                _ => Kind::Oak,
            },
            Land::Flower => match choice {
                0..20 => Kind::FallenBirch,
                20..220 => Kind::Birch,
                220..320 => Kind::FancyOak,
                _ => Kind::Oak,
            },
            Land::Badlands => {
                if choice < 13 {
                    Kind::FallenOak
                } else {
                    Kind::Oak
                }
            }
        }
    }
}

struct Tree {
    x: i32,
    z: i32,
    birch: bool,
    footprint: Footprint,
    voxels: Voxels,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        self.footprint
    }
}

pub struct OpenLand {
    world: World,
    sunflower: u16,
    flower: u16,
    badlands: u16,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl OpenLand {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4B4F_5045_4E4C, GRID, Spacing::new(5, 8, 11)); // "R2KOPENL"
        Self {
            world: world.clone(),
            sunflower: family(Biome::SunflowerPlains),
            flower: family(Biome::FlowerForest),
            badlands: family(Biome::WoodedBadlands),
            trees: Trees::new(grid, REACH, 4096),
            local: Local::new(),
        }
    }

    /// The biome's open-land kind (Java's four `trees_*` roots).
    fn land(&self, biome: u16) -> Option<Land> {
        let b = base_of(biome);
        if b == PLAINS || b == self.sunflower {
            Some(Land::Plain)
        } else if b == MEADOW {
            Some(Land::Meadow)
        } else if b == self.flower {
            Some(Land::Flower)
        } else if b == self.badlands {
            Some(Land::Badlands)
        } else {
            None
        }
    }

    fn viable(&self, s: &Site) -> bool {
        let b = super::biome(&self.world, s.x, s.z);
        tree_soil(b) && self.land(b).is_some_and(|f| bound(s.hash, 100) < f.chance())
    }

    fn plan(&self, s: &Site) -> Option<Tree> {
        if !self.viable(s) || !self.trees.grid.accept(s, |n| self.viable(n)) {
            return None;
        }
        let (x, z, h) = (s.x, s.z, s.hash);
        let root = probe(&self.world, x, z);
        let land = self.land(root.biome)?;
        let ground = |p: &Probe| self.land(p.biome) == Some(land) && tree_soil(p.biome) && dry(p);
        if !ground(&root) || bound(h, 100) >= land.chance() {
            return None;
        }
        let kind = land.kind(h);
        let fallen = matches!(kind, Kind::FallenOak | Kind::FallenBirch);
        let birch = matches!(kind, Kind::Birch | Kind::SuperBirch | Kind::FallenBirch);
        let along_x = h & 1 == 0;
        let length = if birch { 5 } else { 4 } + bound(h >> 42, 4);
        let radius = if kind == Kind::FancyOak { 6 } else { 4 };
        let footprint = if fallen {
            Footprint::new(
                x - 1,
                z - 1,
                if along_x { x + length + 1 } else { x + 1 },
                if along_x { z + 1 } else { z + length + 1 },
            )
        } else {
            Footprint::around(x, z, radius)
        };
        // Every footprint column's ground; the 3x3 core must be this land's soil.
        let (gx, gz) = (x - RADIUS, z - RADIUS);
        let mut floors = vec![i32::MIN; (SIDE * SIDE) as usize];
        let (mut low, mut high) = (root.floor, root.floor);
        for zz in footprint.min_z..=footprint.max_z {
            for xx in footprint.min_x..=footprint.max_x {
                let p = if (xx, zz) == (x, z) { root } else { probe(&self.world, xx, zz) };
                if (xx - x).abs() <= 1 && (zz - z).abs() <= 1 && !ground(&p) {
                    return None;
                }
                floors[((zz - gz) * SIDE + xx - gx) as usize] = p.floor;
                low = low.min(p.floor);
                high = high.max(p.floor);
            }
        }
        let floor_at = |xx: i32, zz: i32| floors[((zz - gz) * SIDE + xx - gx) as usize];
        if high - low > if fallen { 1 } else { 12 } {
            return None;
        }
        let nominal = match kind {
            Kind::FancyOak => 15 + bound(h >> 45, 9),
            Kind::SuperBirch => 18 + bound(h >> 45, 10),
            Kind::Birch => 12 + bound(h >> 45, 6),
            _ => 10 + bound(h >> 45, 6),
        };
        let top = if fallen { high + 3 } else { high + nominal + 3 };
        let stem_top = top - 3;
        let nest_y = stem_top - 6;
        let nest = !fallen
            && (land == Land::Meadow
                || (land == Land::Plain && bound(h >> 54, 100) < 5)
                || (land == Land::Flower && bound(h >> 54, 100) < 2));
        if top >= MAX_Y {
            return None;
        }
        let mut v = Voxels::new(gx, low, gz, SIDE, top - low);
        if fallen {
            for y in root.floor + 1..high + 3 {
                v.put(x, y, z, LOG_Y);
            }
            for step in 0..length {
                let (xx, zz) = (x + if along_x { step + 2 } else { 0 }, z + if along_x { 0 } else { step + 2 });
                v.put(xx, high + 1, zz, if along_x { LOG_X } else { LOG_Z });
                if step == 1 || step == length - 2 {
                    v.put(xx, high + 2, zz, if step == 1 { RED } else { BROWN });
                }
            }
            if !birch {
                v.put(x - 1, high + 1, z, VINE);
            }
        } else {
            for y in root.floor + 1..stem_top {
                v.put(x, y, z, LOG_Y);
            }
            let mut crowns = vec![(x, stem_top, z)];
            if kind == Kind::FancyOak {
                for d in 0..4u64 {
                    let (dx, dz) = match d {
                        0 => (1, 0),
                        1 => (0, 1),
                        2 => (-1, 0),
                        _ => (0, -1),
                    };
                    let arm = 2 + bound(mix(h.wrapping_add(d)), 2);
                    let fork = stem_top - 4;
                    for step in 1..=arm {
                        v.put(x + dx * step, fork + step - 1, z + dz * step, if dx == 0 { LOG_Z } else { LOG_X });
                        v.put(x + dx * step, fork + step, z + dz * step, LOG_Y);
                    }
                    crowns.push((x + dx * arm, stem_top - 1, z + dz * arm));
                }
            }
            for &(cx, cy, cz) in &crowns {
                for dy in -4..=2 {
                    let r = match dy {
                        -4 => 1,
                        -3 => 3,
                        1 => 2,
                        2 => 1,
                        _ => {
                            if kind == Kind::FancyOak {
                                3
                            } else {
                                4
                            }
                        }
                    };
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx * dx + dz * dz > r * r + 1 {
                                continue;
                            }
                            let (xx, yy, zz) = (cx + dx, cy + dy, cz + dz);
                            if !footprint.contains(xx, zz) || v.index(xx, yy, zz).is_none() || v.at(xx, yy, zz) != 0 {
                                continue;
                            }
                            if yy <= floor_at(xx, zz) {
                                continue;
                            }
                            let draw = h ^ ((xx as i64) << 32) as u64 ^ sx(zz) ^ sx(yy);
                            if bound(mix(draw), 20) != 0 {
                                v.put(xx, yy, zz, LEAF);
                            }
                        }
                    }
                }
            }
            if nest {
                v.put(x + 1, nest_y, z, NEST);
            }
            v.grow(|c| (LOG_Y..=LOG_Z).contains(&c), LEAF, |d| 15 + d as u16);
            if land == Land::Badlands {
                for dx in -4..=4 {
                    for dz in -4..=4 {
                        if (dx == 0 && dz == 0) || dx * dx + dz * dz > 17 {
                            continue;
                        }
                        let (xx, zz) = (x + dx, z + dz);
                        let y = floor_at(xx, zz) + 1;
                        let noise = mix(h ^ ((xx as i64) << 32) as u64 ^ sx(zz));
                        if v.index(xx, y, zz).is_some() && v.at(xx, y, zz) == 0 && bound(noise, 5) < 3 {
                            v.put(xx, y, zz, 32 + bound(noise >> 12, 4) as u16);
                        }
                    }
                }
            }
        }
        Some(Tree { x, z, birch, footprint, voxels: v })
    }
}

impl Family for OpenLand {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        near(chunk, REACH, |b| self.land(b).is_some())
            && !self.local.get(&self.trees, chunk.min_x, chunk.min_z, |s| self.plan(s)).is_empty()
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        let trees = self.local.get(&self.trees, column.chunk.min_x, column.chunk.min_z, |s| self.plan(s));
        for t in trees.iter() {
            if !t.footprint.contains(x, z) {
                continue;
            }
            let (log, leaves) = if t.birch { (&BIRCH_LOG, &BIRCH_LEAVES) } else { (&OAK_LOG, &OAK_LEAVES) };
            let v = &t.voxels;
            let mut cells = Cells::new(out);
            for y in v.min_y..v.min_y + v.height {
                let (block, place) = match v.at(x, y, z) {
                    0 => continue,
                    LOG_Y => (log[1], Place::Soft),
                    LOG_X => (log[0], Place::Soft),
                    LOG_Z => (log[2], Place::Soft),
                    NEST => (BEE_NEST, Place::Soft),
                    VINE => (VINE_EAST, Place::Air),
                    RED => (RED_MUSHROOM, Place::Air),
                    BROWN => (BROWN_MUSHROOM, Place::Air),
                    c @ 16..=21 => (leaf(leaves, c as i32 - 15), Place::Soft),
                    c @ 32..=35 => (LITTER[(c - 32) as usize], Place::Air),
                    _ => continue,
                };
                cells.put(y, block, place);
            }
        }
    }
}
