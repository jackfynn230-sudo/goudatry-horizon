//! Ember Orchard: rust-coloured woodland on the high banks of two contained
//! lava pools (Java `EpicEmberOrchard`).
//!
//! Orchards sit on a 4,352-block grid, two cells in five, at a seeded point at
//! least 470 blocks inside the cell (six tries). A site needs dry land with its
//! centre between Y 734 and 1,224 (old 130 and 620), faces one of the four compass directions, and
//! is an ellipse 334 blocks long by 223 wide (half-axes). Every 90-block sample
//! inside it must be dry land that no earlier region claims, and so must the
//! ground under both lava pools and along the access trail. The orchard gives
//! way to a Thunderroot ridge or a Hollowmoon bowl over the same column.
//!
//! The ground follows a trail that winds ±9 blocks across the long axis and
//! climbs one block in 18 along it (±4 blocks of swell); away from the trail
//! the banks roll ±20 blocks. Two lava pools sit off the trail at (-82, -53)
//! and (86, 58) in orchard coordinates: a pit 18 blocks long (about 15.5
//! across) whose floor lies 11 to 14 blocks under the trail beside it, with the
//! lava top 10 blocks under the trail. Out to 15 blocks the bank stays at least
//! 2 blocks above the lava, easing back into the land by 21. The orchard fades
//! into the land over its outer 24% and away from riparian banks; rivers and
//! lakes crossing it are left as they are.
//!
//! Surfaces inside 94% of the radius: a tuff ash trail along the path, smooth
//! basalt with scattered magma rings around the pools, and broad grass patches
//! across smooth basalt elsewhere.
//!
//! Decoration (`details`, inside 88% of the radius and more than 6 blocks off
//! the trail): the two pits fill with `minecraft:lava` from their floor up to
//! the lava top (10 blocks under the trail beside the pool) wherever the pit
//! lies within 9 blocks of its centre. The lava is not water, so the pits stay
//! dry in the column samples. Orchard trees stand on a 28-block grove grid, one
//! seeded spot per cell (7 to 20 blocks into it), kept inside 74% of the radius,
//! more than 9 blocks off the trail and 25 from a pool, on the grass side of the
//! orchard's patch pattern, in six cells out of seven: a dark-oak trunk 6 to 11
//! blocks tall under a cherry-leaf crown 4.5 blocks across. One tree in three
//! bears fruit: a two-block dark-oak branch along the orchard's axis with a
//! cherry-leaf tuft, and a glow-berry vine (`cave_vines[berries=true]`) hanging
//! from its far end. Two-block blackstone boulders, 4 by 4, sit in one 5-block
//! cell in 23, more than 16 blocks from a pool. Java skipped wet columns;
//! `details` has no water flag, so columns lying more than 2.5 blocks under the
//! orchard's own shape where it is at full strength (a river channel or its
//! lowered banks) get nothing.

use super::super::fmath::Portable;
use super::super::geography::{yf, Geography};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::basins::PrimevalBasins;
use super::canyon::GrandCanyon;
use super::cosmic::CosmicRegions;
use super::dunes::DuneSeas;
use super::frontier::FrontierRegions;
use super::fungal::FungalChasms;
use super::hollowmoon::Hollowmoon;
use super::karst::KarstCenotes;
use super::moonwake::Moonwake;
use super::shattered::ShatteredHighlands;
use super::spires::StoneSpires;
use super::starfall::StarfallBasins;
use super::storm_coast::StormCoast;
use super::thermal::ThermalTerraces;
use super::thunderroot::Thunderroot;
use super::{bound, cell, dry, key, smooth, Band};

pub const GRID: i32 = 4352;
const LENGTH: f64 = 334.0;
const WIDTH: f64 = 223.0;
const POOLS: [(i32, i32); 2] = [(-82, -53), (86, 58)];
const GROVE_CELL: i32 = 28;

/// `basalt`: smooth basalt; `ash`: the tuff trail; `grass`: grass over dirt;
/// `magma`: magma blocks ringing the pools. All over smooth basalt.
pub const MATERIALS: &[&str] = &["basalt", "ash", "grass", "magma"];
const BASALT: u8 = 0;
const ASH: u8 = 1;
const GRASS: u8 = 2;
const MAGMA: u8 = 3;

/// Java `Math.round` for the small values used here.
#[inline]
pub(crate) fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// A dry, inland probe of the plain geography at (x, z), for asking another
/// region whether it would claim the column.
pub(crate) fn probe(host: &Geography, x: i32, z: i32) -> Sample {
    let mut base = host.column(x as f64, z as f64);
    base.ocean = false;
    Sample {
        base,
        floor_y: base.surface_y,
        water_y: None,
        river: 0.0,
        lake: false,
        sediment: 0.0,
        delta: false,
        riparian: 0.0,
        ravine: 0.0,
        falling_from: None,
    }
}

/// Dry ground at `y` that keeps the incoming river, sediment, delta, riparian
/// and ravine fields (the Java sample kept them).
pub(crate) fn ground(s: &Sample, y: f64) -> Sample {
    let mut out = dry(s, y);
    out.river = s.river;
    out.sediment = s.sediment;
    out.delta = s.delta;
    out.riparian = s.riparian;
    out.ravine = s.ravine;
    out
}

/// The regions placed before the Ember Orchard, for Java's
/// `EpicResourceBiomes.surface(...).startsWith("minecraft:")` admission test.
/// Finished ports answer with `owns`; the second-generation regions answer
/// through `material` on a dry probe column, which in Java matches their
/// `biomeAt` on dry land (Thunderroot: inside 94% instead of 96%).
pub struct Claims {
    host: Geography,
    canyon: GrandCanyon,
    basins: PrimevalBasins,
    spires: StoneSpires,
    thermal: ThermalTerraces,
    storm_coast: StormCoast,
    fungal: FungalChasms,
    dunes: DuneSeas,
    shattered: ShatteredHighlands,
    karst: KarstCenotes,
    starfall: StarfallBasins,
    cosmic: CosmicRegions,
    frontier: FrontierRegions,
    moonwake: Moonwake,
    thunderroot: Thunderroot,
    hollowmoon: Hollowmoon,
}

impl Claims {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            host,
            canyon: GrandCanyon::new(seed, host),
            basins: PrimevalBasins::new(seed, host),
            spires: StoneSpires::new(seed, host),
            thermal: ThermalTerraces::new(seed, host),
            storm_coast: StormCoast::new(seed, host),
            fungal: FungalChasms::new(seed, host),
            dunes: DuneSeas::new(seed, host),
            shattered: ShatteredHighlands::new(seed, host),
            karst: KarstCenotes::new(seed, host),
            starfall: StarfallBasins::new(seed, host),
            cosmic: CosmicRegions::new(seed, host),
            frontier: FrontierRegions::new(seed, host),
            moonwake: Moonwake::new(seed, host),
            thunderroot: Thunderroot::new(seed, host),
            hollowmoon: Hollowmoon::new(seed, host),
        }
    }

    /// A Thunderroot ridge or Hollowmoon bowl biome over (x, z).
    pub fn ridge_or_bowl(&self, x: i32, z: i32) -> bool {
        let p = probe(&self.host, x, z);
        self.thunderroot.material(&p, x, z).is_some() || self.hollowmoon.material(&p, x, z).is_some()
    }

    /// Whether any region placed before the Ember Orchard claims (x, z).
    pub fn any(&self, x: i32, z: i32) -> bool {
        let p = probe(&self.host, x, z);
        self.moonwake.material(&p, x, z).is_some()
            || self.thunderroot.material(&p, x, z).is_some()
            || self.hollowmoon.material(&p, x, z).is_some()
            || self.frontier.material(&p, x, z).is_some()
            || self.cosmic.material(&p, x, z).is_some()
            || self.starfall.owns(x, z)
            || self.karst.owns(x, z)
            || self.shattered.owns(x, z)
            || self.dunes.owns(x, z)
            || self.fungal.owns(x, z)
            || self.storm_coast.owns(x, z)
            || self.thermal.owns(x, z)
            || self.spires.owns(x, z)
            || self.basins.owns(x, z)
            || self.canyon.owns(x, z)
    }
}

/// One orchard, axis-aligned in one of four directions: `u` runs along it,
/// `v` across.
#[derive(Clone, Copy, Debug)]
pub struct Orchard {
    pub x: i32,
    pub z: i32,
    pub elevation: i32,
    pub direction: i32,
    pub salt: u64,
}

impl Orchard {
    fn dx(&self) -> i32 {
        match self.direction {
            0 => 1,
            2 => -1,
            _ => 0,
        }
    }

    fn dz(&self) -> i32 {
        match self.direction {
            1 => 1,
            3 => -1,
            _ => 0,
        }
    }

    pub fn u(&self, px: i32, pz: i32) -> i32 {
        (px - self.x) * self.dx() + (pz - self.z) * self.dz()
    }

    pub fn v(&self, px: i32, pz: i32) -> i32 {
        (pz - self.z) * self.dx() - (px - self.x) * self.dz()
    }

    pub fn x_at(&self, u: i32, v: i32) -> i32 {
        self.x + self.dx() * u - self.dz() * v
    }

    pub fn z_at(&self, u: i32, v: i32) -> i32 {
        self.z + self.dz() * u + self.dx() * v
    }

    /// The trail's offset across the orchard at `u`.
    pub fn path(&self, u: i32) -> i32 {
        round(9.0 * (u as f64 / 45.0).psin())
    }

    pub fn trail(&self, u: i32) -> f64 {
        self.elevation as f64 + 4.0 * (u as f64 / 40.0).psin() + u as f64 / 18.0
    }

    /// Top of the (decorative) lava in the pool centred at `u`.
    pub fn top_of_pool(&self, u: i32) -> f64 {
        self.trail(u) - 10.0
    }

    pub fn height(&self, u: i32, v: i32) -> f64 {
        let (fu, fv) = (u as f64, v as f64);
        let mut y = self.trail(u);
        let variation = 13.0 * (fu / 31.0 + fv / 21.0).psin() + 7.0 * (fv / 17.0).pcos();
        y += variation * smooth(((v - self.path(u)).abs() as f64 - 5.0) / 31.0);
        for (pu, pv) in POOLS {
            let r = ((u - pu) as f64).phypot((v - pv) as f64 * 1.16);
            let level = self.top_of_pool(pu);
            if r <= 9.0 {
                return level - 1.0 - 3.0 * smooth((9.0 - r) / 9.0);
            }
            if r <= 15.0 {
                return y.max(level + 2.0);
            }
            if r < 21.0 {
                return y.max(level + 2.0 * (1.0 - smooth((r - 15.0) / 6.0)));
            }
        }
        y
    }
}

pub struct EmberOrchard {
    seed: u64,
    host: Geography,
    claims: Claims,
    sites: Memo<(i32, i32), Option<Orchard>>,
    /// The tree of each grove cell, keyed by orchard centre and cell.
    groves: Memo<(i32, i32, i32, i32), Option<Tree>>,
}

/// One orchard tree: trunk at (`u`, `v`) rising from `root` for `height` blocks.
#[derive(Clone, Copy, Debug)]
struct Tree {
    u: i32,
    v: i32,
    root: i32,
    height: i32,
    fruit: bool,
}

impl EmberOrchard {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, claims: Claims::new(seed, host), sites: Memo::new(160), groves: Memo::new(512) }
    }

    /// The earlier regions this orchard keeps clear of.
    pub fn claims(&self) -> &Claims {
        &self.claims
    }

    pub fn orchard(&self, gx: i32, gz: i32) -> Option<Orchard> {
        self.sites.get_or_compute(key(gx, gz), || self.select(gx, gz))
    }

    fn select(&self, gx: i32, gz: i32) -> Option<Orchard> {
        let roll = mix(
            self.seed
                ^ (gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ 0x45_4D42_4552_4C4F,
        );
        if bound(roll, 5) > 1 {
            return None;
        }
        for attempt in 0..6u64 {
            let pick = mix(roll.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let span = (GRID - 940) as u64;
            let lx = gx as i64 * GRID as i64 + 470 + bound(pick, span);
            let lz = gz as i64 * GRID as i64 + 470 + bound(pick >> 18, span);
            if lx.abs() > 29_990_000 || lz.abs() > 29_990_000 {
                continue;
            }
            let (x, z) = (lx as i32, lz as i32);
            let centre = self.host.column(x as f64, z as f64);
            if centre.ocean || centre.surface_y < yf(130.0) || centre.surface_y > yf(620.0) {
                continue;
            }
            let site = Orchard {
                x,
                z,
                elevation: centre.surface_y.floor() as i32,
                direction: ((pick >> 38) & 3) as i32,
                salt: pick,
            };
            if self.admitted(&site) {
                return Some(site);
            }
        }
        None
    }

    fn admitted(&self, site: &Orchard) -> bool {
        for u in (-270..=270).step_by(90) {
            for v in (-180..=180).step_by(90) {
                if radius(u, v) > 1.0 {
                    continue;
                }
                let (x, z) = (site.x_at(u, v), site.z_at(u, v));
                if self.host.column(x as f64, z as f64).ocean || self.claims.any(x, z) {
                    return false;
                }
            }
        }
        // Dry founding ground under each lava source, and along the trail.
        for (pu, pv) in POOLS {
            for u in (pu - 16..=pu + 16).step_by(4) {
                for v in (pv - 16..=pv + 16).step_by(4) {
                    if !self.dry(site, u, v) {
                        return false;
                    }
                }
            }
        }
        (-225..=225).step_by(15).all(|u| self.dry(site, u, site.path(u)))
    }

    fn dry(&self, site: &Orchard, u: i32, v: i32) -> bool {
        !self.host.column(site.x_at(u, v) as f64, site.z_at(u, v) as f64).ocean
    }

    /// The orchard whose ellipse holds (x, z) inside `limit` of its radius,
    /// ignoring the Thunderroot and Hollowmoon claims.
    pub fn within(&self, x: i32, z: i32, limit: f64) -> Option<Orchard> {
        let site = self.orchard(cell(x, GRID), cell(z, GRID))?;
        (radius(site.u(x, z), site.v(x, z)) < limit).then_some(site)
    }

    fn at(&self, x: i32, z: i32, limit: f64) -> Option<Orchard> {
        let site = self.within(x, z, limit)?;
        (!self.claims.ridge_or_bowl(x, z)).then_some(site)
    }

    /// Java `biomeAt`: the orchard biome covers (x, z).
    pub fn biome_at(&self, x: i32, z: i32) -> bool {
        self.at(x, z, 0.94).is_some()
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(site) = self.at(x, z, 1.0) else { return s };
        let (u, v) = (site.u(x, z), site.v(x, z));
        let fade = smooth((1.0 - radius(u, v)) / 0.24) * (1.0 - smooth(s.riparian / 0.42));
        let floor = s.floor_y + (site.height(u, v) - s.floor_y) * fade;
        ground(&s, floor)
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let site = self.at(x, z, 0.94)?;
        let (u, v) = (site.u(x, z), site.v(x, z));
        if (v - site.path(u)).abs() <= 3 {
            return Some(ASH);
        }
        let vent = distance_to_pool(u, v);
        if vent < 18.0 {
            let ring = (u as i64 * 3571 + v as i64 * 1217).rem_euclid(7) == 0;
            return Some(if vent > 12.0 && ring { MAGMA } else { BASALT });
        }
        Some(if (u as f64 / 38.0).psin() * (v as f64 / 37.0).pcos() > 0.24 { GRASS } else { BASALT })
    }
}

fn radius(u: i32, v: i32) -> f64 {
    (u as f64 / LENGTH).phypot(v as f64 / WIDTH)
}

fn distance_to_pool(u: i32, v: i32) -> f64 {
    POOLS.iter().map(|&(pu, pv)| ((u - pu) as f64).phypot((v - pv) as f64)).fold(f64::INFINITY, f64::min)
}

/// Java's `EpicCavePlan.hash(salt ^ a*ka ^ b*kb)`, with its sign-extended long
/// products.
fn hash(salt: u64, a: i32, ka: i64, b: i32, kb: i64) -> u64 {
    mix(salt ^ (a as i64).wrapping_mul(ka) as u64 ^ (b as i64).wrapping_mul(kb) as u64)
}

impl EmberOrchard {
    /// The tree of grove cell (`gu`, `gv`), if it has one.
    fn tree(&self, site: &Orchard, gu: i32, gv: i32) -> Option<Tree> {
        self.groves.get_or_compute((site.x, site.z, gu, gv), || {
            let roll = hash(site.salt, gu, 710233, gv, 293471);
            let u = gu * GROVE_CELL + 7 + bound(roll, 14) as i32;
            let v = gv * GROVE_CELL + 7 + bound(roll >> 21, 14) as i32;
            let grows = radius(u, v) < 0.74
                && (v - site.path(u)).abs() > 9
                && distance_to_pool(u, v) > 25.0
                && (u as f64 / 38.0).psin() * (v as f64 / 37.0).pcos() > 0.05
                && bound(roll, 7) != 0
                && self.dry(site, u, v);
            grows.then(|| Tree {
                u,
                v,
                root: site.height(u, v).floor() as i32 + 1,
                height: 6 + bound(roll >> 32, 6) as i32,
                fruit: bound(roll >> 43, 3) == 0,
            })
        })
    }
}

const LAVA: &str = "minecraft:lava";
const TRUNK: &str = "minecraft:dark_oak_log[axis=y]";
const BRANCH_X: &str = "minecraft:dark_oak_log[axis=x]";
const BRANCH_Z: &str = "minecraft:dark_oak_log[axis=z]";
const LEAVES: &str = "minecraft:cherry_leaves[persistent=true]";
const BERRIES: &str = "minecraft:cave_vines[berries=true]";
const BLACKSTONE: &str = "minecraft:blackstone";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[LAVA, TRUNK, BRANCH_X, BRANCH_Z, LEAVES, BERRIES, BLACKSTONE];

impl super::Features for EmberOrchard {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(site) = self.at(x, z, 0.88) else { return };
        let (u, v) = (site.u(x, z), site.v(x, z));
        // Java skips wet columns; `details` has no water flag, so treat ground
        // well under the orchard's own shape where it is at full strength (a
        // river channel or its banks) as wet. The pits are part of that shape.
        if radius(u, v) < 0.76 && (floor as f64) < site.height(u, v) - 2.5 {
            return;
        }
        if (v - site.path(u)).abs() <= 6 {
            return;
        }
        for (pu, pv) in POOLS {
            if ((u - pu) as f64).phypot((v - pv) as f64 * 1.16) <= 9.0 {
                let top = site.top_of_pool(pu).floor() as i32;
                if floor < top {
                    out.push(Band { from: floor + 1, to: top, block: LAVA });
                }
                return;
            }
        }

        if let Some(tree) = self.tree(&site, u.div_euclid(GROVE_CELL), v.div_euclid(GROVE_CELL)) {
            let (du, dv) = (u - tree.u, v - tree.v);
            let tip = tree.root + tree.height;
            let reach = (du as f64 * 0.91).phypot(dv as f64);
            if du == 0 && dv == 0 && floor < tip {
                if floor + 1 < tip {
                    out.push(Band { from: floor + 1, to: tip - 1, block: TRUNK });
                }
                out.push(Band { from: tip, to: tip + 2, block: LEAVES });
                return;
            }
            if reach < 4.5 && floor < tip - 2 {
                if tree.fruit && (du == 1 || du == 2) && dv == 0 && floor < tip - 5 {
                    let branch = if site.dx() != 0 { BRANCH_X } else { BRANCH_Z };
                    if du == 2 {
                        out.push(Band { from: tip - 4, to: tip - 4, block: BERRIES });
                    }
                    out.push(Band { from: tip - 3, to: tip - 3, block: branch });
                    out.push(Band { from: tip - 2, to: tip + 1, block: LEAVES });
                    return;
                }
                let low = tip - 1 + i32::from(reach > 3.0);
                let high = tip + if reach < 2.0 { 2 } else { 1 };
                out.push(Band { from: low, to: high, block: LEAVES });
                return;
            }
        }

        // Blackstone boulders: 4 by 4 and two blocks tall, one 5-block cell in 23.
        let rock = hash(site.salt, u.div_euclid(5), 71933, v.div_euclid(5), 39317);
        if distance_to_pool(u, v) > 16.0 && bound(rock, 23) == 0 && u.rem_euclid(5) != 0 && v.rem_euclid(5) != 0 {
            out.push(Band { from: floor + 1, to: floor + 2, block: BLACKSTONE });
        }
    }
}
