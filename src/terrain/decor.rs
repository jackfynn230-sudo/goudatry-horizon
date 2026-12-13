//! The regions' decoration, as the structure `goudatry:wild_decor`.
//!
//! Trees, boulders, stone rings, spires, fins and crystal clusters are runs of
//! named blocks over a column's top block (`landforms::Features::details`, the Java
//! `details(x, z, floor)` band lists). With no mod feature types yet, they go in
//! the way the water does: the structure's set (`structure_set/wild_decor.json`)
//! tries every chunk, a chunk with a region biome in any quart (or ocean at its
//! centre, for the reefs and drowned vaults of `ocean_passages`, which own no
//! biome) gets a start if any column has runs, and its one piece covers the chunk
//! and places every column's runs. It runs in the
//! `surface_structures` step, after the surface rules.
//!
//! Like everything in worldgen it is deterministic and keeps no state: the piece
//! saves only the seed and its box, and recomputes the columns.

use std::collections::HashMap;
use std::sync::Arc;

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StateConstraint, StructureError, StructurePiece, StructureType, Tag,
};

use super::biomes::{is_region, quart_biome};
use super::density::floor_top;
use super::horizon::world;
use super::landforms::{block_id, block_properties, decor_blocks, Band};
use super::World;

/// Registered id of the structure type.
pub const WILD_DECOR: &str = "goudatry:wild_decor";

/// The block keys of every block the regions' decoration names.
pub struct Keys(HashMap<&'static str, BlockKey>);

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut keys = HashMap::new();
        for b in decor_blocks() {
            let id = block_id(b);
            if !keys.contains_key(id) {
                keys.insert(id, r.block_key(id));
            }
        }
        Self(keys)
    }

    /// Every decoration block with its properties, resolved once per piece.
    fn resolve(&self, m: &dyn BlockMetadata) -> Result<HashMap<&'static str, BlockState>, StructureError> {
        let mut states = HashMap::new();
        for b in decor_blocks() {
            let key = self.0[block_id(b)];
            let props: Vec<StateConstraint> =
                block_properties(b).into_iter().map(|(k, v)| StateConstraint::new(k, v)).collect();
            let state = BlockState::of(m, key, &props)
                .map_err(|e| StructureError(format!("{WILD_DECOR}: block state {b}: {e:?}")))?;
            states.insert(b, state);
        }
        Ok(states)
    }
}

/// The decoration runs of column (x, z).
fn bands(world: &World, x: i32, z: i32, out: &mut Vec<Band>) {
    out.clear();
    let floor = floor_top(&world.sample(x as f64, z as f64)) - 1;
    world.landforms.details(x, z, floor, out);
}

pub struct WildDecor {
    pub keys: Keys,
}

impl StructureType for WildDecor {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let world = world(seed);

        let start = (0..16)
            .find_map(|i| {
                let (qx, qz) = (chunk.x * 4 + i % 4, chunk.z * 4 + i / 4);
                is_region(quart_biome(&world, qx, qz)).then_some((qx * 4 + 2, qz * 4 + 2))
            })
            .or_else(|| {
                let (x, z) = (chunk.x * 16 + 8, chunk.z * 16 + 8);
                world.sample(x as f64, z as f64).ocean().then_some((x, z))
            })?;

        let (x0, z0) = (chunk.x * 16, chunk.z * 16);
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        let mut runs = Vec::new();
        for z in z0..z0 + 16 {
            for x in x0..x0 + 16 {
                bands(&world, x, z, &mut runs);
                for b in &runs {
                    low = low.min(b.from.min(b.to));
                    high = high.max(b.from.max(b.to));
                }
            }
        }
        if low > high {
            return None;
        }

        let states = self.keys.resolve(cx.metadata()).ok()?;
        let bounds = BoundingBox::new([x0, low, z0], [x0 + 15, high, z0 + 15]);
        let piece = DecorPiece { seed, bounds, states };
        Some(FoundStructure { position: [start.0, high, start.1], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{WILD_DECOR}: saved piece has no {what}"));
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(v)) => *v,
            _ => return Err(bad("seed")),
        };
        let b = match tag.get(&"box".into()) {
            Some(Tag::IntArray(v)) if v.len() == 6 => v.clone(),
            _ => return Err(bad("box")),
        };
        let states = self.keys.resolve(metadata)?;
        let bounds = BoundingBox::new([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
        Ok(Arc::new(DecorPiece { seed, bounds, states }))
    }
}

#[derive(Debug)]
struct DecorPiece {
    seed: i64,
    bounds: BoundingBox,
    states: HashMap<&'static str, BlockState>,
}

impl StructurePiece for DecorPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.bounds
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let world = world(self.seed);
        let area = cx.chunk_box();
        let mut runs = Vec::new();
        for z in area.min[2]..=area.max[2] {
            for x in area.min[0]..=area.max[0] {
                bands(&world, x, z, &mut runs);
                for b in &runs {
                    let Some(&state) = self.states.get(b.block) else {
                        return Err(StructureError(format!("{WILD_DECOR}: {} is not in DECOR_BLOCKS", b.block)));
                    };
                    for y in b.from.min(b.to)..=b.from.max(b.to) {
                        cx.set_block([x, y, z], state);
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
