//! The casino's hotel tower (spec §4.9 "Hotel shell" and "Hotel floors"): a
//! gold-and-yellow glass tower over the podium. Room floors hold six rooms,
//! suite floors four suites, and the top two floors are penthouses; every floor
//! is fully furnished from the `goudatry:city_*` furniture set. The south half of
//! a room or suite floor is the north half turned 180°.

use super::canvas::{self, Canvas, Furn};
use super::casino::{rot_of, CasinoFrame, PODIUM};
use crate::city::blocks::Blk;
use crate::city::types::{Dir, Plot, Rot, SignatureSite};

pub const BLOCKS: &[&str] = &[
    "minecraft:yellow_stained_glass",
    "minecraft:gold_block",
    "minecraft:black_concrete",
    "minecraft:ochre_froglight[axis=y]",
    "minecraft:pearlescent_froglight[axis=y]",
    "minecraft:glowstone",
    "minecraft:lantern",
    "minecraft:spruce_planks",
    "minecraft:smooth_quartz",
    "minecraft:red_wool",
    "minecraft:yellow_wool",
    "minecraft:white_concrete",
    "minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
    "minecraft:iron_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
    "minecraft:water",
    "minecraft:white_stained_glass",
    "minecraft:ladder[facing=north]",
    "minecraft:air",
];

/// Hotel floor tiers (spec §4.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Room,
    Suite,
    Penthouse,
}

/// Floors in a tower of height `h`: `(h - 16) / 5`.
pub fn floors(h: i32) -> i32 {
    ((h - PODIUM) / 5).max(1)
}

/// The tier of floor `k` (0 at the podium roof) of `n`.
pub fn tier(k: i32, n: i32) -> Tier {
    if k >= n - 2 {
        Tier::Penthouse
    } else if (n >= 8 && k >= n - 6) || (n >= 4 && k >= n - 3) {
        Tier::Suite
    } else {
        Tier::Room
    }
}

/// A rentable hotel room (spec §7 "Hotel queries"): floor, tier, the room's
/// local box (inclusive, tower-local turned into casino-local), its door cell and
/// the floor's slab rise. Penthouses are one room each.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
#[derive(Clone, Copy, Debug)]
pub struct HotelRoom {
    pub floor: i32,
    pub tier: Tier,
    pub plot: Plot,
    pub door: (i32, i32),
    pub slab: i32,
}

/// Every rentable room of a casino site, in the site's local frame.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn rooms(site: &SignatureSite) -> Vec<HotelRoom> {
    let f = CasinoFrame::of(site);
    let n = floors(f.height);
    let (ox, oz) = (f.cx, f.tower_z);
    let mut out = Vec::new();
    for k in 0..n {
        let t = tier(k, n);
        let slab = PODIUM + 5 * k;
        let (xs, w): (&[i32], i32) = match t {
            Tier::Room => (&[-11, -3, 5], 7),
            Tier::Suite => (&[-11, 1], 11),
            Tier::Penthouse => {
                out.push(HotelRoom { floor: k, tier: t, plot: Plot::new(ox - 11, oz - 11, ox + 11, oz + 11), door: (ox + 10, oz), slab });
                continue;
            }
        };
        for flip in [1, -1] {
            for &x0 in xs {
                let (a, b) = (x0 * flip, (x0 + w - 1) * flip);
                let (za, zb) = (-11 * flip, -3 * flip);
                let door = (x0 + if w == 7 { 3 } else { 5 }) * flip;
                out.push(HotelRoom {
                    floor: k,
                    tier: t,
                    plot: Plot::new(ox + a.min(b), oz + za.min(zb), ox + a.max(b), oz + za.max(zb)),
                    door: (ox + door, oz - 2 * flip),
                    slab,
                });
            }
        }
    }
    out
}

/// One floor's drawing frame: tower-local (x, z) about the tower centre, rises
/// above the floor slab, optionally turned 180°.
struct Floor<'a> {
    c: &'a mut Canvas,
    ox: i32,
    oz: i32,
    slab: i32,
    flip: bool,
}

impl Floor<'_> {
    fn p(&self, x: i32, z: i32) -> (i32, i32) {
        if self.flip { (self.ox - x, self.oz - z) } else { (self.ox + x, self.oz + z) }
    }

    fn d(&self, d: Dir) -> Dir {
        if self.flip { d.opposite() } else { d }
    }

    fn set(&mut self, x: i32, r: i32, z: i32, b: Blk) {
        let (wx, wz) = self.p(x, z);
        let b = if self.flip { b.rotated(Rot::R180) } else { b };
        self.c.set(wx, self.slab + r, wz, b);
    }

    fn fill(&mut self, x0: i32, x1: i32, r0: i32, r1: i32, z0: i32, z1: i32, b: Blk) {
        for z in z0.min(z1)..=z0.max(z1) {
            for x in x0.min(x1)..=x0.max(x1) {
                for r in r0..=r1 {
                    self.set(x, r, z, b);
                }
            }
        }
    }

    /// A north-facing block string turned to face `facing`.
    fn face(&mut self, x: i32, r: i32, z: i32, name: &str, facing: Dir) {
        let b = self.c.k(name).rotated(rot_of(facing));
        self.set(x, r, z, b);
    }

    fn furn(&mut self, x: i32, r: i32, z: i32, f: Furn, facing: Dir) {
        let (wx, wz) = self.p(x, z);
        let d = self.d(facing);
        self.c.furn(wx, self.slab + r, wz, f, d);
    }

    fn k(&mut self, name: &str) -> Blk {
        self.c.k(name)
    }

    /// An iron door (closed; rented rooms are opened by gameplay) in the
    /// corridor wall at (x, z), opening toward -z.
    fn door(&mut self, x: i32, z: i32) {
        let lo = self.k("minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
        let hi = self.k("minecraft:iron_door[facing=north,half=upper,hinge=left,open=false,powered=false]");
        self.set(x, 1, z, lo);
        self.set(x, 2, z, hi);
    }

    /// A raised 3x3 hot tub with its quartz rim, centred at (x, z).
    fn hot_tub(&mut self, x: i32, z: i32) {
        let rim = self.k("minecraft:smooth_quartz");
        let water = self.k("minecraft:water");
        self.fill(x - 2, x + 2, 1, 1, z - 2, z + 2, rim);
        self.fill(x - 1, x + 1, 1, 1, z - 1, z + 1, water);
    }
}

/// Draws the hotel tower and every floor into the casino's canvas.
pub fn draw(c: &mut Canvas, f: &CasinoFrame) {
    let h = f.height;
    let n = floors(h);
    let (ox, oz) = (f.cx, f.tower_z);
    shell(c, f, n);
    let carpet_red = c.k("minecraft:red_wool");
    let carpet_yellow = c.k("minecraft:yellow_wool");
    let wood = c.k("minecraft:spruce_planks");
    let tile = c.k("minecraft:smooth_quartz");
    let wall = c.k("minecraft:white_concrete");
    let air = c.air();
    for k in 0..n {
        let slab = PODIUM + 5 * k;
        let t = tier(k, n);
        // Slab: rooms in wood, corridor in red with a yellow border.
        for z in -11..=11i32 {
            for x in -11..=11i32 {
                let b = if t != Tier::Penthouse && z.abs() <= 1 {
                    if z == 0 { carpet_red } else { carpet_yellow }
                } else if t == Tier::Penthouse {
                    tile
                } else {
                    wood
                };
                c.set(ox + x, slab, oz + z, b);
            }
        }
        // Lift door onto the floor.
        let (lx, lz) = f.lift();
        c.fill(lx - 1, lx - 1, slab + 1, slab + 2, lz, lz, air);
        match t {
            Tier::Room | Tier::Suite => {
                for flip in [false, true] {
                    let mut fl = Floor { c: &mut *c, ox, oz, slab, flip };
                    corridor_side(&mut fl, wall);
                    if t == Tier::Room {
                        room_half(&mut fl, wall);
                    } else {
                        suite_half(&mut fl, wall);
                    }
                }
                let mut fl = Floor { c: &mut *c, ox, oz, slab, flip: false };
                fl.face(-11, 1, 0, "goudatry:casino_planter[facing=north]", Dir::East);
            }
            Tier::Penthouse => {
                let mut fl = Floor { c: &mut *c, ox, oz, slab, flip: false };
                penthouse(&mut fl, wall, k == n - 1);
            }
        }
    }
    // Ceiling of the top floor.
    let top = PODIUM + 5 * n;
    c.fill(ox - 11, ox + 11, top, top, oz - 11, oz + 11, tile);
    // The lift's ladder runs through every slab.
    let (lx, lz) = f.lift();
    let ladder = c.k("minecraft:ladder[facing=north]");
    c.col(lx, lz, 1, top - 4, ladder);
}

/// The tower's curtain wall, crown band, roof and spires.
fn shell(c: &mut Canvas, f: &CasinoFrame, n: i32) {
    let h = f.height.max(PODIUM + 5 * n + 4);
    let (ox, oz) = (f.cx, f.tower_z);
    let glass = c.k("minecraft:yellow_stained_glass");
    let gold = c.k("minecraft:gold_block");
    let line = c.k("minecraft:black_concrete");
    let ochre = c.k("minecraft:ochre_froglight[axis=y]");
    let pearl = c.k("minecraft:pearlescent_froglight[axis=y]");
    let glow = c.k("minecraft:glowstone");
    let lantern = c.k("minecraft:lantern");
    for z in -12..=12i32 {
        for x in -12..=12i32 {
            let edge = x.abs() == 12 || z.abs() == 12;
            let (wx, wz) = (ox + x, oz + z);
            if edge {
                let along = if x.abs() == 12 { z } else { x };
                let corner = x.abs() == 12 && z.abs() == 12;
                for r in PODIUM + 1..h {
                    let b = if r >= h - 3 {
                        if (along + r) % 2 == 0 { ochre } else { pearl }
                    } else if corner || along.rem_euclid(4) == 0 {
                        gold
                    } else if (r - PODIUM) % 5 == 0 {
                        line
                    } else {
                        glass
                    };
                    c.set(wx, r, wz, b);
                }
            }
            c.set(wx, h, wz, if x.rem_euclid(4) == 2 && z.rem_euclid(4) == 2 { glow } else { gold });
        }
    }
    // Spires: the centre with a lantern, the corners with froglights.
    c.col(ox, oz, h + 1, h + 9, gold);
    c.set(ox, h + 10, oz, lantern);
    for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        c.col(ox + 11 * sx, oz + 11 * sz, h + 1, h + 4, gold);
        c.set(ox + 11 * sx, h + 5, oz + 11 * sz, ochre);
    }
    // Penthouse terrace on the south face of the top floor.
    let slab = PODIUM + 5 * (n - 1);
    let rail = c.k("minecraft:white_stained_glass");
    let floor = c.k("minecraft:smooth_quartz");
    let light = c.k("goudatry:casino_floor_light[facing=north]");
    for z in 13..=17i32 {
        for x in -11..=11i32 {
            c.set(ox + x, slab, oz + z, floor);
            if z == 17 || x.abs() == 11 {
                c.set(ox + x, slab + 1, oz + z, rail);
            }
        }
    }
    for (x, z) in [(-9, 14), (9, 14), (-9, 16), (9, 16)] {
        c.set(ox + x, slab + 1, oz + z, light);
    }
    let mut fl = Floor { c: &mut *c, ox, oz, slab, flip: false };
    fl.hot_tub(-4, 15);
    let air = fl.c.air();
    fl.fill(0, 0, 1, 2, 12, 12, air);
}

/// The corridor wall (z = -2) with sconces; doors are cut by the room layouts.
fn corridor_side(fl: &mut Floor, wall: Blk) {
    fl.fill(-11, 11, 1, 4, -2, -2, wall);
    for x in (-9..=7).step_by(4) {
        fl.face(x, 3, -1, "goudatry:casino_wall_sconce[facing=north]", Dir::South);
    }
    fl.face(-2, 4, 0, "goudatry:city_ceiling_light[facing=north,lit=true]", Dir::North);
    fl.face(5, 4, 0, "goudatry:city_ceiling_light[facing=north,lit=true]", Dir::North);
}

/// Three rooms north of the corridor (spec: 7 wide at x0 in {-11, -3, 5}, z -11..-3).
fn room_half(fl: &mut Floor, wall: Blk) {
    let tile = fl.k("minecraft:smooth_quartz");
    let air = fl.c.air();
    for x0 in [-11, -3, 5] {
        if x0 > -11 {
            fl.fill(x0 - 1, x0 - 1, 1, 4, -11, -3, wall);
        }
        // Bathroom in the room's north-east corner.
        fl.fill(x0 + 4, x0 + 4, 1, 4, -11, -6, wall);
        fl.fill(x0 + 4, x0 + 6, 1, 4, -6, -6, wall);
        fl.fill(x0 + 5, x0 + 6, 0, 0, -11, -7, tile);
        fl.fill(x0 + 5, x0 + 5, 1, 2, -6, -6, air);
        fl.furn(x0 + 5, 1, -11, canvas::TOILET, Dir::South);
        fl.furn(x0 + 6, 1, -11, canvas::VANITY, Dir::South);
        // Bedroom.
        fl.furn(x0 + 1, 1, -10, canvas::DOUBLE_BED, Dir::South);
        fl.furn(x0 + 2, 1, -11, canvas::BEDSIDE_LAMP, Dir::South);
        fl.face(x0 + 2, 1, -10, "goudatry:casino_room_phone[facing=north]", Dir::South);
        fl.furn(x0 + 3, 1, -11, canvas::WARDROBE, Dir::South);
        fl.face(x0 + 1, 3, -11, "goudatry:casino_wall_sconce[facing=north]", Dir::South);
        fl.furn(x0, 1, -8, canvas::RUG, Dir::North);
        fl.furn(x0 + 2, 1, -7, canvas::ARMCHAIR, Dir::West);
        fl.furn(x0 + 3, 1, -7, canvas::FLOOR_LAMP, Dir::West);
        fl.furn(x0, 1, -3, canvas::TV_STAND, Dir::North);
        fl.furn(x0 + 6, 1, -3, canvas::PLANT_TALL, Dir::West);
        fl.face(x0 + 2, 4, -6, "goudatry:city_ceiling_light[facing=north,lit=true]", Dir::North);
        fl.door(x0 + 3, -2);
    }
}

/// Two suites north of the corridor (11 wide at x0 in {-11, 1}).
fn suite_half(fl: &mut Floor, wall: Blk) {
    let tile = fl.k("minecraft:smooth_quartz");
    let air = fl.c.air();
    fl.fill(0, 0, 1, 4, -11, -3, wall);
    for x0 in [-11, 1] {
        // Bathroom with a bathtub.
        fl.fill(x0 + 7, x0 + 7, 1, 4, -11, -7, wall);
        fl.fill(x0 + 7, x0 + 10, 1, 4, -7, -7, wall);
        fl.fill(x0 + 8, x0 + 10, 0, 0, -11, -8, tile);
        fl.fill(x0 + 9, x0 + 9, 1, 2, -7, -7, air);
        fl.furn(x0 + 10, 1, -10, canvas::BATHTUB, Dir::South);
        fl.furn(x0 + 8, 1, -11, canvas::TOILET, Dir::South);
        fl.furn(x0 + 9, 1, -11, canvas::VANITY, Dir::South);
        // Bedroom.
        fl.furn(x0 + 1, 1, -10, canvas::DOUBLE_BED, Dir::South);
        fl.furn(x0 + 2, 1, -11, canvas::BEDSIDE_LAMP, Dir::South);
        fl.face(x0 + 2, 1, -10, "goudatry:casino_room_phone[facing=north]", Dir::South);
        fl.furn(x0 + 3, 1, -11, canvas::WARDROBE, Dir::South);
        fl.furn(x0 + 4, 1, -11, canvas::DRESSER, Dir::South);
        fl.face(x0 + 5, 1, -8, "goudatry:casino_cocktail_table[facing=north]", Dir::North);
        fl.face(x0 + 4, 1, -8, "goudatry:casino_club_chair[facing=north]", Dir::East);
        fl.face(x0 + 6, 1, -8, "goudatry:casino_club_chair[facing=north]", Dir::West);
        // Lounge: TV, three-piece sofa, coffee table, rug, chandelier.
        fl.furn(x0 + 2, 1, -6, canvas::TV_STAND, Dir::South);
        fl.furn(x0 + 1, 1, -4, canvas::SOFA_RIGHT, Dir::North);
        fl.furn(x0 + 2, 1, -4, canvas::SOFA_MIDDLE, Dir::North);
        fl.furn(x0 + 3, 1, -4, canvas::SOFA_LEFT, Dir::North);
        fl.furn(x0 + 1, 1, -5, canvas::COFFEE_TABLE, Dir::North);
        fl.face(x0 + 2, 4, -5, "goudatry:casino_chandelier[facing=north]", Dir::North);
        // Corner hot tub, planter.
        fl.hot_tub(x0 + 9, -4);
        fl.face(x0 + 6, 1, -3, "goudatry:casino_planter[facing=north]", Dir::North);
        fl.door(x0 + 5, -2);
    }
}

/// The penthouse: one open floor. The lift opens into the lounge.
fn penthouse(fl: &mut Floor, wall: Blk, terrace: bool) {
    let air = fl.c.air();
    // Master suite (south-west) and bathroom (south-east) walls.
    fl.fill(-1, -1, 1, 4, 1, 11, wall);
    fl.fill(-11, -1, 1, 4, 1, 1, wall);
    fl.fill(-6, -6, 1, 2, 1, 1, air);
    fl.fill(1, 1, 1, 4, 4, 11, wall);
    fl.fill(1, 11, 1, 4, 4, 4, wall);
    fl.fill(6, 6, 1, 2, 4, 4, air);
    // Master suite.
    fl.furn(-7, 1, 10, canvas::DOUBLE_BED, Dir::North);
    fl.furn(-8, 1, 11, canvas::BEDSIDE_LAMP, Dir::North);
    fl.furn(-5, 1, 11, canvas::BEDSIDE_LAMP, Dir::North);
    fl.furn(-11, 1, 3, canvas::WARDROBE, Dir::East);
    fl.furn(-11, 1, 5, canvas::DRESSER, Dir::East);
    fl.furn(-8, 1, 6, canvas::RUG, Dir::North);
    fl.furn(-3, 1, 9, canvas::ARMCHAIR, Dir::West);
    fl.furn(-2, 1, 3, canvas::FLOOR_LAMP, Dir::West);
    fl.face(-6, 1, 11, "goudatry:casino_room_phone[facing=north]", Dir::North);
    // Bathroom: two tubs, two vanities.
    fl.furn(3, 1, 10, canvas::BATHTUB, Dir::North);
    fl.furn(5, 1, 10, canvas::BATHTUB, Dir::North);
    fl.furn(8, 1, 11, canvas::VANITY, Dir::North);
    fl.furn(10, 1, 11, canvas::VANITY, Dir::North);
    fl.furn(11, 1, 6, canvas::TOILET, Dir::West);
    // Private bar (north-west).
    for x in -10..=-5i32 {
        fl.face(x, 1, -11, "goudatry:casino_back_bar[facing=north]", Dir::South);
        fl.face(x, 1, -9, "goudatry:casino_bar_counter[facing=north]", Dir::North);
        if x % 2 == 0 {
            fl.face(x, 1, -8, "goudatry:casino_bar_stool[facing=north]", Dir::North);
        }
    }
    // Private gaming area (north-east), ringed by club chairs around the table spot (7, -7).
    for (x, z, d) in [(5, -7, Dir::East), (9, -7, Dir::West), (7, -9, Dir::South), (7, -5, Dir::North)] {
        fl.face(x, 1, z, "goudatry:casino_club_chair[facing=north]", d);
    }
    // Central lounge: two sofas, coffee table, club chairs, three chandeliers.
    fl.furn(-3, 1, -4, canvas::SOFA_LEFT, Dir::South);
    fl.furn(-2, 1, -4, canvas::SOFA_MIDDLE, Dir::South);
    fl.furn(-1, 1, -4, canvas::SOFA_RIGHT, Dir::South);
    fl.furn(-3, 1, 0, canvas::SOFA_RIGHT, Dir::North);
    fl.furn(-2, 1, 0, canvas::SOFA_MIDDLE, Dir::North);
    fl.furn(-1, 1, 0, canvas::SOFA_LEFT, Dir::North);
    fl.furn(-3, 1, -2, canvas::COFFEE_TABLE, Dir::North);
    fl.face(-5, 1, -2, "goudatry:casino_club_chair[facing=north]", Dir::East);
    fl.face(1, 1, -2, "goudatry:casino_club_chair[facing=north]", Dir::West);
    for x in [-6, -1, 4] {
        fl.face(x, 4, -2, "goudatry:casino_chandelier[facing=north]", Dir::North);
    }
    // Dining: two kitchen tables, four chairs, a fridge.
    for x in [4, 5] {
        fl.furn(x, 1, 2, canvas::KITCHEN_TABLE, Dir::North);
        fl.furn(x, 1, 1, canvas::KITCHEN_CHAIR, Dir::South);
        fl.furn(x, 1, 3, canvas::KITCHEN_CHAIR, Dir::North);
    }
    fl.furn(9, 1, 3, canvas::FRIDGE, Dir::West);
    fl.furn(-10, 1, -3, canvas::PLANT_TALL, Dir::East);
    fl.face(0, 4, 6, "goudatry:city_ceiling_light[facing=north,lit=true]", Dir::North);
    if terrace {
        fl.fill(0, 0, 1, 2, 12, 12, air);
    }
}
