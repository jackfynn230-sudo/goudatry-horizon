//! The skyline signature towers (spec §4.7): four original GoudaTry towers, one
//! lot each, whose silhouettes nod to famous skyscrapers without copying any
//! branding:
//! - **Arc Spire** (`Signature::Stark`): an iron podium and a swept glass shaft
//!   with a cantilevered landing deck;
//! - **Deco Crown** (`Signature::Empire`): Art Deco setbacks and a spire;
//! - **Halo Needle** (`Signature::SpaceNeedle`): four converging legs carrying an
//!   observation saucer;
//! - **Violet Lair** (`Signature::Doofenshmirtz`): a purple tower with an
//!   oversized crown, a lime marquee and a "GT" monogram.
//!
//! The casino tower is the fifth signature site (`casino`, `casino_hotel`).
//! Frames are lot-centred (`Frame::corner`); local +Z faces the front street.

use super::canvas::{cached, dist, jround, local_plot, Canvas, Model};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Signature, SignatureSite};
use crate::terrain::fmath::Portable;

pub const BLOCKS: &[&str] = &[
    "minecraft:iron_block",
    "minecraft:smooth_stone",
    "minecraft:polished_andesite",
    "minecraft:purple_concrete",
    "minecraft:light_blue_stained_glass",
    "minecraft:smooth_quartz",
    "minecraft:gray_concrete",
    "minecraft:iron_bars",
    "minecraft:lightning_rod[facing=up]",
    "minecraft:sea_lantern",
    "minecraft:ladder[facing=north]",
    "minecraft:black_stained_glass",
    "minecraft:smooth_sandstone",
    "minecraft:polished_deepslate",
    "minecraft:white_concrete",
    "minecraft:polished_blackstone_wall",
    "minecraft:smooth_quartz_slab[type=bottom]",
    "minecraft:purple_terracotta",
    "minecraft:purple_stained_glass",
    "minecraft:lime_concrete",
    "minecraft:verdant_froglight[axis=y]",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0100;

/// The four non-casino signature towers.
pub struct SignatureTowers;

impl ColumnWriter for SignatureTowers {
    fn name(&self) -> &'static str {
        "landmarks::skyline"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        plan.signature_at(x, z).is_some_and(|s| s.kind != Signature::Casino)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(site) = plan.signature_at(ctx.x, ctx.z) else { return };
        let model = cached(plan, TAG + site.kind as u32, (site.lot.x, site.lot.z), || build(site));
        model.write_column(plan, &site.frame, site.base_y, ctx, sink);
    }
}

/// Requested heights (spec §4.7); the plan's `height` (clamped to the world) wins when set.
fn height(site: &SignatureSite) -> i32 {
    if site.height > 0 {
        return site.height;
    }
    match site.kind {
        Signature::Stark => 220,
        Signature::Empire => 232,
        Signature::SpaceNeedle => 215,
        Signature::Doofenshmirtz => 224,
        Signature::Casino => 150,
    }
}

/// Hook (spec §7 "landmark set pieces"): the Arc Spire's landing deck, the Halo
/// Needle's observation deck and the Violet Lair's balcony, as world positions.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn set_piece(site: &SignatureSite) -> Option<[i32; 3]> {
    let h = height(site);
    let (lx, rise, lz) = match site.kind {
        Signature::Stark => (5, (h - 25).max(34) + 1, 0),
        Signature::SpaceNeedle => (0, (h - 34).max(58) + 2, 9),
        Signature::Doofenshmirtz => (0, h - 44 + 1, 16),
        _ => return None,
    };
    let (x, z) = site.frame.to_world(lx, lz);
    Some([x, site.base_y + rise, z])
}

fn build(site: &SignatureSite) -> Model {
    let mut c = Canvas::new(local_plot(&site.frame, &site.plot));
    plaza(&mut c, site.kind);
    let h = height(site);
    match site.kind {
        Signature::Stark => arc_spire(&mut c, h),
        Signature::Empire => deco_crown(&mut c, h),
        Signature::SpaceNeedle => halo_needle(&mut c, h),
        Signature::Doofenshmirtz => violet_lair(&mut c, h),
        Signature::Casino => {}
    }
    c.finish()
}

fn plaza(c: &mut Canvas, kind: Signature) {
    let area = c.area;
    let stone = c.k("minecraft:smooth_stone");
    let accent = match kind {
        Signature::Stark => c.k("minecraft:iron_block"),
        Signature::Empire => c.k("minecraft:polished_andesite"),
        Signature::Doofenshmirtz => c.k("minecraft:purple_concrete"),
        _ => stone,
    };
    for z in area.min_z..=area.max_z {
        for x in area.min_x..=area.max_x {
            let (ax, az) = (x.abs(), z.abs());
            let on = match kind {
                Signature::Stark => (ax + az) % 11 == 0,
                Signature::Empire => (x + z).rem_euclid(8) == 0 || (x - z).rem_euclid(8) == 0,
                Signature::Doofenshmirtz => (ax + az) % 9 == 0,
                _ => false,
            };
            c.set(x, 0, z, if on { accent } else { stone });
        }
    }
}

/// One storey slab with a ceiling-light grid, over a rectangle.
fn slab(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, rise: i32, floor: &str) {
    let f = c.k(floor);
    let light = c.k("minecraft:sea_lantern");
    for z in z0..=z1 {
        for x in x0..=x1 {
            c.set(x, rise, z, if x.rem_euclid(5) == 2 && z.rem_euclid(5) == 2 { light } else { f });
        }
    }
}

/// A ladder from rise 1 to `top` at (x, z), with its spine block south of it.
fn ladder(c: &mut Canvas, x: i32, z: i32, top: i32, spine: &str) {
    let s = c.k(spine);
    let l = c.k("minecraft:ladder[facing=north]");
    c.col(x, z + 1, 1, top, s);
    c.col(x, z, 1, top, l);
}

/// A front door: `w` wide, `h` high, cut through the +Z wall at `z`.
fn door(c: &mut Canvas, z: i32, w: i32, h: i32) {
    let air = c.air();
    c.fill(-w / 2, w / 2, 1, h, z, z, air);
}

fn arc_spire(c: &mut Canvas, h: i32) {
    let iron = c.k("minecraft:iron_block");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let gray = c.k("minecraft:gray_concrete");
    let bars = c.k("minecraft:iron_bars");
    let quartz = c.k("minecraft:smooth_quartz");
    let rod = c.k("minecraft:lightning_rod[facing=up]");
    // Podium.
    let (px, pz): (i32, i32) = (24, 22);
    for z in -pz..=pz {
        for x in -px..=px {
            let edge = x.abs() == px || z.abs() == pz;
            if edge {
                for r in 1..24i32 {
                    c.set(x, r, z, if (x + z).rem_euclid(4) == 0 || r % 6 == 0 { iron } else { glass });
                }
            }
        }
    }
    for r in (6..=24).step_by(6) {
        slab(c, -px + 1, px - 1, -pz + 1, pz - 1, r, "minecraft:smooth_quartz");
    }
    c.fill(-px, px, 24, 24, -pz, pz, iron);
    // Cantilevered landing deck (drawn before the shaft, which cuts through it).
    let deck = (h - 25).max(34);
    for z in -22..=22i32 {
        for x in -17..=27i32 {
            let d = dist((x - 5) as f64, z as f64);
            if d <= 21.0 {
                c.set(x, deck, z, quartz);
                if d > 20.0 {
                    c.set(x, deck + 1, z, bars);
                }
            }
        }
    }
    // Swept shaft.
    let span = (h - 24).max(1);
    for r in 24..=h {
        let p = (r - 24) as f64 / span as f64;
        let hx = (15 - (8.0 * p).floor() as i32).max(5);
        let hz = (12 - (5.0 * p).floor() as i32).max(5);
        let sx = jround(5.0 * (std::f64::consts::PI * p).psin());
        for z in -hz..=hz {
            for x in sx - hx..=sx + hx {
                let edge = x == sx - hx || x == sx + hx || z == -hz || z == hz;
                if r == h {
                    c.set(x, r, z, iron);
                } else if edge {
                    let rib = (x - sx).rem_euclid(4) == 0 && z != -hz || (z.rem_euclid(4) == 0 && z != -hz);
                    let b = if z == -hz {
                        if r % 6 == 0 { iron } else { glass }
                    } else if rib || r % 6 == 0 {
                        if rib { iron } else { gray }
                    } else if (2..=4).contains(&(r % 6)) {
                        glass
                    } else {
                        gray
                    };
                    c.set(x, r, z, b);
                } else if r % 6 == 0 && r > 24 {
                    c.set(x, r, z, quartz);
                }
            }
        }
    }
    ladder(c, 2, 0, h - 1, "minecraft:smooth_quartz");
    c.col(2, 0, h + 1, h + 6, bars);
    c.set(2, h + 7, 0, rod);
    door(c, pz, 3, 4);
}

fn deco_crown(c: &mut Canvas, h: i32) {
    let glass = c.k("minecraft:black_stained_glass");
    let rib = c.k("minecraft:smooth_sandstone");
    let frame = c.k("minecraft:polished_deepslate");
    let bars = c.k("minecraft:iron_bars");
    let rod = c.k("minecraft:lightning_rod[facing=up]");
    let tier = |r: i32| -> (i32, i32) {
        if r <= 30 {
            (22, 20)
        } else if (r as f64) <= 0.58 * h as f64 {
            (16, 15)
        } else if (r as f64) <= 0.78 * h as f64 {
            (12, 11)
        } else if r <= h - 20 {
            (8, 7)
        } else {
            (4, 4)
        }
    };
    for r in 1..=h {
        let (hx, hz) = tier(r);
        let (nx, nz) = if r < h { tier(r + 1) } else { (0, 0) };
        for z in -hz..=hz {
            for x in -hx..=hx {
                let edge = x.abs() == hx || z.abs() == hz;
                // A setback roof where the next tier is narrower.
                let roof = x.abs() > nx || z.abs() > nz;
                if roof && !edge {
                    c.set(x, r, z, frame);
                } else if edge {
                    let along = if x.abs() == hx { z } else { x };
                    let corner = x.abs() == hx && z.abs() == hz;
                    let b = if corner || r % 5 == 0 {
                        frame
                    } else if along.rem_euclid(4) == 0 {
                        rib
                    } else {
                        glass
                    };
                    c.set(x, r, z, b);
                } else if r % 5 == 0 {
                    c.set(x, r, z, frame);
                }
            }
        }
    }
    // Spire: sandstone r 3 then r 2, then a mast.
    for k in 1..=14i32 {
        let rad = if k <= 8 { 3 } else { 2 };
        for z in -rad..=rad {
            for x in -rad..=rad {
                if x * x + z * z <= rad * rad + 1 {
                    c.set(x, h + k, z, rib);
                }
            }
        }
    }
    c.col(0, 0, h + 15, h + 23, bars);
    c.set(0, h + 24, 0, rod);
    ladder(c, 0, -2, h - 1, "minecraft:polished_deepslate");
    door(c, 20, 5, 6);
}

fn halo_needle(c: &mut Canvas, h: i32) {
    let quartz = c.k("minecraft:smooth_quartz");
    let white = c.k("minecraft:white_concrete");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let light = c.k("minecraft:sea_lantern");
    let bars = c.k("minecraft:iron_bars");
    let rod = c.k("minecraft:lightning_rod[facing=up]");
    let post = c.k("minecraft:polished_blackstone_wall");
    let table = c.k("minecraft:smooth_quartz_slab[type=bottom]");
    let deck = (h - 34).max(58);
    // Converging legs, then the core above half height.
    for r in 1..deck {
        let p = r as f64 / deck as f64;
        let off = jround(11.0 * (1.0 - p)).max(2);
        for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            c.fill(sx * off - 1, sx * off + 1, r, r, sz * off - 1, sz * off + 1, quartz);
        }
        if r >= deck / 2 {
            c.fill(-1, 1, r, r, -1, 1, quartz);
        }
    }
    // Waist ring tying the legs at a third of the way up.
    let waist = deck / 3;
    let woff = jround(11.0 * (1.0 - waist as f64 / deck as f64)).max(2) + 1;
    c.walls(-woff, woff, waist, waist, -woff, woff, white);
    // The saucer.
    for z in -16..=16i32 {
        for x in -16..=16i32 {
            let d = dist(x as f64, z as f64);
            if d <= 16.0 {
                c.col(x, z, deck, deck + 1, if d > 14.5 { white } else { quartz });
                if (14.5..=15.5).contains(&d) && (x + z).rem_euclid(3) == 0 {
                    c.set(x, deck - 1, z, light);
                }
            }
            if (12.5..=13.5).contains(&d) {
                c.set(x, deck + 2, z, quartz);
                c.col(x, z, deck + 3, deck + 8, glass);
            }
            if d <= 13.5 {
                c.set(x, deck + 9, z, quartz);
            }
            if d <= 11.0 {
                c.set(x, deck + 10, z, white);
            }
            // Café tables around the deck.
            if (8.5..=9.5).contains(&d) && (x + 2 * z).rem_euclid(5) == 0 {
                c.set(x, deck + 2, z, post);
                c.set(x, deck + 3, z, table);
            }
            if d <= 4.0 && (x + z).rem_euclid(2) == 0 {
                c.set(x, deck + 8, z, light);
            }
        }
    }
    // Core and mast above the saucer.
    c.fill(-1, 1, deck + 11, h, -1, 1, quartz);
    c.col(0, 0, h + 1, h + 15, bars);
    c.set(0, h + 16, 0, rod);
    // Ladder inside the core from the ground to the saucer.
    let air = c.air();
    c.col(0, 0, 1, deck + 1, air);
    ladder(c, 0, 0, deck + 1, "minecraft:smooth_quartz");
}

/// 5x5 glyphs for the monogram, top row first, `#` = lit.
const GLYPH_G: [&str; 5] = ["#####", "#....", "#.###", "#...#", "#####"];
const GLYPH_T: [&str; 5] = ["#####", "..#..", "..#..", "..#..", "..#.."];

fn violet_lair(c: &mut Canvas, h: i32) {
    let terra = c.k("minecraft:purple_terracotta");
    let rib = c.k("minecraft:purple_concrete");
    let glass = c.k("minecraft:purple_stained_glass");
    let lime = c.k("minecraft:lime_concrete");
    let glow = c.k("minecraft:verdant_froglight[axis=y]");
    let rod = c.k("minecraft:lightning_rod[facing=up]");
    let crown_from = h - 35;
    let balcony = h - 44;
    for r in 1..=h {
        let (hx, hz, cx) = if r >= crown_from {
            let k = r - crown_from;
            let taper = (k - 21).max(0);
            ((19 - taper).max(3), (15 - taper).max(3), -2)
        } else if r <= 18 {
            (20, 18, 0)
        } else {
            (12, 11, 0)
        };
        for z in -hz..=hz {
            for x in cx - hx..=cx + hx {
                let edge = x == cx - hx || x == cx + hx || z == -hz || z == hz;
                if r == h {
                    c.set(x, r, z, rib);
                } else if edge {
                    let along = if x == cx - hx || x == cx + hx { z } else { x };
                    let b = if along.rem_euclid(5) == 0 || r % 6 == 0 {
                        rib
                    } else if (2..=4).contains(&(r % 6)) {
                        glass
                    } else {
                        terra
                    };
                    c.set(x, r, z, b);
                } else if r % 6 == 0 || r == crown_from {
                    c.set(x, r, z, terra);
                }
            }
        }
    }
    // The open balcony with its tall purple posts.
    for z in -16..=16i32 {
        for x in -16..=16i32 {
            if x.abs() > 12 || z.abs() > 11 {
                c.set(x, balcony, z, rib);
                if (x.abs() == 16 || z.abs() == 16) && (x + z).rem_euclid(4) == 0 {
                    c.col(x, z, balcony + 1, balcony + 9, rib);
                }
            }
        }
    }
    // Lime marquee on the crown's north face.
    for x in -21 + 1..=17 - 1 {
        for r in crown_from + 8..=crown_from + 11 {
            c.set(x, r, -16, if (x + r).rem_euclid(2) == 0 { lime } else { glow });
        }
    }
    // "GT" monogram on the crown's front face.
    for (gi, glyph) in [GLYPH_G, GLYPH_T].iter().enumerate() {
        let gx0 = -2 - 7 + gi as i32 * 8;
        for (row, line) in glyph.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == '#' {
                    c.set(gx0 + col as i32, crown_from + 16 - row as i32, 16, lime);
                }
            }
        }
    }
    // Lightning rods on the crown's corners.
    let top_half = (19 - (h - crown_from - 21).max(0)).max(3);
    for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        c.set(-2 + sx * (top_half - 1), h + 1, sz * (top_half.min(15) - 1), rod);
    }
    ladder(c, 0, 0, h - 1, "minecraft:purple_concrete");
    door(c, 18, 5, 5);
}
