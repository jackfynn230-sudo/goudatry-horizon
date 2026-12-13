//! Shared pieces of the ground-cover families (`grass`, `flowers`, `shrubs`,
//! `crops`, `column_plants`, `lilies`): the Java `Epic*Field` scatter grids, the
//! biome role tables, the predicted bed under a column, and Java's
//! `EpicGroundcoverPatches` (meadow and Cloud Canopy glade patches).
//!
//! **Roles.** Java read each biome's vanilla features at run time to learn which
//! plant roles it carries (`Epic*Sources`). GoudaTry's biomes are copies of
//! vanilla ones, so here each family names, per role, the vanilla biomes that carry
//! its root feature: the table `tools/gen_terrain_data.py --strips` prints. A
//! ground-class variant (`forest_banks`) has its base's roles. The provinces
//! (`titan_redwood_valley`, `cloud_canopy_highlands`) carry none, as in Java:
//! their own families own their floors (the Cloud Canopy only has its glade
//! patches). Region biomes carry none: regions decorate themselves.
//!
//! **Bed.** Java checked the real block under each plant (`#supports_vegetation`
//! and friends). The decoration engine places runs by what is *in* a cell, not
//! under it, so [`Bed`] predicts the ground from the biome and its ground class,
//! the way the surface rules lay it: grass and its kin, sand, red sand, shore
//! mixes, gravel, snow or rock. Where the rules mix sand into grass by noise
//! (dry and badlands riversides) a plant brings a grass block under itself; sugar
//! cane brings sand onto shore mixes ([`Bed::fix`]). Both are `Soil` runs, so
//! they only ever swap one soil for another.
//!
//! **Speed.** Everything per column is a hash or two ([`Scatter::at`]); neighbour
//! columns are probed only at a chosen candidate that truly needs them
//! ([`water_beside`] for cane and firefly bushes, [`clear_around`] for cacti).

use std::sync::OnceLock;

use super::super::biomes::{base_of, biome_ids, family_of, ground_of, is_region, Ground, BIOMES};
use super::super::fmath::Portable;
use super::super::noise::mix;
use super::super::World;
use super::{probe, ChunkInfo, Place, Run};

/// Java's coordinate multipliers.
const KX: u64 = 0x9E37_79B9_7F4A_7C15;
const KZ: u64 = 0xC2B2_AE3D_27D4_EB4F;

pub const GRASS_BLOCK: &str = "minecraft:grass_block";
pub const SAND: &str = "minecraft:sand";
pub const RED_SAND: &str = "minecraft:red_sand";

/// Java's `mix(seed ^ salt ^ mix(x * KX) ^ mix(z * KZ))`.
#[inline]
pub fn hash(seed: u64, salt: u64, x: i32, z: i32) -> u64 {
    mix(seed ^ salt ^ mix((x as i64 as u64).wrapping_mul(KX)) ^ mix((z as i64 as u64).wrapping_mul(KZ)))
}

/// Java's `Long.remainderUnsigned(h, n)`.
#[inline]
pub fn bound(h: u64, n: u32) -> u32 {
    (h % n.max(1) as u64) as u32
}

/// A Java `Epic*Field` scatter grid: one candidate column per `cell` square,
/// at offsets `bound(h >>> shift_x, jitter)` and `bound(h >>> shift_z, jitter)`
/// from the cell's corner.
#[derive(Clone, Copy, Debug)]
pub struct Scatter {
    pub salt: u64,
    pub cell: i32,
    pub jitter: u32,
    pub shift_x: u32,
    pub shift_z: u32,
}

impl Scatter {
    /// The cell's hash when (x, z) is its candidate column, else `None`.
    #[inline]
    pub fn at(&self, seed: u64, x: i32, z: i32) -> Option<u64> {
        let (cx, cz) = (x.div_euclid(self.cell), z.div_euclid(self.cell));
        let h = hash(seed, self.salt, cx, cz);
        let ox = bound(h >> self.shift_x, self.jitter) as i32;
        let oz = bound(h >> self.shift_z, self.jitter) as i32;
        (x - cx * self.cell == ox && z - cz * self.cell == oz).then_some(h)
    }
}

/// The vanilla name (without namespace) of a non-region biome's base:
/// `forest_banks` is `forest`, `cold_ocean` is `cold_ocean`.
pub fn vanilla(b: u16) -> Option<&'static str> {
    if is_region(b) {
        return None;
    }
    let base = base_of(b);
    let id = match BIOMES.get(base as usize) {
        Some(id) => *id,
        None => family_of(base)?.id(),
    };
    id.strip_prefix("goudatry:")
}

/// A family's roles per biome index: bit `i` set when the biome carries role `i`.
pub struct Roles {
    masks: Box<[u32]>,
}

impl Roles {
    /// `roles[i]` lists the vanilla biomes (no namespace) whose features carry
    /// role `i`'s root.
    pub fn new(roles: &[&[&str]]) -> Self {
        let masks = (0..biome_ids().len())
            .map(|b| {
                vanilla(b as u16).map_or(0, |name| {
                    roles.iter().enumerate().filter(|(_, l)| l.contains(&name)).fold(0, |m, (i, _)| m | 1 << i)
                })
            })
            .collect();
        Self { masks }
    }

    #[inline]
    pub fn of(&self, b: u16) -> u32 {
        self.masks.get(b as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub fn has(&self, b: u16, role: u32) -> bool {
        self.of(b) & (1 << role) != 0
    }

    /// Whether any quart of the chunk carries a role (the families' `touches`).
    pub fn any(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| self.of(b) != 0)
    }
}

/// The ground a column's surface rules lay, as far as plants care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bed {
    /// Grass block, dirt, coarse dirt, podzol, moss, mud or mycelium: holds plants.
    Green,
    /// Grass with noise patches of sand or red sand (dry and badlands riversides).
    Patchy,
    Sand,
    RedSand,
    /// Bank mixes of sand, gravel, clay and grass by the water.
    Shore,
    /// Badlands banks: red sand and gravel.
    RedShore,
    Gravel,
    Snow,
    /// Stone, cliffs, scree, volcanic rock: nothing grows.
    Rock,
}

impl Bed {
    /// Ordinary plants (`#supports_vegetation`) can stand here.
    pub fn green(self) -> bool {
        matches!(self, Bed::Green | Bed::Patchy)
    }

    /// Dead bushes and dry grass (`#supports_dry_vegetation`: dirt, sand, terracotta).
    pub fn dry(self) -> bool {
        matches!(self, Bed::Green | Bed::Patchy | Bed::Sand | Bed::RedSand)
    }

    /// Cacti (`#supports_cactus`: sand).
    pub fn cactus(self) -> bool {
        matches!(self, Bed::Sand | Bed::RedSand)
    }

    /// Sugar cane (`#supports_sugar_cane`: dirt and sand), with [`Bed::cane_fix`].
    pub fn cane(self) -> bool {
        matches!(self, Bed::Green | Bed::Patchy | Bed::Sand | Bed::RedSand | Bed::Shore | Bed::RedShore)
    }

    /// The soil an ordinary plant lays under itself here, if the bed is mixed.
    pub fn fix(self) -> Option<&'static str> {
        (self == Bed::Patchy).then_some(GRASS_BLOCK)
    }

    /// The soil sugar cane lays under itself here (sand on shore mixes and sandy
    /// ground, so gravel and clay patches never hold it).
    pub fn cane_fix(self) -> Option<&'static str> {
        match self {
            Bed::Sand | Bed::Shore => Some(SAND),
            Bed::RedSand | Bed::RedShore => Some(RED_SAND),
            _ => None,
        }
    }

    /// The bed of biome index `b` (memoised over every index).
    pub fn of(b: u16) -> Bed {
        static BEDS: OnceLock<Box<[Bed]>> = OnceLock::new();
        BEDS.get_or_init(|| (0..biome_ids().len()).map(|b| Bed::compute(b as u16)).collect())
            .get(b as usize)
            .copied()
            .unwrap_or(Bed::Rock)
    }

    fn compute(b: u16) -> Bed {
        let Some(name) = vanilla(b) else { return Bed::Rock };
        let dry = name == "desert";
        let mesa = matches!(name, "badlands" | "eroded_badlands" | "wooded_badlands");
        match ground_of(b) {
            Some(Ground::Cliffs | Ground::Scree) => return Bed::Rock,
            Some(Ground::Banks) => return if mesa { Bed::RedShore } else { Bed::Shore },
            Some(Ground::Riverside) => return if dry || mesa { Bed::Patchy } else { Bed::Green },
            None => {}
        }
        match name {
            "plains" | "meadow" | "forest" | "birch_forest" | "dark_forest" | "pale_garden" | "taiga"
            | "snowy_plains" | "savanna" | "jungle" | "bamboo_jungle" | "swamp" | "mangrove_swamp"
            | "cherry_grove" | "old_growth_pine_taiga" | "old_growth_spruce_taiga" | "mushroom_fields"
            | "flower_forest" | "old_growth_birch_forest" | "windswept_forest" | "windswept_hills"
            | "windswept_savanna" | "sunflower_plains" | "snowy_taiga" | "sparse_jungle"
            | "savanna_plateau" | "wooded_badlands" | "titan_redwood_valley" | "cloud_canopy_highlands" => {
                Bed::Green
            }
            "desert" | "beach" | "snowy_beach" | "ocean" | "deep_ocean" | "warm_ocean" | "lukewarm_ocean"
            | "deep_lukewarm_ocean" => Bed::Sand,
            "badlands" | "eroded_badlands" => Bed::RedSand,
            "river" | "frozen_river" | "stony_shore" => Bed::Shore,
            "windswept_gravelly_hills" | "frozen_ocean" | "deep_frozen_ocean" | "cold_ocean"
            | "deep_cold_ocean" | "colossal_arctic" => Bed::Gravel,
            "grove" | "snowy_slopes" | "jagged_peaks" | "frozen_peaks" | "ice_spikes" => Bed::Snow,
            _ => Bed::Rock,
        }
    }
}

/// Whether a plant `height` blocks tall fits under the world's top on `floor`.
pub fn room(floor: i32, height: i32) -> bool {
    floor + height + 1 < super::super::geography::MAX_Y
}

/// The runs of a one- or two-block plant on `floor` (air only), after the soil
/// fix its bed needs.
pub fn plant(out: &mut Vec<Run>, floor: i32, bed: Bed, lower: &'static str, upper: Option<&'static str>) {
    if let Some(soil) = bed.fix() {
        out.push(Run::soil(floor, floor, soil));
    }
    match upper {
        Some(upper) => out.push(Run::pair(floor + 1, lower, upper, Place::Air)),
        None => out.push(Run::air(floor + 1, floor + 1, lower)),
    }
}

/// The top water block of a probed column, if water stands over its floor.
fn water_top(p: &super::sites::Probe) -> Option<i32> {
    if p.wet { p.sample.water_y.map(|w| w.ceil() as i32 - 1) } else { None }
}

/// Java's `waterBeside`: a side neighbour of the soil at `floor` holds water at
/// that height (its own floor lower, its water up to `floor` or above).
pub fn water_beside(world: &World, x: i32, z: i32, floor: i32) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
        let n = probe(world, x + dx, z + dz);
        n.floor < floor && water_top(&n).is_some_and(|t| t >= floor)
    })
}

/// Java's cactus clearance: no side neighbour's ground reaches `floor + 1`, and
/// the spot is not steep enough for the surface rules to face it with stone
/// (vanilla `steep`: a rise of 4 across the column, south over north or west
/// over east).
pub fn clear_around(world: &World, x: i32, z: i32, floor: i32) -> bool {
    let f = |dx: i32, dz: i32| probe(world, x + dx, z + dz).floor;
    let (east, west, south, north) = (f(1, 0), f(-1, 0), f(0, 1), f(0, -1));
    [east, west, south, north].iter().all(|&n| n < floor + 1) && south < north + 4 && west < east + 4
}

// ---------------------------------------------------------------------------
// Java `EpicGroundcoverPatches`: seeded habitat patches of grass, ferns and
// flower colonies, for the two non-region profiles (the other five are regions').
// ---------------------------------------------------------------------------

/// A patch profile (Java `EpicGroundcoverPatches.Profile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Meadow,
    CloudGlade,
}

struct ProfileSpec {
    ordinal: u64,
    grid: i32,
    min_rx: u32,
    max_rx: u32,
    min_rz: u32,
    max_rz: u32,
    chance: u32,
}

impl Profile {
    /// The profile of a biome (by its base), if it grows patches (memoised over
    /// every index).
    pub fn of(b: u16) -> Option<Profile> {
        static PROFILES: OnceLock<Box<[Option<Profile>]>> = OnceLock::new();
        PROFILES
            .get_or_init(|| (0..biome_ids().len()).map(|b| Profile::compute(b as u16)).collect())
            .get(b as usize)
            .copied()
            .flatten()
    }

    fn compute(b: u16) -> Option<Profile> {
        match vanilla(b)? {
            "meadow" => Some(Profile::Meadow),
            "cloud_canopy_highlands" => Some(Profile::CloudGlade),
            _ => None,
        }
    }

    fn spec(self) -> ProfileSpec {
        match self {
            Profile::Meadow => ProfileSpec { ordinal: 0, grid: 12, min_rx: 6, max_rx: 10, min_rz: 5, max_rz: 9, chance: 96 },
            Profile::CloudGlade => ProfileSpec { ordinal: 1, grid: 14, min_rx: 6, max_rx: 10, min_rz: 4, max_rz: 8, chance: 94 },
        }
    }
}

/// What a patch grows in one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchKind {
    ShortGrass,
    Fern,
    TallGrass,
    LargeFern,
    /// A flower from the profile's palette, picked by `palette`.
    Flower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchPlant {
    pub kind: PatchKind,
    /// The colony's palette seed (Java `paletteSeed`).
    pub palette: u64,
}

const CANDIDATE: u64 = 0x5041_5443_4853_4C54; // "PATCHSLT"
const SECOND: u64 = 0x5345_434F_4E44; // "SECOND"
const PATCH: u64 = 0x4752_4F55_4E44_5054; // "GROUNDPT"
const PLANT: u64 = 0x504C_414E_5443_4F56; // "PLANTCOV"
const KIND: u64 = 0x4B49_4E44; // "KIND"
const ACCENT: u64 = 0x4143_4345_4E54; // "ACCENT"
/// Salt of a colony's flower pick (Java `EpicFlowerField.patchPlant`).
pub const PATCH_COLOUR: u64 = 0x5041_5443_4843_4F4C; // "PATCHCOL"

/// Java's `smooth`: clamped smoothstep.
fn smooth(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// The patch plant of column (x, z) in `profile`'s biome, on green ground, or
/// `None`. Pure in seed and position: a candidate hash, then at most nine patch
/// cells (trigonometry only for the one or two whose ellipse can reach).
///
/// Java also required gentle relief (a two-block rise over two blocks at most);
/// here the ground classes already keep cliffs and scree (where the column's
/// biome is a `_cliffs` or `_scree` variant) out of [`Bed::green`].
pub fn patch_plant(seed: u64, profile: Profile, x: i32, z: i32) -> Option<PatchPlant> {
    // Exactly two of the four columns of each 2x2 microcell are candidates.
    let h = hash(seed, CANDIDATE, x.div_euclid(2), z.div_euclid(2));
    let a = bound(h, 4);
    let b = (a + 1 + bound(mix(h ^ SECOND), 3)) & 3;
    let slot = ((x & 1) | ((z & 1) << 1)) as u32;
    if slot != a && slot != b {
        return None;
    }
    let spec = profile.spec();
    let (cx, cz) = (x.div_euclid(spec.grid), z.div_euclid(spec.grid));
    let mut best = 1.0;
    let mut selected = 0u64;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let ph = hash(seed, PATCH.wrapping_add(spec.ordinal.wrapping_mul(0x10_0003)), cx + dx, cz + dz);
            if bound(ph, 100) >= spec.chance {
                continue;
            }
            let px = (cx + dx) * spec.grid + bound(mix(ph ^ 11), spec.grid as u32) as i32;
            let pz = (cz + dz) * spec.grid + bound(mix(ph ^ 23), spec.grid as u32) as i32;
            let rx = (spec.min_rx + bound(mix(ph ^ 53), spec.max_rx - spec.min_rx + 1)) as f64;
            let rz = (spec.min_rz + bound(mix(ph ^ 71), spec.max_rz - spec.min_rz + 1)) as f64;
            let (ddx, ddz) = ((x - px) as f64, (z - pz) as f64);
            // The irregular edge reaches at most 1.19 radii.
            let reach = rx.max(rz) * 1.2;
            if ddx * ddx + ddz * ddz >= reach * reach {
                continue;
            }
            let angle = bound(mix(ph ^ 37), 6283) as f64 / 1000.0;
            let phase = bound(mix(ph ^ 89), 6283) as f64 / 1000.0;
            let (cos, sin) = (angle.pcos(), angle.psin());
            let u = (ddx * cos + ddz * sin) / rx;
            let v = (-ddx * sin + ddz * cos) / rz;
            let t = v.patan2(u);
            let edge = 1.0 + 0.12 * (t * 3.0 + phase).psin() + 0.07 * (t * 5.0 - phase).pcos();
            let q = u.phypot(v) / edge;
            if q < best {
                best = q;
                selected = ph;
            }
        }
    }
    if best >= 1.0 {
        return None;
    }
    let ph = hash(seed, PLANT, x, z);
    let density = 0.24 + 0.70 * smooth((1.0 - best) / 0.35);
    if bound(ph, 10_000) as f64 >= density * 10_000.0 {
        return None;
    }
    let choice = bound(mix(ph ^ KIND), 100);
    let kind = match profile {
        Profile::Meadow => match choice {
            0..60 => PatchKind::ShortGrass,
            60..72 => PatchKind::TallGrass,
            _ => PatchKind::Flower,
        },
        Profile::CloudGlade => match choice {
            0..45 => PatchKind::ShortGrass,
            45..69 => PatchKind::Fern,
            69..76 => PatchKind::LargeFern,
            _ => PatchKind::Flower,
        },
    };
    // A shared palette makes flower colonies; one plant in twelve is an accent.
    let palette = if bound(mix(ph ^ ACCENT), 12) == 0 { mix(ph) } else { selected };
    Some(PatchPlant { kind, palette })
}
