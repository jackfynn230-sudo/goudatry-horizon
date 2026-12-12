//! Drawing the fights: a moveset mob mid-move (the zombie family, skeletons, wither skeletons,
//! piglin brutes) is redrawn from its baked model with its arms bent at the elbows and legs at
//! the knees, its held weapon at the bent hand; a glowing 3D ribbon follows each strike's arc;
//! hits flash as small 3D bursts; the lock-on target wears a turning diamond. A witch's throw is
//! a glowing flask over its head and a ring on the ground where it will land; evoker fangs are
//! announced by glowing cracks racing along the ground. Everything here is world geometry (no
//! particles, no sprites), so it draws the same under shader packs. Arcs come from `anim`, the
//! same maths the server hits with.

use super::anim::{self, Frame, Reach};
use super::client::{self, Seen, wrap};
use super::moves::{self, Family, MoveId, Pose};
use super::net;
use crate::injury::bodymesh;
use crate::math::*;
use mod_api::{
    BlockEntityDrawContext, ClientHost, EquipmentRenderPart, EquipmentRenderSlot, HumanoidPart, Identifier, ItemDisplayContext, ItemStack,
    MobRender, ModelPart, ModelPolygon, PartPose, PosedParts, RenderLivingPostEvent, RenderLivingPreEvent, RenderWornEquipmentEvent,
    SubmitCustomGeometryEvent, WorldDepth, WorldQuad,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Mobs farther than this from the camera keep vanilla's animation (blocks).
const NEAR: f64 = 24.0;
const WHITE: u32 = 0xFF_FFFF;
const UNBLOCKABLE: u32 = 0xFF_3A2E;
/// A harming potion's glow, a slowness potion's, the brute's shockwave's, and an evoker crack's.
const HARM: u32 = 0xFF_2F6A;
const SLOW: u32 = 0x8F_B4FF;
const QUAKE: u32 = 0xFF_A040;
const CRACK: u32 = 0xFF_B347;
const CRACK_HOT: u32 = 0xFF_F2D0;
/// How long before a fang bites its crack starts to show (ticks): Jack's half second.
pub const CRACK_LEAD: f64 = 10.0;
/// A vex's charge warning: the line to where it will strike, and its hot core once locked.
const VEX_WARN: u32 = 0xFF_4F8C;
const VEX_HOT: u32 = 0xFF_E8F0;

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
                // With its children (a piglin's sleeves, jacket and trousers).
                let flat = crate::ragdoll::draw::flatten(p);
                let polys = match joint {
                    Some(j) => {
                        let lines = bodymesh::bend_lines(j);
                        bodymesh::cut(&flat, &bodymesh::Cut { split_y: &lines, ..Default::default() })
                    }
                    None => flat,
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

/// Whether this mob is drawn by us this frame: a grown moveset mob mid-move, near the camera
/// (a witch keeps vanilla's body).
fn drawn(host: &dyn ClientHost, id: u32, kind: &str, baby: bool) -> Option<(Family, Seen)> {
    let family = Family::of(kind)?;
    if baby || !family.redrawn() {
        return None;
    }
    let seen = client::client().moves.get(&id).cloned()?;
    // A pillager's flight keeps vanilla's walk.
    if !MoveId::from_u8(seen.mv.id).is_some_and(|m| moves::get(m).drawn) {
        return None;
    }
    let cam = host.camera()?.position;
    let at = host.entity(id)?.position(host)?;
    (len(sub(at, cam)) < NEAR).then_some((family, seen))
}

fn move_t(host: &dyn ClientHost, seen: &Seen, partial: f32) -> Option<(MoveId, f32)> {
    let id = MoveId::from_u8(seen.mv.id)?;
    let now = client::game_time(host)?;
    Some((id, client::timeline(&seen.mv, now, partial)))
}

/// Before a mob is drawn: a moveset mob mid-move has its vanilla body hidden (we draw ours in
/// `living_post`). A stray or bogged is drawn whole here instead, its clothing on our bent limbs,
/// and vanilla's draw is cancelled (true): vanilla's clothing layer would stay in its own pose.
pub fn living_pre(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) -> bool {
    let m = e.entity;
    let Some((family, seen)) = drawn(host, m.id, m.kind, m.baby) else { return false };
    if family.whole() && family.outer().is_none_or(|(layer, _)| baked(host, layer).is_some()) && draw_body(host, m, None, &mut *e.draw, family, &seen) {
        return true;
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
    false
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
    draw_body(host, m, e.parts, &mut *e.draw, family, &seen);
}

/// Draw a mob's body in its move's pose, blended from vanilla's (`parts`, when vanilla posed it
/// this frame) by the move's fade, with its held item and any clothing layer. False when its
/// model or move couldn't be had.
fn draw_body(host: &dyn ClientHost, m: &MobRender<'_>, parts: Option<&PosedParts>, draw: &mut dyn BlockEntityDrawContext, family: Family, seen: &Seen) -> bool {
    let Some((mv_id, t)) = move_t(host, seen, m.partial) else { return false };
    let Some(model) = baked(host, family.layer(false)) else { return false };
    let outer = family.outer().and_then(|(layer, texture)| baked(host, layer).map(|b| (b, texture)));
    let mv = moves::get(mv_id);
    let pose: Pose = mv.aimed_at(t, seen.mv.drop);
    let w = anim::blend_weight(t, mv.length());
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

    let posed = |model: &Baked| -> ModelPart {
        let mut children: Vec<(String, ModelPart)> = Vec::new();
        // The head on the neck: it leans with the body and, mid-move, looks where the move goes
        // (the body is already turned there); its own look pitch is kept.
        // An illager's hat stays hidden, as `IllagerModel` hides it.
        let mut head = if family.illager() { without_hat(&model.head) } else { model.head.clone() };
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
            // An enderman's arms are long, straight poles: no elbow.
            let bend = if family == Family::Enderman { 0.0 } else { arm.elbow * w };
            bodymesh::bend(&mut polys, anim::ELBOW as f32, bend);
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
        ModelPart::new(Vec::new(), children, PartPose::ZERO)
    };
    draw.model_part(&posed(&model), family.texture(), tint);
    // A stray's or bogged's clothing, on the same bent limbs.
    if let Some((outer, texture)) = &outer {
        draw.model_part(&posed(outer), texture, tint);
    }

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
        // About the sprite's own handle; a flat sword thrusts forward, not back at the elbow.
        let at = if super::pmoves::modelled(&seen.mv.held) { anim::GRIP } else { anim::HANDLE };
        let grip = [at[0] as f32 / 16.0, at[1] as f32 / 16.0, at[2] as f32 / 16.0];
        let pitch = super::pmoves::mob_item_turn(mv, &seen.mv.held);
        if pitch != 0.0 {
            draw.rotate_about([1.0, 0.0, 0.0], (pitch * w).to_degrees(), grip);
        }
        // A backhand: the wrist turns the item over its handle (which runs forward from the
        // grip), so an axe's edge leads on the way back across.
        let turn = mv.wrist_turn(t) * w;
        if turn > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0 * turn, grip);
        }
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.translate([1.0 / 16.0, 0.125, -0.625]);
        draw.item(&stack, ItemDisplayContext::ThirdPersonRightHand, None, m.id as i32);
        draw.pop();
    }
    draw.pop();
    true
}

/// A head without its hat overlay.
fn without_hat(head: &ModelPart) -> ModelPart {
    let children: Vec<(String, ModelPart)> = head.children().filter(|(n, _)| *n != "hat").map(|(n, c)| (n.to_string(), c.clone())).collect();
    ModelPart::new(head.polygons.clone(), children, head.initial_pose())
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

impl Mesh {
    /// A flat strip on the ground from `a` to `b`, `w` wide.
    fn strip(&mut self, a: V3, b: V3, w: f64, color: u32) {
        let d = sub(b, a);
        let l = (d[0] * d[0] + d[2] * d[2]).sqrt();
        if l < 1e-6 {
            return;
        }
        let side = [-d[2] / l * w * 0.5, 0.0, d[0] / l * w * 0.5];
        self.quad(add(a, side), add(b, side), sub(b, side), sub(a, side), color);
    }
    /// A glowing beam from `a` to `b`, `w` thick: two crossed quads, so it shows from any side.
    fn lance(&mut self, a: V3, b: V3, w: f64, color: u32) {
        let d = sub(b, a);
        if len(d) < 1e-6 {
            return;
        }
        let d = norm(d);
        let side = norm(cross(d, if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let up = cross(d, side);
        for s in [side, up] {
            let o = scale(s, w * 0.5);
            self.quad(add(a, o), add(b, o), sub(b, o), sub(a, o), color);
        }
    }
    /// A low glowing fin standing on the ground from `a` to `b`, `h` tall.
    fn fin(&mut self, a: V3, b: V3, h: f64, color: u32) {
        self.quad(a, b, add(b, [0.0, h, 0.0]), add(a, [0.0, h, 0.0]), color);
    }
    /// Cracks running out over the ground from `at`, up to `r` long.
    fn cracks(&mut self, at: V3, r: f64, n: usize, seed: u64, color: u32) {
        let mut rng = Rng::new(seed);
        let at = add(at, [0.0, 0.02, 0.0]);
        for i in 0..n {
            let mut ang = (i as f64 + rng.range(-0.3, 0.3)) / n as f64 * std::f64::consts::TAU;
            let mut p = at;
            let steps = 4;
            for _ in 0..steps {
                ang += rng.range(-0.45, 0.45);
                let q = add(p, [ang.cos() * r / steps as f64, 0.0, ang.sin() * r / steps as f64]);
                self.strip(p, q, 0.07, color);
                p = q;
            }
        }
    }
}

/// A vex's warning line through its wind-up (timeline tick `t`, dash starting at `from`, the
/// line locking at `commit`): how far out the line has raced (0..1), how bright it is, and
/// whether it has locked. None once the dash has begun.
pub fn dash_warning(t: f32, from: f32, commit: f32) -> Option<(f64, f64, bool)> {
    if !(0.0..from).contains(&t) {
        return None;
    }
    let grow = f64::from(t / 6.0).clamp(0.0, 1.0);
    let bright = 0.3 + 0.7 * f64::from(t / from).clamp(0.0, 1.0);
    Some((grow, bright, t >= commit))
}

/// A vex's charge: through the wind-up a glowing line races from it to where it will strike
/// (and a block past), pulsing brighter, a hot core once it locks, and the vex itself flaring;
/// through the dash a streak behind it, fading after.
#[allow(clippy::too_many_arguments)]
fn draw_dash(mesh: &mut Mesh, body: V3, mark: V3, vel: V3, t: f32, dash: (f32, f32), commit: f32, seed: u64) {
    if let Some((grow, bright, locked)) = dash_warning(t, dash.0, commit) {
        let dir = norm(sub(mark, body));
        let end = add(mark, dir);
        let tip = add(body, scale(sub(end, body), grow));
        let pulse = 0.75 + 0.25 * f64::from((t * 1.6).sin());
        mesh.lance(body, tip, 0.05 + 0.07 * bright, argb(0.25 + 0.5 * bright * pulse, VEX_WARN));
        if locked {
            mesh.lance(body, tip, 0.025, argb(0.95, VEX_HOT));
        }
        if grow >= 1.0 {
            mesh.diamond(mark, 0.08 + 0.05 * pulse, 1.4, f64::from(t) * 0.25, argb(0.8 * bright, VEX_WARN));
        }
        mesh.burst(body, 0.3 + 0.12 * pulse, 8, seed, argb(0.35 + 0.45 * bright, VEX_WARN));
        return;
    }
    let after = t - dash.1.min(dash.0 + 10.0);
    let fade = if after > 0.0 { 1.0 - f64::from(after / 6.0) } else { 1.0 };
    if fade <= 0.0 || len(vel) < 0.05 {
        return;
    }
    mesh.lance(sub(body, scale(vel, 2.5)), body, 0.12, argb(0.55 * fade, VEX_WARN));
    mesh.lance(sub(body, scale(vel, 1.2)), body, 0.04, argb(0.9 * fade, VEX_HOT));
}

/// A witch's throw at timeline tick `t`: the glowing flask raised over its head then arcing onto
/// the mark, and the ring on the ground where it will land, closing in as the landing nears.
fn draw_throw(mesh: &mut Mesh, frame: &Frame, mv: MoveId, throw: (f32, f32), t: f32, mark: V3) {
    let (release, land) = throw;
    if t > land {
        return;
    }
    let color = if mv == MoveId::SplashHarm { HARM } else { SLOW };
    let k = f64::from((t / land).clamp(0.0, 1.0));
    let ground = add(mark, [0.0, 0.03, 0.0]);
    let r = moves::SPLASH_RADIUS;
    // The ring where it lands, brightening, and a second one closing in to the landing.
    let pulse = 0.75 + 0.25 * f64::from((t * (0.4 + 0.6 * k as f32)).sin());
    mesh.ring(ground, r, 0.1, argb((0.3 + 0.6 * k) * pulse, color));
    mesh.ring(ground, (r * (1.0 - k)).max(0.08), 0.07, argb(0.4 + 0.5 * k, color | 0x30_3030));
    // The flask at the witch's folded hands, over its head, then thrown.
    let hand = add(add(frame.feet, [0.0, 1.15 * frame.scale, 0.0]), scale(frame.forward(), 0.35 * frame.scale));
    let at = moves::flask_at(t, throw, hand, mark);
    let spin = f64::from(t) * 0.35;
    mesh.diamond(at, 0.11, 1.35, spin, argb(0.95, color));
    mesh.diamond(at, 0.055, 1.35, -spin, argb(1.0, 0xFF_F4F8));
    mesh.diamond(add(at, [0.0, 0.17, 0.0]), 0.035, 1.6, spin, argb(0.9, 0xE6_E6EE));
    // In flight, a short fading trail behind it.
    if t > release {
        for i in 1..=3 {
            let back = (t - i as f32 * 0.6).max(release);
            let p = moves::flask_at(back, throw, hand, mark);
            mesh.diamond(p, 0.08 - 0.015 * f64::from(i), 1.2, spin, argb(0.55 - 0.15 * f64::from(i), color));
        }
    }
}

/// An evoker crack's look `until` ticks before its fang bites (negative after): how much of it
/// has grown (0..1) and how bright it is (0..1), and whether it has flared (the bite). None
/// before it shows and once it has faded.
pub fn crack_phase(until: f64) -> Option<(f64, f64, bool)> {
    if until > CRACK_LEAD {
        return None;
    }
    if until >= 0.0 {
        let grow = ((CRACK_LEAD - until) / 2.0).clamp(0.0, 1.0);
        return Some((grow, 0.35 + 0.65 * (1.0 - until / CRACK_LEAD), false));
    }
    let fade = 1.0 + until / 8.0;
    (fade > 0.0).then_some((1.0, fade, true))
}

/// One fang's crack: a jagged glowing line along the fang line (its yaw is the line's angle),
/// meeting its neighbours' cracks end to end, with a couple of branches and a low fin of light.
fn draw_fang_crack(mesh: &mut Mesh, at: V3, yaw_deg: f32, (grow, bright, flared): (f64, f64, bool)) {
    let y = f64::from(yaw_deg).to_radians();
    let dir = [y.cos(), 0.0, y.sin()];
    let side = [-dir[2], 0.0, dir[0]];
    let seed = at[0].to_bits() ^ at[2].to_bits().rotate_left(17);
    let mut rng = Rng::new(seed);
    let base = add(at, [0.0, 0.03, 0.0]);
    let n = 5;
    let pts: Vec<V3> = (0..=n)
        .map(|i| {
            let u = i as f64 / n as f64;
            let off = if i == 0 || i == n { 0.0 } else { rng.range(-0.12, 0.12) };
            add(add(base, scale(dir, -0.65 + 1.3 * u)), scale(side, off))
        })
        .collect();
    let color = if flared { CRACK_HOT } else { CRACK };
    let shown = grow * n as f64;
    for i in 0..n {
        let part = (shown - i as f64).clamp(0.0, 1.0);
        if part <= 0.0 {
            break;
        }
        let a = pts[i];
        let b = add(a, scale(sub(pts[i + 1], a), part));
        mesh.strip(a, b, 0.3, argb(0.22 * bright, color));
        mesh.strip(a, b, 0.09, argb(0.95 * bright, color | 0x30_2010));
        mesh.fin(a, b, 0.05 + 0.12 * bright, argb(0.45 * bright, color));
    }
    if grow >= 1.0 {
        for _ in 0..2 {
            let from = pts[1 + (rng.next_u64() % (n as u64 - 1)) as usize];
            let ang = rng.range(0.5, 1.1) * if rng.f() < 0.5 { -1.0 } else { 1.0 };
            let (s, c) = ang.sin_cos();
            let d = [dir[0] * c - dir[2] * s, 0.0, dir[0] * s + dir[2] * c];
            let to = add(from, scale(d, rng.range(0.2, 0.4)));
            mesh.strip(from, to, 0.06, argb(0.8 * bright, color));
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
    let (moves, pos, flashes, lock, tick, fangs) = {
        let c = client::client();
        (c.moves.clone(), c.pos.clone(), c.flashes.clone(), c.lock, c.tick, c.fangs.clone())
    };
    if moves.is_empty() && flashes.is_empty() && lock.is_none() && fangs.is_empty() {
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
        let t = client::timeline(&seen.mv, now, partial);
        let en = host.entity(id);
        let kind = en.and_then(|en| en.kind(host)).map(|k| k.id(host)).unwrap_or_default();
        let player = kind == "minecraft:player";
        // Babies aren't redrawn (and a client can't read another mob's age), so this is a grown one.
        let size = if player { super::pmoves::PLAYER_SCALE } else { Family::of(&kind).map_or(1.0, Family::render_scale) };
        let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * partial;
        // A player's swing is aimed whole, about the shoulders (`Frame::aim`); a mob's arms drop.
        let (drop, aim) = if player { (0.0, f64::from(seen.mv.drop)) } else { (seen.mv.drop, 0.0) };
        let frame = Frame { feet, yaw_deg: f64::from(facing), scale: size, drop, aim, hips: player };
        let blade = f64::from(seen.mv.blade);
        let reach = if player { super::pmoves::reach(mv, &seen.mv.held, seen.mv.blade) } else { Reach::new(blade, mv.item_pitch != 0.0 && blade > 0.0) };
        let glow = if mv.unblockable {
            UNBLOCKABLE
        } else if player {
            super::pmoves::class_of(Some(&seen.mv.held)).map_or(0xFF_FFFF, |c| c.glow())
        } else {
            Family::of(&kind).map_or(0xFF_FFFF, |f| f.glow())
        };

        // A witch's throw: the flask and the ring where it lands, no arcs.
        if let Some(throw) = mv.throw {
            let mark = [seen.mv.mark_x, seen.mv.mark_y, seen.mv.mark_z];
            if mark != [0.0; 3] {
                draw_throw(&mut mesh, &frame, mv_id, throw, t, mark);
            }
            continue;
        }
        // A vex's charge: the warning line, then the streak.
        if let Some(dash) = mv.dash {
            let mark = [seen.mv.mark_x, seen.mv.mark_y, seen.mv.mark_z];
            if mark != [0.0; 3] {
                let body = add(feet, [0.0, 0.4, 0.0]);
                let vel = pos.get(&id).map_or([0.0; 3], |(a, b)| sub(*b, *a));
                draw_dash(&mut mesh, body, mark, vel, t, dash, mv.commit_at(), u64::from(id));
            }
            continue;
        }
        // A pillager's flight: nothing to show.
        if mv.flee {
            continue;
        }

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
                let limb = anim::striker(&frame, &mv.aimed_at(t, frame.drop), first.side, first.side != moves::Side::Left, reach);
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
            let sides = anim::sides(w.side);
            for &right in sides {
                let mut prev: Option<anim::Limb> = None;
                for i in 0..=steps {
                    let s = lo + (hi - lo) * i as f32 / steps as f32;
                    let l = anim::striker(&frame, &mv.aimed_at(s, frame.drop), w.side, right, reach);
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
            net::FLASH_SPLASH_HARM | net::FLASH_SPLASH_SLOW => {
                let c = if f.flash.kind == net::FLASH_SPLASH_HARM { HARM } else { SLOW };
                let k = (age / 12.0).clamp(0.0, 1.0);
                let a = 1.0 - k;
                // Glass and potion flung up and out, and the wave running out over the ground.
                mesh.burst(add(p, [0.0, 0.15, 0.0]), 0.5 + 0.6 * k, 12, seed, argb(a, c));
                mesh.burst(add(p, [0.0, 0.1, 0.0]), 0.25 + 0.2 * k, 6, seed ^ 0x33, argb(a, 0xF0_F4FF));
                mesh.ring(p, 0.3 + (moves::SPLASH_RADIUS - 0.3) * k, 0.12, argb(a * 0.9, c));
                mesh.ring(p, 0.2 + (moves::SPLASH_RADIUS - 0.5) * k * 0.7, 0.06, argb(a * 0.6, c | 0x40_4040));
            }
            net::FLASH_QUAKE => {
                let k = (age / 12.0).clamp(0.0, 1.0);
                let a = 1.0 - k;
                let r = moves::AXE_SLAM.quake;
                mesh.ring(p, 0.3 + (r - 0.3) * k, 0.14, argb(a, QUAKE));
                mesh.ring(p, 0.2 + (r - 0.3) * k * 0.6, 0.08, argb(a * 0.7, 0xFF_E0A0));
                mesh.cracks(p, r * (0.5 + 0.5 * k), 9, seed, argb(a, QUAKE));
                mesh.burst(add(p, [0.0, 0.1, 0.0]), 0.6 + 0.5 * k, 14, seed ^ 0x77, argb(a, 0xFF_C890));
            }
            // Pass 4: an enderman blinking out or in: a purple flicker, tall as it is.
            net::FLASH_BLINK => {
                mesh.burst(p, 0.4 + 0.7 * k, 12, seed, argb(a, 0xC0_60FF));
                mesh.burst(add(p, [0.0, -0.9, 0.0]), 0.3 + 0.5 * k, 8, seed ^ 0x21, argb(a * 0.8, 0xE0_A0FF));
                mesh.diamond(p, 0.25 * (1.0 - k) + 0.05, 2.2, age, argb(a, 0xF0_D8FF));
            }
            // Pass 4: a shot charging at the muzzle (held there `shots::hold_for`): a glow that
            // swells, rings closing in on it, and a bright core.
            net::FLASH_CHARGE => {
                let k = (age / 14.0).clamp(0.0, 1.0);
                let a = if k < 0.9 { 1.0 } else { (1.0 - k) * 10.0 };
                mesh.diamond(p, 0.15 + 0.35 * k, 1.0, age * 2.0, argb(a * 0.9, 0xFF_9A30));
                mesh.diamond(p, 0.08 + 0.12 * k, 1.0, -age * 3.0, argb(a, 0xFF_F0C0));
                mesh.ring(p, 0.9 - 0.6 * k, 0.05, argb(a * 0.8, 0xFF_C060));
                mesh.ring(p, 0.7 - 0.45 * k, 0.04, argb(a * 0.6, 0xFF_E0A0));
            }
            // Pass 4: a warden's sonic boom charging: a cyan glow in its chest that swells and
            // brightens, rings drawing in, until the boom (34 ticks) and a last flare.
            // Pass 5: a goat about to ram: an amber glow at its head that pulses faster and a
            // ring tightening round it.
            net::FLASH_RAM => {
                let k = (age / 20.0).clamp(0.0, 1.0);
                let a = 1.0 - k * 0.4;
                let pulse = (age * (0.4 + 0.8 * k)).sin() * 0.5 + 0.5;
                mesh.diamond(p, 0.12 + 0.08 * pulse, 1.3, age * 3.0, argb(a * 0.9, 0xFF_B040));
                mesh.diamond(p, 0.06, 1.3, -age * 5.0, argb(a, 0xFF_F0C0));
                mesh.ring(add(p, [0.0, -0.85, 0.0]), 1.0 - 0.6 * k, 0.05, argb(a * 0.6, 0xFF_A030));
            }
            net::FLASH_SONIC => {
                let k = (age / 34.0).clamp(0.0, 1.0);
                let a = if age < 34.0 { 0.35 + 0.65 * k } else { (1.0 - (age - 34.0) / 2.0).max(0.0) };
                let flare = if age >= 32.0 { 1.6 } else { 1.0 };
                mesh.diamond(p, (0.12 + 0.3 * k) * flare, 1.2, age * (1.0 + 3.0 * k), argb(a * 0.85, 0x2A_E8F0));
                mesh.diamond(p, (0.06 + 0.12 * k) * flare, 1.2, -age * 4.0, argb(a, 0xC8_FFFF));
                let pulse = (age * 0.6).sin() * 0.5 + 0.5;
                mesh.ring(p, 1.2 - 0.9 * k + 0.1 * pulse, 0.05, argb(a * 0.7, 0x3A_E0E8));
                mesh.ring(add(p, [0.0, 0.3, 0.0]), 0.9 - 0.6 * k, 0.04, argb(a * 0.5, 0x8A_F8FF));
            }
            _ => {}
        }
    }

    // Evoker fangs: a line of glowing cracks racing along the ground ahead of the bites.
    for f in &fangs {
        let p = [f.x, f.y, f.z];
        if len(sub(p, cam)) > 64.0 {
            continue;
        }
        let until = (f.bite - now) as f64 - f64::from(partial);
        if let Some(phase) = crack_phase(until) {
            draw_fang_crack(&mut mesh, p, f.yaw, phase);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A vex's line races out over 6 ticks, brightens until the dash, locks at the commit, and
    /// is gone once the dash begins.
    #[test]
    fn the_vex_warning_races_out_brightens_and_locks() {
        let m = &moves::VEX_CHARGE;
        let (from, _) = m.dash.unwrap();
        let c = m.commit_at();
        let (g0, b0, l0) = dash_warning(0.5, from, c).unwrap();
        let (g1, b1, l1) = dash_warning(6.0, from, c).unwrap();
        let (_, b2, l2) = dash_warning(from - 0.5, from, c).unwrap();
        assert!(g0 < 0.2 && (g1 - 1.0).abs() < 1e-9);
        assert!(b0 < b1 && b1 < b2);
        assert!(!l0 && !l1 && l2);
        assert!(dash_warning(from, from, c).is_none());
    }

    #[test]
    fn a_crack_shows_half_a_second_ahead_then_flares_and_fades() {
        assert_eq!(crack_phase(CRACK_LEAD + 0.5), None);
        let (grow, bright, flared) = crack_phase(CRACK_LEAD).unwrap();
        assert!(grow == 0.0 && bright > 0.3 && !flared);
        let (grow, _, _) = crack_phase(CRACK_LEAD - 2.0).unwrap();
        assert_eq!(grow, 1.0, "fully grown within two ticks");
        let (_, at_bite, flared) = crack_phase(0.0).unwrap();
        assert!(at_bite > 0.99 && !flared);
        assert!(crack_phase(-1.0).unwrap().2, "it flares as the fang bites");
        assert_eq!(crack_phase(-8.0), None);
    }

    #[test]
    fn fang_cracks_draw_flat_on_the_ground() {
        let mut mesh = Mesh { quads: Vec::new() };
        draw_fang_crack(&mut mesh, [10.0, 64.0, -3.0], 30.0, (1.0, 1.0, false));
        assert!(!mesh.quads.is_empty());
    }
}

// ---- pass 3: players mid-move ---------------------------------------------------------------------

/// A player's move as this client has it (a swing, a weapon's guard, a roll), if they are making
/// one.
fn player_move(id: u32) -> Option<Seen> {
    client::client().moves.get(&id).filter(|s| MoveId::from_u8(s.mv.id).is_some_and(super::pmoves::is_player)).cloned()
}

/// Whether this frame's body of player `id` is ours (vanilla's, and the injury layers on it, are
/// skipped).
pub fn player_drawn(id: u32) -> bool {
    player_move(id).is_some()
}

/// Turn `p` about the unit `axis` through `centre` by `deg` degrees (right-handed).
fn turn_about(p: V3, centre: V3, axis: V3, deg: f64) -> V3 {
    let v = sub(p, centre);
    let (s, c) = deg.to_radians().sin_cos();
    let r = add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)));
    add(centre, r)
}

/// A player mid-move is drawn here, posed, instead of vanilla's body: the ragdoll's player
/// drawing (skin, wounds, stumps, armour) on joints from the pose, and the weapon in the exact
/// grip the arcs are swept from. A roll turns the tucked body once over. True: vanilla's is
/// cancelled.
pub fn player_pre(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) -> bool {
    use super::pmoves::{self, PLAYER_SCALE};
    use crate::ragdoll::gear;
    let m = e.entity;
    if m.kind != "minecraft:player" || m.death_time > 0 {
        return false;
    }
    let Some(seen) = player_move(m.id) else { return false };
    let Some((mv_id, t)) = move_t(host, &seen, m.partial) else { return false };
    let mv = moves::get(mv_id);
    let w = player_weight(mv_id, t, seen.mv.chain);
    let mut pose = moves::lerp_pose(&pmoves::STAND, &mv.aimed_at(t, 0.0), w);
    // Walking with the guard up (or out of a swing's recovery): the legs walk, as vanilla's do.
    if !pmoves::committed(mv_id, t) && mv_id != MoveId::PRoll && m.walk_speed > 0.02 {
        let swing = (m.walk_position * 0.6662).cos() * 1.4 * m.walk_speed.min(1.0);
        let k = (m.walk_speed * 4.0).min(1.0);
        let walk = |l: moves::Leg, a: f32| moves::Leg { hip: l.hip + (a - l.hip) * k, knee: l.knee * (1.0 - k) + a.abs() * 0.4 * k };
        pose.right_leg = walk(pose.right_leg, swing);
        pose.left_leg = walk(pose.left_leg, -swing);
    }
    let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * m.partial;
    let aim = seen.mv.drop * w;
    let frame = Frame { feet: [0.0; 3], yaw_deg: f64::from(facing), scale: PLAYER_SCALE, drop: 0.0, aim: f64::from(aim), hips: true };
    let mut joints = anim::player_rig(&frame, &pose).to_vec();
    if mv_id == MoveId::PRoll {
        let centre = [0.0, 0.5, 0.0];
        let turn = f64::from(pmoves::roll_turn(t));
        for j in joints.iter_mut() {
            *j = turn_about(*j, centre, frame.left(), turn);
        }
    }
    let local = host.local_player().map(|p| p.entity().id()) == Some(m.id);
    let mut worn = match host.entity(m.id) {
        Some(en) if local => gear::read(host, en),
        _ => gear::decode(&seen.mv.gear),
    };
    worn.resize(gear::SLOTS, gear::Gear::default());
    // The swinging weapon is drawn below at the arcs' own grip; in a roll it rides the hand.
    let exact = mv_id != MoveId::PRoll && !seen.mv.held.is_empty();
    if exact {
        worn[gear::MAIN] = gear::Gear::default();
    }
    let draw = &mut *e.draw;
    draw.push();
    // From the body's turn back to the world's axes, at the feet (as the ragdoll draws).
    draw.rotate_about([0.0, 1.0, 0.0], m.body_yaw, [0.0; 3]);
    crate::ragdoll::draw::draw_live_player(host, draw, m.id, local, &joints, PLAYER_SCALE, &worn);
    let forearm = crate::injury::render::look_of(m.id).is_some_and(|l| l.missing(crate::injury::body::Region::RightForearm));
    if exact && !forearm {
        let stack = Identifier::parse(&seen.mv.held).ok().and_then(|id| host.item_key(&id)).map(ItemStack::of);
        if let Some(stack) = stack {
            // Into the model frame of a body facing the move, as the mobs' bodies are drawn.
            draw.rotate_about([0.0, 1.0, 0.0], -facing, [0.0; 3]);
            draw.scale([1.0, -1.0, -1.0]);
            draw.scale([PLAYER_SCALE as f32; 3]);
            draw.translate([0.0, -1.501, 0.0]);
            // Leaned about the hips, as the rig is (`Frame::upper`), then aimed.
            if pose.lean != 0.0 {
                draw.rotate_about([1.0, 0.0, 0.0], pose.lean.to_degrees(), [0.0, anim::HIPS[1] as f32 / 16.0, 0.0]);
            }
            aim_upper(draw, aim);
            let chain = seen.mv.chain;
            held_in_hand(draw, &pose, &|s| player_pose(mv_id, s, chain), mv, t, w, &seen.mv.held, seen.mv.blade, &stack, m.id);
        }
    }
    draw.pop();
    true
}

/// The held item at the bent right hand of `pose` (model frame), as `ItemInHandLayer` holds it,
/// plus the elbow, the move's tilt (`pmoves::item_turn`), a sword's turn to lead with its edge
/// (`anim::edge_roll`, from `pose_at`, the move's pose at any tick) and an axe's backhand wrist
/// turn.
#[allow(clippy::too_many_arguments)]
fn held_in_hand(draw: &mut dyn BlockEntityDrawContext, pose: &Pose, pose_at: &dyn Fn(f32) -> Pose, mv: &moves::Move, t: f32, w: f32, item: &str, blade: f32, stack: &ItemStack, seed: u32) {
    use super::pmoves;
    let sh = anim::shoulder(pose, true, 0.0);
    let rot = anim::arm_rotation(pose, true, 0.0);
    draw.push();
    draw.translate([sh[0] as f32 / 16.0, sh[1] as f32 / 16.0, sh[2] as f32 / 16.0]);
    draw.rotate_about([0.0, 0.0, 1.0], (rot[2] as f32).to_degrees(), [0.0; 3]);
    draw.rotate_about([0.0, 1.0, 0.0], (rot[1] as f32).to_degrees(), [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], (rot[0] as f32).to_degrees(), [0.0; 3]);
    let elbow = (anim::ELBOW / 16.0) as f32;
    draw.rotate_about([1.0, 0.0, 0.0], pose.right.elbow.to_degrees(), [0.0, elbow, 0.0]);
    // Turned about the sprite's own handle: about the arcs' grip a thrust's blade rode up off
    // the arm.
    let grip = [anim::HANDLE[0] as f32 / 16.0, anim::HANDLE[1] as f32 / 16.0, anim::HANDLE[2] as f32 / 16.0];
    let turn = pmoves::item_turn(mv, item) * w;
    // The edge's turn about the blade, as the blade will point (applied outside the tilt).
    if pmoves::edged(item) && blade > 0.0 {
        let tilt = anim::HELD_TILT + f64::from(turn);
        // Set once for the whole move, from its blow, and eased in with it: turned each frame
        // it would spin in the hand as the swing changed direction.
        let at = mv.windows.first().map_or(t, |win| (win.from + win.to) * 0.5);
        let roll = anim::edge_roll(pose_at, at, f64::from(blade), tilt) * f64::from(w);
        if roll != 0.0 {
            let d = anim::blade_dir(tilt);
            draw.rotate_about([d[0] as f32, d[1] as f32, d[2] as f32], (roll as f32).to_degrees(), grip);
        }
    }
    if turn != 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], turn.to_degrees(), grip);
    }
    // A backhand is held turned the whole move, turned as the swing eases in, not mid-blow.
    let wrist = if mv.backhand.is_empty() { 0.0 } else { w };
    if wrist > 0.0 {
        draw.rotate_about([0.0, 0.0, 1.0], 180.0 * wrist, grip);
    }
    draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
    draw.translate([1.0 / 16.0, 0.125, -0.625]);
    draw.item(stack, ItemDisplayContext::ThirdPersonRightHand, None, seed as i32);
    draw.pop();
}

/// How much of a player's move pose shows at tick `t`: eased in from standing (a combo's later
/// hits follow straight on from the last, `chain`) and out to it.
fn player_weight(mv_id: MoveId, t: f32, chain: bool) -> f32 {
    use super::pmoves;
    let mv = moves::get(mv_id);
    match mv_id {
        MoveId::PRoll => 1.0,
        MoveId::PGuard => {
            let k = (t / pmoves::GUARD_HOLD).clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        }
        _ if chain => anim::blend_weight(t.max(3.0), mv.length()),
        _ => anim::blend_weight(t, mv.length()),
    }
}

/// A player's move pose at tick `s` (as `player_weight` shows it).
fn player_pose(mv_id: MoveId, s: f32, chain: bool) -> Pose {
    let mv = moves::get(mv_id);
    moves::lerp_pose(&super::pmoves::STAND, &mv.aimed_at(s, 0.0), player_weight(mv_id, s, chain))
}

/// Turn what is drawn next (a player's arms and weapon, model frame) by a swing's aim about the
/// shoulders' line, as `anim::Frame::aimed` does.
fn aim_upper(draw: &mut dyn BlockEntityDrawContext, aim: f32) {
    if aim != 0.0 {
        let pivot = [0.0, anim::AIM_PIVOT[1] as f32 / 16.0, 0.0];
        draw.rotate_about([1.0, 0.0, 0.0], aim.to_degrees(), pivot);
    }
}

/// First person (`render_hand`): while the local player is making a move, its arms and weapon
/// are drawn from the same pose the third-person body and the arcs use, seen from the eye, and
/// vanilla's hands are cancelled (true). The main hand's call draws both arms; the off hand's
/// only cancels. A roll shows no hands.
pub fn hand(host: &dyn ClientHost, e: &mut mod_api::RenderHandEvent<'_, '_>) -> bool {
    use super::pmoves::{self, PLAYER_SCALE};
    use crate::injury::body::Region;
    let id = e.render.player_entity_id as u32;
    let Some(seen) = player_move(id) else { return false };
    if e.render.hand != mod_api::Hand::Main {
        return true;
    }
    let Some((mv_id, t)) = move_t(host, &seen, e.render.partial) else { return true };
    if mv_id == MoveId::PRoll {
        return true;
    }
    let Some(cam) = host.camera() else { return true };
    let mv = moves::get(mv_id);
    let w = player_weight(mv_id, t, seen.mv.chain);
    let pose = moves::lerp_pose(&pmoves::STAND, &mv.aimed_at(t, 0.0), w);
    let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * e.render.partial;
    let look = crate::injury::render::look_of(id).unwrap_or_default();
    let (sprite, slim) = crate::injury::render::skin_sprite(host, id, true, &look.skin);
    let Some(model) = baked(host, if slim { "minecraft:player_slim#main" } else { "minecraft:player#main" }) else { return false };

    let draw = &mut *e.draw;
    draw.push();
    // From the view to the world's axes at the eye, down to the feet, and into the model frame
    // of a body facing the move (as the third-person body is drawn).
    draw.rotate_about([1.0, 0.0, 0.0], e.render.interpolated_pitch, [0.0; 3]);
    draw.rotate_about([0.0, 1.0, 0.0], 180.0 + cam.yaw, [0.0; 3]);
    draw.translate([0.0, -cam.eye_height, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], -facing, [0.0; 3]);
    draw.scale([1.0, -1.0, -1.0]);
    draw.scale([PLAYER_SCALE as f32; 3]);
    draw.translate([0.0, -1.501, 0.0]);
    aim_upper(draw, seen.mv.drop * w);
    for (i, right) in [true, false].into_iter().enumerate() {
        let (upper, lower) = if right { (Region::RightUpperArm, Region::RightForearm) } else { (Region::LeftUpperArm, Region::LeftForearm) };
        if look.missing(upper) {
            continue;
        }
        let (polys, base) = &model.arms[i];
        let arm = if right { pose.right } else { pose.left };
        let mut polys = polys.clone();
        if look.missing(lower) {
            polys.retain(|p| p.vertices.iter().all(|v| v.pos[1] <= anim::ELBOW as f32 + 0.01));
        }
        bodymesh::bend(&mut polys, anim::ELBOW as f32, arm.elbow);
        let pp = arm_pose(&pose, right, *base, None, 1.0);
        draw.model_part(&ModelPart::new(polys, Vec::new(), pp), &sprite, WHITE);
    }
    if !seen.mv.held.is_empty() && !look.missing(Region::RightForearm) && !look.missing(Region::RightUpperArm) {
        if let Some(stack) = Identifier::parse(&seen.mv.held).ok().and_then(|i| host.item_key(&i)).map(ItemStack::of) {
            let chain = seen.mv.chain;
            held_in_hand(draw, &pose, &|s| player_pose(mv_id, s, chain), mv, t, w, &seen.mv.held, seen.mv.blade, &stack, id);
        }
    }
    draw.pop();
    true
}
