//! Client side: the local player's synced body, the body-silhouette HUD that replaces the
//! hearts, and the blood vial (`BodyStatusHud`, `InjuryFeedbackClient`).

use super::body::{Body, FAINT, REGIONS, Region, WOOZY};
use super::codec::BODY;
use super::hud_rows::{fill, vanilla_rows};
use super::net::{self, Appearance, CarrierView, Pickup};
use crate::math::*;
use mod_api::{AtlasRegion, ClientHost, GuiDraw, HealthHudEvent, Holder, ModelPart, Text};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Default)]
pub struct Client {
    /// The local player's body as the server last synced it.
    pub body: Option<Body>,
    /// The vial's smoothed level.
    shown_blood: Option<f32>,
    pub local_entity: Option<u32>,
    /// Every player's look in this dimension, by entity id, from the server.
    pub appearances: HashMap<u32, Appearance>,
    /// Severed limbs and heads lying near this player.
    pub carriers: Vec<CarrierView>,
    /// The carrier under the crosshair, and its label.
    pub aimed: Option<(u32, String)>,
    /// Which atlas sprite a player's skin turned out to be, keyed by the region it was checked at.
    pub skin_cache: HashMap<u32, (AtlasRegion, String)>,
    /// Stump pieces and vanilla player models, baked once.
    pub pieces: HashMap<String, ModelPart>,
    pub vanilla: HashMap<String, ModelPart>,
    /// Severed limbs drawn through their skin shells, for `/injury diagnostics`.
    pub shell_draws: u64,
}

pub fn on_appearance(players: Vec<Appearance>) {
    let mut c = client();
    let before = std::mem::take(&mut c.appearances);
    for a in players {
        let id = a.entity as u32;
        if let Some(old) = before.get(&id) {
            if old.missing != a.missing || old.open != a.open {
                super::blood::appearance_changed(id, old, &a);
            }
        }
        c.appearances.insert(id, a);
    }
}

pub fn on_carriers(carriers: Vec<CarrierView>) {
    client().carriers = carriers;
}

/// The carrier the crosshair is on, within 4.5 blocks, boxes grown by 0.15.
fn aimed_carrier(host: &dyn ClientHost) -> Option<(u32, String)> {
    let carriers = client().carriers.clone();
    if carriers.is_empty() {
        return None;
    }
    let me = host.local_player()?.entity();
    let eye = me.eye_position(host)?;
    let [yaw, pitch] = me.rotation(host)?;
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let mut best: Option<(f64, u32, String)> = None;
    for c in carriers {
        let id = c.entity as u32;
        let Some(bb) = host.entity(id).and_then(|e| e.bounding_box(host)) else { continue };
        let centre = scale(add(bb[0], bb[1]), 0.5);
        // The item entity's box is tiny; the limb lies across a 0.76 x 0.32 footprint.
        let lo = [centre[0] - 0.53, bb[0][1] - 0.15, centre[2] - 0.53];
        let hi = [centre[0] + 0.53, bb[0][1] + 0.47, centre[2] + 0.53];
        if let Some(t) = ray_box(eye, dir, lo, hi) {
            if t <= 4.5 && best.as_ref().is_none_or(|b| t < b.0) {
                best = Some((t, id, c.label));
            }
        }
    }
    best.map(|(_, id, label)| (id, label))
}

fn ray_box(o: V3, d: V3, lo: V3, hi: V3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, f64::MAX);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// `key.use` on a severed limb picks it up instead of using the held item.
pub fn use_key(host: &mut dyn ClientHost, pressed: bool) -> bool {
    if !pressed {
        return false;
    }
    let Some((id, _)) = aimed_carrier(&*host) else { return false };
    if let Some(sender) = net::PICKUP.get() {
        let _ = sender.send(host, &Pickup { entity: id as i32 });
    }
    true
}

pub fn client() -> MutexGuard<'static, Client> {
    static C: OnceLock<Mutex<Client>> = OnceLock::new();
    C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn tick(host: &mut dyn ClientHost) {
    let local = host.local_player();
    let body = match local {
        Some(p) => BODY.get_existing(host, Holder::Player(p.uuid())).ok().flatten(),
        None => None,
    };
    let aimed = aimed_carrier(&*host);
    let mut c = client();
    c.local_entity = local.map(|p| p.entity().id());
    if local.is_none() {
        c.appearances.clear();
        c.carriers.clear();
        c.skin_cache.clear();
    }
    c.body = body;
    c.aimed = aimed;
}

// Panel layout in panel pixels; front-facing, so screen-left is the player's right.
const PANEL_W: i32 = 68;
const PANEL_H: i32 = 106;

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

fn silhouette(body: &Body, food: i32, hunger_effect: bool, x0: i32, y0: i32, out: &mut Vec<GuiDraw>) {
    out.push(fill(x0, y0, x0 + PANEL_W, y0 + PANEL_H, 0xD915_1B23));
    out.push(fill(x0, y0, x0 + PANEL_W, y0 + 1, 0xFF70_8491));
    text(out, "BODY", x0 + 4, y0 + 2, 0xFFE3_EAF0);
    for r in REGIONS {
        let [x, y, w, h] = rect(r);
        let (x, y) = (x0 + x, y0 + y);
        let rs = body.r(r);
        out.push(fill(x - 1, y - 1, x + w + 1, y + h + 1, 0xFF10_151A));
        let missing = body.missing(r);
        out.push(fill(x, y, x + w, y + h, if missing { 0xFF36_3B42 } else { colour(rs.integrity) }));
        let wd = &rs.wound;
        let glyph = if missing {
            (body.open_stump_mask() & super::body::bit(r) != 0).then_some(("!", 0xFFE4_5660))
        } else if wd.bleed_seconds > 0.0 && !wd.bandaged {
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
    // Hunger, moved here from the hotbar (stamina has its row): a bar out of 20.
    text(out, "FOOD", x0 + 4, y0 + 94, 0xFFE3_EAF0);
    let (bx0, bx1, by0, by1) = (x0 + 30, x0 + PANEL_W - 4, y0 + 95, y0 + 101);
    out.push(fill(bx0 - 1, by0 - 1, bx1 + 1, by1 + 1, 0xFF10_151A));
    out.push(fill(bx0, by0, bx1, by1, 0xFF2A_2420));
    let f = food.clamp(0, 20);
    let colour = if hunger_effect {
        0xFF7C_8A3A
    } else if f <= 6 {
        0xFFC8_6A2E
    } else {
        0xFFD9_A24A
    };
    out.push(fill(bx0, by0, bx0 + (bx1 - bx0) * f / 20, by1, colour));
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
    silhouette(&body, event.inputs.food, event.inputs.hunger, 2, h - PANEL_H - 2, &mut out);
    let shown = c.shown_blood.get_or_insert(body.blood);
    *shown += (body.blood - *shown) * 0.1;
    let shown = *shown;
    if shown <= 0.995 || body.blood < 0.995 {
        vial(body.blood, shown, event.inputs.tick, w / 2 + 91 + 26, h - 3, &mut out);
    }
    if let Some((_, label)) = &c.aimed {
        let hint = format!("Right click: pick up {label}");
        text(&mut out, &hint, (w - width(&hint)) / 2, h / 2 + 10, 0xFFE8_D0C8);
    }
    Some(out)
}
