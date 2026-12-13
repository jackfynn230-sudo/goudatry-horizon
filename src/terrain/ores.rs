//! Ores by depth below the ground, as the structure `goudatry:wild_ores`.
//!
//! Vanilla places ores at fixed heights made for a Y -64 to 320 world. Here the
//! ground runs from about Y -48 (the deepest sea floors) to 2,000 (peaks), so GoudaTry
//! measures each ore's depth from the local surface instead (the Java Wild
//! Overworld's design): a mountain has ores all the way through, and the deep world
//! is worth mining. The biome copies leave vanilla's valuable ore features out.
//!
//! Veins are ellipsoids planned per 32x32-block cell from the seed alone:
//!
//! | Ore | Veins per cell | Depth below ground |
//! |---|---|---|
//! | coal | 33 | 16-170 |
//! | iron | 34 | 28-240 |
//! | copper | 21 | 24-150 |
//! | gold | 8 | 90-380 |
//! | redstone | 14 | 160-530 (never above Y 668, old 64) |
//! | lapis | 7 | 100-410 |
//! | diamond | 5 | 220-680 (never above Y 668, old 64) |
//! | emerald | 4 | 30-170, only under mountains (ground over Y 1,004, old 400) |
//!
//! Plus a rich lode in one cell in 16 (copper, or iron under mountains: a big
//! ellipsoid with some granite or tuff through it) and a deep tail of 8 veins per
//! cell (diamond, redstone, gold, lapis, iron) from 600 blocks under the ground
//! (and never above Y 424, old -180) down to the bottom of the world. Ore only
//! replaces natural stone, so structures and other blocks keep theirs; below
//! Y 604 (old 0, where the deepslate starts), or in deepslate or tuff, it is the
//! deepslate ore.
//!
//! Absolute heights from before the Dec 13 world raise are written `y(N)`
//! (`geography::RAISE`).
//!
//! **Stone blobs** (Java `EpicStoneBlobsNative`, ecology 32) then mottle the
//! stone: one blob per 52 blocks of depth per chunk, from the chunk's ground (at
//! its centre) down to the bottom of the world, each at a seeded depth in its
//! 52-block slot and a seeded column of the chunk. A blob is an ellipsoid 1.8-4.0
//! blocks across each horizontal radius and 1.4-3.0 tall with a ragged edge. At
//! or above Y 604 (old 0) it is granite, diorite or andesite (24 in 100 each),
//! dirt (14) or gravel (14); below it, in the deepslate, tuff (70), gravel (20) or calcite
//! (10). Blobs only replace plain stone and deepslate, after the ores, so ores,
//! caves, surface materials and structures keep theirs, and they cross chunk
//! lines cleanly (each chunk writes its share of its own and its eight
//! neighbours' blobs). Java placed them at fixed heights from Y -1018 up to the
//! chunk's top and skipped half of those in (old) Y 0-128 where vanilla's own blobs
//! were; here depth is measured from the ground, as the ores' is, and vanilla's
//! blob features (`ore_dirt`, `ore_gravel`, `ore_granite_*`, `ore_diorite_*`,
//! `ore_andesite_*`, `ore_tuff`) are meant to leave the biome copies, so every
//! slot is filled.
//!
//! The structure's set tries every chunk, and it may only start in GoudaTry's
//! biomes (`#goudatry:wild`), so other world types never get it. It runs in the
//! `underground_ores` step.

use std::sync::{Arc, OnceLock};

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StructureError, StructurePiece, StructureType, Tag,
};

use super::biomes::{biome_at, JAGGED_PEAKS, SNOWY_SLOPES};
use super::density::floor_top;
use super::fmath::Portable;
use super::geography::{y, MAX_Y, MIN_Y};
use super::horizon::world;
use super::memo::Memo;
use super::noise::mix;
use super::World;

/// Registered id of the structure type.
pub const WILD_ORES: &str = "goudatry:wild_ores";

const CELL: i32 = 32;
/// Diamond and redstone never sit above this (old Y 64).
const DEEP_ORES_BELOW: i32 = y(64);
/// Ground above this counts as a mountain (old Y 400): emeralds, iron lodes.
const MOUNTAIN_TOP: i32 = y(400);
/// The deep tail stays under this (old Y -180).
const DEEP_TAIL_CEILING: i32 = y(-180);
/// Deepslate (and the deepslate ores and blobs) below this (old Y 0), as the
/// surface rules' deepslate gradient.
const DEEPSLATE_TOP: i32 = y(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Coal,
    Iron,
    Copper,
    Gold,
    Redstone,
    Lapis,
    Diamond,
    Emerald,
}

const KINDS: [Kind; 8] =
    [Kind::Coal, Kind::Iron, Kind::Copper, Kind::Gold, Kind::Redstone, Kind::Lapis, Kind::Diamond, Kind::Emerald];

impl Kind {
    /// (veins per cell, least depth, greatest depth, radius)
    fn plan(self) -> (u32, i32, i32, f64) {
        match self {
            Kind::Coal => (33, 16, 170, 2.4),
            Kind::Iron => (34, 28, 240, 2.1),
            Kind::Copper => (21, 24, 150, 2.6),
            Kind::Gold => (8, 90, 380, 1.7),
            Kind::Redstone => (14, 160, 530, 1.9),
            Kind::Lapis => (7, 100, 410, 1.7),
            Kind::Diamond => (5, 220, 680, 1.35),
            Kind::Emerald => (4, 30, 170, 1.3),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug)]
struct Vein {
    kind: Kind,
    x: i32,
    y: i32,
    z: i32,
    rx: f64,
    ry: f64,
    rz: f64,
    cos: f64,
    sin: f64,
    salt: u64,
    /// A rich lode, with gangue (granite, calcite or tuff) through it.
    deposit: bool,
}

impl Vein {
    #[allow(clippy::too_many_arguments)]
    fn new(kind: Kind, x: i32, y: i32, z: i32, rx: f64, ry: f64, rz: f64, angle: f64, salt: u64, deposit: bool) -> Self {
        Self { kind, x, y, z, rx, ry, rz, cos: angle.pcos(), sin: angle.psin(), salt, deposit }
    }

    fn reach(&self) -> i32 {
        self.rx.max(self.rz).ceil() as i32 + 1
    }

    /// Heights of this column that can be inside: `y - span ..= y + span`, or none.
    fn span(&self, px: i32, pz: i32) -> Option<i32> {
        let (dx, dz) = ((px - self.x) as f64, (pz - self.z) as f64);
        let u = (dx * self.cos + dz * self.sin) / self.rx;
        let w = (-dx * self.sin + dz * self.cos) / self.rz;
        let h = u * u + w * w;
        (h <= 1.05).then(|| (self.ry * (1.05 - h).sqrt()).ceil() as i32 + 1)
    }

    /// Solid core, ragged edge.
    fn contains(&self, px: i32, py: i32, pz: i32) -> bool {
        let (dx, dz) = ((px - self.x) as f64, (pz - self.z) as f64);
        let u = (dx * self.cos + dz * self.sin) / self.rx;
        let w = (-dx * self.sin + dz * self.cos) / self.rz;
        let v = (py - self.y) as f64 / self.ry;
        let q = u * u + v * v + w * w;
        if q > 1.05 {
            return false;
        }
        let h = mix(
            self.salt
                ^ (px as i64 as u64).wrapping_mul(73_856_093)
                ^ (py as i64 as u64).wrapping_mul(83_492_791)
                ^ (pz as i64 as u64).wrapping_mul(19_349_663),
        );
        q < 0.72 || pick(h, 100) < 70
    }
}

/// A uniform integer in `0..bound` from a hash.
fn pick(h: u64, bound: u32) -> i32 {
    (h % bound.max(1) as u64) as i32
}

/// The veins planned in one 32x32 cell.
fn plan_cell(world: &World, gx: i32, gz: i32) -> Vec<Vein> {
    let mut out = Vec::new();
    let cell = mix(world.seed ^ 0x4F52_4550_524F_5631 ^ mix((gx as i64 as u64).wrapping_mul(1297)) ^ mix((gz as i64 as u64).wrapping_mul(7879)));
    let angle = |h: u64| pick(h, 6283) as f64 / 1000.0;
    let floor = |x: i32, z: i32| floor_top(&world.sample(x as f64, z as f64));

    for kind in KINDS {
        let (attempts, least, most, radius) = kind.plan();
        for i in 0..attempts {
            let h = mix(cell ^ (kind.index() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ mix(i as u64 * 3329));
            let (x, z) = (gx * CELL + pick(h, CELL as u32), gz * CELL + pick(h >> 19, CELL as u32));
            let top = floor(x, z);
            if kind == Kind::Emerald {
                let b = biome_at(world, x as f64, z as f64);
                if !(top > MOUNTAIN_TOP || b == JAGGED_PEAKS || b == SNOWY_SLOPES) {
                    continue;
                }
            }
            let mut y = top - (least + pick(h >> 37, (most - least + 1) as u32));
            if matches!(kind, Kind::Diamond | Kind::Redstone) && y > DEEP_ORES_BELOW {
                y = DEEP_ORES_BELOW - pick(h >> 27, 160);
            }
            if y < MIN_Y + 16 {
                continue;
            }
            let r = radius * (0.78 + pick(h >> 47, 45) as f64 / 100.0);
            out.push(Vein::new(kind, x, y, z, r * 1.65, (r * 0.65).max(1.0), r, angle(h >> 13), h, false));
        }
    }

    // A rare rich lode: an incentive, not more of every ore.
    if pick(cell >> 21, 16) == 0 {
        let (x, z) = (gx * CELL + 16, gz * CELL + 16);
        let top = floor(x, z);
        let kind = if top > MOUNTAIN_TOP { Kind::Iron } else { Kind::Copper };
        let h = mix(cell ^ 0x4C4F_4445_53);
        let y = top - 70 - pick(h, 220);
        if y > MIN_Y + 24 {
            let (rx, ry, rz) = (12 + pick(h >> 21, 9), 3 + pick(h >> 32, 3), 3 + pick(h >> 43, 3));
            out.push(Vein::new(kind, x, y, z, rx as f64, ry as f64, rz as f64, angle(h >> 13), h, true));
        }
    }

    // A modest deep tail keeps the lower world worth mining.
    for i in 0..8u64 {
        let h = mix(cell ^ 0x4445_4550_5441_494C ^ mix(i * 7111));
        let kind = match pick(h, 8) {
            0 => Kind::Diamond,
            1 | 2 => Kind::Redstone,
            3 => Kind::Gold,
            4 => Kind::Lapis,
            _ => Kind::Iron,
        };
        let (x, z) = (gx * CELL + pick(h >> 11, CELL as u32), gz * CELL + pick(h >> 29, CELL as u32));
        let ceiling = DEEP_TAIL_CEILING.min(floor(x, z) - 600);
        let span = ceiling - (MIN_Y + 24);
        if span <= 0 {
            continue;
        }
        let y = MIN_Y + 24 + pick(h >> 41, span as u32);
        let r = kind.plan().3;
        out.push(Vein::new(kind, x, y, z, r * 1.5, (r * 0.6).max(1.0), r, angle(h >> 17), h, false));
    }
    out
}

/// Planned cells, shared by every worker.
fn cell(world: &World, gx: i32, gz: i32) -> Arc<Vec<Vein>> {
    static CELLS: OnceLock<Memo<(u64, i32, i32), Arc<Vec<Vein>>>> = OnceLock::new();
    CELLS
        .get_or_init(|| Memo::new(4096))
        .get_or_compute((world.seed, gx, gz), || Arc::new(plan_cell(world, gx, gz)))
}

/// Every vein that may reach into the chunk whose lowest corner is (x0, z0).
fn near_chunk(world: &World, x0: i32, z0: i32) -> Vec<Vein> {
    let mut out = Vec::new();
    for gx in (x0 - 24).div_euclid(CELL)..=(x0 + 39).div_euclid(CELL) {
        for gz in (z0 - 24).div_euclid(CELL)..=(z0 + 39).div_euclid(CELL) {
            for v in cell(world, gx, gz).iter() {
                let r = v.reach();
                if v.x + r >= x0 && v.x - r <= x0 + 15 && v.z + r >= z0 && v.z - r <= z0 + 15 {
                    out.push(*v);
                }
            }
        }
    }
    out
}

/// Stone blobs: one try per this many blocks of depth per chunk.
const BLOB_SPACING: i32 = 52;
/// The deepest a blob's centre goes.
const BLOB_FLOOR: i32 = MIN_Y + 6;
/// The largest a blob reaches from its centre column (horizontal radius 4.0, +1).
const BLOB_REACH: i32 = 5;
/// The largest a blob's ragged edge reaches, in unit radii squared (Java `.82 + .36`).
const BLOB_EDGE: f64 = 1.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rock {
    Granite,
    Diorite,
    Andesite,
    Dirt,
    Gravel,
    Tuff,
    Calcite,
}

impl Rock {
    /// Java `type(y, roll)`: the stone column's mix at or above old Y 0, the
    /// deepslate's below.
    fn of(y: i32, roll: u32) -> Self {
        if y >= DEEPSLATE_TOP {
            match roll {
                0..24 => Rock::Granite,
                24..48 => Rock::Diorite,
                48..72 => Rock::Andesite,
                72..86 => Rock::Dirt,
                _ => Rock::Gravel,
            }
        } else {
            match roll {
                0..70 => Rock::Tuff,
                70..90 => Rock::Gravel,
                _ => Rock::Calcite,
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Blob {
    x: i32,
    y: i32,
    z: i32,
    rx: f64,
    ry: f64,
    rz: f64,
    hash: u64,
    rock: Rock,
}

impl Blob {
    /// Whether (x, y, z) is inside the ragged ellipsoid.
    #[inline]
    fn contains(&self, x: i32, y: i32, z: i32, horizontal: f64) -> bool {
        let dy = (y - self.y) as f64 / self.ry;
        let q = horizontal + dy * dy;
        if q > BLOB_EDGE {
            return false;
        }
        let grain = mix(
            self.hash
                ^ (x as i64 as u64).wrapping_mul(31)
                ^ (y as i64 as u64).wrapping_mul(1013)
                ^ (z as i64 as u64).wrapping_mul(7919),
        );
        q <= 0.82 + 0.36 * ((grain >> 54) as f64 / 1023.0)
    }
}

/// The blobs seeded in chunk (cx, cz): Java's per-chunk stream, one per
/// 52-block slot of depth below the chunk's ground at its centre.
fn plan_blobs(world: &World, cx: i32, cz: i32) -> Vec<Blob> {
    let top = floor_top(&world.sample((cx * 16 + 8) as f64, (cz * 16 + 8) as f64));
    let mut h = mix(world.seed
        ^ (cx as i64 as u64).wrapping_mul(0x4F1B_BCDC_BFA5_3E0B)
        ^ (cz as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ 0x42_4C4F_4253); // "BLOBS"
    let mut out = Vec::new();
    for slot in 0.. {
        h = mix(h.wrapping_add(0x632B_E59B_D9B4_E019));
        let y = top - slot * BLOB_SPACING - (h % BLOB_SPACING as u64) as i32;
        if y < BLOB_FLOOR {
            break;
        }
        let unit = |shift: u32| ((h >> shift) & 255) as f64 / 255.0;
        out.push(Blob {
            x: cx * 16 + ((h >> 8) & 15) as i32,
            y,
            z: cz * 16 + ((h >> 12) & 15) as i32,
            rx: 1.8 + unit(16) * 2.2,
            rz: 1.8 + unit(24) * 2.2,
            ry: 1.4 + unit(32) * 1.6,
            hash: h,
            rock: Rock::of(y, (((h >> 40) & 1023) % 100) as u32),
        });
    }
    out
}

/// Planned blob chunks, shared by every worker.
fn blobs(world: &World, cx: i32, cz: i32) -> Arc<Vec<Blob>> {
    static CHUNKS: OnceLock<Memo<(u64, i32, i32), Arc<Vec<Blob>>>> = OnceLock::new();
    CHUNKS
        .get_or_init(|| Memo::new(4096))
        .get_or_compute((world.seed, cx, cz), || Arc::new(plan_blobs(world, cx, cz)))
}

/// The blocks the piece reads and writes, requested at registration.
#[derive(Clone, Copy)]
pub struct Keys {
    ores: [BlockKey; 8],
    deep_ores: [BlockKey; 8],
    stone: BlockKey,
    deepslate: BlockKey,
    tuff: BlockKey,
    granite: BlockKey,
    diorite: BlockKey,
    andesite: BlockKey,
    calcite: BlockKey,
    sandstone: BlockKey,
    dirt: BlockKey,
    gravel: BlockKey,
}

const ORE_NAMES: [&str; 8] = ["coal", "iron", "copper", "gold", "redstone", "lapis", "diamond", "emerald"];

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut k = |id: &str| r.block_key(id);
        let ores = ORE_NAMES.map(|n| k(&format!("minecraft:{n}_ore")));
        let deep_ores = ORE_NAMES.map(|n| k(&format!("minecraft:deepslate_{n}_ore")));
        Self {
            ores,
            deep_ores,
            stone: k("minecraft:stone"),
            deepslate: k("minecraft:deepslate"),
            tuff: k("minecraft:tuff"),
            granite: k("minecraft:granite"),
            diorite: k("minecraft:diorite"),
            andesite: k("minecraft:andesite"),
            calcite: k("minecraft:calcite"),
            sandstone: k("minecraft:sandstone"),
            dirt: k("minecraft:dirt"),
            gravel: k("minecraft:gravel"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct States {
    ores: [BlockState; 8],
    deep_ores: [BlockState; 8],
    stone: BlockState,
    deepslate: BlockState,
    tuff: BlockState,
    granite: BlockState,
    diorite: BlockState,
    andesite: BlockState,
    calcite: BlockState,
    sandstone: BlockState,
    dirt: BlockState,
    gravel: BlockState,
}

impl States {
    fn resolve(k: &Keys, m: &dyn BlockMetadata) -> Result<Self, StructureError> {
        let of = |key: BlockKey| {
            BlockState::of(m, key, &[]).map_err(|e| StructureError(format!("{WILD_ORES}: block state: {e:?}")))
        };
        let mut ores = [None; 8];
        let mut deep_ores = [None; 8];
        for i in 0..8 {
            ores[i] = Some(of(k.ores[i])?);
            deep_ores[i] = Some(of(k.deep_ores[i])?);
        }
        Ok(Self {
            ores: ores.map(|s| s.expect("filled above")),
            deep_ores: deep_ores.map(|s| s.expect("filled above")),
            stone: of(k.stone)?,
            deepslate: of(k.deepslate)?,
            tuff: of(k.tuff)?,
            granite: of(k.granite)?,
            diorite: of(k.diorite)?,
            andesite: of(k.andesite)?,
            calcite: of(k.calcite)?,
            sandstone: of(k.sandstone)?,
            dirt: of(k.dirt)?,
            gravel: of(k.gravel)?,
        })
    }

    /// Natural stone an ore may replace.
    fn host(&self, b: BlockState) -> bool {
        b == self.stone
            || b == self.deepslate
            || b == self.tuff
            || b == self.granite
            || b == self.diorite
            || b == self.andesite
            || b == self.calcite
            || b == self.sandstone
    }

    fn rock(&self, r: Rock) -> BlockState {
        match r {
            Rock::Granite => self.granite,
            Rock::Diorite => self.diorite,
            Rock::Andesite => self.andesite,
            Rock::Dirt => self.dirt,
            Rock::Gravel => self.gravel,
            Rock::Tuff => self.tuff,
            Rock::Calcite => self.calcite,
        }
    }
}

pub struct WildOres {
    pub keys: Keys,
}

impl StructureType for WildOres {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let world = world(seed);
        let (x0, z0) = (chunk.x * 16, chunk.z * 16);
        let (sx, sz) = (x0 + 8, z0 + 8);
        // The game checks the start's biome against `#goudatry:wild`: only our biome
        // source has those, so other world types never get ores from here.
        let sy = (floor_top(&world.sample(sx as f64, sz as f64)) - 40).max(MIN_Y + 8);
        let states = States::resolve(&self.keys, cx.metadata()).ok()?;
        let bounds = BoundingBox::new([x0, MIN_Y, z0], [x0 + 15, MAX_Y - 1, z0 + 15]);
        Some(FoundStructure { position: [sx, sy, sz], pieces: vec![Arc::new(OrePiece { seed, bounds, states })] })
    }

    fn load_piece(&self, metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{WILD_ORES}: saved piece has no {what}"));
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(v)) => *v,
            _ => return Err(bad("seed")),
        };
        let b = match tag.get(&"box".into()) {
            Some(Tag::IntArray(v)) if v.len() == 6 => v.clone(),
            _ => return Err(bad("box")),
        };
        let states = States::resolve(&self.keys, metadata)?;
        let bounds = BoundingBox::new([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
        Ok(Arc::new(OrePiece { seed, bounds, states }))
    }
}

#[derive(Debug)]
struct OrePiece {
    seed: i64,
    bounds: BoundingBox,
    states: States,
}

impl StructurePiece for OrePiece {
    fn bounding_box(&self) -> BoundingBox {
        self.bounds
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let world = world(self.seed);
        let clip = cx.chunk_box();
        let st = &self.states;
        let (x_lo, x_hi) = (self.bounds.min[0].max(clip.min[0]), self.bounds.max[0].min(clip.max[0]));
        let (z_lo, z_hi) = (self.bounds.min[2].max(clip.min[2]), self.bounds.max[2].min(clip.max[2]));
        let (y_lo, y_hi) = (clip.min[1].max(MIN_Y + 1), clip.max[1].min(MAX_Y - 1));
        if x_lo > x_hi || z_lo > z_hi {
            return Ok(());
        }
        for vein in near_chunk(&world, x_lo.div_euclid(16) * 16, z_lo.div_euclid(16) * 16) {
            let r = vein.reach();
            for x in x_lo.max(vein.x - r)..=x_hi.min(vein.x + r) {
                for z in z_lo.max(vein.z - r)..=z_hi.min(vein.z + r) {
                    let Some(span) = vein.span(x, z) else { continue };
                    let reach_y = vein.ry.ceil() as i32 + 1;
                    let lo = y_lo.max(vein.y - span).max(vein.y - reach_y);
                    let hi = y_hi.min(vein.y + span).min(vein.y + reach_y);
                    for y in lo..=hi {
                        if !vein.contains(x, y, z) {
                            continue;
                        }
                        let Some(old) = cx.block([x, y, z]) else { continue };
                        if !st.host(old) {
                            continue;
                        }
                        let deep = old == st.deepslate || old == st.tuff || y < DEEPSLATE_TOP;
                        let k = vein.kind.index();
                        let mut next = if deep { st.deep_ores[k] } else { st.ores[k] };
                        if vein.deposit && (x * 13 + y * 7 + z * 19).rem_euclid(7) < 2 {
                            next = match vein.kind {
                                Kind::Copper => st.granite,
                                Kind::Gold => st.calcite,
                                _ => st.tuff,
                            };
                        }
                        cx.set_block([x, y, z], next);
                    }
                }
            }
        }
        // Stone blobs after the ores: only plain stone and deepslate.
        let (cx0, cz0) = (x_lo.div_euclid(16), z_lo.div_euclid(16));
        for ncx in cx0 - 1..=cx0 + 1 {
            for ncz in cz0 - 1..=cz0 + 1 {
                for blob in blobs(&world, ncx, ncz).iter() {
                    let reach_y = blob.ry.ceil() as i32 + 1;
                    let (lo, hi) = (y_lo.max(blob.y - reach_y), y_hi.min(blob.y + reach_y));
                    if lo > hi {
                        continue;
                    }
                    for x in x_lo.max(blob.x - BLOB_REACH)..=x_hi.min(blob.x + BLOB_REACH) {
                        let dx = (x - blob.x) as f64 / blob.rx;
                        for z in z_lo.max(blob.z - BLOB_REACH)..=z_hi.min(blob.z + BLOB_REACH) {
                            let dz = (z - blob.z) as f64 / blob.rz;
                            let horizontal = dx * dx + dz * dz;
                            if horizontal > BLOB_EDGE {
                                continue;
                            }
                            for y in lo..=hi {
                                if !blob.contains(x, y, z, horizontal) {
                                    continue;
                                }
                                let Some(old) = cx.block([x, y, z]) else { continue };
                                if old == st.stone || old == st.deepslate {
                                    cx.set_block([x, y, z], st.rock(blob.rock));
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        let (lo, hi) = (self.bounds.min, self.bounds.max);
        tag.insert("seed".into(), Tag::Long(self.seed));
        tag.insert("box".into(), Tag::IntArray(vec![lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]));
    }
}
