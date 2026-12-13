//! The modular building writer (spec §4.3, §4.20; Java `planBuildingColumn`).
//!
//! A building lot's spec comes from `CityPlan::lot_plan` (`LotSpec::Building`).
//! [`Bld`] derives everything else from it with plain arithmetic (footprint
//! shape per massing, door, stair core, palette, floor uses, bank and food-shop
//! overrides), so each column is a pure function of the spec and its position: no
//! per-building cache is needed, and a building split across chunks lines up.
//! The only cache is the per-room furniture layout (`room_kinds::pieces`).
//!
//! Per footprint column, bottom to top: foundation (a 4-block slab, perimeter piers
//! down to the natural ground) or the service basement, the ground slab, every
//! storey (stair core and atrium, bank and food-shop overrides, recesses and
//! passages, then interior rooms or the facade), the roof with its parapet, and the
//! rooftop. Columns of the lot outside the footprint (side passages, the plot left
//! around a subway entrance) are paved.

use super::bkeys::{blk, emit, k, Put, Site};
use super::rooms::{self, Finish, Shell, Use, FH};
use super::{apartments, bank, facade, food, rooftop, stairwell};
use crate::city::blocks::Blk;
use crate::city::hash::mix64;
use crate::city::types::{
    Axis, BlockSink, BuildingSpec, CityPlan, Civic, ColumnCtx, ColumnWriter, Dir, District, GroundUse, LotKey, LotSpec,
    LotUse, Massing, Palette, Plot,
};

// ---------------------------------------------------------------------------
// Palettes (spec §4.2)
// ---------------------------------------------------------------------------

const SKYLINE_WALL: &[&str] = &[
    "minecraft:gray_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:white_concrete",
    "minecraft:gray_terracotta",
    "minecraft:polished_andesite",
    "minecraft:quartz_block",
    "minecraft:deepslate_bricks",
];
const SKYLINE_GLASS: &[&str] = &[
    "minecraft:light_blue_stained_glass",
    "minecraft:cyan_stained_glass",
    "minecraft:blue_stained_glass",
    "minecraft:gray_stained_glass",
    "minecraft:tinted_glass",
];
const SKYLINE_FRAME: &[&str] =
    &["minecraft:polished_deepslate", "minecraft:smooth_stone", "minecraft:polished_andesite", "minecraft:quartz_block", "minecraft:deepslate_tiles"];
const SKYLINE_ACCENT: &[&str] = &["minecraft:iron_block", "minecraft:cut_copper", "minecraft:polished_andesite", "minecraft:quartz_block"];
const DOWNTOWN_WALL: &[&str] = &[
    "minecraft:light_gray_concrete",
    "minecraft:white_terracotta",
    "minecraft:calcite",
    "minecraft:stone_bricks",
    "minecraft:bricks",
    "minecraft:light_gray_terracotta",
];
const DOWNTOWN_GLASS: &[&str] = &["minecraft:light_blue_stained_glass", "minecraft:cyan_stained_glass", "minecraft:gray_stained_glass"];
const DOWNTOWN_FRAME: &[&str] = &["minecraft:polished_deepslate", "minecraft:polished_andesite", "minecraft:smooth_stone", "minecraft:stone_bricks"];
const DOWNTOWN_ACCENT: &[&str] = &["minecraft:stone_bricks", "minecraft:smooth_sandstone", "minecraft:tuff_bricks", "minecraft:cut_copper"];
const MIXED_WALL: &[&str] = &[
    "minecraft:white_concrete",
    "minecraft:smooth_sandstone",
    "minecraft:bricks",
    "minecraft:calcite",
    "minecraft:white_terracotta",
    "minecraft:tuff_bricks",
];
const MIXED_GLASS: &[&str] = &["minecraft:cyan_stained_glass", "minecraft:light_blue_stained_glass", "minecraft:blue_stained_glass"];
const MIXED_FRAME: &[&str] = &["minecraft:smooth_stone", "minecraft:quartz_block", "minecraft:stone_bricks", "minecraft:polished_andesite"];
const MIXED_ACCENT: &[&str] = &["minecraft:bricks", "minecraft:smooth_quartz", "minecraft:polished_tuff", "minecraft:cut_sandstone"];
const RESIDENTIAL_WALL: &[&str] = &[
    "minecraft:bricks",
    "minecraft:mud_bricks",
    "minecraft:white_terracotta",
    "minecraft:yellow_terracotta",
    "minecraft:light_gray_terracotta",
    "minecraft:smooth_sandstone",
];
const RESIDENTIAL_GLASS: &[&str] = &["minecraft:black_stained_glass", "minecraft:gray_stained_glass", "minecraft:light_blue_stained_glass"];
const RESIDENTIAL_FRAME: &[&str] = &["minecraft:stone_bricks", "minecraft:polished_andesite", "minecraft:smooth_sandstone", "minecraft:quartz_block"];
const RESIDENTIAL_ACCENT: &[&str] = &["minecraft:smooth_sandstone", "minecraft:mud_bricks", "minecraft:stone_bricks", "minecraft:dark_oak_planks"];
const INDUSTRIAL_WALL: &[&str] = &[
    "minecraft:gray_concrete",
    "minecraft:stone_bricks",
    "minecraft:tuff_bricks",
    "minecraft:gray_terracotta",
    "minecraft:deepslate_bricks",
];
const INDUSTRIAL_GLASS: &[&str] = &["minecraft:tinted_glass", "minecraft:gray_stained_glass", "minecraft:black_stained_glass"];
const INDUSTRIAL_FRAME: &[&str] = &["minecraft:polished_deepslate", "minecraft:polished_andesite", "minecraft:deepslate_tiles"];
const INDUSTRIAL_ACCENT: &[&str] = &["minecraft:cut_copper", "minecraft:tuff_bricks", "minecraft:deepslate_tiles", "minecraft:iron_block"];
const WATERFRONT_WALL: &[&str] = &[
    "minecraft:white_concrete",
    "minecraft:smooth_quartz",
    "minecraft:calcite",
    "minecraft:light_gray_concrete",
    "minecraft:smooth_sandstone",
];
const WATERFRONT_GLASS: &[&str] = &["minecraft:blue_stained_glass", "minecraft:light_blue_stained_glass", "minecraft:cyan_stained_glass"];
const WATERFRONT_FRAME: &[&str] = &["minecraft:quartz_block", "minecraft:smooth_stone", "minecraft:polished_andesite"];
const WATERFRONT_ACCENT: &[&str] = &["minecraft:cut_sandstone", "minecraft:smooth_quartz", "minecraft:polished_andesite", "minecraft:prismarine_bricks"];

/// A district's palette for building hash `h` (spec §4.2: shifts wall 8, glass 15,
/// frame 22, accent 36), or a civic type's fixed one (accent = frame). The plan
/// core may call this to fill `BuildingSpec::palette`; the writer always uses it.
pub fn palette(district: District, civic: Option<Civic>, h: u64) -> Palette {
    if let Some(c) = civic {
        let (wall, glass, frame) = match c {
            Civic::Fire => ("minecraft:red_concrete", "minecraft:light_blue_stained_glass", "minecraft:polished_deepslate"),
            Civic::Police => ("minecraft:white_concrete", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Hospital => ("minecraft:white_concrete", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Library => ("minecraft:bricks", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Courthouse => ("minecraft:quartz_block", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Museum => ("minecraft:calcite", "minecraft:tinted_glass", "minecraft:stone_bricks"),
        };
        return Palette { wall, glass, frame, accent: frame };
    }
    let (w, g, f, a) = match district {
        District::Skyline => (SKYLINE_WALL, SKYLINE_GLASS, SKYLINE_FRAME, SKYLINE_ACCENT),
        District::Downtown | District::Civic | District::Park => (DOWNTOWN_WALL, DOWNTOWN_GLASS, DOWNTOWN_FRAME, DOWNTOWN_ACCENT),
        District::MixedUse => (MIXED_WALL, MIXED_GLASS, MIXED_FRAME, MIXED_ACCENT),
        District::Residential => (RESIDENTIAL_WALL, RESIDENTIAL_GLASS, RESIDENTIAL_FRAME, RESIDENTIAL_ACCENT),
        District::Industrial => (INDUSTRIAL_WALL, INDUSTRIAL_GLASS, INDUSTRIAL_FRAME, INDUSTRIAL_ACCENT),
        District::Waterfront => (WATERFRONT_WALL, WATERFRONT_GLASS, WATERFRONT_FRAME, WATERFRONT_ACCENT),
    };
    let pick = |shift: u32, list: &[&'static str]| list[((h >> shift) % list.len() as u64) as usize];
    Palette { wall: pick(8, w), glass: pick(15, g), frame: pick(22, f), accent: pick(36, a) }
}

/// A palette's resolved handles.
#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub wall: Blk,
    pub glass: Blk,
    pub frame: Blk,
    pub accent: Blk,
}

// ---------------------------------------------------------------------------
// The derived building
// ---------------------------------------------------------------------------

/// The grocery's index in `GroundUse::FoodShop` (0-4 are pizza, ramen, tacos, bbq, bakery; spec §4.12).
pub const GROCERY: u8 = 5;

/// Everything a column needs about its building, derived from the spec.
pub struct Bld<'a> {
    pub s: &'a BuildingSpec,
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub cx: i32,
    pub cz: i32,
    pub base: i32,
    pub h: i32,
    pub stair_z: i32,
    pub pal: Pal,
    pub ground: GroundUse,
    /// The per-building street-detail roll (spec §4.18 `selection`, 0..12).
    pub selection: i32,
    pub detail_seed: u64,
}

impl<'a> Bld<'a> {
    pub fn new(plan: &CityPlan, s: &'a BuildingSpec) -> Self {
        let p = &s.plot;
        let (cx, cz) = p.centre();
        let courtyard = matches!(s.massing, Massing::CourtyardU | Massing::CourtyardL);
        let stair_z = if courtyard {
            if matches!(s.door, Dir::South | Dir::West) { p.min_z + 4 } else { p.max_z - 4 }
        } else {
            cz
        };
        let pl = palette(s.district, s.civic, s.hash);
        let pal = Pal { wall: blk(pl.wall), glass: blk(pl.glass), frame: blk(pl.frame), accent: blk(pl.accent) };
        let detail_seed = mix64(s.hash ^ 0x5354_5245_4554_4454);
        let mut b = Bld {
            s,
            min_x: p.min_x,
            max_x: p.max_x,
            min_z: p.min_z,
            max_z: p.max_z,
            cx,
            cz,
            base: s.base_y,
            h: s.height.max(2 * FH),
            stair_z,
            pal,
            ground: GroundUse::Standard,
            selection: ((detail_seed >> 27) % 12) as i32,
            detail_seed,
        };
        b.ground = if s.ground != GroundUse::Standard { s.ground } else { b.choose_ground(plan.in_core(cx, cz)) };
        b
    }

    pub fn district(&self) -> District {
        self.s.district
    }

    pub fn civic(&self) -> Option<Civic> {
        self.s.civic
    }

    pub fn massing(&self) -> Massing {
        self.s.massing
    }

    pub fn hash(&self) -> u64 {
        self.s.hash
    }

    pub fn top(&self) -> i32 {
        self.base + self.h
    }

    pub fn floors(&self) -> i32 {
        self.h / FH
    }

    pub fn site(&self, role: &'static str) -> Site {
        Site { role, district: self.s.district }
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }

    pub fn courtyard(&self) -> bool {
        matches!(self.s.massing, Massing::CourtyardU | Massing::CourtyardL)
    }

    /// Whether the footprint column is built at all (chamfer cuts and courtyards aren't).
    pub fn built(&self, x: i32, z: i32) -> bool {
        if !self.contains(x, z) {
            return false;
        }
        match self.s.massing {
            Massing::ChamferedTower => {
                let from_x = (x - self.min_x).min(self.max_x - x);
                let from_z = (z - self.min_z).min(self.max_z - z);
                from_x + from_z >= 6
            }
            Massing::CourtyardU | Massing::CourtyardL => {
                if x > self.cx && x <= self.cx + 10 && z >= self.cz - 7 && z < self.cz {
                    return true; // the stair annex
                }
                let band = 8;
                let (w, e) = (x <= self.min_x + band, x >= self.max_x - band);
                let (n, s) = (z <= self.min_z + band, z >= self.max_z - band);
                if self.s.massing == Massing::CourtyardL {
                    match self.s.door {
                        Dir::South => n || w,
                        Dir::East => w || s,
                        Dir::North => s || e,
                        Dir::West => e || n,
                    }
                } else {
                    match self.s.door {
                        Dir::South => n || w || e,
                        Dir::East => w || n || s,
                        Dir::North => s || w || e,
                        Dir::West => e || n || s,
                    }
                }
            }
            _ => true,
        }
    }

    /// `s(k)` of spec §4.2: `max(2, floor(H*k/5))*5`, with `k` in percent.
    fn scaled(&self, pct: i32) -> i32 {
        ((self.h * pct) / (FH * 100)).max(2) * FH
    }

    /// The column's height above the base (0 where nothing is built).
    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        if !self.built(x, z) {
            return 0;
        }
        let e = (x - self.min_x).min(self.max_x - x).min(z - self.min_z).min(self.max_z - z);
        let r = match self.s.massing {
            Massing::Stepped => match e {
                0..=3 => self.scaled(58),
                4..=7 => self.scaled(78),
                _ => self.h,
            },
            Massing::PodiumTower => if e < 6 { self.scaled(34) } else { self.h },
            Massing::TerracedTower => match e {
                0..=2 => self.scaled(42),
                3..=5 => self.scaled(62),
                6..=9 => self.scaled(82),
                _ => self.h,
            },
            Massing::TaperedTower => match e {
                0..=2 => self.scaled(42),
                3..=5 => self.scaled(55),
                6..=8 => self.scaled(68),
                9..=11 => self.scaled(82),
                12..=14 => self.scaled(92),
                _ => self.h,
            },
            _ => self.h,
        };
        r.max(2 * FH).min(self.h)
    }

    /// The lowest of the four neighbours' heights: the column is facade above it.
    pub fn neighbour_min(&self, x: i32, z: i32) -> i32 {
        self.height_at(x - 1, z).min(self.height_at(x + 1, z)).min(self.height_at(x, z - 1)).min(self.height_at(x, z + 1))
    }

    /// Whether cell (x, z) at `rel` is inside the walls (built, below the roof, not facade).
    pub fn interior(&self, x: i32, z: i32, rel: i32) -> bool {
        self.height_at(x, z) > rel && self.neighbour_min(x, z) >= rel
    }

    /// The facade with the entrance.
    pub fn outward(&self) -> Dir {
        self.s.door
    }

    /// The entrance column on the door facade (Java `residentBuildingDoor`).
    pub fn door_point(&self) -> (i32, i32) {
        let x = match self.s.door {
            Dir::East => self.max_x,
            Dir::West => self.min_x,
            _ => self.cx,
        };
        let z = match self.s.door {
            Dir::South => self.max_z,
            Dir::North => self.min_z,
            _ => self.cz,
        };
        (x, z)
    }

    /// Lateral offset of (x, z) along the door facade from the door point (+ to the
    /// east or south), and its depth inward from the door facade.
    pub fn door_frame(&self, x: i32, z: i32) -> (i32, i32) {
        let (dx, dz) = self.door_point();
        match self.s.door {
            Dir::South => (x - dx, dz - z),
            Dir::North => (x - dx, z - dz),
            Dir::East => (z - dz, dx - x),
            Dir::West => (z - dz, x - dx),
        }
    }

    /// The 2-wide, 3-high street entrance (and a courtyard's inner wing door).
    pub fn entrance_column(&self, x: i32, z: i32, inner: bool) -> bool {
        let (lat, depth) = self.door_frame(x, z);
        if !(0..=1).contains(&lat) {
            return false;
        }
        if !inner {
            return depth == 0;
        }
        let (ox, oz) = self.s.door.step();
        !self.built(x + ox, z + oz)
    }

    /// What floor `floor` is used for (spec §4.4 "Use per floor").
    pub fn use_at(&self, floor: i32) -> Use {
        let h = self.s.hash;
        let floors = self.floors();
        if let Some(c) = self.s.civic {
            return match c {
                Civic::Hospital => Use::Hospital,
                Civic::Library => if floor <= 2 { Use::Library } else { Use::Classroom },
                Civic::Museum => Use::Gallery,
                Civic::Police => Use::Police,
                Civic::Fire => Use::FireStation,
                Civic::Courthouse => Use::Courthouse,
            };
        }
        match self.s.district {
            District::Skyline | District::Downtown => {
                if floor >= floors - 2 {
                    Use::Penthouse
                } else if h.wrapping_add(floor as u64) % 7 == 0 {
                    Use::Hotel
                } else if floor > 0 && self.s.district == District::Downtown && ((h >> 9).wrapping_add(floor as u64)) % 11 == 0 {
                    // Spec §8.5: Java never produced LAB floors; one downtown office floor in 11 is a lab.
                    Use::Lab
                } else {
                    Use::Office
                }
            }
            District::MixedUse => {
                if floor <= 1 {
                    if h % 3 == 0 { Use::Restaurant } else { Use::Shop }
                } else if h.wrapping_add(floor as u64) % 2 == 0 {
                    Use::Apartment
                } else {
                    Use::Office
                }
            }
            District::Residential => Use::Apartment,
            District::Industrial => if floor <= 2 { Use::Warehouse } else { Use::Utility },
            District::Waterfront => if floor <= 1 { Use::Restaurant } else { Use::Hotel },
            District::Civic | District::Park => Use::Office,
        }
    }

    /// Wall material and door wood for a floor's use (spec §4.4 "Finish").
    pub fn finish(&self, use_: Use) -> Finish {
        if matches!(use_, Use::Apartment | Use::Hotel | Use::Penthouse) {
            return if self.s.district == District::Residential { Finish::Sandstone } else { Finish::Plaster };
        }
        match self.s.district {
            District::Skyline | District::Downtown | District::Waterfront => Finish::Glass,
            District::MixedUse => Finish::Plaster,
            District::Residential => Finish::Sandstone,
            District::Industrial => Finish::Industrial,
            District::Civic => Finish::Civic,
            District::Park => Finish::Concrete,
        }
    }

    /// The three-storey lobby void (spec §4.3 "Atrium").
    pub fn atrium(&self) -> bool {
        matches!(self.s.district, District::Skyline | District::Downtown | District::Civic)
            && (self.s.hash >> 17) % 3 != 0
            && self.s.massing == Massing::Slab
            && self.h >= 4 * FH
            && self.max_x - self.cx >= 17
            && self.max_z - self.cz >= 13
    }

    /// The service basement (spec §4.3 "Basement").
    pub fn basement(&self) -> bool {
        self.s.district != District::Park
            && !self.courtyard()
            && self.s.massing != Massing::ConstructionSkyscraper
            && self.max_x - self.cx >= 12
            && self.max_z - self.cz >= 10
    }

    /// Bank branch or food shop (spec §4.12), when the plan core left it standard.
    fn choose_ground(&self, in_core: bool) -> GroundUse {
        let s = self.s;
        let (w, d) = (self.max_x - self.min_x, self.max_z - self.min_z);
        if !in_core || s.civic.is_some() || s.massing == Massing::ConstructionSkyscraper || self.courtyard() {
            return GroundUse::Standard;
        }
        if matches!(s.district, District::Downtown | District::MixedUse) && w >= 52 && d >= 52 {
            let sel = mix64(s.hash ^ 0x4241_4E4B_4252_414E);
            if sel % (if s.district == District::Downtown { 17 } else { 29 }) == 0 {
                return GroundUse::Bank;
            }
        }
        if matches!(s.district, District::Downtown | District::MixedUse | District::Waterfront) && w >= 60 && d >= 60 {
            let sel = mix64(s.hash ^ 0x5354_4F52_4546_4F4F);
            let restaurant = |v: u64| GroundUse::FoodShop((v % 5) as u8);
            return match self.use_at(0) {
                Use::Restaurant => restaurant(sel),
                Use::Shop if sel % 3 == 0 => GroundUse::FoodShop(GROCERY),
                Use::Office if s.district == District::Downtown && sel % 7 == 0 => {
                    if (sel >> 8) & 1 == 0 { GroundUse::FoodShop(GROCERY) } else { restaurant(sel >> 9) }
                }
                _ => GroundUse::Standard,
            };
        }
        GroundUse::Standard
    }

    /// Whether lot line `index` on `axis` carries a road.
    pub fn road(plan: &CityPlan, axis: Axis, index: i32) -> bool {
        plan.road_half_width(axis, index).is_some()
    }

    /// Whether the lot side towards `d` faces a road.
    pub fn road_on(plan: &CityPlan, lot: LotKey, d: Dir) -> bool {
        match d {
            Dir::West => Self::road(plan, Axis::X, lot.x),
            Dir::East => Self::road(plan, Axis::X, lot.x + 1),
            Dir::North => Self::road(plan, Axis::Z, lot.z),
            Dir::South => Self::road(plan, Axis::Z, lot.z + 1),
        }
    }
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

/// Ordinary buildings, including civic ones (spec §4.3-4.4, §4.12, §4.20). Claims
/// every lot column the street writers left (the footprint and its side passages).
pub struct BuildingWriter;

impl ColumnWriter for BuildingWriter {
    fn name(&self) -> &'static str {
        "city/write/building"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let key = plan.lot_at(x, z);
        plan.lot(key).use_ == LotUse::Building && matches!(plan.lot_plan(key).spec, LotSpec::Building(_))
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let lp = plan.lot_plan(ctx.lot);
        if let LotSpec::Building(spec) = &lp.spec {
            column(plan, ctx, sink, spec);
        }
    }
}

/// Air over terrain the reshape left above `base` (hill cuts the grade didn't take).
pub fn clear_above(ctx: &ColumnCtx, sink: &mut dyn BlockSink, base: i32) {
    let air = k().air;
    let top = ctx.grade.max(ctx.water_y().unwrap_or(i32::MIN));
    for y in base + 1..=top.min(base + 64) {
        sink.put([ctx.x, y, ctx.z], air);
    }
}

/// Paving for lot columns outside a footprint: side passages and the plot left
/// around a subway entrance.
pub fn pave(ctx: &ColumnCtx, sink: &mut dyn BlockSink, plot: &Plot) {
    let kk = k();
    let y = ctx.grade;
    clear_above(ctx, sink, y);
    let edge = plot.expand(1).contains(ctx.x, ctx.z);
    sink.put([ctx.x, y, ctx.z], if edge { kk.polished_andesite } else { kk.smooth_stone });
    for d in 1..=3 {
        sink.put([ctx.x, y - d, ctx.z], kk.stone);
    }
}

/// Writes one column of a building lot.
pub fn column(plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink, spec: &BuildingSpec) {
    let b = Bld::new(plan, spec);
    let (x, z) = (ctx.x, ctx.z);
    if !b.contains(x, z) {
        pave(ctx, sink, &spec.plot);
        return;
    }
    let kk = k();
    clear_above(ctx, sink, b.base);
    if b.massing() == Massing::ConstructionSkyscraper {
        construction_column(&b, ctx, sink);
        return;
    }
    let ch = b.height_at(x, z);
    if ch == 0 {
        foundation(&b, ctx, sink, false);
        if b.courtyard() {
            apartments::courtyard_column(plan, &b, ctx, sink);
        } else {
            sink.put([x, b.base, z], kk.smooth_stone);
        }
        return;
    }
    let base = b.base;
    let top = base + ch;
    let nmin = b.neighbour_min(x, z);
    let boundary = x == b.min_x || x == b.max_x || z == b.min_z || z == b.max_z;
    let basement = b.basement() && !boundary;
    foundation(&b, ctx, sink, basement);

    // Ground slab: the bank's and food shop's floors override it.
    let bank = b.ground == GroundUse::Bank;
    let shop = match b.ground {
        GroundUse::FoodShop(kind) => food::Column::at(&b, kind, x, z),
        _ => None,
    };
    let mut floor_put: Put = kk.smooth_stone.into();
    if bank {
        if let Some(p) = bank::state(&b, x, z, 0) {
            floor_put = p.into();
        }
    }
    if let Some(c) = &shop {
        if let Some(p) = c.state(0) {
            floor_put = p;
        }
    }
    sink.put([x, base, z], floor_put.b);
    let strip = if b.courtyard() { apartments::strip(plan, &b) } else { None };
    if let Some(p) = apartments::passage(strip.as_ref(), &b, x, z, 0) {
        sink.put([x, base, z], p);
    }
    if let Some(p) = loading_court(&b, x, z, 0) {
        sink.put([x, base, z], p);
    }

    if basement {
        basement_column(&b, x, z, sink);
    }

    let dx = x - b.cx;
    let dz_stair = z - b.stair_z;
    let shell_fn = |ox: i32, oz: i32, rel: i32| b.interior(ox, oz, rel);
    for rel in 1..ch {
        let y = base + rel;
        let floor = rel / FH;
        let within = rel % FH;
        let pos = [x, y, z];
        if bank && rel < FH {
            if let Some(p) = bank::state(&b, x, z, rel) {
                sink.put(pos, p);
                continue;
            }
        }
        if let Some(p) = core_state(&b, dx, dz_stair, x, z, floor, within) {
            sink.put(pos, p);
            continue;
        }
        if let Some(c) = &shop {
            if rel <= 9 {
                if let Some(p) = c.state(rel) {
                    emit(sink, pos, p, b.site("shop"));
                    continue;
                }
            }
        }
        if let Some(p) = apartments::passage(strip.as_ref(), &b, x, z, rel) {
            sink.put(pos, p);
            continue;
        }
        if let Some(p) = loading_court(&b, x, z, rel) {
            sink.put(pos, p);
            continue;
        }
        if nmin >= rel {
            if within == 0 {
                sink.put(pos, kk.smooth_stone);
                continue;
            }
            if let Some(p) = special_ground(&b, x, z, floor, within) {
                emit(sink, pos, p, b.site("hall"));
                continue;
            }
            let use_ = b.use_at(floor);
            let shell = Shell {
                min_x: b.min_x,
                max_x: b.max_x,
                min_z: b.min_z,
                max_z: b.max_z,
                stair_z: b.stair_z,
                seed: b.hash(),
                finish: b.finish(use_),
                interior: &shell_fn,
            };
            if floor == 0 && within == 1 && lobby_runner(&b, x, z) {
                sink.put(pos, kk.lobby_carpet(b.district()));
                continue;
            }
            if let Some(p) = rooms::state(&shell, use_, floor, floor * FH, x, z, within) {
                emit(sink, pos, p, b.site(room_role(use_)));
            }
        } else {
            sink.put(pos, facade::state(&b, x, z, rel));
        }
    }
    // Roof and parapet.
    sink.put([x, top, z], kk.smooth_stone);
    if nmin < ch {
        sink.put([x, top + 1, z], b.pal.frame);
    }
    if ch == b.h {
        rooftop::column(&b, x, z, sink);
    }
    if b.basement() {
        basement_access(&b, x, z, sink);
    }
}

/// What a floor's containers hold, for the loot hook.
fn room_role(use_: Use) -> &'static str {
    match use_ {
        Use::Apartment | Use::Penthouse => "home",
        Use::Hotel => "hotel",
        Use::Shop => "shop",
        Use::Restaurant => "kitchen",
        Use::Warehouse => "warehouse",
        Use::Utility => "utility",
        Use::Police => "police",
        Use::Hospital => "hospital",
        Use::FireStation => "fire_station",
        _ => "office",
    }
}

/// The 4-block foundation slab and perimeter piers (spec §1.5, §4.3), unless the
/// column holds the basement.
fn foundation(b: &Bld, ctx: &ColumnCtx, sink: &mut dyn BlockSink, basement: bool) {
    let kk = k();
    let (x, z) = (ctx.x, ctx.z);
    if !basement {
        for y in b.base - 4..b.base {
            sink.put([x, y, z], kk.stone);
        }
    }
    let boundary = x == b.min_x || x == b.max_x || z == b.min_z || z == b.max_z;
    let pier = boundary && ((x - b.min_x).rem_euclid(6) == 0 || (z - b.min_z).rem_euclid(6) == 0);
    if pier {
        let bottom = (ctx.natural.ground + 1).max(b.base - 48);
        for y in bottom..b.base - 4 {
            sink.put([x, y, z], kk.stone_bricks);
        }
    }
}

/// The stair core and the atrium void, which take precedence over everything else.
fn core_state(b: &Bld, dx: i32, dz_stair: i32, x: i32, z: i32, floor: i32, within: i32) -> Option<Blk> {
    if let Some(s) = stairwell::interior(dx, dz_stair, floor, within, FH) {
        return Some(s);
    }
    if floor > 2 || !b.atrium() {
        return None;
    }
    let kk = k();
    let (ax, az) = (x - b.cx, z - b.cz);
    if !(8..=14).contains(&ax) || !(5..=11).contains(&az) {
        return None;
    }
    let rim = ax == 8 || ax == 14 || az == 5 || az == 11;
    if floor == 0 {
        return (!rim && within == FH - 1).then_some(kk.air);
    }
    if !rim {
        return Some(kk.air);
    }
    match within {
        1 => Some(kk.light_gray_glass),
        2..=4 => Some(kk.air),
        _ => None,
    }
}

/// The ground-floor carpet runner from the door to the centre (spec §4.4).
fn lobby_runner(b: &Bld, x: i32, z: i32) -> bool {
    let (dx, dz) = (x - b.cx, z - b.cz);
    let runner = match b.outward() {
        Dir::South => (dx == 0 || dx == 1) && dz >= 0,
        Dir::East => (dz == 0 || dz == 1) && dx >= 0,
        Dir::North => (dx == 0 || dx == 1) && dz <= 0,
        Dir::West => (dz == 0 || dz == 1) && dx <= 0,
    };
    runner && (dx.abs() <= 1 || dz.abs() <= 1)
}

/// Ground-floor programmes that replace the room plan: the fire station's apparatus
/// hall behind its bay doors (spec §8.5 fix: the bays are real openings onto it).
fn special_ground(b: &Bld, x: i32, z: i32, floor: i32, within: i32) -> Option<Put> {
    if floor != 0 || b.civic() != Some(Civic::Fire) {
        return None;
    }
    let (lat, depth) = b.door_frame(x, z);
    if lat.abs() > 11 || !(1..=12).contains(&depth) {
        return None;
    }
    let kk = k();
    let bay = (lat + 11).rem_euclid(7);
    if within == FH - 1 {
        return Some(if bay == 2 && depth % 4 == 2 { kk.light(b.outward()) } else { kk.air }.into());
    }
    // Two engines parked in the outer bays, nose to the doors.
    let engine = (lat <= -7 || lat >= 3 && lat <= 7) && bay >= 1 && bay <= 3 && (2..=9).contains(&depth);
    if !engine {
        // The hall stays open from the bay doors back: yellow safety lines between bays.
        return Some(if within == 1 && bay >= 5 { kk.yellow_carpet } else { kk.air }.into());
    }
    let wheel = (bay == 1 || bay == 3) && (depth == 3 || depth == 8);
    Some(
        match within {
            1 => {
                if wheel { kk.black_concrete } else { kk.red_concrete }
            }
            2 => {
                if depth == 2 { kk.light_blue_glass } else { kk.red_concrete }
            }
            3 => {
                if depth <= 3 { kk.red_concrete } else if bay == 2 { kk.iron_bars_ns } else { kk.white_concrete }
            }
            _ => kk.air,
        }
        .into(),
    )
}

/// The industrial loading court (spec §4.18): a 15x14 first-storey recess, offset 16
/// along the front, with a striped concrete floor and pallets.
fn loading_court(b: &Bld, x: i32, z: i32, rel: i32) -> Option<Blk> {
    if b.district() != District::Industrial || b.selection < 7 || rel >= FH || b.courtyard() {
        return None;
    }
    let (lat, depth) = b.door_frame(x, z);
    let off = lat - 16;
    if off.abs() > 7 || depth > 13 || depth < 0 {
        return None;
    }
    let half = (b.max_x - b.min_x).min(b.max_z - b.min_z) / 2;
    if 16 + 7 > half - 2 {
        return None;
    }
    let kk = k();
    // The recess walls: sides and back, with a roller-door opening at the back.
    if rel > 0 && (off.abs() == 7 || depth == 13) {
        if depth == 13 && off.abs() <= 2 && rel <= 3 {
            return Some(kk.air);
        }
        return Some(if rel == 4 { b.pal.frame } else { b.pal.wall });
    }
    let pallet = (off == -5 || off == 5) && (3..=9).contains(&depth) && depth % 3 == 0;
    Some(match rel {
        0 => {
            if (off == -2 || off == 2) && depth <= 10 { kk.yellow_concrete } else { kk.gray_concrete }
        }
        1 if pallet => kk.stripped_spruce_wood,
        2 if pallet && (depth + off) % 2 == 0 => kk.oak_planks,
        4 if off == 0 && depth % 4 == 2 => kk.light(b.outward()),
        _ => kk.air,
    })
}

/// The service basement: deepslate floor, racks on a 7-grid, hanging lanterns.
fn basement_column(b: &Bld, x: i32, z: i32, sink: &mut dyn BlockSink) {
    let kk = k();
    for y in b.base - 3..b.base {
        sink.put([x, y, z], kk.air);
    }
    sink.put([x, b.base - 4, z], kk.deepslate_tiles);
    let (gx, gz) = ((x - b.min_x).rem_euclid(7), (z - b.min_z).rem_euclid(7));
    if gx == 3 && gz == 3 {
        let p = if (x + z) & 1 == 0 { kk.copper_block.into() } else { kk.furnace(Dir::North) };
        emit(sink, [x, b.base - 3, z], p, b.site("basement"));
    } else if gx == 0 && gz == 0 {
        sink.put([x, b.base - 1, z], kk.lantern_hang);
    }
}

/// The basement's straight service stair at dx 8..9, dz 3..8, with fence rails.
fn basement_access(b: &Bld, x: i32, z: i32, sink: &mut dyn BlockSink) {
    let (dx, dz) = (x - b.cx, z - b.cz);
    if !(7..=10).contains(&dx) || !(3..=8).contains(&dz) {
        return;
    }
    let kk = k();
    if dx == 7 || dx == 10 {
        if dz == 5 || dz == 6 {
            sink.put([x, b.base + 1, z], kk.dark_oak_fence);
        }
        return;
    }
    let step = dz - 3;
    for rise in 1..=7 {
        let mut s = stairwell::straight_flight(step, rise, 4, Dir::South);
        if dz == 3 && rise <= 3 || dz == 8 && rise >= 5 {
            s = Some(kk.air);
        }
        if let Some(s) = s {
            sink.put([x, b.base - 4 + rise, z], s);
        }
    }
}

// ---------------------------------------------------------------------------
// The construction skyscraper (spec §4.3)
// ---------------------------------------------------------------------------

fn construction_column(b: &Bld, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
    let kk = k();
    let (x, z) = (ctx.x, ctx.z);
    let base = b.base;
    let boundary = x == b.min_x || x == b.max_x || z == b.min_z || z == b.max_z;
    // Foundation with piers on the 7-grid.
    for y in base - 4..base {
        sink.put([x, y, z], kk.stone);
    }
    if (x - b.min_x).rem_euclid(7) == 0 && (z - b.min_z).rem_euclid(7) == 0 {
        for y in (ctx.natural.ground + 1).max(base - 48)..base - 4 {
            sink.put([x, y, z], kk.stone_bricks);
        }
    }
    sink.put([x, base, z], kk.smooth_stone);

    let complete = ((b.h * 72) / 100 / FH) * FH;
    let (core_x, core_z) = (x - b.cx, z - b.stair_z);
    let in_core = stairwell::contains(core_x, core_z) || stairwell::approach(core_x, core_z);
    for rise in 1..=b.h {
        let y = base + rise;
        let within = rise % FH;
        if rise <= complete {
            if rise <= 3 && b.entrance_column(x, z, false) {
                continue;
            }
            if let Some(s) = stairwell::interior(core_x, core_z, rise / FH, within, FH) {
                sink.put([x, y, z], s);
                continue;
            }
            let floor_level = within == 0;
            if !boundary && !floor_level {
                if within == 1 && !clear_route(b, x, z) {
                    let (aisle, bay) = ((x - b.min_x).rem_euclid(12), (z - b.min_z).rem_euclid(12));
                    if (3..=5).contains(&aisle) && (3..=4).contains(&bay) {
                        sink.put([x, y, z], if bay == 3 { kk.stripped_spruce_log } else { kk.packed_mud });
                    }
                }
                if within == FH - 1 && (x - b.min_x).rem_euclid(8) == 4 && (z - b.min_z).rem_euclid(8) == 4 {
                    sink.put([x, y, z], kk.lantern_hang);
                }
                continue;
            }
            let pier = boundary && ((x - b.min_x).rem_euclid(7) == 0 || (z - b.min_z).rem_euclid(7) == 0);
            let window = boundary && (2..=3).contains(&within) && !pier;
            let block = if window {
                b.pal.glass
            } else if pier || floor_level {
                if floor_level && !boundary { kk.smooth_stone } else { b.pal.frame }
            } else {
                b.pal.wall
            };
            sink.put([x, y, z], block);
            continue;
        }
        if in_core && rise <= complete + 2 {
            if rise == complete + 1 && stairwell::open_deck_rail(core_x, core_z) {
                sink.put([x, y, z], kk.dark_oak_fence);
            }
            continue;
        }
        let grid_x = x == b.min_x || x == b.max_x || (x - b.min_x).rem_euclid(7) == 0;
        let grid_z = z == b.min_z || z == b.max_z || (z - b.min_z).rem_euclid(7) == 0;
        let girder = within == 0 && (x * 11 + z * 17 + rise + b.hash() as i32).rem_euclid(7) != 0;
        if grid_x && grid_z || girder {
            sink.put([x, y, z], kk.red_concrete);
        } else if boundary && (rise + x + z).rem_euclid(4) == 0 {
            sink.put([x, y, z], kk.iron_bars);
        }
    }
    // Pallets, girders and concrete bags on the highest complete deck.
    if !in_core && (x * 5 + z * 13 + b.hash() as i32).rem_euclid(47) == 0 {
        sink.put([x, base + complete + 1, z], if x & 1 == 0 { kk.bricks } else { kk.iron_block });
    }
    if (x == b.min_x + 1 || x == b.max_x - 1) && (z - b.min_z).rem_euclid(5) == 0 {
        for rise in complete - 10..=b.h {
            sink.put([x, base + rise, z], kk.scaffolding);
        }
    }
    crane(b, x, z, sink);
}

/// Keeps the construction floors' entrance-to-core route free of staging.
fn clear_route(b: &Bld, x: i32, z: i32) -> bool {
    let (dx, dz) = (x - b.cx, z - b.cz);
    dx.abs() <= 1 || dz.abs() <= 1 || (z - b.stair_z).abs() <= 4 && dx.abs() <= 7
}

/// The tower crane: a 2x2 mast to top+22, a boom across the lot, a cable with a hook
/// and a counterweight kept inside the lot (spec §8.5 fix).
fn crane(b: &Bld, x: i32, z: i32, sink: &mut dyn BlockSink) {
    let kk = k();
    let (crane_x, crane_z) = (b.min_x + 5, b.min_z + 5);
    let mast_top = b.base + b.h + 22;
    let on_mast = (x == crane_x || x == crane_x + 1) && (z == crane_z || z == crane_z + 1);
    if on_mast {
        for y in b.base + 1..=mast_top {
            sink.put([x, y, z], if (y - b.base).rem_euclid(6) == 0 { kk.black_concrete } else { kk.yellow_concrete });
        }
    }
    let on_boom_row = z >= crane_z && z <= crane_z + 1;
    if on_boom_row && x >= b.min_x + 1 && x <= b.max_x - 1 {
        sink.put([x, mast_top, z], kk.yellow_concrete);
        if (x - crane_x).rem_euclid(4) == 0 {
            sink.put([x, mast_top - 1, z], kk.yellow_concrete);
        }
    }
    if x == b.max_x - 2 && z == crane_z {
        for y in mast_top - 18..mast_top {
            sink.put([x, y, z], kk.iron_bars);
        }
        sink.put([x, mast_top - 19, z], kk.iron_block);
    }
    // Counterweight on the short arm, between the lot edge and the mast.
    if on_boom_row && x >= b.min_x + 1 && x <= crane_x - 1 {
        sink.put([x, mast_top - 1, z], kk.black_concrete);
        sink.put([x, mast_top - 2, z], kk.black_concrete);
    }
}
