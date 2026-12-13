//! Street furniture (spec §5.1) and the residential utility poles (spec §2.5).
//! Core streets only, never the fringe.
//!
//! **Where.** A furniture column is on a sidewalk (never the roadway), at least
//! 24 blocks inside the core edge, and not on a landmark, the maritime district, a
//! service site's lot or a subway entrance ([`ok`]). The sidewalk's three columns
//! count out from the road: curb (`hw+1`), middle (`hw+2`) and facade (`hw+3`,
//! always kept clear for doors).
//!
//! **What.**
//! - Bus shelters (`city_bus_shelter`, 4x3x2) on primary roads at
//!   `floorMod(along - 20, 96) <= 3`, over the curb and middle columns, on one level.
//! - Curb pieces, first match wins: hydrant (`along % 48 == 0`, facing the road),
//!   litter bin (`(along-4) % 32`), post box (`(along-12) % 64`) and phone booth
//!   (`(along-44) % 128`), facing the sidewalk. Half-step columns use `step=base`
//!   below and `step=upper` above.
//! - Street trees (an addition, spec §5.1 "gaps"): oaks in moss pits on the middle
//!   column of avenues and arterials, every 32 blocks, outside industrial districts.
//! - Parked cars (an addition): block-built cars in the curbside lane of 23- and
//!   31-wide roads, clear of junctions, hydrants and bus stops.
//! - Utility poles (`UtilityPoles`, the `UTILITIES` overlay): timber poles with a
//!   crossarm on residential two-lane streets.
//!
//! Multi-column objects (shelters, trees, cars, poles) are validated from the plan
//! alone, so neighbouring chunks agree on every one of them.

use super::street::{facing_rot, grade_at, Grid, Line};
use crate::city::hash::{hash2, unit};
use crate::city::types::{
    Axis, BlockSink, ChunkCtx, CityPlan, ColumnCtx, District, LotUse, OverlayWriter, Owner, Rot, CORE_HALF,
};

/// Vanilla blocks of trees, cars and poles.
pub const BLOCKS: &[&str] = &[
    "minecraft:moss_block",
    "minecraft:oak_log[axis=y]",
    "minecraft:oak_leaves[persistent=true]",
    "minecraft:gray_stained_glass",
    "minecraft:red_concrete",
    "minecraft:blue_concrete",
    "minecraft:white_concrete",
    "minecraft:black_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:yellow_concrete",
    "minecraft:green_concrete",
    "minecraft:orange_concrete",
    "minecraft:stripped_spruce_log[axis=y]",
    "minecraft:spruce_fence[east=true]",
    "minecraft:spruce_fence[west=true]",
    "minecraft:lightning_rod[facing=up]",
];

/// Salts of this module's rolls.
const SALT_CAR: u64 = 0x7C3A_91E5_04B2_D86F;

/// The name of a furniture part authored facing north: `part` is the authored
/// cell (anchor at 0, 0, 0; `None` for one-block pieces), `step` the half-step
/// state, `extra` any other property (`signal=red`).
pub fn piece_name(id: &str, part: Option<(i32, i32, i32)>, step: Option<&str>, extra: Option<&str>) -> String {
    let mut s = format!("goudatry:{id}[facing=north");
    if let Some((x, y, z)) = part {
        if (x, y, z) == (0, 0, 0) {
            s.push_str(",part=anchor");
        } else {
            s.push_str(&format!(",part=x{x}_y{y}_z{z}"));
        }
    }
    if let Some(step) = step {
        s.push_str(",step=");
        s.push_str(step);
    }
    if let Some(extra) = extra {
        s.push(',');
        s.push_str(extra);
    }
    s.push(']');
    s
}

/// The `step` state of a sidewalk piece's block `dy` above its base.
fn step(half: bool, dy: i32) -> &'static str {
    match (half, dy) {
        (false, _) => "none",
        (true, 0) => "base",
        (true, _) => "upper",
    }
}

/// Inside the maritime district's footprint.
pub fn in_coast(plan: &CityPlan, x: i32, z: i32) -> bool {
    plan.coast.is_some_and(|c| {
        let (lx, lz) = c.frame.to_local(x, z);
        c.local.contains(lx, lz)
    })
}

/// A valid street-furniture column (spec §5.1): 24 blocks inside the core edge,
/// and not on a landmark, the maritime district, a reserved or service lot, or a
/// subway entrance. (Sidewalk placement is each caller's own test.)
pub fn ok(plan: &CityPlan, x: i32, z: i32) -> bool {
    plan.cheb(x, z) <= CORE_HALF - 24
        && plan.landmark_at(x, z).is_none()
        && !in_coast(plan, x, z)
        && !matches!(plan.lot(plan.lot_at(x, z)).use_, LotUse::Service(_) | LotUse::Reserved(_))
        && !super::entrance::occupies(plan, x, z)
}

/// The line of `grid` on `axis`.
fn on_axis(grid: &Grid, axis: Axis) -> (Line, Line) {
    match axis {
        Axis::X => (grid.x, grid.z),
        Axis::Z => (grid.z, grid.x),
    }
}

/// Whether (x, z) is on sidewalk column 1..=`max` of `line` (same line, same
/// side), far enough from any junction (`cross.clear() > gap`) and a furniture column.
fn sidewalk_ok(plan: &CityPlan, line: &Line, x: i32, z: i32, max: i32, gap: i32) -> bool {
    let (l, cross) = on_axis(&Grid::at(plan, x, z), line.axis);
    l.index == line.index
        && l.d.signum() == line.d.signum()
        && l.sidewalk_column().is_some_and(|c| c <= max)
        && cross.clear() > gap
        && ok(plan, x, z)
}

pub struct StreetFurniture;

impl OverlayWriter for StreetFurniture {
    fn name(&self) -> &'static str {
        "street_furniture"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        for ctx in chunk.columns {
            let (x, z) = (ctx.x, ctx.z);
            if chunk.owner(x, z) != Some(Owner::Street) || !plan.in_core(x, z) {
                continue;
            }
            let grid = Grid::at(plan, x, z);
            if !grid.band() {
                continue;
            }
            for (line, cross) in grid.pairs() {
                let Some(hw) = line.hw else { continue };
                if line.road() {
                    if !cross.road() && hw >= 11 {
                        parked_car(plan, sink, ctx, &line);
                    }
                    continue;
                }
                let Some(col) = line.sidewalk_column() else { continue };
                if cross.clear() <= 8 || !ok(plan, x, z) {
                    continue;
                }
                if hw >= 15 && col <= 2 && (line.along - 20).rem_euclid(96) <= 3 {
                    bus_shelter(plan, sink, ctx, &line);
                    continue;
                }
                if hw >= 11 {
                    tree(plan, sink, ctx, &line, col);
                }
                if col == 1 {
                    curb_piece(sink, ctx, &line);
                }
            }
        }
    }
}

/// The curb column's hydrant, bin, post box or phone booth, if this is its spot.
fn curb_piece(sink: &mut dyn BlockSink, ctx: &ColumnCtx, line: &Line) {
    let a = line.along;
    let outward = line.outward();
    let (id, front, tall) = if a.rem_euclid(48) == 0 {
        ("city_fire_hydrant", outward.opposite(), false)
    } else if (a - 4).rem_euclid(32) == 0 {
        ("city_litter_bin", outward, false)
    } else if (a - 12).rem_euclid(64) == 0 {
        ("city_post_box", outward, true)
    } else if (a - 44).rem_euclid(128) == 0 {
        ("city_phone_booth", outward, true)
    } else {
        return;
    };
    let rot = facing_rot(front);
    if tall {
        for dy in 0..2 {
            let name = piece_name(id, Some((0, dy, 0)), Some(step(ctx.half, dy)), None);
            sink.set_rotated([ctx.x, ctx.grade + 1 + dy, ctx.z], &name, rot);
        }
    } else {
        let name = piece_name(id, None, Some(step(ctx.half, 0)), None);
        sink.set_rotated([ctx.x, ctx.grade + 1, ctx.z], &name, rot);
    }
}

/// This column's blocks of a bus shelter: 4 along by 2 deep (curb and middle
/// columns), opening to the road, all on one level and one half-step state.
fn bus_shelter(plan: &CityPlan, sink: &mut dyn BlockSink, ctx: &ColumnCtx, line: &Line) {
    let Some(hw) = line.hw else { return };
    let rot = facing_rot(line.outward().opposite());
    // Local +x runs with +along or against it; the anchor is local (0, 0).
    let (ux, uz) = rot.to_world(1, 0);
    let with_along = match line.axis {
        Axis::X => uz > 0,
        Axis::Z => ux > 0,
    };
    let start = line.along - (line.along - 20).rem_euclid(96);
    let anchor_along = if with_along { start } else { start + 3 };
    let (ax, az) = line.world(plan, line.d.signum() * (hw + 1), anchor_along);
    let Some((g, half)) = grade_at(plan, ax, az) else { return };
    for px in 0..4 {
        for pz in 0..2 {
            let (dx, dz) = rot.to_world(px, pz);
            let (cx, cz) = (ax + dx, az + dz);
            if !sidewalk_ok(plan, line, cx, cz, 2, 8) || grade_at(plan, cx, cz) != Some((g, half)) {
                return;
            }
        }
    }
    let (px, pz) = rot.to_local(ctx.x - ax, ctx.z - az);
    for py in 0..3 {
        let name = piece_name("city_bus_shelter", Some((px, py, pz)), Some(step(half, py)), None);
        sink.set_rotated([ctx.x, g + 1 + py, ctx.z], &name, rot);
    }
}

/// This column's part of a street tree whose trunk stands on the middle column
/// at `floorMod(along - 16, 32) == 0`. The canopy stays over the sidewalk.
fn tree(plan: &CityPlan, sink: &mut dyn BlockSink, ctx: &ColumnCtx, line: &Line, col: i32) {
    let Some(hw) = line.hw else { return };
    let k = (line.along - 16).rem_euclid(32);
    let off = match k {
        0..=2 => k,
        30..=31 => k - 32,
        _ => return,
    };
    let (ax, az) = line.world(plan, line.d.signum() * (hw + 2), line.along - off);
    if !sidewalk_ok(plan, line, ax, az, 2, 8) || plan.lot(plan.lot_at(ax, az)).district == District::Industrial {
        return;
    }
    let Some((g, _)) = grade_at(plan, ax, az) else { return };
    let across = col - 2;
    let (x, z) = (ctx.x, ctx.z);
    const LEAVES: &str = "minecraft:oak_leaves[persistent=true]";
    if across == 0 && off == 0 {
        sink.set([x, g, z], "minecraft:moss_block");
        for y in g + 1..=g + 4 {
            sink.set([x, y, z], "minecraft:oak_log[axis=y]");
        }
    } else if !(off.abs() == 2 && across.abs() == 1) {
        sink.set([x, g + 4, z], LEAVES);
    }
    if !(off.abs() == 2 && across.abs() == 1) {
        sink.set([x, g + 5, z], LEAVES);
    }
    if off.abs() <= 1 && !(off.abs() == 1 && across.abs() == 1) {
        sink.set([x, g + 6, z], LEAVES);
    }
    if off == 0 && across == 0 {
        sink.set([x, g + 7, z], LEAVES);
    }
}

/// Car body colours, picked per car.
const CAR_COLOURS: [&str; 8] = [
    "minecraft:red_concrete",
    "minecraft:blue_concrete",
    "minecraft:white_concrete",
    "minecraft:black_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:yellow_concrete",
    "minecraft:green_concrete",
    "minecraft:orange_concrete",
];

/// This column's part of a parked car: 4 along by 2 across in the curbside lane
/// (`|d|` = `hw-2`, `hw-1`), in 12-block bays, about one bay in five taken.
fn parked_car(plan: &CityPlan, sink: &mut dyn BlockSink, ctx: &ColumnCtx, line: &Line) {
    let Some(hw) = line.hw else { return };
    let a = line.d.abs();
    if a != hw - 2 && a != hw - 1 {
        return;
    }
    let bay = line.along.div_euclid(12);
    let k = line.along - bay * 12;
    if !(4..=7).contains(&k) {
        return;
    }
    let sign = line.d.signum();
    let axis_salt = match line.axis {
        Axis::X => 0x51u64,
        Axis::Z => 0xA3u64,
    };
    let h = hash2(plan.layout_seed ^ SALT_CAR ^ axis_salt, i64::from(line.index * 2 + i32::from(sign > 0)), i64::from(bay), 0);
    if unit(h) >= 0.2 {
        return;
    }
    let first = bay * 12 + 4;
    // Never at a hydrant or a bus stop.
    for along in first - 2..=first + 5 {
        if along.rem_euclid(48) == 0 || (hw >= 15 && (along - 20).rem_euclid(96) <= 3) {
            return;
        }
    }
    let (kx, kz) = line.world(plan, sign * (hw + 2), first + 1);
    if !ok(plan, kx, kz) {
        return;
    }
    let Some((g, false)) = grade_at(plan, ctx.x, ctx.z) else { return };
    for along in first..first + 4 {
        for d in [hw - 2, hw - 1] {
            let (cx, cz) = line.world(plan, sign * d, along);
            let (l, cross) = on_axis(&Grid::at(plan, cx, cz), line.axis);
            if l.index != line.index
                || cross.clear() <= 10
                || plan.cheb(cx, cz) > CORE_HALF - 24
                || plan.landmark_at(cx, cz).is_some()
                || in_coast(plan, cx, cz)
                || grade_at(plan, cx, cz) != Some((g, false))
            {
                return;
            }
        }
    }
    let colour = CAR_COLOURS[((h >> 20) % 8) as usize];
    sink.set([ctx.x, g + 1, ctx.z], colour);
    if k == 5 || k == 6 {
        sink.set([ctx.x, g + 2, ctx.z], "minecraft:gray_stained_glass");
    }
}

/// Timber utility poles on residential two-lane streets (spec §2.5 "Residential
/// streets get visible utility poles"): middle column, every 48 blocks.
pub struct UtilityPoles;

impl OverlayWriter for UtilityPoles {
    fn name(&self) -> &'static str {
        "utility_poles"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        for ctx in chunk.columns {
            let (x, z) = (ctx.x, ctx.z);
            if chunk.owner(x, z) != Some(Owner::Street) || !plan.in_core(x, z) {
                continue;
            }
            for (line, _) in Grid::at(plan, x, z).pairs() {
                if line.hw != Some(5) || line.sidewalk_column() != Some(2) {
                    continue;
                }
                let k = (line.along - 24).rem_euclid(48);
                let off = match k {
                    0 | 1 => k,
                    47 => -1,
                    _ => continue,
                };
                let (ax, az) = line.world(plan, line.d.signum() * 7, line.along - off);
                if !sidewalk_ok(plan, &line, ax, az, 2, 8)
                    || plan.lot(plan.lot_at(ax, az)).district != District::Residential
                {
                    continue;
                }
                let Some((g, _)) = grade_at(plan, ax, az) else { continue };
                if off == 0 {
                    for y in g + 1..=g + 7 {
                        sink.set([x, y, z], "minecraft:stripped_spruce_log[axis=y]");
                    }
                } else {
                    // The crossarm, authored for an east-west street and turned.
                    let rot = if line.axis == Axis::Z { Rot::R0 } else { Rot::R90 };
                    let arm = if off < 0 { "minecraft:spruce_fence[east=true]" } else { "minecraft:spruce_fence[west=true]" };
                    sink.set_rotated([x, g + 7, z], arm, rot);
                    sink.set([x, g + 8, z], "minecraft:lightning_rod[facing=up]");
                }
            }
        }
    }
}

