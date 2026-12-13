//! The ocean monument on the real deep-sea floor: the structure type
//! `goudatry:wild_monument`, used by the structure `goudatry:ocean_monument`
//! (`data/goudatry/worldgen/structure/ocean_monument.json`, written by
//! `tools/gen_terrain_data.py`).
//!
//! Vanilla's monument is built in code at a fixed height (its base at Y 39, the
//! top just under vanilla's sea at 63), with no template or jigsaw pieces to
//! reuse. Since the Dec 13 raise (`geography::RAISE`) Y 39 lies inside our sea
//! floors, so vanilla's is kept out of the Wild Overworld (the generator drops
//! our deep seas from `#minecraft:is_deep_ocean`) and this writer builds one in
//! its place, on the floor the terrain model gives.
//!
//! **Where.** The same set as vanilla's (`structure_set/ocean_monuments.json`:
//! spacing 32, separation 5, triangular, our own salt) and the same biomes (our
//! deep-ocean copies, `goudatry:has_structure/ocean_monument`). A candidate
//! chunk starts a monument centred on it when its 58x58 footprint is all open
//! sea (`Sample::ocean`) whose floor varies by at most
//! [`MAX_RELIEF`] blocks, with at least [`HEADROOM`] blocks of water over the
//! roof. The base sits on the highest floor of the footprint, so the building is
//! never buried: anything of the floor inside its volume is replaced by the
//! building and water, and its prismarine pillars reach down to the floor below.
//!
//! **What.** Vanilla's layout and size, following `OceanMonumentPieces`: a 58x58
//! building 23 tall, two front wings each with an elder guardian's chamber, the
//! arched entrance channel and wall, the stepped side, back and roof tiers, the
//! penthouse with the third elder guardian, the pillars and the cleared apron
//! around it, and inside a 5x4 (and 3x2 on top) grid of rooms joined by doors
//! and holes, merged into double rooms, with wet-sponge rooms and the 2x2x2 core
//! holding the eight gold blocks. Room doors are pruned at random so that every
//! room still reaches the entrance, as vanilla does. Every hollow is water.
//!
//! **Mobs.** The structure keeps vanilla's spawn overrides (guardians in the
//! monster category over its whole box); the three elder guardians are placed
//! as entities with the chunk that holds them (`PieceContext::entity`, finished
//! by the game like a structure mob, and persistent).
//!
//! It places in the `strongholds` step, after the sea floor's decoration
//! (`wild_decor`, `surface_structures`), so no kelp or reef cuts into it.
//!
//! Like all worldgen it is pure in seed and position: the layout comes from an
//! integer hash of the seed and chunk, and every chunk the piece crosses rebuilds
//! the whole plan and writes only its own blocks. Works the same on a server.

use std::sync::Arc;

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StructureError, StructurePiece, StructureType, Tag,
};

use crate::terrain::density::floor_top;
use crate::terrain::geography::SEA_LEVEL;
use crate::terrain::horizon::world;
use crate::terrain::noise::mix;

/// Registered id of the structure type.
pub const WILD_MONUMENT: &str = "goudatry:wild_monument";

/// The building's footprint, in x and z (local 0..=57), as vanilla's.
const SIZE: i32 = 58;
/// The highest local y the building writes (the roof's crown is at 21).
const TOP: i32 = 22;
/// Rings of cleared water around the footprint, each 2 blocks higher (vanilla's).
const APRON: i32 = 5;
/// The most the floor may vary across the footprint.
const MAX_RELIEF: i32 = 12;
/// Water at least this deep over the roof, so every write is under the sea.
const HEADROOM: i32 = 6;
/// How far a pillar reaches down to the floor at most.
const PILLAR_DEPTH: i32 = 96;
/// Local x/z of the footprint samples: every 8 blocks and both edges.
const SAMPLES: [i32; 8] = [0, 8, 16, 24, 33, 41, 49, 57];

/// The blocks the monument writes or reads, requested at registration.
#[derive(Clone, Copy, Debug)]
pub struct Keys {
    prismarine: BlockKey,
    bricks: BlockKey,
    dark: BlockKey,
    lantern: BlockKey,
    sponge: BlockKey,
    gold: BlockKey,
    water: BlockKey,
    kelp: BlockKey,
    kelp_plant: BlockKey,
    seagrass: BlockKey,
    tall_seagrass: BlockKey,
}

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut k = |id: &str| r.block_key(id);
        Self {
            prismarine: k("minecraft:prismarine"),
            bricks: k("minecraft:prismarine_bricks"),
            dark: k("minecraft:dark_prismarine"),
            lantern: k("minecraft:sea_lantern"),
            sponge: k("minecraft:wet_sponge"),
            gold: k("minecraft:gold_block"),
            water: k("minecraft:water"),
            kelp: k("minecraft:kelp"),
            kelp_plant: k("minecraft:kelp_plant"),
            seagrass: k("minecraft:seagrass"),
            tall_seagrass: k("minecraft:tall_seagrass"),
        }
    }

    /// What a pillar may replace on its way down to the floor.
    fn open(&self, block: BlockKey) -> bool {
        [self.water, self.kelp, self.kelp_plant, self.seagrass, self.tall_seagrass].contains(&block)
    }
}

/// Registers the structure type.
pub fn register(r: &mut dyn Registrar) {
    let keys = Keys::request(r);
    r.register_structure_type(WILD_MONUMENT, WildMonument { keys });
}

/// The monument's palette, named as vanilla's `OceanMonumentPieces` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blk {
    /// Prismarine (`BASE_GRAY`).
    Gray,
    /// Prismarine bricks (`BASE_LIGHT`).
    Light,
    /// Dark prismarine (`BASE_BLACK`, `DOT_DECO_DATA`).
    Black,
    /// Sea lantern (`LAMP_BLOCK`).
    Lamp,
    Sponge,
    Gold,
    /// A water source (`FILL_BLOCK`).
    Water,
}
use Blk::*;

#[derive(Clone, Copy)]
struct States([BlockState; 7]);

impl States {
    fn resolve(k: &Keys, m: &dyn BlockMetadata) -> Result<Self, StructureError> {
        let of = |key: BlockKey| {
            BlockState::of(m, key, &[]).map_err(|e| StructureError(format!("{WILD_MONUMENT}: block state: {e:?}")))
        };
        Ok(Self([of(k.prismarine)?, of(k.bricks)?, of(k.dark)?, of(k.lantern)?, of(k.sponge)?, of(k.gold)?, of(k.water)?]))
    }

    fn of(&self, b: Blk) -> BlockState {
        self.0[b as usize]
    }
}

/// Where one monument stands: its footprint's world corner, its base height,
/// its turn (the entrance faces local -z) and its layout seed.
#[derive(Clone, Copy, Debug)]
struct Site {
    x0: i32,
    z0: i32,
    base: i32,
    rot: u8,
    layout: u64,
}

impl Site {
    /// Local (x, y, z) to world. The turns stay inside the footprint square.
    fn world(&self, x: i32, y: i32, z: i32) -> [i32; 3] {
        let m = SIZE - 1;
        let (dx, dz) = match self.rot & 3 {
            0 => (x, z),
            1 => (m - z, x),
            2 => (m - x, m - z),
            _ => (z, m - x),
        };
        [self.x0 + dx, self.base + y, self.z0 + dz]
    }

    /// World (x, z) to local.
    fn local(&self, wx: i32, wz: i32) -> (i32, i32) {
        let m = SIZE - 1;
        let (dx, dz) = (wx - self.x0, wz - self.z0);
        match self.rot & 3 {
            0 => (dx, dz),
            1 => (dz, m - dx),
            2 => (m - dx, m - dz),
            _ => (m - dz, dx),
        }
    }

    /// The piece's box: the footprint with its apron, from `low` (world) to the top.
    fn bounds(&self, low: i32) -> BoundingBox {
        let a = self.world(-APRON, 0, -APRON);
        let b = self.world(SIZE - 1 + APRON, TOP, SIZE - 1 + APRON);
        BoundingBox::from_corners([a[0], low, a[2]], b)
    }
}

/// The monument a candidate chunk starts, if its sea floor takes one, with the
/// lowest floor sampled under it.
fn site(seed: i64, chunk_x: i32, chunk_z: i32) -> Option<(Site, i32)> {
    let w = world(seed);
    let (x0, z0) = (chunk_x * 16 + 8 - SIZE / 2, chunk_z * 16 + 8 - SIZE / 2);
    let (mut high, mut low) = (i32::MIN, i32::MAX);
    for &dz in &SAMPLES {
        for &dx in &SAMPLES {
            let s = w.sample((x0 + dx) as f64, (z0 + dz) as f64);
            if !s.ocean() {
                return None;
            }
            let f = floor_top(&s);
            high = high.max(f);
            low = low.min(f);
        }
    }
    if high - low > MAX_RELIEF || high + TOP + HEADROOM > SEA_LEVEL {
        return None;
    }
    let h = mix(mix(seed as u64 ^ 0x4D6F_6E75_6D65_6E74) ^ (((chunk_x as u32 as u64) << 32) | chunk_z as u32 as u64));
    Some((Site { x0, z0, base: high, rot: (h & 3) as u8, layout: mix(h ^ 0x9E37_79B9_7F4A_7C15) }, low))
}

pub struct WildMonument {
    keys: Keys,
}

impl StructureType for WildMonument {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let (mx, mz) = (chunk.x * 16 + 8, chunk.z * 16 + 8);
        // Over the sea floor the biome source answers the surface biome: a deep sea.
        if !cx.column_has_valid_biome(mx, mz, SEA_LEVEL - 1, SEA_LEVEL - 1) {
            return None;
        }
        let seed = cx.seed();
        let (site, low) = site(seed, chunk.x, chunk.z)?;
        let piece = MonumentPiece { seed, site, low: low - 1, keys: self.keys };
        Some(FoundStructure { position: [mx, site.base, mz], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, _metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{WILD_MONUMENT}: saved piece has no {what}"));
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(v)) => *v,
            _ => return Err(bad("seed")),
        };
        let layout = match tag.get(&"layout".into()) {
            Some(Tag::Long(v)) => *v as u64,
            _ => return Err(bad("layout")),
        };
        let v = match tag.get(&"site".into()) {
            Some(Tag::IntArray(v)) if v.len() == 5 => v.clone(),
            _ => return Err(bad("site")),
        };
        let site = Site { x0: v[0], z0: v[1], base: v[2], rot: (v[3] & 3) as u8, layout };
        Ok(Arc::new(MonumentPiece { seed, site, low: v[4], keys: self.keys }))
    }
}

#[derive(Debug)]
struct MonumentPiece {
    seed: i64,
    site: Site,
    /// The lowest y of its box (the floor under it, about).
    low: i32,
    keys: Keys,
}

impl StructurePiece for MonumentPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.site.bounds(self.low)
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let states = States::resolve(&self.keys, cx.metadata())?;
        let area = cx.chunk_box();
        let (ax, az) = self.site.local(area.min[0], area.min[2]);
        let (bx, bz) = self.site.local(area.max[0], area.max[2]);
        let clip = BoundingBox::from_corners(
            [ax, area.min[1] - self.site.base, az],
            [bx, area.max[1] - self.site.base, bz],
        );
        let mut b = Build { cx, states, keys: self.keys, site: self.site, clip, off: [0; 3] };
        b.monument(&Layout::new(self.site.layout));
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        let s = self.site;
        tag.insert("seed".into(), Tag::Long(self.seed));
        tag.insert("layout".into(), Tag::Long(s.layout as i64));
        tag.insert("site".into(), Tag::IntArray(vec![s.x0, s.z0, s.base, s.rot as i32, self.low]));
    }
}

// ---------------------------------------------------------------------------------------------
// The room graph (vanilla `MonumentBuilding.generateRoomGraph` and its room fitters)
// ---------------------------------------------------------------------------------------------

/// Cells of the room grid: x 0..5, z 0..4 (front to back), y 0..3, by `x + 5z + 25y`.
const CELLS: usize = 75;
const DOWN: usize = 0;
const UP: usize = 1;
const BACK: usize = 2;
const FRONT: usize = 3;
const WEST: usize = 4;
const EAST: usize = 5;
/// The step to the neighbour each way; a way's opposite is `way ^ 1`.
const STEP: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, 1], [0, 0, -1], [-1, 0, 0], [1, 0, 0]];
/// The entry room, behind the entrance.
const SOURCE: [i32; 3] = [2, 0, 0];

/// Whether the grid has cell (x, y, z): two full layers of 5x4, and 3x2 on top.
fn exists(x: i32, y: i32, z: i32) -> bool {
    (0..5).contains(&x)
        && (0..4).contains(&z)
        && (y == 0 || y == 1 || (y == 2 && (1..=3).contains(&x) && z <= 1))
}

fn index(c: [i32; 3]) -> usize {
    (c[0] + 5 * c[2] + 25 * c[1]) as usize
}

fn coords(i: usize) -> [i32; 3] {
    let i = i as i32;
    [i % 5, i / 25, i / 5 % 5]
}

/// What lies past a cell's side.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    Wall,
    Cell(usize),
    /// The penthouse (up from the top middle room) or a wing (in front of the
    /// middle layer's outer rooms): always open.
    Special,
}

fn link(i: usize, d: usize) -> Link {
    let c = coords(i);
    let n = [c[0] + STEP[d][0], c[1] + STEP[d][1], c[2] + STEP[d][2]];
    if exists(n[0], n[1], n[2]) {
        return Link::Cell(index(n));
    }
    match (c, d) {
        ([2, 2, 0], UP) | ([0, 1, 0], FRONT) | ([4, 1, 0], FRONT) => Link::Special,
        _ => Link::Wall,
    }
}

/// A splitmix sequence for the layout's choices.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }

    fn below(&mut self, n: u32) -> u32 {
        (((self.next() >> 32) * n as u64) >> 32) as u32
    }

    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i as u32 + 1) as usize;
            v.swap(i, j);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Entry,
    /// One cell, with one of vanilla's three designs.
    Simple(u8),
    /// One cell open only downwards: the wet-sponge room.
    Sponge,
    /// Two or four cells merged.
    Double,
}

/// A room: the cells `lo..=hi`.
#[derive(Clone, Copy)]
struct Room {
    lo: [i32; 3],
    hi: [i32; 3],
    kind: Kind,
}

impl Room {
    fn holds(&self, c: [i32; 3]) -> bool {
        (0..3).all(|k| c[k] >= self.lo[k] && c[k] <= self.hi[k])
    }

    fn cells(&self) -> impl Iterator<Item = [i32; 3]> + '_ {
        (self.lo[1]..=self.hi[1]).flat_map(move |y| {
            (self.lo[2]..=self.hi[2]).flat_map(move |z| (self.lo[0]..=self.hi[0]).map(move |x| [x, y, z]))
        })
    }
}

struct Layout {
    /// Each cell's open sides.
    open: [[bool; 6]; CELLS],
    /// The core's west cell column (its cells are x..x+1, y 0..1, z 2..3).
    core_x: i32,
    rooms: Vec<Room>,
    /// The west wing's chamber design (the east wing has the other one).
    west_wing: u8,
}

impl Layout {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed);
        let mut open = [[false; 6]; CELLS];
        let cells: Vec<usize> = (0..CELLS).filter(|&i| exists(coords(i)[0], coords(i)[1], coords(i)[2])).collect();
        for &i in &cells {
            for (d, o) in open[i].iter_mut().enumerate() {
                *o = link(i, d) != Link::Wall;
            }
        }
        let core_x = rng.below(4) as i32;
        let mut claimed = [false; CELLS];
        claimed[index(SOURCE)] = true;
        for k in 0..8 {
            claimed[index([core_x + (k & 1), (k >> 1) & 1, 2 + (k >> 2)])] = true;
        }

        // Close up to two doors per room at random, keeping every room reachable
        // from the entry (vanilla's `findSource` check).
        let mut order = cells.clone();
        rng.shuffle(&mut order);
        for &i in &order {
            let (mut closed, mut tries) = (0, 0);
            while closed < 2 && tries < 5 {
                tries += 1;
                let d = rng.below(6) as usize;
                let Link::Cell(n) = link(i, d) else { continue };
                if !open[i][d] {
                    continue;
                }
                open[i][d] = false;
                open[n][d ^ 1] = false;
                let reached = reach(&open);
                if reached[i] && reached[n] {
                    closed += 1;
                } else {
                    open[i][d] = true;
                    open[n][d ^ 1] = true;
                }
            }
        }

        // Fit rooms in the same order: double XY, double YZ, double Z, double X,
        // double Y, the sponge room, then a simple room.
        let mut rooms = vec![Room { lo: SOURCE, hi: SOURCE, kind: Kind::Entry }];
        for &i in &order {
            if claimed[i] {
                continue;
            }
            let c = coords(i);
            let free = |claimed: &[bool; CELLS], i: usize, d: usize| match link(i, d) {
                Link::Cell(n) if open[i][d] && !claimed[n] => Some(n),
                _ => None,
            };
            let mut take = |claimed: &mut [bool; CELLS], ids: &[usize], hi: [i32; 3], kind: Kind| {
                for &n in ids {
                    claimed[n] = true;
                }
                rooms.push(Room { lo: c, hi, kind });
            };
            let (east, up, back) = (free(&claimed, i, EAST), free(&claimed, i, UP), free(&claimed, i, BACK));
            if let (Some(e), Some(u)) = (east, up) {
                if let Some(eu) = free(&claimed, e, UP) {
                    take(&mut claimed, &[i, e, u, eu], [c[0] + 1, c[1] + 1, c[2]], Kind::Double);
                    continue;
                }
            }
            if let (Some(b), Some(u)) = (back, up) {
                if let Some(bu) = free(&claimed, b, UP) {
                    take(&mut claimed, &[i, b, u, bu], [c[0], c[1] + 1, c[2] + 1], Kind::Double);
                    continue;
                }
            }
            if let Some(b) = back {
                take(&mut claimed, &[i, b], [c[0], c[1], c[2] + 1], Kind::Double);
            } else if let Some(e) = east {
                take(&mut claimed, &[i, e], [c[0] + 1, c[1], c[2]], Kind::Double);
            } else if let Some(u) = up {
                take(&mut claimed, &[i, u], [c[0], c[1] + 1, c[2]], Kind::Double);
            } else if [WEST, EAST, BACK, FRONT, UP].iter().all(|&d| !open[i][d]) {
                take(&mut claimed, &[i], c, Kind::Sponge);
            } else {
                let design = rng.below(3) as u8;
                take(&mut claimed, &[i], c, Kind::Simple(design));
            }
        }
        let west_wing = rng.below(2) as u8;
        Self { open, core_x, rooms, west_wing }
    }
}

/// The cells the entry reaches through open sides.
fn reach(open: &[[bool; 6]; CELLS]) -> [bool; CELLS] {
    let mut seen = [false; CELLS];
    let mut todo = vec![index(SOURCE)];
    seen[index(SOURCE)] = true;
    while let Some(i) = todo.pop() {
        for d in 0..6 {
            if let Link::Cell(n) = link(i, d) {
                if open[i][d] && !seen[n] {
                    seen[n] = true;
                    todo.push(n);
                }
            }
        }
    }
    seen
}

/// A grid cell's corner in building coordinates: the grid starts at (9, 0, 22),
/// cells are 8x4x8.
fn origin(c: [i32; 3]) -> [i32; 3] {
    [9 + 8 * c[0], 4 * c[1], 22 + 8 * c[2]]
}

// ---------------------------------------------------------------------------------------------
// The builder
// ---------------------------------------------------------------------------------------------

struct Build<'a> {
    cx: &'a mut dyn PieceContext,
    states: States,
    keys: Keys,
    site: Site,
    /// The chunk being placed, in building coordinates.
    clip: BoundingBox,
    /// Added to every position: the corner of the sub-piece being drawn.
    off: [i32; 3],
}

impl Build<'_> {
    /// Vanilla's `generateBox`: the box between two corners, inclusive.
    #[allow(clippy::too_many_arguments)]
    fn fill(&mut self, b: Blk, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        let [ox, oy, oz] = self.off;
        let c = self.clip;
        let lo = [(x0.min(x1) + ox).max(c.min[0]), (y0.min(y1) + oy).max(c.min[1]), (z0.min(z1) + oz).max(c.min[2])];
        let hi = [(x0.max(x1) + ox).min(c.max[0]), (y0.max(y1) + oy).min(c.max[1]), (z0.max(z1) + oz).min(c.max[2])];
        if (0..3).any(|k| lo[k] > hi[k]) {
            return;
        }
        let state = self.states.of(b);
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    self.cx.set_block(self.site.world(x, y, z), state);
                }
            }
        }
    }

    fn put(&mut self, b: Blk, x: i32, y: i32, z: i32) {
        self.fill(b, x, y, z, x, y, z);
    }

    /// Vanilla's `generateWaterBox`.
    fn water(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        self.fill(Water, x0, y0, z0, x1, y1, z1);
    }

    /// Vanilla's `fillColumnDown`: bricks from under the base down to the floor.
    fn column_down(&mut self, x: i32, z: i32) {
        let c = self.clip;
        if x < c.min[0] || x > c.max[0] || z < c.min[2] || z > c.max[2] {
            return;
        }
        let state = self.states.of(Light);
        for y in (-PILLAR_DEPTH..0).rev() {
            if y < c.min[1] {
                return;
            }
            let pos = self.site.world(x, y, z);
            match self.cx.block(pos) {
                Some(s) if self.cx.is_air(s) || self.keys.open(s.block()) => {
                    self.cx.set_block(pos, state);
                }
                _ => return,
            }
        }
    }

    /// An elder guardian at (x, y, z), placed with the chunk that holds it.
    fn elder(&mut self, x: i32, y: i32, z: i32) {
        let [ox, oy, oz] = self.off;
        let p = self.site.world(x + ox, y + oy, z + oz);
        if !self.cx.chunk_box().is_inside(p) {
            return;
        }
        let mut c = Compound::new();
        c.insert("id".into(), Tag::String("minecraft:elder_guardian".into()));
        let pos = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
        c.insert("Pos".into(), Tag::List(pos.iter().map(|v| Tag::Double(v.to_bits())).collect()));
        c.insert("PersistenceRequired".into(), Tag::Byte(1));
        c.insert("horizon:finalize".into(), Tag::Byte(1));
        self.cx.entity(c);
    }

    /// A 0..1 hash of a position, for per-block choices.
    fn chance(&self, x: i32, y: i32, z: i32) -> u64 {
        mix(self.site.layout ^ mix(((x as u32 as u64) << 40) ^ ((y as u32 as u64) << 20) ^ z as u32 as u64))
    }

    fn monument(&mut self, layout: &Layout) {
        // Vanilla `MonumentBuilding.postProcess`: water through the whole volume,
        // then the shell, the pillars and the apron, then the rooms.
        self.water(0, 0, 0, SIZE - 1, TOP, SIZE - 1);
        self.wing(false, 0);
        self.wing(true, 33);
        self.entrance_arches();
        self.entrance_wall();
        self.roof();
        self.tiers();
        self.pillars();
        self.apron();
        for room in &layout.rooms {
            self.room(layout, room);
        }
        self.core(layout.core_x);
        self.wing_room(1, layout.west_wing);
        self.wing_room(34, 1 - layout.west_wing);
        self.penthouse();
    }

    /// `generateWing`: a front wing, x `xoff..xoff + 24`, z 0..20.
    fn wing(&mut self, flipped: bool, xoff: i32) {
        self.fill(Gray, xoff, 0, 0, xoff + 24, 0, 20);
        self.water(xoff, 1, 0, xoff + 24, 10, 20);
        for i in 0..4 {
            self.fill(Light, xoff + i, i + 1, i, xoff + i, i + 1, 20);
            self.fill(Light, xoff + i + 7, i + 5, i + 7, xoff + i + 7, i + 5, 20);
            self.fill(Light, xoff + 17 - i, i + 5, i + 7, xoff + 17 - i, i + 5, 20);
            self.fill(Light, xoff + 24 - i, i + 1, i, xoff + 24 - i, i + 1, 20);
            self.fill(Light, xoff + i + 1, i + 1, i, xoff + 23 - i, i + 1, i);
            self.fill(Light, xoff + i + 8, i + 5, i + 7, xoff + 16 - i, i + 5, i + 7);
        }
        self.fill(Gray, xoff + 4, 4, 4, xoff + 6, 4, 20);
        self.fill(Gray, xoff + 7, 4, 4, xoff + 17, 4, 6);
        self.fill(Gray, xoff + 18, 4, 4, xoff + 20, 4, 20);
        self.fill(Gray, xoff + 11, 8, 11, xoff + 13, 8, 20);
        for z in [12, 15, 18] {
            self.put(Black, xoff + 12, 9, z);
        }
        let x1 = xoff + if flipped { 19 } else { 5 };
        let x2 = xoff + if flipped { 5 } else { 19 };
        for z in (5..=20).rev().step_by(3) {
            self.put(Black, x1, 5, z);
        }
        for z in (7..=19).rev().step_by(3) {
            self.put(Black, x2, 5, z);
        }
        for i in 0..4 {
            let x = if flipped { xoff + 24 - (17 - i * 3) } else { xoff + 17 - i * 3 };
            self.put(Black, x, 5, 5);
        }
        self.put(Black, x2, 5, 5);
        self.fill(Gray, xoff + 11, 1, 12, xoff + 13, 7, 12);
        self.fill(Gray, xoff + 12, 1, 11, xoff + 12, 7, 13);
    }

    /// `generateEntranceArchs`: the channel between the wings, under four arches.
    fn entrance_arches(&mut self) {
        self.water(25, 0, 0, 32, 8, 20);
        for i in 0..4 {
            let z = 5 + i * 4;
            self.fill(Light, 24, 2, z, 24, 4, z);
            self.fill(Light, 22, 4, z, 23, 4, z);
            self.put(Light, 25, 5, z);
            self.put(Light, 26, 6, z);
            self.put(Lamp, 26, 5, z);
            self.fill(Light, 33, 2, z, 33, 4, z);
            self.fill(Light, 34, 4, z, 35, 4, z);
            self.put(Light, 32, 5, z);
            self.put(Light, 31, 6, z);
            self.put(Lamp, 31, 5, z);
            self.fill(Gray, 27, 6, z, 30, 6, z);
        }
    }

    /// `generateEntranceWall`: the main block's front face, z 21, with the door.
    fn entrance_wall(&mut self) {
        self.fill(Gray, 15, 0, 21, 42, 0, 21);
        self.water(26, 1, 21, 31, 3, 21);
        self.fill(Gray, 21, 12, 21, 36, 12, 21);
        self.fill(Gray, 17, 11, 21, 40, 11, 21);
        self.fill(Gray, 16, 10, 21, 41, 10, 21);
        self.fill(Gray, 15, 7, 21, 42, 9, 21);
        self.fill(Gray, 16, 6, 21, 41, 6, 21);
        self.fill(Gray, 17, 5, 21, 40, 5, 21);
        self.fill(Gray, 21, 4, 21, 36, 4, 21);
        self.fill(Gray, 22, 3, 21, 26, 3, 21);
        self.fill(Gray, 31, 3, 21, 35, 3, 21);
        self.fill(Gray, 23, 2, 21, 25, 2, 21);
        self.fill(Gray, 32, 2, 21, 34, 2, 21);
        self.fill(Light, 28, 4, 20, 29, 4, 21);
        for (x, y) in [(27, 3), (30, 3), (26, 2), (31, 2), (25, 1), (32, 1)] {
            self.put(Light, x, y, 21);
        }
        for i in 0..7 {
            self.put(Black, 28 - i, 6 + i, 21);
            self.put(Black, 29 + i, 6 + i, 21);
        }
        for i in 0..4 {
            self.put(Black, 28 - i, 9 + i, 21);
            self.put(Black, 29 + i, 9 + i, 21);
        }
        self.put(Black, 28, 12, 21);
        self.put(Black, 29, 12, 21);
        for i in 0..3 {
            for y in [8, 9] {
                self.put(Black, 22 - i * 2, y, 21);
                self.put(Black, 35 + i * 2, y, 21);
            }
        }
        self.water(15, 13, 21, 42, 15, 21);
        self.water(15, 1, 21, 15, 6, 21);
        self.water(16, 1, 21, 16, 5, 21);
        self.water(17, 1, 21, 20, 4, 21);
        self.water(21, 1, 21, 21, 3, 21);
        self.water(22, 1, 21, 22, 2, 21);
        self.water(23, 1, 21, 24, 1, 21);
        self.water(42, 1, 21, 42, 6, 21);
        self.water(41, 1, 21, 41, 5, 21);
        self.water(37, 1, 21, 40, 4, 21);
        self.water(36, 1, 21, 36, 3, 21);
        self.water(33, 1, 21, 34, 1, 21);
        self.water(35, 1, 21, 35, 2, 21);
    }

    /// `generateRoofPiece`: the stepped roof over the penthouse, with its lamps.
    fn roof(&mut self) {
        self.fill(Gray, 21, 0, 22, 36, 0, 36);
        self.water(21, 1, 22, 36, TOP, 36);
        for i in 0..4 {
            self.fill(Light, 21 + i, 13 + i, 21 + i, 36 - i, 13 + i, 21 + i);
            self.fill(Light, 21 + i, 13 + i, 36 - i, 36 - i, 13 + i, 36 - i);
            self.fill(Light, 21 + i, 13 + i, 22 + i, 21 + i, 13 + i, 35 - i);
            self.fill(Light, 36 - i, 13 + i, 22 + i, 36 - i, 13 + i, 35 - i);
        }
        self.fill(Gray, 25, 16, 25, 32, 16, 32);
        for (x, z) in [(25, 25), (32, 25), (25, 32), (32, 32)] {
            self.fill(Light, x, 17, z, x, 19, z);
        }
        // The four lamps on the crown, each under a brick and beside another.
        for (x, z, lx, lz) in [(26, 26, 27, 27), (26, 31, 27, 30), (31, 31, 30, 30), (31, 26, 30, 27)] {
            self.put(Light, x, 20, z);
            self.put(Light, lx, 21, lz);
            self.put(Lamp, lx, 20, lz);
        }
        self.fill(Gray, 28, 21, 27, 29, 21, 27);
        self.fill(Gray, 27, 21, 28, 27, 21, 29);
        self.fill(Gray, 28, 21, 30, 29, 21, 30);
        self.fill(Gray, 30, 21, 28, 30, 21, 29);
    }

    /// `generateLowerWall`, `generateMiddleWall` and `generateUpperWall`: the main
    /// block's three stepped tiers on its west, back and east sides, each a
    /// 4-block brick slope and a 3-block prismarine terrace with dark dots.
    fn tiers(&mut self) {
        let m = SIZE - 1;
        self.fill(Gray, 0, 0, 21, m, 0, m);
        for t in 0..3 {
            let (inset, y) = (7 * t, 4 * t);
            for i in 0..4 {
                self.band(Light, inset + i, inset + i, y + 1 + i);
            }
            self.band(Gray, inset + 4, inset + 6, y + 4);
            let dot = inset + 5;
            for z in (23..=m - dot).step_by(3) {
                self.put(Black, dot, y + 5, z);
                self.put(Black, m - dot, y + 5, z);
            }
            for x in (dot..=m - dot).step_by(3) {
                self.put(Black, x, y + 5, m - dot);
            }
        }
    }

    /// The west, back and east sides of the main block between insets `a..=b`.
    fn band(&mut self, b: Blk, a: i32, b2: i32, y: i32) {
        let m = SIZE - 1;
        self.fill(b, a, y, 21, b2, y, m - a);
        self.fill(b, m - b2, y, 21, m - a, y, m - a);
        self.fill(b, a, y, m - b2, m - a, y, m - a);
    }

    /// The 4x4 brick pillars round the edge, down to the floor (none under the
    /// entrance).
    fn pillars(&mut self) {
        for x in 0..7 {
            let mut z = 0;
            while z < 7 {
                if z == 0 && x == 3 {
                    z = 6;
                }
                let (xx, zz) = (x * 9, z * 9);
                for xa in 0..4 {
                    for za in 0..4 {
                        self.put(Light, xx + xa, 0, zz + za);
                        self.column_down(xx + xa, zz + za);
                    }
                }
                z += if x != 0 && x != 6 { 6 } else { 1 };
            }
        }
    }

    /// Five rings of water around the footprint, each 2 blocks higher, cutting
    /// back any floor that rises around it.
    fn apron(&mut self) {
        for i in 0..APRON {
            let m = SIZE;
            self.water(-1 - i, i * 2, -1 - i, -1 - i, TOP, m + i);
            self.water(m + i, i * 2, -1 - i, m + i, TOP, m + i);
            self.water(-i, i * 2, -1 - i, m - 1 + i, TOP, -1 - i);
            self.water(-i, i * 2, m + i, m - 1 + i, TOP, m + i);
        }
    }

    /// `generateDefaultFloor`: a room's prismarine floor, with a brick-rimmed 2x2
    /// hole in the middle when it opens downwards.
    fn floor(&mut self, o: [i32; 3], down: bool) {
        let [x, y, z] = o;
        if !down {
            self.fill(Gray, x, y, z, x + 7, y, z + 7);
            return;
        }
        self.fill(Gray, x, y, z, x + 2, y, z + 7);
        self.fill(Gray, x + 5, y, z, x + 7, y, z + 7);
        self.fill(Gray, x + 3, y, z, x + 4, y, z + 2);
        self.fill(Gray, x + 3, y, z + 5, x + 4, y, z + 7);
        self.fill(Light, x + 3, y, z + 2, x + 4, y, z + 2);
        self.fill(Light, x + 3, y, z + 5, x + 4, y, z + 5);
        self.fill(Light, x + 2, y, z + 3, x + 2, y, z + 4);
        self.fill(Light, x + 5, y, z + 3, x + 5, y, z + 4);
        self.water(x + 3, y, z + 3, x + 4, y, z + 4);
    }

    /// A grid room: water inside, floors, ceilings, walls with their doors, and
    /// its design.
    fn room(&mut self, layout: &Layout, room: &Room) {
        let lo = origin(room.lo);
        let hi = origin(room.hi);
        self.water(lo[0], lo[1] + 1, lo[2], hi[0] + 7, hi[1] + 3, hi[2] + 7);
        let stripe = if room.kind == Kind::Sponge { Black } else { Gray };
        let cells: Vec<[i32; 3]> = room.cells().collect();
        for &c in &cells {
            let o = origin(c);
            let open = layout.open[index(c)];
            if c[1] == room.lo[1] {
                if c[1] == 0 {
                    self.fill(Gray, o[0], 0, o[2], o[0] + 7, 0, o[2] + 7);
                } else {
                    self.floor(o, open[DOWN]);
                }
            }
            if c[1] == room.hi[1] && !exists(c[0], c[1] + 1, c[2]) {
                self.fill(Gray, o[0], o[1] + 4, o[2], o[0] + 7, o[1] + 4, o[2] + 7);
            }
            // A tall room has no floor between its layers: its walls run on through.
            let top = if c[1] < room.hi[1] { o[1] + 4 } else { o[1] + 3 };
            for d in [WEST, EAST, FRONT, BACK] {
                let n = [c[0] + STEP[d][0], c[1], c[2] + STEP[d][2]];
                if room.holds(n) {
                    continue;
                }
                for y in o[1] + 1..=top {
                    let b = if y - o[1] == 2 { stripe } else { Light };
                    self.side(d, o, y, y, b, 0, 7);
                }
                if open[d] {
                    self.side(d, o, o[1] + 1, o[1] + 2, Water, 3, 4);
                }
            }
        }
        match room.kind {
            Kind::Entry => {
                let o = origin(room.lo);
                let [x, _, z] = o;
                self.fill(Light, x, 3, z, x + 2, 3, z + 7);
                self.fill(Light, x + 5, 3, z, x + 7, 3, z + 7);
                self.fill(Light, x, 2, z, x + 1, 2, z + 7);
                self.fill(Light, x + 6, 2, z, x + 7, 2, z + 7);
                // The side doors through the ledges, and the way in from the entrance channel.
                let open = layout.open[index(room.lo)];
                if open[WEST] {
                    self.water(x, 1, z + 3, x + 1, 2, z + 4);
                }
                if open[EAST] {
                    self.water(x + 6, 1, z + 3, x + 7, 2, z + 4);
                }
                self.water(x + 3, 1, z, x + 4, 3, z);
            }
            Kind::Simple(design) => {
                let o = origin(room.lo);
                let open = layout.open[index(room.lo)];
                let shaft = open[DOWN] || open[UP];
                match design {
                    1 if !shaft => {
                        // A brick column in the middle with two lamps in it.
                        self.fill(Light, o[0] + 3, o[1] + 1, o[2] + 3, o[0] + 4, o[1] + 3, o[2] + 4);
                        self.put(Lamp, o[0] + 3, o[1] + 2, o[2] + 3);
                        self.put(Lamp, o[0] + 4, o[1] + 2, o[2] + 4);
                    }
                    2 if !open[DOWN] => {
                        // Lamps set in the floor.
                        self.fill(Lamp, o[0] + 3, o[1], o[2] + 3, o[0] + 4, o[1], o[2] + 4);
                    }
                    _ => self.lamp_corners(o),
                }
            }
            Kind::Sponge => {
                let o = origin(room.lo);
                for dx in 1..=6 {
                    for dz in 1..=6 {
                        let h = self.chance(o[0] + dx, o[1], o[2] + dz);
                        if h % 3 != 0 {
                            let y = o[1] + if (h >> 8) % 4 == 0 { 2 } else { 3 };
                            self.fill(Sponge, o[0] + dx, y, o[2] + dz, o[0] + dx, o[1] + 3, o[2] + dz);
                        }
                    }
                }
            }
            Kind::Double => {
                for &c in &cells {
                    let o = origin(c);
                    let open = layout.open[index(c)];
                    if c[1] == room.lo[1] && !open[DOWN] {
                        self.fill(Lamp, o[0] + 3, o[1], o[2] + 3, o[0] + 4, o[1], o[2] + 4);
                    }
                    if c[1] > room.lo[1] {
                        // A prismarine ledge round the walls where the floor would be.
                        for d in [WEST, EAST, FRONT, BACK] {
                            let n = [c[0] + STEP[d][0], c[1], c[2] + STEP[d][2]];
                            if !room.holds(n) {
                                self.ledge(d, o);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Vanilla's simple room design 0: a lamp between brick shelves in each corner.
    fn lamp_corners(&mut self, o: [i32; 3]) {
        let [x, y, z] = o;
        for (cx, cz) in [(0, 0), (5, 0), (0, 5), (5, 5)] {
            self.fill(Light, x + cx, y + 1, z + cz, x + cx + 2, y + 1, z + cz + 2);
            self.fill(Light, x + cx, y + 3, z + cz, x + cx + 2, y + 3, z + cz + 2);
            self.put(Lamp, x + cx + 1, y + 2, z + cz + 1);
        }
    }

    /// One row `ya..=yb` of a cell's side `d`, from `a` to `b` along it.
    #[allow(clippy::too_many_arguments)]
    fn side(&mut self, d: usize, o: [i32; 3], ya: i32, yb: i32, blk: Blk, a: i32, b: i32) {
        let [x, _, z] = o;
        match d {
            WEST => self.fill(blk, x, ya, z + a, x, yb, z + b),
            EAST => self.fill(blk, x + 7, ya, z + a, x + 7, yb, z + b),
            FRONT => self.fill(blk, x + a, ya, z, x + b, yb, z),
            _ => self.fill(blk, x + a, ya, z + 7, x + b, yb, z + 7),
        }
    }

    /// A 1-block prismarine ledge inside side `d` of the upper cell at `o`, at its
    /// floor height, leaving its door row free.
    fn ledge(&mut self, d: usize, o: [i32; 3]) {
        let [x, y, z] = o;
        match d {
            WEST => self.fill(Gray, x + 1, y, z + 1, x + 1, y, z + 6),
            EAST => self.fill(Gray, x + 6, y, z + 1, x + 6, y, z + 6),
            FRONT => self.fill(Gray, x + 1, y, z + 1, x + 6, y, z + 1),
            _ => self.fill(Gray, x + 1, y, z + 6, x + 6, y, z + 6),
        }
    }

    /// `OceanMonumentCoreRoom`: the 16x8x16 treasure room, eight gold blocks in a
    /// dark prismarine shell with lamps.
    fn core(&mut self, core_x: i32) {
        self.off = origin([core_x, 0, 2]);
        self.water(0, 1, 0, 15, 7, 15);
        self.fill(Gray, 0, 0, 0, 15, 0, 15);
        self.fill(Gray, 0, 8, 0, 15, 8, 15);
        self.fill(Light, 0, 7, 0, 0, 7, 15);
        self.fill(Light, 15, 7, 0, 15, 7, 15);
        self.fill(Light, 1, 7, 0, 15, 7, 0);
        self.fill(Light, 1, 7, 15, 14, 7, 15);
        for y in 1..=6 {
            let b = if y == 2 || y == 6 { Gray } else { Light };
            for x in [0, 15] {
                self.fill(b, x, y, 0, x, y, 1);
                self.fill(b, x, y, 6, x, y, 9);
                self.fill(b, x, y, 14, x, y, 15);
            }
            self.fill(b, 1, y, 0, 1, y, 0);
            self.fill(b, 6, y, 0, 9, y, 0);
            self.fill(b, 14, y, 0, 14, y, 0);
            self.fill(b, 1, y, 15, 14, y, 15);
        }
        self.fill(Black, 6, 3, 6, 9, 6, 9);
        self.fill(Gold, 7, 4, 7, 8, 5, 8);
        for y in [3, 6] {
            for x in [6, 9] {
                self.put(Lamp, x, y, 6);
                self.put(Lamp, x, y, 9);
            }
        }
        for (x, z) in [(5, 6), (5, 9), (10, 6), (10, 9), (6, 5), (9, 5), (6, 10), (9, 10)] {
            self.fill(Light, x, 1, z, x, 2, z);
        }
        for (x, z) in [(5, 5), (5, 10), (10, 5), (10, 10)] {
            self.fill(Light, x, 2, z, x, 6, z);
        }
        self.fill(Light, 5, 7, 1, 5, 7, 6);
        self.fill(Light, 10, 7, 1, 10, 7, 6);
        self.fill(Light, 5, 7, 9, 5, 7, 14);
        self.fill(Light, 10, 7, 9, 10, 7, 14);
        self.fill(Light, 1, 7, 5, 6, 7, 5);
        self.fill(Light, 1, 7, 10, 6, 7, 10);
        self.fill(Light, 9, 7, 5, 14, 7, 5);
        self.fill(Light, 9, 7, 10, 14, 7, 10);
        for (x, z) in [(2, 2), (2, 3), (3, 2), (13, 2), (13, 3), (12, 2), (2, 12), (2, 13), (3, 13), (13, 12), (13, 13), (12, 13)] {
            self.put(Light, x, 1, z);
        }
        self.off = [0; 3];
    }

    /// `OceanMonumentWingRoom`: an elder guardian's chamber in a wing, the box
    /// (`x`, 1, 1) to (`x` + 22, 8, 21), in one of vanilla's two designs.
    fn wing_room(&mut self, x: i32, design: u8) {
        self.off = [x, 1, 1];
        if design == 0 {
            for i in 0..4 {
                self.fill(Light, 10 - i, 3 - i, 20 - i, 12 + i, 3 - i, 20);
            }
            self.fill(Light, 7, 0, 6, 15, 0, 16);
            self.fill(Light, 6, 0, 6, 6, 3, 20);
            self.fill(Light, 16, 0, 6, 16, 3, 20);
            self.fill(Light, 7, 1, 7, 7, 1, 20);
            self.fill(Light, 15, 1, 7, 15, 1, 20);
            self.fill(Light, 7, 1, 6, 9, 3, 6);
            self.fill(Light, 13, 1, 6, 15, 3, 6);
            self.fill(Light, 8, 1, 7, 9, 1, 7);
            self.fill(Light, 13, 1, 7, 14, 1, 7);
            self.fill(Light, 9, 0, 5, 13, 0, 5);
            self.fill(Black, 10, 0, 7, 12, 0, 7);
            self.fill(Black, 8, 0, 10, 8, 0, 12);
            self.fill(Black, 14, 0, 10, 14, 0, 12);
            for z in (7..=18).rev().step_by(3) {
                self.put(Lamp, 6, 3, z);
                self.put(Lamp, 16, 3, z);
            }
            for (x, z) in [(10, 10), (12, 10), (10, 12), (12, 12)] {
                self.put(Lamp, x, 0, z);
            }
            self.put(Lamp, 8, 3, 6);
            self.put(Lamp, 14, 3, 6);
            for (x, z) in [(4, 4), (18, 4), (4, 18), (18, 18)] {
                self.fill(Light, x, 0, z, x, 2, z);
            }
            self.put(Light, 9, 7, 20);
            self.put(Light, 13, 7, 20);
            self.fill(Light, 6, 0, 21, 7, 4, 21);
            self.fill(Light, 15, 0, 21, 16, 4, 21);
            self.elder(11, 2, 16);
        } else {
            self.fill(Light, 9, 3, 18, 13, 3, 20);
            self.fill(Light, 9, 0, 18, 9, 2, 18);
            self.fill(Light, 13, 0, 18, 13, 2, 18);
            self.fill(Light, 7, 3, 7, 15, 3, 14);
            for x in [10, 12] {
                self.fill(Light, x, 0, 10, x, 6, 10);
                self.fill(Light, x, 0, 12, x, 6, 12);
                for (y, z) in [(0, 10), (0, 12), (4, 10), (4, 12)] {
                    self.put(Lamp, x, y, z);
                }
            }
            for x in [8, 14] {
                self.fill(Light, x, 0, 7, x, 2, 7);
                self.fill(Light, x, 0, 14, x, 2, 14);
            }
            self.fill(Black, 8, 3, 8, 8, 3, 13);
            self.fill(Black, 14, 3, 8, 14, 3, 13);
            self.elder(11, 5, 13);
        }
        self.off = [0; 3];
    }

    /// `OceanMonumentPenthouse`: the room under the roof, (22, 13, 22) to (35, 17, 35),
    /// with a hole down to the top middle room and the third elder guardian.
    fn penthouse(&mut self) {
        self.off = [22, 13, 22];
        self.fill(Light, 2, -1, 2, 11, -1, 11);
        self.fill(Gray, 0, -1, 0, 1, -1, 11);
        self.fill(Gray, 12, -1, 0, 13, -1, 11);
        self.fill(Gray, 2, -1, 0, 11, -1, 1);
        self.fill(Gray, 2, -1, 12, 11, -1, 13);
        self.fill(Light, 0, 0, 0, 0, 0, 13);
        self.fill(Light, 13, 0, 0, 13, 0, 13);
        self.fill(Light, 1, 0, 0, 12, 0, 0);
        self.fill(Light, 1, 0, 13, 12, 0, 13);
        for i in (2..=11).step_by(3) {
            self.put(Lamp, 0, 0, i);
            self.put(Lamp, 13, 0, i);
            self.put(Lamp, i, 0, 0);
        }
        self.fill(Light, 2, 0, 3, 4, 0, 9);
        self.fill(Light, 9, 0, 3, 11, 0, 9);
        self.fill(Light, 4, 0, 9, 9, 0, 11);
        for (x, z) in [(5, 8), (8, 8), (10, 10), (3, 10)] {
            self.put(Light, x, 0, z);
        }
        self.fill(Black, 3, 0, 3, 3, 0, 7);
        self.fill(Black, 10, 0, 3, 10, 0, 7);
        self.fill(Black, 6, 0, 10, 7, 0, 10);
        for x in [3, 10] {
            for z in (2..=8).step_by(3) {
                self.fill(Light, x, 0, z, x, 2, z);
            }
        }
        self.fill(Light, 5, 0, 10, 5, 2, 10);
        self.fill(Light, 8, 0, 10, 8, 2, 10);
        self.fill(Black, 6, -1, 7, 7, -1, 8);
        self.water(6, -1, 3, 7, -1, 4);
        self.elder(6, 1, 6);
        self.off = [0; 3];
    }
}

#[allow(dead_code)]
fn _assert_shareable() {
    fn shareable<T: Send + Sync + 'static>() {}
    shareable::<WildMonument>();
    shareable::<MonumentPiece>();
}
