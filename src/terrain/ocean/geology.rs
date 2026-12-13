//! The open sea's geology below 30 blocks of water (Java `EpicOceanGeology`,
//! `EpicSubmarineTerrain`, `EpicPolarOceanTerrain`, `EpicDeepOceanTerrain`,
//! `EpicOceanCaverns`, the canyon bridges of `EpicOceanRockField` and the
//! crystal seams and shards of `EpicOceanCrystalField`).
//!
//! **Floor** ([`Shape::reshape`], part of the geography, so drainage, regions
//! and far terrain all see it). Water under 30 blocks deep is left alone.
//!
//! - *Cold seas* (temperature under 0.40): only polar ridges and scours
//!   (`deep::Deep::polar_floor`): submerged rock ridgelines (a warped
//!   1,100-block field, its |value| under 0.07 to 0.30) up to 53 blocks high,
//!   with glacial scours up to 35 deep on their flanks, under 340 to 500 blocks
//!   of water or more and never closer than 300 blocks to the surface. They fade
//!   in as the temperature drops from 0.40 to 0.29.
//! - *Temperate and warm seas* (0.40 and up; everything below fades in from
//!   0.40 to 0.48, so cold and warm seas meet without a seam):
//!   - rises and plateaus: warped ridges (1,500-block field) up to 510 blocks
//!     high and plateaus (2,900) up to 95, in provinces (6,200) that cover
//!     about half the deep sea, growing in from 30 to 180 blocks of water;
//!   - connected trunk channels (2,200-block field, |value| under 0.025 to
//!     0.16) and tributaries (840) up to 235 blocks deep;
//!   - deep basins and rifts (`deep::Deep::floor`, under 350 blocks of water or
//!     more): quiet sediment basins (7,600-block field) flattened 86% of the
//!     way towards old Y -450 (`yf(-450.0)`, Y 154, ±67), and continuous hadal rifts (a warped
//!     5,900-block axis in 12,000-block provinces) 235 to 455 blocks deep, with
//!     brine pockets (190-block field) 8 to 38 blocks deeper again under 690
//!     blocks of water (Java 750; lowered so they still show above the soft
//!     sea floor, see `geography::soft_floor`). The geography's own trenches already cut below its
//!     plain deepest floor (697 blocks of water): there a rift only deepens
//!     past the trench (the deeper of the two wins, never their sum), and
//!     basins fade out over the trench's first 120 blocks instead of filling
//!     it;
//!   - submarine trunk canyons (`canyons`): one candidate per 6,144-block cell
//!     (Java `EpicSubmarineTerrain.GRID`), placed 2,048 to 4,095 blocks into
//!     it, kept when that spot is sea 135 to 690 deep at temperature 0.53 or
//!     more and both canyon ends are sea at 0.48 or more. A canyon runs
//!     downslope, 4,100 to 5,998 blocks long and 370 to 600 wide, meandering
//!     ±185, its floor falling from 150 under its head's bed (and at least 90
//!     under the sea) by 120 blocks or more; its walls are 44-block steps (flat
//!     ledges, steep risers). Three tributaries 1,050 to 1,330 blocks long join
//!     it, alternating sides, 175 blocks higher at their heads;
//!   - terrace undercuts (`canyons::Province::caves`): three flooded ellipsoid
//!     caves per canyon, 220 to 304 blocks long, 28 to 38 high, centred 60
//!     over the canyon floor two thirds of the way up a wall. Where one meets
//!     the floor, the floor drops to the cave's own floor, so they open off
//!     canyon water; elsewhere they are buried `voids`.
//!
//! **Enclosed shapes.** `voids`: the buried undercuts. `solids`: three rock
//! bridges across every canyon (Java `EpicOceanRockField.bridges`, where the
//! canyon is sea at least 110 deep at 0.40 or warmer), 105, 128 and 151 blocks
//! over its bed (never above 18 under the sea), spanning its half width plus
//! 42 each way, 18, 21 and 24 thick, arched 18 and standing on piers in their
//! outer quarter.
//!
//! **Details.**
//!
//! - *Bed materials* replace the floor's top 1 to 3 blocks, in the Java order:
//!   cold seas (under 0.40) with 130 blocks of water or more get rock (tuff,
//!   on the ridges) or glacial drift (gravel), up to 0.35; in deep water (350
//!   and more, 0.40 and warmer) brine pockets get soul soil, hadal rifts
//!   blackstone, hydrothermal ridges basalt and quiet basins mud over clay;
//!   elsewhere, under 30 blocks of water or more, rock outcrops on the rise
//!   axes (stone, or deepslate below old Y 0, `y(0)`) under 70 or more, dark tuff patches
//!   under 430 or more, clay patches, and gravel sediment otherwise. A bed
//!   never thins the rock over a buried cave below one block. The tropical
//!   seas' own beds (`super::tropical`) are written after these.
//! - *Bridges* take one stone per bridge by its top height (17-block rows:
//!   calcite 1 in 8, tuff 2 in 8, else stone or deepslate).
//! - *Crystal fractures* (the first and last cave of each canyon): amethyst
//!   seams three blocks into the floor and roof of a buried cave wherever a
//!   31-block vein field passes 0.20, and up to 33 pointed amethyst shards
//!   (eleven roots with two leaning side shards each) 10 to 61 blocks tall,
//!   rising from the cave floor, with sea-lantern stripes on the glowing ones.
//!
//! Left out: Java kept terrace caves off tropical atoll platforms (that needs
//! `super::tropical`'s atolls), and the locator targets (Java `find`: abyssal
//! plain, hadal trench, brine pool, crystal chasm, terrace cavern).

mod canyons;
mod deep;
mod rocks;

use std::sync::Arc;

use super::super::climate::Climate;
use super::super::geography::{y, Geography, MIN_Y, SEA_FLOOR_MIN, SEA_LEVEL};
use super::super::landforms::{Band, Features as Hooks};
use super::super::memo::Memo;
use super::super::noise::{field, ramp, salt};

use canyons::{Canyons, Province};
use deep::Deep;
use rocks::{Bridge, Shard};

const SEA: f64 = SEA_LEVEL as f64;
/// An internal guard near the world's bottom, never reached in practice. The
/// geography squeezes the finished floor above the lava line afterwards
/// (`geography::soft_floor`), so the geology works on the unsqueezed floor.
const LOWEST: f64 = MIN_Y as f64 + 70.0;
/// The geography's plain deepest floor (2 + 595 + 100 blocks of water, before
/// its trenches): water deeper than this is a trench.
const PLAIN_DEEPEST: f64 = 697.0;

/// Field ids (the Java salts), hashed with the seed.
mod ids {
    pub const WARP: u64 = 0x554E_4445_5231; // "UNDER1"
    pub const PROVINCE: u64 = 0x554E_4445_5232;
    pub const RIDGE: u64 = 0x554E_4445_5233;
    pub const PLATEAU: u64 = 0x554E_4445_5234;
    pub const AXIS: u64 = 0x554E_4445_5235;
    pub const BRANCH: u64 = 0x554E_4445_5236;
    pub const PATCH: u64 = 0x5345_4449_4D45_4E54; // "SEDIMENT"
    pub const VEIN: u64 = 0x4352_5953_5445_414D; // "CRYSTEAM"
}

const GRAVEL: &str = "minecraft:gravel";
const CLAY: &str = "minecraft:clay";
const MUD: &str = "minecraft:mud";
const TUFF: &str = "minecraft:tuff";
const STONE: &str = "minecraft:stone";
const DEEPSLATE: &str = "minecraft:deepslate";
const BASALT: &str = "minecraft:basalt";
const BLACKSTONE: &str = "minecraft:blackstone";
const SOUL_SOIL: &str = "minecraft:soul_soil";
const CALCITE: &str = "minecraft:calcite";
const AMETHYST: &str = "minecraft:amethyst_block";
const SEA_LANTERN: &str = "minecraft:sea_lantern";

/// Every block `details` may name.
pub const DECOR_BLOCKS: &[&str] =
    &[GRAVEL, CLAY, MUD, TUFF, STONE, DEEPSLATE, BASALT, BLACKSTONE, SOUL_SOIL, CALCITE, AMETHYST, SEA_LANTERN, rocks::CLUSTER];

/// A sea-floor bed (the Java materials).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bed {
    /// `EpicOceanGeology.ROCK`: rock outcrops on the rise axes.
    Rock,
    /// `EpicOceanGeology.SEDIMENT`.
    Sediment,
    /// `EpicOceanGeology.CLAY`.
    Clay,
    /// `EpicOceanGeology.DARK`: dark tuff in the deeps.
    Dark,
    /// `EpicPolarOceanTerrain.ROCK`: the polar ridges.
    PolarRock,
    /// `EpicPolarOceanTerrain.DRIFT`: glacial drift.
    Drift,
    /// `EpicDeepOceanTerrain.SILT`: quiet basins.
    Silt,
    /// `EpicDeepOceanTerrain.VENT_ROCK`: hydrothermal ridges.
    VentRock,
    /// `EpicDeepOceanTerrain.HADAL_ROCK`: rift floors.
    HadalRock,
    /// `EpicDeepOceanTerrain.BRINE_BED`: brine pockets.
    Brine,
}

/// The floor shape: salts only, cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    climate: Climate,
    warp: u64,
    province: u64,
    ridge: u64,
    plateau: u64,
    axis: u64,
    branch: u64,
    patch: u64,
    deep: Deep,
    canyons: Canyons,
}

impl Shape {
    pub fn new(seed: u64) -> Self {
        Self {
            climate: Climate::new(seed),
            warp: salt(seed, ids::WARP),
            province: salt(seed, ids::PROVINCE),
            ridge: salt(seed, ids::RIDGE),
            plateau: salt(seed, ids::PLATEAU),
            axis: salt(seed, ids::AXIS),
            branch: salt(seed, ids::BRANCH),
            patch: salt(seed, ids::PATCH),
            deep: Deep::new(seed),
            canyons: Canyons::new(seed),
        }
    }

    /// The sea floor at (x, z) given the geography's `floor` (Java
    /// `EpicOceanGeology.reshape`, less the tropical step, which
    /// `super::tropical` runs after this). Pure and allocation-free.
    pub fn reshape(&self, x: f64, z: f64, floor: f64, _offshore: f64, _continentalness: f64) -> f64 {
        let depth = SEA - floor;
        if !(depth >= 30.0) {
            return floor;
        }
        let t = self.climate.temperature(x, z);
        if t < 0.40 {
            return self.deep.polar_floor(floor, x, z, t);
        }
        // How far the geography's trench already cut below its plain floor.
        let trench = (depth - PLAIN_DEEPEST).max(0.0);
        let fade = ramp(t, 0.40, 0.48);

        let floor = self.open_sea(floor, x, z, depth, fade);
        let floor = self.deep.floor(floor, x, z, fade, trench);
        let carved = self.canyons.carve(&self.climate, floor, x, z);
        let floor = floor + (carved - floor) * fade;
        self.canyons.undercut(&self.climate, floor, x, z)
    }

    /// Rises, plateaus, trunk channels and tributaries.
    fn open_sea(&self, floor: f64, x: f64, z: f64, depth: f64, fade: f64) -> f64 {
        let off = ramp(depth, 30.0, 180.0);
        let warp = field(self.warp, x, z, 2_400.0) * 430.0;
        let province = ramp(field(self.province, x, z, 6_200.0), -0.18, 0.55);
        let ridge = 1.0 - ramp(field(self.ridge, x + warp, z - warp, 1_500.0).abs(), 0.06, 0.43);
        let plateau = ramp(field(self.plateau, x, z, 2_900.0), 0.12, 0.55);
        let rise = off * province * (ridge * ridge * (150.0 + 360.0 * off) + 95.0 * plateau);
        let axis = field(self.axis, x - warp, z + warp, 2_200.0).abs();
        let branch = field(self.branch, x + warp * 0.4, z, 840.0).abs();
        let channel = 1.0 - ramp(axis, 0.025, 0.16);
        let tributary = (1.0 - ramp(branch, 0.02, 0.095)) * (1.0 - ramp(axis, 0.12, 0.40));
        let cut = off * (95.0 + 140.0 * province) * channel.max(tributary * 0.62);
        (floor + (rise - cut) * fade).clamp(LOWEST, SEA - 24.0)
    }

    /// The bed of a sea column whose top block is `top` (Java `material`,
    /// less the tropical beds).
    fn bed(&self, x: f64, z: f64, top: i32, t: f64) -> Option<Bed> {
        let depth = (SEA_LEVEL - 1 - top) as f64;
        if t < 0.40 {
            return self.deep.polar_bed(depth, x, z, t);
        }
        if let Some(bed) = self.deep.bed(depth, x, z) {
            return Some(bed);
        }
        if depth < 30.0 {
            return None;
        }
        let rock = field(self.ridge, x, z, 1_500.0);
        let patch = field(self.patch, x, z, 260.0);
        Some(if rock.abs() < 0.19 && depth > 70.0 {
            Bed::Rock
        } else if depth > 430.0 && patch > 0.36 {
            Bed::Dark
        } else if patch < -0.34 {
            Bed::Clay
        } else {
            Bed::Sediment
        })
    }
}

/// Enclosed shapes and bed materials.
pub struct Features {
    seed: u64,
    shape: Shape,
    host: Geography,
    vein: u64,
    bridges: Memo<(i32, i32), [Option<Bridge>; 3]>,
    shards: Memo<(i32, i32, usize), Arc<[Shard]>>,
}

impl Features {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            shape: Shape::new(seed),
            host,
            vein: salt(seed, ids::VEIN),
            bridges: Memo::new(256),
            shards: Memo::new(256),
        }
    }

    fn ocean(&self, x: i32, z: i32) -> bool {
        canyons::ocean(&self.host, x as f64, z as f64)
    }

    fn temperature(&self, x: i32, z: i32) -> f64 {
        self.shape.climate.temperature(x as f64, z as f64)
    }

    /// The top solid block of the geography's column, if it is sea.
    fn sea_top(&self, x: i32, z: i32) -> Option<i32> {
        rocks::sea_top(&self.host, x, z)
    }

    fn bridges(&self, p: &Province) -> [Option<Bridge>; 3] {
        self.bridges.get_or_compute((p.gx, p.gz), || rocks::bridges(p, &self.host, &self.shape.climate))
    }

    fn shards(&self, p: &Province, cave: usize) -> Arc<[Shard]> {
        self.shards.get_or_compute((p.gx, p.gz, cave), || rocks::shards(self.seed, p, cave, &self.host).into())
    }

    /// The cave runs `(from, to, crystal)` (`to` exclusive) of column (x, z)
    /// (unless `caves` is `None`), and the canyons near it whose bridges (or,
    /// with `shards`, crystal shards) may reach it.
    fn canyon_pieces(
        &self,
        x: i32,
        z: i32,
        mut caves: Option<&mut Vec<(i32, i32, bool)>>,
        shards: bool,
        pieces: &mut Vec<Province>,
    ) {
        let (fx, fz) = (x as f64, z as f64);
        self.shape.canyons.each_near(&self.shape.climate, fx, fz, |p| {
            let (u, v) = p.frame(fx, fz);
            if let Some(caves) = caves.as_deref_mut() {
                p.caves_at(u, v, |i, from, to| caves.push((from, to, p.caves[i].crystal)));
            }
            if rocks::bridge_near(p, u, v) || (shards && rocks::shards_near(p, u, v)) {
                pieces.push(*p);
            }
        });
    }

    /// The bridge runs `(from, to, block)` of column (x, z).
    fn bridge_runs(&self, x: i32, z: i32, pieces: &[Province], out: &mut Vec<(i32, i32, &'static str)>) {
        let mut top = None;
        for p in pieces {
            for b in self.bridges(p).iter().flatten() {
                if !b.holds(x, z) {
                    continue;
                }
                let floor = match top {
                    Some(t) => t,
                    None => {
                        if self.temperature(x, z) < 0.40 {
                            return;
                        }
                        let Some(t) = self.sea_top(x, z) else { return };
                        top = Some(t);
                        t
                    }
                };
                if let Some(run) = b.run(x, z, floor) {
                    out.push(run);
                }
            }
        }
    }

    /// The bed bands over `top`, leaving at least one block of rock over
    /// `roof` (the highest buried cave block under the floor).
    fn bed_bands(bed: Bed, top: i32, roof: Option<i32>, out: &mut Vec<Band>) {
        let lowest = roof.map_or(i32::MIN, |r| r + 2);
        let mut band = |thick: i32, block: &'static str| {
            let from = (top - thick + 1).max(lowest);
            if from <= top {
                out.push(Band { from, to: top, block });
            }
        };
        match bed {
            Bed::Rock => band(2, if top < y(0) { DEEPSLATE } else { STONE }),
            Bed::Sediment | Bed::Drift => band(2, GRAVEL),
            Bed::Clay => band(2, CLAY),
            Bed::Dark => band(2, TUFF),
            Bed::PolarRock => band(3, TUFF),
            Bed::VentRock => band(3, BASALT),
            Bed::HadalRock => band(3, BLACKSTONE),
            Bed::Brine => band(2, SOUL_SOIL),
            Bed::Silt => {
                if top - 1 >= lowest {
                    out.push(Band { from: top - 1, to: top - 1, block: CLAY });
                }
                if top >= lowest {
                    out.push(Band { from: top, to: top, block: MUD });
                }
            }
        }
    }
}

impl Hooks for Features {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let mut pieces = Vec::new();
        self.canyon_pieces(x, z, None, false, &mut pieces);
        if pieces.is_empty() || !self.ocean(x, z) {
            return;
        }
        let mut runs = Vec::new();
        self.bridge_runs(x, z, &pieces, &mut runs);
        out.extend(runs.iter().map(|&(from, to, _)| (from, to)));
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let (mut caves, mut pieces) = (Vec::new(), Vec::new());
        self.canyon_pieces(x, z, Some(&mut caves), false, &mut pieces);
        if caves.is_empty() || !self.ocean(x, z) || self.temperature(x, z) < 0.40 {
            return;
        }
        let Some(top) = self.sea_top(x, z) else { return };
        // Caves that reached the floor already dropped it (`Shape::reshape`);
        // the ones under it are buried undercuts. A deep canyon's caves can sit
        // below the squeezed floor (`geography::soft_floor`): nothing opens
        // under `SEA_FLOOR_MIN`, where the far terrain would fill them with lava.
        out.extend(
            caves
                .iter()
                .filter(|c| c.0 <= top)
                .map(|c| (c.0.max(SEA_FLOOR_MIN), c.1 - 1))
                .filter(|c| c.0 <= c.1),
        );
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if !self.ocean(x, z) {
            return;
        }
        let t = self.temperature(x, z);
        let (mut caves, mut pieces) = (Vec::new(), Vec::new());
        if t >= 0.40 {
            self.canyon_pieces(x, z, Some(&mut caves), true, &mut pieces);
        }

        let roof = caves.iter().filter(|c| c.0 <= floor && c.1 - 1 < floor).map(|c| c.1 - 1).max();
        if let Some(bed) = self.shape.bed(x as f64, z as f64, floor, t) {
            Self::bed_bands(bed, floor, roof, out);
        }

        // Crystal seams in the floor and roof of buried crystal caves.
        if caves.iter().any(|c| c.2) && field(self.vein, x as f64, z as f64, 31.0) > 0.20 {
            for &(from, to, crystal) in &caves {
                if crystal && to < floor - 3 {
                    out.push(Band { from: from - 3, to: from - 1, block: AMETHYST });
                    out.push(Band { from: to, to: to + 2, block: AMETHYST });
                }
            }
        }

        if pieces.is_empty() {
            return;
        }
        let mut runs = Vec::new();
        self.bridge_runs(x, z, &pieces, &mut runs);
        out.extend(runs.iter().map(|&(from, to, block)| Band { from, to, block }));
        let (fx, fz) = (x as f64, z as f64);
        for p in &pieces {
            let (u, v) = p.frame(fx, fz);
            for (i, cave) in p.caves.iter().enumerate() {
                if cave.crystal && rocks::cave_shards_near(p, i, u, v) {
                    for s in self.shards(p, i).iter() {
                        s.column(x, z, out);
                    }
                }
            }
        }
    }
}
