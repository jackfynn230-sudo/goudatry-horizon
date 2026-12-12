# Play-test checklist: combat pass 3 (player movesets)

Play **GTmod** in the Horizon launcher (`native-11cd443-7d8bd6f3e9b9`), in a **Survival** world with cheats on.
If the game crashes, send these files:
- the newest file in `%APPDATA%\horizon\instances\gtmod\crash-reports\`;
- `logs\latest.log`.

The numbers are in [COMBAT_PASS3.md](COMBAT_PASS3.md), and all of them are tunable. Mining should
feel exactly as before. Tell me anything about reach, speed, the step in, or how the arms look.

## 00. Re-test after play-test 2
- [ ] Fast swings (fists, sword) land every hit on one zombie; none are swallowed.
- [ ] Look up at a mob on a ledge or down at one below: the swing tilts and hits it.
- [ ] Sword thrust (third hit) goes straight out at shoulder height, not up over it.
- [ ] Sword, axe, mace, pickaxe: nothing spins in the hand mid-swing.
- [ ] Clicking at an ordinary pace walks through the full combo (sword: slash, backhand, thrust).

## 0. Re-test after play-test 1
- [ ] With the crosshair **on** a zombie, tap and hold both swing (this failed before).
- [ ] Sword thrusts (the third combo hit, the finisher) point **away** from you.
- [ ] Sword slashes reach out along the arm, and the **edge** leads. The flat never faces the way
  it's going, including the backhand.
- [ ] Mid-swing you can't walk off. Once the blow lands, moving ends the swing and you walk freely.
  A heavy slam no longer leaves you sliding in a frozen pose.
- [ ] Walking with the sword guard up, the legs walk.

## 1. Basics with a sword

Give yourself an iron sword and `/summon zombie` a few blocks away.
- [ ] **Tap** left click at the zombie: a slash with a pale ribbon. A tap again during it chains a
  backhand, and a third tap a thrust.
- [ ] From 2-3 blocks away, a swing **turns you to the zombie and steps you in**, and it connects.
  Too far, too little, or too sticky?
- [ ] Left click on a **block** still mines normally, including holding to break.
- [ ] Swinging at **air** (nothing in front) still swings.
- [ ] **Hold** left click: the sword rises and waits at the top. Let go after a second: a heavy
  overhead chop that hits much harder. Holding never swings on its own.
- [ ] Hold a full charge until stamina runs out: it swings by itself when stamina is empty.
- [ ] With stamina empty, swings are slow and weak but still happen.

## 2. Third person (F5)
- [ ] The body moves with the swing: the arm, twist and stance. The sword is in your hand, along
  the ribbon.
- [ ] Your armour, skin and any wounds or missing limbs stay right on the posed body.
- [ ] Hold right click with a sword (the weapon guard): the sword comes up across the body.
- [ ] **Roll** (double-tap a direction): the body tucks and turns over once.
- [ ] With a shield, the block pose is vanilla's.

## 3. First person
- [ ] The swing's arm and weapon move across the view, matching the ribbon. If they're mirrored,
  turned the wrong way, too high, too low or too far off, describe or screenshot it.
- [ ] Vanilla's hand doesn't show at the same time.
- [ ] The weapon guard shows the sword raised.
- [ ] **Roll forward:** the view dips and pitches down then back. **Back:** it pitches up.
  **Sideways:** it tilts to that side. Too much or too little?

## 4. Other weapons and tools
Try each against a zombie: light combo, then heavy.
- [ ] **Axe:** chop, reverse sweep (the edge leads on the way back), and a two-handed overhead
  heavy.
- [ ] **Trident or spear:** thrust, thrust, sweep, and a lunging thrust heavy. It reaches further
  than a sword.
- [ ] **Mace:** smash, sweep, and a slam heavy with a ground shockwave that hits mobs around.
- [ ] **Fists** (empty hand, or bread): jab, cross, hook.
- [ ] **Pickaxe, shovel, hoe:** swing like a slightly faster axe, mace and spear.
- [ ] A **GoudaTry weapon** (Storm Hammer, a relic) attacks exactly as before.

## 5. Special attacks
- [ ] **Running attack:** sprint at a zombie and click. A long lunge and a harder hit.
- [ ] **Roll attack:** roll, then click right after (or during the roll). A quick lunging hit.
- [ ] **Plunge:** jump (or drop off a ledge) and click in the air. You dive weapon-first and quake
  on landing. From 4-6 blocks up it hits much harder.
- [ ] **Finisher:** stagger a zombie (a parry, or a heavy), then click while close in front. You
  both freeze, a gold flash and a crit sound, a big hit, and it's knocked flat.

## 6. Who gets hit
- [ ] A wide swing through a group of zombies hits **all** of them.
- [ ] A villager, iron golem or your own tamed wolf **beside** your target is not hit. Aimed at
  directly, they are.
- [ ] Cows, pigs and other animals in the arc are hit.
- [ ] **Multiplayer, if possible:** with `/gamerule pvp false`, other players aren't hit. With PvP
  on, they are, their block works against your swings, and a parry staggers you.
- [ ] **Multiplayer:** the other player sees your swings, guard and roll on your body, with the
  right weapon and armour.
