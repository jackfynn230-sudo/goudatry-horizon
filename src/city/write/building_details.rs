//! Building street details drawn as a chunk overlay (spec §4.18): fire escapes on
//! walk-ups and courtyard apartments, and roof links bridging two slab towers. The
//! loading court, U-court passage and roof programme live in the column writers
//! (`building`, `apartments`, `rooftop`) because they replace building blocks.
//!
//! Each detail is a pure function of its building's spec, so every chunk it
//! crosses redraws its own part; writes outside the chunk are dropped by the sink.

use super::bkeys::{face, k};
use super::building::Bld;
use super::rooms::FH;
use crate::city::blocks::Blk;
use crate::city::types::{
    BlockSink, ChunkCtx, CityPlan, District, Dir, LotKey, LotSpec, LotUse, Massing, OverlayWriter, Plot,
};

/// Fire escapes and roof links.
pub struct BuildingDetails;

impl OverlayWriter for BuildingDetails {
    fn name(&self) -> &'static str {
        "city/write/building_details"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        let area = chunk.plot();
        // Lots whose details can reach this chunk: escapes stay within 4 of their
        // footprint; a roof link starts in the lot west of its span.
        let a = plan.lot_at(area.min_x - 4, area.min_z - 4);
        let b = plan.lot_at(area.max_x + 4, area.max_z + 4);
        for lx in a.x - 1..=b.x {
            for lz in a.z..=b.z {
                let key = LotKey::new(lx, lz);
                if plan.lot(key).use_ != LotUse::Building {
                    continue;
                }
                let lp = plan.lot_plan(key);
                let LotSpec::Building(spec) = &lp.spec else { continue };
                let bld = Bld::new(plan, spec);
                if spec.plot.expand(4).intersects(&area) {
                    if let Some(e) = fire_escape(plan, &bld) {
                        e.draw(&bld, &area, sink);
                    }
                }
                roof_link(plan, &bld, &area, sink);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Fire escapes
// ---------------------------------------------------------------------------

/// A placed escape: the facade it hangs on, its first column along that facade,
/// the first and last storeys with a landing.
struct Escape {
    side: Dir,
    a0: i32,
    first: i32,
    last: i32,
}

fn eligible(b: &Bld) -> bool {
    let floors = b.floors();
    if !(2..=8).contains(&floors) || b.civic().is_some() || b.selection >= 7 {
        return false;
    }
    match b.massing() {
        Massing::CourtyardU | Massing::CourtyardL => true,
        Massing::Slab | Massing::Stepped => {
            matches!(b.district(), District::Residential | District::MixedUse | District::Waterfront | District::Industrial)
        }
        _ => false,
    }
}

/// The world column at `along` on the facade facing `side`, `out` blocks outward.
fn at(b: &Bld, side: Dir, along: i32, out: i32) -> (i32, i32) {
    match side {
        Dir::North => (along, b.min_z - out),
        Dir::South => (along, b.max_z + out),
        Dir::West => (b.min_x - out, along),
        Dir::East => (b.max_x + out, along),
    }
}

fn side_centre(b: &Bld, side: Dir) -> i32 {
    match side {
        Dir::North | Dir::South => b.cx,
        _ => b.cz,
    }
}

/// The first valid escape in the spec's order: ground escapes on road-less sides
/// other than the door's, then elevated ones on road sides.
fn fire_escape(plan: &CityPlan, b: &Bld) -> Option<Escape> {
    if !eligible(b) {
        return None;
    }
    let door = b.outward();
    let sides = [door.rotate(crate::city::types::Rot::R90), door.rotate(crate::city::types::Rot::R270), door.opposite()];
    let lot = b.s.lot;
    for side in sides {
        if Bld::road_on(plan, lot, side) {
            continue;
        }
        for shift in [7, -3] {
            if let Some(e) = try_escape(plan, b, side, side_centre(b, side) + shift, 0) {
                return Some(e);
            }
        }
    }
    for side in sides {
        if !Bld::road_on(plan, lot, side) {
            continue;
        }
        for shift in [7, -3, 12, -9, 2] {
            if let Some(e) = try_escape(plan, b, side, side_centre(b, side) + shift, 1) {
                return Some(e);
            }
        }
    }
    None
}

/// The escape spans `a0 - 1 ..= a0 + 7` along the facade and 1..=3 outward.
fn try_escape(plan: &CityPlan, b: &Bld, side: Dir, a0: i32, first: i32) -> Option<Escape> {
    let mut floors = i32::MAX;
    for along in a0 - 1..=a0 + 7 {
        let (fx, fz) = at(b, side, along, 0);
        if !b.built(fx, fz) {
            return None;
        }
        floors = floors.min(b.height_at(fx, fz) / FH);
        for out in 1..=3 {
            let (x, z) = at(b, side, along, out);
            if plan.street(x, z).is_some() || b.built(x, z) {
                return None;
            }
        }
    }
    let last = floors - 1;
    (last >= first + 1).then_some(Escape { side, a0, first, last })
}

impl Escape {
    fn draw(&self, b: &Bld, area: &Plot, sink: &mut dyn BlockSink) {
        let kk = k();
        let stairs = if b.district() == District::Industrial { kk.stone_brick_stairs } else { kk.polished_blackstone_stairs };
        let along_dir = match self.side {
            Dir::North | Dir::South => Dir::East,
            _ => Dir::South,
        };
        let mut put = |along: i32, out: i32, y: i32, blk: Blk| {
            let (x, z) = at(b, self.side, along, out);
            if area.contains(x, z) {
                sink.put([x, y, z], blk);
            }
        };
        let a0 = self.a0;
        for s in self.first..=self.last {
            let y = b.base + s * FH;
            // The landing: two lanes wide, two long, at alternating ends.
            let (l0, l1) = if s % 2 == 0 { (a0 - 1, a0) } else { (a0 + 6, a0 + 7) };
            for along in l0..=l1 {
                put(along, 1, y, kk.polished_deepslate);
                put(along, 2, y, kk.polished_deepslate);
                // A 2-high doorway through the facade.
                put(along, 0, y + 1, kk.air);
                put(along, 0, y + 2, kk.air);
            }
            // The outer rail: deepslate kerb, glass above, lanterns checkered on landings.
            for along in a0 - 1..=a0 + 7 {
                let landing = (l0..=l1).contains(&along);
                put(along, 3, y, kk.polished_deepslate);
                let lamp = landing && (along + s).rem_euclid(2) == 0;
                put(along, 3, y + 1, if lamp { kk.sea_lantern } else { kk.gray_glass });
            }
            for out in 1..=2 {
                put(if s % 2 == 0 { a0 - 2 } else { a0 + 8 }, out, y + 1, kk.gray_glass);
            }
            if s == self.last {
                continue;
            }
            // The flight up to the next landing, in lane 2 going one way, lane 1 the other.
            let (lane, dir) = if s % 2 == 0 { (2, along_dir) } else { (1, along_dir.opposite()) };
            for j in 0..5 {
                let along = if s % 2 == 0 { a0 + 1 + j } else { a0 + 5 - j };
                if j == 4 {
                    put(along, lane, y + 5, kk.polished_deepslate);
                } else {
                    put(along, lane, y + 1 + j, face(stairs, dir));
                }
            }
        }
        // Elevated escapes: a ladder from street level + 2 up through the first landing.
        if self.first > 0 {
            let top = b.base + self.first * FH;
            let col = if self.first % 2 == 0 { a0 - 1 } else { a0 + 7 };
            let ladder = face(kk.ladder, self.side);
            for y in b.base + 2..=top {
                put(col, 1, y, ladder);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Roof links
// ---------------------------------------------------------------------------

/// A 5-wide bridge from a slab tower's roof to the slab peer one lot east (spec
/// §4.18): half-step slabs, glass rails with a sea lantern every 7, both parapets cut.
fn roof_link(plan: &CityPlan, b: &Bld, area: &Plot, sink: &mut dyn BlockSink) {
    if b.selection != 0 || b.massing() != Massing::Slab || b.civic().is_some() {
        return;
    }
    let peer_key = LotKey::new(b.s.lot.x + 1, b.s.lot.z);
    if plan.lot(peer_key).use_ != LotUse::Building {
        return;
    }
    let lp = plan.lot_plan(peer_key);
    let LotSpec::Building(ps) = &lp.spec else { return };
    if ps.massing != Massing::Slab || ps.civic.is_some() {
        return;
    }
    let p = Bld::new(plan, ps);
    let (x0, x1) = (b.max_x + 1, p.min_x - 1);
    let span = x1 - x0 + 1;
    let (z_lo, z_hi) = (b.min_z.max(p.min_z) + 6, b.max_z.min(p.max_z) - 6);
    if !(5..=36).contains(&span) || z_hi - z_lo < 4 {
        return;
    }
    let (ya, yb) = (b.top(), p.top());
    if 2 * (yb - ya).abs() > span || ya.min(yb) < b.base.min(p.base) + 20 {
        return;
    }
    let zc = (z_lo + z_hi).div_euclid(2);
    let bridge = Plot::new(x0 - 1, zc - 3, x1 + 1, zc + 3);
    if !bridge.intersects(area) {
        return;
    }
    // Both roofs must be full height where the bridge lands.
    if (zc - 2..=zc + 2).any(|z| b.height_at(b.max_x, z) != b.h || p.height_at(p.min_x, z) != p.h) {
        return;
    }
    let kk = k();
    for x in bridge.min_x..=bridge.max_x {
        for z in bridge.min_z..=bridge.max_z {
            if !area.contains(x, z) {
                continue;
            }
            if x == b.max_x || x == p.min_x {
                // Cut through the parapets.
                if (z - zc).abs() <= 2 {
                    let top = if x == b.max_x { ya } else { yb };
                    sink.put([x, top + 1, z], kk.air);
                }
                continue;
            }
            // Height in half blocks along the span.
            let i = x - x0;
            let halves = 2 * ya + ((2 * (yb - ya)) * (2 * i + 1)) / (2 * span);
            let (y, half) = (halves.div_euclid(2), halves.rem_euclid(2) == 1);
            if (z - zc).abs() <= 2 {
                sink.put([x, y, z], kk.polished_deepslate);
                if half {
                    sink.put([x, y + 1, z], kk.polished_deepslate_slab);
                }
            } else {
                sink.put([x, y, z], kk.polished_deepslate);
                let lamp = i.rem_euclid(7) == 3;
                sink.put([x, y + 1, z], if lamp { kk.sea_lantern } else { kk.light_gray_glass });
            }
        }
    }
}
