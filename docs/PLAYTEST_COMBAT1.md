# Play-test checklist: combat pass 1

Play **GTmod** in the Horizon launcher (`native-11cd443-b82a36022bda`), in a **Survival** world with cheats on.
Arcs never hit Creative players. Easy or Normal difficulty both work. Spawn mobs with eggs or
`/summon`. If the game crashes, send these files:
- the newest file in `%APPDATA%\horizon\instances\gtmod\crash-reports\`;
- `logs\latest.log`.

The numbers are in [COMBAT_PASS1.md](COMBAT_PASS1.md). Note anything that feels too easy, too hard,
too slow or too fast: all of it is tunable.

## 1. Stamina and the HUD

- [ ] Where the food row was (right of the hotbar's centre) there is a green **stamina bar**.
- [ ] The **BODY** panel has a **FOOD** bar under VITAL. It falls as you get hungry.
- [ ] Sprint: the stamina bar drains, and **hunger does not** drop from sprinting.
- [ ] Sprint until it empties:
  - [ ] the bar flashes red;
  - [ ] you stop sprinting and can't restart;
  - [ ] after a short pause it refills, and you can sprint again once it's about a quarter full.
- [ ] Each sword swing takes a small piece of the bar.
- [ ] `/injury wound left_thigh slash 8`: a dark red part appears at the bar's right end (a lower cap).
- [ ] With low food (6 or less) the bar refills more slowly.
- [ ] **Shaders on:** the bars look the same.

## 2. Dodge roll

- [ ] Hold sprint and run: the green bar **drains**, and refills a moment after you stop (the first play-test only drained when punching).

- [ ] Double-tap **S**, **A** or **D**: you dash about 3 blocks that way, and the bar drops by a fifth.
- [ ] Double-tap **W** without lock-on: vanilla sprint, no roll.
- [ ] Roll through a zombie's swipe as it lands: no damage.
- [ ] Rolling in the air or while winded does nothing.
- [ ] A fall during a roll still hurts.

## 3. Lock-on

- [ ] On the first join, the action bar says **pick block moved to R** (or another key). Middle
  mouse no longer picks blocks, and the new key does.
- [ ] Middle mouse with a zombie near the crosshair:
  - [ ] the view follows it;
  - [ ] a small gold diamond turns in front of its chest.
- [ ] Double-tap **W** while locked on: you roll forward.
- [ ] With two or three zombies: **scroll** switches target, and the hotbar slot doesn't change.
- [ ] A hard flick of the mouse also switches.
- [ ] The lock breaks when:
  - [ ] you press middle mouse again;
  - [ ] the target dies;
  - [ ] you get far away;
  - [ ] it stays behind a wall for over a second.
- [ ] Controls: **Lock on** is listed under **GoudaTry** and can be rebound.
- [ ] Middle mouse with nothing in front of you: the action bar says **No target to lock on to**.

## 4. Zombie moves (plain zombie)

- [ ] Let a zombie reach you in Survival: its swings **hurt you**, and the injury panel marks the
  part they hit (the first play-test took no damage).

Stand still in front of a zombie in third person (**F5**) and watch several attacks.

- [ ] **Swipe:**
  - [ ] it cocks its right arm back, bent at the elbow, with a growl;
  - [ ] it hooks across from its right to its left;
  - [ ] a glowing green ribbon follows the hand and fades;
  - [ ] sometimes it follows with a backhand from the left arm.
- [ ] **Slam:**
  - [ ] both arms go up over its head, knees bending, with a lower growl;
  - [ ] it brings them down hard;
  - [ ] the hit lands harder than a swipe.
- [ ] **Grab:**
  - [ ] from about two blocks away it pulls its arms back;
  - [ ] its body flushes red, a red diamond pulses over its head, and a bell rings;
  - [ ] it lunges forward with both arms.
- [ ] **Caught by the grab:**
  - [ ] you can't move or attack;
  - [ ] after about 1.5 s it bites (a neck or shoulder wound that bleeds).
- [ ] **Mash** W/A/S/D or space while grabbed:
  - [ ] you break free before the bite;
  - [ ] the zombie staggers.
- [ ] A zombie with a **sword or axe**: the weapon stays in its hand through every pose, and the
  ribbon follows the blade's tip.
- [ ] The vanilla arms-forward attack never hits you on its own: hits only come from the moves.
- [ ] **Wounds land where the arc hit you:**
  - [ ] a swipe cuts an arm or the side of the torso;
  - [ ] a slam bruises the head or shoulders.
- [ ] From 30 blocks away, zombies animate as vanilla (no bending), with no lag spikes.

## 5. The rest of the family

- [ ] **Husk:**
  - [ ] moves a little slower and hits harder;
  - [ ] its bite also drains the FOOD bar;
  - [ ] the ribbon is amber.
- [ ] **Drowned with a trident:**
  - [ ] thrusts it forward from about 3 blocks;
  - [ ] the wound is a puncture;
  - [ ] it is faster in water;
  - [ ] the ribbon is cyan.
- [ ] **Zombie villager:**
  - [ ] a wild three-hit flail combo instead of the slam;
  - [ ] the ribbon is yellow-green.
- [ ] **Baby zombie:** fast moves and ribbons, but no limb bending (pass 1 limit).

## 6. Block and parry

- [ ] Hold right-click with a **shield**:
  - [ ] a zombie swipe barely hurts;
  - [ ] the bar drops a little;
  - [ ] a pale burst and a clang.
- [ ] Hold right-click with a **sword**:
  - [ ] the hit is reduced, but more than with the shield;
  - [ ] the bar drops more;
  - [ ] you walk slowly.
- [ ] Keep blocking until stamina runs out:
  - [ ] the guard breaks with an orange burst and the shield-break sound;
  - [ ] you stagger (slow, can't attack) for about a second.
- [ ] **Parry:** raise the guard just as the swipe lands (a fraction of a second before):
  - [ ] gold sparks and a clang;
  - [ ] no damage;
  - [ ] the zombie staggers with yellow rings.
- [ ] Holding the guard up early is a block, not a parry.
- [ ] The **grab** goes straight through a guard: dodge it.
- [ ] Hits from **behind** are not blocked.
- [ ] Arrows: a raised shield blocks them, but never parries.

## 7. Poise, stagger and criticals

- [ ] Hit a zombie several times quickly: it staggers (yellow rings, stands still, drops its attack).
- [ ] Your next hit on a staggered zombie:
  - [ ] a big red-white burst and the crit sound;
  - [ ] much more damage (about 2.5x);
  - [ ] the stagger ends.
- [ ] Skeletons, spiders and other hostiles also stagger under repeated hits and take criticals
  (they don't have new moves yet).
- [ ] Take several hard hits in a row: you stagger too, and a thin yellow poise line under the
  stamina bar shows it draining.
- [ ] Wearing armour, you stagger less easily.

## 8. Other mobs' wounds

- [ ] A **spider's** bite wounds a leg or the lower torso.
- [ ] An **enderman's** hit lands high (head or shoulders).
- [ ] A **vindicator's** axe chops from above.

## 9. Multiplayer and shaders

- [ ] On a server, a second player sees:
  - [ ] the zombies' bent poses, ribbons and flashes;
  - [ ] your blocks and parries.
- [ ] Each player's stamina is their own.
- [ ] With a **shader pack** on: ribbons, flashes, diamonds and redrawn zombies all draw, and none of
  them shows a square sprite.

## 9. Injury first person (play-test 1 fixes)

- [ ] Get a wound on your right forearm (`/injury wound right_forearm slash`): the first-person arm sits where vanilla's does, not low in the corner.
- [ ] Punch a zombie bare-handed several times: blood coats the **whole** fist, on all four sides and the knuckles. Each punch takes it a little further up the forearm. Look at it in first person and in **F5**.
