//! Drawing the fights: a zombie-family mob mid-move is redrawn from its baked model with its
//! arms bent at the elbows and legs at the knees, its held weapon at the bent hand; a glowing 3D
//! ribbon follows each strike's arc; hits flash as small 3D bursts; the lock-on target wears a
//! turning diamond. Everything here is world geometry (no particles, no sprites), so it draws
//! the same under shader packs. Arcs come from `anim`, the same maths the server hits with.

use super::anim::{self, Frame, Reach};
use super::client::{self, Seen, wrap};
use super::moves::{self, Family, MoveId, Pose};
use super::net;
use crate::injury::bodymesh;
use crate::math::*;
use mod_api::{
    ClientHost, EquipmentRenderPart, EquipmentRenderSlot, HumanoidPart, Identifier, ItemDisplayContext, ItemStack, ModelPart, ModelPolygon,
    PartPose, RenderLivingPostEvent, RenderLivingPreEvent, RenderWornEquipmentEvent, SubmitCustomGeometryEvent, WorldDepth,
    WorldQuad,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Mobs farther than this from the camera keep vanilla's animation (blocks).
const NEAR: f64 = 24.0;
const WHITE: u32 = 0xFF_FFFF;
const UNBLOCKABLE: u32 = 0xFF_3A2E;

type Piece = (Vec<ModelPolygon>, PartPose);

/// A family model, split at its elbows and knees once.
#[derive(Clone)]
struct Baked {
    /// The head with its children (hat, nose), as baked.
    head: ModelPart,
    body: Piece,
    arms: [Piece; 2],
    legs: [Piece; 2],
}

fn models() -> MutexGuard<'static, HashMap<&'static str, Option<Baked>>> {
    static M: OnceLock<Mutex<HashMap<&'static str, Option<Baked>>>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Forget the baked models (resource reload).
pub fn reload() {
    models().clear();
}

fn baked(host: &dyn ClientHost, layer: &'static str) -> Option<Baked> {
    let mut m = models();
    m.entry(layer)
        .or_insert_with(|| {
            let root = host.bake_layer(layer)?;
            let piece = |name: &str, joint: Option<f32>| -> Option<Piece> {
                let p = root.get_child(name)?;
                let polys = match joint {
                    Some(j) => {
                        let lines = bodymesh::bend_lines(j);
                        bodymesh::cut(&p.polygons, &bodymesh::Cut { split_y: &lines, ..Default::default() })
                    }
                    None => p.polygons.clone(),
                };
                Some((polys, p.initial_pose()))
            };
            Some(Baked {
                head: root.get_child("head")?.clone(),
                body: piece("body", None)?,
                arms: [piece("right_arm", Some(anim::ELBOW as f32))?, piece("left_arm", Some(anim::ELBOW as f32))?],
                legs: [piece("right_leg", Some(6.0))?, piece("left_leg", Some(6.0))?],
            })
        })
        .clone()
}

/// Whether this mob is drawn by us this frame: a grown family member mid-move, near the camera.
fn drawn(host: &dyn ClientHost, id: u32, kind: &str, baby: bool) -> Option<(Family, Seen)> {
    let family = Family::of(kind)?;
    if baby {
        return None;
    }
    let seen = client::client().moves.get(&id).cloned()?;
    let cam = host.camera()?.position;
    let at = host.entity(id)?.position(host)?;
    (len(sub(at, cam)) < NEAR).then_some((family, seen))
}

fn move_t(host: &dyn ClientHost, seen: &Seen, partial: f32) -> Option<(MoveId, f32)> {
    let id = MoveId::from_u8(seen.mv.id)?;
    let now = client::game_time(host)?;
    Some((id, ((now - seen.mv.started) as f32 + partial) / seen.mv.stretch.max(0.1)))
}

pub fn living_pre(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) {
    let m = e.entity;
    if drawn(host, m.id, m.kind, m.baby).is_none() {
        return;
    }
    // The head too: redrawn on the leaning, turned body so it stays on the neck.
    for p in [
        HumanoidPart::Head,
        HumanoidPart::Hat,
        HumanoidPart::Body,
        HumanoidPart::RightArm,
        HumanoidPart::LeftArm,
        HumanoidPart::RightLeg,
        HumanoidPart::LeftLeg,
    ] {
        e.hidden.hide(p);
    }
}

pub fn worn_equipment(host: &dyn ClientHost, e: &mut RenderWornEquipmentEvent<'_>) {
    let m = e.entity;
    if drawn(host, m.id, m.kind, m.baby).is_none() {
        return;
    }
    // Held items are drawn at the bent hand; armour would not follow the bent limbs.
    for slot in [
        EquipmentRenderSlot::MainHand,
        EquipmentRenderSlot::OffHand,
        EquipmentRenderSlot::Chest,
        EquipmentRenderSlot::Legs,
        EquipmentRenderSlot::Feet,
    ] {
        e.equipment.hide(slot, EquipmentRenderPart::Base);
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A part's pose mixed from vanilla's (as it posed it this frame) into ours by `w`.
fn part_pose(base: PartPose, vanilla: Option<PartPose>, ours: [f32; 3], pivot: Option<[f32; 3]>, w: f32) -> PartPose {
    let v = vanilla.unwrap_or(base);
    let p = pivot.unwrap_or([base.x, base.y, base.z]);
    PartPose::offset_and_rotation(
        lerp(v.x, p[0], w),
        lerp(v.y, p[1], w),
        lerp(v.z, p[2], w),
        lerp(v.x_rot, ours[0], w),
        lerp(v.y_rot, ours[1], w),
        lerp(v.z_rot, ours[2], w),
    )
}

fn arm_pose(pose: &Pose, right: bool, base: PartPose, vanilla: Option<PartPose>, w: f32) -> PartPose {
    let sh = anim::shoulder(pose, right, 0.0);
    let rot = anim::arm_rotation(pose, right, 0.0);
    part_pose(base, vanilla, [rot[0] as f32, rot[1] as f32, rot[2] as f32], Some([sh[0] as f32, base.y, sh[2] as f32]), w)
}

pub fn living_post(host: &dyn ClientHost, e: &mut RenderLivingPostEvent<'_>) {
    let m = e.entity;
    let Some((family, seen)) = drawn(host, m.id, m.kind, m.baby) else { return };
    let Some((mv_id, t)) = move_t(host, &seen, m.partial) else { return };
    let Some(model) = baked(host, family.layer(false)) else { return };
    let mv = moves::get(mv_id);
    let pose: Pose = mv.pose_at(t);
    let w = anim::blend_weight(t, mv.length());
    let parts = e.parts;
    let vanilla = |p: HumanoidPart| parts.and_then(|ps| ps.parts.iter().flatten().find(|x| x.part == p).map(|x| x.pose));

    // A grab's wind-up flushes red; a hurt mob flushes as vanilla's overlay would.
    let mut tint = WHITE;
    if mv.unblockable && t < mv.strike_at() {
        let pulse = ((t * 0.9).sin() * 0.5 + 0.5) * (t / mv.strike_at()).min(1.0);
        let gb = (255.0 - 120.0 * pulse) as u32;
        tint = 0xFF_0000 | (gb << 8) | gb;
    }
    if m.hurt_time > 0 {
        tint = 0xFF_8080;
    }

    let draw = &mut *e.draw;
    draw.push();
    // Turn from where the body faces to where the move faces.
    let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * m.partial;
    let turn = wrap(facing - m.body_yaw).clamp(-60.0, 60.0);
    draw.rotate_about([0.0, 1.0, 0.0], -turn, [0.0; 3]);
    draw.scale([1.0, -1.0, -1.0]);
    // As big as vanilla draws it (a husk is bigger), or the redrawn body and vanilla's head part.
    let size = family.render_scale() as f32;
    draw.scale([size; 3]);
    draw.translate([0.0, -1.501, 0.0]);

    let mut children: Vec<(String, ModelPart)> = Vec::new();
    // The head on the neck: it leans with the body and, mid-move, looks where the move goes
    // (the body is already turned there); its own look pitch is kept.
    let mut head = model.head.clone();
    let hv = vanilla(HumanoidPart::Head).unwrap_or(head.initial_pose());
    let hb = head.initial_pose();
    head.load_pose(PartPose::offset_and_rotation(
        hb.x,
        hb.y,
        hb.z,
        hv.x_rot + pose.lean * w,
        lerp(hv.y_rot, pose.twist * 0.6, w),
        lerp(hv.z_rot, 0.0, w),
    ));
    head.set_initial_pose(head.store_pose());
    children.push(("head".into(), head));
    let (bp, bpose) = &model.body;
    let body = part_pose(*bpose, vanilla(HumanoidPart::Body), [pose.lean, pose.twist, 0.0], None, w);
    children.push(("body".into(), ModelPart::new(bp.clone(), Vec::new(), body)));
    for (i, right) in [true, false].into_iter().enumerate() {
        let (polys, base) = &model.arms[i];
        let arm = if right { pose.right } else { pose.left };
        let mut polys = polys.clone();
        bodymesh::bend(&mut polys, anim::ELBOW as f32, arm.elbow * w);
        let vp = vanilla(if right { HumanoidPart::RightArm } else { HumanoidPart::LeftArm });
        let pp = arm_pose(&pose, right, *base, vp, w);
        children.push((if right { "right_arm" } else { "left_arm" }.into(), ModelPart::new(polys, Vec::new(), pp)));
    }
    for (i, right) in [true, false].into_iter().enumerate() {
        let (polys, base) = &model.legs[i];
        let leg = if right { pose.right_leg } else { pose.left_leg };
        let mut polys = polys.clone();
        bodymesh::bend(&mut polys, 6.0, leg.knee * w);
        let vp = vanilla(if right { HumanoidPart::RightLeg } else { HumanoidPart::LeftLeg });
        let pp = part_pose(*base, vp, [leg.hip, 0.0, 0.0], None, w);
        children.push((if right { "right_leg" } else { "left_leg" }.into(), ModelPart::new(polys, Vec::new(), pp)));
    }
    let root = ModelPart::new(Vec::new(), children, PartPose::ZERO);
    draw.model_part(&root, family.texture(), tint);

    // The held item, at the bent right hand (as `ItemInHandLayer` holds it, plus the elbow).
    // From the move's packet: a client reads no other mob's hands.
    let stack = (!seen.mv.held.is_empty())
        .then(|| Identifier::parse(&seen.mv.held).ok())
        .flatten()
        .and_then(|id| host.item_key(&id))
        .map(ItemStack::of);
    if let Some(stack) = stack {
        let pp = arm_pose(&pose, true, model.arms[0].1, vanilla(HumanoidPart::RightArm), w);
        draw.push();
        draw.translate([pp.x / 16.0, pp.y / 16.0, pp.z / 16.0]);
        draw.rotate_about([0.0, 0.0, 1.0], pp.z_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], pp.y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], pp.x_rot.to_degrees(), [0.0; 3]);
        let elbow = (anim::ELBOW / 16.0) as f32;
        draw.rotate_about([1.0, 0.0, 0.0], (pose.right.elbow * w).to_degrees(), [0.0, elbow, 0.0]);
        let grip = [anim::GRIP[0] as f32 / 16.0, anim::GRIP[1] as f32 / 16.0, anim::GRIP[2] as f32 / 16.0];
        if mv.item_pitch != 0.0 {
            draw.rotate_about([1.0, 0.0, 0.0], (mv.item_pitch * w).to_degrees(), grip);
        }
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.translate([1.0 / 16.0, 0.125, -0.625]);
        draw.item(&stack, ItemDisplayContext::ThirdPersonRightHand, None, m.id as i32);
        draw.pop();
    }
    draw.pop();
}

// ---- world geometry -----------------------------------------------------------------------------

struct Mesh {
    quads: Vec<WorldQuad>,
}

impl Mesh {
    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: u32) {
        if self.quads.len() < 3000 {
            self.quads.push(WorldQuad::new([a, b, c, d], color, WorldDepth::Tested));
        }
    }
    fn tri(&mut self, a: V3, b: V3, c: V3, color: u32) {
        self.quad(a, b, c, c, color);
    }
    /// A diamond (octahedron) of radius `r`, `tall` times as high, turned `spin` radians.
    fn diamond(&mut self, at: V3, r: f64, tall: f64, spin: f64, color: u32) {
        let (s, c) = spin.sin_cos();
        let ring = [[c, 0.0, s], [-s, 0.0, c], [-c, 0.0, -s], [s, 0.0, -c]].map(|v| add(at, scale(v, r)));
        let top = add(at, [0.0, r * tall, 0.0]);
        let bottom = add(at, [0.0, -r * tall, 0.0]);
        for k in 0..4 {
            let (a, b) = (ring[k], ring[(k + 1) % 4]);
            self.tri(top, a, b, color);
            self.tri(bottom, b, a, color);
        }
    }
    /// A burst of thin crossed blades out from `at`.
    fn burst(&mut self, at: V3, r: f64, spikes: usize, seed: u64, color: u32) {
        let mut rng = Rng::new(seed);
        for _ in 0..spikes {
            let d = norm([rng.range(-1.0, 1.0), rng.range(-0.6, 1.0), rng.range(-1.0, 1.0)]);
            let side = norm(cross(d, if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
            let up = cross(d, side);
            let tip = add(at, scale(d, r * rng.range(0.6, 1.0)));
            let wdt = r * 0.08;
            for s in [side, up] {
                self.tri(add(at, scale(s, wdt)), tip, add(at, scale(s, -wdt)), color);
            }
        }
    }
    /// A flat ring around `at`, in the horizontal plane.
    fn ring(&mut self, at: V3, r: f64, width: f64, color: u32) {
        let n = 16;
        for k in 0..n {
            let a0 = k as f64 / n as f64 * std::f64::consts::TAU;
            let a1 = (k + 1) as f64 / n as f64 * std::f64::consts::TAU;
            let p = |a: f64, rr: f64| add(at, [a.cos() * rr, 0.0, a.sin() * rr]);
            self.quad(p(a0, r - width), p(a0, r), p(a1, r), p(a1, r - width), color);
        }
    }
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn argb(alpha: f64, rgb: u32) -> u32 {
    (((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24) | (rgb & 0xFF_FFFF)
}

pub fn submit(host: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
    let partial = e.view.partial_tick;
    let cam = e.view.camera;
    let (moves, pos, flashes, lock, tick) = {
        let c = client::client();
        (c.moves.clone(), c.pos.clone(), c.flashes.clone(), c.lock, c.tick)
    };
    if moves.is_empty() && flashes.is_empty() && lock.is_none() {
        return;
    }
    let Some(now) = client::game_time(host) else { return };
    let mut mesh = Mesh { quads: Vec::new() };
    let at = |id: u32| pos.get(&id).map(|(a, b)| add(*a, scale(sub(*b, *a), f64::from(partial))));

    for (&id, seen) in &moves {
        let Some(mv_id) = MoveId::from_u8(seen.mv.id) else { continue };
        if mv_id == MoveId::Stagger || mv_id == MoveId::Hold {
            continue;
        }
        let Some(feet) = at(id) else { continue };
        if len(sub(feet, cam)) > 48.0 {
            continue;
        }
        let mv = moves::get(mv_id);
        let t = ((now - seen.mv.started) as f32 + partial) / seen.mv.stretch.max(0.1);
        let en = host.entity(id);
        let kind = en.and_then(|en| en.kind(host)).map(|k| k.id(host)).unwrap_or_default();
        // Babies aren't redrawn (and a client can't read another mob's age), so this is a grown one.
        let size = Family::of(&kind).map_or(1.0, Family::render_scale);
        let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * partial;
        let frame = Frame { feet, yaw_deg: f64::from(facing), scale: size };
        let blade = f64::from(seen.mv.blade);
        let reach = Reach { blade, along: mv.item_pitch != 0.0 && blade > 0.0 };
        let glow = if mv.unblockable { UNBLOCKABLE } else { Family::of(&kind).map_or(0xFF_FFFF, |f| f.glow()) };

        // The unblockable warning: a red diamond over the head through the wind-up's end.
        let strike = mv.strike_at();
        if mv.unblockable && t < strike + 1.0 && t > strike - 10.0 {
            let pulse = 0.55 + 0.45 * f64::from((t * 1.3).sin().abs());
            let head = add(feet, [0.0, 2.25 * frame.scale, 0.0]);
            mesh.diamond(head, 0.16 * pulse + 0.06, 1.5, f64::from(t) * 0.3, argb(0.9, UNBLOCKABLE));
        }
        // A glint on the weapon just before the strike.
        if t > strike - 4.0 && t < strike {
            if let Some(first) = mv.windows.first() {
                let limb = anim::limb(&frame, &mv.pose_at(t), first.side != moves::Side::Left, reach);
                let k = f64::from((t - (strike - 4.0)) / 4.0);
                mesh.diamond(limb.tip, 0.05 + 0.07 * k, 1.0, f64::from(t), argb(0.5 + 0.5 * k, glow));
            }
        }
        // The ribbons: what each window's tip and hand swept, fading after it closes.
        for w in mv.windows {
            if t < w.from || t > w.to + 6.0 {
                continue;
            }
            let fade = if t > w.to { 1.0 - f64::from((t - w.to) / 6.0) } else { 1.0 };
            let hi = t.min(w.to);
            let lo = w.from.max(hi - 6.0);
            if hi <= lo {
                continue;
            }
            let steps = ((hi - lo) * 4.0).ceil().max(1.0) as usize;
            let sides: &[bool] = match w.side {
                moves::Side::Right => &[true],
                moves::Side::Left => &[false],
                moves::Side::Both => &[true, false],
            };
            for &right in sides {
                let mut prev: Option<anim::Limb> = None;
                for i in 0..=steps {
                    let s = lo + (hi - lo) * i as f32 / steps as f32;
                    let l = anim::limb(&frame, &mv.pose_at(s), right, reach);
                    if let Some(p) = prev {
                        let age = f64::from((hi - s) / 6.0).clamp(0.0, 1.0);
                        let alpha = (1.0 - age) * fade;
                        // A soft wide band from hand to tip, and a bright edge along the tip.
                        mesh.quad(p.hand, p.tip, l.tip, l.hand, argb(0.35 * alpha, glow));
                        let pe = add(p.tip, scale(sub(p.hand, p.tip), 0.18));
                        let le = add(l.tip, scale(sub(l.hand, l.tip), 0.18));
                        mesh.quad(pe, p.tip, l.tip, le, argb(0.85 * alpha, glow | 0x40_4040));
                    }
                    prev = Some(l);
                }
            }
        }
    }

    // Hit flashes.
    for f in &flashes {
        let age = (tick - f.at) as f64 + f64::from(partial);
        let p = [f.flash.x, f.flash.y, f.flash.z];
        if len(sub(p, cam)) > 64.0 {
            continue;
        }
        let k = (age / 10.0).clamp(0.0, 1.0);
        let a = 1.0 - k;
        let seed = (f.at as u64) ^ (f.flash.x.to_bits() >> 7) ^ f.flash.z.to_bits();
        match f.flash.kind {
            net::FLASH_PARRY => {
                mesh.burst(p, 0.35 + 0.5 * k, 10, seed, argb(a, 0xFF_D860));
                mesh.diamond(p, 0.12 * (1.0 - k) + 0.02, 1.0, age, argb(a, 0xFF_FFD0));
            }
            net::FLASH_BLOCK => mesh.burst(p, 0.25 + 0.2 * k, 6, seed, argb(a * 0.8, 0xC8_E0FF)),
            net::FLASH_GUARD_BREAK => {
                mesh.burst(p, 0.45 + 0.4 * k, 12, seed, argb(a, 0xFF_8A3C));
                mesh.ring(p, 0.3 + 0.6 * k, 0.06, argb(a, 0xFF_B060));
            }
            net::FLASH_STAGGER => {
                mesh.ring(add(p, [0.0, 0.1 * k, 0.0]), 0.35 + 0.25 * k, 0.05, argb(a, 0xFF_E070));
                mesh.ring(add(p, [0.0, 0.25 + 0.1 * k, 0.0]), 0.25 + 0.2 * k, 0.04, argb(a * 0.7, 0xFF_E070));
            }
            net::FLASH_CRIT => {
                mesh.burst(p, 0.6 + 0.6 * k, 16, seed, argb(a, 0xFF_4A3A));
                mesh.burst(p, 0.3 + 0.3 * k, 8, seed ^ 0x55, argb(a, 0xFF_F0E8));
            }
            net::FLASH_BITE => mesh.burst(p, 0.25 + 0.15 * k, 7, seed, argb(a, 0x9D_0819)),
            _ => {}
        }
    }

    // The lock-on marker: a turning gold diamond just in front of the target's chest.
    if let Some(id) = lock {
        if let Some(en) = host.entity(id) {
            if let (Some(aim), Some(smooth)) = (client::aim_point(host, en), at(id)) {
                let latest = pos.get(&id).map_or(smooth, |v| v.1);
                let aim = add(aim, sub(smooth, latest));
                let spin = (tick as f64 + f64::from(partial)) * 0.12;
                let marker = add(aim, scale(norm(sub(cam, aim)), 0.45));
                mesh.diamond(marker, 0.09, 1.6, spin, argb(0.9, 0xFF_C040));
                mesh.diamond(marker, 0.05, 1.6, -spin, argb(1.0, 0xFF_F4D0));
            }
        }
    }

    if !mesh.quads.is_empty() {
        let _ = e.draw.quads(&mesh.quads);
    }
}
