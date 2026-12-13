//! Fungi under the taiga crowns: the Java `EpicCanopyMushroomField` /
//! `EpicCanopyMushroomNative` and `EpicTaigaFungalPatchField` /
//! `EpicTaigaFungalPatchNative` pairs, which share one set of mushrooms.
//!
//! In taiga (Java ran them in `minecraft:taiga` only), under the crowns of the
//! [`Conifers`] family:
//!
//! - **Mushrooms:** one candidate per 4-block cell (43 in 100), kept where four
//!   or more spruce leaves hang 2 to 27 above its ground (low light, Java's
//!   skylight 11 or less); 62% brown, the rest red.
//! - **Podzol microhabitats:** round each mushroom, a podzol patch of radius 2 or
//!   3 (one in six columns past the centre ring left out), on columns that are
//!   themselves shaded by four or more leaves and within 2 blocks of the
//!   mushroom's ground. The mushroom stands on its patch's podzol, which keeps it
//!   alive in daylight.
//!
//! These add to vanilla's taiga mushrooms (`brown_mushroom_taiga`,
//! `red_mushroom_taiga`), which Java kept: no vanilla feature is stripped for
//! them. The family reads the conifers through `flora.find`, so it places
//! nothing unless `conifer` is registered too (list it after `conifer`).
//!
//! Left out: the LOD projection and the registry audits; the mushrooms' soils
//! are the taiga's own soil and riverside band (Java: grass, dirt, coarse dirt,
//! podzol or moss).


use super::super::biomes::{base_of, is_region, TAIGA};
use super::super::geography::MAX_Y;
use super::super::memo::Memo;
use super::super::noise::{mix, salt};
use super::super::World;
use super::conifer::{bound, cell_hash, column_key, soil, Conifers};
use super::{ChunkInfo, ColumnInfo, Entry, Family, Run};

const RED: &str = "minecraft:red_mushroom";
const BROWN: &str = "minecraft:brown_mushroom";
const PODZOL: &str = "minecraft:podzol";

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &[RED, BROWN, PODZOL];

pub const ENTRY: Entry = Entry { name: "taiga_fungi", blocks: BLOCKS, new: |w| Box::new(TaigaFungi::new(w)) };

/// Mushroom grid salt tag, "CANOPYMU".
const PLANTS: u64 = 0x4341_4E4F_5059_4D55;
/// Patch radius salt tag, "FUNGPTCH".
const RADII: u64 = 0x4655_4E47_5054_4348;
/// Patch gap salt tag, "FUNGIGAP".
const GAPS: u64 = 0x4655_4E47_4947_4150;
/// Java `GRID`.
const CELL: i32 = 4;
/// The largest patch radius.
const PATCH: i32 = 3;

/// Taiga on its own soil (any soil ground class).
fn owns(b: u16) -> bool {
    base_of(b) == TAIGA && soil(b)
}

/// One shaded mushroom.
#[derive(Clone, Copy, Debug)]
struct Plant {
    x: i32,
    z: i32,
    floor: i32,
    brown: bool,
    radius: i32,
}

/// The under-crown fungi family.
pub struct TaigaFungi {
    world: World,
    plants: u64,
    radii: u64,
    gaps: u64,
    cache: Memo<(i32, i32), Option<Plant>>,
}

impl TaigaFungi {
    pub fn new(world: &World) -> Self {
        Self {
            world: world.clone(),
            plants: salt(world.seed, PLANTS),
            radii: salt(world.seed, RADII),
            gaps: salt(world.seed, GAPS),
            cache: Memo::new(4096),
        }
    }

    /// The mushroom of cell (gx, gz), if any (Java `EpicCanopyMushroomField.create`).
    fn plant(&self, gx: i32, gz: i32, conifers: &Conifers) -> Option<Plant> {
        self.cache.get_or_compute((gx, gz), || {
            let h = cell_hash(self.plants, gx, gz);
            if bound(h, 10_000) >= 4300 {
                return None;
            }
            let (x, z) = (gx * CELL + bound(h >> 9, 3), gz * CELL + bound(h >> 25, 3));
            if !owns(super::biome(&self.world, x, z)) {
                return None;
            }
            let p = super::probe(&self.world, x, z);
            if p.wet || p.floor + 29 >= MAX_Y || conifers.leaf_depth(x, z, p.floor) < 4 {
                return None;
            }
            Some(Plant {
                x,
                z,
                floor: p.floor,
                brown: bound(mix(h ^ 0xAB_C144), 100) < 62,
                radius: 2 + bound(mix(self.radii ^ column_key(x, z)), 2),
            })
        })
    }
}

impl Family for TaigaFungi {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(owns)
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) || !owns(column.biome) || column.wet {
            return;
        }
        let Some(conifers) = column.flora.find::<Conifers>() else {
            return;
        };
        let mut shade: Option<bool> = None;
        let mut patch = false;
        let mut here = None;
        for gz in (z - PATCH).div_euclid(CELL)..=(z + PATCH).div_euclid(CELL) {
            for gx in (x - PATCH).div_euclid(CELL)..=(x + PATCH).div_euclid(CELL) {
                let Some(p) = self.plant(gx, gz, conifers) else {
                    continue;
                };
                if (p.x, p.z) == (x, z) {
                    here = Some(p);
                }
                if patch {
                    continue;
                }
                // Java `EpicTaigaFungalPatchField.covers`.
                let (dx, dz) = (x - p.x, z - p.z);
                let d2 = dx * dx + dz * dz;
                if d2 > p.radius * p.radius
                    || (d2 > 1 && bound(mix(self.gaps ^ column_key(x, z)), 6) == 0)
                    || (floor - p.floor).abs() > 2
                {
                    continue;
                }
                patch = *shade.get_or_insert_with(|| conifers.leaf_depth(x, z, floor) >= 4);
            }
        }
        if patch || here.is_some() {
            out.push(Run::soil(floor, floor, PODZOL));
        }
        if let Some(p) = here {
            out.push(Run::air(floor + 1, floor + 1, if p.brown { BROWN } else { RED }));
        }
    }
}
