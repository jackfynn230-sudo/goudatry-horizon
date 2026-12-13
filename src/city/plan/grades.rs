//! Street grades (spec §2.2) and the terrain reshape (§1.5, §8.2).
//!
//! **Grades.** (a) the natural surface smoothed over the 128-block lattice, each
//! sample clamped to the survey datum ±40; (b) the city grade, pulled 82% toward
//! the datum at the centre and free at the core edge, blending to the unclamped
//! local terrain over 1,024 blocks beyond it; (c) one height per street crossing,
//! slope-limited (20 per 96 blocks in the core, 32 in the fringe) by separable
//! distance-transform envelopes whose mean splits cut and fill. Between crossings
//! one formula does everything: a road band (carriageway plus sidewalk) is level
//! across its width, junction squares are flat, lots blend their four crossings,
//! and heights round to half blocks (a `.5` is a slab on paved columns).
//!
//! **Reshape.** Per column, [`resolve`] decides who owns the ground: the coast's
//! quays, the airport and landmark pads, the rural sites, roads, lot pads with
//! their 8-block aprons, then the plain grade. The core is solid made ground
//! (water filled); fringe roads keep water (decks), trails fade out, fringe lots
//! only take the grade where the land is already close, and everything else
//! fades back to the land beside the city's ground, so there is never a wall.

use crate::city::hash::{lerp, smoothstep};
use crate::city::types::{
    cheb, Axis, CityFloor, CityPlan, Landmark, LandmarkReservation, LotKey, LotUse, Natural, CORE_HALF, LOT,
};
use crate::terrain::density::floor_top;
use crate::terrain::fmath::Portable;
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use crate::terrain::World;

use super::roads::{in_mask, Lane, CORE_LINES};

/// Crossings run over lines −62..=62 on both axes (the whole reach).
pub const GRID: i32 = 62;
/// Slope limit between neighbouring core crossings (spec §2.2 c).
pub const MAX_STEP: f64 = 20.0;
/// The same limit between fringe crossings: fringe roads follow the land more.
pub const FRINGE_STEP: f64 = 32.0;
/// Building apron reach (spec §2.2): an 8-block ramp from every pad to the street.
pub const APRON: i32 = 7;

/// Round to the nearest half block.
#[inline]
pub fn half(y: f64) -> f64 {
    (y * 2.0).round() / 2.0
}

/// The crossing heights.
#[derive(Clone, Debug, Default)]
pub struct StreetGrades {
    h: Vec<f64>,
}

const N: i32 = 2 * GRID + 1;

#[inline]
fn idx(i: i32, j: i32) -> usize {
    ((i.clamp(-GRID, GRID) + GRID) + N * (j.clamp(-GRID, GRID) + GRID)) as usize
}

/// Spec §2.2 (b): the city grade before levelling, at offset (dx, dz).
pub fn terrain_grade(plan: &CityPlan, dx: i32, dz: i32) -> f64 {
    let c = cheb(dx, dz) as f64;
    let cy = plan.centre_y as f64;
    let edge = ((c - 72.0) / (CORE_HALF as f64 - 72.0)).clamp(0.0, 1.0);
    let w = 0.18 + 0.82 * smoothstep(edge);
    let core = cy + (plan.data.lattice.at(dx, dz, true) - cy) * w;
    let f = smoothstep((c - CORE_HALF as f64) / 1024.0);
    let y = if f > 0.0 { lerp(core, plan.data.lattice.at(dx, dz, false), f) } else { core };
    y.clamp((MIN_Y + 4) as f64, (MAX_Y - 20) as f64)
}

impl StreetGrades {
    pub fn build(plan: &CityPlan) -> Self {
        let n = N as usize;
        let mut raw = vec![0.0; n * n];
        for j in -GRID..=GRID {
            for i in -GRID..=GRID {
                raw[idx(i, j)] = terrain_grade(plan, i * LOT, j * LOT);
            }
        }
        // The step between neighbours (a, b) along a row or column at cross index c.
        let step = |a: i32, b: i32, c: i32| {
            let core = CORE_LINES + 1;
            if a.abs() <= core && b.abs() <= core && c.abs() <= core { MAX_STEP } else { FRINGE_STEP }
        };
        let mut lower = raw.clone();
        let mut upper = raw;
        envelope(&mut lower, &step, true);
        envelope(&mut upper, &step, false);
        let sea = (SEA_LEVEL + 1) as f64;
        let h = lower.iter().zip(&upper).map(|(l, u)| half(((l + u) / 2.0).max(sea))).collect();
        Self { h }
    }

    /// Height of crossing (i, j) (clamped to the grid).
    #[inline]
    pub fn at(&self, i: i32, j: i32) -> f64 {
        self.h.get(idx(i, j)).copied().unwrap_or(SEA_LEVEL as f64 + 1.0)
    }

    /// Lowest and highest crossing.
    pub fn range(&self) -> (f64, f64) {
        let lo = self.h.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = self.h.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if lo.is_finite() { (lo, hi) } else { (SEA_LEVEL as f64, SEA_LEVEL as f64) }
    }
}

/// Separable 1-D distance-transform passes (rows, then columns): the lower envelope
/// (`min`, cuts hills) or the upper one (`max`, fills hollows), with per-edge steps.
fn envelope(v: &mut [f64], step: &dyn Fn(i32, i32, i32) -> f64, min: bool) {
    let pick = |a: f64, b: f64| if min { a.min(b) } else { a.max(b) };
    let sign = if min { 1.0 } else { -1.0 };
    for row in [true, false] {
        for c in -GRID..=GRID {
            let at = |k: i32| if row { idx(k, c) } else { idx(c, k) };
            for k in -GRID + 1..=GRID {
                let s = step(k - 1, k, c);
                v[at(k)] = pick(v[at(k)], v[at(k - 1)] + sign * s);
            }
            for k in (-GRID..GRID).rev() {
                let s = step(k, k + 1, c);
                v[at(k)] = pick(v[at(k)], v[at(k + 1)] + sign * s);
            }
        }
    }
}

/// Half width of the band of line `i` on `axis` at column (dx, dz), 0 if no road.
fn band(plan: &CityPlan, axis: Axis, i: i32, dx: i32, dz: i32) -> i32 {
    plan.data.roads.lane(axis, i, dx, dz).map_or(0, |l| l.band())
}

/// The interpolation weight across one 96-block cell: 0 in the band of the line
/// before, 1 in the band of the line after, linear between.
fn cell_t(plan: &CityPlan, axis: Axis, dx: i32, dz: i32) -> (i32, f64) {
    let off = match axis {
        Axis::X => dx,
        Axis::Z => dz,
    };
    let i = off.div_euclid(LOT);
    let x0 = i * LOT;
    let a = x0 + band(plan, axis, i, dx, dz);
    let b = x0 + LOT - band(plan, axis, i + 1, dx, dz);
    let t = if b > a { ((off - a) as f64 / (b - a) as f64).clamp(0.0, 1.0) } else { 0.5 };
    (i, t)
}

/// Spec §2.2 (c): the levelled street/lot grade at offset (dx, dz), in half blocks.
pub fn grid(plan: &CityPlan, dx: i32, dz: i32) -> f64 {
    let g = &plan.data.grades;
    let (i, tx) = cell_t(plan, Axis::X, dx, dz);
    let (j, tz) = cell_t(plan, Axis::Z, dx, dz);
    let a = lerp(g.at(i, j), g.at(i + 1, j), tx);
    let b = lerp(g.at(i, j + 1), g.at(i + 1, j + 1), tx);
    half(lerp(a, b, tz))
}

/// [`grid`] at a world column.
pub fn grid_at(plan: &CityPlan, x: i32, z: i32) -> f64 {
    grid(plan, x - plan.centre_x, z - plan.centre_z)
}

/// How the city treats a column's ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Made ground: fill water, cut hills.
    Solid,
    /// Only where the land is dry; wet columns keep land and water (fringe decks).
    DryOnly,
    /// Fringe lot ground: only where the land is already within 2.5 blocks.
    Soft,
    /// Below the sea with water over it (the harbour basin, the bridge channel).
    Water,
}

/// A managed column: its grade (Y of the top block, half precision).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub y: f64,
    pub weight: f64,
    pub mode: Mode,
    /// Soft ground: distance to the nearest solid city ground, which it fades from.
    pub fade: Option<f64>,
}

impl Target {
    fn solid(y: f64) -> Self {
        Self { y, weight: 1.0, mode: Mode::Solid, fade: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolve {
    /// The land as it is.
    None,
    /// Not the city's, but `d` blocks from its ground at grade `y`: blend back.
    Fade { y: f64, d: f64, weight: f64 },
    Managed(Target),
}

/// Who owns the ground at (x, z), and at what grade.
pub fn resolve(plan: &CityPlan, x: i32, z: i32) -> Resolve {
    let r = resolve_inner(plan, x, z);
    let Some(v) = &plan.data.volcanoes else { return r };
    // Volcanic cones keep their shape: the city fades out over their outer slopes.
    let s = super::placement::volcano_strength(v, x, z);
    if s <= 0.0 {
        return r;
    }
    let vw = 1.0 - smoothstep(s / 0.3);
    if vw <= 0.0 {
        return Resolve::None;
    }
    match r {
        Resolve::Managed(mut t) => {
            t.weight *= vw;
            Resolve::Managed(t)
        }
        Resolve::Fade { y, d, weight } => Resolve::Fade { y, d, weight: weight * vw },
        Resolve::None => Resolve::None,
    }
}

fn resolve_inner(plan: &CityPlan, x: i32, z: i32) -> Resolve {
    let d = &plan.data;
    let (dx, dz) = (x - plan.centre_x, z - plan.centre_z);
    if cheb(dx, dz) > d.extent {
        return Resolve::None;
    }
    // 1. The maritime district.
    if let Some(cf) = &plan.coast {
        if d.coast_box.is_some_and(|b| b.contains(x, z)) {
            let (lx, lz) = cf.frame.to_local(x, z);
            if cf.local.contains(lx, lz) {
                return coast(plan, cf.quay_y, lx, lz, dx, dz);
            }
        }
    }
    // 2. The airport and the landmarks.
    for l in &plan.landmarks {
        if l.plot.contains(x, z) {
            return Resolve::Managed(landmark(plan, l, x, z, dx, dz));
        }
    }
    // 3. The rural ring and the farm approaches.
    for r in &d.rural {
        if r.plot.contains(x, z) {
            return Resolve::Managed(Target::solid(r.base_y as f64));
        }
    }
    for &(ri, p) in &d.approaches {
        if p.contains(x, z) && !in_mask(dx, dz) {
            let r = &d.rural[ri];
            let (_, lz) = r.frame.to_local(x, z);
            let t = ((lz - 112) as f64 / 208.0).clamp(0.0, 1.0);
            let y = lerp(r.base_y as f64, grid(plan, dx, dz), t).round();
            return Resolve::Managed(Target { y, weight: 1.0, mode: Mode::DryOnly, fade: None });
        }
    }
    let mask = in_mask(dx, dz);
    // 4. Roads.
    if let Some(lane) = road_lane(plan, dx, dz) {
        let y = grid(plan, dx, dz);
        if mask {
            return Resolve::Managed(Target::solid(y));
        }
        return Resolve::Managed(Target { y, weight: lane.weight(), mode: Mode::DryOnly, fade: None });
    }
    // 5. Lots: pads and aprons, then the plain grade.
    let key = LotKey::of(dx, dz);
    if mask {
        let y = pad_height(plan, key, x, z, dx, dz).unwrap_or_else(|| grid(plan, dx, dz));
        return Resolve::Managed(Target::solid(y));
    }
    if matches!(plan.lot(key).use_, LotUse::Building | LotUse::Houses) {
        if let Some(y) = pad_height(plan, key, x, z, dx, dz) {
            return Resolve::Managed(Target::solid(y));
        }
        let fade = fade_from(plan, x, z, dx, dz).map(|f| f.0);
        return Resolve::Managed(Target { y: grid(plan, dx, dz), weight: 1.0, mode: Mode::Soft, fade });
    }
    // 6. Beside the city's ground: blend back to the land.
    match fade_from(plan, x, z, dx, dz) {
        Some((d, y, weight)) if d < 96.0 => Resolve::Fade { y, d, weight },
        _ => Resolve::None,
    }
}

/// The road band covering (dx, dz), if any (either axis).
fn road_lane(plan: &CityPlan, dx: i32, dz: i32) -> Option<Lane> {
    let r = &plan.data.roads;
    match (r.band_at(Axis::X, dx, dz), r.band_at(Axis::Z, dx, dz)) {
        (Some((_, a, _)), Some((_, b, _))) => Some(if a.weight() >= b.weight() { a } else { b }),
        (Some((_, a, _)), None) | (None, Some((_, a, _))) => Some(a),
        _ => None,
    }
}

/// The grade set by flat pads near (x, z): inside a pad its base, on its apron the
/// ramp `round(lerp(padY, street, d/(apron+1)))` (nearest pad wins).
fn pad_height(plan: &CityPlan, key: LotKey, x: i32, z: i32, dx: i32, dz: i32) -> Option<f64> {
    let mut best: Option<(i32, i32, i32)> = None; // (d, y, apron)
    for oz in -1..=1 {
        for ox in -1..=1 {
            for p in plan.data.pads.of(LotKey::new(key.x + ox, key.z + oz)) {
                if p.plot.contains(x, z) {
                    return Some(p.y as f64);
                }
                let d = p.plot.distance(x, z);
                if d <= p.apron && best.is_none_or(|b| d < b.0) {
                    best = Some((d, p.y, p.apron));
                }
            }
        }
    }
    let (d, y, apron) = best?;
    Some(lerp(y as f64, grid(plan, dx, dz), d as f64 / (apron + 1) as f64).round())
}

/// The nearest solid city ground to an unmanaged column: `(distance, grade, weight)`.
fn fade_from(plan: &CityPlan, x: i32, z: i32, dx: i32, dz: i32) -> Option<(f64, f64, f64)> {
    let mut best: Option<(i32, f64, f64)> = None;
    let mut offer = |d: i32, y: f64, w: f64| {
        if d >= 1 && best.is_none_or(|b| d < b.0) {
            best = Some((d, y, w));
        }
    };
    let roads = &plan.data.roads;
    // The core mask square (lots −25..=24).
    let cm = crate::city::types::CORE_MASK;
    let out = (-cm - dx).max(dx - (cm - 1)).max(-cm - dz).max(dz - (cm - 1));
    let near_grid = || grid(plan, dx, dz);
    if out >= 1 && out < 96 {
        offer(out, near_grid(), 1.0);
    }
    // Lane bands of the nearest lines.
    for axis in [Axis::X, Axis::Z] {
        let off = match axis {
            Axis::X => dx,
            Axis::Z => dz,
        };
        let i0 = off.div_euclid(LOT);
        for i in [i0, i0 + 1] {
            if let Some(l) = roads.lane(axis, i, dx, dz) {
                let d = (off - i * LOT).abs() - l.band();
                if d < 96 {
                    offer(d, near_grid(), l.weight());
                }
            }
        }
    }
    // Pads (with their aprons) in the lots around.
    let key = LotKey::of(dx, dz);
    for oz in -1..=1 {
        for ox in -1..=1 {
            for p in plan.data.pads.of(LotKey::new(key.x + ox, key.z + oz)) {
                let d = p.plot.distance(x, z) - p.apron;
                if d < 96 {
                    offer(d, near_grid(), 1.0);
                }
            }
        }
    }
    // The rural sites.
    for r in &plan.data.rural {
        let d = r.plot.distance(x, z);
        if d < 96 {
            offer(d, r.base_y as f64, 1.0);
        }
    }
    best.map(|(d, y, w)| (d as f64, y, w))
}

/// The maritime frame (spec §1.5 "Coast"): quays at sea + 2 out to local z 28, a
/// 20-block feeder ramp at the landward edge, the natural bank preserved east of
/// the marina line, open water seaward.
fn coast(plan: &CityPlan, quay: i32, lx: i32, lz: i32, dx: i32, dz: i32) -> Resolve {
    if lz <= -331 {
        let t = ((lz + 350) as f64 / 19.0).clamp(0.0, 1.0);
        return Resolve::Managed(Target::solid(lerp(grid(plan, dx, dz), quay as f64, t).round()));
    }
    if lz >= -104 && lx as f64 >= 260.0 + (11.0 * ((lz + 91) as f64 / 23.0).psin()).round() {
        return Resolve::None;
    }
    if lz <= 28 {
        return Resolve::Managed(Target::solid(quay as f64));
    }
    Resolve::None
}

/// A landmark's ground: the airport flat inside a 24 inset with a smoothstep ring to
/// the city; the bridges on the street grade with their water cuts; the others a
/// flat pad at `base_y` with an 8-block apron inside the reservation.
fn landmark(plan: &CityPlan, l: &LandmarkReservation, x: i32, z: i32, dx: i32, dz: i32) -> Target {
    let e = l.plot.edge_distance(x, z);
    let base = l.base_y as f64;
    match l.kind {
        Landmark::Airport => {
            if e >= 24 {
                Target::solid(base)
            } else {
                Target::solid(lerp(grid(plan, dx, dz), base, smoothstep((e + 1) as f64 / 25.0)).round())
            }
        }
        Landmark::SuspensionBridge | Landmark::AirportBridge => {
            let (lx, lz) = l.frame.to_local(x, z);
            super::reservations::water_cut(plan, l.kind, lx, lz).unwrap_or_else(|| Target::solid(grid(plan, dx, dz)))
        }
        _ => {
            if e >= 8 {
                Target::solid(base)
            } else {
                Target::solid(lerp(grid(plan, dx, dz), base, (e + 1) as f64 / 9.0).round())
            }
        }
    }
}

/// A water-cut target (used by `reservations`).
pub fn water_target(bed: f64) -> Target {
    Target { y: bed, weight: 1.0, mode: Mode::Water, fade: None }
}

/// A plain made-ground target (used by `reservations`).
pub fn solid_target(y: f64) -> Target {
    Target::solid(y)
}

/// `CityPlan::floor`: the density reshape at (x, z).
pub fn floor(plan: &CityPlan, world: &World, x: i32, z: i32) -> Option<CityFloor> {
    // The maritime district grades itself: quays, piers and open water are the
    // coast writer's layout (`sites::coast::floor`).
    if plan.data.coast_box.is_some_and(|b| b.contains(x, z)) && crate::city::sites::coast::in_footprint(plan, x, z) {
        return crate::city::sites::coast::floor(plan, x, z, Natural::of(world, x, z)).filter(|f| f.weight > 0.0);
    }
    match resolve(plan, x, z) {
        Resolve::None => None,
        Resolve::Fade { y, d, weight } => Some(CityFloor {
            y: y.floor() + 1.0,
            weight,
            keep_water: true,
            dry_only: false,
            tolerance: None,
            fade: Some(d),
            flood: false,
        }),
        Resolve::Managed(t) => {
            let mut f = CityFloor::solid(t.y.floor() + 1.0);
            f.weight = t.weight;
            match t.mode {
                Mode::Solid => f.keep_water = t.weight < 1.0,
                Mode::DryOnly => {
                    f.keep_water = true;
                    f.dry_only = true;
                }
                Mode::Soft => {
                    f.keep_water = true;
                    f.tolerance = Some(2.5);
                    f.fade = t.fade;
                }
                Mode::Water => {
                    f.keep_water = true;
                    f.flood = true;
                }
            }
            Some(f)
        }
    }
}

/// `CityPlan::grade`: the planned surface where the city manages the column.
pub fn grade(plan: &CityPlan, x: i32, z: i32) -> Option<f64> {
    match resolve(plan, x, z) {
        Resolve::Managed(t) => Some(t.y),
        _ => None,
    }
}

/// The grade a writer sees (`ColumnCtx::grade`, `half`): the plan's where the city
/// fully owns the ground, else the ground actually there after the reshape.
pub fn column_grade(plan: &CityPlan, world: &World, x: i32, z: i32, natural: Natural) -> (i32, bool) {
    let split = |g: f64| {
        let doubled = (g * 2.0).round() as i64;
        (doubled.div_euclid(2) as i32, doubled.rem_euclid(2) == 1)
    };
    match resolve(plan, x, z) {
        Resolve::Managed(t) if t.weight >= 1.0 && matches!(t.mode, Mode::Solid | Mode::Water) => split(t.y),
        Resolve::Managed(t) if t.weight >= 1.0 && t.mode == Mode::DryOnly && !natural.wet() => split(t.y),
        // Fringe decks over water: the deck stands at the road's grade.
        Resolve::Managed(t) if t.mode == Mode::DryOnly && natural.wet() => split(t.y),
        Resolve::None => (natural.ground, false),
        _ => (floor_top(&world.sample(x as f64, z as f64)) - 1, false),
    }
}
