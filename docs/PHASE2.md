# Injuries, Phase 2: amputation

Status: built into GTmod (`native-11cd443-bf01e76e179a`, Dec 6 SDK). It compiles cleanly and the
unit tests pass. **Nothing here has been play-tested yet.** The checklist is
[PLAYTEST_PHASE2.md](PLAYTEST_PHASE2.md). The Java rules this ports are in
[JAVA_PHASE2_SPEC.md](JAVA_PHASE2_SPEC.md).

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
- **Hitbox.**
  - Legless: 0.6 × 1.0, eye 0.85, body drawn 0.625 lower.
  - Kneeling on stumps (shins gone): the body drops 0.375.
  - Through `entity_size`, on both sides.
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
- **The item model.** `items/severed_limb.json` is a `select` on `goudatry:limb_kind` (arm,
  forearm, leg or shin, with slim arms) over a `range_dispatch` on `goudatry:limb_age` that picks
  the decay tint. Both properties are answered in `lib.rs`. The models are generic flesh-tone 3D
  limbs from `tools/gen_amputation_assets.py`, not the owner's skin.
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
- **Limbs in hand.** The limb item model is generic, not the owner's skin.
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

1. Jack play-tests [PLAYTEST_PHASE2.md](PLAYTEST_PHASE2.md). Fix what he finds, starting with the
   lowered body and the skins.
2. Phase 3 per the scope doc (horizon-scout `INJURY_PORT_SCOPE.md`).
