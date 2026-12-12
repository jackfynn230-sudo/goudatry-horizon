# GoudaTry injury system: Phase 1 "body core" rules spec (from Java source)

Source tree: `src/main/java/com/gouda/goudatry/injury/` (paths below are relative to it unless
prefixed `client/`, `api/`, `mixin/`). Snapshot: branch `standalone`, HEAD `93779a1` (2026-12-11).
Code wins over docs. Discrepancies are collected in section 13.

Conventions
- "HP" = vanilla health points (player max health `M`, default 20). All regional damage is in HP units.
- "Integrity" = per-region fraction 0..1. Region points = integrity x capacity.
- "Medical second" = one pass of the every-20-server-ticks loop (`InjuryService.java:827`).
  `BloodService` runs on its own 20-tick clock (`level.getGameTime() % 20`, `BloodService.java:124`),
  not the same phase as the server tick counter.
- Attribute modifiers are all `ADD_MULTIPLIED_TOTAL` (final value x (1 + amount)) (`InjuryService.java:1136`,
  `BloodService.java:211`).

---------------------------------------------------------------------------------------------------

## 1. Body regions, capacity, vitals, death

### 1.1 Regions (ordinal order is the save/network order; never reorder) - `BodyRegion.java:5-9`

| id | enum | label | coef | cap @ M=20 | limb? | downstream |
|---|---|---|---|---|---|---|
| 0 | HEAD | "Head" | 0.75 | 15 | no (vital) | - |
| 1 | TORSO | "Torso" | 1.50 | 30 | no (vital) | - |
| 2 | LEFT_UPPER_ARM | "Left upper arm" | 0.60 | 12 | yes | LEFT_LOWER_ARM |
| 3 | LEFT_LOWER_ARM | "Left forearm / hand" | 0.50 | 10 | yes | - |
| 4 | RIGHT_UPPER_ARM | "Right upper arm" | 0.60 | 12 | yes | RIGHT_LOWER_ARM |
| 5 | RIGHT_LOWER_ARM | "Right forearm / hand" | 0.50 | 10 | yes | - |
| 6 | LEFT_UPPER_LEG | "Left thigh" | 0.80 | 16 | yes | LEFT_LOWER_LEG |
| 7 | LEFT_LOWER_LEG | "Left shin / foot" | 0.65 | 13 | yes | - |
| 8 | RIGHT_UPPER_LEG | "Right thigh" | 0.80 | 16 | yes | RIGHT_LOWER_LEG |
| 9 | RIGHT_LOWER_LEG | "Right shin / foot" | 0.65 | 13 | yes | - |

- `capacity(M) = max(1, M * coef)` (`BodyRegion.java:14`). Coefficients sum to 7.35 (they are not a partition of M).
- Integrity is stored as a fraction, so changing max health rescales capacity but keeps percent (`BodyState.java:16` doc).
- Limb = any region except HEAD/TORSO (`LimbFunction.java:10-12`). `downstream()` is used by severing only.

### 1.2 Per-region state (`BodyState.java:17-18`, `WoundState.java:11-13`)
- `integrity[10]` in [0,1]; `severIds[10]` ("" = present; non-empty = missing, shared by an assembly);
  `brokenMask` (bit per limb region); `epoch` (UUID string, new per life/reset), `revision` (+1 per change),
  `lastHit` (<=256 chars context).
- `WoundState`: `severity` 0..1, `bleedSeconds` 0..120, `fractured`, `concussed`, `bandaged`, `splinted`,
  `recoverySeconds` 0..600, `open`, `visualSeed`, `trauma` (<= 5 marks per region, `InjuryTrauma.java:16`).
- **Broken vs fractured are different flags.** `broken` (bitmask) is set automatically on a present limb whose
  integrity is exactly 0, and cleared when integrity >= 0.60 or the limb is missing (`BodyState.java:81-88`,
  `LimbFunction.java:6`). `fractured` is a wound flag set by blunt trauma (section 7.1).

### 1.3 Vitals and the vanilla HP mirror
- Life ratio (normal rule): `vital = min(integrity[HEAD], integrity[TORSO])` (`BodyState.java:98-101`,
  `InjuryVitals.java:63-65`). Limbs never kill directly.
- Vanilla health is only a mirror: after every commit `health = max(1, M * vital)` while alive
  (`InjuryService.java:288-290`). HUD "VITAL %" shows the same ratio.
- External edits: every server tick the expected mirror is compared with actual health; a positive delta is
  treated as a heal of `delta` HP (section 6.2), a negative delta lowers head AND torso integrity by `-delta/M`
  each (`InjuryService.java:228-243`, `BodyState.java:216-222`).
- During a hit vanilla is only given `min(max(0, before-after), max(0, health-1))` where
  `before/after = max(1, M*vital)` pre/post preview, so vanilla can never kill on its own
  (`InjuryDamageTransaction.java:68-77`, applied at `InjuryService.java:142-143`).

### 1.4 Death
- `vital <= 0` at any mirror refresh -> death path (`InjuryService.java:253-286`):
  1. If alive, run vanilla totem check (`checkTotemDeathProtection`). If a totem fires, head and torso are raised to
     at least `max(1, health)/M` (vanilla totem sets health 1, so 1/M = 5% at M=20) via `healVitalsTo`
     (`BodyState.java:156-162`) and the mirror is re-applied. Totem is evaluated by the medical layer because the
     vanilla hit never reaches 0.
  2. Else a registered power "whole-body rescue" may cancel (out of scope).
  3. Else `setHealth(0)` + `player.die(source)`. If another mod cancels death and leaves health > 0, vitals are raised to
     `health/M` (`:280-284`).
- Respawn (not End exit): brand-new healthy body with a new epoch; blood refilled to 1.0 (`InjuryService.java:57-68`,
  `BloodService.java:214-220`). Body attachment is `copyOnDeath` but always replaced on respawn.
- Variant (skip for Phase 1, note only): a power can register a "whole-body" rule where life =
  coef-weighted mean of all present integrities and overflow spreads (`InjuryVitals.java`, `BodyState.java:106-113`,
  `InjuryDamageRouting.java:38-77`).

---------------------------------------------------------------------------------------------------

## 2. Damage pipeline and routing

### 2.1 Stage order (per `hurtServer` invocation)
1. `hurtServer` is wrapped: a hit scope is pushed (thread-local stack) with a fresh UUID, the pose frame, contact,
   profile, impact kind and an **armor-coverage snapshot**, all captured *before* vanilla armor/invulnerability
   (`mixin/LivingEntityInjuryContextMixin.java:31-36`, `InjuryHitScope.java:320-411`).
2. Vanilla/NeoForge: item blocking, i-frames, armor, enchantment protection, Resistance, `LivingDamageEvent.Pre`.
3. After the ABSORPTION reduction is set (absorption hearts consumed):
   `routeFinalDamage` (`mixin/LivingEntityInjuryDamageMixin.java:51-61`, `InjuryService.java:115-144`).
   `accepted = container.getNewDamage()` = post-armor, post-Pre, post-absorption damage.
   Shares are chosen (2.3), the routing is **prepared** once, and the container damage is replaced with the mirror
   delta (1.3).
4. `LivingDamageEvent.Post` -> `InjuryService.damage` (`InjuryService.java:293-538`): the prepared routing is
   **claimed** (re-routed against the current body, `InjuryDamageTransaction.java:50-59`), wounds/fractures/bleeding
   computed, state committed, mirror refreshed (possibly death).
- One claim per hit: `prepare` refuses if already prepared/committed (`InjuryDamageTransaction.java:38`); `claim`
  sets `committed` and returns null the second time; a scoped Post with nothing prepared is ignored
  (`InjuryService.java:303-304`). If the body epoch changed between prepare and claim (reset/respawn), nothing applies.
- Nested hits: the scope is a stack; `current()` matches by identical target AND identical DamageSource object
  (`InjuryHitScope.java:430-435`).
- Fully absorbed by a power's "Fortitude" -> skipped entirely (`LivingEntityInjuryDamageMixin.java:27-48`) (power-specific).
- Unscoped Post (no scope found, rare): uses `e.getHealthDamage()` with the profile split in 2.3 directly
  (`InjuryService.java:317-342`).

### 2.2 Source profile (`InjuryDamageRules.java:40-50`), keyed on damage-type id + vanilla tags
Evaluated in order:
1. **Systemic** ids -> `TORSO`: `minecraft:drown, starve, magic, indirect_magic, wither, in_wall, out_of_world,
   generic_kill, outside_border`, `goudatry:bleeding` (`:22-26`). (So void, /kill, starvation, drowning, suffocation,
   magic/poison, wither all hit the torso only; torso is uncapped so they kill normally.)
2. Tag `is_fall` or id `minecraft:hot_floor` -> `LOWER_LEGS`.
3. `minecraft:falling_anvil, falling_block, fly_into_wall, stalagmite` -> `HEAD`.
4. Tag `is_explosion` or `is_fire` or id `minecraft:lightning_bolt` -> `DISTRIBUTED`.
5. Tag `is_projectile`, or the direct entity is a LivingEntity -> `CONTACT`.
6. Otherwise -> `TORSO` (named fallback for unknown mod damage).
- `withContactEvidence`: a TORSO profile with a server-supplied/strike ray and a non-systemic key is upgraded to
  CONTACT (`:28-30`, used `InjuryHitScope.java:343-344`).
- `NONE` exists in the enum but `profile()` never returns it.

### 2.3 Share maps (`InjuryService.damageShares`, `InjuryService.java:146-164`)
- `LOWER_LEGS`: L shin 0.5, R shin 0.5 (falls, hot_floor). (Oriented Big Air landings replace this, 5.2.)
- `HEAD`: head 1.0.
- `DISTRIBUTED` + heat source (tag `is_fire` or `hot_floor`, `:582-584`): `burnShares` (below).
- `DISTRIBUTED` otherwise (explosions, lightning): 0.1 to each of the 10 regions.
- `CONTACT`: 1.0 to the contacted region, or torso if no contact was resolved.
- `TORSO`: torso 1.0.
- `burnShares` (`InjuryTrauma.java:96-119`), driven by `exposure` = sum of severity of all existing BURN marks:
  - exposure < 0.36: torso 0.50 (0.20 if id `minecraft:lava`), each shin (1-torso)/2.
  - exposure < 0.85: torso .26, shins .17 each, thighs .09 each, forearms .11 each.
  - else: torso .20, head .08, shins .15 each, every other region .07.

### 2.4 Routing algorithm, normal body (`InjuryDamageRouting.route`, `InjuryDamageRouting.java:222-271`)
Input: accepted damage `D`, shares (must sum to 1 +- 1e-6), `spillToTorso` (true for all ordinary hits).
1. For each share region: `requested = D * share`.
   - Limb ("extremity"): `available = missing ? 0 : integrity * cap`. Head/torso: `available = requested` (uncapped).
   - `applied = min(requested, available)`; `tissue[r] = applied` if > 0.
   - `impact[r] = requested` if applied > 0 OR (requested > 0 and r is broken). Missing regions get no impact.
     (`impact` is the force used for sever/crush rolls; `tissue` is integrity loss.)
2. `remaining = D - sum(tissue)`.
3. Falls only (shares are exactly {L shin, R shin}, `:113-116`): each shin then absorbs `min(remaining, room left)`,
   added to both tissue and impact (so one shin's overflow goes to the other shin).
4. Falls only: thigh stage (`:123-143`): with `present` = attached thighs, each present thigh gets
   `impact += remaining/present`; tissue `applied = min(remaining, totalRoom)` split in proportion to each
   thigh's room; `remaining -= applied`.
5. `remaining > 1e-9` -> added to torso tissue (uncapped). Head and arms never receive fall overflow (normal body).
- Consequences: a contact hit on a limb drains that limb to 0, the excess goes to the **torso** (not the next segment).
  A hit on a missing limb is impossible via contact (missing parts are excluded from ray tests, 3.4); if a share
  targets a missing limb anyway its whole share spills to the torso. Distributed damage on a missing limb also spills
  to the torso.
- Integrity update: `integrity[r] = max(0, integrity[r] - tissue[r]/cap[r])`, one revision per hit
  (`BodyState.java:227-239`).
- Power hooks that pre-empt shares (Viltrumite brace, Hellflame self-burn) route with `spillToTorso=false`
  (overflow returns to the same recipients only) (`InjuryService.java:127-137`) - out of scope.

---------------------------------------------------------------------------------------------------

## 3. Hit localization

### 3.1 When a contact is computed (`InjuryHitScope.java:356-399`)
Only if the frame is `supported` and profile == CONTACT. Priority:
1. Grip-rip scope (power) - skip.
2. Explicit server ray (API `hurtWithContact`/strike swing) -> ray test.
3. Projectile (tag `is_projectile` with a direct entity):
   - If `Projectile.onHit` was captured (`mixin/ProjectileInjuryContactMixin.java:15`, `InjuryHitScope.java:281-293`):
     ray from `hitLocation - 2*dir` to `hitLocation + 2*dir`, `dir` = normalized velocity at impact (falls back to
     `position - oldPosition`). Strategy "PROJECTILE_TRACE captured server impact".
   - Else `InjuryProjectileTrace.resolve` (`InjuryProjectileTrace.java:11-29`): segment oldPosition->position, then
     position->position+velocity; rejected if either step or velocity length > 128 blocks.
4. Direct living attacker:
   - Player: ray from attacker eye along look vector, length 8 blocks ("SERVER_RAY player melee").
     If the held weapon has a *registered code profile* with a default swing, a swing ray (3.5) is used instead.
   - Mob: simulated swing (`MobSwing.java`, 16 samples along a style-specific arc from a shoulder point; styles
     REACH/SWIPE/CHOP/LUNGE/SMASH/BITE chosen by mob type), else `meleeEstimate`: ray from attacker bbox centre to the
     target's local axis at height `clamp(attackerLocalY, 0.1*H, 0.92*H)` (`PlayerAnatomy.java:436-443`).
- **No height-band fallback exists.** If no contact: CONTACT -> torso (`InjuryService.java:160-161`, `:336-339`);
  struckRegion for armor = null; HEAD profile -> struck = head.

### 3.2 Frame selection (`PlayerAnatomy.frame`, `PlayerAnatomy.java:41-130`)
Axes: `up` = gravity up, `forward` = body-yaw view vector (horizontal), `right = forward x up`. Local coords:
x = right, y = up from root (feet), z = forward.
- Knocked out: prone/get-up frame (rotated by `(1-recovery)*90deg`) (out of scope; `:167-182`).
- Flight/spider/dodge animated frames: power-specific; tagged animated poses -> `supported=false` (torso fallback).
- `Pose.SWIMMING` (also used for injury crawl): swimming frame: root = bbox centre - look*0.9*scale, `up` axis = look
  direction (body lies along the look), H=1.8*scale (`:231-242`).
- Both thighs missing: neutral volumes with root lowered by 0.75*scale (`:116-119`).
- STANDING or CROUCHING, not a passenger, and (crouching OR head yaw relative to body != 0 OR pitch != 0):
  **posed skeleton** frame (3.4). Root offset `(0.9375*0.001 - (crouch ? 0.125 : 0)) * scale` along up (`:146-160`).
- Otherwise (STANDING, head aligned): **neutral volumes** (3.3), H = bbHeight, W = bbWidth.
- Any other pose (sleeping, elytra FALL_FLYING, etc.) -> `supported = false` -> torso fallback.

### 3.3 Neutral volumes (`PlayerAnatomy.java:279-303`)
Model pixels, X = right (negative = player's left), Y = up from feet, Z = forward. Pixel size:
`px = 0.9375/16 * W/0.6`, `py = 0.9375/16 * H/1.8` -> 0.05859375 block for a standard 0.6x1.8 player
(model is 32 px = 1.875 blocks tall).

| region | x min..max | y min..max | z min..max |
|---|---|---|---|
| HEAD | -4..4 | 24..32 | -4..4 |
| TORSO | -4..4 | 12..24 | -2..2 |
| L upper arm | -8..-4 | 18..24 | -2..2 |
| L forearm | -8..-4 | 12..18 | -2..2 |
| R upper arm | 4..8 | 18..24 | -2..2 |
| R forearm | 4..8 | 12..18 | -2..2 |
| L thigh | -3.9..0.1 | 6..12 | -2..2 |
| L shin | -3.9..0.1 | 0..6 | -2..2 |
| R thigh | -0.1..3.9 | 6..12 | -2..2 |
| R shin | -0.1..3.9 | 0..6 | -2..2 |

(Legs overlap by 0.2 px at the midline; arms are the 4-px "wide" model.)

### 3.4 Posed skeleton (crouch / head look) (`AnatomyPartPose.java:48-74`)
Minecraft model space: y increases DOWNWARD from the neck pivot plane; conversion to local:
`local = (-mx*px, (24 - my)*py, -mz*px)` (`PlayerAnatomy.java:331-334`). Model +x is the player's right-hand side
after the negation (right arm pivot is at model x = -5). Each part = pivot (x,y,z), rotation (pitch, yaw, roll) applied as
`Rz(roll)*Ry(yaw)*Rx(pitch)` (X first), and a box in part space. `drop = crouch ? 3.2 : 0`.

| part | pivot (x,y,z) | rotation | box (part space) |
|---|---|---|---|
| HEAD | (0, crouch?4.2:0, 0) | pitch=headPitch, yaw=headYaw (rad) | (-4,-8,-4)..(4,0,4) |
| TORSO | (0, drop, 0) | pitch = crouch?0.5:0 | (-4,0,-2)..(4,12,2) |
| R upper arm | (-5, 2+drop, 0) | pitch=(crouch?.4:0)+bobP, roll=bobR | (-3,-2,-2)..(1,4,2) |
| R forearm | same pivot | same | (-3,4,-2)..(1,10,2) |
| L upper arm | (5, 2+drop, 0) | mirrored bob | (-1,-2,-2)..(3,4,2) |
| L forearm | same pivot | same | (-1,4,-2)..(3,10,2) |
| R thigh | (-1.9, 12, crouch?4:0) | yaw=roll=+0.005 | (-2,0,-2)..(2,6,2) |
| R shin | same | same | (-2,6,-2)..(2,12,2) |
| L thigh | (1.9, 12, crouch?4:0) | yaw=roll=-0.005 | (-2,0,-2)..(2,6,2) |
| L shin | same | same | (-2,6,-2)..(2,12,2) |

- Idle arm bob (`age` = tickCount): `d = +1` right, `-1` left; `bobRoll = d*(cos(age*0.09)*0.05 + 0.05)`,
  `bobPitch = d*sin(age*0.067)*0.05`.
- Head yaw input = `wrapDegrees(yHeadRot - yBodyRot)` clamped to |180|, pitch |90| (`PlayerAnatomy.java:120`,
  `AnatomyPartPose.java:32-34`). Held-item and walk-cycle animations are NOT modelled.

### 3.5 Ray test (`PlayerAnatomy.java:381-419`)
- Endpoints transformed to local (or part) space; each present region's box tested with slab clip; an origin inside a box
  hits at t=0. **Missing regions are skipped** (cannot be hit or occlude).
- Nearest wins: neutral = by local distance from the start point; posed = by world distance from start.
  Ties: strict `<` in enum order, so the earlier ordinal (HEAD first) wins.
- API strike swing rays (`InjuryHitScope.java:232-273`): aim point = centre of an aimed region, or target root +
  `bbHeight * h` with h = 0.9 OVERHEAD, 0.72 RISING, else 0.62 (overridable). `s = max(1, bbH/1.8)`;
  THRUST: aim-2s*fwd -> aim+s*fwd; OVERHEAD: aim+1.2s*up-1.2s*fwd -> aim-0.8s*up+0.8s*fwd; RISING mirrored vertically;
  FROM_LEFT: aim-1.6s*right-0.4s*fwd -> aim+1.2s*right; FROM_RIGHT mirrored.

---------------------------------------------------------------------------------------------------

## 4. Armor coverage (`ArmorCoveragePolicy.java`)

**Scope:** armor coverage only reduces the *wound fraction* used for severity, bleeding, fracture and concussion
(`BodyState.java:258-261`). It does NOT reduce integrity loss (vanilla armor already did), sever/crush rolls, or the
vanilla mirror (`ArmorCoveragePolicy.java:29`).

- Snapshot taken at hit start for **one region only**: the contacted region, or HEAD for the HEAD profile
  (`InjuryHitScope.java:400-408`). Non-contact profiles (fall, fire, explosion, torso fallback) get no coverage.
  Damage tagged `bypasses_armor` -> no coverage (`:89`).
- A slot counts if the stack is non-empty, not broken (damage >= max), and has a positive `armor` attribute modifier
  (`:173-180`).
- Slot -> region coverage (`:66-77`), no stacking across pieces:

| region | slot | coverage c |
|---|---|---|
| HEAD | helmet | 1.0 |
| TORSO | chest | 1.0 |
| upper arms | chest | 0.70 |
| forearms/hands | (none) | 0 |
| thighs | legs | 1.0 |
| shins/feet | boots | 0.70 |

- `cutFactor = 1 - 0.55c`, `bluntFactor = 1 - 0.35c` -> sharp keeps 45% (c=1) .. 61.5% (c=0.7); blunt keeps 65% ..
  75.5%; uncovered = 100%. `fraction = raw * (sharp ? cut : blunt ? blunt : 1)` (`:55-57`).
- Item tags `goudatry:injury_armor/{full_body, head, torso, upper_arms, forearms, thighs, shins}` on any worn, unbroken
  piece give FULL protection (cut .45, blunt .65) for that region (`:31-39`, `:124-133`). No tag JSON ships in data
  (datapack hook only).
- Bleed gate: `bleeds(raw) = raw > 0 && (!covered || raw*cutFactor >= 0.10)` (`:59-62`).
- Full-body suits (mod items) give FULL protection to every region (head only with helmet closed); a power suit adds a
  0..1 coverage combined by `min` of factors (out of scope).

---------------------------------------------------------------------------------------------------

## 5. Falls

### 5.1 Ordinary feet-first fall
Profile LOWER_LEGS (tag `is_fall`), impact BLUNT. Routing exactly as 2.4 steps 1-5:
shins 50/50 -> other shin's room -> thighs (impact split evenly over present thighs, tissue by room) -> torso.
Head and arms untouched. No armor coverage. Example (M=20, healthy, D=40): shins take 13+13, 14 left; thighs impact 7
each, tissue 7+7; torso 0. D=70: shins 26, thighs 32, torso 12.

- Blunt fracture/crush follows (7.1 and SeverPolicy). Each leg section a fall finishes gets its own crush roll; a
  crushed thigh takes its shin; crushed sections "soak" force equal to their capacity (+ attached downstream) back out
  of arms, then head, then torso (`InjuryService.java:439-466`, `:556-580`). (Amputation - out of scope.)
- `hot_floor` (magma) also uses LOWER_LEGS but its impact kind is OTHER and its mark is BURN.

### 5.2 Oriented "Big Air" landings (movement feature; `InjuryLanding.java`)
Only when a Big Air landing attitude exists and the body is not feet-first (`up.y >= 0.5` with only legs touching =
feet-first) (`:31-38`, `:58-62`). Contact set = present parts whose world-box minY is within 0.3 blocks of the lowest
(`:26`, `:41-55`). Stages: contact set, then graph neighbours outward (torso does not propagate to arms), then upper
arms, then forearms (`:69-93`). Each stage: force split by coefficient among present parts as impact; limbs take up to
their room, head/torso unlimited; leftover in a stage fills other parts of that stage, then the next stage; final
leftover -> torso (`InjuryDamageRouting.java:305-345`).

---------------------------------------------------------------------------------------------------

## 6. Healing

### 6.1 Heal events (vanilla food regen, potions, mod `heal()`) - `InjuryService.java:209-225`, `BodyState.java:164-175`
- Every `LivingHealEvent` of `a` HP adds `a/M` integrity to **every present region** (not split; each region +a/M,
  clamped to 1). Missing regions are unchanged. Wounds shrink proportionally (6.4).
- Vanilla food regen therefore only runs while the mirror is below max, i.e. while vitals < 1, and heals the whole body.
  Vanilla food rules apply unchanged (food >= 18 slow regen; saturated fast regen; vanilla exhaustion).

### 6.2 Passive limb repair when vitals are full - `NaturalHealingRates.java:22-36`, `BodyState.java:299-322`
- Gate (`passiveTissueRepair`): game rule naturalRegeneration on AND food level >= 18 AND vital >= 1 AND not in a medical
  pod.
- Each medical second, `multiplier` iterations of `medicalSecond(repair)`: every present region with integrity < 1
  gains +0.004 (250 s from 0 to full). Multiplier: 1 normal; Flash 4, Kryptonian 2, Spider 2 (`:10-19`).
- Hunger cost: `exhaustion += 6 * restoredPoints` where points = sum over regions of delta-integrity * cap
  (`NaturalHealingRates.java:39-48`, `InjuryService.java:870-875`).
- Wound clocks (bleed/recovery/severity decay, 6.3) always advance each medical second even when the gate is closed
  (`repairTissue=false` path).
- Regeneration effect: if vitals full and any region < 1, `heal(1)` every `max(1, 50 >> amplifier)` ticks
  (`InjuryService.java:816-821`), which via 6.1 heals every region by 1/M.

### 6.3 Per-second wound update (`WoundState.second`, `WoundState.java:102-109`)
- `recoverySeconds -= 1`, `bleedSeconds -= 1` (floors 0).
- Severity decays only if the region has no trauma marks: -0.01/s if bandaged, else -0.002/s. With marks, severity only
  drops through tissue repair (6.4).
- `fractured` stays while `recoverySeconds > 0` OR structural (`broken && integrity < 0.60`).
- `concussed` stays while `recoverySeconds > 0`. `bandaged` stays while severity > 0. `splinted` stays while
  structural or recovery > 0. `open` stays while severity > 0. When bleeding ends, marks stop bleeding.

### 6.4 Tissue repair shrinks wounds (`WoundState.healTissue`, `WoundState.java:112-120`)
- `k = (1 - after)/(1 - before)`; severity and every mark's severity are multiplied by `k`.
- If the region reaches full integrity (k ~ 0): wound reset to healthy (fracture/bleeding/bandage/splint cleared), except a
  concussion and its recovery timer are kept.

### 6.5 Other heal APIs (for completeness)
- Power budget heal (`BodyState.java:178-205`): spend B HP of points: head/torso first (lower integrity first within
  group), then limbs most-damaged first.
- Totem: `healVitalsTo(ratio)` raises head and torso to at least `ratio` (`:156-162`).

---------------------------------------------------------------------------------------------------

## 7. Wounds: fractures, concussion, bleeding, blood volume

### 7.1 Per-region outcome of an accepted hit (`BodyState.injure`, `BodyState.java:251-278`)
For each region r with tissue damage `t > 0` (overflow regions included):
- `raw = t / cap[r]`; `f = armor.fraction(raw, sharp, blunt)` (section 4; uncovered = raw).
- `heat` = lesion kind is BURN. `sharp` = impact kind SHARP; `blunt` = BLUNT (section 12).
- `exhausted` = this hit took a previously >0 limb to exactly 0 (it is now broken).
- **Fracture** = `exhausted` OR (`blunt && !heat && f >= 0.32 && r != TORSO`). (Head CAN fracture; torso never.)
- **Concussion** = `blunt && !heat && r == HEAD && f >= 0.20`.
- `directCut` = (sharp OR lesion kind PUNCTURE) AND (lesion struck region is null or == r) - overflow into the torso
  from a limb cut is not a cut.
- `markSeverity = min(0.78, f * (heat ? 0.95 : sharp ? 1.2 : 0.9))`.
- `tearing` = lesion kind BLAST AND markSeverity >= 0.26 AND `bleeds(raw)`.
- **Bleeding** = (`directCut && bleeds(raw)`) OR `tearing`.
- Wound update (`WoundState.injured`, `WoundState.java:76-98`), with `cut = directCut || tearing`:
  - `severity = min(1, severity + min(0.55, f * (cut ? 0.8 : 0.45)))`, then raised to the max mark severity.
  - if bleeding: `bleedSeconds = max(old, min(90, 12 + floor(f*70)))`.
  - if fracture: `recoverySeconds = max(old, 120)`; else if concussion: `max(old, 30)`.
  - `bandaged` cleared if this hit bleeds; `splinted` cleared if this hit fractures; `open |= cut`.
  - marks merge if same kind/face within 72 units (u,v) else append (max 5; weakest replaced)
    (`InjuryTrauma.java:74-93`).

### 7.2 Fractures
- Trigger: 7.1. Duration: 120 recovery seconds (`WoundState.java:81`), ticking 1 per medical second x healing
  multiplier. A splint caps remaining recovery to 40 s (`WoundState.java:186-189`).
- A broken limb (integrity 0) stays `fractured` until integrity >= 0.60 regardless of the timer (structural).
- Effects: movement/jump/attack-speed penalties and hand/leg gating (section 8).

### 7.3 Concussion
- Trigger: blunt, non-heat, head, armor-adjusted `f >= 0.20`.
- On the transition from not-concussed to concussed: knockout for 160 ticks (8 s) (`InjuryService.java:498-500`,
  `InjuryVitals.java:36`). Knockout = all voluntary actions locked, prone pose (knockout system - out of scope). A
  concussion while already concussed does not re-knock-out; knockout while already out only extends a combat knockdown.
- Duration: recoverySeconds >= 30 (shares the field with fractures; a head fracture makes it 120).
- Impairment while concussed: leg +0.08, arm +0.06 (section 8).

### 7.4 Ordinary bleeding (HP drain)
- Per region while `bleedSeconds > 0` and not bandaged: `rate = 0.02 + 0.12 * s` HP/s where `s` = max severity of the
  region's bleeding marks (or wound severity if none) (`WoundState.java:55-60`). Sum over regions capped at 0.25 HP/s
  (`BodyState.java:355-359`; effective version skips suit-compressed regions, `futureflash/FutureFlashMedicalService.java:147-161`).
- Each medical second: head and torso integrity each lowered by
  `min(loss/M, max(0, vital - 1/M))` -> **ordinary bleeding is never fatal by itself** (stops at vital = 1/M, i.e.
  mirror 1 HP) (`InjuryService.java:846-852`). Not applied to invulnerable (creative) players.
- Stops when `bleedSeconds` reaches 0 (max 90 s from a hit) or on bandage.
- Dependency: untreated stumps bleed 0.7 HP/s per sever assembly (cap 2.0) and CAN kill (`InjuryService.java:853-857`)
  (amputation - out of scope).

### 7.5 Blood volume (`BloodService.java`, `BloodState.java`)
- `volume` 0..1 (1 = full), synced to everyone, quantized to 1/400 (`BloodService.java:53`).
- Thresholds: WOOZY 0.55, FAINT 0.40, SHOCK 0.20 (`:36`). Creative/spectator: held at full, no penalties (`:125-129`).
- Each blood second, in order (`:121-193`):
  1. Parts newly missing since last second: subtract part share (head .08, torso .3, upper arm .05, forearm .035,
     thigh .09, shin .05) (`:108-117`). (Amputation dependency.)
  2. Each open artery: keeps the wound bleeding >= 6 s and subtracts neck .025 / upper arm .012 / thigh .018 /
     torso .015 per second (`:39`, `:143-154`). Closes when bandaged, in a powered pod, region missing, or wound
     severity <= 0.
  3. `bleeding = ordinaryRate + stumpRate` (HP/s, after suit compression); `volume -= bleeding / max(1,M) * 0.6`
     (`:41`, `:157-159`). Internal bleeding (separate system) subtracts its own rate.
  4. Refill only when `bleeding <= 0` and no open artery: +0.04/s in a pod; else food >= 18: +0.006/s; food > 6:
     +0.004/s; else +0.0012/s; capped at full. Costs `exhaustion += gained * 20` (not in pod) (`:165-174`).
  5. Faint: if `volume < 0.40`, game time >= `faintReady`, and not already incapacitated: knockout for
     `100 + round((0.40 - volume) * 500)` ticks; next faint allowed after 600 ticks; chat "You pass out from blood loss."
     (`:178-184`).
  6. Shock: if `volume < 0.20` and not invulnerable: head and torso each lose `0.015 + (0.20 - volume) * 0.08`
     integrity per second (CAN be fatal) (`:185-190`).
  7. Penalties (`:196-200`): `low = max(0, 0.72 - volume)`; movement speed `-min(0.35, 0.7*low)`; attack damage
     `-min(0.40, 0.8*low)`.
- Arteries (open on a cut) (`:60-95`): on Post, if impact SHARP or the direct entity is an arrow, with a resolved contact
  on a present region: `sev = event.getInflictedDamage() / cap`; chance: head (neck: site v > 150 and not top face)
  `(sev-0.25)*1.6`; upper arm `(sev-0.35)*1.1`; thigh `(sev-0.30)*1.4`; torso `(sev-0.45)*0.8`; others 0. On open:
  wound kept bleeding >= 8 s, chat warning. (See 13.3 ambiguity.)
- Respawn/reset: volume 1, no arteries.

---------------------------------------------------------------------------------------------------

## 8. Penalties and gating (`InjuryService.applyImpairment`, `InjuryService.java:944-1008`)

Recomputed every server tick and on every commit. Accumulators `leg`, `jump`, `arm`:
- For each region:
  - **Broken limb** (bit set): `weakness = 1 - support`; legs: `leg += 0.22*weakness`, `jump += 0.32*weakness`;
    arms: `arm += 0.25*weakness`. Nothing else for that region (`:957-964`).
    `support = missing ? 0 : !broken ? 1 : clamp(max(integrity/0.60, splinted ? 0.40 : 0), 0, 1)`
    (`LimbFunction.java:14-20`).
  - Otherwise: `pain = max over marks of (BRUISE ? 0.04 : 0.16) * markSeverity`, times `(1 - integrity)`;
    legs add pain to `leg` and `jump`, arms to `arm` (head/torso marks: none).
  - Leg region: `+0.15` if missing (`+0.02` with prosthetic), else if fractured `+0.10` (`+0.035` if splinted/braced).
    Arm region: missing `+0.15` (`0.02`), fractured `+0.07` (`+0.025` splinted). (Leg missing/fracture add to `leg`
    only, not `jump`.)
- Concussed head: `leg += 0.08`, `arm += 0.06`.
- Other systems add here (embedded objects, dislocated joints, frostbite) - out of scope.
- **Leg availability**: a leg is unavailable if its thigh or shin is *disabled* (broken with support < 0.25), or its thigh
  is missing without prosthetic (`:1088-1099`). A missing shin alone does not make the leg unavailable.
- Final modifiers (`:1002-1007`):
  - MOVEMENT_SPEED: 2 legs unavailable `-0.75`; 1 leg `-0.36`; else `-min(0.30, leg)`.
  - JUMP_STRENGTH: `-0.95` / `-0.50` / `-min(0.45, jump)`.
  - ATTACK_SPEED: `-min(0.30, arm)`. BLOCK_BREAK_SPEED (mining): `-min(0.30, arm)`.
  - ATTACK_DAMAGE is only reduced by blood loss (7.5).
- Both legs unavailable: sprinting forced off every tick (`:822-824`).
- Forced crawl (`mixin/PlayerInjuryCrawlMixin.java:15-25`, `InjuryService.java:1101-1104`): desired pose STANDING/CROUCHING,
  on ground, not in water/flying/passenger/knocked-out, and (at least one leg disabled by a break) AND both legs
  unavailable -> pose SWIMMING (crawl).
- **Hands** (`InjuryService.java:1062-1086`): hand -> side via the player's main arm (main hand = main arm side).
  `handUnavailable` = forearm missing (no prosthetic) OR upper arm disabled OR forearm disabled.
  - Cancels for that hand: right-click item, right-click block, entity interact (both events) (`:1105-1120`).
  - Main hand unavailable: cancels attack-entity and left-click-block (mining) (`:1121-1128`).
  - Using an item with an unavailable hand: `stopUsingItem` every tick (`:825`).
  - A splinted broken limb has support >= 0.40 > 0.25, so splinting restores use.
- Treatment needs at least one available hand (`:681-682`).

---------------------------------------------------------------------------------------------------

## 9. HUD (client)

### 9.1 Body silhouette panel (`client/BodyStatusHud.java`)
- Registered above vanilla PLAYER_HEALTH; vanilla hearts layer is cancelled whenever the BODY attachment is synced
  (`:65-74`). Hidden with hideGui or spectator.
- Panel 68x94 GUI px, bg `0xD9151B23`, 1-px top line `0xFF708491`, title "BODY" at (4,2) `0xFFE3EAF0`.
  Text "VITAL %.0f%%" (vital ratio x100) centred at y=83 (`:127-134`). Position/scale/corner from client prefs
  (default bottom-left, scale 1). Optional 3D player preview replaces the diagram.
- Region rects (x, y, w, h) in panel px, **front-facing (screen-left = player's right)** (`:43-50`):
  head (27,12,14,10); torso (24,24,20,24); L upper arm (43,25,7,13); L forearm (46,39,7,13); R upper arm (18,25,7,13);
  R forearm (15,39,7,13); L thigh (35,49,8,15); L shin (35,65,8,16); R thigh (25,49,8,15); R shin (25,65,8,16).
  Each drawn with a 1-px `0xFF10151A` border.
- Fill colour by integrity (`:153-158`): missing `0xFF363B42`; `> 0.75` `0xFF55C99B` green; `> 0.50` `0xFFE5D36B`
  yellow; `> 0.25` `0xFFF49A54` orange; else `0xFFE45660` red.
- Glyph (`:171-186`): `!` in `0xFF9D0819` if (bleedSeconds > 0 OR missing) AND not bandaged; else `x` if fractured
  (`0xFFBCD3EE` if splinted, `0xFFFFFFFF` otherwise).
- Auto-hide (pref, default OFF): when on, shown while any region is missing / integrity < 0.999 / wound active
  (severity>0, bleeding, fractured or concussed), or for 100 ticks after the last health or body-revision change
  (`client/BodyHudVisibilityState.java:9-37`).
- H-key screen (`client/InjuryScreen.java:45-66`): per-region label, condition text (missing/stabilized/concussion/
  splinted/fracture/"Bleeding Ns"/bandaged/wound), bar coloured `> 0.65` green, `> 0.30` yellow, else red, and
  "%.1f / %.1f" points; plus lastHit and epoch/revision.

### 9.2 Blood vial (`client/InjuryFeedbackClient.java:166-198`)
- Hidden in creative/spectator/hideGui, and when the smoothed volume > 0.995 and no artery is open.
- Position: x = guiWidth/2 + 91 + 26 (right of hotbar), bottom = guiHeight - 3, 6 wide x 18 tall, with a glass frame
  and a dark cap.
- Shown value smoothed per frame: `shown += (volume - shown) * 0.1`; fill height `round(shown * 18)`.
- Colours: dark `0xFF6E0A0A`, highlight `0xFFB01818`; artery open -> flashes toward `0xFFFF2A2A`/`0xFFFF6A5A` with
  `0.5+0.5*sin(t*0.6)`; below FAINT the dark colour pulses toward `0xFF2A0404`.
- Tick marks at WOOZY (0.55) and FAINT (0.40) heights.
- Related screen feedback (cosmetic, `:84-118`): red heartbeat vignette from bleeding/low vitals
  (`low = clamp((0.6 - vital)/0.45)`), grey drain below vital 0.32 or blood 0.6, view sway below blood 0.55
  (`clamp((0.55 - blood)/0.3)`), black-out while knocked out.

---------------------------------------------------------------------------------------------------

## 10. Commands (`InjuryService.java:1139-1167`, `:1323-1356`)
- `/injury diagnostics` (self, no permission) or `/injury diagnostics <player>` (op level 2). Output lines:
  1. `SERVER body <epoch> rev <revision> | <lastHit>`
  2. (if regrowing) `Regrowth: <label> <pct>% token=<token> rate=<r>/s`
  3. Per region: `"%s: %.2f / %.2f (%.1f%%) | wound %.0f%% bleed %ds%s%s%s"` = label, points, capacity, integrity%,
     severity%, bleedSeconds, then `" fracture"`, `" concussion"`, `" MISSING token=<id>"` as applicable.
  - `lastHit` context (`InjuryService.java:351-374`): `hit=<first 8 of hit UUID|unscoped> source=<damage id>
    pose=<frame pose> strategy=<PROFILE + contact strategy or fallback, + " vital-mirror=%.2f"> amount=%.2f
    impact=<KIND>` plus ` cover=<REGION>:%.2f` per covered region, truncated to 256 chars.
- `/injury reset [player]` (op level 2): new healthy body (new epoch), regrowth cleared, woken, joints/blood/internal/
  frostbite reset, impairment and mirror refreshed. Message: `Body health reset; vital health mirror restored.`
- Also `/injury medical` (opens treatment menu), `/injury behead|sever ...` (op test tools, out of scope).

---------------------------------------------------------------------------------------------------

## 11. Bandage and splint

- Items `goudatry:bandage`, `goudatry:splint`, stack size 16 (`block/GoudaTryBlocks.java:645-650`).
- Recipes (shapeless): bandage = paper + string -> 2; splint = stick + stick + string -> 1
  (`resources/data/goudatry/recipe/{bandage,splint}.json`).
- **No use time**: right-click (use) applies instantly server-side to the user's own most urgent region
  (`MedicalSupplyItem.java:19-23`, `InjuryService.java:614-628`); right-clicking another player opens the medical menu
  instead (`MedicalSupplyItem.java:25-30`). Per-item cooldown 20 ticks; consumes 1 unless creative (`:691-692`).
- Target choice (`BodyState.treatmentTarget`, `BodyState.java:369-378`): highest score, ties -> lowest ordinal.
  - Bandage: eligible if `canDress` = not bandaged AND (bleedSeconds > 0 OR (severity > 0 AND (open OR no marks OR
    any BURN mark))) (`WoundState.java:62-65`). Score = 100 for a missing stump, else `bleedSeconds + severity`.
  - Splint: eligible if present, not splinted, and (broken OR fractured) (`BodyState.java:491-494`). Score = 1 + severity.
  - None: "No wound needs a bandage." / "No unsplinted fracture."; success: "Bandaged <label>." / "Splinted <label>."
- Bandage effect (`WoundState.java:129-132`): bleedSeconds = 0, bandaged = true, marks stop bleeding; bandaged severity
  decays 0.01/s (vs 0.002) when there are no marks; closes an open artery next blood second. On a stump it dresses every
  region sharing that sever id (stops stump bleeding). A later bleeding hit removes the bandage.
- Splint effect (`WoundState.java:186-189`): splinted = true, fractured kept, remaining recovery capped at 40 s; a broken
  limb's support becomes >= 0.40 (usable). A later fracturing hit removes the splint.
- Treating others (menu): consent SELF_ONLY / TEAM / NEARBY; distance <= 3.5 blocks (12.25 sq), line of sight, same
  level, both alive (`MedicalTreatmentPolicy.java:29-36`); operator must not be knocked out and needs a usable hand;
  supply taken from the first matching inventory slot.

---------------------------------------------------------------------------------------------------

## 12. Damage-kind classification

### 12.1 Impact kind (drives sharp/blunt) - `InjuryDamageRules.impact`, `InjuryDamageRules.java:12-21`
In order:
1. Systemic id (2.2 list) OR tag `is_fire` OR `minecraft:lightning_bolt` -> OTHER.
2. `minecraft:arrow`, `minecraft:trident`, `minecraft:sting` -> SHARP.
3. Melee ids `minecraft:player_attack`, `mob_attack`, `mob_attack_no_aggro` -> SHARP if the attacker's held weapon is
   SHARP, else BLUNT.
4. Tag `is_explosion`, or profile LOWER_LEGS (falls) or HEAD (anvils/blocks/fly-into-wall/stalagmite) -> BLUNT.
5. Else UNKNOWN (unknown beams/projectiles: neither sharp nor blunt -> no fracture/cut).
Refinements in `InjuryHitScope.java:345-355`:
- Weapon = `InjuryWeapons.impact(stack)` of the direct living entity's main hand (or the strike's striker hand):
  registered code profile first; then tags `goudatry:injury/heated` -> CUTTING_HEAT, `goudatry:injury/blunt` -> BLUNT,
  `goudatry:injury/sharp` or `minecraft:swords` or `minecraft:axes` -> SHARP; else none (`api/injury/InjuryWeapons.java:60-68`).
  Shipped tags: sharp = trident, `#c:tools/spear`; blunt = mace, `#c:tools/mace`; heated = empty.
- Melee with a non-sharp weapon kind -> that kind (e.g. mace BLUNT, heated CUTTING_HEAT). Empty hand -> BLUNT.
- A declared API strike/contact impact (not UNKNOWN) overrides, unless a ray was supplied and the profile is not CONTACT
  (`InjuryDamageRules.java:32-36`).

### 12.2 Wound mark kind (`InjuryService.injuryTrauma`, `InjuryService.java:586-611`)
- Heat source (tag `is_fire` or `hot_floor`) or impact HEAT / CUTTING_HEAT -> BURN.
- Tag `is_explosion` -> BLAST.
- id `minecraft:arrow|trident|sting` or ending `:spear` / `:thrown_spear` -> PUNCTURE.
- Else impact SHARP -> SLASH; BLUNT -> BRUISE; otherwise no mark.
- Struck region = contact region; else torso for CONTACT/TORSO profiles, head for HEAD; null for DISTRIBUTED and
  LOWER_LEGS. With a struck region only that region gets a mark (overflow regions get none); with null, every damaged
  region gets a mark at a seeded fallback site (`InjuryTrauma.java:58-72`, `InjuryService.java:603-610`).
- Effects of kinds in 7.1: SHARP (and PUNCTURE marks) cut and bleed; BLUNT fractures/concussions; BURN (heat) never
  fractures/concusses and does not bleed (CUTTING_HEAT is not "sharp" for bleeding); BLAST bleeds by tearing when mark
  severity >= 0.26; OTHER/UNKNOWN only lose integrity (plus a bruise-free, mark-free wound severity bump
  `min(0.55, f*0.45)`).

---------------------------------------------------------------------------------------------------

## 13. Ambiguities, doc/code differences, and dependencies (code wins)

1. **Fall overflow**: docs say a fall shifts overflow "to the other leg before the torso"
   (`DAMAGE_AND_INJURY_SYSTEM_PLAN.md:248`, `:261`). Code adds a thigh stage between legs and torso
   (`InjuryDamageRouting.java:268`).
2. **Blood penalties start**: `BloodService` Javadoc says "below WOOZY you're slower and weaker"; code penalises from
   volume < 0.72 (`BloodService.java:197`). WOOZY (0.55) only drives the client view sway and the vial tick.
3. **Artery severity source** (`BloodService.java:71`) uses `event.getInflictedDamage()`. `routeFinalDamage` rewrites
   the container's damage to the vital-mirror delta right after absorption, so for limb-only hits the captured inflicted
   damage is probably 0 (arteries in upper arms/thighs would then rarely open). Not verified against NeoForge's capture
   order; a Rust port should decide explicitly (recommended: routed regional tissue damage for the struck region).
4. **Head fracture/splint**: fracture excludes only TORSO, so the head can be `fractured` (blunt f >= 0.32) and
   `canSplint` has no limb check - a head "fracture" is splintable. Probably unintended.
5. **Full heal ends fractures**: reaching integrity 1.0 resets the wound (`WoundState.java:115-116`), clearing
   `fractured` even with recovery time left. So a vanilla heal that restores the region also ends the fracture.
6. Plan doc mentions a ">20 blunt threshold" (`DAMAGE_AND_INJURY_SYSTEM_PLAN.md:543`, `:555`); no such constant exists.
   Fracture is purely the 0.32 armor-adjusted capacity fraction (or the limb hitting 0).
7. `Profile.NONE` is unreachable from `profile()`; the Post handler's NONE branches are dead code.
8. Share map iteration order for falls is `Map.of` (unspecified) but cannot change results (only one shin can have room).
9. Armor coverage applies to one region only; DISTRIBUTED/fall/fire overflow regions never get coverage even if armored.
10. `heal()` adds `a/M` to every region (not `a` split across regions), so vanilla healing is ~7x more generous to the
    body in points than the HP amount suggests; this is intentional ("Vanilla/mod healing restores attached tissue").
11. Natural limb repair costs `6 x points` exhaustion, but vanilla heals while vitals < 1 cost only vanilla's own
    exhaustion for the HP mirror amount.
12. Clocks: medical seconds use `server.getTickCount() % 20`; blood seconds use `level.getGameTime() % 20` - two
    independent phases.

Phase-1 rules that depend on excluded systems (implement as stubs/hooks):
- Sever/crush rolls run inside the Post commit using `impact` damage (`SeverPolicy.java`: sharp severs a limb left
  <= 20% with impact >= 30% of reference health (15% cutting heat), chance `min(0.9, 0.15 + 0.55*fraction)`;
  blunt crushes only a finished limb with force >= 100% capacity (50% if already at 0), chance 0.15..0.6). Severing
  sets integrity 0, wound `sever()` (severity 1, bleed 120 s), missing flag on the region and its downstream.
- Stump bleeding (0.7 HP/s per assembly, cap 2.0, lethal) and blood dumped per lost part.
- Beheading roll on head contact (`BeheadingPolicy`), knockout (concussion 160 ticks, faint), regrowth advancing in the
  same medical second, medical pod (stops natural repair, heals 1/15 per second), embedded objects/joints/frostbite
  adding to impairment, Future Flash compression/brace/prosthetic modifiers, and the whole-body (Greed) life rule.
