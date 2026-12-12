# GoudaTry injury system: Phase 2 "amputation" rules spec (from Java source)

Source tree: `src/main/java/com/gouda/goudatry/injury/` (paths below are relative to it unless prefixed
`client/`, `mixin/`, `network/`, `block/`, `boss/`, or a resource path). Snapshot: branch `standalone`, HEAD
`505f9f3` (2026-12-11). Code wins over docs; contradictions and suspected bugs are in section 12.
Conventions (HP, integrity, "medical second", "blood second", M = max health) are those of `JAVA_PHASE1_SPEC.md`;
nothing from Phase 1 is repeated except where amputation changes it.

Scope notes
- Player bodies only. Mob/NPC severing (`NpcInjuryService`, `MobInjuryDebris`, `BodyState.severMobPart`) is out of scope.
- Power hooks named but not specified: Grip-rip (`GripRipInjury`), Thragg dash, Greed whole-body/head regrowth,
  Future Flash prosthetic, Viltrumite limb flag, temporal rewind (`LimbTemporalPolicy`), surgery minigame, medical pod.

---------------------------------------------------------------------------------------------------

## 1. Data model additions

- `severIds[10]` per region: `""` = present, otherwise the assembly **token** (server `UUID.randomUUID().toString()`,
  36 chars; validated `<= 64` chars, `BodyState.java:76-78`, `:507-509`). `missing(r) = severIds[r] != ""`
  (`BodyState.java:485`). HEAD and TORSO can never carry a token (`sever(HEAD)` throws, `:497`; TORSO throws, `:507`).
- **Assembly** = every region sharing one token. An upper sever writes its token into the downstream region too, so an
  arm/leg lost at the shoulder/hip is ONE assembly, ONE item, ONE stump-bleed unit.
- **Epoch** = body UUID string, new on respawn (not End exit), `/injury reset`, and Greed "restoreWhole"
  (`InjuryService.java:57-68`, `:1305-1307`). Items and ledger receipts are bound to (owner, epoch, root, token).
- Public sync (all tracking clients, `InjuryAttachments.java:16-33`):
  - `APPEARANCE` = `LimbVisualState(epoch, revision, missingMask)` (bit per region ordinal). `copyOnDeath`.
  - `WOUND_VISUAL` = `(epoch, level[10] 0..3, variant[10], bleedingMask, stumpMask)` (`WoundVisualState.java:52-70`):
    `bleeding` bit if `!bandaged && (bleedSeconds > 0 || missing)` and NOT (missing && upstream also missing);
    `stump` bit = the same condition AND missing. So only the root of an assembly shows a stump/bleeds.
  - `LIMB_SUPPORT` (broken/support per region, used for kneel and hand gating on clients).
- Server never trusts the client for anatomy; clients render and gate only from these masks.

---------------------------------------------------------------------------------------------------

## 2. Sever rules (`SeverPolicy.java`, applied in `InjuryService.damage` `:378-486`)

### 2.1 Inputs
Per hit, after routing (Phase 1 2.4): `trauma[r]` = tissue damage, `impact[r]` = force (`routed.impactDamage()`;
= requested share even when the limb had less room; missing regions get no impact). Impact kind from Phase 1 12.1.
`cap = region.capacity(M)`, `prior = integrity before this hit`. Only limbs (not HEAD/TORSO) can be severed
(`SeverPolicy.java:21`). Armor coverage does NOT affect sever/crush (Phase 1 sec. 4). Cancelled/absorbed damage never
reaches this stage.

### 2.2 Sharp cut (SHARP or CUTTING_HEAT) - `SeverPolicy.eligible`, `:25-33`
```
healthBefore = cap * prior ; critical = 0.20 * cap
require  healthBefore - tissue <= critical          (limb left at <= 20% of capacity)
reference = max(1, max(critical, healthBefore))      (remaining health, not capacity)
fraction  = impact / reference
require  fraction >= 0.30   (CUTTING_HEAT: >= 0.15)
sever if roll < min(0.90, 0.15 + 0.55 * fraction)    roll = uniform [0,1)
```
- CUTTING_HEAT only rolls the directly contacted region (`InjuryService.java:394-395`).
- Only ONE region can be cut per hit: iterate regions with impact (EnumMap = ordinal order), skip missing, and accept a
  region only if `impact > strongest` so far and it passes its roll; the last accepted (highest impact) wins
  (`:390-406`). The roll is only drawn for candidates whose impact beats the current best.
- Examples (M=20): healthy forearm (cap 10) hit for 8 -> left 2 <= 2, ref 10, f 0.8, chance 0.59; hit for 7 -> no.
  Healthy thigh (cap 16) needs >= 12.8 tissue. A broken forearm (integrity 0): ref = 2, any sharp impact >= 0.6 qualifies,
  2 HP -> f 1.0 -> 0.70. Damaged limbs therefore sever easily.

### 2.3 Blunt crush-off (BLUNT) - `SeverPolicy.crushes`, `:52-61`
```
require  cap*prior - tissue <= 1e-6                  (this blow finishes the limb at 0)
fraction  = force / cap                              (against the WHOLE limb)
threshold = prior <= 1e-6 ? 0.5 (already broken/limp) : 1.0 (any attached limb with integrity > 0)
require  fraction >= threshold
crush if roll < min(0.60, 0.15 + 0.45 * (fraction - threshold) / threshold)
```
- Examples: healthy thigh cap 16: force 16 -> 0.15, 24 -> 0.375, >= 32 -> 0.60. Thigh already at 0: 8 -> 0.15, 16 -> 0.60.
- Non-fall blunt hits: same single-region "strongest" loop as 2.2; result flagged `crushed`.

### 2.4 Falls (profile LOWER_LEGS, kind BLUNT, not grip-rip) - `InjuryService.java:439-466`
1. Start the set with the region chosen by 2.3 (if any).
2. For each of `L thigh, R thigh, L shin, R shin` (`:540-541`) not already in the set, present, and with an impact entry:
   own crush roll (`SeverPolicy.eligible`, fresh RNG draw). Each finished leg section can come off independently.
3. **Upper takes lower**: remove a shin whose thigh is in the set (`:451`).
4. Order: thighs before shins (`:454`). First = primary sever (`severRegion`), rest = `extraCrushed`.
5. **Soak**: `soak = sum over set of cap(section) + cap(its downstream shin if still present)`. `soakAbove(trauma, soak)`
   (`:556-580`) removes that much tissue damage from the rest of the body before commit, in order:
   - arms: `taken = min(soak, armTotal)` removed proportionally from all four arm regions' trauma;
   - then HEAD: `min(soak, trauma[HEAD])`; then TORSO: `min(soak, trauma[TORSO])`.
   - The legs' own trauma is untouched; regions reduced to <= 1e-9 are dropped from the map.
- Fall routing never gives arms/head trauma on a normal body (Phase 1), so in practice soak reduces TORSO overflow.
- Oriented Big Air landings (movement feature): same idea for any limb section (arms too), parent via
  `InjuryLanding.above`, soak via `InjuryLanding.soak(trauma, soak, stages, crushedSet)` taking force back from the
  stages the landing reached last (`:411-438`). Port only if Big Air is ported.

### 2.5 Commit order (one transaction per hit) - `:467-537`
1. `token = UUID` if a sever was chosen. `state = injureAndSever(...)`: normal Phase 1 injury, then `sever(root, token)`;
   the hit keeps ONE revision (`BodyState.java:289-296`).
2. Ledger `issue` for the root (section 6.4). If the provenance store is unavailable or refuses: recompute WITHOUT the
   sever (trauma/wounds still apply; no drop, no message) (`:470-477`).
3. Each extra crushed section: new token, `state.sever(region, extra)` (+1 revision each), ledger issue; skipped if
   already missing or refused (`:479-486`).
4. If beheading (section 3): `fatalHead(state)` (head integrity 0, same revision).
5. Save body; cancel an active regrowth session that no longer matches (`:490-497`); appearance sync; impairment;
   wound visuals; `stopUsingItem` if the used hand is now unavailable; `refreshDimensions()`.
6. Spawn the limb entity per assembly (section 7), play crush sound if crushed, chat message (section 10).
7. Vital mirror (possible death; beheading path wraps it).

### 2.6 What sever does to a region (`BodyState.markSevered` `:517-523`, `WoundState.sever` `:191-194`)
For the root and its downstream (only if the downstream is not already missing):
- `severIds[r] = token`, `integrity[r] = 0`, broken bit cleared (constructor clears it for missing regions, `:86`).
- Wound replaced by: `severity 1, bleedSeconds 120, fractured false, concussed false, bandaged false, splinted false,
  recovery 0, open true, visualSeed kept (or random 1..2^31-1), trauma marks cleared`.
- Consequence: each stump region also bleeds "ordinary" blood at `0.02 + 0.12*1 = 0.14 HP/s` for up to 120 s
  (body-wide ordinary cap 0.25 HP/s, non-lethal), on top of stump bleeding (section 4).
- If the downstream was already missing with ANOTHER token (hand lost earlier, then upper arm), it keeps its own token:
  two assemblies, two stump bleeds, two bandages, two items.
- Tear-off API (grab, no hit): `InjuryService.tearOff` - same sever + ledger + drop, message "torn off" (`:1233-1262`).

---------------------------------------------------------------------------------------------------

## 3. Beheading (`BeheadingPolicy.java`, `BeheadingService.java`, `InjuryService.java:375-386`, `:533-537`)

### 3.1 Trigger
All of: player alive; head integrity > 0; `trauma[HEAD] > 0`; **verified head contact** = hit scope exists AND (profile
HEAD, OR resolved contact region == HEAD, OR Big Air landing first stage contains HEAD); and the policy:
```
fraction  = headImpact / headCap          (headImpact = routed impact[HEAD], headCap = 0.75*M = 15 at M=20)
remaining = max(0, headIntegrity - trauma[HEAD]/headCap)      (head is uncapped, so can go below 0 -> 0)
SHARP : fraction >= 0.30 AND remaining <= 0.20 AND roll < min(0.90, 0.15 + 0.55*fraction)
BLUNT : headImpact > 20 (absolute HP, not scaled by M) AND remaining <= 0.05      (no roll: certain)
CUTTING_HEAT / OTHER / UNKNOWN: never
```
Example M=20 full head: sharp needs >= 12 head tissue (left <= 3); 12 -> chance 0.59. Blunt needs > 20 force and head
left <= 0.75 pts.

### 3.2 Effects
- Fatal: head integrity set to 0 in the same transaction (`BeheadingService.fatalHead`, `:120-125`); no HEAD token,
  no ledger receipt, never reattachable. Death goes through the normal mirror -> totem -> power rescue -> `die()` path.
  A totem (or any rescue/cancelled death) **saves the head**: no trophy, no headless corpse (vitals raised to 1/M).
- Death message: none custom; vanilla message for the hit's damage source (command/Thragg variants use their source;
  `/injury behead` uses `generic` -> "<name> died").
- Commit is deferred: a mixin at the TAIL of `ServerPlayer.die` marks the attempt `deathCommitted`
  (`mixin/ServerPlayerBeheadingMixin.java:16`). The pending entry is finished at the next `ServerTickEvent.Post`
  (same server tick, after all damage listeners) only if the player is still dead, same level, same registered player
  object, same epoch, vital <= 0, and this epoch was not already marked (`:162-174`). Logout clears pending.
- On finish (`:175-191`): persistent tag `goudatry_beheaded_epoch = epoch`; APPEARANCE gets the HEAD bit (corpse only);
  wound visuals refreshed; a head item is dropped:
  - `minecraft:player_head`, component `PROFILE = resolved owner GameProfile` (skin), `CUSTOM_NAME = "<name>'s severed head"`
    (literal), `CUSTOM_DATA = {goudatry_beheaded: true, death_epoch: <epoch>}`.
  - Position: centre of the HEAD hit volume from the hit's frame (fallback eye position). Velocity
    `player.deltaMovement * 0.25 + (0, 0.12, 0)`. Pickup delay 10 ticks (vanilla default).
  - It joins the world as a plain ItemEntity and is immediately upgraded to the body-part carrier (section 7): 0.5x0.5
    box, right-click pickup only, tumble render. Unlike limbs it keeps the ordinary 6000-tick (5 min) despawn
    (`SeveredLimbEntity.java:197-200`, `:217`). Placeable as a vanilla head block (shows the skin). Cosmetic trophy only.
- Headless corpse (death animation, until respawn): head + hat cropped away, helmet/head items hidden, neck cap drawn
  (8.3), neck blood emitter (axis up out of the neck). Cleared on respawn (new epoch) or if the player is alive again
  (`reconcileLiving`, `:214-219`, called every server tick).

---------------------------------------------------------------------------------------------------

## 4. Stumps: bleeding, blood, bandage, HUD

### 4.1 Stump bleeding (`BodyState.stumpBleedingRate` `:361-368`, `InjuryService.java:844-862`)
- `rate = min(2.0, 0.7 * count of distinct tokens among missing regions whose wound is NOT bandaged)` HP/s.
  One arm or leg = 0.7; two = 1.4; three+ = 2.0.
- Each medical second, after the (non-lethal, capped) ordinary bleed: head AND torso integrity each lowered by
  `rate / M` (`lowerVitalsBy`, `BodyState.java:216-222`). **Not capped: can kill.** Then if vital <= 0 the mirror runs
  the death path (source `generic`). Skipped for invulnerable (creative) players and whole-body (Greed) players.
- Worked example (M=20, one arm off, untreated): ordinary 0.25 (cap) + stump 0.7 = 0.95 HP/s -> vital -0.0475/s ->
  dead in ~21 s from full. Blood: -0.085 (arm parts) at the next blood second, then `0.95/20*0.6 = 0.0285`/s ->
  faint knockout (< 0.40) after ~18 s.

### 4.2 Blood dumped per lost part (`BloodService.java:107-117`, `:132-135`)
Each blood second, bits newly set in the missing mask (vs last second) subtract: upper arm 0.05, forearm 0.035,
thigh 0.09, shin 0.05 (head 0.08, torso 0.3 only for Greed). Whole arm 0.085, whole leg 0.14. Parts already missing
when the blood attachment is first created do not dump. A missing region closes any open artery on it.

### 4.3 Bandaging a stump
- Treatment target score: missing region with `canDress` -> **100** (beats any ordinary wound: bleedSeconds <= 120 +
  severity <= 1); ties -> lowest ordinal (upper arm before forearm) (`BodyState.java:369-378`).
- `treat(region, bandage)` on a missing region bandages EVERY region sharing its token (`:399-403`): each gets
  `bleedSeconds 0, bandaged true` -> stump bleeding and the stump's ordinary bleeding stop. Integrity stays 0; still
  missing. Message "Bandaged <label>." (label of the region picked, e.g. "Left upper arm").
- A sealed medical pod stabilizes every unbandaged stump the same way each second; chat
  "Medical pod stabilized the severed stump." when the rate drops to 0 (`InjuryService.java:839-840`,
  `MedicalPodService.java:99-107`) - hook.
- Stump wound clock: missing regions still run `WoundState.second()` each medical second; severity (no marks) decays
  -0.002/s, or -0.01/s while bandaged, and `bandaged` is kept only while severity > 0 (see 12.5 - likely bug).
- Surgery refuses to open while the region bleeds unbandaged ("stabilize" result) (`surgery/SurgeryService.java:57`).

### 4.4 HUD / screens
- Body silhouette (Phase 1 9.1): missing region fill `0xFF363B42`; red `!` (`0xFF9D0819`) while missing and not
  bandaged, nothing once bandaged (`client/BodyStatusHud.java:153-177`).
- H-screen condition text: `"MISSING - bleeding"` / `"Missing, stabilized"`; while regrowing `"Regrow NN%"` +
  `" / bleed"` if unbandaged (`client/InjuryScreen.java:50-54`).
- `/injury diagnostics` appends ` MISSING token=<token>` (Phase 1 sec. 10).

---------------------------------------------------------------------------------------------------

## 5. Function loss

### 5.1 Hands (`InjuryService.java:1062-1128`)
- Hand -> side via main arm (left-handed players supported). `missingHand` = that side's FOREARM missing (an upper sever
  also makes the forearm missing) and no prosthetic. `handUnavailable` = missingHand OR upper/forearm disabled (Phase 1).
- **Held item is NOT dropped or moved.** It stays in its slot; only use and rendering are blocked (`:1076` comment;
  amputation doc: "Items remain recoverably in inventory"). Hotbar switching and hand-swap are not blocked, so the
  player can move an item to the remaining hand.
- Blocked per unavailable hand (event cancelled at HIGHEST, both logical sides; client uses the public mask):
  right-click item, right-click block, entity interact (both events). Main hand unavailable also cancels attack-entity
  and left-click-block (no punching, no mining). Item use in progress is stopped immediately on sever and every tick.
- Offhand missing: only offhand use is blocked (shield raise, offhand placing/eating); attacks unaffected.
- Two-handed items: no special rule (a bow in the good main hand still works without the off hand).
- Treatment/surgery need at least one available hand ("NO_HAND").
- Attack speed / mining speed (Phase 1 sec. 8): each missing arm region adds `arm += 0.15` -> lost forearm -0.15,
  lost whole arm 0.30 (= the cap) on ATTACK_SPEED and BLOCK_BREAK_SPEED. Attack damage unchanged.
- First-person: the unavailable hand's vanilla hand render is cancelled; if the upper arm is still attached (and not
  invisible, scoping or VR) a bare "retained arm" is drawn instead (forearm cropped + stump cap if the forearm is missing);
  if the upper arm is missing nothing is drawn (`client/InjuryClientEvents.java:55-71`,
  `mixin/client/AvatarRendererInjuryHandMixin.java:51-92`).

### 5.2 Legs (confirms Phase 1 sec. 8; `InjuryService.java:975-1005`, `:1088-1104`)
- Each missing leg region adds `leg += 0.15` (0.02 with prosthetic); missing adds nothing to `jump`.
- Leg **unavailable** = thigh missing (no prosthetic) or a section disabled by a break. A missing shin alone does NOT make
  the leg unavailable.
- MOVEMENT_SPEED: 2 legs unavailable -0.75, 1 leg -0.36, else -min(0.30, leg). JUMP_STRENGTH: -0.95 / -0.50 /
  -min(0.45, jump). Both unavailable: sprint forced off every tick.
  - One shin lost: speed -0.15, jump 0, stands. Both shins: speed -0.30, kneel on stumps. One thigh: -0.36/-0.50.
    Both thighs: -0.75/-0.95, legless sit.
- **Legless (both thighs missing)**: hitbox 0.6 x 1.0, eye 0.85, every pose (`mixin/AvatarKryptonianDimensionsMixin.java:36-40`,
  client copy in `mixin/client/AvatarKryptonianClientDimensionsMixin.java:38-41`); knockout dims take precedence.
  Hit frame root lowered by 0.75*scale (Phase 1 3.2). NOT forced into crawl (crawl needs a broken-disabled leg).
  Render: avatar lowered `-0.75 + 0.125 = -0.625` blocks; leg bones pitched -1.45 rad forward with +-0.12 yaw splay
  (matters for regrowing legs); on getting the first leg back the avatar rises over 10 ticks, smoothstep
  (`client/LeglessSitClient.java:93-156`).
- **Kneel** (`InjuryStance.java`): not legless, and no leg "stands" (stands = thigh+shin attached and shin not destroyed,
  destroyed = broken with support <= 0.001):
  - `STUMPS` (no shin attached on either side): drop = SHIN = 0.375.
  - `FOLDED` (a destroyed shin still attached): drop = `0.375 - 0.375*cos(1.12)` = 0.2116; the shin is drawn folded back
    at the knee (`client/KneelClient.java:261`).
  - Box `0.6 x (1.8 - drop)`, eye `1.62 - drop` (STUMPS 1.425/1.245, FOLDED 1.588/1.408), regardless of pose. Server
    refreshes dimensions when the stance changes (player tick). Avatar offset eases over 6 ticks, smoothstep.
- Falls on missing legs: shares aimed at missing shins have no room and flow to the thigh stage; with both thighs gone the
  whole fall goes to the torso (Phase 1 routing).

### 5.3 Prosthetics
Only the Future Flash nanite prosthetic (power suit): `FutureFlashMedicalService.prostheticCovers(player, region)` makes a
missing hand usable, leg available, and penalty 0.02 instead of 0.15; it never un-hides the real limb. Leave a
`prosthetic_covers(player, region)` hook.

---------------------------------------------------------------------------------------------------

## 6. Hit routing with missing parts (confirmed)

- Ray tests skip missing regions: they cannot be hit or occlude (`PlayerAnatomy.java:380`, Phase 1 3.5).
  Aimed strikes at a missing limb return no aim (`InjuryHitScope.java:294-299`).
- Routing: a missing limb has `available = 0`, so its whole share spills to the TORSO; it gets no impact entry, so no
  sever/crush roll and no fracture (`InjuryDamageRouting.java:240`, `:258`). Distributed/explosion/burn shares to
  missing limbs also go to the torso. Healing of any kind skips missing regions.
- Landing contact sets ignore missing parts (`InjuryLanding.java:47-52`).

---------------------------------------------------------------------------------------------------

## 7. Severed limb: item, entity, ledger

### 7.1 Item `goudatry:severed_limb` (`SeveredLimbItem.java`, `block/GoudaTryBlocks.java:651-653`)
- ONE item id for all limbs, **stack size 1**. One item per assembly; `region` = the assembly ROOT
  (upper sever -> whole arm/leg item; lower sever -> forearm+hand or shin+foot item). No head item (heads use 3.2).
- Components (`create`, `:50-81`):
  - `CUSTOM_DATA`: `owner` (UUID string), `epoch`, `region` (enum name, e.g. `LEFT_UPPER_ARM`), `token`,
    `outer` (bool: owner's sleeve/pants overlay shown at sever time), `severed_at` (long, level game time),
    optional `regrows: true` (Greed body: never decays, twitches), optional `viltrumite_tissue: true` (power).
  - `PROFILE`: resolved owner GameProfile (signed skin; renders after owner logout).
  - `CUSTOM_NAME`: literal region label ("Left upper arm", "Right forearm / hand", "Left thigh", "Right shin / foot").
    Viltrumite: "Viltrumite Limb (<label>)". Base lang name "Severed Limb".
- **No tooltip** (decay is visual only). Not edible.
- Use (right-click air): opens the surgery procedure on yourself; right-click a player: surgery on them
  (`:123-134` -> `InjuryService.reattach` -> `SurgeryService.open`). Always returns SUCCESS (arm swing). Surgery is a later
  phase: hook only. It needs: target not bleeding unbandaged, region missing + anchored (parent attached) + matching
  ledger receipt + the item with matching epoch/token in the surgeon's inventory, limb not DEAD, and a kit.
  Success -> `reattach(region, token)`: every region with that token present again at integrity 0.35, wound HEALTHY
  (`BodyState.java:525-536`); item consumed; receipt RETIRED.
- Decay (`:24-40`): `age = now - severed_at` (level game time; keeps running in inventories/unloaded chunks, stops only
  when the server stops). FRESH < 2400 ticks (2 min) <= PALE < 7200 (6 min) <= GREY < 14400 (12 min) <= DEAD.
  DEAD = can't be reattached ("That limb has been off too long: the tissue is dead and can't be reattached.").
  No `severed_at` (legacy) or `regrows` -> always FRESH.

### 7.2 Ledger (`LimbProvenanceLedger.java`, `LimbProvenanceService.java`, world SavedData)
- File `<world>/data/goudatry/limb_provenance.dat`: `{version: 1, owners: [uuid...], receipts: [{owner, epoch, root,
  token, status}]}` with status ACTIVE | RETIRED (UNKNOWN = not present).
- Purpose: surgical rights live outside the (rewindable, copyable) body and item. Prevents duplicated/stale items from
  reattaching twice, and prevents time-rewind or reset from minting new rights.
- `initialize(owner, body)` once per owner (login/respawn/dimension change): mints ACTIVE receipts for already-missing
  assemblies (legacy import). `reconcile` (login, respawn, every body commit by powers, regrowth tick): any ACTIVE receipt
  whose (epoch, root, token) is no longer missing in the current body -> RETIRED. Respawn/reset therefore retires all old
  limbs. `issue` on sever: refuses if the owner has 8 ACTIVE receipts or an ACTIVE one for the same root, or the token
  already exists. `consume` on surgery: ACTIVE -> RETIRED.
- `anchored(body, region)`: a lower region is anchored only if its upper region is attached.
- A store that fails to load is latched as unavailable for the session -> new severs are suppressed (2.5 step 2).

### 7.3 Physical carrier entity `goudatry:severed_limb` (`SeveredLimbEntity.java`, `boss/GoudaTryEntities.java:352-358`)
- An ItemEntity subclass: vanilla item physics (gravity, drag, bobbing, fire/lava/cactus destruction, save/load).
  Box **0.76 x 0.32** (heads 0.5 x 0.5); tracking range 10 chunks, update interval 10 ticks.
- Any plain ItemEntity carrying a severed limb or a beheading/Greed head that joins a server level is replaced by this
  type (full state copied incl. age, pickup delay, UUID) (`InjuryService.java:81-91`). Inventory drops (Q, death drops)
  therefore become carriers too.
- **Lifetime**: limbs whose receipt is ACTIVE or UNKNOWN are re-set to unlimited lifetime every tick (never despawn).
  Once RETIRED (owner died/respawned/regrew/reset), it switches once to vanilla extended lifetime (age -6000 -> despawns
  after 12000 more loaded ticks = 10 min) (`:216-225`). Heads: ordinary 6000 ticks.
- **No walk-over pickup** (`playerTouch` overridden empty). Pickup = right-click (7.5).
- Hoppers/other collectors are not overridden (vanilla ItemEntity behaviour).

### 7.4 Launch from the joint (`SeverLaunch.java`)
Spawned per assembly at `origin`, velocity overwrites the constructor's random push (`InjuryService.java:506-528`).
- Right vector `R = (-cos(yBodyRot), 0, -sin(yBodyRot))`; side = +1 RIGHT regions, -1 LEFT. w = bbWidth, h = bbHeight.

| region | sideways offset | height above feet (min 0.3) | @0.6x1.8 |
|---|---|---|---|
| upper arm | side*0.62w | 0.68h | +-0.372, 1.224 |
| forearm | side*0.62w | 0.50h | +-0.372, 0.90 |
| thigh | side*0.20w | 0.38h | +-0.12, 0.684 |
| shin | side*0.20w | 0.20h | +-0.12, 0.36 |
| head / torso | 0 | 0.82h / 0.60h | - |

- Velocity (`:250-265`): `away` = horizontal unit vector from the damage source position (or attacker position) to the
  body, zero if none; `push = away*0.20 + R*side*0.12 + (0, 0.26, 0) + (U(-0.04,0.04), U(0,0.05), U(-0.04,0.04))
  + body.deltaMovement*0.5`; if `|push| > 0.6` it is scaled to 0.6 (blocks/tick). Non-finite -> (0, 0.2, 0).
- Each extra crushed section gets its own entity from its own joint.

### 7.5 Pickup (`client/SeveredPartPickupClient.java`, `network/SeveredPartPickupPayload.java`)
- Client, on the use key with no screen open: ray from eye along look, length = block interaction range (4.5), test every
  carrier's box inflated 0.15; nearest hit closer than the crosshair's current block/entity hit wins. If found, send
  `severed_part_pickup(entityId)`, cancel the normal use, swing hand.
- Server validates: alive, not spectator, entity is a live carrier, distance from eye to nearest point of its box
  (inflated 0.3) <= range + 1.0, line of sight; then vanilla pickup rules (pickup delay, inventory space, events).
- HUD hint under the crosshair while aimed: `"Right click: pick up " + item name`, centred at y = guiHeight/2 + 10,
  colour `0xFFE8D0C8`, shadowed.

### 7.6 Owner death / respawn / logout
- Logout: limbs stay, render with the saved profile. Death: corpse keeps its missing limbs until respawn. Respawn (not
  End exit) = new healthy body + epoch; old receipts RETIRED; ground limbs despawn after 10 min; inventory copies remain
  as dead-weight items (surgery rejects them). `/injury reset` behaves the same.

---------------------------------------------------------------------------------------------------

## 8. Rendering

### 8.1 Third-person player model (`client/InjuryRenderMask.java:54-106`)
Model pixels, part space, y grows DOWN from the pivot. Arm cube y -2..10, leg cube y 0..12. "Crop at y" keeps
y <= cut (clips polygons at the plane, `client/injuryclip/InjuryCubeClipper.java:26-77`); crop -128 removes everything.

| missing | base part | outer layer | armor part (`armor()`, `:115-136`) |
|---|---|---|---|
| upper arm (whole arm) | arm `visible=false` | sleeve `visible=false` | arm piece hidden |
| forearm only | arm cropped at y=4 (keeps 6 px: shoulder to elbow) | sleeve cropped at 4 | cropped at 4 + armor rim |
| thigh (whole leg) | leg hidden | pants hidden | leg piece hidden |
| shin only | leg cropped at y=6 (thigh) | pants cropped at 6 | cropped at 6 + armor rim |
| head (corpse only) | head crop -128 | hat crop -128 | helmet crop -128; head equipment, worn head, held-on-head cleared |
| torso (Greed only) | body crop -128 | jacket crop -128 | - |

- Held items: an unavailable hand's held-item render state is cleared (missing OR broken-disabled) (`:97-105`).
- Bones/poses are never moved for missing parts (except legless sit / kneel 5.2). Crops are per-draw and cleared on model
  reuse.

### 8.2 Stump caps (`client/InjuryWoundLayer.java:68-158`, `client/injuryclip/InjuryStumpMesh.java`,
`client/injuryclip/InjuryProximalStumpMesh.java`). Drawn only on biological skin and not under covering armor.
- **Lower stump** (forearm/shin missing, upper attached), at the cut plane y=4 (arm) / y=6 (leg) of the retained cube:
  - skin rim: band of the cut edge 0.22 px wide, textured from the adjacent skin row (UV v - 1/256), translucent skin;
  - muscle recess 0.16 px deep: floor + 4 inner walls, inset 0.22 px, `textures/entity/injury/muscle_fibers.png`;
  - blood decals: 4 quads covering parts of the face at y = cut - 0.147, colour `0xFF8F3B45` (muscle texture);
  - bone: square of half-size 0.63 px (`BONE_RADIUS`) at the centre, 0.08 px below the cut, `regrowth_bone.png`;
  - sleeve/pants outer layer gets its own rim (cut edge of the inflated outer cube).
  - Bandaged (`!wounds.bleeding`): replaced by a gauze box from cut-1.5 px to cut+0.025 px, 0.025 px larger than the
    cube (outer cube if the overlay is visible), `textures/entity/injury/bandage_wrap.png`.
- **Upper stump** (shoulder/hip, whole limb missing): a hole in the retained torso, never on the hidden limb.
  Arms: torso side face (x = +-4), u over z in [z0+0.25, z1-0.25], v over the top 3.5 px (y0+0.25..y0+3.75). Legs: torso
  bottom face, own half (midline split), inset 0.25. 4x4 grid minus the 4 corners = 12 cells, depth 0.65 px, wound-mesh
  flesh + aperture blood + bone square (half 0.63 px) 0.4 px deep. Bandaged: flat gauze over the 12 cells, 0.02 px out.
- **Neck cap** (beheaded corpse): on top of the torso: flesh square half-size 1.5 px at y=-0.035, spine square half
  0.45 px at y=-0.045 (muscle_fibers / regrowth_bone).
- Blood emitter points: lower stump = cap centre, axis down the missing limb (model +y); shoulder = aperture anchor,
  axis `(+-1, 0.35, 0)` normalised outward; neck = axis up.
- First person: same lower-stump cap on the retained arm (cut 4) (`AvatarRendererInjuryHandMixin.java:85-92`).

### 8.3 Severed limb mesh (`client/SeveredLimbMesh.java`, `client/SeveredLimbAnatomy.java`, `client/SeveredLimbAppearance.java`)
Shared by the world entity and the item special model (`assets/goudatry/items/severed_limb.json` -> special model
`goudatry:severed_limb`, base `models/item/severed_limb_base.json`, fallback sprite
`textures/item/injury_medical/limb_fallback.png`; GUI extents +-0.21 x +-0.40 x +-0.26 blocks).
- Skin: owner's skin from the stack PROFILE (non-blocking; default skin for that UUID until loaded). Width 4 px, or 3 px
  for SLIM arms. Legs always 4.
- Skin UVs (64x64 layout): base arm u = 40 right / 32 left, v = 16 right / 48 left; base leg u = 0 right / 16 left,
  v = 16 / 48. Outer: arm u = 40 right / 48 left, v = 32 / 48; leg u = 0, v = 32 right / 48 left. Outer shell inflated
  +0.24 px, drawn only if `outer`.
- Shape: lofted rings (watertight), source y = texel row 0 (shoulder/hip) .. 12 (hand/sole); lower items use rings from
  y=6. Ring = (sourceY, width mult, depth mult, forward shift px):
  - ARM: (0,1,1,0) (2,.98,.99,0) (4.5,.93,.94,0) (5.4,.84,.86,0) (6,.89,.88,0) (7.4,1,.94,-.04) (8.7,.92,.91,-.05)
    (9.8,.78,.80,-.07) (10.5,.86,.77,-.08) (11.2,.93,.82,-.08) (12,.91,.79,-.08) + a thumb box on the inner palm side.
  - LEG: (0,1.03,1.02,0) (3,1,1,0) (5,.99,1.01,0) (5.7,1.08,1.06,-.05) (6,1.03,1,0) (7.3,1.07,1.06,0) (8.7,.96,.95,0)
    (9.8,.79,.83,0) (10.4,.82,.91,-.27) (11.1,1,1.13,-.62) (12,1.04,1.16,-.76) + a forward toe box.
  - Half-width = width*mult/2 px, half-depth = 2*mult px; centred vertically (cut face at +len/2, hand/foot at -len/2).
  - Distal end capped with the skin's bottom-face UV. Cut end: skin rim 0.24 px, recessed muscle, 4 blood decals,
    bone square half 0.63 px.
- Decay overlay: a second translucent shell with `textures/misc/limb_decay_pale.png`, `_grey.png`, `_dead.png`.
- Entity render (`client/SeveredLimbRenderer.java`, `client/TumbleSettle.java`): shadow radius 0.28, strength 0.55.
  `seed = entityId*31`, `yaw = seed % 360` deg, `tilt = (seed % 13) - 6` deg. Airborne (or < 2 ticks since airborne):
  rotation `Y(yaw) * Z(age*0.19 rad) * X(age*0.11 rad)` (age in ticks). Landed: slerp from the last air rotation to rest
  `Y(yaw) * Z(pi/2) * X(tilt)` over 5 ticks, smoothstep. Offset up `0.22 - 0.09*rest` blocks.
  Greed limbs twitch: 47-tick cycle, first 7 ticks jerk `sin(c*2.6)*(1-c/7)` (Z 0.22, X 0.10 rad, lift 0.025).
- Head carrier: owner's 8x8x8 head cube + hat (+0.5 inflate) without the neck face, open neck: muscle box
  (-3.98..3.98, 3.86..3.99, -3.98..3.98) and spine box (-0.75..0.75, 3.8..4.02, 0.4..1.9) px; same tumble, offset 0.25.

### 8.4 Blood effects (client, `client/InjuryBloodParticles.java`) - port with the engine's own 3D VFX
- Sever burst when the public mask gains bits (one per cut: a child whose parent is also new is skipped), at the stump
  site along the stump axis: 12 impact particles + `max(4, round(24*density))` jets, dir `axis*0.75 + jitter(0.75) +
  (0,0.18,0)`, speed 0.10..0.34 (+ body motion*0.5), plus ~3 slow drops (`:224-250`, `:344-360`).
- Unbandaged stump pulse: interval `round(lerp(health/max, 9, 16))` ticks; per beat `max(1, round((2+3s)*density))`
  drops, `s = 0.4 + 0.6*health ratio`, speed `(0.07 + 0.12s)*(0.75..1.25)` (`:408-424`).
- Flying limb trail for its first 120 ticks: every 2 ticks airborne, every 6 (first 40 ticks) / 14 ticks grounded.

---------------------------------------------------------------------------------------------------

## 9. Commands (`InjuryService.java:1149-1186`, `:1271-1300`), all op level 2

- `/injury sever <left_arm|right_arm|left_hand|right_hand|left_leg|right_leg|left_foot|right_foot>` - **self only, no
  player argument**. Maps to L/R upper arm, L/R forearm, L/R thigh, L/R shin. Effects: new token, sever (upper takes
  lower), ledger issue, regrowth session reset to idle, visuals/impairment/dimensions refreshed, stop item use.
  **No limb item is dropped**, no server sound (client sever sound/burst still play via the mask), stump bleeds normally.
  Output: success `"Test amputation: <label>. The saved limb is genuinely missing; /injury reset restores all limbs."`
  (returns 1); `"<label> is already missing; use /injury reset to restore."` (0; also when the upper sever took it);
  `"Surgical provenance unavailable; test amputation was not applied."` (0).
- `/injury behead [player]`: target must be alive, not spectator, not invulnerable (creative), not in cryosleep, else
  `"Beheading requires a living, vulnerable player outside cryosleep."`. Applies HEAD damage = full head capacity as a
  SHARP injure (no armor, no chance), then the beheading attempt with source `generic` (totems still apply). Failure
  message `"Beheading prevented by death protection or canceled death."`. **Messages go to the target player**, not the
  command source. Returns 1 on a completed beheading.

---------------------------------------------------------------------------------------------------

## 10. Sounds and messages

Sounds (`sound/GoudaTrySounds.java:43-63`, `assets/goudatry/sounds.json`), category PLAYERS:
| event | files (attenuation) | subtitle | when |
|---|---|---|---|
| `goudatry:injury.sever` | `injury/sever_1`, `sever_2` (20) | "Limb is severed" | client, at the body, vol 1.0, pitch 0.9-1.1, whenever a tracked body's public missing mask gains bits (cuts, crushes, tears, command, beheaded corpse) |
| `goudatry:injury.crush` | `crush_1`, `crush_2` (20) | "Limb is crushed off" | server, at the joint origin: primary crush vol 1.3, each extra crushed section vol 1.1, pitch 0.9-1.1 (`InjurySounds.play`) |
| `goudatry:injury.head_pop` | `head_pop` (24) | "Head is blown off" | Greed head loss only; normal beheading plays no head_pop |
| `goudatry:injury.spurt` | `spurt_1..3` (12) | "Blood spurts" | artery opening (server, vol 1.0, pitch 0.9) and client arterial beats; stumps do not spurt-sound |
| `goudatry:injury.bandage` | | | client, when a region becomes dressed (stump too), vol 0.7 |
| regrow_bone/flesh/skin/done | | | regrowth hook: stage by progress < 0.40 / < 0.75 / else, vol 0.55 each second; done vol 0.8 |

Chat (owner only, `sendSystemMessage`):
- `"<label> severed. Bandage the stump; recover the limb for surgery."` (sharp)
- `"<label> crushed off. Bandage the stump; recover the limb for surgery."` (primary crush); `"<label> crushed off."` (extras)
- `"<label> torn off. Bandage the stump; recover the limb for surgery."` (tear-off API)
- `"Medical pod stabilized the severed stump."`; `"<label> is beginning to regrow."`; `"<label> regrown."`
- No screen effects specific to amputation beyond Phase 1 (vignette from bleeding/low vitals, faint from blood).

---------------------------------------------------------------------------------------------------

## 11. Death, respawn, totem, regrowth hooks Phase 2 must leave

- Death with missing limbs: no extra effect; corpse keeps the mask. Respawn: fresh body/epoch, blood refilled,
  appearance overwritten so observers drop old missing limbs; ledger reconcile retires old receipts.
- Totem: fires through the normal mirror; it does not stop stump bleeding (the player keeps bleeding at 0.7+ HP/s).
  It saves the head on a beheading roll.
- Hooks to expose:
  - `reattach(region, token)` (integrity 0.35 for the whole assembly, wound HEALTHY, + ledger consume/reconcile).
  - `anchored(body, region)` and "upstream shares token" (`InjuryService.java:932-943`): regrowth/surgery work root
    first; order of automatic regrowth: L upper arm, R upper arm, L thigh, R thigh, then L/R forearm, L/R shin.
  - `RegrowthSession(epoch, token, region, progress)` must be invalidated when a new sever no longer matches it.
  - `prosthetic_covers(player, region)`, whole-body life rule (`InjuryVitals.wholeBody`: no stump bleed, limbs flagged
    `regrows`), stump sealing by pod/cauterize (`BodyState.cauterize`, score 100 for unsealed stump).
  - Public mask change -> client sever sound/burst + dimension refresh.

---------------------------------------------------------------------------------------------------

## 12. Contradictions, quirks and suspected bugs (code wins)

1. `INJURY_AMPUTATION_PASS_TESTING.md:3` says blunt severs at "more than 20 final accepted blunt damage". Code: crush only
   if the blow finishes the limb, force >= 100% capacity (50% if already at 0), chance 0.15-0.60 (`SeverPolicy.java:52-61`).
   The `> 20` absolute rule survives only for BLUNT beheading.
2. Same doc: "right-click the patient with it and a bandage ... to reattach"; picked up as an ordinary item. Code: use opens
   the surgery procedure (full kit, not just a bandage); pickup is right-click only, never walk-over.
3. `INJURY_BEHEADING.md`: the head has "ordinary item collision, pickup/despawn". Code upgrades it to the body-part carrier
   (0.5 box, right-click pickup, tumble render); only the 5-minute despawn is ordinary.
4. `DAMAGE_AND_INJURY_SYSTEM_PLAN.md:62`: "blunt damage leaves a disabled limb". Code can crush limbs off.
5. **Suspected bug - stump dressing expires.** Missing regions still decay wound severity each medical second
   (bandaged -0.01/s, else -0.002/s, `WoundState.java:102-109`) and `bandaged` is cleared when severity reaches 0. So
   ~100 s after bandaging, `stumpBleedingRate` counts the stump again (0.7 HP/s, lethal) while `canDress` is now false
   (severity 0, bleed 0), so neither a bandage nor the pod can re-seal it; HUD shows `!` again. Unbandaged stumps also
   become undressable after 500 s. Contract tests only check the instant after bandaging. Recommended for the port:
   skip `second()` decay for missing regions (or keep a permanent `sealed` flag per token).
6. Fall crush can roll a leg twice: a section that fails its roll in the strongest-region loop is re-rolled in the fall
   loop (`InjuryService.java:390-449`). Effective chance is higher than `SeverPolicy` alone suggests.
7. Sharp severing measures force against REMAINING health (min 20% of cap), blunt against full capacity: heavily damaged or
   broken limbs are cut off by small sharp hits (a 2 HP sword hit on a broken forearm: 70%).
8. "Healthy" in the crush rule means any integrity > 1e-6, so a limb at 1% still needs a full-capacity blow (100%), and
   a limb at 0 only 50%.
9. `/injury sever` drops no limb item, has no `[player]` argument, and always clears the regrowth session; `/injury behead`
   reports to the target, not the command sender.
10. Item names are the ROOT region label, so a whole arm is named "Left upper arm". No tooltip shows decay stage.
11. Kneel/legless dimensions ignore pose (crouching while kneeling keeps the kneel box).
12. Beheading has no dedicated sound; the client sever sound fires from the corpse's mask change (only for clients still
    tracking the corpse). `head_pop` is Greed-only.
13. A hand lost before its upper arm is severed keeps its own token: 2 stump bleeds (1.4 HP/s) and 2 bandages for one arm;
    the visual stump/bleed mask still shows only the shoulder.
14. Unavailable provenance store suppresses the whole sever (limb stays attached at integrity 0); a Rust port with a
    reliable store can drop this branch.
15. Decay clock is level game time: limbs keep aging inside chests/unloaded chunks; `/time set` (day time) does not affect it.
