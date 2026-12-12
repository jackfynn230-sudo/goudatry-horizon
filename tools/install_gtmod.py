"""Package goudatry as a .hmod and install it into a Horizon instance, the way the launcher expects.

Building straight from the project folder (`native-build "<folder>"`) never installs the mod: the
instance then has no copy of it, and pressing Build or updating in the launcher silently drops it.
This script does the proper install:

1. Packs the tracked mod files (flat layout: horizon-mod.toml, Cargo.toml, Cargo.lock, src/,
   assets/, data/, icon.png) into dist/goudatry-<version>.hmod. The .hmod is a plain zip.
2. Copies it to <instance>/horizon-native-mods/goudatry.hmod.
3. Turns it on with `mod.goudatry:true` in <instance>/horizon-mods.txt.

Then build with: horizon-launcher native-build --instance gtmod
(no folder: it builds the mods installed in the instance). Close the launcher window first,
because an open window can write its old settings back.

The package is made from a commit (default HEAD), never from the working files, so another
session's unsaved edits can't slip into it.

Usage: python tools/install_gtmod.py [--instance gtmod] [--ref HEAD] [--package-only]
"""
import argparse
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
            z.writestr(f, git("show", f"{ref}:{f}"))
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


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--instance", default="gtmod")
    ap.add_argument("--ref", default="HEAD")
    ap.add_argument("--package-only", action="store_true")
    args = ap.parse_args()
    hmod = package(args.ref)
    if not args.package_only:
        install(hmod, args.instance, args.ref)
        print("next: close the launcher window, then run: horizon-launcher native-build --instance " + args.instance)


if __name__ == "__main__":
    main()
