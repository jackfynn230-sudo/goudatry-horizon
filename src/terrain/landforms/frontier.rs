//! Frontier regions: two wide wilderness provinces, Cometveil Tundra and
//! Resonant Wilds (Java `EpicFrontierRegions`).
//!
//! Provinces sit on a 16,384-block grid, one candidate per cell 1,600-14,599
//! blocks into it along both axes, each kind with equal odds. A site is a
//! circle 1,100-1,450 blocks in radius whose centre is dry land between Y 824
//! and 1,264 (old Y 220 and 660) with no sea on any of its nine rim samples. It keeps clear of every
//! region layout site, karst province, starfall basin and cosmic region in
//! reach (radii + 100), every Grand Canyon (radius + 4,200 blocks) and every
//! Stone Spires and Primeval Basin province (radii + 100). It owns columns
//! inside 94% of its radius and fades into the land over its outer 23% and
//! away from riparian banks.
//!
//! - Cometveil Tundra: a frozen upland 90 blocks above the centre height with
//!   +/-38 block swells, split by a trough up to 70 blocks deep and 160 wide
//!   that snakes +/-80 blocks across the province axis; comet froststone with
//!   rime crystal spots.
//! - Resonant Wilds: a lowland 25 blocks down with +/-24 block swells; moss
//!   with resonant crystal spots.
//!
//! Each adds its theme's relief (hills or meandering ridges, shoulders, grain
//! and 6-13 block boulders) faded out within 85-181 blocks of the centre, and
//! the centre levels to a plaza (20 blocks up on Cometveil, 25 down on
//! Resonant) flat within 45 blocks and blended out by 110. Crystal spots are
//! discs 5 blocks across: one candidate per 96-block cell, one cell in nine.
//!
//! **Decoration** (Java `details` and `FrontierShapes`, inside 90% of the
//! radius), all `details` over the land's top block, `root` being the plaza's
//! top block:
//!
//! - Cometveil: two blue-ice arches crossing over the plaza, one along each
//!   province axis, 83 long and 7 wide, their crowns at root + 57 with a
//!   rime-crystal keystone; only the legs (beyond 35 blocks) reach the
//!   ground, so the floor beneath stays open. Over them, at root + 72 to 74,
//!   a broken comet-froststone ring of radius 19 with two gaps, a rime-crystal
//!   core and a rising blue-ice comet tail. Blue-ice frost ribs 17 long and 5
//!   wide, tapering from 12-24 blocks high, with a rime-crystal tip, one per
//!   96-block cell in two of three (75 blocks off the centre, inside 85% of
//!   the radius); snow blocks on one column in eleven.
//! - Resonant: a chiming-bark ring of radius 43, 6 blocks tall with one gap,
//!   carrying nine pillars 7 across, 23, 30 or 37 blocks high with
//!   resonant-crystal tips, and a resonant-crystal cross set in the plaza.
//!   Chiming trees 28-42 high, one per 40-block cell in five of six: four
//!   branch arms 16 long rising at about 1 in 2, each with an upright
//!   amethyst fan and a resonant-crystal tip.
//! - Both: two-block crystal clusters on the crystal spots (rime crystal on
//!   Cometveil, resonant crystal on Resonant).
//!
//! The region blocks are this mod's own (`super::super::blocks::regions`),
//! as in the Java; the arches, ribs, tail and fans are vanilla blue ice and
//! amethyst there too. Tree and rib anchors root on this region's reshape of
//! the plain geography, and the snow and crystal clusters skip columns well
//! below it (rivers): the Java read the river-carved sample, which the regions
//! don't hold, and skipped wet columns outright. Sky-island and
//! volcanic-region exclusions are dropped.

use std::f64::consts::{PI, TAU};

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::cosmic::{add, clear_of_first_generation, plain, relief, top, CosmicRegions, Theme};
use super::thermal::RegionLayout;
use super::{bound, cell, dry, key, smooth, Band};

pub const GRID: i32 = 16_384;
/// In Java code order (128-131): `comet_froststone` and its `rime_crystal`
/// spots; `resonant_moss` and its `resonant_crystal` spots.
pub const MATERIALS: &[&str] = &["comet_froststone", "rime_crystal", "resonant_moss", "resonant_crystal"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cometveil,
    Resonant,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Cometveil, Kind::Resonant];

    /// The Java biome path of the kind.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Cometveil => "cometveil_tundra",
            Kind::Resonant => "resonant_wilds",
        }
    }

    /// Height of the levelled centre above the site's centre height.
    fn plaza(self) -> f64 {
        match self {
            Kind::Cometveil => 20.0,
            Kind::Resonant => -25.0,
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
    /// Top solid block of the levelled plaza (Java `anchorY`).
    pub anchor_y: i32,
}

impl Region {
    /// Distance from the centre: 1 at the edge.
    pub fn radial(&self, x: i32, z: i32) -> f64 {
        ((x - self.x) as f64).phypot((z - self.z) as f64) / self.radius as f64
    }
}

/// A chiming tree or frost rib: its base, root block, height and facing.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    x: i32,
    z: i32,
    root: i32,
    height: i32,
    cos: f64,
    sin: f64,
}

pub struct FrontierRegions {
    seed: u64,
    host: Geography,
    cosmic: CosmicRegions,
    sites: Memo<(i32, i32), Option<Region>>,
    /// Tree (`true`) and rib anchors by grid cell.
    anchors: Memo<(i32, i32, bool), Option<Anchor>>,
}

impl FrontierRegions {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            cosmic: CosmicRegions::new(seed, host),
            sites: Memo::new(256),
            anchors: Memo::new(2048),
        }
    }

    pub fn cell(&self, gx: i32, gz: i32) -> Option<Region> {
        self.sites.get_or_compute(key(gx, gz), || self.site(gx, gz))
    }

    fn site(&self, gx: i32, gz: i32) -> Option<Region> {
        let h = mix(
            self.seed
                ^ 0x4652_4F4E_5449_4552
                ^ mix((gx as i64).wrapping_mul(719_377) as u64)
                ^ mix((gz as i64).wrapping_mul(291_731) as u64),
        );
        let xx = gx as i64 * GRID as i64 + 1600 + bound(h, 13_000);
        let zz = gz as i64 * GRID as i64 + 1600 + bound(h >> 24, 13_000);
        if xx.abs() > 29_965_000 || zz.abs() > 29_965_000 {
            return None;
        }
        let (x, z) = (xx as i32, zz as i32);
        let radius = 1100 + bound(h >> 41, 351) as i32;
        // The Java centre check read the river-carved sample (and refused
        // riparian banks); the plain geography has no rivers, so only the sea
        // rules a site out here.
        let centre = self.host.column(x as f64, z as f64);
        if centre.ocean || centre.water_depth() > 0.0 || centre.surface_y < yf(220.0) || centre.surface_y > yf(660.0) {
            return None;
        }
        for dx in [-radius, 0, radius] {
            for dz in [-radius, 0, radius] {
                if self.host.column((x + dx) as f64, (z + dz) as f64).ocean {
                    return None;
                }
            }
        }
        // Whether a site of radius `other` at (ox, oz) comes within 100 blocks.
        let near = |ox: i32, oz: i32, other: i32| {
            ((ox - x) as f64).phypot((oz - z) as f64) < (radius + other + 100) as f64
        };
        // The older 12,288-block grids differ from this one: check every
        // overlapping cell, neighbours included.
        let reach = radius + 2400;
        for a in cell(x - reach, RegionLayout::GRID)..=cell(x + reach, RegionLayout::GRID) {
            for b in cell(z - reach, RegionLayout::GRID)..=cell(z + reach, RegionLayout::GRID) {
                let clash = self.cosmic.layout().cell(a, b).into_iter().flatten().any(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.karst().province(a, b).is_some_and(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.starfall().basin(a, b).is_some_and(|p| near(p.x, p.z, p.radius))
                    || self.cosmic.cell(a, b).is_some_and(|p| near(p.x, p.z, p.radius));
                if clash {
                    return None;
                }
            }
        }
        if !clear_of_first_generation(self.cosmic.spires(), x, z, radius) {
            return None;
        }
        let kind = Kind::ALL[bound(h >> 13, 2) as usize];
        let angle = bound(h >> 19, 6283) as f64 / 1000.0;
        let base_y = centre.surface_y as i32;
        let anchor_y = top(base_y as f64 + kind.plaza());
        Some(Region { kind, x, z, radius, base_y, salt: h, angle, anchor_y })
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

    /// The cosmic regions these sites keep clear of.
    pub fn cosmic(&self) -> &CosmicRegions {
        &self.cosmic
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
        let (u, v) = (dx * co + dz * si, -dx * si + dz * co);
        let base = r.base_y as f64;
        let (mut target, theme) = match r.kind {
            Kind::Cometveil => {
                let trough = 1.0 - smooth((u - 80.0 * (v / 190.0).psin()).abs() / 80.0);
                (base + 90.0 + 38.0 * (u / 165.0).psin() * (v / 225.0).pcos() - 70.0 * trough, Theme::Cometveil)
            }
            Kind::Resonant => (base - 25.0 + 24.0 * (u / 190.0).psin() * (v / 230.0).pcos(), Theme::Resonant),
        };
        let distance = dx.phypot(dz);
        target += relief(theme, r.salt, x, z, u, v, distance - 85.0);
        let plaza = 1.0 - smooth((distance - 45.0) / 65.0);
        target += (base + r.kind.plaza() - target) * plaza;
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
        Some(2 * r.kind as u8 + self.spot(x, z) as u8)
    }

    /// Whether (x, z) lies on a crystal spot: a disc 5 blocks across, one
    /// candidate per 96-block cell, one cell in nine.
    fn spot(&self, x: i32, z: i32) -> bool {
        let (gx, gz) = (cell(x, 96), cell(z, 96));
        let h = mix(
            self.seed
                ^ 0x4652_4F4E_544F_5245
                ^ mix((gx as i64).wrapping_mul(37_319) as u64)
                ^ mix((gz as i64).wrapping_mul(91_271) as u64),
        );
        let px = gx * 96 + 16 + bound(h, 64) as i32;
        let pz = gz * 96 + 16 + bound(h >> 28, 64) as i32;
        bound(h, 9) == 0 && ((x - px) as f64).phypot((z - pz) as f64) < 2.5
    }

    /// The top solid block at (x, z) when this region alone reshapes the plain
    /// geography, or `None` over the sea.
    fn ground(&self, x: i32, z: i32) -> Option<i32> {
        let col = self.host.column(x as f64, z as f64);
        (!col.ocean).then(|| top(self.reshape(plain(col), x, z).floor_y))
    }

    /// Whether the column's top block `floor` is the region's dry ground: not
    /// a river bed or a bank well below it.
    fn on_land(&self, x: i32, z: i32, floor: i32) -> bool {
        self.ground(x, z).is_some_and(|g| floor >= g - 2)
    }

    /// The chiming tree (`tree`) or frost rib of grid cell (gx, gz), if any.
    fn anchor(&self, gx: i32, gz: i32, tree: bool) -> Option<Anchor> {
        self.anchors.get_or_compute((gx, gz, tree), || self.build_anchor(gx, gz, tree))
    }

    fn build_anchor(&self, gx: i32, gz: i32, tree: bool) -> Option<Anchor> {
        let (grid, salt, odds, kind) = if tree {
            (40, 0x4841_524D_4F4E_4943, 6, Kind::Resonant)
        } else {
            (96, 0x434F_4D45_5452_4942, 3, Kind::Cometveil)
        };
        let h = mix(
            self.seed
                ^ salt
                ^ mix((gx as i64).wrapping_mul(79_133) as u64)
                ^ mix((gz as i64).wrapping_mul(39_317) as u64),
        );
        if bound(h, odds) == 0 {
            return None;
        }
        let x = gx * grid + 10 + bound(h, grid as u64 - 20) as i32;
        let z = gz * grid + 10 + bound(h >> 24, grid as u64 - 20) as i32;
        let r = self.at(x, z)?;
        if r.kind != kind || r.radial(x, z) > 0.85 || ((x - r.x) as f64).phypot((z - r.z) as f64) < 75.0 {
            return None;
        }
        let root = self.ground(x, z)?;
        let height = (if tree { 28 + bound(h >> 42, 15) } else { 12 + bound(h >> 42, 13) }) as i32;
        let angle = bound(h >> 15, 6283) as f64 / 1000.0;
        Some(Anchor { x, z, root, height, cos: angle.pcos(), sin: angle.psin() })
    }

    fn cometveil(&self, r: &Region, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        if dx.abs() < 43.0 && dz.abs() < 43.0 {
            comet_arch(r, dx, dz, floor, out);
        }
        for a in cell(x - 9, 96)..=cell(x + 9, 96) {
            for b in cell(z - 9, 96)..=cell(z + 9, 96) {
                if let Some(rib) = self.anchor(a, b, false) {
                    frost_rib(&rib, x, z, out);
                }
            }
        }
        let snow = mix(self.seed ^ (x as i64).wrapping_mul(71_933) as u64 ^ (z as i64).wrapping_mul(37_319) as u64);
        if bound(snow, 11) == 0 && self.on_land(x, z, floor) {
            add(out, floor + 1, floor + 2, SNOW);
        }
    }

    fn resonant(&self, r: &Region, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        if dx.abs() < 48.0 && dz.abs() < 48.0 {
            harmonic_circle(r, dx, dz, floor, out);
        }
        for a in cell(x - 17, 40)..=cell(x + 17, 40) {
            for b in cell(z - 17, 40)..=cell(z + 17, 40) {
                if let Some(tree) = self.anchor(a, b, true) {
                    chiming_tree(&tree, x, z, out);
                }
            }
        }
    }
}

/// Two blue-ice arches crossing above an open floor, and the broken comet ring
/// floating over them (Java `FrontierShapes.cometArch`).
fn comet_arch(r: &Region, dx: f64, dz: f64, floor: i32, out: &mut Vec<Band>) {
    let (co, si) = (r.angle.pcos(), r.angle.psin());
    let (u, v) = (dx * co + dz * si, -dx * si + dz * co);
    let root = r.anchor_y;
    for (along, across) in [(u, v), (v, u)] {
        if across.abs() > 3.0 || along.abs() > 41.0 {
            continue;
        }
        let roof = root + 17 + (40.0 * 40.0 - along * along).max(0.0).sqrt() as i32;
        let bottom = if along.abs() > 35.0 { floor.min(root) - 5 } else { roof - 5 };
        add(out, bottom, roof + 1, BLUE_ICE);
        if along.abs() < 2.0 {
            add(out, roof - 3, roof + 3, RIME_CRYSTAL);
        }
    }
    let ring = u.phypot(v);
    if (ring - 19.0).abs() < 1.5 {
        let a = v.patan2(u);
        if (a - 0.75).abs() > 0.28 && (a + 2.35).abs() > 0.24 {
            add(out, root + 72, root + 75, COMET_FROSTSTONE);
        }
    }
    if u.abs() + v.abs() < 5.0 {
        add(out, root + 72, root + 75, RIME_CRYSTAL);
    }
    if u > 5.0 && u < 17.0 && (v - u * 0.3).abs() < 1.4 {
        let rise = (u * 0.2) as i32;
        add(out, root + 72 + rise, root + 74 + rise, BLUE_ICE);
    }
}

/// A tapering blue-ice rib 17 long with a crystal tip (Java
/// `FrontierShapes.frostRib`).
fn frost_rib(a: &Anchor, x: i32, z: i32, out: &mut Vec<Band>) {
    if (x - a.x).abs() > 9 || (z - a.z).abs() > 9 {
        return;
    }
    let (dx, dz) = ((x - a.x) as f64, (z - a.z) as f64);
    let (u, v) = (dx * a.cos + dz * a.sin, -dx * a.sin + dz * a.cos);
    if u.abs() > 8.0 || v.abs() > 2.0 {
        return;
    }
    let tip = a.root + 3.max(a.height - (u.abs() * 1.4) as i32);
    add(out, a.root - 3, tip, BLUE_ICE);
    if u.abs() < 1.5 && v.abs() < 1.2 {
        add(out, tip, tip + 2, RIME_CRYSTAL);
    }
}

/// The chiming-bark ring with nine crystal-tipped pillars and the crystal
/// cross (Java `FrontierShapes.harmonicCircle`).
fn harmonic_circle(r: &Region, dx: f64, dz: f64, floor: i32, out: &mut Vec<Band>) {
    let root = r.anchor_y;
    let distance = dx.phypot(dz);
    if (distance - 43.0).abs() < 2.0 {
        // The gap faces the province angle.
        let a = (dz.patan2(dx) - r.angle).rem_euclid(TAU);
        let a = if a > PI { a - TAU } else { a };
        if a.abs() > 0.27 {
            add(out, floor.min(root) - 3, root + 3, CHIMING_BARK);
        }
    }
    if (distance - 43.0).abs() <= 4.5 {
        let (x, z) = (dx as i32, dz as i32);
        for i in 0..9 {
            let t = r.angle + i as f64 * TAU / 9.0;
            let (px, pz) = ((t.pcos() * 43.0) as i32, (t.psin() * 43.0) as i32);
            if (x - px).abs() > 2 || (z - pz).abs() > 2 {
                continue;
            }
            let d = ((x - px) as f64).phypot((z - pz) as f64);
            if d > 2.5 {
                continue;
            }
            let high = root + 23 + (i % 3) * 7 - d as i32;
            add(out, floor.min(root) - 4, high, CHIMING_BARK);
            add(out, high, high + 2, RESONANT_CRYSTAL);
        }
    }
    if dx.abs() + dz.abs() < 10.0 && (dx.abs() < 2.0 || dz.abs() < 2.0) {
        add(out, floor, floor + 1, RESONANT_CRYSTAL);
    }
}

/// A chiming tree: a bark bole with four rising branch arms, each carrying an
/// upright amethyst fan and a crystal tip (Java `FrontierShapes.tree`).
fn chiming_tree(t: &Anchor, x: i32, z: i32, out: &mut Vec<Band>) {
    if (x - t.x).abs() > 17 || (z - t.z).abs() > 17 {
        return;
    }
    let (dx, dz) = ((x - t.x) as f64, (z - t.z) as f64);
    if dx.phypot(dz) > 17.0 {
        return;
    }
    if dx.phypot(dz) < 1.8 {
        add(out, t.root - 4, t.root + t.height + 1, CHIMING_BARK);
    }
    // The four arms face the anchor's angle plus quarter turns.
    for (ca, sa) in [(t.cos, t.sin), (-t.sin, t.cos), (-t.cos, -t.sin), (t.sin, -t.cos)] {
        let (u, v) = (dx * ca + dz * sa, -dx * sa + dz * ca);
        if !(0.0..=16.0).contains(&u) {
            continue;
        }
        let branch = t.root + t.height - 8 + (u * 0.48).floor() as i32;
        if v.abs() < 1.4 {
            add(out, branch, branch + 2, CHIMING_BARK);
        }
        let fan = (u / 16.0 * PI).psin() * 4.5;
        if u > 3.0 && v.abs() < fan {
            let crest = branch + 2 + ((1.0 - v.abs() / fan.max(0.1)) * 4.0).floor() as i32;
            add(out, branch + 1, crest + 1, AMETHYST);
        }
        if u > 13.5 && u < 15.5 && v.abs() < 0.8 {
            add(out, branch + 2, branch + 4, RESONANT_CRYSTAL);
        }
    }
}

const BLUE_ICE: &str = "minecraft:blue_ice";
const RIME_CRYSTAL: &str = "goudatry:rime_crystal";
const COMET_FROSTSTONE: &str = "goudatry:comet_froststone";
const SNOW: &str = "minecraft:snow_block";
const CHIMING_BARK: &str = "goudatry:chiming_bark";
const RESONANT_CRYSTAL: &str = "goudatry:resonant_crystal";
const AMETHYST: &str = "minecraft:amethyst_block";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] =
    &[BLUE_ICE, RIME_CRYSTAL, COMET_FROSTSTONE, SNOW, CHIMING_BARK, RESONANT_CRYSTAL, AMETHYST];

impl super::Features for FrontierRegions {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.at(x, z) else { return };
        if r.radial(x, z) > 0.90 {
            return;
        }
        match r.kind {
            Kind::Cometveil => self.cometveil(&r, x, z, floor, out),
            Kind::Resonant => self.resonant(&r, x, z, floor, out),
        }
        if self.spot(x, z) && self.on_land(x, z, floor) {
            let cluster = match r.kind {
                Kind::Cometveil => RIME_CRYSTAL,
                Kind::Resonant => RESONANT_CRYSTAL,
            };
            add(out, floor + 1, floor + 3, cluster);
        }
    }
}
