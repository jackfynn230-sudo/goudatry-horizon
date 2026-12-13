# GoudaTry for Horizon

GoudaTry features rewritten natively in Rust for [Horizon](https://playhorizon.dev) (Minecraft 26.3).
One mod, id `goudatry`, one folder per feature under `src/<feature>/`; `src/lib.rs` wires them in.

| Feature | Folder | Status |
| --- | --- | --- |
| Injuries, Phase 1 (body core) | `src/injury/` | play-tested by Jack (body HUD works): [docs/PHASE1.md](docs/PHASE1.md) |
| Injuries, Phase 2 (amputation) | `src/injury/` | play-test fixes (skinned limbs and heads on the ground and in hand, legless in Creative, legless hitbox, reset refreshes the box) built into GTmod (`native-11cd443-32f06974b965`), awaiting re-test: [docs/PHASE2.md](docs/PHASE2.md) |
| Injuries, body visuals | `src/injury/` | wounds cut into the skin, scars, dressings, limp and wrecked limbs, pale face, blood stains; second play-test fixes (no dither grid, pale-face tint) built into GTmod (`native-11cd443-9514d9abef14`), awaiting re-test: [docs/PHASE_VISUALS.md](docs/PHASE_VISUALS.md) |
| Combat, pass 1 (foundations + zombie family) | `src/combat/` | stamina, dodge roll, block and parry, poise and stagger, lock-on, strike contacts into injuries, zombie-family movesets with bent-limb telegraphs; play-test 1 and 2 fixes (hits land, roll, lock-on, telegraphs, sprint drain, first-person arm, fist blood wraps, husk head, held items, smooth lock-on) built into GTmod (`native-11cd443-b82a36022bda`), play-tested by Jack: [docs/COMBAT_PASS1.md](docs/COMBAT_PASS1.md) |
| Combat, pass 2 and 2b (humanoids) | `src/combat/` | skeletons, strays and bogged bash or kick, shove and hop back; wither skeleton sword slash, combo and thrust (Wither on hit); piglin brute axe chops, combo and red-flash unblockable slam with a ground quake; witches' telegraphed harming or slowness splash at your feet, then retreat; glowing 3D cracks ahead of evoker fangs; pass 2b: piglin and zombified piglin sword moves, vindicator axe combos, pillagers that run for range and shove when cornered, vex charges with a glowing warning line; built into GTmod (`native-11cd443-e1153cce2c39`), play-tested by Jack: [docs/COMBAT_PASS2.md](docs/COMBAT_PASS2.md), [checklist](docs/PLAYTEST_COMBAT2.md) |
| Combat, pass 3 (player movesets) | `src/combat/` | light combos, held-charge heavies (no auto-release), running, roll and plunge attacks and a locked finisher on staggered mobs, for swords, axes, spears/tridents, maces, fists and tools (GoudaTry weapons keep vanilla's attack); arcs hit everything they pass through (pets, villagers and golems only when aimed at, players only with PvP) and step you in to your target; the body, weapon guard and a full combat roll drawn posed in third person, and the swing's arms and the roll's camera tumble in first person; play-tested Dec 12: [docs/COMBAT_PASS3.md](docs/COMBAT_PASS3.md), [checklist](docs/PLAYTEST_COMBAT3.md) |
| Combat, pass 4 (other hostiles) | `src/combat/` | spiders (bite, pounce), creepers (lunge, then blow), slimes and magma cubes (hop-crush with a quake), silverfish and endermites, endermen (long-arm swipe and a blink strike from behind), hoglins and zoglins (tusk toss, charge), ravagers (bite, ram), phantoms (swoop), the warden (swipe, unblockable quaking slam), the creaking; blazes', ghasts' and breezes' shots held glowing at the muzzle before they fly, parried back at the shooter, stopped by shields; play-tested Dec 12: [docs/COMBAT_PASS4.md](docs/COMBAT_PASS4.md), [checklist](docs/PLAYTEST_COMBAT4.md) |
| Combat, pass 5 (every fighter) | `src/combat/` | iron golems (two-arm smash that flings, ground-pound), wolves (bite, leaping bite), polar bears (swipe, quaking maul), angry pandas (swat), bees (one darting sting), evokers and illusioners (a push up close); goats glow before they ram; defenders only hit who they're fighting; built into GTmod (`native-11cd443-5c895904ceea`), awaiting play-test: [docs/COMBAT_PASS5.md](docs/COMBAT_PASS5.md), [checklist](docs/PLAYTEST_COMBAT5.md) |
| Injuries, Phase 3 (knockouts, knockdowns, ragdolls) | `src/ragdoll/` | concussion and faint blackouts, poise and launch knockdowns, 4-key WASD escape, Verlet ragdolls for players (skin and wounds), humanoid mobs and tumbling mobs, death ragdolls, zombie ground stomp; built into GTmod (`native-11cd443-e1153cce2c39`), awaiting play-test: [docs/PHASE3.md](docs/PHASE3.md), [checklist](docs/PLAYTEST_PHASE3.md) |
| Terrain: Wild Overworld, underground pass | `src/terrain/` | land as a density function (far terrain, structures, trees), river and deep-sea water as a structure, ores by depth below the ground, noise caves to Y -960, cave biomes and deep ancient cities; awaiting play-test: [docs/TERRAIN.md](docs/TERRAIN.md) |

Pinned to the Dec 6 Nightly SDK (`11cd443`, Rust 1.99.1). The SDK lives in `.horizon/sdk` (not in git).

- Check: `cargo +1.99.1-x86_64-pc-windows-gnu check`, with `CARGO_TARGET_DIR` outside the project.
- Build into the GTmod instance (only from merged `main`). Close the launcher window first, because an open window writes its old settings back:
  1. `python tools/install_gtmod.py` packs `dist/goudatry-<version>.hmod`, installs it as
     `<GTmod>/horizon-native-mods/goudatry.hmod`, and turns it on (`mod.goudatry:true` in `horizon-mods.txt`).
  2. `horizon-launcher native-build --instance gtmod` builds the installed mods.
  3. `horizon-launcher --json instance list` confirms GTmod plays the new `native-11cd443-*` version.
- **Don't** build with `native-build "<this folder>"`. That builds the folder without installing the mod,
  so pressing Build or updating in the launcher later silently drops it.
- Note: the launcher's "Installed mods" tab lists only browser and GitHub installs. The in-game Mods screen lists goudatry.

## Releases (how Jace and other players get goudatry)

The repo is public, and each version is a GitHub release with the `.hmod` attached.
- **Players install once:** launcher → Mods → **Add from GitHub** → `https://github.com/jackfynn230-sudo/goudatry-horizon`, then Build.
- **Players update:** the launcher's GitHub-mod update (`horizon-launcher mods update-github goudatry`), then Build.
- **Publishing a version** happens from merged, pushed `main`, with the launcher window closed:
  `python tools/release.py minor --notes "what changed / what to test"`. Use `patch` for fixes.
  - It bumps the version, commits and pushes, packs that exact commit, tags it and publishes the release.
  - It then installs the same file into GTmod and rebuilds it, so Jack and Jace play the same version.
- Players need the same version to play together, so release after each GTmod build Jack should share.
- The repo is public: commit only with the repo's noreply git config, and never add personal paths or emails.

Lesson from the scout: always write full ids (`goudatry:bandage`); a bare name resolves to `minecraft:`.
