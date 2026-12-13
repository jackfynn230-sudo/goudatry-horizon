//! The shallow-transit datum (spec §2.4 "Vertical datum") and the station list.
//!
//! Nodes sit on a 384-block grid. A node's height is the lowest street around it
//! (never below sea + 1): the spec's nine samples at ±56, widened here to a 5x5
//! set out to ±160 so the subway and sewer stay under every street between nodes
//! too. Forward and backward min-passes (along Z, then X) hold the climb to 34
//! per node step (1:8). `streetReference` interpolates bilinearly with the track
//! flat for ±56 around every node. Subway walking level is 23 below it, the sewer
//! floor 10 below (§2.5); they only ever sit lower than the streets.

use crate::city::types::{Axis, CityPlan, LotKey, Plot, Station, StationEntrance, CORE_HALF};
use crate::terrain::geography::SEA_LEVEL;

use super::grades::grid;

/// Node spacing.
pub const NODE: i32 = 384;
/// Nodes −7..=7 on both axes (the core and a margin).
pub const NODES: i32 = 7;
/// Largest climb between neighbouring nodes.
pub const CLIMB: f64 = 34.0;
/// Trunk lines every 768 blocks.
pub const TRUNK: i32 = 768;

const N: i32 = 2 * NODES + 1;

#[derive(Clone, Debug, Default)]
pub struct TransitGrades {
    h: Vec<f64>,
}

#[inline]
fn idx(i: i32, j: i32) -> usize {
    ((i.clamp(-NODES, NODES) + NODES) + N * (j.clamp(-NODES, NODES) + NODES)) as usize
}

impl TransitGrades {
    pub fn build(plan: &CityPlan) -> Self {
        let sea = (SEA_LEVEL + 1) as f64;
        let mut h = vec![0.0; (N * N) as usize];
        let offs = [-160, -56, 0, 56, 160];
        for j in -NODES..=NODES {
            for i in -NODES..=NODES {
                let mut lo = f64::INFINITY;
                for oz in offs {
                    for ox in offs {
                        lo = lo.min(grid(plan, i * NODE + ox, j * NODE + oz).max(sea));
                    }
                }
                h[idx(i, j)] = lo.floor();
            }
        }
        // Min-passes along Z, then along X.
        for along_z in [true, false] {
            for c in -NODES..=NODES {
                let at = |k: i32| if along_z { idx(c, k) } else { idx(k, c) };
                for k in -NODES + 1..=NODES {
                    h[at(k)] = h[at(k)].min(h[at(k - 1)] + CLIMB);
                }
                for k in (-NODES..NODES).rev() {
                    h[at(k)] = h[at(k)].min(h[at(k + 1)] + CLIMB);
                }
            }
        }
        Self { h }
    }

    /// `streetReference` at offset (dx, dz) (`fallback` before the plan exists).
    pub fn street_reference(&self, dx: i32, dz: i32, fallback: i32) -> f64 {
        if self.h.is_empty() {
            return fallback as f64;
        }
        let progress = |o: i32| {
            let i = o.div_euclid(NODE);
            let u = o - i * NODE;
            (i, ((u - 56) as f64 / (NODE - 112) as f64).clamp(0.0, 1.0))
        };
        let (i, px) = progress(dx);
        let (j, pz) = progress(dz);
        let at = |a: i32, b: i32| self.h[idx(a, b)];
        let a = at(i, j) + (at(i + 1, j) - at(i, j)) * px;
        let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * px;
        a + (b - a) * pz
    }

    pub fn min_height(&self) -> f64 {
        self.h.iter().copied().fold(SEA_LEVEL as f64, f64::min)
    }
}

/// Spec §2.4: trunks every 768 (|offset| ≤ 2352 − 80: five per axis), stations every
/// 384 along them (|along| ≤ 2352 − 120: eleven per line), transfers where lines
/// cross at a station, the centre shuttle's stops at −1152, 0 and 1152 on the N-S
/// line at the centre, and one street entrance per station where its corner lot
/// takes it.
pub fn stations(plan: &mut CityPlan) {
    let mut list = Vec::new();
    let lines = (CORE_HALF - 80) / TRUNK;
    let stops = (CORE_HALF - 120) / NODE;
    for line in [Axis::X, Axis::Z] {
        for k in -lines..=lines {
            for m in -stops..=stops {
                let (off, along) = (k * TRUNK, m * NODE);
                let (dx, dz) = match line {
                    Axis::X => (off, along),
                    Axis::Z => (along, off),
                };
                let walking = plan.data.transit.street_reference(dx, dz, plan.centre_y).round() as i32 - 23;
                let along_on_trunk = along.rem_euclid(TRUNK) == 0 && (along / TRUNK).abs() <= lines;
                list.push(Station {
                    line,
                    line_offset: off,
                    along,
                    core: (plan.centre_x + dx, plan.centre_z + dz),
                    walking_y: walking,
                    is_transfer: along_on_trunk,
                    is_shuttle_stop: line == Axis::X && k == 0 && m % 3 == 0 && m.abs() <= 3,
                    entrance: None,
                });
            }
        }
    }
    for i in 0..list.len() {
        if let Some(e) = entrance(plan, &list[i]) {
            if plan.data.entrances.contains_key(&e.lot) {
                continue;
            }
            plan.data.entrances.insert(e.lot, (i, e.clear));
            list[i].entrance = Some(e);
        }
    }
    plan.data.stations = list;
}

/// The station's street entrance on its corner lot, unless that lot is a skyline,
/// landmark, coast, rural or volcanic lot, or the street sits too close above the
/// platform (descent under 6).
fn entrance(plan: &CityPlan, st: &Station) -> Option<StationEntrance> {
    let (dx, dz) = (st.core.0 - plan.centre_x, st.core.1 - plan.centre_z);
    let lot = LotKey::of(dx, dz);
    let plot = plan.lot_plot(lot);
    if plan.signatures.iter().any(|s| s.lot == lot)
        || plan.landmarks.iter().any(|l| l.plot.expand(2).intersects(&plot))
        || plan.data.coast_box.is_some_and(|c| c.intersects(&plot))
        || plan.data.rural.iter().any(|r| r.plot.intersects(&plot))
    {
        return None;
    }
    let (mx, mz) = plot.centre();
    if plan.data.volcanoes.is_some_and(|v| super::placement::volcano_strength(&v, mx, mz) > 0.0) {
        return None;
    }
    let (sx, sz) = st.at(20, 25);
    let grade = grid(plan, sx - plan.centre_x, sz - plan.centre_z).ceil() as i32;
    let descent = grade - (st.walking_y - 1);
    if descent < 6 {
        return None;
    }
    let switchback = descent > 31;
    let entry = 12 + descent;
    let ((s0, a0), (s1, a1), tread) = if switchback {
        ((3, 13), (46, 81), st.at(24, 30))
    } else {
        ((8, 15), (entry + 10, 35), st.at(entry + 2, 25))
    };
    let (p0, p1) = (st.at(s0, a0), st.at(s1, a1));
    let clear = Plot::new(p0.0.min(p1.0), p0.1.min(p1.1), p0.0.max(p1.0), p0.1.max(p1.1));
    Some(StationEntrance { lot, grade, descent, switchback, tread: [tread.0, grade, tread.1], clear })
}
