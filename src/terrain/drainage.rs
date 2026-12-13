//! Rivers, lakes, deltas and gullies, carved into the macro geography.
//!
//! Design kept from GoudaTry's Wild Overworld hydrology:
//! - A jittered node on every 1,024-block cell. Each land node drains to its
//!   steepest lower neighbour (one diagonal per grid square, so edges never
//!   cross). Strict descent keeps the graph acyclic.
//! - A node with no lower neighbour is a closed basin. It may breach a low
//!   saddle (at most 32 blocks) to a node at least 20 blocks lower: a spill
//!   lake with an outlet. Otherwise it stays an endorheic lake.
//! - Upstream area is counted exactly, so every visible tributary continues
//!   downstream and river width grows with its catchment.
//! - Each reach is a 24-piece meandering polyline whose sinuosity grows with
//!   river size, ends exactly at the coastline, and carves a valley: incised
//!   in the headwaters, broad floodplains with two terraces downstream.
//! - Big rivers split into 2 or 4 estuary arms with sandy bars between them.
//! - Steep upland headwaters get dry side gullies (incision only, no water).
//! - A narrow riparian band follows the banks.
//! - Steep humid upland reaches step down in waterfalls and cascades (Java
//!   `EpicWaterFeatures` with its `CLOUD_UPLAND` habitat and the
//!   `DrainageModel` waterfall stages; see [`Falls`]).
//! - No water stands in a volcano's caldera: that is the lava lake's place.
//!
//! Everything is a pure function of the seed. Results are memoised in
//! thread-safe tables; eviction never changes an answer.

use std::f64::consts::PI;
use std::sync::Arc;

use super::climate::Climate;
use super::geography::{yf, Column, Geography, SEA_LEVEL};
use super::memo::Memo;
use super::fmath::Portable;
use super::noise::{lattice, salt, smooth};

/// Size of one drainage cell in blocks.
pub const SPACING: i32 = 1024;
/// Catchment area (in cells) from which a basin holds a lake.
const LAKE_AREA: u32 = 3;
/// Segments per river reach.
const PIECES: usize = 24;
/// Segments per gully or estuary arm.
const SHORT: usize = 8;

type Key = (i32, i32);

/// The hydrology of one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Carved ground height.
    pub floor_y: f64,
    /// Water surface, or `None` when the column is dry.
    pub water_y: Option<f64>,
    /// 0 at a river's edge, 1 at its centre line (1 throughout a lake).
    pub river: f64,
    pub lake: bool,
    /// 0..1 sand and silt on floodplains and delta bars.
    pub sediment: f64,
    pub delta: bool,
    /// 0..1 wet bank vegetation band.
    pub riparian: f64,
    /// 0..1 strength of a dry gully cut.
    pub ravine: f64,
    /// Inside a waterfall curtain (the 2.5 blocks just past a lip, where the
    /// water is held at the upper pool's level over the lower pool's bed): the
    /// lowest block Y of falling water. Water blocks at or above it should be
    /// falling water (`minecraft:water[level=8]`), as Java placed them; below
    /// it, still water. `None` everywhere else.
    pub falling_from: Option<i32>,
}

/// How far a dry column is from the nearest river (3+ wide) or lake edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bank {
    pub gap: f64,
    pub water_y: f64,
}

/// A node's position and uncarved height.
#[derive(Clone, Copy, Debug)]
struct Site {
    x: f64,
    z: f64,
    height: f64,
    ocean: bool,
}

/// Where a node drains.
#[derive(Clone, Copy, Debug)]
struct Route {
    site: Site,
    downstream: Option<Key>,
    /// The outlet breaches a saddle out of a closed basin.
    spill: bool,
    spill_crest: f64,
}

/// A node's catchment size and water level.
#[derive(Clone, Copy, Debug)]
struct Resolved {
    route: Route,
    area: u32,
    water: f64,
}

#[derive(Clone, Debug)]
struct Reach {
    x: [f64; PIECES + 1],
    z: [f64; PIECES + 1],
    water0: f64,
    water1: f64,
    width0: f64,
    width1: f64,
    /// Waterfalls and cascades on a steep humid upland reach.
    falls: Option<Falls>,
}

/// The habitat where reaches get falls (Java `EpicWaterFeatures.CLOUD_UPLAND`):
/// moisture, source height (absolute: old Y 550), total drop and mean grade.
const FALLS_HUMIDITY: f64 = 0.62;
const FALLS_SOURCE: f64 = yf(550.0);
const FALLS_DROP: f64 = 24.0;
const FALLS_GRADE: f64 = 0.035;
/// The riparian band grows only below this (absolute: old Y 680).
const RIPARIAN_BELOW: f64 = yf(680.0);
/// Side gullies join thin upland streams whose node stands above this (old
/// Y 345), and need their head above this (old Y 355).
const GULLY_SOURCE: f64 = yf(345.0);
const GULLY_HEAD: f64 = yf(355.0);
/// At most this many lips on one reach.
const MAX_STEPS: usize = 7;
/// A step at least this tall is a waterfall; smaller ones are cascades.
pub const WATERFALL_DROP: f64 = 12.0;

/// One rock lip: where it is along the reach (0..1) and how far the water drops.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    along: f64,
    drop: f64,
}

/// A reach's water stages with its lips (Java `EpicWaterFeatures.Plan`). 72% of
/// the descent goes over the lips, the main fall on the steepest real break of
/// the uncarved ground and short cascades (at most 9) on lesser breaks; the
/// rest stays continuous stream grade, so both junction levels stay exact.
#[derive(Clone, Copy, Debug)]
struct Falls {
    source: f64,
    receiver: f64,
    length: f64,
    steps: [Step; MAX_STEPS],
    count: usize,
    /// Sum of the step drops.
    drops: f64,
}

/// The water and bed stages of one cross-section of a reach with falls.
#[derive(Clone, Copy, Debug)]
struct Section {
    bed: f64,
    water: f64,
    falling_from: Option<i32>,
}

impl Falls {
    fn steps(&self) -> &[Step] {
        &self.steps[..self.count]
    }

    /// The stepped bed (and still-water) stage at `t` along the reach.
    fn stage(&self, t: f64) -> f64 {
        let t = clamp01(t);
        let mut y = self.source - (self.source - self.receiver - self.drops) * t;
        for step in self.steps() {
            if t >= step.along {
                y -= step.drop;
            }
        }
        y
    }

    /// The bank stage: dry shoulders round the steps out laterally while the
    /// wet lip stays sharp.
    fn bank_stage(&self, t: f64, distance: f64, width: f64) -> f64 {
        let lateral = smooth(clamp01((distance - width) / (width * 2.0 + 12.0).max(12.0)));
        if lateral == 0.0 {
            return self.stage(t);
        }
        let mut rounded = self.source - (self.source - self.receiver - self.drops) * t;
        for step in self.steps() {
            let run = (96.0_f64).min(24.0 + step.drop.sqrt() * 5.0) / self.length;
            // Rounding stays inside the reach; junction levels remain exact.
            let run = run.min(step.along.min(1.0 - step.along) * 1.8);
            rounded -= step.drop * smooth(clamp01((t - step.along) / run + 0.5));
        }
        self.stage(t) * (1.0 - lateral) + rounded * lateral
    }

    /// 0..1 plunge-pool bulge just downstream of a lip.
    fn pool(&self, t: f64) -> f64 {
        let mut influence: f64 = 0.0;
        for step in self.steps() {
            let run = (t - step.along) * self.length - 2.5;
            let span = (40.0_f64).min(14.0 + step.drop.sqrt() * 1.8);
            if run <= 0.0 || run >= span {
                continue;
            }
            let bulge = (PI * run / span).psin();
            influence = influence.max(bulge * bulge);
        }
        influence
    }

    fn pool_width(&self, t: f64, width: f64) -> f64 {
        width * (1.0 + 0.42 * self.pool(t))
    }

    fn pool_depth(&self, t: f64, depth: f64) -> f64 {
        depth + 5.0 * self.pool(t)
    }

    /// A 2.5-block curtain just below each lip holds the upper water over the
    /// lower bed, joining the run above to the pool below with falling water.
    fn section(&self, t: f64) -> Section {
        let bed = self.stage(t);
        let mut water = bed;
        let run = 2.5 / self.length;
        for step in self.steps() {
            if t >= step.along && t < step.along + run {
                // The stage just above this lip.
                water = water.max(self.stage(step.along) + step.drop);
            }
        }
        let falling_from = (water - bed > 1.0).then(|| bed.floor() as i32 + 1);
        Section { bed, water, falling_from }
    }

    /// Plan the lips of a reach (Java `EpicWaterFeatures.plan`), or `None`
    /// when it is not a steep humid upland reach or its ground has no real
    /// break to anchor a lip on.
    fn plan(humidity: f64, source_height: f64, source: f64, receiver: f64, x: &[f64; PIECES + 1], z: &[f64; PIECES + 1], natural: &[f64; PIECES + 1]) -> Option<Falls> {
        let mut length = 0.0;
        for i in 1..=PIECES {
            length += (x[i] - x[i - 1]).phypot(z[i] - z[i - 1]);
        }
        let drop = source - receiver;
        if humidity < FALLS_HUMIDITY || source_height < FALLS_SOURCE || drop < FALLS_DROP || drop / length.max(1.0) < FALLS_GRADE {
            return None;
        }
        // Lips only on the steepest real downstream breaks of the ground,
        // never on a flat or uphill piece.
        let fall = |i: usize| natural[i] - natural[i + 1];
        let mut candidates: Vec<usize> = (2..PIECES - 2)
            .filter(|&i| fall(i) >= (3.0_f64).max((x[i + 1] - x[i]).phypot(z[i + 1] - z[i]) * 0.035))
            .collect();
        candidates.sort_by(|&a, &b| fall(b).total_cmp(&fall(a)).then(a.cmp(&b)));
        let wanted = ((drop / 70.0).ceil() as usize).clamp(2, MAX_STEPS);
        let mut chosen: Vec<usize> = Vec::with_capacity(wanted);
        for i in candidates {
            if chosen.iter().any(|&j| i.abs_diff(j) < 2) {
                continue;
            }
            chosen.push(i);
            if chosen.len() >= wanted {
                break;
            }
        }
        // The first chosen is the steepest (ties to the upstream one).
        let &primary = chosen.first()?;
        chosen.sort_unstable();
        let n = chosen.len();
        let cascade = if n == 1 { 0.0 } else { (9.0_f64).min(drop * 0.18 / (n - 1) as f64) };
        let mut steps = [Step::default(); MAX_STEPS];
        let mut drops = 0.0;
        for (k, &i) in chosen.iter().enumerate() {
            let d = if i == primary { drop * 0.72 - cascade * (n - 1) as f64 } else { cascade };
            steps[k] = Step { along: (i as f64 + 0.5) / PIECES as f64, drop: d };
            drops += d;
        }
        Some(Falls { source, receiver, length, steps, count: n, drops })
    }
}

#[derive(Clone, Debug)]
struct Fan {
    x: [f64; SHORT + 1],
    z: [f64; SHORT + 1],
    water0: f64,
    water1: f64,
    width: f64,
    bounds: [f64; 4],
}

#[derive(Clone, Debug)]
struct Gully {
    x: [f64; SHORT + 1],
    z: [f64; SHORT + 1],
    width: f64,
    cut: f64,
    bounds: [f64; 4],
}

#[derive(Clone, Copy, Debug)]
struct Pool {
    x: f64,
    z: f64,
    water: f64,
    radius: f64,
    stretch_x: f64,
    stretch_z: f64,
    cos: f64,
    sin: f64,
    phase: f64,
}

impl Pool {
    /// Distance from the centre in "radius units" along a lobed outline.
    fn distance(&self, x: f64, z: f64) -> f64 {
        let (dx, dz) = (x - self.x, z - self.z);
        let rx = (dx * self.cos + dz * self.sin) / self.stretch_x;
        let rz = (-dx * self.sin + dz * self.cos) / self.stretch_z;
        let angle = rz.patan2(rx);
        let outline = 1.0 + 0.09 * (3.0 * angle + self.phase).psin() + 0.04 * (5.0 * angle - self.phase).psin();
        rx.phypot(rz) / outline
    }
}

/// Everything that can touch one drainage cell.
#[derive(Debug, Default)]
struct Cell {
    reaches: Vec<Reach>,
    pools: Vec<Pool>,
    fans: Vec<Fan>,
    gullies: Vec<Gully>,
}

pub struct Drainage {
    geo: Geography,
    climate: Climate,
    salt: u64,
    routes: Memo<Key, Route>,
    resolved: Memo<Key, Resolved>,
    cells: Memo<Key, Arc<Cell>>,
}

impl Drainage {
    pub fn new(seed: u64, geo: Geography) -> Self {
        Self {
            geo,
            climate: Climate::new(seed),
            salt: salt(seed, 0x4452_4149_4E41_4745), // "DRAINAGE"
            routes: Memo::new(1 << 17),
            resolved: Memo::new(1 << 17),
            cells: Memo::new(512),
        }
    }

    /// Hydrology of the land column at (x, z) whose uncarved height is `natural_y`.
    pub fn shape(&self, x: f64, z: f64, natural_y: f64) -> Shape {
        let cell = self.cell_at(x, z);
        let mut out = Shape {
            floor_y: natural_y,
            water_y: None,
            river: 0.0,
            lake: false,
            sediment: 0.0,
            delta: false,
            riparian: 0.0,
            ravine: 0.0,
            falling_from: None,
        };
        let lower_water = |out: &mut Shape, level: f64, falling_from: Option<i32>| {
            if out.water_y.is_none_or(|w| level < w) {
                out.water_y = Some(level);
                out.falling_from = falling_from;
            }
        };

        for reach in &cell.reaches {
            let (d2, along, segment) = nearest(&reach.x, &reach.z, x, z);
            let mut width = lerp(reach.width0, reach.width1, along);
            if let Some(falls) = &reach.falls {
                width = falls.pool_width(along, width);
            }
            // Steep narrow headwaters keep close valley walls; broad lowland
            // reaches open into floodplains.
            let mut valley = if reach.width0 < 5.0 {
                13.0 + width * 4.4
            } else {
                65.0 + width * (4.2 + (width * 0.08).min(3.1))
            };
            // Slightly asymmetric banks, fixed per side of the reach.
            let cross = (reach.x[segment + 1] - reach.x[segment]) * (z - reach.z[segment])
                - (reach.z[segment + 1] - reach.z[segment]) * (x - reach.x[segment]);
            valley *= if cross >= 0.0 { 1.12 } else { 0.89 };
            if d2 >= valley * valley {
                continue;
            }
            let distance = d2.sqrt();
            let mut level = lerp(reach.water0, reach.water1, along);
            let mut depth = if reach.width0 < 5.0 { 1.6 + width * 0.08 } else { 3.0 + width * 0.12 };
            let mut bank_stage = level;
            let mut falling_from = None;
            if let Some(falls) = &reach.falls {
                let section = falls.section(along);
                level = section.water;
                falling_from = section.falling_from;
                // Plunge pools widen and deepen just below each lip.
                depth = falls.pool_depth(along, depth);
                bank_stage = falls.bank_stage(along, distance, width);
            }
            let mut target = profile(natural_y, bank_stage, depth, width, valley, distance);

            // Riparian ecotone between water and dry bank.
            if distance > width + 2.0
                && distance < width + 32.0
                && natural_y > SEA_LEVEL as f64 + 20.0
                && natural_y < RIPARIAN_BELOW
            {
                let proximity = smooth(clamp01((distance - width - 2.0) / 5.0))
                    * (1.0 - smooth(clamp01((distance - width - 17.0) / 15.0)));
                let patches = 0.78 + 0.22 * (x / 21.0 + z / 37.0).psin() * (z / 19.0 - x / 45.0).pcos();
                out.riparian = out.riparian.max(proximity * patches);
            }

            // Two low terraces in mature, gently graded valleys (at most 18 blocks deep).
            let run = (reach.x[PIECES] - reach.x[0]).phypot(reach.z[PIECES] - reach.z[0]);
            let grade = (reach.water0 - reach.water1).abs() / run.max(1.0);
            let maturity = smooth(clamp01((width - 9.0) / 15.0)) * smooth(clamp01((0.023 - grade) / 0.020));
            if maturity > 0.001 && distance > width * 1.2 {
                let f = distance / valley;
                let bench_y = if f < 0.57 { level + 4.0 } else { level + 10.0 };
                let fade = smooth(clamp01((f - 0.78) / 0.22));
                let bench = (natural_y - 18.0).max(lerp(bench_y, natural_y, fade));
                let terraced = lerp(natural_y, natural_y.min(bench), maturity * 0.77);
                target = target.min(terraced);
                if target < natural_y - 0.55 {
                    out.sediment = out
                        .sediment
                        .max(maturity * smooth(clamp01((valley - distance) / (valley - width).max(1.0))));
                }
            }

            out.floor_y = out.floor_y.min(target);
            if distance < width && target < level.floor() {
                lower_water(&mut out, level, falling_from);
                out.river = out.river.max(1.0 - distance / width);
            }
        }

        // Dry side gullies: incision only, vanishing at both ends.
        for gully in &cell.gullies {
            if !inside(&gully.bounds, x, z, 31.0) {
                continue;
            }
            let (d2, along, _) = nearest(&gully.x, &gully.z, x, z);
            let distance = d2.sqrt();
            let width = gully.width * (0.7 + 0.3 * along);
            if distance >= width * 2.1 {
                continue;
            }
            let lateral = 1.0 - smooth(clamp01((distance - width * 0.3) / (width * 1.8)));
            let cut = gully.cut * (PI * along).psin() * lateral;
            if cut > 0.01 {
                out.floor_y = out.floor_y.min(natural_y - cut);
                out.ravine = out.ravine.max(clamp01(cut / 12.0));
            }
        }

        // Estuary arms and the sandy bars between them (land columns only).
        for fan in &cell.fans {
            let (d2, along, _) = nearest(&fan.x, &fan.z, x, z);
            let channel = fan.width * (1.0 + 0.43 * along);
            let valley = channel * 4.2 + 35.0;
            if d2 >= valley * valley {
                continue;
            }
            let distance = d2.sqrt();
            let level = lerp(fan.water0, fan.water1, along);
            let target = profile(natural_y, level, 2.8, channel, valley, distance);
            out.floor_y = out.floor_y.min(target);
            if distance < channel && target < level.floor() {
                lower_water(&mut out, level, None);
                out.river = out.river.max(1.0 - distance / channel);
            }
            if natural_y < SEA_LEVEL as f64 + 68.0 && distance > channel * 1.2 {
                let bars = 0.82 + 0.18 * (x / 51.0 + z / 97.0).psin() * (z / 47.0 - x / 89.0).psin();
                out.sediment = out
                    .sediment
                    .max(0.96 * bars * smooth(clamp01((valley - distance) / (valley - channel).max(1.0))));
                out.delta = true;
            }
        }

        for pool in &cell.pools {
            let distance = pool.distance(x, z);
            let valley = pool.radius + 90.0;
            if distance >= valley {
                continue;
            }
            let target = profile(natural_y, pool.water, 6.0, pool.radius, valley, distance);
            out.floor_y = out.floor_y.min(target);
            if distance < pool.radius && target < pool.water.floor() {
                lower_water(&mut out, pool.water, None);
                out.river = 1.0;
                out.lake = true;
            }
        }

        // A caldera holds the lava lake, never water.
        if out.water_y.is_some() && self.geo.volcanoes.at(x, z).is_some_and(|v| v.caldera) {
            out.water_y = None;
            out.falling_from = None;
            out.river = 0.0;
            out.lake = false;
        }
        out
    }

    /// How far a dry column is past the nearest river (3+ wide) or lake edge,
    /// if within `band` blocks. Drives shore materials.
    pub fn bank(&self, x: f64, z: f64, band: f64) -> Option<Bank> {
        let cell = self.cell_at(x, z);
        let mut best: Option<Bank> = None;
        let mut offer = |gap: f64, water_y: f64| {
            if gap >= 0.0 && gap < band && best.is_none_or(|b| gap < b.gap) {
                best = Some(Bank { gap, water_y });
            }
        };
        for pool in &cell.pools {
            offer(pool.distance(x, z) - pool.radius, pool.water);
        }
        for reach in &cell.reaches {
            let widest = reach.width0.max(reach.width1);
            if widest < 3.0 {
                continue;
            }
            let (d2, along, _) = nearest(&reach.x, &reach.z, x, z);
            let mut width = lerp(reach.width0, reach.width1, along);
            let mut level = lerp(reach.water0, reach.water1, along);
            if let Some(falls) = &reach.falls {
                width = falls.pool_width(along, width);
                level = falls.section(along).water;
            }
            offer(d2.sqrt() - width, level);
        }
        best
    }

    fn cell_at(&self, x: f64, z: f64) -> Arc<Cell> {
        let key = ((x / SPACING as f64).floor() as i32, (z / SPACING as f64).floor() as i32);
        self.cells.get_or_compute(key, || Arc::new(self.build_cell(key)))
    }

    /// Collect every reach, lake, arm and gully from the 5x5 nodes around a
    /// cell that can reach into it.
    fn build_cell(&self, (gx, gz): Key) -> Cell {
        let mut cell = Cell::default();
        for dz in -2..=2 {
            for dx in -2..=2 {
                let key = (gx + dx, gz + dz);
                let n = self.resolve(key);
                if n.route.site.ocean || n.area < 2 {
                    continue;
                }
                let site = n.route.site;
                if n.area >= LAKE_AREA && (n.route.downstream.is_none() || n.route.spill) {
                    let radius = pool_radius(n.area);
                    if intersects(gx, gz, [site.x, site.z, site.x, site.z], (radius + 90.0) * 1.7) {
                        let angle = PI * self.random(key, 0xACB151);
                        cell.pools.push(Pool {
                            x: site.x,
                            z: site.z,
                            water: n.water,
                            radius,
                            stretch_x: 1.0 + 0.4 * self.random(key, 0xFBA321).abs(),
                            stretch_z: 0.7 + 0.25 * self.random(key, 0x81B729).abs(),
                            cos: angle.pcos(),
                            sin: angle.psin(),
                            phase: angle * 2.0,
                        });
                    }
                }
                let Some(down_key) = n.route.downstream else { continue };
                let d = self.resolve(down_key);
                // A thin stream never flows uphill into its receiver.
                if n.area == 2 && n.water < d.water - 1e-6 {
                    continue;
                }
                let reach = self.reach(key, &n, &d);
                let dsite = d.route.site;
                let bounds = [site.x.min(dsite.x), site.z.min(dsite.z), site.x.max(dsite.x), site.z.max(dsite.z)];
                if n.area == 2 && !dsite.ocean && site.height > GULLY_SOURCE {
                    for side in [-1, 1] {
                        if let Some(g) = self.gully(&reach, key, side) {
                            if intersects(gx, gz, g.bounds, 34.0) {
                                cell.gullies.push(g);
                            }
                        }
                    }
                }
                if dsite.ocean && n.area >= 5 {
                    let arms: &[i32] = if n.area >= 14 { &[-2, -1, 1, 2] } else { &[-1, 1] };
                    for &arm in arms {
                        let f = fan(&reach, arm);
                        if intersects(gx, gz, f.bounds, f.width * 6.0 + 35.0) {
                            cell.fans.push(f);
                        }
                    }
                }
                if intersects(gx, gz, bounds, 650.0) {
                    cell.reaches.push(reach);
                }
            }
        }
        cell
    }

    /// Deterministic per-node random in [-1, 1).
    fn random(&self, (gx, gz): Key, salt: u64) -> f64 {
        lattice(self.salt ^ salt, gx as i64, gz as i64)
    }

    fn base(&self, x: f64, z: f64) -> Column {
        self.geo.column(x, z)
    }

    fn site(&self, key: Key) -> Site {
        let x = (key.0 as f64 + 0.5 + 0.24 * self.random(key, 0x318AF1)) * SPACING as f64;
        let z = (key.1 as f64 + 0.5 + 0.24 * self.random(key, 0xA27E93)) * SPACING as f64;
        let c = self.base(x, z);
        Site { x, z, height: c.surface_y, ocean: c.ocean }
    }

    /// Where a node drains: steepest lower neighbour, else a spillway, else nowhere.
    fn route(&self, key: Key) -> Route {
        self.routes.get_or_compute(key, || {
            let site = self.site(key);
            let mut route = Route { site, downstream: None, spill: false, spill_crest: f64::NAN };
            if site.ocean {
                return route;
            }
            let mut best = 0.0;
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    // One diagonal per grid square, so graph edges never cross.
                    if dx != 0 && dz != 0 {
                        let corner = (key.0.min(key.0 + dx), key.1.min(key.1 + dz));
                        let diagonal = self.random(corner, 0x198FC3) > 0.0;
                        if diagonal != (dx == dz) {
                            continue;
                        }
                    }
                    let other = (key.0 + dx, key.1 + dz);
                    let c = self.site(other);
                    let score = (site.height - c.height) / (site.x - c.x).phypot(site.z - c.z);
                    if score > best {
                        best = score;
                        route.downstream = Some(other);
                    }
                }
            }
            if route.downstream.is_none() {
                self.spillway(key, &mut route);
            }
            route
        })
    }

    /// Breach a low saddle out of a closed basin, when one exists.
    fn spillway(&self, key: Key, route: &mut Route) {
        // Many small sinks stay genuinely closed lakes.
        if self.random(key, 0xE21A031) < -0.25 {
            return;
        }
        let site = route.site;
        let mut best = f64::INFINITY;
        for dz in -2..=2_i32 {
            for dx in -2..=2_i32 {
                if dx.abs().max(dz.abs()) != 2 {
                    continue;
                }
                let other = (key.0 + dx, key.1 + dz);
                let c = self.site(other);
                if !c.ocean && c.height > site.height - 20.0 {
                    continue;
                }
                if c.ocean && site.height < SEA_LEVEL as f64 + 20.0 {
                    continue;
                }
                let mut crest = site.height.max(c.height);
                let (vx, vz) = (c.x - site.x, c.z - site.z);
                for i in 1..16 {
                    let t = i as f64 / 16.0;
                    let lateral = self.bend(key, 0, true, t);
                    let s = self.base(site.x + vx * t - vz * lateral, site.z + vz * t + vx * lateral);
                    if !s.ocean {
                        crest = crest.max(s.surface_y);
                    }
                }
                let breach = crest - site.height;
                if breach > 32.0 {
                    continue;
                }
                let score = breach + 0.002 * vx.phypot(vz) + 0.0001 * self.random(other, 0x2B111).abs();
                if score < best {
                    best = score;
                    route.downstream = Some(other);
                    route.spill = true;
                    route.spill_crest = crest;
                }
            }
        }
    }

    /// Nodes in the 5x5 neighbourhood that drain into `key`.
    fn upstream(&self, key: Key) -> impl Iterator<Item = Key> + '_ {
        (-2..=2).flat_map(move |dz| (-2..=2).map(move |dx| (key.0 + dx, key.1 + dz))).filter(move |&u| {
            u != key && self.route(u).downstream == Some(key)
        })
    }

    /// Catchment area and water level, resolved iteratively upstream-first
    /// (no deep recursion on small worker stacks).
    fn resolve(&self, key: Key) -> Resolved {
        if let Some(r) = self.resolved.get(key) {
            return r;
        }
        let mut done: std::collections::HashMap<Key, Resolved> = std::collections::HashMap::new();
        let lookup = |done: &std::collections::HashMap<Key, Resolved>, k: Key| {
            done.get(&k).copied().or_else(|| self.resolved.get(k))
        };
        let mut stack = vec![(key, false)];
        while let Some((k, expanded)) = stack.pop() {
            if lookup(&done, k).is_some() {
                continue;
            }
            let route = self.route(k);
            if route.site.ocean {
                let r = Resolved { route, area: 0, water: SEA_LEVEL as f64 };
                done.insert(k, r);
                self.resolved.insert(k, r);
                continue;
            }
            let ups: Vec<Key> = self.upstream(k).collect();
            if !expanded {
                stack.push((k, true));
                for u in ups {
                    if lookup(&done, u).is_none() {
                        stack.push((u, false));
                    }
                }
                continue;
            }
            let mut area: u32 = 1;
            let mut incoming = f64::INFINITY;
            for u in ups {
                let r = lookup(&done, u).expect("upstream resolved first");
                area = (area + r.area).min(1_000_000);
                if r.area >= LAKE_AREA {
                    incoming = incoming.min(r.water);
                }
            }
            let water = self.level(k, &route, area).min(incoming).max(SEA_LEVEL as f64);
            let r = Resolved { route, area, water };
            done.insert(k, r);
            self.resolved.insert(k, r);
        }
        lookup(&done, key).expect("resolved")
    }

    /// The water level a node can hold before its own valley overflows.
    fn level(&self, key: Key, route: &Route, area: u32) -> f64 {
        let site = route.site;
        let mut level = if route.spill { (site.height - 4.0).min(route.spill_crest - 2.0) } else { site.height - 8.0 };
        match route.downstream {
            Some(down) if area >= 2 && !route.spill => {
                let (x, z) = self.reach_line(key, route, area, down);
                for i in 0..=PIECES {
                    let s = self.base(x[i], z[i]);
                    if !s.ocean {
                        level = level.min(s.surface_y - 8.0);
                    }
                }
            }
            _ if area >= LAKE_AREA => {
                let radius = pool_radius(area) * 1.7 + 24.0;
                for i in 0..24 {
                    let a = i as f64 * PI / 12.0;
                    level = level.min(self.base(site.x + radius * a.pcos(), site.z + radius * a.psin()).surface_y - 8.0);
                }
            }
            _ => {}
        }
        level
    }

    /// Meander offset, as a fraction of the reach length, at `t` along it.
    /// Bigger rivers swing wider; spillways run straight-ish.
    fn bend(&self, key: Key, area: u32, spill: bool, t: f64) -> f64 {
        let size = if spill { 0.0 } else { (area as f64 / 14.0).min(1.0) };
        let envelope = (PI * t).psin();
        let slow = 0.055 * self.random(key, 0x82AE1F) * envelope;
        let phase = PI * self.random(key, 0x738CF0);
        let wide = (0.018 + 0.017 * size) * envelope * (3.0 * PI * t + phase).psin();
        let micro = (0.006 + 0.007 * size) * envelope * (5.0 * PI * t - phase * 1.7).psin();
        slow + wide + micro
    }

    /// The reach's centre line, ending exactly at the coast when it meets the sea.
    fn reach_line(&self, key: Key, route: &Route, area: u32, down: Key) -> ([f64; PIECES + 1], [f64; PIECES + 1]) {
        let a = route.site;
        let b = self.route(down).site;
        let (vx, vz) = (b.x - a.x, b.z - a.z);
        let at = |t: f64| {
            let w = self.bend(key, area, route.spill, t);
            (a.x + vx * t - vz * w, a.z + vz * t + vx * w)
        };
        let mut end = 1.0;
        if b.ocean {
            for i in 1..=64 {
                let t = i as f64 / 64.0;
                let (px, pz) = at(t);
                if self.base(px, pz).ocean {
                    let (mut lo, mut hi) = ((i - 1) as f64 / 64.0, t);
                    for _ in 0..16 {
                        let mid = 0.5 * (lo + hi);
                        let (mx, mz) = at(mid);
                        if self.base(mx, mz).ocean { hi = mid } else { lo = mid }
                    }
                    end = hi;
                    break;
                }
            }
        }
        let mut x = [0.0; PIECES + 1];
        let mut z = [0.0; PIECES + 1];
        for i in 0..=PIECES {
            (x[i], z[i]) = at(end * i as f64 / PIECES as f64);
        }
        (x, z)
    }

    fn reach(&self, key: Key, n: &Resolved, d: &Resolved) -> Reach {
        let down = n.route.downstream.expect("a reach needs a downstream node");
        let (x, z) = self.reach_line(key, &n.route, n.area, down);
        let source = if n.area == 2 { 3.7 } else { river_width(n.area) };
        let sink = if d.route.site.ocean {
            source
        } else if d.area <= 2 {
            4.2
        } else {
            river_width(d.area)
        };
        let site = n.route.site;
        // Cheap gates first; the habitat's moisture and the ground along the
        // reach are read only for steep high reaches.
        let falls = if !d.route.site.ocean && n.water - d.water >= FALLS_DROP && site.height >= FALLS_SOURCE {
            let humidity = self.climate.moisture(site.x, site.z);
            if humidity >= FALLS_HUMIDITY {
                let mut natural = [0.0; PIECES + 1];
                for i in 0..=PIECES {
                    natural[i] = self.base(x[i], z[i]).surface_y;
                }
                Falls::plan(humidity, site.height, n.water, d.water, &x, &z, &natural)
            } else {
                None
            }
        } else {
            None
        };
        Reach {
            x,
            z,
            water0: n.water,
            water1: if d.route.site.ocean { SEA_LEVEL as f64 } else { d.water },
            width0: source,
            width1: sink,
            falls,
        }
    }

    /// A short dry ravine projected uphill from a steep headwater, if the
    /// ground there stands at least 45 blocks above the channel.
    fn gully(&self, river: &Reach, key: Key, side: i32) -> Option<Gully> {
        let attach = if side < 0 { 8 } else { 16 };
        let (cx, cz) = (river.x[attach], river.z[attach]);
        let dx = river.x[attach + 2] - river.x[attach - 2];
        let dz = river.z[attach + 2] - river.z[attach - 2];
        let len = dx.phypot(dz).max(1.0);
        let s = side as f64;
        let (nx, nz) = (s * dz / len, -s * dx / len);
        let side_salt = side as i64 as u64;
        let reach = 148.0 + 56.0 * self.random(key, 0x711BE2_u64.wrapping_add(side_salt)).abs();
        let (hx, hz) = (cx + nx * reach, cz + nz * reach);
        let upper = self.base(hx, hz);
        let lower = self.base(cx, cz);
        let rise = upper.surface_y - lower.surface_y;
        if upper.ocean || lower.ocean || upper.surface_y < GULLY_HEAD || rise < 45.0 {
            return None;
        }
        let cut = (5.0 + 0.065 * rise).min(17.0);
        let width = 9.0 + 5.0 * self.random(key, 0xA1132B_u64.wrapping_add(side_salt)).abs();
        let wiggle_amp = 12.0 * self.random(key, 0xB27CF1_u64.wrapping_add(side_salt));
        let mut x = [0.0; SHORT + 1];
        let mut z = [0.0; SHORT + 1];
        for k in 0..=SHORT {
            let t = k as f64 / SHORT as f64;
            let wiggle = wiggle_amp * (PI * t).psin() * (3.0 * PI * t).psin();
            x[k] = hx + (cx - hx) * t + dx / len * wiggle;
            z[k] = hz + (cz - hz) * t + dz / len * wiggle;
        }
        Some(Gully { bounds: bounds(&x, &z), x, z, width, cut })
    }
}

/// An estuary arm splitting off the last third of a reach that meets the sea.
fn fan(main: &Reach, side: i32) -> Fan {
    let base = PIECES - SHORT;
    let vx = main.x[PIECES] - main.x[base];
    let vz = main.z[PIECES] - main.z[base];
    let length = vx.phypot(vz).max(1.0);
    let magnitude = (22.0 + 1.6 * main.width1).min(76.0);
    let s = side as f64;
    let mut x = [0.0; SHORT + 1];
    let mut z = [0.0; SHORT + 1];
    for i in 0..=SHORT {
        let t = i as f64 / SHORT as f64;
        let offset = s * magnitude * t * t + s * magnitude * 0.13 * (2.0 * PI * t).psin() * (PI * t).psin();
        x[i] = main.x[base + i] - vz / length * offset;
        z[i] = main.z[base + i] + vx / length * offset;
    }
    Fan {
        bounds: bounds(&x, &z),
        x,
        z,
        water0: lerp(main.water0, main.water1, base as f64 / PIECES as f64),
        water1: main.water1,
        width: (main.width1 * 0.3).max(3.0),
    }
}

/// Cross-section of a carved channel and its valley.
fn profile(natural: f64, water: f64, depth: f64, width: f64, valley: f64, distance: f64) -> f64 {
    if distance <= width {
        let t = distance / width;
        return natural.min(water - depth + (depth + 2.0) * t * t);
    }
    let t = clamp01((distance - width) / (valley - width));
    natural.min(lerp(water + 2.0, natural, t * t * (3.0 - 2.0 * t)))
}

/// Squared distance to a polyline, the fraction along it, and the segment index.
fn nearest(px: &[f64], pz: &[f64], x: f64, z: f64) -> (f64, f64, usize) {
    let pieces = px.len() - 1;
    let mut best = (f64::INFINITY, 0.0, 0);
    for i in 0..pieces {
        let (ax, az) = (px[i], pz[i]);
        let (dx, dz) = (px[i + 1] - ax, pz[i + 1] - az);
        let t = clamp01((dx * (x - ax) + dz * (z - az)) / (dx * dx + dz * dz).max(1e-3));
        let (rx, rz) = (x - ax - t * dx, z - az - t * dz);
        let d2 = rx * rx + rz * rz;
        if d2 < best.0 {
            best = (d2, (i as f64 + t) / pieces as f64, i);
        }
    }
    best
}

fn bounds(x: &[f64], z: &[f64]) -> [f64; 4] {
    let fold = |v: &[f64], f: fn(f64, f64) -> f64, init| v.iter().copied().fold(init, f);
    [fold(x, f64::min, f64::INFINITY), fold(z, f64::min, f64::INFINITY), fold(x, f64::max, f64::NEG_INFINITY), fold(z, f64::max, f64::NEG_INFINITY)]
}

fn inside(b: &[f64; 4], x: f64, z: f64, margin: f64) -> bool {
    x >= b[0] - margin && x <= b[2] + margin && z >= b[1] - margin && z <= b[3] + margin
}

/// Whether a box grown by `radius` touches drainage cell (gx, gz).
fn intersects(gx: i32, gz: i32, b: [f64; 4], radius: f64) -> bool {
    let s = SPACING as f64;
    b[2] + radius >= gx as f64 * s
        && b[0] - radius <= (gx as f64 + 1.0) * s
        && b[3] + radius >= gz as f64 * s
        && b[1] - radius <= (gz as f64 + 1.0) * s
}

fn river_width(area: u32) -> f64 {
    (5.0 + 2.2 * (area as f64).sqrt()).min(38.0)
}

fn pool_radius(area: u32) -> f64 {
    (35.0 + 6.0 * (area as f64).sqrt()).min(125.0)
}

fn clamp01(t: f64) -> f64 {
    t.clamp(0.0, 1.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
