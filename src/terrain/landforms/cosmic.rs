//! Cosmic regions: four otherworldly provinces, Tempest Crown, Violet Drift,
//! Eclipse Gardens and Aurora Reach (Java `EpicCosmicRegions`).
//!
//! Provinces sit on a 12,288-block grid, one candidate per cell 1,800-10,499
//! blocks into it along both axes, each kind with equal odds. A site is a
//! circle 850-1,200 blocks in radius whose centre is dry land between Y 230 and
//! 650 with no sea on any of its nine rim samples. It keeps clear of every
//! Grand Canyon (radius + 4,200 blocks), Stone Spires and Primeval Basin
//! province, and of the region layout sites, karst province and starfall basin
//! of its own cell (all radii + 100). It owns columns inside 94% of its radius
//! and fades into the land over its outer 23% and away from riparian banks.
//!
//! - Tempest Crown: a dome rising 290 blocks above the centre height at its
//!   middle, topped by sharp crags up to 115 blocks; tempest stone with
//!   charged fulgurite spots.
//! - Violet Drift: a basin sunk 45 blocks with +/-24 block swells; drift stone
//!   with anchor crystal spots.
//! - Eclipse Gardens: a hollow sunk 18 blocks with +/-22 block swells; grass,
//!   with bare calcite inside 18% of the radius and on the boulders.
//! - Aurora Reach: a plateau 35 blocks up, cut into 24-block terraces by a
//!   +/-185 block wave field; aurora opalstone with null prism spots.
//!
//! Every kind adds its theme's relief (rolling hills, shoulders, grain and
//! embedded 6-13 block boulders) faded out within 65-161 blocks of the centre,
//! where the Java landmark stood. Mineral spots are discs 5 blocks across: one
//! candidate per 96-block cell, one cell in eleven.
//!
//! **Shapes and decoration** (Java `details`, inside 90% of the radius). Drift's
//! four suspended terraces are `solids`: ellipses of radius 95-149 blocks
//! (82% of that across the other axis), 7-32 blocks thick, their tops at the
//! centre height + 80, 114, 148 and 182, one 10% of the radius from the centre
//! and three at 36%. The rest are `details`, over the land's top block:
//!
//! - Tempest: a deepslate ring of radius 29, from 3 below the ground to 11
//!   above, with two gaps; a tinted-glass fulgurite pad (a diamond 23 across);
//!   fulgurite spires 5-14 high and 7 across, one per 96-block cell, one cell
//!   in seven.
//! - Drift: on each terrace a 4-deep water lake lined with clay inside 23% of
//!   it and a purpur lip 5 blocks proud around it (23-36%); one amethyst
//!   anchor crystal in 997 columns of its outer ring; rooted-dirt roots 8-23
//!   long hanging under it every 19 by 17 blocks. A causeway of 42 purpur
//!   steps (7 across, 4 deep) spirals four fifths of a turn, from 225 blocks
//!   out to 35, in to the first terrace, from the basin floor to its top.
//! - Eclipse: an enclosed spring at the centre: a calcite basin 39 across,
//!   2 blocks proud, walled 8 high from 16 blocks out with a sea-lantern crown
//!   (two gaps), lantern cross on the floor, 7 deep in water. Birch-wood trees
//!   16-27 high with pale oak leaf crowns 22 across, branch arms and hanging
//!   fringes, one per 48-block cell in three of four, kept 48 blocks from the
//!   spring; white tulips on one grass column in 41, 35 blocks out.
//! - Aurora: a prismarine arch 7 wide along the province axis, a half-circle of
//!   radius 55 springing 15 blocks over the centre height, its legs (|u| >
//!   50) grounded, a crying-obsidian keystone, and a floating crying-obsidian
//!   lens (a diamond 21 by 29) under the crown; two-block crying-obsidian
//!   clusters on the null-prism spots.
//!
//! Stand-ins for blocks not ported yet: tempest stone deepslate, charged
//! fulgurite tinted glass, drift stone purpur, anchor crystal amethyst,
//! eclipse bark birch wood, eclipse leaves pale oak leaves, aurora opalstone
//! prismarine, null prism crying obsidian. Anchored pieces (spires, trees)
//! root on this region's reshape of the plain geography, and plants and
//! crystals skip columns well below it (rivers): the Java read the river-
//! carved sample, which the regions don't hold. Sky-island and
//! volcanic-region exclusions are dropped.

use std::f64::consts::PI;

use super::super::fmath::Portable;
use super::super::geography::{Column, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::karst::KarstCenotes;
use super::spires::{self, StoneSpires};
use super::starfall::StarfallBasins;
use super::thermal::RegionLayout;
use super::{basins, bound, canyon, cell, dry, key, smooth, Band};

pub const GRID: i32 = 12_288;
/// In Java code order (120-127), two per kind: `tempest_stone` and its
/// `fulgurite` spots; `drift_stone` and its `anchor_crystal` spots;
/// `eclipse_grass` and its exposed `eclipse_calcite`; `aurora_opal` and its
/// `null_prism` spots.
pub const MATERIALS: &[&str] = &[
    "tempest_stone",
    "fulgurite",
    "drift_stone",
    "anchor_crystal",
    "eclipse_grass",
    "eclipse_calcite",
    "aurora_opal",
    "null_prism",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tempest,
    Drift,
    Eclipse,
    Aurora,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Tempest, Kind::Drift, Kind::Eclipse, Kind::Aurora];

    /// The Java biome path of the kind.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Tempest => "tempest_crown",
            Kind::Drift => "violet_drift",
            Kind::Eclipse => "eclipse_gardens",
            Kind::Aurora => "aurora_reach",
        }
    }

    fn theme(self) -> Theme {
        match self {
            Kind::Tempest => Theme::Tempest,
            Kind::Drift => Theme::Drift,
            Kind::Eclipse => Theme::Eclipse,
            Kind::Aurora => Theme::Aurora,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub kind: Kind,
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub base_y: i32,
    pub salt: u64,
    pub angle: f64,
    /// Top solid block of the levelled centre (Java `anchorY`).
    pub anchor_y: i32,
    /// Violet Drift's suspended terraces and causeway.
    pub drift: Option<Drift>,
}

impl Region {
    /// Distance from the centre: 1 at the edge.
    pub fn radial(&self, x: i32, z: i32) -> f64 {
        ((x - self.x) as f64).phypot((z - self.z) as f64) / self.radius as f64
    }
}

/// One of Violet Drift's suspended terraces: an ellipse `radius` blocks along
/// x and 82% of that along z, whose flat top is at `top_y`.
#[derive(Clone, Copy, Debug)]
pub struct Terrace {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub top_y: i32,
    pub salt: u64,
}

impl Terrace {
    /// The terrace's slab over column (x, z), `(bottom, top)` inclusive, and
    /// the column's elliptic distance from its centre (1 at the rim).
    fn slab(&self, x: i32, z: i32) -> Option<(i32, i32, f64)> {
        let (rx, rz) = (self.radius as f64, self.radius as f64 * 0.82);
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        if dx.abs() >= rx || dz.abs() >= rz {
            return None;
        }
        let d = (dx / rx).phypot(dz / rz);
        if d >= 1.0 {
            return None;
        }
        let top = self.top_y + (8.0 * d.powi(3)) as i32;
        let bottom = top - 7 - (25.0 * (1.0 - d * d).sqrt()) as i32;
        Some((bottom, top, d))
    }
}

/// Violet Drift's four terraces and the 42 causeway steps `[x, z, y]` that
/// spiral up to the first.
#[derive(Clone, Copy, Debug)]
pub struct Drift {
    pub terraces: [Terrace; 4],
    pub steps: [[i32; 3]; 42],
}

impl Drift {
    fn plan(h: u64, x: i32, z: i32, radius: i32, base: i32, angle: f64) -> Self {
        let terraces: [Terrace; 4] = std::array::from_fn(|i| {
            let a = angle + i as f64 * PI / 2.0;
            let distance = radius as f64 * if i == 0 { 0.10 } else { 0.36 };
            Terrace {
                x: x + (a.pcos() * distance) as i32,
                z: z + (a.psin() * distance) as i32,
                radius: 95 + bound(mix(h.wrapping_add(i as u64 * 1193)), 55) as i32,
                top_y: base + 80 + i as i32 * 34,
                salt: mix(h.wrapping_add(i as u64 * 7933)),
            }
        });
        let first = terraces[0];
        let steps = std::array::from_fn(|i| {
            let t = i as f64 / 41.0;
            let a = angle + t * PI * 1.6;
            let reach = 190.0 * (1.0 - t) + 35.0;
            let y = (base as f64 - 43.0 + t * (first.top_y - base + 43) as f64 + 0.5).floor() as i32;
            [first.x + (a.pcos() * reach) as i32, first.z + (a.psin() * reach) as i32, y]
        });
        Self { terraces, steps }
    }
}

pub struct CosmicRegions {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    spires: StoneSpires,
    karst: KarstCenotes,
    starfall: StarfallBasins,
    sites: Memo<(i32, i32), Option<Region>>,
    /// Ground under spire and tree anchors.
    roots: Memo<(i32, i32), Option<i32>>,
}

impl CosmicRegions {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            layout: RegionLayout::new(seed, host),
            spires: StoneSpires::new(seed, host),
            karst: KarstCenotes::new(seed, host),
            starfall: StarfallBasins::new(seed, host),
            sites: Memo::new(256),
            roots: Memo::new(4096),
        }
    }

    /// The older provinces cosmic sites keep clear of, shared with the
    /// frontier regions.
    pub fn layout(&self) -> &RegionLayout {
        &self.layout
    }

    pub fn spires(&self) -> &StoneSpires {
        &self.spires
    }

    pub fn karst(&self) -> &KarstCenotes {
        &self.karst
    }

    pub fn starfall(&self) -> &StarfallBasins {
        &self.starfall
    }

    pub fn cell(&self, gx: i32, gz: i32) -> Option<Region> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Region> {
        let h = mix(
            self.seed
                ^ 0x434F_534D_4943_4249
                ^ mix((gx as i64).wrapping_mul(713_927) as u64)
                ^ mix((gz as i64).wrapping_mul(293_701) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 1800 + bound(h, 8700);
        let zz = gz as i64 * GRID as i64 + 1800 + bound(h >> 23, 8700);
        if xx.abs() > 29_970_000 || zz.abs() > 29_970_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 850 + bound(h >> 42, 351) as i32;
        // The Java centre check read the river-carved sample; the plain
        // geography has no rivers, so only the sea rules a site out here.
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.water_depth() > 0.0 || centre.surface_y < 230.0 || centre.surface_y > 650.0 {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        let near = |ox: i32, oz: i32, limit: i32| ((ox - x) as f64).phypot((oz - z) as f64) < limit as f64;
        if self.layout.cell(gx, gz).into_iter().flatten().any(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if self.karst.province(gx, gz).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if self.starfall.basin(gx, gz).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
            return None;
        }
        if !clear_of_first_generation(&self.spires, x, z, radius) {
            return None;
        }
        let kind = Kind::ALL[bound(h >> 13, 4) as usize];
        let angle = bound(h >> 19, 6283) as f64 / 1000.0;
        let base_y = centre.surface_y as i32;
        let offset = match kind {
            Kind::Tempest => 290,
            Kind::Drift => -45,
            Kind::Eclipse => -18,
            Kind::Aurora => 107,
        };
        let anchor_y = top((base_y + offset) as f64);
        let drift = (kind == Kind::Drift).then(|| Drift::plan(h, x, z, radius, base_y, angle));
        Some(Region { kind, x, z, radius, base_y, salt: h, angle, anchor_y, drift })
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Region> {
        self.cell(cell(x, GRID), cell(z, GRID))
    }

    /// The region owning (x, z): inside 94% of its radius.
    pub fn at(&self, x: i32, z: i32) -> Option<Region> {
        self.region(x, z).filter(|r| r.radial(x, z) < 0.94)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.at(x, z).is_some()
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(r) = self.region(x, z) else { return s };
        let d = r.radial(x, z);
        if d >= 1.0 {
            return s;
        }
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let base = r.base_y as f64;
        let mut target = match r.kind {
            Kind::Tempest => {
                base + 290.0 * (1.0 - d).max(0.0).ppow(0.65)
                    + 115.0 * ((u / 83.0).psin() * (w / 109.0).pcos()).abs().powi(3)
            }
            Kind::Drift => base - 45.0 + 24.0 * (u / 175.0).psin() * (w / 190.0).pcos(),
            Kind::Eclipse => base - 18.0 + 22.0 * (u / 210.0).psin() * (w / 245.0).pcos(),
            Kind::Aurora => {
                base + 35.0 + ((110.0 * (u / 220.0).psin() + 75.0 * (w / 270.0).pcos()) / 24.0).floor() * 24.0
            }
        };
        target += relief(r.kind.theme(), r.salt, x, z, u, w, dx.phypot(dz) - 65.0);
        let blend = smooth((1.0 - d) / 0.23) * (1.0 - smooth(s.riparian / 0.55));
        let y = s.floor_y + (target - s.floor_y) * blend;
        // Dry ground that keeps the river bookkeeping of the column under it.
        let mut out = dry(&s, y);
        out.river = s.river;
        out.sediment = s.sediment;
        out.delta = s.delta;
        out.riparian = s.riparian;
        out.ravine = s.ravine;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let r = self.at(x, z)?;
        let first = 2 * r.kind as u8;
        if r.kind == Kind::Eclipse {
            let exposed = r.radial(x, z) < 0.18 || boulder(r.salt, x, z) > 2.5;
            return Some(first + exposed as u8);
        }
        Some(first + self.spot(x, z) as u8)
    }

    /// Whether (x, z) lies on a mineral spot: a disc 5 blocks across, one
    /// candidate per 96-block cell, one cell in eleven.
    fn spot(&self, x: i32, z: i32) -> bool {
        let (gx, gz) = (cell(x, 96), cell(z, 96));
        let h = mix(
            self.seed
                ^ 0x434F_534D_4943_4F52
                ^ mix((gx as i64).wrapping_mul(31_723) as u64)
                ^ mix((gz as i64).wrapping_mul(71_933) as u64),
        );
        let px = gx * 96 + 16 + bound(h, 64) as i32;
        let pz = gz * 96 + 16 + bound(h >> 28, 64) as i32;
        bound(h, 11) == 0 && ((x - px) as f64).phypot((z - pz) as f64) < 2.5
    }

    /// The top solid block at (x, z) when this region alone reshapes the plain
    /// geography (Java `floor(x, z)`), or `None` over the sea.
    fn ground(&self, x: i32, z: i32) -> Option<i32> {
        let col = self.host.column(x as f64, z as f64);
        (!col.ocean).then(|| top(self.reshape(plain(col), x, z).floor_y))
    }

    /// [`Self::ground`] under a spire or tree anchor, memoised.
    fn root(&self, x: i32, z: i32) -> Option<i32> {
        self.roots.get_or_compute(key(x, z), || self.ground(x, z))
    }

    /// Whether the column's top block `floor` is the region's dry ground: not
    /// a river bed or a bank well below it.
    fn on_land(&self, x: i32, z: i32, floor: i32) -> bool {
        self.ground(x, z).is_some_and(|g| floor >= g - 2)
    }

    fn tempest(&self, r: &Region, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let distance = dx.phypot(dz);
        if (distance - 29.0).abs() < 2.5 {
            let a = dz.patan2(dx);
            if (a - 0.75).abs() > 0.24 && (a + 2.35).abs() > 0.20 {
                add(out, floor - 3, floor + 12, TEMPEST_STONE);
            }
        }
        if dx.abs() + dz.abs() < 12.0 {
            add(out, floor, floor + 2, FULGURITE);
        }
        // Fulgurite spires: one candidate per 96-block cell, one cell in seven.
        for gx in cell(x - 4, 96)..=cell(x + 4, 96) {
            for gz in cell(z - 4, 96)..=cell(z + 4, 96) {
                let h = mix(
                    self.seed
                        ^ 0x5354_4F52_4D53_5049
                        ^ mix((gx as i64).wrapping_mul(7319) as u64)
                        ^ mix((gz as i64).wrapping_mul(1973) as u64),
                );
                if bound(h, 7) != 0 {
                    continue;
                }
                let tx = gx * 96 + 16 + bound(h, 64) as i32;
                let tz = gz * 96 + 16 + bound(h >> 25, 64) as i32;
                if (x - tx).abs() > 3 || (z - tz).abs() > 3 {
                    continue;
                }
                let d = ((x - tx) as f64).phypot((z - tz) as f64);
                if d > 3.0 || self.at(tx, tz).is_none() {
                    continue;
                }
                let Some(root) = self.root(tx, tz) else { continue };
                let height = 5 + bound(h >> 41, 10) as i32 - (d * 3.0) as i32;
                add(out, floor.min(root) - 3, root + height, FULGURITE);
            }
        }
    }

    fn drift(&self, drift: &Drift, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        for t in &drift.terraces {
            let Some((bottom, top, d)) = t.slab(x, z) else { continue };
            // Small lakes inside a continuous raised lip; the slab is a solid.
            if d < 0.23 {
                add(out, t.top_y - 3, t.top_y, CLAY);
                add(out, t.top_y, t.top_y + 4, WATER);
            } else if d < 0.36 {
                add(out, t.top_y - 2, t.top_y + 6, DRIFT_STONE);
            }
            let grain = mix(t.salt ^ (x as i64).wrapping_mul(73_133) as u64 ^ (z as i64).wrapping_mul(29_123) as u64);
            if d > 0.42 && d < 0.82 && bound(grain, 997) == 0 {
                add(out, top + 1, top + 4, ANCHOR_CRYSTAL);
            }
            // Tapering roots hang under the terrace.
            if (x - t.x).rem_euclid(19) == 0 && (z - t.z).rem_euclid(17) == 0 {
                add(out, bottom - 8 - bound(grain, 16) as i32, bottom, ROOTED_DIRT);
            }
        }
        let first = drift.terraces[0];
        if (x - first.x).abs() > 230 || (z - first.z).abs() > 230 {
            return;
        }
        for (i, &[px, pz, y]) in drift.steps.iter().enumerate() {
            if (x - px).abs() > 3 || (z - pz).abs() > 3 || ((x - px) as f64).phypot((z - pz) as f64) > 3.0 {
                continue;
            }
            add(out, if i == 0 { floor.min(y) - 4 } else { y - 3 }, y + 1, DRIFT_STONE);
        }
    }

    fn eclipse(&self, r: &Region, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let distance = dx.phypot(dz);
        // An enclosed spring with solid pale walls and a lit floor.
        let root = r.anchor_y;
        if distance < 20.0 {
            add(out, floor.min(root) - 5, root + 3, CALCITE);
            if distance >= 16.0 {
                add(out, root + 3, root + 11, CALCITE);
                let mark = dz.patan2(dx);
                if distance > 18.0 && (mark - 0.75).abs() > 0.24 && (mark + 2.35).abs() > 0.20 {
                    add(out, root + 10, root + 11, SEA_LANTERN);
                }
            } else {
                if dx.abs() + dz.abs() < 12.0 && (dx.abs() < 2.0 || dz.abs() < 2.0) {
                    add(out, root + 2, root + 3, SEA_LANTERN);
                }
                add(out, root + 3, root + 10, WATER);
            }
        }
        // Trees: one candidate per 48-block cell, three cells in four.
        for gx in cell(x - 12, 48)..=cell(x + 12, 48) {
            for gz in cell(z - 12, 48)..=cell(z + 12, 48) {
                let h = mix(
                    self.seed
                        ^ 0x4543_4C49_5053_454C
                        ^ mix((gx as i64).wrapping_mul(8111) as u64)
                        ^ mix((gz as i64).wrapping_mul(9739) as u64),
                );
                if bound(h, 4) == 0 {
                    continue;
                }
                let tx = gx * 48 + 10 + bound(h, 28) as i32;
                let tz = gz * 48 + 10 + bound(h >> 24, 28) as i32;
                if (x - tx).abs() > 11 || (z - tz).abs() > 11 {
                    continue;
                }
                let d = ((x - tx) as f64).phypot((z - tz) as f64);
                if d > 11.0 || ((tx - r.x) as f64).phypot((tz - r.z) as f64) < 48.0 || self.at(tx, tz).is_none() {
                    continue;
                }
                let Some(root) = self.root(tx, tz) else { continue };
                let height = 16 + bound(h >> 41, 12) as i32;
                if d < 1.5 {
                    add(out, root.min(floor) - 6, root + height + 1, ECLIPSE_BARK);
                }
                let lift = (3.0 * (d / 11.0).powi(2)) as i32;
                let crown_low = (floor + 1).max(root + height - 5 + lift);
                add(out, crown_low, root + height + 3 - lift, ECLIPSE_LEAVES);
                // Pale branch arms meet the bole and carry the crown.
                if d < 9.0 && ((x - tx).abs() <= 1 || (z - tz).abs() <= 1) {
                    let branch = root + height - 7 + (d / 3.0) as i32;
                    add(out, (floor + 1).max(branch), branch + 2, ECLIPSE_BARK);
                }
                let fringe = mix(h ^ (x as i64).wrapping_mul(39_317) as u64 ^ (z as i64).wrapping_mul(17_939) as u64);
                if d > 7.0 && bound(fringe, 7) == 0 {
                    let low = (floor + 3).max(root + height - 11 - bound(fringe >> 33, 5) as i32);
                    add(out, low, crown_low + 1, ECLIPSE_LEAVES);
                }
            }
        }
        let grain = mix(self.seed ^ (x as i64).wrapping_mul(83_177) as u64 ^ (z as i64).wrapping_mul(91_933) as u64);
        // Not on the bare calcite (the centre and the boulders).
        if distance > 35.0
            && bound(grain, 41) == 0
            && r.radial(x, z) >= 0.18
            && boulder(r.salt, x, z) <= 2.5
            && self.on_land(x, z, floor)
        {
            add(out, floor + 1, floor + 2, WHITE_TULIP);
        }
    }

    fn aurora(&self, r: &Region, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        if dx.abs() < 62.0 && dz.abs() < 62.0 {
            let (co, si) = (r.angle.pcos(), r.angle.psin());
            let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
            if w.abs() <= 3.0 && u.abs() < 58.0 {
                let root = r.anchor_y;
                let shoulder = (55.0 * 55.0 - u * u).max(0.0).sqrt();
                let high = root + 15 + shoulder as i32;
                let low = if u.abs() > 50.0 { floor.min(root) - 6 } else { high - 5 };
                add(out, low, high + 1, AURORA_OPAL);
                if u.abs() < 2.0 {
                    add(out, high - 8, high + 3, NULL_PRISM);
                }
                // The floating lens: a diamond under the crown.
                if w.abs() <= 2.0 && u.abs() <= 10.0 {
                    let lens = (root + 18..=root + 46)
                        .filter(|&y| u.abs() / 10.0 + (y - root - 32).abs() as f64 / 14.0 <= 1.0);
                    let (lo, hi) = lens.fold((i32::MAX, i32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
                    add(out, lo, hi + 1, NULL_PRISM);
                }
            }
        }
        if self.spot(x, z) && self.on_land(x, z, floor) {
            add(out, floor + 1, floor + 3, NULL_PRISM);
        }
    }
}

/// A Java `[low, high)` band, kept when it holds a block.
pub(crate) fn add(out: &mut Vec<Band>, low: i32, high: i32, block: &'static str) {
    if high > low {
        out.push(Band { from: low, to: high - 1, block });
    }
}

/// The top solid block of ground at fractional height `y` (the column's
/// `floor_top - 1`).
pub(crate) fn top(y: f64) -> i32 {
    y.ceil() as i32 - 1
}

/// A plain geography column as dry ground, to ask a region's reshape for its
/// height without the rivers.
pub(crate) fn plain(col: Column) -> Sample {
    Sample {
        base: col,
        floor_y: col.surface_y,
        water_y: None,
        river: 0.0,
        lake: false,
        sediment: 0.0,
        delta: false,
        riparian: 0.0,
        ravine: 0.0,
    }
}

/// Whether a site of `radius` at (x, z) keeps clear of every Grand Canyon
/// (radius + 4,200), Stone Spires and Primeval Basin province (radii + 100).
pub(crate) fn clear_of_first_generation(spires: &StoneSpires, x: i32, z: i32, radius: i32) -> bool {
    let near = |ox: i32, oz: i32, limit: i32| ((ox - x) as f64).phypot((oz - z) as f64) < limit as f64;
    let canyons = spires.basins().canyon();
    let reach = radius + 4200;
    for a in cell(x - reach, canyon::GRID)..=cell(x + reach, canyon::GRID) {
        for b in cell(z - reach, canyon::GRID)..=cell(z + reach, canyon::GRID) {
            if canyons.province(a, b).is_some_and(|p| near(p.x, p.z, reach)) {
                return false;
            }
        }
    }
    let reach = radius + 2400;
    for a in cell(x - reach, spires::GRID)..=cell(x + reach, spires::GRID) {
        for b in cell(z - reach, spires::GRID)..=cell(z + reach, spires::GRID) {
            if spires.province(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
                return false;
            }
        }
    }
    let reach = radius + 2100;
    for a in cell(x - reach, basins::GRID)..=cell(x + reach, basins::GRID) {
        for b in cell(z - reach, basins::GRID)..=cell(z + reach, basins::GRID) {
            if spires.basins().basin(a, b).is_some_and(|p| near(p.x, p.z, radius + p.radius + 100)) {
                return false;
            }
        }
    }
    true
}

/// Java `EpicMysticalLandforms.Theme`, without Starfall (ported in
/// `starfall.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Tempest,
    Drift,
    Eclipse,
    Aurora,
    Cometveil,
    Resonant,
}

/// Java `EpicMysticalLandforms.relief`: rolling hills, shoulders, grain and
/// boulders relative to the authored surface, faded out within 96 blocks of
/// a landmark (`clearance` <= 0 at it).
pub fn relief(theme: Theme, salt: u64, x: i32, z: i32, u: f64, v: f64, clearance: f64) -> f64 {
    let phase = (salt & 1023) as f64 * (PI / 512.0);
    let hills = (u / 116.0 + phase).psin() * (v / 131.0 - phase).pcos();
    let shoulders = ((u + v) / 65.0 - phase).psin() * ((v - u) / 82.0).pcos();
    let grain = (u / 27.0 + phase).psin() * (v / 33.0).psin();
    let height = match theme {
        Theme::Tempest => 51.0 * hills.abs() + 34.0 * shoulders + 8.0 * grain,
        Theme::Drift => 36.0 * hills + 20.0 * shoulders + 5.0 * grain,
        Theme::Eclipse => 27.0 * hills + 15.0 * shoulders + 4.0 * grain,
        Theme::Aurora => 39.0 * shoulders + 16.0 * hills.abs() + 6.0 * grain,
        Theme::Cometveil => {
            27.0 * (u / 103.0 + 0.8 * (v / 95.0).psin() + phase).psin() + 14.0 * shoulders + 5.0 * grain
        }
        Theme::Resonant => 43.0 * hills + 19.0 * shoulders + 6.0 * grain,
    };
    smooth(clearance / 96.0) * (height + boulder(salt, x, z))
}

/// Java `EpicMysticalLandforms.boulder`: an embedded, irregular rock mass whose
/// envelope stays inside its 48-block cell.
pub fn boulder(salt: u64, x: i32, z: i32) -> f64 {
    let hash = mix(
        salt ^ 0x4D59_5354_4943_524F
            ^ (cell(x, 48) as i64).wrapping_mul(71_933) as u64
            ^ (cell(z, 48) as i64).wrapping_mul(39_317) as u64,
    );
    if hash & 3 == 0 {
        return 0.0;
    }
    let dx = x.rem_euclid(48) as f64 - 14.0 - ((hash >> 3) & 15) as f64;
    let dz = z.rem_euclid(48) as f64 - 14.0 - ((hash >> 11) & 15) as f64;
    if dx.abs() > 12.0 || dz.abs() > 12.0 {
        return 0.0;
    }
    let u = (dx + dz * 0.34) / (7 + ((hash >> 21) & 3)) as f64;
    let v = (dz - dx * 0.28) / (5 + ((hash >> 25) & 3)) as f64;
    let radius = u.abs().max(v.abs()) + 0.18 * u.abs().min(v.abs());
    (6 + ((hash >> 31) & 7)) as f64 * smooth(1.0 - radius)
}

const TEMPEST_STONE: &str = "minecraft:deepslate";
const FULGURITE: &str = "minecraft:tinted_glass";
const DRIFT_STONE: &str = "minecraft:purpur_block";
const ANCHOR_CRYSTAL: &str = "minecraft:amethyst_block";
const CLAY: &str = "minecraft:clay";
const WATER: &str = "minecraft:water";
const ROOTED_DIRT: &str = "minecraft:rooted_dirt";
const CALCITE: &str = "minecraft:calcite";
const SEA_LANTERN: &str = "minecraft:sea_lantern";
const ECLIPSE_BARK: &str = "minecraft:birch_wood[axis=y]";
const ECLIPSE_LEAVES: &str = "minecraft:pale_oak_leaves[persistent=true]";
const WHITE_TULIP: &str = "minecraft:white_tulip";
const AURORA_OPAL: &str = "minecraft:prismarine";
const NULL_PRISM: &str = "minecraft:crying_obsidian";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[
    TEMPEST_STONE,
    FULGURITE,
    DRIFT_STONE,
    ANCHOR_CRYSTAL,
    CLAY,
    WATER,
    ROOTED_DIRT,
    CALCITE,
    SEA_LANTERN,
    ECLIPSE_BARK,
    ECLIPSE_LEAVES,
    WHITE_TULIP,
    AURORA_OPAL,
    NULL_PRISM,
];

impl super::Features for CosmicRegions {
    /// Violet Drift's suspended terraces.
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let Some(r) = self.at(x, z) else { return };
        let Some(drift) = &r.drift else { return };
        if r.radial(x, z) > 0.90 {
            return;
        }
        for t in &drift.terraces {
            if let Some((bottom, top, _)) = t.slab(x, z) {
                out.push((bottom, top));
            }
        }
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.at(x, z) else { return };
        if r.radial(x, z) > 0.90 {
            return;
        }
        match (r.kind, &r.drift) {
            (Kind::Tempest, _) => self.tempest(&r, x, z, floor, out),
            (Kind::Drift, Some(drift)) => self.drift(drift, x, z, floor, out),
            (Kind::Drift, None) => {}
            (Kind::Eclipse, _) => self.eclipse(&r, x, z, floor, out),
            (Kind::Aurora, _) => self.aurora(&r, x, z, floor, out),
        }
    }
}
