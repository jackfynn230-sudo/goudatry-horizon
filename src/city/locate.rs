//! The city search behind `/wildlocate city [landmark] [radius]` (`terrain::locate`):
//! the nearest GoudaTry city, or the nearest city with a given landmark, from the seed
//! alone, loading no chunks.
//!
//! A region cell holds a city exactly when [`plan::accept`] passes, the same test
//! `plan::build` makes, so the answer always matches the city worldgen writes. The search
//! walks the cells in Chebyshev rings out from the player and settles a candidate once
//! no unseen cell can hold a nearer centre. Only settled candidates get a plan (built
//! through `Cities`, so worldgen reuses it): one for a plain city search, the nearest
//! few in order for a landmark search.

use crate::city::plan::{self, grades, placement};
use crate::city::sites::hospital;
use crate::city::types::{CityId, CityPlan, Dir, Landmark, Plot, Signature, REGION};
use crate::terrain::density::floor_top;
use crate::terrain::World;

/// What to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    City,
    Landmark(Landmark),
    Signature(Signature),
    Depot,
    Hospital,
    Port,
}

/// The landmark names `/wildlocate city` offers.
pub const TARGETS: &[(&str, Target)] = &[
    ("airport", Target::Landmark(Landmark::Airport)),
    ("airport_bridge", Target::Landmark(Landmark::AirportBridge)),
    ("casino", Target::Signature(Signature::Casino)),
    ("depot", Target::Depot),
    ("doofenshmirtz", Target::Signature(Signature::Doofenshmirtz)),
    ("empire_state", Target::Signature(Signature::Empire)),
    ("hospital", Target::Hospital),
    ("launch_complex", Target::Landmark(Landmark::Launch)),
    ("opera", Target::Landmark(Landmark::Opera)),
    ("port", Target::Port),
    ("space_needle", Target::Signature(Signature::SpaceNeedle)),
    ("stadium", Target::Landmark(Landmark::Stadium)),
    ("stark_tower", Target::Signature(Signature::Stark)),
    ("star_labs", Target::Landmark(Landmark::StarLabs)),
    ("suspension_bridge", Target::Landmark(Landmark::SuspensionBridge)),
    ("zoo", Target::Landmark(Landmark::Zoo)),
];

/// Most plans one landmark search builds (each a whole city plan, kept in `Cities`).
pub const MAX_PLANS: usize = 8;

/// A city the search found.
pub struct Found {
    /// The city centre (x, z).
    pub centre: (i32, i32),
    /// Where to stand: a street crossing near the centre, or just in front of the target.
    pub spot: [i32; 3],
    /// The city's landmarks, by their `TARGETS` names (the hospital left out: finding it
    /// is a search of its own).
    pub has: Vec<&'static str>,
}

/// The nearest city to (x0, z0) whose centre is within `radius` (Euclidean) and that has
/// `target`; `Err(plans built)` when there is none, or none among the `MAX_PLANS` nearest.
pub fn search(w: &World, x0: i32, z0: i32, radius: i32, target: Target) -> Result<Found, usize> {
    let home = CityId::of(x0, z0);
    let dist = |x: i32, z: i32| (((x - x0) as f64).powi(2) + ((z - z0) as f64).powi(2)).sqrt();
    // Accepted candidates not yet settled: (distance, cell).
    let mut pending: Vec<(f64, CityId)> = Vec::new();
    let mut built = 0;
    for k in 0.. {
        // A centre in ring k or beyond is at least this far: it lies `CENTRE_LO` inside
        // a cell at least k − 1 whole cells away.
        let bound = if k == 0 { 0.0 } else { ((k - 1) * REGION + placement::CENTRE_LO) as f64 };
        let last = bound > radius as f64;
        pending.sort_by(|a, b| b.0.total_cmp(&a.0));
        while let Some(&(d, id)) = pending.last() {
            if !last && d > bound {
                break;
            }
            pending.pop();
            if let Some(plan) = w.cities.plan(w, id) {
                built += 1;
                if let Some(spot) = spot(w, &plan, target) {
                    return Ok(Found { centre: plan.centre(), spot, has: landmarks(&plan) });
                }
            }
            if built >= MAX_PLANS {
                return Err(built);
            }
        }
        if last {
            break;
        }
        for oz in -k..=k {
            for ox in -k..=k {
                if ox.abs().max(oz.abs()) != k {
                    continue;
                }
                let id = CityId { cell_x: home.cell_x + ox, cell_z: home.cell_z + oz };
                if let Some((site, _)) = plan::accept(w, id) {
                    let d = dist(site.centre_x, site.centre_z);
                    if d <= radius as f64 {
                        pending.push((d, id));
                    }
                }
            }
        }
    }
    Err(built)
}

/// Whether the plan has `t` (without the hospital search).
fn has(plan: &CityPlan, t: Target) -> bool {
    match t {
        Target::Landmark(k) => plan.landmarks.iter().any(|l| l.kind == k),
        Target::Signature(k) => plan.signatures.iter().any(|s| s.kind == k),
        Target::Depot => plan.data.depot.is_some(),
        Target::Port => plan.coast.is_some(),
        Target::City | Target::Hospital => false,
    }
}

fn landmarks(plan: &CityPlan) -> Vec<&'static str> {
    TARGETS.iter().filter(|(_, t)| has(plan, *t)).map(|(n, _)| *n).collect()
}

/// Where to stand for `target` in this city, if it has one.
fn spot(w: &World, plan: &CityPlan, target: Target) -> Option<[i32; 3]> {
    Some(match target {
        Target::City => {
            // The nearest signalised crossing to the centre: open street, never a roof.
            let mut ij: Vec<(i32, i32)> = (-3..=3).flat_map(|j| (-3..=3).map(move |i| (i, j))).collect();
            ij.sort_by_key(|&(i, j)| i * i + j * j);
            let (x, z) = ij.into_iter().find_map(|(i, j)| plan.crossing(i, j)).map_or(plan.centre(), |c| c.centre);
            stand(w, plan, x, z)
        }
        Target::Landmark(Landmark::Airport) => {
            let c = plan.airport_hooks()?.terminal_curb;
            stand(w, plan, c[0], c[2])
        }
        Target::Landmark(k) => {
            let l = plan.landmarks.iter().find(|l| l.kind == k)?;
            in_front(w, plan, &l.plot, l.frame.facing(Dir::South))
        }
        Target::Signature(k) => {
            let s = plan.signatures.iter().find(|s| s.kind == k)?;
            in_front(w, plan, &s.plot, s.frame.facing(Dir::South))
        }
        Target::Depot => {
            let d = plan.data.depot.as_ref()?;
            stand(w, plan, d.road.0, d.road.1)
        }
        Target::Hospital => {
            // Two steps out of the door, on the flat lot (graded at `base_y`).
            let h = hospital::site(plan)?;
            let (dx, dz) = h.outward.step();
            [h.door.0 + 2 * dx, h.base_y + 1, h.door.1 + 2 * dz]
        }
        Target::Port => {
            let c = plan.coast?;
            let (x, z) = c.frame.to_world(0, 0);
            stand(w, plan, x, z)
        }
    })
}

/// Three blocks out from the front edge of `plot` (local +Z, `front` in the world),
/// on its centre line.
fn in_front(w: &World, plan: &CityPlan, plot: &Plot, front: Dir) -> [i32; 3] {
    let (dx, dz) = front.step();
    let (mut x, mut z) = plot.centre();
    while plot.contains(x, z) {
        (x, z) = (x + dx, z + dz);
    }
    stand(w, plan, x + 2 * dx, z + 2 * dz)
}

/// The feet height on column (x, z): above the planned grade where the city manages it
/// (a half grade is a paving slab, so one more), else above the reshaped ground.
fn stand(w: &World, plan: &CityPlan, x: i32, z: i32) -> [i32; 3] {
    let y = match grades::grade(plan, x, z) {
        Some(g) => {
            let doubled = (g * 2.0).round() as i64;
            doubled.div_euclid(2) as i32 + 1 + doubled.rem_euclid(2) as i32
        }
        None => floor_top(&w.sample(x as f64, z as f64)),
    };
    [x, y, z]
}
