//! Facades (spec §4.3 "Facade bay grammar", "Civic front facades"): pilasters at
//! corners and every 7th column, floor bands with an accent every fourth, two
//! window rows per storey, spandrels, and the 2x3 entrance with a frame header and
//! jambs. A column is facade at height `rel` when a neighbour is shorter, so every
//! setback is a real facade.

use super::bkeys::k;
use super::building::Bld;
use super::rooms::FH;
use crate::city::blocks::Blk;
use crate::city::types::{Civic, District, Massing};

/// The facade block at `rel` above the base; air for openings.
pub fn state(b: &Bld, x: i32, z: i32, rel: i32) -> Blk {
    let kk = k();
    // The entrance comes first, so no civic treatment can cover it (spec §8.5 fire station fix).
    if rel <= 3 && (b.entrance_column(x, z, false) || b.courtyard() && b.entrance_column(x, z, true)) {
        return kk.air;
    }
    if let Some(c) = civic(b, x, z, rel) {
        return c;
    }
    let (lat, depth) = b.door_frame(x, z);
    if depth == 0 {
        if rel == 4 && (0..=1).contains(&lat) || rel <= 4 && (lat == -1 || lat == 2) {
            return b.pal.frame;
        }
    }
    let faces_x = b.height_at(x - 1, z) < rel || b.height_at(x + 1, z) < rel;
    let faces_z = b.height_at(x, z - 1) < rel || b.height_at(x, z + 1) < rel;
    let corner = if b.massing() == Massing::ChamferedTower {
        (x == b.min_x || x == b.max_x) && (z == b.min_z || z == b.max_z)
    } else {
        faces_x && faces_z
    };
    let along = if faces_x { z - b.min_z } else { x - b.min_x };
    let within = rel % FH;
    let floor = rel / FH;
    let pilaster = corner || along.rem_euclid(7) == 0;
    let floor_band = within == 0;
    let accent = floor_band && floor > 0 && (floor as u64).wrapping_add(b.hash() >> 42) % 4 == 0;
    let window = (2..=3).contains(&within) && (b.district() == District::Skyline || (along as i64 + (b.hash() >> 25) as i64).rem_euclid(6) != 0);
    if pilaster {
        b.pal.frame
    } else if accent {
        b.pal.accent
    } else if floor_band {
        b.pal.frame
    } else if window {
        b.pal.glass
    } else {
        b.pal.wall
    }
}

/// The civic front-facade treatments, on the door facade only.
fn civic(b: &Bld, x: i32, z: i32, rel: i32) -> Option<Blk> {
    let c = b.civic()?;
    let (lat, depth) = b.door_frame(x, z);
    if depth != 0 {
        return None;
    }
    let kk = k();
    match c {
        Civic::Fire if (1..=4).contains(&rel) && lat.abs() <= 11 => {
            // Apparatus bays 5 wide every 7: real openings onto the engine hall,
            // a light-grey roller-door housing over each.
            let bay = (lat + 11).rem_euclid(7);
            Some(if bay <= 4 {
                if rel <= 3 { kk.air } else { kk.light_gray_concrete }
            } else {
                kk.red_concrete
            })
        }
        Civic::Police if rel == 4 => Some(kk.blue_concrete),
        Civic::Hospital if lat.abs() <= 4 && (6..=12).contains(&rel) => {
            (lat.abs() <= 1 || (8..=10).contains(&rel)).then_some(kk.red_concrete)
        }
        Civic::Library if (1..=4).contains(&rel) && (lat + 12).rem_euclid(6) >= 2 => Some(kk.light_blue_glass),
        Civic::Courthouse if (1..=6).contains(&rel) && (lat + 18).rem_euclid(5) == 0 => Some(kk.quartz_pillar),
        Civic::Museum if (4..=8).contains(&rel) && lat.abs() <= 12 => {
            Some(if lat.abs() >= 9 { kk.polished_blackstone } else { kk.tinted_glass })
        }
        _ => None,
    }
}
