//! Server side of combat: every player's stamina, poise, guard and roll; every tracked mob's
//! poise and current move; the arcs swept each tick; and the damage hooks.
//!
//! As in the injury system, the damage hooks and the mob goals can't write to the world, so
//! they decide under the lock and `tick` (end of the server tick) does the world writes: hits,
//! lunges, sounds, packets. The lock is never held while calling into the game, because `hurt`
//! re-enters our own damage hooks.

use super::anim::{self, Frame, Reach};
use super::contact::{self, StrikeContact, StrikeKind};
use super::defense::{self, Defense, Guard};
use super::moves::{self, Family, MoveId};
use super::net::{self, Flash, MobMove, MobMoves, SelfState};
use super::pmoves;
use super::poise::{self, Poise};
use super::stamina::{self, Stamina};
use crate::math::*;
use mod_api::{
    ActiveEffect, AttributeModifier, AttributeOperation, EntityRef, EquipmentSlot, GameMode, Hand, Identifier, LevelSide, LivingIncomingDamageEvent,
    ModifierLifetime, PlayerRef, ServerHost, SoundSource, Tag,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

#[path = "shots.rs"]
pub mod shots;
#[path = "pswing.rs"]
pub mod pswing;

/// Roll timing, in ticks from the request: invulnerable until `ROLL_IFRAMES`, rolling until
/// `ROLL_TICKS`, the next roll from `ROLL_COOLDOWN`.
pub const ROLL_IFRAMES: i64 = 9;
pub const ROLL_TICKS: i64 = 12;
pub const ROLL_COOLDOWN: i64 = 16;
/// Taps that break a grab.
pub const STRUGGLE_FREE: u8 = 8;
/// A critical hit on a staggered mob.
pub const CRIT: f32 = 2.5;
/// Poise damage a hit needs to knock a body flat (on a staggered player, or breaking a mob).
pub const KNOCKDOWN_POISE: f32 = 15.0;
/// How far mob moves are sent.
const MOVE_RANGE: f64 = 64.0;
const STAGGER_SLOW: &str = "goudatry:combat_stagger";
/// The brute's slam: its shockwave's share of the slam's damage and its poise damage.
pub const QUAKE_SHARE: f32 = 0.5;
pub const QUAKE_POISE: f32 = 25.0;
/// Ticks before a brute slams again.
pub const SLAM_COOLDOWN: i64 = 160;
/// How much of a lunge a leap carries forward as it leaves the ground (pass 4).
const LEAP_CARRY: f64 = 0.45;
/// A witch backs off this far after a throw (blocks).
pub const RETREAT: f64 = 6.0;
/// A harming splash at its mark (vanilla's splash of harming: 6), and a slowness splash's
/// length at its mark (slowness II).
pub const SPLASH_HARM_DAMAGE: f32 = 6.0;
pub const SPLASH_SLOW_TICKS: i32 = 160;
/// A hop back's lift, blocks per tick.
pub const HOP_UP: f64 = 0.38;
/// Evoker fangs bite this many ticks after their warm-up runs out (`EvokerFangs.tick`).
pub const FANG_BITE_AFTER_WARMUP: i64 = 8;

#[derive(Clone, Debug)]
pub struct PlayerCombat {
    pub entity: u32,
    pub stamina: Stamina,
    pub poise: Poise,
    pub guard: Guard,
    pub roll_iframes_until: i64,
    pub roll_until: i64,
    pub roll_ready: i64,
    /// The way the last roll went (yaw, degrees), for drawing it.
    pub roll_yaw: f32,
    pub grabbed_by: Option<u32>,
    pub struggle: u8,
    pub creative: bool,
    /// Combat mode (the client's toggle): off, a player fights as vanilla's, with no swings of
    /// ours, guard, parry or roll.
    pub combat_mode: bool,
    /// Where they faced last tick (horizontal), for the guard's front.
    pub facing: [f64; 2],
    slowed: bool,
    last_tick_pos: Option<V3>,
    last_sent: Option<SelfState>,
    last_pos: Option<V3>,
    /// Pass 3: the move they are making, attack presses waiting, and what was last sent.
    pub swing: Option<pswing::Swing>,
    pending: Vec<pswing::Input>,
    sent_swing: Option<(u8, i64, i32, bool)>,
    /// The last light swing that ended: its class, its move and when (a combo carries on).
    last_combo: Option<(pmoves::Class, MoveId, i64)>,
}

impl PlayerCombat {
    fn new(entity: u32) -> Self {
        PlayerCombat {
            entity,
            stamina: Stamina::default(),
            poise: Poise::new(poise::player_max(0.0)),
            guard: Guard::default(),
            roll_iframes_until: 0,
            roll_until: 0,
            roll_ready: 0,
            roll_yaw: 0.0,
            grabbed_by: None,
            struggle: 0,
            creative: false,
            combat_mode: false,
            facing: [0.0, 1.0],
            slowed: false,
            last_tick_pos: None,
            last_sent: None,
            last_pos: None,
            swing: None,
            pending: Vec::new(),
            sent_swing: None,
            last_combo: None,
        }
    }
    fn busy(&self, now: i64) -> bool {
        self.poise.staggered(now) || self.grabbed_by.is_some() || now < self.roll_until
    }
}

/// A move a mob is making.
#[derive(Clone, Debug)]
pub struct Active {
    pub mv: MoveId,
    pub start: i64,
    /// The way it faces, degrees (Minecraft yaw); follows the target until just before the strike.
    pub facing: f32,
    pub target: u32,
    /// Ticks per timeline tick.
    pub stretch: f32,
    /// Weapon length in texels, read on the first tick (`None` until then).
    pub blade: Option<f32>,
    pub sharp: bool,
    /// Bodies already hit, per window.
    pub hit: Vec<HashSet<u32>>,
    pub lunged: bool,
    pub sounded: u8,
    /// The body a hold has.
    pub victim: Option<u32>,
    /// The hold was broken by struggling.
    pub broken: bool,
    /// Where the target stands, while the wind-up still tracks it (for the goal to walk in).
    pub aim: Option<V3>,
    /// How much lower its arms are aimed at its target (`moves::arm_drop`).
    pub drop: f32,
    /// Where a thrown potion lands (a witch): the target's feet until the throw commits.
    pub mark: Option<V3>,
    /// Where it backs off to after a throw.
    pub retreat: Option<V3>,
    /// The slam's shockwave went off.
    pub quaked: bool,
    /// It hopped back.
    pub hopped: bool,
    /// A dash's line, fixed as it sets off (a vex's charge).
    pub dash_dir: Option<V3>,
    /// The dash is over: it struck, was parried, or flew its length.
    pub dash_done: bool,
}

impl Active {
    pub fn new(mv: MoveId, start: i64, facing: f32, target: u32, stretch: f32) -> Active {
        // A dash keeps its bodies hit in one set, as a window would.
        let windows = moves::get(mv).windows.len().max(usize::from(moves::get(mv).dash.is_some()));
        Active {
            drop: 0.0,
            mv,
            start,
            facing,
            target,
            stretch,
            blade: None,
            sharp: false,
            hit: vec![HashSet::new(); windows],
            lunged: false,
            sounded: 0,
            victim: None,
            broken: false,
            aim: None,
            mark: None,
            retreat: None,
            quaked: false,
            hopped: false,
            dash_dir: None,
            dash_done: false,
        }
    }
    /// Timeline ticks at game time `now`.
    pub fn t(&self, now: i64) -> f32 {
        (now - self.start) as f32 / self.stretch.max(0.1)
    }
}

#[derive(Clone, Debug)]
pub struct MobCombat {
    pub kind: String,
    pub family: Option<Family>,
    pub poise: Poise,
    pub sized: bool,
    pub active: Option<Active>,
    pub next_ready: i64,
    /// When its special is ready again: a zombie's grab, a brute's slam.
    pub special_ready: i64,
    /// A pillager's last flight ended with its target still close: next it shoves.
    pub cornered: bool,
    /// Until when its goal holds it between moves (a vex circling its target, so vanilla's
    /// unannounced charge never runs).
    pub hold_until: i64,
    sent: Option<(u8, i64, i32, i32, i32, i32)>,
}

impl MobCombat {
    pub fn new(kind: &str) -> MobCombat {
        MobCombat {
            kind: kind.to_string(),
            family: Family::of(kind),
            poise: Poise::new(poise::mob_max(kind, false, 0.0)),
            sized: false,
            active: None,
            next_ready: 0,
            special_ready: 0,
            cornered: false,
            hold_until: 0,
            sent: None,
        }
    }
    pub fn staggered(&self, now: i64) -> bool {
        self.poise.staggered(now)
    }
    /// Break off whatever it is doing and stagger.
    fn stagger(&mut self, now: i64) {
        self.active = Some(Active::new(MoveId::Stagger, now, self.active.as_ref().map_or(0.0, |a| a.facing), 0, 1.0));
        self.next_ready = self.next_ready.max(now + poise::MOB_STAGGER + 6);
    }
}

/// A hit decided under the lock, landed after.
struct Hit {
    victim: u32,
    attacker: u32,
    /// Damage; 0 lands only the extras (a slowness splash).
    amount: f32,
    contact: Option<StrikeContact>,
    hunger: f32,
    damage_type: &'static str,
    /// A velocity to give the victim, if a player (a skeleton's shove).
    shove: Option<V3>,
    /// An effect to give it (id, ticks, amplifier).
    effect: Option<(&'static str, i32, i32)>,
}

impl Hit {
    fn melee(victim: u32, attacker: u32, amount: f32, contact: StrikeContact) -> Hit {
        Hit { victim, attacker, amount, contact: Some(contact), hunger: 0.0, damage_type: "minecraft:mob_attack", shove: None, effect: None }
    }
}

enum Sound {
    At { pos: V3, sound: &'static str, volume: f32, pitch: f32 },
}

#[derive(Default)]
pub struct Combat {
    pub players: HashMap<u128, PlayerCombat>,
    pub by_entity: HashMap<u32, u128>,
    pub mobs: HashMap<u32, MobCombat>,
    pub now: i64,
    /// The body our own arc is hurting right now: the hooks leave its defence alone.
    ours: Option<u32>,
    flashes: Vec<Flash>,
    sounds: Vec<Sound>,
    rng: Option<Rng>,
    tick: u64,
    /// Evoker fangs that joined since the last tick (`on_fang_joined`).
    fangs_new: Vec<u32>,
    /// Pass 4: shots that joined since the last tick, and the ones being held or watched.
    shots_new: Vec<u32>,
    shots: HashMap<u32, shots::Shot>,
}

pub fn combat() -> MutexGuard<'static, Combat> {
    static S: OnceLock<Mutex<Combat>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

impl Combat {
    fn rng(&mut self) -> &mut Rng {
        let t = self.tick;
        self.rng.get_or_insert_with(|| Rng::new(0xC0_4BA7 ^ t))
    }
    fn flash(&mut self, kind: u8, at: V3) {
        self.flashes.push(Flash { kind, x: at[0], y: at[1], z: at[2] });
    }
    fn sound(&mut self, pos: V3, sound: &'static str, volume: f32, pitch: f32) {
        self.sounds.push(Sound::At { pos, sound, volume, pitch });
    }
    pub fn player_by_entity(&self, id: u32) -> Option<&PlayerCombat> {
        self.by_entity.get(&id).and_then(|u| self.players.get(u))
    }
}

/// Mob types that get poise and a stagger goal (and are never hit by a zombie's arc).
pub const HOSTILES: &[&str] = &[
    "minecraft:zombie",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:zombie_villager",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:bogged",
    "minecraft:wither_skeleton",
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:creeper",
    "minecraft:enderman",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:zombified_piglin",
    "minecraft:vindicator",
    "minecraft:pillager",
    "minecraft:evoker",
    "minecraft:witch",
    "minecraft:hoglin",
    "minecraft:zoglin",
    "minecraft:ravager",
    "minecraft:silverfish",
    "minecraft:endermite",
    "minecraft:slime",
    "minecraft:magma_cube",
    "minecraft:blaze",
    "minecraft:breeze",
    "minecraft:creaking",
    "minecraft:vex",
    "minecraft:phantom",
    "minecraft:warden",
    "minecraft:ghast",
    "minecraft:guardian",
    "minecraft:elder_guardian",
    // Pass 5.
    "minecraft:shulker",
    "minecraft:illusioner",
];

/// What a zombie's arc may hit besides players and its own target.
const PREY: &[&str] = &["minecraft:villager", "minecraft:wandering_trader", "minecraft:iron_golem", "minecraft:snow_golem", "minecraft:turtle"];

pub fn is_hostile(kind: &str) -> bool {
    HOSTILES.contains(&kind)
}

/// Whether it has poise and can be staggered: every hostile, and the defenders and animals that
/// fight with a moveset (pass 5). Aim assist and lock-on still look only for hostiles.
pub fn has_poise(kind: &str) -> bool {
    is_hostile(kind) || Family::of(kind).is_some()
}

/// A shove's velocity: straight away from `from` (horizontally), `strength` blocks a tick, a
/// little up.
pub fn shove_velocity(from: V3, to: V3, strength: f64) -> V3 {
    let d = [to[0] - from[0], 0.0, to[2] - from[2]];
    let d = if len(d) > 1e-6 { norm(d) } else { [0.0, 0.0, 1.0] };
    [d[0] * strength, 0.3, d[2] * strength]
}

/// Feet to feet, ignoring height.
fn flat_dist(a: V3, b: V3) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
}

/// Where a lunge stops: feet to feet, a mob's and a player's half-widths apart, touching.
pub const LUNGE_STOP: f64 = 0.6;
/// How far a push of v blocks a tick slides on the ground (friction 0.546 a tick).
pub const SLIDE: f64 = 2.1;

/// A lunge's push along `forward`: the move's full lunge, or less when its target (`gap`
/// blocks away) is nearer, so the slide ends touching the target instead of carrying the mob
/// through and past it. A target already touching gets no push.
pub fn lunge_push(forward: V3, lunge: f64, gap: Option<f64>) -> V3 {
    let v = gap.map_or(lunge, |g| ((g - LUNGE_STOP) / SLIDE).clamp(0.0, lunge));
    [forward[0] * v, 0.0, forward[2] * v]
}

/// How close (blocks) a vex circles its target, and how high above its eyes.
pub const VEX_ORBIT: f64 = 3.0;
pub const VEX_ORBIT_UP: f64 = 0.8;
/// A vex's top speed while circling, blocks per tick.
pub const VEX_CRUISE: f64 = 0.3;

/// Where a vex circling a target whose eyes are at `eye` wants to be at game time `now` (each
/// vex on its own phase, `seed`).
pub fn vex_orbit_point(eye: V3, now: i64, seed: u32) -> V3 {
    let a = now as f64 * 0.035 + f64::from(seed % 628) * 0.01;
    [eye[0] + a.cos() * VEX_ORBIT, eye[1] + VEX_ORBIT_UP, eye[2] + a.sin() * VEX_ORBIT]
}

/// A vex's velocity towards `to` from `at`: easing in, never faster than its cruise.
pub fn vex_steer(at: V3, to: V3) -> V3 {
    let v = scale(sub(to, at), 0.12);
    let l = len(v);
    if l > VEX_CRUISE { scale(v, VEX_CRUISE / l) } else { v }
}

/// Where a dashing body (centre `body`, moving `step` this tick) first meets a player's box,
/// grown by its own half-width: the point on the box. None if it passes clear.
pub fn dash_contact(body: V3, step: V3, bbox: [V3; 2]) -> Option<V3> {
    const PAD: f64 = 0.3;
    let lo = sub(bbox[0], [PAD; 3]);
    let hi = add(bbox[1], [PAD; 3]);
    let t = anim::segment_box(body, add(body, step), lo, hi)?;
    let at = add(body, scale(step, t));
    Some([at[0].clamp(bbox[0][0], bbox[1][0]), at[1].clamp(bbox[0][1], bbox[1][1]), at[2].clamp(bbox[0][2], bbox[1][2])])
}

/// Where a pillager runs to: `FLEE_DIST` from its target, straight away from it.
pub fn flee_point(from: V3, target: V3) -> V3 {
    let d = [from[0] - target[0], 0.0, from[2] - target[2]];
    let d = if len(d) > 1e-6 { norm(d) } else { [0.0, 0.0, 1.0] };
    add(from, scale(d, moves::FLEE_DIST))
}

/// Whether a body at `feet` stands in a shockwave `radius` wide around `at` (on the ground: a
/// jump clears it).
pub fn in_quake(at: V3, feet: V3, radius: f64, grounded: bool) -> bool {
    let d = ((feet[0] - at[0]).powi(2) + (feet[2] - at[2]).powi(2)).sqrt();
    grounded && d <= radius && (feet[1] - at[1]).abs() <= 1.0
}

/// When a fang bites: `warmup` ticks (its `Warmup`) from `now`, the tick it joined, and then
/// [`FANG_BITE_AFTER_WARMUP`] more.
pub fn fang_bite(now: i64, warmup: i64) -> i64 {
    now + warmup.max(0) + FANG_BITE_AFTER_WARMUP
}

/// A warden started its sonic boom (its charge sound, at its feet): the glow on its chest, drawn
/// until the boom (34 ticks later, as vanilla times it).
pub fn on_sonic_charge(at: V3) {
    let mut s = combat();
    s.flashes.push(Flash { kind: net::FLASH_SONIC, x: at[0], y: at[1] + 1.9, z: at[2] });
}

/// A goat began its ram (pass 5): its horns glow through the wind-up.
pub fn on_goat_ram(at: V3) {
    let mut s = combat();
    s.flashes.push(Flash { kind: net::FLASH_RAM, x: at[0], y: at[1] + 0.9, z: at[2] });
}

/// An evoker's fang joined a level (`entity_join_level`): its crack is drawn from the next tick.
pub fn on_fang_joined(id: u32) {
    let mut s = combat();
    if s.fangs_new.len() < 256 {
        s.fangs_new.push(id);
    }
}

fn horizontal(v: V3) -> [f64; 2] {
    [v[0], v[2]]
}

fn yaw_towards(from: V3, to: V3) -> f32 {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    (-dx).atan2(dz).to_degrees() as f32
}

// ---- inputs from clients ------------------------------------------------------------------------

pub fn on_roll(player: PlayerRef, dx: f32, dz: f32) {
    let mut s = combat();
    let now = s.now;
    let Some(p) = s.players.get_mut(&player.uuid()) else { return };
    let yaw = yaw_towards([0.0; 3], [f64::from(dx), 0.0, f64::from(dz)]);
    if p.creative {
        p.roll_yaw = yaw;
        p.roll_iframes_until = now + ROLL_IFRAMES;
        p.roll_until = now + ROLL_TICKS;
        return;
    }
    if p.busy(now) || now < p.roll_ready || !p.stamina.spend(stamina::ROLL) {
        return;
    }
    p.roll_yaw = yaw;
    p.roll_iframes_until = now + ROLL_IFRAMES;
    p.roll_until = now + ROLL_TICKS;
    p.roll_ready = now + ROLL_COOLDOWN;
    // A roll breaks off a swing.
    p.swing = None;
    p.guard.since = None;
}

/// From the client: combat mode went on or off. Off drops a raised guard.
pub fn on_mode(player: PlayerRef, on: bool) {
    let mut s = combat();
    let Some(p) = s.players.get_mut(&player.uuid()) else { return };
    p.combat_mode = on;
    if !on {
        p.guard.since = None;
    }
}

/// Whether a player is in combat mode (pass 5): off, their attacks are vanilla's.
pub fn in_combat_mode(uuid: u128) -> bool {
    combat().players.get(&uuid).is_some_and(|p| p.combat_mode)
}

pub fn on_guard(player: PlayerRef, up: bool, shield: bool) {
    let mut s = combat();
    let now = s.now;
    let Some(p) = s.players.get_mut(&player.uuid()) else { return };
    if up && !p.busy(now) {
        if p.guard.since.is_none() {
            p.guard.since = Some(now);
        }
        p.guard.shield = shield;
    } else if !up {
        p.guard.since = None;
    }
}

pub fn on_struggle(player: PlayerRef, taps: u8) {
    let mut s = combat();
    let Some(p) = s.players.get_mut(&player.uuid()) else { return };
    let Some(mob) = p.grabbed_by else { return };
    p.struggle = p.struggle.saturating_add(taps.min(4));
    if p.struggle >= STRUGGLE_FREE {
        if let Some(a) = s.mobs.get_mut(&mob).and_then(|m| m.active.as_mut()) {
            a.broken = true;
        }
    }
}

/// A player's swing at something (`attack_entity`): costs stamina; refused while staggered,
/// grabbed or rolling.
pub fn on_player_attack(uuid: u128) -> bool {
    let mut s = combat();
    let now = s.now;
    let Some(p) = s.players.get_mut(&uuid) else { return true };
    if p.creative {
        return true;
    }
    if p.busy(now) {
        return false;
    }
    p.stamina.spend(stamina::ATTACK);
    true
}

// ---- damage hooks -------------------------------------------------------------------------------

const DODGE_EXEMPT: &[&str] = &[
    "minecraft:out_of_world",
    "minecraft:generic_kill",
    "minecraft:starve",
    "minecraft:drown",
    "minecraft:in_wall",
    "minecraft:outside_border",
    "minecraft:fall",
    "minecraft:wither",
    "minecraft:magic",
    "minecraft:freeze",
    "goudatry:bleeding",
];

/// Roll invulnerability (`entity_invulnerability_check`): on the server only, for hits that come
/// from something (an entity, a position, an explosion), never the void, falls or the body itself.
pub fn invulnerable(level: &LevelSide<'_>, entity: i32, damage_type: &str, has_source: bool) -> bool {
    if !matches!(level, LevelSide::Server(_)) || DODGE_EXEMPT.contains(&damage_type) || !has_source {
        return false;
    }
    let s = combat();
    s.player_by_entity(entity as u32).is_some_and(|p| s.now < p.roll_iframes_until)
}

const MELEE: &[&str] = &["minecraft:mob_attack", "minecraft:mob_attack_no_aggro", "minecraft:player_attack", "minecraft:sting"];

/// `living_incoming_damage`: cancel a zombie's leftover vanilla melee, run a guard against
/// everything else, wear poise, and land criticals on staggered mobs.
pub fn on_incoming(event: &mut LivingIncomingDamageEvent<'_>) -> bool {
    if event.cancelled {
        return false;
    }
    let victim = event.entity as u32;
    let dtype = event.source.damage_type;
    let direct = event.source.direct.max(0) as u32;
    let causing = event.source.causing.max(0) as u32;
    let mut guard = combat();
    let s = &mut *guard;
    if s.ours == Some(victim) {
        return false;
    }
    let now = s.now;
    if dtype == "minecraft:mob_attack" && s.mobs.get(&direct).is_some_and(|m| m.family.is_some()) {
        // Only our arcs hurt.
        contact::clear(victim);
        return true;
    }
    let amount = event.container.new_damage();
    if !(amount > 0.0) {
        return false;
    }
    let melee = MELEE.contains(&dtype);
    let projectile = crate::injury::rules::is_projectile(dtype);
    let attacker = if direct != 0 { direct } else { causing };
    if let Some(&uuid) = s.by_entity.get(&victim) {
        let vpos = event.victim.position;
        let facing = horizontal(event.victim.view);
        let mut through = 1.0f32;
        if let (true, Some(src)) = (melee || projectile, event.source.position) {
            let Some(p) = s.players.get(&uuid) else { return false };
            let d = defense::decide(p.guard, now, facing, horizontal(sub(src, vpos)), false, false, melee);
            let chest = add(vpos, [0.0, 1.2, 0.0]);
            match d {
                Defense::Open => {}
                Defense::Parry => {
                    s.flash(net::FLASH_PARRY, chest);
                    s.sound(chest, "minecraft:item.shield.block", 1.0, 1.3);
                    s.sound(chest, "minecraft:block.anvil.place", 0.5, 1.8);
                    break_attacker(s, attacker, now);
                    return true;
                }
                Defense::Block { through: t, shield } => {
                    let Some(p) = s.players.get_mut(&uuid) else { return false };
                    if p.creative {
                        through = t;
                    } else if p.stamina.take_block(stamina::block_cost(amount, shield)) > 0.0 {
                        through = defense::BROKEN_THROUGH;
                        p.guard.since = None;
                        p.poise.hit(poise::PARRY, now, poise::PLAYER_STAGGER);
                        s.flash(net::FLASH_GUARD_BREAK, chest);
                        s.sound(chest, "minecraft:item.shield.break", 1.0, 1.0);
                    } else {
                        through = t;
                        s.flash(net::FLASH_BLOCK, chest);
                        s.sound(chest, if shield { "minecraft:item.shield.block" } else { "minecraft:entity.player.attack.strong" }, 0.9, 1.4);
                    }
                    event.container.set_new_damage(amount * through);
                }
            }
        }
        if melee || projectile {
            if let Some(p) = s.players.get_mut(&uuid) {
                if !p.creative && p.poise.hit(poise::from_damage(amount * through), now, poise::PLAYER_STAGGER) {
                    s.flash(net::FLASH_STAGGER, add(vpos, [0.0, 1.2, 0.0]));
                }
            }
        }
        return false;
    }
    // A mob.
    if !has_poise(event.kind) {
        return false;
    }
    let by_player = s.by_entity.contains_key(&causing) || s.by_entity.contains_key(&direct);
    let m = s.mobs.entry(victim).or_insert_with(|| MobCombat::new(event.kind));
    let at = add(event.victim.position, [0.0, 1.0, 0.0]);
    let away = norm(sub(event.victim.position, event.source.position.unwrap_or(event.victim.position)));
    if by_player && dtype == "minecraft:player_attack" && m.staggered(now) {
        let _ = event.container.scale_original(CRIT);
        m.poise.recover();
        m.active = None;
        // Phase 3: a critical knocks the mob flat.
        crate::ragdoll::server::knock(victim, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, scale(away, 0.4));
        s.flash(net::FLASH_CRIT, at);
        s.sound(at, "minecraft:entity.player.attack.crit", 1.0, 0.7);
        s.sound(at, "minecraft:block.anvil.land", 0.35, 0.6);
        return false;
    }
    if (melee || projectile) && m.poise.hit(poise::from_damage(amount), now, poise::MOB_STAGGER) {
        m.stagger(now);
        // Phase 3: a heavy hit that breaks a mob's poise knocks it flat.
        if poise::from_damage(amount) >= KNOCKDOWN_POISE {
            crate::ragdoll::server::knock(victim, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, scale(away, 0.35));
        }
        s.flash(net::FLASH_STAGGER, at);
        s.sound(at, "minecraft:entity.player.attack.knockback", 1.0, 0.8);
    }
    false
}

/// `living_shield_block`: a tracked player's shield is the guard's business (it already took its
/// share in `on_incoming`, or the guard broke), so vanilla's own full block is turned off.
pub fn overrides_shield(victim: i32) -> bool {
    let s = combat();
    s.by_entity.get(&(victim as u32)).and_then(|u| s.players.get(u)).is_some_and(|p| !p.creative)
}

/// A parried attacker breaks: a tracked mob staggers, a player staggers.
fn break_attacker(s: &mut Combat, attacker: u32, now: i64) {
    if let Some(&u) = s.by_entity.get(&attacker) {
        if let Some(p) = s.players.get_mut(&u) {
            if !p.creative {
                p.poise.hit(poise::PARRY, now, poise::PLAYER_STAGGER);
            }
        }
    } else if let Some(m) = s.mobs.get_mut(&attacker) {
        m.poise.hit(poise::PARRY, now, poise::MOB_STAGGER);
        m.stagger(now);
    }
}

// ---- the tick -----------------------------------------------------------------------------------

struct PlayerSnap {
    player: PlayerRef,
    entity: EntityRef,
    uuid: u128,
    pos: V3,
    bbox: [V3; 2],
    look: V3,
    sprinting: bool,
    on_ground: bool,
    food: i32,
    armor: f64,
    creative: bool,
    alive: bool,
    cap: f32,
}

fn player_snap(host: &dyn mod_api::Host, player: PlayerRef) -> Option<PlayerSnap> {
    let entity = player.entity();
    let living = host.living(entity)?;
    let uuid = player.uuid();
    let (integrity, blood) = {
        let inj = crate::injury::server::server();
        inj.bodies.get(&uuid).map_or((1.0, 1.0), |b| {
            use crate::injury::body::Region::*;
            let parts = [Torso, LeftThigh, RightThigh, LeftShin, RightShin];
            let sum: f32 = parts.iter().map(|&r| if b.missing(r) { 0.0 } else { b.integrity(r) }).sum();
            (sum / parts.len() as f32, b.blood)
        })
    };
    let mode = player.game_mode(host);
    Some(PlayerSnap {
        player,
        entity,
        uuid,
        pos: entity.position(host)?,
        bbox: entity.bounding_box(host)?,
        look: entity.view_vector(host).unwrap_or([0.0, 0.0, 1.0]),
        sprinting: entity.is_sprinting(host).unwrap_or(false),
        on_ground: entity.on_ground(host).unwrap_or(false),
        food: player.food(host).map_or(20, |f| f.level),
        armor: living.attribute_value(host, "minecraft:armor").unwrap_or(0.0),
        creative: matches!(mode, Some(GameMode::Creative | GameMode::Spectator)),
        alive: living.health(host).unwrap_or(0.0) > 0.0,
        cap: stamina::cap_for(integrity, blood),
    })
}

/// Vanilla's sprint costs 0.1 exhaustion a metre; sprinting costs stamina instead, so it's handed
/// back (`player_tick_pre`, before the food tick spends it).
pub fn refund_sprint(host: &mut dyn ServerHost, player: PlayerRef) {
    let entity = player.entity();
    let Some(pos) = entity.position(&*host) else { return };
    let sprinting = entity.is_sprinting(&*host).unwrap_or(false);
    let last = {
        let mut s = combat();
        let Some(p) = s.players.get_mut(&player.uuid()) else { return };
        p.last_pos.replace(pos)
    };
    let Some(last) = last else { return };
    if !sprinting {
        return;
    }
    let dist = ((pos[0] - last[0]).powi(2) + (pos[2] - last[2]).powi(2)).sqrt();
    if !(dist > 0.0 && dist < 2.0) {
        return;
    }
    if let Some(food) = player.food(&*host) {
        let back = (0.1 * dist) as f32;
        player.set_exhaustion(host, (food.exhaustion - back).max(0.0));
    }
}

pub fn forget_player(uuid: u128) {
    let mut s = combat();
    if let Some(p) = s.players.remove(&uuid) {
        s.by_entity.remove(&p.entity);
        if let Some(m) = p.grabbed_by.and_then(|id| s.mobs.get_mut(&id)) {
            m.active = None;
        }
    }
}

/// A fresh start after death: full stamina and poise, no guard.
pub fn respawned(uuid: u128) {
    let mut s = combat();
    if let Some(p) = s.players.get_mut(&uuid) {
        let entity = p.entity;
        *p = PlayerCombat::new(entity);
    }
}

pub fn tick(host: &mut dyn ServerHost) {
    let players = host.players().server_players();
    let snaps: Vec<PlayerSnap> = players.into_iter().filter_map(|p| player_snap(&*host, p)).collect();
    let now = snaps
        .first()
        .and_then(|sn| sn.entity.level(&*host))
        .and_then(|l| l.game_time(&*host))
        .unwrap_or_else(|| combat().now + 1);

    // ---- players ----
    let mut slow: Vec<(EntityRef, bool)> = Vec::new();
    let mut unsprint: Vec<EntityRef> = Vec::new();
    let mut pin: Vec<(EntityRef, PlayerRef)> = Vec::new();
    let mut self_states: Vec<(PlayerRef, SelfState)> = Vec::new();
    {
        let mut guard = combat();
        let s = &mut *guard;
        s.now = now;
        s.tick += 1;
        let online: HashSet<u128> = snaps.iter().map(|sn| sn.uuid).collect();
        s.players.retain(|u, _| online.contains(u));
        s.by_entity.clear();
        for sn in &snaps {
            let p = s.players.entry(sn.uuid).or_insert_with(|| PlayerCombat::new(sn.entity.id()));
            p.entity = sn.entity.id();
            s.by_entity.insert(p.entity, sn.uuid);
            p.creative = sn.creative;
            p.facing = horizontal(sn.look);
            if !sn.alive {
                p.guard.since = None;
                p.grabbed_by = None;
                continue;
            }
            p.stamina.cap = if sn.creative { stamina::MAX } else { sn.cap };
            if sn.creative {
                p.stamina.value = p.stamina.cap;
                p.stamina.winded = false;
            } else {
                let rate = stamina::hunger_rate(sn.food) * if p.guard.since.is_some() { 0.35 } else { 1.0 };
                // The sprint flag, or (should the flag not reach the server) moving on the ground
                // faster than a walk.
                let speed = p.last_tick_pos.map_or(0.0, |l| ((sn.pos[0] - l[0]).powi(2) + (sn.pos[2] - l[2]).powi(2)).sqrt());
                let running = sn.on_ground && speed > 0.25 && speed < 1.0;
                p.last_tick_pos = Some(sn.pos);
                p.stamina.tick(rate, sn.sprinting || running);
                if p.stamina.winded && sn.sprinting {
                    unsprint.push(sn.entity);
                }
            }
            p.poise.set_max(poise::player_max(sn.armor));
            p.poise.tick(now);
            let staggered = p.poise.staggered(now);
            if staggered {
                p.guard.since = None;
            }
            if staggered != p.slowed {
                p.slowed = staggered;
                slow.push((sn.entity, staggered));
            }
            if p.grabbed_by.is_some() {
                pin.push((sn.entity, sn.player));
            }
            let flags = u8::from(p.stamina.winded) * net::WINDED
                | u8::from(staggered) * net::STAGGERED
                | u8::from(p.grabbed_by.is_some()) * net::GRABBED
                | u8::from(now < p.roll_until) * net::ROLLING;
            let state = SelfState {
                stamina: (p.stamina.value * 2.0).round() / 2.0,
                cap: p.stamina.cap.round(),
                poise: p.poise.value.round(),
                poise_max: p.poise.max.round(),
                flags,
                grabbed_by: p.grabbed_by.map_or(-1, |m| m as i32),
            };
            if p.last_sent.as_ref() != Some(&state) || s.tick % 40 == 0 {
                p.last_sent = Some(state.clone());
                self_states.push((sn.player, state));
            }
        }
    }

    // ---- the players' own swings (pass 3) ----
    let ready = pswing::read(&*host, &snaps);
    let swings = if ready.is_empty() {
        pswing::Out::default()
    } else {
        let mut s = combat();
        pswing::run(&mut s, now, &ready)
    };

    // ---- mobs: read the world for each moving mob, then decide under the lock ----
    struct MobSnap {
        id: u32,
        entity: EntityRef,
        pos: V3,
        baby: bool,
        /// Its hit box's width (a slime's size).
        width: f64,
        blade: f32,
        sharp: bool,
        held: String,
        attack: f32,
        armor: f64,
        level: Option<mod_api::LevelRef>,
        /// Its current target: entity id and feet.
        /// Its current target: entity id, feet and height.
        target: Option<(u32, V3, f64)>,
        /// Its target's hit box, when its target isn't a player (pass 5: mobs fight mobs).
        target_box: Option<[V3; 2]>,
        wet: bool,
        trident: bool,
    }
    let ids: Vec<(u32, bool)> = {
        let s = combat();
        // Moving mobs, family mobs ready to pick a move, and a periodic look at the rest.
        s.mobs
            .iter()
            .map(|(&id, m)| {
                let deciding = m.family.is_some() && now >= m.next_ready && !m.staggered(now);
                // A vex circles its target between charges, steered from here every tick.
                let vex = m.family == Some(Family::Vex);
                (id, m.active.is_some() || deciding || vex || !m.sized || s.tick % 100 == 0)
            })
            .collect()
    };
    let mut gone: Vec<u32> = Vec::new();
    let mut mob_snaps: HashMap<u32, MobSnap> = HashMap::new();
    for (id, needed) in ids {
        if !needed {
            continue;
        }
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        let Some(living) = host.living(entity) else {
            gone.push(id);
            continue;
        };
        if living.health(&*host).unwrap_or(0.0) <= 0.0 {
            gone.push(id);
            continue;
        }
        let Some(pos) = entity.position(&*host) else { continue };
        let held = living.hand_item(&*host, Hand::Main).filter(|st| st.count() > 0).map(|st| st.item().id(&*host));
        let (blade, sharp) = blade_of(held.as_deref());
        mob_snaps.insert(
            id,
            MobSnap {
                id,
                entity,
                pos,
                baby: living.baby(&*host).unwrap_or(false),
                width: entity.bounding_box(&*host).map_or(0.6, |b| b[1][0] - b[0][0]),
                blade,
                sharp,
                attack: living.attribute_value(&*host, "minecraft:attack_damage").unwrap_or(3.0) as f32,
                armor: living.attribute_value(&*host, "minecraft:armor").unwrap_or(0.0),
                level: entity.level(&*host),
                target: host.mob(entity).and_then(|mb| mb.target(&*host)).and_then(|t| {
                    let e = t.entity();
                    let alive = host.living(e).and_then(|l| l.health(&*host)).unwrap_or(0.0) > 0.0;
                    let height = e.bounding_box(&*host).map_or(1.8, |b| b[1][1] - b[0][1]);
                    alive.then(|| e.position(&*host).map(|p| (e.id(), p, height))).flatten()
                }),
                target_box: host.mob(entity).and_then(|mb| mb.target(&*host)).and_then(|t| {
                    let e = t.entity();
                    if e.kind(&*host).map(|k| k.id(&*host)).as_deref() == Some("minecraft:player") {
                        None
                    } else {
                        e.bounding_box(&*host)
                    }
                }),
                wet: entity.is_in_water(&*host).unwrap_or(false),
                held: held.clone().unwrap_or_default(),
                trident: held.as_deref() == Some("minecraft:trident"),
            },
        );
    }

    let mut hits: Vec<Hit> = Vec::new();
    let mut lunges: Vec<(EntityRef, V3)> = Vec::new();
    // Velocities set outright on mobs: a skeleton's hop back, a witch's step away.
    let mut hops: Vec<(EntityRef, V3)> = Vec::new();
    // Pass 4: blink teleports (where, and the way it then faces).
    let mut blinks: Vec<(EntityRef, V3, f32)> = Vec::new();
    let mut moves_out: Vec<(MobMove, V3, Option<mod_api::LevelRef>)> = Vec::new();
    let mut bitten_free: Vec<(PlayerRef, V3)> = Vec::new();
    {
        let mut guard = combat();
        let s = &mut *guard;
        for id in &gone {
            if let Some(m) = s.mobs.remove(id) {
                if let Some(v) = m.active.and_then(|a| a.victim) {
                    release(s, v);
                }
            }
        }
        let player_boxes: Vec<(u32, u128, [V3; 2], V3, bool)> =
            snaps.iter().filter(|sn| sn.alive).map(|sn| (sn.entity.id(), sn.uuid, sn.bbox, sn.pos, sn.on_ground)).collect();
        let mob_ids: Vec<u32> = s.mobs.keys().copied().collect();
        for id in mob_ids {
            let Some(sn) = mob_snaps.get(&id) else {
                if let Some(m) = s.mobs.get_mut(&id) {
                    m.poise.tick(now);
                }
                continue;
            };
            let Some(m) = s.mobs.get_mut(&id) else { continue };
            m.poise.tick(now);
            if !m.sized || s.tick % 100 == 0 {
                let max = poise::mob_max(&m.kind, sn.baby, sn.armor);
                m.poise.set_max(max);
                m.sized = true;
            }
            let family = m.family;
            // Pick a move: the family's choice from the distance to its target.
            if m.active.is_none() {
                if let (Some(f), Some((tid, tpos, theight))) = (family, sn.target) {
                    // A mob that is down itself does nothing (`ragdoll`); a target that is down is
                    // stomped.
                    if now >= m.next_ready && !m.staggered(now) && !crate::ragdoll::server::is_down(id) {
                        let dist = ((tpos[0] - sn.pos[0]).powi(2) + (tpos[2] - sn.pos[2]).powi(2)).sqrt();
                        if dist <= f.decide_range() && (tpos[1] - sn.pos[1]).abs() <= f.max_rise() {
                            let roll = s.rng.get_or_insert_with(|| Rng::new(now as u64)).f() as f32;
                            let down = crate::ragdoll::server::is_down(tid);
                            let Some(m) = s.mobs.get_mut(&id) else { continue };
                            let crossbow = sn.held == "minecraft:crossbow";
                            // A pillager's (or crossbow piglin's) special is being cornered.
                            let special = if f == Family::Pillager || (f == Family::Piglin && crossbow) { m.cornered } else { now >= m.special_ready };
                            // A size-1 slime is harmless, as vanilla's.
                            let tiny = f == Family::Slime && sn.width < 0.6;
                            match (!tiny).then(|| moves::choose_with(f, dist, roll, special, sn.trident, crossbow, down)).flatten() {
                                Some(mv) => {
                                    let mut stretch = f.slowness();
                                    if f == Family::Drowned && sn.wet {
                                        stretch *= 0.8;
                                    }
                                    if sn.baby {
                                        stretch *= 0.75;
                                    }
                                    let mut a = Active::new(mv, now, yaw_towards(sn.pos, tpos), tid, stretch);
                                    // The arms aim at its chest (a stomp is all leg, a throw
                                    // all flask); a throw marks the target's feet.
                                    let chosen = moves::get(mv);
                                    if chosen.throw.is_some() {
                                        a.mark = Some(tpos);
                                    } else if chosen.flee {
                                        a.retreat = Some(flee_point(sn.pos, tpos));
                                    } else if chosen.dash.is_some() {
                                        // A vex's line: at the target's chest.
                                        a.mark = Some(add(tpos, [0.0, theight * 0.6, 0.0]));
                                    } else if mv != MoveId::Stomp {
                                        let size = if sn.baby { 0.5 } else { f.render_scale() };
                                        let shoulder = sn.pos[1] + moves::SHOULDER * size;
                                        a.drop = moves::arm_drop(shoulder, tpos[1] + moves::CHEST * theight, moves::ARM_REACH * size) * moves::get(mv).aim;
                                    }
                                    m.active = Some(a);
                                }
                                // Nothing from here: think again in half a second.
                                None => m.next_ready = now + 10,
                            }
                        }
                    }
                }
            }
            let Some(m) = s.mobs.get_mut(&id) else { continue };
            // A vex between charges circles its target (its goal holds it, so vanilla's own
            // unannounced charge never runs).
            if family == Some(Family::Vex) {
                match sn.target {
                    Some((_, tpos, theight)) => {
                        m.hold_until = now + 10;
                        if m.active.is_none() {
                            let eye = add(tpos, [0.0, theight * 0.9, 0.0]);
                            let body = add(sn.pos, [0.0, 0.4, 0.0]);
                            hops.push((sn.entity, vex_steer(body, vex_orbit_point(eye, now, id))));
                        }
                    }
                    None => m.hold_until = 0,
                }
            }
            let Some(mut a) = m.active.take() else { continue };
            // Knocked down mid-move (injury Phase 3): the move is over, and a hold lets go.
            if a.mv != MoveId::Stagger && crate::ragdoll::server::is_down(id) {
                if let Some(v) = a.victim {
                    release(s, v);
                }
                continue;
            }
            let mv = moves::get(a.mv);
            if a.blade.is_none() {
                a.blade = Some(sn.blade);
                a.sharp = sn.sharp;
            }
            let reach = if family == Some(Family::Enderman) {
                // Its long arms, as a blade along each forearm.
                Reach::new(super::beasts::ENDER_ARM, true)
            } else {
                Reach::new(f64::from(a.blade.unwrap_or(0.0)), mv.item_pitch != 0.0 && a.blade.unwrap_or(0.0) > 0.0)
            };
            let t1 = a.t(now);
            let t0 = a.t(now - 1).max(0.0);
            // Through most of the wind-up it keeps turning to its target; then it commits.
            a.aim = None;
            if !matches!(a.mv, MoveId::Stagger | MoveId::Hold) && t1 < mv.commit_at() {
                if let Some((_, tpos, theight)) = sn.target {
                    a.facing = yaw_towards(sn.pos, tpos);
                    a.aim = Some(tpos);
                    if mv.throw.is_some() {
                        a.mark = Some(tpos);
                    }
                    if mv.dash.is_some() {
                        a.mark = Some(add(tpos, [0.0, theight * 0.6, 0.0]));
                    }
                }
            }
            let scale_ = if sn.baby {
                0.5
            } else if matches!(family, Some(Family::Slime | Family::MagmaCube)) {
                // A slime's moves grow with it (a size-1 slime is 0.52 wide).
                (sn.width / 0.52 / 2.0).max(0.5)
            } else {
                family.map_or(1.0, Family::render_scale)
            };
            let frame = Frame { feet: sn.pos, yaw_deg: f64::from(a.facing), scale: scale_, drop: a.drop, aim: 0.0, hips: false };
            let eye = add(sn.pos, [0.0, 1.6 * scale_, 0.0]);
            // Cues: the growl as the wind-up starts, a bell for an unblockable one, the whoosh.
            if a.sounded == 0 && a.mv != MoveId::Stagger && a.mv != MoveId::Hold {
                a.sounded = 1;
                let pitch = if matches!(a.mv, MoveId::Slam | MoveId::AxeSlam | MoveId::AxeCombo) { 0.75 } else { 1.15 };
                if let Some(f) = family {
                    s.sounds.push(Sound::At { pos: eye, sound: f.growl(), volume: 1.0, pitch });
                }
                if mv.unblockable {
                    s.sounds.push(Sound::At { pos: eye, sound: "minecraft:block.bell.use", volume: 0.9, pitch: 1.6 });
                }
            }
            if a.sounded == 1 && t1 >= mv.strike_at() && (!mv.windows.is_empty() || mv.dash.is_some()) {
                a.sounded = 2;
                s.sounds.push(Sound::At { pos: eye, sound: "minecraft:entity.player.attack.sweep", volume: 0.7, pitch: 0.65 });
            }
            if !a.lunged && mv.lunge > 0.0 && t1 >= mv.strike_at() - 2.0 {
                a.lunged = true;
                let gap = sn.target.map(|(_, tpos, _)| flat_dist(sn.pos, tpos));
                let push = lunge_push(frame.forward(), mv.lunge * scale_, gap);
                if mv.leap > 0.0 {
                    // Pass 4: a pounce or a hop leaves the ground (set outright, so it flies).
                    hops.push((sn.entity, [push[0] * LEAP_CARRY, mv.leap, push[2] * LEAP_CARRY]));
                    s.sounds.push(Sound::At { pos: eye, sound: family.map_or("minecraft:entity.spider.step", |f| f.growl()), volume: 0.8, pitch: 1.2 });
                } else {
                    lunges.push((sn.entity, push));
                }
            }
            // Pass 4: an enderman's blink: gone in a flicker, and behind its target.
            if mv.blink > 0.0 && a.mv == mv.id && !a.hopped && t1 >= mv.blink {
                a.hopped = true;
                if let Some((_, tpos, _)) = sn.target {
                    let side = if id % 2 == 0 { 1.0 } else { -1.0 };
                    let to = super::beasts::blink_point(sn.pos, tpos, side);
                    s.flashes.push(Flash { kind: net::FLASH_BLINK, x: sn.pos[0], y: sn.pos[1] + 1.4, z: sn.pos[2] });
                    s.flashes.push(Flash { kind: net::FLASH_BLINK, x: to[0], y: to[1] + 1.4, z: to[2] });
                    s.sounds.push(Sound::At { pos: sn.pos, sound: "minecraft:entity.enderman.teleport", volume: 1.0, pitch: 1.0 });
                    s.sounds.push(Sound::At { pos: to, sound: "minecraft:entity.enderman.teleport", volume: 1.0, pitch: 1.1 });
                    a.facing = yaw_towards(to, tpos);
                    blinks.push((sn.entity, to, a.facing));
                }
            }
            // The arcs.
            let attack = sn.attack * family.map_or(1.0, |f| f.damage());
            for (wi, w) in mv.windows.iter().enumerate() {
                if t1 < w.from || t0 > w.to {
                    continue;
                }
                let pieces = anim::sweep(mv, w, t0, t1, &frame, reach);
                if pieces.is_empty() {
                    continue;
                }
                // Players. A defender's or an animal's arcs only catch the player it is fighting.
                let bystanders = family.is_none_or(Family::hits_bystanders);
                for &(pid, uuid, bbox, ppos, _) in &player_boxes {
                    if a.hit[wi].contains(&pid) || len(sub(ppos, sn.pos)) > 7.0 {
                        continue;
                    }
                    if !bystanders && sn.target.map(|t| t.0) != Some(pid) {
                        continue;
                    }
                    let Some((point, dir)) = anim::first_contact(&pieces, bbox, 0.1) else { continue };
                    let Some(p) = s.players.get_mut(&uuid) else { continue };
                    if p.creative || now < p.roll_iframes_until {
                        continue;
                    }
                    a.hit[wi].insert(pid);
                    if mv.grab {
                        if p.grabbed_by.is_none() {
                            p.grabbed_by = Some(id);
                            p.struggle = 0;
                            p.guard.since = None;
                            let mut hold = Active::new(MoveId::Hold, now, a.facing, pid, a.stretch);
                            hold.drop = a.drop;
                            hold.victim = Some(pid);
                            hold.sounded = 3;
                            s.sounds.push(Sound::At { pos: point, sound: "minecraft:entity.zombie.attack_iron_door", volume: 0.6, pitch: 1.4 });
                            a = hold;
                        }
                        break;
                    }
                    let kind = if mv.kind == StrikeKind::Blunt && a.sharp { StrikeKind::Cut } else { mv.kind };
                    let mut amount = attack * mv.damage;
                    let mut poise_dmg = mv.poise;
                    let mut shove = mv.shove;
                    let to_attacker = horizontal(sub(sn.pos, ppos));
                    match defense::decide(p.guard, now, p.facing, to_attacker, mv.fast, mv.unblockable, true) {
                        Defense::Open => {}
                        Defense::Parry => {
                            s.flashes.push(Flash { kind: net::FLASH_PARRY, x: point[0], y: point[1], z: point[2] });
                            s.sounds.push(Sound::At { pos: point, sound: "minecraft:item.shield.block", volume: 1.0, pitch: 1.3 });
                            s.sounds.push(Sound::At { pos: point, sound: "minecraft:block.anvil.place", volume: 0.5, pitch: 1.8 });
                            if let Some(me) = s.mobs.get_mut(&id) {
                                me.poise.hit(poise::PARRY, now, poise::MOB_STAGGER);
                            }
                            a = Active::new(MoveId::Stagger, now, a.facing, 0, 1.0);
                            break;
                        }
                        Defense::Block { through, shield } => {
                            let cost = stamina::block_cost(amount, shield) * mv.guard_cost;
                            if p.stamina.take_block(cost) > 0.0 {
                                amount *= defense::BROKEN_THROUGH;
                                p.guard.since = None;
                                poise_dmg = poise::PARRY;
                                s.flashes.push(Flash { kind: net::FLASH_GUARD_BREAK, x: point[0], y: point[1], z: point[2] });
                                s.sounds.push(Sound::At { pos: point, sound: "minecraft:item.shield.break", volume: 1.0, pitch: 1.0 });
                            } else {
                                amount *= through;
                                poise_dmg *= 0.4;
                                shove *= 0.6;
                                s.flashes.push(Flash { kind: net::FLASH_BLOCK, x: point[0], y: point[1], z: point[2] });
                                let snd = if shield { "minecraft:item.shield.block" } else { "minecraft:entity.player.attack.strong" };
                                s.sounds.push(Sound::At { pos: point, sound: snd, volume: 0.9, pitch: 1.4 });
                            }
                        }
                    }
                    let Some(p) = s.players.get_mut(&uuid) else { continue };
                    // Phase 3: a heavy hit on a body already staggered knocks it flat.
                    if p.poise.staggered(now) && poise_dmg >= KNOCKDOWN_POISE {
                        crate::ragdoll::server::knock(pid, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, scale(dir, 0.35));
                    }
                    if p.poise.hit(poise_dmg, now, poise::PLAYER_STAGGER) {
                        s.flashes.push(Flash { kind: net::FLASH_STAGGER, x: point[0], y: point[1], z: point[2] });
                    }
                    if matches!(a.mv, MoveId::Slam | MoveId::Stomp | MoveId::AxeSlam) {
                        s.sounds.push(Sound::At { pos: point, sound: "minecraft:entity.zombie.attack_wooden_door", volume: 0.7, pitch: 0.9 });
                    }
                    let mut hit = Hit::melee(pid, id, amount, StrikeContact { point, dir, kind, force: amount });
                    // A shove straight back from the mob, a little up (a skeleton's bash or kick).
                    if shove > 0.0 {
                        let mut v = shove_velocity(sn.pos, ppos, shove);
                        // Pass 4: a hoglin's tusks, a ravager's ram fling you up as well.
                        if mv.toss > 0.0 {
                            v[1] = v[1].max(mv.toss * (shove / mv.shove.max(1e-6)));
                        }
                        hit.shove = Some(v);
                        s.sounds.push(Sound::At { pos: point, sound: "minecraft:entity.player.attack.knockback", volume: 0.9, pitch: 0.8 });
                    }
                    hit.effect = family.and_then(Family::on_hit);
                    hits.push(hit);
                }
                // Pass 5: the mob it is fighting (a zombie's villager, a golem's zombie): vanilla's
                // melee is cancelled, so the arcs land it.
                if let (Some((tid, _, _)), Some(tb), true) = (sn.target, sn.target_box, a.mv == mv.id) {
                    if !a.hit[wi].contains(&tid) {
                        if let Some((point, dir)) = anim::first_contact(&pieces, tb, 0.1) {
                            a.hit[wi].insert(tid);
                            let amount = attack * mv.damage;
                            let kind = if mv.kind == StrikeKind::Blunt && a.sharp { StrikeKind::Cut } else { mv.kind };
                            let mut hit = Hit::melee(tid, id, amount, StrikeContact { point, dir, kind, force: amount });
                            if mv.shove > 0.0 {
                                let mut v = shove_velocity(sn.pos, [point[0], tb[0][1], point[2]], mv.shove);
                                if mv.toss > 0.0 {
                                    v[1] = v[1].max(mv.toss);
                                }
                                hit.shove = Some(v);
                            }
                            hit.effect = family.and_then(Family::on_hit);
                            if let Some(victim) = s.mobs.get_mut(&tid) {
                                if victim.poise.hit(mv.poise, now, poise::MOB_STAGGER) {
                                    s.flashes.push(Flash { kind: net::FLASH_STAGGER, x: point[0], y: point[1], z: point[2] });
                                }
                            }
                            hits.push(hit);
                        }
                    }
                }
                if a.mv == MoveId::Stagger || a.mv == MoveId::Hold {
                    break;
                }
            }
            // A vex's charge: halted through the wind-up, then a dash along its locked line that
            // strikes the first player it meets (a roll lets it fly on through).
            if let (Some((d0, d1)), true) = (mv.dash, a.mv == mv.id) {
                let body = add(sn.pos, [0.0, 0.4, 0.0]);
                if t1 < d0 {
                    // Holding still, drawing back a touch from its line.
                    let back = a.mark.map_or([0.0; 3], |mk| scale(norm(sub(body, mk)), 0.02));
                    hops.push((sn.entity, back));
                } else if !a.dash_done {
                    let fwd = frame.forward();
                    let dir = *a.dash_dir.get_or_insert_with(|| a.mark.map_or(fwd, |mk| norm(sub(mk, body))));
                    if t0 >= d1 {
                        a.dash_done = true;
                        hops.push((sn.entity, scale(dir, 0.1)));
                    } else {
                        let step = scale(dir, moves::VEX_DASH_SPEED);
                        let mut struck = None;
                        for &(pid, uuid, bbox, ppos, _) in &player_boxes {
                            if a.hit[0].contains(&pid) {
                                continue;
                            }
                            if let Some(point) = dash_contact(body, step, bbox) {
                                struck = Some((pid, uuid, ppos, point));
                                break;
                            }
                        }
                        if let Some((pid, uuid, ppos, point)) = struck {
                            a.hit[0].insert(pid);
                            match strike_player(s, now, id, uuid, pid, mv, attack * mv.damage, sn.pos, ppos, point, dir) {
                                Struck::Missed => {}
                                Struck::Parried => {
                                    hops.push((sn.entity, scale(dir, -0.4)));
                                    a = Active::new(MoveId::Stagger, now, a.facing, 0, 1.0);
                                }
                                Struck::Landed(hit) => {
                                    a.dash_done = true;
                                    hops.push((sn.entity, scale(dir, -0.25)));
                                    s.sounds.push(Sound::At { pos: point, sound: "minecraft:entity.vex.hurt", volume: 0.8, pitch: 1.4 });
                                    hits.push(hit);
                                }
                            }
                        }
                        if a.mv == mv.id && !a.dash_done {
                            hops.push((sn.entity, step));
                        }
                    }
                }
            }
            // The brute's slam: a shockwave where the axe meets the ground, for whoever stands on it.
            if mv.quake > 0.0 && !a.quaked && a.mv == mv.id {
                if let Some((wi, w)) = mv.windows.iter().enumerate().last() {
                    if t1 >= w.to - 1.0 {
                        a.quaked = true;
                        let tip = anim::striker(&frame, &mv.aimed_at(w.to, frame.drop), w.side, true, reach).tip;
                        let at = [tip[0], sn.pos[1], tip[2]];
                        s.flashes.push(Flash { kind: net::FLASH_QUAKE, x: at[0], y: at[1] + 0.05, z: at[2] });
                        s.sounds.push(Sound::At { pos: at, sound: "minecraft:block.anvil.land", volume: 0.8, pitch: 0.5 });
                        s.sounds.push(Sound::At { pos: at, sound: "minecraft:entity.generic.explode", volume: 0.45, pitch: 1.5 });
                        // Pass 5: a defender's quake spares players it isn't fighting, and catches
                        // the mob it is (a golem's pound under a zombie).
                        let bystanders = family.is_none_or(Family::hits_bystanders);
                        if let (Some((tid, _, _)), Some(tb)) = (sn.target, sn.target_box) {
                            let feet = [(tb[0][0] + tb[1][0]) * 0.5, tb[0][1], (tb[0][2] + tb[1][2]) * 0.5];
                            if !a.hit[wi].contains(&tid) && in_quake(at, feet, mv.quake, (feet[1] - at[1]).abs() < 0.4) {
                                a.hit[wi].insert(tid);
                                let amount = attack * mv.damage * QUAKE_SHARE;
                                let up = norm(add(sub([feet[0], at[1], feet[2]], at), [0.0, 0.6, 0.0]));
                                let mut hit = Hit::melee(tid, id, amount, StrikeContact { point: add(feet, [0.0, 0.15, 0.0]), dir: up, kind: StrikeKind::Blunt, force: amount });
                                let mut v = shove_velocity(at, feet, 0.45);
                                v[1] = v[1].max(mv.toss);
                                hit.shove = Some(v);
                                hits.push(hit);
                            }
                        }
                        for &(pid, uuid, _, ppos, grounded) in &player_boxes {
                            if a.hit[wi].contains(&pid) || !in_quake(at, ppos, mv.quake, grounded) {
                                continue;
                            }
                            if !bystanders && sn.target.map(|t| t.0) != Some(pid) {
                                continue;
                            }
                            let Some(p) = s.players.get_mut(&uuid) else { continue };
                            if p.creative || now < p.roll_iframes_until {
                                continue;
                            }
                            a.hit[wi].insert(pid);
                            let amount = attack * mv.damage * QUAKE_SHARE;
                            if p.poise.staggered(now) {
                                crate::ragdoll::server::knock(pid, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, [0.0, 0.3, 0.0]);
                            }
                            if p.poise.hit(QUAKE_POISE, now, poise::PLAYER_STAGGER) {
                                s.flashes.push(Flash { kind: net::FLASH_STAGGER, x: ppos[0], y: ppos[1] + 1.2, z: ppos[2] });
                            }
                            let up = norm(add(sub([ppos[0], at[1], ppos[2]], at), [0.0, 0.6, 0.0]));
                            let point = add(ppos, [0.0, 0.15, 0.0]);
                            let mut hit = Hit::melee(pid, id, amount, StrikeContact { point, dir: up, kind: StrikeKind::Blunt, force: amount });
                            hit.shove = Some(shove_velocity(at, ppos, 0.45));
                            hits.push(hit);
                        }
                    }
                }
            }
            // A witch's throw: the release, then the splash on the mark.
            if let (Some((release, land)), Some(mark), true) = (mv.throw, a.mark, a.mv == mv.id) {
                if t0 < release && t1 >= release {
                    s.sounds.push(Sound::At { pos: eye, sound: "minecraft:entity.witch.throw", volume: 1.0, pitch: 0.9 });
                    let away = sub([sn.pos[0], 0.0, sn.pos[2]], [mark[0], 0.0, mark[2]]);
                    let away = if len(away) > 0.1 { norm(away) } else { scale(frame.forward(), -1.0) };
                    a.retreat = Some(add(sn.pos, scale(away, RETREAT)));
                    hops.push((sn.entity, add(scale(away, 0.3), [0.0, 0.3, 0.0])));
                }
                if t0 < land && t1 >= land {
                    let harm = a.mv == MoveId::SplashHarm;
                    let kind = if harm { net::FLASH_SPLASH_HARM } else { net::FLASH_SPLASH_SLOW };
                    s.flashes.push(Flash { kind, x: mark[0], y: mark[1] + 0.05, z: mark[2] });
                    s.sounds.push(Sound::At { pos: mark, sound: "minecraft:entity.splash_potion.break", volume: 1.0, pitch: 1.0 });
                    for &(pid, uuid, _, ppos, _) in &player_boxes {
                        let d = ((ppos[0] - mark[0]).powi(2) + (ppos[2] - mark[2]).powi(2)).sqrt();
                        let Some(share) = moves::splash_share(d).filter(|_| (ppos[1] - mark[1]).abs() <= 2.0) else { continue };
                        let Some(p) = s.players.get(&uuid) else { continue };
                        if p.creative || now < p.roll_iframes_until {
                            continue;
                        }
                        let mut hit = Hit::melee(pid, id, 0.0, StrikeContact { point: ppos, dir: [0.0, -1.0, 0.0], kind: StrikeKind::Blunt, force: 0.0 });
                        hit.contact = None;
                        if harm {
                            hit.amount = SPLASH_HARM_DAMAGE * share as f32;
                            hit.damage_type = "minecraft:indirect_magic";
                        } else {
                            hit.effect = Some(("minecraft:slowness", (SPLASH_SLOW_TICKS as f64 * share) as i32, 1));
                        }
                        hits.push(hit);
                    }
                }
            }
            // A skeleton hops back from its target as the recovery starts.
            if mv.hop > 0.0 && !a.hopped && a.mv == mv.id && !mv.windows.is_empty() && t1 >= mv.recovery_from() {
                a.hopped = true;
                let back = scale(frame.forward(), -mv.hop);
                hops.push((sn.entity, [back[0], HOP_UP, back[2]]));
            }
            // Holds: the bite, or a broken hold.
            if a.mv == MoveId::Hold {
                if let Some(v) = a.victim {
                    let held = s.player_by_entity(v).and_then(|p| p.grabbed_by) == Some(id);
                    if a.broken || !held {
                        release(s, v);
                        if a.broken {
                            if let Some(me) = s.mobs.get_mut(&id) {
                                me.poise.hit(poise::PARRY, now, 20);
                            }
                            if let Some(pv) = player_boxes.iter().find(|b| b.0 == v) {
                                bitten_free.push((player_of(&snaps, v), scale(norm(sub(pv.3, sn.pos)), 0.6)));
                            }
                            a = Active::new(MoveId::Stagger, now, a.facing, 0, 1.0);
                        } else {
                            a.victim = None;
                        }
                    } else if t0 < moves::BITE_AT && t1 >= moves::BITE_AT {
                        let head = player_boxes.iter().find(|b| b.0 == v).map(|b| b.2);
                        if let Some(bb) = head {
                            // The neck or a shoulder, from the front.
                            let side = if (now & 1) == 0 { 0.18 } else { -0.18 };
                            let left = frame.left();
                            let point = add([(bb[0][0] + bb[1][0]) / 2.0, bb[1][1] - 0.42, (bb[0][2] + bb[1][2]) / 2.0], scale(left, side));
                            let dir = scale(frame.forward(), 1.0);
                            let amount = attack * moves::HOLD.damage;
                            let hunger = if family == Some(Family::Husk) { 10.0 } else { 0.0 };
                            let mut hit = Hit::melee(v, id, amount, StrikeContact { point, dir: norm(dir), kind: StrikeKind::Stab, force: amount });
                            hit.hunger = hunger;
                            hits.push(hit);
                            s.flashes.push(Flash { kind: net::FLASH_BITE, x: point[0], y: point[1], z: point[2] });
                            s.sounds.push(Sound::At { pos: point, sound: "minecraft:entity.fox.bite", volume: 1.0, pitch: 0.6 });
                        }
                        release(s, v);
                        a.victim = None;
                    }
                }
            }
            // The end of a move, and the chained backhand.
            let done = a.t(now) >= moves::get(a.mv).length();
            let Some(m) = s.mobs.get_mut(&id) else { continue };
            if done {
                let roll = s.rng.get_or_insert_with(|| Rng::new(now as u64)).f();
                let chain = a.mv == MoveId::Swipe && roll < 0.4;
                let (least, extra) = family.map_or((8, 14), Family::pause);
                let gap = least + (roll * extra as f64) as i64;
                if a.mv == MoveId::Grab || a.mv == MoveId::Hold {
                    m.special_ready = now + 120;
                }
                if a.mv == MoveId::AxeSlam {
                    m.special_ready = now + SLAM_COOLDOWN;
                }
                if let Some(cool) = super::beasts::special_cooldown(a.mv) {
                    m.special_ready = now + cool;
                }
                // Pass 5: a bee that stung is spent, as vanilla's.
                if a.mv == MoveId::BeeSting && a.hit.iter().any(|h| !h.is_empty()) {
                    m.special_ready = i64::MAX;
                }
                // A pillager's flight: still close at its end means cornered, and it looks again
                // straight away; a shove spends that.
                let mut gap = gap;
                if a.mv == MoveId::Flee {
                    m.cornered = sn.target.is_some_and(|(_, tpos, _)| flat_dist(sn.pos, tpos) < moves::CORNERED);
                    gap = 2;
                }
                if a.mv == MoveId::CrossbowShove {
                    m.cornered = false;
                }
                m.next_ready = now + gap;
                m.active = chain.then(|| {
                    let mut next = Active::new(MoveId::SwipeBack, now, a.facing, a.target, a.stretch);
                    next.drop = a.drop;
                    next
                });
            } else {
                m.active = Some(a);
            }
        }
        // Who needs to hear about which move.
        for (&id, m) in s.mobs.iter_mut() {
            // Facing in 4-degree steps, so a tracking wind-up keeps the client's pose turned.
            // The mark in quarter blocks, so a witch's ring follows its target.
            let current = m.active.as_ref().map(|a| {
                let mk = a.mark.unwrap_or([0.0; 3]);
                (a.mv as u8, a.start, (a.facing / 4.0).round() as i32, (mk[0] * 4.0).round() as i32, (mk[1] * 4.0).round() as i32, (mk[2] * 4.0).round() as i32)
            });
            let current_or_none = current.unwrap_or((0, 0, 0, 0, 0, 0));
            if m.sent.unwrap_or((0, 0, 0, 0, 0, 0)) == current_or_none {
                continue;
            }
            m.sent = Some(current_or_none);
            let Some(sn) = mob_snaps.get(&id) else { continue };
            let mm = match &m.active {
                Some(a) => MobMove {
                    entity: id as i32,
                    id: a.mv as u8,
                    started: a.start,
                    facing: a.facing,
                    blade: a.blade.unwrap_or(sn.blade),
                    stretch: a.stretch,
                    held: sn.held.clone(),
                    drop: a.drop,
                    mark_x: a.mark.map_or(0.0, |p| p[0]),
                    mark_y: a.mark.map_or(0.0, |p| p[1]),
                    mark_z: a.mark.map_or(0.0, |p| p[2]),
                    hold: 0.0,
                    gear: String::new(),
                    chain: false,
                },
                None => MobMove { entity: id as i32, ..MobMove::default() },
            };
            moves_out.push((mm, sn.pos, sn.level));
        }
        let _ = mob_snaps.values().map(|m| m.id).count();
    }

    // ---- world writes ----
    for (e, on) in slow {
        set_slow(host, e, on);
    }
    for e in unsprint {
        if let Some(l) = host.living(e) {
            l.set_sprinting(host, false);
        }
    }
    // A player's own client moves them, so their velocity is set through the player
    // (`EntityRef::set_velocity` refuses players).
    for (e, player) in pin {
        let v = e.velocity(&*host).unwrap_or([0.0; 3]);
        player.set_velocity(host, [0.0, v[1].min(0.0), 0.0]);
    }
    // The lunge replaces the walk-in's own speed, so the slide stops where `lunge_push` meant
    // (adding to it carried a grabbing zombie past its target).
    for (e, push) in lunges {
        let v = e.velocity(&*host).unwrap_or([0.0; 3]);
        e.set_velocity(host, [push[0], v[1].max(0.0) + 0.05, push[2]]);
    }
    for (e, to, yaw) in blinks {
        let _ = e.teleport_to(host, to, Some([yaw, 0.0]));
    }
    for (e, v) in hops {
        e.set_velocity(host, v);
    }
    for (player, push) in bitten_free {
        player.set_velocity(host, [push[0], 0.25, push[2]]);
    }
    for hit in hits {
        land(host, &snaps, hit);
    }
    let pswing::Out { hits: swing_hits, pushes, moves: swing_moves } = swings;
    for (player, v) in pushes {
        player.set_velocity(host, v);
    }
    for hit in swing_hits {
        land(host, &snaps, hit);
    }
    moves_out.extend(swing_moves);
    // ---- pass 4: mobs' shots: held for their telegraph, met by guards ----
    shots::run(host, &snaps, now);

    // ---- evoker fangs: where and when each bites, for the cracks drawn ahead of it ----
    let fresh = std::mem::take(&mut combat().fangs_new);
    let mut fangs: Vec<(net::Fang, Option<mod_api::LevelRef>)> = Vec::new();
    for id in fresh {
        let Some(e) = host.entity(id) else { continue };
        let Some(pos) = e.position(&*host) else { continue };
        let level = e.level(&*host);
        let yaw = e.rotation(&*host).map_or(0.0, |r| r[0]);
        // Its warm-up, as saved (`EvokerFangs` saves "Warmup"); it has not ticked yet.
        let warmup = e
            .nbt(host)
            .and_then(|c| match c.get(&"Warmup".into()) {
                Some(Tag::Int(v)) => Some(i64::from(*v)),
                _ => None,
            })
            .unwrap_or(0);
        fangs.push((net::Fang { x: pos[0], y: pos[1], z: pos[2], yaw, bite: fang_bite(now, warmup) }, level));
    }
    if let (Some(sync), false) = (net::FANGS.get(), fangs.is_empty()) {
        for sn in &snaps {
            let level = sn.entity.level(&*host);
            let near: Vec<net::Fang> =
                fangs.iter().filter(|(f, l)| *l == level && len(sub([f.x, f.y, f.z], sn.pos)) < MOVE_RANGE).map(|(f, _)| f.clone()).collect();
            if !near.is_empty() {
                let _ = sync.send(host, sn.player, &net::Fangs { fangs: near });
            }
        }
    }
    let (flashes, sounds) = {
        let mut s = combat();
        (std::mem::take(&mut s.flashes), std::mem::take(&mut s.sounds))
    };
    for Sound::At { pos, sound, volume, pitch } in sounds {
        if let Some(level) = snaps.iter().find_map(|sn| sn.entity.level(&*host)) {
            level.play_sound(host, sound, pos, SoundSource::Hostile, volume, pitch);
        }
    }
    if let Some(sync) = net::FLASHES.get() {
        if !flashes.is_empty() {
            for sn in &snaps {
                let near: Vec<Flash> = flashes.iter().filter(|f| len(sub([f.x, f.y, f.z], sn.pos)) < MOVE_RANGE).cloned().collect();
                if !near.is_empty() {
                    let _ = sync.send(host, sn.player, &net::Flashes { flashes: near });
                }
            }
        }
    }
    if let Some(sync) = net::MOB_MOVES.get() {
        if !moves_out.is_empty() {
            for sn in &snaps {
                let level = sn.entity.level(&*host);
                let near: Vec<MobMove> =
                    moves_out.iter().filter(|(_, pos, l)| *l == level && len(sub(*pos, sn.pos)) < MOVE_RANGE).map(|(m, _, _)| m.clone()).collect();
                if !near.is_empty() {
                    let _ = sync.send(host, sn.player, &MobMoves { moves: near });
                }
            }
        }
    }
    if let Some(sync) = net::SELF_STATE.get() {
        for (p, state) in self_states {
            let _ = sync.send(host, p, &state);
        }
    }
}

/// How a strike that isn't an arm's arc (a vex's dash) went.
enum Struck {
    /// Rolled through, or a Creative player: nothing happened.
    Missed,
    /// Parried: the attacker staggers.
    Parried,
    /// It lands (blocked or not): the hit to land.
    Landed(Hit),
}

/// A strike that isn't an arm's arc meets a player: a roll dodges it, and a guard blocks or
/// parries it as it would an arc. `from` is where the attacker is.
#[allow(clippy::too_many_arguments)]
fn strike_player(s: &mut Combat, now: i64, attacker: u32, uuid: u128, pid: u32, mv: &moves::Move, amount: f32, from: V3, ppos: V3, point: V3, dir: V3) -> Struck {
    let Some(p) = s.players.get_mut(&uuid) else { return Struck::Missed };
    if p.creative || now < p.roll_iframes_until {
        return Struck::Missed;
    }
    let mut amount = amount;
    let mut poise_dmg = mv.poise;
    let mut flashes: Vec<(u8, &'static str, f32)> = Vec::new();
    match defense::decide(p.guard, now, p.facing, horizontal(sub(from, ppos)), mv.fast, mv.unblockable, true) {
        Defense::Open => {}
        Defense::Parry => {
            s.flash(net::FLASH_PARRY, point);
            s.sound(point, "minecraft:item.shield.block", 1.0, 1.3);
            s.sound(point, "minecraft:block.anvil.place", 0.5, 1.8);
            if let Some(me) = s.mobs.get_mut(&attacker) {
                me.poise.hit(poise::PARRY, now, poise::MOB_STAGGER);
            }
            return Struck::Parried;
        }
        Defense::Block { through, shield } => {
            let cost = stamina::block_cost(amount, shield) * mv.guard_cost;
            if p.stamina.take_block(cost) > 0.0 {
                amount *= defense::BROKEN_THROUGH;
                p.guard.since = None;
                poise_dmg = poise::PARRY;
                flashes.push((net::FLASH_GUARD_BREAK, "minecraft:item.shield.break", 1.0));
            } else {
                amount *= through;
                poise_dmg *= 0.4;
                let snd = if shield { "minecraft:item.shield.block" } else { "minecraft:entity.player.attack.strong" };
                flashes.push((net::FLASH_BLOCK, snd, 1.4));
            }
        }
    }
    let staggered = p.poise.hit(poise_dmg, now, poise::PLAYER_STAGGER);
    for (kind, sound, pitch) in flashes {
        s.flash(kind, point);
        s.sound(point, sound, 0.9, pitch);
    }
    if staggered {
        s.flash(net::FLASH_STAGGER, point);
    }
    Struck::Landed(Hit::melee(pid, attacker, amount, StrikeContact { point, dir, kind: mv.kind, force: amount }))
}

fn player_of(snaps: &[PlayerSnap], id: u32) -> PlayerRef {
    snaps.iter().find(|sn| sn.entity.id() == id).map(|sn| sn.player).expect("the snapshot holds every player it boxed")
}

fn release(s: &mut Combat, victim: u32) {
    if let Some(&u) = s.by_entity.get(&victim) {
        if let Some(p) = s.players.get_mut(&u) {
            p.grabbed_by = None;
            p.struggle = 0;
        }
    }
}

/// Land one hit: the contact goes to the injury system, the guard and poise were already decided.
fn land(host: &mut dyn ServerHost, snaps: &[PlayerSnap], hit: Hit) {
    let Some(victim) = host.entity(hit.victim) else { return };
    let attacker = host.entity(hit.attacker);
    if hit.amount > 0.0 {
        combat().ours = Some(hit.victim);
        if let Some(c) = hit.contact {
            contact::set(hit.victim, c);
        }
        // Our combos are timed by the moveset, not vanilla's hurt cooldown.
        victim.set_invulnerable_time(host, 0);
        let _ = victim.hurt(host, hit.damage_type, hit.amount, attacker, attacker);
        // Nor does it leave a mob invulnerable: how fast a weapon swings sets how often it hits
        // (pass 3), and the next arc, a second player's or a quake isn't swallowed.
        if !snaps.iter().any(|sn| sn.entity.id() == hit.victim) {
            victim.set_invulnerable_time(host, 0);
        }
        contact::clear(hit.victim);
        combat().ours = None;
    }
    let sn = snaps.iter().find(|sn| sn.entity.id() == hit.victim);
    if hit.hunger > 0.0 {
        if let Some(sn) = sn {
            sn.player.add_exhaustion(host, hit.hunger);
        }
    }
    // A player's own client moves them: their velocity is set through the player.
    if let (Some(v), Some(sn)) = (hit.shove, sn) {
        sn.player.set_velocity(host, v);
    }
    if let Some((id, ticks, amp)) = hit.effect {
        if let (Some(key), Some(living)) = (host.effect_key(id), host.living(victim)) {
            // No swirl of vanilla particles: the icon shows it.
            living.add_effect(host, &ActiveEffect::new(key, ticks, amp, false, false, true));
        }
    }
}

fn set_slow(host: &mut dyn ServerHost, entity: EntityRef, on: bool) {
    let (Some(living), Ok(id)) = (host.living(entity), Identifier::parse(STAGGER_SLOW)) else { return };
    living.remove_attribute_modifier(host, "minecraft:movement_speed", &id);
    if on {
        let m = AttributeModifier::new(id, -0.6, AttributeOperation::AddMultipliedTotal);
        living.add_attribute_modifier(host, "minecraft:movement_speed", m, ModifierLifetime::Transient);
    }
}

/// A held item's reach in texels and whether it cuts.
pub fn blade_of(item: Option<&str>) -> (f32, bool) {
    let Some(id) = item else { return (0.0, false) };
    let path = id.rsplit(':').next().unwrap_or(id);
    if path == "trident" || path.ends_with("spear") {
        (24.0, true)
    } else if path.ends_with("_sword") {
        (13.0, true)
    } else if path.ends_with("_axe") {
        (11.0, true)
    } else if path.ends_with("_shovel") || path.ends_with("_pickaxe") || path.ends_with("_hoe") || path == "mace" {
        (10.0, false)
    } else if path == "bow" || path == "crossbow" {
        // A bow-bash strikes with the bow's limb.
        (8.0, false)
    } else {
        (0.0, false)
    }
}

/// The armour a mob wears on its chest and legs, for the renderer (worn pieces follow vanilla's
/// pose, so an animated mob hides them).
pub fn worn(host: &dyn mod_api::Host, entity: EntityRef) -> [bool; 2] {
    let Some(l) = host.living(entity) else { return [false; 2] };
    let slot = |s: EquipmentSlot| l.equipment(host, s).is_some_and(|st| st.count() > 0);
    [slot(EquipmentSlot::Chest), slot(EquipmentSlot::Legs) || slot(EquipmentSlot::Feet)]
}

// ---- the goals' side --------------------------------------------------------------------------

/// What a goal wants to know about its mob's move this tick.
#[derive(Clone, Copy, Debug)]
pub struct GoalMove {
    pub mv: MoveId,
    /// Its timeline tick.
    #[allow(dead_code)]
    pub t: f32,
    /// The way it faces (degrees).
    pub facing: f32,
    /// The target's feet while it still tracks.
    pub aim: Option<V3>,
    /// Where it backs off to (a witch after a throw).
    pub retreat: Option<V3>,
}

pub struct GoalView {
    pub active: Option<GoalMove>,
    /// Held between moves too (a vex circling its target, steered by the server).
    pub hold: bool,
}

pub fn goal_view(id: u32, kind: &str, now: i64) -> GoalView {
    let mut s = combat();
    let m = s.mobs.entry(id).or_insert_with(|| MobCombat::new(kind));
    GoalView {
        active: m.active.as_ref().map(|a| GoalMove { mv: a.mv, t: a.t(now), facing: a.facing, aim: a.aim, retreat: a.retreat }),
        hold: now < m.hold_until,
    }
}

pub fn yaw_to(from: V3, to: V3) -> f32 {
    yaw_towards(from, to)
}

/// `/combat diagnostics`-style summary for the injury diagnostics line.
pub fn stats() -> String {
    let s = combat();
    let moving = s.mobs.values().filter(|m| m.active.is_some()).count();
    format!("Combat: {} players, {} mobs tracked, {} moving", s.players.len(), s.mobs.len(), moving)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lunge stops touching its target: full strength from far off, less up close, none when
    /// already touching, and never through the target.
    #[test]
    fn a_lunge_stops_at_its_target() {
        let f = [0.0, 0.0, 1.0];
        assert!((lunge_push(f, 0.8, Some(2.6))[2] - 0.8).abs() < 1e-9);
        assert!((lunge_push(f, 0.8, None)[2] - 0.8).abs() < 1e-9);
        for gap in [0.3, 0.6, 0.9, 1.3, 1.8, 2.2] {
            let slide = lunge_push(f, 0.8, Some(gap))[2] * SLIDE;
            assert!(slide >= 0.0 && gap - slide >= gap.min(LUNGE_STOP) - 1e-9, "gap {gap}: slides {slide:.2}");
        }
        assert_eq!(lunge_push(f, 0.8, Some(0.4))[2], 0.0);
    }

    #[test]
    fn a_pillager_runs_straight_away() {
        let to = flee_point([0.0, 64.0, 0.0], [0.0, 64.0, 2.0]);
        assert!((to[2] + moves::FLEE_DIST).abs() < 1e-9 && to[0].abs() < 1e-9);
        let on_top = flee_point([1.0, 64.0, 1.0], [1.0, 64.0, 1.0]);
        assert!((len(sub(on_top, [1.0, 64.0, 1.0])) - moves::FLEE_DIST).abs() < 1e-9);
    }

    /// A dash meets a player in its path, on the body; one to the side is passed by.
    #[test]
    fn a_dash_strikes_what_is_in_its_path() {
        let bbox = [[-0.3, 64.0, 2.7], [0.3, 65.8, 3.3]];
        let body = [0.0, 65.0, 2.0];
        let step = [0.0, 0.0, 1.0];
        let p = dash_contact(body, step, bbox).expect("hits");
        assert!(p[2] >= 2.7 - 1e-9 && p[1] > 64.0 && p[1] < 65.8);
        assert!(dash_contact([1.2, 65.0, 2.0], step, bbox).is_none(), "passes beside");
        assert!(dash_contact([0.0, 65.0, 0.0], step, bbox).is_none(), "not there yet");
    }

    #[test]
    fn a_vex_circles_its_target_at_its_cruise() {
        let eye = [0.0, 65.6, 0.0];
        for now in [0, 40, 90, 200] {
            let p = vex_orbit_point(eye, now, 7);
            let flat = ((p[0] - eye[0]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt();
            assert!((flat - VEX_ORBIT).abs() < 1e-9 && (p[1] - eye[1] - VEX_ORBIT_UP).abs() < 1e-9);
        }
        assert!(len(vex_steer([0.0; 3], [50.0, 0.0, 0.0])) <= VEX_CRUISE + 1e-9);
        assert!(len(vex_steer([0.0; 3], [0.5, 0.0, 0.0])) < VEX_CRUISE, "eases in");
    }

    #[test]
    fn a_shove_pushes_straight_back_and_a_little_up() {
        let v = shove_velocity([0.0, 64.0, 0.0], [0.0, 64.0, 2.0], 0.8);
        assert!((v[2] - 0.8).abs() < 1e-9 && v[0].abs() < 1e-9 && v[1] > 0.0);
        let same = shove_velocity([1.0, 64.0, 1.0], [1.0, 70.0, 1.0], 0.5);
        assert!(same.iter().all(|c| c.is_finite()));
    }

    #[test]
    fn a_jump_clears_the_shockwave() {
        let at = [0.0, 64.0, 0.0];
        assert!(in_quake(at, [1.0, 64.0, 1.0], 1.8, true));
        assert!(!in_quake(at, [1.0, 64.0, 1.0], 1.8, false), "in the air");
        assert!(!in_quake(at, [2.0, 64.0, 1.0], 1.8, true), "outside");
        assert!(!in_quake(at, [0.5, 66.5, 0.0], 1.8, true), "on a ledge above");
    }

    #[test]
    fn fangs_bite_after_their_warmup() {
        assert_eq!(fang_bite(100, 0), 108);
        assert_eq!(fang_bite(100, 5), 113);
        assert_eq!(fang_bite(100, -3), 108);
    }

    #[test]
    fn bows_bash_blunt_and_blades_cut() {
        assert_eq!(blade_of(Some("minecraft:bow")), (8.0, false));
        assert_eq!(blade_of(Some("minecraft:golden_axe")), (11.0, true));
        assert_eq!(blade_of(Some("minecraft:stone_sword")), (13.0, true));
    }
}
