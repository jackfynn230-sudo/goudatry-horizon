//! The zoo (spec §4.5.3): an original city zoo with six themed habitats along a
//! sinuous spine path, a clinic, an interpretation hall, a café, a visitor
//! centre and a central court. Residents are vanilla animals spawned with the
//! chunk that holds their spot (persistent, tagged `goudatry_zoo_<theme>`).

use super::canvas::{self, canvas_for, dist, first, jround, world_pos, Canvas, Model};
use super::grounds;
use crate::city::hash::{hash2, unit};
use crate::city::blocks::Blk;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Plot, Rot};
use crate::terrain::fmath::Portable;

pub const BLOCKS: &[&str] = &[
    "minecraft:dirt",
    "minecraft:grass_block",
    "minecraft:packed_mud",
    "minecraft:dark_oak_slab[type=bottom]",
    "minecraft:stone_bricks",
    "minecraft:iron_bars",
    "minecraft:mossy_stone_bricks",
    "minecraft:coarse_dirt",
    "minecraft:water",
    "minecraft:sand",
    "minecraft:acacia_log[axis=y]",
    "minecraft:acacia_leaves[persistent=true]",
    "minecraft:packed_ice",
    "minecraft:snow_block",
    "minecraft:blue_ice",
    "minecraft:moss_block",
    "minecraft:jungle_log[axis=y]",
    "minecraft:jungle_leaves[persistent=true]",
    "minecraft:bamboo[age=0,leaves=large,stage=0]",
    "minecraft:fern",
    "minecraft:glass",
    "minecraft:oak_fence",
    "minecraft:oak_leaves[persistent=true]",
    "minecraft:oak_log[axis=y]",
    "minecraft:mud",
    "minecraft:mangrove_roots",
    "minecraft:lily_pad",
    "minecraft:hay_block[axis=y]",
    "minecraft:stripped_oak_log[axis=y]",
    "minecraft:oak_planks",
    "minecraft:dark_oak_planks",
    "minecraft:dark_oak_stairs[facing=south,half=bottom,shape=straight]",
    "minecraft:dark_oak_stairs[facing=north,half=bottom,shape=straight]",
    "minecraft:deepslate_tiles",
    "minecraft:deepslate_tile_stairs[facing=south,half=bottom,shape=straight]",
    "minecraft:deepslate_tile_stairs[facing=north,half=bottom,shape=straight]",
    "minecraft:calcite",
    "minecraft:light_blue_stained_glass",
    "minecraft:white_bed[facing=north,occupied=false,part=head]",
    "minecraft:white_bed[facing=north,occupied=false,part=foot]",
    "minecraft:cauldron",
    "minecraft:smooth_stone",
    "minecraft:smooth_quartz",
    "minecraft:blue_concrete",
    "minecraft:bookshelf",
    "minecraft:barrel[facing=up]",
    "minecraft:quartz_block",
    "minecraft:polished_andesite",
    "minecraft:sea_lantern",
    "minecraft:yellow_terracotta",
    "minecraft:light_blue_terracotta",
    "minecraft:green_terracotta",
    "minecraft:red_terracotta",
    "minecraft:cyan_terracotta",
    "minecraft:brown_terracotta",
    "minecraft:lantern",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0003;

pub struct Zoo;

impl ColumnWriter for Zoo {
    fn name(&self) -> &'static str {
        "landmarks::zoo"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::Zoo, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        canvas::write_landmark(plan, Landmark::Zoo, TAG, ctx, sink, build);
    }
}

/// Habitats: (v, centre x, centre z, half x, half z, theme tag).
const HABITATS: [(f64, i32, i32, f64, f64, &str); 6] = [
    (0.0, -101, -83, 43.0, 27.0, "goudatry_zoo_savanna"),
    (1.0, 101, -83, 43.0, 27.0, "goudatry_zoo_polar"),
    (2.0, -101, -5, 43.0, 30.0, "goudatry_zoo_rainforest"),
    (3.0, 101, -5, 43.0, 30.0, "goudatry_zoo_aviary"),
    (4.0, -101, 74, 43.0, 26.0, "goudatry_zoo_wetlands"),
    (5.0, 101, 74, 43.0, 26.0, "goudatry_zoo_farm"),
];

/// Residents: (entity, habitat index, local points).
const RESIDENTS: &[(&str, usize, &[(i32, i32)])] = &[
    ("minecraft:camel", 0, &[(-116, -89), (-95, -75)]),
    ("minecraft:polar_bear", 1, &[(91, -90), (111, -78)]),
    ("minecraft:panda", 2, &[(-113, -11), (-91, 4)]),
    ("minecraft:parrot", 3, &[(92, -12), (104, -3), (110, 8)]),
    ("minecraft:frog", 4, &[(-114, 68), (-102, 82), (-88, 72)]),
    ("minecraft:cow", 5, &[(112, 66)]),
    ("minecraft:sheep", 5, &[(119, 72)]),
    ("minecraft:pig", 5, &[(113, 83)]),
    ("minecraft:chicken", 5, &[(124, 78)]),
];

/// Hook (spec §7): every resident's world spawn point, species and habitat tag.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn residents(plan: &CityPlan) -> Vec<(&'static str, &'static str, [i32; 3])> {
    let Some(res) = first(plan, Landmark::Zoo) else { return Vec::new() };
    let mut out = Vec::new();
    for &(id, hab, pts) in RESIDENTS {
        let rise = if hab == 3 { 2 } else { 1 };
        for &(x, z) in pts {
            out.push((id, HABITATS[hab].5, world_pos(res, x, rise, z)));
        }
    }
    out
}

/// The habitat shape value `n` at a local column (below 1 is inside).
fn habitat_n(h: usize, x: i32, z: i32) -> f64 {
    let (v, cx, cz, hx, hz, _) = HABITATS[h];
    let (dx, dz) = ((x - cx) as f64, (z - cz) as f64);
    dx * dx / (hx * hx) + dz * dz / (hz * hz) + 0.06 * (dx / 6.0 + v).psin() + 0.04 * (dz / 5.0 - v).pcos()
}

fn on_path(x: i32, z: i32) -> bool {
    let (xf, zf) = (x as f64, z as f64);
    let outer = x.abs() >= 146 || z.abs() >= 114;
    let spine = (xf - 8.0 * (zf / 27.0).psin()).abs() <= 4.0;
    let cross = (zf - (-47.0 + 5.0 * (xf / 23.0).psin())).abs() <= 3.0 || (zf - (41.0 + 5.0 * (xf / 21.0).psin())).abs() <= 3.0;
    let access = (x.abs() - 52).abs() <= 3;
    outer || spine || cross || access
}

fn build(plan: &CityPlan, res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    let core = Plot::new(-160, -128, 159, 127);
    let seed = plan.layout_seed;
    grounds::margin(&mut c, core, seed ^ 0x200);
    let edge = c.area.max_z;
    grounds::drive(&mut c, -7, 7, core.max_z + 1, edge);
    ground(&mut c, core, seed);
    perimeter(&mut c);
    for h in 0..HABITATS.len() {
        habitat(&mut c, h, seed);
    }
    facilities(&mut c);
    court(&mut c);
    for &(id, hab, pts) in RESIDENTS {
        for &(x, z) in pts {
            c.spawn(x, if hab == 3 { 2 } else { 1 }, z, id, HABITATS[hab].5);
        }
    }
    c.finish()
}

fn ground(c: &mut Canvas, core: Plot, seed: u64) {
    let dirt = c.k("minecraft:dirt");
    let grass = c.k("minecraft:grass_block");
    let path = c.k("minecraft:packed_mud");
    let bench = c.k("minecraft:dark_oak_slab[type=bottom]");
    let lamp = c.k("minecraft:lantern");
    let post = c.k("minecraft:oak_fence");
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            c.col(x, z, -3, -1, dirt);
            if on_path(x, z) && x.abs() <= 156 && z.abs() <= 124 {
                c.set(x, 0, z, path);
            } else {
                c.set(x, 0, z, grass);
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oz)| on_path(x + ox, z + oz));
                if beside && x.abs() < 150 && z.abs() < 118 {
                    if (7 * x + 11 * z).rem_euclid(47) == 0 {
                        c.set(x, 1, z, bench);
                    } else if (5 * x + 3 * z).rem_euclid(61) == 0 && unit(hash2(seed, x as i64, z as i64, 0x200F)) < 0.9 {
                        c.col(x, z, 1, 2, post);
                        c.set(x, 3, z, lamp);
                    }
                }
            }
        }
    }
}

fn perimeter(c: &mut Canvas) {
    let base = c.k("minecraft:stone_bricks");
    let bars = c.k("minecraft:iron_bars");
    for z in -124..=124i32 {
        for x in -156..=156i32 {
            if x.abs() != 156 && z.abs() != 124 {
                continue;
            }
            if z == 124 && x.abs() <= 9 {
                continue;
            }
            let along = if z.abs() == 124 { x } else { z };
            if along.rem_euclid(16) == 0 {
                c.col(x, z, 1, 5, base);
            } else {
                c.set(x, 1, z, base);
                c.col(x, z, 2, 5, bars);
            }
        }
    }
}

/// An acacia (flat canopy) with its trunk base at rise 1.
fn acacia(c: &mut Canvas, x: i32, z: i32) {
    let log = c.k("minecraft:acacia_log[axis=y]");
    let leaf = c.k("minecraft:acacia_leaves[persistent=true]");
    for dz in -3..=3i32 {
        for dx in -3..=3i32 {
            if dx * dx + dz * dz <= 10 {
                c.set(x + dx + 1, 6, z + dz, leaf);
            }
        }
    }
    c.col(x, z, 1, 4, log);
    c.set(x + 1, 5, z, log);
}

/// A tall jungle tree with its trunk base at rise 1.
fn jungle(c: &mut Canvas, x: i32, z: i32, tall: i32) {
    let log = c.k("minecraft:jungle_log[axis=y]");
    let leaf = c.k("minecraft:jungle_leaves[persistent=true]");
    let top = 9 + tall;
    for dz in -3..=3i32 {
        for dx in -3..=3i32 {
            let d = dx * dx + dz * dz;
            if d <= 12 {
                c.col(x + dx, z + dz, top - 1, top, leaf);
            }
            if d <= 5 {
                c.set(x + dx, top + 1, z + dz, leaf);
            }
        }
    }
    c.col(x, z, 1, top, log);
}

fn habitat(c: &mut Canvas, h: usize, seed: u64) {
    let (_, cx, cz, hx, hz, _) = HABITATS[h];
    let (rx, rz) = (hx as i32 + 5, hz as i32 + 5);
    let moss = c.k("minecraft:mossy_stone_bricks");
    let bars = c.k("minecraft:iron_bars");
    let glass = c.k("minecraft:glass");
    let water = c.k("minecraft:water");
    let n_at = |x: i32, z: i32| habitat_n(h, x, z);
    let mut trees: Vec<(i32, i32)> = Vec::new();
    // Ground and fence band.
    for z in cz - rz..=cz + rz {
        for x in cx - rx..=cx + rx {
            let n = n_at(x, z);
            if n >= 1.0 {
                continue;
            }
            let (dx, dz) = (x - cx, z - cz);
            let hsh = hash2(seed, x as i64, z as i64, 0x2A00 + h as u64);
            if n >= 0.86 {
                let outer = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oz)| n_at(x + ox, z + oz) >= 1.0);
                if h == 3 {
                    // Aviary: glass walls to rise 13.
                    c.set(x, 0, z, moss);
                    if outer {
                        c.col(x, z, 1, 13, glass);
                    }
                } else {
                    c.set(x, 1, z, moss);
                    if outer {
                        c.col(x, z, 2, 3, bars);
                    }
                }
                continue;
            }
            interior(c, h, x, z, dx, dz, n, hsh, water, &mut trees);
        }
    }
    match h {
        0 => trees.into_iter().for_each(|(x, z)| acacia(c, x, z)),
        2 => trees.into_iter().enumerate().for_each(|(i, (x, z))| jungle(c, x, z, (i % 3) as i32 * 2)),
        _ => {}
    }
    if h == 3 {
        aviary_dome(c);
    }
    if h == 5 {
        stable(c, 76, 100, 65, 83);
    }
}

/// One interior column of habitat `h`.
#[allow(clippy::too_many_arguments)]
fn interior(c: &mut Canvas, h: usize, x: i32, z: i32, dx: i32, dz: i32, n: f64, hsh: u64, water: Blk, trees: &mut Vec<(i32, i32)>) {
    let u = unit(hsh);
    match h {
        0 => {
            // Savanna: coarse dirt patches, a water hole, acacias.
            let hole = dist((dx + 14) as f64, (dz - 4) as f64);
            if hole <= 9.0 {
                c.col(x, z, -1, 0, water);
                c.put(x, -2, z, "minecraft:sand");
            } else if hole <= 10.5 {
                c.put(x, 0, z, "minecraft:sand");
            } else if (x / 5 + z / 4 + (hsh >> 60) as i32) % 3 == 0 {
                c.put(x, 0, z, "minecraft:coarse_dirt");
            }
            if dx.rem_euclid(17) == 8 && dz.rem_euclid(13) == 6 && hole > 13.0 && n < 0.6 {
                trees.push((x, z));
            }
        }
        1 => {
            // Polar: ice and snow, a deep pool lined with blue ice.
            let pool = dist((dx - 10) as f64, (dz + 2) as f64);
            if pool <= 12.0 {
                c.col(x, z, -2, 0, water);
                c.put(x, -3, z, "minecraft:blue_ice");
            } else if pool <= 13.5 {
                c.put(x, 0, z, "minecraft:blue_ice");
            } else {
                c.put(x, 0, z, if u < 0.35 { "minecraft:packed_ice" } else { "minecraft:snow_block" });
                if u > 0.97 {
                    c.put(x, 1, z, "minecraft:snow_block");
                }
            }
        }
        2 => {
            // Rainforest: moss, jungle trees on a 20x18 grid, bamboo and ferns.
            c.put(x, 0, z, "minecraft:moss_block");
            if dx.rem_euclid(20) == 10 && dz.rem_euclid(18) == 9 {
                trees.push((x, z));
            } else if u < 0.05 {
                let tall = 3 + (hsh >> 58) as i32 % 4;
                c.boxn(x, x, 1, tall, z, z, "minecraft:bamboo[age=0,leaves=large,stage=0]");
            } else if u < 0.18 {
                c.put(x, 1, z, "minecraft:fern");
            }
        }
        3 => {
            // Aviary: grass, perches of fence posts topped with leaves.
            c.put(x, 0, z, "minecraft:grass_block");
            if dx.rem_euclid(9) == 4 && dz.rem_euclid(8) == 4 {
                c.boxn(x, x, 1, 3 + (hsh >> 61) as i32 % 3, z, z, "minecraft:oak_fence");
                c.put(x, 6, z, "minecraft:oak_leaves[persistent=true]");
            }
        }
        4 => {
            // Wetlands: a sinuous channel into a pond, mud banks, mangrove roots.
            let channel = (dz as f64 - 6.0 * (dx as f64 / 9.0).psin()).abs();
            let pond = dist((dx + 14) as f64, (dz - 2) as f64);
            if channel <= 2.0 || pond <= 8.0 {
                c.col(x, z, -1, 0, water);
                c.put(x, -2, z, "minecraft:mud");
                if u < 0.08 {
                    c.put(x, 1, z, "minecraft:lily_pad");
                }
            } else if channel <= 4.0 || pond <= 10.0 {
                c.put(x, 0, z, "minecraft:mud");
                if u < 0.2 {
                    c.put(x, 1, z, "minecraft:mangrove_roots");
                }
            }
        }
        _ => {
            // Visitor farm: grass with hay bales.
            if u < 0.015 && x > 102 {
                c.put(x, 1, z, "minecraft:hay_block[axis=y]");
            }
        }
    }
}

/// The aviary's domed glass canopy, closed down to its lowest neighbour.
fn aviary_dome(c: &mut Canvas) {
    let glass = c.k("minecraft:glass");
    let h = 3;
    let (_, cx, cz, hx, hz, _) = HABITATS[h];
    let top = |x: i32, z: i32| -> Option<i32> {
        let n = habitat_n(h, x, z);
        (n < 1.0).then(|| 9 + jround(8.0 * (1.0 - n.max(0.0)).sqrt()))
    };
    for z in cz - hz as i32 - 5..=cz + hz as i32 + 5 {
        for x in cx - hx as i32 - 5..=cx + hx as i32 + 5 {
            let Some(t) = top(x, z) else { continue };
            let low = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|&(ox, oz)| top(x + ox, z + oz).unwrap_or(13)).min().unwrap_or(t);
            c.col(x, z, low.min(t).max(13.min(t)), t, glass);
        }
    }
}

/// A pitched roof over x0..x1 × z0..z1 whose walls end at rise `plate`: the
/// ridge runs along the longer axis, the roof starts on the wall plate, there is
/// a solid ceiling floor at the plate, and both gables are filled (spec §4.5.3's
/// roof rule).
#[allow(clippy::too_many_arguments)]
fn pitched(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, plate: i32, roof: Blk, stair_s: Blk, stair_n: Blk, gable: Blk) {
    let along_x = (x1 - x0) >= (z1 - z0);
    // Work in (a = across, t = along).
    let (a0, a1) = if along_x { (z0, z1) } else { (x0, x1) };
    let (t0, t1) = if along_x { (x0, x1) } else { (z0, z1) };
    let half = (a1 - a0) / 2;
    for t in t0..=t1 {
        for a in a0..=a1 {
            let (x, z) = if along_x { (t, a) } else { (a, t) };
            let e = (a - a0).min(a1 - a);
            c.set(x, plate, z, roof);
            let r = plate + 1 + e;
            let ridge = e >= half;
            // Stairs climb toward the ridge; along z they are the x-axis forms.
            let turn = if along_x { Rot::R0 } else { Rot::R270 };
            let slope = if ridge {
                roof
            } else if a - a0 < a1 - a {
                stair_s.rotated(turn)
            } else {
                stair_n.rotated(turn)
            };
            c.set(x, r, z, slope);
            if r - 1 > plate {
                c.col(x, z, plate + 1, r - 1, if t == t0 || t == t1 { gable } else { roof });
            }
        }
    }
}

/// A facility: walls 9 high with a glass band at rises 3..6 and a 5x4 door on `door_side`
/// (0 = +Z, 1 = +X, 2 = -Z, 3 = -X).
fn facility(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, wall: Blk, door_side: u8) {
    let glass = c.k("minecraft:light_blue_stained_glass");
    let air = c.air();
    c.walls(x0, x1, 1, 9, z0, z1, wall);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
            if (x == x0 || x == x1 || z == z0 || z == z1) && !corner && (x + z).rem_euclid(4) != 0 {
                c.col(x, z, 3, 6, glass);
            }
        }
    }
    let (mx, mz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    match door_side {
        0 => c.fill(mx - 2, mx + 2, 1, 4, z1, z1, air),
        1 => c.fill(x1, x1, 1, 4, mz - 2, mz + 2, air),
        2 => c.fill(mx - 2, mx + 2, 1, 4, z0, z0, air),
        _ => c.fill(x0, x0, 1, 4, mz - 2, mz + 2, air),
    }
}

fn facilities(c: &mut Canvas) {
    let calcite = c.k("minecraft:calcite");
    let tiles = c.k("minecraft:deepslate_tiles");
    let ts = c.k("minecraft:deepslate_tile_stairs[facing=south,half=bottom,shape=straight]");
    let tn = c.k("minecraft:deepslate_tile_stairs[facing=north,half=bottom,shape=straight]");
    let stone = c.k("minecraft:smooth_stone");
    let quartz = c.k("minecraft:smooth_quartz");
    let glass = c.k("minecraft:glass");
    let display = c.k("minecraft:blue_concrete");
    let shelf = c.k("minecraft:bookshelf");
    let log = c.k("minecraft:stripped_oak_log[axis=y]");
    let oak = c.k("minecraft:oak_planks");
    let dark = c.k("minecraft:dark_oak_planks");
    let ds = c.k("minecraft:dark_oak_stairs[facing=south,half=bottom,shape=straight]");
    let dn = c.k("minecraft:dark_oak_stairs[facing=north,half=bottom,shape=straight]");
    let slab = c.k("minecraft:dark_oak_slab[type=bottom]");
    let barrel = c.k("minecraft:barrel[facing=up]");
    let light = c.k("minecraft:sea_lantern");
    let head = c.k("minecraft:white_bed[facing=north,occupied=false,part=head]");
    let foot = c.k("minecraft:white_bed[facing=north,occupied=false,part=foot]");
    let cauldron = c.k("minecraft:cauldron");
    let polished = c.k("minecraft:polished_andesite");

    // Animal clinic: calcite, pitched deepslate roof, beds with cauldrons.
    let (x0, x1, z0, z1) = (-42, -15, -111, -69);
    c.fill(x0, x1, 0, 0, z0, z1, polished);
    facility(c, x0, x1, z0, z1, calcite, 1);
    pitched(c, x0, x1, z0, z1, 10, tiles, ts, tn, calcite);
    for z in (z0 + 3..z1 - 3).step_by(5) {
        c.set(x0 + 2, 1, z, head);
        c.set(x0 + 2, 1, z + 1, foot);
        c.set(x0 + 3, 1, z, cauldron);
    }
    c.set((x0 + x1) / 2, 9, (z0 + z1) / 2, light);

    // Interpretation hall: smooth stone, flat quartz roof with skylights.
    let (x0, x1, z0, z1) = (15, 42, -112, -72);
    c.fill(x0, x1, 0, 0, z0, z1, polished);
    facility(c, x0, x1, z0, z1, stone, 3);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let sky = (x - x0) % 5 == 2 && (z - z0) % 5 == 2 && x > x0 && x < x1 && z > z0 && z < z1;
            c.set(x, 10, z, if sky { glass } else { quartz });
        }
    }
    for z in (z0 + 4..z1 - 3).step_by(6) {
        c.fill(x0 + 6, x1 - 6, 1, 2, z, z, display);
    }
    c.fill(x1 - 1, x1 - 1, 1, 3, z0 + 2, z1 - 2, shelf);

    // Café: stripped oak, oak floor, pitched dark oak roof, slab tables on barrels.
    let (x0, x1, z0, z1) = (-40, -14, 43, 78);
    c.fill(x0, x1, 0, 0, z0, z1, oak);
    facility(c, x0, x1, z0, z1, log, 1);
    pitched(c, x0, x1, z0, z1, 10, dark, ds, dn, oak);
    for z in (z0 + 3..z1 - 2).step_by(4) {
        for x in (x0 + 3..x1 - 4).step_by(5) {
            c.set(x, 1, z, barrel);
            c.set(x, 2, z, slab);
        }
    }
    c.set((x0 + x1) / 2, 9, (z0 + z1) / 2, light);

    // Visitor centre: quartz with a glass band, ticket counter and benches; the
    // spine path runs through its two doors.
    let (x0, x1, z0, z1) = (-38, 38, 92, 122);
    let qb = c.k("minecraft:quartz_block");
    c.fill(x0, x1, 0, 0, z0, z1, polished);
    facility(c, x0, x1, z0, z1, qb, 0);
    let air = c.air();
    c.fill(-2, 2, 1, 4, z0, z0, air);
    c.fill(x0, x1, 10, 10, z0, z1, quartz);
    for x in x0 + 4..=x1 - 4 {
        if x.abs() > 4 {
            c.set(x, 1, 104, polished);
            c.set(x, 2, 104, slab);
        }
    }
    for x in (x0 + 3..=x1 - 3).step_by(6) {
        c.set(x, 1, 115, slab);
        c.set(x, 1, 98, slab);
    }
    for (x, z) in [(-20, 107), (20, 107), (-20, 97), (20, 97)] {
        c.set(x, 9, z, light);
    }

    // Habitat marker pads by each access path.
    let pads = [
        "minecraft:yellow_terracotta",
        "minecraft:light_blue_terracotta",
        "minecraft:green_terracotta",
        "minecraft:red_terracotta",
        "minecraft:cyan_terracotta",
        "minecraft:brown_terracotta",
    ];
    for (i, &(_, cx, cz, _, _, _)) in HABITATS.iter().enumerate() {
        let px = if cx < 0 { -52 } else { 52 };
        c.boxn(px - 1, px + 1, 0, 0, cz - 1, cz + 1, pads[i]);
    }
}

/// The visitor farm's sealed stable.
fn stable(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32) {
    let log = c.k("minecraft:stripped_oak_log[axis=y]");
    let plank = c.k("minecraft:oak_planks");
    let dark = c.k("minecraft:dark_oak_planks");
    let ds = c.k("minecraft:dark_oak_stairs[facing=south,half=bottom,shape=straight]");
    let dn = c.k("minecraft:dark_oak_stairs[facing=north,half=bottom,shape=straight]");
    let hay = c.k("minecraft:hay_block[axis=y]");
    let air = c.air();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
            if x == x0 || x == x1 || z == z0 || z == z1 {
                c.col(x, z, 1, 6, if corner || (x - x0) % 6 == 0 { log } else { plank });
            }
        }
    }
    pitched(c, x0, x1, z0, z1, 7, dark, ds, dn, plank);
    // Wide door to the paddock on the east, hay inside.
    c.fill(x1, x1, 1, 4, (z0 + z1) / 2 - 2, (z0 + z1) / 2 + 2, air);
    c.fill(x0 + 1, x0 + 3, 1, 2, z0 + 1, z0 + 3, hay);
    c.fill(x0 + 1, x0 + 3, 1, 1, z1 - 3, z1 - 1, hay);
}

fn court(c: &mut Canvas) {
    let paving = c.k("minecraft:packed_mud");
    let water = c.k("minecraft:water");
    let rim = c.k("minecraft:stone_bricks");
    for z in -11..=11i32 {
        for x in -11..=11i32 {
            let d = dist(x as f64, z as f64);
            if d <= 11.0 {
                c.set(x, 0, z, paving);
            }
            if d <= 2.0 {
                c.set(x, 0, z, water);
            } else if d <= 3.0 {
                c.set(x, 1, z, rim);
            }
        }
    }
    for (x, z) in [(7, 7), (-7, 7), (7, -7), (-7, -7)] {
        grounds::tree(c, x, z, false, 1);
    }
}
