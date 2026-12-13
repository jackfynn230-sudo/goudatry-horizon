//! Street surfaces (spec §2.1-2.2, §3.3): asphalt, lane markings, crosswalks,
//! sidewalks with curbs and the half-step slabs that let streets climb grades.
//!
//! Core streets are read straight off the road grid (`CityPlan::road_half_width`
//! on both axes), so a column knows both the road it is on and the cross street
//! it approaches. Fringe lanes and trails come from `CityPlan::street`; their
//! surfaces and the decks over water are in `super::fringe`.
//!
//! The shared helpers here ([`Line`], [`Grid`], [`grade_at`], [`facing_rot`])
//! are used by every street-side writer of this agent (lights, furniture,
//! sewer, details).

use crate::city::types::{Axis, BlockSink, CityPlan, ColumnCtx, ColumnWriter, Dir, Rot, RoadKind, StreetHit, LOT};

pub const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:gray_concrete",
    "minecraft:white_concrete",
    "minecraft:yellow_concrete",
    "minecraft:smooth_stone",
    "minecraft:polished_andesite",
    "minecraft:gravel",
    "minecraft:coarse_dirt",
    "minecraft:stone_bricks",
    "minecraft:smooth_stone_slab[type=bottom]",
    "minecraft:polished_andesite_slab[type=bottom]",
    "goudatry:gray_concrete_slab[type=bottom]",
    "goudatry:white_concrete_slab[type=bottom]",
    "goudatry:yellow_concrete_slab[type=bottom]",
];

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// The planned grade at (x, z) as (Y of the top block, half step above it), or
/// `None` where the city leaves the land. Pure in the plan, so writers that draw
/// objects across chunk borders agree with each other.
pub fn grade_at(plan: &CityPlan, x: i32, z: i32) -> Option<(i32, bool)> {
    let g = plan.grade(x, z)?;
    let doubled = (g * 2.0).round() as i64;
    Some((doubled.div_euclid(2) as i32, doubled.rem_euclid(2) == 1))
}

/// The rotation that turns a north-facing authored block to face `d`.
pub fn facing_rot(d: Dir) -> Rot {
    match d {
        Dir::North => Rot::R0,
        Dir::East => Rot::R90,
        Dir::South => Rot::R180,
        Dir::West => Rot::R270,
    }
}

/// One core road line near a column: the grid line nearest the column on `axis`,
/// whether or not a road runs on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub axis: Axis,
    pub index: i32,
    /// The road's half width, `None` when the line has no core road.
    pub hw: Option<i32>,
    /// Signed offset across the line (the column minus the centreline).
    pub d: i32,
    /// Offset along the line from the city centre.
    pub along: i32,
}

impl Line {
    pub fn of(plan: &CityPlan, axis: Axis, x: i32, z: i32) -> Self {
        let (off, along) = match axis {
            Axis::X => (x - plan.centre_x, z - plan.centre_z),
            Axis::Z => (z - plan.centre_z, x - plan.centre_x),
        };
        let index = (off + LOT / 2).div_euclid(LOT);
        Self { axis, index, hw: plan.road_half_width(axis, index), d: off - index * LOT, along }
    }

    /// On the carriageway.
    pub fn road(&self) -> bool {
        self.hw.is_some_and(|h| self.d.abs() <= h)
    }

    /// On the carriageway or its 3-block sidewalk.
    pub fn band(&self) -> bool {
        self.hw.is_some_and(|h| self.d.abs() <= h + 3)
    }

    /// How far the column is beyond the carriageway edge (`|d| - hw`); very far
    /// when the line has no road. The cross-street spacing rules of spec §5.1 read it.
    pub fn clear(&self) -> i32 {
        self.hw.map_or(1 << 20, |h| self.d.abs() - h)
    }

    /// Sidewalk column number counted out from the road: 1 curb, 2 middle, 3 facade.
    pub fn sidewalk_column(&self) -> Option<i32> {
        let c = self.clear();
        (1..=3).contains(&c).then_some(c)
    }

    /// The direction away from the centreline on this column's side.
    pub fn outward(&self) -> Dir {
        match (self.axis, self.d >= 0) {
            (Axis::X, true) => Dir::East,
            (Axis::X, false) => Dir::West,
            (Axis::Z, true) => Dir::South,
            (Axis::Z, false) => Dir::North,
        }
    }

    /// World column at signed offset `d` across and `along` along this line.
    pub fn world(&self, plan: &CityPlan, d: i32, along: i32) -> (i32, i32) {
        let off = self.index * LOT + d;
        match self.axis {
            Axis::X => (plan.centre_x + off, plan.centre_z + along),
            Axis::Z => (plan.centre_x + along, plan.centre_z + off),
        }
    }
}

/// The two core road lines nearest a column (`x`: the north-south line, `z`: the
/// east-west one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub x: Line,
    pub z: Line,
}

impl Grid {
    pub fn at(plan: &CityPlan, x: i32, z: i32) -> Self {
        Self { x: Line::of(plan, Axis::X, x, z), z: Line::of(plan, Axis::Z, x, z) }
    }

    pub fn band(&self) -> bool {
        self.x.band() || self.z.band()
    }

    /// The (road, cross street) pairs this column may belong to, the road first.
    pub fn pairs(&self) -> [(Line, Line); 2] {
        [(self.x, self.z), (self.z, self.x)]
    }

    /// The core street paint here (spec §2.1), or `None` off the street bands.
    pub fn paint(&self) -> Option<Paint> {
        let (vx, vz) = (self.x.road(), self.z.road());
        if vx || vz {
            if vx && vz {
                return Some(Paint::Asphalt);
            }
            let (line, cross) = if vx { (self.x, self.z) } else { (self.z, self.x) };
            if let Some(p) = crossing(line.d, cross.d, cross.hw, vx) {
                return Some(p);
            }
            let hw = line.hw?;
            let a = line.d.abs();
            let dash = line.along.rem_euclid(8) < 4;
            return Some(if a == 0 && dash {
                Paint::Yellow
            } else if hw >= 11 && (a == 5 || hw >= 15 && a == 11) && dash {
                Paint::White
            } else {
                Paint::Asphalt
            });
        }
        if self.band() {
            let curb = |l: &Line| l.band() && l.clear() == 1;
            return Some(if curb(&self.x) || curb(&self.z) { Paint::Curb } else { Paint::Sidewalk });
        }
        None
    }
}

/// Crosswalk paint on a road approaching a junction (spec §2.1): zebra 1-3 past
/// the cross street's edge, then on the incoming (right-hand) half a gray block
/// that erases the dash and the white stop line.
fn crossing(across: i32, along: i32, junction_hw: Option<i32>, vertical: bool) -> Option<Paint> {
    let approach = along.abs() - junction_hw?;
    if !(1..=5).contains(&approach) {
        return None;
    }
    if approach <= 3 {
        return Some(if (across.abs() + 1).rem_euclid(4) < 2 { Paint::White } else { Paint::Asphalt });
    }
    let incoming = across != 0 && ((across > 0) == (along > 0)) == vertical;
    if !incoming {
        return None;
    }
    Some(if approach == 5 { Paint::White } else { Paint::Asphalt })
}

/// A street surface block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Asphalt,
    White,
    Yellow,
    Sidewalk,
    /// The sidewalk's road-side column: a polished andesite curb line.
    Curb,
    /// An alley's edge gutter.
    Gutter,
    /// Fringe trail: gravel, or coarse dirt patches.
    Trail(bool),
}

impl Paint {
    pub fn block(self) -> &'static str {
        match self {
            Paint::Asphalt => "minecraft:gray_concrete",
            Paint::White => "minecraft:white_concrete",
            Paint::Yellow => "minecraft:yellow_concrete",
            Paint::Sidewalk => "minecraft:smooth_stone",
            Paint::Curb | Paint::Gutter => "minecraft:polished_andesite",
            Paint::Trail(false) => "minecraft:gravel",
            Paint::Trail(true) => "minecraft:coarse_dirt",
        }
    }

    /// The bottom slab that makes a half step on this surface (spec §2.2).
    pub fn slab(self) -> Option<&'static str> {
        Some(match self {
            Paint::Asphalt => "goudatry:gray_concrete_slab[type=bottom]",
            Paint::White => "goudatry:white_concrete_slab[type=bottom]",
            Paint::Yellow => "goudatry:yellow_concrete_slab[type=bottom]",
            Paint::Sidewalk => "minecraft:smooth_stone_slab[type=bottom]",
            Paint::Curb | Paint::Gutter => "minecraft:polished_andesite_slab[type=bottom]",
            Paint::Trail(_) => return None,
        })
    }
}

/// Paint for a road column the plan reports through `CityPlan::street` (fringe
/// lanes, trails, plan-core alleys, and any core column the grid misses).
pub fn hit_paint(hit: &StreetHit, x: i32, z: i32) -> Paint {
    let a = hit.across.abs();
    let hw = hit.half_width;
    match hit.kind {
        RoadKind::Trail => Paint::Trail((x ^ z).rem_euclid(5) == 0),
        RoadKind::Alley => {
            if a >= hw {
                Paint::Gutter
            } else {
                Paint::Asphalt
            }
        }
        _ if hit.sidewalk => {
            if a == hw + 1 {
                Paint::Curb
            } else {
                Paint::Sidewalk
            }
        }
        _ if hit.junction => Paint::Asphalt,
        kind => {
            let dash = hit.along.rem_euclid(8) < 4;
            if a == 0 && dash {
                Paint::Yellow
            } else if kind != RoadKind::Fringe && hw >= 11 && (a == 5 || hw >= 15 && a == 11) && dash {
                Paint::White
            } else {
                Paint::Asphalt
            }
        }
    }
}

/// What a street column is paved with, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub paint: Paint,
    /// Outside the core: a fringe lane or trail.
    pub fringe: bool,
}

/// The street surface at (x, z), or `None` off every street.
pub fn surface(plan: &CityPlan, x: i32, z: i32) -> Option<Surface> {
    if plan.in_core(x, z) {
        if let Some(paint) = Grid::at(plan, x, z).paint() {
            return Some(Surface { paint, fringe: false });
        }
    }
    let hit = plan.street(x, z)?;
    Some(Surface { paint: hit_paint(&hit, x, z), fringe: !plan.in_core(x, z) })
}

// ---------------------------------------------------------------------------
// The STREETS owner
// ---------------------------------------------------------------------------

/// Street, sidewalk, crosswalk and half-step columns, core and fringe (spec
/// §2.1-2.2, §3.3). Fringe lanes over natural water become decks.
pub struct Streets;

impl ColumnWriter for Streets {
    fn name(&self) -> &'static str {
        "streets"
    }

    fn claims(&self, plan: &CityPlan, x: i32, z: i32) -> bool {
        (plan.in_core(x, z) && Grid::at(plan, x, z).band()) || plan.street(x, z).is_some()
    }

    fn write(&self, plan: &CityPlan, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        let Some(s) = surface(plan, ctx.x, ctx.z) else { return };
        if s.fringe {
            super::fringe::write(plan, ctx, s.paint, sink);
            return;
        }
        pave(sink, ctx.x, ctx.grade, ctx.half, ctx.z, s.paint);
    }
}

/// The surface block at `grade` and, on a half step, its slab above.
pub fn pave(sink: &mut dyn BlockSink, x: i32, grade: i32, half: bool, z: i32, paint: Paint) {
    sink.set([x, grade, z], paint.block());
    if half {
        if let Some(slab) = paint.slab() {
            sink.set([x, grade + 1, z], slab);
        }
    }
}
