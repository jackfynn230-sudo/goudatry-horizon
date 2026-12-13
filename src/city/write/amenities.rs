//! Amenity lots (spec §4.11; Java `planAmenityColumn`): parks, playgrounds,
//! courts, plazas, parking, construction sites and utilities. Each column is a pure
//! function of the lot's `AmenitySpec` and its offset (dx, dz) from the footprint
//! centre.

use super::bkeys::{emit, face, k, run, Put, Site, BE_ANIMATION};
use super::fixture_layout::Piece;
use crate::city::blocks::Blk;
use crate::city::hash::mix64;
use crate::city::types::{AmenityKind, AmenitySpec, BlockSink, CityPlan, ColumnCtx, ColumnWriter, Dir, District, LotSpec, LotUse, Plot};

/// Amenity lots.
pub struct AmenityWriter;

impl ColumnWriter for AmenityWriter {
    fn name(&self) -> &'static str {
        "city/write/amenities"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        let key = plan.lot_at(x, z);
        plan.lot(key).use_ == LotUse::Amenity && matches!(plan.lot_plan(key).spec, LotSpec::Amenity(_))
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let lp = plan.lot_plan(ctx.lot);
        let LotSpec::Amenity(spec) = &lp.spec else { return };
        let plot = match spec.kind {
            AmenityKind::ParkingGarage => spec.plot.inset(3),
            _ => spec.plot,
        };
        if !plot.contains(ctx.x, ctx.z) {
            super::building::pave(ctx, sink, &plot);
            return;
        }
        let a = Am { s: spec, plot, district: ctx.district };
        a.column(ctx, sink);
    }
}

struct Am<'a> {
    s: &'a AmenitySpec,
    plot: Plot,
    district: District,
}

impl Am<'_> {
    fn base(&self) -> i32 {
        self.s.base_y
    }

    fn seed(&self) -> u64 {
        self.s.hash
    }

    fn site(&self) -> Site {
        Site { role: "amenity", district: self.district }
    }

    fn half(&self) -> (i32, i32) {
        ((self.plot.width() - 1) / 2, (self.plot.depth() - 1) / 2)
    }

    fn column(&self, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let kk = k();
        let (x, z) = (ctx.x, ctx.z);
        let base = self.base();
        let (cx, cz) = self.plot.centre();
        let (dx, dz) = (x - cx, z - cz);
        super::building::clear_above(ctx, sink, base);
        for y in base - 3..base {
            sink.put([x, y, z], kk.stone);
        }
        let edge = x == self.plot.min_x || x == self.plot.max_x || z == self.plot.min_z || z == self.plot.max_z;
        let grid = (x - self.plot.min_x).rem_euclid(8) == 0 && (z - self.plot.min_z).rem_euclid(8) == 0;
        if edge || grid {
            for y in (ctx.natural.ground + 1).max(base - 48)..base - 3 {
                sink.put([x, y, z], kk.stone_bricks);
            }
        }
        let put = |sink: &mut dyn BlockSink, rise: i32, b: Blk| sink.put([x, base + rise, z], b);
        let path = dx.abs() <= 1 || dz.abs() <= 1;
        use AmenityKind as K;
        let kind = self.s.kind;
        // Surface.
        let surface = match kind {
            K::FountainPark | K::Playground => {
                if edge || path { kk.smooth_stone } else { kk.grass_block }
            }
            K::Plaza => {
                if (x + z).rem_euclid(6) == 0 { kk.polished_andesite } else { kk.smooth_stone }
            }
            K::Basketball | K::Tennis => self.court_surface(dx, dz),
            K::ParkingLot => {
                let stripe = (x - self.plot.min_x - 3).rem_euclid(5) == 0 && (z - self.plot.min_z).rem_euclid(18) < 12;
                if stripe { kk.white_concrete } else { kk.gray_concrete }
            }
            K::ConstructionSite | K::BuildingInProgress => {
                if mix64(self.seed() ^ (x as u64) << 20 ^ z as u64) & 3 == 0 { kk.coarse_dirt } else { kk.gravel }
            }
            K::Substation => kk.gravel,
            K::ParkingGarage | K::PumpStation => kk.smooth_stone,
        };
        put(sink, 0, surface);

        match kind {
            K::FountainPark | K::Plaza => {
                if self.fountain(dx, dz, x, z, sink) {
                    return;
                }
                if kind == K::Plaza && self.cafe(dx, dz, x, z, sink) {
                    return;
                }
                if kind == K::FountainPark && self.playground(dx, -dz, x, z, sink) {
                    return;
                }
            }
            K::Playground => {
                if (-2..=3).contains(&dx) && (7..=12).contains(&dz) && !((2..=5).contains(&dx) && (9..=12).contains(&dz)) {
                    put(sink, 0, kk.sand);
                }
                if self.playground(dx, dz, x, z, sink) {
                    return;
                }
            }
            K::Basketball | K::Tennis => {
                if self.court_fixtures(dx, dz, x, z, sink) {
                    return;
                }
            }
            K::ConstructionSite | K::BuildingInProgress => {
                self.construction(dx, dz, x, z, sink);
                return;
            }
            K::ParkingGarage => {
                self.garage(dx, dz, x, z, sink);
                return;
            }
            K::Substation => {
                self.substation(dx, dz, x, z, sink);
                return;
            }
            K::PumpStation => {
                self.pump_station(dx, dz, x, z, sink);
                return;
            }
            K::ParkingLot => {}
        }
        // Common furniture: corner lamps, benches, topiary.
        let (hx, hz) = self.half();
        if dx.abs() == hx - 3 && dz.abs() == hz - 3 {
            for rise in 1..=4 {
                put(sink, rise, kk.iron_bars);
            }
            put(sink, 5, kk.sea_lantern);
            put(sink, 6, kk.polished_blackstone_slab);
            return;
        }
        if matches!(kind, K::ParkingLot | K::Basketball | K::Tennis) {
            return;
        }
        let bench_z = dz.abs() == 5 && (7..=9).contains(&dx.abs());
        let bench_x = dx.abs() == 5 && (7..=9).contains(&dz.abs());
        if bench_z || bench_x {
            let facing = if bench_z {
                if dz > 0 { Dir::North } else { Dir::South }
            } else if dx > 0 {
                Dir::West
            } else {
                Dir::East
            };
            put(sink, 1, face(kk.park_bench, facing));
            return;
        }
        for (tx, tz) in [(hx - 7, hz - 7), (-(hx - 7), hz - 7), (hx - 7, -(hz - 7)), (-(hx - 7), -(hz - 7))] {
            let (rx, rz) = (dx - tx, dz - tz);
            let r2 = rx * rx + rz * rz;
            if r2 > 5 {
                continue;
            }
            if rx == 0 && rz == 0 {
                for rise in 1..=3 {
                    put(sink, rise, kk.oak_fence);
                }
            }
            put(sink, 4, kk.moss_block);
            if r2 <= 2 {
                put(sink, 5, kk.moss_block);
            }
            return;
        }
    }

    /// Fountain: a quartz rim, a water basin, a pillar with the nozzle, and a drinking fountain.
    fn fountain(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) -> bool {
        let kk = k();
        let base = self.base();
        let r2 = dx * dx + dz * dz;
        if r2 <= 16 {
            if r2 >= 10 {
                sink.put([x, base, z], kk.quartz_block);
                sink.put([x, base + 1, z], kk.quartz_block);
            } else {
                sink.put([x, base - 1, z], kk.quartz_block);
                sink.put([x, base, z], kk.water);
                if r2 == 0 {
                    for rise in 1..=3 {
                        sink.put([x, base + rise, z], kk.quartz_pillar);
                    }
                    emit(sink, [x, base + 4, z], Put::with(kk.fountain_nozzle, BE_ANIMATION), self.site());
                }
            }
            return true;
        }
        if dx == -3 && dz == 9 {
            sink.put([x, base + 1, z], face(kk.drinking_fountain, Dir::North));
            return true;
        }
        false
    }

    /// Plaza cafe: 2-4 umbrella tables at the centre +-10 (half-size >= 15).
    fn cafe(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) -> bool {
        let (hx, hz) = self.half();
        if hx.min(hz) < 15 {
            return false;
        }
        let s = self.seed();
        let spots = [(-10, -10, true), (10, 10, true), (10, -10, s & 0x200 != 0), (-10, 10, s & 0x400 != 0)];
        for (px, pz, on) in spots {
            if !on || (dx - px).abs() > 1 || (dz - pz).abs() > 1 {
                continue;
            }
            for ([ox, oy, oz], put) in Piece::CafeUmbrellaTable.placed(Dir::North, 0) {
                // The 3x3 footprint centred on the spot.
                if ox == dx - px + cell_shift().0 && oz == dz - pz + cell_shift().1 {
                    emit(sink, [x, self.base() + 1 + oy, z], put, self.site());
                }
            }
            return true;
        }
        false
    }

    /// Slide, swing, seesaw and a climbing deck in the playground box.
    fn playground(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) -> bool {
        let (hx, hz) = self.half();
        if hx < 18 || hz < 18 {
            return false;
        }
        let kk = k();
        let base = self.base();
        let site = self.site();
        let east = Dir::East;
        match (dx, dz) {
            (7, -8) => {
                sink.put([x, base + 1, z], face(kk.slide_top, east));
                return true;
            }
            (8, -8) => {
                sink.put([x, base + 1, z], face(kk.slide_chute, east));
                return true;
            }
            (9, -8) => {
                sink.put([x, base + 1, z], face(kk.slide_exit, east));
                return true;
            }
            (-8, -8) => {
                sink.put([x, base + 1, z], kk.swing_frame);
                emit(sink, [x, base + 2, z], Put::with(kk.swing_seat, BE_ANIMATION), site);
                return true;
            }
            (13, 8) => {
                emit(sink, [x, base + 1, z], Put::with(face(kk.seesaw, Dir::East), BE_ANIMATION), site);
                return true;
            }
            _ => {}
        }
        // Climbing deck: x 2..5, z 9..12, spruce slab deck at rise 3, log posts, rails with gaps.
        if (2..=5).contains(&dx) && (9..=12).contains(&dz) {
            let corner = (dx == 2 || dx == 5) && (dz == 9 || dz == 12);
            if corner {
                for rise in 1..=4 {
                    sink.put([x, base + rise, z], kk.stripped_spruce_log);
                }
                return true;
            }
            sink.put([x, base + 3, z], kk.spruce_slab_top);
            let rim = dx == 2 || dx == 5 || dz == 9 || dz == 12;
            if rim && !(dz == 9 && (3..=4).contains(&dx)) && !(dx == 2 && dz == 11) {
                sink.put([x, base + 4, z], kk.spruce_fence);
            }
            return true;
        }
        // Two stair approaches: from the north at x 3..4 and from the west at z 11.
        let north = (3..=4).contains(&dx) && (6..=8).contains(&dz);
        let west = dz == 11 && (-1..=1).contains(&dx);
        if north || west {
            let (step, facing) = if north { (dz - 6, Dir::South) } else { (dx + 1, Dir::East) };
            for rise in 1..=step + 1 {
                let b = if rise == step + 1 { face(kk.polished_andesite_stairs, facing) } else { kk.polished_andesite };
                sink.put([x, base + rise, z], b);
            }
            return true;
        }
        false
    }

    fn court_surface(&self, dx: i32, dz: i32) -> Blk {
        let kk = k();
        if dx.abs() > 10 || dz.abs() > 16 {
            return kk.smooth_stone;
        }
        let border = dx.abs() == 10 || dz.abs() == 16;
        let line = if self.s.kind == AmenityKind::Basketball {
            border || dz == 0 || (dx.abs() == 3 && dz.abs() >= 11) || (dz.abs() == 11 && dx.abs() <= 3) || dx * dx + dz * dz == 9
        } else {
            border || dx.abs() == 8 || (dz.abs() == 9 && dx.abs() <= 8) || (dx == 0 && dz.abs() <= 9)
        };
        if line {
            kk.white_concrete
        } else if self.s.kind == AmenityKind::Basketball {
            kk.orange_terracotta
        } else {
            kk.green_concrete
        }
    }

    fn court_fixtures(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) -> bool {
        let kk = k();
        let base = self.base();
        if self.s.kind == AmenityKind::Tennis {
            if dz == 0 && dx.abs() <= 11 {
                let post = dx.abs() == 11;
                sink.put([x, base + 1, z], if post { kk.iron_bars } else { run(kk.iron_bars_ns, false) });
                return true;
            }
            return false;
        }
        if dx == 0 && dz.abs() == 15 {
            for rise in 1..=4 {
                sink.put([x, base + rise, z], kk.iron_bars);
            }
            return true;
        }
        if dx.abs() <= 1 && dz.abs() == 14 {
            sink.put([x, base + 4, z], kk.white_concrete);
            sink.put([x, base + 5, z], kk.white_concrete);
            return true;
        }
        false
    }

    /// Construction site and building in progress: frame, decks, scaffolding, a crane.
    fn construction(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) {
        let kk = k();
        let s = self.seed();
        let base = self.base();
        let in_progress = self.s.kind == AmenityKind::BuildingInProgress;
        let (phx, phz) = self.half();
        let hx = (9 + ((s >> 7) % 6) as i32).min(phx - 3);
        let hz = (9 + ((s >> 13) % 6) as i32).min(phz - 3);
        let height = if in_progress { 15 + ((s >> 19) % 11) as i32 } else { 8 + ((s >> 19) % 9) as i32 };
        let spacing = if (s >> 23) & 1 == 0 { 4 } else { 5 };
        let top_floor = (height / spacing) * spacing;
        if dx.abs() <= hx && dz.abs() <= hz {
            let column = (dx + hx).rem_euclid(6) == 0 && (dz + hz).rem_euclid(6) == 0 || dx.abs() == hx && dz.abs() == hz;
            if column {
                for rise in 1..=height {
                    sink.put([x, base + rise, z], kk.polished_deepslate);
                }
            } else {
                let mut rise = spacing;
                while rise <= top_floor {
                    let holes = if in_progress { 7 } else { 3 };
                    let h = mix64(s ^ (x as u64).wrapping_mul(0x9E37) ^ (z as u64).wrapping_mul(0x85EB) ^ rise as u64);
                    if rise < top_floor || h % holes != 0 {
                        sink.put([x, base + rise, z], kk.smooth_stone);
                    }
                    rise += spacing;
                }
            }
        } else if (dx == -hx - 1 && dz.rem_euclid(4) == 0 && dz.abs() <= hz) || (dz == -hz - 1 && dx.rem_euclid(4) == 0 && dx.abs() <= hx) {
            for rise in 1..=top_floor {
                sink.put([x, base + rise, z], kk.scaffolding);
            }
        }
        self.crane(x, z, sink);
    }

    /// The tower crane, its counterweight kept inside the lot (spec §8.5).
    fn crane(&self, x: i32, z: i32, sink: &mut dyn BlockSink) {
        let kk = k();
        let s = self.seed();
        let base = self.base();
        let (mx, mz) = (self.plot.min_x + 6, self.plot.min_z + 6);
        let mast = 27 + ((s >> 29) % 8) as i32;
        let top = base + mast;
        if (x == mx || x == mx + 1) && (z == mz || z == mz + 1) {
            for y in base + 1..=top {
                sink.put([x, y, z], kk.yellow_concrete);
            }
        }
        let boom_min = (mx - 8).max(self.plot.min_x + 1);
        let boom_max = (mx + 32).min(self.plot.max_x - 1);
        let on_row = z == mz || z == mz + 1;
        if on_row && (boom_min..=boom_max).contains(&x) {
            sink.put([x, top + 1, z], kk.yellow_concrete);
            if (x - mx).rem_euclid(4) == 0 {
                sink.put([x, top, z], kk.yellow_concrete);
            }
            if x < mx && x - boom_min <= 3 {
                sink.put([x, top, z], kk.black_concrete);
                sink.put([x, top - 1, z], kk.black_concrete);
            }
        }
        if x == boom_max - 1 && z == mz {
            for y in top - 10..=top {
                sink.put([x, y, z], kk.iron_bars);
            }
            sink.put([x, top - 11, z], kk.iron_block);
        }
        // The cab: a 4x4 ring round the mast below the boom.
        let ring = (mx - 1..=mx + 2).contains(&x) && (mz - 1..=mz + 2).contains(&z);
        let core = (mx..=mx + 1).contains(&x) && (mz..=mz + 1).contains(&z);
        if ring && !core {
            sink.put([x, top - 2, z], kk.yellow_concrete);
            sink.put([x, top - 1, z], kk.yellow_glass);
        }
    }

    /// Parking garage: decks every 4, perimeter columns and barriers, alternating ramps.
    fn garage(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) {
        let kk = k();
        let base = self.base();
        let p = self.plot;
        let decks = 3 + ((self.seed() >> 11) % 3) as i32;
        let height = decks * 4;
        let edge = x == p.min_x || x == p.max_x || z == p.min_z || z == p.max_z;
        let along = if x == p.min_x || x == p.max_x { z - p.min_z } else { x - p.min_x };
        if edge && along.rem_euclid(7) == 3 {
            for rise in 1..=height + 1 {
                sink.put([x, base + rise, z], kk.stone_bricks);
            }
            return;
        }
        let lane = dz.abs() <= 2;
        for level in 0..=decks {
            let deck = level * 4;
            // A ramp from this deck up to the next one, alternating direction per level.
            let ramp_step = if level < decks && lane {
                if level % 2 == 0 { Some(dx + 12) } else { Some(11 - dx) }
            } else {
                None
            }
            .filter(|i| (0..8).contains(i));
            let under_ramp = level > 0 && lane && {
                let i = if (level - 1) % 2 == 0 { dx + 12 } else { 11 - dx };
                (0..7).contains(&i)
            };
            if deck > 0 && !under_ramp {
                sink.put([x, base + deck, z], kk.smooth_stone);
            }
            if let Some(i) = ramp_step {
                let full = (i + 1) / 2;
                for r in 1..=full {
                    sink.put([x, base + deck + r, z], kk.smooth_stone);
                }
                if i % 2 == 0 {
                    sink.put([x, base + deck + full + 1, z], kk.smooth_stone_slab);
                }
            }
            if edge && !(level == 0 && dz.abs() <= 3) {
                let bars = if (x == p.min_x || x == p.max_x) && (z == p.min_z || z == p.max_z) {
                    kk.iron_bars_cross
                } else {
                    run(kk.iron_bars_ns, x == p.min_x || x == p.max_x)
                };
                sink.put([x, base + deck + 1, z], bars);
            }
            // Rails beside the ramp, following its slope.
            let i = if level % 2 == 0 { dx + 12 } else { 11 - dx };
            if dz.abs() == 3 && level < decks && (0..8).contains(&i) {
                sink.put([x, base + deck + 1 + (i + 1) / 2, z], run(kk.iron_bars_ns, false));
            }
        }
        if (dx.rem_euclid(9) == 4) && (dz.rem_euclid(9) == 4) && !lane {
            for level in 0..decks {
                sink.put([x, base + level * 4 + 3, z], kk.lantern_hang);
            }
        }
    }

    /// The fence shared by the substation and the pump station: 2 high, inset 3, a
    /// 5-wide gate on the north side.
    fn utility_fence(&self, dx: i32, x: i32, z: i32, sink: &mut dyn BlockSink) -> bool {
        let kk = k();
        let f = self.plot.inset(3);
        let on = f.contains(x, z) && (x == f.min_x || x == f.max_x || z == f.min_z || z == f.max_z);
        if !on {
            return false;
        }
        if z == f.min_z && dx.abs() <= 2 {
            return true;
        }
        let corner = (x == f.min_x || x == f.max_x) && (z == f.min_z || z == f.max_z);
        let bars = if corner { kk.iron_bars_cross } else { run(kk.iron_bars_ns, x == f.min_x || x == f.max_x) };
        for rise in 1..=2 {
            sink.put([x, self.base() + rise, z], bars);
        }
        true
    }

    fn substation(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) {
        if self.utility_fence(dx, x, z, sink) {
            return;
        }
        let kk = k();
        let base = self.base();
        let put = |sink: &mut dyn BlockSink, rise: i32, b: Blk| sink.put([x, base + rise, z], b);
        let ax = dx.abs();
        if ((8..=11).contains(&ax) || ax == 14) && dz.abs() <= 8 {
            for rise in 1..=3 {
                put(sink, rise, kk.iron_block);
            }
            put(sink, 4, kk.copper_block);
            return;
        }
        if dz.abs() == 12 && ax <= 14 {
            if ax % 4 == 0 {
                put(sink, 1, kk.stone_brick_wall);
                put(sink, 2, kk.stone_brick_wall);
            }
            put(sink, 3, kk.exposed_copper);
            return;
        }
        if dx == 0 && dz == 0 {
            for rise in 1..=12 {
                put(sink, rise, kk.iron_bars);
            }
            put(sink, 13, kk.redstone_lamp);
        }
    }

    fn pump_station(&self, dx: i32, dz: i32, x: i32, z: i32, sink: &mut dyn BlockSink) {
        if self.utility_fence(dx, x, z, sink) {
            return;
        }
        let kk = k();
        let base = self.base();
        let put = |sink: &mut dyn BlockSink, rise: i32, b: Blk| sink.put([x, base + rise, z], b);
        for tx in [-12, 12] {
            let (rx, rz) = (dx - tx, dz);
            let r2 = rx * rx + rz * rz;
            if r2 <= 64 {
                if r2 >= 36 {
                    for rise in 1..=9 {
                        put(sink, rise, kk.light_gray_concrete);
                    }
                }
                put(sink, 10, kk.iron_block);
                return;
            }
        }
        if dz == 0 && dx.abs() <= 4 {
            put(sink, 4, kk.oxidized_copper);
            return;
        }
        if (-7..=7).contains(&dx) && (13..=24).contains(&dz) {
            let wall = dx.abs() == 7 || dz == 13 || dz == 24;
            if wall {
                let corner = dx.abs() == 7 && (dz == 13 || dz == 24);
                let door = dz == 13 && dx == 0;
                for rise in 1..=7 {
                    let b = if door && rise <= 2 {
                        kk.air
                    } else if !corner && (3..=4).contains(&rise) {
                        kk.glass
                    } else {
                        kk.stone_bricks
                    };
                    put(sink, rise, b);
                }
            } else if dz == 18 && dx.abs() <= 4 && dx != 0 {
                put(sink, 1, kk.iron_block);
                put(sink, 2, kk.oxidized_copper);
            }
            put(sink, 8, kk.smooth_stone);
        }
    }
}

/// Offset that centres the umbrella table's 3x3 footprint on its spot.
fn cell_shift() -> (i32, i32) {
    let cells: Vec<[i32; 3]> = Piece::CafeUmbrellaTable.placed(Dir::North, 0).map(|(p, _)| p).collect();
    let (min_x, max_x) = (cells.iter().map(|c| c[0]).min().unwrap_or(0), cells.iter().map(|c| c[0]).max().unwrap_or(0));
    let (min_z, max_z) = (cells.iter().map(|c| c[2]).min().unwrap_or(0), cells.iter().map(|c| c[2]).max().unwrap_or(0));
    ((min_x + max_x) / 2, (min_z + max_z) / 2)
}
