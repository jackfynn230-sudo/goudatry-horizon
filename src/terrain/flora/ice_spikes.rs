//! Ice spikes and packed-ice disks in the ice spikes biome: Java
//! `EpicIceSpikeField/Native` and `EpicIcePatchField/Native`, which own
//! vanilla's `ice_spike` and `ice_patch` (strip both).
//!
//! Each chunk is its own plan, so nothing crosses a chunk line:
//!
//! - **Spikes**: three tries per chunk (vanilla's count 3), each at a column 3
//!   to 12 blocks into the chunk on dry `ice_spikes` ground (its own snow, not
//!   a cliff, scree, bank or riverside variant), not already under a spike.
//!   Vanilla's `SpikeFeature` shape: 7 to 10 blocks tall from 0 to 3 blocks
//!   over the ground, up to 3 wide, mirrored below its base where it is wider
//!   than one, and one in 60 of the wider ones a tall spire lifted 10 to 39
//!   blocks higher; its root, up to 3 by 3, runs down through snow and soil.
//!   A spike stands only whole: every column it touches must be dry
//!   `ice_spikes` ground within 3 blocks of the root's height.
//! - **Disks**: two tries per chunk, radius 2 or 3, each column of the disk
//!   on such ground: its top two blocks (vanilla's `half_height` 1 around the
//!   surface) turn to packed ice, but where a spike already is.
//!
//! The Java model of the ground decides the shapes: air over the top block,
//! three blocks of the column's bed, then rock. A spike's body may replace
//! air and the snow or soil bed (vanilla's `#ice_spike_replaceable`); a bed of
//! rock, sand or gravel (or water) stops it. In the world, parts under the
//! ground replace only soil and snow, and parts over it only air, plants and
//! leaves.


use std::collections::HashSet;

use super::giants::per_chunk;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Run};
use super::super::biomes::{family, ground_of, Family as Biome, Ground};
use super::super::geography::{y, MAX_Y, MIN_Y};
use super::super::noise::mix;
use super::super::ocean::arctic::jrandom::JavaRandom;
use super::super::World;

const PACKED_ICE: &str = "minecraft:packed_ice";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[PACKED_ICE];

pub const ENTRY: Entry = Entry { name: "ice_spikes", blocks: BLOCKS, new: |w| Box::new(IceSpikes::new(w)) };

const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;
/// Tag of the per-chunk memo ("ICESPIKC").
const TAG: u64 = 0x4943_4553_5049_4B43;

/// The Java model of one column's ground.
#[derive(Clone, Copy, Debug)]
struct Col {
    floor: i32,
    /// Dry `ice_spikes` ground with its own snow bed: the family's ground.
    owns: bool,
    bed: Bed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bed {
    /// Snow block (the ice spikes bed).
    Snow,
    /// Grass, dirt, podzol, mud or moss: replaceable soil.
    Soil,
    /// Rock, sand, gravel or a wet bed: holds a spike back.
    Other,
}

/// What the Java model says a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Air,
    Bed(Bed),
    Stone,
    PackedIce,
}

impl Block {
    /// `#ice_spike_replaceable`, or air.
    fn replaceable(self) -> bool {
        matches!(self, Block::Air | Block::Bed(Bed::Snow) | Block::Bed(Bed::Soil))
    }
}

/// Java `nativeBase`: air over the floor, the bed three deep, then rock.
fn native_base(c: &Col, y: i32) -> Block {
    if y > c.floor {
        Block::Air
    } else if y >= c.floor - 2 {
        Block::Bed(c.bed)
    } else {
        Block::Stone
    }
}

/// The chunk's columns, sampled as needed.
struct Cols<'a> {
    world: &'a World,
    x0: i32,
    z0: i32,
    cols: Vec<Option<Col>>,
}

impl<'a> Cols<'a> {
    fn new(world: &'a World, x0: i32, z0: i32) -> Self {
        Self { world, x0, z0, cols: vec![None; 256] }
    }

    fn get(&mut self, x: i32, z: i32) -> Col {
        let (dx, dz) = (x - self.x0, z - self.z0);
        let i = ((0..16).contains(&dx) && (0..16).contains(&dz)).then_some((dx + 16 * dz) as usize);
        if let Some(c) = i.and_then(|i| self.cols[i]) {
            return c;
        }
        let p = probe(self.world, x, z);
        let dry = !p.sample.ocean() && !p.wet;
        let owns = dry && p.biome == family(Biome::IceSpikes);
        let bed = if owns {
            Bed::Snow
        } else if dry && matches!(ground_of(p.biome), None | Some(Ground::Riverside)) {
            Bed::Soil
        } else {
            Bed::Other
        };
        let c = Col { floor: p.floor, owns, bed };
        if let Some(i) = i {
            self.cols[i] = Some(c);
        }
        c
    }

    /// Java `state`: packed ice where `occupied` holds the cell, else the model.
    fn state(&mut self, x: i32, y: i32, z: i32, occupied: &HashSet<(i32, i32, i32)>) -> Block {
        if occupied.contains(&(x, y, z)) {
            return Block::PackedIce;
        }
        let c = self.get(x, z);
        native_base(&c, y)
    }
}

/// An insertion-ordered set of cells (Java's `LinkedHashSet`).
#[derive(Default)]
struct Cells {
    list: Vec<(i32, i32, i32)>,
    seen: HashSet<(i32, i32, i32)>,
}

impl Cells {
    fn add(&mut self, v: (i32, i32, i32)) {
        if self.seen.insert(v) {
            self.list.push(v);
        }
    }
}

/// The chunk's packed-ice cells, column by column: `(local column, y)`,
/// sorted.
struct Plan {
    cells: Vec<(u8, i32)>,
}

pub struct IceSpikes {
    world: World,
}

impl IceSpikes {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone() }
    }

    fn random(&self, salt: u64, cx: i32, cz: i32, attempt: u64) -> JavaRandom {
        JavaRandom::new(mix(
            self.world.seed
                ^ salt
                ^ mix((cx as i64 as u64).wrapping_mul(PHI))
                ^ mix((cz as i64 as u64).wrapping_mul(MUL))
                ^ attempt,
        ) as i64)
    }

    /// The spikes and disks of chunk (cx, cz).
    fn plan(&self, cx: i32, cz: i32) -> Plan {
        let (bx, bz) = (cx as i64 * 16, cz as i64 * 16);
        if bx < i32::MIN as i64 + 16 || bx > i32::MAX as i64 - 32 || bz < i32::MIN as i64 + 16 || bz > i32::MAX as i64 - 32 {
            return Plan { cells: Vec::new() };
        }
        let (bx, bz) = (bx as i32, bz as i32);
        let mut cols = Cols::new(&self.world, bx, bz);
        let mut occupied: HashSet<(i32, i32, i32)> = HashSet::new();
        let blocked = |occupied: &HashSet<(i32, i32, i32)>, x: i32, z: i32, floor: i32| {
            occupied.iter().any(|&(vx, vy, vz)| vx == x && vz == z && vy >= floor)
        };

        // Spikes (Java `EpicIceSpikeField.create`, vanilla `SpikeFeature`).
        for attempt in 0..3u64 {
            let mut r = self.random(0x4943_4553_5049_4B45, cx, cz, attempt); // "ICESPIKE"
            let x = bx + 3 + r.next_int(10);
            let z = bz + 3 + r.next_int(10);
            let root = cols.get(x, z);
            if !root.owns || blocked(&occupied, x, z, root.floor) {
                continue;
            }
            let mut origin = root.floor + r.next_int(4);
            let height = 7 + r.next_int(4);
            let width = height / 4 + r.next_int(2);
            if width > 1 && r.next_int(60) == 0 {
                origin += 10 + r.next_int(30);
            }
            if origin + height >= MAX_Y {
                continue;
            }
            let mut voxels = Cells::default();
            for dy in 0..height {
                let scale = (1.0f32 - dy as f32 / height as f32) * width as f32;
                let extent = scale.ceil() as i32;
                for dx in -extent..=extent {
                    for dz in -extent..=extent {
                        let xx = dx.abs() as f32 - 0.25;
                        let zz = dz.abs() as f32 - 0.25;
                        let inside = (dx == 0 && dz == 0) || xx * xx + zz * zz <= scale * scale;
                        if !inside {
                            continue;
                        }
                        let edge = dx == -extent || dx == extent || dz == -extent || dz == extent;
                        if edge && r.next_float() > 0.75 {
                            continue;
                        }
                        if cols.state(x + dx, origin + dy, z + dz, &occupied).replaceable() {
                            voxels.add((x + dx, origin + dy, z + dz));
                        }
                        if dy != 0 && extent > 1 && cols.state(x + dx, origin - dy, z + dz, &occupied).replaceable() {
                            voxels.add((x + dx, origin - dy, z + dz));
                        }
                    }
                }
            }
            // The root, down through the bed: vanilla's `y > 50`, an absolute
            // height (46 under the old sea), so old Y 50 in the raised world.
            let mut generated: HashSet<(i32, i32, i32)> = occupied.clone();
            generated.extend(voxels.list.iter().copied());
            let pw = (width - 1).clamp(0, 1);
            let y_floor = y(50);
            for dx in -pw..=pw {
                for dz in -pw..=pw {
                    let mut y = origin - 1;
                    let mut run = if dx.abs() == 1 && dz.abs() == 1 { r.next_int(5) } else { 50 };
                    while y > y_floor {
                        let s = cols.state(x + dx, y, z + dz, &generated);
                        if !s.replaceable() && s != Block::PackedIce {
                            break;
                        }
                        voxels.add((x + dx, y, z + dz));
                        generated.insert((x + dx, y, z + dz));
                        y -= 1;
                        run -= 1;
                        if run <= 0 {
                            y -= r.next_int(5) + 1;
                            run = r.next_int(5);
                        }
                    }
                }
            }
            let clear = voxels.list.iter().all(|&(vx, vy, vz)| {
                let c = cols.get(vx, vz);
                c.owns && (c.floor - root.floor).abs() <= 3 && vy > MIN_Y
            });
            if clear && !voxels.list.is_empty() {
                occupied.extend(voxels.list);
            }
        }

        // Disks (Java `EpicIcePatchField.create`, vanilla `DiskFeature`).
        for attempt in 0..2u64 {
            let mut r = self.random(0x4943_4550_4154_4348, cx, cz, attempt); // "ICEPATCH"
            let x = bx + 3 + r.next_int(10);
            let z = bz + 3 + r.next_int(10);
            let root = cols.get(x, z);
            if !root.owns || blocked(&occupied, x, z, root.floor) {
                continue;
            }
            let radius = 2 + r.next_int(2);
            let mut voxels = Vec::new();
            let mut compatible = true;
            'disk: for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx * dx + dz * dz > radius * radius {
                        continue;
                    }
                    let c = cols.get(x + dx, z + dz);
                    if !c.owns {
                        compatible = false;
                        break 'disk;
                    }
                    for y in (root.floor - 1..=root.floor + 1).rev() {
                        let v = (x + dx, y, z + dz);
                        // Vanilla's disk targets: soil, snow and ice.
                        if !occupied.contains(&v) && matches!(native_base(&c, y), Block::Bed(Bed::Snow | Bed::Soil)) {
                            voxels.push(v);
                        }
                    }
                }
            }
            if compatible && !voxels.is_empty() {
                occupied.extend(voxels);
            }
        }

        let mut packed: Vec<(u8, i32)> =
            occupied.into_iter().map(|(x, y, z)| (((x - bx) + 16 * (z - bz)) as u8, y)).collect();
        packed.sort_unstable();
        packed.dedup();
        Plan { cells: packed }
    }
}

impl Family for IceSpikes {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        let spikes = family(Biome::IceSpikes);
        chunk.any_biome(|b| b == spikes)
    }

    fn details(&self, x: i32, z: i32, floor: i32, _column: &ColumnInfo, out: &mut Vec<Run>) {
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let plan = per_chunk(TAG, self.world.seed, (cx * 16, cz * 16), || self.plan(cx, cz));
        let local = ((x - cx * 16) + 16 * (z - cz * 16)) as u8;
        let start = plan.cells.partition_point(|&(c, _)| c < local);
        let column = plan.cells[start..].iter().take_while(|&&(c, _)| c == local).map(|&(_, y)| y);
        // Contiguous runs, split at the ground: soil and snow below, air and plants above.
        let mut run: Option<(i32, i32)> = None;
        let flush = |r: (i32, i32), out: &mut Vec<Run>| {
            let (lo, hi) = r;
            if lo <= floor {
                out.push(Run::soil(lo, hi.min(floor), PACKED_ICE));
            }
            if hi > floor {
                out.push(Run::soft(lo.max(floor + 1), hi, PACKED_ICE));
            }
        };
        for y in column {
            run = match run {
                Some((lo, hi)) if y == hi + 1 => Some((lo, y)),
                Some(r) => {
                    flush(r, out);
                    Some((y, y))
                }
                None => Some((y, y)),
            };
        }
        if let Some(r) = run {
            flush(r, out);
        }
    }
}
