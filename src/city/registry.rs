//! The city's writer lists and block lists, in spec §8.3's order.
//!
//! `chunk` runs, per chunk:
//! 1. [`TRANSIT`]: every claiming writer, as a carver pass (subway first, so
//!    later fills never cover it).
//! 2. The owner chain [`OWNER_CHAIN`]: per column, the first writer of the first
//!    list that claims the column writes it, and no one else does.
//! 3. The overlays [`OVERLAYS`], in order; later ones override earlier ones.
//! 4. The carve rule: carver passes' blocks and carved air win (see `BlockSink`).
//!
//! **Adding a writer.** Each list below is marked with the agent that owns it. Add
//! your writer as `&your_module::YourWriter` (a unit struct implementing
//! `ColumnWriter` or `OverlayWriter`) to your own list only, and add your module's
//! `BLOCKS` to [`BLOCK_LISTS`]. Keep one entry per line so parallel edits merge.

use super::types::{ColumnWriter, OverlayWriter, Owner};

// ---- 1. Transit pre-pass (carver) -------------------------------------------

/// Streets and underground agent: subway tunnels, trunk and landmark-branch
/// stations (spec §2.4). All claiming writers run.
pub const TRANSIT: &[&dyn ColumnWriter] = &[
    &super::write::subway::Subway,
];

// ---- 2. Owner chain (first claim wins) ----------------------------------------

/// Landmarks agent: the airport district (spec §4.8).
pub const AIRPORT: &[&dyn ColumnWriter] = &[
    &super::landmarks::airport::Airport,
];

/// Sites agent: the freight depot, then its road-repair strip (spec §4.13).
pub const DEPOT: &[&dyn ColumnWriter] = &[
    &super::sites::depot::Depot,
    &super::sites::depot::RepairStrip,
];

/// Sites agent: the public works yard (spec §4.14).
pub const WORKS: &[&dyn ColumnWriter] = &[
    &super::sites::works::Works,
];

/// Sites agent: rescue lots (spec §4.15).
pub const RESCUE: &[&dyn ColumnWriter] = &[
    &super::sites::rescue::Rescue,
];

/// Landmarks agent: launch complex, opera house, bridges, zoo, labs, stadium
/// (spec §4.5, §2.6).
pub const LANDMARKS: &[&dyn ColumnWriter] = &[
    &super::landmarks::launch::LaunchComplex,
    &super::landmarks::opera::OperaHouse,
    &super::landmarks::zoo::Zoo,
    &super::landmarks::starlabs::ResearchCampus,
    &super::landmarks::stadium::Stadium,
    &super::landmarks::bridges::SuspensionBridge,
    &super::landmarks::bridges::AirportBridge,
];

/// Sites agent: rural estate, farms, farm approach, fringe coast, regional
/// hospital (spec §4.16, §4.19).
pub const RURAL: &[&dyn ColumnWriter] = &[
    &super::sites::rural_estate::Estate,
    &super::sites::farms::Farm,
    &super::sites::farms::Approach,
    &super::sites::hospital::Hospital,
];

/// Sites agent: the maritime district (spec §4.17).
pub const COAST: &[&dyn ColumnWriter] = &[
    &super::sites::coast::Coast,
];

// Generic surface, in its own order:

/// Streets and underground agent: street, sidewalk, crosswalk, half steps (spec §2.1-2.2).
pub const STREETS: &[&dyn ColumnWriter] = &[
    &super::write::street::Streets,
];

/// Landmarks agent: skyline signature lots (spec §4.7, §4.9).
pub const SIGNATURES: &[&dyn ColumnWriter] = &[
    &super::landmarks::casino::CasinoTower,
    &super::landmarks::skyline::SignatureTowers,
];

/// Streets and underground agent: subway station plazas (spec §2.4).
pub const STATION_PLAZAS: &[&dyn ColumnWriter] = &[
    &super::write::entrance::StationPlazas,
];

/// Buildings agent: building, then houses, then amenity (spec §4.3-4.4, §4.10-4.12, §4.20).
pub const LOTS: &[&dyn ColumnWriter] = &[
    &super::write::building::BuildingWriter,
    &super::write::houses::HousesWriter,
    &super::write::amenities::AmenityWriter,
];

/// Streets and underground agent: fringe decks over water (spec §1.5).
pub const FRINGE_DECKS: &[&dyn ColumnWriter] = &[
];

/// Plan core: bare graded ground, the chain's last resort (grass or hardstanding on
/// any managed column no writer above took).
pub const BARE: &[&dyn ColumnWriter] = &[
    &super::write::ground::Ground,
];

/// The owner chain in Java's priority order (spec §8.3).
pub const OWNER_CHAIN: &[(Owner, &[&dyn ColumnWriter])] = &[
    (Owner::Airport, AIRPORT),
    (Owner::Depot, DEPOT),
    (Owner::Works, WORKS),
    (Owner::Rescue, RESCUE),
    (Owner::Landmark, LANDMARKS),
    (Owner::Rural, RURAL),
    (Owner::Coast, COAST),
    (Owner::Street, STREETS),
    (Owner::Signature, SIGNATURES),
    (Owner::StationPlaza, STATION_PLAZAS),
    (Owner::Lot, LOTS),
    (Owner::FringeDeck, FRINGE_DECKS),
    (Owner::Bare, BARE),
];

// ---- 3. Overlays (in order; later override earlier) ---------------------------

/// Streets and underground agent: streetlights and signals (spec §5.1).
pub const LIGHTS: &[&dyn OverlayWriter] = &[
    &super::write::lights::Streetlights,
];

/// Streets and underground agent: street furniture (spec §5.1).
pub const FURNITURE: &[&dyn OverlayWriter] = &[
    &super::write::furniture::StreetFurniture,
];

/// Streets and underground agent: surface utilities, poles (spec §2.5).
pub const UTILITIES: &[&dyn OverlayWriter] = &[
    &super::write::furniture::UtilityPoles,
];

/// Urban details (spec §2.3, §4.18). Streets agent: alleys, footbridges, plaza
/// corners. Buildings agent: fire escapes, courts, roof programmes, roof bridges.
pub const DETAILS: &[&dyn OverlayWriter] = &[
    &super::write::building_details::BuildingDetails,
    &super::write::details_street::StreetDetails,
];

/// Streets and underground agent: subway street entrances (carver; spec §2.4).
pub const ENTRANCES: &[&dyn OverlayWriter] = &[
    &super::write::entrance::Entrances,
];

/// Streets and underground agent: landmark kiosk links (carver; spec §2.4).
pub const KIOSK_LINKS: &[&dyn OverlayWriter] = &[
    &super::write::kiosk::KioskLinks,
];

/// Streets and underground agent: sewer mains and manholes (carver; spec §2.5).
pub const SEWER: &[&dyn OverlayWriter] = &[
    &super::write::sewer::Sewer,
];

/// One overlay pass: whether it is a carver pass, and its writers.
pub struct OverlayPass {
    pub carver: bool,
    pub writers: &'static [&'static dyn OverlayWriter],
}

/// The overlay passes in spec §8.3's order.
pub const OVERLAYS: &[OverlayPass] = &[
    OverlayPass { carver: false, writers: LIGHTS },
    OverlayPass { carver: false, writers: FURNITURE },
    OverlayPass { carver: false, writers: UTILITIES },
    OverlayPass { carver: false, writers: DETAILS },
    OverlayPass { carver: true, writers: ENTRANCES },
    OverlayPass { carver: true, writers: KIOSK_LINKS },
    OverlayPass { carver: true, writers: SEWER },
];

// ---- Blocks -------------------------------------------------------------------

/// Every module's `BLOCKS`. Add yours on its own line.
pub const BLOCK_LISTS: &[&[&str]] = &[
    super::blocks::BLOCKS,
    super::landmarks::canvas::BLOCKS,
    super::landmarks::grounds::BLOCKS,
    super::landmarks::launch::BLOCKS,
    super::landmarks::opera::BLOCKS,
    super::landmarks::zoo::BLOCKS,
    super::landmarks::starlabs::BLOCKS,
    super::landmarks::stadium::BLOCKS,
    super::landmarks::skyline::BLOCKS,
    super::landmarks::casino::BLOCKS,
    super::landmarks::casino_hotel::BLOCKS,
    super::landmarks::airport::BLOCKS,
    super::landmarks::bridges::BLOCKS,
    super::sites::coast::BLOCKS,
    super::sites::rural_estate::BLOCKS,
    super::sites::farms::BLOCKS,
    super::sites::depot::BLOCKS,
    super::sites::works::BLOCKS,
    super::sites::rescue::BLOCKS,
    super::sites::hospital::BLOCKS,
    crate::terrain::blocks::city::FURNITURE_BLOCKS,
    crate::terrain::blocks::city::FIXTURE_BLOCKS,
    super::write::bkeys::BLOCKS,
    super::write::bkeys::PALETTE_BLOCKS,
    super::write::fixture_layout::PIECE_BLOCKS,
    super::write::street::BLOCKS,
    super::write::fringe::BLOCKS,
    super::write::ground::BLOCKS,
    super::write::lights::BLOCKS,
    super::write::furniture::BLOCKS,
    super::write::subway::BLOCKS,
    super::write::station::BLOCKS,
    super::write::entrance::BLOCKS,
    super::write::kiosk::BLOCKS,
    super::write::sewer::BLOCKS,
    super::write::details_street::BLOCKS,
];
