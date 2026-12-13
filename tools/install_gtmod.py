"""Package goudatry as a .hmod and install it into a Horizon instance, the way the launcher expects.

Building straight from the project folder (`native-build "<folder>"`) never installs the mod: the
instance then has no copy of it, and pressing Build or updating in the launcher silently drops it.
This script does the proper install:

1. Packs the tracked mod files (flat layout: horizon-mod.toml, Cargo.toml, Cargo.lock, src/,
   assets/, data/, icon.png) into dist/goudatry-<version>.hmod. The .hmod is a plain zip.
2. Copies it to <instance>/horizon-native-mods/goudatry.hmod.
3. Turns it on with `mod.goudatry:true` in <instance>/horizon-mods.txt.
4. Packs the Wild Overworld's worldgen as a data pack, dist/goudatry-worldgen.zip, and puts it
   in <instance>/new-world-datapacks (where Horizon's Create World screen finds data packs for
   new worlds) and in every world of the instance that uses
   the Wild Overworld or already has it, enabled in that world's datapacks.json.

Why a data pack: Horizon reads noise settings (and with them our surface rules, noises, the
dimension type and the preset) only from a world's own data packs, never from a mod's data/
folder, which still brings the biomes, tags and structures. See "World data pack" in
docs/TERRAIN.md.

Then build with: horizon-launcher native-build --instance gtmod
(no folder: it builds the mods installed in the instance). Close the launcher window first,
because an open window can write its old settings back.

The package is made from a commit (default HEAD), never from the working files, so another
session's unsaved edits can't slip into it.

With --worldgen-only it does step 4 alone: no .hmod, so no native-build either, and the build
Jack is testing (injuries, combat) stays as it is. It refuses when the commit changes anything
else in the mod (Rust code, biomes, tags, assets) compared with the installed goudatry.hmod:
the pack and the mod's code must match, so that needs the full install and native-build.
Worldgen changes only reach chunks not generated yet: look at new ground, or make a new world.

Usage: python tools/install_gtmod.py [--instance gtmod] [--ref HEAD] [--package-only | --worldgen-only]
"""
import argparse
import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INSTANCES = os.path.join(os.environ["APPDATA"], "horizon", "instances")
TOP_FILES = {"horizon-mod.toml", "Cargo.toml", "Cargo.lock", "icon.png"}
TOP_DIRS = ("src/", "assets/", "data/")
# The worldgen Horizon reads only from a world's data packs.
PACK = "goudatry-worldgen.zip"
# The World Type preset is not here: Horizon lists it from the mod's data and logs a world's
# data pack copy as "files the generator does not read".
PACK_DIRS = (
    "data/goudatry/worldgen/noise_settings/", "data/goudatry/worldgen/noise/",
    "data/goudatry/worldgen/material_rule/", "data/goudatry/dimension_type/",
    "data/goudatry/worldgen/density_function/",
    # Raised copies of vanilla's carvers and placed features (geodes, dungeons), which our biomes
    # name; also packed in case a world reads them only from its data packs.
    "data/goudatry/worldgen/carver/", "data/goudatry/worldgen/placed_feature/",
)
# Files only the world pack carries, packed without this prefix: vanilla-namespace overrides (an
# advancement, a wolf variant) that Horizon refuses in a mod's own data.
PACK_ONLY = "pack/"
# 26.3's data pack format.
PACK_FORMAT = 121


def git(*args: str) -> bytes:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, check=True).stdout


def manifest_value(key: str, ref: str = "HEAD") -> str:
    text = git("show", f"{ref}:horizon-mod.toml").decode("utf-8")
    m = re.search(rf'^{key}\s*=\s*"([^"]+)"', text, re.M)
    if not m:
        sys.exit(f"horizon-mod.toml has no {key}")
    return m.group(1)


def package(ref: str = "HEAD") -> str:
    """Packs the mod files of commit `ref` into dist/<id>-<version>.hmod and returns its path."""
    mod_id, version = manifest_value("id", ref), manifest_value("version", ref)
    files = git("ls-tree", "-r", "--name-only", ref).decode("utf-8").split("\n")
    files = [f for f in files if f in TOP_FILES or f.startswith(TOP_DIRS)]
    os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
    out = os.path.join(ROOT, "dist", f"{mod_id}-{version}.hmod")
    with zipfile.ZipFile(out + ".tmp", "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(files):
            z.writestr(f.removeprefix(PACK_ONLY), git("show", f"{ref}:{f}"))
    os.replace(out + ".tmp", out)
    print(f"packed {len(files)} files of {git('rev-parse', '--short', ref).decode().strip()} -> {out} ({os.path.getsize(out) // 1024} KiB)")
    return out


def install(hmod: str, instance: str, ref: str = "HEAD") -> None:
    mod_id = manifest_value("id", ref)
    folder = os.path.join(INSTANCES, instance)
    if not os.path.isfile(os.path.join(folder, "options.txt")):
        sys.exit(f"no instance folder with options.txt at {folder}")
    mods = os.path.join(folder, "horizon-native-mods")
    os.makedirs(mods, exist_ok=True)
    dest = os.path.join(mods, f"{mod_id}.hmod")
    shutil.copyfile(hmod, dest + ".tmp")
    os.replace(dest + ".tmp", dest)
    print(f"installed -> {dest}")

    listing = os.path.join(folder, "horizon-mods.txt")
    lines = open(listing, encoding="utf-8").read().splitlines() if os.path.exists(listing) else []
    line = f"mod.{mod_id}:true"
    kept = [l for l in lines if not l.startswith(f"mod.{mod_id}:")]
    if kept + [line] != lines:
        with open(listing, "w", encoding="utf-8") as f:
            f.write("\n".join(kept + [line]) + "\n")
    print(f"turned on in {listing}")


def worldgen_pack(ref: str = "HEAD") -> str:
    """Packs the worldgen data of commit `ref` into dist/goudatry-worldgen.zip and returns its path."""
    version = manifest_value("version", ref)
    commit = git("rev-parse", "--short", ref).decode().strip()
    files = git("ls-tree", "-r", "--name-only", ref).decode("utf-8").split("\n")
    files = [f for f in files if f.startswith(PACK_DIRS) or f.startswith(PACK_ONLY)]
    if not any(f.startswith("data/goudatry/worldgen/noise_settings/") for f in files):
        sys.exit("no noise settings to pack")
    meta = {"pack": {"description": f"GoudaTry Wild Overworld terrain (goudatry {version}, {commit})",
                     "min_format": PACK_FORMAT, "max_format": PACK_FORMAT}}
    out = os.path.join(ROOT, "dist", PACK)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with zipfile.ZipFile(out + ".tmp", "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("pack.mcmeta", json.dumps(meta, indent=2) + "\n")
        for f in sorted(files):
            z.writestr(f, git("show", f"{ref}:{f}"))
    os.replace(out + ".tmp", out)
    print(f"packed {len(files)} worldgen files of {commit} -> {out}")
    return out


def wild_world(world: str) -> bool:
    """Whether a save uses the Wild Overworld (its saved world settings name our noise settings)."""
    path = os.path.join(world, "data", "minecraft", "world_gen_settings.dat")
    try:
        data = open(path, "rb").read()
        try:
            data = gzip.decompress(data)
        except OSError:
            pass
    except OSError:
        return False
    return b"goudatry:wild_overworld" in data


def install_pack(pack: str, instance: str) -> None:
    folder = os.path.join(INSTANCES, instance)
    stale = os.path.join(folder, PACK)  # where an earlier install put it
    if os.path.exists(stale):
        os.remove(stale)
    offered = os.path.join(folder, "new-world-datapacks")
    os.makedirs(offered, exist_ok=True)
    spare = os.path.join(offered, PACK)
    shutil.copyfile(pack, spare + ".tmp")
    os.replace(spare + ".tmp", spare)
    print(f"worldgen pack for new worlds -> {spare}")
    saves = os.path.join(folder, "saves")
    for name in sorted(os.listdir(saves)) if os.path.isdir(saves) else []:
        world = os.path.join(saves, name)
        packs = os.path.join(world, "datapacks")
        if not (wild_world(world) or os.path.exists(os.path.join(packs, PACK))):
            continue
        os.makedirs(packs, exist_ok=True)
        dest = os.path.join(packs, PACK)
        shutil.copyfile(pack, dest + ".tmp")
        os.replace(dest + ".tmp", dest)
        listing = os.path.join(world, "datapacks.json")
        try:
            state = json.load(open(listing, encoding="utf-8"))
        except (OSError, ValueError):
            state = {"disabled": [], "enabled": ["vanilla"]}
        pack_id = f"file/{PACK}"
        state["enabled"] = [p for p in state.get("enabled", []) if p != pack_id] + [pack_id]
        state["disabled"] = [p for p in state.get("disabled", []) if p != pack_id]
        with open(listing + ".tmp", "w", encoding="utf-8") as f:
            json.dump(state, f, separators=(",", ":"))
        os.replace(listing + ".tmp", listing)
        print(f"worldgen pack installed and enabled in world \"{name}\"")


def mod_unchanged(instance: str, ref: str) -> None:
    """Exits unless commit `ref` matches the installed .hmod in everything but the pack's files."""
    mod_id = manifest_value("id", ref)
    installed = os.path.join(INSTANCES, instance, "horizon-native-mods", f"{mod_id}.hmod")
    if not os.path.isfile(installed):
        sys.exit(f"no installed {installed}: do the full install and native-build first")
    with zipfile.ZipFile(installed) as z:
        have = {n: z.read(n) for n in z.namelist() if not n.startswith(PACK_DIRS)}
    files = git("ls-tree", "-r", "--name-only", ref).decode("utf-8").split("\n")
    want = [f for f in files if (f in TOP_FILES or f.startswith(TOP_DIRS)) and not f.startswith(PACK_DIRS)]
    changed = sorted(set(have) ^ set(want)) + sorted(f for f in want if f in have and have[f] != git("show", f"{ref}:{f}"))
    if changed:
        sys.exit("the mod itself changed since the installed build (" + ", ".join(changed[:5])
                 + (", ..." if len(changed) > 5 else "") + "): run the full install and native-build")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--instance", default="gtmod")
    ap.add_argument("--ref", default="HEAD")
    ap.add_argument("--package-only", action="store_true")
    ap.add_argument("--worldgen-only", action="store_true")
    args = ap.parse_args()
    if args.worldgen_only:
        mod_unchanged(args.instance, args.ref)
        install_pack(worldgen_pack(args.ref), args.instance)
        print("worldgen pack only: no native-build needed; it shows in chunks generated from now on")
        return
    hmod = package(args.ref)
    if not args.package_only:
        install(hmod, args.instance, args.ref)
        install_pack(worldgen_pack(args.ref), args.instance)
        print("next: close the launcher window, then run: horizon-launcher native-build --instance " + args.instance)


if __name__ == "__main__":
    main()
