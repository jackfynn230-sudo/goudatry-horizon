//! Rooftops of full-height columns (spec §4.3 "Rooftops", §4.18 "Roof programme"):
//! the stair enclosure, skyline spires, civic helipads and the fire siren, the
//! building's roof programme (garden, hot tub, water tower, skylight, pavilion),
//! the street-detail programme (mechanical plant, water tank, garden) and HVAC.
//! Every piece sits on full-height columns with an inset, so setbacks never leave
//! floating props.

use super::bkeys::k;
use super::building::Bld;
use super::rooms::FH;
use super::stairwell;
use crate::city::types::{BlockSink, Civic, District, Plot};

pub fn column(b: &Bld, x: i32, z: i32, sink: &mut dyn BlockSink) {
    let kk = k();
    let roof = b.top();
    let (dx, dz) = (x - b.cx, z - b.cz);
    let access_z = z - b.stair_z;
    let put = |sink: &mut dyn BlockSink, rise: i32, blk| sink.put([x, roof + rise, z], blk);

    if b.district() == District::Skyline && dx == 0 && dz == 0 {
        // The enclosure occupies the roof centre: the spire stands on its cap.
        let spire_base = if stairwell::contains(dx, access_z) { 4 } else { 0 };
        let height = 10 + ((b.hash() >> 43) % 18) as i32;
        for rise in 1..=height {
            put(sink, spire_base + rise, if rise < 4 { b.pal.frame } else { kk.iron_bars });
        }
        put(sink, spire_base + height + 1, kk.redstone_torch);
    }
    if stairwell::contains(dx, access_z) {
        let plate = stairwell::floor_plate(dx, access_z, b.h / FH, FH);
        if plate != kk.smooth_stone {
            put(sink, 0, plate);
        }
        for rise in 1..=4 {
            if let Some(s) = stairwell::rooftop(dx, access_z, rise, b.pal.frame, b.pal.glass) {
                put(sink, rise, s);
            }
        }
        return;
    }
    if stairwell::approach(dx, access_z) {
        return;
    }

    if let Some(c) = b.civic() {
        let (px, pz) = (x - (b.cx - 8), z - (b.cz + 6));
        if matches!(c, Civic::Police | Civic::Hospital) && px.abs() <= 5 && pz.abs() <= 5 {
            if px * px + pz * pz <= 25 && full_rect(b, Plot::new(b.cx - 13, b.cz + 1, b.cx - 3, b.cz + 11)) {
                let letter = px.abs() == 2 && pz.abs() <= 3 || pz == 0 && px.abs() <= 2;
                let ground = if c == Civic::Hospital { kk.red_concrete } else { kk.blue_concrete };
                put(sink, 1, if letter { kk.white_concrete } else { ground });
            }
            return;
        }
        if c == Civic::Fire && dx == -6 && dz == 5 {
            for rise in 1..=7 {
                put(sink, rise, kk.iron_bars);
            }
            put(sink, 8, kk.redstone_lamp);
            return;
        }
    }

    if street_programme(b, x, z, roof, sink) {
        return;
    }
    if programme(b, x, z, roof, sink) {
        return;
    }

    // HVAC: two light-grey boxes with grilles.
    let first = (5..=8).contains(&dx) && (-5..=-3).contains(&dz);
    let second = (-8..=-5).contains(&dx) && (3..=5).contains(&dz);
    if first || second {
        put(sink, 1, kk.light_gray_concrete);
        if (dx.abs() == 6 || dx.abs() == 7) && dz.abs() == 4 {
            put(sink, 2, kk.iron_bars_cross);
        }
    }
}

/// Whether every column of `r` is full height.
fn full_rect(b: &Bld, r: Plot) -> bool {
    (r.min_z..=r.max_z).all(|z| (r.min_x..=r.max_x).all(|x| b.height_at(x, z) == b.h))
}

/// The building's roof programme `(h>>>48)%6` at (cx-6, cz+5) (spec §4.3).
fn programme(b: &Bld, x: i32, z: i32, roof: i32, sink: &mut dyn BlockSink) -> bool {
    let kk = k();
    let mut prog = ((b.hash() >> 48) % 6) as i32;
    if b.district() == District::Industrial && (prog == 2 || prog == 5) {
        prog = 4;
    }
    if let Some(c) = b.civic() {
        if matches!(c, Civic::Police | Civic::Hospital | Civic::Fire) {
            prog = 0;
        } else if prog == 2 || prog == 3 {
            prog = 1;
        }
    }
    let (fcx, fcz) = (b.cx - 6, b.cz + 5);
    let (fx, fz) = (x - fcx, z - fcz);
    let (hx, hz) = match prog {
        1 | 5 => (5, 5),
        2 => (4, 4),
        3 => (3, 3),
        4 => (5, 4),
        _ => return false,
    };
    if fx.abs() > hx || fz.abs() > hz {
        return false;
    }
    if !full_rect(b, Plot::new(fcx - hx - 1, fcz - hz - 1, fcx + hx + 1, fcz + hz + 1)) {
        return false;
    }
    let put = |sink: &mut dyn BlockSink, rise: i32, blk| sink.put([x, roof + rise, z], blk);
    match prog {
        1 => {
            // Roof garden: moss, cross paths, an azalea hedge with gaps, a sea lantern centre.
            let path = fx.abs() <= 1 || fz.abs() <= 1;
            put(sink, 1, if fx == 0 && fz == 0 { kk.sea_lantern } else if path { kk.smooth_stone } else { kk.moss_block });
            if !path && (fx.abs() == 5 || fz.abs() == 5) && (fx + fz).rem_euclid(3) != 0 {
                put(sink, 2, kk.azalea_leaves);
            }
            if fx.abs() == 3 && fz.abs() == 3 {
                put(sink, 2, kk.flowering_azalea);
            }
        }
        2 => {
            // Hot tub: quartz rim, water, a stripped-oak deck and corner lanterns.
            let tub = fx.abs() <= 3 && fz.abs() <= 3;
            let rim = fx.abs() == 3 || fz.abs() == 3;
            put(sink, 1, if tub { if rim { kk.smooth_quartz } else { kk.water } } else { kk.stripped_oak_wood });
            if tub && fx.abs() == 3 && fz.abs() == 3 {
                put(sink, 2, kk.lantern);
            }
        }
        3 => {
            // Water tower: fence legs, a planked tank with a water core, a slab cap.
            if fx.abs() == 3 && fz.abs() == 3 {
                for rise in 1..=3 {
                    put(sink, rise, kk.dark_oak_fence);
                }
            }
            let r2 = fx * fx + fz * fz;
            if r2 <= 12 {
                put(sink, 4, kk.dark_oak_planks);
                if r2 >= 7 {
                    put(sink, 5, kk.dark_oak_planks);
                    put(sink, 6, kk.dark_oak_planks);
                } else {
                    put(sink, 5, kk.water);
                    put(sink, 6, kk.dark_oak_planks);
                }
                put(sink, 7, kk.dark_oak_slab);
            }
        }
        4 => {
            // Skylight: iron bars over blue glass, ribs every 4.
            if fx.rem_euclid(4) != 0 && fz.rem_euclid(4) != 0 {
                put(sink, 1, kk.iron_bars_cross);
                put(sink, 2, kk.blue_glass);
            }
        }
        _ => {
            // Pavilion: four posts, a dark-oak canopy and a centred lantern.
            if fx.abs() == 5 && fz.abs() == 5 {
                for rise in 1..=4 {
                    put(sink, rise, kk.dark_oak_fence);
                }
            }
            put(sink, 5, kk.dark_oak_slab);
            if fx == 0 && fz == 0 {
                put(sink, 4, kk.lantern_hang);
            }
        }
    }
    true
}

/// The street-detail roof programme (spec §4.18, `selection < 9`): a 15x13 box at
/// least 10 from the stair core, its centre aisle kept clear. Mechanical plant on
/// industrial and skyline roofs, a water tank when `selection < 4`, else a garden.
fn street_programme(b: &Bld, x: i32, z: i32, roof: i32, sink: &mut dyn BlockSink) -> bool {
    if b.selection >= 9 || b.civic().is_some() {
        return false;
    }
    let [a, c] = street_boxes(b);
    if !a.contains(x, z) && !c.contains(x, z) {
        return false;
    }
    let Some(boxp) = street_box(b) else { return false };
    if !boxp.contains(x, z) {
        return false;
    }
    let kk = k();
    let (bcx, bcz) = boxp.centre();
    let (fx, fz) = (x - bcx, z - bcz);
    let put = |sink: &mut dyn BlockSink, rise: i32, blk| sink.put([x, roof + rise, z], blk);
    // The centre aisle across the short side stays clear.
    if fz.abs() <= 1 {
        return true;
    }
    if matches!(b.district(), District::Industrial | District::Skyline) {
        // Mechanical plant: units of iron block and concrete with andesite caps and rods.
        let unit = fx.rem_euclid(5) <= 2 && fz.abs() >= 3;
        if unit {
            let (body, h) = if fx.rem_euclid(10) <= 2 { (kk.iron_block, 2) } else { (kk.gray_concrete, 3) };
            for rise in 1..=h {
                put(sink, rise, body);
            }
            put(sink, h + 1, kk.andesite_slab);
            if fx.rem_euclid(5) == 1 && fz.abs() == 4 {
                put(sink, h + 1, kk.lightning_rod);
            }
        }
    } else if b.selection < 4 {
        // Water tank on deepslate piers in the half beyond the aisle: a round planked
        // tank with a terracotta band and a slab cap.
        let tz = fz - 4;
        if fz >= 2 && fx.abs() == 2 && tz.abs() == 2 {
            for rise in 1..=4 {
                put(sink, rise, kk.deepslate_bricks);
            }
        }
        let r2 = fx * fx + tz * tz;
        if fz >= 2 && r2 <= 8 {
            put(sink, 5, kk.polished_deepslate);
            for rise in 6..=9 {
                let ring = r2 >= 5;
                put(sink, rise, if !ring { kk.water } else if rise == 7 { kk.brown_terracotta } else { kk.spruce_planks });
            }
            put(sink, 10, kk.dark_oak_slab);
        }
    } else {
        // Garden: moss beds with stone-brick slab curbs and azalea hedges.
        let edge = fx.abs() == 7 || fz.abs() == 6 || fz.abs() == 2;
        if edge {
            put(sink, 1, kk.stone_brick_slab);
        } else {
            put(sink, 0, kk.moss_block);
            if (fx + fz).rem_euclid(4) == 0 {
                put(sink, 1, kk.azalea_leaves);
            } else if (fx * 3 + fz).rem_euclid(7) == 0 {
                put(sink, 1, kk.flowering_azalea);
            }
        }
    }
    true
}

/// The two candidate boxes, preferred first.
fn street_boxes(b: &Bld) -> [Plot; 2] {
    let south = Plot::new(b.cx - 7, b.cz + 13, b.cx + 7, b.cz + 25);
    let north = Plot::new(b.cx - 7, b.cz - 25, b.cx + 7, b.cz - 13);
    if b.detail_seed & 0x100 != 0 { [south, north] } else { [north, south] }
}

/// The 15x13 street-detail box: north or south of the centre (by a seed bit), at
/// least 10 from the stair core and clear of the building programme, or `None`.
fn street_box(b: &Bld) -> Option<Plot> {
    let core = Plot::new(b.cx - 4, b.stair_z - 3, b.cx + 4, b.stair_z + 3);
    street_boxes(b)
        .into_iter().find(|p| !p.expand(9).intersects(&core) && full_rect(b, p.expand(1)))
}
