# Combat pass 5: every fighter

Status: built Dec 12 and not yet play-tested. The decisions are in
[COMBAT_DESIGN.md](COMBAT_DESIGN.md#pass-5-decisions-jack-dec-12).

## What each mob does
| Mob | Moves | Counter |
| --- | --- | --- |
| Iron golem | **Smash:** both arms go up over its head, then come down together, flinging what they hit into the air as vanilla's swing does. **Ground-pound** (cooldown 100 ticks): the arms go higher for longer, then a 2.4-block quake. The arms are posed by us. | Block or parry the smash; roll out of the pound. |
| Wolf | **Bite:** quick. **Leaping bite** from 2–5 blocks (cooldown 60). | Anything. |
| Polar bear | **Claw swipe.** **Maul** (cooldown 90): a longer wind-up, then a crash with a 1.5-block quake. | Parry the swipe; roll the maul. |
| Panda (angry) | **Swat:** heavy, with a shove. | Block or parry. |
| Bee | **Sting:** it hangs and lines up, then darts down its locked line. Poisons for 10 s. A bee that stings is spent; one that misses tries again after 3 s. | Roll through it, or parry. |
| Evoker, illusioner | **Repel** (cooldown 60): up close, a telegraphed push that throws you back. Their spells and the illusioner's bow stay vanilla's. | Block it, or keep out of reach. |
| Goat | Its ram stays vanilla's, so it still goes through our guard, parry and roll. New: an amber glow pulses at its head through the wind-up. | Parry, block or side-step. |
| Shulker | Its bullets are held glowing before they fire (since the arrow update). A parry knocks one out of the air, and a shield stops it. It can now be staggered. | As shots. |
| Llama, trader llama, snow golem | Their spit and snowballs are held for a telegraph before flying, and can be parried back or blocked. | As shots. |

## Combat mode is the on switch
Jack (Dec 12): out of combat mode, a player's controls are vanilla's. Left click mines and hits
with vanilla's swing. There are no swings of ours, no guard or parry, no rolls and no lock-on.
Combat mode (R) turns all of it on. The client tells the server (`net::ModeInput`) on a toggle
and every 2 s, and the server leaves `attack_entity` to vanilla while it's off. Mobs fight with
their movesets either way.

## Who gets hit
- **Defenders and animals** (golems, wolves, polar bears, pandas, bees): their arcs and quakes only
  catch the player they are fighting. A golem pounding a zombie next to you doesn't hit you.
- **Mob against mob:** every moveset mob's arcs and quakes land on the mob it is fighting. This
  covers a golem's zombie, a wolf's skeleton or sheep, and a zombie's villager.
- **Poise:** every mob with a moveset can be staggered, not only hostiles. Aim assist and
  lock-on still look only for hostiles, so swinging near your dog doesn't turn you onto it.

## Not yet seen in-game
- **Iron golem arms:** the part names (`right_arm`, `left_arm`) are from vanilla's model. If an
  arm doubles or vanishes mid-smash, the name is wrong.
- **Vanilla's own attack animations** still play when vanilla's melee goal fires between our
  moves (a golem's arm flail, a polar bear standing up). Their damage is cancelled.
- **Shulker bullets:** whether a parry knocks a shulker's homing bullet out of the air reliably.
