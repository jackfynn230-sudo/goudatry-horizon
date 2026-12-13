//! Landmark writers (spec §8.6 agent 4): launch complex, opera house, zoo,
//! S.T.A.R. labs, stadium, skyline signature towers, casino and hotel, airport,
//! bridges. Each module exports its writers and `pub const BLOCKS: &[&str]`;
//! register both in `super::registry`. Add one `pub mod` line per module.
pub mod canvas;
pub mod grounds;
pub mod launch;
pub mod opera;
pub mod zoo;
pub mod stadium;
pub mod starlabs;
pub mod skyline;
pub mod casino;
pub mod casino_hotel;
pub mod airport;
pub mod bridges;
