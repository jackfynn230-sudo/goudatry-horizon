"""Generate the Wild Overworld's vanilla-derived data from the Minecraft 26.3 game files.

GoudaTry's biome source places only GoudaTry biomes, each a copy of a vanilla one. That lets
the mod change them without touching other world types:

- each copy leaves out vanilla's valuable ore features, which sit at vanilla's heights (or at
  the bottom of the world). `src/terrain/ores.rs` places ores by depth below the ground instead;
- the water and ore structures can only start in GoudaTry biomes, so other presets never get them.

Written, all from the game jar the launcher prepared (%APPDATA%/horizon-launcher/minecraft):

- data/goudatry/worldgen/biome/<id>.json: the copies;
- data/minecraft/tags/worldgen/biome/**: each vanilla tag that lists a copied biome also lists
  ours (a few are left out on purpose, see SKIP_TAGS);
- data/goudatry/tags/worldgen/biome/**: `wild` (every copy) and the structures' biome tags;
- data/goudatry/worldgen/biome/<id>_<ground>.json: the ground-class variants of each land
  biome (cliffs, scree, banks, riverside), exact copies chosen per quart by
  `biomes::ground` so the surface rules can give each class its own ground;
- data/goudatry/worldgen/material_rule/**: GoudaTry's own Overworld surface rules
  (`overworld/ground*`, see `surface_rules`), plus vanilla's bedrock, ore-vein and
  deepslate rules;
- data/goudatry/worldgen/noise/*.json: the patch noises those rules use;
- data/goudatry/worldgen/structure{,_set}/ancient_city*.json: a vanilla ancient city that
  starts deep (Y -880 to -620), in our deep dark;
- assets/goudatry/lang/en_us.json: the biome names (other keys are kept).

Usage: python tools/gen_terrain_data.py [--jar PATH]
"""
import argparse
import json
import os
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
OCEANS = {"ocean", "deep_ocean", "frozen_ocean", "warm_ocean", "deep_frozen_ocean"}

# Land biomes with ground-class variants, and the classes (`LAND` and `GROUNDS` in
# src/terrain/biomes.rs: keep the same names).
LAND = [
    "plains", "forest", "birch_forest", "dark_forest", "taiga", "snowy_plains", "desert", "savanna",
    "jungle", "bamboo_jungle", "swamp", "meadow", "grove", "snowy_slopes", "jagged_peaks", "pale_garden",
]
GROUNDS = {"cliffs": "Cliffs", "scree": "Scree", "banks": "Banks", "riverside": "Riverside"}
# Structure tags the steep classes (cliffs, scree) still join: the underground ones.
STEEP_STRUCTURES = {"has_structure/mineshaft", "has_structure/mineshaft_mesa",
                    "has_structure/stronghold", "has_structure/trial_chambers"}

# Vanilla's valuable ores; the stone blobs (granite, tuff, gravel, dirt, clay...) stay.
ORES = {
    "ore_coal_upper", "ore_coal_lower", "ore_iron_upper", "ore_iron_middle", "ore_iron_small",
    "ore_gold", "ore_gold_lower", "ore_gold_extra", "ore_redstone", "ore_redstone_lower",
    "ore_diamond", "ore_diamond_medium", "ore_diamond_large", "ore_diamond_buried",
    "ore_lapis", "ore_lapis_buried", "ore_copper", "ore_copper_large", "ore_emerald",
}

# Vanilla tags our copies stay out of: (tag, biomes it must not gain).
SKIP_TAGS = {
    # Vanilla's ancient city starts at Y -27; ours is deep (structure/ancient_city.json).
    "has_structure/ancient_city": set(BIOMES),
    # Trial chambers start at Y -40 to -20, which is open water over our deep sea floors.
    "has_structure/trial_chambers": OCEANS,
}


def dump(path, obj):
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
# - river beds (dry when the rules run; the water structure fills them): sand, gravel, clay;
# - sea floors by depth: sand with gravel and clay in the shallows, gravel in the deeps.
#
# Every height is for our sea level (96). Far terrain runs the same rules.
# ---------------------------------------------------------------------------------------------

SEA = 96
PATCH = "goudatry:ground_patch"      # patches about 16 blocks across
MOSAIC = "goudatry:ground_mosaic"    # mosaics about 8 blocks across
STRATA = "goudatry:rock_strata"      # 3-D streaks in rock faces

NOISES = {
    "ground_patch": {"base_amplitude": 0.939546696581729, "base_octave": -4, "octave_count": 3},
    "ground_mosaic": {"base_amplitude": 0.939546696581729, "base_octave": -3, "octave_count": 2},
    "rock_strata": {"base_amplitude": 0.939546696581729, "base_octave": -4, "octave_count": 2},
}

# Each land biome's climate, which picks its cliff, scree, bank and riverside palettes.
CLIMATE = {
    "plains": "temperate", "forest": "temperate", "birch_forest": "temperate",
    "dark_forest": "temperate", "pale_garden": "temperate", "meadow": "temperate", "taiga": "temperate",
    "snowy_plains": "cold", "grove": "cold", "snowy_slopes": "cold", "jagged_peaks": "cold",
    "desert": "dry", "savanna": "hot", "jungle": "wet", "bamboo_jungle": "wet", "swamp": "wet",
}

MAX = 1.7976931348623157e308
ON_FLOOR = "minecraft:on_floor"
UNDER_FLOOR = "minecraft:under_floor"
ON_CEILING = "minecraft:on_ceiling"
NOT_UNDERWATER = "minecraft:not_underwater"
STEEP = {"type": "minecraft:steep"}


def block(name):
    return {"type": "minecraft:block", "result_state": f"minecraft:{name}"}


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


def ground(top, sub, *, deep=None, mix=(), dry_mix=(), steep=None, ceiling="stone", wet=None, streaks=()):
    """One ground: `mix` patches then `top` on the surface block (`dry_mix` and `top` only when
    not under water; under water it is `wet`, or `sub`), `sub` under it to the surface depth,
    `deep` further down on lowland ground, and `streaks` (3-D) through both."""
    floor = []
    if steep:
        floor.append(when(STEEP, block(steep)))
    floor += patches(*streaks)
    floor += patches(*mix)
    floor.append(when(NOT_UNDERWATER, seq(*patches(*dry_mix), block(top))))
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
                    dry_mix=[(p(0.35), "mud"), (m(high=-0.6), "clay")]),
    "grove": ground("snow_block", "dirt", deep="dirt", steep="stone", dry_mix=[POWDER]),
    "snowy_slopes": ground("snow_block", "stone", steep="stone", dry_mix=[POWDER]),
    "jagged_peaks": ground("snow_block", "stone", steep="stone",
                           dry_mix=[(noise("minecraft:packed_ice", 0.0, 0.2), "packed_ice")]),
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
}
SCREE = {
    "temperate": ground("gravel", "gravel", mix=[(p(0.45), "cobblestone"), (p(high=-0.45), "stone"),
                                                 (m(0.55), "andesite")]),
    "cold": ground("gravel", "gravel", mix=[(p(high=-0.5), "stone")], dry_mix=[(p(0.5), "snow_block")]),
    "dry": ground("sand", "sand", deep="sandstone", ceiling="sandstone",
                  mix=[(p(0.4), "sandstone"), (m(0.5), "gravel")]),
    "hot": ground("gravel", "gravel", mix=[(p(high=-0.45), "stone")], dry_mix=[(p(0.4), "coarse_dirt")]),
    "wet": ground("gravel", "gravel", mix=[(p(0.4), "mossy_cobblestone"), (p(high=-0.45), "stone")]),
}
BANKS = {
    "temperate": ground("grass_block", "sand", deep="dirt",
                        mix=[(m(0.35), "sand"), (m(high=-0.5), "clay"), (m(high=-0.1), "gravel")]),
    "cold": ground("gravel", "gravel", mix=[(m(0.35), "sand")]),
    "dry": ground("sand", "sand", deep="sandstone", ceiling="sandstone", mix=[(m(high=-0.5), "gravel")]),
    "hot": ground("sand", "sand", deep="dirt", mix=[(m(high=-0.45), "gravel")], dry_mix=[(m(0.5), "grass_block")]),
    "wet": ground("grass_block", "dirt", deep="dirt", wet="mud",
                  mix=[(m(0.3), "sand"), (m(high=-0.55), "clay"), (m(high=-0.2), "mud")]),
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
}
CLASSES = {"cliffs": CLIFFS, "scree": SCREE, "banks": BANKS, "riverside": RIVERSIDE}

BEACH = ground("sand", "sand", deep="sandstone", ceiling="sandstone", mix=[(m(0.72), "gravel")])
STONY_SHORE = ground("sand", "gravel", steep="stone",
                     mix=[(m(high=-0.25), "stone"), (m(high=0.3), "gravel")])
RIVER_BED = ground("gravel", "gravel", mix=[(m(0.3), "sand"), (m(high=-0.55), "clay")])
FROZEN_RIVER_BED = ground("gravel", "gravel", mix=[(m(0.45), "sand")])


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


# Starfall's own blocks (Java goudatry:starfall_regolith, starfall_glass, silver_star_moss)
# don't exist yet; vanilla stand-ins until mod blocks do.
REGIONS["starfall_basin"] = {
    "title": "Starfall Basin", "base": "pale_garden",
    "materials": {
        "regolith": recipe("tuff", [], "tuff", 12),
        "glass": recipe("obsidian", [(1, "obsidian"), (2, "obsidian"), (3, "obsidian")], "tuff", 12),
        "moss": recipe("pale_moss_block", [(1, "pale_moss_block"), (2, "pale_moss_block"), (3, "pale_moss_block")], "tuff", 12),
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
# names. Their own blocks (Java goudatry:tempest_stone, drift_stone, aurora_opalstone, ...)
# don't exist yet; vanilla stand-ins until mod blocks do.
def kinds(table):
    return {m: k for k, ms in table.items() for m in ms}


COSMIC_KINDS = {("stony_peaks", "Tempest Crown"): ["tempest_stone", "fulgurite"],
                ("cherry_grove", "Violet Drift"): ["drift_stone", "anchor_crystal"],
                ("pale_garden", "Eclipse Gardens"): ["eclipse_grass", "eclipse_calcite"],
                ("meadow", "Aurora Reach"): ["aurora_opal", "null_prism"]}
REGIONS["cosmic"] = {
    "title": "Cosmic", "base": "meadow",
    "kinds": kinds(COSMIC_KINDS),
    "materials": {
        "tempest_stone": recipe("deepslate", [], "deepslate", 12),
        "fulgurite": recipe("tinted_glass", [(1, "tinted_glass"), (2, "tinted_glass"), (3, "tinted_glass")], "deepslate", 12),
        "drift_stone": recipe("purpur_block", [], "purpur_block", 12),
        "anchor_crystal": recipe("amethyst_block", [(1, "amethyst_block"), (2, "amethyst_block"), (3, "amethyst_block")], "purpur_block", 12),
        "eclipse_grass": recipe("grass_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "stone", 12),
        "eclipse_calcite": recipe("calcite", [], "calcite", 12),
        "aurora_opal": recipe("prismarine", [], "prismarine", 12),
        "null_prism": recipe("crying_obsidian", [(1, "crying_obsidian"), (2, "crying_obsidian"), (3, "crying_obsidian")], "prismarine", 12),
    },
}
FRONTIER_KINDS = {("ice_spikes", "Cometveil Tundra"): ["comet_froststone", "rime_crystal"],
                  ("flower_forest", "Resonant Wilds"): ["resonant_moss", "resonant_crystal"]}
REGIONS["frontier"] = {
    "title": "Frontier", "base": "meadow",
    "kinds": kinds(FRONTIER_KINDS),
    "materials": {
        "comet_froststone": recipe("packed_ice", [], "packed_ice", 12),
        "rime_crystal": recipe("blue_ice", [(1, "blue_ice"), (2, "blue_ice"), (3, "blue_ice")], "packed_ice", 12),
        "resonant_moss": recipe("moss_block", [(1, "dirt"), (2, "dirt"), (3, "dirt")], "stone", 12),
        "resonant_crystal": recipe("amethyst_block", [(1, "amethyst_block"), (2, "amethyst_block"), (3, "amethyst_block")], "stone", 12),
    },
}


def region_base(spec, mat):
    """The vanilla biome a region biome copies, and its name."""
    kind = spec.get("kinds", {}).get(mat)
    return kind if kind else (spec["base"], spec["title"])


def region_biomes():
    return [f"{r}_{m}" for r, spec in REGIONS.items() for m in spec["materials"]]


def depth(n):
    """The block `n` under the surface (0: the surface block itself), counting down from air."""
    return {"type": "minecraft:stone_depth", "surface_type": "floor", "offset": n,
            "add_surface_depth": False, "secondary_depth_range": 0}


def rock_rule(rock):
    period, bands, low, high = rock
    rules = []
    for k in range(high // period, low // period - 1, -1):
        for start, name in reversed(bands):
            y = k * period + start
            if low <= y <= high:
                rules.append(when(above(y), block(name)))
    return seq(*rules)


def region_ground(spec, r):
    # A "rock" top is the banded rock itself, from the surface block down.
    near = [] if r["top"] == "rock" else [when(depth(0), block(r["top"]))]
    near += [when(depth(d), block(b)) for d, b in r["layers"]]
    rules = [when({"type": "minecraft:above_preliminary_surface"}, seq(*near))] if near else []
    if r["below"] == "rock":
        rules.append(when(depth(r["to_depth"]), "goudatry:overworld/regions/" + spec["_name"] + "_rock"))
    elif r["below"]:
        rules.append(when(depth(r["to_depth"]), block(r["below"])))
    return seq(*rules)


def surface_rules():
    """Write our noises and the `goudatry:overworld` rule tree; answer how many files."""
    for name, params in NOISES.items():
        dump(f"data/goudatry/worldgen/noise/{name}.json", params)

    rule = "data/goudatry/worldgen/material_rule/overworld"
    files = {}

    def put(path, tree):
        files[path] = tree
        return f"goudatry:overworld/{path}"

    def g(*ids):
        return biomes(*[f"goudatry:{i}" for i in ids])

    branches = [
        when(g("warm_ocean"), put("ground/warm_sea_floor", WARM_FLOOR)),
        when(g("frozen_ocean", "deep_frozen_ocean"), put("ground/frozen_sea_floor", FROZEN_FLOOR)),
        when(g("ocean", "deep_ocean"), put("ground/sea_floor", OCEAN_FLOOR)),
        when(g("river"), put("ground/river_bed", RIVER_BED)),
        when(g("frozen_river"), put("ground/frozen_river_bed", FROZEN_RIVER_BED)),
        when(g("beach"), put("ground/beach", BEACH)),
        when(g("stony_shore"), put("ground/stony_shore", STONY_SHORE)),
    ]
    for cls, palettes in CLASSES.items():
        for climate, tree in palettes.items():
            members = [f"{b}_{cls}" for b in LAND if CLIMATE[b] == climate]
            branches.append(when(g(*members), put(f"ground/{cls}_{climate}", tree)))
    for b in LAND:
        branches.append(when(g(b), put(f"ground/{b}", SOILS[b])))
    files["ground"] = seq(*branches)

    regions = []
    for name, spec in REGIONS.items():
        spec["_name"] = name
        if "rock" in spec:
            files[f"regions/{name}_rock"] = rock_rule(spec["rock"])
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
    for path, tree in files.items():
        dump(f"{rule}/{path}.json" if path else f"{rule}.json", tree)
    return len(files)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jar", default=DEFAULT_JAR)
    jar = zipfile.ZipFile(ap.parse_args().jar)
    names = jar.namelist()

    def load(name):
        return json.loads(jar.read(name))

    data = "data/minecraft/"

    # Biome copies, minus vanilla's valuable ores.
    removed = 0
    for b in BIOMES:
        biome = load(f"{data}worldgen/biome/{b}.json")
        steps = []
        for step in biome["features"]:
            kept = [f for f in step if f.removeprefix("minecraft:") not in ORES]
            removed += len(step) - len(kept)
            steps.append(kept)
        biome["features"] = steps
        dump(f"data/goudatry/worldgen/biome/{b}.json", biome)
        if b in LAND:
            for g in GROUNDS:
                dump(f"data/goudatry/worldgen/biome/{b}_{g}.json", biome)
    for name, spec in REGIONS.items():
        for mat in spec["materials"]:
            biome = load(f"{data}worldgen/biome/{region_base(spec, mat)[0]}.json")
            biome["features"] = [[f for f in step if f.removeprefix("minecraft:") not in ORES]
                                 for step in biome["features"]]
            dump(f"data/goudatry/worldgen/biome/{name}_{mat}.json", biome)
    print(f"{len(BIOMES)} biomes copied with {len(LAND) * len(GROUNDS)} ground variants, "
          f"{len(region_biomes())} region biomes, {removed} ore features left out")

    # Vanilla biome tags that name an original directly gain our copy.
    prefix = f"{data}tags/worldgen/biome/"
    tags = 0
    for name in sorted(n for n in names if n.startswith(prefix) and n.endswith(".json")):
        rel = name[len(prefix):-len(".json")]
        values = load(name)["values"]
        add = []
        for b in BIOMES:
            if f"minecraft:{b}" not in values or b in SKIP_TAGS.get(rel, set()):
                continue
            add.append(f"goudatry:{b}")
            if b in LAND:
                surface_structure = rel.startswith("has_structure/") and rel not in STEEP_STRUCTURES
                add += [f"goudatry:{b}_{g}" for g in GROUNDS
                        if not (surface_structure and g in ("cliffs", "scree"))]
        if not (rel.startswith("has_structure/") and rel not in STEEP_STRUCTURES):
            for name, spec in REGIONS.items():
                add += [f"goudatry:{name}_{m}" for m in spec["materials"]
                        if f"minecraft:{region_base(spec, m)[0]}" in values]
        target = f"data/minecraft/tags/worldgen/biome/{rel}.json"
        if add:
            dump(target, {"replace": False, "values": add})
            tags += 1
        elif os.path.exists(os.path.join(ROOT, target)):
            os.remove(os.path.join(ROOT, target))
    print(f"{tags} vanilla biome tags extended")

    ours = ([f"goudatry:{b}" for b in BIOMES] + [f"goudatry:{b}_{g}" for g in GROUNDS for b in LAND]
            + [f"goudatry:{b}" for b in region_biomes()])
    dump("data/goudatry/tags/worldgen/biome/wild.json", {"values": ours})
    dump("data/goudatry/tags/worldgen/biome/has_structure/wild_water.json",
         {"values": ["goudatry:river", "goudatry:frozen_river", "goudatry:deep_ocean", "goudatry:deep_frozen_ocean"]})
    dump("data/goudatry/tags/worldgen/biome/has_structure/ancient_city.json", {"values": ["goudatry:deep_dark"]})
    dump("data/goudatry/tags/worldgen/biome/has_structure/wild_decor.json",
         {"values": [f"goudatry:{b}" for b in region_biomes()]
                    + [f"goudatry:{b}" for b in ("ocean", "deep_ocean", "warm_ocean", "frozen_ocean", "deep_frozen_ocean")]})

    # Surface rules: our own ground (surface_rules), plus vanilla's bedrock, ore veins and
    # deepslate, copied with every biome condition also matching our copies.
    rule_prefix = f"{data}worldgen/material_rule/"
    rules = {n[len(rule_prefix):-len(".json")] for n in names
             if n.startswith(rule_prefix) and n.endswith(".json")}
    twins = {f"minecraft:{b}": f"goudatry:{b}" for b in BIOMES}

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
            if node.get("type") == "minecraft:biome":
                ids = node["biome_is"] if isinstance(node["biome_is"], list) else [node["biome_is"]]
                out["biome_is"] = ids + [twins[i] for i in ids if i in twins]
            return out
        return node

    rule_dir = os.path.join(ROOT, "data/goudatry/worldgen/material_rule")
    if os.path.isdir(rule_dir):
        shutil.rmtree(rule_dir)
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
                            "min_inclusive": {"absolute": -880}, "max_inclusive": {"absolute": -620}}
    dump("data/goudatry/worldgen/structure/ancient_city.json", city)
    cities = load(f"{data}worldgen/structure_set/ancient_cities.json")
    cities["placement"]["salt"] = 20083233
    cities["structures"] = [{"structure": "goudatry:ancient_city", "weight": 1}]
    dump("data/goudatry/worldgen/structure_set/ancient_cities.json", cities)

    # Biome names.
    vanilla_lang = json.loads(jar.read("assets/minecraft/lang/en_us.json"))
    lang_path = os.path.join(ROOT, "assets/goudatry/lang/en_us.json")
    with open(lang_path, encoding="utf-8") as f:
        lang = json.load(f)
    for b in BIOMES:
        lang[f"biome.goudatry.{b}"] = vanilla_lang[f"biome.minecraft.{b}"]
        if b in LAND:
            for g, name in GROUNDS.items():
                lang[f"biome.goudatry.{b}_{g}"] = f"{vanilla_lang[f'biome.minecraft.{b}']} {name}"
    for name, spec in REGIONS.items():
        for mat in spec["materials"]:
            lang[f"biome.goudatry.{name}_{mat}"] = region_base(spec, mat)[1]
    dump("assets/goudatry/lang/en_us.json", lang)


if __name__ == "__main__":
    main()
