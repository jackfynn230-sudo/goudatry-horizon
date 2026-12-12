//! Horizon side of the terrain: the `goudatry:wild` chunk generator and biome
//! source, registered once at startup. The world preset
//! `data/goudatry/worldgen/world_preset/wild_overworld.json` names both for the
//! Overworld; the Nether and End stems stay vanilla (the Nether is Juiceter's).
//!
//! Both run on worldgen worker threads with no `Host`: they read only the seed
//! and position, and share one [`World`] per seed.

use std::sync::{Arc, Mutex, OnceLock};

use mod_api::{BiomeSource, BlockKey, BlockState, ChunkAccess, ChunkGenerator, Registrar};

use super::biomes::{biome_at, BIOMES};
use super::memo::Memo;
use super::surface::{surface, Material};
use super::World;

/// Registered id of the generator and the biome source.
pub const WILD: &str = "goudatry:wild";

pub fn register(r: &mut dyn Registrar) {
    let blocks = Blocks::request(r);
    r.register_chunk_generator(WILD, WildGenerator { blocks });
    r.register_biome_source(WILD, WildBiomes { columns: Memo::new(1 << 16) });
}

/// The terrain of one world seed, shared by every worker. A few seeds at most
/// are live at once (single player plus a server, say).
fn world(seed: i64) -> World {
    static WORLDS: OnceLock<Mutex<Vec<(i64, World)>>> = OnceLock::new();
    let worlds = WORLDS.get_or_init(|| Mutex::new(Vec::new()));
    let mut list = worlds.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, w)) = list.iter().find(|(s, _)| *s == seed) {
        return w.clone();
    }
    let w = World::new(seed);
    if list.len() >= 4 {
        list.remove(0);
    }
    list.push((seed, w.clone()));
    w
}

/// Block ids the generator writes, requested at registration.
#[derive(Clone, Copy)]
struct Blocks {
    bedrock: BlockKey,
    stone: BlockKey,
    deepslate: BlockKey,
    dirt: BlockKey,
    grass: BlockKey,
    sand: BlockKey,
    sandstone: BlockKey,
    gravel: BlockKey,
    clay: BlockKey,
    mud: BlockKey,
    snow: BlockKey,
    water: BlockKey,
    ice: BlockKey,
}

impl Blocks {
    fn request(r: &mut dyn Registrar) -> Self {
        let mut k = |id: &str| r.block_key(id);
        Self {
            bedrock: k("minecraft:bedrock"),
            stone: k("minecraft:stone"),
            deepslate: k("minecraft:deepslate"),
            dirt: k("minecraft:dirt"),
            grass: k("minecraft:grass_block"),
            sand: k("minecraft:sand"),
            sandstone: k("minecraft:sandstone"),
            gravel: k("minecraft:gravel"),
            clay: k("minecraft:clay"),
            mud: k("minecraft:mud"),
            snow: k("minecraft:snow_block"),
            water: k("minecraft:water"),
            ice: k("minecraft:ice"),
        }
    }
}

/// Block states resolved once per chunk, before the writing loop.
struct States {
    bedrock: BlockState,
    stone: BlockState,
    deepslate: BlockState,
    dirt: BlockState,
    grass: BlockState,
    sand: BlockState,
    sandstone: BlockState,
    gravel: BlockState,
    clay: BlockState,
    mud: BlockState,
    snow: BlockState,
    water: BlockState,
    ice: BlockState,
}

impl States {
    fn resolve(b: &Blocks, chunk: &dyn ChunkAccess) -> Self {
        Self {
            bedrock: chunk.state(b.bedrock),
            stone: chunk.state(b.stone),
            deepslate: chunk.state(b.deepslate),
            dirt: chunk.state(b.dirt),
            grass: chunk.state(b.grass),
            sand: chunk.state(b.sand),
            sandstone: chunk.state(b.sandstone),
            gravel: chunk.state(b.gravel),
            clay: chunk.state(b.clay),
            mud: chunk.state(b.mud),
            snow: chunk.state(b.snow),
            water: chunk.state(b.water),
            ice: chunk.state(b.ice),
        }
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

struct WildGenerator {
    blocks: Blocks,
}

impl ChunkGenerator for WildGenerator {
    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        let world = world(chunk.seed());
        let st = States::resolve(&self.blocks, chunk);
        let pos = chunk.pos();
        let (bx, bz) = (pos.x * 16, pos.z * 16);
        let min_y = chunk.min_y();
        let top_y = min_y + chunk.height() - 1;

        // Slope and snowline vary slowly: one sample per 4x4 quarter.
        let mut slope = [[0.0; 4]; 4];
        let mut snowline = [[0.0; 4]; 4];
        for qz in 0..4 {
            for qx in 0..4 {
                let (x, z) = ((bx + qx * 4 + 2) as f64, (bz + qz * 4 + 2) as f64);
                slope[qz as usize][qx as usize] = world.geography.slope(x, z);
                snowline[qz as usize][qx as usize] = world.geography.snowline_y(x, z);
            }
        }

        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (bx + lx, bz + lz);
                let s = world.sample(x as f64, z as f64);
                let t = world.climate.temperature(x as f64, z as f64);
                let q = ((lz / 4) as usize, (lx / 4) as usize);
                let skin = surface(&s, slope[q.0][q.1], snowline[q.0][q.1], t);
                let floor = (s.floor_y.floor() as i32).clamp(min_y + 1, top_y);

                chunk.set_block([x, min_y, z], st.bedrock);
                let soil_bottom = floor - skin.top_depth - skin.under_depth;
                for y in (min_y + 1)..=floor {
                    let state = if y > floor - skin.top_depth {
                        st.of(skin.top)
                    } else if y > soil_bottom {
                        st.of(skin.under)
                    } else if y < 0 {
                        st.deepslate
                    } else {
                        st.stone
                    };
                    chunk.set_block([x, y, z], state);
                }

                if let Some(w) = s.water_y {
                    let surface_y = (w.floor() as i32).min(top_y);
                    let frozen = t < 0.18 && (s.ocean() || s.lake);
                    for y in (floor + 1)..=surface_y {
                        let state = if frozen && y == surface_y { st.ice } else { st.water };
                        chunk.set_block([x, y, z], state);
                    }
                }
            }
        }
    }
}

struct WildBiomes {
    /// Biome per quart column; the slice's biomes do not vary with height.
    columns: Memo<(i64, i32, i32), u16>,
}

impl BiomeSource for WildBiomes {
    fn possible_biomes(&self) -> Vec<String> {
        BIOMES.iter().map(|b| b.to_string()).collect()
    }

    fn noise_biome(&self, quart: [i32; 3], seed: i64) -> u16 {
        let (qx, qz) = (quart[0], quart[2]);
        self.columns.get_or_compute((seed, qx, qz), || {
            let world = world(seed);
            biome_at(&world, (qx * 4 + 2) as f64, (qz * 4 + 2) as f64)
        })
    }
}

#[allow(dead_code)]
fn _assert_shareable() {
    fn shareable<T: Send + Sync + 'static>() {}
    shareable::<WildGenerator>();
    shareable::<WildBiomes>();
    shareable::<Arc<super::drainage::Drainage>>();
}
