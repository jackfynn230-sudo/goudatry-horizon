//! The canyons' rock bridges (Java `EpicOceanRockField.bridges`) and the
//! amethyst shards of their crystal caves (Java `EpicOceanCrystalField`).
//! Sizes are in `super`'s docs.
//!
//! Both are planned per canyon, on the finished geography (a bridge stands on
//! the canyon bed, a shard on a cave floor buried at least three blocks), and
//! memoised per canyon by `super::Features`. A column asks for them only inside
//! cheap boxes round the bridge lines and crystal caves ([`bridge_near`],
//! [`shards_near`]).

use std::f64::consts::PI;

use super::super::super::climate::Climate;
use super::super::super::fmath::Portable;
use super::super::super::geography::{y as raised, Geography, SEA_LEVEL};
use super::super::super::landforms::{bound, Band};
use super::super::super::noise::{mix, salt};
use super::canyons::Province;
use super::{AMETHYST, CALCITE, DEEPSLATE, SEA_LANTERN, STONE, TUFF};

const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;
/// Java `EpicOceanCrystalField`'s shard salt, "CRYSTAL4".
const CRYSTAL: u64 = 0x4352_5953_5441_4C34;

/// Where along its canyon bridge `i` stands, as a share of the half length.
fn bridge_u(p: &Province, i: usize) -> f64 {
    p.half_length * (-0.38 + i as f64 * 0.37)
}

/// The top solid block of the geography's column at (x, z), if it is sea.
pub fn sea_top(host: &Geography, x: i32, z: i32) -> Option<i32> {
    let c = host.column(x as f64, z as f64);
    c.ocean.then(|| c.surface_y.ceil() as i32 - 1)
}

/// Java `EpicOceanRockField.stone`: the stone of a run whose top is `y`.
fn stone(y: i32, salt: i32) -> &'static str {
    match (y + salt).div_euclid(17).rem_euclid(8) {
        0 => CALCITE,
        1 | 2 => TUFF,
        _ if y < raised(0) => DEEPSLATE,
        _ => STONE,
    }
}

/// One rock bridge across a canyon.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    x: i32,
    z: i32,
    co: f64,
    si: f64,
    span: f64,
    thickness: f64,
    top: i32,
    level: i32,
}

impl Bridge {
    /// (x, z) in the bridge frame, scaled so its footprint is the unit square.
    fn local(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        ((dx * self.co + dz * self.si) / self.span, (-dx * self.si + dz * self.co) / self.thickness)
    }

    pub fn holds(&self, x: i32, z: i32) -> bool {
        let (u, v) = self.local(x, z);
        u.abs() < 1.0 && v.abs() < 1.0
    }

    /// The bridge's run `(from, to, stone)` in a column whose top block is
    /// `floor`: an arched deck 12 to 20 thick, on piers in its outer quarter.
    pub fn run(&self, x: i32, z: i32, floor: i32) -> Option<(i32, i32, &'static str)> {
        let (u, v) = self.local(x, z);
        if u.abs() >= 1.0 || v.abs() >= 1.0 {
            return None;
        }
        let top = (SEA_LEVEL - 12).min(self.top + (18.0 * (1.0 - u * u).sqrt()) as i32 - (5.0 * v * v) as i32);
        let from = if u.abs() > 0.74 { floor + 1 } else { (floor + 1).max(top - 12 - (8.0 * u * u) as i32) };
        (top > floor && from <= top).then(|| (from, top, stone(top, self.level)))
    }
}

/// Whether column (u, v) in the canyon's frame may lie under one of its bridges.
pub fn bridge_near(p: &Province, u: f64, v: f64) -> bool {
    v.abs() <= p.half_width + 42.0 + 190.0 && (0..3).any(|i| (u - bridge_u(p, i)).abs() <= 26.0)
}

/// Java `EpicOceanRockField.bridges`: three bridges across the canyon, where
/// it is sea at least 110 deep at 0.40 or warmer.
pub fn bridges(p: &Province, host: &Geography, climate: &Climate) -> [Option<Bridge>; 3] {
    let mut out = [None; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let u = bridge_u(p, i);
        let (x, z) = p.world(u, p.bend(u));
        let s = host.column(x as f64, z as f64);
        if !s.ocean || s.water_depth() < 110.0 || climate.temperature(x as f64, z as f64) < 0.40 {
            continue;
        }
        let floor = s.surface_y.floor() as i32;
        let angle = p.angle + PI / 2.0;
        *slot = Some(Bridge {
            x,
            z,
            co: angle.pcos(),
            si: angle.psin(),
            span: p.half_width + 42.0,
            thickness: 18.0 + 3.0 * i as f64,
            top: (SEA_LEVEL - 18).min(floor + 105 + 23 * i as i32),
            level: i as i32,
        });
    }
    out
}

/// The cluster on a shard's tip.
pub const CLUSTER: &str = "minecraft:amethyst_cluster[facing=up,waterlogged=true]";

/// One pointed amethyst shard rising from a cave floor.
#[derive(Clone, Copy, Debug)]
pub struct Shard {
    x: i32,
    z: i32,
    floor: i32,
    radius: f64,
    height: i32,
    tilt_x: f64,
    tilt_z: f64,
    glow: bool,
}

impl Shard {
    /// Java `body`: a hexagonal point, leaning by its tilt.
    fn body(&self, x: i32, y: i32, z: i32) -> bool {
        let t = (y - self.floor) as f64 / self.height as f64;
        if y < self.floor - 2 || t > 1.0 {
            return false;
        }
        let lift = (y - self.floor).max(0) as f64;
        let dx = (x - self.x) as f64 - self.tilt_x * lift;
        let dz = (z - self.z) as f64 - self.tilt_z * lift;
        let radius = self.radius * (1.0 - t.max(0.0)).max(0.0).ppow(0.70) + 0.7;
        (dx.abs() * 0.866 + dz.abs() * 0.5).max(dz.abs()) <= radius
    }

    /// Java `block`: amethyst, with sea-lantern stripes on the exposed faces of
    /// a glowing shard at a third, two thirds and its tip.
    fn block(&self, x: i32, y: i32, z: i32) -> Option<&'static str> {
        if !self.body(x, y, z) {
            return None;
        }
        let (f, h) = (self.floor, self.height);
        if self.glow && (y == f + h / 3 || y == f + h * 2 / 3 || y == f + h - 1) {
            let lift = (y - f).max(0) as f64;
            let (cx, cz) = (self.x as f64 + self.tilt_x * lift, self.z as f64 + self.tilt_z * lift);
            let (fx, fz) = (x as f64, z as f64);
            let stripe = ((fz - cz).abs() < 1.1 && fx >= cx) || ((fx - cx).abs() < 1.1 && fz >= cz);
            let exposed = !self.body(x + 1, y, z)
                || !self.body(x - 1, y, z)
                || !self.body(x, y + 1, z)
                || !self.body(x, y, z + 1)
                || !self.body(x, y, z - 1);
            if stripe && exposed {
                return Some(SEA_LANTERN);
            }
        }
        Some(AMETHYST)
    }

    /// The shard's runs in column (x, z).
    pub fn column(&self, x: i32, z: i32, out: &mut Vec<Band>) {
        let reach = self.radius as i32 + 8;
        if (x - self.x).abs() > reach || (z - self.z).abs() > reach {
            return;
        }
        let (mut begin, mut prior) = (0, None);
        for y in self.floor - 2..=self.floor + self.height + 1 {
            let id = self.block(x, y, z);
            if id != prior {
                if let Some(block) = prior {
                    out.push(Band { from: begin, to: y - 1, block });
                }
                (begin, prior) = (y, id);
            }
        }
        if let Some(block) = prior {
            out.push(Band { from: begin, to: self.floor + self.height + 1, block });
        }
        // Java `EpicOceanCrystalNative`: a cluster on the leaning tip.
        let lift = self.height as f64;
        if x == self.x + (self.tilt_x * lift).round() as i32 && z == self.z + (self.tilt_z * lift).round() as i32 {
            let y = self.floor + self.height + 1;
            out.push(Band { from: y, to: y, block: CLUSTER });
        }
    }
}

/// Whether column (u, v) in the canyon's frame may hold a shard of crystal
/// cave `i`: roots lie within 157 blocks of the cave's middle along the canyon
/// (plus 13 for the side shards and 19 for their reach), and at most 90% of the
/// half width (plus the meander) from the axis.
pub fn cave_shards_near(p: &Province, i: usize, u: f64, v: f64) -> bool {
    let c = &p.caves[i];
    c.crystal && (u - c.u).abs() < 200.0 && v.abs() < 185.0 + p.half_width * 0.9 + 40.0
}

/// Whether column (u, v) may hold a shard of any of the canyon's crystal caves.
pub fn shards_near(p: &Province, u: f64, v: f64) -> bool {
    (0..3).any(|i| cave_shards_near(p, i, u, v))
}

/// The buried run `(from, to)` of cave `i` at block (x, z), with its column's
/// top block, if the run lies at least three blocks under it.
fn buried(p: &Province, i: usize, host: &Geography, x: i32, z: i32) -> Option<(i32, i32)> {
    let (u, v) = p.frame(x as f64, z as f64);
    let (from, to) = p.cave_at(i, u, v)?;
    let top = sea_top(host, x, z)?;
    (to <= top - 3).then_some((from, to))
}

/// Java `EpicOceanCrystalField.shards`: eleven roots along crystal cave `i`,
/// each with up to two smaller shards leaning out round it.
pub fn shards(seed: u64, p: &Province, i: usize, host: &Geography) -> Vec<Shard> {
    let c = p.caves[i];
    let mut out = Vec::new();
    if !c.crystal {
        return out;
    }
    let key = salt(seed, CRYSTAL)
        ^ (c.x as i64 as u64).wrapping_mul(PHI)
        ^ (c.z as i64 as u64).wrapping_mul(MUL);
    for n in 0..11u64 {
        let h = mix(key ^ n.wrapping_mul(PHI));
        let offset = if n % 2 == 0 { -1.0 } else { 1.0 } * (38 + bound(h, 120)) as f64;
        let u = c.u + offset;
        let v = p.bend(u) + c.side * p.half_width * (0.43 + bound(h >> 10, 48) as f64 / 100.0);
        let (x, z) = p.world(u, v);
        let Some((from, to)) = buried(p, i, host, x, z) else { continue };
        let height = (24 + bound(h >> 22, 38) as i32).min(to - from - 7);
        if height < 12 {
            continue;
        }
        let tilt_x = (bound(h >> 36, 101) - 50) as f64 / 500.0;
        let tilt_z = (bound(h >> 44, 101) - 50) as f64 / 500.0;
        let radius = 4 + bound(h >> 29, 8) as i32;
        let glow = out.is_empty() || bound(h >> 53, 3) == 0;
        out.push(Shard { x, z, floor: from - 1, radius: radius as f64, height, tilt_x, tilt_z, glow });
        // Smaller outward-leaning shards fused round the root, each on the
        // same cave's own floor.
        for j in 0..2 {
            let angle = (h & 1023) as f64 * PI / 512.0 + j as f64 * PI * 1.12;
            let (ca, sa) = (angle.pcos(), angle.psin());
            let reach = (radius + 2) as f64;
            let (sx, sz) = (x + (ca * reach + 0.5).floor() as i32, z + (sa * reach + 0.5).floor() as i32);
            let Some((cf, ct)) = buried(p, i, host, sx, sz) else { continue };
            let tenths = if j == 0 { 3 } else { 2 };
            let sh = (12 + height * tenths / 10).min(ct - cf - 6);
            if sh < 10 {
                continue;
            }
            out.push(Shard {
                x: sx,
                z: sz,
                floor: cf - 1,
                radius: (3 + radius / 4) as f64,
                height: sh,
                tilt_x: ca * 0.28,
                tilt_z: sa * 0.28,
                glow: glow && j == 0,
            });
        }
    }
    out
}
