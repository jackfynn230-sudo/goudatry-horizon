# Injuries: body visuals

This pass draws injuries on living players. The Java reference is
[JAVA_VISUALS_SPEC.md](JAVA_VISUALS_SPEC.md), which covers the maths, colours and constants with
file and line references. Built into GTmod as `native-11cd443-9514d9abef14` (Dec 12). Play-test steps are in [PLAYTEST_VISUALS.md](PLAYTEST_VISUALS.md).

## Jack's decisions (Dec 11)

- **Scope.** All four parts:
  - wounds and scars;
  - limp broken limbs;
  - wrecked limbs;
  - pallor and stains.
- **Deep wounds are real holes.** The skin is cut open, and muscle, bone, ribs and organs sit inside.
- **Bruises, scabs and scars show over clothing,** on the jacket and sleeve layer.
- **The standing rules still hold:**
  - everything works on servers and with shader packs;
  - effects are 3D meshes, never vanilla particles or sprites.

## Jack's first play-test (Dec 12) and what changed

- **"The torso is lifted from the legs."** Any redrawn part came out about 6% too big and sat
  1–1.5 texels high. Vanilla draws players at 15/16 size (`AvatarRenderer.scale`), but the
  post-draw frame is unscaled, at the feet. Fix: `render::PLAYER_SCALE` (0.9375) now applies to
  the redrawn parts, the Phase 2 stumps and legless body, and limbs held in a player's hand. Limbs
  on the ground and in your first-person hand are not player frames and are unchanged. The blood
  beside the arms is the cut's splash on the torso's sides, as intended.
- **"The broken arm shows blood and bones for a split second, then just the floppy arm."** The Java
  shows the wreck only under 2%, and natural healing at full food adds about 5% a heal, so it
  vanished at once. Now the wreck shows while a broken, unsplinted limb is under 25%
  (`limp::WRECK_CLEARS`), and it hangs limp at the same time.

## Jack's second play-test (Dec 12) and what changed

- **The torso and the wrecked arm line up now.** The 15/16 scale fix worked.
- **"Not a fan of the grid pattern from the blood."** The overlay faked see-through paint with a
  4x4 dot dither, which reads as a grid at skin resolution. Changes:
  - **No dithering anywhere.** Paint fainter than alpha 64 (`paint::SOLID_FROM`) is left clear. The rest is written with its own colour, shading and alpha: blended if the entity draw blends, solid if it cuts out, never a grid.
  - **Pale face.** It's now a cold grey-blue tint multiplied into the head's own skin (`paint::pallor_tint`), not a dotted sheet over the face. The overlay only adds the dark eye hollows and pale lips once the pallor is strong.
  - **Wrecked-limb blood film.** It's now clumped wet blotches with lighter and darker patches, from smooth noise in `tools/gen_visual_assets.py`, replacing the even dot pattern.

## How it works

### Server (`body.rs`, `stains.rs`, `server.rs`, `codec.rs`)

Each mark records:
- where it landed: a face of the part plus a position 0..255 across it (`site.rs`). The point comes from the raycast contact, or from the Java fallback placement;
- a seed;
- its peak severity.

Marks of the same kind on the same face, within 72/255 of each other, merge as the Java ones do.

**Scars.** Healed slashes, punctures, blasts and burns leave one (`Scar::from_mark`; bruises never do).
- At most 3 per region.
- Each fades over 20 minutes.

**Stains** are a level per region (0..15) plus up to 40 patches (splash, run, spray, smear), each with a place, size, seed, colour and birth time. They come from:
- your own cut: a splash, sometimes a run;
- bleeding: about 2 a second, trickling down to the part below;
- hitting a bleeding mob with bare fists, which bloodies your arms.

Stains wash off:
- in water: fast;
- in rain: slowly;
- otherwise: one level every 30 s.

**Sync.** All of it is in the synced BODY attachment (codec version 2). Version 1 bodies still load. Every client reads any visible player's body, so there are no new packets.

### Client (`visuals.rs` and helpers)

`visuals::tick`, once a client tick:
- reads every visible player's body;
- runs the limp pendulums (`limp.rs`);
- repaints a player's overlay texture only when what it shows changes (`paint::key`).

**The overlay** is a 128x256 dynamic texture per player.
- Top half: bruises, burns, scabs, mending skin, scars and the pale face, at twice skin resolution.
- Bottom half: blood stains.
- Paint fainter than alpha 64 is left clear, and the rest keeps its own alpha (blended or solid depending on the entity draw, never dithered).
- Images are freed 10 s after a player leaves view.

**`visuals::player_pre`** picks the parts with something to show and hides them from the vanilla model. A part qualifies if it has a visible mark or scar, a dressing, a wreck, a stain, a pale face (head only) or a loose limb. Phase 2 still owns stumps and missing parts.

**`visuals::player_post`** redraws each of those parts in the player's real skin from `bodymesh.rs`:
- the base box and the outer layer, with holes cut where wounds are open and the rims of the outer layer walled;
- muscle floors and walls inside openings;
- bone for deep limb wounds;
- ribs and organs (heart, lung, gut colours) for deep torso wounds;
- clots;
- raised scabs and blisters;
- gauze pads with blood blots over dressed wounds;
- a bleeding trail down the side faces, which grows and resets;
- the overlay shell, and a stain shell. The stain shell sits over armour where armour is worn: grow 1.06, or 0.56 for leggings.

**Wrecked limbs** (broken, under 25%, not splinted; the Java used 2%) get:
- a clumped blood film;
- torn flesh cells;
- three bone splinters.

They're seeded from the player's UUID, so everyone sees the same wreck.

**Limp limbs.** The shoulder or hip hangs: the pose is slerped toward a pendulum driven by the player's movement, starts and turns. The elbow or knee bends with a smoothstep over 2 texels.
- A splint holds a limb at least 40% firm.
- A mending limb firms up as integrity returns to 60%.

**Under armour.** Wounds, holes and marks under armour are hidden, using the Java coverage rules:
- a helmet covers the head;
- a chestplate covers the torso and arms;
- leggings cover the thighs and shins;
- boots cover the shins.

Stains stay visible, drawn over the armour.

**First person.** `visuals::arm` draws the local arm with its holes, overlay, dressings and elbow bend. There is no shoulder hang in first person.

The arm is posed as vanilla's first-person arm is: at its shoulder pivot (x ±5 texels, y 2, or 2.5 for slim arms), tipped 0.1 rad outwards (`visuals::first_person_arm_pose`; the stump uses it too). The `render_arm` pose stack starts at the model's origin. Before this fix the arm was drawn at zero and sat low and too far in (Jack's play-test, Dec 12).

**Fist blood wraps the hand.** Each bloody bare-fisted punch leaves a smear at the hand end, and a splat stays on its own face. So `paint::paint_fist_coat` also paints a ragged band all the way round the hand end: on the four sides and the knuckles. The band climbs the forearm with every punch, up to 4.5 texels, with an odd drip higher. Its colour and drying follow the newest punch.

## Commands

- `/injury wound <part> <kind> [damage]`:
  - parts: `head`, `torso`, `right_upper_arm`, `right_forearm`, `left_upper_arm`, `left_forearm`, `right_thigh`, `right_shin`, `left_thigh`, `left_shin`;
  - kinds: `bruise`, `slash`, `puncture`, `blast`, `burn`;
  - damage is in HP and defaults to 4;
  - the wound lands at a random place on the front or sides.
- `/injury break <part>` breaks a part outright. It starts wrecked (0%) and turns into a limp limb once it mends past 2%, or straight away when splinted.
- `/injury diagnostics` now ends with a "Body visuals" line: bodies seen, limp simulations, overlays (and failures), and parts drawn.

## Known limits and guesses to check in play

- **Armour doesn't follow a limp limb.** Armour is drawn by the game from the vanilla pose, which we can't change.
- **The overlay's render type is unknown.** It's probably cutout. Dithering sidesteps it, but if it shows as solid black, the image isn't being treated as see-through.
- **The outer layer on a redrawn part** follows the player's skin settings (jacket and sleeves on or off), read from the posed parts. If sleeves vanish on injured arms, that flag reports hidden along with its parent.
- **Head marks** draw on a shell over the hat (grow 0.56), so a big hat layer may sit in front of them.
- **Only the hit region is visual.** Mobs show no visuals yet (that's Phase 7).

## Files

| File | What it does |
| --- | --- |
| `site.rs` | Faces, sites, part and segment boxes, the Java noise and hashes, and a seeded stream. |
| `marks.rs` | Mark, scar, generic-wound and dressing layout in 0.5-texel cells, the colour table and rises. |
| `bodymesh.rs` | Polygon builders, cutting holes and bend lines into baked faces, rim walls, and bending. |
| `paint.rs` | The overlay canvas: patches, the pale-face tint and eye hollows, and the four kinds of blood patch. |
| `limp.rs` | The pendulum sim, support and wrecked rules, and quaternion slerp to ZYX angles. |
| `visuals.rs` | The tick, choosing parts, building geometry (cached per body change), and drawing in third and first person. |
| `stains.rs` | Server stain rules. |
| `tools/gen_visual_assets.py` | Muscle, bone and gauze from the Java art (read only), plus the white and film tiles. |

## Next

- Jack play-tests with [PLAYTEST_VISUALS.md](PLAYTEST_VISUALS.md).
- Then Phase 3 (knockout and ragdoll), when Jack says go. The design questions come first.
