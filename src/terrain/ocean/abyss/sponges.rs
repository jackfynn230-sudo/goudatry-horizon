//! Twilight sponge gardens: rooted hollow wet-sponge tubes, forked tubes and
//! stalked fans with two big oscules (Java `EpicTwilightSpongeField`). Sizes
//! are in `super`'s docs. One possible sponge per 48-block cell, memoised,
//! behind a hash roll.

use super::super::super::fmath::Portable;
use super::super::super::landforms::{bound, cell, Band};
use super::super::super::memo::Memo;
use super::super::super::noise::{field, salt};
use super::fields::{top, Sea};
use super::{cell_hash, scan, SEA_LANTERN, WET_SPONGE};

pub const GRID: i32 = 48;
/// Java's salts: the sponge ("SPONGES4"), the patch field ("SPONGEPA") and
/// the lean field ("SPONGEAN").
const TAG: u64 = 0x5350_4F4E_4745_5334;
const PATCH: u64 = 0x5350_4F4E_4745_5041;
const LEAN: u64 = 0x5350_4F4E_4745_414E;
/// Java's box round a sponge.
const REACH: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A hollow tube, flaring and leaning with height.
    Tube,
    /// A stalked fan with two oscules.
    Fan,
    /// A tube forking into two.
    Forked,
}

#[derive(Clone, Copy, Debug)]
pub struct Sponge {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub radius: i32,
    pub height: i32,
    pub kind: Kind,
    pub angle: f64,
    pub glow: bool,
    co: f64,
    si: f64,
    /// The tube's lean (Java `lean`).
    lean: f64,
}

impl Sponge {
    pub fn top(&self) -> i32 {
        self.floor + self.height
    }

    /// Half-size of the box the sponge stays in.
    fn reach(&self) -> i32 {
        ((self.radius as f64 * 2.4 + 3.0) as i32).min(REACH)
    }

    /// Java `solid`.
    pub fn solid(&self, x: i32, y: i32, z: i32) -> bool {
        let t = (y - self.floor) as f64 / self.height as f64;
        if t <= 0.0 || t > 1.0 {
            return false;
        }
        let (co, si, r) = (self.co, self.si, self.radius as f64);
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        if self.kind == Kind::Fan {
            let u = dx * co + dz * si;
            let v = -dx * si + dz * co;
            if t < 0.67 && u.abs() <= 2.0 && v.abs() <= 2.0 {
                return true;
            }
            let (a, b) = (u / (r * 1.65), (t - 0.77) / 0.22);
            if a * a + b * b >= 1.0 || v.abs() > 2.5 {
                return false;
            }
            // Two large oscules in a broad fan face, on an attached stalk.
            let left = ((u - r * 0.62) / (r * 0.38)).powi(2);
            let right = ((u + r * 0.62) / (r * 0.38)).powi(2);
            let hole = left.min(right) + ((t - 0.79) / 0.105).powi(2);
            return hole >= 1.0;
        }
        let cx = self.x as f64 + co * r * self.lean * t * t;
        let cz = self.z as f64 + si * r * self.lean * t * t;
        if self.kind == Kind::Forked && t > 0.30 {
            let spread = r * 0.95 * (t - 0.30) / 0.70;
            let radius = r * (0.48 + 0.13 * t);
            for sign in [-1.0, 1.0] {
                let (bx, bz) = (cx - si * spread * sign, cz + co * spread * sign);
                let d = (x as f64 - bx).phypot(z as f64 - bz);
                if d <= radius && (t < 0.42 || d >= (radius - 3.0).max(0.0)) {
                    return true;
                }
            }
            return false;
        }
        let theta = (z as f64 - cz).patan2(x as f64 - cx);
        let radius = r * (0.55 + 0.48 * t.sqrt()) * (1.0 + 0.09 * (theta * 3.0 + self.x as f64 * 0.07).psin());
        if t > 0.91 && t > 1.0 - 0.035 * (1.0 + (theta * 3.0 + self.z as f64 * 0.1).psin()) {
            return false;
        }
        let d = (x as f64 - cx).phypot(z as f64 - cz);
        let inner = (radius - 3.5).max(0.0);
        d <= radius && (t < 0.07 || d >= inner)
    }

    /// Java `block`: wet sponge, with exposed sea-lantern spots on two rings of
    /// a glowing sponge.
    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<&'static str> {
        if !self.solid(x, y, z) {
            return None;
        }
        if self.glow
            && (y == self.top() - 4 || y == self.floor + self.height * 2 / 3)
            && (x + z * 2 + self.floor).rem_euclid(7) == 0
        {
            let exposed = !self.solid(x + 1, y, z)
                || !self.solid(x - 1, y, z)
                || !self.solid(x, y + 1, z)
                || !self.solid(x, y, z + 1)
                || !self.solid(x, y, z - 1);
            if exposed {
                return Some(SEA_LANTERN);
            }
        }
        Some(WET_SPONGE)
    }
}

pub struct Sponges {
    sea: Sea,
    patch: u64,
    lean: u64,
    sponges: Memo<(i32, i32), Option<Sponge>>,
}

impl Sponges {
    pub fn new(sea: Sea) -> Self {
        Self { sea, patch: salt(sea.seed, PATCH), lean: salt(sea.seed, LEAN), sponges: Memo::new(1024) }
    }

    /// The sponge of cell (gx, gz), if any (Java `sponge`).
    pub fn sponge(&self, gx: i32, gz: i32) -> Option<Sponge> {
        let h = cell_hash(self.sea.seed, TAG, gx, gz);
        if bound(h, 100) >= 76 {
            return None;
        }
        self.sponges.get_or_compute((gx, gz), || self.plan(h, gx, gz))
    }

    fn plan(&self, h: u64, gx: i32, gz: i32) -> Option<Sponge> {
        let x = gx * GRID + 5 + bound(h >> 10, 35) as i32;
        let z = gz * GRID + 5 + bound(h >> 26, 35) as i32;
        let (fx, fz) = (x as f64, z as f64);
        if field(self.patch, fx, fz, 680.0) <= -0.08 {
            return None;
        }
        let temperature = self.sea.temperature(fx, fz);
        if !(0.40..0.82).contains(&temperature) {
            return None;
        }
        let c = self.sea.column(x, z);
        let depth = c.water_depth();
        if !(c.ocean && (120.0..=400.0).contains(&depth)) {
            return None;
        }
        let kind = match bound(h >> 34, 5) {
            0 => Kind::Fan,
            1 => Kind::Forked,
            _ => Kind::Tube,
        };
        let height = (30 + bound(h >> 39, 41) as i32).min(depth as i32 - 8);
        let angle = field(self.lean, fx, fz, 2_200.0) * 2.4 + bound(h >> 49, 50) as f64 / 100.0;
        Some(Sponge {
            x,
            z,
            floor: top(&c),
            radius: 8 + bound(h >> 45, 10) as i32,
            height,
            kind,
            angle,
            glow: bound(h >> 52, 3) == 0,
            co: angle.pcos(),
            si: angle.psin(),
            lean: 0.40 + 0.35 * (x as f64 * 0.013 + z as f64 * 0.007).psin(),
        })
    }

    /// The sponges whose box holds column (x, z).
    pub fn near(&self, x: i32, z: i32, out: &mut Vec<Sponge>) {
        for gx in cell(x - REACH, GRID)..=cell(x + REACH, GRID) {
            for gz in cell(z - REACH, GRID)..=cell(z + REACH, GRID) {
                if let Some(s) = self.sponge(gx, gz) {
                    let e = s.reach();
                    if (s.x - x).abs() <= e && (s.z - z).abs() <= e {
                        out.push(s);
                    }
                }
            }
        }
    }
}

/// Java `column`: the sponges' runs over the column's top block `floor`.
pub fn column(sponges: &[Sponge], x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
    for s in sponges {
        scan((floor + 1).max(s.floor + 1), s.top(), |y| s.block(x, y, z), out);
    }
}
