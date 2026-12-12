//! Vanilla's armour, food and air rows, re-emitted because `health_hud` replaces the whole
//! player-health layout (hearts included) and we draw the body silhouette instead of hearts.
//! Follows Horizon's `HealthHud::layout` (horizon-client-render/src/hud_layout.rs) minus hearts.

use mod_api::client::hud_layout::Blend;
use mod_api::{GuiDraw, HealthInputs};
use std::borrow::Cow;

pub fn sprite(name: &'static str, x: i32, y: i32, w: i32, h: i32) -> GuiDraw {
    GuiDraw::Sprite { sprite: Cow::Borrowed(name), x, y, w, h, region: None, color: 0xFFFF_FFFF, blend: Blend::Textured }
}

pub fn fill(x0: i32, y0: i32, x1: i32, y1: i32, color: u32) -> GuiDraw {
    GuiDraw::Fill { x0, y0, x1, y1, color }
}

fn wobble(tick: i32, salt: i32, bound: i32) -> i32 {
    // Vanilla uses a seeded LegacyRandom; a hash of the tick reads the same on screen.
    let h = (tick as u32).wrapping_mul(312_871).wrapping_add(salt as u32).wrapping_mul(2_654_435_761);
    ((h >> 16) % bound.max(1) as u32) as i32
}

/// Armour (left, where the hearts were), food (right) and air (right, above food).
pub fn vanilla_rows(i: &HealthInputs, w: i32, h: i32, out: &mut Vec<GuiDraw>) {
    let (x_left, x_right, y_base) = (w / 2 - 91, w / 2 + 91, h - 39);
    if i.armor > 0 {
        for n in 0..10 {
            let x = x_left + n * 8;
            let name = if n * 2 + 1 < i.armor {
                "hud/armor_full"
            } else if n * 2 + 1 == i.armor {
                "hud/armor_half"
            } else {
                "hud/armor_empty"
            };
            out.push(sprite(name, x, y_base, 9, 9));
        }
    }
    let mut y_air = y_base - 10;
    if i.vehicle_hearts == 0 {
        let (empty, half, full) = if i.hunger {
            ("hud/food_empty_hunger", "hud/food_half_hunger", "hud/food_full_hunger")
        } else {
            ("hud/food_empty", "hud/food_half", "hud/food_full")
        };
        for n in 0..10 {
            let mut y = y_base;
            if i.saturation <= 0.0 && i.tick % (i.food * 3 + 1) == 0 {
                y += wobble(i.tick, n, 3) - 1;
            }
            let x = x_right - n * 8 - 9;
            out.push(sprite(empty, x, y, 9, 9));
            if n * 2 + 1 < i.food {
                out.push(sprite(full, x, y, 9, 9));
            }
            if n * 2 + 1 == i.food {
                out.push(sprite(half, x, y, 9, 9));
            }
        }
    } else {
        y_air += 10;
    }
    let max_air = i.max_air.max(1);
    let air = i.air.clamp(0, max_air);
    if i.under_water || air < max_air {
        let rows = (f64::from(i.vehicle_hearts) / 10.0).ceil() as i32;
        let y = y_air - (rows - 1).max(0) * 10;
        let bubble = |offset: i32| (((air + offset) * 10) as f32 / max_air as f32).ceil() as i32;
        let full = bubble(-2);
        let popping = bubble(0);
        let delay = i32::from(air != 0 && i.under_water);
        let empty = 10 - bubble(delay);
        for b in 1..=10 {
            let x = x_right - (b - 1) * 8 - 9;
            if b <= full {
                out.push(sprite("hud/air", x, y, 9, 9));
            } else if full != popping && b == popping && i.under_water {
                out.push(sprite("hud/air_bursting", x, y, 9, 9));
            } else if b > 10 - empty {
                let dy = if empty == 10 && i.tick % 2 == 0 { wobble(i.tick, b, 2) } else { 0 };
                out.push(sprite("hud/air_empty", x, y + dy, 9, 9));
            }
        }
    }
}
