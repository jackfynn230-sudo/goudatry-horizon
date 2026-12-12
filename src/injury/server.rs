//! Server side of the injury system.
//!
//! The damage hooks only get a `LevelRandomHost` (no entity reads or writes), so everything the
//! hooks need about players and nearby attackers is cached here each tick, the hooks decide and
//! update the body in memory, and `server_tick` does everything that touches the world: the
//! vanilla health mirror, deaths, bleeding, penalties, sounds and the attachment sync.
//!
//! The lock is never held while calling into the game, because a call like `hurt` re-enters our
//! own damage hooks.

use super::anatomy::{Frame, Posture, posture_of};
use super::body::{Body, HitPlace, Impact, Impairment, MarkKind, REGIONS, Region};
use super::site::Site;
use super::stains;
use super::codec::BODY;
use super::limbs::{self, SeverFx};
use super::net::{self, Appearance, AppearanceSync};
use super::rules::{self, Profile, WeaponKind};
use crate::combat::contact::{self, Profile as StrikeProfile, StrikeContact, StrikeKind};
use super::sever;
use crate::math::*;
use mod_api::{
    ActiveEffect, AttributeModifier, AttributeOperation, EntityRef, EquipmentSlot, GameMode, Hand, Holder, Identifier,
    LivingIncomingDamageEvent, LivingDamagePreEvent, ModifierLifetime, PlayerRef, ProjectileImpactEvent, ServerHost,
    SoundSource, Text,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// What the hooks need to know about an online player.
#[derive(Clone)]
pub struct PlayerInfo {
    pub uuid: u128,
    pub max_hp: f32,
    /// Our running estimate of vanilla health during the tick.
    pub health: f32,
    pub absorption: f32,
    pub feet: V3,
    pub yaw: f64,
    pub look: V3,
    pub size: [f64; 2],
    pub posture: Posture,
    /// [head, chest, legs, feet] wear real armour.
    pub worn: [bool; 4],
    pub invulnerable: bool,
    pub alive: bool,
}

/// A living entity near a player, as an attacker.
#[derive(Clone, Copy)]
struct Attacker {
    eye: V3,
    look: V3,
    centre: V3,
    is_player: bool,
    weapon: WeaponKind,
    /// Where a mob without a moveset usually strikes (`combat::contact::profile`).
    strike: Option<StrikeProfile>,
}

/// What `living_incoming_damage` saw of the hit that `living_damage_pre` is about to size.
struct Incoming {
    source_pos: Option<V3>,
    victim_feet: V3,
}

struct DeathCause {
    damage_type: String,
    direct: u32,
    causing: u32,
}

enum Fx {
    Sound { uuid: u128, sound: &'static str, volume: f32, pitch: f32 },
    ActionBar { uuid: u128, text: String },
    Daze { uuid: u128, ticks: i32 },
}

#[derive(Default)]
pub struct Server {
    pub bodies: HashMap<u128, Body>,
    /// Online players by entity id.
    pub players: HashMap<u32, PlayerInfo>,
    attackers: HashMap<u32, Attacker>,
    incoming: HashMap<u32, Incoming>,
    /// Projectile impact segments by victim entity id, from `projectile_impact`.
    projectile_hits: HashMap<u32, (V3, V3)>,
    pending_death: HashMap<u128, DeathCause>,
    /// Entities we are killing ourselves: the damage hooks leave those hits alone.
    lethal: HashSet<u32>,
    totem: HashSet<u128>,
    pub dirty: HashSet<u128>,
    applied: HashMap<u128, Impairment>,
    fx: Vec<Fx>,
    /// Cuts to make real in the world next tick.
    pub severs: Vec<SeverFx>,
    /// Players whose fatal blow took the head, by body epoch: the head drops if they die.
    pub pending_behead: HashMap<u128, u64>,
    last_appearance: HashMap<u32, Appearance>,
    /// Each player's stance drop (milli-blocks) last tick, to notice a change.
    stance: HashMap<u128, u16>,
    /// Players whose box was nudged last tick (`refresh_size`), to un-nudge.
    bumped: Vec<EntityRef>,
    /// Boxes other systems asked to have re-asked (`request_size_refresh`).
    size_requests: Vec<EntityRef>,
    rng: Option<Rng>,
    tick: u64,
    /// The level's game time this tick (stains are dated by it; clients age them by it).
    pub game_time: i64,
}

pub fn server() -> MutexGuard<'static, Server> {
    static S: OnceLock<Mutex<Server>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

impl Server {
    fn rng(&mut self) -> &mut Rng {
        let tick = self.tick;
        self.rng.get_or_insert_with(|| Rng::new(0x60DA_7121 ^ tick))
    }
    pub fn new_epoch(&mut self) -> u64 {
        self.rng().next_u64() | 1
    }
}

// ---- damage hooks ---------------------------------------------------------------------------

pub fn on_incoming_damage(event: &LivingIncomingDamageEvent<'_>) {
    if event.cancelled {
        return;
    }
    let id = event.entity as u32;
    let mut s = server();
    if !s.players.contains_key(&id) || s.lethal.contains(&id) {
        return;
    }
    s.incoming.insert(id, Incoming { source_pos: event.source.position, victim_feet: event.victim.position });
}

pub fn on_projectile_impact(host: &dyn mod_api::Host, event: &ProjectileImpactEvent<'_>) {
    let Some(victim) = event.entity else { return };
    if !server().players.contains_key(&victim) {
        return;
    }
    let vel = host.entity(event.projectile).and_then(|p| p.velocity(host)).unwrap_or([0.0; 3]);
    let dir = if len(vel) > 1e-6 { norm(vel) } else { [0.0, -1.0, 0.0] };
    let seg = (sub(event.at, scale(dir, 2.0)), add(event.at, scale(dir, 2.0)));
    server().projectile_hits.insert(victim, seg);
}

/// Size one hit: route it over the body now, and give vanilla only the change of the vital
/// mirror, so vanilla never kills by itself (`InjuryService.routeFinalDamage`).
pub fn on_damage_pre(event: &mut LivingDamagePreEvent<'_>) {
    let id = event.entity as u32;
    // The combat system's swept contact for this hit, if it made one (taken even when unused,
    // so it never lingers for a later hit).
    let strike = contact::take(id);
    // A body lying down is hit where its limbs lie (the ragdoll's own lock, taken and let go
    // before ours).
    let lying = crate::ragdoll::server::lying_joints(id);
    let mut guard = server();
    let s = &mut *guard;
    if s.lethal.contains(&id) {
        return;
    }
    let now = s.game_time;
    stain_attacker(s, event, now);
    let Some(pc) = s.players.get(&id).cloned() else { return };
    if !pc.alive || pc.invulnerable || !s.bodies.contains_key(&pc.uuid) {
        return;
    }
    let amount = event.container.new_damage();
    if !(amount > 0.0) {
        return;
    }
    // Absorption is taken next by vanilla; only what passes it injures.
    let absorbed = amount.min(pc.absorption.max(0.0));
    let accepted = amount - absorbed;
    if let Some(p) = s.players.get_mut(&id) {
        p.absorption -= absorbed;
    }
    if accepted <= 1e-4 {
        return;
    }
    let dtype = event.source.damage_type;
    let direct = event.source.direct.max(0) as u32;
    let causing = event.source.causing.max(0) as u32;
    let attacker = s.attackers.get(&direct).copied().or_else(|| s.attackers.get(&causing).copied());
    let direct_living = direct != 0 && s.attackers.contains_key(&direct);
    let profile = rules::profile(dtype, direct_living);
    let incoming = s.incoming.remove(&id);
    let source_pos = incoming.as_ref().and_then(|i| i.source_pos);
    let projectile = s.projectile_hits.remove(&id);
    let mut feet = incoming.as_ref().map(|i| i.victim_feet).unwrap_or(pc.feet);
    let (missing, drop) = s.bodies.get(&pc.uuid).map_or((0, 0.0), |b| (b.missing_mask(), b.stance_drop()));
    // A legless or kneeling body sits lower than its box's feet.
    feet[1] -= drop;

    let (hit_at, strategy) = if profile == Profile::Contact {
        let jitter = s.rng().range(-0.18, 0.18);
        match &lying {
            Some((joints, size)) => {
                let body = super::lying::Lying { joints, size: *size };
                localize_lying(&body, missing, dtype, direct_living, attacker, strike, projectile, source_pos)
            }
            None => localize(&pc, feet, missing, dtype, direct_living, attacker, strike, projectile, source_pos, jitter),
        }
    } else {
        (None, "none")
    };
    let contact = hit_at.map(|(r, _)| r);
    let place = HitPlace { site: hit_at.map(|(_, site)| site), seed: (s.rng().next_u64() >> 33) as i32 };
    let struck = match profile {
        Profile::Contact | Profile::Torso => Some(contact.unwrap_or(Region::Torso)),
        Profile::Head => Some(Region::Head),
        Profile::LowerLegs | Profile::Distributed => None,
    };
    let mut weapon = if direct_living { attacker.map_or(WeaponKind::None, |a| a.weapon) } else { WeaponKind::None };
    // A strike's own kind says what it was: a swipe's claws or edge cut, a thrust or bite
    // punctures, a slam bruises.
    let strike_kind = if direct_living && profile == Profile::Contact {
        strike.map(|c| c.kind).or_else(|| attacker.and_then(|a| a.strike).map(|p| p.kind))
    } else {
        None
    };
    match strike_kind {
        Some(StrikeKind::Cut | StrikeKind::Stab) if weapon == WeaponKind::None || strike.is_some() => weapon = WeaponKind::Sharp,
        Some(StrikeKind::Blunt) if strike.is_some() && weapon != WeaponKind::Sharp => weapon = WeaponKind::Blunt,
        _ => {}
    }
    let impact = rules::impact(dtype, profile, weapon);
    let mut mark = rules::mark_kind(dtype, impact);
    if strike_kind == Some(StrikeKind::Stab) && mark == Some(MarkKind::Slash) {
        mark = Some(MarkKind::Puncture);
    }
    let coverage = match (profile, struck) {
        (Profile::Contact | Profile::Head, Some(r)) => rules::coverage(r, pc.worn),
        _ => 0.0,
    };

    let max_hp = pc.max_hp;
    let mut rng = s.rng().clone();
    let Some(body) = s.bodies.get_mut(&pc.uuid) else { return };
    let shares = rules::shares(profile, dtype, contact, body);
    let before = body.mirror(max_hp);
    let mut tissue = body.route(accepted, &shares, max_hp);
    // The blow's force on each part: its requested share, or what overflowed into it.
    let mut force = [0.0f32; 10];
    for &(r, share) in &shares {
        force[r.idx()] += accepted * share;
    }
    for r in REGIONS {
        if body.missing(r) {
            force[r.idx()] = 0.0;
        } else {
            force[r.idx()] = force[r.idx()].max(tissue[r.idx()]);
        }
    }
    let fall = profile == Profile::LowerLegs;
    let plan = sever::plan(body, max_hp, &tissue, &force, impact, struck, fall, &mut rng);
    if fall && !plan.cuts.is_empty() {
        sever::soak(&mut tissue, body, max_hp, &plan.cuts);
    }
    let head_contact = profile == Profile::Head || struck == Some(Region::Head);
    let head = Region::Head;
    let beheads = head_contact
        && sever::behead_chance(head.capacity(max_hp), body.integrity(head), tissue[head.idx()], force[head.idx()], impact)
            .is_some_and(|p| (rng.f() as f32) < p);
    let outcome = body.injure(&tissue, max_hp, impact, mark, struck, coverage, place);
    if let Some((r, at, _)) = outcome.cut_site {
        stains::own_cut(body, r, at, accepted, &mut rng, now);
    }
    let mut cuts = Vec::new();
    for (i, &(root, crushed)) in plan.cuts.iter().enumerate() {
        let token = rng.next_u64() | 1;
        if !body.sever(root, token).is_empty() {
            cuts.push(SeverFx {
                uuid: pc.uuid,
                root,
                token,
                epoch: body.epoch,
                crushed,
                primary: i == 0,
                drop_item: true,
                source: source_pos,
                verb: if crushed { "crushed off" } else { "severed" },
            });
        }
    }
    if beheads {
        body.behead();
    }
    let epoch = body.epoch;
    let vital = body.vital();
    let after = if vital <= 0.0 { 0.0 } else { body.mirror(max_hp) };
    let vanilla = (before - after).max(0.0).min((pc.health - 1.0).max(0.0));
    body.last_hit = format!(
        "source={dtype} profile={profile:?} strategy={strategy} region={} amount={accepted:.2} impact={impact:?} cover={coverage:.2} vital-mirror={after:.2}",
        struck.map_or("spread", |r| r.label()),
    );
    body.last_hit.truncate(256);
    event.container.set_new_damage(absorbed + vanilla);
    if let Some(p) = s.players.get_mut(&id) {
        p.health -= vanilla;
    }
    if vital <= 0.0 {
        s.pending_death.entry(pc.uuid).or_insert(DeathCause { damage_type: dtype.to_string(), direct, causing });
    }
    if beheads {
        s.pending_behead.insert(pc.uuid, epoch);
    }
    s.severs.extend(cuts);
    s.rng = Some(rng);
    s.dirty.insert(pc.uuid);
    if outcome.bleeding {
        s.fx.push(Fx::Sound { uuid: pc.uuid, sound: "goudatry:injury.wet_hit", volume: 0.8, pitch: 1.0 });
    }
    if let Some(r) = outcome.new_fracture {
        s.fx.push(Fx::Sound { uuid: pc.uuid, sound: "goudatry:injury.fracture", volume: 1.0, pitch: 1.0 });
        s.fx.push(Fx::ActionBar { uuid: pc.uuid, text: format!("Your {} is broken.", r.label().to_lowercase()) });
    }
    if outcome.new_concussion {
        // Out cold (injury Phase 3): a medical knockout.
        crate::ragdoll::server::knock(id, crate::ragdoll::knock::Kind::Medical, crate::ragdoll::knock::CONCUSSION, [0.0; 3]);
        s.fx.push(Fx::ActionBar { uuid: pc.uuid, text: "You are concussed.".into() });
    }
}

/// A player's melee hit on something that bleeds bloodies their fists or arms.
fn stain_attacker(s: &mut Server, event: &LivingDamagePreEvent<'_>, now: i64) {
    let (direct, causing) = (event.source.direct, event.source.causing);
    if direct <= 0 || direct != causing || event.source.damage_type != "minecraft:player_attack" {
        return;
    }
    let force = event.container.new_damage();
    let Some(rgb) = stains::blood_of(event.kind) else { return };
    if !(force > 0.0) {
        return;
    }
    let Some(attacker) = s.players.get(&(direct as u32)).cloned() else { return };
    let striker = match s.attackers.get(&(direct as u32)).map(|a| a.weapon) {
        Some(WeaponKind::None) | None => stains::Striker::Fists,
        _ => stains::Striker::Weapon,
    };
    let mut rng = s.rng().clone();
    if let Some(b) = s.bodies.get_mut(&attacker.uuid) {
        stains::struck_bleeder(b, striker, force, rgb, &mut rng, now);
        s.dirty.insert(attacker.uuid);
    }
    s.rng = Some(rng);
}

/// Which region a hit on a body lying down lands on: the limb the blow touches, or with no
/// contact of its own, the part nearest where it came from.
#[allow(clippy::too_many_arguments)]
fn localize_lying(
    body: &super::lying::Lying<'_>,
    missing: u16,
    dtype: &str,
    direct_living: bool,
    attacker: Option<Attacker>,
    strike: Option<StrikeContact>,
    projectile: Option<(V3, V3)>,
    source_pos: Option<V3>,
) -> (Option<(Region, Site)>, &'static str) {
    if let Some((a, b)) = projectile {
        let d = norm(sub(b, a));
        let hit = body.raycast_site(sub(a, scale(d, 0.5)), add(b, scale(d, 0.8)), missing);
        return (hit.or_else(|| body.toward(a, missing)), "lying-projectile");
    }
    if rules::is_projectile(dtype) {
        return match source_pos {
            Some(src) => (body.toward(src, missing), "lying-projectile-trace"),
            None => (None, "projectile-no-trace"),
        };
    }
    if direct_living {
        if let Some(c) = strike {
            let d = norm(c.dir);
            if let Some(hit) = body.raycast_site(sub(c.point, scale(d, 1.2)), add(c.point, scale(d, 1.2)), missing) {
                return (Some(hit), "lying-strike-contact");
            }
        }
        if let Some(a) = attacker {
            if a.is_player {
                let ray = body.raycast_site(a.eye, add(a.eye, scale(norm(a.look), 8.0)), missing);
                return (ray.or_else(|| body.toward(a.eye, missing)), "lying-player-look");
            }
            return (body.toward(a.centre, missing), "lying-mob-nearest");
        }
    }
    (None, "no-contact")
}

/// Which region a located hit lands on (`InjuryHitScope`).
#[allow(clippy::too_many_arguments)]
fn localize(
    pc: &PlayerInfo,
    feet: V3,
    missing: u16,
    dtype: &str,
    direct_living: bool,
    attacker: Option<Attacker>,
    strike: Option<StrikeContact>,
    projectile: Option<(V3, V3)>,
    source_pos: Option<V3>,
    jitter: f64,
) -> (Option<(Region, Site)>, &'static str) {
    let Some(frame) = Frame::new(feet, pc.yaw, pc.look, pc.size, pc.posture) else {
        return (None, "unsupported-pose");
    };
    if let Some((a, b)) = projectile {
        return (frame.raycast_site(a, b, missing), "projectile-impact");
    }
    if rules::is_projectile(dtype) {
        // No captured impact: trace from where the projectile was toward the body's axis.
        if let Some(src) = source_pos {
            let aim = frame.axis_point((src[1] - feet[1]).clamp(0.1 * pc.size[1], 0.92 * pc.size[1]));
            let dir = norm(sub(aim, src));
            return (frame.raycast_site(sub(src, scale(dir, 1.0)), add(aim, scale(dir, 1.0)), missing), "projectile-trace");
        }
        return (None, "projectile-no-trace");
    }
    if direct_living {
        // A combat move's swept contact: the point its arc met the body, along the blow.
        if let Some(c) = strike {
            let d = norm(c.dir);
            if let Some(hit) = frame.raycast_site(sub(c.point, scale(d, 1.2)), add(c.point, scale(d, 1.2)), missing) {
                return (Some(hit), "strike-contact");
            }
        }
        if let Some(a) = attacker {
            if let (false, Some(p)) = (a.is_player, a.strike) {
                // A mob's usual strike: at its height on the body, from its right or left, from
                // above or below.
                let h = (p.height * pc.size[1] + jitter * 0.5).clamp(0.08 * pc.size[1], 0.95 * pc.size[1]);
                let aim = frame.axis_point(h);
                let f = norm([a.look[0], 0.0, a.look[2]]);
                let right = [-f[2], 0.0, f[0]];
                let from = add(add(a.centre, scale(right, p.side * 0.6)), [0.0, p.down * 0.6, 0.0]);
                let through = add(aim, sub(aim, from));
                if let Some(hit) = frame.raycast_site(from, through, missing) {
                    return (Some(hit), "mob-strike-profile");
                }
            }
            if a.is_player {
                return (frame.raycast_site(a.eye, add(a.eye, scale(norm(a.look), 8.0)), missing), "player-look-ray");
            }
            // Mob melee estimate: from the attacker's centre to the target's axis at the
            // attacker's height, with a little swing spread.
            let h = (a.centre[1] - feet[1] + jitter).clamp(0.1 * pc.size[1], 0.92 * pc.size[1]);
            let aim = frame.axis_point(h);
            let through = add(aim, sub(aim, a.centre));
            return (frame.raycast_site(a.centre, through, missing), "mob-melee-estimate");
        }
    }
    (None, "no-contact")
}

// ---- tick ----------------------------------------------------------------------------------

fn worn_armor(host: &dyn mod_api::Host, living: mod_api::LivingRef) -> [bool; 4] {
    let slot = |s: EquipmentSlot| {
        living
            .equipment(host, s)
            .filter(|st| st.count() > 0)
            .is_some_and(|st| rules::is_armor_item(&st.item().id(host)))
    };
    [slot(EquipmentSlot::Head), slot(EquipmentSlot::Chest), slot(EquipmentSlot::Legs), slot(EquipmentSlot::Feet)]
}

fn weapon_of(host: &dyn mod_api::Host, living: mod_api::LivingRef) -> WeaponKind {
    let id = living.hand_item(host, Hand::Main).filter(|s| s.count() > 0).map(|s| s.item().id(host));
    rules::weapon_kind(id.as_deref())
}

/// A snapshot of one online player, read from the game without the lock.
struct Snapshot {
    player: PlayerRef,
    info: PlayerInfo,
    food: i32,
    dimension: String,
    in_water: bool,
    in_rain: bool,
    game_time: i64,
}

fn snapshot(host: &dyn mod_api::Host, player: PlayerRef) -> Option<Snapshot> {
    let entity = player.entity();
    let living = host.living(entity)?;
    let bbox = entity.bounding_box(host)?;
    let mode = player.game_mode(host);
    let level = entity.level(host);
    let feet = entity.position(host)?;
    let block = [feet[0].floor() as i32, (feet[1] + 1.0).floor() as i32, feet[2].floor() as i32];
    Some(Snapshot {
        player,
        dimension: player.dimension(host).map(|d| d.to_string()).unwrap_or_default(),
        food: player.food(host).map_or(20, |f| f.level),
        in_water: entity.is_in_water(host).unwrap_or(false),
        in_rain: level.and_then(|l| l.is_raining_at(host, block)).unwrap_or(false),
        game_time: level.and_then(|l| l.game_time(host)).unwrap_or(0),
        info: PlayerInfo {
            uuid: player.uuid(),
            max_hp: living.max_health(host)?.max(1.0),
            health: living.health(host)?,
            absorption: living.absorption(host).unwrap_or(0.0),
            feet: entity.position(host)?,
            yaw: f64::from(entity.body_yaw(host).unwrap_or(0.0)),
            look: entity.view_vector(host).unwrap_or([0.0, 0.0, 1.0]),
            size: [bbox[1][0] - bbox[0][0], bbox[1][1] - bbox[0][1]],
            posture: posture_of(entity.pose(host).unwrap_or("standing")),
            worn: worn_armor(host, living),
            invulnerable: matches!(mode, Some(GameMode::Creative | GameMode::Spectator)),
            alive: living.health(host)? > 0.0,
        },
    })
}

pub fn load_body(host: &mut dyn ServerHost, uuid: u128) {
    if let Some(p) = host.player(uuid) {
        limbs::remember_skin(&*host, p);
    }
    let stored = BODY.get_existing(host, Holder::Player(uuid)).ok().flatten();
    let mut s = server();
    let body = match stored {
        Some(b) => b,
        None => {
            let epoch = s.new_epoch();
            s.dirty.insert(uuid);
            Body::fresh(epoch)
        }
    };
    s.bodies.insert(uuid, body);
    s.applied.remove(&uuid);
}

pub fn unload_body(host: &mut dyn ServerHost, uuid: u128) {
    let body = {
        let mut s = server();
        s.players.retain(|_, p| p.uuid != uuid);
        s.applied.remove(&uuid);
        s.stance.remove(&uuid);
        s.dirty.remove(&uuid);
        s.pending_death.remove(&uuid);
        s.pending_behead.remove(&uuid);
        s.bodies.remove(&uuid)
    };
    if let Some(b) = body {
        let _ = BODY.set(host, Holder::Player(uuid), b);
    }
}

pub fn fresh_body(uuid: u128) {
    let mut s = server();
    let epoch = s.new_epoch();
    s.bodies.insert(uuid, Body::fresh(epoch));
    s.dirty.insert(uuid);
    s.applied.remove(&uuid);
    s.pending_death.remove(&uuid);
    s.pending_behead.remove(&uuid);
}

pub fn on_totem(uuid: u128) {
    server().totem.insert(uuid);
}

pub fn tick(host: &mut dyn ServerHost) {
    let players = host.players().server_players();
    let snaps: Vec<Snapshot> = players.into_iter().filter_map(|p| snapshot(&*host, p)).collect();

    // Bodies for anyone who joined before we saw them (a reload, the first tick).
    let missing: Vec<u128> = {
        let s = server();
        snaps.iter().map(|sn| sn.info.uuid).filter(|u| !s.bodies.contains_key(u)).collect()
    };
    for uuid in missing {
        load_body(host, uuid);
    }

    // Attackers near each player, for hit localization during the next tick.
    let player_ids: HashSet<u32> = snaps.iter().map(|s| s.player.entity().id()).collect();
    let mut attackers = HashMap::new();
    for sn in &snaps {
        let Some(level) = sn.player.level(&*host) else { continue };
        let r = [7.0; 3];
        let Some(near) = level.entities_in(&*host, sub(sn.info.feet, r), add(sn.info.feet, r)) else { continue };
        for e in near {
            if attackers.contains_key(&e.id()) {
                continue;
            }
            let Some(living) = host.living(e) else { continue };
            let (Some(eye), Some(bbox)) = (e.eye_position(&*host), e.bounding_box(&*host)) else { continue };
            attackers.insert(
                e.id(),
                Attacker {
                    eye,
                    look: e.view_vector(&*host).unwrap_or([0.0, 0.0, 1.0]),
                    centre: scale(add(bbox[0], bbox[1]), 0.5),
                    is_player: player_ids.contains(&e.id()),
                    weapon: weapon_of(&*host, living),
                    strike: e.kind(&*host).and_then(|k| contact::profile(&k.id(&*host))),
                },
            );
        }
    }

    let regen_key = host.effect_key("minecraft:regeneration");
    let regen: HashMap<u128, i32> = snaps
        .iter()
        .filter_map(|sn| {
            let living = host.living(sn.player.entity())?;
            let e = living.effect(&*host, regen_key?)?;
            Some((sn.info.uuid, e.amplifier))
        })
        .collect();

    // Deaths decided by the hooks or the clocks: kill with the hit's own source, so totems,
    // death messages and kill credit behave as vanilla.
    let deaths: Vec<(u128, DeathCause)> = {
        let mut s = server();
        s.pending_death.drain().collect()
    };
    for (uuid, cause) in deaths {
        let Some(sn) = snaps.iter().find(|sn| sn.info.uuid == uuid) else { continue };
        if !sn.info.alive || sn.info.invulnerable {
            continue;
        }
        let entity = sn.player.entity();
        let id = entity.id();
        server().lethal.insert(id);
        let direct = (cause.direct != 0).then(|| host.entity(cause.direct)).flatten();
        let causing = (cause.causing != 0).then(|| host.entity(cause.causing)).flatten();
        let landed = entity.hurt(host, &cause.damage_type, 1.0e6, direct, causing) == Some(true);
        let still = host.living(entity).and_then(|l| l.health(&*host)).unwrap_or(0.0);
        if !landed && still > 0.0 && !server().totem.contains(&uuid) {
            let _ = entity.hurt(host, "minecraft:generic_kill", 1.0e6, None, None);
        }
        let still = host.living(entity).and_then(|l| l.health(&*host)).unwrap_or(0.0);
        let behead = server().pending_behead.remove(&uuid);
        if let (Some(epoch), true) = (behead, still <= 0.0) {
            limbs::drop_head(host, uuid, epoch);
        }
        let mut s = server();
        s.lethal.remove(&id);
        if still <= 0.0 && behead.is_some() {
            if let Some(b) = s.bodies.get_mut(&uuid) {
                b.beheaded = true;
            }
            s.dirty.insert(uuid);
        }
        if still > 0.0 {
            // A totem (or another mod) kept them alive: the vitals take vanilla's health.
            let max_hp = sn.info.max_hp;
            if let Some(b) = s.bodies.get_mut(&uuid) {
                b.heal_vitals_to(still.max(1.0) / max_hp);
            }
            s.dirty.insert(uuid);
        }
    }

    // The rules, under the lock; world writes are collected and done after.
    let mut health_writes: Vec<(EntityRef, f32)> = Vec::new();
    let mut exhaustion: Vec<(PlayerRef, f32)> = Vec::new();
    let mut modifiers: Vec<(EntityRef, Impairment, Option<Impairment>)> = Vec::new();
    let mut no_sprint: Vec<EntityRef> = Vec::new();
    let mut bumps: Vec<EntityRef> = Vec::new();
    let unbumps: Vec<EntityRef>;
    let mut syncs: Vec<(u128, Body)> = Vec::new();
    let fx: Vec<Fx>;
    let severs: Vec<SeverFx>;
    let mut epochs: HashMap<u128, u64> = HashMap::new();
    let mut appearance: Option<Vec<(String, Appearance)>> = None;
    {
        let mut guard = server();
        let s = &mut *guard;
        s.tick += 1;
        let tick = s.tick;
        let second = tick % 20 == 0;
        if let Some(t) = snaps.iter().map(|sn| sn.game_time).max() {
            s.game_time = t;
        }
        s.attackers = attackers;
        s.incoming.clear();
        s.projectile_hits.clear();
        s.totem.clear();
        s.players.clear();
        for sn in &snaps {
            let mut info = sn.info.clone();
            let uuid = info.uuid;
            let max_hp = info.max_hp;
            let Some(body) = s.bodies.get_mut(&uuid) else { continue };
            let mut changed = false;
            if info.alive && !info.invulnerable {
                // Reconcile vanilla health with the mirror: a rise is a heal reaching every
                // region (food regen, potions), a drop came from outside our routing.
                let expected = body.mirror(max_hp);
                let delta = info.health - expected;
                if delta > 0.01 {
                    body.heal_all(delta, max_hp);
                    changed = true;
                } else if delta < -0.01 && info.health > 1.0 {
                    body.drain_vitals(-delta / max_hp, 0.0);
                    changed = true;
                }
                // Regeneration also mends limbs once the vitals are full.
                if let Some(&amp) = regen.get(&uuid) {
                    let every = (50u64 >> amp.clamp(0, 31)).max(1);
                    if body.vital() >= 1.0 && tick % every == 0 && body.regions.iter().any(|r| r.integrity < 1.0) {
                        body.heal_all(1.0, max_hp);
                        changed = true;
                    }
                }
                if second {
                    let mut rng = s.rng.clone().unwrap_or_else(|| Rng::new(tick));
                    changed |= stains::bleeding_second(body, &mut rng, sn.game_time);
                    s.rng = Some(rng);
                    let med = body.medical_second(max_hp, sn.food >= 18, false);
                    let blood = body.blood_second(max_hp, sn.food, tick as i64, false);
                    changed |= med.changed || blood.changed;
                    let cost = 6.0 * med.repaired_points + 20.0 * blood.blood_gained;
                    if cost > 0.0 {
                        exhaustion.push((sn.player, cost));
                    }
                    if let Some(ticks) = blood.faint_ticks {
                        let id = sn.player.entity().id();
                        crate::ragdoll::server::knock(id, crate::ragdoll::knock::Kind::Medical, i64::from(ticks), [0.0; 3]);
                        s.fx.push(Fx::ActionBar { uuid, text: "You pass out from blood loss.".into() });
                    }
                }
                if body.vital() <= 0.0 {
                    s.pending_death.entry(uuid).or_insert(DeathCause {
                        damage_type: "goudatry:bleeding".into(),
                        direct: 0,
                        causing: 0,
                    });
                } else {
                    let mirror = body.mirror(max_hp);
                    if (mirror - info.health).abs() > 0.01 {
                        health_writes.push((sn.player.entity(), mirror));
                    }
                    info.health = mirror;
                }
            } else if info.invulnerable && second {
                changed |= body.blood_second(max_hp, sn.food, tick as i64, true).changed;
            }
            if second && stains::wash_second(body, sn.in_water, sn.in_rain, tick / 20) {
                changed = true;
            }
            if changed {
                s.dirty.insert(uuid);
            }
            let imp = if info.invulnerable { body.amputation_impairment() } else { body.impairment() };
            if imp.legs_unavailable == 2 {
                no_sprint.push(sn.player.entity());
            }
            let old = s.applied.get(&uuid).copied();
            if old != Some(imp) {
                modifiers.push((sn.player.entity(), imp, old));
                s.applied.insert(uuid, imp);
            }
            let drop = (body.stance_drop() * 1000.0).round() as u16;
            // Also on first sight with a stance: a player who logs in legless got vanilla's box.
            if s.stance.insert(uuid, drop).map_or(drop != 0, |d| d != drop) {
                bumps.push(sn.player.entity());
            }
            s.players.insert(sn.player.entity().id(), info);
        }
        for uuid in std::mem::take(&mut s.dirty) {
            if let Some(b) = s.bodies.get(&uuid) {
                syncs.push((uuid, b.clone()));
            }
        }
        for e in std::mem::take(&mut s.size_requests) {
            if !bumps.contains(&e) {
                bumps.push(e);
            }
        }
        unbumps = std::mem::replace(&mut s.bumped, bumps.clone());
        fx = std::mem::take(&mut s.fx);
        severs = std::mem::take(&mut s.severs);
        for (&uuid, b) in &s.bodies {
            epochs.insert(uuid, b.epoch);
        }
        // What other clients draw of each player; sent on change and every two seconds.
        let views: Vec<(String, Appearance)> = snaps
            .iter()
            .filter_map(|sn| {
                let b = s.bodies.get(&sn.info.uuid)?;
                let (hi, lo) = net::split_uuid(sn.info.uuid);
                Some((
                    sn.dimension.clone(),
                    Appearance {
                        entity: sn.player.entity().id() as i32,
                        uuid_hi: hi,
                        uuid_lo: lo,
                        missing: b.missing_mask(),
                        stumps: b.stump_mask(),
                        open: b.open_stump_mask(),
                        beheaded: b.beheaded,
                        drop_milli: (b.stance_drop() * 1000.0).round() as u16,
                        skin: limbs::skin(sn.info.uuid).hash,
                    },
                ))
            })
            .collect();
        let changed = views.len() != s.last_appearance.len()
            || views.iter().any(|(_, a)| s.last_appearance.get(&(a.entity as u32)) != Some(a));
        if changed || tick % 40 == 0 {
            s.last_appearance = views.iter().map(|(_, a)| (a.entity as u32, a.clone())).collect();
            appearance = Some(views);
        }
    }

    for (entity, hp) in health_writes {
        if let Some(l) = host.living(entity) {
            l.set_health(host, hp);
        }
    }
    for (player, amount) in exhaustion {
        player.add_exhaustion(host, amount);
    }
    for (entity, imp, old) in modifiers {
        apply_modifiers(host, entity, imp, old);
    }
    for entity in unbumps {
        refresh_size(host, entity, false);
    }
    for entity in bumps {
        refresh_size(host, entity, true);
    }
    for entity in no_sprint {
        if let Some(l) = host.living(entity) {
            l.set_sprinting(host, false);
        }
    }
    for (uuid, body) in syncs {
        let _ = BODY.set(host, Holder::Player(uuid), body);
    }
    for f in fx {
        run_fx(host, f);
    }
    for cut in severs {
        limbs::run_sever(host, cut);
    }
    if let (Some(views), Some(sync)) = (appearance, net::APPEARANCE.get()) {
        for sn in &snaps {
            let players: Vec<Appearance> =
                views.iter().filter(|(d, _)| *d == sn.dimension).map(|(_, a)| a.clone()).collect();
            let _ = sync.send(host, sn.player, &AppearanceSync { players });
        }
    }
    limbs::tick(host, &epochs);
}

/// The box a legless or kneeling player has (`entity_size`): width, height, eye height.
pub fn stance_size(entity: u32, size: [f32; 3]) -> Option<[f32; 3]> {
    let s = server();
    let uuid = s.players.get(&entity)?.uuid;
    let drop = s.bodies.get(&uuid)?.stance_drop();
    stance_box(drop, size)
}

/// Shared with the client: the box for a body `drop` blocks below standing.
pub fn stance_box(drop: f64, size: [f32; 3]) -> Option<[f32; 3]> {
    if drop <= 0.0 || size[1] < 1.2 {
        return None;
    }
    if drop >= 0.75 {
        return Some([0.6, 1.0, 0.85]);
    }
    let d = drop as f32;
    Some([size[0], (1.8 - d).min(size[1]), 1.62 - d])
}

/// Cut `root` off now, without dropping a limb (`/injury sever`).
pub fn command_sever(uuid: u128, root: Region) -> Result<(), String> {
    let mut guard = server();
    let s = &mut *guard;
    let token = s.rng().next_u64() | 1;
    let Some(body) = s.bodies.get_mut(&uuid) else { return Err("No body loaded for that player.".into()) };
    if body.missing(root) {
        return Err(format!("{} is already missing; use /injury reset to restore.", root.label()));
    }
    body.sever(root, token);
    let epoch = body.epoch;
    s.severs.push(SeverFx {
        uuid,
        root,
        token,
        epoch,
        crushed: false,
        primary: true,
        drop_item: false,
        source: None,
        verb: "severed",
    });
    s.dirty.insert(uuid);
    Ok(())
}

/// A test wound (`/injury wound <part> <kind> [damage]`, `/injury break <part>`): one hit on one
/// region, at a random place on its front or sides, as a real hit of that kind would land.
pub fn command_wound(uuid: u128, region: Region, kind: Option<MarkKind>, damage: f32, max_hp: f32) -> Result<String, String> {
    let mut guard = server();
    let s = &mut *guard;
    let now = s.game_time;
    let mut rng = s.rng().clone();
    let Some(body) = s.bodies.get_mut(&uuid) else { return Err("No body loaded for that player.".into()) };
    if body.missing(region) {
        return Err(format!("{} is missing; use /injury reset to restore.", region.label()));
    }
    let face = crate::injury::site::FACES[(rng.next_u64() % 4) as usize];
    let site = Site { face, u: (60 + rng.next_u64() % 136) as u8, v: (50 + rng.next_u64() % 156) as u8 };
    let place = HitPlace { site: Some(site), seed: (rng.next_u64() >> 33) as i32 };
    let impact = match kind {
        Some(MarkKind::Slash | MarkKind::Puncture) => Impact::Sharp,
        Some(MarkKind::Burn) => Impact::Other,
        _ => Impact::Blunt,
    };
    let mut tissue = [0.0f32; 10];
    tissue[region.idx()] = damage;
    let outcome = body.injure(&tissue, max_hp, impact, kind, Some(region), 0.0, place);
    if let Some((r, at, _)) = outcome.cut_site {
        stains::own_cut(body, r, at, damage, &mut rng, now);
    }
    let msg = format!(
        "{}: {:.0}% left{}{}",
        region.label(),
        body.integrity(region) * 100.0,
        if body.is_broken(region) { ", broken" } else { "" },
        if body.r(region).wound.open { ", open wound" } else { "" }
    );
    *s.rng() = rng;
    s.dirty.insert(uuid);
    Ok(msg)
}

/// Take the head off now (`/injury behead`): fatal, through the normal death path.
pub fn command_behead(uuid: u128) -> Result<(), String> {
    let mut s = server();
    let Some(body) = s.bodies.get_mut(&uuid) else { return Err("No body loaded for that player.".into()) };
    body.behead();
    let epoch = body.epoch;
    s.pending_behead.insert(uuid, epoch);
    s.pending_death.insert(uuid, DeathCause { damage_type: "minecraft:generic".into(), direct: 0, causing: 0 });
    s.dirty.insert(uuid);
    Ok(())
}

const MODIFIERS: [(&str, &str); 5] = [
    ("minecraft:movement_speed", "goudatry:injury_speed"),
    ("minecraft:jump_strength", "goudatry:injury_jump"),
    ("minecraft:attack_speed", "goudatry:injury_attack_speed"),
    ("minecraft:block_break_speed", "goudatry:injury_mining"),
    ("minecraft:attack_damage", "goudatry:injury_blood_weakness"),
];

const SIZE_NUDGE: &str = "goudatry:injury_stance_refresh";

/// The box only changes when the game asks `entity_size` again (a pose or scale change), so a
/// stance change (a cut, `/injury reset`, death) nudges `minecraft:scale` by a hair for one tick:
/// adding the nudge asks on both sides, and taking it off next tick asks again, by when the
/// client has the new body too.
fn refresh_size(host: &mut dyn ServerHost, entity: EntityRef, on: bool) {
    refresh_size_now(host, entity, on);
}

/// Ask the game for `entity`'s box again (this tick and the next), as a stance change does:
/// Phase 3's lying box when a body goes down and gets up. Players and mobs alike.
pub fn request_size_refresh(entity: EntityRef) {
    server().size_requests.push(entity);
}

/// A player's standing height: 1.0 legless, else 1.8.
pub fn standing_height(entity: u32) -> f64 {
    let s = server();
    let legless = s.players.get(&entity).and_then(|p| s.bodies.get(&p.uuid)).is_some_and(|b| b.legless());
    if legless { 1.0 } else { 1.8 }
}

fn refresh_size_now(host: &mut dyn ServerHost, entity: EntityRef, on: bool) {
    let (Some(living), Ok(id)) = (host.living(entity), Identifier::parse(SIZE_NUDGE)) else { return };
    living.remove_attribute_modifier(host, "minecraft:scale", &id);
    if on {
        let m = AttributeModifier::new(id, 1.0e-4, AttributeOperation::AddMultipliedTotal);
        living.add_attribute_modifier(host, "minecraft:scale", m, ModifierLifetime::Transient);
    }
}

fn apply_modifiers(host: &mut dyn ServerHost, entity: EntityRef, imp: Impairment, old: Option<Impairment>) {
    let Some(living) = host.living(entity) else { return };
    let amounts = [imp.speed, imp.jump, imp.attack_speed, imp.mining, imp.attack_damage];
    let olds = old.map(|o| [o.speed, o.jump, o.attack_speed, o.mining, o.attack_damage]);
    for (i, (attribute, id)) in MODIFIERS.iter().enumerate() {
        if olds.is_some_and(|o| o[i] == amounts[i]) {
            continue;
        }
        let Ok(id) = Identifier::parse(id) else { continue };
        living.remove_attribute_modifier(host, attribute, &id);
        if amounts[i].abs() > 1e-6 {
            let m = AttributeModifier::new(id, amounts[i], AttributeOperation::AddMultipliedTotal);
            living.add_attribute_modifier(host, attribute, m, ModifierLifetime::Transient);
        }
    }
}

/// The effects a faint or concussion daze puts on (ambient, particles hidden).
const DAZE: [(&str, i32); 3] = [("minecraft:nausea", 0), ("minecraft:slowness", 3), ("minecraft:mining_fatigue", 2)];

/// `/injury reset`: take off a daze we put on, leaving the same effects from anything else
/// (a potion, a guardian) alone.
pub fn clear_daze(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(living) = host.living(entity) else { return };
    let Some(effects) = living.effects(&*host) else { return };
    for (id, amp) in DAZE {
        let Some(key) = host.effect_key(id) else { continue };
        if effects.iter().any(|e| e.id == key && e.amplifier == amp && e.ambient && !e.visible) {
            living.remove_effect(host, key);
        }
    }
}

fn run_fx(host: &mut dyn ServerHost, f: Fx) {
    match f {
        Fx::Sound { uuid, sound, volume, pitch } => {
            let Some(p) = host.player(uuid) else { return };
            let (Some(level), Some(pos)) = (p.level(&*host), p.entity().position(&*host)) else { return };
            level.play_sound(host, sound, add(pos, [0.0, 1.0, 0.0]), SoundSource::Players, volume, pitch);
        }
        Fx::ActionBar { uuid, text } => {
            if let Some(p) = host.player(uuid) {
                let _ = p.action_bar(host, Text::literal(text));
            }
        }
        Fx::Daze { uuid, ticks } => {
            let Some(p) = host.player(uuid) else { return };
            let Some(living) = host.living(p.entity()) else { return };
            for (id, amp) in DAZE {
                if let Some(key) = host.effect_key(id) {
                    living.add_effect(host, &ActiveEffect::new(key, ticks, amp, true, false, true));
                }
            }
        }
    }
}

// ---- gating ---------------------------------------------------------------------------------

/// Hand availability for one hand of a player. Main hand = right arm (right-handed players;
/// the main-arm option isn't readable from the SDK yet).
pub fn hand_available(body: &Body, hand: Hand) -> bool {
    body.hand_available(hand == Hand::Off)
}
