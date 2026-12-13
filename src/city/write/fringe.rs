//! Fringe roads (spec §3.3, §1.5): lanes that narrow outward and end as gravel
//! trails, and decks where a paved lane crosses natural water.
//!
//! The plan core keeps wet fringe columns natural (its floor is `dry_only`), so a
//! paved lane over a river or lake is built here as a one-block deck at the
//! planned grade with 4 blocks of headroom, on sparse stone-brick piers; the water
//! stays open between them. Trails stop at water.
//!
//! Decks are written by the `STREETS` owner (it claims fringe lanes first in the
//! owner chain), so `registry::FRINGE_DECKS` stays empty.

use super::street::{grade_at, pave, Paint};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx};

pub const BLOCKS: &[&str] = &["minecraft:air", "minecraft:stone_bricks"];

/// Headroom kept clear over a deck (spec §1.5).
const DECK_CLEARANCE: i32 = 4;

/// One fringe street column.
pub fn write(plan: &CityPlan, ctx: &ColumnCtx, paint: Paint, sink: &mut dyn BlockSink) {
    if let Paint::Trail(_) = paint {
        // A trail lies on the ground actually there (its grade lerps into the land).
        if !ctx.wet() {
            sink.set([ctx.x, ctx.grade, ctx.z], paint.block());
        }
        return;
    }
    if !ctx.wet() {
        pave(sink, ctx.x, ctx.grade, ctx.half, ctx.z, paint);
        return;
    }
    deck(plan, ctx, paint, sink);
}

/// A paved fringe column over natural water: a deck at the planned grade.
fn deck(plan: &CityPlan, ctx: &ColumnCtx, paint: Paint, sink: &mut dyn BlockSink) {
    let (x, z) = (ctx.x, ctx.z);
    let Some((g, half)) = grade_at(plan, x, z) else { return };
    let ground = ctx.natural.ground;
    if g <= ground {
        // The plan put the lane on the bed itself: pave it like dry land.
        pave(sink, x, g, half, z, paint);
        return;
    }
    pave(sink, x, g, half, z, paint);
    let top = g + i32::from(half);
    for y in top + 1..=g + DECK_CLEARANCE {
        sink.set([x, y, z], "minecraft:air");
    }
    let pier = (x.rem_euclid(16) == 0 && z.rem_euclid(6) == 0) || (z.rem_euclid(16) == 0 && x.rem_euclid(6) == 0);
    if pier {
        for y in ground + 1..g {
            sink.set([x, y, z], "minecraft:stone_bricks");
        }
    }
}
