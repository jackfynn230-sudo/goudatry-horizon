//! Combat pass 4: posing the four-legged and eight-legged hostiles mid-move. Before vanilla
//! draws one, the parts a move bends are hidden (at most eight: `MAX_HIDDEN_PARTS`); after, they
//! are drawn again from the baked layer in the move's pose (`beasts::bp` channels: the body's
//! pitch, the head's, the front legs' raise). Layers drawn on the model itself (a spider's eyes)
//! stay where vanilla put them, so the head only nods a little.
//!
//! Vanilla sets some rest angles only while animating (a spider's legs splay in `setupAnim`, not
//! in the layer), so those are set here as vanilla sets them.

use super::anim;
use super::client::{self, wrap, Seen};
use super::moves::{self, Family, MoveId, Pose};
use mod_api::{ClientHost, ModelPart, PartPose, RenderLivingPostEvent, RenderLivingPreEvent};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Only mobs this near the camera are posed (blocks).
const NEAR: f64 = 48.0;

fn roots() -> MutexGuard<'static, HashMap<&'static str, Option<ModelPart>>> {
    static M: OnceLock<Mutex<HashMap<&'static str, Option<ModelPart>>>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Forget the baked models (resource reload).
pub fn reload() {
    roots().clear();
}

fn root(host: &dyn ClientHost, layer: &'static str) -> Option<ModelPart> {
    roots().entry(layer).or_insert_with(|| host.bake_layer(layer)).clone()
}

/// The parts a family's moves bend (hidden from vanilla and drawn again here).
fn parts(f: Family) -> &'static [&'static str] {
    match f {
        Family::Spider | Family::CaveSpider => &["head", "body0", "body1", "right_front_leg", "left_front_leg", "right_middle_front_leg", "left_middle_front_leg"],
        Family::Creeper => &["head", "body", "right_hind_leg", "left_hind_leg", "right_front_leg", "left_front_leg"],
        Family::Hoglin | Family::Zoglin => &["head", "body", "right_front_leg", "left_front_leg", "right_hind_leg", "left_hind_leg"],
        Family::Ravager => &["neck", "body", "right_hind_leg", "left_hind_leg", "right_front_leg", "left_front_leg"],
        // Pass 5: a golem's arms, raised for its smash and pound.
        Family::IronGolem => &["right_arm", "left_arm"],
        _ => &[],
    }
}

/// The point the body pitches about (model units: +y down, front -z), by family: where its
/// unbent parts (a spider's hind legs, a quadruped's legs) meet it.
fn pitch_pivot(f: Family) -> [f32; 3] {
    match f {
        Family::Spider | Family::CaveSpider => [0.0, 15.0, 4.0],
        Family::Creeper => [0.0, 18.0, 0.0],
        Family::Hoglin | Family::Zoglin => [0.0, 13.0, 8.0],
        Family::Ravager => [0.0, 6.0, 10.0],
        _ => [0.0, 12.0, 0.0],
    }
}

/// A posed beast mob mid-move: its family, the move's pose and weight.
fn posed(host: &dyn ClientHost, id: u32, kind: &str, partial: f32) -> Option<(Family, Seen, Pose, f32)> {
    let f = Family::of(kind)?;
    if parts(f).is_empty() {
        return None;
    }
    let seen = client::client().moves.get(&id).cloned()?;
    let mv_id = MoveId::from_u8(seen.mv.id)?;
    if super::beasts::get(mv_id).is_none() {
        return None;
    }
    let now = client::game_time(host)?;
    let t = client::timeline(&seen.mv, now, partial);
    let mv = moves::get(mv_id);
    if t >= mv.length() {
        return None;
    }
    let cam = host.camera()?.position;
    let at = host.entity(id)?.position(host)?;
    if crate::math::len(crate::math::sub(at, cam)) > NEAR {
        return None;
    }
    Some((f, seen, mv.pose_at(t), anim::blend_weight(t, mv.length())))
}

/// Before vanilla draws it: hide the parts the move bends.
pub fn pre(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) {
    let m = e.entity;
    let Some((f, ..)) = posed(host, m.id, m.kind, m.partial) else { return };
    for name in parts(f) {
        let _ = e.hidden.hide_named(name);
    }
}

fn turn(p: &mut ModelPart, add: [f32; 3]) {
    let b = p.store_pose();
    let q = PartPose::offset_and_rotation(b.x, b.y, b.z, b.x_rot + add[0], b.y_rot + add[1], b.z_rot + add[2]);
    p.load_pose(q);
    p.set_initial_pose(q);
}

fn set(p: &mut ModelPart, rot: [f32; 3]) {
    let b = p.store_pose();
    let q = PartPose::offset_and_rotation(b.x, b.y, b.z, rot[0], rot[1], rot[2]);
    p.load_pose(q);
    p.set_initial_pose(q);
}

/// After vanilla drew the rest: the hidden parts, posed.
pub fn post(host: &dyn ClientHost, e: &mut RenderLivingPostEvent<'_>) {
    let m = e.entity;
    let Some((f, seen, pose, w)) = posed(host, m.id, m.kind, m.partial) else { return };
    let info = super::beasts::info(f);
    let Some(base) = root(host, info.layer) else { return };
    let lean = pose.lean * w;
    let head = pose.right.pitch * w;
    let front = pose.left.pitch * w;
    let head_yaw = m.head_yaw.to_radians();
    let head_pitch = m.pitch.to_radians();
    let mut body: Vec<(String, ModelPart)> = Vec::new();
    let mut legs: Vec<(String, ModelPart)> = Vec::new();
    for name in parts(f) {
        let Some(part) = base.get_child(name) else { continue };
        let mut part = part.clone();
        let quarter = std::f32::consts::FRAC_PI_4;
        let splay = 0.581_194_64_f32;
        let fan = 0.392_699_1_f32;
        match (f, *name) {
            // A spider: the head looks, then nods with the move; the front legs splay as
            // vanilla's, raised by the move.
            (Family::Spider | Family::CaveSpider, "head") => set(&mut part, [head_pitch + head * 0.6, head_yaw, 0.0]),
            (Family::Spider | Family::CaveSpider, "right_front_leg") => set(&mut part, [0.0, -quarter, -quarter + front * 1.3]),
            (Family::Spider | Family::CaveSpider, "left_front_leg") => set(&mut part, [0.0, quarter, quarter - front * 1.3]),
            (Family::Spider | Family::CaveSpider, "right_middle_front_leg") => set(&mut part, [0.0, -fan, -splay + front * 0.8]),
            (Family::Spider | Family::CaveSpider, "left_middle_front_leg") => set(&mut part, [0.0, fan, splay - front * 0.8]),
            (Family::Creeper, "head") => set(&mut part, [head_pitch, head_yaw, 0.0]),
            // Raised over its head (vanilla's swing reaches -2), a little apart.
            (Family::IronGolem, "right_arm") => set(&mut part, [-front, 0.0, front * 0.08]),
            (Family::IronGolem, "left_arm") => set(&mut part, [-front, 0.0, -front * 0.08]),
            (Family::Hoglin | Family::Zoglin, "head") => turn(&mut part, [head, head_yaw, 0.0]),
            (Family::Ravager, "neck") => {
                if let Some(h) = part.get_child_mut("head") {
                    turn(h, [head, head_yaw, 0.0]);
                    // The jaw drops as the head comes down into the bite.
                    if let Some(mouth) = h.get_child_mut("mouth") {
                        turn(mouth, [head.max(0.0) * 0.9, 0.0, 0.0]);
                    }
                }
            }
            _ => {}
        }
        let is_leg = name.ends_with("_leg");
        // A spider's legs ride its body; a quadruped's stand on the ground.
        if is_leg && !matches!(f, Family::Spider | Family::CaveSpider) {
            legs.push((name.to_string(), part));
        } else {
            body.push((name.to_string(), part));
        }
    }
    let draw = &mut *e.draw;
    let tint = if m.hurt_time > 0 { 0xFF_8080 } else { 0xFF_FFFF };
    draw.push();
    // Turned from where the body faces to where the move faces, into model units, as vanilla.
    let facing = seen.prev_facing + wrap(seen.facing - seen.prev_facing) * m.partial;
    let t = wrap(facing - m.body_yaw).clamp(-60.0, 60.0);
    draw.rotate_about([0.0, 1.0, 0.0], -t, [0.0; 3]);
    draw.scale([1.0, -1.0, -1.0]);
    let size = (if m.baby { 0.5 } else { info.scale }) as f32;
    draw.scale([size; 3]);
    draw.translate([0.0, -1.501, 0.0]);
    if !legs.is_empty() {
        draw.model_part(&ModelPart::new(Vec::new(), legs, PartPose::ZERO), info.texture, tint);
    }
    // The body pitches about where it meets the unbent parts.
    let pv = pitch_pivot(f);
    draw.rotate_about([1.0, 0.0, 0.0], lean.to_degrees(), [pv[0] / 16.0, pv[1] / 16.0, pv[2] / 16.0]);
    draw.model_part(&ModelPart::new(Vec::new(), body, PartPose::ZERO), info.texture, tint);
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_posed_family_hides_at_most_eight_parts() {
        for f in [Family::Spider, Family::CaveSpider, Family::Creeper, Family::Hoglin, Family::Zoglin, Family::Ravager, Family::IronGolem] {
            assert!(!parts(f).is_empty() && parts(f).len() <= 8, "{f:?}");
        }
    }
}
