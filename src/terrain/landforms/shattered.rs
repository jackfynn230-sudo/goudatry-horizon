//! Shattered Highlands: broken erosion plateaus with a deep trunk gorge,
//! hanging tributary valleys and stepped benches (Java
//! `EpicShatteredHighlands`).
//!
//! Provinces are the `Shattered` family of the shared six-family region layout
//! ([`super::thermal::RegionLayout`]): about one slot in six on a 12,288-block
//! grid, on dry land between Y 734 and 1,324 (old 130 and 720). Each is an ellipse 1,450-1,750
//! blocks in radius (0.85 of that north to south) that owns columns inside 90%
//! of it and fades into the land over its outer 15% and away from riparian
//! banks.
//!
//! The plateau stands 175 blocks over the province base (its centre height,
//! clamped to Y 779-1,064, old 175-460), tilted along a seeded axis and folded by +/-18 and
//! +/-10 block swells, broken into 20-block benches with 4-block steps. A
//! meandering trunk gorge up to 235 blocks deep runs along the axis through the
//! middle 68% of the province (fading out over the next 22%), 64 blocks wide at
//! the floor and opening over 80 more. Two hanging tributary valleys cross it
//! at about 36 and 39 degrees, up to 78 blocks deep and 36 blocks wide at the
//! floor. Gorge walls are fluted by gullies up to 9 blocks deep. A cut column
//! carries the gorge depth as its ravine strength (0..1).
//!
//! Gentle slopes are grassy soil, moderate slopes in the valleys scree, and
//! everything steeper banded bare rock.
//!
//! **Shapes and decoration.** Two natural rock bridges span the trunk gorge at
//! 380 blocks before and 320 blocks past the centre along the axis, square to
//! it: 300 blocks long (half-span 150) and 30-38 wide, their decks running
//! straight from the ground at one end to the ground at the other, humped 8
//! blocks over the middle 70% and roughened by 0-3 block steps in 6-block
//! cells. Under the deck hangs a 20-block keel that deepens towards the ends
//! (130 x |t|^1.7 more) and over the last 12% drops into the ground as
//! abutments. They are `solids`, so the surface rules dress them like the
//! plateau. Three caverns sit 118 blocks off the gorge line (at -190, 0 and
//! 190 along it), 35 blocks under the ground over their centres: domed rooms
//! 47 blocks in radius and up to 55 tall, linked in a chain by tunnels 20
//! blocks across that run 19 blocks under the rooms' centres (`voids`; flooded
//! when under the sea). `details` adds boulders on gentle ground (one 64-block
//! cell in three, a 5-block diamond up to 5 blocks high) and one fern or
//! short grass in 29 soil columns outside the deep valleys, never where a
//! cavern opens the surface.
//!
//! **No banded shells.** The Java lined each cavern (7 blocks thicker than the
//! room) and tunnel (14 blocks from its line) with banded rock (`rock(y)`:
//! calcite, andesite, tuff and stone on an 88-block period), clamped to the
//! column's floor, as `details` runs under its voids. They stay out here on
//! purpose: every province column's biome already fills with that same banded
//! rock from the surface down 512 blocks (`tools/gen_terrain_data.py`,
//! `shattered_highlands` `rock`), and vanilla counts that depth down from the
//! nearest air above, so cavern and tunnel walls, floors and ceilings already
//! show the bands. A shell run, on the other hand, is written over whatever
//! is there: it would refill the rooms unless split around every void, plug
//! the cave tunnels (`super::super::caves`) it crosses, and replace the soil
//! and scree surface where it meets the ground, on the gorge flanks above
//! the caverns.

use super::super::density::floor_top;
use super::super::fmath::Portable;
use super::super::geography::Geography;
use super::super::memo::Memo;
use super::super::noise::mix;
use super::super::Sample;
use super::fungal::{column_hash, plain, round, run, wmul};
use super::thermal::{Family, RegionLayout, Site};
use super::{bound, dry, key, smooth, Band};

/// `rock`: banded calcite, andesite, tuff and stone; `soil`: grass over dirt;
/// `scree`: gravel slopes in the valleys.
pub const MATERIALS: &[&str] = &["rock", "soil", "scree"];
const ROCK: u8 = 0;
const SOIL: u8 = 1;
const SCREE: u8 = 2;

/// Deepest cut of the trunk gorge, in blocks.
const GORGE: f64 = 235.0;

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub region: Site,
    pub height: f64,
    /// Depth of the valley cut here.
    pub cut: f64,
    pub slope: f64,
}

/// A rock bridge over the gorge, centred at (x, z), its span along `angle`;
/// `left_y` and `right_y` are the ground at its two ends.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    pub x: i32,
    pub z: i32,
    pub half_span: i32,
    pub width: i32,
    pub angle: f64,
    pub left_y: i32,
    pub right_y: i32,
    pub salt: u64,
}

/// A domed cavern centred at (x, y, z), `radius` across and `ry` high.
#[derive(Clone, Copy, Debug)]
pub struct Cavern {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub radius: i32,
    pub ry: i32,
}

/// A province's bridges and its chain of caverns.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub bridges: [Bridge; 2],
    pub caverns: [Cavern; 3],
}

pub struct ShatteredHighlands {
    seed: u64,
    host: Geography,
    layout: RegionLayout,
    features: Memo<(i32, i32), Layout>,
}

impl ShatteredHighlands {
    pub fn new(seed: u64, host: Geography) -> Self {
        Self { seed, host, layout: RegionLayout::new(seed, host), features: Memo::new(64) }
    }

    pub fn region(&self, x: i32, z: i32) -> Option<Site> {
        self.layout.at(Family::Shattered, x, z)
    }

    pub fn owns(&self, x: i32, z: i32) -> bool {
        self.region(x, z).is_some_and(|r| RegionLayout::radial(&r, x, z) < 0.9)
    }

    /// The trunk gorge's centre line, across the axis, at `u` along it.
    pub fn bend(u: f64) -> f64 {
        32.0 * (u / 180.0).psin() + 18.0 * (u / 71.0).psin()
    }

    /// Ground height and valley cut at (x, z).
    fn land(r: &Site, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = ((x - r.x) as f64, (z - r.z) as f64);
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
        let radius = r.radius as f64;
        let fold = u * 0.035 + w * 0.025 + 18.0 * (u / 350.0).psin() + 10.0 * (w / 240.0).pcos();
        let bench = (fold / 20.0).floor() * 20.0;
        let within = fold - bench;
        let plateau = r.base as f64 + 175.0 + bench + 4.0 * smooth(within / 20.0);
        let mut cut = GORGE
            * (1.0 - smooth(((w - Self::bend(u)).abs() - 32.0) / 80.0))
            * (1.0 - smooth((u.abs() - radius * 0.68) / (radius * 0.22)));
        // Hanging tributaries: shallower valleys crossing the trunk gorge.
        for angle in [-0.63_f64, 0.68] {
            let (ca, sa) = (angle.pcos(), angle.psin());
            let a = u * ca + w * sa;
            let b = -u * sa + w * ca;
            let upper = 78.0
                * (1.0 - smooth(((b - 25.0 * (a / 210.0).psin()).abs() - 18.0) / 52.0))
                * (1.0 - smooth((a.abs() - radius * 0.60) / (radius * 0.25)));
            cut = cut.max(upper);
        }
        let gullies =
            ((u + 17.0 * (w / 80.0).psin()) / 33.0).psin().max(0.0).powi(6) * 9.0 * (cut / 80.0).min(1.0);
        let height = plateau - cut - gullies + 2.0 * (x as f64 / 47.0).psin() * (z as f64 / 39.0).pcos();
        (height, cut)
    }

    pub fn profile(&self, x: i32, z: i32) -> Option<Profile> {
        let r = self.region(x, z)?;
        let (height, cut) = Self::land(&r, x, z);
        let slope = (Self::land(&r, x + 2, z).0 - height).abs().max((Self::land(&r, x, z + 2).0 - height).abs()) / 2.0;
        Some(Profile { region: r, height, cut, slope })
    }

    pub fn reshape(&self, s: Sample, x: i32, z: i32) -> Sample {
        if s.ocean() || s.water_depth() > 0.0 {
            return s;
        }
        let Some(p) = self.profile(x, z) else { return s };
        let fade = smooth((1.0 - RegionLayout::radial(&p.region, x, z)) / 0.15) * (1.0 - smooth(s.riparian / 0.45));
        let y = s.floor_y + (p.height - s.floor_y) * fade;
        let mut out = dry(&s, y);
        out.sediment = s.sediment;
        out.ravine = p.cut / GORGE;
        out
    }

    pub fn material(&self, s: &Sample, x: i32, z: i32) -> Option<u8> {
        if s.ocean() || s.water_depth() > 0.0 {
            return None;
        }
        let p = self.profile(x, z)?;
        if RegionLayout::radial(&p.region, x, z) >= 0.9 {
            return None;
        }
        Some(if p.slope < 0.6 {
            SOIL
        } else if p.slope < 1.8 && p.cut > 30.0 {
            SCREE
        } else {
            ROCK
        })
    }

    /// The top block of this region's ground at (x, z) over the plain
    /// geography (Java `floor(x, z)`).
    fn ground(&self, x: i32, z: i32) -> i32 {
        floor_top(&self.reshape(plain(&self.host, x, z), x, z)) - 1
    }

    /// The world column at (u along, w across) a province's axis.
    fn world(r: &Site, u: f64, w: f64) -> (i32, i32) {
        let (co, si) = (r.angle.pcos(), r.angle.psin());
        (r.x + round(u * co - w * si), r.z + round(u * si + w * co))
    }

    /// A province's bridges and caverns.
    pub fn features(&self, r: &Site) -> Layout {
        self.features.get_or_compute(key(r.x, r.z), || {
            let bridges = [-380, 320].map(|u| {
                let (x, z) = Self::world(r, u as f64, Self::bend(u as f64));
                let angle = r.angle + std::f64::consts::PI / 2.0;
                let half = 150;
                let (ex, ez) = (round(angle.pcos() * half as f64), round(angle.psin() * half as f64));
                Bridge {
                    x,
                    z,
                    half_span: half,
                    width: 17,
                    angle,
                    left_y: self.ground(x - ex, z - ez),
                    right_y: self.ground(x + ex, z + ez),
                    salt: mix(r.salt ^ (u as i64).wrapping_mul(3329) as u64),
                }
            });
            let caverns = [-190, 0, 190].map(|u| {
                let (x, z) = Self::world(r, u as f64, Self::bend(u as f64) + 118.0);
                Cavern { x, y: self.ground(x, z) - 35, z, radius: 47, ry: 27 }
            });
            Layout { bridges, caverns }
        })
    }

    /// Java `bridgeTop`: the deck at `t` (-1..1) along the span.
    pub fn bridge_top(b: &Bridge, t: f64) -> i32 {
        round(
            b.left_y as f64
                + (b.right_y - b.left_y) as f64 * (t + 1.0) / 2.0
                + 8.0 * (1.0 - smooth((t.abs() - 0.70) / 0.30)),
        )
    }

    /// Height and distance of the tunnel from cavern `a` to `b` at (x, z).
    fn tunnel(a: &Cavern, b: &Cavern, x: i32, z: i32) -> Option<(f64, f64)> {
        let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
        let (px, pz) = ((x - a.x) as f64, (z - a.z) as f64);
        let u = (px * dx + pz * dz) / (dx * dx + dz * dz);
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let (ox, oz) = (px - u * dx, pz - u * dz);
        let d = (ox * ox + oz * oz).sqrt();
        (d <= 14.0).then_some((a.y as f64 - 19.0 + u * (b.y - a.y) as f64, d))
    }

    /// The cavern and tunnel air runs of column (x, z) (inclusive).
    fn cave_runs(l: &Layout, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        for c in &l.caverns {
            let r = c.radius as f64;
            let q = ((x - c.x) as f64 / r).powi(2) + ((z - c.z) as f64 / r).powi(2);
            if q < 1.0 {
                let span = (c.ry as f64 * (1.0 - q).sqrt()) as i32;
                out.push((c.y - span, c.y + span));
            }
        }
        for pair in l.caverns.windows(2) {
            if let Some((y, d)) = Self::tunnel(&pair[0], &pair[1], x, z) {
                if d < 10.0 {
                    let (y, span) = (round(y), (100.0 - d * d).sqrt() as i32);
                    out.push((y - span, y + span));
                }
            }
        }
    }
}

const STONE: &str = "minecraft:stone";
const FERN: &str = "minecraft:fern";
const SHORT_GRASS: &str = "minecraft:short_grass";

/// Every block `details` may name (see `super::Band`).
pub const DECOR_BLOCKS: &[&str] = &[STONE, FERN, SHORT_GRASS];

impl super::Features for ShatteredHighlands {
    fn solids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let Some(r) = self.region(x, z) else { return };
        if RegionLayout::radial(&r, x, z) >= 0.9 {
            return;
        }
        for b in &self.features(&r).bridges {
            let (dx, dz) = ((x - b.x) as f64, (z - b.z) as f64);
            let (co, si) = (b.angle.pcos(), b.angle.psin());
            let (u, w) = (dx * co + dz * si, -dx * si + dz * co);
            let t = u / b.half_span as f64;
            let width = b.width as f64 + 2.0 * (u / 19.0).psin();
            if t.abs() >= 1.0 || w.abs() > width {
                continue;
            }
            let step = mix(b.salt ^ wmul(x.div_euclid(6), 3329) ^ wmul(z.div_euclid(6), 7927));
            let top = Self::bridge_top(b, t) + (bound(step, 4) as f64 * (1.0 - smooth((t.abs() - 0.8) / 0.2))) as i32;
            let mut bottom = top - 20 - (130.0 * t.abs().ppow(1.7)) as i32;
            if t.abs() > 0.88 {
                // The abutments reach down into the ground at the ends.
                bottom = bottom.min(self.ground(x, z) - 4);
            }
            out.push((bottom, top));
        }
    }

    fn voids(&self, x: i32, z: i32, out: &mut Vec<(i32, i32)>) {
        let Some(r) = self.region(x, z) else { return };
        if RegionLayout::radial(&r, x, z) >= 0.9 {
            return;
        }
        Self::cave_runs(&self.features(&r), x, z, out);
    }

    fn details(&self, x: i32, z: i32, floor: i32, out: &mut Vec<Band>) {
        let Some(r) = self.region(x, z) else { return };
        if RegionLayout::radial(&r, x, z) >= 0.9 {
            return;
        }
        // Where a cavern breaks through the surface there is nothing to stand on.
        let mut caves = Vec::new();
        Self::cave_runs(&self.features(&r), x, z, &mut caves);
        if caves.iter().any(|&(lo, hi)| lo <= floor && floor <= hi) {
            return;
        }
        let Some(p) = self.profile(x, z) else { return };
        let h = column_hash(self.seed, x, z);
        if p.slope < 0.6 && p.cut < 100.0 && bound(h, 29) == 0 {
            run(out, floor + 1, floor + 2, if h & 1 == 0 { FERN } else { SHORT_GRASS });
        }
        for gx in (x - 5).div_euclid(64)..=(x + 5).div_euclid(64) {
            for gz in (z - 5).div_euclid(64)..=(z + 5).div_euclid(64) {
                let a = mix(r.salt ^ mix(wmul(gx, 1297)) ^ mix(wmul(gz, 7879)));
                let cx = gx * 64 + 20 + bound(a, 24) as i32;
                let cz = gz * 64 + 20 + bound(a >> 27, 24) as i32;
                let q = ((x - cx).abs() + (z - cz).abs()) as f64 / 5.0;
                if q >= 1.0 || bound(a, 3) != 0 {
                    continue;
                }
                if self.profile(cx, cz).is_none_or(|root| root.slope > 0.8) || (self.ground(cx, cz) - floor).abs() > 2 {
                    continue;
                }
                let height = ((3 + bound(a >> 39, 3)) as f64 * (1.0 - q)) as i32;
                run(out, floor + 1, floor + 1 + height, STONE);
            }
        }
    }
}
