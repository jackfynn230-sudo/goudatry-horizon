//! Landmark margins (spec §8.5 "authored landmarks"): the authored campuses were
//! designed at Java's v1 size and sit centred in their larger 96-block-lot
//! reservations. Instead of leaving the margin as bare graded ground, it becomes
//! a front plaza (paving, planted trees, lamps) and side and back car parks
//! (stalls, aisles, tree islands), with a planted verge along the reservation edge.

use super::canvas::Canvas;
use crate::city::hash::{hash2, unit};
use crate::city::types::Plot;

pub const BLOCKS: &[&str] = &[
    "minecraft:grass_block",
    "minecraft:smooth_stone",
    "minecraft:polished_andesite",
    "minecraft:gray_concrete",
    "minecraft:white_concrete",
    "minecraft:yellow_concrete",
    "minecraft:oak_log[axis=y]",
    "minecraft:oak_leaves[persistent=true]",
    "minecraft:birch_log[axis=y]",
    "minecraft:birch_leaves[persistent=true]",
    "minecraft:polished_blackstone_wall",
    "minecraft:lantern",
    "minecraft:stone_brick_slab[type=bottom]",
    "minecraft:short_grass",
    "minecraft:poppy",
    "minecraft:dandelion",
];

/// A small round tree with its trunk base on rise 1 at (x, z).
pub fn tree(c: &mut Canvas, x: i32, z: i32, birch: bool, tall: i32) {
    let (log, leaf) = if birch {
        (c.k("minecraft:birch_log[axis=y]"), c.k("minecraft:birch_leaves[persistent=true]"))
    } else {
        (c.k("minecraft:oak_log[axis=y]"), c.k("minecraft:oak_leaves[persistent=true]"))
    };
    let top = 3 + tall;
    for dz in -2..=2i32 {
        for dx in -2..=2i32 {
            let d = dx * dx + dz * dz;
            if d <= 5 {
                c.col(x + dx, z + dz, top - 1, top, leaf);
            }
            if d <= 2 {
                c.set(x + dx, top + 1, z + dz, leaf);
            }
        }
    }
    c.set(x, top + 2, z, leaf);
    c.col(x, z, 1, top, log);
}

/// A 4-high lamp post at (x, z).
pub fn lamp(c: &mut Canvas, x: i32, z: i32) {
    let post = c.k("minecraft:polished_blackstone_wall");
    let lantern = c.k("minecraft:lantern");
    c.col(x, z, 1, 3, post);
    c.set(x, 4, z, lantern);
}

/// Fills every column of `c.area` outside `core` (local) with the margin
/// treatment, front (+Z) plaza and car parks elsewhere. `salt` varies tree species.
pub fn margin(c: &mut Canvas, core: Plot, salt: u64) {
    let area = c.area;
    let grass = c.k("minecraft:grass_block");
    let paving = c.k("minecraft:smooth_stone");
    let andesite = c.k("minecraft:polished_andesite");
    let asphalt = c.k("minecraft:gray_concrete");
    let line = c.k("minecraft:white_concrete");
    let curb = c.k("minecraft:stone_brick_slab[type=bottom]");
    let flowers = [c.k("minecraft:short_grass"), c.k("minecraft:poppy"), c.k("minecraft:dandelion")];
    let mut trees: Vec<(i32, i32)> = Vec::new();
    let mut lamps: Vec<(i32, i32)> = Vec::new();
    for z in area.min_z..=area.max_z {
        for x in area.min_x..=area.max_x {
            if core.contains(x, z) {
                continue;
            }
            let edge = area.edge_distance(x, z);
            // Planted verge along the reservation edge.
            if edge <= 2 {
                c.set(x, 0, z, grass);
                if edge == 1 && (x + z).rem_euclid(14) == 0 {
                    trees.push((x, z));
                } else if edge != 1 {
                    let h = hash2(salt, x as i64, z as i64, 0x51_7A);
                    if unit(h) < 0.12 {
                        c.set(x, 1, z, flowers[(h >> 40) as usize % 3]);
                    }
                }
                continue;
            }
            // Distance out of the core and position along it.
            let (out_x, out_z) = ((core.min_x - x).max(x - core.max_x), (core.min_z - z).max(z - core.max_z));
            if z > core.max_z && out_z >= out_x {
                // Front plaza.
                let a = out_z;
                let b = x;
                let ring = a <= 2;
                c.set(x, 0, z, if ring || ((b.div_euclid(4) + a.div_euclid(4)) & 1 == 0) { paving } else { andesite });
                let (pb, pa) = (b.rem_euclid(24), (a - 3).rem_euclid(24));
                if !ring && (10..=14).contains(&pb) && (10..=14).contains(&pa) {
                    c.set(x, 0, z, grass);
                    if pb == 12 && pa == 12 {
                        trees.push((x, z));
                    } else if pb == 10 || pb == 14 || pa == 10 || pa == 14 {
                        c.set(x, 1, z, curb);
                    }
                } else if pb == 0 && pa == 0 {
                    lamps.push((x, z));
                }
                continue;
            }
            // Car park: `a` runs away from the core, `t` along it.
            let (a, t) = if out_x >= out_z { (out_x, z) } else { (out_z, x) };
            let p = (a - 1).rem_euclid(22);
            match p {
                0..=2 => {
                    // Planted island with trees and lamps.
                    c.set(x, 0, z, grass);
                    if p == 1 && t.rem_euclid(16) == 0 {
                        trees.push((x, z));
                    } else if p == 1 && t.rem_euclid(16) == 8 {
                        lamps.push((x, z));
                    }
                }
                3..=8 | 16..=21 => {
                    let stall_line = t.rem_euclid(5) == 0 && p != 3 && p != 21;
                    c.set(x, 0, z, if stall_line { line } else { asphalt });
                }
                _ => c.set(x, 0, z, asphalt),
            }
        }
    }
    for (i, (x, z)) in trees.into_iter().enumerate() {
        let h = hash2(salt, x as i64, z as i64, 0x7EE5);
        tree(c, x, z, (h >> 20) & 3 == 0, (i as i32 + (h >> 33) as i32).rem_euclid(2));
    }
    for (x, z) in lamps {
        lamp(c, x, z);
    }
}

/// A two-lane drive from the campus gate out to the reservation edge: asphalt
/// over `x0..=x1` with a dashed yellow centre, from `z0` to `z1` (local).
pub fn drive(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32) {
    let asphalt = c.k("minecraft:gray_concrete");
    let stripe = c.k("minecraft:yellow_concrete");
    let mid = (x0 + x1).div_euclid(2);
    for z in z0.min(z1)..=z0.max(z1) {
        for x in x0..=x1 {
            c.set(x, 0, z, if x == mid && z.rem_euclid(6) < 3 { stripe } else { asphalt });
        }
    }
}
