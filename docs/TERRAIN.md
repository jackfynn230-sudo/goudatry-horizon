# Terrain: Wild Overworld for Horizon

A rewrite of GoudaTry's Wild Overworld terrain. It's a clean slate: no old worlds and no compatibility. Only the creative decisions, textures and models carry over. The full audit and plan are in the Java project at `goudatry-worktrees/standalone/TERRAIN_HORIZON_PORT_AUDIT_20261211.md`.

The Nether belongs to Juiceter, so only the Overworld (and later the End Gate) is ours. Effects must be 3-D meshes, and everything must be server-authoritative.

Cities: GoudaTry's metropolises reshape this terrain through `city::grade`; see [CITIES.md](CITIES.md).

## World data pack (Dec 12): how a Wild Overworld world starts

Horizon reads noise settings only from a **world's own data packs**, never from a mod's `data/` folder (found Dec 12 from its logs, its prepared bundle and `horizon_mod_host.dll`). The mod's data still brings the biomes, tags and structures, but `goudatry:wild_overworld` (and with it our surface rules and noises) never loaded, so no Wild Overworld world could start after the far-terrain pass (`f857c3b`): world load crashed with `missing noise settings goudatry:wild_overworld`. The Dec 11 world loaded only because it used the old mod chunk generator `goudatry:wild`, which needs no noise settings. The SDK does allow our density function types in a data pack's noise settings.

So the worldgen ships as a data pack, `goudatry-worldgen.zip`: the noise settings, our noises, the surface rules, and the dimension type (26.3 data format 121). The World Type preset stays in the mod's data only: Horizon lists it from there and logs a pack copy as "files the generator does not read". `tools/install_gtmod.py` builds it from the same commit as the mod (`dist/goudatry-worldgen.zip`, its description naming the commit) and:

- puts a copy in the instance's `new-world-datapacks` folder (`%APPDATA%/horizon/instances/gtmod/new-world-datapacks/`), where Horizon's Create World screen offers it under Data Packs (play-tested Dec 12: it shows there, and the world gets it);
- installs it into every world of the instance whose saved world settings name `goudatry:wild_overworld` (or that already has it), enabled as `file/goudatry-worldgen.zip` in the world's `datapacks.json`, and replaces it there on every install so worlds keep pack and mod in step.

A world keeps its pack, so it's one step per new world. A server needs the zip in its world's `datapacks` folder. `tools/release.py` doesn't ship the pack yet; it must before a terrain release to Jace.

**Play-tested Dec 12 (build `native-11cd443-3e7fa6419b3d`, main `89a88d6`):** a new world with the pack and World Type **Wild Overworld** starts. The tall dimension type is accepted from the pack: the saved chunks hold sections -64 to 95, Y -1024 to 1535, and the "keeps the vanilla build height" warning is gone. Jack confirmed it works; the ground pass's look and far terrain are still to report (questions below).

**Pack-only installs.** A change only to the pack's files (surface rules, our noises, noise settings, dimension type: what `tools/gen_terrain_data.py` writes there) needs no `native-build`: `python tools/install_gtmod.py --worldgen-only` puts the new pack in `new-world-datapacks` and every Wild Overworld world in a few seconds, and the build Jack is testing (injuries, combat) stays as it is. It refuses if the commit changes anything else in the mod against the installed `goudatry.hmod` (Rust code, biomes, tags, assets): the pack calls our density functions and reads our biomes, so those need the full install and build. Worldgen only changes in chunks not generated yet: look at new ground, or make a new world. The installed `.hmod` then keeps old copies of the pack's files, which Horizon doesn't read; the next full install refreshes them.

## World raised (Dec 13)

Built from main `a4a9fe0` as `native-11cd443-39a42bae28fb`. It needs a new world.

**Why.** Horizon's far terrain draws land nobody has visited from the generator's own fluid picker, which is hard-coded: water below sea level, but lava below `min(-54, sea level)`. Our deep sea floors went down to about Y -950, so distant deep ocean showed lava under the water. The `goudatry:wild_water` structure fixed that in generated chunks only. Jack chose to raise the whole world rather than make the oceans shallower.

**What changed.**
- **The world** is Y -1024 to 2032 (height 3,056, a multiple of 16; the top block is 2031, the game's own limit). It was Y -1024 to 1536.
- **Sea level** is 700 (was 96). The land is raised by 604 (`geography::RAISE`).
- **Absolute heights** move with the land. Every height the design gave as an absolute Y is now written `y(N)` or `yf(N)` in code, "Y N in the old world", so the Java-derived numbers stay readable. Heights already measured from the sea, from the local ground or from the world's floor or top didn't need to change. The ones that moved:
  - the snowline (old 750) and the Cloud Highlands' raised snowline (old 1,210);
  - the glacial troughs' height ramp;
  - every region's site window;
  - the volcano sites and cone cap;
  - the waterfall, gully and riparian heights;
  - the cave-biome bands: lush above Y 124, deep dark below Y 84;
  - the ancient city's start, now Y -276 to -16;
  - the ore ceilings and the deepslate line, now Y 604 for the ores, the blobs and the surface rules' deepslate gradient;
  - the regions' banded rock;
  - the reef crests, lagoons and sea tunnels of the tropical atolls;
  - the deep basins' target, now Y 154;
  - vanilla's carvers, which our biomes now take as raised copies;
  - every vanilla placed feature our biomes name that sits between absolute heights. `tools/gen_terrain_data.py` finds them itself (no hand list) and gives our biomes `goudatry:` copies with every `absolute` anchor raised by 604; `above_bottom` and `below_top` anchors stay at the world's floor and top, as for the carvers. That's 25 features:
    - amethyst geodes, up to Y 634 (old 30);
    - monster rooms (dungeons), the upper ones from Y 604 (old 0) to the top, the deep ones up to Y 603;
    - all cave decoration: the lush-cave, dripstone and deep-dark features, glow lichen, clay and the magma on sea floors. It now spans the whole band its biomes reach (`caves.rs` `cave_biome`): lush caves Y 125 to 1,988, dripstone caves Y -980 to 1,988, the deep dark Y -980 to 83. Glow lichen and sea-floor magma, in every biome, span the world's floor to Y 1,988 (20 under the peak cap). Vanilla's range was Y -64 to 256, so each count is multiplied by the new span over vanilla's 321 blocks (x3, x6 or x9; an extra `minecraft:count` in front, since one count stops at 256). That keeps vanilla's attempts per block;
    - jungle vines, now from our sea (Y 700) to Y 1,444 (old 840: the highest jungle ground, 140 under a snowline of at most old 930, plus its tallest trees), count x20 for vanilla's density (127 per chunk over its Y 64 to 100);
    - blue ice in frozen seas, Y 634 to 665;
    - infested stone, up to Y 667;
    - water springs, up to Y 796;
    - underground lava lakes, from Y 604 up;
    - fossils, from Y 604 up and up to Y 596.

    Lava springs (`spring_lava`, `spring_lava_frozen`) have no absolute anchor (floor to 8 under the top), so they needed nothing;
  - vanilla's trial chambers: our copy `goudatry:trial_chambers` starts at Y 564 to 584 (old -40 to -20), with its own set salt and vanilla's pieces, spacing and spawns. Its biomes are `goudatry:has_structure/trial_chambers`, built from vanilla's tag; vanilla's chambers no longer list our biomes. Seas still don't get them, and now neither does the Colossal Arctic (a deep-sea province that had slipped in);
  - the ocean monument, rebuilt on the real sea floor (see "Ocean monuments" below).
- **Our raised structures on explorer maps.** Cartographers' monument and trial chamber maps (`#minecraft:on_ocean_monument_maps`, `#minecraft:on_buried_trial_chambers_maps`) also list ours.
- **"Minecraft: Trial(s) Edition".** The advancement (`pack/data/minecraft/advancement/adventure/minecraft_trials_edition.json`, copied from the jar) has a second criterion for `goudatry:trial_chambers`, in the same `requirements` group, so entering either chamber grants it. Horizon refuses vanilla-namespace files in a mod (only tags and atlases), so it lives under `pack/`, which `install_gtmod.py` puts in the world pack without the prefix; worlds without the pack keep vanilla's advancement.
- **Ruined portals in mountains** (see "Mountain ruined portals" below).
- **The data pack** (`tools/install_gtmod.py` `PACK_DIRS`) also carries the raised carvers and placed features, in case a world reads them only from its packs.
- **The soft sea floor.** No sea floor, and no void, opens below Y -48, 6 blocks above the lava line.
  - The geography squeezes any floor deeper than Y -40 into the 8 blocks below it (`geography::soft_floor`, an exponential knee).
  - `Landforms` cuts every void run at Y -48 and keeps the reshaped floor there or higher.
  - Open ocean, up to 697 deep with its floor at Y 3, keeps its full depth. Trenches, deep canyons, hadal rifts and brine pockets lose theirs below Y -40. Jack accepted that.
  - The deepest features had depth gates that can no longer be reached: brine beds over 750 deep, hadal rock over 830, nodule fields, diamond pockets, riftstone lodes. They were lowered to 690-725, so they still appear in the deepest seas.
- **Mountains lose a little headroom.** The top of the world rose by only 496 against the land's 604, so the peak cap (`MAX_Y - 24`, Y 2008) is about 108 blocks lower relative to the sea than before. Only the very highest ridges and cloud shoulders reach it.
- **Clouds.** The dimension type's `minecraft:visual/cloud_height` is measured from the world's floor (`min_y`), not from Y 0. That's confirmed by Jack's observation: with the old value 1024 the clouds sat at about Y 0, below the land, and he saw them through the ocean and past the loaded chunks. It's now 2024, putting the clouds at about Y 1,000, 300 blocks above the sea.
- **The deep-sea lava fill** (`water.rs`, from `biomes::LAVA_LINE`, vanilla's real -54) never triggers now. It stays as a cheap guard.

**Existing Wild Overworld worlds won't match.** Their saved chunks and their dimension height are the old ones, so Jack needs a new world, with the new data pack.

Checked with `cargo check` and the generator only; not play-tested. The question for the play-test is whether far terrain over the deep ocean now shows water down to the sea floor with no lava, and whether the clouds sit around Y 1,000.

**What's left at absolute heights** (audited Dec 13 from the 26.3 jar). The generator raises every vanilla placed feature with an absolute anchor, so none is left in our biomes. Cave decoration and jungle vines also span their biomes' full height (above). The cave bands are numbers in the generator (`CAVE_BANDS`, `CAVE_TOP`, `SURFACE_BANDS`); keep them in step with `caves.rs` and the snowline.
- **Structures:** mineshafts and strongholds are placed relative to sea level (anywhere from 10 below it down to the world's floor), so they follow the raise; mineshaft pieces skip water, so under the deep sea they sit in the rock as vanilla's do. Ruined portals "in a mountain" pick Y 70 up to the ground, a height in vanilla's code (`RuinedPortalStructure`); ours now use our own type (below). The other ruined portals work at the new heights: on the surface, the sea floor and half-buried they follow the ground, and "underground" (half the standard ones) picks the world's floor + 15 up to the ground, as vanilla's does. Buried treasure, shipwrecks, ocean ruins, villages, outposts, camps, trail ruins, temples, igloos, huts and mansions all follow the ground (heightmaps).

## Mountain ruined portals (Dec 13)

Built from main `84f8e19` as `native-11cd443-9a4ed780e4d5`, with the full-height cave decoration and the Trial(s) Edition fix. It needs a new world.

Vanilla's mountain ruined portal (`minecraft:ruined_portal_mountain`) is half on the surface, half "in a mountain": from Y 70 (in code) up to the ground. In our mountains (up to Y 2,000) that buried it about a thousand blocks deep. Now:
- **Its biomes** are `goudatry:has_structure/ruined_portal_mountain`, built from vanilla's tag (a moved tag, like the trial chambers'). Like the underground structures, the steep cliff and scree grounds get them. Vanilla's tag names `#is_badlands`, `#is_hill` and `#is_mountain`, so our copies leave those three tags. Every tag that names them lists our copies itself, as `is_ocean` does for `is_deep_ocean`. Other vanilla data naming them uses `#goudatry:<tag>`, which holds vanilla's tag and our copies: the striped wolf's spawn condition (`pack/data/minecraft/wolf_variant/striped.json`, world pack only, like the advancement) and the ragdoll's wolf-variant lookup (`src/ragdoll/server.rs`).
  - As a side effect, pillager outposts no longer start on our mountains' cliff and scree grounds or the cosmic regions there. They had been reaching them through `#is_mountain`, past the rule that keeps surface structures off steep ground.
- **The surface half** is a copy, `goudatry:ruined_portal_mountain`: vanilla's type with only its `on_land_surface` setup.
- **The inside half** is `goudatry:ruined_portal_mountain_inside`, our type `goudatry:mountain_portal` (`src/terrain/portal.rs`). The floor is uniform from Y 674 (old 70) up to the lowest ground over the footprint, minus the air pocket and 8 blocks of rock. If the ground is too low for that, the floor goes as high as it can. The portal always sits inside the mountain.
  - Horizon's worldgen can't place vanilla's templates, so it is our own ruin in their style, in vanilla's air pocket. It has an obsidian frame (4x5; one in 20 is a giant 7x10), standing or (one in 4) fallen. About 15% of the frame is crying obsidian, and about 12% has broken off to lie on the floor. The floor is netherrack, thinning out, with magma and one or two gold blocks. There is stone-brick rubble (a fifth mossy, a fifth cracked) and a chest with vanilla's `chests/ruined_portal` loot.
- **Both halves** share one set, `goudatry:ruined_portals_mountain`: vanilla's spacing 40 and separation 15, our own salt, weights 5 and 5 (vanilla's 0.5 and 0.5).
- **Checks:** `cargo check` and the generator only; not play-tested. The play-test question is whether portals turn up inside mountains (in a cave-like pocket under 8+ blocks of rock) and on mountain surfaces.

## Ocean monuments (Dec 13)

Built from main `09b4db9` as `native-11cd443-02328e110293` (with every absolute-height feature raised). It needs a new world.

Vanilla's monument is built in code with its base at Y 39 (the top just under vanilla's sea at 63), with no template or jigsaw pieces a data pack could move. After the raise, Y 39 is inside our sea floors, so vanilla's is turned off in the Wild Overworld and **`goudatry:ocean_monument`** (type `goudatry:wild_monument`, `src/terrain/monument.rs`) builds one on the real floor.

- **Turning vanilla's off.** Vanilla's monument finds its biomes through `#minecraft:is_deep_ocean`. The generator keeps our deep seas out of that tag (`INLINED_TAGS`) and lists them in `is_ocean` directly instead, so everything else that names oceans still finds them.
- **Where.** The same set as vanilla's (spacing 32, separation 5, triangular, our own salt), in our four deep-sea copies (`goudatry:has_structure/ocean_monument`, from vanilla's tag). A candidate chunk gets a monument centred on it when its whole 58x58 footprint is open sea (sampled every 8 blocks), the floor varies by at most 12 blocks, and at least 6 blocks of water stay over the roof. Our seas are bigger than vanilla's, so there are more monuments per world, at vanilla's spacing.
- **On the floor, never buried.** The base sits on the highest sampled floor. Anything inside the building's volume is replaced by prismarine or water, the brick pillars reach down to the floor (up to 96 blocks), and five rings of water around it cut back any floor rising beside it, as vanilla's do.
- **What.** Vanilla's layout and size, written from vanilla's `OceanMonumentPieces`: 58x58 and 23 tall; two front wings with an elder guardian's chamber each (the two designs); the arched entrance channel and front wall; the stepped side, back and roof tiers; the penthouse with the third elder guardian; inside, a 5x4x2 grid of rooms plus 3x2 on top, with doors pruned at random so every room still reaches the entry, merged into double rooms, wet-sponge rooms, and the 2x2x2 core with eight gold blocks. Every hollow is water. It's a faithful reconstruction, not a byte-exact copy; the rooms' furnishings are simplified.
- **Mobs.** Vanilla's spawn overrides stay: guardians spawn in its whole box. The three elder guardians are placed as persistent entities with the chunk that holds them, finished by the game like structure mobs.
- **Order.** It places in the `strongholds` step, after `wild_decor` (`surface_structures`), so no kelp or reef from the sea floor's decoration cuts into it.

All worldgen, pure in seed and position, so it works on servers. Checked with `cargo check` and the generator only; not play-tested. For the play-test: `/locate structure goudatry:ocean_monument`, then check that it sits on the floor, is full of water inside, and has its elder guardians and gold.

## World spawn on land (Dec 13)

Jack asked that the world spawn is never in an ocean. About 60% of the Wild Overworld is sea.

**First try (`f11dd1a`, build `native-11cd443-813587e2212c`) didn't work.** Jack's new world "New World (1)" (seed -2652917950584030663) still spawned at (8, 64, 8), where chunk (0, 0) is water from Y -64 to 95. Two causes, the second confirmed:
- the backup hook (below) moved nothing, and mods have no log, so the failing step is unknown;
- the game's own spawn search had nothing to go on: the noise settings' `spawn_target` was empty, so it took (0, 0).

**Fix (Dec 13):**
- **The game's own spawn search now looks for land.** In 26.3 `spawn_target` names density functions by registry id with the range wanted. A new density function type, `goudatry:wild_land` (`density::land`), is -1 under any water and in volcano calderas, else the height above sea level over 32 blocks, clamped to 1. It's registered as `data/goudatry/worldgen/density_function/wild_land.json`, which now ships in the world pack. `spawn_target` is `[{"goudatry:wild_land": [0.2, 1.0]}]`: dry ground about 7 blocks or more above the sea.
- **Backup, `src/terrain/spawn.rs`:**
  - When the server starts (and on the following ticks if the spawn isn't chosen yet), it checks the spawn column against the terrain model.
  - If the column is wet, it searches outward in rings 32 blocks apart, up to 8,192 blocks, for the nearest column that is dry, at least 2 blocks above the sea, outside volcano calderas and level with four points 12 blocks around. Then it moves the world spawn there, as `/setworldspawn` does.
  - It recognises a Wild Overworld by its dimension's height (Y -1024 to 2032 since the Dec 13 raise; it reads `MIN_Y`/`MAX_Y`), or else by asking the generator for `#goudatry:wild` at the spawn.
  - It loads no chunks.
- A spawn already on land stays put. A spawn moved by hand into water is moved back to land at the next start. An existing world whose spawn is wet gets moved at its next load, but the search change only helps new worlds.

Checked with `cargo check` only; not play-tested. Built into GTmod as `native-11cd443-38d0bd11c76d` (main `7d592b9`), with `/wildlocate` below.

## `/wildlocate`: biomes tens of thousands of blocks out (Dec 13)

Vanilla's `/locate biome` stops at 6,400 blocks, too short for this world's huge biomes and rare regions. `/wildlocate <biome> [radius]` (op level 2, `src/terrain/locate.rs`) searches the terrain model with the world seed, using the same functions as the biome source, so it loads and generates no chunks:

- `<biome>`: a biome name without its namespace; the chat box completes every one. Ground variants count too: `plains` also finds `plains_cliffs`. A region name alone (`grand_canyon`) finds any of its biomes.
- `[radius]`: in blocks, 60,000 by default, at most 100,000.
- It runs on its own thread, one search at a time, and answers in chat with the position, the distance, how long it took and a `/tp` line. A cave biome (lush caves, dripstone caves, deep dark) gets an "under X Z, about Y" answer instead of a `/tp` into rock.
- Grid spacing: 32 blocks near you, widening with distance to 192 blocks from about 37,000 out. A biome much narrower than the spacing far away can be missed. Cave biomes are checked every 48 blocks down each column.

Checked with `cargo check` only; not play-tested. Search time at 60,000 blocks isn't measured.

**Cities (Dec 13).** `/wildlocate city [radius]` finds the nearest GoudaTry city, and `/wildlocate city <landmark> [radius]` the nearest city with that landmark: `airport`, `airport_bridge`, `casino`, `depot`, `doofenshmirtz`, `empire_state`, `hospital`, `launch_complex`, `opera`, `port`, `space_needle`, `stadium`, `stark_tower`, `star_labs`, `suspension_bridge` or `zoo` (the chat box completes them). Same radius, thread and op level as a biome search. The code is `src/city/locate.rs`; see `docs/CITIES.md`. The answer gives the city centre, the distance, the city's landmarks and a `/tp` to a street: a crossing near the centre, or just in front of the landmark. Built from main `655334f` as GTmod `native-11cd443-9c28069c4771`; not play-tested.

## The full terrain port (Dec 12 on)

Jack's call (Dec 12): put every terrain feature in before the next play-test. `docs/TERRAIN_INVENTORY.md` lists what the Java terrain has that the port still lacks, and splits it into nine passes: foundations, geography, vegetation, water life, caves, landmarks, the End Gate and two runtime passes. Each pass is committed and built into GTmod as it lands.

### Pass 4: water life, ice and scenes (Dec 12), built into GTmod

Built from main `f2a1386` as `native-11cd443-4f55631d7117`.

- **Sea life** (`flora/`):
  - `kelp.rs`: kelp, with giant kelp forests 30 to 60 tall in temperate seas.
  - `seagrass.rs`: seagrass and tall seagrass.
  - `sea_pickle.rs`: warm-sea pickle colonies.
  - `coral.rs`: coral mounds, tables, branches and towers on the atoll reefs and warm shelves, with fans; dead coral deep down.
  - `floor_accents.rs`: kelp columns, seagrass tufts, rubble and reef knolls.
  - Vanilla's warm-ocean coral stays beside ours, as in Java.
- **The deep sea** (`ocean/abyss/`, a `Features` after the geology):
  - black-smoker chimney forests with magma seals and sea-lantern windows;
  - monolith groups;
  - abyssal starfields;
  - lantern stalks;
  - twilight sponge tubes;
  - polar rock gardens under the giant icebergs;
  - Java's ocean resources: abyssal mineral nodules, buried, seam and vent ore pockets with clue patches, riftstone lodes.
  - Two new blocks (`blocks/ocean.rs`):
    - `abyssal_mineral_nodules`, with no item;
    - `abyssal_riftstone`, which drops itself for now. Java dropped raw riftstone.
  - The geology's crystal shards now carry an amethyst cluster on their tips.
- **The arctic** (`ocean/arctic/`, a `Features` of exact ice bands):
  - **Colossal Arctic giant icebergs:** families of a giant, medium bergs and shards on a 264-block grid. The hulls have arches, galleries, a skyline crevasse, and flooded keel passages and vaults lined with blue ice.
  - The fractured shelf, coast pack and floes, and snow drifts and pressure ridges on the crowns.
  - Vanilla-shaped icebergs in frozen seas, using a bit-exact `java.util.Random`.
  - Ice spikes and packed-ice patches (`flora/ice_spikes.rs`).
  - Java's glacial seracs and crevasses only served the floating continents, which Java had switched off, so they stay out.
- **Scenes** (`flora/`):
  - `lava_pool.rs`: surface lava pools with basalt rims on plains and meadows.
  - `ruins.rs`: rare ruined stone-brick towers.
  - `wet_margins.rs`: bank and region plants at water edges.
- **Stone blobs** (`ores.rs`): granite, diorite, andesite, dirt and gravel through the whole stone column, and tuff, gravel and calcite in deepslate. They are measured from the ground, like the ores, and vanilla's blob features leave every copy.

Not done:
- Expedition wrecks with survey-book loot.
- Chimney smoke, which needs a mesh effect.
- Locate targets.
- A giant iceberg hull reaching into a chunk whose centre is land gets no ice there; this is rare.

### Pass 3: vegetation (Dec 12), built into GTmod

Built from main `031974a` as `native-11cd443-9548fd94230a` (410 s).

Every vanilla tree, plant and patch on the land is now ours: 29 families in `src/terrain/flora/`, registered in `FAMILIES` (giants, then trees, then ground cover). Each one's vanilla features leave the biome copies through `BASE_STRIPS` in the generator.

- **Giants:**
  - Titan Redwoods (3x3, 6x6 and 8x8 trunks, 85 to 200 tall, on a 32-block grid) and their ground (`redwood.rs`, `redwood_ground.rs`): boulders, nurse logs, tree ferns, juveniles, moss and podzol.
  - Cloud Canopy giants (`cloud_canopy.rs`): buttresses, limbs, three-deck crowns, epiphytes, hanging moss, vines.
  - The two provinces carry no vanilla vegetation at all (`BARE_PROVINCES`), as in Java.
  - Shapes are built once per tree and cached (`giants.rs`).
- **Conifers and cold trees:** taiga spruces and pines, old growth with 2x2 giants, fallen spruces and podzol caps, snowy, grove and windswept trees, and the mushrooms and podzol under conifer crowns (`taiga_fungi.rs`, which adds to vanilla's taiga mushrooms).
- **Broadleaf:** woodland oaks and birches with nests and litter, tall birch, dark forest with huge mushrooms, open-land trees (plains, meadow, flower forest, wooded badlands), cherry, pale garden with natural creaking hearts (no creaking), pale moss, forest rocks.
- **Habitat scenes:** young pines and broadleaves, boulders, fallen logs and stumps in the Shattered Highlands, Karst Cenotes and Fungal Chasm; the one family that places on region columns.
- **Warm and wet:** jungle (sparse and dense cohorts, 2x2 megas, cocoa, vines), bamboo with podzol, forked acacias, mangroves with roots in the water and hanging propagules, swamp and bank oaks, the mushroom fields' giant and small mushrooms.
- **Ground cover:** grass and fern patches, the meadow and glade patches, flowers with every Java palette, petals, wildflowers, sunflowers, leaf litter, firefly bushes, berry and dead bushes, dry grass, pumpkins and melons, cactus and sugar cane, lily pads.
- **Support check (`decor.rs`):** a plant run is written only if the block under it can hold it (grassy, sandy, clayey or gravelly by plant) or is the same plant. A plant whose predicted ground turned out to be stone is skipped instead of popping off.

Not done:
- Saplings still grow vanilla trees. The giants expose `RedwoodTree::grown` and `CanopyTree::planted` for the runtime pass.
- Bee nests are empty: runs can't write block entities.
- Ground is predicted from the biome and its ground class, not read, so trees can land on a surface-rule patch of another block.
- The habitat scenes have no cave-route veto until caves are ported.
- Watch chunk speed in mangrove, bamboo and giant forests.
- Exact tree spots differ from Java; shapes, sizes, odds and biomes are Java's.

### Pass 2: geography and provinces (Dec 12), built into GTmod

Built from main `1e6b154` as `native-11cd443-98f34e912f7e` (235 s).

The land itself changed, so rivers and region sites moved wherever it did.

- **Cloud Highlands** (`geography.rs`): wet temperate uplands lifted 340 to 1,210 blocks above the sea, about 8% of the land. The snowline rises to 1,210 inside them, so they stay green.
- **Waterfalls and cascades** (`drainage.rs`): steep, wet upland streams get 2 to 7 lips. One main fall takes most of the drop; the rest are cascades of up to 9 blocks. Each has a widened plunge pool, and the curtain is falling water (`water.rs`).
- **Volcanoes** (`volcanic.rs`): dormant cones on an 8,192-block grid (radius 780 to 1,300, 380 to 620 high), with calderas and lava lakes. Their ground is magma at the core, then blackstone, basalt, and an ash ring at the edge.
- **The sea floor** (`ocean/`):
  - `geology` adds:
    - rises and plateaus;
    - submarine trunk canyons with tributaries, stepped walls, three rock bridges each and flooded terrace caves, two of them crystal caves;
    - deep basins, hadal rifts and brine pockets;
    - polar ridges and scours;
    - bed materials by kind (gravel, clay, tuff, mud, basalt, blackstone, soul soil for brine).
  - `tropical` adds carbonate atolls in warm seas: a reef rim just under the sea, a sandy lagoon, a blue hole 220 to 470 deep with crossed galleries, sometimes a sea tunnel, and flooded limestone grottos with calcite ribs and luminous mounds.
- **Mystical pools** (`landforms/mystical.rs`): small contained freshwater pools in the Starfall, Tempest, Eclipse, Aurora, Cometveil and Resonant provinces. Violet Drift's lakes sit on its terraces instead.
- **Wet-margin scenes:** gravel bars and fallen oaks along the Grand Canyon's river; driftwood and basalt or blackstone rocks on the Storm Coast. The Shattered Highlands' cavern shells stay out: the banded rock already reaches the cavern walls.
- **Biome families** (`biomes.rs`, the generator):
  - 33 new biomes:
    - mangrove swamps, cherry groves, old-growth pine and spruce taiga;
    - the habitat variants in warped 2,048-block cells: mushroom fields, flower, old-growth birch and windswept forests, sunflower plains, ice spikes, snowy taiga, sparse jungle, savanna plateau and windswept savanna, the three badlands, windswept and gravelly hills, frozen and stony peaks, snowy beach;
    - cold and lukewarm oceans;
    - the provinces Titan Redwood Valley, Cloud Canopy Highlands and Colossal Arctic;
    - four volcanic caldera biomes.
  - Each land family has ground variants.
  - Their surfaces include badlands terracotta bands, mycelium, mud, podzol, moss, packed ice, the volcanic rocks, and river clay patches.
  - Their vegetation is still vanilla until pass 3 replaces each family.

Not done:
- the locate targets for the new sea features;
- the atolls aren't kept clear of the geology's caves yet;
- the regions don't avoid volcanoes yet, as Java's did;
- the Cloud Canopy sky is the Java green, worth a look.

### Pass 1: foundations (Dec 12), built into GTmod

Built from main `bf57ef3` as `native-11cd443-0fea628e3c37` (218 s).

- **Our own blocks**, declared in code through the `blocks` hook (`src/terrain/blocks/`), with the Java textures, models and loot:
  - `regions.rs`: the 17 Starfall, Cosmic and Frontier blocks. The surface rules and the regions' decoration now use them instead of the vanilla stand-ins.
  - `woods.rs`: the 37 Redwood and Cloud Canopy blocks (logs, wood, leaves, planks and the wooden family, plants, saplings) and their recipes. Saplings still grow the vanilla spruce or oak until the vegetation pass gives them the giant trees.
  - `wild.rs`: the geyser vent, cairn brazier, spring stone, quicksand, sinking mud, thin ice and loose scree, the Kryptonite crystal and the 14 End Gate blocks. They are blocks only for now; their behaviour comes with the runtime and End Gate passes, as each block's doc notes. The hazards are safe as plain blocks (quicksand and mud slow you like soul sand, thin ice doesn't melt).
- **The decoration engine** (`src/terrain/flora/`, `decor.rs`): `goudatry:wild_decor` now runs in every biome. Flora families (pass 3) plug in as modules with jittered tree sites, whole-or-absent footprints across chunk edges, and placement kinds (only into air, water, soil or soft plants), so trees no longer eat terrain. Each chunk's runs are worked out once and cached.
- **Biome data** (`tools/gen_terrain_data.py`):
  - The region biomes no longer carry vanilla vegetation that clashes with their own: no pale oaks in Starfall, no vanilla huge mushrooms in the Fungal Chasms, no vanilla cacti in the dunes and canyon, and so on.
  - The region biomes take the Java colours, climate and spawns.
  - Strip lists for all 34 Java vegetation families are ready. Each family's list is switched on when that family is ported.
  - The generator checks every block, feature, rule and spawn before writing.

Known: the Redwood and Cloud Canopy leaves use a vanilla leaves template, so they drop vanilla's falling-leaf particles (Java turned those off; there's no SDK switch for it yet).

## Status: 3-D shapes and decoration pass (Dec 12), built into GTmod, awaiting play-test

Each region can now name, per column, three things beyond its height (`landforms::Features`):

- **Solids**: runs of extra solid ground (arches, bridges, floating terraces, sea stacks). The density function `goudatry:wild_solid` turns them into land, so far terrain shows them and the surface rules dress them like any ground.
- **Voids**: runs of air (caverns, galleries, reef rooms, drowned vaults). The density function `goudatry:wild_air` cuts them out, and below sea level they flood.
- **Details**: runs of named blocks over the column's top (trees, boulders, rings, fins, crystals, lava pools), placed by the structure `goudatry:wild_decor` in the `surface_structures` step. It starts in region-biome chunks, and in ocean chunks for the reefs and vaults.

The noise settings' final density is now `add(min(max(land, wild_solid), wild_air), beardifier)`. Both new terms are exact per block, outside the cave interpolation.

| Region | Solids | Voids | Details |
|---|---|---|---|
| Grand Canyon | | | Dead bushes, bench cacti, scrub oaks |
| Primeval Basins | | | Tree ferns (up to 42 high, mangrove-root buttresses), fallen jungle logs, azalea and fern cover |
| Stone Spires | | | Short grass, small oaks |
| Thermal Terraces | | | Calcite ridges (the Java wet-margin scene) |
| Storm Coast | Sea arches (116-152 span, 55-79 over the sea at the crown), lobed basalt stacks | | Basalt caps |
| Fungal Chasms | | Wall grottos | Giant red and brown mushrooms, grotto moss, shroomlights, berried vines, froglights; fern and mushroom cover |
| Dune Seas | | | Leaning oasis palms, cacti, dead bushes |
| Shattered Highlands | Two rock bridges over the gorge (half-span 150, keel underside) | Three caverns (radius 47) and linking tunnels | Boulders, ferns, grass |
| Karst Cenotes | | | Azalea groves, wind-bent cliff spruces, ferns, grass, moss carpet |
| Starfall | | | The suspended obsidian halo and amethyst star, amethyst ejecta, eyeblossoms |
| Cosmic | Drift's four floating terraces | | Tempest ring, pad and fulgurite spires; Drift lakes, crystals, hanging roots and spiral causeway; Eclipse spring, trees and tulips; Aurora opal arch, lens and clusters |
| Frontier | | | Cometveil blue-ice arches, floating froststone ring with comet tail, frost ribs, snow; Resonant ring, pillars, crystal cross and chiming trees; crystal clusters |
| Ocean passages | Reef rib arches; drowned-vault shells and stonework | Reef rooms, shafts and tunnels; cathedral chambers, alcoves, shafts and tunnels | Calcite ribs and sea-lantern tips, tuff columns and mounds, vault banding |
| Moonwake | Basalt arch crown and feet | Upper stream gallery, skylight shaft, flooded bypass | Gallery shelves, froglights, stream beds and terraced stream water, seep; pool rims, sea pickles, seagrass, boulders, moss and azalea |
| Thunderroot | | | Spruce shelters with copper and lightning rods, smooth-basalt standing stones, log crosses, ferns |
| Hollowmoon | | | The two calcite and sandstone arches, calcite boulders with amethyst cores, grass |
| Ember Orchard | | | Pit lava, dark-oak and cherry-leaf groves with glow-berry branches, blackstone boulders |
| Mirrorglass | | | Three glass fins (calcite, light-blue glass, amethyst), seagrass, ferns |

Notes:

- Custom blocks use the same vanilla stand-ins as the surface rules. The Eclipse bark and leaves stand in as birch wood and pale oak leaves.
- **Water checks:** the regions see only the plain geography, not the river-carved ground. Decoration skips rivers by comparing the column's real top with the region's own ground, so a stone or fern can still land on a river bank or bed.
- **Left out:**
  - the shared Java wet-margin scenes (canyon gravel bars, storm-coast driftwood);
  - the ocean canyon bridges (the submarine canyons aren't ported);
  - the Shattered Highlands' banded-rock shells around caverns;
  - the runtime effects (low gravity, storms).
- The decoration structure recomputes each column's runs. Watch chunk generation speed in the regions.

Built from main `4e0101b` as `native-11cd443-daf54a4baab9` (44 s), with the worldgen pack installed in new worlds and the Wild Overworld world "New World".

Play-test: in each region, do the shapes stand where they should, the decoration sit on the ground rather than floating or buried, and far terrain show the arches, bridges and terraces? Any data pack error at world creation would name `structure/wild_decor.json` or the noise settings.

## Status: regional landforms pass 2 (Dec 12), built into GTmod, awaiting play-test

The second generation of the Java regions, chained after the first ten in the Java order. Their surfaces take priority over the first ten's: Moonwake, then Thunderroot, Hollowmoon, Ember Orchard, Mirrorglass, Frontier, Cosmic.

| Region | Module | What it is |
|---|---|---|
| Cosmic | `cosmic.rs` | Four kinds of 850-1,200 block region on a 12,288 grid: Tempest Crown (a dome up to 290 high with crags), Violet Drift (sunken swells), Eclipse Gardens, Aurora Reach (24-block terraces); mineral spots |
| Frontier | `frontier.rs` | Two kinds of 1,100-1,450 block region on a 16,384 grid: Cometveil Tundra (froststone with a snaking trough up to 70 deep) and Resonant Wilds (moss and crystal); a levelled plaza at the centre |
| Ocean passages | `ocean_passages.rs` | Reef swim tunnels: rooms, shafts and tunnels under warm reefs. Only their openings (shaft pits, craters) show, since the column holds no enclosed voids |
| Moonwake | `moonwake.rs` | A coast of basalt, shale, moss and shingle around a sea channel, with rock pools |
| Thunderroot | `thunderroot.rs` | A basalt escarpment ridge with a winding trail, landings, copper seams and tarns |
| Hollowmoon | `hollowmoon.rs` | Limestone and chalk highland bowls with a track and pools |
| Ember Orchard | `ember.rs` | Smooth-basalt and ash hills with a trail, grass patches, magma rings and two pits |
| Mirrorglass | `mirrorglass.rs` | Tuff hills with a trail and five mirror pools ringed with calcite shingle |

That makes 67 region biomes in all. Cosmic and Frontier each copy a vanilla base per kind (stony peaks, cherry grove, pale garden, meadow; ice spikes, flower forest); the rest copy stony shore, windswept hills, meadow, savanna and meadow.

**Stand-in blocks.** The Java regions' own blocks don't exist yet, so vanilla blocks stand in:

| Java block | Stand-in |
|---|---|
| tempest stone | deepslate |
| charged fulgurite | tinted glass |
| drift stone | purpur |
| anchor crystal | amethyst |
| aurora opalstone | prismarine |
| null prism ore | crying obsidian |
| comet froststone | packed ice |
| rime crystal | blue ice |
| resonant crystal | amethyst |

**Left out, for later passes:**
- **Enclosed 3-D shapes:**
  - Moonwake's cave gallery, arch and flooded bypass.
  - The reef rooms and tunnels themselves, and the drowned cathedral vaults.
  - Drift's suspended terraces and causeway.
  - The Aurora opal arch and its floating lens.
  - Cometveil's ice arches and floating ring.
  - Hollowmoon's two arches.
- **Decoration:**
  - Thunderroot's shelters and standing stones.
  - Ember's dark-oak and cherry groves.
  - Mirrorglass's glass fins.
  - Tempest rings and spires.
  - Resonant chiming trees and pillar ring.
- **The pits' lava.** Ember's pits are dry for now.
- **Runtime effects:**
  - Thunderroot and Tempest storms and lightning, which must be 3-D meshes, not vanilla particles.
  - Hollowmoon and Drift low gravity.
  - Cometveil squalls and Resonant pulses.
  - Eclipse's refuge.
- **Mystical pools.**

**Approximations:**
- Site checks read the plain geography, so sites avoid only the sea, not rivers.
- A Java check that a site's ground wasn't already a custom biome is approximated by "no earlier region owns it".
- Several regions keep private copies of the regions they must avoid. This costs time on first site lookups only.

Checked with `cargo check` only (no warnings in terrain code); the generated data was checked: every rule reference resolves, every block exists, and every region biome has its file. Built into GTmod on Dec 12 as `native-11cd443-cb7a2e294b0b` (from main `bc97f45`). Not released to Jace. **Not play-tested yet.**

## Status: regional landforms pass 1 (Dec 12), built into GTmod, awaiting play-test

The first ten of the Java Wild Overworld's regional reshapers (`EpicWorldgenContract`'s column chain), ported to `src/terrain/landforms/`. Each region has its own seeded grid of possible sites. It claims a site only where the plain geography suits it, and reshapes the land after rivers and lakes, in the Java order:

| Region | Module | What it is |
|---|---|---|
| Grand Canyon | `canyon.rs` | A 7 by 4.6 km gorge province on a 12,288-block grid: meandering trunk river, four tributaries, stepped walls up to about 285 blocks, flat-capped buttes; banded terracotta and sandstone walls |
| Primeval Basin | `basins.rs` | Warm, wet fern basins sunk into the land; moss and litter floors |
| Stone Spires | `spires.rs` | Fields of tall rock towers; calcite, andesite, tuff and stone bands |
| Thermal Terraces | `thermal.rs` | Stepped calcite terraces with pools, ochre, yellow and pale crusts. Also holds `RegionLayout`, the Java `EpicNewRegionLayout`, which places the next four |
| Storm Coast | `storm_coast.rs` | Basalt coasts with gravel beaches and rock pools |
| Fungal Chasm | `fungal.rs` | Deep chasms with moss and mycelium rims; calcite, deepslate and tuff bands |
| Dune Sea | `dunes.rs` | Dune fields with red sandstone ribs, salt flats and oases |
| Shattered Highlands | `shattered.rs` | Broken highland gorges; banded rock, soil and scree |
| Karst Cenotes | `karst.rs` | Limestone karst with collapse bowls up to 164 deep and open pools |
| Starfall Basin | `starfall.rs` | Impact craters with regolith, glass and moss |

**Surfaces.** `Landforms::material` picks a region and one of its materials for a reshaped column. The biome source turns that into the region's biome for it, `goudatry:<region>_<material>` (31 biomes, e.g. `grand_canyon_strata`, `dune_sea_oasis`). The data pack's `overworld/regions` rules lay each one's Java blocks (`EpicChunkGenerator.terrainBlock`): the top block and layers near the surface, then a fill or the region's banded rock (`floorMod(y, period)`) down to 12-512 blocks under the surface, so canyon and spire walls show their bands. The recipes are `REGIONS` in `tools/gen_terrain_data.py`, and their names must match each module's `MATERIALS`. Each region biome copies a vanilla biome for colours, mobs and trees (canyon: badlands; basin: jungle; spires: meadow; terraces: savanna; storm coast: stony shore; chasm: mushroom fields; dunes: desert; highlands: windswept hills; karst: sparse jungle; starfall: pale garden) and joins its tags, minus surface-structure tags, like the cliffs.

**Find them:** `/locate biome goudatry:grand_canyon_strata` (or any region's biome) should work, since the biome source picks them.

**Left out, for later passes:**
- Each region's decoration: cacti, palms, tree ferns, giant mushrooms, spires' oaks, karst azalea groves and cliff spruces.
- The true 3-D parts: Shattered Highlands' rock bridges and caverns, fungal grottos, Starfall's glass halo and amethyst star.
- Starfall's runtime effects (low gravity, floating fragments).
- The sky island and volcanic region reservations.
- The second-generation regions (Cosmic, Frontier, Moonwake, Thunderroot, Hollowmoon, Ember Orchard, Mirrorglass, ocean passages).

Starfall's own blocks don't exist yet: tuff stands in for regolith, obsidian for impact glass, pale moss for silver star moss.

**Approximations:**
- Site checks read the plain geography, not the river-carved land, so a site only avoids sea, not rivers.
- Climate gates use our `Climate` fields with the Java thresholds.
- Each region builds its own copy of the regions it keeps clear of, so their site lookups run more than once. That costs time only on the first lookup of each site.

Checked with `cargo check` only (no warnings in terrain code); the generated data was checked: every rule reference resolves, every block exists, and every region biome has its file. Built into GTmod on Dec 12 as `native-11cd443-dceb010fa39d` (from main `0ba6232`). Not released to Jace. **Not play-tested yet.**

## Status: ground materials pass (Dec 12), built into GTmod, awaiting play-test

GoudaTry's own ground, as surface rules, so far terrain shows it too. Vanilla's surface rules can read a block's biome, height, depth under the ground, the water over it, local steepness and named noises, but none of our column data, and Horizon's SDK has no mod rule types. So the column data rides on the biome:

- **Ground classes as biome variants.** Each of the 16 land biomes also comes as `goudatry:<biome>_cliffs`, `_scree`, `_banks` and `_riverside` (64 variants, 92 biomes in all). `biomes::ground` picks a quart's class from the Java Wild Overworld's rules: banks up to 4 blocks past a river or lake edge and at most 3.5 above its water, and on alluvial flats; riverside in the wet band beside rivers; cliffs on slopes over 0.83 (0.46 above 490 above the sea, 0.25 just under the snowline above 660); scree on slopes over 0.28 above 290 and over 0.70 lower down; snowfields above the snowline keep their snow. A variant is an exact copy of its base (trees, mobs, colours, tags, and the name with "Cliffs", "Scree", "Banks" or "Riverside" added), except that cliffs and scree stay out of surface-structure tags (villages, temples, outposts, camps, ruins), so those don't start on rock faces. Trees and grass fail on stone, gravel and sand by themselves.
- **Our own surface rules**, `goudatry:overworld/ground` (generated by `tools/gen_terrain_data.py`, with three patch noises of our own in `data/goudatry/worldgen/noise/`):

  | Ground | What |
  |---|---|
  | habitat soils | grass over dirt with coarse dirt (forests, meadows), podzol (taiga, dark forest, jungles), pale moss (pale garden), mud and clay (swamp), coarse dirt (savanna), snow patches (snowy plains); sand over sandstone in deserts and on beaches; snow with powder-snow drifts (grove, snowy slopes) and packed ice (jagged peaks); stone where locally steep up high |
  | deep soils | on gentle lowland ground (below 210 above the sea), dirt or sandstone 7-16 blocks deep instead of vanilla's 3-6 |
  | cliffs | bare rock with 3-D streaks: andesite and tuff with cobble; calcite and snow ledges in the cold; sandstone, smooth sandstone and orange terracotta in deserts; granite and terracotta in savannas; moss and mossy cobble in jungles and swamps |
  | scree | gravel with stone, cobble and andesite; snowy, sandy or mossy by climate |
  | banks | sand, gravel and clay among the grass; all gravel and sand in the cold and deserts; mud in the wet south |
  | riverside | moss and coarse dirt among the grass (podzol in the cold, mud in jungles and swamps, sand and coarse dirt round desert oases) |
  | river beds | sand, gravel and clay (gravel and sand in frozen rivers); the water structure lays the same mosaic per block |
  | sea floors | within 30 of the surface sand with gravel and clay; to 75 sand and gravel; deeper gravel with clay; sand over sandstone in warm seas; gravel and sand in frozen ones |

  Vanilla's bedrock, ore-vein and deepslate rules stay (the deepslate now starts at Y 604, see "World raised"). Every height is for our sea level (700 since Dec 13; 96 before); vanilla's rules were tuned for 63.
- **The surface rules reach deeper.** 26.3 runs them only from `chunk_surface_level` minus about 3 blocks up, and that was our exact ground height, which cut every soil to 2-5 blocks. `chunk_surface_level` (read only by the surface system) is now the ground minus 20, so soils reach their full depth; the noise caves start below that.

Checked with `cargo check` only (no warnings in terrain code) against SDK `11cd443`; the generated data was checked for missing biome files and unresolved rule references. Built into GTmod on Dec 12 as `native-11cd443-3e7fa6419b3d` (from main `eaf844e`, installed with `tools/install_gtmod.py`). Not released to Jace. A Wild Overworld world starts with it (with the world data pack, Dec 12); how the ground looks is not reported yet.

### The underground pass (Dec 12)

The world is 3,056 blocks tall (Y -1024 to 2032; 2,560 and Y 1536 before the Dec 13 raise), but vanilla's ores, caves and cave biomes are made for Y -64 to 320. This pass fills the deep world, following the Java Wild Overworld's designs:

- **Ores by depth below the ground**, not at fixed heights: the structure `goudatry:wild_ores` (`src/terrain/ores.rs`) places ore veins planned per 32x32-block cell, each at a depth below the local surface:

  | Ore | Veins per cell | Depth below ground |
  |---|---|---|
  | coal | 33 | 16-170 |
  | iron | 34 | 28-240 |
  | copper | 21 | 24-150 |
  | gold | 8 | 90-380 |
  | redstone | 14 | 160-530, never above Y 668 (old 64) |
  | lapis | 7 | 100-410 |
  | diamond | 5 | 220-680, never above Y 668 (old 64) |
  | emerald | 4 | 30-170, only under mountains (ground over Y 1,004, old 400) |

  Also a rich lode in one cell in 16 (copper, or iron under mountains, a big vein streaked with granite or tuff), and a deep tail of 8 veins per cell (diamond, redstone, gold, lapis, iron) from 600 blocks under the ground (and under Y 424, old -180) down to the bottom. Ore only replaces natural stone; below Y 604 (old 0) or in deepslate and tuff it's the deepslate ore. A mountain has ores all the way through, and a deep sea floor has them under it.
- **Noise caves through the whole column** (`src/terrain/caves.rs`, the density function `goudatry:wild_caves`): big caverns whose size swells and shrinks with depth band and region, winding tunnels and narrow crawlways. They start 24 blocks under the ground (so they never break the surface or drain a river) and run down to Y -960. The noise settings take the minimum of the land and the caves, so far terrain and chunk fill agree. Vanilla's carvers, raised with the world (`goudatry:cave`, `cave_extra_underground`, `canyon`), still add caves and ravines with mouths, up to Y 784 (old 180), and vanilla's aquifers fill caves with water and some lava.
- **Cave biomes in 3-D**: lush caves and dripstone caves anywhere above Y 124 (old -480), the deep dark below Y 84 (old -520).
- **Deep ancient cities**: GoudaTry's own `goudatry:ancient_city` starts between Y -276 and -16 (old -880 and -620), in the deep dark only. Vanilla's ancient city is turned off in GoudaTry biomes (it would start at Y -27, where our deep dark never is).
- **Every biome is now a GoudaTry copy** of a vanilla one (28 of them), generated by `tools/gen_terrain_data.py` from the 26.3 jar: the same as vanilla's but without vanilla's coal, iron, copper, gold, redstone, lapis, diamond and emerald ore features. Each copy is in every vanilla biome tag its original is in, so mobs, villages and other structures still find them (trial chambers stay out of the oceans, as in vanilla). The ground rules (`goudatry:overworld` surface rules) are vanilla's copied, with each biome check also matching our copies.

Built into GTmod as `native-11cd443-3d6b07e38c80` (from main `8dcf94b`); never play-tested on its own, so the ground pass build covers it too.

Earlier still, the far-terrain pass (Dec 12) moved the land onto Horizon's density functions so far terrain and structures read it, with portable StrictMath maths and the `goudatry:wild_water` structure for rivers, lakes and deep sea; built into GTmod as `native-11cd443-ce48bf8dd7ec`. Its notes are below.

### The far-terrain pass

- **The Overworld runs on vanilla's noise generator** with the noise settings `goudatry:wild_overworld`. Its final density is built on our density function `goudatry:wild_floor` (the land's height, rounded to whole blocks). Chunk fill, far terrain, structure heights, aquifers and spawn finding all read the same graph.
- **Portable maths.** The core's `sin`, `cos`, `exp`, `atan2` and `hypot` use the SDK's StrictMath (`src/terrain/fmath.rs`). A Linux server and a Windows client get identical bits, so chunks and far terrain can't disagree.
- **Ground blocks** come from the surface rules, driven by our biome choices and ground classes. Far terrain uses the same rules, so distant ground colours match. Our own `surface.rs` only lays river and lake beds.
- **Water the noise generator can't place** goes in through the structure `goudatry:wild_water` (the `lakes` step, before trees): rivers and lakes, whose surfaces sit above sea level, and the deep sea below Y -54, where vanilla's noise generator always puts lava (since the Dec 13 raise no sea floor goes that deep; the fill stays as a guard). It only starts in our river and deep-ocean biomes.
- Sea level is 700 (96 before the Dec 13 raise). The dimension type is 26.3's Overworld file with only the height and cloud height changed.

### Known limits

- **Distant rivers and lakes show as dry channels in far terrain** until those chunks are generated, because the water comes from a structure, and far terrain doesn't run structures. Distant oceans are fine: their water is the noise generator's own.
- **With Generate Structures turned off, rivers and lakes stay dry**, because the water is a structure.
- Water at a chunk edge can be a block or two short where a river only clips the chunk's corner and no 4x4 quart of the chunk is marked as river. Running water fills it in once the chunk ticks.
- **Ground classes are per 4x4 quart**, blurred by the game's biome zoom, so a cliff's rock edge or a bank's sand strip is a few blocks wide and ragged rather than exact. River beds under the water are exact (the water structure lays them per block).
- The F3 screen shows the variant id (`goudatry:forest_cliffs`); `/locate biome` needs it too.
- Other vanilla features keep vanilla's height ranges: geodes, dungeons and the big copper and iron ore veins of the surface rules sit between about Y -64 and 320, which since the Dec 13 raise is 380 to 760 blocks under the sea, deep in the stone column. Deepslate starts at Y 604 (old 0) everywhere, so a mountain is stone all the way down to sea level and beyond.
- **Ocean monuments are probably buried** since the Dec 13 raise: vanilla builds them at a fixed height (about Y 39), now about 660 blocks under the sea, below most sea floors. To turn them off in our seas, add `has_structure/ocean_monument` to `SKIP_TAGS` in the generator. Trial chambers (Y -40 to -20) now sit 740 blocks under the land.
- Deep caves below Y -54 that aquifers leave open can hold lava, as vanilla's do at the bottom of the world.

### Play-test

1. In the Horizon launcher, play **GTmod**. Wait until a build has finished: `install_gtmod.py` puts the new data in place before `native-build` compiles the matching code, and a launch in between runs new data on old code. On Dec 12 that crashed at world load with "minecraft:overworld is not a noise generator".
2. Create a new world. Under Data Packs, check that "goudatry-worldgen.zip" is listed and turned on (move it to the selected side if not); then under World Type pick **Wild Overworld**. If the game reports a data pack error, copy its message; that's question 1 below.
3. Fly around in Creative and look for:
   - wide oceans with shelves and deep basins; dive one deep basin and check there's no lava at the bottom, in loaded chunks and in far terrain;
   - plains rising to foothills, with some huge ranges and snow on the high peaks;
   - rivers that widen downstream, reach the sea with sandy estuary arms, and have lakes, all with water in them;
   - trees, grass and villages;
   - **ground**: grass and dirt in the lowlands (dig in: 7-16 blocks of dirt on flat ground); bare streaked rock on steep mountain faces and gravel scree on the high slopes; sand, gravel and clay along river and lake edges, moss and coarse dirt in the wet band beside them; snow and powder-snow drifts up high; sand, gravel and clay on the sea floor;
   - **underground** (Spectator helps): caves through the whole column, never opening at the surface; coal and iron near the top of a mountain, diamonds deep under it; lush and dripstone caves; the deep dark and an ancient city below Y -16 (`/locate structure goudatry:ancient_city`);
   - **far terrain**: from a mountain top, do distant mountains, coasts and oceans show in the LOD with the right shapes?
   - generation speed.

Existing worlds and other world types don't use any of this, so the injury and combat tests are unaffected unless the mod's data fails to load at startup.

| File | What |
|---|---|
| `src/terrain/noise.rs` | Seeded 2-D and 3-D value noise; warped regional fields whose thresholds pick even shares of the map |
| `src/terrain/fmath.rs` | Portable `sin`, `cos`, `exp`, `atan2` and `hypot` from the SDK's StrictMath |
| `src/terrain/geography.rs` | Continents (about 60% ocean), shelves, basins, rare trenches, coasts to foothills, uplift ranges to about Y 2,000, glacial troughs, snowline, slope; `RAISE`, `y()`/`yf()` and the soft sea floor (`soft_floor`, nothing below Y -48) |
| `src/terrain/climate.rs` | Temperature, moisture, and the bamboo and pale-garden selectors (irregular zones, no stripes) |
| `src/terrain/drainage.rs` | Rivers and lakes: drainage graph on a 1,024-block grid with exact catchments; spill lakes; meanders; terraces; estuary arms and bars; dry gullies; riparian band |
| `src/terrain/memo.rs` | Thread-safe memo table: eviction costs time but never changes an answer |
| `src/terrain/density.rs` | The density function type `goudatry:wild_floor`: each column's first non-solid height |
| `src/terrain/surface.rs` | River and lake bed mosaic (sand, gravel, clay), laid by the water structure |
| `src/terrain/biomes.rs` | Surface biomes from climate, height and water (28 GoudaTry copies of vanilla's), widened per 4x4 quart so water chunks get a start; ground classes (`ground`) and their biome variants |
| `src/terrain/caves.rs` | The density function type `goudatry:wild_caves` (caverns, tunnels, crawlways) and the 3-D cave biomes |
| `src/terrain/ores.rs` | The structure type `goudatry:wild_ores`: ore veins by depth below the ground |
| `src/terrain/water.rs` | The structure type `goudatry:wild_water`: river and lake water and beds, and a guard that fills deep-sea water below Y -54 (never needed since the raise) |
| `src/terrain/shapes.rs` | The density functions `goudatry:wild_solid` and `goudatry:wild_air`: the regions' 3-D shapes |
| `src/terrain/decor.rs` | The structure `goudatry:wild_decor`: all decoration, regions and flora |
| `src/terrain/flora/` | The flora families (trees, ground cover), tree sites and footprints |
| `src/terrain/blocks/` | The terrain's own blocks |
| `src/terrain/landforms/` | The regional landforms: one module per region, `Landforms` (the chain and the surface owner) in `mod.rs` |
| `src/terrain/spawn.rs` | Backup for the land spawn: moves a wet world spawn to the nearest dry, level land when the server starts |
| `src/terrain/locate.rs` | `/wildlocate`: seed-based biome and city search out to 100,000 blocks, on its own thread (cities: `src/city/locate.rs`) |
| `src/terrain/horizon.rs` | Registers the density function types, the biome source `goudatry:wild` (cave biomes underground) and the structure types; one shared `World` per seed |
| `tools/gen_terrain_data.py` | Writes the biome copies and ground variants, tags, our surface rules and patch noises, the ancient city and biome names from the 26.3 jar; run it again after a game update or a palette change |
| `data/goudatry/worldgen/world_preset/wild_overworld.json` | Overworld: `minecraft:noise` with our noise settings and biome source; Nether and End stay vanilla |
| `data/goudatry/worldgen/noise_settings/wild_overworld.json` | Sea level 700; height 3,056 from Y -1024; final density `min((floor - y) / 32, caves)` plus the beardifier; `chunk_surface_level` 20 under the ground; vanilla's aquifers on our surface; the `goudatry:overworld` surface rules |
| `data/goudatry/dimension_type/wild_overworld.json` | 26.3's Overworld type, made tall: Y -1024 to 2032 (height 3,056), `cloud_height` 2024 (clouds at Y 1,000) |
| `data/goudatry/worldgen/carver/*.json` | Vanilla's cave, extra cave and canyon carvers raised by 604, used by our biomes (generated) |
| `data/goudatry/worldgen/biome/*.json` | 28 copies of vanilla biomes without vanilla's ore features, and 64 ground variants (generated) |
| `data/goudatry/worldgen/material_rule/**` | Our surface rules (`overworld/ground*`) and vanilla's bedrock, ore-vein and deepslate rules (generated) |
| `data/goudatry/worldgen/noise/*.json` | The rules' patch, mosaic and rock-streak noises (generated) |
| `data/goudatry/worldgen/structure/wild_water.json`, `structure_set/wild_water.json`, `tags/worldgen/biome/has_structure/wild_water.json` | The water structure, tried in every chunk, allowed only in our water biomes |
| `data/goudatry/worldgen/structure/wild_ores.json`, `structure_set/wild_ores.json`, `tags/worldgen/biome/wild.json` | The ore structure, tried in every chunk, allowed only in our biomes |
| `data/goudatry/worldgen/structure/ancient_city.json`, `structure_set/ancient_cities.json`, `tags/worldgen/biome/has_structure/ancient_city.json` | The deep ancient city, in `goudatry:deep_dark` only (generated) |
| `data/minecraft/tags/worldgen/biome/**` | Adds our biomes to each vanilla biome tag that lists the biome they copy (generated) |
| `data/minecraft/tags/worldgen/world_preset/normal.json` | Offers the preset in Create World |

All core code is plain Rust with no SDK types besides StrictMath. It's deterministic, `Send + Sync`, and holds no `Host`, so it runs on Horizon's worldgen worker threads. Shared files touched: `src/lib.rs` gained `mod terrain;` and `terrain::register(r)` in `register`, and `assets/goudatry/lang/en_us.json` the preset and biome names.

## Things the play-test must answer

1. Does everything in `data/` and the pack load? The new files whose format couldn't be checked against a vanilla example are the mod structure (`structure/wild_water.json`) and the noise settings' use of a mod density function. A data pack error at world creation names the file.
2. Does far terrain now show our land: the right mountains, coasts and oceans in the distance?
3. Do rivers and lakes have water, and deep basins water rather than lava?
4. Do villages and other structures sit on the ground, not buried or floating?
5. How fast do chunks generate? Every block of the 3,056-tall column runs through the density graph, now with caves.
6. Are ores about right: enough coal and iron near the surface, diamonds rare but findable deep down?
7. Do the deep dark and ancient cities show up, and is the deep world too full of lava?
8. Does the ground look right: rock on the steep faces rather than grass, scree high up, banks and riverside along the water? Too much or too little of any of them? Do the cliffs' streaks look good?
9. Does far terrain show the same ground colours as the near chunks (grey cliffs, gravel scree, sand banks)?

10. Do the regions look right? Use `/locate biome goudatry:<region>_<material>`: `grand_canyon_strata`, `primeval_basin_moss`, `stone_spires_rock`, `thermal_terraces_calcite`, `storm_coast_basalt`, `fungal_chasm_moss`, `dune_sea_sand`, `shattered_highlands_rock`, `karst_cenotes_rock`, `starfall_basin_regolith`, and the second generation's `cosmic_tempest_stone`, `cosmic_drift_stone`, `cosmic_eclipse_grass`, `cosmic_aurora_opal`, `frontier_comet_froststone`, `frontier_resonant_moss`, `moonwake_rock`, `thunderroot_rock`, `hollowmoon_limestone`, `ember_orchard_basalt`, `mirrorglass_slate`. Do canyon and spire walls show their bands? Do the region edges blend into the land around them? Did chunk generation get slower?

## Next passes

**Where things stand (Dec 13 handoff).** The latest build is `native-11cd443-c8a74d075a42` (main `640fe9d`). It has:
- every terrain pass through `docs/TERRAIN_INVENTORY.md` pass 4;
- the world raise;
- sea-floor monuments;
- the raise-gap fixes;
- the first full city ([CITIES.md](CITIES.md)).

None of it has been play-tested yet, and a new world is needed. Jack is taking it one feature at a time.

**Pass 5, caves**, was started and then parked. The unfinished cave backbone and the hollows code were never committed. They are kept outside the repo in the session notes folder under `parked-caves/` (underground/*.rs, flora/cave_plan.rs and a README). Resume from there and re-check every height against the raise (`geography::y`/`yf`).

The inventory's passes 6-9 (landmarks, End Gate, runtime) follow. City follow-ups are listed in CITIES.md.


- GoudaTry's biome families and custom biome JSON: Redwood, Cloud Canopy and the regional biomes.
- The regions' own blocks (replacing the stand-ins), mystical pools and runtime effects (gravity, storms, squalls).
- Caves: the planned cave network (named systems, underground rivers) on top of the noise caves.
- Decoration outside the regions (forests, the ordinary land), through `goudatry:wild_decor`.
- Mega landmarks and the End Gate.
