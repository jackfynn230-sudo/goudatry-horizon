//! Districts (spec §3.1) and the v3 zone map (§3.2), one answer per lot.

use crate::city::hash::{floor_mod, hash2, lerp, mix64, smoothstep, unit};
use crate::city::types::{Axis, CityPlan, District, LotCell, LotKey, Zone, CORE_MASK, LOT, LOT_REACH, NOMINAL_REACH};
use crate::terrain::fmath::Portable;

/// Smoothstep-bilinear value noise on a lattice of `size`, in [0, 1).
pub fn noise(seed: u64, x: f64, z: f64, size: f64) -> f64 {
    let (fx, fz) = (x / size, z / size);
    let (ix, iz) = (fx.floor(), fz.floor());
    let (tx, tz) = (smoothstep(fx - ix), smoothstep(fz - iz));
    let (ix, iz) = (ix as i64, iz as i64);
    let v = |a: i64, b: i64| unit(hash2(seed, a, b, 0x5A4F_4E45_4E4F_4953)); // "ZONENOIS"
    let a = lerp(v(ix, iz), v(ix + 1, iz), tx);
    let b = lerp(v(ix, iz + 1), v(ix + 1, iz + 1), tx);
    lerp(a, b, tz)
}

/// Spec §3.1: the radial district of a lot whose centre is (dx, dz) from the city's.
pub fn radial_district(layout_seed: u64, key: LotKey, dx: i32, dz: i32, water_samples: u32) -> District {
    let radial = (dx as f64).phypot(dz as f64);
    let sel = floor_mod(
        mix64(layout_seed ^ (key.x as i64 as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ (key.z as i64 as u64).wrapping_mul(0xA5A3_564E_27F8_862B)),
        100,
    );
    if radial <= 480.0 {
        District::Skyline
    } else if radial <= 975.0 {
        District::Downtown
    } else if water_samples >= 3 && radial > 1575.0 && sel < 22 {
        District::Waterfront
    } else if radial <= 1500.0 {
        match sel {
            0..58 => District::MixedUse,
            58..78 => District::Civic,
            78..90 => District::Park,
            _ => District::Residential,
        }
    } else {
        match sel {
            0..46 => District::Residential,
            46..76 => District::Industrial,
            76..88 => District::Park,
            _ => District::MixedUse,
        }
    }
}

/// Spec §3.2 steps 1-8: the raw zone of a lot centred at (dx, dz).
pub fn raw_zone(layout_seed: u64, key: LotKey, dx: i32, dz: i32) -> Zone {
    let (x, z) = (dx as f64, dz as f64);
    let radius = x.phypot(z);
    if radius <= 640.0 {
        return Zone::Existing;
    }
    let (ax, az) = (x.abs(), z.abs());
    let edge = ax.max(az) + 0.27 * ax.min(az) + (2.0 * noise(layout_seed, x, z, 1024.0) - 1.0) * 192.0;
    let f = smoothstep((edge - NOMINAL_REACH as f64 + 768.0) / 1536.0);
    if f >= 1.0 {
        return Zone::Natural;
    }
    let district = noise(layout_seed ^ 0x878A_E8A2_72F1_72B7, x, z, 768.0);
    let parcel = unit(hash2(layout_seed ^ 0x92CF_56F3_533E_08D5, key.x as i64, key.z as i64, 0));
    if f > 0.0 {
        let development = (1.0 - f) * (1.0 - f * (0.6 - 0.5 * district));
        if parcel >= development {
            return if f < 0.42 && district > 0.42 { Zone::Parkland } else { Zone::Natural };
        }
        if f > 0.48 {
            return Zone::Hamlet;
        }
    }
    if radius < 1480.0 + (district - 0.5) * 512.0 {
        return Zone::Towers;
    }
    if radius < 2560.0 {
        return if district > 0.63 && parcel < 0.58 { Zone::Towers } else { Zone::Commercial };
    }
    if district < 0.31 {
        Zone::Natural
    } else if district < 0.44 {
        Zone::Parkland
    } else {
        Zone::Neighborhood
    }
}

/// Whether the lot is in the historic core (its centre inside ±2,400: lots −25..=24).
pub fn historic(key: LotKey) -> bool {
    let (dx, dz) = key.centre_offset();
    dx.abs() < CORE_MASK && dz.abs() < CORE_MASK
}

/// Whether a paved fringe lane runs along some edge of the lot (spec §3.2 wrapper).
pub fn touches_fringe_road(plan: &CityPlan, key: LotKey) -> bool {
    let roads = &plan.data.roads;
    let (x0, z0) = key.min_offset();
    roads.line_has_road(Axis::X, key.x, z0, z0 + LOT - 1, false)
        || roads.line_has_road(Axis::X, key.x + 1, z0, z0 + LOT - 1, false)
        || roads.line_has_road(Axis::Z, key.z, x0, x0 + LOT - 1, false)
        || roads.line_has_road(Axis::Z, key.z + 1, x0, x0 + LOT - 1, false)
}

/// The zone and district of one lot, after the wrapper rules.
pub fn lot_zone(plan: &CityPlan, key: LotKey) -> (Zone, District) {
    let (dx, dz) = key.centre_offset();
    let mut zone = raw_zone(plan.layout_seed, key, dx, dz);
    if historic(key) {
        if !matches!(zone, Zone::Towers | Zone::Commercial) {
            zone = Zone::Existing;
        }
    } else if zone.developable() && !touches_fringe_road(plan, key) {
        zone = Zone::Natural;
    }
    let district = zone
        .district()
        .unwrap_or_else(|| radial_district(plan.layout_seed, key, dx, dz, plan.data.survey.water_samples));
    (zone, district)
}

/// Every lot's zone and district (uses are filled later by `lots::choose_uses`).
pub fn lot_cells(plan: &CityPlan) -> Vec<LotCell> {
    let span = 2 * LOT_REACH;
    let mut cells = Vec::with_capacity((span * span) as usize);
    for k in 0..span {
        for i in 0..span {
            let key = LotKey::new(i - LOT_REACH, k - LOT_REACH);
            let (zone, district) = lot_zone(plan, key);
            cells.push(LotCell { zone, district, use_: Default::default() });
        }
    }
    cells
}
