//! Four-house neighbourhoods (spec §4.10; Java `planHouseColumn`,
//! `planHouseYardColumn`, `houseInteriorDetail`).
//!
//! Each parcel holds one house from `LotSpec::Houses`. A house is drawn in its own
//! frame: `lat` runs along the front wall (0 at the door), `depth` inward from it.
//! The front door opens onto a hallway that runs to the back wall with the stair
//! along it; rooms lie either side (kitchen and living room or bedroom below,
//! bedroom and bathroom above), furnished with the city furniture through the
//! shared fitter. Layouts are cached per house and room, so houses split across
//! chunks agree.

use std::sync::{Arc, OnceLock};

use super::bkeys::{blk, emit, face, k, Put, Site, BE_CHEST};
use super::fixture_layout::{Fitter, Layout, Piece};
use crate::city::blocks::Blk;
use crate::city::hash::mix64;
use crate::city::types::{
    BlockSink, CityPlan, ColumnCtx, ColumnWriter, Dir, District, HouseSpec, HouseStyle, LotSpec, LotUse, Plot,
};
use crate::terrain::memo::Memo;

const FH: i32 = 5;

/// Wall and roof material per palette row (spec §4.10).
const HOUSE_PALETTE: [(&str, &str); 9] = [
    ("minecraft:bricks", "minecraft:deepslate_tiles"),
    ("minecraft:white_terracotta", "minecraft:dark_prismarine"),
    ("minecraft:yellow_terracotta", "minecraft:deepslate_tiles"),
    ("minecraft:spruce_planks", "minecraft:dark_oak_planks"),
    ("minecraft:light_gray_concrete", "minecraft:bricks"),
    ("minecraft:mud_bricks", "minecraft:dark_oak_planks"),
    ("minecraft:smooth_sandstone", "minecraft:deepslate_tiles"),
    ("minecraft:calcite", "minecraft:dark_prismarine"),
    ("minecraft:white_concrete", "minecraft:bricks"),
];

/// Four-house neighbourhood lots.
pub struct HousesWriter;

impl ColumnWriter for HousesWriter {
    fn name(&self) -> &'static str {
        "city/write/houses"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let key = plan.lot_at(x, z);
        plan.lot(key).use_ == LotUse::Houses && matches!(plan.lot_plan(key).spec, LotSpec::Houses(_))
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let lp = plan.lot_plan(ctx.lot);
        let LotSpec::Houses(houses) = &lp.spec else { return };
        let (x, z) = (ctx.x, ctx.z);
        let kk = k();
        let house = houses.iter().flatten().find(|h| h.parcel.contains(x, z));
        let base = house.map_or(ctx.grade, |h| h.base_y);
        super::building::clear_above(ctx, sink, base);
        for y in base - 3..base {
            sink.put([x, y, z], kk.stone);
        }
        let Some(h) = house else {
            // The neighbourhood walk on the cross between the parcels, grass elsewhere.
            let (cx, cz) = lp.plot.centre();
            let walk = (x - cx).abs() <= 1 || (z - cz).abs() <= 1;
            sink.put([x, base, z], if walk { kk.stone_bricks } else { kk.grass_block });
            return;
        };
        let hs = House::new(h);
        if h.footprint.contains(x, z) {
            hs.shell_column(x, z, sink);
        } else {
            hs.yard_column(x, z, sink);
        }
    }
}

/// A house's derived frame and materials.
struct House<'a> {
    h: &'a HouseSpec,
    wall: Blk,
    roof: Blk,
    roof_stairs: Blk,
    glass: Blk,
    floor_y: i32,
    top: i32,
}

impl<'a> House<'a> {
    fn new(h: &'a HouseSpec) -> Self {
        let kk = k();
        let (wall, roof) = HOUSE_PALETTE[(h.palette as usize) % 9];
        let roof_stairs = match roof {
            "minecraft:dark_prismarine" => kk.dark_prismarine_stairs,
            "minecraft:dark_oak_planks" => kk.dark_oak_stairs,
            "minecraft:bricks" => kk.brick_stairs,
            _ => kk.deepslate_tile_stairs,
        };
        let glass = if h.style == HouseStyle::ModernVilla { kk.light_blue_glass } else { kk.glass };
        let floor_y = h.base_y + 1;
        Self { h, wall: blk(wall), roof: blk(roof), roof_stairs, glass, floor_y, top: floor_y + h.storeys.clamp(1, 2) * FH }
    }

    fn storeys(&self) -> i32 {
        self.h.storeys.clamp(1, 2)
    }

    fn fp(&self) -> &Plot {
        &self.h.footprint
    }

    /// The door column on the front wall.
    fn door_point(&self) -> (i32, i32) {
        let f = self.fp();
        let (cx, cz) = f.centre();
        match self.h.door {
            Dir::North => (cx, f.min_z),
            Dir::South => (cx, f.max_z),
            Dir::East => (f.max_x, cz),
            Dir::West => (f.min_x, cz),
        }
    }

    /// (lat, depth) of a column in the house frame: lat + east or + south, depth
    /// inward from the front wall (negative in the front yard).
    fn frame(&self, x: i32, z: i32) -> (i32, i32) {
        let (dx, dz) = self.door_point();
        match self.h.door {
            Dir::North => (x - dx, z - dz),
            Dir::South => (x - dx, dz - z),
            Dir::East => (z - dz, dx - x),
            Dir::West => (z - dz, x - dx),
        }
    }

    /// The world column at (lat, depth).
    fn world(&self, lat: i32, depth: i32) -> (i32, i32) {
        let (dx, dz) = self.door_point();
        match self.h.door {
            Dir::North => (dx + lat, dz + depth),
            Dir::South => (dx + lat, dz - depth),
            Dir::East => (dx - depth, dz + lat),
            Dir::West => (dx + depth, dz + lat),
        }
    }

    /// Lateral extent (min, max) and the back wall's depth.
    fn extent(&self) -> (i32, i32, i32) {
        let f = self.fp();
        let (a, _) = self.frame(f.min_x, f.min_z);
        let (b, _) = self.frame(f.max_x, f.max_z);
        let back = match self.h.door {
            Dir::North | Dir::South => f.depth() - 1,
            _ => f.width() - 1,
        };
        (a.min(b), a.max(b), back)
    }

    /// The +lat direction as a world `Dir`.
    fn lat_dir(&self) -> Dir {
        match self.h.door {
            Dir::North | Dir::South => Dir::East,
            _ => Dir::South,
        }
    }

    fn in_dir(&self) -> Dir {
        self.h.door.opposite()
    }

    /// Stair column: lat +1, depths back-6..back-2 (steps 0..3 and the landing).
    fn stair_step(&self, lat: i32, depth: i32) -> Option<i32> {
        let (_, _, back) = self.extent();
        (self.storeys() == 2 && lat == 1 && (back - 6..=back - 2).contains(&depth)).then(|| depth - (back - 6))
    }

    fn shell_column(&self, x: i32, z: i32, sink: &mut dyn BlockSink) {
        let kk = k();
        let f = *self.fp();
        let (lat, depth) = self.frame(x, z);
        let wall_col = x == f.min_x || x == f.max_x || z == f.min_z || z == f.max_z;
        let base = self.h.base_y;
        sink.put([x, base, z], kk.stone_bricks);
        let storeys = self.storeys();
        let site = Site { role: "house", district: District::Residential };
        for s in 0..storeys {
            let fy = self.floor_y + s * FH;
            let step = self.stair_step(lat, depth);
            // The floor (the upper one is holed over the flight's top steps).
            let hole = s == 1 && matches!(step, Some(2) | Some(3));
            if !hole {
                sink.put([x, fy, z], if wall_col { self.wall } else { kk.oak_planks });
            }
            for rise in 1..FH {
                let y = fy + rise;
                if wall_col {
                    sink.put([x, y, z], self.wall_block(x, z, lat, depth, rise, s));
                    continue;
                }
                if s == 0 {
                    if let Some(i) = step {
                        if rise == i + 1 && i < 4 {
                            sink.put([x, y, z], face(kk.oak_stairs, self.in_dir()));
                            continue;
                        }
                        if i < 4 && rise <= i {
                            sink.put([x, y, z], kk.oak_planks);
                            continue;
                        }
                    }
                }
                if let Some(p) = self.interior(lat, depth, s, rise) {
                    emit(sink, [x, y, z], p, site);
                } else {
                    sink.put([x, y, z], kk.air);
                }
            }
            if s == 0 && step == Some(4) {
                sink.put([x, self.floor_y + FH, z], kk.oak_planks);
            }
        }
        self.roof_column(x, z, wall_col, sink);
    }

    /// Exterior walls: corner posts, window bands and the front door.
    fn wall_block(&self, x: i32, z: i32, lat: i32, depth: i32, rise: i32, storey: i32) -> Blk {
        let kk = k();
        let f = self.fp();
        let corner = (x == f.min_x || x == f.max_x) && (z == f.min_z || z == f.max_z);
        if corner {
            return if self.h.style == HouseStyle::ModernVilla { kk.white_concrete } else { kk.stripped_spruce_log };
        }
        if storey == 0 && depth == 0 && lat == 0 {
            return match rise {
                1 => kk.door(1, self.h.door, false, false),
                2 => kk.door(1, self.h.door, true, false),
                3 => kk.air,
                _ => self.wall,
            };
        }
        let along = if x == f.min_x || x == f.max_x { z - f.min_z } else { x - f.min_x };
        let near_door = storey == 0 && depth == 0 && lat.abs() <= 1;
        let window = (2..=3).contains(&rise) && along.rem_euclid(4) != 0 && !near_door;
        if window {
            return self.glass;
        }
        if rise == 4 && self.h.style != HouseStyle::ModernVilla {
            return kk.stripped_spruce_wood;
        }
        self.wall
    }

    /// Interior furnishing at a storey's `rise`.
    fn interior(&self, lat: i32, depth: i32, storey: i32, rise: i32) -> Option<Put> {
        let kk = k();
        let (lmin, lmax, back) = self.extent();
        // Partition walls between the hallway (lat -1..1) and the rooms, with doorways.
        if lat == -2 || lat == 2 {
            if lat >= lmax || lat <= lmin {
                return None;
            }
            let doorway = (2..=3).contains(&depth) && rise <= 2;
            return Some(if doorway { kk.air.into() } else { kk.oak_planks.into() });
        }
        if lat.abs() <= 1 {
            // Hallway: ceiling lights, a runner, and the house chest at its far end.
            if rise == 4 && lat == 0 && depth % 6 == 3 {
                return Some(kk.light(self.h.door).into());
            }
            let top = storey == self.storeys() - 1;
            if top && rise == 1 && lat == -1 && depth == back - 1 {
                return Some(Put::with(face(kk.chest, self.h.door), BE_CHEST));
            }
            if rise == 1 && lat == 0 && self.stair_step(1, depth).is_none() && depth >= 1 {
                return Some(kk.red_carpet.into());
            }
            return None;
        }
        // A room either side.
        let left = lat < 0;
        let room = self.room(storey, left)?;
        let lay = room_layout(self, &room)?;
        let (q, r) = room.qr(lat, depth);
        if rise == 4 && q == (room.q_len() + 1) / 2 && r == (room.r_len() + 1) / 2 {
            return Some(kk.light(self.h.door).into());
        }
        if let Some(p) = lay.at(q, r, rise) {
            return Some(p);
        }
        None
    }

    /// What a room is: by storey and side.
    fn room(&self, storey: i32, left: bool) -> Option<HRoom> {
        let (lmin, lmax, back) = self.extent();
        let kind = match (storey, left, self.storeys()) {
            (0, true, _) => HKind::Kitchen,
            (0, false, 2) => HKind::Living,
            (0, false, _) => HKind::Bedroom,
            (_, true, _) => HKind::Bedroom,
            _ => HKind::Bathroom,
        };
        // Lat span of the room interior.
        let (a, b) = if left { (lmin + 1, -3) } else { (3, lmax - 1) };
        if b < a {
            return None;
        }
        Some(HRoom { kind, storey, left, lat_a: a, lat_b: b, d0: 1, d1: back - 1 })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HKind {
    Kitchen,
    Living,
    Bedroom,
    Bathroom,
}

/// A room: q runs along depth (from the front), r inward from the hallway wall.
#[derive(Clone, Copy, Debug)]
struct HRoom {
    kind: HKind,
    storey: i32,
    left: bool,
    lat_a: i32,
    lat_b: i32,
    d0: i32,
    d1: i32,
}

impl HRoom {
    /// (q, r) of a house cell: q along depth (1 at the front), r away from the hallway.
    fn qr(&self, lat: i32, depth: i32) -> (i32, i32) {
        let q = depth - self.d0 + 1;
        let r = if self.left { self.lat_b - lat + 1 } else { lat - self.lat_a + 1 };
        (q, r)
    }

    fn q_len(&self) -> i32 {
        self.d1 - self.d0 + 1
    }

    fn r_len(&self) -> i32 {
        self.lat_b - self.lat_a + 1
    }
}

/// The room's furniture, cached per house and room.
fn room_layout(h: &House, room: &HRoom) -> Option<Arc<Layout>> {
    type Key = (u64, u8);
    static CACHE: OnceLock<Memo<Key, Option<Arc<Layout>>>> = OnceLock::new();
    let memo = CACHE.get_or_init(|| Memo::new(4096));
    let key = (h.h.hash, (room.storey as u8) << 1 | room.left as u8);
    memo.get_or_compute(key, || lay_out(h, room).map(Arc::new))
}

fn lay_out(h: &House, room: &HRoom) -> Option<Layout> {
    let (w, d) = (room.q_len(), room.r_len());
    if w < 3 || d < 3 {
        return None;
    }
    // q runs towards the back of the house, r away from the hallway.
    let side = h.in_dir();
    let in_ = if room.left { h.lat_dir().opposite() } else { h.lat_dir() };
    // Keep the doorway (q 2..3 at r 1) and the run up to it clear.
    let open = |q: i32, r: i32, _y: i32| !(r <= 2 && (1..=4).contains(&q));
    let mut f = Fitter { l: Layout::new(w, d, 3, side, in_), open: &open };
    let seed = mix64(h.h.hash ^ 0x484F_5553_4546_5552 ^ ((room.storey as u64) << 8 | room.left as u64));
    let mid = (w + 1) / 2;
    match room.kind {
        HKind::Kitchen => {
            // Kitchen run on the far wall, a table with chairs in the middle, shelves by the front.
            let run = [Piece::Refrigerator, Piece::BaseCabinet, Piece::StoveOven, Piece::BaseCabinet, Piece::KitchenSink, Piece::BaseCabinet];
            let start = (w - run.len() as i32).max(0) / 2 + 1;
            for (i, p) in run.iter().enumerate() {
                f.back(*p, start + i as i32);
            }
            for i in [1, 2, 4, 5] {
                let q = start + i;
                let out = f.out();
                let r = d - f.l.span_r(Piece::WallCabinet, out) + 1;
                f.put_at(Piece::WallCabinet, out, q, r, 3, 0);
            }
            let (tq, tr) = (mid, (d + 1) / 2);
            if f.put(Piece::KitchenTable, side, tq, tr) {
                f.put(Piece::KitchenChair, side.opposite(), tq - 1, tr);
                f.put(Piece::KitchenChair, side, tq + 2, tr);
            }
            f.right_wall(Piece::HouseplantTall, 2);
            f.put(Piece::BookshelfFull, side, 1, d);
        }
        HKind::Living => {
            let out = f.out();
            f.back(Piece::TvStand, mid - 1);
            let sofa_r = (d - 4).max(3);
            f.sofa(in_, mid - 1, sofa_r.min(d - 2).max(1), 3);
            f.put(Piece::CoffeeTable, in_, mid - 1, (sofa_r + 1).min(d - 1));
            f.put(Piece::HomeRug, in_, mid - 1, (sofa_r + 1).min(d - 1));
            f.put(Piece::FloorLamp, out, mid + 3, d - 1);
            f.right_wall(Piece::BookshelfFull, 2);
            f.right_wall(Piece::BookshelfFull, 3);
            f.left_wall(Piece::HouseplantTall, d - 1);
            f.put(Piece::Armchair, side, 1, (d + 1) / 2 + 2);
            for r in 4..d - 1 {
                f.right_wall(Piece::BookshelfHalf, r);
            }
        }
        HKind::Bedroom => {
            let bed_q = mid;
            if f.back(Piece::DoubleBed, bed_q) {
                f.back_look(Piece::BedsideLamp, bed_q - 1, 1);
                f.back_look(Piece::BedsideLamp, bed_q + 2, 1);
            } else {
                f.back(Piece::SingleBed, bed_q);
            }
            f.put_at(Piece::HomeRug, in_, bed_q, (d - 3).max(1), 1, (seed % 3) as usize);
            f.right_wall(Piece::Wardrobe, 2);
            f.left_wall(Piece::Dresser, d - 1);
            f.right_wall(Piece::HouseplantSmall, d - 1);
        }
        HKind::Bathroom => {
            f.back(Piece::Bathtub, w - 2);
            f.back(Piece::Toilet, 2);
            f.right_wall(Piece::BathroomVanity, (w + 1) / 2);
            f.left_wall(Piece::WashingMachine, d - 1);
            f.right_wall(Piece::HouseplantSmall, 1);
        }
    }
    (!f.l.is_empty()).then_some(f.l)
}

impl House<'_> {
    /// The roof over a footprint column: gable stairs, villa deck, chimney.
    fn roof_column(&self, x: i32, z: i32, wall_col: bool, sink: &mut dyn BlockSink) {
        let kk = k();
        let f = *self.fp();
        let top = self.top;
        sink.put([x, top, z], if wall_col { self.wall } else { kk.oak_planks });
        if self.h.style == HouseStyle::ModernVilla {
            let (cx, cz) = f.centre();
            let sky = (x - cx).abs() <= 2 && (z - cz).abs() <= 2;
            sink.put([x, top, z], if sky { kk.light_blue_glass } else { kk.smooth_quartz });
            if wall_col {
                sink.put([x, top + 1, z], kk.white_concrete);
            }
            return;
        }
        // Ridge along Z: the roof slopes towards the west and east walls.
        let dist = (x - f.min_x).min(f.max_x - x);
        let rise = 1 + dist.min(3);
        let gable = z == f.min_z || z == f.max_z;
        if gable {
            for y in top + 1..top + rise {
                sink.put([x, y, z], self.wall);
            }
        }
        if dist >= 3 {
            sink.put([x, top + rise, z], self.roof);
            if self.h.style == HouseStyle::GablePorch && x == f.centre().0 {
                sink.put([x, top + rise, z], kk.dark_oak_planks);
                sink.put([x, top + rise + 1, z], kk.dark_oak_slab);
            }
        } else {
            let facing = if x - f.min_x <= f.max_x - x { Dir::East } else { Dir::West };
            sink.put([x, top + rise, z], face(self.roof_stairs, facing));
        }
        // A three-high brick chimney.
        if x == f.min_x + 2 && z == f.min_z + 2 {
            for y in top + 1..=top + rise + 3 {
                sink.put([x, y, z], kk.bricks);
            }
        }
    }

    /// A yard column: grass, the driveway, hedges, porch, pond, garage and flowers.
    fn yard_column(&self, x: i32, z: i32, sink: &mut dyn BlockSink) {
        let kk = k();
        let p = self.h.parcel;
        let base = self.h.base_y;
        let (lat, depth) = self.frame(x, z);
        let seed = self.h.hash;
        sink.put([x, base, z], kk.grass_block);
        // The driveway from the door to the parcel edge (depth < 0 is in front).
        let drive = depth < 0 && lat.abs() <= 1;
        if drive {
            sink.put([x, base, z], kk.stone_bricks);
            if depth == -1 && lat == 0 {
                sink.put([x, base + 1, z], kk.oak_slab);
            }
        }
        // Porch canopy for the porch style.
        if self.h.style == HouseStyle::GablePorch && (-3..=-1).contains(&depth) && lat.abs() <= 3 {
            sink.put([x, base + 1, z], if drive && depth == -1 && lat == 0 { kk.oak_slab } else { kk.oak_planks });
            if lat.abs() == 3 && depth == -3 {
                for y in base + 2..=base + 4 {
                    sink.put([x, y, z], kk.oak_fence);
                }
            }
            sink.put([x, base + 5, z], kk.dark_oak_slab);
            return;
        }
        if drive {
            return;
        }
        // Hedges on the parcel edges, with a gap every 7.
        let edge = x == p.min_x || x == p.max_x || z == p.min_z || z == p.max_z;
        if edge {
            let along = if x == p.min_x || x == p.max_x { z } else { x };
            if along.rem_euclid(7) != 3 {
                sink.put([x, base + 1, z], kk.oak_leaves);
            }
            return;
        }
        let (lmin, lmax, _) = self.extent();
        // Pond: 4x3 in the front-left yard.
        if seed & 8 != 0 {
            let (pl, pd) = (lmin + 1, -6);
            if (pl..pl + 4).contains(&lat) && (pd..pd + 3).contains(&depth) && p.contains(x, z) {
                let rim = lat == pl || lat == pl + 3 || depth == pd || depth == pd + 2;
                sink.put([x, base, z], if rim { kk.stone_bricks } else { kk.water });
                return;
            }
        }
        // Garage: 5 wide, 7 deep, beside the house on the right when the yard allows.
        if seed & 16 != 0 {
            let gl = lmax + 2;
            let (gx, gz) = self.world(gl + 4, 6);
            if p.inset(1).contains(gx, gz) && (gl..=gl + 4).contains(&lat) && (0..=6).contains(&depth) {
                let wall = lat == gl || lat == gl + 4 || depth == 6;
                let door = depth == 0 && (gl + 1..=gl + 3).contains(&lat);
                sink.put([x, base, z], kk.smooth_stone);
                for y in base + 1..=base + 3 {
                    sink.put([x, y, z], if wall || depth == 0 && !door { kk.stone_bricks } else { kk.air });
                }
                sink.put([x, base + 4, z], kk.stone_brick_slab);
                return;
            }
        }
        // Flower grid along the front.
        if seed & 32 != 0 && depth < -2 && lat.rem_euclid(3) == 0 && depth.rem_euclid(3) == 0 {
            sink.put([x, base + 1, z], if (lat + depth).rem_euclid(2) == 0 { kk.poppy } else { kk.dandelion });
        }
    }
}
