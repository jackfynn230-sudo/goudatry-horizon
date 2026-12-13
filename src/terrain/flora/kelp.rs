//! Kelp columns in the sea: Java `EpicKelpField` / `EpicKelpNative`.
//!
//! **Sites.** One candidate column per 4x4 cell (in its first 3x3 columns),
//! salt "R2WCKELP". Kelp grows where vanilla's `kelp_cold` (ocean, deep ocean,
//! cold and deep cold ocean) and `kelp_warm` (lukewarm and deep lukewarm ocean)
//! did, on the open sea floor under at least 3 blocks of water. A candidate
//! grows in 74% of cold-role cells and 49% of warm ones.
//!
//! **Kelp forests.** Where the sea is 18 to 125 deep at temperature 0.40 to
//! 0.78, inside a 900-block forest field (over -0.12) and off its 150-block
//! lanes (|field| over 0.07), 93% of candidates grow, as giant kelp 30 to 60
//! tall. Elsewhere a stalk is 2 to 11 tall.
//!
//! **Depth.** Past 80 blocks of water the odds fall linearly to nothing at 128,
//! so abyssal floors stay bare. A stalk always ends a block under the surface.
//!
//! **Blocks.** `kelp_plant` with a `kelp` head of age 20 to 23, the whole stalk
//! or nothing, into water sources only.


use super::super::biomes::is_region;
use super::super::geography::MAX_Y;
use super::super::noise::{field, mix, salt};
use super::super::World;
use super::cover::{bound, Roles, Scatter};
use super::sea::lake_depth;
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const PLANT: &str = "minecraft:kelp_plant";
/// The head by `age - 20`.
const HEADS: [&str; 4] =
    ["minecraft:kelp[age=20]", "minecraft:kelp[age=21]", "minecraft:kelp[age=22]", "minecraft:kelp[age=23]"];

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[PLANT, HEADS[0], HEADS[1], HEADS[2], HEADS[3]];

pub const ENTRY: Entry = Entry { name: "kelp", blocks: BLOCKS, new: |w| Box::new(Kelp::new(w)) };

/// Vanilla's `kelp_cold` and `kelp_warm` biomes (`tools/gen_terrain_data.py --strips`).
const ROLES: &[&[&str]] = &[&["cold_ocean", "deep_cold_ocean", "deep_ocean", "ocean"], &["deep_lukewarm_ocean", "lukewarm_ocean"]];
const COLD: u32 = 0;

/// Java's kelp grid: 4-block cells, candidates in the first 3x3, salt "R2WCKELP".
const GRID: Scatter = Scatter { salt: 0x5232_5743_4B45_4C50, cell: 4, jitter: 3, shift_x: 9, shift_z: 23 };

const FOREST: u64 = 0x4B45_4C50_464F_5245; // "KELPFORE"
const LANE: u64 = 0x4B45_4C50_4C41_4E45; // "KELPLANE"

pub struct Kelp {
    world: World,
    roles: Roles,
    forest: u64,
    lane: u64,
}

impl Kelp {
    pub fn new(world: &World) -> Self {
        Self {
            world: world.clone(),
            roles: Roles::new(ROLES),
            forest: salt(world.seed, FOREST),
            lane: salt(world.seed, LANE),
        }
    }

    /// Java `EpicDrownedCathedrals.kelpHabitat`: a giant kelp forest.
    fn forest(&self, x: i32, z: i32, column: &ColumnInfo) -> bool {
        let lake = lake_depth(column.sample);
        if !(18.0..=125.0).contains(&lake) {
            return false;
        }
        let (xf, zf) = (x as f64, z as f64);
        let t = self.world.climate.temperature(xf, zf);
        (0.40..=0.78).contains(&t)
            && field(self.forest, xf, zf, 900.0) > -0.12
            && field(self.lane, xf, zf, 150.0).abs() > 0.07
    }
}

impl Family for Kelp {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.roles.any(chunk)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !column.wet || !column.sample.ocean() {
            return;
        }
        let roles = self.roles.of(column.biome);
        if roles == 0 {
            return;
        }
        let Some(h) = GRID.at(self.world.seed, x, z) else { return };
        let depth = column.water_depth();
        if depth < 3 || floor + 15 >= MAX_Y {
            return;
        }
        let giant = self.forest(x, z, column);
        let mut chance = if giant {
            9300
        } else if roles & (1 << COLD) != 0 {
            7400
        } else {
            4900
        };
        if depth > 80 {
            chance = chance * (128 - depth).max(0) / 48;
        }
        if bound(h, 10_000) as i32 >= chance {
            return;
        }
        let grown = if giant { 30 + bound(mix(h ^ 0x6A_F318), 31) } else { 2 + bound(mix(h ^ 0x6A_F318), 10) };
        let height = (grown as i32).min(depth - 1);
        if height < 2 {
            return;
        }
        let head = HEADS[bound(mix(h ^ 0x2_2AD4), 4) as usize];
        out.push(Run::water(floor + 1, floor + height, PLANT).capped(head).whole());
    }
}
