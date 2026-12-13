//! The maritime district (spec §4.17): container terminal, loading warehouses,
//! freight lanes, container yard, promenade and footbridge, fish market, pier
//! pavilion, container cranes, cargo ships, marina, fishing vessels and the oil
//! platform. Everything here is a pure per-column function of the coastal local
//! position (`super::coast`'s frame, +Z seaward) and the natural ground; the coast
//! writer grades the column first and then calls [`write`].
//!
//! Vessels and the platform are drawn only on columns whose natural surface is
//! water. Heights: the quay surface is `quay` (sea + 2), so "rise r" is `quay + r`;
//! vessels count from `SEA_LEVEL`. The block palette lives in `super::coast`.

use crate::city::hash::{floor_mod, hash2};
use crate::city::types::Natural;
use crate::terrain::geography::SEA_LEVEL;

use super::coast::{Col, B};

const FREIGHT_AXIS: i32 = -98;
const CROSSING_X: i32 = 72;
const PROMENADE: i32 = -32;

// ---------------------------------------------------------------------------
// Zones
// ---------------------------------------------------------------------------

/// The freight lanes: the main axis, the landward feeder and the two warehouse spurs.
fn freight_lane(x: i32, z: i32) -> bool {
    (-355..=104).contains(&x) && (z - FREIGHT_AXIS).abs() <= 7
        || (92..=104).contains(&x) && (-334..=PROMENADE - 5).contains(&z)
        || ((x + 195).abs() <= 6 || (x + 56).abs() <= 6) && (-154..=FREIGHT_AXIS).contains(&z)
}

/// The loading apron in front of the warehouses.
fn warehouse_apron(x: i32, z: i32) -> bool {
    (-355..=-42).contains(&x) && (-154..=-133).contains(&z)
}

/// The promenade, the crossing walk to the freight lane and the marina pier.
pub(super) fn walkway(x: i32, z: i32) -> bool {
    (17..=249).contains(&x) && (z - PROMENADE).abs() <= 3
        || (x - CROSSING_X).abs() <= 3 && (-154..=PROMENADE).contains(&z)
        || (225..=237).contains(&x) && (PROMENADE..=36).contains(&z)
}

fn keep_stack_clear(x: i32, z: i32) -> bool {
    freight_lane(x, z) || warehouse_apron(x, z) || walkway(x, z)
}

// ---------------------------------------------------------------------------
// The column
// ---------------------------------------------------------------------------

/// Everything the district draws in one column. `developed` is true on graded quay
/// and pier columns (not the feeder ramp).
pub(super) fn write(col: &mut Col, seed: u64, quay: i32, lx: i32, lz: i32, natural: Natural, developed: bool) {
    warehouse(col, quay, lx, lz);
    container_yard(col, seed, quay, lx, lz);
    if developed {
        terminal_surface(col, quay, lx, lz);
    }
    cranes(col, quay, lx, lz);
    if natural.wet() {
        cargo_ship(col, seed, lx, lz, -245, 145, 40, 190, 0);
        cargo_ship(col, seed, lx, lz, -90, 225, 34, 160, 1);
        marina(col, lx, lz);
        fishing_vessels(col, lx, lz);
        oil_platform(col, lx, lz, natural);
    }
}

// ---------------------------------------------------------------------------
// Terminal
// ---------------------------------------------------------------------------

/// The two loading warehouses, 136 x 151, with brick walls, gray bands, seaward
/// loading doors, a staff door at the back and an interior of racking aisles.
fn warehouse(col: &mut Col, quay: i32, x: i32, z: i32) {
    if !(-305..=-155).contains(&z) {
        return;
    }
    let (min_x, max_x) = if (-345..=-210).contains(&x) {
        (-345, -210)
    } else if (-180..=-45).contains(&x) {
        (-180, -45)
    } else {
        return;
    };
    let edge = x == min_x || x == max_x || z == -305 || z == -155;
    if edge {
        let bay = (x - min_x).rem_euclid(18);
        for rise in 1..=14 {
            let loading_door = z == -155 && rise <= 5 && (5..=11).contains(&bay);
            let staff_door = z == -305 && rise <= 3 && (x - (min_x + max_x) / 2).abs() <= 1;
            if loading_door || staff_door {
                continue;
            }
            col.put(quay + rise, if rise % 5 == 0 { B::GRAY_CONCRETE } else { B::BRICKS });
        }
        // A lintel lamp over each loading door.
        if z == -155 && bay == 8 {
            col.put(quay + 6, B::SEA_LANTERN);
        }
    }
    col.put(quay + 15, B::LIGHT_GRAY_CONCRETE);
    if !edge {
        racking(col, quay, x, z, min_x);
    }
}

/// Pallet racking in aisles every 18, cross aisles every 24, sea-lantern lights.
fn racking(col: &mut Col, quay: i32, x: i32, z: i32, min_x: i32) {
    if z <= -291 || z >= -170 || (z + 305).rem_euclid(24) < 6 {
        return;
    }
    let aisle = (x - min_x).rem_euclid(18);
    if aisle <= 1 {
        col.put(quay + 1, B::POLISHED_DEEPSLATE);
        col.put(quay + 5, B::IRON_BLOCK);
        if z.rem_euclid(12) == 0 {
            col.run(quay + 2, quay + 8, B::GRAY_CONCRETE);
        } else {
            col.put(quay + 2, B::BROWN_TERRACOTTA);
            col.put(quay + 6, B::ORANGE_TERRACOTTA);
        }
    }
    if aisle == 8 && z.rem_euclid(12) == 3 {
        col.put(quay + 14, B::SEA_LANTERN);
    }
}

/// Blocks of 8 x 10 stacks every 18 x 14, 2-4 containers high, each 3 tall.
fn container_yard(col: &mut Col, seed: u64, quay: i32, x: i32, z: i32) {
    if !((-355..=90).contains(&x) && (-145..=-18).contains(&z)) || keep_stack_clear(x, z) {
        return;
    }
    let (bx, cx) = ((x + 355).div_euclid(18), (x + 355).rem_euclid(18));
    let (bz, cz) = ((z + 145).div_euclid(14), (z + 145).rem_euclid(14));
    if cx > 7 || cz > 9 {
        return;
    }
    const CARGO: [B; 5] = [B::RED_CONCRETE, B::BLUE_CONCRETE, B::ORANGE_CONCRETE, B::LIME_CONCRETE, B::YELLOW_CONCRETE];
    let stack = 2 + floor_mod(hash2(seed, bx as i64, bz as i64, 0xC0A5_7001), 3) as i32;
    let base = (x.div_euclid(18) + z.div_euclid(14)).rem_euclid(5) as usize;
    for tier in 0..stack {
        // Each container above the first is offset in the palette, so a stack reads
        // as separate boxes.
        let colour = CARGO[(base + 2 * tier as usize) % 5];
        col.run(quay + 1 + tier * 3, quay + 3 + tier * 3, colour);
    }
}

/// Lanes, aprons, the promenade, the footbridge, the fish market and the pavilion.
fn terminal_surface(col: &mut Col, quay: i32, x: i32, z: i32) {
    let lane = freight_lane(x, z);
    let apron = warehouse_apron(x, z);
    if lane || apron {
        let marking = lane
            && (z == FREIGHT_AXIS && x.rem_euclid(12) < 6
                || (x == 98 || x == -195 || x == -56) && z.rem_euclid(12) < 6)
            || apron && (x + 345).rem_euclid(18) == 4 && z < -138;
        col.put(quay, if marking { B::YELLOW_CONCRETE } else { B::GRAY_CONCRETE });
    }
    if walkway(x, z) && (z - FREIGHT_AXIS).abs() > 7 {
        let edging = z == PROMENADE - 3 || z == PROMENADE + 3;
        col.put(quay, if edging { B::POLISHED_ANDESITE } else { B::SPRUCE_PLANKS });
    }
    if (x - CROSSING_X).abs() <= 2 && (z - FREIGHT_AXIS).abs() <= 38 {
        footbridge(col, quay, x, z);
    }
    if (130..=215).contains(&x) && (PROMENADE + 9..=PROMENADE + 25).contains(&z) {
        market(col, quay, x, z);
    }
    if (225..=237).contains(&x) && (14..=26).contains(&z) {
        pavilion(col, quay, x, z);
    }
}

/// The 5-wide footbridge over the freight lane at x 72: deck at quay + 9, 26-block
/// ramps in half-block steps, glass railings with a sea lantern every 12.
fn footbridge(col: &mut Col, quay: i32, x: i32, z: i32) {
    const HALF_WIDTH: i32 = 2;
    const RAMP: i32 = 26;
    let shoulder = 7 + 5;
    let deck = quay + 9;
    let (start, end) = (FREIGHT_AXIS - shoulder - RAMP, FREIGHT_AXIS + shoulder + RAMP);
    let across = x - CROSSING_X;
    if z <= start || z >= end || across.abs() > HALF_WIDTH {
        return;
    }
    let offset = z - FREIGHT_AXIS;
    let step = (offset.abs() - shoulder).max(0);
    let rise = 2 * (deck - quay);
    let top = 2 * (deck + 1) - (step * rise + RAMP / 2) / RAMP;
    let floor_y = (top - 1).div_euclid(2);
    let half = top & 1 != 0;
    let railing = across.abs() == HALF_WIDTH;
    let side = offset.abs();
    if railing && (side == shoulder || side == shoulder + 12) {
        col.run(quay + 1, floor_y - 1, B::POLISHED_DEEPSLATE);
    }
    if floor_y > quay {
        col.put(floor_y, if half && !railing { B::STONE_BRICK_SLAB } else { B::STONE_BRICKS });
    }
    if railing && z > start + 2 && z < end - 2 {
        col.put(floor_y + 1, if offset.rem_euclid(12) == 0 { B::SEA_LANTERN } else { B::GLASS_GRAY });
    }
}

/// Stalls every 14 (10 x 9) on stripped-spruce posts under striped canopies.
fn market(col: &mut Col, quay: i32, x: i32, z: i32) {
    let stall = (x - 130).rem_euclid(14);
    let depth = z - PROMENADE - 9;
    if stall > 9 || depth > 8 {
        return;
    }
    if (stall == 0 || stall == 9) && (depth == 0 || depth == 8) {
        col.run(quay + 1, quay + 3, B::STRIPPED_SPRUCE_LOG);
    }
    let colour = match (x - 130).div_euclid(14) % 3 {
        0 => B::BLUE_WOOL,
        1 => B::GREEN_WOOL,
        _ => B::RED_WOOL,
    };
    col.put(quay + 4, if stall % 2 == 0 { colour } else { B::WHITE_WOOL });
    if depth == 2 && (2..=7).contains(&stall) {
        col.put(quay + 1, B::SPRUCE_SLAB);
    } else if depth == 7 && (2..=7).contains(&stall) {
        col.put(quay + 1, B::BROWN_TERRACOTTA);
    } else if depth == 4 && stall == 4 {
        col.put(quay + 3, B::SEA_LANTERN);
    }
}

/// The pier pavilion: dark-oak posts, a slab roof and benches along the sides.
fn pavilion(col: &mut Col, quay: i32, x: i32, z: i32) {
    let post = x == 225 || x == 237;
    if post && z.rem_euclid(6) == 2 {
        col.run(quay + 1, quay + 4, B::STRIPPED_DARK_OAK_LOG);
    }
    col.put(quay + 5, B::DARK_OAK_SLAB);
    if post && z.rem_euclid(6) == 5 {
        col.put(quay + 1, B::SPRUCE_SLAB);
    }
}

/// Three container cranes: four 38-tall legs, a top frame, a 5-wide boom running out
/// over the water at + 39 and a hoist line at z 105.
fn cranes(col: &mut Col, quay: i32, x: i32, z: i32) {
    for anchor in [-320, -175, -30] {
        let dx = (x - anchor).abs();
        if dx == 18 && (z == -4 || z == 20) {
            col.run(quay + 1, quay + 38, B::YELLOW_CONCRETE);
        }
        if dx <= 18 && (-4..=20).contains(&z) && (z == -4 || z == 20 || dx == 18) {
            col.put(quay + 38, B::YELLOW_CONCRETE);
        }
        if dx <= 2 && (20..=122).contains(&z) {
            col.put(quay + 39, B::YELLOW_CONCRETE);
            if z == 105 {
                col.run(quay + 17, quay + 38, B::IRON_BARS);
            }
            // The operator's cab under the boom, just past the quay edge.
            if (28..=32).contains(&z) {
                col.put(quay + 36, B::WHITE_CONCRETE);
                col.put(quay + 37, if dx == 2 || z == 28 || z == 32 { B::GLASS_BLUE } else { B::WHITE_CONCRETE });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Water
// ---------------------------------------------------------------------------

/// A cargo ship centred at (cx, cz), `width` x `length`, stern bridge landward.
#[allow(clippy::too_many_arguments)]
fn cargo_ship(col: &mut Col, seed: u64, x: i32, z: i32, cx: i32, cz: i32, width: i32, length: i32, variant: i32) {
    let sea = SEA_LEVEL;
    let (dx, dz) = (x - cx, z - cz);
    let (half_w, half_l) = (width / 2, length / 2);
    if dz.abs() > half_l || dx.abs() > half_w {
        return;
    }
    let tapered = (half_w - (dz.abs() - half_l + 18).max(0)).max(3);
    if dx.abs() > tapered {
        return;
    }
    let hull_edge = dx.abs() >= tapered - 2 || dz.abs() >= half_l - 2;
    for rise in -3..=4 {
        if rise <= 0 || hull_edge {
            col.put(sea + rise, if rise <= -1 { B::RED_CONCRETE } else { B::BLACK_CONCRETE });
        }
    }
    col.put(sea + 5, B::SMOOTH_STONE);
    if dz.abs() >= half_l - 3 {
        for rise in 1..=8 {
            col.put(sea + rise, if rise <= 4 { B::BLACK_CONCRETE } else { B::WHITE_CONCRETE });
        }
    }
    let bridge = dx.abs() <= half_w - 4 && dz <= -half_l + 34;
    if bridge {
        let edge = dx.abs() >= half_w - 6 || dz == -half_l + 4 || dz == -half_l + 33;
        if edge {
            for rise in 6..=14 {
                col.put(sea + rise, if rise == 10 { B::GLASS_BLUE } else { B::WHITE_CONCRETE });
            }
        }
        col.put(sea + 15, B::WHITE_CONCRETE);
    } else if dx.abs() <= half_w - 5 && (dz + half_l).rem_euclid(14) <= 8 {
        // One or two containers per bay and row of four, checkered blue/orange.
        let bay = (dz + half_l).div_euclid(14);
        let row = (dx + half_w).div_euclid(4);
        let tiers = 1 + floor_mod(hash2(seed, (bay * 16 + row) as i64, variant as i64, 0x5419_C0A5), 2) as i32;
        let colour = if (bay + row + variant) % 2 == 0 { B::BLUE_CONCRETE } else { B::ORANGE_CONCRETE };
        col.run(sea + 6, sea + 5 + tiers * 3, colour);
    }
}

/// The marina: a dark-oak main pier, finger piers every 52 on fence piles and 25
/// moored sailboats.
fn marina(col: &mut Col, x: i32, z: i32) {
    if !((125..=360).contains(&x) && (25..=360).contains(&z)) {
        return;
    }
    let sea = SEA_LEVEL;
    let main_pier = (232..=238).contains(&x) && z <= 330;
    let finger = z >= 80 && (z - 80).rem_euclid(52) <= 4 && (150..=330).contains(&x);
    if main_pier || finger {
        col.put(sea + 1, B::DARK_OAK_PLANKS);
        if (x + z).rem_euclid(12) == 0 {
            col.run(sea - 5, sea, B::DARK_OAK_FENCE);
        }
    }
    for boat_x in [170, 205, 265, 300, 335] {
        let berth = (z - 92).div_euclid(52);
        let (dx, dz) = (x - boat_x, z - (104 + berth * 52));
        if !(0..=4).contains(&berth) || dx.abs() > 5 || dz.abs() > 14 {
            continue;
        }
        let width = (5 - (dz.abs() - 9).max(0)).max(1);
        if dx.abs() <= width {
            col.put(sea, B::WHITE_CONCRETE);
            if dx.abs() == width || dz.abs() >= 12 {
                col.put(sea + 1, B::WHITE_CONCRETE);
            } else {
                col.put(sea + 1, B::SPRUCE_SLAB);
            }
        }
        if dx == 0 && dz == 0 {
            col.run(sea + 2, sea + 18, B::OAK_FENCE);
        }
        // A triangular mainsail abaft the mast and a smaller jib before it.
        if dx == 0 && (1..=8).contains(&dz) {
            col.run(sea + 4, sea + 17 - 2 * dz, B::WHITE_WOOL);
        }
        if dx == 0 && (-6..=-1).contains(&dz) {
            col.run(sea + 4, sea + 14 - 2 * dz.abs(), B::WHITE_WOOL);
        }
    }
}

/// Three fishing vessels: a dark-oak deck, a white gunwale and a wheelhouse.
fn fishing_vessels(col: &mut Col, x: i32, z: i32) {
    let sea = SEA_LEVEL;
    for (vx, vz) in [(90, 430), (-40, 510), (300, 500)] {
        let (dx, dz) = (x - vx, z - vz);
        if dx.abs() > 7 || dz.abs() > 18 {
            continue;
        }
        let width = (7 - (dz.abs() - 12).max(0)).max(2);
        if dx.abs() <= width {
            col.put(sea, B::BLACK_CONCRETE);
            col.put(sea + 1, B::DARK_OAK_PLANKS);
            if dx.abs() == width || dz.abs() >= 16 {
                col.put(sea + 2, B::WHITE_CONCRETE);
            }
        }
        if dx.abs() <= 3 && (-8..=3).contains(&dz) {
            col.put(sea + 3, B::WHITE_CONCRETE);
            col.put(sea + 4, B::GLASS_BLUE);
            col.put(sea + 5, B::WHITE_CONCRETE);
        }
        // A net boom astern.
        if dx == 0 && dz == 10 {
            col.run(sea + 2, sea + 9, B::OAK_FENCE);
        }
    }
}

/// The oil platform: four legs to the sea floor, an iron deck, a concrete upper
/// deck, a tapering derrick ringed in red and a mast with a lamp.
fn oil_platform(col: &mut Col, x: i32, z: i32, natural: Natural) {
    let sea = SEA_LEVEL;
    let (dx, dz) = (x - 120, z - 690);
    if dx.abs() > 34 || dz.abs() > 34 {
        return;
    }
    if dx.abs() == 25 && dz.abs() == 25 {
        col.run((sea - 18).min(natural.ground + 1), sea + 16, B::YELLOW_CONCRETE);
    }
    if dx.abs() <= 32 && dz.abs() <= 32 {
        col.put(sea + 16, B::IRON_BLOCK);
        if dx.abs() <= 21 && dz.abs() <= 21 {
            col.put(sea + 17, B::GRAY_CONCRETE);
        }
    }
    for rise in 18..=52 {
        let taper = (10 - (rise - 18) / 4).max(2);
        let frame = dx.abs() == taper && dz.abs() <= taper || dz.abs() == taper && dx.abs() <= taper;
        if frame && (rise % 4 == 0 || dx.abs() == taper && dz.abs() == taper) {
            col.put(sea + rise, B::RED_CONCRETE);
        }
    }
    if dx == 0 && dz == 0 {
        col.run(sea + 18, sea + 58, B::IRON_BARS);
        col.put(sea + 59, B::REDSTONE_LAMP);
    }
}
