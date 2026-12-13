//! Food shops (spec §4.12; Java `MetropolitanFoodShops`): pizza, ramen, tacos,
//! barbecue and bakery restaurants and groceries in the ground floor of ordinary
//! downtown, mixed-use and waterfront buildings, drawn in street-facing
//! coordinates: depth 0..18 inward from the door facade, side -15..15 to the
//! viewer's right, rises 0..9 (the name sign in a 3x5 pixel font above the door).

use super::bkeys::{face, k, Put};
use super::building::{Bld, GROCERY};
use crate::city::blocks::Blk;
use crate::city::types::{Dir, Rot};

const HALF_WIDTH: i32 = 15;
const BACK_WALL: i32 = 18;
const KITCHEN_WALL: i32 = 13;
const REGISTER_RISE: i32 = 2;

const NAMES: [&str; 6] = ["PIZZA", "RAMEN", "TACOS", "BBQ", "BAKERY", "GROCERY"];

/// Each hexadecimal digit is one glyph row, from the top down.
fn glyph(c: char) -> &'static str {
    match c {
        'A' => "25755",
        'B' => "65656",
        'C' => "34443",
        'E' => "74647",
        'G' => "34553",
        'I' => "72227",
        'K' => "55655",
        'M' => "57755",
        'N' => "9DB99",
        'O' => "25552",
        'P' => "65644",
        'Q' => "699B7",
        'R' => "65655",
        'S' => "34216",
        'T' => "72222",
        'Y' => "55222",
        'Z' => "71247",
        _ => "00000",
    }
}

fn glyph_width(c: char) -> i32 {
    if c == 'N' || c == 'Q' { 4 } else { 3 }
}

/// One column of a shop.
pub struct Column {
    kind: u8,
    outward: Dir,
    side: i32,
    depth: i32,
}

impl Column {
    pub fn at(b: &Bld, kind: u8, x: i32, z: i32) -> Option<Column> {
        let (lat, depth) = b.door_frame(x, z);
        if !(0..=BACK_WALL).contains(&depth) {
            return None;
        }
        let outward = b.outward();
        let side = if matches!(outward, Dir::South | Dir::West) { lat } else { -lat };
        (side.abs() <= HALF_WIDTH).then_some(Column { kind, outward, side, depth })
    }

    fn grocery(&self) -> bool {
        self.kind == GROCERY
    }

    fn trim(&self) -> Blk {
        let kk = k();
        [kk.red_terracotta, kk.blue_terracotta, kk.cyan_terracotta, kk.brown_terracotta, kk.purple_terracotta, kk.green_terracotta][self.kind as usize]
    }

    fn wall(&self) -> Blk {
        let kk = k();
        [kk.bricks, kk.stripped_dark_oak_wood, kk.white_terracotta, kk.deepslate_bricks, kk.cut_sandstone, kk.smooth_quartz][self.kind as usize]
    }

    fn floor(&self) -> Blk {
        let kk = k();
        [kk.dark_oak_planks, kk.bamboo_planks, kk.smooth_sandstone, kk.spruce_planks, kk.birch_planks, kk.polished_diorite][self.kind as usize]
    }

    fn register(&self) -> bool {
        let o = self.side.abs();
        if self.grocery() { self.depth == 6 && (o == 4 || o == 8 || o == 12) } else { self.depth == 3 && self.side == -5 }
    }

    fn display(&self) -> bool {
        if self.grocery() { self.depth == 6 && self.side == 3 } else { self.depth == 3 && self.side == -7 }
    }

    /// The shop's block at rise `y` (0 = the floor): air keeps a cell clear, `None`
    /// leaves the ordinary building.
    pub fn state(&self, y: i32) -> Option<Put> {
        let kk = k();
        let out = self.outward;
        let original = self.base_state(y);
        if y == REGISTER_RISE && self.register() {
            return Some(face(kk.cash_register, out).into());
        }
        if y == REGISTER_RISE && self.display() {
            return Some(kk.food_display(self.kind as usize, out));
        }
        if y == 4 && original == Some(kk.sea_lantern) {
            return Some(kk.light(out).into());
        }
        if y != 1 {
            return original.map(Put::from);
        }
        if let Some(p) = self.appliance(y) {
            return Some(p);
        }
        if self.register() || self.display() {
            return Some(face(kk.counter, out).into());
        }
        if self.grocery() {
            return original.map(Put::from);
        }
        let (side, depth) = (self.side, self.depth);
        if depth == 3 && (-9..=-4).contains(&side) {
            return Some(face(kk.counter, out).into());
        }
        let ramen = self.kind == 1;
        if ramen && side == 11 && (5..=10).contains(&depth) {
            return Some(face(kk.restaurant_table, out.rotate(Rot::R90)).into());
        }
        if ramen && side == 9 && (5..=10).contains(&depth) && depth % 2 == 1 {
            return Some(face(kk.dining_chair, out.rotate(Rot::R270)).into());
        }
        let offset = side.abs();
        if offset != 6 && (offset != 12 || ramen) {
            return original.map(Put::from);
        }
        if depth == 6 || depth == 10 {
            return Some(face(kk.restaurant_table, out).into());
        }
        if matches!(depth, 5 | 7 | 9 | 11) {
            let front = if depth == 5 || depth == 9 { out.opposite() } else { out };
            return Some(face(if offset == 12 { kk.booth_seat } else { kk.dining_chair }, front).into());
        }
        original.map(Put::from)
    }

    fn base_state(&self, y: i32) -> Option<Blk> {
        let kk = k();
        let offset = self.side.abs();
        if y == 0 {
            if self.depth == 0 {
                return Some(kk.smooth_stone);
            }
            if self.grocery() && offset <= 2 {
                return Some(kk.green_concrete);
            }
            if !self.grocery() && self.depth > KITCHEN_WALL {
                return Some(kk.polished_diorite);
            }
            return Some(self.floor());
        }
        if self.depth == 0 {
            return self.frontage(y, offset);
        }
        if y > 4 {
            return None;
        }
        if offset == HALF_WIDTH {
            return Some(self.wall());
        }
        if self.depth == BACK_WALL {
            return Some(if offset <= 2 && y <= 3 { kk.air } else { self.wall() });
        }
        if y == 4 {
            if !self.grocery() && self.depth == KITCHEN_WALL {
                return Some(self.wall());
            }
            return Some(if self.side.rem_euclid(5) == 0 && self.depth % 4 == 2 { kk.sea_lantern } else { kk.air });
        }
        Some(if self.grocery() { self.grocery_state(y, offset) } else { self.restaurant(y, offset) })
    }

    fn frontage(&self, y: i32, offset: i32) -> Option<Blk> {
        let kk = k();
        if y > 4 {
            return if y <= 9 { self.sign(y) } else { None };
        }
        if y <= 3 && offset <= 1 {
            return Some(kk.air);
        }
        if y == 4 || offset <= 2 || offset == HALF_WIDTH || offset % 6 == 0 {
            return Some(self.trim());
        }
        Some(if y == 1 { self.wall() } else { kk.glass })
    }

    fn sign(&self, y: i32) -> Option<Blk> {
        let word = NAMES[self.kind as usize];
        let width: i32 = word.chars().map(|c| glyph_width(c) + 1).sum::<i32>() - 1;
        let mut pixel = self.side + width / 2;
        if pixel < -1 || pixel > width {
            return None;
        }
        let (on, off) = (k().white_concrete, self.trim());
        if pixel < 0 {
            return Some(off);
        }
        for c in word.chars() {
            let size = glyph_width(c);
            if pixel < size {
                let digit = glyph(c).as_bytes()[(9 - y) as usize];
                let row = (digit as char).to_digit(16).unwrap_or(0) as i32;
                return Some(if row & (1 << (size - 1 - pixel)) != 0 { on } else { off });
            }
            if pixel == size {
                return Some(off);
            }
            pixel -= size + 1;
        }
        Some(off)
    }

    fn restaurant(&self, y: i32, offset: i32) -> Blk {
        let kk = k();
        let (side, depth) = (self.side, self.depth);
        if depth == KITCHEN_WALL {
            return if offset <= 2 || offset == 8 || offset == 9 { kk.air } else { self.wall() };
        }
        if depth > KITCHEN_WALL {
            return self.kitchen(y, offset);
        }
        if depth == 3 && (-9..=-4).contains(&side) {
            if y == 1 {
                return self.wall();
            }
            if y == 2 && self.kind == 4 {
                if side == -8 {
                    return kk.cake;
                }
                if side == -9 {
                    return kk.glass;
                }
            }
            return kk.air;
        }
        if y != 1 {
            return kk.air;
        }
        let ramen = self.kind == 1;
        if ramen && side == 11 && (5..=10).contains(&depth) {
            return kk.dark_oak_slab_top;
        }
        if ramen && side == 9 && (5..=10).contains(&depth) && depth % 2 == 1 {
            return kk.bamboo_slab;
        }
        let seat_col = offset == 6 || offset == 12 && !ramen;
        if (depth == 6 || depth == 10) && seat_col {
            return kk.smooth_quartz_slab_top;
        }
        if matches!(depth, 5 | 7 | 9 | 11) && seat_col {
            return [kk.dark_oak_slab, kk.bamboo_slab, kk.smooth_sandstone_slab, kk.spruce_slab, kk.birch_slab, kk.air][self.kind as usize];
        }
        kk.air
    }

    fn kitchen(&self, y: i32, offset: i32) -> Blk {
        let kk = k();
        let depth = self.depth;
        if depth == 16 && (4..=10).contains(&offset) {
            if y == 2 && self.kind == 0 && offset <= 6 {
                return kk.bricks;
            }
            if y != 1 {
                return kk.air;
            }
            if offset == 10 {
                return kk.cauldron;
            }
            if offset >= 7 {
                return kk.smooth_quartz;
            }
            // Appliances are block-entity blocks: see `appliance`.
            return kk.air;
        }
        if depth == 17 && (12..=14).contains(&offset) {
            if y == 1 {
                return self.wall();
            }
            if y == 2 && (self.kind == 0 || self.kind == 4) {
                return self.trim();
            }
        }
        kk.air
    }

    /// The kitchen line's furnace or smoker at depth 16, |side| 4..6, rise 1.
    fn appliance(&self, y: i32) -> Option<Put> {
        if self.grocery() || y != 1 || self.depth != 16 || !(4..=6).contains(&self.side.abs()) {
            return None;
        }
        let kk = k();
        Some(if matches!(self.kind, 0 | 4) { kk.furnace(self.outward) } else { kk.smoker(self.outward) })
    }

    fn grocery_state(&self, y: i32, offset: i32) -> Blk {
        let kk = k();
        let (side, depth) = (self.side, self.depth);
        if (2..=4).contains(&depth) && ((4..=6).contains(&offset) || (10..=12).contains(&offset)) {
            if y == 1 {
                return kk.stripped_spruce_wood;
            }
            if y == 2 && (offset + depth) % 3 != 0 {
                return if offset >= 10 {
                    if side < 0 { kk.hay_block } else { kk.pumpkin }
                } else if side < 0 {
                    kk.melon
                } else {
                    kk.moss_block
                };
            }
            return kk.air;
        }
        if (depth == 6 || depth == 7) && (offset == 4 || offset == 8 || offset == 12) {
            if y == 1 {
                return if depth == 6 { self.wall() } else { kk.gray_concrete };
            }
            return kk.air;
        }
        if (10..=14).contains(&depth) && (offset == 4 || offset == 8 || offset == 12) {
            match y {
                1 => return kk.smooth_quartz,
                2 => {
                    return [kk.yellow_terracotta, kk.red_terracotta, kk.light_blue_terracotta, kk.green_terracotta]
                        [(side + depth).rem_euclid(4) as usize]
                }
                3 => return kk.smooth_quartz_slab,
                _ => {}
            }
        }
        if depth == 17 && (4..=13).contains(&offset) {
            match y {
                1 => return kk.iron_block,
                2 => return kk.packed_ice,
                3 => return kk.light_blue_glass,
                _ => {}
            }
        }
        kk.air
    }
}
