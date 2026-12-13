//! The opera house (spec §4.5.2): an original harbour-side concert hall with
//! five white sail shells over a glazed elliptical hall. Spec §8.5 asked for the
//! empty auditorium to be furnished: it now has a proscenium stage with curtains
//! and stage lights, raked seating with aisles, and a foyer by the doors.

use super::canvas::{self, canvas_for, clamp01, dist, jround, Canvas, Model};
use super::grounds;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Plot};
use crate::terrain::fmath::Portable;

pub const BLOCKS: &[&str] = &[
    "minecraft:smooth_quartz",
    "minecraft:smooth_stone",
    "minecraft:light_blue_stained_glass",
    "minecraft:sea_lantern",
    "minecraft:quartz_pillar[axis=y]",
    "minecraft:quartz_pillar[axis=x]",
    "minecraft:white_concrete",
    "minecraft:lantern[hanging=true]",
    "minecraft:dark_oak_planks",
    "minecraft:dark_oak_stairs[facing=south,half=bottom,shape=straight]",
    "minecraft:red_wool",
    "minecraft:spruce_planks",
    "minecraft:red_nether_brick_stairs[facing=south,half=bottom,shape=straight]",
    "minecraft:end_rod[facing=down]",
    "minecraft:polished_blackstone",
    "minecraft:red_carpet",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0002;

pub struct OperaHouse;

impl ColumnWriter for OperaHouse {
    fn name(&self) -> &'static str {
        "landmarks::opera"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::Opera, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        canvas::write_landmark(plan, Landmark::Opera, TAG, ctx, sink, build);
    }
}

/// The sail shells: (cx, cz, halfX, halfZ, height, lean).
const SHELLS: [(i32, i32, f64, f64, f64, f64); 5] = [
    (-42, -7, 42.0, 48.0, 43.0, -1.0),
    (0, -15, 48.0, 55.0, 57.0, 0.0),
    (42, -7, 42.0, 48.0, 43.0, 1.0),
    (-23, 27, 34.0, 37.0, 32.0, -1.0),
    (23, 27, 34.0, 37.0, 32.0, 1.0),
];

/// Hall ellipse half axes.
const HALL: (f64, f64) = (76.0, 53.0);

fn hall_r(x: i32, z: i32) -> f64 {
    let (a, b) = (x as f64 / HALL.0, z as f64 / HALL.1);
    (a * a + b * b).sqrt()
}

/// The canopy rise over the hall at normalised radius `r`.
fn canopy(r: f64) -> i32 {
    14 + jround(4.0 * (1.0 - r))
}

/// A shell's roof rise at (x, z), if the shell covers it.
fn shell_roof(s: &(i32, i32, f64, f64, f64, f64), x: i32, z: i32) -> Option<i32> {
    let &(cx, cz, hx, hz, h, lean) = s;
    let (dx, dz) = ((x - cx) as f64 / hx, (z - cz) as f64 / hz);
    if dz < 0.0 {
        return None;
    }
    let r = dist(dx, dz);
    if r > 1.0 {
        return None;
    }
    let rise = h * (1.0 - r).ppow(0.42) * (0.62 + 0.38 * clamp01((1.0 - dz) / 2.0)) * (1.0 - (((dx - lean * 0.18).abs()) * 0.24).min(0.38));
    Some(13 + jround(rise))
}

fn build(plan: &CityPlan, res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    let core = Plot::new(-96, -96, 95, 95);
    grounds::margin(&mut c, core, plan.layout_seed ^ 0x0E);
    podium(&mut c, core);
    hall(&mut c);
    auditorium(&mut c);
    shells(&mut c);
    portal(&mut c);
    c.finish()
}

fn podium(c: &mut Canvas, core: Plot) {
    let quartz = c.k("minecraft:smooth_quartz");
    let stone = c.k("minecraft:smooth_stone");
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            let (a, b) = (x as f64 / 88.0, z as f64 / 66.0);
            // The quartz podium inside its promenade (smooth stone to the core edge).
            c.set(x, 0, z, if a * a + b * b <= 1.0 { quartz } else { stone });
        }
    }
}

fn hall(c: &mut Canvas) {
    let glass = c.k("minecraft:light_blue_stained_glass");
    let mullion = c.k("minecraft:smooth_quartz");
    let lantern = c.k("minecraft:sea_lantern");
    let air = c.air();
    for z in -54..=54i32 {
        for x in -77..=77i32 {
            let r = hall_r(x, z);
            if r > 1.0 {
                continue;
            }
            if r >= 0.91 {
                let deg = (z as f64).patan2(x as f64) * (180.0 / std::f64::consts::PI);
                let m = (deg.rem_euclid(12.0) < 1.5) || r >= 0.985;
                let door = z > 0 && x.abs() <= 9;
                for rise in 1..=13i32 {
                    let b = if door && rise <= 8 {
                        air
                    } else if m || rise == 13 {
                        mullion
                    } else {
                        glass
                    };
                    c.set(x, rise, z, b);
                }
            } else if x.rem_euclid(11) == 0 && z.rem_euclid(11) == 0 {
                c.set(x, 0, z, lantern);
            }
            // The sealed canopy (sails rise over it).
            c.set(x, canopy(r), z, mullion);
        }
    }
}

/// The furnished auditorium: stage at the back (-Z), seats facing it, foyer by the doors.
fn auditorium(c: &mut Canvas) {
    let deck = c.k("minecraft:dark_oak_planks");
    let step = c.k("minecraft:dark_oak_stairs[facing=south,half=bottom,shape=straight]");
    let curtain = c.k("minecraft:red_wool");
    let pillar = c.k("minecraft:quartz_pillar[axis=y]");
    let beam = c.k("minecraft:quartz_pillar[axis=x]");
    let tier = c.k("minecraft:spruce_planks");
    let seat = c.k("minecraft:red_nether_brick_stairs[facing=south,half=bottom,shape=straight]");
    let spot = c.k("minecraft:end_rod[facing=down]");
    let pit = c.k("minecraft:polished_blackstone");
    let carpet = c.k("minecraft:red_carpet");
    let inside = |x: i32, z: i32, margin: f64| hall_r(x, z) < 0.91 - margin;
    // Stage: a two-high deck with a front step, backed by curtains.
    for z in -46..=-28i32 {
        for x in -32..=32i32 {
            if !inside(x, z, 0.02) {
                continue;
            }
            if z == -28 {
                c.set(x, 1, z, step);
            } else {
                c.col(x, z, 1, 2, deck);
            }
            if z <= -43 {
                c.col(x, z, 3, 12, curtain);
            }
        }
    }
    // Proscenium arch and stage lights.
    for side in [-33, 33] {
        c.col(side, -29, 1, 12, pillar);
        c.col(side, -30, 1, 12, pillar);
    }
    c.fill(-33, 33, 12, 13, -30, -29, beam);
    for x in (-27..=27).step_by(6) {
        c.set(x, 11, -31, spot);
    }
    // Orchestra pit floor in front of the stage.
    for z in -27..=-22i32 {
        for x in -28..=28i32 {
            if inside(x, z, 0.02) {
                c.set(x, 0, z, pit);
            }
        }
    }
    // Raked seating: rows every 2 blocks, rising one block every 3 rows.
    for z in -20..=33i32 {
        let k = (z + 20) / 2;
        let rise = 1 + k / 3;
        for x in -46..=46i32 {
            if !inside(x, z, 0.04) {
                continue;
            }
            let aisle = x.abs() <= 1 || (x.abs() - 19).abs() <= 1;
            if rise > 1 {
                c.col(x, z, 1, rise - 1, tier);
            }
            if aisle {
                c.set(x, rise, z, tier);
                c.set(x, rise + 1, z, carpet);
            } else if (z + 20) % 2 == 0 {
                c.set(x, rise, z, seat);
            } else {
                c.set(x, rise, z, tier);
            }
        }
    }
}

fn shells(c: &mut Canvas) {
    let white = c.k("minecraft:white_concrete");
    let rib = c.k("minecraft:quartz_pillar[axis=y]");
    let under = c.k("minecraft:smooth_quartz");
    let lantern = c.k("minecraft:lantern[hanging=true]");
    let glass = c.k("minecraft:light_blue_stained_glass");
    for s in &SHELLS {
        let &(cx, cz, hx, hz, _, _) = s;
        let (rx, rz) = (hx.ceil() as i32 + 1, hz.ceil() as i32 + 1);
        for z in cz..=cz + rz {
            for x in cx - rx..=cx + rx {
                let Some(top) = shell_roof(s, x, z) else { continue };
                // Close the surface down to the lowest neighbour.
                let low = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .map(|&(ox, oz)| shell_roof(s, x + ox, z + oz).unwrap_or(13))
                    .min()
                    .unwrap_or(top)
                    .min(top);
                let is_rib = (x - cx).rem_euclid(7) == 0 || (z - cz).rem_euclid(9) == 0;
                c.col(x, z, low.max(13), top, if is_rib { rib } else { white });
                c.set(x, low.max(13) - 1, z, under);
                if is_rib && (x - cx).rem_euclid(7) == 0 && (z - cz).rem_euclid(9) == 0 && low > 20 {
                    c.set(x, low - 2, z, lantern);
                }
                // Glaze the open back of the sail above the hall canopy.
                if z == cz {
                    let floor = if hall_r(x, z) <= 1.0 { canopy(hall_r(x, z)) + 1 } else { 1 };
                    if top - 1 >= floor {
                        c.col(x, z, floor, top - 1, glass);
                    }
                }
            }
        }
    }
}

fn portal(c: &mut Canvas) {
    let post = c.k("minecraft:quartz_pillar[axis=y]");
    let quartz = c.k("minecraft:smooth_quartz");
    let light = c.k("minecraft:sea_lantern");
    for (x, z) in [(-11, 47), (11, 47), (-11, 55), (11, 55)] {
        c.col(x, z, 1, 9, post);
    }
    for z in 47..=55i32 {
        for x in -11..=11i32 {
            c.set(x, 10, z, if (x + z) % 3 == 0 { light } else { quartz });
        }
    }
}
