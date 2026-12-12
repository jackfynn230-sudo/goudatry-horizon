# Terrain: Wild Overworld for Horizon

A rewrite of GoudaTry's Wild Overworld terrain. It's a clean slate: no old worlds and no compatibility. Only the creative decisions, textures and models carry over. The full audit and plan are in the Java project at `goudatry-worktrees/standalone/TERRAIN_HORIZON_PORT_AUDIT_20261211.md`.

The Nether belongs to Juiceter, so only the Overworld (and later the End Gate) is ours. Effects must be 3-D meshes, and everything must be server-authoritative.

## Status: first slice, compiled only

Branch `terrain`. It passes `cargo check` with no warnings against SDK `11cd443`. **Nothing has been built into GTmod, launched or play-tested.**

| File | What |
|---|---|
| `src/terrain/noise.rs` | Seeded value noise; warped regional fields whose thresholds pick even shares of the map |
| `src/terrain/geography.rs` | Continents (about 60% ocean), shelves, basins, rare trenches, coasts to foothills, uplift ranges to about 1,400, glacial troughs, snowline, slope |
| `src/terrain/climate.rs` | Temperature, moisture, and the bamboo and pale-garden selectors (irregular zones, no stripes) |
| `src/terrain/drainage.rs` | Rivers and lakes: drainage graph on a 1,024-block grid with exact catchments; spill lakes; meanders; terraces; estuary arms and bars; dry gullies; riparian band |
| `src/terrain/memo.rs` | Thread-safe memo table: eviction costs time but never changes an answer |
| `src/terrain/surface.rs` | First simple material pass: sand, gravel, clay, mud, grass, snow, stone |
| `src/terrain/biomes.rs` | First biome pass: 24 vanilla biomes from climate, height and water |
| `src/terrain/horizon.rs` | `goudatry:wild` chunk generator and biome source, one shared `World` per seed |
| `data/goudatry/worldgen/world_preset/wild_overworld.json` | Overworld uses `goudatry:wild`; Nether and End stay vanilla |
| `data/goudatry/dimension_type/wild_overworld.json` | Tall world: Y -1024 to 1536, clouds at 1024 |
| `data/minecraft/tags/worldgen/world_preset/normal.json` | Offers the preset in Create World |

All core code is plain Rust with no SDK types. It's deterministic, `Send + Sync`, and holds no `Host`, so it runs on Horizon's worldgen worker threads. Shared files touched: `src/lib.rs` gained `mod terrain;` and `terrain::register(r)` in `register`.

## Things the first play-test must answer

1. Does a native mod's `data/` load the world preset and dimension type, and does Create World offer "wild_overworld"?
2. Is the level stem's `"generator": {"type": "goudatry:wild", "biome_source": {"type": "goudatry:wild"}}` the right shape?
3. Is the 26.1-format dimension type (with `attributes` and `timelines`) accepted by 26.3?
4. Does `registries` cover chunk generators and biome sources in `horizon-mod.toml`, or is another capability needed?
5. How long does a chunk take? The generator writes every block of a 2,560-tall column one by one.
6. Far terrain: a raw `build_terrain` generator probably gets none beyond the refinement ring. If so, the next step is a density function plus `noise_settings` that mirror the core.

## Next passes

- The full material set: habitat soils, deep soils on gentle ground, scree, shore and bank materials (`Drainage::bank`).
- GoudaTry's biome families and custom biome JSON: Redwood, Cloud Canopy and the regional biomes.
- Regional landforms: Grand Canyon, Spires, Thermal Terraces, Storm Coast, Dune Seas, Karst, Starfall and the others.
- Caves: the planned network plus noise caves.
- Decoration, written inside `build_terrain` from pure seeded plans until the SDK has feature types.
- Mega landmarks and the End Gate.
