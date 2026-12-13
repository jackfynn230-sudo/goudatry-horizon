"""Generate the Wild Overworld's vanilla-derived data from the Minecraft 26.3 game files.

GoudaTry's biome source places only GoudaTry biomes, each a copy of a vanilla one. That lets
the mod change them without touching other world types:

- each copy leaves out vanilla's valuable ore features, which sit at vanilla's heights (or at
  the bottom of the world). `src/terrain/ores.rs` places ores by depth below the ground instead;
- each copy can leave out more vanilla features (`strip`): the base biomes the roots of every
  Java family switched on in `BASE_STRIPS` (`FAMILIES`, none on yet), the region biomes what
  `REGION_STRIPS` names (the vanilla vegetation that clashes with the regions' own decoration);
- the region biomes take the Java region biomes' sky, fog, water and foliage colours, climate
  and spawns (`JAVA_BIOMES`), without ambient particles;
- the biome families (pass 2) are more vanilla copies (`HABITATS`: mangrove, cherry, old growth,
  badlands, windswept, peaks, cold and lukewarm seas...) and the Java provinces (`PROVINCES`:
  Titan Redwood Valley, Cloud Canopy Highlands, Colossal Arctic, the volcanic calderas), copies
  of a vanilla base with the Java biome's look; `check` holds both lists to
  `src/terrain/biomes.rs`;
- the water and ore structures can only start in GoudaTry biomes, so other presets never get them.

Before writing anything it checks that every block, feature, carver, entity, noise, biome and
rule the data names exists, in the jar, in what it writes, or in `MOD_BLOCKS` (the blocks
`src/terrain/blocks` declares), and stops if one doesn't.

Written, all from the game jar the launcher prepared (%APPDATA%/horizon-launcher/minecraft):

- data/goudatry/worldgen/biome/<id>.json: the copies and provinces;
- data/minecraft/tags/worldgen/biome/**: each vanilla tag that lists a copied biome also lists
  ours (a few are left out on purpose, see SKIP_TAGS);
- data/goudatry/tags/worldgen/biome/**: `wild` (every copy) and the structures' biome tags;
- data/goudatry/worldgen/biome/<id>_<ground>.json: the ground-class variants of each land
  biome and land family (cliffs, scree, banks, riverside), exact copies chosen per quart by
  `biomes::ground` so the surface rules can give each class its own ground;
- data/goudatry/worldgen/material_rule/**: GoudaTry's own Overworld surface rules
  (`overworld/ground*`, see `surface_rules`), plus vanilla's bedrock, ore-vein and
  deepslate rules;
- data/goudatry/worldgen/noise/*.json: the patch noises those rules use;
- data/goudatry/worldgen/structure{,_set}/ancient_city*.json: a vanilla ancient city that
  starts deep (old Y -880 to -620, now Y -276 to -16), in our deep dark;
- data/goudatry/worldgen/carver/*.json: vanilla's cave, extra-underground cave and canyon
  carvers raised with the world (`RAISE`), which our biome copies use instead of vanilla's;
- data/goudatry/worldgen/placed_feature/*.json: every vanilla placed feature our biomes name that
  sits between absolute heights (geodes, dungeons, cave decoration, vines, springs, lava lakes,
  fossils...), raised with the world (`RAISE`), which our biome copies use instead;
- data/goudatry/worldgen/structure{,_set}/trial_chambers*.json: vanilla's trial chambers raised
  with the world (old Y -40 to -20, now Y 564 to 584), in `goudatry:has_structure/trial_chambers`;
- data/goudatry/worldgen/structure{,_set}/ocean_monument*.json: the ocean monument on the real
  deep-sea floor (`src/terrain/monument.rs`, type `goudatry:wild_monument`), in
  `goudatry:has_structure/ocean_monument`; vanilla's (Y 39, buried under our sea floors) stays
  out of our biomes (`INLINED_TAGS`);
- data/minecraft/tags/worldgen/structure/*.json: our monument and trial chambers on the
  cartographers' explorer maps;
- pack/data/minecraft/advancement/adventure/minecraft_trials_edition.json (world pack only): vanilla's advancement,
  granted for our trial chambers too;
- data/goudatry/worldgen/structure{,_set}/ruined_portal_mountain*.json: the mountain ruined
  portals: vanilla's surface half as a copy, its "in a mountain" half as our own type
  (`src/terrain/portal.rs`, `goudatry:mountain_portal`), in
  `goudatry:has_structure/ruined_portal_mountain`;
- assets/goudatry/lang/en_us.json: the biome names (other keys are kept).

Usage: python tools/gen_terrain_data.py [--jar PATH] [--strips]
(`--strips` prints the family strip table, with the copied biomes each family's roots are in,
and writes nothing.)
"""
import argparse
import fnmatch
import json
import os
import re
import shutil
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_JAR = os.path.join(os.environ.get("APPDATA", ""), "horizon-launcher", "minecraft", "versions", "26.3", "26.3.jar")

# Every biome the biome source places (src/terrain/biomes.rs), by its vanilla original.
BIOMES = [
    "ocean", "deep_ocean", "frozen_ocean", "warm_ocean", "deep_frozen_ocean",
    "beach", "stony_shore", "river", "frozen_river",
    "plains", "forest", "birch_forest", "dark_forest", "pale_garden", "taiga", "snowy_plains",
    "desert", "savanna", "jungle", "bamboo_jungle", "swamp",
    "meadow", "grove", "snowy_slopes", "jagged_peaks",
    "lush_caves", "dripstone_caves", "deep_dark",
]
# The biome families' plain vanilla copies (pass 2: Java EpicResourceBiomes and
# EpicHabitatBiomes), in the order of `FAMILIES` in src/terrain/biomes.rs; the Java
# provinces (`PROVINCES`, below) follow them there. `check` compares the two.
HABITATS = [
    "mangrove_swamp", "cherry_grove", "old_growth_pine_taiga", "old_growth_spruce_taiga",
    "mushroom_fields", "flower_forest", "old_growth_birch_forest", "windswept_forest",
    "sunflower_plains", "ice_spikes", "snowy_taiga", "sparse_jungle", "savanna_plateau",
    "windswept_savanna", "badlands", "eroded_badlands", "wooded_badlands", "windswept_hills",
    "windswept_gravelly_hills", "frozen_peaks", "stony_peaks", "snowy_beach",
    "cold_ocean", "lukewarm_ocean", "deep_cold_ocean", "deep_lukewarm_ocean",
]
# Every plain vanilla copy: named, tagged and ruled like its original.
COPIES = BIOMES + HABITATS
OCEANS = {"ocean", "deep_ocean", "frozen_ocean", "warm_ocean", "deep_frozen_ocean",
          "cold_ocean", "lukewarm_ocean", "deep_cold_ocean", "deep_lukewarm_ocean"}

# Land biomes with ground-class variants, and the classes (`LAND`, `FAMILY_LAND` and
# `GROUNDS` in src/terrain/biomes.rs: keep the same names and order).
LAND = [
    "plains", "forest", "birch_forest", "dark_forest", "taiga", "snowy_plains", "desert", "savanna",
    "jungle", "bamboo_jungle", "swamp", "meadow", "grove", "snowy_slopes", "jagged_peaks", "pale_garden",
]
FAMILY_LAND = [
    "mangrove_swamp", "cherry_grove", "old_growth_pine_taiga", "old_growth_spruce_taiga",
    "mushroom_fields", "flower_forest", "old_growth_birch_forest", "windswept_forest",
    "sunflower_plains", "ice_spikes", "snowy_taiga", "sparse_jungle", "savanna_plateau",
    "windswept_savanna", "badlands", "eroded_badlands", "wooded_badlands", "windswept_hills",
    "windswept_gravelly_hills", "frozen_peaks", "stony_peaks",
    "titan_redwood_valley", "cloud_canopy_highlands",
]
ALL_LAND = LAND + FAMILY_LAND
GROUNDS = {"cliffs": "Cliffs", "scree": "Scree", "banks": "Banks", "riverside": "Riverside"}
# Structure tags the steep classes (cliffs, scree) still join: the underground ones.
STEEP_STRUCTURES = {"has_structure/mineshaft", "has_structure/mineshaft_mesa",
                    "has_structure/stronghold", "has_structure/trial_chambers",
                    # Half of these sit inside the mountain, and our mountains are mostly steep.
                    "has_structure/ruined_portal_mountain"}

# Vanilla's ores and its stone blobs (granite, diorite, andesite, tuff, dirt, gravel): ores.rs
# places both by depth below the ground. Clay disks and lush-cave clay stay.
ORES = {
    "ore_dirt", "ore_gravel", "ore_granite_upper", "ore_granite_lower", "ore_diorite_upper",
    "ore_diorite_lower", "ore_andesite_upper", "ore_andesite_lower", "ore_tuff",
    "ore_coal_upper", "ore_coal_lower", "ore_iron_upper", "ore_iron_middle", "ore_iron_small",
    "ore_gold", "ore_gold_lower", "ore_gold_extra", "ore_redstone", "ore_redstone_lower",
    "ore_diamond", "ore_diamond_medium", "ore_diamond_large", "ore_diamond_buried",
    "ore_lapis", "ore_lapis_buried", "ore_copper", "ore_copper_large", "ore_emerald",
}

# Vanilla tags our copies stay out of: (tag, biomes it must not gain).
SKIP_TAGS = {
    # Vanilla's ancient city starts at Y -27; ours is deep (structure/ancient_city.json).
    "has_structure/ancient_city": set(COPIES),
    # Our trial chambers (MOVED_TAGS) start at Y 564 to 584 (old -40 to -20), which is open water
    # over our deep sea floors, so no sea (nor the Colossal Arctic, a deep-sea province) gets them.
    "has_structure/trial_chambers": OCEANS | {"colossal_arctic"},
}

# Vanilla structure tags whose GoudaTry biomes go to our tag of the same name instead
# (`goudatry:has_structure/<name>`), for our raised copy of the structure: the vanilla one stays
# out of the Wild Overworld. Our ocean monument takes vanilla's deep oceans this way, and our
# mountain ruined portals vanilla's mountains.
MOVED_TAGS = {"has_structure/trial_chambers", "has_structure/ocean_monument",
              "has_structure/ruined_portal_mountain"}

# Vanilla tags our copies stay out of entirely, while every vanilla tag that names one with `#`
# takes the copies it would have given directly. Vanilla's monument (`minecraft:monument`) finds
# its biomes through `#minecraft:is_deep_ocean`; it is built at Y 39, buried under our sea
# floors, so our deep seas leave that tag and `is_ocean` (which names it) lists them itself.
# Vanilla's mountain ruined portals find theirs through `is_badlands`, `is_hill` and
# `is_mountain` (their "in a mountain" half buries them in our tall mountains). Any other vanilla
# data naming one of these tags (the striped wolf) names `#goudatry:<tag>` instead: that tag
# holds vanilla's and our copies, so it means the same in every world type.
INLINED_TAGS = {"is_deep_ocean", "is_badlands", "is_hill", "is_mountain"}


# ---------------------------------------------------------------------------------------------
# Feature strips
#
# The Java mod replaced vanilla vegetation family by family: each `Epic*Sources` class
# (java/com/gouda/goudatry/terrain) names the vanilla placed-feature roots its family owned
# (`ROOTS`), and Java stopped vanilla placing them where its own generation took over. Same
# families here, by name. When pass 3 ports a family, it switches the family on in
# BASE_STRIPS: its roots leave every base biome and ground variant that has them. The region
# biomes follow REGION_STRIPS only, since the regions decorate themselves.
#
# Left out: Java's ore family (EpicOreSources) is ORES above, always stripped; its village,
# desert pyramid and ruined portal families own structures, not placed features (the
# `has_structure/*` tags decide where those start).
# ---------------------------------------------------------------------------------------------

FAMILIES = {
    "bamboo": ["bamboo", "bamboo_light"],                                   # EpicBambooSources
    "cherry": ["trees_cherry"],                                             # EpicCherrySources
    "cold_tree": ["trees_grove", "trees_snowy", "trees_windswept_forest",   # EpicColdTreeSources
                  "trees_windswept_hills"],
    "column_plant": ["patch_cactus_decorated", "patch_cactus_desert",       # EpicColumnPlantSources
                     "patch_sugar_cane", "patch_sugar_cane_badlands",
                     "patch_sugar_cane_desert", "patch_sugar_cane_swamp"],
    "conifer": ["trees_taiga"],                                             # EpicConiferSources
    "dark_forest": ["dark_forest_vegetation"],                              # EpicDarkForestSources
    "desert_well": ["desert_well"],                                         # EpicDesertWellSources
    "flower": ["flower_cherry", "flower_default", "flower_flower_forest",   # EpicFlowerSources
               "flower_meadow", "flower_pale_garden", "flower_plains", "flower_swamp",
               "flower_warm", "pale_garden_flowers", "wildflowers_birch_forest",
               "wildflowers_meadow"],
    "forest_rock": ["forest_rock"],                                         # EpicForestRockSources
    "grass": ["patch_grass_badlands", "patch_grass_forest", "patch_grass_jungle",  # EpicGrassSources
              "patch_grass_meadow", "patch_grass_normal", "patch_grass_plain",
              "patch_grass_savanna", "patch_grass_taiga", "patch_grass_taiga_2",
              "patch_large_fern", "patch_tall_grass", "patch_tall_grass_2"],
    "ground_crop": ["patch_melon", "patch_melon_sparse", "patch_pumpkin"],  # EpicGroundCropSources
    "ice_patch": ["ice_patch"],                                             # EpicIcePatchSources
    "ice_spike": ["ice_spike"],                                             # EpicIceSpikeSources
    "iceberg": ["iceberg_blue", "iceberg_packed"],                          # EpicIcebergSources
    "island_fungus": ["mushroom_island_vegetation"],                        # EpicIslandFungusSources
    "jungle": ["trees_jungle", "trees_sparse_jungle", "bamboo_vegetation"], # EpicJungleSources
    "kelp": ["kelp_cold", "kelp_warm"],                                     # EpicKelpSources
    "mangrove": ["trees_mangrove"],                                         # EpicMangroveSources
    "old_growth": ["trees_old_growth_pine_taiga",                           # EpicOldGrowthSources
                   "trees_old_growth_spruce_taiga"],
    "open_land": ["trees_plains", "trees_meadow", "trees_flower_forest",    # EpicOpenLandSources
                  "trees_badlands"],
    "pale_garden": ["pale_garden_vegetation"],                              # EpicPaleGardenSources
    "pale_moss_patch": ["pale_moss_patch"],                                 # EpicPaleMossPatchSources
    "savanna": ["trees_savanna", "trees_windswept_savanna"],                # EpicSavannaSources
    "sea_pickle": ["sea_pickle"],                                           # EpicSeaPickleSources
    "seagrass": ["seagrass_cold", "seagrass_deep", "seagrass_deep_cold",    # EpicSeagrassSources
                 "seagrass_deep_warm", "seagrass_normal", "seagrass_river",
                 "seagrass_swamp", "seagrass_warm"],
    "sediment_disk": ["disk_grass"],                                        # EpicSedimentDiskSources
    "shore_tree": ["trees_swamp", "trees_water"],                           # EpicShoreTreeSources
    "shrub": ["patch_berry_common", "patch_berry_rare", "patch_bush",       # EpicShrubSources
              "patch_dead_bush", "patch_dead_bush_2", "patch_dead_bush_badlands",
              "patch_dry_grass_badlands", "patch_dry_grass_desert"],
    "small_mushroom": ["brown_mushroom_taiga", "red_mushroom_taiga"],       # EpicSmallMushroomSources
    "special": ["patch_sunflower", "patch_leaf_litter",                     # EpicSpecialSources
                "patch_firefly_bush_near_water", "patch_firefly_bush_near_water_swamp",
                "patch_firefly_bush_swamp"],
    "surface_ice": ["freeze_top_layer"],                                    # EpicSurfaceIceSources
    "tall_birch": ["birch_tall"],                                           # EpicTallBirchSources
    "waterlily": ["patch_waterlily"],                                       # EpicWaterlilySources
    "woodland": ["trees_birch_and_oak_leaf_litter", "trees_birch"],         # EpicWoodlandSources
}

# Families whose vanilla roots leave the base biomes (pass 3 adds each family as it ports it).
# small_mushroom is in BIOME_STRIPS instead: the taiga keeps vanilla's mushrooms, which the
# canopy fungi family (flora/taiga_fungi.rs) adds to, as Java's did.
BASE_STRIPS = {
    # Trees (src/terrain/flora): conifer, old_growth, cold_tree, jungle, bamboo, savanna,
    # mangrove, shore_tree, island_fungus, woodland, tall_birch, dark_forest, open_land,
    # cherry, pale_garden, forest_rock.
    "conifer", "old_growth", "cold_tree",
    "jungle", "bamboo", "savanna", "mangrove", "shore_tree", "island_fungus",
    "woodland", "tall_birch", "dark_forest", "open_land", "cherry", "pale_garden",
    "pale_moss_patch", "forest_rock",
    # Ground cover: grass, flowers, special plants, shrubs, crops, cactus and cane, lilies.
    "grass", "flower", "special", "shrub", "ground_crop", "column_plant", "waterlily",
    # Sea life and ice (pass 4): kelp, seagrass, pickles, icebergs, ice spikes and patches.
    # Vanilla's warm_ocean_vegetation (coral) stays: Java ran it beside its own coral.
    "kelp", "seagrass", "sea_pickle", "iceberg", "ice_spike", "ice_patch",
}

# Families one biome copy leaves out beyond BASE_STRIPS, with its ground variants.
BIOME_STRIPS = {
    # Mushroom fields: the small-mushroom family replaces vanilla's there only.
    "mushroom_fields": ["@small_mushroom"],
}

# Provinces whose Java biomes had no vanilla vegetation at all: the giants and their ground
# (flora/redwood*.rs, flora/cloud_canopy.rs) are all that grows there.
BARE_PROVINCES = {"titan_redwood_valley", "cloud_canopy_highlands"}
VEGETATION = ["trees_*", "patch_*", "flower_*", "wildflowers_*", "brown_mushroom_*",
              "red_mushroom_*", "forest_rock", "dark_forest_vegetation", "birch_tall",
              "bamboo*", "mushroom_island_vegetation", "pale_*"]

# What each region group leaves out: "@family" (all its roots) or a feature id or fnmatch
# pattern, without the namespace. A group is a region, or a Cosmic or Frontier kind (by its
# name, e.g. `violet_drift`). Every entry must match a feature of every biome in the group.
# Vanilla grass and flowers (COVER) go only where the region places its own ground cover.
COVER = ["@grass", "@flower"]
REGION_STRIPS = {
    # Badlands: the canyon places its own dead bushes, cacti and scrub.
    "grand_canyon": ["patch_cactus_*", "patch_dead_bush*", "patch_dry_grass_*", "@grass"],
    # Jungle: tree ferns, logs, azalea and fern cover instead.
    "primeval_basin": ["@jungle", "@bamboo", *COVER],
    # Meadow: the spires' own small oaks and short grass.
    "stone_spires": ["@open_land", *COVER],
    # Savanna: no acacias on the calcite terraces (as in Ember); no cover of its own.
    "thermal_terraces": ["@savanna"],
    # Mushroom fields: the chasm's own giant mushrooms.
    "fungal_chasm": ["@island_fungus"],
    # Desert: palms, cacti and dead bushes of its own.
    "dune_sea": ["patch_cactus_*", "patch_dead_bush*", "patch_dry_grass_*", *COVER],
    # Windswept hills: its own ferns and grass (vanilla oaks and spruces stay).
    "shattered_highlands": COVER,
    # Sparse jungle: azalea groves, cliff spruces, ferns, grass and moss carpet.
    "karst_cenotes": ["@jungle", *COVER],
    # Pale garden: no pale oaks, creaking hearts or pale moss; its own eyeblossoms.
    "starfall_basin": ["@pale_garden", "@pale_moss_patch", *COVER],
    # Stony shore: moss, azalea and seagrass of its own.
    "moonwake": COVER,
    # Windswept hills: its own ferns (vanilla oaks and spruces stay).
    "thunderroot": COVER,
    # Meadow: its own grass; no meadow trees in the limestone highlands.
    "hollowmoon": ["@open_land", *COVER],
    # Savanna: its own dark-oak and cherry-leaf groves; no acacias.
    "ember_orchard": ["@savanna"],
    # Meadow: its own ferns and seagrass; no meadow trees by the glass fins.
    "mirrorglass": ["@open_land", *COVER],
    # Cherry grove: the drift's crystals and roots, no cherry trees.
    "violet_drift": ["@cherry"],
    # Pale garden: the Eclipse trees and tulips instead.
    "eclipse_gardens": ["@pale_garden", "@pale_moss_patch", *COVER],
    # Meadow: no meadow trees among the opal.
    "aurora_reach": ["@open_land"],
    # Ice spikes: no snowy-plains trees; its own frost ribs, arches and snow, not vanilla's
    # ice spikes and packed-ice patches.
    "cometveil_tundra": ["@cold_tree", "@ice_spike", "@ice_patch", *COVER],
    # Flower forest: the chiming trees instead of its trees.
    "resonant_wilds": ["@open_land"],
}


def strip_patterns(entries):
    """The id patterns of strip entries ("@family" or a pattern)."""
    out = []
    for e in entries:
        if e.startswith("@"):
            if e[1:] not in FAMILIES:
                raise SystemExit(f"No feature family {e[1:]} (FAMILIES)")
            out += FAMILIES[e[1:]]
        else:
            out.append(e)
    return out


def strip(biome, patterns):
    """Leave every feature matching one of `patterns` out of `biome`; answer the ids left out."""
    removed = []
    steps = []
    for step in biome["features"]:
        kept = []
        for f in step:
            if any(fnmatch.fnmatchcase(f.removeprefix("minecraft:"), p) for p in patterns):
                removed.append(f)
            else:
                kept.append(f)
        steps.append(kept)
    biome["features"] = steps
    return removed


# Files to write (path -> JSON) and to delete; nothing touches the disk until `check` passes.
OUT = {}
REMOVE = []


def dump(path, obj):
    OUT[path] = obj


def flush():
    # Folders the generator owns entirely: rewritten from scratch.
    for owned in ("material_rule", "placed_feature"):
        owned_dir = os.path.join(ROOT, f"data/goudatry/worldgen/{owned}")
        if os.path.isdir(owned_dir):
            shutil.rmtree(owned_dir)
    for path in REMOVE:
        os.remove(os.path.join(ROOT, path))
    for path, obj in OUT.items():
        path = os.path.join(ROOT, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            json.dump(obj, f, indent=2, ensure_ascii=False)
            f.write("\n")


# ---------------------------------------------------------------------------------------------
# GoudaTry's own Overworld ground (surface rules)
#
# Vanilla surface rules can read a block's biome, height, depth below the ground, water above
# it, local steepness and named noises, but none of our column data. So `src/terrain/biomes.rs`
# picks a ground class per quart (cliffs, scree, banks, riverside) and places that class's
# copy of the biome; the rules below give every biome and class its ground:
#
# - habitat soils per biome: grass over dirt with coarse dirt, podzol, pale moss or mud in
#   patches; sand over sandstone in deserts and on beaches; snow, powder-snow drifts and
#   packed ice up high;
# - deep soils: on gentle lowland ground (below 210 above the sea) the dirt or sandstone goes
#   7 to 16 blocks down instead of vanilla's 3 to 6;
# - cliffs: bare rock with streaks (andesite and tuff, granite in savannas, calcite up in the
#   cold, sandstone and terracotta in deserts, moss in jungles and swamps);
# - scree: gravel with stone, cobble and andesite; snowy, sandy or mossy by climate;
# - banks and alluvial flats: sand, gravel and clay mosaics (mud in the wet south);
# - riverside: moss, coarse dirt and mud among the grass;
# - river beds (dry when the rules run; the water structure fills them): sand, gravel, clay,
#   with Java's river clay in patches about 128 blocks across;
# - sea floors by depth: sand with gravel and clay in the shallows, gravel in the deeps;
#   gravelly in cold seas, sandy in lukewarm ones;
# - the biome families (pass 2): mycelium in mushroom fields; vanilla's terracotta bands
#   (`minecraft:bandlands`) under red sand in the badlands, on their steep faces and 30 blocks
#   down; mud in mangrove swamps; calcite patches on stony peaks; packed ice and ice on frozen
#   peaks; podzol and moss under the redwoods and the cloud canopy; basalt, blackstone, magma
#   and ash (tuff and gravel) on the volcanoes. The badlands' ground classes are banded rock
#   and red sand ("mesa"), the mangroves' banks and riverside mud ("mangrove").
#
# Every height is for our sea level (700). Far terrain runs the same rules.
# ---------------------------------------------------------------------------------------------

# The world was raised on Dec 13 (src/terrain/geography.rs `RAISE`): sea level 96 became 700, so
# the deepest sea floor sits above vanilla's lava line. Heights the design gave as absolute Y
# are written y(N), "Y N in the old world".
RAISE = 604
SEA = 96 + RAISE


def y(old):
    """Old-world absolute height `old`, in the raised world."""
    return old + RAISE

PATCH = "goudatry:ground_patch"      # patches about 16 blocks across
MOSAIC = "goudatry:ground_mosaic"    # mosaics about 8 blocks across
STRATA = "goudatry:rock_strata"      # 3-D streaks in rock faces
HABITAT = "goudatry:habitat_patch"   # patches about 128 blocks across (Java's habitat cells)

NOISES = {
    "ground_patch": {"base_amplitude": 0.939546696581729, "base_octave": -4, "octave_count": 3},
    "ground_mosaic": {"base_amplitude": 0.939546696581729, "base_octave": -3, "octave_count": 2},
    "rock_strata": {"base_amplitude": 0.939546696581729, "base_octave": -4, "octave_count": 2},
    "habitat_patch": {"base_amplitude": 0.939546696581729, "base_octave": -7, "octave_count": 2},
}

# Each land biome's climate, which picks its cliff, scree, bank and riverside palettes.
CLIMATE = {
    "plains": "temperate", "forest": "temperate", "birch_forest": "temperate",
    "dark_forest": "temperate", "pale_garden": "temperate", "meadow": "temperate", "taiga": "temperate",
    "snowy_plains": "cold", "grove": "cold", "snowy_slopes": "cold", "jagged_peaks": "cold",
    "desert": "dry", "savanna": "hot", "jungle": "wet", "bamboo_jungle": "wet", "swamp": "wet",
    # The families (pass 2).
    "mangrove_swamp": "mangrove", "cherry_grove": "temperate", "old_growth_pine_taiga": "temperate",
    "old_growth_spruce_taiga": "temperate", "mushroom_fields": "temperate", "flower_forest": "temperate",
    "old_growth_birch_forest": "temperate", "windswept_forest": "temperate",
    "sunflower_plains": "temperate", "ice_spikes": "cold", "snowy_taiga": "cold", "sparse_jungle": "wet",
    "savanna_plateau": "hot", "windswept_savanna": "hot", "badlands": "mesa", "eroded_badlands": "mesa",
    "wooded_badlands": "mesa", "windswept_hills": "temperate", "windswept_gravelly_hills": "temperate",
    "frozen_peaks": "cold", "stony_peaks": "temperate", "titan_redwood_valley": "temperate",
    "cloud_canopy_highlands": "wet",
}

# Vanilla carvers our biomes use raised copies of (`main`).
RAISED_CARVERS = ["cave", "cave_extra_underground", "canyon"]
# Our own salts for the raised structures' sets, so they never line up with vanilla's.
TRIAL_CHAMBERS_SALT = 94251331
MONUMENT_SALT = 10387319
MOUNTAIN_PORTALS_SALT = 34222651

# Where our cave biomes reach (`src/terrain/caves.rs` `cave_biome`, keep in step): from 20 under
# CAVE_BOTTOM (Y -960) up to 20 under the ground, whose highest is the peak cap (MAX_Y - 24, Y 2008);
# lush caves only above LUSH_ABOVE (old -480), the deep dark only below DEEP_DARK_BELOW (old -520).
CAVE_FLOOR = -960 - 20
CAVE_TOP = 2032 - 24 - 20
CAVE_BANDS = {
    "lush_caves": (y(-480) + 1, CAVE_TOP),
    "dripstone_caves": (CAVE_FLOOR, CAVE_TOP),
    "deep_dark": (CAVE_FLOOR, y(-520) - 1),
}
# Any other biome's underground: the world's floor up to the highest cave biome.
UNDERGROUND = (-1024, CAVE_TOP)
# Vanilla's cave decoration (the lush-cave, dripstone and deep-dark features, glow lichen, clay,
# magma) runs from its world's floor (Y -64) to Y 256. Ours spans the band its biomes reach
# (CAVE_BANDS, or UNDERGROUND), with its count multiplied to keep vanilla's attempts per block.
VANILLA_CAVE_RANGE = ({"above_bottom": 0}, {"absolute": 256})
VANILLA_CAVE_SPAN = 256 - (-64) + 1
# Vanilla's jungle vines go from its sea to 37 above (Y 64 to 100). Ours cover the jungles' whole
# height: from our sea to the highest jungle ground (jungle gives way to meadow 140 under the
# snowline, which is at most old Y 930) plus its tallest trees, old Y 840 in all, with the count
# multiplied the same way.
SURFACE_BANDS = {"vines": ((64, 100), (SEA, y(840)))}

MAX = 1.7976931348623157e308
ON_FLOOR = "minecraft:on_floor"
UNDER_FLOOR = "minecraft:under_floor"
ON_CEILING = "minecraft:on_ceiling"
NOT_UNDERWATER = "minecraft:not_underwater"
STEEP = {"type": "minecraft:steep"}
BANDS = {"type": "minecraft:bandlands"}   # vanilla's badlands terracotta bands, by height


# The mod's own blocks the rules name, declared in code by `src/terrain/blocks/regions.rs`
# (so not in the jar); `check` accepts these goudatry ids.
MOD_BLOCKS = {
    "goudatry:starfall_regolith", "goudatry:starfall_glass", "goudatry:silver_star_moss",
    "goudatry:tempest_stone", "goudatry:charged_fulgurite", "goudatry:drift_stone",
    "goudatry:anchor_crystal", "goudatry:aurora_opalstone", "goudatry:null_prism_ore",
    "goudatry:comet_froststone", "goudatry:rime_crystal", "goudatry:resonant_crystal",
}


def block(name):
    """A block rule; a bare name is a vanilla block, `goudatry:...` one of MOD_BLOCKS. A rule
    (a dict, e.g. BANDS) passes through."""
    if isinstance(name, dict):
        return name
    return {"type": "minecraft:block", "result_state": name if ":" in name else f"minecraft:{name}"}


def when(condition, rule):
    return {"type": "minecraft:condition", "if_true": condition, "then_run": rule}


def seq(*rules):
    return {"type": "minecraft:sequence", "sequence": list(rules)}


def unless(condition):
    return {"type": "minecraft:not", "invert": condition}


def biomes(*ids):
    return {"type": "minecraft:biome", "biome_is": list(ids)}


def noise(name, low=-MAX, high=MAX, is_3d=False):
    n = {"type": "minecraft:noise_threshold", "noise": name, "min_threshold": low, "max_threshold": high}
    if is_3d:
        n["is_3d"] = True
    return n


def above(y):
    return {"type": "minecraft:y_above", "anchor": {"absolute": y},
            "surface_depth_multiplier": 0, "add_stone_depth": False}


def water_within(blocks):
    """Not more than `blocks` under the water surface (always true where there is none)."""
    return {"type": "minecraft:water", "offset": -blocks,
            "surface_depth_multiplier": 0, "add_stone_depth": False}


# Gentle lowland ground keeps 7-16 blocks of soil: 4 past the surface depth, plus up to 6.
DEEP_SOIL = {"type": "minecraft:stone_depth", "surface_type": "floor", "offset": 3,
             "add_surface_depth": True, "secondary_depth_range": 6}
LOWLAND = unless(above(SEA + 210))


def patches(*pairs):
    """(condition, block) pairs, first match wins."""
    return [when(c, block(b)) for c, b in pairs]


def ground(top, sub, *, deep=None, mix=(), dry_mix=(), wet_mix=(), steep=None, ceiling="stone", wet=None,
           streaks=()):
    """One ground: `mix` patches then `top` on the surface block (`dry_mix` and `top` only when
    not under water; under water `wet_mix`, then `wet`, or `sub`), `sub` under it to the surface
    depth, `deep` further down on lowland ground, and `streaks` (3-D) through both."""
    floor = []
    if steep:
        floor.append(when(STEEP, block(steep)))
    floor += patches(*streaks)
    floor += patches(*mix)
    floor.append(when(NOT_UNDERWATER, seq(*patches(*dry_mix), block(top))))
    floor += patches(*wet_mix)
    floor.append(block(wet or sub))
    rules = [when(ON_CEILING, block(ceiling)), when(ON_FLOOR, seq(*floor)),
             when(UNDER_FLOOR, seq(*patches(*streaks), block(sub)))]
    if deep:
        rules.append(when(LOWLAND, when(DEEP_SOIL, block(deep))))
    return seq(*rules)


def p(low=-MAX, high=MAX):
    return noise(PATCH, low, high)


def m(low=-MAX, high=MAX):
    return noise(MOSAIC, low, high)


def s3(low=-MAX, high=MAX):
    return noise(STRATA, low, high, is_3d=True)


def h(low=-MAX, high=MAX):
    return noise(HABITAT, low, high)


def stone_depth(n):
    """At most `n` blocks under the floor (0: the floor block itself)."""
    return {"type": "minecraft:stone_depth", "surface_type": "floor", "offset": n,
            "add_surface_depth": False, "secondary_depth_range": 0}


def badlands(top, sub, *, mix=(), dry_mix=()):
    """Java's badlands (EpicHabitatBiomes): `top` (when dry; orange terracotta under water) and
    one `sub` over vanilla's terracotta bands, which also face every steep slope and run 30
    blocks down. `mix` may name BANDS (eroded badlands: bare bands on the open ground)."""
    floor = [when(STEEP, BANDS), *patches(*mix),
             when(NOT_UNDERWATER, seq(*patches(*dry_mix), block(top))), block("orange_terracotta")]
    return seq(when(ON_CEILING, block("red_sandstone")), when(ON_FLOOR, seq(*floor)),
               when(UNDER_FLOOR, seq(when(stone_depth(1), block(sub)), BANDS)),
               when(stone_depth(30), BANDS))


# Banded badlands rock, top to 30 down: the badlands' cliffs.
MESA_ROCK = seq(when(ON_CEILING, block("red_sandstone")), when(stone_depth(30), BANDS))


POWDER = (noise("minecraft:powder_snow", 0.45, 0.58), "powder_snow")

# Habitat soils of the base biomes.
SOILS = {
    "plains": ground("grass_block", "dirt", deep="dirt"),
    "meadow": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.72), "coarse_dirt")]),
    "forest": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.62), "coarse_dirt")]),
    "birch_forest": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.66), "coarse_dirt")]),
    "dark_forest": ground("grass_block", "dirt", deep="dirt",
                          dry_mix=[(p(0.35), "podzol"), (p(high=-0.6), "coarse_dirt")]),
    "pale_garden": ground("grass_block", "dirt", deep="dirt",
                          dry_mix=[(p(0.4), "pale_moss_block"), (p(high=-0.6), "coarse_dirt")]),
    "taiga": ground("grass_block", "dirt", deep="dirt",
                    dry_mix=[(p(0.3), "podzol"), (p(high=-0.5), "coarse_dirt")]),
    "snowy_plains": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.7), "snow_block")]),
    "desert": ground("sand", "sand", deep="sandstone", ceiling="sandstone", steep="sandstone"),
    "savanna": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.3), "coarse_dirt")]),
    "jungle": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.5), "podzol")]),
    "bamboo_jungle": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.05), "podzol")]),
    "swamp": ground("grass_block", "dirt", deep="dirt", wet="mud",
                    dry_mix=[(p(0.35), "mud"), (m(high=-0.6), "clay")], wet_mix=[(h(0.35), "clay")]),
    "grove": ground("snow_block", "dirt", deep="dirt", steep="stone", dry_mix=[POWDER]),
    "snowy_slopes": ground("snow_block", "stone", steep="stone", dry_mix=[POWDER]),
    "jagged_peaks": ground("snow_block", "stone", steep="stone",
                           dry_mix=[(noise("minecraft:packed_ice", 0.0, 0.2), "packed_ice")]),
}

# The families' soils (pass 2): Java's habitat materials and vanilla's surface rules for them.
OLD_GROWTH = ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.55), "coarse_dirt"), (p(-0.3), "podzol")])
WINDSWEPT = ground("grass_block", "dirt", deep="dirt", mix=[(p(0.55), "stone")])
SOILS.update({
    "mangrove_swamp": ground("mud", "mud", deep="dirt", dry_mix=[(p(0.6), "grass_block")]),
    "cherry_grove": ground("grass_block", "dirt", deep="dirt"),
    "old_growth_pine_taiga": OLD_GROWTH,
    "old_growth_spruce_taiga": OLD_GROWTH,
    "mushroom_fields": ground("mycelium", "dirt", deep="dirt"),
    "flower_forest": ground("grass_block", "dirt", deep="dirt"),
    "old_growth_birch_forest": ground("grass_block", "dirt", deep="dirt",
                                      dry_mix=[(p(0.6), "coarse_dirt"), (p(high=-0.7), "podzol")]),
    "windswept_forest": WINDSWEPT,
    "sunflower_plains": ground("grass_block", "dirt", deep="dirt"),
    "ice_spikes": ground("snow_block", "dirt", deep="dirt"),
    "snowy_taiga": ground("grass_block", "dirt", deep="dirt",
                          dry_mix=[(p(0.35), "podzol"), (p(high=-0.55), "coarse_dirt")]),
    "sparse_jungle": ground("grass_block", "dirt", deep="dirt",
                            dry_mix=[(p(0.6), "podzol"), (p(high=-0.65), "coarse_dirt")]),
    "savanna_plateau": ground("grass_block", "dirt", deep="dirt", dry_mix=[(p(0.25), "coarse_dirt")]),
    "windswept_savanna": ground("grass_block", "dirt", deep="dirt", mix=[(p(0.6), "stone")],
                                dry_mix=[(p(0.1), "coarse_dirt")]),
    "badlands": badlands("red_sand", "red_sand"),
    "eroded_badlands": badlands("red_sand", "red_sand", mix=[(p(0.3), BANDS)]),
    "wooded_badlands": badlands("grass_block", "dirt", dry_mix=[(p(0.4), "coarse_dirt")]),
    "windswept_hills": WINDSWEPT,
    "windswept_gravelly_hills": ground("gravel", "gravel", mix=[(p(0.5), "stone")],
                                       dry_mix=[(p(high=-0.55), "grass_block")]),
    "frozen_peaks": ground("snow_block", "stone", steep="packed_ice",
                           dry_mix=[(noise("minecraft:packed_ice", 0.0, 0.2), "packed_ice"),
                                    (noise("minecraft:ice", 0.0, 0.025), "ice")]),
    "stony_peaks": ground("stone", "stone", mix=[(noise("minecraft:calcite", -0.0125, 0.0125), "calcite"),
                                                 (h(0.4), "calcite")]),
    "titan_redwood_valley": ground("grass_block", "dirt", deep="dirt",
                                   dry_mix=[(p(0.3), "podzol"), (p(high=-0.6), "moss_block"),
                                            (m(0.7), "coarse_dirt")]),
    "cloud_canopy_highlands": ground("grass_block", "dirt", deep="dirt",
                                     dry_mix=[(p(0.4), "moss_block"), (p(high=-0.65), "coarse_dirt")]),
})

# The volcanoes' grounds (Java EpicVolcanicRegions: basalt, blackstone, magma; ash as tuff
# and gravel), one biome each.
VOLCANIC = {
    "volcanic_caldera": ground("basalt", "basalt", ceiling="basalt",
                               mix=[(p(0.55), "smooth_basalt"), (h(high=-0.55), "tuff")]),
    "volcanic_caldera_blackstone": ground("blackstone", "blackstone", ceiling="blackstone",
                                          mix=[(p(0.5), "basalt")]),
    "volcanic_caldera_magma": ground("magma_block", "blackstone", ceiling="blackstone",
                                     mix=[(m(0.45), "blackstone")]),
    "volcanic_caldera_ash": ground("tuff", "tuff", ceiling="tuff",
                                   mix=[(p(0.4), "gravel"), (m(high=-0.5), "smooth_basalt")]),
}

# Ground classes, by climate.
CLIFFS = {
    "temperate": ground("stone", "stone", streaks=[(s3(0.45), "andesite"), (s3(high=-0.5), "tuff")],
                        mix=[(p(0.7), "cobblestone")]),
    "cold": ground("stone", "stone", streaks=[(s3(0.5), "calcite"), (s3(high=-0.55), "andesite")],
                   dry_mix=[(p(0.62), "snow_block")]),
    "dry": ground("sandstone", "sandstone", deep="sandstone", ceiling="sandstone",
                  streaks=[(s3(0.4), "smooth_sandstone"), (s3(high=-0.45), "orange_terracotta")]),
    "hot": ground("stone", "stone", streaks=[(s3(0.45), "granite"), (s3(high=-0.55), "terracotta")],
                  dry_mix=[(p(0.55), "coarse_dirt")]),
    "wet": ground("stone", "stone", streaks=[(s3(0.5), "andesite")],
                  mix=[(p(high=-0.55), "mossy_cobblestone")], dry_mix=[(p(0.35), "moss_block")]),
    "mesa": MESA_ROCK,
}
CLIFFS["mangrove"] = CLIFFS["wet"]
SCREE = {
    "temperate": ground("gravel", "gravel", mix=[(p(0.45), "cobblestone"), (p(high=-0.45), "stone"),
                                                 (m(0.55), "andesite")]),
    "cold": ground("gravel", "gravel", mix=[(p(high=-0.5), "stone")], dry_mix=[(p(0.5), "snow_block")]),
    "dry": ground("sand", "sand", deep="sandstone", ceiling="sandstone",
                  mix=[(p(0.4), "sandstone"), (m(0.5), "gravel")]),
    "hot": ground("gravel", "gravel", mix=[(p(high=-0.45), "stone")], dry_mix=[(p(0.4), "coarse_dirt")]),
    "wet": ground("gravel", "gravel", mix=[(p(0.4), "mossy_cobblestone"), (p(high=-0.45), "stone")]),
    "mesa": ground("red_sand", "red_sand", ceiling="red_sandstone",
                   mix=[(p(0.4), "terracotta"), (m(0.5), "gravel")]),
}
SCREE["mangrove"] = SCREE["wet"]
BANKS = {
    "temperate": ground("grass_block", "sand", deep="dirt",
                        mix=[(m(0.35), "sand"), (m(high=-0.5), "clay"), (m(high=-0.1), "gravel")]),
    "cold": ground("gravel", "gravel", mix=[(m(0.35), "sand")]),
    "dry": ground("sand", "sand", deep="sandstone", ceiling="sandstone", mix=[(m(high=-0.5), "gravel")]),
    "hot": ground("sand", "sand", deep="dirt", mix=[(m(high=-0.45), "gravel")], dry_mix=[(m(0.5), "grass_block")]),
    "wet": ground("grass_block", "dirt", deep="dirt", wet="mud",
                  mix=[(m(0.3), "sand"), (m(high=-0.55), "clay"), (m(high=-0.2), "mud")]),
    "mesa": ground("red_sand", "red_sand", ceiling="red_sandstone", mix=[(m(high=-0.5), "gravel")]),
    "mangrove": ground("mud", "mud", deep="dirt", mix=[(m(0.4), "sand"), (m(high=-0.55), "clay")]),
}
RIVERSIDE = {
    "temperate": ground("grass_block", "dirt", deep="dirt",
                        dry_mix=[(p(0.25), "moss_block"), (p(high=-0.35), "coarse_dirt")]),
    "cold": ground("grass_block", "dirt", deep="dirt",
                   dry_mix=[(p(0.3), "podzol"), (p(high=-0.35), "coarse_dirt")]),
    "dry": ground("grass_block", "dirt", deep="sandstone",
                  dry_mix=[(p(high=-0.35), "sand"), (p(high=0.0), "coarse_dirt")]),
    "hot": ground("grass_block", "dirt", deep="dirt",
                  dry_mix=[(p(0.3), "moss_block"), (p(high=-0.4), "coarse_dirt")]),
    "wet": ground("grass_block", "dirt", deep="dirt", wet="mud",
                  dry_mix=[(p(0.3), "mud"), (p(high=-0.35), "moss_block")]),
    "mesa": ground("grass_block", "dirt", deep="dirt",
                   dry_mix=[(p(high=-0.35), "red_sand"), (p(high=0.0), "coarse_dirt")]),
    "mangrove": ground("mud", "mud", deep="dirt", dry_mix=[(p(0.4), "grass_block"), (p(high=-0.5), "moss_block")]),
}
CLASSES = {"cliffs": CLIFFS, "scree": SCREE, "banks": BANKS, "riverside": RIVERSIDE}

BEACH = ground("sand", "sand", deep="sandstone", ceiling="sandstone", mix=[(m(0.72), "gravel")])
STONY_SHORE = ground("sand", "gravel", steep="stone",
                     mix=[(m(high=-0.25), "stone"), (m(high=0.3), "gravel")])
# Java's river clay (EpicHabitatBiomes.material): clay in about one 128-block patch in four.
RIVER_CLAY = (h(0.35), "clay")
RIVER_BED = ground("gravel", "gravel", mix=[RIVER_CLAY, (m(0.3), "sand"), (m(high=-0.55), "clay")])
FROZEN_RIVER_BED = ground("gravel", "gravel", mix=[RIVER_CLAY, (m(0.45), "sand")])


def sea_floor(shallow, middle, deep, sub):
    """Floor by depth under the sea surface: within 30, within 75, deeper."""
    floor = seq(when(water_within(30), seq(*patches(*shallow[1]), block(shallow[0]))),
                when(water_within(75), seq(*patches(*middle[1]), block(middle[0]))),
                seq(*patches(*deep[1]), block(deep[0])))
    return seq(when(ON_CEILING, block("stone")), when(ON_FLOOR, floor), when(UNDER_FLOOR, block(sub)))


OCEAN_FLOOR = sea_floor(("sand", [(m(0.55), "gravel"), (m(high=-0.65), "clay")]),
                        ("sand", [(m(0.25), "gravel")]),
                        ("gravel", [(m(high=-0.6), "clay")]), "sand")
WARM_FLOOR = ground("sand", "sand", deep="sandstone", ceiling="sandstone")
FROZEN_FLOOR = ground("gravel", "gravel", mix=[(m(0.3), "sand")])
COLD_FLOOR = sea_floor(("gravel", [(m(0.3), "sand"), (m(high=-0.65), "clay")]),
                       ("gravel", [(m(0.45), "sand")]),
                       ("gravel", [(m(high=-0.6), "clay")]), "gravel")
LUKEWARM_FLOOR = sea_floor(("sand", [(m(0.7), "gravel")]),
                           ("sand", [(m(0.45), "gravel"), (m(high=-0.6), "clay")]),
                           ("sand", [(m(0.2), "gravel")]), "sand")


# Regional landforms (`src/terrain/landforms`): each region's biomes are
# goudatry:<region>_<material>, in the order of the Rust `Region::ALL` and each
# module's `MATERIALS`. A material's recipe is the Java `EpicChunkGenerator.terrainBlock`
# branch: `top` on the surface block, `layers` [(depth below it, block)], then `below`
# (a block, or "rock" for the region's banded rock) down to `to_depth` under the surface.
# `rock` is (period, [(from, block)], lowest y, highest y): Java's rock(y) on
# floorMod(y, period), each band running from its `from` to the next one's.


def recipe(top, layers=(), below=None, to_depth=0):
    return {"top": top, "layers": list(layers), "below": below, "to_depth": to_depth}


REGIONS = {
    "grand_canyon": {
        "title": "Grand Canyon", "base": "badlands",
        "rock": (104, [(0, "white_terracotta"), (7, "orange_terracotta"), (30, "sandstone"),
                       (35, "terracotta"), (62, "red_terracotta"), (80, "red_sandstone")], -120, 1000),
        "materials": {
            "strata": recipe("red_sand", [(1, "red_sand")], "rock", 512),
            "river": recipe("gravel", [(1, "gravel")], "rock", 512),
        },
    },
    "primeval_basin": {
        "title": "Primeval Basin", "base": "jungle",
        "materials": {
            "moss": recipe("moss_block", [(1, "dirt"), (2, "dirt"), (3, "dirt"), (4, "dirt")]),
            "litter": recipe("coarse_dirt", [(1, "dirt"), (2, "dirt"), (3, "dirt"), (4, "dirt")]),
        },
    },
    "stone_spires": {
        "title": "Stone Spires", "base": "meadow",
        "rock": (96, [(0, "calcite"), (5, "andesite"), (29, "tuff"), (40, "stone")], -200, 1400),
        "materials": {
            "rock": recipe("rock", [], "rock", 512),
            "soil": recipe("grass_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "rock", 512),
            "scree": recipe("gravel", [(1, "gravel"), (2, "gravel")], "rock", 512),
        },
    },
    "thermal_terraces": {
        "title": "Thermal Terraces", "base": "savanna",
        "materials": {
            "calcite": recipe("calcite", [], "calcite", 32),
            "ochre": recipe("orange_terracotta", [], "calcite", 32),
            "yellow": recipe("yellow_terracotta", [], "calcite", 32),
            "pale": recipe("white_terracotta", [], "calcite", 32),
        },
    },
    "fungal_chasm": {
        "title": "Fungal Chasm", "base": "mushroom_fields",
        "rock": (57, [(0, "calcite"), (5, "deepslate"), (19, "tuff")], -400, 1200),
        "materials": {
            "moss": recipe("moss_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "rock", 512),
            "mycelium": recipe("mycelium", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "rock", 512),
            "rock": recipe("rock", [], "rock", 512),
        },
    },
    "storm_coast": {
        "title": "Storm Coast", "base": "stony_shore",
        "materials": {
            "basalt": recipe("basalt", [], "basalt", 32),
            "beach": recipe("gravel", [], "basalt", 32),
            "pool": recipe("blackstone", [], "basalt", 32),
        },
    },
    "dune_sea": {
        "title": "Dune Sea", "base": "desert",
        "materials": {
            "sand": recipe("sand", [(1, "sand"), (2, "sand"), (3, "sand")], "sandstone", 128),
            "salt": recipe("calcite", [(d, "calcite") for d in range(1, 6)], "sandstone", 128),
            "rib": recipe("red_sandstone", [(d, "red_sandstone") for d in range(1, 13)], "sandstone", 128),
            "oasis": recipe("grass_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "sandstone", 128),
            "bed": recipe("sand", [(1, "sand"), (2, "sand"), (3, "sand")], "sandstone", 128),
        },
    },
    "shattered_highlands": {
        "title": "Shattered Highlands", "base": "windswept_hills",
        "rock": (88, [(0, "calcite"), (5, "andesite"), (25, "tuff"), (38, "stone")], -200, 1400),
        "materials": {
            "rock": recipe("rock", [], "rock", 512),
            "soil": recipe("grass_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "rock", 512),
            "scree": recipe("gravel", [(1, "gravel"), (2, "gravel")], "rock", 512),
        },
    },
    "karst_cenotes": {
        "title": "Karst Cenotes", "base": "sparse_jungle",
        "rock": (109, [(0, "stone"), (8, "diorite"), (25, "calcite")], -200, 1200),
        "materials": {
            "rock": recipe("rock", [], "rock", 256),
            "moss": recipe("moss_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "rock", 256),
            "silt": recipe("clay", [(1, "clay"), (2, "clay"), (3, "clay")], "rock", 256),
        },
    },
}


def cap4(top, below, to_depth=12):
    """Java's `y >= surfaceY - 3` caps: `top` for the top four blocks, then `below`."""
    return recipe(top, [(1, top), (2, top), (3, top)], below, to_depth)


# Starfall's own blocks (Java EpicStarfallBasins.cap), declared by src/terrain/blocks.
REGOLITH = "goudatry:starfall_regolith"
REGIONS["starfall_basin"] = {
    "title": "Starfall Basin", "base": "pale_garden",
    "materials": {
        "regolith": recipe(REGOLITH, [], REGOLITH, 12),
        "glass": cap4("goudatry:starfall_glass", REGOLITH),
        "moss": cap4("goudatry:silver_star_moss", REGOLITH),
    },
}


# Second generation.
def capped(top, below, to_depth=12):
    """Java's later regions: the cap block for the top three blocks, then `below`."""
    return recipe(top, [(1, top), (2, top)], below, to_depth)


REGIONS["moonwake"] = {
    "title": "Moonwake Coast", "base": "stony_shore",
    "materials": {
        "rock": capped("basalt", "basalt"),
        "shale": capped("deepslate", "basalt"),
        "moss": capped("moss_block", "basalt"),
        "shingle": capped("gravel", "basalt"),
    },
}


def soiled(top, below, to_depth=12):
    """A grass or moss top over two dirt, then `below`."""
    return recipe(top, [(1, "dirt"), (2, "dirt")], below, to_depth)


REGIONS["thunderroot"] = {
    "title": "Thunderroot Escarpment", "base": "windswept_hills",
    "materials": {
        "rock": capped("basalt", "basalt"),
        "trail": capped("tuff", "basalt"),
        "moss": soiled("moss_block", "basalt"),
        "copper": capped("copper_ore", "basalt"),
        "silt": capped("clay", "basalt"),
        "grass": soiled("grass_block", "basalt"),
    },
}
REGIONS["hollowmoon"] = {
    "title": "Hollowmoon Highlands", "base": "meadow",
    "materials": {
        "limestone": capped("smooth_sandstone", "smooth_sandstone"),
        "chalk": capped("calcite", "smooth_sandstone"),
        "path": capped("tuff", "smooth_sandstone"),
        "grass": soiled("grass_block", "smooth_sandstone"),
        "clay": capped("clay", "smooth_sandstone"),
    },
}


REGIONS["ember_orchard"] = {
    "title": "Ember Orchard", "base": "savanna",
    "materials": {
        "basalt": capped("smooth_basalt", "smooth_basalt"),
        "ash": capped("tuff", "smooth_basalt"),
        "grass": soiled("grass_block", "smooth_basalt"),
        "magma": capped("magma_block", "smooth_basalt"),
    },
}
REGIONS["mirrorglass"] = {
    "title": "Mirrorglass Reach", "base": "meadow",
    "materials": {
        "slate": capped("tuff", "tuff"),
        "trail": capped("polished_andesite", "tuff"),
        "grass": soiled("grass_block", "tuff"),
        "silt": capped("clay", "tuff"),
        "shingle": capped("calcite", "tuff"),
    },
}


# Cosmic and Frontier hold several kinds of region each: per-material vanilla bases and
# names. Their own blocks (Java EpicCosmicRegions.cap, EpicFrontierRegions.cap) are
# declared by src/terrain/blocks.
def kinds(table):
    return {m: k for k, ms in table.items() for m in ms}


COSMIC_KINDS = {("stony_peaks", "Tempest Crown"): ["tempest_stone", "fulgurite"],
                ("cherry_grove", "Violet Drift"): ["drift_stone", "anchor_crystal"],
                ("pale_garden", "Eclipse Gardens"): ["eclipse_grass", "eclipse_calcite"],
                ("meadow", "Aurora Reach"): ["aurora_opal", "null_prism"]}
TEMPEST = "goudatry:tempest_stone"
DRIFT = "goudatry:drift_stone"
OPAL = "goudatry:aurora_opalstone"
REGIONS["cosmic"] = {
    "title": "Cosmic", "base": "meadow",
    "kinds": kinds(COSMIC_KINDS),
    "materials": {
        "tempest_stone": recipe(TEMPEST, [], TEMPEST, 12),
        "fulgurite": cap4("goudatry:charged_fulgurite", TEMPEST),
        "drift_stone": recipe(DRIFT, [], DRIFT, 12),
        "anchor_crystal": cap4("goudatry:anchor_crystal", DRIFT),
        "eclipse_grass": recipe("grass_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "stone", 12),
        "eclipse_calcite": recipe("calcite", [], "calcite", 12),
        "aurora_opal": recipe(OPAL, [], OPAL, 12),
        "null_prism": cap4("goudatry:null_prism_ore", OPAL),
    },
}
FRONTIER_KINDS = {("ice_spikes", "Cometveil Tundra"): ["comet_froststone", "rime_crystal"],
                  ("flower_forest", "Resonant Wilds"): ["resonant_moss", "resonant_crystal"]}
FROSTSTONE = "goudatry:comet_froststone"
REGIONS["frontier"] = {
    "title": "Frontier", "base": "meadow",
    "kinds": kinds(FRONTIER_KINDS),
    "materials": {
        "comet_froststone": recipe(FROSTSTONE, [], FROSTSTONE, 12),
        "rime_crystal": cap4("goudatry:rime_crystal", FROSTSTONE),
        "resonant_moss": recipe("moss_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "stone", 12),
        "resonant_crystal": cap4("goudatry:resonant_crystal", "stone"),
    },
}


def region_base(spec, mat):
    """The vanilla biome a region biome copies, and its name."""
    kind = spec.get("kinds", {}).get(mat)
    return kind if kind else (spec["base"], spec["title"])


def region_group(name, mat):
    """A region biome's group: its Cosmic or Frontier kind (`violet_drift`), else its region."""
    kind = REGIONS[name].get("kinds", {}).get(mat)
    return kind[1].lower().replace(" ", "_") if kind else name


# ---------------------------------------------------------------------------------------------
# The Java region biomes' look and life
#
# Each region biome takes from its Java region biome
# (resources/data/goudatry/worldgen/biome/<java>.json of the Java mod): precipitation,
# temperature and downfall; water, grass and foliage colours; the sky, fog, water-fog, cloud,
# star and sky-light attributes; the creature spawn chance; and spawns, category by category
# (a category the Java biome doesn't list keeps the vanilla base's, so a region whose Java
# biome named only its animals still has its monsters). Ambient particles are never copied
# (no vanilla 2-D particles). Converted to the 26.3 format: hex colours, the sky, fog and
# water-fog colours as attributes, spawns in `gameplay/natural_mob_spawns`.
# ---------------------------------------------------------------------------------------------

def java_biome(climate, colors, visuals, spawn_chance, spawns):
    """climate (precipitation, temperature, downfall); colors (effects); visuals (attributes
    under minecraft:visual/); spawns {category: [(entity, weight, min, max)]}."""
    return {"climate": climate, "colors": colors, "visuals": visuals,
            "spawn_chance": spawn_chance, "spawns": spawns}


JAVA_BIOMES = {
    "grand_canyon_region": java_biome((False, 1.9, 0.0), {'water_color': '#3f76e4', 'foliage_color': '#90814d', 'grass_color': '#a09b66'},
        {'sky_color': '#78a7ff', 'fog_color': '#c0c0c0', 'water_fog_color': '#040725'},
        0.1, {'creature': [('armadillo', 6, 1, 2)]}),
    "primeval_fern_basin": java_biome((True, 1.15, 0.95), {'water_color': '#3598a2', 'foliage_color': '#379845', 'grass_color': '#59b259'},
        {'sky_color': '#78a7ff', 'fog_color': '#abd8af', 'water_fog_color': '#040725'},
        0.1, {'creature': [('parrot', 40, 1, 2)]}),
    "stone_spire_uplands": java_biome((True, 0.65, 0.65), {'water_color': '#3f76e4', 'foliage_color': '#619961', 'grass_color': '#79c05a'},
        {'sky_color': '#78a7ff', 'fog_color': '#bbbbbb', 'water_fog_color': '#040725'},
        0.1, {'creature': [('sheep', 12, 4, 4), ('pig', 10, 4, 4), ('chicken', 10, 4, 4), ('cow', 8, 4, 4), ('llama', 5, 4, 6)]}),
    "geothermal_terraces": java_biome((True, 1.5, 0.25), {'water_color': '#42c8c4', 'foliage_color': '#8ba95a', 'grass_color': '#9ab86b'},
        {'fog_color': '#cbdcda', 'water_fog_color': '#46c2b4', 'sky_color': '#78a7ff'},
        0.1, {}),
    "fungal_chasms": java_biome((True, 0.7, 0.85), {'water_color': '#41756e', 'foliage_color': '#68af53', 'grass_color': '#6ea666'},
        {'fog_color': '#64886d', 'sky_color': '#7e8bc9', 'water_fog_color': '#46c0c5'},
        0.1, {'creature': [('mooshroom', 8, 4, 8)]}),
    "storm_coast": java_biome((True, 0.45, 0.8), {'water_color': '#345b5d', 'foliage_color': '#8ba95a', 'grass_color': '#9ab86b'},
        {'fog_color': '#99a4b2', 'sky_color': '#6b7c8a', 'water_fog_color': '#46c0c5'},
        0.1, {'water_ambient': [('cod', 15, 3, 6), ('salmon', 15, 1, 5)], 'water_creature': [('squid', 3, 1, 4), ('nautilus', 2, 1, 1)]}),
    "dune_seas": java_biome((False, 1.8, 0.0), {'water_color': '#40c8bc', 'foliage_color': '#58b157', 'grass_color': '#60a942'},
        {'fog_color': '#d7dda5', 'sky_color': '#78a7ff', 'water_fog_color': '#46c0c5'},
        0.1, {'creature': [('rabbit', 12, 2, 3), ('camel', 1, 1, 1)]}),
    "salt_basins": java_biome((False, 1.8, 0.0), {'water_color': '#40c8bc', 'foliage_color': '#58b157', 'grass_color': '#60a942'},
        {'fog_color': '#e1e2d6', 'sky_color': '#78a7ff', 'water_fog_color': '#46c0c5'},
        0.1, {}),
    "shattered_highlands": java_biome((True, 0.55, 0.65), {'water_color': '#40c8bc', 'foliage_color': '#879c69', 'grass_color': '#90bd6b'},
        {'fog_color': '#b4d0c4', 'sky_color': '#78a7ff', 'water_fog_color': '#46c0c5'},
        0.1, {'creature': [('sheep', 12, 4, 4), ('pig', 10, 4, 4), ('chicken', 10, 4, 4), ('cow', 8, 4, 4), ('llama', 5, 4, 6)]}),
    "limestone_karst": java_biome((True, 0.74, 0.85), {'water_color': '#456a86', 'foliage_color': '#5abf35', 'grass_color': '#75c946'},
        {'fog_color': '#a9d9c2', 'sky_color': '#78a7ff', 'water_fog_color': '#46c0c5'},
        0.1, {'creature': [('goat', 5, 1, 3)]}),
    "cenote_gardens": java_biome((True, 0.81, 0.94), {'water_color': '#39c8f6', 'foliage_color': '#48005a', 'grass_color': '#5cea21'},
        {'fog_color': '#a9d9c2', 'sky_color': '#78a7ff', 'water_fog_color': '#46c0c5'},
        0.1, {'axolotls': [('axolotl', 10, 4, 6)], 'water_ambient': [('tropical_fish', 25, 8, 8)]}),
    "starfall_basin": java_biome((False, 0.42, 0), {'water_color': '#7768aa', 'foliage_color': '#cbd8e8', 'grass_color': '#b6b6d2'},
        {'fog_color': '#56527c', 'sky_color': '#33375f', 'water_fog_color': '#322b55'},
        0.015, {'creature': [('sheep', 1, 1, 1)], 'monster': [('enderman', 4, 1, 2), ('skeleton', 10, 2, 3)], 'ambient': [('bat', 2, 1, 2)]}),
    "moonwake_coast": java_biome((True, 0.53, 0.78), {'water_color': '#24867f', 'foliage_color': '#647468', 'grass_color': '#717a6a'},
        {'fog_color': '#899fb1', 'sky_color': '#819ac9', 'water_fog_color': '#26c943'},
        0.06, {'ambient': [('bat', 6, 1, 2)], 'water_ambient': [('cod', 11, 2, 4), ('salmon', 7, 1, 3)], 'water_creature': [('squid', 3, 1, 2)]}),
    "thunderroot_escarpment": java_biome((False, 0.47, 0), {'water_color': '#386079', 'grass_color': '#636969', 'foliage_color': '#596555'},
        {'fog_color': '#3f485b', 'sky_color': '#414e68', 'cloud_color': '#ff3c4658', 'water_fog_color': '#19473f'},
        0.016, {'creature': [('fox', 1, 1, 1)], 'monster': [('skeleton', 6, 1, 2)]}),
    "hollowmoon_highlands": java_biome((False, 0.51, 0), {'water_color': '#467592', 'grass_color': '#808b8a', 'foliage_color': '#746ba0'},
        {'fog_color': '#6e779c', 'sky_color': '#4b4266', 'cloud_color': '#ffc5c6db', 'water_fog_color': '#262c55'},
        0.008, {'creature': [('goat', 1, 1, 1)]}),
    "ember_orchard": java_biome((False, 0.95, 0), {'water_color': '#547c2e', 'grass_color': '#888f3a', 'foliage_color': '#a86c3c'},
        {'fog_color': '#78524c', 'sky_color': '#857447', 'cloud_color': '#ffcf9e77', 'water_fog_color': '#2e041e'},
        0.015, {'creature': [('pig', 1, 1, 1)]}),
    "mirrorglass_reach": java_biome((False, 0.61, 0.14), {'water_color': '#41bd98', 'grass_color': '#708b92', 'foliage_color': '#647c89'},
        {'fog_color': '#76b295', 'sky_color': '#5a918f', 'cloud_color': '#ffb8d6cd', 'water_fog_color': '#172b5a'},
        0.009, {'water_ambient': [('tropical_fish', 2, 1, 3)], 'creature': [('frog', 1, 1, 1)]}),
    "tempest_crown": java_biome((False, 0.42, 0), {'water_color': '#4a3f72', 'grass_color': '#444755', 'foliage_color': '#52506a'},
        {'fog_color': '#2c243a', 'sky_color': '#332644', 'cloud_color': '#ff352841', 'water_fog_color': '#292439'},
        0.01, {'creature': [('goat', 1, 1, 1)], 'monster': [('skeleton', 10, 2, 3), ('zombie', 7, 2, 3)], 'ambient': [('bat', 2, 1, 2)]}),
    "violet_drift": java_biome((False, 0.42, 0), {'water_color': '#6e87cf', 'grass_color': '#9c87b1', 'foliage_color': '#8aa4c6'},
        {'fog_color': '#b8a2d5', 'sky_color': '#78659c', 'cloud_color': '#bfa999cb', 'water_fog_color': '#655680'},
        0.02, {'creature': [('parrot', 1, 1, 1)], 'monster': [('enderman', 7, 1, 2)], 'ambient': [('bat', 2, 1, 2)]}),
    "eclipse_gardens": java_biome((False, 0.42, 0), {'water_color': '#a0a8f0', 'grass_color': '#b6b6d4', 'foliage_color': '#dfe9f2'},
        {'fog_color': '#8d92bf', 'sky_color': '#333653', 'sun_angle': 85.0, 'moon_angle': 85.0, 'star_brightness': 0.65, 'sky_light_color': '#d8d4ff', 'sky_light_factor': 0.75, 'cloud_color': '#aa52516f', 'water_fog_color': '#707098'},
        0.045, {'creature': [('rabbit', 2, 1, 1), ('sheep', 5, 1, 2), ('chicken', 4, 1, 2)], 'ambient': [('bat', 2, 1, 2)]}),
    "aurora_reach": java_biome((False, 0.42, 0), {'water_color': '#80d5ce', 'grass_color': '#accec4', 'foliage_color': '#bbdacd'},
        {'fog_color': '#a2c9db', 'sky_color': '#506f8c', 'star_brightness': 0.55, 'cloud_color': '#99b0d8d9', 'water_fog_color': '#578c9a'},
        0.01, {'monster': [('enderman', 5, 1, 2)], 'ambient': [('bat', 2, 1, 2)]}),
    "cometveil_tundra": java_biome((False, 0.0, 0), {'water_color': '#6aacc5', 'grass_color': '#729c9a', 'foliage_color': '#95d2c9'},
        {'fog_color': '#6b8ca9', 'sky_color': '#182340', 'star_brightness': 0.8, 'cloud_color': '#cc8eb6c7', 'water_fog_color': '#264861'},
        0.025, {'creature': [('fox', 1, 1, 1)], 'monster': [('stray', 10, 2, 3)], 'ambient': [('bat', 2, 1, 2)]}),
    "resonant_wilds": java_biome((False, 0.55, 0), {'water_color': '#9975b8', 'grass_color': '#8e79a5', 'foliage_color': '#e6a8bb'},
        {'fog_color': '#876b97', 'sky_color': '#463157', 'star_brightness': 0.4, 'cloud_color': '#bb795d8d', 'water_fog_color': '#50345b'},
        0.035, {'creature': [('fox', 3, 1, 1), ('wolf', 2, 1, 2), ('chicken', 3, 1, 2)], 'monster': [('spider', 7, 2, 3), ('skeleton', 5, 1, 2)], 'ambient': [('bat', 2, 1, 2)]}),
}

# The Java biome of each region group, or of one region biome (Java's salt basins and cenote
# gardens were biomes of their own inside the dunes and the karst).
REGION_LOOKS = {
    "grand_canyon": "grand_canyon_region", "primeval_basin": "primeval_fern_basin",
    "stone_spires": "stone_spire_uplands", "thermal_terraces": "geothermal_terraces",
    "fungal_chasm": "fungal_chasms", "storm_coast": "storm_coast", "dune_sea": "dune_seas",
    "dune_sea_salt": "salt_basins", "shattered_highlands": "shattered_highlands",
    "karst_cenotes": "limestone_karst", "karst_cenotes_silt": "cenote_gardens",
    "starfall_basin": "starfall_basin", "moonwake": "moonwake_coast",
    "thunderroot": "thunderroot_escarpment", "hollowmoon": "hollowmoon_highlands",
    "ember_orchard": "ember_orchard", "mirrorglass": "mirrorglass_reach",
    "tempest_crown": "tempest_crown", "violet_drift": "violet_drift",
    "eclipse_gardens": "eclipse_gardens", "aurora_reach": "aurora_reach",
    "cometveil_tundra": "cometveil_tundra", "resonant_wilds": "resonant_wilds",
}
PARTICLES = ("minecraft:visual/ambient_particles",)

# The Java provinces (pass 2): biomes of GoudaTry's own (Java EpicMegaBiomeRegions,
# EpicArcticRegions, EpicVolcanicRegions), each a copy of a sensible vanilla base with the Java
# biome's look and spawns (`JAVA_BIOMES`), in the order of `FAMILIES` in src/terrain/biomes.rs
# after `HABITATS`. Their vegetation stays the base's (vanilla) until pass 3 replaces it. Like
# the region biomes they join their base's tags but no surface-structure tags.
JAVA_BIOMES.update({
    "titan_redwood_valley": java_biome((True, 0.57, 0.87), {'water_color': '#3f76e4', 'foliage_color': '#447f62', 'grass_color': '#5faa56'},
        {'sky_color': '#79a6ff', 'fog_color': '#c0d8ff', 'water_fog_color': '#050533'},
        0.1, {'creature': [('sheep', 12, 4, 4), ('pig', 10, 4, 4), ('chicken', 10, 4, 4), ('cow', 8, 4, 4), ('wolf', 8, 4, 4), ('rabbit', 4, 2, 3), ('fox', 8, 2, 4)]}),
    "cloud_canopy_highlands": java_biome((True, 0.54, 0.96), {'water_color': '#3598a2', 'foliage_color': '#385532', 'grass_color': '#45925a'},
        {'sky_color': '#72be25', 'fog_color': '#a0a069', 'water_fog_color': '#040725'},
        0.1, {'creature': [('sheep', 12, 4, 4), ('pig', 10, 4, 4), ('chicken', 10, 4, 4), ('cow', 8, 4, 4), ('wolf', 5, 4, 4)]}),
    "colossal_arctic": java_biome((True, 0.0, 0.55), {'water_color': '#2e609d', 'foliage_color': '#808080', 'grass_color': '#959595'},
        {'fog_color': '#b0ccd5', 'sky_color': '#9db9c9', 'water_fog_color': '#0b2844'},
        0.1, {'creature': [('polar_bear', 1, 1, 2)], 'water_ambient': [('salmon', 15, 1, 5)], 'water_creature': [('squid', 1, 1, 4), ('nautilus', 2, 1, 1)]}),
    "volcanic_caldera": java_biome((False, 1.6, 0.0), {'water_color': '#456d61', 'foliage_color': '#795b53', 'grass_color': '#795b53'},
        {'fog_color': '#29272b', 'sky_color': '#423b3a', 'fog_start_distance': 48.0, 'fog_end_distance': 384.0,
         'sky_fog_end_distance': 384.0, 'water_fog_color': '#040725'},
        0.1, {}),
})


def province(base, title, look):
    return {"base": base, "title": title, "look": look}


PROVINCES = {
    # Old-growth spruce for the giant trees, podzol and mossy boulders (Java: own redwoods).
    "titan_redwood_valley": province("old_growth_spruce_taiga", "Titan Redwood Valley", "titan_redwood_valley"),
    # Dark forest for a closed broadleaf canopy (Java: own cloud-canopy giants).
    "cloud_canopy_highlands": province("dark_forest", "Cloud Canopy Highlands", "cloud_canopy_highlands"),
    # Deep frozen ocean: polar bears, vanilla icebergs (until the Java ones are ported).
    "colossal_arctic": province("deep_frozen_ocean", "Colossal Arctic", "colossal_arctic"),
    # Stony peaks: no trees or animals; vegetation fails on the volcanic rock anyway.
    "volcanic_caldera": province("stony_peaks", "Volcanic Caldera", "volcanic_caldera"),
    "volcanic_caldera_blackstone": province("stony_peaks", "Volcanic Caldera Blackstone", "volcanic_caldera"),
    "volcanic_caldera_magma": province("stony_peaks", "Volcanic Caldera Magma", "volcanic_caldera"),
    "volcanic_caldera_ash": province("stony_peaks", "Volcanic Caldera Ash", "volcanic_caldera"),
}


def no_particles(biome):
    for k in PARTICLES:
        biome.get("attributes", {}).pop(k, None)


def apply_look(biome, java):
    """Give a region biome copy its Java biome's look and spawns (see above)."""
    biome["has_precipitation"], biome["temperature"], biome["downfall"] = java["climate"]
    biome["effects"].update(java["colors"])
    attrs = biome.setdefault("attributes", {})
    for k, v in java["visuals"].items():
        attrs[f"minecraft:visual/{k}"] = v
    attrs["minecraft:gameplay/creature_world_gen_spawn_probability"] = java["spawn_chance"]
    if java["spawns"]:
        spawns = attrs.setdefault("minecraft:gameplay/natural_mob_spawns",
                                  {"argument": {"spawn_costs": {}, "spawns_by_category": {}},
                                   "modifier": "overlay"})
        by_category = spawns["argument"]["spawns_by_category"]
        for category, entries in java["spawns"].items():
            by_category[category] = [
                {"type": f"minecraft:{e}",
                 "count": lo if lo == hi else {"type": "minecraft:uniform", "max_inclusive": hi, "min_inclusive": lo},
                 "weight": w}
                for e, w, lo, hi in entries]
    no_particles(biome)
    biome["attributes"] = dict(sorted(attrs.items()))


def region_biomes():
    return [f"{r}_{m}" for r, spec in REGIONS.items() for m in spec["materials"]]


def depth(n):
    """The block `n` under the surface (0: the surface block itself), counting down from air."""
    return {"type": "minecraft:stone_depth", "surface_type": "floor", "offset": n,
            "add_surface_depth": False, "secondary_depth_range": 0}


def rock_rule(rock):
    """The banded rock, laid out in old-world heights (Java's phase) and raised with the world."""
    period, bands, low, high = rock
    rules = []
    for k in range(high // period, low // period - 1, -1):
        for start, name in reversed(bands):
            old = k * period + start
            if low <= old <= high:
                rules.append(when(above(y(old)), block(name)))
    return seq(*rules)


def region_ground(spec, r):
    # A "rock" top is the banded rock itself, from the surface block down.
    near = [] if r["top"] == "rock" else [when(depth(0), block(r["top"]))]
    near += [when(depth(d), block(b)) for d, b in r["layers"]]
    rules = [when({"type": "minecraft:above_preliminary_surface"}, seq(*near))] if near else []
    if r["below"] == "rock":
        rules.append(when(depth(r["to_depth"]), "goudatry:overworld/regions/" + spec["_name"] + "_bands"))
    elif r["below"]:
        rules.append(when(depth(r["to_depth"]), block(r["below"])))
    return seq(*rules)


def surface_rules():
    """Write our noises and the `goudatry:overworld` rule tree; answer how many files."""
    for name, params in NOISES.items():
        dump(f"data/goudatry/worldgen/noise/{name}.json", params)

    rule = "data/goudatry/worldgen/material_rule/overworld"
    files = OnceDict()

    def put(path, tree):
        files[path] = tree
        return f"goudatry:overworld/{path}"

    def g(*ids):
        return biomes(*[f"goudatry:{i}" for i in ids])

    branches = [
        when(g("warm_ocean"), put("ground/warm_sea_floor", WARM_FLOOR)),
        when(g("frozen_ocean", "deep_frozen_ocean", "colossal_arctic"), put("ground/frozen_sea_floor", FROZEN_FLOOR)),
        when(g("cold_ocean", "deep_cold_ocean"), put("ground/cold_sea_floor", COLD_FLOOR)),
        when(g("lukewarm_ocean", "deep_lukewarm_ocean"), put("ground/lukewarm_sea_floor", LUKEWARM_FLOOR)),
        when(g("ocean", "deep_ocean"), put("ground/sea_floor", OCEAN_FLOOR)),
        when(g("river"), put("ground/river_bed", RIVER_BED)),
        when(g("frozen_river"), put("ground/frozen_river_bed", FROZEN_RIVER_BED)),
        when(g("beach", "snowy_beach"), put("ground/beach", BEACH)),
        when(g("stony_shore"), put("ground/stony_shore", STONY_SHORE)),
    ]
    for cls, palettes in CLASSES.items():
        for climate, tree in palettes.items():
            members = [f"{b}_{cls}" for b in ALL_LAND if CLIMATE[b] == climate]
            branches.append(when(g(*members), put(f"ground/{cls}_{climate}", tree)))
    for b in ALL_LAND:
        branches.append(when(g(b), put(f"ground/{b}", SOILS[b])))
    for b, tree in VOLCANIC.items():
        branches.append(when(g(b), put(f"ground/{b}", tree)))
    files["ground"] = seq(*branches)

    regions = []
    for name, spec in REGIONS.items():
        spec["_name"] = name
        if "rock" in spec:
            # Not `_rock`: several regions have a material named "rock", whose rule
            # would overwrite this one and then run itself (a cyclic material rule).
            files[f"regions/{name}_bands"] = rock_rule(spec["rock"])
        for mat, r in spec["materials"].items():
            regions.append(when(g(f"{name}_{mat}"), put(f"regions/{name}_{mat}", region_ground(spec, r))))
    files["regions"] = seq(*regions)

    files[""] = seq(
        "minecraft:bedrock_floor",
        "goudatry:overworld/copper_ore_vein",
        "goudatry:overworld/iron_ore_vein",
        when(g(*region_biomes()), "goudatry:overworld/regions"),
        when({"type": "minecraft:above_preliminary_surface"}, "goudatry:overworld/ground"),
        "goudatry:overworld/underground",
    )
    check_rule_cycles(files)
    for path, tree in files.items():
        dump(f"{rule}/{path}.json" if path else f"{rule}.json", tree)
    return len(files)


class OnceDict(dict):
    """A dict that refuses to overwrite a key: two rules with one file name is a bug."""

    def __setitem__(self, key, value):
        if key in self:
            raise SystemExit(f"Two material rules both want the file overworld/{key}")
        super().__setitem__(key, value)


def check_rule_cycles(files):
    """Stops if a rule of the `goudatry:overworld` tree runs itself, directly or through others.
    The game refuses such a tree ("cyclic material rule") when a world loads."""
    prefix = "goudatry:overworld"

    def refs(node, out):
        if isinstance(node, str):
            if node == prefix or node.startswith(prefix + "/"):
                out.add(node[len(prefix) + 1:] if node != prefix else "")
        elif isinstance(node, dict):
            for v in node.values():
                refs(v, out)
        elif isinstance(node, list):
            for v in node:
                refs(v, out)

    graph = {}
    for path, tree in files.items():
        graph[path] = set()
        refs(tree, graph[path])
    state = {}

    def visit(path, trail):
        state[path] = "open"
        for nxt in sorted(graph.get(path, ())):
            if state.get(nxt) == "open":
                loop = trail[trail.index(nxt):] + [nxt]
                raise SystemExit("Cyclic material rule: " + " -> ".join(f"{prefix}/{p}" for p in loop))
            if nxt not in state and nxt in graph:
                visit(nxt, trail + [nxt])
        state[path] = "done"

    for path in sorted(graph):
        if path not in state:
            visit(path, [path])


def print_strips(load):
    """The family strip table: each family's roots, and the copied biomes that carry them."""
    bases = sorted(set(COPIES) | {p["base"] for p in PROVINCES.values()}
                   | {region_base(s, m)[0] for s in REGIONS.values() for m in s["materials"]})
    features = {b: {f.removeprefix("minecraft:") for step in load(f"data/minecraft/worldgen/biome/{b}.json")["features"]
                    for f in step} for b in bases}
    for fam, roots in FAMILIES.items():
        on = "ON " if fam in BASE_STRIPS else "off"
        print(f"{on} {fam}: {', '.join(roots)}")
        for r in roots:
            where = [b for b in bases if r in features[b]]
            print(f"      {r}: {', '.join(where) if where else '(in no copied biome)'}")


def check_families():
    """The family lists against src/terrain/biomes.rs (`LAND`, `FAMILIES`, `FAMILY_LAND`), and
    every family's climate, soil, look and base; answer the problems."""
    problems = []
    with open(os.path.join(ROOT, "src/terrain/biomes.rs"), encoding="utf-8") as f:
        rs = f.read()

    def array(name, kind):
        found = re.search(rf"pub const {name}: &\[{kind}\] = &\[(.*?)\];", rs, re.S)
        if not found:
            problems.append(f"biomes.rs: no {name}")
            return ""
        return found.group(1)

    bases = re.findall(r'"goudatry:([a-z_]+)"', array("BIOMES", "&str"))
    land = [bases[int(i)] for i in re.findall(r"\d+", array("LAND", "u16"))]
    if land != LAND:
        problems.append(f"LAND differs from biomes.rs: {land}")
    families = re.findall(r'"goudatry:([a-z_]+)"', array("FAMILIES", "&str"))
    if families != HABITATS + list(PROVINCES):
        problems.append(f"HABITATS + PROVINCES differ from FAMILIES in biomes.rs: {families}")
    family_land = [re.sub(r"(?<!^)(?=[A-Z])", "_", n).lower()
                   for n in re.findall(r"Family::(\w+)", array("FAMILY_LAND", "Family"))]
    if family_land != FAMILY_LAND:
        problems.append(f"FAMILY_LAND differs from biomes.rs: {family_land}")
    for b in ALL_LAND:
        if b not in CLIMATE:
            problems.append(f"CLIMATE: no climate for {b}")
        if b not in SOILS:
            problems.append(f"SOILS: no soil for {b}")
    for b in FAMILY_LAND:
        if b not in HABITATS and b not in PROVINCES:
            problems.append(f"FAMILY_LAND: {b} is no family")
    for b, spec in PROVINCES.items():
        if spec["look"] not in JAVA_BIOMES:
            problems.append(f"PROVINCES {b}: no Java look {spec['look']}")
    for b in VOLCANIC:
        if b not in PROVINCES:
            problems.append(f"VOLCANIC: {b} is no province")
    return problems


def check(names, load):
    """Stop unless everything the data names exists (see the module doc); answer a summary."""
    # Registry ids by folder: worldgen/<registry>/<path> -> ("worldgen/<registry>", "minecraft:<path>").
    jar_ids = {}
    for n in names:
        if n.startswith("data/minecraft/worldgen/") and n.endswith(".json"):
            parts = n[len("data/minecraft/"):-len(".json")].split("/")
            jar_ids.setdefault("/".join(parts[:2]), set()).add("minecraft:" + "/".join(parts[2:]))
    blocks = {f"minecraft:{n[len('assets/minecraft/blockstates/'):-len('.json')]}" for n in names
              if n.startswith("assets/minecraft/blockstates/") and n.endswith(".json")} | MOD_BLOCKS
    ours = {}
    for path in OUT:
        if path.startswith("data/goudatry/worldgen/"):
            parts = path[len("data/goudatry/"):-len(".json")].split("/")
            ours.setdefault("/".join(parts[:2]), set()).add("goudatry:" + "/".join(parts[2:]))
    on_disk = os.path.join(ROOT, "data/goudatry/worldgen/noise_settings")
    for kind in ("noise", "biome", "material_rule"):
        ours.setdefault(f"worldgen/{kind}", set())

    def exists(kind, ident):
        return ident in jar_ids.get(kind, set()) or ident in ours.get(kind, set())

    problems = []
    counts = {"blocks": set(), "features": set(), "rules": set(), "entities": set()}

    def walk_rule(node, where, key=None):
        if isinstance(node, str):
            if key in ("then_run", "sequence", None):
                counts["rules"].add(node)
                if not exists("worldgen/material_rule", node):
                    problems.append(f"{where}: no material rule {node}")
            elif key in ("if_true", "invert"):
                if not exists("worldgen/material_condition", node):
                    problems.append(f"{where}: no material condition {node}")
            return
        if isinstance(node, list):
            for v in node:
                walk_rule(v, where, key)
            return
        if not isinstance(node, dict):
            return
        t = node.get("type")
        if t == "minecraft:block":
            state = node["result_state"]
            name = state if isinstance(state, str) else state["Name"]
            counts["blocks"].add(name)
            if name.split("[")[0] not in blocks:
                problems.append(f"{where}: no block {name}")
        elif t == "minecraft:noise_threshold":
            if not exists("worldgen/noise", node["noise"]):
                problems.append(f"{where}: no noise {node['noise']}")
        elif t == "minecraft:biome":
            ids = node["biome_is"] if isinstance(node["biome_is"], list) else [node["biome_is"]]
            for b in ids:
                if not exists("worldgen/biome", b):
                    problems.append(f"{where}: no biome {b}")
        for k, v in node.items():
            if k not in ("type", "result_state", "noise", "biome_is", "surface_type", "anchor"):
                walk_rule(v, where, k)

    entity_names = load("assets/minecraft/lang/en_us.json")
    for path, obj in OUT.items():
        if path.startswith("data/goudatry/worldgen/material_rule/"):
            walk_rule(obj, path, None)
        elif path.startswith("data/goudatry/worldgen/biome/"):
            for step in obj["features"]:
                for f in step:
                    counts["features"].add(f)
                    if not exists("worldgen/placed_feature", f):
                        problems.append(f"{path}: no placed feature {f}")
            carvers = obj.get("carvers", [])
            for c in [carvers] if isinstance(carvers, str) else carvers:
                if not exists("worldgen/configured_carver", c) and not exists("worldgen/carver", c):
                    problems.append(f"{path}: no carver {c}")
            spawns = obj.get("attributes", {}).get("minecraft:gameplay/natural_mob_spawns")
            for entries in (spawns or {}).get("argument", {}).get("spawns_by_category", {}).values():
                for e in entries:
                    counts["entities"].add(e["type"])
                    if f"entity.minecraft.{e['type'].removeprefix('minecraft:')}" not in entity_names:
                        problems.append(f"{path}: no entity {e['type']}")
            for k in PARTICLES:
                if k in obj.get("attributes", {}):
                    problems.append(f"{path}: ambient particles")
    # The noise settings (hand-written) name our rule tree.
    if os.path.isdir(on_disk):
        for n in os.listdir(on_disk):
            with open(os.path.join(on_disk, n), encoding="utf-8") as f:
                rule = json.load(f).get("surface_rule")
            if rule is not None:
                walk_rule(rule, f"noise_settings/{n}", None)
    # Every family root and strip entry names a real vanilla feature.
    placed = {i.removeprefix("minecraft:") for i in jar_ids.get("worldgen/placed_feature", set())}
    for fam, roots in FAMILIES.items():
        for r in roots:
            if r not in placed:
                problems.append(f"family {fam}: no placed feature minecraft:{r}")
    for fam in BASE_STRIPS:
        if fam not in FAMILIES:
            problems.append(f"BASE_STRIPS: no family {fam}")
    groups = {region_group(r, m) for r, s in REGIONS.items() for m in s["materials"]}
    for g, entries in REGION_STRIPS.items():
        if g not in groups:
            problems.append(f"REGION_STRIPS: no region group {g}")
        for e in entries:
            if e.startswith("@") and e[1:] not in FAMILIES:
                problems.append(f"REGION_STRIPS {g}: no family {e}")
    for g in groups:
        if g not in REGION_LOOKS:
            problems.append(f"REGION_LOOKS: no Java biome for {g}")
    problems += check_families()
    if problems:
        raise SystemExit("Data check failed:\n  " + "\n  ".join(problems))
    return (f"checked {len(counts['blocks'])} blocks, {len(counts['features'])} placed features, "
            f"{len(counts['rules'])} rule references, {len(counts['entities'])} entities")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jar", default=DEFAULT_JAR)
    ap.add_argument("--strips", action="store_true")
    args = ap.parse_args()
    jar = zipfile.ZipFile(args.jar)
    names = jar.namelist()

    def load(name):
        return json.loads(jar.read(name))

    data = "data/minecraft/"
    if args.strips:
        print_strips(load)
        return

    # Biome copies, minus vanilla's valuable ores and the switched-on families.
    removed = 0
    base_strip = strip_patterns(f"@{f}" for f in sorted(BASE_STRIPS))
    for b in COPIES:
        biome = load(f"{data}worldgen/biome/{b}.json")
        removed += len(strip(biome, ORES))
        family_removed = strip(biome, base_strip + strip_patterns(BIOME_STRIPS.get(b, [])))
        if family_removed:
            print(f"  {b}: left out {', '.join(f.removeprefix('minecraft:') for f in family_removed)}")
        no_particles(biome)
        dump(f"data/goudatry/worldgen/biome/{b}.json", biome)
        if b in ALL_LAND:
            for g in GROUNDS:
                dump(f"data/goudatry/worldgen/biome/{b}_{g}.json", biome)
    # The Java provinces: their base's features (minus ores and switched-on families), the Java look.
    for b, spec in PROVINCES.items():
        biome = load(f"{data}worldgen/biome/{spec['base']}.json")
        removed += len(strip(biome, ORES))
        strip(biome, base_strip)
        if b in BARE_PROVINCES:
            strip(biome, VEGETATION)
        apply_look(biome, JAVA_BIOMES[spec["look"]])
        biome["effects"].pop("grass_color_modifier", None)  # the Java grass colour as it is
        dump(f"data/goudatry/worldgen/biome/{b}.json", biome)
        if b in ALL_LAND:
            for g in GROUNDS:
                dump(f"data/goudatry/worldgen/biome/{b}_{g}.json", biome)
    # Region copies, minus the vegetation their own decoration replaces, with the Java look.
    unmatched = []
    for name, spec in REGIONS.items():
        for mat in spec["materials"]:
            group = region_group(name, mat)
            biome = load(f"{data}worldgen/biome/{region_base(spec, mat)[0]}.json")
            removed += len(strip(biome, ORES))
            for e in REGION_STRIPS.get(group, []):
                if not strip(biome, strip_patterns([e])):
                    unmatched.append(f"{name}_{mat} ({region_base(spec, mat)[0]}): {e}")
            apply_look(biome, JAVA_BIOMES[REGION_LOOKS.get(f"{name}_{mat}", REGION_LOOKS[group])])
            dump(f"data/goudatry/worldgen/biome/{name}_{mat}.json", biome)
    if unmatched:
        raise SystemExit("Strip entries that match no feature of their biome:\n  " + "\n  ".join(unmatched))
    print(f"{len(COPIES)} biomes copied ({len(HABITATS)} of the families) and {len(PROVINCES)} provinces, "
          f"with {len(ALL_LAND) * len(GROUNDS)} ground variants, {len(region_biomes())} region biomes, "
          f"{removed} ore features left out")

    # Vanilla's carvers start their caves and canyons at fixed heights (caves up to Y 180,
    # canyons Y 10 to 67), made for its sea at 63. Our copies raised with the world, so cave
    # mouths still open on the land; `above_bottom` anchors stay at the world's floor.
    raised = {}
    for c in RAISED_CARVERS:
        carver = load(f"{data}worldgen/carver/{c}.json")
        for k, v in carver["y"].items():
            if isinstance(v, dict) and "absolute" in v:
                carver["y"][k] = {"absolute": y(v["absolute"])}
        dump(f"data/goudatry/worldgen/carver/{c}.json", carver)
        raised[f"minecraft:{c}"] = f"goudatry:{c}"
    for path, biome in OUT.items():
        if path.startswith("data/goudatry/worldgen/biome/"):
            carvers = biome.get("carvers", [])
            carvers = [carvers] if isinstance(carvers, str) else carvers
            biome["carvers"] = [raised.get(c, c) for c in carvers]

    # Vanilla places some features between fixed heights made for its sea at 63: geodes up to Y 30,
    # dungeons, cave decoration and sea-floor magma up to Y 256, jungle vines at Y 64 to 100, blue
    # ice, infested stone, springs, underground lava lakes, fossils. Every vanilla placed feature our
    # biomes name whose placement has an `absolute` anchor gets a `goudatry:` copy raised with the
    # world (RAISE), and the biomes name the copy, so it stays as far under the ground as before the
    # raise. `above_bottom` and `below_top` anchors stay at the world's floor and top, as for the
    # carvers. Nothing is listed by hand, so nothing absolute is left behind.
    def has_absolute(node):
        if isinstance(node, dict):
            return ("absolute" in node and len(node) == 1) or any(has_absolute(v) for v in node.values())
        if isinstance(node, list):
            return any(has_absolute(v) for v in node)
        return False

    def raise_heights(node):
        if isinstance(node, dict):
            if "absolute" in node and len(node) == 1:
                return {"absolute": y(node["absolute"])}
            return {k: raise_heights(v) for k, v in node.items()}
        if isinstance(node, list):
            return [raise_heights(v) for v in node]
        return node

    users = {}
    for path, biome in OUT.items():
        if path.startswith("data/goudatry/worldgen/biome/"):
            for step in biome["features"]:
                for f in step:
                    users.setdefault(f, set()).add(path[len("data/goudatry/worldgen/biome/"):-len(".json")])

    def span(band, vanilla_span):
        """A uniform height over `band`, and the count multiplier that keeps vanilla's density."""
        height = {"type": "minecraft:uniform", "min_inclusive": {"absolute": band[0]},
                  "max_inclusive": {"absolute": band[1]}}
        return height, max(1, round((band[1] - band[0] + 1) / vanilla_span))

    raised, widened = {}, []
    for f in sorted(f for f in users if f.startswith("minecraft:")):
        name = f.removeprefix("minecraft:")
        placed = load(f"{data}worldgen/placed_feature/{name}.json")
        if not has_absolute(placed["placement"]):
            continue
        ranges = [m for m in placed["placement"] if m.get("type") == "minecraft:height_range"]
        height = ranges[0]["height"] if len(ranges) == 1 else None
        multiplier = 1
        if height and (height.get("min_inclusive"), height.get("max_inclusive")) == VANILLA_CAVE_RANGE:
            # Cave decoration: the band of its biomes, all the way up.
            bands = [CAVE_BANDS.get(b) for b in users[f]]
            band = UNDERGROUND if None in bands else (min(b[0] for b in bands), max(b[1] for b in bands))
            ranges[0]["height"], multiplier = span(band, VANILLA_CAVE_SPAN)
        elif name in SURFACE_BANDS:
            (low, high), band = SURFACE_BANDS[name]
            if (height or {}).get("min_inclusive") != {"absolute": low} or height.get("max_inclusive") != {"absolute": high}:
                raise SystemExit(f"{f}: vanilla's height range changed (SURFACE_BANDS)")
            ranges[0]["height"], multiplier = span(band, high - low + 1)
        else:
            placed["placement"] = raise_heights(placed["placement"])
        if multiplier > 1:
            placed["placement"] = [{"type": "minecraft:count", "count": multiplier}] + placed["placement"]
            widened.append(f"{name} x{multiplier}")
        dump(f"data/goudatry/worldgen/placed_feature/{name}.json", placed)
        raised[f] = f"goudatry:{name}"
    for name in SURFACE_BANDS:
        if f"minecraft:{name}" not in raised:
            raise SystemExit(f"SURFACE_BANDS: no biome of ours uses {name}")
    for path, biome in OUT.items():
        if path.startswith("data/goudatry/worldgen/biome/"):
            biome["features"] = [[raised.get(f, f) for f in step] for step in biome["features"]]
    print(f"{len(raised)} placed features raised: {', '.join(f.removeprefix('minecraft:') for f in raised)}")
    print(f"  widened to their biomes' full height: {', '.join(widened)}")

    # Vanilla biome tags that name an original directly gain our copy. INLINED_TAGS gain nothing;
    # a tag naming one with `#` takes its originals as its own. MOVED_TAGS go to our tag instead.
    prefix = f"{data}tags/worldgen/biome/"
    tags = 0
    for name in sorted(n for n in names if n.startswith(prefix) and n.endswith(".json")):
        rel = name[len(prefix):-len(".json")]
        values = load(name)["values"]
        for t in sorted(INLINED_TAGS):
            if f"#minecraft:{t}" in values:
                inner = load(f"{prefix}{t}.json")["values"]
                if any(v.startswith("#") for v in inner):
                    raise SystemExit(f"Inlined tag {t} names other tags")
                values = values + inner
        add = []
        for b in COPIES:
            if f"minecraft:{b}" not in values or b in SKIP_TAGS.get(rel, set()):
                continue
            add.append(f"goudatry:{b}")
            if b in ALL_LAND:
                surface_structure = rel.startswith("has_structure/") and rel not in STEEP_STRUCTURES
                add += [f"goudatry:{b}_{g}" for g in GROUNDS
                        if not (surface_structure and g in ("cliffs", "scree"))]
        if not (rel.startswith("has_structure/") and rel not in STEEP_STRUCTURES):
            for name, spec in REGIONS.items():
                add += [f"goudatry:{name}_{m}" for m in spec["materials"]
                        if f"minecraft:{region_base(spec, m)[0]}" in values]
            for b, spec in PROVINCES.items():
                if f"minecraft:{spec['base']}" in values and b not in SKIP_TAGS.get(rel, set()):
                    add.append(f"goudatry:{b}")
                    if b in ALL_LAND:
                        add += [f"goudatry:{b}_{g}" for g in GROUNDS]
        if rel in INLINED_TAGS:
            dump(f"data/goudatry/tags/worldgen/biome/{rel}.json", {"values": [f"#minecraft:{rel}"] + add})
            add = []
        if rel in MOVED_TAGS:
            if not add:
                raise SystemExit(f"Moved tag {rel} gives our structure no biomes")
            dump(f"data/goudatry/tags/worldgen/biome/{rel}.json", {"values": add})
            add = []
        target = f"data/minecraft/tags/worldgen/biome/{rel}.json"
        if add:
            dump(target, {"replace": False, "values": add})
            tags += 1
        elif os.path.exists(os.path.join(ROOT, target)):
            REMOVE.append(target)
    # Vanilla data other than tags that names an inlined tag names ours (vanilla's plus our copies).
    inlined_refs = 0
    for name in sorted(n for n in names if n.startswith("data/minecraft/") and n.endswith(".json")
                       and not n.startswith("data/minecraft/tags/")):
        text = jar.read(name).decode("utf-8")
        if not any(f'"#minecraft:{t}"' in text for t in INLINED_TAGS):
            continue
        obj = load(name)

        def renamed(node):
            if isinstance(node, str):
                return f"#goudatry:{node[len('#minecraft:'):]}" if node.removeprefix("#minecraft:") in INLINED_TAGS \
                    and node.startswith("#minecraft:") else node
            if isinstance(node, list):
                return [renamed(v) for v in node]
            if isinstance(node, dict):
                return {k: renamed(v) for k, v in node.items()}
            return node

        # A mod may not ship vanilla-namespace data (only tags): the world pack carries it.
        dump(f"pack/{name}", renamed(obj))
        inlined_refs += 1
    print(f"{tags} vanilla biome tags extended")
    print(f"  {inlined_refs} vanilla data files name our copies of the inlined tags")

    ours = ([f"goudatry:{b}" for b in BIOMES] + [f"goudatry:{b}_{g}" for g in GROUNDS for b in LAND]
            + [f"goudatry:{b}" for b in region_biomes()]
            + [f"goudatry:{b}" for b in HABITATS + list(PROVINCES)]
            + [f"goudatry:{b}_{g}" for g in GROUNDS for b in FAMILY_LAND])
    dump("data/goudatry/tags/worldgen/biome/wild.json", {"values": ours})
    # `biomes::is_wild_water`.
    dump("data/goudatry/tags/worldgen/biome/has_structure/wild_water.json",
         {"values": ["goudatry:river", "goudatry:frozen_river", "goudatry:deep_ocean", "goudatry:deep_frozen_ocean",
                     "goudatry:deep_cold_ocean", "goudatry:deep_lukewarm_ocean", "goudatry:colossal_arctic"]})
    dump("data/goudatry/tags/worldgen/biome/has_structure/ancient_city.json", {"values": ["goudatry:deep_dark"]})
    # The decoration starts anywhere in the Wild Overworld: every biome of ours.
    dump("data/goudatry/tags/worldgen/biome/has_structure/wild_decor.json", {"values": ours})

    # Surface rules: our own ground (surface_rules), plus vanilla's bedrock, ore veins and
    # deepslate, copied with every biome condition also matching our copies.
    rule_prefix = f"{data}worldgen/material_rule/"
    rules = {n[len(rule_prefix):-len(".json")] for n in names
             if n.startswith(rule_prefix) and n.endswith(".json")}
    twins = {f"minecraft:{b}": f"goudatry:{b}" for b in COPIES}

    def rewrite(node, refs):
        if isinstance(node, str):
            ref = node.removeprefix("minecraft:")
            if node.startswith("minecraft:overworld/") and ref in rules:
                refs.append(ref)
                return f"goudatry:{ref}"
            return node
        if isinstance(node, list):
            return [rewrite(v, refs) for v in node]
        if isinstance(node, dict):
            out = {k: rewrite(v, refs) for k, v in node.items()}
            if node.get("type") in ("minecraft:vertical_gradient", "minecraft:y_above"):
                # Vanilla's deepslate (Y 0 to 8) moves up with the world.
                for k, v in out.items():
                    if isinstance(v, dict) and "absolute" in v:
                        out[k] = {**v, "absolute": y(v["absolute"])}
            if node.get("type") == "minecraft:biome":
                ids = node["biome_is"] if isinstance(node["biome_is"], list) else [node["biome_is"]]
                out["biome_is"] = ids + [twins[i] for i in ids if i in twins]
            return out
        return node

    todo, copied = ["overworld/copper_ore_vein", "overworld/iron_ore_vein", "overworld/underground"], set()
    while todo:
        r = todo.pop()
        if r in copied:
            continue
        copied.add(r)
        refs = []
        dump(f"data/goudatry/worldgen/material_rule/{r}.json", rewrite(load(f"{rule_prefix}{r}.json"), refs))
        todo += refs
    written = surface_rules()
    print(f"{len(copied)} vanilla surface rule files copied, {written} of our own written")

    # A deep ancient city, in our deep dark.
    city = load(f"{data}worldgen/structure/ancient_city.json")
    city["biomes"] = "#goudatry:has_structure/ancient_city"
    city["start_height"] = {"type": "minecraft:uniform",
                            "min_inclusive": {"absolute": y(-880)}, "max_inclusive": {"absolute": y(-620)}}
    dump("data/goudatry/worldgen/structure/ancient_city.json", city)
    cities = load(f"{data}worldgen/structure_set/ancient_cities.json")
    cities["placement"]["salt"] = 20083233
    cities["structures"] = [{"structure": "goudatry:ancient_city", "weight": 1}]
    dump("data/goudatry/worldgen/structure_set/ancient_cities.json", cities)

    for rel in sorted(MOVED_TAGS):
        if f"data/goudatry/tags/worldgen/biome/{rel}.json" not in OUT:
            raise SystemExit(f"No vanilla tag {rel} to move")

    # Trial chambers raised with the world: vanilla's start at Y -40 to -20, ours at Y 564 to 584,
    # as far under the ground as before the raise. Same pieces, spacing and spawns.
    chambers = load(f"{data}worldgen/structure/trial_chambers.json")
    chambers["biomes"] = "#goudatry:has_structure/trial_chambers"
    chambers["start_height"] = raise_heights(chambers["start_height"])
    dump("data/goudatry/worldgen/structure/trial_chambers.json", chambers)
    chamber_set = load(f"{data}worldgen/structure_set/trial_chambers.json")
    chamber_set["placement"]["salt"] = TRIAL_CHAMBERS_SALT
    chamber_set["structures"] = [{"structure": "goudatry:trial_chambers", "weight": 1}]
    dump("data/goudatry/worldgen/structure_set/trial_chambers.json", chamber_set)

    # "Minecraft: Trial(s) Edition" grants for entering either chamber: vanilla's criterion, and the
    # same for ours, either one enough (one `requirements` group).
    trials = load(f"{data}advancement/adventure/minecraft_trials_edition.json")
    (criterion,) = trials["criteria"]
    ours_criterion = json.loads(json.dumps(trials["criteria"][criterion]))
    where = ours_criterion["conditions"]["player"]["predicate"]["minecraft:location"]
    if where.get("structures") != "minecraft:trial_chambers":
        raise SystemExit("minecraft_trials_edition no longer names minecraft:trial_chambers")
    where["structures"] = "goudatry:trial_chambers"
    trials["criteria"]["goudatry_trial_chambers"] = ours_criterion
    trials["requirements"] = [[criterion, "goudatry_trial_chambers"]]
    # Vanilla-namespace data a mod may not ship: it goes in the world pack (pack/, see install_gtmod).
    dump("pack/data/minecraft/advancement/adventure/minecraft_trials_edition.json", trials)

    # The ocean monument on the real deep-sea floor (src/terrain/monument.rs): vanilla's biomes
    # (our deep seas), guardian spawns, spacing and spread. It places in the `strongholds` step,
    # after `wild_decor` (surface_structures), so the sea floor's decoration never cuts into it.
    monument = load(f"{data}worldgen/structure/monument.json")
    monument["type"] = "goudatry:wild_monument"
    monument["biomes"] = "#goudatry:has_structure/ocean_monument"
    monument["step"] = "strongholds"
    monument["terrain_adaptation"] = "none"
    dump("data/goudatry/worldgen/structure/ocean_monument.json", monument)
    monuments = load(f"{data}worldgen/structure_set/ocean_monuments.json")
    monuments["placement"]["salt"] = MONUMENT_SALT
    monuments["structures"] = [{"structure": "goudatry:ocean_monument", "weight": 1}]
    dump("data/goudatry/worldgen/structure_set/ocean_monuments.json", monuments)

    # Mountain ruined portals. Vanilla's half "in a mountain" starts between Y 70 (in its code) and
    # the ground, which in our tall mountains buries it deep in the rock. Our type
    # `goudatry:mountain_portal` (src/terrain/portal.rs) places that half from our terrain model;
    # the other half, on the surface, stays vanilla's. One set, vanilla's spacing, our own salt.
    mountain = load(f"{data}worldgen/structure/ruined_portal_mountain.json")
    mountain["biomes"] = "#goudatry:has_structure/ruined_portal_mountain"
    inside = [s for s in mountain["setups"] if s["placement"] == "in_mountain"]
    mountain["setups"] = [s for s in mountain["setups"] if s["placement"] != "in_mountain"]
    if len(inside) != 1 or not mountain["setups"]:
        raise SystemExit("ruined_portal_mountain's setups changed in the jar")
    dump("data/goudatry/worldgen/structure/ruined_portal_mountain.json", mountain)
    dump("data/goudatry/worldgen/structure/ruined_portal_mountain_inside.json",
         {"type": "goudatry:mountain_portal", "biomes": "#goudatry:has_structure/ruined_portal_mountain",
          "spawn_overrides": {}, "step": "surface_structures", "terrain_adaptation": "none"})
    portals = load(f"{data}worldgen/structure_set/ruined_portals.json")
    portals["placement"]["salt"] = MOUNTAIN_PORTALS_SALT
    surface_weight = sum(s["weight"] for s in mountain["setups"])
    portals["structures"] = [
        {"structure": "goudatry:ruined_portal_mountain", "weight": max(1, round(10 * surface_weight))},
        {"structure": "goudatry:ruined_portal_mountain_inside", "weight": max(1, round(10 * inside[0]["weight"]))},
    ]
    dump("data/goudatry/worldgen/structure_set/ruined_portals_mountain.json", portals)

    # Cartographers' explorer maps find ours too (they only search structures the world's biome
    # source can place, so other presets never look for them).
    for tag, ours_id in (("on_ocean_monument_maps", "goudatry:ocean_monument"),
                         ("on_buried_trial_chambers_maps", "goudatry:trial_chambers")):
        load(f"{data}tags/worldgen/structure/{tag}.json")  # stops if the jar no longer has it
        dump(f"data/minecraft/tags/worldgen/structure/{tag}.json", {"replace": False, "values": [ours_id]})

    # Biome names.
    vanilla_lang = json.loads(jar.read("assets/minecraft/lang/en_us.json"))
    lang_path = os.path.join(ROOT, "assets/goudatry/lang/en_us.json")
    with open(lang_path, encoding="utf-8") as f:
        lang = json.load(f)
    titles = {b: vanilla_lang[f"biome.minecraft.{b}"] for b in COPIES}
    titles.update({b: spec["title"] for b, spec in PROVINCES.items()})
    for b, title in titles.items():
        lang[f"biome.goudatry.{b}"] = title
        if b in ALL_LAND:
            for g, name in GROUNDS.items():
                lang[f"biome.goudatry.{b}_{g}"] = f"{title} {name}"
    for name, spec in REGIONS.items():
        for mat in spec["materials"]:
            lang[f"biome.goudatry.{name}_{mat}"] = region_base(spec, mat)[1]
    dump("assets/goudatry/lang/en_us.json", lang)

    print(check(names, load))
    flush()


if __name__ == "__main__":
    main()
