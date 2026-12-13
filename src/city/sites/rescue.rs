//! Rescue lots along the depot street (spec §4.15): a collapsed brick annex and a
//! triage clinic with the `goudatry:hospital_receiver`. Java `MetropolitanRescueSite`.
//!
//! Each lot is drawn in the depot frame moved along the street to it (`depth` inward
//! from the road edge, `side` clockwise). The rescue mission (carry the two survivors
//! to the receiver) is a later gameplay pass; [`points`] gives its positions.
//!
//! Extra over Java: the clinic is furnished with hospital beds and heart monitors
//! along its side walls and a ceiling light, keeping the door-to-receiver path clear.

use super::depot::{along_street, clear, floor, furnish, local, Face, Piece};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, DepotSite, LotKey};

const FRONT: i32 = 4;

/// One rescue lot: the annex (`triage == false`) or the clinic.
#[derive(Clone, Copy)]
struct Parcel {
    site: DepotSite,
    triage: bool,
}

impl Parcel {
    fn back(&self) -> i32 {
        if self.triage { 19 } else { 27 }
    }

    fn half_width(&self) -> i32 {
        if self.triage { 8 } else { 12 }
    }

    fn height(&self) -> i32 {
        if self.triage { 6 } else { 11 }
    }

    fn contains(&self, depth: i32, side: i32) -> bool {
        (FRONT..=self.back()).contains(&depth) && side.abs() <= self.half_width()
    }

    /// Java `Parcel.state`: the block at (depth, side, rise), `None` = air.
    fn state(&self, depth: i32, side: i32, rise: i32) -> Option<&'static str> {
        if rise == 0 {
            if depth == 5 && side.abs() >= 2 {
                return Some(if self.triage { "minecraft:light_blue_concrete" } else { "minecraft:yellow_concrete" });
            }
            return Some("minecraft:smooth_stone");
        }
        let hw = self.half_width();
        if depth < 8 || depth > self.back() - 2 || side.abs() >= hw {
            return None;
        }
        let edge = hw - 1;
        let front = depth == 8;
        let rear = depth == self.back() - 2;
        let wall = side.abs() == edge;
        if self.triage {
            if depth == 12 && side == 2 && rise == 1 {
                return Some("goudatry:hospital_receiver");
            }
            if rise == 6 {
                return Some("minecraft:smooth_quartz");
            }
            if front && rise <= 3 && side.abs() <= 1 {
                return None;
            }
            if front && rise == 4 && side.abs() <= 2 {
                return Some(if side == 0 { "minecraft:red_concrete" } else { "minecraft:white_concrete" });
            }
            if front || rear || wall {
                return Some(if rise == 3 { "minecraft:light_blue_stained_glass" } else { "minecraft:white_concrete" });
            }
            return None;
        }
        // The broken street facade, the missing slabs and staggered rubble.
        let collapse = depth <= 18 && side >= -2 - depth % 3 && side <= 5 + depth % 2;
        if front && rise <= 4 && side.abs() <= 1 {
            return None;
        }
        if (front || rear || wall) && !(front && collapse) {
            return Some(if rise == 3 || rise == 8 { "minecraft:gray_stained_glass" } else { "minecraft:bricks" });
        }
        if (rise == 5 || rise == 11) && !collapse {
            return Some("minecraft:smooth_stone");
        }
        let rubble = depth >= 10
            && (side <= -8 || side >= 8 || (15..=19).contains(&depth) && side.abs() >= 7)
            && (depth * 11 + side * 7).rem_euclid(9) < 5;
        if rubble && rise <= if (depth + side).rem_euclid(3) == 0 { 2 } else { 1 } {
            return Some(if (depth + side).rem_euclid(2) == 0 { "minecraft:cobblestone" } else { "minecraft:cracked_stone_bricks" });
        }
        None
    }
}

/// The clinic's beds and monitors (interior depth 9..16, side -6..6; the receiver
/// at (12, 2) and the door lane stay clear).
const CLINIC: &[Piece] = &[
    Piece { depth: 10, side: -5, rise: 1, id: "city_hospital_bed", face: Face::Cw, look: None },
    Piece { depth: 11, side: -6, rise: 1, id: "city_heart_monitor", face: Face::Cw, look: None },
    Piece { depth: 13, side: -5, rise: 1, id: "city_hospital_bed", face: Face::Cw, look: None },
    Piece { depth: 14, side: -6, rise: 1, id: "city_heart_monitor", face: Face::Cw, look: None },
    Piece { depth: 15, side: 5, rise: 1, id: "city_hospital_bed", face: Face::Ccw, look: None },
    Piece { depth: 16, side: 6, rise: 1, id: "city_heart_monitor", face: Face::Ccw, look: None },
    Piece { depth: 16, side: -5, rise: 1, id: "city_water_cooler", face: Face::Cw, look: None },
    Piece { depth: 12, side: 0, rise: 5, id: "city_ceiling_light", face: Face::Street, look: Some("lit=true") },
];

fn parcels(plan: &CityPlan) -> impl Iterator<Item = (LotKey, Parcel)> + '_ {
    let depot = plan.depot();
    plan.rescue_lots().iter().take(2).enumerate().filter_map(move |(i, &key)| {
        let site = along_street(plan, depot?, key);
        Some((key, Parcel { site, triage: i == 1 }))
    })
}

/// The rescue mission's positions (spec §4.15), one above the floor: the two survivors
/// in the annex and the clinic's receiver. `None` without both lots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RescuePoints {
    pub survivors: [[i32; 3]; 2],
    pub receiver: [i32; 3],
}

#[allow(dead_code)] // The rescue mission pass reads it.
pub fn points(plan: &CityPlan) -> Option<RescuePoints> {
    let mut it = parcels(plan);
    let (_, annex) = it.next()?;
    let (_, triage) = it.next()?;
    let at = |p: &Parcel, d: i32, s: i32| {
        let (x, z) = p.site.at(d, s);
        [x, p.site.y + 1, z]
    };
    Some(RescuePoints { survivors: [at(&annex, 14, -5), at(&annex, 22, 5)], receiver: at(&triage, 12, 2) })
}

pub struct Rescue;

impl ColumnWriter for Rescue {
    fn name(&self) -> &'static str {
        "city/sites/rescue"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let key = plan.lot_at(x, z);
        if !plan.rescue_lots().iter().take(2).any(|&k| k == key) {
            return false;
        }
        parcels(plan).any(|(k, p)| {
            let (depth, side) = local(&p.site, x, z);
            k == key && p.contains(depth, side)
        }) && plan.street(x, z).is_none()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let key = plan.lot_at(ctx.x, ctx.z);
        let Some((_, p)) = parcels(plan).find(|(k, _)| *k == key) else { return };
        let (x, z) = (ctx.x, ctx.z);
        let (depth, side) = local(&p.site, x, z);
        let y = p.site.y;
        floor(sink, x, y, z, p.state(depth, side, 0).unwrap_or("minecraft:smooth_stone"));
        clear(ctx, sink, y + 1, y + p.height() + 1);
        for rise in 1..=p.height() {
            if let Some(b) = p.state(depth, side, rise) {
                sink.set([x, y + rise, z], b);
            }
        }
        if p.triage {
            furnish(sink, &p.site, x, z, CLINIC);
        }
    }
}

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:stone",
    "minecraft:smooth_stone",
    "minecraft:smooth_quartz",
    "minecraft:light_blue_concrete",
    "minecraft:yellow_concrete",
    "minecraft:red_concrete",
    "minecraft:white_concrete",
    "minecraft:light_blue_stained_glass",
    "minecraft:gray_stained_glass",
    "minecraft:bricks",
    "minecraft:cobblestone",
    "minecraft:cracked_stone_bricks",
    "goudatry:hospital_receiver",
];
