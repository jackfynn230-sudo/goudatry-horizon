//! GoudaTry's metropolises, rebuilt for Horizon (design: the city spec, v3
//! "wider" layout only, every feature on).
//!
//! Layers (spec §8.1):
//! - [`Cities`], one per world (inside `terrain::World`), finds the city for a
//!   position and caches each [`CityPlan`];
//! - a `CityPlan` is immutable, built once per city from the seed: survey, roads,
//!   grades, zones, lot uses, reservations and sites; lot internals are built
//!   lazily (`CityPlan::lot_plan`);
//! - the land is reshaped at density level: `terrain::World::sample` asks
//!   [`grade`] for a [`CityFloor`], so chunk fill, far terrain, structures,
//!   aquifers and spawn all see the city's ground;
//! - the structure `goudatry:metropolis` ([`chunk`]) writes the blocks: transit,
//!   the owner chain and the overlays listed in [`registry`].
//!
//! **Natural ground.** `terrain::World::natural` is the un-hooked terrain sample.
//! Everything the city computes from the land (survey, smoothing lattice, coast
//! detection, [`types::Natural`]) must read that one, never `World::sample`,
//! which includes the city and would recurse.
//!
//! Pure in seed and position: no thread-locals, no global mutable state; caches
//! never change answers.

pub mod blocks;
pub mod chunk;
pub mod hash;
pub mod landmarks;
pub mod locate;
pub mod plan;
pub mod registry;
pub mod sites;
pub mod types;
pub mod write;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use mod_api::Registrar;

use crate::terrain::geography::SEA_LEVEL;
use crate::terrain::{Sample, World};
use hash::smoothstep;
use types::{CityFloor, CityId, CityPlan, REGION};

/// Registers the city's block entities (furniture storage, fixture animation, the
/// depot terminal) and its structure type. Call once at startup.
pub fn register(r: &mut dyn Registrar) {
    crate::terrain::blocks::city::register(r);
    let keys = blocks::CityBlocks::request(r);
    r.register_structure_type(chunk::METROPOLIS, chunk::Metropolis { keys });
}

/// One candidate's plan, built once by whichever worker asks first (the others
/// wait on it rather than build it again); `None` when the candidate fails.
type Slot = Arc<OnceLock<Option<Arc<CityPlan>>>>;

/// The cities of one world seed. `Send + Sync`; shared by every worker through
/// `terrain::World::cities`.
pub struct Cities {
    /// The terrain seed (`World::seed`).
    pub seed: u64,
    /// The game's world seed (`World::new`'s argument), for `terrain::horizon::world`.
    pub world_seed: i64,
    /// Every candidate visited so far (cities are rare: a handful per session).
    plans: RwLock<HashMap<CityId, Slot>>,
}

impl Cities {
    pub fn new(seed: u64, world_seed: i64) -> Self {
        Self { seed, world_seed, plans: RwLock::new(HashMap::new()) }
    }

    /// The city whose reach (Chebyshev 5,908) covers column (x, z), if any.
    ///
    /// `World::sample` calls it for every column: the candidate test is integer
    /// arithmetic and a few hashes (`plan::placement::candidate_near`), and only
    /// columns within reach of a candidate touch the plan table.
    pub fn city_at(&self, world: &World, x: i32, z: i32) -> Option<Arc<CityPlan>> {
        let (id, _) = plan::placement::candidate_near(self.seed, x, z)?;
        self.plan(world, id)
    }

    /// The plan of candidate `id`, built once (`None` when the candidate fails).
    pub fn plan(&self, world: &World, id: CityId) -> Option<Arc<CityPlan>> {
        let slot = {
            let read = self.plans.read().unwrap_or_else(|e| e.into_inner());
            read.get(&id).cloned()
        };
        let slot = match slot {
            Some(s) => s,
            None => {
                let mut write = self.plans.write().unwrap_or_else(|e| e.into_inner());
                write.entry(id).or_default().clone()
            }
        };
        slot.get_or_init(|| build_plan(world, id).map(Arc::new)).clone()
    }

    /// The city that writes anything in chunk (chunk_x, chunk_z), if any: the city
    /// whose reach covers it, else the city whose regional hospital lot touches it
    /// (the hospital stands beyond every reach, spec §4.16).
    pub fn city_for_chunk(&self, world: &World, chunk_x: i32, chunk_z: i32) -> Option<Arc<CityPlan>> {
        if let Some(plan) = self.city_at(world, chunk_x * 16 + 8, chunk_z * 16 + 8) {
            if plan.touches_chunk(chunk_x, chunk_z) {
                return Some(plan);
            }
        }
        sites::hospital::chunk_city(world, chunk_x, chunk_z)
    }

    /// The nearest city centre to (x, z) within `max` blocks (Chebyshev), building
    /// plans as needed (spec §7 `nearest_city`, default 50,000).
    #[allow(dead_code)] // Gameplay passes (spec §7) call it.
    pub fn nearest_city(&self, world: &World, x: i32, z: i32, max: i32) -> Option<Arc<CityPlan>> {
        let home = CityId::of(x, z);
        let r = max / REGION + 1;
        let mut found: Vec<(i32, CityId)> = Vec::new();
        for oz in -r..=r {
            for ox in -r..=r {
                let id = CityId { cell_x: home.cell_x + ox, cell_z: home.cell_z + oz };
                if let Some(s) = plan::placement::site(self.seed, id) {
                    let d = types::cheb(s.centre_x - x, s.centre_z - z);
                    if d <= max {
                        found.push((d, id));
                    }
                }
            }
        }
        found.sort_unstable();
        found.into_iter().find_map(|(_, id)| self.plan(world, id))
    }
}

/// Candidate test, survey, suitability, then the full plan (spec §1-3, §4.1-4.2).
/// Reads natural ground through `World::natural` only.
fn build_plan(world: &World, id: CityId) -> Option<CityPlan> {
    plan::build(world, id)
}

/// The terrain hook (spec §8.2): the city's floor at (x, z), or `None` to keep
/// the land. `World::sample` applies it with [`reshape`].
///
/// Every terrain column asks, so both lookups reject in integer arithmetic: no
/// candidate within reach, then no hospital search point near (x, z)
/// (`sites::hospital::owner_city`); only the few columns near one touch a plan.
pub fn grade(world: &World, x: f64, z: f64) -> Option<CityFloor> {
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    match world.cities.city_at(world, x, z) {
        Some(plan) => plan.floor(world, x, z),
        // The regional hospital lot lies outside every city's reach.
        None => sites::hospital::floor(world, x, z),
    }
}

/// Applies a city floor to a natural sample: the floor lerps to the city's by
/// `weight` (shaped by `tolerance` and `fade`, which compare it with the land
/// here); unless `keep_water`, the natural water goes (so `water.rs` fills none);
/// `flood` fills the sea back over a floor below it.
pub fn reshape(mut s: Sample, f: CityFloor) -> Sample {
    let wet = s.water_y.is_some_and(|w| w > s.floor_y);
    if f.dry_only && wet {
        return s;
    }
    let gap = (f.y - s.floor_y).abs();
    // Outside the city's ground: blend back over a run that grows with the height
    // difference (about 1.25 blocks per block of it, 3 to 96 long).
    let fade = f.fade.map(|d| 1.0 - smoothstep(d / (gap * 1.25).clamp(3.0, 96.0)));
    let shape = match (f.tolerance, fade) {
        (Some(t), fw) => (1.0 - smoothstep((gap - t) / 4.0)).max(fw.unwrap_or(0.0)),
        (None, Some(fw)) => fw,
        (None, None) => 1.0,
    };
    let w = shape * f.weight.clamp(0.0, 1.0);
    if w <= 0.0 {
        return s;
    }
    s.floor_y += (f.y - s.floor_y) * w;
    if !f.keep_water && w > 0.5 {
        s.water_y = None;
        s.falling_from = None;
        // Made ground over the sea is land to everyone reading the column.
        if s.floor_y > SEA_LEVEL as f64 {
            s.base.ocean = false;
        }
    }
    if f.flood && s.floor_y < SEA_LEVEL as f64 {
        let sea = SEA_LEVEL as f64;
        s.water_y = Some(s.water_y.map_or(sea, |v| v.max(sea)));
    }
    s
}

/// The decor hook: whether `goudatry:wild_decor` must leave column (x, z) to the
/// city. Ask [`decor_city`] once per chunk, then this per column.
pub fn suppresses_decor(city: Option<&CityPlan>, x: i32, z: i32) -> bool {
    city.is_some_and(|c| c.suppresses_decor(x, z))
}

/// The city, if any, that may take columns of chunk (chunk_x, chunk_z) from wild decor.
pub fn decor_city(world: &World, chunk_x: i32, chunk_z: i32) -> Option<Arc<CityPlan>> {
    world.cities.city_for_chunk(world, chunk_x, chunk_z)
}

#[allow(dead_code)]
fn _assert_shareable() {
    fn shareable<T: Send + Sync + 'static>() {}
    shareable::<Cities>();
    shareable::<CityPlan>();
}
