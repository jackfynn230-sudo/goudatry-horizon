//! Polar rock gardens: small cold rock ribs rooted on the deep bed round the
//! biggest iceberg families of the Colossal Arctic (Java `EpicPolarRockField`).
//! Sizes are in `super`'s docs.
//!
//! The ribs hang off the giant icebergs, which are another module's
//! (`EpicArcticGiantField`, terrain pass 4 agent 3). They reach this one
//! through [`Icebergs`]: until a source is given ([`super::Abyss::with_icebergs`])
//! there are no ribs. Ribs are memoised per iceberg.

use std::sync::Arc;

use super::super::super::fmath::Portable;
use super::super::super::geography::SEA_LEVEL;
use super::super::super::landforms::{bound, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::mix;
use super::fields::{top, Sea};
use super::{scan, CALCITE, DEEPSLATE, PHI, TUFF};

/// What the rock gardens need of one giant iceberg (Java
/// `EpicArcticGiantField.Giant`).
#[derive(Clone, Copy, Debug)]
pub struct Iceberg {
    pub x: i32,
    pub z: i32,
    pub angle: f64,
    pub salt: u64,
    /// How deep its keel reaches under the sea.
    pub keel: i32,
    pub major: i32,
    pub minor: i32,
}

impl Iceberg {
    /// The lowest block of its keel.
    pub fn bottom(&self) -> i32 {
        SEA_LEVEL - self.keel
    }

    /// Java `EpicPolarIceVaults.eligible`: big enough to hold an ice vault,
    /// and so a rock garden.
    pub fn eligible(&self) -> bool {
        self.keel >= 54 && self.major >= 57 && self.minor >= 39
    }
}

/// The giant icebergs, as the arctic module plans them.
pub trait Icebergs: Send + Sync {
    /// Every giant iceberg whose centre lies in the box (inclusive).
    fn near(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32, out: &mut Vec<Iceberg>);
}

/// One rock rib.
#[derive(Clone, Copy, Debug)]
pub struct Rib {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub radius: i32,
    pub height: i32,
    pub angle: f64,
}

pub struct Polar {
    sea: Sea,
    source: Option<Box<dyn Icebergs>>,
    ribs: Memo<(i32, i32, u64), Arc<[Rib]>>,
}

impl Polar {
    pub fn new(sea: Sea) -> Self {
        Self { sea, source: None, ribs: Memo::new(256) }
    }

    pub fn set_source(&mut self, source: Box<dyn Icebergs>) {
        self.source = Some(source);
    }

    /// Java `ribs`: up to seven ribs 55 to 134 blocks round an eligible
    /// iceberg, on Colossal Arctic sea at least 180 deep, each 15 or more
    /// tall and reaching no closer than 30 under its keel.
    fn ribs(&self, g: &Iceberg) -> Arc<[Rib]> {
        self.ribs.get_or_compute((g.x, g.z, g.salt), || {
            let mut out = Vec::new();
            if !g.eligible() {
                return out.into();
            }
            for i in 0..7u64 {
                let h = mix(g.salt ^ i.wrapping_mul(PHI));
                let angle = g.angle + i as f64 * 2.399963;
                let rad = 55.0 + bound(h, 80) as f64;
                let x = g.x + (angle.pcos() * rad) as i32;
                let z = g.z + (angle.psin() * rad) as i32;
                let c = self.sea.column(x, z);
                if !c.ocean || !self.sea.arctic(x, z, &c) || c.water_depth() < 180.0 {
                    continue;
                }
                let floor = top(&c);
                let height = (18 + bound(h >> 19, 35) as i32).min(g.bottom() - floor - 30);
                if height < 15 {
                    continue;
                }
                out.push(Rib { x, z, floor, radius: 9 + bound(h >> 32, 13) as i32, height, angle });
            }
            out.into()
        })
    }

    /// The ribs whose box holds column (x, z) (Java `near`).
    pub fn near(&self, x: i32, z: i32, out: &mut Vec<Rib>) {
        let Some(source) = &self.source else { return };
        if self.sea.temperature(x as f64, z as f64) > 0.40 {
            return;
        }
        let mut bergs = Vec::new();
        source.near(x - 180, z - 180, x + 180, z + 180, &mut bergs);
        for g in &bergs {
            for r in self.ribs(g).iter() {
                let e = r.radius * 2;
                if (r.x - x).abs() <= e && (r.z - z).abs() <= e {
                    out.push(*r);
                }
            }
        }
    }
}

/// Java `block`: a leaning, tapering elliptic rib in tuff and deepslate
/// bands with calcite seams.
pub fn block(s: &Rib, x: i32, y: i32, z: i32) -> Option<&'static str> {
    if y < s.floor - 2 || y > s.floor + s.height {
        return None;
    }
    let t = ((y - s.floor) as f64 / s.height as f64).max(0.0);
    let (co, si, r) = (s.angle.pcos(), s.angle.psin(), s.radius as f64);
    let dx = (x - s.x) as f64 - co * r * 0.3 * t;
    let dz = (z - s.z) as f64 - si * r * 0.3 * t;
    let u = (dx * co + dz * si) / (r * (1.0 - 0.30 * t));
    let v = (-dx * si + dz * co) / (r * 0.56 * (1.0 - 0.45 * t));
    if u * u + v * v + t.ppow(2.4) > 1.0 {
        return None;
    }
    Some(match (y + s.x).div_euclid(8).rem_euclid(10) {
        0 => CALCITE,
        1..=3 => TUFF,
        _ => DEEPSLATE,
    })
}

/// Java `column`: the ribs' runs in column (x, z), whose top block is `floor`.
pub fn column(ribs: &[Rib], x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    for s in ribs {
        scan((floor - 2).max(s.floor - 2), s.floor + s.height, |y| block(s, x, y, z), out);
    }
}

/// The ribs' solid runs in column (x, z), for the density (`solids`).
pub fn solids(ribs: &[Rib], x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
    let mut bands = Vec::new();
    for s in ribs {
        bands.clear();
        scan(s.floor - 2, s.floor + s.height, |y| block(s, x, y, z), &mut bands);
        out.extend(bands.iter().map(|b| (b.from, b.to)));
    }
}
