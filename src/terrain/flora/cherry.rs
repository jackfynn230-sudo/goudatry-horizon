//! Cherry: spreading cherry trees with hanging foliage and bee nests in the
//! cherry grove (Java `EpicCherryField` / `EpicCherryNative`, revision
//! `owned_cherry_r2h_1_petal_reservation_1_density01173`).
//!
//! - **Sites:** a 13-block grid, 92 sites in 100 viable, rooms of 7, 11 and 16.
//! - **Shape:** a trunk 12-18 nominal blocks (it splits at least 5 over the
//!   highest ground under the crown) that forks two ways (opposite arms) or
//!   spreads three ways; each arm climbs 2-4 blocks out and up as a stair of
//!   horizontal and upright logs and ends in a crown: ragged discs of radius 2,
//!   4, 4, 4, 3, 1 over five layers, a quarter of the outer ring left open.
//!   Around each crown, one leaf in six of the ring 3-4 out trails one or two
//!   hanging leaves below. Leaves never sit in the ground and are kept within
//!   six steps of wood, at that distance. One tree in 20 has a nest.
//! - **Ground:** the 3x3 around the trunk in the grove on its own soil, dry;
//!   the whole 17x17 crown footprint at most 18 uneven.
//!
//! Left out: the nests' bees (block entities) and Java's petal reservations
//! (a guard on vanilla's petals; the ground-cover family owns petals here).


use super::super::biomes::{base_of, family, is_region, Family as Biome};
use super::super::geography::MAX_Y;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{bound, dry, join, leaf, near, sx, tree_soil, Cells, Local, Voxels, BEE_NEST, CHERRY_LEAVES, CHERRY_LOG};
use super::sites::Probe;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};

const ALL: [&str; 10] = join(&[&CHERRY_LOG, &CHERRY_LEAVES, &[BEE_NEST]]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "cherry", blocks: BLOCKS, new: |w| Box::new(Cherry::new(w)) };

const GRID: i32 = 13;
const RADIUS: i32 = 8;
const SIDE: i32 = 17;

const LOG_Y: u16 = 1;
const LOG_X: u16 = 2;
const LOG_Z: u16 = 3;
const NEST: u16 = 4;
const LEAF: u16 = 64;

struct Tree {
    x: i32,
    z: i32,
    /// The root column's top block.
    floor: i32,
    voxels: Voxels,
}

impl Footprinted for Tree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, RADIUS)
    }
}

pub struct Cherry {
    world: World,
    grove: u16,
    trees: Trees<Tree>,
    local: Local<Tree>,
}

impl Cherry {
    pub fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, 0x5232_4843_4845_5252, GRID, Spacing::new(7, 11, 16)); // "R2HCHERR"
        Self {
            world: world.clone(),
            grove: family(Biome::CherryGrove),
            trees: Trees::new(grid, RADIUS, 4096),
            local: Local::new(),
        }
    }

    fn owns(&self, biome: u16) -> bool {
        base_of(biome) == self.grove
    }

    fn ground(&self, p: &Probe) -> bool {
        self.owns(p.biome) && tree_soil(p.biome) && dry(p)
    }

    fn viable(&self, s: &Site) -> bool {
        if bound(s.hash, 100) >= 92 {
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
        if !self.ground(&root) {
            return None;
        }
        let (min_x, min_z) = (x - RADIUS, z - RADIUS);
        let mut soils = vec![0; (SIDE * SIDE) as usize];
        let (mut low, mut high) = (root.floor, root.floor);
        for dx in -RADIUS..=RADIUS {
            for dz in -RADIUS..=RADIUS {
                let p = if dx == 0 && dz == 0 { root } else { probe(&self.world, x + dx, z + dz) };
                if dx.abs() <= 1 && dz.abs() <= 1 && !self.ground(&p) {
                    return None;
                }
                soils[((dz + RADIUS) * SIDE + dx + RADIUS) as usize] = p.floor;
                low = low.min(p.floor);
                high = high.max(p.floor);
            }
        }
        if high - low > 18 || high + 24 >= MAX_Y {
            return None;
        }
        let soil = |xx: i32, zz: i32| soils[((zz - min_z) * SIDE + xx - min_x) as usize];
        let floor = root.floor;
        let nominal = 12 + bound(h >> 32, 7);
        let split = (floor + nominal - 6).max(high + 5);
        let nest_y = (floor + 4).max(high + 3);
        let forked = h & 1 == 0;
        let direction = bound(h >> 41, 4);
        let nest = bound(h >> 48, 20) == 0;

        // Logs first (the first log at a position keeps its axis), then crowns.
        let arms: Vec<i32> = if forked {
            vec![direction, (direction + 2) & 3]
        } else {
            vec![direction, (direction + 1) & 3, (direction + 3) & 3]
        };
        let mut logs: Vec<(i32, i32, i32, u16)> = Vec::new();
        let put = |logs: &mut Vec<(i32, i32, i32, u16)>, x: i32, y: i32, z: i32, c: u16| {
            if !logs.iter().any(|&(lx, ly, lz, _)| (lx, ly, lz) == (x, y, z)) {
                logs.push((x, y, z, c));
            }
        };
        for y in floor + 1..=split {
            put(&mut logs, x, y, z, LOG_Y);
        }
        let mut crowns = Vec::with_capacity(3);
        for (arm, &d) in arms.iter().enumerate() {
            let (dx, dz) = match d {
                0 => (1, 0),
                1 => (0, 1),
                2 => (-1, 0),
                _ => (0, -1),
            };
            let length = 2 + bound(mix(h.wrapping_add((arm as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))), 3);
            for step in 1..=length {
                let (xx, zz) = (x + dx * step, z + dz * step);
                put(&mut logs, xx, split + step - 1, zz, if dx == 0 { LOG_Z } else { LOG_X });
                put(&mut logs, xx, split + step, zz, LOG_Y);
            }
            crowns.push((x + dx * length, split + length + 1, z + dz * length));
        }
        let top = crowns.iter().map(|c| c.1 + 3).max().unwrap_or(floor + 3);
        let min_y = floor + 1;
        let mut v = Voxels::new(min_x, min_y, min_z, SIDE, top - min_y);
        for &(lx, ly, lz, c) in &logs {
            v.put(lx, ly, lz, c);
        }
        for &(cx, cy, cz) in &crowns {
            for yy in -2..=2 {
                let radius = match yy {
                    -2 => 2,
                    -1 | 0 => 4,
                    1 => 3,
                    _ => 1,
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        let squared = dx * dx + dz * dz;
                        if squared > radius * radius + 1 {
                            continue;
                        }
                        let (xx, zz, y) = (cx + dx, cz + dz, cy + yy);
                        let noise = mix(h ^ ((xx as i64) << 32) as u64 ^ sx(zz) ^ sx(y).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                        if squared > (radius - 1) * (radius - 1) && bound(noise, 4) == 0 {
                            continue;
                        }
                        if v.index(xx, y, zz).is_none() || y <= soil(xx, zz) {
                            continue;
                        }
                        if v.at(xx, y, zz) == 0 {
                            v.put(xx, y, zz, LEAF);
                        }
                    }
                }
            }
        }
        // Hanging foliage under the crown's outer ring.
        for &(cx, cy, cz) in &crowns {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let squared = dx * dx + dz * dz;
                    if !(9..=17).contains(&squared) {
                        continue;
                    }
                    let (xx, zz, y) = (cx + dx, cz + dz, cy - 1);
                    let noise = mix(h ^ ((xx as i64) << 32) as u64 ^ sx(zz) ^ 0x48_414E_4749_4E47);
                    if v.index(xx, y, zz).is_none() || v.at(xx, y, zz) != LEAF || bound(noise, 6) != 0 {
                        continue;
                    }
                    let length = if bound(noise >> 12, 3) == 0 { 2 } else { 1 };
                    for step in 1..=length {
                        if v.index(xx, y - step, zz).is_some() && y - step > soil(xx, zz) && v.at(xx, y - step, zz) == 0 {
                            v.put(xx, y - step, zz, LEAF);
                        }
                    }
                }
            }
        }
        if nest && v.index(x + 1, nest_y, z).is_some() {
            v.put(x + 1, nest_y, z, NEST);
        }
        v.grow(|c| (LOG_Y..=LOG_Z).contains(&c), LEAF, |d| 15 + d as u16);
        Some(Tree { x, z, floor, voxels: v })
    }
}

impl Family for Cherry {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        near(chunk, RADIUS, |b| self.owns(b))
            && !self.local.get(&self.trees, chunk.min_x, chunk.min_z, |s| self.plan(s)).is_empty()
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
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
            for y in (floor + 1).max(t.floor + 1)..v.min_y + v.height {
                let block = match v.at(x, y, z) {
                    LOG_Y => CHERRY_LOG[1],
                    LOG_X => CHERRY_LOG[0],
                    LOG_Z => CHERRY_LOG[2],
                    NEST => BEE_NEST,
                    c @ 16..=21 => leaf(&CHERRY_LEAVES, c as i32 - 15),
                    _ => continue,
                };
                cells.put(y, block, Place::Soft);
            }
        }
    }
}
