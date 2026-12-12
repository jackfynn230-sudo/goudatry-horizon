# Injuries, Phase 2: amputation

Status: third round of play-test fixes (commit `b4eaf48`) built into GTmod
(`native-11cd443-32f06974b965`, Dec 6 SDK). It compiles cleanly and the unit tests pass. The fixes
themselves are **not play-tested yet**. The
checklist is [PLAYTEST_PHASE2.md](PLAYTEST_PHASE2.md). The Java rules this ports are in
[JAVA_PHASE2_SPEC.md](JAVA_PHASE2_SPEC.md).

## Jack's third play-test (Dec 11) and what changed

Jack's report: limbs are still invisible on the ground, the head drops as a default Steve head,
and a held shin has no skin and is too small. The save showed a mannequin shell (with the right
name and skin hash) next to each limb, so the shells existed but were never drawn:
`render_living_pre` isn't asked for mannequins or for invisible entities in this Horizon build.

1. **Frog shells.** The shell is now a vanilla mob, which `render_living_pre` is documented to
   cover: a `minecraft:frog` (nothing hunts frogs).
   - **Its NBT:** `NoAI`, `Invulnerable`, `Silent`, `NoGravity`, `PersistenceRequired`, and the
     same custom name, which now also carries the arm width.
   - **Not invisible.** If the hook still isn't asked, a frog shows where the limb lies, which
     tells us so at once.
   - **Cleanup.** Old mannequin and armour-stand shells are cleared.
   - **Diagnostics line:** `Limb shells: shelled/total | made N frogs, N failed, N old cleared |
     drawn N frames here`.
2. **Held limbs in the owner's skin, at real size.** The limb item model is empty in hands, as on
   the ground, and the mod draws the limb itself (`draw_severed`):
   - first person in `render_hand`, at vanilla's held-item spot, pointing out along the view;
   - third person in `render_player_post`, at the posed arm (`translateAndRotate`), held
     forwards in the fist.

   In the inventory and item frames it keeps the generic blocky icon.
3. **Heads in the owner's skin.** A beheading drops `goudatry:severed_head`, which carries the
   owner, `region: HEAD`, `severed_at`, slim and the profile.
   - It is shelled and drawn like a limb: the 8×8×8 head and its hat layer, with a neck stump
     (flesh, spine, bloody rim). It sits upright on the ground and is held in hand.
   - In the inventory it uses vanilla's player-head model with the stored profile, which
     Horizon may still show as Steve.
   - Heads dropped as `minecraft:player_head` before this build stay as they are.
4. **Where the skin comes from** (`owner_skin`): the local player's own skin, then the owner's as
   drawn on them if they're in view, then the downloaded skin named by its hash, then the plain
   fallback.

## Jack's second play-test (Dec 11) and what changed

1. **"The limbs are not visible on the ground."** The saved world had the limb item but no shell
   entity. Horizon's `start_riding` takes only mobs, boats, minecarts and seats (armour stand,
   display, marker, interaction) as vehicles, never an item, so each shell failed to mount and
   was discarded at once. Now:
   - **Following, not riding.** The shell stands on its own (`NoGravity`) and the server
     teleports it to its item every tick. The client draws the limb at the nearest limb carrier
     (within 2 blocks), so it doesn't trail.
   - **Fallback.** If `summon("minecraft:mannequin")` fails, the shell is an invisible marker
     armour stand instead. The skin then comes from the local player, or the hash for others.
   - **Upkeep.** Unclaimed shells (from a reloaded chunk) are adopted by a shell-less limb within
     1.5 blocks, or removed.
2. **"`/injury reset` doesn't reset the hitbox."** The game only asks `entity_size` again on a pose
   or scale change. Now any stance change (a cut, reset, death, or logging in legless) adds a
   1e-4 `minecraft:scale` modifier for one tick and removes it the next, so both sides ask again.
3. **Audit of what reset restores** (`/injury reset`):
   - **Already worked:** the whole body (limbs, wounds, blood, bandages and splints), full
     health, the penalties (recomputed next tick), the stumps and hidden armour (the next
     appearance sync), and the HUD.
   - **Fixed now:** the box, and the faint or concussion daze effects (nausea, slowness and mining
     fatigue that we put on; the same effects from potions are left).
   - **By design:** limbs already lying around belong to the old body. They retire and vanish 10
     minutes later.
4. **`/injury diagnostics`** now also prints:
   - the stance drop and the server box size;
   - `Limb shells: shelled/limbs | made N mannequins, N armour stands, N failed | drawn N frames
     here`.

   If ground limbs are still invisible, these numbers say which step fails.

## Jack's first play-test (Dec 11, Creative) and what changed

1. **"The stumps are default stumps, the foot is a foot, not my skin."** This was about the
   **cut-off limb**: its item model was a sculpted flesh-tone limb with a hand or foot. Now:
   - **On the ground and in flight**, the limb is drawn in the **owner's real skin** as a Minecraft
     box (the arm or leg's own skin pixels, its outer layer, a bloody cut end, the decay tint). See
     "Skin shells" below.
   - **In hand, in the inventory and in item frames** it's a plain blocky limb in a generic skin
     tone. An item model can't use a downloaded skin (see Known limits).
2. **"Without legs I still move normally."** Jack was in **Creative**, and Creative and Spectator
   skipped every penalty. Now **missing limbs** cost the same speed, jump, attack and mining in
   every game mode (`Body::amputation_impairment`). Pain, breaks and blood still cost nothing in
   Creative.
3. **"The hitbox is the same size."** `entity_size` answered from `old_size`. Once we had shrunk
   the box, `old_size` was our own 1.0-tall answer, which `stance_box` read as "already short" and
   so gave none. The next ask then put vanilla's 1.8 back. It now starts from vanilla's size for
   the pose (`event.size`).

This file is the handoff for the injury port: Phase 1 is in [PHASE1.md](PHASE1.md).

## Jack's decisions (Dec 11)

- **Stumps are drawn in the player's own skin.** The vanilla arm or leg is hidden and its upper
  half is redrawn from the skin's own pixels, with a cut face of flesh, bone and a bloody rim, or
  gauze once dressed. If the skin can't be found it falls back to a plain skin-tone texture.
- **A severed limb does nothing when used yet.** It is kept for surgery (Phase 5) and greys as it
  ages: fresh, then pale after 2 min, grey after 6 min, dead after 12 min. `/injury reset`
  restores all limbs.
- **Pickup is right-click only.** Walking over a limb doesn't pick it up, and a limb never
  despawns while its owner could still have it reattached.
- **Blood is 3D meshes in our own render pass**, never vanilla particles or 2D sprites:
  - a spray from a fresh cut;
  - pulses from an undressed stump;
  - drips from a flying limb.

## What it does

### Cutting and crushing (`sever.rs`, then `server.rs` `on_damage_pre`)

- **Sharp cut.** It needs a big enough blow (fraction ≥ 0.30, or 0.15 when heated) that leaves
  the limb at ≤ 20% of its capacity. The chance is `min(0.9, 0.15 + 0.55·fraction)`. One region
  per hit.
- **Blunt crush.** The blow must finish the limb with force/capacity ≥ 1 (0.5 if the limb was
  already at 0).
- **Falls.** Each leg section rolls on its own; an upper section takes the lower one with it.
  Crushed sections soak force away from the arms, then the head, then the torso.
- **What a cut does.** The part and everything below it is missing. It has 0 integrity, an open
  wound that bleeds for 120 s, and blood dumped at once (upper arm 5%, forearm 3.5%, thigh 9%,
  shin 5%).
- **Stump bleeding.** Each undressed cut bleeds 0.7 HP/s, capped at 2 HP/s, and it **is**
  lethal. A bandage on any part of the stump dresses the whole cut.
  - Fixed Java bug (spec §12.5): the dressing used to decay off a stump. It no longer does.
- **Beheading.** It needs verified head contact:
  - Sharp: fraction ≥ 0.3 with ≤ 20% left, on a roll.
  - Blunt: force > 20 HP with ≤ 5% left, certain.

  It kills through the normal death path. The head drops as a `minecraft:player_head` in their
  skin, named "<name>'s severed head", and the corpse is drawn headless with a neck cap. A totem
  saves the head.
- **What a missing part costs.**
  - Missing hand: that hand can't use or hold anything, and its held item isn't drawn. The main
    hand is still assumed to be the right arm.
  - Each missing arm or leg region adds +0.15 to that impairment.
  - A leg with its thigh gone is unavailable.
- **Creative and Spectator** keep the costs of missing parts (`amputation_impairment`) but none
  from pain, breaks or blood.
- **Hitbox.**
  - Legless: 0.6 × 1.0, eye 0.85, body drawn 0.625 lower.
  - Kneeling on stumps (shins gone): the body drops 0.375.
  - Through `entity_size`, on both sides, always starting from vanilla's size for the pose.
- **The HUD.** A missing region is dark grey, with a red **!** while it's an undressed stump.
- **Saving.** The body attachment saves `sever` (a token per region) and `beheaded`.

### Limbs in the world (`limbs.rs`)

- **The cut-off part flies off the joint.**
  - The launch follows the Java `SeverLaunch` offsets: away from the attacker, out along the body's
    right, up 0.26, plus half the body's motion, capped at 0.6.
  - It is a vanilla item entity holding `goudatry:severed_limb`. Its custom data carries the owner,
    epoch, region, token, `severed_at` and slim; it also stores `minecraft:profile`.
  - It never picks up by walking over it (PickupDelay 32767) and never despawns (Age −32768).
- **Tracking.** The server keeps every limb and head in a registry and re-adopts them through
  `entity_join_level` when their chunk reloads. A limb whose owner died or was reset is retired
  and removed 10 minutes later.
- **Pickup.**
  - Every 10 ticks each player is sent the limbs within 64 blocks.
  - The client ray-casts 4.5 blocks against a 1.06 × 0.62 footprint.
  - The hint reads "Right click: pick up <name>", and `key.use` sends a `Pickup` payload. The
    server checks reach (5.5) before giving the item.
- **The item model.** `items/severed_limb.json` first selects on `minecraft:display_context`:
  `ground` is `minecraft:empty`, because the skin shell draws the limb there. Everything else is a
  `select` on `goudatry:limb_kind` (arm, forearm, leg or shin, with slim arms) over a
  `range_dispatch` on `goudatry:limb_age` that picks the decay tint. Both properties are answered
  in `lib.rs`. The models are plain Minecraft boxes in a generic skin tone with the cut on top,
  from `tools/gen_amputation_assets.py`.
- **Skin shells** (`limbs.rs`, `render.rs` `living_pre`). An item can only draw pack models, so
  every limb item carries a rider: an invisible `minecraft:mannequin` that holds the owner's
  `profile`, so the client downloads that skin.
  - **Its NBT:** `Invulnerable`, `Silent`, `NoGravity`, `immovable`, `hide_description`,
    `pose: sleeping` (a 0.2 box, out of the way of clicks), and an endless hidden Invisibility
    effect.
  - **Its custom name** is `goudatry_limb|<region>|<severed_at>|<owner hex>|<skin hash>`.
  - **On the client,** `render_living_pre` sees that name on a mannequin, cancels the
    mannequin's drawing and draws the limb at the item's feet. The limb lies flat, tumbles end
    over end for its first second, and has the decay tint. The skin is the local player's own
    (`local_player_arm_skin`) when it's their limb; otherwise it's `player_skin(shell)` matched
    to a sprite name as for remote stumps.
  - **On the server,** the item stays the authority for physics, saving and pickup. The shell is
    teleported to it every tick. It can't ride the item: Horizon refuses items as vehicles.
  - **Upkeep:**
    - A shell left over from a reloaded chunk is adopted by a shell-less limb within 1.5 blocks,
      or removed.
    - Every 10 ticks a limb with no shell riding it gets a new one from its stack's
      `minecraft:profile` and custom data. This covers limbs from before shells and shells a
      Creative player punched away.
    - Pickup, expiry and loss of the item discard its shell.
- **Sounds.** `goudatry:injury.sever` plays on every cut; `goudatry:injury.crush` is added for
  crushes.
- **Chat.**
  - "<label> severed. Bandage the stump; recover the limb for surgery."
  - "<label> crushed off. …"
  - "Test amputation: …" for the command.

### Rendering (`render.rs`)

- **`render_player_pre`.**
  - A missing lower part (forearm or shin) hides the whole vanilla arm or leg. Vanilla parts are
    single boxes and can't be cropped.
  - Beheaded hides the head.
  - Legless or kneeling hides the whole body, which is then redrawn lower.
- **`render_player_post`.** It redraws at the posed vanilla parts:
  - the remaining upper half (a 4×6×4 box at the skin's own UV offsets, with its outer layer);
  - the cut face;
  - shoulder or hip sockets where a whole limb is gone;
  - the neck cap.

  The cut textures come from `textures/entity/injury/stump.png`, a muscle, bone, gauze and blood
  sheet built from the Java textures.
- **Lowered bodies.** The whole vanilla player model (`minecraft:player#main` or
  `player_slim#main`) is baked, posed and drawn lower in the player's skin.
- **The skin sprite.**
  - The local player uses `local_player_arm_skin`.
  - Other players use `skins/<sha1(utf16le(texture hash))>`, checked against `player_skin`'s atlas
    region. Failing that it tries vanilla's default skins, then `skin_fallback.png`.
  - The texture hash comes from the server, which reads it from the login profile.
- **`render_worn_equipment`.** It hides whole slots: chest if an arm is missing, legs if a thigh,
  feet if a shin, head if beheaded, everything while lowered. It also hides the held item of a
  hand that can't hold.
- **First person.** `render_arm` draws the stump or nothing; `render_hand` cancels the held item
  of an unusable hand.

### Blood (`blood.rs`)

- **Model.** The drops are instances of the standalone opaque cube `goudatry:block/blood_drop`
  (tint index 0), drawn with `draw_model_instances` in `submit_custom_geometry`, so shader packs
  shade them as block entities. Up to 900 drops.
- **When they spawn.**
  - A new missing bit in an appearance packet sprays 12 splash and 24 jet drops from that joint.
  - Open stumps pulse 3 drops every 12 ticks.
  - A limb in its first 120 ticks drips.
- **How they move.** Drops fall, collide through `has_collisions`, and flatten into splats that
  fade out. Their light is sampled from the level every 10 ticks.

### Sync (`net.rs`)

- `goudatry:appearance` is sent per dimension on change and every 2 s. It carries the missing,
  stump and open masks, beheaded, the stance drop and the skin hash.
- `goudatry:carriers` is sent every 10 ticks.
- `goudatry:pickup` goes from client to server.

## Commands

- `/injury sever <left_arm|right_arm|left_hand|right_hand|left_leg|right_leg|left_foot|right_foot>`
  cuts your own limb. It needs op and drops no item.
- `/injury behead [player]` beheads you or the named player. It needs op, and the target must be
  alive and in Survival or Adventure. It kills through the normal death path and drops the head.
- `/injury diagnostics` marks missing regions with `MISSING token=…`.
- `/injury reset` restores everything.

## Known limits and guesses to check in play

- **Lowered body.** It is the riskiest guess. It depends on `bake_layer("minecraft:player#main")`
  and on child names matching `HumanoidPart::model_name()`. If the legless or kneeling body is
  invisible or wrongly posed, look there first.
- **Remote players' skins.** They depend on the SHA-1 atlas name. If the guess is wrong they show
  a default skin or the skin-tone stump; this is cosmetic only.
- **Stump pulses** use a fixed 12-tick interval, not the Java interval that scales with health.
- **Skin shells are the new riskiest guess.** Untested points, in the order to suspect them if
  ground limbs are **invisible**:
  1. `summon("minecraft:mannequin")` works (otherwise the armour stand fallback). Check with
     `/injury diagnostics`.
  2. Superseded: mannequins were made but never drawn. Shells are frogs now (see the third
     play-test). If frogs show on the ground, the hook isn't asked for them either.
  3. The draw is posed only by the body's turn, not the sleeping pose. If it is, limbs show
     standing upright or sideways; drop `pose: sleeping`.
  4. The mannequin NBT field names (`profile`, `pose`, `hide_description`, `immovable`) are the
     1.21.9 vanilla ones.

  If a limb shows the plain skin tone instead of a skin, the sprite lookup failed, as with remote
  stumps.
- **Limbs and heads in the inventory** are a generic icon, not the owner's skin. Items draw only
  pack models; runtime sprites are static PNGs registered at resource load, and a special model
  renderer also answers with pack models. In hands the mod draws them itself.
- **Held-part placement is a guess.** The third-person grip assumes the draw's `rotate_about`
  matches vanilla's `rotationZYX` handedness. If a held limb points the wrong way or floats off
  the hand, look there.
- **Main hand.** It is always the right arm (left-handed players aren't handled), as in Phase 1.
- **Beheading by command** uses `minecraft:generic` damage, so the death message is generic.
- **Not ported yet:** the ledger (the body's token prevents a double reattach), surgery and
  reattachment (Phase 5), and the use action on limbs.

## Files

- `src/injury/body.rs`:
  - `severed`, `beheaded`;
  - `sever`, `reattach`, `stump_bleed_rate`, `stance_drop`;
  - the masks.
- `src/injury/sever.rs`: the cut, crush and behead rules, with tests.
- `src/injury/server.rs`:
  - the damage integration;
  - the sever queue, beheading and head drops;
  - appearance sync;
  - `stance_size`, `command_sever` and `command_behead`.
- `src/injury/limbs.rs`:
  - the limb and head items;
  - launch;
  - the carrier registry and pickup;
  - skins and SHA-1.
- `src/injury/render.rs`: stumps, hiding and first person.
- `src/injury/blood.rs`: 3D blood.
- `src/injury/net.rs`: payloads.
- `src/injury/client.rs`: the appearance and carrier caches, the pickup ray and hint, and the HUD.
- `tools/gen_amputation_assets.py`: the stump sheet, fallback skin, blood drop, limb models and the
  decay item model.

## Next

1. Jack re-tests [PLAYTEST_PHASE2.md](PLAYTEST_PHASE2.md): ground limbs in his skin, legless
   speed and hitbox in Creative and Survival, and the rest of the list. Fix what he finds,
   starting with the skin shells, the lowered body and remote skins.
2. Phase 3 per the scope doc (horizon-scout `INJURY_PORT_SCOPE.md`).
