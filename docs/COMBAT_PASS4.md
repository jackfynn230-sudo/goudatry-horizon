# Combat pass 4: the other hostiles

Status: built Dec 12 and not yet play-tested. The decisions are in
[COMBAT_DESIGN.md](COMBAT_DESIGN.md#pass-4-decisions-jack-dec-12), and the build plan with the
SDK limits it works around is in [COMBAT_PASS4_PLAN.md](COMBAT_PASS4_PLAN.md).

## What each mob does
| Mob | Moves | Counter |
| --- | --- | --- |
| Spider | **Bite:** a short lunge. **Pounce:** it rears up with its front legs raised, then leaps from 2.4–6 blocks (cooldown 70 ticks). | Block or parry the bite. Roll out from under the pounce. |
| Cave spider | The same moves, smaller. Its bite poisons you for 7 s. | As the spider. |
| Creeper | **Lunge, then blow.** It crouches back, then lunges at you from 2.2–5.5 blocks (a small bump), and vanilla's swell starts once it's close. Cooldown 100 ticks. | Back off, or kill it before the swell ends. |
| Slime, magma cube | **Hop-crush:** a leap that comes down on you, with a quake where it lands. Both grow with the slime's size. A magma cube jumps higher and further. A size-1 slime stays harmless. | Roll out of the landing. |
| Silverfish, endermite | **Nips:** quick and weak. | Anything. |
| Enderman | **Long-arm swipe.** **Blink strike** (2–10 blocks, cooldown 90): a purple flicker, it teleports behind you and to one side, then throws two quick swipes. | Turn to face it and parry, or roll. |
| Hoglin, zoglin | **Tusk toss:** head down, then flung up; it knocks you back and up. **Charge** from 3–7 blocks (cooldown 90). | Parry the toss. Side-step or roll the charge. |
| Ravager | **Bite:** its head drops and the jaw opens. **Ram** from 3.5–8.5 blocks: a long charge with a heavy shove and a toss (cooldown 110). | As the hoglin, but heavier. |
| Phantom | **Swoop:** it holds and lines up, then dashes along its locked line (the vex's dash), from up to 20 blocks above. | Roll through it, or parry to stagger it. |
| Warden | **Swipe.** **Slam:** unblockable, with a red glow, a 2.6-block quake and darkness on hit (cooldown 80). | Never block the slam: roll out. The **sonic boom** is still vanilla's, now with a cyan glow that builds in its chest for the 34 ticks before it fires (caught from its charge sound). |
| Creaking | **Swing**, telegraphed. | Block or parry. |

## Ranged shots
- **Telegraph.** A blaze's, ghast's or breeze's shot is caught as it appears and held glowing at
  the muzzle. The glow swells with closing rings and plays the shooter's sound, for 8 ticks
  (blaze), 14 (ghast) or 10 (breeze). Then the shot flies at where you are now.
- **Parry.** A fresh guard (the parry window) sends a fireball or wind charge straight back at its
  shooter, as your own shot, 1.3x faster.
- **Shield.** A raised shield stops a shot outright, for block stamina. Out of stamina, your guard
  breaks and the shot goes through.
- **Roll.** The roll's invulnerability frames dodge the hit. A ghast fireball's blast still
  catches you nearby.
- **Guardians** keep vanilla's beam. Its long charge-up is already the telegraph.

## How it is built
- **`combat/beasts.rs`** holds the families, movesets and choices, and the blink point. Most moves
  strike with `Side::Body`: a thick line from the chest forward, `h` and `reach` in tenths of a
  block, sized with the mob. These go through the same arcs, guard, parry, poise and injury
  contacts as everything else.
- **New `Move` fields:** `leap` (a pounce or hop leaves the ground), `blink` (when an enderman
  teleports) and `toss` (an upward fling with the shove).
- **`combat/shots.rs`** (a child of `server`) holds shots for their telegraph, re-aims and releases
  them, and lets guards meet them in flight.
- **`combat/beastdraw.rs`** hides up to 8 parts of a spider, creeper, hoglin, zoglin or ravager
  mid-move and redraws them posed. Vanilla's rest angles (a spider's leg splay) are set as
  `setupAnim` sets them.
- **Kept vanilla:** slimes, silverfish, endermites, phantoms, the warden, the creaking and the
  shooters keep vanilla's drawing and their own animations. Our moves add the trail, the
  telegraph sounds and the hits.
- **Endermen** use the humanoid path, with straight arms and the arcs reaching along them
  (`ENDER_ARM`).

## Not yet seen in-game
- **Part names.** The posed part names (`body0`/`body1` on spiders, a ravager's
  `neck`/`head`/`mouth`) and the pitch pivots are from vanilla's models. If a part shows doubled
  or missing mid-move, its name is wrong.
- **Phantoms and brain mobs.** A phantom's own flight control may fight the dash. Brain-driven
  mobs (hoglins, zoglins, the warden, breezes, the creaking) rely on our goal stopping their
  navigation, as piglins do.
