//! The road network (spec §2.1, §3.3): core arterials and secondaries on the
//! 96-block lot lines, fringe lanes on even lines that narrow to trails.
//!
//! Lines: `Axis::X` line `i` sits at `x = centre + 96i` and runs north-south;
//! `Axis::Z` line `i` at `z = centre + 96i` runs east-west. A column's `along` is
//! its offset along the line from the centre's cross line.
//!
//! **Core** (the historic mask, offsets −2400..=2399, lots −25..=24): lines
//! |i| ≤ 24. Even lines are arterials (half width 15), odd lines secondaries
//! present with probability 0.82 (half width 5 or 11). Every road has a 3-block
//! sidewalk beyond its half width.
//!
//! **Fringe:** outside the mask, even lines |i| ≤ 48 carry a lane out to its
//! one-sided end distance; the last 96 blocks are a trail.

use crate::city::hash::{floor_mod, hash2, mix64, unit, K1, K2};
use crate::city::types::{cheb, Axis, CityPlan, RoadKind, StreetHit, CORE_HALF, CORE_MASK, LOT};

/// Core lines run |i| ≤ 24 (index 24 at 2,304 stays whole).
pub const CORE_LINES: i32 = 24;
/// Fringe lanes run on even lines |i| ≤ 48.
pub const FRINGE_LINES: i32 = 48;
/// Sidewalk width beyond the half width.
pub const SIDEWALK: i32 = 3;
/// The last stretch of a lane is a trail.
pub const TRAIL: i32 = 96;

/// Whether offset (dx, dz) lies in the historic core mask (lots −25..=24 both ways).
#[inline]
pub fn in_mask(dx: i32, dz: i32) -> bool {
    (-CORE_MASK..CORE_MASK).contains(&dx) && (-CORE_MASK..CORE_MASK).contains(&dz)
}

/// The road on one line at one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub kind: RoadKind,
    pub hw: i32,
    /// Sidewalk width beyond `hw` (0 on trails).
    pub sidewalk: i32,
    /// Blocks left to the lane's end (`i32::MAX` on core roads).
    pub remaining: i32,
}

impl Lane {
    /// Half width of the whole band: carriageway plus sidewalk.
    pub fn band(&self) -> i32 {
        self.hw + self.sidewalk
    }

    /// The city's weight on this lane: 1, fading to 0 along a trail.
    pub fn weight(&self) -> f64 {
        if self.kind == RoadKind::Trail {
            (self.remaining as f64 / TRAIL as f64).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    pub fn paved(&self) -> bool {
        self.kind != RoadKind::Trail
    }
}

fn ax(a: Axis) -> usize {
    match a {
        Axis::X => 0,
        Axis::Z => 1,
    }
}

/// The per-line road table of one city.
#[derive(Clone, Debug, Default)]
pub struct Roads {
    /// Core half widths of lines −24..=24 per axis (`None`: inactive secondary).
    core: [Vec<Option<i32>>; 2],
    /// Fringe lane ends of even lines −48..=48 per axis, `[negative along, positive along]`.
    ends: [Vec<[i32; 2]>; 2],
}

impl Roads {
    pub fn new(layout_seed: u64) -> Self {
        let mut core: [Vec<Option<i32>>; 2] = Default::default();
        let mut ends: [Vec<[i32; 2]>; 2] = Default::default();
        for (a, (salt, salt2)) in [(0x51A7_E8D3_C6B2_094F_u64, 0x156A_339B_04F8_D27C_u64), (0x2C93_F10A_B875_4D6E, 0x5D71_B8E2_C409_3AF6)]
            .into_iter()
            .enumerate()
        {
            for i in -CORE_LINES..=CORE_LINES {
                let hw = if i % 2 == 0 {
                    Some(15)
                } else if unit(mix64(layout_seed ^ salt ^ (i as i64 as u64).wrapping_mul(K1))) < 0.82 {
                    let roll = floor_mod(mix64(layout_seed ^ salt2 ^ (i as i64 as u64).wrapping_mul(K2)), 5);
                    Some(if roll == 0 { 5 } else { 11 })
                } else {
                    None
                };
                core[a].push(hw);
            }
            for i in (-FRINGE_LINES..=FRINGE_LINES).step_by(2) {
                let end = |sign: i64| {
                    let drift = floor_mod(hash2(layout_seed, a as i64 * 1000 + i as i64, sign, 0x4C41_4E45_454E_4453), 385) as f64 - 192.0; // "LANEENDS"
                    if i == 0 {
                        (4704.0f64).max(4852.0 + drift) as i32
                    } else {
                        let trim = if i % 4 == 0 { 0.0 } else { 600.0 };
                        (4852.0 - (i * LOT).abs() as f64 * 0.23 - trim + drift).floor() as i32
                    }
                };
                ends[a].push([end(0), end(1)]);
            }
        }
        Self { core, ends }
    }

    /// Core half width of line `i`, `None` for inactive secondaries and fringe-only lines.
    pub fn core_half_width(&self, axis: Axis, i: i32) -> Option<i32> {
        if i.abs() > CORE_LINES {
            return None;
        }
        self.core[ax(axis)].get((i + CORE_LINES) as usize).copied().flatten()
    }

    /// The fringe lane end of line `i` on the side of `along`, if the line has a lane.
    pub fn lane_end(&self, axis: Axis, i: i32, along: i32) -> Option<i32> {
        if i % 2 != 0 || i.abs() > FRINGE_LINES {
            return None;
        }
        self.ends[ax(axis)].get(((i + FRINGE_LINES) / 2) as usize).map(|e| e[(along >= 0) as usize])
    }

    /// The furthest any lane reaches.
    pub fn max_lane_end(&self) -> i32 {
        self.ends.iter().flatten().flat_map(|e| e.iter().copied()).max().unwrap_or(CORE_HALF)
    }

    /// The road on line `i` of `axis` at the column (dx, dz) (offsets from the
    /// centre), whether or not the column is within the band.
    pub fn lane(&self, axis: Axis, i: i32, dx: i32, dz: i32) -> Option<Lane> {
        let along = match axis {
            Axis::X => dz,
            Axis::Z => dx,
        };
        if in_mask(dx, dz) {
            let hw = self.core_half_width(axis, i)?;
            let kind = if i % 2 == 0 { RoadKind::Arterial } else { RoadKind::Secondary };
            return Some(Lane { kind, hw, sidewalk: SIDEWALK, remaining: i32::MAX });
        }
        let remaining = self.lane_end(axis, i, along)? - along.abs();
        if remaining < 0 {
            return None;
        }
        if remaining <= TRAIL {
            let hw = if remaining < 16 { 1 } else { 2 };
            return Some(Lane { kind: RoadKind::Trail, hw, sidewalk: 0, remaining });
        }
        let c = cheb(dx, dz);
        let hw = (15.0 - (c - CORE_HALF).max(0) as f64 / 192.0).max(6.0).min(3.0 + (remaining - TRAIL) as f64 / 16.0);
        Some(Lane { kind: RoadKind::Fringe, hw: hw.floor() as i32, sidewalk: SIDEWALK, remaining })
    }

    /// The road band of the nearest line of `axis` covering column (dx, dz):
    /// `(line index, lane, across)`.
    pub fn band_at(&self, axis: Axis, dx: i32, dz: i32) -> Option<(i32, Lane, i32)> {
        let off = match axis {
            Axis::X => dx,
            Axis::Z => dz,
        };
        let i = nearest_line(off);
        let across = off - i * LOT;
        let lane = self.lane(axis, i, dx, dz)?;
        (across.abs() <= lane.band()).then_some((i, lane, across))
    }

    /// Whether line `i` of `axis` carries a paved road (or, with `trails`, any
    /// lane) somewhere along offsets `a0..=a1`.
    pub fn line_has_road(&self, axis: Axis, i: i32, a0: i32, a1: i32, trails: bool) -> bool {
        let off = i * LOT;
        // The core part: the line inside the mask.
        let core_span = a0.max(-CORE_MASK) <= a1.min(CORE_MASK - 1) && (-CORE_MASK..CORE_MASK).contains(&off);
        if core_span && self.core_half_width(axis, i).is_some() {
            return true;
        }
        let near = |lo: i32, hi: i32| if lo <= 0 && hi >= 0 { 0 } else { lo.abs().min(hi.abs()) };
        let need = if trails { 0 } else { TRAIL + 1 };
        // The fringe part, on each side of the centre.
        if a1 >= 0 {
            if let Some(end) = self.lane_end(axis, i, 1) {
                let lo = a0.max(0);
                let lo = if (-CORE_MASK..CORE_MASK).contains(&off) { lo.max(CORE_MASK) } else { lo };
                if lo <= a1 && end - near(lo, a1) >= need {
                    return true;
                }
            }
        }
        if a0 < 0 {
            if let Some(end) = self.lane_end(axis, i, -1) {
                let hi = a1.min(-1);
                let hi = if (-CORE_MASK..CORE_MASK).contains(&off) { hi.min(-CORE_MASK - 1) } else { hi };
                if a0 <= hi && end - near(a0, hi) >= need {
                    return true;
                }
            }
        }
        false
    }
}

/// The nearest lot line to an offset.
#[inline]
pub fn nearest_line(off: i32) -> i32 {
    (off + LOT / 2).div_euclid(LOT)
}

/// The road hit of line `i` on `axis` at (dx, dz), if the column is in its band.
fn hit(plan: &CityPlan, axis: Axis, dx: i32, dz: i32) -> Option<StreetHit> {
    let (i, lane, across) = plan.data.roads.band_at(axis, dx, dz)?;
    let along = match axis {
        Axis::X => dz,
        Axis::Z => dx,
    };
    Some(StreetHit {
        axis,
        index: i,
        kind: lane.kind,
        half_width: lane.hw,
        across,
        along,
        sidewalk: across.abs() > lane.hw,
        junction: false,
    })
}

/// `CityPlan::street`: the road (carriageway or sidewalk) at (x, z). Where two
/// bands cross, a carriageway beats a sidewalk; two carriageways make a junction
/// (reported on the wider road, X on ties).
pub fn street(plan: &CityPlan, x: i32, z: i32) -> Option<StreetHit> {
    let (dx, dz) = (x - plan.centre_x, z - plan.centre_z);
    if dx.abs().max(dz.abs()) > plan.data.extent || super::reservations::site_owned(plan, x, z) {
        return None;
    }
    street_offsets(plan, dx, dz)
}

/// [`street`] without the reservation test, at offsets from the centre.
pub fn street_offsets(plan: &CityPlan, dx: i32, dz: i32) -> Option<StreetHit> {
    match (hit(plan, Axis::X, dx, dz), hit(plan, Axis::Z, dx, dz)) {
        (Some(a), Some(b)) => {
            let (ca, cb) = (!a.sidewalk, !b.sidewalk);
            Some(if ca && cb {
                let mut w = if b.half_width > a.half_width { b } else { a };
                w.junction = true;
                w
            } else if cb {
                b
            } else {
                a
            })
        }
        (a, b) => a.or(b),
    }
}
