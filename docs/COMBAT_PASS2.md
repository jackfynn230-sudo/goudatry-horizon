# Combat pass 2 (humanoids): handoff

The design is [COMBAT_DESIGN.md](COMBAT_DESIGN.md); Jack's pass 2 answers are in its "Pass 2
decisions" table. Pass 1 (stamina, roll, guard, poise, lock-on, the zombie family) is in
[COMBAT_PASS1.md](COMBAT_PASS1.md), and pass 2 reuses all of it. This page records what pass 2
built, the numbers it starts from, and what it leaves for later. The play-test steps are in
[PLAYTEST_COMBAT2.md](PLAYTEST_COMBAT2.md).

Build: GTmod `native-11cd443-46d177bf90e5` (Dec 12), source commit `c843c4d`. It compiles and
its tests pass. **Nothing in pass 2 has been play-tested yet.**

## What Jack picked, and what was built

| Pick | Built |
| --- | --- |
| Skeletons up close: bash or kick, shove, hop away to shoot | Skeletons, strays and bogged: **bow-bash** or **kick** inside 1.5 blocks, a shove back, a hop back as the recovery starts, then a long pause in which vanilla's bow goal shoots. |
| Wither skeletons: sword combos | **Slash**, a **three-hit combo** and a lunging **thrust** from range. Hits add Wither I for 10 s, as vanilla's melee does. |
| Piglin brutes: heavy axe combos and a red-flash slam | Slow **two-hit chop**, a **three-hit combo** (the third hit delayed), and a **red-flash overhead slam** with a ground quake. The slam is unblockable, so it must be dodged. |
| Witches in melee range: a telegraphed splash, then back off | A **harming** or **slowness** flask lobbed onto your feet, with a glowing ring on the ground where it will land. After throwing, the witch runs about 6 blocks away. No melee. |
| Evoker fangs: a glowing ground crack ~0.5 s ahead | A 3D glowing crack along the ground at every fang. It races in from the evoker's side half a second before the bite, flares as the fang bites, then fades. |

Not built (ask Jack first): piglins' and zombified piglins' swords beyond the zombie family's
moves, vindicators' axe combos, pillagers up close, and evoker vex telegraphs.

## Files

| File | Pass 2 change |
| --- | --- |
| `src/combat/moves.rs` | 10 new moves (ids 10-19), the new `Move` fields (`shove`, `hop`, `quake`, `throw`, `stand`, `aim`), the new families (`Family::KINDS`, layers, textures, glows, growls, `pause`, `on_hit`, `decide_range`), and `choose` per family. Also the witch flask path (`flask_at`, `splash_share`). |
| `src/combat/server.rs` | Shoves, skeleton hops, the brute quake, witch throws, landing and retreat, the slam cooldown, Wither on hit, and fang detection. `land()` now takes hits with no contact, a damage type, a shove and an effect. |
| `src/combat/goal.rs` | Retreat (the witch runs to its retreat point) and `stand` moves (the witch doesn't walk in). |
| `src/combat/net.rs` | `MobMove` carries the throw's mark. New flashes: splash harm, splash slow and quake. A `goudatry:combat_fangs` packet. |
| `src/combat/client.rs` | Keeps the fangs it was sent until 12 ticks after each bite. |
| `src/combat/render.rs` | Redraws the skeleton family, wither skeletons and brutes with bent limbs. Strays and bogged are drawn whole in the pre hook with their clothing, then the vanilla model is cancelled. Also draws the flask telegraph, the splash and quake flashes, and the fang cracks. |
| `src/combat/poise.rs` | Poise for the new mobs: brute 70, wither skeleton 48, skeletons/strays/bogged/witch 26, vindicator/zombified piglin 45. |
| `src/lib.rs` | Goals for every family kind. Evoker fangs joining a level go to `on_fang_joined`. The pre-render cancel for strays and bogged. |
| `src/ragdoll/draw.rs` | `flatten` is `pub(crate)` so combat can bake models with child parts (brute sleeves, jacket). |

## The moves

`damage` is a multiple of the mob's own attack damage, as in pass 1. Ranges are measured from
the reach of the posed arm or foot plus the lunge: the test `every_humanoid_move_reaches_its_range`
keeps them honest. Skeletons, strays and bogged use their attack damage attribute (vanilla's
default of 2); the server falls back to 3 if a mob has none.

| Move | Who | Chosen from (blocks) | Wind-up / hits (ticks) | Length | Damage | Poise | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Bow-bash | skeleton family | 0-1.5 | right arm, 10-13 | 24 | 0.75x | 12 | shove 0.75, hop back 0.55 |
| Kick | skeleton family | 0-1.3 | right foot, 11-15 | 28 | 1.0x | 16 | shove 1.0, hop back 0.55; 45% of choices |
| Slash | wither skeleton | 0-1.9 | right arm, 12-16 | 30 | 1.0x | 14 | cut |
| Combo | wither skeleton | 0-1.9 | 12-16, 19-23, 34-38 | 56 | 0.8x each | 11 | slash, backhand, slash |
| Thrust | wither skeleton | 1.4-3.0 | 14-18 | 34 | 1.25x | 18 | stab, lunge 0.55, chosen 70% of the time beyond slash range |
| Chop | brute | 0-1.6 | 20-24, 31-35 | 54 | 0.9x | 22 | chop then sweep; block cost 1.5x |
| Combo | brute | 0-1.6 | 20-24, 31-35, 48-52 | 74 | 0.85x | 20 | the third chop comes late |
| Slam | brute | 0-1.9 | both arms, 28-32 | 64 | 1.6x | 45 | **unblockable**, red flash; quake radius 1.8; 8 s cooldown; 30% of choices when ready |
| Splash (harming) | witch | 0-3.2 | flask out at 18, lands 23 | 50 | 6 (magic) | — | 60% of choices |
| Splash (slowness) | witch | 0-3.2 | flask out at 18, lands 23 | 50 | — | — | Slowness II for 8 s |

- **Pauses between moves** (least + random extra, ticks): skeleton family 40+30, so they shoot in
  between; witch 60+40; brute 14+18; wither skeleton 10+14.
- **Downed players**: the wither skeleton and the brute stomp them (pass 1's zombie stomp).
  Skeletons don't melee a downed player.
- **Shoves** are about 0.6 as strong when blocked. They go through `PlayerRef::set_velocity`.
- **The quake** hits grounded players inside 1.8 blocks of the slam who are not rolling. It deals
  half the slam's damage and 25 poise, plus a small shove. A staggered player is knocked down.
  Jumping or rolling avoids it.
- **The witch's splash** is strongest on its mark and about half at the edge of its 1.75-block
  radius. Rolling as it lands avoids it, and so does Creative. The mark tracks you until the throw
  commits (6 ticks before release), so sidestepping late works.
- **Evoker fangs** are vanilla's. Pass 2 only adds the crack: the server reads each new fang's
  `Warmup` and yaw and sends them to players within 64 blocks in that dimension. Fangs bite at
  join + warmup + 8 ticks. Their damage is magic, so a roll's i-frames dodge them.

## Telegraphs (client)

- The skeleton family, wither skeletons and brutes get pass 1's bent-limb redraw: arms bending at
  the elbows, legs at the knees, a twisting torso and the held weapon at the hand. The wind-up glint
  and the glowing arc ribbons are in each family's colour, and red for the slam.
- **Brute slam**: the body flushes red, a red diamond pulses over the head, and a low growl plays.
  On impact, an orange ground ring and burst appears, with anvil and explosion sounds.
- **Witch**: a pink (harming) or pale blue (slowness) ring sits on the ground at the mark, with a
  second ring closing in on it. A glowing flask diamond with a trail arcs from the witch's hand to
  the mark. The splash is a coloured ring and burst, with the splash-potion break sound.
- **Fang cracks**: an amber strip with a hot white lead and side fins, drawn just above the ground
  along each fang's line. It grows in over the last 10 ticks (0.5 s) before the bite, flares at
  the bite and fades over 12 ticks.
- All effects are world quads in `submit_custom_geometry`: no particles, no sprites, and they draw
  under shader packs. Everything is sent from the server, so it works on dedicated servers.

## Known limits and unverified assumptions

- **Strays' and bogged's clothing** uses the layer ids `minecraft:stray#outer` and
  `minecraft:bogged#outer` and the textures `entity/skeleton/stray_overlay` and
  `entity/skeleton/bogged_overlay`. These were not checked in game. If they are wrong, the
  clothing vanishes mid-move (the body still draws).
- The pre-render hook is assumed to draw in the same frame as the post hook. If strays or bogged
  are offset mid-move, this is why.
- **Witches** have no arm animation; the flask and ground ring are the whole telegraph.
- **Fang warmup** is read from the fang's NBT at the end of the tick it joins. If that read
  fails, no crack is drawn (the fang still works).
- **The brute slam's contact** lands at shoulder to head height, so the injury's site raycast can
  fall back to the usual mob strike site. Damage always lands.
- **Babies, armour and Creative players** have the same limits as pass 1.
- **Shields** still take no durability.
- **Pass 1 fixes (Dec 12, after Jack's report that the grab slid past him)**:
  - **Lunges stop touching the target.** A lunge used to add its full push (a grab's carried a
    zombie about 1.7 blocks) on top of the walk-in, so a zombie that had already closed in slid
    through and past the player before its arms closed. `lunge_push` now cuts the push so the
    slide ends 0.6 blocks feet to feet, and the push replaces the walk-in speed instead of adding
    to it. This applies to every move's lunge; far-off lunges keep their full push.
  - **The grab's pin and the break-free shove** now go through `PlayerRef::set_velocity`.
    `EntityRef::set_velocity` refuses players, so before this the pin didn't hold you in place and
    breaking free didn't push you off.

## Checks run

- `cargo check` and `cargo test --lib` (toolchain 1.99.1, Dec 6 SDK): **119 passed**, 2 ignored
  (probe printers). The grab fix added 2 (a lunge stops at its target; the grab closes on a player
  0.6 to 1.0 blocks away). Pass 2 added 19 tests:
  - every move id and family kind round-trips;
  - each family chooses only its own moves at the right ranges;
  - every humanoid move reaches its range, and every combo hit lands up close;
  - the brute slam comes down in front and doesn't hit behind;
  - the kick drives the foot forward;
  - the flask rises and lands on the mark, and a splash is strongest at its mark;
  - the new moves commit before they strike;
  - shove, quake jump and fang bite timing;
  - fang cracks show half a second ahead, then flare and fade, drawn flat on the ground.
- The probe `where_humanoid_blows_land` shows where each blow meets a standing player. Most blows
  land on the torso or upper arms. The thrust hits the torso from 0.5 to 1.7 blocks.
- The game was not launched. Jack play-tests.

## Next

- Play-test and tune the table above.
- Ask Jack: piglin and zombified piglin swords, vindicator axes, pillagers up close, vex
  telegraphs.
