//! Giant redwoods of the Titan Redwood Valley: the Java `EpicRedwoodField` /
//! `EpicRedwoodNative` (revision `redwood_g5_01153`).
//!
//! - **Sites:** one candidate per 32-block cell ([`Grid`]). A cell holds a tree
//!   96 times in 100 in dense groves (a 230-block field over 0.64), 84 in mid
//!   groves (over 0.43), 64 elsewhere, and 20 in clearings (a 145-block field
//!   over 0.74). Trunks are 3x3 (35 in 100), 6x6 (45) or 8x8 (20).
//! - **Spacing:** Java's own rule, not [`Grid::accept`]'s: a candidate yields
//!   to any higher-ranked candidate within two cells closer than `18 + w1 + w2`.
//! - **Ground:** the site's quart must be the Redwood Valley, and the trunk's
//!   corners (one block past the trunk) and centre dry valley soil (no cliffs,
//!   scree or banks), at most 5 blocks uneven. The tree stands on the highest
//!   of them; [`giants::footing`] carries the downhill trunk to the ground.
//! - **Shape:** a full square trunk (3, 6 or 8 wide) that narrows to a 1x1
//!   leader over its top 16 blocks, root flares over the first 10 blocks, and a
//!   continuous tapered crown from 39 % of the height, its radius profile waving
//!   with the tree's phase, leaning up to 4 blocks, with ragged leaf edges and a
//!   8 to 12 block leaf cap. Heights: 85 to 120 (3x3), 110 to 155 (6x6), 145 to
//!   190 (8x8), crown radius 12 to 24.
//! - **Placement:** trunks and crowns are [`Place::Soft`]: they never cut
//!   terrain. Every chunk a tree spans computes the same plan and writes its own
//!   part (whole or absent); a crown reaching into a region's column leaves that
//!   column to the region.
//!
//! Each tree's runs are built once ([`RedwoodTree::shape`]) and cached by cell.
//! The redwood ground family (`redwood_ground`) shares these plans through
//! [`RedwoodPlans::of`] to keep its boulders and logs off the trunks.
//!
//! Dropped from Java: the LOD projector (`project`) and the band merging it
//! needed (Distant Horizons draws the real blocks here).


use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use super::giants::{self, bound, jround, long, Cache, Seg, Shape};
use super::{admit, ChunkInfo, ColumnInfo, Entry, Family, Footprint, Footprinted, Grid, Place, Run, Site, Spacing, Trees};
use super::super::biomes::{base_of, family, ground_of, is_region, Family as Biome, Ground};
use super::super::fmath::Portable;
use super::super::geography::MAX_Y;
use super::super::noise::{field01, mix, salt};
use super::super::World;
use super::sites::Probe;

pub const LOG: &str = "goudatry:redwood_log[axis=y]";
pub const LEAVES: &str = "goudatry:redwood_leaves[distance=1,persistent=true]";

/// Every block the family's runs name; also the shapes' palette.
pub const BLOCKS: &[&str] = &[LOG, LEAVES];
const P_LOG: u8 = 0;
const P_LEAVES: u8 = 1;

pub const ENTRY: Entry = Entry { name: "redwood", blocks: BLOCKS, new: |w| Box::new(Redwoods::new(w)) };

/// Grid cell (Java `GRID`).
pub const GRID: i32 = 32;
/// The farthest a footprint reaches from its site: crown radius 24, lean and
/// Java's 3-block margin.
const REACH: i32 = 27;

const SITES: u64 = 0x5245_4457_5452_4545; // "REDWTREE"
const GROVE: u64 = 0x574F_4F44_534C_4F4E; // "WOODSLON"
const CLEARING: u64 = 0x434C_4541_5249_4E47; // "CLEARING"
/// Per-thread chunk memo tag.
const LOCAL: u64 = 0x5245_4457_4C4F_4341; // "REDWLOCA"

/// One planned redwood. `floor` is its ground (the trunk starts at `floor + 1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RedwoodTree {
    pub x: i32,
    pub z: i32,
    pub floor: i32,
    /// Trunk height (the leader's top is `floor + height`).
    pub height: i32,
    pub radius: i32,
    /// Trunk width: 3, 6 or 8.
    pub width: i32,
    /// Leaf cap over the leader.
    pub cap: i32,
    pub hash: u64,
}

impl Footprinted for RedwoodTree {
    fn footprint(&self) -> Footprint {
        Footprint::around(self.x, self.z, self.radius + 3)
    }
}

impl RedwoodTree {
    /// A tree of trunk `width` (3, 6 or 8; others round to the nearest class)
    /// at (x, z) on ground `floor`, its height, crown and cap drawn from `hash`
    /// exactly as worldgen draws them. Sapling growth can call this with its own
    /// hash and ground, then [`Self::shape`].
    pub fn grown(x: i32, z: i32, floor: i32, width: i32, hash: u64) -> Self {
        let width = if width <= 4 { 3 } else if width <= 7 { 6 } else { 8 };
        let (height, radius) = match width {
            3 => (85 + bound(mix(hash ^ 0x18d4_3421), 36), 12 + bound(mix(hash ^ 0x154e_83d1), 4)),
            6 => (110 + bound(mix(hash ^ 0x20c3_1b62), 46), 15 + bound(mix(hash ^ 0x2ab7_9ff2), 5)),
            _ => (145 + bound(mix(hash ^ 0x183b_0282), 46), 19 + bound(mix(hash ^ 0x4c27_5bf3), 6)),
        };
        let cap = 8 + bound(mix(hash ^ 0x5131_28c3), 5);
        Self { x, z, floor, height, radius, width, cap, hash }
    }

    /// The highest block the tree writes.
    pub fn top(&self) -> i32 {
        self.floor + self.height + self.cap
    }

    /// Whether column (x, z) lies in the trunk's root-flare square (the trunk
    /// plus one block all round): the ground family keeps out of it.
    pub fn rooted(&self, x: i32, z: i32) -> bool {
        let (dx, dz) = (x - self.x, z - self.z);
        let lo = -self.width / 2 - 1;
        let hi = lo + self.width + 1;
        (lo..=hi).contains(&dx) && (lo..=hi).contains(&dz)
    }

    /// Java `profile`: the crown radius at each height above the ground, in
    /// sixteenths of a block (index 0 unused).
    fn profile(&self) -> Vec<i32> {
        let (h, max, cap) = (self.height as f64, self.radius as f64, self.cap as f64);
        let mut out = vec![0; (self.height + self.cap + 2) as usize];
        let phase = bound(mix(self.hash ^ 0x128a_7b3c), 1000) as f64 * PI / 500.0;
        for (dy, r) in out.iter_mut().enumerate().skip(1) {
            let u = dy as f64 / h;
            let fraction = if u < 0.39 {
                0.0
            } else if u < 0.54 {
                0.23 + 0.48 * ((u - 0.39) / 0.15)
            } else if u < 0.84 {
                0.73 + 0.10 * ((u - 0.54) * PI * 4.0 + phase).psin() + 0.08 * ((u - 0.54) * PI * 11.0 + phase * 0.5).psin()
            } else if u < 0.97 {
                0.79 - 0.35 * ((u - 0.84) / 0.13) + 0.07 * (u * PI * 18.0 + phase).psin()
            } else if dy as i32 <= self.height {
                0.45 - 0.09 * ((u - 0.97) / 0.03)
            } else {
                (1.8 / max).max(0.38 * (1.0 - (dy as f64 - h) / (cap + 1.0)))
            };
            *r = jround(max * fraction.max(0.0) * 16.0);
        }
        out
    }

    /// The tree's runs, every column of its footprint (Java `bands` / `at`):
    /// pure in the tree, so worldgen and sapling growth share it.
    pub fn shape(&self) -> Shape {
        let profile = self.profile();
        let max16 = profile.iter().copied().max().unwrap_or(0) as i64;
        // Java's signed `%`: the crown leans -4..=4 blocks at most.
        let shift_x = (mix(self.hash ^ 0x4140) as i64 % 5) as i32;
        let shift_z = (mix(self.hash ^ 0x5210) as i64 % 5) as i32;
        let w = self.width;
        Shape::build(self.footprint(), BLOCKS, |x, z, out| {
            let (dx, dz) = (x - self.x, z - self.z);
            // The lean reaches at most 3 blocks: columns past it see no crown.
            let gap = |d: i32| (d.abs() - 3).max(0) as i64;
            let crown = (gap(dx) * gap(dx) + gap(dz) * gap(dz)) * 256 <= max16 * max16;
            if !crown && dx.abs().max(dz.abs()) > w {
                return;
            }
            let mut run: Option<(u8, i32)> = None;
            let top = self.height + self.cap;
            for dy in 1..=top + 1 {
                let block = if dy <= top { self.at(dx, dz, x, z, dy, &profile, shift_x, shift_z) } else { None };
                match (run, block) {
                    (Some((b, _)), Some(c)) if b == c => {}
                    _ => {
                        if let Some((b, start)) = run {
                            out.push(Seg::new(self.floor + start, self.floor + dy - 1, b));
                        }
                        run = block.map(|b| (b, dy));
                    }
                }
            }
        })
    }

    /// Java `at`: the block at height `dy` above the ground in column (x, z),
    /// (dx, dz) from the trunk's centre.
    #[allow(clippy::too_many_arguments)]
    fn at(&self, dx: i32, dz: i32, x: i32, z: i32, dy: i32, profile: &[i32], shift_x: i32, shift_z: i32) -> Option<u8> {
        let w = self.width;
        // A true square trunk, narrowing into a small living leader at the top.
        if dy <= self.height {
            let taper = (dy - (self.height - 16)).max(0) as i64;
            let effective = (w - (taper * (w - 1) as i64 / 16) as i32).max(1);
            let lo = -effective / 2;
            let hi = lo + effective - 1;
            if (lo..=hi).contains(&dx) && (lo..=hi).contains(&dz) {
                return Some(P_LOG);
            }
        }
        // Flared roots over the first 10 blocks.
        if dy <= 10 {
            let lo = -w / 2 - 1;
            let hi = lo + w + 1;
            if (lo..=hi).contains(&dx) && (lo..=hi).contains(&dz) && (dx.abs() + dz.abs() < w + 2 || dy <= 3) {
                return Some(P_LOG);
            }
        }
        let r16 = profile[dy as usize] as i64;
        if r16 <= 0 {
            return None;
        }
        let lean = |shift: i32| jround(shift as f64 * (dy as f64 - self.height as f64 * 0.45) / self.height as f64);
        let (ox, oz) = ((dx - lean(shift_x)) as i64, (dz - lean(shift_z)) as i64);
        let distance = ox * ox * 256 + oz * oz * 256;
        let r2 = r16 * r16;
        if distance > r2 {
            return None;
        }
        let y = self.floor + dy;
        let ragged = mix(self.hash ^ long(x).wrapping_mul(31337) ^ long(z).wrapping_mul(9973) ^ long(y)) & 7 == 0;
        if distance > r2 - r16 * 32 && ragged {
            return None;
        }
        Some(P_LEAVES)
    }
}

/// The redwood plans of one world, shared by the `redwood` and
/// `redwood_ground` families.
pub struct RedwoodPlans {
    world: World,
    pub trees: Trees<RedwoodTree>,
    shapes: Cache<Shape>,
    grove: u64,
    clearing: u64,
    /// The Redwood Valley's biome index.
    biome: u16,
}

impl RedwoodPlans {
    fn new(world: &World) -> Self {
        let grid = Grid::new(world.seed, SITES, GRID, Spacing::uniform(34));
        Self {
            world: world.clone(),
            trees: Trees::new(grid, REACH, 4096),
            shapes: Cache::new(64),
            grove: salt(world.seed, GROVE),
            clearing: salt(world.seed, CLEARING),
            biome: family(Biome::TitanRedwoodValley),
        }
    }

    /// The plans of `world`, shared per seed.
    pub fn of(world: &World) -> Arc<RedwoodPlans> {
        static PLANS: OnceLock<Mutex<Vec<Arc<RedwoodPlans>>>> = OnceLock::new();
        let plans = PLANS.get_or_init(|| Mutex::new(Vec::new()));
        let mut list = plans.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = list.iter().find(|p| p.world.seed == world.seed) {
            return p.clone();
        }
        let built = Arc::new(RedwoodPlans::new(world));
        if list.len() >= 4 {
            list.remove(0);
        }
        list.push(built.clone());
        built
    }

    /// The Redwood Valley's biome index.
    pub fn biome(&self) -> u16 {
        self.biome
    }

    /// Dry valley soil: the Redwood Valley (no cliff, scree or bank variant)
    /// with no water over it. Java: the biome, dry, and grass, dirt, podzol,
    /// coarse dirt or moss on top.
    pub fn soil(&self, p: &Probe) -> bool {
        base_of(p.biome) == self.biome
            && !p.wet
            && !p.sample.ocean()
            && matches!(ground_of(p.biome), None | Some(Ground::Riverside))
    }

    /// Java `proposed`: the density draw and the trunk class (width, rank).
    fn proposal(&self, s: &Site) -> Option<(i32, u64)> {
        let (x, z) = (s.x as f64, s.z as f64);
        let grove = field01(self.grove, x, z, 230.0);
        let clearing = field01(self.clearing, x, z, 145.0);
        let mut chance = if grove > 0.64 { 96 } else if grove > 0.43 { 84 } else { 64 };
        if clearing > 0.74 {
            chance = 20;
        }
        let h = s.hash;
        if bound(mix(h ^ 0x1b0c_6a7e), 100) >= chance {
            return None;
        }
        let roll = bound(mix(h ^ 0x0725_2793), 100);
        let width = if roll < 35 { 3 } else if roll < 80 { 6 } else { 8 };
        Some((width, mix(h ^ 0x9c03_f11a)))
    }

    /// The pure plan for one site (Java `create`).
    pub fn plan(&self, s: &Site) -> Option<RedwoodTree> {
        let (width, rank) = self.proposal(s)?;
        if base_of(super::biome(&self.world, s.x, s.z)) != self.biome {
            return None;
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let o = self.trees.grid.site(s.cx.wrapping_add(dx), s.cz.wrapping_add(dz));
                let Some((other, orank)) = self.proposal(&o) else { continue };
                let min = (18 + width + other) as i64;
                if o.distance2(s.x, s.z) >= min * min {
                    continue;
                }
                if orank > rank || (orank == rank && (dx < 0 || (dx == 0 && dz < 0))) {
                    return None;
                }
            }
        }
        let mut tree = RedwoodTree::grown(s.x, s.z, 0, width, s.hash);
        // Wide trunks stand only on genuine forest soil, never steep cliffs.
        let edge = width / 2 + 1;
        let relief = admit(&self.world, Footprint::around(s.x, s.z, edge), 0, |p| self.soil(p))?;
        if relief.span() > 5 || relief.high + tree.height + tree.cap + 2 >= MAX_Y {
            return None;
        }
        tree.floor = relief.high;
        Some(tree)
    }

    /// The trees whose footprints overlap `area`.
    pub fn each_in(&self, area: Footprint, f: impl FnMut(&RedwoodTree)) {
        self.trees.each_in(area, |s| self.plan(s), f);
    }

    /// The trees overlapping the chunk with their shapes (built or cached),
    /// memoised per thread for the chunk.
    fn near(&self, chunk: &ChunkInfo) -> std::rc::Rc<Vec<(Arc<RedwoodTree>, Arc<Shape>)>> {
        giants::per_chunk(LOCAL, self.world.seed, (chunk.min_x, chunk.min_z), || {
            let area = chunk.area();
            let mut out = Vec::new();
            for (cx, cz) in self.trees.grid.cells(area, self.trees.reach()) {
                if let Some(t) = self.trees.tree(cx, cz, |s| self.plan(s)) {
                    if t.footprint().overlaps(&area) {
                        let shape = self.shapes.get_or_build((cx, cz), || t.shape());
                        out.push((t, shape));
                    }
                }
            }
            out
        })
    }
}

/// The `redwood` family.
pub struct Redwoods {
    plans: Arc<RedwoodPlans>,
}

impl Redwoods {
    pub fn new(world: &World) -> Self {
        Self { plans: RedwoodPlans::of(world) }
    }

    pub fn plans(&self) -> &Arc<RedwoodPlans> {
        &self.plans
    }
}

impl Family for Redwoods {
    fn touches(&self, chunk: &ChunkInfo) -> bool {
        self.plans.trees.any_in(chunk.area(), |s| self.plans.plan(s))
    }

    fn details(&self, x: i32, z: i32, floor: i32, column: &ColumnInfo, out: &mut Vec<Run>) {
        if is_region(column.biome) {
            return;
        }
        for (t, shape) in self.plans.near(column.chunk).iter() {
            if !shape.area.contains(x, z) {
                continue;
            }
            shape.runs(x, z, Place::Soft, out);
            giants::footing(shape, x, z, t.floor, floor, |b| b == P_LOG, out);
        }
    }
}
