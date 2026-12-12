# Play-test checklist: injury Phase 2 (amputation)

Play **GTmod** in the Horizon launcher (`native-11cd443-32f06974b965`) in a **Survival** world with cheats on.
Creative works too now: missing limbs slow you there as well, but bleeding and pain don't
happen in Creative. If it crashes, send the newest file in
`%APPDATA%\horizon\instances\gtmod\crash-reports\` and `logs\latest.log`.

## 1. Test amputation by command

- [ ] `/injury sever right_hand`. You hear the sever sound, chat says "Test amputation: Right
      forearm / hand…", and the BODY panel shows the right forearm dark grey with a red **!**.
- [ ] **Third person (F5):**
  - [ ] the right arm ends halfway, in your own skin;
  - [ ] the cut end shows red flesh and a bone, and blood pulses from it;
  - [ ] nothing is drawn in that hand.
- [ ] **First person:**
  - [ ] the empty right hand is a short stump;
  - [ ] holding an item in that hand draws nothing;
  - [ ] right-clicking with it does nothing.
- [ ] Bandage it. The **!** goes away, the stump end turns to gauze and the pulsing stops.
- [ ] `/injury sever right_arm` while the forearm is already gone says it's already missing.
      `/injury reset`, then `/injury sever right_arm`: the whole arm is gone and there is an
      opening at the shoulder. Your chestplate is hidden.
- [ ] `/injury sever left_foot`: the left leg ends at the knee and your boots are hidden. You now
      kneel lower, and your view drops a little.
- [ ] `/injury sever left_leg` and `/injury sever right_leg`: legless. You crawl along at about a
      quarter speed with almost no jump and can't sprint, even in Creative (when not flying).
      Your view sits low, you fit under 1-block gaps (**F3+B** shows a box about 1 block tall),
      and the body is drawn sitting low.
      **(This is the riskiest bit: tell me if the body vanishes or looks wrong.)**
- [ ] Left undressed, a stump keeps draining VITAL and can kill you. Bandaging stops that.
- [ ] `/injury reset` restores every limb, and the box is full height again at once (**F3+B**)
      with normal speed and view height.

## 2. Real amputations

- [ ] **Sharp cut.** Get an arm low (to about 20%), then take a heavy sword or axe hit (a
      netherite axe from a second player, or `/effect` Strength on a vindicator). Sometimes the
      limb comes off:
  - [ ] chat says "Left upper arm severed. Bandage the stump; recover the limb for surgery.";
  - [ ] a severed limb flies off the joint, with a blood spray and drips behind it.
- [ ] **Blunt crush.** A big fall (about 30+ blocks) can crush a leg off: "crushed off", with a
      crunch sound. Sometimes both legs go.
- [ ] **In your skin.** The limb flies off tumbling, then lies flat on the ground as a Minecraft
      arm or leg block **in the owner's skin** (sleeve or trouser pixels included), with a bloody
      cut end. **(New and the riskiest bit: if limbs are invisible, upright, or a plain skin tone,
      run `/injury diagnostics` with a limb nearby and send me the last line, `Limb shells: …`.)**
- [ ] **On the ground:**
  - [ ] the limb lies there and walking over it does **not** pick it up;
  - [ ] looking at it shows "Right click: pick up …" under the crosshair, and right-click puts it
        in your inventory.
- [ ] **In hand** (first person and F5) it's drawn in the owner's skin at real size: a shin is half
      a leg, a whole leg is the full 12 pixels. **If you see a frog on the ground instead of the
      limb, tell me.**
- [ ] **In the inventory** it's a plain blocky icon in a generic skin tone.
- [ ] **Decay.** On the ground and in the inventory it starts fresh, then over about 12 minutes
      goes pale, grey and then dead. Right-click with it does nothing yet.
- [ ] **Persistence.** Leave a limb on the ground, walk far away and come back: it's still there.
      Die and respawn: about 10 minutes later the old limb disappears.

## 3. Beheading

- [ ] `/injury behead`. You die with your head gone and the body on the ground is headless with a
      neck stump. A "<you>'s severed head" drops and sits on the ground **in your skin** with a
      bloody neck. Held, it shows in your skin too.
- [ ] Hold a **Totem of Undying** and run `/injury behead` again: the totem saves you and your
      head stays.

## 4. Multiplayer (second player)

- [ ] When they lose an arm or leg, you see their stump in their skin. If it shows Steve or a
      plain skin-tone stump instead, tell me.
- [ ] You see their blood spray and stump pulses, and their armour is hidden on the missing limb.
- [ ] You can pick up a limb they lost, and on the ground it shows in **their** skin.

## 5. Shaders

- [ ] With a shader pack on, the blood drops and splats still show and are lit and shadowed like
      blocks, and the stumps draw on the player.
