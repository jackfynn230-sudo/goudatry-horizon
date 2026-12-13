//! Landmark kiosk links (spec §2.4): the `KIOSK_LINKS` carver pass.
//!
//! Each subway-linked landmark (launch complex, opera house, zoo, Star Labs,
//! stadium) has a glass kiosk at a fixed point of its own frame. A straight 3-wide
//! stair drops from the kiosk to the walking level of the landmark's branch
//! station, and a 3-wide passage runs from the stair foot to the nearest point of
//! the station's side wall (within the middle 19 blocks), where it opens onto
//! the platform.
//!
//! Simplified from Java: the link always goes to the landmark's own branch
//! station (spec §8.5's dead-end branch fix makes that the natural target), and
//! the passage is an L of two straight legs rather than a routed corridor. The
//! landmark writers keep the kiosk's stair box clear (landmark-local x `kx ± 2`,
//! z `kz - descent ..= kz + 1`).

use super::subway::{branches, kiosk, Branch, STATION_SIDE};
use crate::city::types::{BlockSink, ChunkCtx, CityPlan, LandmarkReservation, OverlayWriter, Plot};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:polished_andesite",
    "minecraft:stone_bricks",
    "minecraft:stone_brick_stairs[facing=south,half=bottom]",
    "minecraft:smooth_quartz",
    "minecraft:sea_lantern",
    "minecraft:light_blue_stained_glass",
    "minecraft:polished_deepslate",
];

const AIR: &str = "minecraft:air";
const FLOOR: &str = "minecraft:polished_andesite";
const WALL: &str = "minecraft:stone_bricks";
const TREAD: &str = "minecraft:stone_brick_stairs[facing=south,half=bottom]";
const CEILING: &str = "minecraft:smooth_quartz";
const LIGHT: &str = "minecraft:sea_lantern";
const GLASS: &str = "minecraft:light_blue_stained_glass";
const FRAME: &str = "minecraft:polished_deepslate";

/// Headroom of the stair and passage (air above the floor).
const HEAD: i32 = 4;
/// How far along the station the passage may meet its side wall.
const WALL_REACH: i32 = 9;

/// One landmark's link, resolved.
struct Link<'a> {
    r: &'a LandmarkReservation,
    b: Branch,
    /// The kiosk point (landmark-local).
    kx: i32,
    kz: i32,
    /// Kiosk floor (street level) and the passage floor (`walk - 1`).
    top: i32,
    bottom: i32,
}

impl<'a> Link<'a> {
    fn of(plan: &CityPlan, r: &'a LandmarkReservation, b: Branch) -> Option<Self> {
        let (kx, kz) = kiosk(r.kind)?;
        let bottom = b.walk(plan) - 1;
        let top = r.base_y;
        (top - bottom >= 4).then_some(Self { r, b, kx, kz, top, bottom })
    }

    fn descent(&self) -> i32 {
        self.top - self.bottom
    }

    /// The stair foot (landmark-local z): the passage starts here.
    fn foot_z(&self) -> i32 {
        self.kz - self.descent()
    }

    /// Station-frame (side, along) of the stair foot.
    fn foot(&self) -> (i32, i32) {
        let (x, z) = self.r.frame.to_world(self.kx, self.foot_z());
        self.b.station_coords(x, z)
    }

    /// The passage's two legs in station coordinates: first along the station
    /// axis at the foot's side, then across to the side wall.
    fn legs(&self) -> Option<(Plot, Plot, i32)> {
        let (s0, a0) = self.foot();
        if s0.abs() <= STATION_SIDE {
            return None;
        }
        let at = a0.clamp(-WALL_REACH, WALL_REACH);
        let wall = STATION_SIDE * s0.signum();
        let leg1 = Plot::new(s0 - 1, a0.min(at) - 1, s0 + 1, a0.max(at) + 1);
        let leg2 = Plot::new(s0.min(wall), at - 1, s0.max(wall), at + 1);
        Some((leg1, leg2, wall))
    }

    fn bounds(&self) -> Plot {
        let d = self.descent();
        let (x0, z0) = self.r.frame.to_world(self.kx - 3, self.kz - d - 1);
        let (x1, z1) = self.r.frame.to_world(self.kx + 3, self.kz + 2);
        let mut p = Plot::new(x0.min(x1), z0.min(z1), x0.max(x1), z0.max(z1));
        if let Some((l1, l2, _)) = self.legs() {
            for l in [l1.expand(1), l2.expand(1)] {
                let (ax, az) = self.b.world(l.min_x, l.min_z);
                let (bx, bz) = self.b.world(l.max_x, l.max_z);
                p = Plot::new(p.min_x.min(ax).min(bx), p.min_z.min(az).min(bz), p.max_x.max(ax).max(bx), p.max_z.max(az).max(bz));
            }
        }
        p
    }

    /// The stair and kiosk at one column (landmark-local lx, lz).
    /// `open`: the passage runs through this column, so no stair wall.
    fn stair(&self, sink: &mut dyn BlockSink, x: i32, z: i32, lx: i32, lz: i32, open: bool) {
        let (kx, kz, top) = (self.kx, self.kz, self.top);
        let foot = self.foot_z();
        let across = (lx - kx).abs();
        if across > 2 || lz < foot || lz > kz + 1 {
            return;
        }
        let rot = self.r.frame.rot;
        // The stair: tread i at lz = foot + i rises to the kiosk floor at lz = kz.
        if (foot..=kz).contains(&lz) {
            let y = self.bottom + (lz - foot);
            let ceiling = y + HEAD + 1;
            if across == 2 {
                if open {
                    return;
                }
                for yy in y..=ceiling.min(top) {
                    sink.set([x, yy, z], WALL);
                }
            } else {
                if lz == foot || lz == kz {
                    sink.set([x, y, z], FLOOR);
                } else {
                    sink.set_rotated([x, y, z], TREAD, rot);
                }
                for yy in y + 1..=(y + HEAD).max(top + HEAD) {
                    sink.set([x, yy, z], AIR);
                }
                if ceiling <= top {
                    let lit = across == 0 && (lz - foot).rem_euclid(8) == 4;
                    sink.set([x, ceiling, z], if lit { LIGHT } else { CEILING });
                }
            }
        }
        self.kiosk(sink, x, z, across, lz);
    }

    /// The glass kiosk over the stair's top four rows, open towards local +Z.
    fn kiosk(&self, sink: &mut dyn BlockSink, x: i32, z: i32, across: i32, lz: i32) {
        let (kz, top) = (self.kz, self.top);
        if lz < kz - 3 || lz > kz + 1 {
            return;
        }
        let edge = across == 2 || lz == kz - 3;
        let door = lz == kz + 1 && across <= 1;
        if lz == kz + 1 && !door || lz >= kz {
            sink.set([x, top, z], FLOOR);
        }
        for rise in 1..=HEAD {
            let block = if door && rise <= 3 {
                AIR
            } else if edge || lz == kz + 1 {
                if (across == 2 && (lz == kz - 3 || lz == kz + 1)) || rise == 1 { FRAME } else { GLASS }
            } else {
                AIR
            };
            sink.set([x, top + rise, z], block);
        }
        sink.set([x, top + HEAD + 1, z], if across == 0 && lz == kz - 1 { LIGHT } else { FRAME });
    }

    /// The passage at one column (station-frame side, along).
    fn in_passage(&self, side: i32, along: i32) -> bool {
        self.legs().is_some_and(|(l1, l2, _)| l1.contains(side, along) || l2.contains(side, along))
    }

    fn passage(&self, sink: &mut dyn BlockSink, x: i32, z: i32, side: i32, along: i32) {
        let Some((_, _, wall)) = self.legs() else { return };
        let inside = |s: i32, a: i32| self.in_passage(s, a);
        let y = self.bottom;
        if inside(side, along) {
            if side == wall {
                // The opening in the station's lining.
                for yy in y + 1..=y + HEAD {
                    sink.set([x, yy, z], AIR);
                }
                return;
            }
            sink.set([x, y, z], FLOOR);
            for yy in y + 1..=y + HEAD {
                sink.set([x, yy, z], AIR);
            }
            let lit = (side + along).rem_euclid(8) == 0;
            sink.set([x, y + HEAD + 1, z], if lit { LIGHT } else { CEILING });
        } else if (-1..=1).any(|ds| (-1..=1).any(|da| inside(side + ds, along + da))) && side.abs() > STATION_SIDE {
            for yy in y..=y + HEAD + 1 {
                sink.set([x, yy, z], WALL);
            }
        }
    }
}

/// The kiosk links (carver).
pub struct KioskLinks;

impl OverlayWriter for KioskLinks {
    fn name(&self) -> &'static str {
        "kiosk_links"
    }

    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink) {
        let area = chunk.plot();
        for (r, b) in branches(plan) {
            let Some(link) = Link::of(plan, r, b) else { continue };
            if !link.bounds().intersects(&area) {
                continue;
            }
            for ctx in chunk.columns {
                let (x, z) = (ctx.x, ctx.z);
                let (side, along) = link.b.station_coords(x, z);
                link.passage(sink, x, z, side, along);
                let (lx, lz) = link.r.frame.to_local(x, z);
                link.stair(sink, x, z, lx, lz, link.in_passage(side, along));
            }
        }
    }
}
