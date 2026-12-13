//! Dormant volcanoes (Java `EpicVolcanicRegions`): cones on an 8,192-block grid
//! with a warped radius, calderas and lava lakes, dressed in basalt, blackstone
//! and magma. The cone is part of the land (`Geography::land` adds
//! [`Volcanoes::lift`]), so drainage and far terrain see it; [`Volcanoes::at`]
//! answers what a column is (the biome source picks the volcanic biomes from
//! it); the lava lakes are `details` runs ([`Lava`]).
//!
//! **Sites.** Each 8,192-block cell has a 64% chance of a candidate cone, its
//! centre inset 2,048 to 6,143 blocks into the cell, radius 780 to 1,300 and
//! height 380 to 620. A candidate becomes a volcano only on inland mid-height
//! ground: the centre stands at Y 734 to 1,034 (old 130 to 430), and eight
//! samples 1.12 radii out are all land at Y 720 to 1,224 (old 116 to 620),
//! clear of the coast and of cloud escarpments. The
//! warp (7 and 11 lobes, at most +5.7%) keeps every cone inside its own cell,
//! so one cell lookup answers any column.
//!
//! **Shape** (Java `reshape`): a cone rising as `((1 - r) / 0.77)^1.35` over the
//! base height, a caldera bowl inside r 0.24 sinking to 0.48 of the height at
//! the centre, 13 faint radial ribs, all blended into the land over the outer
//! fifth of the radius. The lava lake is flat at 0.64 of the height, so it
//! fills the bowl's lower half and stays enclosed by the rim (0.98).
//!
//! **Grounds** (Java `material`): magma in 4 of 5 twelve-block patches inside
//! r 0.105, blackstone to r 0.27 and in 1 of 7 patches beyond, basalt to
//! r 0.94. Java left the outer ring (r 0.94 to 1) to the host ground; it is
//! reported as [`VolcanicGround::Ash`].
//!
//! **Speed.** The candidate, its radius and the warp are pure hashes, so the
//! ~95% of columns outside every candidate return after one hash and a
//! distance. Only inside a candidate is the site's eligibility (nine geography
//! samples) read, from a process-wide memo.

use std::sync::OnceLock;

use super::fmath::Portable;
use super::geography::{yf, Geography, SEA_LEVEL};
use super::landforms::{Band, Features};
use super::memo::Memo;
use super::noise::{clamp01, mix, salt, smooth};

/// Size of one volcano cell in blocks.
pub const GRID: i32 = 8192;
/// Inside this radial fraction is the caldera.
const CALDERA: f64 = 0.24;
/// Highest a cone may stand (old Y 1,300).
const TOP: f64 = yf(1_300.0);
/// The centre's land must stand in this range (old Y 130 to 430).
const CENTRE_LOW: f64 = yf(130.0);
const CENTRE_HIGH: f64 = yf(430.0);
/// The eight rim samples' land must stand in this range (old Y 116 to 620).
const RIM_LOW: f64 = yf(116.0);
const RIM_HIGH: f64 = yf(620.0);
/// Largest warp of the outline, `1 + 0.035 + 0.022`.
const MAX_WARP: f64 = 1.057;

/// What a column of a volcano is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolcanoAt {
    /// 0 at the volcano's outer edge, 1 at its crater rim (and inside it).
    pub strength: f64,
    /// Whether the column is inside the caldera.
    pub caldera: bool,
    /// The lava lake's surface (a block Y), inside the caldera. The lake fills
    /// only where the floor is below it.
    pub lava_y: Option<f64>,
    /// The ground here.
    pub ground: VolcanicGround,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolcanicGround {
    Basalt,
    Blackstone,
    /// The surface block is magma (the ground under it is basalt).
    Magma,
    /// The outer ring (r 0.94 to 1), which Java left to the host ground.
    Ash,
}

/// A candidate cone: everything but its base height is a hash.
#[derive(Clone, Copy, Debug)]
struct Cone {
    x: f64,
    z: f64,
    radius: f64,
    height: f64,
    hash: u64,
}

/// The volcanoes of one world: salts only, cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct Volcanoes {
    seed: u64,
    salt: u64,
}

/// Eligible sites' base heights (`None`: not a volcano), keyed by world salt
/// and cell. Shared by every world; entries are pure, so eviction is harmless.
fn sites() -> &'static Memo<(u64, i64, i64), Option<f64>> {
    static SITES: OnceLock<Memo<(u64, i64, i64), Option<f64>>> = OnceLock::new();
    SITES.get_or_init(|| Memo::new(4096))
}

fn pick(h: u64, n: u64) -> u64 {
    h % n
}

impl Volcanoes {
    pub fn new(seed: u64) -> Self {
        Self { seed, salt: salt(seed, 0x564F_4C43_414E_4F) } // "VOLCANO"
    }

    /// The candidate cone of cell (cx, cz), if the cell rolls one (64%).
    fn candidate(&self, cx: i64, cz: i64) -> Option<Cone> {
        let h = mix(
            self.salt ^ (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
        );
        if pick(h, 100) >= 64 {
            return None;
        }
        let grid = GRID as i64;
        let x = cx * grid + 2048 + pick(mix(h ^ 11), 4096) as i64;
        let z = cz * grid + 2048 + pick(mix(h ^ 23), 4096) as i64;
        Some(Cone {
            x: x as f64,
            z: z as f64,
            radius: (780 + pick(mix(h ^ 31), 521)) as f64,
            height: (380 + pick(mix(h ^ 43), 241)) as f64,
            hash: h,
        })
    }

    /// The candidate's base height, if it is a volcano: inland, mid-height,
    /// clear of the coast and the cloud escarpments.
    fn base(&self, cx: i64, cz: i64, c: &Cone) -> Option<f64> {
        sites().get_or_compute((self.salt, cx, cz), || {
            let geo = Geography::new(self.seed);
            let base = geo.uplands(c.x, c.z)?;
            if !(CENTRE_LOW..=CENTRE_HIGH).contains(&base) {
                return None;
            }
            let edge = (c.radius * 1.12).ceil();
            for (ex, ez) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                let y = geo.uplands(c.x + ex * edge, c.z + ez * edge)?;
                if !(RIM_LOW..=RIM_HIGH).contains(&y) {
                    return None;
                }
            }
            Some(base)
        })
    }

    /// The volcano over (x, z): the cone, its base height, the radial
    /// fraction `r` (< 1) through the warped outline, and the angle.
    fn find(&self, x: f64, z: f64) -> Option<(Cone, f64, f64, f64)> {
        let grid = GRID as f64;
        let (cx, cz) = ((x / grid).floor() as i64, (z / grid).floor() as i64);
        let c = self.candidate(cx, cz)?;
        let (dx, dz) = (x - c.x, z - c.z);
        let d2 = dx * dx + dz * dz;
        let reach = c.radius * MAX_WARP;
        if d2 >= reach * reach {
            return None;
        }
        let angle = dz.patan2(dx);
        let warped = 1.0 + 0.035 * (angle * 7.0 + (c.hash & 255) as f64 * 0.025).psin() + 0.022 * (angle * 11.0).pcos();
        let r = d2.sqrt() / (c.radius * warped);
        if r >= 1.0 {
            return None;
        }
        let base = self.base(cx, cz, &c)?;
        Some((c, base, r, angle))
    }

    /// Height added to the land at (x, z) by a cone, given the land there.
    /// The result stays within sea level + 1 and Y 1,904 (old 1,300).
    pub fn lift(&self, x: f64, z: f64, land_y: f64) -> f64 {
        let Some((c, base, r, angle)) = self.find(x, z) else { return 0.0 };
        let blend = smooth(clamp01((1.0 - r) / 0.20));
        if blend < 1e-5 {
            return 0.0;
        }
        let cone = clamp01((1.0 - r) / 0.77).ppow(1.35);
        let bowl = 0.52 * (1.0 - smooth(clamp01(r / CALDERA)));
        let ribs = 0.025 * (angle * 13.0 + (c.hash & 63) as f64).psin() * smooth(clamp01(r / 0.35)) * (1.0 - r);
        let target = base + c.height * (cone - bowl + ribs);
        let top = (land_y + (target - land_y) * blend).clamp(SEA_LEVEL as f64 + 1.0, TOP);
        top - land_y
    }

    /// The volcano at (x, z), if any. One hash and a distance outside the
    /// candidate cones; a memo lookup inside them.
    pub fn at(&self, x: f64, z: f64) -> Option<VolcanoAt> {
        let (c, base, r, _) = self.find(x, z)?;
        let caldera = r < CALDERA;
        Some(VolcanoAt {
            strength: clamp01((1.0 - r) / (1.0 - CALDERA)),
            caldera,
            lava_y: caldera.then(|| (base + c.height * 0.64).floor()),
            ground: ground(&c, r, x, z),
        })
    }
}

/// Java `material`: magma near the vent, blackstone round the caldera and in
/// scattered twelve-block patches, basalt beyond.
fn ground(c: &Cone, r: f64, x: f64, z: f64) -> VolcanicGround {
    if r > 0.94 {
        return VolcanicGround::Ash;
    }
    let (px, pz) = ((x.floor() as i64).div_euclid(12), (z.floor() as i64).div_euclid(12));
    let patch = mix(c.hash ^ (px as u64).wrapping_mul(31_337) ^ (pz as u64).wrapping_mul(9_973));
    if r < 0.105 && pick(patch, 5) != 0 {
        VolcanicGround::Magma
    } else if r < 0.27 || pick(patch, 7) == 0 {
        VolcanicGround::Blackstone
    } else {
        VolcanicGround::Basalt
    }
}

/// The lava lakes, as a landform: a flat `minecraft:lava` run from just over
/// the caldera floor up to the lake's level, inside calderas only.
pub struct Lava {
    host: Geography,
}

impl Lava {
    pub fn new(_seed: u64, host: Geography) -> Self {
        Self { host }
    }
}

/// Every block `details` may name.
pub const DECOR_BLOCKS: &[&str] = &["minecraft:lava"];

impl Features for Lava {
    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(lava) = self.host.volcanoes.at(x as f64, z as f64).and_then(|v| v.lava_y) else { return };
        let top = lava as i32;
        if floor < top {
            out.push(Band { from: floor + 1, to: top, block: "minecraft:lava" });
        }
    }
}
