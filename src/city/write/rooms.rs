//! Room plans: every ordinary building is fully explorable (spec §4.4; Java
//! `MetropolitanRoomPlan`).
//!
//! Every block is a pure function of the building, the floor and the column, so a
//! building split across chunks lines up. Each floor gets two central spines (the
//! main corridor along the longer axis and the cross corridor from the entrance),
//! secondary corridors every 17 blocks across the floor, and double-loaded rows of
//! rooms between them. Rooms are subdivided along the corridor, get a real (open)
//! door, a ceiling light and furniture for the floor's use; apartment floors group
//! rooms into units of bedroom, living room and kitchen joined by internal doorways.

use super::bkeys::{k, run, Put};
use super::room_kinds;
use super::stairwell;
use crate::city::hash::mix64;
use crate::city::types::Dir;

/// What a floor is used for (spec §4.4 "Use per floor").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    Office,
    Apartment,
    Hotel,
    Penthouse,
    Shop,
    Restaurant,
    Classroom,
    Lab,
    Warehouse,
    Utility,
    Hospital,
    Gallery,
    Police,
    FireStation,
    Courthouse,
    Library,
}

/// Wall material and door wood (spec §4.4 "Finish").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finish {
    Glass,
    Plaster,
    Sandstone,
    Concrete,
    Industrial,
    Civic,
}

impl Finish {
    /// Door wood index for `Keys::door`: birch, oak, spruce, dark oak.
    fn wood(self) -> usize {
        match self {
            Finish::Glass => 0,
            Finish::Plaster | Finish::Concrete => 1,
            Finish::Sandstone | Finish::Industrial => 2,
            Finish::Civic => 3,
        }
    }
}

/// Storey height; every storey is 5 blocks.
pub const FH: i32 = 5;
const BAND: i32 = 17;

/// The building as the room plan sees it.
pub struct Shell<'a> {
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub stair_z: i32,
    pub seed: u64,
    pub finish: Finish,
    /// Whether the cell (x, z) at height `rel` above the base is inside the walls.
    pub interior: &'a dyn Fn(i32, i32, i32) -> bool,
}

impl Shell<'_> {
    pub fn cx(&self) -> i32 {
        (self.min_x + self.max_x).div_euclid(2)
    }

    pub fn cz(&self) -> i32 {
        (self.min_z + self.max_z).div_euclid(2)
    }

    pub fn corridors_along_x(&self) -> bool {
        let (w, d) = (self.max_x - self.min_x, self.max_z - self.min_z);
        if w != d { w > d } else { self.seed & 0x40 != 0 }
    }
}

/// One room cell's context: the room frame, the cell's place in it, and the room's openings.
pub struct Room<'a> {
    pub q: i32,
    pub r: i32,
    pub w: i32,
    pub d: i32,
    pub within: i32,
    pub in_: Dir,
    pub side: Dir,
    pub hash: u64,
    pub door_q: i32,
    pub aisle: bool,
    pub mid: i32,
    pub x: i32,
    pub z: i32,
    pub use_: Use,
    pub floor: i32,
    /// Rise of this floor's slab above the base.
    pub floor_rel: i32,
    pub corridor_door: bool,
    pub wide_opening: bool,
    pub left_opening: bool,
    pub right_opening: bool,
    pub opening_depth: i32,
    pub shell: &'a Shell<'a>,
}

impl Room<'_> {
    pub fn out(&self) -> Dir {
        self.in_.opposite()
    }

    /// Whether the room cell (q, r) at height y (1 = on the floor) is inside the walls.
    pub fn open_cell(&self, q: i32, r: i32, y: i32) -> bool {
        let (sx, sz) = self.side.step();
        let (ix, iz) = self.in_.step();
        let (dq, dr) = (q - self.q, r - self.r);
        let wx = self.x + sx * dq + ix * dr;
        let wz = self.z + sz * dq + iz * dr;
        (self.shell.interior)(wx, wz, self.floor_rel + y)
    }

    /// World column of room cell (0, 0): with the floor, it names the room.
    pub fn origin(&self) -> (i32, i32) {
        let (sx, sz) = self.side.step();
        let (ix, iz) = self.in_.step();
        (self.x - sx * self.q - ix * self.r, self.z - sz * self.q - iz * self.r)
    }

    /// Whether column q is off the aisle from the door.
    pub fn free(&self, q: i32) -> bool {
        q != self.door_q || !self.aisle
    }
}

fn pitch(use_: Use, floor: i32) -> i32 {
    if floor == 0 {
        return 10;
    }
    match use_ {
        Use::Apartment | Use::Hotel => 7,
        Use::Penthouse | Use::Shop | Use::Restaurant | Use::Classroom | Use::Hospital | Use::Library => 10,
        Use::Office | Use::Lab | Use::FireStation => 9,
        Use::Utility | Use::Police => 8,
        Use::Gallery | Use::Courthouse | Use::Warehouse => 12,
    }
}

/// The block for one interior cell, or `None` for air. `within` is the height above
/// this floor's slab (1..=4); `floor_rel` the slab's rise above the base. The stair
/// core is handled by the caller first.
pub fn state(shell: &Shell, use_: Use, floor: i32, floor_rel: i32, x: i32, z: i32, within: i32) -> Option<Put> {
    let kk = k();
    let ceiling = within == FH - 1;
    let dx = x - shell.cx();
    let dz = z - shell.cz();
    let stair_dz = z - shell.stair_z;

    // The stair lobby around the core and its approaches stay open.
    if dx.abs() <= 7 && stair_dz.abs() <= 4 || stairwell::approach(dx, stair_dz) {
        return (ceiling && dx.abs() == 6 && stair_dz.abs() == 3).then(|| kk.light(Dir::North).into());
    }
    let along_x = shell.corridors_along_x();
    let c = if along_x { dz } else { dx };
    let a = if along_x { dx } else { dz };
    let along_dir = if along_x { Dir::East } else { Dir::South };
    let cross_dir = if along_x { Dir::South } else { Dir::East };

    // Central spines.
    if c.abs() <= 1 {
        return (ceiling && c == 0 && a.rem_euclid(6) == 3).then(|| kk.light(along_dir).into());
    }
    if a.abs() <= 1 {
        return (ceiling && a == 0 && c.rem_euclid(6) == 3).then(|| kk.light(cross_dir).into());
    }
    if use_ == Use::Warehouse {
        return warehouse(shell, floor, a, c, within, ceiling, along_dir);
    }

    let (cmin, cmax, ccen) = if along_x { (shell.min_z, shell.max_z, shell.cz()) } else { (shell.min_x, shell.max_x, shell.cx()) };
    let (amin, amax, acen) = if along_x { (shell.min_x, shell.max_x, shell.cx()) } else { (shell.min_z, shell.max_z, shell.cz()) };
    let cross_half = if c > 0 { cmax - ccen } else { ccen - cmin };
    let along_half = if a > 0 { amax - acen } else { acen - amin };
    let t = c.abs() - 2;
    let t_max = cross_half - 3;
    if t_max < 0 || along_half - 3 < 0 || t > t_max {
        return None;
    }
    let (band, m) = (t / BAND, t % BAND);
    let (last_band, m_last) = (t_max / BAND, t_max % BAND);
    let last_partial = band == last_band && m_last < 15;
    if band == last_band && m_last <= 3 {
        // Too shallow for rooms: a walkway along the facade.
        return (ceiling && m == m_last.min(1) && a.rem_euclid(6) == 0).then(|| kk.light(along_dir).into());
    }

    // Which row of rooms, and how deep into it (1 = by the door wall).
    let (row, depth_in, door_wall, back_wall) = if m == 0 {
        (1, 0, true, false)
    } else if last_partial || m <= 6 {
        (1, m, false, false)
    } else if m == 7 {
        (1, 7, false, true)
    } else if m <= 13 {
        (2, 14 - m, false, false)
    } else if m == 14 {
        (2, 0, true, false)
    } else {
        return (ceiling && m == 15 && a.rem_euclid(6) == 0).then(|| kk.light(along_dir).into());
    };
    let room_depth = if row == 1 && last_partial { m_last } else { 6 };
    let sign_c: i32 = if c > 0 { 1 } else { -1 };
    let in_ = if sign_c * (if row == 1 { 1 } else { -1 }) > 0 { cross_dir } else { cross_dir.opposite() };
    let side = if a > 0 { along_dir } else { along_dir.opposite() };

    // Subdivide along the corridor.
    let pitch = pitch(use_, floor);
    let s = a.abs() - 2;
    let s_max = along_half - 3;
    let (mut kidx, mut q) = (s / pitch, s % pitch);
    let (k_last, q_last) = (s_max / pitch, s_max % pitch);
    let merged = k_last > 0 && q_last < 3;
    let k_eff = if merged { k_last - 1 } else { k_last };
    if merged && kidx == k_last {
        kidx = k_last - 1;
        q += pitch;
    }
    let width = if kidx < k_eff {
        pitch - 1
    } else if merged {
        pitch - 1 + q_last + 1
    } else {
        q_last
    };

    let room_hash = mix64(
        shell.seed
            ^ (floor as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (sign_c as i64 as u64).wrapping_mul(0x632B_E59B_D9B4_E019)
            ^ (band as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (row as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
            ^ ((if a > 0 { 1i64 } else { -1 }) as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ (kidx as u64).wrapping_mul(0x94D0_49BB_1331_11EB),
    );
    let lobby = floor == 0;
    let units = !lobby && matches!(use_, Use::Apartment | Use::Penthouse);
    let role = kidx.rem_euclid(3);
    let has_living = kidx - role + 1 <= k_eff;
    let corridor_door = !units || role == 1 || role == 0 && !has_living;
    let wide_opening = lobby || matches!(use_, Use::Gallery | Use::Shop | Use::Restaurant);
    let door_q = if width < 3 {
        1
    } else if wide_opening {
        (width + 1) / 2
    } else if room_hash & 2 != 0 {
        2
    } else {
        width - 1
    };
    let opening_depth = (room_depth - 1).clamp(1, 3);
    let left_opening = units && role != 0 && kidx <= k_eff;
    let right_opening = units && role != 2 && kidx < k_eff && has_living;

    let finish = shell.finish;
    let in_door = |q: i32| if wide_opening { (q - door_q).abs() <= 1 } else { q == door_q };
    if door_wall {
        if q == 0 {
            return Some(wall(finish, false, along_x).into());
        }
        if corridor_door && within <= 2 && in_door(q) {
            return if wide_opening {
                None
            } else {
                Some(kk.door(finish.wood(), in_, within == 2, room_hash & 4 != 0).into())
            };
        }
        let glazed = lobby || matches!(use_, Use::Shop | Use::Restaurant) || matches!(finish, Finish::Glass | Finish::Civic);
        return Some(wall(finish, glazed, along_x).into());
    }
    if back_wall {
        return Some(wall(finish, false, along_x).into());
    }
    if q == 0 {
        if left_opening && depth_in == opening_depth && within <= 2 {
            return None;
        }
        return Some(wall(finish, false, !along_x).into());
    }
    if kidx > k_eff {
        return None;
    }

    // Inside a room.
    let kind = room_kinds::kind(use_, floor, if units { role } else { -1 }, room_hash);
    if ceiling {
        return (depth_in == (room_depth + 1) / 2 && q == (width + 1) / 2).then(|| kk.light(side).into());
    }
    let carpet = |within: i32| (within == 1 && room_kinds::carpeted(kind)).then(|| room_kinds::carpet(kind, room_hash).into());
    if corridor_door && in_door(q) && depth_in <= 2 {
        return carpet(within);
    }
    if depth_in == opening_depth && (q == 1 && left_opening || q == width && right_opening) {
        return carpet(within);
    }
    let room = Room {
        q,
        r: depth_in,
        w: width,
        d: room_depth,
        within,
        in_,
        side,
        hash: room_hash,
        door_q,
        aisle: corridor_door && !wide_opening,
        mid: (width + 1) / 2,
        x,
        z,
        use_,
        floor,
        floor_rel,
        corridor_door,
        wide_opening,
        left_opening,
        right_opening,
        opening_depth,
        shell,
    };
    if let Some(layout) = room_kinds::pieces(kind, &room) {
        if let Some(p) = layout.at(q, depth_in, within) {
            return Some(p);
        }
        if layout.standing(q, depth_in) {
            return None;
        }
    }
    if let Some(p) = room_kinds::furnish(kind, &room) {
        return Some(p);
    }
    carpet(within)
}

fn warehouse(shell: &Shell, floor: i32, a: i32, c: i32, within: i32, ceiling: bool, along_dir: Dir) -> Option<Put> {
    let kk = k();
    let across = c.abs().rem_euclid(6);
    let along = a.abs().rem_euclid(12);
    if ceiling {
        return (across == 0 && a.rem_euclid(6) == 3).then(|| kk.light(along_dir).into());
    }
    if !(across == 3 && (2..=10).contains(&along)) {
        return None;
    }
    let cell = mix64(
        shell.seed
            ^ (floor as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (a as i64 as u64).wrapping_mul(0x632B_E59B_D9B4_E019)
            ^ (c as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    if along == 2 || along == 6 || along == 10 {
        return (within <= 3).then(|| kk.stripped_spruce_log.into());
    }
    match within {
        1 => Some(if cell & 3 == 0 { kk.crafting_table.into() } else { kk.barrel() }),
        2 => (cell & 4 != 0).then(|| kk.barrel()),
        3 => Some(kk.spruce_slab.into()),
        _ => None,
    }
}

/// A partition wall: corridor-facing walls are glazed for lobbies, shops,
/// restaurants and the glass and civic finishes (spec §4.4).
pub fn wall(finish: Finish, corridor_face: bool, runs_along_x: bool) -> crate::city::blocks::Blk {
    let kk = k();
    if corridor_face {
        return match finish {
            Finish::Glass | Finish::Plaster | Finish::Sandstone | Finish::Concrete => run(kk.white_pane_ns, !runs_along_x),
            Finish::Civic => run(kk.light_blue_pane_ns, !runs_along_x),
            Finish::Industrial => kk.gray_concrete,
        };
    }
    match finish {
        Finish::Glass | Finish::Concrete => kk.light_gray_concrete,
        Finish::Plaster => kk.white_concrete,
        Finish::Sandstone => kk.smooth_sandstone,
        Finish::Industrial => kk.gray_concrete,
        Finish::Civic => kk.smooth_quartz,
    }
}
