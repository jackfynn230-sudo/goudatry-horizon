# Injury Phase 3: knockout, knockdown and ragdolls

Status: design agreed with Jack (Dec 12 2026). Being built.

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

Not built into GTmod yet; nothing here is play-tested.

| Milestone | State | Where |
| --- | --- | --- |
| M1 Verlet core | Done, 7 tests | `src/ragdoll/verlet.rs` (points, sticks with Equal/Min/Max, block clips through a `Solid`, friction after the constraint passes, sleep), `src/ragdoll/rig.rs` (15-joint humanoid, rigid box, `topple` turns a box about its leading bottom edge, `anchor`) |
| M2 Knockout rules | Done, 5 tests | `src/ragdoll/knock.rs` (`Down`: stacking, momentum gate, 14-tick get-up, headroom, 4-key escape with the 3-tick lock) |
| M2 Server | Done, compiles | `src/ragdoll/server.rs`: registry, launch watch (every `living_damage_pre` victim, 4 ticks), escape keys, lying box (`entity_size` in `lib.rs`, refreshed via `injury::server::request_size_refresh`), movement and jump modifier `goudatry:knocked_down`, `KnockState` packets to players within 96 blocks (owner also gets the keys), resent every 40 ticks |
| Triggers | Done | Concussion and blood-loss faint now knock out (`injury/server.rs`, the old daze is gone from those two sites). Combat (`combat/server.rs`): a staggered player hit for 15+ poise is knocked down; a critical on a staggered mob, or a mob poise break from 15+ poise, knocks the mob down. `KNOCKDOWN_POISE` = 15 |
| Locks (server) | Done | Attacks, item use and block clicks are cancelled while down (`lib.rs`); mobs get a priority-0 `Downed` goal holding MOVE, LOOK and JUMP (`combat/goal.rs`, on the zombie family and every other tracked hostile) |
| M3 Client | Next | `src/ragdoll/client.rs` only stores `KnockState` so far. To do: input lock (`movement_input`, `key_mapping_pre`, no sprint or sneak), WASD capture that sends `EscapeKey`, the keycap HUD, blackout and eyelid wake for medical, `camera_pose` to the ragdoll head |
| M4 Drawing | To do | Step a rig per downed body on the client (`render_frame_pre` or the client tick), hide vanilla parts, draw parts between joints: players with skin and injury visuals (`injury::visuals::draw_part`), humanoid mobs from baked layers, other mobs as a rigid tumble from a kind to layer and texture table (fall back to vanilla when `model_part` returns false) |
| M5 Mob extras and death | To do | Mob crawl-out after 40 ticks pinned; death ragdolls (70 ticks, sinking over the last 22) need a shell carrier entity for corpses past vanilla's 20-tick death |
| M6 Ground stomp | To do | A zombie-family move, chosen when the target is down within 1.2 blocks; 1.2× damage; the foot sweeps low |

Still open in the code: the launch's "commit" check (touching terrain, or keeping 20% of the
speed the same way) is not in yet; a launch is any tick-to-tick move of 1.15 blocks or more
within 4 ticks of a hit. Mobs knocked down that aren't tracked hostiles only get the movement
modifier, not the `Downed` goal.
