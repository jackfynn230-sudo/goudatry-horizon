//! The Overworld's decoration families: trees, ground cover and water plants,
//! placed by the structure `goudatry:wild_decor` (`super::decor`) next to the
//! regions' own `details` bands.
//!
//! A family is the Rust form of a Java `Epic*Field` / `Epic*Native` pair: a pure
//! model of where its plants go, answered per column as [`Run`]s of named blocks.
//! The decoration engine asks every family once per chunk whether it
//! [`touches`](Family::touches) the chunk (cheap: no per-column work), then asks
//! the ones that do for each column's runs, and writes them with each run's
//! [`Place`] rule.
//!
//! # Adding a family (pass 3)
//!
//! 1. Write `flora/<name>.rs` with a type implementing [`Family`], a
//!    `pub const BLOCKS: &[&str]` naming every block string its runs use
//!    (properties included, exactly as written in the runs), and
//!    `pub const ENTRY: Entry = Entry { name: "<name>", blocks: BLOCKS, new: |w| Box::new(<Type>::new(w)) };`
//! 2. Add `pub mod <name>;` here and one line `<name>::ENTRY,` to [`FAMILIES`].
//!
//! That is all: the blocks are requested at registration, and a run naming a
//! block missing from `BLOCKS` stops the chunk with an error naming the family.
//! `example.rs` is a complete, compiled (but unregistered) family to copy.
//! Strip the vanilla features the family replaces in `tools/gen_terrain_data.py`
//! (pass 1 agent 5's mechanism), and keep the structure's biome tag listing every
//! GoudaTry biome, or trees crossing into an untagged chunk lose that part.
//!
//! # Per chunk and per column
//!
//! - [`Family::touches`] gets a [`ChunkInfo`]: the chunk's corner, its 16 quart
//!   biomes and the world. Answer from biomes (`chunk.any_biome`) for ground
//!   cover, or from planned trees (`Trees::any_in(chunk.area(), plan)`, see
//!   below) for anything that can reach in from a neighbouring chunk. It must be
//!   true whenever `details` could add a run in the chunk.
//! - [`Family::details`] gets the column (x, z), its top solid block `floor`
//!   (runs start at `floor + 1` for things standing on the ground) and a
//!   [`ColumnInfo`]: biome, finished [`Sample`] (water, ocean, riparian,
//!   sediment), `wet`, climate, and lazy helpers (`slope`, `base_biome`,
//!   `ground`). It may call into another family through `column.flora.find::<T>()`.
//! - Everything must be pure in seed and position; caches only save time.
//!
//! # Tree sites and footprints ([`sites`])
//!
//! - [`Grid`] is Java's `EpicTreeSites`: one jittered site per `cell`, with
//!   [`Spacing`] (small, medium, large room). `grid.accept(&site, viable)`
//!   rejects a site that a higher-ranked *viable* neighbour crowds; `viable` is a
//!   cheap one-level test (density draw, biome, ground) and must not recurse.
//! - [`Footprint`] is the rectangle a tree may write. [`admit`] samples the land
//!   under it from the terrain core (corners, centre and an optional lattice) and
//!   returns its [`sites::Relief`] or `None`: that is the **whole-or-absent verdict**.
//!   Because it never reads blocks, every chunk the tree crosses computes the same
//!   verdict and writes its own part, so trees are never cut at chunk lines.
//! - [`Trees`] memoises a family's planned trees per cell (`T: Footprinted`):
//!   `tree(cx, cz, plan)`, `covering(x, z, plan, f)` for `details`,
//!   `any_in(area, plan)` for `touches`, and `centred_within(x, z, r, plan)` for
//!   "is there a tree centred within r of here".
//!
//! # Placement kinds ([`Place`])
//!
//! Each run says what it may replace, checked per block against the chunk:
//!
//! - `Overwrite`: anything (the regions' bands, and roots or soil that must cut
//!   into the ground);
//! - `Soft`: air, water, replaceable plants (grass, ferns, flowers, snow layers,
//!   vines, seagrass, saplings, leaf litter...) and leaves: trunks and crowns, so
//!   leaves never eat terrain and logs never hollow cliffs;
//! - `Air`: air only: ground cover and flowers;
//! - `Water`: water sources only: seagrass, kelp, coral;
//! - `Soil`: soil only (dirt, grass, podzol, mycelium, moss, mud, sand, gravel,
//!   clay, snow): podzol caps and root dirt.
//!
//! Every placement except `Overwrite` leaves a block that already is the run's
//! block alone, and puts a block with a `waterlogged` property into water
//! waterlogged (unless the run names `waterlogged` itself). `Run::whole()`
//! makes the run all-or-nothing in its column; [`Run::pair`] is a two-block plant
//! (`half=lower` with a `half=upper` cap) placed whole, so a tall plant never
//! loses its top. `capped` puts a different block on the run's top cell (kelp
//! over kelp plant, a dripleaf head over its stem). Runs are written in order:
//! regions' first, then families in [`FAMILIES`] order, each family's in its own.

pub mod example;
pub mod sites;
pub mod lush;
pub mod jungle;
pub mod bamboo;
pub mod savanna;
pub mod mangrove;
pub mod shore_tree;
pub mod island_fungus;
pub mod small_mushroom;
pub mod conifer;
pub mod old_growth;
pub mod cold_tree;
pub mod taiga_fungi;
pub mod cover;
pub mod grass;
pub mod flowers;
pub mod shrubs;
pub mod crops;
pub mod column_plants;
pub mod lilies;
pub mod broadleaf;
pub mod woodland;
pub mod tall_birch;
pub mod dark_forest;
pub mod open_land;
pub mod cherry;
pub mod pale_garden;
pub mod pale_moss;
pub mod forest_rock;
pub mod habitat_scenes;
pub mod giants;
pub mod redwood;
pub mod redwood_ground;
pub mod cloud_canopy;
pub mod sea;
pub mod kelp;
pub mod seagrass;
pub mod sea_pickle;
pub mod coral;
pub mod floor_accents;
pub mod lava_pool;
pub mod ruins;
pub mod wet_margins;
pub mod ice_spikes;

use std::any::Any;
use std::sync::{Arc, Mutex, OnceLock};

pub use sites::{admit, probe, Footprint, Footprinted, Grid, Site, Spacing, Trees};

use super::biomes::{base_of, ground_of, quart_biome, Ground};
use super::density::floor_top;
use super::landforms::Band;
use super::memo::Memo;
use super::{Sample, World};

/// What a [`Run`] may replace (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Place {
    /// Any block: the regions' bands.
    Overwrite,
    /// Air, water, replaceable plants and leaves.
    Soft,
    /// Air only.
    Air,
    /// Water sources only.
    Water,
    /// Soil only.
    Soil,
}

/// A run of one block in a column, `from..=to` (either order), with its
/// placement rule. `block` (and `cap`) are block ids with optional properties,
/// `minecraft:tall_grass[half=lower]` style, listed in the family's `BLOCKS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub from: i32,
    pub to: i32,
    pub block: &'static str,
    /// A different block for the run's top cell.
    pub cap: Option<&'static str>,
    pub place: Place,
    /// All or nothing: write the run only if every cell of it may be written.
    pub whole: bool,
}

impl Run {
    pub const fn new(from: i32, to: i32, block: &'static str, place: Place) -> Self {
        Self { from, to, block, cap: None, place, whole: false }
    }

    /// [`Place::Soft`]: trunks, branches and crowns.
    pub const fn soft(from: i32, to: i32, block: &'static str) -> Self {
        Self::new(from, to, block, Place::Soft)
    }

    /// [`Place::Air`]: ground cover.
    pub const fn air(from: i32, to: i32, block: &'static str) -> Self {
        Self::new(from, to, block, Place::Air)
    }

    /// [`Place::Water`]: water plants.
    pub const fn water(from: i32, to: i32, block: &'static str) -> Self {
        Self::new(from, to, block, Place::Water)
    }

    /// [`Place::Soil`]: caps and root dirt in the ground.
    pub const fn soil(from: i32, to: i32, block: &'static str) -> Self {
        Self::new(from, to, block, Place::Soil)
    }

    /// [`Place::Overwrite`].
    pub const fn overwrite(from: i32, to: i32, block: &'static str) -> Self {
        Self::new(from, to, block, Place::Overwrite)
    }

    /// A two-block plant at `y` and `y + 1` (`lower` is the `half=lower` state,
    /// `upper` the `half=upper` one), placed whole.
    pub const fn pair(y: i32, lower: &'static str, upper: &'static str, place: Place) -> Self {
        Self { from: y, to: y + 1, block: lower, cap: Some(upper), place, whole: true }
    }

    /// The same run with `cap` on its top cell.
    pub const fn capped(mut self, cap: &'static str) -> Self {
        self.cap = Some(cap);
        self
    }

    /// The same run, all or nothing.
    pub const fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    pub fn low(&self) -> i32 {
        self.from.min(self.to)
    }

    pub fn high(&self) -> i32 {
        self.from.max(self.to)
    }
}

impl From<Band> for Run {
    /// A region band: overwritten, exactly as regions have always placed them.
    fn from(b: Band) -> Self {
        Run::overwrite(b.from, b.to, b.block)
    }
}

/// One decoration family. Implementations are built once per world (see
/// [`Entry::new`]) and shared by every worldgen worker, so they hold only
/// salts, parameters and `Sync` caches.
pub trait Family: Any + Send + Sync {
    /// Whether `details` could add any run in this chunk. Called once per chunk
    /// before any column work; must be cheap and must never answer `false` for a
    /// chunk the family decorates.
    fn touches(&self, chunk: &ChunkInfo) -> bool;

    /// The runs over column (x, z), whose top solid block is `floor`, appended
    /// to `out` (empty on entry). Only called in chunks it `touches`.
    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>);
}

/// A registered family: its name (for errors), its blocks (requested at
/// registration) and its constructor for one world.
pub struct Entry {
    pub name: &'static str,
    pub blocks: &'static [&'static str],
    pub new: fn(&World) -> Box<dyn Family>,
}

/// Every decoration family, in placement order. Pass 3 adds one line each.
pub const FAMILIES: &[Entry] = &[
    // The giants first: their wood and crowns win over everything smaller.
    redwood::ENTRY,
    cloud_canopy::ENTRY,
    redwood_ground::ENTRY,
    // Trees.
    conifer::ENTRY,
    taiga_fungi::ENTRY,
    old_growth::ENTRY,
    forest_rock::ENTRY,
    cold_tree::ENTRY,
    woodland::ENTRY,
    tall_birch::ENTRY,
    dark_forest::ENTRY,
    open_land::ENTRY,
    cherry::ENTRY,
    pale_garden::ENTRY,
    pale_moss::ENTRY,
    jungle::ENTRY,
    bamboo::ENTRY,
    savanna::ENTRY,
    mangrove::ENTRY,
    shore_tree::ENTRY,
    island_fungus::ENTRY,
    small_mushroom::ENTRY,
    habitat_scenes::ENTRY,
    // Scenes and ice.
    lava_pool::ENTRY,
    ruins::ENTRY,
    ice_spikes::ENTRY,
    wet_margins::ENTRY,
    // Ground cover last: it only fills air.
    grass::ENTRY,
    flowers::ENTRY,
    shrubs::ENTRY,
    crops::ENTRY,
    column_plants::ENTRY,
    lilies::ENTRY,
    // Sea life, in Java's order: coral could take a seagrass cell.
    coral::ENTRY,
    floor_accents::ENTRY,
    seagrass::ENTRY,
    kelp::ENTRY,
    sea_pickle::ENTRY,
];

/// The families of one world.
pub struct Flora {
    families: Vec<(&'static str, Box<dyn Family>)>,
}

impl Flora {
    pub fn new(world: &World) -> Self {
        Self { families: FAMILIES.iter().map(|e| (e.name, (e.new)(world))).collect() }
    }

    /// The families of `world`, shared per seed (a few seeds at most are live).
    pub fn of(world: &World) -> Arc<Flora> {
        static FLORAS: OnceLock<Mutex<Vec<(u64, Arc<Flora>)>>> = OnceLock::new();
        let floras = FLORAS.get_or_init(|| Mutex::new(Vec::new()));
        if let Some((_, f)) = floras.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(s, _)| *s == world.seed) {
            return f.clone();
        }
        // Built outside the lock: a constructor may itself take a while.
        let built = Arc::new(Flora::new(world));
        let mut list = floras.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, f)) = list.iter().find(|(s, _)| *s == world.seed) {
            return f.clone();
        }
        if list.len() >= 4 {
            list.remove(0);
        }
        list.push((world.seed, built.clone()));
        built
    }

    pub fn len(&self) -> usize {
        self.families.len()
    }

    pub fn is_empty(&self) -> bool {
        self.families.is_empty()
    }

    /// Family `i` (in [`FAMILIES`] order) with its name.
    pub fn family(&self, i: usize) -> (&'static str, &dyn Family) {
        let (name, f) = &self.families[i];
        (name, f.as_ref())
    }

    /// The family of type `T`, for families that consult another (undergrowth
    /// under a tree family's crowns, say).
    pub fn find<T: Family>(&self) -> Option<&T> {
        self.families.iter().find_map(|(_, f)| (f.as_ref() as &dyn Any).downcast_ref::<T>())
    }

    /// Every block any family may name, for registration.
    pub fn decor_blocks() -> Vec<&'static str> {
        let mut all: Vec<&'static str> = FAMILIES.iter().flat_map(|e| e.blocks.iter().copied()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// Surface biome index of the column at (x, z): its quart's
/// [`quart_biome`] (ground-class variants and region biomes included), memoised
/// per world. The same answer the biome source gives the quart's surface.
pub fn biome(world: &World, x: i32, z: i32) -> u16 {
    static QUARTS: OnceLock<Memo<(u64, i32, i32), u16>> = OnceLock::new();
    let (qx, qz) = (x >> 2, z >> 2);
    QUARTS
        .get_or_init(|| Memo::new(1 << 16))
        .get_or_compute((world.seed, qx, qz), || quart_biome(world, qx, qz))
}

/// Whether water (sea, river or lake) stands over a column whose top solid block
/// is `floor`.
pub fn wet(s: &Sample, floor: i32) -> bool {
    s.water_y.is_some_and(|w| w > (floor + 1) as f64)
}

/// One chunk as [`Family::touches`] sees it.
pub struct ChunkInfo<'a> {
    pub world: &'a World,
    /// The chunk's lowest block x and z.
    pub min_x: i32,
    pub min_z: i32,
    biomes: [u16; 16],
}

impl<'a> ChunkInfo<'a> {
    /// Chunk (chunk_x, chunk_z) of `world`, with its 16 quart biomes.
    pub fn new(world: &'a World, chunk_x: i32, chunk_z: i32) -> Self {
        let (min_x, min_z) = (chunk_x * 16, chunk_z * 16);
        let mut biomes = [0; 16];
        for (i, b) in biomes.iter_mut().enumerate() {
            let i = i as i32;
            *b = biome(world, min_x + (i % 4) * 4, min_z + (i / 4) * 4);
        }
        Self { world, min_x, min_z, biomes }
    }

    /// The chunk's 16 by 16 columns.
    pub fn area(&self) -> Footprint {
        Footprint::new(self.min_x, self.min_z, self.min_x + 15, self.min_z + 15)
    }

    /// The quart biomes, row by row (`x` fastest).
    pub fn biomes(&self) -> &[u16; 16] {
        &self.biomes
    }

    /// The biome of a column inside the chunk.
    pub fn biome(&self, x: i32, z: i32) -> u16 {
        let (qx, qz) = (((x - self.min_x) >> 2).clamp(0, 3), ((z - self.min_z) >> 2).clamp(0, 3));
        self.biomes[(qx + 4 * qz) as usize]
    }

    /// Whether any quart's biome passes `f`.
    pub fn any_biome(&self, f: impl Fn(u16) -> bool) -> bool {
        self.biomes.iter().any(|&b| f(b))
    }
}

/// One column as [`Family::details`] sees it.
pub struct ColumnInfo<'a> {
    pub world: &'a World,
    pub flora: &'a Flora,
    pub chunk: &'a ChunkInfo<'a>,
    pub x: i32,
    pub z: i32,
    /// The top solid block (`details`' `floor`).
    pub floor: i32,
    /// The finished column: water level, ocean, river, lake, riparian band,
    /// sediment, delta, ravine.
    pub sample: &'a Sample,
    /// Surface biome index (`biomes::quart_biome`): ground variants
    /// (`forest_cliffs`...) and region biomes as they are; see [`Self::base_biome`].
    pub biome: u16,
    /// Water stands over the floor.
    pub wet: bool,
    /// Climate at the quart centre, in [0, 1] (it varies over kilometres).
    pub temperature: f64,
    pub moisture: f64,
}

impl ColumnInfo<'_> {
    /// The biome without its ground class (`forest_cliffs` is `forest`).
    pub fn base_biome(&self) -> u16 {
        base_of(self.biome)
    }

    /// The column's ground class, if its biome is a ground variant.
    pub fn ground(&self) -> Option<Ground> {
        ground_of(self.biome)
    }

    /// Water depth over the floor (0 when dry).
    pub fn water_depth(&self) -> i32 {
        self.water_top().map_or(0, |t| (t - self.floor).max(0))
    }

    /// The top water block, if water stands over the floor.
    pub fn water_top(&self) -> Option<i32> {
        if self.wet { self.sample.water_y.map(|w| w.ceil() as i32 - 1) } else { None }
    }

    /// The land's steepest rise per block around the column (computed on call:
    /// five geography samples).
    pub fn slope(&self) -> f64 {
        self.world.geography.slope(self.x as f64, self.z as f64)
    }

    /// The first non-solid block (`floor + 1`).
    pub fn top(&self) -> i32 {
        floor_top(self.sample)
    }
}
