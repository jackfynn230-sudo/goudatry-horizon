//! Room kinds and their furniture (spec §4.4 "Room kinds", "Furniture per room
//! kind"; Java `MetropolitanRoomPlan` furnishing).
//!
//! Multi-block `goudatry:city_*` pieces are laid out once per room by
//! [`pieces`] (cached by the room's world origin and floor, so a room split across
//! chunks agrees); single blocks fill in afterwards through [`furnish`].

use std::sync::{Arc, OnceLock};

use super::bkeys::{face, k, run, Put, BE_BED};
use super::fixture_layout::{Fitter, Layout, Piece};
use super::rooms::{Room, Use};
use crate::city::blocks::Blk;
use crate::city::hash::mix64;
use crate::city::types::Dir;
use crate::terrain::memo::Memo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    OpenOffice,
    Meeting,
    Manager,
    Bedroom,
    Living,
    Kitchen,
    HotelRoom,
    ShopUnit,
    Cafe,
    Dining,
    ProKitchen,
    Lounge,
    Mailroom,
    Laundry,
    Storage,
    Classroom,
    Lab,
    PlantRoom,
    Ward,
    Exam,
    Gallery,
    Cells,
    Courtroom,
    Bunk,
    Gear,
    Stacks,
    Reading,
}

/// The room kind (`roll = (hash>>>20) % 100`); `role` is the apartment unit role or -1.
pub fn kind(use_: Use, floor: i32, role: i32, hash: u64) -> Kind {
    let roll = ((hash >> 20) % 100) as i32;
    if floor == 0 {
        return match use_ {
            Use::Apartment | Use::Penthouse => match roll {
                0..=29 => Kind::Lounge,
                30..=49 => Kind::Mailroom,
                50..=74 => Kind::Laundry,
                _ => Kind::Storage,
            },
            Use::Office | Use::Hotel => match roll {
                0..=29 => Kind::Lounge,
                30..=54 => Kind::Cafe,
                55..=79 => Kind::ShopUnit,
                _ => Kind::Meeting,
            },
            Use::Shop => Kind::ShopUnit,
            Use::Restaurant => if roll < 70 { Kind::Dining } else { Kind::ProKitchen },
            Use::Hospital => if roll < 50 { Kind::Lounge } else { Kind::Exam },
            Use::Police => if roll < 60 { Kind::OpenOffice } else { Kind::Lounge },
            Use::FireStation => Kind::Gear,
            Use::Gallery => Kind::Gallery,
            Use::Library => if roll < 60 { Kind::Stacks } else { Kind::Reading },
            Use::Courthouse => if roll < 50 { Kind::Lounge } else { Kind::Meeting },
            Use::Classroom | Use::Lab | Use::Utility | Use::Warehouse => if roll < 50 { Kind::Lounge } else { Kind::Storage },
        };
    }
    match use_ {
        Use::Office => match roll {
            0..=49 => Kind::OpenOffice,
            50..=79 => Kind::Meeting,
            _ => Kind::Manager,
        },
        Use::Apartment | Use::Penthouse => match role {
            0 => Kind::Bedroom,
            1 => Kind::Living,
            _ => Kind::Kitchen,
        },
        Use::Hotel => Kind::HotelRoom,
        Use::Shop => Kind::ShopUnit,
        Use::Restaurant => if roll < 70 { Kind::Dining } else { Kind::ProKitchen },
        Use::Classroom => Kind::Classroom,
        Use::Lab => if roll < 70 { Kind::Lab } else { Kind::OpenOffice },
        Use::Utility => if roll < 70 { Kind::PlantRoom } else { Kind::Storage },
        Use::Hospital => if roll < 60 { Kind::Ward } else { Kind::Exam },
        Use::Gallery => Kind::Gallery,
        Use::Police => match roll {
            0..=29 => Kind::Cells,
            30..=79 => Kind::OpenOffice,
            _ => Kind::Meeting,
        },
        Use::FireStation => match roll {
            0..=59 => Kind::Bunk,
            60..=79 => Kind::Kitchen,
            _ => Kind::Lounge,
        },
        Use::Courthouse => match roll {
            0..=49 => Kind::Courtroom,
            50..=74 => Kind::Meeting,
            _ => Kind::Manager,
        },
        Use::Library => if roll < 60 { Kind::Stacks } else { Kind::Reading },
        Use::Warehouse => Kind::Storage,
    }
}

pub fn carpeted(kind: Kind) -> bool {
    matches!(kind, Kind::Bedroom | Kind::HotelRoom | Kind::Manager | Kind::OpenOffice | Kind::Living | Kind::Lounge | Kind::Reading)
}

pub fn carpet(kind: Kind, hash: u64) -> Blk {
    let kk = k();
    match kind {
        Kind::OpenOffice => kk.light_gray_carpet,
        Kind::Manager => kk.gray_carpet,
        _ => [kk.red_carpet, kk.blue_carpet, kk.brown_carpet, kk.cyan_carpet, kk.green_carpet, kk.light_gray_carpet][((hash >> 13) % 6) as usize],
    }
}

// ---- Furnishing-pack pieces -----------------------------------------------------

fn furnished(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Bedroom
            | Kind::Living
            | Kind::Kitchen
            | Kind::HotelRoom
            | Kind::Lounge
            | Kind::ShopUnit
            | Kind::OpenOffice
            | Kind::Meeting
            | Kind::Manager
            | Kind::Classroom
            | Kind::Laundry
            | Kind::Ward
            | Kind::Exam
            | Kind::Cells
            | Kind::Gear
    )
}

/// A room's identity: its world origin column, floor, and packed size and frame.
type RoomKey = (i32, i32, i32, u32);

fn dir_bits(d: Dir) -> u32 {
    match d {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
    }
}

/// The multi-block pieces of this room, laid out once for the whole room, or `None`
/// for room kinds that keep single blocks.
pub fn pieces(kind: Kind, o: &Room) -> Option<Arc<Layout>> {
    if !furnished(kind) {
        return None;
    }
    static LAYOUTS: OnceLock<Memo<RoomKey, Option<Arc<Layout>>>> = OnceLock::new();
    let memo = LAYOUTS.get_or_init(|| Memo::new(8192));
    let (ox, oz) = o.origin();
    let packed = (o.w as u32 & 0xFF) | (o.d as u32 & 0xFF) << 8 | dir_bits(o.side) << 16 | dir_bits(o.in_) << 18 | (kind as u32) << 20;
    memo.get_or_compute((ox, oz, o.floor_rel, packed), || lay_out(kind, o).map(Arc::new))
}

fn lay_out(kind: Kind, o: &Room) -> Option<Layout> {
    let open = |q: i32, r: i32, y: i32| !(y <= 2 && reserved(o, q, r)) && o.open_cell(q, r, y);
    let mut l = Fitter { l: Layout::new(o.w, o.d, 3, o.side, o.in_), open: &open };
    match kind {
        Kind::Bedroom => bedroom_pieces(&mut l, o),
        Kind::Living => living_pieces(&mut l, o),
        Kind::Kitchen => kitchen_pieces(&mut l, o),
        Kind::HotelRoom => hotel_pieces(&mut l, o),
        Kind::Lounge => lounge_pieces(&mut l, o),
        Kind::ShopUnit => shop_pieces(&mut l, o),
        Kind::OpenOffice => office_pieces(&mut l, o),
        Kind::Meeting => {
            let out = l.out();
            l.put_at(Piece::WallWhiteboard, out, (o.w - 3) / 2 + 1, o.d, 2, 0);
        }
        Kind::Manager => {
            for q in 1..=o.w {
                if q != o.door_q {
                    l.back(Piece::BookshelfFull, q);
                }
            }
        }
        Kind::Classroom => {
            let boards = ((o.w - 2) / 3).max(1);
            let first = (o.w - boards * 3) / 2 + 1;
            let out = l.out();
            for i in 0..boards {
                l.put_at(Piece::WallWhiteboard, out, first + i * 3, o.d, 2, 0);
            }
        }
        Kind::Laundry => {
            for q in 1..=o.w {
                l.back(Piece::WashingMachine, q);
            }
        }
        Kind::Ward => {
            let mut q = 2;
            while q <= o.w {
                if l.back(Piece::HospitalBed, q) {
                    l.back(Piece::HeartMonitor, q - 1);
                }
                q += 3;
            }
        }
        Kind::Exam => {
            if l.back(Piece::HospitalBed, o.w) {
                l.back(Piece::HeartMonitor, o.w - 1);
            }
        }
        Kind::Cells => {
            if !l.back(Piece::CellBench, 1) {
                l.back(Piece::CellBench, 2);
            }
            l.back(Piece::Toilet, o.w);
        }
        Kind::Gear => {
            let mut q = 1;
            while q + 1 <= o.w {
                l.back(Piece::FireGearRack, q);
                q += 3;
            }
        }
        _ => return None,
    }
    (!l.l.is_empty()).then_some(l.l)
}

/// Pieces stay out of doorways and the aisle from the door.
fn reserved(o: &Room, q: i32, r: i32) -> bool {
    if o.corridor_door {
        let in_door = if o.wide_opening { (q - o.door_q).abs() <= 1 } else { q == o.door_q };
        if in_door && r <= 2 {
            return true;
        }
        if !o.wide_opening && q == o.door_q && r < o.d {
            return true;
        }
    }
    r == o.opening_depth && (o.left_opening && q <= 2 || o.right_opening && q >= o.w - 1)
}

fn rug(hash: u64) -> usize {
    ((hash >> 45) % 3) as usize
}

/// A bed with its headboard on the far wall and a lamp table either side; its first column.
fn bed_pieces(l: &mut Fitter, o: &Room, wide: bool) -> Option<i32> {
    let bed = if wide { Piece::DoubleBed } else { Piece::SingleBed };
    let width = bed.width();
    let centre = (o.w - width) / 2 + 1;
    for shift in [0, 1, -1, 2, -2] {
        let q = centre + shift;
        if !l.back(bed, q) {
            continue;
        }
        l.back(Piece::BedsideLamp, q - 1);
        l.back(Piece::BedsideLamp, q + width);
        return Some(q);
    }
    if wide { bed_pieces(l, o, false) } else { None }
}

fn bedroom_pieces(l: &mut Fitter, o: &Room) {
    let bed_q = bed_pieces(l, o, o.w >= 4);
    if let Some(bq) = bed_q {
        if o.d >= 5 {
            let out = l.out();
            if !l.put_at(Piece::HomeRug, out, bq, o.d - 3, 1, rug(o.hash)) {
                l.put_at(Piece::HomeRug, out, bq - 1, o.d - 3, 1, rug(o.hash));
            }
        }
    }
    if !l.left_wall(Piece::Wardrobe, 1) {
        l.right_wall(Piece::Wardrobe, 1);
    }
    if !l.near(Piece::Dresser, o.w - 1) && !l.near(Piece::Dresser, 2) {
        l.right_wall(Piece::Dresser, 2);
    }
    if !l.near(Piece::HouseplantTall, o.w) {
        l.near(Piece::HouseplantTall, 1);
    }
}

fn living_pieces(l: &mut Fitter, o: &Room) {
    let length = (if o.w >= 8 { 4 } else { 3 }).min(o.w - 2);
    let mut sofa_q = None;
    for shift in [0, 1, -1] {
        let q = (o.w - length) / 2 + 1 + shift;
        let out = l.out();
        if length >= 2 && l.sofa(out, q, o.d, length) {
            sofa_q = Some(q);
            break;
        }
    }
    if let Some(sq) = sofa_q {
        let lamp_right = o.hash & 0x80 != 0;
        let lamp_q = if lamp_right { sq + length } else { sq - 1 };
        let plant_q = if lamp_right { sq - 1 } else { sq + length };
        l.back(Piece::FloorLamp, lamp_q);
        l.back(Piece::HouseplantTall, plant_q);
        let table_q = sq + (length - 2) / 2;
        let out = l.out();
        if o.d >= 5 {
            if o.hash & 0x100 != 0 {
                l.put_at(Piece::HomeRug, out, table_q, o.d - 2, 1, rug(o.hash));
            } else {
                l.put(Piece::CoffeeTable, out, table_q, o.d - 2);
            }
        }
        if o.d >= 4 {
            for shift in [0, 1, -1, 2, -2] {
                if l.near(Piece::TvStand, table_q + shift) {
                    break;
                }
            }
        }
    }
    if !l.left_wall(Piece::BookshelfFull, 1) {
        l.right_wall(Piece::BookshelfFull, 1);
    }
    if o.hash & 0x200 != 0 && o.d >= 6 && !l.left_wall(Piece::Armchair, o.d - 2) {
        l.right_wall(Piece::Armchair, o.d - 2);
    }
}

fn kitchen_pieces(l: &mut Fitter, o: &Room) {
    // A fitted run along the far wall from the fridge: cabinet, sink, cabinet, stove, cabinets.
    let from_left = o.hash & 0x400 != 0;
    let fridge_q = if from_left { 1 } else { o.w };
    let step = if from_left { 1 } else { -1 };
    l.back(Piece::Refrigerator, fridge_q);
    let mut plant = false;
    let out = l.out();
    for i in 1..o.w {
        let q = fridge_q + step * i;
        let unit = match i {
            2 => Piece::KitchenSink,
            4 => Piece::StoveOven,
            _ => Piece::BaseCabinet,
        };
        if !l.back(unit, q) {
            continue;
        }
        if unit != Piece::StoveOven {
            l.put_at(Piece::WallCabinet, out, q, o.d, 3, 0);
        }
        if unit == Piece::BaseCabinet && !plant && i >= 3 {
            plant = l.put_at(Piece::HouseplantSmall, out, q, o.d, 2, 0);
        }
    }
    let (table_q, table_r) = ((o.w + 1) / 2, o.d - 2);
    if o.d >= 4 && l.put(Piece::KitchenTable, out, table_q, table_r) {
        let (left, right, in_) = (l.left(), l.right(), l.in_());
        l.put(Piece::KitchenChair, left, table_q - 1, table_r);
        l.put(Piece::KitchenChair, right, table_q + 1, table_r);
        l.put(Piece::KitchenChair, in_, table_q, table_r - 1);
    }
}

fn hotel_pieces(l: &mut Fitter, o: &Room) {
    bed_pieces(l, o, o.w >= 4);
    // An en-suite corner by the door, and the wardrobe across from it.
    if o.door_q <= (o.w + 1) / 2 {
        l.left_wall(Piece::Toilet, 1);
        l.left_wall(Piece::BathroomVanity, 2);
        l.right_wall(Piece::Wardrobe, 1);
    } else {
        l.right_wall(Piece::Toilet, 1);
        l.right_wall(Piece::BathroomVanity, 2);
        l.left_wall(Piece::Wardrobe, 1);
    }
}

fn lounge_pieces(l: &mut Fitter, o: &Room) {
    let reception = o.floor == 0 && matches!(o.use_, Use::Office | Use::Hotel | Use::Hospital | Use::Police | Use::Courthouse);
    let out = l.out();
    if reception && o.w >= 6 && o.d >= 4 {
        for shift in [0, 1, -1] {
            if l.put(Piece::LobbyReceptionDesk, out, (o.w - 4) / 2 + 1 + shift, o.d - 2) {
                break;
            }
        }
        l.near(Piece::WaitingChairs, 1);
        l.near(Piece::WaitingChairs, o.w - 2);
        l.back(Piece::HouseplantTall, 1);
        l.back(Piece::HouseplantTall, o.w);
        l.left_wall(Piece::VendingMachine, 3);
        l.right_wall(Piece::WaterCooler, 3);
        return;
    }
    if o.d >= 5 {
        let base = if o.d >= 6 { 3 } else { 2 };
        let (in_, left, right) = (l.in_(), l.left(), l.right());
        for shift in [0, 1, -1, 2, -2] {
            let q = o.mid - 1 + shift;
            if !l.sofa(in_, q, base, 3) {
                continue;
            }
            l.put(Piece::CoffeeTable, out, q, base + 1);
            l.sofa(out, q, base + 2, 3);
            l.put(Piece::Armchair, left, q - 1, base + 1);
            l.put(Piece::Armchair, right, q + 3, base + 1);
            break;
        }
    }
    l.back(Piece::HouseplantTall, 1);
    l.back(Piece::HouseplantTall, o.w);
    if o.d >= 6 {
        l.back(Piece::FloorLamp, o.mid);
    }
}

fn shop_pieces(l: &mut Fitter, o: &Room) {
    let style = (o.hash >> 37) % 4;
    let counter_row = (o.d - 1).max(2);
    let out = l.out();
    if style <= 1 {
        // Grocery aisles either side of a central aisle from the door.
        let mut r = 3;
        while r <= counter_row - 2 {
            l.put(Piece::GroceryAisleShelf, out, 1, r);
            l.put(Piece::GroceryAisleShelf, out, o.w - 2, r);
            if o.w >= 12 {
                l.put(Piece::GroceryAisleShelf, out, o.mid - 1, r);
            }
            r += 3;
        }
    } else if style == 2 {
        // Clothes: racks down both side walls and one facing the door.
        l.left_wall(Piece::ClothingRack, 2);
        l.right_wall(Piece::ClothingRack, 2);
        if counter_row >= 5 {
            l.put(Piece::ClothingRack, out, o.mid - 1, 3);
        }
    }
    if o.hash & 0x800 != 0 && !l.near(Piece::Atm, 1) {
        l.near(Piece::Atm, o.w);
    }
}

fn office_pieces(l: &mut Fitter, o: &Room) {
    let copier_left = o.hash & 0x1000 != 0;
    if !l.back(Piece::OfficeCopier, if copier_left { 1 } else { o.w - 1 }) {
        l.back(Piece::OfficeCopier, if copier_left { 2 } else { o.w - 2 });
    }
    if !l.back(Piece::WaterCooler, if copier_left { o.w } else { 1 }) {
        l.back(Piece::WaterCooler, if copier_left { o.w - 1 } else { 2 });
    }
}

// ---- Single-block furniture -------------------------------------------------------

pub fn furnish(kind: Kind, o: &Room) -> Option<Put> {
    match kind {
        Kind::OpenOffice => open_office(o),
        Kind::Meeting => meeting(o),
        Kind::Manager => manager(o),
        Kind::Bedroom | Kind::Living | Kind::Kitchen | Kind::Lounge => None,
        Kind::HotelRoom => hotel_room(o),
        Kind::ShopUnit => shop(o),
        Kind::Cafe => cafe(o),
        Kind::Dining => dining(o),
        Kind::ProKitchen => pro_kitchen(o),
        Kind::Mailroom => mailroom(o),
        Kind::Laundry => laundry(o),
        Kind::Storage => storage(o),
        Kind::Classroom => classroom(o),
        Kind::Lab => lab(o),
        Kind::PlantRoom => plant_room(o),
        Kind::Ward => ward(o),
        Kind::Exam => exam(o),
        Kind::Gallery => gallery(o),
        Kind::Cells => cells(o),
        Kind::Courtroom => courtroom(o),
        Kind::Bunk => bunk(o),
        Kind::Gear => gear(o),
        Kind::Stacks => stacks(o),
        Kind::Reading => reading(o),
    }
}

fn f(b: Blk, d: Dir) -> Option<Put> {
    Some(face(b, d).into())
}

fn b(b: Blk) -> Option<Put> {
    Some(b.into())
}

fn open_office(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d {
        if o.within == 1 && (o.q == 1 || o.q == o.w) {
            return f(kk.filing_cabinet, o.out());
        }
        if o.within == 1 && o.free(o.q) {
            return b(kk.smooth_quartz_slab);
        }
        return (o.within == 2 && o.q == o.mid).then(|| kk.plant(o.hash).into());
    }
    if !o.free(o.q) || o.r < 2 || o.r > o.d - 1 {
        return None;
    }
    let phase = (o.r - 2) % 4;
    if o.within == 1 {
        return match phase {
            0 => f(kk.desk, o.in_),
            1 => f(kk.task_chair, o.out()),
            2 if o.r < o.d - 1 => f(kk.task_chair, o.in_),
            3 => f(kk.desk, o.out()),
            _ => None,
        };
    }
    if o.within == 2 && o.q & 1 == 1 {
        if phase == 0 {
            return f(kk.monitor, o.in_);
        }
        if phase == 3 {
            return f(kk.monitor, o.out());
        }
    }
    None
}

fn meeting(o: &Room) -> Option<Put> {
    let kk = k();
    let table_a = ((o.d + 1) / 2).max(2);
    let table_b = table_a + 1;
    let span = o.q >= 2 && o.q <= o.w - 1;
    if o.within == 1 {
        if span && (o.r == table_a || o.r == table_b) && table_b <= o.d - 1 {
            return b(kk.smooth_quartz_slab);
        }
        if span && o.free(o.q) && o.r == table_a - 1 {
            return f(kk.dining_chair, o.in_);
        }
        if span && o.r == table_b + 1 && o.r <= o.d {
            return f(kk.dining_chair, o.out());
        }
        if o.r == o.d && (o.q == 1 || o.q == o.w) {
            return b(kk.plant(o.hash));
        }
    }
    if o.within == 2 && o.r == o.d && o.q == o.mid {
        return f(kk.monitor, o.out());
    }
    None
}

fn manager(o: &Room) -> Option<Put> {
    let kk = k();
    let desk_row = (o.d - 2).max(2);
    if o.r == o.d && o.within <= 2 && o.q != o.door_q {
        return b(kk.bookshelf);
    }
    if o.within == 1 {
        if o.r == desk_row && (o.q - o.mid).abs() <= 1 {
            return f(kk.desk, o.in_);
        }
        if o.r == desk_row + 1 && o.q == o.mid && o.r < o.d {
            return f(kk.task_chair, o.out());
        }
        if o.r == desk_row - 1 && (o.q - o.mid).abs() == 1 && o.free(o.q) {
            return f(kk.dining_chair, o.in_);
        }
        if o.r == 1 && (o.q == 1 || o.q == o.w) && o.q != o.door_q {
            return b(kk.plant(o.hash));
        }
    }
    if o.within == 2 && o.r == desk_row && o.q == o.mid {
        return f(kk.monitor, o.in_);
    }
    None
}

fn hotel_room(o: &Room) -> Option<Put> {
    let kk = k();
    let desk_q = if o.door_q <= 2 { o.w } else { 1 };
    if o.r == 2 && o.q == desk_q && o.within == 1 {
        return f(kk.desk, o.side.opposite());
    }
    if o.r == 2 && o.q == desk_q && o.within == 2 {
        return f(kk.monitor, o.side.opposite());
    }
    None
}

fn shop(o: &Room) -> Option<Put> {
    let kk = k();
    let counter_row = (o.d - 1).max(2);
    if o.within == 1 {
        if (o.q == 1 || o.q == o.w) && o.r >= 2 {
            return Some(if o.r & 1 == 0 { kk.barrel() } else { kk.oak_slab.into() });
        }
        if o.r == counter_row && o.q >= 2 && o.q <= o.w - 1 {
            return f(kk.counter, o.out());
        }
        if o.r == 3 && o.d >= 6 && (o.q - o.mid).abs() == 2 {
            return b(kk.oak_slab);
        }
    }
    if o.within == 2 {
        if o.r == counter_row && o.q == o.mid {
            return f(kk.cash_register, o.out());
        }
        if (o.q == 1 || o.q == o.w) && o.r >= 2 && o.r & 1 == 0 {
            return b(kk.oak_slab);
        }
    }
    None
}

fn cafe(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d {
        if o.within == 1 {
            return if o.q == 2 { Some(kk.smoker(o.out())) } else { f(kk.counter, o.out()) };
        }
        return (o.within == 2 && o.q == o.mid).then(|| face(kk.cash_register, o.out()).into());
    }
    if o.within != 1 || o.r < 2 || o.r > o.d - 2 || o.r & 1 != 0 {
        return None;
    }
    match (o.q - 2).rem_euclid(4) {
        1 => f(kk.restaurant_table, o.side),
        0 => f(kk.dining_chair, o.side),
        2 => f(kk.dining_chair, o.side.opposite()),
        _ => None,
    }
}

fn dining(o: &Room) -> Option<Put> {
    let kk = k();
    if o.within != 1 || o.q < 2 || o.q > o.w - 1 || !o.free(o.q) || o.r < 2 || o.r > o.d {
        return None;
    }
    match (o.r - 2) % 4 {
        0 => f(kk.booth_seat, o.in_),
        1 if o.r < o.d => b(kk.dark_oak_slab),
        2 => f(kk.booth_seat, o.out()),
        _ => None,
    }
}

fn pro_kitchen(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d && o.within == 1 {
        return match o.q.rem_euclid(3) {
            0 => Some(kk.smoker(o.out())),
            1 => f(kk.counter, o.out()),
            _ => b(kk.cauldron),
        };
    }
    if o.r == o.d && o.within == 3 {
        return b(kk.smooth_stone_slab_top);
    }
    if o.within == 1 && o.r == 3 && o.d >= 5 && o.q >= 2 && o.q <= o.w - 1 && o.free(o.q) {
        return b(kk.dark_oak_slab);
    }
    None
}

fn mailroom(o: &Room) -> Option<Put> {
    let kk = k();
    if (o.q == 1 || o.q == o.w) && o.within <= 2 && o.r >= 1 {
        return Some(kk.barrel_facing(if o.q == 1 { o.side } else { o.side.opposite() }));
    }
    if o.r == o.d && o.within == 1 && o.q == o.mid {
        return f(kk.desk, o.out());
    }
    None
}

fn laundry(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d && o.within == 1 {
        return Some(if o.q & 1 == 0 { kk.blast_furnace(o.out()) } else { kk.smoker(o.out()) });
    }
    if o.r == o.d && o.within == 2 && o.q & 1 == 0 {
        return b(kk.white_carpet);
    }
    if o.within == 1 && o.r == 3 && o.d >= 5 && (o.q - o.mid).abs() <= 1 {
        return b(kk.smooth_quartz_slab);
    }
    None
}

fn storage(o: &Room) -> Option<Put> {
    let kk = k();
    let rack = (o.q == 1 || o.q == o.w || o.r == o.d) && o.free(o.q);
    if !rack {
        return None;
    }
    let cell = mix64(o.hash ^ (o.q as u64).wrapping_mul(31) ^ (o.r as u64).wrapping_mul(131));
    match o.within {
        1 => Some(if cell & 1 == 0 { kk.barrel() } else { kk.crafting_table.into() }),
        2 => (cell & 6 != 0).then(|| kk.barrel()),
        _ => None,
    }
}

fn classroom(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d {
        if o.within == 1 && o.q == o.mid {
            return f(kk.desk, o.out());
        }
        if o.within == 1 && (o.q == 1 || o.q == o.w) {
            return b(kk.bookshelf);
        }
        return None;
    }
    if o.within != 1 || !o.free(o.q) || o.r < 2 || o.r > o.d - 1 || o.q < 2 || o.q > o.w - 1 {
        return None;
    }
    if o.r & 1 == 0 { f(kk.task_chair, o.in_) } else { f(kk.desk, o.out()) }
}

fn lab(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d {
        if o.within == 1 {
            return b(if o.q == o.w - 1 { kk.cauldron } else { kk.smooth_quartz });
        }
        return None;
    }
    if o.d >= 5 && (o.r == 3 || o.r == 4) && o.q >= 2 && o.q <= o.w - 1 && o.free(o.q) && o.within == 1 {
        return b(kk.smooth_quartz_slab);
    }
    None
}

fn plant_room(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d && o.q >= 1 && o.q <= o.w {
        if o.within <= 2 {
            return b(if o.q & 1 == 1 { kk.waxed_copper_block } else { kk.waxed_cut_copper });
        }
        if o.within == 3 && o.q & 1 == 1 {
            return b(kk.lightning_rod);
        }
    }
    if o.r == o.d - 1 && o.within == 1 && o.free(o.q) {
        return b(kk.yellow_carpet);
    }
    if o.r == 2 && o.q == o.w && o.within == 1 {
        return b(kk.redstone_lamp);
    }
    None
}

fn ward(o: &Room) -> Option<Put> {
    let kk = k();
    let slot = (o.q - 1).rem_euclid(3);
    if o.q >= 1 && o.q <= o.w && o.d >= 3 {
        if slot == 2 && o.r >= o.d - 1 && o.within <= 2 {
            return b(run(kk.white_pane_ns, matches!(o.in_, Dir::North | Dir::South)));
        }
        if slot == 0 && o.r == o.d && o.within == 1 {
            return b(kk.quartz_slab);
        }
    }
    if o.within == 1 && o.r == o.d - 2 && o.free(o.q) {
        return b(kk.light_blue_carpet);
    }
    None
}

fn exam(o: &Room) -> Option<Put> {
    let kk = k();
    if o.within == 1 {
        if o.r == o.d && o.q == 1 {
            return b(kk.cauldron);
        }
        if o.r == o.d && o.q == 2 {
            return b(kk.smooth_quartz_slab);
        }
        if o.r == 2 && o.q == o.mid && o.q != o.door_q {
            return f(kk.desk, o.in_);
        }
        if o.r == 3 && o.q == o.mid {
            return f(kk.task_chair, o.out());
        }
    }
    None
}

fn gallery(o: &Room) -> Option<Put> {
    let kk = k();
    let pedestal = (o.q - 2).rem_euclid(3) == 0 && (o.r - 2).rem_euclid(3) == 0 && o.q <= o.w - 1 && o.r <= o.d - 1 && o.r >= 2;
    if pedestal {
        if o.within == 1 {
            return b(kk.chiseled_quartz);
        }
        if o.within == 2 {
            let piece = mix64(o.hash ^ (o.q as u64).wrapping_mul(7) ^ (o.r as u64).wrapping_mul(13));
            return b([kk.amethyst_cluster, kk.potted_azalea, kk.lantern, kk.copper_block, kk.gold_block][(piece % 5) as usize]);
        }
    }
    if o.r == o.d && o.within == 1 {
        return b(kk.black_carpet);
    }
    None
}

fn cells(o: &Room) -> Option<Put> {
    let kk = k();
    let bars = (o.d - 3).max(2);
    let bars_state = run(kk.iron_bars_ns, matches!(o.in_, Dir::East | Dir::West));
    if o.r == bars {
        if o.q == o.mid && o.within <= 2 {
            return b(kk.door(4, o.in_, o.within == 2, false));
        }
        return b(bars_state);
    }
    if o.r == 1 && o.q == o.w && o.q != o.door_q && o.within == 1 {
        return f(kk.desk, o.side.opposite());
    }
    None
}

fn courtroom(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d {
        if o.within == 1 {
            return if o.q == o.mid { f(kk.task_chair, o.out()) } else { b(kk.dark_oak_planks) };
        }
        if o.within == 2 && o.q != o.mid {
            return b(kk.dark_oak_slab);
        }
        return None;
    }
    if o.within != 1 {
        return None;
    }
    if o.r == o.d - 1 && o.d >= 5 && (o.q == 2 || o.q == o.w - 1) {
        return b(kk.dark_oak_slab);
    }
    if o.r == o.d - 2 && o.d >= 6 && o.q != o.mid {
        let east_west = matches!(o.side, Dir::East | Dir::West);
        return b(if east_west { kk.dark_oak_fence_ew } else { kk.dark_oak_fence_ew.rotated(crate::city::types::Rot::R90) });
    }
    if o.r >= 2 && o.r <= o.d - 3 && o.q >= 2 && o.q <= o.w - 1 && o.q != o.mid && o.free(o.q) {
        return f(kk.spruce_stairs, o.out());
    }
    None
}

fn bunk(o: &Room) -> Option<Put> {
    let kk = k();
    if (o.q - 1).rem_euclid(2) == 0 && o.within == 1 && o.d >= 2 && o.free(o.q) {
        // Both halves must be inside the walls, or the bed would break.
        if o.r == o.d && o.open_cell(o.q, o.r - 1, 1) {
            return Some(Put::with(face(kk.red_bed_head, o.in_), BE_BED));
        }
        if o.r == o.d - 1 && o.open_cell(o.q, o.r + 1, 1) {
            return Some(Put::with(face(kk.red_bed_foot, o.in_), BE_BED));
        }
    }
    if o.r == 1 && (o.q == 1 || o.q == o.w) && o.q != o.door_q && o.within <= 2 {
        return b(kk.red_concrete);
    }
    None
}

fn gear(o: &Room) -> Option<Put> {
    let kk = k();
    if o.r == o.d && o.q & 1 == 0 && o.within <= 2 {
        return b(kk.red_concrete);
    }
    if o.r == o.d && o.within == 1 {
        return b(kk.cauldron);
    }
    if o.within == 1 && o.r == 3 && o.d >= 5 && o.free(o.q) && o.q >= 2 && o.q <= o.w - 1 {
        return b(kk.yellow_carpet);
    }
    None
}

fn stacks(o: &Room) -> Option<Put> {
    let kk = k();
    if o.q.rem_euclid(3) == 0 && o.q < o.w && o.r >= 2 && o.r <= o.d - 1 && o.within <= 3 {
        return b(kk.bookshelf);
    }
    if o.r == o.d && o.within <= 2 && o.free(o.q) {
        return b(kk.bookshelf);
    }
    None
}

fn reading(o: &Room) -> Option<Put> {
    let kk = k();
    let span = o.d >= 5 && o.q >= 2 && o.q <= o.w - 1 && o.free(o.q);
    if o.within == 1 && span && (o.r == 3 || o.r == 4) {
        return b(kk.smooth_quartz_slab);
    }
    if o.within == 1 && span && (o.r == 2 || o.r == 5) {
        return f(kk.dining_chair, if o.r == 2 { o.in_ } else { o.out() });
    }
    if o.within == 2 && o.d >= 5 && o.r == 3 && o.q.rem_euclid(3) == 1 {
        return b(kk.lantern);
    }
    if o.r == o.d && o.within <= 2 {
        return b(kk.bookshelf);
    }
    None
}
