//! The fractured sea-ice shelf, coast pack and floes of the Colossal Arctic
//! (Java `EpicArcticShelfField`).
//!
//! Over Colossal Arctic sea at least 8 deep: where an 890-block mass field is
//! over 0.39 and its mix with a 170-block pack field (65:35) is over 0.50, the
//! sea freezes into slabs, broken by a net of dark leads (two crossing waves
//! that leave about a fifth of it open). Slabs stand 1 to 8 blocks out of the
//! water over 1 to 4 under it, thicker towards the pack's heart; the thick
//! heart is packed ice, the margins sea ice, and every slab 3+ high beside a
//! lead shows a blue fracture face below the waterline.
//!
//! The giants' own packed, blue and snow ice win over the shelf (Java wrote the
//! shelf only into water, air and sea ice).


use super::{Ice, Seg, SEA};
use crate::terrain::fmath::Portable;
use crate::terrain::noise::mix;

/// The shelf's two field salts (Java `seed ^ salt`).
const MASS: u64 = 0x51C_E77A_F014;
const PACK: u64 = 0x123_4FA3_3192;

/// Java `EnvironmentRegistry.continuousField`: bilinear value noise in [0, 1)
/// on an axis-aligned `scale` lattice, exactly.
pub fn continuous(salt: u64, x: f64, z: f64, scale: f64) -> f64 {
    let (xx, zz) = (x / scale, z / scale);
    let (gx, gz) = (xx.floor() as i64, zz.floor() as i64);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(xx - gx as f64), s(zz - gz as f64));
    let lattice = |x: i64, z: i64| {
        let h = mix(salt ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    };
    let (a, b) = (lattice(gx, gz), lattice(gx + 1, gz));
    let (c, d) = (lattice(gx, gz + 1), lattice(gx + 1, gz + 1));
    a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + c * (1.0 - u) * v + d * u * v
}

#[derive(Clone, Copy, Debug)]
pub struct Shelf {
    seed: u64,
}

impl Shelf {
    pub fn new(seed: u64) -> Self {
        Self { seed }
    }

    /// The shelf's segments over a Colossal Arctic column whose top solid
    /// block is `floor`, bottom up (`to` exclusive).
    pub fn column(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Seg>) {
        out.clear();
        if floor > SEA - 8 {
            return;
        }
        let (xf, zf) = (x as f64, z as f64);
        let mass = continuous(self.seed ^ MASS, xf, zf, 890.0);
        if mass < 0.39 {
            return;
        }
        let pack = continuous(self.seed ^ PACK, xf, zf, 170.0);
        let cracks = ((xf * 0.052 + pack * 8.5).psin() + 0.75 * (zf * 0.061 - mass * 7.1).pcos()).abs();
        let section = mass * 0.65 + pack * 0.35;
        if section < 0.50 || cracks < 0.19 {
            return; // Natural navigable dark leads.
        }
        let rim = ((section - 0.50) / 0.27).clamp(0.0, 1.0);
        let cap = 1 + (5.0 * rim + 2.5 * pack).floor() as i32;
        let keel = 1 + (3.0 * rim).floor() as i32;
        let base = (floor + 1).max(SEA - keel);
        if base >= SEA + cap {
            return;
        }
        if cracks < 0.29 && cap >= 3 {
            // The blue fracture face of every cold split.
            out.push(Seg { from: base, to: SEA, ice: Ice::Blue });
            out.push(Seg { from: SEA, to: SEA + cap, ice: Ice::Packed });
        } else {
            out.push(Seg { from: base, to: SEA + cap, ice: if section > 0.68 { Ice::Packed } else { Ice::Sea } });
        }
    }
}
