//! The city's chunk writer, as the structure `goudatry:metropolis` (spec §8.3).
//!
//! Like `goudatry:wild_decor`, its set (`structure_set/metropolis.json`) tries
//! every chunk. A chunk gets a start when a city touches it
//! (`CityPlan::touches_chunk`: core, fringe, farms, estate, coast box, hospital
//! lot, transit). The one piece covers the chunk over the whole world height (a
//! conservative constant: transit runs below the streets, towers rise to the build
//! limit) and saves only the seed and its chunk; everything else is recomputed.
//!
//! `post_process` builds the chunk into a [`Buffer`] (the [`BlockSink`]):
//! transit, the owner chain, the overlays (see `registry`), then writes the
//! buffer out, applying the carve rule. Block states are resolved once per piece
//! per block used; block entities and entities go out with their blocks.
//!
//! It runs in the `top_layer_modification` step, the last one: after the water
//! (`lakes`), wild decor (`surface_structures`), ores and every biome feature of
//! the chunk (lava lakes, geodes, springs, mushrooms, glow lichen), so in its own
//! chunk the city's blocks are final. Structures place before the features of
//! their step, so `freeze_top_layer` still snows on cold cities.

use std::collections::BTreeMap;
use std::sync::Arc;

use mod_api::{
    BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext, PieceContext,
    StateConstraint, StructureError, StructurePiece, StructureType, Tag,
};

use super::blocks::{self, air, Blk, CityBlocks};
use super::registry::{OVERLAYS, OWNER_CHAIN, TRANSIT};
use super::types::{BlockSink, ChunkCtx, CityPlan, Natural, Owner, MAX_REACH};
use crate::terrain::density::floor_top;
use crate::terrain::geography::{MAX_Y, MIN_Y};
use crate::terrain::horizon::world;
use crate::terrain::landforms::block_properties;
use crate::terrain::World;

/// Registered id of the structure type.
pub const METROPOLIS: &str = "goudatry:metropolis";

/// The piece's vertical extent when no plan answers (a stale save): the whole world.
pub const PIECE_MIN_Y: i32 = MIN_Y;
pub const PIECE_MAX_Y: i32 = MAX_Y - 1;

/// The piece's Y range: the city's own, from the lowest transit floor and basin bed
/// to 300 above its highest street crossing (towers, spires and masts included).
/// Beyond the reach, the regional hospital's chunks add its lot: fill down to 24
/// under the floor, the building and the cleared air up to 48 over it.
fn y_range(plan: Option<&CityPlan>, chunk_x: i32, chunk_z: i32) -> (i32, i32) {
    let Some(p) = plan else { return (PIECE_MIN_Y, PIECE_MAX_Y) };
    let (mut lo, mut hi) = (p.data.y_min, p.data.y_max);
    let (x0, z0) = (chunk_x * 16, chunk_z * 16);
    if p.cheb(x0 + 8, z0 + 8) > MAX_REACH - 16 {
        if let Some(s) = super::sites::hospital::site(p).filter(|s| s.lot.touches_chunk(x0, z0)) {
            lo = lo.min(s.base_y - 32);
            hi = hi.max(s.base_y + 64);
        }
    }
    (lo.max(PIECE_MIN_Y), hi.min(PIECE_MAX_Y))
}

fn bounds(chunk_x: i32, chunk_z: i32, (lo, hi): (i32, i32)) -> BoundingBox {
    let (x0, z0) = (chunk_x * 16, chunk_z * 16);
    BoundingBox::new([x0, lo, z0], [x0 + 15, hi, z0 + 15])
}

pub struct Metropolis {
    pub keys: CityBlocks,
}

impl StructureType for Metropolis {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let world = world(seed);
        let plan = world.cities.city_for_chunk(&world, chunk.x, chunk.z)?;
        // Start at the chunk centre on the ground the biome source sees (the city's),
        // so the game finds a surface biome of the tag there.
        let (x, z) = (chunk.x * 16 + 8, chunk.z * 16 + 8);
        let y = floor_top(&world.sample(x as f64, z as f64));
        let y_range = y_range(Some(&plan), chunk.x, chunk.z);
        let piece = MetropolisPiece { seed, chunk_x: chunk.x, chunk_z: chunk.z, y_range, keys: self.keys.clone() };
        Some(FoundStructure { position: [x, y, z], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, _metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{METROPOLIS}: saved piece has no {what}"));
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(v)) => *v,
            _ => return Err(bad("seed")),
        };
        let (chunk_x, chunk_z) = match tag.get(&"chunk".into()) {
            Some(Tag::IntArray(v)) if v.len() == 2 => (v[0], v[1]),
            _ => return Err(bad("chunk")),
        };
        let world = world(seed);
        let y_range = y_range(world.cities.city_for_chunk(&world, chunk_x, chunk_z).as_deref(), chunk_x, chunk_z);
        Ok(Arc::new(MetropolisPiece { seed, chunk_x, chunk_z, y_range, keys: self.keys.clone() }))
    }
}

#[derive(Debug)]
struct MetropolisPiece {
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    /// The piece box's Y range (recomputed from the plan on load; never saved).
    y_range: (i32, i32),
    keys: CityBlocks,
}

impl StructurePiece for MetropolisPiece {
    fn bounding_box(&self) -> BoundingBox {
        bounds(self.chunk_x, self.chunk_z, self.y_range)
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let world = world(self.seed);
        let Some(plan) = world.cities.city_for_chunk(&world, self.chunk_x, self.chunk_z) else { return Ok(()) };
        let buffer = generate(&plan, &world, self.chunk_x, self.chunk_z);
        buffer.flush(cx, &self.keys)
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        tag.insert("seed".into(), Tag::Long(self.seed));
        tag.insert("chunk".into(), Tag::IntArray(vec![self.chunk_x, self.chunk_z]));
    }
}

/// Runs every pass of spec §8.3 over one chunk of `plan`.
pub fn generate<'w>(plan: &CityPlan, world: &'w World, chunk_x: i32, chunk_z: i32) -> Buffer<'w> {
    let (x0, z0) = (chunk_x * 16, chunk_z * 16);
    let mut buf = Buffer::new(world, x0, z0);
    let mut columns = Vec::with_capacity(256);
    for z in z0..z0 + 16 {
        for x in x0..x0 + 16 {
            columns.push(plan.column(world, x, z));
        }
    }
    let mut owners = vec![Owner::None; 256];

    // 1. Transit: every claiming writer, carving.
    buf.carver = true;
    for ctx in &columns {
        for w in TRANSIT {
            if w.claims(plan, ctx.x, ctx.z) {
                buf.writer = w.name();
                w.write(plan, ctx, &mut buf);
            }
        }
    }
    buf.carver = false;

    // A chunk the biomes don't admit keeps only its transit (spec §1.3.4).
    if !plan.admits_chunk(chunk_x, chunk_z) {
        return buf;
    }

    // 2. The owner chain: the first claim wins the column.
    for (i, ctx) in columns.iter().enumerate() {
        'chain: for &(owner, list) in OWNER_CHAIN {
            for w in list {
                if w.claims(plan, ctx.x, ctx.z) {
                    buf.writer = w.name();
                    w.write(plan, ctx, &mut buf);
                    owners[i] = owner;
                    break 'chain;
                }
            }
        }
    }

    // 3. Overlays, in order.
    let chunk = ChunkCtx { chunk_x, chunk_z, x0, z0, columns: &columns, owners: &owners };
    for pass in OVERLAYS {
        buf.carver = pass.carver;
        for w in pass.writers {
            buf.writer = w.name();
            w.write(plan, &chunk, &mut buf);
        }
    }
    buf.carver = false;
    buf
}

/// No block (a cell's layer left untouched).
const NONE: u16 = u16::MAX;

/// One block position's writes: the ordinary passes' last block, the carver
/// passes' last block, and whether a carver marked it as transit volume.
#[derive(Clone, Copy, Debug)]
struct Cell {
    block: u16,
    authored: u16,
    carved: bool,
}

const EMPTY: Cell = Cell { block: NONE, authored: NONE, carved: false };

impl Cell {
    /// The final block: carvers' blocks, then carved air, then the ordinary block.
    fn result(&self, air: u16) -> Option<(u16, bool)> {
        if self.authored != NONE {
            Some((self.authored, true))
        } else if self.carved {
            Some((air, true))
        } else if self.block != NONE {
            Some((self.block, false))
        } else {
            None
        }
    }
}

/// One column's cells over a window of heights that grows as writes arrive.
#[derive(Default)]
struct Column {
    base: i32,
    cells: Vec<Cell>,
}

impl Column {
    fn cell(&mut self, y: i32) -> &mut Cell {
        if self.cells.is_empty() {
            self.base = y;
            self.cells.push(EMPTY);
        } else if y < self.base {
            // Grow downwards with some slack, so a descending writer doesn't reallocate per block.
            let grow = (self.base - y + 16).min(self.base - MIN_Y) as usize;
            let mut cells = vec![EMPTY; grow];
            cells.extend_from_slice(&self.cells);
            self.cells = cells;
            self.base -= grow as i32;
        } else if y >= self.base + self.cells.len() as i32 {
            self.cells.resize((y - self.base + 1) as usize, EMPTY);
        }
        &mut self.cells[(y - self.base) as usize]
    }
}

/// The [`BlockSink`] for one chunk: collects every pass's writes, then writes the
/// result into the piece context in one go.
pub struct Buffer<'w> {
    world: &'w World,
    x0: i32,
    z0: i32,
    columns: Vec<Column>,
    /// Block entities by position, with the layer (carver or not) that wrote them.
    entities_at: BTreeMap<[i32; 3], (bool, Compound)>,
    spawns: Vec<Compound>,
    /// Whether the running pass is a carver pass.
    carver: bool,
    /// The running writer, for error messages.
    writer: &'static str,
    error: Option<String>,
}

impl<'w> Buffer<'w> {
    fn new(world: &'w World, x0: i32, z0: i32) -> Self {
        Self {
            world,
            x0,
            z0,
            columns: (0..256).map(|_| Column::default()).collect(),
            entities_at: BTreeMap::new(),
            spawns: Vec::new(),
            carver: false,
            writer: "",
            error: None,
        }
    }

    fn cell(&mut self, pos: [i32; 3]) -> Option<&mut Cell> {
        let (i, k) = (pos[0] - self.x0, pos[2] - self.z0);
        if !(0..16).contains(&i) || !(0..16).contains(&k) || pos[1] < MIN_Y || pos[1] >= MAX_Y {
            return None;
        }
        Some(self.columns[(i + 16 * k) as usize].cell(pos[1]))
    }

    /// Writes the result into the chunk: blocks (states resolved once each), block
    /// entities whose block survived, then entities. Fails after writing if any
    /// writer named an unlisted block.
    pub fn flush(self, cx: &mut dyn PieceContext, keys: &CityBlocks) -> Result<(), StructureError> {
        let names = &blocks::table().names;
        let mut states: Vec<Option<BlockState>> = vec![None; names.len()];
        let mut layers: BTreeMap<[i32; 3], bool> = BTreeMap::new();
        let air = air().0;
        for (c, column) in self.columns.iter().enumerate() {
            let (x, z) = (self.x0 + (c % 16) as i32, self.z0 + (c / 16) as i32);
            for (j, cell) in column.cells.iter().enumerate() {
                let Some((i, layer)) = cell.result(air) else { continue };
                let state = match states[i as usize] {
                    Some(s) => s,
                    None => {
                        let s = resolve(cx.metadata(), keys, Blk(i))?;
                        states[i as usize] = Some(s);
                        s
                    }
                };
                let pos = [x, column.base + j as i32, z];
                cx.set_block(pos, state);
                if self.entities_at.contains_key(&pos) {
                    layers.insert(pos, layer);
                }
            }
        }
        for (pos, (layer, nbt)) in self.entities_at {
            if layers.get(&pos) == Some(&layer) {
                cx.block_entity(pos, nbt);
            }
        }
        for nbt in self.spawns {
            cx.entity(nbt);
        }
        match self.error {
            Some(e) => Err(StructureError(e)),
            None => Ok(()),
        }
    }
}

fn resolve(m: &dyn BlockMetadata, keys: &CityBlocks, b: Blk) -> Result<BlockState, StructureError> {
    let name = b.name();
    let constraints: Vec<StateConstraint> = block_properties(name).iter().map(|&(k, v)| StateConstraint::new(k, v)).collect();
    BlockState::of(m, keys.key(b), &constraints).map_err(|e| StructureError(format!("{METROPOLIS}: block state {name}: {e:?}")))
}

impl BlockSink for Buffer<'_> {
    fn key(&self, block: &str) -> Option<Blk> {
        blocks::id(block)
    }

    fn put(&mut self, pos: [i32; 3], block: Blk) {
        let carver = self.carver;
        let Some(cell) = self.cell(pos) else { return };
        if carver {
            cell.authored = block.0;
        } else {
            cell.block = block.0;
        }
        // A new block in the same layer replaces that layer's block entity.
        if self.entities_at.get(&pos).is_some_and(|(layer, _)| *layer == carver) {
            self.entities_at.remove(&pos);
        }
    }

    fn set_be(&mut self, pos: [i32; 3], block: &str, nbt: Compound) {
        let Some(b) = self.key(block) else {
            self.unlisted(block);
            return;
        };
        if !self.in_chunk(pos[0], pos[2]) || pos[1] < MIN_Y || pos[1] >= MAX_Y {
            return;
        }
        self.put(pos, b);
        self.entities_at.insert(pos, (self.carver, nbt));
    }

    fn carve(&mut self, pos: [i32; 3]) {
        if let Some(cell) = self.cell(pos) {
            cell.carved = true;
        }
    }

    fn spawn(&mut self, nbt: Compound) {
        self.spawns.push(nbt);
    }

    fn natural(&self, x: i32, z: i32) -> Natural {
        Natural::of(self.world, x, z)
    }

    fn in_chunk(&self, x: i32, z: i32) -> bool {
        (0..16).contains(&(x - self.x0)) && (0..16).contains(&(z - self.z0))
    }

    fn unlisted(&mut self, block: &str) {
        if self.error.is_none() {
            self.error = Some(format!("{METROPOLIS}: {} names {block}, which no city BLOCKS list holds", self.writer));
        }
    }
}

#[allow(dead_code)]
fn _assert_shareable() {
    fn shareable<T: Send + Sync + 'static>() {}
    shareable::<Metropolis>();
    shareable::<MetropolisPiece>();
}
