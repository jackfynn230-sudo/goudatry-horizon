"""Generate the body-visuals textures: wound muscle and bone, gauze, a white tile for tinted
geometry (scabs, clots, trails) and a dithered blood film for wrecked limbs.

Run from the repo root: python tools/gen_visual_assets.py <path to the Java goudatry assets>
The Java textures are only read; everything is written under assets/goudatry/textures/entity/injury.
"""
import os
import sys

from PIL import Image

JAVA = sys.argv[1] if len(sys.argv) > 1 else None
OUT = os.path.join("assets", "goudatry", "textures", "entity", "injury")
os.makedirs(OUT, exist_ok=True)


def java(name, size):
    im = Image.open(os.path.join(JAVA, "textures", "entity", "injury", name + ".png")).convert("RGBA")
    return im.resize((size, size), Image.LANCZOS)


if JAVA:
    java("muscle_fibers", 64).save(os.path.join(OUT, "muscle_fibers.png"))
    java("regrowth_bone", 32).save(os.path.join(OUT, "regrowth_bone.png"))
    java("bandage_wrap", 32).save(os.path.join(OUT, "bandage_wrap.png"))

Image.new("RGBA", (16, 16), (255, 255, 255, 255)).save(os.path.join(OUT, "white.png"))

# The wrecked-limb blood film: about 44% covered, in a 4x4 ordered dither, so it reads as a wet
# sheen whatever blending the entity draw uses.
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
film = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
for y in range(16):
    for x in range(16):
        if (BAYER[y % 4][x % 4] + 0.5) / 16 < 0.44:
            film.putpixel((x, y), (255, 255, 255, 255))
film.save(os.path.join(OUT, "film.png"))
print("wrote", sorted(os.listdir(OUT)))
