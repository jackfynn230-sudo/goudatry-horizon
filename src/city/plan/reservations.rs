//! Landmark reservations (spec §4.1, §2.6, §4.8), skyline signature sites (§4.7),
//! the coast frame (§1.5) and the rural ring (§4.19).
//!
//! **Reservations meet their streets.** Java's reservations ran to the road
//! centrelines, eating half of each boundary road. Here a reservation edge that
//! falls on a core road line stops at that road's facade line (half width + 4),
//! so the roads round a landmark stay whole; the authored cores (v1-sized) sit
//! centred with room to spare (spec §8.5 "Authored landmarks").

use crate::city::hash::{lerp, smoothstep};
use crate::city::types::{
    Axis, CityPlan, CoastFrame, Dir, Frame, Landmark, LandmarkReservation, LotKey, Plot, Rot, RuralKind, RuralSite,
    Signature, SignatureSite, LOT,
};
use crate::terrain::fmath::Portable;
use crate::terrain::geography::{MAX_Y, SEA_LEVEL};
use crate::terrain::volcanic::Volcanoes;

use super::grades::{grid, grid_at, solid_target, water_target, Target};

/// Which water cuts the bridges carve (only where the city stands low enough for a
/// sea-level channel to make sense: its grade there at most sea + 48).
#[derive(Clone, Copy, Debug, Default)]
pub struct WaterCuts {
    /// The suspension bridge's navigable channel (|lx| ≤ 135).
    pub channel: bool,
    /// The airport bridge's harbour basin.
    pub basin: bool,
}

/// The coast frame for seaward turn `turn` (spec §1.5).
pub fn coast_frame(plan: &CityPlan, turn: Rot) -> CoastFrame {
    let (ox, oz) = turn.to_world(0, 1420 + 816);
    CoastFrame {
        frame: Frame::block(plan.centre_x + ox, plan.centre_z + oz, turn),
        local: Plot::new(-390, -350, 390, 780),
        quay_y: SEA_LEVEL + 2,
    }
}

/// A local rectangle of a frame, as the world rectangle covering it.
pub fn world_box(frame: &Frame, local: &Plot) -> Plot {
    let corners = [
        frame.to_world(local.min_x, local.min_z),
        frame.to_world(local.max_x, local.min_z),
        frame.to_world(local.min_x, local.max_z),
        frame.to_world(local.max_x, local.max_z),
    ];
    let (mut lo_x, mut lo_z, mut hi_x, mut hi_z) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (x, z) in corners {
        lo_x = lo_x.min(x);
        lo_z = lo_z.min(z);
        hi_x = hi_x.max(x);
        hi_z = hi_z.max(z);
    }
    Plot::new(lo_x, lo_z, hi_x, hi_z)
}

/// Shrinks a reservation so edges on core road lines stop at the facade line.
fn meet_streets(plan: &CityPlan, raw: Plot) -> Plot {
    let roads = &plan.data.roads;
    let mut p = raw;
    let inset = |axis: Axis, off: i32| -> i32 {
        if off.rem_euclid(LOT) != 0 {
            return 0;
        }
        roads.core_half_width(axis, off / LOT).map_or(0, |hw| hw + 4)
    };
    p.min_x += inset(Axis::X, raw.min_x - plan.centre_x);
    p.max_x -= inset(Axis::X, raw.max_x + 1 - plan.centre_x);
    p.min_z += inset(Axis::Z, raw.min_z - plan.centre_z);
    p.max_z -= inset(Axis::Z, raw.max_z + 1 - plan.centre_z);
    p
}

/// One reservation: `size` in the local frame, centred on the rotated anchor lot point.
fn reserve(plan: &CityPlan, kind: Landmark, size: (i32, i32), anchor: (i32, i32), headroom: i32) -> LandmarkReservation {
    let rot = plan.rot;
    let (ax, az) = rot.to_world(anchor.0, anchor.1);
    let (cx, cz) = (plan.centre_x + ax * LOT, plan.centre_z + az * LOT);
    let (wx, wz) = if rot.swaps_axes() { (size.1, size.0) } else { size };
    let raw = Plot::centred(cx, cz, wx, wz);
    let frame = Frame::block(cx, cz, rot);
    // Base Y: the street one block outside the authored front (local +Z) edge.
    let (fx, fz) = frame.to_world(0, size.1 / 2);
    let base_y = grid_at(plan, fx, fz).ceil() as i32;
    LandmarkReservation { kind, plot: meet_streets(plan, raw), frame, base_y, headroom }
}

/// Spec §4.1: every landmark site, the airport district when no volcano is near it
/// (it then takes the airport bridge), else the suspension bridge. Sites that would
/// overlap the coast box are dropped.
pub fn landmarks(plan: &mut CityPlan, volcanoes: &Volcanoes) {
    let mut list = vec![
        reserve(plan, Landmark::Launch, (384, 384), (14, 7), 96),
        reserve(plan, Landmark::Opera, (288, 288), (-15, 6), 72),
        reserve(plan, Landmark::Zoo, (480, 384), (-8, -14), 36),
        reserve(plan, Landmark::StarLabs, (384, 384), (0, 16), 100),
        reserve(plan, Landmark::Stadium, (480, 384), (15, 0), 56),
    ];
    let mut airport = reserve(plan, Landmark::Airport, (576, 768), (21, -11), 52);
    let airport_bridge = reserve(plan, Landmark::AirportBridge, (960, 384), (13, -11), 72);
    let clear = |p: &Plot| {
        let p = p.expand(16);
        let mut z = p.min_z;
        while z <= p.max_z + 63 {
            let mut x = p.min_x;
            while x <= p.max_x + 63 {
                if super::placement::volcanic(volcanoes, x.min(p.max_x), z.min(p.max_z), 0.0) {
                    return false;
                }
                x += 64;
            }
            z += 64;
        }
        true
    };
    let coast = plan.data.coast_box;
    let dry = |p: &Plot| coast.is_none_or(|c| !c.intersects(p));
    plan.airport = clear(&airport.plot) && clear(&airport_bridge.plot) && dry(&airport.plot) && dry(&airport_bridge.plot);
    if plan.airport {
        let (cx, cz) = (airport.frame.x, airport.frame.z);
        airport.base_y = (grid_at(plan, cx, cz).round() as i32).max(SEA_LEVEL + 4).min(MAX_Y - 52);
        list.push(airport);
        list.push(airport_bridge);
    } else {
        list.push(reserve(plan, Landmark::SuspensionBridge, (768, 192), (13, -11), 72));
    }
    list.retain(|l| dry(&l.plot));

    // The water cuts, where the city is low enough at the bridge.
    for l in &list {
        let low = grid_at(plan, l.frame.x, l.frame.z) <= (SEA_LEVEL + 48) as f64;
        match l.kind {
            Landmark::SuspensionBridge => plan.data.water.channel = low,
            Landmark::AirportBridge => plan.data.water.basin = low,
            _ => {}
        }
    }
    plan.landmarks = list;
}

/// The water cut of a bridge reservation at local (lx, lz), if any: the
/// suspension bridge's channel (bed at sea − 9, water to the sea) or the airport
/// bridge's harbour basin with its banks (spec §2.6).
pub fn water_cut(plan: &CityPlan, kind: Landmark, lx: i32, lz: i32) -> Option<Target> {
    let sea = SEA_LEVEL as f64;
    match kind {
        Landmark::SuspensionBridge if plan.data.water.channel => (lx.abs() <= 135).then(|| water_target(sea - 9.0)),
        Landmark::AirportBridge if plan.data.water.basin => {
            let (x, z) = (lx as f64, lz as f64);
            let a = (x - 14.0 * (z / 60.0).psin()) / (220.0 + 12.0 * (z / 31.0).pcos());
            let d = a * a + (z / 167.0) * (z / 167.0);
            if d < 1.0 {
                return Some(water_target(sea - 3.0 - ((1.0 - d) * 14.0).round()));
            }
            if d < 1.31 {
                let l = plan.landmarks.iter().find(|l| l.kind == kind)?;
                let (wx, wz) = l.frame.to_world(lx, lz);
                let street = grid(plan, wx - plan.centre_x, wz - plan.centre_z);
                return Some(solid_target(lerp(sea + 1.0, street, smoothstep((d - 1.0) / 0.31)).round()));
            }
            None
        }
        _ => None,
    }
}

/// Spec §4.7: the five skyline signature sites on their rotated anchor lots.
pub fn signatures(plan: &mut CityPlan) {
    let rot = plan.skyline_rot;
    let table = [
        (Signature::Stark, (1, 0), 220, 7),
        (Signature::Empire, (-2, -1), 232, 26),
        (Signature::SpaceNeedle, (0, -2), 215, 18),
        (Signature::Doofenshmirtz, (2, 1), 224, 8),
        (Signature::Casino, (-1, 1), 150, 12),
    ];
    let mut out = Vec::new();
    for (kind, (ax, az), requested, headroom) in table {
        let (lx, lz) = rot.to_world_corner(ax, az);
        let lot = LotKey::new(lx, lz);
        let plot = super::lots::inset_plot(plan, lot);
        if plan.landmarks.iter().any(|l| l.plot.expand(2).intersects(&plot)) {
            continue;
        }
        let lp = plan.lot_plot(lot);
        let frame = Frame::corner(lp.min_x + LOT / 2, lp.min_z + LOT / 2, rot);
        let front = Dir::South.rotate(rot);
        let base_y = super::lots::sidewalk_datum(plan, &plot, front);
        let height = requested.min(MAX_Y - base_y - headroom).max(0);
        out.push(SignatureSite { kind, lot, plot, frame, base_y, height });
    }
    plan.signatures = out;
}

/// Spec §4.19: the ducal estate and six farms, rotated together; each graded flat.
pub fn rural(plan: &mut CityPlan) {
    let turn = Rot::from_turns(((plan.layout_seed >> 27) % 4) as i64);
    let sea = SEA_LEVEL + 1;
    let site = |plan: &CityPlan, kind: RuralKind, at: (i32, i32), rot: Rot, size: (i32, i32), top: i32| {
        let (ox, oz) = turn.to_world(at.0, at.1);
        let frame = Frame::block(plan.centre_x + ox, plan.centre_z + oz, rot);
        let (hx, hz) = (size.0 / 2, size.1 / 2);
        let plot = world_box(&frame, &Plot::new(-hx, -hz, size.0 - hx - 1, size.1 - hz - 1));
        let base_y = (grid_at(plan, frame.x, frame.z).round() as i32).clamp(sea, MAX_Y - top);
        RuralSite { kind, plot, frame, base_y }
    };
    let mut list = vec![site(plan, RuralKind::Estate, (0, -(2352 + 164)), turn, (256, 328), 48)];
    let off = 2352 + 264;
    let farms = [((off, -260), 1), ((off, 260), 1), ((-260, off), 2), ((260, off), 2), ((-off, -260), 3), ((-off, 260), 3)];
    for (k, (at, t)) in farms.into_iter().enumerate() {
        list.push(site(plan, RuralKind::Farm(k as u8), at, turn.then(Rot::from_turns(t)), (192, 228), 34));
    }
    let coast = plan.data.coast_box;
    list.retain(|r| coast.is_none_or(|c| !c.intersects(&r.plot)) && !plan.landmarks.iter().any(|l| l.plot.intersects(&r.plot)));
    let approaches = list
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.kind, RuralKind::Farm(_)))
        .map(|(i, r)| (i, world_box(&r.frame, &Plot::new(-4, 112, 4, 320))))
        .collect();
    plan.data.rural = list;
    plan.data.approaches = approaches;
}

/// Whether a site that owns its columns outright (a landmark, a rural site or
/// approach, the coast box) covers (x, z): roads and lots yield there.
pub fn site_owned(plan: &CityPlan, x: i32, z: i32) -> bool {
    if plan.landmarks.iter().any(|l| l.plot.contains(x, z)) {
        return true;
    }
    let d = &plan.data;
    if d.rural.iter().any(|r| r.plot.contains(x, z)) || (d.approaches.iter().any(|(_, p)| p.contains(x, z)) && !super::roads::in_mask(x - plan.centre_x, z - plan.centre_z)) {
        return true;
    }
    if let (Some(b), Some(c)) = (&d.coast_box, &plan.coast) {
        if b.contains(x, z) {
            let (lx, lz) = c.frame.to_local(x, z);
            return c.local.contains(lx, lz);
        }
    }
    false
}
