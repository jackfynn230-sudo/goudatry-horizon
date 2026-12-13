//! Rarity, spacing and centre (spec §1.2) and the volcanic veto (§1.3.1).
//!
//! The world is cut into 8,192-block region cells. A cell holds a candidate when
//! its score is the smallest of its 3x3 block, so candidates are never adjacent:
//! their centres stand at least 2·8192 − 1024 = 15,360 apart, more than twice
//! `MAX_REACH`, so at most one candidate can reach any column.

use crate::city::hash::{floor_mod, mix64, K1, K2};
use crate::city::types::{cheb, CityId, MAX_REACH, REGION};
use crate::terrain::volcanic::Volcanoes;

/// Lowest a centre sits in its cell (4,096 − 512) and the jitter span.
pub(crate) const CENTRE_LO: i32 = REGION / 2 - 512;
const CENTRE_HI: i32 = REGION / 2 + 512;

/// `mix64(2 * 0x6A09E667F3BCC909)`, the placement salt.
fn salt() -> u64 {
    mix64(2u64.wrapping_mul(0x6A09_E667_F3BC_C909))
}

/// The cell's score (spec §1.2).
fn score(seed: u64, salt: u64, cx: i32, cz: i32) -> u64 {
    mix64(seed ^ salt ^ (cx as i64 as u64).wrapping_mul(K1) ^ (cz as i64 as u64).wrapping_mul(K2))
}

/// A candidate's centre and layout seed.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub centre_x: i32,
    pub centre_z: i32,
    pub layout_seed: u64,
}

/// The candidate of cell `id`, if the cell's score is the local minimum of its 3x3
/// block. Most cells fail at their first or second neighbour.
pub fn site(seed: u64, id: CityId) -> Option<Site> {
    let salt = salt();
    let s = score(seed, salt, id.cell_x, id.cell_z);
    for (ox, oz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        if score(seed, salt, id.cell_x + ox, id.cell_z + oz) < s {
            return None;
        }
    }
    let jx = floor_mod(s >> 8, 1025) as i32 - 512;
    let jz = floor_mod(s >> 32, 1025) as i32 - 512;
    Some(Site {
        centre_x: id.cell_x * REGION + REGION / 2 + jx,
        centre_z: id.cell_z * REGION + REGION / 2 + jz,
        layout_seed: mix64(s ^ 0x4D45_5452_4F4C_4F54), // "METROLOT"
    })
}

/// The one candidate whose reach (Chebyshev `MAX_REACH`) covers (x, z), if any. A
/// few integer operations reject cells whose whole jitter box is out of reach;
/// the rest cost a handful of hashes. No memo, no lock.
pub fn candidate_near(seed: u64, x: i32, z: i32) -> Option<(CityId, Site)> {
    let home = CityId::of(x, z);
    for oz in -1..=1 {
        for ox in -1..=1 {
            let id = CityId { cell_x: home.cell_x + ox, cell_z: home.cell_z + oz };
            let (bx, bz) = (id.cell_x * REGION, id.cell_z * REGION);
            let gap_x = (bx + CENTRE_LO - x).max(x - (bx + CENTRE_HI)).max(0);
            let gap_z = (bz + CENTRE_LO - z).max(z - (bz + CENTRE_HI)).max(0);
            if gap_x.max(gap_z) > MAX_REACH {
                continue;
            }
            if let Some(s) = site(seed, id) {
                if cheb(x - s.centre_x, z - s.centre_z) <= MAX_REACH {
                    return Some((id, s));
                }
            }
        }
    }
    None
}

/// Whether (x, z), grown by `margin`, touches a volcanic cone (spec §1.3.1: the
/// cone's radius ·1.08). `Volcanoes::at` answers inside the warped outline; eight
/// points 7% of a typical radius out stand in for the 8% margin.
pub fn volcanic(v: &Volcanoes, x: i32, z: i32, margin: f64) -> bool {
    let (x, z) = (x as f64, z as f64);
    if v.at(x, z).is_some() {
        return true;
    }
    let r = 72.0 + margin;
    [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r), (0.7 * r, 0.7 * r), (-0.7 * r, 0.7 * r), (0.7 * r, -0.7 * r), (-0.7 * r, -0.7 * r)]
        .iter()
        .any(|&(ox, oz)| v.at(x + ox, z + oz).is_some())
}

/// A volcano's strength at (x, z), 0 outside every cone.
pub fn volcano_strength(v: &Volcanoes, x: i32, z: i32) -> f64 {
    v.at(x as f64, z as f64).map_or(0.0, |a| a.strength.max(0.001))
}

/// Whether any cone reaches into the city's reach (sampled every 256 blocks; a
/// cone is at least ~740 across, so none slips between samples).
pub fn volcano_reach(v: &Volcanoes, cx: i32, cz: i32) -> bool {
    let step = 256;
    let n = MAX_REACH / step + 1;
    for k in -n..=n {
        for i in -n..=n {
            if v.at((cx + i * step) as f64, (cz + k * step) as f64).is_some() {
                return true;
            }
        }
    }
    false
}
