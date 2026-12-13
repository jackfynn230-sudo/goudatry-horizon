//! The research campus (spec §4.5.4, Java's "S.T.A.R.-style labs"): an
//! original GoudaTry lab ring around an open accelerator court, with three
//! leaning glass towers. Spec §8.5's unused LAB use lands here: every ring
//! storey has lab benches with brewing stands, and stair-ladder cores link the
//! floors to the towers.

use super::canvas::{self, canvas_for, dist, jround, Canvas, Model};
use super::grounds;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Plot};
use crate::terrain::fmath::Portable;

pub const BLOCKS: &[&str] = &[
    "minecraft:smooth_quartz",
    "minecraft:light_gray_concrete",
    "minecraft:smooth_stone",
    "minecraft:gray_concrete",
    "minecraft:iron_block",
    "minecraft:tinted_glass",
    "minecraft:sea_lantern",
    "minecraft:cyan_stained_glass",
    "minecraft:light_blue_stained_glass",
    "minecraft:ladder[facing=north]",
    "minecraft:polished_andesite",
    "minecraft:smooth_quartz_slab[type=bottom]",
    "minecraft:brewing_stand",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0004;

pub struct ResearchCampus;

impl ColumnWriter for ResearchCampus {
    fn name(&self) -> &'static str {
        "landmarks::starlabs"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::StarLabs, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        canvas::write_landmark(plan, Landmark::StarLabs, TAG, ctx, sink, build);
    }
}

/// Towers: (x, z, height, lean).
const TOWERS: [(i32, i32, i32, i32); 3] = [(-58, -12, 82, -1), (58, -12, 82, 1), (0, 62, 68, 0)];

const CAP: i32 = 29;

fn build(plan: &CityPlan, res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    let core = Plot::new(-128, -128, 127, 127);
    grounds::margin(&mut c, core, plan.layout_seed ^ 0x57A);
    let edge = c.area.max_z;
    grounds::drive(&mut c, -7, 7, core.max_z + 1, edge);
    ground(&mut c, core);
    ring(&mut c);
    accelerator(&mut c);
    for t in TOWERS {
        tower(&mut c, t);
    }
    c.finish()
}

fn ground(c: &mut Canvas, core: Plot) {
    let quartz = c.k("minecraft:smooth_quartz");
    let walk = c.k("minecraft:light_gray_concrete");
    let stone = c.k("minecraft:smooth_stone");
    let gray = c.k("minecraft:gray_concrete");
    let rail = c.k("minecraft:light_blue_stained_glass");
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            let r = dist(x as f64, z as f64);
            let (ax, az) = (x.abs(), z.abs());
            let concourse = (ax <= 5 && (43..=105).contains(&az)) || (az <= 5 && (43..=105).contains(&ax));
            let approach = ax <= 5 && z > 105;
            let radial = r >= 96.0 && r <= 116.0 && (ax - az).abs() <= 2;
            let b = if concourse {
                quartz
            } else if approach || radial {
                walk
            } else if r <= 116.0 {
                stone
            } else {
                gray
            };
            c.set(x, 0, z, b);
            // Glass rails along the concourse edges, outside the ring.
            if r > 97.0 && ((ax == 6 && (97..=105).contains(&az)) || (az == 6 && (97..=105).contains(&ax))) {
                c.set(x, 1, z, rail);
            }
        }
    }
}

fn ring(c: &mut Canvas) {
    let quartz = c.k("minecraft:smooth_quartz");
    let iron = c.k("minecraft:iron_block");
    let tinted = c.k("minecraft:tinted_glass");
    let light = c.k("minecraft:sea_lantern");
    let bench = c.k("minecraft:polished_andesite");
    let top = c.k("minecraft:smooth_quartz_slab[type=bottom]");
    let brew = c.k("minecraft:brewing_stand");
    let ladder = c.k("minecraft:ladder[facing=north]");
    let air = c.air();
    for z in -97..=97i32 {
        for x in -97..=97i32 {
            let r = dist(x as f64, z as f64);
            if !(47.0..=96.5).contains(&r) {
                continue;
            }
            let deg = (z as f64).patan2(x as f64) * (180.0 / std::f64::consts::PI);
            let rib = deg.rem_euclid(15.0) < 1.6;
            let wall = r >= 94.5 || r <= 48.5;
            // The arched entrance through both walls on each axis.
            let lateral = if x.abs() <= z.abs() { x.abs() } else { z.abs() };
            let arch = if lateral <= 5 { 8 + jround(((25 - lateral * lateral).max(0) as f64).sqrt()) } else { 0 };
            for rise in 1..=CAP {
                if rise <= arch {
                    c.set(x, rise, z, air);
                    continue;
                }
                let b = if rise == CAP || (rise % 7 == 0 && !wall) {
                    if x.rem_euclid(11) == 0 && z.rem_euclid(11) == 0 && !wall && rise < CAP { light } else if rise == CAP { quartz } else { iron }
                } else if wall {
                    if rib {
                        iron
                    } else if (2..=5).contains(&(rise % 7)) {
                        tinted
                    } else {
                        quartz
                    }
                } else {
                    continue;
                };
                c.set(x, rise, z, b);
            }
            // Lab benches on every storey, clear of the arches.
            if !wall && arch == 0 && (58.0..=84.0).contains(&r) && x.rem_euclid(9) == 0 && z.rem_euclid(5) <= 1 {
                for s in 0..4i32 {
                    let f = s * 7;
                    c.set(x, f + 1, z, bench);
                    c.set(x, f + 2, z, if (x + z + s).rem_euclid(4) == 0 { brew } else { top });
                }
            }
        }
    }
    // Ladder cores on the diagonals, up to the roof.
    for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        let (x, z) = (50 * sx, 50 * sz);
        c.col(x, z, 1, CAP - 1, iron);
        c.col(x, z - 1, 1, CAP, ladder);
    }
}

fn accelerator(c: &mut Canvas) {
    let iron = c.k("minecraft:iron_block");
    let light = c.k("minecraft:sea_lantern");
    let cyan = c.k("minecraft:cyan_stained_glass");
    for z in -31..=31i32 {
        for x in -31..=31i32 {
            let r = dist(x as f64, z as f64);
            if (26.0..=30.0).contains(&r) {
                c.col(x, z, 1, 2, iron);
                if (27.5..=28.5).contains(&r) && (x + z).rem_euclid(4) == 0 {
                    c.set(x, 3, z, light);
                }
            } else if r < 26.0 && (x.abs() <= 1 || z.abs() <= 1) {
                c.set(x, 0, z, cyan);
            }
        }
    }
}

fn tower(c: &mut Canvas, (tx, tz, h, lean): (i32, i32, i32, i32)) {
    let tinted = c.k("minecraft:tinted_glass");
    let quartz = c.k("minecraft:smooth_quartz");
    let iron = c.k("minecraft:iron_block");
    let ladder = c.k("minecraft:ladder[facing=north]");
    for k in 0..=h {
        let p = k as f64 / h as f64;
        let hx = (12 - (6.0 * p).floor() as i32).max(5);
        let hz = (10 - (5.0 * p).floor() as i32).max(4);
        let cx = tx + jround(7.0 * p) * lean;
        let rise = CAP + k;
        for z in tz - hz..=tz + hz {
            for x in cx - hx..=cx + hx {
                let edge = x == cx - hx || x == cx + hx || z == tz - hz || z == tz + hz;
                if k == h {
                    c.set(x, rise, z, iron);
                } else if edge {
                    let along = if x == cx - hx || x == cx + hx { z } else { x };
                    let brace = (along + k).rem_euclid(14) == 0 || (along - k).rem_euclid(14) == 0;
                    c.set(x, rise, z, if brace { iron } else { tinted });
                } else if k % 7 == 0 {
                    c.set(x, rise, z, quartz);
                }
            }
        }
    }
    // Ladder from the ring's top storey to the cap.
    let lx = tx + 3 * lean;
    c.col(lx, tz + 1, CAP - 6, CAP + h - 1, quartz);
    c.col(lx, tz, CAP - 6, CAP + h - 1, ladder);
}
