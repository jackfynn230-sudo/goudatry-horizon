//! Drawing the downed (`docs/PHASE3.md`, M4): each body's ragdoll, stepped in `client.rs`, drawn
//! in place of its vanilla model. A humanoid's six parts are each placed between their joints
//! (arms and legs bent at the elbow and knee), from the vanilla model baked once: players in
//! their own skin with their wounds (`injury::visuals::ragdoll_part`), humanoid mobs in their
//! texture. Other mobs are one rigid box that tumbles, their whole vanilla model turned with it.
//! A kind this client can't bake or texture is left to vanilla.

use super::client::{self, Rag};
use super::gear::{self, Gear};
use super::rig;
use crate::injury;
use crate::math::*;
use mod_api::{BlockEntityDrawContext, ClientHost, Compound, Identifier, ItemDisplayContext, ItemStack, ModelPart, ModelPolygon, PartPose, RenderLivingPreEvent, Tag};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

const WHITE: u32 = 0xFF_FFFF;
const FALLBACK_SKIN: &str = "goudatry:entity/injury/skin_fallback";
/// Where the elbow and knee sit down their part (texels), as the rig has them.
const ELBOW: f32 = 4.0;
const KNEE: f32 = 6.0;

/// How a kind of body is drawn down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// A player: the player model in their skin (`size` is vanilla's 15/16).
    Player { size: f64 },
    /// A humanoid mob: its baked layer, split at its joints.
    Humanoid { layer: &'static str, texture: &'static str, size: f64 },
    /// Any other mob: its whole model, turned as a rigid box `w` wide and `h` tall, with an
    /// outer layer over it (a sheep's wool).
    Rigid { layer: &'static str, texture: &'static str, w: f64, h: f64, over: Option<(&'static str, &'static str)> },
}

/// Every kind with a look (players aside): what goes down and leaves a corpse.
pub const KINDS: &[&str] = &[
    "minecraft:zombie",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:zombie_villager",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:bogged",
    "minecraft:wither_skeleton",
    "minecraft:villager",
    "minecraft:wandering_trader",
    "minecraft:pillager",
    "minecraft:vindicator",
    "minecraft:evoker",
    "minecraft:witch",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:zombified_piglin",
    "minecraft:creeper",
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:enderman",
    "minecraft:iron_golem",
    "minecraft:cow",
    "minecraft:pig",
    "minecraft:sheep",
    "minecraft:chicken",
    "minecraft:wolf",
];

/// The look of a kind in a variant (`server::variant`: "cold", "warm", a wolf's coat): the
/// cold and warm farm animals have their own models, the wolves their own coats.
pub fn look_variant(kind: &str, variant: &str) -> Option<Look> {
    let base = look(kind)?;
    let Look::Rigid { w, h, over, .. } = base else { return Some(base) };
    let r = |layer, texture| Some(Look::Rigid { layer, texture, w, h, over });
    match (kind, variant) {
        ("minecraft:cow", "cold") => r("minecraft:cold_cow#main", "entity/cow/cow_cold"),
        ("minecraft:cow", "warm") => r("minecraft:warm_cow#main", "entity/cow/cow_warm"),
        ("minecraft:pig", "cold") => r("minecraft:cold_pig#main", "entity/pig/pig_cold"),
        ("minecraft:pig", "warm") => r("minecraft:pig#main", "entity/pig/pig_warm"),
        ("minecraft:chicken", "cold") => r("minecraft:cold_chicken#main", "entity/chicken/chicken_cold"),
        ("minecraft:chicken", "warm") => r("minecraft:chicken#main", "entity/chicken/chicken_warm"),
        ("minecraft:wolf", "ashen") => r("minecraft:wolf#main", "entity/wolf/wolf_ashen"),
        ("minecraft:wolf", "black") => r("minecraft:wolf#main", "entity/wolf/wolf_black"),
        ("minecraft:wolf", "chestnut") => r("minecraft:wolf#main", "entity/wolf/wolf_chestnut"),
        ("minecraft:wolf", "rusty") => r("minecraft:wolf#main", "entity/wolf/wolf_rusty"),
        ("minecraft:wolf", "snowy") => r("minecraft:wolf#main", "entity/wolf/wolf_snowy"),
        ("minecraft:wolf", "spotted") => r("minecraft:wolf#main", "entity/wolf/wolf_spotted"),
        ("minecraft:wolf", "striped") => r("minecraft:wolf#main", "entity/wolf/wolf_striped"),
        ("minecraft:wolf", "woods") => r("minecraft:wolf#main", "entity/wolf/wolf_woods"),
        _ => Some(base),
    }
}

/// The look of an entity kind, if it has one.
pub fn look(kind: &str) -> Option<Look> {
    use Look::*;
    let h = |layer, texture, size| Some(Humanoid { layer, texture, size });
    let r = |layer, texture, w, h| Some(Rigid { layer, texture, w, h, over: None });
    if kind == "minecraft:player" {
        return Some(Player { size: f64::from(injury::render::PLAYER_SCALE) });
    }
    if let Some(f) = crate::combat::moves::Family::of(kind).filter(|f| !f.beast()) {
        return Some(Humanoid { layer: f.layer(false), texture: f.texture(), size: f.render_scale() });
    }
    match kind {
        "minecraft:skeleton" => h("minecraft:skeleton#main", "entity/skeleton/skeleton", 1.0),
        "minecraft:stray" => h("minecraft:stray#main", "entity/skeleton/stray", 1.0),
        "minecraft:bogged" => h("minecraft:bogged#main", "entity/skeleton/bogged", 1.0),
        "minecraft:wither_skeleton" => h("minecraft:wither_skeleton#main", "entity/skeleton/wither_skeleton", 1.2),
        "minecraft:villager" => h("minecraft:villager#main", "entity/villager/villager", 0.9375),
        "minecraft:wandering_trader" => h("minecraft:wandering_trader#main", "entity/wandering_trader/wandering_trader", 0.9375),
        "minecraft:pillager" => h("minecraft:pillager#main", "entity/illager/pillager", 0.9375),
        "minecraft:vindicator" => h("minecraft:vindicator#main", "entity/illager/vindicator", 0.9375),
        "minecraft:evoker" => h("minecraft:evoker#main", "entity/illager/evoker", 0.9375),
        "minecraft:witch" => h("minecraft:witch#main", "entity/witch/witch", 0.9375),
        "minecraft:piglin" => h("minecraft:piglin#main", "entity/piglin/piglin", 1.0),
        "minecraft:piglin_brute" => h("minecraft:piglin_brute#main", "entity/piglin/piglin_brute", 1.0),
        "minecraft:zombified_piglin" => h("minecraft:zombified_piglin#main", "entity/piglin/zombified_piglin", 1.0),
        "minecraft:creeper" => r("minecraft:creeper#main", "entity/creeper/creeper", 0.6, 1.7),
        "minecraft:spider" => r("minecraft:spider#main", "entity/spider/spider", 1.4, 0.9),
        "minecraft:cave_spider" => r("minecraft:cave_spider#main", "entity/spider/cave_spider", 0.7, 0.5),
        "minecraft:enderman" => r("minecraft:enderman#main", "entity/enderman/enderman", 0.6, 2.9),
        "minecraft:iron_golem" => r("minecraft:iron_golem#main", "entity/iron_golem/iron_golem", 1.4, 2.7),
        "minecraft:cow" => r("minecraft:cow#main", "entity/cow/cow_temperate", 0.9, 1.4),
        "minecraft:pig" => r("minecraft:pig#main", "entity/pig/pig_temperate", 0.9, 0.9),
        "minecraft:sheep" => Some(Rigid {
            layer: "minecraft:sheep#main",
            texture: "entity/sheep/sheep",
            w: 0.9,
            h: 1.3,
            // White, and never shorn: a client can't read either.
            over: Some(("minecraft:sheep#wool", "entity/sheep/sheep_wool")),
        }),
        "minecraft:chicken" => r("minecraft:chicken#main", "entity/chicken/chicken_temperate", 0.4, 0.7),
        "minecraft:wolf" => r("minecraft:wolf#main", "entity/wolf/wolf", 0.6, 0.85),
        _ => None,
    }
}

// ---- baked models ---------------------------------------------------------------------------------

/// A humanoid model split for the rig: the head and body at their pivots, the arms and legs
/// flattened and cut at their joints so they bend smoothly.
#[derive(Clone)]
struct Split {
    head: ModelPart,
    body: ModelPart,
    arms: Option<[Vec<ModelPolygon>; 2]>,
    /// A villager's or witch's crossed arms, drawn on the torso at their own pose.
    folded: Option<ModelPart>,
    legs: [Vec<ModelPolygon>; 2],
}

enum Baked {
    Split(Split),
    Whole(ModelPart),
}

fn cache() -> MutexGuard<'static, HashMap<String, Option<Baked>>> {
    static M: OnceLock<Mutex<HashMap<String, Option<Baked>>>> = OnceLock::new();
    M.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Forget the baked models (resource reload).
pub fn reload() {
    cache().clear();
    client::client().failed.clear();
}

fn rot_zyx(p: &PartPose, v: [f32; 3]) -> [f32; 3] {
    let (sx, cx) = p.x_rot.sin_cos();
    let (sy, cy) = p.y_rot.sin_cos();
    let (sz, cz) = p.z_rot.sin_cos();
    let [x, y, z] = v;
    // Rx, then Ry, then Rz (vanilla's `rotationZYX`).
    let (y, z) = (y * cx - z * sx, y * sx + z * cx);
    let (x, z) = (x * cy + z * sy, -x * sy + z * cy);
    let (x, y) = (x * cz - y * sz, x * sz + y * cz);
    [x, y, z]
}

/// A part's own faces and its children's, all in the part's frame.
pub(crate) fn flatten(p: &ModelPart) -> Vec<ModelPolygon> {
    let mut out = p.polygons.clone();
    for (_, child) in p.children() {
        let pose = child.initial_pose();
        for mut poly in flatten(child) {
            for v in &mut poly.vertices {
                let s = [v.pos[0] * pose.x_scale, v.pos[1] * pose.y_scale, v.pos[2] * pose.z_scale];
                let r = rot_zyx(&pose, s);
                v.pos = [r[0] + pose.x, r[1] + pose.y, r[2] + pose.z];
            }
            poly.normal = rot_zyx(&pose, poly.normal);
            out.push(poly);
        }
    }
    out
}

fn at_origin(p: &ModelPart) -> ModelPart {
    let mut p = p.clone();
    p.load_pose(PartPose::ZERO);
    p.set_initial_pose(PartPose::ZERO);
    p
}

fn split(root: &ModelPart) -> Option<Split> {
    let limb = |name: &str, joint: f32| -> Option<Vec<ModelPolygon>> {
        let p = root.get_child(name)?;
        let lines = injury::bodymesh::bend_lines(joint);
        Some(injury::bodymesh::cut(&flatten(p), &injury::bodymesh::Cut { split_y: &lines, ..Default::default() }))
    };
    let arms = match (limb("right_arm", ELBOW), limb("left_arm", ELBOW)) {
        (Some(r), Some(l)) => Some([r, l]),
        _ => None,
    };
    let folded = if arms.is_none() { root.get_child("arms").cloned() } else { None };
    Some(Split {
        head: at_origin(root.get_child("head")?),
        body: at_origin(root.get_child("body")?),
        arms,
        folded,
        legs: [limb("right_leg", KNEE)?, limb("left_leg", KNEE)?],
    })
}

fn with_baked<T>(host: &dyn ClientHost, layer: &str, whole: bool, f: impl FnOnce(&Baked) -> T) -> Option<T> {
    let mut c = cache();
    let b = c.entry(layer.to_string()).or_insert_with(|| {
        let root = host.bake_layer(layer)?;
        if whole { Some(Baked::Whole(root)) } else { split(&root).map(Baked::Split) }
    });
    b.as_ref().map(f)
}

// ---- diagnostics --------------------------------------------------------------------------------

#[derive(Default)]
struct Stats {
    drawn: u64,
    failed: u64,
    last_failed: String,
    gear_seen: u64,
}

fn stats_mut() -> MutexGuard<'static, Stats> {
    static S: OnceLock<Mutex<Stats>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// For `/injury diagnostics`: ragdoll armour drawn and failed.
pub fn stats() -> String {
    let s = stats_mut();
    let failed = if s.last_failed.is_empty() { String::new() } else { format!(", last failed {}", s.last_failed) };
    format!("Ragdoll gear: {} bodies with gear drawn, {} armour pieces drawn, {} failed{failed}", s.gear_seen, s.drawn, s.failed)
}

// ---- frames ---------------------------------------------------------------------------------------

fn f3(v: V3) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// `v` with its part along `axis` taken out, normalised (or `fallback`).
fn ortho(v: V3, axis: V3, fallback: V3) -> V3 {
    let o = sub(v, scale(axis, dot(v, axis)));
    if len(o) < 1e-6 { fallback } else { norm(o) }
}

fn unit(v: V3, fallback: V3) -> V3 {
    if len(v) < 1e-9 { fallback } else { norm(v) }
}

/// The rotation taking the columns of the identity to `cols`, as an axis and degrees.
pub fn axis_angle(cols: [V3; 3]) -> (V3, f64) {
    let m = |r: usize, c: usize| cols[c][r];
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let (w, x, y, z);
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        w = 0.25 * s;
        x = (m(2, 1) - m(1, 2)) / s;
        y = (m(0, 2) - m(2, 0)) / s;
        z = (m(1, 0) - m(0, 1)) / s;
    } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
        let s = (1.0 + m(0, 0) - m(1, 1) - m(2, 2)).max(1e-12).sqrt() * 2.0;
        w = (m(2, 1) - m(1, 2)) / s;
        x = 0.25 * s;
        y = (m(0, 1) + m(1, 0)) / s;
        z = (m(0, 2) + m(2, 0)) / s;
    } else if m(1, 1) > m(2, 2) {
        let s = (1.0 + m(1, 1) - m(0, 0) - m(2, 2)).max(1e-12).sqrt() * 2.0;
        w = (m(0, 2) - m(2, 0)) / s;
        x = (m(0, 1) + m(1, 0)) / s;
        y = 0.25 * s;
        z = (m(1, 2) + m(2, 1)) / s;
    } else {
        let s = (1.0 + m(2, 2) - m(0, 0) - m(1, 1)).max(1e-12).sqrt() * 2.0;
        w = (m(1, 0) - m(0, 1)) / s;
        x = (m(0, 2) + m(2, 0)) / s;
        y = (m(1, 2) + m(2, 1)) / s;
        z = 0.25 * s;
    }
    let v = [x, y, z];
    let l = len(v);
    if l < 1e-9 {
        return ([0.0, 1.0, 0.0], 0.0);
    }
    (scale(v, 1.0 / l), 2.0 * l.atan2(w).to_degrees())
}

/// Move the draw to `at`, turned so the model's x, y (down) and z (back) lie along `cols`.
fn place(draw: &mut dyn BlockEntityDrawContext, at: V3, cols: [V3; 3], size: f64) {
    draw.translate(f3(at));
    let (axis, deg) = axis_angle(cols);
    if deg.abs() > 1e-3 && deg.is_finite() {
        draw.rotate_about(f3(axis), deg as f32, [0.0; 3]);
    }
    draw.scale([size as f32; 3]);
}

/// A limb from `a` through the joint `b` to `c`: its frame (left, down the upper bone, back)
/// and the bend at `b` about its left axis, kept on the body's `side`.
pub fn limb_frame(a: V3, b: V3, c: V3, side: V3) -> ([V3; 3], f64) {
    let u = unit(sub(b, a), [0.0, -1.0, 0.0]);
    let l = unit(sub(c, b), u);
    let n = cross(u, l);
    let mut left = if len(n) > 0.08 { norm(n) } else { ortho(side, u, [1.0, 0.0, 0.0]) };
    if dot(left, side) < 0.0 {
        left = scale(left, -1.0);
    }
    let back = cross(left, u);
    (([left, u, back]), dot(l, back).atan2(dot(l, u)))
}

/// A rigid part hanging from `top` towards `bottom` (down), its left kept on `side`.
fn rigid_frame(top: V3, bottom: V3, side: V3) -> [V3; 3] {
    let d = unit(sub(bottom, top), [0.0, -1.0, 0.0]);
    let left = ortho(side, d, [1.0, 0.0, 0.0]);
    [left, d, cross(left, d)]
}

// ---- drawing --------------------------------------------------------------------------------------

/// A downed body this client draws itself: draw it, and cancel vanilla's. Also a corpse shell
/// (its death ragdoll), and a mob dying (its corpse draws it instead of vanilla's tip-over).
pub fn living_pre(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) -> bool {
    let m = e.entity;
    if let Some(tag) = m.custom_name.and_then(super::server::CorpseTag::parse) {
        draw_corpse(host, e, &tag);
        return true;
    }
    if m.baby {
        return false;
    }
    // A dying mob, or player (whose body the server lays as a corpse or grave): the corpse draws
    // it instead of vanilla's tip-over.
    if m.death_time > 0 && look(m.kind).is_some() && !client::client().failed.contains(m.kind) {
        return true;
    }
    let (rag, state, local) = {
        let c = client::client();
        let (Some(r), Some(s)) = (c.rags.get(&m.id), c.downed.get(&m.id)) else { return false };
        if c.failed.contains(m.kind) {
            return false;
        }
        (r.clone(), s.clone(), c.local == Some(m.id))
    };
    let partial = f64::from(m.partial);
    let now = host.clock().map(|c| c.game_time);
    let origin = rag.origin(partial);
    let mut joints = rag.joints(partial);
    // The get-up: the body blends back to standing where its entity is.
    let t = client::rise(&state, now, m.partial);
    if t > 0.0 {
        let k = t * t * (3.0 - 2.0 * t);
        let yaw = f64::from(m.body_yaw);
        let stand = match rag.look {
            Look::Rigid { w, h, .. } => rig::rigid_box(origin, rag.yaw, w, h),
            _ => rig::humanoid(origin, yaw, rag.size),
        };
        for (j, s) in joints.iter_mut().zip(&stand.points) {
            *j = add(*j, scale(sub(s.pos, *j), k));
        }
    }
    let rel: Vec<V3> = joints.iter().map(|j| sub(*j, origin)).collect();
    let tint = if m.hurt_time > 0 { 0xFF_8080 } else { WHITE };
    let draw = &mut *e.draw;
    draw.push();
    // From the body's turn back to the world's axes, at the feet.
    draw.rotate_about([0.0, 1.0, 0.0], m.body_yaw, [0.0; 3]);
    let ok = match rag.look {
        Look::Player { .. } => draw_player(host, draw, m.id, local, &rel, &rag, &state.gear),
        Look::Humanoid { layer, texture, .. } => {
            let ok = with_baked(host, layer, false, |b| match b {
                Baked::Split(s) => draw_rig(draw, s, &rel, rag.size, texture, tint, None, true),
                Baked::Whole(_) => false,
            })
            .unwrap_or(false);
            if ok {
                draw_gear(host, draw, layer, &state.gear, &rel, rag.size, None, m.id);
            }
            ok
        }
        Look::Rigid { layer, texture, over, .. } => draw_rigid(host, draw, layer, texture, over, &rel, tint),
    };
    draw.pop();
    if !ok && !matches!(rag.look, Look::Player { .. }) {
        // Not this client's to draw: vanilla from the next frame.
        client::client().failed.insert(m.kind.to_string());
    }
    true
}

fn draw_corpse(host: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>, tag: &super::server::CorpseTag) {
    let m = e.entity;
    if client::client().failed.contains(&tag.kind) {
        return;
    }
    let Some(feet) = host.entity(m.id).and_then(|en| en.position(host)) else { return };
    let now = host.clock().map_or(tag.died, |c| c.game_time);
    let Some(rag) = client::corpse(m.id, tag, feet, now) else { return };
    let partial = f64::from(m.partial);
    // It sinks into the ground over its last moments (a grave only once it's emptied).
    let age = (now - tag.died) as f64 + partial;
    let sink = if tag.holds() {
        0.0
    } else {
        ((age - (super::server::CORPSE_TICKS - super::server::SINK) as f64) / super::server::SINK as f64).clamp(0.0, 1.0)
    };
    let depth = sink * sink * 0.9 * rag.size.max(0.6);
    let rel: Vec<V3> = rag.joints(partial).iter().map(|j| sub(*j, add(feet, [0.0, depth, 0.0]))).collect();
    let draw = &mut *e.draw;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], m.body_yaw, [0.0; 3]);
    let ok = match rag.look {
        Look::Humanoid { layer, texture, .. } => {
            let ok = with_baked(host, layer, false, |b| match b {
                Baked::Split(s) => draw_rig(draw, s, &rel, rag.size, texture, WHITE, None, true),
                Baked::Whole(_) => false,
            })
            .unwrap_or(false);
            if ok {
                draw_gear(host, draw, layer, &gear::decode(&tag.gear), &rel, rag.size, None, m.id);
            }
            ok
        }
        Look::Rigid { layer, texture, over, .. } => draw_rigid(host, draw, layer, texture, over, &rel, WHITE),
        Look::Player { .. } => {
            // A player's body, in their skin (as drawn on them if in view, else downloaded).
            let sprite = injury::render::owner_skin(host, tag.owner, &tag.hash);
            let layer = if tag.slim { "minecraft:player_slim#main" } else { "minecraft:player#main" };
            let owner = Owner { host, id: m.id, local: false, look: injury::render::Look::default(), slim: tag.slim };
            let ok = with_baked(host, layer, false, |b| match b {
                Baked::Split(s) => draw_rig(draw, s, &rel, rag.size, &sprite, WHITE, Some(&owner), true),
                Baked::Whole(_) => false,
            })
            .unwrap_or(false);
            if ok {
                draw_gear(host, draw, layer, &gear::decode(&tag.gear), &rel, rag.size, Some(&owner), m.id);
            }
            ok
        }
    };
    draw.pop();
    // (A player's body failing doesn't stop downed players drawing as ragdolls.)
    if !ok && tag.kind != "minecraft:player" {
        client::client().failed.insert(tag.kind.clone());
    }
}

/// Whether `entity` is drawn as a ragdoll (its vanilla post-draw extras are skipped too).
pub fn drawn(entity: u32) -> bool {
    let c = client::client();
    c.rags.contains_key(&entity) && c.downed.contains_key(&entity)
}

/// Who a player part belongs to, for its wounds.
struct Owner<'a> {
    host: &'a dyn ClientHost,
    id: u32,
    local: bool,
    look: injury::render::Look,
    slim: bool,
}

fn draw_player(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, id: u32, local: bool, rel: &[V3], rag: &Rag, worn: &[Gear]) -> bool {
    draw_live_player(host, draw, id, local, rel, rag.size, worn)
}

/// A player's body from its joints (relative to the feet, in the world's axes; the draw already
/// turned back to them): skin, wounds, stumps and sockets, armour and held items. The ragdoll
/// draws a downed player through it, the combat renderer a player mid-move (pass 3).
pub(crate) fn draw_live_player(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, id: u32, local: bool, rel: &[V3], size: f64, worn: &[Gear]) -> bool {
    let look = injury::render::look_of(id).unwrap_or_default();
    let (sprite, slim) = injury::render::skin_sprite(host, id, local, &look.skin);
    let layer = if slim { "minecraft:player_slim#main" } else { "minecraft:player#main" };
    let owner = Owner { host, id, local, look, slim };
    let ok = with_baked(host, layer, false, |b| match b {
        Baked::Split(s) => draw_rig(draw, s, rel, size, &sprite, WHITE, Some(&owner), true),
        Baked::Whole(_) => false,
    })
    .unwrap_or(false);
    draw_gear(host, draw, layer, worn, rel, size, Some(&owner), id);
    ok
}

/// The armour a body wears, each piece from its kind's own armour layer split as its body is,
/// and what it holds, in its hands. Missing parts carry none.
#[allow(clippy::too_many_arguments)]
fn draw_gear(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, layer: &str, worn: &[Gear], j: &[V3], size: f64, owner: Option<&Owner<'_>>, seed: u32) {
    if worn.len() < gear::SLOTS {
        return;
    }
    stats_mut().gear_seen += 1;
    let Some(base) = layer.strip_suffix("#main") else { return };
    for (slot, part) in [(gear::FEET, "boots"), (gear::LEGS, "leggings"), (gear::CHEST, "chestplate"), (gear::HEAD, "helmet")] {
        let g = &worn[slot];
        let Some((asset, _)) = gear::armour(&g.item) else { continue };
        if slot == gear::HEAD && owner.is_some_and(|o| o.look.beheaded) {
            continue;
        }
        let armour_layer = format!("{base}#{part}");
        let leggings = slot == gear::LEGS;
        let leather = asset.ends_with(":leather");
        let tint = if leather { if g.dye >= 0 { g.dye as u32 } else { gear::LEATHER } } else { WHITE };
        draw.set_glint(g.foil);
        let drawn = with_baked(host, &armour_layer, false, |b| {
            let Baked::Split(s) = b else { return Err("not split".to_string()) };
            // The first name the draw knows.
            let mut layer = |overlay: bool, tint: u32| -> Result<(), String> {
                let names = gear::armour_textures(&asset, leggings, overlay);
                if names.iter().any(|t| draw_rig(draw, s, j, size, t, tint, owner, false)) { Ok(()) } else { Err(names.join(" / ")) }
            };
            layer(false, tint)?;
            if leather {
                layer(true, WHITE)?;
            }
            Ok(())
        })
        .unwrap_or_else(|| Err(format!("no layer {armour_layer}")));
        draw.set_glint(false);
        let mut st = stats_mut();
        match drawn {
            Ok(()) => st.drawn += 1,
            Err(why) => {
                st.failed += 1;
                st.last_failed = format!("{} ({why})", g.item);
            }
        }
    }
    // Held items, in the bent hands (as `ItemInHandLayer` holds them).
    use injury::body::Region;
    let side = unit(add(sub(j[rig::L_SHOULDER], j[rig::R_SHOULDER]), sub(j[rig::L_HIP], j[rig::R_HIP])), [1.0, 0.0, 0.0]);
    let hands = [
        (gear::MAIN, rig::R_SHOULDER, rig::R_ELBOW, rig::R_HAND, Region::RightForearm, ItemDisplayContext::ThirdPersonRightHand, 1.0f32),
        (gear::OFF, rig::L_SHOULDER, rig::L_ELBOW, rig::L_HAND, Region::LeftForearm, ItemDisplayContext::ThirdPersonLeftHand, -1.0),
    ];
    for (slot, a, b, c, forearm, display, x) in hands {
        let g = &worn[slot];
        if g.is_empty() || owner.is_some_and(|o| o.look.missing(forearm)) {
            continue;
        }
        let Some(stack) = held_stack(host, g) else { continue };
        let (cols, bend) = limb_frame(j[a], j[b], j[c], side);
        draw.push();
        place(draw, j[a], cols, size);
        draw.rotate_about([1.0, 0.0, 0.0], bend.to_degrees() as f32, [0.0, ELBOW / 16.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.translate([x / 16.0, 0.125, -0.625]);
        draw.item(&stack, display, None, seed as i32);
        draw.pop();
    }
}

/// A held item's stack, rebuilt from its id (with its glint).
fn held_stack(host: &dyn ClientHost, g: &Gear) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(&g.item).ok()?)?;
    let mut stack = ItemStack::of(key);
    if g.foil {
        let mut patch = Compound::new();
        patch.insert("minecraft:enchantment_glint_override".into(), Tag::Byte(1));
        let _ = stack.apply_components(&patch);
    }
    Some(stack)
}

fn part(polys: Vec<ModelPolygon>) -> ModelPart {
    ModelPart::new(polys, Vec::new(), PartPose::ZERO)
}

/// The six parts between their joints. With an `owner` (a player), missing parts are left out;
/// drawing the body itself (`body`, not a layer of armour over it), a part with wounds is drawn by
/// the injury visuals, a lost forearm or shin leaves its stump and cut face, and a lost limb or
/// head its opening in the torso.
#[allow(clippy::too_many_arguments)]
fn draw_rig(draw: &mut dyn BlockEntityDrawContext, s: &Split, j: &[V3], size: f64, texture: &str, tint: u32, owner: Option<&Owner<'_>>, body: bool) -> bool {
    use injury::body::Region;
    let side = unit(add(sub(j[rig::L_SHOULDER], j[rig::R_SHOULDER]), sub(j[rig::L_HIP], j[rig::R_HIP])), [1.0, 0.0, 0.0]);
    let mut ok = true;
    let mut skin = |draw: &mut dyn BlockEntityDrawContext, p: &ModelPart| {
        if !draw.model_part(p, texture, tint) {
            if !body {
                ok = false;
            } else if owner.is_some() {
                draw.model_part(p, FALLBACK_SKIN, tint);
            } else {
                ok = false;
            }
        }
    };
    let missing = |r: Region| owner.is_some_and(|o| o.look.missing(r));
    // The injury visuals draw a wounded part in its place.
    let wounded = |draw: &mut dyn BlockEntityDrawContext, index: usize, bend: f64| -> bool {
        body && owner.is_some_and(|o| injury::visuals::ragdoll_part(o.host, draw, o.id, o.local, index, bend as f32))
    };
    // Stumps and openings: the body's own, never its armour's.
    let cuts = owner.filter(|_| body);
    let open = |r: Region| cuts.is_some_and(|o| o.look.open & injury::body::bit(r) != 0);

    // Head and torso, rigid, both from the neck.
    let torso = rigid_frame(j[rig::NECK], j[rig::PELVIS], side);
    if !owner.is_some_and(|o| o.look.beheaded) {
        draw.push();
        place(draw, j[rig::NECK], rigid_frame(j[rig::HEAD], j[rig::NECK], side), size);
        if !wounded(draw, 0, 0.0) {
            skin(draw, &s.head);
        }
        draw.pop();
    }
    draw.push();
    place(draw, j[rig::NECK], torso, size);
    if !wounded(draw, 1, 0.0) {
        skin(draw, &s.body);
    }
    if let Some(f) = &s.folded {
        skin(draw, f);
    }
    if let Some(o) = cuts {
        for upper in [Region::RightUpperArm, Region::LeftUpperArm, Region::RightThigh, Region::LeftThigh] {
            if o.look.missing(upper) {
                injury::render::ragdoll_socket(draw, upper, open(upper));
            }
        }
        if o.look.beheaded {
            injury::render::ragdoll_neck(draw);
        }
    }
    draw.pop();

    // Arms and legs, bent at the elbow and knee.
    let limbs = [
        (2, rig::R_SHOULDER, rig::R_ELBOW, rig::R_HAND, ELBOW, Region::RightUpperArm, Region::RightForearm),
        (3, rig::L_SHOULDER, rig::L_ELBOW, rig::L_HAND, ELBOW, Region::LeftUpperArm, Region::LeftForearm),
        (4, rig::R_HIP, rig::R_KNEE, rig::R_FOOT, KNEE, Region::RightThigh, Region::RightShin),
        (5, rig::L_HIP, rig::L_KNEE, rig::L_FOOT, KNEE, Region::LeftThigh, Region::LeftShin),
    ];
    for (index, a, b, c, joint, upper, lower) in limbs {
        let polys = match index {
            2 | 3 => match &s.arms {
                Some(arms) => &arms[index - 2],
                None => continue,
            },
            _ => &s.legs[index - 4],
        };
        if missing(upper) {
            continue;
        }
        let (cols, bend) = limb_frame(j[a], j[b], j[c], side);
        draw.push();
        place(draw, j[a], cols, size);
        if missing(lower) && let Some(o) = cuts {
            // The stump, with its cut face.
            injury::render::ragdoll_stump(draw, lower, o.slim, open(lower), texture);
        } else if missing(lower) {
            // Only the upper half lies there.
            let upper_half: Vec<ModelPolygon> =
                polys.iter().filter(|p| p.vertices.iter().all(|v| v.pos[1] <= joint + 0.01)).cloned().collect();
            skin(draw, &part(upper_half));
        } else if !wounded(draw, index, bend) {
            let mut polys = polys.clone();
            injury::bodymesh::bend(&mut polys, joint, bend as f32);
            skin(draw, &part(polys));
        }
        draw.pop();
    }
    ok
}

/// A rigid body and its outer layer, if it has one.
fn draw_rigid(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, layer: &str, texture: &str, over: Option<(&str, &str)>, j: &[V3], tint: u32) -> bool {
    let ok = with_baked(host, layer, true, |b| match b {
        Baked::Whole(root) => draw_box(draw, root, j, texture, tint),
        Baked::Split(_) => false,
    })
    .unwrap_or(false);
    if let (true, Some((layer, texture))) = (ok, over) {
        with_baked(host, layer, true, |b| {
            if let Baked::Whole(root) = b {
                draw_box(draw, root, j, texture, tint);
            }
        });
    }
    ok
}

/// A rigid box's model: the whole vanilla model, standing in the box as it stood in its hit box.
fn draw_box(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, j: &[V3], texture: &str, tint: u32) -> bool {
    if j.len() < 8 {
        return false;
    }
    let left = unit(sub(j[1], j[0]), [1.0, 0.0, 0.0]);
    let up = ortho(sub(j[2], j[0]), left, [0.0, 1.0, 0.0]);
    let fwd = cross(left, up);
    let bottom = scale(add(add(j[0], j[1]), add(j[4], j[5])), 0.25);
    draw.push();
    place(draw, bottom, [left, scale(up, -1.0), scale(fwd, -1.0)], 1.0);
    // Its feet 24 texels down the model, as vanilla draws it.
    draw.translate([0.0, -1.501, 0.0]);
    let ok = draw.model_part(root, texture, tint);
    draw.pop();
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotate(axis: V3, deg: f64, v: V3) -> V3 {
        // Rodrigues.
        let (s, c) = deg.to_radians().sin_cos();
        let k = norm(axis);
        add(add(scale(v, c), scale(cross(k, v), s)), scale(k, dot(k, v) * (1.0 - c)))
    }

    #[test]
    fn axis_angle_rebuilds_the_frame() {
        let cases: [[V3; 3]; 3] = [
            [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
            // Lying on its back, feet south: left east, down along +z, back down.
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
        ];
        for cols in cases {
            let (axis, deg) = axis_angle(cols);
            for (i, e) in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].into_iter().enumerate() {
                let got = rotate(axis, deg, e);
                assert!(len(sub(got, cols[i])) < 1e-6, "{cols:?}: column {i} {got:?}");
            }
        }
    }

    #[test]
    fn a_straight_standing_arm_has_the_vanilla_frame() {
        let (cols, bend) = limb_frame([0.0, 1.4, 0.0], [0.0, 1.1, 0.0], [0.0, 0.8, 0.0], [1.0, 0.0, 0.0]);
        assert!(len(sub(cols[0], [1.0, 0.0, 0.0])) < 1e-9);
        assert!(len(sub(cols[1], [0.0, -1.0, 0.0])) < 1e-9);
        // Facing south (+z), its back is north.
        assert!(len(sub(cols[2], [0.0, 0.0, -1.0])) < 1e-9);
        assert!(bend.abs() < 1e-9);
    }

    #[test]
    fn a_bent_elbow_bends_the_forearm_where_it_points() {
        // The forearm swings forward (south, +z): the model's back is -z, so the bend is negative.
        let (cols, bend) = limb_frame([0.0, 1.4, 0.0], [0.0, 1.1, 0.0], [0.0, 1.1, 0.3], [1.0, 0.0, 0.0]);
        assert!((bend + std::f64::consts::FRAC_PI_2).abs() < 1e-6, "{bend}");
        // The bent forearm's direction, rebuilt in the frame (bodymesh::bend sends +y towards +z).
        let local = [0.0, bend.cos(), bend.sin()];
        let world = add(add(scale(cols[0], local[0]), scale(cols[1], local[1])), scale(cols[2], local[2]));
        assert!(len(sub(world, [0.0, 0.0, 1.0])) < 1e-6, "{world:?}");
    }

    #[test]
    fn every_listed_humanoid_has_a_look() {
        for k in ["minecraft:player", "minecraft:zombie", "minecraft:husk", "minecraft:skeleton", "minecraft:villager", "minecraft:pillager", "minecraft:piglin", "minecraft:witch"] {
            assert!(matches!(look(k), Some(Look::Humanoid { .. } | Look::Player { .. })), "{k}");
        }
        assert!(matches!(look("minecraft:creeper"), Some(Look::Rigid { .. })));
        assert!(look("minecraft:ender_dragon").is_none());
        for k in KINDS {
            assert!(look(k).is_some(), "{k}");
        }
    }

    #[test]
    fn variants_pick_their_own_model_and_coat() {
        let tex = |k, v| match look_variant(k, v) {
            Some(Look::Rigid { layer, texture, .. }) => (layer, texture),
            other => panic!("{other:?}"),
        };
        assert_eq!(tex("minecraft:cow", "cold"), ("minecraft:cold_cow#main", "entity/cow/cow_cold"));
        assert_eq!(tex("minecraft:cow", ""), ("minecraft:cow#main", "entity/cow/cow_temperate"));
        assert_eq!(tex("minecraft:wolf", "black").1, "entity/wolf/wolf_black");
        assert_eq!(tex("minecraft:wolf", "pale").1, "entity/wolf/wolf");
    }
}
