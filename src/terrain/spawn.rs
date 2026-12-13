//! The world spawn is never in the sea.
//!
//! The game picks the Overworld spawn near (0, 0) when it creates the world. About
//! 60% of the Wild Overworld is ocean, so that is often open water, or even the deep
//! sea floor. When the server has started, before any player joins, this checks the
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

use mod_api::{BiomeSearch, ServerHost};

use super::density::floor_top;
use super::geography::SEA_LEVEL;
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

/// Called once the server has started (`server_started`).
pub fn on_server_started(host: &mut dyn ServerHost) {
    let Some(level) = host.level("minecraft:overworld") else { return };
    let Some(seed) = level.seed(&*host) else { return };
    let Some(spawn) = level.respawn_data(&*host) else { return };
    let [x, _, z] = spawn.pos;
    // Ours? Asks the level's own generator, without loading chunks.
    let probe = BiomeSearch::new(spawn.pos, 0, 1, 64);
    if level.find_closest_biome(&*host, "#goudatry:wild", probe).is_none() {
        return;
    }
    let w = world(seed);
    if wet(&w, x, z) {
        if let Some(pos) = find_land(&w, x, z) {
            level.set_respawn_data(host, pos, spawn.yaw, spawn.pitch);
        }
    }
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
