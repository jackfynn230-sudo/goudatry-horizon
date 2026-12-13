//! The stair core (spec §4.3 "Stair core"; Java `MetropolitanStairwell`): a 9x7
//! core with a two-wide switchback in polished andesite stairs reaching every floor
//! and the roof, and the straight flights of houses and basements. Coordinates are
//! relative to the core centre (the building's centre x and its `stair_z`).

use super::bkeys::{face, k};
use crate::city::blocks::Blk;
use crate::city::types::Dir;

const HALF_WIDTH: i32 = 4;
const HALF_DEPTH: i32 = 3;

pub fn contains(x: i32, z: i32) -> bool {
    x.abs() <= HALF_WIDTH && z.abs() <= HALF_DEPTH
}

/// The two-block approaches kept clear east and west of the doorways.
pub fn approach(x: i32, z: i32) -> bool {
    z == 0 && x.abs() > HALF_WIDTH && x.abs() <= HALF_WIDTH + 2
}

fn wall(x: i32, z: i32) -> bool {
    x.abs() == HALF_WIDTH || z.abs() == HALF_DEPTH
}

fn doorway(x: i32, z: i32) -> bool {
    x.abs() == HALF_WIDTH && z == 0
}

/// The rail ring of an open (construction) deck around the core.
pub fn open_deck_rail(x: i32, z: i32) -> bool {
    contains(x, z) && wall(x, z) && !doorway(x, z)
}

/// Even floors climb east in lane z -2..-1, odd floors west in lane z 1..2.
fn lane(z: i32, east: bool) -> bool {
    if east { z == -2 || z == -1 } else { z == 1 || z == 2 }
}

/// Which rise a lane cell's tread stands at: `±x + 3` for 5-block storeys.
fn tread(x: i32, fh: i32, east: bool) -> i32 {
    let first_x = -fh / 2;
    (if east { x } else { -x }) - first_x + 1
}

fn stair(east: bool) -> Blk {
    face(k().polished_andesite_stairs, if east { Dir::East } else { Dir::West })
}

/// The floor slab at the core: the top tread replaces the slab, and the three treads
/// below it cut headroom through it (air).
pub fn floor_plate(x: i32, z: i32, floor: i32, fh: i32) -> Blk {
    let kk = k();
    if floor > 0 {
        let incoming_east = floor & 1 == 1;
        let t = tread(x, fh, incoming_east);
        if lane(z, incoming_east) {
            if t >= fh - 3 && t < fh {
                return kk.air;
            }
            if t == fh {
                return stair(incoming_east);
            }
        }
    }
    kk.smooth_stone
}

/// The core at `rise` (0 = the floor slab) of `floor`: `Some(air)` keeps a cell clear,
/// `None` when (x, z) is outside the core and its approaches.
pub fn interior(x: i32, z: i32, floor: i32, rise: i32, fh: i32) -> Option<Blk> {
    let kk = k();
    if approach(x, z) && rise <= 2 {
        return Some(if rise == 0 { kk.smooth_stone } else { kk.air });
    }
    if !contains(x, z) {
        return None;
    }
    if wall(x, z) || z == 0 && x.abs() <= 2 {
        if doorway(x, z) {
            if rise == 0 {
                return Some(kk.smooth_stone);
            }
            if rise <= 2 {
                return Some(kk.air);
            }
        }
        return Some(kk.stone_bricks);
    }
    if rise == 0 {
        return Some(floor_plate(x, z, floor, fh));
    }
    let east = floor & 1 == 0;
    if lane(z, east) && tread(x, fh, east) == rise {
        return Some(stair(east));
    }
    Some(kk.air)
}

/// A straight southbound flight: the stair at `rise == step`, three cells of air above
/// each tread (cutting any slab), `None` elsewhere.
pub fn straight_flight(step: i32, rise: i32, height: i32, facing: Dir) -> Option<Blk> {
    if step < 1 || step > height {
        return None;
    }
    if rise == step {
        return Some(face(k().polished_andesite_stairs, facing));
    }
    (rise > step && rise <= step + 3).then(|| k().air)
}

/// The roof enclosure over the core: frame walls with a glass band at rise 2, a slab
/// roof at rise 4 and an open doorway.
pub fn rooftop(x: i32, z: i32, rise: i32, frame: Blk, glass: Blk) -> Option<Blk> {
    if !contains(x, z) {
        return None;
    }
    if rise == 4 {
        return Some(k().smooth_stone_slab);
    }
    if !wall(x, z) || doorway(x, z) && rise <= 2 {
        return None;
    }
    Some(if rise == 2 && (x.abs() != HALF_WIDTH || z.abs() != HALF_DEPTH) { glass } else { frame })
}
