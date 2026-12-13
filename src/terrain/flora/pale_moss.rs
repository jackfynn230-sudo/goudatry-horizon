//! Pale moss patches: the pale garden's pale-moss ground with carpets and
//! grass (Java `EpicPaleMossPatchField` / `EpicPaleMossPatchNative`, vanilla's
//! `pale_moss_patch` made pure and cross-chunk).
//!
//! - **Patches:** one candidate centre per 24-block cell, 6-17 blocks into it,
//!   kept on dry pale-garden ground. Each is a rectangle 3-5 blocks out in x
//!   and z (vanilla's 2-4 radius plus its edge ring); its corners are left out
//!   and three edge columns in four kept. Where patches overlap, the one with
//!   the higher salt owns the column.
//! - **Columns:** dry ground within 5 blocks of the centre's height that pale
//!   moss may replace (vanilla `moss_replaceable`: not banks or scree) turns to
//!   a pale moss block; three in ten carry a plant from vanilla's palette,
//!   25 bottom pale moss carpets : 25 short grass : 10 tall grass.
//!
//! Java read the block above and kept its moss off anything but air; here the
//! plants go into air only, and the moss block replaces soil only.


use super::super::biomes::{base_of, ground_of, is_region, Ground, PALE_GARDEN};
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{bound, cell_hash, dry, join, lmul, near, SHORT_GRASS, TALL_GRASS_LOWER, TALL_GRASS_UPPER};
use super::pale_garden::{CARPETS, MOSS_BLOCK};
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Place, Run};

/// A bottom pale moss carpet with no side moss.
const CARPET: &str = CARPETS[81];

const ALL: [&str; 5] = join(&[&[MOSS_BLOCK, CARPET, SHORT_GRASS, TALL_GRASS_LOWER, TALL_GRASS_UPPER]]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "pale_moss_patch", blocks: BLOCKS, new: |w| Box::new(PaleMoss::new(w)) };

const GRID: i32 = 24;
const REACH: i32 = 5;
const VERTICAL_RANGE: i32 = 5;

/// One patch: its centre, the centre's ground, its half-extents and salt.
#[derive(Clone, Copy, Debug)]
struct Centre {
    x: i32,
    z: i32,
    floor: i32,
    rx: i32,
    rz: i32,
    salt: u64,
}

pub struct PaleMoss {
    world: World,
    centres: Memo<(i32, i32), Option<Centre>>,
}

impl PaleMoss {
    pub fn new(world: &World) -> Self {
        Self { world: world.clone(), centres: Memo::new(1024) }
    }

    fn owns(&self, biome: u16) -> bool {
        base_of(biome) == PALE_GARDEN
    }

    /// The patch of cell (gx, gz), if its centre is on dry pale-garden ground.
    fn centre(&self, gx: i32, gz: i32) -> Option<Centre> {
        self.centres.get_or_compute((gx, gz), || {
            let h = cell_hash(self.world.seed, 0x5232_5550_414C_454D, gx, gz); // "R2UPALEM"
            let x = gx.wrapping_mul(GRID).wrapping_add(6 + bound(h >> 12, 12));
            let z = gz.wrapping_mul(GRID).wrapping_add(6 + bound(h >> 25, 12));
            let p = probe(&self.world, x, z);
            if !self.owns(p.biome) || !dry(&p) || p.floor + 4 >= MAX_Y {
                return None;
            }
            Some(Centre {
                x,
                z,
                floor: p.floor,
                rx: 3 + bound(mix(h ^ 0x5C_E13A), 3),
                rz: 3 + bound(mix(h ^ 0x61_5EF0), 3),
                salt: h,
            })
        })
    }

    /// The column's draw within patch `c`, if the patch's shape covers (x, z).
    fn cell(c: &Centre, x: i32, z: i32) -> Option<u64> {
        let (dx, dz) = (x - c.x, z - c.z);
        if dx.abs() > c.rx || dz.abs() > c.rz {
            return None;
        }
        let (x_edge, z_edge) = (dx.abs() == c.rx, dz.abs() == c.rz);
        if x_edge && z_edge {
            return None;
        }
        let h = mix(c.salt ^ mix(lmul(x, 0x9E37_79B9_7F4A_7C15)) ^ mix(lmul(z, 0xC2B2_AE3D_27D4_EB4F)));
        // Vanilla's extra edge column chance, 0.75.
        if (x_edge || z_edge) && bound(h, 10_000) >= 7_500 {
            return None;
        }
        Some(h)
    }
}

impl Family for PaleMoss {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        if !near(chunk, REACH, |b| self.owns(b)) {
            return false;
        }
        let area = chunk.area();
        for gz in (area.min_z - REACH).div_euclid(GRID) - 1..=(area.max_z + REACH).div_euclid(GRID) {
            for gx in (area.min_x - REACH).div_euclid(GRID) - 1..=(area.max_x + REACH).div_euclid(GRID) {
                if let Some(c) = self.centre(gx, gz) {
                    if c.x + c.rx >= area.min_x && c.x - c.rx <= area.max_x && c.z + c.rz >= area.min_z && c.z - c.rz <= area.max_z {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome)
            || column.wet
            || column.sample.ocean()
            || column.sample.falling_from.is_some()
            || matches!(ground_of(column.biome), Some(Ground::Banks | Ground::Scree))
        {
            return;
        }
        let (gx, gz) = (x.div_euclid(GRID), z.div_euclid(GRID));
        let mut best: Option<(u64, u64)> = None;
        for oz in -1..=1 {
            for ox in -1..=1 {
                let Some(c) = self.centre(gx + ox, gz + oz) else { continue };
                if (floor - c.floor).abs() > VERTICAL_RANGE {
                    continue;
                }
                if let Some(h) = Self::cell(&c, x, z) {
                    if best.is_none_or(|(salt, _)| c.salt > salt) {
                        best = Some((c.salt, h));
                    }
                }
            }
        }
        let Some((_, h)) = best else { return };
        out.push(Run::soil(floor, floor, MOSS_BLOCK));
        // Vanilla's vegetation chance 0.3, palette 25 carpet : 25 grass : 10 tall grass.
        if bound(mix(h ^ 0x5_51FF), 10_000) < 3_000 {
            match bound(mix(h ^ 0xD_ABBA), 60) {
                0..25 => out.push(Run::air(floor + 1, floor + 1, CARPET)),
                25..50 => out.push(Run::air(floor + 1, floor + 1, SHORT_GRASS)),
                _ => out.push(Run::pair(floor + 1, TALL_GRASS_LOWER, TALL_GRASS_UPPER, Place::Air)),
            }
        }
    }
}
