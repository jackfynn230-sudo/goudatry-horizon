"""Generate the Phase 2 (amputation) assets: the stump texture sheet, a fallback skin, the blood
drop, and the severed-limb and severed-head item models. The limb models are blocky, in a generic skin
tone, with decay tints. On the ground and in hands the mod draws both in the owner's skin instead, so
those display contexts are empty.

Run from the repo root: python tools/gen_amputation_assets.py <path to the Java goudatry assets>
The Java textures (muscle, bone, gauze) are only read; everything is written under assets/goudatry.
"""
import json
import os
import random
import sys

from PIL import Image

JAVA = sys.argv[1] if len(sys.argv) > 1 else None
OUT = os.path.join("assets", "goudatry")
rng = random.Random(1123)


def path(*p):
    full = os.path.join(OUT, *p)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    return full


def tile(name, size):
    im = Image.open(os.path.join(JAVA, "textures", "entity", "injury", name + ".png")).convert("RGBA")
    return im.resize((size, size), Image.LANCZOS)


# ---- stump sheet: 64x64, four 16x16 tiles in the top row, as the stump cubes' tex offsets use it
# (0,0) muscle, (16,0) bone, (32,0) gauze, (48,0) dark blood.
sheet = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
if JAVA:
    sheet.paste(tile("muscle_fibers", 16), (0, 0))
    sheet.paste(tile("regrowth_bone", 16), (16, 0))
    sheet.paste(tile("bandage_wrap", 16), (32, 0))
for x in range(48, 64):
    for y in range(0, 16):
        v = rng.randint(-14, 14)
        sheet.putpixel((x, y), (max(0, 92 + v), max(0, 8 + v // 3), max(0, 12 + v // 3), 255))
# Fill the rest of the sheet with muscle so any box UV lands on flesh.
for ty in range(16, 64, 16):
    for tx in range(0, 64, 16):
        sheet.paste(sheet.crop((0, 0, 16, 16)), (tx, ty))
sheet.save(path("textures", "entity", "injury", "stump.png"))

# ---- a plain skin in the 64x64 player layout, for a stump whose owner's skin isn't loaded yet
skin = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
for x in range(64):
    for y in range(64):
        v = rng.randint(-6, 6)
        skin.putpixel((x, y), (198 + v, 150 + v, 120 + v, 255))
skin.save(path("textures", "entity", "injury", "skin_fallback.png"))

# ---- blood drop: deep red with a little grain (tinted per drop)
blood = Image.new("RGBA", (16, 16))
for x in range(16):
    for y in range(16):
        v = rng.randint(-18, 10)
        blood.putpixel((x, y), (min(255, 200 + v), min(255, 200 + v), min(255, 200 + v), 255))
blood.save(path("textures", "block", "blood.png"))
json.dump(
    {
        "textures": {"particle": "goudatry:block/blood", "all": "goudatry:block/blood"},
        "elements": [
            {
                "from": [0, 0, 0],
                "to": [16, 16, 16],
                "faces": {d: {"uv": [0, 0, 16, 16], "texture": "#all", "tintindex": 0} for d in
                          ["north", "south", "east", "west", "up", "down"]},
            }
        ],
    },
    open(path("models", "block", "blood_drop.json"), "w"),
    indent=1,
)

# ---- generic limb texture, 16x16: skin (0..8, 0..16), flesh (8..12, 0..4), bone (12..16, 0..4),
# hand/foot (8..16, 4..8), nail/sole (8..16, 8..12)
limb = Image.new("RGBA", (16, 16))
for x in range(16):
    for y in range(16):
        v = rng.randint(-7, 7)
        if x < 8:
            shade = -10 if x in (0, 7) else 0
            c = (200 + v + shade, 152 + v + shade, 122 + v + shade)
        elif y < 4 and x < 12:
            c = (150 + v * 2, 28 + v, 34 + v)
        elif y < 4:
            c = (232 + v, 226 + v, 206 + v)
        elif y < 8:
            c = (190 + v, 142 + v, 114 + v)
        else:
            c = (176 + v, 126 + v, 100 + v)
        limb.putpixel((x, y), (*[max(0, min(255, k)) for k in c], 255))
limb.save(path("textures", "item", "severed_limb", "limb.png"))


def face(uv, tex="#limb"):
    return {"uv": uv, "texture": tex, "tintindex": 0}


SKIN_SIDE = [0, 0, 8, 16]


def box(fr, to, top="flesh", bottom="hand"):
    tops = {"flesh": [8, 0, 12, 4], "hand": [8, 4, 16, 8], "skin": [0, 0, 8, 4]}
    return {
        "from": fr,
        "to": to,
        "faces": {
            "north": face(SKIN_SIDE),
            "south": face(SKIN_SIDE),
            "east": face(SKIN_SIDE),
            "west": face(SKIN_SIDE),
            "up": face(tops[top]),
            "down": face(tops[bottom]),
        },
    }


def bone(y):
    return {
        "from": [7.4, y, 7.4],
        "to": [8.6, y + 0.6, 8.6],
        "faces": {d: face([12, 0, 16, 4]) for d in ["north", "south", "east", "west", "up", "down"]},
    }


DISPLAY = {
    "gui": {"rotation": [20, -40, 30], "translation": [0, 0, 0], "scale": [0.9, 0.9, 0.9]},
    "ground": {"rotation": [0, 0, 90], "translation": [0, 1, 0], "scale": [0.55, 0.55, 0.55]},
    "fixed": {"rotation": [0, 0, 0], "translation": [0, 0, 0], "scale": [0.9, 0.9, 0.9]},
    "thirdperson_righthand": {"rotation": [70, 0, 0], "translation": [0, 2, 1], "scale": [0.5, 0.5, 0.5]},
    "thirdperson_lefthand": {"rotation": [70, 0, 0], "translation": [0, 2, 1], "scale": [0.5, 0.5, 0.5]},
    "firstperson_righthand": {"rotation": [10, -90, 25], "translation": [1.1, 2.5, 1.1], "scale": [0.6, 0.6, 0.6]},
    "firstperson_lefthand": {"rotation": [10, 90, -25], "translation": [1.1, 2.5, 1.1], "scale": [0.6, 0.6, 0.6]},
    "head": {"rotation": [0, 0, 0], "translation": [0, 10, 0], "scale": [0.8, 0.8, 0.8]},
}


def model(elements):
    return {
        "textures": {"particle": "goudatry:item/severed_limb/limb", "limb": "goudatry:item/severed_limb/limb"},
        "display": DISPLAY,
        "elements": elements,
    }


# Plain Minecraft boxes, as a player's arm or leg is: no hand or foot shapes, a skin-coloured end
# and the cut (flesh and bone) on top.
kinds = {}
for slim in (False, True):
    x0, x1 = (6.5, 9.5) if slim else (6, 10)
    sfx = "_slim" if slim else ""
    kinds["arm" + sfx] = [box([x0, 2, 6], [x1, 14, 10], bottom="skin"), bone(14)]
    kinds["forearm" + sfx] = [box([x0, 5, 6], [x1, 11, 10], bottom="skin"), bone(11)]
kinds["leg"] = [box([6, 2, 6], [10, 14, 10], bottom="skin"), bone(14)]
kinds["shin"] = [box([6, 5, 6], [10, 11, 10], bottom="skin"), bone(11)]
for name, elements in kinds.items():
    json.dump(model(elements), open(path("models", "item", "severed_limb", name + ".json"), "w"), indent=1)

# Decay tints: fresh, pale (2 min), grey (6 min), dead (12 min).
STAGES = [(0, 0xFFFFFFFF), (2400, 0xFFE8D6D0), (7200, 0xFFB2ADA4), (14400, 0xFF7A7A68)]


def signed(c):
    return c - (1 << 32) if c >= 1 << 31 else c


def aged(kind):
    def leaf(tint):
        return {"type": "minecraft:model", "model": "goudatry:item/severed_limb/" + kind,
                "tints": [{"type": "minecraft:constant", "value": signed(tint)}]}
    return {
        "type": "minecraft:range_dispatch",
        "property": "goudatry:limb_age",
        "entries": [{"threshold": t, "model": leaf(c)} for t, c in STAGES[1:]],
        "fallback": leaf(STAGES[0][1]),
    }


DRAWN_BY_MOD = ["ground", "firstperson_righthand", "firstperson_lefthand", "thirdperson_righthand",
                "thirdperson_lefthand"]

json.dump(
    {
        "model": {
            # On the ground (the skin shell, src/injury/limbs.rs) and in hands (src/injury/render.rs)
            # the mod draws the limb itself in the owner's skin.
            "type": "minecraft:select",
            "property": "minecraft:display_context",
            "cases": [{"when": DRAWN_BY_MOD, "model": {"type": "minecraft:empty"}}],
            "fallback": {
                "type": "minecraft:select",
                "property": "goudatry:limb_kind",
                "cases": [{"when": k, "model": aged(k)} for k in kinds if k != "arm"],
                "fallback": aged("arm"),
            },
        }
    },
    open(path("items", "severed_limb.json"), "w"),
    indent=1,
)
# The severed head: drawn by the mod on the ground and in hands; elsewhere (inventory, item frame,
# worn) vanilla's player head, which takes the stored profile.
json.dump(
    {
        "model": {
            "type": "minecraft:select",
            "property": "minecraft:display_context",
            "cases": [{"when": DRAWN_BY_MOD, "model": {"type": "minecraft:empty"}}],
            "fallback": {"type": "minecraft:special", "base": "minecraft:item/template_skull",
                         "model": {"type": "minecraft:player_head"}},
        }
    },
    open(path("items", "severed_head.json"), "w"),
    indent=1,
)
print("ok")
