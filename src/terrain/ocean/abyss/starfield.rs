//! Abyssal starfields: sparse constellations of luminous mineral rosettes on
//! the silt of quiet deep basins (Java `EpicAbyssalStarfield`). Sizes are in
//! `super`'s docs. One field per 1,024-block cell, memoised, behind a hash
//! roll.

use std::f64::consts::PI;
use std::sync::Arc;

use super::super::super::fmath::Portable;
use super::super::super::geography::Column;
use super::super::super::landforms::{bound, cell, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::mix;
use super::fields::{top, Sea};
use super::vents::Vents;
use super::{cell_hash, round, scan, BLACKSTONE, CALCITE, MUL, PEARLESCENT, PHI, SEA_LANTERN};

pub const GRID: i32 = 1024;
/// Java's field salt, "ABYSSTAR".
const TAG: u64 = 0x4142_5953_5354_4152;
/// How far from its cell a field's stars may lie (Java `near`'s margin).
const REACH: i32 = 220;

/// One rosette, or the field's central spire.
#[derive(Clone, Copy, Debug)]
pub struct Star {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub radius: i32,
    pub height: i32,
    pub angle: f64,
    pub spire: bool,
    pub light: &'static str,
}

#[derive(Debug)]
pub struct Field {
    pub x: i32,
    pub z: i32,
    pub stars: Vec<Star>,
}

pub struct Starfield {
    sea: Sea,
    fields: Memo<(i32, i32), Option<Arc<Field>>>,
}

impl Starfield {
    pub fn new(sea: Sea) -> Self {
        Self { sea, fields: Memo::new(512) }
    }

    /// Java `habitat`: quiet temperate silt 400 to 720 deep (Java 790; the soft
    /// sea floor of Dec 13 puts trench floors at 740-748), off rifts and vents.
    fn habitat(&self, x: i32, z: i32, c: &Column) -> bool {
        let (fx, fz) = (x as f64, z as f64);
        let depth = c.water_depth();
        c.ocean
            && depth > 400.0
            && depth < 720.0
            && self.sea.silt(fx, fz, top(c))
            && self.sea.temperature(fx, fz) >= 0.48
            && self.sea.rift(fx, fz) < 0.18
            && self.sea.thermal(fx, fz) < 0.20
    }

    /// Java `clear`: away from every chimney, monolith and nodule.
    fn clear(vents: &Vents, x: i32, z: i32) -> bool {
        let mut near = Vec::new();
        vents.near(x, z, x, z, true, &mut near);
        near.iter().all(|s| ((x - s.x) as f64).phypot((z - s.z) as f64) >= s.radius as f64 * 2.5 + 10.0)
    }

    /// The field of cell (gx, gz), if any.
    pub fn field(&self, vents: &Vents, gx: i32, gz: i32) -> Option<Arc<Field>> {
        let h = cell_hash(self.sea.seed, TAG, gx, gz);
        if bound(h, 100) >= 38 {
            return None;
        }
        self.fields.get_or_compute((gx, gz), || self.plan(vents, h, gx, gz).map(Arc::new))
    }

    fn plan(&self, vents: &Vents, h: u64, gx: i32, gz: i32) -> Option<Field> {
        let x = gx * GRID + 260 + bound(h >> 11, 500) as i32;
        let z = gz * GRID + 260 + bound(h >> 27, 500) as i32;
        let c = self.sea.column(x, z);
        if !self.habitat(x, z, &c) {
            return None;
        }
        let mut stars = Vec::new();
        let angle = bound(h >> 39, 6283) as f64 / 1000.0;
        let knots = 4 + bound(h >> 51, 3) as i32;
        for k in 0..knots {
            let distance = if k == 0 { 0.0 } else { 90.0 + 18.0 * k as f64 };
            let theta = angle + k as f64 * 2.399963;
            let kx = x + round(theta.pcos() * distance);
            let kz = z + round(theta.psin() * distance);
            for i in 0..4u64 {
                let a = mix(
                    h.wrapping_add((k as u64).wrapping_mul(PHI)).wrapping_add(i.wrapping_mul(MUL)),
                );
                let radial = 9.0 + bound(a >> 12, 6) as f64;
                let turn = theta + i as f64 * PI / 2.0;
                let sx = kx + round(turn.pcos() * radial);
                let sz = kz + round(turn.psin() * radial);
                let sc = self.sea.column(sx, sz);
                if !self.habitat(sx, sz, &sc) || !Self::clear(vents, sx, sz) {
                    continue;
                }
                stars.push(Star {
                    x: sx,
                    z: sz,
                    floor: top(&sc),
                    radius: 3 + bound(a >> 24, 3) as i32,
                    height: 2 + bound(a >> 35, 4) as i32,
                    angle: turn,
                    spire: false,
                    light: PEARLESCENT,
                });
            }
        }
        if stars.len() < 12 {
            return None;
        }
        if h & 3 == 0 && Self::clear(vents, x, z) {
            stars.push(Star {
                x,
                z,
                floor: top(&c),
                radius: 3,
                height: 12 + bound(h >> 45, 9) as i32,
                angle,
                spire: true,
                light: SEA_LANTERN,
            });
        }
        Some(Field { x, z, stars })
    }

    /// The stars within 8 blocks of column (x, z).
    pub fn near(&self, vents: &Vents, x: i32, z: i32, out: &mut Vec<Star>) {
        for gx in cell(x - REACH, GRID)..=cell(x + REACH, GRID) {
            for gz in cell(z - REACH, GRID)..=cell(z + REACH, GRID) {
                let Some(f) = self.field(vents, gx, gz) else { continue };
                out.extend(f.stars.iter().filter(|s| (s.x - x).abs() <= 8 && (s.z - z).abs() <= 8));
            }
        }
    }
}

/// Java `block`: a low rooted rosette, five-lobed, with a light at its heart;
/// or the central calcite spire capped with a sea lantern.
pub fn block(s: &Star, x: i32, y: i32, z: i32) -> Option<&'static str> {
    let dy = y - s.floor;
    if dy < 1 || dy > s.height {
        return None;
    }
    let (dx, dz) = ((x - s.x) as f64, (z - s.z) as f64);
    let t = dy as f64 / s.height as f64;
    if s.spire {
        let (co, si) = (s.angle.pcos(), s.angle.psin());
        let u = dx * co + dz * si - t * 0.8;
        let v = -dx * si + dz * co;
        let radius = 2.5 - 1.3 * t;
        if u.abs() > 0.8 * radius || v.abs() > radius {
            return None;
        }
        return Some(if dy >= s.height - 1 {
            s.light
        } else if dy <= 2 {
            BLACKSTONE
        } else {
            CALCITE
        });
    }
    let distance = dx.phypot(dz);
    let theta = dz.patan2(dx) - s.angle;
    let radius = s.radius as f64 * (0.55 + 0.45 * (theta * 2.5).pcos().abs());
    if distance > radius {
        return None;
    }
    let peak = ((s.height as f64 * (1.0 - 0.85 * distance / radius)).ceil() as i32).max(1);
    if dy > peak {
        return None;
    }
    if dy == peak && distance < 1.5 {
        return Some(s.light);
    }
    Some(if dy == 1 { BLACKSTONE } else { CALCITE })
}

/// Java `column`: the stars' runs over the column's top block `floor`.
pub fn column(stars: &[Star], x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    for s in stars {
        scan((floor + 1).max(s.floor + 1), s.floor + s.height, |y| block(s, x, y, z), out);
    }
}
