//! The coastal reservation of a coastal city (spec §1.5 "Coast"): the quays, the
//! piers, the feeder ramp, the preserved natural bank and the sewer outfalls. The
//! maritime district's buildings, cranes and vessels are drawn on top by
//! [`super::maritime`].
//!
//! Frame: `CityPlan::coast` (local +Z seaward, footprint x -390..390, z -350..780,
//! quays at `quay_y` = sea + 2). The reservation owns every column of its footprint
//! (`COAST` in the owner chain), so the core's land fill never closes the harbour;
//! columns it doesn't develop stay natural.
//!
//! Per column, Java style (pure in the local position and the natural ground):
//! - **Developed quay** (terminal, marina apron, feeder): `stone_bricks` in the top 3
//!   rows under the surface and stone down to the natural floor (straight down through
//!   water); air above to `max(natural + 28, grade + 48)`; the surface is smooth stone
//!   with a light-gray grid every 24 on the terminal, stone bricks elsewhere and gray
//!   concrete on the feeder.
//! - **Piers** (walkways leaving the quay over water): a deck only, with a pile down
//!   to the floor where `(x + z) % 12 == 0`, and 5 blocks of headroom.
//! - **Feeder ramp** (local x 92..104, z -350..-331): lerps from the quay into the
//!   natural ground over 20 blocks.
//! - **Preserved bank**: east of `x >= 260 + round(11 sin((z + 91) / 23))` (z >= -104),
//!   and on any water east of x 247 in that band, the natural shore stays.
//! - **Outfalls**: 5-wide grated mouths every 64 blocks along local z 24..28,
//!   x -350..80, where the sewers end at the quay.
//!
//! Streetlights are suppressed in the whole reservation: the street overlays should
//! skip columns where [`in_footprint`] holds.
//!
//! Hooks for the plan core: [`in_footprint`], [`floor`] (the density reshape of the
//! reservation) and [`recovery_quay`] (spec §4.17's freight-mission bay).

use std::sync::OnceLock;

use crate::city::blocks::{self, Blk};
use crate::city::types::{BlockSink, CityFloor, CityPlan, CoastFrame, ColumnCtx, ColumnWriter, Dir, Natural, Rot};
use crate::terrain::fmath::Portable;
use crate::terrain::geography::{MAX_Y, MIN_Y, SEA_LEVEL};

use super::maritime;

// ---------------------------------------------------------------------------
// Palette (shared with `maritime`)
// ---------------------------------------------------------------------------

macro_rules! palette {
    ($($name:ident = $s:literal,)*) => {
        /// Every block string the coast and the maritime district write. Rotatable
        /// ones are authored in the local frame and turned by the coast's rotation.
        pub const BLOCKS: &[&str] = &[$($s,)*];

        /// A [`BLOCKS`] entry, by name.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(usize)]
        pub enum B { $($name,)* }
    };
}

palette! {
    AIR = "minecraft:air",
    STONE = "minecraft:stone",
    STONE_BRICKS = "minecraft:stone_bricks",
    STONE_BRICK_SLAB = "minecraft:stone_brick_slab[type=bottom]",
    SMOOTH_STONE = "minecraft:smooth_stone",
    POLISHED_ANDESITE = "minecraft:polished_andesite",
    POLISHED_DEEPSLATE = "minecraft:polished_deepslate",
    BRICKS = "minecraft:bricks",
    IRON_BLOCK = "minecraft:iron_block",
    IRON_BARS = "minecraft:iron_bars",
    IRON_GRATE = "minecraft:iron_bars[east=true,north=true,south=true,west=true]",
    SEA_LANTERN = "minecraft:sea_lantern",
    REDSTONE_LAMP = "minecraft:redstone_lamp",
    GLASS_GRAY = "minecraft:light_gray_stained_glass",
    GLASS_BLUE = "minecraft:light_blue_stained_glass",
    WHITE_CONCRETE = "minecraft:white_concrete",
    LIGHT_GRAY_CONCRETE = "minecraft:light_gray_concrete",
    GRAY_CONCRETE = "minecraft:gray_concrete",
    BLACK_CONCRETE = "minecraft:black_concrete",
    RED_CONCRETE = "minecraft:red_concrete",
    ORANGE_CONCRETE = "minecraft:orange_concrete",
    YELLOW_CONCRETE = "minecraft:yellow_concrete",
    LIME_CONCRETE = "minecraft:lime_concrete",
    BLUE_CONCRETE = "minecraft:blue_concrete",
    BROWN_TERRACOTTA = "minecraft:brown_terracotta",
    ORANGE_TERRACOTTA = "minecraft:orange_terracotta",
    WHITE_WOOL = "minecraft:white_wool",
    RED_WOOL = "minecraft:red_wool",
    GREEN_WOOL = "minecraft:green_wool",
    BLUE_WOOL = "minecraft:blue_wool",
    SPRUCE_PLANKS = "minecraft:spruce_planks",
    SPRUCE_SLAB = "minecraft:spruce_slab[type=bottom]",
    STRIPPED_SPRUCE_LOG = "minecraft:stripped_spruce_log[axis=y]",
    DARK_OAK_PLANKS = "minecraft:dark_oak_planks",
    DARK_OAK_SLAB = "minecraft:dark_oak_slab[type=bottom]",
    DARK_OAK_FENCE = "minecraft:dark_oak_fence",
    STRIPPED_DARK_OAK_LOG = "minecraft:stripped_dark_oak_log[axis=y]",
    OAK_FENCE = "minecraft:oak_fence",
}

fn table() -> &'static [Option<Blk>] {
    static T: OnceLock<Vec<Option<Blk>>> = OnceLock::new();
    T.get_or_init(|| BLOCKS.iter().map(|s| blocks::id(s)).collect())
}

/// One world column being written, addressed by absolute Y.
pub struct Col<'a> {
    pub x: i32,
    pub z: i32,
    pub rot: Rot,
    pub sink: &'a mut dyn BlockSink,
}

impl Col<'_> {
    pub fn put(&mut self, y: i32, b: B) {
        match table()[b as usize] {
            Some(k) => self.sink.put([self.x, y, self.z], k.rotated(self.rot)),
            None => self.sink.unlisted(BLOCKS[b as usize]),
        }
    }

    /// `b` over `y0..=y1` (either order).
    pub fn run(&mut self, y0: i32, y1: i32, b: B) {
        for y in y0.min(y1)..=y0.max(y1) {
            self.put(y, b);
        }
    }
}

// ---------------------------------------------------------------------------
// Geometry (local frame)
// ---------------------------------------------------------------------------

/// Java's `Math.round` (half up).
#[inline]
pub(super) fn jround(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// The natural shore kept east of the marina.
pub(super) fn preserves_bank(lx: i32, lz: i32) -> bool {
    let edge = 260 + jround(11.0 * ((lz as f64 + 91.0) / 23.0).psin());
    lx >= edge && lz >= -104
}

/// The terminal's quay.
pub(super) fn terminal(lx: i32, lz: i32) -> bool {
    (-370..=105).contains(&lx) && (-330..=25).contains(&lz)
}

fn marina_apron(lx: i32, lz: i32) -> bool {
    (125..=360).contains(&lx) && (-125..=35).contains(&lz)
}

fn feeder(lx: i32, lz: i32) -> bool {
    (92..=104).contains(&lx) && (-350..-330).contains(&lz)
}

/// What the reservation does with the ground of one column.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    /// Natural land or water, left alone.
    Natural,
    /// Made ground at `grade` (the top surface block).
    Quay { grade: i32, feeder: bool, terminal: bool },
    /// A deck at `grade` over the natural floor; `pile` columns carry a support.
    Pier { grade: i32, pile: bool },
}

fn ground(c: &CoastFrame, lx: i32, lz: i32, natural: Natural) -> Ground {
    let quay = c.quay_y;
    let shore = preserves_bank(lx, lz) || lx >= 247 && lz >= -104 && natural.wet();
    let walk = maritime::walkway(lx, lz);
    let term = terminal(lx, lz);
    let apron = marina_apron(lx, lz);
    let feed = feeder(lx, lz);
    if !(term || apron && !shore || walk || feed) {
        return Ground::Natural;
    }
    if feed {
        let t = (-330 - lz) as f64 / 20.0;
        let land = (SEA_LEVEL + 1).max(natural.ground) as f64;
        let grade = jround(quay as f64 + (land - quay as f64) * t);
        return Ground::Quay { grade, feeder: true, terminal: false };
    }
    if walk && !term && (!apron || shore) {
        return Ground::Pier { grade: quay, pile: (lx + lz).rem_euclid(12) == 0 };
    }
    Ground::Quay { grade: quay, feeder: false, terminal: term }
}

// ---------------------------------------------------------------------------
// Plan-core hooks
// ---------------------------------------------------------------------------

/// Whether column (x, z) lies in the coastal reservation (false for inland cities).
pub fn in_footprint(plan: &CityPlan, x: i32, z: i32) -> bool {
    plan.coast.is_some_and(|c| {
        let (lx, lz) = c.frame.to_local(x, z);
        c.local.contains(lx, lz)
    })
}

/// The density reshape of a reservation column (spec §8.2), `None` outside it.
/// Inside it there is always an answer: quays are solid up to their surface
/// (`y = grade + 1`, water dropped); piers keep the water and the natural floor
/// (cut to the deck where the land stands higher); every other column keeps its
/// natural ground and water (`weight` 0), so the core fill never closes the harbour.
// Plan-core hook: called by agent 1's reshape / freight mission once wired.
#[allow(dead_code)]
pub fn floor(plan: &CityPlan, x: i32, z: i32, natural: Natural) -> Option<CityFloor> {
    let c = plan.coast?;
    let (lx, lz) = c.frame.to_local(x, z);
    if !c.local.contains(lx, lz) {
        return None;
    }
    Some(match ground(&c, lx, lz, natural) {
        Ground::Quay { grade, .. } => CityFloor::solid((grade + 1) as f64),
        Ground::Pier { grade, .. } => {
            CityFloor { keep_water: true, ..CityFloor::solid((natural.ground.min(grade) + 1) as f64) }
        }
        Ground::Natural => CityFloor { weight: 0.0, keep_water: true, ..CityFloor::solid((natural.ground + 1) as f64) },
    })
}

/// The freight-mission recovery bay (spec §4.17): world positions (feet Y) and the
/// seaward facing.
// Plan-core hook: called by agent 1's reshape / freight mission once wired.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryQuay {
    pub bay: [i32; 3],
    pub obstruction: [i32; 3],
    pub raider: [i32; 3],
    pub facing: Dir,
}

/// The recovery bay of a coastal city, `None` inland.
// Plan-core hook: called by agent 1's reshape / freight mission once wired.
#[allow(dead_code)]
pub fn recovery_quay(plan: &CityPlan) -> Option<RecoveryQuay> {
    let c = plan.coast?;
    let y = c.quay_y + 1;
    let at = |lx: i32, lz: i32| {
        let (x, z) = c.frame.to_world(lx, lz);
        [x, y, z]
    };
    Some(RecoveryQuay {
        bay: at(-195, -140),
        obstruction: at(-195, -127),
        raider: at(-202, -140),
        facing: c.frame.facing(Dir::South),
    })
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

/// The `COAST` owner: the whole reservation.
pub struct Coast;

impl ColumnWriter for Coast {
    fn name(&self) -> &'static str {
        "coast"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        in_footprint(plan, x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(c) = plan.coast else { return };
        let (lx, lz) = c.frame.to_local(ctx.x, ctx.z);
        let natural = ctx.natural;
        let mut col = Col { x: ctx.x, z: ctx.z, rot: c.frame.rot, sink };
        let g = ground(&c, lx, lz, natural);
        grade(&mut col, g, lx, lz, natural);
        let developed = !matches!(g, Ground::Natural);
        let feeder = matches!(g, Ground::Quay { feeder: true, .. });
        maritime::write(&mut col, plan.layout_seed, c.quay_y, lx, lz, natural, developed && !feeder);
        outfall(&mut col, lx, lz);
    }
}

/// Fill, clearance and surface of a developed column.
fn grade(col: &mut Col, g: Ground, lx: i32, lz: i32, natural: Natural) {
    let (grade, support, head, surface) = match g {
        Ground::Natural => return,
        Ground::Quay { grade, feeder, terminal } => {
            let surface = if feeder {
                B::GRAY_CONCRETE
            } else if terminal {
                if lx.rem_euclid(24) == 0 || lz.rem_euclid(24) == 0 { B::LIGHT_GRAY_CONCRETE } else { B::SMOOTH_STONE }
            } else {
                B::STONE_BRICKS
            };
            let head = if feeder { (natural.ground + 2).max(grade + 5) } else { (natural.ground + 28).max(grade + 48) };
            (grade, natural.ground.min(grade - 3), head, surface)
        }
        Ground::Pier { grade, pile } => {
            let support = if pile { natural.ground.min(grade - 3) } else { grade };
            (grade, support, (natural.ground + 2).max(grade + 5), B::STONE_BRICKS)
        }
    };
    for y in support.max(MIN_Y)..grade {
        col.put(y, if y >= grade - 3 { B::STONE_BRICKS } else { B::STONE });
    }
    col.run(grade + 1, head.min(MAX_Y - 1), B::AIR);
    col.put(grade, surface);
}

/// The sewer mouths along the quay edge (spec §1.5): an iron grate at sea level under
/// a stone-brick lintel.
fn outfall(col: &mut Col, lx: i32, lz: i32) {
    if (24..=28).contains(&lz) && (-350..=80).contains(&lx) && (lx + 350).rem_euclid(64) <= 4 {
        col.put(SEA_LEVEL, B::IRON_GRATE);
        col.put(SEA_LEVEL + 1, B::STONE_BRICKS);
    }
}
