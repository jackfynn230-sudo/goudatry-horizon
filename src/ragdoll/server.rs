//! Server side of being down (`docs/PHASE3.md`): who is down and why, the rise, the escape, the
//! launch watch after hits, and what being down locks. Like the injury and combat servers, the
//! hooks only queue under the lock; `tick` (end of the server tick) reads the world and writes.

use super::client::{self, Rag, World};
use super::gear;
use super::knock::{self, Down, Kind, Press, Step};
use super::net::{self, KnockState};
use crate::math::*;
use mod_api::{AttributeModifier, AttributeOperation, Compound, EntityRef, Host, Identifier, ModifierLifetime, PlayerRef, ServerHost, Tag};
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
    /// Bodies that flew off fast last tick, waiting for the launch to commit: the move.
    launched: HashMap<u32, V3>,
    /// Mobs that died this tick, to leave a corpse, with what they wore.
    deaths: Vec<(u32, String)>,
    /// The server's own ragdoll of each downed player, stepped as the clients step theirs: hits
    /// on a body lying down land on the limb they touch.
    rigs: HashMap<u32, Rag>,
    /// Corpse shells, and the tick each goes.
    corpses: HashMap<u32, i64>,
    /// Frogs that joined a level: a stray corpse shell (from a save) is cleared.
    frogs: Vec<u32>,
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
    s.rigs.remove(&entity);
    s.watch.remove(&entity);
    s.launched.remove(&entity);
}

/// A mob died: it leaves a ragdoll corpse (if it has a look), wearing what it wore.
pub fn on_death(host: &dyn ServerHost, entity: u32, kind: &str) {
    if kind == "minecraft:player" {
        super::grave::on_death(host, entity);
    } else if super::draw::look(kind).is_some() {
        let worn = host.entity(entity).map(|e| gear::encode(&gear::read(host, e))).unwrap_or_default();
        state().deaths.push((entity, worn));
    }
}

/// The joints of a downed player's body as it lies (the server's copy of the ragdoll), and its
/// size; None while it stands or gets up.
pub fn lying_joints(entity: u32) -> Option<(Vec<V3>, f64)> {
    let s = state();
    let d = s.downed.get(&entity)?;
    if d.down.rising.is_some() {
        return None;
    }
    let r = s.rigs.get(&entity)?;
    r.humanoid.then(|| (r.body.points.iter().map(|p| p.pos).collect(), r.size))
}

/// A frog joined a level (a corpse shell is a frog, as a severed limb's is).
pub fn on_frog_join(entity: u32) {
    state().frogs.push(entity);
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
    let mut crawl: Vec<(u32, V3, f64)> = Vec::new();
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
        if d.player.is_none() && d.down.pinned(now) {
            d.down.unpin();
            crawl.push((id, pos, stand));
        }
    }
    // Mobs pinned without headroom crawl out to the nearest room within 6 blocks.
    for (id, pos, stand) in crawl {
        let Some(e) = host.entity(id) else { continue };
        let Some(level) = e.level(&*host) else { continue };
        let fits = |p: V3| -> bool {
            let free = level.has_collisions(&*host, standing_box(p, stand)) == Some(false);
            let floor = level.has_collisions(&*host, [p[0] - 0.2, p[1] - 0.3, p[2] - 0.2, p[0] + 0.2, p[1] - 0.01, p[2] + 0.2]) == Some(true);
            free && floor
        };
        if let Some(to) = crawl_spots(pos).into_iter().find(|p| fits(*p)) {
            e.teleport_to(host, to, None);
        }
    }
    rigs(host);
    for id in &up {
        state().rigs.remove(id);
        let d = state().downed.remove(id);
        if let Some(e) = host.entity(*id) {
            hold_still(host, e, false);
            crate::injury::server::request_size_refresh(e);
        }
        if let Some(d) = d {
            send(host, *id, &d, KnockState { entity: *id as i32, kind: net::UP, ..KnockState::default() }, true);
        }
    }

    corpses(host, now);
    super::grave::tick(host, now);

    // Launches: a body just hit that flies off fast. The launch commits the next tick if the body
    // touches terrain or still carries a fifth of that speed the same way; a one-tick jump (a
    // teleport, a dismount) doesn't.
    let launched: Vec<(u32, V3)> = state().launched.drain().collect();
    for (id, v) in launched {
        let Some(e) = host.entity(id) else { continue };
        let (Some(pos), ground) = (e.position(&*host), e.on_ground(&*host).unwrap_or(false)) else { continue };
        let last = state().watch.get(&id).and_then(|w| w.1);
        let along = last.map_or(0.0, |l| dot(sub(pos, l), norm(v)));
        if launch_commits(len(v), along, ground) {
            let mut s = state();
            s.watch.remove(&id);
            s.queue.push(Knock { entity: id, kind: Kind::Knockdown, ticks: knock::launch_ticks(len(v)), kick: v });
        }
    }
    let watched: Vec<(u32, (i64, Option<V3>))> = state().watch.iter().map(|(k, v)| (*k, *v)).collect();
    for (id, (until, last)) in watched {
        let pos = host.entity(id).and_then(|e| e.position(&*host));
        let mut s = state();
        if now > until + 1 || pos.is_none() {
            s.watch.remove(&id);
            continue;
        }
        let pos = pos.unwrap_or([0.0; 3]);
        if let Some(l) = last {
            let v = sub(pos, l);
            let speed = len(v);
            if (knock::LAUNCH_SPEED..TELEPORT).contains(&speed) && now <= until {
                s.launched.insert(id, v);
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
            gear: host.entity(id).map(|e| gear::read(&*host, e)).unwrap_or_default(),
            variant: match (d.player, host.entity(id)) {
                (None, Some(e)) => e.kind(&*host).map(|k| variant(&*host, e, &k.id(&*host))).unwrap_or_default(),
                _ => String::new(),
            },
        };
        if resend || d.sent.as_ref() != Some(&msg) {
            if let Some(dd) = state().downed.get_mut(&id) {
                dd.sent = Some(msg.clone());
            }
            send(host, id, &d, msg, resend);
        }
    }
}

/// Where a pinned mob may crawl to, nearest first: block centres in rings out to 6 blocks, at
/// its own level, one up and one down.
pub fn crawl_spots(at: V3) -> Vec<V3> {
    let base = [at[0].floor(), at[1].floor(), at[2].floor()];
    let mut out = Vec::new();
    for r in 1..=6i32 {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                for dy in [0, 1, -1] {
                    out.push([base[0] + f64::from(dx) + 0.5, base[1] + f64::from(dy), base[2] + f64::from(dz) + 0.5]);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        let d = |p: &V3| (p[0] - at[0]).powi(2) + (p[2] - at[2]).powi(2) + (p[1] - at[1]).abs() * 0.5;
        d(a).total_cmp(&d(b))
    });
    out
}

// ---- corpses ------------------------------------------------------------------------------------

/// What a corpse shell's custom name starts with: `goudatry_corpse|kind|entity|died|kx|ky|kz|seed|yaw`.
pub const CORPSE_PREFIX: &str = "goudatry_corpse|";
/// Ticks a corpse lies (it sinks away over the last `SINK`).
pub const CORPSE_TICKS: i64 = 70;
pub const SINK: i64 = 22;

/// A corpse as its shell's name tells the clients.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CorpseTag {
    pub kind: String,
    /// The mob that died (a client that had it down carries its ragdoll on).
    pub entity: u32,
    pub died: i64,
    pub kick: V3,
    pub seed: u32,
    pub yaw: f32,
    /// What it wore (`gear::encode`).
    pub gear: String,
    /// Its variant (`variant`).
    pub variant: String,
    /// A player's body: 0 a plain corpse (sinks after `CORPSE_TICKS`), `GRAVE` holding its
    /// items (stays), `EMPTIED` sinking now (`died` is set back so it sinks over `SINK`).
    pub grave: u8,
    /// Whose body it is (a player's), and their skin's hash and arms.
    pub owner: u128,
    pub hash: String,
    pub slim: bool,
}

pub const GRAVE: u8 = 1;
pub const EMPTIED: u8 = 2;

impl CorpseTag {
    /// A grave still holding its items: it doesn't sink.
    pub fn holds(&self) -> bool {
        self.grave == GRAVE
    }
}

impl CorpseTag {
    pub fn name(&self) -> String {
        format!(
            "{CORPSE_PREFIX}{}|{}|{}|{:.3}|{:.3}|{:.3}|{}|{:.1}|{}|{}|{}|{:032x}|{}|{}",
            self.kind,
            self.entity,
            self.died,
            self.kick[0],
            self.kick[1],
            self.kick[2],
            self.seed,
            self.yaw,
            self.gear,
            self.variant,
            self.grave,
            self.owner,
            self.hash,
            if self.slim { "s" } else { "w" }
        )
    }
    pub fn parse(name: &str) -> Option<CorpseTag> {
        let mut it = name.strip_prefix(CORPSE_PREFIX)?.split('|');
        let kind = it.next()?.to_string();
        let entity = it.next()?.parse().ok()?;
        let died = it.next()?.parse().ok()?;
        let kick = [it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?];
        let seed = it.next()?.parse().ok()?;
        let yaw = it.next()?.parse().ok()?;
        let gear = it.next().unwrap_or("").to_string();
        let variant = it.next().unwrap_or("").to_string();
        let grave = it.next().and_then(|g| g.parse().ok()).unwrap_or(0);
        let owner = it.next().and_then(|o| u128::from_str_radix(o, 16).ok()).unwrap_or(0);
        let hash = it.next().unwrap_or("").to_string();
        let slim = it.next() == Some("s");
        Some(CorpseTag { kind, entity, died, kick, seed, yaw, gear, variant, grave, owner, hash, slim })
    }
}

/// A mob's variant, as best the server can tell: no API reads it, so it is guessed from the
/// biome it lies in, as vanilla picks it where the mob spawns (`*_variant` spawn conditions).
/// Farm animals are "cold" or "warm" (else temperate), wolves their coat (else pale). Wrong for
/// one that was bred elsewhere or wandered.
pub fn variant(host: &dyn Host, e: EntityRef, kind: &str) -> String {
    let farm = matches!(kind, "minecraft:cow" | "minecraft:pig" | "minecraft:chicken");
    if !farm && kind != "minecraft:wolf" {
        return String::new();
    }
    let (Some(level), Some(p)) = (e.level(host), e.position(host)) else { return String::new() };
    let Some(biome) = level.biome_at(host, [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]) else { return String::new() };
    let tagged = |tag: &str| level.biome_in_tag(host, &biome, tag) == Some(true);
    let v = if farm {
        if tagged("minecraft:spawns_cold_variant_farm_animals") {
            "cold"
        } else if tagged("minecraft:spawns_warm_variant_farm_animals") {
            "warm"
        } else {
            ""
        }
    } else {
        match biome.as_str() {
            "minecraft:snowy_taiga" => "ashen",
            "minecraft:old_growth_pine_taiga" => "black",
            "minecraft:old_growth_spruce_taiga" => "chestnut",
            "minecraft:grove" => "snowy",
            "minecraft:forest" => "woods",
            _ if tagged("minecraft:is_jungle") => "rusty",
            _ if tagged("minecraft:is_savanna") => "spotted",
            // Vanilla's badlands and ours (the Wild Overworld's leave `minecraft:is_badlands`).
            _ if tagged("goudatry:is_badlands") => "striped",
            _ => "",
        }
    };
    v.to_string()
}

/// Step the server's ragdoll of each downed player (not while it gets up).
fn rigs(host: &mut dyn ServerHost) {
    let bodies: Vec<(u32, Downed)> =
        state().downed.iter().filter(|(_, d)| d.player.is_some()).map(|(id, d)| (*id, d.clone())).collect();
    let mut s = state();
    s.rigs.retain(|id, _| bodies.iter().any(|(b, d)| b == id && d.down.rising.is_none()));
    // Bodies down and corpses push nobody as boxes (as on the clients).
    let skip: std::collections::HashSet<u32> = s.downed.keys().chain(s.corpses.keys()).copied().collect();
    drop(s);
    for (id, d) in bodies {
        if d.down.rising.is_some() {
            continue;
        }
        let Some(e) = host.entity(id) else { continue };
        let (Some(feet), Some(level)) = (e.position(&*host), e.level(&*host)) else { continue };
        let world = World { host: &*host, level };
        let mut s = state();
        let fresh = s.rigs.get(&id).is_none_or(|r| len(sub(feet, r.feet.1)) > 8.0);
        if fresh {
            let yaw = f64::from(e.rotation(&*host).map_or(0.0, |r| r[0]));
            let msg = KnockState {
                kick_x: d.kick[0] as f32,
                kick_y: d.kick[1] as f32,
                kick_z: d.kick[2] as f32,
                seed: d.seed as i32,
                ..KnockState::default()
            };
            let look = super::draw::Look::Player { size: f64::from(crate::injury::render::PLAYER_SCALE) };
            s.rigs.insert(id, client::new_rag(look, feet, yaw, &msg));
        } else if let Some(r) = s.rigs.get_mut(&id) {
            let pushers = super::push::pushers(&*host, level, r.body.centre(), id, &skip);
            super::push::push(&mut r.body, &pushers);
            client::follow(r, feet, &world);
        }
    }
}

/// A corpse shell: an invisible-to-vanilla frog (the clients draw its ragdoll) named by its tag.
/// A grave's is saved with its chunk.
pub fn summon_corpse(host: &mut dyn ServerHost, dimension: &str, pos: V3, tag: &CorpseTag) -> Option<u32> {
    let mut nbt = Compound::new();
    nbt.insert("CustomName".into(), Tag::String(tag.name().as_str().into()));
    nbt.insert("CustomNameVisible".into(), Tag::Byte(0));
    nbt.insert("Invulnerable".into(), Tag::Byte(1));
    nbt.insert("Silent".into(), Tag::Byte(1));
    nbt.insert("NoGravity".into(), Tag::Byte(1));
    nbt.insert("NoAI".into(), Tag::Byte(1));
    if tag.holds() {
        nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    }
    host.summon(dimension, crate::injury::limbs::SHELL_KIND, pos, nbt)
}

/// Discard corpse shell `shell` at tick `at`.
pub fn expire(shell: u32, at: i64) {
    state().corpses.insert(shell, at);
}

/// Leave corpses for the mobs that died, and clear them (and strays) away.
fn corpses(host: &mut dyn ServerHost, now: i64) {
    let (deaths, frogs) = {
        let mut s = state();
        (std::mem::take(&mut s.deaths), std::mem::take(&mut s.frogs))
    };
    for (id, worn) in deaths {
        let Some(e) = host.entity(id) else { continue };
        let Some(living) = host.living(e) else { continue };
        if living.baby(&*host).unwrap_or(false) {
            continue;
        }
        let (Some(pos), Some(kind)) = (e.position(&*host), e.kind(&*host).map(|k| k.id(&*host))) else { continue };
        // The dimension, from a player in the same level (nobody there sees it anyway).
        let level = e.level(&*host);
        let Some(dimension) = host.players().server_players().into_iter().find(|p| p.entity().level(&*host) == level).and_then(|p| p.dimension(&*host))
        else {
            continue;
        };
        let yaw = e.rotation(&*host).map_or(0.0, |r| r[0]);
        let kick = e.velocity(&*host).unwrap_or([0.0; 3]);
        let seed = {
            let mut s = state();
            s.rng.get_or_insert_with(|| Rng::new(now as u64 ^ 0xC0_4F5E)).next_u64() as u32
        };
        let variant = variant(&*host, e, &kind);
        let tag = CorpseTag { kind, entity: id, died: now, kick, seed, yaw, gear: worn, variant, ..CorpseTag::default() };
        if let Some(shell) = summon_corpse(host, &dimension.to_string(), pos, &tag) {
            expire(shell, now + CORPSE_TICKS);
        }
    }
    // Strays: a corpse shell nobody tracks (saved with its chunk) goes at once; a grave still
    // holding its items stays (`grave` takes it on).
    for f in frogs {
        let Some(e) = host.entity(f) else { continue };
        if state().corpses.contains_key(&f) {
            continue;
        }
        let Some(name) = e.name(&*host).filter(|n| n.starts_with(CORPSE_PREFIX)) else { continue };
        if CorpseTag::parse(&name).is_some_and(|t| t.holds()) {
            continue;
        }
        e.discard(host);
    }
    let gone: Vec<u32> = state().corpses.iter().filter(|(_, t)| now >= **t).map(|(id, _)| *id).collect();
    for id in gone {
        state().corpses.remove(&id);
        if let Some(e) = host.entity(id) {
            e.discard(host);
        }
    }
}

/// A move this long in a tick is a teleport, not a launch.
const TELEPORT: f64 = 12.0;

/// Whether a launch of `speed` commits: the body touches terrain the tick after, or still moves
/// at least a fifth of that speed the same way (`along`).
pub fn launch_commits(speed: f64, along: f64, ground: bool) -> bool {
    ground || along >= 0.2 * speed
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpse_tags_round_trip() {
        let t = CorpseTag { kind: "minecraft:zombie".into(), entity: 4711, died: 123_456, kick: [0.25, -0.125, 1.5], seed: 99, yaw: -37.5, gear: "minecraft:iron_helmet,1,-1;,0,-1".into(), variant: "cold".into(), grave: GRAVE, owner: 0xABCDEF0123, hash: "f00d".into(), slim: true };
        assert_eq!(CorpseTag::parse(&t.name()), Some(t));
        assert_eq!(CorpseTag::parse("goudatry_limb|x"), None);
    }

    #[test]
    fn crawl_spots_go_nearest_first_out_to_six() {
        let s = crawl_spots([10.3, 64.0, -4.7]);
        assert_eq!(s.len(), (13 * 13 - 1) * 3);
        let d = |p: &V3| ((p[0] - 10.3).powi(2) + (p[2] + 4.7).powi(2)).sqrt();
        assert!(d(&s[0]) < 1.5);
        assert!(s.iter().all(|p| d(p) < 6.0 * 1.5 + 1.0));
    }

    #[test]
    fn a_launch_commits_on_terrain_or_carried_speed() {
        assert!(launch_commits(1.5, 1.2, false), "still flying");
        assert!(launch_commits(1.5, 0.0, true), "hit the ground");
        assert!(!launch_commits(1.5, 0.1, false), "stopped dead in the air: a one-tick jump");
        assert!(!launch_commits(1.5, -0.8, false), "came straight back");
    }
}
