//! Client side: the local player's synced body, the body-silhouette HUD that replaces the
//! hearts, and the blood vial (`BodyStatusHud`, `InjuryFeedbackClient`).

use super::body::{Body, FAINT, REGIONS, Region, WOOZY};
use super::codec::BODY;
use super::hud_rows::{fill, vanilla_rows};
use mod_api::{ClientHost, GuiDraw, HealthHudEvent, Holder, Text};
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Default)]
pub struct Client {
    /// The local player's body as the server last synced it.
    pub body: Option<Body>,
    /// The vial's smoothed level.
    shown_blood: Option<f32>,
}

pub fn client() -> MutexGuard<'static, Client> {
    static C: OnceLock<Mutex<Client>> = OnceLock::new();
    C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn tick(host: &mut dyn ClientHost) {
    let body = match host.local_player() {
        Some(p) => BODY.get_existing(host, Holder::Player(p.uuid())).ok().flatten(),
        None => None,
    };
    client().body = body;
}

// Panel layout in panel pixels; front-facing, so screen-left is the player's right.
const PANEL_W: i32 = 68;
const PANEL_H: i32 = 94;

fn rect(r: Region) -> [i32; 4] {
    match r {
        Region::Head => [27, 12, 14, 10],
        Region::Torso => [24, 24, 20, 24],
        Region::LeftUpperArm => [43, 25, 7, 13],
        Region::LeftForearm => [46, 39, 7, 13],
        Region::RightUpperArm => [18, 25, 7, 13],
        Region::RightForearm => [15, 39, 7, 13],
        Region::LeftThigh => [35, 49, 8, 15],
        Region::LeftShin => [35, 65, 8, 16],
        Region::RightThigh => [25, 49, 8, 15],
        Region::RightShin => [25, 65, 8, 16],
    }
}

fn colour(integrity: f32) -> u32 {
    if integrity > 0.75 {
        0xFF55_C99B
    } else if integrity > 0.50 {
        0xFFE5_D36B
    } else if integrity > 0.25 {
        0xFFF4_9A54
    } else {
        0xFFE4_5660
    }
}

fn text(out: &mut Vec<GuiDraw>, s: &str, x: i32, y: i32, color: u32) {
    out.push(GuiDraw::Text { text: Text::literal(s), x, y, color, shadow: true });
}

/// Rough Minecraft font width (most glyphs are 5 px + 1 spacing).
fn width(s: &str) -> i32 {
    s.chars().map(|c| if c == ' ' || c == '!' || c == '.' { 4 } else { 6 }).sum::<i32>() - 1
}

fn silhouette(body: &Body, x0: i32, y0: i32, out: &mut Vec<GuiDraw>) {
    out.push(fill(x0, y0, x0 + PANEL_W, y0 + PANEL_H, 0xD915_1B23));
    out.push(fill(x0, y0, x0 + PANEL_W, y0 + 1, 0xFF70_8491));
    text(out, "BODY", x0 + 4, y0 + 2, 0xFFE3_EAF0);
    for r in REGIONS {
        let [x, y, w, h] = rect(r);
        let (x, y) = (x0 + x, y0 + y);
        let rs = body.r(r);
        out.push(fill(x - 1, y - 1, x + w + 1, y + h + 1, 0xFF10_151A));
        out.push(fill(x, y, x + w, y + h, colour(rs.integrity)));
        let wd = &rs.wound;
        let glyph = if wd.bleed_seconds > 0.0 && !wd.bandaged {
            Some(("!", 0xFF9D_0819))
        } else if wd.fractured || body.is_broken(r) {
            Some(("x", if wd.splinted { 0xFFBC_D3EE } else { 0xFFFF_FFFF }))
        } else {
            None
        };
        if let Some((g, c)) = glyph {
            let gx = x + (w - width(g)) / 2;
            let gy = y + (h - 8) / 2 + 1;
            text(out, g, gx, gy, c);
        }
    }
    let vital = format!("VITAL {:.0}%", body.vital() * 100.0);
    text(out, &vital, x0 + (PANEL_W - width(&vital)) / 2, y0 + 83, 0xFFE3_EAF0);
}

fn vial(blood: f32, shown: f32, tick: i32, x: i32, bottom: i32, out: &mut Vec<GuiDraw>) {
    let (w, h) = (6, 18);
    let top = bottom - h;
    // Glass frame and a dark cap.
    out.push(fill(x - 1, top - 1, x + w + 1, bottom + 1, 0x99A8_C0CC));
    out.push(fill(x, top, x + w, bottom, 0xCC10_1418));
    out.push(fill(x - 1, top - 3, x + w + 1, top - 1, 0xFF2B_2B30));
    let level = (shown * h as f32).round() as i32;
    let mut dark = 0xFF6E_0A0A;
    if blood < FAINT {
        // Below fainting the blood pulses darker.
        let p = 0.5 + 0.5 * (tick as f32 * 0.3).sin();
        dark = lerp_argb(dark, 0xFF2A_0404, p);
    }
    if level > 0 {
        out.push(fill(x, bottom - level, x + w, bottom, dark));
        out.push(fill(x + 1, bottom - level, x + 2, bottom, 0xFFB0_1818));
    }
    for mark in [WOOZY, FAINT] {
        let y = bottom - (mark * h as f32).round() as i32;
        out.push(fill(x - 2, y, x, y + 1, 0xFFE3_EAF0));
    }
}

fn lerp_argb(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Replace the hearts with the body panel; re-draw armour, food and air ourselves.
pub fn health_hud(event: &HealthHudEvent<'_>) -> Option<Vec<GuiDraw>> {
    let mut c = client();
    let body = c.body.clone()?;
    let (w, h) = (event.wi, event.hi);
    let mut out = Vec::with_capacity(96);
    vanilla_rows(event.inputs, w, h, &mut out);
    silhouette(&body, 2, h - PANEL_H - 2, &mut out);
    let shown = c.shown_blood.get_or_insert(body.blood);
    *shown += (body.blood - *shown) * 0.1;
    let shown = *shown;
    if shown <= 0.995 || body.blood < 0.995 {
        vial(body.blood, shown, event.inputs.tick, w / 2 + 91 + 26, h - 3, &mut out);
    }
    Some(out)
}
