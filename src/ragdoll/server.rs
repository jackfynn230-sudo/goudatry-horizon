//! Server side of being down (`docs/PHASE3.md`): who is down and why, the rise, the escape, the
//! launch watch after hits, and what being down locks. Like the injury and combat servers, the
//! hooks only queue under the lock; `tick` (end of the server tick) reads the world and writes.

use super::knock::{self, Down, Kind, Press, Step};
use super::net::{self, KnockState};
use crate::math::*;
use mod_api::{AttributeModifier, AttributeOperation, EntityRef, Identifier, ModifierLifetime, PlayerRef, ServerHost};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// How far away other players hear about a body going down.
const SYNC_RANGE: f64 = 96.0;
/// Ticks after a hit a body is watched for a launch.
const WATCH: i64 = 4;
const STILL: &str = "goudatry:knocked_down";

/// A body that is down.
#[derive(Clone, Debug)]
pub struct Downed {
    pub player: Option<u128>,
    pub down: Down,
    pub kick: V3,
    pub seed: u32,
    /// Its standing height (a legless player stands 1.0 tall).
    pub stand: f64,
    last_pos: Option<V3>,
    was_ground: bool,
    sent: Option<KnockState>,
}

struct Knock {
    entity: u32,
    kind: Kind,
    ticks: i64,
    kick: V3,
}

#[derive(Default)]
pub struct State {
    pub now: i64,
    pub downed: HashMap<u32, Downed>,
    queue: Vec<Knock>,
    keys: Vec<(u128, u8)>,
    /// Bodies just hit: watched for a launch until the tick given, with last tick's position.
    watch: HashMap<u32, (i64, Option<V3>)>,
    rng: Option<Rng>,
    tick: u64,
}

pub fn state() -> MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// ---- what the hooks ask and queue ---------------------------------------------------------------

/// Put a body down (applied at the end of the tick).
pub fn knock(entity: u32, kind: Kind, ticks: i64, kick: V3) {
    state().queue.push(Knock { entity, kind, ticks, kick });
}

/// Watch a body that was just hit: if it flies off fast enough, it's launched.
pub fn watch_launch(entity: u32) {
    let mut s = state();
    let until = s.now + WATCH;
    s.watch.entry(entity).and_modify(|w| w.0 = until).or_insert((until, None));
}

pub fn player_is_down(uuid: u128) -> bool {
    state().downed.values().any(|d| d.player == Some(uuid))
}

pub fn is_down(entity: u32) -> bool {
    state().downed.contains_key(&entity)
}

/// Whether a body lies flat (down and not yet standing up).
pub fn lying(entity: u32) -> bool {
    state().downed.contains_key(&entity)
}

pub fn on_key(player: PlayerRef, key: u8) {
    if key < 4 {
        state().keys.push((player.uuid(), key));
    }
}

/// A player left or respawned: whatever had them down is over.
pub fn forget(entity: u32) {
    let mut s = state();
    s.downed.remove(&entity);
    s.watch.remove(&entity);
}

/// The lying box: width, height, eye height.
pub const LYING: [f32; 3] = [0.6, 0.65, 0.35];

// ---- the tick ---------------------------------------------------------------------------------

pub fn tick(host: &mut dyn ServerHost) {
    let players = host.players().server_players();
    let player_of = |id: u32| players.iter().copied().find(|p| p.entity().id() == id);
    // The clock: any player's level.
    let now = players.iter().find_map(|p| p.level(&*host).and_then(|l| l.game_time(&*host)));
    let (queue, keys) = {
        let mut s = state();
        s.tick += 1;
        s.now = now.unwrap_or(s.now + 1);
        (std::mem::take(&mut s.queue), std::mem::take(&mut s.keys))
    };
    let now = state().now;

    // New knocks.
    let mut went_down: Vec<u32> = Vec::new();
    for k in queue {
        let Some(e) = host.entity(k.entity) else { continue };
        if !host.living(e).and_then(|l| l.health(&*host)).is_some_and(|h| h > 0.0) {
            continue;
        }
        let player = player_of(k.entity).map(|p| p.uuid());
        if let Some(p) = player_of(k.entity) {
            if p.game_mode(&*host).is_some_and(|g| matches!(g, mod_api::GameMode::Creative | mod_api::GameMode::Spectator)) {
                continue;
            }
        }
        let stand = if player.is_some() { crate::injury::server::standing_height(k.entity) } else { e.bounding_box(&*host).map_or(1.8, |b| b[1][1] - b[0][1]) };
        let mut s = state();
        let mut rng = s.rng.take().unwrap_or_else(|| Rng::new(now as u64 ^ 0x6B0C_D0E5));
        match s.downed.get_mut(&k.entity) {
            Some(d) => {
                d.down.knock(k.kind, now, k.ticks);
                if len(k.kick) > len(d.kick) {
                    d.kick = k.kick;
                }
            }
            None => {
                let down = Down::new(k.kind, now, k.ticks, &mut rng);
                let seed = rng.next_u64() as u32;
                s.downed.insert(
                    k.entity,
                    Downed { player, down, kick: k.kick, seed, stand, last_pos: None, was_ground: true, sent: None },
                );
                went_down.push(k.entity);
            }
        }
        s.rng = Some(rng);
    }
    for id in went_down {
        if let Some(e) = host.entity(id) {
            hold_still(host, e, true);
            crate::injury::server::request_size_refresh(e);
        }
    }

    // Escape keys.
    for (uuid, key) in keys {
        let mut s = state();
        let mut rng = s.rng.take().unwrap_or_else(|| Rng::new(now as u64));
        if let Some(d) = s.downed.values_mut().find(|d| d.player == Some(uuid)) {
            if d.down.press(key, now, &mut rng) == Press::Done {
                // Up at once: the next pass finds it done.
                d.down.wake_at = i64::MIN;
                d.down.gate = i64::MIN;
                d.down.rising = Some(now - knock::GET_UP);
            }
        }
        s.rng = Some(rng);
    }

    // Every body that is down: the gate, the rise, the end.
    let ids: Vec<u32> = state().downed.keys().copied().collect();
    let mut up: Vec<u32> = Vec::new();
    for id in ids {
        let Some(e) = host.entity(id) else {
            state().downed.remove(&id);
            continue;
        };
        let alive = host.living(e).and_then(|l| l.health(&*host)).is_some_and(|h| h > 0.0);
        let (Some(pos), true) = (e.position(&*host), alive) else {
            up.push(id);
            continue;
        };
        let ground = e.on_ground(&*host).unwrap_or(true);
        let stand = state().downed.get(&id).map_or(1.8, |d| d.stand);
        let can_stand = e.level(&*host).and_then(|l| l.has_collisions(&*host, standing_box(pos, stand))).is_some_and(|hit| !hit);
        let mut s = state();
        let Some(d) = s.downed.get_mut(&id) else { continue };
        let moving = d.last_pos.is_some_and(|l| len(sub(pos, l)) > 0.03);
        let contact = ground && !d.was_ground;
        d.last_pos = Some(pos);
        d.was_ground = ground;
        if d.down.tick(now, moving, contact, can_stand) == Step::Up {
            up.push(id);
        }
    }
    for id in &up {
        let d = state().downed.remove(id);
        if let Some(e) = host.entity(*id) {
            hold_still(host, e, false);
            crate::injury::server::request_size_refresh(e);
        }
        if let Some(d) = d {
            send(host, *id, &d, KnockState { entity: *id as i32, kind: net::UP, ..KnockState::default() }, true);
        }
    }

    // Launches: a body just hit that flies off fast.
    let watched: Vec<(u32, (i64, Option<V3>))> = state().watch.iter().map(|(k, v)| (*k, *v)).collect();
    for (id, (until, last)) in watched {
        let pos = host.entity(id).and_then(|e| e.position(&*host));
        let mut s = state();
        if now > until || pos.is_none() {
            s.watch.remove(&id);
            continue;
        }
        let pos = pos.unwrap_or([0.0; 3]);
        if let Some(l) = last {
            let v = sub(pos, l);
            let speed = len(v);
            if speed >= knock::LAUNCH_SPEED {
                s.watch.remove(&id);
                s.queue.push(Knock { entity: id, kind: Kind::Knockdown, ticks: knock::launch_ticks(speed), kick: v });
                continue;
            }
        }
        if let Some(w) = s.watch.get_mut(&id) {
            w.1 = Some(pos);
        }
    }

    // Tell the players near each body what changed (and everyone again now and then, for late
    // joiners).
    let resend = state().tick % 40 == 0;
    let ids: Vec<u32> = state().downed.keys().copied().collect();
    for id in ids {
        let Some(d) = state().downed.get(&id).cloned() else { continue };
        let msg = KnockState {
            entity: id as i32,
            kind: if d.down.kind == Kind::Medical { net::MEDICAL } else { net::KNOCKDOWN },
            since: d.down.since,
            wake_at: d.down.wake_at,
            rising: d.down.rising.unwrap_or(-1),
            kick_x: d.kick[0] as f32,
            kick_y: d.kick[1] as f32,
            kick_z: d.kick[2] as f32,
            seed: d.seed as i32,
            keys: d.down.escape.keys.to_vec(),
            step: d.down.escape.step,
            ready: d.down.escape.ready,
            mob: d.player.is_none(),
        };
        if resend || d.sent.as_ref() != Some(&msg) {
            if let Some(dd) = state().downed.get_mut(&id) {
                dd.sent = Some(msg.clone());
            }
            send(host, id, &d, msg, resend);
        }
    }
}

/// The box a body standing at `feet` would fill.
fn standing_box(feet: V3, height: f64) -> [f64; 6] {
    [feet[0] - 0.29, feet[1] + 0.02, feet[2] - 0.29, feet[0] + 0.29, feet[1] + height, feet[2] + 0.29]
}

/// Send a body's state to the players near it; its owner also gets the escape.
fn send(host: &mut dyn ServerHost, id: u32, d: &Downed, msg: KnockState, _resend: bool) {
    let Some(sync) = net::KNOCK_STATE.get() else { return };
    let Some(e) = host.entity(id) else { return };
    let (pos, level) = (e.position(&*host), e.level(&*host));
    for p in host.players().server_players() {
        let pe = p.entity();
        let near = pe.level(&*host) == level
            && match (pe.position(&*host), pos) {
                (Some(a), Some(b)) => len(sub(a, b)) < SYNC_RANGE,
                _ => false,
            };
        if !near {
            continue;
        }
        let mine = d.player == Some(p.uuid());
        let m = if mine { msg.clone() } else { KnockState { keys: Vec::new(), step: 0, ready: 0, ..msg.clone() } };
        let _ = sync.send(host, p, &m);
    }
}

/// Being down: no walking or jumping (the body still falls and slides).
fn hold_still(host: &mut dyn ServerHost, e: EntityRef, on: bool) {
    let (Some(living), Ok(id)) = (host.living(e), Identifier::parse(STILL)) else { return };
    for attribute in ["minecraft:movement_speed", "minecraft:jump_strength"] {
        living.remove_attribute_modifier(host, attribute, &id);
        if on {
            let m = AttributeModifier::new(id.clone(), -1.0, AttributeOperation::AddMultipliedTotal);
            living.add_attribute_modifier(host, attribute, m, ModifierLifetime::Transient);
        }
    }
}
