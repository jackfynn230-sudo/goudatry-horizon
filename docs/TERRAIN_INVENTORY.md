# GoudaTry terrain: what the Horizon (Rust) port still lacks

December 12, 2026. This was read-only research. Nothing was built or run.

**Sources**
- Java spec: `goudatry-worktrees/standalone/src/main/java/com/gouda/goudatry/terrain/` (the main package, plus `client/`), and the packages it calls during decoration (`block/`, `cosmicbiomes/`, `cosmicfrontiers/`, `cosmiclife/`, `oceanresources/`, `endgate/`).
- Rust: `goudatry-horizon-terrain/src/terrain/` at `9547d7e`, `docs/TERRAIN.md`, `tools/gen_terrain_data.py` and `data/`.
- SDK: `.horizon/sdk/api/crates/horizon-mod-vocab/src` (build `11cd443`).

**Line counts** are Java lines of the logic that matters: the Field and Native files together, without `*Sources`, LOD or preview code.

**Status**
- **ported**: Rust does what the Java does.
- **partly**: some of it is ported; the row says which part is missing.
- **not ported**: nothing on the Rust side yet. I grepped the Rust tree and the generated data before calling anything ported.

**Rust hooks** (the shorthand used in the tables)
- **geo**: `geography.rs`, before drainage.
- **chain**: the `Landforms` column reshape, after drainage.
- **solid/void**: the per-column runs `wild_solid` / `wild_air`. They are density functions, so far terrain shows them.
- **decor**: per-column detail runs, placed by `goudatry:wild_decor`.
- **struct**: a structure type of its own.
- **pack**: biome JSONs, surface rules and tags, written by `gen_terrain_data.py`.
- **biome-src**: `biomes.rs`.
- **runtime**: server tick, payloads, `submit_custom_geometry` and other hooks.

---

## 1. Column shape and ocean geology

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `GeographicModel`, `EpicClimate`, `DrainageModel` | Continents (about 60% ocean), uplift ranges to about 1,400, glacial troughs, snowline, climate; drainage graph with lakes, meanders, deltas and estuaries | **ported** (`geography.rs`, `climate.rs`, `drainage.rs`) | geo | 1,160 | - |
| `EpicCloudHighlands` + `EpicWaterFeatures` | Cloud-highland provinces: wet temperate uplands lifted 340 to 1,210 above the sea, with broad transitions over several kilometres. Stepped cascades and waterfalls on cloud-upland streams (the `fallingFromY` waterfall stage) | **not ported**. Rust drainage has no waterfall stages | **geo**. Java lifts the land before drainage sees it, so this changes rivers everywhere it applies | 140 + drainage glue | Must land before more work is laid on the land. Cloud Canopy biome and trees (section 3) need it |
| `EpicVolcanicRegions` | Dormant volcano cones on an 8,192-block grid with warped radius, calderas, lava lakes (`lavaY`) and basalt, blackstone and magma surfaces. Biome `volcanic_caldera` | **not ported**. Rust landforms note that the volcanic reservations were dropped | **geo** for the cone (Java has it in `GeographicModel`), then chain or material, then pack (a volcanic biome per material). Lava from `wild_water` or a decor lava run | 85 + about 40 of fill glue | Hot springs, geysers and thermals (sections 7 and 10) prefer volcanic regions |
| `EpicArcticRegions`, `EpicArcticContinents` | Arctic sea provinces (`colossal_arctic`): open polar ocean with iceberg archipelagos. The continent outline feeds only the iceberg candidates | **not ported** | biome-src + pack | 65 | Icebergs (section 5) |
| `EpicOceanGeology` | Below 30 blocks of water: connected submarine trunk canyons with tributaries, rises and plateaus, by temperature band. Bed materials (rock, sediment, clay, dark tuff) | **not ported**. Rust has shelves, basins and trenches only | **geo** (Java runs it inside `GeographicModel`). Beds via pack: sea-floor rules with noise, or biome variants | 69 | - |
| `EpicPolarOceanTerrain` | Cold sea: submerged rock ridgelines and glacial scours. Beds: rock, drift | **not ported** | geo + pack | 31 | Ocean geology |
| `EpicDeepOceanTerrain` | Quiet sediment basins, continuous hadal rifts and brine depressions (silt and brine beds) | **not ported** (Rust trenches are a simpler cousin) | geo + pack | 52 | Ocean geology |
| `EpicSubmarineTerrain` | Connected submarine drainage and stepped canyon shoulders on a 6,144-block grid | **not ported** | geo | 143 | Ocean geology. Canyon bridges (section 5) |
| `EpicTropicalOcean` + `EpicBlueHoleGrottos` | Carbonate atolls (radius 660 to 1,100 on a 4,096-block grid), lagoons, blue holes with a sea tunnel, flooded limestone side grottos with luminous minerals | **not ported** | geo for the atoll floor, void for the hole, grottos and tunnel, solid for the grotto formations, pack for tropical sand and limestone | 233 | Warm ocean biome variants |
| `EpicOceanCaverns` | Broad flooded terrace undercuts and crystal fractures off canyon water | **not ported** | geo (floor) + void | 71 | Submarine canyons |
| `EpicOceanPassages`, `EpicDrownedCathedrals`, `EpicCathedralDetails`, `EpicOceanRockField` (reefs) | Reef swim tunnels and drowned cathedral vault shells, chambers, ribs and buttresses | **ported** (`ocean_passages.rs`). Rust's own doc lists the rock-field canyon bridges as missing | chain, solid, void, decor | about 450 | - |
| `EpicSurfaceVariety` | Steeper inner shelf; stone faces and scree on lowland slopes; lake and river banks | **partly**. Banks, scree, cliffs and riverside are ported as ground-class biome variants. The inner-shelf steepening isn't explicit (Rust's shelf curve differs) | biome-src + pack | 115 | - |
| `EpicNaturalLayout` | Irregular warped cells for sub-biomes and patches; shore smoothing | **partly**. Climate zones are irregular, and the Rust coast is continuous by construction. The patchy sub-biome cells go with section 3 | biome-src | 121 | - |
| `EpicMysticalLandforms` | Province-specific relief and contained freshwater pools in the seven cosmic and frontier themes (Starfall, Tempest, Drift, Eclipse, Aurora, Cometveil, Resonant) | **not ported**. TERRAIN.md lists it as left out | chain (column) + `wild_water` (pool water above sea level) | 166 | Cosmic and frontier (ported) |
| `EpicGrandCanyon` … `EpicMirrorglass` (18 regions) + `EpicNewRegionLayout` | The regional landforms | **ported** (`landforms/`) | chain | about 3,700 | - |

## 2. Band overlays and 3-D shapes (the Java `fillFromNoise` merge)

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| Region `details()` bands: canyon, Primeval tree ferns, spires, storm coast, fungal, dunes, shattered, karst, Starfall, cosmic, frontier, Thunderroot, Hollowmoon, Ember, Mirrorglass | Per-region overlays (arches, halos, fins, groves, rings) | **ported** (shapes and decor pass, Dec 12) | solid, void, decor | in the region lines | - |
| `EpicShatteredHighlands` cavern shells | Banded-rock shells around the highland caverns | **partly** (Rust doc: shells left out) | solid | about 40 | - |
| `EpicWetMarginScenes` (canyon gravel bars, storm-coast driftwood) | Region wet-margin scenes | **not ported** (Rust doc: left out) | decor | see section 4 | - |
| `EpicSkyIslands` + `EpicSkyIslandLocate` | Floating islands on a 3,072-block grid, several kinds, with radius, depth and angle. Biome `sky_island_groves` by altitude, with grass, trees and giant fungi on top | **not ported** | solid (far terrain shows them) + a 3-D biome by altitude in biome-src (the same way the cave biomes work) + decor for the vegetation | 386 | The 3-D sky biome, so surface rules dress the top. Island fungus (section 4) |
| `EpicOceanSolids` (union) | Merges cathedrals, reefs, sponges, deep-ocean pieces, polar rocks, lanterns, grottos and starfield into one solid list | **partly**: only cathedrals and reefs | solid | 55 | The pieces in section 5 |
| `EpicArcticFloatingField` | Kilometre-scale floating ice mass | **drop**: off in Java (`floating=null`) | - | 90 | - |
| `EpicColumnOverlay`, `EpicOceanColumnBands` | Merge helpers | **covered** by Rust's `Band` and Features | - | 44 | - |
| Region `*Native.finish` after carvers (`EpicFungalNative`, `EpicKarstNative`, `EpicShatteredNative`, `EpicStarfallNative`, `EpicCosmicNative`, `EpicFrontierNative`, `EpicMoonwakeNative`) | Re-applied region bands after vanilla carvers | **covered**. Rust shapes are density terms and decor is placed after carving. Vanilla carvers can still notch solids, which is minor | - | about 200 | - |

## 3. Biome families and custom biomes

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicTerrainRules.biome`, `EpicResourceBiomes` (v2-v3 rules) | Base biome choice, plus wet-tropics mangrove swamp, cherry grove inside temperate meadows, old-growth pine taiga, savanna, swamp and desert rules | **partly**. Rust has the 22 base surface biomes and no mangrove, cherry or old-growth | biome-src + pack (more vanilla copies) | 227 | - |
| `EpicHabitatBiomes` | About 23 sub-biome variants in irregular 2,048 cells: mushroom fields; flower, old-growth birch and windswept forest; sunflower plains; ice spikes; snowy taiga; old-growth spruce taiga; sparse jungle; savanna plateau and windswept savanna; badlands, eroded and wooded badlands; windswept and gravelly hills; frozen and stony peaks; cold, lukewarm and deep oceans; snowy beach. Plus their materials (mycelium, badlands terracotta bands, calcite, powder snow, river clay) | **not ported** | biome-src + pack (vanilla copies plus ground variants; vanilla surface rules have badlands bands) | 89 | The vegetation families in section 4 that use them |
| `EpicMegaBiomeRegions.redwood` | Titan Redwood Valley: humid temperate forest provinces 24 to 290 above the sea | **not ported** (`redwood` appears only in a comment) | biome-src + pack | about 25 | Redwood blocks (section 9) |
| `EpicMegaBiomeRegions.cloud`, `EpicCloudCanopyEcology` | Cloud Canopy Highlands: wet uplands 340 to 1,210 above the sea; snowline raised to 1,210 | **not ported** | biome-src + pack | about 150 | Cloud Highlands geo (section 1); Cloud Canopy blocks |
| Region biome visuals (Java's 30 biome JSONs: fog, sky, water and foliage colours, spawns) | Each region's own atmosphere | **partly**. The Rust region biomes copy a vanilla base's colours and spawns | pack | data | - |
| Sub-biomes: `cenote_gardens`, `highland_stone_bridge`, `highland_caverns`, `salt_basins`, `desert_oasis`, `crystal_hollows` | Region sub-biomes | **partly**. Salt and oasis exist as dune materials. Cenote gardens, highland bridge and cavern biomes (3-D) and crystal hollows don't | biome-src (3-D for caverns and hollows) + pack | small | Crystal Hollows (section 6) |
| `EpicBiomeSource` extras | Sky biome by altitude; cave-plan biomes per chamber; noise-cave zones | **partly**. Rust has 3-D noise-cave zones only | biome-src | 402 | Sky islands, cave plan |
| `EnvironmentRegistry`, `EnvironmentDefinition` | Environment metadata catalog (climate lookup, region descriptors) | **covered/fold**. `Climate` does the lookup; the descriptors aren't needed | - | 341 | - |

## 4. Vegetation, trees and ground cover

Java: all of these run in `applyBiomeDecoration` after vanilla features, with the vanilla roots they replace suppressed. Rust: the 28 biome copies still carry vanilla's trees, grass and flowers. Porting a family means removing its vanilla features in `gen_terrain_data.py`. **Rust hook for every row: decor, after `wild_decor` is widened beyond region biomes.**

| Java class(es) | What it is | Status | Size | Depends on (vanilla features to strip) |
|---|---|---|---|---|
| `EpicTreeSites`, `EpicTreeAdmission`, `EpicDecorationModels`, `EpicDecorationSampling`, `EpicPlanningCache` | Shared tree infrastructure: priority inhibition between tree sizes; cross-chunk whole-or-absent tree verdict (reads neighbour chunks) | **ported (pass 3)** | 371 | Must come first. In Rust, the verdict should be pure: plan-versus-plan, plus the core column. `PieceContext` can read blocks only inside its region |
| `EpicConiferField/Native` | Taiga spruces and pines | **ported (pass 3)** | 184 | `trees_taiga` |
| `EpicOldGrowthField/Native` + `EpicOldGrowthMushroom*` | Giant and small old-growth conifers, fallen spruce, podzol caps, under-canopy fungi | **ported (pass 3)** | 282 | Old-growth biomes; `trees_old_growth_*` |
| `EpicColdTreeField/Native` | Snowy, grove and windswept trees, with snow-root dirt | **ported (pass 3)** | 192 | `trees_snowy`, `trees_grove`, `trees_windswept_*` |
| `EpicWoodlandField/Native` | Oak and birch broadleaf trees, with nests and litter | **ported (pass 3)** | 166 | `trees_birch_and_oak_leaf_litter`, `trees_birch` |
| `EpicTallBirchField/Native` | Normal and tall birches, fallen logs, nests | **ported (pass 3)** | 144 | `birch_tall` |
| `EpicDarkForestField/Native` | Mixed dark forest, fungi, fallen wood, litter | **ported (pass 3)** | 197 | `dark_forest_vegetation` |
| `EpicOpenLandField/Native` | Sparse meadow and plains trees, flower-forest mix, wooded-badlands litter | **ported (pass 3)** | 172 | `trees_plains`, `trees_meadow`, `trees_flower_forest`, `trees_badlands` |
| `EpicCherryField/Native` | Spreading cherry branches, hanging foliage, nests | **ported (pass 3)** | 181 | Cherry grove biome; `trees_cherry` |
| `EpicPaleGardenField/Native` + `EpicPaleMossPatch*` | Pale oaks, natural creaking hearts, hanging moss, moss ground and carpets | **ported (pass 3)** | 395 | `pale_garden_vegetation`, `pale_moss_patch` |
| `EpicJungleField/Native` + `EpicDenseJungleField` | Jungle cohorts, bushes, fallen logs, understory | **ported (pass 3)** | 404 | `trees_jungle`, `trees_sparse_jungle`, `bamboo_vegetation` |
| `EpicBambooField/Native` | Bamboo stands with podzol | **ported (pass 3)** | 102 | `bamboo`, `bamboo_light` |
| `EpicSavannaField/Native` | Forked acacias, oaks, fallen oak | **ported (pass 3)** | 176 | `trees_savanna`, `trees_windswept_savanna` |
| `EpicMangroveField/Native` | Mangroves with roots in the soil and water column | **ported (pass 3)** | 307 | Mangrove biome; `trees_mangrove` |
| `EpicShoreTreeField/Native` | Swamp and bank oaks with vines overhanging water | **ported (pass 3)** | 225 | `trees_swamp`, `trees_water` |
| `EpicIslandFungusField/Native` + `EpicSmallMushroomField/Native` | Giant mushrooms and mushrooms in mushroom fields | **ported (pass 3)** | 232 | Mushroom fields biome; `mushroom_island_vegetation` |
| `EpicCanopyMushroomField/Native`, `EpicTaigaFungalPatchField/Native` | Mushrooms and podzol microhabitats under owned conifer crowns | **ported (pass 3)** | 257 | Conifers |
| `EpicRedwoodField/Native` | Giant redwoods: 3x3, 6x6 and 8x8 trunks, crowns 85 to 190+ tall, on a 32-block grid | **ported (pass 3)** | 315 | Redwood biome and blocks |
| `EpicRedwoodGroundField/Native` | Redwood boulders, nurse logs, tree ferns, soil | **ported (pass 3)** | 366 | Redwood biome |
| `EpicCloudCanopyField/Native` | Cloud Canopy broadleaf giants (limbs, epiphytes, hanging moss, vines) | **ported (pass 3)** | 363 | Cloud biome and blocks |
| `EpicForestRockField/Native` | Three-lobe forest boulders | **ported (pass 3)** | 119 | `forest_rock` |
| `EpicGrassField/Native` + `EpicGroundcoverPatches` | Short grass, fern and tall-plant pairs in seeded patches | **ported (pass 3)** | 595 | `patch_grass_*`, `patch_tall_grass*`, `patch_large_fern` |
| `EpicFlowerField/Native` + `EpicSpecialField/Native` | Flowers, petals, wildflowers, sunflowers, leaf litter, firefly bushes | **ported (pass 3)** | 515 | `flower_*`, `wildflowers_*`, `patch_sunflower`, `patch_leaf_litter`, `patch_firefly_bush_*` |
| `EpicShrubField/Native` | Berry bushes, dead bushes, dry grass, bushes | **ported (pass 3)** | 79 | `patch_berry_*`, `patch_dead_bush*`, `patch_dry_grass_*`, `patch_bush` |
| `EpicGroundCropField/Native` | Pumpkins and melons | **ported (pass 3)** | 85 | `patch_pumpkin`, `patch_melon*` |
| `EpicColumnPlantField/Native` | Cactus and sugar cane with real shoreline support | **ported (pass 3)** | 79 | `patch_cactus_*`, `patch_sugar_cane*` |
| `EpicWaterlilyField/Native` | Lily pads on real water | **ported (pass 3)** | 131 | `patch_waterlily` |
| `EpicHabitatScenes/Native` | Small scenes in the Shattered, Karst, Cenote and Fungal regions: young pines and broadleaves, boulders, fallen logs, rooted stumps | **ported (pass 3)** | 461 | Regions (ported) |
| `EpicWetMargins`, `EpicWetMarginScenes`, `EpicTerrainEcology(Native)` | Connected habitat patches and complete natural scenes at water edges (gravel bars, driftwood), with protected landmark approaches; a completion pass that also runs ocean-floor and arctic accents | **not ported** | 492 | Drainage banks (ported) |
| `EpicNativeSceneryDecorator` + `EpicFeaturePlacement` + `EpicSharedLavaPool` | Aggregate trees and sparse ruined towers (made for the LOD, but written as real blocks); seeded surface lava pools (radius 3 to 7, on a 256-block grid) | **not ported**. The ruins and lava pools are worth keeping; the rest is LOD baggage | 402 | Vanilla `lake_lava_surface` is still in every Rust biome |
| `EpicStoneBlobsNative` | Granite, diorite, andesite, dirt and gravel blobs through the whole stone column; tuff and calcite in deepslate | **not ported**. Vanilla blobs remain at -64..320 | 95 | Extend `ores.rs`. Strip `ore_dirt`, `ore_granite_*` and the rest |
| `EpicSnowFinish`, `EpicSurfaceIceField`, `EpicSnowTreeRootRepair` | Snow on owned canopies, ice on water, root-gap repair | **covered**. Vanilla `freeze_top_layer` (top-layer step) runs after `wild_decor` (surface-structures step) | 315 | Keep `freeze_top_layer` |
| `EpicSedimentDiskField`, `EpicPodzolCoverageField`, `EpicForestryScenery`, `EpicOwnedFeatureFootprint` | Predictions of vanilla features for the LOD | **drop** | - | - |
| `EpicCherryPetalReservations`, `EpicOpenLandFlowerReservations`, `EpicPaleGroundReservations`, `EpicShoreWetlandReservations` | Guards on vanilla features | **drop**. The pure plan owns its own placement | - | - |

## 5. Aquatic and cold

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicKelpField/Native` | Kelp columns with real age states | **not ported** | decor (waterlogged runs) | 109 | Strip `kelp_*` |
| `EpicSeagrassField/Native` | Seagrass in oceans and rivers | **not ported** (only Moonwake and Mirrorglass decor) | decor | 139 | Strip `seagrass_*` |
| `EpicSeaPickleField/Native` | Warm-ocean pickle colonies | **not ported** | decor | 90 | Strip `sea_pickle` |
| `EpicCoralField` + `EpicTropicalCoralNative` | Coral mounds, tables, branches and towers | **not ported**. Vanilla `warm_ocean_vegetation` is still in place | decor | 98 | Tropical ocean (section 1) |
| `EpicOceanFloorAccents` | Habitat mosaics by depth and temperature: kelp columns, reef knolls, open seabed | **not ported** | decor | 86 | Kelp |
| `EpicOceanCrystalField/Native` | Amethyst clusters and seams in flooded fractures | **not ported** | decor | 104 | Ocean caverns |
| `EpicDeepOceanField` | Rare black-smoker chimney forests, monolith groups, abyssal nodules | **not ported** | solid + decor | 154 | Deep ocean terrain |
| `EpicAbyssalStarfield` | Luminous mineral rosettes in quiet deep basins | **not ported** | decor | 98 | Deep ocean |
| `EpicOceanLanternField` | Mineral stalks with branching luminous pods | **not ported** | solid + decor | 84 | - |
| `EpicTwilightSpongeField` | Hollow wet-sponge tubes and fans | **not ported** | solid + decor | 92 | - |
| `EpicPolarRockField` | Cold rock gardens under iceberg families | **not ported** | solid | 38 | Arctic |
| `EpicOceanRockField` canyon bridges | Multilevel bridges over submarine canyons | **not ported** (the reef arches are ported) | solid | about 40 | Submarine canyons |
| `oceanresources/OceanResource*` (outside `terrain/`) | Ocean resource deposits, abyssal nodule block; their native runs in the decoration chain | **not ported** | decor + a custom block | about 400 | Deep ocean |
| `EpicIcebergField/Native` + `EpicIcebergShape` | Complete vanilla-shaped icebergs on 48-block cells | **not ported**. Vanilla `iceberg_*` features are still in the frozen-ocean copies | struct, or solid+decor | 430 | Strip `iceberg_packed` and `iceberg_blue` |
| `EpicArcticGiantField/Native` + `EpicArcticShelfField` | Giant iceberg columns (radius up to 125, on a 264-block grid); fractured shelf, coast pack and floes | **not ported** | solid. A 3-D ice biome dresses the ice, or decor lays the ice blocks | 385 | Arctic regions |
| `EpicArcticGlacialField/Native`, `EpicArcticIceCaves`, `EpicPolarIceVaults`, `EpicArcticAccents` | Crevasses, seracs, ice arches, caves and flooded rooms in iceberg hulls, snow drifts and pressure rubble | **not ported** | void + decor | 380 | Giant icebergs |
| `EpicIceSpikeField/Native`, `EpicIcePatchField/Native` | Ice spikes and packed-ice disks | **not ported** | decor | 169 | Ice-spikes biome; strip `ice_spike`, `ice_patch` |

## 6. Caves

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicNoiseCaves` | Cheese caverns, spaghetti and noodle tunnels through the column; 3-D lush, dripstone and deep-dark zones | **partly**. Shapes and zones are ported (`caves.rs`). **Missing**: per-region underground water tables (lava below -500, with a rock skin); and floor, wall and ceiling decoration at depth (moss, azalea, dripleaf, dripstone columns, sculk, lichen, roots). Vanilla cave-biome features keep vanilla heights | struct for the decoration (like `wild_ores`); void + `wild_water` for the lakes | 687 | - |
| `EpicCavePlan` + `EpicCaveNative` | Planned cave backbone on a 384-block grid: chambers, passages with walkways, spirals, entrances, cave-biome bands with water and lava lines | **not ported**. TERRAIN.md lists it as a next pass | void (density) + decor for floors and walkways | 1,138 | - |
| `EpicCaveAccess`, `EpicCaveStructureRoutes`, `EpicCaveTerraces`, `EpicCaveForms` | Dry surface entrances (radius 16), connector shafts, routes kept out of structures, fault ramps, folded strata and fault corridors | **not ported** | void | 693 | Cave plan |
| `EpicDeepBlack`, `EpicFaultGardens`, `EpicHollowBeds`, `EpicTerracedRiver`, `EpicCinderWells`, `EpicCaveDiscoveries(Native)` | Cave set pieces: a dry abyss with a stone bridge; a slanted fracture with roof windows; a sediment gallery with thin crust; a terraced underground river; basalt gorges with geysers; buried side destinations | **not ported** | void + decor | 1,045 | Cave plan; their runtime is in section 10 |
| `EpicCrystalHollows(Native)` | Five connected mineral chambers (radius 78 to 105) under a Crystal-family site, with an entrance shaft | **not ported** (the Rust `RegionLayout` already has a Crystal family) | void + decor + 3-D biome | 112 | Thermal `RegionLayout` (ported) |
| `EpicCaveMushroomField`, `EpicGlowLichenNative` | Lush-cave mushrooms; extra lichen | **not ported** | decor | 98 | Cave plan |
| `EpicAncientCityPlacement` | Ancient cities placed on the deep cave progression | **ported differently**: Rust's own `goudatry:ancient_city` at Y -880..-620 | - | - | - |
| Geodes and dungeons at depth | Java kept vanilla's | Same as Java (vanilla heights) | struct (like ores) | - | TERRAIN.md lists it as a next pass |
| `EpicCaveNetwork`, `EpicCaveHabitats` | Legacy cave profiles | **drop** | - | - | - |

## 7. Landmarks and structures

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicMegaLandmarks` + `EpicMegaLandmarkNative` + `EpicWorldTrees`, `EpicBrokenCrowns`, `EpicLandmarkSites` | Six landmark kinds on a 6,144-block grid: World Tree (reach 260), White Gates (240, ice arches), Hanging River (224), Lantern Coast (230, nine sea stacks), Broken Crown (550), Kryptonite Meteor (70) | **not ported** | solid for the big masses + decor for the materials (heartwood, amber, crystal); the Hanging River water through `wild_water` | 1,232 | Kryptonite block; puzzles in section 10; guardians are out of terrain scope |
| `EpicKryptoniteImpactField` | Rare finite impact deposits on a 16,384-block grid | **not ported** | decor/solid | 158 | Mega landmarks |
| `EpicWildSites` + `EpicWildNative` | Summit cairns (highest point of each 768-block cell, at least 70 above sea), hot springs (about 65% of 384-block cells, high or volcanic), geyser fields (1 to 3 vents), living hazards (quicksand, sinking mud, thin ice, loose scree) | **not ported** | struct (needs block entities for the geyser vent and cairn brazier: `PieceContext::block_entity` exists); hazards as decor runs | 523 | Wild blocks (section 9); volcanic regions |
| `EpicOvergrownVaults` | Jungle, fungal and primeval ruins (one candidate per 320-block cell, 45%): stair, buried chamber, lamp puzzle, sealed reliquary | **not ported** | struct (Java builds it after load; a Rust structure can write it in place) + runtime puzzle | 698 | Loot tables; client cues |
| `EpicDrownedSanctum` | Prismarine three-chamber tower in each drowned cathedral nave, bell hall, draining puzzle | **not ported** (the vault shell is ported) | struct + runtime | 529 | Ocean passages (ported) |
| `cosmiclife/CosmicLife*` (outside `terrain/`) | Cosmic and frontier habitats and waystations with loot and resident spawns | **not ported** | struct + decor | 474 | Cosmic and frontier blocks |
| `EpicOceanMonumentPlacement` | Seats vanilla monuments on deep Epic seabed | **not ported**. Rust doc: monuments may float over deep basins | pack: drop monuments from deep basins, or a struct of our own | 44 | - |
| `EpicStrongholdRings` | Vanilla ring positions with on-demand biome search | **not needed** for vanilla behaviour. The End Gate plan links stronghold portals to the Gate | pack / End Gate | 129 | End Gate |
| `EpicOwnedRuinedPortalSpread`; ruined-portal suppression | Ruined portals replaced by Nether shafts | **open**. Rust biome copies still have vanilla ruined portals. Nether shafts are Juiceter's area; their Overworld-side shaft, platform and atlas entry are excluded from this inventory | pack | - | Decision for Jack |
| `EpicVillageField`, `EpicDesertPyramid*`, `EpicDesertWellField`, `EpicRuinedPortalField`, `EpicMetropolitan*` | LOD previews of vanilla structures; city reservations | **drop**. Horizon uses vanilla villages | - | - | - |

## 8. End

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicEndGate` | One Fallen Shard per world, 2,000 to 3,500 from spawn: crater (radius 230, 110 deep, blending out to 560) with a tilted end-stone slab about 760 long rising to 690. Rift well and portal | **not ported** | chain for the crater + solid for the slab + struct for the portal room and interior | 735 | End Gate blocks (about 16) and models |
| `EpicEndGateWings` | Four wings (Buried Archive and others) holding the twelve Void Shards | **not ported** | struct | 737 | End Gate |
| `EpicEndGateNative` | Writes the Gate into chunks; owns its footprint over caves | **not ported** (folded into the above) | - | 189 | - |
| `endgate/*` (outside `terrain/`) | Trials, veil, lasers, Gatekeeper boss, renderers | **not ported** | runtime + entity | 5,481 | Mod entity types (the SDK now has `GeneralTypesRegistrar`); 3-D meshes |

## 9. Custom blocks and assets

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `block/StarfallBlocks` | Starfall glass, regolith, silver star moss (20 asset files) | **not ported**: stand-ins (tuff, obsidian, pale moss) | blocks + pack rule swap | 24 | - |
| `cosmicbiomes/CosmicBiomeBlocks` | Tempest stone, charged fulgurite, drift stone, anchor crystal, eclipse bark and leaves, aurora opalstone, null prism ore + 2 items (35 files) | **not ported**: stand-ins | blocks + pack | 38 | - |
| `cosmicfrontiers/FrontierBlocks` | Comet froststone, rime crystal, chiming bark, resonant crystal, comet hearth, resonance baffle + 2 shards (26 files) | **not ported**: stand-ins | blocks + pack | 34 | - |
| `block/WildBlocks` | Geyser vent (block entity), cairn brazier, spring stone, quicksand, sinking mud, thin ice, loose scree (19 files) | **not ported** | blocks (+ block entity) + runtime behaviour | 340 | Section 10 |
| `block/EpicRedwoodBlocks` + `Redwood*` | 17 blocks (logs, wood, stripped, mossy, leaves, sapling, fern fronds …), 86 files | **not ported** | blocks; sapling via `structure_grow` / `generate_tree` | 250 | - |
| `block/EpicCloudCanopyBlocks` + `CloudCanopy*` | 20 blocks (log, leaves, epiphyte, fern, hanging moss, vine, sapling + growth service), 98 files | **not ported** | blocks + runtime growth | 450 | - |
| End Gate blocks (`endgate/EndGateBlocks`) | About 16 blocks (altar, lamp, lectern, rune, shelf, rift bell, plate, seal …), about 125 files | **not ported** | blocks | in `endgate` | - |
| Kryptonite crystal, abyssal nodule | Landmark and ocean resource blocks | **not ported** | blocks | - | - |
| Sounds `sounds/wild` (26 files, 1.4 MB: ambience, discoveries, cairn, combat cues), `sounds/end_gate` (75 files, 2.3 MB) | Synthesized sounds | **not ported** (`assets/goudatry/sounds.json` exists in Rust, so the asset path works) | assets | - | - |
| `WildItems` | Tide-pool and vault finds | **not ported** | items | 26 | - |

## 10. Runtime and interactive

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `WildFx` + `client/WildFxClient` | Shared 3-D effect channel (geysers, cairns, springs, quicksand, thin ice, thermals, storm hazards) | **not ported** | runtime: payload + `submit_custom_geometry` | 533 | Everything below |
| `EpicWildInfo`, `EpicRegionNames` | Region titles on entry; hot-spring soak; summit cairn view; seeded names (region, or about 1.8 km provinces) | **not ported** | runtime (player tick) | 505 | Wild sites |
| `EpicThermals` | Rising air over volcanic, terrace and sun-baked ground that lifts players | **not ported** | runtime (velocity) | 90 | Volcanic regions |
| `EpicRiverCurrents`, `EpicRiverRide` + `client/RiverRideClient`, `client/RiverFoamClient` | River currents everywhere; Hanging River ride; canyon rapids; foam meshes | **not ported**. Rust `drainage.rs` reaches supply the course data | runtime (client push) | 926 | Hanging River |
| `EpicStarfallGravity` + `client/StarfallClient` | Low gravity in craters (down to 35%), floating star fragments | **not ported** | runtime (attributes, `living_motion_values`) | 301 | - |
| `cosmicbiomes/CosmicBiomeEnvironmentService`, `cosmicfrontiers/Frontier{EnvironmentService,Weather,Protection}` | Drift and Hollowmoon low gravity; Thunderroot and Tempest storms and lightning; Eclipse refuge; Cometveil squalls; Resonant pulses | **not ported** (Rust doc: left out) | runtime + 3-D meshes | 466 | - |
| `EpicAmbientLife` + `client/AmbientLifeClient` | Migrating herds, breaching whales and orcas; fireflies and starling murmurations | **not ported** | runtime | 546 | Sea animals are outside terrain |
| `EpicLanternCoast` + client | Light nine sea-stack lanterns in one night: spirit procession, tide pools | **not ported** | runtime | 541 | Lantern Coast landmark |
| `EpicWhiteGates` + client | Frost veils that open only at dawn and dusk | **not ported** | runtime | 465 | White Gates landmark |
| `EpicCaveWonders` + client | Cinder Well geysers, Hollow Bed crust, Crystal Hollows harmonics puzzle | **not ported** | runtime | 703 | Cave set pieces |
| Vault and sanctum interactives (`client/OvergrownVaultClient`, `client/CathedralSanctumClient`) | Lamp puzzle, bell and drain cues | **not ported** | runtime | 293 | Vaults and sanctum |
| Hazard behaviour (`WildBlocks` + `BiomeHotSpringFreezeMixin`) | Sinking, cracking ice, sliding scree; springs never freeze | **not ported** | `entity_inside`, `block_step_on`, `random_tick`; a warm spring biome variant instead of the mixin | in `WildBlocks` | Wild blocks |
| `EpicLandSpawnService` | Dry inland world spawn | **partly**. Vanilla spawn finding reads our density; with 60% ocean it is unverified | `player_spawn_location` / `create_spawn_position` | 167 | - |

## 11. Commands and atlas

| Java class(es) | What it is | Status | Rust hook | Size | Depends on |
|---|---|---|---|---|---|
| `EpicLocateCommandService` (+ `EpicUnderwaterLocate`, `EpicSkyIslandLocate`, `EpicOceanFeatureTargets`) | `/goudatry locate` with 16 seed-computed targets (region, landmark, cairn, geyser, hot spring, thermal, cave, cinder wells, deep black, fault gardens, hollow beds, vault, end gate, structure …) | **partly**. Only vanilla `/locate biome` works, for region biomes | `register_commands` | 1,028 | Each target's feature |
| `EpicAtlasSites` | What the atlas notices (region, cairn, spring, geyser, shaft, landmark, camp, casino) | **not ported** | pure API for the wrist map / `minimap` | 113 | Region names, wild sites |
| Field Guide entries (`world/wild_overworld`, `starfall`, `oceans`, `end_gate` …) | In-game docs | **not ported** | guide | - | - |
| `TerrainDebugCommandService`, `WorldgenFeatureAudit`, `WorldgenResourceCoverage*`, `TerrainPassVerification`, `EpicGenerationMetrics` | Debug and audit tools | **drop** | - | - | - |

**Also dropped** (about 7,000 lines):
- LOD code: `EpicDhLodGenerator`, `NoiseDh*`, `FlatDh*`, `NoiseLod*`, `FlatLod*`, `WorldgenLod*`, `WorldgenNativeLodLedger`, `EpicLodSurface`, `EpicLodScenery`, `EpicLodPlayerWindow`, `preview/`, `EpicCloudCanopyPreview`, `NoiseBaseLodSnapshot`, `NoiseBiomeFeatureSnapshot`, `PreviewProvenance`, `GeographyPreview`.
- Vanilla guards: the 38 `*Sources` and 5 `*Reservations` classes, and the `VanillaTree*` classes.
- The ecology ladder: `EpicTerrainRefresh`, `FeatureDescription`, `WorldgenPreviewContract`.
- The Nether (Juiceter's): `EpicNetherShaft*`, `NetherShaftLift`, `EpicNetherRoof`, `NetherLiftClient`.

---

## Suggested port passes

Rules for the order: worldgen before runtime, and anything that moves the ground or blocks other work first. Each pass is about 4 to 5 agents. Two kinds of file are shared and should each have one owner per pass, with the other agents sending them rows:
- `tools/gen_terrain_data.py`: the strip lists, biomes and rules;
- `landforms/mod.rs` and `biomes.rs`: the chains and indices.

### Pass 1: Foundations (blocks everything after it)
| Agent | Scope | Java files |
|---|---|---|
| 1 | Region blocks: Starfall, Cosmic and Frontier sets plus textures; swap the stand-ins in the surface rules and decor | `block/StarfallBlocks`, `cosmicbiomes/CosmicBiomeBlocks`, `cosmicfrontiers/FrontierBlocks` + assets |
| 2 | Redwood and Cloud Canopy block sets with models and textures (no saplings' growth yet) | `block/EpicRedwoodBlocks`, `Redwood*`, `block/EpicCloudCanopyBlocks`, `CloudCanopy*` (blocks only) |
| 3 | Wild blocks (geyser vent block entity, brazier, spring stone, 4 hazards: blocks only), Kryptonite crystal, End Gate block set (static) | `block/WildBlocks`, `endgate/EndGateBlocks` + assets |
| 4 | Decor engine: widen `wild_decor` to every land, water and ocean biome; a non-region "decor family" registry; pure tree-site inhibition and whole-or-absent footprints; waterlogged and paired-plant states | `EpicTreeSites`, `EpicTreeAdmission`, `EpicDecorationModels` (as spec) |
| 5 | Biome data: the strip mechanism in `gen_terrain_data.py`. Strip the region biomes' clashing vegetation now; base-biome lists are switched on family by family. Add Java region visuals (colours, spawns) to the region biomes | Java `resources/.../worldgen/biome/*.json`, the `*Sources` lists (as spec) |

### Pass 2: Geography and provinces (moves the ground and rivers, so do it before more surface work)
| Agent | Scope | Java files |
|---|---|---|
| 1 | Cloud Highlands uplift in `geography.rs`, plus waterfall and cascade stages in drainage | `EpicCloudHighlands`, `EpicWaterFeatures`, the `DrainageModel` waterfall bits |
| 2 | Volcanic regions: cones, calderas, lava lakes, materials and biome variants; mystical pools | `EpicVolcanicRegions`, `EpicMysticalLandforms` |
| 3 | Ocean geology: submarine canyons, polar ridges, deep basins, rifts and brine, ocean caverns, sea-floor bed rules | `EpicOceanGeology`, `EpicSubmarineTerrain`, `EpicPolarOceanTerrain`, `EpicDeepOceanTerrain`, `EpicOceanCaverns` |
| 4 | Tropical atolls, lagoons, blue holes and grottos; canyon bridges | `EpicTropicalOcean`, `EpicBlueHoleGrottos`, `EpicOceanRockField` (bridges) |
| 5 | Biome families: habitat variants, mangrove, cherry, old growth, Redwood Valley, Cloud Canopy, Arctic provinces, cold and lukewarm oceans (biome source and copies) | `EpicHabitatBiomes`, `EpicResourceBiomes`, `EpicMegaBiomeRegions`, `EpicCloudCanopyEcology`, `EpicArcticRegions` |

### Pass 3: Vegetation (needs passes 1 and 2; each agent strips its own vanilla features through agent 5 of pass 1's table)
| Agent | Scope | Java files |
|---|---|---|
| 1 | Conifers, old growth, cold trees, under-canopy fungi | `EpicConifer*`, `EpicOldGrowth*`, `EpicColdTree*`, `EpicCanopyMushroom*`, `EpicTaigaFungalPatch*` |
| 2 | Broadleaf: woodland, tall birch, dark forest, open land, cherry, pale garden and moss, forest rocks | `EpicWoodland*`, `EpicTallBirch*`, `EpicDarkForest*`, `EpicOpenLand*`, `EpicCherry*`, `EpicPaleGarden*`, `EpicPaleMossPatch*`, `EpicForestRock*` |
| 3 | Warm and wet: jungle, dense jungle, bamboo, savanna, mangrove, shore trees, mushroom-island fungi | `EpicJungle*`, `EpicDenseJungleField`, `EpicBamboo*`, `EpicSavanna*`, `EpicMangrove*`, `EpicShoreTree*`, `EpicIslandFungus*`, `EpicSmallMushroom*` |
| 4 | Ground cover: grass, patches, flowers, special plants, shrubs, crops, cactus and cane, lilies | `EpicGrass*`, `EpicGroundcoverPatches`, `EpicFlower*`, `EpicSpecial*`, `EpicShrub*`, `EpicGroundCrop*`, `EpicColumnPlant*`, `EpicWaterlily*` |
| 5 | Giant families: redwoods and their ground, Cloud Canopy trees | `EpicRedwood*`, `EpicRedwoodGround*`, `EpicCloudCanopyField/Native` |

### Pass 4: Water life, ice and scenes
| Agent | Scope | Java files |
|---|---|---|
| 1 | Kelp, seagrass, sea pickles, coral grammar, floor accents | `EpicKelp*`, `EpicSeagrass*`, `EpicSeaPickle*`, `EpicCoralField`, `EpicTropicalCoralNative`, `EpicOceanFloorAccents` |
| 2 | Deep-sea set pieces: chimneys, monoliths, nodules, starfield, lanterns, sponges, polar rocks, ocean crystals; ocean resources | `EpicDeepOceanField`, `EpicAbyssalStarfield`, `EpicOceanLanternField`, `EpicTwilightSpongeField`, `EpicPolarRockField`, `EpicOceanCrystal*`, `oceanresources/*` |
| 3 | Arctic: giant icebergs, shelves, glacial detail, ice caves and vaults, accents; vanilla-shape icebergs, ice spikes, ice patches | `EpicArcticGiant*`, `EpicArcticShelfField`, `EpicArcticGlacial*`, `EpicArcticIceCaves`, `EpicPolarIceVaults`, `EpicArcticAccents`, `EpicIceberg*`, `EpicIceSpike*`, `EpicIcePatch*` |
| 4 | Scenes: habitat scenes, wet margins and margin scenes (gravel bars, driftwood), shattered shells, lava pools, sparse ruins, stone blobs at depth | `EpicHabitatScenes*`, `EpicWetMargin*`, `EpicTerrainEcology*`, `EpicSharedLavaPool`, `EpicNativeSceneryDecorator` (ruins only), `EpicStoneBlobsNative` |

### Pass 5: Caves
| Agent | Scope | Java files |
|---|---|---|
| 1 | Cave plan backbone: regions, chambers, passages and walkways, spirals, bands with water and lava lines (voids + decor) | `EpicCavePlan`, `EpicCaveNative` |
| 2 | Access and connective tissue: surface entrances, shafts, structure routes, terraces, fault corridors | `EpicCaveAccess`, `EpicCaveStructureRoutes`, `EpicCaveTerraces`, `EpicCaveForms` |
| 3 | Set pieces: Deep Black, Fault Gardens, Hollow Beds, Terraced River, Cinder Wells, discoveries | `EpicDeepBlack`, `EpicFaultGardens`, `EpicHollowBeds`, `EpicTerracedRiver`, `EpicCinderWells`, `EpicCaveDiscoveries*` |
| 4 | Crystal Hollows (with its 3-D biome); noise-cave decoration and water tables at depth; cave mushrooms and lichen | `EpicCrystalHollows*`, `EpicNoiseCaves` (lakes and decoration), `EpicCaveMushroomField`, `EpicGlowLichenNative` |

### Pass 6: Landmarks and structures
| Agent | Scope | Java files |
|---|---|---|
| 1 | World Tree, White Gates, Hanging River (shapes, materials, water) | `EpicMegaLandmarks`, `EpicMegaLandmarkNative`, `EpicWorldTrees`, `EpicLandmarkSites` |
| 2 | Lantern Coast, Broken Crown, Kryptonite Meteor and the impact field | `EpicMegaLandmarks` (those kinds), `EpicBrokenCrowns`, `EpicKryptoniteImpactField` |
| 3 | Sky islands (solids, sky biome, vegetation) | `EpicSkyIslands`, `EpicSkyIslandLocate`, the `EpicBiomeSource` sky biome |
| 4 | Wild sites (cairns, springs, geysers, hazard placement) and monument seating | `EpicWildSites`, `EpicWildNative`, `EpicOceanMonumentPlacement` |
| 5 | Overgrown vaults, drowned sanctum, cosmic-life waystations (struct + loot) | `EpicOvergrownVaults`, `EpicDrownedSanctum`, `cosmiclife/*` |

### Pass 7: End Gate (its own pass; large)
| Agent | Scope | Java files |
|---|---|---|
| 1 | Site choice, crater (chain), slab (solid), rift well and portal room | `EpicEndGate`, `EpicEndGateNative` |
| 2 | Wings and their Void Shard rooms | `EpicEndGateWings` |
| 3 | Stronghold-to-Gate link (from the End Gate plan memory) and the portal-room eye prefill decision | `EpicStrongholdRings`, `endgate/EndGateStrongholds` |
| 4 | End Gate assets: models and sounds | `endgate` assets, `sounds/end_gate` |

### Pass 8: Runtime I (server-side systems and the shared effect channel)
| Agent | Scope | Java files |
|---|---|---|
| 1 | WildFx mesh channel (payload + client geometry) | `WildFx`, `client/WildFxClient` |
| 2 | Region names and titles, atlas sites, `/goudatry locate`, land spawn | `EpicRegionNames`, `EpicWildInfo`, `EpicAtlasSites`, `EpicLocateCommandService`, `EpicUnderwaterLocate`, `EpicLandSpawnService` |
| 3 | Hazard block behaviour, hot springs, thermals, geyser eruptions | `WildBlocks` (behaviour), `EpicThermals`, `EpicWildInfo` (soak) |
| 4 | Gravity: Starfall craters, Drift, Hollowmoon | `EpicStarfallGravity`, `client/StarfallClient`, `cosmicbiomes/CosmicBiomeEnvironmentService` (gravity) |
| 5 | River currents and ride, foam | `EpicRiverCurrents`, `EpicRiverRide`, `client/RiverRideClient`, `client/RiverFoamClient` |

### Pass 9: Runtime II (interactive set pieces and atmosphere)
| Agent | Scope | Java files |
|---|---|---|
| 1 | Lantern Coast and White Gates puzzles | `EpicLanternCoast`, `EpicWhiteGates` + clients |
| 2 | Cave wonders, vault and sanctum interactives | `EpicCaveWonders`, `client/CaveWondersClient`, `client/OvergrownVaultClient`, `client/CathedralSanctumClient` |
| 3 | Storms, squalls, pulses, Eclipse refuge (3-D meshes) | `cosmicbiomes/CosmicBiomeEnvironmentService` (storms), `cosmicfrontiers/*` |
| 4 | Ambient life, Cloud Canopy and Redwood sapling growth | `EpicAmbientLife`, `client/AmbientLifeClient`, `CloudCanopyGrowthService`, `RedwoodSaplingBlock` |
| 5 | End Gate trials, veil, lasers (the Gatekeeper waits for a check of mod-entity client sync) | `endgate/*` |
