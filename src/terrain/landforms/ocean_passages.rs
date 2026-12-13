//! Ocean passages: reef swim tunnels and drowned cathedral vaults whose shafts
//! and cave mouths open the sea floor (Java `EpicOceanPassages`, with the reefs
//! of `EpicOceanRockField` and the vaults of `EpicDrownedCathedrals`).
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
//! Drowned cathedrals (Java `EpicDrownedCathedrals`) sit on a 768-block grid,
//! three cells in five, placed 200 to 567 blocks into their cell, on open sea
//! 92 to 430 blocks deep where the temperature is from 0.40 to under 0.85. Each
//! vault is an ellipse 135 to 230 blocks in radius (78% as wide) at a seeded
//! angle, 130 to 280 blocks tall but stopping 18 under the sea. Under it lie
//! three chambers (Java `EpicOceanPassages.cathedral`) 34 blocks under the bed
//! at seeded spots of the vault, each an ellipse at its own angle (radius 26
//! plus a twelfth of the vault's, scaled 1.24 by 0.86, 1 by 0.94 and 1.42 by
//! 0.72; 22, 31 and 18 blocks half-height), with two side alcoves sharing its
//! water, a shaft 6 to 8 blocks across up to 8 under the sea, and tunnels 9 wide and 10
//! high joining them in a loop.
//!
//! **Voids** (`voids`): the reef rooms, shafts and tunnels and the cathedral
//! chambers, alcoves, shafts and tunnels are real flooded voids, less the
//! chambers' own stonework, which stays rock. A column's floor height still
//! follows the Java `reshape`: where any of these voids reaches the sea floor
//! (a shaft, or a room or tunnel under a sloping bed) the floor drops to the
//! bottom of that void, repeating while it lands in another, so shafts read as
//! open pits from afar. Columns stay ocean under the sea.
//!
//! **Solids** (`solids`, on sea columns only, rooted in the plain sea floor):
//! each vault's domed shell up to 12 blocks under the sea, hollowed into a nave
//! (inside half its ellipse) and four portals along its axes whose openings
//! rise to 38 to 74% of its height; inside, calcite-tipped ribs hanging from
//! the vault every 32 to 46 blocks, four nave supports (two whole, two broken
//! stumps 10 to 24 high with rubble mounds round them), and eight buttresses
//! round its foot (Java `EpicCathedralDetails`). Each reef rib (where the
//! temperature is at least 0.40) is a rock arch (Java `EpicOceanRockField`): an
//! ellipse 35 to 85 blocks long and 10 to 24 wide along its angle, rising 38 to
//! 99 blocks over its bed (no higher than 10 under the sea), whose middle 58%
//! spans clear of the floor from 55% of its height.
//!
//! **Details** (`details`): the materials of all that stonework. In the
//! chambers, calcite ribs hang from the roof on six spokes (their lowest two
//! blocks sea lanterns in one cell of five), two tuff columns rise 6 to 10
//! blocks from the bed, and tuff mounds sit on the outer floor; none of them
//! near a shaft or tunnel mouth. The vault shell and the reef arches take
//! calcite and tuff by their top height (19-block rows, 2 in 7, and 17-block
//! rows, 3 in 8; the rest stays stone), the vault ribs and whole supports'
//! capitals calcite (rib tips sea lantern now and then), and the rubble calcite
//! or tuff. The canyon bridges of `EpicOceanRockField` belong to the submarine
//! canyons (`ocean::geology`).

use std::f64::consts::PI;
use std::ops::RangeInclusive;

use super::super::climate::Climate;
use super::super::fmath::Portable;
use super::super::geography::{Column, Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::{bound, cell, key, Band};

pub const REEF_GRID: i32 = 640;
pub const VAULT_GRID: i32 = 768;

const SEA: i32 = SEA_LEVEL;
const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;
/// A reef centre lies 160 to 479 blocks into its cell; its rooms, tunnels and
/// rib arches stay within this many blocks of it.
const REEF_REACH: i32 = 220;
/// A vault centre lies 200 to 567 blocks into its cell; its shell, stonework
/// and chambers stay within this many blocks of it.
const VAULT_REACH: i32 = 256;

/// The chamber scales of a cathedral's three rooms, along and across.
const X_SCALE: [f64; 4] = [1.24, 1.0, 1.42, 1.0];
const Z_SCALE: [f64; 4] = [0.86, 0.94, 0.72, 1.0];

const CALCITE: &str = "minecraft:calcite";
const TUFF: &str = "minecraft:tuff";
const SEA_LANTERN: &str = "minecraft:sea_lantern";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[CALCITE, TUFF, SEA_LANTERN];

/// One flooded room: under a reef rib, or a cathedral chamber.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub radius: i32,
    pub half_height: i32,
    pub shaft: bool,
    pub shaft_top: i32,
    /// The chamber's own axis (cathedral rooms only).
    co: f64,
    si: f64,
}

const NO_ROOM: Room =
    Room { x: 0, z: 0, y: 0, radius: 1, half_height: 0, shaft: false, shaft_top: 0, co: 1.0, si: 0.0 };

/// One tunnel loop: its rooms, each joined to the next.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    rooms: [Room; 4],
    count: usize,
    pub cathedral: bool,
    link_width: i32,
    link_half: i32,
    /// Inclusive block box holding every void and detail of the layout.
    min: (i32, i32),
    max: (i32, i32),
}

/// One reef rib, a rock arch over the sea floor.
#[derive(Clone, Copy, Debug)]
pub struct Rib {
    pub x: i32,
    pub z: i32,
    co: f64,
    si: f64,
    pub length: i32,
    pub width: i32,
    pub floor: i32,
    pub height: i32,
}

const NO_RIB: Rib = Rib { x: 0, z: 0, co: 1.0, si: 0.0, length: 1, width: 1, floor: 0, height: 0 };

impl Rib {
    /// The rib's local frame at (x, z), scaled so its ellipse is the unit circle.
    fn local(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        ((dx * self.co + dz * self.si) / self.length as f64, (-dx * self.si + dz * self.co) / self.width as f64)
    }
}

/// One reef: its tunnel loop under the first four ribs, and every rib's arch.
#[derive(Clone, Copy, Debug)]
pub struct Reef {
    pub x: i32,
    pub z: i32,
    pub layout: Layout,
    ribs: [Rib; 12],
    rib_count: usize,
    arch_min: (i32, i32),
    arch_max: (i32, i32),
}

impl Reef {
    pub fn ribs(&self) -> &[Rib] {
        &self.ribs[..self.rib_count]
    }

    fn arches_hold(&self, x: i32, z: i32) -> bool {
        x >= self.arch_min.0 && x <= self.arch_max.0 && z >= self.arch_min.1 && z <= self.arch_max.1
    }
}

/// One drowned cathedral vault and its three chambers.
#[derive(Clone, Copy, Debug)]
pub struct Vault {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    pub radius: i32,
    pub height: i32,
    co: f64,
    si: f64,
    /// Java `EpicCathedralDetails`'s salt.
    salt: u64,
    pub chambers: Layout,
}

impl Vault {
    /// (x, z) in the vault frame, and its scaled ellipse distance squared.
    fn local(&self, x: i32, z: i32) -> (f64, f64, f64) {
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        let (lx, lz) = (dx * self.co + dz * self.si, -dx * self.si + dz * self.co);
        let (u, w) = (lx / self.radius as f64, lz / (self.radius as f64 * 0.78));
        (lx, lz, u * u + w * w)
    }
}

/// One run of stonework, as Java's half-open `[from, to)`.
#[derive(Clone, Copy)]
enum Part {
    Solid(i32, i32),
    Block(i32, i32, &'static str),
}

/// The grid cells whose sites, placed `lo..=hi` blocks into their cell, can
/// reach coordinate `v` within `reach`.
fn cells(v: i32, grid: i32, lo: i32, hi: i32, reach: i32) -> RangeInclusive<i32> {
    cell(v - hi - reach + grid - 1, grid)..=cell(v - lo + reach, grid)
}

/// Java `Math.round` on a double.
#[inline]
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Java `chamberAngle`: a cathedral room's own axis.
fn chamber_angle(x: i32, z: i32) -> f64 {
    let h = mix((x as i64).wrapping_mul(31).wrapping_add((z as i64).wrapping_mul(17)) as u64);
    (h & 4095) as f64 * PI / 2048.0
}

/// The plain column and temperature at one position, sampled once if needed.
struct Here<'a> {
    passages: &'a OceanPassages,
    x: i32,
    z: i32,
    column: Option<Column>,
    temperature: Option<f64>,
}

impl Here<'_> {
    fn new(passages: &OceanPassages, x: i32, z: i32) -> Here<'_> {
        Here { passages, x, z, column: None, temperature: None }
    }

    fn column(&mut self) -> Column {
        let (host, x, z) = (&self.passages.host, self.x as f64, self.z as f64);
        *self.column.get_or_insert_with(|| host.column(x, z))
    }

    fn temperature(&mut self) -> f64 {
        let (climate, x, z) = (&self.passages.climate, self.x as f64, self.z as f64);
        *self.temperature.get_or_insert_with(|| climate.temperature(x, z))
    }

    /// Java's reef and cathedral water band, 0.40 to under 0.86.
    fn warm(&mut self) -> bool {
        (0.40..0.86).contains(&self.temperature())
    }
}

pub struct OceanPassages {
    seed: u64,
    host: Geography,
    climate: Climate,
    reefs: Memo<(i32, i32), Option<Reef>>,
    vaults: Memo<(i32, i32), Option<Vault>>,
}

impl OceanPassages {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, climate: Climate::new(seed), reefs: Memo::new(512), vaults: Memo::new(256) }
    }

    /// The reef of one reef grid cell, if it has one.
    pub fn reef(&self, gx: i32, gz: i32) -> Option<Reef> {
        self.reefs.get_or_compute(key(gx, gz), || self.build_reef(gx, gz))
    }

    /// The drowned vault of one vault grid cell, if it has one.
    pub fn vault(&self, gx: i32, gz: i32) -> Option<Vault> {
        self.vaults.get_or_compute(key(gx, gz), || self.build_vault(gx, gz))
    }

    fn build_reef(&self, gx: i32, gz: i32) -> Option<Reef> {
        let h = mix(
            self.seed
                ^ 0x5245_4546_4C41_4259 // "REEFLABY"
                ^ mix((gx as i64 as u64).wrapping_mul(PHI))
                ^ mix((gz as i64 as u64).wrapping_mul(MUL)),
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
        let mut rooms = [NO_ROOM; 4];
        let mut ribs = [NO_RIB; 12];
        let mut count = 0;
        for i in 0..12u64 {
            let a = mix(h.wrapping_add(i.wrapping_mul(PHI)));
            let angle = bound(a, 6283) as f64 / 1000.0;
            let r = radius as f64 * 0.68 * ((i as f64 + 0.5) / 12.0).sqrt();
            let turn = i as f64 * 2.399963 + angle * 0.2;
            let rx = x + (turn.pcos() * r) as i32;
            let rz = z + (turn.psin() * r) as i32;
            let rs = self.host.column(rx as f64, rz as f64);
            if !rs.ocean || rs.water_depth() < 26.0 {
                continue;
            }
            let floor = rs.surface_y.floor() as i32;
            let width = 10 + bound(a >> 37, 15) as i32;
            if count < 4 {
                rooms[count] = Room {
                    x: rx,
                    z: rz,
                    y: floor - 24,
                    radius: 17 + width / 4,
                    half_height: 12,
                    shaft: count % 2 == 0,
                    shaft_top: floor + 12,
                    co: 1.0,
                    si: 0.0,
                };
            }
            ribs[count] = Rib {
                x: rx,
                z: rz,
                co: angle.pcos(),
                si: angle.psin(),
                length: 35 + bound(a >> 23, 51) as i32,
                width,
                floor,
                height: (38 + bound(a >> 9, 62) as i32).min(rs.water_depth() as i32 - 10),
            };
            count += 1;
        }
        if count < 6 {
            return None;
        }
        let (mut arch_min, mut arch_max) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
        for rib in &ribs[..count] {
            let reach = rib.length.max(rib.width) + 1;
            arch_min = (arch_min.0.min(rib.x - reach), arch_min.1.min(rib.z - reach));
            arch_max = (arch_max.0.max(rib.x + reach), arch_max.1.max(rib.z + reach));
        }
        Some(Reef { x, z, layout: Layout::new(rooms, 4, false, 7, 8), ribs, rib_count: count, arch_min, arch_max })
    }

    fn build_vault(&self, gx: i32, gz: i32) -> Option<Vault> {
        let h = mix(
            self.seed
                ^ 0x4341_5448_4544_5241 // "CATHEDRA"
                ^ mix((gx as i64 as u64).wrapping_mul(PHI))
                ^ mix((gz as i64 as u64).wrapping_mul(MUL)),
        );
        if bound(h, 100) >= 60 {
            return None;
        }
        let px = gx as i64 * VAULT_GRID as i64 + 200 + bound(h >> 11, 368);
        let pz = gz as i64 * VAULT_GRID as i64 + 200 + bound(h >> 27, 368);
        if px.abs() > 29_999_000 || pz.abs() > 29_999_000 {
            return None;
        }
        let (x, z) = (px as i32, pz as i32);
        let s = self.host.column(x as f64, z as f64);
        let t = self.climate.temperature(x as f64, z as f64);
        if !s.ocean || s.water_depth() <= 92.0 || s.water_depth() >= 430.0 || !(0.40..0.85).contains(&t) {
            return None;
        }
        let height = (130 + bound(mix(h), 151) as i32).min(s.water_depth() as i32 - 18);
        let radius = 135 + bound(mix(h ^ 13), 96) as i32;
        let angle = bound(mix(h ^ 29), 6283) as f64 / 1000.0;
        let (co, si) = (angle.pcos(), angle.psin());

        // Three chambers under the vault floor, each with a shaft to 8 under the sea.
        const OFFSETS: [(f64, f64); 3] = [(-0.29, 0.25), (0.29, 0.25), (0.0, -0.27)];
        const GROW: [i32; 3] = [5, -3, 2];
        const HALF: [i32; 3] = [22, 31, 18];
        let mut rooms = [NO_ROOM; 4];
        for (i, &(ou, ow)) in OFFSETS.iter().enumerate() {
            let (u, w) = (ou * radius as f64, ow * radius as f64);
            let rx = x + round(u * co - w * si);
            let rz = z + round(u * si + w * co);
            let a = chamber_angle(rx, rz);
            rooms[i] = Room {
                x: rx,
                z: rz,
                y: self.host.column(rx as f64, rz as f64).surface_y.floor() as i32 - 34,
                radius: 26 + radius / 12 + GROW[i],
                half_height: HALF[i] + radius / 80,
                shaft: true,
                shaft_top: SEA - 8,
                co: a.pcos(),
                si: a.psin(),
            };
        }
        Some(Vault {
            x,
            z,
            floor: s.surface_y.floor() as i32,
            radius,
            height,
            co,
            si,
            salt: mix(self.seed ^ (x as i64 as u64).wrapping_mul(PHI) ^ (z as i64 as u64).wrapping_mul(MUL)),
            chambers: Layout::new(rooms, 3, true, 9, 10),
        })
    }

    fn reefs_near(&self, x: i32, z: i32) -> impl Iterator<Item = Reef> + '_ {
        let zs = cells(z, REEF_GRID, 160, 479, REEF_REACH);
        cells(x, REEF_GRID, 160, 479, REEF_REACH)
            .flat_map(move |gx| zs.clone().filter_map(move |gz| self.reef(gx, gz)))
    }

    fn vaults_near(&self, x: i32, z: i32) -> impl Iterator<Item = Vault> + '_ {
        let zs = cells(z, VAULT_GRID, 200, 567, VAULT_REACH);
        cells(x, VAULT_GRID, 200, 567, VAULT_REACH)
            .flat_map(move |gx| zs.clone().filter_map(move |gz| self.vault(gx, gz)))
    }

    /// Java `raw(x, z)`: every layout's flooded intervals `[from, to)` in the
    /// column, less the cathedral stonework, where the sea is warm enough.
    fn raw(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let mut here = Here::new(self, x, z);
        let layouts = self.vaults_near(x, z).map(|v| v.chambers).chain(self.reefs_near(x, z).map(|r| r.layout));
        for layout in layouts {
            if layout.contains(x, z) && here.warm() {
                layout.raw(x, z, out);
            }
        }
    }

    /// Only called for ocean columns.
    pub fn reshape(&self, s: Sample, x: f64, z: f64) -> Sample {
        if !s.ocean() {
            return s;
        }
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        let mut voids: Vec<(i32, i32)> = Vec::new();
        self.raw(bx, bz, &mut voids);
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

    /// A vault's shell and stonework over the column whose top block is
    /// `floor` (Java `EpicDrownedCathedrals.column` and `EpicCathedralDetails`).
    fn vault_parts(&self, v: &Vault, x: i32, z: i32, floor: i32, emit: &mut dyn FnMut(Part)) {
        let (local_x, local_z, q) = v.local(x, z);
        if q >= 1.18 {
            return;
        }
        let radius = v.radius as f64;
        let height = v.height as f64;
        let u = local_x / radius;
        let w = local_z / (radius * 0.78);
        let ceiling = (SEA - 12).min(v.floor + (height * (1.0 - q).max(0.0).sqrt()) as i32);
        let chamber = q < 0.50;
        let lane = (u.abs() / 0.24).min(w.abs() / 0.23);
        // The intrados over the nave and the portals.
        let arch = if chamber { (1.0 - q / 0.72).max(0.0).sqrt() } else { (1.0 - lane * lane).max(0.0).sqrt() };

        // Arched ribs hang from the intrados, never filled up from the floor.
        if q < 0.86 && (chamber || lane < 1.0) {
            let intrados = (floor + 1).max(v.floor + (height * (0.38 + 0.36 * arch)) as i32);
            let spacing = (32 + bound(v.salt, 15)) as f64;
            let rib = (local_x - (local_x / spacing).round_ties_even() * spacing).abs();
            if rib < 2.8 && intrados <= ceiling && intrados > floor + 18 {
                let from = (floor + 14).max(intrados - 6 - (w.abs() * 4.0) as i32);
                let glow = w.abs() > 0.18
                    && w.abs() < 0.64
                    && (local_z.floor() as i32).wrapping_add(v.salt as i32).rem_euclid(29) < 3;
                emit(Part::Solid(from, intrados + 1));
                rib_blocks(emit, from, intrados + 1, glow);
            }
        }

        // Four nave-side supports: two whole with calcite capitals, two broken stumps.
        let mut nearest = f64::INFINITY;
        let mut broken = false;
        for sx in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let d = (local_x - sx * radius * 0.43).phypot(local_z - sz * radius * 0.78 * 0.36);
                if d < nearest {
                    nearest = d;
                    broken = (sx == sz) == (v.salt & 1 == 0);
                }
            }
        }
        if nearest < 5.5 && u.abs() > 0.13 && w.abs() > 0.13 {
            let top = if broken {
                floor + 10 + bound(v.salt >> 12, 15) as i32
            } else {
                v.floor + (height * (0.38 + 0.36 * (1.0 - q / 0.72).max(0.0).sqrt())) as i32
            }
            .min(ceiling);
            if top > floor {
                emit(Part::Solid(floor + 1, top + 1));
                if !broken {
                    emit(Part::Block((floor + 1).max(top - 3), top + 1, CALCITE));
                }
            }
        }

        // Buttresses broaden the outer feet between the four portals.
        let radial = q.sqrt();
        if radial > 0.72 && radial < 1.075 && (w.patan2(u) * 2.0).pcos().abs() < 0.065 {
            let top = (SEA - 12).min(v.floor + (height * 0.48 * (1.09 - radial) / 0.37) as i32);
            if top > floor {
                emit(Part::Solid(floor + 1, top + 1));
            }
        }

        // Low rubble clusters round the broken supports.
        if broken && nearest < 24.0 && nearest > 5.0 && u.abs() > 0.16 && w.abs() > 0.16 {
            let (gx, gz) = (x.div_euclid(14), z.div_euclid(14));
            let h = mix(v.salt ^ (gx as i64 as u64).wrapping_mul(PHI) ^ (gz as i64 as u64).wrapping_mul(MUL));
            if bound(h, 100) < 48 {
                let rx = gx * 14 + 3 + bound(h >> 12, 8) as i32;
                let rz = gz * 14 + 3 + bound(h >> 27, 8) as i32;
                let d = ((x - rx) as f64).phypot((z - rz) as f64) / (3 + bound(h >> 39, 4)) as f64;
                if d < 1.0 {
                    let tall = (((2 + bound(h >> 45, 6)) as f64 * (1.0 - d * d).sqrt()) as i32).max(1);
                    emit(Part::Solid(floor + 1, floor + tall + 1));
                    emit(Part::Block(floor + 1, floor + tall + 1, if h & 3 == 0 { CALCITE } else { TUFF }));
                }
            }
        }

        // The shell: a dome over an open nave, crossing aisles and four portals.
        if q < 1.0 {
            let top = (SEA - 12).min(v.floor + (height * (1.0 - q).sqrt()) as i32);
            if top > floor + 3 {
                let mut bottom = floor + 1;
                if chamber || lane < 1.0 {
                    bottom = bottom.max(v.floor + (height * (0.38 + 0.36 * arch)) as i32);
                }
                if bottom <= top {
                    emit(Part::Solid(bottom, top + 1));
                    match (top + bound(self.seed, 23) as i32).div_euclid(19).rem_euclid(7) {
                        0 => emit(Part::Block(bottom, top + 1, CALCITE)),
                        1 => emit(Part::Block(bottom, top + 1, TUFF)),
                        _ => {}
                    }
                }
            }
        }
    }
}

/// A rib's exposed underside is sea lantern when it glows, then calcite.
fn rib_blocks(emit: &mut dyn FnMut(Part), from: i32, to: i32, glow: bool) {
    if to <= from {
        return;
    }
    let mut from = from;
    if glow {
        let split = to.min(from + 2);
        emit(Part::Block(from, split, SEA_LANTERN));
        from = split;
    }
    if to > from {
        emit(Part::Block(from, to, CALCITE));
    }
}

/// One reef rib's arch over the column whose top block is `floor`.
fn arch_parts(reef: &Reef, rib: &Rib, x: i32, z: i32, floor: i32, emit: &mut dyn FnMut(Part)) {
    let (u, v) = rib.local(x, z);
    let q = u * u + v * v;
    if q >= 1.0 {
        return;
    }
    let height = rib.height as f64;
    let top = (SEA - 10).min(rib.floor + (height * (0.50 + 0.50 * (1.0 - q).sqrt())) as i32);
    let from = if u.abs() > 0.58 { floor + 1 } else { (floor + 1).max(rib.floor + (height * 0.55) as i32) };
    if top > floor + 2 && from <= top {
        emit(Part::Solid(from, top + 1));
        match (top + reef.x).div_euclid(17).rem_euclid(8) {
            0 => emit(Part::Block(from, top + 1, CALCITE)),
            1 | 2 => emit(Part::Block(from, top + 1, TUFF)),
            _ => {}
        }
    }
}

impl Layout {
    fn new(rooms: [Room; 4], count: usize, cathedral: bool, link_width: i32, link_half: i32) -> Self {
        let (mut min, mut max) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
        for r in &rooms[..count] {
            let reach = if cathedral {
                let along = r.radius as f64 * 1.42;
                (along * 0.96 + (r.radius as f64 * 0.38).max(12.0)).ceil() as i32 + 2
            } else {
                r.radius + 1
            }
            .max(link_width + 3)
            .max(10);
            min = (min.0.min(r.x - reach), min.1.min(r.z - reach));
            max = (max.0.max(r.x + reach), max.1.max(r.z + reach));
        }
        Self { rooms, count, cathedral, link_width, link_half, min, max }
    }

    pub fn rooms(&self) -> &[Room] {
        &self.rooms[..self.count]
    }

    fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.min.0 && x <= self.max.0 && z >= self.min.1 && z <= self.max.1
    }

    /// Each tunnel with the distance of (x, z) from it and the fraction along it.
    fn links(&self, x: i32, z: i32) -> impl Iterator<Item = (&Room, &Room, f64, f64)> + '_ {
        let rooms = self.rooms();
        (0..rooms.len()).filter_map(move |i| {
            let (a, b) = (&rooms[i], &rooms[(i + 1) % rooms.len()]);
            let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
            let len = dx * dx + dz * dz;
            if len == 0.0 {
                return None;
            }
            let (px, pz) = ((x - a.x) as f64, (z - a.z) as f64);
            let t = ((px * dx + pz * dz) / len).clamp(0.0, 1.0);
            Some((a, b, (px - t * dx).phypot(pz - t * dz), t))
        })
    }

    /// The flooded intervals `[from, to)` of this layout's rooms, alcoves,
    /// shafts and tunnels in the column (x, z).
    pub fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        for (index, r) in self.rooms().iter().enumerate() {
            let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
            let d = dx.phypot(dz);
            let mut q = d / r.radius as f64;
            if self.cathedral {
                let (u, w) = (dx * r.co + dz * r.si, -dx * r.si + dz * r.co);
                let (rx, rz) = (r.radius as f64 * X_SCALE[index], r.radius as f64 * Z_SCALE[index]);
                q = (u * u / (rx * rx) + w * w / (rz * rz)).sqrt();
                // Two side alcoves share the room's water; their centres vary
                // in height but their openings overlap the room.
                let ar = (r.radius as f64 * 0.38).max(12.0);
                for side in [-1, 1] {
                    let au = (u - side as f64 * rx * 0.96) / ar;
                    let aw = w / (ar * 0.86);
                    let aq = au * au + aw * aw;
                    if aq < 1.0 {
                        let half = ((10 + 2 * index as i32) as f64 * (1.0 - aq).sqrt()).floor() as i32;
                        let y = r.y + side * (index as i32 + 2);
                        if half > 0 {
                            out.push((y - half, y + half + 1));
                        }
                    }
                }
            }
            if q < 1.0 {
                let half = (r.half_height as f64 * (1.0 - q * q).sqrt()).floor() as i32;
                if half > 0 {
                    out.push((r.y - half, r.y + half + 1));
                }
            }
            let shaft = 6 + (r.x + r.z).rem_euclid(3);
            if r.shaft && d < shaft as f64 && r.shaft_top > r.y - r.half_height {
                out.push((r.y - r.half_height, r.shaft_top));
            }
        }
        let width = self.link_width as f64;
        for (a, b, dist, t) in self.links(x, z) {
            if dist >= width {
                continue;
            }
            let y = round(a.y as f64 + (b.y - a.y) as f64 * t);
            let half = ((self.link_half as f64 * (1.0 - dist * dist / (width * width)).sqrt()).floor() as i32).max(1);
            out.push((y - half, y + half + 1));
        }
    }

    /// Java `reserved`: shaft and tunnel mouths keep clear of stonework.
    fn reserved(&self, x: i32, z: i32) -> bool {
        self.rooms().iter().any(|r| r.shaft && ((x - r.x) as f64).phypot((z - r.z) as f64) < 9.0)
            || self.links(x, z).any(|(_, _, dist, _)| dist < (self.link_width + 2) as f64)
    }

    /// A cathedral's chamber stonework `[from, to)`: calcite roof ribs, tuff
    /// columns and tuff mounds (Java `EpicOceanPassages.details`).
    fn details(&self, x: i32, z: i32, emit: &mut dyn FnMut(Part)) {
        if !self.cathedral || self.reserved(x, z) {
            return;
        }
        for (index, r) in self.rooms().iter().enumerate() {
            let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
            let radius = r.radius as f64;
            let u = (dx * r.co + dz * r.si) / (radius * X_SCALE[index]);
            let w = (-dx * r.si + dz * r.co) / (radius * Z_SCALE[index]);
            let q = u * u + w * w;
            if q <= 0.12 || q >= 0.97 {
                continue;
            }
            let half = (r.half_height as f64 * (1.0 - q).sqrt()).floor() as i32;
            let (bed, roof) = (r.y - half, r.y + half);
            let rib = (w.patan2(u) * 3.0 + index as f64 * 0.53).psin().abs();
            if q > 0.30 && rib < 0.10 && roof > r.y + 5 {
                let glow = (x.div_euclid(3) + z.div_euclid(3) + index as i32).rem_euclid(5) == 0;
                rib_blocks(emit, (r.y + 4).max(roof - 4), roof + 1, glow);
            }
            let column = ((u - 0.60) * radius)
                .phypot((w - 0.18) * radius)
                .min(((u + 0.60) * radius).phypot((w + 0.18) * radius));
            if column < 2.8 && half > 7 {
                emit(Part::Block(bed, (r.y - 2).min(bed + 6 + index as i32 * 2), TUFF));
            }
            let (cx, cz) = (x.div_euclid(12), z.div_euclid(12));
            let h = mix(
                (cx as i64 as u64).wrapping_mul(PHI)
                    ^ (cz as i64 as u64).wrapping_mul(MUL)
                    ^ (r.x as i64 as u64).wrapping_mul(31)
                    ^ r.z as i64 as u64,
            );
            if q > 0.55 && bound(h, 7) == 0 {
                let mx = cx * 12 + 4 + ((h >> 12) & 3) as i32;
                let mz = cz * 12 + 4 + ((h >> 17) & 3) as i32;
                let d = ((x - mx) as f64).phypot((z - mz) as f64);
                if d < 3.5 {
                    emit(Part::Block(bed, bed + 1 + ((1.0 - d / 3.5) * 4.0) as i32, TUFF));
                }
            }
        }
    }

    /// Java `raw`: the flooded intervals, less a cathedral's stonework.
    fn raw(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let start = out.len();
        self.voids(x, z, out);
        if !self.cathedral || out.len() == start {
            return;
        }
        let mut solid: Vec<(i32, i32)> = Vec::new();
        self.details(x, z, &mut |part| {
            if let Part::Block(from, to, _) = part {
                if to > from {
                    solid.push((from, to));
                }
            }
        });
        for gap in solid {
            subtract(out, start, gap);
        }
    }
}

/// Removes the half-open `gap` from the half-open runs `runs[start..]`.
fn subtract(runs: &mut Vec<(i32, i32)>, start: usize, (gap_from, gap_to): (i32, i32)) {
    let mut i = start;
    while i < runs.len() {
        let (from, to) = runs[i];
        if gap_to <= from || gap_from >= to {
            i += 1;
            continue;
        }
        runs.swap_remove(i);
        if from < gap_from {
            runs.push((from, gap_from));
        }
        if gap_to < to {
            runs.push((gap_to, to));
        }
    }
}

impl super::Features for OceanPassages {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let mut here = Here::new(self, x, z);
        let mut push = |part: Part| {
            if let Part::Solid(from, to) = part {
                if to > from {
                    out.push((from, to - 1));
                }
            }
        };
        for v in self.vaults_near(x, z) {
            if v.local(x, z).2 >= 1.18 {
                continue;
            }
            let col = here.column();
            if col.ocean {
                self.vault_parts(&v, x, z, col.surface_y.floor() as i32, &mut push);
            }
        }
        for reef in self.reefs_near(x, z) {
            if !reef.arches_hold(x, z) {
                continue;
            }
            for rib in reef.ribs() {
                let (u, v) = rib.local(x, z);
                if u * u + v * v >= 1.0 {
                    continue;
                }
                let col = here.column();
                if col.ocean && here.temperature() >= 0.40 {
                    arch_parts(&reef, rib, x, z, col.surface_y.floor() as i32, &mut push);
                }
            }
        }
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let start = out.len();
        self.raw(x, z, out);
        // Java's half-open runs, inclusive here.
        for run in &mut out[start..] {
            run.1 -= 1;
        }
    }

    fn details(&self, x: i32, z: i32, _floor: i32, out: &mut Vec<Band>) {
        let mut here = Here::new(self, x, z);
        // The vault and arch materials follow their solids, on the same plain
        // sea floor, and keep clear of the flooded voids (a shaft through the
        // vault roof stays open).
        let mut stone: Vec<(i32, i32, &'static str)> = Vec::new();
        let mut keep = |part: Part| {
            if let Part::Block(from, to, block) = part {
                if to > from {
                    stone.push((from, to, block));
                }
            }
        };
        for v in self.vaults_near(x, z) {
            // The chamber stonework lies inside the chambers' own voids.
            if v.chambers.contains(x, z) && here.warm() {
                v.chambers.details(x, z, &mut |part| {
                    if let Part::Block(from, to, block) = part {
                        if to > from {
                            out.push(Band { from, to: to - 1, block });
                        }
                    }
                });
            }
            if v.local(x, z).2 < 1.18 {
                let col = here.column();
                if col.ocean {
                    self.vault_parts(&v, x, z, col.surface_y.floor() as i32, &mut keep);
                }
            }
        }
        for reef in self.reefs_near(x, z) {
            if !reef.arches_hold(x, z) {
                continue;
            }
            for rib in reef.ribs() {
                let (u, v) = rib.local(x, z);
                if u * u + v * v >= 1.0 {
                    continue;
                }
                let col = here.column();
                if col.ocean && here.temperature() >= 0.40 {
                    arch_parts(&reef, rib, x, z, col.surface_y.floor() as i32, &mut keep);
                }
            }
        }
        if stone.is_empty() {
            return;
        }
        let mut voids = Vec::new();
        self.raw(x, z, &mut voids);
        let mut runs = Vec::new();
        for (from, to, block) in stone {
            runs.clear();
            runs.push((from, to));
            for &gap in &voids {
                subtract(&mut runs, 0, gap);
            }
            out.extend(runs.iter().map(|&(from, to)| Band { from, to: to - 1, block }));
        }
    }
}
