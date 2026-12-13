//! Subway street entrances (spec §2.4): the `ENTRANCES` carver pass, and the
//! `STATION_PLAZAS` owner that paves each entrance's clear box.
//!
//! The plan core decides which stations get an entrance (`Station::entrance`:
//! the corner lot, grade, descent, form and clear box) and keeps the lot's
//! building out of the clear box. This module builds it, in the station frame of
//! `Station::at` (`side` into the lot, `along` along the line):
//!
//! - **Direct** (descent 6..=31): a straight 5-wide stair centred on along 25 from
//!   the platform (side 10) up to `entry = 12 + descent`, under a glazed 11x11
//!   headhouse with a blue frieze, a railed stairwell and a white-on-blue "M"
//!   over the street door; two green globe lamps on the forecourt; a vent shaft
//!   under the road.
//! - **Switchback** (deeper): Java's older form: a glazed pavilion, 42-block
//!   flights alternating between two lanes, a lower hall and a crosscut to the
//!   platform.

use super::street::facing_rot;
use crate::city::types::{Axis, BlockSink, ChunkCtx, CityPlan, ColumnCtx, ColumnWriter, Dir, OverlayWriter, Plot, Rot, Station, StationEntrance};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:stone",
    "minecraft:polished_andesite",
    "minecraft:polished_andesite_stairs[facing=north,half=bottom]",
    "minecraft:stone_bricks",
    "minecraft:smooth_quartz",
    "minecraft:sea_lantern",
    "minecraft:light_blue_stained_glass",
    "minecraft:polished_deepslate",
    "minecraft:polished_deepslate_slab[type=bottom]",
    "minecraft:blue_concrete",
    "minecraft:white_concrete",
    "minecraft:iron_bars",
    "minecraft:gray_stained_glass_pane[east=true,west=true]",
    "minecraft:verdant_froglight",
    "minecraft:moss_block",
    "minecraft:azalea_leaves[persistent=true]",
    "goudatry:city_streetlight_pole[footing=false]",
];

const AIR: &str = "minecraft:air";
const FLOOR: &str = "minecraft:polished_andesite";
const STAIRS: &str = "minecraft:polished_andesite_stairs[facing=north,half=bottom]";
const WALL: &str = "minecraft:stone_bricks";
const CEILING: &str = "minecraft:smooth_quartz";
const LIGHT: &str = "minecraft:sea_lantern";
const GLASS: &str = "minecraft:light_blue_stained_glass";
const PIER: &str = "minecraft:polished_deepslate";
const PIER_SLAB: &str = "minecraft:polished_deepslate_slab[type=bottom]";
const BLUE: &str = "minecraft:blue_concrete";
const WHITE: &str = "minecraft:white_concrete";
const BARS: &str = "minecraft:iron_bars";
const RAIL: &str = "minecraft:gray_stained_glass_pane[east=true,west=true]";
const POLE: &str = "goudatry:city_streetlight_pole[footing=false]";
const GLOBE: &str = "minecraft:verdant_froglight";

/// Direct form: the stair's centre along the line, the landing's last side, the
/// headhouse's along range.
const AXIS: i32 = 25;
const LANDING: i32 = 12;
const HALL_MIN: i32 = 20;
const HALL_MAX: i32 = 30;
/// The station room's back wall: entrances build from here outwards.
const ROOM_WALL: i32 = 10;

/// Switchback form (Java's `MetropolitanSubwayAccess.Site`).
const OUT_LANE: i32 = 24;
const RETURN_LANE: i32 = 32;
const FIRST_TREAD: i32 = 29;
const LAST_TREAD: i32 = 70;
const FLIGHT: i32 = LAST_TREAD - FIRST_TREAD + 1;
const VENT_SIDE: i32 = 39;
const VENT_ALONG: i32 = 25;

/// One station's entrance, ready to emit.
struct Shape<'a> {
    st: &'a Station,
    e: StationEntrance,
    /// Platform level: the block the passengers stand on (`walking_y - 1`).
    platform: i32,
}

impl<'a> Shape<'a> {
    fn of(st: &'a Station) -> Option<Self> {
        let e = st.entrance?;
        Some(Self { st, e, platform: st.walking_y - 1 })
    }

    /// Station-frame (side, along) of a world column.
    fn local(&self, x: i32, z: i32) -> (i32, i32) {
        let (cx, cz) = self.st.core;
        match self.st.line {
            Axis::X => (x - cx, z - cz),
            Axis::Z => (z - cz, x - cx),
        }
    }

    /// `side` increasing, in the world.
    fn outward(&self) -> Dir {
        match self.st.line {
            Axis::X => Dir::East,
            Axis::Z => Dir::South,
        }
    }

    /// `along` increasing, in the world.
    fn forward(&self) -> Dir {
        match self.st.line {
            Axis::X => Dir::South,
            Axis::Z => Dir::East,
        }
    }

    /// The top of the direct stair: `12 + descent`.
    fn entry(&self) -> i32 {
        LANDING + self.e.descent
    }

    /// The footprint's (side, along) extents.
    fn extent(&self) -> ((i32, i32), (i32, i32)) {
        if self.e.switchback {
            ((8, 41), (18, 76))
        } else {
            ((8, self.entry() + 5), (18, 33))
        }
    }

    fn bounds(&self) -> Plot {
        let ((s0, s1), (a0, a1)) = self.extent();
        let (x0, z0) = self.st.at(s0, a0);
        let (x1, z1) = self.st.at(s1, a1);
        Plot::new(x0.min(x1), z0.min(z1), x0.max(x1), z0.max(z1))
    }

    /// Whether the entrance builds on column (side, along) (Java's `ownsColumn`).
    fn owns(&self, side: i32, along: i32) -> bool {
        if self.e.switchback {
            return (8..=41).contains(&side) && (18..=76).contains(&along);
        }
        let outer = self.entry();
        let (back, front) = ((outer - 5).max(14), outer + 5);
        (side >= 8 && side <= front && (along - AXIS).abs() <= 3)
            || (back..=front).contains(&side) && (HALL_MIN..=HALL_MAX).contains(&along)
            || (outer..=outer + 4).contains(&side) && (18..HALL_MIN).contains(&along)
            || (11..=13).contains(&side) && (29..=33).contains(&along)
    }

    fn emit(&self, side: i32, along: i32, o: &mut Out) {
        if self.e.switchback {
            self.switchback(side, along, o);
        } else {
            self.direct(side, along, o);
        }
    }

    // ---- Direct form ----------------------------------------------------------

    fn direct(&self, side: i32, along: i32, o: &mut Out) {
        let (g, p) = (self.e.grade, self.platform);
        if side <= 13 && along >= 29 {
            // The vent: a grille into the stair and a shaft that stops under the road.
            let grille = side == LANDING && along == 31;
            if along <= 31 && side == LANDING {
                o.put(p + 4, BARS);
            }
            if (30..=32).contains(&along) {
                for y in p + 5..g - 1 {
                    o.put(y, if grille { BARS } else { WALL });
                }
            }
            return;
        }
        let outer = self.entry();
        let back = (outer - 5).max(14);
        let trim = (along - AXIS).abs();
        if trim <= 3 && side <= outer {
            if side < ROOM_WALL {
                return;
            }
            let y = p + (side - LANDING).max(0);
            if trim == 3 {
                o.put(y, WALL);
            } else if side <= LANDING || side == outer {
                o.put(y, FLOOR);
            } else {
                o.put_rot(y, STAIRS, facing_rot(self.outward()));
            }
            for rise in 1..=4 {
                let duct = side == LANDING && along == 28 && rise == 4;
                o.put(y + rise, if duct { BARS } else if trim == 3 { WALL } else { AIR });
            }
            if y + 5 <= g {
                o.put(y + 5, if side % 6 == 0 && trim == 0 { LIGHT } else { CEILING });
            }
            if y + 5 < g && side >= back {
                o.put(g, FLOOR);
            }
        } else {
            o.put(g, FLOOR);
        }
        self.headhouse(side, along, o);
    }

    /// The glazed headhouse over the stair top: 11x11, 6 inside, doors on both
    /// along faces, a railed stairwell, a blue frieze and the "M" over the street door.
    fn headhouse(&self, side: i32, along: i32, o: &mut Out) {
        let g = self.e.grade;
        let outer = self.entry();
        let (back, front) = ((outer - 5).max(14), outer + 5);
        if along < HALL_MIN {
            // The forecourt from the street, a green globe lamp either side.
            if along == 18 && (side == outer || side == outer + 4) {
                for rise in 1..=3 {
                    o.put(g + rise, POLE);
                }
                o.put(g + 4, GLOBE);
            }
            return;
        }
        if side < back || side > front || along > HALL_MAX {
            return;
        }
        let roof = g + 7;
        let end_wall = side == back || side == front;
        let side_wall = along == HALL_MIN || along == HALL_MAX;
        if end_wall || side_wall {
            let corner = end_wall && side_wall;
            let pier = corner
                || end_wall && (along - AXIS).rem_euclid(4) == 0
                || side_wall && (side - outer).rem_euclid(4) == 1;
            let door = side_wall && (outer + 1..=outer + 3).contains(&side);
            for rise in 1..=5 {
                let block = if door {
                    if rise <= 3 { AIR } else { GLASS }
                } else if pier || rise == 1 {
                    PIER
                } else {
                    GLASS
                };
                o.put(g + rise, block);
            }
            o.put(g + 6, if corner || pier && !door { PIER } else { BLUE });
            o.put(roof, PIER);
            if along == HALL_MIN && (outer..=outer + 4).contains(&side) {
                sign(side - outer, roof, o);
            } else {
                o.put(roof + 1, PIER_SLAB);
            }
            return;
        }
        for rise in 1..=6 {
            o.put(g + rise, AIR);
        }
        let trim = (along - AXIS).abs();
        if (outer - 4..=outer - 1).contains(&side) && trim == 3 {
            o.put(g + 1, PIER);
            // The railing runs along the stair, the side axis.
            o.put_rot(g + 2, RAIL, if self.st.line == Axis::X { Rot::R0 } else { Rot::R90 });
        }
        let lit = (side - outer).rem_euclid(3) == 1 && (along - AXIS).rem_euclid(3) == 0;
        o.put(roof, if lit { LIGHT } else { CEILING });
    }

    // ---- Switchback form ----------------------------------------------------------

    fn switchback(&self, side: i32, along: i32, o: &mut Out) {
        let (upper, platform) = (self.e.grade, self.platform);
        if along == 21 && (side == 21 || side == 27) {
            o.put(upper + 1, WALL);
            o.put(upper + 2, LIGHT);
            o.put(upper + 3, BLUE);
        }
        if side < 8 || side > VENT_SIDE + 1 || !(23..=74).contains(&along) {
            return;
        }
        let crosscut = side <= 34 && along <= 27;
        let lower_hall = (22..=34).contains(&side) && (26..=73).contains(&along);
        if (crosscut || lower_hall) && side >= ROOM_WALL {
            o.put(platform, FLOOR);
            for i in 1..=4 {
                o.put(platform + i, AIR);
            }
            o.put(platform + 5, if (side + along) % 9 == 0 { LIGHT } else { CEILING });
        }
        vent(side, along, upper, platform, o);
        if !(22..=34).contains(&side) {
            return;
        }
        let descent = upper - platform;
        let mut flight = 0;
        while flight * FLIGHT < descent {
            let top = upper - flight * FLIGHT;
            let drop = FLIGHT.min(top - platform);
            let outward = flight % 2 == 0;
            let lane = if outward { OUT_LANE } else { RETURN_LANE };
            let distance = if outward { along - FIRST_TREAD + 1 } else { LAST_TREAD - along + 1 };
            if (side - lane).abs() <= 2 && (1..=drop).contains(&distance) {
                let y = top - distance;
                let uphill = if outward { self.forward().opposite() } else { self.forward() };
                let tread = if y == platform { None } else { Some(facing_rot(uphill)) };
                stair(y, (side - lane).abs() == 2, tread, o);
            }
            let landing = if outward { (71..=73).contains(&along) } else { (26..=28).contains(&along) };
            if drop == FLIGHT && landing {
                stair(top - drop, side == 22 || side == 34, None, o);
            }
            flight += 1;
        }
        pavilion(side, along, upper, o);
    }
}

/// One stair or landing cell: tread, four of headroom, ceiling (or a wall).
fn stair(floor: i32, wall: bool, tread: Option<Rot>, o: &mut Out) {
    match (wall, tread) {
        (true, _) => o.put(floor, WALL),
        (false, Some(rot)) => o.put_rot(floor, STAIRS, rot),
        (false, None) => o.put(floor, FLOOR),
    }
    for h in 1..=4 {
        o.put(floor + h, if wall { WALL } else { AIR });
    }
    o.put(floor + 5, if wall { WALL } else { CEILING });
}

/// The switchback's glazed pavilion over the first flight, its "M" on the roof edge.
fn pavilion(side: i32, along: i32, g: i32, o: &mut Out) {
    let distance = (side - OUT_LANE).abs();
    if distance > 2 || !(25..=36).contains(&along) {
        return;
    }
    if along <= 28 {
        o.put(g, FLOOR);
    }
    if distance == 2 || along == 36 {
        o.put(g + 1, WALL);
        o.put(g + 2, GLASS);
        o.put(g + 3, GLASS);
        o.put(g + 4, WALL);
    } else if along == 25 {
        o.put(g + 4, BLUE);
    }
    o.put(g + 5, if distance == 0 && along % 4 == 0 { LIGHT } else { CEILING });
    if along == 25 {
        for rise in 6..=8 {
            let letter = distance == 2 || distance == 1 && rise == 7 || distance == 0 && rise == 6;
            o.put(g + rise, if letter { WHITE } else { BLUE });
        }
    }
}

/// The switchback's ventilation shaft, its grille flush with the plaza.
fn vent(side: i32, along: i32, upper: i32, platform: i32, o: &mut Out) {
    if along == VENT_ALONG && (34..VENT_SIDE).contains(&side) {
        o.put(platform + 5, BARS);
    }
    if (along - VENT_ALONG).abs() > 1 || (side - VENT_SIDE).abs() > 1 {
        return;
    }
    let grille = along == VENT_ALONG && side == VENT_SIDE;
    for y in platform + 5..=upper {
        o.put(y, if grille { BARS } else { WALL });
    }
    o.put(upper + 1, if grille { BARS } else { FLOOR });
}

/// Five columns of the sign over the street door: a white "M" on blue. The
/// letter is symmetric, so it reads the same whichever way the site turns.
fn sign(column: i32, roof: i32, o: &mut Out) {
    const ROWS: [&[u8; 5]; 4] = [b"XX.XX", b"X.X.X", b"X...X", b"X...X"];
    o.put(roof + 1, BLUE);
    for (i, row) in ROWS.iter().enumerate() {
        let y = roof + 1 + ROWS.len() as i32 - i as i32;
        o.put(y, if row[column as usize] == b'X' { WHITE } else { BLUE });
    }
    o.put(roof + ROWS.len() as i32 + 2, BLUE);
}

/// One column's writes.
struct Out<'s> {
    sink: &'s mut dyn BlockSink,
    x: i32,
    z: i32,
}

impl Out<'_> {
    fn put(&mut self, y: i32, block: &str) {
        self.sink.set([self.x, y, self.z], block);
    }

    fn put_rot(&mut self, y: i32, block: &str, rot: Rot) {
        self.sink.set_rotated([self.x, y, self.z], block, rot);
    }
}

/// The station whose entrance sits on the lot holding (x, z). An entrance lies on
/// its corner lot (station-frame side and along both 0..96 from the core, the lot's
/// first column), so the plan's per-lot index finds it without a scan.
fn station_on_lot(plan: &CityPlan, x: i32, z: i32) -> Option<&Station> {
    let &(i, _) = plan.data.entrances.get(&plan.lot_at(x, z))?;
    plan.stations().get(i)
}

/// Whether a station entrance builds on column (x, z): street furniture keeps off.
pub fn occupies(plan: &CityPlan, x: i32, z: i32) -> bool {
    station_on_lot(plan, x, z).and_then(Shape::of).is_some_and(|s| {
        s.bounds().contains(x, z) && {
            let (side, along) = s.local(x, z);
            s.owns(side, along)
        }
    })
}

/// The entrances (the `ENTRANCES` carver pass).
pub struct Entrances;

impl OverlayWriter for Entrances {
    fn name(&self) -> &'static str {
        "subway_entrances"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        for shape in plan.stations().iter().filter_map(Shape::of) {
            if !shape.bounds().touches_chunk(chunk.x0, chunk.z0) {
                continue;
            }
            for ctx in chunk.columns {
                let (side, along) = shape.local(ctx.x, ctx.z);
                if shape.owns(side, along) {
                    shape.emit(side, along, &mut Out { sink: &mut *sink, x: ctx.x, z: ctx.z });
                }
            }
        }
    }
}

/// The paved plaza over each entrance's clear box, at the entrance grade (the
/// `STATION_PLAZAS` owner: it keeps the lot's other writers off the entrance).
pub struct StationPlazas;

impl StationPlazas {
    fn entrance(plan: &CityPlan, x: i32, z: i32) -> Option<StationEntrance> {
        let &(i, clear) = plan.data.entrances.get(&plan.lot_at(x, z))?;
        if !clear.contains(x, z) {
            return None;
        }
        plan.stations().get(i).and_then(|s| s.entrance)
    }
}

impl ColumnWriter for StationPlazas {
    fn name(&self) -> &'static str {
        "station_plazas"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        Self::entrance(plan, x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(e) = Self::entrance(plan, ctx.x, ctx.z) else { return };
        let (x, z, g) = (ctx.x, ctx.z, e.grade);
        for y in ctx.grade + 1..g {
            sink.set([x, y, z], "minecraft:stone");
        }
        for y in g + 1..=ctx.grade + 1 {
            sink.set([x, y, z], AIR);
        }
        let edge = e.clear.edge_distance(x, z);
        sink.set([x, g, z], if edge == 0 { WALL } else { FLOOR });
        // Planters in the four corners.
        let corner = |a: i32, lo: i32, hi: i32| a - lo <= 2 || hi - a <= 2;
        if edge >= 1 && corner(x, e.clear.min_x, e.clear.max_x) && corner(z, e.clear.min_z, e.clear.max_z) {
            sink.set([x, g + 1, z], "minecraft:moss_block");
            sink.set([x, g + 2, z], "minecraft:azalea_leaves[persistent=true]");
        }
    }
}
