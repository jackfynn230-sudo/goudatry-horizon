//! Injuries drawn on living players (the body visuals pass; JAVA_VISUALS_SPEC): typed wounds cut
//! into the skin with tissue inside, bruises, burns, scabs and scars, dressings, bleeding trails,
//! limp broken limbs, wrecked limbs with bone splinters, the pale face of blood loss and blood
//! stains. Everyone sees the same thing: it all comes from the synced body, and every shape is
//! seeded from it.
//!
//! A part with anything to show is left out of the vanilla model (`render_player_pre`) and drawn
//! again in `render_player_post` from our own mesh (`bodymesh.rs`) in the player's real skin,
//! with the overlay (`paint.rs`) on thin shells over it.

use super::body::{Body, MarkKind, Region, bit};
use super::bodymesh::{self, Cut, Rect};
use super::client::client;
use super::codec::BODY;
use super::limp::{self, Hang, Limb, Sim};
use super::marks::{self, Patch, Stage};
use super::paint::{self, FaceMap, Faces};
use super::render::PLAYER_SCALE;
use super::site::{self, Face, hash01, noise};
use mod_api::{
    BlockEntityDrawContext, ClientHost, CubeDeformation, CubeListBuilder, EquipmentSlot, Holder, HumanoidPart, Identifier,
    LayerDefinition, MeshDefinition, ModelPart, ModelPolygon, PartPose, PosedParts, RenderArmEvent, RenderPlayerPostEvent,
    RenderPlayerPreEvent,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

const MUSCLE: &str = "goudatry:entity/injury/muscle_fibers";
const BONE: &str = "goudatry:entity/injury/regrowth_bone";
const BANDAGE: &str = "goudatry:entity/injury/bandage_wrap";
const WHITE_SPRITE: &str = "goudatry:entity/injury/white";
const FILM: &str = "goudatry:entity/injury/film";
const WHITE: u32 = 0xFF_FFFF;
const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// The overlay's height in skin texels (`paint::H` at twice the skin's size): three tiles.
const OVERLAY_H: u32 = (paint::H / 2) as u32;

/// The overlay shells: just over the outer layer (head: over the hat).
const SHELL: f32 = 0.30;
const HEAD_SHELL: f32 = 0.56;

// ---- parts -----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Head,
    Body,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

const PARTS: [Part; 6] = [Part::Head, Part::Body, Part::RightArm, Part::LeftArm, Part::RightLeg, Part::LeftLeg];

impl Part {
    fn regions(self) -> &'static [Region] {
        match self {
            Part::Head => &[Region::Head],
            Part::Body => &[Region::Torso],
            Part::RightArm => &[Region::RightUpperArm, Region::RightForearm],
            Part::LeftArm => &[Region::LeftUpperArm, Region::LeftForearm],
            Part::RightLeg => &[Region::RightThigh, Region::RightShin],
            Part::LeftLeg => &[Region::LeftThigh, Region::LeftShin],
        }
    }
    fn humanoid(self) -> (HumanoidPart, HumanoidPart) {
        match self {
            Part::Head => (HumanoidPart::Head, HumanoidPart::Hat),
            Part::Body => (HumanoidPart::Body, HumanoidPart::Jacket),
            Part::RightArm => (HumanoidPart::RightArm, HumanoidPart::RightSleeve),
            Part::LeftArm => (HumanoidPart::LeftArm, HumanoidPart::LeftSleeve),
            Part::RightLeg => (HumanoidPart::RightLeg, HumanoidPart::RightPants),
            Part::LeftLeg => (HumanoidPart::LeftLeg, HumanoidPart::LeftPants),
        }
    }
    /// The skin offsets of its base box and outer layer, and the outer layer's growth.
    fn tex(self) -> ((i32, i32), (i32, i32), f32) {
        match self {
            Part::Head => ((0, 0), (32, 0), 0.5),
            Part::Body => ((16, 16), (16, 32), 0.25),
            Part::RightArm => ((40, 16), (40, 32), 0.25),
            Part::LeftArm => ((32, 48), (48, 48), 0.25),
            Part::RightLeg => ((0, 16), (0, 32), 0.25),
            Part::LeftLeg => ((16, 48), (0, 48), 0.25),
        }
    }
    fn limb(self) -> Option<Limb> {
        match self {
            Part::RightArm => Some(Limb::RightArm),
            Part::LeftArm => Some(Limb::LeftArm),
            Part::RightLeg => Some(Limb::RightLeg),
            Part::LeftLeg => Some(Limb::LeftLeg),
            _ => None,
        }
    }
    fn of(r: Region) -> Part {
        *PARTS.iter().find(|p| p.regions().contains(&r)).unwrap_or(&Part::Body)
    }
    fn arm(self) -> bool {
        matches!(self, Part::RightArm | Part::LeftArm)
    }
    fn base_box(self, slim: bool) -> site::Aabb {
        site::part_box(self.regions()[0], slim && self.arm())
    }
}

/// A box baked as vanilla bakes a cube: its faces with their texture net on a 64 x `tex_h` sheet.
fn baked(origin: [f32; 3], size: [f32; 3], tex: (i32, i32), grow: f32, tex_h: u32) -> Vec<ModelPolygon> {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let cube = CubeListBuilder::create().tex_offs(tex.0, tex.1).add_box_with(origin, size, CubeDeformation::new(grow));
    mesh.add_or_replace_child(root, "p", cube, PartPose::ZERO);
    LayerDefinition::create(mesh, 64, tex_h).bake_root().get_child("p").map(|p| p.polygons.clone()).unwrap_or_default()
}

/// Stretch polygons grown `grow` round box `from` across box `to` (grown the same), along x.
fn fit_x(polys: &mut [ModelPolygon], from: site::Aabb, to: site::Aabb, grow: f32) {
    let (a0, a1) = (from.0[0] - grow, from.1[0] + grow);
    let (b0, b1) = (to.0[0] - grow, to.1[0] + grow);
    let k = (b1 - b0) / (a1 - a0).max(1e-3);
    for p in polys {
        for v in &mut p.vertices {
            v.pos[0] = b0 + (v.pos[0] - a0) * k;
        }
    }
}

fn box_of(b: site::Aabb) -> ([f32; 3], [f32; 3]) {
    (b.0, [b.1[0] - b.0[0], b.1[1] - b.0[1], b.1[2] - b.0[2]])
}

/// Each region's part's base face maps (for painting the overlay).
fn faces(slim: bool) -> Faces {
    let mut out = Faces::new();
    for part in PARTS {
        let (o, s) = box_of(part.base_box(slim));
        let maps: Vec<FaceMap> = baked(o, s, part.tex().0, 0.0, 64).iter().map(FaceMap::of).collect();
        for &r in part.regions() {
            out.insert(r, maps.clone());
        }
    }
    out
}

// ---- state -----------------------------------------------------------------------------------

/// A sprite and tint to draw a group of faces with.
#[derive(Clone, Debug)]
struct Group {
    sprite: &'static str,
    tint: u32,
    polys: Vec<ModelPolygon>,
}

/// A part's built geometry, before any bend.
#[derive(Clone, Debug, Default)]
struct Geo {
    key: u64,
    skin: Vec<ModelPolygon>,
    groups: Vec<Group>,
    marks_shell: Vec<ModelPolygon>,
    stain_shell: Vec<ModelPolygon>,
    /// Bleeding wounds, for the trails drawn each frame.
    trails: Vec<Patch>,
    vis_front: HashMap<Face, f32>,
}

struct Overlay {
    id: String,
    key: u64,
    empty: bool,
    seen: u64,
}

#[derive(Default)]
pub struct Visuals {
    /// Every player's body this tick (by entity id), with their UUID.
    bodies: HashMap<u32, (u128, Body)>,
    sims: HashMap<u32, Sim>,
    overlays: HashMap<u32, Overlay>,
    geo: HashMap<(u32, Part), Geo>,
    /// The parts `render_player_pre` left out this frame, and the armour then worn.
    frame: HashMap<u32, (Vec<Part>, u16)>,
    faces: HashMap<bool, Faces>,
    tick: u64,
    /// For `/injury diagnostics`.
    pub drawn_parts: u64,
    pub overlay_failures: u32,
}

pub fn vis() -> MutexGuard<'static, Visuals> {
    static V: OnceLock<Mutex<Visuals>> = OnceLock::new();
    V.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Regions under armour (a helmet covers the head, a chestplate the torso and arms, leggings the
/// thighs, boots or leggings the shins): their wounds don't show (`InjuryWoundMask.java:76-90`).
fn covered(host: &dyn ClientHost, entity: u32) -> (u16, [u8; 4]) {
    let Some(living) = host.entity(entity).and_then(|e| host.living(e)) else { return (0, [mat::NONE; 4]) };
    let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
    let stacks = slots.map(|s| living.equipment(host, s).filter(|st| st.count() > 0));
    let [head, chest, legs, feet] = stacks.each_ref().map(Option::is_some);
    let worn = stacks.map(|st| st.map_or(mat::NONE, |st| mat::of(&st.item().id(host))));
    let mut m = 0u16;
    if head {
        m |= bit(Region::Head);
    }
    if chest {
        for r in [Region::Torso, Region::LeftUpperArm, Region::LeftForearm, Region::RightUpperArm, Region::RightForearm] {
            m |= bit(r);
        }
    }
    if legs {
        m |= bit(Region::LeftThigh) | bit(Region::RightThigh);
    }
    if feet || legs {
        m |= bit(Region::LeftShin) | bit(Region::RightShin);
    }
    (m, worn)
}

/// What an armour slot holds, for where its blood sits (`armour_over`): nothing (or something
/// that isn't armour: an elytra, a pumpkin), a vanilla material, or another mod's armour.
pub mod mat {
    pub const NONE: u8 = 0;
    pub const LEATHER: u8 = 1;
    pub const CHAINMAIL: u8 = 2;
    pub const IRON: u8 = 3;
    pub const GOLD: u8 = 4;
    pub const DIAMOND: u8 = 5;
    pub const NETHERITE: u8 = 6;
    pub const COPPER: u8 = 7;
    pub const TURTLE: u8 = 8;
    pub const OTHER: u8 = 9;

    pub fn of(item: &str) -> u8 {
        let Some((asset, _)) = crate::ragdoll::gear::armour(item) else { return NONE };
        match asset.as_str() {
            "minecraft:leather" => LEATHER,
            "minecraft:chainmail" => CHAINMAIL,
            "minecraft:iron" => IRON,
            "minecraft:gold" => GOLD,
            "minecraft:diamond" => DIAMOND,
            "minecraft:netherite" => NETHERITE,
            "minecraft:copper" => COPPER,
            "minecraft:turtle_scute" => TURTLE,
            _ => OTHER,
        }
    }
}

/// The armour over a region, as (top, bottom) in its part's model y, how far out it sits and
/// whether it's a chestplate's sleeve. From the vanilla models (`player#helmet` and the rest: a
/// helmet and chestplate grow 1, leggings 0.4 on the legs and 0.5 at the waist, boots 0.9) and
/// where each texture is painted (`entity/equipment/humanoid*`): a sleeve covers the upper arm
/// only (5 rows of the arm's 12, leather and chainmail 6, netherite 7), leggings the leg to the
/// shin (9 rows, chainmail 8) and the waist (rows 7-12), boots the lower leg and the sole.
/// Another mod's armour is taken to cover all of it.
fn armour_over(r: Region, worn: [u8; 4]) -> Vec<(f32, f32, f32, bool)> {
    use mat::*;
    let [head, chest, legs, feet] = worn;
    let mut v = Vec::new();
    match r {
        Region::Head if head != NONE => v.push((-99.0, 99.0, 1.0, false)),
        Region::Torso => {
            if chest != NONE {
                v.push((-99.0, if chest == CHAINMAIL { 9.0 } else { 99.0 }, 1.0, false));
            }
            if legs != NONE {
                v.push((7.0, if legs == CHAINMAIL { 11.0 } else { 99.0 }, 0.5, false));
            }
        }
        Region::LeftUpperArm | Region::LeftForearm | Region::RightUpperArm | Region::RightForearm if chest != NONE => {
            let rows = match chest {
                LEATHER | CHAINMAIL => 6.0,
                NETHERITE => 7.0,
                OTHER => 99.0,
                _ => 5.0,
            };
            // The arm's box starts 2 above its shoulder pivot.
            v.push((-99.0, -2.0 + rows, 1.0, true));
        }
        Region::LeftThigh | Region::RightThigh | Region::LeftShin | Region::RightShin => {
            if legs != NONE {
                let rows = match legs {
                    CHAINMAIL => 8.0,
                    OTHER => 99.0,
                    _ => 9.0,
                };
                v.push((-99.0, rows, 0.4, false));
            }
            if feet != NONE {
                v.push((if feet == OTHER { -99.0 } else { 6.0 }, 99.0, 0.9, false));
            }
        }
        _ => {}
    }
    v
}

/// The blood shell's bands down a region: (top, bottom, how far out, on a sleeve). On armour
/// where armour shows (the outermost piece where two overlap), just over it; on the skin
/// elsewhere, as without armour.
fn stain_bands(r: Region, worn: [u8; 4]) -> Vec<(f32, f32, f32, bool)> {
    let over = armour_over(r, worn);
    let skin = if r == Region::Head { HEAD_SHELL + 0.01 } else { SHELL + 0.01 };
    let mut cuts: Vec<f32> = vec![-99.0, 99.0];
    for o in &over {
        cuts.extend([o.0.clamp(-99.0, 99.0), o.1.clamp(-99.0, 99.0)]);
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup();
    let mut out: Vec<(f32, f32, f32, bool)> = Vec::new();
    for w in cuts.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        let (grow, sleeve) = over
            .iter()
            .filter(|o| o.0 <= mid && mid < o.1)
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map_or((skin, false), |o| (o.2 + 0.06, o.3));
        if let Some(last) = out.last_mut()
            && last.2 == grow
            && last.3 == sleeve
        {
            last.1 = w[1];
            continue;
        }
        out.push((w[0], w[1], grow, sleeve));
    }
    out
}

// ---- the client tick: bodies, pendulums, overlays ----------------------------------------------

pub fn tick(host: &mut dyn ClientHost) {
    let (local, players): (Option<(u32, u128)>, Vec<(u32, u128)>) = {
        let c = client();
        let local = host.local_player().map(|p| (p.entity().id(), p.uuid()));
        let players = c.appearances.values().map(|a| (a.entity as u32, (a.uuid_hi as u128) << 64 | a.uuid_lo as u64 as u128)).collect();
        (local, players)
    };
    let mut all: Vec<(u32, u128)> = players;
    if let Some(l) = local {
        if !all.iter().any(|(e, _)| *e == l.0) {
            all.push(l);
        }
    }
    let mut bodies = HashMap::new();
    for (entity, uuid) in all {
        if host.entity(entity).is_none() {
            continue;
        }
        if let Some(b) = BODY.get_existing(host, Holder::Player(uuid)).ok().flatten() {
            bodies.insert(entity, (uuid, b));
        }
    }
    // Pendulums for loose limbs.
    let motion: HashMap<u32, ([f64; 3], f32)> = bodies
        .keys()
        .filter_map(|&e| {
            let ent = host.entity(e)?;
            Some((e, (ent.position(&*host)?, ent.body_yaw(&*host).unwrap_or(0.0))))
        })
        .collect();
    // Overlays to paint: who, their skin width, armour, game time.
    let now = host.local_player().and_then(|p| p.entity().level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0);
    let mut paints: Vec<(u32, u128, bool, u16, bool)> = Vec::new();
    for (&e, (_, b)) in &bodies {
        let local = local.is_some_and(|l| l.0 == e);
        let (slim, _) = skin_of(&*host, e, local);
        let (cov, worn) = covered(&*host, e);
        paints.push((e, bodies[&e].0, slim, cov, worn[0] == mat::NONE));
        let _ = b;
    }
    let mut work: Vec<(u32, String, Vec<u8>, bool, bool)> = Vec::new();
    let mut frees: Vec<String> = Vec::new();
    {
        let mut v = vis();
        v.tick += 1;
        let t = v.tick;
        v.sims.retain(|e, _| bodies.contains_key(e));
        for (&e, (_, b)) in &bodies {
            if !Sim::needed(b) {
                v.sims.remove(&e);
                continue;
            }
            let sim = v.sims.entry(e).or_default();
            if sim.epoch != b.epoch {
                *sim = Sim::default();
                sim.epoch = b.epoch;
            }
            if let Some(&(pos, yaw)) = motion.get(&e) {
                sim.tick(b, pos, yaw);
            }
        }
        for (e, uuid, slim, cov, bare_head) in paints {
            let b = &bodies[&e].1;
            let key = paint::key(b, slim, cov, bare_head, now);
            if v.overlays.get(&e).is_some_and(|o| o.key == key) {
                if let Some(o) = v.overlays.get_mut(&e) {
                    o.seen = t;
                }
                continue;
            }
            let faces = v.faces.entry(slim).or_insert_with(|| faces(slim)).clone();
            let canvas = paint::paint(b, &faces, slim, cov, bare_head, uuid, now);
            let empty = canvas.is_empty();
            let id = format!("goudatry:injury/overlay_{e}");
            let fresh = !v.overlays.contains_key(&e);
            v.overlays.insert(e, Overlay { id: id.clone(), key, empty, seen: t });
            if !empty || !fresh {
                work.push((e, id, canvas.px, fresh, empty));
            }
        }
        // Players out of sight for ten seconds give their image back.
        let stale: Vec<u32> = v.overlays.iter().filter(|(e, o)| !bodies.contains_key(e) && t.saturating_sub(o.seen) > 200).map(|(e, _)| *e).collect();
        for e in stale {
            if let Some(o) = v.overlays.remove(&e) {
                frees.push(o.id);
            }
            v.geo.retain(|(ge, _), _| *ge != e);
        }
        v.bodies = bodies;
    }
    for id in frees {
        if let Ok(i) = Identifier::parse(&id) {
            let _ = host.free_dynamic_texture(&i);
        }
    }
    for (e, id, px, fresh, _) in work {
        let Ok(i) = Identifier::parse(&id) else { continue };
        let ok = if fresh {
            host.create_dynamic_texture(&i, paint::W as u32, paint::H as u32, &px).is_ok()
        } else {
            host.update_dynamic_texture(&i, paint::W as u32, paint::H as u32, &px).is_ok()
                || host.create_dynamic_texture(&i, paint::W as u32, paint::H as u32, &px).is_ok()
        };
        if !ok {
            let mut v = vis();
            v.overlay_failures += 1;
            if let Some(o) = v.overlays.get_mut(&e) {
                o.empty = true;
            }
        }
    }
}

/// A player's skin sprite and arm width (the local player's own when it's them).
fn skin_of(host: &dyn ClientHost, entity: u32, local: bool) -> (bool, String) {
    let hash = client().appearances.get(&entity).map(|a| a.skin.clone()).unwrap_or_default();
    let (sprite, slim) = super::render::skin_sprite(host, entity, local, &hash);
    (slim, sprite)
}

// ---- what a part shows --------------------------------------------------------------------------

/// The marks, scars and dressings of a region, laid out (none if it's covered or missing).
fn patches(body: &Body, r: Region, slim: bool) -> (Vec<Patch>, bool) {
    let rs = body.r(r);
    let w = &rs.wound;
    if w.bandaged && (w.severity > 0.0 || w.open) {
        let mut v: Vec<Patch> = w.marks.iter().filter(|m| m.kind != MarkKind::Bruise).filter_map(|m| marks::mark_patch(r, slim, m)).collect();
        if v.is_empty() {
            let strongest = w.marks.iter().max_by(|a, b| a.severity.total_cmp(&b.severity));
            v.extend(strongest.and_then(|m| marks::mark_patch(r, slim, m)));
        }
        if v.is_empty() {
            v.extend(marks::default_dressing(r, slim));
        }
        return (v, true);
    }
    let mut v: Vec<Patch> = w.marks.iter().filter_map(|m| marks::mark_patch(r, slim, m)).collect();
    if v.is_empty() {
        v.extend(marks::generic_patch(r, slim, w));
    }
    (v, false)
}

fn has_content(body: &Body, part: Part, covered: u16, sim: Option<&Sim>, partial: f32) -> bool {
    for &r in part.regions() {
        if body.missing(r) {
            continue;
        }
        if covered & bit(r) == 0 {
            let rs = body.r(r);
            if !rs.wound.marks.is_empty() || !rs.scars.is_empty() || (rs.wound.open && rs.wound.severity > 0.0) || rs.wound.bandaged {
                return true;
            }
            if limp::wrecked(body, r) {
                return true;
            }
        }
        if body.stains.levels[r.idx()] > 0 {
            return true;
        }
    }
    if part == Part::Head && paint::pallor_alpha(body.blood) > 0 && covered & bit(Region::Head) == 0 {
        return true;
    }
    if let (Some(l), Some(s)) = (part.limb(), sim) {
        if s.sample(l, partial).active() {
            return true;
        }
    }
    false
}

/// Whether Phase 2 already draws this part itself (a stump, a lost head, a missing limb).
fn amputation_owns(body: &Body, part: Part) -> bool {
    match part {
        Part::Head => body.beheaded || body.missing(Region::Head),
        Part::Body => false,
        _ => part.regions().iter().any(|&r| body.missing(r)),
    }
}

// ---- building a part ---------------------------------------------------------------------------

fn geo_key(body: &Body, part: Part, slim: bool, covered: u16, outer: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (part, slim, covered, outer).hash(&mut h);
    for &r in part.regions() {
        let rs = body.r(r);
        let w = &rs.wound;
        (body.missing(r), w.bandaged, w.open, (w.severity * 3.0).ceil() as i32, w.visual_seed, w.bleeding()).hash(&mut h);
        for m in &w.marks {
            (m.kind as u8, m.site, m.level(), m.peak_level(), m.bleeding, m.seed).hash(&mut h);
        }
        (limp::wrecked(body, r), body.stains.levels[r.idx()] > 0).hash(&mut h);
    }
    h.finish()
}

fn group<'a>(groups: &'a mut Vec<Group>, sprite: &'static str, tint: u32) -> &'a mut Vec<ModelPolygon> {
    if let Some(k) = groups.iter().position(|g| g.sprite == sprite && g.tint == tint) {
        return &mut groups[k].polys;
    }
    groups.push(Group { sprite, tint, polys: Vec::new() });
    &mut groups.last_mut().unwrap().polys
}

/// Texture coordinates for a plane rectangle, the tile repeating every 4 texels (cells never cross
/// a repeat: they sit on a half-texel grid).
fn tiled(r: Rect) -> [f32; 4] {
    let (u, v) = ((r[0] / 4.0).rem_euclid(1.0), (r[1] / 4.0).rem_euclid(1.0));
    [u, v, (u + (r[2] - r[0]) / 4.0).min(1.0), (v + (r[3] - r[1]) / 4.0).min(1.0)]
}

fn rgb(argb: u32) -> u32 {
    argb & 0xFF_FFFF
}

/// Tissue inside a patch's openings (`InjuryWoundMesh.submit`, JAVA_VISUALS_SPEC 3.4).
fn tissue(p: &Patch, open: &HashSet<(Face, i32, i32)>, groups: &mut Vec<Group>) {
    let face = p.face;
    let front = p.front();
    let burn = p.kind == Some(MarkKind::Burn);
    let tint = if burn { 0x64_3B37 } else { WHITE };
    let z = front + p.depth;
    let key = |x: f32, y: f32| (face, (x * 2.0).round() as i32, (y * 2.0).round() as i32);
    for (k, c) in p.openings().enumerate() {
        let r: Rect = [c.x, c.y, c.x + c.size, c.y + c.size];
        group(groups, MUSCLE, tint).push(bodymesh::plane_quad(face, r, z, tiled(r), false));
        // Walls on the edges no other opening shares.
        let step = c.size;
        let sides = [
            ((c.x - step, c.y), [c.x, c.y], [c.x, c.y + step], [1.0, 0.0, 0.0]),
            ((c.x + step, c.y), [c.x + step, c.y + step], [c.x + step, c.y], [-1.0, 0.0, 0.0]),
            ((c.x, c.y - step), [c.x + step, c.y], [c.x, c.y], [0.0, 1.0, 0.0]),
            ((c.x, c.y + step), [c.x, c.y + step], [c.x + step, c.y + step], [0.0, -1.0, 0.0]),
        ];
        for ((nx, ny), a, b, towards) in sides {
            if open.contains(&key(nx, ny)) {
                continue;
            }
            group(groups, MUSCLE, tint).push(bodymesh::plane_wall(face, a, b, front, z, FULL, towards));
        }
        if p.tier >= 3 && !burn {
            if p.region != Region::Torso {
                if k == 0 || noise(c.x.to_bits() as i32, c.y.to_bits() as i32) > 0.6 {
                    let i = c.size * 0.16;
                    group(groups, BONE, WHITE).push(bodymesh::plane_quad(face, [r[0] + i, r[1] + i, r[2] - i, r[3] - i], z - 0.025, FULL, false));
                }
            } else if face.is_side() {
                let cy = c.y + c.size / 2.0;
                if cy < 5.5 && ((c.y * 2.0).floor() as i32).rem_euclid(3) == 0 {
                    bodymesh::plane_cube(face, [r[0], c.y, z - 0.18], [r[2], c.y + 0.18, z - 0.12], FULL, group(groups, BONE, 0xE8_DCC8));
                } else if noise(c.x.to_bits() as i32, c.y.to_bits() as i32) > 0.24 {
                    let heart = face == Face::Front && c.y > 3.0 && c.y < 6.5 && (c.x + c.size / 2.0).abs() < 0.9;
                    let (organ, peak) = if heart {
                        (0xAE_343D, 0.34)
                    } else if c.y < 6.2 {
                        (0xF4_A9B5, 0.23)
                    } else {
                        (0xC8_6E90, 0.23)
                    };
                    let i = c.size * 0.12;
                    bodymesh::plane_cube(face, [r[0] + i, r[1] + i, z - peak], [r[2] - i, r[3] - i, z - 0.02], FULL, group(groups, MUSCLE, organ));
                }
            }
        }
        if p.stage == Stage::Clotted && c.n > 0.36 {
            let clot = if c.n > 0.78 { 0x28_0A0D } else { 0x3A_0E13 };
            group(groups, WHITE_SPRITE, clot).push(bodymesh::plane_quad(face, r, front + (p.depth * 0.3).min(0.12), FULL, false));
        }
    }
}

/// Gauze pads and their blood over a dressed wound (`InjuryTraumaMesh.java:364-398`).
fn dressing(p: &Patch, vis_front: f32, groups: &mut Vec<Group>) {
    let face = p.face;
    let b = p.bounds();
    let (lo, hi) = (p.plane.0, p.plane.1);
    let x0 = (b[0] - 0.34).max(lo[0] + 0.03);
    let y0 = (b[1] - 0.34).max(lo[1] + 0.03);
    let x1 = (b[2] + 0.34).min(hi[0] - 0.03);
    let y1 = (b[3] + 0.34).min(hi[1] - 0.03);
    let base = vis_front - 0.025;
    bodymesh::plane_cube(face, [x0, y0, base - 0.15], [x1, y1, base], FULL, group(groups, BANDAGE, WHITE));
    if p.kind != Some(MarkKind::Bruise) {
        let blot = if p.healed < 0.3 {
            0x70_1820
        } else if p.healed < 0.65 {
            0x60_3024
        } else {
            0x70_4C38
        };
        for c in &p.cells {
            if c.n <= 0.30 + 0.45 * (1.0 - p.healed) {
                group(groups, WHITE_SPRITE, blot).push(bodymesh::plane_quad(face, [c.x, c.y, c.x + c.size, c.y + c.size], base - 0.178, FULL, false));
            }
        }
    }
}

/// A destroyed-but-attached segment (`WreckedLimbLayer`): a film of blood, torn flesh and three
/// splinters of bone. Over the outer layer so a sleeve doesn't hide it.
fn wreck(r: Region, slim: bool, uuid: u128, groups: &mut Vec<Group>) {
    let (hi, lo) = ((uuid >> 64) as u64, uuid as u64);
    let x = hi ^ lo;
    let hash = (x as i32) ^ ((x >> 32) as i32);
    let seed = hash.wrapping_mul(31).wrapping_add((r.idx() as i32).wrapping_mul(977));
    let (b0, b1) = site::segment_box(r, slim);
    let out = 0.32;
    bodymesh::cube([b0[0] - out, b0[1] - 0.02, b0[2] - out], [b1[0] + out, b1[1] + 0.02, b1[2] + out], FULL, group(groups, FILM, 0x5A_0A10));
    for (fi, face) in [Face::Front, Face::Back, Face::NegX, Face::PosX].into_iter().enumerate() {
        let plane = face.plane_box((b0, b1));
        let (w, h) = (plane.1[0] - plane.0[0], plane.1[1] - plane.0[1]);
        let across = if fi < 2 { w.round().max(1.0) as i32 } else { 4 };
        let down = h.round().max(1.0) as i32;
        let (cw, ch) = (w / across as f32, h / down as f32);
        for i in 0..across {
            for j in 0..down {
                if hash01(seed, fi as i32, i, j) > 0.5 {
                    continue;
                }
                let k = 0.55 + 0.4 * hash01(seed + 7, fi as i32, i, j);
                let grey = ((k * 4.0).round() / 4.0 * 255.0) as u32;
                let x0 = plane.0[0] + cw * i as f32;
                let y0 = plane.0[1] + ch * j as f32;
                group(groups, MUSCLE, grey << 16 | grey << 8 | grey)
                    .push(bodymesh::plane_quad(face, [x0, y0, x0 + cw, y0 + ch], plane.0[2] - 0.34, tiled([x0, y0, x0 + cw, y0 + ch]), false));
            }
        }
    }
    for k in 0..3 {
        let fi = ((hash01(seed + 101, k, 0, 0) * 4.0) as i32) & 3;
        let face = [Face::Front, Face::Back, Face::NegX, Face::PosX][fi as usize];
        let plane = face.plane_box((b0, b1));
        let y = plane.0[1] + (plane.1[1] - plane.0[1]) * (0.2 + 0.6 * hash01(seed + 103, k, 1, 0));
        let length = 1.0 + 0.6 * hash01(seed + 107, k, 2, 0);
        let cx = (plane.0[0] + plane.1[0]) / 2.0;
        let fz = plane.0[2];
        bodymesh::plane_cube(face, [cx - 0.35, y - 0.6, fz - length], [cx + 0.35, y + 0.6, fz + 0.6], FULL, group(groups, BONE, 0xE8_DCC8));
    }
}

fn build(body: &Body, uuid: u128, part: Part, slim: bool, covered: u16, outer: bool, overlay: bool, worn: [u8; 4]) -> Geo {
    let slim_part = slim && part.arm();
    let base_box = part.base_box(slim);
    let (o, s) = box_of(base_box);
    let ((bu, bv), outer_tex, outer_grow) = part.tex();
    let fronts = bodymesh::fronts(base_box);
    let mut holes: HashMap<Face, Vec<Rect>> = HashMap::new();
    let mut open: HashSet<(Face, i32, i32)> = HashSet::new();
    let mut groups = Vec::new();
    let mut trails = Vec::new();
    let vis_front: HashMap<Face, f32> = fronts.iter().map(|(&f, &z)| (f, z - if outer { outer_grow } else { 0.0 })).collect();
    for &r in part.regions() {
        if body.missing(r) || covered & bit(r) != 0 {
            continue;
        }
        let (ps, dressed) = patches(body, r, slim_part);
        for p in &ps {
            if dressed {
                dressing(p, vis_front.get(&p.face).copied().unwrap_or(p.front()), &mut groups);
                continue;
            }
            for c in p.openings() {
                holes.entry(p.face).or_default().push([c.x, c.y, c.x + c.size, c.y + c.size]);
                // A whole-pixel cell counts as its four halves for neighbours.
                let n = (c.size / marks::CELL).round().max(1.0) as i32;
                for i in 0..n {
                    for j in 0..n {
                        open.insert((p.face, ((c.x + i as f32 * marks::CELL) * 2.0).round() as i32, ((c.y + j as f32 * marks::CELL) * 2.0).round() as i32));
                    }
                }
            }
            if let Some(kind) = p.kind {
                for c in p.cells.iter().filter(|c| !c.open) {
                    let h = marks::rise(kind, p.stage, p.level, p.healed, c.n);
                    if h > 0.0 {
                        let z = vis_front.get(&p.face).copied().unwrap_or(p.front()) - 0.05;
                        let col = rgb(marks::colour(kind, p.stage, p.level, p.healed, c.n));
                        bodymesh::plane_cube(p.face, [c.x, c.y, z - h], [c.x + c.size, c.y + c.size, z], FULL, group(&mut groups, WHITE_SPRITE, col));
                    }
                }
            }
            if p.bleeding && p.level >= 3 && p.openings().next().is_some() {
                trails.push(p.clone());
            }
        }
        if limp::wrecked(body, r) {
            wreck(r, slim_part, uuid, &mut groups);
        }
    }
    // Tissue for every opening (second pass, once all openings are known for wall sharing).
    for &r in part.regions() {
        if body.missing(r) || covered & bit(r) != 0 {
            continue;
        }
        let (ps, dressed) = patches(body, r, slim_part);
        if dressed {
            continue;
        }
        for p in &ps {
            tissue(p, &open, &mut groups);
        }
    }
    let limb = part.limb();
    let lines: Vec<f32> = limb.map(|l| bodymesh::bend_lines(if l.leg() { 6.0 } else { 4.0 }).to_vec()).unwrap_or_default();
    let cut = Cut { holes: Some(&holes), front: Some(&fronts), split_y: &lines, keep_y: None, rims: false };
    let mut skin = bodymesh::cut(&baked(o, s, (bu, bv), 0.0, 64), &cut);
    if outer {
        let rim = Cut { rims: true, ..cut.clone() };
        skin.extend(bodymesh::cut(&baked(o, s, outer_tex, outer_grow, 64), &rim));
    }
    let marks_shell = if overlay {
        let grow = if part == Part::Head { HEAD_SHELL } else { SHELL };
        bodymesh::cut(&baked(o, s, (bu, bv), grow, OVERLAY_H), &cut)
    } else {
        Vec::new()
    };
    let mut stain_shell = Vec::new();
    if overlay {
        let joint = limb.map(|l| if l.leg() { 6.0 } else { 4.0 });
        for &r in part.regions() {
            if body.missing(r) || body.stains.levels[r.idx()] == 0 {
                continue;
            }
            // On armour where armour shows, on the skin where it doesn't (a sleeve stops above
            // the elbow: a bloody fist is skin). Armour shows only others' blood (the third
            // tile): a player's own bleeds under it.
            let skin = if r == Region::Head { HEAD_SHELL + 0.01 } else { SHELL + 0.01 };
            let keep = joint.map_or((-99.0, 99.0), |j| if site::is_lower(r) { (j, 99.0) } else { (-99.0, j) });
            for (y0, y1, grow, sleeve) in stain_bands(r, worn) {
                let (ya, yb) = (y0.max(keep.0), y1.min(keep.1));
                if yb - ya < 1e-3 {
                    continue;
                }
                let tile = if grow == skin { 64 } else { 128 };
                let mut polys = baked(o, s, (bu, bv + tile), grow, OVERLAY_H);
                if slim_part && sleeve {
                    // A chestplate's sleeve is the wide arm's, grown 1: a slim arm's blood is
                    // stretched across it, not left off-centre inside it.
                    fit_x(&mut polys, site::part_box(r, true), site::part_box(r, false), grow);
                }
                let bare = grow < 0.6 && covered & bit(r) == 0;
                let keep_y = (ya > -98.0 || yb < 98.0).then_some((ya, yb));
                let c = Cut { holes: if bare { Some(&holes) } else { None }, front: Some(&fronts), split_y: &lines, keep_y, rims: false };
                stain_shell.extend(bodymesh::cut(&polys, &c));
            }
        }
    }
    Geo { key: 0, skin, groups, marks_shell, stain_shell, trails, vis_front }
}

/// The blood running from a bleeding wound this frame (`InjuryTraumaMesh.java:258-266`,
/// `:341-362`): drips under the openings and, on a side, a trail that grows and resets.
fn trails(p: &Patch, vis_front: f32, time: i64, out: &mut Vec<ModelPolygon>) {
    let face = p.face;
    let z = vis_front - 0.034;
    let mut low: Option<(f32, f32)> = None;
    for c in p.openings() {
        if c.n > 0.64 {
            out.push(bodymesh::plane_quad(face, [c.x + 0.11, c.y + c.size, c.x + c.size - 0.11, c.y + c.size + 0.28], z, FULL, false));
        }
        let bottom = c.y + c.size;
        if low.is_none_or(|(_, y)| bottom > y) {
            low = Some((c.x + c.size / 2.0, bottom));
        }
    }
    if !face.is_side() {
        return;
    }
    let Some((mut x, mut y)) = low else { return };
    let bottom = p.plane.1[1] - 0.08 - 0.06 * noise(p.seed, 3);
    let n = 2 + ((time / 3) as i32).wrapping_add(p.seed).rem_euclid(4);
    for i in 0..n {
        let w = 0.19 - 0.023 * i as f32;
        let next = (y + 0.39).min(bottom);
        if next <= y {
            break;
        }
        x = (x + (noise(p.seed, 40 + i) - 0.5) * 0.12).clamp(p.plane.0[0] + 0.15 + w / 2.0, p.plane.1[0] - 0.15 - w / 2.0);
        out.push(bodymesh::plane_quad(face, [x - w / 2.0, y, x + w / 2.0, next], vis_front - 0.032, FULL, false));
        y = next;
    }
}

// ---- drawing -------------------------------------------------------------------------------------

/// Which parts this player shows injuries on, left out of the vanilla model this frame.
pub fn player_pre(host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) {
    let id = event.player.id;
    let (cov, _) = covered(host, id);
    let mut v = vis();
    let Some((_, body)) = v.bodies.get(&id) else {
        v.frame.remove(&id);
        return;
    };
    let body = body.clone();
    let sim = v.sims.get(&id).cloned();
    let mut parts = Vec::new();
    for part in PARTS {
        if amputation_owns(&body, part) {
            continue;
        }
        if has_content(&body, part, cov, sim.as_ref(), 1.0) {
            parts.push(part);
        }
    }
    for p in &parts {
        event.hidden.hide(p.humanoid().0);
    }
    if parts.is_empty() {
        v.frame.remove(&id);
    } else {
        v.frame.insert(id, (parts, cov));
    }
}

/// Whether `player_pre` took over a part this frame (the lowered body skips it).
pub fn owns(entity: u32, part: HumanoidPart) -> bool {
    let v = vis();
    v.frame.get(&entity).is_some_and(|(ps, _)| ps.iter().any(|p| p.humanoid().0 == part || p.humanoid().1 == part))
}

fn pose_of(parts: &PosedParts, p: HumanoidPart) -> Option<(PartPose, bool)> {
    parts.get(p).map(|pp| (pp.pose, pp.visible))
}

/// Draw the parts `player_pre` took over, in the model's frame (`render.rs` sets it up).
pub fn player_post(host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
    let id = event.player.id;
    let Some(parts) = event.parts else { return };
    let (worn_parts, cov) = match vis().frame.get(&id) {
        Some((p, c)) => (p.clone(), *c),
        None => return,
    };
    let (slim, sprite) = skin_of(host, id, event.who.local);
    let drop = super::render::look_of(id).map_or(0.0, |l| l.drop);
    let sprite = sprite.as_str();
    let (_, worn) = covered(host, id);
    let draw = &mut *event.draw;
    let partial = draw.partial();
    let time = draw.game_time();
    draw.push();
    draw.scale([1.0, -1.0, -1.0]);
    // Vanilla draws players at 15/16 size (`AvatarRenderer.scale`); this frame is at the feet, unscaled.
    draw.scale([PLAYER_SCALE; 3]);
    draw.translate([0.0, -1.501 + drop, 0.0]);
    for part in worn_parts {
        let (base, outer) = part.humanoid();
        // The base part reads as hidden (we hid it); its own pose is still vanilla's.
        let Some((pose, _)) = pose_of(parts, base) else { continue };
        let outer_on = pose_of(parts, outer).is_some_and(|(_, v)| v);
        draw_part(draw, id, part, pose, outer_on, sprite, slim, cov, worn, partial, time, false, None);
    }
    draw.pop();
}

#[allow(clippy::too_many_arguments)]
fn draw_part(
    draw: &mut dyn BlockEntityDrawContext,
    id: u32,
    part: Part,
    mut pose: PartPose,
    outer: bool,
    sprite: &str,
    slim: bool,
    cov: u16,
    worn: [u8; 4],
    partial: f32,
    time: i64,
    first_person: bool,
    fixed_bend: Option<f32>,
) {
    // The first-person arm is drawn bare (vanilla draws no armour sleeve on it): its blood sits
    // on the skin, not where a chestplate's sleeve would be.
    let worn = if first_person { [worn[0], mat::NONE, worn[2], worn[3]] } else { worn };
    let mut v = vis();
    let Some((uuid, body)) = v.bodies.get(&id).cloned() else { return };
    let overlay = v.overlays.get(&id).filter(|o| !o.empty).map(|o| o.id.clone());
    let hang: Option<Hang> = part.limb().and_then(|l| v.sims.get(&id).map(|s| s.sample(l, partial)));
    let worn_bits = worn.iter().enumerate().fold(0u64, |a, (i, w)| a | (u64::from(*w) << (4 * i + 1)));
    let key = geo_key(&body, part, slim, cov, outer) ^ u64::from(overlay.is_some()) ^ (worn_bits << 40);
    let stale = v.geo.get(&(id, part)).is_none_or(|g| g.key != key);
    if stale {
        let mut g = build(&body, uuid, part, slim, cov, outer, overlay.is_some(), worn);
        g.key = key;
        v.geo.insert((id, part), g);
    }
    let Some(geo) = v.geo.get(&(id, part)).cloned() else { return };
    v.drawn_parts += 1;
    drop(v);

    // The limp hang at the shoulder or hip, and the bend at the elbow or knee.
    let mut angle = 0.0;
    if let Some(b) = fixed_bend {
        // The ragdoll bends it.
        angle = b;
    } else if let (Some(h), Some(l)) = (hang, part.limb()) {
        if h.active() {
            let authored = pose.x_rot;
            if h.upper_loose >= 0.002 && !first_person {
                let q = limp::slerp(limp::rot_zyx(pose.z_rot, pose.y_rot, pose.x_rot), limp::rot_zyx(h.roll, 0.0, h.pitch), h.upper_loose);
                let (x, y, z) = limp::to_zyx(q);
                pose.x_rot = x;
                pose.y_rot = y;
                pose.z_rot = z;
            }
            angle = h.bend_angle(l.leg(), if first_person { 0.0 } else { authored });
        }
    }
    let joint = part.limb().map(|l| if l.leg() { 6.0 } else { 4.0 });
    let finish = |mut polys: Vec<ModelPolygon>| -> ModelPart {
        if let (Some(j), true) = (joint, angle != 0.0) {
            bodymesh::bend(&mut polys, j, angle);
        }
        ModelPart::new(polys, Vec::new(), pose)
    };
    // Blood loss turns the bare face cold and grey.
    let skin_tint = if part == Part::Head && worn[0] == mat::NONE { paint::pallor_tint(body.blood) } else { WHITE };
    if !draw.model_part(&finish(geo.skin.clone()), sprite, skin_tint) {
        draw.model_part(&finish(geo.skin.clone()), "goudatry:entity/injury/skin_fallback", skin_tint);
    }
    for g in &geo.groups {
        draw.model_part(&finish(g.polys.clone()), g.sprite, g.tint);
    }
    if let Some(ov) = &overlay {
        if !geo.marks_shell.is_empty() {
            draw.model_part(&finish(geo.marks_shell.clone()), ov, WHITE);
        }
        if !geo.stain_shell.is_empty() {
            draw.model_part(&finish(geo.stain_shell.clone()), ov, WHITE);
        }
    }
    if !geo.trails.is_empty() {
        let mut t = Vec::new();
        for p in &geo.trails {
            let vf = geo.vis_front.get(&p.face).copied().unwrap_or(p.front());
            trails(p, vf - 0.3, time, &mut t);
        }
        draw.model_part(&finish(t), WHITE_SPRITE, 0x70_1621);
    }
}

/// A downed player's part (0 head, 1 body, 2 right arm, 3 left arm, 4 right leg, 5 left leg)
/// under the pose the ragdoll set up (`ragdoll/draw.rs`), its pivot at the origin, bent `bend`
/// at the elbow or knee, with its wounds. False when it has none to show: the ragdoll draws the
/// plain skin then.
#[allow(clippy::too_many_arguments)]
pub fn ragdoll_part(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, id: u32, local: bool, index: usize, bend: f32) -> bool {
    let Some(&part) = PARTS.get(index) else { return false };
    let (cov, worn) = covered(host, id);
    {
        let v = vis();
        let Some((_, body)) = v.bodies.get(&id) else { return false };
        if amputation_owns(body, part) || !has_content(body, part, cov, v.sims.get(&id), 1.0) {
            return false;
        }
    }
    let (slim, sprite) = skin_of(host, id, local);
    let partial = draw.partial();
    let time = draw.game_time();
    draw_part(draw, id, part, PartPose::ZERO, true, &sprite, slim, cov, worn, partial, time, false, Some(bend));
    true
}

/// The local player's first-person arm, with its wounds, overlay and elbow bend.
pub fn arm(host: &dyn ClientHost, event: &mut RenderArmEvent<'_>) -> bool {
    let id = event.player_entity_id as u32;
    let part = if event.left { Part::LeftArm } else { Part::RightArm };
    let (slim, sprite) = skin_of(host, id, true);
    let (cov, worn) = covered(host, id);
    let show = {
        let v = vis();
        let Some((_, body)) = v.bodies.get(&id) else { return false };
        if amputation_owns(body, part) {
            return false;
        }
        has_content(body, part, cov, v.sims.get(&id), 1.0)
    };
    if !show {
        return false;
    }
    let draw = &mut *event.draw;
    let partial = draw.partial();
    let time = draw.game_time();
    draw_part(draw, id, part, first_person_arm_pose(event.left, slim), true, &sprite, slim, cov, worn, partial, time, true, None);
    true
}

/// Vanilla's first-person arm pose (`AvatarRenderer.renderHand`: the arm's reset pose, at its
/// shoulder pivot, tipped 0.1 rad outwards). The hook's pose stack starts at the model's origin,
/// so the pivot has to come from here; at zero the arm sat low and too far in (Jack's
/// play-test, Dec 12).
pub fn first_person_arm_pose(left: bool, slim: bool) -> PartPose {
    let side = if left { 1.0 } else { -1.0 };
    PartPose::offset_and_rotation(side * 5.0, if slim { 2.5 } else { 2.0 }, 0.0, 0.0, 0.0, -side * 0.1)
}

/// For `/injury diagnostics`.
pub fn stats() -> String {
    let v = vis();
    let shown = v.overlays.values().filter(|o| !o.empty).count();
    format!(
        "Body visuals: {} bodies seen, {} limp, {} overlays ({} failed), {} parts drawn",
        v.bodies.len(),
        v.sims.len(),
        shown,
        v.overlay_failures,
        v.drawn_parts
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::body::{HitPlace, Impact};
    use crate::injury::site::Site;

    fn area(polys: &[ModelPolygon], face: Face) -> f32 {
        polys
            .iter()
            .filter(|p| Face::from_normal(p.normal) == face)
            .map(|p| {
                let a = face.plane(p.vertices[0].pos);
                let c = face.plane(p.vertices[2].pos);
                ((c[0] - a[0]) * (c[1] - a[1])).abs()
            })
            .sum()
    }

    fn slashed(severity_hp: f32) -> Body {
        let mut body = Body::fresh(1);
        let mut tissue = [0.0f32; 10];
        tissue[Region::RightForearm.idx()] = severity_hp;
        let place = HitPlace { site: Some(Site { face: Face::Front, u: 128, v: 128 }), seed: 77 };
        body.injure(&tissue, 20.0, Impact::Sharp, Some(MarkKind::Slash), Some(Region::RightForearm), 0.0, place);
        body
    }

    /// Bloody punches coat the fist on every side and the knuckles, not just the face hit.
    #[test]
    fn fist_blood_wraps_the_whole_hand() {
        use crate::injury::stains::{self, Striker};
        struct Half;
        impl stains::Roll for Half {
            fn f(&mut self) -> f64 {
                0.5
            }
        }
        let mut body = Body::fresh(1);
        for _ in 0..3 {
            stains::struck_bleeder(&mut body, Striker::Fists, 5.0, crate::injury::body::RED_BLOOD, &mut Half, 0);
        }
        let faces = faces(false);
        let canvas = paint::paint(&body, &faces, false, 0, false, 1, 20);
        for face in [Face::Front, Face::Back, Face::NegX, Face::PosX, Face::Bottom] {
            let m = faces[&Region::RightForearm].iter().find(|m| m.face == face).copied().unwrap();
            let t = m.texels();
            let mut painted = 0;
            for y in t[1]..t[3] {
                for x in t[0]..t[2] {
                    let k = (((y + paint::W as i32) as usize) * paint::W + x as usize) * 4;
                    painted += usize::from(canvas.px[k + 3] > 0);
                }
            }
            assert!(painted > 4, "{face:?} of the fist has no blood ({painted} texels)");
        }
    }

    #[test]
    fn a_deep_slash_opens_the_arm_and_fills_it_with_tissue() {
        let body = slashed(12.0);
        assert!(!body.r(Region::RightForearm).wound.marks.is_empty());
        let g = build(&body, 5, Part::RightArm, false, 0, true, true, [mat::NONE; 4]);
        let whole = build(&Body::fresh(1), 5, Part::RightArm, false, 0, true, true, [mat::NONE; 4]);
        assert!(area(&g.skin, Face::Front) < area(&whole.skin, Face::Front) - 0.2, "the skin is cut open");
        assert!(g.groups.iter().any(|gr| gr.sprite == MUSCLE && !gr.polys.is_empty()), "muscle inside");
        let total: usize = g.skin.len() + g.groups.iter().map(|gr| gr.polys.len()).sum::<usize>() + g.marks_shell.len();
        assert!(total < 2500, "{total} polygons is too many to send each frame");
    }

    #[test]
    fn only_others_blood_is_painted_for_armour() {
        use crate::injury::body::{Body, RED_BLOOD, Splat, SplatKind};
        let f = faces(false);
        let mut body = Body::fresh(1);
        let site = crate::injury::site::Site { face: Face::Front, u: 128, v: 128 };
        body.stains.add(Region::Torso, 6);
        body.stains.splat(Splat { region: Region::Torso, site, kind: SplatKind::Splash, size: 200, seed: 5, rgb: RED_BLOOD, born: 20, foreign: false });
        let w = paint::W;
        let tile = |c: &paint::Canvas, t: usize| c.px[t * w * w * 4..(t + 1) * w * w * 4].chunks_exact(4).any(|p| p[3] > 0);
        let own = paint::paint(&body, &f, false, 0, false, 1, 20);
        assert!(tile(&own, 1) && !tile(&own, 2));
        body.stains.splats[0].foreign = true;
        let theirs = paint::paint(&body, &f, false, 0, false, 1, 20);
        assert!(tile(&theirs, 1) && tile(&theirs, 2));
    }

    #[test]
    fn blood_sits_on_armour_only_where_it_shows() {
        use super::mat::*;
        // An iron chestplate: the upper arm's blood on the sleeve down to 3 (5 rows below the
        // box's top at -2), skin below it; the forearm's (and the fist's) all skin.
        let iron = [NONE, IRON, NONE, NONE];
        assert_eq!(stain_bands(Region::RightUpperArm, iron), vec![(-99.0, 3.0, 1.06, true), (3.0, 99.0, SHELL + 0.01, false)]);
        // Leggings to row 9, boots from 6: the boot is outermost where both are.
        let both = [NONE, NONE, IRON, IRON];
        assert_eq!(stain_bands(Region::RightShin, both), vec![(-99.0, 6.0, 0.46, false), (6.0, 99.0, 0.96, false)]);
        // Nothing worn (or an elytra): skin all the way.
        assert_eq!(stain_bands(Region::Torso, [NONE; 4]), vec![(-99.0, 99.0, SHELL + 0.01, false)]);
        assert_eq!(of("minecraft:elytra"), NONE);
        assert_eq!(of("minecraft:netherite_chestplate"), NETHERITE);
        assert_eq!(of("somemod:mythril_boots"), OTHER);
    }

    #[test]
    fn slim_arm_blood_fits_a_chestplate_sleeve() {
        // A chestplate's right sleeve is the wide arm (x -3..1) grown 1: -4..2.
        let slim = site::part_box(Region::RightForearm, true);
        let wide = site::part_box(Region::RightForearm, false);
        let (o, s) = box_of(slim);
        let mut polys = baked(o, s, (40, 80), 1.06, 128);
        fit_x(&mut polys, slim, wide, 1.06);
        let xs: Vec<f32> = polys.iter().flat_map(|p| p.vertices.iter().map(|v| v.pos[0])).collect();
        let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        assert!((lo + 4.06).abs() < 1e-3 && (hi - 2.06).abs() < 1e-3, "{lo} {hi}");
    }

    #[test]
    fn covered_wounds_leave_the_arm_whole() {
        let body = slashed(12.0);
        let g = build(&body, 5, Part::RightArm, false, bit(Region::RightForearm) | bit(Region::RightUpperArm), true, true, [mat::NONE, mat::IRON, mat::NONE, mat::NONE]);
        let whole = build(&Body::fresh(1), 5, Part::RightArm, false, 0, true, true, [mat::NONE; 4]);
        assert!((area(&g.skin, Face::Front) - area(&whole.skin, Face::Front)).abs() < 1e-3);
    }

    #[test]
    fn the_face_maps_cover_the_skin_net() {
        let f = faces(false);
        let head = &f[&Region::Head];
        assert_eq!(head.len(), 6);
        let front = head.iter().find(|m| m.face == Face::Front).unwrap();
        // The head's front is skin (8,8)-(16,16), so (16,16)-(32,32) in the overlay.
        assert_eq!(front.texels(), [16, 16, 32, 32]);
    }
}
