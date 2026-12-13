//! The vanilla iceberg's geometry (Java `EpicIcebergShape`, itself Minecraft
//! 26.1.2's `IcebergFeature` with its block writes kept in a sparse volume).
//!
//! One shape is a pure function of its seed and colour: round or (30%)
//! elliptical, 3 to 17 blocks over the water (6 to 11 for ellipses, and one
//! round berg in ten a further 7 to 25), up to 18 under it, at most 22 blocks
//! across; packed ice (or blue ice) with a snow cap on 30%, smoothed, and a
//! cut-out channel on 90% of ellipses and 30% of round ones. The random stream
//! is vanilla's, draw for draw ([`JavaRandom::native`]), so a seed gives the
//! same berg Java built.
//!
//! The volume starts as sea up to the top water block ([`SEA`]) and air above;
//! the shape is every cell it changed, which includes air holes at the
//! waterline where the smoothing or the cut-out opened the surface.


use std::collections::HashMap;
use std::f64::consts::PI;

use super::jrandom::JavaRandom;
use super::SEA;
use crate::terrain::fmath::Portable;

/// What one changed cell holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mat {
    Air,
    Water,
    SnowBlock,
    PackedIce,
    BlueIce,
}

impl Mat {
    pub fn block(self) -> &'static str {
        match self {
            Mat::Air => "minecraft:air",
            Mat::Water => "minecraft:water",
            Mat::SnowBlock => "minecraft:snow_block",
            Mat::PackedIce => "minecraft:packed_ice",
            Mat::BlueIce => "minecraft:blue_ice",
        }
    }
}

/// One changed cell, `x` and `z` relative to the berg's origin, `y` absolute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voxel {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub mat: Mat,
}

type Pos = (i32, i32, i32);

/// Vanilla's level, as a sparse change set over sea-then-air.
struct Volume {
    delta: HashMap<Pos, Mat>,
}

impl Volume {
    fn base(p: Pos) -> Mat {
        if p.1 <= SEA { Mat::Water } else { Mat::Air }
    }

    fn get(&self, p: Pos) -> Mat {
        self.delta.get(&p).copied().unwrap_or_else(|| Self::base(p))
    }

    fn set(&mut self, p: Pos, m: Mat) {
        if m == Self::base(p) {
            self.delta.remove(&p);
        } else {
            self.delta.insert(p, m);
        }
    }
}

fn iceberg_state(m: Mat) -> bool {
    matches!(m, Mat::PackedIce | Mat::SnowBlock | Mat::BlueIce)
}

/// Every cell a berg of `seed` changes, sorted by x, z, then y.
pub fn create(seed: i64, blue: bool) -> Vec<Voxel> {
    let mut b = Builder { level: Volume { delta: HashMap::new() }, r: JavaRandom::native(seed) };
    b.build(blue);
    let mut out: Vec<Voxel> = b.level.delta.iter().map(|(&(x, y, z), &mat)| Voxel { x, y, z, mat }).collect();
    out.sort_unstable_by_key(|v| (v.x, v.z, v.y));
    out
}

struct Builder {
    level: Volume,
    r: JavaRandom,
}

/// The iceberg's fixed parameters while it is built.
#[derive(Clone, Copy)]
struct Params {
    ellipse: bool,
    ell_c: i32,
    angle: f64,
    snow: bool,
    main: Mat,
}

const ORIGIN: Pos = (0, SEA, 0);

fn offset(p: Pos, dx: i32, dy: i32, dz: i32) -> Pos {
    (p.0 + dx, p.1 + dy, p.2 + dz)
}

fn ceil(f: f32) -> i32 {
    f.ceil() as i32
}

fn signed_distance_ellipse(xo: i32, zo: i32, origin: Pos, a: i32, c: i32, angle: f64) -> f64 {
    let (dx, dz) = ((xo - origin.0) as f64, (zo - origin.2) as f64);
    let (co, si) = (angle.pcos(), angle.psin());
    let p = (dx * co - dz * si) / a as f64;
    let q = (dx * si + dz * co) / c as f64;
    p * p + q * q - 1.0
}

fn ellipse_c(y_off: i32, height: i32, c: i32) -> i32 {
    if y_off > 0 && height - y_off <= 3 { c - (4 - (height - y_off)) } else { c }
}

fn radius_ellipse(y_off: i32, height: i32, width: i32) -> i32 {
    let scale = (1.0f32 - (y_off * y_off) as f32 / (height as f32 * 1.0)) * width as f32;
    ceil(scale / 2.0)
}

impl Builder {
    fn build(&mut self, blue: bool) {
        let snow = self.r.next_double() > 0.7;
        let main = if blue { Mat::BlueIce } else { Mat::PackedIce };
        let angle = self.r.next_double() * 2.0 * PI;
        let ell_a = 11 - self.r.next_int(5);
        let ell_c = 3 + self.r.next_int(3);
        let ellipse = self.r.next_double() > 0.7;
        let mut over = if ellipse { self.r.next_int(6) + 6 } else { self.r.next_int(15) + 3 };
        if !ellipse && self.r.next_double() > 0.9 {
            over += self.r.next_int(19) + 7;
        }
        let under = (over + self.r.next_int(11)).min(18);
        let width = (over + self.r.next_int(7) - self.r.next_int(5)).min(11);
        let a = if ellipse { ell_a } else { 11 };
        let p = Params { ellipse, ell_c, angle, snow, main };

        for xo in -a..a {
            for zo in -a..a {
                for y_off in 0..over {
                    let radius = if ellipse {
                        radius_ellipse(y_off, over, width)
                    } else {
                        self.radius_round(y_off, over, width)
                    };
                    if ellipse || xo < radius {
                        self.block(over, xo, y_off, zo, radius, a, &p);
                    }
                }
            }
        }

        self.smooth(width, over, ellipse, ell_a);

        for xo in -a..a {
            for zo in -a..a {
                let mut y_off = -1;
                while y_off > -under {
                    let new_a = if ellipse {
                        ceil(a as f32 * (1.0f32 - (y_off * y_off) as f32 / (under as f32 * 8.0)))
                    } else {
                        a
                    };
                    let radius = self.radius_steep(-y_off, under, width);
                    if xo < radius {
                        self.block(under, xo, y_off, zo, radius, new_a, &p);
                    }
                    y_off -= 1;
                }
            }
        }

        let cut = if ellipse { self.r.next_double() > 0.1 } else { self.r.next_double() > 0.7 };
        if cut {
            self.cut_out(width, over, ellipse, ell_a, angle, ell_c);
        }
    }

    fn cut_out(&mut self, width: i32, height: i32, ellipse: bool, ell_a: i32, shape_angle: f64, ell_c: i32) {
        let sign_x = if self.r.next_bool() { -1 } else { 1 };
        let sign_z = if self.r.next_bool() { -1 } else { 1 };
        let mut x_off = self.r.next_int((width / 2 - 2).max(1));
        if self.r.next_bool() {
            x_off = width / 2 + 1 - self.r.next_int((width - width / 2 - 1).max(1));
        }
        let mut z_off = self.r.next_int((width / 2 - 2).max(1));
        if self.r.next_bool() {
            z_off = width / 2 + 1 - self.r.next_int((width - width / 2 - 1).max(1));
        }
        if ellipse {
            x_off = self.r.next_int((ell_a - 5).max(1));
            z_off = x_off;
        }
        let local = (sign_x * x_off, 0, sign_z * z_off);
        let angle = if ellipse { shape_angle + PI / 2.0 } else { self.r.next_double() * 2.0 * PI };

        for y_off in 0..height - 3 {
            let radius = self.radius_round(y_off, height, width);
            self.carve(radius, y_off, false, angle, local, ell_a, ell_c);
        }
        let mut y_off = -1;
        while y_off > -height + self.r.next_int(5) {
            let radius = self.radius_steep(-y_off, height, width);
            self.carve(radius, y_off, true, angle, local, ell_a, ell_c);
            y_off -= 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn carve(&mut self, radius: i32, y_off: i32, under: bool, angle: f64, local: Pos, ell_a: i32, ell_c: i32) {
        let a = radius + 1 + ell_a / 3;
        let c = (radius - 3).min(3) + ell_c / 2 - 1;
        for xo in -a..a {
            for zo in -a..a {
                if signed_distance_ellipse(xo, zo, local, a, c, angle) < 0.0 {
                    let pos = offset(ORIGIN, xo, y_off, zo);
                    let state = self.level.get(pos);
                    if iceberg_state(state) {
                        // Vanilla also drops a snow layer over an opened cell;
                        // this shape never places one.
                        self.level.set(pos, if under { Mat::Water } else { Mat::Air });
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, height: i32, xo: i32, y_off: i32, zo: i32, radius: i32, a: i32, p: &Params) {
        let signed = if p.ellipse {
            signed_distance_ellipse(xo, zo, (0, 0, 0), a, ellipse_c(y_off, height, p.ell_c), p.angle)
        } else {
            self.signed_distance_circle(xo, zo, radius)
        };
        if signed < 0.0 {
            let pos = offset(ORIGIN, xo, y_off, zo);
            let compare = if p.ellipse { -0.5 } else { (-6 - self.r.next_int(3)) as f64 };
            if signed > compare && self.r.next_double() > 0.9 {
                return;
            }
            self.set_iceberg_block(pos, height - y_off, height, p);
        }
    }

    fn set_iceberg_block(&mut self, pos: Pos, h_diff: i32, height: i32, p: &Params) {
        let state = self.level.get(pos);
        if matches!(state, Mat::Air | Mat::SnowBlock | Mat::Water) {
            let randomness = !p.ellipse || self.r.next_double() > 0.05;
            let divisor = if p.ellipse { 3 } else { 2 };
            let snow = p.snow
                && state != Mat::Water
                && h_diff as f64 <= self.r.next_int((height / divisor).max(1)) as f64 + height as f64 * 0.6
                && randomness;
            self.level.set(pos, if snow { Mat::SnowBlock } else { p.main });
        }
    }

    fn signed_distance_circle(&mut self, xo: i32, zo: i32, radius: i32) -> f64 {
        let off = 10.0f32 * self.r.next_float().clamp(0.2, 0.8) / radius as f32;
        off as f64 + (xo * xo) as f64 + (zo * zo) as f64 - (radius as f64 * radius as f64)
    }

    fn radius_round(&mut self, y_off: i32, height: i32, width: i32) -> i32 {
        let k = 3.5f32 - self.r.next_float();
        let mut scale = (1.0f32 - (y_off * y_off) as f32 / (height as f32 * k)) * width as f32;
        if height > 15 + self.r.next_int(5) {
            let temp = if y_off < 3 + self.r.next_int(6) { y_off / 2 } else { y_off };
            scale = (1.0f32 - temp as f32 / (height as f32 * k * 0.4)) * width as f32;
        }
        ceil(scale / 2.0)
    }

    fn radius_steep(&mut self, y_off: i32, height: i32, width: i32) -> i32 {
        let k = 1.0f32 + self.r.next_float() / 2.0;
        let scale = (1.0f32 - y_off as f32 / (height as f32 * k)) * width as f32;
        ceil(scale / 2.0)
    }

    fn smooth(&mut self, width: i32, height: i32, ellipse: bool, ell_a: i32) {
        let a = if ellipse { ell_a } else { width / 2 };
        for x in -a..=a {
            for z in -a..=a {
                for y_off in 0..=height {
                    let pos = offset(ORIGIN, x, y_off, z);
                    let state = self.level.get(pos);
                    if !iceberg_state(state) {
                        continue;
                    }
                    if self.level.get(offset(pos, 0, -1, 0)) == Mat::Air {
                        self.level.set(pos, Mat::Air);
                        self.level.set(offset(pos, 0, 1, 0), Mat::Air);
                    } else {
                        let sides = [offset(pos, -1, 0, 0), offset(pos, 1, 0, 0), offset(pos, 0, 0, -1), offset(pos, 0, 0, 1)];
                        let open = sides.iter().filter(|&&s| !iceberg_state(self.level.get(s))).count();
                        if open >= 3 {
                            self.level.set(pos, Mat::Air);
                        }
                    }
                }
            }
        }
    }
}
