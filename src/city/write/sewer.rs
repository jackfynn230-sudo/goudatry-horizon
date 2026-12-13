//! Sewer mains (spec §2.5): the `SEWER` carver pass, a port of Java's
//! `planRaisedSewerColumn`.
//!
//! Under every core road, centred on its line: a 7-wide, 6-high brick tube on a
//! deepslate-tile floor at street level −10 (`CityPlan::sewer_floor`, guarded to
//! stay ten below the street above), a 3-wide water channel between polished
//! andesite walkways, slab footbridges over the channel at every junction and
//! every 32 blocks, sea lanterns set in the roof, and two service runs along the
//! walls: a copper water main with lit inspection lamps every 16 on one side, an
//! oxidized copper gas main with an orange marker band on the other. Every
//! junction centre has a manhole: a laddered 3x3 shaft up to a copper trapdoor
//! flush with the street (skipped on half steps and where the street is too low).
//!
//! **Outfalls.** In a coastal city the mains discharge through barred culverts in
//! the quay wall (every 64 along the waterfront, maritime-frame z 24..=28).

use super::furniture::in_coast;
use super::street::{grade_at, Grid, Line};
use crate::city::types::{BlockSink, ChunkCtx, CityPlan, OverlayWriter};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:water",
    "minecraft:deepslate_tiles",
    "minecraft:stone_bricks",
    "minecraft:polished_andesite",
    "minecraft:polished_andesite_slab[type=bottom]",
    "minecraft:sea_lantern",
    "minecraft:exposed_copper",
    "minecraft:oxidized_copper",
    "minecraft:orange_concrete",
    "minecraft:redstone_lamp[lit=true]",
    "minecraft:ladder[facing=north]",
    "minecraft:waxed_copper_trapdoor[facing=north,half=top]",
    "minecraft:iron_bars",
];

const AIR: &str = "minecraft:air";
const WATER: &str = "minecraft:water";
const FLOOR: &str = "minecraft:deepslate_tiles";
const BRICK: &str = "minecraft:stone_bricks";
const WALK: &str = "minecraft:polished_andesite";
const BRIDGE: &str = "minecraft:polished_andesite_slab[type=bottom]";

/// The tube's half width (walls at `|d| = 4`) and its roof height above the floor.
const HALF: i32 = 4;
const ROOF: i32 = 7;

/// A main along `line` at this column: its floor (both lines of a junction share
/// the lower one, so the crossing is level).
fn floor_of(plan: &CityPlan, line: &Line) -> i32 {
    let (cx, cz) = line.world(plan, 0, line.along);
    let reference = plan.sewer_floor(cx, cz);
    match grade_at(plan, cx, cz) {
        Some((g, _)) => reference.min(g - 10),
        None => reference,
    }
}

/// Whether a main runs under (x, z): on a core road's centre band, away from the
/// landmark sites, the maritime district and the core edge.
fn main_at(plan: &CityPlan, line: &Line, x: i32, z: i32) -> bool {
    line.hw.is_some() && line.d.abs() <= HALF && plan.in_core(x, z) && plan.landmark_at(x, z).is_none() && !in_coast(plan, x, z)
}

pub struct Sewer;

impl OverlayWriter for Sewer {
    fn name(&self) -> &'static str {
        "sewer"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        for ctx in chunk.columns {
            let (x, z) = (ctx.x, ctx.z);
            if in_coast(plan, x, z) {
                outfall(plan, sink, x, z);
                continue;
            }
            if !plan.in_core(x, z) {
                continue;
            }
            let grid = Grid::at(plan, x, z);
            let mains: Vec<Line> = [grid.x, grid.z].into_iter().filter(|l| main_at(plan, l, x, z)).collect();
            if mains.is_empty() {
                continue;
            }
            let floor = mains.iter().map(|l| floor_of(plan, l)).min().unwrap_or(0);
            column(plan, sink, x, z, floor, &mains, &grid);
        }
    }
}

/// One sewer column.
fn column(plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32, floor: i32, mains: &[Line], grid: &Grid) {
    let roof = floor + ROOF;
    let junction = mains.len() == 2;
    // A wall only where no other main opens the side; the tube's dead end at the
    // core edge or a landmark is closed by the neighbouring column test.
    let wall = !junction && mains[0].d.abs() == HALF;
    let main = mains[0];
    let along_open = |step: i32| {
        let (nx, nz) = main.world(plan, main.d, main.along + step);
        main_at(plan, &Line::of(plan, main.axis, nx, nz), nx, nz)
    };
    let end = !junction && (!along_open(1) || !along_open(-1));
    sink.set([x, floor, z], FLOOR);
    sink.set([x, roof, z], BRICK);
    if wall || end {
        for y in floor + 1..roof {
            sink.set([x, y, z], BRICK);
        }
        return;
    }
    // Distance from the channel: the smaller across offset of the mains here.
    let d = mains.iter().map(|l| l.d.abs()).min().unwrap_or(0);
    let channel = d <= 1;
    sink.set([x, floor + 1, z], if channel { WATER } else { WALK });
    for y in floor + 2..roof {
        sink.set([x, y, z], AIR);
    }
    if channel {
        let bridge = if junction {
            mains.iter().any(|l| l.d.abs() == 3)
        } else {
            let cross = if main.axis == grid.x.axis { grid.z } else { grid.x };
            cross.clear() >= 6 && main.along.rem_euclid(32) <= 1
        };
        if bridge {
            sink.set([x, floor + 2, z], BRIDGE);
        }
    }
    if !junction {
        // Roof lanterns over the walkways, the service mains along the walls.
        if d == 2 && main.along.rem_euclid(12) == 0 {
            sink.set([x, roof, z], "minecraft:sea_lantern");
        }
        if main.d == 3 {
            let lamp = main.along.rem_euclid(16) == 0;
            sink.set([x, floor + 6, z], if lamp { "minecraft:redstone_lamp[lit=true]" } else { "minecraft:exposed_copper" });
        } else if main.d == -3 {
            sink.set([x, floor + 6, z], "minecraft:oxidized_copper");
            sink.set([x, floor + 5, z], "minecraft:orange_concrete");
        }
    } else {
        manhole(plan, sink, x, z, roof, mains);
    }
}

/// The junction manhole: a 3x3 brick shaft from the roof to the street, a ladder
/// on its south wall's pier and a copper trapdoor flush with the street.
fn manhole(plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32, roof: i32, mains: &[Line]) {
    let (dx, dz) = (mains[0].d, mains[1].d);
    let (ax, az) = if mains[0].axis == crate::city::types::Axis::X { (dx, dz) } else { (dz, dx) };
    if ax.abs() > 1 || az.abs() > 1 {
        return;
    }
    let (cx, cz) = (x - ax, z - az);
    let Some((g, false)) = grade_at(plan, cx, cz) else { return };
    if g <= roof + 1 {
        return;
    }
    if (ax, az) == (0, 0) {
        for y in roof - 4..g {
            sink.set([x, y, z], "minecraft:ladder[facing=north]");
        }
        sink.set([x, g, z], "minecraft:waxed_copper_trapdoor[facing=north,half=top]");
    } else if (ax, az) == (0, 1) {
        // The ladder's pier, from the channel bridge up into the shaft.
        for y in roof - 5..g {
            sink.set([x, y, z], BRICK);
        }
    } else {
        for y in roof..g {
            sink.set([x, y, z], BRICK);
        }
    }
}

/// A barred storm outfall in the quay wall.
fn outfall(plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32) {
    let Some(c) = plan.coast else { return };
    let (lx, lz) = c.frame.to_local(x, z);
    if !(24..=28).contains(&lz) || !(-350..=80).contains(&lx) || (lx + 350).rem_euclid(64) >= 5 {
        return;
    }
    let y = c.quay_y;
    sink.set([x, y - 1, z], BRICK);
    sink.set([x, y - 2, z], if lz == 28 { "minecraft:iron_bars" } else { WATER });
    sink.set([x, y - 3, z], BRICK);
}
