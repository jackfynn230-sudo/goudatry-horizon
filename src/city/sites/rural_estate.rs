//! The ducal estate (spec §4.19): a walled country manor beyond the city's inward
//! edge, with formal gardens, a carriage drive round a fountain, stables, carriage
//! house, guest lodge, groundskeeper's cottage, orangery, pool and tennis court.
//!
//! Frame: rotation `(layoutSeed >>> 27) % 4`, centre `rot.to_world(0, -(2352 + 164))`
//! from the city centre, local x -128..127 and z -164..163, local +Z (the drive and
//! the front gate) facing the city. The site is graded flat at `base_y`; the plan
//! core's [`crate::city::types::RuralSite`] wins when it has the estate, so the
//! reshape and the writer agree; without one the frame and base are computed here.
//!
//! The whole estate is drawn once per city on a [`Canvas`] and cached; a chunk
//! writes its own columns (clearing to `max(natural + 14, base + 42)` where the land
//! stands above the site, stone support below, then the model).
//!
//! **The manor is furnished** (spec 8.5 fix): grand entrance hall with an imperial
//! stair and a double-height gallery, drawing room, library, dining room, kitchen,
//! ballroom and servants' hall on the ground floor; principal suites with baths and
//! the duke's study on the first floor (its cordoned plinth is the reserved
//! relic/quest spot, see [`STUDY_PLINTH`]); more suites and a gallery lounge on the
//! second; a servants' dormitory under the roof.
//!
//! The helpers at the bottom ([`piece`], [`roof`], [`shell`]...) are shared with
//! [`super::farms`].

use std::sync::OnceLock;

use crate::city::blocks;
use crate::city::landmarks::canvas::{cached, Canvas, Model};
use crate::city::types::{
    BlockSink, CityFloor, CityPlan, ColumnCtx, ColumnWriter, Dir, Frame, Natural, Plot, Rot, RuralKind, CORE_HALF,
};
use crate::terrain::blocks::city::furniture_cells;
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};
use crate::terrain::memo::Memo;

/// Distance from the city centre to the estate centre, along the estate's axis.
pub const ESTATE_OFFSET: i32 = CORE_HALF + 164;
/// The estate's local footprint.
pub const AREA: Plot = Plot::new(-128, -164, 127, 163);
/// The study's display plinth (local x, rise, z): the reserved relic/quest spot.
/// The block above it is left empty for whatever a quest places there.
pub const STUDY_PLINTH: (i32, i32, i32) = (-30, 7, -27);

/// Model cache tag (agent 5's rural range is 5000..5099).
const TAG: u32 = 5000;
/// Entity tag on the estate's horses.
const SPAWN_TAG: &str = "goudatry_rural_estate";

// ---------------------------------------------------------------------------
// Frame and base
// ---------------------------------------------------------------------------

/// The rural ring's rotation, shared by the estate and the farms.
pub fn rotation(plan: &CityPlan) -> Rot {
    Rot::from_turns(((plan.layout_seed >> 27) % 4) as i64)
}

/// The estate frame computed from the plan (spec §4.19).
pub fn estate_frame(plan: &CityPlan) -> Frame {
    let rot = rotation(plan);
    let (dx, dz) = rot.to_world(0, -ESTATE_OFFSET);
    Frame::block(plan.centre_x + dx, plan.centre_z + dz, rot)
}

/// A rural site as the writers use it.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub frame: Frame,
    pub base_y: i32,
}

/// The plan core's rural site of `kind`, `Some(None)` when the core planned the ring
/// without it, `None` when the core has no rural ring yet (compute it here).
pub(super) fn planned(plan: &CityPlan, kind: RuralKind) -> Option<Option<Site>> {
    let sites = plan.rural_sites();
    if sites.is_empty() {
        return None;
    }
    Some(sites.iter().find(|s| s.kind == kind).map(|s| Site { frame: s.frame, base_y: s.base_y }))
}

/// The site's flat base when the core didn't give one: the natural ground at its
/// centre, clamped to `SEA_LEVEL + 1 ..= top`. Natural only (never `plan.grade`),
/// so the plan core may call [`floor`] from its grades without recursion.
pub(super) fn ground_base(plan: &CityPlan, index: u8, x: i32, z: i32, top: i32) -> i32 {
    static MEMO: OnceLock<Memo<(u64, i32, i32, u8), i32>> = OnceLock::new();
    let memo = MEMO.get_or_init(|| Memo::new(256));
    memo.get_or_compute((plan.seed, plan.id.cell_x, plan.id.cell_z, index), || {
        let world = plan.world();
        Natural::of(&world, x, z).ground.max(SEA_LEVEL + 1).min(top)
    })
}

/// The estate's frame only (cheap: no ground query).
fn frame_of(plan: &CityPlan) -> Option<Frame> {
    match planned(plan, RuralKind::Estate) {
        Some(site) => site.map(|s| s.frame),
        None => Some(estate_frame(plan)),
    }
}

/// The estate site (frame and base), if the city has one.
pub fn estate(plan: &CityPlan) -> Option<Site> {
    match planned(plan, RuralKind::Estate) {
        Some(site) => site,
        None => {
            let frame = estate_frame(plan);
            Some(Site { frame, base_y: ground_base(plan, 0, frame.x, frame.z, MAX_Y - 48) })
        }
    }
}

/// Whether (x, z) is inside the estate.
pub fn in_estate(plan: &CityPlan, x: i32, z: i32) -> bool {
    frame_of(plan).is_some_and(|f| {
        let (lx, lz) = f.to_local(x, z);
        AREA.contains(lx, lz)
    })
}

/// Whether (x, z) belongs to the rural ring: the estate, a farm or a farm approach.
#[allow(dead_code)] // Hook for the plan core (reshape, street and decor masks).
pub fn in_site(plan: &CityPlan, x: i32, z: i32) -> bool {
    in_estate(plan, x, z) || super::farms::in_farm(plan, x, z) || super::farms::in_approach(plan, x, z)
}

/// The rural ring's reshape (spec §8.2): the estate and farms flat at `base + 1`
/// (`Sample::floor_y` units), the approaches on their ramp with fading shoulders.
#[allow(dead_code)] // Hook for the plan core (reshape, street and decor masks).
pub fn floor(plan: &CityPlan, x: i32, z: i32) -> Option<CityFloor> {
    if in_estate(plan, x, z) {
        return estate(plan).map(|s| CityFloor::solid(s.base_y as f64 + 1.0));
    }
    super::farms::floor(plan, x, z)
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

/// The estate's owner-chain writer (`RURAL`).
pub struct Estate;

impl ColumnWriter for Estate {
    fn name(&self) -> &'static str {
        "rural estate"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        in_estate(plan, x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(site) = estate(plan) else { return };
        prepare(ctx, sink, site.base_y, 14, 42, 4, None);
        let model = cached(plan, TAG, (0, 0), build);
        model.write_column(plan, &site.frame, site.base_y, ctx, sink);
    }
}

/// Clears the land above a flat site and supports it below: air from `base + 1` to
/// `max(natural + above, base + headroom)` where the land or water stands at or above
/// the base; stone from the natural ground up to `base - keep` (the model draws the
/// top `keep - 1` rows). `deep` limits the fill to that many blocks under the base
/// (farm shelves; piers and retaining walls pass `None`).
pub(super) fn prepare(
    ctx: &ColumnCtx,
    sink: &mut dyn BlockSink,
    base: i32,
    above: i32,
    headroom: i32,
    keep: i32,
    deep: Option<i32>,
) {
    let n = ctx.natural;
    let top = n.water.map_or(n.ground, |w| w.max(n.ground));
    if top >= base {
        let air = blocks::air();
        let hi = (n.ground + above).max(base + headroom).min(MAX_Y - 1);
        for y in base + 1..=hi {
            sink.put([ctx.x, y, ctx.z], air);
        }
    }
    let mut lo = (n.ground + 1).max(MIN_Y);
    if let Some(d) = deep {
        lo = lo.max(base - d);
    }
    if lo <= base - keep {
        if let Some(stone) = blocks::id("minecraft:stone") {
            for y in lo..=base - keep {
                sink.put([ctx.x, y, ctx.z], stone);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The drawing
// ---------------------------------------------------------------------------

const GRASS: &str = "minecraft:grass_block";
const DIRT: &str = "minecraft:dirt";
const GRAVEL: &str = "minecraft:gravel";
const COARSE: &str = "minecraft:coarse_dirt";
const HEDGE: &str = "minecraft:dark_oak_leaves[persistent=true]";
const BOX: &str = "minecraft:azalea_leaves[persistent=true]";
const STONE_BRICKS: &str = "minecraft:stone_bricks";
const CALCITE: &str = "minecraft:calcite";
const DARK_PLANKS: &str = "minecraft:dark_oak_planks";
const BLACK_GLASS: &str = "minecraft:black_stained_glass";
const SEA_LANTERN: &str = "minecraft:sea_lantern";
const DARK_FENCE: &str = "minecraft:dark_oak_fence";
const LANTERN: &str = "minecraft:lantern";
const HANGING: &str = "minecraft:lantern[hanging=true]";
const BOOKSHELF: &str = "minecraft:bookshelf";
const QUARTZ: &str = "minecraft:smooth_quartz";
const CHANDELIER: &str = "goudatry:casino_chandelier[facing=north]";
const SCONCE: &str = "goudatry:casino_wall_sconce[facing=north]";
const PLANTER: &str = "goudatry:casino_planter[facing=north]";
const CLUB_CHAIR: &str = "goudatry:casino_club_chair[facing=north]";
const COCKTAIL: &str = "goudatry:casino_cocktail_table[facing=north]";
const DINING_CHAIR: &str = "goudatry:city_dining_chair[facing=north]";
const DESK: &str = "goudatry:city_desk[facing=north]";
const COUNTER: &str = "goudatry:city_counter[facing=north]";
const BENCH: &str = "goudatry:city_park_bench[facing=north]";
const TABLE_TOP: &str = "minecraft:dark_oak_slab[type=top]";
const CEILING_LIGHT: &str = "goudatry:city_ceiling_light[facing=north,lit=true]";

const FLOWERS: &[&str] = &[
    "minecraft:poppy",
    "minecraft:allium",
    "minecraft:azure_bluet",
    "minecraft:oxeye_daisy",
    "minecraft:cornflower",
    "minecraft:white_tulip",
    "minecraft:red_tulip",
    "minecraft:lily_of_the_valley",
];

fn build() -> Model {
    let mut c = Canvas::new(AREA);
    grounds(&mut c);
    gardens(&mut c);
    pool(&mut c);
    tennis(&mut c);
    manor(&mut c);
    outbuildings(&mut c);
    avenue(&mut c);
    boundary(&mut c);
    c.finish()
}

/// Lawn, soil, drives and paths.
fn grounds(c: &mut Canvas) {
    let dirt = c.k(DIRT);
    let grass = c.k(GRASS);
    let gravel = c.k(GRAVEL);
    c.fill(AREA.min_x, AREA.max_x, -3, -1, AREA.min_z, AREA.max_z, dirt);
    c.fill(AREA.min_x, AREA.max_x, 0, 0, AREA.min_z, AREA.max_z, grass);
    // The drive from the gate to the house, and the forecourt.
    c.fill(-5, 5, 0, 0, 20, AREA.max_z, gravel);
    c.fill(-23, 23, 0, 0, 22, 40, gravel);
    // Front path along the house, side lanes and the rear service lane.
    c.fill(-73, 73, 0, 0, 22, 24, gravel);
    for s in [-1, 1] {
        c.fill(74 * s, 76 * s, 0, 0, -33, 21, gravel);
    }
    c.fill(-100, 100, 0, 0, -33, -31, gravel);
    // Spurs to the carriage house and the stable door.
    c.fill(95, 99, 0, 0, -65, -34, gravel);
    c.fill(-101, -93, 0, 0, -61, -59, gravel);
    // The cross path to the lodge, the cottage and the orangery.
    c.fill(-105, 100, 0, 0, 136, 138, gravel);
    c.fill(-104, -102, 0, 0, 123, 135, gravel);
    c.fill(-71, -69, 0, 0, 133, 135, gravel);
    c.fill(98, 100, 0, 0, 119, 135, gravel);
}

/// Formal gardens (|x| <= 76, z 34..70): hedged parterres, a carriage ring round the
/// fountain, rose walks, topiary and benches.
fn gardens(c: &mut Canvas) {
    let gravel = c.k(GRAVEL);
    let grass = c.k(GRASS);
    let hedge = c.k(HEDGE);
    let boxh = c.k(BOX);
    // Cross path through the garden.
    c.fill(-68, 68, 0, 0, 50, 54, gravel);
    // Carriage ring round the fountain.
    for z in 52 - 13..=52 + 13 {
        for x in -13..=13 {
            let d = x * x + (z - 52) * (z - 52);
            if (81..=169).contains(&d) {
                c.set(x, 0, z, gravel);
            } else if (65..81).contains(&d) {
                c.set(x, 0, z, grass);
            }
        }
    }
    // Hedges, 2 high, with gaps for the drive, the forecourt and the cross path.
    // The spec's garden reaches |x| 76; its hedges stop at 68 to stay off the pool
    // (x 70..116) and the tennis court (x -120..-76).
    for z in 34..=70 {
        for x in -68i32..=68 {
            let ax = x.abs();
            let line = ax == 28 || ax == 55 || z == 34 || z == 70;
            if !line {
                continue;
            }
            let gap = ((z == 34 || z == 70) && ax <= 6)
                || (z == 34 && ax <= 23)
                || ((ax == 28 || ax == 55) && (50..=54).contains(&z));
            if !gap {
                c.col(x, z, 1, 2, hedge);
            }
        }
    }
    // Parterres between the 28 and 55 hedges: box-edged flower beds.
    for s in [-1, 1] {
        for (z0, z1) in [(37, 47), (57, 67)] {
            let (xa, xb) = (31, 52);
            for z in z0..=z1 {
                for ax in xa..=xb {
                    let x = ax * s;
                    if z == z0 || z == z1 || ax == xa || ax == xb {
                        c.set(x, 1, z, boxh);
                    } else if (ax + z) % 2 == 0 {
                        let f = FLOWERS[((ax / 2 + z / 3) as usize) % FLOWERS.len()];
                        c.put(x, 1, z, f);
                    }
                }
            }
        }
        // Rose walks beyond the outer hedges.
        for z in (37..=67).step_by(3) {
            if (50..=54).contains(&z) {
                continue;
            }
            for ax in (58..=66).step_by(4) {
                c.put(ax * s, 1, z, "minecraft:rose_bush[half=lower]");
                c.put(ax * s, 2, z, "minecraft:rose_bush[half=upper]");
            }
        }
        // Topiary cones in the inner lawns.
        for z in [40, 64] {
            let x = 20 * s;
            c.fill(x - 1, x + 1, 1, 1, z - 1, z + 1, hedge);
            c.fill(x, x, 2, 3, z - 1, z + 1, hedge);
            c.fill(x - 1, x + 1, 2, 2, z, z, hedge);
            c.set(x, 4, z, hedge);
        }
        // Benches on the cross path facing the fountain, lamps at the hedge gaps.
        fix(c, BENCH, 16 * s, 1, 49, Dir::South);
        fix(c, BENCH, 16 * s, 1, 55, Dir::North);
        fix(c, BENCH, 40 * s, 1, 49, Dir::South);
        fix(c, BENCH, 40 * s, 1, 55, Dir::North);
        for (x, z) in [(29 * s, 49), (29 * s, 55), (54 * s, 49), (54 * s, 55)] {
            lamp_post(c, x, z);
        }
    }
    // The fountain: r 8 basin, raised rim, quartz pillar and nozzle.
    let rim = c.k("minecraft:smooth_stone");
    let water = c.k("minecraft:water");
    for z in 52 - 8..=52 + 8 {
        for x in -8..=8 {
            let d = x * x + (z - 52) * (z - 52);
            if d > 64 {
                continue;
            }
            if d >= 36 {
                c.col(x, z, -1, 0, rim);
                if d >= 49 {
                    c.put(x, 1, z, "minecraft:smooth_stone_slab[type=bottom]");
                }
            } else {
                c.set(x, -1, z, rim);
                c.set(x, 0, z, water);
            }
        }
    }
    c.boxn(0, 0, 0, 2, 52, 52, "minecraft:quartz_pillar[axis=y]");
    fix(c, "goudatry:city_park_fountain_nozzle[facing=north]", 0, 3, 52, Dir::North);
}

/// The pool (70..116 x 24..54): quartz coping and lining, 3 deep, loungers and
/// umbrella tables on a deck to the south.
fn pool(c: &mut Canvas) {
    let quartz = c.k(QUARTZ);
    let water = c.k("minecraft:water");
    for z in 24..=54 {
        for x in 70..=116 {
            let coping = x == 70 || x == 116 || z == 24 || z == 54;
            if coping {
                c.col(x, z, -3, 0, quartz);
            } else {
                c.set(x, -3, z, quartz);
                c.col(x, z, -2, 0, water);
            }
        }
    }
    // Steps into the shallow end.
    for (i, x) in (71..=73).enumerate() {
        let r = -(i as i32);
        c.fill(x, x, -3, r - 1, 25, 27, quartz);
        c.put(x, r, 25, "minecraft:quartz_stairs[facing=west,half=bottom]");
        c.put(x, r, 26, "minecraft:quartz_stairs[facing=west,half=bottom]");
        c.put(x, r, 27, "minecraft:quartz_stairs[facing=west,half=bottom]");
    }
    c.fill(70, 116, 0, 0, 55, 60, quartz);
    for x in (73..=113).step_by(5) {
        if (93..=97).contains(&x) {
            continue;
        }
        c.put(x, 1, 56, "minecraft:quartz_slab[type=bottom]");
        c.put(x, 1, 57, "minecraft:quartz_stairs[facing=south,half=bottom]");
    }
    piece(c, "city_cafe_umbrella_table", None, 94, 1, 56, Dir::North);
    for x in [72, 114] {
        piece(c, "city_houseplant_tall", None, x, 1, 60, Dir::North);
    }
}

/// The tennis court (-120..-76 x 24..68) with its net and a wire fence.
fn tennis(c: &mut Canvas) {
    let green = c.k("minecraft:green_concrete");
    let white = c.k("minecraft:white_concrete");
    let bars = c.k("minecraft:iron_bars");
    for z in 24..=68 {
        for x in -120..=-76 {
            // Doubles and singles sidelines, baselines, service lines, centre line.
            let line = x == -120 || x == -76 || z == 24 || z == 68 || x == -98 || x == -115 || x == -81
                || ((z == 35 || z == 57) && (-115..=-81).contains(&x));
            let centre_mark = x == -98 && !(35..=57).contains(&z) && z != 24 && z != 68;
            c.set(x, 0, z, if line && !centre_mark { white } else { green });
        }
    }
    for x in -119..=-77 {
        c.set(x, 1, 46, bars);
    }
    c.boxn(-120, -120, 1, 2, 46, 46, "minecraft:white_concrete");
    c.boxn(-76, -76, 1, 2, 46, 46, "minecraft:white_concrete");
    // Wire fence one block out, opening on the front path side.
    for x in -121..=-75 {
        for z in [23, 69] {
            if z == 23 && (-90..=-86).contains(&x) {
                continue;
            }
            c.col(x, z, 1, 3, bars);
        }
    }
    for z in 24..=68 {
        for x in [-121, -75] {
            c.col(x, z, 1, 3, bars);
        }
    }
    fix(c, BENCH, -123, 1, 44, Dir::East);
    fix(c, BENCH, -123, 1, 48, Dir::East);
}

/// An avenue of oaks and lamps along the drive.
fn avenue(c: &mut Canvas) {
    for s in [-1, 1] {
        for z in (80..=152).step_by(12) {
            tree(c, 12 * s, z, "minecraft:oak_log[axis=y]", "minecraft:oak_leaves[persistent=true]", 5);
        }
        for z in (86..=158).step_by(24) {
            lamp_post(c, 7 * s, z);
        }
    }
}

/// A round-crowned tree on a trunk of `h`.
pub(super) fn tree(c: &mut Canvas, x: i32, z: i32, log: &str, leaves: &str, h: i32) {
    let l = c.k(leaves);
    for dy in -2i32..=2 {
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                let d = dx * dx + dz * dz + dy * dy * 2;
                if d <= 10 && !(dx.abs() == 3 && dz.abs() == 3) {
                    c.set(x + dx, h + 1 + dy, z + dz, l);
                }
            }
        }
    }
    c.boxn(x, x, 1, h, z, z, log);
}

/// A stone lamp post: wall post, lantern on top.
pub(super) fn lamp_post(c: &mut Canvas, x: i32, z: i32) {
    c.boxn(x, x, 1, 2, z, z, "minecraft:stone_brick_wall");
    c.put(x, 3, z, LANTERN);
}

/// The boundary wall, posts and the gate piers.
fn boundary(c: &mut Canvas) {
    let bricks = c.k(STONE_BRICKS);
    let post = c.k("minecraft:stone_brick_wall");
    for z in AREA.min_z..=AREA.max_z {
        for x in AREA.min_x..=AREA.max_x {
            let edge = x.abs() >= 126 || z.abs() >= 162;
            let gate = z >= 162 && x.abs() <= 7;
            if !edge || gate {
                continue;
            }
            c.set(x, 1, z, bricks);
            if (x + z).rem_euclid(12) == 0 {
                c.set(x, 2, z, post);
            }
        }
    }
    for s in [-1, 1] {
        c.fill(8 * s, 9 * s, 1, 3, 162, 163, bricks);
        c.put(8 * s, 4, 162, LANTERN);
        c.put(9 * s, 4, 163, LANTERN);
    }
}

// ---- The manor ----------------------------------------------------------------

/// Central block x -48..48, z -30..20, 24 high; wings x ±(49..72), z -20..14, 18 high.
fn manor(c: &mut Canvas) {
    let planks = c.k(DARK_PLANKS);
    let air = c.air();
    // Ground floors.
    c.fill(-47, 47, 0, 0, -29, 19, planks);
    c.boxn(-71, -50, 0, 0, -19, 13, "minecraft:polished_diorite");
    c.boxn(-71, -50, 0, 0, -19, -19, DARK_PLANKS);
    c.boxn(-71, -50, 0, 0, 13, 13, DARK_PLANKS);
    c.boxn(50, 71, 0, 0, -19, 13, "minecraft:spruce_planks");
    // Wings first: the central block's walls and roof win where they meet.
    for s in [-1, 1] {
        let (x0, x1) = if s < 0 { (-72, -49) } else { (49, 72) };
        facade(c, x0, x1, -20, 14, 18);
        plates(c, x0 + 1, x1 - 1, -19, 13, &[6, 12, 18], x0, -20);
        roof(c, x0, x1, -20, 14, 18, 12, &MANOR_ROOF);
    }
    facade(c, -48, 48, -30, 20, 24);
    plates(c, -47, 47, -29, 19, &[6, 12, 18], -48, -30);
    roof(c, -48, 48, -30, 20, 24, 16, &MANOR_ROOF);
    // Attic windows in the gables.
    for x in [-48, 48] {
        c.boxn(x, x, 26, 28, -7, -3, BLACK_GLASS);
    }
    // Chimneys through the attic.
    let brick = c.k("minecraft:bricks");
    for x0 in [-35, -12, 11, 34] {
        c.fill(x0, x0 + 1, 19, 37, -6, -5, brick);
        c.boxn(x0, x0 + 1, 38, 38, -6, -5, "minecraft:stone_brick_slab[type=bottom]");
    }
    // Plate holes: the hall's double height, then the service flights.
    c.fill(-12, 12, 6, 6, 0, 19, air);
    c.fill(-11, -9, 12, 12, -28, -24, air);
    c.fill(-11, -9, 18, 18, -22, -18, air);
    // Partitions on the three main floors.
    for r0 in [0, 6, 12] {
        partitions(c, r0);
    }
    // Doors from the central block into the wings.
    for r0 in [0, 6, 12] {
        for x in [-49, -48, 48, 49] {
            c.fill(x, x, r0 + 1, r0 + 3, -2, 0, air);
        }
    }
    c.fill(-49, -48, 0, 0, -2, 0, planks);
    c.fill(48, 49, 0, 0, -2, 0, planks);
    c.fill(-1, 1, 0, 0, -30, -30, planks);
    // Front door, back door, kitchen door.
    c.fill(-2, 2, 1, 4, 20, 20, air);
    c.fill(-1, 1, 1, 3, -30, -30, air);
    c.fill(40, 41, 1, 3, -30, -30, air);
    portico(c);
    hall(c);
    drawing_room(c);
    library(c);
    dining(c);
    kitchen(c);
    ballroom(c);
    servants_hall(c);
    // First floor.
    corridors(c);
    suite(c, -1, true, 6, 0);
    suite(c, 1, true, 6, 1);
    suite(c, 1, false, 6, 2);
    study(c);
    nursery(c);
    wing_guest(c, 1, 6, 0);
    // Second floor.
    suite(c, -1, true, 12, 3);
    suite(c, 1, true, 12, 4);
    suite(c, -1, false, 12, 5);
    suite(c, 1, false, 12, 6);
    gallery_lounge(c);
    wing_guest(c, -1, 12, 1);
    wing_guest(c, 1, 12, 2);
    // Under the roof.
    dormitory(c);
}

const MANOR_ROOF: RoofStyle = RoofStyle {
    full: "minecraft:deepslate_tiles",
    slab: "minecraft:deepslate_tile_slab[type=bottom]",
    stair: "minecraft:deepslate_tile_stairs[facing=north,half=bottom]",
    gable: CALCITE,
};

/// Calcite walls framed in stone bricks every 6 rises and columns, black glass
/// windows (Java's facade).
fn facade(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, h: i32) {
    let glass = c.k(BLACK_GLASS);
    let frame = c.k(STONE_BRICKS);
    let fill = c.k(CALCITE);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let xe = x == x0 || x == x1;
            if !(xe || z == z0 || z == z1) {
                continue;
            }
            let along = if xe { z - z0 } else { x - x0 };
            for r in 1..=h {
                let framed = r % 6 == 0 || along % 6 == 0;
                let window = (2..=4).contains(&(r % 6)) && !framed;
                c.set(x, r, z, if window { glass } else if framed { frame } else { fill });
            }
        }
    }
    // A stone plinth course and footing.
    c.walls(x0, x1, 0, 1, z0, z1, frame);
}

/// Dark oak floor plates with a sea-lantern grid.
fn plates(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, rises: &[i32], ox: i32, oz: i32) {
    let planks = c.k(DARK_PLANKS);
    let lamp = c.k(SEA_LANTERN);
    for &r in rises {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let lit = (x - ox).rem_euclid(10) == 5 && (z - oz).rem_euclid(10) == 5;
                c.set(x, r, z, if lit { lamp } else { planks });
            }
        }
    }
}

/// Interior walls of one floor (`r0` is its floor plate): the hall walls at x = ±13,
/// the front/back split at z = -6, wainscot below plaster, and the doorways.
fn partitions(c: &mut Canvas, r0: i32) {
    let wains = c.k(DARK_PLANKS);
    let plaster = c.k(CALCITE);
    let air = c.air();
    for s in [-1, 1] {
        let x = 13 * s;
        c.fill(x, x, r0 + 1, r0 + 1, -29, 19, wains);
        c.fill(x, x, r0 + 2, r0 + 5, -29, 19, plaster);
        let (u0, u1) = (14 * s, 47 * s);
        c.fill(u0, u1, r0 + 1, r0 + 1, -6, -6, wains);
        c.fill(u0, u1, r0 + 2, r0 + 5, -6, -6, plaster);
        let front = if r0 == 0 { (8, 10) } else { (-4, -2) };
        c.fill(x, x, r0 + 1, r0 + 3, front.0, front.1, air);
        c.fill(x, x, r0 + 1, r0 + 3, -12, -10, air);
    }
}

fn portico(c: &mut Canvas) {
    let quartz = c.k(QUARTZ);
    c.fill(-10, 10, 0, 0, 21, 26, quartz);
    for x in [-9, -5, 5, 9] {
        c.boxn(x, x, 1, 6, 25, 25, "minecraft:quartz_pillar[axis=y]");
    }
    for x in [-9, 9] {
        c.boxn(x, x, 1, 6, 21, 21, "minecraft:quartz_pillar[axis=y]");
    }
    c.fill(-10, 10, 7, 7, 21, 26, quartz);
    c.boxn(-8, 8, 8, 8, 22, 26, "minecraft:smooth_quartz_slab[type=bottom]");
    c.put(0, 6, 23, HANGING);
    for x in [-3, 3] {
        piece(c, "city_houseplant_tall", None, x, 1, 24, Dir::South);
    }
}

/// The entrance hall (|x| <= 12): checkerboard floor, red runner, the grand stair up
/// to a gallery landing, chandeliers in the double height, a rear hall under it.
fn hall(c: &mut Canvas) {
    let light = c.k("minecraft:polished_diorite");
    let dark = c.k("minecraft:polished_deepslate");
    for z in -29..=19 {
        for x in -12..=12 {
            c.set(x, 0, z, if (x + z).rem_euclid(2) == 0 { light } else { dark });
        }
    }
    let runner = c.k("minecraft:red_carpet");
    c.fill(-1, 1, 1, 1, 5, 19, runner);
    // Grand stair: rises 1..5 from z 4 back to z 0, onto the landing (plate 6) at z -1.
    let planks = c.k(DARK_PLANKS);
    let step = c.k("minecraft:dark_oak_stairs[facing=north,half=bottom]");
    let fence = c.k(DARK_FENCE);
    for i in 0..5 {
        let z = 4 - i;
        let r = i + 1;
        c.fill(-3, 3, r, r, z, z, step);
        if r > 1 {
            c.fill(-3, 3, 1, r - 1, z, z, planks);
        }
        for x in [-4, 4] {
            c.col(x, z, 1, r, planks);
            c.set(x, r + 1, z, fence);
        }
    }
    // Gallery railing along the landing edge.
    for x in -12i32..=12 {
        if x.abs() > 3 {
            c.set(x, 7, -1, fence);
        }
    }
    // Chandeliers and sconces.
    fix(c, CHANDELIER, 0, 11, 7, Dir::North);
    fix(c, CHANDELIER, 0, 11, 14, Dir::North);
    for z in [4, 14] {
        fix(c, SCONCE, -12, 3, z, Dir::East);
        fix(c, SCONCE, 12, 3, z, Dir::West);
        fix(c, SCONCE, -12, 9, z, Dir::East);
        fix(c, SCONCE, 12, 9, z, Dir::West);
    }
    for (x, z) in [(-11, 18), (11, 18), (-11, 1), (11, 1)] {
        piece(c, "city_houseplant_tall", None, x, 1, z, Dir::South);
    }
    for x in [-5, 5] {
        fix(c, PLANTER, x, 1, 18, Dir::South);
    }
    // Rear hall: paired chairs, planters and the back door.
    for z in [-24, -16] {
        fix(c, CLUB_CHAIR, -11, 1, z, Dir::East);
        fix(c, COCKTAIL, -11, 1, z + 1, Dir::East);
        fix(c, CLUB_CHAIR, -11, 1, z + 2, Dir::East);
        fix(c, CLUB_CHAIR, 11, 1, z, Dir::West);
        fix(c, COCKTAIL, 11, 1, z + 1, Dir::West);
        fix(c, CLUB_CHAIR, 11, 1, z + 2, Dir::West);
    }
    for x in [-3, 3] {
        fix(c, PLANTER, x, 1, -29, Dir::South);
    }
    piece(c, "city_home_rug", Some("medallion"), -1, 1, -20, Dir::North);
    piece(c, "city_home_rug", Some("medallion"), -1, 1, -12, Dir::North);
}

/// West front, ground floor: fireplace, sofa group, card corner and tea table.
fn drawing_room(c: &mut Canvas) {
    // Fireplace against the z = -6 partition.
    let frame = c.k(STONE_BRICKS);
    c.fill(-33, -29, 1, 3, -5, -5, frame);
    c.boxn(-32, -30, 1, 2, -5, -5, "minecraft:air");
    c.put(-31, 1, -5, "minecraft:magma_block");
    c.put(-32, 1, -5, "minecraft:polished_blackstone");
    c.put(-30, 1, -5, "minecraft:polished_blackstone");
    c.boxn(-34, -28, 4, 4, -5, -5, "minecraft:dark_oak_slab[type=bottom]");
    fix(c, PLANTER, -34, 5, -5, Dir::South);
    piece(c, "city_home_rug", Some("medallion"), -31, 1, -3, Dir::North);
    piece(c, "city_coffee_table", None, -31, 1, 0, Dir::North);
    sofa(c, -32, 1, 2, Dir::North, 3);
    piece(c, "city_armchair", None, -34, 1, 0, Dir::East);
    piece(c, "city_armchair", None, -27, 1, 0, Dir::West);
    piece(c, "city_floor_lamp", None, -35, 1, 2, Dir::North);
    piece(c, "city_floor_lamp", None, -26, 1, 2, Dir::North);
    // Card corner.
    fix(c, COCKTAIL, -22, 1, 14, Dir::North);
    fix(c, CLUB_CHAIR, -23, 1, 14, Dir::East);
    fix(c, CLUB_CHAIR, -21, 1, 14, Dir::West);
    // Tea table by the front windows.
    piece(c, "city_kitchen_table", None, -40, 1, 14, Dir::North);
    piece(c, "city_kitchen_chair", None, -41, 1, 14, Dir::East);
    piece(c, "city_kitchen_chair", None, -39, 1, 14, Dir::West);
    piece(c, "city_kitchen_chair", None, -40, 1, 13, Dir::South);
    piece(c, "city_kitchen_chair", None, -40, 1, 15, Dir::North);
    for x in -44..=-40 {
        piece(c, "city_bookshelf_half", None, x, 1, -5, Dir::South);
    }
    for (x, z) in [(-46, 18), (-15, 18), (-46, -4)] {
        piece(c, "city_houseplant_tall", None, x, 1, z, Dir::North);
    }
    fix(c, CHANDELIER, -30, 5, 7, Dir::North);
}

/// West back, ground floor: lined walls, free-standing stacks, reading tables, nook.
fn library(c: &mut Canvas) {
    let shelf = c.k(BOOKSHELF);
    for x in -46..=-15 {
        piece(c, "city_bookshelf_full", None, x, 1, -7, Dir::North);
        c.col(x, -7, 3, 5, shelf);
    }
    for z in -28..=-8 {
        if (-13..=-9).contains(&z) {
            continue;
        }
        piece(c, "city_bookshelf_full", None, -14, 1, z, Dir::West);
        c.col(-14, z, 3, 5, shelf);
    }
    for z in [-14, -18, -22] {
        c.fill(-40, -32, 1, 3, z, z, shelf);
    }
    // Reading table with banker's lamps.
    let top = c.k(TABLE_TOP);
    c.fill(-27, -22, 1, 1, -17, -16, top);
    for x in [-26, -23] {
        piece(c, "city_bedside_lamp", None, x, 2, -17, Dir::North);
    }
    for x in -27..=-22 {
        fix(c, DINING_CHAIR, x, 1, -18, Dir::South);
        fix(c, DINING_CHAIR, x, 1, -15, Dir::North);
    }
    // Reading nook by the back windows.
    piece(c, "city_armchair", None, -46, 1, -26, Dir::East);
    piece(c, "city_kitchen_table", None, -45, 1, -27, Dir::North);
    piece(c, "city_armchair", None, -44, 1, -26, Dir::West);
    piece(c, "city_floor_lamp", None, -45, 1, -25, Dir::North);
    piece(c, "city_home_rug", Some("kilim"), -30, 1, -27, Dir::North);
    for (x, z) in [(-46, -9), (-16, -28)] {
        piece(c, "city_houseplant_tall", None, x, 1, z, Dir::North);
    }
    fix(c, CHANDELIER, -36, 5, -18, Dir::North);
    fix(c, CHANDELIER, -24, 5, -22, Dir::North);
}

/// East front, ground floor: the banquet table, sideboard and chandeliers.
fn dining(c: &mut Canvas) {
    let top = c.k(TABLE_TOP);
    let cloth = c.k("minecraft:white_carpet");
    c.fill(20, 41, 1, 1, 6, 7, top);
    c.fill(20, 41, 2, 2, 6, 7, cloth);
    for (x, z, meal) in [(24, 6, "bbq"), (30, 7, "bakery"), (36, 6, "grocery"), (27, 7, "pizza")] {
        let name = format!("goudatry:city_food_display[facing=north,meal={meal},moving=false]");
        let b = c.k(&name);
        c.set(x, 2, z, b);
    }
    for x in (21..=41).step_by(2) {
        fix(c, DINING_CHAIR, x, 1, 5, Dir::South);
        fix(c, DINING_CHAIR, x, 1, 8, Dir::North);
    }
    fix(c, DINING_CHAIR, 19, 1, 6, Dir::East);
    fix(c, DINING_CHAIR, 42, 1, 7, Dir::West);
    for x in 22..=38 {
        piece(c, "city_base_cabinet", None, x, 1, -5, Dir::South);
    }
    for (x, meal) in [(26, "bakery"), (34, "grocery")] {
        let name = format!("goudatry:city_food_display[facing=north,meal={meal},moving=false]");
        let b = c.k(&name).rotated(Rot::R180);
        c.set(x, 2, -5, b);
    }
    fix(c, CHANDELIER, 25, 5, 7, Dir::North);
    fix(c, CHANDELIER, 36, 5, 7, Dir::North);
    for (x, z) in [(46, 18), (15, 18), (46, -4)] {
        piece(c, "city_houseplant_tall", None, x, 1, z, Dir::North);
    }
    fix(c, PLANTER, 15, 1, -4, Dir::South);
}

/// East back, ground floor: counters, range, island, servants' table, pantry.
fn kitchen(c: &mut Canvas) {
    c.boxn(14, 47, 0, 0, -29, -7, "minecraft:smooth_stone");
    for x in 16..=45 {
        if (40..=41).contains(&x) {
            continue; // the back door
        }
        let id = match x {
            24 | 25 => "city_stove_oven",
            30 => "city_kitchen_sink",
            44 | 45 => "city_refrigerator",
            _ => "city_base_cabinet",
        };
        piece(c, id, None, x, 1, -29, Dir::South);
        if (16..=22).contains(&x) || (32..=39).contains(&x) {
            piece(c, "city_wall_cabinet", None, x, 3, -29, Dir::South);
        }
    }
    for x in 26..=36 {
        fix(c, COUNTER, x, 1, -19, Dir::North);
        fix(c, COUNTER, x, 1, -18, Dir::South);
    }
    for x in [40, 41] {
        for z in [-13, -12] {
            piece(c, "city_kitchen_table", None, x, 1, z, Dir::North);
        }
        piece(c, "city_kitchen_chair", None, x, 1, -14, Dir::South);
        piece(c, "city_kitchen_chair", None, x, 1, -11, Dir::North);
    }
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(46, 46, 1, 2, -28, -20, barrel);
    c.put(16, 1, -8, "minecraft:cauldron");
    piece(c, "city_houseplant_small", None, 15, 1, -8, Dir::North);
}

/// West wing, ground floor: a ballroom with a grand piano.
fn ballroom(c: &mut Canvas) {
    for z in [-10, 5] {
        fix(c, CHANDELIER, -60, 5, z, Dir::North);
    }
    // The piano.
    c.boxn(-68, -66, 1, 1, -16, -15, "minecraft:black_concrete");
    c.boxn(-68, -66, 2, 2, -16, -16, "minecraft:polished_blackstone_slab[type=bottom]");
    c.put(-67, 1, -14, "minecraft:dark_oak_slab[type=bottom]");
    c.put(-65, 1, -16, "minecraft:note_block");
    for z in (-12..=10).step_by(2) {
        if (-4..=2).contains(&z) {
            continue; // the doorway from the house
        }
        fix(c, DINING_CHAIR, -51, 1, z, Dir::West);
        fix(c, DINING_CHAIR, -70, 1, z, Dir::East);
    }
    for (x, z) in [(-71, -19), (-50, -19), (-71, 13), (-50, 13)] {
        fix(c, PLANTER, x, 1, z, Dir::North);
    }
    for z in [-8, 8] {
        fix(c, SCONCE, -71, 3, z, Dir::East);
        fix(c, SCONCE, -50, 3, z, Dir::West);
    }
}

/// East wing, ground floor: servants' hall with laundry.
fn servants_hall(c: &mut Canvas) {
    for x in 54..=65 {
        piece(c, "city_kitchen_table", None, x, 1, -4, Dir::North);
        piece(c, "city_kitchen_table", None, x, 1, -3, Dir::North);
        piece(c, "city_kitchen_chair", None, x, 1, -5, Dir::South);
        piece(c, "city_kitchen_chair", None, x, 1, -2, Dir::North);
    }
    for x in 58..=64 {
        let id = if x % 2 == 0 { "city_washing_machine" } else { "city_base_cabinet" };
        piece(c, id, None, x, 1, -19, Dir::South);
    }
    piece(c, "city_kitchen_sink", None, 66, 1, -19, Dir::South);
    for x in 52..=55 {
        piece(c, "city_wardrobe", None, x, 1, 13, Dir::North);
    }
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(71, 71, 1, 2, -18, -12, barrel);
    fix(c, CEILING_LIGHT, 60, 5, 6, Dir::North);
    piece(c, "city_houseplant_small", None, 51, 1, -19, Dir::North);
}

/// The corridors behind the hall on the upper floors and the service flights.
fn corridors(c: &mut Canvas) {
    let planks = c.k(DARK_PLANKS);
    let fence = c.k(DARK_FENCE);
    let step = c.k("minecraft:dark_oak_stairs[facing=south,half=bottom]");
    // Flight A, first to second floor: rises 7..11 at z -28..-24, up towards +Z.
    // Flight B, second floor to attic: rises 13..17 at z -22..-18.
    for (r0, z0) in [(6, -28), (12, -22)] {
        for i in 0..5 {
            let z = z0 + i;
            let r = r0 + 1 + i;
            c.fill(-11, -9, r, r, z, z, step);
            if r > r0 + 1 {
                c.fill(-11, -9, r0 + 1, r - 1, z, z, planks);
            }
        }
        // Rails round the hole in the plate above.
        let (rr, h0, h1) = (r0 + 7, z0, z0 + 4);
        for z in h0..=h1 {
            c.set(-12, rr, z, fence);
            c.set(-8, rr, z, fence);
        }
    }
    c.fill(-11, -9, 19, 19, -23, -23, fence);
    // Landing furniture on the first floor.
    for x in [-6, 6] {
        fix(c, CLUB_CHAIR, x, 7, -3, Dir::North);
    }
    fix(c, COCKTAIL, 0, 7, -27, Dir::North);
    fix(c, CLUB_CHAIR, -1, 7, -27, Dir::East);
    fix(c, CLUB_CHAIR, 1, 7, -27, Dir::West);
    for (x, z) in [(11, -28), (11, -2), (-6, -28)] {
        piece(c, "city_houseplant_tall", None, x, 7, z, Dir::North);
        piece(c, "city_houseplant_tall", None, x, 13, z, Dir::North);
    }
    for z in [-20, -8] {
        fix(c, SCONCE, 12, 9, z, Dir::West);
        fix(c, SCONCE, 12, 15, z, Dir::West);
    }
}

/// A principal suite on side `s` (-1 west, 1 east), front (z -5..19) or back
/// (z -7..-29) room, on the floor at `r0`: bed against the outer wall, walled
/// bathroom, wardrobes, a sitting group and a writing desk.
fn suite(c: &mut Canvas, s: i32, front: bool, r0: i32, v: u32) {
    let r = r0 + 1;
    // p counts away from the z = -6 partition.
    let far = if front { 25 } else { 23 };
    let zp = |p: i32| if front { -6 + p } else { -6 - p };
    let zmin = |p0: i32, p1: i32| zp(p0).min(zp(p1));
    let xu = |u: i32| u * s;
    let xmin = |u0: i32, u1: i32| xu(u0).min(xu(u1));
    let out = if s > 0 { Dir::East } else { Dir::West };
    let inward = out.opposite();
    let far_dir = if front { Dir::South } else { Dir::North };
    let near_dir = far_dir.opposite();
    // Bed with its head on the outer wall.
    if v % 3 == 2 {
        for p in [13, 17] {
            piece(c, "city_single_bed", None, xmin(46, 47), r, zp(p), inward);
            piece(c, "city_bedside_lamp", None, xu(47), r, zp(p + 1), inward);
        }
    } else {
        piece(c, "city_double_bed", None, xmin(46, 47), r, zmin(15, 16), inward);
        piece(c, "city_bedside_lamp", None, xu(47), r, zp(14), inward);
        piece(c, "city_bedside_lamp", None, xu(47), r, zp(17), inward);
    }
    let rug = ["medallion", "kilim", "arch"][(v % 3) as usize];
    piece(c, "city_home_rug", Some(rug), xmin(42, 43), r, zmin(15, 16), Dir::North);
    // Bathroom in the far inner corner: walls at p = far - 7 and u = 23.
    let tile = c.k("minecraft:white_concrete");
    let wall = c.k(CALCITE);
    let air = c.air();
    let pw = far - 7;
    c.fill(xu(14), xu(23), r, r + 4, zp(pw), zp(pw), wall);
    c.fill(xu(23), xu(23), r, r + 4, zp(pw), zp(far), wall);
    c.fill(xu(17), xu(18), r, r + 2, zp(pw), zp(pw), air);
    c.fill(xu(14), xu(22), r0, r0, zp(pw + 1), zp(far), tile);
    piece(c, "city_bathtub", None, xu(15), r, zmin(far - 1, far), near_dir);
    piece(c, "city_toilet", None, xu(20), r, zp(far), near_dir);
    piece(c, "city_bathroom_vanity", None, xu(22), r, zp(far - 3), inward);
    piece(c, "city_houseplant_small", None, xu(14), r, zp(pw + 1), near_dir);
    // Wardrobes and dresser on the partition.
    for u in 30..=32 {
        piece(c, "city_wardrobe", None, xu(u), r, zp(1), far_dir);
    }
    piece(c, "city_dresser", None, xu(34), r, zp(1), far_dir);
    // Sitting group: the sofa faces the outer wall, its seats running along the
    // clockwise side of that facing from its right end.
    let run = out.rotate(Rot::R90);
    let start_p = if (run == Dir::South) == front { 9 } else { 11 };
    sofa(c, xu(36), r, zp(start_p), out, 3);
    piece(c, "city_coffee_table", None, xu(38), r, zmin(9, 10), out);
    piece(c, "city_armchair", None, xu(40), r, zp(10), inward);
    piece(c, "city_floor_lamp", None, xu(36), r, zp(12), Dir::North);
    // Writing desk on the far wall.
    fix(c, DESK, xu(26), r, zp(far), near_dir);
    fix(c, DINING_CHAIR, xu(26), r, zp(far - 1), far_dir);
    piece(c, "city_houseplant_tall", None, xu(46), r, zp(far), Dir::North);
    piece(c, "city_houseplant_tall", None, xu(46), r, zp(1), Dir::North);
}

/// West back, first floor: the duke's study. The cordoned quartz plinth against the
/// back wall is the reserved relic/quest spot ([`STUDY_PLINTH`]).
fn study(c: &mut Canvas) {
    let r = 7;
    let shelf = c.k(BOOKSHELF);
    for x in -46..=-15 {
        if (-34..=-26).contains(&x) {
            continue;
        }
        piece(c, "city_bookshelf_full", None, x, r, -29, Dir::South);
        c.col(x, -29, r + 2, r + 4, shelf);
    }
    // Desk facing the door, chair behind it.
    for x in -32..=-30 {
        fix(c, DESK, x, r, -18, Dir::North);
    }
    fix(c, CLUB_CHAIR, -31, r, -19, Dir::South);
    piece(c, "city_bedside_lamp", None, -32, r + 1, -18, Dir::South);
    fix(c, "goudatry:city_monitor[facing=north]", -30, r + 1, -18, Dir::North);
    for x in [-32, -30] {
        fix(c, CLUB_CHAIR, x, r, -16, Dir::North);
    }
    piece(c, "city_home_rug", Some("medallion"), -32, r, -15, Dir::North);
    // The plinth: chiseled quartz with an empty top, roped off, lit from the floor.
    let (px, pr, pz) = STUDY_PLINTH;
    c.put(px, pr, pz, "minecraft:chiseled_quartz_block");
    c.boxn(px - 4, px + 4, r - 1, r - 1, pz - 2, pz + 2, "minecraft:polished_deepslate");
    for (x, z) in [(px - 2, pz + 2), (px + 2, pz + 2)] {
        fix(c, "goudatry:casino_velvet_rope[facing=north]", x, r, z, Dir::North);
    }
    for x in px - 1..=px + 1 {
        fix(c, "goudatry:casino_velvet_rope_span[facing=north]", x, r, pz + 2, Dir::North);
    }
    for x in [px - 3, px + 3] {
        fix(c, "goudatry:casino_floor_light[facing=north]", x, r, pz, Dir::South);
    }
    // Map table, safe, fireside chairs.
    c.put(-20, r, -16, "minecraft:cartography_table");
    fix(c, "goudatry:casino_deposit_boxes[facing=north]", -46, r, -8, Dir::East);
    piece(c, "city_armchair", None, -44, r, -22, Dir::East);
    piece(c, "city_armchair", None, -42, r, -22, Dir::West);
    piece(c, "city_kitchen_table", None, -43, r, -23, Dir::North);
    piece(c, "city_floor_lamp", None, -43, r, -21, Dir::North);
    piece(c, "city_houseplant_tall", None, -15, r, -8, Dir::North);
}

/// West wing, first floor: the nursery.
fn nursery(c: &mut Canvas) {
    let r = 7;
    for z in [-16, -10] {
        piece(c, "city_single_bed", None, -71, r, z, Dir::East);
        piece(c, "city_bedside_lamp", None, -71, r, z + 2, Dir::East);
    }
    piece(c, "city_home_rug", Some("kilim"), -66, r, -14, Dir::North);
    piece(c, "city_kitchen_table", None, -60, r, 6, Dir::North);
    piece(c, "city_kitchen_chair", None, -61, r, 6, Dir::East);
    piece(c, "city_kitchen_chair", None, -59, r, 6, Dir::West);
    for x in -56..=-53 {
        piece(c, "city_bookshelf_half", None, x, r, 13, Dir::North);
    }
    piece(c, "city_wardrobe", None, -70, r, 13, Dir::North);
    piece(c, "city_dresser", None, -68, r, 13, Dir::North);
    c.put(-66, r, 12, "minecraft:white_wool");
    c.put(-66, r + 1, 12, "minecraft:brown_wool");
    piece(c, "city_houseplant_small", None, -51, r, -19, Dir::North);
    fix(c, CEILING_LIGHT, -60, r + 4, -4, Dir::North);
}

/// A wing bedroom on side `s` at `r0`: two beds, a walled washroom, wardrobes.
fn wing_guest(c: &mut Canvas, s: i32, r0: i32, v: u32) {
    let r = r0 + 1;
    let xu = |u: i32| u * s;
    let out = if s > 0 { Dir::East } else { Dir::West };
    let inward = out.opposite();
    let xmin = |u0: i32, u1: i32| xu(u0).min(xu(u1));
    for z in [-9, 7] {
        if v % 2 == 0 {
            piece(c, "city_double_bed", None, xmin(70, 71), r, z, inward);
            piece(c, "city_bedside_lamp", None, xu(71), r, z - 1, inward);
            piece(c, "city_bedside_lamp", None, xu(71), r, z + 2, inward);
        } else {
            piece(c, "city_single_bed", None, xmin(70, 71), r, z, inward);
            piece(c, "city_single_bed", None, xmin(70, 71), r, z + 2, inward);
            piece(c, "city_bedside_lamp", None, xu(71), r, z - 1, inward);
        }
    }
    // Washroom: walls at z = -13 and u = 58.
    let wall = c.k(CALCITE);
    let air = c.air();
    c.fill(xu(50), xu(58), r, r + 4, -13, -13, wall);
    c.fill(xu(58), xu(58), r, r + 4, -19, -13, wall);
    c.fill(xu(53), xu(54), r, r + 2, -13, -13, air);
    c.boxn(xu(50), xu(57), r0, r0, -19, -14, "minecraft:white_concrete");
    piece(c, "city_bathtub", None, xu(51), r, -19, Dir::South);
    piece(c, "city_toilet", None, xu(55), r, -19, Dir::South);
    piece(c, "city_bathroom_vanity", None, xu(57), r, -16, inward);
    for u in 60..=61 {
        piece(c, "city_wardrobe", None, xu(u), r, 13, Dir::North);
    }
    piece(c, "city_dresser", None, xu(63), r, 13, Dir::North);
    piece(c, "city_armchair", None, xu(62), r, 0, out);
    piece(c, "city_floor_lamp", None, xu(62), r, 2, Dir::North);
    piece(c, "city_houseplant_tall", None, xu(51), r, 12, Dir::North);
    fix(c, CEILING_LIGHT, xu(62), r + 4, -2, Dir::North);
}

/// Second floor over the hall: a gallery lounge.
fn gallery_lounge(c: &mut Canvas) {
    let r = 13;
    sofa(c, -8, r, 8, Dir::East, 3);
    sofa(c, 8, r, 10, Dir::West, 3);
    piece(c, "city_coffee_table", None, -1, r, 9, Dir::North);
    piece(c, "city_home_rug", Some("arch"), -1, r, 6, Dir::North);
    for x in -10i32..=10 {
        if x.abs() <= 1 {
            continue;
        }
        piece(c, "city_bookshelf_half", None, x, r, 19, Dir::North);
    }
    for (x, z) in [(-11, 1), (11, 1), (-11, 18), (11, 18)] {
        piece(c, "city_houseplant_tall", None, x, r, z, Dir::North);
    }
    piece(c, "city_floor_lamp", None, -8, r, 12, Dir::North);
    piece(c, "city_floor_lamp", None, 8, r, 6, Dir::North);
    fix(c, CHANDELIER, 0, 17, 9, Dir::North);
}

/// Under the roof: the servants' dormitory.
fn dormitory(c: &mut Canvas) {
    let r = 19;
    for x in [-44, -40, -30, -26, -20, 20, 26, 30, 40, 44] {
        piece(c, "city_single_bed", None, x, r, 18, Dir::North);
        piece(c, "city_single_bed", None, x, r, -29, Dir::South);
        piece(c, "city_dresser", None, x + 1, r, 19, Dir::North);
        piece(c, "city_dresser", None, x + 1, r, -29, Dir::South);
    }
    for x in [-42, -28, 28, 42] {
        piece(c, "city_floor_lamp", None, x, r, 18, Dir::North);
        piece(c, "city_floor_lamp", None, x, r, -28, Dir::North);
    }
    for x in -1..=0 {
        piece(c, "city_kitchen_table", None, x, r, 4, Dir::North);
        piece(c, "city_kitchen_chair", None, x, r, 3, Dir::South);
        piece(c, "city_kitchen_chair", None, x, r, 5, Dir::North);
    }
    piece(c, "city_floor_lamp", None, 2, r, 4, Dir::North);
    for x in [-46, 46] {
        piece(c, "city_wardrobe", None, x, r, 0, if x < 0 { Dir::East } else { Dir::West });
        piece(c, "city_wardrobe", None, x, r, 1, if x < 0 { Dir::East } else { Dir::West });
    }
}

// ---- Outbuildings -------------------------------------------------------------

fn outbuildings(c: &mut Canvas) {
    stable(c);
    carriage_house(c);
    guest_lodge(c);
    cottage(c);
    orangery(c);
}

/// Stable (-116..-78, -116..-62), with its fenced yard.
fn stable(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (-116, -78, -116, -62, 10);
    c.boxn(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, COARSE);
    c.boxn(-100, -94, 0, 0, z0 + 1, z1 - 1, "minecraft:stone_bricks");
    shell(c, x0, x1, z0, z1, h, "minecraft:bricks", DARK_PLANKS, 4, 5);
    roof(c, x0, x1, z0, z1, h, 12, &DARK_ROOF);
    // Stalls either side of the aisle, split every 7, gated fronts.
    let fence = c.k(DARK_FENCE);
    for side in [(-115, -101), (-93, -79)] {
        let front = if side.0 < -100 { -101 } else { -93 };
        for z in z0 + 1..=z1 - 1 {
            c.set(front, 1, z, fence);
        }
        for zd in (z0 + 7..z1).step_by(7) {
            c.fill(side.0, side.1, 1, 1, zd, zd, fence);
        }
        for zs in (z0 + 4..z1).step_by(7) {
            // A gate facing east spans along z, in line with the stall front.
            fix(c, "minecraft:dark_oak_fence_gate[facing=north,in_wall=false,open=false]", front, 1, zs, Dir::East);
            let back = if side.0 < -100 { side.0 } else { side.1 };
            c.put(back, 1, zs - 2, "minecraft:hay_block[axis=y]");
            c.put(back, 1, zs + 1, "minecraft:water_cauldron[level=3]");
        }
    }
    for zs in [-112, -98, -84] {
        c.spawn(-108, 1, zs, "minecraft:horse", SPAWN_TAG);
    }
    c.spawn(-86, 1, -105, "minecraft:horse", SPAWN_TAG);
    for z in (z0 + 4..z1).step_by(8) {
        c.put(-97, h - 1, z, HANGING);
    }
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(-99, -95, 1, 1, z0 + 1, z0 + 1, barrel);
    // The yard.
    let (yx0, yx1, yz0, yz1) = (-116, -72, -58, -34);
    c.boxn(yx0, yx1, 0, 0, yz0, yz1, COARSE);
    for z in yz0..=yz1 {
        for x in yx0..=yx1 {
            let edge = x == yx0 || x == yx1 || z == yz0 || z == yz1;
            let gate = z == yz1 && (x + 94).abs() <= 3;
            let door = z == yz0 && (x + 97).abs() <= 4;
            if edge && !gate && !door {
                c.set(x, 1, z, fence);
            }
        }
    }
    let hay = c.k("minecraft:hay_block[axis=y]");
    for (x, z) in [(-113, -55), (-112, -55), (-113, -54), (-76, -55), (-76, -54)] {
        c.set(x, 1, z, hay);
    }
    c.set(-113, 2, -55, hay);
    for x in -88..=-84 {
        c.put(x, 1, -36, "minecraft:water_cauldron[level=3]");
    }
    c.spawn(-104, 1, -46, "minecraft:horse", SPAWN_TAG);
}

/// Carriage house (78..116, -110..-66): a limousine, a carriage and a workshop.
fn carriage_house(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (78, 116, -110, -66, 9);
    c.boxn(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, "minecraft:polished_andesite");
    shell(c, x0, x1, z0, z1, h, STONE_BRICKS, "minecraft:spruce_planks", 4, 5);
    roof(c, x0, x1, z0, z1, h, 12, &TILE_ROOF);
    car(c, 86, -100, "minecraft:black_concrete");
    car(c, 106, -100, "minecraft:gray_concrete");
    // A coach: wheels, body, lamps.
    for z in [-86, -82] {
        for x in [94, 98] {
            c.put(x, 1, z, "minecraft:polished_blackstone");
        }
    }
    c.boxn(95, 97, 1, 1, -86, -82, DARK_PLANKS);
    c.boxn(95, 97, 2, 3, -85, -83, "minecraft:spruce_planks");
    c.boxn(95, 97, 4, 4, -86, -82, "minecraft:dark_oak_slab[type=bottom]");
    c.put(95, 3, -84, BLACK_GLASS);
    c.put(97, 3, -84, BLACK_GLASS);
    // Workshop along the back.
    c.put(82, 1, -109, "minecraft:crafting_table");
    c.put(83, 1, -109, "minecraft:smithing_table");
    c.put(84, 1, -109, "minecraft:anvil[facing=east]");
    c.put(85, 1, -109, "minecraft:grindstone[face=floor,facing=north]");
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(87, 92, 1, 2, -109, -109, barrel);
    c.put(115, 1, -109, "minecraft:cauldron");
    for z in (z0 + 6..z1).step_by(10) {
        for x in [88, 106] {
            c.put(x, h - 1, z, HANGING);
        }
    }
}

/// A parked car facing the door (+Z): 3 wide, 7 long, from (x, z).
pub(super) fn car(c: &mut Canvas, x: i32, z: i32, paint: &str) {
    let body = c.k(paint);
    let wheel = c.k("minecraft:polished_blackstone");
    c.fill(x, x + 2, 1, 1, z, z + 6, body);
    for (wx, wz) in [(x, z + 1), (x + 2, z + 1), (x, z + 5), (x + 2, z + 5)] {
        c.set(wx, 1, wz, wheel);
    }
    c.fill(x, x + 2, 2, 2, z + 5, z + 6, body);
    c.fill(x, x + 2, 2, 2, z, z, body);
    c.boxn(x, x + 2, 2, 2, z + 1, z + 4, BLACK_GLASS);
    c.boxn(x, x + 2, 3, 3, z + 1, z + 4, "minecraft:black_concrete");
    c.put(x, 1, z + 6, SEA_LANTERN);
    c.put(x + 2, 1, z + 6, SEA_LANTERN);
    c.put(x, 1, z, "minecraft:red_concrete");
    c.put(x + 2, 1, z, "minecraft:red_concrete");
}

/// Guest lodge (-118..-88, 84..122): living room, kitchenette, bedroom with bath.
fn guest_lodge(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (-118, -88, 84, 122, 8);
    c.boxn(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, DARK_PLANKS);
    shell(c, x0, x1, z0, z1, h, CALCITE, DARK_PLANKS, 1, 3);
    roof(c, x0, x1, z0, z1, h, 12, &TILE_ROOF);
    let r = 1;
    // Bedroom behind a wall at z = 103.
    let wall = c.k(CALCITE);
    let air = c.air();
    c.fill(x0 + 1, x1 - 1, 1, h - 1, 103, 103, wall);
    c.fill(-104, -102, 1, 3, 103, 103, air);
    piece(c, "city_double_bed", None, -110, r, 85, Dir::South);
    piece(c, "city_bedside_lamp", None, -111, r, 85, Dir::South);
    piece(c, "city_bedside_lamp", None, -108, r, 85, Dir::South);
    piece(c, "city_wardrobe", None, -117, r, 95, Dir::East);
    piece(c, "city_wardrobe", None, -117, r, 96, Dir::East);
    piece(c, "city_dresser", None, -117, r, 98, Dir::East);
    c.fill(-97, -97, 1, h - 1, 85, 93, wall);
    c.fill(-96, -89, 1, h - 1, 93, 93, wall);
    c.fill(-94, -93, 1, 3, 93, 93, air);
    c.boxn(-96, -89, 0, 0, 85, 92, "minecraft:white_concrete");
    piece(c, "city_bathtub", None, -89, r, 85, Dir::West);
    piece(c, "city_toilet", None, -89, r, 89, Dir::West);
    piece(c, "city_bathroom_vanity", None, -89, r, 91, Dir::West);
    piece(c, "city_home_rug", Some("arch"), -110, r, 89, Dir::North);
    // Living room.
    sofa(c, -112, r, 112, Dir::North, 3);
    piece(c, "city_coffee_table", None, -112, r, 110, Dir::North);
    piece(c, "city_tv_stand", None, -112, r, 105, Dir::South);
    piece(c, "city_armchair", None, -114, r, 110, Dir::East);
    piece(c, "city_home_rug", Some("medallion"), -112, r, 107, Dir::North);
    piece(c, "city_floor_lamp", None, -116, r, 113, Dir::North);
    // Kitchenette on the east wall.
    for z in 106..=114 {
        let id = match z {
            108 => "city_stove_oven",
            110 => "city_kitchen_sink",
            114 => "city_refrigerator",
            _ => "city_base_cabinet",
        };
        piece(c, id, None, -89, r, z, Dir::West);
    }
    piece(c, "city_kitchen_table", None, -96, r, 112, Dir::North);
    piece(c, "city_kitchen_chair", None, -97, r, 112, Dir::East);
    piece(c, "city_kitchen_chair", None, -95, r, 112, Dir::West);
    piece(c, "city_houseplant_tall", None, -117, r, 121, Dir::North);
    for (x, z) in [(-103, 112), (-103, 93)] {
        fix(c, CEILING_LIGHT, x, h - 1, z, Dir::North);
    }
}

/// Groundskeeper's cottage (-82..-58, 104..132).
fn cottage(c: &mut Canvas) {
    let (x0, x1, z0, z1, h) = (-82, -58, 104, 132, 7);
    c.boxn(x0 + 1, x1 - 1, 0, 0, z0 + 1, z1 - 1, "minecraft:spruce_planks");
    shell(c, x0, x1, z0, z1, h, STONE_BRICKS, "minecraft:spruce_planks", 1, 3);
    roof(c, x0, x1, z0, z1, h, 12, &DARK_ROOF);
    let r = 1;
    piece(c, "city_single_bed", None, -81, r, 105, Dir::South);
    piece(c, "city_bedside_lamp", None, -80, r, 105, Dir::South);
    piece(c, "city_wardrobe", None, -78, r, 105, Dir::South);
    piece(c, "city_stove_oven", None, -59, r, 108, Dir::West);
    piece(c, "city_kitchen_sink", None, -59, r, 109, Dir::West);
    piece(c, "city_base_cabinet", None, -59, r, 110, Dir::West);
    piece(c, "city_refrigerator", None, -59, r, 111, Dir::West);
    piece(c, "city_kitchen_table", None, -66, r, 118, Dir::North);
    piece(c, "city_kitchen_chair", None, -67, r, 118, Dir::East);
    piece(c, "city_armchair", None, -76, r, 124, Dir::East);
    piece(c, "city_floor_lamp", None, -77, r, 126, Dir::North);
    let barrel = c.k("minecraft:barrel[facing=up]");
    c.fill(-81, -81, 1, 2, 120, 130, barrel);
    c.put(-60, 1, 130, "minecraft:grindstone[face=floor,facing=north]");
    c.put(-61, 1, 130, "minecraft:composter");
    fix(c, CEILING_LIGHT, -70, h - 1, 118, Dir::North);
}

/// The orangery (82..116 x 78..118): quartz base, glass walls and roof, citrus trees.
fn orangery(c: &mut Canvas) {
    let (x0, x1, z0, z1) = (82, 116, 78, 118);
    let quartz = c.k(QUARTZ);
    let glass = c.k("minecraft:glass");
    c.fill(x0, x1, 0, 0, z0, z1, quartz);
    c.boxn(x0 + 1, x1 - 1, 0, 0, 97, 99, GRAVEL);
    c.boxn(98, 100, 0, 0, z0 + 1, z1 - 1, GRAVEL);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let edge = x == x0 || x == x1 || z == z0 || z == z1;
            let rib = (x + z).rem_euclid(6) == 0;
            if edge {
                for r in 1..=7 {
                    c.set(x, r, z, if r == 1 || rib { quartz } else { glass });
                }
            }
            c.set(x, 8, z, if rib || edge { quartz } else { glass });
        }
    }
    let air = c.air();
    c.fill(98, 100, 1, 3, z1, z1, air);
    for z in (84..=112).step_by(9) {
        for x in [88, 110] {
            c.put(x, 0, z, "minecraft:grass_block");
            tree(c, x, z, "minecraft:oak_log[axis=y]", "minecraft:flowering_azalea_leaves[persistent=true]", 2);
        }
    }
    fix(c, "goudatry:city_park_fountain_nozzle[facing=north]", 99, 1, 98, Dir::North);
    for (x, z, f) in [(95, 96, Dir::South), (103, 100, Dir::North), (95, 100, Dir::North), (103, 96, Dir::South)] {
        fix(c, BENCH, x, 1, z, f);
    }
    for x in (84..=114).step_by(3) {
        piece(c, "city_houseplant_small", None, x, 1, z0 + 1, Dir::South);
    }
}

// ---------------------------------------------------------------------------
// Shared drawing helpers (also used by the farms)
// ---------------------------------------------------------------------------

/// The quarter turn that takes north to `d`.
pub(super) fn rot_of(d: Dir) -> Rot {
    Rot::from_turns(match d {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
    })
}

/// Furniture piece `id` (registry path) facing `facing`, its turned footprint's
/// minimum corner at (x, z), bottom at rise `r`. `look` picks a rug pattern.
pub(super) fn piece(c: &mut Canvas, id: &str, look: Option<&str>, x: i32, r: i32, z: i32, facing: Dir) {
    let rot = rot_of(facing);
    let cells = furniture_cells(id, look, false);
    if cells.is_empty() {
        let _ = c.k(&format!("goudatry:{id}"));
        return;
    }
    let turned: Vec<(i32, i32, i32, String)> = cells
        .into_iter()
        .map(|(o, n)| {
            let (ox, oz) = rot.to_world(o[0], o[2]);
            (ox, o[1], oz, n)
        })
        .collect();
    let mx = turned.iter().map(|t| t.0).min().unwrap_or(0);
    let mz = turned.iter().map(|t| t.2).min().unwrap_or(0);
    for (ox, oy, oz, n) in turned {
        let b = c.k(&n).rotated(rot);
        c.set(x + ox - mx, r + oy, z + oz - mz, b);
    }
}

/// A single block authored facing north, turned to `facing`.
pub(super) fn fix(c: &mut Canvas, name: &str, x: i32, r: i32, z: i32, facing: Dir) {
    let b = c.k(name).rotated(rot_of(facing));
    c.set(x, r, z, b);
}

/// A sofa of `len` seats facing `facing`, its right arm end at (x, z), the seats
/// running along the clockwise side of `facing` (one seat is an armchair).
pub(super) fn sofa(c: &mut Canvas, x: i32, r: i32, z: i32, facing: Dir, len: i32) {
    let (sx, sz) = facing.rotate(Rot::R90).step();
    for i in 0..len {
        let id = if len == 1 {
            "city_armchair"
        } else if i == 0 {
            "city_sofa_right"
        } else if i == len - 1 {
            "city_sofa_left"
        } else {
            "city_sofa_middle"
        };
        piece(c, id, None, x + sx * i, r, z + sz * i, facing);
    }
}

/// A gable roof's blocks: a full block, its bottom slab, its stair (authored facing
/// north) for the eaves, and the gable infill.
pub(super) struct RoofStyle {
    pub full: &'static str,
    pub slab: &'static str,
    pub stair: &'static str,
    pub gable: &'static str,
}

const DARK_ROOF: RoofStyle = RoofStyle {
    full: DARK_PLANKS,
    slab: "minecraft:dark_oak_slab[type=bottom]",
    stair: "minecraft:dark_oak_stairs[facing=north,half=bottom]",
    gable: "minecraft:bricks",
};

const TILE_ROOF: RoofStyle = RoofStyle {
    full: "minecraft:deepslate_tiles",
    slab: "minecraft:deepslate_tile_slab[type=bottom]",
    stair: "minecraft:deepslate_tile_stairs[facing=north,half=bottom]",
    gable: STONE_BRICKS,
};

/// A gable roof over walls x0..x1 by z0..z1 of height `h`, the ridge along x: the
/// layer at `h + 1 + min(cap, half - |dz|) / 2` (a slab on the odd half steps), one
/// block of overhang with eave stairs, and the gables at the x ends filled.
pub(super) fn roof(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, h: i32, cap: i32, style: &RoofStyle) {
    let full = c.k(style.full);
    let slab = c.k(style.slab);
    let stair = c.k(style.stair);
    let gable = c.k(style.gable);
    for z in z0..=z1 {
        let level = roof_level(z0, z1, h, cap, z);
        let b = if half_step(z0, z1, cap, z) { slab } else { full };
        for x in x0 - 1..=x1 + 1 {
            c.set(x, level, z, b);
        }
        if level > h + 1 {
            for x in [x0, x1] {
                c.col(x, z, h + 1, level - 1, gable);
            }
        }
    }
    for x in x0 - 1..=x1 + 1 {
        c.set(x, h, z1 + 1, stair);
        c.set(x, h, z0 - 1, stair.rotated(Rot::R180));
    }
}

/// The roof's rise at local z (see [`roof`]).
pub(super) fn roof_level(z0: i32, z1: i32, h: i32, cap: i32, z: i32) -> i32 {
    let d = roof_d(z0, z1, cap, z);
    h + 1 + (d + 1) / 2
}

fn roof_d(z0: i32, z1: i32, cap: i32, z: i32) -> i32 {
    ((z1 - z0) / 2 - (z - (z0 + z1) / 2).abs()).clamp(0, cap)
}

/// Whether the roof row at z is a slab (an odd half step).
fn half_step(z0: i32, z1: i32, cap: i32, z: i32) -> bool {
    roof_d(z0, z1, cap, z) % 2 == 1
}

/// An outbuilding shell: walls to `h` with paired windows, a flat ceiling plate at
/// `h`, and a front (+Z) door `2 * door_half + 1` wide and `door_h` high.
pub(super) fn shell(c: &mut Canvas, x0: i32, x1: i32, z0: i32, z1: i32, h: i32, wall: &str, ceiling: &str, door_half: i32, door_h: i32) {
    let w = c.k(wall);
    let glass = c.k(BLACK_GLASS);
    let ceil = c.k(ceiling);
    c.fill(x0 + 1, x1 - 1, h, h, z0 + 1, z1 - 1, ceil);
    c.walls(x0, x1, 0, 0, z0, z1, w);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let xe = x == x0 || x == x1;
            if !(xe || z == z0 || z == z1) {
                continue;
            }
            let (along, len) = if xe { (z - z0, z1 - z0) } else { (x - x0, x1 - x0) };
            let window = along >= 2 && along <= len - 2 && (2..=3).contains(&along.rem_euclid(5));
            for r in 1..=h {
                let pane = window && (2..=(h - 3).max(2)).contains(&r);
                c.set(x, r, z, if pane { glass } else { w });
            }
        }
    }
    let cx = (x0 + x1) / 2;
    let air = c.air();
    c.fill(cx - door_half, cx + door_half, 1, door_h, z1, z1, air);
}

/// Every block string the estate writes (the farms list their own). Rotatable ones
/// are authored facing north; the table adds the turns.
pub const BLOCKS: &[&str] = &[
    "goudatry:casino_chandelier[facing=north]",
    "goudatry:casino_club_chair[facing=north]",
    "goudatry:casino_cocktail_table[facing=north]",
    "goudatry:casino_deposit_boxes[facing=north]",
    "goudatry:casino_floor_light[facing=north]",
    "goudatry:casino_planter[facing=north]",
    "goudatry:casino_velvet_rope[facing=north]",
    "goudatry:casino_velvet_rope_span[facing=north]",
    "goudatry:casino_wall_sconce[facing=north]",
    "goudatry:city_ceiling_light[facing=north,lit=true]",
    "goudatry:city_counter[facing=north]",
    "goudatry:city_desk[facing=north]",
    "goudatry:city_dining_chair[facing=north]",
    "goudatry:city_monitor[facing=north]",
    "goudatry:city_park_bench[facing=north]",
    "goudatry:city_park_fountain_nozzle[facing=north]",
    "minecraft:air",
    "minecraft:allium",
    "minecraft:anvil[facing=east]",
    "minecraft:azalea_leaves[persistent=true]",
    "minecraft:azure_bluet",
    "minecraft:barrel[facing=up]",
    "minecraft:black_concrete",
    "minecraft:black_stained_glass",
    "minecraft:bookshelf",
    "minecraft:bricks",
    "minecraft:brown_wool",
    "minecraft:calcite",
    "minecraft:cartography_table",
    "minecraft:cauldron",
    "minecraft:chiseled_quartz_block",
    "minecraft:coarse_dirt",
    "minecraft:composter",
    "minecraft:cornflower",
    "minecraft:crafting_table",
    "minecraft:dark_oak_fence",
    "minecraft:dark_oak_fence_gate[facing=north,in_wall=false,open=false]",
    "minecraft:dark_oak_leaves[persistent=true]",
    "minecraft:dark_oak_planks",
    "minecraft:dark_oak_slab[type=bottom]",
    "minecraft:dark_oak_slab[type=top]",
    "minecraft:dark_oak_stairs[facing=north,half=bottom]",
    "minecraft:dark_oak_stairs[facing=south,half=bottom]",
    "minecraft:deepslate_tile_slab[type=bottom]",
    "minecraft:deepslate_tile_stairs[facing=north,half=bottom]",
    "minecraft:deepslate_tiles",
    "minecraft:dirt",
    "minecraft:flowering_azalea_leaves[persistent=true]",
    "minecraft:glass",
    "minecraft:grass_block",
    "minecraft:gravel",
    "minecraft:gray_concrete",
    "minecraft:green_concrete",
    "minecraft:grindstone[face=floor,facing=north]",
    "minecraft:hay_block[axis=y]",
    "minecraft:iron_bars",
    "minecraft:lantern",
    "minecraft:lantern[hanging=true]",
    "minecraft:lily_of_the_valley",
    "minecraft:magma_block",
    "minecraft:note_block",
    "minecraft:oak_leaves[persistent=true]",
    "minecraft:oak_log[axis=y]",
    "minecraft:oxeye_daisy",
    "minecraft:polished_andesite",
    "minecraft:polished_blackstone",
    "minecraft:polished_blackstone_slab[type=bottom]",
    "minecraft:polished_deepslate",
    "minecraft:polished_diorite",
    "minecraft:poppy",
    "minecraft:quartz_pillar[axis=y]",
    "minecraft:quartz_slab[type=bottom]",
    "minecraft:quartz_stairs[facing=south,half=bottom]",
    "minecraft:quartz_stairs[facing=west,half=bottom]",
    "minecraft:red_carpet",
    "minecraft:red_concrete",
    "minecraft:red_tulip",
    "minecraft:rose_bush[half=lower]",
    "minecraft:rose_bush[half=upper]",
    "minecraft:sea_lantern",
    "minecraft:smithing_table",
    "minecraft:smooth_quartz",
    "minecraft:smooth_quartz_slab[type=bottom]",
    "minecraft:smooth_stone",
    "minecraft:smooth_stone_slab[type=bottom]",
    "minecraft:spruce_planks",
    "minecraft:stone",
    "minecraft:stone_brick_slab[type=bottom]",
    "minecraft:stone_brick_wall",
    "minecraft:stone_bricks",
    "minecraft:water",
    "minecraft:water_cauldron[level=3]",
    "minecraft:white_carpet",
    "minecraft:white_concrete",
    "minecraft:white_tulip",
    "minecraft:white_wool",
];
