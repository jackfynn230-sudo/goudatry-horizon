# Combat system: design (Souls-like, directional)

Status: design agreed with Jack on Dec 12. Nothing is built yet. The code will live in
`src/combat/`.

**Order (Jack, Dec 12):**
1. Finish the injury visuals re-test.
2. Combat pass 1.
3. Injury Phase 3 (knockout and ragdoll), built on poise.
4. Then alternate combat passes with the injury phases combat doesn't touch: medical, regrowth, and the rest of realism.

## Jack's decisions (Dec 12)

| Question | Answer |
| --- | --- |
| Which mobs get animated, directional attacks | **All vanilla hostiles**, built in stages (see Passes). |
| Player defences | **Dodge roll, block, parry and stamina**, all four. |
| Player attacks | **Light and heavy movesets** per weapon type, with real swing arcs. |
| Feel | **Souls-like but fair.** Wind-ups are readable, with a few delayed or combo attacks. Mistakes are punished, but ordinary mobs stay beatable without perfect play. |
| Lock-on | **Yes, on a toggle key.** The camera follows the target, rolls go relative to it, and you can switch targets. |
| Telegraphs | **All four:** a wind-up animation, a glowing 3D weapon trail, a sound cue, and a red "unblockable" flash on grabs and slams that must be dodged. |
| Poise | **For both mobs and players.** Heavy hits and parries wear it down; at zero you stagger and are open to a critical. Armour adds poise. |
| Stamina display | **It replaces the hunger bar.** Hunger moves into the BODY panel. |
| Keys | **Dodge by double-tapping a direction key, lock-on on the middle mouse button, block on right-click** while holding a melee weapon or shield. Heavy attack is a held left-click. Pick block moves to a key. All can be rebound. |
| Hunger | **Sprinting costs stamina**, not hunger. Hunger still drains slowly, and low hunger slows stamina regeneration and stops healing, as now. |

The standing rules still hold:
- **Servers.** All of it works on servers: combat state is server-authoritative and synced to clients.
- **Shaders.** All of it works with shader packs.
- **No 2D effects.** Trails and flashes are 3D meshes in our own pass, never vanilla particles or sprites.

## How it fits Horizon (Dec 6 SDK)

**Mob attacks**
- **Taking over the attack.** Each hostile type gets mod goals (`register_goals`). An `Attack` goal at higher priority holds the MOVE and LOOK locks, which keeps vanilla's melee goal from running.
- **The goal's steps.** It picks a move from the mob's moveset (range, angle and cooldown rules) and runs wind-up, active frames, then recovery. During the active frames it sweeps the weapon's or limb's arc against nearby players and mobs.
- **Fallback.** Any vanilla melee damage that still gets through is cancelled in `on_damage_pre`, so only our arcs hurt.
- **Ranged mobs** keep their projectiles. They gain telegraphs (a draw animation, a flash before release) and, up close, melee movesets.

**Sync and drawing**
- Each mob's attack state is a synced attachment: the move, its phase, when it started, and a seed. Clients use it to draw the animation and telegraphs.
- Humanoid models are re-posed from posed parts. Other models are redrawn from `bake_layer`, as the injury visuals redraw players.

**Strike contacts feed the injury system**
- When an arc meets a body, the contact gives:
  - the point on the body;
  - the direction of the strike;
  - its kind (cut, stab or blunt);
  - its force.
- The injury system takes that contact in place of today's "mob-melee-estimate" ray, so wounds land where the blade or claw actually passed.
- **Before the combat system lands,** each vanilla mob gets a simple strike profile instead: where its swing tends to land, and from which direction.

**Animation: limbs bend at their joints** (Jack, Dec 12)
- **The method.** Attacks, rolls, blocks and staggers bend limbs at elbows and knees with the limp-limb code (`bodymesh::bend_lines` and `bend`). Each limb is sliced at the joint, and the lower half turns with a smoothstep blend so the skin stretches instead of splitting.
- **Extra joints.** A waist twist and lean, the neck and the wrists, which vanilla models don't have.
- **Mobs** are redrawn from `bake_layer` in their own texture (`entity/zombie/zombie` and so on). Non-humanoids bend too: spider legs mid-length, a ravager's neck.
- **Held weapons.** The vanilla held item is hidden and the weapon is drawn ourselves (`draw.item`) at the bent hand, so the weapon trail follows the blade exactly.
- **Armour.** It still follows the vanilla pose, the same limit as limp limbs. If it's noticeable mid-swing, redrawing armour ourselves is a later pass.
- **Level of detail.** Only mobs near the camera get full joint bending; distant ones use plain part rotations.

**Player defences**
- **Dodge.** A key starts a roll in the input direction, or backstep with no input. The player gets a velocity impulse and invulnerability frames through `entity_invulnerability_check`. It costs stamina.
- **Block.** Hold to block. With a shield, nearly all damage is stopped; with a weapon, part of it. Each hit costs stamina, and a broken guard staggers you.
- **Parry.** Blocking within a short window before the active frames land deflects the attack. The mob takes heavy poise damage, staggers, and is open to a critical.
- **Stamina** is drained by rolling, blocking, sprinting and attacking. It regenerates after a short pause, and injuries and blood loss lower the cap. The stamina bar takes the hunger bar's place, and hunger shows in the BODY panel.

**Player attacks**
- **Light attack:** a click combo.
- **Heavy attack:** hold to charge.
- **Movesets** are per weapon type: sword, axe, spear or trident, mace, and fists.
- The vanilla attack is replaced by a swing whose arc tests what it passes through. Hits then land where you aim, with real strike contacts for the injury system.
- Sweep and cooldown come from our movesets, not vanilla's.

**Lock-on**
- A toggle key locks onto the nearest enemy near your crosshair, using `set_local_rotation` and the camera hooks.
- Flick or scroll to switch targets.
- The lock breaks when you lose line of sight or the target gets too far away.

## Passes

1. **Foundations:**
   - stamina, with the hunger bar moving into the BODY panel;
   - dodge roll;
   - block and parry;
   - poise and stagger;
   - lock-on;
   - strike contacts wired into injuries;
   - attack state sync;
   - the telegraph renderer (wind-up pose, 3D trail, sound, red flash);
   - the zombie family (zombie, husk, drowned, zombie villager) as the first full moveset to fight.
2. **Humanoids:**
   - skeletons, strays and wither skeletons up close;
   - piglins, piglin brutes and zombified piglins;
   - vindicators, pillagers up close, evokers (fangs telegraphed) and witches.
3. **Player movesets:** light and heavy attacks per weapon type, and criticals on staggered enemies.
4. **Other hostiles:**
   - spiders and cave spiders;
   - creepers (a telegraphed lunge-and-swell);
   - slimes and magma cubes;
   - endermen;
   - hoglins and zoglins;
   - ravagers;
   - silverfish and endermites;
   - phantoms;
   - blazes and ghasts (ranged telegraphs);
   - guardians;
   - the warden;
   - breezes and the creaking.
5. **GoudaTry's own bosses and enemies** move onto the same attack system. This is a later decision.

## Pass 2 decisions (Jack, Dec 12)

Injury Phase 3 is done (player graves, blood on armour included), so pass 2 is next.

| Question | Answer |
| --- | --- |
| Skeletons up close | **Bash and back off.** A bow-bash or kick that shoves you back, then they hop away to shoot again. Strays the same; wither skeletons use sword combos instead. |
| Piglin brutes | **Heavy axe combos.** Slow wind-ups, 2-3 hit axe combos, and a red-flash overhead slam that must be dodged: a mini-boss feel. |
| Witches in melee range | **Splash at your feet.** A telegraphed throw of a harming or slowness potion straight down at you, then they back off. No melee. |
| Evoker fangs | **Glowing ground crack.** A 3D glowing line of cracks races along the ground where the fangs will rise, half a second before they bite: dodge sideways. |

Piglins, zombified piglins, vindicators, pillagers up close and vex telegraphs were decided
afterwards: see "Pass 2b decisions" above.

Pass 2 is built (awaiting play-test); see [COMBAT_PASS2.md](COMBAT_PASS2.md) for what it does and the
numbers it starts from.

## Pass 5 decisions (Jack, Dec 12)

Jack: "anything that fights needs these changes". So every mob that fights gets combat moves, as
the hostiles did, and new fighters in later content do too.

| Question | Answer |
| --- | --- |
| Scope | **Defenders:** iron golems (overhead smash, fling, ground-pound) and snow golems (telegraphed snowballs). **Neutral animals:** wolves, polar bears, bees, goats (ram), llamas and trader llamas (spit), aggressive pandas. **The remaining hostiles:** shulkers (telegraphed, parryable bullets), and evokers and illusioners up close. |
| Hunters | **Only if they can hit players.** Foxes, cats, axolotls and frogs only hunt small prey, so they are left as they are. |
| Vanilla bosses | **Not this pass.** The Wither and the Ender Dragon are left as they are. |

**Found while planning:** since pass 1, a moveset mob's vanilla melee has been cancelled for
every victim, but its arcs only hit players. So zombies deal no damage to villagers or golems.
Pass 5 makes a mob's arcs also hit the mob it is fighting. A defender's or an animal's arcs hit
a player only when that player is its target: a golem's smash doesn't catch you standing next
to the zombie.

## Pass 4 decisions (Jack, Dec 12)

Pass 3 is play-tested ("things look good"), so pass 4 (other hostiles) is next.

| Question | Answer |
| --- | --- |
| Staging | **All at once:** every pass 4 mob in one pass, one play-test at the end. |
| Creepers | **Lunge, then blow.** A creeper lunges to close the distance before it swells, which makes it more aggressive than vanilla's. |
| Endermen | **Blink strikes.** Mid-fight, an enderman teleports behind or beside you after a short telegraph, then throws a fast two-hit combo. Rolling away or turning to face it is the counter. |
| Ranged shots (blazes, ghasts, guardians, breeze) | **All four counters:** a timed parry deflects a shot back at its shooter; a roll's invulnerability frames dodge it (a blast's radius still applies); a raised shield stops it fully, for stamina; and every shot is telegraphed by a 3D charge-up glow and a sound. |

Pass 4 is play-tested; see [COMBAT_PASS4.md](COMBAT_PASS4.md). Pass 5 is built (awaiting play-test); see [COMBAT_PASS5.md](COMBAT_PASS5.md).

## Pass 3 decisions (Jack, Dec 12)

Pass 2 and 2b are play-tested, so pass 3 (player movesets) is next. Already decided above: a
light click combo; a heavy attack on held left-click; movesets per weapon type (sword, axe, spear
or trident, mace, fists); real swing arcs; sweep and cooldown from the movesets, not vanilla's.

| Question | Answer |
| --- | --- |
| What a swing hits | **Everything its arc passes through.** Your own pets, villagers and golems are spared unless you aim right at them; other players only if the server allows PvP. |
| Heavy attack | **Charge, release to swing, no auto-release.** Hold to wind up (the weapon draws back and glows); a longer charge (up to about 1 s) means more damage and poise break. A full charge can be held while stamina lasts. |
| Extra attacks | **All four:** a running attack (lunge while sprinting), a jump or plunge attack (overhead strike in the air, harder from a height), a roll attack (quick counter out of a roll or backstep), and a **critical finisher** (attacking a staggered mob plays a finisher with both locked in the animation, replacing today's plain 2.5x). |
| Animation | **Both views.** Third person: the whole body swings with bent elbows and knees, rolls, and raises its guard. First person: the arms and weapon play the same swings, rolls tilt the camera, and guard raises the weapon in view. |
| Tools and other items | **Tools are weapons too.** Mining is unchanged; against mobs a pickaxe swings like a light axe, a shovel like a mace, a hoe like a spear. Other items swing like fists. |
| Roll | **A full combat roll:** a tuck and roll over the shoulder in the dodge's direction, up onto your feet; the first-person camera dips and tumbles briefly. |
| GoudaTry's own weapons | **Left alone** (the Storm Hammer, relics): they keep vanilla's attack until their own pass. |
| Attacking with no stamina | **Weak swings allowed:** with the bar empty you can still swing, but slowly and for half damage. |

## Pass 2b decisions (Jack, Dec 12)

Jack's answers to the questions pass 2 left open:

| Question | Answer |
| --- | --- |
| Piglins and zombified piglins | **Yes, sword moves** beyond the zombie family's. |
| Vindicators | **Yes, axe combos.** |
| Pillagers up close | **Run away to get range;** if cornered, **shove and shoot.** |
| Evoker vexes | **Yes, a warning effect.** |

The details below are the build's starting choices, tunable in play:
- **Piglins** (sword) get the wither skeleton's sword set: slash, three-hit combo and lunging
  thrust. A piglin holding a crossbow fights like a pillager.
- **Zombified piglins** get the same sword set plus the zombie grab.
- **Vindicators** get the brute's chop and combo, a little faster. The red-flash slam stays the
  brute's alone.
- **Pillagers** run about 7 blocks from a player who comes within 4.5 blocks. If they can't get
  away, they shove with the crossbow and hop back, and vanilla's crossbow fires.
- **Vexes** stop charging without warning. Each charge is a wind-up: the vex halts and glows,
  and a glowing 3D line runs from it to where it will strike. After about 0.7 s it dashes along
  that line. The dash can be blocked, parried or rolled through. Between charges, vexes circle
  their target.

## Pass 1 decisions (Jack, Dec 12)

| Question | Answer |
| --- | --- |
| Double-tap forward | Rolls forward **only while locked on**; otherwise it is vanilla's sprint. Back, left and right always roll. |
| Plain zombie moves | **Swipe, slam, grab.** A quick one-arm hooking swipe (blockable, can chain into a second swipe); a slow two-arm overhead slam (heavy poise damage, blunt); a lunging grab (red flash, unblockable, must be dodged). |
| The rest of the family | **Shared set plus one signature each.** Husk: heavier and slower, and its grab also drains hunger. Drowned: a trident thrust (stab, from range) when holding a trident, and faster in water. Zombie villager: a wild two-arm flailing combo instead of the slam. |
| When the grab connects | **Hold and bite, mash to break.** It pins you about 1.5 s (no moving or attacking), then bites your neck or shoulder (puncture, bleeding). Tapping movement keys breaks free earlier. |
| Criticals in pass 1 | **A bonus on any hit.** Your normal attack on a staggered mob does about 2.5x damage with a heavy 3D impact flash and sound, and ends the stagger. |
| Difficulty numbers | Tuned in play. Starting parry window: about 6 ticks for normal attacks and about 4 for fast ones. |

Pass 1 is built; see [COMBAT_PASS1.md](COMBAT_PASS1.md) for what it does and the numbers it starts from.
