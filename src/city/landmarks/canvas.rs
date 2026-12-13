//! The landmarks' shared drawing kit.
//!
//! Landmarks are big, so each one draws its whole block plan **once** per city
//! (and per landmark) into a [`Canvas`] in its local frame, which compresses to a
//! [`Model`]: run-length columns over the local bounding box. The model is cached
//! ([`cached`]); a chunk then writes only its own columns ([`Model::write_column`]),
//! turning each block by the frame's rotation.
//!
//! Conventions: a **rise** is a height above the landmark's `base_y` (the pad's
//! top surface block is rise 0). Local +Z is the authored front. Blocks are
//! authored facing their local direction and turned at write time, so every
//! rotatable string only needs its north-facing form listed in a `BLOCKS`.
//!
//! The canvas also does two chores Java did by hand:
//! - **Connections.** Iron bars and fences are drawn plain and get their
//!   `north/east/south/west` sides from their neighbours when the canvas finishes
//!   (structure writes do no shape updates).
//! - **Block entities.** Barrels and storage-furniture anchors get their block
//!   entity tag when written.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use mod_api::{Compound, Tag};

use crate::city::blocks::{self, Blk};
use crate::city::types::{BlockSink, CityPlan, ColumnCtx, Dir, Frame, Landmark, LandmarkReservation, Plot, Rot};
use crate::terrain::memo::Memo;

/// One vertical run of a block in a model column (rises inclusive).
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub r0: i16,
    pub r1: i16,
    pub blk: Blk,
    /// The block needs a block entity (barrel, storage furniture anchor).
    pub be: Option<&'static str>,
}

/// An entity to spawn with the chunk holding its column.
#[derive(Clone, Debug)]
pub struct Spawn {
    pub lx: i32,
    pub lz: i32,
    pub rise: i32,
    pub id: &'static str,
    pub tag: &'static str,
}

/// A landmark's finished block plan.
pub struct Model {
    min_x: i32,
    min_z: i32,
    w: i32,
    d: i32,
    cols: Vec<Box<[Run]>>,
    spawns: Vec<Spawn>,
    /// The first unlisted block name met while drawing (reported on every write).
    missing: Option<String>,
}

impl Model {
    pub fn column(&self, lx: i32, lz: i32) -> &[Run] {
        let (i, k) = (lx - self.min_x, lz - self.min_z);
        if i < 0 || k < 0 || i >= self.w || k >= self.d {
            return &[];
        }
        &self.cols[(i + self.w * k) as usize]
    }

    /// Writes world column (ctx.x, ctx.z): the model column under it, turned by
    /// the frame, at `base_y`. A ground-only column (nothing above rise 1) follows
    /// the plan's grade where it has one, so an apron the plan core ramps inside the
    /// reservation keeps its paving on the ground.
    pub fn write_column(&self, plan: &CityPlan, frame: &Frame, base_y: i32, ctx: &ColumnCtx, sink: &mut dyn BlockSink) {
        if let Some(m) = &self.missing {
            sink.unlisted(m);
        }
        let (lx, lz) = frame.to_local(ctx.x, ctx.z);
        let runs = self.column(lx, lz);
        let mut y0 = base_y;
        if runs.iter().all(|r| r.r1 <= 1) {
            if let Some(g) = plan.grade(ctx.x, ctx.z) {
                y0 = g.floor() as i32;
            }
        }
        for run in runs {
            let b = run.blk.rotated(frame.rot);
            for r in run.r0..=run.r1 {
                let pos = [ctx.x, y0 + r as i32, ctx.z];
                match run.be {
                    Some(id) => sink.set_be(pos, b.name(), be_tag(id)),
                    None => sink.put(pos, b),
                }
            }
        }
        for s in self.spawns.iter().filter(|s| s.lx == lx && s.lz == lz) {
            sink.spawn(spawn_tag(s, ctx.x, base_y + s.rise, ctx.z));
        }
    }
}

fn be_tag(id: &'static str) -> Compound {
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(id.into()));
    c
}

fn spawn_tag(s: &Spawn, x: i32, y: i32, z: i32) -> Compound {
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(s.id.into()));
    let pos = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
    c.insert("Pos".into(), Tag::List(pos.iter().map(|v| Tag::Double(v.to_bits())).collect()));
    c.insert("PersistenceRequired".into(), Tag::Byte(1));
    c.insert("Tags".into(), Tag::List(vec![Tag::String(s.tag.into())]));
    c.insert("horizon:finalize".into(), Tag::Byte(1));
    c
}

/// Models by (seed, city, landmark tag, sub key). Pure: losing an entry costs a rebuild.
type Key = (u64, i32, i32, u32, i32, i32);

/// The cached model of one landmark: `tag` names the landmark kind, `sub` tells
/// apart several of a kind (the signature lots). Built by `build` on first use.
pub fn cached(plan: &CityPlan, tag: u32, sub: (i32, i32), build: impl FnOnce() -> Model) -> Arc<Model> {
    static MODELS: OnceLock<Memo<Key, Arc<Model>>> = OnceLock::new();
    let memo = MODELS.get_or_init(|| Memo::new(512));
    let key = (plan.seed, plan.id.cell_x, plan.id.cell_z, tag, sub.0, sub.1);
    memo.get_or_compute(key, || Arc::new(build()))
}

/// The local bounding box of a world plot under `frame`.
pub fn local_plot(frame: &Frame, plot: &Plot) -> Plot {
    let a = frame.to_local(plot.min_x, plot.min_z);
    let b = frame.to_local(plot.max_x, plot.max_z);
    Plot::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

// ---------------------------------------------------------------------------
// Furniture (spec §5.2 B): multi-cell pieces authored facing north.
// ---------------------------------------------------------------------------

/// A furniture piece: id, size (w, h, d), whether it carries `part`, and extra
/// properties (`lit=true`...). Storage anchors get their block entity from
/// [`be_id`].
#[derive(Clone, Copy, Debug)]
pub struct Furn {
    pub id: &'static str,
    pub size: (i32, i32, i32),
    pub parts: bool,
    pub props: &'static str,
}

const fn furn(id: &'static str, size: (i32, i32, i32), parts: bool, props: &'static str, _storage: bool) -> Furn {
    Furn { id, size, parts, props }
}

pub const DOUBLE_BED: Furn = furn("goudatry:city_double_bed", (2, 1, 2), true, "", false);
pub const BEDSIDE_LAMP: Furn = furn("goudatry:city_bedside_lamp", (1, 1, 1), false, "lit=true", false);
pub const WARDROBE: Furn = furn("goudatry:city_wardrobe", (1, 2, 1), true, "", true);
pub const TV_STAND: Furn = furn("goudatry:city_tv_stand", (2, 2, 1), true, "", true);
pub const ARMCHAIR: Furn = furn("goudatry:city_armchair", (1, 1, 1), false, "", false);
pub const FLOOR_LAMP: Furn = furn("goudatry:city_floor_lamp", (1, 2, 1), true, "lit=true", false);
pub const PLANT_TALL: Furn = furn("goudatry:city_houseplant_tall", (1, 2, 1), true, "", false);
#[allow(dead_code)] // Spare pieces of the shared furniture set.
pub const PLANT_SMALL: Furn = furn("goudatry:city_houseplant_small", (1, 1, 1), false, "", false);
pub const RUG: Furn = furn("goudatry:city_home_rug", (2, 1, 2), true, "pattern=medallion", false);
pub const TOILET: Furn = furn("goudatry:city_toilet", (1, 1, 1), false, "", false);
pub const VANITY: Furn = furn("goudatry:city_bathroom_vanity", (1, 2, 1), true, "", false);
pub const BATHTUB: Furn = furn("goudatry:city_bathtub", (1, 1, 2), true, "", false);
pub const DRESSER: Furn = furn("goudatry:city_dresser", (1, 1, 1), false, "", true);
pub const SOFA_LEFT: Furn = furn("goudatry:city_sofa_left", (1, 1, 1), false, "", false);
pub const SOFA_MIDDLE: Furn = furn("goudatry:city_sofa_middle", (1, 1, 1), false, "", false);
pub const SOFA_RIGHT: Furn = furn("goudatry:city_sofa_right", (1, 1, 1), false, "", false);
pub const COFFEE_TABLE: Furn = furn("goudatry:city_coffee_table", (2, 1, 1), true, "", false);
pub const KITCHEN_TABLE: Furn = furn("goudatry:city_kitchen_table", (1, 1, 1), false, "", false);
pub const KITCHEN_CHAIR: Furn = furn("goudatry:city_kitchen_chair", (1, 1, 1), false, "", false);
pub const FRIDGE: Furn = furn("goudatry:city_refrigerator", (1, 2, 1), true, "", true);
#[allow(dead_code)] // Spare pieces of the shared furniture set.
pub const BOOKSHELF: Furn = furn("goudatry:city_bookshelf_full", (1, 2, 1), true, "", true);
#[allow(dead_code)] // Spare pieces of the shared furniture set.
pub const RECEPTION: Furn = furn("goudatry:city_lobby_reception_desk", (4, 2, 2), true, "", true);
#[allow(dead_code)] // Spare pieces of the shared furniture set.
pub const WAITING_CHAIRS: Furn = furn("goudatry:city_waiting_chairs", (3, 2, 1), true, "", false);
#[allow(dead_code)] // Spare pieces of the shared furniture set.
pub const VENDING: Furn = furn("goudatry:city_vending_machine", (1, 2, 1), true, "", false);

/// Every furniture block string the landmarks may write (north-facing forms;
/// the table adds the other facings).
pub const BLOCKS: &[&str] = &[
    "goudatry:city_double_bed[facing=north,part=anchor]",
    "goudatry:city_double_bed[facing=north,part=x0_y0_z1]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z0]",
    "goudatry:city_double_bed[facing=north,part=x1_y0_z1]",
    "goudatry:city_bedside_lamp[facing=north,lit=true]",
    "goudatry:city_wardrobe[facing=north,part=anchor]",
    "goudatry:city_wardrobe[facing=north,part=x0_y1_z0]",
    "goudatry:city_tv_stand[facing=north,part=anchor]",
    "goudatry:city_tv_stand[facing=north,part=x0_y1_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y0_z0]",
    "goudatry:city_tv_stand[facing=north,part=x1_y1_z0]",
    "goudatry:city_armchair[facing=north]",
    "goudatry:city_floor_lamp[facing=north,lit=true,part=anchor]",
    "goudatry:city_floor_lamp[facing=north,lit=true,part=x0_y1_z0]",
    "goudatry:city_houseplant_tall[facing=north,part=anchor]",
    "goudatry:city_houseplant_tall[facing=north,part=x0_y1_z0]",
    "goudatry:city_houseplant_small[facing=north]",
    "goudatry:city_home_rug[facing=north,part=anchor,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x0_y0_z1,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z0,pattern=medallion]",
    "goudatry:city_home_rug[facing=north,part=x1_y0_z1,pattern=medallion]",
    "goudatry:city_toilet[facing=north]",
    "goudatry:city_bathroom_vanity[facing=north,part=anchor]",
    "goudatry:city_bathroom_vanity[facing=north,part=x0_y1_z0]",
    "goudatry:city_bathtub[facing=north,part=anchor]",
    "goudatry:city_bathtub[facing=north,part=x0_y0_z1]",
    "goudatry:city_dresser[facing=north]",
    "goudatry:city_sofa_left[facing=north]",
    "goudatry:city_sofa_middle[facing=north]",
    "goudatry:city_sofa_right[facing=north]",
    "goudatry:city_coffee_table[facing=north,part=anchor]",
    "goudatry:city_coffee_table[facing=north,part=x1_y0_z0]",
    "goudatry:city_kitchen_table[facing=north]",
    "goudatry:city_kitchen_chair[facing=north]",
    "goudatry:city_refrigerator[facing=north,part=anchor]",
    "goudatry:city_refrigerator[facing=north,part=x0_y1_z0]",
    "goudatry:city_bookshelf_full[facing=north,part=anchor]",
    "goudatry:city_bookshelf_full[facing=north,part=x0_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=anchor]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x0_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x1_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x2_y1_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y0_z1]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z0]",
    "goudatry:city_lobby_reception_desk[facing=north,part=x3_y1_z1]",
    "goudatry:city_waiting_chairs[facing=north,part=anchor]",
    "goudatry:city_waiting_chairs[facing=north,part=x0_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x1_y1_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y0_z0]",
    "goudatry:city_waiting_chairs[facing=north,part=x2_y1_z0]",
    "goudatry:city_vending_machine[facing=north,part=anchor]",
    "goudatry:city_vending_machine[facing=north,part=x0_y1_z0]",
    // Connected forms the canvas picks (see `connect`).
    "minecraft:iron_bars[east=false,north=false,south=false,west=false]",
    "minecraft:iron_bars[east=true,north=false,south=false,west=false]",
    "minecraft:iron_bars[east=true,north=false,south=false,west=true]",
    "minecraft:iron_bars[east=true,north=true,south=false,west=false]",
    "minecraft:iron_bars[east=true,north=true,south=false,west=true]",
    "minecraft:iron_bars[east=true,north=true,south=true,west=true]",
    "minecraft:oak_fence[east=false,north=false,south=false,west=false]",
    "minecraft:oak_fence[east=true,north=false,south=false,west=false]",
    "minecraft:oak_fence[east=true,north=false,south=false,west=true]",
    "minecraft:oak_fence[east=true,north=true,south=false,west=false]",
    "minecraft:oak_fence[east=true,north=true,south=false,west=true]",
    "minecraft:oak_fence[east=true,north=true,south=true,west=true]",
    "minecraft:dark_oak_fence[east=false,north=false,south=false,west=false]",
    "minecraft:dark_oak_fence[east=true,north=false,south=false,west=false]",
    "minecraft:dark_oak_fence[east=true,north=false,south=false,west=true]",
    "minecraft:dark_oak_fence[east=true,north=true,south=false,west=false]",
    "minecraft:dark_oak_fence[east=true,north=true,south=false,west=true]",
    "minecraft:dark_oak_fence[east=true,north=true,south=true,west=true]",
    "minecraft:air",
];

// The six connection shapes above cover all 16 side sets up to rotation:
// none, one side, two opposite, two adjacent (a corner), three, four.

/// Plain connector blocks and the family they join.
const CONNECTORS: &[&str] = &["minecraft:iron_bars", "minecraft:oak_fence", "minecraft:dark_oak_fence"];

/// The listed string of `id` with sides `[north, east, south, west]` connected.
fn connected_name(id: &str, sides: [bool; 4]) -> (String, Rot) {
    // Find the rotation that turns one of the six canonical shapes into `sides`.
    // Canonical shapes in [n, e, s, w] order.
    let canon: [[bool; 4]; 6] = [
        [false, false, false, false],
        [false, true, false, false],
        [false, true, false, true],
        [true, true, false, false],
        [true, true, false, true],
        [true, true, true, true],
    ];
    for c in canon {
        for rot in Rot::ALL {
            // Turning shape `c` by `rot` moves side i to side (i + turns) % 4.
            let t = rot.turns() as usize;
            let mut turned = [false; 4];
            for i in 0..4usize {
                turned[(i + t) % 4] = c[i];
            }
            if turned == sides {
                let name = format!("{id}[east={},north={},south={},west={}]", c[1], c[0], c[2], c[3]);
                return (name, rot);
            }
        }
    }
    (id.to_string(), Rot::R0)
}

/// Whether a block is a full cube a fence or bars would join (a cheap name test).
fn joins(name: &str) -> bool {
    const THIN: &[&str] = &[
        "air", "slab", "stairs", "lantern", "torch", "rod", "carpet", "button", "door", "rail", "chain", "sign", "flower",
        "grass[", "short_grass", "fern", "sapling", "water", "lava", "candle", "pot", "head", "skull", "banner", "ladder",
        "vine", "goudatry:", "snow[", "hay", "campfire", "cauldron", "bed", "leaves", "roots", "cake",
    ];
    !THIN.iter().any(|t| name.contains(t))
}

// ---------------------------------------------------------------------------
// The canvas
// ---------------------------------------------------------------------------

/// One drawing operation on a column: rises `r0..=r1` become `blk`.
#[derive(Clone, Copy)]
struct Op {
    r0: i16,
    r1: i16,
    blk: Blk,
}

/// A landmark's block plan being drawn in its local frame. Later writes win.
pub struct Canvas {
    pub area: Plot,
    w: i32,
    d: i32,
    ops: Vec<Vec<Op>>,
    spawns: Vec<Spawn>,
    missing: Option<String>,
    air: Blk,
}

impl Canvas {
    /// A canvas over the local rectangle `area` (inclusive).
    pub fn new(area: Plot) -> Self {
        let (w, d) = (area.width().max(1), area.depth().max(1));
        Self {
            area,
            w,
            d,
            ops: (0..(w * d) as usize).map(|_| Vec::new()).collect(),
            spawns: Vec::new(),
            missing: None,
            air: blocks::air(),
        }
    }

    /// The handle of a listed block string (unlisted names are remembered and
    /// reported; they draw as air).
    pub fn k(&mut self, name: &str) -> Blk {
        match blocks::id(name) {
            Some(b) => b,
            None => {
                if self.missing.is_none() {
                    self.missing = Some(name.to_string());
                }
                self.air
            }
        }
    }

    pub fn air(&self) -> Blk {
        self.air
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (i, k) = (x - self.area.min_x, z - self.area.min_z);
        (i >= 0 && k >= 0 && i < self.w && k < self.d).then_some((i + self.w * k) as usize)
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        self.index(x, z).is_some()
    }

    /// Rises `r0..=r1` (either order) of column (x, z).
    pub fn col(&mut self, x: i32, z: i32, r0: i32, r1: i32, b: Blk) {
        if let Some(i) = self.index(x, z) {
            let (a, c) = (r0.min(r1), r0.max(r1));
            self.ops[i].push(Op { r0: a as i16, r1: c as i16, blk: b });
        }
    }

    pub fn set(&mut self, x: i32, r: i32, z: i32, b: Blk) {
        self.col(x, z, r, r, b);
    }

    /// A box, corners in any order (inclusive).
    pub fn fill(&mut self, x0: i32, x1: i32, r0: i32, r1: i32, z0: i32, z1: i32, b: Blk) {
        for z in z0.min(z1)..=z0.max(z1) {
            for x in x0.min(x1)..=x0.max(x1) {
                self.col(x, z, r0, r1, b);
            }
        }
    }

    /// Named-block forms of [`Canvas::set`] and [`Canvas::fill`] for one-offs.
    pub fn put(&mut self, x: i32, r: i32, z: i32, name: &str) {
        let b = self.k(name);
        self.set(x, r, z, b);
    }

    pub fn boxn(&mut self, x0: i32, x1: i32, r0: i32, r1: i32, z0: i32, z1: i32, name: &str) {
        let b = self.k(name);
        self.fill(x0, x1, r0, r1, z0, z1, b);
    }

    /// The hollow walls of a box (its four sides only).
    pub fn walls(&mut self, x0: i32, x1: i32, r0: i32, r1: i32, z0: i32, z1: i32, b: Blk) {
        let (xa, xb, za, zb) = (x0.min(x1), x0.max(x1), z0.min(z1), z0.max(z1));
        for x in xa..=xb {
            self.col(x, za, r0, r1, b);
            self.col(x, zb, r0, r1, b);
        }
        for z in za + 1..zb {
            self.col(xa, z, r0, r1, b);
            self.col(xb, z, r0, r1, b);
        }
    }

    /// A furniture piece with its anchor at (x, r, z), facing `facing` (local).
    pub fn furn(&mut self, x: i32, r: i32, z: i32, f: Furn, facing: Dir) {
        let rot = Rot::from_turns(match facing {
            Dir::North => 0,
            Dir::East => 1,
            Dir::South => 2,
            Dir::West => 3,
        });
        let (w, h, d) = f.size;
        for cy in 0..h {
            for cz in 0..d {
                for cx in 0..w {
                    let part = if cx == 0 && cy == 0 && cz == 0 { "anchor".to_string() } else { format!("x{cx}_y{cy}_z{cz}") };
                    let mut props: Vec<String> = vec![format!("facing={}", facing.name())];
                    if f.parts {
                        props.push(format!("part={part}"));
                    }
                    if !f.props.is_empty() {
                        props.push(f.props.to_string());
                    }
                    props.sort();
                    let name = format!("{}[{}]", f.id, props.join(","));
                    let b = self.k(&name);
                    let (ox, oz) = rot.to_world(cx, cz);
                    self.set(x + ox, r + cy, z + oz, b);
                    if !f.parts {
                        return;
                    }
                }
            }
        }
    }

    /// An entity spawned with the chunk holding (x, z), standing at rise `r`.
    pub fn spawn(&mut self, x: i32, r: i32, z: i32, id: &'static str, tag: &'static str) {
        if self.contains(x, z) {
            self.spawns.push(Spawn { lx: x, lz: z, rise: r, id, tag });
        }
    }

    /// Paints one column's operations into runs.
    fn resolve(ops: &[Op], paint: &mut Vec<Option<Blk>>) -> (i32, Vec<(i32, Blk)>) {
        let lo = ops.iter().map(|o| o.r0 as i32).min().unwrap_or(0);
        let hi = ops.iter().map(|o| o.r1 as i32).max().unwrap_or(-1);
        paint.clear();
        paint.resize((hi - lo + 1).max(0) as usize, None);
        for o in ops {
            for r in o.r0 as i32..=o.r1 as i32 {
                paint[(r - lo) as usize] = Some(o.blk);
            }
        }
        let cells = paint.iter().enumerate().filter_map(|(i, b)| b.map(|b| (lo + i as i32, b))).collect();
        (lo, cells)
    }

    /// Finishes the drawing: resolves overlaps, connects bars and fences, marks
    /// block entities, and compresses every column into runs.
    pub fn finish(self) -> Model {
        let mut paint = Vec::new();
        // Resolved cells per column, sorted by rise.
        let mut cells: Vec<Vec<(i32, Blk)>> = Vec::with_capacity(self.ops.len());
        for ops in &self.ops {
            if ops.is_empty() {
                cells.push(Vec::new());
            } else {
                cells.push(Self::resolve(ops, &mut paint).1);
            }
        }
        let connectors: Vec<Blk> = CONNECTORS.iter().filter_map(|n| blocks::id(n)).collect();
        let at = |cells: &Vec<Vec<(i32, Blk)>>, x: i32, r: i32, z: i32| -> Option<Blk> {
            let (i, k) = (x - self.area.min_x, z - self.area.min_z);
            if i < 0 || k < 0 || i >= self.w || k >= self.d {
                return None;
            }
            let col = &cells[(i + self.w * k) as usize];
            col.binary_search_by_key(&r, |c| c.0).ok().map(|j| col[j].1)
        };
        // Connections, computed against the unconnected drawing.
        let mut changes: Vec<(usize, usize, Blk)> = Vec::new();
        if !connectors.is_empty() {
            for (ci, col) in cells.iter().enumerate() {
                for (j, &(r, b)) in col.iter().enumerate() {
                    if !connectors.contains(&b) {
                        continue;
                    }
                    let x = self.area.min_x + (ci as i32 % self.w);
                    let z = self.area.min_z + (ci as i32 / self.w);
                    let mut sides = [false; 4];
                    for (s, d) in [Dir::North, Dir::East, Dir::South, Dir::West].into_iter().enumerate() {
                        let (sx, sz) = d.step();
                        sides[s] = match at(&cells, x + sx, r, z + sz) {
                            Some(n) if n == b => true,
                            Some(n) if connectors.contains(&n) => b.name().contains("bars") == n.name().contains("bars"),
                            Some(n) => joins(n.name()),
                            None => false,
                        };
                    }
                    let (name, rot) = connected_name(b.name(), sides);
                    if let Some(nb) = blocks::id(&name) {
                        changes.push((ci, j, nb.rotated(rot)));
                    }
                }
            }
        }
        for (ci, j, nb) in changes {
            cells[ci][j].1 = nb;
        }
        // Block entities by block.
        let mut be_of: HashMap<Blk, Option<&'static str>> = HashMap::new();
        let cols = cells
            .into_iter()
            .map(|col| {
                let mut runs: Vec<Run> = Vec::new();
                for (r, b) in col {
                    let be = *be_of.entry(b).or_insert_with(|| be_id(b.name()));
                    if let Some(last) = runs.last_mut() {
                        if last.blk == b && last.r1 as i32 + 1 == r && be.is_none() {
                            last.r1 = r as i16;
                            continue;
                        }
                    }
                    runs.push(Run { r0: r as i16, r1: r as i16, blk: b, be });
                }
                runs.into_boxed_slice()
            })
            .collect();
        Model { min_x: self.area.min_x, min_z: self.area.min_z, w: self.w, d: self.d, cols, spawns: self.spawns, missing: self.missing }
    }
}

/// The block entity a placed block needs, if any.
fn be_id(name: &str) -> Option<&'static str> {
    if name.starts_with("minecraft:barrel") {
        return Some("minecraft:barrel");
    }
    if name.starts_with("minecraft:brewing_stand") {
        return Some("minecraft:brewing_stand");
    }
    if name.starts_with("minecraft:") && name.contains("_bed[") {
        return Some("minecraft:bed");
    }
    const STORAGE: &[&str] = &[
        "city_tv_stand",
        "city_bookshelf_half",
        "city_bookshelf_full",
        "city_refrigerator",
        "city_base_cabinet",
        "city_wall_cabinet",
        "city_wardrobe",
        "city_dresser",
        "city_fire_gear_rack",
        "city_grocery_aisle_shelf",
        "city_clothing_rack",
        "city_lobby_reception_desk",
    ];
    let id = name.split('[').next().unwrap_or(name);
    let is_storage = STORAGE.iter().any(|s| id.strip_prefix("goudatry:") == Some(*s));
    // Multi-cell storage keeps its inventory on the anchor; single cells have no `part`.
    (is_storage && (name.contains("part=anchor") || !name.contains("part="))).then_some("goudatry:city_furniture_storage")
}

// ---------------------------------------------------------------------------
// Reservations and the shared column writer
// ---------------------------------------------------------------------------

/// The reservation of `kind` covering (x, z).
pub fn reservation(plan: &CityPlan, kind: Landmark, x: i32, z: i32) -> Option<&LandmarkReservation> {
    plan.landmarks.iter().find(|l| l.kind == kind && l.plot.contains(x, z))
}

/// The city's reservation of `kind`, if it has one.
pub fn first(plan: &CityPlan, kind: Landmark) -> Option<&LandmarkReservation> {
    plan.landmarks.iter().find(|l| l.kind == kind)
}

/// World block of a landmark's local point at `rise`.
#[allow(dead_code)] // Gameplay passes (spec §7) call it.
pub fn world_pos(res: &LandmarkReservation, lx: i32, rise: i32, lz: i32) -> [i32; 3] {
    let (x, z) = res.frame.to_world(lx, lz);
    [x, res.base_y + rise, z]
}

/// Writes column `ctx` of the `kind` landmark from its cached model, built by `build`.
pub fn write_landmark(
    plan: &CityPlan,
    kind: Landmark,
    tag: u32,
    ctx: &ColumnCtx,
    sink: &mut dyn BlockSink,
    build: fn(&CityPlan, &LandmarkReservation) -> Model,
) {
    let Some(res) = reservation(plan, kind, ctx.x, ctx.z) else { return };
    let model = cached(plan, tag, (res.plot.min_x, res.plot.min_z), || build(plan, res));
    model.write_column(plan, &res.frame, res.base_y, ctx, sink);
}

/// A canvas over a reservation's local footprint.
pub fn canvas_for(res: &LandmarkReservation) -> Canvas {
    Canvas::new(local_plot(&res.frame, &res.plot))
}

// ---------------------------------------------------------------------------
// Small shape helpers shared by the landmarks
// ---------------------------------------------------------------------------

/// Integer rounding the way Java's `Math.round` does (half up).
#[inline]
pub fn jround(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

#[inline]
pub fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// Euclidean distance from the origin (correctly rounded `sqrt`, portable).
#[inline]
pub fn dist(x: f64, z: f64) -> f64 {
    (x * x + z * z).sqrt()
}
