//! The Redwood and Cloud Canopy wood sets, ported from the Java `EpicRedwoodBlocks` and
//! `EpicCloudCanopyBlocks` (37 blocks, every one with its block item).
//!
//! Each block copies the vanilla template the Java block was built from
//! (`Properties.ofFullCopy`), so classes, states, sounds and map colours are vanilla's; only
//! Java's `strength(..)` overrides are restated (hardness and blast resistance alike). Models,
//! blockstates, item definitions and textures are the Java files under `assets/goudatry/`, loot
//! is under `data/goudatry/loot_table/blocks/` and the crafting recipes under
//! `data/goudatry/recipe/`. The port changes a few files:
//!
//! - both leaves models use `block/cube_all` instead of `block/leaves`: the textures are painted
//!   green and Java never tinted them, so no inherited foliage tint can darken them;
//! - the fern fronds, the Redwood sapling and door models name their `render_type` (their
//!   textures have holes), as the Cloud Canopy ones already did;
//! - `redwood_planks` crafts from `#goudatry:redwood_logs`, as Cloud Canopy planks did from
//!   `#goudatry:cloud_canopy_logs`; the Redwood gets the Cloud Canopy's wood recipes; the two
//!   sapling recipes get a valid 3x3 pattern (Java's rows had unequal widths);
//! - each loot table keeps its own `random_sequence` instead of sharing oak's.
//!
//! Not yet ported, for later passes:
//!
//! - **Sapling growth.** The saplings are plain `spruce_sapling` / `oak_sapling` copies and,
//!   until then, grow their template's vanilla tree. Java's `advanceTree` grew a 1x1 sapling
//!   into a 26 to 45 tall tree and a 2x2, 3x3 or 4x4 square of saplings into a giant (Redwood
//!   trunks 3, 6 and 8 wide, 76 to 200 tall; Cloud Canopy 150 to 280 tall through the
//!   budgeted `CloudCanopyGrowthService`). That pass needs `block_grow_feature` to cancel the
//!   vanilla tree for these two saplings, the square search, a loaded-chunk and soil check,
//!   and a tree writer shared with the worldgen giants (a per-tick block budget for the Cloud
//!   Canopy's), kept pure in seed and position.
//! - **Branch plants.** Java's Cloud Canopy epiphyte and fern also stand on logs and leaves
//!   (`mayPlaceOn`). Here they copy `minecraft:fern`, so a player can only plant them on
//!   soil and one on a branch pops off when a neighbour updates. Worldgen writes them
//!   directly; a `may_place_on` / `can_survive` block part would restore Java's rule.
//! - **Leaf behaviour.** Java's leaves never dropped falling-leaf particles, and Cloud Canopy
//!   leaves skipped faces between two of themselves. The templates' vanilla particles show
//!   until a hook can turn them off.
//! - Axe stripping, fire spread and most recipe-book unlock advancements: Java had none of
//!   them either.

use mod_api::{Block, BlockProperties};

/// One declaration: id, vanilla template, and Java's `strength(..)` override if any.
type Decl = (&'static str, &'static str, Option<f32>);

/// The Redwood set (Java `EpicRedwoodBlocks`).
const REDWOOD: &[Decl] = &[
    ("redwood_log", "minecraft:oak_log", Some(2.8)),
    ("stripped_redwood_log", "minecraft:stripped_oak_log", Some(2.8)),
    ("redwood_wood", "minecraft:oak_wood", Some(2.8)),
    ("stripped_redwood_wood", "minecraft:stripped_oak_wood", Some(2.8)),
    ("mossy_redwood_log", "minecraft:oak_log", Some(2.4)),
    ("redwood_planks", "minecraft:oak_planks", None),
    ("redwood_leaves", "minecraft:spruce_leaves", None),
    // A leaf block in Java too (`RedwoodLeavesBlock` on azalea leaves): it decays.
    ("redwood_fern_fronds", "minecraft:azalea_leaves", None),
    ("redwood_sapling", "minecraft:spruce_sapling", None),
    ("redwood_stairs", "minecraft:oak_stairs", None),
    ("redwood_slab", "minecraft:oak_slab", None),
    ("redwood_fence", "minecraft:oak_fence", None),
    ("redwood_fence_gate", "minecraft:oak_fence_gate", None),
    ("redwood_door", "minecraft:oak_door", None),
    ("redwood_trapdoor", "minecraft:oak_trapdoor", None),
    ("redwood_button", "minecraft:oak_button", None),
    ("redwood_pressure_plate", "minecraft:oak_pressure_plate", None),
];

/// The Cloud Canopy set (Java `EpicCloudCanopyBlocks`).
const CLOUD_CANOPY: &[Decl] = &[
    ("cloud_canopy_log", "minecraft:oak_log", Some(3.0)),
    ("stripped_cloud_canopy_log", "minecraft:stripped_oak_log", Some(3.0)),
    ("cloud_canopy_wood", "minecraft:oak_wood", Some(3.0)),
    ("stripped_cloud_canopy_wood", "minecraft:stripped_oak_wood", Some(3.0)),
    ("mossy_cloud_canopy_log", "minecraft:oak_log", None),
    ("cloud_canopy_planks", "minecraft:oak_planks", None),
    ("cloud_canopy_leaves", "minecraft:oak_leaves", None),
    ("cloud_canopy_epiphyte", "minecraft:fern", None),
    ("cloud_canopy_fern", "minecraft:fern", None),
    ("cloud_canopy_hanging_moss", "minecraft:pale_hanging_moss", None),
    ("cloud_canopy_vine", "minecraft:vine", None),
    ("cloud_canopy_sapling", "minecraft:oak_sapling", None),
    ("cloud_canopy_stairs", "minecraft:oak_stairs", None),
    ("cloud_canopy_slab", "minecraft:oak_slab", None),
    ("cloud_canopy_fence", "minecraft:oak_fence", None),
    ("cloud_canopy_fence_gate", "minecraft:oak_fence_gate", None),
    ("cloud_canopy_door", "minecraft:oak_door", None),
    ("cloud_canopy_trapdoor", "minecraft:oak_trapdoor", None),
    ("cloud_canopy_button", "minecraft:oak_button", None),
    ("cloud_canopy_pressure_plate", "minecraft:oak_pressure_plate", None),
];

/// Pushes both sets, Redwood first, in a fixed order.
pub fn declare(out: &mut Vec<Block>) {
    for &(id, template, strength) in REDWOOD.iter().chain(CLOUD_CANOPY) {
        let mut block = Block::new(format!("goudatry:{id}"), template);
        if let Some(s) = strength {
            block.properties = BlockProperties {
                hardness: Some(s),
                explosion_resistance: Some(s),
                ..BlockProperties::default()
            };
        }
        out.push(block);
    }
}
