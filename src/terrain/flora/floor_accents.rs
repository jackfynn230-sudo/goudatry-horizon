//! Sea-floor habitat mosaics by depth and temperature: Java
//! `EpicOceanFloorAccents` (placed by `EpicTerrainEcologyNative`).
//!
//! **Floors.** A column qualifies when it is open sea (no waterfall curtain)
//! 5 to 160 blocks deep, outside the regions, on a plain bed: sand, gravel,
//! stone, clay, andesite or deepslate. The bed is the surface rules' (sand,
//! gravel or clay in every sea) unless the sea's own `details` lay another
//! (`ocean::Ocean`: the geology's tuff, mud, basalt, blackstone and soul soil
//! keep the accents off; the atolls' calcite rims too).
//!
//! **Patches.** Each chunk has 16 candidate columns, one per 4x4 block, 52% of
//! them, in the block's middle 2x2. Each takes the first that fits of:
//!
//! - a *kelp column* in temperate seas (not frozen, under 0.65), 9 to 64 deep,
//!   in a kelp bed patch (40-block grid, 15-block ellipses), 72%: kelp 3 to 10
//!   tall (at most its depth less 3), a fully grown head (age 25) on top;
//! - a *seagrass meadow* tuft in any sea but the frozen ones, up to 38 deep, in
//!   the same patches, 75%;
//! - else *open seabed*, 18%: one block of rubble, tuff on deepslate, andesite
//!   elsewhere (*polar seabed* in frozen seas, *shelf rubble* elsewhere).
//!
//! Each only where the four side neighbours qualify too and their floors are
//! within 2 blocks.
//!
//! **Reef knolls.** 24% of chunks have a candidate reef in their middle 6x6:
//! warm sea (0.65 and up, not frozen) 6 to 42 deep, in a reef patch (64-block
//! grid, 24-block ellipses). One coral colour, in one of three forms over a
//! disc of radius 2 (its corners a third ragged): a *dome* 3 high in the middle,
//! a *ridge* 3 high along x, or *rubble* 1 to 3 high at random. Every column
//! of it must qualify with its floor within 1 of the centre's and keep 2 water
//! blocks over the coral, or there is no reef; nor where it would share a
//! column with a patch.
//!
//! **Placement.** Every scene stays inside its chunk (Java's `finish`) and is
//! memoised per chunk. Each column's part is a whole run into water sources
//! only. Java placed a scene all or nothing across its columns; here a reef is
//! whole per column (the engine writes columns separately), which only differs
//! where something else already stands in the water.


use std::sync::Arc;

use super::super::biomes::is_region;
use super::super::fmath::Portable;
use super::super::geography::{MAX_Y, MIN_Y};
use super::super::landforms::{Band, Features};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::ocean::Ocean;
use super::super::World;
use super::sea::{depth, frozen, open_sea, sea, shore};
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Run};

const KELP_PLANT: &str = "minecraft:kelp_plant";
const KELP_HEAD: &str = "minecraft:kelp[age=25]";
const SEAGRASS: &str = "minecraft:seagrass";
const ANDESITE: &str = "minecraft:andesite";
const TUFF: &str = "minecraft:tuff";
/// The reef colours, in Java's order.
const PALETTE: [&str; 5] = [
    "minecraft:brain_coral_block",
    "minecraft:tube_coral_block",
    "minecraft:bubble_coral_block",
    "minecraft:fire_coral_block",
    "minecraft:horn_coral_block",
];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] =
    &[KELP_PLANT, KELP_HEAD, SEAGRASS, ANDESITE, TUFF, PALETTE[0], PALETTE[1], PALETTE[2], PALETTE[3], PALETTE[4]];

pub const ENTRY: Entry = Entry { name: "ocean_floor_accents", blocks: BLOCKS, new: |w| Box::new(FloorAccents::new(w)) };

/// The beds a scene may stand on (Java `FLOOR`).
const FLOOR: &[&str] = &[
    "minecraft:sand",
    "minecraft:gravel",
    "minecraft:stone",
    "minecraft:clay",
    "minecraft:andesite",
    "minecraft:deepslate",
];
/// The surface rules' sea beds are all sand, gravel or clay.
const PLAIN_BED: &str = "minecraft:sand";
const DEEPSLATE: &str = "minecraft:deepslate";

const CANDIDATES: u64 = 0x4F43_4541_4E31_3932; // "OCEAN192"
const REEFS: u64 = 0x5245_4546_4B4E_4F4C; // "REEFKNOL"
const KELP_BEDS: u64 = 0x4B45_4C50_4245_4453; // "KELPBEDS"
const REEF_RING: u64 = 0x5245_4546_5249_4E47; // "REEFRING"

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Java's `n`: `Long.remainderUnsigned(h, n)`.
#[inline]
fn n(h: u64, bound: u32) -> i32 {
    (h % bound as u64) as i32
}

/// Java's `mix(v * k)` on a long.
#[inline]
fn mixed(v: i32, k: i64) -> u64 {
    mix((v as i64).wrapping_mul(k) as u64)
}

/// One column of a scene: `block` from `from` to `to`, `cap` on top.
#[derive(Clone, Copy, Debug)]
struct Accent {
    x: i32,
    z: i32,
    from: i32,
    to: i32,
    block: &'static str,
    cap: Option<&'static str>,
}

/// A qualifying sea-floor column (Java `eligible`).
#[derive(Clone, Copy, Debug)]
struct Spot {
    floor: i32,
    depth: i32,
    biome: u16,
    bed: &'static str,
}

pub struct FloorAccents {
    world: World,
    ocean: Ocean,
    scenes: Memo<(i32, i32), Arc<[Accent]>>,
}

impl FloorAccents {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), ocean: Ocean::new(world.seed, world.geography), scenes: Memo::new(1024) }
    }

    /// The bed of a probed column: the sea's own `details` band over its floor,
    /// else the surface rules'.
    fn bed(&self, x: i32, z: i32, floor: i32) -> &'static str {
        let mut bands: Vec<Band> = Vec::new();
        self.ocean.details(x, z, floor, &mut bands);
        bands
            .iter()
            .rev()
            .find(|b| b.from.min(b.to) <= floor && floor <= b.from.max(b.to))
            .map_or(PLAIN_BED, |b| b.block)
    }

    /// Column (x, z) if it qualifies (Java `eligible`).
    fn spot(&self, x: i32, z: i32) -> Option<Spot> {
        let p = probe(&self.world, x, z);
        if is_region(p.biome) || !open_sea(&p) {
            return None;
        }
        let depth = depth(&p)?;
        if !(5..=160).contains(&depth) {
            return None;
        }
        let bed = self.bed(x, z, p.floor);
        FLOOR.contains(&bed).then_some(Spot { floor: p.floor, depth, biome: p.biome, bed })
    }

    /// Java `gentle`: the four side neighbours qualify, their floors within 2.
    fn gentle(&self, x: i32, z: i32, floor: i32) -> bool {
        SIDES.iter().all(|&(dx, dz)| self.spot(x + dx, z + dz).is_some_and(|s| (s.floor - floor).abs() <= 2))
    }

    /// Java `Context.patch`: (x, z) lies in one of the irregular ellipses of a
    /// `grid` lattice (`radius` along x, 70% of it along z).
    fn patch(&self, x: i32, z: i32, salt: u64, grid: i32, radius: i32) -> bool {
        let (gx, gz) = (x.div_euclid(grid), z.div_euclid(grid));
        for dx in -1..=1 {
            for dz in -1..=1 {
                let h = mix(self.world.seed ^ salt ^ mixed(gx + dx, 71_933) ^ mixed(gz + dz, 39_317));
                let px = (gx + dx) * grid + n(h, grid as u32);
                let pz = (gz + dz) * grid + n(mix(h), grid as u32);
                let a = (x - px) as f64 / radius as f64;
                let b = (z - pz) as f64 / (radius as f64 * 0.7);
                if a * a + b * b < 0.85 + 0.14 * ((x + z) as f64 * 0.31 + (h & 31) as f64).psin() {
                    return true;
                }
            }
        }
        false
    }

    /// The scenes of chunk (cx, cz), column by column. Memoised.
    fn scenes(&self, cx: i32, cz: i32) -> Arc<[Accent]> {
        self.scenes.get_or_compute((cx, cz), || self.build(cx, cz).into())
    }

    /// Java `scenes(cx, cz)`.
    fn build(&self, cx: i32, cz: i32) -> Vec<Accent> {
        let mut out = Vec::new();
        if (cx as i64 * 16).abs() >= 29_999_920 || (cz as i64 * 16).abs() >= 29_999_920 {
            return out;
        }
        let (bx, bz) = (cx * 16, cz * 16);
        let seed = self.world.seed;
        for a in 0..4 {
            for b in 0..4 {
                let h = mix(seed ^ CANDIDATES ^ mixed(cx * 4 + a, 73_856_093) ^ mixed(cz * 4 + b, 19_349_663));
                if n(h, 100) >= 52 {
                    continue;
                }
                let x = bx + a * 4 + 1 + n(mix(h ^ 11), 2);
                let z = bz + b * 4 + 1 + n(mix(h ^ 23), 2);
                let roll = n(h >> 17, 100);
                let patch = self.patch(x, z, KELP_BEDS, 40, 15);
                // No scene can pass these draws, whatever the floor: skip the probes.
                if roll >= 75 || (!patch && roll >= 18) {
                    continue;
                }
                let Some(c) = self.spot(x, z) else { continue };
                let cold = frozen(c.biome);
                let warm = !cold && self.world.climate.temperature(x as f64, z as f64) >= 0.65;
                let (block, cap, height) = if !cold && !warm && (9..=64).contains(&c.depth) && patch && roll < 72 {
                    let height = (c.depth - 3).min(3 + n(mix(h ^ 53), 8));
                    (if height > 1 { KELP_PLANT } else { KELP_HEAD }, (height > 1).then_some(KELP_HEAD), height)
                } else if !cold && c.depth <= 38 && patch && roll < 75 {
                    (SEAGRASS, None, 1)
                } else if roll < 18 {
                    (if c.bed == DEEPSLATE { TUFF } else { ANDESITE }, None, 1)
                } else {
                    continue;
                };
                if !self.gentle(x, z, c.floor) || !fits(c.floor, height) {
                    continue;
                }
                out.push(Accent { x, z, from: c.floor + 1, to: c.floor + height, block, cap });
            }
        }
        let h = mix(seed ^ REEFS ^ mixed(cx, 3329) ^ mixed(cz, 7927));
        if n(h, 100) < 24
            && let Some(reef) = self.reef(cx, cz, h)
            && !reef.iter().any(|r| out.iter().any(|o| (o.x, o.z) == (r.x, r.z)))
        {
            out.extend(reef);
        }
        out
    }

    /// Java `reef`: a knoll of coral blocks in the chunk's middle, or none.
    fn reef(&self, cx: i32, cz: i32, h: u64) -> Option<Vec<Accent>> {
        let x = cx * 16 + 5 + n(mix(h ^ 11), 6);
        let z = cz * 16 + 5 + n(mix(h ^ 23), 6);
        let anchor = self.spot(x, z)?;
        if !(6..=42).contains(&anchor.depth)
            || frozen(anchor.biome)
            || self.world.climate.temperature(x as f64, z as f64) < 0.65
            || !self.patch(x, z, REEF_RING, 64, 24)
        {
            return None;
        }
        let coral = PALETTE[n(mix(h ^ 47), 5) as usize];
        let form = n(mix(h ^ 61), 3);
        let mut cells = Vec::new();
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                let ragged = n(mix(h ^ (dx as i64 * 71_933) as u64 ^ (dz as i64 * 39_317) as u64), 3) == 0;
                if dx * dx + dz * dz > 5 || (dx.abs() + dz.abs() > 2 && ragged) {
                    continue;
                }
                let (xx, zz) = (x + dx, z + dz);
                let c = self.spot(xx, zz)?;
                if (c.floor - anchor.floor).abs() > 1 {
                    return None;
                }
                let height = match form {
                    0 => (3 - dx.abs().max(dz.abs())).max(1),
                    1 => 1 + if dz == 0 { 2 } else { 0 },
                    _ => 1 + n(mix(h ^ (dx as i64 * 3329) as u64 ^ (dz as i64 * 7927) as u64), 3),
                };
                // Two water blocks over the coral.
                if height + 2 >= c.depth || !fits(c.floor, height) {
                    return None;
                }
                cells.push(Accent { x: xx, z: zz, from: c.floor + 1, to: c.floor + height, block: coral, cap: None });
            }
        }
        (!cells.is_empty()).then_some(cells)
    }
}

/// Java `finish`: a scene's blocks and feet stay inside the world's bounds.
fn fits(floor: i32, height: i32) -> bool {
    floor >= MIN_Y + 3 && floor + height < MAX_Y - 2
}

impl Family for FloorAccents {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| sea(b) || shore(b))
            && !self.scenes(chunk.min_x.div_euclid(16), chunk.min_z.div_euclid(16)).is_empty()
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !column.sample.ocean() {
            return;
        }
        let scenes = self.scenes(column.chunk.min_x.div_euclid(16), column.chunk.min_z.div_euclid(16));
        for a in scenes.iter().filter(|a| (a.x, a.z) == (x, z)) {
            let run = Run::water(a.from, a.to, a.block);
            out.push(match a.cap {
                Some(cap) => run.capped(cap).whole(),
                None => run.whole(),
            });
        }
    }
}
