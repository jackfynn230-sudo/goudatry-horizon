//! The airport district (spec §4.8): an original regional airport with a glass
//! terminal and two concourse arms, jetways with parked airliners, two marked
//! runways, taxiways, cargo hangars, a control tower, the access road, curb and
//! car parks. It replaces the suspension bridge with the airport bridge
//! (`bridges`), which carries the access road over the harbour basin.
//!
//! Local frame: x -288..287 across the runways, z -384..383 along them; local
//! -X faces the city and the bridge. The plan core grades the pad flat at
//! `base_y` inside a 24-block inset and blends the outer ring to the city; open
//! ground and paving there follow its grade, and nothing tall stands in the ring.

use super::canvas::{self, canvas_for, dist, first, world_pos, Canvas, Model};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Rot};

pub const BLOCKS: &[&str] = &[
    "minecraft:grass_block",
    "minecraft:white_concrete",
    "minecraft:light_blue_stained_glass",
    "minecraft:blue_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:smooth_quartz",
    "minecraft:polished_andesite",
    "minecraft:smooth_quartz_slab[type=bottom]",
    "minecraft:smooth_stone_slab[type=bottom]",
    "minecraft:black_concrete",
    "minecraft:polished_blackstone_wall",
    "minecraft:sea_lantern",
    "minecraft:glass",
    "minecraft:gray_concrete",
    "minecraft:smooth_stone",
    "minecraft:black_stained_glass",
    "minecraft:yellow_concrete",
    "minecraft:iron_block",
    "minecraft:barrel[facing=up]",
    "minecraft:oak_planks",
    "minecraft:ladder[facing=north]",
    "minecraft:iron_bars",
    "minecraft:lantern",
    "minecraft:polished_deepslate",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0300;

pub struct Airport;

impl ColumnWriter for Airport {
    fn name(&self) -> &'static str {
        "landmarks::airport"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::Airport, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(res) = canvas::reservation(plan, Landmark::Airport, ctx.x, ctx.z) else { return };
        let model = canvas::cached(plan, TAG, (res.plot.min_x, res.plot.min_z), || build(res));
        let (lx, lz) = res.frame.to_local(ctx.x, ctx.z);
        if model.column(lx, lz).is_empty() {
            // Open grass, on the plan's ground (flat pad or the blend ring).
            sink.set([ctx.x, ctx.grade, ctx.z], "minecraft:grass_block");
            return;
        }
        model.write_column(plan, &res.frame, res.base_y, ctx, sink);
    }
}

/// Hook (spec §4.8 "Hooks"): the runway departure point (surface + 1) and its heading.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn runway_departure(plan: &CityPlan) -> Option<([i32; 3], crate::city::types::Dir)> {
    let res = first(plan, Landmark::Airport)?;
    let heading = match res.frame.rot {
        Rot::R0 => crate::city::types::Dir::South,
        Rot::R90 => crate::city::types::Dir::West,
        Rot::R180 => crate::city::types::Dir::North,
        Rot::R270 => crate::city::types::Dir::East,
    };
    Some((world_pos(res, 235, 1, -235), heading))
}

/// Hook: the terminal curb (drop-off point).
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn terminal_curb(plan: &CityPlan) -> Option<[i32; 3]> {
    first(plan, Landmark::Airport).map(|res| world_pos(res, -149, 1, 15))
}

fn build(res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    aprons(&mut c);
    runways(&mut c);
    access(&mut c);
    terminal(&mut c);
    for x in [32, 75] {
        for side in [-1, 1] {
            jetway(&mut c, x, side);
            airliner(&mut c, x, side);
        }
    }
    for side in [-1, 1] {
        hangar(&mut c, side);
    }
    control_tower(&mut c, 28, 0);
    c.finish()
}

fn in_terminal(x: i32, z: i32) -> bool {
    let hall = (-132..=-15).contains(&x) && z.abs() <= 62;
    let spine = (-22..=4).contains(&x) && z.abs() <= 128;
    let arms = (-22..=91).contains(&x) && (96..=128).contains(&z.abs());
    hall || spine || arms
}

fn aprons(c: &mut Canvas) {
    let stone = c.k("minecraft:smooth_stone");
    let yellow = c.k("minecraft:yellow_concrete");
    for z in -230..=230i32 {
        for x in -22..=103i32 {
            let lead = (x == 32 || x == 75) && (129..=230).contains(&z.abs());
            c.set(x, 0, z, if lead { yellow } else { stone });
        }
    }
    // Cargo aprons in front of the hangars.
    for side in [-1, 1] {
        for z in 214..=294 {
            for x in -145..=-22 {
                c.set(x, 0, z * side, stone);
            }
        }
    }
}

fn runways(c: &mut Canvas) {
    let gray = c.k("minecraft:gray_concrete");
    let white = c.k("minecraft:white_concrete");
    let yellow = c.k("minecraft:yellow_concrete");
    let light = c.k("minecraft:sea_lantern");
    for cx in [155i32, 235] {
        for z in -348..=348i32 {
            for x in cx - 22..=cx + 22 {
                let d = x - cx;
                let az = z.abs();
                let centre = d == 0 && z.rem_euclid(25) < 14 && az < 330;
                let keys = (333..=342).contains(&az) && d.abs() <= 18 && d.rem_euclid(4) < 2;
                let aim = (278..=286).contains(&az) && (6..=10).contains(&d.abs());
                let edge = d.abs() == 21;
                let lamp = (d.abs() == 22 && z.rem_euclid(16) == 0) || (az == 348 && d.rem_euclid(3) == 0);
                c.set(x, 0, z, if lamp { light } else if centre || keys || aim || edge { white } else { gray });
            }
        }
    }
    // Taxi spine and connectors.
    for z in -348..=348i32 {
        for x in 104..=118 {
            c.set(x, 0, z, if x == 111 { yellow } else { gray });
        }
    }
    for (zc, half) in [(319, 7), (206, 6)] {
        for side in [-1, 1] {
            for z in zc - half..=zc + half {
                for x in 119..=212 {
                    if (133..=177).contains(&x) {
                        continue; // the first runway's own surface
                    }
                    c.set(x, 0, z * side, if z == zc { yellow } else { gray });
                }
            }
        }
    }
}

fn light_pole(c: &mut Canvas, x: i32, z: i32) {
    let post = c.k("minecraft:polished_deepslate");
    let light = c.k("minecraft:sea_lantern");
    c.col(x, z, 1, 4, post);
    c.set(x, 5, z, light);
}

fn access(c: &mut Canvas) {
    let area = c.area;
    let gray = c.k("minecraft:gray_concrete");
    let yellow = c.k("minecraft:yellow_concrete");
    let white = c.k("minecraft:white_concrete");
    let stone = c.k("minecraft:smooth_stone");
    for z in -16..=16i32 {
        for x in area.min_x..=-145 {
            let zebra = (-152..=-147).contains(&x) && z.abs() <= 16 && z.rem_euclid(2) == 0;
            let b = if zebra {
                white
            } else if z == 0 && x.rem_euclid(10) < 6 {
                yellow
            } else if z.abs() == 7 && x.rem_euclid(8) < 4 {
                white
            } else {
                gray
            };
            c.set(x, 0, z, b);
        }
    }
    for x in (area.min_x + 26..=-150).step_by(26) {
        light_pole(c, x, 18);
        light_pole(c, x, -18);
    }
    // Curb in front of the terminal, with a crosswalk to the doors.
    for z in -78..=78i32 {
        for x in -144..=-133i32 {
            let cross = z.abs() <= 6 && x.rem_euclid(2) == 0;
            c.set(x, 0, z, if cross { white } else { stone });
        }
    }
    // Car parks either side of the access road.
    for side in [-1, 1] {
        for z in 24..=138i32 {
            for x in -260..=-177i32 {
                let row = (z - 24).rem_euclid(20);
                let stall = row < 6 || row >= 14;
                let line = stall && (x + 260).rem_euclid(7) == 0;
                c.set(x, 0, z * side, if line { white } else { gray });
            }
        }
        for x in (-256..=-180).step_by(26) {
            light_pole(c, x, 81 * side);
        }
    }
}

/// 3x5 glyphs, top row first.
fn glyph(ch: char) -> [&'static str; 5] {
    match ch {
        'A' => ["###", "#.#", "###", "#.#", "#.#"],
        'I' => ["###", ".#.", ".#.", ".#.", "###"],
        'R' => ["##.", "#.#", "##.", "#.#", "#.#"],
        'P' => ["###", "#.#", "###", "#..", "#.."],
        'O' => ["###", "#.#", "#.#", "#.#", "###"],
        'T' => ["###", ".#.", ".#.", ".#.", ".#."],
        _ => ["...", "...", "...", "...", "..."],
    }
}

fn terminal(c: &mut Canvas) {
    let white = c.k("minecraft:white_concrete");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let band = c.k("minecraft:blue_concrete");
    let roof = c.k("minecraft:light_gray_concrete");
    let sky = c.k("minecraft:glass");
    let floor_a = c.k("minecraft:smooth_quartz");
    let floor_b = c.k("minecraft:polished_andesite");
    let light = c.k("minecraft:sea_lantern");
    let counter = c.k("minecraft:polished_andesite");
    let top = c.k("minecraft:smooth_quartz_slab[type=bottom]");
    let belt = c.k("minecraft:black_concrete");
    let rim = c.k("minecraft:smooth_stone_slab[type=bottom]");
    let post = c.k("minecraft:polished_blackstone_wall");
    let air = c.air();
    for z in -128..=128i32 {
        for x in -132..=91i32 {
            if !in_terminal(x, z) {
                continue;
            }
            let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oz)| !in_terminal(x + ox, z + oz));
            c.set(x, 0, z, if (x + z) & 1 == 0 { floor_a } else { floor_b });
            if edge {
                c.col(x, z, 1, 2, white);
                c.col(x, z, 3, 10, glass);
                c.col(x, z, 11, 13, band);
            } else if x.rem_euclid(8) == 4 && z.rem_euclid(8) == 4 {
                c.set(x, 13, z, light);
            }
            let skylight = !edge && x.rem_euclid(12) < 3 && z.rem_euclid(16) < 8;
            c.set(x, 14, z, if skylight { sky } else { roof });
        }
    }
    // Main doors: 17 wide x 4 high on the west facade.
    c.fill(-132, -132, 1, 4, -8, 8, air);
    // The AIRPORT sign over the doors, white on blue.
    let text = "AIRPORT";
    let width = text.len() as i32 * 4 - 1;
    let z0 = -width / 2;
    c.fill(-133, -133, 15, 21, z0 - 2, z0 + width + 1, band);
    for (i, ch) in text.chars().enumerate() {
        for (row, line) in glyph(ch).iter().enumerate() {
            for (col, px) in line.chars().enumerate() {
                if px == '#' {
                    // A viewer outside looks east (+X), so the text runs toward +Z.
                    c.set(-134, 20 - row as i32, z0 + i as i32 * 4 + col as i32, white);
                }
            }
        }
    }
    // Check-in counters at x -106, with queue posts in front.
    for z in -40..=40i32 {
        if z.rem_euclid(8) == 7 {
            continue;
        }
        c.set(-106, 1, z, counter);
        c.set(-106, 2, z, top);
        if z.rem_euclid(4) == 0 {
            c.set(-112, 1, z, post);
        }
    }
    // Two baggage carousels.
    for cz in [-32i32, 32] {
        for z in cz - 4..=cz + 4 {
            for x in -72..=-52i32 {
                let (dx, dz) = ((x + 62).abs(), (z - cz).abs());
                if dx == 10 || dz == 4 {
                    c.set(x, 1, z, belt);
                } else if dx == 9 || dz == 3 {
                    c.set(x, 1, z, rim);
                }
            }
        }
    }
    // Gate seating and desks in the concourse arms.
    for side in [-1, 1] {
        for x in (-14..=86).step_by(4) {
            for z in 100..=104 {
                c.set(x, 1, z * side, top);
            }
        }
        for gx in [32, 75] {
            c.fill(gx - 2, gx + 2, 1, 1, 124 * side, 124 * side, counter);
        }
    }
}

fn jetway(c: &mut Canvas, gx: i32, side: i32) {
    let glass = c.k("minecraft:light_blue_stained_glass");
    let roof = c.k("minecraft:light_gray_concrete");
    let floor = c.k("minecraft:smooth_stone");
    let air = c.air();
    for a in 129..=156 {
        let z = a * side;
        for x in gx - 2..=gx + 2 {
            c.set(x, 0, z, floor);
            c.set(x, 5, z, roof);
            if (x - gx).abs() == 2 {
                c.set(x, 1, z, roof);
                c.col(x, z, 2, 4, glass);
            }
        }
    }
    // Opening into the arm.
    c.fill(gx - 1, gx + 1, 1, 4, 128 * side, 128 * side, air);
}

fn airliner(c: &mut Canvas, gx: i32, side: i32) {
    let white = c.k("minecraft:white_concrete");
    let blue = c.k("minecraft:blue_concrete");
    let window = c.k("minecraft:black_stained_glass");
    let engine = c.k("minecraft:gray_concrete");
    let gear = c.k("minecraft:polished_blackstone_wall");
    // `a` runs from the nose (-26, by the jetway) to the tail (25).
    let at = |a: i32| (182 + a) * side;
    for a in -26..=25i32 {
        let z = at(a);
        // The fuselage tapers over the nose's last 4 and the tail's last 6.
        let r: f64 = if a < -22 { 1.6 + (a + 26) as f64 * 0.4 } else if a > 19 { 3.2 - (a - 19) as f64 * 0.3 } else { 3.2 };
        for dx in -3..=3i32 {
            for rise in 1..=8 {
                let (u, v) = (dx as f64, rise as f64 - 4.5);
                if u * u + v * v > r * r {
                    continue;
                }
                let shell = (dx.abs() + 1) as f64 * (dx.abs() + 1) as f64 + v * v > r * r;
                let b = if shell && rise == 3 {
                    blue
                } else if shell && rise == 5 && a.rem_euclid(2) == 0 && a > -21 && a < 18 {
                    window
                } else {
                    white
                };
                c.set(gx + dx, rise, z, b);
            }
        }
        // Swept wings with engines.
        for dx in 4..=18i32 {
            let lead = -2 + dx / 2;
            if (lead..=lead + 5).contains(&a) {
                c.set(gx + dx, 3, z, white);
                c.set(gx - dx, 3, z, white);
            }
        }
        if (-3..=1).contains(&a) {
            for ex in [-8, 8] {
                c.col(gx + ex, z, 1, 2, engine);
            }
        }
        // Tail fin and tailplane.
        if a >= 17 {
            let fin = 8 + (a - 17);
            c.col(gx, z, 8, fin.min(15), blue);
        }
        if (19..=23).contains(&a) {
            c.fill(gx - 8, gx + 8, 7, 7, z, z, white);
        }
    }
    for (dx, a) in [(0, -20), (-3, 2), (3, 2)] {
        c.set(gx + dx, 1, at(a), gear);
    }
}

fn hangar(c: &mut Canvas, side: i32) {
    let wall = c.k("minecraft:light_gray_concrete");
    let rib = c.k("minecraft:iron_block");
    let roof = c.k("minecraft:light_gray_concrete");
    let floor = c.k("minecraft:smooth_stone");
    let barrel = c.k("minecraft:barrel[facing=up]");
    let crate_ = c.k("minecraft:oak_planks");
    let light = c.k("minecraft:sea_lantern");
    let air = c.air();
    let (x0, x1, a0, a1) = (-243, -145, 222, 286);
    for a in a0..=a1 {
        let z = a * side;
        for x in x0..=x1 {
            c.set(x, 0, z, floor);
            let edge = x == x0 || x == x1 || a == a0 || a == a1;
            if edge {
                let along = if x == x0 || x == x1 { a } else { x };
                c.col(x, z, 1, 16, if along.rem_euclid(4) == 0 { rib } else { wall });
            } else if (x - x0).rem_euclid(9) == 4 && (a - a0).rem_euclid(9) == 4 {
                c.set(x, 16, z, light);
            }
            c.set(x, 17, z, roof);
            // Crate stacks along the back.
            if x < x0 + 12 && x > x0 && a > a0 + 2 && a < a1 - 2 && (a - a0) % 4 != 0 {
                let h = 1 + (x + a).rem_euclid(3);
                c.col(x, z, 1, h, if (x + a) % 2 == 0 { barrel } else { crate_ });
            }
        }
    }
    // Door: 35 wide x 9 high toward the apron (east).
    let mid = (a0 + a1) / 2;
    for a in mid - 17..=mid + 17 {
        c.col(x1, a * side, 1, 9, air);
    }
}

fn control_tower(c: &mut Canvas, tx: i32, tz: i32) {
    let white = c.k("minecraft:white_concrete");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let floor = c.k("minecraft:smooth_quartz");
    let bars = c.k("minecraft:iron_bars");
    let lantern = c.k("minecraft:lantern");
    let ladder = c.k("minecraft:ladder[facing=north]");
    let air = c.air();
    for z in tz - 9..=tz + 9 {
        for x in tx - 9..=tx + 9 {
            let d = dist((x - tx) as f64, (z - tz) as f64);
            if (3.5..=4.5).contains(&d) {
                c.col(x, z, 1, 28, white);
            }
            if d <= 8.5 {
                c.set(x, 29, z, floor);
                c.set(x, 37, z, white);
                if d >= 7.5 {
                    c.col(x, z, 30, 36, glass);
                }
            }
        }
    }
    c.col(tx, tz, 38, 43, bars);
    c.set(tx, 44, tz, lantern);
    c.col(tx, tz + 3, 1, 29, ladder);
    c.fill(tx - 4, tx - 4, 1, 2, tz, tz, air);
}
