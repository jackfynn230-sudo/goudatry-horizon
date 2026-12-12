//! Client side of being down (`docs/PHASE3.md`): who is down near us (from the server), the
//! ragdoll each of them is drawn as (stepped here, drawn in `draw.rs`), and, for the local
//! player, the input lock, the 4-key escape, its HUD, the medical blackout and eyelid wake, and
//! the first-person camera on the ragdoll's head.

use super::draw::{self, Look};
use super::push;
use super::knock::GET_UP;
use super::net::{self, EscapeKey, KnockState};
use super::rig;
use super::server::CorpseTag;
use super::verlet::{Body, Solid};
use crate::math::*;
use mod_api::{BlockFace, CameraPoseEvent, CameraType, ClientHost, ClipBlock, ClipFluid, DrawContext, Host, LevelRef, MovementInputEvent};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Bodies farther than this from the camera get no ragdoll (vanilla draws them).
const RAG_RANGE: f64 = 64.0;
/// Client ticks without news before a body is forgotten (the server resends every 40).
const FORGET: i64 = 130;
/// The medical blackout: ticks to close, how dark, the breathing.
const BLACK_CLOSE: f64 = 16.0;
const BLACK_DEPTH: f64 = 0.80;
const BLACK_BREATH: f64 = 0.05;
/// The eyelid wake.
const WAKE: i64 = 60;
/// How long the escape's green or red flash lasts (client ticks).
const FLASH: i64 = 7;

/// A body's ragdoll as this client steps it.
#[derive(Clone, Debug)]
pub struct Rag {
    pub body: Body,
    /// Its points last tick, for drawing between ticks.
    pub prev: Vec<V3>,
    pub look: Look,
    /// A full limb rig (players and humanoid mobs), or a rigid box.
    pub humanoid: bool,
    /// The rig's size (1 is the vanilla model's height).
    pub size: f64,
    /// The entity's feet last tick and this one.
    pub feet: (V3, V3),
    /// The way it faced when it went down (degrees).
    pub yaw: f64,
}

impl Rag {
    /// Its points `partial` of the way from last tick to this one.
    pub fn joints(&self, partial: f64) -> Vec<V3> {
        self.body.points.iter().zip(&self.prev).map(|(p, q)| add(*q, scale(sub(p.pos, *q), partial))).collect()
    }
    pub fn origin(&self, partial: f64) -> V3 {
        add(self.feet.0, scale(sub(self.feet.1, self.feet.0), partial))
    }
}

#[derive(Default)]
pub struct Client {
    /// Bodies down near us, by entity id.
    pub downed: HashMap<u32, KnockState>,
    /// When each was last heard of (client ticks).
    heard: HashMap<u32, i64>,
    pub rags: HashMap<u32, Rag>,
    /// Ragdolls of bodies that just got up or died, kept a moment for a corpse to carry on.
    recent: HashMap<u32, (Rag, i64)>,
    /// Death ragdolls, by their corpse shell's id.
    pub corpses: HashMap<u32, (Rag, CorpseTag)>,
    /// Graves first seen long after they fell: settled before they're drawn again.
    pub settle: HashSet<u32>,
    pub tick: i64,
    pub local: Option<u32>,
    /// The frame's partial tick (from `render_frame_pre`).
    pub partial: f32,
    /// The escape: physical keys held (no repeats), the step we predict, the last flash.
    held: [bool; 4],
    predicted: Option<u8>,
    /// Right or wrong, when, and which key (0 W, 1 A, 2 S, 3 D).
    flash: Option<(bool, i64, u8)>,
    /// The key names forward/left/back/right are bound to, refreshed now and then.
    labels: [String; 4],
    labels_at: i64,
    /// The medical blackout: when it started (client tick), and when the wake began.
    black_from: Option<i64>,
    wake_from: Option<i64>,
    /// Mob kinds whose layer or texture this client lacks: left to vanilla.
    pub failed: HashSet<String>,
}

pub fn client() -> MutexGuard<'static, Client> {
    static C: OnceLock<Mutex<Client>> = OnceLock::new();
    C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn on_state(s: KnockState) {
    let mut c = client();
    let id = s.entity as u32;
    let tick = c.tick;
    if c.local == Some(id) {
        // The server's word replaces our guess.
        c.predicted = None;
    }
    if s.kind == net::UP {
        c.downed.remove(&id);
        c.heard.remove(&id);
    } else {
        c.downed.insert(id, s);
        c.heard.insert(id, tick);
    }
}

/// Whether this client knows `entity` is down (for its box, on a remote server).
pub fn lying(entity: u32) -> bool {
    client().downed.get(&entity).is_some_and(|s| s.rising < 0)
}

/// Whether the local player is down.
pub fn local_down() -> bool {
    let c = client();
    c.local.is_some_and(|id| c.downed.contains_key(&id))
}

pub fn set_partial(p: f32) {
    client().partial = p;
}

// ---- the world the client's ragdolls collide with ----------------------------------------------

pub struct World<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
}

fn face_normal(f: BlockFace) -> V3 {
    match f {
        BlockFace::Down => [0.0, -1.0, 0.0],
        BlockFace::North => [0.0, 0.0, -1.0],
        BlockFace::South => [0.0, 0.0, 1.0],
        BlockFace::West => [-1.0, 0.0, 0.0],
        BlockFace::East => [1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0],
    }
}

impl Solid for World<'_> {
    fn clip(&self, from: V3, to: V3) -> Option<(V3, V3)> {
        let h = self.level.clip(self.host, from, to, ClipBlock::Collider, ClipFluid::None)?;
        if h.miss {
            return None;
        }
        if h.inside {
            // Started inside a block: out of its top.
            return Some(([from[0], f64::from(h.block[1]) + 1.0, from[2]], [0.0, 1.0, 0.0]));
        }
        Some((h.location, face_normal(h.face)))
    }
}

// ---- the tick -----------------------------------------------------------------------------------

pub fn tick(host: &mut dyn ClientHost) {
    let host: &dyn ClientHost = &*host;
    let player = host.local_player();
    let mut c = client();
    c.tick += 1;
    let tick = c.tick;
    c.local = player.map(|p| p.entity().id());
    let Some(player) = player else {
        c.downed.clear();
        c.rags.clear();
        c.recent.clear();
        c.corpses.clear();
        c.heard.clear();
        c.black_from = None;
        c.wake_from = None;
        return;
    };
    let local = player.entity().id();

    // Forget bodies gone from view, or not heard of for a while (we left their range).
    let heard = c.heard.clone();
    c.downed.retain(|id, _| host.entity(*id).is_some() && heard.get(id).is_some_and(|&t| tick - t < FORGET));

    // The local medical knockout: the blackout's start, and the wake once it ends.
    let medical = c.downed.get(&local).is_some_and(|s| s.kind == net::MEDICAL && s.rising < 0);
    if medical {
        if c.black_from.is_none() {
            c.black_from = Some(tick);
        }
        c.wake_from = None;
    } else if c.black_from.take().is_some() {
        c.wake_from = Some(tick);
    }
    if c.wake_from.is_some_and(|w| tick - w > WAKE) {
        c.wake_from = None;
    }
    if c.labels_at == 0 || tick - c.labels_at > 100 {
        c.labels_at = tick;
        c.labels = key_labels(host);
    }

    // Ragdolls: one per body down near the camera.
    let cam = host.camera().map_or([0.0; 3], |cam| cam.position);
    let Some(level) = player.level(host) else { return };
    let world = World { host, level };
    let ids: Vec<u32> = c.downed.keys().copied().collect();
    let ended: Vec<u32> = c.rags.keys().copied().filter(|id| !ids.contains(id)).collect();
    for id in ended {
        if let Some(r) = c.rags.remove(&id) {
            c.recent.insert(id, (r, tick));
        }
    }
    c.recent.retain(|_, (_, at)| tick - *at < 40);
    // Who pushes whom: other ragdolls ease apart limb by limb, so their entities (and corpse
    // shells) don't push as boxes.
    let skip: HashSet<u32> = ids.iter().copied().chain(c.corpses.keys().copied()).collect();
    let limbs: Vec<(u32, Vec<(V3, f64)>)> = c
        .rags
        .iter()
        .map(|(id, r)| (*id, r.body.points.iter().map(|p| (p.pos, p.radius)).collect()))
        .chain(c.corpses.iter().map(|(id, (r, _))| (*id, r.body.points.iter().map(|p| (p.pos, p.radius)).collect())))
        .collect();
    let others_of = |me: u32| -> Vec<(V3, f64)> { limbs.iter().filter(|(o, _)| *o != me).flat_map(|(_, ps)| ps.iter().copied()).collect() };
    for id in ids {
        let Some(e) = host.entity(id) else { continue };
        let Some(feet) = e.position(host) else { continue };
        if len(sub(feet, cam)) > RAG_RANGE && id != local {
            c.rags.remove(&id);
            continue;
        }
        let Some(state) = c.downed.get(&id).cloned() else { continue };
        let kind = if !state.mob { "minecraft:player".to_string() } else { e.kind(host).map(|k| k.id(host)).unwrap_or_default() };
        if c.failed.contains(&kind) {
            continue;
        }
        let yaw = f64::from(e.rotation(host).map_or(0.0, |r| r[0]));
        let fresh = match c.rags.get(&id) {
            None => true,
            // A teleport: start again where it is.
            Some(r) => len(sub(feet, r.feet.1)) > 8.0,
        };
        if fresh {
            let Some(look) = draw::look_variant(&kind, &state.variant) else { continue };
            c.rags.insert(id, new_rag(look, feet, yaw, &state));
            continue;
        }
        let others = others_of(id);
        let Some(rag) = c.rags.get_mut(&id) else { continue };
        let pushers = push::pushers(host, world.level, rag.body.centre(), id, &skip);
        push::push(&mut rag.body, &pushers);
        push::separate(&mut rag.body, &others);
        follow(rag, feet, &world);
    }

    // Death ragdolls: loose, falling where they will, until their shell goes.
    c.corpses.retain(|id, _| host.entity(*id).is_some());
    let settle: Vec<u32> = c.settle.drain().collect();
    for shell in settle {
        if let Some((rag, _)) = c.corpses.get_mut(&shell) {
            rag.body.anchor = None;
            for _ in 0..SETTLE {
                rag.body.step(&world);
            }
            rag.prev = rag.body.points.iter().map(|p| p.pos).collect();
        }
    }
    for (shell, (rag, _)) in c.corpses.iter_mut() {
        rag.prev = rag.body.points.iter().map(|p| p.pos).collect();
        rag.body.anchor = None;
        // A corpse is kicked about by whoever walks through it.
        let pushers = push::pushers(host, world.level, rag.body.centre(), *shell, &skip);
        push::push(&mut rag.body, &pushers);
        push::separate(&mut rag.body, &others_of(*shell));
        rag.body.step(&world);
    }
}

/// Steps a grave first seen long after it fell takes to come to rest.
const SETTLE: usize = 100;
/// How far a player reaches to open a body.
const GRAVE_REACH: f64 = 4.5;

/// A right-click: if the local player looks at a body holding items, ask to open it. Every
/// point of the ragdoll is a ball the ray may hit, nearer than any block.
pub fn use_key(host: &mut dyn ClientHost) -> bool {
    let target = {
        let host: &dyn ClientHost = &*host;
        let Some(player) = host.local_player() else { return false };
        let e = player.entity();
        let (Some(eye), Some(dir), Some(level)) = (e.eye_position(host), e.view_vector(host), e.level(host)) else { return false };
        let c = client();
        let mut best: Option<(f64, u32)> = None;
        for (shell, (rag, tag)) in &c.corpses {
            if !tag.holds() {
                continue;
            }
            for p in &rag.body.points {
                let r = p.radius.max(0.12) + 0.12;
                let t = dot(sub(p.pos, eye), dir).clamp(0.0, GRAVE_REACH);
                let near = add(eye, scale(dir, t));
                if len(sub(p.pos, near)) <= r && best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((t, *shell));
                }
            }
        }
        let Some((t, shell)) = best else { return false };
        drop(c);
        let blocked = level.clip(host, eye, add(eye, scale(dir, t)), ClipBlock::Outline, ClipFluid::None).is_some_and(|h| !h.miss);
        if blocked {
            return false;
        }
        shell
    };
    if let Some(sync) = net::OPEN_GRAVE.get() {
        let _ = sync.send(host, &net::OpenGrave { shell: target as i32 });
    }
    true
}

/// One tick of a downed body's ragdoll, following its entity: vanilla physics moves it
/// (launches, slides, falls) and the body comes too, held loosely over it. The server steps
/// its own copy the same way, for where hits land.
pub fn follow(rag: &mut Rag, feet: V3, world: &World<'_>) {
    {
        let moved = sub(feet, rag.feet.1);
        rag.feet = (rag.feet.1, feet);
        rag.body.shift(moved);
        rag.prev = rag.body.points.iter().map(|p| p.pos).collect();
        if rag.humanoid {
            let at = add(feet, [0.0, 0.14 * rag.size, 0.0]);
            rig::anchor(&mut rag.body, rig::PELVIS, at, 0.08);
        } else {
            // The box's bottom centre drifts back over its entity.
            let p = &rag.body.points;
            let bottom = scale(add(add(p[0].pos, p[1].pos), add(p[4].pos, p[5].pos)), 0.25);
            let drift = sub(feet, bottom);
            rag.body.shift([drift[0] * 0.1, 0.0, drift[2] * 0.1]);
        }
        rag.body.step(world);
    }
}

/// The ragdoll for corpse shell `shell`, made on first sight: the dead mob's own if this client
/// had it down, else a fresh one falling from where it died.
pub fn corpse(shell: u32, tag: &CorpseTag, feet: V3, now: i64) -> Option<Rag> {
    let mut c = client();
    if let Some((r, _)) = c.corpses.get(&shell) {
        return Some(r.clone());
    }
    let rag = match c.recent.remove(&tag.entity).or_else(|| c.rags.remove(&tag.entity).map(|r| (r, 0))) {
        Some((mut r, _)) => {
            // Drawn from the shell now, which stands where the mob died.
            r.feet = (feet, feet);
            r
        }
        None => {
            let look = draw::look_variant(&tag.kind, &tag.variant)?;
            let s = KnockState {
                kick_x: tag.kick[0] as f32,
                kick_y: tag.kick[1] as f32,
                kick_z: tag.kick[2] as f32,
                seed: tag.seed as i32,
                ..KnockState::default()
            };
            let rag = new_rag(look, feet, f64::from(tag.yaw), &s);
            // A body that fell long ago (a grave come back into view) lies as it fell.
            if now - tag.died > 40 {
                c.settle.insert(shell);
            }
            rag
        }
    };
    c.corpses.insert(shell, (rag.clone(), tag.clone()));
    Some(rag)
}

pub fn new_rag(look: Look, feet: V3, yaw: f64, s: &KnockState) -> Rag {
    let kick = [f64::from(s.kick_x), f64::from(s.kick_y), f64::from(s.kick_z)];
    let mut rng = Rng::new(u64::from(s.seed as u32) ^ 0x9E37_79B9);
    let flat = len([kick[0], 0.0, kick[2]]);
    // Which way it falls: the kick, or (a faint, a concussion) a slump, mostly back or forward.
    let (fwd, _) = rig::facing(yaw);
    let (dir, speed) = if flat > 0.02 {
        (kick, 0.16 + flat.min(2.0) * 0.35)
    } else {
        let a = rng.range(0.0, std::f64::consts::TAU);
        let back = if rng.f() < 0.6 { -1.0 } else { 1.0 };
        (add(scale(fwd, back), [a.cos() * 0.4, 0.0, a.sin() * 0.4]), 0.09)
    };
    let (mut body, humanoid, size) = match look {
        Look::Humanoid { size, .. } | Look::Player { size } => (rig::humanoid(feet, yaw, size), true, size),
        Look::Rigid { w, h, .. } => (rig::rigid_box(feet, yaw, w, h), false, 1.0),
    };
    rig::topple(&mut body, dir, speed);
    if humanoid {
        // Limbs never fall quite together.
        for i in 0..body.points.len() {
            let j = rng.range(-0.02, 0.02);
            let k = rng.range(-0.02, 0.02);
            body.push(i, [j, 0.0, k]);
        }
    }
    let prev = body.points.iter().map(|p| p.pos).collect();
    Rag { body, prev, look, humanoid, size, feet: (feet, feet), yaw }
}

/// How far a body is through its get-up (0 lying, 1 standing), from the server's `rising`.
pub fn rise(s: &KnockState, now: Option<i64>, partial: f32) -> f64 {
    match now {
        Some(now) if s.rising >= 0 => (((now - s.rising) as f64 + f64::from(partial)) / GET_UP as f64).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

// ---- input ---------------------------------------------------------------------------------------

/// Movement: nothing moves, jumps, sneaks or sprints while down.
pub fn movement_input(e: &mut MovementInputEvent) {
    if !local_down() {
        return;
    }
    e.forward = 0.0;
    e.strafe = 0.0;
    e.jump = false;
    e.sneak = false;
    e.sprint = false;
    e.forward_key = false;
    e.backward_key = false;
    e.left_key = false;
    e.right_key = false;
}

/// A gameplay key while down: forward/left/back/right are the escape (sent, never walked), and
/// the keys that act in the world are dropped. Returns whether to cancel the press.
pub fn key(host: &mut dyn ClientHost, mapping: &str, pressed: bool) -> bool {
    let mut c = client();
    let Some(local) = c.local else { return false };
    let Some(state) = c.downed.get(&local).cloned() else {
        c.held = [false; 4];
        return false;
    };
    let k = match mapping {
        "key.forward" => 0u8,
        "key.left" => 1,
        "key.back" => 2,
        "key.right" => 3,
        _ => {
            return pressed
                && matches!(
                    mapping,
                    "key.jump" | "key.sneak" | "key.sprint" | "key.attack" | "key.use" | "key.pickItem" | "key.drop" | "key.swapOffhand"
                );
        }
    };
    let i = usize::from(k);
    if !pressed {
        c.held[i] = false;
        return false;
    }
    if c.held[i] {
        // A key's repeat: one press only.
        return true;
    }
    c.held[i] = true;
    if state.keys.is_empty() || state.rising >= 0 {
        return true;
    }
    let now = host.clock().map(|cl| cl.game_time).unwrap_or(0);
    if now < state.ready {
        return true;
    }
    let step = c.predicted.unwrap_or(state.step);
    let tick = c.tick;
    if state.keys.get(usize::from(step)).copied() == Some(k) {
        c.flash = Some((true, tick, k));
        c.predicted = Some(step + 1);
    } else {
        c.flash = Some((false, tick, k));
        c.predicted = Some(0);
    }
    drop(c);
    if let Some(sync) = net::ESCAPE_KEY.get() {
        let _ = sync.send(host, &EscapeKey { key: k });
    }
    true
}

/// The names of the keys bound to forward, left, back and right (W, A, S, D by default).
fn key_labels(host: &dyn ClientHost) -> [String; 4] {
    let binds = host.all_keybinds();
    let name = |id: &str, def: &str| -> String {
        binds
            .iter()
            .find(|b| b.owner.is_empty() && b.id == id)
            .map(|b| b.key.rsplit('.').next().unwrap_or(def).to_uppercase())
            .filter(|s| !s.is_empty() && s.len() <= 6)
            .unwrap_or_else(|| def.to_string())
    };
    [name("key.forward", "W"), name("key.left", "A"), name("key.back", "S"), name("key.right", "D")]
}

// ---- camera -------------------------------------------------------------------------------------

/// First person while down: the eyes ride the ragdoll's head (blending back on the get-up).
pub fn camera_pose(host: &dyn ClientHost, e: &mut CameraPoseEvent<'_>) {
    if host.camera_type() != CameraType::FirstPerson {
        return;
    }
    let c = client();
    let Some(local) = c.local else { return };
    let (Some(rag), Some(state)) = (c.rags.get(&local), c.downed.get(&local)) else { return };
    if !rag.humanoid {
        return;
    }
    let joints = rag.joints(f64::from(e.partial));
    let head = joints[rig::HEAD];
    let up = norm(sub(head, joints[rig::NECK]));
    // A little out past the face's centre, as eyes sit.
    let eye = add(head, scale(up, 0.05 * rag.size));
    let t = rise(state, host.clock().map(|cl| cl.game_time), e.partial);
    let k = t * t * (3.0 - 2.0 * t);
    let at = add(eye, scale(sub(*e.position, eye), k));
    if at.iter().all(|x| x.is_finite()) {
        *e.position = at;
    }
}

// ---- HUD ----------------------------------------------------------------------------------------

fn argb(alpha: f64, rgb: u32) -> u32 {
    (((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24) | (rgb & 0xFF_FFFF)
}

fn bump(p: f64, at: f64, width: f64) -> f64 {
    let d = (p - at) / width;
    (-d * d).exp()
}

/// How open the eyes are `p` of the way through the wake: easing open, sagging shut at 30% and
/// 52%.
pub fn eyelids(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    let ease = p * p * (3.0 - 2.0 * p);
    (ease - 0.55 * bump(p, 0.30, 0.045) - 0.40 * bump(p, 0.52, 0.045)).clamp(0.0, 1.0)
}

/// The medical blackout and wake, then the escape panel.
pub fn hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let c = client();
    let Some(local) = c.local else { return };
    let [w, h] = draw.size();
    let t = c.tick as f64 + f64::from(c.partial);

    // Blackout: a vignette closing in to about 80%, breathing.
    if let Some(from) = c.black_from {
        let k = ((t - from as f64) / BLACK_CLOSE).clamp(0.0, 1.0);
        let depth = (BLACK_DEPTH + BLACK_BREATH * (t * 0.12).sin()) * k;
        draw.fill([0.0, 0.0, w, h], argb(depth, 0));
        // Darker at the edges: a vignette, not a flat grey.
        let band = h * 0.32;
        draw.fill_gradient([0.0, 0.0, w, band], argb(k * 0.9, 0), argb(0.0, 0));
        draw.fill_gradient([0.0, h - band, w, band], argb(0.0, 0), argb(k * 0.9, 0));
        let side = w * 0.22;
        draw.quad([[0.0, 0.0], [0.0, h], [side, h - band], [side, band]], argb(k * 0.6, 0));
        draw.quad([[w, 0.0], [w - side, band], [w - side, h - band], [w, h]], argb(k * 0.6, 0));
    }
    // Waking: the eyelids open.
    if let Some(from) = c.wake_from {
        let open = eyelids((t - from as f64) / WAKE as f64);
        let lid = ((1.0 - open) * f64::from(h) * 0.5) as f32;
        if lid > 0.5 {
            let soft = 10.0f32.min(lid + 1.0);
            draw.fill([0.0, 0.0, w, lid], argb(1.0, 0));
            draw.fill_gradient([0.0, lid, w, soft], argb(1.0, 0), argb(0.0, 0));
            draw.fill([0.0, h - lid, w, lid], argb(1.0, 0));
            draw.fill_gradient([0.0, h - lid - soft, w, soft], argb(0.0, 0), argb(1.0, 0));
        }
    }

    // The escape panel.
    let Some(state) = c.downed.get(&local) else { return };
    if state.keys.is_empty() || state.rising >= 0 {
        return;
    }
    let now = host.clock().map(|cl| cl.game_time).unwrap_or(0);
    let step = usize::from(c.predicted.unwrap_or(state.step)).min(state.keys.len());
    let locked = now < state.ready;
    let next = state.keys.get(step).copied().unwrap_or(0);
    let flash = c.flash.filter(|(_, at, _)| c.tick - at < FLASH);
    let (cx, cy) = (w * 0.5, h * 0.64);
    let (pw, ph) = (96.0f32, 72.0f32);
    let (x0, y0) = (cx - pw / 2.0, cy - ph / 2.0);
    // The border: green for a right key, red for a wrong one, fading.
    let fade = |at: i64| 1.0 - (c.tick - at) as f64 / FLASH as f64;
    let border = match flash {
        Some((right, at, _)) => argb(0.5 + 0.5 * fade(at), if right { 0x4C_D964 } else { 0xE5_484D }),
        None => 0xFF3A_4048,
    };
    draw.fill([x0 - 1.0, y0 - 1.0, pw + 2.0, ph + 2.0], border);
    draw.fill([x0, y0, pw, ph], 0xD010_1418);
    if let Some((right, at, _)) = flash {
        draw.fill([x0, y0, pw, ph], argb(0.15 * fade(at), if right { 0x4C_D964 } else { 0xE5_484D }));
    }
    let title = if state.kind == net::MEDICAL { "WAKE UP" } else { "GET UP" };
    let tw = draw.text_width(title);
    draw.text(title, [cx - tw / 2.0, y0 + 4.0], 0xFFE8_E4D8, true);
    // The four keys as they sit on a keyboard: W above, A S D below. The one to press is lit
    // (dim through a wrong key's lock); the one just pressed flashes green or red.
    let cap = 18.0f32;
    let pitch = cap + 3.0;
    let ky = y0 + 15.0;
    let pulse = 0.5 + 0.5 * (t * 0.35).sin();
    // Key index (0 W, 1 A, 2 S, 3 D) to its place: column -1..1, row 0 or 1.
    let place = |k: u8| -> (f32, f32) {
        match k {
            0 => (0.0, 0.0),
            1 => (-1.0, 1.0),
            2 => (0.0, 1.0),
            _ => (1.0, 1.0),
        }
    };
    for k in 0..4u8 {
        let (col, row) = place(k);
        let (kx, y) = (cx - cap / 2.0 + col * pitch, ky + row * pitch);
        let lit = k == next;
        let pressed = flash.filter(|f| f.2 == k);
        let face = match pressed {
            Some((right, at, _)) => argb(1.0, lerp_rgb(if right { 0x4C_D964 } else { 0xE5_484D }, 0x5A_6068, 1.0 - fade(at))),
            None if lit && locked => 0xFF6A_6E74,
            None if lit => argb(1.0, lerp_rgb(0xD8_D8D0, 0xFF_FFFF, pulse)),
            None => 0xFF3C_4248,
        };
        // Its side (a little depth), its face, a highlight along the top.
        let pushed = if pressed.is_some() { 1.0 } else { 0.0 };
        draw.fill([kx, y + 2.0, cap, cap - 1.0], 0xFF1C_2024);
        draw.fill([kx, y + pushed, cap, cap - 2.0], face);
        draw.fill([kx + 2.0, y + pushed + 1.0, cap - 4.0, 1.0], if lit { 0x80FF_FFFF } else { 0x30FF_FFFF });
        let label = c.labels.get(usize::from(k)).cloned().unwrap_or_default();
        let lw = draw.text_width(&label);
        let ink = if lit && pressed.is_none() {
            if locked { 0xFF30_3030 } else { 0xFF10_1010 }
        } else {
            0xFFB8_BCC0
        };
        draw.text(&label, [kx + (cap - lw) / 2.0, y + pushed + 5.0], ink, false);
    }
    // Progress pips.
    let n = state.keys.len();
    let gap = 10.0f32;
    let px0 = cx - gap * (n as f32 - 1.0) / 2.0 - 3.0;
    for i in 0..n {
        let x = px0 + gap * i as f32;
        let colour = if i < step {
            0xFF6F_C45A
        } else if i == step {
            0xFFB0_B4B8
        } else {
            0xFF40_464C
        };
        draw.fill([x, y0 + ph - 10.0, 6.0, 6.0], 0xFF20_2428);
        draw.fill([x + 1.0, y0 + ph - 9.0, 4.0, 4.0], colour);
    }
}

fn lerp_rgb(a: u32, b: u32, t: f64) -> u32 {
    let ch = |s: u32| -> u32 {
        let x = f64::from((a >> s) & 0xFF);
        let y = f64::from((b >> s) & 0xFF);
        ((x + (y - x) * t.clamp(0.0, 1.0)) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eyes_open_with_two_sags() {
        assert!(eyelids(0.0) < 0.01);
        assert!(eyelids(1.0) > 0.99);
        // Sagging: less open at each sag than just before it.
        assert!(eyelids(0.30) < eyelids(0.22));
        assert!(eyelids(0.52) < eyelids(0.44));
        assert!(eyelids(0.75) > eyelids(0.52));
    }

    #[test]
    fn the_rise_runs_over_the_get_up() {
        let s = KnockState { kind: net::KNOCKDOWN, rising: 100, ..KnockState::default() };
        assert_eq!(rise(&s, Some(100), 0.0), 0.0);
        assert!((rise(&s, Some(107), 0.0) - 0.5).abs() < 1e-9);
        assert_eq!(rise(&s, Some(200), 0.0), 1.0);
        let lying = KnockState { rising: -1, ..s };
        assert_eq!(rise(&lying, Some(200), 0.0), 0.0);
    }
}
