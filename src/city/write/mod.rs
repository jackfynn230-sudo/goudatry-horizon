//! Street, underground and building writers (spec §8.6 agents 2 and 3). Each
//! module exports its writers (unit structs implementing `ColumnWriter` or
//! `OverlayWriter`) and `pub const BLOCKS: &[&str]`; register both in
//! `super::registry`. Add one `pub mod` line per module.
pub mod amenities;
pub mod apartments;
pub mod bank;
pub mod bkeys;
pub mod building;
pub mod building_details;
pub mod facade;
pub mod fixture_layout;
pub mod food;
pub mod houses;
pub mod rooftop;
pub mod room_kinds;
pub mod rooms;
pub mod stairwell;
pub mod details_street;
pub mod entrance;
pub mod fringe;
pub mod ground;
pub mod furniture;
pub mod kiosk;
pub mod lights;
pub mod sewer;
pub mod station;
pub mod street;
pub mod subway;
