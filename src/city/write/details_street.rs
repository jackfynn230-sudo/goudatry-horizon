//! Street details (spec §2.3, §4.18 street parts), in the `DETAILS` overlay.
//!
//! - **Footbridges** over arterials where an inactive odd line meets them (about
//!   one crossing in 19): a 5-wide stone deck ten blocks over the highest point of
//!   the road, glass-paned rails with a lantern every 12, deepslate piers, and
//!   26-block ramps down the inactive line in half steps. A bridge whose ramps
//!   would climb more than 13 or touch a building parcel, a reserved or a service
//!   lot is not built. Under one ramp sits a pocket: a produce stall, a repair
//!   corner, crates, or nothing.
//! - **Alley dumpsters** in the plan's service alleys (`RoadKind::Alley`, which
//!   the `STREETS` owner paves): about one segment in two gets a 4x2 dumpster
//!   against one gutter.
//! - **Plaza corners**: six plazas in ten with a road on their north side get an
//!   11x13 feature in the north-west corner: a newsstand, a fountain, chess
//!   tables, a tree ring or a sculpture.

use super::street::{grade_at, Grid, Line};
use crate::city::hash::{hash2, mix64, unit};
use crate::city::types::{
    AmenityKind, Axis, BlockSink, ChunkCtx, CityPlan, LotSpec, LotUse, OverlayWriter, Owner, Plot, RoadKind, Rot, CORE_HALF, LOT,
};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:water",
    "minecraft:stone_bricks",
    "minecraft:stone_brick_slab[type=bottom]",
    "minecraft:polished_deepslate",
    "minecraft:light_gray_stained_glass_pane[east=true,west=true]",
    "minecraft:sea_lantern",
    "minecraft:melon",
    "minecraft:pumpkin",
    "minecraft:hay_block[axis=y]",
    "minecraft:orange_wool",
    "minecraft:anvil[facing=north]",
    "minecraft:smithing_table",
    "minecraft:grindstone[face=floor,facing=north]",
    "minecraft:stripped_spruce_wood[axis=y]",
    "minecraft:green_concrete",
    "minecraft:iron_trapdoor[facing=north,half=bottom]",
    "minecraft:smooth_quartz",
    "minecraft:blue_concrete",
    "minecraft:white_concrete",
    "minecraft:polished_andesite",
    "minecraft:spruce_fence",
    "minecraft:moss_block",
    "minecraft:oak_log[axis=y]",
    "minecraft:oak_leaves[persistent=true]",
    "minecraft:cut_copper",
    "minecraft:copper_block",
    "minecraft:lightning_rod[facing=up]",
    "goudatry:city_park_bench[facing=north]",
];

const SALT_BRIDGE: u64 = 0x3F1D_77A2_C0E9_5B41;
const SALT_ALLEY: u64 = 0x9A2C_15E3_7D40_B6F8;

// ---------------------------------------------------------------------------
// Footbridges
// ---------------------------------------------------------------------------

/// Ramp length (half a block of rise per block) and the most it may climb.
const RAMP: i32 = 26;
const MAX_RISE: i32 = 13;
/// Deck height over the highest road column.
const CLEARANCE: i32 = 10;

/// A footbridge over arterial `index` on `axis`, on inactive line `cross`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bridge {
    axis: Axis,
    index: i32,
    cross: i32,
    hw: i32,
}

/// A bridge that passed its checks: deck top and the two ramp-foot grades.
#[derive(Clone, Copy, Debug)]
struct Built {
    b: Bridge,
    deck: i32,
    /// Ground at the foot of the ramp on the negative and positive sides.
    foot: [i32; 2],
    pocket: u64,
}

impl Bridge {
    /// The candidate bridge at a column: on an arterial's band out to the ramp
    /// ends, within 2 of an inactive odd cross line, and picked by its hash.
    fn at(plan: &CityPlan, line: &Line, cross: &Line) -> Option<Bridge> {
        let hw = line.hw.filter(|&h| h >= 15)?;
        if cross.hw.is_some() || cross.index.rem_euclid(2) != 1 || cross.d.abs() > 2 {
            return None;
        }
        if line.d.abs() > hw + 4 + RAMP {
            return None;
        }
        let axis_salt = if line.axis == Axis::X { 1 } else { 2 };
        let h = hash2(plan.layout_seed ^ SALT_BRIDGE, i64::from(line.index * 4 + axis_salt), i64::from(cross.index), 0);
        (h % 19 == 0).then_some(Bridge { axis: line.axis, index: line.index, cross: cross.index, hw })
    }

    fn shoulder(&self) -> i32 {
        self.hw + 4
    }

    fn line(&self) -> Line {
        Line { axis: self.axis, index: self.index, hw: Some(self.hw), d: 0, along: self.cross * LOT }
    }

    fn world(&self, plan: &CityPlan, d: i32, v: i32) -> (i32, i32) {
        self.line().world(plan, d, self.cross * LOT + v)
    }

    fn build(&self, plan: &CityPlan) -> Option<Built> {
        let s = self.shoulder();
        let mut top = i32::MIN;
        for d in -s..=s {
            let (x, z) = self.world(plan, d, 0);
            top = top.max(grade_at(plan, x, z)?.0);
        }
        let deck = top + CLEARANCE;
        let mut foot = [0; 2];
        for (i, sign) in [-1, 1].into_iter().enumerate() {
            let (x, z) = self.world(plan, sign * (s + RAMP), 0);
            let (g, _) = grade_at(plan, x, z)?;
            let rise = deck - g;
            if !(1..=MAX_RISE).contains(&rise) {
                return None;
            }
            foot[i] = g;
            for t in 1..=RAMP {
                for v in -2..=2 {
                    let (x, z) = self.world(plan, sign * (s + t), v);
                    let lot = plan.lot_at(x, z);
                    if !plan.in_core(x, z)
                        || plan.cheb(x, z) > CORE_HALF - 24
                        || plan.lot_inset_plot(lot).contains(x, z)
                        || matches!(plan.lot(lot).use_, LotUse::Service(_) | LotUse::Reserved(_))
                        || plan.landmark_at(x, z).is_some()
                        || super::entrance::occupies(plan, x, z)
                    {
                        return None;
                    }
                }
            }
        }
        let pocket = mix64(plan.layout_seed ^ SALT_BRIDGE ^ ((self.index as u64) << 20) ^ (self.cross as u64)) % 4;
        Some(Built { b: *self, deck, foot, pocket })
    }
}

impl Built {
    /// The walking surface at signed offset `d` as (block Y, half step on top).
    fn surface(&self, d: i32) -> (i32, bool) {
        let t = d.abs() - self.b.shoulder();
        if t <= 0 {
            return (self.deck, false);
        }
        let g = self.foot[usize::from(d > 0)];
        let rise = self.deck - g;
        let doubled = 2 * g + (2 * rise * (RAMP - t) + RAMP / 2) / RAMP;
        (doubled.div_euclid(2), doubled.rem_euclid(2) == 1)
    }

    fn write(&self, plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32, d: i32, v: i32) {
        let s = self.b.shoulder();
        if d.abs() > s + RAMP || v.abs() > 2 {
            return;
        }
        let (y, half) = self.surface(d);
        let t = d.abs() - s;
        if t < RAMP {
            sink.set([x, y, z], "minecraft:stone_bricks");
            if half {
                sink.set([x, y + 1, z], "minecraft:stone_brick_slab[type=bottom]");
            }
        }
        let top = y + i32::from(half);
        // Pane rails run along the bridge (local east-west for a north-south road).
        let rot = if self.b.axis == Axis::X { Rot::R0 } else { Rot::R90 };
        if v.abs() == 2 && t < RAMP - 1 {
            if d.rem_euclid(12) == 0 {
                sink.set([x, top + 1, z], "minecraft:sea_lantern");
            } else {
                sink.set_rotated([x, top + 1, z], "minecraft:light_gray_stained_glass_pane[east=true,west=true]", rot);
            }
        } else if v.abs() < 2 {
            for yy in top + 1..=top + 3 {
                sink.set([x, yy, z], "minecraft:air");
            }
        }
        let ground = grade_at(plan, x, z).map_or(y - 1, |g| g.0);
        if v.abs() == 2 && (d.abs() == s || d.abs() == s + 12) {
            for yy in ground + 1..y {
                sink.set([x, yy, z], "minecraft:polished_deepslate");
            }
        }
        if d > 0 && (4..=8).contains(&t) && v.abs() <= 1 && y - ground >= 4 {
            self.pocket(sink, x, ground, z, t, v);
        }
    }

    /// The under-ramp pocket on the positive side.
    fn pocket(&self, sink: &mut dyn BlockSink, x: i32, g: i32, z: i32, t: i32, v: i32) {
        let rot = if self.b.axis == Axis::X { Rot::R90 } else { Rot::R0 };
        match self.pocket {
            0 => {
                // A produce stall under an orange awning.
                let crop = match (t + v).rem_euclid(3) {
                    0 => "minecraft:melon",
                    1 => "minecraft:pumpkin",
                    _ => "minecraft:hay_block[axis=y]",
                };
                if v != 0 {
                    sink.set([x, g + 1, z], crop);
                }
                if (t + 1).rem_euclid(2) == 0 {
                    sink.set([x, g + 3, z], "minecraft:orange_wool");
                }
            }
            1 => {
                let piece = match t {
                    5 => Some("minecraft:anvil[facing=north]"),
                    6 => Some("minecraft:smithing_table"),
                    7 => Some("minecraft:grindstone[face=floor,facing=north]"),
                    _ => None,
                };
                if let (Some(p), true) = (piece, v == -1) {
                    sink.set_rotated([x, g + 1, z], p, rot);
                }
            }
            2 => {
                if v != 0 {
                    for dy in 1..=1 + (t + v).rem_euclid(2) {
                        sink.set([x, g + dy, z], "minecraft:stripped_spruce_wood[axis=y]");
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Alley dumpsters
// ---------------------------------------------------------------------------

/// This column's part of its alley segment's dumpster, if it has one.
fn dumpster(plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32) {
    let Some(hit) = plan.street(x, z).filter(|h| h.kind == RoadKind::Alley) else { return };
    let hw = hit.half_width;
    if hw < 3 {
        return;
    }
    let seg = hit.along.div_euclid(LOT);
    let axis_salt = if hit.axis == Axis::X { 3 } else { 5 };
    let h = hash2(plan.layout_seed ^ SALT_ALLEY, i64::from(hit.index * 8 + axis_salt), i64::from(seg), 0);
    if unit(h) >= 0.5 {
        return;
    }
    let first = seg * LOT + 30 + ((h >> 24) % 32) as i32;
    let sign = if (h >> 40) & 1 == 0 { 1 } else { -1 };
    let across = [sign * (hw - 2), sign * (hw - 1)];
    if !(first..first + 4).contains(&hit.along) || !across.contains(&hit.across) {
        return;
    }
    let to_world = |a: i32, al: i32| {
        let line = Line { axis: hit.axis, index: hit.index, hw: Some(hw), d: 0, along: 0 };
        line.world(plan, a, al)
    };
    let Some((g, false)) = grade_at(plan, x, z) else { return };
    for al in first..first + 4 {
        for a in across {
            let (cx, cz) = to_world(a, al);
            let same = plan.street(cx, cz).is_some_and(|o| o.kind == RoadKind::Alley && o.index == hit.index && o.axis == hit.axis);
            if !same || grade_at(plan, cx, cz) != Some((g, false)) {
                return;
            }
        }
    }
    sink.set([x, g + 1, z], "minecraft:green_concrete");
    let lid = if hit.axis == Axis::X { Rot::R90 } else { Rot::R0 };
    sink.set_rotated([x, g + 2, z], "minecraft:iron_trapdoor[facing=north,half=bottom]", lid);
}

// ---------------------------------------------------------------------------
// Plaza corners
// ---------------------------------------------------------------------------

/// The plaza corner feature covering (x, z): its 11x13 box and kind (0..5).
fn plaza_corner(plan: &CityPlan, x: i32, z: i32) -> Option<(Plot, u64)> {
    let key = plan.lot_at(x, z);
    if plan.lot(key).use_ != LotUse::Amenity {
        return None;
    }
    let lp = plan.lot_plan(key);
    let LotSpec::Amenity(a) = lp.spec else { return None };
    if a.kind != AmenityKind::Plaza || plan.road_half_width(Axis::Z, key.z).is_none() || unit(mix64(a.hash ^ 0xC0)) >= 0.6 {
        return None;
    }
    let p = a.plot;
    let corner = Plot::new(p.min_x, p.min_z, p.min_x + 10, p.min_z + 12);
    corner.contains(x, z).then_some((corner, (a.hash >> 32) % 5))
}

fn plaza(plan: &CityPlan, sink: &mut dyn BlockSink, x: i32, z: i32) {
    let Some((c, kind)) = plaza_corner(plan, x, z) else { return };
    let Some((g, false)) = grade_at(plan, x, z) else { return };
    let (cx, cz) = (c.min_x + 5, c.min_z + 6);
    let (dx, dz) = (x - cx, z - cz);
    let r = dx.abs().max(dz.abs());
    let bench = |sink: &mut dyn BlockSink, face: Rot| sink.set_rotated([x, g + 1, z], "goudatry:city_park_bench[facing=north]", face);
    match kind {
        0 => {
            // A newsstand: a 3x3 stall, quartz walls, blue roof, open to the south.
            if r <= 1 {
                if dx.abs() == 1 || dz == -1 {
                    sink.set([x, g + 1, z], "minecraft:smooth_quartz");
                    sink.set([x, g + 2, z], if dz == 1 { "minecraft:air" } else { "minecraft:smooth_quartz" });
                }
                sink.set([x, g + 3, z], "minecraft:blue_concrete");
            } else if r == 2 && dz == 2 && dx == 0 {
                sink.set([x, g + 4, z], "minecraft:white_concrete");
            }
        }
        1 => {
            // A fountain basin with a quartz spout.
            if r == 3 {
                sink.set([x, g + 1, z], "minecraft:stone_bricks");
            } else if r < 3 {
                sink.set([x, g, z], "minecraft:water");
                if r == 0 {
                    for dy in 0..=2 {
                        sink.set([x, g + dy, z], "minecraft:smooth_quartz");
                    }
                }
            } else if r == 5 && (dx == 0 || dz == 0) {
                bench(sink, toward_centre(dx, dz));
            }
        }
        2 => {
            // Two chess tables with a bench either side.
            for tz in [-3, 3] {
                if dx == 0 && dz == tz {
                    sink.set([x, g + 1, z], "minecraft:spruce_fence");
                    sink.set([x, g + 2, z], "minecraft:polished_andesite");
                } else if dx.abs() == 1 && dz == tz {
                    bench(sink, if dx > 0 { Rot::R90 } else { Rot::R270 });
                }
            }
        }
        3 => {
            // A shade tree in a moss ring, benches facing out.
            if r == 0 {
                sink.set([x, g, z], "minecraft:moss_block");
                for dy in 1..=5 {
                    sink.set([x, g + dy, z], "minecraft:oak_log[axis=y]");
                }
                sink.set([x, g + 6, z], "minecraft:oak_leaves[persistent=true]");
            } else if r == 1 {
                sink.set([x, g, z], "minecraft:moss_block");
            }
            if r <= 2 && !(dx.abs() == 2 && dz.abs() == 2) {
                sink.set([x, g + 4, z], "minecraft:oak_leaves[persistent=true]");
                sink.set([x, g + 5, z], "minecraft:oak_leaves[persistent=true]");
            }
            if r == 3 && (dx == 0 || dz == 0) {
                bench(sink, toward_centre(dx, dz).then(Rot::R180));
            }
        }
        _ => {
            // A copper sculpture on a deepslate plinth.
            if r <= 1 {
                sink.set([x, g + 1, z], "minecraft:polished_deepslate");
            }
            if r == 0 {
                sink.set([x, g + 2, z], "minecraft:cut_copper");
                sink.set([x, g + 3, z], "minecraft:copper_block");
                sink.set([x, g + 4, z], "minecraft:cut_copper");
                sink.set([x, g + 5, z], "minecraft:lightning_rod[facing=up]");
            }
            if r == 3 && (dx == 0 || dz == 0) {
                bench(sink, toward_centre(dx, dz));
            }
        }
    }
}

/// The rotation turning a north-facing bench to face from (dx, dz) to the centre.
fn toward_centre(dx: i32, dz: i32) -> Rot {
    if dz > 0 {
        Rot::R0
    } else if dz < 0 {
        Rot::R180
    } else if dx > 0 {
        Rot::R270
    } else {
        Rot::R90
    }
}

// ---------------------------------------------------------------------------
// The overlay
// ---------------------------------------------------------------------------

pub struct StreetDetails;

impl OverlayWriter for StreetDetails {
    fn name(&self) -> &'static str {
        "street_details"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        if chunk.plot().distance(plan.centre_x, plan.centre_z) > 2 * CORE_HALF {
            return;
        }
        // Each bridge touching the chunk is checked once.
        let mut bridges: Vec<(Bridge, Option<Built>)> = Vec::new();
        for ctx in chunk.columns {
            let (x, z) = (ctx.x, ctx.z);
            if !plan.in_core(x, z) {
                continue;
            }
            let owner = chunk.owner(x, z);
            if owner == Some(Owner::Street) {
                dumpster(plan, sink, x, z);
            }
            if owner == Some(Owner::Lot) {
                plaza(plan, sink, x, z);
            }
            let grid = Grid::at(plan, x, z);
            for (line, cross) in grid.pairs() {
                let Some(b) = Bridge::at(plan, &line, &cross) else { continue };
                let built = match bridges.iter().find(|e| e.0 == b) {
                    Some(e) => e.1,
                    None => {
                        let built = b.build(plan);
                        bridges.push((b, built));
                        built
                    }
                };
                if let Some(built) = built {
                    built.write(plan, sink, x, z, line.d, cross.d);
                }
            }
        }
    }
}
