//! The world spawn is never in the sea.
//!
//! The game's own spawn search reads the noise settings' `spawn_target`, which asks
//! for dry land through the density function `goudatry:wild_land` (`density::land`).
//! This is the backup for when that search gives up (it looks within a few thousand
//! blocks) or a spawn ends up wet some other way. When the server has started, before
//! any player joins, this checks the
//! spawn column against the terrain model (`World::sample`). If the column has water
//! over it (sea, river or lake), it moves the world spawn to the nearest dry, fairly
//! level land, as `/setworldspawn` would.
//!
//! The search reads only the terrain model, so it loads and generates no chunks, and
//! it can't disagree with the world: the generator reads the same model.
//!
//! It only acts in a world whose Overworld uses our biome source (`#goudatry:wild`),
//! and only when the spawn is wet, so a spawn already on land, or one moved by hand
//! onto land, stays where it is.

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{BiomeSearch, LevelRef, ServerHost};

use super::density::floor_top;
use super::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use super::horizon::world;
use super::World;

/// Rings of the search, in blocks apart.
const STEP: i32 = 32;
/// The furthest the search looks, in blocks. Land is almost always within a few
/// hundred; this is a bound on the work, not an expectation.
const REACH: i32 = 8192;
/// Points around a candidate that must be dry too, so the spawn isn't a sandbar.
const AROUND: i32 = 12;
/// Most height difference to those points: no cliff edges or spires.
const STEEP: i32 = 12;

/// Set while the spawn still needs checking this server run.
static PENDING: AtomicBool = AtomicBool::new(false);

/// Called once the server has started (`server_started`).
pub fn on_server_started(host: &mut dyn ServerHost) {
    PENDING.store(true, Ordering::Relaxed);
    check(host);
}

/// Called every server tick: finishes the check if the spawn wasn't chosen yet
/// when the server started. Nothing to do once it's done.
pub fn on_server_tick(host: &mut dyn ServerHost) {
    if PENDING.load(Ordering::Relaxed) {
        check(host);
    }
}

fn check(host: &mut dyn ServerHost) {
    let Some(level) = host.level("minecraft:overworld") else { return };
    let Some(spawn) = level.respawn_data(&*host) else { return }; // not chosen yet: next tick
    PENDING.store(false, Ordering::Relaxed);
    let Some(seed) = level.seed(&*host) else { return };
    if !is_wild(host, level) {
        return;
    }
    let [x, _, z] = spawn.pos;
    let w = world(seed);
    if wet(&w, x, z) {
        if let Some(pos) = find_land(&w, x, z) {
            level.set_respawn_data(host, pos, spawn.yaw, spawn.pitch);
        }
    }
}

/// Whether the level is a Wild Overworld: its tall dimension type, or our biomes
/// at its spawn (asked of the level's generator, without loading chunks).
pub fn is_wild(host: &mut dyn ServerHost, level: LevelRef) -> bool {
    if let Some(shape) = level.dimension_shape(&*host) {
        if shape.min_y == MIN_Y && shape.height == MAX_Y - MIN_Y {
            return true;
        }
    }
    let pos = level.respawn_data(&*host).map_or([0, 0, 0], |s| s.pos);
    let probe = BiomeSearch::new(pos, 0, 1, 64);
    level.find_closest_biome(&*host, "#goudatry:wild", probe).is_some()
}

/// Whether the column at (x, z) has water over it.
fn wet(w: &World, x: i32, z: i32) -> bool {
    let s = w.sample(x as f64, z as f64);
    s.ocean() || s.water_depth() > 0.0
}

/// The ground height at (x, z) if it's a good place to spawn.
fn spawnable(w: &World, x: i32, z: i32) -> Option<i32> {
    let s = w.sample(x as f64, z as f64);
    if s.ocean() || s.water_depth() > 0.0 || w.geography.volcanoes.at(x as f64, z as f64).is_some() {
        return None;
    }
    let top = floor_top(&s);
    if top < SEA_LEVEL + 2 {
        return None;
    }
    for (dx, dz) in [(AROUND, 0), (-AROUND, 0), (0, AROUND), (0, -AROUND)] {
        let n = w.sample((x + dx) as f64, (z + dz) as f64);
        if n.ocean() || n.water_depth() > 0.0 || (floor_top(&n) - top).abs() > STEEP {
            return None;
        }
    }
    Some(top)
}

/// The nearest good land to (x0, z0), ring by ring, as a spawn block position.
fn find_land(w: &World, x0: i32, z0: i32) -> Option<[i32; 3]> {
    for r in (STEP..=REACH).step_by(STEP as usize) {
        let mut best: Option<(i64, [i32; 3])> = None;
        let mut consider = |x: i32, z: i32| {
            if let Some(top) = spawnable(w, x, z) {
                let d = ((x - x0) as i64).pow(2) + ((z - z0) as i64).pow(2);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, [x, top, z]));
                }
            }
        };
        // The square ring at distance r, every STEP blocks.
        for i in (-r..r).step_by(STEP as usize) {
            consider(x0 + i, z0 - r);
            consider(x0 + r, z0 + i);
            consider(x0 - i, z0 + r);
            consider(x0 - r, z0 - i);
        }
        if let Some((_, pos)) = best {
            return Some(pos);
        }
    }
    None
}
