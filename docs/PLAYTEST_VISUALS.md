# Play-test checklist: injury body visuals

Play **GTmod** in the Horizon launcher (`native-11cd443-9514d9abef14`), in a **Survival** world with cheats on. Use third person
(**F5**) unless a step says otherwise. `/injury reset` clears everything between steps. If the game
crashes, send these files:
- the newest file in `%APPDATA%\horizon\instances\gtmod\crash-reports\`;
- `logs\latest.log`.

## 1. Wounds cut into the skin

- [ ] `/injury wound right_forearm slash 6`. On the right forearm:
  - [ ] a ragged cut is open in the skin;
  - [ ] red muscle shows inside, with walls going in;
  - [ ] blood runs down the side if it's on a side face.
- [ ] `/injury wound torso puncture 10` (repeat until it's deep). Inside you see:
  - [ ] pale ribs near the top;
  - [ ] pink lung and gut colours;
  - [ ] a dark red heart near the front middle.
- [ ] `/injury wound left_thigh blast 8`: a torn crater.
- [ ] `/injury wound head burn 6`:
  - [ ] a charred, blistered patch, with raised bumps;
  - [ ] **no** hole through the head.
- [ ] `/injury wound right_upper_arm bruise 5`: a purple-blue bruise, no hole.
- [ ] Wear a **chestplate**, then take it off:
  - [ ] the torso and arm wounds hide under it;
  - [ ] they come back when it's off.
- [ ] **A skin with a jacket or sleeves:** marks show **over** the jacket and sleeves.
- [ ] **First person:**
  - [ ] the forearm cut shows on your own arm;
  - [ ] the arm still holds items normally.

## 2. Aging, dressings and scars

- [ ] Leave the slash to heal (eat to stay full). It should go:
  - [ ] fresh;
  - [ ] clotted (dark clots inside);
  - [ ] scab (closed, raised, dark brown);
  - [ ] mending (pink);
  - [ ] gone, or a pale **scar** for a deep one.
- [ ] Bandage an open wound:
  - [ ] a gauze pad sits over it, with a blood blot that browns as it heals;
  - [ ] the hole and trail are hidden.
- [ ] A scar fades away over about 20 minutes.

## 3. Limp and wrecked limbs

- [ ] Every injured part lines up exactly with the rest of the body: nothing lifted or oversized.
- [ ] `/injury break left_upper_arm`. The arm is **wrecked** and stays so until it mends past 25%:
  - [ ] a wet dark blood film;
  - [ ] torn flesh;
  - [ ] three bone splinters sticking out.
- [ ] It **hangs limp** from the shoulder while wrecked, and still does once splinted:
  - [ ] walking makes it swing;
  - [ ] stopping and turning make it sway;
  - [ ] the elbow bends loosely.
- [ ] `/injury break right_shin`: the lower leg swings from the knee as you walk.
- [ ] Another player watching sees the same swing.
- [ ] (A chestplate stays in the normal arm pose. That's a known limit.)

## 4. Pale face and blood stains

- [ ] Bleed down to under ~60% blood (`/injury wound torso slash 8` a few times):
  - [ ] the face goes pale and grey-blue;
  - [ ] dark hollows under the eyes;
  - [ ] pale lips.
- [ ] A helmet hides the pale face.
- [ ] Cuts splash blood on you, with runs down the sides. It dries from bright red to dark brown over about 2 minutes.
- [ ] While you bleed, stains build and trickle down to the part below.
- [ ] Punch a bleeding mob with bare fists: your hands and forearms get bloody.
- [ ] Stains show **on top of armour** when it's worn.
- [ ] Swim: the stains wash off fast. Rain washes them slowly. On land they fade over a few minutes.

## 5. Shaders and servers

- [ ] With an **Iris shader pack** on, everything above still shows:
  - [ ] holes are holes;
  - [ ] marks and stains aren't black squares or invisible.
- [ ] On a **server** (or LAN), a second player sees the wounds, limp limbs, stains and pale face.
- [ ] `/injury diagnostics` ends with "Body visuals: …". Tell me the numbers if something is missing.
