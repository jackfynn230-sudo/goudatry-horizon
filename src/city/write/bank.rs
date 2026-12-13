//! The bank branch (spec §4.12; Java `MetropolitanBankBranch`): a street-facing
//! lobby replacing the ground storey of an ordinary downtown or mixed-use building
//! in a box measured in the door frame (depth 0..10, side -7..8, rises 0..4). The
//! rest of the building is ordinary. Banks are never for sale.

use super::bkeys::k;
use super::building::Bld;
use crate::city::blocks::Blk;

pub const LOBBY_DEPTH: i32 = 10;

/// The bank's block at `rise` (0 = the floor), air to keep the aisles clear, or
/// `None` outside the box (the ordinary building).
pub fn state(b: &Bld, x: i32, z: i32, rise: i32) -> Option<Blk> {
    let (side, depth) = b.door_frame(x, z);
    if !(0..=LOBBY_DEPTH).contains(&depth) || !(-7..=8).contains(&side) || !(0..=4).contains(&rise) {
        return None;
    }
    let kk = k();
    let aisle = side == 0 || side == 1;
    let from_aisle = if side < 0 { -side } else { (side - 1).max(0) };
    if rise == 0 {
        return Some(if aisle || from_aisle == 7 || depth <= 2 { kk.polished_deepslate } else { kk.smooth_quartz });
    }
    if depth == 0 {
        if rise == 4 {
            // The chiseled header over the aisle is also the validation marker.
            return Some(if aisle {
                kk.chiseled_quartz
            } else if from_aisle == 2 {
                kk.sea_lantern
            } else {
                kk.waxed_oxidized_copper
            });
        }
        if aisle {
            return Some(kk.air);
        }
        if from_aisle == 1 || from_aisle >= 6 {
            return Some(kk.quartz_pillar);
        }
        return Some(if rise == 1 { kk.polished_deepslate } else { kk.light_blue_glass });
    }
    if from_aisle >= 6 {
        return Some(if rise == 1 { kk.polished_deepslate } else { kk.gray_glass });
    }
    if from_aisle >= 3 && depth == 6 {
        if rise == 1 {
            return Some(kk.smooth_quartz);
        }
        if rise == 2 && from_aisle != 4 {
            return Some(kk.light_blue_glass);
        }
    }
    if depth == LOBBY_DEPTH && from_aisle >= 3 {
        return Some(if rise == 1 { kk.polished_deepslate } else { kk.light_gray_glass });
    }
    if rise == 4 && from_aisle == 3 && (depth == 3 || depth == 8) {
        return Some(kk.sea_lantern);
    }
    Some(kk.air)
}

/// The bank's entrance column (hook `entrance`, spec §4.12), for the plan's queries.
#[allow(dead_code)]
pub fn entrance(b: &Bld) -> [i32; 3] {
    let (x, z) = b.door_point();
    [x, b.base + 1, z]
}
