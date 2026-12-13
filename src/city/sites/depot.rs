//! The freight depot (spec §4.13) and its road-repair strip, plus the small kit the
//! other street-facing service sites share (works yard, rescue lots).
//!
//! The depot is drawn in its own frame: `depth` runs inward from the road edge point,
//! `side` clockwise from it (`DepotSite::at`). Every column is a pure function of
//! (depth, side, rise), as in Java's `MetropolitanDepotWarehouse`, so a chunk needs no
//! neighbour state. The lot outside the footprint stays graded plain ground.
//!
//! Gameplay hooks (later passes): [`points`] gives the terminal, pickup, survey and
//! drone-launch positions. The terminal's block entity carries its city key
//! (`city` = region cell, `city_x`/`city_z` = the centre), so a terminal knows its city
//! without a search. Its behaviour (deliveries, missions, economy) is a stub.

use mod_api::{Compound, Tag};

use crate::city::types::{CityPlan, ColumnCtx, ColumnWriter, DepotSite, Dir, LotKey, LotUse, Rot, Service, BlockSink};
use crate::terrain::blocks::city::{furniture, furniture_cells, DEPOT_TERMINAL, FURNITURE_STORAGE};

// ---------------------------------------------------------------------------
// The shared kit
// ---------------------------------------------------------------------------

/// Local (depth, side) of world column (x, z) in a street-facing site frame.
pub fn local(site: &DepotSite, x: i32, z: i32) -> (i32, i32) {
    let (ix, iz) = site.inward.step();
    let (cx, cz) = site.inward.rotate(Rot::R90).step();
    let (dx, dz) = (x - site.road.0, z - site.road.1);
    (dx * ix + dz * iz, dx * cx + dz * cz)
}

/// The depot frame moved along the depot street to lot `key` (the works yard and rescue
/// lots, spec §4.14-4.15): same inward, road point shifted by whole lots, its own ground.
pub fn along_street(plan: &CityPlan, depot: &DepotSite, key: LotKey) -> DepotSite {
    let (cx, cz) = depot.inward.rotate(Rot::R90).step();
    let lots = (key.x - depot.lot.x) * cx + (key.z - depot.lot.z) * cz;
    let shift = lots * crate::city::types::LOT;
    let road = (depot.road.0 + cx * shift, depot.road.1 + cz * shift);
    let mut site = DepotSite { lot: key, road, inward: depot.inward, y: depot.y };
    // The plan core grades service lots flat to their own sidewalk: read it back.
    let (mx, mz) = site.at(16, 0);
    if let Some(g) = plan.grade(mx, mz) {
        site.y = g.floor() as i32;
    }
    site
}

/// The 4-direction turn that faces a north-authored piece to `facing`.
pub fn turn(facing: Dir) -> Rot {
    Rot::from_turns(match facing {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
    })
}

/// Air over a site column from `from` up to the terrain left above it (at least `min_top`).
pub fn clear(ctx: &ColumnCtx, sink: &mut dyn BlockSink, from: i32, min_top: i32) {
    let top = ctx.grade.max(ctx.natural.ground).max(ctx.water_y().unwrap_or(i32::MIN)).min(from + 64).max(min_top);
    for y in from..=top {
        sink.set([ctx.x, y, ctx.z], "minecraft:air");
    }
}

/// A floor block at `y` with three blocks of stone footing below it.
pub fn floor(sink: &mut dyn BlockSink, x: i32, y: i32, z: i32, block: &str) {
    sink.set([x, y, z], block);
    for d in 1..=3 {
        sink.set([x, y - d, z], "minecraft:stone");
    }
}

/// Writes the cells of furniture piece `id` (anchor at `anchor`, front toward `facing`)
/// that fall in column (x, z). Storage pieces get their inventory on the anchor. An id
/// that is not a multi-part piece is written as a one-block fixture.
pub fn place(sink: &mut dyn BlockSink, x: i32, z: i32, anchor: [i32; 3], facing: Dir, id: &str, look: Option<&str>) {
    let rot = turn(facing);
    let Some(spec) = furniture().get(id) else {
        // A one-block fixture (desk, monitor, ceiling light...): `look` is its extra
        // properties in canonical order, e.g. `lit=true`.
        if anchor[0] == x && anchor[2] == z {
            let extra = look.map(|l| format!(",{l}")).unwrap_or_default();
            sink.set(anchor, &format!("goudatry:{id}[facing={}{extra}]", facing.name()));
        }
        return;
    };
    let storage = spec.storage_rows > 0;
    for (off, block) in furniture_cells(id, look, false) {
        let (ox, oz) = rot.to_world(off[0], off[2]);
        if anchor[0] + ox != x || anchor[2] + oz != z {
            continue;
        }
        let block = block.replace("facing=north", &format!("facing={}", facing.name()));
        let pos = [x, anchor[1] + off[1], z];
        if storage && off == [0, 0, 0] {
            let mut nbt = Compound::new();
            nbt.insert("id".into(), Tag::String(FURNITURE_STORAGE.into()));
            sink.set_be(pos, &block, nbt);
        } else {
            sink.set(pos, &block);
        }
    }
}

/// A furniture placement in a site frame: (depth, side, rise), piece, facing as a
/// local direction (`Inward`, `Street`, `Cw`, `Ccw`), look.
#[derive(Clone, Copy)]
pub struct Piece {
    pub depth: i32,
    pub side: i32,
    pub rise: i32,
    pub id: &'static str,
    pub face: Face,
    pub look: Option<&'static str>,
}

/// A facing in a site frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Away from the street (toward the back of the lot).
    Inward,
    /// Toward the street.
    Street,
    /// Toward +side.
    Cw,
    /// Toward -side.
    Ccw,
}

impl Face {
    pub fn world(self, site: &DepotSite) -> Dir {
        match self {
            Face::Inward => site.inward,
            Face::Street => site.inward.opposite(),
            Face::Cw => site.inward.rotate(Rot::R90),
            Face::Ccw => site.inward.rotate(Rot::R270),
        }
    }
}

/// Writes the parts of `pieces` in column (x, z) of `site`, floor at `site.y`.
pub fn furnish(sink: &mut dyn BlockSink, site: &DepotSite, x: i32, z: i32, pieces: &[Piece]) {
    for p in pieces {
        let (ax, az) = site.at(p.depth, p.side);
        // A piece is at most 4 cells across: skip the far ones without building strings.
        if (ax - x).abs() > 4 || (az - z).abs() > 4 {
            continue;
        }
        place(sink, x, z, [ax, site.y + p.rise, az], p.face.world(site), p.id, p.look);
    }
}

// ---------------------------------------------------------------------------
// Road-repair sites (Java `MetropolitanDepotRoadRepair`)
// ---------------------------------------------------------------------------

/// A marked repair site's shape.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// 7 across x 12 along (15 minutes, reward 240).
    Strip,
    /// A 15x15 plus with lanes 4..10 on each axis (161 cells; 30 minutes, reward 840).
    Intersection,
}

impl Layout {
    fn width(self) -> i32 {
        match self {
            Layout::Strip => 7,
            Layout::Intersection => 15,
        }
    }

    fn length(self) -> i32 {
        match self {
            Layout::Strip => 12,
            Layout::Intersection => 15,
        }
    }

    fn includes(self, across: i32, along: i32) -> bool {
        match self {
            Layout::Strip => true,
            Layout::Intersection => (4..=10).contains(&across) || (4..=10).contains(&along),
        }
    }
}

/// A marked repair site with its corner at site-frame (depth, side). `across` runs
/// toward the street (depth falls), `along` clockwise (side grows).
#[derive(Clone, Copy)]
pub struct Repair {
    pub depth: i32,
    pub side: i32,
    pub layout: Layout,
}

impl Repair {
    fn coords(&self, depth: i32, side: i32) -> (i32, i32) {
        (self.depth - depth, side - self.side)
    }

    /// Whether (depth, side) is in the site or its marker ring.
    pub fn marked(&self, depth: i32, side: i32) -> bool {
        let (a, l) = self.coords(depth, side);
        (-1..=self.layout.width()).contains(&a) && (-1..=self.layout.length()).contains(&l)
    }

    fn surface(&self, a: i32, l: i32) -> bool {
        (0..self.layout.width()).contains(&a) && (0..self.layout.length()).contains(&l) && self.layout.includes(a, l)
    }

    fn marker(&self, a: i32, l: i32) -> bool {
        if self.layout == Layout::Strip {
            return !self.surface(a, l);
        }
        !self.surface(a, l)
            && (self.surface(a - 1, l) || self.surface(a + 1, l) || self.surface(a, l - 1) || self.surface(a, l + 1))
    }

    fn damaged(&self, a: i32, l: i32) -> bool {
        match self.layout {
            Layout::Intersection => {
                (6..=8).contains(&a) && ((1..=2).contains(&l) || (6..=8).contains(&l) || (12..=13).contains(&l))
                    || (7..=8).contains(&l) && ((1..=2).contains(&a) || (12..=13).contains(&a))
            }
            Layout::Strip => matches!((l, a), (3, 1) | (3, 2) | (4, 3) | (5, 3) | (5, 4) | (8, 5) | (9, 1) | (9, 5)),
        }
    }

    /// The surface block at (depth, side), `None` outside the marked site or where the
    /// ring leaves the yard's own paving. Potholes are air.
    pub fn block(&self, depth: i32, side: i32) -> Option<&'static str> {
        let (a, l) = self.coords(depth, side);
        if self.surface(a, l) {
            if self.damaged(a, l) {
                return Some("minecraft:air");
            }
            let line = match self.layout {
                Layout::Strip => a == 3 && l % 4 < 2,
                Layout::Intersection => {
                    (a == 7 && !(4..=10).contains(&l) && l % 4 < 2) || (l == 7 && !(4..=10).contains(&a) && a % 4 < 2)
                }
            };
            return Some(if line { "minecraft:white_concrete" } else { "minecraft:gray_concrete" });
        }
        (self.marked(depth, side) && self.marker(a, l)).then_some("minecraft:yellow_concrete")
    }
}

/// The depot's own repair strip: corner (11, -24), 7 across x 12 along.
pub const DEPOT_STRIP: Repair = Repair { depth: 11, side: -24, layout: Layout::Strip };

// ---------------------------------------------------------------------------
// The depot (Java `MetropolitanDepotWarehouse`)
// ---------------------------------------------------------------------------

const HALF_APRON: i32 = 3;
const HALF_YARD: i32 = 26;
const BACK: i32 = 62;
const ROOF: i32 = 13;
const PAD_HALF: i32 = 4;
const PAD_CLEARANCE: i32 = 12;
const HALF_HALL: i32 = 24;
const HALL_FRONT: i32 = 14;
const HALL_BACK: i32 = 56;
const LOBBY_FRONT: i32 = 7;
const HALF_LOBBY: i32 = 8;
const LOBBY_ROOF: i32 = 7;
const LANE_LEFT: i32 = 11;
const LANE_RIGHT: i32 = 21;

/// Site-frame (depth, side) of the gameplay points (all one above the floor).
pub const TERMINAL: (i32, i32) = (11, -6);
pub const PICKUP: (i32, i32) = (18, 11);
pub const SURVEY: (i32, i32) = (11, 6);
pub const ROOF_PAD: (i32, i32) = (21, 0);

const SIGN: [&str; 5] = [
    "##. ### ##. .#. ###",
    "#.# #.. #.# #.# .#.",
    "#.# ##. ##. #.# .#.",
    "#.# #.. #.. #.# .#.",
    "##. ### #.. .#. .#.",
];

const PICKUP_SIGN: [&str; 3] = [
    "##. ### .## #.# #.# ##.",
    "##. .#. #.. ##. #.# ##.",
    "#.. ### .## #.# .#. #..",
];

/// The lobby's furniture (spec 8.5's anchor rule: anchors only, parts derived).
const LOBBY: &[Piece] = &[
    Piece { depth: 12, side: 4, rise: 1, id: "city_waiting_chairs", face: Face::Street, look: None },
    Piece { depth: 12, side: -2, rise: 1, id: "city_waiting_chairs", face: Face::Street, look: None },
    Piece { depth: 8, side: -7, rise: 1, id: "city_houseplant_tall", face: Face::Cw, look: None },
    Piece { depth: 8, side: 5, rise: 1, id: "city_houseplant_tall", face: Face::Ccw, look: None },
    Piece { depth: 13, side: 7, rise: 1, id: "city_water_cooler", face: Face::Ccw, look: None },
    Piece { depth: 13, side: -5, rise: 1, id: "city_vending_machine", face: Face::Street, look: None },
    Piece { depth: 8, side: 7, rise: 1, id: "city_atm", face: Face::Ccw, look: None },
];

/// The freight-office corner of the hall: desks, a copier and a gear rack by the
/// truck doors (cheap set dressing, clear of the forklift lane and racks).
const OFFICE: &[Piece] = &[
    Piece { depth: 16, side: -22, rise: 1, id: "city_desk", face: Face::Cw, look: None },
    Piece { depth: 16, side: -21, rise: 1, id: "city_task_chair", face: Face::Ccw, look: None },
    Piece { depth: 18, side: -22, rise: 1, id: "city_desk", face: Face::Cw, look: None },
    Piece { depth: 18, side: -21, rise: 1, id: "city_task_chair", face: Face::Ccw, look: None },
    Piece { depth: 20, side: -23, rise: 1, id: "city_filing_cabinet", face: Face::Cw, look: None },
    Piece { depth: 15, side: -18, rise: 1, id: "city_office_copier", face: Face::Inward, look: None },
    Piece { depth: 55, side: -2, rise: 1, id: "city_fire_gear_rack", face: Face::Street, look: None },
];

fn hall(depth: i32, offset: i32) -> bool {
    (HALL_FRONT..=HALL_BACK).contains(&depth) && offset <= HALF_HALL
}

/// Whether (depth, side) is in the depot footprint (yard and apron).
pub fn contains(depth: i32, side: i32) -> bool {
    (1..=BACK).contains(&depth) && side.abs() <= if depth <= 3 { HALF_APRON } else { HALF_YARD }
}

fn floor_block(depth: i32, side: i32) -> &'static str {
    let offset = side.abs();
    if (15..=21).contains(&depth) && (8..=14).contains(&side) {
        if depth == 15 || depth == 21 || side == 8 || side == 14 {
            return "minecraft:blue_concrete";
        }
        if (depth, side) == PICKUP {
            return "minecraft:light_blue_concrete";
        }
        return "minecraft:smooth_stone";
    }
    if (depth == 9 || depth == 13) && (4..=7).contains(&side) {
        return "minecraft:light_blue_concrete";
    }
    if (22..=BACK).contains(&depth) && (side == LANE_LEFT || side == LANE_RIGHT) {
        return "minecraft:blue_concrete";
    }
    if depth <= 3 || depth < HALL_FRONT && offset <= HALF_LOBBY {
        return "minecraft:smooth_stone";
    }
    if hall(depth, offset) {
        return "minecraft:polished_andesite";
    }
    // Truck-bay stripes behind the hall (spec: depth 57..59, side -24..-6, every 6).
    if (57..=59).contains(&depth) && (-24..=-6).contains(&side) && side % 6 == 0 {
        return "minecraft:yellow_concrete";
    }
    if (5..=11).contains(&depth) && offset >= 11 && (offset - 11) % 5 == 0 || depth == 60 && (4..=21).contains(&offset) {
        return "minecraft:white_concrete";
    }
    "minecraft:gray_concrete"
}

fn roof_pad(depth: i32, side: i32) -> Option<&'static str> {
    let fore = (depth - ROOF_PAD.0).abs();
    let across = (side - ROOF_PAD.1).abs();
    if fore > PAD_HALF || across > PAD_HALF {
        return None;
    }
    if fore == 3 && across == 3 {
        return Some("minecraft:sea_lantern");
    }
    if fore == PAD_HALF || across == PAD_HALF || across == 2 && fore <= 2 || fore == 0 && across <= 2 {
        return Some("minecraft:white_concrete");
    }
    Some("minecraft:gray_concrete")
}

fn bay_fixture(depth: i32, side: i32, rise: i32) -> Option<&'static str> {
    if (9..=13).contains(&depth) && rise == 1 && (side == -7 || side == -6 && (depth == 9 || depth == 13)) {
        return Some("minecraft:dark_oak_planks");
    }
    if (9..=13).contains(&depth) && side == -7 && rise == 2 {
        return Some("minecraft:polished_andesite");
    }
    if (9..=13).contains(&depth) && side == 7 && rise == 4 {
        return Some("minecraft:light_blue_concrete");
    }
    if depth == 11 && side == 6 && rise == 4 {
        return Some("minecraft:sea_lantern");
    }
    if depth == 21 && (5..=7).contains(&rise) && (1..=23).contains(&side) {
        let lit = PICKUP_SIGN[(7 - rise) as usize].as_bytes()[(side - 1) as usize] == b'#';
        return Some(if lit { "minecraft:white_concrete" } else { "minecraft:blue_concrete" });
    }
    if depth == 21 && (side == 2 || side == 22) && rise <= 4 {
        return Some("minecraft:blue_concrete");
    }
    if depth == 19 && (9..=13).contains(&side) && rise == 5 {
        return Some("minecraft:sea_lantern");
    }
    None
}

/// The authored block above the floor (`None` = air), Java `aboveFloor` with public bays.
fn above(depth: i32, side: i32, rise: i32) -> Option<&'static str> {
    let offset = side.abs();
    if let Some(b) = bay_fixture(depth, side, rise) {
        return Some(b);
    }
    if hall(depth, offset) {
        if rise == ROOF {
            if let Some(p) = roof_pad(depth, side) {
                return Some(p);
            }
            let skylight = depth > HALL_FRONT + 2 && depth < HALL_BACK - 2 && depth % 9 <= 2 && (3..=20).contains(&offset);
            return Some(if skylight { "minecraft:glass" } else { "minecraft:smooth_stone" });
        }
        if depth >= 22 && (LANE_LEFT..=LANE_RIGHT).contains(&side) && (depth < HALL_BACK || rise <= 6) {
            return None;
        }
        if depth == HALL_FRONT || depth == HALL_BACK || offset == HALF_HALL {
            if depth == HALL_FRONT && offset < HALF_LOBBY && rise <= 6 {
                return None;
            }
            if depth == HALL_BACK && (4..=20).contains(&offset) && (offset % 12 - 6).abs() <= 2 && rise <= 5 {
                return None;
            }
            if depth == HALL_FRONT && offset <= 10 && rise >= 8 {
                let letter = side + 9;
                let row = SIGN[(12 - rise) as usize].as_bytes();
                let lit = letter >= 0 && (letter as usize) < row.len() && row[letter as usize] == b'#';
                return Some(if lit { "minecraft:white_concrete" } else { "minecraft:red_concrete" });
            }
            if rise <= 2 {
                return Some("minecraft:polished_andesite");
            }
            if rise == 9 || rise == 10 {
                return Some(if offset % 8 < 5 { "minecraft:light_blue_stained_glass" } else { "minecraft:light_gray_concrete" });
            }
            if rise == 11 || rise == 12 {
                return Some(if depth == HALL_FRONT { "minecraft:red_concrete" } else { "minecraft:gray_concrete" });
            }
            return Some("minecraft:light_gray_concrete");
        }
        if rise == 11 && depth % 8 == 0 && (offset == 3 || offset == 11 || offset == 19) {
            return Some("minecraft:sea_lantern");
        }
        if (22..=49).contains(&depth) && depth % 12 >= 3 && (6..=19).contains(&offset) {
            let row = offset % 6;
            if row <= 1 && rise <= 9 {
                if depth % 4 == 0 && row == 0 {
                    return Some("minecraft:orange_terracotta");
                }
                if rise % 3 == 0 {
                    return Some("minecraft:dark_oak_planks");
                }
                if rise % 3 == 1 && (depth + side).rem_euclid(3) != 0 {
                    return Some(if row == 0 { "minecraft:stripped_spruce_wood" } else { "minecraft:brown_terracotta" });
                }
            }
        }
        return None;
    }
    if (LOBBY_FRONT..HALL_FRONT).contains(&depth) && offset <= HALF_LOBBY {
        if rise == LOBBY_ROOF {
            return Some("minecraft:red_concrete");
        }
        if depth == LOBBY_FRONT || offset == HALF_LOBBY {
            if depth == LOBBY_FRONT && offset <= 3 && rise <= 4 {
                return None;
            }
            return Some(if rise == 1 || rise == 6 { "minecraft:white_concrete" } else { "minecraft:glass" });
        }
        if rise == 6 && offset == 4 && (depth == 9 || depth == 12) {
            return Some("minecraft:sea_lantern");
        }
    }
    if (5..LOBBY_FRONT).contains(&depth) && offset <= HALF_LOBBY + 1 && rise == 6 {
        return Some("minecraft:red_concrete");
    }
    None
}

/// The depot's gameplay points in world coordinates (spec §4.13 table), for the
/// delivery and drone passes. `drone` stands on the roof pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepotPoints {
    pub terminal: [i32; 3],
    pub pickup: [i32; 3],
    pub survey: [i32; 3],
    pub drone: [i32; 3],
}

#[allow(dead_code)] // The delivery and drone gameplay passes read it.
pub fn points(plan: &CityPlan) -> Option<DepotPoints> {
    let s = plan.depot()?;
    let at = |(d, sd): (i32, i32), y: i32| {
        let (x, z) = s.at(d, sd);
        [x, y, z]
    };
    Some(DepotPoints {
        terminal: at(TERMINAL, s.y + 1),
        pickup: at(PICKUP, s.y + 1),
        survey: at(SURVEY, s.y + 1),
        drone: at(ROOF_PAD, s.y + ROOF + 1),
    })
}

/// The terminal's block entity: its id and the city key (spec §4.13).
pub fn terminal_nbt(plan: &CityPlan) -> Compound {
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(DEPOT_TERMINAL.into()));
    c.insert("city".into(), Tag::IntArray(vec![plan.id.cell_x, plan.id.cell_z]));
    c.insert("city_x".into(), Tag::Int(plan.centre_x));
    c.insert("city_z".into(), Tag::Int(plan.centre_z));
    c
}

fn depot_lot(plan: &CityPlan, x: i32, z: i32) -> bool {
    matches!(plan.lot(plan.lot_at(x, z)).use_, LotUse::Service(Service::Depot))
}

/// The depot building, yard and apron (spec §4.13). The road-repair strip is
/// [`RepairStrip`], next in the chain.
pub struct Depot;

impl ColumnWriter for Depot {
    fn name(&self) -> &'static str {
        "city/sites/depot"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let Some(site) = plan.depot() else { return false };
        let (depth, side) = local(site, x, z);
        contains(depth, side)
            && !DEPOT_STRIP.marked(depth, side)
            && (depth <= HALF_APRON || depot_lot(plan, x, z) && plan.street(x, z).is_none())
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(site) = plan.depot() else { return };
        let (x, z) = (ctx.x, ctx.z);
        let (depth, side) = local(site, x, z);
        let y = site.y;
        floor(sink, x, y, z, floor_block(depth, side));
        let pad = hall(depth, side.abs()) && roof_pad(depth, side).is_some();
        clear(ctx, sink, y + 1, y + if pad { ROOF + PAD_CLEARANCE } else { ROOF + 1 });
        for rise in 1..=ROOF {
            if let Some(b) = above(depth, side, rise) {
                sink.set([x, y + rise, z], b);
            }
        }
        if (depth, side) == TERMINAL {
            sink.set_be([x, y + 1, z], DEPOT_TERMINAL, terminal_nbt(plan));
        }
        furnish(sink, site, x, z, LOBBY);
        furnish(sink, site, x, z, OFFICE);
    }
}

/// The depot's marked road-repair strip (spec §4.13): corner (11, -24).
pub struct RepairStrip;

impl ColumnWriter for RepairStrip {
    fn name(&self) -> &'static str {
        "city/sites/depot_strip"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let Some(site) = plan.depot() else { return false };
        let (depth, side) = local(site, x, z);
        DEPOT_STRIP.marked(depth, side) && depot_lot(plan, x, z)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(site) = plan.depot() else { return };
        let (depth, side) = local(site, ctx.x, ctx.z);
        let y = site.y;
        floor(sink, ctx.x, y, ctx.z, floor_block(depth, side));
        if let Some(b) = DEPOT_STRIP.block(depth, side) {
            sink.set([ctx.x, y, ctx.z], b);
        }
        clear(ctx, sink, y + 1, y + 4);
    }
}

/// Every block string this module (and the shared kit) writes. Furniture strings come
/// from `terrain::blocks::city::FURNITURE_BLOCKS`.
pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:stone",
    "minecraft:smooth_stone",
    "minecraft:polished_andesite",
    "minecraft:gray_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:white_concrete",
    "minecraft:red_concrete",
    "minecraft:blue_concrete",
    "minecraft:light_blue_concrete",
    "minecraft:yellow_concrete",
    "minecraft:orange_terracotta",
    "minecraft:brown_terracotta",
    "minecraft:dark_oak_planks",
    "minecraft:stripped_spruce_wood",
    "minecraft:glass",
    "minecraft:light_blue_stained_glass",
    "minecraft:sea_lantern",
    "goudatry:depot_terminal",
];
