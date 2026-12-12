//! Combat pass 4: ranged shots. A blaze's, a ghast's or a breeze's shot is caught as it joins
//! the level and held glowing at the muzzle for a telegraph (a 3D charge flash and a sound), then
//! released at the shooter's target. In flight, any mob's fireball or wind charge meeting a
//! player is answered by their guard: a parry sends it back at its shooter as theirs, a raised
//! shield stops it for stamina. A roll's invulnerability already covers the hit itself.
//!
//! A child of `server` (it reads the players' guards and stamina under the same lock).

use super::*;

/// The shots this watches.
pub const TRACKED: &[&str] = &[
    "minecraft:small_fireball",
    "minecraft:fireball",
    "minecraft:wind_charge",
    "minecraft:breeze_wind_charge",
    // Pass 5: arrows (a skeleton's, a pillager's), a drowned's trident, a shulker's bullet, a
    // llama's spit, a snow golem's snowball.
    "minecraft:arrow",
    "minecraft:spectral_arrow",
    "minecraft:trident",
    "minecraft:shulker_bullet",
    "minecraft:llama_spit",
    "minecraft:snowball",
];

/// How long a shooter's shot is held at the muzzle (ticks), by the shooter: None leaves its
/// shot as fired.
pub fn hold_for(shooter: &str) -> Option<i64> {
    match shooter {
        "minecraft:blaze" => Some(8),
        "minecraft:ghast" => Some(14),
        "minecraft:breeze" => Some(10),
        "minecraft:shulker" => Some(10),
        "minecraft:llama" | "minecraft:trader_llama" => Some(8),
        "minecraft:snow_golem" => Some(5),
        _ => None,
    }
}

/// The telegraph's sound for a shooter (id, pitch).
fn charge_sound(shooter: &str) -> (&'static str, f32) {
    match shooter {
        "minecraft:ghast" => ("minecraft:entity.ghast.warn", 1.0),
        "minecraft:breeze" => ("minecraft:entity.breeze.charge", 1.2),
        "minecraft:shulker" => ("minecraft:entity.shulker.ambient", 1.4),
        "minecraft:llama" | "minecraft:trader_llama" => ("minecraft:entity.llama.angry", 1.2),
        "minecraft:snow_golem" => ("minecraft:entity.snow_golem.ambient", 1.4),
        _ => ("minecraft:entity.blaze.ambient", 1.4),
    }
}

/// How near (blocks, to the chest) a shot is met by a guard.
pub const MEET: f64 = 1.6;
/// How fast a parried shot flies back, against how it came.
pub const DEFLECT_SPEED: f64 = 1.3;
/// How long a shot is watched (ticks) before it is forgotten.
const WATCH: i64 = 140;

#[derive(Clone, Debug)]
pub struct Shot {
    pub shooter: Option<u32>,
    pub shooter_kind: String,
    pub release: i64,
    pub joined: i64,
    pub muzzle: V3,
    pub speed: f64,
    pub dir: V3,
    pub released: bool,
    /// A shulker's bullet steers itself: a parry knocks it out of the air instead.
    pub homing: bool,
}

/// A shot joined a level (`entity_join_level`): it is looked at next tick.
pub fn on_joined(id: u32, kind: &str) {
    if TRACKED.contains(&kind) {
        let mut s = combat();
        if s.shots_new.len() < 256 {
            s.shots_new.push(id);
        }
    }
}

/// What a guard does with a shot meeting it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Met {
    Parried,
    Stopped,
    Through,
}

/// A guard meeting a shot coming along `vel`: `to_shot` is from the player toward it.
pub fn meet(guard: defense::Guard, now: i64, facing: [f64; 2], to_shot: [f64; 2]) -> Met {
    match defense::decide(guard, now, facing, to_shot, false, false, true) {
        Defense::Parry => Met::Parried,
        Defense::Block { shield: true, .. } => Met::Stopped,
        _ => Met::Through,
    }
}

enum Write {
    Hold(EntityRef, V3),
    Fly(EntityRef, V3),
    Deflect(EntityRef, V3, EntityRef),
    Gone(EntityRef),
}

pub(super) fn run(host: &mut dyn ServerHost, snaps: &[PlayerSnap], now: i64) {
    let fresh = std::mem::take(&mut combat().shots_new);
    // New shots: a shooter's is held; any other mob's is watched in flight.
    let mut added: Vec<(u32, Shot)> = Vec::new();
    for id in fresh {
        let Some(e) = host.entity(id) else { continue };
        let Some(pos) = e.position(&*host) else { continue };
        let owner = host.projectile(e).and_then(|p| p.owner(&*host));
        let Some(owner) = owner else { continue };
        let shooter_kind = owner.kind(&*host).map(|k| k.id(&*host)).unwrap_or_default();
        // A player's own shots are theirs to aim.
        if shooter_kind == "minecraft:player" {
            continue;
        }
        let vel = e.velocity(&*host).unwrap_or([0.0; 3]);
        let speed = len(vel).max(0.3);
        let dir = if len(vel) > 1e-6 { norm(vel) } else { [0.0, 0.0, 1.0] };
        let hold = hold_for(&shooter_kind);
        let homing = host.entity(id).and_then(|e| e.kind(&*host)).map(|k| k.id(&*host)).as_deref() == Some("minecraft:shulker_bullet");
        added.push((
            id,
            Shot { shooter: Some(owner.id()), release: now + hold.unwrap_or(0), joined: now, muzzle: pos, speed, dir, released: hold.is_none(), shooter_kind, homing },
        ));
    }
    let mut writes: Vec<Write> = Vec::new();
    {
        let mut guard = combat();
        let s = &mut *guard;
        for (id, shot) in added {
            if !shot.released {
                s.flashes.push(Flash { kind: net::FLASH_CHARGE, x: shot.muzzle[0], y: shot.muzzle[1], z: shot.muzzle[2] });
                let (sound, pitch) = charge_sound(&shot.shooter_kind);
                s.sounds.push(Sound::At { pos: shot.muzzle, sound, volume: 1.0, pitch });
            }
            s.shots.insert(id, shot);
        }
        let ids: Vec<u32> = s.shots.keys().copied().collect();
        for id in ids {
            let Some(e) = host.entity(id) else {
                s.shots.remove(&id);
                continue;
            };
            let Some(shot) = s.shots.get_mut(&id) else { continue };
            if now - shot.joined > WATCH {
                s.shots.remove(&id);
                continue;
            }
            if !shot.released {
                if now < shot.release {
                    writes.push(Write::Hold(e, shot.muzzle));
                    continue;
                }
                // Released at where its shooter's target is now (its chest), at its own speed.
                shot.released = true;
                let aim = shot.shooter.and_then(|o| host.entity(o)).and_then(|o| host.mob(o)).and_then(|m| m.target(&*host)).and_then(|t| {
                    let te = t.entity();
                    let p = te.position(&*host)?;
                    let h = te.bounding_box(&*host).map_or(1.8, |b| b[1][1] - b[0][1]);
                    Some(add(p, [0.0, h * 0.55, 0.0]))
                });
                if let Some(at) = aim {
                    let d = sub(at, shot.muzzle);
                    if len(d) > 0.5 {
                        shot.dir = norm(d);
                    }
                }
                writes.push(Write::Fly(e, scale(shot.dir, shot.speed)));
                continue;
            }
            // In flight: a player's guard may meet it.
            let Some(pos) = e.position(&*host) else { continue };
            let vel = e.velocity(&*host).unwrap_or(scale(shot.dir, shot.speed));
            for sn in snaps.iter().filter(|sn| sn.alive && !sn.creative) {
                let chest = add(sn.pos, [0.0, 1.2, 0.0]);
                let to_player = sub(chest, pos);
                // Along where it goes next tick too: an arrow covers three blocks a tick.
                if closest(pos, vel, chest) > MEET || dot(vel, to_player) <= 0.0 {
                    continue;
                }
                let Some(p) = s.players.get_mut(&sn.uuid) else { continue };
                let to_shot = horizontal(sub(pos, sn.pos));
                match meet(p.guard, now, p.facing, to_shot) {
                    Met::Parried if shot.homing => {
                        writes.push(Write::Gone(e));
                        s.flashes.push(Flash { kind: net::FLASH_PARRY, x: pos[0], y: pos[1], z: pos[2] });
                        s.sounds.push(Sound::At { pos, sound: "minecraft:item.shield.block", volume: 1.0, pitch: 1.5 });
                        s.shots.remove(&id);
                    }
                    Met::Parried => {
                        // Back at whoever shot it, now the player's.
                        let back = shot
                            .shooter
                            .and_then(|o| host.entity(o))
                            .and_then(|o| o.position(&*host).map(|op| add(op, [0.0, 1.0, 0.0])))
                            .map_or(scale(norm(vel), -1.0), |op| norm(sub(op, pos)));
                        let speed = len(vel).max(shot.speed) * DEFLECT_SPEED;
                        writes.push(Write::Deflect(e, scale(back, speed), sn.entity));
                        s.flashes.push(Flash { kind: net::FLASH_PARRY, x: pos[0], y: pos[1], z: pos[2] });
                        s.sounds.push(Sound::At { pos, sound: "minecraft:item.shield.block", volume: 1.0, pitch: 1.5 });
                        s.sounds.push(Sound::At { pos, sound: "minecraft:block.anvil.place", volume: 0.5, pitch: 1.9 });
                        s.shots.remove(&id);
                    }
                    Met::Stopped => {
                        let cost = stamina::block_cost(SHOT_FORCE, true);
                        if p.stamina.take_block(cost) > 0.0 {
                            // Out of stamina: the guard breaks, the shot goes on through.
                            p.guard.since = None;
                            s.flashes.push(Flash { kind: net::FLASH_GUARD_BREAK, x: pos[0], y: pos[1], z: pos[2] });
                        } else {
                            writes.push(Write::Gone(e));
                            s.flashes.push(Flash { kind: net::FLASH_BLOCK, x: pos[0], y: pos[1], z: pos[2] });
                            s.sounds.push(Sound::At { pos, sound: "minecraft:item.shield.block", volume: 1.0, pitch: 1.1 });
                            s.shots.remove(&id);
                        }
                    }
                    Met::Through => {}
                }
                break;
            }
        }
    }
    for w in writes {
        match w {
            Write::Hold(e, at) => {
                let _ = e.teleport_to(host, at, None);
                let _ = e.set_velocity(host, [0.0; 3]);
            }
            Write::Fly(e, v) => {
                let _ = e.set_velocity(host, v);
            }
            Write::Deflect(e, v, by) => {
                if let Some(p) = host.projectile(e) {
                    let _ = p.set_owner(host, Some(by));
                }
                let _ = e.set_velocity(host, v);
            }
            Write::Gone(e) => {
                let _ = e.discard(host);
            }
        }
    }
}

/// How near `point` a shot at `pos` moving `vel` a tick comes over the next tick.
pub fn closest(pos: V3, vel: V3, point: V3) -> f64 {
    let v2 = dot(vel, vel);
    let t = if v2 < 1e-9 { 0.0 } else { (dot(sub(point, pos), vel) / v2).clamp(0.0, 1.0) };
    len(sub(point, add(pos, scale(vel, t))))
}

/// How hard a shot hits a shield, for its stamina cost (a hit of this damage).
const SHOT_FORCE: f32 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_arrow_is_met_along_its_path() {
        // Three blocks short of the chest, three a tick: it passes through next tick.
        assert!(closest([0.0, 1.2, -3.0], [0.0, 0.0, 3.0], [0.0, 1.2, 0.0]) < 1e-9);
        assert!(closest([2.0, 1.2, -3.0], [0.0, 0.0, 3.0], [0.0, 1.2, 0.0]) > MEET);
    }

    #[test]
    fn only_shooters_hold_their_shots() {
        assert_eq!(hold_for("minecraft:ghast"), Some(14));
        assert_eq!(hold_for("minecraft:skeleton"), None);
    }

    #[test]
    fn a_fresh_guard_parries_a_shot_and_a_shield_stops_it_later() {
        let now = 1000;
        let fresh = defense::Guard { since: Some(now - 1), shield: true };
        let old = defense::Guard { since: Some(now - 40), shield: true };
        let ahead = [0.0, 1.0];
        assert_eq!(meet(fresh, now, ahead, ahead), Met::Parried);
        assert_eq!(meet(old, now, ahead, ahead), Met::Stopped);
        assert_eq!(meet(old, now, ahead, [0.0, -1.0]), Met::Through);
        assert_eq!(meet(defense::Guard { since: None, shield: true }, now, ahead, ahead), Met::Through);
    }
}
