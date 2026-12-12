//! The combat client: what the server told us (own stamina and poise, nearby mobs' moves, hit
//! effects), and the local inputs: double-tap dodge rolls, the guard, lock-on, struggling free
//! of a grab, and the stamina bar that replaces the hunger row.

use super::moves::{self, MoveId};
use super::net::{self, Fang, Flash, MobMove, SelfState};
use super::stamina;
use crate::math::*;
use mod_api::{
    CalculatePlayerTurnEvent, ClientHost, ClipBlock, ClipFluid, CrosshairTarget, EntityRef, LevelRef, GuiDraw, Hand, Host, KeyRegistration, MouseScrollingEvent,
    MovementInputEvent, PlayerRef, Registrar, Text,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const MOD: &str = "goudatry";
pub const LOCK_KEY: &str = "lock_on";
/// Combat mode (toggle): left click always attacks, and never breaks blocks.
pub const COMBAT_KEY: &str = "combat_mode";

/// Ticks between two taps of one direction key that make a roll.
const DOUBLE_TAP: i64 = 7;
/// Ticks the roll's push lasts, and its speed in blocks per tick.
const ROLL_PUSH: i64 = 6;
const ROLL_SPEED: f64 = 0.62;
const ROLL_COOLDOWN: i64 = 16;
/// Lock-on: picked within this cone (degrees) and distance, lost past this distance or
/// after this many ticks out of sight.
const LOCK_CONE: f64 = 35.0;
const LOCK_RANGE: f64 = 20.0;
const LOCK_BREAK: f64 = 28.0;
const LOCK_BLIND: i32 = 30;
/// A mouse turn this big in one tick (degrees) flicks to the next target that way.
const FLICK: f32 = 18.0;
/// Where pick block goes when lock-on takes middle mouse: the first of these nobody uses.
const PICK_KEYS: &[&str] =
    &["key.keyboard.r", "key.keyboard.g", "key.keyboard.z", "key.keyboard.b", "key.keyboard.v", "key.keyboard.n", "key.keyboard.h"];

/// A mob's move as this client draws it.
#[derive(Clone, Debug)]
pub struct Seen {
    pub mv: MobMove,
    /// The facing drawn, eased toward the server's.
    pub facing: f32,
    pub prev_facing: f32,
}

#[derive(Clone, Debug)]
pub struct ShownFlash {
    pub flash: Flash,
    pub at: i64,
}

#[derive(Default)]
pub struct Client {
    pub me: SelfState,
    pub have_self: bool,
    pub moves: HashMap<u32, Seen>,
    pub flashes: Vec<ShownFlash>,
    /// Client ticks since start.
    pub tick: i64,
    /// Where tracked entities were last tick and this one (for smooth drawing between ticks).
    pub pos: HashMap<u32, (V3, V3)>,
    /// Evoker fangs about to rise (their glowing cracks).
    pub fangs: Vec<Fang>,
    // input
    keys: [bool; 4],
    tapped: [i64; 4],
    roll_dir: [f64; 2],
    roll_until: i64,
    roll_ready: i64,
    roll_send: Option<[f64; 2]>,
    /// The client tick the last roll started, and its key (0 forward, 1 back, 2 left, 3 right),
    /// for the first-person camera's dip and tumble.
    roll_start: Option<(i64, u8)>,
    guard_sent: Option<(bool, bool)>,
    /// The guard is up: Some(true) with a shield, Some(false) with a weapon.
    pub guarding: Option<bool>,
    struggle: u8,
    jump_was: bool,
    // lock-on
    pub lock: Option<u32>,
    blind: i32,
    /// The yaw the lock last set (per frame), and the mouse turn added since the last tick.
    set_yaw: Option<f32>,
    mouse_turn: f32,
    last_frame: Option<std::time::Instant>,
    pick_checked: bool,
    // HUD
    shown_stamina: Option<f32>,
    // pass 3: the attack key, taken over for the movesets
    /// The client tick it went down, while it is held.
    attack_down: Option<i64>,
    /// A heavy's charge was sent for this press.
    heavy_sent: bool,
    attack_target: i32,
    /// Moving in a swing's recovery: tell the server to end it.
    cancel_swing: bool,
    /// Combat mode: left click always swings, and never breaks a block.
    pub combat_mode: bool,
}

pub fn client() -> MutexGuard<'static, Client> {
    static C: OnceLock<Mutex<Client>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Client::default())).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn register_keys(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(LOCK_KEY, "key.mouse.middle").label("key.goudatry.lock_on").category("key.categories.goudatry"),
    );
    r.register_key_mapping(
        KeyRegistration::new(COMBAT_KEY, "key.keyboard.r").label("key.goudatry.combat_mode").category("key.categories.goudatry"),
    );
}

// ---- packets ------------------------------------------------------------------------------------

pub fn on_self(s: SelfState) {
    let mut c = client();
    c.me = s;
    c.have_self = true;
}

pub fn on_moves(list: Vec<MobMove>) {
    let mut c = client();
    for m in list {
        let id = m.entity as u32;
        if m.id == 0 {
            c.moves.remove(&id);
            continue;
        }
        match c.moves.get_mut(&id) {
            Some(seen) => {
                // A new move snaps to its facing; the same move eases toward it.
                if seen.mv.started != m.started || seen.mv.id != m.id {
                    seen.facing = m.facing;
                    seen.prev_facing = m.facing;
                }
                seen.mv = m;
            }
            None => {
                c.moves.insert(id, Seen { facing: m.facing, prev_facing: m.facing, mv: m });
            }
        }
    }
}

pub fn on_fangs(list: Vec<Fang>) {
    let mut c = client();
    c.fangs.extend(list);
    let n = c.fangs.len();
    if n > 256 {
        c.fangs.drain(..n - 256);
    }
}

pub fn on_flashes(list: Vec<Flash>) {
    let mut c = client();
    let at = c.tick;
    for f in list {
        c.flashes.push(ShownFlash { flash: f, at });
    }
    if c.flashes.len() > 64 {
        let cut = c.flashes.len() - 64;
        c.flashes.drain(..cut);
    }
}

// ---- helpers ------------------------------------------------------------------------------------

fn local(host: &dyn ClientHost) -> Option<PlayerRef> {
    host.local_player()
}

/// A move's timeline ticks at game time `now` plus `partial`: held at `hold` while the server
/// holds it (a player's charging heavy, a plunge still in the air).
pub fn timeline(mv: &MobMove, now: i64, partial: f32) -> f32 {
    let t = ((now - mv.started) as f32 + partial) / mv.stretch.max(0.1);
    if mv.hold > 0.0 { t.min(mv.hold) } else { t }
}

/// The attack key (pass 3): a press is ours unless the crosshair is on a block (mining stays
/// vanilla's) or on something that isn't alive (a boat, an item frame, an armour stand), or the
/// main hand holds a GoudaTry item (its own attack). True: cancel vanilla's.
pub fn attack_key(host: &mut dyn ClientHost, pressed: bool) -> bool {
    let tick = client().tick;
    if !pressed {
        let (down, heavy, target) = {
            let mut c = client();
            let v = (c.attack_down.take(), c.heavy_sent, c.attack_target);
            c.heavy_sent = false;
            v
        };
        if down.is_some() {
            send_attack(host, if heavy { super::server::pswing::RELEASE } else { super::server::pswing::LIGHT }, target);
        }
        return false;
    }
    // Out of combat mode, left click is vanilla's.
    if !client().combat_mode {
        return false;
    }
    let Some(player) = local(&*host) else { return false };
    if !host.playing() || super::pmoves::class_of(item_id(&*host, player, Hand::Main).as_deref()).is_none() {
        return false;
    }
    let target = match host.crosshair_target() {
        // A block: mined, unless in combat mode, where it's a swing at the air (or the lock).
        Some(CrosshairTarget::Block { .. }) if !client().combat_mode => return false,
        Some(CrosshairTarget::Block { .. }) => client().lock.map_or(-1, |id| id as i32),
        Some(CrosshairTarget::Entity { entity, .. }) => {
            // By its type: this client can't read whether another entity is alive.
            let kind = entity.kind(&*host).map(|k| k.id(&*host)).unwrap_or_default();
            if !super::pmoves::swung_at(&kind) {
                return false;
            }
            entity.id() as i32
        }
        // Nothing under the crosshair: the lock-on target, if any.
        _ => client().lock.map_or(-1, |id| id as i32),
    };
    let mut c = client();
    c.attack_down = Some(tick);
    c.heavy_sent = false;
    c.attack_target = target;
    true
}

fn send_attack(host: &mut dyn ClientHost, phase: u8, target: i32) {
    let pitch = local(&*host).and_then(|p| p.entity().rotation(&*host)).map_or(0.0, |r| r[1]);
    if let Some(sync) = net::ATTACK.get() {
        let _ = sync.send(&mut *host, &net::AttackInput { phase, target, pitch });
    }
}

/// The client world's game time. (`EntityRef::level` is server-only; the clock works here.)
pub fn game_time(host: &dyn ClientHost) -> Option<i64> {
    host.clock().map(|c| c.game_time)
}

/// The level the local player is in, as the client holds it.
fn local_level(host: &dyn ClientHost) -> Option<LevelRef> {
    local(host)?.level(host)
}

/// Whether nothing solid stands between two points (the client's own clip; the level's
/// line-of-sight read is server-only).
fn clear_between(host: &dyn ClientHost, level: LevelRef, a: V3, b: V3) -> bool {
    level.clip(host, a, b, ClipBlock::Collider, ClipFluid::None).is_none_or(|h| h.miss)
}

/// Standing on something: a short ray down from the feet meets a collider.
fn grounded(host: &dyn ClientHost, me: EntityRef) -> bool {
    let (Some(level), Some(p)) = (local_level(host), me.position(host)) else { return false };
    level
        .clip(host, add(p, [0.0, 0.05, 0.0]), sub(p, [0.0, 0.2, 0.0]), ClipBlock::Collider, ClipFluid::None)
        .is_some_and(|h| !h.miss)
}

fn item_id(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<String> {
    let st = host.living(player.entity())?.hand_item(host, hand)?;
    (st.count() > 0).then(|| st.item().id(host))
}

pub fn wrap(a: f32) -> f32 {
    let mut a = a % 360.0;
    if a > 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

fn yaw_to(from: V3, to: V3) -> f32 {
    super::server::yaw_to(from, to)
}

fn pitch_to(from: V3, to: V3) -> f32 {
    let d = sub(to, from);
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    (-(d[1].atan2(flat))).to_degrees() as f32
}

/// The point to look at on a body: two thirds up its box.
pub fn aim_point(host: &dyn Host, e: EntityRef) -> Option<V3> {
    let b = e.bounding_box(host)?;
    Some([(b[0][0] + b[1][0]) / 2.0, b[0][1] + (b[1][1] - b[0][1]) * 0.66, (b[0][2] + b[1][2]) / 2.0])
}

/// A creature worth locking on to. On a client `host.living` answers only for the local
/// player, so this goes by type (enemies, animals, players and the other living neutrals) and
/// trusts health only where it is known; a dead mob drops from the list when its body goes.
fn alive(host: &dyn Host, e: EntityRef) -> bool {
    if let Some(h) = host.living(e).and_then(|l| l.health(host)) {
        return h > 0.0;
    }
    let Some(kind) = e.kind(host).map(|k| k.id(host)) else { return false };
    host.entity_type_is_enemy(&kind)
        || host.entity_type_is_animal(&kind)
        || super::server::is_hostile(&kind)
        || LIVING_NEUTRALS.contains(&kind.as_str())
}

/// Living kinds that are neither enemies nor animals.
const LIVING_NEUTRALS: &[&str] = &[
    "minecraft:player",
    "minecraft:villager",
    "minecraft:wandering_trader",
    "minecraft:iron_golem",
    "minecraft:snow_golem",
    "minecraft:copper_golem",
    "minecraft:allay",
    "minecraft:bat",
    "minecraft:squid",
    "minecraft:glow_squid",
    "minecraft:dolphin",
    "minecraft:cod",
    "minecraft:salmon",
    "minecraft:tropical_fish",
    "minecraft:pufferfish",
    "minecraft:tadpole",
    "minecraft:axolotl",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:enderman",
    "minecraft:zombified_piglin",
    "minecraft:mannequin",
];

// ---- tick ---------------------------------------------------------------------------------------

pub fn tick(host: &mut dyn ClientHost) {
    let now = game_time(&*host);
    let mut c = client();
    c.tick += 1;
    let tick = c.tick;
    c.flashes.retain(|f| tick - f.at < net::flash_life(f.flash.kind));
    let Some(player) = local(&*host) else {
        c.moves.clear();
        c.lock = None;
        return;
    };
    let me = player.entity();

    // Drop moves that ended (a client that missed the stop, or a mob gone), and fangs that bit.
    if let Some(now) = now {
        c.fangs.retain(|f| now <= f.bite + 12);
        c.moves.retain(|&id, s| {
            let m = moves::get(MoveId::from_u8(s.mv.id).unwrap_or(MoveId::Swipe));
            let t = timeline(&s.mv, now, 0.0);
            t < m.length() + 4.0 && host.entity(id).is_some()
        });
    }
    for s in c.moves.values_mut() {
        s.prev_facing = s.facing;
        s.facing += wrap(s.mv.facing - s.facing) * 0.5;
    }
    // Positions of the mobs drawn and the lock target, for smooth geometry.
    let mut track: Vec<u32> = c.moves.keys().copied().collect();
    track.extend(c.lock);
    track.push(me.id());
    let mut pos = HashMap::new();
    for id in track {
        if let Some(p) = host.entity(id).and_then(|e| e.position(&*host)) {
            let prev = c.pos.get(&id).map_or(p, |v| v.1);
            pos.insert(id, (prev, p));
        }
    }
    c.pos = pos;

    // Pick block off middle mouse, once.
    if !c.pick_checked && host.playing() {
        c.pick_checked = true;
        move_pick_block(host);
    }

    // The roll: tell the server, and push.
    if let Some([dx, dz]) = c.roll_send.take() {
        if let Some(sync) = net::ROLL.get() {
            let _ = sync.send(&mut *host, &net::Roll { dx: dx as f32, dz: dz as f32 });
        }
    }
    if tick < c.roll_until {
        if let Some(v) = me.velocity(&*host) {
            let [dx, dz] = c.roll_dir;
            // Full speed, easing off over the last two ticks.
            let left = (c.roll_until - tick) as f64;
            let ease = (left / 2.0).min(1.0);
            host.set_local_player_velocity([dx * ROLL_SPEED * ease, v[1].min(0.1), dz * ROLL_SPEED * ease]);
        }
    }

    // The guard: right click held with a shield, or a melee weapon in the main hand.
    let use_down = host.mapping("key.use").ok().flatten().is_some_and(|m| m.down);
    let main = item_id(&*host, player, Hand::Main);
    let off = item_id(&*host, player, Hand::Off);
    let is_shield = |id: &Option<String>| id.as_deref() == Some("minecraft:shield");
    let melee = main.as_deref().is_some_and(is_melee);
    let shield = is_shield(&main) || is_shield(&off);
    let guard = if c.combat_mode && use_down && host.playing() && (shield || melee) && c.me.flags & (net::STAGGERED | net::GRABBED) == 0 {
        Some(shield)
    } else {
        None
    };
    c.guarding = guard;
    let state = (guard.is_some(), guard.unwrap_or(false));
    if c.guard_sent != Some(state) {
        c.guard_sent = Some(state);
        if let Some(sync) = net::GUARD.get() {
            let _ = sync.send(&mut *host, &net::GuardInput { up: state.0, shield: state.1 });
        }
    }

    // The attack key held past a tap: a heavy's charge. Should the game stop taking input (a
    // screen opened) the release never comes, so it is let go here.
    if let Some(down) = c.attack_down {
        if !host.playing() {
            c.attack_down = None;
            let (heavy, target) = (c.heavy_sent, c.attack_target);
            c.heavy_sent = false;
            drop(c);
            send_attack(host, if heavy { super::server::pswing::RELEASE } else { super::server::pswing::LIGHT }, target);
            c = client();
        } else if !c.heavy_sent && tick - down >= super::pmoves::HOLD {
            c.heavy_sent = true;
            let target = c.attack_target;
            drop(c);
            send_attack(host, super::server::pswing::HEAVY, target);
            c = client();
        }
    }

    if std::mem::take(&mut c.cancel_swing) {
        drop(c);
        send_attack(host, super::server::pswing::CANCEL, -1);
        c = client();
    }

    // Struggling: taps sent while grabbed.
    if c.struggle > 0 {
        let taps = c.struggle;
        c.struggle = 0;
        if c.me.flags & net::GRABBED != 0 {
            if let Some(sync) = net::STRUGGLE.get() {
                let _ = sync.send(&mut *host, &net::Struggle { taps });
            }
        }
    }

    // Combat mode: on and off.
    let mut flipped = false;
    while host.consume_click(MOD, COMBAT_KEY) {
        flipped = !flipped;
    }
    if flipped {
        c.combat_mode = !c.combat_mode;
        let text = if c.combat_mode { "Combat mode: attacks, guard, parry, rolls and lock-on" } else { "Combat mode off: vanilla controls" };
        let _ = host.show_action_bar(Text::literal(text));
        if !c.combat_mode {
            c.lock = None;
        }
    }
    // The server's copy: on a toggle, and every 2 s (a rejoined world starts it off).
    if flipped || tick % 40 == 0 {
        let on = c.combat_mode;
        if let Some(sync) = net::MODE.get() {
            let _ = sync.send(&mut *host, &net::ModeInput { on });
        }
    }

    // Lock-on: toggle, keep, lose.
    let mut toggled = false;
    while host.consume_click(MOD, LOCK_KEY) {
        toggled = !toggled;
    }
    let eye = me.eye_position(&*host);
    let rot = me.rotation(&*host);
    // Lock-on is part of combat mode.
    if toggled && !c.combat_mode {
        let _ = host.show_action_bar(Text::literal("Lock-on needs combat mode (R)"));
    } else if toggled {
        if c.lock.is_some() {
            c.lock = None;
        } else if let (Some(eye), Some(rot)) = (eye, rot) {
            c.lock = pick_target(&*host, me, eye, rot[0], None, 0);
            if c.lock.is_none() {
                let _ = host.show_action_bar(Text::literal("No target to lock on to"));
            }
            c.blind = 0;
            c.set_yaw = None;
            c.mouse_turn = 0.0;
        }
    }
    if let (Some(id), Some(eye), Some(rot)) = (c.lock, eye, rot) {
        let target = host.entity(id).filter(|&e| alive(&*host, e));
        let aim = target.and_then(|e| aim_point(&*host, e));
        match (target, aim) {
            (Some(t), Some(aim)) if len(sub(aim, eye)) < LOCK_BREAK => {
                let seen = local_level(&*host).is_none_or(|l| clear_between(&*host, l, eye, aim));
                c.blind = if seen { 0 } else { c.blind + 1 };
                if c.blind > LOCK_BLIND {
                    c.lock = None;
                } else {
                    // A hard mouse turn (summed over the tick's frames) flicks to the next target
                    // that way. The view itself is turned every frame, in `frame`.
                    let turn = std::mem::take(&mut c.mouse_turn);
                    if turn.abs() > FLICK {
                        if let Some(next) = pick_target(&*host, me, eye, rot[0], Some(t), turn.signum() as i32) {
                            c.lock = Some(next);
                        }
                    }
                }
            }
            _ => c.lock = None,
        }
    }
    if c.lock.is_none() {
        c.set_yaw = None;
        c.mouse_turn = 0.0;
    }
}

/// How fast the locked view closes on its target, per second (the gap shrinks by
/// `1 - e^(-rate dt)` a frame): about what 45% and 35% a tick were, without the steps.
const LOCK_YAW_RATE: f32 = 12.0;
const LOCK_PITCH_RATE: f32 = 8.5;

/// Every frame while locked on: turn the view a frame's share toward the target, aiming from
/// where the eyes are drawn this frame at where the target is drawn (both between ticks).
pub fn frame(host: &mut dyn ClientHost, partial: f32) {
    let mut c = client();
    let now = std::time::Instant::now();
    let dt = c.last_frame.map_or(0.0, |l| now.duration_since(l).as_secs_f32()).min(0.1);
    c.last_frame = Some(now);
    let Some(id) = c.lock else { return };
    let Some(me) = local(&*host).map(|p| p.entity()) else { return };
    let (Some(eye), Some(rot), Some(target)) = (me.eye_position(&*host), me.rotation(&*host), host.entity(id)) else { return };
    let Some(aim) = aim_point(&*host, target) else { return };
    // Each position as drawn this frame: its tick position moved back along last tick's step.
    let between = |c: &Client, e: u32, p: V3| -> V3 {
        c.pos.get(&e).map_or(p, |(prev, cur)| add(p, scale(sub(*cur, *prev), f64::from(partial) - 1.0)))
    };
    let eye = between(&c, me.id(), eye);
    let aim = between(&c, id, aim);
    // What the mouse turned since our last frame counts toward a flick.
    if let Some(last) = c.set_yaw {
        c.mouse_turn += wrap(rot[0] - last);
    }
    let want_yaw = yaw_to(eye, aim);
    let want_pitch = pitch_to(eye, aim).clamp(-60.0, 60.0);
    let ky = 1.0 - (-LOCK_YAW_RATE * dt).exp();
    let kp = 1.0 - (-LOCK_PITCH_RATE * dt).exp();
    let yaw = rot[0] + wrap(want_yaw - rot[0]) * ky;
    let pitch = rot[1] + (want_pitch - rot[1]) * kp;
    if host.set_local_rotation(yaw, pitch).is_ok() {
        c.set_yaw = Some(yaw);
    }
}

fn is_melee(id: &str) -> bool {
    let path = id.rsplit(':').next().unwrap_or(id);
    path.ends_with("_sword") || path.ends_with("_axe") || path == "mace"
}

/// The target to lock: inside the cone nearest the crosshair (hostiles first); or, switching
/// from `from`, the nearest one on side `dir` (+1 right, -1 left) of it.
fn pick_target(host: &dyn ClientHost, me: EntityRef, eye: V3, yaw: f32, from: Option<EntityRef>, dir: i32) -> Option<u32> {
    let level = local_level(host)?;
    let r = LOCK_RANGE;
    let list = level.entities_in(host, sub(eye, [r, r, r]), add(eye, [r, r, r]))?;
    let base = from.and_then(|f| aim_point(host, f)).map_or(yaw, |p| yaw_to(eye, p));
    let mut best: Option<(f64, u32)> = None;
    for e in list {
        if e == me || Some(e) == from || !alive(host, e) {
            continue;
        }
        let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
        if kind == "minecraft:armor_stand" {
            continue;
        }
        let Some(aim) = aim_point(host, e) else { continue };
        let d = len(sub(aim, eye));
        if d > r {
            continue;
        }
        if !clear_between(host, level, eye, aim) {
            continue;
        }
        let off = f64::from(wrap(yaw_to(eye, aim) - base));
        let hostile = super::server::is_hostile(&kind);
        let score = if dir == 0 {
            if off.abs() > LOCK_CONE {
                continue;
            }
            off.abs() + d * 0.8 - if hostile { 15.0 } else { 0.0 }
        } else {
            // Switching: the nearest turn that way, within a half circle of the view.
            if off * f64::from(dir) <= 2.0 || f64::from(wrap(yaw_to(eye, aim) - yaw)).abs() > 90.0 {
                continue;
            }
            off.abs() + d * 0.3
        };
        if best.is_none_or(|(s, _)| score < s) {
            best = Some((score, e.id()));
        }
    }
    best.map(|b| b.1)
}

fn move_pick_block(host: &mut dyn ClientHost) {
    let binds = host.all_keybinds();
    let ours = binds.iter().find(|b| b.owner == MOD && b.id == LOCK_KEY).map(|b| b.key.clone());
    let Some(pick) = binds.iter().find(|b| b.owner.is_empty() && b.id == "key.pickItem") else { return };
    if ours.as_deref() != Some(pick.key.as_str()) {
        return;
    }
    let used: Vec<&str> = binds.iter().map(|b| b.key.as_str()).collect();
    let Some(free) = PICK_KEYS.iter().find(|k| !used.contains(k)) else { return };
    if host.set_keybind("", "key.pickItem", free, 0) {
        let name = free.rsplit('.').next().unwrap_or(free).to_uppercase();
        let _ = host.show_action_bar(Text::literal(format!("Pick block moved to {name}: middle mouse is now lock-on")));
    }
}

// ---- input hooks --------------------------------------------------------------------------------

/// Movement input: double-tap rolls, guard and stagger slowdowns, the grab's pin and struggling.
pub fn movement_input(host: &dyn ClientHost, e: &mut MovementInputEvent) {
    let mut c = client();
    let tick = c.tick;
    let flags = c.me.flags;
    let keys = [e.forward_key, e.backward_key, e.left_key, e.right_key];
    let grabbed = flags & net::GRABBED != 0;
    for k in 0..4 {
        if keys[k] && !c.keys[k] {
            if grabbed {
                c.struggle = c.struggle.saturating_add(1);
            } else if c.combat_mode && tick - c.tapped[k] <= DOUBLE_TAP && (k != 0 || c.lock.is_some()) {
                c.tapped[k] = -100;
                try_roll(host, &mut c, k);
            } else {
                c.tapped[k] = tick;
            }
        }
    }
    if grabbed && e.jump && !c.jump_was {
        c.struggle = c.struggle.saturating_add(1);
    }
    c.jump_was = e.jump;
    c.keys = keys;
    if grabbed {
        e.forward = 0.0;
        e.strafe = 0.0;
        e.jump = false;
    } else if flags & net::STAGGERED != 0 {
        e.forward *= 0.25;
        e.strafe *= 0.25;
        e.jump = false;
    } else if c.guarding == Some(false) {
        e.forward *= 0.5;
        e.strafe *= 0.5;
    }
    let winded = c.have_self && flags & net::WINDED != 0;
    if winded || grabbed || flags & net::STAGGERED != 0 || c.guarding.is_some() || tick < c.roll_until {
        e.sprint = false;
    }
    // Pass 3: a swing holds you to it until its blow is done (its own step and lunge move you);
    // moving in its recovery ends it, and you're free.
    let me = local(host).map(|p| p.entity().id());
    let now = game_time(host);
    let current = me.zip(now).and_then(|(id, now)| {
        let seen = c.moves.get(&id)?;
        let mv = MoveId::from_u8(seen.mv.id).filter(|m| super::pmoves::is_player(*m))?;
        Some((mv, timeline(&seen.mv, now, 0.0)))
    });
    if let Some((mv, t)) = current {
        if super::pmoves::committed(mv, t) {
            e.forward = 0.0;
            e.strafe = 0.0;
            e.jump = false;
            e.sprint = false;
        } else if super::pmoves::cancellable(mv) && (e.forward_key || e.backward_key || e.left_key || e.right_key || e.jump) {
            c.cancel_swing = true;
        }
    }
}

fn try_roll(host: &dyn ClientHost, c: &mut Client, key: usize) {
    let tick = c.tick;
    if tick < c.roll_ready || c.me.flags & (net::STAGGERED | net::GRABBED | net::WINDED) != 0 {
        return;
    }
    if c.have_self && c.me.stamina < 1.0 {
        return;
    }
    let Some(player) = local(host) else { return };
    let me = player.entity();
    if !grounded(host, me) {
        return;
    }
    let Some(rot) = me.rotation(host) else { return };
    let y = f64::from(rot[0]).to_radians();
    let forward = [-y.sin(), y.cos()];
    let left = [y.cos(), y.sin()];
    let dir = match key {
        0 => forward,
        1 => [-forward[0], -forward[1]],
        2 => left,
        _ => [-left[0], -left[1]],
    };
    c.roll_dir = dir;
    c.roll_start = Some((tick, key as u8));
    c.roll_until = tick + ROLL_PUSH;
    c.roll_ready = tick + ROLL_COOLDOWN;
    c.roll_send = Some(dir);
    // Predict the spend; the server's state follows.
    c.me.stamina = (c.me.stamina - stamina::ROLL).max(0.0);
}

/// The roll seen from the eyes: how far into it (0 to 1) and which way, while it lasts.
fn roll_view(partial: f32) -> Option<(f32, u8)> {
    let c = client();
    let (start, key) = c.roll_start?;
    let k = ((c.tick - start) as f32 + partial) / ROLL_VIEW_TICKS;
    (0.0..1.0).contains(&k).then_some((k, key))
}

/// How long the first-person roll's dip and tumble last (client ticks): the server's roll.
const ROLL_VIEW_TICKS: f32 = 12.0;

/// First person, rolling: the eyes dip toward the ground and pitch over the way the roll goes.
pub fn camera_pose(host: &dyn ClientHost, e: &mut mod_api::CameraPoseEvent<'_>) {
    if host.camera_type() != mod_api::CameraType::FirstPerson {
        return;
    }
    let Some((k, key)) = roll_view(e.partial) else { return };
    let bump = (k * std::f32::consts::PI).sin();
    e.position[1] -= f64::from(0.85 * bump);
    let tumble = match key {
        0 => 70.0,
        1 => -45.0,
        _ => 15.0,
    };
    e.pitch = (e.pitch + tumble * bump).clamp(-89.0, 89.0);
}

/// First person, rolling sideways: the view tilts over to the side it goes.
pub fn camera_roll(host: &dyn ClientHost, e: &mut mod_api::CameraRollEvent) {
    if host.camera_type() != mod_api::CameraType::FirstPerson {
        return;
    }
    let Some((k, key)) = roll_view(e.partial) else { return };
    let bump = (k * std::f32::consts::PI).sin();
    e.roll += match key {
        2 => -35.0 * bump,
        3 => 35.0 * bump,
        _ => 0.0,
    };
}

/// Scrolling while locked on switches targets instead of the hotbar slot.
pub fn scroll(host: &mut dyn ClientHost, e: &MouseScrollingEvent) -> bool {
    let mut c = client();
    let Some(id) = c.lock else { return false };
    if e.scroll[1] == 0.0 {
        return false;
    }
    let Some(player) = local(&*host) else { return false };
    let me = player.entity();
    let (Some(eye), Some(rot)) = (me.eye_position(&*host), me.rotation(&*host)) else { return false };
    let from = host.entity(id);
    let dir = if e.scroll[1] < 0.0 { 1 } else { -1 };
    if let Some(next) = pick_target(&*host, me, eye, rot[0], from, dir) {
        c.lock = Some(next);
        c.blind = 0;
    }
    true
}

/// Locked on, the mouse turns the view more gently, so the lock holds against small movements.
pub fn player_turn(e: &mut CalculatePlayerTurnEvent) {
    if client().lock.is_some() {
        e.mouse_sensitivity *= 0.6;
    }
}

/// Whether the local player is mid-roll (the renderer may tuck them later; the HUD uses it now).
pub fn rolling() -> bool {
    let c = client();
    c.tick < c.roll_until
}

// ---- HUD ----------------------------------------------------------------------------------------

/// The stamina bar, where the food row was: left of `x_right`, 80 pixels wide.
pub fn stamina_row(x_right: i32, y: i32, tick: i32, out: &mut Vec<GuiDraw>) {
    let mut c = client();
    let me = c.me.clone();
    let have = c.have_self;
    let (value, cap) = if have { (me.stamina, me.cap) } else { (stamina::MAX, stamina::MAX) };
    let shown = c.shown_stamina.get_or_insert(value);
    *shown += (value - *shown) * 0.35;
    let shown = *shown;
    let (x0, x1) = (x_right - 81, x_right - 1);
    let (y0, y1) = (y + 2, y + 7);
    let w = (x1 - x0) as f32;
    let at = |v: f32| x0 + (v / stamina::MAX * w).round().clamp(0.0, w) as i32;
    out.push(fill(x0 - 1, y0 - 1, x1 + 1, y1 + 1, 0xFF10_151A));
    out.push(fill(x0, y0, x1, y1, 0xFF2A_3028));
    // The part injuries and blood loss took away.
    if cap < stamina::MAX {
        out.push(fill(at(cap), y0, x1, y1, 0xFF4A_1E1E));
    }
    let winded = me.flags & net::WINDED != 0;
    let colour = if winded {
        if (tick / 4) % 2 == 0 { 0xFFC8_3A2E } else { 0xFF8A_2A22 }
    } else {
        0xFF6F_C45A
    };
    out.push(fill(x0, y0, at(shown), y1, colour));
    out.push(fill(x0, y0, at(shown), y0 + 1, 0x60FF_FFFF));
    // Poise, a thin line under it, only when hurt.
    if have && me.poise_max > 0.0 && me.poise < me.poise_max {
        let p = (me.poise / me.poise_max).clamp(0.0, 1.0);
        let staggered = me.flags & net::STAGGERED != 0;
        out.push(fill(x0, y1 + 1, x1, y1 + 3, 0xC010_151A));
        out.push(fill(x0, y1 + 1, x0 + (p * w) as i32, y1 + 2, if staggered { 0xFFFF_5A3C } else { 0xFFE0_C060 }));
    }
}

fn fill(x0: i32, y0: i32, x1: i32, y1: i32, color: u32) -> GuiDraw {
    GuiDraw::Fill { x0, y0, x1, y1, color }
}
