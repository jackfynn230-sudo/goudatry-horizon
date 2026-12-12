# Combat pass 3: player movesets (handoff)

Jack's answers are in [COMBAT_DESIGN.md](COMBAT_DESIGN.md), under "Pass 3 decisions". The
play-test checklist is [PLAYTEST_COMBAT3.md](PLAYTEST_COMBAT3.md).

**Build:** GTmod `native-11cd443-1b138b1627c0` (Dec 12).
**Source commits:** `59eaca0` (swings), `5da67a5` (third-person body), `6469a47` (first person).
**Checks:** 143 unit tests pass. Nothing has been verified in-game: the game was not launched.

## What it does

### The attack key
- `key.attack` belongs to the movesets, except:
  - when the crosshair is on a block (mining is vanilla's);
  - when it is on something that isn't alive (boats, item frames, armour stands);
  - when the main hand holds a GoudaTry item (Storm Hammer, relics), which keeps vanilla's attack.
- A **tap** is a light attack.
- **Holding** past 4 ticks starts a heavy's charge. It swings when you let go; there is no
  auto-release.
- Vanilla's blow on a living thing is cancelled on the server (`attack_entity`) for items that
  have a moveset.

### Classes (`pmoves::class_of`)
| Item | Moves | Notes |
|---|---|---|
| `*_sword` | sword | |
| `*_axe` | axe | |
| `trident`, `*_spear` | spear | |
| `mace` | mace | |
| `*_pickaxe` | axe | 10% faster |
| `*_shovel` | mace | 10% faster |
| `*_hoe` | spear | 10% faster |
| anything else, or empty | fists | |

| Class | Light combo | Heavy |
|---|---|---|
| Fists | jab, cross, hook | big hook |
| Sword | slash, backhand, thrust | overhead chop |
| Axe | chop, reverse sweep | two-handed overhead |
| Spear | thrust, thrust, sweep | lunging thrust |
| Mace | smash, reverse sweep | two-handed slam with a ground quake |

The poses reuse the mob passes' tuned poses on faster timelines.

### Chaining, charging and stamina
- A tap during a light swing (from 2 ticks before its blow) chains the next hit, which starts
  where this one's recovery would.
- **Heavy charge:** the timeline holds at the top of the wind-up while the key is held. A full
  charge takes 20 ticks and gives x1.6 damage and x2 poise.
- **Stamina:** a light attack costs 8, and a heavy 14 when let go.
  - Holding a full charge drains 0.5 a tick, and it lets fly when stamina runs out.
  - At zero stamina a swing is **weak**: 1.4x slower, half damage and half poise.

### Special attacks (`pmoves::start`)
In order of priority:
1. **Finisher:** a staggered hostile within 2.4 blocks in front.
   - Both bodies are held in place, and the mob's stagger is extended.
   - The blow (a stab through for blades and spears, a smash otherwise) does 3x attack damage
     and knocks the mob flat. It replaces the old plain 2.5x critical for moveset weapons.
2. **Plunge:** pressed while airborne. You dive with the weapon driven down.
   - The arc stays hot all the way down. Landing sets off a quake.
   - Damage grows with the height fallen, up to x2.5 from 6 blocks.
3. **Roll attack:** pressed within 10 ticks after a roll ends. A press during the roll waits for
   it. x1.2 damage, faster, a short lunge.
4. **Running attack:** pressed while sprinting. x1.3 damage, a long lunge.

### Hits (`pswing.rs`)
- Each tick, a swing's arc windows are swept with the mobs' own maths (`anim::sweep`, player
  scale 15/16) against every living thing within 6 blocks.
- **Damage:** the attack damage attribute x the move x the flavour x the charge, as
  `player_attack`, with a strike contact for the injury system.
- **Poise:** a hit wears down a hostile's poise. A break staggers it, and a big one knocks it flat.
- **Spared:** villagers, wandering traders, golems, armour stands and your own tamed animals are
  hit only when they are the crosshair target.
  - Other players are hit only when `can_harm` allows it (the PvP rule and teams), through their
    guard.
  - A parried player swing staggers the attacker.
- **Step in (soft aim).**
  - **Why:** arcs are as long as the real weapon, about 1 to 1.2 blocks (a spear's thrust about
    2.2). Vanilla's 3-block reach comes from the crosshair.
  - **What:** a swing at a target turns to it until it commits, and slides in to the class's sweet
    spot (`Class::sweet`), up to about 2.2 blocks (`STEP_MAX` 1.05 a tick).
  - **The target:** the crosshair or lock-on target, else the nearest hostile within 3.6 blocks
    and about 37 degrees of the view.
  - A test checks that every class's moves connect from 0.6 to 3.2 blocks.

### Drawing
- **Third person (`render::player_pre`).** A player mid-move (a swing, a weapon's guard, a roll)
  is drawn through the ragdoll's player drawing (`ragdoll::draw::draw_live_player`).
  - The joints come from the pose (`anim::player_rig`).
  - Skin, wounds, stumps and armour are all drawn.
  - The swinging weapon is at the arcs' exact grip, with the thrust pitch and backhand wrist turn.
  - **Roll:** the tucked body turns once over. **Shield guard:** vanilla's.
- **Other players:** the server broadcasts every player's move (`MobMove`, ids 40-62) with their
  gear, since a client can't read others' equipment.
- **Ribbons:** swings draw glowing 3D ribbons in the class's colour.
- **First person (`render::hand`).** The arms and weapon are drawn from the same pose, from the
  eye, and vanilla's hands are hidden. A roll hides the hands, dips the eyes about 0.85 blocks and
  pitches the view over forward (70 degrees) or back (45), or tilts it 35 degrees for a sideways
  roll.

## Play-test 1 fixes (Dec 12, `dd31cc3`)
Jack's first play-test turned up four problems, each fixed below.

**Attacking with the crosshair on a mob did nothing.**
- **Cause:** the client judged "alive" with `host.living`, which only answers for the local player.
  So the click went to vanilla, and the server cancelled vanilla's blow.
- **Fix:** the client now decides by entity type (`pmoves::swung_at`). The server also starts a
  light swing itself if a click ever reaches vanilla's attack.

**The sword thrust pointed backwards.** The thrust pitch (-90 degrees) was the trident model's,
which turned a flat held sprite back toward the elbow. Flat items now point by
`pmoves::blade_tilt`, using `item/handheld`'s third-person transform (`anim::HELD_TILT`). Tridents
keep the drowned's pitch.

**The sword stood up off the fist with its flat leading.**
- Swings now carry the blade out along the arm's line (`SWING_TILT` 1.0 rad). Guards use
  `GUARD_TILT`, and thrusts point along the forearm.
- The arcs and ribbons use the same tilt (`Reach::tilt`).
- A sword is turned about its own length each frame so an edge leads the tip's motion
  (`anim::edge_roll`, either edge). This replaces the sword backhand's wrist flip; axes keep theirs.

**Movement didn't match the animation.**
- A swing now locks walking, jumping and sprinting until its blow is done (`pmoves::committed`).
  Its own step-in and lunge still move you.
- Moving during the recovery ends the swing (`pswing::CANCEL`), so you're free.
- With the guard up, or once out of a commitment, the drawn legs walk like vanilla's.

## Play-test 2 fixes (Dec 12, `32ee56e`)
- **No invulnerability frames on mobs.** After any combat blow, a mob is left with 0 hurt-cooldown
  ticks, so a weapon's swing speed sets how often it hits. Players keep vanilla's frames; their
  guard and poise already protect them.
- **Swings follow your look up and down.**
  - The whole swing tilts about the shoulders toward the view pitch: 0.9 of it, capped at 63°.
    With a target, it tilts at the target's middle instead (`Frame::aim`, `pmoves::aim_at`).
  - The tilt applies in the server's hit arcs, the ribbons, the third-person body and the
    first-person arms.
  - Soft aim now picks targets up to 3.5 blocks above or below, along the 3D look.
  - Tested: a weapon's first hit reaches a zombie 1.5 blocks up or down; fists reach 1 block.
- **Thrusts stay level.** The sword's thrust (combo 3, the finisher stab) uses its own level
  poses instead of the wither skeleton's rising ones.
- **Nothing spins in the hand.**
  - The edge turn (`anim::edge_roll`) is set once per move, from the middle of its blow, and
    eases in with the swing.
  - A backhand's wrist turn (the axe's) holds for the whole move.
  - The mace's backhand flip is gone, since its head is round.
- **Combos carry on.**
  - A tap queues the next hit any time after the swing starts.
  - A tap within 14 ticks (`COMBO_GRACE`) of a light swing ending, or being walked out of,
    continues the combo instead of restarting it.
  - Chained hits go straight from one hit into the next (`MobMove::chain`) without easing back
    through standing.

## Play-test 3 fixes (Dec 12)
- **Thrust blade above the arm.**
  - **Cause:** the held sprite was turned about the arcs' grip, but the sprite's handle sits
    1.5 texels further up the arm, at `anim::HANDLE` [-1, 8.5, -0.3]. That point was worked out
    from `item/handheld`'s third-person transform under `ItemInHandLayer`.
  - **Fix:** every turn (tilt, edge roll, wrist) now pivots there, so the blade comes straight out
    of the fist.
- **Rolls tore the legs off the torso.**
  - **Cause:** a pose's lean only turned the torso about the neck, as vanilla's mob models do,
    so the roll's tuck (lean 0.7) put the torso's bottom 8 texels from the hips.
  - **Fix:** for players, the lean now tips the whole upper body (head, shoulders, arms, weapon)
    about the hips (`Frame::upper`). This applies in the rig, the held weapon and the server's
    arcs.

## Files
- `src/combat/pmoves.rs`: the classes, the moves, the start rules and the tuning constants.
- `src/combat/pswing.rs`: the server's swings, declared in `server.rs` as a child module. It
  covers presses, the timeline, charge, plunge, finisher, arcs, quakes and the broadcast.
- `src/combat/client.rs`: `attack_key`, the `HOLD` timing, `timeline`, and the roll's
  `camera_pose` and `camera_roll`.
- `src/combat/render.rs`: `player_pre`, `held_in_hand` and `hand`. Player ribbons go through the
  mob ribbon path.
- `src/combat/anim.rs`: `player_rig`.
- `src/ragdoll/draw.rs`: `draw_live_player`.
- `src/combat/net.rs`: `AttackInput` (`goudatry:combat_attack`), plus `MobMove.hold` and
  `MobMove.gear`.

## Known limits and risks
- **Enchantments:** Sharpness, Smite, Fire Aspect, Knockback, Sweeping Edge and other
  enchantments do not apply to moveset swings yet. Vanilla only adds them in its own attack.
  The mace's fall-damage bonus is replaced by the plunge.
- **Rendering conventions are untested.** First-person placement assumes the hand pose stack is
  at the eye, uses vanilla's right-handed rotations, and has the hand FOV close to the world's.
  If the arms show mirrored or turned, fix the two `rotate_about` calls at the top of
  `render::hand`.
- **Spear and tool guards:** only swords, axes and maces can guard (`client::is_melee`), as
  before.
- **Durability:** weapons don't lose durability on our hits yet.

## Tuning
| Change | Where |
|---|---|
| Reach and how far a swing steps in | `pmoves::Class::sweet`, `STEP_MAX`, `AIM_RANGE`, `AIM_COS` |
| Charge time and multipliers | `pmoves::CHARGE_FULL`, `charged` |
| Stamina costs | `pswing::HEAVY_COST`, `CHARGE_DRAIN`, `stamina::ATTACK` |
| Each move's damage, poise, windows and lunge | the `P_*` statics in `pmoves.rs` |
| Finisher | `FINISH_RANGE`, `FINISH_COS`, `FINISH_DAMAGE` |
