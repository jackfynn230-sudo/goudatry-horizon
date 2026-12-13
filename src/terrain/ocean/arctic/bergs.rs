//! Whole vanilla-shaped icebergs in the frozen oceans (Java `EpicIcebergField`,
//! `EpicIcebergNative`), replacing vanilla's `iceberg_packed` and
//! `iceberg_blue`.
//!
//! One possible berg per 48-block cell, 243 cells in 400 (vanilla's 1 in 16
//! packed plus 1 in 200 blue per chunk, nine chunks a cell), 2 in 27 of them
//! blue. It sits 11 to 36 blocks into its cell, so its whole 23-block
//! footprint stays inside the cell and bergs never meet. It stands only where
//! every column of that footprint is frozen ocean (`frozen_ocean` or
//! `deep_frozen_ocean`, never the Colossal Arctic) at least 18 deep. Its shape
//! is the vanilla iceberg's ([`super::shape`]) from a seed of the cell.
//!
//! A column of the berg is placed whole or not at all: it is left out where
//! any of its cells would reach the sea bed (Java kept every column whose
//! cells were all still sea or air).


use std::sync::Arc;

use super::jrandom::JavaRandom;
use super::shape::{self, Mat};
use super::{Province, Sea, SEA};
use crate::terrain::memo::Memo;
use crate::terrain::noise::mix;

/// Side of a berg cell.
pub const GRID: i32 = 48;
/// The farthest a berg's cells reach from its site, per axis.
pub const RADIUS: i32 = 11;
const SIDE: i32 = 2 * RADIUS + 1;

const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// One berg: its site and its cells, column by column.
pub struct Berg {
    pub x: i32,
    pub z: i32,
    pub blue: bool,
    /// Offsets into `cells` of each footprint column (x fastest), then the end.
    starts: Vec<u32>,
    /// Each column's cells `(y, material)`, bottom up.
    cells: Vec<(i32, Mat)>,
}

impl Berg {
    /// The cells of column (x, z), bottom up (none outside the footprint).
    pub fn column(&self, x: i32, z: i32) -> &[(i32, Mat)] {
        let (dx, dz) = (x - self.x + RADIUS, z - self.z + RADIUS);
        if !(0..SIDE).contains(&dx) || !(0..SIDE).contains(&dz) {
            return &[];
        }
        let i = (dx + SIDE * dz) as usize;
        &self.cells[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
}

pub struct Bergs {
    seed: u64,
    cells: Memo<(i32, i32), Option<Arc<Berg>>>,
}

impl Bergs {
    pub fn new(seed: u64) -> Self {
        Self { seed, cells: Memo::new(4096) }
    }

    /// The berg whose footprint holds column (x, z), if any.
    pub fn at(&self, province: &Province, x: i32, z: i32) -> Option<Arc<Berg>> {
        self.berg(province, x.div_euclid(GRID), z.div_euclid(GRID))
    }

    /// The berg of cell (cx, cz). Memoised.
    pub fn berg(&self, province: &Province, cx: i32, cz: i32) -> Option<Arc<Berg>> {
        self.cells.get_or_compute((cx, cz), || self.build(province, cx, cz).map(Arc::new))
    }

    /// Java `owns`: frozen ocean (not the Arctic) at least 18 deep.
    fn owns(province: &Province, x: i32, z: i32) -> bool {
        province.column(x, z).is_some_and(|c| c.sea == Sea::Frozen && c.floor <= SEA - 18)
    }

    fn build(&self, province: &Province, cx: i32, cz: i32) -> Option<Berg> {
        let (bx, bz) = (cx as i64 * GRID as i64, cz as i64 * GRID as i64);
        if bx < i32::MIN as i64 + GRID as i64
            || bx > i32::MAX as i64 - 2 * GRID as i64
            || bz < i32::MIN as i64 + GRID as i64
            || bz > i32::MAX as i64 - 2 * GRID as i64
        {
            return None;
        }
        let mut r = JavaRandom::new(mix(
            self.seed
                ^ 0x4943_4542_4552_4753 // "ICEBERGS"
                ^ mix((cx as i64 as u64).wrapping_mul(PHI))
                ^ mix((cz as i64 as u64).wrapping_mul(MUL)),
        ) as i64);
        if r.next_int(400) >= 243 {
            return None;
        }
        let blue = r.next_int(27) < 2;
        let x = bx as i32 + 11 + r.next_int(26);
        let z = bz as i32 + 11 + r.next_int(26);
        let shape_seed = r.next_long();
        if !Self::owns(province, x, z) {
            return None;
        }
        // The whole footprint: a coarse pass first, as any failure decides.
        for step in [RADIUS, 1] {
            for dz in (-RADIUS..=RADIUS).step_by(step as usize) {
                for dx in (-RADIUS..=RADIUS).step_by(step as usize) {
                    if !Self::owns(province, x + dx, z + dz) {
                        return None;
                    }
                }
            }
        }
        let voxels = shape::create(shape_seed, blue);
        if voxels.is_empty() {
            return None;
        }
        let mut columns: Vec<Vec<(i32, Mat)>> = vec![Vec::new(); (SIDE * SIDE) as usize];
        for v in voxels {
            if v.x.abs() > RADIUS || v.z.abs() > RADIUS {
                debug_assert!(false, "iceberg footprint exceeded");
                continue;
            }
            columns[((v.x + RADIUS) + SIDE * (v.z + RADIUS)) as usize].push((v.y, v.mat));
        }
        let mut starts = Vec::with_capacity(columns.len() + 1);
        let mut cells = Vec::new();
        for c in &mut columns {
            starts.push(cells.len() as u32);
            c.sort_unstable_by_key(|&(y, _)| y);
            cells.extend_from_slice(c);
        }
        starts.push(cells.len() as u32);
        Some(Berg { x, z, blue, starts, cells })
    }
}
