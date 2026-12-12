//! 3D blood (`InjuryBloodFx`): small opaque cubes thrown from a fresh cut, pulsing from an
//! undressed stump, and dripping from a limb in flight. They fall, hit blocks, and flatten into
//! splats that fade. Drawn as instances of one standalone model through our own world pass, so
//! shader packs shade them like block entities; never vanilla particles or flat sprites.

use super::body::{Region, bit};
use super::client::client;
use super::net::Appearance;
use crate::math::*;
use mod_api::{
    ClientHost, Identifier, LightCoords, LightLayer, ModelInstance, ModelRef, Overlay, SubmitCustomGeometryEvent,
};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const DROP_MODEL: &str = "goudatry:block/blood_drop";
const MAX_DROPS: usize = 900;
const LIMB_REGIONS: [Region; 8] = [
    Region::LeftUpperArm,
    Region::LeftForearm,
    Region::RightUpperArm,
    Region::RightForearm,
    Region::LeftThigh,
    Region::LeftShin,
    Region::RightThigh,
    Region::RightShin,
];

struct Drop {
    pos: V3,
    prev: V3,
    vel: V3,
    size: f32,
    age: u32,
    life: u32,
    /// Landed: a flat splat that stays put and fades out.
    splat: bool,
    tint: u32,
    light: (u8, u8),
}

#[derive(Default)]
struct Blood {
    drops: Vec<Drop>,
    /// New cuts seen in appearance packets: (entity, region).
    bursts: Vec<(u32, Region)>,
    model: Option<ModelRef>,
    model_failed: bool,
    rng: Option<Rng>,
    tick: u64,
}

fn blood() -> MutexGuard<'static, Blood> {
    static B: OnceLock<Mutex<Blood>> = OnceLock::new();
    B.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// A player's appearance changed: each newly missing limb root sprays.
pub fn appearance_changed(entity: u32, old: &Appearance, new: &Appearance) {
    let fresh = new.missing & !old.missing;
    if fresh == 0 {
        return;
    }
    let mut b = blood();
    for r in LIMB_REGIONS {
        let upstream_also_new = r.upstream().is_some_and(|u| fresh & bit(u) != 0);
        if fresh & bit(r) != 0 && !upstream_also_new {
            b.bursts.push((entity, r));
        }
    }
}

/// After a resource reload the model handle must be resolved again.
pub fn resources_reloaded() {
    let mut b = blood();
    b.model = None;
    b.model_failed = false;
}

/// Where a limb root meets the body, in the world, and which way is outwards.
fn joint(host: &dyn ClientHost, entity: u32, r: Region, drop: f64) -> Option<(V3, V3)> {
    let e = host.entity(entity)?;
    let feet = e.position(host)?;
    let yaw = f64::from(e.body_yaw(host).or_else(|| e.rotation(host).map(|r| r[0]))?).to_radians();
    let right = [-yaw.cos(), 0.0, -yaw.sin()];
    let fwd = [-yaw.sin(), 0.0, yaw.cos()];
    let side = if r.is_left() { -1.0 } else { 1.0 };
    // Cut heights in blocks above the feet when standing: the stump's open end.
    let (out, h, down) = match r {
        Region::LeftUpperArm | Region::RightUpperArm => (0.38, 1.38, false),
        Region::LeftForearm | Region::RightForearm => (0.36, 1.02, true),
        Region::LeftThigh | Region::RightThigh => (0.12, 0.72, true),
        Region::LeftShin | Region::RightShin => (0.12, 0.38, true),
        _ => (0.0, 1.5, false),
    };
    let at = add(add(feet, scale(right, side * out)), [0.0, (h - drop).max(0.05), 0.0]);
    let dir = if down { add(scale(right, side * 0.3), [0.0, -1.0, 0.0]) } else { right_side(right, side) };
    Some((add(at, scale(fwd, 0.0)), norm(dir)))
}

fn right_side(right: V3, side: f64) -> V3 {
    add(scale(right, side), [0.0, -0.2, 0.0])
}

fn spawn(b: &mut Blood, at: V3, dir: V3, speed: (f64, f64), count: usize, spread: f64) {
    let tick = b.tick;
    let mut rng = b.rng.take().unwrap_or_else(|| Rng::new(0xB100D ^ tick.wrapping_mul(0x9E37)));
    for _ in 0..count {
        if b.drops.len() >= MAX_DROPS {
            b.drops.remove(0);
        }
        let jitter = [rng.range(-spread, spread), rng.range(-spread, spread), rng.range(-spread, spread)];
        let v = scale(norm(add(dir, jitter)), rng.range(speed.0, speed.1));
        let shade = rng.range(0.0, 1.0);
        let r = (0x68 as f64 + 0x30 as f64 * shade) as u32;
        b.drops.push(Drop {
            pos: at,
            prev: at,
            vel: v,
            size: rng.range(0.035, 0.075) as f32,
            age: 0,
            life: 200 + (rng.f() * 80.0) as u32,
            splat: false,
            tint: 0xFF00_0000 | (r << 16) | (0x06 << 8) | 0x0A,
            light: (0, 15),
        });
    }
    b.rng = Some(rng);
}

/// Once a client tick: new bursts, stump pulses, limb trails, then move every drop.
pub fn tick(host: &dyn ClientHost) {
    let Some(me) = host.local_player() else {
        let mut b = blood();
        b.drops.clear();
        b.bursts.clear();
        return;
    };
    let Some(level) = me.entity().level(host) else { return };
    let (appearances, carriers, game_time) = {
        let c = client();
        let looks: Vec<Appearance> = c.appearances.values().cloned().collect();
        (looks, c.carriers.clone(), level.game_time(host).unwrap_or(0))
    };
    let bursts = std::mem::take(&mut blood().bursts);
    let mut emits: Vec<(V3, V3, (f64, f64), usize, f64)> = Vec::new();
    for (entity, r) in bursts {
        let drop = appearances.iter().find(|a| a.entity as u32 == entity).map_or(0.0, |a| f64::from(a.drop_milli) / 1000.0);
        if let Some((at, dir)) = joint(host, entity, r, drop) {
            // The impact splash, then the arterial jet.
            emits.push((at, add(dir, [0.0, 0.4, 0.0]), (0.10, 0.22), 12, 0.9));
            emits.push((at, dir, (0.18, 0.34), 24, 0.25));
        }
    }
    let tick = {
        let mut b = blood();
        b.tick += 1;
        b.tick
    };
    for a in &appearances {
        if a.open == 0 {
            continue;
        }
        let entity = a.entity as u32;
        // Offset pulses per player so a crowd doesn't beat in step.
        if (tick + u64::from(entity) * 7) % 12 != 0 {
            continue;
        }
        let drop = f64::from(a.drop_milli) / 1000.0;
        for r in LIMB_REGIONS {
            if a.open & bit(r) != 0 && r.upstream().is_none_or(|u| a.missing & bit(u) == 0) {
                if let Some((at, dir)) = joint(host, entity, r, drop) {
                    emits.push((at, dir, (0.05, 0.12), 3, 0.35));
                }
            }
        }
    }
    for c in carriers {
        if game_time - c.thrown > 120 || tick % 3 != 0 {
            continue;
        }
        if let Some(at) = host.entity(c.entity as u32).and_then(|e| e.position(host)) {
            emits.push((add(at, [0.0, 0.12, 0.0]), [0.0, -1.0, 0.0], (0.0, 0.03), 1, 1.0));
        }
    }

    let mut b = blood();
    for (at, dir, speed, count, spread) in emits {
        spawn(&mut b, at, dir, speed, count, spread);
    }
    let mut drops = std::mem::take(&mut b.drops);
    drop(b);
    for d in &mut drops {
        d.age += 1;
        d.prev = d.pos;
        if d.splat {
            continue;
        }
        d.vel[1] -= 0.04;
        d.vel = scale(d.vel, 0.98);
        let next = add(d.pos, d.vel);
        let s = f64::from(d.size) * 0.5;
        let hit = level
            .has_collisions(host, [next[0] - s, next[1] - s, next[2] - s, next[0] + s, next[1] + s, next[2] + s])
            .unwrap_or(false);
        if hit {
            // Find the floor under the old spot and lie on it.
            let below = level
                .has_collisions(host, [d.pos[0] - s, next[1] - s, d.pos[2] - s, d.pos[0] + s, next[1] + s, d.pos[2] + s])
                .unwrap_or(false);
            if below && d.vel[1] < 0.0 {
                d.pos[1] = (next[1] - s).floor() + 1.0 + 0.002;
                d.prev = d.pos;
                d.splat = true;
                d.size *= 2.2;
                d.age = d.life.saturating_sub(160).max(d.age);
            } else {
                d.vel = [0.0, d.vel[1].min(0.0), 0.0];
            }
        } else {
            d.pos = next;
        }
        if d.age % 10 == 1 {
            let p = [d.pos[0].floor() as i32, (d.pos[1] + 0.1).floor() as i32, d.pos[2].floor() as i32];
            let block = level.brightness(host, LightLayer::Block, p).unwrap_or(0).clamp(0, 15) as u8;
            let sky = level.brightness(host, LightLayer::Sky, p).unwrap_or(15).clamp(0, 15) as u8;
            d.light = (block, sky);
        }
    }
    drops.retain(|d| d.age < d.life && d.pos[1] > -128.0);
    blood().drops = drops;
}

/// Draw every drop as a model instance.
pub fn submit(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let mut b = blood();
    if b.drops.is_empty() {
        return;
    }
    if b.model.is_none() && !b.model_failed {
        match Identifier::parse(DROP_MODEL).ok().map(|id| host.render_assets().model(&id)) {
            Some(Ok(m)) => b.model = Some(m),
            _ => b.model_failed = true,
        }
    }
    let Some(model) = b.model else { return };
    let pt = f64::from(event.view.partial_tick);
    let cam = event.view.camera;
    let instances: Vec<ModelInstance> = b
        .drops
        .iter()
        .filter_map(|d| {
            let p = add(d.prev, scale(sub(d.pos, d.prev), pt));
            // Never fill the first-person view with our own drops.
            if len(sub(p, cam)) < 0.35 {
                return None;
            }
            let fade = if d.splat { ((d.life - d.age) as f32 / 160.0).clamp(0.0, 1.0) } else { 1.0 };
            let (sx, sy) = if d.splat { (d.size * fade.max(0.2), 0.004) } else { (d.size, d.size) };
            let transform = [sx, 0.0, 0.0, -sx * 0.5, 0.0, sy, 0.0, -sy * 0.5, 0.0, 0.0, sx, -sx * 0.5];
            let light = LightCoords::new(d.light.0, d.light.1).unwrap_or(LightCoords::FULL_BRIGHT);
            Some(ModelInstance::new(p, transform, d.tint, light, Overlay::NONE))
        })
        .collect();
    if instances.is_empty() {
        return;
    }
    if event.draw.draw_model_instances(model, &instances).is_err() {
        b.model_failed = true;
        b.model = None;
    }
}
