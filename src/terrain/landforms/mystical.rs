//! Mystical pools (Java `EpicMysticalLandforms`): contained freshwater pools in
//! the cosmic, frontier and starfall provinces. Applied after every region in
//! the chain, as Java's `pools` was.
//!
//! The Java class had two halves. Its province relief (rolling hills,
//! shoulders, grain and embedded 6-13 block boulders per theme, faded out near
//! each province's landmark) is already part of the regions' own reshapes:
//! `cosmic::relief` and `cosmic::boulder` (Tempest, Drift, Eclipse, Aurora,
//! Cometveil and Resonant; `frontier.rs` uses them too) and `starfall.rs`'s own
//! Starfall relief. This module holds the other half, the pools.
//!
//! **Sites.** One candidate chunk per 128-block cell (8 by 8 chunks), picked by
//! a seeded hash, so about one chunk in 64. Its pool is centred on the chunk's
//! middle (x 8, z 8), and the whole pool, banks included, fits inside that
//! chunk. The candidate gets a pool only inside a province, 125 blocks or more
//! from its centre (the landmark) and inside 78% of its radius:
//!
//! | Province | Theme | Half-axes | Depth |
//! |---|---|---|---|
//! | Starfall Basin | Starfall | 7.4 by 7.1 | 5 |
//! | Tempest Crown | Tempest | 7.4 by 5.4 | 6 |
//! | Eclipse Gardens | Eclipse | 7.4 by 7.1 | 3 |
//! | Aurora Reach | Aurora | 7.4 by 5.4 | 5 |
//! | Cometveil Tundra | Cometveil | 7.4 by 5.4 | 3 |
//! | Resonant Wilds | Resonant | 7.4 by 7.1 | 3 |
//!
//! The half-axes swap on half the sites. Violet Drift gets none: its suspended
//! terraces hold lakes already, and the Java kept the ground under them clear.
//! Every column inside the ellipse must be dry land off any riparian band
//! (0.15 or less), the ground may vary by at most 9 blocks, and the lowest
//! column must stand 24 blocks or more above the sea. The water sits one block
//! under that lowest column, so a pool never needs a dam.
//!
//! **Shape.** Inside 68% of the ellipse the floor sinks to the pool's depth at
//! the centre (smoothstep, at least 1 block at the edge), under water at the
//! pool level. From 68% out to the ellipse the bank rises from one block over
//! the water back to the ground. A pool column carries its water as a lake
//! surface over its floor, so `super::super::water` fills it, the biome source
//! marks it as river water (with its bed) and the density function sinks the
//! floor; far terrain shows it too. No `details`.
//!
//! **Approximation.** The Java site check read the whole unpooled column chain.
//! Here a pool reads the river-carved ground through its own copy of the
//! drainage (pure in the seed, like the world's), then the Starfall, Cosmic and
//! Frontier reshapes in the chain order. No earlier region claims a province's
//! ground; a later one (Moonwake to Mirrorglass) reshaping a pool's columns
//! would not be seen by the site check.

use super::super::drainage::Drainage;
use super::super::fmath::Portable;
use super::super::geography::{Geography, SEA_LEVEL};
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::cosmic::{self, CosmicRegions};
use super::frontier::{self, FrontierRegions};
use super::fungal::wmul;
use super::smooth;

/// Java `EpicMysticalLandforms.Theme`: the province a pool sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Starfall,
    Tempest,
    Drift,
    Eclipse,
    Aurora,
    Cometveil,
    Resonant,
}

/// One contained pool: centred on (x, z), half-axes `rx` by `rz`, its water
/// surface at `level` (water fills y < `level`) and `depth` blocks deep at the
/// centre.
#[derive(Clone, Copy, Debug)]
pub struct Basin {
    pub x: i32,
    pub z: i32,
    pub rx: f64,
    pub rz: f64,
    pub level: i32,
    pub depth: i32,
}

impl Basin {
    /// Distance from the centre: 1 at the ellipse.
    pub fn radius(&self, x: i32, z: i32) -> f64 {
        ((x - self.x) as f64 / self.rx).phypot((z - self.z) as f64 / self.rz)
    }

    /// The column at (x, z) with this pool cut into it.
    fn column(&self, s: Sample, x: i32, z: i32) -> Sample {
        let radius = self.radius(x, z);
        if radius >= 1.0 {
            return s;
        }
        let level = self.level as f64;
        if radius < 0.68 {
            let sink = ((self.depth as f64 * (1.0 - smooth(radius / 0.68))).round() as i32).max(1);
            return with_water(s, level - sink as f64, level);
        }
        let floor = level + 1.0 + (s.floor_y - level - 1.0) * smooth((radius - 0.68) / 0.32);
        with_water(s, floor, floor)
    }
}

/// Java `withWater`: the column with its floor at `floor` and still water up to
/// `level` over it (none when `level` is not above the floor). The river
/// bookkeeping of the column stays.
fn with_water(s: Sample, floor: f64, level: f64) -> Sample {
    let mut out = s;
    out.base.surface_y = floor;
    out.base.ocean = false;
    out.floor_y = floor;
    out.lake = level - floor > 0.0;
    out.water_y = (level.floor() > floor.floor()).then_some(level);
    out
}

/// The river-carved column at (x, z) before any region, as `World::carved`,
/// through a region's own copy of the drainage (pure in the seed, like the
/// world's).
pub(crate) fn carved(host: &Geography, drainage: &Drainage, x: i32, z: i32) -> Sample {
    let (fx, fz) = (x as f64, z as f64);
    let base = host.column(fx, fz);
    if base.ocean {
        return Sample {
            base,
            floor_y: base.surface_y,
            water_y: Some(SEA_LEVEL as f64),
            river: 0.0,
            lake: false,
            sediment: 0.0,
            delta: false,
            riparian: 0.0,
            ravine: 0.0,
            falling_from: None,
        };
    }
    let s = drainage.shape(fx, fz, base.surface_y);
    Sample {
        base,
        floor_y: s.floor_y,
        water_y: s.water_y,
        river: s.river,
        lake: s.lake,
        sediment: s.sediment,
        delta: s.delta,
        riparian: s.riparian,
        ravine: s.ravine,
        falling_from: s.falling_from,
    }
}

pub struct MysticalPools {
    seed: u64,
    host: Geography,
    /// The Frontier regions, which hold the Cosmic regions, which hold the
    /// Starfall basins.
    frontier: FrontierRegions,
    /// The world's rivers and lakes, for the ground under a pool site.
    drainage: Drainage,
    /// The pool of each candidate chunk, by chunk.
    basins: Memo<(i32, i32), Option<Basin>>,
}

impl MysticalPools {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self {
            seed,
            host,
            frontier: FrontierRegions::new(seed, host),
            drainage: Drainage::new(seed, host),
            basins: Memo::new(512),
        }
    }

    fn cosmic(&self) -> &CosmicRegions {
        self.frontier.cosmic()
    }

    /// The pool of the chunk holding (x, z), if that chunk is its cell's
    /// candidate and the site suits one.
    pub fn basin(&self, x: i32, z: i32) -> Option<Basin> {
        let (chunk_x, chunk_z) = (x.div_euclid(16), z.div_euclid(16));
        let (cell_x, cell_z) = (chunk_x.div_euclid(8), chunk_z.div_euclid(8));
        let hash = mix(self.seed ^ 0x5441_524E_504F_4F4C ^ wmul(cell_x, 83_177) ^ wmul(cell_z, 17_939));
        if chunk_x.rem_euclid(8) != (hash & 7) as i32 || chunk_z.rem_euclid(8) != ((hash >> 3) & 7) as i32 {
            return None;
        }
        self.basins.get_or_compute((chunk_x, chunk_z), || self.plan(chunk_x * 16 + 8, chunk_z * 16 + 8, hash))
    }

    /// The column after every region, with a pool cut in where one lies.
    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        match self.basin(x, z) {
            Some(b) => b.column(s, x, z),
            None => s,
        }
    }

    fn plan(&self, x: i32, z: i32, hash: u64) -> Option<Basin> {
        let theme = self.theme(x, z)?;
        let (mut rx, mut rz) = (
            7.4,
            match theme {
                Theme::Starfall | Theme::Eclipse | Theme::Resonant => 7.1,
                Theme::Tempest | Theme::Drift | Theme::Aurora | Theme::Cometveil => 5.4,
            },
        );
        if hash & 64 != 0 {
            std::mem::swap(&mut rx, &mut rz);
        }
        let depth = match theme {
            Theme::Eclipse | Theme::Resonant | Theme::Cometveil => 3,
            Theme::Starfall | Theme::Drift | Theme::Aurora => 5,
            Theme::Tempest => 6,
        };
        let footprint = Basin { x, z, rx, rz, level: 0, depth };
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        for px in x - 7..=x + 7 {
            for pz in z - 7..=z + 7 {
                if footprint.radius(px, pz) >= 1.0 {
                    continue;
                }
                let c = self.unpooled(px, pz);
                if c.ocean() || c.water_depth() > 0.0 || c.riparian > 0.15 {
                    return None;
                }
                min = min.min(c.floor_y);
                max = max.max(c.floor_y);
                if max - min > 9.0 {
                    return None;
                }
            }
        }
        if min < (SEA_LEVEL + 24) as f64 {
            return None;
        }
        // Lower than the original rim everywhere, so a pool never needs a dam.
        Some(Basin { level: min.floor() as i32 - 1, ..footprint })
    }

    /// The province theme of a pool site at (x, z), if it may hold one: inside
    /// 78% of the province and 125 blocks or more from its centre.
    pub fn theme(&self, x: i32, z: i32) -> Option<Theme> {
        let clear =
            |cx: i32, cz: i32, radial: f64| radial < 0.78 && ((x - cx) as f64).phypot((z - cz) as f64) >= 125.0;
        if let Some(r) = self.frontier.at(x, z) {
            if !clear(r.x, r.z, r.radial(x, z)) {
                return None;
            }
            return Some(match r.kind {
                frontier::Kind::Cometveil => Theme::Cometveil,
                frontier::Kind::Resonant => Theme::Resonant,
            });
        }
        if let Some(r) = self.cosmic().at(x, z) {
            if !clear(r.x, r.z, r.radial(x, z)) {
                return None;
            }
            return match r.kind {
                cosmic::Kind::Tempest => Some(Theme::Tempest),
                // Violet Drift already has large suspended lakes; keep the
                // ground under its terrace routes.
                cosmic::Kind::Drift => None,
                cosmic::Kind::Eclipse => Some(Theme::Eclipse),
                cosmic::Kind::Aurora => Some(Theme::Aurora),
            };
        }
        let r = self.cosmic().starfall().region(x, z)?;
        clear(r.x, r.z, r.radial(x, z)).then_some(Theme::Starfall)
    }

    /// The column at (x, z) before any pool: carved, then the Starfall, Cosmic
    /// and Frontier reshapes (the only regions that own a pool site's ground).
    fn unpooled(&self, x: i32, z: i32) -> Sample {
        let s = carved(&self.host, &self.drainage, x, z);
        let s = self.cosmic().starfall().reshape(s, x, z);
        let s = self.cosmic().reshape(s, x, z);
        self.frontier.reshape(s, x, z)
    }
}

/// Every block `details` may name. The pools have no decoration.
pub const DECOR_BLOCKS: &[&str] = &[];

impl super::Features for MysticalPools {}
