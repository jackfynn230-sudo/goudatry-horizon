# Play-test checklist: injury Phase 3 (knockouts, knockdowns, ragdolls)

Play **GTmod** in the Horizon launcher (`native-11cd443-fc3755f24910`), in a **Survival** world with cheats on.
Knockouts skip Creative and Spectator players. If the game crashes, send these files:
- the newest file in `%APPDATA%\horizon\instances\gtmod\crash-reports\`;
- `logs\latest.log`.

The rules and numbers are in [PHASE3.md](PHASE3.md). Everything is tunable: note anything that
looks wrong, feels too long, too short, too floppy or too stiff.

Handy gear:
- a knockback stick: `/give @s stick[enchantments={knockback:10}]`;
- a heavy hitter: a zombie (its slam does 30 poise).

## 1. Medical knockout (blackout)

Get concussed: `/injury wound head bruise 10`, or take a zombie slam to the head. To faint, bleed
below 40% blood (several `/injury wound left_thigh slash 8`, then wait).

- [ ] The action bar says **You are concussed.** (or chat says **You pass out from blood loss.**)
- [ ] You drop: the screen goes dark from the edges over about a second, to about 80% black.
  - [ ] The darkness **breathes** a little (slowly lighter and darker).
  - [ ] The edges are darker than the middle (a vignette, not a flat grey).
- [ ] You can't walk, jump, sneak, sprint, attack, place or use items. Mouse look, chat and the
  pause menu still work.
- [ ] A concussion lasts about **8 seconds**; a faint 5 seconds or more (longer the lower your
  blood).
- [ ] Waking: the eyelids **open from the middle** over 3 seconds, sagging nearly shut **twice**
  on the way.
- [ ] A second concussion while you're out does **not** make it longer.

## 2. The escape (W/A/S/D)

- [ ] While you're down, a panel near the bottom middle says **WAKE UP** (blackout) or **GET UP**
  (knockdown), with the four keys laid out as on a keyboard (**W** above, **A S D** below) and
  **4 pips** under them. The key to press is lit and pulses; the others are dark.
- [ ] Press the lit key: it flashes **green** and dips as if pressed, the panel's border flashes
  green, a pip turns green, and the next key lights.
  The same key is never asked twice in a row.
- [ ] Press a wrong key: that key flashes **red**, the pips reset, and the lit key goes grey for a
  moment (a short lock) before a new sequence starts.
- [ ] Holding a key down counts once (no repeats).
- [ ] All four right: you wake **at once** and stand (or the eyelids open, after a blackout).
- [ ] The keys never walk you while you're down.
- [ ] If you've rebound W/A/S/D, the keycaps show your keys.

## 3. Combat knockdown (no blackout)

- [ ] Get **staggered** (a few heavy hits), then take a **zombie slam**: you're knocked flat for
  about 1.5 seconds, the screen stays clear, and the panel says **GET UP**.
- [ ] Hit a mob with the knockback stick so it **flies**: it goes down when it lands. A hit that
  barely moves it doesn't.
- [ ] **Parry** a zombie while it's staggered (or break its poise with a heavy hit): it falls and
  lies still for about 1.5 seconds, then gets up.
- [ ] A downed zombie does **nothing**: no swings, no grabs. A zombie knocked down mid-grab lets go.

## 4. Ragdolls (third person, F5)

Knock yourself down, then press F5; or knock down mobs and watch.

- [ ] **You:** you fall as a floppy body in **your own skin**: arms and legs bend at the elbows
  and knees, the head lolls, the body tumbles the way you were hit.
  - [ ] Your **wounds, dressings and stains** show on the ragdoll.
  - [ ] A **missing limb** (after `/injury sever ...`) is missing on the ragdoll too.
- [ ] **Slopes and ledges:** knocked down on a slope or at an edge, the body rolls and slides,
  and limbs drape over steps instead of floating or sinking into blocks.
- [ ] **Humanoid mobs** ragdoll with full limbs in their own texture: zombie, husk (a little
  bigger), drowned, zombie villager, skeleton, stray, wither skeleton, villager, pillager,
  vindicator, evoker, witch, piglin, zombified piglin.
- [ ] **Other mobs** fall over as one stiff body and tumble (creeper, spider, cave spider,
  enderman, iron golem, cow, pig, sheep, chicken, wolf). Note any that look wrong (wrong
  texture, floating) or don't fall at all.
- [ ] The **get-up**: the body blends back to standing over about 0.7 seconds, not a snap.
- [ ] A mob knocked down **under a low ceiling** with no room to stand crawls out to open space
  after about 2 seconds.
- [ ] **Another player** (if Jace is on): each of you sees the other ragdoll in their skin.

## 5. First person while down

- [ ] Your view drops with your **ragdoll's head**: it falls and rolls with the body, and you can
  still look around with the mouse.
- [ ] No hand or held item floats in front of the view.
- [ ] Getting up, the view rises smoothly back to your eyes.

## 6. Zombies vs a downed player

- [ ] While you're down, zombies **keep coming**.
- [ ] Next to you, a zombie uses the new **stomp**: it draws its right knee up high, leaning
  back (with the growl and the trail), then drives the foot down onto you.
  - [ ] The stomp **hits** you while you lie there and hurts a little more than a swipe.
  - [ ] It's the only move they use on a downed player (no swipes over you).
- [ ] Once you're up, they go back to their usual moves.

## 7. Death ragdolls

- [ ] Kill a **zombie** (or another humanoid): it collapses as a ragdoll instead of vanilla's
  red tip-over, lies there about 3.5 seconds, then **sinks into the ground** over the last second.
- [ ] Kill a mob that was **already down**: it keeps lying as it was (no stand-up-and-fall-again).
- [ ] Kill a **cow** or **creeper**: it tumbles as a stiff body and sinks.
- [ ] Drops and XP still appear as usual.
- [ ] No **frogs** are left behind (the corpse is carried by a hidden frog). Leave and rejoin
  the world right after a kill: no stray frog either.

## 8. Servers and shaders

- [ ] **Shaders on:** ragdolls, corpses, the blackout, the eyelids and the escape panel all look
  the same.
- [ ] **On a server** (or with Jace): the escape works, and everyone sees the same bodies go down.

## 9. Pass 2: limb hits, gear and stumps

- [ ] **Armour on the ragdoll:** go down in armour (try a mix: iron chestplate, leather boots,
  an enchanted helmet). Every piece lies on the body and bends with it at the elbows and knees.
  - [ ] Leather is brown (or its dye colour); enchanted pieces shimmer.
  - [ ] A **zombie or skeleton** wearing armour keeps it when knocked down, and on its corpse.
- [ ] **Held items:** what you (or a zombie) hold stays in the hand while down, turning with the
  forearm. An item in the off hand stays in the left hand.
- [ ] **Stumps:** with a forearm or shin cut off, the ragdoll shows the stump with its bloody (or
  bandaged) cut face, not a clean half-limb. A whole lost arm or leg shows the opening at the
  shoulder or hip; a lost head the neck.
- [ ] **No armour on a missing part:** a lost arm has no sleeve of chestplate floating there.
- [ ] **Limb hits:** lie down and let a zombie stomp you. Open the injury screen: the damage goes
  to the limb it stamped on (a shin, an arm, the chest), not always the torso or the legs.
  - [ ] Shoot your lying body with an arrow (or have a friend hit it): the wound appears on the
    part the arrow or blow touched.
  - [ ] A stomp where a limb is already gone lands on another part, not the missing one.
- [ ] **Zombie and husk blows** (standing) land mostly on the **chest and arms**; a head hit is
  now rare (an overhead slam or a zombie villager's flail). Their arms visibly aim a little lower
  as they swing.
- [ ] If armour still doesn't show on a ragdoll, run `/injury diagnostics` while down and send
  the **Ragdoll gear** line.

## 10. Pass 3: pushing, variants, lying still

- [ ] **Walk into a ragdoll** (a downed zombie, or a friend who's down): its arms and legs get
  shoved aside as you walk through, harder the faster you go. It doesn't explode or fly off.
- [ ] Two bodies knocked down on top of each other ease apart instead of sinking into each other.
- [ ] Walk through a **corpse**: it gets kicked about.
- [ ] **Cows, pigs and chickens** now ragdoll (they used to fall over the vanilla way). In a snowy
  biome they're the cold variant, in a desert or savanna the warm one.
- [ ] **Wolves** show their biome's coat (black in old pine taiga, spotted in savanna, and so on).
- [ ] **Sheep** tumble with their wool on.
- [ ] **Villagers, wandering traders and witches** ragdoll in their own textures (two of these
  were missing before).
- [ ] A knocked-down **villager or cow** stays put until it gets up (no sliding off along its
  path).

## 11. Player grave

- [ ] **Die with items**: your body falls as a ragdoll in your skin and armour, and nothing
  spills on the ground. Experience orbs still drop.
- [ ] Respawn and go back: the body is still there. **Right-click anywhere on it** (head, legs,
  arms): a chest titled "<your name>'s body" opens with your items.
- [ ] Click an item: it goes into your inventory. Take everything: the menu closes and the body
  sinks into the ground and is gone.
- [ ] Leave items in it, quit the world (or restart the server), come back: the body and its
  items are still there, and it's lying down (it doesn't stand up and fall again).
- [ ] **On a server**: a second player opens the same body while you have it open; each item
  someone takes disappears for both of you (no copies).
- [ ] Walk more than 8 blocks away with it open: it closes.
- [ ] Die with **keepInventory** on: the body falls and sinks away after a few seconds, like a mob's.
- [ ] Die **in the void**: nothing changes from vanilla.
- [ ] Die while **knocked down**: the ragdoll you were lying as becomes the body.
- [ ] With a **shader pack** on, the body draws normally.

## 12. Blood on armour

- [ ] In an iron (or diamond, gold, copper) chestplate, punch a bleeding mob: in third person the
  blood on your **fist and forearm** sits on the skin, touching it; blood on the upper arm sits on
  the sleeve.
- [ ] Same in first person: the fist blood touches the fist.
- [ ] With leggings and boots, a bloody shin sits on the boot and a bloody thigh on the leggings,
  neither floating.
- [ ] An elytra instead of a chestplate: arm and body blood is on the skin.
- [ ] Get cut while wearing a chestplate: your own blood doesn't appear on the chestplate (it
  still shows on bare skin, like a bare forearm or an uncovered head).
- [ ] Punch or hit a bleeding mob: its blood does show on your armour.
