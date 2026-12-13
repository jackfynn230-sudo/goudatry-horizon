//! The deep sea's set pieces and resources, as one landform ([`Abyss`]), on the
//! floor that `super::geology` shaped (Java `EpicDeepOceanField`,
//! `EpicAbyssalStarfield`, `EpicOceanLanternField`, `EpicTwilightSpongeField`,
//! `EpicPolarRockField` and `oceanresources/OceanResource*`).
//!
//! Every piece is planned on the geography's own column (its sea floor already
//! reshaped by the geology) and memoised per site cell; a column first rolls
//! each nearby cell's hash, so a cell without a site costs one hash.
//!
//! **Black-smoker forests and monolith groups** (`vents`, one candidate per
//! 2,048-block cell, 600 to 1,447 blocks into it). 38 cells in 100 roll a
//! site; it needs sea 400 to 1,060 deep at temperature 0.48 or more, off the
//! atoll platforms. 25 in 100 are chimney forests, where hydrothermal activity
//! passes 0.02 or a rift 0.12: 26 to 43 chimneys in three rows along the rift's
//! strike, about 44 blocks apart and 68 across, each on sea at least 360 deep.
//! The first is 135 to 150 tall with a radius of 16 to 22, the rest 50 to
//! 140 tall with 6 to 13, every ninth a broken stump 22 to 45 tall, all at least 35
//! under the sea. A forest needs 16 chimneys. Chimneys are fluted, tapering,
//! leaning tubes with a bore and a notched rim, banded basalt and blackstone
//! with calcite flutes and orange-terracotta rust, over a magma block sealed
//! under the centre. One in four (and every big one, radius 16 and 135 tall)
//! fuses a second lobe 74% as tall; stumps under 48 tall are broken, cut away
//! on one side, with three rubble lobes of tuff and basalt. Every eleventh
//! chimney glows: sea-lantern windows 8 and 9 under its mouth. Each stands in a
//! mineral apron (2.4 radii + 8 out, up to 5 high) of blackstone, calcite rays
//! and terracotta rings. The other 13 in 100 are monolith groups where a quiet
//! basin passes 0.30: 3 to 7 leaning slabs 140 to 280 tall, 10 to 21 in
//! half-length and 43% as thick, in deepslate with tuff and calcite bands. Abyssal nodules: one
//! 32-block cell in eleven holds a blackstone lump of radius 1 to 3 and 1 to 4 tall
//! on quiet basin floors 350 to 760 deep.
//!
//! **Abyssal starfields** (`starfield`, 1,024-block cells, 38 in 100 roll):
//! four to six knots spiralling out 108 to 180 blocks from a centre on quiet
//! silt 400 to 790 deep (0.48 or warmer, off rifts and vents), each of four
//! rosettes 9 to 14 blocks out: five-lobed blackstone-rooted calcite mounds of
//! radius 3 to 5 and 2 to 5 tall with a pearlescent froglight heart, clear of every
//! vent. A field needs 12 rosettes; one in four adds a 12 to 20 tall calcite
//! spire capped with a sea lantern.
//!
//! **Lantern gardens** (`lanterns`, 64-block cells, 64 in 100 roll, where a
//! 560-block patch field passes 0.25): on sea 110 to 540 deep at 0.40 or
//! warmer, a dark prismarine stalk (calcite every 13th layer) 26 to 56 tall
//! forks at 55% into three or four branches ending in pods: dark prismarine
//! ellipsoids on a calcite base, of radius 3 or 4 and 8 or 12 tall, with froglight
//! windows (pearlescent, or verdant where a 1,900-block field is under 0.18).
//!
//! **Twilight sponge gardens** (`sponges`, 48-block cells, 76 in 100 roll,
//! where a 680-block patch field passes -0.08): on sea 120 to 400 deep at 0.40
//! to 0.82, wet-sponge growths 30 to 70 tall (ending 8 under the sea at most),
//! of radius 8 to 17, leaning by a 2,200-block field: hollow flaring tubes (three in
//! five), stalked fans with two oscules and forked tubes. One in three glows
//! with exposed sea-lantern spots on two rings.
//!
//! **Polar rock gardens** (`polar`): seven rib candidates 55 to 134 blocks
//! round every giant iceberg big enough for an ice vault, on Colossal Arctic
//! sea 180 deep or more, 18 to 52 tall (15 at least, ending 30 under the keel)
//! with a radius of 9 to 21: leaning elliptic ribs of tuff and deepslate with calcite
//! seams. The icebergs come from the arctic module through [`polar::Icebergs`].
//!
//! **Ocean resources** (`resources`, see there): nodule fields, buried and
//! seam ore pockets with clue patches, vent pockets beside black smokers and
//! riftstone lodes.
//!
//! **Hooks.** `solids`: the chimney and monolith bodies, the lantern plants and
//! the polar ribs, so far terrain sees them; `details` then writes their exact
//! blocks over the same cells. `details` alone: chimney aprons and rubble,
//! nodules, rosettes, sponges and every resource. No `voids`. Details run in
//! the Java order: vents, polar ribs, lanterns, sponges, starfields, then the
//! resources, which keep out of every chimney's core box.
//!
//! Left out: the chimney mouths' smoke (Java `EpicOceanAtmosphere`, a client
//! effect for the 3-D effect channel), the locator targets (Java `find`), the
//! expedition wrecks with their loot chests and survey books
//! (`OceanResourceField.wreck`, `OceanExpeditionCharts`), and the ore kinds'
//! config switches (`EpicOreSources`).


mod fields;
mod lanterns;
pub mod polar;
mod resources;
mod sponges;
mod starfield;
mod vents;

use super::super::geography::{Geography, SEA_LEVEL};
use super::super::landforms::{Band, Features};
use super::super::noise::mix;

use fields::Sea;

pub(crate) const PHI: u64 = 0x9E37_79B9_7F4A_7C15;
pub(crate) const MUL: u64 = 0xC2B2_AE3D_27D4_EB4F;

const MAGMA: &str = "minecraft:magma_block";
const SEA_LANTERN: &str = "minecraft:sea_lantern";
const CALCITE: &str = "minecraft:calcite";
const TERRACOTTA: &str = "minecraft:orange_terracotta";
const BLACKSTONE: &str = "minecraft:blackstone";
const BASALT: &str = "minecraft:basalt";
const TUFF: &str = "minecraft:tuff";
const DEEPSLATE: &str = "minecraft:deepslate";
const PEARLESCENT: &str = "minecraft:pearlescent_froglight";
const VERDANT: &str = "minecraft:verdant_froglight";
const DARK_PRISMARINE: &str = "minecraft:dark_prismarine";
const WET_SPONGE: &str = "minecraft:wet_sponge";
const CLAY: &str = "minecraft:clay";
const GRAVEL: &str = "minecraft:gravel";
const NODULES: &str = "goudatry:abyssal_mineral_nodules[waterlogged=true]";
const RIFTSTONE: &str = "goudatry:abyssal_riftstone";

/// Every block the abyss's `details` may name.
pub const DECOR_BLOCKS: &[&str] = &[
    MAGMA,
    SEA_LANTERN,
    CALCITE,
    TERRACOTTA,
    BLACKSTONE,
    BASALT,
    TUFF,
    DEEPSLATE,
    PEARLESCENT,
    VERDANT,
    DARK_PRISMARINE,
    WET_SPONGE,
    CLAY,
    GRAVEL,
    NODULES,
    RIFTSTONE,
    "minecraft:coal_ore",
    "minecraft:deepslate_coal_ore",
    "minecraft:iron_ore",
    "minecraft:deepslate_iron_ore",
    "minecraft:copper_ore",
    "minecraft:deepslate_copper_ore",
    "minecraft:gold_ore",
    "minecraft:deepslate_gold_ore",
    "minecraft:redstone_ore",
    "minecraft:deepslate_redstone_ore",
    "minecraft:lapis_ore",
    "minecraft:deepslate_lapis_ore",
    "minecraft:diamond_ore",
    "minecraft:deepslate_diamond_ore",
];

/// Java `EpicDrownedCathedrals.mix(seed ^ tag ^ mix(gx * PHI) ^ mix(gz * MUL))`:
/// the hash of one site cell.
pub(crate) fn cell_hash(seed: u64, tag: u64, gx: i32, gz: i32) -> u64 {
    mix(seed
        ^ tag
        ^ mix((gx as i64 as u64).wrapping_mul(PHI))
        ^ mix((gz as i64 as u64).wrapping_mul(MUL)))
}

/// Java `Math.round`.
pub(crate) fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// The runs of equal blocks `f(y)` gives for `y` in `from..=to`.
pub(crate) fn scan(from: i32, to: i32, mut f: impl FnMut(i32) -> Option<&'static str>, out: &mut Vec<Band>) {
    let mut run: Option<(i32, &'static str)> = None;
    for y in from..=to {
        let block = f(y);
        if let (Some((_, prior)), Some(b)) = (run, block) {
            if prior == b {
                continue;
            }
        }
        if let Some((start, prior)) = run {
            out.push(Band { from: start, to: y - 1, block: prior });
        }
        run = block.map(|b| (y, b));
    }
    if let Some((start, prior)) = run {
        out.push(Band { from: start, to, block: prior });
    }
}

/// The deep sea's set pieces and resources.
pub struct Abyss {
    sea: Sea,
    vents: vents::Vents,
    stars: starfield::Starfield,
    lanterns: lanterns::Lanterns,
    sponges: sponges::Sponges,
    polar: polar::Polar,
    resources: resources::Resources,
}

impl Abyss {
    pub fn new(seed: u64, host: Geography) -> Self {
        let sea = Sea::new(seed, host);
        Self {
            sea,
            vents: vents::Vents::new(sea),
            stars: starfield::Starfield::new(sea),
            lanterns: lanterns::Lanterns::new(sea),
            sponges: sponges::Sponges::new(sea),
            polar: polar::Polar::new(sea),
            resources: resources::Resources::new(sea),
        }
    }

    /// The giant icebergs the polar rock gardens grow round (none until set).
    pub fn with_icebergs(mut self, source: Box<dyn polar::Icebergs>) -> Self {
        self.polar.set_source(source);
        self
    }
}

impl Features for Abyss {
    /// Asked of every column in the world, so land costs one continental
    /// test: every solid piece stands on sea at least 110 deep, well inside
    /// the coast.
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        if !self.sea.ocean(x, z) {
            return;
        }
        let mut stacks = Vec::new();
        self.vents.near(x, z, x, z, false, &mut stacks);
        vents::solids(&stacks, x, z, out);
        let mut plants = Vec::new();
        self.lanterns.near(x, z, &mut plants);
        lanterns::solids(&plants, x, z, out);
        let mut ribs = Vec::new();
        self.polar.near(x, z, &mut ribs);
        polar::solids(&ribs, x, z, out);
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        if !self.sea.ocean(x, z) {
            return;
        }
        // The deep pieces (nodules, rosettes, resources) need 300 blocks of water.
        let abyssal = SEA_LEVEL - 1 - floor >= 300;
        let start = out.len();

        let mut stacks = Vec::new();
        self.vents.near(x, z, x, z, abyssal, &mut stacks);
        vents::column(&stacks, x, z, floor, out);
        let aprons = out.len();

        let mut ribs = Vec::new();
        self.polar.near(x, z, &mut ribs);
        polar::column(&ribs, x, z, floor, out);

        let mut plants = Vec::new();
        self.lanterns.near(x, z, &mut plants);
        lanterns::column(&plants, x, z, floor, out);

        let mut sponges = Vec::new();
        self.sponges.near(x, z, &mut sponges);
        sponges::column(&sponges, x, z, floor, out);

        if !abyssal {
            return;
        }
        let mut stars = Vec::new();
        self.stars.near(&self.vents, x, z, &mut stars);
        starfield::column(&stars, x, z, floor, out);

        let mut found = Vec::new();
        self.resources.column(&self.vents, &stacks, x, z, floor, &out[start..], &out[start..aprons], &mut found);
        out.extend(found);
    }
}
