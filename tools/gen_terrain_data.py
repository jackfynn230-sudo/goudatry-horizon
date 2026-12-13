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
- data/goudatry/worldgen/material_rule/**: vanilla's Overworld surface rules, with every
  biome condition also matching our copies;
- data/goudatry/worldgen/structure{,_set}/ancient_city*.json: a vanilla ancient city that
  starts deep (Y -880 to -620), in our deep dark;
- assets/goudatry/lang/en_us.json: the biome names (other keys are kept).

Usage: python tools/gen_terrain_data.py [--jar PATH]
"""
import argparse
import json
import os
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
    print(f"{len(BIOMES)} biomes copied, {removed} ore features left out")

    # Vanilla biome tags that name an original directly gain our copy.
    prefix = f"{data}tags/worldgen/biome/"
    tags = 0
    for name in sorted(n for n in names if n.startswith(prefix) and n.endswith(".json")):
        rel = name[len(prefix):-len(".json")]
        values = load(name)["values"]
        add = [f"goudatry:{b}" for b in BIOMES
               if f"minecraft:{b}" in values and b not in SKIP_TAGS.get(rel, set())]
        target = f"data/minecraft/tags/worldgen/biome/{rel}.json"
        if add:
            dump(target, {"replace": False, "values": add})
            tags += 1
        elif os.path.exists(os.path.join(ROOT, target)):
            os.remove(os.path.join(ROOT, target))
    print(f"{tags} vanilla biome tags extended")

    ours = [f"goudatry:{b}" for b in BIOMES]
    dump("data/goudatry/tags/worldgen/biome/wild.json", {"values": ours})
    dump("data/goudatry/tags/worldgen/biome/has_structure/wild_water.json",
         {"values": ["goudatry:river", "goudatry:frozen_river", "goudatry:deep_ocean", "goudatry:deep_frozen_ocean"]})
    dump("data/goudatry/tags/worldgen/biome/has_structure/ancient_city.json", {"values": ["goudatry:deep_dark"]})

    # Surface rules: vanilla's Overworld tree, with biome conditions also matching our copies.
    rule_prefix = f"{data}worldgen/material_rule/"
    rules = {n[len(rule_prefix):-len(".json")] for n in names
             if n.startswith(rule_prefix) and n.endswith(".json")
             and (n[len(rule_prefix):].startswith("overworld/") or n == f"{rule_prefix}overworld.json")}
    twins = {f"minecraft:{b}": f"goudatry:{b}" for b in BIOMES}

    def rewrite(node):
        if isinstance(node, str):
            ref = node.removeprefix("minecraft:")
            return f"goudatry:{ref}" if node.startswith("minecraft:") and ref in rules else node
        if isinstance(node, list):
            return [rewrite(v) for v in node]
        if isinstance(node, dict):
            out = {k: rewrite(v) for k, v in node.items()}
            if node.get("type") == "minecraft:biome":
                ids = node["biome_is"] if isinstance(node["biome_is"], list) else [node["biome_is"]]
                out["biome_is"] = ids + [twins[i] for i in ids if i in twins]
            return out
        return node

    for r in sorted(rules):
        dump(f"data/goudatry/worldgen/material_rule/{r}.json", rewrite(load(f"{rule_prefix}{r}.json")))
    print(f"{len(rules)} surface rule files copied")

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
    dump("assets/goudatry/lang/en_us.json", lang)


if __name__ == "__main__":
    main()
