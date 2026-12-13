# Cities: GoudaTry metropolises on Horizon

A rebuild of the Java mod's metropolitan cities, not a 1:1 port. It keeps the creative design: rare, huge cities, a road-first layout, districts, fully explorable furnished buildings and the landmarks. It drops Java's legacy layouts (v1/v2), feature profiles, LOD preview code, persisted-region bookkeeping and test districts, and fixes the bugs Java had (see "Fixed from Java" below). Everything is server-side worldgen, pure in the seed and position, and chunk-order independent.

Code: `src/city/`. Custom blocks: `src/terrain/blocks/city.rs`. Data: `data/goudatry/worldgen/structure/metropolis.json`, `structure_set/metropolis.json`, `tags/worldgen/biome/has_structure/metropolis.json`. Status (Dec 13): integrated and built from main `640fe9d` as GTmod `native-11cd443-c8a74d075a42`; not yet play-tested. It needs a new world. Cities are rare (one per 8,192-block cell at most, about one per 24.6k x 24.6k blocks) and vanilla `/locate structure` only reaches about 1,600 blocks. Use `/wildlocate city [radius]` or `/wildlocate city <landmark> [radius]` instead (see "Finding a city" below).

## What a city is

A city is a 4,704-block square core (Chebyshev half extent 2,352, made of 96-block lots), surrounded by an irregular suburban fringe that reaches out to about 4,852. Beyond that is a rural ring with a walled ducal estate and six farms. The city's reach ends at 5,908.

Inside the core:
- a grid of arterials and secondary streets with sidewalks, crossings, streetlights, traffic signals and street furniture;
- districts, each with its own buildings: skyline, downtown, mixed use, civic, residential, industrial, park and waterfront;
- every ordinary building is furnished;
- below ground: subway trunk lines and stations, landmark branches, and sewers;
- landmarks: launch complex, opera house, zoo, S.T.A.R.-style labs, stadium, a suspension bridge or an airport with its bridge, signature towers, and a casino tower and hotel;
- service sites: freight depot, public works yard, rescue lots;
- in a coastal city, a maritime district with quays, piers and vessels.

Each city also has a regional hospital, 5,000 to 21,000 blocks out of town.

The city reshapes the land at density level, through `city::grade` in `terrain::World::sample`, so chunk fill, far terrain, water, biomes, decor and spawn all see the same ground. The structure `goudatry:metropolis` then writes the blocks, chunk by chunk.

## Layout v3 and rarity

- **Placement** (`plan/placement.rs`).
  - The world is cut into 8,192-block region cells. A cell holds a candidate when its score is the lowest of its 3x3 block, which gives about one city per 24.6k x 24.6k blocks. Candidates are at least 15,360 apart, so at most one reaches any column.
  - The centre is the cell centre, jittered by up to ±512.
  - A candidate fails if its centre is on a volcanic cone or the 3x3 survey is all water, rougher than 96, or out of the world's height.
- **Plan** (`plan/mod.rs`, built once per city and cached in `Cities`). In order:
  1. survey and the 128-block smoothing lattice;
  2. street grades (slope-limited crossings);
  3. the coast frame;
  4. landmark and signature reservations;
  5. the rural ring;
  6. zones and districts per lot;
  7. the transit datum and stations;
  8. service sites (depot, works, rescue);
  9. lot uses.

  Lot internals (building, houses, amenity and signature specs) are built lazily per lot (`CityPlan::lot_plan`).
- **Mask** (`plan/hooks.rs`).
  - `contains` is Java's `adoptsColumn`: the historic core (±2,400), developable lots and fringe roads.
  - `managed` covers the columns whose surface the city writes. Wild decor keeps off them. Since Dec 13 this includes the hospital lot.
  - `touches_chunk` decides which chunks get a metropolis piece. Since Dec 13 this includes the hospital lot.

## Finding a city

`/wildlocate city [radius]` (op level 2; `src/city/locate.rs`, wired into `src/terrain/locate.rs`) finds the nearest city from the seed alone, out to 100,000 blocks (60,000 by default). It loads no chunks.
- It walks the region cells in rings out from the player. A cell has a city exactly when `plan::accept` passes, which is the test `plan::build` makes, so the answer can't disagree with worldgen. The walk stops once no unseen cell can hold a nearer centre.
- It answers with the centre, the distance, the city's landmarks and a `/tp` to the signalised crossing nearest the centre, at street height (`grades::grade`; one more block on a half-slab grade).
- `/wildlocate city <landmark>` finds the nearest city that has the landmark, and sends you to the landmark's front, three blocks out, or to the terminal curb for `airport`. It builds the nearest cities' plans in order, at most 8, and they stay cached for worldgen. Landmark names: `airport`, `airport_bridge`, `casino`, `depot`, `doofenshmirtz`, `empire_state`, `hospital` (outside the door of the regional hospital), `launch_complex`, `opera`, `port` (the coast frame's origin), `space_needle`, `stadium`, `stark_tower`, `star_labs`, `suspension_bridge` and `zoo`.

Built from main `655334f` as GTmod `native-11cd443-9c28069c4771`. That build also fixes the start-up crash on `goudatry:city_task_chair`: the host takes at most 16 boxes per state shape, so `terrain/blocks/city.rs` merges bigger shapes down. Not play-tested.

## Module map

| Path | What |
|---|---|
| `locate.rs` | The `/wildlocate city` search: ring walk over `plan::accept`, standing spots per landmark |
| `mod.rs` | `Cities` (per world: candidate lookup, plan cache, hospital fallback); the terrain hooks `grade`, `reshape`, `suppresses_decor`; `register` (block entities, then the structure type) |
| `types.rs` | Shared types: `CityPlan` and its accessors, `ColumnCtx`, `ChunkCtx`, `BlockSink`, `ColumnWriter`/`OverlayWriter`, lots, landmarks, stations, sites |
| `plan/` | The plan core: `placement`, `survey`, `roads`, `grades` (street grades plus the reshape `resolve`/`floor`/`grade`/`column_grade`), `transit_grades`, `zones`, `lots`, `reservations`, `hooks` (masks plus the gameplay query API) |
| `chunk.rs` | The structure type and piece. `generate` runs transit, then the owner chain, then the overlays into a `Buffer`, which applies the carve rule and flushes once |
| `registry.rs` | Writer lists in chain order, plus every module's `BLOCKS` |
| `blocks.rs` | The block-string key table: every listed string, with all four rotations of rotatable strings |
| `write/` | Streets (`street`, `fringe`, `lights`, `furniture`, `details_street`), underground (`subway`, `station`, `entrance`, `kiosk`, `sewer`), buildings (`building` and its `facade`/`rooms`/`room_kinds`/`stairwell`/`rooftop`/`fixture_layout`/`bank`/`food`/`apartments`/`building_details`), `houses`, `amenities`, `bkeys` (key and palette tables), `ground` (bare graded ground) |
| `landmarks/` | `canvas` (cached per-landmark voxel models), `launch`, `opera`, `zoo`, `starlabs`, `stadium`, `bridges`, `airport`, `skyline`, `casino`, `casino_hotel`, `grounds` |
| `sites/` | `depot`, `works`, `rescue`, `hospital` (regional, outside the reach), `rural_estate`, `farms`, `coast` and `maritime` |
| `../terrain/blocks/city.rs` | The 94 custom blocks (fixtures, multi-block furniture, paving slabs, depot terminal, hospital receiver) and their block entities |

## The ownership chain

The chain runs per chunk in `chunk::generate`, following spec §8.3:

1. **Transit (carver):** subway tunnels, stations and landmark branches. Every claiming writer runs.
2. **Owner chain (first claim wins per column):**
   1. airport;
   2. depot, then its repair strip;
   3. works;
   4. rescue;
   5. landmarks: launch, opera, zoo, labs, stadium, suspension bridge, airport bridge;
   6. rural: estate, farms, farm approaches (outside the core mask), regional hospital;
   7. coast;
   8. streets;
   9. signature towers: casino, then the skyline;
   10. station plazas;
   11. lots: building, houses, amenity;
   12. fringe decks (empty: streets build the decks);
   13. **bare ground** (`write/ground.rs`).
3. **Overlays, in order:**
   1. streetlights and signals;
   2. street furniture;
   3. utility poles;
   4. details (building, then street);
   5. then three carver passes: subway entrances, kiosk links, sewer.

The **carve rule**: blocks written by carver passes, and the air they carve, beat everything else. A chunk outside biome admission (a volcanic cone) keeps only its transit.

**Bare ground** replaced the plan core's temporary layout preview on Dec 13. It claims any managed column inside the reach that no writer above took: Bare lots, Natural lots inside the core mask, the open remainders of service, signature or reserved lots, and the gaps beside landmark pads. It puts one top block at the grade (the land is already reshaped): smooth stone on service lots, grass elsewhere. It only does this on solid made ground or dry fringe-lot ground. Water cuts and wet columns are left as the reshape made them.

## Hooks for later gameplay passes

All are pure functions of the plan; none is wired to gameplay yet.

- **Depot terminals:**
  - `sites::depot::points` and `terminal_nbt`: the terminal's block entity carries the city key;
  - `landmarks::launch::space_depot_terminals` and `rocket_pad`.
- **Casino venue and hotel rooms:** `landmarks::casino::venue` and `landmarks::casino_hotel::rooms`.
- **Zoo residents:** `landmarks::zoo::residents` (id, tag, position). The writer already spawns them as structure mobs.
- **Estate study plinth:** `sites::rural_estate::STUDY_PLINTH`, the reserved relic or quest spot; the block above it is left empty.
- **Rescue:**
  - `sites::rescue::points`: survivors and the clinic receiver;
  - `sites::hospital::receiver`: the courier route's end;
  - the receiver block is `goudatry:hospital_receiver`.
- **Road repair:** `sites::works::repair_sites`.
- **Traffic signals:** `CityPlan::crossing` (signal corners and stop lines). Signals are written showing red; cycling them needs a runtime pass.
- **Shuttle:** `CityPlan::shuttle_stops`, `stations`, `station_near`, and `busker_spot`. The centre shuttle itself needs a runtime pass, and it should run on the subway datum (`street_reference`, spec §8.5).
- **Airport:**
  - `CityPlan::airport_hooks`;
  - `landmarks::airport::runway_departure` and `terminal_curb`.
- **Other:**
  - `coast::recovery_quay`, `stadium::field_centre`, `skyline::set_piece`;
  - `CityPlan::plot_at` (parcels, for sale, location value), `street_access`, `traffic_lane`, `Cities::nearest_city`.
- **Loot:** `write::bkeys::container_nbt(be, Site { role, district })` is the one place to add loot tables. Containers are empty for now.
- **Block-entity stubs:**
  - `goudatry:city_furniture_storage` sits on storage anchors and is a real container;
  - `goudatry:city_fixture_animation` covers the food display, swing seat, seesaw and fountain nozzle;
  - `goudatry:depot_terminal`;
  - all three are registered with empty behaviour.

## Known simplifications

- **Biome admission** only refuses volcanic cones. Horizon's other land is all city-eligible.
- **The hospital site test** keeps a 32-block city guard plus a dry, ±6 flat test. Java also refused sites near villages and other structures, but there is no structure-start query here.
  - A chunk that holds both a city's reach edge and another city's hospital lot writes only the reach city. The gap between them is at least 8 blocks, so this is rare.
- **Furniture** places and drops per part. Opening storage from a non-anchor part, placing a whole piece from its item, seats, beds, lamp toggles, appliance uses and fixture motion are all later passes.
- **Chandeliers** hang without chains. `minecraft:iron_chain` is the 26.3 block if they get them.
- **Farm approaches** stop at the core mask. Inside it, the core's streets and lots own the columns.
- **The plan's approach ramp** is the city's own; `farms::floor`'s shoulders and `rural_estate::floor` aren't wired.
- **The airport and bridges** grade through the plan; landmark-side `floor` functions are unused.

## Fixed from Java (spec §8.5)

- the fire station bays;
- the crane counterweight;
- landmark stations as side-platform stations on the branch axis;
- the bridge legs outside the deck;
- landmark margins filled;
- the opera stage and seating, and the furnished manor;
- lab floors (1 in 11 downtown office floors);
- no `city_furniture_part` marker block entities: the anchor comes from `part` + `facing`;
- the courier hospital is not ported (the regional hospital supersedes it).

## Follow-ups

- **Keep vanilla structures out of cities.** Return a `goudatry:city` biome for managed columns from the biome source (`terrain/biomes.rs`), and leave it out of the `has_structure` tags (spec §1.3.5; `goudatry:city_protected` lists villages, pyramids, swamp hut, outpost, mansion, monument and trail ruins). Natural-mob spawning inside `contains` and the city-limits title want the same mask.
- **No lava lakes under pavement** (spec §1.3.6). This is not done yet. The metropolis runs after lava lakes and overwrites its own columns, but a lake beside a street can still show.
- **Gameplay passes for the hooks above:** traffic-signal cycle, centre shuttle, depot and space-depot economy, courier and rescue missions, casino, hotel, relic plinth, and loot.
- **Play-test checklist:**
  - city edges blending into the land;
  - hospital lots and their approach;
  - farm approaches meeting the core;
  - bare-ground lots;
  - unlisted-block errors in the log (`goudatry:metropolis: ... names ...`).
