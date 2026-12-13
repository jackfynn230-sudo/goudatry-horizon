//! Bare graded ground, the owner chain's last resort (`registry::BARE`).
//!
//! The density reshape already puts the land at the city's grade, so a managed column
//! no other writer claims (a `Bare` or core `Natural` lot, the open remainder of a
//! service, signature or reserved lot, the gaps between landmark pads) only needs a
//! clean top block: grass, or smooth-stone hardstanding on service lots (the depot,
//! works and rescue yards). Wild decor already keeps off managed columns.
//!
//! Only made ground with the water dropped (solid at full weight) and dry fringe lot
//! ground take a top block; the bridge channel, the harbour and wet columns stay as
//! the reshape left them.

use crate::city::plan::grades::{resolve, Mode, Resolve};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, LotUse};

pub const BLOCKS: &[&str] = &["minecraft:grass_block", "minecraft:smooth_stone"];

pub struct Ground;

impl ColumnWriter for Ground {
    fn name(&self) -> &'static str {
        "bare ground"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        plan.in_reach(x, z) && plan.managed(x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        match resolve(plan, ctx.x, ctx.z) {
            Resolve::Managed(t) if t.mode == Mode::Solid && t.weight >= 1.0 => {}
            Resolve::Managed(t) if t.mode == Mode::Soft && !ctx.wet() => {}
            _ => return,
        }
        let top = match plan.lot(ctx.lot).use_ {
            LotUse::Service(_) => "minecraft:smooth_stone",
            _ => "minecraft:grass_block",
        };
        sink.set([ctx.x, ctx.grade, ctx.z], top);
    }
}
