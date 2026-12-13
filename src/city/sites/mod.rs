//! Service sites, coast and rural writers (spec §8.6 agent 5): depot, works yard,
//! rescue lots, regional hospital, coast, maritime district, rural estate, farms.
//! Each module exports its writers and `pub const BLOCKS: &[&str]`; register both
//! in `super::registry`. Add one `pub mod` line per module.

pub mod coast;
pub mod maritime;
pub mod rural_estate;
pub mod farms;
pub mod depot;
pub mod works;
pub mod rescue;
pub mod hospital;
