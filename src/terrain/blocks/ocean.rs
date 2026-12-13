//! The deep sea's resource blocks, ported from Java `oceanresources/OceanResourceContent`
//! and `AbyssalNoduleBlock`. `super::super::ocean::abyss` places them.
//!
//! - `abyssal_mineral_nodules`: low clumps of mineral nodules on quiet basin floors,
//!   collected by hand. Template `heavy_core`: a plain waterloggable block with no support
//!   rule, so it brings vanilla's `waterlogged` state and water handling (Java's
//!   `SimpleWaterloggedBlock`). On it go Java's strength 0.45 / 1.5, stone sound, no
//!   occlusion and its 14 x 7 x 14 pixel shape for outline and collision. No block item,
//!   as in Java; it drops raw iron or raw copper, with a 2% chance of raw gold
//!   (`loot_table/blocks/abyssal_mineral_nodules.json`, from Java).
//! - `abyssal_riftstone`: the warp-touched rock of the riftstone lodes. Template
//!   `cobbled_deepslate`: a plain block with deepslate sounds (Java copies deepslate's
//!   properties, but `deepslate` itself would bring its `axis` state). On it go Java's
//!   strength 4.5 / 9, light 1, the correct-tool rule (with `needs_diamond_tool`, a tag
//!   fragment) and deepslate's map colour. It keeps its block item. Java dropped a
//!   `raw_riftstone` item; this mod has no such item yet, so it drops itself.
//!
//! Models, blockstates and textures come from Java unchanged
//! (`models/block/ocean_resources/`, `textures/block/surfaces/`).


use std::collections::BTreeMap;

use mod_api::{Block, BlockShapes};

// MapColor ids.
const MAP_STONE: u8 = 11;
const MAP_DEEPSLATE: u8 = 59;

/// The ocean resource blocks, in a fixed order.
pub fn declare(out: &mut Vec<Block>) {
    let mut nodules = Block::new("goudatry:abyssal_mineral_nodules", "minecraft:heavy_core").with_item(false);
    nodules.properties.hardness = Some(0.45);
    nodules.properties.explosion_resistance = Some(1.5);
    nodules.properties.sounds = Some("minecraft:stone".into());
    nodules.properties.occludes = Some(false);
    nodules.properties.map_color = Some(MAP_STONE);
    let shape = BlockShapes {
        properties: Vec::new(),
        values: BTreeMap::new(),
        default: Some(vec![[1.0 / 16.0, 0.0, 1.0 / 16.0, 15.0 / 16.0, 7.0 / 16.0, 15.0 / 16.0]]),
    };
    nodules.shapes = Some(shape.clone());
    nodules.collision_shapes = Some(shape);
    out.push(nodules);

    let mut riftstone = Block::new("goudatry:abyssal_riftstone", "minecraft:cobbled_deepslate").with_item(true);
    riftstone.properties.hardness = Some(4.5);
    riftstone.properties.explosion_resistance = Some(9.0);
    riftstone.properties.light = Some(1);
    riftstone.properties.requires_tool = Some(true);
    riftstone.properties.map_color = Some(MAP_DEEPSLATE);
    out.push(riftstone);
}
