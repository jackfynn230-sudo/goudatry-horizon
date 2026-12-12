# Play-test checklist: injury Phase 1

Play **GTmod** in the Horizon launcher and use a **Survival** world. The body HUD isn't drawn in
Creative, because Horizon doesn't draw the health row there. Keep Creative handy for `/give` and
switch back with `/gamemode survival`.

Items: `/give @s goudatry:bandage 16` and `/give @s goudatry:splint 16`.
Recipes: paper + string makes 2 bandages; 2 sticks + string make 1 splint.

If it crashes, send me `C:\Users\jackf\AppData\Roaming\horizon\instances\gtmod\crash-reports\`
(the newest file) and `logs\latest.log`.

## 1. It loads

- [ ] The world opens without a crash.
- [ ] Bottom-left shows a **BODY** panel with a green figure and **VITAL 100%**.
- [ ] The hearts are gone, but armour, food and air still draw in their usual places. Armour now
      sits on the row where the hearts were.
- [ ] `/injury diagnostics` prints a line per region, all at 100%.

## 2. Falls go into the legs

- [ ] Jump off something 8–10 blocks high. Both shins turn yellow or orange; head and torso stay
      green; VITAL stays near 100%.
- [ ] Fall further (about 20 blocks). The shins hit 0 and show **x**, the action bar says "Your
      left shin / foot is broken." with a bone-crack sound, and the thighs take damage too.
- [ ] With broken legs you're much slower, can barely jump and can't sprint.
- [ ] Use a **splint**: "Splinted Left shin / foot." The **x** turns pale blue and you can move
      a bit better. Use another for the other leg.

## 3. Located hits

- [ ] Let a zombie hit you. Mostly the torso and arms should colour; the head rarely.
- [ ] Get shot by a skeleton. The region the arrow struck takes the damage, and you'll hear a wet
      hit. That region shows a red **!** (bleeding), and the blood vial appears right of the
      hotbar and starts dropping.
- [ ] Use a **bandage**: "Bandaged …", the **!** goes away and the vial stops falling, then
      slowly refills.
- [ ] Bleeding alone never kills: it stops at 1 heart of vital.
- [ ] Armour: wear a full iron set and take arrows. Cuts bleed less often.

## 4. Multiplayer (second player or a LAN friend)

- [ ] Hit them with a sword. The region you aim at, through your crosshair, is the one that
      takes the damage. Check with `/injury diagnostics <name>` (needs op).
- [ ] A mace or an empty fist bruises rather than cuts. Hard blunt head hits cause a concussion:
      nausea and slowness for about 8 s, and "You are concussed."
- [ ] Break both of their forearms with a mace. They can't use items in the hand whose arm is
      broken, and can't attack or mine with a broken main arm. A splint restores it.

## 5. Healing and death

- [ ] With food at 18 or more, damaged limbs slowly heal back to green (about 4 minutes from
      empty) while VITAL is 100%. Your hunger drains faster while that happens.
- [ ] A Regeneration or Instant Health potion heals every region at once.
- [ ] Getting head or torso to 0 kills you, with a normal death message ("was slain by
      Zombie"). A **Totem of Undying** in hand saves you and the vitals come back to about 5%.
- [ ] After respawning the body is fully green and the vial full.
- [ ] `/injury reset` heals everything instantly.

## 6. Persistence

- [ ] Get injured, quit to the title, rejoin. The same injuries are still there.

## What to tell me

For anything that's off, say which item and what you saw. Especially watch whether the region
that turns colour matches where you were hit. `/injury diagnostics` after a hit shows the last
hit's `strategy` (how it was located) and `region`, which helps a lot.
