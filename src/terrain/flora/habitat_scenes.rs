//! Habitat scenes: occasional small scenes on fertile ground in the Shattered
//! Highlands, Karst Cenotes (and their cenote gardens) and Fungal Chasms:
//! young pines and broadleaves, boulders, fallen logs and rooted stumps (Java
//! `EpicHabitatScenes` / `EpicHabitatScenesNative`, revision
//! `habitat_small_scenes_186_1`).
//!
//! These are the one family that places on region columns: the scenes were
//! always part of those regions' ecology, on top of the regions' own
//! decoration (`landforms::*::details`), which they never overlap.
//!
//! - **One chance per chunk,** at a spot 5-10 blocks into it, kept 15 times in
//!   100 in the highlands, 12 on the open karst, 25 in the cenote gardens and
//!   20 in the chasms. The whole scene stays inside its chunk, within 12 blocks
//!   over its ground, at most 192 blocks.
//! - **Kinds (of 100):** highlands 45 boulders, 25 fallen logs, 20 young pines,
//!   10 rooted stumps; karst 45 boulders, 30 young pines, 15 fallen logs, 10
//!   stumps; cenote gardens 35 young broadleaves, 25 stumps, 25 fallen logs, 15
//!   boulders; chasms 55 fallen logs, 30 stumps, 15 boulders.
//! - **Shapes:** a young pine is the conifer cone (6-9 tall, crown 4-6); a
//!   young broadleaf is the woodland oak's trunk and crown (7-8 tall) in azalea
//!   leaves, one leaf column in seven flowering; a fallen log is 3-6 spruce (oak
//!   in the gardens and chasms) logs, sometimes with a broken upright end; a
//!   stump is 2-4 logs with 2-4 root arms 1-3 long (mangrove roots in the
//!   gardens and chasms); a boulder is a forest rock's three lobes lifted onto
//!   the ground, in calcite, stone and mossy cobblestone on the karst, tuff
//!   and mossy cobblestone in the chasms, stone, andesite and mossy cobblestone
//!   in the highlands.
//! - **Ground:** every column a scene covers is fertile region ground (the
//!   highlands' soil, the karst's moss, the chasms' moss or mycelium), dry,
//!   within 2 blocks of the scene's ground (low props on a level bench), and
//!   clear of the region's own decoration, of the highlands' gentle slopes
//!   (under 0.55, cut under 100), rock bridges and caverns, of the karst's
//!   steep ground and collapse bowls (at least 5 over a pool, outside 1.2
//!   radii of a cenote on the open karst, inside 0.8-1.1 in the gardens), and of
//!   the chasms' walls and deepest channel (cut 40-172, slope under 0.6).
//!   At least one wood or stone block stands on the ground.
//! - **Placement:** every block goes into air only.
//!
//! Left out: Java's cave-route veto (`EpicCavePlan`, not ported) and its
//! structure-box guard (the decoration engine has no structure boxes to
//! read). Java placed a scene all or nothing after reading every block; the
//! runs here place each block into air independently.


use std::collections::HashMap;
use std::sync::Arc;

use super::super::biomes::region_biome;
use super::super::fmath::Portable;
use super::super::geography::{MAX_Y, MIN_Y};
use super::super::landforms::fungal::{self, FungalChasms};
use super::super::landforms::karst::{self, KarstCenotes};
use super::super::landforms::shattered::{self, ShatteredHighlands};
use super::super::landforms::{Band, Material, Region};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::World;
use super::broadleaf::{
    bound, cell_hash, dry, join, leaf, lmul, Axis, Part, AZALEA_LEAVES, FLOWERING_AZALEA_LEAVES, OAK_LOG, SPRUCE_LEAVES,
    SPRUCE_LOG,
};
use super::forest_rock::rocks;
use super::sites::Probe;
use super::woodland::Tree as Broadleaf;
use super::{probe, ChunkInfo, ColumnInfo, Entry, Family, Run};

const MANGROVE_ROOTS: &str = "minecraft:mangrove_roots";
const STONE: &str = "minecraft:stone";
const ANDESITE: &str = "minecraft:andesite";
const CALCITE: &str = "minecraft:calcite";
const TUFF: &str = "minecraft:tuff";
const MOSSY_COBBLESTONE: &str = "minecraft:mossy_cobblestone";

const ALL: [&str; 30] = join(&[
    &OAK_LOG,
    &SPRUCE_LOG,
    &SPRUCE_LEAVES,
    &AZALEA_LEAVES,
    &FLOWERING_AZALEA_LEAVES,
    &[MANGROVE_ROOTS, STONE, ANDESITE, CALCITE, TUFF, MOSSY_COBBLESTONE],
]);

/// Every block the family's runs name.
pub const BLOCKS: &[&str] = &ALL;

pub const ENTRY: Entry = Entry { name: "habitat_scenes", blocks: BLOCKS, new: |w| Box::new(HabitatScenes::new(w)) };

/// Most blocks in one scene.
const MAX_BLOCKS: usize = 192;
/// Highest block over the scene's ground.
const MAX_HEIGHT: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Habitat {
    Shattered,
    Karst,
    Cenote,
    Fungal,
}

impl Habitat {
    /// Scenes per 100 chunks.
    fn chance(self) -> i32 {
        match self {
            Habitat::Shattered => 15,
            Habitat::Karst => 12,
            Habitat::Cenote => 25,
            Habitat::Fungal => 20,
        }
    }

    /// Spruce on the highlands and open karst, oak in the gardens and chasms.
    fn log(self) -> &'static [&'static str; 3] {
        if matches!(self, Habitat::Shattered | Habitat::Karst) { &SPRUCE_LOG } else { &OAK_LOG }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    YoungPine,
    YoungBroadleaf,
    Boulder,
    FallenLog,
    RootedStump,
}

fn kind(habitat: Habitat, pick: i32) -> Kind {
    match habitat {
        Habitat::Shattered => match pick {
            0..45 => Kind::Boulder,
            45..70 => Kind::FallenLog,
            70..90 => Kind::YoungPine,
            _ => Kind::RootedStump,
        },
        Habitat::Karst => match pick {
            0..45 => Kind::Boulder,
            45..75 => Kind::YoungPine,
            75..90 => Kind::FallenLog,
            _ => Kind::RootedStump,
        },
        Habitat::Cenote => match pick {
            0..35 => Kind::YoungBroadleaf,
            35..60 => Kind::RootedStump,
            60..85 => Kind::FallenLog,
            _ => Kind::Boulder,
        },
        Habitat::Fungal => match pick {
            0..55 => Kind::FallenLog,
            55..85 => Kind::RootedStump,
            _ => Kind::Boulder,
        },
    }
}

/// A finished scene: its blocks, sorted by x, z, y.
struct Scene {
    voxels: Vec<(i32, i32, i32, &'static str)>,
}

/// A region's biome index for one of its materials.
fn material(region: Region, materials: &[&str], name: &str) -> u16 {
    let index = materials.iter().position(|m| *m == name).unwrap_or(0) as u8;
    region_biome(Material { region, index })
}

pub struct HabitatScenes {
    world: World,
    shattered: ShatteredHighlands,
    karst: KarstCenotes,
    fungal: FungalChasms,
    /// The region biomes, by material.
    shattered_all: [u16; 3],
    shattered_soil: u16,
    karst_all: [u16; 3],
    karst_moss: u16,
    fungal_all: [u16; 3],
    fungal_soil: [u16; 2],
    scenes: Memo<(i32, i32), Option<Arc<Scene>>>,
}

/// One surveyed column.
#[derive(Clone, Copy)]
struct Col {
    probe: Probe,
    /// Fertile region ground of the scene's habitat, clear of the region's shapes.
    ground: bool,
}

impl HabitatScenes {
    pub fn new(world: &World) -> Self {
        let sh = |m| material(Region::ShatteredHighlands, shattered::MATERIALS, m);
        let ka = |m| material(Region::KarstCenotes, karst::MATERIALS, m);
        let fu = |m| material(Region::FungalChasms, fungal::MATERIALS, m);
        Self {
            world: world.clone(),
            shattered: ShatteredHighlands::new(world.seed, world.geography),
            karst: KarstCenotes::new(world.seed, world.geography),
            fungal: FungalChasms::new(world.seed, world.geography),
            shattered_all: [sh("rock"), sh("soil"), sh("scree")],
            shattered_soil: sh("soil"),
            karst_all: [ka("rock"), ka("moss"), ka("silt")],
            karst_moss: ka("moss"),
            fungal_all: [fu("moss"), fu("mycelium"), fu("rock")],
            fungal_soil: [fu("moss"), fu("mycelium")],
            scenes: Memo::new(1024),
        }
    }

    fn region_biome(&self, b: u16) -> bool {
        self.shattered_all.contains(&b) || self.karst_all.contains(&b) || self.fungal_all.contains(&b)
    }

    /// The column's habitat (Java `habitat(biome)`): the karst's cenote gardens
    /// are its columns within 1.1 radii of a cenote.
    fn habitat(&self, biome: u16, x: i32, z: i32) -> Option<Habitat> {
        if self.shattered_all.contains(&biome) {
            Some(Habitat::Shattered)
        } else if self.karst_all.contains(&biome) {
            let garden = self.karst.nearest_cenote(x, z).is_some_and(|c| {
                ((x - c.x) as f64).phypot((z - c.z) as f64) < c.radius as f64 * 1.1
            });
            Some(if garden { Habitat::Cenote } else { Habitat::Karst })
        } else if self.fungal_all.contains(&biome) {
            Some(Habitat::Fungal)
        } else {
            None
        }
    }

    /// The region's own decoration bands over (x, z).
    fn bands(&self, x: i32, z: i32, floor: i32) -> Vec<Band> {
        let mut out = Vec::new();
        self.world.landforms.details(x, z, floor, &mut out);
        out
    }

    /// Java `ground(habitat, x, z, column)`: fertile, dry, clear of the
    /// region's routes, shapes and decoration.
    fn ground(&self, habitat: Habitat, x: i32, z: i32, p: &Probe) -> bool {
        if self.habitat(p.biome, x, z) != Some(habitat) || !dry(p) || p.floor <= MIN_Y + 3 || p.floor + MAX_HEIGHT >= MAX_Y {
            return false;
        }
        match habitat {
            Habitat::Shattered => {
                if p.biome != self.shattered_soil || !self.shattered.owns(x, z) {
                    return false;
                }
                let Some(prof) = self.shattered.profile(x, z) else { return false };
                if prof.slope >= 0.55 || prof.cut >= 100.0 {
                    return false;
                }
                let layout = self.shattered.features(&prof.region);
                for b in &layout.bridges {
                    let (dx, dz) = ((x - b.x) as f64, (z - b.z) as f64);
                    let (co, si) = (b.angle.pcos(), b.angle.psin());
                    let along = dx * co + dz * si;
                    let across = -dx * si + dz * co;
                    if along.abs() <= (b.half_span + 8) as f64 && across.abs() <= (b.width + 4) as f64 {
                        return false;
                    }
                }
                for c in &layout.caverns {
                    if (x - c.x).abs() <= c.radius + 8 && (z - c.z).abs() <= c.radius + 8 && p.floor <= c.y + c.ry + 8 {
                        return false;
                    }
                }
            }
            Habitat::Karst | Habitat::Cenote => {
                // Never exposed limestone or a clay bowl.
                if p.biome != self.karst_moss || !self.karst.owns(x, z) {
                    return false;
                }
                let Some(prof) = self.karst.profile(x, z) else { return false };
                if prof.slope >= 0.65 || prof.collapse >= 20.0 {
                    return false;
                }
                match self.karst.nearest_cenote(x, z) {
                    Some(c) => {
                        let d = ((x - c.x) as f64).phypot((z - c.z) as f64) / c.radius as f64;
                        if p.floor < c.water_y + 5
                            || (habitat == Habitat::Cenote && d < 0.80)
                            || (habitat == Habitat::Karst && d < 1.20)
                        {
                            return false;
                        }
                    }
                    None if habitat == Habitat::Cenote => return false,
                    None => {}
                }
            }
            Habitat::Fungal => {
                // Fertile side shelves, never the deepest channel or the walls.
                if !self.fungal_soil.contains(&p.biome) || !self.fungal.owns(x, z) {
                    return false;
                }
                let Some(prof) = self.fungal.profile(x, z) else { return false };
                if prof.slope >= 0.60 || prof.cut < 40.0 || prof.cut > 172.0 {
                    return false;
                }
            }
        }
        !self.bands(x, z, p.floor).iter().any(|b| b.from <= p.floor && p.floor <= b.to)
    }

    fn scene(&self, cx: i32, cz: i32) -> Option<Arc<Scene>> {
        self.scenes.get_or_compute((cx, cz), || self.create(cx, cz).map(Arc::new))
    }

    /// Java `create`: one opportunity per chunk, no retries after a veto.
    fn create(&self, cx: i32, cz: i32) -> Option<Scene> {
        let (bx, bz) = (cx.wrapping_mul(16), cz.wrapping_mul(16));
        let h = cell_hash(self.world.seed, 0x534D_414C_4C53_434E, cx, cz); // "SMALLSCN"
        let (mut x, mut z) = (bx + 5 + bound(mix(h ^ 11), 6), bz + 5 + bound(mix(h ^ 23), 6));
        let mut anchor = probe(&self.world, x, z);
        let habitat = self.habitat(anchor.biome, x, z)?;
        if bound(h, 100) >= habitat.chance() || !self.ground(habitat, x, z, &anchor) {
            return None;
        }
        let kind = kind(habitat, bound(mix(h ^ 37), 100));
        let mut shape: Vec<(i32, i32, i32, &'static str)> = Vec::new();
        let add = |shape: &mut Vec<(i32, i32, i32, &'static str)>, x: i32, y: i32, z: i32, block: &'static str| {
            if !shape.iter().any(|v| (v.0, v.1, v.2) == (x, y, z)) {
                shape.push((x, y, z, block));
            }
        };
        let mut floor = anchor.floor;
        match kind {
            Kind::Boulder => {
                let fertile = |p: &Probe| {
                    dry(p) && (p.biome == self.shattered_soil || p.biome == self.karst_moss || self.fungal_soil.contains(&p.biome))
                };
                let candidates = rocks(&self.world, cx, cz, fertile);
                if candidates.is_empty() {
                    return None;
                }
                let rock = &candidates[bound(mix(h ^ 53), candidates.len() as u64) as usize];
                (x, z) = (rock.x, rock.z);
                anchor = probe(&self.world, x, z);
                floor = anchor.floor;
                if !self.ground(habitat, x, z, &anchor) || rock.voxels.is_empty() {
                    return None;
                }
                // The whole lobe grammar, lifted onto the ground.
                let lowest = rock.voxels.iter().map(|v| v.1).min()?;
                let lift = floor + 1 - lowest;
                for &(vx, vy, vz) in &rock.voxels {
                    let grain = mix(h ^ lmul(vx, 73_856_093) ^ lmul(vz, 19_349_663) ^ lmul(vy, 83_492_791));
                    let choice = bound(grain, 100);
                    let block = match habitat {
                        Habitat::Karst | Habitat::Cenote => match choice {
                            0..58 => CALCITE,
                            58..78 => STONE,
                            _ => MOSSY_COBBLESTONE,
                        },
                        Habitat::Fungal => {
                            if choice < 65 {
                                TUFF
                            } else {
                                MOSSY_COBBLESTONE
                            }
                        }
                        Habitat::Shattered => match choice {
                            0..50 => STONE,
                            50..80 => ANDESITE,
                            _ => MOSSY_COBBLESTONE,
                        },
                    };
                    add(&mut shape, vx, vy + lift, vz, block);
                }
            }
            Kind::YoungPine => {
                // The conifer family's cone (Java `EpicConiferField.bands`).
                let height = 6 + bound(mix(h ^ 71), 4);
                let crown = (height - 2).min(4 + bound(mix(h ^ 89), 3));
                let top = floor + height;
                for xx in x - 4..=x + 4 {
                    for zz in z - 4..=z + 4 {
                        let r = (xx - x).abs() + (zz - z).abs();
                        if r > 4 {
                            continue;
                        }
                        if r == 0 {
                            for y in floor + 1..top {
                                add(&mut shape, xx, y, zz, SPRUCE_LOG[Axis::Y as usize]);
                            }
                            add(&mut shape, xx, top, zz, leaf(&SPRUCE_LEAVES, 1));
                            add(&mut shape, xx, top + 1, zz, leaf(&SPRUCE_LEAVES, 2));
                            continue;
                        }
                        for y in top - crown..=top {
                            let mut radius = 4.min(0.max((top - y + 1) / 2));
                            if (top - y) & 3 == 0 && radius > 1 {
                                radius -= 1;
                            }
                            if r <= radius {
                                add(&mut shape, xx, y, zz, leaf(&SPRUCE_LEAVES, r.min(6)));
                            }
                        }
                    }
                }
            }
            Kind::YoungBroadleaf => {
                let tree = Broadleaf {
                    x,
                    z,
                    floor,
                    height: 7 + bound(mix(h ^ 71), 2),
                    birch: false,
                    fallen: false,
                    along_x: false,
                    length: 0,
                    nest: false,
                    hash: h,
                };
                let mut parts = Vec::new();
                for xx in x - 4..=x + 4 {
                    for zz in z - 4..=z + 4 {
                        parts.clear();
                        // Trunk and crown only (no nest, litter or extras); the
                        // trunk starts at the tree's own floor, so `ground` is unused.
                        tree.parts(xx, zz, floor, false, &mut parts);
                        let flowering = bound(mix(h ^ lmul(xx, 3329) ^ lmul(zz, 7927)), 7) == 0;
                        for &(from, to, part) in &parts {
                            let block = match part {
                                Part::Log(a) => OAK_LOG[a as usize],
                                Part::Leaves(d) => {
                                    leaf(if flowering { &FLOWERING_AZALEA_LEAVES } else { &AZALEA_LEAVES }, d)
                                }
                                _ => continue,
                            };
                            for y in from..=to {
                                add(&mut shape, xx, y, zz, block);
                            }
                        }
                    }
                }
            }
            Kind::FallenLog => {
                let length = 3 + bound(mix(h ^ 71), 4);
                let along_x = h & 1 == 0;
                let direction = if h & 2 == 0 { 1 } else { -1 };
                let log = habitat.log();
                let block = log[if along_x { Axis::X } else { Axis::Z } as usize];
                for i in 0..length {
                    let (xx, zz) = if along_x { (x + i * direction, z) } else { (x, z + i * direction) };
                    add(&mut shape, xx, floor + 1, zz, block);
                }
                // A short broken end gives the log a second silhouette.
                if bound(mix(h ^ 89), 3) == 0 {
                    add(&mut shape, x, floor + 2, z, log[Axis::Y as usize]);
                }
            }
            Kind::RootedStump => {
                let log = habitat.log();
                let height = 2 + bound(mix(h ^ 71), 3);
                for y in 1..=height {
                    add(&mut shape, x, floor + y, z, log[Axis::Y as usize]);
                }
                let arms = 2 + bound(mix(h ^ 89), 3);
                let rotation = bound(mix(h ^ 101), 4);
                let roots = matches!(habitat, Habitat::Cenote | Habitat::Fungal);
                for arm in 0..arms {
                    let (dx, dz) = match (rotation + arm) & 3 {
                        0 => (1, 0),
                        1 => (0, 1),
                        2 => (-1, 0),
                        _ => (0, -1),
                    };
                    let length = 1 + bound(mix(h ^ lmul(arm, 10_993) ^ 113), 3);
                    for step in 1..=length {
                        let block = if roots {
                            MANGROVE_ROOTS
                        } else {
                            log[if dx != 0 { Axis::X } else { Axis::Z } as usize]
                        };
                        add(&mut shape, x + dx * step, floor + 1, z + dz * step, block);
                    }
                }
            }
        }
        if shape.is_empty() || shape.len() > MAX_BLOCKS {
            return None;
        }
        let tree = matches!(kind, Kind::YoungPine | Kind::YoungBroadleaf);
        let mut columns: HashMap<(i32, i32), Col> = HashMap::new();
        let mut grounded = false;
        for &(vx, vy, vz, block) in &shape {
            if vx < bx || vx >= bx + 16 || vz < bz || vz >= bz + 16 || vy > floor + MAX_HEIGHT || vy >= MAX_Y {
                return None;
            }
            let c = *columns.entry((vx, vz)).or_insert_with(|| {
                let p = probe(&self.world, vx, vz);
                Col { probe: p, ground: self.ground(habitat, vx, vz, &p) }
            });
            let cf = c.probe.floor;
            if !c.ground || (cf - floor).abs() > 2 || vy <= cf {
                return None;
            }
            // Low props follow a level bench: no floating logs or root arms.
            if !tree && cf != floor {
                return None;
            }
            if vy == cf + 1 && !block.contains("_leaves") {
                grounded = true;
            }
            if self.bands(vx, vz, cf).iter().any(|b| b.from <= vy && vy <= b.to) {
                return None;
            }
        }
        if !grounded {
            return None;
        }
        shape.sort_unstable_by_key(|v| (v.0, v.2, v.1));
        Some(Scene { voxels: shape })
    }
}

impl Family for HabitatScenes {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        chunk.any_biome(|b| self.region_biome(b)) && self.scene(chunk.min_x >> 4, chunk.min_z >> 4).is_some()
    }

    fn details(&self, x: i32, z: i32, _floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        let Some(scene) = self.scene(column.chunk.min_x >> 4, column.chunk.min_z >> 4) else { return };
        for &(vx, vy, vz, block) in &scene.voxels {
            if (vx, vz) == (x, z) {
                out.push(Run::air(vy, vy, block));
            }
        }
    }
}
