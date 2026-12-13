//! Ocean passages: reef swim tunnels whose shafts and cave mouths open the sea
//! floor (Java `EpicOceanPassages`, with the reef sites of `EpicOceanRockField`).
//!
//! Reefs sit on a 640-block grid, 54 cells in 100, placed 160 to 480 blocks
//! into their cell, on open sea 38 to 220 blocks deep where the temperature is
//! from 0.40 to under 0.86. Each scatters twelve ribs in a sunflower spiral
//! over 68% of a 125 to 190 block radius; a rib needs sea at least 26 blocks
//! deep, and a reef needs six of them. The first four ribs each hold a flooded
//! room 24 blocks under the bed (radius 17 plus a quarter of the rib's 10 to 24
//! width, 12 blocks half-height), joined in a loop by tunnels 7 blocks wide and
//! 8 high. The first and third rooms have a shaft 6 to 8 blocks across from the
//! room floor up to 12 blocks over the bed.
//!
//! A column holds only a floor height, so this module keeps the Java `reshape`:
//! where any flooded void reaches the sea floor (a shaft, or a room or tunnel
//! under a sloping bed), the floor drops to the bottom of that void, repeating
//! while it lands in another. Shafts become open pits about 36 blocks deep; the
//! enclosed rooms and tunnels themselves are 3-D voids and are not carved here.
//! Columns stay ocean under the sea.

use super::super::climate::Climate;
use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::{bound, cell, key};

pub const REEF_GRID: i32 = 640;

/// One flooded room under a reef rib.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub radius: i32,
    pub half_height: i32,
    pub shaft: bool,
    pub shaft_top: i32,
}

/// One reef's tunnel loop: four rooms, each joined to the next.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub rooms: [Room; 4],
}

const LINK_WIDTH: i32 = 7;
const LINK_HALF: i32 = 8;

pub struct OceanPassages {
    seed: u64,
    host: Geography,
    climate: Climate,
    reefs: Memo<(i32, i32), Option<Layout>>,
}

impl OceanPassages {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, climate: Climate::new(seed), reefs: Memo::new(512) }
    }

    /// The tunnel loop of one reef grid cell, if it has a reef.
    pub fn reef(&self, gx: i32, gz: i32) -> Option<Layout> {
        self.reefs.get_or_compute(key(gx, gz), || self.build_reef(gx, gz))
    }

    fn build_reef(&self, gx: i32, gz: i32) -> Option<Layout> {
        let h = mix(
            self.seed
                ^ 0x5245_4546_4C41_4259 // "REEFLABY"
                ^ mix((gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                ^ mix((gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)),
        );
        if bound(h, 100) >= 54 {
            return None;
        }
        let px = gx as i64 * REEF_GRID as i64 + 160 + bound(h >> 11, 320);
        let pz = gz as i64 * REEF_GRID as i64 + 160 + bound(h >> 25, 320);
        if px.abs() > 29_999_000 || pz.abs() > 29_999_000 {
            return None;
        }
        let (x, z) = (px as i32, pz as i32);
        let s = self.host.column(x as f64, z as f64);
        let t = self.climate.temperature(x as f64, z as f64);
        if !s.ocean || s.water_depth() <= 38.0 || s.water_depth() >= 220.0 || !(0.40..0.86).contains(&t) {
            return None;
        }
        let radius = 125 + bound(h >> 17, 66) as i32;
        let mut rooms = [None; 4];
        let mut ribs = 0;
        for i in 0..12u64 {
            let a = mix(h.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let angle = bound(a, 6283) as f64 / 1000.0;
            let r = radius as f64 * 0.68 * ((i as f64 + 0.5) / 12.0).sqrt();
            let turn = i as f64 * 2.399963 + angle * 0.2;
            let rx = x + (turn.pcos() * r) as i32;
            let rz = z + (turn.psin() * r) as i32;
            let rs = self.host.column(rx as f64, rz as f64);
            if !rs.ocean || rs.water_depth() < 26.0 {
                continue;
            }
            if ribs < 4 {
                let floor = rs.surface_y.floor() as i32;
                let width = 10 + bound(a >> 37, 15) as i32;
                rooms[ribs] = Some(Room {
                    x: rx,
                    z: rz,
                    y: floor - 24,
                    radius: 17 + width / 4,
                    half_height: 12,
                    shaft: ribs % 2 == 0,
                    shaft_top: floor + 12,
                });
            }
            ribs += 1;
        }
        if ribs < 6 {
            return None;
        }
        let [Some(a), Some(b), Some(c), Some(d)] = rooms else { return None };
        Some(Layout { rooms: [a, b, c, d] })
    }

    /// Only called for ocean columns.
    pub fn reshape(&self, s: Sample, x: f64, z: f64) -> Sample {
        if !s.ocean() {
            return s;
        }
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        // The Java plan gathered reefs within 300 blocks of the 64-block cell.
        let (min_x, min_z) = (cell(bx, 64) * 64, cell(bz, 64) * 64);
        let mut voids: Vec<(i32, i32)> = Vec::new();
        let mut warm = None;
        for gx in cell(min_x - 300, REEF_GRID)..=cell(min_x + 363, REEF_GRID) {
            for gz in cell(min_z - 300, REEF_GRID)..=cell(min_z + 363, REEF_GRID) {
                let Some(layout) = self.reef(gx, gz) else { continue };
                let ok = *warm.get_or_insert_with(|| {
                    let t = self.climate.temperature(bx as f64, bz as f64);
                    (0.40..0.86).contains(&t)
                });
                if !ok {
                    return s;
                }
                layout.voids(bx, bz, &mut voids);
            }
        }
        if voids.is_empty() {
            return s;
        }
        // Blocks y < ceil(floor_y) are ground. Whenever the top ground block lies
        // in a void, the floor drops to that void's bottom block.
        let mut top = s.floor_y.ceil() as i32 - 1;
        let mut changed = true;
        while changed {
            changed = false;
            for &(from, to) in &voids {
                if from <= top && to > top {
                    top = from - 1;
                    changed = true;
                }
            }
        }
        if top == s.floor_y.ceil() as i32 - 1 {
            return s;
        }
        let floor = (top + 1) as f64;
        let mut out = s;
        out.floor_y = floor;
        out.base.surface_y = floor;
        out
    }
}

impl Layout {
    /// The flooded intervals `[from, to)` of this layout's rooms, shafts and
    /// tunnels in the column (x, z).
    pub fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        for r in &self.rooms {
            let d = ((x - r.x) as f64).phypot((z - r.z) as f64);
            let q = d / r.radius as f64;
            if q < 1.0 {
                let half = (r.half_height as f64 * (1.0 - q * q).sqrt()).floor() as i32;
                if half > 0 {
                    out.push((r.y - half, r.y + half + 1));
                }
            }
            let shaft = 6 + (r.x + r.z).rem_euclid(3);
            if r.shaft && d < shaft as f64 {
                out.push((r.y - r.half_height, r.shaft_top));
            }
        }
        for i in 0..self.rooms.len() {
            let (a, b) = (&self.rooms[i], &self.rooms[(i + 1) % self.rooms.len()]);
            let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
            let len = dx * dx + dz * dz;
            if len == 0.0 {
                continue;
            }
            let (px, pz) = ((x - a.x) as f64, (z - a.z) as f64);
            let t = ((px * dx + pz * dz) / len).clamp(0.0, 1.0);
            let dist = (px - t * dx).phypot(pz - t * dz);
            let width = LINK_WIDTH as f64;
            if dist >= width {
                continue;
            }
            let y = (a.y as f64 + (b.y - a.y) as f64 * t + 0.5).floor() as i32;
            let half = ((LINK_HALF as f64 * (1.0 - dist * dist / (width * width)).sqrt()).floor() as i32).max(1);
            out.push((y - half, y + half + 1));
        }
    }
}
