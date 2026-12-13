//! The Starfall, Cosmic and Frontier region blocks (Java `block/StarfallBlocks`,
//! `cosmicbiomes/CosmicBiomeBlocks` and `cosmicfrontiers/FrontierBlocks`).
//!
//! Every one is a plain full cube with one blockstate variant, a `cube_all` or
//! `cube_bottom_top` model, and a block item:
//!
//! - Starfall: `starfall_regolith` (tuff sounds, hardness 1.2, no tool
//!   needed), `starfall_glass` (opaque impact glass: glass sounds, hardness 3,
//!   resistance 12, no tool needed) and `silver_star_moss` (moss sounds,
//!   hardness 0.6).
//! - Cosmic: `tempest_stone` (deepslate), `charged_fulgurite` (amethyst,
//!   light 7), `drift_stone` (stone), `anchor_crystal` (amethyst, light 5),
//!   `eclipse_bark` (birch wood), `eclipse_leaves` (non-occluding, grass
//!   sounds, hardness 0.2, snow map colour), `aurora_opalstone` (calcite) and
//!   `null_prism_ore` (amethyst, light 3).
//! - Frontier: `comet_froststone` (deepslate), `rime_crystal` (amethyst,
//!   light 4), `chiming_bark` (dark oak wood), `resonant_crystal` (amethyst,
//!   light 5), `comet_hearth` (chiseled stone bricks, light 10) and
//!   `resonance_baffle` (oak planks).
//!
//! The Java blocks were `Block::new` over `ofFullCopy(model)`: plain cubes with
//! the model's strength, sounds and tool rule, but none of its class. The
//! templates here are therefore plain vanilla blocks of the same kind (the
//! barks copy planks and keep the wood's resistance 2; the deepslate ones copy
//! cobbled deepslate at deepslate's hardness 3; the leaves copy the dried kelp
//! block, a plain grass-sounding cube), so nothing gains an axis, leaf decay
//! or vanilla falling-leaf particles the Java blocks never had. The crystals
//! keep the amethyst template, whose only extra is its chime when a projectile
//! hits it.
//!
//! Every block drops itself. The Java crystals dropped two shards
//! (`null_prism`, `comet_shard`, `resonant_shard`); those items are not ported
//! yet, so their loot drops the block until they are.

use mod_api::{Block, BlockProperties};

/// `MapColor.SNOW`.
const SNOW_MAP_COLOR: u8 = 8;

fn block(id: &str, template: &str, properties: BlockProperties) -> Block {
    let mut b = Block::new(id, template);
    b.properties = properties;
    b
}

/// A copy of `template` that emits `light`.
fn glowing(id: &str, template: &str, light: u8) -> Block {
    block(id, template, BlockProperties { light: Some(light), ..Default::default() })
}

/// A copy of `template` at hardness `hardness` and resistance `resistance`.
fn strength(id: &str, template: &str, hardness: f32, resistance: f32) -> Block {
    block(
        id,
        template,
        BlockProperties { hardness: Some(hardness), explosion_resistance: Some(resistance), ..Default::default() },
    )
}

pub fn declare(out: &mut Vec<Block>) {
    // Starfall: Java `Properties.of()` blocks, breakable by hand.
    out.push(block(
        "goudatry:starfall_regolith",
        "minecraft:tuff",
        BlockProperties {
            hardness: Some(1.2),
            explosion_resistance: Some(3.0),
            requires_tool: Some(false),
            ..Default::default()
        },
    ));
    out.push(block(
        "goudatry:starfall_glass",
        "minecraft:obsidian",
        BlockProperties {
            hardness: Some(3.0),
            explosion_resistance: Some(12.0),
            requires_tool: Some(false),
            sounds: Some("minecraft:glass".into()),
            ..Default::default()
        },
    ));
    out.push(block(
        "goudatry:silver_star_moss",
        "minecraft:clay",
        BlockProperties {
            hardness: Some(0.6),
            explosion_resistance: Some(0.6),
            sounds: Some("minecraft:moss_block".into()),
            ..Default::default()
        },
    ));

    // Cosmic.
    out.push(strength("goudatry:tempest_stone", "minecraft:cobbled_deepslate", 3.0, 6.0));
    out.push(glowing("goudatry:charged_fulgurite", "minecraft:amethyst_block", 7));
    out.push(Block::new("goudatry:drift_stone", "minecraft:stone"));
    out.push(glowing("goudatry:anchor_crystal", "minecraft:amethyst_block", 5));
    out.push(strength("goudatry:eclipse_bark", "minecraft:birch_planks", 2.0, 2.0));
    out.push(block(
        "goudatry:eclipse_leaves",
        "minecraft:dried_kelp_block",
        BlockProperties {
            hardness: Some(0.2),
            explosion_resistance: Some(0.2),
            map_color: Some(SNOW_MAP_COLOR),
            sounds: Some("minecraft:grass_block".into()),
            occludes: Some(false),
            ..Default::default()
        },
    ));
    out.push(Block::new("goudatry:aurora_opalstone", "minecraft:calcite"));
    out.push(glowing("goudatry:null_prism_ore", "minecraft:amethyst_block", 3));

    // Frontier.
    out.push(strength("goudatry:comet_froststone", "minecraft:cobbled_deepslate", 3.0, 6.0));
    out.push(glowing("goudatry:rime_crystal", "minecraft:amethyst_block", 4));
    out.push(strength("goudatry:chiming_bark", "minecraft:dark_oak_planks", 2.0, 2.0));
    out.push(glowing("goudatry:resonant_crystal", "minecraft:amethyst_block", 5));
    out.push(glowing("goudatry:comet_hearth", "minecraft:chiseled_stone_bricks", 10));
    out.push(Block::new("goudatry:resonance_baffle", "minecraft:oak_planks"));
}
