//! The terrain's own blocks, declared in code through the `blocks` hook (see
//! `lib.rs`). Each set is its own module, with its models, blockstates and
//! textures under `assets/goudatry/` and its loot under `data/goudatry/loot_table/blocks/`:
//!
//! - `regions`: the Starfall, Cosmic and Frontier region blocks (they replace the
//!   vanilla stand-ins in the surface rules and the regions' decoration);
//! - `woods`: the Redwood and Cloud Canopy wood sets;
//! - `wild`: the Wild Overworld's site and hazard blocks, the Kryptonite crystal and
//!   the End Gate's static blocks.
//!
//! Every declaration is pure: the hook is asked once at start on every side and
//! must push the same blocks each time.

use mod_api::Block;

pub mod city;
pub mod ocean;
pub mod regions;
pub mod wild;
pub mod woods;

/// Every terrain block, in a fixed order.
pub fn declare(out: &mut Vec<Block>) {
    regions::declare(out);
    woods::declare(out);
    wild::declare(out);
    ocean::declare(out);
    city::declare(out);
}
