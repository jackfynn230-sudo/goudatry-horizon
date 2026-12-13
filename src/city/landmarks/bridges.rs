//! The bridges (spec §2.6): the orange suspension bridge over its navigable
//! channel (cities without an airport) and the airport bridge over the carved
//! harbour basin. Both are written analytically per column; only each span's
//! heights (deck and end grades) are worked out once and cached.
//!
//! The plan core grades the ground (`plan::reservations::water_cut`: the channel
//! or basin bed where the city is low, the street grade elsewhere); these
//! writers surface that ground, fill the water to the sea, and build the deck,
//! which never sinks below the ground on its centreline.
//!
//! Spec §8.5 fix: the suspension towers' legs stand **outside** the deck
//! (|lz| 19..23), not inside the sidewalk; the airport bridge's towers likewise.

use std::sync::OnceLock;

use super::canvas::{self, jround};
use crate::city::hash::{lerp, smoothstep};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Natural};
use crate::terrain::fmath::Portable;
use crate::terrain::geography::{MAX_Y, SEA_LEVEL};
use crate::terrain::memo::Memo;

pub const BLOCKS: &[&str] = &[
    "minecraft:water",
    "minecraft:gravel",
    "minecraft:sand",
    "minecraft:grass_block",
    "minecraft:deepslate_bricks",
    "minecraft:iron_block",
    "minecraft:smooth_stone",
    "minecraft:yellow_concrete",
    "minecraft:gray_concrete",
    "minecraft:orange_concrete",
    "minecraft:iron_bars",
    "minecraft:stone_bricks",
    "minecraft:cobblestone",
    "minecraft:clay",
    "minecraft:sandstone",
    "minecraft:polished_deepslate",
    "minecraft:white_concrete",
    "minecraft:orange_terracotta",
    "minecraft:red_terracotta",
    "minecraft:cut_copper",
    "minecraft:sea_lantern",
];

/// The sea surface: water fills `y < SEA` (spec's `sea`).
const SEA: i32 = SEA_LEVEL;

/// One span's heights, worked out once per bridge.
#[derive(Clone, Copy, Debug)]
struct Span {
    /// The flat deck's surface Y.
    deck: i32,
    /// Road grades at the west (-x) and east (+x) ends.
    west: i32,
    east: i32,
}

/// The road grade just outside the reservation at local (lx, 0): the plan's
/// grade where it has one, natural ground otherwise.
fn end_grade(plan: &CityPlan, res: &LandmarkReservation, lx: i32, natural: &dyn Fn(i32, i32) -> Natural) -> i32 {
    let (x, z) = res.frame.to_world(lx, 0);
    plan.grade(x, z).map(|g| g.floor() as i32).unwrap_or_else(|| natural(x, z).ground)
}

/// The plan's ground on the bridge's centreline at local x.
fn centre_ground(plan: &CityPlan, res: &LandmarkReservation, lx: i32) -> Option<i32> {
    let (x, z) = res.frame.to_world(lx, 0);
    plan.grade(x, z).map(|g| g.floor() as i32)
}

/// A deck surface kept on or above the centreline ground.
fn on_ground(plan: &CityPlan, res: &LandmarkReservation, lx: i32, surface: i32) -> i32 {
    centre_ground(plan, res, lx).map_or(surface, |g| surface.max(g))
}

fn span(plan: &CityPlan, res: &LandmarkReservation, natural: &dyn Fn(i32, i32) -> Natural) -> Span {
    static SPANS: OnceLock<Memo<(u64, i32, i32, i32, i32), Span>> = OnceLock::new();
    let memo = SPANS.get_or_init(|| Memo::new(64));
    let key = (plan.seed, plan.id.cell_x, plan.id.cell_z, res.plot.min_x, res.plot.min_z);
    memo.get_or_compute(key, || {
        let area = canvas::local_plot(&res.frame, &res.plot);
        let west = end_grade(plan, res, area.min_x - 1, natural);
        let east = match res.kind {
            Landmark::AirportBridge => canvas::first(plan, Landmark::Airport).map_or_else(|| end_grade(plan, res, area.max_x + 1, natural), |a| a.base_y),
            _ => end_grade(plan, res, area.max_x + 1, natural),
        };
        let (deck, flat) = if res.kind == Landmark::AirportBridge {
            ((MAX_Y - 70).min((SEA + 23).max(west.max(east) + 5)), 170)
        } else {
            let at = |lx: i32| {
                let (x, z) = res.frame.to_world(lx, 0);
                natural(x, z).ground
            };
            ((MAX_Y - 72).min((SEA + 17).max(at(-250).max(at(250)))), 118)
        };
        // Never below the graded ground along the flat span.
        let ground = (-flat..=flat).step_by(8).map(|lx| centre_ground(plan, res, lx).unwrap_or(i32::MIN)).max().unwrap_or(i32::MIN);
        Span { deck: deck.max(ground + 1).min(MAX_Y - 70), west, east }
    })
}

// ---------------------------------------------------------------------------
// Suspension bridge
// ---------------------------------------------------------------------------

/// Deck surface at local x: flat inside 118, ramping to the end road by 250.
fn suspension_surface(s: &Span, lx: i32) -> i32 {
    let side = if lx < 0 { s.west } else { s.east };
    let t = ((lx.abs() - 118) as f64 / 132.0).clamp(0.0, 1.0);
    jround(lerp(s.deck as f64, side as f64, t))
}

/// Main cable rise above the deck surface at |lx| = a.
fn suspension_cable(a: i32) -> i32 {
    if a <= 106 {
        let t = a as f64 / 106.0;
        14 + jround(t * t * 47.0)
    } else {
        61 - jround((a - 106) as f64 * 44.0 / 140.0)
    }
}

pub struct SuspensionBridge;

impl ColumnWriter for SuspensionBridge {
    fn name(&self) -> &'static str {
        "landmarks::bridges::suspension"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::SuspensionBridge, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(res) = canvas::reservation(plan, Landmark::SuspensionBridge, ctx.x, ctx.z) else { return };
        let s = span(plan, res, &|x, z| sink.natural(x, z));
        let (lx, lz) = res.frame.to_local(ctx.x, ctx.z);
        let (x, z) = (ctx.x, ctx.z);
        let (a, b) = (lx.abs(), lz.abs());
        let mut put = |y: i32, name: &str| sink.set([x, y, z], name);
        // The plan's ground, with the channel's water.
        let g = ctx.grade;
        if g < SEA - 1 {
            put(g, "minecraft:gravel");
            for y in g + 1..SEA {
                put(y, "minecraft:water");
            }
        } else {
            put(g, if g <= SEA + 1 { "minecraft:sand" } else { "minecraft:grass_block" });
        }
        let surface = on_ground(plan, res, lx, suspension_surface(&s, lx));
        // Deck.
        if b <= 18 {
            put(surface - 2, "minecraft:deepslate_bricks");
            put(surface - 1, "minecraft:iron_block");
            if b <= 17 {
                let top = if b >= 13 {
                    "minecraft:smooth_stone"
                } else if lz == 0 && lx.rem_euclid(9) < 5 {
                    "minecraft:yellow_concrete"
                } else {
                    "minecraft:gray_concrete"
                };
                put(surface, top);
            } else {
                put(surface, "minecraft:orange_concrete");
                put(surface + 1, "minecraft:orange_concrete");
                put(surface + 2, "minecraft:iron_bars");
            }
        }
        let legs = (104..=108).contains(&a);
        // Stringers carrying the suspenders, alongside the deck.
        if (19..=20).contains(&b) && a < 238 && !legs {
            put(surface - 2, "minecraft:deepslate_bricks");
            put(surface - 1, "minecraft:deepslate_bricks");
        }
        // Towers: legs outside the deck, portal beams across it.
        if legs {
            if (19..=23).contains(&b) {
                for y in g + 1..=s.deck + 61 {
                    put(y, "minecraft:orange_concrete");
                }
            } else if b <= 18 {
                for k in [18, 19, 39, 40, 60, 61] {
                    put(s.deck + k, "minecraft:orange_concrete");
                }
            }
        }
        // Main cables and suspenders.
        if b == 20 && a < 246 && !legs {
            let cy = |l: i32| on_ground(plan, res, l, suspension_surface(&s, l)) + suspension_cable(l.abs());
            let top = cy(lx);
            let low = cy(lx - 1).min(cy(lx + 1)).min(top);
            for y in low..=top {
                put(y, "minecraft:orange_concrete");
            }
            if lx.rem_euclid(12) == 0 && a < 238 {
                for y in surface + 1..low {
                    put(y, "minecraft:iron_bars");
                }
            }
        }
        // Anchorages.
        if a >= 238 && (21..=27).contains(&b) {
            for y in surface - 4..=surface + 16 {
                put(y, "minecraft:stone_bricks");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Airport bridge and harbour basin
// ---------------------------------------------------------------------------

/// The airport bridge's half length.
const HALF: i32 = 480;

fn airport_surface(s: &Span, x: i32) -> i32 {
    let side = if x < 0 { s.west } else { s.east };
    let t = smoothstep((x.abs() - 170) as f64 / (HALF - 170) as f64);
    jround(lerp(s.deck as f64, side as f64, t))
}

/// The basin's shape value: below 1 is water.
fn basin_d(x: i32, z: i32) -> f64 {
    let (xf, zf) = (x as f64, z as f64);
    let u = (xf - 14.0 * (zf / 60.0).psin()) / (220.0 + 12.0 * (zf / 31.0).pcos());
    let v = zf / 167.0;
    u * u + v * v
}

fn airport_cable(s: &Span, x: i32, surface: i32) -> i32 {
    let a = x.abs();
    if a <= 154 {
        let t = a as f64 / 154.0;
        s.deck + 14 + jround(48.0 * t * t)
    } else {
        let t = ((a - 154) as f64 / 148.0).clamp(0.0, 1.0);
        jround(lerp((s.deck + 62) as f64, (surface + 1) as f64, t))
    }
}

pub struct AirportBridge;

impl ColumnWriter for AirportBridge {
    fn name(&self) -> &'static str {
        "landmarks::bridges::airport"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::AirportBridge, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(res) = canvas::reservation(plan, Landmark::AirportBridge, ctx.x, ctx.z) else { return };
        let s = span(plan, res, &|x, z| sink.natural(x, z));
        let (lx, lz) = res.frame.to_local(ctx.x, ctx.z);
        let (wx, wz) = (ctx.x, ctx.z);
        let (a, b) = (lx.abs(), lz.abs());
        let mut put = |y: i32, name: &str| sink.set([wx, y, wz], name);
        // The plan's ground: the basin bed and water, or the banks.
        let g = ctx.grade;
        let d = basin_d(lx, lz);
        if g < SEA - 1 {
            put(g, if d < 0.73 { "minecraft:cobblestone" } else { "minecraft:clay" });
            for y in g + 1..SEA {
                put(y, "minecraft:water");
            }
        } else {
            put(g, if d < 1.15 { "minecraft:sandstone" } else { "minecraft:grass_block" });
        }
        let surface = on_ground(plan, res, lx, airport_surface(&s, lx));
        // Road deck.
        if b <= 18 {
            put(surface - 2, "minecraft:polished_deepslate");
            put(surface - 1, "minecraft:iron_block");
            if b <= 17 {
                let top = if b >= 13 {
                    "minecraft:smooth_stone"
                } else if lz == 0 && lx.rem_euclid(10) < 6 {
                    "minecraft:yellow_concrete"
                } else if b == 7 && lx.rem_euclid(8) < 4 {
                    "minecraft:white_concrete"
                } else {
                    "minecraft:gray_concrete"
                };
                put(surface, top);
                // Light poles every 26 on the sidewalk edge.
                if b == 16 && lx.rem_euclid(26) == 0 && a < HALF - 10 {
                    for y in surface + 1..=surface + 4 {
                        put(y, "minecraft:polished_deepslate");
                    }
                    put(surface + 5, "minecraft:sea_lantern");
                }
            } else {
                put(surface, "minecraft:orange_terracotta");
                put(surface + 1, "minecraft:orange_terracotta");
                if a <= 294 {
                    put(surface - 3, "minecraft:polished_deepslate");
                    put(surface - 4, "minecraft:polished_deepslate");
                }
            }
        }
        let tower = (151..=157).contains(&a);
        if (19..=20).contains(&b) && a < 302 && !tower {
            put(surface - 2, "minecraft:polished_deepslate");
            put(surface - 1, "minecraft:polished_deepslate");
        }
        // Towers outside the deck, with beams across it.
        if tower {
            if (19..=23).contains(&b) {
                for y in g + 1..=s.deck + 62 {
                    put(y, "minecraft:orange_terracotta");
                }
            } else if b <= 18 {
                for k in [19, 20, 41, 42, 61, 62] {
                    put(s.deck + k, "minecraft:orange_terracotta");
                }
            }
        }
        // Cables and suspenders.
        if b == 20 && a < 302 && !tower {
            let cable = |l: i32| airport_cable(&s, l, on_ground(plan, res, l, airport_surface(&s, l)));
            let top = cable(lx);
            let low = cable(lx - 1).min(cable(lx + 1)).min(top);
            for y in low..=top {
                put(y, "minecraft:red_terracotta");
            }
            if lx.rem_euclid(13) == 0 {
                for y in surface + 1..low {
                    put(y, "minecraft:cut_copper");
                }
            }
        }
    }
}
