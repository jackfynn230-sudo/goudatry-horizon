"""Generate the body-visuals textures: wound muscle and bone, gauze, a white tile for tinted
geometry (scabs, clots, trails) and a clumped blood film for wrecked limbs.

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

# The wrecked-limb blood film: wet clumps covering about half the limb, from smooth seeded noise,
# with lighter and darker patches. Clumps rather than an even dot pattern, which read as a grid
# (Jack's play-test, Dec 12).
import random

rng = random.Random(512)
N = 32
G = 6
grid = [[rng.random() for _ in range(G + 1)] for _ in range(G + 1)]


def smooth(t):
    return t * t * (3 - 2 * t)


def value(x, y):
    gx, gy = x / N * G, y / N * G
    i, j = int(gx), int(gy)
    fx, fy = smooth(gx - i), smooth(gy - j)
    a = grid[j][i] + (grid[j][i + 1] - grid[j][i]) * fx
    b = grid[j + 1][i] + (grid[j + 1][i + 1] - grid[j + 1][i]) * fx
    return a + (b - a) * fy


film = Image.new("RGBA", (N, N), (0, 0, 0, 0))
for y in range(N):
    for x in range(N):
        v = value(x, y) * 0.8 + rng.random() * 0.2
        if v > 0.47:
            g = int(185 + 70 * min(1.0, (v - 0.47) * 3))
            film.putpixel((x, y), (g, g, g, 255))
film.save(os.path.join(OUT, "film.png"))
print("wrote", sorted(os.listdir(OUT)))
