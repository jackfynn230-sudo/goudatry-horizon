# Play-test checklist: combat pass 2 (humanoids)

Play **GTmod** in the Horizon launcher (`native-11cd443-e1153cce2c39`), in a **Survival** world
with cheats on. Arcs and splashes never hit Creative players. Spawn mobs with eggs or `/summon`.
If the game crashes, send these files:
- the newest file in `%APPDATA%\horizon\instances\gtmod\crash-reports\`;
- `logs\latest.log`.

The numbers are in [COMBAT_PASS2.md](COMBAT_PASS2.md). Note anything that feels too easy, too
hard, too slow or too fast: all of it is tunable. Pass 1's stamina, roll, block, parry and lock-on
work the same against these mobs.

## 1. Skeletons, strays and bogged

`/summon skeleton`, then `/summon stray` and `/summon bogged`. Walk right up to each.
- [ ] Inside about 1.5 blocks it stops shooting and either **bashes with the bow** (arm swings
  across) or **kicks** (knee comes up, foot drives forward).
- [ ] A hit **shoves you back** about a block. Blocking it shoves you less.
- [ ] Right after the blow it **hops backwards**, then goes back to shooting for 2-3 s.
- [ ] Its limbs bend during the move, and the bow stays in its hand.
- [ ] **Stray and bogged:** their clothing (the ragged outer layer) stays on the bent limbs
  mid-move, and doesn't vanish or float in the old pose.
- [ ] Parry the bash (block just as it lands): gold clang, and the skeleton staggers.
- [ ] Roll through a kick: no damage.

## 2. Wither skeletons

`/summon wither_skeleton` (give it a stone sword if it spawns empty-handed).
- [ ] From 2-3 blocks away it often **lunges with a thrust** (arm drives straight out, sword
  point first).
- [ ] Up close it does a single **slash** or a **three-hit combo**: slash, backhand, slash.
- [ ] Each hit gives you **Wither** (black hearts) for a few seconds.
- [ ] Violet arc trails follow the sword.
- [ ] Block the whole combo: three blocks, and stamina drops each time.

## 3. Piglin brutes

`/summon piglin_brute` (in the Overworld it zombifies after a while, so test quickly or in the
Nether).
- [ ] Wind-ups are slow: the axe is raised high and held before it falls.
- [ ] A **chop then sweep** (two hits), or a **three-hit combo** whose third chop comes late.
- [ ] Sometimes it **flashes red** with a red diamond over its head and a low growl, raises the
  axe in both hands, and **slams** it down.
  - [ ] Blocking the slam does **not** help (unblockable).
  - [ ] Rolling away or sideways dodges it.
  - [ ] On impact an **orange ring** spreads on the ground, with a heavy thud.
  - [ ] Standing near the impact (not hit by the axe) still hurts a bit: the **quake**. Jumping
    as it lands avoids the quake.
  - [ ] After a slam it doesn't slam again for about 8 s.
- [ ] Its sleeves and jacket bend with the arms and body.
- [ ] It feels like a mini-boss: slow, heavy, readable, punishing.

## 4. Witches

`/summon witch`, then walk right up to it.
- [ ] Within about 3 blocks it **stops**, and a **glowing ring** appears on the ground at your
  feet: pink for harming, pale blue for slowness. A second ring closes in on it.
- [ ] A glowing flask arcs from the witch's hand down onto the ring.
- [ ] Step out of the ring before it lands: **no damage** or slowness. The ring follows you only
  until just before the throw.
- [ ] Stand in it: **harming** hurts (up to 3 hearts), or **slowness** slows you for up to 8 s.
  Less at the ring's edge.
- [ ] Roll as it lands: nothing happens.
- [ ] After throwing it **runs away** about 6 blocks, then goes back to its normal potions.
- [ ] It never hits you in melee.

## 5. Evoker fangs

`/summon evoker`, then stand at range, then up close.
- [ ] Before each fang rises, a **glowing amber crack** runs along the ground where it will come
  up, about half a second early.
- [ ] At range the cracks race towards you in a line. Step sideways off the line and the fangs
  miss.
- [ ] Up close the cracks form the two rings around the evoker.
- [ ] Each crack flares as its fang bites, then fades.
- [ ] A roll through the line as the fangs bite avoids the damage.

## 6. Zombie grab (pass 1 fix)

`/summon zombie`, and let it grab you (red flash and a bell, then it lunges).
- [ ] The zombie **stops at you** and its arms close on you. It no longer slides past.
- [ ] While held, you **can't walk away**: you stay pinned until the bite or until you break free.
- [ ] Mashing movement keys breaks free, and you're **pushed back** off the zombie.
- [ ] Other lunges (husk, drowned thrust, wither skeleton thrust) still close the gap from range.

## 7. Piglins and zombified piglins (pass 2b)

`/summon piglin` holding a golden sword (in the Nether, or quickly before it zombifies), and
`/summon zombified_piglin`. Hit one to make it angry.
- [ ] Up close it **slashes** or does a **three-hit combo**; from 2-2.5 blocks it **thrusts**.
- [ ] Gold arc trails (piglin) or pink ones (zombified piglin) follow the sword.
- [ ] A zombified piglin holding an **axe** (a brute that zombified): on the wide sideswing back
  across, the axe **edge leads**. The hand turns the axe over just before it and back after.
  The brute's reverse sweep does the same.
- [ ] A zombified piglin sometimes **grabs** you (red flash and bell, pin, bite), like a zombie.
- [ ] A piglin holding a **crossbow** runs from you instead (see 9).
- [ ] Piglins stay put during a wind-up and don't keep walking mid-swing (they run on vanilla's
  Brain AI; note any drifting).

## 8. Vindicators (pass 2b)

`/summon vindicator` (in Survival it attacks on sight).
- [ ] Its arms uncross and it swings the axe in a **chop then sweep**, or a **three-hit combo**,
  a bit quicker than a brute.
- [ ] It never does the red-flash slam.
- [ ] Its body looks right mid-swing: no hat floating, no crossed arms left behind.

## 9. Pillagers (pass 2b)

`/summon pillager`, then run straight at it.
- [ ] Inside about 4 blocks it **turns and runs** about 7 blocks away, then shoots again.
- [ ] Chase it into a corner (or catch it against a wall): it **shoves** you back hard with the
  crossbow, **hops back**, and fires.
- [ ] Standing right on top of it also gets the shove.
- [ ] It never shoves from range.

## 10. Vexes (pass 2b)

`/summon vex` (or let an evoker summon them).
- [ ] Vexes **circle** you about 3 blocks out, a little above head height, instead of darting in
  without warning.
- [ ] Before each charge the vex **stops and flares pink**, and a **glowing pink line** races out
  to your chest.
- [ ] The line gets brighter, and a **white core** shows when it locks (about half a second in).
- [ ] Then it **dashes** along the line. Step off the line after it locks and it misses.
- [ ] Block the dash: less damage. Parry it: gold clang, and the vex is knocked back and stunned.
- [ ] Roll through it: no damage, and it flies on past.
- [ ] A streak trails behind it as it dashes.
- [ ] No vex hurts you without the line first.

## 11. Shaders and servers

- [ ] **Shaders on:** the arcs, rings, flasks, cracks, vex lines and flashes all still show and glow.
- [ ] **On a server** (or a LAN world with a second player): the other player sees the same moves,
  rings and cracks, and gets shoved and splashed the same way.
- [ ] No vanilla particles or flat sprites come from any of these effects.
