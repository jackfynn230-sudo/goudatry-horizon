//! The Wild Overworld's site and hazard blocks, the Kryptonite crystal and the End Gate's
//! static blocks, ported from Java `block/WildBlocks`, `block/KryptoniteCrystalBlock` and
//! `endgate/EndGate` + `endgate/EndGateBlocks`.
//!
//! **Pass 1 declares blocks and states only.** Every block below has its Java id, look,
//! hardness, light and collision, but none of its behaviour: no block entity, no use, no
//! entity-inside, step-on or fall-on effect. "Behaviour to add later" says what the later
//! passes add. The Java versions also drew vanilla particles (the crystal's dust); those are
//! left out for good, as every effect here becomes a 3-D mesh on the `WildFx` channel.
//!
//! Models and blockstates come from Java unchanged except that NeoForge's `render_type`
//! key is dropped (26.x takes the layer from the sprites; the frosted-ice textures are
//! translucent on their own). They draw vanilla textures, bar the crystal's own.
//!
//! Items and loot follow Java: the wild blocks have no block items and drop their vanilla
//! materials (tuff, calcite, sand, mud, gravel); thin ice drops nothing; the cairn brazier
//! and every End Gate block are unbreakable, itemless and lootless. The crystal keeps its
//! block item and, until a `goudatry:kryptonite_shard` item exists in this mod, drops itself
//! (Java dropped 2 to 4 shards).
//!
//! ## Template choices
//! A template gives the block its class: its vanilla behaviour, its states, and its look when
//! the mod's resources are missing.
//! - `geyser_vent`: `tuff` (Java's strength, sound and tool rule). Its block entity comes with
//!   the block-entity type declaration of the runtime pass, not from the template.
//! - `cairn_brazier`: `stone` plus its own `lit` state, a 7-pixel slab shape and light 15
//!   when lit. Not `campfire`, which brings a cooking block entity, fire damage and vanilla
//!   smoke particles.
//! - `spring_stone`: `calcite`, which already has every Java property.
//! - `quicksand`, `sinking_mud`: `soul_sand`. Its collision is two pixels low and it carries
//!   vanilla's 0.4 speed factor, so before the sinking behaviour exists the static block
//!   already slows you and lets you sink a little. Its bubble-column tick looks for vanilla
//!   soul sand by identity, so these blocks make no bubbles. Not `powder_snow` (freezes,
//!   frost overlay), `cobweb` (cannot occlude, never suffocates) or `sand` (falls). The Java
//!   collision (none for living things, a full block for items) waits for the behaviour
//!   pass: without the sink-and-escape behaviour it would drop players to the bottom of a
//!   pit to suffocate.
//! - `thin_ice`: `ice` plus its own `age` (0 to 3, Java's crack stage) and no random ticks,
//!   so torchlight never melts it. Ice brings Java's friction 0.98, glass sound, translucent
//!   self-culling faces and the water left behind when broken over water. Not
//!   `frosted_ice`, whose own `age` comes with daylight melting through scheduled ticks.
//!   Unlike Java it still suffocates and lets polar bears spawn (the template's).
//! - `loose_scree`: `clay`, a plain non-falling block with Java's strength 0.6 and gravel
//!   sound. Not `gravel`, which would fall the first time a neighbour changed.
//! - `kryptonite_crystal`: `amethyst_block` (crystal class, chimes when shot) without
//!   occlusion, with light 11, Java's strength and its six-box shape for outline and
//!   collision.
//! - End Gate solids (`end_gate_altar`, `void_shard_cradle`, `end_gate_rune`,
//!   `end_gate_lectern`, `end_gate_lamp`, `rift_plate`, `rift_bell`, `gate_cache`,
//!   `chorus_hedge`): `purpur_block`, a plain block, so the trials own every state change.
//!   Not `redstone_lamp` for the lamp, whose `lit` follows redstone; not `chorus_plant` for
//!   the hedge, which needs support and connects.
//! - `rift_seal`: `obsidian`; `end_gate_shelf`: `bookshelf`.
//! - `end_rift`, `end_gate_gateway`, `drifting_stone`: `barrier`, an invisible, unbreakable,
//!   lootless block that spawns nothing (it adds a `waterlogged` state, which the blockstate's
//!   `""` variant covers). The rift and the gateway clear the barrier's collision; the
//!   drifting stone keeps it. Not `end_portal`, whose block entity draws vanilla's 2-D
//!   starfield and whose class would already teleport.
//!
//! ## Behaviour to add later
//! Wild blocks (terrain pass 8, agent 3; effects on the `WildFx` mesh channel):
//! - `geyser_vent`: a block-entity type with a server ticker. Each vent erupts on its own
//!   fixed cycle (600 + hash(pos) % 600 ticks, phase from the hash): 100 ticks before, a
//!   60-tick rumble (lava-pop sound every 10 ticks, 3-D steam); a player sneaking on top
//!   during the rumble caps that cycle (extinguish sound, cap cue, hint). Otherwise a 40-tick
//!   eruption: living things in a 2.4 x 4 x 2.4 column are thrown up at 1.8 with 7 s slow
//!   falling and reset fall distance (hint). Idle wisps on the client.
//! - `cairn_brazier`: use lights it once (`lit=true`, fire-charge sound, cairn cue) and every
//!   use shows the summit view (region name, nearby sites), the aurora-night hook and the
//!   atlas entry. Lit: 3-D flame and signal column, campfire crackle.
//! - `spring_stone`: 3-D steam at the water surface above and bubbles; the hot-spring soak
//!   (heal and warm) is the player-tick side. Springs never freeze: a warm spring biome
//!   variant replaces Java's freeze mixin.
//! - `quicksand`, `sinking_mud`: collision none for players and living things, full for items
//!   (`collision_context_shapes`); `entity_inside` makes them stuck (0.55, 0.32, 0.55), so
//!   they sink and suffocate under; sneaking rises to the surface and holds there so you
//!   can shuffle out; a hint. Mobs simply sink. The surface breathes now and then (3-D).
//! - `thin_ice`: `block_step_on` cracks it (1 in 16 a step; 1 in 70 sneaking, 1 in 60 on
//!   ice skates): `age` + 1 with a glass sound and a hint, shattering at `age` 3; a landing
//!   after a fall over 1.5 shatters it at once. Shattering leaves water over fluid, air
//!   otherwise, with an ice-shatter cue. Not suffocating, no spawns, as in Java.
//! - `loose_scree`: `block_step_on`, 1 in 45 unless sneaking: when a side and the cell below
//!   it are open, up to four loose scree blocks round it fall as falling blocks pushed that
//!   way (0.28 out, 0.12 up), with a gravel sound, and the walker is shoved too (hint).
//! - `kryptonite_crystal`: a 3-D green glow in place of Java's dust; drops 2 to 4
//!   `kryptonite_shard` once that item exists.
//!
//! End Gate blocks (terrain pass 9, agent 5; every effect is a 3-D mesh, every sound one of
//! the original `end_gate.*` sounds):
//! - `end_gate_altar`: use with a Void Shard sets it (`filled=true`, light 15, the pillar's
//!   beam); empty-hand use describes the altar.
//! - `void_shard_cradle`: empty-hand use takes the shard (`shard=false`).
//! - `rift_seal`: removed when the twelfth shard is set and the well opens.
//! - `end_rift`: its entity-inside shape is the full block; anything inside uses the vanilla
//!   End-portal route to the End, with the traversal sound on arrival.
//! - `end_gate_gateway`: a stronghold's portal; its entity-inside shape is its 6-to-12-pixel
//!   band, and it leads to the End Gate's arrival terrace (traversal and arrival sounds).
//! - `end_gate_rune`, `end_gate_lectern`, `end_gate_shelf`, `rift_bell`, `gate_cache`: use
//!   goes to the wing trials (riddles, the hidden shelf door, the bells, the cache spilling
//!   its wing's loot and setting `opened=true`). `end_gate_lamp`'s `lit` is the lamp run.
//!   `rift_plate`: the server watches who stands on which plate.
//! - `drifting_stone`: the server moves these invisible solids along the crossing while
//!   clients draw the stone over them.

use std::collections::BTreeMap;

use mod_api::{Block, BlockShapes, BlockStateProperty, PushReaction, RandomTicks, RenderShape, StateLight};

/// Java's `strength(-1, 3_600_000)`: no one mines it and nothing blows it up.
const UNBREAKABLE: f32 = -1.0;
const BEDROCK_RESISTANCE: f32 = 3_600_000.0;

// MapColor ids.
const MAP_SAND: u8 = 2;
const MAP_ICE: u8 = 5;
const MAP_STONE: u8 = 11;
const MAP_WOOD: u8 = 13;
const MAP_LIGHT_GREEN: u8 = 19;
const MAP_PURPLE: u8 = 24;
const MAP_BLACK: u8 = 29;
const MAP_TERRACOTTA_WHITE: u8 = 36;
const MAP_TERRACOTTA_CYAN: u8 = 45;

/// Every wild, crystal and End Gate block, in a fixed order.
pub fn declare(out: &mut Vec<Block>) {
    wild(out);
    out.push(kryptonite_crystal());
    end_gate(out);
}

// ------------------------------------------------------------------ the wild blocks

fn wild(out: &mut Vec<Block>) {
    let mut vent = block("geyser_vent", "minecraft:tuff", false);
    vent.properties.map_color = Some(MAP_TERRACOTTA_WHITE);
    out.push(vent);

    let mut brazier = block("cairn_brazier", "minecraft:stone", false);
    unbreakable(&mut brazier);
    brazier.properties.map_color = Some(MAP_STONE);
    brazier.properties.occludes = Some(false);
    boolean(&mut brazier, "lit", false);
    brazier.state_light = Some(light_by("lit", 15, 0));
    solid_shape(&mut brazier, &[[0.0, 0.0, 0.0, 16.0, 7.0, 16.0]]);
    out.push(brazier);

    out.push(block("spring_stone", "minecraft:calcite", false));

    for (id, sounds, map) in [
        ("quicksand", "minecraft:sand", MAP_SAND),
        ("sinking_mud", "minecraft:mud", MAP_TERRACOTTA_CYAN),
    ] {
        let mut b = block(id, "minecraft:soul_sand", false);
        b.properties.hardness = Some(0.5);
        b.properties.explosion_resistance = Some(0.5);
        b.properties.sounds = Some(sounds.into());
        b.properties.map_color = Some(map);
        out.push(b);
    }

    let mut ice = block("thin_ice", "minecraft:ice", false);
    ice.properties.hardness = Some(0.3);
    ice.properties.explosion_resistance = Some(0.3);
    ice.properties.map_color = Some(MAP_ICE);
    ice.properties.random_ticks = Some(RandomTicks::All(false));
    ice.state_properties.insert(
        "age".into(),
        BlockStateProperty::Enum { values: ["0", "1", "2", "3"].map(String::from).to_vec() },
    );
    ice.default_state.insert("age".into(), "0".into());
    out.push(ice);

    let mut scree = block("loose_scree", "minecraft:clay", false);
    scree.properties.map_color = Some(MAP_STONE);
    scree.properties.sounds = Some("minecraft:gravel".into());
    out.push(scree);
}

fn kryptonite_crystal() -> Block {
    let mut b = block("kryptonite_crystal", "minecraft:amethyst_block", true);
    b.properties.hardness = Some(2.2);
    b.properties.explosion_resistance = Some(5.0);
    b.properties.requires_tool = Some(false);
    b.properties.light = Some(11);
    b.properties.occludes = Some(false);
    b.properties.sounds = Some("minecraft:amethyst_cluster".into());
    b.properties.map_color = Some(MAP_LIGHT_GREEN);
    solid_shape(
        &mut b,
        &[
            [2.0, 0.0, 2.0, 14.0, 4.0, 14.0],
            [5.0, 3.0, 5.0, 11.0, 16.0, 11.0],
            [1.0, 3.0, 3.0, 6.0, 12.0, 8.0],
            [10.0, 3.0, 7.0, 15.0, 13.0, 13.0],
            [7.0, 3.0, 10.0, 12.0, 11.0, 15.0],
            [4.0, 3.0, 1.0, 9.0, 9.0, 6.0],
        ],
    );
    b
}

// ------------------------------------------------------------------ the End Gate

fn end_gate(out: &mut Vec<Block>) {
    // The sanctum: altar, cradle, seal, the rift well and the stronghold gateways.
    let mut altar = gate("end_gate_altar", "minecraft:purpur_block", MAP_PURPLE);
    boolean(&mut altar, "filled", false);
    altar.state_light = Some(light_by("filled", 15, 6));
    out.push(altar);

    let mut cradle = gate("void_shard_cradle", "minecraft:purpur_block", MAP_PURPLE);
    cradle.properties.occludes = Some(false);
    boolean(&mut cradle, "shard", true);
    cradle.state_light = Some(light_by("shard", 12, 3));
    solid_shape(&mut cradle, &[[1.0, 0.0, 1.0, 15.0, 4.0, 15.0], [4.0, 4.0, 4.0, 12.0, 9.0, 12.0]]);
    out.push(cradle);

    out.push(gate("rift_seal", "minecraft:obsidian", MAP_BLACK));

    // The well's rift: nothing to see, touch or target; the portal is its entity-inside.
    let mut rift = invisible("end_rift");
    rift.properties.light = Some(15);
    rift.shapes = Some(shape(&[]));
    rift.collision_shapes = Some(shape(&[]));
    out.push(rift);

    // A stronghold's gateway: a targetable band, walked through.
    let mut gateway = invisible("end_gate_gateway");
    gateway.properties.light = Some(15);
    gateway.shapes = Some(shape(&[[0.0, 6.0, 0.0, 16.0, 12.0, 16.0]]));
    gateway.collision_shapes = Some(shape(&[]));
    out.push(gateway);

    // The wings' trial blocks.
    let mut rune = gate("end_gate_rune", "minecraft:purpur_block", MAP_PURPLE);
    rune.properties.occludes = Some(false);
    rune.properties.light = Some(7);
    solid_shape(&mut rune, &[[2.0, 0.0, 2.0, 14.0, 10.0, 14.0], [4.0, 10.0, 4.0, 12.0, 14.0, 12.0]]);
    out.push(rune);

    let mut lectern = gate("end_gate_lectern", "minecraft:purpur_block", MAP_PURPLE);
    lectern.properties.occludes = Some(false);
    lectern.properties.light = Some(5);
    solid_shape(
        &mut lectern,
        &[[3.0, 0.0, 3.0, 13.0, 2.0, 13.0], [5.0, 2.0, 5.0, 11.0, 12.0, 11.0], [1.0, 12.0, 1.0, 15.0, 15.0, 15.0]],
    );
    out.push(lectern);

    let mut shelf = gate("end_gate_shelf", "minecraft:bookshelf", MAP_WOOD);
    shelf.properties.sounds = Some("minecraft:oak_planks".into());
    out.push(shelf);

    let mut lamp = gate("end_gate_lamp", "minecraft:purpur_block", MAP_PURPLE);
    lamp.properties.sounds = Some("minecraft:glass".into());
    boolean(&mut lamp, "lit", false);
    lamp.state_light = Some(light_by("lit", 15, 0));
    out.push(lamp);

    let mut plate = gate("rift_plate", "minecraft:purpur_block", MAP_BLACK);
    plate.properties.occludes = Some(false);
    plate.properties.light = Some(2);
    solid_shape(&mut plate, &[[0.0, 0.0, 0.0, 16.0, 1.0, 16.0]]);
    out.push(plate);

    let mut bell = gate("rift_bell", "minecraft:purpur_block", MAP_PURPLE);
    bell.properties.sounds = Some("minecraft:amethyst_block".into());
    bell.properties.occludes = Some(false);
    bell.properties.light = Some(9);
    solid_shape(&mut bell, &[[4.0, 2.0, 4.0, 12.0, 12.0, 12.0], [6.0, 12.0, 6.0, 10.0, 16.0, 10.0]]);
    out.push(bell);

    let mut cache = gate("gate_cache", "minecraft:purpur_block", MAP_PURPLE);
    cache.properties.occludes = Some(false);
    boolean(&mut cache, "opened", false);
    cache.state_light = Some(light_by("opened", 0, 6));
    solid_shape(&mut cache, &[[1.0, 0.0, 1.0, 15.0, 12.0, 15.0]]);
    out.push(cache);

    let mut hedge = gate("chorus_hedge", "minecraft:purpur_block", MAP_PURPLE);
    hedge.properties.sounds = Some("minecraft:oak_planks".into());
    out.push(hedge);

    // Invisible solid stand-ins the server moves; the clients draw the stone. No light.
    let mut drift = invisible("drifting_stone");
    drift.properties.map_color = Some(MAP_SAND);
    out.push(drift);
}

// ------------------------------------------------------------------ helpers

/// `goudatry:<id>` from `template`, with or without its block item.
fn block(id: &str, template: &str, item: bool) -> Block {
    Block::new(format!("goudatry:{id}"), template).with_item(item)
}

fn unbreakable(b: &mut Block) {
    b.properties.hardness = Some(UNBREAKABLE);
    b.properties.explosion_resistance = Some(BEDROCK_RESISTANCE);
    b.properties.push_reaction = Some(PushReaction::Immoveable);
}

/// An End Gate block: unbreakable, unpushable, itemless and lootless (no loot file), stone-voiced.
fn gate(id: &str, template: &str, map: u8) -> Block {
    let mut b = block(id, template, false);
    unbreakable(&mut b);
    b.properties.sounds = Some("minecraft:stone".into());
    b.properties.map_color = Some(map);
    b
}

/// An End Gate block that draws nothing: its look, if any, is a 3-D mesh.
fn invisible(id: &str) -> Block {
    let mut b = gate(id, "minecraft:barrier", MAP_BLACK);
    b.properties.render_shape = Some(RenderShape::Invisible);
    b.properties.occludes = Some(false);
    b
}

/// A boolean state property of the block's own, with its default.
fn boolean(b: &mut Block, name: &str, default: bool) {
    b.state_properties.insert(name.into(), BlockStateProperty::Boolean);
    b.default_state.insert(name.into(), default.to_string());
}

/// Light `on` when the boolean `property` is true, `off` when false.
fn light_by(property: &str, on: u8, off: u8) -> StateLight {
    StateLight {
        properties: vec![property.into()],
        values: BTreeMap::from([("true".into(), on), ("false".into(), off)]),
        default: None,
    }
}

/// Java `Block.box` pixel boxes (0 to 16) as one shape for every state, in block units.
fn shape(boxes: &[[f64; 6]]) -> BlockShapes {
    BlockShapes {
        properties: Vec::new(),
        values: BTreeMap::new(),
        default: Some(boxes.iter().map(|b| b.map(|v| v / 16.0)).collect()),
    }
}

/// The same pixel boxes as outline and collision, as Java's `getShape` gives both.
fn solid_shape(b: &mut Block, boxes: &[[f64; 6]]) {
    let s = shape(boxes);
    b.shapes = Some(s.clone());
    b.collision_shapes = Some(s);
}
