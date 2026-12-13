//! The metropolis's custom blocks (city spec §5.2), ported from the Java `CityFixtureBlocks`,
//! `CityFurnitureBlocks`, `CityPavingBlocks` and `CashContent`: 94 blocks, every one but
//! `hospital_receiver` with its block item.
//!
//! - **Single-block fixtures** (41): desks, chairs, counters, streetlights, metro-station
//!   pieces, restaurant and park fixtures, the playground and the casino decor. Each turns
//!   with `facing` (the template's: a glazed terracotta places facing its placer, as Java did);
//!   the lights add `lit` (light 15), the food display `meal` and `moving`, the swing seat and
//!   the seesaw `moving`; the streetlight pole has only `footing`.
//! - **Multi-block furniture** (48): `facing`, plus `part` (`anchor` or `xN_yN_zN`, north-
//!   authored offsets from the anchor) on every piece bigger than one block, and its look
//!   (`lit`, `pattern` or `signal`) and the sidewalk pieces' `step`. Sizes, parts and
//!   shapes come from `assets/goudatry/city_furniture/placement.json`, read here at start.
//!   The anchor of any part is `pos - turn(offset(part), facing)` (spec §8.5: no per-part
//!   marker block entities).
//! - **Paving slabs**: gray, white and yellow concrete slabs for the street half steps.
//! - **Service blocks**: `depot_terminal` (block entity `goudatry:depot_terminal`, which
//!   generation fills with its city key) and `hospital_receiver` (unbreakable, no item, no loot).
//!
//! Shapes (outline and collision, by `facing`, `part`, `step` and `footing`) are Java's
//! north-authored boxes, turned clockwise per quarter turn. Java let a few boxes reach outside
//! their block (the swing frame's top beam, the seesaw's plank); here every box is clipped to
//! its cell (up to 1.5 high, as a fence), and a fixture whose outline lies wholly outside its
//! cell (the hanging swing seat) gets a small box so it can still be hit.
//!
//! Block entities ([`register`], called from registration):
//! - `goudatry:city_furniture_storage` sits on a storage piece's anchor only (a state-aware
//!   factory) and is a real container of 9, 18 or 27 slots that opens a vanilla chest menu.
//! - `goudatry:city_fixture_animation` (food display, swing seat, seesaw, park fountain nozzle) and
//!   `goudatry:depot_terminal` are declared with empty data.
//!
//! **Stubs for later gameplay passes** (Java behaviour not ported yet): opening storage from a
//! non-anchor part, placing a whole multi-block piece from its item and removing it together
//! (until then a player places single parts, and only the anchor drops the item), seats,
//! beds, the lamps' toggle, the traffic-signal cycle, sinks/coolers/stove/washer/copier/ATM/
//! vending/post-box uses, the animated fixtures' motion and the depot terminal's economy.
//! Every block drops itself (Java's loot, from the anchor only on multi-block pieces).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use mod_api::serde_json::{self, Value};
use mod_api::{
    Block, BlockEntityEvent, BlockEntityPart, BlockPart, BlockProperties, BlockShapes, BlockStateProperty, Compound,
    LevelSide, ModContainer, PushReaction, Registrar, StateLight, StatefulBlockEntityEvent,
};

const PLACEMENT_JSON: &str = include_str!("../../../assets/goudatry/city_furniture/placement.json");
const FIXTURES_JSON: &str = include_str!("../../../assets/goudatry/city_furniture/fixtures.json");

/// Block entity type of a storage furniture anchor.
pub const FURNITURE_STORAGE: &str = "goudatry:city_furniture_storage";
/// Block entity type of the animated fixtures (food display, swing seat, seesaw, fountain nozzle).
pub const FIXTURE_ANIMATION: &str = "goudatry:city_fixture_animation";
/// Block entity type of the depot terminal.
pub const DEPOT_TERMINAL: &str = "goudatry:depot_terminal";

/// The template of every block that turns: glazed terracotta has a horizontal `facing`, faces
/// its placer and has no other behaviour.
const FACING_TEMPLATE: &str = "minecraft:white_glazed_terracotta";
/// The template of the plain service blocks.
const PLAIN_TEMPLATE: &str = "minecraft:iron_block";

#[derive(Clone, Copy)]
enum Sound {
    Wood,
    Wool,
    Metal,
    Stone,
    Glass,
    Grass,
}

impl Sound {
    /// A vanilla block with these sounds.
    fn block(self) -> &'static str {
        match self {
            Sound::Wood => "minecraft:oak_planks",
            Sound::Wool => "minecraft:white_wool",
            Sound::Metal => "minecraft:iron_block",
            Sound::Stone => "minecraft:stone",
            Sound::Glass => "minecraft:glass",
            Sound::Grass => "minecraft:grass_block",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    /// `lit`, light 15 when lit, hardness 2.5 (Java `litFixture`).
    Lit,
    /// `meal` and `moving` (the animated food display).
    Food,
    /// `moving` (swing seat, seesaw).
    Moving,
}

use Kind::*;
use Sound::*;

/// A single-block fixture: id, sounds, light, kind.
const FIXTURES: &[(&str, Sound, u8, Kind)] = &[
    ("city_desk", Wood, 0, Plain),
    ("city_monitor", Metal, 0, Plain),
    ("city_task_chair", Wool, 0, Plain),
    ("city_filing_cabinet", Metal, 0, Plain),
    ("city_counter", Wood, 0, Plain),
    ("city_booth_seat", Wool, 0, Plain),
    ("city_streetlight_head", Metal, 0, Lit),
    ("metro_strip_light", Metal, 0, Lit),
    ("metro_platform_bench", Wood, 0, Plain),
    ("metro_route_sign", Metal, 0, Plain),
    ("metro_busker_case", Wool, 0, Plain),
    ("city_restaurant_table", Wood, 0, Plain),
    ("city_dining_chair", Wood, 0, Plain),
    ("city_cash_register", Metal, 0, Plain),
    ("city_ceiling_light", Metal, 0, Lit),
    ("city_food_display", Glass, 0, Food),
    ("city_park_bench", Wood, 0, Plain),
    ("city_park_drinking_fountain", Metal, 0, Plain),
    ("city_park_fountain_nozzle", Stone, 6, Plain),
    ("city_play_slide_top", Metal, 0, Plain),
    ("city_play_slide_chute", Metal, 0, Plain),
    ("city_play_slide_exit", Metal, 0, Plain),
    ("city_play_swing_frame", Metal, 0, Plain),
    ("city_play_swing_seat", Wood, 0, Moving),
    ("city_play_seesaw", Wood, 0, Moving),
    ("casino_bar_stool", Wool, 0, Plain),
    ("casino_club_chair", Wool, 0, Plain),
    ("casino_booth", Wool, 0, Plain),
    ("casino_bar_counter", Wood, 0, Plain),
    ("casino_back_bar", Wood, 12, Plain),
    ("casino_chandelier", Glass, 15, Plain),
    ("casino_wall_sconce", Metal, 14, Plain),
    ("casino_floor_light", Metal, 11, Plain),
    ("casino_velvet_rope", Metal, 0, Plain),
    ("casino_velvet_rope_span", Wool, 0, Plain),
    ("casino_planter", Metal, 0, Plain),
    ("casino_cocktail_table", Stone, 7, Plain),
    ("casino_room_phone", Metal, 3, Plain),
    ("casino_deposit_boxes", Metal, 0, Plain),
    ("casino_gold_bars", Metal, 0, Plain),
];

/// A multi-block furniture piece (Java `CityFurnitureBlocks.Piece`): id, sounds, storage rows.
const PIECES: &[(&str, Sound, u8)] = &[
    ("city_sofa_left", Wool, 0),
    ("city_sofa_middle", Wool, 0),
    ("city_sofa_right", Wool, 0),
    ("city_armchair", Wool, 0),
    ("city_coffee_table", Wood, 0),
    ("city_tv_stand", Wood, 1),
    ("city_floor_lamp", Metal, 0),
    ("city_bookshelf_half", Wood, 1),
    ("city_bookshelf_full", Wood, 2),
    ("city_home_rug", Wool, 0),
    ("city_houseplant_small", Grass, 0),
    ("city_houseplant_tall", Grass, 0),
    ("city_refrigerator", Metal, 3),
    ("city_stove_oven", Metal, 0),
    ("city_kitchen_sink", Stone, 0),
    ("city_base_cabinet", Wood, 2),
    ("city_wall_cabinet", Wood, 2),
    ("city_kitchen_table", Wood, 0),
    ("city_kitchen_chair", Wood, 0),
    ("city_single_bed", Wool, 0),
    ("city_double_bed", Wool, 0),
    ("city_bedside_lamp", Wood, 0),
    ("city_wardrobe", Wood, 3),
    ("city_dresser", Wood, 2),
    ("city_toilet", Stone, 0),
    ("city_bathroom_vanity", Stone, 0),
    ("city_bathtub", Stone, 0),
    ("city_washing_machine", Metal, 0),
    ("city_hospital_bed", Metal, 0),
    ("city_heart_monitor", Metal, 0),
    ("city_cell_bench", Metal, 0),
    ("city_fire_gear_rack", Metal, 2),
    ("city_grocery_aisle_shelf", Metal, 3),
    ("city_clothing_rack", Metal, 2),
    ("city_water_cooler", Metal, 0),
    ("city_office_copier", Metal, 0),
    ("city_wall_whiteboard", Metal, 0),
    ("city_lobby_reception_desk", Wood, 1),
    ("city_waiting_chairs", Metal, 0),
    ("city_atm", Metal, 0),
    ("city_vending_machine", Metal, 0),
    ("city_litter_bin", Metal, 0),
    ("city_bus_shelter", Metal, 0),
    ("city_fire_hydrant", Metal, 0),
    ("city_post_box", Metal, 0),
    ("city_phone_booth", Glass, 0),
    ("city_traffic_signal", Metal, 0),
    ("city_cafe_umbrella_table", Wood, 0),
];

/// Sidewalk pieces that can stand on a street's half-slab step (`step`).
const STEP_PIECES: &[&str] = &["city_bus_shelter", "city_fire_hydrant", "city_post_box", "city_phone_booth", "city_litter_bin"];

const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

/// One block of a furniture piece.
#[derive(Clone, Debug)]
pub struct FurniturePart {
    /// `anchor` or `xN_yN_zN`.
    pub name: String,
    /// North-authored offset from the anchor (local +Z is the back; the front faces north).
    pub offset: [i32; 3],
    outline: Vec<[f64; 6]>,
    collision: Vec<[f64; 6]>,
}

/// A multi-block furniture piece, read from the placement guide.
#[derive(Clone, Debug)]
pub struct FurnitureSpec {
    /// Width (local x), height, depth (local z).
    pub size: [i32; 3],
    /// The anchor first, then the other parts in Java's `PartName` order.
    pub parts: Vec<FurniturePart>,
    /// The look property (`lit`, `pattern` or `signal`), its values and its default.
    pub look: Option<(String, Vec<String>, String)>,
    /// Rows of nine storage slots (0: none).
    pub storage_rows: u8,
    /// Whether it carries `step`.
    pub step: bool,
}

/// Every furniture piece by registry path (`city_sofa_left`...).
pub fn furniture() -> &'static BTreeMap<&'static str, FurnitureSpec> {
    static SPECS: OnceLock<BTreeMap<&'static str, FurnitureSpec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        let root: Value = serde_json::from_str(PLACEMENT_JSON).expect("city furniture placement guide parses");
        let fixtures = &root["fixtures"];
        PIECES
            .iter()
            .map(|&(id, _, rows)| {
                let f = &fixtures[id];
                assert!(f.is_object(), "no placement entry for city furniture {id}");
                let size = triple(&f["size"]);
                let look = f["properties"].as_object().and_then(|m| m.iter().next()).map(|(k, v)| {
                    let values: Vec<String> = v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect();
                    let default = f["defaults"][k.as_str()].as_str().map(str::to_owned).unwrap_or_else(|| values[0].clone());
                    (k.clone(), values, default)
                });
                // Every look fills the same cells; the default (or only) one gives the shapes.
                let cells = f["cells"].as_object().expect("furniture cells");
                let chosen = look.as_ref().and_then(|(_, _, d)| cells.get(d.as_str())).unwrap_or_else(|| cells.values().next().expect("one look"));
                let mut parts: Vec<FurniturePart> = chosen
                    .as_object()
                    .expect("furniture parts")
                    .iter()
                    .map(|(name, p)| FurniturePart {
                        name: name.clone(),
                        offset: triple(&p["offset"]),
                        outline: boxes(&p["outline"]),
                        collision: boxes(&p["collision"]),
                    })
                    .collect();
                parts.sort_by_key(|p| (p.name != "anchor", p.offset));
                (id, FurnitureSpec { size, parts, look, storage_rows: rows, step: STEP_PIECES.contains(&id) })
            })
            .collect()
    })
}

fn triple(v: &Value) -> [i32; 3] {
    let a = |i: usize| v[i].as_i64().unwrap_or(0) as i32;
    [a(0), a(1), a(2)]
}

fn boxes(v: &Value) -> Vec<[f64; 6]> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let b = b.as_array()?;
            (b.len() == 6).then(|| std::array::from_fn(|i| b[i].as_f64().unwrap_or(0.0)))
        })
        .collect()
}

/// The fixture shapes: id -> (outline, collision), north-authored pixels.
fn fixture_shapes() -> BTreeMap<String, (Vec<[f64; 6]>, Vec<[f64; 6]>)> {
    let root: Value = serde_json::from_str(FIXTURES_JSON).expect("city fixture shapes parse");
    root["fixtures"]
        .as_object()
        .expect("fixture shapes")
        .iter()
        .map(|(id, s)| (id.clone(), (boxes(&s["outline"]), boxes(&s["collision"]))))
        .collect()
}

/// The blocks of furniture piece `id` (a registry path such as `city_double_bed`), north-
/// authored: `(offset from the anchor, block string with facing=north)`. Turn a placement with
/// `Rot::to_world` on the offset and `BlockSink::set_rotated` on the string. `look` picks a
/// `lit`/`pattern`/`signal` value (the default when `None`); `on_step` stands a sidewalk piece
/// on a half-slab step (its bottom blocks carry the slab footing). Every string is in
/// [`FURNITURE_BLOCKS`]. Empty for an unknown id.
pub fn furniture_cells(id: &str, look: Option<&str>, on_step: bool) -> Vec<([i32; 3], String)> {
    let Some(spec) = furniture().get(id) else { return Vec::new() };
    spec.parts
        .iter()
        .map(|p| {
            let mut props = String::from("facing=north");
            if spec.parts.len() > 1 {
                props.push_str(",part=");
                props.push_str(&p.name);
            }
            if let Some((k, values, default)) = &spec.look {
                let v = look.filter(|l| values.iter().any(|v| v == l)).unwrap_or(default);
                props.push_str(&format!(",{k}={v}"));
            }
            if spec.step {
                props.push_str(match (on_step, p.offset[1] == 0) {
                    (false, _) => ",step=none",
                    (true, true) => ",step=base",
                    (true, false) => ",step=upper",
                });
            }
            (p.offset, format!("goudatry:{id}[{props}]"))
        })
        .collect()
}

/// The anchor of the furniture block at `pos` with `facing` and `part` (spec §8.5): the anchor is
/// the part's north-authored offset turned to `facing`, taken back from `pos`.
#[allow(dead_code)] // For the furniture gameplay pass (storage from any part, breaking together).
pub fn furniture_anchor(id: &str, pos: [i32; 3], facing: &str, part: &str) -> Option<[i32; 3]> {
    let spec = furniture().get(id)?;
    let p = spec.parts.iter().find(|p| p.name == part)?;
    let turns = FACINGS.iter().position(|&f| f == facing)?;
    let [mut x, y, mut z] = p.offset;
    for _ in 0..turns {
        (x, z) = (-z, x);
    }
    Some([pos[0] - x, pos[1] - y, pos[2] - z])
}

// ---- shapes ----

/// A north-authored pixel box turned `turns` quarter turns clockwise (Java's `(x, z) -> (16 - z, x)`).
fn turn_box(b: [f64; 6], turns: usize) -> [f64; 6] {
    let [mut x0, y0, mut z0, mut x1, y1, mut z1] = b;
    for _ in 0..turns {
        (x0, z0, x1, z1) = (16.0 - z1, x0, 16.0 - z0, x1);
    }
    [x0, y0, z0, x1, y1, z1]
}

/// Pixel boxes into block units, clipped to the cell (up to 1.5 high); empty boxes dropped.
fn to_units(boxes: impl IntoIterator<Item = [f64; 6]>, lift: f64) -> Vec<[f64; 6]> {
    boxes
        .into_iter()
        .filter_map(|b| {
            let c = |v: f64, hi: f64| (v / 16.0).clamp(0.0, hi);
            let r = [c(b[0], 1.0), c(b[1] + lift * 16.0, 1.5), c(b[2], 1.0), c(b[3], 1.0), c(b[4] + lift * 16.0, 1.5), c(b[5], 1.0)];
            (r[3] > r[0] && r[4] > r[1] && r[5] > r[2]).then_some(r)
        })
        .collect()
}

/// A fallback outline for a fixture drawn wholly outside its cell, so it can still be hit.
const HIT_BOX: [f64; 6] = [0.25, 0.0, 0.25, 0.75, 0.25, 0.75];
/// The half-slab footing of a pole or step piece, in block units.
const FOOTING: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 0.5, 1.0];

/// The most boxes the host takes in one state's shape.
const MAX_BOXES: usize = 16;

/// Folds a shape down to [`MAX_BOXES`]: while there are too many, the two boxes whose bounding
/// box adds the least volume over the pair become that bounding box. Java's detailed outlines
/// (the task chair's 21 boxes, the busker case's 22) lose only fine detail.
fn cap_boxes(mut boxes: Vec<[f64; 6]>) -> Vec<[f64; 6]> {
    let vol = |b: &[f64; 6]| (b[3] - b[0]) * (b[4] - b[1]) * (b[5] - b[2]);
    let union = |a: &[f64; 6], b: &[f64; 6]| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])]
    };
    while boxes.len() > MAX_BOXES {
        let mut best = (f64::INFINITY, 0, 1);
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let cost = vol(&union(&boxes[i], &boxes[j])) - vol(&boxes[i]) - vol(&boxes[j]);
                if cost < best.0 {
                    best = (cost, i, j);
                }
            }
        }
        let (_, i, j) = best;
        let merged = union(&boxes[i], &boxes[j]);
        boxes.swap_remove(j);
        boxes[i] = merged;
    }
    boxes
}

fn shapes(properties: &[&str], values: BTreeMap<String, Vec<[f64; 6]>>) -> BlockShapes {
    let values = values.into_iter().map(|(k, v)| (k, cap_boxes(v))).collect();
    BlockShapes { properties: properties.iter().map(|s| s.to_string()).collect(), values, default: None }
}

/// Outline and collision of a facing fixture.
fn fixture_block_shapes(outline: &[[f64; 6]], collision: &[[f64; 6]]) -> (BlockShapes, BlockShapes) {
    let mut out = BTreeMap::new();
    let mut col = BTreeMap::new();
    for (t, f) in FACINGS.iter().enumerate() {
        let mut o = to_units(outline.iter().map(|&b| turn_box(b, t)), 0.0);
        if o.is_empty() {
            o.push(HIT_BOX);
        }
        out.insert(f.to_string(), o);
        col.insert(f.to_string(), to_units(collision.iter().map(|&b| turn_box(b, t)), 0.0));
    }
    (shapes(&["facing"], out), shapes(&["facing"], col))
}

/// Outline and collision of a furniture piece, by facing, part and step.
fn furniture_block_shapes(spec: &FurnitureSpec) -> (BlockShapes, BlockShapes) {
    let multi = spec.parts.len() > 1;
    let steps: &[&str] = if spec.step { &["none", "base", "upper"] } else { &[""] };
    let mut props = vec!["facing"];
    if multi {
        props.push("part");
    }
    if spec.step {
        props.push("step");
    }
    let mut out = BTreeMap::new();
    let mut col = BTreeMap::new();
    for (t, f) in FACINGS.iter().enumerate() {
        for p in &spec.parts {
            for &step in steps {
                let mut key = f.to_string();
                if multi {
                    key = format!("{key},{}", p.name);
                }
                if spec.step {
                    key = format!("{key},{step}");
                }
                let lift = if step == "base" || step == "upper" { 0.5 } else { 0.0 };
                let mut o = to_units(p.outline.iter().map(|&b| turn_box(b, t)), lift);
                let mut c = to_units(p.collision.iter().map(|&b| turn_box(b, t)), lift);
                if step == "base" {
                    o.push(FOOTING);
                    c.push(FOOTING);
                }
                if o.is_empty() {
                    o.push(HIT_BOX);
                }
                out.insert(key.clone(), o);
                col.insert(key, c);
            }
        }
    }
    (shapes(&props, out), shapes(&props, col))
}

// ---- declarations ----

fn boolean() -> BlockStateProperty {
    BlockStateProperty::Boolean
}

fn enumeration(values: &[&str]) -> BlockStateProperty {
    BlockStateProperty::Enum { values: values.iter().map(|s| s.to_string()).collect() }
}

fn base(id: &str, template: &str, sound: Sound, hardness: f32) -> Block {
    let mut b = Block::new(format!("goudatry:{id}"), template);
    b.properties = BlockProperties {
        hardness: Some(hardness),
        explosion_resistance: Some(hardness),
        requires_tool: Some(false),
        sounds: Some(sound.block().into()),
        occludes: Some(false),
        ..Default::default()
    };
    b
}

fn light_table(properties: &[&str], values: &[(&str, u8)]) -> StateLight {
    StateLight {
        properties: properties.iter().map(|s| s.to_string()).collect(),
        values: values.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
        default: Some(0),
    }
}

fn declare_fixtures(out: &mut Vec<Block>) {
    let table = fixture_shapes();
    for &(id, sound, light, kind) in FIXTURES {
        let (outline, collision) = table.get(id).cloned().unwrap_or_default();
        let mut b = base(id, FACING_TEMPLATE, sound, if kind == Lit { 2.5 } else { 2.0 });
        if light > 0 {
            b.properties.light = Some(light);
        }
        match kind {
            Plain => {}
            Lit => {
                b.state_properties.insert("lit".into(), boolean());
                b.default_state.insert("lit".into(), "true".into());
                b.state_light = Some(light_table(&["lit"], &[("true", 15), ("false", 0)]));
            }
            Food => {
                b.state_properties.insert("meal".into(), enumeration(&["pizza", "ramen", "tacos", "bbq", "bakery", "grocery"]));
                b.state_properties.insert("moving".into(), boolean());
                b.default_state.insert("meal".into(), "pizza".into());
                b.default_state.insert("moving".into(), "false".into());
            }
            Moving => {
                b.state_properties.insert("moving".into(), boolean());
                b.default_state.insert("moving".into(), "false".into());
            }
        }
        let (o, c) = fixture_block_shapes(&outline, &collision);
        b.shapes = Some(o);
        b.collision_shapes = Some(c);
        out.push(b);
    }

    // The streetlight pole: no facing, `footing` stands it in a sidewalk's half slab.
    let (outline, collision) = table.get("city_streetlight_pole").cloned().unwrap_or_default();
    let mut b = base("city_streetlight_pole", PLAIN_TEMPLATE, Metal, 2.5);
    b.state_properties.insert("footing".into(), boolean());
    b.default_state.insert("footing".into(), "false".into());
    let mut o = BTreeMap::new();
    let mut c = BTreeMap::new();
    for footing in ["false", "true"] {
        let mut ob = to_units(outline.iter().copied(), 0.0);
        let mut cb = to_units(collision.iter().copied(), 0.0);
        if footing == "true" {
            ob.push(FOOTING);
            cb.push(FOOTING);
        }
        o.insert(footing.to_string(), ob);
        c.insert(footing.to_string(), cb);
    }
    b.shapes = Some(shapes(&["footing"], o));
    b.collision_shapes = Some(shapes(&["footing"], c));
    out.push(b);
}

fn declare_furniture(out: &mut Vec<Block>) {
    let specs = furniture();
    for &(id, sound, _) in PIECES {
        let spec = &specs[id];
        let mut b = base(id, FACING_TEMPLATE, sound, 2.0);
        b.properties.push_reaction = Some(PushReaction::Immoveable);
        if spec.parts.len() > 1 {
            let names: Vec<&str> = spec.parts.iter().map(|p| p.name.as_str()).collect();
            b.state_properties.insert("part".into(), enumeration(&names));
            b.default_state.insert("part".into(), "anchor".into());
        }
        if let Some((k, values, default)) = &spec.look {
            let prop = if k == "lit" { boolean() } else { BlockStateProperty::Enum { values: values.clone() } };
            b.state_properties.insert(k.clone(), prop);
            b.default_state.insert(k.clone(), default.clone());
        }
        if spec.step {
            b.state_properties.insert("step".into(), enumeration(&["none", "base", "upper"]));
            b.default_state.insert("step".into(), "none".into());
        }
        b.state_light = match id {
            "city_floor_lamp" => Some(light_table(&["lit", "part"], &[("true,x0_y1_z0", 12)])),
            "city_bedside_lamp" => Some(light_table(&["lit"], &[("true", 10)])),
            "city_vending_machine" => Some(light_table(&["part"], &[("x0_y1_z0", 8)])),
            "city_traffic_signal" => {
                Some(light_table(&["signal", "part"], &[("red,x0_y2_z0", 4), ("amber,x0_y2_z0", 4), ("green,x0_y2_z0", 4)]))
            }
            _ => None,
        };
        let (o, c) = furniture_block_shapes(spec);
        b.shapes = Some(o);
        b.collision_shapes = Some(c);
        out.push(b);
    }
}

fn declare_service(out: &mut Vec<Block>) {
    // Street half-step slabs: concrete slabs (Java `ofFullCopy(concrete)`), concrete's map colours.
    for (id, map_color) in [("gray_concrete_slab", 21u8), ("white_concrete_slab", 8), ("yellow_concrete_slab", 18)] {
        let mut b = Block::new(format!("goudatry:{id}"), "minecraft:smooth_stone_slab");
        b.properties = BlockProperties {
            hardness: Some(1.8),
            explosion_resistance: Some(1.8),
            map_color: Some(map_color),
            ..Default::default()
        };
        out.push(b);
    }

    // The depot terminal (Java `strength(2)`): its block entity holds the city key.
    let mut terminal = base("depot_terminal", PLAIN_TEMPLATE, Metal, 2.0);
    terminal.properties.occludes = None;
    out.push(terminal);

    // The hospital receiver: unbreakable, unmovable, no item and no loot.
    let mut receiver = Block::new("goudatry:hospital_receiver", PLAIN_TEMPLATE).with_item(false);
    receiver.properties = BlockProperties {
        hardness: Some(-1.0),
        explosion_resistance: Some(3_600_000.0),
        push_reaction: Some(PushReaction::Immoveable),
        ..Default::default()
    };
    out.push(receiver);
}

/// Every city block, in a fixed order.
pub fn declare(out: &mut Vec<Block>) {
    declare_fixtures(out);
    declare_furniture(out);
    declare_service(out);
}

// ---- block entities ----

/// The storage factory: a storage piece's block entity exists on its anchor only.
struct AnchorStorage;

#[mod_api::horizon_part]
impl BlockPart for AnchorStorage {}

#[mod_api::horizon_part]
impl BlockEntityPart for AnchorStorage {
    fn stateful_block_entity(&self, _host: &dyn mod_api::Host, event: &mut StatefulBlockEntityEvent<'_>) {
        event.stateful = true;
    }

    fn block_entity(&self, level: LevelSide, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let host = match level {
            LevelSide::Server(h) | LevelSide::Client(h) => h,
        };
        match host.state_property(event.state, "part") {
            None | Some("anchor") => Some(Compound::new()),
            Some(_) => None,
        }
    }
}

/// Declares the city's block entity types and the storage containers. Call once from the
/// registration hook (after or before `blocks`; the types name their blocks by id).
pub fn register(r: &mut dyn Registrar) {
    let storage: Vec<&str> = PIECES.iter().filter(|p| p.2 > 0).map(|p| p.0).collect();
    let kind = r.block_entity_type("city_furniture_storage").blocks(&storage).build();
    // Refused only as a duplicate: a second call would keep the first.
    let _ = r.block_entity_part(&kind, AnchorStorage);
    for &(id, _, rows) in PIECES.iter().filter(|p| p.2 > 0) {
        let slots = rows as usize * 9;
        let all: Vec<usize> = (0..slots).collect();
        let block = r.block_key(&format!("goudatry:{id}"));
        r.block_container(
            &block,
            ModContainer {
                slots,
                faces: std::array::from_fn(|_| all.clone()),
                inputs: all.clone(),
                outputs: all.clone(),
                menu: Some(format!("minecraft:generic_9x{rows}")),
            },
        );
    }
    // Behaviour stubs: the animation and terminal passes attach their parts to these.
    r.block_entity_type("city_fixture_animation")
        .blocks(&["city_food_display", "city_play_swing_seat", "city_play_seesaw", "city_park_fountain_nozzle"])
        .build();
    r.block_entity_type("depot_terminal").blocks(&["depot_terminal"]).build();
}

// ---- generated by gen_states.py: do not edit below ----

/// Every north-facing furniture part state `furniture_cells` can give.
pub const FURNITURE_BLOCKS: &[&str] = &[
    "goudatry:city_armchair[facing=north]",
    "goudatry:city_atm[facing=north,part=anchor]",
    "goudatry:city_atm[facing=north,part=x0_y1_z0]",
    "goudatry:city_base_cabinet[facing=north]",
    "goudatry:city_bathroom_vanity[facing=north,part=anchor]",
    "goudatry:city_bathroom_vanity[facing=north,part=x0_y1_z0]",
    "goudatry:city_bathtub[facing=north,part=anchor]",
    "goudatry:city_bathtub[facing=north,part=x0_y0_z1]",
    "goudatry:city_bedside_lamp[facing=north,lit=false]",
    "goudatry:city_bedside_lamp[facing=north,lit=true]",
    "goudatry:city_bookshelf_full[facing=north,part=anchor]",
    "goudatry:city_bookshelf_full[facing=north,part=x0_y1_z0]",
    "goudatry:city_bookshelf_half[facing=north]",
    "goudatry:city_bus_shelter[facing=north,part=anchor,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=anchor,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y0_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y0_z1,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y1_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y1_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y1_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y1_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y2_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y2_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y2_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x0_y2_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y0_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y0_z0,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y0_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y0_z1,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y1_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y1_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y1_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y1_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y2_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y2_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y2_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x1_y2_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y0_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y0_z0,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y0_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y0_z1,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y1_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y1_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y1_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y1_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y2_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y2_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y2_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x2_y2_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y0_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y0_z0,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y0_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y0_z1,step=base]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y1_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y1_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y1_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y1_z1,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y2_z0,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y2_z0,step=upper]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y2_z1,step=none]",
    "goudatry:city_bus_shelter[facing=north,part=x3_y2_z1,step=upper]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=anchor]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z0]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z2]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y0_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y1_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z0]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z2]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y0_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z0]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z1]",
    "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z2]",
    "goudatry:city_cell_bench[facing=north,part=anchor]",
    "goudatry:city_cell_bench[facing=north,part=x1_y0_z0]",
    "goudatry:city_clothing_rack[facing=north,part=anchor]",
    "goudatry:city_clothing_rack[facing=north,part=x0_y1_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x1_y0_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x1_y1_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x2_y0_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x2_y1_z0]",
    "goudatry:city_coffee_table[facing=north,part=anchor]",
    "goudatry:city_coffee_table[facing=north,part=x1_y0_z0]",
    "goudatry:city_double_bed[facing=north,part=anchor]",
    "goudatry:city_double_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z0]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z1]",
    "goudatry:city_dresser[facing=north]",
    "goudatry:city_fire_gear_rack[facing=north,part=anchor]",
    "goudatry:city_fire_gear_rack[facing=north,part=x0_y1_z0]",
    "goudatry:city_fire_gear_rack[facing=north,part=x1_y0_z0]",
    "goudatry:city_fire_gear_rack[facing=north,part=x1_y1_z0]",
    "goudatry:city_fire_hydrant[facing=north,step=none]",
    "goudatry:city_fire_hydrant[facing=north,step=base]",
    "goudatry:city_floor_lamp[facing=north,part=anchor,lit=false]",
    "goudatry:city_floor_lamp[facing=north,part=anchor,lit=true]",
    "goudatry:city_floor_lamp[facing=north,part=x0_y1_z0,lit=false]",
    "goudatry:city_floor_lamp[facing=north,part=x0_y1_z0,lit=true]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=anchor]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x0_y1_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y0_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y1_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y0_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y1_z0]",
    "goudatry:city_heart_monitor[facing=north,part=anchor]",
    "goudatry:city_heart_monitor[facing=north,part=x0_y1_z0]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=medallion]",
    "goudatry:city_hospital_bed[facing=north,part=anchor]",
    "goudatry:city_hospital_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_houseplant_small[facing=north]",
    "goudatry:city_houseplant_tall[facing=north,part=anchor]",
    "goudatry:city_houseplant_tall[facing=north,part=x0_y1_z0]",
    "goudatry:city_kitchen_chair[facing=north]",
    "goudatry:city_kitchen_sink[facing=north,part=anchor]",
    "goudatry:city_kitchen_sink[facing=north,part=x0_y1_z0]",
    "goudatry:city_kitchen_table[facing=north]",
    "goudatry:city_litter_bin[facing=north,step=none]",
    "goudatry:city_litter_bin[facing=north,step=base]",
    "goudatry:city_lobby_reception_desk[facing=north,part=anchor]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x0_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z1]",
    "goudatry:city_office_copier[facing=north,part=anchor]",
    "goudatry:city_office_copier[facing=north,part=x0_y1_z0]",
    "goudatry:city_office_copier[facing=north,part=x1_y0_z0]",
    "goudatry:city_office_copier[facing=north,part=x1_y1_z0]",
    "goudatry:city_phone_booth[facing=north,part=anchor,step=none]",
    "goudatry:city_phone_booth[facing=north,part=anchor,step=base]",
    "goudatry:city_phone_booth[facing=north,part=x0_y1_z0,step=none]",
    "goudatry:city_phone_booth[facing=north,part=x0_y1_z0,step=upper]",
    "goudatry:city_post_box[facing=north,part=anchor,step=none]",
    "goudatry:city_post_box[facing=north,part=anchor,step=base]",
    "goudatry:city_post_box[facing=north,part=x0_y1_z0,step=none]",
    "goudatry:city_post_box[facing=north,part=x0_y1_z0,step=upper]",
    "goudatry:city_refrigerator[facing=north,part=anchor]",
    "goudatry:city_refrigerator[facing=north,part=x0_y1_z0]",
    "goudatry:city_single_bed[facing=north,part=anchor]",
    "goudatry:city_single_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_sofa_left[facing=north]",
    "goudatry:city_sofa_middle[facing=north]",
    "goudatry:city_sofa_right[facing=north]",
    "goudatry:city_stove_oven[facing=north]",
    "goudatry:city_toilet[facing=north]",
    "goudatry:city_traffic_signal[facing=north,part=anchor,signal=red]",
    "goudatry:city_traffic_signal[facing=north,part=anchor,signal=amber]",
    "goudatry:city_traffic_signal[facing=north,part=anchor,signal=green]",
    "goudatry:city_traffic_signal[facing=north,part=anchor,signal=off]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y1_z0,signal=red]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y1_z0,signal=amber]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y1_z0,signal=green]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y1_z0,signal=off]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y2_z0,signal=red]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y2_z0,signal=amber]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y2_z0,signal=green]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y2_z0,signal=off]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y3_z0,signal=red]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y3_z0,signal=amber]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y3_z0,signal=green]",
    "goudatry:city_traffic_signal[facing=north,part=x0_y3_z0,signal=off]",
    "goudatry:city_tv_stand[facing=north,part=anchor]",
    "goudatry:city_tv_stand[facing=north,part=x0_y1_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y0_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y1_z0]",
    "goudatry:city_vending_machine[facing=north,part=anchor]",
    "goudatry:city_vending_machine[facing=north,part=x0_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=anchor]",
    "goudatry:city_waiting_chairs[facing=north,part=x0_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y1_z0]",
    "goudatry:city_wall_cabinet[facing=north]",
    "goudatry:city_wall_whiteboard[facing=north,part=anchor]",
    "goudatry:city_wall_whiteboard[facing=north,part=x0_y1_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x1_y0_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x1_y1_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x2_y0_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x2_y1_z0]",
    "goudatry:city_wardrobe[facing=north,part=anchor]",
    "goudatry:city_wardrobe[facing=north,part=x0_y1_z0]",
    "goudatry:city_washing_machine[facing=north]",
    "goudatry:city_water_cooler[facing=north,part=anchor]",
    "goudatry:city_water_cooler[facing=north,part=x0_y1_z0]",
];

/// Every north-facing single-block fixture state, the paving slabs and the service blocks.
pub const FIXTURE_BLOCKS: &[&str] = &[
    "goudatry:casino_back_bar[facing=north]",
    "goudatry:casino_bar_counter[facing=north]",
    "goudatry:casino_bar_stool[facing=north]",
    "goudatry:casino_booth[facing=north]",
    "goudatry:casino_chandelier[facing=north]",
    "goudatry:casino_club_chair[facing=north]",
    "goudatry:casino_cocktail_table[facing=north]",
    "goudatry:casino_deposit_boxes[facing=north]",
    "goudatry:casino_floor_light[facing=north]",
    "goudatry:casino_gold_bars[facing=north]",
    "goudatry:casino_planter[facing=north]",
    "goudatry:casino_room_phone[facing=north]",
    "goudatry:casino_velvet_rope[facing=north]",
    "goudatry:casino_velvet_rope_span[facing=north]",
    "goudatry:casino_wall_sconce[facing=north]",
    "goudatry:city_booth_seat[facing=north]",
    "goudatry:city_cash_register[facing=north]",
    "goudatry:city_ceiling_light[facing=north,lit=true]",
    "goudatry:city_ceiling_light[facing=north,lit=false]",
    "goudatry:city_counter[facing=north]",
    "goudatry:city_desk[facing=north]",
    "goudatry:city_dining_chair[facing=north]",
    "goudatry:city_filing_cabinet[facing=north]",
    "goudatry:city_food_display[facing=north,meal=pizza,moving=false]",
    "goudatry:city_food_display[facing=north,meal=ramen,moving=false]",
    "goudatry:city_food_display[facing=north,meal=tacos,moving=false]",
    "goudatry:city_food_display[facing=north,meal=bbq,moving=false]",
    "goudatry:city_food_display[facing=north,meal=bakery,moving=false]",
    "goudatry:city_food_display[facing=north,meal=grocery,moving=false]",
    "goudatry:city_monitor[facing=north]",
    "goudatry:city_park_bench[facing=north]",
    "goudatry:city_park_drinking_fountain[facing=north]",
    "goudatry:city_park_fountain_nozzle[facing=north]",
    "goudatry:city_play_seesaw[facing=north,moving=false]",
    "goudatry:city_play_slide_chute[facing=north]",
    "goudatry:city_play_slide_exit[facing=north]",
    "goudatry:city_play_slide_top[facing=north]",
    "goudatry:city_play_swing_frame[facing=north]",
    "goudatry:city_play_swing_seat[facing=north,moving=false]",
    "goudatry:city_restaurant_table[facing=north]",
    "goudatry:city_streetlight_head[facing=north,lit=true]",
    "goudatry:city_streetlight_head[facing=north,lit=false]",
    "goudatry:city_streetlight_pole[footing=false]",
    "goudatry:city_streetlight_pole[footing=true]",
    "goudatry:city_task_chair[facing=north]",
    "goudatry:metro_busker_case[facing=north]",
    "goudatry:metro_platform_bench[facing=north]",
    "goudatry:metro_route_sign[facing=north]",
    "goudatry:metro_strip_light[facing=north,lit=true]",
    "goudatry:metro_strip_light[facing=north,lit=false]",
    "goudatry:gray_concrete_slab[type=bottom]",
    "goudatry:white_concrete_slab[type=bottom]",
    "goudatry:yellow_concrete_slab[type=bottom]",
    "goudatry:gray_concrete_slab[type=double]",
    "goudatry:depot_terminal",
    "goudatry:hospital_receiver",
];
