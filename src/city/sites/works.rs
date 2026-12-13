//! The public works yard (spec §4.14): a paved lot beside the depot, along the depot
//! street, with three marked road-repair sites (two strips and an intersection) for the
//! repair missions. Java's `MetropolitanDepotRoadRepair.Yard`.
//!
//! Extras over Java (cheap set dressing): a maintenance shed in the back corner with
//! barrels, an anvil and a cauldron, and gravel and sand stockpiles on the other side.
//! The repair missions themselves (15 and 30 minutes, rewards 240 and 840) are a later
//! gameplay pass; [`repair_sites`] gives their world corners.

use mod_api::{Compound, Tag};

use super::depot::{along_street, clear, floor, local, Layout, Repair};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, DepotSite, LotUse, Service};

const FRONT: i32 = 4;
const BACK: i32 = 40;
const HALF_WIDTH: i32 = 20;

/// The yard's three repair sites (corner depth, side).
pub const SITES: [Repair; 3] = [
    Repair { depth: 12, side: -18, layout: Layout::Strip },
    Repair { depth: 12, side: 7, layout: Layout::Strip },
    Repair { depth: 36, side: -7, layout: Layout::Intersection },
];

/// The yard's frame: the depot frame moved along the street to the works lot.
pub fn site(plan: &CityPlan) -> Option<DepotSite> {
    let depot = plan.depot()?;
    let key = plan.works_lot()?;
    Some(along_street(plan, depot, key))
}

/// World corners of the three repair sites at floor Y, for the mission pass.
#[allow(dead_code)] // The road-repair mission pass reads it.
pub fn repair_sites(plan: &CityPlan) -> Vec<([i32; 3], Layout)> {
    let Some(s) = site(plan) else { return Vec::new() };
    SITES
        .iter()
        .map(|r| {
            let (x, z) = s.at(r.depth, r.side);
            ([x, s.y, z], r.layout)
        })
        .collect()
}

fn in_yard(depth: i32, side: i32) -> bool {
    (FRONT..=BACK).contains(&depth) && side.abs() <= HALF_WIDTH
}

/// The shed: depth 26..38, side 12..19, open toward the yard at side 12.
fn shed(depth: i32, side: i32, rise: i32) -> Option<&'static str> {
    if !(26..=38).contains(&depth) || !(12..=19).contains(&side) {
        return None;
    }
    if rise == 5 {
        return Some("minecraft:gray_concrete");
    }
    let wall = depth == 26 || depth == 38 || side == 12 || side == 19;
    if wall {
        if side == 12 && (28..=36).contains(&depth) && rise <= 4 {
            return Some("minecraft:air");
        }
        return Some(if rise == 4 { "minecraft:orange_concrete" } else { "minecraft:light_gray_concrete" });
    }
    if rise == 4 && side == 16 && depth % 4 == 0 {
        return Some("minecraft:sea_lantern");
    }
    None
}

/// Stockpile height at (depth, side): gravel around (24, -15), sand around (33, -15).
fn pile(depth: i32, side: i32) -> Option<(i32, &'static str)> {
    for (cd, cs, block) in [(24, -15, "minecraft:gravel"), (33, -15, "minecraft:sand")] {
        let r2 = (depth - cd).pow(2) + (side - cs).pow(2);
        let h = if r2 <= 2 { 3 } else if r2 <= 6 { 2 } else if r2 <= 12 { 1 } else { 0 };
        if h > 0 {
            return Some((h, block));
        }
    }
    None
}

pub struct Works;

impl ColumnWriter for Works {
    fn name(&self) -> &'static str {
        "city/sites/works"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let Some(key) = plan.works_lot() else { return false };
        if plan.lot_at(x, z) != key || plan.lot(key).use_ != LotUse::Service(Service::Works) {
            return false;
        }
        let Some(s) = site(plan) else { return false };
        let (depth, side) = local(&s, x, z);
        in_yard(depth, side) && plan.street(x, z).is_none()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(s) = site(plan) else { return };
        let (x, z) = (ctx.x, ctx.z);
        let (depth, side) = local(&s, x, z);
        let y = s.y;
        let approach = depth <= 18 && (0..=1).contains(&side);
        floor(sink, x, y, z, if approach { "minecraft:smooth_stone" } else { "minecraft:light_gray_concrete" });
        if let Some(b) = SITES.iter().find_map(|r| r.block(depth, side)) {
            sink.set([x, y, z], b);
        }
        clear(ctx, sink, y + 1, y + 6);
        for rise in 1..=5 {
            if let Some(b) = shed(depth, side, rise) {
                sink.set([x, y + rise, z], b);
            }
        }
        if let Some((h, block)) = pile(depth, side) {
            for rise in 1..=h {
                sink.set([x, y + rise, z], block);
            }
        }
        // Shed contents along its back wall.
        match (depth, side) {
            (35..=37, 18) | (37, 17) => {
                let mut nbt = Compound::new();
                nbt.insert("id".into(), Tag::String("minecraft:barrel".into()));
                sink.set_be([x, y + 1, z], "minecraft:barrel[facing=up,open=false]", nbt);
            }
            (30, 18) => sink.set([x, y + 1, z], "minecraft:anvil[facing=north]"),
            (32, 18) => sink.set([x, y + 1, z], "minecraft:cauldron"),
            (28, 18) => sink.set([x, y + 1, z], "minecraft:smithing_table"),
            _ => {}
        }
    }
}

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:stone",
    "minecraft:smooth_stone",
    "minecraft:light_gray_concrete",
    "minecraft:gray_concrete",
    "minecraft:white_concrete",
    "minecraft:yellow_concrete",
    "minecraft:orange_concrete",
    "minecraft:sea_lantern",
    "minecraft:gravel",
    "minecraft:sand",
    "minecraft:barrel[facing=up,open=false]",
    "minecraft:anvil[facing=north]",
    "minecraft:cauldron",
    "minecraft:smithing_table",
];
