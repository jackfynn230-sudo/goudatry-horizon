//! Multi-block furniture laid out in one room (spec §4.4 "Placement method";
//! Java `MetropolitanFixtureLayout`).
//!
//! A room is a grid of columns `q` (1..=w, along `side`) and `r` (1..=d, along
//! `in`, away from the wall the room is entered by), with heights `y` counted from
//! the floor (1 stands on it). A piece is accepted only if every cell it fills is
//! open and free, so pieces are never cut by a wall, a doorway or each other.
//!
//! Pieces are the `goudatry:city_*` furniture of spec §5.2 B. Each block names its
//! `facing` and, for multi-cell pieces, its `part` (`anchor` or `xN_yN_zN`, the
//! cell's offset from the anchor authored facing north); the anchor of a storage
//! piece carries the empty `goudatry:city_furniture_storage` block entity. Layouts
//! are cached per room (`room_kinds`), so a room split across chunks agrees.

use std::sync::OnceLock;

use super::bkeys::{blk, face, Put, BE_STORAGE};
use crate::city::blocks::Blk;
use crate::city::types::{Dir, Rot};

/// A furniture piece's size and cells (generated from the Java placement guide).
pub struct PieceDef {
    pub w: i32,
    pub d: i32,
    /// (x, y, z) offsets from the anchor, facing north; the anchor first.
    pub cells: &'static [(i32, i32, i32)],
    /// How many appearances (`lit`/`pattern` values) `names` holds.
    pub looks: usize,
    /// Whether the anchor holds a storage inventory.
    pub storage: bool,
    pub names: &'static [&'static str],
}

impl Piece {
    pub fn def(self) -> &'static PieceDef {
        &PIECES[self as usize]
    }

    pub fn width(self) -> i32 {
        self.def().w
    }

    pub fn depth(self) -> i32 {
        self.def().d
    }

    /// The handle of cell `i` in appearance `look`, facing north.
    fn handle(self, look: usize, i: usize) -> Blk {
        static HANDLES: OnceLock<Vec<Vec<Blk>>> = OnceLock::new();
        let all = HANDLES.get_or_init(|| PIECES.iter().map(|p| p.names.iter().map(|n| blk(n)).collect()).collect());
        let def = self.def();
        all[self as usize][(look.min(def.looks - 1)) * def.cells.len() + i]
    }

    /// The piece's blocks facing `front`: world offsets from the anchor and the block to put.
    pub fn placed(self, front: Dir, look: usize) -> impl Iterator<Item = ([i32; 3], Put)> {
        let def = self.def();
        let rot = super::bkeys::rot_to(front);
        def.cells.iter().enumerate().map(move |(i, &(x, y, z))| {
            let (wx, wz) = rot.to_world(x, z);
            let b = face(self.handle(look, i), front);
            let put = if i == 0 && def.storage { Put::with(b, BE_STORAGE) } else { Put::from(b) };
            ([wx, y, wz], put)
        })
    }
}

/// One placed block of a layout.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub q: i32,
    pub r: i32,
    pub y: i32,
    pub put: Put,
}

/// The pieces of one room.
pub struct Layout {
    pub w: i32,
    pub d: i32,
    pub max_y: i32,
    pub side: Dir,
    pub in_: Dir,
    cells: Vec<Placed>,
    /// Columns a floor-standing piece stands in: nothing else belongs in them.
    standing: Vec<(i32, i32)>,
}

impl Layout {
    pub fn new(w: i32, d: i32, max_y: i32, side: Dir, in_: Dir) -> Self {
        Self { w, d, max_y, side, in_, cells: Vec::new(), standing: Vec::new() }
    }

    pub fn out(&self) -> Dir {
        self.in_.opposite()
    }

    /// Faces away from the q = 1 wall.
    pub fn left(&self) -> Dir {
        self.side
    }

    /// Faces away from the q = w wall.
    pub fn right(&self) -> Dir {
        self.side.opposite()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The piece block at (q, r, y).
    pub fn at(&self, q: i32, r: i32, y: i32) -> Option<Put> {
        self.cells.iter().find(|c| c.q == q && c.r == r && c.y == y).map(|c| c.put)
    }

    /// Whether a floor-standing piece stands in this column.
    pub fn standing(&self, q: i32, r: i32) -> bool {
        self.standing.contains(&(q, r))
    }

    fn taken(&self, q: i32, r: i32, y: i32) -> bool {
        self.cells.iter().any(|c| c.q == q && c.r == r && c.y == y)
    }

    fn axis_x(d: Dir) -> bool {
        matches!(d, Dir::East | Dir::West)
    }

    /// Columns the piece spans along q when facing `front`.
    pub fn span_q(&self, piece: Piece, front: Dir) -> i32 {
        if Self::axis_x(front) == Self::axis_x(self.in_) { piece.width() } else { piece.depth() }
    }

    /// Columns the piece spans along r when facing `front`.
    pub fn span_r(&self, piece: Piece, front: Dir) -> i32 {
        if Self::axis_x(front) == Self::axis_x(self.in_) { piece.depth() } else { piece.width() }
    }

    /// Room-frame cells {q, r, dy} of the piece, near corner at (q_min, r_min), with its blocks.
    fn frame(&self, piece: Piece, front: Dir, q_min: i32, r_min: i32, look: usize) -> Vec<(i32, i32, i32, Put)> {
        let (sx, sz) = self.side.step();
        let (ix, iz) = self.in_.step();
        let local: Vec<(i32, i32, i32, Put)> = piece
            .placed(front, look)
            .map(|([x, y, z], put)| (x * sx + z * sz, x * ix + z * iz, y, put))
            .collect();
        let min_q = local.iter().map(|c| c.0).min().unwrap_or(0);
        let min_r = local.iter().map(|c| c.1).min().unwrap_or(0);
        local.into_iter().map(|(q, r, y, p)| (q_min + q - min_q, r_min + r - min_r, y, p)).collect()
    }

    pub fn fits(&self, piece: Piece, front: Dir, q_min: i32, r_min: i32, y0: i32, open: &dyn Fn(i32, i32, i32) -> bool) -> bool {
        self.frame(piece, front, q_min, r_min, 0).iter().all(|&(q, r, dy, _)| {
            let y = y0 + dy;
            q >= 1
                && q <= self.w
                && r >= 1
                && r <= self.d
                && y >= 1
                && y <= self.max_y
                && !self.taken(q, r, y)
                && open(q, r, y)
                && !(y0 == 1 && self.standing(q, r))
        })
    }

    /// Places the piece with its footprint's near corner at (q_min, r_min), or does nothing.
    pub fn put(&mut self, piece: Piece, front: Dir, q_min: i32, r_min: i32, y0: i32, look: usize, open: &dyn Fn(i32, i32, i32) -> bool) -> bool {
        if !self.fits(piece, front, q_min, r_min, y0, open) {
            return false;
        }
        for (q, r, dy, put) in self.frame(piece, front, q_min, r_min, look) {
            self.cells.push(Placed { q, r, y: y0 + dy, put });
            if y0 == 1 && !self.standing.contains(&(q, r)) {
                self.standing.push((q, r));
            }
        }
        true
    }
}

/// A layout under construction, with the room's openness test.
pub struct Fitter<'a> {
    pub l: Layout,
    pub open: &'a dyn Fn(i32, i32, i32) -> bool,
}

impl Fitter<'_> {
    pub fn w(&self) -> i32 {
        self.l.w
    }

    pub fn d(&self) -> i32 {
        self.l.d
    }

    pub fn out(&self) -> Dir {
        self.l.out()
    }

    pub fn in_(&self) -> Dir {
        self.l.in_
    }

    pub fn left(&self) -> Dir {
        self.l.left()
    }

    pub fn right(&self) -> Dir {
        self.l.right()
    }

    pub fn put(&mut self, piece: Piece, front: Dir, q: i32, r: i32) -> bool {
        self.put_at(piece, front, q, r, 1, 0)
    }

    pub fn put_at(&mut self, piece: Piece, front: Dir, q: i32, r: i32, y0: i32, look: usize) -> bool {
        let open = self.open;
        self.l.put(piece, front, q, r, y0, look, open)
    }

    /// Against the far wall (r = d), facing back into the room.
    pub fn back(&mut self, piece: Piece, q: i32) -> bool {
        self.back_look(piece, q, 0)
    }

    pub fn back_look(&mut self, piece: Piece, q: i32, look: usize) -> bool {
        let out = self.out();
        let r = self.d() - self.l.span_r(piece, out) + 1;
        self.put_at(piece, out, q, r, 1, look)
    }

    /// Against the entrance wall (r = 1), facing the far wall.
    pub fn near(&mut self, piece: Piece, q: i32) -> bool {
        let f = self.in_();
        self.put(piece, f, q, 1)
    }

    /// Against the q = 1 wall.
    pub fn left_wall(&mut self, piece: Piece, r: i32) -> bool {
        let f = self.left();
        self.put(piece, f, 1, r)
    }

    /// Against the q = w wall.
    pub fn right_wall(&mut self, piece: Piece, r: i32) -> bool {
        let f = self.right();
        let q = self.w() - self.l.span_q(piece, f) + 1;
        self.put(piece, f, q, r)
    }

    /// A sofa of `length` seats facing `front` (along q), with arm ends. All of it or none.
    pub fn sofa(&mut self, front: Dir, q_min: i32, r: i32, length: i32) -> bool {
        if length < 2 {
            return length == 1 && self.put(Piece::Armchair, front, q_min, r);
        }
        let open = self.open;
        if !(0..length).all(|i| self.l.fits(Piece::SofaMiddle, front, q_min + i, r, 1, open)) {
            return false;
        }
        // Seen from the front, the left end (arm on its local +X) sits at the +X end of the run.
        let plus_x_along_q = front.rotate(Rot::R90) == self.l.side;
        for i in 0..length {
            let piece = if i == 0 {
                if plus_x_along_q { Piece::SofaRight } else { Piece::SofaLeft }
            } else if i == length - 1 {
                if plus_x_along_q { Piece::SofaLeft } else { Piece::SofaRight }
            } else {
                Piece::SofaMiddle
            };
            self.put(piece, front, q_min + i, r);
        }
        true
    }
}

// ---- generated from the Java placement guide (city_furniture/placement.json) ----
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Piece {
    SofaLeft,
    SofaMiddle,
    SofaRight,
    Armchair,
    CoffeeTable,
    TvStand,
    FloorLamp,
    BookshelfHalf,
    BookshelfFull,
    HomeRug,
    HouseplantSmall,
    HouseplantTall,
    Refrigerator,
    StoveOven,
    KitchenSink,
    BaseCabinet,
    WallCabinet,
    KitchenTable,
    KitchenChair,
    SingleBed,
    DoubleBed,
    BedsideLamp,
    Wardrobe,
    Dresser,
    Toilet,
    BathroomVanity,
    Bathtub,
    WashingMachine,
    HospitalBed,
    HeartMonitor,
    CellBench,
    FireGearRack,
    GroceryAisleShelf,
    ClothingRack,
    WaterCooler,
    OfficeCopier,
    WallWhiteboard,
    LobbyReceptionDesk,
    WaitingChairs,
    Atm,
    VendingMachine,
    CafeUmbrellaTable,
}

/// Per piece, in `Piece` order. `names[look * cells.len() + i]` is cell i's block string
/// (facing north); cell offsets are (x, y, z) from the anchor, authored facing north.
pub const PIECES: &[PieceDef] = &[
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_sofa_left[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_sofa_middle[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_sofa_right[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_armchair[facing=north]"] },
    PieceDef { w: 2, d: 1, cells: &[(0, 0, 0), (1, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_coffee_table[facing=north,part=anchor]", "goudatry:city_coffee_table[facing=north,part=x1_y0_z0]"] },
    PieceDef { w: 2, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_tv_stand[facing=north,part=anchor]", "goudatry:city_tv_stand[facing=north,part=x0_y1_z0]", "goudatry:city_tv_stand[facing=north,part=x1_y0_z0]", "goudatry:city_tv_stand[facing=north,part=x1_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_floor_lamp[facing=north,part=anchor,lit=true]", "goudatry:city_floor_lamp[facing=north,part=x0_y1_z0,lit=true]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: true, names: &["goudatry:city_bookshelf_half[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_bookshelf_full[facing=north,part=anchor]", "goudatry:city_bookshelf_full[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 2, d: 2, cells: &[(0, 0, 0), (0, 0, 1), (1, 0, 0), (1, 0, 1)], looks: 3, storage: false, names: &["goudatry:city_home_rug[facing=north,part=anchor,pattern=kilim]", "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=kilim]", "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=kilim]", "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=kilim]", "goudatry:city_home_rug[facing=north,part=anchor,pattern=arch]", "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=arch]", "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=arch]", "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=arch]", "goudatry:city_home_rug[facing=north,part=anchor,pattern=medallion]", "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=medallion]", "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=medallion]", "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=medallion]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_houseplant_small[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_houseplant_tall[facing=north,part=anchor]", "goudatry:city_houseplant_tall[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_refrigerator[facing=north,part=anchor]", "goudatry:city_refrigerator[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_stove_oven[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_kitchen_sink[facing=north,part=anchor]", "goudatry:city_kitchen_sink[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: true, names: &["goudatry:city_base_cabinet[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: true, names: &["goudatry:city_wall_cabinet[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_kitchen_table[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_kitchen_chair[facing=north]"] },
    PieceDef { w: 1, d: 2, cells: &[(0, 0, 0), (0, 0, 1)], looks: 1, storage: false, names: &["goudatry:city_single_bed[facing=north,part=anchor]", "goudatry:city_single_bed[facing=north,part=x0_y0_z1]"] },
    PieceDef { w: 2, d: 2, cells: &[(0, 0, 0), (0, 0, 1), (1, 0, 0), (1, 0, 1)], looks: 1, storage: false, names: &["goudatry:city_double_bed[facing=north,part=anchor]", "goudatry:city_double_bed[facing=north,part=x0_y0_z1]", "goudatry:city_double_bed[facing=north,part=x1_y0_z0]", "goudatry:city_double_bed[facing=north,part=x1_y0_z1]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_bedside_lamp[facing=north,lit=true]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_wardrobe[facing=north,part=anchor]", "goudatry:city_wardrobe[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: true, names: &["goudatry:city_dresser[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_toilet[facing=north]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_bathroom_vanity[facing=north,part=anchor]", "goudatry:city_bathroom_vanity[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 2, cells: &[(0, 0, 0), (0, 0, 1)], looks: 1, storage: false, names: &["goudatry:city_bathtub[facing=north,part=anchor]", "goudatry:city_bathtub[facing=north,part=x0_y0_z1]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_washing_machine[facing=north]"] },
    PieceDef { w: 1, d: 2, cells: &[(0, 0, 0), (0, 0, 1)], looks: 1, storage: false, names: &["goudatry:city_hospital_bed[facing=north,part=anchor]", "goudatry:city_hospital_bed[facing=north,part=x0_y0_z1]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_heart_monitor[facing=north,part=anchor]", "goudatry:city_heart_monitor[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 2, d: 1, cells: &[(0, 0, 0), (1, 0, 0)], looks: 1, storage: false, names: &["goudatry:city_cell_bench[facing=north,part=anchor]", "goudatry:city_cell_bench[facing=north,part=x1_y0_z0]"] },
    PieceDef { w: 2, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_fire_gear_rack[facing=north,part=anchor]", "goudatry:city_fire_gear_rack[facing=north,part=x0_y1_z0]", "goudatry:city_fire_gear_rack[facing=north,part=x1_y0_z0]", "goudatry:city_fire_gear_rack[facing=north,part=x1_y1_z0]"] },
    PieceDef { w: 3, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (2, 0, 0), (2, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_grocery_aisle_shelf[facing=north,part=anchor]", "goudatry:city_grocery_aisle_shelf[facing=north,part=x0_y1_z0]", "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y0_z0]", "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y1_z0]", "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y0_z0]", "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y1_z0]"] },
    PieceDef { w: 3, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (2, 0, 0), (2, 1, 0)], looks: 1, storage: true, names: &["goudatry:city_clothing_rack[facing=north,part=anchor]", "goudatry:city_clothing_rack[facing=north,part=x0_y1_z0]", "goudatry:city_clothing_rack[facing=north,part=x1_y0_z0]", "goudatry:city_clothing_rack[facing=north,part=x1_y1_z0]", "goudatry:city_clothing_rack[facing=north,part=x2_y0_z0]", "goudatry:city_clothing_rack[facing=north,part=x2_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_water_cooler[facing=north,part=anchor]", "goudatry:city_water_cooler[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 2, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_office_copier[facing=north,part=anchor]", "goudatry:city_office_copier[facing=north,part=x0_y1_z0]", "goudatry:city_office_copier[facing=north,part=x1_y0_z0]", "goudatry:city_office_copier[facing=north,part=x1_y1_z0]"] },
    PieceDef { w: 3, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (2, 0, 0), (2, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_wall_whiteboard[facing=north,part=anchor]", "goudatry:city_wall_whiteboard[facing=north,part=x0_y1_z0]", "goudatry:city_wall_whiteboard[facing=north,part=x1_y0_z0]", "goudatry:city_wall_whiteboard[facing=north,part=x1_y1_z0]", "goudatry:city_wall_whiteboard[facing=north,part=x2_y0_z0]", "goudatry:city_wall_whiteboard[facing=north,part=x2_y1_z0]"] },
    PieceDef { w: 4, d: 2, cells: &[(0, 0, 0), (0, 0, 1), (1, 0, 0), (1, 0, 1), (1, 1, 0), (2, 0, 0), (2, 0, 1), (2, 1, 0), (2, 1, 1), (3, 0, 0), (3, 0, 1), (3, 1, 0), (3, 1, 1)], looks: 1, storage: true, names: &["goudatry:city_lobby_reception_desk[facing=north,part=anchor]", "goudatry:city_lobby_reception_desk[facing=north,part=x0_y0_z1]", "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z1]", "goudatry:city_lobby_reception_desk[facing=north,part=x1_y1_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z1]", "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z1]", "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z1]", "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z0]", "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z1]"] },
    PieceDef { w: 3, d: 1, cells: &[(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (2, 0, 0), (2, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_waiting_chairs[facing=north,part=anchor]", "goudatry:city_waiting_chairs[facing=north,part=x0_y1_z0]", "goudatry:city_waiting_chairs[facing=north,part=x1_y0_z0]", "goudatry:city_waiting_chairs[facing=north,part=x1_y1_z0]", "goudatry:city_waiting_chairs[facing=north,part=x2_y0_z0]", "goudatry:city_waiting_chairs[facing=north,part=x2_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_atm[facing=north,part=anchor]", "goudatry:city_atm[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 1, d: 1, cells: &[(0, 0, 0), (0, 1, 0)], looks: 1, storage: false, names: &["goudatry:city_vending_machine[facing=north,part=anchor]", "goudatry:city_vending_machine[facing=north,part=x0_y1_z0]"] },
    PieceDef { w: 3, d: 3, cells: &[(0, 0, 0), (0, 2, -1), (0, 2, 0), (0, 2, 1), (1, 0, 0), (1, 1, 0), (1, 2, -1), (1, 2, 0), (1, 2, 1), (2, 0, 0), (2, 2, -1), (2, 2, 0), (2, 2, 1)], looks: 1, storage: false, names: &["goudatry:city_cafe_umbrella_table[facing=north,part=anchor]", "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z0]", "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x0_y2_z2]", "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y0_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y1_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z0]", "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x1_y2_z2]", "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y0_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z0]", "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z1]", "goudatry:city_cafe_umbrella_table[facing=north,part=x2_y2_z2]"] },
];

pub const PIECE_BLOCKS: &[&str] = &[
    "goudatry:city_sofa_left[facing=north]",
    "goudatry:city_sofa_middle[facing=north]",
    "goudatry:city_sofa_right[facing=north]",
    "goudatry:city_armchair[facing=north]",
    "goudatry:city_coffee_table[facing=north,part=anchor]",
    "goudatry:city_coffee_table[facing=north,part=x1_y0_z0]",
    "goudatry:city_tv_stand[facing=north,part=anchor]",
    "goudatry:city_tv_stand[facing=north,part=x0_y1_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y0_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y1_z0]",
    "goudatry:city_floor_lamp[facing=north,part=anchor,lit=true]",
    "goudatry:city_floor_lamp[facing=north,part=x0_y1_z0,lit=true]",
    "goudatry:city_bookshelf_half[facing=north]",
    "goudatry:city_bookshelf_full[facing=north,part=anchor]",
    "goudatry:city_bookshelf_full[facing=north,part=x0_y1_z0]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=kilim]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=arch]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=medallion]",
    "goudatry:city_houseplant_small[facing=north]",
    "goudatry:city_houseplant_tall[facing=north,part=anchor]",
    "goudatry:city_houseplant_tall[facing=north,part=x0_y1_z0]",
    "goudatry:city_refrigerator[facing=north,part=anchor]",
    "goudatry:city_refrigerator[facing=north,part=x0_y1_z0]",
    "goudatry:city_stove_oven[facing=north]",
    "goudatry:city_kitchen_sink[facing=north,part=anchor]",
    "goudatry:city_kitchen_sink[facing=north,part=x0_y1_z0]",
    "goudatry:city_base_cabinet[facing=north]",
    "goudatry:city_wall_cabinet[facing=north]",
    "goudatry:city_kitchen_table[facing=north]",
    "goudatry:city_kitchen_chair[facing=north]",
    "goudatry:city_single_bed[facing=north,part=anchor]",
    "goudatry:city_single_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_double_bed[facing=north,part=anchor]",
    "goudatry:city_double_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z0]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z1]",
    "goudatry:city_bedside_lamp[facing=north,lit=true]",
    "goudatry:city_wardrobe[facing=north,part=anchor]",
    "goudatry:city_wardrobe[facing=north,part=x0_y1_z0]",
    "goudatry:city_dresser[facing=north]",
    "goudatry:city_toilet[facing=north]",
    "goudatry:city_bathroom_vanity[facing=north,part=anchor]",
    "goudatry:city_bathroom_vanity[facing=north,part=x0_y1_z0]",
    "goudatry:city_bathtub[facing=north,part=anchor]",
    "goudatry:city_bathtub[facing=north,part=x0_y0_z1]",
    "goudatry:city_washing_machine[facing=north]",
    "goudatry:city_hospital_bed[facing=north,part=anchor]",
    "goudatry:city_hospital_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_heart_monitor[facing=north,part=anchor]",
    "goudatry:city_heart_monitor[facing=north,part=x0_y1_z0]",
    "goudatry:city_cell_bench[facing=north,part=anchor]",
    "goudatry:city_cell_bench[facing=north,part=x1_y0_z0]",
    "goudatry:city_fire_gear_rack[facing=north,part=anchor]",
    "goudatry:city_fire_gear_rack[facing=north,part=x0_y1_z0]",
    "goudatry:city_fire_gear_rack[facing=north,part=x1_y0_z0]",
    "goudatry:city_fire_gear_rack[facing=north,part=x1_y1_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=anchor]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x0_y1_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y0_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x1_y1_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y0_z0]",
    "goudatry:city_grocery_aisle_shelf[facing=north,part=x2_y1_z0]",
    "goudatry:city_clothing_rack[facing=north,part=anchor]",
    "goudatry:city_clothing_rack[facing=north,part=x0_y1_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x1_y0_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x1_y1_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x2_y0_z0]",
    "goudatry:city_clothing_rack[facing=north,part=x2_y1_z0]",
    "goudatry:city_water_cooler[facing=north,part=anchor]",
    "goudatry:city_water_cooler[facing=north,part=x0_y1_z0]",
    "goudatry:city_office_copier[facing=north,part=anchor]",
    "goudatry:city_office_copier[facing=north,part=x0_y1_z0]",
    "goudatry:city_office_copier[facing=north,part=x1_y0_z0]",
    "goudatry:city_office_copier[facing=north,part=x1_y1_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=anchor]",
    "goudatry:city_wall_whiteboard[facing=north,part=x0_y1_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x1_y0_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x1_y1_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x2_y0_z0]",
    "goudatry:city_wall_whiteboard[facing=north,part=x2_y1_z0]",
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
    "goudatry:city_waiting_chairs[facing=north,part=anchor]",
    "goudatry:city_waiting_chairs[facing=north,part=x0_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y1_z0]",
    "goudatry:city_atm[facing=north,part=anchor]",
    "goudatry:city_atm[facing=north,part=x0_y1_z0]",
    "goudatry:city_vending_machine[facing=north,part=anchor]",
    "goudatry:city_vending_machine[facing=north,part=x0_y1_z0]",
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
];
