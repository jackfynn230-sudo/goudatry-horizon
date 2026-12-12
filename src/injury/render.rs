//! Drawing amputations on players (`InjuryRenderMask`, `InjuryWoundLayer`, the stump meshes):
//! missing parts left out of the vanilla model, the part that remains redrawn in the owner's own
//! skin with a cut face (flesh, bone, a bloody rim, or gauze once dressed), openings at the
//! shoulder, hip and neck, the whole body lowered when legless or kneeling, armour and held items
//! left off missing parts, and the first-person arm.
//!
//! Vanilla's arm and leg are one box each, and Horizon can hide a part but not cut it, so a lost
//! forearm hides the whole arm and redraws its upper half from the skin's own pixels.

use super::body::{Body, Region, bit};
use super::client::client;
use super::limbs;
use super::net::Appearance;
use mod_api::{
    AtlasRegion, BlockEntityDrawContext, ClientHost, CubeDeformation, CubeListBuilder, EquipmentRenderPart,
    EquipmentRenderSlot, Flow, Hand, HumanoidPart, Identifier, LayerDefinition, MeshDefinition, ModelPart, PartPose,
    PosedParts, RenderArmEvent, RenderHandEvent, RenderLivingPreEvent, RenderPlayerPostEvent, RenderPlayerPreEvent, RenderWornEquipmentEvent,
};

const STUMP_SHEET: &str = "goudatry:entity/injury/stump";
const FALLBACK_SKIN: &str = "goudatry:entity/injury/skin_fallback";
const WHITE: u32 = 0xFF_FFFF;

/// What a draw needs to know about one player.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub missing: u16,
    pub open: u16,
    pub beheaded: bool,
    pub drop: f32,
    pub skin: String,
}

impl Look {
    fn from_appearance(a: &Appearance) -> Look {
        Look {
            missing: a.missing,
            open: a.open,
            beheaded: a.beheaded,
            drop: f32::from(a.drop_milli) / 1000.0,
            skin: a.skin.clone(),
        }
    }
    pub fn missing(&self, r: Region) -> bool {
        self.missing & bit(r) != 0
    }
    fn lowered(&self) -> bool {
        self.drop > 0.001
    }
    fn is_whole(&self) -> bool {
        self.missing == 0 && !self.beheaded && !self.lowered()
    }
}

/// The local player's own body is newer than the last appearance packet: prefer it.
fn look_of(entity: u32) -> Option<Look> {
    let c = client();
    if c.local_entity == Some(entity) {
        if let Some(b) = &c.body {
            return Some(Look {
                missing: b.missing_mask(),
                open: b.open_stump_mask(),
                beheaded: b.beheaded,
                drop: b.stance_drop() as f32,
                skin: c.appearances.get(&entity).map(|a| a.skin.clone()).unwrap_or_default(),
            });
        }
    }
    c.appearances.get(&entity).map(Look::from_appearance)
}

// ---- hiding ----------------------------------------------------------------------------------

pub fn player_pre(event: &mut RenderPlayerPreEvent<'_>) {
    let Some(look) = look_of(event.player.id) else { return };
    if look.is_whole() {
        return;
    }
    if look.lowered() {
        // The whole body is redrawn lower in `player_post`.
        for part in [
            HumanoidPart::Head,
            HumanoidPart::Body,
            HumanoidPart::RightArm,
            HumanoidPart::LeftArm,
            HumanoidPart::RightLeg,
            HumanoidPart::LeftLeg,
        ] {
            event.hidden.hide(part);
        }
        return;
    }
    let pairs = [
        (Region::RightForearm, HumanoidPart::RightArm),
        (Region::LeftForearm, HumanoidPart::LeftArm),
        (Region::RightShin, HumanoidPart::RightLeg),
        (Region::LeftShin, HumanoidPart::LeftLeg),
    ];
    // Losing the lower part already hides the whole vanilla limb; the upper half is redrawn.
    for (lower, part) in pairs {
        if look.missing(lower) {
            event.hidden.hide(part);
        }
    }
    if look.beheaded {
        event.hidden.hide(HumanoidPart::Head);
    }
}

pub fn worn_equipment(event: &mut RenderWornEquipmentEvent<'_>) {
    let id = event.entity.id;
    let Some(look) = look_of(id) else { return };
    let (local_body, local) = {
        let c = client();
        (c.body.clone(), c.local_entity == Some(id))
    };
    let eq = &mut *event.equipment;
    let hide = |eq: &mut mod_api::EquipmentRender, slot| eq.hide(slot, EquipmentRenderPart::Base);
    if look.lowered() {
        // Armour would float at standing height over the lowered body.
        for slot in EquipmentRenderSlot::ALL {
            hide(eq, slot);
        }
        return;
    }
    if look.missing(Region::RightUpperArm) || look.missing(Region::LeftUpperArm) {
        hide(eq, EquipmentRenderSlot::Chest);
    }
    if look.missing(Region::RightThigh) || look.missing(Region::LeftThigh) {
        hide(eq, EquipmentRenderSlot::Legs);
    }
    if look.missing(Region::RightShin) || look.missing(Region::LeftShin) {
        hide(eq, EquipmentRenderSlot::Feet);
    }
    if look.beheaded {
        hide(eq, EquipmentRenderSlot::Head);
    }
    // A hand that can't hold shows nothing in it (main hand = right arm).
    let (right_ok, left_ok) = match (&local_body, local) {
        (Some(b), true) => (b.hand_available(false), b.hand_available(true)),
        _ => (!look.missing(Region::RightForearm), !look.missing(Region::LeftForearm)),
    };
    if !right_ok {
        hide(eq, EquipmentRenderSlot::MainHand);
    }
    if !left_ok {
        hide(eq, EquipmentRenderSlot::OffHand);
    }
}

// ---- skins -----------------------------------------------------------------------------------

const DEFAULT_SKINS: [&str; 9] = ["steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri"];

/// The atlas name of the skin this client draws for `entity`, and whether its arms are slim.
fn skin_sprite(host: &dyn ClientHost, entity: u32, local: bool, hash: &str) -> (String, bool) {
    if local {
        if let Some((sprite, slim)) = host.local_player_arm_skin() {
            return (sprite.to_string(), slim);
        }
    }
    let Some(skin) = host.entity(entity).and_then(|e| host.player_skin(e)) else {
        return (FALLBACK_SKIN.into(), false);
    };
    {
        let c = client();
        if let Some((region, sprite)) = c.skin_cache.get(&entity) {
            if *region == skin.skin {
                return (sprite.clone(), skin.slim);
            }
        }
    }
    let matches = |id: &str| -> bool {
        Identifier::parse(id).ok().and_then(|i| host.gui_sprite(&i)).is_some_and(|r: AtlasRegion| r == skin.skin)
    };
    let mut found = None;
    if !hash.is_empty() {
        let hex = limbs::sha1_utf16_hex(hash);
        for id in [format!("minecraft:skins/{hex}"), format!("skins/{hex}")] {
            if matches(&id) {
                found = Some(id);
                break;
            }
        }
    }
    if found.is_none() {
        'outer: for kind in ["wide", "slim"] {
            for name in DEFAULT_SKINS {
                let id = format!("minecraft:entity/player/{kind}/{name}");
                if matches(&id) {
                    found = Some(id);
                    break 'outer;
                }
            }
        }
    }
    let sprite = found.unwrap_or_else(|| FALLBACK_SKIN.to_string());
    client().skin_cache.insert(entity, (skin.skin, sprite.clone()));
    (sprite, skin.slim)
}

// ---- stump geometry --------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Piece {
    /// The remaining upper half of an arm or leg, in skin, with its outer layer.
    Stump(Region, bool),
    /// The cut face on that half: open (flesh, bone, blood) or dressed.
    Cut(Region, bool, bool),
    /// The opening where a whole limb left the torso, or the neck.
    Socket(Region, bool),
    Neck,
    /// A severed limb (its region is where it was cut), whole below the cut, in skin.
    Limb(Region, bool),
    /// The bloody cut end of a severed limb, at its top.
    LimbCut(Region, bool),
}

/// A severed limb's box (origin, size, in the limb's own frame with the cut at y 0) and the skin
/// offsets of its base and outer layer. A lower half (forearm, shin) reads the skin six rows
/// lower, so its sides are the lower half of the vanilla arm or leg.
fn limb_box(r: Region, slim: bool) -> ([f32; 3], [f32; 3], (i32, i32), (i32, i32)) {
    let w = if slim && !r.is_leg() { 3.0 } else { 4.0 };
    let whole = matches!(r, Region::LeftUpperArm | Region::RightUpperArm | Region::LeftThigh | Region::RightThigh);
    let (len, down) = if whole { (12.0, 0) } else { (6.0, 6) };
    let (base, outer) = match (r.is_leg(), r.is_left()) {
        (false, false) => ((40, 16), (40, 32)),
        (false, true) => ((32, 48), (48, 48)),
        (true, false) => ((0, 16), (0, 32)),
        (true, true) => ((16, 48), (0, 48)),
    };
    ([-w / 2.0, 0.0, -2.0], [w, len, 4.0], (base.0, base.1 + down), (outer.0, outer.1 + down))
}

fn bake(build: impl FnOnce(&mut MeshDefinition, mod_api::PartId)) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    build(&mut mesh, root);
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// The box (origin, size) of the remaining half and the skin offsets of its base and outer layer.
fn stump_box(r: Region, slim: bool) -> ([f32; 3], [f32; 3], (i32, i32), (i32, i32)) {
    let w = if slim { 3.0 } else { 4.0 };
    match r {
        Region::RightForearm => ([if slim { -2.0 } else { -3.0 }, -2.0, -2.0], [w, 6.0, 4.0], (40, 16), (40, 32)),
        Region::LeftForearm => ([-1.0, -2.0, -2.0], [w, 6.0, 4.0], (32, 48), (48, 48)),
        Region::RightShin => ([-2.0, 0.0, -2.0], [4.0, 6.0, 4.0], (0, 16), (0, 32)),
        _ => ([-2.0, 0.0, -2.0], [4.0, 6.0, 4.0], (16, 48), (0, 48)),
    }
}

fn piece(p: Piece) -> ModelPart {
    match p {
        Piece::Stump(r, slim) => {
            let (o, s, base, outer) = stump_box(r, slim);
            bake(|m, root| {
                let part = CubeListBuilder::create().tex_offs(base.0, base.1).add_box(o, s);
                let id = m.add_or_replace_child(root, "stump", part, PartPose::ZERO);
                let layer = CubeListBuilder::create().tex_offs(outer.0, outer.1).add_box_with(o, s, CubeDeformation::new(0.25));
                m.add_or_replace_child(id, "outer", layer, PartPose::ZERO);
            })
        }
        Piece::Cut(r, slim, open) => {
            let (o, s, _, _) = stump_box(r, slim);
            let cut = o[1] + s[1];
            let (cx, cz) = (o[0] + s[0] / 2.0, o[2] + s[2] / 2.0);
            bake(|m, root| {
                let mut b = CubeListBuilder::create();
                if open {
                    // A dark bloody band round the end, the recessed flesh, and the bone.
                    b = b
                        .tex_offs(48, 0)
                        .add_box_with([o[0], cut - 0.7, o[2]], [s[0], 0.7, s[2]], CubeDeformation::new(0.28))
                        .tex_offs(0, 0)
                        .add_box([o[0] + 0.22, cut - 0.1, o[2] + 0.22], [s[0] - 0.44, 0.16, s[2] - 0.44])
                        .tex_offs(16, 0)
                        .add_box([cx - 0.63, cut - 0.1, cz - 0.63], [1.26, 0.42, 1.26]);
                } else {
                    b = b.tex_offs(32, 0).add_box_with([o[0], cut - 1.5, o[2]], [s[0], 1.6, s[2]], CubeDeformation::new(0.3));
                }
                m.add_or_replace_child(root, "cut", b, PartPose::ZERO);
            })
        }
        Piece::Socket(r, open) => {
            // In the body's space: the box is x -4..4, y 0..12, z -2..2.
            let (flesh, bone): ([f32; 3], [f32; 3]) = match r {
                Region::RightUpperArm => ([-4.1, 0.25, -1.75], [-4.22, 1.4, -0.6]),
                Region::LeftUpperArm => ([3.98, 0.25, -1.75], [4.02, 1.4, -0.6]),
                Region::RightThigh => ([-3.75, 11.98, -1.75], [-2.5, 12.02, -0.6]),
                _ => ([0.25, 11.98, -1.75], [1.3, 12.02, -0.6]),
            };
            let arm = matches!(r, Region::RightUpperArm | Region::LeftUpperArm);
            let size = if arm { [0.12, 3.5, 3.5] } else { [3.5, 0.12, 3.5] };
            let bone_size = if arm { [0.2, 1.2, 1.2] } else { [1.2, 0.2, 1.2] };
            bake(|m, root| {
                let b = if open {
                    CubeListBuilder::create().tex_offs(0, 0).add_box(flesh, size).tex_offs(16, 0).add_box(bone, bone_size)
                } else {
                    CubeListBuilder::create().tex_offs(32, 0).add_box_with(flesh, size, CubeDeformation::new(0.05))
                };
                m.add_or_replace_child(root, "socket", b, PartPose::ZERO);
            })
        }
        Piece::Limb(r, slim) => {
            let (o, s, base, outer) = limb_box(r, slim);
            bake(|m, root| {
                let part = CubeListBuilder::create().tex_offs(base.0, base.1).add_box(o, s);
                let id = m.add_or_replace_child(root, "limb", part, PartPose::ZERO);
                let layer = CubeListBuilder::create().tex_offs(outer.0, outer.1).add_box_with(o, s, CubeDeformation::new(0.25));
                m.add_or_replace_child(id, "outer", layer, PartPose::ZERO);
            })
        }
        Piece::LimbCut(r, slim) => {
            let (o, s, _, _) = limb_box(r, slim);
            let (cx, cz) = (o[0] + s[0] / 2.0, o[2] + s[2] / 2.0);
            bake(|m, root| {
                // The bloody band round the cut end, the flesh face and the bone standing out of it.
                let b = CubeListBuilder::create()
                    .tex_offs(48, 0)
                    .add_box_with([o[0], 0.0, o[2]], [s[0], 0.7, s[2]], CubeDeformation::new(0.28))
                    .tex_offs(0, 0)
                    .add_box([o[0] + 0.22, -0.06, o[2] + 0.22], [s[0] - 0.44, 0.16, s[2] - 0.44])
                    .tex_offs(16, 0)
                    .add_box([cx - 0.63, -0.32, cz - 0.63], [1.26, 0.42, 1.26]);
                m.add_or_replace_child(root, "cut", b, PartPose::ZERO);
            })
        }
        Piece::Neck => bake(|m, root| {
            let b = CubeListBuilder::create()
                .tex_offs(0, 0)
                .add_box([-1.5, -0.12, -1.5], [3.0, 0.14, 3.0])
                .tex_offs(16, 0)
                .add_box([-0.45, -0.22, -0.45], [0.9, 0.12, 0.9]);
            m.add_or_replace_child(root, "neck", b, PartPose::ZERO);
        }),
    }
}

/// Draw a cached piece at a vanilla part's pose.
fn draw_piece(draw: &mut dyn BlockEntityDrawContext, p: Piece, pose: PartPose, sprite: &str) -> bool {
    let mut c = client();
    let part = c.pieces.entry(format!("{p:?}")).or_insert_with(|| piece(p));
    part.load_pose(pose);
    draw.model_part(part, sprite, WHITE)
}

fn part_pose(parts: &PosedParts, p: HumanoidPart) -> Option<PartPose> {
    parts.get(p).map(|pp| pp.pose)
}

pub fn player_post(host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
    let id = event.player.id;
    let Some(look) = look_of(id) else { return };
    if look.is_whole() {
        return;
    }
    let Some(parts) = event.parts else { return };
    let (sprite, slim) = skin_sprite(host, id, event.who.local, &look.skin);
    let draw = &mut *event.draw;
    draw.push();
    // The model's own frame: +y down, front towards -z, feet 24 texels down.
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501 + look.drop, 0.0]);

    if look.lowered() {
        draw_lowered(host, draw, parts, &look, &sprite, slim);
    }
    let limbs = [
        (Region::RightUpperArm, Region::RightForearm, HumanoidPart::RightArm),
        (Region::LeftUpperArm, Region::LeftForearm, HumanoidPart::LeftArm),
        (Region::RightThigh, Region::RightShin, HumanoidPart::RightLeg),
        (Region::LeftThigh, Region::LeftShin, HumanoidPart::LeftLeg),
    ];
    let body_pose = part_pose(parts, HumanoidPart::Body);
    for (upper, lower, part) in limbs {
        if look.missing(upper) {
            if let Some(pose) = body_pose {
                draw_piece(draw, Piece::Socket(upper, look.open & bit(upper) != 0), pose, STUMP_SHEET);
            }
        } else if look.missing(lower) {
            let Some(pose) = part_pose(parts, part) else { continue };
            let arm_slim = slim && !lower.is_leg();
            if !draw_piece(draw, Piece::Stump(lower, arm_slim), pose, &sprite) {
                draw_piece(draw, Piece::Stump(lower, arm_slim), pose, FALLBACK_SKIN);
            }
            draw_piece(draw, Piece::Cut(lower, arm_slim, look.open & bit(lower) != 0), pose, STUMP_SHEET);
        }
    }
    if look.beheaded {
        if let Some(pose) = body_pose {
            draw_piece(draw, Piece::Neck, pose, STUMP_SHEET);
        }
    }
    draw.pop();
}

/// The whole player drawn lower (legless sit, kneel), from vanilla's own model in their skin.
fn draw_lowered(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    parts: &PosedParts,
    look: &Look,
    sprite: &str,
    slim: bool,
) {
    let mut c = client();
    let key = if slim { "minecraft:player_slim#main" } else { "minecraft:player#main" };
    if !c.vanilla.contains_key(key) {
        if let Some(m) = host.bake_layer(key) {
            c.vanilla.insert(key.to_string(), m);
        }
    }
    let Some(model) = c.vanilla.get_mut(key) else { return };
    let shown = |p: HumanoidPart| -> bool {
        match p {
            HumanoidPart::Head | HumanoidPart::Hat => !look.beheaded,
            HumanoidPart::RightArm | HumanoidPart::RightSleeve => !look.missing(Region::RightForearm),
            HumanoidPart::LeftArm | HumanoidPart::LeftSleeve => !look.missing(Region::LeftForearm),
            // A stump's upper half is drawn as a stump piece; a kneeling leg folds under.
            HumanoidPart::RightLeg | HumanoidPart::RightPants => !look.missing(Region::RightShin),
            HumanoidPart::LeftLeg | HumanoidPart::LeftPants => !look.missing(Region::LeftShin),
            _ => true,
        }
    };
    for posed in parts.iter() {
        let p = posed.part;
        let name = p.model_name();
        let target = match p {
            HumanoidPart::Hat => model.get_child_mut("head").and_then(|h| h.get_child_mut(name)),
            HumanoidPart::Jacket => model.get_child_mut("body").and_then(|h| h.get_child_mut(name)),
            HumanoidPart::RightSleeve => model.get_child_mut("right_arm").and_then(|h| h.get_child_mut(name)),
            HumanoidPart::LeftSleeve => model.get_child_mut("left_arm").and_then(|h| h.get_child_mut(name)),
            HumanoidPart::RightPants => model.get_child_mut("right_leg").and_then(|h| h.get_child_mut(name)),
            HumanoidPart::LeftPants => model.get_child_mut("left_leg").and_then(|h| h.get_child_mut(name)),
            _ => model.get_child_mut(name),
        };
        if let Some(t) = target {
            t.load_pose(posed.pose);
            t.visible = shown(p);
        }
    }
    if !draw.model_part(model, sprite, WHITE) {
        draw.model_part(model, FALLBACK_SKIN, WHITE);
    }
}

// ---- severed limbs in the world ------------------------------------------------------------------

/// The decay tint (`tools/gen_amputation_assets.py` STAGES): fresh, pale after 2 min, grey after
/// 6 min, dead after 12 min.
fn decay_tint(age_ticks: i64) -> u32 {
    match age_ticks {
        ..2400 => WHITE,
        2400..7200 => 0xE8_D6D0,
        7200..14400 => 0xB2_ADA4,
        _ => 0x7A_7A68,
    }
}

/// A limb's skin shell (`limbs.rs`): cancel the stand-in and draw the limb lying where its item
/// is, in the owner's skin, tumbling for its first second in the air.
pub fn living_pre(host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
    if !matches!(event.entity.kind, "minecraft:mannequin" | "minecraft:armor_stand") {
        return Flow::Continue;
    }
    let Some(tag) = event.entity.custom_name.and_then(limbs::ShellTag::parse) else { return Flow::Continue };
    let id = event.entity.id;
    let local = {
        host.local_player().map(|p| p.uuid()) == Some(tag.owner)
    };
    let (sprite, slim) = skin_sprite(host, id, local, &tag.hash);
    // The shell is moved to its item every server tick and trails it a little on the client:
    // draw at the item itself, the nearest limb carrier, when one is in reach.
    let offset: [f32; 3] = {
        let shell_at = host.entity(id).and_then(|e| e.position(host));
        let carriers: Vec<u32> = client().carriers.iter().map(|v| v.entity as u32).collect();
        shell_at
            .and_then(|at| {
                carriers
                    .iter()
                    .filter_map(|&c| host.entity(c).and_then(|e| e.position(host)))
                    .map(|p| [p[0] - at[0], p[1] - at[1], p[2] - at[2]])
                    .filter(|d| d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 4.0)
                    .min_by(|a, b| {
                        let n = |d: &[f64; 3]| d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                        n(a).total_cmp(&n(b))
                    })
            })
            .map_or([0.0; 3], |d| [d[0] as f32, d[1] as f32, d[2] as f32])
    };
    client().shell_draws += 1;
    let body_yaw = event.entity.body_yaw;
    let draw = &mut *event.draw;
    let tint = decay_tint(draw.game_time() - tag.severed_at);
    let (_, size, _, _) = limb_box(tag.region, slim);
    let age = event.entity.age;
    draw.push();
    // The draw is turned with the stand-in's body: turn back to the world's axes to move to the
    // item, then lie at a turn of the limb's own (from its id) so limbs don't all line up.
    draw.rotate_about([0.0, 1.0, 0.0], body_yaw, [0.0; 3]);
    draw.translate(offset);
    draw.rotate_about([0.0, 1.0, 0.0], (id.wrapping_mul(2_654_435_761) % 360) as f32, [0.0; 3]);
    // Half the limb's thickness (4 texels) and its outer layer above the ground.
    draw.translate([0.0, 0.145, 0.0]);
    if age < 20.0 {
        // End over end, two turns, landing flat.
        draw.rotate_about([1.0, 0.0, 0.0], age * 36.0, [0.0; 3]);
    }
    // Lay it along the ground, then into the model's frame (+y down), centred on its length.
    draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -size[1] / 32.0, 0.0]);
    let limb = Piece::Limb(tag.region, slim);
    let mut c = client();
    let part = c.pieces.entry(format!("{limb:?}")).or_insert_with(|| piece(limb));
    part.load_pose(PartPose::ZERO);
    if !draw.model_part(part, &sprite, tint) {
        draw.model_part(part, FALLBACK_SKIN, tint);
    }
    let cut = Piece::LimbCut(tag.region, slim);
    let part = c.pieces.entry(format!("{cut:?}")).or_insert_with(|| piece(cut));
    part.load_pose(PartPose::ZERO);
    draw.model_part(part, STUMP_SHEET, tint);
    drop(c);
    draw.pop();
    Flow::Cancel
}

// ---- first person -----------------------------------------------------------------------------

fn local_body() -> Option<Body> {
    client().body.clone()
}

/// The empty hand's arm: gone with its forearm, a stump if the upper arm stayed.
pub fn arm(host: &dyn ClientHost, event: &mut RenderArmEvent<'_>) -> Flow {
    let Some(body) = local_body() else { return Flow::Continue };
    let (upper, lower) =
        if event.left { (Region::LeftUpperArm, Region::LeftForearm) } else { (Region::RightUpperArm, Region::RightForearm) };
    if !body.missing(lower) {
        return Flow::Continue;
    }
    if !body.missing(upper) {
        let (sprite, slim) = host.local_player_arm_skin().map_or((FALLBACK_SKIN.to_string(), false), |(s, sl)| (s.to_string(), sl));
        let draw = &mut *event.draw;
        if !draw_piece(draw, Piece::Stump(lower, slim), PartPose::ZERO, &sprite) {
            draw_piece(draw, Piece::Stump(lower, slim), PartPose::ZERO, FALLBACK_SKIN);
        }
        let open = body.open_stump_mask() & bit(lower) != 0;
        draw_piece(draw, Piece::Cut(lower, slim, open), PartPose::ZERO, STUMP_SHEET);
    }
    Flow::Cancel
}

/// A hand that can't hold draws nothing in first person.
pub fn hand(event: &mut RenderHandEvent<'_, '_>) -> Flow {
    let Some(body) = local_body() else { return Flow::Continue };
    let available = body.hand_available(event.render.hand == Hand::Off);
    if available { Flow::Continue } else { Flow::Cancel }
}
