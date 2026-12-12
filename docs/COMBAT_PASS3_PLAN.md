# Combat pass 3 (player movesets): build plan

Jack's answers are in [COMBAT_DESIGN.md](COMBAT_DESIGN.md), under "Pass 3 decisions". This page is the
working plan: how the pass is staged and the choices made while building it. When the pass
is done, the handoff (`COMBAT_PASS3.md`) replaces it.

## Stages

**A. Swings (server and input).** Visible as the glowing arc ribbons that mobs already draw.
- **Input.** `key_mapping_pre` takes over `key.attack` when the item isn't a GoudaTry item and
  the crosshair isn't on a block (closer than any entity) within reach. Mining is untouched.
  - A tap (released within 4 ticks) is a light attack.
  - Held past that, it's a heavy charge; releasing swings.
  - The client sends `goudatry:combat_attack` (phase, crosshair target).
- **Server.** `PlayerCombat.swing` runs a player `Move` on the same timeline, arc maths and
  ribbons as the mobs' moves (`anim::sweep`, player scale 15/16).
  - Each tick its windows sweep the living entities around the player (`entities_in`).
  - A hit uses `player_attack` damage with the player as attacker: their attack damage
    attribute x the move's multiplier x the charge.
  - It adds poise damage, a stagger, a small knockback and a strike contact.
  - **Spared:** the player's own tamed animals, villagers, wandering traders and golems,
    unless they're the crosshair target. Other players are hit only if `PlayerRef::can_harm`
    allows it.
- **Classes** by item id:
  - `*_sword`: sword.
  - `*_axe`: axe.
  - `*_pickaxe`: pickaxe (a light axe).
  - `trident` and `*_spear`: spear.
  - `*_hoe`: hoe (a light spear).
  - `mace`: mace.
  - `*_shovel`: shovel (a light mace).
  - `goudatry:*`: left alone (vanilla's attack).
  - Anything else: fists.
- **Moves per class.** A light combo (2-4 hits, the next tap chains during the last window or
  the recovery), a charged heavy, a running attack (sprinting), a plunge (airborne), and a roll
  attack (within 10 ticks of a roll).
- **The critical finisher.** Attacking a staggered mob in front within reach locks both:
  the player is pinned, the mob held in its stagger. The finisher lands about 3x with a
  knockdown. It replaces the old plain 2.5x critical.
- **Stamina.**
  - A light attack costs 8; a heavy costs 14 on release.
  - A full charge drains 0.5 a tick while held, and releases when stamina runs out.
  - Empty: the swing is weak (1.4x slower, half damage).
- **Vanilla.** Vanilla's own player melee is cancelled (`attack_entity`) for items that have
  a moveset.

### Stage A: what was built (committed, not installed)

Stage A is complete and checked: 141 tests pass. It is not installed, because without Stage B
players swing with only the glowing ribbons showing.

**Files**
- `src/combat/pmoves.rs`: weapon classes (`class_of`), the moves and their poses, and how a
  press starts a move (`start`).
  - Also in this file: `next_in_combo`, charge maths, `sweet` (the step-in distance),
    `STEP_MAX`, `AIM_RANGE`.
  - Player `MoveId`s are 40-60 in `moves.rs`, and `moves::get` hands them over.
  - The mob poses in `moves.rs` are now `pub(crate)`, so player moves can reuse them.
  - `Move` has a new `charge` field.
- `src/combat/pswing.rs`: the server's swings. It is declared in `server.rs` as
  `#[path = "pswing.rs"] pub mod pswing`, a child module, so it can use server's private types.
  - `read`: world reads before the lock.
  - `run` and `advance`: the swings, under the lock.
  - `Out`: the hits, pushes and moves to write after the lock.
- `PlayerCombat` gains `swing`, `pending` and `sent_swing`.
- `net::AttackInput` (`goudatry:combat_attack`) carries the press from the client.
  `MobMove.hold` holds the timeline while the server holds it, and `client::timeline` applies it.
- **Client:** `client::attack_key` takes `key.attack` (wired in `lib.rs` `key_mapping_pre`).
  - It leaves the key to vanilla on blocks, on things that aren't alive, on armour stands, and
    with GoudaTry items.
  - `client::tick` sends HEAVY once the key has been held `HOLD` ticks; letting go sends LIGHT or
    RELEASE.
  - With nothing under the crosshair, the target sent is the lock-on target.
- `lib.rs` `attack_entity` cancels vanilla's blow on a living thing when the held item has a
  moveset.
- The client draws player swings as ribbons through the mob path (`render.rs`, at player scale
  15/16, glowing in the weapon class's colour).

**Choices made while building it**
- **Arcs are as long as the weapon.** That gives about 1 to 1.2 blocks of reach, and about 2.2
  for a spear's thrust.
  - To make up for it, a swing at a target turns to face it and steps in to the class's sweet
    spot, up to about 2.2 blocks (`pswing::step_in`).
  - The target is what the crosshair or lock-on is on; failing that, the nearest hostile within
    3.6 blocks and within about 37 degrees of the view.
  - A test checks that every class's moves connect from 0.6 to 3.2 blocks.
- **Damage** is the attack damage attribute x the move x the flavour x the charge x 0.5 when weak.
  Sharpness and other enchantments are not applied yet (vanilla adds them in its own attack).
- **Spared:** villagers, wandering traders, golems, armour stands and your own pets are hit only
  when they are the crosshair target. Other players are hit only if `can_harm` allows it, through
  their guard (`strike_player`). A parried player swing staggers the attacker.
- **Old critical:** the 2.5x critical in `on_incoming` still applies to vanilla attacks (GoudaTry
  weapons). Moveset weapons use the finisher.

### Next: Stage B, exact steps
1. **The player rig.** Add `anim::player_rig(frame, pose) -> [V3; 15]`: the ragdoll rig's joints
   (`ragdoll/rig.rs` indices), from the shoulder, arm, elbow, hip and knee maths in `anim`.
   - Make sure the head and pelvis follow the twist and lean.
   - Test it against `rig::humanoid` in the rest pose.
2. **A drawing entry in `ragdoll/draw.rs`.** Add a `pub(crate)` function that draws a live
   player from joints, reusing `draw_player`, `draw_rig` and `draw_gear`.
   - That covers skin, wounds, stumps and armour.
   - The held item comes from the swing's `held` (`MobMove.held`) at the exact grip, with
     `item_pitch` and the backhand wrist turn, like `render::draw_body` does.
3. **Third person.** In `render_player_pre`, cancel vanilla and draw the rig for any player that
   has a `client().moves` entry with a player `MoveId` (id 40 or above).
   - The guard pose (from `guarding`) and the roll (from the ROLLING flag for yourself) need data
     for other players. Add a broadcast for those, or carry them as MobMove ids.
4. **Stage C, first person.**
   - Swing arms and the weapon in `render_hand`, using the same pose seen from the eye.
   - The roll's camera dip and tumble, with `camera_pose` and `camera_roll`.
5. **Release.** Check and test, commit, push, a separate launcher check, install, native-build,
   pin the new build id, write `COMBAT_PASS3.md` and `PLAYTEST_COMBAT3.md`, and update the
   README.

**B. Third-person body.**
- **Swings, guard and roll pose the player's body.** The pose becomes the ragdoll rig's 15
  joints (the arm and leg maths in `anim`). `ragdoll::draw`'s player path draws it, so skin,
  wounds, stumps, armour and held items come for free. The held weapon is drawn at the exact
  pose, matching the arcs.
- **The roll** turns the rig 360 degrees about its sideways axis, tucked.
- **Other players** see this from a broadcast of player moves, guard and roll, with their gear.

**C. First person.**
- **Arms.** The swinging arm or arms and the weapon are drawn in `render_hand` from the same
  pose, placed from the eye with the view pitch undone, so what you see is where the blade goes.
- **Guard** raises the weapon in view.
- **The roll** dips the camera and tumbles it (`camera_pose` and `camera_roll`).

**D. Docs.** `COMBAT_PASS3.md` (the handoff) and `PLAYTEST_COMBAT3.md`.
