//! Ruined portals inside the mountains: the structure type `goudatry:mountain_portal`,
//! used by `goudatry:ruined_portal_mountain_inside`
//! (`data/goudatry/worldgen/structure/`, written by `tools/gen_terrain_data.py`).
//!
//! Vanilla's mountain ruined portal has two halves: on the surface, and "in a
//! mountain", which starts between Y 70 (a number in vanilla's code) and the
//! ground. Since the Dec 13 raise (`geography::RAISE`) our mountains stand up to
//! Y 2,000, so that half would bury its portal about a thousand blocks deep. The
//! surface half stays vanilla's (`goudatry:ruined_portal_mountain`, the same
//! type with only that setup); this type is the other half, in the same set
//! (`structure_set/ruined_portals_mountain.json`: vanilla's spacing, our salt,
//! half and half), in the mountain biomes vanilla's finds
//! (`goudatry:has_structure/ruined_portal_mountain`).
//!
//! **Where.** Vanilla's rule, raised: the portal's floor is uniform between
//! Y 674 (old 70) and the lowest ground over its footprint, less the height of
//! its air pocket and [`COVER`] blocks of rock, so it always sits inside the
//! mountain, never under its skin and never out in the open. Where the ground is
//! too low for that range, it goes as high as it can, as vanilla's does.
//!
//! **What.** A faithful ruin in the style of vanilla's portal templates (which
//! Horizon's worldgen can't read, and which we don't copy): an obsidian frame
//! (4x5, or 7x10 for the rare giant one), standing or fallen, with crying
//! obsidian and missing blocks lying on the floor, a netherrack floor with magma
//! and a gold block or two, stone-brick rubble (a fifth mossy, as vanilla's
//! mountain setup's mossiness 0.2), and a chest with vanilla's ruined-portal
//! loot, all in vanilla's air pocket (its mountain setup's pocket probability is 1).
//!
//! Pure in seed and position: the shape comes from an integer hash of the seed
//! and chunk, so every chunk the pocket crosses rebuilds the same plan and
//! writes only its own blocks.

use std::sync::Arc;

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    PieceContext, Registrar, StructureError, StructurePiece, StructureType, Tag,
};

use crate::terrain::density::floor_top;
use crate::terrain::geography::{y, MIN_Y};
use crate::terrain::horizon::world;
use crate::terrain::noise::mix;

/// Registered id of the structure type.
pub const MOUNTAIN_PORTAL: &str = "goudatry:mountain_portal";

/// The lowest floor: vanilla's Y 70, raised with the world.
const LOW: i32 = y(70);
/// Rock kept over the air pocket.
const COVER: i32 = 8;
/// One portal in this many is a giant one (vanilla: 5%).
const GIANT_IN: u64 = 20;

/// The blocks the portal writes, requested at registration.
#[derive(Clone, Copy, Debug)]
pub struct Keys {
    air: BlockKey,
    netherrack: BlockKey,
    magma: BlockKey,
    obsidian: BlockKey,
    crying: BlockKey,
    gold: BlockKey,
    bricks: BlockKey,
    mossy: BlockKey,
    cracked: BlockKey,
    chest: BlockKey,
}

impl Keys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut k = |id: &str| r.block_key(id);
        Self {
            air: k("minecraft:air"),
            netherrack: k("minecraft:netherrack"),
            magma: k("minecraft:magma_block"),
            obsidian: k("minecraft:obsidian"),
            crying: k("minecraft:crying_obsidian"),
            gold: k("minecraft:gold_block"),
            bricks: k("minecraft:stone_bricks"),
            mossy: k("minecraft:mossy_stone_bricks"),
            cracked: k("minecraft:cracked_stone_bricks"),
            chest: k("minecraft:chest"),
        }
    }
}

/// Registers the structure type.
pub fn register(r: &mut dyn Registrar) {
    let keys = Keys::request(r);
    r.register_structure_type(MOUNTAIN_PORTAL, MountainPortal { keys });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blk {
    Air,
    Netherrack,
    Magma,
    Obsidian,
    Crying,
    Gold,
    Bricks,
    Mossy,
    Cracked,
    Chest,
}

/// One portal: its centre on the floor (`y` is the floor block), its turn, size,
/// whether it has fallen, and its shape seed.
#[derive(Clone, Copy, Debug)]
struct Site {
    x: i32,
    y: i32,
    z: i32,
    /// The frame runs along x (else along z).
    along_x: bool,
    giant: bool,
    fallen: bool,
    shape: u64,
}

/// The sizes a site's flags give.
#[derive(Clone, Copy)]
struct Size {
    /// Frame width and height (outer).
    frame: (i32, i32),
    /// Pocket radii across the frame (u), up (v) and through it (w).
    radii: (f64, f64, f64),
    /// Pocket height above the floor and its centre.
    height: i32,
    centre: f64,
}

impl Site {
    fn size(giant: bool, fallen: bool) -> Size {
        let (fw, fh) = if giant { (7, 10) } else { (4, 5) };
        let ru = fw as f64 / 2.0 + 3.0;
        if fallen {
            let height = 5;
            return Size { frame: (fw, fh), radii: (ru, height as f64 / 2.0 + 0.5, fh as f64 / 2.0 + 3.0), height, centre: 0.5 + height as f64 / 2.0 };
        }
        let height = fh + 3;
        Size { frame: (fw, fh), radii: (ru, height as f64 / 2.0 + 0.5, if giant { 5.0 } else { 3.5 }), height, centre: 0.5 + height as f64 / 2.0 }
    }

    /// Half extents of the pocket across (u) and through (w) the frame.
    fn half(size: &Size) -> (i32, i32) {
        (size.radii.0.ceil() as i32, size.radii.2.ceil() as i32)
    }

    /// Local (u along the frame, v up from the floor, w through it) to world.
    fn world(&self, u: i32, v: i32, w: i32) -> [i32; 3] {
        if self.along_x {
            [self.x + u, self.y + v, self.z + w]
        } else {
            [self.x + w, self.y + v, self.z + u]
        }
    }

    fn bounds(&self) -> BoundingBox {
        let size = Site::size(self.giant, self.fallen);
        let (hu, hw) = Site::half(&size);
        BoundingBox::from_corners(self.world(-hu, 0, -hw), self.world(hu, size.height + 1, hw))
    }
}

/// The portal a candidate chunk starts, if its mountain takes one, with the
/// ground over its centre.
fn site(seed: i64, chunk_x: i32, chunk_z: i32) -> Option<(Site, i32)> {
    let h = mix(mix(seed as u64 ^ 0x506F_7274_616C_4D74) ^ (((chunk_x as u32 as u64) << 32) | chunk_z as u32 as u64));
    let giant = h % GIANT_IN == 0;
    let fallen = (h >> 8) % 4 == 0;
    let along_x = (h >> 16) & 1 == 0;
    let size = Site::size(giant, fallen);
    let (hu, hw) = Site::half(&size);
    let (hx, hz) = if along_x { (hu, hw) } else { (hw, hu) };
    let (x, z) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let w = world(seed);
    let mut ground = i32::MAX;
    let mut centre = 0;
    for (dx, dz) in [(0, 0), (-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)] {
        let s = w.sample((x + dx) as f64, (z + dz) as f64);
        if s.ocean() {
            return None;
        }
        let f = floor_top(&s);
        if (dx, dz) == (0, 0) {
            centre = f;
        }
        ground = ground.min(f);
    }
    // The floor block: the pocket and its cover stay under the lowest ground.
    let high = ground - 1 - COVER - size.height - 1;
    let floor = if high > LOW { LOW + ((h >> 24) % (high - LOW + 1) as u64) as i32 } else { high };
    if floor < MIN_Y + 15 {
        return None;
    }
    Some((Site { x, y: floor, z, along_x, giant, fallen, shape: mix(h ^ 0x9E37_79B9_7F4A_7C15) }, centre))
}

pub struct MountainPortal {
    keys: Keys,
}

impl StructureType for MountainPortal {
    fn find_generation_point(&self, cx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = cx.chunk();
        let seed = cx.seed();
        let (site, ground) = site(seed, chunk.x, chunk.z)?;
        // The mountain's biome is the surface one (deep down a cave biome may take
        // over), so the start is checked and reported at the ground over it.
        if !cx.column_has_valid_biome(site.x, site.z, ground - 1, ground - 1) {
            return None;
        }
        let piece = PortalPiece { site, keys: self.keys };
        Some(FoundStructure { position: [site.x, ground - 1, site.z], pieces: vec![Arc::new(piece)] })
    }

    fn load_piece(&self, _metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = |what: &str| StructureError(format!("{MOUNTAIN_PORTAL}: saved piece has no {what}"));
        let shape = match tag.get(&"shape".into()) {
            Some(Tag::Long(v)) => *v as u64,
            _ => return Err(bad("shape")),
        };
        let v = match tag.get(&"site".into()) {
            Some(Tag::IntArray(v)) if v.len() == 4 => v.clone(),
            _ => return Err(bad("site")),
        };
        let flags = v[3];
        let site = Site { x: v[0], y: v[1], z: v[2], along_x: flags & 1 != 0, giant: flags & 2 != 0, fallen: flags & 4 != 0, shape };
        Ok(Arc::new(PortalPiece { site, keys: self.keys }))
    }
}

#[derive(Debug)]
struct PortalPiece {
    site: Site,
    keys: Keys,
}

/// The shape's hash for one choice: a number in [0, 1).
fn roll(shape: u64, k: u64) -> f64 {
    (mix(shape ^ mix(k)) >> 11) as f64 / (1u64 << 53) as f64
}

/// A key for a local position and a purpose.
fn at(u: i32, v: i32, w: i32, purpose: u64) -> u64 {
    ((u as u32 as u64) << 42) ^ ((v as u32 as u64) << 21) ^ (w as u32 as u64) ^ (purpose << 60)
}

impl PortalPiece {
    /// Every write of the ruin, in order (later ones win), in local coordinates.
    fn plan(&self) -> (Vec<([i32; 3], Blk)>, [i32; 3]) {
        let s = &self.site;
        let size = Site::size(s.giant, s.fallen);
        let (ru, rv, rw) = size.radii;
        let (hu, hw) = Site::half(&size);
        let mut out = Vec::new();

        // The air pocket, a slightly rough ellipsoid over the floor.
        for v in 1..=size.height {
            for w in -hw..=hw {
                for u in -hu..=hu {
                    let d = (u as f64 / ru).powi(2) + ((v as f64 - size.centre) / rv).powi(2) + (w as f64 / rw).powi(2);
                    if d + 0.18 * roll(s.shape, at(u, v, w, 1)) <= 1.0 {
                        out.push(([u, v, w], Blk::Air));
                    }
                }
            }
        }
        // The netherrack floor, thinning out to the pocket's edge, with magma.
        let floor_d = |u: i32, w: i32| ((u as f64 / ru).powi(2) + (w as f64 / rw).powi(2)).sqrt();
        for w in -hw..=hw {
            for u in -hu..=hu {
                let d = floor_d(u, w);
                if d <= 1.0 && roll(s.shape, at(u, 0, w, 2)) < 1.0 - 0.6 * d {
                    let b = if roll(s.shape, at(u, 0, w, 3)) < 0.1 { Blk::Magma } else { Blk::Netherrack };
                    out.push(([u, 0, w], b));
                }
            }
        }
        // A spot on the floor well inside the pocket, by draw `k`.
        let spot = |k: u64| {
            let u = -hu + (roll(s.shape, k) * (2 * hu + 1) as f64) as i32;
            let w = -hw + (roll(s.shape, k ^ 0x55) * (2 * hw + 1) as f64) as i32;
            (floor_d(u, w) < 0.7).then_some((u, w))
        };
        // One or two gold blocks in the floor.
        let golds = 1 + (roll(s.shape, 10) < 0.4) as u64;
        for k in 0..golds {
            if let Some((u, w)) = spot(20 + k) {
                out.push(([u, 0, w], Blk::Gold));
            }
        }

        // The frame: standing across u, or fallen flat with its height along w.
        let (fw, fh) = size.frame;
        let u0 = -(fw / 2);
        let mut frame = Vec::new();
        if s.fallen {
            let w0 = -(fh / 2);
            for w in w0..w0 + fh {
                for u in u0..u0 + fw {
                    if u == u0 || u == u0 + fw - 1 || w == w0 || w == w0 + fh - 1 {
                        frame.push([u, 1, w]);
                    }
                }
            }
        } else {
            for v in 1..=fh {
                for u in u0..u0 + fw {
                    if u == u0 || u == u0 + fw - 1 || v == 1 || v == fh {
                        frame.push([u, v, 0]);
                    }
                }
            }
        }
        let mut dropped = 0;
        for &[u, v, w] in &frame {
            let r = roll(s.shape, at(u, v, w, 4));
            if r < 0.12 {
                // Broken off: it lies somewhere on the floor.
                dropped += 1;
                if let Some((du, dw)) = spot(100 + dropped) {
                    if !frame.contains(&[du, 1, dw]) {
                        out.push(([du, 1, dw], Blk::Obsidian));
                    }
                }
            } else {
                out.push(([u, v, w], if r < 0.27 { Blk::Crying } else { Blk::Obsidian }));
            }
        }
        // Stone-brick rubble, a fifth of it mossy and a fifth cracked.
        let rubble = 4 + (roll(s.shape, 30) * 5.0) as u64;
        for k in 0..rubble {
            if let Some((u, w)) = spot(200 + k) {
                if !frame.contains(&[u, 1, w]) {
                    let r = roll(s.shape, 300 + k);
                    let b = if r < 0.2 { Blk::Mossy } else if r < 0.4 { Blk::Cracked } else { Blk::Bricks };
                    out.push(([u, 1, w], b));
                }
            }
        }
        // The chest, just past the frame's end.
        let chest = if s.fallen { [u0 + fw, 1, -(fh / 2) + 1] } else { [u0 + fw, 1, 1] };
        out.push((chest, Blk::Chest));
        (out, chest)
    }

    /// The state each block of the ruin writes.
    fn state(&self, cx: &dyn PieceContext, b: Blk) -> BlockState {
        let k = &self.keys;
        let key = match b {
            Blk::Air => k.air,
            Blk::Netherrack => k.netherrack,
            Blk::Magma => k.magma,
            Blk::Obsidian => k.obsidian,
            Blk::Crying => k.crying,
            Blk::Gold => k.gold,
            Blk::Bricks => k.bricks,
            Blk::Mossy => k.mossy,
            Blk::Cracked => k.cracked,
            Blk::Chest => k.chest,
        };
        if b == Blk::Chest {
            // The chest faces back along the frame.
            cx.state_with(key, &[("facing", if self.site.along_x { "west" } else { "north" })])
        } else {
            cx.state(key)
        }
    }
}

impl StructurePiece for PortalPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.site.bounds()
    }

    fn post_process(&self, cx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let area = cx.chunk_box();
        let (writes, chest) = self.plan();
        let mut states: [Option<BlockState>; 10] = [None; 10];
        let mut chest_written = false;
        for (p, b) in writes {
            let pos = self.site.world(p[0], p[1], p[2]);
            if !area.is_inside(pos) {
                continue;
            }
            let state = match states[b as usize] {
                Some(s) => s,
                None => {
                    let s = self.state(&*cx, b);
                    states[b as usize] = Some(s);
                    s
                }
            };
            cx.set_block(pos, state);
            if b == Blk::Chest {
                chest_written = true;
            }
        }
        if chest_written {
            let pos = self.site.world(chest[0], chest[1], chest[2]);
            let mut nbt = Compound::new();
            nbt.insert("id".into(), Tag::String("minecraft:chest".into()));
            nbt.insert("LootTable".into(), Tag::String("minecraft:chests/ruined_portal".into()));
            nbt.insert("LootTableSeed".into(), Tag::Long(mix(self.site.shape ^ 0x4C4F_4F54) as i64));
            cx.block_entity(pos, nbt);
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        let s = self.site;
        let flags = s.along_x as i32 | (s.giant as i32) << 1 | (s.fallen as i32) << 2;
        tag.insert("shape".into(), Tag::Long(s.shape as i64));
        tag.insert("site".into(), Tag::IntArray(vec![s.x, s.y, s.z, flags]));
    }
}
