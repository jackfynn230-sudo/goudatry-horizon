//! The six farms of the rural ring and their approach roads (spec §4.19).
//!
//! Each farm is a 192 x 228 parcel (local x -96..95, z -114..113) whose local +Z
//! faces the city, at `(off, ∓260)`, `(∓260, off)` and `(-off, ∓260)` from the
//! centre with `off = 2352 + 264`, turned 1, 2 and 3 quarter turns, all turned again
//! by the estate's rotation so the empty sector always holds the manor. The parcel is
//! graded flat at `base_y` on a stone shelf (24 deep between piers on a 12 grid,
//! retaining walls at its edges down to the natural floor), 3 dirt under the top.
//!
//! The farm: a gravel lane and yard, two crop fields with water channels every 9
//! (wheat, carrots or potatoes by the farm's crop variant), a red barn with stalls,
//! a hay loft and animals, a furnished two-storey farmhouse with a porch, a silo, a
//! tractor, a paddock, a chicken coop, a kitchen garden and a well, inside an oak
//! fence with a 15-wide gate.
//!
//! The approach (local |x| <= 4, z 112..320) is a gravel road from the gate towards
//! the city on a straight ramp from the farm's base to the ground at its far end.

use std::sync::OnceLock;

use mod_api::{Compound, Tag};

use crate::city::blocks;
use crate::city::hash::hash2;
use crate::city::landmarks::canvas::{cached, jround, Canvas, Model};
use crate::city::types::{
    BlockSink, CityFloor, CityPlan, ColumnCtx, ColumnWriter, Dir, Frame, Natural, Plot, Rot, RuralKind, CORE_HALF,
};
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use crate::terrain::memo::Memo;

use super::rural_estate::{
    car, fix, ground_base, lamp_post, piece, planned, prepare, roof, roof_level, rotation, sofa, RoofStyle, Site,
};

/// Distance from the city centre to each farm's centre line.
pub const FARM_OFFSET: i32 = CORE_HALF + 264;
/// A farm's local footprint.
pub const AREA: Plot = Plot::new(-96, -114, 95, 113);
/// The approach road's local span (|x| <= 4).
pub const APPROACH_Z0: i32 = 112;
pub const APPROACH_Z1: i32 = 320;

/// Model cache tag (agent 5's rural range is 5000..5099); the sub key is the crop variant.
const TAG: u32 = 5001;
const SPAWN_TAG: &str = "goudatry_rural_farm";
/// The farmhouse smoker (local x, rise, z), written with its block entity.
const SMOKER: (i32, i32, i32) = (58, 1, 59);

/// One farm: its index (spec order), frame and crop variant (0..3).
#[allow(dead_code)] // For the plan core and the locate command.
#[derive(Clone, Copy, Debug)]
pub struct FarmSite {
    pub index: u8,
    pub frame: Frame,
    pub crop: u32,
}

/// The six farm frames computed from the plan (spec §4.19).
#[allow(dead_code)] // For the plan core and the locate command.
pub fn farm_sites(plan: &CityPlan) -> [FarmSite; 6] {
    std::array::from_fn(|i| FarmSite { index: i as u8, frame: computed_frame(plan, i as u8), crop: crop(plan, i as u8) })
}

fn computed_frame(plan: &CityPlan, i: u8) -> Frame {
    let off = FARM_OFFSET;
    const TURNS: [i64; 6] = [1, 1, 2, 2, 3, 3];
    let defs = [(off, -260), (off, 260), (-260, off), (260, off), (-off, -260), (-off, 260)];
    let base = rotation(plan);
    let (x, z) = defs[i as usize];
    let (dx, dz) = base.to_world(x, z);
    Frame::block(plan.centre_x + dx, plan.centre_z + dz, Rot::from_turns(TURNS[i as usize] + base.turns() as i64))
}

/// The farm's crop variant: field `f` grows `(crop + f) % 3` (wheat, carrots, potatoes).
fn crop(plan: &CityPlan, i: u8) -> u32 {
    (hash2(plan.layout_seed, i as i64, 0, 0x6661_726D_5F63_726F) % 3) as u32
}

/// Farm `i`'s frame (cheap), if the city has that farm.
fn frame_of(plan: &CityPlan, i: u8) -> Option<Frame> {
    match planned(plan, RuralKind::Farm(i)) {
        Some(site) => site.map(|s| s.frame),
        None => Some(computed_frame(plan, i)),
    }
}

/// Farm `i` (frame and base).
fn farm(plan: &CityPlan, i: u8) -> Option<Site> {
    match planned(plan, RuralKind::Farm(i)) {
        Some(site) => site,
        None => {
            let frame = computed_frame(plan, i);
            Some(Site { frame, base_y: ground_base(plan, 1 + i, frame.x, frame.z, MAX_Y - 34) })
        }
    }
}

/// The farm or approach holding (x, z): index, frame and local position.
fn locate(plan: &CityPlan, x: i32, z: i32, approach: bool) -> Option<(u8, Frame, i32, i32)> {
    (0..6u8).find_map(|i| {
        let f = frame_of(plan, i)?;
        let (lx, lz) = f.to_local(x, z);
        let hit = if approach { lx.abs() <= 4 && (APPROACH_Z0..=APPROACH_Z1).contains(&lz) } else { AREA.contains(lx, lz) };
        hit.then_some((i, f, lx, lz))
    })
}

pub fn in_farm(plan: &CityPlan, x: i32, z: i32) -> bool {
    locate(plan, x, z, false).is_some()
}

/// On a farm's approach road, outside the farm and outside the core mask (the plan
/// core grades the approach only there: inside the mask the core's streets and lots
/// own the columns, and the road meets them at the mask edge).
pub fn in_approach(plan: &CityPlan, x: i32, z: i32) -> bool {
    !crate::city::plan::roads::in_mask(x - plan.centre_x, z - plan.centre_z)
        && !in_farm(plan, x, z)
        && locate(plan, x, z, true).is_some()
}

/// The ground the approach of farm `i` meets past its far end: the planned grade
/// there, else the natural ground, never below `SEA_LEVEL + 1`.
fn approach_end(plan: &CityPlan, i: u8, frame: &Frame) -> i32 {
    static MEMO: OnceLock<Memo<(u64, i32, i32, u8), i32>> = OnceLock::new();
    let memo = MEMO.get_or_init(|| Memo::new(256));
    memo.get_or_compute((plan.seed, plan.id.cell_x, plan.id.cell_z, i), || {
        let (x, z) = frame.to_world(0, APPROACH_Z1 + 1);
        let y = match plan.grade(x, z) {
            Some(g) => g.floor() as i32,
            None => {
                let world = plan.world();
                Natural::of(&world, x, z).ground
            }
        };
        y.max(SEA_LEVEL + 1).min(MAX_Y - 34)
    })
}

/// The road's top block at local z on farm `i`'s approach.
fn road_y(plan: &CityPlan, i: u8, site: &Site, lz: i32) -> i32 {
    let end = approach_end(plan, i, &site.frame);
    let t = ((lz - APPROACH_Z0) as f64 / (APPROACH_Z1 - APPROACH_Z0) as f64).clamp(0.0, 1.0);
    jround(site.base_y as f64 + (end - site.base_y) as f64 * t)
}

/// The farms' and approaches' reshape: farms flat at `base + 1`; the approach at
/// its ramp with 4-block shoulders fading to the land.
#[allow(dead_code)] // For the plan core and the locate command.
pub fn floor(plan: &CityPlan, x: i32, z: i32) -> Option<CityFloor> {
    if let Some((i, _, _, _)) = locate(plan, x, z, false) {
        return farm(plan, i).map(|s| CityFloor::solid(s.base_y as f64 + 1.0));
    }
    for i in 0..6u8 {
        let Some(f) = frame_of(plan, i) else { continue };
        let (lx, lz) = f.to_local(x, z);
        if lx.abs() > 8 || !(APPROACH_Z0..=APPROACH_Z1).contains(&lz) {
            continue;
        }
        let site = farm(plan, i)?;
        let y = road_y(plan, i, &site, lz) as f64 + 1.0;
        let mut fl = CityFloor::solid(y);
        if lx.abs() > 4 {
            fl.weight = 1.0 - (lx.abs() - 4) as f64 / 5.0;
            fl.dry_only = true;
        }
        return Some(fl);
    }
    None
}

// ---------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------

/// The farms' owner-chain writer (`RURAL`).
pub struct Farm;

impl ColumnWriter for Farm {
    fn name(&self) -> &'static str {
        "rural farm"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        in_farm(plan, x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some((i, _, lx, lz)) = locate(plan, ctx.x, ctx.z, false) else { return };
        let Some(site) = farm(plan, i) else { return };
        let edge = lx == AREA.min_x || lx == AREA.max_x || lz == AREA.min_z || lz == AREA.max_z;
        let pier = lx.rem_euclid(12) == 0 && lz.rem_euclid(12) == 0;
        let deep = if edge || pier { None } else { Some(24) };
        prepare(ctx, sink, site.base_y, 12, 31, 4, deep);
        if edge || pier {
            // Retaining walls and piers show as stone bricks.
            if let Some(b) = blocks::id("minecraft:stone_bricks") {
                let lo = (ctx.natural.ground + 1).max(MIN_Y);
                for y in lo..=site.base_y - 4 {
                    sink.put([ctx.x, y, ctx.z], b);
                }
            }
        }
        let c = crop(plan, i);
        let model = cached(plan, TAG, (c as i32, 0), || build(c));
        model.write_column(plan, &site.frame, site.base_y, ctx, sink);
        if (lx, lz) == (SMOKER.0, SMOKER.2) {
            match blocks::id("minecraft:smoker[facing=south]") {
                Some(b) => {
                    let mut nbt = Compound::new();
                    nbt.insert("id".into(), Tag::String("minecraft:smoker".into()));
                    sink.set_be([ctx.x, site.base_y + SMOKER.1, ctx.z], b.rotated(site.frame.rot).name(), nbt);
                }
                None => sink.unlisted("minecraft:smoker[facing=south]"),
            }
        }
    }
}

/// The approach roads' owner-chain writer (`RURAL`, after [`Farm`]).
pub struct Approach;

impl ColumnWriter for Approach {
    fn name(&self) -> &'static str {
        "rural farm approach"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        in_approach(plan, x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some((i, _, lx, lz)) = locate(plan, ctx.x, ctx.z, true) else { return };
        let Some(site) = farm(plan, i) else { return };
        // The plan's grade is the reshaped ground here (its ramp meets the street grade
        // at the far end); the writer's own ramp only stands in without a plan answer.
        let y = plan.grade(ctx.x, ctx.z).map_or_else(|| road_y(plan, i, &site, lz), |g| g.floor() as i32);
        let n = ctx.natural;
        let top = n.water.map_or(n.ground, |w| w.max(n.ground));
        if top >= y {
            let air = blocks::air();
            for yy in y + 1..=(n.ground + 8).max(y + 5).min(MAX_Y - 1) {
                sink.put([ctx.x, yy, ctx.z], air);
            }
        }
        if let Some(stone) = blocks::id("minecraft:stone") {
            for yy in (n.ground + 1).max(MIN_Y)..y {
                sink.put([ctx.x, yy, ctx.z], stone);
            }
        }
        let surface = if lx.abs() == 4 { "minecraft:coarse_dirt" } else { "minecraft:gravel" };
        sink.set([ctx.x, y, ctx.z], surface);
    }
}

// ---------------------------------------------------------------------------
// The drawing (local frame; +Z is the gate and the city)
// ---------------------------------------------------------------------------

const GRAVEL: &str = "minecraft:gravel";
const FENCE: &str = "minecraft:oak_fence";
const HAY: &str = "minecraft:hay_block[axis=y]";
const HANGING: &str = "minecraft:lantern[hanging=true]";
const TERRACOTTA: &str = "minecraft:white_terracotta";
const SPRUCE: &str = "minecraft:spruce_planks";
const RAIL: &str = "minecraft:dark_oak_fence"; // a canvas connector, so rails join up
const CEILING_LIGHT: &str = "goudatry:city_ceiling_light[facing=north,lit=true]";
const CROPS: [&str; 3] = ["minecraft:wheat[age=7]", "minecraft:carrots[age=7]", "minecraft:potatoes[age=7]"];

const BARN_ROOF: RoofStyle = RoofStyle {
    full: "minecraft:dark_oak_planks",
    slab: "minecraft:dark_oak_slab[type=bottom]",
    stair: "minecraft:dark_oak_stairs[facing=north,half=bottom]",
    gable: "minecraft:red_concrete",
};

const HOUSE_ROOF: RoofStyle = RoofStyle {
    full: "minecraft:bricks",
    slab: "minecraft:brick_slab[type=bottom]",
    stair: "minecraft:brick_stairs[facing=north,half=bottom]",
    gable: TERRACOTTA,
};

fn build(crop: u32) -> Model {
    let mut c = Canvas::new(AREA);
    ground(&mut c);
    for (field, x0) in [(0u32, -90), (1, 10)] {
        crop_field(&mut c, x0, x0 + 80, CROPS[((crop + field) % 3) as usize]);
    }
    barn(&mut c);
    farmhouse(&mut c);
    silo(&mut c);
    tractor(&mut c);
    paddock(&mut c);
    coop(&mut c);
    kitchen_garden(&mut c);
    yard_details(&mut c);
    perimeter(&mut c);
    c.finish()
}

fn ground(c: &mut Canvas) {
    let dirt = c.k("minecraft:dirt");
    let grass = c.k("minecraft:grass_block");
    let gravel = c.k(GRAVEL);
    c.fill(AREA.min_x, AREA.max_x, -3, -1, AREA.min_z, AREA.max_z, dirt);
    c.fill(AREA.min_x, AREA.max_x, 0, 0, AREA.min_z, AREA.max_z, grass);
    // Retaining wall faces.
    let bricks = c.k("minecraft:stone_bricks");
    c.walls(AREA.min_x, AREA.max_x, -3, -1, AREA.min_z, AREA.max_z, bricks);
    // Lane, yard crossing, barn apron and the path to the house.
    c.fill(-4, 4, 0, 0, 18, AREA.max_z, gravel);
    c.fill(-88, 88, 0, 0, 38, 44, gravel);
    c.fill(-68, -52, 0, 0, 93, 96, gravel);
    c.fill(-74, 43, 0, 0, 97, 99, gravel);
}

/// A crop field x0..x1 by z -102..28: farmland (moisture 7) and ripe crops, water
/// channels every 9 and on the last row.
fn crop_field(c: &mut Canvas, x0: i32, x1: i32, crop: &str) {
    let water = c.k("minecraft:water");
    let land = c.k("minecraft:farmland[moisture=7]");
    let plant = c.k(crop);
    for x in x0..=x1 {
        if (x - x0) % 9 == 0 || x == x1 {
            c.fill(x, x, 0, 0, -102, 28, water);
        } else {
            c.fill(x, x, 0, 0, -102, 28, land);
            c.fill(x, x, 1, 1, -102, 28, plant);
        }
    }
}

/// The red barn (-86..-34 x 45..92): stalls with animals, a hay loft, a 13-wide door.
fn barn(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (-86, -34, 45, 92, 14);
    let red = c.k("minecraft:red_concrete");
    let white = c.k("minecraft:white_concrete");
    c.boxn(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, "minecraft:coarse_dirt");
    c.boxn(-66, -54, 0, 0, z0 + 1, z1 - 1, "minecraft:packed_mud");
    for z in z0..=z1 {
        for x in x0..=x1 {
            let xe = x == x0 || x == x1;
            if !(xe || z == z0 || z == z1) {
                continue;
            }
            let along = if xe { z - z0 } else { x - x0 };
            c.set(x, 0, z, white);
            for r in 1..=h {
                let trim = r == 1 || r == h || along % 7 == 0;
                c.set(x, r, z, if trim { white } else { red });
            }
        }
    }
    let air = c.air();
    c.fill(-66, -54, 1, 8, z1, z1, air);
    roof(c, x0, x1, z0, z1, h, 20, &BARN_ROOF);
    // Hay doors in the gables.
    for x in [x0, x1] {
        c.boxn(x, x, h + 4, h + 7, 67, 69, "minecraft:white_concrete");
        c.boxn(x, x, h + 5, h + 6, 68, 68, "minecraft:dark_oak_planks");
    }
    // Stalls either side of the aisle (x -66..-54).
    let fence = c.k(FENCE);
    let gate = "minecraft:oak_fence_gate[facing=north,in_wall=false,open=false]";
    for (a, b, front, back) in [(-85, -67, -67, -85), (-53, -35, -53, -35)] {
        for z in z0 + 1..=86 {
            c.set(front, 1, z, fence);
        }
        for zd in [54, 62, 70, 78, 86] {
            c.fill(a, b, 1, 1, zd, zd, fence);
        }
        for zs in [50, 58, 66, 74, 82] {
            fix(c, gate, front, 1, zs, Dir::East);
            c.put(back, 1, zs - 2, HAY);
            c.put(back, 2, zs - 2, HAY);
            c.put(back, 1, zs + 1, "minecraft:water_cauldron[level=3]");
        }
    }
    // Animals: cows and pigs west, sheep and cows east.
    c.spawn(-76, 1, 58, "minecraft:cow", SPAWN_TAG);
    c.spawn(-76, 1, 66, "minecraft:cow", SPAWN_TAG);
    c.spawn(-76, 1, 74, "minecraft:pig", SPAWN_TAG);
    c.spawn(-44, 1, 58, "minecraft:sheep", SPAWN_TAG);
    c.spawn(-44, 1, 66, "minecraft:sheep", SPAWN_TAG);
    c.spawn(-44, 1, 74, "minecraft:cow", SPAWN_TAG);
    // The hay loft over the stalls, railed along the aisle, with ladders.
    let planks = c.k(SPRUCE);
    let hay = c.k(HAY);
    for (a, b, rail) in [(-85, -67, -67), (-53, -35, -53)] {
        c.fill(a, b, 7, 7, z0 + 1, z1 - 1, planks);
        for z in z0 + 1..=z1 - 1 {
            c.set(rail, 8, z, fence);
        }
        for z in (z0 + 3..z1 - 2).step_by(6) {
            let x = a + 4 + (z % 4);
            c.fill(x, x + 2, 8, 8, z, z + 1, hay);
            c.set(x + 1, 9, z, hay);
        }
    }
    for x in [-70, -50] {
        c.boxn(x, x, 1, 7, 46, 46, "minecraft:ladder[facing=south]");
    }
    // Barrels at the back of the aisle, lanterns under the ridge.
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(-66, -62, 1, 1, 46, 46, barrel);
    c.fill(-58, -54, 1, 1, 46, 46, barrel);
    c.fill(-66, -65, 2, 2, 46, 46, barrel);
    for z in (z0 + 4..z1).step_by(8) {
        c.put(-60, roof_level(z0, z1, h, 20, z) - 1, z, HANGING);
    }
}

/// The farmhouse (20..65 x 58..92), two furnished storeys, porch and chimney.
fn farmhouse(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (20, 65, 58, 92, 10);
    let wall = c.k(TERRACOTTA);
    let glass = c.k("minecraft:glass");
    let planks = c.k(SPRUCE);
    let air = c.air();
    c.fill(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, planks);
    c.boxn(x0, x1, 0, 0, z0, z0, "minecraft:stone_bricks");
    c.boxn(x0, x1, 0, 0, z1, z1, "minecraft:stone_bricks");
    c.boxn(x0, x0, 0, 0, z0, z1, "minecraft:stone_bricks");
    c.boxn(x1, x1, 0, 0, z0, z1, "minecraft:stone_bricks");
    for z in z0..=z1 {
        for x in x0..=x1 {
            let xe = x == x0 || x == x1;
            if !(xe || z == z0 || z == z1) {
                continue;
            }
            let (along, len) = if xe { (z - z0, z1 - z0) } else { (x - x0, x1 - x0) };
            for r in 1..=h {
                let window = (2..=3).contains(&(r % 5)) && along >= 2 && along <= len - 2 && along % 6 >= 2;
                c.set(x, r, z, if window { glass } else { wall });
            }
        }
    }
    c.fill(x0 + 1, x1 - 1, 5, 5, z0 + 1, z1 - 1, planks);
    c.fill(x0 + 1, x1 - 1, h, h, z0 + 1, z1 - 1, planks);
    roof(c, x0, x1, z0, z1, h, 14, &HOUSE_ROOF);
    c.fill(41, 43, 1, 3, z1, z1, air);
    // Straight stair up the west wall: rises 1..4 at z 62..65, landing at z 66.
    let step = c.k("minecraft:spruce_stairs[facing=south,half=bottom]");
    for i in 0..4 {
        let (z, r) = (62 + i, 1 + i);
        c.fill(22, 23, r, r, z, z, step);
        if r > 1 {
            c.fill(22, 23, 1, r - 1, z, z, planks);
        }
    }
    c.fill(22, 23, 5, 5, 61, 65, air);
    let rail = c.k(RAIL);
    c.fill(24, 24, 6, 6, 61, 65, rail);
    c.fill(22, 23, 6, 6, 60, 60, rail);
    // Interior walls.
    c.fill(44, 44, 1, 4, z0 + 1, z1 - 1, wall);
    c.fill(44, 44, 1, 3, 80, 82, air);
    c.fill(44, 44, 1, 3, 64, 66, air);
    c.fill(44, 44, 6, 9, z0 + 1, z1 - 1, wall);
    c.fill(44, 44, 6, 8, 66, 68, air);
    c.fill(45, 64, 6, 9, 75, 75, wall);
    c.fill(50, 52, 6, 8, 75, 75, air);
    c.fill(33, 43, 6, 9, 83, 83, wall);
    c.fill(32, 32, 6, 9, 83, 91, wall);
    c.fill(36, 37, 6, 8, 83, 83, air);
    // Chimney on the west gable and the hearth inside.
    let brick = c.k("minecraft:bricks");
    c.fill(19, 19, 0, roof_level(z0, z1, h, 14, 80) + 2, 79, 81, brick);
    c.fill(21, 21, 1, 3, 78, 82, brick);
    c.fill(21, 21, 1, 2, 79, 81, air);
    c.put(21, 1, 80, "minecraft:magma_block");
    c.boxn(21, 21, 4, 4, 77, 83, "minecraft:spruce_slab[type=bottom]");
    // Ground floor: living room.
    let r = 1;
    sofa(c, 26, r, 81, Dir::West, 3);
    piece(c, "city_coffee_table", None, 24, r, 79, Dir::West);
    piece(c, "city_armchair", None, 24, r, 84, Dir::West);
    piece(c, "city_home_rug", Some("kilim"), 28, r, 85, Dir::North);
    piece(c, "city_floor_lamp", None, 27, r, 77, Dir::North);
    let shelf = c.k("minecraft:bookshelf");
    c.fill(21, 21, 1, 3, 69, 75, shelf);
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(42, 43, 1, 1, 68, 70, barrel);
    piece(c, "city_houseplant_tall", None, 42, r, 90, Dir::North);
    // Kitchen along the back wall.
    for x in 46..=63 {
        let id = match x {
            50 => "city_stove_oven",
            54 => "city_kitchen_sink",
            58 => continue, // the smoker, written with its block entity
            60 => {
                c.put(60, r, 59, "minecraft:cauldron");
                continue;
            }
            63 => "city_refrigerator",
            _ => "city_base_cabinet",
        };
        piece(c, id, None, x, r, 59, Dir::South);
        if (46..=49).contains(&x) || (55..=57).contains(&x) {
            piece(c, "city_wall_cabinet", None, x, 3, 59, Dir::South);
        }
    }
    // Dining table.
    for x in 52..=55 {
        for z in [81, 82] {
            piece(c, "city_kitchen_table", None, x, r, z, Dir::North);
        }
        piece(c, "city_kitchen_chair", None, x, r, 80, Dir::South);
        piece(c, "city_kitchen_chair", None, x, r, 83, Dir::North);
    }
    piece(c, "city_kitchen_chair", None, 51, r, 81, Dir::East);
    piece(c, "city_kitchen_chair", None, 56, r, 82, Dir::West);
    let barrel2 = c.k("minecraft:barrel[facing=up]");
    c.fill(64, 64, 1, 2, 62, 66, barrel2);
    for (x, z) in [(54, 66), (54, 84), (32, 72), (32, 86)] {
        fix(c, CEILING_LIGHT, x, 4, z, Dir::North);
    }
    // First floor.
    let r = 6;
    // Main bedroom.
    piece(c, "city_double_bed", None, 63, r, 83, Dir::West);
    piece(c, "city_bedside_lamp", None, 64, r, 82, Dir::West);
    piece(c, "city_bedside_lamp", None, 64, r, 85, Dir::West);
    piece(c, "city_home_rug", Some("medallion"), 59, r, 83, Dir::North);
    for x in [50, 51] {
        piece(c, "city_wardrobe", None, x, r, 91, Dir::North);
    }
    piece(c, "city_dresser", None, 53, r, 91, Dir::North);
    piece(c, "city_armchair", None, 47, r, 88, Dir::East);
    // Children's room.
    for x in [48, 52] {
        piece(c, "city_single_bed", None, x, r, 59, Dir::South);
    }
    piece(c, "city_bedside_lamp", None, 50, r, 59, Dir::South);
    piece(c, "city_dresser", None, 56, r, 59, Dir::South);
    piece(c, "city_home_rug", Some("kilim"), 49, r, 64, Dir::North);
    piece(c, "city_kitchen_table", None, 60, r, 68, Dir::North);
    piece(c, "city_kitchen_chair", None, 59, r, 68, Dir::East);
    piece(c, "city_houseplant_small", None, 63, r, 73, Dir::North);
    // Bathroom.
    piece(c, "city_bathtub", None, 34, r, 90, Dir::North);
    piece(c, "city_toilet", None, 38, r, 91, Dir::North);
    piece(c, "city_washing_machine", None, 40, r, 91, Dir::North);
    piece(c, "city_bathroom_vanity", None, 43, r, 87, Dir::West);
    // Sewing room / study.
    fix(c, "goudatry:city_desk[facing=north]", 26, r, 91, Dir::North);
    fix(c, "goudatry:city_dining_chair[facing=north]", 26, r, 90, Dir::South);
    for z in 85..=90 {
        piece(c, "city_bookshelf_full", None, 21, r, z, Dir::East);
    }
    piece(c, "city_houseplant_tall", None, 30, r, 91, Dir::North);
    // Landing.
    piece(c, "city_wardrobe", None, 30, r, 59, Dir::South);
    piece(c, "city_houseplant_tall", None, 26, r, 59, Dir::South);
    for (x, z) in [(54, 68), (54, 84), (30, 72), (38, 88)] {
        fix(c, CEILING_LIGHT, x, 9, z, Dir::North);
    }
    // Porch.
    c.fill(30, 56, 0, 0, 93, 96, planks);
    for x in [30, 37, 49, 56] {
        c.fill(x, x, 1, 3, 96, 96, rail);
        c.fill(x, x, 1, 3, 93, 93, rail);
    }
    c.fill(31, 36, 1, 1, 96, 96, rail);
    c.fill(50, 55, 1, 1, 96, 96, rail);
    c.boxn(29, 57, 4, 4, 93, 97, "minecraft:spruce_slab[type=bottom]");
    piece(c, "city_armchair", None, 33, 1, 94, Dir::South);
    piece(c, "city_armchair", None, 53, 1, 94, Dir::South);
    c.put(42, 3, 95, HANGING);
    // Woodpile.
    c.boxn(66, 67, 1, 2, 80, 86, "minecraft:oak_log[axis=z]");
}

/// The silo at (78, 48): r 7 shell to rise 17, a dome to rise 22, a cap.
fn silo(c: &mut Canvas) {
    let concrete = c.k("minecraft:light_gray_concrete");
    let band = c.k("minecraft:iron_block");
    for r in 1..=22 {
        let radius = if r <= 17 { 7 } else { (8 - (r - 17)).max(2) };
        let inner = (radius - 1).max(0);
        for dz in -7..=7 {
            for dx in -7..=7 {
                let d = dx * dx + dz * dz;
                if d <= radius * radius && d >= inner * inner {
                    c.set(78 + dx, r, 48 + dz, if r % 6 == 0 { band } else { concrete });
                }
            }
        }
    }
    for dz in -2..=2 {
        for dx in -2..=2 {
            if dx * dx + dz * dz <= 4 {
                c.set(78 + dx, 23, 48 + dz, band);
            }
        }
    }
    c.boxn(71, 85, 0, 0, 41, 55, "minecraft:stone_bricks");
    c.boxn(78, 78, 1, 2, 55, 55, "minecraft:air");
}

/// The tractor (x -5..5, z 30..39), bonnet towards the fields.
fn tractor(c: &mut Canvas) {
    let green = c.k("minecraft:green_concrete");
    let lime = c.k("minecraft:lime_concrete");
    let tyre = c.k("minecraft:black_concrete");
    let glass = c.k("minecraft:glass");
    let air = c.air();
    c.fill(-3, 3, 1, 1, 30, 38, green);
    c.fill(-2, 2, 2, 2, 30, 34, green);
    c.boxn(-1, 1, 1, 2, 30, 30, "minecraft:iron_block");
    for x in [-5, -4, 4, 5] {
        c.fill(x, x, 1, 2, 35, 38, tyre);
    }
    for x in [-4, 4] {
        c.fill(x, x, 1, 1, 31, 32, tyre);
    }
    c.fill(-3, 3, 2, 3, 35, 38, glass);
    c.fill(-2, 2, 2, 3, 36, 37, air);
    for (x, z) in [(-3, 35), (3, 35), (-3, 38), (3, 38)] {
        c.col(x, z, 2, 3, lime);
    }
    c.fill(-3, 3, 4, 4, 35, 38, lime);
    c.put(0, 2, 37, "minecraft:dark_oak_stairs[facing=north,half=bottom]");
    c.put(2, 3, 33, "minecraft:lightning_rod");
    c.put(0, 1, 39, "minecraft:iron_block");
}

/// A fenced paddock (68..90 x 62..108) with a trough, hay and grazing animals.
fn paddock(c: &mut Canvas) {
    let fence = c.k(FENCE);
    for z in 62..=108 {
        for x in 68..=90 {
            if x == 68 || x == 90 || z == 62 || z == 108 {
                c.set(x, 1, z, fence);
            }
        }
    }
    fix(c, "minecraft:oak_fence_gate[facing=north,in_wall=false,open=false]", 68, 1, 85, Dir::East);
    for z in 70..=72 {
        c.put(88, 1, z, "minecraft:water_cauldron[level=3]");
    }
    c.put(86, 1, 100, HAY);
    c.put(85, 1, 100, HAY);
    c.put(86, 2, 100, HAY);
    c.spawn(76, 1, 75, "minecraft:sheep", SPAWN_TAG);
    c.spawn(82, 1, 88, "minecraft:sheep", SPAWN_TAG);
    c.spawn(74, 1, 96, "minecraft:sheep", SPAWN_TAG);
    c.spawn(80, 1, 68, "minecraft:cow", SPAWN_TAG);
    c.spawn(84, 1, 102, "minecraft:cow", SPAWN_TAG);
}

/// The chicken coop (-26..-18 x 101..105) and its run.
fn coop(c: &mut Canvas) {
    let planks = c.k(SPRUCE);
    let fence = c.k(FENCE);
    c.boxn(-25, -19, 0, 0, 102, 104, HAY);
    c.walls(-26, -18, 1, 3, 101, 105, planks);
    c.boxn(-27, -17, 4, 4, 100, 106, "minecraft:spruce_slab[type=bottom]");
    c.boxn(-22, -22, 1, 2, 105, 105, "minecraft:air");
    for z in 106..=110 {
        for x in -26..=-18 {
            if x == -26 || x == -18 || z == 110 {
                c.set(x, 1, z, fence);
            }
        }
    }
    for x in [-24, -22, -20, -21] {
        c.spawn(x, 1, 108, "minecraft:chicken", SPAWN_TAG);
    }
}

/// The kitchen garden (46..64 x 100..108) with a scarecrow.
fn kitchen_garden(c: &mut Canvas) {
    let land = c.k("minecraft:farmland[moisture=7]");
    let water = c.k("minecraft:water");
    for z in 100..=108 {
        if z == 104 {
            c.fill(46, 64, 0, 0, z, z, water);
            continue;
        }
        c.fill(46, 64, 0, 0, z, z, land);
        let plant = if z % 2 == 0 { "minecraft:beetroots[age=3]" } else { "minecraft:carrots[age=7]" };
        c.boxn(46, 64, 1, 1, z, z, plant);
    }
    let fence = c.k(FENCE);
    for z in 99..=109 {
        for x in 45..=65 {
            let edge = x == 45 || x == 65 || z == 99 || z == 109;
            if edge && !(z == 99 && x == 50) {
                c.set(x, 1, z, fence);
            }
        }
    }
    c.put(63, 1, 107, FENCE);
    c.put(63, 2, 107, HAY);
    fix(c, "minecraft:carved_pumpkin[facing=north]", 63, 3, 107, Dir::South);
}

/// Hay stacks, the well, the post box, a pickup and lamps by the lane.
fn yard_details(c: &mut Canvas) {
    let hay = c.k(HAY);
    c.fill(-30, -27, 1, 1, 60, 66, hay);
    c.fill(-29, -28, 2, 2, 61, 65, hay);
    c.fill(-29, -28, 3, 3, 62, 64, hay);
    // The well.
    let bricks = c.k("minecraft:stone_bricks");
    c.fill(10, 12, 1, 1, 86, 88, bricks);
    c.boxn(11, 11, -2, 1, 87, 87, "minecraft:water");
    let post = c.k(RAIL);
    for (x, z) in [(10, 86), (12, 86), (10, 88), (12, 88)] {
        c.col(x, z, 2, 3, post);
    }
    c.boxn(10, 12, 4, 4, 86, 88, "minecraft:spruce_slab[type=bottom]");
    c.put(11, 3, 87, "minecraft:iron_chain[axis=y]");
    piece(c, "city_post_box", None, 6, 1, 109, Dir::South);
    car(c, 12, 46, "minecraft:blue_concrete");
    for z in [24, 56, 88] {
        lamp_post(c, 6, z);
    }
}

/// The oak fence round the farm, with the 15-wide gate.
fn perimeter(c: &mut Canvas) {
    let fence = c.k(FENCE);
    for z in -112i32..=112 {
        for x in -94i32..=94 {
            let edge = x.abs() == 94 || z.abs() == 112;
            let gate = z == 112 && x.abs() <= 7;
            if edge && !gate {
                c.set(x, 1, z, fence);
            }
        }
    }
    for x in [-8, 8] {
        c.boxn(x, x, 1, 2, 112, 112, "minecraft:oak_log[axis=y]");
        c.put(x, 3, 112, "minecraft:lantern");
    }
}

/// Every block string the farms and approaches write. Rotatable ones are authored
/// facing north; the table adds the turns.
pub const BLOCKS: &[&str] = &[
    "goudatry:city_ceiling_light[facing=north,lit=true]",
    "goudatry:city_desk[facing=north]",
    "goudatry:city_dining_chair[facing=north]",
    "minecraft:air",
    "minecraft:barrel[facing=up]",
    "minecraft:beetroots[age=3]",
    "minecraft:black_concrete",
    "minecraft:blue_concrete",
    "minecraft:bookshelf",
    "minecraft:brick_slab[type=bottom]",
    "minecraft:brick_stairs[facing=north,half=bottom]",
    "minecraft:bricks",
    "minecraft:carrots[age=7]",
    "minecraft:carved_pumpkin[facing=north]",
    "minecraft:cauldron",
    "minecraft:iron_chain[axis=y]",
    "minecraft:coarse_dirt",
    "minecraft:dark_oak_fence",
    "minecraft:dark_oak_planks",
    "minecraft:dark_oak_slab[type=bottom]",
    "minecraft:dark_oak_stairs[facing=north,half=bottom]",
    "minecraft:dirt",
    "minecraft:farmland[moisture=7]",
    "minecraft:glass",
    "minecraft:grass_block",
    "minecraft:gravel",
    "minecraft:green_concrete",
    "minecraft:hay_block[axis=y]",
    "minecraft:iron_block",
    "minecraft:ladder[facing=south]",
    "minecraft:lantern",
    "minecraft:lantern[hanging=true]",
    "minecraft:light_gray_concrete",
    "minecraft:lightning_rod",
    "minecraft:lime_concrete",
    "minecraft:magma_block",
    "minecraft:oak_fence",
    "minecraft:oak_fence_gate[facing=north,in_wall=false,open=false]",
    "minecraft:oak_log[axis=y]",
    "minecraft:oak_log[axis=z]",
    "minecraft:packed_mud",
    "minecraft:potatoes[age=7]",
    "minecraft:red_concrete",
    "minecraft:smoker[facing=south]",
    "minecraft:spruce_planks",
    "minecraft:spruce_slab[type=bottom]",
    "minecraft:spruce_stairs[facing=south,half=bottom]",
    "minecraft:stone",
    "minecraft:stone_bricks",
    "minecraft:water",
    "minecraft:water_cauldron[level=3]",
    "minecraft:wheat[age=7]",
    "minecraft:white_concrete",
    "minecraft:white_terracotta",
];
