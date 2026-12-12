# Play-test checklist: combat pass 2 (humanoids)

Play **GTmod** in the Horizon launcher (`native-11cd443-fc3755f24910`), in a **Survival** world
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

## 7. Shaders and servers

- [ ] **Shaders on:** the arcs, rings, flasks, cracks and flashes all still show and glow.
- [ ] **On a server** (or a LAN world with a second player): the other player sees the same moves,
  rings and cracks, and gets shoved and splashed the same way.
- [ ] No vanilla particles or flat sprites come from any of these effects.

## Questions for Jack (not built yet)

- Piglins and zombified piglins: sword movesets beyond the zombie family's?
- Vindicators: axe combos like the brute's?
- Pillagers up close: bash, kick, back off?
- Evoker vexes: any telegraph?
