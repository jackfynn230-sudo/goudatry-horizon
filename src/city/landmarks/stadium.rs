//! The football stadium (spec §4.5.5): an oval bowl of raked seating around a
//! marked field and running track, a glazed outer wall with four entrance
//! tunnels, a cantilevered canopy on columns, floodlight masts and car parks.

use super::canvas::{self, canvas_for, clamp01, first, jround, world_pos, Canvas, Model};
use super::grounds;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, Plot};

pub const BLOCKS: &[&str] = &[
    "minecraft:green_concrete",
    "minecraft:blue_concrete",
    "minecraft:white_concrete",
    "minecraft:yellow_concrete",
    "minecraft:red_terracotta",
    "minecraft:stone_bricks",
    "minecraft:lantern",
    "minecraft:lantern[hanging=true]",
    "minecraft:smooth_quartz",
    "minecraft:light_blue_stained_glass",
    "minecraft:iron_block",
    "minecraft:iron_bars",
    "minecraft:sea_lantern",
    "minecraft:gray_concrete",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0005;

pub struct Stadium;

impl ColumnWriter for Stadium {
    fn name(&self) -> &'static str {
        "landmarks::stadium"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        canvas::reservation(plan, Landmark::Stadium, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        canvas::write_landmark(plan, Landmark::Stadium, TAG, ctx, sink, build);
    }
}

/// Hook (spec §7): the centre spot of the field, standing height.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn field_centre(plan: &CityPlan) -> Option<[i32; 3]> {
    first(plan, Landmark::Stadium).map(|r| world_pos(r, 0, 1, 0))
}

fn oval(x: i32, z: i32) -> f64 {
    let (a, b) = (x as f64 / 142.0, z as f64 / 106.0);
    (a * a + b * b).sqrt()
}

fn canopy_rise(o: f64) -> Option<i32> {
    (0.78..=1.01).contains(&o).then(|| 31 + jround(18.0 * clamp01((1.01 - o) / 0.23)))
}

fn build(plan: &CityPlan, res: &LandmarkReservation) -> Model {
    let mut c = canvas_for(res);
    let core = Plot::new(-160, -128, 159, 127);
    grounds::margin(&mut c, core, plan.layout_seed ^ 0x57AD);
    let edge = c.area.max_z;
    grounds::drive(&mut c, -7, 7, core.max_z + 1, edge);
    bowl(&mut c, core);
    field(&mut c);
    canopy(&mut c);
    for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        floodlight(&mut c, 112 * sx, 78 * sz);
    }
    c.finish()
}

fn bowl(c: &mut Canvas, core: Plot) {
    let track = c.k("minecraft:red_terracotta");
    let grass = c.k("minecraft:green_concrete");
    let fill = c.k("minecraft:stone_bricks");
    let blue = c.k("minecraft:blue_concrete");
    let white = c.k("minecraft:white_concrete");
    let lantern = c.k("minecraft:lantern");
    let quartz = c.k("minecraft:smooth_quartz");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let asphalt = c.k("minecraft:gray_concrete");
    let stripe = c.k("minecraft:yellow_concrete");
    let air = c.air();
    for z in core.min_z..=core.max_z {
        for x in core.min_x..=core.max_x {
            let o = oval(x, z);
            let axis = x.abs() <= 2 || z.abs() <= 2;
            if o < 0.47 {
                c.set(x, 0, z, if o > 0.43 { track } else { grass });
            } else if o <= 0.91 {
                let top = 3 + ((o - 0.47) / 0.44 * 25.0).floor() as i32;
                c.set(x, 0, z, fill);
                c.col(x, z, 1, top - 1, fill);
                c.set(x, top, z, if (top & 1 == 0) ^ ((x + z).div_euclid(6) & 1 == 0) { blue } else { white });
                if x.rem_euclid(14) == 0 && z.rem_euclid(14) == 0 {
                    c.set(x, top + 1, z, lantern);
                }
                // Vomitories on the axes.
                if axis {
                    c.col(x, z, 1, 8.min(top), air);
                }
            } else if o <= 1.0 {
                c.set(x, 0, z, fill);
                for rise in 1..=22i32 {
                    let band = rise % 4 == 1 || rise % 4 == 2;
                    c.set(x, rise, z, if band && (x + z).rem_euclid(6) != 0 && rise > 2 { glass } else { quartz });
                }
                // Entrance tunnels on all four axes.
                if x.abs() <= 3 || z.abs() <= 3 {
                    c.col(x, z, 1, 8, air);
                }
            } else {
                // Car parks around the bowl.
                let row = z.rem_euclid(20);
                let stall = (2..=7).contains(&row) || (12..=17).contains(&row);
                c.set(x, 0, z, if stall && x.rem_euclid(6) == 0 { stripe } else { asphalt });
            }
        }
    }
}

fn field(c: &mut Canvas) {
    let green = c.k("minecraft:green_concrete");
    let blue = c.k("minecraft:blue_concrete");
    let white = c.k("minecraft:white_concrete");
    let yellow = c.k("minecraft:yellow_concrete");
    for z in -32..=32i32 {
        for x in -61..=61i32 {
            let (ax, az) = (x.abs(), z.abs());
            let line = (az == 30 && ax <= 59) || (ax == 59 && az <= 30) || (ax < 50 && az < 30 && (x.rem_euclid(10) == 0 || ax <= 1));
            let b = if line {
                white
            } else if ax >= 50 {
                blue
            } else {
                green
            };
            c.set(x, 0, z, b);
        }
    }
    for side in [-55, 55] {
        c.col(side, 0, 1, 6, yellow);
        c.fill(side, side, 6, 6, -8, 8, yellow);
        c.col(side, -8, 7, 13, yellow);
        c.col(side, 8, 7, 13, yellow);
    }
}

fn canopy(c: &mut Canvas) {
    let iron = c.k("minecraft:iron_block");
    let quartz = c.k("minecraft:smooth_quartz");
    let lantern = c.k("minecraft:lantern[hanging=true]");
    for z in -112..=112i32 {
        for x in -150..=150i32 {
            let o = oval(x, z);
            let Some(r) = canopy_rise(o) else { continue };
            let low = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|&(ox, oz)| canopy_rise(oval(x + ox, z + oz)).unwrap_or(r)).min().unwrap_or(r).min(r);
            let edge = o < 0.79;
            c.col(x, z, low, r, if edge { iron } else { quartz });
            if !edge && x.rem_euclid(7) == 0 && z.rem_euclid(7) == 0 {
                c.set(x, low - 1, z, lantern);
            }
            // Columns from the outer wall up to the canopy.
            if (0.91..=1.0).contains(&o) && x.rem_euclid(11) == 0 && z.rem_euclid(11) == 0 {
                c.col(x, z, 23, low - 1, iron);
            }
        }
    }
}

fn floodlight(c: &mut Canvas, x: i32, z: i32) {
    let bars = c.k("minecraft:iron_bars");
    let light = c.k("minecraft:sea_lantern");
    let iron = c.k("minecraft:iron_block");
    c.fill(x - 1, x + 1, 1, 42, z - 1, z + 1, bars);
    c.col(x, z, 1, 42, iron);
    c.fill(x - 4, x + 4, 40, 43, z, z, light);
    c.fill(x - 4, x + 4, 39, 39, z, z, iron);
}
