//! The launch complex (spec §4.5.1): an original GoudaTry spaceport inspired by
//! a Florida launch site. Assembly building, launch control, two pads with a
//! rocket and service tower, fuel farm, materials yard and the Space Depot
//! showroom (whose lodestones are the fleet-ship shop hook). The authored 256²
//! campus sits in the 384² reservation; the margin is plaza and parking.

use super::canvas::{self, canvas_for, dist, first, world_pos, Canvas, Model};
use super::grounds;
use crate::city::hash::{hash2, unit};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Plot};

pub const BLOCKS: &[&str] = &[
    "minecraft:light_gray_concrete",
    "minecraft:gray_concrete",
    "minecraft:yellow_concrete",
    "minecraft:smooth_stone",
    "minecraft:iron_bars",
    "minecraft:redstone_lamp[lit=false]",
    "minecraft:white_concrete",
    "minecraft:light_blue_stained_glass",
    "minecraft:smooth_stone_slab[type=bottom]",
    "minecraft:polished_deepslate",
    "minecraft:orange_concrete",
    "minecraft:sea_lantern",
    "minecraft:polished_andesite",
    "minecraft:iron_block",
    "minecraft:ladder[facing=north]",
    "minecraft:ladder[facing=south]",
    "minecraft:cyan_stained_glass",
    "minecraft:smooth_quartz_slab[type=bottom]",
    "minecraft:blue_concrete",
    "minecraft:blackstone",
    "minecraft:polished_blackstone",
    "minecraft:polished_blackstone_wall",
    "minecraft:black_concrete",
    "minecraft:glass",
    "minecraft:quartz_block",
    "minecraft:lightning_rod[facing=up]",
    "minecraft:red_concrete",
    "minecraft:barrel[facing=up]",
    "minecraft:light_blue_concrete",
    "minecraft:lodestone",
    "minecraft:air",
];

/// Model cache tag.
const TAG: u32 = 0x1A_0001;

pub struct LaunchComplex;

impl ColumnWriter for LaunchComplex {
    fn name(&self) -> &'static str {
        "landmarks::launch"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::Launch, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        canvas::write_landmark(plan, Landmark::Launch, TAG, ctx, sink, build);
    }
}

/// Hook (spec §7): the Space Depot's three lodestone terminals, in the world.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn space_depot_terminals(plan: &CityPlan) -> Vec<[i32; 3]> {
    first(plan, Landmark::Launch).map_or_else(Vec::new, |r| [-31, -23, -15].iter().map(|&x| world_pos(r, x, 2, 40)).collect())
}

/// Hook: the centre of pad A (the rocket's base) and the service tower's ladder foot.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn rocket_pad(plan: &CityPlan) -> Option<([i32; 3], [i32; 3])> {
    first(plan, Landmark::Launch).map(|r| (world_pos(r, 72, 1, -50), world_pos(r, 99, 1, -50)))
}

fn build(plan: &CityPlan, res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    let core = Plot::new(-128, -128, 127, 127);
    grounds::margin(&mut c, core, plan.layout_seed ^ 0x1A);
    let edge = c.area.max_z;
    grounds::drive(&mut c, -7, 7, core.max_z + 1, edge);
    surface(&mut c, core);
    perimeter(&mut c, core);
    vab(&mut c);
    control_center(&mut c);
    pad(&mut c, 72, -50, false);
    pad(&mut c, 72, 62, true);
    rocket(&mut c, 72, -50);
    service_tower(&mut c);
    fuel_farm(&mut c);
    yard(&mut c, plan.layout_seed);
    showroom(&mut c);
    c.finish()
}

fn surface(c: &mut Canvas, core: Plot) {
    let paving = c.k("minecraft:smooth_stone");
    let crawl = c.k("minecraft:light_gray_concrete");
    let asphalt = c.k("minecraft:gray_concrete");
    let stripe = c.k("minecraft:yellow_concrete");
    let beacon = c.k("minecraft:sea_lantern");
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            let ew = (-51..=78).contains(&x) && (z + 18).abs() <= 9;
            let ns = (x - 72).abs() <= 9 && (-55..=70).contains(&z);
            let access = x.abs() <= 7 && (72..=127).contains(&z);
            let control = (-84..=2).contains(&x) && (z - 92).abs() <= 4;
            let parking = (-42..=24).contains(&x) && (78..=116).contains(&z);
            let b = if ew || ns || access || control {
                // Crawlerway edge beacons every 16.
                let edge = (ew && (z + 18).abs() == 9 && x.rem_euclid(16) == 0) || (ns && (x - 72).abs() == 9 && z.rem_euclid(16) == 0);
                if edge { beacon } else { crawl }
            } else if parking {
                if (x + 42).rem_euclid(7) == 0 && (z - 78).rem_euclid(19) != 9 { stripe } else { asphalt }
            } else {
                paving
            };
            c.set(x, 0, z, b);
        }
    }
}

fn perimeter(c: &mut Canvas, core: Plot) {
    let bars = c.k("minecraft:iron_bars");
    let lamp = c.k("minecraft:redstone_lamp[lit=false]");
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            if core.edge_distance(x, z) != 0 || (z == core.max_z && x.abs() <= 10) {
                continue;
            }
            c.col(x, z, 1, 3, bars);
            if (x + z).rem_euclid(24) == 0 {
                c.set(x, 4, z, lamp);
            }
        }
    }
    // Gate booths either side of the south gate.
    let white = c.k("minecraft:white_concrete");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let roof = c.k("minecraft:smooth_stone_slab[type=bottom]");
    let air = c.air();
    for side in [-1, 1] {
        let (x0, x1) = (12 * side, 19 * side);
        c.walls(x0, x1, 1, 3, 114, 123, white);
        c.fill(x0, x1, 2, 2, 114, 123, glass);
        c.fill(x0 + side, x1 - side, 1, 3, 115, 122, air);
        c.fill(x0, x1, 4, 4, 114, 123, roof);
        // Door facing the gate road.
        c.fill(x0, x0, 1, 2, 118, 119, air);
    }
}

/// The Vehicle Assembly Building: one cavernous high bay.
fn vab(c: &mut Canvas) {
    let (x0, x1, z0, z1, top): (i32, i32, i32, i32, i32) = (-112, -52, -72, 20, 73);
    let white = c.k("minecraft:white_concrete");
    let frame = c.k("minecraft:polished_deepslate");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let light = c.k("minecraft:sea_lantern");
    let orange = c.k("minecraft:orange_concrete");
    let panel = c.k("minecraft:gray_concrete");
    let deck = c.k("minecraft:polished_andesite");
    let bars = c.k("minecraft:iron_bars");
    let iron = c.k("minecraft:iron_block");
    let ladder = c.k("minecraft:ladder[facing=north]");
    let air = c.air();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let along = if x == x0 || x == x1 { z } else { x };
            let wall = x == x0 || x == x1 || z == z0 || z == z1;
            if wall {
                for r in 1..top {
                    let b = if r % 9 == 0 || along.rem_euclid(10) == 0 {
                        frame
                    } else if [8, 20, 36, 52, 67].contains(&r) && along.rem_euclid(10) == 5 {
                        light
                    } else if (12..=60).contains(&r) && (3..=6).contains(&(r % 9)) {
                        glass
                    } else {
                        white
                    };
                    c.set(x, r, z, b);
                }
            } else if (x - x0).rem_euclid(10) == 5 && (z - z0).rem_euclid(12) == 6 {
                c.set(x, 0, z, light);
            }
            c.set(x, top, z, if (x + z).rem_euclid(9) == 0 { frame } else { white });
        }
    }
    // Perimeter work galleries, 7 deep every 12 rises (clear of the crawler door).
    for r in (12..top - 6).step_by(12) {
        for z in z0 + 1..z1 {
            for x in x0 + 1..x1 {
                let inner = (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
                if inner > 7 || (x > x1 - 9 && (-35..=-1).contains(&z) && r <= 54) {
                    continue;
                }
                c.set(x, r, z, if inner == 7 { frame } else { deck });
                if inner == 7 {
                    c.set(x, r + 1, z, bars);
                }
            }
        }
    }
    // Four full-height columns.
    for (cx, cz) in [(-97, -49), (-67, -49), (-97, -3), (-67, -3)] {
        c.fill(cx, cx + 1, 1, top - 1, cz, cz + 1, iron);
    }
    // Ladder up the south wall to every gallery.
    c.col(-108, z1 - 1, 1, top - 8, ladder);
    // East crawler door: 35 wide x 54 high, raised panels over a 12-high opening.
    for z in -35..=-1i32 {
        for r in 1..=54i32 {
            let edge = z == -35 || z == -1 || r == 54;
            let b = if edge {
                orange
            } else if r <= 12 {
                air
            } else if r % 9 == 0 {
                orange
            } else {
                panel
            };
            c.set(x1, r, z, b);
        }
    }
    // Walk-in door on the front.
    c.fill(-83, -81, 1, 3, z1, z1, air);
}

/// Launch Control Center: three storeys of consoles.
fn control_center(c: &mut Canvas) {
    let (x0, x1, z0, z1) = (-112, -55, 55, 92);
    let white = c.k("minecraft:white_concrete");
    let glass = c.k("minecraft:cyan_stained_glass");
    let floor = c.k("minecraft:polished_andesite");
    let console = c.k("minecraft:smooth_quartz_slab[type=bottom]");
    let desk = c.k("minecraft:polished_deepslate");
    let light = c.k("minecraft:sea_lantern");
    let blue = c.k("minecraft:blue_concrete");
    let ladder = c.k("minecraft:ladder[facing=south]");
    let air = c.air();
    c.fill(x0, x1, 18, 18, z0, z1, white);
    for s in 0..3i32 {
        let r0 = s * 6;
        if s > 0 {
            c.fill(x0 + 1, x1 - 1, r0, r0, z0 + 1, z1 - 1, floor);
        }
        for z in z0..=z1 {
            for x in x0..=x1 {
                let wall = x == x0 || x == x1 || z == z0 || z == z1;
                if wall {
                    for r in r0 + 1..=r0 + 5 {
                        let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                        c.set(x, r, z, if !corner && (2..=4).contains(&(r - r0)) { glass } else { white });
                    }
                    continue;
                }
                // Console rows on the 8-diagonal.
                if (z - z0).rem_euclid(5) == 3 && (x + z).rem_euclid(8) != 0 && x > x0 + 2 && x < x1 - 2 {
                    c.set(x, r0 + 1, z, desk);
                    c.set(x, r0 + 2, z, console);
                }
                // Ceiling light grid.
                if (x - x0).rem_euclid(6) == 3 && (z - z0).rem_euclid(6) == 3 {
                    c.set(x, r0 + 6, z, light);
                }
            }
        }
    }
    // Roof emblem: an orbit ring around a white star (original, no lettering).
    let (ex, ez) = (-83, 73);
    for z in ez - 9..=ez + 9 {
        for x in ex - 12..=ex + 12 {
            let (dx, dz) = ((x - ex) as f64, (z - ez) as f64);
            let (ax, az) = (dx / 12.0, dz / 6.0);
            let ring = (ax * ax + az * az).sqrt();
            if (0.82..=1.0).contains(&ring) || dist(dx, dz) <= 4.5 {
                c.set(x, 19, z, blue);
            }
            if (dx.abs() <= 0.5 && dz.abs() <= 3.0) || (dz.abs() <= 0.5 && dx.abs() <= 3.0) {
                c.set(x, 19, z, white);
            }
        }
    }
    c.col(x0 + 2, z0 + 1, 1, 17, ladder);
    c.fill(-85, -83, 1, 3, z1, z1, air);
}

/// A launch pad of radius 34; pad B carries an erector deck instead of a rocket.
fn pad(c: &mut Canvas, px: i32, pz: i32, erector: bool) {
    let rim = c.k("minecraft:polished_deepslate");
    let trench = c.k("minecraft:blackstone");
    let deck = c.k("minecraft:light_gray_concrete");
    let bars = c.k("minecraft:iron_bars");
    let post = c.k("minecraft:polished_blackstone_wall");
    let light = c.k("minecraft:sea_lantern");
    let iron = c.k("minecraft:iron_block");
    let air = c.air();
    for z in pz - 34..=pz + 34 {
        for x in px - 34..=px + 34 {
            let (dx, dz) = (x - px, z - pz);
            let r = dist(dx as f64, dz as f64);
            if r > 34.0 {
                continue;
            }
            if r >= 30.0 {
                c.col(x, z, 0, 1, rim);
                if r >= 33.0 && (x + z).rem_euclid(6) == 0 {
                    c.set(x, 2, z, bars);
                }
            } else if dx.abs() <= 3 || dz.abs() <= 3 {
                c.set(x, 0, z, trench);
                c.set(x, 1, z, air);
            } else {
                c.col(x, z, 0, 1, deck);
            }
        }
    }
    for (sx, sz) in [(19, 19), (-19, 19), (19, -19), (-19, -19)] {
        c.col(px + sx, pz + sz, 2, 9, post);
        c.set(px + sx, 10, pz + sz, light);
    }
    if erector {
        c.fill(px - 4, px + 4, 2, 2, pz - 4, pz + 4, iron);
    }
}

/// The rocket on pad A, standing on the deck (its rise 1 is the canvas rise 2).
fn rocket(c: &mut Canvas, px: i32, pz: i32) {
    let white = c.k("minecraft:white_concrete");
    let base = c.k("minecraft:polished_blackstone");
    let black = c.k("minecraft:black_concrete");
    let glass = c.k("minecraft:glass");
    let nose = c.k("minecraft:quartz_block");
    let orange = c.k("minecraft:orange_concrete");
    let fin = c.k("minecraft:gray_concrete");
    let rod = c.k("minecraft:lightning_rod[facing=up]");
    let bars = c.k("minecraft:iron_bars");
    let radius = |rr: i32| match rr {
        ..=8 => 6,
        ..=58 => 5,
        ..=66 => 4,
        ..=72 => 3,
        ..=77 => 2,
        _ => 1,
    };
    for rr in 1..=80i32 {
        let rad = radius(rr);
        for dz in -rad..=rad {
            for dx in -rad..=rad {
                let d2 = dx * dx + dz * dz;
                if d2 > rad * rad + rad {
                    continue;
                }
                let shell = d2 > (rad - 1) * (rad - 1) + (rad - 1);
                let b = if rr <= 2 {
                    base
                } else if [14, 30, 48, 60].contains(&rr) {
                    black
                } else if (34..=35).contains(&rr) && shell {
                    glass
                } else if rr >= 67 {
                    nose
                } else {
                    white
                };
                c.set(px + dx, rr + 1, pz + dz, b);
            }
        }
    }
    c.set(px, 82, pz, bars);
    c.set(px, 83, pz, rod);
    // Boosters either side.
    for side in [-9, 9] {
        for rr in 1..=50i32 {
            let rad = if rr <= 46 { 3 } else if rr <= 48 { 2 } else { 1 };
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    if dx * dx + dz * dz > rad * rad + 1 {
                        continue;
                    }
                    let b = if rr == 24 || rr == 39 { orange } else if rr <= 2 { base } else { white };
                    c.set(px + side + dx, rr + 1, pz + dz, b);
                }
            }
        }
    }
    // Fins on the z axis (the boosters hold the x axis).
    for side in [-1, 1] {
        for a in 5..=12i32 {
            let h = 16 - a;
            c.col(px, pz + side * a, 2, h + 1, fin);
        }
    }
}

/// Service tower beside the rocket, with swing arms.
fn service_tower(c: &mut Canvas) {
    let (x0, x1, z0, z1, top) = (94, 105, -62, -39, 84);
    let red = c.k("minecraft:red_concrete");
    let white = c.k("minecraft:white_concrete");
    let bars = c.k("minecraft:iron_bars");
    let deck = c.k("minecraft:polished_andesite");
    let iron = c.k("minecraft:iron_block");
    let ladder = c.k("minecraft:ladder[facing=north]");
    for z in z0..=z1 {
        for x in x0..=x1 {
            let leg = (x <= x0 + 1 || x >= x1 - 1) && (z <= z0 + 1 || z >= z1 - 1);
            let face = x == x0 || x == x1 || z == z0 || z == z1;
            for r in 1..=top {
                if leg {
                    c.set(x, r, z, if (r / 8) % 2 == 0 { red } else { white });
                } else if r % 8 == 0 {
                    c.set(x, r, z, deck);
                } else if face && (x + z + r).rem_euclid(3) == 0 {
                    c.set(x, r, z, bars);
                }
            }
        }
    }
    // Ladder shaft with its spine.
    c.col(99, -49, 1, top, deck);
    c.col(99, -50, 1, top - 1, ladder);
    // Swing arms toward the rocket at x 72.
    for r in [16, 32, 48, 64] {
        c.fill(78, x0 - 1, r, r, -51, -49, iron);
        for x in 78..x0 {
            c.set(x, r + 1, -52, bars);
            c.set(x, r + 1, -48, bars);
        }
    }
}

fn fuel_farm(c: &mut Canvas) {
    let white = c.k("minecraft:white_concrete");
    let red = c.k("minecraft:red_concrete");
    for (tx, tz) in [(28, 72), (48, 88), (29, 103), (62, 96)] {
        for z in tz - 7..=tz + 7 {
            for x in tx - 7..=tx + 7 {
                let d = dist((x - tx) as f64, (z - tz) as f64);
                if d > 7.4 {
                    continue;
                }
                // Cylinder to rise 8, then a dome ending at rise 12.
                let dome = if d <= 2.5 { 12 } else if d <= 4.5 { 11 } else if d <= 6.0 { 10 } else { 8 };
                c.col(x, z, 1, dome, white);
                if d > 6.4 {
                    c.set(x, 5, z, red);
                }
            }
        }
    }
}

fn yard(c: &mut Canvas, seed: u64) {
    let iron = c.k("minecraft:iron_block");
    let barrel = c.k("minecraft:barrel[facing=up]");
    for z in -67..=-50i32 {
        for x in -47..=-31i32 {
            if (x + 47) % 4 == 3 || (z + 67) % 5 == 4 {
                continue;
            }
            let h = hash2(seed, x as i64, z as i64, 0x7A2D);
            let tall = 1 + (unit(h) * 3.0) as i32;
            c.col(x, z, 1, tall, if (h >> 50) & 1 == 0 { iron } else { barrel });
        }
    }
}

/// The Space Depot showroom (fleet-ship shop).
fn showroom(c: &mut Canvas) {
    let (x0, x1, z0, z1, top) = (-42, -4, 28, 66, 15);
    let white = c.k("minecraft:white_concrete");
    let quartz = c.k("minecraft:quartz_block");
    let ship = c.k("minecraft:light_blue_concrete");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let counter = c.k("minecraft:polished_deepslate");
    let lodestone = c.k("minecraft:lodestone");
    let blue = c.k("minecraft:blue_concrete");
    let light = c.k("minecraft:sea_lantern");
    let air = c.air();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let wall = x == x0 || x == x1 || z == z0 || z == z1;
            if wall {
                c.col(x, z, 1, top - 1, if z == z1 { glass } else { white });
            } else {
                // Starship silhouette inlaid in a quartz/white checker.
                let (sx, sz) = (x + 23, z - 44);
                let fuselage = sx.abs() <= 1 && (0..=14).contains(&sz);
                let wings = (5..=9).contains(&sz) && sx.abs() <= 9 - (sz - 7).abs();
                let tail = (11..=14).contains(&sz) && sx.abs() <= 3;
                c.set(x, 0, z, if fuselage || wings || tail { ship } else if (x + z) & 1 == 0 { quartz } else { white });
                if (x - x0).rem_euclid(6) == 3 && (z - z0).rem_euclid(6) == 3 {
                    c.set(x, top - 1, z, light);
                }
            }
            c.set(x, top, z, if (x + 23).abs() <= 2 { blue } else { white });
        }
    }
    c.fill(-34, -12, 1, 1, 40, 40, counter);
    for x in [-31, -23, -15] {
        c.set(x, 2, 40, lodestone);
    }
    c.fill(-25, -21, 1, 4, z1, z1, air);
}
