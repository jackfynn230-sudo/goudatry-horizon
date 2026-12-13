//! Giant icebergs of the Colossal Arctic (Java `EpicArcticGiantField`,
//! `EpicArcticGiantNative`), with the openings in their hulls
//! (`EpicArcticIceCaves`) and the flooded rooms in their keels
//! (`EpicPolarIceVaults`).
//!
//! **Families.** One possible family per 264-block cell, 90 in 100. Its giant
//! sits 99 to 165 blocks into the cell, on a Colossal Arctic column at least
//! 22 blocks deep. The giant is an ellipse with half-axes 55 to 108 and 38 to
//! 91, rotated at random, standing 116 to 285 blocks out of the water over a
//! keel 46 to 89 deep (never closer than 14 blocks to its own sea bed). Around
//! it, by golden-angle steps, stand 6 to 9 medium bergs (103 to 213 blocks out,
//! half-axes 17 to 47 and 10 to 31, 24 to 126 high, keels 10 to 48) and 9 to 16
//! small shards (70 to 236 out, half-axes 5 to 17 and 4 to 14, 6 to 41 high,
//! keels 3 to 16), each only on a Colossal Arctic column at least 22 deep, its
//! keel 10 clear of its bed. Blue ice makes 17% of giants and 37% of the rest
//! blue at the waterline and below; 82% of giants and 76% of the rest carry
//! snow crowns.
//!
//! **Hull.** The silhouette is the rotated ellipse roughened by three waves;
//! its height falls off as `(1 - r^2)^1.25` under ridges that cut up to a
//! quarter of it, at least 3 blocks over the water (walkable ice benches at the
//! edge). The keel tapers as `1 - r^2` (unrotated). Materials, bottom up: the
//! basal keel (packed or blue ice) to the waterline; sea ice (or blue ice) at
//! the waterline up to a fifth of the height (at most 5 blocks); packed ice
//! above; a 1 to 3 block snow crown on snowy bergs. Where bergs overlap, the
//! tallest at the column wins, in the Java search order.
//!
//! **Openings** (giants only). A berg 142 high and 57 by 39 across has a long
//! ice arch through it 2 blocks over the water, 16 to 26 blocks tall and 8+
//! blocks wide, bending gently; over 168 high, a raised gallery 38 blocks up
//! from end to end, up to 36 blocks tall in the middle; over 178 high, a
//! jagged skyline crevasse on one shoulder. A keel 54 deep holds a flooded
//! passage along its length (up to 25 blocks tall, with ice drips hanging into
//! a third of 14-block cells) and a flooded vault off it, both lined with 3
//! blocks of blue ice. Openings are left out of the bands, so the sea or the
//! air already there fills them.
//!
//! Every function is pure in seed and position; the family memo is a cache.


use std::sync::Arc;

use super::{unit, Ice, Province, Seg, SEA};
use crate::terrain::fmath::Portable;
use crate::terrain::geography::MIN_Y;
use crate::terrain::memo::Memo;
use crate::terrain::noise::mix;

/// Side of a family cell.
pub const GRID: i32 = 264;
/// The farthest any berg of a family reaches from its cell, per axis.
pub const SEARCH_RADIUS: i32 = 356;

const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// One iceberg of a family.
#[derive(Clone, Copy, Debug)]
pub struct Giant {
    pub x: i32,
    pub z: i32,
    pub major: i32,
    pub minor: i32,
    pub height: i32,
    pub keel: i32,
    pub salt: u64,
    pub angle: f64,
    pub blue: bool,
    pub snowy: bool,
    sin: f64,
    cos: f64,
}

impl Giant {
    #[allow(clippy::too_many_arguments)]
    fn new(x: i32, z: i32, major: i32, minor: i32, height: i32, keel: i32, salt: u64, angle: f64, blue: bool, snowy: bool) -> Self {
        Self { x, z, major, minor, height, keel, salt, angle, blue, snowy, sin: angle.psin(), cos: angle.pcos() }
    }

    /// Half-width of the berg's search box.
    pub fn radius(&self) -> i32 {
        self.major.max(self.minor) + 12
    }

    /// Whether column (x, z) is in the berg's search box.
    pub fn boxed(&self, x: i32, z: i32) -> bool {
        (x - self.x).abs() <= self.radius() && (z - self.z).abs() <= self.radius()
    }

    /// Whether the box overlaps `min..=max`.
    fn overlaps(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> bool {
        let r = self.radius();
        self.x + r >= min_x && self.x - r <= max_x && self.z + r >= min_z && self.z - r <= max_z
    }

    /// The berg's frame at (x, z): along its major axis, across it.
    fn frame(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        (dx * self.cos + dz * self.sin, -dx * self.sin + dz * self.cos)
    }

    /// Java `yTop`: one past the top ice block, or `None` outside the hull.
    pub fn top(&self, x: i32, z: i32) -> Option<i32> {
        let (u, v) = self.frame(x, z);
        let a = u / self.major as f64;
        let b = v / self.minor as f64;
        let s = self.salt as i64 as f64;
        let rough = 0.065 * (x as f64 * 0.073 + s * 0.000000001).psin()
            + 0.047 * (z as f64 * 0.087 - s * 0.0000000007).pcos()
            + 0.035 * ((x + z) as f64 * 0.14).psin();
        let radial = (a * a + b * b).sqrt() + rough;
        if radial >= 1.0 {
            return None;
        }
        let core = (1.0 - radial * radial).max(0.0);
        let ridges = 0.75 + 0.25 * (a * 10.3 + b * 5.1 + unit(self.salt) * 7.0).psin().abs();
        let summit = self.height as f64 * core.ppow(1.25) * ridges;
        Some(SEA + 3.max(summit.ceil() as i32))
    }

    /// Java `column(g, x, z)`: the berg's segments over (x, z), bottom up,
    /// openings carved, given its `top`.
    pub fn column(&self, x: i32, z: i32, top: i32, out: &mut Vec<Seg>) {
        out.clear();
        if top <= SEA {
            return;
        }
        let radial = ((x - self.x) as f64 / self.major as f64).phypot((z - self.z) as f64 / self.minor as f64);
        let depth = round(self.keel as f64 * 0.03f64.max(1.0 - radial * radial));
        let base = MIN_Y.max(SEA - depth);
        let split = top.min(SEA + 2.max((top - SEA) / 3));
        let crown = if self.snowy { 3.min(1.max((top - SEA) / 17)) } else { 0 };
        let basal = if self.blue { Ice::Blue } else { Ice::Packed };
        let shore = top.min(SEA + 5.min(1.max((top - SEA) / 5)));
        let mut ice = [Seg::EMPTY; 4];
        let mut n = 0;
        let mut add = |s: Seg| {
            ice[n] = s;
            n += 1;
        };
        if base < SEA {
            add(Seg { from: base, to: SEA.min(split), ice: basal });
        }
        let exposed = base.max(SEA);
        if exposed < shore {
            add(Seg { from: exposed, to: shore, ice: if self.blue { Ice::Blue } else { Ice::Sea } });
        }
        if shore < top - crown {
            add(Seg { from: shore, to: top - crown, ice: Ice::Packed });
        }
        if crown > 0 && top - crown < top {
            add(Seg { from: shore.max(top - crown), to: top, ice: Ice::Snow });
        }
        self.carve(&ice[..n], x, z, out);
    }

    /// Java `EpicArcticIceCaves.carve`: cuts the openings out of the hull's
    /// segments and lines the flooded rooms with blue ice.
    fn carve(&self, ice: &[Seg], x: i32, z: i32, out: &mut Vec<Seg>) {
        let (Some(first), Some(last)) = (ice.first(), ice.last()) else { return };
        let (low, high) = (first.from, last.to);
        let mut gaps: Vec<Seg> = Vec::new();
        self.openings(x, z, high - 1, &mut gaps);
        self.vaults(x, z, 0, &mut gaps);
        let mut lining: Vec<Seg> = Vec::new();
        self.vaults(x, z, 3, &mut lining);
        if gaps.is_empty() && lining.is_empty() {
            out.extend_from_slice(ice);
            return;
        }
        let mut points: Vec<i32> = vec![low, high];
        for b in ice {
            points.extend([b.from, b.to]);
        }
        for g in gaps.iter().chain(&lining) {
            points.extend([g.from.clamp(low, high), g.to.clamp(low, high)]);
        }
        points.sort_unstable();
        points.dedup();
        for w in points.windows(2) {
            let (from, to) = (w[0], w[1]);
            if to <= from {
                continue;
            }
            let Some(mut material) = ice.iter().find(|b| b.from <= from && b.to >= to).map(|b| b.ice) else { continue };
            if let Some(g) = gaps.iter().find(|g| g.from <= from && g.to >= to) {
                material = g.ice;
            }
            if material.solid() && to <= SEA && lining.iter().any(|l| l.from <= from && l.to >= to) {
                material = Ice::Blue;
            }
            match out.last_mut() {
                Some(prev) if prev.to == from && prev.ice == material => prev.to = to,
                _ => out.push(Seg { from, to, ice: material }),
            }
        }
    }

    /// The hull's angle phase for the openings.
    fn phase(&self) -> f64 {
        ((self.salt >> 11) & 4095) as f64 / 4095.0
    }

    /// Java `EpicArcticIceCaves.voids`: the arch, gallery and crevasse (air),
    /// given the hull's top ice block.
    fn openings(&self, x: i32, z: i32, ice_top: i32, out: &mut Vec<Seg>) {
        if self.height < 142 || self.major < 57 || self.minor < 39 || ice_top <= SEA + 10 {
            return;
        }
        let (u, v) = self.frame(x, z);
        let au = u.abs();
        let (major, minor) = (self.major as f64, self.minor as f64);
        let phase = self.phase() * 6.283185307179586;

        // A long ship-width opening under a natural ice bridge.
        if au < major * 0.86 {
            let bend = (u * 0.046 + phase).psin() * 4.0;
            let opening = 8.0 + minor * 0.075;
            if (v - bend).abs() < opening {
                let bottom = SEA + 2;
                let roof = SEA + 18 + round(8.0 * (u / major * 1.1).pcos());
                if ice_top > bottom + 1 {
                    out.push(Seg { from: bottom, to: (ice_top + 1).min(roof), ice: Ice::Air });
                }
            }
        }
        // High entrances from both ends into a wider inner chamber.
        if self.height > 168 && au < major * 0.94 {
            let centre = SEA as f64 + 38.0 + 7.0 * (u * 0.022 + phase * 0.7).psin();
            let drift = minor * 0.40 + 4.0 * (u * 0.043 + phase).psin();
            let q = (v - drift).abs();
            let middle = (1.0 - au / (major * 0.80)).max(0.0);
            let width = 5.2 + middle * 9.8;
            if q < width {
                let spread = (1.0 - (q / width) * (q / width)).max(0.0).sqrt();
                let half = 5 + round((4.0 + middle * 9.0) * spread);
                let from = centre.floor() as i32 - half;
                let to = centre.ceil() as i32 + half + 1;
                if ice_top > from + 2 {
                    out.push(Seg { from, to: to.min(ice_top + 1), ice: Ice::Air });
                }
            }
        }
        // A jagged skyline fissure on the upper shoulders.
        if self.height > 178 && au < major * 0.69 {
            let target = -minor * 0.43 + 6.0 * (u * 0.072 + phase * 1.5).psin();
            let width = 2.5 + 1.8 * (u * 0.13 + phase).psin();
            if (v - target).abs() < width {
                let from = (SEA + 60).max(ice_top - 26 - (11.0 * (u * 0.085 + phase).pcos().abs()) as i32);
                if from < ice_top + 1 {
                    out.push(Seg { from, to: ice_top + 1, ice: Ice::Air });
                }
            }
        }
    }

    /// Java `EpicPolarIceVaults.voids`: the flooded keel passage and vault,
    /// grown by `padding` (3 is their blue lining).
    fn vaults(&self, x: i32, z: i32, padding: i32, out: &mut Vec<Seg>) {
        if self.keel < 54 || self.major < 57 || self.minor < 39 {
            return;
        }
        let (u, v) = self.frame(x, z);
        let (major, minor, keel) = (self.major as f64, self.minor as f64, self.keel as f64);
        let pad = padding as f64;
        let phase = self.phase() * std::f64::consts::PI * 2.0;
        let centre_y = SEA - round(keel * 0.43);
        let width = 11.0 + minor * 0.13 + 4.0 * (u / major * 1.5).pcos();
        let q = (v - 4.0 * (u * 0.043 + phase).psin()).abs();
        if u.abs() < major * 1.08 + pad && q < width + pad {
            let t = q / (width + pad);
            let spread = (1.0 - t * t).max(0.0).sqrt();
            let cy = centre_y + round(3.0 * (u * 0.025 + phase).psin());
            let half = 5 + round((6.0 + keel * 0.055) * spread) + padding;
            let from = cy - half;
            let mut to = (SEA - 7).min(cy + half + 1);
            let (fx, fz) = (x.div_euclid(14), z.div_euclid(14));
            let h = mix(self.salt ^ (fx as i64 as u64).wrapping_mul(PHI) ^ (fz as i64 as u64).wrapping_mul(MUL));
            let tx = fx * 14 + 3 + bound(h >> 12, 8);
            let tz = fz * 14 + 3 + bound(h >> 27, 8);
            if bound(h, 100) < 34 {
                let d = ((x - tx) as f64).phypot((z - tz) as f64);
                if d < 3.0 {
                    to -= 0.max(((1.0 - d / 3.0) * (4 + bound(h >> 38, 5)) as f64) as i32);
                }
            }
            if to > from {
                out.push(Seg { from, to, ice: Ice::Water });
            }
        }
        // A side room off the passage, opening where the hull tapers.
        let (cu, cv) = (major * 0.14, minor * 0.39);
        let (ru, rv) = (major * 0.51 + pad, minor * 0.37 + pad);
        let room = ((u - cu) / ru) * ((u - cu) / ru) + ((v - cv) / rv) * ((v - cv) / rv);
        if room < 1.0 {
            let cy = centre_y - 3;
            let half = round((9.0 + keel * 0.09) * (1.0 - room).sqrt()) + padding;
            if half > 0 {
                out.push(Seg { from: cy - half, to: (SEA - 7).min(cy + half + 1), ice: Ice::Water });
            }
        }
    }
}

/// Java's `Math.round` on a double.
#[inline]
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// `Long.remainderUnsigned(h, n)`.
#[inline]
fn bound(h: u64, n: i32) -> i32 {
    (h % n as u64) as i32
}

/// The giant families of one world, memoised by cell.
pub struct Giants {
    seed: u64,
    families: Memo<(i32, i32), Arc<[Giant]>>,
}

impl Giants {
    pub fn new(seed: u64) -> Self {
        Self { seed, families: Memo::new(4096) }
    }

    /// Java `owns`: a Colossal Arctic sea column at least 22 deep, with its
    /// water depth.
    fn site(province: &Province, x: i32, z: i32) -> Option<i32> {
        let c = province.column(x, z)?;
        (c.arctic && c.floor <= SEA - 22).then_some(SEA - c.floor)
    }

    /// The family of cell (cx, cz): its giant first, then the satellites that
    /// found Arctic sea.
    pub fn family(&self, province: &Province, cx: i32, cz: i32) -> Arc<[Giant]> {
        self.families.get_or_compute((cx, cz), || self.build(province, cx, cz).into())
    }

    fn build(&self, province: &Province, cx: i32, cz: i32) -> Vec<Giant> {
        let (bx, bz) = (cx as i64 * GRID as i64, cz as i64 * GRID as i64);
        if bx < i32::MIN as i64 + GRID as i64
            || bx > i32::MAX as i64 - 2 * GRID as i64
            || bz < i32::MIN as i64 + GRID as i64
            || bz > i32::MAX as i64 - 2 * GRID as i64
        {
            return Vec::new();
        }
        let h = mix(
            self.seed
                ^ 0x4749_414E_5449_4345 // "GIANTICE"
                ^ mix((cx as i64 as u64).wrapping_mul(PHI))
                ^ mix((cz as i64 as u64).wrapping_mul(MUL)),
        );
        if unit(h) < 0.10 {
            return Vec::new(); // Deep channels between the denser berg groups.
        }
        let x = bx as i32 + 99 + (unit(mix(h ^ 7)) * 67.0) as i32;
        let z = bz as i32 + 99 + (unit(mix(h ^ 13)) * 67.0) as i32;
        let Some(depth) = Self::site(province, x, z) else { return Vec::new() };
        let salt = mix(h ^ 0x4C45_5649_4154_4841); // "LEVIATHA"
        let major = 55 + (unit(mix(h ^ 19)) * 54.0) as i32;
        let minor = 38 + (unit(mix(h ^ 23)) * 54.0) as i32;
        let height = 116 + (unit(mix(h ^ 29)) * 170.0) as i32;
        let keel = (46 + (unit(mix(h ^ 31)) * 44.0) as i32).min(3.max(depth - 14));
        let blue = unit(mix(h ^ 37)) < 0.17;
        let root = Giant::new(
            x,
            z,
            major,
            minor,
            height,
            keel,
            salt,
            unit(mix(h ^ 41)) * std::f64::consts::PI * 2.0,
            blue,
            unit(mix(h ^ 43)) > 0.18,
        );

        let mut list = vec![root];
        let medium = 6 + (unit(mix(salt ^ 31)) * 4.0) as i32;
        let small = 9 + (unit(mix(salt ^ 43)) * 8.0) as i32;
        for i in 0..medium + small {
            let h = mix(salt ^ mix(((i + 1) as i64 as u64).wrapping_mul(PHI)));
            let fragment = i >= medium;
            // Golden-angle dispersion: no rings or grids.
            let theta = i as f64 * 2.399963229728653 + (unit(mix(h ^ 5)) - 0.5) * 0.73 + root.angle;
            let distance =
                if fragment { 70.0 + unit(mix(h ^ 7)) * 167.0 } else { 103.0 + unit(mix(h ^ 7)) * 111.0 };
            let sx = root.x + round(theta.pcos() * distance);
            let sz = root.z + round(theta.psin() * distance);
            let Some(depth) = Self::site(province, sx, sz) else { continue };
            let draw = |salt: u64, lo: i32, span: f64| lo + (unit(mix(h ^ salt)) * span) as i32;
            let (major, minor, height, keel) = if fragment {
                (draw(11, 5, 13.0), draw(13, 4, 11.0), draw(17, 6, 36.0), draw(19, 3, 14.0))
            } else {
                (draw(11, 17, 31.0), draw(13, 10, 22.0), draw(17, 24, 103.0), draw(19, 10, 39.0))
            };
            let keel = keel.min(3.max(depth - 10));
            list.push(Giant::new(
                sx,
                sz,
                major,
                minor,
                height,
                keel,
                h,
                unit(mix(h ^ 23)) * std::f64::consts::PI * 2.0,
                unit(mix(h ^ 29)) < 0.37,
                unit(mix(h ^ 37)) > 0.24,
            ));
        }
        list
    }

    /// Java `near`: every berg whose box overlaps the area, in Java's search
    /// order (cells by x then z, each family in order).
    pub fn near(&self, province: &Province, min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> Vec<Giant> {
        let cells = |lo: i32, hi: i32| {
            (lo as i64 - SEARCH_RADIUS as i64).div_euclid(GRID as i64) as i32
                ..=(hi as i64 + SEARCH_RADIUS as i64).div_euclid(GRID as i64) as i32
        };
        let mut out = Vec::new();
        for cx in cells(min_x, max_x) {
            for cz in cells(min_z, max_z) {
                for g in self.family(province, cx, cz).iter() {
                    if g.overlaps(min_x, min_z, max_x, max_z) {
                        out.push(*g);
                    }
                }
            }
        }
        out
    }
}

/// The winning berg's segments over (x, z) from `bergs` (Java's collision
/// rule: the tallest top, the first found on a tie), into `out`. Empty when no
/// berg covers the column.
pub fn column(bergs: &[Giant], x: i32, z: i32, out: &mut Vec<Seg>) {
    out.clear();
    let mut best: Option<(&Giant, i32)> = None;
    for g in bergs {
        if !g.boxed(x, z) {
            continue;
        }
        if let Some(top) = g.top(x, z) {
            if best.is_none_or(|(_, t)| top > t) {
                best = Some((g, top));
            }
        }
    }
    if let Some((g, top)) = best {
        g.column(x, z, top, out);
    }
}
