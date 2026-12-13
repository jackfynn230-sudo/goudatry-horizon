//! The buildings agent's block handles (spec §4.3-4.4, §4.10-4.12, §4.18, §4.20).
//!
//! Every block string the building, house and amenity writers use is listed once
//! here: [`BLOCKS`] (vanilla and single-block fixtures), [`PALETTE_BLOCKS`]
//! (district palettes, resolved by name per building) and the furniture parts in
//! `fixture_layout::PIECE_BLOCKS`. [`k`] resolves the fixed ones once into
//! [`Blk`] handles, so the hot column loops never hash a string.
//!
//! Directional blocks are listed facing north (doors, stairs, furniture) or
//! running north-south (panes, bars); [`face`] and [`run`] turn them, using the
//! table's automatic rotations.
//!
//! **Containers.** Writers emit [`Put`]s: a block plus, for containers and other
//! block-entity blocks, the block entity's id. [`emit`] writes them through
//! `BlockSink::set_be` with an empty inventory. Loot is deliberately off (spec §6);
//! [`container_nbt`] is the single hook a later pass can use to attach tables by
//! [`Site`].

use std::sync::OnceLock;

use mod_api::{Compound, Tag};

use crate::city::blocks::{self, Blk};
use crate::city::types::{BlockSink, Dir, District, Rot};

/// A block to write, with the block entity it carries (if any).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Put {
    pub b: Blk,
    /// Block entity id (`minecraft:barrel`, `goudatry:city_furniture_storage`...).
    pub be: Option<&'static str>,
}

impl From<Blk> for Put {
    fn from(b: Blk) -> Self {
        Put { b, be: None }
    }
}

impl Put {
    pub fn with(b: Blk, be: &'static str) -> Self {
        Put { b, be: Some(be) }
    }
}

/// Where a container stands: the loot hook's key (spec §6, `ContainerSite`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// What the container serves: "house_chest", "storage_room", "warehouse",
    /// "shop", "kitchen", "mailroom", "furniture"...
    pub role: &'static str,
    pub district: District,
}

/// The block entity NBT for a generated block: empty, as Java generated every
/// container (spec §6). **Loot hook:** to stock containers later, add a
/// `LootTable` string (and `LootTableSeed`) here chosen from `site`.
pub fn container_nbt(be: &'static str, site: Site) -> Compound {
    let _ = site;
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(be.into()));
    if is_inventory(be) {
        c.insert("Items".into(), Tag::List(Vec::new()));
    }
    c
}

fn is_inventory(be: &str) -> bool {
    matches!(
        be,
        "minecraft:barrel"
            | "minecraft:chest"
            | "minecraft:furnace"
            | "minecraft:smoker"
            | "minecraft:blast_furnace"
            | "minecraft:brewing_stand"
            | "goudatry:city_furniture_storage"
    )
}

/// Writes a [`Put`]: plain blocks through `put`, block-entity blocks through `set_be`.
#[inline]
pub fn emit(sink: &mut dyn BlockSink, pos: [i32; 3], p: Put, site: Site) {
    match p.be {
        None => sink.put(pos, p.b),
        Some(be) => {
            if sink.in_chunk(pos[0], pos[2]) {
                sink.set_be(pos, p.b.name(), container_nbt(be, site));
            }
        }
    }
}

/// The rotation that turns a north-facing block to face `d`.
#[inline]
pub fn rot_to(d: Dir) -> Rot {
    match d {
        Dir::North => Rot::R0,
        Dir::East => Rot::R90,
        Dir::South => Rot::R180,
        Dir::West => Rot::R270,
    }
}

/// A north-authored block turned to face `d`.
#[inline]
pub fn face(b: Blk, d: Dir) -> Blk {
    b.rotated(rot_to(d))
}

/// A north-south authored pane, bars or fence turned to run north-south (`ns`) or east-west.
#[inline]
pub fn run(b: Blk, ns: bool) -> Blk {
    if ns { b } else { b.rotated(Rot::R90) }
}

/// Resolves a listed string, falling back to air should registration have missed it.
pub fn blk(s: &str) -> Blk {
    blocks::id(s).unwrap_or_else(blocks::air)
}

/// The district palettes' blocks (spec §4.2), the civic ones and the house rows (§4.10).
pub const PALETTE_BLOCKS: &[&str] = &[
    "minecraft:gray_concrete",
    "minecraft:light_gray_concrete",
    "minecraft:white_concrete",
    "minecraft:gray_terracotta",
    "minecraft:polished_andesite",
    "minecraft:quartz_block",
    "minecraft:deepslate_bricks",
    "minecraft:light_blue_stained_glass",
    "minecraft:cyan_stained_glass",
    "minecraft:blue_stained_glass",
    "minecraft:gray_stained_glass",
    "minecraft:black_stained_glass",
    "minecraft:tinted_glass",
    "minecraft:polished_deepslate",
    "minecraft:smooth_stone",
    "minecraft:deepslate_tiles",
    "minecraft:iron_block",
    "minecraft:cut_copper",
    "minecraft:white_terracotta",
    "minecraft:calcite",
    "minecraft:stone_bricks",
    "minecraft:bricks",
    "minecraft:light_gray_terracotta",
    "minecraft:smooth_sandstone",
    "minecraft:tuff_bricks",
    "minecraft:smooth_quartz",
    "minecraft:polished_tuff",
    "minecraft:cut_sandstone",
    "minecraft:mud_bricks",
    "minecraft:yellow_terracotta",
    "minecraft:dark_oak_planks",
    "minecraft:prismarine_bricks",
    "minecraft:red_concrete",
    "minecraft:spruce_planks",
    "minecraft:dark_prismarine",
];

macro_rules! keys {
    ($($f:ident = $s:literal;)*) => {
        /// Every fixed block string the buildings agent writes.
        pub const BLOCKS: &[&str] = &[$($s,)*];

        /// The handles of [`BLOCKS`], resolved once.
        pub struct Keys { $(pub $f: Blk,)* }

        /// The resolved handles.
        pub fn k() -> &'static Keys {
            static K: OnceLock<Keys> = OnceLock::new();
            K.get_or_init(|| Keys { $($f: blk($s),)* })
        }
    };
}

keys! {
    air = "minecraft:air";
    stone = "minecraft:stone";
    stone_bricks = "minecraft:stone_bricks";
    chiseled_stone_bricks = "minecraft:chiseled_stone_bricks";
    stone_brick_slab = "minecraft:stone_brick_slab[type=bottom]";
    stone_brick_wall = "minecraft:stone_brick_wall";
    stone_brick_stairs = "minecraft:stone_brick_stairs[facing=north,half=bottom]";
    smooth_stone = "minecraft:smooth_stone";
    smooth_stone_slab = "minecraft:smooth_stone_slab[type=bottom]";
    smooth_stone_slab_top = "minecraft:smooth_stone_slab[type=top]";
    deepslate_tiles = "minecraft:deepslate_tiles";
    deepslate_bricks = "minecraft:deepslate_bricks";
    polished_deepslate = "minecraft:polished_deepslate";
    polished_deepslate_slab = "minecraft:polished_deepslate_slab[type=bottom]";
    polished_blackstone = "minecraft:polished_blackstone";
    polished_blackstone_slab = "minecraft:polished_blackstone_slab[type=bottom]";
    polished_blackstone_stairs = "minecraft:polished_blackstone_stairs[facing=north,half=bottom]";
    polished_andesite = "minecraft:polished_andesite";
    polished_andesite_stairs = "minecraft:polished_andesite_stairs[facing=north,half=bottom]";
    andesite_slab = "minecraft:andesite_slab[type=bottom]";
    polished_diorite = "minecraft:polished_diorite";
    copper_block = "minecraft:copper_block";
    exposed_copper = "minecraft:exposed_copper";
    oxidized_copper = "minecraft:oxidized_copper";
    waxed_copper_block = "minecraft:waxed_copper_block";
    waxed_cut_copper = "minecraft:waxed_cut_copper";
    waxed_oxidized_copper = "minecraft:waxed_oxidized_copper";
    lightning_rod = "minecraft:lightning_rod";
    iron_block = "minecraft:iron_block";
    gold_block = "minecraft:gold_block";
    iron_bars = "minecraft:iron_bars";
    iron_bars_ns = "minecraft:iron_bars[east=false,north=true,south=true,west=false]";
    iron_bars_cross = "minecraft:iron_bars[east=true,north=true,south=true,west=true]";
    furnace = "minecraft:furnace[facing=north]";
    smoker = "minecraft:smoker[facing=north]";
    blast_furnace = "minecraft:blast_furnace[facing=north]";
    barrel = "minecraft:barrel[facing=north]";
    barrel_up = "minecraft:barrel[facing=up]";
    chest = "minecraft:chest[facing=north]";
    crafting_table = "minecraft:crafting_table";
    cauldron = "minecraft:cauldron";
    lantern = "minecraft:lantern[hanging=false]";
    lantern_hang = "minecraft:lantern[hanging=true]";
    sea_lantern = "minecraft:sea_lantern";
    redstone_lamp = "minecraft:redstone_lamp";
    redstone_torch = "minecraft:redstone_torch";
    dark_oak_fence = "minecraft:dark_oak_fence";
    dark_oak_fence_ew = "minecraft:dark_oak_fence[east=true,north=false,south=false,west=true]";
    oak_fence = "minecraft:oak_fence";
    spruce_fence = "minecraft:spruce_fence";
    grass_block = "minecraft:grass_block";
    sand = "minecraft:sand";
    gravel = "minecraft:gravel";
    coarse_dirt = "minecraft:coarse_dirt";
    moss_block = "minecraft:moss_block";
    flowering_azalea = "minecraft:flowering_azalea";
    azalea_leaves = "minecraft:azalea_leaves[persistent=true]";
    flowering_azalea_leaves = "minecraft:flowering_azalea_leaves[persistent=true]";
    oak_leaves = "minecraft:oak_leaves[persistent=true]";
    dandelion = "minecraft:dandelion";
    poppy = "minecraft:poppy";
    water = "minecraft:water";
    smooth_quartz = "minecraft:smooth_quartz";
    smooth_quartz_slab = "minecraft:smooth_quartz_slab[type=bottom]";
    smooth_quartz_slab_top = "minecraft:smooth_quartz_slab[type=top]";
    quartz_block = "minecraft:quartz_block";
    quartz_pillar = "minecraft:quartz_pillar[axis=y]";
    quartz_slab = "minecraft:quartz_slab[type=bottom]";
    chiseled_quartz = "minecraft:chiseled_quartz_block";
    smooth_sandstone = "minecraft:smooth_sandstone";
    smooth_sandstone_slab = "minecraft:smooth_sandstone_slab[type=bottom]";
    cut_sandstone = "minecraft:cut_sandstone";
    stripped_oak_wood = "minecraft:stripped_oak_wood[axis=y]";
    stripped_spruce_log = "minecraft:stripped_spruce_log[axis=y]";
    stripped_spruce_wood = "minecraft:stripped_spruce_wood[axis=y]";
    stripped_dark_oak_wood = "minecraft:stripped_dark_oak_wood[axis=y]";
    oak_planks = "minecraft:oak_planks";
    spruce_planks = "minecraft:spruce_planks";
    birch_planks = "minecraft:birch_planks";
    bamboo_planks = "minecraft:bamboo_planks";
    dark_oak_planks = "minecraft:dark_oak_planks";
    oak_slab = "minecraft:oak_slab[type=bottom]";
    spruce_slab = "minecraft:spruce_slab[type=bottom]";
    spruce_slab_top = "minecraft:spruce_slab[type=top]";
    birch_slab = "minecraft:birch_slab[type=bottom]";
    bamboo_slab = "minecraft:bamboo_slab[type=bottom]";
    dark_oak_slab = "minecraft:dark_oak_slab[type=bottom]";
    dark_oak_slab_top = "minecraft:dark_oak_slab[type=top]";
    spruce_stairs = "minecraft:spruce_stairs[facing=north,half=bottom]";
    oak_stairs = "minecraft:oak_stairs[facing=north,half=bottom]";
    bookshelf = "minecraft:bookshelf";
    packed_mud = "minecraft:packed_mud";
    bricks = "minecraft:bricks";
    scaffolding = "minecraft:scaffolding[bottom=false,distance=0]";
    ladder = "minecraft:ladder[facing=north]";
    glass = "minecraft:glass";
    tinted_glass = "minecraft:tinted_glass";
    light_blue_glass = "minecraft:light_blue_stained_glass";
    light_gray_glass = "minecraft:light_gray_stained_glass";
    gray_glass = "minecraft:gray_stained_glass";
    blue_glass = "minecraft:blue_stained_glass";
    yellow_glass = "minecraft:yellow_stained_glass";
    white_pane_ns = "minecraft:white_stained_glass_pane[east=false,north=true,south=true,west=false]";
    light_blue_pane_ns = "minecraft:light_blue_stained_glass_pane[east=false,north=true,south=true,west=false]";
    white_concrete = "minecraft:white_concrete";
    light_gray_concrete = "minecraft:light_gray_concrete";
    gray_concrete = "minecraft:gray_concrete";
    black_concrete = "minecraft:black_concrete";
    red_concrete = "minecraft:red_concrete";
    blue_concrete = "minecraft:blue_concrete";
    yellow_concrete = "minecraft:yellow_concrete";
    green_concrete = "minecraft:green_concrete";
    orange_terracotta = "minecraft:orange_terracotta";
    red_terracotta = "minecraft:red_terracotta";
    blue_terracotta = "minecraft:blue_terracotta";
    cyan_terracotta = "minecraft:cyan_terracotta";
    brown_terracotta = "minecraft:brown_terracotta";
    purple_terracotta = "minecraft:purple_terracotta";
    green_terracotta = "minecraft:green_terracotta";
    yellow_terracotta = "minecraft:yellow_terracotta";
    light_blue_terracotta = "minecraft:light_blue_terracotta";
    white_terracotta = "minecraft:white_terracotta";
    light_gray_carpet = "minecraft:light_gray_carpet";
    gray_carpet = "minecraft:gray_carpet";
    blue_carpet = "minecraft:blue_carpet";
    red_carpet = "minecraft:red_carpet";
    yellow_carpet = "minecraft:yellow_carpet";
    cyan_carpet = "minecraft:cyan_carpet";
    brown_carpet = "minecraft:brown_carpet";
    green_carpet = "minecraft:green_carpet";
    white_carpet = "minecraft:white_carpet";
    black_carpet = "minecraft:black_carpet";
    light_blue_carpet = "minecraft:light_blue_carpet";
    potted_fern = "minecraft:potted_fern";
    potted_azalea = "minecraft:potted_azalea_bush";
    potted_bamboo = "minecraft:potted_bamboo";
    potted_spruce = "minecraft:potted_spruce_sapling";
    amethyst_cluster = "minecraft:amethyst_cluster[facing=up]";
    cake = "minecraft:cake";
    hay_block = "minecraft:hay_block[axis=y]";
    pumpkin = "minecraft:pumpkin";
    melon = "minecraft:melon";
    packed_ice = "minecraft:packed_ice";
    red_bed_foot = "minecraft:red_bed[facing=north,part=foot]";
    red_bed_head = "minecraft:red_bed[facing=north,part=head]";
    // Doors, generated open (spec §4.4), facing north.
    birch_door_lo = "minecraft:birch_door[facing=north,half=lower,hinge=left,open=true]";
    birch_door_up = "minecraft:birch_door[facing=north,half=upper,hinge=left,open=true]";
    birch_door_lo_r = "minecraft:birch_door[facing=north,half=lower,hinge=right,open=true]";
    birch_door_up_r = "minecraft:birch_door[facing=north,half=upper,hinge=right,open=true]";
    oak_door_lo = "minecraft:oak_door[facing=north,half=lower,hinge=left,open=true]";
    oak_door_up = "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true]";
    oak_door_lo_r = "minecraft:oak_door[facing=north,half=lower,hinge=right,open=true]";
    oak_door_up_r = "minecraft:oak_door[facing=north,half=upper,hinge=right,open=true]";
    spruce_door_lo = "minecraft:spruce_door[facing=north,half=lower,hinge=left,open=true]";
    spruce_door_up = "minecraft:spruce_door[facing=north,half=upper,hinge=left,open=true]";
    spruce_door_lo_r = "minecraft:spruce_door[facing=north,half=lower,hinge=right,open=true]";
    spruce_door_up_r = "minecraft:spruce_door[facing=north,half=upper,hinge=right,open=true]";
    dark_oak_door_lo = "minecraft:dark_oak_door[facing=north,half=lower,hinge=left,open=true]";
    dark_oak_door_up = "minecraft:dark_oak_door[facing=north,half=upper,hinge=left,open=true]";
    dark_oak_door_lo_r = "minecraft:dark_oak_door[facing=north,half=lower,hinge=right,open=true]";
    dark_oak_door_up_r = "minecraft:dark_oak_door[facing=north,half=upper,hinge=right,open=true]";
    iron_door_lo = "minecraft:iron_door[facing=north,half=lower,hinge=left,open=true]";
    iron_door_up = "minecraft:iron_door[facing=north,half=upper,hinge=left,open=true]";
    // House roofs (spec §4.10, with stepped gables).
    deepslate_tile_stairs = "minecraft:deepslate_tile_stairs[facing=north,half=bottom]";
    dark_prismarine_stairs = "minecraft:dark_prismarine_stairs[facing=north,half=bottom]";
    dark_oak_stairs = "minecraft:dark_oak_stairs[facing=north,half=bottom]";
    brick_stairs = "minecraft:brick_stairs[facing=north,half=bottom]";
    // GoudaTry single-block fixtures (spec §5.2 A), facing north.
    desk = "goudatry:city_desk[facing=north]";
    monitor = "goudatry:city_monitor[facing=north]";
    task_chair = "goudatry:city_task_chair[facing=north]";
    filing_cabinet = "goudatry:city_filing_cabinet[facing=north]";
    counter = "goudatry:city_counter[facing=north]";
    booth_seat = "goudatry:city_booth_seat[facing=north]";
    restaurant_table = "goudatry:city_restaurant_table[facing=north]";
    dining_chair = "goudatry:city_dining_chair[facing=north]";
    cash_register = "goudatry:city_cash_register[facing=north]";
    ceiling_light = "goudatry:city_ceiling_light[facing=north,lit=true]";
    food_pizza = "goudatry:city_food_display[facing=north,meal=pizza,moving=false]";
    food_ramen = "goudatry:city_food_display[facing=north,meal=ramen,moving=false]";
    food_tacos = "goudatry:city_food_display[facing=north,meal=tacos,moving=false]";
    food_bbq = "goudatry:city_food_display[facing=north,meal=bbq,moving=false]";
    food_bakery = "goudatry:city_food_display[facing=north,meal=bakery,moving=false]";
    food_grocery = "goudatry:city_food_display[facing=north,meal=grocery,moving=false]";
    park_bench = "goudatry:city_park_bench[facing=north]";
    drinking_fountain = "goudatry:city_park_drinking_fountain[facing=north]";
    fountain_nozzle = "goudatry:city_park_fountain_nozzle[facing=north]";
    slide_top = "goudatry:city_play_slide_top[facing=north]";
    slide_chute = "goudatry:city_play_slide_chute[facing=north]";
    slide_exit = "goudatry:city_play_slide_exit[facing=north]";
    swing_frame = "goudatry:city_play_swing_frame[facing=north]";
    swing_seat = "goudatry:city_play_swing_seat[facing=north,moving=false]";
    seesaw = "goudatry:city_play_seesaw[facing=north,moving=false]";
}

/// Block entity ids.
pub const BE_BARREL: &str = "minecraft:barrel";
pub const BE_CHEST: &str = "minecraft:chest";
pub const BE_FURNACE: &str = "minecraft:furnace";
pub const BE_SMOKER: &str = "minecraft:smoker";
pub const BE_BLAST: &str = "minecraft:blast_furnace";
pub const BE_BED: &str = "minecraft:bed";
pub const BE_STORAGE: &str = "goudatry:city_furniture_storage";
pub const BE_ANIMATION: &str = "goudatry:city_fixture_animation";

impl Keys {
    pub fn barrel(&self) -> Put {
        Put::with(self.barrel_up, BE_BARREL)
    }

    pub fn barrel_facing(&self, d: Dir) -> Put {
        Put::with(face(self.barrel, d), BE_BARREL)
    }

    pub fn furnace(&self, d: Dir) -> Put {
        Put::with(face(self.furnace, d), BE_FURNACE)
    }

    pub fn smoker(&self, d: Dir) -> Put {
        Put::with(face(self.smoker, d), BE_SMOKER)
    }

    pub fn blast_furnace(&self, d: Dir) -> Put {
        Put::with(face(self.blast_furnace, d), BE_BLAST)
    }

    /// A ceiling light (spec §4.4: every room centre).
    pub fn light(&self, d: Dir) -> Blk {
        face(self.ceiling_light, d)
    }

    /// A food display of `meal` (0 pizza .. 5 grocery), with its animation entity.
    pub fn food_display(&self, meal: usize, d: Dir) -> Put {
        let b = [self.food_pizza, self.food_ramen, self.food_tacos, self.food_bbq, self.food_bakery, self.food_grocery][meal.min(5)];
        Put::with(face(b, d), BE_ANIMATION)
    }

    /// An open door of `wood` (0 birch, 1 oak, 2 spruce, 3 dark oak, 4 iron) facing `d`.
    pub fn door(&self, wood: usize, d: Dir, upper: bool, right: bool) -> Blk {
        let b = match (wood, upper, right) {
            (0, false, false) => self.birch_door_lo,
            (0, true, false) => self.birch_door_up,
            (0, false, true) => self.birch_door_lo_r,
            (0, true, true) => self.birch_door_up_r,
            (1, false, false) => self.oak_door_lo,
            (1, true, false) => self.oak_door_up,
            (1, false, true) => self.oak_door_lo_r,
            (1, true, true) => self.oak_door_up_r,
            (2, false, false) => self.spruce_door_lo,
            (2, true, false) => self.spruce_door_up,
            (2, false, true) => self.spruce_door_lo_r,
            (2, true, true) => self.spruce_door_up_r,
            (3, false, false) => self.dark_oak_door_lo,
            (3, true, false) => self.dark_oak_door_up,
            (3, false, true) => self.dark_oak_door_lo_r,
            (3, true, true) => self.dark_oak_door_up_r,
            (_, false, _) => self.iron_door_lo,
            (_, true, _) => self.iron_door_up,
        };
        face(b, d)
    }

    /// A potted plant picked by `hash` (Java `plant`).
    pub fn plant(&self, hash: u64) -> Blk {
        [self.potted_fern, self.potted_azalea, self.potted_bamboo, self.potted_spruce][((hash >> 7) % 4) as usize]
    }

    /// The ground-floor lobby runner colour by district (spec §4.4).
    pub fn lobby_carpet(&self, d: District) -> Blk {
        match d {
            District::Skyline | District::Downtown | District::MixedUse => self.light_gray_carpet,
            District::Civic => self.blue_carpet,
            District::Residential => self.red_carpet,
            District::Industrial => self.yellow_carpet,
            District::Waterfront => self.cyan_carpet,
            District::Park => self.green_carpet,
        }
    }
}
