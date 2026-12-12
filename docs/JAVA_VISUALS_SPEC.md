# GoudaTry injury system: on-body injury visuals spec (from Java source)

Source tree: `src/main/java/com/gouda/goudatry/` (all `path:line` citations are relative to it). Resources are under
`src/main/resources/assets/goudatry/`. Snapshot: branch `standalone`, HEAD `505f9f3` (2026-12-11). Code wins over docs;
quirks are in section 12, port decisions in section 13.

Scope: how a LIVING player body is drawn when injured: wounds, bruises, burns, scabs, scars, dressings, wrecked limbs,
limp/hanging limbs, dislocated arms, pale face, blood stains, first-person arm. Amputation (crops, stump caps, upper/neck
caps, severed limb mesh, blood particles) is `JAVA_PHASE2_SPEC.md` section 8 and is not repeated. Mark creation rules
(kinds, merge, severity) are `JAVA_PHASE1_SPEC.md` 7.1 and 12.2; only what the renderer needs is restated.

Conventions
- **Model pixels, part space**: the space of a `ModelPart` after `translateAndRotate` (1 unit = 1/16 block). +Y runs
  DOWN the limb from the pivot, the front face is -Z, +X is the model's own left (`client/InjuryWoundLayer.java:207`).
  Arm cube y -2..10 (elbow at y=4), leg cube y 0..12 (knee at y=6), head 8x8x8 at y -8..0, torso 8x12x4 at y 0..12.
- Colours are ARGB hex as written in code (`0xAARRGGBB`); tint multiplies the texture.
- "noise(seed, salt)" is `client/injuryclip/InjuryWoundMesh.java:284` (copy exactly; Java 32-bit int wrapping):
  `n = seed ^ (salt * 0x45d9f3b); n ^= n>>>16; n *= 0x7feb352d; n ^= n>>>15; return (n & 0x7fffffff) / 2147483647f`.
  Note Java precedence: `seed^salt*0x45d9f3b` = `seed ^ (salt*0x45d9f3b)`.
- Region ordinals (wire order): 0 HEAD, 1 TORSO, 2 L upper arm, 3 L forearm, 4 R upper arm, 5 R forearm, 6 L thigh,
  7 L shin, 8 R thigh, 9 R shin.

---------------------------------------------------------------------------------------------------

## 1. Data the renderer reads (all synced to the owner AND every tracking client)

All are NeoForge attachments with `.sync((holder, viewer) -> true, ...)` (`injury/InjuryAttachments.java:16-86`). The
full `BODY` state is owner-only (`:13-15`) and is never read by these visuals.

| attachment | record | saved | wire format (STREAM_CODEC) |
|---|---|---|---|
| `limb_appearance` | `LimbVisualState(epoch, revision, missingMask)` | yes, copyOnDeath | Phase 2 |
| `wound_visual` | `WoundVisualState` (`injury/WoundVisualState.java`) | yes, copyOnDeath | utf epoch<=64; 10 x u8 level 0..3; 10 x varint variant; varint bleedingMask; varint stumpMask (`:25-39`) |
| `injury_trauma_visual` | `InjuryTraumaVisual` (`injury/InjuryTraumaVisual.java`) | **no** (rebuilt on login, `injury/InjuryService.java:103`) | utf epoch; u16 dressedMask; per region: u8 count<=5, per mark u8 kind, u8 face, u8 u, u8 v, u8 `level | (bleeding?16:0)` (level 1..12), u8 peakLevel, varint seed; then per region: u8 scar count<=3, per scar u8 kind, face, u, v, level, varint seed (`:75-145`) |
| `limb_support_visual` | `LimbSupportVisualState(epoch, sections)` | no | utf epoch; i64 sections (`injury/LimbSupportVisualState.java:13-17`) |
| `joints` | `JointState(dislocatedMask)` | yes | varint mask (`injury/JointState.java:17-18`) |
| `blood` | `BloodState` | yes | f32 volume, varint arterialMask (`injury/BloodState.java:26-31`) |
| `blood_stains` | `StainState` | yes | varlong regions; i8 weaponSlot; i8 weapon; bool held; i32 skinColor; i32 weaponColor; varint n<=40; per splat u8 region, u8 face, u8 u, u8 v, u8 kind, u8 size, i32 seed, u24 color, varlong born (`injury/StainState.java:33-53`, `injury/BloodSplat.java:51-73`) |
| `frostbite` | `FrostbiteState(regions)` | yes | varlong, 4 bits per region (`injury/FrostbiteState.java:24-27`) |
| `embedded_objects` | `EmbeddedObjects` | yes | later phase (section 10) |

Enum orders on the wire: mark Kind `BRUISE 0, SLASH 1, PUNCTURE 2, BLAST 3, BURN 4` (`injury/InjuryTrauma.java:40`);
Face `FRONT 0, BACK 1, NEGATIVE_X 2, POSITIVE_X 3, TOP 4, BOTTOM 5` (`injury/InjurySite.java:23-24`); BloodSplat Kind
`SPLASH 0, RUN 1, SPRAY 2, SMEAR 3` (`injury/BloodSplat.java:20-28`).

**Epoch gate.** Wounds draw only if `wound_visual.epoch == limb_appearance.epoch` (`client/InjuryWoundLayer.java:64`);
typed marks/scars/dressings only if `trauma_visual.epoch == limb_appearance.epoch` (`:66`). Stale data from an old life
is ignored rather than drawn.

### 1.1 WOUND_VISUAL (coarse, per region) - `injury/WoundVisualState.java:51-71`
- `level = (missing || !wound.open || wound.bandaged) ? 0 : min(3, ceil(wound.severity * 3))`.
- `variant = wound.visualSeed` (random 1..2^31-1 or the first sharp mark's seed, `injury/WoundState.java:83-85`; reset
  to 0 when tissue fully heals, `:115-116`).
- `bleeding` bit if `!bandaged && (bleedSeconds > 0 || missing)` and not a downstream part of a severed assembly;
  `stump` bit = same AND missing.
- Published by `syncWoundVisual` on every body commit, only when changed (`injury/InjuryService.java:1041-1050`).

### 1.2 TRAUMA_VISUAL (typed marks, scars, dressings) - `injury/InjuryTraumaVisual.java:40-67`
Server per-region state is `WoundState.trauma`: up to 5 `InjuryTrauma(kind, site, severity 0..1, seed, bleeding, peak)`
(`injury/InjuryTrauma.java:15-16`). Published form:
- `marks[r]` = every mark with `level() > 0` (none if the region is missing), **quantized** to twelve steps:
  `level = severity==0 ? 0 : max(1, ceil(severity*12 - 1e-9))`; published `severity = level/12`,
  `peak = peakLevel/12`, `peakLevel = max(level, ceil(peak*12 - 1e-9))` (`injury/InjuryTrauma.java:121-130`).
- `dressed` bit if `!missing && bandaged && (severity > 0 || open)`.
- `scars[r]` from the server-only `injury_scars` attachment (section 3.7), each published as severity `scar.level()/12`,
  not bleeding.
- Sent only when the quantized result changes (`injury/InjuryService.java:1048-1049`; scar fade path
  `injury/ScarFadeService.java:29-31`).

### 1.3 Where a mark sits on the body (placement) - `injury/InjurySite.java`, `injury/InjuryTrauma.java:57-72`
A site is `(face, u 0..255, v 0..255)` on the struck part's box, measured in that part's own (posed) model space.
- **Real contact** (server resolves the hit ray against the posed anatomy, Phase 1): `InjurySite.at(bounds, point)`
  picks the box face nearest the contact point (distance to each of the 6 planes, ties -> lower index), maps the point
  into that face's plane, `u = round(255 * clamp((x - minX)/(maxX - minX)))`, same for v
  (`injury/InjurySite.java:58-77`, `injury/PlayerAnatomy.java:343-355`). Only the struck region gets a mark.
- **No contact** (falls, fire, explosions, overflow): fallback site per damaged region, seeded:
  - mark seed = `(hitSeed*31 + ordinal*7349) & 0x7fffffff`, hitSeed = `hit.id().hashCode() & MAX` or a random UUID's
    (`injury/InjuryTrauma.java:60`, `injury/InjuryService.java:361`);
  - BURN on a shin: `FRONT, u = 82 + seed%92, v = 208 + seed%30` (low on the shin);
  - BLAST/BURN elsewhere: face = `Face.values()[seed % 4]` (front/back/sides); other kinds FRONT;
  - `exposed(face, seed)`: `u = 72 + floorMod(seed,112)`, `v = 72 + floorMod(seed>>>8, 112)` (central area 72..183).
- Merge: same kind, same face, |du| <= 72 and |dv| <= 72 -> severity summed (cap 1), peak restarts at the new severity;
  else append; at 5 marks the weakest is replaced if the new one is >= it (`injury/InjuryTrauma.java:74-93`).
- First typed hit on a region that already had an untyped open wound converts it into a SLASH at
  `exposed(FRONT, visualSeed)` first (`injury/WoundState.java:88-92`).

### 1.4 Face planes (used by every mark/patch/stain mapping) - `injury/InjurySite.java:31-55`
`plane(p)` rotates face F onto the front (-Z) plane; `model(p)` is its inverse. A face's working rectangle is
`F.plane(segmentBox)` whose `minZ` is the surface.

| face | plane(x,y,z) | model(x,y,z) |
|---|---|---|
| FRONT | (x, y, z) | (x, y, z) |
| BACK | (-x, y, -z) | (-x, y, -z) |
| NEGATIVE_X | (-z, y, x) | POSITIVE_X.plane = (z, y, -x) |
| POSITIVE_X | (z, y, -x) | NEGATIVE_X.plane = (-z, y, x) |
| TOP | (x, -z, y) | BOTTOM.plane = (x, z, -y) |
| BOTTOM | (x, z, -y) | TOP.plane = (x, -z, y) |

`plane(AABB)` = AABB spanning `plane(min)` and `plane(max)` (re-sorted). Segment box = the part's first (root) cube
bounds, cut at the joint: arms upper `y <= 4`, lower `y >= 4`; legs upper `y <= 6`, lower `y >= 6`; head/torso whole
(`client/injuryclip/InjuryWoundMesh.java:52-81`). Parts larger than 32 px on an axis or beyond +-64 px are not processed.

---------------------------------------------------------------------------------------------------

## 2. Pipeline overview (what runs where)

1. `PlayerModel.setupAnim` TAIL mixin -> `InjuryRenderMask.player(model, player, renderState)`
   (`mixin/client/PlayerModelKryptonianFlightMixin.java:100-123`, `client/InjuryRenderMask.java:38-47`):
   - Phase 2 crops; binds limp poses to arm/leg parts AND their outer layers (`:182-196`, section 5);
   - if the drawn skin is biological (section 2.1), builds per-ModelPart **wound profiles** (cells to cut out of the
     skin) (`client/injuryclip/InjuryWoundMask.java:41-45`, `:115-141`).
   - Armour models (`HumanoidModel` non-player) get the same limp binding via `setupAnim` TAIL
     (`mixin/client/HumanoidModelInjuryClipMixin.java:32-48`, `client/InjuryRenderMask.java:110-114`), so armour hangs
     and bends with a limp limb. `setupAnim` HEAD clears all per-draw state (`:21-31`).
2. **Mixin into `ModelPart`** (`mixin/client/ModelPartInjuryClipMixin.java`):
   - after each part's `translateAndRotate`, applies the limp root rotation (`:21-28`);
   - wraps `Cube.compile`: if the part has a wound profile or a bend, emits the cube through
     `InjuryWoundMesh.compile` = skin with holes cut + skin-textured rim walls, bent at the elbow/knee (`:30-51`).
   This is how the BASE SKIN and OUTER LAYER (sleeve/jacket/pants/hat, children of the base part) get holes and bends.
3. Render layers added to every player renderer (`client/GoudaTryClientBootstrap.java:64-72`), in this registration
   order: `WreckedLimbLayer`, `InjuryWoundLayer`, `InjuryEmbeddedLayer`, `InjuryPallorLayer`, `InjuryStainLayer`. Stains
   and pallor submit with `collector.order(1)` (drawn after the base model).
4. First person: `AvatarRenderer.renderHand` mixin (section 9).

### 2.1 Coverage rules
- **Wounds are hidden under armour** (`client/injuryclip/InjuryWoundMask.java:76-90`): HEAD by the helmet slot;
  TORSO and all arm regions by the chest slot; thighs by the legs slot; shins by the feet slot OR the legs slot. Any
  non-empty item counts (an elytra in the chest slot hides torso and arm wounds). Covered = no hole, no flesh, no marks,
  no dressing. Suit hooks (mod-specific): Sixth Dimension / Absolute suit cover everything; Deadpool outfit
  (`HeroOutfitItem.revealsWounds`) leaves torso/arms uncovered, hides bruises and all scars (`:50-60`, `:80-84`).
- **Biological skin only** (`client/injuryclip/InjuryWoundMask.java:92-106`): wounds/holes draw only when the texture
  being drawn is the player's own skin (or a wound-revealing outfit surface). A skin-replacing suit texture gets none.
- Stains use a different, armour-aware surface model (section 7.3): blood is drawn ON armour.

---------------------------------------------------------------------------------------------------

## 3. Typed wound marks (bruise, slash, puncture, blast, burn) - `client/injuryclip/InjuryTraumaMesh.java`

Used for a region when `typed` and it has marks, scars or a dressing (`client/InjuryWoundLayer.java:124-126`).
Otherwise the coarse generic wound of section 4 is used.

### 3.1 Healing stage - `:44-50`
`healed = clamp(1 - severity/peak, 0, 1)` (`injury/InjuryTrauma.java:128`), on the quantized values.

| stage | condition |
|---|---|
| FRESH | `mark.bleeding` |
| CLOTTED | not bleeding, healed < 0.22 |
| SCAB | 0.22 <= healed < 0.60 |
| MENDING | healed >= 0.60 |
| SCAR | only for entries of `scars[r]` |

Server drivers: a mark stops bleeding when the region's `bleedSeconds` reaches 0 or it is bandaged/cauterized
(`injury/WoundState.java:102-109`, `:129-148`); severity shrinks only by tissue repair, `severity *= (1-after)/(1-before)`
(`:112-120`), i.e. healing visuals track limb integrity regen (Phase 1 6.2/6.4). At full integrity the wound resets and
all marks vanish (scars may then form, 3.7). Cauterize turns bleeding marks into same-size BURNs (`:138-143`).
Surgical closure turns marks into BRUISE (burns stay BURN) capped at 0.15 severity (`:150-158`).

### 3.2 Patch layout (per mark, cached) - `:90-163`
Inputs: segment box (1.4), region, mark. Patches are skipped entirely if the box's smallest side < 1.5 px or it exceeds
10 x 14 x 10 px (`:68-69`).
- Side: a lower segment's TOP or an upper segment's BOTTOM (internal elbow/knee faces) is replaced by FRONT (`:94-96`).
- `plane = side.plane(box)`, `W = plane.xsize`, `H = plane.ysize`.
- Centre `x = clamp(minX + W*u/255, minX+0.55, maxX-0.55)`, `y = clamp(minY + H*v/255, minY+0.55, maxY-0.55)`.
- `s = severity`, `size = sqrt(s)`, `torsoDepth = TORSO ? clamp((s-0.38)/0.46, 0, 1) : 0`.

| kind | radiusX / W | radiusY / H |
|---|---|---|
| SLASH | 0.12 + 0.29 size | 0.035 + 0.10 size + 0.22 torsoDepth |
| PUNCTURE | 0.05 + 0.15 size | 0.04 + 0.13 size |
| BRUISE | 0.11 + 0.24 size | 0.10 + 0.23 size |
| BLAST, BURN | 0.14 + 0.31 size | 0.12 + 0.26 size |

- Stage shrink: SCAR: SLASH `radiusY = H*(0.02 + 0.035 size)`, others both radii x0.78; SCAB x0.96; MENDING x0.88.
- Angle: SLASH `0.30 + (noise(seed,6) - 0.5)*1.6` rad, others 0.
- Depth tier (for bone/organ detail): `level <= 4 -> 1, <= 8 -> 2, else 3`.
- Depth `= min(3.9, plane.zsize * min(0.74, 0.035 + s*(PUNCTURE ? 0.80 : 0.60 + 0.20 torsoDepth)))`; CLOTTED x0.7.
- Grid of **0.5 px cells** (twice skin resolution): `start = ceil((min+0.12)*2)/2`, step 0.5 while `p + 0.5 < max - 0.10`
  on both axes. For each cell centre `(dx, dy)` from the centre, rotated by the angle:
  `h = (dx cos + dy sin)/max(0.22, rx)`, `v = (dy cos - dx sin)/max(0.18, ry)`, `d = h^2 + v^2`,
  `n = noise(seed, round(px*2)*7349 + round(py*2)*19391)`; keep if `d * (0.74 + 0.59 n) <= 1` -> **surface** cell.
- A kept cell is also an **opening** (skin cut away) if (`:165-175`): stage is FRESH or CLOTTED; CLOTTED needs
  `d <= 0.75`; `kind.cutsSkin(severity)` (SLASH/PUNCTURE always, BLAST >= 0.26, BURN >= 0.60, BRUISE never); BLAST also
  `d < 0.52 && n < 0.62`; BURN also `d < 0.60 && n < 0.48`.
- If no cell qualified (tiny puncture/slash), one cell at `floor(x*2)/2, floor(y*2)/2` (clamped) is used (`:152-159`).
- Openings from all marks of a part are merged per pixel, deeper wins (`:81-88`).

### 3.3 Holes in the skin - `client/injuryclip/InjuryWoundMesh.java:107-205`
Each opening cell is cut out of every skin/outer-layer face of the part that faces outward on that cell's side
(plane-space normal z < -0.0001), by Sutherland-Hodgman clipping against the cell's 4 edges and its depth plane
`z <= front`. Outer layers (inflated 0.25-0.5) lie in front of `front` so they are cut too, and get **rim walls** from
their surface down to the skin surface, textured with the face's own skin UVs (`bridge`, `:194-205`). Only cell edges
not shared with another opening cell get walls.

### 3.4 Recessed tissue inside openings - `InjuryWoundMesh.submit`, `:210-251`
Per cell, with `z = front + depth` (inward):
- Floor quad at `z`, `textures/entity/injury/muscle_fibers.png`, UV 0..1 per cell quad, `entityCutout`, tint white.
  BURN cells use the same texture tinted `0xFF643B37` (charred).
- Walls on boundary edges from `front` to `z` (same texture/tint as the floor).
- Bone plate (`regrowth_bone.png`, cutout): tier 3, not TORSO, not BURN, on the first cell or cells with
  `noise(bits(x0), bits(y0)) > 0.6`; inset 16% of the cell, at `z - 0.025`.
- TORSO tier 3 non-BURN side-face cells:
  - ribs: cell centre y < 5.5 and `floorMod(floor(y0*2), 3) == 0` -> bone strip from `(y0, z-0.18)` to
    `(y0+0.18, z-0.12)`;
  - otherwise if `noise(bits(x0), bits(y0)) > 0.24`: a raised 2-triangle "organ" pyramid (lip `z-0.08`, peak `z-0.23`,
    heart `z-0.34`) on muscle texture tinted: heart `0xFFAE343D` if FRONT face and 3 < y < 6.5 and |x-0.5| < 0.9;
    lungs `0xFFF4A9B5` if y < 6.2; else organs `0xFFC86E90`.
  (`bits` = `Float.floatToIntBits`.)

### 3.5 Surface colour tiles - `InjuryTraumaMesh.submit`, `:187-273`
Every non-opening surface cell gets a flat coloured quad 0.018 px **outside** the base skin (`front - 0.018`) on
`entityTranslucent(textures/misc/lantern_fluid_white.png)` (1x1 white), colour from the table below; some cells are
raised boxes (`rise`, 4 side walls + top at `front-0.018-rise`). Cells are grouped by colour into one draw each.

Colour `color(kind, stage, n)` (`:419-459`), L = mark level 1..12:

| case | colour |
|---|---|
| BRUISE fresh (healed < .25) | L<4 `0x65834983`; L<8 `0xA46A356A`; else n>.54 `0xD446274E` / `0xD6663556` |
| BRUISE healed < .55 | L<4 `0x60584A86`; else n>.5 `0xA0463A7C` / `0x94564884` (blue-purple) |
| BRUISE healed < .80 | L<4 `0x50828C46`; else n>.5 `0x80788A40` / `0x748C9248` (green-yellow) |
| BRUISE healed >= .80 | `0x48B8A848` (faint yellow) |
| BURN fresh | L<=4 n>.5 `0xA9D85B47` / `0x9FBA3732`; L<=8 n>.64 `0xF5DF9876` / `0xDCB34A34`; else n>.72 `0xFF852F31`, n>.40 `0xEF492F32`, else `0xF3312529` |
| BLAST fresh | n>.57 `0xB1984A3C` / `0xCE802F32` |
| SLASH, PUNCTURE fresh | `0xB88A2836` |
| CLOTTED (BURN, or BLAST that does not cut) | same as fresh |
| CLOTTED (others) | n>.6 `0xE040111A` / `0xD8561A1F` |
| SCAB | BURN: n>.6 `0xF22E1E18` / `0xEE4A2E22`; others: n>.66 `0xF0392216`, n>.3 `0xF0583524`, else `0xEC6E4630` |
| MENDING | n>.5 `0x8CDC8E88` / `0x78E8A6A0` (pink new skin) |
| SCAR | BURN: n>.5 `0x58EED0C4` / `0x40D9AEA2`; others: n>.7 `0x48E6BDB2` / `0x5CF2D8CE` |

Rise (`:405-417`): SCAB n>.62 -> 0.055 (BURN 0.04); MENDING/SCAR 0; otherwise BURN L>=5 and n>.64 -> `0.08 + 0.29 n`
(blisters/char); BRUISE L>=7 and healed<.25 and n>.33 -> `0.045 * L` (swelling, up to 0.54 px); else 0.

Inside openings (on top of 3.4):
- CLOTTED, n > .36: clot quad at `front + min(0.12, depth*0.3)`, n>.78 `0xF4280A0D` else `0xF23A0E13`.
- FRESH wet glint: `phase = (n*7.3 + gameTime*0.015) % 1 > 0.94` -> quad inset 20% at floor - 0.02, `0xB4F6B4B0`
  (sliding highlights; period ~67 ticks).
Scars: drawn after marks, at `front - 0.012`, SCAR colour, never on a pixel already used by a mark (`:250-257`).

### 3.6 Fresh blood trail on the skin - `:258-266`, `:341-362`
Only if region `bleeding` bit, palette bleeds (players: yes) and client gore preference != OFF
(`client/GoudaTryClientPreferences.java:25-35`; default FULL). For each mark with `bleeding`, level >= 3 and an
opening, patches are recomputed on the **visible** part (outer layer if visible, else skin):
- under each opening cell with noise > .64: a 0.28 px drip below it at `front - 0.034`;
- on side faces only: a trail starting at the lowest opening edge, `2 + floorMod(gameTime/3 + seed, 4)` segments
  (cycles 2..5 every 3 ticks), each 0.39 px long, width `0.19 - 0.023 i`, wandering `(noise-0.5)*0.12` px sideways,
  clamped 0.15 from the face edges, at `plane.minZ - 0.032`, stopping 0.08-0.14 px above the segment bottom.
- Colour `0xEA701621`.

### 3.7 Scars - `injury/InjuryScars.java`, `injury/ScarFadeService.java`
- Server-only list per region, max 3 (`:18`); a new life (epoch) clears all; a missing region clears its own.
- Created when the published appearance changes (`update`, `:72-103`): for each previously published mark whose
  `peakLevel` qualifies (SLASH/PUNCTURE >= 5, BLAST >= 6, BURN >= 7, BRUISE never, `:57-65`): if no mark of the same kind
  remains at exactly the same site, AND (another kind now occupies that site [surgical closure] OR the old mark had
  `healed >= 0.5`), a scar of size = old peak is added (replacing a same-kind scar at that site). Over 3, keep largest.
- Fade: every 20 ticks each scar loses `peak/seconds` severity, `seconds = 1200` (20 min) normally, `30` for
  whole-body regrowers; removed at <= 1e-6 (`injury/ScarFadeService.java:15-31`, `injury/InjuryScars.java:41-54`).
  Clients see it shrink in 12 steps (patch size uses the faded severity).

### 3.8 Dressings (bandaged region) - `:190-199`, `:364-398`
If `dressed`: NO openings, no colour tiles; instead for every non-bruise mark (or, if none, the strongest mark, or a
default `SLASH at FRONT (128,128) severity 0.20`):
- Layout recomputed on the visible part (outer layer if visible) so the pad sits over the sleeve.
- Gauze pad: box over the patch's surface-cell bounds +0.34 px each way, clamped 0.03 inside the face, base at
  `plane.minZ - 0.025`, raised 0.15 px, `textures/entity/injury/bandage_wrap.png`, cutout, white.
- Non-bruise: blood blot on the pad at `plane.minZ - 0.178` over surface cells with `noise <= 0.30 + 0.45*(1-healed)`;
  colour healed < .3 `0xC4701820`, < .65 `0xB0603024`, else `0x80704C38` (red -> brown -> faded).

---------------------------------------------------------------------------------------------------

## 4. Generic (untyped) wound - `InjuryWoundMesh.cells`, `:83-106`

Used when the region has `level > 0` but no typed marks/scars/dressing (e.g. trauma data from another epoch, or an open
wound without marks). FRONT face only, 1 px cells.
- Centre: `cx = (x0+x1)/2 + (noise(variant,11)-0.5)*2*max(0, W*0.16 - 0.2)`,
  `cy = segMid + (noise(variant,29)-0.5)*2*max(0, Hseg*0.2 - 0.2)`. This is also the stable "anchor" used as the blood
  drip origin (`:88-91`).
- `rx = W*(0.16 + 0.06 L)`, `ry = Hseg*(0.12 + 0.06 L)`, L = level 1..3.
- Every whole cell NOT touching the segment border (keeps a 1 px skin frame) with
  `(dx^2+dy^2) * (0.82 + 0.30*noise(variant, x*7349 + y*19391)) <= 1` is an opening.
- `depth = min(zsize*0.4, 0.35 + 0.25 L)`; tissue drawn as 3.4 with `severity = L` (bone plates at L=3).
- Bleeding drip site: the anchor (or the first bleeding typed patch's anchor, `client/InjuryWoundLayer.java:129-136`).

---------------------------------------------------------------------------------------------------

## 5. Limp / hanging limbs (broken limbs) - `client/injuryclip/LimpLimbMotion.java`, `LimpLimbGeometry.java`

### 5.1 Inputs - `injury/LimbSupportVisualState.java`
Per limb region byte at bit offset `(ordinal-2)*8`: bits 0-4 `= 1 + round(support*15)` if broken (0 = not broken), bit 5
splinted, bit 6 disabled (`:19-31`). Client `support = encoded==0 ? 1 : (encoded-1)/15`.
Server `support = missing ? 0 : !broken ? 1 : clamp(max(integrity/0.60, splinted ? 0.40 : 0), 0, 1)`
(`injury/LimbFunction.java:14-20`). `broken` is set at integrity 0 and cleared at >= 0.60 (Phase 1 1.2). So a limb
starts limp when it breaks and firms up linearly as integrity regrows to 0.60; a splint caps looseness at 0.6.

### 5.2 Per-entity pendulum (client simulation, each client independently) - `LimpLimbMotion.java:23-165`
Created only while any limb is broken (`sections != 0`); dropped once nothing is broken and all supports >= 0.995.
Reset on entity replacement or epoch change. Updated once per entity tick (catch-up if several), sampled per frame with
partial-tick interpolation.
- Observed motion: `velocity = travel/elapsed` (zeroed on discontinuity: > 4 ticks, |travel|^2 > 9, non-finite yaw),
  `accel = velocity - prevVelocity`, `turn = clamp(wrapDeg(yaw - prevYaw)/30, -1, 1)` (body yaw), frame `up` = gravity
  up (mod's variable gravity; world up normally), `forward` = body-yaw horizontal, `side = forward x up`.
  `forwardPull = clamp(accel.forward*2.2, -1, 1)`, `sidePull` likewise, `rise = clamp(accel.up, -0.4, 0.4)`,
  `speed = min(0.8, |horizontal velocity|)`, `stride = (stride + 2.5 speed) mod 2pi` (`:67-93`).
- Per side (L/R arm, L/R leg): supports smoothed `s = lerp(0.32, s, target)` per tick. `sign = right ? 1 : -1`,
  `sway = sin(stride + (right ? pi : 0)) * speed`, `upperDrive = splinted(upper) ? 0.12 : 1`,
  `lowerDrive = splinted(lower) ? 0.08 : 1` (`:123-143`). Springs `step(target, min, max, k, damping)`:
  `v = (v + (clamp(target,min,max) - a)*k)*damping; a = clamp(a+v, min, max)`, v=0 when clamped (`:156-162`):
  - pitch: target `upperDrive*(0.50 forwardPull + 0.28 sway + 0.30 rise)`, range [-0.45, 0.45], k 0.21, damping 0.73;
  - roll: target `0.10 + upperDrive*(0.14 sign*sidePull + 0.11 sign*turn)`, range [0.025, leg 0.19 / arm 0.29],
    k 0.24, damping 0.70;
  - bend: target `rest + lowerDrive*(0.68 forwardPull - 0.46 sway + 0.12 turn*sign)`, rest leg 0.20 / arm -0.18,
    range leg [-0.16, 1.0] / arm [-0.90, 0.26], k 0.15, damping 0.76.
- Pose (radians): `upperLoose = 1 - sUpper`; `lowerLoose = 1 - (splintedLower ? sLower : min(sUpper, sLower))`;
  `pitch`, `roll * sign`, `lowerPitch = bend`, `lowerSplinted` (`:145-150`).
  When knocked out, `KnockoutRagdollClient.limb` supplies the pose instead (knockout system, out of scope; it falls back
  to this pendulum when not knocked out, `client/injuryclip/KnockoutRagdollClient.java:39-73`). Kneeling on a
  destroyed shin uses the fixed pose `(0, 1, 0, 0, 1.6, false)` (`client/KneelClient.java:18`, Phase 2 5.2).

### 5.3 Applying it - `LimpLimbGeometry.java`
- Bound only if `upperLoose >= 0.002 or lowerLoose >= 0.002` and the upper segment is present
  (`client/InjuryRenderMask.java:190-196`). Bound to the base part and its outer layer (the outer layer, being a child,
  does not re-apply the root rotation but shares the bend) (`:36-46`).
- **Shoulder/hip hang** (`applyRoot`, `:62-73`): after the part's own `translateAndRotate`, multiply by
  `authored^-1 * slerp(authored, hang, upperLoose)`, `authored = rotZYX(zRot, yRot, xRot)` (the animated pose),
  `hang = rotZYX(roll, 0, pitch)`. Fully loose = arm/leg hangs straight down (pitch ~0) swung by the spring, splayed
  outward by roll (~0.10 rad). Non-unit part scales are divided out and re-applied.
- **Elbow/knee bend** (`bendFor`, `:48-54`): only if the lower segment is present and `lowerLoose >= 0.002`.
  `upper = lerp(upperLoose, part.xRot, pitch)`; `desired = splinted ? (leg 0.10 : arm -0.14) : lowerPitch - upper`;
  `angle = clamp(desired, leg [-0.18, 1.12] / arm [-1.05, 0.28]) * lowerLoose`; ignored if |angle| < 0.002.
  Joint `jointY` = 6 (leg) / 4 (arm).
- **Deformation** (`Bend.apply`, `:17-28`; `client/injuryclip/InjuryCubeClipper.java:128-179`): for a vertex at y,
  `t = clamp((y - jointY + 1)/2, 0, 1)`, `a = angle * smoothstep(t)` (`t^2(3-2t)`), rotate (y-jointY, z) about the
  X axis by `a`: `y' = jointY + (y-j)cos a - z sin a`, `z' = (y-j) sin a + z cos a`. Faces are split at `jointY-1`,
  `jointY`, `jointY+1` so the crease is continuous; everything above `jointY-1` is untouched. The SAME bend is applied
  to skin, outer layer, wound holes, wound meshes, stains, wreck geometry, embedded arrows and armour, so all stay
  attached. Normals are rotated by the angle at the face's mean y.
- Medical-screen preview uses a static pose: `pitch 0, roll +-0.10, lowerPitch leg 0.20 / arm -0.18`
  (`client/InjuryPlayerPreview.java:64-74`).

---------------------------------------------------------------------------------------------------

## 6. Wrecked limb (destroyed but attached) - `client/WreckedLimbLayer.java`

- Trigger per limb region: present, `broken`, and client `support <= 0.001` (encoded value 1, i.e.
  `round(support*15) == 0`, so integrity/0.60 < 1/30 -> **integrity < 0.02**, and NOT splinted since a splint gives
  support >= 0.40) (`:66`). Same test as the server's "hanging by a tendon" (`injury/JointService.java:163-165`,
  `integrity < .02`) and `InjuryStance.destroyed`. Clears as soon as support rises. Part must be visible. No armour,
  skin-texture or invisibility check (section 12).
- Seed `= player.getUUID().hashCode() * 31 + ordinal * 977` (deterministic on every client) (`:63`, `:69`).
- Segment box in part pixels (`:84-94`): arms x `L: -1..(slim 2 : 3)`, `R: (slim -2 : -3)..1`; legs x -2..2; z -2..2;
  y upper arm -2..4, forearm 4..10, thigh 0..6, shin 6..12.
- Drawn in the part pose + limp root + bend (`:99-103`), three passes:
  1. **Blood film**: whole box inflated 0.08 (x/z) and 0.02 (y), `entityTranslucent(lantern_fluid_white)`, `0x705A0A10`.
  2. **Torn flesh**: on the 4 side faces only, a grid of `across` (front/back: round(width), sides: 4) x `down`
     (round(height), 6) cells; each cell kept if `hash01(seed, face, i, j) <= 0.5`; quad raised 0.06 px off the face,
     `muscle_fibers.png` cutout, tint grey `shade(0xFFFFFFFF, 0.55 + 0.4*hash01(seed+7, face, i, j))`.
     UV = planar `((coord+8)/32)` clamped 0..1 (u from x or z, v from y) (`:188-196`).
  3. **Bone splinters**: 3 boxes, `regrowth_bone.png` cutout, `0xFFE8DCC8`. k = 0..2: face `(int)(hash01(seed+101,k,0,0)*4) & 3`
     (0 front, 1 back, 2 -x, 3 +x), height `y = y0 + (y1-y0)*(0.2 + 0.6*hash01(seed+103,k,1,0))`, length out
     `1.0 + 0.6*hash01(seed+107,k,2,0)` px beyond the face and 0.6 px into it, cross-section 0.7 px x 1.2 px (y +-0.6),
     centred on the face (`:123-139`).
  `hash01(seed,face,i,j)`: `n = seed ^ face*0x45d9f3b ^ i*0x119de1f3 ^ j*0x27d4eb2d; n^=n>>>16; n*=0x7feb352d;
  n^=n>>>15; n*=0x846ca68b; n^=n>>>16; return (n&0x7fffffff)/2147483647f` (`client/RegrowthShapes.java:135-143`);
  `shade` multiplies RGB, keeps alpha (`:37-41`).

---------------------------------------------------------------------------------------------------

## 7. Blood stains on skin, clothes and armour

### 7.1 Server rules - `injury/StainService.java`, `injury/StainState.java`
- Per region level 0..15 (4 bits each in `regions`); patches `BloodSplat(region, site, kind, size 1..255, seed,
  rgb, bornGameTime)`, max 9 per region, 40 per body, oldest dropped (`injury/BloodSplat.java:16-18`,
  `injury/StainState.java:90-99`). One mixed `skinColor` (used only for synthesized patches, 7.2).
- **Own cut**: SHARP hit with contact -> region +4, SPLASH at the exact wound site (else random face/exposed site),
  `size = clamp(70 + damage*14, 70, 255)`; 60%: also a RUN at the site, size `size-30+rand(0..59)`
  (`injury/StainService.java:49-66`).
- **Bleeding**: every 20 ticks, every present region with `bleedingRate > 0`: +2, region below +1, and a trickle:
  chance `clamp(0.18 + rate*0.25, 0.18, 0.7)` unless >= 4 RUNs younger than 1200 ticks on it; site = first bleeding
  mark's site (else `exposed(FRONT, visualSeed)`; TOP/BOTTOM -> FRONT v=40), `u = clamp(u + rand(-30..30), 10, 245)`,
  `v = clamp(v + 10 + rand(0..19), 0, 250)`, `size = clamp(80 + rate*60 + rand(0..59), 60, 255)` (`:216-262`).
- **Hitting something that bleeds** (anything with a fluid profile; colour = victim's blood colour): declared striker
  part, else empty main hand = both fists (+3 leading, +2 other), else the weapon. Patches (`mark()`: `u = 25+rand(206)`,
  v in the given band, `size = clamp(55 + force*12 + rand(50), 40, 255)`, `:198-205`):
  fist = SMEAR FRONT v195-250 (knuckles), 60% SPRAY (front/side) v80-220, 30% SPLASH BOTTOM v40-215; knee = SMEAR FRONT
  v185-252 + 60% SPRAY v120-240; foot = SPRAY FRONT v150-250 + 50% SMEAR side v170-252; elbow SMEAR BACK v200-250;
  head SMEAR FRONT v20-110; body SPRAY v20-200 + SMEAR v40-160; weapon = weapon level += amount+1 (slot-bound), 35%
  forearm SPRAY FRONT v60-240, and if force >= 6, 25% chest SPRAY v10-150 (`:116-195`).
- **Washing/drying** every 20 ticks: in water -4 per region, in rain -1, otherwise -1 every 600 ticks (full 15 -> 0 in
  7.5 min); weapon also -1 per 200 ticks. Level 0 drops that region's patches. Respawn = clean (`:228-266`).

### 7.2 Painting the per-player blood texture - `client/InjuryBloodAtlas.java`
- One dynamic RGBA texture per bloodied player, **128x128** = the 64x64 skin UV layout at 2x
  (`dynamic/blood/<uuid>`); repainted when the StainState changes, the skin model (slim) changes, or once per 20 ticks
  while any patch is younger than 2400 ticks; released 30 s after last use (`:36-98`).
- Patches = all splats plus, for a stained region with no splats, `1 + level/5` synthesized ones from
  `SplittableRandom(uuidLo ^ uuidHi*31 + ordinal*7919)` (`:170-184`). A splat of a level-0 region is not painted.
- Placement: part skin box (`:340-349`) - head `(u0,v0) box -4,-8,-4 8x8x8`; torso `(16,16) -4,0,-2 8x12x4`;
  R arm `(40,16) x (slim -2 : -3), -2, -2, w (3:4) x12x4`; L arm `(32,48) -1,-2,-2`; R leg `(0,16)`; L leg `(16,48)`
  `-2,0,-2 4x12x4`. Segment = upper/lower half split at `top + 6`. Site -> face plane point -> model point ->
  texture pixel via the face polygon's UVs (`:186-238`, `:377-391`). Side faces paint in a strip that **wraps around**
  the part (u from `u0` to `u0 + 2d + 2w`, v over the whole limb height), so marks spill round corners and runs flow
  past the elbow/knee; TOP/BOTTOM faces clip to their own rectangle. "Down" = texture direction of model +y on that face.
- Opacity `0.45 + 0.55*min(1, level/8)`. Wet factor `wet = 1 - min(1, age/2400)`, colour = lerp(dry, fresh, wet^0.7):
  red blood fresh (0.62, 0.03, 0.045) dry (0.29, 0.055, 0.04); other colours fresh `rgb*1.05`, dry `rgb*0.5 +
  (0.06, 0.03, 0.02)` (`:240-253`). Per-pixel jitter `0.86 + 0.28*hash`, darker where overlapping; final alpha capped
  0.96 (`:111-131`, `:156`).
- Shapes (texel units at 128 res, `size = splatSize/255`):
  - SPLASH: lobed blot radius `(1.1 + 2.6 size)*2` with sin(3a), sin(5a), sin(9a) edge noise; `2 + rand(3 + 5 size)`
    droplets at 1.25-2.45 radius; on side faces 0-1 (+1 if size > .55) drips (`run` at `size*0.45`) (`:256-282`).
  - RUN: line of dots down-body, full length `(3.5 + 11 size)*2`, **creeps** to full over 600 ticks
    (`0.3 + 0.7*age/600`), width `(size > .65 ? 0.95 : 0.7)`, gaussian wander <= 5 texels, tapering, bead at the end;
    on TOP/BOTTOM a 0.7-size splash instead (`:285-299`).
  - SPRAY: `7 + 24 size` specks, gaussian around a random bias angle, spread `(1.6 + 4.4 size)*2`, 1 in 4 streaked
    (`:302-314`).
  - SMEAR: streaky band length `(2.5 + 5 size)*2`, half-width `(0.7 + 1.1 size)*2`, fading along the stroke
    (`:317-336`).
  RNG: `java.util.SplittableRandom(splat.seed)` - a port must reproduce SplittableRandom (`nextInt`, `nextDouble`,
  `nextBoolean`, `nextGaussian`) exactly for cross-client identical shapes, or accept local variation.

### 7.3 Stain shells (where the texture is drawn) - `client/InjuryStainLayer.java:67-140`, `InjuryStainShell.java`, `InjuryStainSurface.java`
- Skipped if `isInvisible`. Head/torso: the part's skin box pushed out on every side by `grow`; limbs: one 12 px box
  per limb split at the joint into UPPER/LOWER segments, each with its own grow (thigh in leggings, shin in boots meet
  flush; no inner cap). Both halves draw if either has blood; a missing segment is skipped. Slim skin + armour: the
  box is drawn 4 wide but samples the 3-wide skin UVs (`InjuryStainShell.java:56-82`).
- `grow` per region surface (`InjuryStainSurface.java:26-128`): bare skin 0.30 (just over the 0.25 outer layer);
  vanilla armour 1.06 (helmet/chest/boots) or 0.56 (leggings); custom humanoid armour model = `(cubeWidth - bare)/2 +
  0.06` if 0..3; non-humanoid armour model, a block/skull on the head -> hidden. Elytra and items without a humanoid
  equipment layer count as bare skin. Shins use boots if present, else leggings.
- Drawn `entityTranslucent(<blood texture>)`, colour `0xFFFFFFFF`, order 1, in the part pose + limp root + bend.
- Not gated by the gore preference (only the weapon drip is). Not drawn in first person.
- Weapon: no on-item stain is drawn; a held bloodied weapon drips one particle every `max(4, 26 - weapon*1.5)` ticks
  from ~0.38 side / 0.42 forward / 0.36 height (`:206-221`) - vanilla particle; must become 3D VFX in the port.

### 7.4 Frostbite (rides on the stain layer; port only if frost is ported) - `:147-181`
Head (whole 8x8x8 box) and hands/feet (bottom `min(6, 2 + level/2)` px of the forearm/shin) get a skin-UV box inflated
0.22 with `textures/misc/injury_frostnip.png` (level < 7) or `injury_frostbite.png` (>= 7), alpha `60 + 25 L` (nip) /
`150 + (L-7)*105/8` (bite); hidden on covered/suit regions.

---------------------------------------------------------------------------------------------------

## 8. Pale face from blood loss - `client/InjuryPallorLayer.java`

- `p = clamp((0.85 - volume) / (0.85 - 0.25), 0, 1)`; skip if `p < 0.02`, invisible, or ANY item in the head slot
  (`:26`, `:41-45`). Volume is the synced `BloodState.volume` (quantized 1/400, Phase 1 7.5).
- `alpha = min(255, round(p^2*150 + p*40))` (max 190); colour `alpha<<24 | 0xDCE0EA` (cold white)
  (`:46-48`).
- Draws the WHOLE posed player model again with `entityTranslucent(textures/misc/injury_pallor.png)`, order 1. The
  64x64 texture is opaque white only on the head base skin area (u 0..31, v 0..15 minus the two unused 8x8 corners),
  transparent elsewhere (hat layer included, so an opaque hat pixel stays on top); eye hollows at row 12 x 9,10,13,14
  `(150,140,175)`, grey lips row 14 x 10..13 `(185,180,200)` (`tools/vfx/create_injury_pallor.py`).
- Everyone sees it. No first-person effect from this layer (screen effects are `InjuryFeedbackClient`, out of scope).

---------------------------------------------------------------------------------------------------

## 9. First person - `mixin/client/AvatarRendererInjuryHandMixin.java`, `client/InjuryClientEvents.java:55-71`

- Wraps the vanilla bare-arm draw (`AvatarRenderer.renderHand`): the arm is captured as an immutable snapshot with
  wound holes (profiles of BOTH arm regions), the limp hang (`LimpLimbMotion.sample`, never the knockout ragdoll) and
  elbow bend (`client/injuryclip/InjuryModelSnapshot.java:21-31`). Then, in the arm pose + limp: generic wound cells
  (`kind == null` only), typed marks/scars/dressings for upper and lower arm on the sleeve as outer layer, blood trails;
  and the Phase 2 lower-stump cap (`:56-93`). Same armour coverage and biological-skin rules as third person.
- Missing upper arm -> no arm. Future Flash prosthetic keeps its own material (mod-specific).
- Unusable hand (missing or disabled): `RenderHandEvent` is cancelled (held item not drawn) and the bare retained arm is
  drawn instead, unless upper arm missing, invisible, scoping, or VR owns the arms (`client/InjuryClientEvents.java:55-71`).
- NOT in first person: stains, wrecked limb, pallor, embedded objects, dislocation (animation layer only affects the
  third-person model as far as this code shows).

---------------------------------------------------------------------------------------------------

## 10. Dislocated arms (pose only) - `client/InjuryJointClient.java`, `assets/goudatry/player_animations/injury_reactions.json:1211-1373`

- Server: `JointState` bit per limb region = joint at its top (shoulder/elbow/hip/knee). Causes
  (`injury/JointService.java:86-117`): blunt contact hit with `force = damage/capacity >= 0.5`, chance
  `(force - 0.5 + 0.1)*0.7`; fall damage `share = damage/maxHP >= 0.25`, chance `(share - 0.2)*1.5`, random side, 60%
  hip else knee; grab slams via API. Set by a crouch-use with an empty hand; whole-body regrowers snap back after
  `20/regrowth` ticks; cleared on respawn or when the segment is lost.
- Client, every client tick for every player: per arm, wanted clip = shoulder if upper-arm bit, else elbow if forearm
  bit, else none. On change: play on a per-side animation layer (`goudatry:injury/joint_left|right`, priority 1600)
  with standard fade-in 4 ticks EASE_OUT_SINE; on release play `injury.joint_settle_<side>` (0.2 s of zero rotation)
  with a 3-tick fade (`:40-81`). Uses PlayerAnimationLib; posing via clips keeps the outer layer attached.
- Clips (2.0 s loops, Bedrock-style degrees `[x, y, z]`, positions in pixels):
  - `dislocated_left_shoulder`: left_arm rotation `[-12,-30,-12]` @0, `[-8,-30,-14]` @1 s, back @2 s; position
    `[0, -1.5, 0.4]` (arm dropped out of the socket).
  - `dislocated_left_elbow`: rotation `[-26,48,-6]` @0, `[-29,48,-6]` @1, `[-26,48,-6]` @2.
  - Right side mirrors y/z: shoulder `[-12,30,12]`/`[-8,30,14]`, elbow `[-26,-48,6]`/`[-29,-48,6]`.
  Axis/sign conventions follow PlayerAnimationLib (not verified here against Horizon's skeleton).
- Hips/knees: no pose (would stop the walk); they show only as weakness/limp gait.

---------------------------------------------------------------------------------------------------

## 11. Embedded arrows/tridents (later phase; note only) - `client/InjuryEmbeddedLayer.java`

Arrows/tridents stuck in the player (`embedded_objects`, synced to all) are drawn with the vanilla arrow/trident models
at the wound-site placement (same face remap, 0.55 clamp and plane mapping as 3.2) on the struck segment, along the
synced flight direction `(dx,dy,dz)`, sunk 1.2 px (arrow) / 0.6 px (trident), following limp root and bend
(`:72-129`). Spectral/tipped textures by kind. Not in first person.

---------------------------------------------------------------------------------------------------

## 12. Contradictions, quirks and suspected bugs (code wins)

1. **Surface marks sit under the outer skin layer.** Colour tiles are at base-skin + 0.018 px, scars + 0.012
   (`client/injuryclip/InjuryTraumaMesh.java:224`, `:255`); the sleeve/jacket is inflated ~0.25 px. Opaque outer-layer
   pixels therefore hide bruises, burn/scab colours, scars and the edges of cuts; only openings (cut through both
   layers), dressings and blood trails (placed on the visible outer layer) are guaranteed visible. Same for the wreck
   flesh patches (0.06 px) and film (0.08 px). (Derived from geometry; not observed in game.)
2. Generic wound cells have `region == null`, so a TORSO generic level-3 wound gets bone plates instead of ribs/organs
   (`InjuryWoundMesh.java:221`, `:236`).
3. `InjuryWoundLayer` and `WreckedLimbLayer` have no `isInvisible` check (pallor, stains and embedded do); wounds may
   float on invisible players. Wrecked limbs also ignore armour coverage and suit skins (hidden inside armour only by
   geometry).
4. Any item in the armour slot (elytra, carved pumpkin in head slot) hides wounds of the covered regions, while stains
   treat elytra as bare skin (`InjuryWoundMask.java:85-89` vs `client/InjuryStainSurface.java:92-93`).
5. Blood volume pallor is hidden by any helmet-slot item, including a non-covering one.
6. `TRAUMA_VISUAL` is not saved; it is rebuilt from the body on login (`injury/InjuryService.java:103`). Scars ARE saved
   server-side, so they survive relog.
7. Stains are not gated by the gore preference; wound blood trails and particles are.
8. Trauma visuals are quantized (12 steps) before healing stage is computed, so `healed` jumps in 1/12 steps and
   `MENDING` vs `SCAB` boundaries are quantized.
9. Wet-glint and blood-trail animation use level game time; they freeze when the game is paused (not partial-tick
   interpolated).
10. Weapon stains are tracked per hotbar slot, not per item: moving the item to another slot loses the drip; another
    item put into that slot drips.

---------------------------------------------------------------------------------------------------

## 13. Port notes

Textures to copy or regenerate (none of these are in `goudatry-horizon/assets` yet; it has `stump.png` and
`skin_fallback.png`):
- `textures/entity/injury/muscle_fibers.png` (1254x1254, ~1.3 MB; mapped 0..1 on every 0.5 px cell - a 64x64 or
  128x128 downscale would look the same at that scale).
- `textures/entity/injury/regrowth_bone.png` (64x64; generator `scripts/generate_injury_bone_texture.py`).
- `textures/entity/injury/bandage_wrap.png` (64x64).
- `textures/misc/injury_pallor.png` (64x64; generator `tools/vfx/create_injury_pallor.py`, trivial to rebuild).
- `textures/misc/lantern_fluid_white.png` (1x1 white; use the engine's white texture).
- `textures/misc/injury_frostnip.png`, `injury_frostbite.png` (64x64; `tools/vfx/create_injury_stain_textures.py`)
  only if frost is ported.
- `muscle_fibers_white.png` is mob-only (non-red blood palettes; `client/MobWoundPalette.java`).
- Per-player blood texture is generated at runtime (7.2).

Java mechanisms with no direct Horizon equivalent:
- Skin hole cutting and elbow/knee bending are a mixin into `ModelPart.Cube.compile` and `ModelPart.render`
  (`mixin/client/ModelPartInjuryClipMixin.java`), applied to every child part (outer layers) and to armour models. The
  port needs its own body-part mesh builder that can subtract cells from both skin and outer-layer boxes, add rim walls,
  and bend vertices around the joint, for skin, overlay, armour and attachments alike.
- Limp root rotation is a quaternion slerp between the animated pose and the hang pose; the port's animation system
  must expose the final per-bone rotation so the slerp can be layered on top.
- Dislocation uses PlayerAnimationLib clips with fade modifiers.
- Stains depend on a dynamic texture per player in skin-UV space and on the vanilla equipment asset/armour model API to
  measure armour thickness.
- Wound colour tiles use a translucent render type over a white texture; must stay compatible with shader packs
  (memory rule: all features must work with Iris shaders and on servers).

Open design choices:
1. **Multiplayer**: everything in this spec is already public in Java (no owner-only data needed). The only owner-only
   input is `BODY`; keep all visuals driven by the public, quantized records so remote and local players look the
   same.
2. **Determinism**: wound shapes, wreck and blood patches are seeded and identical on every client IF the port copies the
   hash functions, Java int overflow, float maths and `SplittableRandom` exactly. Limp pendulums are simulated per
   client from observed motion (not synced) and may differ slightly between viewers - acceptable in Java.
3. Whether to fix quirk 12.1 (draw surface marks above the outer layer, or cut the outer layer under bruises too).
4. Whether wounds should show through non-armour items in armour slots (elytra, pumpkin) - quirk 12.4.
5. Weapon drip and all blood particles are vanilla 2D particles in Java; Jack's rule is no vanilla/2D effects, so they
   need 3D mesh drops (also Phase 2 8.4).
6. First person shows no blood stains on the player's own hands/forearms; decide whether the port should.
7. Gore preference currently affects only trails/particles; decide whether stains/pallor should respect it.
8. Whether to keep `TRAUMA_VISUAL` unsaved (rebuild on login) or persist it.
9. Mod-specific surfaces (Deadpool outfit, Absolute/Sixth Dimension suits, Future Flash prosthetic, MobWoundPalette
   recolouring for non-red blood) can be dropped or stubbed for the Horizon port.
10. Hit placement needs the server-side posed anatomy contact (Phase 1); without it every mark falls back to the
    seeded `exposed` site, which reads as "random but stable".
