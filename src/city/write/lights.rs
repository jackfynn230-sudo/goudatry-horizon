//! Streetlights and traffic signals (spec §5.1). Core streets only.
//!
//! - **Streetlights** stand on the curb column of both sides of every road, one
//!   every 16 blocks (`floorMod(along - 8, 16) == 0`), kept `crossHw + 5` clear of
//!   junctions: five `city_streetlight_pole`s (the bottom one with a slab footing
//!   on a half step) and a lit `city_streetlight_head` facing the road.
//! - **Traffic signals** (`city_traffic_signal`, 1x4x1) stand on the four curb
//!   corners of every junction, facing the approaching traffic.

use super::furniture::{ok, piece_name};
use super::street::{facing_rot, Grid};
use crate::city::types::{BlockSink, ChunkCtx, CityPlan, ColumnCtx, Dir, OverlayWriter, Owner};

pub const BLOCKS: &[&str] = &[
    "goudatry:city_streetlight_pole[footing=false]",
    "goudatry:city_streetlight_pole[footing=true]",
    "goudatry:city_streetlight_head[facing=north,lit=true]",
];

const POLE: &str = "goudatry:city_streetlight_pole[footing=false]";
const POLE_FOOTING: &str = "goudatry:city_streetlight_pole[footing=true]";
const HEAD: &str = "goudatry:city_streetlight_head[facing=north,lit=true]";

/// Spacing of the lights along a road, and their phase.
const LIGHT_EVERY: i32 = 16;
const LIGHT_PHASE: i32 = 8;

pub struct Streetlights;

impl OverlayWriter for Streetlights {
    fn name(&self) -> &'static str {
        "streetlights"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        for ctx in chunk.columns {
            let (x, z) = (ctx.x, ctx.z);
            if chunk.owner(x, z) != Some(Owner::Street) || !plan.in_core(x, z) {
                continue;
            }
            let grid = Grid::at(plan, x, z);
            if !grid.band() || grid.x.road() || grid.z.road() || !ok(plan, x, z) {
                continue;
            }
            // A curb corner of a junction: the signal.
            if grid.x.clear() == 1 && grid.z.clear() == 1 {
                let (sx, sz) = (grid.x.d.signum(), grid.z.d.signum());
                let front = if sx * sz > 0 {
                    if sz > 0 { Dir::South } else { Dir::North }
                } else if sx > 0 {
                    Dir::East
                } else {
                    Dir::West
                };
                signal(sink, ctx, front);
                continue;
            }
            for (line, cross) in grid.pairs() {
                if line.clear() != 1 || cross.clear() <= 5 {
                    continue;
                }
                if (line.along - LIGHT_PHASE).rem_euclid(LIGHT_EVERY) == 0 {
                    light(sink, ctx, line.outward().opposite());
                }
            }
        }
    }
}

/// A streetlight on this column, its head facing `road`.
fn light(sink: &mut dyn BlockSink, ctx: &ColumnCtx, road: Dir) {
    let (x, g, z) = (ctx.x, ctx.grade, ctx.z);
    sink.set([x, g + 1, z], if ctx.half { POLE_FOOTING } else { POLE });
    for y in g + 2..=g + 5 {
        sink.set([x, y, z], POLE);
    }
    sink.set_rotated([x, g + 6, z], HEAD, facing_rot(road));
}

/// A traffic signal on this column, its lenses facing `front`.
fn signal(sink: &mut dyn BlockSink, ctx: &ColumnCtx, front: Dir) {
    let rot = facing_rot(front);
    for dy in 0..4 {
        let name = piece_name("city_traffic_signal", Some((0, dy, 0)), None, Some("signal=red"));
        sink.set_rotated([ctx.x, ctx.grade + 1 + dy, ctx.z], &name, rot);
    }
}
