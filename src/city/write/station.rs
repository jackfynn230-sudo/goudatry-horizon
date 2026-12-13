//! Station interiors (spec §2.4 and `METROPOLITAN_STATION_INTERIORS_HANDOFF.md`):
//! tiled back walls with a route stripe, quartz piers, hanging strip lights,
//! double-sided route signs, benches facing the tracks and the busker's case.
//!
//! Coordinates are station-frame: `side` across the line (positive into the
//! entrance lot: +x on north-south lines, +z on east-west ones, as
//! `Station::at`), `along` along the line from the station core. The transfer
//! zone (`|along| <= 11`) and the stair approach (`21..=30`) stay clear, as do the
//! yellow platform lip and the boarding lane.

use super::street::facing_rot;
use crate::city::types::{BlockSink, Dir};

pub const BLOCKS: &[&str] = &[
    "minecraft:polished_deepslate",
    "minecraft:quartz_bricks",
    "minecraft:blue_concrete",
    "minecraft:purple_concrete",
    "minecraft:smooth_quartz",
    "minecraft:polished_andesite",
    "minecraft:smooth_stone",
    "minecraft:yellow_concrete",
    "goudatry:metro_strip_light[facing=north,lit=true]",
    "goudatry:metro_route_sign[facing=north]",
    "goudatry:metro_platform_bench[facing=north]",
    "goudatry:metro_busker_case[facing=north]",
];

/// The busker's case: side -9, along -18; the busker stands at side -8 facing the
/// track (a runtime spawn, spec §2.4).
pub const BUSKER_ALONG: i32 = -18;
pub const BUSKER_CASE_SIDE: i32 = -9;
#[allow(dead_code)] // Gameplay hook: the busker runtime reads it.
pub const BUSKER_POSITION_SIDE: i32 = -8;

/// The direction from a platform column towards the tracks.
pub fn toward_track(along_z: bool, side: i32) -> Dir {
    match (along_z, side > 0) {
        (true, true) => Dir::West,
        (true, false) => Dir::East,
        (false, true) => Dir::North,
        (false, false) => Dir::South,
    }
}

/// The platform surface at `floor + 1`: a yellow lip at `|side| = 3`, smooth stone
/// out to the back wall.
pub fn platform(sink: &mut dyn BlockSink, x: i32, z: i32, side: i32, floor: i32) {
    let d = side.abs();
    if (3..=9).contains(&d) {
        sink.set([x, floor + 1, z], if d == 3 { "minecraft:yellow_concrete" } else { "minecraft:smooth_stone" });
    }
}

/// The wall lining at `|side| = 10` and the end walls `|along| = end`, rises 1..=8.
/// `opening`: a tunnel throat passes here, so rises 1-5 stay open.
#[allow(clippy::too_many_arguments)]
pub fn lining(sink: &mut dyn BlockSink, x: i32, z: i32, side: i32, along: i32, end: i32, floor: i32, landmark: bool, opening: bool) {
    if side.abs() != 10 && along.abs() != end {
        return;
    }
    let stripe = if landmark { "minecraft:purple_concrete" } else { "minecraft:blue_concrete" };
    for rise in (if opening { 6 } else { 1 })..=8 {
        let tile = match rise {
            1 => "minecraft:polished_deepslate",
            3 => stripe,
            7 | 8 => "minecraft:smooth_quartz",
            _ => "minecraft:quartz_bricks",
        };
        sink.set([x, floor + rise, z], tile);
    }
}

/// The platform fixtures at one column (applied where `4 <= |side| < 10`).
#[allow(clippy::too_many_arguments)]
pub fn fixtures(sink: &mut dyn BlockSink, x: i32, z: i32, side: i32, along: i32, floor: i32, along_z: bool, buskers: bool, landmark: bool) {
    let distance = side.abs();
    if !(4..10).contains(&distance) || along.abs() >= if landmark { 28 } else { 34 } {
        return;
    }
    if along.abs() <= 11 || (21..=30).contains(&along) {
        return;
    }
    let track = facing_rot(toward_track(along_z, side));
    if distance == 7 || distance == 8 {
        let tile = if (along + distance).rem_euclid(4) < 2 { "minecraft:polished_andesite" } else { "minecraft:smooth_stone" };
        sink.set([x, floor + 1, z], tile);
    }
    if distance == 5 && along.rem_euclid(12) < 4 {
        sink.set_rotated([x, floor + 8, z], "goudatry:metro_strip_light[facing=north,lit=true]", track);
    }
    if distance == 6 && matches!(along, -20 | 12 | 32) {
        let face = if along_z { Dir::North } else { Dir::East };
        sink.set_rotated([x, floor + 8, z], "goudatry:metro_route_sign[facing=north]", facing_rot(face));
    }
    if distance == 9 && ((-30..=-28).contains(&along) || (13..=15).contains(&along)) {
        sink.set_rotated([x, floor + 2, z], "goudatry:metro_platform_bench[facing=north]", track);
    }
    if distance == 9 && (along == -24 || along == 17) {
        for rise in 2..=8 {
            sink.set([x, floor + rise, z], "minecraft:smooth_quartz");
        }
    }
    if buskers && side == BUSKER_CASE_SIDE && along == BUSKER_ALONG {
        sink.set_rotated([x, floor + 2, z], "goudatry:metro_busker_case[facing=north]", track);
    }
}
