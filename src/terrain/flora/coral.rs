//! Coral heads in the warm seas: Java `EpicCoralField` (the grammar) and
//! `EpicTropicalCoralNative` (its placement).
//!
//! **Heads.** One possible head per 16-block cell, 88 cells in 100, placed in
//! the cell's first 13x13 columns (salt "CORALS31"). It grows where the sea is
//! 5 to 114 deep over the head's centre, the temperature is over 0.75 and a
//! 180-block coral field is over -0.32. The sea floor already holds the
//! tropical atolls (`ocean::tropical`, part of the geography), so the heads
//! stand on the atolls' reef rims and flats and in their lagoons exactly as the
//! depths allow, and keep out of the blue holes (far deeper than 114).
//!
//! A head is 4 to 10 blocks in radius, of one of five colours (tube, brain,
//! bubble, fire, horn), in one of four kinds:
//!
//! - *mound*: a dome, `height * sqrt(1 - q)` over the head's floor (`q` is the
//!   squared normalised distance from its centre), 4 to 15 tall;
//! - *table*: a stem out to `q` 0.085, then a 3-block slab (2 at the rim), 4 to
//!   15 tall;
//! - *branches*: arms along the axes and diagonals (1.4 blocks wide), the
//!   centre a column, the arms rising from 40% of the height and higher outward,
//!   3 blocks thick (6 past `q` 0.55);
//! - *tower*: a column 14 to 32 tall, out to `q` 0.42 (±0.22 by the head).
//!
//! Every head is at most its depth less 3 tall, and at least 3. A column's coral
//! starts at its own floor (never under it) and ends 2 under the sea. Coral
//! whose top is more than 48 under the sea is dead. One column in four whose
//! coral stops under that ceiling has a coral fan on top, as a whole pair with
//! its top block so it never floats.
//!
//! **Chunks.** A chunk is decorated when a quart is a warm sea (warm, lukewarm
//! or deep lukewarm ocean) or a shore and a head reaches it; the heads that can
//! reach a chunk are memoised per chunk, each head per cell.
//!
//! **Placement.** Into water sources only (Java: water or seagrass; this family
//! comes before seagrass), the fans waterlogged. Only on sea columns outside
//! the regions.


use std::sync::Arc;

use super::super::biomes::is_region;
use super::super::fmath::Portable;
use super::super::geography::SEA_LEVEL;
use super::super::memo::Memo;
use super::super::noise::{field, mix, salt};
use super::super::World;
use super::cover::{bound, hash};
use super::sea::{lake_depth, shore, warm_sea};
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Run};

/// The coral blocks and fans, living and dead, by colour: tube, brain, bubble,
/// fire, horn.
const LIVE: [&str; 5] = [
    "minecraft:tube_coral_block",
    "minecraft:brain_coral_block",
    "minecraft:bubble_coral_block",
    "minecraft:fire_coral_block",
    "minecraft:horn_coral_block",
];
const DEAD: [&str; 5] = [
    "minecraft:dead_tube_coral_block",
    "minecraft:dead_brain_coral_block",
    "minecraft:dead_bubble_coral_block",
    "minecraft:dead_fire_coral_block",
    "minecraft:dead_horn_coral_block",
];
const LIVE_FAN: [&str; 5] = [
    "minecraft:tube_coral_fan[waterlogged=true]",
    "minecraft:brain_coral_fan[waterlogged=true]",
    "minecraft:bubble_coral_fan[waterlogged=true]",
    "minecraft:fire_coral_fan[waterlogged=true]",
    "minecraft:horn_coral_fan[waterlogged=true]",
];
const DEAD_FAN: [&str; 5] = [
    "minecraft:dead_tube_coral_fan[waterlogged=true]",
    "minecraft:dead_brain_coral_fan[waterlogged=true]",
    "minecraft:dead_bubble_coral_fan[waterlogged=true]",
    "minecraft:dead_fire_coral_fan[waterlogged=true]",
    "minecraft:dead_horn_coral_fan[waterlogged=true]",
];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[
    LIVE[0], LIVE[1], LIVE[2], LIVE[3], LIVE[4],
    DEAD[0], DEAD[1], DEAD[2], DEAD[3], DEAD[4],
    LIVE_FAN[0], LIVE_FAN[1], LIVE_FAN[2], LIVE_FAN[3], LIVE_FAN[4],
    DEAD_FAN[0], DEAD_FAN[1], DEAD_FAN[2], DEAD_FAN[3], DEAD_FAN[4],
];

pub const ENTRY: Entry = Entry { name: "coral", blocks: BLOCKS, new: |w| Box::new(Coral::new(w)) };

/// Side of a head's cell.
const GRID: i32 = 16;
/// A head lies this many blocks into its cell at most (exclusive).
const JITTER: u32 = 13;
/// The widest head.
const MAX_RADIUS: i32 = 10;
const HEADS: u64 = 0x434F_5241_4C53_3331; // "CORALS31"
const PATCH: u64 = 0x434F_5241_4C50_4154; // "CORALPAT"

const MOUND: u8 = 0;
const TABLE: u8 = 1;
const BRANCHES: u8 = 2;

/// One coral head.
#[derive(Clone, Copy, Debug)]
struct Head {
    x: i32,
    z: i32,
    /// The top solid block under its centre.
    floor: i32,
    radius: i32,
    height: i32,
    kind: u8,
    color: u8,
}

pub struct Coral {
    world: World,
    patch: u64,
    heads: Memo<(i32, i32), Option<Head>>,
    /// The heads that can reach each chunk, by chunk.
    chunks: Memo<(i32, i32), Arc<[Head]>>,
}

impl Coral {
    pub fn new(world: &World) -> Self {
        Self {
            world: world.clone(),
            patch: salt(world.seed, PATCH),
            heads: Memo::new(4096),
            chunks: Memo::new(1024),
        }
    }

    /// The head of cell (gx, gz), if it grows. Memoised.
    fn head(&self, gx: i32, gz: i32) -> Option<Head> {
        self.heads.get_or_compute((gx, gz), || self.plan(gx, gz))
    }

    /// Java `EpicCoralField.head`: the cheap draws first, then the sea there.
    fn plan(&self, gx: i32, gz: i32) -> Option<Head> {
        let h = hash(self.world.seed, HEADS, gx, gz);
        if bound(h, 100) >= 88 {
            return None;
        }
        let x = gx * GRID + bound(h >> 9, JITTER) as i32;
        let z = gz * GRID + bound(h >> 24, JITTER) as i32;
        let (xf, zf) = (x as f64, z as f64);
        if self.world.climate.temperature(xf, zf) <= 0.75 || field(self.patch, xf, zf, 180.0) <= -0.32 {
            return None;
        }
        let p = probe(&self.world, x, z);
        let lake = lake_depth(&p.sample);
        if !p.sample.ocean() || !(5.0..115.0).contains(&lake) {
            return None;
        }
        let kind = bound(h >> 31, 4) as u8;
        let tall = if kind == 3 { 14 + bound(h >> 37, 19) } else { 4 + bound(h >> 37, 12) };
        let height = (tall as i32).min(lake as i32 - 3);
        (height >= 3).then_some(Head {
            x,
            z,
            floor: p.floor,
            radius: 4 + bound(h >> 43, 7) as i32,
            height,
            kind,
            color: bound(h >> 51, 5) as u8,
        })
    }

    /// Every head that can reach chunk (cx, cz) (Java `near`). Memoised.
    fn near(&self, cx: i32, cz: i32) -> Arc<[Head]> {
        self.chunks.get_or_compute((cx, cz), || {
            let (x0, z0) = (cx * 16, cz * 16);
            let (x1, z1) = (x0 + 15, z0 + 15);
            let mut out = Vec::new();
            for gx in (x0 - MAX_RADIUS - 1).div_euclid(GRID)..=(x1 + MAX_RADIUS + 1).div_euclid(GRID) {
                for gz in (z0 - MAX_RADIUS - 1).div_euclid(GRID)..=(z1 + MAX_RADIUS + 1).div_euclid(GRID) {
                    if let Some(h) = self.head(gx, gz) {
                        let dx = (h.x - h.x.clamp(x0, x1)).abs();
                        let dz = (h.z - h.z.clamp(z0, z1)).abs();
                        if dx * dx + dz * dz < h.radius * h.radius {
                            out.push(h);
                        }
                    }
                }
            }
            out.into()
        })
    }

    /// Java `EpicCoralField.column`: the coral of column (x, z) over its
    /// `floor`, with its fans.
    fn column(&self, heads: &[Head], x: i32, z: i32, floor: i32, out: &mut Vec<Run>) {
        for h in heads {
            let (dx, dz) = ((x - h.x) as f64, (z - h.z) as f64);
            let q = (dx * dx + dz * dz) / (h.radius * h.radius) as f64;
            if q >= 1.0 {
                continue;
            }
            let mut from = h.floor + 1;
            let mut top = h.floor + h.height;
            match h.kind {
                MOUND => top = h.floor + ((h.height as f64 * (1.0 - q).sqrt()) as i32).max(1),
                TABLE => {
                    if q > 0.085 {
                        from = top - 2;
                    }
                    if q > 0.80 {
                        top -= 1;
                    }
                }
                BRANCHES => {
                    let axis = dx.abs().min(dz.abs()).min((dx - dz).abs().min((dx + dz).abs()) * 0.71);
                    if axis > 1.4 {
                        continue;
                    }
                    if q > 0.06 {
                        let height = h.height as f64;
                        from = h.floor + (height * 0.40 + q.sqrt() * height * 0.30) as i32;
                        top = from + 2 + if q > 0.55 { 3 } else { 0 };
                    }
                }
                _ => {
                    if q > 0.42 + 0.22 * ((h.floor + h.height) as f64 * 0.31).psin() {
                        continue;
                    }
                }
            }
            from = from.max(floor + 1);
            top = top.min(SEA_LEVEL - 2);
            if top < from {
                continue;
            }
            let living = top >= SEA_LEVEL - 48;
            let c = h.color as usize;
            let block = if living { LIVE[c] } else { DEAD[c] };
            out.push(Run::water(from, top, block));
            let roll = mix(self.world.seed.wrapping_add((x as i64 as u64).wrapping_mul(31)).wrapping_add((z as i64 as u64).wrapping_mul(17)));
            if top < SEA_LEVEL - 2 && roll & 3 == 0 {
                let fan = if living { LIVE_FAN[c] } else { DEAD_FAN[c] };
                out.push(Run::water(top, top + 1, block).capped(fan).whole());
            }
        }
    }
}

impl Family for Coral {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| warm_sea(b) || shore(b))
            && !self.near(chunk.min_x.div_euclid(16), chunk.min_z.div_euclid(16)).is_empty()
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !column.wet || !column.sample.ocean() {
            return;
        }
        let heads = self.near(column.chunk.min_x.div_euclid(16), column.chunk.min_z.div_euclid(16));
        self.column(&heads, x, z, floor, out);
    }
}
