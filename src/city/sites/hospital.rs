//! The regional hospital (spec §4.16): one per city, out of town, 5,000-21,000 blocks
//! from the depot pickup. Java `MetropolitanRegionalHospital` plus the generation
//! service's search.
//!
//! The site lies outside every city's reach, so the chunk pipeline and the terrain
//! hook can't find it through `Cities::city_at`. The search grid is reversible: a
//! column finds the only city whose search could have put a hospital there
//! ([`owner_city`]), builds that city's plan and asks it ([`site`], memoised per city).
//! The plan core must call [`chunk_city`] where `city_for_chunk` finds no city, and
//! [`floor`] where `city::grade` finds none (see the module's integrator notes in the
//! agent report); this writer then runs for the hospital's chunks through `RURAL`.
//!
//! The building is the buildings agent's civic hospital (PODIUM_TOWER, 25x25, three
//! 5-block storeys) drawn by `write::building::column`, so its wards, exam rooms and
//! reception match the city's hospitals. Around it: the graded 33x33 lot (grass with a
//! smooth-stone forecourt ring), the two-lane approach on stone-brick fill, and the
//! `goudatry:hospital_receiver` three blocks inside the door, two across.
//!
//! Simplified: Java also refused sites within 160 blocks of a village, ruined portal,
//! outpost or mansion start; Horizon has no structure-start query here, so the 32-block
//! city guard and the dry, flat (±6) test stand alone.

use std::sync::{Arc, OnceLock};

use crate::city::hash::mix64;
use crate::city::types::{
    cheb, BlockSink, BuildingSpec, CityFloor, CityId, CityPlan, Civic, ColumnCtx, ColumnWriter, Dir, District, GroundUse,
    LotKey, Massing, Natural, Plot, MAX_REACH, REGION,
};
use crate::city::write::building::{column as building_column, palette};
use crate::terrain::geography::{MAX_Y, MIN_Y};
use crate::terrain::memo::Memo;
use crate::terrain::World;

const HALF_BUILDING: i32 = 12;
const APPROACH: i32 = 4;
const SITE_RADIUS: i32 = HALF_BUILDING + APPROACH;
const MIN_DISTANCE: i64 = 5000;
const MAX_DISTANCE: i32 = 21000;
const PREFERRED_MAX: i32 = 10000;
const LOCAL_OFFSETS: [i32; 5] = [0, -64, 64, -128, 128];
const MAX_GRADE: i32 = 6;
const HEIGHT: i32 = 15;
/// The city guard (Java: city reach + site radius + 8).
const GUARD: i32 = SITE_RADIUS + 8;

const NEAR: [(i32, i32); 16] = [
    (7168, 0), (-7168, 0), (0, 7168), (0, -7168),
    (5120, 5120), (5120, -5120), (-5120, 5120), (-5120, -5120),
    (6656, 3072), (6656, -3072), (-6656, 3072), (-6656, -3072),
    (3072, 6656), (3072, -6656), (-3072, 6656), (-3072, -6656),
];
const BACKUP: [(i32, i32); 8] = [
    (14336, 1536), (14336, -1536), (-14336, 1536), (-14336, -1536),
    (1536, 14336), (1536, -14336), (-1536, 14336), (-1536, -14336),
];

/// A planned regional hospital.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HospitalSite {
    pub centre: (i32, i32),
    /// The door facade's direction (toward the depot pickup).
    pub outward: Dir,
    /// Floor Y (the top block of the graded lot).
    pub base_y: i32,
    /// The graded 33x33 lot.
    pub lot: Plot,
    /// The 25x25 building.
    pub building: Plot,
    /// The door column on the building's edge.
    pub door: (i32, i32),
    /// The receiver block (`goudatry:hospital_receiver`), one above the floor.
    pub receiver: [i32; 3],
}

impl HospitalSite {
    fn across(&self) -> Dir {
        if matches!(self.outward, Dir::North | Dir::South) { Dir::East } else { Dir::South }
    }

    /// Depth inward from the door (negative outside the building).
    fn depth(&self, x: i32, z: i32) -> i32 {
        let (ox, oz) = self.outward.step();
        (self.door.0 - x) * ox + (self.door.1 - z) * oz
    }

    fn lane(&self, x: i32, z: i32) -> bool {
        let (ax, az) = self.across().step();
        let side = (x - self.door.0) * ax + (z - self.door.1) * az;
        side == 0 || side == 1
    }

    /// The two-lane approach outside the door.
    pub fn approach(&self, x: i32, z: i32) -> bool {
        (-APPROACH..0).contains(&self.depth(x, z)) && self.lane(x, z)
    }

    /// The walkway from the door to the receiver, kept clear.
    fn walkway(&self, x: i32, z: i32) -> bool {
        (0..=3).contains(&self.depth(x, z)) && self.lane(x, z)
    }

    fn spec(&self, plan: &CityPlan) -> BuildingSpec {
        let hash = mix64(plan.layout_seed ^ 0x484F_5350_4954_414C); // "HOSPITAL"
        BuildingSpec {
            lot: LotKey::of(self.centre.0 - plan.centre_x, self.centre.1 - plan.centre_z),
            plot: self.building,
            base_y: self.base_y,
            height: HEIGHT,
            district: District::Civic,
            civic: Some(Civic::Hospital),
            massing: Massing::PodiumTower,
            door: self.outward,
            palette: palette(District::Civic, Some(Civic::Hospital), hash),
            ground: GroundUse::Standard,
            entrance: None,
            hash,
        }
    }

    fn at(centre: (i32, i32), outward: Dir, base_y: i32) -> Self {
        let (x, z) = centre;
        let building = Plot::new(x - HALF_BUILDING, z - HALF_BUILDING, x + HALF_BUILDING, z + HALF_BUILDING);
        let door = match outward {
            Dir::South => (x, building.max_z),
            Dir::North => (x, building.min_z),
            Dir::East => (building.max_x, z),
            Dir::West => (building.min_x, z),
        };
        let mut s = HospitalSite {
            centre,
            outward,
            base_y,
            lot: Plot::new(x - SITE_RADIUS, z - SITE_RADIUS, x + SITE_RADIUS, z + SITE_RADIUS),
            building,
            door,
            receiver: [0; 3],
        };
        let (ox, oz) = outward.step();
        let (ax, az) = s.across().step();
        s.receiver = [door.0 - ox * 3 + ax * 2, base_y + 1, door.1 - oz * 3 + az * 2];
        s
    }
}

/// The depot pickup (the courier route's start), or the centre without a depot.
fn pickup(plan: &CityPlan) -> (i32, i32) {
    plan.depot().map_or((plan.centre_x, plan.centre_z), |d| d.at(super::depot::PICKUP.0, super::depot::PICKUP.1))
}

fn grid_centre(v: i32) -> i32 {
    v.div_euclid(REGION) * REGION + REGION / 2
}

fn in_range(pickup: (i32, i32), receiver: [i32; 3], max: i32) -> bool {
    let (dx, dz) = ((receiver[0] - pickup.0) as i64, (receiver[2] - pickup.1) as i64);
    if dx.abs() > max as i64 || dz.abs() > max as i64 {
        return false;
    }
    let d2 = dx * dx + dz * dz;
    d2 >= MIN_DISTANCE * MIN_DISTANCE && d2 <= (max as i64) * (max as i64)
}

/// No city reaches the lot (grown by the guard): every corner is out of every reach.
fn outside_cities(seed: u64, lot: &Plot) -> bool {
    let g = lot.expand(GUARD - SITE_RADIUS);
    [(g.min_x, g.min_z), (g.max_x, g.min_z), (g.min_x, g.max_z), (g.max_x, g.max_z), lot.centre()]
        .into_iter()
        .all(|(x, z)| crate::city::plan::placement::candidate_near(seed, x, z).is_none())
}

fn fits(world: &World, x: i32, z: i32, base: i32, max: i32) -> bool {
    let n = Natural::of(world, x, z);
    !n.wet() && (n.ground - base).abs() <= max
}

fn try_site(plan: &CityPlan, world: &World, pickup: (i32, i32), x: i32, z: i32, max: i32) -> Option<HospitalSite> {
    let (dx, dz) = (pickup.0 - x, pickup.1 - z);
    let outward = if dx.abs() > dz.abs() {
        if dx > 0 { Dir::East } else { Dir::West }
    } else if dz > 0 {
        Dir::South
    } else {
        Dir::North
    };
    let (ox, oz) = outward.step();
    let (ex, ez) = (x + ox * (SITE_RADIUS + 1), z + oz * (SITE_RADIUS + 1));
    let exit = Natural::of(world, ex, ez);
    let base = exit.ground;
    if exit.wet() || base - MAX_GRADE < MIN_Y || base + HEIGHT + 2 >= MAX_Y {
        return None;
    }
    let (lx, lz) = if oz != 0 { (1, 0) } else { (0, 1) };
    if !fits(world, ex + lx, ez + lz, base, 1) {
        return None;
    }
    let site = HospitalSite::at((x, z), outward, base);
    if !in_range(pickup, site.receiver, max) || !outside_cities(plan.seed, &site.lot) {
        return None;
    }
    let volcanoes = &world.geography.volcanoes;
    let lot = site.lot;
    // Cheap screen every 4, then every graded column of the building and approach.
    for sx in (lot.min_x..=lot.max_x).step_by(4) {
        for sz in (lot.min_z..=lot.max_z).step_by(4) {
            if crate::city::plan::placement::volcanic(volcanoes, sx, sz, 0.0) || !fits(world, sx, sz, base, MAX_GRADE) {
                return None;
            }
        }
    }
    for sx in lot.min_x..=lot.max_x {
        for sz in lot.min_z..=lot.max_z {
            if (site.building.contains(sx, sz) || site.approach(sx, sz)) && !fits(world, sx, sz, base, MAX_GRADE) {
                return None;
            }
        }
    }
    Some(site)
}

fn search(plan: &CityPlan, world: &World) -> Option<HospitalSite> {
    let p = pickup(plan);
    let (gx, gz) = (grid_centre(plan.centre_x), grid_centre(plan.centre_z));
    for (sectors, max) in [(&NEAR[..], PREFERRED_MAX), (&BACKUP[..], MAX_DISTANCE)] {
        let first = (plan.layout_seed as i64).rem_euclid(sectors.len() as i64) as usize;
        for i in 0..sectors.len() {
            let (sx, sz) = sectors[(first + i) % sectors.len()];
            for dx in LOCAL_OFFSETS {
                for dz in LOCAL_OFFSETS {
                    if let Some(s) = try_site(plan, world, p, gx + sx + dx, gz + sz + dz, max) {
                        return Some(s);
                    }
                }
            }
        }
    }
    None
}

/// The city's regional hospital, if a site passed (memoised per city).
pub fn site(plan: &CityPlan) -> Option<HospitalSite> {
    static SITES: OnceLock<Memo<(u64, CityId), Option<HospitalSite>>> = OnceLock::new();
    let memo = SITES.get_or_init(|| Memo::new(64));
    memo.get_or_compute((plan.seed, plan.id), || {
        let world = plan.world();
        search(plan, &world)
    })
}

/// The one city whose hospital search could cover column (x, z) (Java `ownerAt`): the
/// sectors sit at distinct offsets modulo the grid, so at most one matches.
pub fn owner_city(seed: u64, x: i32, z: i32) -> Option<CityId> {
    const REACH: i32 = 128 + SITE_RADIUS + 8;
    // Every search point lies on a 64 grid within 128 of a multiple of 512 (the grid
    // centres and the sector offsets are all multiples of 512), so a column far from
    // both rejects before the sector loop: `city::grade` asks this for every column
    // outside the cities.
    let on_grid = |v: i32| {
        let (r, q) = (v.rem_euclid(512), v.rem_euclid(64));
        r.min(512 - r) <= REACH && q.min(64 - q) <= SITE_RADIUS + 8
    };
    if !on_grid(x) || !on_grid(z) {
        return None;
    }
    for &(sx, sz) in NEAR.iter().chain(BACKUP.iter()) {
        let (cx, cz) = ((x - sx).div_euclid(REGION), (z - sz).div_euclid(REGION));
        let near = |d: i32| d.abs() <= REACH && {
            let r = d.rem_euclid(64);
            r.min(64 - r) <= SITE_RADIUS + 8
        };
        if near(x - (cx * REGION + REGION / 2) - sx) && near(z - (cz * REGION + REGION / 2) - sz) {
            let id = CityId { cell_x: cx, cell_z: cz };
            if crate::city::plan::placement::site(seed, id).is_some() {
                return Some(id);
            }
        }
    }
    None
}

/// For the chunk pipeline (`Cities::city_for_chunk` fallback): the city whose
/// regional hospital lot touches chunk (chunk_x, chunk_z).
pub fn chunk_city(world: &World, chunk_x: i32, chunk_z: i32) -> Option<Arc<CityPlan>> {
    let (mx, mz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let id = owner_city(world.seed, mx, mz)?;
    let plan = world.cities.plan(world, id)?;
    let s = site(&plan)?;
    s.lot.touches_chunk(chunk_x * 16, chunk_z * 16).then_some(plan)
}

/// For the terrain hook (`city::grade` fallback): the hospital lot's flat floor at
/// (x, z), `None` elsewhere. The lot is graded at its base (blocks below `base + 1`
/// solid), natural water dropped.
pub fn floor(world: &World, x: i32, z: i32) -> Option<CityFloor> {
    let id = owner_city(world.seed, x, z)?;
    let plan = world.cities.plan(world, id)?;
    let s = site(&plan)?;
    s.lot.contains(x, z).then(|| CityFloor::solid((s.base_y + 1) as f64))
}

/// The courier route's end (spec §4.16 hook): the receiver, one above the floor.
#[allow(dead_code)] // The courier gameplay pass reads it.
pub fn receiver(plan: &CityPlan) -> Option<[i32; 3]> {
    site(plan).map(|s| s.receiver)
}

pub struct Hospital;

impl ColumnWriter for Hospital {
    fn name(&self) -> &'static str {
        "city/sites/hospital"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        // The site is outside every city's reach: city columns reject without a lookup.
        cheb(x - plan.centre_x, z - plan.centre_z) > MAX_REACH && site(plan).is_some_and(|s| s.lot.contains(x, z))
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(s) = site(plan) else { return };
        let (x, z) = (ctx.x, ctx.z);
        let y = s.base_y;
        if s.building.contains(x, z) {
            // Fill to the natural ground under the floor (the building writer lays a slab).
            for fy in (ctx.natural.ground + 1..y).rev().take(16) {
                sink.set([x, fy, z], "minecraft:stone");
            }
            building_column(plan, ctx, sink, &s.spec(plan));
            if s.walkway(x, z) {
                sink.set([x, y + 1, z], "minecraft:air");
                sink.set([x, y + 2, z], "minecraft:air");
            }
            if x == s.receiver[0] && z == s.receiver[2] {
                sink.set(s.receiver, "goudatry:hospital_receiver");
            }
            return;
        }
        // The lot: approach lanes on stone-brick fill, a forecourt ring, grass.
        let approach = s.approach(x, z);
        let ring = s.building.expand(2).contains(x, z);
        let top = if approach || ring { "minecraft:smooth_stone" } else { "minecraft:grass_block[snowy=false]" };
        let fill = if approach { "minecraft:stone_bricks" } else { "minecraft:dirt" };
        sink.set([x, y, z], top);
        for fy in (ctx.natural.ground.min(y - 3)..y).rev().take(24) {
            sink.set([x, fy, z], if y - fy <= 3 { fill } else { "minecraft:stone" });
        }
        let clear_top = ctx.natural.ground.max(ctx.grade).min(y + 48).max(y + 3);
        for cy in y + 1..=clear_top {
            sink.set([x, cy, z], "minecraft:air");
        }
        // Lamps at the forecourt corners.
        let b = s.building;
        let corner = (x == b.min_x - 2 || x == b.max_x + 2) && (z == b.min_z - 2 || z == b.max_z + 2);
        if corner {
            sink.set([x, y + 1, z], "minecraft:stone_brick_wall");
            sink.set([x, y + 2, z], "minecraft:lantern[hanging=false]");
        }
    }
}

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:stone",
    "minecraft:dirt",
    "minecraft:grass_block[snowy=false]",
    "minecraft:smooth_stone",
    "minecraft:stone_bricks",
    "minecraft:stone_brick_wall",
    "minecraft:lantern[hanging=false]",
    "goudatry:hospital_receiver",
];
