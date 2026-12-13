//! Tree sites and footprints: the Java `EpicTreeSites` (jittered-grid sites with
//! priority inhibition) and `EpicTreeAdmission` (whole-or-absent trees), made pure.
//!
//! - [`Grid`]: one seeded jittered grid of candidate sites, one per cell, each with
//!   its own spacing (small, medium or large room, 58/30/12 in 100). [`Grid::accept`]
//!   is Java's `acceptViable`: a site loses to any *viable* neighbour of higher rank
//!   closer than the larger of their two spacings.
//! - [`Footprint`] and [`admit`]: the land under a tree's footprint, sampled from the
//!   terrain core, never from blocks, so every chunk the tree spans reaches the same
//!   verdict. The Java version read live blocks from neighbouring chunks and had to
//!   remember verdicts; here the verdict is a pure function of seed and site.
//! - [`Trees`]: a family's memo of planned trees by grid cell (a cache only), with
//!   "which trees cover this column" and "is there a tree centred within r".

use std::sync::Arc;

use super::super::density::floor_top;
use super::super::memo::Memo;
use super::super::noise::{mix, salt};
use super::super::{Sample, World};

/// Java's `EpicTreeSites` salts.
const X_SALT: u64 = 0x5843_4F4F_5244_494E; // "XCOORDIN"
const Z_SALT: u64 = 0x5A43_4F4F_5244_494E; // "ZCOORDIN"
const PROFILE: u64 = 0x5052_4F46_494C_4553; // "PROFILES"
const RANK: u64 = 0x5449_4542_5245_414B; // "TIEBREAK"

#[inline]
fn bound(h: u64, n: i32) -> i32 {
    (h % n.max(1) as u64) as i32
}

/// The room a site keeps clear around itself, in blocks: small for 58 sites in
/// 100, medium for 30, large for 12 (Java's `spacing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spacing {
    pub small: i32,
    pub medium: i32,
    pub large: i32,
}

impl Spacing {
    pub const fn new(small: i32, medium: i32, large: i32) -> Self {
        Self { small, medium, large }
    }

    /// The same room for every site.
    pub const fn uniform(room: i32) -> Self {
        Self::new(room, room, room)
    }

    fn pick(&self, hash: u64) -> i32 {
        match bound(mix(hash ^ PROFILE), 100) {
            0..58 => self.small,
            58..88 => self.medium,
            _ => self.large,
        }
    }
}

/// One candidate site: grid cell `(cx, cz)`, its jittered position `(x, z)`
/// anywhere in the cell, its own hash (draw the tree's shape from it) and its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub cx: i32,
    pub cz: i32,
    pub x: i32,
    pub z: i32,
    pub hash: u64,
    pub room: i32,
}

impl Site {
    /// Squared horizontal distance to (x, z).
    pub fn distance2(&self, x: i32, z: i32) -> i64 {
        let (dx, dz) = ((x as i64) - self.x as i64, (z as i64) - self.z as i64);
        dx * dx + dz * dz
    }
}

/// A seeded jittered grid of tree sites, `cell` blocks square.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    salt: u64,
    pub cell: i32,
    pub spacing: Spacing,
}

impl Grid {
    /// `family` is a constant naming the family's grid (an 8-letter ASCII tag is
    /// the house style); two families with different tags never share sites.
    pub fn new(seed: u64, family: u64, cell: i32, spacing: Spacing) -> Self {
        Self { salt: salt(seed, family), cell: cell.max(1), spacing }
    }

    /// The hash of cell (cx, cz).
    #[inline]
    pub fn hash(&self, cx: i32, cz: i32) -> u64 {
        mix(self.salt
            ^ mix((cx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ mix((cz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)))
    }

    /// The site of cell (cx, cz).
    pub fn site(&self, cx: i32, cz: i32) -> Site {
        let hash = self.hash(cx, cz);
        Site {
            cx,
            cz,
            x: cx.wrapping_mul(self.cell).wrapping_add(bound(mix(hash ^ X_SALT), self.cell)),
            z: cz.wrapping_mul(self.cell).wrapping_add(bound(mix(hash ^ Z_SALT), self.cell)),
            hash,
            room: self.spacing.pick(hash),
        }
    }

    /// The cell holding block coordinate `v`.
    #[inline]
    pub fn cell_of(&self, v: i32) -> i32 {
        v.div_euclid(self.cell)
    }

    /// Every cell whose site could lie within `reach` blocks (per axis) of the
    /// area: exactly the cells to search for trees that touch it.
    pub fn cells(&self, area: Footprint, reach: i32) -> impl Iterator<Item = (i32, i32)> + use<> {
        let (x0, x1) = (self.cell_of(area.min_x - reach), self.cell_of(area.max_x + reach));
        let (z0, z1) = (self.cell_of(area.min_z - reach), self.cell_of(area.max_z + reach));
        (z0..=z1).flat_map(move |cz| (x0..=x1).map(move |cx| (cx, cz)))
    }

    /// Priority inhibition (Java `acceptViable`): whether `site` keeps its place
    /// against every neighbour that outranks it, sits closer than the larger of
    /// their two rooms and passes `viable`.
    ///
    /// `viable` answers "would this neighbour be a tree at all?" (biome, ground,
    /// density draw). It must not call [`Grid::accept`] or a [`Trees`] lookup
    /// itself: the test is deliberately one level deep, so it never recurses and
    /// a site's answer depends only on its neighbourhood. Crowns may still overlap.
    pub fn accept(&self, site: &Site, mut viable: impl FnMut(&Site) -> bool) -> bool {
        let halo = (self.spacing.large + self.cell - 1) / self.cell + 1;
        let rank = mix(site.hash ^ RANK);
        for dz in -halo..=halo {
            for dx in -halo..=halo {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let other = self.site(site.cx.wrapping_add(dx), site.cz.wrapping_add(dz));
                let room = site.room.max(other.room) as i64;
                if other.distance2(site.x, site.z) >= room * room {
                    continue;
                }
                let priority = mix(other.hash ^ RANK);
                let outranks = priority > rank || (priority == rank && (dx < 0 || (dx == 0 && dz < 0)));
                if outranks && viable(&other) {
                    return false;
                }
            }
        }
        true
    }
}

/// An inclusive block rectangle: a tree's footprint, or an area to search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Footprint {
    pub min_x: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_z: i32,
}

impl Footprint {
    pub const fn new(min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> Self {
        Self { min_x, min_z, max_x, max_z }
    }

    /// The square of radius `r` around (x, z).
    pub const fn around(x: i32, z: i32, r: i32) -> Self {
        Self::new(x - r, z - r, x + r, z + r)
    }

    /// One column.
    pub const fn column(x: i32, z: i32) -> Self {
        Self::new(x, z, x, z)
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        (self.min_x..=self.max_x).contains(&x) && (self.min_z..=self.max_z).contains(&z)
    }

    pub fn overlaps(&self, o: &Footprint) -> bool {
        self.min_x <= o.max_x && o.min_x <= self.max_x && self.min_z <= o.max_z && o.min_z <= self.max_z
    }

    /// The probe columns [`admit`] samples: the corners, the centre and, with
    /// `step > 0`, a lattice every `step` blocks including both edges.
    pub fn probes(&self, step: i32) -> Vec<(i32, i32)> {
        let axis = |lo: i32, hi: i32| {
            let mut v = vec![lo];
            if step > 0 {
                let mut p = lo + step;
                while p < hi {
                    v.push(p);
                    p += step;
                }
            }
            if hi != lo {
                v.push(hi);
            }
            v
        };
        let (xs, zs) = (axis(self.min_x, self.max_x), axis(self.min_z, self.max_z));
        let mut out: Vec<(i32, i32)> = zs.iter().flat_map(|&z| xs.iter().map(move |&x| (x, z))).collect();
        let centre = (self.min_x + (self.max_x - self.min_x) / 2, self.min_z + (self.max_z - self.min_z) / 2);
        if !out.contains(&centre) {
            out.push(centre);
        }
        out
    }
}

/// One sampled column under a footprint.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    pub x: i32,
    pub z: i32,
    /// The finished column (rivers, lakes and regions applied).
    pub sample: Sample,
    /// Its top solid block (`density::floor_top - 1`), as `details` gets it.
    pub floor: i32,
    /// Its surface biome index (`biomes::quart_biome`, with ground variants).
    pub biome: u16,
    /// Water stands over the floor (sea, river or lake).
    pub wet: bool,
}

/// The ground under an admitted footprint: its lowest and highest top block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relief {
    pub low: i32,
    pub high: i32,
}

impl Relief {
    pub fn span(&self) -> i32 {
        self.high - self.low
    }
}

/// The whole-or-absent verdict for a footprint: samples the terrain core at
/// [`Footprint::probes`]`(step)` and answers `None` as soon as one probe fails
/// `ok`, else the relief under it. Pure in seed and footprint, so each chunk a
/// tree spans computes the same verdict and places its own part, or none.
///
/// It sees the land the terrain core makes (density, rivers, region shapes), not
/// later blocks: vanilla carvers and other structures can still notch a tree,
/// which is why the trunk and crown runs use non-destructive placements.
pub fn admit(world: &World, fp: Footprint, step: i32, mut ok: impl FnMut(&Probe) -> bool) -> Option<Relief> {
    let mut relief = Relief { low: i32::MAX, high: i32::MIN };
    for (x, z) in fp.probes(step) {
        let probe = probe(world, x, z);
        if !ok(&probe) {
            return None;
        }
        relief.low = relief.low.min(probe.floor);
        relief.high = relief.high.max(probe.floor);
    }
    Some(relief)
}

/// One column as [`admit`] sees it.
pub fn probe(world: &World, x: i32, z: i32) -> Probe {
    let sample = world.sample(x as f64, z as f64);
    let floor = floor_top(&sample) - 1;
    Probe { x, z, sample, floor, biome: super::biome(world, x, z), wet: super::wet(&sample, floor) }
}

/// A planned tree's footprint, for [`Trees`].
pub trait Footprinted {
    fn footprint(&self) -> Footprint;
}

/// A family's trees: a [`Grid`] plus a bounded memo of each cell's planned tree
/// (`None`: no tree there). The memo is only a cache: `plan` must be pure in seed
/// and site. `reach` is the farthest any footprint extends from its site, per
/// axis, so lookups know which cells to search. Keep `T` small, or store an
/// `Arc` inside it: lookups clone it.
pub struct Trees<T> {
    pub grid: Grid,
    reach: i32,
    plans: Memo<(i32, i32), Option<Arc<T>>>,
}

impl<T: Footprinted + Send + Sync> Trees<T> {
    /// `capacity` bounds the memo (about 4,096 cells is plenty for a 9-block grid).
    pub fn new(grid: Grid, reach: i32, capacity: usize) -> Self {
        Self { grid, reach: reach.max(0), plans: Memo::new(capacity) }
    }

    pub fn reach(&self) -> i32 {
        self.reach
    }

    /// The tree planned at cell (cx, cz), if any. `plan` builds it from the site:
    /// usually a density draw, `grid.accept`, then [`admit`] on its footprint.
    pub fn tree(&self, cx: i32, cz: i32, plan: impl FnOnce(&Site) -> Option<T>) -> Option<Arc<T>> {
        self.plans.get_or_compute((cx, cz), || plan(&self.grid.site(cx, cz)).map(Arc::new))
    }

    /// Every planned tree whose footprint overlaps `area`.
    pub fn each_in(&self, area: Footprint, plan: impl Fn(&Site) -> Option<T>, mut f: impl FnMut(&T)) {
        for (cx, cz) in self.grid.cells(area, self.reach) {
            if let Some(t) = self.tree(cx, cz, &plan) {
                if t.footprint().overlaps(&area) {
                    f(&t);
                }
            }
        }
    }

    /// Whether any planned tree's footprint overlaps `area`: the usual
    /// [`Family::touches`](super::Family::touches) for a tree family.
    pub fn any_in(&self, area: Footprint, plan: impl Fn(&Site) -> Option<T>) -> bool {
        self.grid.cells(area, self.reach).any(|(cx, cz)| {
            self.tree(cx, cz, &plan).is_some_and(|t| t.footprint().overlaps(&area))
        })
    }

    /// Every planned tree whose footprint covers column (x, z).
    pub fn covering(&self, x: i32, z: i32, plan: impl Fn(&Site) -> Option<T>, f: impl FnMut(&T)) {
        self.each_in(Footprint::column(x, z), plan, f);
    }

    /// Whether a planned tree's site lies within `r` blocks (Euclidean) of (x, z):
    /// "is there a tree centred near here", for undergrowth and other families.
    pub fn centred_within(&self, x: i32, z: i32, r: i32, plan: impl Fn(&Site) -> Option<T>) -> bool {
        let r2 = (r as i64) * (r as i64);
        self.grid.cells(Footprint::column(x, z), r).any(|(cx, cz)| {
            self.grid.site(cx, cz).distance2(x, z) <= r2 && self.tree(cx, cz, &plan).is_some()
        })
    }
}
