//! Water the noise generator can't place, as the structure `goudatry:wild_water`.
//!
//! The Wild Overworld runs on vanilla's noise generator, so Horizon's far terrain,
//! structures and features all follow the land. That generator fills open space
//! with one global fluid: water below sea level, but lava below Y -54. Two kinds
//! of GoudaTry water need more:
//!
//! - rivers and lakes, whose surfaces sit above sea level, including the
//!   regions' contained pools (`landforms::mystical`, the Storm Coast rock
//!   pools), which carry their water on the reshaped `Sample` the same way;
//! - the deep sea below Y -54, which would otherwise be lava. Since the world
//!   was raised (Dec 13, `geography::RAISE`) no sea floor goes below Y -48
//!   (`geography::SEA_FLOOR_MIN`), so this never fills anything now; it stays
//!   as a cheap guard. Horizon's far terrain has no such fix, which is why the
//!   world was raised rather than relying on this.
//!
//! Any land column whose sample has a water surface above its floor
//! (`biomes::land_water`) gets one: a pool at least three blocks across in both
//! directions always covers one of the five columns `quart_biome` reads per
//! quart, so its chunk starts.
//!
//! The structure's set (`data/goudatry/worldgen/structure_set/wild_water.json`)
//! tries every chunk. A chunk gets a start only when one of its quarts has one of
//! our water biomes (`biomes::quart_biome`), which only the `goudatry:wild` biome
//! source places, so a world of another preset never gets any. The one piece covers
//! the chunk and, column by column, fills the water the terrain core asks for into
//! air (or the generator's lava), and lays river and lake beds from the surface
//! rules. It runs in the `lakes` step, before trees and plants.
//!
//! Like everything in worldgen it is deterministic and keeps no state: the piece
//! saves only the seed, the chunk and its box, and recomputes the columns.

use std::sync::Arc;

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StateConstraint, StructureError, StructurePiece, StructureType, Tag,
};

use super::biomes::{is_wild_water, land_water, quart_biome, LAVA_LINE};
use super::density::floor_top;
use super::horizon::world;
use super::surface::{bed, Material};
use super::Sample;

/// Registered id of the structure type.
pub const WILD_WATER: &str = "goudatry:wild_water";

/// The blocks the piece writes, requested at registration.
#[derive(Clone, Copy)]
pub struct Keys {
    water: BlockKey,
    lava: BlockKey,
    dirt: BlockKey,
    grass: BlockKey,
    sand: BlockKey,
    sandstone: BlockKey,
    gravel: BlockKey,
    clay: BlockKey,
    mud: BlockKey,
    snow: BlockKey,
    stone: BlockKey,
}

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut k = |id: &str| r.block_key(id);
        Self {
            water: k("minecraft:water"),
            lava: k("minecraft:lava"),
            dirt: k("minecraft:dirt"),
            grass: k("minecraft:grass_block"),
            sand: k("minecraft:sand"),
            sandstone: k("minecraft:sandstone"),
            gravel: k("minecraft:gravel"),
            clay: k("minecraft:clay"),
            mud: k("minecraft:mud"),
            snow: k("minecraft:snow_block"),
            stone: k("minecraft:stone"),
        }
    }
}

/// [`Keys`] resolved to default states, once per piece.
#[derive(Clone, Copy, Debug)]
struct States {
    water: BlockState,
    /// Falling water (`level=8`), for waterfall curtains.
    falling: BlockState,
    lava: BlockState,
    dirt: BlockState,
    grass: BlockState,
    sand: BlockState,
    sandstone: BlockState,
    gravel: BlockState,
    clay: BlockState,
    mud: BlockState,
    snow: BlockState,
    stone: BlockState,
}

impl States {
    fn resolve(k: &Keys, m: &dyn BlockMetadata) -> Result<Self, StructureError> {
        let of = |key: BlockKey| {
            BlockState::of(m, key, &[]).map_err(|e| StructureError(format!("{WILD_WATER}: block state: {e:?}")))
        };
        Ok(Self {
            water: of(k.water)?,
            falling: BlockState::of(m, k.water, &[StateConstraint::new("level", "8")])
                .map_err(|e| StructureError(format!("{WILD_WATER}: falling water state: {e:?}")))?,
            lava: of(k.lava)?,
            dirt: of(k.dirt)?,
            grass: of(k.grass)?,
            sand: of(k.sand)?,
            sandstone: of(k.sandstone)?,
            gravel: of(k.gravel)?,
            clay: of(k.clay)?,
            mud: of(k.mud)?,
            snow: of(k.snow)?,
            stone: of(k.stone)?,
        })
    }

    fn of(&self, m: Material) -> BlockState {
        match m {
            Material::Grass => self.grass,
            Material::Dirt => self.dirt,
            Material::Sand => self.sand,
            Material::Sandstone => self.sandstone,
            Material::Gravel => self.gravel,
            Material::Clay => self.clay,
            Material::Mud => self.mud,
            Material::Snow => self.snow,
            Material::Stone => self.stone,
        }
    }
}

/// The water one column needs: blocks `bottom..=top`, and whether it is a river
/// or lake (which also gets its bed) rather than deep sea.
#[derive(Clone, Copy)]
struct Fill {
    bottom: i32,
    top: i32,
    bed: bool,
}

fn fill(s: &Sample) -> Option<Fill> {
    let bottom = floor_top(s);
    let fill = if land_water(s) {
        // Water fills y < water level, as the sea fills y < sea level.
        let top = s.water_y?.ceil() as i32 - 1;
        Fill { bottom, top, bed: true }
    } else if s.ocean() && bottom < LAVA_LINE {
        Fill { bottom, top: LAVA_LINE - 1, bed: false }
    } else {
        return None;
    };
    (fill.top >= fill.bottom).then_some(fill)
}

/// Deepest bed layers a column can get (the surface rules' top plus subsoil).
const BED_DEPTH: i32 = 8;

pub struct WildWater {
    pub keys: Keys,
}

impl StructureType for WildWater {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let world = world(seed);

        // Start in the first quart with one of our water biomes: the game checks
        // the structure's biomes there, which keeps it out of other presets.
        let start = (0..16).find_map(|i| {
            let (qx, qz) = (chunk.x * 4 + i % 4, chunk.z * 4 + i / 4);
            is_wild_water(quart_biome(&world, qx, qz)).then_some((qx * 4 + 2, qz * 4 + 2))
        })?;

        let (x0, z0) = (chunk.x * 16, chunk.z * 16);
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        for z in z0..z0 + 16 {
            for x in x0..x0 + 16 {
                if let Some(f) = fill(&world.sample(x as f64, z as f64)) {
                    low = low.min(f.bottom - if f.bed { BED_DEPTH } else { 0 });
                    high = high.max(f.top);
                }
            }
        }
        if low > high {
            return None;
        }

        let states = States::resolve(&self.keys, cx.metadata()).ok()?;
        let bounds = BoundingBox::new([x0, low, z0], [x0 + 15, high, z0 + 15]);
        let piece = WaterPiece { seed, bounds, states };
        Some(FoundStructure { position: [start.0, high, start.1], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{WILD_WATER}: saved piece has no {what}"));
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
        Ok(Arc::new(WaterPiece { seed, bounds, states }))
    }
}

#[derive(Debug)]
struct WaterPiece {
    seed: i64,
    bounds: BoundingBox,
    states: States,
}

impl StructurePiece for WaterPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.bounds
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let world = world(self.seed);
        let clip = cx.chunk_box();
        let st = &self.states;
        let (lo, hi) = (self.bounds.min, self.bounds.max);
        for z in lo[2].max(clip.min[2])..=hi[2].min(clip.max[2]) {
            for x in lo[0].max(clip.min[0])..=hi[0].min(clip.max[0]) {
                let (fx, fz) = (x as f64, z as f64);
                let s = world.sample(fx, fz);
                let Some(f) = fill(&s) else { continue };

                for y in f.bottom..=f.top {
                    match cx.block([x, y, z]) {
                        Some(b) if cx.is_air(b) || b == st.lava => {
                            let falls = s.falling_from.is_some_and(|from| y >= from);
                            cx.set_block([x, y, z], if falls { st.falling } else { st.water });
                        }
                        _ => {}
                    }
                }

                if f.bed {
                    let skin = bed(&world, &s, fx, fz);
                    let layers = (skin.top_depth + skin.under_depth).min(BED_DEPTH);
                    for d in 0..layers {
                        let pos = [x, f.bottom - 1 - d, z];
                        match cx.block(pos) {
                            Some(b) if !cx.is_air(b) && b != st.water && b != st.lava => {
                                let m = if d < skin.top_depth { skin.top } else { skin.under };
                                cx.set_block(pos, st.of(m));
                            }
                            _ => {}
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
