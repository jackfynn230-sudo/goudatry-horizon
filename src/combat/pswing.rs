//! Combat pass 3: the player's own swings, on the server. The client sends the attack key's
//! presses (`on_attack`); they wait in `PlayerCombat::pending` (a press during a roll waits for
//! the roll to end, which makes it a roll attack), and `run` (from the server tick) starts,
//! times and sweeps each player's move. The arcs hurt what they pass through with the same
//! arc maths as the mobs' (`anim::sweep`); the moves are in `pmoves`.
//!
//! It is a child of `server`, for the combat state's private parts.

use super::*;
use crate::combat::pmoves::{self, Class, Flavour, Situation};

/// Input phases: a tap, a heavy's charge starting (the key held past `pmoves::HOLD`), and the
/// key let go after a charge.
pub const LIGHT: u8 = 0;
pub const HEAVY: u8 = 1;
pub const RELEASE: u8 = 2;
/// Moving in a swing's recovery: it ends.
pub const CANCEL: u8 = 3;
/// Stamina a heavy costs when it is let go.
pub const HEAVY_COST: f32 = 14.0;
/// Stamina a full charge drains each tick it is held on.
pub const CHARGE_DRAIN: f32 = 0.5;
/// How long a press waits (through a roll, say) before it is dropped.
const PENDING_TICKS: i64 = 14;
/// How far round a player an arc can reach anything (blocks).
const AROUND: f64 = 6.0;
/// The plunge's pose while still in the air (timeline ticks): the weapon driven down.
const PLUNGE_DIVE: f32 = 6.0;
/// A plunge gives up waiting for the ground after this long (water, a ledge it caught on).
const PLUNGE_GIVE_UP: i64 = 60;
/// Hit only when aimed at directly: friendly folk and their guards, armour stands.
const SPARED: &[&str] = &["minecraft:villager", "minecraft:wandering_trader", "minecraft:iron_golem", "minecraft:snow_golem", "minecraft:armor_stand"];

/// A press of the attack key.
#[derive(Clone, Debug)]
pub struct Input {
    pub phase: u8,
    /// The living thing under the crosshair, if any.
    pub target: Option<u32>,
    /// The view pitch (degrees, down positive).
    pub pitch: f32,
    pub at: i64,
}

/// A move the player is making.
#[derive(Clone, Debug)]
pub struct Swing {
    pub mv: MoveId,
    pub class: Class,
    pub flavour: Flavour,
    pub start: i64,
    pub stretch: f32,
    /// The timeline holds at `hold_at` while this is on: a heavy's charge (the key still held),
    /// a plunge still in the air.
    pub holding: bool,
    pub hold_at: f32,
    /// Ticks held at a heavy's charge point.
    pub held: f32,
    pub weak: bool,
    /// The next hit of the combo is wanted (tapped during this one).
    pub queued: bool,
    pub hit: Vec<HashSet<u32>>,
    /// What the crosshair was on (a spared kind is hit only then); a finisher's victim.
    pub target: Option<u32>,
    /// The swing's aim (`anim::Frame::aim`), radians, down positive; sent as `MobMove.drop`.
    pub drop: f32,
    /// It follows straight on from the last hit of its combo (drawn without easing in from
    /// standing).
    pub chained: bool,
    pub facing: f32,
    pub last_t: f32,
    pub lunged: bool,
    /// The one-off at the end is done: a finisher's blow, a plunge's or slam's shockwave.
    pub landed: bool,
    pub whooshed: bool,
    /// Where a plunge started from (its height makes it hit harder).
    pub from_y: f64,
    pub blade: f32,
    pub item: String,
}

impl Swing {
    /// Timeline ticks at game time `now`.
    pub fn t(&self, now: i64) -> f32 {
        let t = (now - self.start) as f32 / self.stretch.max(0.1);
        if self.holding { t.min(self.hold_at) } else { t }
    }
    /// The charge, 0 to 1.
    pub fn charge(&self) -> f32 {
        pmoves::charge(self.held)
    }
}

/// From the client: the attack key went (`net::AttackInput`).
pub fn on_attack(player: PlayerRef, phase: u8, target: i32, pitch: f32) {
    let mut s = combat();
    let now = s.now;
    let Some(p) = s.players.get_mut(&player.uuid()) else { return };
    if p.pending.len() < 6 {
        p.pending.push(Input { phase, target: (target >= 0).then_some(target as u32), pitch, at: now });
    }
}

/// Something near a swinging player that an arc could meet.
pub(super) struct Near {
    id: u32,
    kind: String,
    pos: V3,
    bbox: [V3; 2],
    /// A player: their uuid, and whether PvP lets this player hurt them.
    player: Option<(u128, bool)>,
    /// One of this player's own tamed animals.
    mine: bool,
}

/// What the world says about a player with a swing going or a press waiting.
pub(super) struct Ready {
    uuid: u128,
    player: PlayerRef,
    entity: EntityRef,
    pos: V3,
    look: V3,
    vel: V3,
    on_ground: bool,
    sprinting: bool,
    item: Option<String>,
    attack: f32,
    level: Option<mod_api::LevelRef>,
    around: Vec<Near>,
    /// What they wear and hold, for other clients to draw them mid-move.
    gear: String,
}

/// Read the world for the players that need it (before the lock).
pub(super) fn read(host: &dyn mod_api::Host, snaps: &[PlayerSnap]) -> Vec<Ready> {
    let want: Vec<u128> = {
        let s = combat();
        let now = s.now;
        // Swinging, a press waiting, rolling, a weapon's guard up, or a move still to stop.
        s.players
            .iter()
            .filter(|(_, p)| {
                p.swing.is_some()
                    || !p.pending.is_empty()
                    || now < p.roll_until + 2
                    || (p.guard.since.is_some() && !p.guard.shield)
                    || p.sent_swing.is_some()
            })
            .map(|(&u, _)| u)
            .collect()
    };
    let mut out = Vec::new();
    for sn in snaps.iter().filter(|sn| sn.alive && want.contains(&sn.uuid)) {
        let Some(living) = host.living(sn.entity) else { continue };
        let item = living.hand_item(host, Hand::Main).filter(|st| st.count() > 0).map(|st| st.item().id(host));
        let level = sn.entity.level(host);
        let mut around = Vec::new();
        if let Some(l) = level {
            let lo = sub(sn.pos, [AROUND, AROUND, AROUND]);
            let hi = add(sn.pos, [AROUND, AROUND, AROUND]);
            for e in l.entities_in(host, lo, hi).unwrap_or_default() {
                if e.id() == sn.entity.id() {
                    continue;
                }
                let Some(lv) = host.living(e) else { continue };
                if lv.health(host).unwrap_or(0.0) <= 0.0 {
                    continue;
                }
                let (Some(pos), Some(bbox)) = (e.position(host), e.bounding_box(host)) else { continue };
                let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
                let player = snaps.iter().find(|o| o.entity.id() == e.id()).map(|o| (o.uuid, sn.player.can_harm(host, o.player).unwrap_or(false)));
                let mine = lv.owner(host) == Some(sn.uuid);
                around.push(Near { id: e.id(), kind, pos, bbox, player, mine });
            }
        }
        out.push(Ready {
            uuid: sn.uuid,
            player: sn.player,
            entity: sn.entity,
            pos: sn.pos,
            look: sn.look,
            vel: sn.entity.velocity(host).unwrap_or([0.0; 3]),
            on_ground: sn.on_ground,
            sprinting: sn.sprinting,
            attack: living.attribute_value(host, "minecraft:attack_damage").unwrap_or(1.0) as f32,
            item,
            level,
            around,
            gear: crate::ragdoll::gear::encode(&crate::ragdoll::gear::read(host, sn.entity)),
        });
    }
    out
}

/// What a tick of swings wants written to the world.
#[derive(Default)]
pub(super) struct Out {
    pub hits: Vec<Hit>,
    /// Player velocities: lunges, the plunge's dive, a finisher's stand.
    pub pushes: Vec<(PlayerRef, V3)>,
    pub moves: Vec<(MobMove, V3, Option<mod_api::LevelRef>)>,
}

fn yaw_of(look: V3) -> f32 {
    yaw_towards([0.0; 3], look)
}

/// A view vector's pitch, degrees, down positive.
fn pitch_of(look: V3) -> f32 {
    (-look[1].clamp(-1.0, 1.0)).asin().to_degrees() as f32
}

/// The finisher's victim: a staggered hostile mob close in front.
fn finisher_target(s: &Combat, r: &Ready, now: i64) -> Option<u32> {
    let fwd = horizontal(r.look);
    r.around
        .iter()
        .filter(|n| n.player.is_none() && s.mobs.get(&n.id).is_some_and(|m| m.staggered(now)))
        .filter_map(|n| {
            let to = [n.pos[0] - r.pos[0], n.pos[2] - r.pos[2]];
            let d = (to[0] * to[0] + to[1] * to[1]).sqrt();
            let cos = if d < 1e-6 { 1.0 } else { (to[0] * fwd[0] + to[1] * fwd[1]) / d };
            (d <= pmoves::FINISH_RANGE && cos >= pmoves::FINISH_COS && (n.pos[1] - r.pos[1]).abs() < 1.5).then_some((n.id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// What a swing aims at: what the crosshair (or lock-on) was on, else the nearest hostile where
/// the player looks (up or down too: a mob on a ledge or down a slope) within reach.
fn aim_target(r: &Ready, given: Option<u32>) -> Option<u32> {
    if given.is_some_and(|id| r.around.iter().any(|n| n.id == id)) {
        return given;
    }
    let eye = add(r.pos, [0.0, 1.5, 0.0]);
    r.around
        .iter()
        .filter(|n| n.player.is_none() && is_hostile(&n.kind) && (n.pos[1] - r.pos[1]).abs() < 3.5)
        .filter_map(|n| {
            let mid = [n.pos[0], (n.bbox[0][1] + n.bbox[1][1]) * 0.5, n.pos[2]];
            let to = sub(mid, eye);
            let d = len(to);
            let cos = if d < 1e-6 { 1.0 } else { dot(to, r.look) / d };
            (flat_dist(r.pos, n.pos) <= pmoves::AIM_RANGE && d <= pmoves::AIM_RANGE + 1.5 && cos >= pmoves::AIM_COS).then_some((n.id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// The step in toward a target `gap` blocks away (feet to feet): a push (blocks a tick) that
/// slides it to the class's sweet spot; `extra` is a running or roll attack's own lunge.
pub fn step_in(class: Class, gap: f64, extra: f64) -> f64 {
    ((gap - class.sweet()) / SLIDE).clamp(0.0, pmoves::STEP_MAX + extra)
}

/// A light swing that ended (or was walked out of) is remembered for a moment: the next tap
/// carries on its combo instead of starting it over.
fn remember(s: &mut Combat, uuid: u128, sw: &Swing, now: i64) {
    if matches!(sw.flavour, Flavour::Light | Flavour::Run | Flavour::Roll) {
        if let Some(p) = s.players.get_mut(&uuid) {
            p.last_combo = Some((sw.class, sw.mv, now));
        }
    }
}

/// A new swing of `mv`.
#[allow(clippy::too_many_arguments)]
fn new_swing(mv: MoveId, class: Class, flavour: Flavour, now: i64, look: V3, y: f64, item: Option<&str>, pitch: f32, weak: bool, target: Option<u32>) -> Swing {
    let m = moves::get(mv);
    let stretch = class.base().1 * pmoves::flavour(flavour).2 * if weak { 1.4 } else { 1.0 };
    let (holding, hold_at) = if mv == MoveId::PPlunge {
        (true, PLUNGE_DIVE)
    } else if m.charge > 0.0 && flavour == Flavour::Heavy {
        (true, m.charge)
    } else {
        (false, 0.0)
    };
    Swing {
        mv,
        class,
        flavour,
        start: now,
        stretch,
        holding,
        hold_at,
        held: 0.0,
        weak,
        queued: false,
        hit: vec![HashSet::new(); m.windows.len().max(1)],
        target,
        drop: pmoves::aim_for_pitch(pitch),
        chained: false,
        facing: yaw_of(look),
        last_t: 0.0,
        lunged: false,
        landed: false,
        whooshed: false,
        from_y: y,
        blade: blade_of(item).0,
        item: item.unwrap_or_default().to_string(),
    }
}

/// Spend a swing's stamina: false when there was none, and the swing is weak.
fn pay(s: &mut Combat, uuid: u128, cost: f32) -> bool {
    let Some(p) = s.players.get_mut(&uuid) else { return true };
    p.creative || p.stamina.spend(cost)
}

/// A press starts a move, if the player is free to.
fn press(s: &mut Combat, r: &Ready, inp: &Input, now: i64, out: &mut Out) {
    let Some(class) = pmoves::class_of(r.item.as_deref()) else { return };
    let Some(p) = s.players.get(&r.uuid) else { return };
    if p.guard.since.is_some() {
        return;
    }
    let since_roll = (p.roll_until > 0 && now >= p.roll_until).then(|| now - p.roll_until);
    let current = p.swing.as_ref().map(|sw| (sw.mv, sw.flavour, sw.t(now)));
    if let Some((mv, flavour, t)) = current {
        let m = moves::get(mv);
        let comboing = matches!(flavour, Flavour::Light | Flavour::Run | Flavour::Roll);
        match inp.phase {
            // A tap during a light swing chains the next hit, once its blow is on its way.
            LIGHT if comboing && t >= 1.0 => {
                if let Some(sw) = s.players.get_mut(&r.uuid).and_then(|p| p.swing.as_mut()) {
                    sw.queued = true;
                }
                return;
            }
            // A heavy may cut a swing's recovery short.
            HEAVY if t >= m.recovery_from() && flavour != Flavour::Finisher => {}
            _ => return,
        }
    }
    let finisher = finisher_target(s, r, now);
    let situation = Situation {
        heavy: inp.phase == HEAVY,
        sprinting: r.sprinting,
        falling: !r.on_ground && r.vel[1] < 0.3,
        since_roll,
        finisher: finisher.is_some(),
    };
    let (mut mv, flavour) = pmoves::start(class, situation);
    // A tap soon after a light swing ended carries on its combo.
    let last = s.players.get(&r.uuid).and_then(|p| p.last_combo);
    if flavour == Flavour::Light {
        if let Some((c, prev, ended)) = last {
            if c == class && now - ended <= pmoves::COMBO_GRACE {
                mv = pmoves::next_in_combo(class, prev);
            }
        }
    }
    if let Some(p) = s.players.get_mut(&r.uuid) {
        p.last_combo = None;
    }
    // A heavy pays when it is let go; everything else now.
    let weak = if flavour == Flavour::Heavy {
        s.players.get(&r.uuid).is_some_and(|p| !p.creative && p.stamina.value <= 0.0)
    } else {
        !pay(s, r.uuid, stamina::ATTACK)
    };
    let target = if flavour == Flavour::Finisher { finisher } else { aim_target(r, inp.target) };
    let sw = new_swing(mv, class, flavour, now, r.look, r.pos[1], r.item.as_deref(), inp.pitch, weak && flavour != Flavour::Finisher, target);
    if flavour == Flavour::Finisher {
        // Both are held for it: the mob stays staggered until the blow has landed.
        if let Some(m) = finisher.and_then(|id| s.mobs.get_mut(&id)) {
            let until = now + (moves::get(mv).length() * sw.stretch) as i64;
            m.poise.stagger_until = m.poise.stagger_until.max(until);
            m.next_ready = m.next_ready.max(until + 6);
            m.active = None;
        }
    }
    if mv == MoveId::PPlunge {
        out.pushes.push((r.player, [r.vel[0] * 0.3, -0.9, r.vel[2] * 0.3]));
    }
    if let Some(p) = s.players.get_mut(&r.uuid) {
        p.swing = Some(sw);
    }
}

/// The key let go: a charging heavy swings.
fn release(s: &mut Combat, uuid: u128) {
    let charging = s.players.get(&uuid).and_then(|p| p.swing.as_ref()).is_some_and(|sw| sw.holding && sw.flavour == Flavour::Heavy);
    if !charging {
        return;
    }
    let paid = pay(s, uuid, HEAVY_COST);
    if let Some(sw) = s.players.get_mut(&uuid).and_then(|p| p.swing.as_mut()) {
        sw.holding = false;
        sw.weak |= !paid;
    }
}

/// The damage a swing does to what it meets, and the poise it takes.
fn blow(sw: &Swing, mv: &moves::Move, attack: f32) -> (f32, f32) {
    let (fl, _, _) = pmoves::flavour(sw.flavour);
    let (cd, cp) = if sw.flavour == Flavour::Heavy { pmoves::charged(sw.charge()) } else { (1.0, 1.0) };
    let weak = if sw.weak { 0.5 } else { 1.0 };
    (attack * mv.damage * fl * cd * weak, mv.poise * cp * weak)
}

/// May this swing hurt `n`?
fn may_hit(sw: &Swing, n: &Near) -> bool {
    if let Some((_, harm)) = n.player {
        return harm;
    }
    sw.target == Some(n.id) || !(n.mine || SPARED.contains(&n.kind.as_str()))
}

/// Land a blow on `n`: a player through their guard, a mob through its poise.
#[allow(clippy::too_many_arguments)]
fn strike(s: &mut Combat, now: i64, r: &Ready, sw: &mut Swing, n: &Near, mv: &moves::Move, amount: f32, poise_dmg: f32, point: V3, dir: V3, out: &mut Out) {
    let kind = if mv.kind == StrikeKind::Stab { StrikeKind::Stab } else { sw.class.kind() };
    if let Some((uuid, _)) = n.player {
        match strike_player(s, now, r.entity.id(), uuid, n.id, mv, amount, r.pos, n.pos, point, dir) {
            Struck::Missed => {}
            Struck::Parried => {
                // Parried: the attacker staggers, and the swing is over.
                if let Some(p) = s.players.get_mut(&r.uuid) {
                    if !p.creative {
                        p.poise.hit(poise::PARRY, now, poise::PLAYER_STAGGER);
                    }
                }
                sw.landed = true;
                sw.queued = false;
                sw.start = now - (mv.length() * sw.stretch) as i64;
            }
            Struck::Landed(mut hit) => {
                hit.damage_type = "minecraft:player_attack";
                if let Some(c) = hit.contact.as_mut() {
                    c.kind = kind;
                }
                out.hits.push(hit);
            }
        }
        return;
    }
    if crate::combat::server::has_poise(&n.kind) {
        let m = s.mobs.entry(n.id).or_insert_with(|| MobCombat::new(&n.kind));
        if m.poise.hit(poise_dmg, now, poise::MOB_STAGGER) {
            m.stagger(now);
            if poise_dmg >= KNOCKDOWN_POISE {
                crate::ragdoll::server::knock(n.id, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, scale(dir, 0.35));
            }
            s.flash(net::FLASH_STAGGER, point);
            s.sound(point, "minecraft:entity.player.attack.knockback", 1.0, 0.8);
        }
    }
    let sound = match kind {
        StrikeKind::Blunt => "minecraft:entity.player.attack.strong",
        _ => "minecraft:entity.player.attack.sweep",
    };
    s.sound(point, sound, 0.6, 1.1);
    out.hits.push(Hit {
        victim: n.id,
        attacker: r.entity.id(),
        amount,
        contact: Some(StrikeContact { point, dir, kind, force: amount }),
        hunger: 0.0,
        damage_type: "minecraft:player_attack",
        shove: None,
        effect: None,
    });
}

/// A shockwave at `at`: everything on the ground in it (a mace's slam, a plunge's landing).
fn quake(s: &mut Combat, now: i64, r: &Ready, sw: &mut Swing, mv: &moves::Move, at: V3, radius: f64, amount: f32, out: &mut Out) {
    s.flash(net::FLASH_STAGGER, at);
    s.sound(at, "minecraft:entity.generic.explode", 0.5, 1.4);
    s.sound(at, "minecraft:block.anvil.land", 0.4, 0.7);
    for n in &r.around {
        if sw.hit.iter().any(|h| h.contains(&n.id)) || !may_hit(sw, n) {
            continue;
        }
        if !in_quake(at, n.pos, radius, (n.pos[1] - at[1]).abs() < 1.2) {
            continue;
        }
        let dir = norm(sub(n.pos, at));
        let point = add(n.pos, [0.0, 0.3, 0.0]);
        strike(s, now, r, sw, n, mv, amount * QUAKE_SHARE, QUAKE_POISE, point, dir, out);
    }
}

/// One tick of every swinging player (under the lock).
pub(super) fn run(s: &mut Combat, now: i64, ready: &[Ready]) -> Out {
    let mut out = Out::default();
    for r in ready {
        let Some(p) = s.players.get_mut(&r.uuid) else { continue };
        // Staggered or grabbed: no swinging, and nothing waits.
        if p.poise.staggered(now) || p.grabbed_by.is_some() {
            p.swing = None;
            p.pending.clear();
        }
        // Presses: a roll holds them till it ends (a roll attack); an old one is dropped.
        let rolling = now < p.roll_until;
        let pending = std::mem::take(&mut p.pending);
        let mut keep = Vec::new();
        for inp in pending {
            if now - inp.at > PENDING_TICKS {
                continue;
            }
            if inp.phase == RELEASE {
                release(s, r.uuid);
            } else if inp.phase == CANCEL {
                if let Some(p) = s.players.get_mut(&r.uuid) {
                    let done = p.swing.as_ref().is_some_and(|sw| !sw.queued && pmoves::cancellable(sw.mv) && !pmoves::committed(sw.mv, sw.t(now)));
                    if done {
                        if let Some(sw) = p.swing.take() {
                            remember(s, r.uuid, &sw, now);
                        }
                    }
                }
            } else if rolling {
                keep.push(inp);
            } else {
                press(s, r, &inp, now, &mut out);
            }
        }
        if let Some(p) = s.players.get_mut(&r.uuid) {
            p.pending = keep;
        }
        advance(s, now, r, &mut out);
        // Who needs to hear about it: the swing; else a roll or a weapon's guard, drawn as moves.
        let Some(p) = s.players.get_mut(&r.uuid) else { continue };
        let shown: Option<MobMove> = if let Some(sw) = &p.swing {
            Some(MobMove {
                id: sw.mv as u8,
                started: sw.start,
                facing: sw.facing,
                blade: sw.blade,
                stretch: sw.stretch,
                held: sw.item.clone(),
                drop: sw.drop,
                hold: if sw.holding { sw.hold_at } else { 0.0 },
                chain: sw.chained,
                ..MobMove::default()
            })
        } else if now < p.roll_until {
            Some(MobMove { id: MoveId::PRoll as u8, started: p.roll_until - ROLL_TICKS, facing: p.roll_yaw, stretch: 1.0, ..MobMove::default() })
        } else if let (Some(since), false) = (p.guard.since, p.guard.shield) {
            Some(MobMove {
                id: MoveId::PGuard as u8,
                started: since,
                facing: yaw_of(r.look),
                stretch: 1.0,
                blade: blade_of(r.item.as_deref()).0,
                held: r.item.clone().unwrap_or_default(),
                hold: pmoves::GUARD_HOLD,
                ..MobMove::default()
            })
        } else {
            None
        };
        let current = shown.as_ref().map(|m| (m.id, if m.hold > 0.0 { 0 } else { m.started }, (m.facing / 4.0).round() as i32 * 64 + (m.drop * 20.0).round() as i32, m.hold > 0.0));
        if p.sent_swing != current {
            p.sent_swing = current;
            let mm = match shown {
                Some(m) => MobMove { entity: r.entity.id() as i32, gear: r.gear.clone(), ..m },
                None => MobMove { entity: r.entity.id() as i32, ..MobMove::default() },
            };
            out.moves.push((mm, r.pos, r.level));
        }
    }
    // A swing whose player has no fresh read (gone quiet) is dropped next time it is read.
    out
}

/// Move a player's swing on a tick: the charge, the plunge, the arcs, the finisher, the combo.
fn advance(s: &mut Combat, now: i64, r: &Ready, out: &mut Out) {
    let Some(mut sw) = s.players.get_mut(&r.uuid).and_then(|p| p.swing.take()) else { return };
    let mv = moves::get(sw.mv);
    let creative = s.players.get(&r.uuid).is_some_and(|p| p.creative);
    // A heavy held at its charge point: the timeline waits; a full charge drains stamina.
    if sw.holding && sw.mv != MoveId::PPlunge {
        let raw = (now - sw.start) as f32 / sw.stretch.max(0.1);
        if raw >= sw.hold_at {
            sw.held += 1.0;
            sw.start = now - (sw.hold_at * sw.stretch).ceil() as i64;
            if sw.held >= pmoves::CHARGE_FULL && !creative {
                let out_of = s.players.get_mut(&r.uuid).is_some_and(|p| {
                    p.stamina.spend(CHARGE_DRAIN);
                    p.stamina.value <= 0.0
                });
                if out_of {
                    sw.holding = false;
                }
            }
        }
    }
    // A plunge: held driven down until it lands.
    let mut landing = false;
    if sw.mv == MoveId::PPlunge && sw.holding {
        let raw = (now - sw.start) as f32 / sw.stretch.max(0.1);
        if r.on_ground || now - sw.start > PLUNGE_GIVE_UP {
            landing = r.on_ground;
            sw.holding = false;
            sw.start = now - (sw.hold_at * sw.stretch).ceil() as i64;
        } else if raw >= sw.hold_at {
            sw.start = now - (sw.hold_at * sw.stretch).ceil() as i64;
        }
    }
    let t1 = sw.t(now);
    let t0 = sw.last_t.min(t1);
    sw.last_t = t1;
    // It turns with the view, or to its target, until it commits.
    let aimed = sw.target.and_then(|id| r.around.iter().find(|n| n.id == id));
    if t1 < mv.commit_at() || sw.flavour == Flavour::Finisher {
        sw.facing = match aimed {
            Some(n) => yaw_towards(r.pos, n.pos),
            None => yaw_of(r.look),
        };
    }
    if t1 < mv.commit_at() || sw.flavour == Flavour::Finisher {
        sw.drop = match aimed {
            // At the target's middle, from the shoulders.
            Some(n) => {
                let mid = (n.bbox[0][1] + n.bbox[1][1]) * 0.5;
                pmoves::aim_at(mid - (r.pos[1] + pmoves::SHOULDER_Y), flat_dist(r.pos, n.pos))
            }
            None => pmoves::aim_for_pitch(pitch_of(r.look)),
        };
    }
    let frame = Frame { feet: r.pos, yaw_deg: f64::from(sw.facing), scale: pmoves::PLAYER_SCALE, drop: 0.0, aim: f64::from(sw.drop), hips: true };
    let eye = add(r.pos, [0.0, 1.5, 0.0]);
    // The whoosh as the blow starts.
    if !sw.whooshed && t1 >= mv.strike_at() && !mv.windows.is_empty() {
        sw.whooshed = true;
        let pitch = match sw.class.base().0 {
            Class::Fists => 1.5,
            Class::Mace | Class::Axe => 0.75,
            _ => 1.05,
        } * if sw.flavour == Flavour::Heavy { 0.85 } else { 1.0 };
        s.sound(eye, "minecraft:entity.player.attack.sweep", 0.55, pitch);
    }
    // The step in (to a target) or the move's own lunge, just before the blow.
    let extra = pmoves::flavour(sw.flavour).1;
    if !sw.lunged && sw.mv != MoveId::PPlunge && sw.flavour != Flavour::Finisher && t1 >= (mv.strike_at() - 3.0).max(0.0) {
        sw.lunged = true;
        let push = match aimed {
            Some(n) => scale(norm([n.pos[0] - r.pos[0], 0.0, n.pos[2] - r.pos[2]]), step_in(sw.class, flat_dist(r.pos, n.pos), extra)),
            None => scale(frame.forward(), mv.lunge + extra),
        };
        if len(push) > 0.01 && r.on_ground {
            out.pushes.push((r.player, [push[0], r.vel[1].max(0.0) + 0.02, push[2]]));
        }
    }
    // The arcs. A plunge in the air keeps its weapon's last stretch hot as it falls.
    let reach = pmoves::reach(mv, &sw.item, sw.blade);
    let (damage, poise_dmg) = blow(&sw, mv, r.attack);
    let plunge_mult = if sw.mv == MoveId::PPlunge { 1.0 + ((sw.from_y - r.pos[1]) / 4.0).clamp(0.0, 1.5) as f32 } else { 1.0 };
    for (wi, w) in mv.windows.iter().enumerate() {
        let (a, b) = if sw.mv == MoveId::PPlunge && sw.holding && t1 >= w.from { (sw.hold_at - 0.5, sw.hold_at) } else { (t0, t1) };
        if b < w.from || a > w.to {
            continue;
        }
        let pieces = anim::sweep(mv, w, a, b, &frame, reach);
        if pieces.is_empty() {
            continue;
        }
        for n in &r.around {
            if sw.hit[wi].contains(&n.id) || !may_hit(&sw, n) {
                continue;
            }
            let Some((point, dir)) = anim::first_contact(&pieces, n.bbox, 0.1) else { continue };
            sw.hit[wi].insert(n.id);
            strike(s, now, r, &mut sw, n, mv, damage * plunge_mult, poise_dmg * plunge_mult, point, dir, out);
        }
    }
    // A shockwave: a mace's slam as its last window closes, a plunge as it lands.
    if mv.quake > 0.0 && !sw.landed {
        let fire = if sw.mv == MoveId::PPlunge { landing } else { t1 >= mv.recovery_from() };
        if fire {
            sw.landed = true;
            let at = add(r.pos, scale(frame.forward(), if sw.mv == MoveId::PPlunge { 0.6 } else { 1.6 }));
            quake(s, now, r, &mut sw, mv, at, mv.quake, damage * plunge_mult, out);
        }
    }
    // A finisher: both held still, then the blow.
    if sw.flavour == Flavour::Finisher {
        let strike_t = pmoves::finisher_strike(sw.mv);
        if t1 < strike_t + 4.0 {
            out.pushes.push((r.player, [0.0, r.vel[1].min(0.0), 0.0]));
        }
        if !sw.landed && t1 >= strike_t {
            sw.landed = true;
            if let Some(n) = sw.target.and_then(|id| r.around.iter().find(|n| n.id == id)) {
                let center = scale(add(n.bbox[0], n.bbox[1]), 0.5);
                let dir = frame.forward();
                let amount = r.attack * pmoves::FINISH_DAMAGE;
                if let Some(m) = s.mobs.get_mut(&n.id) {
                    m.poise.recover();
                    m.active = None;
                }
                crate::ragdoll::server::knock(n.id, crate::ragdoll::knock::Kind::Knockdown, crate::ragdoll::knock::POISE_KNOCKDOWN, scale(dir, 0.4));
                s.flash(net::FLASH_CRIT, center);
                s.sound(center, "minecraft:entity.player.attack.crit", 1.0, 0.7);
                s.sound(center, "minecraft:block.anvil.land", 0.35, 0.6);
                let kind = if sw.mv == MoveId::PFinishStab { StrikeKind::Stab } else { sw.class.kind() };
                out.hits.push(Hit {
                    victim: n.id,
                    attacker: r.entity.id(),
                    amount,
                    contact: Some(StrikeContact { point: center, dir, kind, force: amount }),
                    hunger: 0.0,
                    damage_type: "minecraft:player_attack",
                    shove: None,
                    effect: None,
                });
            }
        }
    }
    // The combo's next hit starts where this one's recovery would; otherwise it ends.
    let next = if sw.queued && t1 >= mv.recovery_from() {
        let mv2 = pmoves::next_in_combo(sw.class, sw.mv);
        let weak = !pay(s, r.uuid, stamina::ATTACK);
        let mut n = new_swing(mv2, sw.class, Flavour::Light, now, r.look, r.pos[1], r.item.as_deref(), 0.0, weak, sw.target);
        n.drop = sw.drop;
        n.facing = sw.facing;
        n.chained = true;
        Some(n)
    } else if t1 >= mv.length() {
        remember(s, r.uuid, &sw, now);
        None
    } else {
        Some(sw)
    };
    if let Some(p) = s.players.get_mut(&r.uuid) {
        p.swing = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swing(mv: MoveId, flavour: Flavour) -> Swing {
        new_swing(mv, Class::Sword, flavour, 100, [0.0, 0.0, 1.0], 0.0, Some("minecraft:iron_sword"), 0.0, false, None)
    }

    #[test]
    fn a_heavy_waits_at_its_charge_point_while_held() {
        let mut sw = swing(MoveId::PSwordHeavy, Flavour::Heavy);
        assert!(sw.holding);
        assert_eq!(sw.t(100 + 50), sw.hold_at, "held: the timeline waits at the wind-up's top");
        sw.holding = false;
        assert!(sw.t(100 + 50) > sw.hold_at);
    }

    #[test]
    fn a_charge_hits_harder_and_a_weak_swing_softer() {
        let mut sw = swing(MoveId::PSwordHeavy, Flavour::Heavy);
        let mv = moves::get(sw.mv);
        let (d0, p0) = blow(&sw, mv, 6.0);
        sw.held = pmoves::CHARGE_FULL;
        let (d1, p1) = blow(&sw, mv, 6.0);
        assert!(d1 > d0 && p1 > p0);
        sw.weak = true;
        let (dw, _) = blow(&sw, mv, 6.0);
        assert!((dw - d1 * 0.5).abs() < 1e-4);
    }

    #[test]
    fn friendly_folk_and_pets_are_hit_only_when_aimed_at() {
        let sw = swing(MoveId::PSword1, Flavour::Light);
        let near = |kind: &str, mine: bool, player: Option<(u128, bool)>| Near { id: 7, kind: kind.into(), pos: [0.0; 3], bbox: [[0.0; 3]; 2], player, mine };
        assert!(may_hit(&sw, &near("minecraft:zombie", false, None)));
        assert!(may_hit(&sw, &near("minecraft:cow", false, None)));
        assert!(!may_hit(&sw, &near("minecraft:villager", false, None)));
        assert!(!may_hit(&sw, &near("minecraft:wolf", true, None)));
        assert!(!may_hit(&sw, &near("minecraft:player", false, Some((2, false)))), "PvP off");
        assert!(may_hit(&sw, &near("minecraft:player", false, Some((2, true)))));
        let aimed = Swing { target: Some(7), ..sw };
        assert!(may_hit(&aimed, &near("minecraft:villager", false, None)));
        assert!(may_hit(&aimed, &near("minecraft:wolf", true, None)));
    }

    #[test]
    fn a_tool_swings_faster_and_a_weak_swing_slower() {
        let sw = swing(MoveId::PSword1, Flavour::Light);
        assert_eq!(sw.stretch, 1.0);
        assert!(new_swing(MoveId::PAxe1, Class::Pickaxe, Flavour::Light, 0, [0.0, 0.0, 1.0], 0.0, None, 0.0, false, None).stretch < 1.0);
        assert!(new_swing(MoveId::PAxe1, Class::Axe, Flavour::Light, 0, [0.0, 0.0, 1.0], 0.0, None, 0.0, true, None).stretch > 1.0);
    }

    /// Every weapon's light and heavy arcs meet a zombie standing in front, stepped in to: from
    /// touching (0.6 feet to feet) to 3.2 blocks away (vanilla's reach is 3 to its box).
    #[test]
    fn every_class_reaches_a_mob_in_front() {
        let items = [
            (Class::Fists, None),
            (Class::Sword, Some("minecraft:iron_sword")),
            (Class::Axe, Some("minecraft:iron_axe")),
            (Class::Spear, Some("minecraft:trident")),
            (Class::Mace, Some("minecraft:mace")),
            (Class::Pickaxe, Some("minecraft:iron_pickaxe")),
            (Class::Shovel, Some("minecraft:iron_shovel")),
            (Class::Hoe, Some("minecraft:iron_hoe")),
        ];
        let mut failures = Vec::new();
        for (class, item) in items {
            let blade = f64::from(blade_of(item).0);
            let mut ids: Vec<MoveId> = class.combo().to_vec();
            ids.push(class.heavy());
            for id in ids {
                let mv = moves::get(id);
                let reach = pmoves::reach(mv, item.unwrap_or(""), blade as f32);
                let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: pmoves::PLAYER_SCALE, drop: 0.0, aim: 0.0, hips: false };
                let fwd = frame.forward();
                let meets = |d: f64| {
                    let c = scale(fwd, d);
                    let bbox = [[c[0] - 0.3, 0.0, c[2] - 0.3], [c[0] + 0.3, 1.95, c[2] + 0.3]];
                    mv.windows.iter().any(|w| anim::first_contact(&anim::sweep(mv, w, w.from, w.to, &frame, reach), bbox, 0.1).is_some())
                };
                for k in 3..=16 {
                    // From touching to just past vanilla's reach: stepped in, it meets.
                    let d = f64::from(k) * 0.2;
                    let after = d - step_in(class, d, 0.0) * SLIDE;
                    if !meets(after) {
                        failures.push(format!("{class:?} {id:?} misses from {d:.1} (stepped to {after:.2})"));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn aimed_up_or_down_a_swing_reaches_a_mob_above_or_below() {
        // A weapon's first hit at a zombie one and a half blocks up or down (a fist's, one),
        // 1.6 blocks out, aimed at its middle from the shoulders.
        for (class, item) in [(Class::Sword, Some("minecraft:iron_sword")), (Class::Fists, None), (Class::Axe, Some("minecraft:iron_axe"))] {
            let blade = f64::from(blade_of(item).0);
            let id = class.combo()[0];
            let mv = moves::get(id);
            let reach = pmoves::reach(mv, item.unwrap_or(""), blade as f32);
            let step = if class == Class::Fists { 1.0 } else { 1.5 };
            for rise in [-step, step] {
                let dist = 1.6 - step_in(class, 1.6, 0.0) * SLIDE;
                let mid = rise + 0.975;
                let aim = pmoves::aim_at(mid - pmoves::SHOULDER_Y, dist);
                let hits = |aim: f64| {
                    let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: pmoves::PLAYER_SCALE, drop: 0.0, aim, hips: true };
                    let c = scale(frame.forward(), dist);
                    let bbox = [[c[0] - 0.3, rise, c[2] - 0.3], [c[0] + 0.3, rise + 1.95, c[2] + 0.3]];
                    mv.windows.iter().any(|w| anim::first_contact(&anim::sweep(mv, w, w.from, w.to, &frame, reach), bbox, 0.1).is_some())
                };
                assert!(hits(f64::from(aim)), "{class:?} aimed {aim:.2} at a mob {rise} up misses");
            }
        }
    }
}
