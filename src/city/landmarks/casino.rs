//! The casino tower (spec §4.9): a black-and-gold podium with a porte-cochère and
//! red carpet, a purple gaming floor under a mezzanine ring (VIP room, show
//! lounge, club lounge, steakhouse), a vault below for heists, and the hotel
//! tower above ([`super::casino_hotel`]).
//!
//! Slot machines, gaming tables and the vault door are entities in the design;
//! Horizon has none yet, so their stools and seats are built and their spots are
//! exposed through [`venue`] for a later gameplay pass to spawn.

use super::canvas::{cached, local_plot, Canvas, Model};
use super::casino_hotel;
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, ColumnWriter, Dir, Plot, Signature, SignatureSite};

pub const BLOCKS: &[&str] = &[
    "goudatry:casino_floor_light[facing=north]",
    "goudatry:casino_velvet_rope[facing=north]",
    "goudatry:casino_velvet_rope_span[facing=north]",
    "goudatry:casino_planter[facing=north]",
    "goudatry:casino_back_bar[facing=north]",
    "goudatry:casino_bar_counter[facing=north]",
    "goudatry:casino_bar_stool[facing=north]",
    "goudatry:casino_wall_sconce[facing=north]",
    "goudatry:casino_chandelier[facing=north]",
    "goudatry:casino_booth[facing=north]",
    "goudatry:casino_cocktail_table[facing=north]",
    "goudatry:casino_club_chair[facing=north]",
    "goudatry:casino_deposit_boxes[facing=north]",
    "goudatry:casino_gold_bars[facing=north]",
    "goudatry:casino_room_phone[facing=north]",
    "goudatry:city_restaurant_table[facing=north]",
    "goudatry:city_dining_chair[facing=north]",
    "goudatry:city_ceiling_light[facing=north,lit=true]",
    "minecraft:quartz_pillar[axis=y]",
    "minecraft:gold_block",
    "minecraft:lantern",
    "minecraft:lantern[hanging=true]",
    "minecraft:smooth_quartz",
    "minecraft:polished_blackstone",
    "minecraft:red_carpet",
    "minecraft:black_stained_glass",
    "minecraft:black_concrete",
    "minecraft:ochre_froglight[axis=y]",
    "minecraft:pearlescent_froglight[axis=y]",
    "minecraft:purple_wool",
    "minecraft:yellow_wool",
    "minecraft:red_wool",
    "minecraft:quartz_stairs[facing=north,half=bottom,shape=straight]",
    "minecraft:quartz_block",
    "minecraft:glowstone",
    "minecraft:white_stained_glass",
    "minecraft:light_blue_stained_glass",
    "minecraft:polished_blackstone_slab[type=bottom]",
    "minecraft:end_rod[facing=up]",
    "minecraft:polished_deepslate",
    "minecraft:polished_deepslate_stairs[facing=south,half=bottom,shape=straight]",
    "minecraft:chiseled_quartz_block",
    "minecraft:iron_block",
    "minecraft:ladder[facing=north]",
    "minecraft:smooth_stone",
    "minecraft:air",
];

const TAG: u32 = 0x1A_0200;

pub struct CasinoTower;

impl ColumnWriter for CasinoTower {
    fn name(&self) -> &'static str {
        "landmarks::casino"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        plan.signature_at(x, z).is_some_and(|s| s.kind == Signature::Casino)
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(site) = plan.signature_at(ctx.x, ctx.z) else { return };
        let model = cached(plan, TAG, (site.lot.x, site.lot.z), || build(site));
        model.write_column(plan, &site.frame, site.base_y, ctx, sink);
    }
}

/// The casino's local frame numbers (spec §4.9 "Frame"). Local +Z is the front.
#[derive(Clone, Copy, Debug)]
pub struct CasinoFrame {
    /// The site in local coordinates.
    pub area: Plot,
    pub px0: i32,
    pub px1: i32,
    /// Back wall.
    pub pz0: i32,
    /// Front wall.
    pub pz1: i32,
    pub cx: i32,
    pub cz: i32,
    /// Hotel tower centre (z is `cz - 3`).
    pub tower_z: i32,
    /// Tower top rise.
    pub height: i32,
}

pub const PODIUM: i32 = 16;
pub const MEZZANINE: i32 = 8;
/// The vault floor rise (the vault's rooms are rises -6..-1).
pub const VAULT_FLOOR: i32 = -7;

impl CasinoFrame {
    pub fn of(site: &SignatureSite) -> Self {
        let area = local_plot(&site.frame, &site.plot);
        let (px0, px1, pz0, pz1) = (area.min_x + 2, area.max_x - 2, area.min_z + 2, area.max_z - 7);
        let (cx, cz) = ((px0 + px1).div_euclid(2), (pz0 + pz1).div_euclid(2));
        let height = if site.height > 0 { site.height } else { 150 };
        Self { area, px0, px1, pz0, pz1, cx, cz, tower_z: cz - 3, height }
    }

    /// Distance inward from the podium walls (0 on the wall).
    fn inner(&self, x: i32, z: i32) -> i32 {
        (x - self.px0).min(self.px1 - x).min(z - self.pz0).min(self.pz1 - z)
    }

    /// The lift's column (local).
    pub fn lift(&self) -> (i32, i32) {
        (self.cx + 11, self.tower_z)
    }
}

/// Spots for the casino's entities and gameplay (spec §7 "Casino plan"), all local.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
#[derive(Clone, Debug, Default)]
pub struct Venue {
    /// Slot machines: (x, rise, z, facing).
    pub slots: Vec<(i32, i32, i32, Dir)>,
    /// Gaming tables: (x, rise, z).
    pub tables: Vec<(i32, i32, i32)>,
    /// Show-lounge poles.
    pub poles: Vec<(i32, i32, i32)>,
    pub entrance: (i32, i32, i32),
    pub vault_door: (i32, i32, i32),
    /// The strongroom divider's z.
    pub strongroom_wall_z: i32,
}

/// The venue layout of a casino site (local coordinates; turn with `site.frame`,
/// add `site.base_y` to rises).
pub fn venue(site: &SignatureSite) -> Venue {
    let f = CasinoFrame::of(site);
    let mut v = Venue {
        entrance: (f.cx, 1, f.area.max_z),
        vault_door: (f.cx, VAULT_FLOOR + 1, f.pz0 + 7),
        strongroom_wall_z: f.pz0 + 6,
        ..Venue::default()
    };
    let (bar0, bar1) = (f.cz - 6, f.cz + 6);
    let mut n = 0;
    for z in (f.pz0 + 12..=f.pz1 - 12).step_by(2) {
        if n >= 16 {
            break;
        }
        if !(bar0 - 1..=bar1 + 1).contains(&z) {
            v.slots.push((f.px0 + 1, 1, z, Dir::East));
            n += 1;
        }
        if n < 16 {
            v.slots.push((f.px1 - 1, 1, z, Dir::West));
            n += 1;
        }
    }
    for (dx, dz) in [(-7, 5), (7, 5), (-7, -2), (7, -2)] {
        v.tables.push((f.cx + dx, 1, f.cz + dz));
    }
    // VIP: tables and slots on the mezzanine's back strip.
    for dx in [-9, 9] {
        v.tables.push((f.cx + dx, MEZZANINE + 1, f.pz0 + 5));
    }
    for dx in [-18, -16, -14, 14, 16, 18] {
        v.slots.push((f.cx + dx, MEZZANINE + 1, f.pz0 + 1, Dir::South));
    }
    for dz in [-4, 0, 4] {
        v.poles.push((f.px1 - 6, MEZZANINE + 1, f.cz + dz));
    }
    v
}

fn build(site: &SignatureSite) -> Model {
    let mut c = Canvas::new(local_plot(&site.frame, &site.plot));
    let f = CasinoFrame::of(site);
    let v = venue(site);
    forecourt(&mut c, &f);
    podium(&mut c, &f);
    gaming_floor(&mut c, &f, &v);
    mezzanine(&mut c, &f);
    vault(&mut c, &f);
    casino_hotel::draw(&mut c, &f);
    c.finish()
}

fn forecourt(c: &mut Canvas, f: &CasinoFrame) {
    let area = f.area;
    let stone = c.k("minecraft:smooth_stone");
    let floor = c.k("minecraft:polished_blackstone");
    let gold = c.k("minecraft:gold_block");
    let quartz = c.k("minecraft:smooth_quartz");
    let post = c.k("minecraft:quartz_pillar[axis=y]");
    let lantern = c.k("minecraft:lantern[hanging=true]");
    let carpet = c.k("minecraft:red_carpet");
    let light = c.k("goudatry:casino_floor_light[facing=north]");
    let rope = c.k("goudatry:casino_velvet_rope[facing=north]");
    let span = c.k("goudatry:casino_velvet_rope_span[facing=north]");
    let planter = c.k("goudatry:casino_planter[facing=north]");
    for z in area.min_z..=area.max_z {
        for x in area.min_x..=area.max_x {
            c.set(x, 0, z, stone);
        }
    }
    // Porte-cochère in front of the entrance.
    let (z0, z1) = (f.pz1 + 1, area.max_z);
    for z in z0..=z1 {
        for x in f.cx - 7..=f.cx + 7 {
            let dx = x - f.cx;
            c.set(x, 0, z, if dx.abs() % 4 == 3 { gold } else { floor });
            let rim = dx.abs() == 7 || z == z1;
            c.set(x, 7, z, if rim { gold } else { quartz });
            if !rim && dx.rem_euclid(3) == 0 && (z - z0) % 3 == 1 {
                c.set(x, 6, z, lantern);
            }
        }
    }
    for x in [f.cx - 7, f.cx + 7] {
        c.col(x, z1, 1, 6, post);
        c.col(x, z0, 1, 6, post);
    }
    // Red carpet from the kerb to the grand staircase, lined with ropes and lights.
    for z in f.pz0 + 18..=area.max_z {
        for x in f.cx - 1..=f.cx + 1 {
            c.set(x, 1, z, carpet);
        }
        if z > f.pz1 {
            for side in [-2, 2] {
                c.set(f.cx + side, 1, z, if z % 2 == 0 { rope } else { span });
            }
            for side in [-3, 3] {
                if z % 3 == 0 {
                    c.set(f.cx + side, 1, z, light);
                }
            }
        }
    }
    for side in [-4, 4] {
        c.set(f.cx + side, 1, area.max_z, planter);
        c.set(f.cx + side, 1, f.pz1 + 1, planter);
    }
}

fn podium(c: &mut Canvas, f: &CasinoFrame) {
    let gold = c.k("minecraft:gold_block");
    let black = c.k("minecraft:black_concrete");
    let glass = c.k("minecraft:black_stained_glass");
    let ochre = c.k("minecraft:ochre_froglight[axis=y]");
    let pearl = c.k("minecraft:pearlescent_froglight[axis=y]");
    let roof = c.k("minecraft:polished_blackstone");
    let air = c.air();
    for z in f.pz0..=f.pz1 {
        for x in f.px0..=f.px1 {
            let edge = f.inner(x, z) == 0;
            c.set(x, PODIUM, z, if edge { gold } else { roof });
            if !edge {
                continue;
            }
            let front = z == f.pz1;
            let along = if x == f.px0 || x == f.px1 { z } else { x };
            for r in 1..PODIUM {
                let b = if r >= 14 {
                    if (along + r) % 2 == 0 { ochre } else { pearl }
                } else if front {
                    if (x - f.cx).rem_euclid(5) == 0 { gold } else { glass }
                } else if along.rem_euclid(8) == 0 {
                    gold
                } else if (10..=12).contains(&r) {
                    glass
                } else {
                    black
                };
                c.set(x, r, z, b);
            }
            c.set(x, PODIUM + 1, z, gold);
        }
    }
    // The entrance: 11 wide x 7 high in a gold frame.
    for x in f.cx - 6..=f.cx + 6 {
        for r in 1..=8i32 {
            let frame = (x - f.cx).abs() == 6 || r == 8;
            c.set(x, r, f.pz1, if frame { gold } else { air });
        }
    }
}

fn gaming_floor(c: &mut Canvas, f: &CasinoFrame, v: &Venue) {
    let purple = c.k("minecraft:purple_wool");
    let yellow = c.k("minecraft:yellow_wool");
    let node = c.k("minecraft:ochre_froglight[axis=y]");
    let stairs = c.k("minecraft:quartz_stairs[facing=north,half=bottom,shape=straight]");
    let quartz = c.k("minecraft:quartz_block");
    let stool = c.k("goudatry:casino_bar_stool[facing=north]");
    let back_bar = c.k("goudatry:casino_back_bar[facing=north]");
    let counter = c.k("goudatry:casino_bar_counter[facing=north]");
    let sconce = c.k("goudatry:casino_wall_sconce[facing=north]");
    let chandelier = c.k("goudatry:casino_chandelier[facing=north]");
    let glass = c.k("minecraft:light_blue_stained_glass");
    let gold = c.k("minecraft:gold_block");
    let ladder = c.k("minecraft:ladder[facing=north]");
    let air = c.air();
    for z in f.pz0 + 1..f.pz1 {
        for x in f.px0 + 1..f.px1 {
            let (a, b) = ((x + z).rem_euclid(6) == 0, (x - z).rem_euclid(6) == 0);
            c.set(x, 0, z, if a && b { node } else if a || b { yellow } else { purple });
            // Chandeliers under the podium roof on a 10-grid.
            if (x - f.cx).rem_euclid(10) == 5 && (z - f.cz).rem_euclid(10) == 5 && f.inner(x, z) > 10 {
                c.set(x, PODIUM - 1, z, chandelier);
            }
        }
    }
    // Wall sconces at rises 4 and 13 every 4, facing into the room.
    for z in f.pz0 + 1..f.pz1 {
        for x in f.px0 + 1..f.px1 {
            let i = f.inner(x, z);
            if i != 1 || (x + z).rem_euclid(4) != 0 {
                continue;
            }
            let facing = if z == f.pz0 + 1 {
                Dir::South
            } else if z == f.pz1 - 1 {
                Dir::North
            } else if x == f.px0 + 1 {
                Dir::East
            } else {
                Dir::West
            };
            let s = sconce.rotated(rot_of(facing));
            c.set(x, 4, z, s);
            c.set(x, 13, z, s);
        }
    }
    // Grand staircase, 5 wide, up to the mezzanine.
    for z in f.pz0 + 10..=f.pz0 + 17 {
        let rise = 1 + (f.pz0 + 17 - z);
        for x in f.cx - 2..=f.cx + 2 {
            if rise > 1 {
                c.col(x, z, 1, rise - 1, quartz);
            }
            c.set(x, rise, z, stairs);
        }
    }
    // The bar on the west wall: back bar, counter with returns, stools every 2.
    let (bz0, bz1) = (f.cz - 6, f.cz + 6);
    for z in bz0..=bz1 {
        c.set(f.px0 + 1, 1, z, back_bar.rotated(rot_of(Dir::East)));
        c.set(f.px0 + 3, 1, z, counter.rotated(rot_of(Dir::East)));
        if (z - bz0) % 2 == 1 {
            c.set(f.px0 + 4, 1, z, stool.rotated(rot_of(Dir::West)));
        }
    }
    c.set(f.px0 + 2, 1, bz0, counter.rotated(rot_of(Dir::North)));
    c.set(f.px0 + 2, 1, bz1, counter.rotated(rot_of(Dir::South)));
    // Stools at the slot machines and gaming tables (the machines are entities).
    for &(x, r, z, facing) in &v.slots {
        let (sx, sz) = facing.step();
        c.set(x + sx, r, z + sz, stool.rotated(rot_of(facing.opposite())));
    }
    for &(x, r, z) in &v.tables {
        for dx in -1..=1i32 {
            c.set(x + dx, r, z + 2, stool.rotated(rot_of(Dir::North)));
        }
    }
    // The glass lift tube to the hotel, with gold bands and a ladder inside.
    let (lx, lz) = f.lift();
    let top = PODIUM + 5 * casino_hotel::floors(f.height) - 4;
    for r in 1..=top {
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                c.set(lx + dx, r, lz + dz, if r % 5 == 0 { gold } else { glass });
            }
        }
    }
    c.col(lx, lz, 1, top, ladder);
    c.fill(lx - 1, lx - 1, 1, 2, lz, lz, air);
}

/// The rotation that turns a north-facing block to face `d`.
pub fn rot_of(d: Dir) -> crate::city::types::Rot {
    use crate::city::types::Rot;
    match d {
        Dir::North => Rot::R0,
        Dir::East => Rot::R90,
        Dir::South => Rot::R180,
        Dir::West => Rot::R270,
    }
}

fn mezzanine(c: &mut Canvas, f: &CasinoFrame) {
    let red = c.k("minecraft:red_wool");
    let purple = c.k("minecraft:purple_wool");
    let glow = c.k("minecraft:glowstone");
    let rail = c.k("minecraft:white_stained_glass");
    let stage = c.k("minecraft:polished_blackstone_slab[type=bottom]");
    let pole = c.k("minecraft:end_rod[facing=up]");
    let booth = c.k("goudatry:casino_booth[facing=north]");
    let cocktail = c.k("goudatry:casino_cocktail_table[facing=north]");
    let club = c.k("goudatry:casino_club_chair[facing=north]");
    let table = c.k("goudatry:city_restaurant_table[facing=north]");
    let chair = c.k("goudatry:city_dining_chair[facing=north]");
    let stool = c.k("goudatry:casino_bar_stool[facing=north]");
    let m = MEZZANINE;
    let r = m + 1;
    for z in f.pz0 + 1..f.pz1 {
        for x in f.px0 + 1..f.px1 {
            let i = f.inner(x, z);
            if i > 9 {
                continue;
            }
            let back = z < f.cz;
            let b = if (x - f.px0) % 5 == 0 && (z - f.pz0) % 5 == 0 { glow } else if back { purple } else { red };
            c.set(x, m, z, b);
            // Glass rail along the inner edge, open where the staircase lands.
            let landing = (x - f.cx).abs() <= 2 && z == f.pz0 + 9;
            if i == 9 && !landing {
                c.set(x, r, z, rail);
            }
        }
    }
    // The staircase lands through the mezzanine floor.
    let air = c.air();
    c.fill(f.cx - 2, f.cx + 2, m, m, f.pz0 + 10, f.pz0 + 10, air);
    // VIP: booths with cocktail tables along the back strip's ends.
    for x in [f.px0 + 2, f.px1 - 2] {
        for z in (f.pz0 + 2..=f.pz0 + 8).step_by(3) {
            c.set(x, r, z, booth.rotated(rot_of(if x < f.cx { Dir::East } else { Dir::West })));
            let tx = if x < f.cx { x + 1 } else { x - 1 };
            c.set(tx, r, z, cocktail);
        }
    }
    for dx in [-18, -16, -14, 14, 16, 18] {
        c.set(f.cx + dx, r, f.pz0 + 2, stool.rotated(rot_of(Dir::North)));
    }
    // Show lounge on the east strip: a slab stage with poles, booths facing it.
    for z in f.cz - 6..=f.cz + 6 {
        for x in f.px1 - 4..f.px1 {
            c.set(x, r, z, stage);
        }
    }
    for dz in [-4, 0, 4] {
        c.col(f.px1 - 6, f.cz + dz, r, r + 2, pole);
    }
    for z in (f.cz - 6..=f.cz + 6).step_by(3) {
        c.set(f.px1 - 8, r, z, booth.rotated(rot_of(Dir::East)));
        c.set(f.px1 - 7, r, z + 1, cocktail);
    }
    // West lounge: club chair pairs over cocktail tables.
    for z in (f.cz - 8..=f.cz + 8).step_by(4) {
        c.set(f.px0 + 3, r, z, club.rotated(rot_of(Dir::East)));
        c.set(f.px0 + 4, r, z, cocktail);
        c.set(f.px0 + 5, r, z, club.rotated(rot_of(Dir::West)));
    }
    // Steakhouse along the front strip: tables every 3 with a chair either side.
    for x in (f.px0 + 10..=f.px1 - 10).step_by(3) {
        let z = f.pz1 - 5;
        c.set(x, r, z, table);
        c.set(x, r, z - 1, chair.rotated(rot_of(Dir::South)));
        c.set(x, r, z + 1, chair.rotated(rot_of(Dir::North)));
    }
}

fn vault(c: &mut Canvas, f: &CasinoFrame) {
    let floor = c.k("minecraft:polished_deepslate");
    let gold = c.k("minecraft:gold_block");
    let iron = c.k("minecraft:iron_block");
    let stairs = c.k("minecraft:polished_deepslate_stairs[facing=south,half=bottom,shape=straight]");
    let rail = c.k("minecraft:chiseled_quartz_block");
    let boxes = c.k("goudatry:casino_deposit_boxes[facing=north]");
    let bars = c.k("goudatry:casino_gold_bars[facing=north]");
    let light = c.k("minecraft:glowstone");
    let air = c.air();
    let (x0, x1, z0, z1) = (f.cx - 9, f.cx + 12, f.pz0 + 1, f.pz0 + 13);
    // Shell: floor, walls and ceiling around rises -6..-1.
    for z in z0 - 1..=z1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            c.set(x, VAULT_FLOOR, z, if (x + z).rem_euclid(5) == 0 { gold } else { floor });
            let wall = x == x0 - 1 || x == x1 + 1 || z == z0 - 1 || z == z1 + 1;
            if wall {
                c.col(x, z, -6, -4, iron);
                c.col(x, z, -3, -1, floor);
            } else {
                c.col(x, z, -6, -1, air);
                if (x - x0) % 6 == 3 && (z - z0) % 6 == 3 {
                    c.set(x, -1, z, light);
                }
            }
        }
    }
    // Strongroom behind an iron divider with one gold-framed doorway.
    let wall_z = f.pz0 + 6;
    for x in x0..=x1 {
        c.col(x, wall_z, -6, -1, iron);
    }
    c.col(f.cx - 1, wall_z, -6, -3, gold);
    c.col(f.cx + 1, wall_z, -6, -3, gold);
    c.set(f.cx, -3, wall_z, gold);
    c.col(f.cx, wall_z, -6, -4, air);
    for z in z0..wall_z {
        for x in x0..=x1 {
            let facing = if z == z0 {
                Some(Dir::South)
            } else if x == x0 {
                Some(Dir::East)
            } else if x == x1 {
                Some(Dir::West)
            } else {
                None
            };
            if let Some(d) = facing {
                c.col(x, z, -5, -3, boxes.rotated(rot_of(d)));
            }
        }
    }
    for (x, z) in [(x0 + 1, z0 + 1), (x1 - 1, z0 + 1), (x0 + 1, wall_z - 1), (x1 - 1, wall_z - 1)] {
        c.set(x, -6, z, bars);
    }
    // The stair descent at dx 9..11, south of the vault, with a balustrade.
    for i in 0..6i32 {
        let z = f.pz0 + 19 - i;
        for x in f.cx + 9..=f.cx + 11 {
            c.col(x, z, -1 - i, 0, air);
            c.set(x, -1 - i, z, stairs.rotated(rot_of(Dir::North)));
            c.col(x, z, VAULT_FLOOR, -2 - i, floor);
        }
        c.col(f.cx + 8, z, VAULT_FLOOR, -1, floor);
        c.col(f.cx + 12, z, VAULT_FLOOR, -1, floor);
        c.set(f.cx + 8, 1, z, rail);
        c.set(f.cx + 12, 1, z, rail);
    }
    c.fill(f.cx + 8, f.cx + 12, 1, 1, f.pz0 + 20, f.pz0 + 20, rail);
    c.fill(f.cx + 9, f.cx + 11, 1, 1, f.pz0 + 20, f.pz0 + 20, air);
}
