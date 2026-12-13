//! The Overworld's decoration engine, as the structure `goudatry:wild_decor`.
//!
//! Two sources name runs of blocks per column:
//!
//! - the regions' `details` (`landforms::Features::details`, the Java
//!   `details(x, z, floor)` band lists): trees, boulders, stone rings, spires,
//!   fins and crystal clusters, written over whatever is there;
//! - the decoration families of `super::flora` (the Java `Epic*Field` /
//!   `Epic*Native` trees and ground cover), each run with its own placement rule
//!   (`flora::Place`: soft, air, water, soil or overwrite), whole runs, two-block
//!   plants and automatic waterlogging.
//!
//! With no mod feature types yet, they go in the way the water does: the
//! structure's set (`structure_set/wild_decor.json`) tries every chunk. A chunk
//! gets a start when it has runs: the regions are asked when a quart of the chunk
//! has a region biome (or the chunk's centre is ocean, for the reefs and drowned
//! vaults of `ocean_passages`, which own no biome), and each family when its
//! `touches` says so. A chunk with neither costs its 16 quart biomes (memoised)
//! and nothing per column. The one piece covers the chunk, from the lowest run to
//! the highest (tall trees included), and places every column's runs. It runs in
//! the `surface_structures` step, after the surface rules and before vanilla's
//! vegetation. The structure's biome tag must list every GoudaTry biome, so a
//! tree crossing a chunk line is placed in both chunks.
//!
//! **Placement.** Region runs are written as they always were. Family runs read
//! the block first (`flora::Place`): trunks and crowns only into air, water,
//! replaceable plants and leaves; ground cover only into air; water plants only
//! into water sources; caps only into soil. A block with a `waterlogged`
//! property placed into water is waterlogged.
//!
//! **Blocks.** Every block a run names must be listed by its source (a region's
//! `DECOR_BLOCKS`, a family's `BLOCKS`), which registration requests. A run
//! naming anything else stops the chunk's decoration with an error naming the
//! family (or the regions).
//!
//! Like everything in worldgen it is deterministic and keeps no state: the piece
//! saves only the seed and its box, and recomputes the columns. A chunk's runs
//! are memoised between its start and its placement ([`plan`]), a cache only.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StateConstraint, StructureError, StructurePiece, StructureType, Tag,
};

use super::biomes::is_region;
use super::density::floor_top;
use super::flora::{self, ChunkInfo, ColumnInfo, Flora, Place, Run};
use super::geography::{MAX_Y, MIN_Y};
use super::horizon::world;
use super::landforms::{self, block_id, block_properties};
use super::memo::Memo;
use super::World;

/// Registered id of the structure type.
pub const WILD_DECOR: &str = "goudatry:wild_decor";

/// Every decoration block, regions' and families', sorted, with its index.
struct Table {
    names: Vec<&'static str>,
    index: HashMap<&'static str, u16>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut names = landforms::decor_blocks();
        names.extend(Flora::decor_blocks());
        names.sort_unstable();
        names.dedup();
        assert!(names.len() < NO_CAP as usize, "{WILD_DECOR}: too many decoration blocks");
        let index = names.iter().enumerate().map(|(i, &n)| (n, i as u16)).collect();
        Table { names, index }
    })
}

/// Every block string any region or family may name.
pub fn decor_blocks() -> &'static [&'static str] {
    &table().names
}

/// Vanilla plants a soft placement replaces: 26.3's `#replaceable_by_trees` and
/// `#replaceable` without leaves (found by their properties instead), plus
/// flowers, saplings, mushrooms, berry bushes, moss carpets and snow layers.
const PLANTS: &[&str] = &[
    "minecraft:short_grass",
    "minecraft:tall_grass",
    "minecraft:fern",
    "minecraft:large_fern",
    "minecraft:dead_bush",
    "minecraft:bush",
    "minecraft:firefly_bush",
    "minecraft:red_shrub",
    "minecraft:short_dry_grass",
    "minecraft:tall_dry_grass",
    "minecraft:leaf_litter",
    "minecraft:shelf_mushroom",
    "minecraft:vine",
    "minecraft:glow_lichen",
    "minecraft:resin_clump",
    "minecraft:hanging_roots",
    "minecraft:seagrass",
    "minecraft:tall_seagrass",
    "minecraft:snow",
    "minecraft:moss_carpet",
    "minecraft:pale_moss_carpet",
    "minecraft:pale_hanging_moss",
    "minecraft:pink_petals",
    "minecraft:wildflowers",
    "minecraft:sunflower",
    "minecraft:lilac",
    "minecraft:rose_bush",
    "minecraft:peony",
    "minecraft:pitcher_plant",
    "minecraft:dandelion",
    "minecraft:golden_dandelion",
    "minecraft:open_eyeblossom",
    "minecraft:closed_eyeblossom",
    "minecraft:poppy",
    "minecraft:blue_orchid",
    "minecraft:allium",
    "minecraft:azure_bluet",
    "minecraft:red_tulip",
    "minecraft:orange_tulip",
    "minecraft:white_tulip",
    "minecraft:pink_tulip",
    "minecraft:oxeye_daisy",
    "minecraft:cornflower",
    "minecraft:lily_of_the_valley",
    "minecraft:torchflower",
    "goudatry:redwood_sapling",
    "goudatry:redwood_fern_fronds",
    "goudatry:cloud_canopy_sapling",
    "goudatry:cloud_canopy_fern",
    "goudatry:cloud_canopy_epiphyte",
    "goudatry:cloud_canopy_vine",
    "goudatry:cloud_canopy_hanging_moss",
    "minecraft:brown_mushroom",
    "minecraft:red_mushroom",
    "minecraft:sweet_berry_bush",
    "minecraft:oak_sapling",
    "minecraft:spruce_sapling",
    "minecraft:birch_sapling",
    "minecraft:jungle_sapling",
    "minecraft:acacia_sapling",
    "minecraft:dark_oak_sapling",
    "minecraft:pale_oak_sapling",
    "minecraft:cherry_sapling",
    "minecraft:poplar_sapling",
    "minecraft:mangrove_propagule",
    "minecraft:azalea",
    "minecraft:flowering_azalea",
];

/// Ground a soil placement replaces (26.3's `#dirt`, `#grass_blocks`, `#mud`,
/// `#moss_blocks`, sand, gravel, clay and snow).
const SOILS: &[&str] = &[
    "minecraft:dirt",
    "minecraft:coarse_dirt",
    "minecraft:rooted_dirt",
    "minecraft:grass_block",
    "minecraft:podzol",
    "minecraft:mycelium",
    "minecraft:mud",
    "minecraft:muddy_mangrove_roots",
    "minecraft:moss_block",
    "minecraft:pale_moss_block",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:gravel",
    "minecraft:clay",
    "minecraft:snow_block",
    "minecraft:powder_snow",
];

/// Ground a plant can stand on, by class (bits of [`Packed`] support needs).
const GRASSY: u8 = 1;
const SANDY: u8 = 2;
const CLAYEY: u8 = 4;
const GRAVELLY: u8 = 8;

/// The ground classes of the blocks plants stand on.
const GROUNDS: &[(&str, u8)] = &[
    ("minecraft:dirt", GRASSY),
    ("minecraft:coarse_dirt", GRASSY),
    ("minecraft:rooted_dirt", GRASSY),
    ("minecraft:grass_block", GRASSY),
    ("minecraft:podzol", GRASSY),
    ("minecraft:mycelium", GRASSY),
    ("minecraft:mud", GRASSY),
    ("minecraft:muddy_mangrove_roots", GRASSY),
    ("minecraft:moss_block", GRASSY),
    ("minecraft:pale_moss_block", GRASSY),
    ("minecraft:farmland", GRASSY),
    ("minecraft:sand", SANDY),
    ("minecraft:red_sand", SANDY),
    ("minecraft:suspicious_sand", SANDY),
    ("minecraft:gravel", GRAVELLY),
    ("minecraft:terracotta", CLAYEY),
    ("minecraft:white_terracotta", CLAYEY),
    ("minecraft:orange_terracotta", CLAYEY),
    ("minecraft:yellow_terracotta", CLAYEY),
    ("minecraft:brown_terracotta", CLAYEY),
    ("minecraft:red_terracotta", CLAYEY),
    ("minecraft:light_gray_terracotta", CLAYEY),
    ("goudatry:silver_star_moss", GRASSY),
];

/// What ground a plant needs under the bottom of its run, so a plant whose
/// predicted ground turned out to be stone, clay or terracotta is skipped
/// rather than left to pop off. Plants not listed stand anywhere (mushrooms in
/// shade, lily pads on water, vines and hanging plants).
fn needs(block: &str) -> u8 {
    match block {
        "minecraft:cactus" => SANDY,
        "minecraft:dead_bush" | "minecraft:short_dry_grass" | "minecraft:tall_dry_grass" => GRASSY | SANDY | CLAYEY,
        "minecraft:sugar_cane" => GRASSY | SANDY,
        "minecraft:bamboo" => GRASSY | SANDY | GRAVELLY,
        "minecraft:short_grass" | "minecraft:fern" | "minecraft:tall_grass" | "minecraft:large_fern"
        | "minecraft:bush" | "minecraft:firefly_bush" | "minecraft:sweet_berry_bush" | "minecraft:pink_petals"
        | "minecraft:wildflowers" | "minecraft:sunflower" | "minecraft:lilac" | "minecraft:rose_bush"
        | "minecraft:peony" | "minecraft:dandelion" | "minecraft:golden_dandelion" | "minecraft:open_eyeblossom"
        | "minecraft:closed_eyeblossom" | "minecraft:poppy" | "minecraft:blue_orchid" | "minecraft:allium"
        | "minecraft:azure_bluet" | "minecraft:red_tulip" | "minecraft:orange_tulip" | "minecraft:white_tulip"
        | "minecraft:pink_tulip" | "minecraft:oxeye_daisy" | "minecraft:cornflower" | "minecraft:lily_of_the_valley"
        | "minecraft:torchflower" | "minecraft:azalea" | "minecraft:flowering_azalea" => GRASSY,
        b if b.ends_with("_sapling") => GRASSY,
        _ => 0,
    }
}

/// What a block already in the world is, for the placement rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Air,
    /// A water source.
    Water,
    Plant,
    Leaves,
    Soil,
    Other,
}

impl Place {
    /// Whether this placement may replace a block of kind `k`.
    fn allows(self, k: Kind) -> bool {
        match self {
            Place::Overwrite => true,
            Place::Soft => matches!(k, Kind::Air | Kind::Water | Kind::Plant | Kind::Leaves),
            Place::Air => k == Kind::Air,
            Place::Water => k == Kind::Water,
            Place::Soil => k == Kind::Soil,
        }
    }
}

#[derive(Debug)]
struct KeyTable {
    /// By [`Table`] index.
    blocks: Vec<BlockKey>,
    water: BlockKey,
    kinds: HashMap<BlockKey, Kind>,
    /// Ground classes of the blocks plants stand on.
    grounds: HashMap<BlockKey, u8>,
    /// By [`Table`] index: the ground a block needs under its run (0: any).
    needs: Vec<u8>,
}

/// The block keys of every decoration block, and of the blocks the placement
/// rules recognise.
#[derive(Clone, Debug)]
pub struct Keys(Arc<KeyTable>);

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut by_id: HashMap<&str, BlockKey> = HashMap::new();
        let mut key = |id: &'static str| *by_id.entry(id).or_insert_with(|| r.block_key(id));
        let blocks = table().names.iter().map(|&b| key(block_id(b))).collect();
        let water = key("minecraft:water");
        let mut kinds = HashMap::new();
        for &id in PLANTS {
            kinds.insert(key(id), Kind::Plant);
        }
        for &id in SOILS {
            kinds.insert(key(id), Kind::Soil);
        }
        let grounds = GROUNDS.iter().map(|&(id, class)| (key(id), class)).collect();
        let needs = table().names.iter().map(|&b| needs(block_id(b))).collect();
        Self(Arc::new(KeyTable { blocks, water, kinds, grounds, needs }))
    }
}

/// A decoration block's state, and its waterlogged form (the same state when it
/// has no `waterlogged` property or the run names one).
#[derive(Clone, Copy, Debug)]
struct Resolved {
    dry: BlockState,
    wet: BlockState,
}

fn resolve(keys: &KeyTable, m: &dyn BlockMetadata, i: u16) -> Result<Resolved, StructureError> {
    let name = table().names[i as usize];
    let props = block_properties(name);
    let constraints: Vec<StateConstraint> = props.iter().map(|&(k, v)| StateConstraint::new(k, v)).collect();
    let dry = BlockState::of(m, keys.blocks[i as usize], &constraints)
        .map_err(|e| StructureError(format!("{WILD_DECOR}: block state {name}: {e:?}")))?;
    let wet = if props.iter().any(|&(k, _)| k == "waterlogged") {
        dry
    } else {
        dry.with(m, "waterlogged", "true").unwrap_or(dry)
    };
    Ok(Resolved { dry, wet })
}

/// No cap block.
const NO_CAP: u16 = u16::MAX;

/// A [`Run`] with its blocks as [`Table`] indices and `from <= to`.
#[derive(Clone, Copy, Debug)]
struct Packed {
    from: i32,
    to: i32,
    block: u16,
    cap: u16,
    place: Place,
    whole: bool,
}

/// One chunk's runs, column by column.
#[derive(Debug)]
struct Plan {
    /// Offsets into `runs` of each column (x fastest), then the end.
    starts: Vec<u32>,
    runs: Vec<Packed>,
    low: i32,
    high: i32,
    /// Where the start sits (x, z).
    start: (i32, i32),
    /// The first run that named an unlisted block.
    error: Option<String>,
}

impl Plan {
    fn push(&mut self, run: &Run, source: &str) {
        if self.error.is_some() {
            return;
        }
        let index = &table().index;
        let unlisted = |b: &str| format!("{WILD_DECOR}: {source} names {b}, which its block list doesn't hold");
        let Some(&block) = index.get(run.block) else {
            self.error = Some(unlisted(run.block));
            return;
        };
        let cap = match run.cap {
            None => NO_CAP,
            Some(c) => match index.get(c) {
                Some(&c) => c,
                None => {
                    self.error = Some(unlisted(c));
                    return;
                }
            },
        };
        let (from, to) = (run.low().max(MIN_Y), run.high().min(MAX_Y - 1));
        if from > to {
            return;
        }
        self.low = self.low.min(from);
        self.high = self.high.max(to);
        self.runs.push(Packed { from, to, block, cap, place: run.place, whole: run.whole });
    }

    /// The runs of column (x, z) of the chunk whose corner is (x0, z0).
    fn column(&self, x0: i32, z0: i32, x: i32, z: i32) -> &[Packed] {
        let i = ((x - x0) + 16 * (z - z0)) as usize;
        &self.runs[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
}

/// The runs of chunk (chunk_x, chunk_z), or `None` when it has none. Memoised
/// for the chunk's placement, which usually follows its start soon after.
fn plan(world: &World, seed: i64, chunk_x: i32, chunk_z: i32) -> Option<Arc<Plan>> {
    static PLANS: OnceLock<Memo<(i64, i32, i32), Option<Arc<Plan>>>> = OnceLock::new();
    PLANS
        .get_or_init(|| Memo::new(512))
        .get_or_compute((seed, chunk_x, chunk_z), || build(world, chunk_x, chunk_z).map(Arc::new))
}

fn build(world: &World, chunk_x: i32, chunk_z: i32) -> Option<Plan> {
    let chunk = ChunkInfo::new(world, chunk_x, chunk_z);
    let (x0, z0) = (chunk.min_x, chunk.min_z);

    // The regions own biomes, except ocean passages, which only reshape the sea.
    let region_quart = chunk.biomes().iter().position(|&b| is_region(b)).map(|i| i as i32);
    let centre = (x0 + 8, z0 + 8);
    let ocean = region_quart.is_none() && world.sample(centre.0 as f64, centre.1 as f64).ocean();
    // Volcano calderas hold lava lakes (`volcanic::Lava`) but own no region biome.
    let caldera = !ocean
        && region_quart.is_none()
        && [(0, 0), (15, 0), (0, 15), (15, 15), (8, 8)].iter().any(|&(dx, dz)| {
            let (x, z) = ((x0 + dx) as f64, (z0 + dz) as f64);
            world.geography.volcanoes.at(x, z).is_some_and(|v| v.caldera)
        });
    let regions = region_quart.is_some() || ocean || caldera;

    let flora = Flora::of(world);
    let active: Vec<usize> = (0..flora.len()).filter(|&i| flora.family(i).1.touches(&chunk)).collect();
    if !regions && active.is_empty() {
        return None;
    }

    // Climate at each quart centre, for the families.
    let mut climate = [(0.0, 0.0); 16];
    if !active.is_empty() {
        for (i, c) in climate.iter_mut().enumerate() {
            let (qx, qz) = (i as i32 % 4, i as i32 / 4);
            let (x, z) = ((x0 + qx * 4 + 2) as f64, (z0 + qz * 4 + 2) as f64);
            *c = (world.climate.temperature(x, z), world.climate.moisture(x, z));
        }
    }

    // Columns a city manages are the city's to write (spec §8.2).
    let city = crate::city::decor_city(world, chunk_x, chunk_z);

    let mut plan = Plan {
        starts: Vec::with_capacity(257),
        runs: Vec::new(),
        low: i32::MAX,
        high: i32::MIN,
        start: centre,
        error: None,
    };
    let mut bands = Vec::new();
    let mut runs = Vec::new();
    for z in z0..z0 + 16 {
        for x in x0..x0 + 16 {
            plan.starts.push(plan.runs.len() as u32);
            if crate::city::suppresses_decor(city.as_deref(), x, z) {
                continue;
            }
            let s = world.sample(x as f64, z as f64);
            let floor = floor_top(&s) - 1;
            if regions {
                bands.clear();
                world.landforms.details(x, z, floor, &mut bands);
                for &b in &bands {
                    plan.push(&Run::from(b), "a region's details");
                }
            }
            if active.is_empty() {
                continue;
            }
            let q = (((x - x0) >> 2) + 4 * ((z - z0) >> 2)) as usize;
            let column = ColumnInfo {
                world,
                flora: &flora,
                chunk: &chunk,
                x,
                z,
                floor,
                sample: &s,
                biome: chunk.biomes()[q],
                wet: flora::wet(&s, floor),
                temperature: climate[q].0,
                moisture: climate[q].1,
            };
            for &i in &active {
                let (name, family) = flora.family(i);
                runs.clear();
                family.details(x, z, floor, &column, &mut runs);
                for r in &runs {
                    plan.push(r, name);
                }
            }
        }
    }
    plan.starts.push(plan.runs.len() as u32);
    if plan.runs.is_empty() && plan.error.is_none() {
        return None;
    }
    if plan.low > plan.high {
        // Nothing to place, only an error to report: any height will do.
        let y = floor_top(&world.sample(centre.0 as f64, centre.1 as f64));
        (plan.low, plan.high) = (y, y);
    }
    // Start in a region quart when there is one (the biome tag has always listed
    // the region biomes), else at the centre.
    if let Some(i) = region_quart {
        plan.start = (x0 + (i % 4) * 4 + 2, z0 + (i / 4) * 4 + 2);
    }
    Some(plan)
}

pub struct WildDecor {
    pub keys: Keys,
}

impl StructureType for WildDecor {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let plan = plan(&world(seed), seed, chunk.x, chunk.z)?;
        let (x0, z0) = (chunk.x * 16, chunk.z * 16);
        let bounds = BoundingBox::new([x0, plan.low, z0], [x0 + 15, plan.high, z0 + 15]);
        let piece = DecorPiece { seed, bounds, keys: self.keys.clone() };
        Some(FoundStructure { position: [plan.start.0, plan.high, plan.start.1], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, _metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{WILD_DECOR}: saved piece has no {what}"));
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(v)) => *v,
            _ => return Err(bad("seed")),
        };
        let b = match tag.get(&"box".into()) {
            Some(Tag::IntArray(v)) if v.len() == 6 => v.clone(),
            _ => return Err(bad("box")),
        };
        let bounds = BoundingBox::new([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
        Ok(Arc::new(DecorPiece { seed, bounds, keys: self.keys.clone() }))
    }
}

#[derive(Debug)]
struct DecorPiece {
    seed: i64,
    bounds: BoundingBox,
    keys: Keys,
}

/// Placement state for one `post_process`: the states the plan uses, resolved
/// once, and the kinds of the blocks met so far.
struct Placer<'a> {
    keys: &'a KeyTable,
    states: Vec<Option<Resolved>>,
    /// A water source.
    water: BlockState,
    kinds: HashMap<BlockKey, Kind>,
}

impl Placer<'_> {
    fn state(&self, i: u16) -> Resolved {
        self.states[i as usize].expect("every block of the plan is resolved")
    }

    fn kind(&mut self, cx: &dyn PieceContext, s: BlockState) -> Kind {
        if cx.is_air(s) {
            return Kind::Air;
        }
        if s == self.water {
            return Kind::Water;
        }
        if s.block() == self.keys.water {
            return Kind::Other; // Flowing water.
        }
        let keys = self.keys;
        *self.kinds.entry(s.block()).or_insert_with(|| {
            keys.kinds.get(&s.block()).copied().unwrap_or_else(|| {
                // Leaves by their properties: vanilla's, ours and every mod's.
                let m = cx.metadata();
                let has = |p: &str| matches!(s.property(m, p), Ok(Some(_)));
                if has("persistent") && has("distance") { Kind::Leaves } else { Kind::Other }
            })
        })
    }

    /// Writes run `r` in column (x, z) by its placement rule.
    fn run(&mut self, cx: &mut dyn PieceContext, x: i32, z: i32, r: &Packed) {
        let block_at = |y: i32| if r.cap != NO_CAP && y == r.to { r.cap } else { r.block };
        if r.place == Place::Overwrite {
            for y in r.from..=r.to {
                cx.set_block([x, y, z], self.state(block_at(y)).dry);
            }
            return;
        }
        let need = self.keys.needs[r.block as usize];
        if need != 0 {
            let below = cx.block([x, r.from - 1, z]);
            // The same plant below (a cactus or cane stack, a pair's lower half) holds it.
            let stacked = below.is_some_and(|b| b.block() == self.keys.blocks[r.block as usize]);
            let ground = below.map_or(0, |b| self.keys.grounds.get(&b.block()).copied().unwrap_or(0));
            if !stacked && ground & need == 0 {
                return;
            }
        }
        if r.whole {
            for y in r.from..=r.to {
                let Some(old) = cx.block([x, y, z]) else { return };
                let target = self.state(block_at(y));
                if old != target.dry && old != target.wet && !r.place.allows(self.kind(cx, old)) {
                    return;
                }
            }
        }
        for y in r.from..=r.to {
            let Some(old) = cx.block([x, y, z]) else { continue };
            let target = self.state(block_at(y));
            if old == target.dry || old == target.wet {
                continue;
            }
            let kind = self.kind(cx, old);
            if r.place.allows(kind) {
                cx.set_block([x, y, z], if kind == Kind::Water { target.wet } else { target.dry });
            }
        }
    }
}

impl StructurePiece for DecorPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.bounds
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let world = world(self.seed);
        let (chunk_x, chunk_z) = (self.bounds.min[0].div_euclid(16), self.bounds.min[2].div_euclid(16));
        let Some(plan) = plan(&world, self.seed, chunk_x, chunk_z) else { return Ok(()) };
        if let Some(e) = &plan.error {
            return Err(StructureError(e.clone()));
        }

        let keys = &*self.keys.0;
        let mut placer = {
            let m = cx.metadata();
            let mut states = vec![None; table().names.len()];
            for r in &plan.runs {
                for i in [r.block, r.cap] {
                    if i != NO_CAP && states[i as usize].is_none() {
                        states[i as usize] = Some(resolve(keys, m, i)?);
                    }
                }
            }
            let water = BlockState::of(m, keys.water, &[StateConstraint::new("level", "0")])
                .map_err(|e| StructureError(format!("{WILD_DECOR}: block state minecraft:water: {e:?}")))?;
            Placer { keys, states, water, kinds: HashMap::new() }
        };

        let (x0, z0) = (chunk_x * 16, chunk_z * 16);
        let area = cx.chunk_box();
        for z in area.min[2].max(z0)..=area.max[2].min(z0 + 15) {
            for x in area.min[0].max(x0)..=area.max[0].min(x0 + 15) {
                for r in plan.column(x0, z0, x, z) {
                    placer.run(cx, x, z, r);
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
