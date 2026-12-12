# Injury Phase 3: knockout, knockdown and ragdolls

Status: design agreed with Jack (Dec 12 2026). Milestones 1 to 6 built into GTmod, awaiting play-test.

Phase 3 builds on combat pass 1's poise. It replaces Phase 1's stand-in "daze" effects, which
were used for concussion and fainting.

## Jack's decisions (Dec 12)

| Question | Answer |
| --- | --- |
| What puts a body on the ground | **All four:** concussion and blood-loss faint (medical knockout); a poise-break knockdown; mobs knocked down too; big hits launch bodies. |
| Escape | **4-key WASD sequence, instant wake.** Works on every kind of knockout. |
| Downed bodies | **Full Verlet ragdoll:** joints flop, bodies tumble down slopes and off ledges, limbs rest on terrain, others can push you. Players are drawn in their own skin with their wounds; mobs in their textures. Mobs also ragdoll on death. |
| Mobs vs a downed player | **They keep attacking.** |
| How zombies hit a downed player | **A new ground stomp,** used only on a downed target. It raises a foot and stomps down: blunt and telegraphed like the other moves. |
| Which mobs get full ragdolls | **Humanoids now; the rest tumble.** Players and humanoid mobs get full limb ragdolls: the zombie family, skeletons, villagers, illagers, piglins and witches. Every other mob falls and tumbles as one rigid body until a later pass rigs it. |

## Rules (from the Java, adjusted by the decisions)

Times are in ticks (20 a second).

### Medical knockout

The screen goes dark.

- **Concussion:**
  - a blunt hit to the head knocks you out for 160 ticks;
  - it happens only when the head is not already concussed;
  - a second concussion doesn't extend a knockout already running.
- **Faint:**
  - triggered when blood falls below 0.40;
  - lasts `100 + round((0.40 - blood) * 500)` ticks;
  - can't happen again for 600 ticks, and never while you're already down;
  - sends the chat line "You pass out from blood loss."
- **Screen:**
  - a black vignette closes over 16 ticks to about 80%, breathing ±5%;
  - waking opens the eyelids over 60 ticks, with sag-blinks at 30% and 52%;
  - drawn as HUD overlays.

### Combat knockdown

No blackout.

- **Poise break:** a heavy hit that breaks a player's poise while they're already staggered
  knocks them flat for about 30 ticks.
- **Mobs:** a parry critical or a heavy hit that breaks a mob's poise knocks it flat for about
  30 ticks. Its AI is off and it ragdolls.
- **Launch (momentum):** a hit that leaves a body moving at 1.15 blocks a tick or more knocks it
  down.
  - The hit must commit: the body touches terrain, or it still carries 20% of that speed the
    same way.
  - Down time is `clamp(9 + ceil(min(speed, 5.5) * 3), 10, 26)`.
  - The rise waits until terrain contacts have been 7 ticks apart and the body has stopped
    moving for 4 ticks.

### Stacking

- A medical knockout during a knockdown turns medical; it wakes at the later of the two times.
- A new knockdown during the get-up puts the body down again.

### Down

- **Locked:** moving, jumping, sprinting, sneaking, attacking, using items, interacting and
  flying.
- **Free:** mouse look, chat and menus.
- **Hitbox and eyes:** the box is the ragdoll's lying box (0.6 wide, 0.65 tall); the eyes are at
  0.35.
- **Camera:** in first person it rides the ragdoll's head.
- **Damage** still applies. Hits land on the ragdoll's limbs where they lie.

### Escape

- The prompt opens when you go down: 4 keys from W/A/S/D, never the same key twice in a row.
- A right key advances the sequence; a wrong key restarts it and locks input for 3 ticks.
- Finishing the sequence wakes you instantly. You stand if there's room, or crawl if there
  isn't.
- The HUD shows a keycap panel with the lit key, a green or red flash and progress pips.

### Get-up

- The get-up starts when the timer and the momentum gate have passed and a standing box is free.
- It takes 14 ticks; the box and eyes blend back to standing.
- A player with no headroom stays down until they escape.
- Mobs crawl out: after 40 ticks pinned, they look for room within 6 blocks.

### Ragdoll

- **Simulation:**
  - Verlet points for the joints: head, chest, pelvis, shoulders, elbows, hands, hips, knees and
    feet.
  - Distance constraints along the bones, and angle limits at the elbows, knees and neck.
  - Gravity, collision against block colliders, and friction on the ground.
- **Where it runs (changed while building):** each side steps its own copy of the rig from the
  knock packet's kick and seed, held to the entity's position by a soft anchor. Vanilla physics
  moves the entity (and so the box hits land on); the ragdoll only shapes the body around it.
  This avoids sending joints 10 times a second for every body.
- **Drawing:**
  - Each part (head, torso, upper and lower arm, upper and lower leg) is placed between its
    joint points.
  - Players use their own skin and injury visuals: wounds, stumps, stains.
  - Humanoid mobs use their baked vanilla model.
  - Non-humanoid mobs are one rigid box that tumbles. Their vanilla model is drawn rotated by
    the box's orientation.
- **Death ragdolls:**
  - Mobs ragdoll on death; the body stays 70 ticks and sinks over the last 22.
  - Humanoids use the full rig; other mobs use the rigid tumble.
- **Pushing:** bodies pushing a ragdoll add at most 0.12 plus 0.22 × closing speed to its
  points, capped at 0.20.

### Ground stomp (zombie family)

- Chosen only when the target is down and within about 1.2 blocks.
- The zombie raises a foot (knee up, hip back), holds, then stomps down onto the body.
- It is blunt, telegraphed by the same trail and growl, and deals 1.2× attack damage.
- Its strike window sweeps the foot, so it hits a body lying on the ground.

## Build status (Dec 12)

Built into GTmod as `native-11cd443-0f6813c28934` (Dec 12). Compiles, and the full
`cargo test --lib` passes (98 tests). Jack play-tested the first build (M3 to M6) on Dec 12 and
found it fine. Pass 2 (limb hits, gear, stumps) is not play-tested yet: the checklist is
[PLAYTEST_PHASE3.md](PLAYTEST_PHASE3.md), section 9.

Fixes after Jack's first look at pass 2 (Dec 12):
- **Armour vanished on ragdolls.** The armour texture was named with its namespace
  (`minecraft:entity/equipment/...`); the draw is now tried with vanilla's bare name first (as the
  mob textures are given), then the namespaced one. `/injury diagnostics` gains a `Ragdoll gear`
  line (bodies with gear, armour pieces drawn and failed, the last failure and why) in case it
  still fails.
- **Zombies and husks hit the head nearly every time (standing).** Their arms swing at their
  shoulders, a player's chin, so the first contact of a swipe was at 1.45 to 1.8 blocks.
  `moves::arm_drop` now lowers both arms for each move by the angle from the mob's shoulder to
  the target's chest (`CHEST` 0.5 of its height), eased in over the wind-up. The server computes
  it when the move starts from the target's box, sends it in `MobMove.drop`, and the clients draw
  and trail the same lowered arms. Swipes, backhands and thrusts now first touch a player at
  1.15 to 1.3 (test `zombie_swipes_and_thrusts_land_on_the_chest_not_the_head`); overhead slams
  and flails still come down on the shoulders, now and then the head.
- **Fist blood didn't fit with armour on.** In first person the arm is drawn bare (vanilla draws
  no sleeve there) but its blood sat on a chestplate-sized shell; now it sits on the skin. In
  third person a slim arm's blood under a chestplate is stretched across the sleeve, which is
  always the wide arm's (`fit_x`), instead of floating off-centre inside it. Blood still goes on
  the armour where armour is drawn, and on the skin where it isn't.
- **Blood floated off the fist and legs under armour** (Jack, after the graves). Every vanilla
  chestplate paints only the upper half of its sleeve, so the forearm and fist show bare skin,
  yet the blood sat a pixel out around the whole sleeve. Measured from the game's own models and
  textures: helmet and chestplate grow 1.0, leggings 0.4 on the legs and 0.5 at the waist, boots
  0.9 (the old shell used 1.06 and 0.56 for all). The blood shell is now laid in bands down each
  region (`visuals::stain_bands`): just over the armour (+0.06) where that material's texture is
  painted (sleeve: 5 rows of 12, leather and chainmail 6, netherite 7; leggings to row 9,
  chainmail 8, and the waist rows 7-12; boots from row 6 and the sole; helmet all), on the skin
  everywhere else. The worn slots now carry the armour's material (`visuals::mat`); an elytra or
  pumpkin counts as nothing, another mod's armour as covering all of it.
- **Only enemies' blood goes on armour** (Jack). A player's own blood (their cuts, bleeding
  runs) stays under their armour; blood from hitting something that bleeds (fist smears and the
  fist coat, sprays) shows on it. Each splat now records `foreign` (saved in the body attachment,
  bit 16 of its first int). The overlay texture gained a third tile (128x384) painted with only
  others' blood; the armour bands of the stain shell read it, the skin bands the full stain tile.

| Milestone | State | Where |
| --- | --- | --- |
| M1 Verlet core | Done, 7 tests | `src/ragdoll/verlet.rs` (points, sticks with Equal/Min/Max, block clips through a `Solid`, friction after the constraint passes, sleep), `src/ragdoll/rig.rs` (15-joint humanoid, rigid box, `topple` turns a box about its leading bottom edge, `anchor`) |
| M2 Knockout rules | Done, 6 tests | `src/ragdoll/knock.rs` (`Down`: stacking, momentum gate, 14-tick get-up, headroom, 4-key escape with the 3-tick lock, `pinned` for the crawl-out) |
| M2 Server | Done | `src/ragdoll/server.rs`: registry, launch watch (every `living_damage_pre` victim, 4 ticks), escape keys, lying box (`entity_size` in `lib.rs`, refreshed via `injury::server::request_size_refresh`), movement and jump modifier `goudatry:knocked_down`, `KnockState` packets to players within 96 blocks (owner also gets the keys), resent every 40 ticks |
| Triggers | Done | Concussion and blood-loss faint knock out (`injury/server.rs`). Combat (`combat/server.rs`): a staggered player hit for 15+ poise is knocked down; a critical on a staggered mob, or a mob poise break from 15+ poise, knocks the mob down. `KNOCKDOWN_POISE` = 15 |
| Launch commit | Done, 1 test | A launch (1.15+ blocks a tick within 4 ticks of a hit, under 12) is held one tick and commits only if the body touches the ground or still moves a fifth of that speed the same way (`launch_commits`) |
| Locks (server) | Done | Attacks, item use and block clicks are cancelled while down (`lib.rs`); mobs get a priority-0 `Downed` goal holding MOVE, LOOK and JUMP (`combat/goal.rs`); a downed zombie starts no move, and one knocked down mid-move drops it (a hold lets go) |
| M3 Client | Done, 2 tests | `src/ragdoll/client.rs`: `movement_input` zeroes movement, jump, sneak, sprint and the key flags; `key_mapping_pre` turns forward/left/back/right presses into `EscapeKey` (repeats dropped) and cancels jump, sneak, sprint, attack, use, pick, drop and swap. HUD (`render_gui_post`): blackout vignette closing over 16 ticks to 80% with ±5% breathing; 60-tick eyelid wake with sags at 30% and 52%; the escape panel (title, the four keycaps in keyboard order, W above A S D, labelled with the bound keys, the one to press lit and pulsing, the pressed one flashing green or red for 7 ticks predicted on the press, pips). `camera_pose` puts the first-person camera at the ragdoll's head, blending back over the get-up; `render_hand` and `render_arm` are cancelled while down |
| M4 Drawing | Done, 4 tests | `src/ragdoll/draw.rs`. Each client steps a rig per downed body within 64 blocks (`client::tick`), built from the knock's kick and seed (a slump mostly back or forward for medical), moved with its entity, pelvis anchored softly, colliding through `LevelRef::clip`. `render_living_pre` draws it and cancels vanilla: six parts placed between their joints (`limb_frame` gives an arm's or leg's frame and elbow or knee bend; `axis_angle` turns it into one `rotate_about`), from vanilla's baked layer split at the joints. Players use their skin (wide or slim layer), with wounded parts drawn by `injury::visuals::ragdoll_part`; missing limbs and heads are left out. Humanoid mobs and rigid mobs come from the `look` table (layer, texture, size or box). A kind whose layer or texture fails is left to vanilla from the next frame. The get-up blends the joints back to a standing rig |
| M5 Crawl-out | Done, 2 tests | A mob ready to rise but pinned for 40 ticks is moved to the nearest free spot with a floor within 6 blocks (`crawl_spots`) |
| M5 Death ragdolls | Done, 1 test | `living_death` queues mobs with a look (not babies). A frog shell (no AI, no gravity, invulnerable, silent) named `goudatry_corpse|kind|entity|died|kick|seed|yaw` is summoned where it died and discarded after 70 ticks; strays from a save are cleared on join. The client hides the dying mob's vanilla tip-over, carries on the ragdoll it already had for that mob (or starts one from the kick), steps it unanchored, and sinks it 0.9 blocks over the last 22 ticks |
| Pass 2: limb hits | Done, 3 tests | The server steps its own ragdoll of each downed player (`ragdoll::server::rigs`, the same `client::new_rag` and `client::follow` the clients use, colliding through `LevelRef::clip`; none while getting up). `injury/lying.rs` makes each region a capsule along its bones (head a sphere); `localize_lying` in `injury/server.rs` traces a combat contact, a projectile or a player's look through them, and a blow with no contact (a mob's estimate, a projectile with no captured impact) through the part nearest where it came from. The hit point maps onto the region's segment box as its wound site. The two copies (server, each client) step apart, so a hit lands where the server's body lies, close to the drawn one |
| Pass 2: gear | Done, 2 tests | `ragdoll/gear.rs`: the server reads the six slots (armour, both hands) with their glint (enchantments or the glint override) and dye, and sends them in `KnockState.gear` and a corpse's tag (`...|yaw|item,foil,dye;...`, read at `living_death` before the drops). The client draws each armour piece from its kind's own armour layer (`minecraft:player#chestplate`, `minecraft:zombie#helmet`; none for a kind without one, a villager) split at the joints as the body is, textured `entity/equipment/humanoid[_leggings]/<material>`, leather tinted (its dye, or the default brown) with its overlay; glint with `set_glint`. Held items sit in the bent hands as `ItemInHandLayer` holds them (`ItemStack::of` the id, glint reapplied). Missing parts carry no armour; a beheaded body no helmet |
| Pass 2: stumps | Done | A lost forearm or shin leaves the stump and its cut face (open or dressed), a whole lost limb its opening in the torso, a lost head the neck (`injury::render::ragdoll_stump`, `ragdoll_socket`, `ragdoll_neck`: the standing model's pieces drawn in the ragdoll part's frame) |
| Pass 3: pushing | Done, 4 tests | `ragdoll/push.rs`: every body near a ragdoll (`LevelRef::entities_in`, no items, orbs or projectiles, not the ragdoll's own entity, other downed bodies or corpse shells) pushes the points inside its box sideways from its middle: at most `0.12 × depth + 0.22 × closing speed`, capped at 0.20 a tick, never past a point's own speed that way. Ragdolls and corpses lying on each other are eased apart point by point (half the overlap a tick each, at most 0.1). The clients push their copies and corpses; the server pushes its copy of a downed player, so hits follow |
| Pass 3: variants, wool | Done, 1 test | No API reads a mob's variant, so the server guesses it from the biome it lies in, as vanilla picks it at spawn (`server::variant`: farm animals `spawns_cold/warm_variant_farm_animals`, wolves by their spawn biomes), sent in `KnockState.variant` and the corpse tag. `draw::look_variant` gives the cold and warm cow, pig and chicken their own models and textures, and wolves their coats. Sheep get their wool layer (`sheep#wool`, white). Five texture paths in the look table were wrong (cow, pig, chicken, wandering trader, witch: those mobs fell back to vanilla's tip-over); fixed |
| Pass 3: Downed goal | Done | Every kind with a look that isn't a tracked hostile (villagers, the wandering trader, iron golems, cows, pigs, sheep, chickens, wolves) gets `combat::goal::DownedGoals`: it lies still while down |
| Player grave | Done, 3 tests | `ragdoll/grave.rs`. `living_death` notes a dying player (where, yaw, push, worn gear, name); `living_drops` takes every item out of their drop list (experience stays orbs; a fall out of the world changes nothing). Next tick the body is laid as a corpse shell (`server::summon_corpse`, persistent) whose tag says `grave` 1 and carries the owner's UUID, skin hash and arms; its items are the `goudatry:grave` attachment on the shell (item NBT), saved with it. No items (keepInventory): a corpse that sinks after 70 ticks. A cancelled death gives the items back. Right-click: the client casts a ray from the eye through every ragdoll point (4.5 blocks, blocks in between stop it) and sends `goudatry:open_grave`; a click on the frog shell itself also opens it (`entity_interact`). The server opens a native chest menu (1-6 rows, "<name>'s body") within 6 blocks; it moves nothing itself: a click on a grave slot gives that stack to the clicker (`give_stack`, overflow drops for them), saves, and shows every viewer the new contents, so several players loot it at once without copies. More than 54 items wait and fill emptied slots. Viewers past 8 blocks are closed. Emptied: every menu closes, the attachment goes, the tag becomes `grave` 2 with `died` set back so it sinks over 22 ticks, and the shell goes. The stray sweep leaves full graves alone (they come back after a restart). The client draws a player's body in the owner's skin (`injury::render::owner_skin`: their own, as drawn on them in view, or the downloaded one by hash) with their armour and held items, hides the dying player's vanilla tip-over, and settles a grave first seen long after it fell (100 steps) instead of dropping it again |
| M6 Ground stomp | Done, 3 tests | `MoveId::Stomp` (9) in `combat/moves.rs`: knee up and leaning back by 16, foot down 16..20, recovery to 38; 1.2× damage, 14 poise, blunt, lunge 0.2. `Side::RightFoot` windows sweep the knee, heel and toes (`anim::foot`, `striker`), also for the client's trail. `choose` takes `target_down`: a downed target is only stomped, within 1.2 blocks |

Known limits of this build (candidates for the next pass):
- Armour trims, non-armour headwear (pumpkins, skulls) and elytra aren't drawn on ragdolls; a
  held item has no components beyond its glint (a filled map or a banner shows its plain model).
- Armour textures are guessed from the item id (`iron_chestplate` uses `iron`); a modded armour
  whose asset is named differently is left off.
- Variants are guessed from the biome a mob lies in: an animal bred or led elsewhere shows the
  local variant. Tame and angry wolves show the wild coat; every sheep shows white, unshorn wool
  (no API reads a sheep's colour or whether it's sheared).
- A grave's skin is the owner's only if this client has their skin loaded (they're in view, or
  were this session); otherwise it shows a default skin. Its wounds and missing limbs aren't kept.
- A grave is take-only: items can't be put back in. Every click takes the whole stack to the
  inventory (no splitting).
- A grave killed by a command (`/kill @e`) loses its items.

## Player grave (Jack's picks Dec 12)

A player who dies leaves their ragdoll where they died, holding their items, opened like a chest.
It stays until emptied (no timeout, survives logouts and restarts), anyone can open it, it sinks
away once the last item is taken, and experience drops as vanilla orbs. Built: see the build
status table.
