//! Courtyard apartments (spec §4.3 "Courtyard ground", §4.10, §4.18 "U-court
//! passage"): the open ground between the U or L wings, the balconies over it, and
//! the 11-wide through-route a U block gets when streets run on both its front and
//! back.

use super::bkeys::{k, run};
use super::building::Bld;
use super::rooms::FH;
use crate::city::blocks::Blk;
use crate::city::hash::mix64;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, Massing};

/// The U-court passage: its lateral range in the door frame (walls at the ends) and
/// the depth where the back wing starts.
#[derive(Clone, Copy, Debug)]
pub struct Strip {
    pub lat_min: i32,
    pub lat_max: i32,
    pub back: i32,
}

impl Strip {
    fn mid(&self) -> i32 {
        (self.lat_min + self.lat_max) / 2
    }
}

/// The passage of a U block with selection >= 7, roads at front and back and a
/// depth of at least 28 (spec §4.18), placed clear of the stair core and the annex.
pub fn strip(plan: &CityPlan, b: &Bld) -> Option<Strip> {
    if b.massing() != Massing::CourtyardU || b.selection < 7 {
        return None;
    }
    let lot = b.s.lot;
    if !Bld::road_on(plan, lot, b.outward()) || !Bld::road_on(plan, lot, b.outward().opposite()) {
        return None;
    }
    let (lat_lo, _) = b.door_frame(b.min_x, b.min_z);
    let (lat_hi, _) = b.door_frame(b.max_x, b.max_z);
    let (lat_lo, lat_hi) = (lat_lo.min(lat_hi), lat_lo.max(lat_hi));
    let depth = match b.outward() {
        crate::city::types::Dir::North | crate::city::types::Dir::South => b.max_z - b.min_z + 1,
        _ => b.max_x - b.min_x + 1,
    };
    let s = Strip { lat_min: -20, lat_max: -8, back: depth - 9 };
    (depth >= 28 && s.lat_min > lat_lo + 8 && s.lat_max < lat_hi - 8).then_some(s)
}

/// The passage at a built column's `rel` (0 = the ground slab): a 3-high tunnel
/// through whichever wing stands in the strip, `None` elsewhere.
pub fn passage(s: Option<&Strip>, b: &Bld, x: i32, z: i32, rel: i32) -> Option<Blk> {
    let s = s?;
    let (lat, _) = b.door_frame(x, z);
    if lat < s.lat_min || lat > s.lat_max || rel >= FH {
        return None;
    }
    let kk = k();
    if lat == s.lat_min || lat == s.lat_max {
        return (rel >= 1).then_some(kk.stone_bricks);
    }
    let mid = s.mid();
    let (ox, oz) = b.outward().step();
    let mouth = !b.built(x + ox, z + oz) || !b.built(x - ox, z - oz);
    let (_, depth) = b.door_frame(x, z);
    Some(match rel {
        0 => {
            if (lat - mid).abs() <= 1 { kk.polished_andesite } else { kk.stone_bricks }
        }
        1..=3 => kk.air,
        _ => {
            if mouth {
                kk.bricks
            } else if lat == mid && depth.rem_euclid(5) == 2 {
                kk.sea_lantern
            } else {
                kk.smooth_stone
            }
        }
    })
}

/// A courtyard (unbuilt) column of a U or L block: paths and grass, flowering
/// azaleas, balconies along the wings, and the passage's planted walk.
pub fn courtyard_column(plan: &CityPlan, b: &Bld, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
    let kk = k();
    let (x, z) = (ctx.x, ctx.z);
    let base = b.base;
    let strip = strip(plan, b);
    if let Some(s) = strip.as_ref() {
        let (lat, depth) = b.door_frame(x, z);
        if lat >= s.lat_min && lat <= s.lat_max {
            passage_walk(s, lat, depth, x, z, base, sink);
            return;
        }
    }
    let walkway = (x - b.cx).abs() <= 1 || (z - b.cz).abs() <= 1;
    sink.put([x, base, z], if walkway { kk.smooth_stone } else { kk.grass_block });
    let detail = mix64(b.hash() ^ (x as u64).wrapping_mul(31) ^ (z as u64).wrapping_mul(131));
    if !walkway && detail % 83 == 0 {
        sink.put([x, base + 1, z], kk.flowering_azalea_leaves);
    }
    let (bx, bz) = (b.built(x - 1, z) || b.built(x + 1, z), b.built(x, z - 1) || b.built(x, z + 1));
    if (bx || bz) && (x * 3 + z * 5 + b.hash() as i32).rem_euclid(3) != 0 {
        // Facade along x when the wing is north or south of us: bars run east-west.
        let bars = if bx && bz { kk.iron_bars_cross } else { run(kk.iron_bars_ns, bx) };
        let mut floor = 1;
        while floor * FH < b.h {
            let y = base + floor * FH + 1;
            sink.put([x, y, z], kk.smooth_quartz_slab);
            sink.put([x, y + 1, z], bars);
            floor += 1;
        }
    }
}

/// The planted walk of the passage across the courtyard: an andesite path, stone
/// bricks, planters, benches and a bike rack by the tunnel mouth.
fn passage_walk(s: &Strip, lat: i32, depth: i32, x: i32, z: i32, base: i32, sink: &mut dyn BlockSink) {
    let kk = k();
    let mid = s.mid();
    let path = (lat - mid).abs() <= 1;
    sink.put([x, base, z], if path { kk.polished_andesite } else { kk.stone_bricks });
    let edge = lat == s.lat_min + 1 || lat == s.lat_max - 1;
    let slot = depth.rem_euclid(6);
    if edge && slot <= 2 {
        // Planter: a chiseled rim round moss with an azalea in the middle.
        if slot == 1 {
            sink.put([x, base, z], kk.moss_block);
            sink.put([x, base + 1, z], kk.azalea_leaves);
        } else {
            sink.put([x, base + 1, z], kk.chiseled_stone_bricks);
        }
    } else if (lat == mid - 3 || lat == mid + 3) && slot == 4 {
        sink.put([x, base + 1, z], kk.spruce_slab);
    } else if (lat - mid).abs() == 4 && depth == s.back - 2 {
        sink.put([x, base, z], kk.polished_deepslate);
        sink.put([x, base + 1, z], kk.iron_bars_ns);
    }
}
