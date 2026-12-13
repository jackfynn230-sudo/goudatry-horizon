//! The city's shared types: the contract every city writer codes against.
//!
//! Phase 0 landed these so the street, building, landmark and site agents can
//! work in parallel. Keep them stable: add, don't rename. Changes go through the
//! plan-core owner (spec §8.6).
//!
//! Conventions:
//! - World blocks are `i32` (x, y, z). `dx`/`dz` are offsets from the city centre.
//! - Heights: a column's **grade** is the Y of its top surface block (Java's
//!   `targetY`); a half step adds a bottom slab at `grade + 1`. The density
//!   reshape ([`CityFloor`]) is in `Sample::floor_y` units instead: the first
//!   non-solid height, so `floor = grade + 1` for a full block.
//! - A **lot** is one 96x96 cell of the city grid, `LotKey(x, z)`, covering
//!   `centre + x*96 ..= centre + x*96 + 95` (road centrelines run on the lot
//!   lines, spec §2.1).
//! - Rotations: one quarter turn maps the vector (x, z) to (-z, x), so east turns
//!   to south. Local +Z is an authored landmark's front (spec §4.1, §8.4).
//! - Everything is a pure function of the world seed and position; caches never
//!   change answers (spec §8.4).
#![allow(dead_code)] // The contract lands before the writers that use it.

use std::sync::Arc;

use mod_api::Compound;

use super::blocks::Blk;
use crate::terrain::density::floor_top;
use crate::terrain::memo::Memo;
use crate::terrain::World;

// ---------------------------------------------------------------------------
// Size constants (spec §1.1, v3 "wider" layout only)
// ---------------------------------------------------------------------------

/// One lot (cell) of the city grid, and the road spacing.
pub const LOT: i32 = 96;
/// Half extent of the square v2 core (Chebyshev). Arterial index 24 at 2,304 stays whole.
pub const CORE_HALF: i32 = 2352;
/// The historic core mask: inside it every column belongs to the city (spec §1.4).
pub const CORE_MASK: i32 = 2400;
/// Nominal fringe reach of the v3 suburb ring.
pub const NOMINAL_REACH: i32 = 4852;
/// Furthest any city feature (rural ring included) reaches from the centre.
pub const MAX_REACH: i32 = 5908;
/// Placement grid: one candidate per region cell (spec §1.2).
pub const REGION: i32 = 8192;
/// Every storey is 5 blocks.
pub const STOREY: i32 = 5;
/// Lots per axis on each side of the centre that can hold anything (5,908 / 96, rounded up).
pub const LOT_REACH: i32 = (MAX_REACH + LOT - 1) / LOT;

/// Chebyshev distance.
#[inline]
pub fn cheb(dx: i32, dz: i32) -> i32 {
    dx.abs().max(dz.abs())
}

// ---------------------------------------------------------------------------
// Identity, lots and plots
// ---------------------------------------------------------------------------

/// A city, named by its 8,192-block placement cell (spec §1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CityId {
    pub cell_x: i32,
    pub cell_z: i32,
}

impl CityId {
    /// The placement cell holding world column (x, z).
    pub fn of(x: i32, z: i32) -> Self {
        Self { cell_x: x.div_euclid(REGION), cell_z: z.div_euclid(REGION) }
    }
}

/// One 96x96 lot, in lot units from the city centre (spec terminology).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LotKey {
    pub x: i32,
    pub z: i32,
}

impl LotKey {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// The lot holding the column at offset (dx, dz) from the city centre.
    pub fn of(dx: i32, dz: i32) -> Self {
        Self { x: dx.div_euclid(LOT), z: dz.div_euclid(LOT) }
    }

    /// The lot's first column, as an offset from the city centre.
    pub fn min_offset(self) -> (i32, i32) {
        (self.x * LOT, self.z * LOT)
    }

    /// Offset of the lot's centre point from the city centre (between blocks 47 and 48).
    pub fn centre_offset(self) -> (i32, i32) {
        (self.x * LOT + LOT / 2, self.z * LOT + LOT / 2)
    }

    /// The neighbouring lot one step towards `d`.
    pub fn step(self, d: Dir) -> Self {
        let (sx, sz) = d.step();
        Self { x: self.x + sx, z: self.z + sz }
    }
}

/// An inclusive world rectangle of columns: a lot, a parcel, a footprint, a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Plot {
    pub min_x: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_z: i32,
}

impl Plot {
    pub const fn new(min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> Self {
        Self { min_x, min_z, max_x, max_z }
    }

    /// A rectangle `size_x` by `size_z` centred on (cx, cz) (the extra block goes to + on even sizes).
    pub fn centred(cx: i32, cz: i32, size_x: i32, size_z: i32) -> Self {
        let (hx, hz) = (size_x / 2, size_z / 2);
        Self::new(cx - hx, cz - hz, cx - hx + size_x - 1, cz - hz + size_z - 1)
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }

    pub fn width(&self) -> i32 {
        self.max_x - self.min_x + 1
    }

    pub fn depth(&self) -> i32 {
        self.max_z - self.min_z + 1
    }

    pub fn is_empty(&self) -> bool {
        self.max_x < self.min_x || self.max_z < self.min_z
    }

    /// Shrunk by `n` on every side (grown when negative).
    pub fn inset(&self, n: i32) -> Self {
        Self::new(self.min_x + n, self.min_z + n, self.max_x - n, self.max_z - n)
    }

    /// Grown by `n` on every side.
    pub fn expand(&self, n: i32) -> Self {
        self.inset(-n)
    }

    pub fn intersects(&self, o: &Plot) -> bool {
        self.min_x <= o.max_x && o.min_x <= self.max_x && self.min_z <= o.max_z && o.min_z <= self.max_z
    }

    /// The centre column (rounded down).
    pub fn centre(&self) -> (i32, i32) {
        ((self.min_x + self.max_x).div_euclid(2), (self.min_z + self.max_z).div_euclid(2))
    }

    /// Chebyshev distance from (x, z) to the nearest column of the plot (0 inside).
    pub fn distance(&self, x: i32, z: i32) -> i32 {
        let ox = (self.min_x - x).max(x - self.max_x).max(0);
        let oz = (self.min_z - z).max(z - self.max_z).max(0);
        ox.max(oz)
    }

    /// Distance from (x, z) inside the plot to its nearest edge column (0 on the edge,
    /// negative outside). The facade and massing rules' `e`.
    pub fn edge_distance(&self, x: i32, z: i32) -> i32 {
        (x - self.min_x).min(self.max_x - x).min(z - self.min_z).min(self.max_z - z)
    }

    /// Whether the plot touches the chunk whose first column is (x0, z0).
    pub fn touches_chunk(&self, x0: i32, z0: i32) -> bool {
        self.intersects(&Plot::new(x0, z0, x0 + 15, z0 + 15))
    }
}

// ---------------------------------------------------------------------------
// Districts and zones (spec §3)
// ---------------------------------------------------------------------------

/// The character of a lot: heights, palettes, building kinds (spec §3.1, §3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum District {
    Skyline,
    Downtown,
    MixedUse,
    Civic,
    Residential,
    Industrial,
    #[default]
    Park,
    Waterfront,
}

impl District {
    /// Build chance in percent (spec §4.2).
    pub fn build_chance(self) -> u32 {
        match self {
            District::Skyline => 98,
            District::Downtown => 94,
            District::MixedUse => 84,
            District::Civic => 76,
            District::Industrial => 78,
            District::Waterfront => 64,
            District::Residential => 44,
            District::Park => 0,
        }
    }
}

/// The v3 zone map, evaluated per lot centre (spec §3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Zone {
    /// Inner core: the radial districts of §3.1 decide.
    Existing,
    Towers,
    Commercial,
    Neighborhood,
    Hamlet,
    Parkland,
    /// Untouched terrain.
    #[default]
    Natural,
}

impl Zone {
    /// Whether the zone can hold buildings or houses (NATURAL and PARKLAND can't; spec §1.4).
    pub fn developable(self) -> bool {
        !matches!(self, Zone::Natural | Zone::Parkland)
    }

    /// The district a non-EXISTING zone implies (spec §3.2's table); `None` for EXISTING.
    pub fn district(self) -> Option<District> {
        match self {
            Zone::Existing => None,
            Zone::Towers => Some(District::Skyline),
            Zone::Commercial => Some(District::Downtown),
            Zone::Neighborhood | Zone::Hamlet => Some(District::Residential),
            Zone::Parkland | Zone::Natural => Some(District::Park),
        }
    }
}

// ---------------------------------------------------------------------------
// Directions and rotation (spec §8.4)
// ---------------------------------------------------------------------------

/// A horizontal direction, as Minecraft's `facing` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    /// The unit step (dx, dz): north is -z, south is +z.
    pub fn step(self) -> (i32, i32) {
        match self {
            Dir::North => (0, -1),
            Dir::East => (1, 0),
            Dir::South => (0, 1),
            Dir::West => (-1, 0),
        }
    }

    /// The `facing` property value.
    pub fn name(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::East => "east",
            Dir::South => "south",
            Dir::West => "west",
        }
    }

    pub fn parse(s: &str) -> Option<Dir> {
        Some(match s {
            "north" => Dir::North,
            "east" => Dir::East,
            "south" => Dir::South,
            "west" => Dir::West,
            _ => return None,
        })
    }

    pub fn opposite(self) -> Dir {
        self.rotate(Rot::R180)
    }

    /// This direction turned by `rot` (one quarter turn: east to south, south to west).
    pub fn rotate(self, rot: Rot) -> Dir {
        let i = match self {
            Dir::North => 0,
            Dir::East => 1,
            Dir::South => 2,
            Dir::West => 3,
        };
        Dir::ALL[(i + rot.turns() as usize) % 4]
    }

    /// Java's door-side code (spec §4.2): 0 = S (z+), 1 = E, 2 = N, 3 = W.
    pub fn from_door_code(code: u32) -> Dir {
        [Dir::South, Dir::East, Dir::North, Dir::West][(code % 4) as usize]
    }

    pub fn door_code(self) -> u32 {
        match self {
            Dir::South => 0,
            Dir::East => 1,
            Dir::North => 2,
            Dir::West => 3,
        }
    }
}

/// A quarter-turn rotation. One turn maps the vector (x, z) to (-z, x).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Rot {
    #[default]
    R0,
    R90,
    R180,
    R270,
}

impl Rot {
    pub const ALL: [Rot; 4] = [Rot::R0, Rot::R90, Rot::R180, Rot::R270];

    /// `turns` quarter turns (any integer; taken mod 4).
    pub fn from_turns(turns: i64) -> Rot {
        Rot::ALL[turns.rem_euclid(4) as usize]
    }

    pub fn turns(self) -> u32 {
        self as u32
    }

    /// This rotation followed by `other`.
    pub fn then(self, other: Rot) -> Rot {
        Rot::from_turns((self.turns() + other.turns()) as i64)
    }

    pub fn inverse(self) -> Rot {
        Rot::from_turns(4 - self.turns() as i64)
    }

    /// Whether the rotation swaps the x and z extents (odd turns).
    pub fn swaps_axes(self) -> bool {
        self.turns() % 2 == 1
    }

    /// A local vector turned into the world frame: `to_world(turn, lx, lz)` of spec §8.4.
    /// Turn 1 gives (-lz, lx), turn 2 (-lx, -lz), turn 3 (lz, -lx).
    pub fn to_world(self, lx: i32, lz: i32) -> (i32, i32) {
        match self {
            Rot::R0 => (lx, lz),
            Rot::R90 => (-lz, lx),
            Rot::R180 => (-lx, -lz),
            Rot::R270 => (lz, -lx),
        }
    }

    /// A world vector in the local frame: `to_local(turn, dx, dz)` of spec §8.4.
    /// Turn 1 gives (dz, -dx), turn 2 (-dx, -dz), turn 3 (-dz, dx), as spec §4.1 lists.
    pub fn to_local(self, dx: i32, dz: i32) -> (i32, i32) {
        self.inverse().to_world(dx, dz)
    }

    /// Block-exact rotation about a block *corner* (the point between four blocks):
    /// the lot-centred form, one turn mapping block (x, z) to (-z-1, x). Used for skyline
    /// anchor lots (spec §4.7) and any frame whose centre falls between blocks.
    pub fn to_world_corner(self, lx: i32, lz: i32) -> (i32, i32) {
        match self {
            Rot::R0 => (lx, lz),
            Rot::R90 => (-lz - 1, lx),
            Rot::R180 => (-lx - 1, -lz - 1),
            Rot::R270 => (lz, -lx - 1),
        }
    }

    /// Inverse of [`Rot::to_world_corner`].
    pub fn to_local_corner(self, dx: i32, dz: i32) -> (i32, i32) {
        self.inverse().to_world_corner(dx, dz)
    }
}

/// A local frame: an origin and a rotation. Shared by landmarks, the coast, the
/// estate and farms (about a block, `corner == false`) and skyline lots (about a
/// lot's centre point, `corner == true`). Local +Z is the authored front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    /// World x of the origin block (or of the block south-east of the origin point).
    pub x: i32,
    pub z: i32,
    pub rot: Rot,
    /// Rotate about the corner point at (x, z) rather than the block centre.
    pub corner: bool,
}

impl Frame {
    /// A frame rotating about the centre of block (x, z).
    pub fn block(x: i32, z: i32, rot: Rot) -> Self {
        Self { x, z, rot, corner: false }
    }

    /// A frame rotating about the corner point (x, z) (north-west corner of block (x, z)).
    pub fn corner(x: i32, z: i32, rot: Rot) -> Self {
        Self { x, z, rot, corner: true }
    }

    /// World column (x, z) in local coordinates.
    pub fn to_local(&self, x: i32, z: i32) -> (i32, i32) {
        let (dx, dz) = (x - self.x, z - self.z);
        if self.corner { self.rot.to_local_corner(dx, dz) } else { self.rot.to_local(dx, dz) }
    }

    /// Local column (lx, lz) in world coordinates.
    pub fn to_world(&self, lx: i32, lz: i32) -> (i32, i32) {
        let (dx, dz) = if self.corner { self.rot.to_world_corner(lx, lz) } else { self.rot.to_world(lx, lz) };
        (self.x + dx, self.z + dz)
    }

    /// A local facing in the world.
    pub fn facing(&self, local: Dir) -> Dir {
        local.rotate(self.rot)
    }
}

// ---------------------------------------------------------------------------
// Roads (spec §2.1, §3.3)
// ---------------------------------------------------------------------------

/// Which family of road lines: `X` lines sit at `x = centre + i*96` (they run
/// north-south), `Z` lines at `z = centre + i*96` (they run east-west).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoadKind {
    /// Even index, half width 15.
    Arterial,
    /// Odd index, half width 5 or 11.
    Secondary,
    /// Paved fringe lane (spec §3.3).
    Fringe,
    /// The unpaved trail end of a fringe lane.
    Trail,
    /// Service alley on an inactive secondary line (spec §2.3).
    Alley,
}

/// A column on or beside a road: what the street writers need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetHit {
    pub axis: Axis,
    pub index: i32,
    pub kind: RoadKind,
    pub half_width: i32,
    /// Signed offset across the road from its centreline.
    pub across: i32,
    /// Offset along the road from the city centre's line.
    pub along: i32,
    /// In the 3-block sidewalk beyond `half_width` rather than on the carriageway.
    pub sidewalk: bool,
    /// Inside an intersection box (both axes' carriageways).
    pub junction: bool,
}

// ---------------------------------------------------------------------------
// Lot uses and specs (spec §4.1-4.2)
// ---------------------------------------------------------------------------

/// Multi-lot landmarks (spec §4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Landmark {
    Launch,
    Opera,
    SuspensionBridge,
    Zoo,
    StarLabs,
    Stadium,
    Airport,
    AirportBridge,
}

/// Single-lot skyline signature towers (spec §4.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Signature {
    Stark,
    Empire,
    SpaceNeedle,
    Doofenshmirtz,
    Casino,
}

/// Fixed service sites (spec §4.13-4.16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    Depot,
    Works,
    Rescue,
    Hospital,
}

/// What a lot is used for: the cheap per-lot answer the plan computes eagerly
/// (spec §4.2's chooser order). The heavy spec is the lazy [`LotPlan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LotUse {
    /// Untouched natural terrain (outside the mask, or a NATURAL lot).
    #[default]
    Natural,
    Reserved(Landmark),
    Signature(Signature),
    Service(Service),
    Building,
    Houses,
    Amenity,
    /// Graded ground with nothing on it.
    Bare,
}

/// The per-lot answer kept in the plan's lot grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LotCell {
    pub zone: Zone,
    pub district: District,
    pub use_: LotUse,
}

/// A landmark's reserved site (spec §4.1). It owns every column it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LandmarkReservation {
    pub kind: Landmark,
    /// The world footprint (after rotation).
    pub plot: Plot,
    /// Centre and quarter turn; local +Z is the authored front.
    pub frame: Frame,
    /// The street Y one block outside the front edge.
    pub base_y: i32,
    /// Clearance above the pad (the table's "headroom").
    pub headroom: i32,
}

/// A skyline signature tower's site (spec §4.7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignatureSite {
    pub kind: Signature,
    pub lot: LotKey,
    /// The lot minus its inset.
    pub plot: Plot,
    /// Lot-centred frame (`Frame::corner`); local +Z faces the front street.
    pub frame: Frame,
    pub base_y: i32,
    pub height: i32,
}

/// Civic building types (spec §4.20).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Civic {
    Police,
    Fire,
    Hospital,
    Library,
    Courthouse,
    Museum,
}

/// Building massing profiles (spec §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Massing {
    Slab,
    Stepped,
    PodiumTower,
    TerracedTower,
    TaperedTower,
    ChamferedTower,
    CourtyardU,
    CourtyardL,
    ConstructionSkyscraper,
}

/// A building's four palette blocks (spec §4.2), as block strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub wall: &'static str,
    pub glass: &'static str,
    pub frame: &'static str,
    pub accent: &'static str,
}

/// What the ground floor holds when it isn't the district's default (spec §4.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum GroundUse {
    #[default]
    Standard,
    Bank,
    /// A food shop; the index is the buildings agent's food-shop kind.
    FoodShop(u8),
}

/// An ordinary modular building (spec §4.2-4.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildingSpec {
    pub lot: LotKey,
    /// The footprint: the lot (or a remainder plot) minus its inset.
    pub plot: Plot,
    pub base_y: i32,
    /// Height above `base_y`, a multiple of [`STOREY`].
    pub height: i32,
    pub district: District,
    pub civic: Option<Civic>,
    pub massing: Massing,
    /// The facade with the entrance.
    pub door: Dir,
    pub palette: Palette,
    pub ground: GroundUse,
    /// A subway entrance box on the lot that the building keeps clear (spec §4.2).
    pub entrance: Option<Plot>,
    /// `buildingSeed` (spec §4.2): every per-building roll derives from it.
    pub hash: u64,
}

impl BuildingSpec {
    pub fn floors(&self) -> i32 {
        self.height / STOREY
    }

    pub fn top_y(&self) -> i32 {
        self.base_y + self.height
    }
}

/// House roof styles (spec §4.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HouseStyle {
    Gable,
    ModernVilla,
    GablePorch,
}

/// One house of a four-house neighbourhood (spec §4.10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HouseSpec {
    /// The quadrant parcel.
    pub parcel: Plot,
    /// The house itself, inside the parcel.
    pub footprint: Plot,
    pub base_y: i32,
    /// 1 or 2.
    pub storeys: i32,
    pub door: Dir,
    pub style: HouseStyle,
    /// `(h>>>29)%9` palette row.
    pub palette: u8,
    pub hash: u64,
}

/// Amenity kinds (spec §4.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmenityKind {
    FountainPark,
    Playground,
    Basketball,
    Tennis,
    Plaza,
    Substation,
    PumpStation,
    ConstructionSite,
    BuildingInProgress,
    ParkingGarage,
    ParkingLot,
}

/// An amenity lot (spec §4.11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmenitySpec {
    pub lot: LotKey,
    pub kind: AmenityKind,
    pub plot: Plot,
    /// Grade at the access point.
    pub base_y: i32,
    pub access: Dir,
    pub hash: u64,
}

/// A lot's detailed plan, built lazily the first time a chunk needs it (spec §8.1).
#[derive(Clone, Debug, PartialEq)]
pub enum LotSpec {
    /// Nothing to build (natural, bare, or owned by a reservation or service site).
    None,
    Building(BuildingSpec),
    /// The four quadrant houses; a dropped parcel is `None`.
    Houses([Option<HouseSpec>; 4]),
    Amenity(AmenitySpec),
    Signature(SignatureSite),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LotPlan {
    pub key: LotKey,
    pub cell: LotCell,
    /// The lot's world rectangle (no inset).
    pub plot: Plot,
    pub spec: LotSpec,
}

// ---------------------------------------------------------------------------
// The terrain reshape (spec §8.2)
// ---------------------------------------------------------------------------

/// What the city asks of the land at one column. In `Sample::floor_y` units:
/// blocks below `y` are solid ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CityFloor {
    pub y: f64,
    /// 0 keeps the natural floor, 1 is the city's; in between lerps (trails).
    pub weight: f64,
    /// Keep the natural water over this column (decks, piers, the harbour basin
    /// and bridge channel). Otherwise the city's floor drops the water.
    pub keep_water: bool,
    /// Apply only where the natural column is dry: a wet one keeps its land and
    /// water (fringe roads cross water on decks the writer builds).
    pub dry_only: bool,
    /// Fringe lots: the floor applies only where the land is already within this
    /// many blocks of it, fading out over 4 more, so undeveloped ground is never
    /// flattened (spec §1.5).
    pub tolerance: Option<f64>,
    /// Distance beyond the edge of the city's ground (0 at the edge). The floor
    /// blends back to the land over a run that grows with the height difference,
    /// so the city never ends in a wall (spec §1.5).
    pub fade: Option<f64>,
    /// Where the floor is below the sea, fill water up to the sea even on a dry
    /// column (the harbour basin and the bridge channel).
    pub flood: bool,
}

impl CityFloor {
    /// The city's ground with full weight: floor `y`, natural water dropped.
    pub fn solid(y: f64) -> Self {
        Self { y, weight: 1.0, keep_water: false, dry_only: false, tolerance: None, fade: None, flood: false }
    }
}

/// The natural (un-reshaped) ground and water at a column: a terrain query, never
/// a block read, so writers don't depend on generation order (spec §8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Natural {
    /// Y of the top solid block (the sea or lake floor under water).
    pub ground: i32,
    /// Y of the top water block, when natural water covers the column.
    pub water: Option<i32>,
}

impl Natural {
    /// From the un-hooked sample [`World::natural`]. Never call `World::sample`
    /// here: that one includes the city's own reshape.
    pub fn of(world: &World, x: i32, z: i32) -> Self {
        let s = world.natural(x as f64, z as f64);
        let top = floor_top(&s);
        // Water fills y < water_y (the sea's is the sea level), as `water::fill` reads it.
        let water = s.water_y.map(|w| w.ceil() as i32 - 1).filter(|&w| w >= top);
        Self { ground: top - 1, water }
    }

    pub fn wet(&self) -> bool {
        self.water.is_some()
    }
}

// ---------------------------------------------------------------------------
// Column and chunk contexts
// ---------------------------------------------------------------------------

/// Everything a writer needs about one column, built once per column per chunk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnCtx {
    pub x: i32,
    pub z: i32,
    /// Offset from the city centre.
    pub dx: i32,
    pub dz: i32,
    /// Y of the city's top surface block here (Java `targetY`).
    pub grade: i32,
    /// The grade is half a block higher: a bottom slab goes at `grade + 1` on paved columns.
    pub half: bool,
    /// The natural ground and water (un-reshaped terrain).
    pub natural: Natural,
    pub district: District,
    pub zone: Zone,
    pub lot: LotKey,
}

impl ColumnCtx {
    /// Natural ground Y (top solid block).
    pub fn natural_y(&self) -> i32 {
        self.natural.ground
    }

    /// Natural water surface Y (top water block), if natural water is here.
    pub fn water_y(&self) -> Option<i32> {
        self.natural.water
    }

    pub fn wet(&self) -> bool {
        self.natural.wet()
    }

    pub fn cheb(&self) -> i32 {
        cheb(self.dx, self.dz)
    }

    pub fn in_core(&self) -> bool {
        self.cheb() <= CORE_HALF
    }
}

/// Which owner took a column in the owner chain (spec §8.3), for the overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Owner {
    /// No owner claimed it.
    #[default]
    None,
    Airport,
    Depot,
    Works,
    Rescue,
    Landmark,
    Rural,
    Coast,
    Street,
    Signature,
    StationPlaza,
    Lot,
    FringeDeck,
    Bare,
}

/// One chunk of a city, as the overlay passes see it.
pub struct ChunkCtx<'a> {
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// The chunk's first column.
    pub x0: i32,
    pub z0: i32,
    /// The 256 columns, x fastest.
    pub columns: &'a [ColumnCtx],
    /// Who owned each column, x fastest.
    pub owners: &'a [Owner],
}

impl ChunkCtx<'_> {
    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (i, k) = (x - self.x0, z - self.z0);
        ((0..16).contains(&i) && (0..16).contains(&k)).then_some((i + 16 * k) as usize)
    }

    /// The column at (x, z), if it is in this chunk.
    pub fn column(&self, x: i32, z: i32) -> Option<&ColumnCtx> {
        self.index(x, z).map(|i| &self.columns[i])
    }

    /// The owner of (x, z), if it is in this chunk.
    pub fn owner(&self, x: i32, z: i32) -> Option<Owner> {
        self.index(x, z).map(|i| self.owners[i])
    }

    pub fn plot(&self) -> Plot {
        Plot::new(self.x0, self.z0, self.x0 + 15, self.z0 + 15)
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        self.index(x, z).is_some()
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Where writers put blocks: one chunk's buffer. Writes outside the chunk (or the
/// world's height) are dropped silently, so a writer may draw a whole object and
/// let the sink clip it.
///
/// Blocks are named by strings such as `"minecraft:oak_stairs[facing=east,half=bottom]"`.
/// Every string must be listed in some module's `BLOCKS` (collected in
/// `registry::BLOCK_LISTS`); an unlisted one is skipped and fails the piece with an
/// error naming the writer. Strings with `facing`, `axis`, rail `shape` or side
/// (`north=`...) properties get all four rotations listed automatically, so
/// `Blk::rotated` and [`BlockSink::set_rotated`] always resolve.
///
/// **Carve rule (spec §8.3).** Passes flagged as carvers (transit, entrances, kiosk
/// links, sewer) write the transit volumes. Blocks they write, and air where they
/// `carve`, beat every other pass regardless of order: transit is carved last.
pub trait BlockSink {
    /// The listed block's handle (cache it in hot loops), or `None` if unlisted.
    fn key(&self, block: &str) -> Option<Blk>;

    /// Write a resolved block.
    fn put(&mut self, pos: [i32; 3], block: Blk);

    /// Write a block by name. An unlisted name is skipped and reported.
    fn set(&mut self, pos: [i32; 3], block: &str) {
        match self.key(block) {
            Some(b) => self.put(pos, b),
            None => self.unlisted(block),
        }
    }

    /// Write a block authored in a local frame, turned by `rot` (facing, axis, rail
    /// shape and side properties follow).
    fn set_rotated(&mut self, pos: [i32; 3], block: &str, rot: Rot) {
        match self.key(block) {
            Some(b) => self.put(pos, b.rotated(rot)),
            None => self.unlisted(block),
        }
    }

    /// Write a block with a block entity: `nbt` holds the entity's `id` and fields
    /// (a container's empty `Items`, the depot terminal's city key...).
    fn set_be(&mut self, pos: [i32; 3], block: &str, nbt: Compound);

    /// Mark `pos` as inside a transit volume: air at the end, unless a carver pass
    /// authored a block there (spec §8.3's carve rule).
    fn carve(&mut self, pos: [i32; 3]);

    /// Spawn an entity from its saved NBT (`id`, `Pos`...) with the chunk, e.g. zoo
    /// residents. Keep the `"horizon:finalize"` byte to have the game finish it as a
    /// structure mob.
    fn spawn(&mut self, nbt: Compound);

    /// The natural ground and water at any column (a terrain query).
    fn natural(&self, x: i32, z: i32) -> Natural;

    /// Whether (x, z) lies in the chunk being written: writers can skip work elsewhere.
    fn in_chunk(&self, x: i32, z: i32) -> bool;

    /// Report an unlisted block name (the default `set` calls it).
    fn unlisted(&mut self, block: &str);
}

/// A writer in the owner chain: per column, the first list entry that `claims` the
/// column writes it. Transit writers use the same trait but all of them run.
pub trait ColumnWriter: Sync {
    /// For error messages.
    fn name(&self) -> &'static str;
    /// Whether this writer owns column (x, z). Pure, cheap and chunk-order independent.
    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool;
    /// Write the column.
    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink);
}

/// An overlay pass (streetlights, furniture, details...): runs once per chunk after
/// the owner chain, in spec §8.3's order; later overlays override earlier ones.
pub trait OverlayWriter: Sync {
    fn name(&self) -> &'static str;
    fn write(&self, plan: &CityPlan, chunk: &ChunkCtx, sink: &mut dyn BlockSink);
}

// ---------------------------------------------------------------------------
// The city plan (spec §8.1)
// ---------------------------------------------------------------------------

/// One subway station of a trunk line (spec §2.4, §7). Both lines' records exist
/// at a transfer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// The line's road-axis family: `Axis::X` is a north-south line at
    /// `x = centre + line_offset`, `Axis::Z` an east-west one at `z = centre + line_offset`.
    pub line: Axis,
    /// The line's offset from the centre, a multiple of 768.
    pub line_offset: i32,
    /// The station's offset along its line, a multiple of 384 (its "along index" times 384).
    pub along: i32,
    /// World column of the station core (on the line).
    pub core: (i32, i32),
    /// Train walking Y, `streetReference - 23` (flat for ±56 around the station).
    pub walking_y: i32,
    pub is_transfer: bool,
    /// A stop of the centre shuttle (the N-S line at the centre, every third station).
    pub is_shuttle_stop: bool,
    /// The street entrance, when the corner lot accepts one (spec §2.4).
    pub entrance: Option<StationEntrance>,
}

impl Station {
    /// World column of station-frame (side, along): `side` runs from the line into the
    /// entrance lot (+x for N-S lines, +z for E-W lines), `along` along the line.
    pub fn at(&self, side: i32, along: i32) -> (i32, i32) {
        match self.line {
            Axis::X => (self.core.0 + side, self.core.1 + along),
            Axis::Z => (self.core.0 + along, self.core.1 + side),
        }
    }
}

/// A station's street entrance on its corner lot (the lot whose north-west corner
/// is the station core).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StationEntrance {
    pub lot: LotKey,
    /// Street grade at the stair top.
    pub grade: i32,
    /// `grade - (walking_y - 1)`; 6..=31 is the direct stair, deeper the switchback.
    pub descent: i32,
    /// Deeper than 31: the older switchback form.
    pub switchback: bool,
    /// The official station marker, `at(entry + 2, 25)` at `grade` (spec §2.4 "Hook").
    pub tread: [i32; 3],
    /// The box the entrance keeps clear (its footprint grown by 5); the lot's
    /// building takes a remainder plot beside it, graded flat as a plaza at `grade`.
    pub clear: Plot,
}

/// The freight depot's site (spec §4.13): `road` is the carriageway edge point,
/// `inward` points into the lot. `at(depth, side) = road + inward*depth + cw*side`,
/// with `cw` the inward direction turned a quarter clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepotSite {
    pub lot: LotKey,
    pub road: (i32, i32),
    pub inward: Dir,
    /// Street grade at the road point: the depot's ground.
    pub y: i32,
}

impl DepotSite {
    pub fn at(&self, depth: i32, side: i32) -> (i32, i32) {
        let (ix, iz) = self.inward.step();
        let (cx, cz) = self.inward.rotate(Rot::R90).step();
        (self.road.0 + ix * depth + cx * side, self.road.1 + iz * depth + cz * side)
    }
}

/// Rural ring sites (spec §4.19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuralKind {
    Estate,
    /// One of the six farms, 0..6 in the spec's listed order.
    Farm(u8),
}

/// A rural site: graded flat at `base_y` over its plot (local +Z faces the city).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuralSite {
    pub kind: RuralKind,
    pub plot: Plot,
    pub frame: Frame,
    pub base_y: i32,
}

/// A coastal city's maritime frame (spec §1.5 "Coast").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoastFrame {
    /// Centre and turn; local +Z points seaward.
    pub frame: Frame,
    /// Local footprint, x -390..390 and z -350..780.
    pub local: Plot,
    /// Quay height, sea + 2.
    pub quay_y: i32,
}

/// One city, computed once from the seed and shared read-only by every worker.
///
/// The plan core (`city::plan`) fills the fields in `plan::build`; the accessors
/// below answer from them. Their signatures are the contract the writer agents
/// compile against. Heavy internals (roads, grades, transit datum, pads, sites)
/// live in [`CityPlan::data`].
pub struct CityPlan {
    pub id: CityId,
    /// The terrain seed (`World::seed`).
    pub seed: u64,
    /// The game's world seed, which `terrain::horizon::world` takes (`seed` is mixed
    /// from it). Use [`CityPlan::world`] where a writer needs terrain queries.
    pub world_seed: i64,
    /// `layoutSeed` (spec §1.2): every per-city decision derives from it.
    pub layout_seed: u64,
    pub centre_x: i32,
    pub centre_z: i32,
    /// The survey's centre height (spec §1.3).
    pub centre_y: i32,
    /// Landmark rotation, `floorMod(layoutSeed, 4)` (spec §4.1).
    pub rot: Rot,
    /// Signature-tower rotation, `(layoutSeed>>>9)%4` (spec §4.7).
    pub skyline_rot: Rot,
    pub coast: Option<CoastFrame>,
    /// Whether the airport district exists (it replaces the suspension bridge).
    pub airport: bool,
    pub landmarks: Vec<LandmarkReservation>,
    pub signatures: Vec<SignatureSite>,
    /// Lot grid over `-LOT_REACH..LOT_REACH` on both axes (x fastest); empty until planned.
    pub lots: Vec<LotCell>,
    /// The plan core's internals (roads, grades, transit datum, pads, sites).
    pub(crate) data: crate::city::plan::PlanData,
    /// Lazily built lot plans (a cache).
    lot_plans: Memo<LotKey, Arc<LotPlan>>,
}

impl CityPlan {
    /// A plan with only its identity and centre; every accessor gives its default.
    pub fn empty(id: CityId, seed: u64, layout_seed: u64, centre_x: i32, centre_z: i32, centre_y: i32) -> Self {
        Self {
            id,
            seed,
            world_seed: 0,
            layout_seed,
            centre_x,
            centre_z,
            centre_y,
            rot: Rot::from_turns((layout_seed % 4) as i64),
            skyline_rot: Rot::from_turns(((layout_seed >> 9) % 4) as i64),
            coast: None,
            airport: false,
            landmarks: Vec::new(),
            signatures: Vec::new(),
            lots: Vec::new(),
            data: Default::default(),
            lot_plans: Memo::new(4096),
        }
    }

    /// The terrain of this city's world (shared, cheap after the first call). Never
    /// `terrain::horizon::world(plan.seed as i64)`: `seed` is the mixed terrain seed.
    pub fn world(&self) -> World {
        crate::terrain::horizon::world(self.world_seed)
    }

    /// Chebyshev distance from the centre.
    pub fn cheb(&self, x: i32, z: i32) -> i32 {
        cheb(x - self.centre_x, z - self.centre_z)
    }

    /// Inside the rural/influence reach (5,908).
    pub fn in_reach(&self, x: i32, z: i32) -> bool {
        self.cheb(x, z) <= MAX_REACH
    }

    /// Inside the square core (2,352).
    pub fn in_core(&self, x: i32, z: i32) -> bool {
        self.cheb(x, z) <= CORE_HALF
    }

    /// The municipal mask, `adoptsColumn` (spec §1.4): the historic core, developable
    /// lots and fringe roads.
    pub fn contains(&self, x: i32, z: i32) -> bool {
        crate::city::plan::hooks::contains(self, x, z)
    }

    /// Whether the city writes this column's surface, so wild decor, vanilla
    /// structure starts and natural spawns keep out (spec §8.2).
    pub fn managed(&self, x: i32, z: i32) -> bool {
        crate::city::plan::hooks::managed(self, x, z)
    }

    /// Whether wild decor must skip column (x, z). The decor hook.
    pub fn suppresses_decor(&self, x: i32, z: i32) -> bool {
        self.managed(x, z)
    }

    /// Whether any city writer (core, fringe, farms, estate, coast, transit)
    /// touches the chunk: the metropolis piece exists there.
    pub fn touches_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        crate::city::plan::hooks::touches_chunk(self, chunk_x, chunk_z)
    }

    /// Biome admission (spec §1.3.4): a chunk that fails gets only the transit
    /// passes. Horizon's land is all city-eligible except volcanic cones.
    pub fn admits_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        crate::city::plan::hooks::admits_chunk(self, chunk_x, chunk_z)
    }

    /// The density reshape at (x, z) (spec §8.2), or `None` to keep the land. Reads
    /// natural ground through [`World::natural`] only.
    pub fn floor(&self, world: &World, x: i32, z: i32) -> Option<CityFloor> {
        crate::city::plan::grades::floor(self, world, x, z)
    }

    /// The planned surface height (Y of the top block) at (x, z) in half blocks'
    /// precision (spec §2.2): `.5` puts a bottom slab at `grade + 1` on paved
    /// columns. `None` where the city leaves the land alone. Fringe lot columns
    /// may still keep their land when it is far from this (see [`CityPlan::column`],
    /// whose grade is the ground actually there).
    pub fn grade(&self, x: i32, z: i32) -> Option<f64> {
        crate::city::plan::grades::grade(self, x, z)
    }

    /// The lot holding column (x, z).
    pub fn lot_at(&self, x: i32, z: i32) -> LotKey {
        LotKey::of(x - self.centre_x, z - self.centre_z)
    }

    /// A lot's world rectangle.
    pub fn lot_plot(&self, key: LotKey) -> Plot {
        let (ox, oz) = key.min_offset();
        let (x, z) = (self.centre_x + ox, self.centre_z + oz);
        Plot::new(x, z, x + LOT - 1, z + LOT - 1)
    }

    /// The lot minus its `lotInset` on each side (spec §2.1): the facade lines,
    /// `halfWidth + 4` from each street's centreline, 4 where no street runs.
    pub fn lot_inset_plot(&self, key: LotKey) -> Plot {
        crate::city::plan::lots::inset_plot(self, key)
    }

    /// The eager per-lot answer: zone, district and use.
    pub fn lot(&self, key: LotKey) -> LotCell {
        let span = 2 * LOT_REACH;
        let (i, k) = (key.x + LOT_REACH, key.z + LOT_REACH);
        if self.lots.is_empty() || !(0..span).contains(&i) || !(0..span).contains(&k) {
            return LotCell::default();
        }
        self.lots[(i + span * k) as usize]
    }

    /// The lazy per-lot plan (building, houses, amenity or signature spec).
    pub fn lot_plan(&self, key: LotKey) -> Arc<LotPlan> {
        self.lot_plans.get_or_compute(key, || Arc::new(self.build_lot_plan(key)))
    }

    /// Spec §4.2: the lot's building, houses, amenity or signature spec.
    fn build_lot_plan(&self, key: LotKey) -> LotPlan {
        crate::city::plan::lots::build_lot_plan(self, key)
    }

    /// The road a column is on or beside (carriageway or sidewalk). `None` inside
    /// landmark reservations, rural sites and the coast box, which own their columns.
    pub fn street(&self, x: i32, z: i32) -> Option<StreetHit> {
        crate::city::plan::roads::street(self, x, z)
    }

    /// Half width of core road line `index` on `axis`, or `None` when the line has no
    /// core road. Fringe lanes narrow along their length: use
    /// [`CityPlan::road_half_width_at`] or [`CityPlan::street`] for them.
    pub fn road_half_width(&self, axis: Axis, index: i32) -> Option<i32> {
        self.data.roads.core_half_width(axis, index)
    }

    /// The road on line `index` of `axis` at offset `along` from the centre (core or
    /// fringe lane or trail): its kind and half width.
    pub fn road_half_width_at(&self, axis: Axis, index: i32, along: i32) -> Option<(RoadKind, i32)> {
        let (dx, dz) = match axis {
            Axis::X => (index * LOT, along),
            Axis::Z => (along, index * LOT),
        };
        self.data.roads.lane(axis, index, dx, dz).map(|l| (l.kind, l.hw))
    }

    /// The landmark reservation covering (x, z).
    pub fn landmark_at(&self, x: i32, z: i32) -> Option<&LandmarkReservation> {
        self.landmarks.iter().find(|l| l.plot.contains(x, z))
    }

    /// The signature tower site covering (x, z).
    pub fn signature_at(&self, x: i32, z: i32) -> Option<&SignatureSite> {
        self.signatures.iter().find(|s| s.plot.contains(x, z))
    }

    /// The transit datum `streetReference` (spec §2.4): never above the streets
    /// near it, flat for ±56 around every station node.
    pub fn street_reference(&self, x: i32, z: i32) -> f64 {
        self.data.transit.street_reference(x - self.centre_x, z - self.centre_z, self.centre_y)
    }

    /// Train walking Y: `streetReference - 23` (spec §2.4).
    pub fn walking_y(&self, x: i32, z: i32) -> f64 {
        self.street_reference(x, z) - 23.0
    }

    /// Sewer floor Y: `floor(streetReference) - 10` (spec §2.5).
    pub fn sewer_floor(&self, x: i32, z: i32) -> i32 {
        self.street_reference(x, z).floor() as i32 - 10
    }

    /// Every trunk station (both lines' records at a transfer), spec §2.4.
    pub fn stations(&self) -> &[Station] {
        &self.data.stations
    }

    /// The freight depot's site, if one fitted (the city exists either way).
    pub fn depot(&self) -> Option<&DepotSite> {
        self.data.depot.as_ref()
    }

    /// The public works yard's lot (spec §4.14), beside the depot.
    pub fn works_lot(&self) -> Option<LotKey> {
        self.data.works
    }

    /// The rescue lots along the depot street (spec §4.15): annex first, then triage.
    pub fn rescue_lots(&self) -> &[LotKey] {
        &self.data.rescue
    }

    /// The estate and the six farms (spec §4.19).
    pub fn rural_sites(&self) -> &[RuralSite] {
        &self.data.rural
    }

    /// The column context for (x, z). Cheap: one natural sample plus plan lookups.
    /// `grade` is the planned surface where the city fully owns the ground, else the
    /// (reshaped) ground actually there.
    pub fn column(&self, world: &World, x: i32, z: i32) -> ColumnCtx {
        let natural = Natural::of(world, x, z);
        let (grade, half) = crate::city::plan::grades::column_grade(self, world, x, z, natural);
        let lot = self.lot_at(x, z);
        let cell = self.lot(lot);
        ColumnCtx {
            x,
            z,
            dx: x - self.centre_x,
            dz: z - self.centre_z,
            grade,
            half,
            natural,
            district: cell.district,
            zone: cell.zone,
            lot,
        }
    }
}
