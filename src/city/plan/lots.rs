//! Lot uses (spec §4.2 chooser), service sites (§4.13-4.15 placement only), and
//! the lazy lot specs (`BuildingSpec`, `HouseSpec`, `AmenitySpec`; specs only, the
//! writers belong to the building and landmark passes).
//!
//! Each lot is offered, in order, to: a landmark reservation, a skyline signature
//! site, the fixed service sites, then (sharing the lot with a subway entrance) a
//! building, a house neighbourhood, an amenity, and bare graded ground. Fringe lots
//! must also pass the outer-parcel test (dry, moderate ground) or stay natural.
//!
//! **Pads.** Every footprint the city grades flat (buildings, houses, amenities,
//! signature sites, station plazas, the depot and its neighbours) is kept eagerly
//! per lot, so the reshape can level it and ramp an apron to the street; the
//! heavier specs are built lazily from the same functions, so both agree.

use crate::city::hash::{mix64, K1, K2};
use crate::city::types::{
    cheb, AmenityKind, AmenitySpec, Axis, BuildingSpec, CityPlan, Civic, DepotSite, Dir, District, GroundUse, HouseSpec,
    HouseStyle, LotCell, LotKey, LotPlan, LotSpec, LotUse, Massing, Natural, Palette, Plot, Service, LOT, LOT_REACH,
    STOREY,
};
use crate::terrain::geography::{MAX_Y, MIN_Y};
use crate::terrain::World;

use super::grades::{grid_at, APRON};
use super::roads::Lane;
use super::zones::historic;

/// One flat footprint: `plot` at grade `y`, with an apron of `apron` blocks ramping
/// to the street around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    pub plot: Plot,
    pub y: i32,
    pub apron: i32,
}

/// The pads of every lot.
#[derive(Clone, Debug, Default)]
pub struct Pads {
    /// Per lot (the plan's lot grid order): first pad and count.
    index: Vec<(u32, u8)>,
    list: Vec<Pad>,
}

fn lot_index(key: LotKey) -> Option<usize> {
    let span = 2 * LOT_REACH;
    let (i, k) = (key.x + LOT_REACH, key.z + LOT_REACH);
    ((0..span).contains(&i) && (0..span).contains(&k)).then(|| (i + span * k) as usize)
}

impl Pads {
    /// The pads of lot `key`.
    pub fn of(&self, key: LotKey) -> &[Pad] {
        let Some(&(start, n)) = lot_index(key).and_then(|i| self.index.get(i)) else { return &[] };
        &self.list[start as usize..start as usize + n as usize]
    }
}

// ---------------------------------------------------------------------------
// Lot geometry
// ---------------------------------------------------------------------------

/// The road on one side of a lot, read at the side's midpoint.
pub fn side_lane(plan: &CityPlan, key: LotKey, side: Dir) -> Option<Lane> {
    let (x0, z0) = key.min_offset();
    let (xc, zc) = (x0 + LOT / 2, z0 + LOT / 2);
    let roads = &plan.data.roads;
    match side {
        Dir::West => roads.lane(Axis::X, key.x, x0, zc),
        Dir::East => roads.lane(Axis::X, key.x + 1, x0 + LOT, zc),
        Dir::North => roads.lane(Axis::Z, key.z, xc, z0),
        Dir::South => roads.lane(Axis::Z, key.z + 1, xc, z0 + LOT),
    }
}

/// `CityPlan::lot_inset_plot`: the lot minus `halfWidth + 4` from each street's
/// centreline (4 where no street runs).
pub fn inset_plot(plan: &CityPlan, key: LotKey) -> Plot {
    let lot = plan.lot_plot(key);
    let inset = |d: Dir| side_lane(plan, key, d).map_or(4, |l| l.hw + 4);
    Plot::new(
        lot.min_x + inset(Dir::West),
        lot.min_z + inset(Dir::North),
        lot.max_x + 1 - inset(Dir::East),
        lot.max_z + 1 - inset(Dir::South),
    )
}

/// The lot sides that face a paved street: bit 1 = S, 2 = E, 4 = N, 8 = W.
pub fn door_mask(plan: &CityPlan, key: LotKey) -> u32 {
    let mut m = 0;
    for (bit, d) in [(1, Dir::South), (2, Dir::East), (4, Dir::North), (8, Dir::West)] {
        if side_lane(plan, key, d).is_some_and(|l| l.paved()) {
            m |= bit;
        }
    }
    m
}

/// The `roll % popcount`-th set side of `mask`, in S, E, N, W order.
fn pick_side(roll: u64, mask: u32) -> Option<Dir> {
    let n = mask.count_ones() as u64;
    if n == 0 {
        return None;
    }
    let mut k = roll % n;
    for (bit, d) in [(1, Dir::South), (2, Dir::East), (4, Dir::North), (8, Dir::West)] {
        if mask & bit != 0 {
            if k == 0 {
                return Some(d);
            }
            k -= 1;
        }
    }
    None
}

/// The entrance-side datum of a footprint: the grade on its sidewalk, two blocks
/// out from the middle of side `d`, rounded up (a half step never leaves the floor
/// below the walk).
pub fn sidewalk_datum(plan: &CityPlan, plot: &Plot, d: Dir) -> i32 {
    let (mx, mz) = plot.centre();
    let (x, z) = match d {
        Dir::South => (mx, plot.max_z + 2),
        Dir::North => (mx, plot.min_z - 2),
        Dir::East => (plot.max_x + 2, mz),
        Dir::West => (plot.min_x - 2, mz),
    };
    grid_at(plan, x, z).ceil() as i32
}

fn touches_landmark(plan: &CityPlan, p: &Plot) -> bool {
    plan.landmarks.iter().any(|l| l.plot.expand(2).intersects(p))
}

// ---------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------

/// `buildingSeed` (spec §4.2).
pub fn building_hash(plan: &CityPlan, key: LotKey) -> u64 {
    mix64(
        plan.layout_seed
            ^ (key.x as i64 as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ (key.z as i64 as u64).wrapping_mul(0xA5A3_564E_27F8_862B)
            ^ 0x4255_494C_4449_4E47, // "BUILDING"
    )
}

/// A building's footprint, door side, subway entrance box and base Y. On a station
/// entrance lot the building takes the largest remainder plot beside the entrance
/// box (each side at least 19), its door facing the station plaza.
pub fn building_frame(plan: &CityPlan, key: LotKey, h: u64) -> Option<(Plot, Dir, Option<Plot>, i32)> {
    let foot = inset_plot(plan, key);
    if foot.width() < 19 || foot.depth() < 19 {
        return None;
    }
    if let Some(&(si, clear)) = plan.data.entrances.get(&key) {
        let grade = plan.data.stations.get(si).and_then(|s| s.entrance).map(|e| e.grade)?;
        let parts = [
            (Plot::new(foot.min_x, foot.min_z, clear.min_x - 1, foot.max_z), Dir::East),
            (Plot::new(clear.max_x + 1, foot.min_z, foot.max_x, foot.max_z), Dir::West),
            (Plot::new(foot.min_x, foot.min_z, foot.max_x, clear.min_z - 1), Dir::South),
            (Plot::new(foot.min_x, clear.max_z + 1, foot.max_x, foot.max_z), Dir::North),
        ];
        let best = parts
            .into_iter()
            .filter(|(p, _)| p.width() >= 19 && p.depth() >= 19)
            .max_by_key(|(p, _)| p.width() * p.depth())?;
        return Some((best.0, best.1, Some(clear), grade));
    }
    let door = pick_side(h >> 48, door_mask(plan, key)).unwrap_or(Dir::South);
    Some((foot, door, None, sidewalk_datum(plan, &foot, door)))
}

const CIVICS: [Civic; 6] = [Civic::Police, Civic::Fire, Civic::Hospital, Civic::Library, Civic::Courthouse, Civic::Museum];
const MASSINGS: [Massing; 6] =
    [Massing::Slab, Massing::Stepped, Massing::PodiumTower, Massing::TerracedTower, Massing::TaperedTower, Massing::ChamferedTower];

macro_rules! mc {
    ($($b:literal),* $(,)?) => { &[$(concat!("minecraft:", $b)),*] };
}

/// (wall, glass, frame, accent) lists per district (spec §4.2 "Palettes").
fn palette_lists(d: District) -> [&'static [&'static str]; 4] {
    match d {
        District::Skyline => [
            mc!["gray_concrete", "light_gray_concrete", "white_concrete", "gray_terracotta", "polished_andesite", "quartz_block", "deepslate_bricks"],
            mc!["light_blue_stained_glass", "cyan_stained_glass", "blue_stained_glass", "gray_stained_glass", "tinted_glass"],
            mc!["polished_deepslate", "smooth_stone", "polished_andesite", "quartz_block", "deepslate_tiles"],
            mc!["iron_block", "cut_copper", "polished_andesite", "quartz_block"],
        ],
        District::Downtown => [
            mc!["light_gray_concrete", "white_terracotta", "calcite", "stone_bricks", "bricks", "light_gray_terracotta"],
            mc!["light_blue_stained_glass", "cyan_stained_glass", "gray_stained_glass"],
            mc!["polished_deepslate", "polished_andesite", "smooth_stone", "stone_bricks"],
            mc!["stone_bricks", "smooth_sandstone", "tuff_bricks", "cut_copper"],
        ],
        District::MixedUse | District::Civic | District::Park => [
            mc!["white_concrete", "smooth_sandstone", "bricks", "calcite", "white_terracotta", "tuff_bricks"],
            mc!["cyan_stained_glass", "light_blue_stained_glass", "blue_stained_glass"],
            mc!["smooth_stone", "quartz_block", "stone_bricks", "polished_andesite"],
            mc!["bricks", "smooth_quartz", "polished_tuff", "cut_sandstone"],
        ],
        District::Residential => [
            mc!["bricks", "mud_bricks", "white_terracotta", "yellow_terracotta", "light_gray_terracotta", "smooth_sandstone"],
            mc!["black_stained_glass", "gray_stained_glass", "light_blue_stained_glass"],
            mc!["stone_bricks", "polished_andesite", "smooth_sandstone", "quartz_block"],
            mc!["smooth_sandstone", "mud_bricks", "stone_bricks", "dark_oak_planks"],
        ],
        District::Industrial => [
            mc!["gray_concrete", "stone_bricks", "tuff_bricks", "gray_terracotta", "deepslate_bricks"],
            mc!["tinted_glass", "gray_stained_glass", "black_stained_glass"],
            mc!["polished_deepslate", "polished_andesite", "deepslate_tiles"],
            mc!["cut_copper", "tuff_bricks", "deepslate_tiles", "iron_block"],
        ],
        District::Waterfront => [
            mc!["white_concrete", "smooth_quartz", "calcite", "light_gray_concrete", "smooth_sandstone"],
            mc!["blue_stained_glass", "light_blue_stained_glass", "cyan_stained_glass"],
            mc!["quartz_block", "smooth_stone", "polished_andesite"],
            mc!["cut_sandstone", "smooth_quartz", "polished_andesite", "prismarine_bricks"],
        ],
    }
}

fn palette(d: District, civic: Option<Civic>, h: u64) -> Palette {
    if let Some(c) = civic {
        let (wall, glass, frame) = match c {
            Civic::Fire => ("minecraft:red_concrete", "minecraft:light_blue_stained_glass", "minecraft:polished_deepslate"),
            Civic::Police => ("minecraft:white_concrete", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Hospital => ("minecraft:white_concrete", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Library => ("minecraft:bricks", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Courthouse => ("minecraft:quartz_block", "minecraft:light_blue_stained_glass", "minecraft:stone_bricks"),
            Civic::Museum => ("minecraft:calcite", "minecraft:tinted_glass", "minecraft:stone_bricks"),
        };
        return Palette { wall, glass, frame, accent: frame };
    }
    let [w, g, f, a] = palette_lists(d);
    let pick = |shift: u32, l: &[&'static str]| l[((h >> shift) % l.len() as u64) as usize];
    Palette { wall: pick(8, w), glass: pick(15, g), frame: pick(22, f), accent: pick(36, a) }
}

/// (min, var) height (spec §4.2 "Height").
fn height_range(d: District, civic: Option<Civic>) -> (i32, i32) {
    match civic {
        Some(Civic::Fire) => (10, 5),
        Some(Civic::Police) => (15, 8),
        Some(Civic::Hospital) => (25, 17),
        Some(Civic::Library) => (14, 8),
        Some(Civic::Courthouse) => (19, 11),
        Some(Civic::Museum) => (17, 11),
        None => match d {
            District::Skyline => (86, 146),
            District::Downtown => (34, 34),
            District::MixedUse => (22, 22),
            District::Residential => (20, 30),
            District::Industrial => (11, 11),
            District::Waterfront => (18, 18),
            District::Civic | District::Park => (22, 22),
        },
    }
}

/// Food-shop kinds as `GroundUse::FoodShop` indexes them: PIZZA, RAMEN, TACOS,
/// BBQ, BAKERY (restaurants, 0..5), then GROCERY (5).
pub const GROCERY: u8 = 5;

/// Spec §4.12: the bank branch or food shop replacing the ground storey, if any.
fn ground_use(d: District, massing: Massing, plot: &Plot, core: bool, floors: i32, h: u64) -> GroundUse {
    if !core || massing == Massing::ConstructionSkyscraper {
        return GroundUse::Standard;
    }
    let (w, dp) = (plot.width(), plot.depth());
    if matches!(d, District::Downtown | District::MixedUse) && w >= 52 && dp >= 52 {
        let sel = mix64(h ^ 0x4241_4E4B_4252_414E);
        if (d == District::Downtown && sel % 17 == 0) || (d == District::MixedUse && sel % 29 == 0) {
            return GroundUse::Bank;
        }
    }
    if matches!(d, District::Downtown | District::MixedUse | District::Waterfront) && w >= 60 && dp >= 60 {
        let sel = mix64(h ^ 0x5354_4F52_4546_4F4F);
        let restaurant = |s: u64| GroundUse::FoodShop((s % 5) as u8);
        // The ground floor's use (spec §4.4): mixed-use RESTAURANT or SHOP,
        // waterfront RESTAURANT, downtown OFFICE (unless penthouse or hotel).
        return match d {
            District::Waterfront => restaurant(sel),
            District::MixedUse if h % 3 == 0 => restaurant(sel),
            District::MixedUse if sel % 3 == 0 => GroundUse::FoodShop(GROCERY),
            District::Downtown if floors > 2 && h % 7 != 0 && sel % 7 == 0 => {
                if (sel >> 8) & 1 == 0 { GroundUse::FoodShop(GROCERY) } else { restaurant(sel >> 9) }
            }
            _ => GroundUse::Standard,
        };
    }
    GroundUse::Standard
}

/// Spec §4.2: the building of lot `key`.
pub fn building_spec(plan: &CityPlan, key: LotKey, cell: LotCell) -> Option<BuildingSpec> {
    let h = building_hash(plan, key);
    let (plot, door, entrance, base_y) = building_frame(plan, key, h)?;
    let d = cell.district;
    let civic = (d == District::Civic).then(|| CIVICS[((h >> 38) % 6) as usize]);
    let massing = if d == District::Skyline && (h >> 20) % 100 < 16 {
        Massing::ConstructionSkyscraper
    } else if d == District::Residential {
        if h & 4 == 0 { Massing::CourtyardU } else { Massing::CourtyardL }
    } else if let Some(c) = civic {
        match c {
            Civic::Hospital => Massing::PodiumTower,
            Civic::Courthouse => Massing::Stepped,
            _ => Massing::Slab,
        }
    } else {
        MASSINGS[((h >> 55) % 6) as usize]
    };
    let height = if massing == Massing::ConstructionSkyscraper {
        150.min(MAX_Y - base_y - 34)
    } else {
        let (min, var) = height_range(d, civic);
        (min + ((h >> 31) % (var as u64 + 1)) as i32).min(MAX_Y - base_y - 8)
    };
    let height = (height / STOREY * STOREY).max(10);
    Some(BuildingSpec {
        lot: key,
        plot,
        base_y,
        height,
        district: d,
        civic,
        massing,
        door,
        palette: palette(d, civic, h),
        ground: ground_use(d, massing, &plot, historic(key), height / STOREY, h),
        entrance,
        hash: h,
    })
}

// ---------------------------------------------------------------------------
// Houses
// ---------------------------------------------------------------------------

/// Spec §4.10: the four quadrant houses (a parcel touching a landmark is dropped).
/// The parcels split the inset lot about a 3-wide walk; doors face the walk.
pub fn house_specs(plan: &CityPlan, key: LotKey) -> [Option<HouseSpec>; 4] {
    let foot = inset_plot(plan, key);
    let (mx, mz) = foot.centre();
    let (cdx, cdz) = key.centre_offset();
    let far = cheb(cdx, cdz) > 1800;
    let mut out = [None; 4];
    for qz in 0..2 {
        for qx in 0..2 {
            let parcel = Plot::new(
                if qx == 0 { foot.min_x } else { mx + 2 },
                if qz == 0 { foot.min_z } else { mz + 2 },
                if qx == 0 { mx - 2 } else { foot.max_x },
                if qz == 0 { mz - 2 } else { foot.max_z },
            );
            if parcel.is_empty() || touches_landmark(plan, &parcel) {
                continue;
            }
            let h = mix64(
                plan.layout_seed
                    ^ (key.x as i64 as u64).wrapping_mul(K1)
                    ^ (key.z as i64 as u64).wrapping_mul(K2)
                    ^ (qx as u64).wrapping_mul(31)
                    ^ (qz as u64).wrapping_mul(131),
            );
            let mut ix = 3 + ((h >> 8) % 3) as i32;
            let mut iz = 4 + ((h >> 14) % 3) as i32;
            if far {
                ix += 4;
                iz += 5;
            }
            let footprint = Plot::new(parcel.min_x + ix, parcel.min_z + iz, parcel.max_x - ix, parcel.max_z - iz);
            if footprint.width() < 7 || footprint.depth() < 7 {
                continue;
            }
            let door = if qz == 0 { Dir::South } else { Dir::North };
            let style = match (h >> 39) % 4 {
                1 => HouseStyle::ModernVilla,
                2 => HouseStyle::GablePorch,
                _ => HouseStyle::Gable,
            };
            out[(qx + 2 * qz) as usize] = Some(HouseSpec {
                parcel,
                footprint,
                base_y: sidewalk_datum(plan, &footprint, door),
                storeys: 1 + ((h >> 21) % 2) as i32,
                door,
                style,
                palette: ((h >> 29) % 9) as u8,
                hash: h,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Amenities
// ---------------------------------------------------------------------------

/// Spec §4.11: the amenity of lot `key`.
pub fn amenity_spec(plan: &CityPlan, key: LotKey, cell: LotCell) -> AmenitySpec {
    let seed = mix64(
        plan.layout_seed
            ^ (key.x as i64 as u64).wrapping_mul(0xA24B_AED4_963E_E407)
            ^ (key.z as i64 as u64).wrapping_mul(0x9FB2_1C65_1E98_DF25)
            ^ 0x5041_524B_504C_415A, // "PARKPLAZ"
    );
    let roll = (seed >> 17) % 100;
    let general = |r: u64| match r {
        0..18 => AmenityKind::ConstructionSite,
        18..34 => AmenityKind::BuildingInProgress,
        34..57 => AmenityKind::ParkingGarage,
        57..76 => AmenityKind::ParkingLot,
        76..87 => AmenityKind::Plaza,
        _ => AmenityKind::FountainPark,
    };
    let kind = match cell.district {
        District::Park => match roll {
            0..24 => AmenityKind::FountainPark,
            24..47 => AmenityKind::Playground,
            47..70 => AmenityKind::Basketball,
            70..88 => AmenityKind::Tennis,
            _ => AmenityKind::Plaza,
        },
        District::Industrial => match roll {
            0..12 => AmenityKind::Substation,
            12..18 => AmenityKind::PumpStation,
            r => general(r),
        },
        _ => general(roll),
    };
    let plot = inset_plot(plan, key);
    let access = pick_side(seed >> 40, door_mask(plan, key)).unwrap_or(Dir::South);
    AmenitySpec { lot: key, kind, plot, base_y: sidewalk_datum(plan, &plot, access), access, hash: seed }
}

// ---------------------------------------------------------------------------
// The lazy lot plan
// ---------------------------------------------------------------------------

/// `CityPlan::lot_plan`'s builder.
pub fn build_lot_plan(plan: &CityPlan, key: LotKey) -> LotPlan {
    let cell = plan.lot(key);
    let spec = match cell.use_ {
        LotUse::Building => building_spec(plan, key, cell).map_or(LotSpec::None, LotSpec::Building),
        LotUse::Houses => LotSpec::Houses(house_specs(plan, key)),
        LotUse::Amenity => LotSpec::Amenity(amenity_spec(plan, key, cell)),
        LotUse::Signature(_) => plan.signatures.iter().find(|s| s.lot == key).map_or(LotSpec::None, |s| LotSpec::Signature(*s)),
        _ => LotSpec::None,
    };
    LotPlan { key, cell, plot: plan.lot_plot(key), spec }
}

// ---------------------------------------------------------------------------
// Service sites (spec §4.13-4.15 placement)
// ---------------------------------------------------------------------------

/// Whether a core lot is free for a service site.
fn service_free(plan: &CityPlan, key: LotKey) -> bool {
    let plot = plan.lot_plot(key);
    let d = &plan.data;
    historic(key)
        && !plan.signatures.iter().any(|s| s.lot == key)
        && !d.entrances.contains_key(&key)
        && !plan.landmarks.iter().any(|l| l.plot.intersects(&plot))
        && d.coast_box.is_none_or(|c| !c.intersects(&plot))
        && !d.rural.iter().any(|r| r.plot.intersects(&plot))
        && d.depot.is_none_or(|s| s.lot != key)
        && d.works != Some(key)
        && !d.rescue.contains(&key)
        && plan.lot(key).district != District::Park
}

/// Snaps a world coordinate into [3, 12] of its chunk.
fn snap(w: i32) -> i32 {
    let m = w.rem_euclid(16);
    if m < 3 {
        w + 3 - m
    } else if m > 12 {
        w - (m - 12)
    } else {
        w
    }
}

/// Spec §4.13: the depot search (ring lots ~1,150-1,820 out, nearest first,
/// MIXED_USE, INDUSTRIAL, then DOWNTOWN and SKYLINE; a facing street, a flat 63-deep site). Then the works
/// yard and the rescue lots along the depot street. A city without a depot site
/// still stands (Jack's call: the city matters more).
pub fn service_sites(plan: &mut CityPlan, _world: &World) {
    let mut cands = Vec::new();
    for cz in -19..=18 {
        for cx in -19..=18 {
            let v = (2 * cx + 1) * (2 * cx + 1) + (2 * cz + 1) * (2 * cz + 1);
            if (24 * 24..=38 * 38).contains(&v) {
                cands.push((v, cz, cx));
            }
        }
    }
    cands.sort_unstable();
    // The v3 zone map makes this ring towers and commercial (only the radial rules
    // inside 640 give MIXED_USE or INDUSTRIAL), so after the spec's two passes the
    // search also takes DOWNTOWN and then SKYLINE lots rather than lose the depot.
    'search: for pass in [District::MixedUse, District::Industrial, District::Downtown, District::Skyline] {
        for &(_, cz, cx) in &cands {
            let key = LotKey::new(cx, cz);
            if plan.lot(key).district != pass || !service_free(plan, key) {
                continue;
            }
            let plot = plan.lot_plot(key);
            if plan.cheb(plot.min_x, plot.min_z).max(plan.cheb(plot.max_x, plot.max_z)) > 2352 - 32 {
                continue;
            }
            if let Some(v) = &plan.data.volcanoes {
                let (mx, mz) = plot.centre();
                if super::placement::volcano_strength(v, mx, mz) > 0.0 {
                    continue;
                }
            }
            for inward in [Dir::East, Dir::West, Dir::South, Dir::North] {
                if let Some(site) = depot_at(plan, key, &plot, inward) {
                    plan.data.depot = Some(site);
                    let (a, b) = (site.at(1, -26), site.at(62, 26));
                    plan.data.depot_pad = Some(Plot::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)));
                    break 'search;
                }
            }
        }
    }
    let Some(depot) = plan.data.depot else { return };
    let along = |off: i32| match depot.inward {
        Dir::East | Dir::West => LotKey::new(depot.lot.x, depot.lot.z + off),
        _ => LotKey::new(depot.lot.x + off, depot.lot.z),
    };
    plan.data.works = [-1, 1, -2, 2].into_iter().map(along).find(|&k| service_free(plan, k));
    for off in [1, -1, 2, -2, 3, -3] {
        let k = along(off);
        if plan.data.rescue.len() < 2 && service_free(plan, k) {
            plan.data.rescue.push(k);
        }
    }
}

/// The depot facing `inward` on lot `key`, if the street exists and the site fits.
fn depot_at(plan: &CityPlan, key: LotKey, plot: &Plot, inward: Dir) -> Option<DepotSite> {
    let roads = &plan.data.roads;
    let (cx, cz) = (plan.centre_x, plan.centre_z);
    let (mx, mz) = plot.centre();
    let road = match inward {
        Dir::East => (cx + key.x * LOT + roads.core_half_width(Axis::X, key.x)?, snap(mz)),
        Dir::West => (cx + (key.x + 1) * LOT - roads.core_half_width(Axis::X, key.x + 1)?, snap(mz)),
        Dir::South => (snap(mx), cz + key.z * LOT + roads.core_half_width(Axis::Z, key.z)?),
        Dir::North => (snap(mx), cz + (key.z + 1) * LOT - roads.core_half_width(Axis::Z, key.z + 1)?),
    };
    let y = grid_at(plan, road.0, road.1).ceil() as i32;
    if y + 25 >= MAX_Y || y - 12 < MIN_Y {
        return None;
    }
    let site = DepotSite { lot: key, road, inward, y };
    let entrances: Vec<Plot> = plan.data.entrances.values().map(|e| e.1).collect();
    for depth in (0..=62).step_by(4).chain([62]) {
        let w = if depth <= 3 { 3 } else { 26 };
        for side in (-w..=w).step_by(4).chain([w]) {
            let (x, z) = site.at(depth, side);
            if !plot.contains(x, z) || (grid_at(plan, x, z) - y as f64).abs() > 12.0 || entrances.iter().any(|e| e.contains(x, z)) {
                return None;
            }
        }
    }
    Some(site)
}

// ---------------------------------------------------------------------------
// The chooser
// ---------------------------------------------------------------------------

/// Spec §1.5's `outerParcelFits` for a fringe lot: 5x5 samples (inset 4) all dry,
/// relief at most 22, clear of the rural sites and the coast.
fn outer_parcel_fits(plan: &CityPlan, world: &World, key: LotKey) -> bool {
    let plot = plan.lot_plot(key);
    let d = &plan.data;
    if d.rural.iter().any(|r| r.plot.intersects(&plot))
        || d.approaches.iter().any(|(_, p)| p.intersects(&plot))
        || d.coast_box.is_some_and(|c| c.intersects(&plot))
    {
        return false;
    }
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for k in 0..5 {
        for i in 0..5 {
            let (x, z) = (plot.min_x + 4 + i * 87 / 4, plot.min_z + 4 + k * 87 / 4);
            let n = Natural::of(world, x, z);
            if n.wet() {
                return false;
            }
            lo = lo.min(n.ground);
            hi = hi.max(n.ground);
        }
    }
    hi - lo <= 22
}

/// Fills every lot's use and the pads (spec §4.2).
pub fn choose_uses(plan: &mut CityPlan, world: &World) {
    let span = 2 * LOT_REACH;
    let mut uses = Vec::with_capacity(plan.lots.len());
    for k in 0..span {
        for i in 0..span {
            let key = LotKey::new(i - LOT_REACH, k - LOT_REACH);
            uses.push(choose(plan, world, key));
        }
    }
    for (cell, u) in plan.lots.iter_mut().zip(uses) {
        cell.use_ = u;
    }
    // Pads, from the same functions the lazy specs use.
    let mut pads = Pads { index: Vec::with_capacity(plan.lots.len()), list: Vec::new() };
    for k in 0..span {
        for i in 0..span {
            let key = LotKey::new(i - LOT_REACH, k - LOT_REACH);
            let start = pads.list.len();
            lot_pads(plan, key, &mut pads.list);
            pads.index.push((start as u32, (pads.list.len() - start) as u8));
        }
    }
    plan.data.pads = pads;
}

fn choose(plan: &CityPlan, world: &World, key: LotKey) -> LotUse {
    let cell = plan.lot(key);
    let plot = plan.lot_plot(key);
    let inset = inset_plot(plan, key);
    let (mx, mz) = plot.centre();
    if let Some(l) = plan.landmarks.iter().find(|l| l.plot.expand(2).intersects(&inset)) {
        return if l.plot.contains(mx, mz) { LotUse::Reserved(l.kind) } else { LotUse::Bare };
    }
    if let Some(s) = plan.signatures.iter().find(|s| s.lot == key) {
        return LotUse::Signature(s.kind);
    }
    let d = &plan.data;
    if d.depot.is_some_and(|s| s.lot == key) {
        return LotUse::Service(Service::Depot);
    }
    if d.works == Some(key) {
        return LotUse::Service(Service::Works);
    }
    if d.rescue.contains(&key) {
        return LotUse::Service(Service::Rescue);
    }
    let core = historic(key);
    if d.coast_box.is_some_and(|c| c.intersects(&plot))
        || d.rural.iter().any(|r| r.plot.intersects(&plot))
        || d.approaches.iter().any(|(_, p)| p.intersects(&plot))
    {
        return if core { LotUse::Bare } else { LotUse::Natural };
    }
    if d.volcanoes.is_some_and(|v| super::placement::volcano_strength(&v, mx, mz) > 0.0) {
        return if core { LotUse::Bare } else { LotUse::Natural };
    }
    if !core && (!cell.zone.developable() || !outer_parcel_fits(plan, world, key)) {
        return LotUse::Natural;
    }
    let h = building_hash(plan, key);
    if ((h % 100) as u32) < cell.district.build_chance() && building_frame(plan, key, h).is_some() {
        return LotUse::Building;
    }
    if cell.district == District::Residential && house_specs(plan, key).iter().any(Option::is_some) {
        return LotUse::Houses;
    }
    if !core {
        return LotUse::Natural;
    }
    if d.entrances.contains_key(&key) {
        return LotUse::Bare;
    }
    LotUse::Amenity
}

/// The flat pads of one lot.
fn lot_pads(plan: &CityPlan, key: LotKey, out: &mut Vec<Pad>) {
    let cell = plan.lot(key);
    let d = &plan.data;
    if let Some(&(si, clear)) = d.entrances.get(&key) {
        if let Some(e) = d.stations.get(si).and_then(|s| s.entrance) {
            let lot = plan.lot_plot(key);
            let p = Plot::new(clear.min_x.max(lot.min_x), clear.min_z.max(lot.min_z), clear.max_x.min(lot.max_x), clear.max_z.min(lot.max_z));
            if !p.is_empty() {
                out.push(Pad { plot: p, y: e.grade, apron: APRON });
            }
        }
    }
    match cell.use_ {
        LotUse::Building => {
            if let Some((plot, _, _, y)) = building_frame(plan, key, building_hash(plan, key)) {
                out.push(Pad { plot, y, apron: APRON });
            }
        }
        LotUse::Houses => {
            for hs in house_specs(plan, key).into_iter().flatten() {
                out.push(Pad { plot: hs.footprint, y: hs.base_y, apron: 3 });
            }
        }
        LotUse::Amenity => {
            let a = amenity_spec(plan, key, cell);
            out.push(Pad { plot: a.plot, y: a.base_y, apron: APRON });
        }
        LotUse::Signature(_) => {
            if let Some(s) = plan.signatures.iter().find(|s| s.lot == key) {
                out.push(Pad { plot: s.plot, y: s.base_y, apron: APRON });
            }
        }
        LotUse::Service(Service::Depot) => {
            if let (Some(site), Some(p)) = (d.depot, d.depot_pad) {
                out.push(Pad { plot: p, y: site.y, apron: APRON });
            }
        }
        LotUse::Service(_) => {
            if let Some(site) = d.depot {
                let p = inset_plot(plan, key);
                out.push(Pad { plot: p, y: sidewalk_datum(plan, &p, site.inward.opposite()), apron: APRON });
            }
        }
        _ => {}
    }
}
