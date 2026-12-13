//! The subway (spec §2.4): trunk tunnels, trunk stations, and the landmark
//! branches with their side-platform stations. The `TRANSIT` carver pass.
//!
//! **Network.** Trunks run every 768 blocks on both axes where the line's offset
//! is within `2352 - 80` (5 lines per axis), through the whole core and under
//! anything in it; each ends in a solid deepslate-brick wall at the core edge.
//! Stations sit every 384 along a trunk within `2352 - 120` (11 per line); every
//! trunk crossing is a transfer.
//!
//! **Datum.** Train walking Y is `CityPlan::walking_y` (`streetReference - 23`).
//! Stations and the tunnel within 56 of them are flat at the station's walking Y;
//! between stations the ballast is `floor(minWalk - 0.75) - 1` and the roof
//! `ceil(maxWalk + 2.95) + 1`, swept over the train's ±21, and rails ascend
//! where the next ballast is a block higher.
//!
//! **Landmark branches.** The launch complex, opera house, zoo, Star Labs and
//! stadium each get a 7-wide branch from their centre to the nearest trunk (an
//! east-west leg to a north-south trunk, or the other way round when that one is
//! too close or shorter), with a 21x57 station under the landmark centre. Fixed
//! from Java (spec §8.5): the landmark station is a normal side-platform station
//! on the branch's own axis, purple-striped, with no busker.
//!
//! The centre shuttle is a runtime service: its stops are `CityPlan::shuttle_stops`
//! (the plan's `Station::is_shuttle_stop`), on the ordinary trunk built here.

use super::station;
use crate::city::types::{Axis, BlockSink, CityPlan, ColumnCtx, ColumnWriter, Landmark, LandmarkReservation, CORE_HALF};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:deepslate_bricks",
    "minecraft:sea_lantern",
    "minecraft:rail[shape=north_south]",
    "minecraft:rail[shape=ascending_north]",
    "minecraft:rail[shape=ascending_south]",
];

/// Spacing of trunk lines, and of stations along them.
pub const LINE_SPACING: i32 = 768;
pub const STOP_SPACING: i32 = 384;
/// Furthest trunk line offset, and furthest station offset along a line.
pub const TRUNK_LIMIT: i32 = CORE_HALF - 80;
pub const STOP_LIMIT: i32 = CORE_HALF - 120;
/// Station half extents: across (both kinds), along (trunk and landmark).
pub const STATION_SIDE: i32 = 10;
pub const STATION_HALF: i32 = 34;
pub const LANDMARK_STATION_HALF: i32 = 28;
/// The tunnel's half width (walls at `|d| = 3`).
pub const TUNNEL_HALF: i32 = 3;
/// The track is flat this far either side of a station core.
const STATION_FLAT: i32 = 56;
/// The train's half length: tunnel heights are swept over it.
const TRAIN_HALF: i32 = 21;

/// Java's `nearestSubwayAxis`: `offset` rounded to the nearest multiple of `spacing`.
pub fn nearest(offset: i32, spacing: i32) -> i32 {
    (offset + spacing / 2).div_euclid(spacing) * spacing
}

fn ballast(min_walk: f64) -> i32 {
    (min_walk - 0.75).floor() as i32 - 1
}

fn tunnel_roof(max_walk: f64) -> i32 {
    (max_walk + 2.95).ceil() as i32 + 1
}

/// The world column at `along` on line `offset` of `axis` (`Axis::X`: a north-south
/// line at `x = centre + offset`).
fn line_world(plan: &CityPlan, axis: Axis, offset: i32, along: i32) -> (i32, i32) {
    match axis {
        Axis::X => (plan.centre_x + offset, plan.centre_z + along),
        Axis::Z => (plan.centre_x + along, plan.centre_z + offset),
    }
}

/// A station's walking Y: the datum at its core, rounded. The plan's `Station` records
/// hold the same value (`round(streetReference) - 23` there), so no per-column search
/// of the station list is needed.
pub fn station_walk(plan: &CityPlan, axis: Axis, offset: i32, stop: i32) -> i32 {
    let (x, z) = line_world(plan, axis, offset, stop);
    plan.walking_y(x, z).round() as i32
}

/// A trunk tunnel's (floor, roof) at `along` on line `offset`.
pub fn trunk_band(plan: &CityPlan, axis: Axis, offset: i32, along: i32) -> (i32, i32) {
    let stop = nearest(along, STOP_SPACING);
    if stop.abs() <= STOP_LIMIT && (along - stop).abs() <= STATION_FLAT {
        let f = station_walk(plan, axis, offset, stop) - 2;
        return (f, f + 6);
    }
    let walk = |a: i32| {
        let (x, z) = line_world(plan, axis, offset, a);
        plan.walking_y(x, z)
    };
    sweep([walk(along - TRAIN_HALF), walk(along), walk(along + TRAIN_HALF)])
}

fn sweep(w: [f64; 3]) -> (i32, i32) {
    let lo = w[0].min(w[1]).min(w[2]);
    let hi = w[0].max(w[1]).max(w[2]);
    (ballast(lo), tunnel_roof(hi))
}

// ---------------------------------------------------------------------------
// Landmark branches
// ---------------------------------------------------------------------------

/// The landmarks linked to the subway, with their kiosk points (landmark-local,
/// +Z the front) for the kiosk links (spec §2.4).
pub fn kiosk(kind: Landmark) -> Option<(i32, i32)> {
    Some(match kind {
        Landmark::Launch => (-24, 150),
        Landmark::Opera => (-60, 80),
        Landmark::Zoo => (-30, 150),
        Landmark::StarLabs => (-24, 140),
        Landmark::Stadium => (-60, 150),
        _ => return None,
    })
}

/// One landmark's branch line and station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    /// The landmark centre: the station core.
    pub cx: i32,
    pub cz: i32,
    /// The branch runs east-west (along x) to a north-south trunk; else north-south.
    pub along_x: bool,
    /// The world coordinate along the branch where it meets the trunk's centreline.
    pub end: i32,
    /// The trunk's line offset.
    pub trunk_offset: i32,
}

impl Branch {
    /// The branch of a linked landmark, if one fits: the junction inside the core,
    /// the station clear of the trunk it joins and of the parallel trunk.
    pub fn of(plan: &CityPlan, r: &LandmarkReservation) -> Option<Branch> {
        kiosk(r.kind)?;
        let (cx, cz) = (r.frame.x, r.frame.z);
        let (ox, oz) = (cx - plan.centre_x, cz - plan.centre_z);
        if ox.abs() > CORE_HALF - 40 || oz.abs() > CORE_HALF - 40 {
            return None;
        }
        let (tx, tz) = (nearest(ox, LINE_SPACING), nearest(oz, LINE_SPACING));
        let ew = (tx.abs() <= TRUNK_LIMIT && (ox - tx).abs() >= 64 && (tz.abs() > TRUNK_LIMIT || (oz - tz).abs() >= 24))
            .then(|| ((ox - tx).abs(), Branch { cx, cz, along_x: true, end: plan.centre_x + tx, trunk_offset: tx }));
        let ns = (tz.abs() <= TRUNK_LIMIT && (oz - tz).abs() >= 64 && (tx.abs() > TRUNK_LIMIT || (ox - tx).abs() >= 24))
            .then(|| ((oz - tz).abs(), Branch { cx, cz, along_x: false, end: plan.centre_z + tz, trunk_offset: tz }));
        match (ew, ns) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b.1 } else { a.1 }),
            (a, b) => a.or(b).map(|v| v.1),
        }
    }

    /// The station core's coordinate along the branch.
    pub fn c(&self) -> i32 {
        if self.along_x { self.cx } else { self.cz }
    }

    /// (side, t): `side` across the branch (+z for an east-west branch, +x for a
    /// north-south one), `t` the world coordinate along it.
    pub fn local(&self, x: i32, z: i32) -> (i32, i32) {
        if self.along_x { (z - self.cz, x) } else { (x - self.cx, z) }
    }

    /// Station-frame (side, along) of a world column.
    pub fn station_coords(&self, x: i32, z: i32) -> (i32, i32) {
        let (side, t) = self.local(x, z);
        (side, t - self.c())
    }

    /// The world column of station-frame (side, along).
    pub fn world(&self, side: i32, along: i32) -> (i32, i32) {
        if self.along_x { (self.cx + along, self.cz + side) } else { (self.cx + side, self.cz + along) }
    }

    /// The station's walking Y.
    pub fn walk(&self, plan: &CityPlan) -> i32 {
        plan.walking_y(self.cx, self.cz).round() as i32
    }

    /// Walking Y where the branch meets the trunk: two above the trunk's floor there.
    fn end_walk(&self, plan: &CityPlan) -> i32 {
        let (axis, along) = if self.along_x { (Axis::X, self.cz - plan.centre_z) } else { (Axis::Z, self.cx - plan.centre_x) };
        trunk_band(plan, axis, self.trunk_offset, along).0 + 2
    }

    /// The branch tunnel's (floor, roof) at `t`: flat at the station for 34, flat at
    /// the trunk for its last 24, an even ramp between.
    pub fn band(&self, plan: &CityPlan, t: i32) -> (i32, i32) {
        let (ws, we) = (f64::from(self.walk(plan)), f64::from(self.end_walk(plan)));
        let c = self.c();
        let run = f64::from(((self.end - c).abs() - 58).max(1));
        let walk = |tt: i32| {
            let f = (f64::from((tt - c).abs() - 34) / run).clamp(0.0, 1.0);
            ws + (we - ws) * f
        };
        sweep([walk(t - TRAIN_HALF), walk(t), walk(t + TRAIN_HALF)])
    }

    /// Whether `t` lies on the branch, from the station core to the trunk.
    fn spans(&self, t: i32) -> bool {
        let c = self.c();
        t >= c.min(self.end) && t <= c.max(self.end)
    }
}

/// Every linked landmark's branch.
pub fn branches(plan: &CityPlan) -> impl Iterator<Item = (&LandmarkReservation, Branch)> + '_ {
    plan.landmarks.iter().filter_map(|r| Branch::of(plan, r).map(|b| (r, b)))
}

// ---------------------------------------------------------------------------
// Column classification
// ---------------------------------------------------------------------------

/// A trunk tunnel through a column: line offset, signed offset across, offset along.
#[derive(Clone, Copy, Debug)]
struct Tube {
    offset: i32,
    d: i32,
    along: i32,
}

/// A trunk station room over a column: line offset, station along, side, along.
#[derive(Clone, Copy, Debug)]
struct Room {
    offset: i32,
    stop: i32,
    side: i32,
    along: i32,
}

/// Everything of the subway at one column.
#[derive(Clone, Copy, Debug, Default)]
struct Col {
    /// North-south trunk tunnel and station.
    v: Option<Tube>,
    vs: Option<Room>,
    /// East-west trunk tunnel and station.
    h: Option<Tube>,
    hs: Option<Room>,
    /// A landmark branch tunnel: the branch, its side and its `t`.
    b: Option<(Branch, i32, i32)>,
    /// A landmark station: the branch, side and along.
    ls: Option<(Branch, i32, i32)>,
}

impl Col {
    fn any(&self) -> bool {
        self.v.is_some() || self.vs.is_some() || self.h.is_some() || self.hs.is_some() || self.b.is_some() || self.ls.is_some()
    }

    /// A tunnel running north-south through the column, and its across offset.
    fn v_tube(&self) -> Option<i32> {
        self.v.map(|t| t.d).or(self.b.filter(|b| !b.0.along_x).map(|b| b.1))
    }

    fn h_tube(&self) -> Option<i32> {
        self.h.map(|t| t.d).or(self.b.filter(|b| b.0.along_x).map(|b| b.1))
    }
}

fn classify(plan: &CityPlan, x: i32, z: i32) -> Option<Col> {
    if plan.cheb(x, z) > CORE_HALF {
        return None;
    }
    let (ox, oz) = (x - plan.centre_x, z - plan.centre_z);
    let (lx, lz) = (nearest(ox, LINE_SPACING), nearest(oz, LINE_SPACING));
    let (sx, sz) = (nearest(ox, STOP_SPACING), nearest(oz, STOP_SPACING));
    let mut c = Col::default();
    if lx.abs() <= TRUNK_LIMIT {
        if (ox - lx).abs() <= TUNNEL_HALF {
            c.v = Some(Tube { offset: lx, d: ox - lx, along: oz });
        }
        if sz.abs() <= STOP_LIMIT && (ox - lx).abs() <= STATION_SIDE && (oz - sz).abs() <= STATION_HALF {
            c.vs = Some(Room { offset: lx, stop: sz, side: ox - lx, along: oz - sz });
        }
    }
    if lz.abs() <= TRUNK_LIMIT {
        if (oz - lz).abs() <= TUNNEL_HALF {
            c.h = Some(Tube { offset: lz, d: oz - lz, along: ox });
        }
        if sx.abs() <= STOP_LIMIT && (oz - lz).abs() <= STATION_SIDE && (ox - sx).abs() <= STATION_HALF {
            c.hs = Some(Room { offset: lz, stop: sx, side: oz - lz, along: ox - sx });
        }
    }
    for (_, b) in branches(plan) {
        let (side, t) = b.local(x, z);
        if side.abs() <= STATION_SIDE && (t - b.c()).abs() <= LANDMARK_STATION_HALF && c.ls.is_none() {
            c.ls = Some((b, side, t - b.c()));
        }
        if side.abs() <= TUNNEL_HALF && b.spans(t) && c.b.is_none() {
            c.b = Some((b, side, t));
        }
    }
    c.any().then_some(c)
}

fn merge(band: Option<(i32, i32)>, next: (i32, i32)) -> Option<(i32, i32)> {
    Some(band.map_or(next, |(f, r)| (f.min(next.0), r.max(next.1))))
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

/// Trunk tunnels, stations and landmark branches (the `TRANSIT` pre-pass).
pub struct Subway;

impl ColumnWriter for Subway {
    fn name(&self) -> &'static str {
        "subway"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        classify(plan, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let (x, z) = (ctx.x, ctx.z);
        let Some(c) = classify(plan, x, z) else { return };
        let trunk_station = c.vs.is_some() || c.hs.is_some();
        let station = trunk_station || c.ls.is_some();
        let (floor, roof) = if let Some(r) = c.vs {
            let f = station_walk(plan, Axis::X, r.offset, r.stop) - 2;
            (f, f + 9)
        } else if let Some(r) = c.hs {
            let f = station_walk(plan, Axis::Z, r.offset, r.stop) - 2;
            (f, f + 9)
        } else if let Some((b, _, _)) = c.ls {
            let f = b.walk(plan) - 2;
            (f, f + 9)
        } else {
            let mut band = None;
            if let Some(t) = c.v {
                band = merge(band, trunk_band(plan, Axis::X, t.offset, t.along));
            }
            if let Some(t) = c.h {
                band = merge(band, trunk_band(plan, Axis::Z, t.offset, t.along));
            }
            if let Some((b, _, t)) = c.b {
                band = merge(band, b.band(plan, t));
            }
            let Some(band) = band else { return };
            band
        };

        let (vt, ht) = (c.v_tube(), c.h_tube());
        let end = !station
            && (c.v.is_some_and(|t| t.along.abs() == CORE_HALF) && ht.is_none()
                || c.h.is_some_and(|t| t.along.abs() == CORE_HALF) && vt.is_none());
        let boundary = !station
            && (vt.is_some_and(|d| d.abs() == TUNNEL_HALF) && ht.is_none()
                || ht.is_some_and(|d| d.abs() == TUNNEL_HALF) && vt.is_none());

        // The shell and the clear volume.
        for y in floor..=roof {
            let solid = y == floor || y == roof || boundary || end;
            sink.set([x, y, z], if solid { "minecraft:deepslate_bricks" } else { "minecraft:air" });
        }

        // Station linings: the real perimeter only; overlapping rooms stay open.
        if let Some(r) = c.vs {
            if c.hs.is_none() && c.ls.is_none() {
                let opening = ht.is_some() || (r.along.abs() == STATION_HALF && c.v.is_some());
                station::lining(sink, x, z, r.side, r.along, STATION_HALF, floor, false, opening);
            }
        }
        if let Some(r) = c.hs {
            if c.vs.is_none() && c.ls.is_none() {
                let opening = vt.is_some() || (r.along.abs() == STATION_HALF && c.h.is_some());
                station::lining(sink, x, z, r.side, r.along, STATION_HALF, floor, false, opening);
            }
        }
        if let Some((b, side, along)) = c.ls {
            if !trunk_station {
                let across = if b.along_x { vt } else { ht };
                let opening = (along.abs() == LANDMARK_STATION_HALF && c.b.is_some()) || across.is_some();
                station::lining(sink, x, z, side, along, LANDMARK_STATION_HALF, floor, true, opening);
            }
        }

        // Rails: none at crossings or in an end wall.
        if !end && !(vt.is_some() && ht.is_some()) {
            if vt.is_some_and(|d| d.abs() == 1) {
                let rail = if station {
                    "minecraft:rail[shape=north_south]"
                } else {
                    graded(plan, &c, floor, true)
                };
                sink.set([x, floor + 1, z], rail);
            } else if ht.is_some_and(|d| d.abs() == 1) {
                let rail = if station {
                    "minecraft:rail[shape=east_west]"
                } else {
                    graded(plan, &c, floor, false)
                };
                sink.set([x, floor + 1, z], rail);
            }
        }

        // Platforms and fixtures.
        if let Some(r) = c.vs {
            if ht.is_none() {
                station::platform(sink, x, z, r.side, floor);
                station::fixtures(sink, x, z, r.side, r.along, floor, true, true, false);
            }
        }
        if let Some(r) = c.hs {
            if vt.is_none() {
                station::platform(sink, x, z, r.side, floor);
                station::fixtures(sink, x, z, r.side, r.along, floor, false, true, false);
            }
        }
        if let Some((b, side, along)) = c.ls {
            let across = if b.along_x { vt } else { ht };
            if !trunk_station && across.is_none() {
                station::platform(sink, x, z, side, floor);
                station::fixtures(sink, x, z, side, along, floor, !b.along_x, false, true);
            }
        }

        // Lamps: set into the tunnel roof every 12; hung over the tracks in stations.
        let ls_ns = c.ls.is_some_and(|l| !l.0.along_x);
        let ls_ew = c.ls.is_some_and(|l| l.0.along_x);
        let v_lamp = (vt.is_some() || c.vs.is_some() || ls_ns) && z.rem_euclid(12) == 0;
        let h_lamp = (ht.is_some() || c.hs.is_some() || ls_ew) && x.rem_euclid(12) == 0;
        if (v_lamp || h_lamp) && (x + z).rem_euclid(3) == 0 && !end {
            let over_track = !station
                || c.vs.is_some_and(|r| r.side.abs() <= 2)
                || c.hs.is_some_and(|r| r.side.abs() <= 2)
                || c.ls.is_some_and(|l| l.1.abs() <= 2);
            if over_track {
                sink.set([x, if station { roof - 1 } else { roof }, z], "minecraft:sea_lantern");
            }
        }
    }
}

/// A tunnel rail, ascending where the next ballast along is a block higher.
fn graded(plan: &CityPlan, c: &Col, floor: i32, north_south: bool) -> &'static str {
    let neighbour = |step: i32| -> i32 {
        if north_south {
            if let Some(t) = c.v {
                return trunk_band(plan, Axis::X, t.offset, t.along + step).0;
            }
        } else if let Some(t) = c.h {
            return trunk_band(plan, Axis::Z, t.offset, t.along + step).0;
        }
        match c.b {
            Some((b, _, t)) => b.band(plan, t + step).0,
            None => floor,
        }
    };
    let (lower, upper) = (neighbour(-1), neighbour(1));
    match (north_south, lower == floor + 1, upper == floor + 1) {
        (true, true, _) => "minecraft:rail[shape=ascending_north]",
        (true, false, true) => "minecraft:rail[shape=ascending_south]",
        (true, false, false) => "minecraft:rail[shape=north_south]",
        (false, true, _) => "minecraft:rail[shape=ascending_west]",
        (false, false, true) => "minecraft:rail[shape=ascending_east]",
        (false, false, false) => "minecraft:rail[shape=east_west]",
    }
}
