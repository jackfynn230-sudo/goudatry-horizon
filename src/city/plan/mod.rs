//! The plan core: everything about a city that is computed once from the seed
//! (spec §1-3, §4.1-4.2, §7, §8.2), in the spec's fixed order (§2):
//!
//! 1. centre, seed and survey ([`placement`], [`survey`]);
//! 2. landmark reservations ([`reservations`]);
//! 3. arterial and secondary axes, fringe lanes ([`roads`]);
//! 4. zones and districts per lot ([`zones`]);
//! 5. lot uses and their specs ([`lots`]);
//! 6. street grades and the transit datum ([`grades`], [`transit_grades`]).
//!
//! [`grades`] also holds the terrain reshape (`CityPlan::floor`) and [`hooks`]
//! the masks and the gameplay query API (spec §7).
//!
//! Natural ground is read through `World::natural` only (never `World::sample`,
//! which includes the city and would recurse). Pure in seed and position.

#![allow(dead_code)] // The query API (spec §7) lands before the gameplay passes that call it.

pub mod grades;
pub mod hooks;
pub mod lots;
pub mod placement;
pub mod reservations;
pub mod roads;
pub mod survey;
pub mod transit_grades;
pub mod zones;

use std::collections::HashMap;

use super::types::{
    CityId, CityPlan, DepotSite, LotKey, Plot, Rot, RuralSite, Station, CORE_HALF, LOT, MAX_REACH,
};
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use crate::terrain::volcanic::Volcanoes;
use crate::terrain::World;

/// The plan core's internals, kept in `CityPlan::data`.
#[derive(Default)]
pub struct PlanData {
    pub survey: survey::Survey,
    /// The 128-block ground lattice the grades smooth (spec §2.2 a).
    pub lattice: survey::Lattice,
    pub roads: roads::Roads,
    pub grades: grades::StreetGrades,
    pub transit: transit_grades::TransitGrades,
    /// Flat pads (footprints and plazas) per lot, with their aprons.
    pub pads: lots::Pads,
    pub stations: Vec<Station>,
    /// Station entrance lots and their clear boxes.
    pub entrances: HashMap<LotKey, (usize, Plot)>,
    pub depot: Option<DepotSite>,
    /// The depot's pad (footprint) in world columns.
    pub depot_pad: Option<Plot>,
    pub works: Option<LotKey>,
    pub rescue: Vec<LotKey>,
    pub rural: Vec<RuralSite>,
    /// The farms' approach roads (local |lx| ≤ 4, lz 112..320), by rural index.
    pub approaches: Vec<(usize, Plot)>,
    /// The coast box as a world rectangle (for quick tests).
    pub coast_box: Option<Plot>,
    pub coast_turn: Option<Rot>,
    pub water: reservations::WaterCuts,
    /// The volcanoes, when one reaches into the city (otherwise no column asks).
    pub volcanoes: Option<Volcanoes>,
    /// Chebyshev reach of anything the reshape or the writers touch.
    pub extent: i32,
    /// The Y range of every city block (the piece box).
    pub y_min: i32,
    pub y_max: i32,
}

/// The candidate test (spec §1.2-1.3): cell `id` holds a city when it is a placement
/// candidate, its centre is off every volcanic cone and its survey passes. Cheap (a few
/// hashes and 9 natural samples); [`build`] and `/wildlocate city` both decide by it.
pub fn accept(world: &World, id: CityId) -> Option<(placement::Site, survey::Survey)> {
    let site = placement::site(world.cities.seed, id)?;
    let (cx, cz) = (site.centre_x, site.centre_z);
    // §1.3.1: no city on a volcanic cone (the cone's outline with an 8% margin).
    if placement::volcanic(&world.geography.volcanoes, cx, cz, 0.0) {
        return None;
    }
    // §1.3.2: the terrain survey.
    let survey = survey::survey(world, cx, cz)?;
    Some((site, survey))
}

/// Candidate test, survey, suitability, then the full plan (spec §1-3, §4.1-4.2).
pub fn build(world: &World, id: CityId) -> Option<CityPlan> {
    let seed = world.cities.seed;
    let (site, survey) = accept(world, id)?;
    let (cx, cz) = (site.centre_x, site.centre_z);
    let volcanoes = world.geography.volcanoes;

    let mut plan = CityPlan::empty(id, seed, site.layout_seed, cx, cz, survey.centre_y);
    plan.world_seed = world.cities.world_seed;
    plan.data.survey = survey;
    plan.data.volcanoes = placement::volcano_reach(&volcanoes, cx, cz).then_some(volcanoes);
    plan.data.lattice = survey::Lattice::build(world, cx, cz, survey.centre_y);
    plan.data.roads = roads::Roads::new(site.layout_seed);
    plan.data.grades = grades::StreetGrades::build(&plan);

    // The coast, the landmark reservations, the skyline sites and the rural ring.
    if let Some(turn) = survey::coast(world, cx, cz) {
        plan.coast = Some(reservations::coast_frame(&plan, turn));
        plan.data.coast_turn = Some(turn);
        plan.data.coast_box = plan.coast.map(|c| reservations::world_box(&c.frame, &c.local));
    }
    reservations::landmarks(&mut plan, &volcanoes);
    reservations::signatures(&mut plan);
    reservations::rural(&mut plan);

    // Zones and districts, the transit datum and stations, then lot uses.
    plan.lots = zones::lot_cells(&plan);
    plan.data.transit = transit_grades::TransitGrades::build(&plan);
    transit_grades::stations(&mut plan);
    lots::service_sites(&mut plan, world);
    lots::choose_uses(&mut plan, world);

    finish(&mut plan);
    Some(plan)
}

/// The plan's reach and Y range.
fn finish(plan: &mut CityPlan) {
    let d = &plan.data;
    let mut extent = CORE_HALF + 2 * LOT;
    extent = extent.max(d.roads.max_lane_end());
    let (cx, cz) = (plan.centre_x, plan.centre_z);
    let far = |p: &Plot| {
        let dx = (p.min_x - cx).abs().max((p.max_x - cx).abs());
        let dz = (p.min_z - cz).abs().max((p.max_z - cz).abs());
        dx.max(dz)
    };
    if let Some(b) = &d.coast_box {
        extent = extent.max(far(b));
    }
    for r in &d.rural {
        extent = extent.max(far(&r.plot));
    }
    let extent = (extent + 100).min(MAX_REACH);

    let (lo, hi) = d.grades.range();
    let transit_lo = d.transit.min_height() - 23.0 - 8.0;
    // Piers, piles and pontoon posts reach down to lake and sea floors.
    let y_min = (lo - 32.0).min(transit_lo).min(SEA_LEVEL as f64 - 160.0).floor() as i32;
    let y_max = (hi + 300.0).ceil() as i32;
    plan.data.extent = extent;
    plan.data.y_min = y_min.max(MIN_Y);
    plan.data.y_max = y_max.min(MAX_Y - 1);
}
