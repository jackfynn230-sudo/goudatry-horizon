//! The city's masks (spec §1.4, §8.2-8.3) and the gameplay query API (spec §7).
//!
//! Every query is a pure function of the plan and a position: no chunk reads, so
//! they work with nothing loaded. None is wired to gameplay yet.

use crate::city::types::{
    cheb, Axis, BuildingSpec, CityPlan, Civic, Dir, District, GroundUse, LotKey, LotSpec, Massing, Plot, Rot, Station,
    Zone, CORE_HALF, CORE_MASK, LOT, MAX_REACH,
};
use crate::terrain::fmath::Portable;

use super::grades::{resolve, Mode, Resolve};
use super::roads::in_mask;
use super::zones::historic;

// ---------------------------------------------------------------------------
// Masks
// ---------------------------------------------------------------------------

/// The maritime district's seaward water (local z > 28, off the preserved bank):
/// the coast writer's, though the land stays natural.
fn coast_water(plan: &CityPlan, x: i32, z: i32) -> bool {
    let (Some(b), Some(c)) = (&plan.data.coast_box, &plan.coast) else { return false };
    if !b.contains(x, z) {
        return false;
    }
    let (lx, lz) = c.frame.to_local(x, z);
    c.local.contains(lx, lz)
        && lz > 28
        && !(lz >= -104 && lx as f64 >= 260.0 + (11.0 * ((lz + 91) as f64 / 23.0).psin()).round())
}

/// `CityPlan::contains`: `adoptsColumn` (spec §1.4).
pub fn contains(plan: &CityPlan, x: i32, z: i32) -> bool {
    let (dx, dz) = (x - plan.centre_x, z - plan.centre_z);
    if cheb(dx, dz) > MAX_REACH || plan.lots.is_empty() {
        return false;
    }
    if in_mask(dx, dz) {
        return true;
    }
    let cell = plan.lot(LotKey::of(dx, dz));
    cell.zone.developable() || super::roads::street_offsets(plan, dx, dz).is_some()
}

/// The regional hospital lot (spec §4.16), which lies beyond the reach: only asked
/// for columns outside it, so city columns never pay for the lookup.
fn hospital_lot(plan: &CityPlan, x: i32, z: i32) -> bool {
    cheb(x - plan.centre_x, z - plan.centre_z) > MAX_REACH
        && crate::city::sites::hospital::site(plan).is_some_and(|s| s.lot.contains(x, z))
}

/// `CityPlan::managed`: the city owns the column's surface.
pub fn managed(plan: &CityPlan, x: i32, z: i32) -> bool {
    if plan.lots.is_empty() {
        return false;
    }
    if hospital_lot(plan, x, z) {
        return true;
    }
    match resolve(plan, x, z) {
        Resolve::Managed(t) => t.mode == Mode::Soft || t.weight >= 0.5,
        _ => coast_water(plan, x, z),
    }
}

/// `CityPlan::touches_chunk`: the core mask, the coast box, the rural sites, a
/// fringe lane or trail, or a developed fringe lot reaches the chunk; beyond the
/// reach, the regional hospital lot.
pub fn touches_chunk(plan: &CityPlan, chunk_x: i32, chunk_z: i32) -> bool {
    if plan.lots.is_empty() {
        return false;
    }
    let d = &plan.data;
    let (x0, z0) = (chunk_x * 16, chunk_z * 16);
    let p = Plot::new(x0, z0, x0 + 15, z0 + 15);
    let (cx, cz) = (plan.centre_x, plan.centre_z);
    if p.distance(cx, cz) > d.extent {
        return p.distance(cx, cz) > MAX_REACH
            && crate::city::sites::hospital::site(plan).is_some_and(|s| s.lot.touches_chunk(x0, z0));
    }
    if p.intersects(&Plot::new(cx - CORE_MASK, cz - CORE_MASK, cx + CORE_MASK - 1, cz + CORE_MASK - 1)) {
        return true;
    }
    if d.coast_box.is_some_and(|b| b.intersects(&p))
        || d.rural.iter().any(|r| r.plot.intersects(&p))
        || d.approaches.iter().any(|(_, a)| a.intersects(&p))
    {
        return true;
    }
    let (dx0, dz0, dx1, dz1) = (p.min_x - cx, p.min_z - cz, p.max_x - cx, p.max_z - cz);
    let reach = 18; // the widest fringe band
    for (axis, lo, hi, a0, a1) in [(Axis::X, dx0, dx1, dz0, dz1), (Axis::Z, dz0, dz1, dx0, dx1)] {
        for i in (lo - reach).div_euclid(LOT)..=(hi + reach).div_euclid(LOT) + 1 {
            let off = i * LOT;
            if off >= lo - reach && off <= hi + reach && d.roads.line_has_road(axis, i, a0, a1, true) {
                return true;
            }
        }
    }
    let (k0, k1) = (LotKey::of(dx0, dz0), LotKey::of(dx1, dz1));
    for kz in k0.z..=k1.z {
        for kx in k0.x..=k1.x {
            if matches!(plan.lot(LotKey::new(kx, kz)).use_, crate::city::types::LotUse::Building | crate::city::types::LotUse::Houses) {
                return true;
            }
        }
    }
    false
}

/// `CityPlan::admits_chunk` (spec §1.3.4): Horizon's land is all city-eligible
/// except the volcanic cones, which keep only the transit passes.
pub fn admits_chunk(plan: &CityPlan, chunk_x: i32, chunk_z: i32) -> bool {
    match &plan.data.volcanoes {
        Some(v) => super::placement::volcano_strength(v, chunk_x * 16 + 8, chunk_z * 16 + 8) <= 0.3,
        None => true,
    }
}

// ---------------------------------------------------------------------------
// Gameplay queries (spec §7)
// ---------------------------------------------------------------------------

/// What kind of parcel a plot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotKind {
    Building,
    House,
    Signature,
    Amenity,
}

/// A parcel's identity and role (spec §7 "Plots and roles"). The rectangle is the id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotInfo {
    pub plot: Plot,
    pub lot: LotKey,
    pub kind: PlotKind,
    pub district: District,
    pub zone: Zone,
    pub civic: Option<Civic>,
    pub massing: Option<Massing>,
    pub ground: GroundUse,
    pub base_y: i32,
    pub height: i32,
    /// `base + height + 32`.
    pub top_y: i32,
    /// The facade column of the door at `base + 1`, and the outward direction.
    pub door: ([i32; 3], Dir),
    pub floors: i32,
    /// False for civic buildings, banks, signature towers and amenities.
    pub for_sale: bool,
    pub location_value: i64,
    pub location_type: &'static str,
}

/// The door's facade column on side `d` of `plot`.
fn door_column(plot: &Plot, d: Dir) -> (i32, i32) {
    let (mx, mz) = plot.centre();
    match d {
        Dir::South => (mx, plot.max_z),
        Dir::North => (mx, plot.min_z),
        Dir::East => (plot.max_x, mz),
        Dir::West => (plot.min_x, mz),
    }
}

fn district_name(d: District) -> &'static str {
    match d {
        District::Skyline => "Skyscraper",
        District::Downtown => "Downtown",
        District::MixedUse => "Mixed Use",
        District::Civic => "Civic",
        District::Residential => "Residential",
        District::Industrial => "Industrial",
        District::Park => "Park",
        District::Waterfront => "Waterfront",
    }
}

impl CityPlan {
    /// `CityId` as spec §7 names it: the centre column.
    pub fn centre(&self) -> (i32, i32) {
        (self.centre_x, self.centre_z)
    }

    /// How many of the survey's 9 samples were water.
    pub fn water_samples(&self) -> u32 {
        self.data.survey.water_samples
    }

    /// The coast's seaward turn, if the city is coastal.
    pub fn coast_turn(&self) -> Option<Rot> {
        self.data.coast_turn
    }

    /// `500 + premium + 2·max(0, 2352 − cityDistance)`, premium 20,000 in the skyline.
    pub fn location_value(&self, x: i32, z: i32, district: District) -> i64 {
        let premium = if district == District::Skyline { 20_000 } else { 0 };
        500 + premium + 2 * (CORE_HALF - self.cheb(x, z)).max(0) as i64
    }

    /// The parcel covering (x, z): a building footprint, a house parcel, a signature
    /// site or an amenity.
    pub fn plot_at(&self, x: i32, z: i32) -> Option<PlotInfo> {
        let key = self.lot_at(x, z);
        let lp = self.lot_plan(key);
        let cell = lp.cell;
        let info = |plot: Plot, kind: PlotKind, base_y: i32, height: i32, door: Dir, for_sale: bool, ty: &'static str| {
            let (dx, dz) = door_column(&plot, door);
            PlotInfo {
                plot,
                lot: key,
                kind,
                district: cell.district,
                zone: cell.zone,
                civic: None,
                massing: None,
                ground: GroundUse::Standard,
                base_y,
                height,
                top_y: base_y + height + 32,
                door: ([dx, base_y + 1, dz], door),
                floors: height / crate::city::types::STOREY,
                for_sale,
                location_value: self.location_value(dx, dz, cell.district),
                location_type: ty,
            }
        };
        match &lp.spec {
            LotSpec::Building(b) if b.plot.contains(x, z) => Some(building_info(b, info(b.plot, PlotKind::Building, b.base_y, b.height, b.door, true, district_name(b.district)))),
            LotSpec::Houses(hs) => hs.iter().flatten().find(|h| h.parcel.contains(x, z)).map(|h| {
                info(h.parcel, PlotKind::House, h.base_y, h.storeys * crate::city::types::STOREY, h.door, true, "Residential house")
            }),
            LotSpec::Signature(s) if s.plot.contains(x, z) => {
                Some(info(s.plot, PlotKind::Signature, s.base_y, s.height, s.frame.facing(Dir::South), false, "Skyscraper"))
            }
            LotSpec::Amenity(a) if a.plot.contains(x, z) => Some(info(a.plot, PlotKind::Amenity, a.base_y, 0, a.access, false, district_name(cell.district))),
            _ => None,
        }
    }

    /// The trunk station nearest (x, z) (Chebyshev), if any.
    pub fn station_near(&self, x: i32, z: i32) -> Option<&Station> {
        self.data.stations.iter().min_by_key(|s| cheb(s.core.0 - x, s.core.1 - z))
    }

    /// The centre shuttle's stops (N-S line at the centre, every third station).
    pub fn shuttle_stops(&self) -> impl Iterator<Item = &Station> {
        self.data.stations.iter().filter(|s| s.is_shuttle_stop)
    }

    /// A trunk station's busker spot: the case at station-frame (−9, −18), the
    /// busker standing at (−8, −18), facing the track.
    pub fn busker_spot(&self, st: &Station) -> ((i32, i32), (i32, i32), Dir) {
        let facing = match st.line {
            Axis::X => Dir::East,
            Axis::Z => Dir::South,
        };
        (st.at(-9, -18), st.at(-8, -18), facing)
    }

    /// Street access of a column (spec §7): 3 on a sidewalk, 5 / 6 on a straight
    /// mid-block crossing (every 16 blocks) of a north-south / east-west road, else 0.
    pub fn street_access(&self, x: i32, z: i32) -> u8 {
        let Some(h) = self.street(x, z) else { return 0 };
        if h.sidewalk {
            return 3;
        }
        match h.axis {
            Axis::X if (z - self.centre_z).rem_euclid(16) == 0 => 5,
            Axis::Z if (x - self.centre_x).rem_euclid(16) == 0 => 6,
            _ => 0,
        }
    }

    /// The right-hand lane centre for traffic heading `heading` on the road at (x, z):
    /// two blocks right of the centreline.
    pub fn traffic_lane(&self, x: i32, z: i32, heading: Dir) -> Option<(i32, i32)> {
        let h = self.street(x, z)?;
        let along_x = matches!(heading, Dir::East | Dir::West);
        if along_x != (h.axis == Axis::Z) {
            return None;
        }
        let (rx, rz) = heading.rotate(Rot::R90).step();
        Some(match h.axis {
            Axis::X => (self.centre_x + h.index * LOT + 2 * rx, z),
            Axis::Z => (x, self.centre_z + h.index * LOT + 2 * rz),
        })
    }

    /// The signalised crossing of core lines (i on X, j on Z), if both roads exist.
    pub fn crossing(&self, i: i32, j: i32) -> Option<Crossing> {
        let hx = self.road_half_width(Axis::X, i)?;
        let hz = self.road_half_width(Axis::Z, j)?;
        let (x, z) = (self.centre_x + i * LOT, self.centre_z + j * LOT);
        if self.landmark_at(x, z).is_some() {
            return None;
        }
        let (sx, sz) = (hx + 1, hz + 1);
        Some(Crossing {
            centre: (x, z),
            signal_corners: [(x - sx, z - sz), (x + sx, z - sz), (x + sx, z + sz), (x - sx, z + sz)],
            stop_south: z - sz,
            stop_north: z + sz,
            stop_east: x - sx,
            stop_west: x + sx,
        })
    }

    /// The airport's hooks (spec §4.8): runway departure point and heading, terminal curb.
    pub fn airport_hooks(&self) -> Option<AirportHooks> {
        let a = self.landmarks.iter().find(|l| l.kind == crate::city::types::Landmark::Airport)?;
        let (rx, rz) = a.frame.to_world(235, -235);
        let (cx, cz) = a.frame.to_world(-149, 15);
        Some(AirportHooks {
            runway_start: [rx, a.base_y + 1, rz],
            heading: a.frame.facing(Dir::South),
            terminal_curb: [cx, a.base_y + 1, cz],
        })
    }

    /// Whether (x, z) is in the historic core's lots.
    pub fn in_historic_core(&self, x: i32, z: i32) -> bool {
        historic(self.lot_at(x, z))
    }
}

fn building_info(b: &BuildingSpec, mut i: PlotInfo) -> PlotInfo {
    i.civic = b.civic;
    i.massing = Some(b.massing);
    i.ground = b.ground;
    i.for_sale = b.civic.is_none() && b.ground != GroundUse::Bank;
    i.location_type = if b.district == District::Skyline { "Skyscraper" } else { district_name(b.district) };
    i
}

/// A signalised junction (spec §7): signals at the four corners; stop lines per
/// heading (traffic heading south stops at `stop_south`, and so on).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    pub centre: (i32, i32),
    pub signal_corners: [(i32, i32); 4],
    pub stop_south: i32,
    pub stop_north: i32,
    pub stop_east: i32,
    pub stop_west: i32,
}

/// The airport's gameplay points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirportHooks {
    pub runway_start: [i32; 3],
    pub heading: Dir,
    pub terminal_curb: [i32; 3],
}
