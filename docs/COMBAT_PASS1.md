# Combat pass 1: handoff

The design is [COMBAT_DESIGN.md](COMBAT_DESIGN.md); Jack's pass 1 answers are in its "Pass 1
decisions" table. This page records what pass 1 built, the numbers it starts from, and what it
leaves for later. The play-test steps are in [PLAYTEST_COMBAT1.md](PLAYTEST_COMBAT1.md).

Build: GTmod `native-11cd443-b82a36022bda` (Dec 12). Jack's play-tests (Dec 12) confirmed:
- zombie and husk hits land;
- stamina, including the sprint drain;
- the dodge roll;
- the telegraphs;
- the first-person arm;
- fist blood wrapping round the hand;
- smooth lock-on;
- the husk head staying on the neck;
- held weapons in the bent hand mid-swing.

Pass 1 is fully play-tested.

## Files

All new code is in `src/combat/`:

| File | What it does |
| --- | --- |
| `stamina.rs` | The stamina pool: costs, regeneration after a pause, winded state, the cap from injuries and blood. |
| `poise.rs` | Poise for players and mobs: armour adds to it, breaking it staggers, it refills after a pause. |
| `defense.rs` | The guard decision: parry window, block (shield or weapon), front arc, unblockable and fast moves. |
| `contact.rs` | Strike contacts (point, direction, kind, force) handed to the injury system, and simple strike profiles for mobs without movesets. |
| `moves.rs` | The zombie family's movesets: keyframed poses with elbows and knees, hit windows, damage, poise, reach, and the move choice. |
| `anim.rs` | The shared maths: where a posed arm, hand and weapon tip are in the world. The server sweeps it for hits; the client draws the same arcs. |
| `goal.rs` | The mob goals: the family's `Attack` goal (priority 0, holds MOVE and LOOK), and a `Staggered` goal for other hostiles. |
| `server.rs` | The server core: players' stamina, poise, guard and rolls; mobs' poise and moves; the damage hooks; arc sweeps; grab, hold and bite; packets. |
| `net.rs` | Packets: own state to its owner, mob moves and hit flashes to nearby players, roll, guard and struggle from clients. |
| `client.rs` | Client state and input: double-tap rolls, the guard, lock-on, struggling, the stamina bar. |
| `render.rs` | The telegraph renderer: bent-limb mob redraw, weapon at the bent hand, 3D trails, hit flashes, the lock-on marker. |

Edited outside `src/combat/`:
- `src/lib.rs`: hook wiring.
- `src/injury/server.rs`: strike contacts and mob profiles in `localize()`.
- `src/injury/hud_rows.rs` and `src/injury/client.rs`: stamina replaces the food row; FOOD moves into the BODY panel.
- `assets/goudatry/lang/en_us.json`: the lock-on key's label.

## What each part does

### Stamina (server-authoritative)

| Number | Value |
| --- | --- |
| Pool | 100 |
| Dodge roll | 20 |
| Attack swing | 8 |
| Sprinting | 0.25 a tick (about 20 s of sprint); it never regenerates while sprinting |
| Regeneration | 1.6 a tick after a 15-tick pause; 0.35x while the guard is up |
| Hunger | regeneration 0.5x at food 6 or less, 0.25x at food 0 |
| Winded | at 0: no sprint, no roll, the bar flashes red; ends at 25 |
| Block cost | shield 6 + 1.5 per damage; weapon 10 + 2.5 per damage (a slam costs double) |
| Cap | follows the torso and legs' integrity and the blood level, never under 30 |

- Sprinting no longer costs hunger: vanilla's sprint exhaustion (0.1 a metre) is refunded in
  `player_tick_pre`. Other hunger costs (jumping, healing, the husk's bite) stay.
- The bar sits where the food row was. A thin poise line shows under it while poise is down.
- The BODY panel is 12 pixels taller, with a FOOD bar under VITAL.

### Dodge roll

- Double-tap back, left or right to roll. Double-tap forward rolls only while locked on.
- Needs to be on the ground and not winded, staggered or grabbed.
- The client pushes the player 0.62 blocks a tick for 6 ticks, about 3 blocks.
- The server gives 9 ticks of invulnerability to hits with a source. Falls, the void, drowning,
  starving, magic, wither and bleeding still land.
- Cooldown 16 ticks.

### Block and parry

- Hold right-click with a shield (either hand) or a melee weapon (sword, axe or mace in the main
  hand) to raise the guard.
- **Parry:** a guard raised within 6 ticks of the hit (4 for fast moves) deflects it completely,
  with gold sparks and a clang, and breaks the attacker's poise (a stagger).
- **Block:**
  - a shield lets 5% through;
  - a weapon lets 40% through;
  - each block costs stamina;
  - when stamina runs out the guard breaks: 60% gets through, the player staggers, and an orange burst shows.
- Only hits from the front half (about 70 degrees each side) are guarded.
- Projectiles can be blocked but never parried.
- The grab is unblockable.
- Vanilla's own shield block is turned off for survival players (`living_shield_block`), so the
  shield's share is the guard's. As a result, shields take no durability damage in pass 1.
- With a weapon guard up, walking is at half speed.

### Poise and stagger

| | Players | Mobs |
| --- | --- | --- |
| Poise | 20 + 1.5 per armour point | zombie and drowned 35, husk 42, zombie villager 30, heavies more, babies half (+ armour) |
| Damage to poise | 2.5 per point of damage | 2.5 per point of damage; each move also has its own poise number |
| Stagger | 24 ticks | 36 ticks |
| Refill | after 60 ticks unhit, 0.5 a tick | the same |

- A parry always breaks poise.
- A staggered player:
  - moves at a quarter speed;
  - can't jump, sprint, roll, guard or swing.
- A staggered mob stands still and drops its move.
- **Critical:** the player's next melee hit on a staggered mob does 2.5x damage, with a red-white 3D
  burst and the crit sound, and ends the stagger.

### Lock-on

- Middle mouse toggles it. The key is **Lock on** under GoudaTry in Controls.
- On the first world join, if pick block is also on middle mouse, pick block moves to the first
  free key of R, G, Z, B, V, N, H. The action bar says which key.
- It picks the target nearest the crosshair within 35 degrees and 20 blocks, preferring hostiles.
- The view turns toward the target's chest each tick, and the mouse is gentler while locked.
- To switch targets, flick the mouse hard (over 18 degrees in a tick) or scroll. While locked on,
  scrolling doesn't change the hotbar slot.
- The lock breaks past 28 blocks, after 1.5 s out of sight, or when the target dies.
- The target wears a small turning gold diamond (3D).

### Strike contacts into injuries

- A combat move's hit hands the injury system the point where the arc met the body and the blow's
  direction. Wound placement then rays through that point; the debug strategy is `strike-contact`.
- Other mobs use a per-mob profile (strategy `mob-strike-profile`): where they usually strike, from
  which side, and from above or below. Examples:
  - spiders bite low;
  - vindicators chop from above;
  - endermen strike high.
- The old `mob-melee-estimate` is the last fallback.
- A strike's kind sets the wound:
  - cuts and stabs count as sharp, and stabs puncture (the trident thrust, the bite);
  - slams bruise.

### The zombie family's movesets

`server::tick` picks the move. Every tick, for each family mob that is ready, it reads the mob's
target and measures the distance from feet to feet, then chooses from the table below. A goal
only sees other entities through the mob tick's snapshot, so it can't do this itself. The goal
(priority 0, above vanilla's melee goal) then runs the move:

- During the wind-up, until 3 ticks before the strike, the mob keeps turning to its target and
  walks in to striking distance.
- It then commits to that facing. The goal holds MOVE and LOOK from the wind-up to the end of the
  recovery.

Between moves, vanilla's goal chases. Its own melee hits are cancelled in `living_incoming_damage`,
so only the arcs hurt.

**Ranges are measured** (Dec 12 fix). Each range's far end is what the arc plus its lunge
really reaches: about 1.0 block for an arm, 2.5 for a trident. The first ranges went out to 2.6
and 5 blocks, so a zombie standing at range swung at the air. The test
`every_move_reaches_its_range` keeps them honest.

| Move | Chosen from (blocks) |
| --- | --- |
| Swipe | 0 to 1.4 (backhand to 1.3) |
| Slam | 0 to 1.5 |
| Grab | 1.3 to 2.6 |
| Thrust | 1.0 to 2.3 |
| Flail | 0 to 1.4 |

| Move | Wind-up (ticks) | Hits | Notes |
| --- | --- | --- | --- |
| Swipe | 14 | right arm, 14-18 | 1.0x attack damage; 40% chance to chain a backhand swipe (fast, 8-11) |
| Slam | 22 | both arms, 22-26 | 1.6x, heavy poise, blunt, doubles the block cost |
| Grab | 16 | both arms, 16-22, lunges | unblockable, red flash and a bell; lunges in from 1.3 to 2.6 blocks; 6 s cooldown |
| Hold | — | bite at tick 30 | pins about 1.5 s, then bites (stab, bleeding); 8 taps of movement or jump break free and stagger the zombie |
| Thrust (drowned with a trident) | 16 | right arm, 16-19 | 1.5x, stab, reach about 2.5 |
| Flail (zombie villager) | 12 | three hits, 12-27 | fast, 0.6x each, instead of the slam |

- **Husk:** its moves take 15% longer, it hits 15% harder, and its bite drains hunger.
- **Drowned:** 20% faster in water.
- **Babies:** 25% faster.

### Telegraphs (client)

- Within 24 blocks of the camera, a grown family mob mid-move is redrawn from its baked model:
  - arms bent at the elbows and legs at the knees (`bodymesh::bend`, the same bend as the injury limbs);
  - the torso twisting;
  - its held weapon drawn at the bent hand.
- The vanilla pose blends into the move over 3 ticks and back out over 4.
- A grab's wind-up flushes the body red, and a red diamond pulses over its head.
- A weapon glint (a small diamond) shows at the tip for the last 4 ticks of a wind-up.
- Each hit window leaves a glowing 3D ribbon along the hand-to-tip arc, in the family's colour
  (red for unblockable), fading over 6 ticks.
- Hit effects are 3D bursts and rings:
  - parry: gold;
  - block: pale blue;
  - guard break: orange;
  - stagger: yellow rings;
  - critical: red and white;
  - bite: dark red.
- Sounds:
  - the family's growl as a wind-up starts (lower for the slam);
  - a high bell for the grab;
  - a sweep whoosh at the strike;
  - clangs for parries and blocks.
- All effects are world quads, so they draw under shader packs. There are no particles or sprites.

## Known limits (pass 1)

- **Babies** keep vanilla's animation, with trails only. Their models have their own proportions,
  and the bent redraw is built for the adult layer.
- **Armour** on a family mob is hidden while it moves, because it would not follow the bent limbs.
  The held item is redrawn.
- The **drowned's outer layer** may still draw in vanilla's pose during a move.
- **The player's own roll and guard** have no body animation yet: the player stays upright.
  Pass 3 adds player poses.
- **Mob arcs only hit players.** Arcs passing through other mobs or animals do nothing yet.
- **Creative players** are never hit by arcs.
- **Lock-on** turns the view with `set_local_rotation` each tick. A camera-space offset (for
  example, an over-the-shoulder framing) is not done.
- **Other hostiles** have poise, can be staggered, and take criticals, but they have no movesets
  until passes 2 and 4.
- **Late joiners:** a player who comes into range mid-move sees it from the next move.
- **Shields** take no durability damage (see Block and parry).

## Play-test 1 fixes (Dec 12)

Jack's first play-test, and what each problem turned out to be:

- **Zombies and husks did no damage.** The goal picked moves from the goal's snapshot view and
  the ranges were too long, so arcs swept empty air. Fixed by moving the choice into
  `server::tick` and measuring the ranges (see the moveset section above).
- **Rolls, lock-on and every telegraph did nothing on the client.** The client used three
  server-only reads: `EntityRef::level`, `EntityRef::on_ground` and `LevelRef::line_of_sight`.
  Each read answered None on the client, so:
  - the game time was always missing, which stopped every telegraph and the move poses;
  - the roll's ground check always failed;
  - lock-on never found a level.

  The client now uses `host.clock()` for game time and `PlayerRef::level` (both sides) for the
  level. Sight and ground checks are a `LevelRef::clip` ray. Lock-on now says
  "No target to lock on to" on the action bar when nothing qualifies.
- **Sprinting didn't drain stamina.** As well as the server's sprint flag, moving on the ground
  faster than a walk (0.25 to 1 block a tick) now counts as sprinting.
- **The first-person arm sat low when the injury system drew it.** The fixes are in
  `injury::visuals`; see `PHASE_VISUALS.md`.
- **Fist blood stayed on one face.** Also fixed in `injury::visuals`; see `PHASE_VISUALS.md`.

## Play-test 2 fixes (Dec 12)

- **Lock-on found nothing.** On a client, `host.living` answers only for the local player. So
  every other mob failed the "alive" check. Lock-on now goes by type: enemies, animals, players
  and the living neutrals. It trusts health only where health is readable.
- **A husk's head came off its body mid-move.** Vanilla draws husks at 1.0625 scale, and the
  redraw was at zombie size, so vanilla's head floated above our body. Three changes:
  - the redraw now uses `Family::render_scale`;
  - the server's arcs and the client's trails use it too, so a husk's hits match its size;
  - the head and hat are now hidden and redrawn on the body. They lean with it and look where
    the move goes, while keeping vanilla's look pitch.
- **Held weapons vanished mid-move.** This was found while fixing the above. A client can't read
  another mob's hands, so the server now sends the held item's id in `MobMove.held`.
- **Known limit:** a helmet is still drawn by vanilla at vanilla's head pose. Mid-move it can sit
  slightly off the redrawn head.
- **Lock-on stuttered.** It turned the view once a tick (20 times a second) by 45% of the gap,
  which stepped at any higher frame rate. The view now turns every frame, in `render_frame_pre`
  (`client::frame`):
  - it eases in by `1 - e^(-rate dt)` (yaw 12/s, pitch 8.5/s);
  - it aims from the eye as drawn this frame at the target as drawn this frame, both
    interpolated between ticks.

  The tick still picks, breaks and switches the lock. A flick is now the mouse turn summed over
  the tick's frames.
- **Roll animation:** not part of pass 1. The roll is a dash with i-frames; roll and guard poses
  belong to pass 3 (player movesets).

## Checks run

- `cargo check` and `cargo test --lib` pass on the Dec 6 SDK: 56 tests (54 at first build; the play-test fixes added the reach and fist-blood tests).
  - The combat tests cover the stamina, poise and guard numbers and the move timelines.
  - They also cover the arm maths: rest pose at shoulder height, the swipe crossing right to left,
    the slam coming down, and a body in front hit while one behind is not.
- The game was not launched. Jack play-tests.

## Next

- Play-test and tune the numbers in the tables above.
- Pass 2 (humanoids): skeletons, piglins, illagers.
- Pass 3 (player movesets): player light and heavy attacks, roll and guard poses.
