# Injury port, Phase 1: body core

Status, December 11, 2026: compiled against the Dec 6 SDK
(`11cd4438f756aa5ed1fb90802dfde0cf7a9e38be`, Rust 1.99.1) and built into GTmod as version
`native-11cd443-460ceda4b26e`. That build replaces the Storm Hammer scout. Not yet
play-tested. The checklist is in [PLAYTEST_PHASE1.md](PLAYTEST_PHASE1.md).

This is a rewrite of the Java `injury/` core, not a translation. The rules and numbers come from
[JAVA_PHASE1_SPEC.md](JAVA_PHASE1_SPEC.md). That spec was extracted from the Java source, and it
cites `file:line` for every rule.

## Files

| File | What it holds |
| --- | --- |
| `src/injury/body.rs` | the 10 regions, wounds, routing, fractures, concussion, bleeding, blood volume, healing, impairment, treatment targets (pure Rust) |
| `src/injury/rules.rs` | damage-type profiles and share maps, impact and mark kinds, weapon kinds, armour coverage |
| `src/injury/anatomy.rs` | the Java's pixel hit boxes, the standing/crouching/prone frames, segment ray tests |
| `src/injury/codec.rs` | the `goudatry:body` player attachment: saved, and synced to everyone who sees the player |
| `src/injury/server.rs` | the damage hooks, the per-tick caches, the mirror, deaths, clocks, attribute penalties, sounds |
| `src/injury/items.rs` | bandage and splint (`ItemPart::use_item`) |
| `src/injury/commands.rs` | `/injury diagnostics [player]`, `/injury reset [player]` |
| `src/injury/client.rs`, `hud_rows.rs` | the body panel and blood vial in place of the hearts; armour, food and air re-drawn |
| `data/goudatry/damage_type/bleeding.json` | the `goudatry:bleeding` damage type (bypasses armour, cooldown, effects, enchantments; no knockback) |

## How a hit flows

1. `living_incoming_damage` notes the victim's position and the source position.
   `projectile_impact` notes an arrow's impact segment (the impact point ±2 blocks along its
   velocity).
2. `living_damage_pre` sizes the hit. This is after shields, armour, enchantments and Resistance,
   and just before absorption. Absorption is taken off first, so a fully absorbed hit doesn't
   injure. Then the hook localizes the hit, classifies it, routes it over the body, and applies
   wounds, all in memory.
   - It replaces vanilla's damage with only the change of the vital mirror,
     `max(1, maxHP × min(head, torso))`, so vanilla never kills by itself.
   - The hook gets no entity access (only a `LevelRandomHost`). Everything it needs comes from
     caches that `server_tick` fills: player health, absorption, pose, yaw, look and worn armour,
     plus the eyes, look and held weapon of living entities within 7 blocks of a player.
3. `server_tick` (tick end) does everything that touches the world, with the lock released while
   calling into the game:
   - **Deaths:** it kills with the hit's own damage type, entities and a lethal amount. Totems,
     death messages and kill credit then behave like vanilla. If a totem saves the player, the
     vitals are raised to vanilla's new health.
   - **Health reconcile:** a rise in vanilla health is a heal reaching every region (`+hp/maxHP`
     each); an unexplained drop lowers head and torso. Then health is set back to the mirror.
   - **Medical second** (every 20 ticks): wound clocks, bleeding drain (never fatal by itself),
     blood loss and refill, faint and shock, and passive limb repair with its hunger cost.
     Passive repair needs food ≥ 18 and full vitals.
   - **Penalties:** transient `add_multiplied_total` attribute modifiers for speed, jump, attack
     speed, mining speed and attack damage (blood loss).
   - **Sync:** changed bodies are written to the attachment.

## Gating

- An unavailable hand can't use items or blocks (`right_click_item`/`right_click_block`, on
  both sides).
- An unavailable main hand can't attack or mine (`attack_entity`/`left_click_block`).
- A hand is unavailable when its upper arm or forearm is broken with under 25% support. A splint
  gives 40% support, so a splinted arm works again.
- Both legs out: speed −75%, jump −95%, no sprinting (the server forces it off and the client
  drops the sprint input). One leg out: speed −36%, jump −50%.

## Differences from the Java, by design or by SDK

- **Knockout** is Phase 3. A new concussion and a blood-loss faint daze the player instead:
  nausea, Slowness IV and Mining Fatigue III for the knockout's duration (8 s for a concussion).
- **Mob melee** uses the Java's `meleeEstimate` fallback with a small random height spread, not
  the full `MobSwing` arcs (Phase 7, mobs).
- **Crouch pose** shifts the neutral boxes (the upper body drops and leans forward, the legs
  angle back). The Java poses a full skeleton with the head turn and the idle arm bob.
- **Main hand** is assumed to be the right arm: the SDK doesn't expose the main-arm option.
- **Weapons** are classified by item id: `*_sword`, `*_axe`, `trident` and `*spear` are sharp;
  `mace` is blunt. The Horizon damage hooks give no tags, so vanilla's damage-type tag members
  are listed in `rules.rs`.
- **No forced crawl yet.** There's no pose setter in the SDK; the speed and jump penalties carry
  it.
- **Not in Phase 1:** arteries (Phase 4), amputation and stumps (Phase 2), the H-key Body Health
  screen (Phase 5), and the heartbeat vignette and screen effects (Phase 3).
- **Armour** counts any worn piece except elytra, pumpkins and mob heads, since the SDK doesn't
  expose item attribute modifiers. A broken piece isn't detected either.
- **The panel** sits bottom-left at the Java's default size (68×94). There are no position or
  auto-hide settings yet.

## Not verified

None of this has run in the game yet. Risky points to watch in the first play-test:

- the damage hooks firing for players as documented;
- `set_health` and `hurt` from the tick;
- mod sounds by id, and the mod damage type and tags loading from `data/`;
- the attachment syncing to the client;
- the `health_hud` replacement.
