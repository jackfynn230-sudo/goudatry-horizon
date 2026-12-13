# Terrain: Wild Overworld for Horizon

A rewrite of GoudaTry's Wild Overworld terrain. It's a clean slate: no old worlds and no compatibility. Only the creative decisions, textures and models carry over. The full audit and plan are in the Java project at `goudatry-worktrees/standalone/TERRAIN_HORIZON_PORT_AUDIT_20261211.md`.

The Nether belongs to Juiceter, so only the Overworld (and later the End Gate) is ours. Effects must be 3-D meshes, and everything must be server-authoritative.

## Status: far-terrain pass (Dec 12), built into GTmod, awaiting play-test

The first slice (Dec 11) used a chunk generator of its own. That works up close, but Horizon's far terrain (LOD) and structure placement read the world's density functions, not a mod's chunk generator, so distant land and structure heights wouldn't have followed ours.

This pass moves the land shape onto Horizon's density-function system:

- **The Overworld now runs on vanilla's noise generator** with the noise settings `goudatry:wild_overworld`. Its final density is built on our density function `goudatry:wild_floor` (the land's height, rounded to whole blocks). Chunk fill, far terrain, structure heights, aquifers and spawn finding all read the same graph.
- **Portable maths.** The core's `sin`, `cos`, `exp`, `atan2` and `hypot` now use the SDK's StrictMath (`src/terrain/fmath.rs`). A Linux server and a Windows client get identical bits, so chunks and far terrain can't disagree.
- **Vanilla's generation stages now run on our land:** caves and ravines (carvers), aquifers, ore veins, villages and other structures, and every biome feature (trees, grass, flowers, ores, springs). The first slice had none of these.
- **Ground blocks** come from vanilla's own surface rules, driven by our biome choices: grass and dirt, sand on beaches, snow and stone on the peak biomes, stone on steep mountain slopes. Far terrain uses the same rules, so distant ground colours match. Our own `surface.rs` now only lays river and lake beds (see below).
- **Water the noise generator can't place** goes in through a GoudaTry structure, `goudatry:wild_water`, during generation (the `lakes` step, before trees):
  - rivers and lakes, whose surfaces sit above sea level;
  - the deep sea below Y -54, where vanilla's noise generator always puts lava.

  It only starts in GoudaTry's own copies of four vanilla biomes (`goudatry:river`, `frozen_river`, `deep_ocean`, `deep_frozen_ocean`), which only our biome source places, so it can never touch a world of another type. Those biomes are also in the vanilla biome tags their originals are in (`is_river`, `is_deep_ocean` and the rest), so river mobs, monuments and the like still work.
- The sea level the game uses for spawning, rain and maps is now 96, matching our sea; the first slice's generator was given vanilla's 63.
- The dimension type was rebuilt from 26.3's own Overworld file, with only the height and cloud height changed.

Checked with `cargo check` only (no warnings in terrain code) against SDK `11cd443`. Built into GTmod on Dec 12 as `native-11cd443-ce48bf8dd7ec` (from main `f857c3b`, installed with `tools/install_gtmod.py`). Not released to Jace. **Not launched or play-tested yet.**

### Known limits

- **Distant rivers and lakes show as dry channels in far terrain** until those chunks are generated, because the water comes from a structure, and far terrain doesn't run structures. Distant oceans are fine: their water is the noise generator's own.
- **With Generate Structures turned off, rivers and lakes stay dry**, because the water is a structure.
- Water at a chunk edge can be a block or two short where a river only clips the chunk's corner and no 4x4 quart of the chunk is marked as river. Running water fills it in once the chunk ticks.
- Vanilla features keep vanilla's height ranges: ores, geodes and dungeons sit between about Y -64 and 320, so the deep stone down to Y -1024 is plain.

### Play-test

1. In the Horizon launcher, play **GTmod**.
2. Create a new world, and under World Type pick **Wild Overworld**. If the game reports a data pack error, copy its message; that's question 1 below.
3. Fly around in Creative and look for:
   - wide oceans with shelves and deep basins; dive one deep basin and check there's no lava at the bottom;
   - plains rising to foothills, with some huge ranges and snow on the high peaks;
   - rivers that widen downstream, reach the sea with sandy estuary arms, and have lakes, all with water in them;
   - trees, grass, caves, ores and villages, now from vanilla;
   - **far terrain**: from a mountain top, do distant mountains, coasts and oceans show in the LOD with the right shapes?
   - generation speed.

Existing worlds and other world types don't use any of this, so the injury and combat tests are unaffected unless the mod's data fails to load at startup.

| File | What |
|---|---|
| `src/terrain/noise.rs` | Seeded value noise; warped regional fields whose thresholds pick even shares of the map |
| `src/terrain/fmath.rs` | Portable `sin`, `cos`, `exp`, `atan2` and `hypot` from the SDK's StrictMath |
| `src/terrain/geography.rs` | Continents (about 60% ocean), shelves, basins, rare trenches, coasts to foothills, uplift ranges to about 1,400, glacial troughs, snowline, slope |
| `src/terrain/climate.rs` | Temperature, moisture, and the bamboo and pale-garden selectors (irregular zones, no stripes) |
| `src/terrain/drainage.rs` | Rivers and lakes: drainage graph on a 1,024-block grid with exact catchments; spill lakes; meanders; terraces; estuary arms and bars; dry gullies; riparian band |
| `src/terrain/memo.rs` | Thread-safe memo table: eviction costs time but never changes an answer |
| `src/terrain/density.rs` | The density function type `goudatry:wild_floor`: each column's first non-solid height |
| `src/terrain/surface.rs` | River and lake bed materials (sand, gravel, clay); its land rules wait for the full material pass |
| `src/terrain/biomes.rs` | Biomes from climate, height and water: 22 vanilla ones and GoudaTry's 4 water biomes, widened per 4x4 quart so water chunks get a start |
| `src/terrain/water.rs` | The structure type `goudatry:wild_water`: river and lake water and beds, deep-sea water below Y -54 |
| `src/terrain/horizon.rs` | Registers the density function type, the biome source `goudatry:wild` and the structure type; one shared `World` per seed |
| `data/goudatry/worldgen/world_preset/wild_overworld.json` | Overworld: `minecraft:noise` with our noise settings and biome source; Nether and End stay vanilla |
| `data/goudatry/worldgen/noise_settings/wild_overworld.json` | Sea level 96; final density `(floor - y) / 32` plus the beardifier; vanilla's aquifers on our surface; vanilla's surface rules |
| `data/goudatry/dimension_type/wild_overworld.json` | 26.3's Overworld type, made tall: Y -1024 to 1536, clouds at 1024 |
| `data/goudatry/worldgen/biome/*.json` | `river`, `frozen_river`, `deep_ocean`, `deep_frozen_ocean`: copies of vanilla's |
| `data/goudatry/worldgen/structure/wild_water.json`, `structure_set/wild_water.json`, `tags/worldgen/biome/has_structure/wild_water.json` | The water structure, tried in every chunk, allowed only in our 4 water biomes |
| `data/minecraft/tags/worldgen/biome/**` | Adds our 4 biomes to each vanilla biome tag that lists the biome it copies |
| `data/minecraft/tags/worldgen/world_preset/normal.json` | Offers the preset in Create World |

All core code is plain Rust with no SDK types besides StrictMath. It's deterministic, `Send + Sync`, and holds no `Host`, so it runs on Horizon's worldgen worker threads. Shared files touched: `src/lib.rs` gained `mod terrain;` and `terrain::register(r)` in `register`, and `assets/goudatry/lang/en_us.json` the preset and biome names.

## Things the play-test must answer

1. Does everything in `data/` load? The new files whose format couldn't be checked against a vanilla example are the mod structure (`structure/wild_water.json`) and the noise settings' use of a mod density function. A data pack error at world creation names the file.
2. Does far terrain now show our land: the right mountains, coasts and oceans in the distance?
3. Do rivers and lakes have water, and deep basins water rather than lava?
4. Do villages and other structures sit on the ground, not buried or floating?
5. How fast do chunks generate? Every block of the 2,560-tall column runs through the density graph.

## Next passes

- The full material set as surface rules of our own (habitat soils, deep soils on gentle ground, scree, shore and bank materials from `Drainage::bank`), so far terrain shows them too.
- GoudaTry's biome families and custom biome JSON: Redwood, Cloud Canopy and the regional biomes.
- Regional landforms: Grand Canyon, Spires, Thermal Terraces, Storm Coast, Dune Seas, Karst, Starfall and the others.
- Caves: the planned network plus noise caves.
- Decoration from pure seeded plans. With no mod feature types yet, it goes in through structure pieces like `goudatry:wild_water`.
- Mega landmarks and the End Gate.
