//! Combat pass 3: the player's movesets. Each weapon class has a light combo, a charged heavy,
//! and shares the running, roll, plunge and finisher attacks. The poses are the mobs' tuned
//! poses (`moves`), on faster timelines; the arcs are swept by the same maths (`anim::sweep`).
//! See docs/COMBAT_DESIGN.md "Pass 3 decisions".

use super::contact::StrikeKind;
use super::moves::*;

/// A player's size against the model (vanilla draws players at 15/16).
pub const PLAYER_SCALE: f64 = 0.9375;
/// Held this long (ticks), the attack key starts a heavy charge instead of a light attack.
pub const HOLD: i64 = 4;
/// Ticks held past a heavy's charge point for a full charge.
pub const CHARGE_FULL: f32 = 20.0;
/// How long after a roll ends an attack is a roll attack (ticks).
pub const ROLL_ATTACK_WINDOW: i64 = 10;
/// How far (feet to feet) and how far round a staggered mob may be for a finisher.
pub const FINISH_RANGE: f64 = 2.4;
pub const FINISH_COS: f64 = 0.6;
/// The step in: a swing at a target turns to it and steps in to its sweet spot, at most this
/// push (blocks a tick; about 2.2 blocks of slide). The arcs are as long as the weapon, so this
/// is what lets a player hit what vanilla's 3-block reach would.
pub const STEP_MAX: f64 = 1.05;
/// A target this far (feet to feet) and this far round the view is picked for the step when
/// the crosshair and lock-on have none.
pub const AIM_RANGE: f64 = 3.6;
pub const AIM_COS: f64 = 0.8;
/// Finisher damage, as a multiple of the player's attack damage.
pub const FINISH_DAMAGE: f32 = 3.0;

/// How far out a player's weapon points (`anim::Reach::tilt`): a swing carries the blade well
/// out past the fist, the wrist turned out along the arm's line, so the edge sweeps wide instead
/// of the blade standing up off the fist; a guard holds it nearly straight up; a thrust points
/// it along the forearm.
pub const SWING_TILT: f64 = 1.0;
pub const GUARD_TILT: f64 = 0.25;

/// A trident is held as its own model (the drowned's): its thrust pitch is `Move::item_pitch` as
/// the mobs draw it. Everything else is a flat held sprite.
pub(crate) fn modelled(item: &str) -> bool {
    item.is_empty() || item.ends_with(":trident")
}

/// How much a mob's held item is turned at the grip in move `mv`: a thrust points it along the
/// forearm (a trident by its own model's pitch, a flat sprite from where `ItemInHandLayer` holds
/// it); otherwise as held.
pub fn mob_item_turn(mv: &Move, item: &str) -> f32 {
    if mv.item_pitch == 0.0 || modelled(item) {
        mv.item_pitch
    } else {
        (std::f64::consts::FRAC_PI_2 - crate::combat::anim::HELD_TILT) as f32
    }
}

/// The tilt of `item`'s blade in move `mv`.
pub fn blade_tilt(mv: &Move, item: &str) -> f64 {
    let thrust = mv.item_pitch != 0.0;
    if thrust {
        std::f64::consts::FRAC_PI_2
    } else if modelled(item) {
        0.0
    } else if mv.id == MoveId::PGuard {
        GUARD_TILT
    } else {
        SWING_TILT
    }
}

/// What a player's move strikes with: the arcs and the ribbons.
pub fn reach(mv: &Move, item: &str, blade: f32) -> crate::combat::anim::Reach {
    let tilt = if blade > 0.0 { blade_tilt(mv, item) } else { 0.0 };
    crate::combat::anim::Reach { blade: f64::from(blade), tilt }
}

/// How much the held item is turned about the forearm's x at the grip to point that way.
pub fn item_turn(mv: &Move, item: &str) -> f32 {
    if modelled(item) { mv.item_pitch } else { (blade_tilt(mv, item) - crate::combat::anim::HELD_TILT) as f32 }
}

/// Whether the blade is turned about its length to lead with an edge (a two-edged sword).
pub fn edged(item: &str) -> bool {
    item.ends_with("_sword")
}

/// Whether an entity of `kind` takes a swing (a living thing), by its type alone: a client can't
/// read whether another entity is alive (`host.living` answers only for the local player).
/// Vehicles, frames, armour stands, projectiles and the like are left to vanilla's attack.
pub fn swung_at(kind: &str) -> bool {
    const NOT: &[&str] = &[
        "boat", "raft", "minecart", "item_frame", "painting", "armor_stand", "end_crystal", "leash_knot", "interaction", "_display", "experience_orb",
        "falling_block", "tnt", "arrow", "trident", "snowball", "egg", "ender_pearl", "potion", "fireball", "wind_charge", "shulker_bullet",
        "llama_spit", "evoker_fangs", "eye_of_ender", "firework_rocket", "fishing_bobber", "area_effect_cloud", "lightning_bolt", "marker",
        "wither_skull", "dragon_fireball", "experience_bottle", "ominous_item_spawner",
    ];
    let path = kind.rsplit(':').next().unwrap_or(kind);
    path != "item" && !NOT.iter().any(|n| path.contains(n))
}

/// A weapon class: what a held item swings like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Fists,
    Sword,
    Axe,
    Spear,
    Mace,
    /// Tools swing like a lighter version of a weapon (Jack: tools are weapons too).
    Pickaxe,
    Shovel,
    Hoe,
}

/// The class of the main-hand item (`None`: a GoudaTry item, left to vanilla's attack).
pub fn class_of(item: Option<&str>) -> Option<Class> {
    let Some(id) = item.filter(|i| !i.is_empty() && *i != "minecraft:air") else { return Some(Class::Fists) };
    if id.starts_with("goudatry:") {
        return None;
    }
    let path = id.rsplit(':').next().unwrap_or(id);
    Some(if path.ends_with("_sword") {
        Class::Sword
    } else if path.ends_with("_pickaxe") {
        Class::Pickaxe
    } else if path.ends_with("_axe") {
        Class::Axe
    } else if path == "trident" || path.ends_with("_spear") || path == "spear" {
        Class::Spear
    } else if path == "mace" {
        Class::Mace
    } else if path.ends_with("_shovel") {
        Class::Shovel
    } else if path.ends_with("_hoe") {
        Class::Hoe
    } else {
        Class::Fists
    })
}

impl Class {
    /// The weapon whose moves it swings, and how much faster (a tool is lighter).
    pub fn base(self) -> (Class, f32) {
        match self {
            Class::Pickaxe => (Class::Axe, 0.9),
            Class::Shovel => (Class::Mace, 0.9),
            Class::Hoe => (Class::Spear, 0.9),
            c => (c, 1.0),
        }
    }
    /// The light combo, in order.
    pub fn combo(self) -> &'static [MoveId] {
        match self.base().0 {
            Class::Fists => &[MoveId::PJab, MoveId::PCross, MoveId::PHook],
            Class::Sword => &[MoveId::PSword1, MoveId::PSword2, MoveId::PSword3],
            Class::Axe => &[MoveId::PAxe1, MoveId::PAxe2],
            Class::Spear => &[MoveId::PSpear1, MoveId::PSpear2, MoveId::PSpear3],
            _ => &[MoveId::PMace1, MoveId::PMace2],
        }
    }
    pub fn heavy(self) -> MoveId {
        match self.base().0 {
            Class::Fists => MoveId::PFistHeavy,
            Class::Sword => MoveId::PSwordHeavy,
            Class::Axe => MoveId::PAxeHeavy,
            Class::Spear => MoveId::PSpearHeavy,
            _ => MoveId::PMaceHeavy,
        }
    }
    /// The finisher on a staggered mob: a stab through for a blade or spear, a smash otherwise.
    pub fn finisher(self) -> MoveId {
        match self.base().0 {
            Class::Sword | Class::Spear => MoveId::PFinishStab,
            _ => MoveId::PFinishSmash,
        }
    }
    /// The distance (feet to feet) its swings are stepped in to: inside every one of its arcs.
    pub fn sweet(self) -> f64 {
        match self {
            Class::Spear => 1.4,
            Class::Sword | Class::Axe | Class::Hoe => 0.95,
            _ => 0.8,
        }
    }
    /// What its blows do to a body (a blunt mace or fist, a cutting blade, a stabbing spear).
    pub fn kind(self) -> StrikeKind {
        match self.base().0 {
            Class::Sword | Class::Axe => StrikeKind::Cut,
            Class::Spear => StrikeKind::Stab,
            _ => StrikeKind::Blunt,
        }
    }
    /// The trail's glow (0xRRGGBB).
    pub fn glow(self) -> u32 {
        match self.base().0 {
            Class::Fists => 0xFFE0B0,
            Class::Sword => 0xE8F4FF,
            Class::Axe => 0xFFD0A0,
            Class::Spear => 0xB8FFE8,
            _ => 0xFFC070,
        }
    }
}

/// What starts when the attack key goes: the player's situation when they press it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// The press was a held charge (a heavy), not a tap.
    pub heavy: bool,
    pub sprinting: bool,
    /// Airborne and falling.
    pub falling: bool,
    /// Ticks since their last roll ended (None: not recently).
    pub since_roll: Option<i64>,
    /// A staggered mob in reach in front of them.
    pub finisher: bool,
}

/// The flavour of an attack (it scales the move: a running attack lunges and hits harder).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    Light,
    Heavy,
    Run,
    Roll,
    Plunge,
    Finisher,
}

/// The move a press starts, and its flavour. A finisher beats everything; then a plunge in the
/// air, a roll attack out of a roll, a running attack; else the heavy or the combo's first hit.
pub fn start(class: Class, s: Situation) -> (MoveId, Flavour) {
    if s.finisher {
        return (class.finisher(), Flavour::Finisher);
    }
    if s.falling {
        return (MoveId::PPlunge, Flavour::Plunge);
    }
    if s.since_roll.is_some_and(|t| (0..=ROLL_ATTACK_WINDOW).contains(&t)) {
        return (class.combo()[0], Flavour::Roll);
    }
    if s.heavy {
        return (class.heavy(), Flavour::Heavy);
    }
    if s.sprinting {
        return (class.combo()[0], Flavour::Run);
    }
    (class.combo()[0], Flavour::Light)
}

/// The next hit of a light combo after `current` (back to the first after the last).
pub fn next_in_combo(class: Class, current: MoveId) -> MoveId {
    let c = class.combo();
    let i = c.iter().position(|&m| m == current).map_or(0, |i| (i + 1) % c.len());
    c[i]
}

/// A flavour's damage multiplier, extra forward lunge (blocks a tick) and timeline stretch.
pub fn flavour(f: Flavour) -> (f32, f64, f32) {
    match f {
        Flavour::Run => (1.3, 0.55, 1.0),
        Flavour::Roll => (1.2, 0.25, 0.8),
        _ => (1.0, 0.0, 1.0),
    }
}

/// A charge `held` ticks past its charge point: 0 to 1.
pub fn charge(held: f32) -> f32 {
    (held / CHARGE_FULL).clamp(0.0, 1.0)
}

/// Damage and poise multipliers for a charge.
pub fn charged(c: f32) -> (f32, f32) {
    (1.0 + 0.6 * c, 1.0 + c)
}

/// How far a tap after a light swing ended still carries on its combo (ticks).
pub const COMBO_GRACE: i64 = 14;
/// A player's shoulder line above their feet (blocks): where a swing is aimed from.
pub const SHOULDER_Y: f64 = 1.29;
/// The steepest a swing is aimed up or down (radians).
pub const AIM_MAX: f64 = 1.1;

/// A swing's aim (`anim::Frame::aim`) for a view `pitch` (degrees, down positive): the swing
/// goes most of the way to where the player looks.
pub fn aim_for_pitch(pitch: f32) -> f32 {
    (f64::from(pitch).to_radians() * 0.9).clamp(-AIM_MAX, AIM_MAX) as f32
}

/// A swing's aim at a point `rise` blocks above the shoulders and `dist` away.
pub fn aim_at(rise: f64, dist: f64) -> f32 {
    (-rise).atan2(dist.max(0.3)).clamp(-AIM_MAX, AIM_MAX) as f32
}

// ---- the moves -------------------------------------------------------------------------------------

/// The player's ready stance: weapon a little forward.
const P_REST: Pose = W_REST;
// Fists: guard up, a straight punch, its mirror, a hook.
const FIST_GUARD: Pose = pose(arm(-1.25, 0.35, 0.0, -1.7), arm(-1.25, -0.35, 0.0, -1.7), 0.1, 0.0, STANCE.0, STANCE.1);
const JAB_OUT: Pose = pose(arm(-1.62, -0.05, 0.0, 0.0), arm(-1.2, -0.35, 0.0, -1.6), -0.25, 0.12, leg(-0.35, 0.4), leg(0.3, 0.2));
const CROSS_OUT: Pose = mirror(JAB_OUT);

static JAB_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (2.0, FIST_GUARD), (4.0, JAB_OUT), (7.0, JAB_OUT), (11.0, FIST_GUARD)];
static CROSS_KEYS: [(f32, Pose); 4] = [(0.0, FIST_GUARD), (3.0, CROSS_OUT), (6.0, CROSS_OUT), (11.0, FIST_GUARD)];
static HOOK_KEYS: [(f32, Pose); 5] = [(0.0, FIST_GUARD), (3.0, SWIPE_HOLD), (6.0, SWIPE_END), (9.0, SWIPE_FOLLOW), (15.0, P_REST)];
static FIST_HEAVY_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (6.0, SWIPE_HOLD), (9.0, SWIPE_END), (12.0, SWIPE_FOLLOW), (20.0, P_REST)];

// Sword: the wither skeleton's slash, backhand and thrust; the brute's overhead for the heavy.
static S1_KEYS: [(f32, Pose); 6] = [(0.0, P_REST), (3.0, W_COCK), (5.0, W_COCK_HOLD), (8.0, W_SLASH_END), (11.0, W_FOLLOW), (17.0, P_REST)];
static S2_KEYS: [(f32, Pose); 5] = [(0.0, W_FOLLOW), (3.0, W_BACK_COCK), (6.0, W_BACK_END), (9.0, W_BACK_END), (15.0, P_REST)];
/// A player's thrust drives level from the shoulder (the wither skeleton's rises to reach down
/// at a shorter target; the aim does that for a player).
const P_TH_OUT: Pose = pose(arm(-1.6, -0.05, 0.0, 0.0), arm(-0.9, -0.35, 0.0, -0.5), -0.25, 0.15, leg(-0.5, 0.5), leg(0.4, 0.2));
const P_TH_BACK: Pose = pose(arm(-1.3, 0.1, 0.1, -1.4), arm(-1.1, -0.3, 0.0, -0.4), 0.2, -0.05, STANCE.0, STANCE.1);
static S3_KEYS: [(f32, Pose); 6] = [(0.0, W_FOLLOW), (3.0, P_TH_BACK), (5.0, P_TH_BACK), (8.0, P_TH_OUT), (11.0, P_TH_OUT), (18.0, P_REST)];
static SH_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (7.0, B_COCK_HOLD), (10.0, B_CHOP_END), (14.0, B_CHOP_LOW), (22.0, P_REST)];

// Axe: the brute's chop and reverse sweep; a two-handed overhead for the heavy.
static A1_KEYS: [(f32, Pose); 6] = [(0.0, P_REST), (4.0, B_COCK), (6.0, B_COCK_HOLD), (9.0, B_CHOP_END), (12.0, B_CHOP_LOW), (19.0, P_REST)];
static A2_KEYS: [(f32, Pose); 5] = [(0.0, B_CHOP_LOW), (4.0, B_SWEEP_COCK), (7.0, B_SWEEP_END), (10.0, B_SWEEP_FOLLOW), (17.0, P_REST)];
static AH_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (8.0, B_SLAM_TOP), (11.0, B_SLAM_DOWN), (18.0, B_SLAM_STUCK), (26.0, P_REST)];

// Spear: the drowned's thrust twice, then a sweep; a lunging thrust for the heavy.
static P1_KEYS: [(f32, Pose); 6] = [(0.0, P_REST), (3.0, THRUST_BACK), (5.0, THRUST_BACK), (7.0, THRUST_OUT), (10.0, THRUST_OUT), (16.0, P_REST)];
static P3_KEYS: [(f32, Pose); 6] = [(0.0, THRUST_OUT), (3.0, W_COCK), (5.0, W_COCK_HOLD), (8.0, W_SLASH_END), (11.0, W_FOLLOW), (18.0, P_REST)];
static PH_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (7.0, THRUST_BACK), (10.0, THRUST_OUT), (15.0, THRUST_OUT), (22.0, P_REST)];

// Mace: an overhead smash and the reverse sweep; a two-handed slam with a shockwave for the heavy.
static M1_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (4.0, B_COCK_HOLD), (7.0, B_CHOP_END), (10.0, B_CHOP_LOW), (18.0, P_REST)];
static MH_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (9.0, B_SLAM_TOP), (12.0, B_SLAM_DOWN), (20.0, B_SLAM_STUCK), (28.0, P_REST)];

// Shared: the plunge (arms high, then driven down; held down until landing), the finishers.
static PLUNGE_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (3.0, B_SLAM_TOP), (6.0, B_SLAM_DOWN), (30.0, B_SLAM_STUCK), (36.0, P_REST)];
static STAB_KEYS: [(f32, Pose); 6] = [(0.0, P_REST), (4.0, P_TH_BACK), (8.0, P_TH_OUT), (16.0, P_TH_OUT), (20.0, W_SLASH_END), (26.0, P_REST)];
static SMASH_KEYS: [(f32, Pose); 5] = [(0.0, P_REST), (6.0, B_SLAM_TOP), (9.0, B_SLAM_DOWN), (18.0, B_SLAM_STUCK), (26.0, P_REST)];

/// A finisher's blow lands at this tick (stab, smash).
pub fn finisher_strike(id: MoveId) -> f32 {
    if id == MoveId::PFinishStab { 8.0 } else { 9.0 }
}

const PB: Move = BASE;

pub static P_JAB: Move = Move { id: MoveId::PJab, keys: &JAB_KEYS, windows: &[w(3.0, 5.0, Side::Right)], damage: 0.8, poise: 8.0, fast: true, ..PB };
pub static P_CROSS: Move = Move { id: MoveId::PCross, keys: &CROSS_KEYS, windows: &[w(2.0, 4.0, Side::Left)], damage: 0.8, poise: 8.0, fast: true, ..PB };
pub static P_HOOK: Move = Move { id: MoveId::PHook, keys: &HOOK_KEYS, windows: &[w(3.0, 6.0, Side::Right)], damage: 1.0, poise: 12.0, ..PB };
pub static P_FIST_HEAVY: Move = Move { id: MoveId::PFistHeavy, keys: &FIST_HEAVY_KEYS, windows: &[w(6.0, 9.0, Side::Right)], damage: 1.5, poise: 25.0, charge: 6.0, ..PB };

pub static P_SWORD1: Move = Move { id: MoveId::PSword1, keys: &S1_KEYS, windows: &[w(5.0, 8.0, Side::Right)], damage: 1.0, poise: 10.0, kind: StrikeKind::Cut, lunge: 0.12, ..PB };
pub static P_SWORD2: Move = Move { id: MoveId::PSword2, keys: &S2_KEYS, windows: &[w(3.0, 6.0, Side::Right)], damage: 0.9, poise: 9.0, kind: StrikeKind::Cut, ..PB };
pub static P_SWORD3: Move = Move { id: MoveId::PSword3, keys: &S3_KEYS, windows: &[w(5.0, 8.0, Side::Right)], damage: 1.1, poise: 12.0, kind: StrikeKind::Stab, lunge: 0.25, item_pitch: -1.57, ..PB };
pub static P_SWORD_HEAVY: Move = Move { id: MoveId::PSwordHeavy, keys: &SH_KEYS, windows: &[w(7.0, 10.0, Side::Right)], damage: 1.6, poise: 28.0, kind: StrikeKind::Cut, lunge: 0.15, charge: 7.0, ..PB };

pub static P_AXE1: Move = Move { id: MoveId::PAxe1, keys: &A1_KEYS, windows: &[w(6.0, 9.0, Side::Right)], damage: 1.0, poise: 14.0, kind: StrikeKind::Cut, lunge: 0.12, ..PB };
pub static P_AXE2: Move = Move { id: MoveId::PAxe2, keys: &A2_KEYS, windows: &[w(4.0, 7.0, Side::Right)], damage: 0.9, poise: 12.0, kind: StrikeKind::Cut, backhand: &[(4.0, 7.0)], ..PB };
pub static P_AXE_HEAVY: Move = Move { id: MoveId::PAxeHeavy, keys: &AH_KEYS, windows: &[w(8.0, 11.0, Side::Both)], damage: 1.8, poise: 36.0, kind: StrikeKind::Cut, lunge: 0.15, charge: 8.0, ..PB };

pub static P_SPEAR1: Move = Move { id: MoveId::PSpear1, keys: &P1_KEYS, windows: &[w(5.0, 7.0, Side::Right)], damage: 0.9, poise: 9.0, kind: StrikeKind::Stab, lunge: 0.15, item_pitch: -1.57, ..PB };
pub static P_SPEAR2: Move = Move { id: MoveId::PSpear2, keys: &P1_KEYS, windows: &[w(5.0, 7.0, Side::Right)], damage: 0.9, poise: 9.0, kind: StrikeKind::Stab, lunge: 0.15, item_pitch: -1.57, ..PB };
pub static P_SPEAR3: Move = Move { id: MoveId::PSpear3, keys: &P3_KEYS, windows: &[w(5.0, 8.0, Side::Right)], damage: 0.8, poise: 10.0, kind: StrikeKind::Cut, ..PB };
pub static P_SPEAR_HEAVY: Move = Move { id: MoveId::PSpearHeavy, keys: &PH_KEYS, windows: &[w(7.0, 10.0, Side::Right)], damage: 1.6, poise: 24.0, kind: StrikeKind::Stab, lunge: 0.5, item_pitch: -1.57, charge: 7.0, ..PB };

pub static P_MACE1: Move = Move { id: MoveId::PMace1, keys: &M1_KEYS, windows: &[w(4.0, 7.0, Side::Right)], damage: 1.0, poise: 16.0, lunge: 0.1, ..PB };
pub static P_MACE2: Move = Move { id: MoveId::PMace2, keys: &A2_KEYS, windows: &[w(4.0, 7.0, Side::Right)], damage: 0.9, poise: 14.0, ..PB };
pub static P_MACE_HEAVY: Move = Move { id: MoveId::PMaceHeavy, keys: &MH_KEYS, windows: &[w(9.0, 12.0, Side::Both)], damage: 2.0, poise: 45.0, quake: 1.6, charge: 9.0, ..PB };

pub static P_PLUNGE: Move = Move { id: MoveId::PPlunge, keys: &PLUNGE_KEYS, windows: &[w(3.0, 7.0, Side::Both)], damage: 1.5, poise: 30.0, quake: 1.8, ..PB };
pub static P_FINISH_STAB: Move = Move { id: MoveId::PFinishStab, keys: &STAB_KEYS, damage: FINISH_DAMAGE, poise: 60.0, kind: StrikeKind::Stab, item_pitch: -1.57, ..PB };
pub static P_FINISH_SMASH: Move = Move { id: MoveId::PFinishSmash, keys: &SMASH_KEYS, damage: FINISH_DAMAGE, poise: 60.0, ..PB };

// The guard (a weapon held up across the body; a shield's is vanilla's own) and the roll (tucked
// tight; the body is turned over whole as it is drawn). They are drawn, not swung.
const GUARD_UP: Pose = pose(arm(-1.35, -0.55, 0.0, -1.05), arm(-1.0, 0.35, 0.0, -1.25), 0.15, 0.05, STANCE.0, STANCE.1);
const TUCK: Pose = pose(arm(-0.9, 0.35, 0.0, -1.7), arm(-0.9, -0.35, 0.0, -1.7), 0.0, 0.7, leg(-1.7, 2.1), leg(-1.6, 2.0));
static GUARD_KEYS: [(f32, Pose); 3] = [(0.0, STAND), (3.0, GUARD_UP), (6.0, GUARD_UP)];
static ROLL_KEYS: [(f32, Pose); 4] = [(0.0, TUCK), (2.0, TUCK), (9.0, TUCK), (12.0, STAND)];
/// The guard is held at this tick while it stays up.
pub const GUARD_HOLD: f32 = 3.0;

/// A player standing, arms down: the pose a move blends in from and out to.
pub const STAND: Pose = pose(arm(0.0, 0.0, 0.0, 0.0), arm(0.0, 0.0, 0.0, 0.0), 0.0, 0.0, leg(0.0, 0.0), leg(0.0, 0.0));

pub static P_GUARD: Move = Move { id: MoveId::PGuard, keys: &GUARD_KEYS, ..PB };
pub static P_ROLL: Move = Move { id: MoveId::PRoll, keys: &ROLL_KEYS, ..PB };

/// Whether a move id is a player's.
pub fn is_player(id: MoveId) -> bool {
    id as u8 >= MoveId::PJab as u8
}

/// Whether a move still holds the player to it at tick `t` (no walking, jumping or sprinting):
/// until its last blow is done (a finisher's, a plunge's landing, a charge's release).
pub fn committed(id: MoveId, t: f32) -> bool {
    match id {
        MoveId::PGuard | MoveId::PRoll => false,
        MoveId::PFinishStab | MoveId::PFinishSmash => t < finisher_strike(id) + 4.0,
        _ => get(id).is_some_and(|m| t < m.recovery_from()),
    }
}

/// Whether moving ends a move once it is past `committed` (a swing's recovery).
pub fn cancellable(id: MoveId) -> bool {
    !matches!(id, MoveId::PGuard | MoveId::PRoll)
}

/// The roll's turn over the body's sideways axis (degrees) `t` ticks in: once round, quick in
/// the middle.
pub fn roll_turn(t: f32) -> f32 {
    let k = (t / 11.0).clamp(0.0, 1.0);
    360.0 * k * k * (3.0 - 2.0 * k)
}

/// A player move by id (`moves::get` hands these over).
pub fn get(id: MoveId) -> Option<&'static Move> {
    Some(match id {
        MoveId::PJab => &P_JAB,
        MoveId::PCross => &P_CROSS,
        MoveId::PHook => &P_HOOK,
        MoveId::PFistHeavy => &P_FIST_HEAVY,
        MoveId::PSword1 => &P_SWORD1,
        MoveId::PSword2 => &P_SWORD2,
        MoveId::PSword3 => &P_SWORD3,
        MoveId::PSwordHeavy => &P_SWORD_HEAVY,
        MoveId::PAxe1 => &P_AXE1,
        MoveId::PAxe2 => &P_AXE2,
        MoveId::PAxeHeavy => &P_AXE_HEAVY,
        MoveId::PSpear1 => &P_SPEAR1,
        MoveId::PSpear2 => &P_SPEAR2,
        MoveId::PSpear3 => &P_SPEAR3,
        MoveId::PSpearHeavy => &P_SPEAR_HEAVY,
        MoveId::PMace1 => &P_MACE1,
        MoveId::PMace2 => &P_MACE2,
        MoveId::PMaceHeavy => &P_MACE_HEAVY,
        MoveId::PPlunge => &P_PLUNGE,
        MoveId::PFinishStab => &P_FINISH_STAB,
        MoveId::PFinishSmash => &P_FINISH_SMASH,
        MoveId::PGuard => &P_GUARD,
        MoveId::PRoll => &P_ROLL,
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) const ALL_PLAYER: [MoveId; 23] = [
    MoveId::PJab,
    MoveId::PCross,
    MoveId::PHook,
    MoveId::PFistHeavy,
    MoveId::PSword1,
    MoveId::PSword2,
    MoveId::PSword3,
    MoveId::PSwordHeavy,
    MoveId::PAxe1,
    MoveId::PAxe2,
    MoveId::PAxeHeavy,
    MoveId::PSpear1,
    MoveId::PSpear2,
    MoveId::PSpear3,
    MoveId::PSpearHeavy,
    MoveId::PMace1,
    MoveId::PMace2,
    MoveId::PMaceHeavy,
    MoveId::PPlunge,
    MoveId::PFinishStab,
    MoveId::PFinishSmash,
    MoveId::PGuard,
    MoveId::PRoll,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_map_to_their_classes() {
        assert_eq!(class_of(Some("minecraft:diamond_sword")), Some(Class::Sword));
        assert_eq!(class_of(Some("minecraft:netherite_axe")), Some(Class::Axe));
        assert_eq!(class_of(Some("minecraft:iron_pickaxe")), Some(Class::Pickaxe), "not an axe");
        assert_eq!(class_of(Some("minecraft:trident")), Some(Class::Spear));
        assert_eq!(class_of(Some("minecraft:iron_spear")), Some(Class::Spear));
        assert_eq!(class_of(Some("minecraft:mace")), Some(Class::Mace));
        assert_eq!(class_of(Some("minecraft:golden_shovel")), Some(Class::Shovel));
        assert_eq!(class_of(Some("minecraft:stone_hoe")), Some(Class::Hoe));
        assert_eq!(class_of(Some("minecraft:bread")), Some(Class::Fists));
        assert_eq!(class_of(None), Some(Class::Fists));
        assert_eq!(class_of(Some("goudatry:storm_hammer")), None, "GoudaTry weapons keep vanilla's attack");
        assert_eq!(Class::Pickaxe.base().0, Class::Axe);
        assert_eq!(Class::Hoe.combo(), Class::Spear.combo());
    }

    #[test]
    fn living_things_are_swung_at_and_objects_left_to_vanilla() {
        for k in ["minecraft:zombie", "minecraft:player", "minecraft:cow", "minecraft:villager", "minecraft:piglin_brute", "minecraft:wither", "minecraft:ender_dragon"] {
            assert!(swung_at(k), "{k}");
        }
        for k in ["minecraft:oak_boat", "minecraft:chest_minecart", "minecraft:glow_item_frame", "minecraft:armor_stand", "minecraft:item", "minecraft:end_crystal", "minecraft:arrow"] {
            assert!(!swung_at(k), "{k}");
        }
    }

    #[test]
    fn every_player_move_maps_to_itself_and_is_ordered() {
        for id in ALL_PLAYER {
            let m = get(id).expect("a player move");
            assert_eq!(m.id, id);
            assert_eq!(super::super::moves::get(id).id, id, "moves::get hands it over");
            assert_eq!(MoveId::from_u8(id as u8), Some(id));
            for k in m.keys.windows(2) {
                assert!(k[0].0 < k[1].0, "{id:?} keys ordered");
            }
            for win in m.windows {
                assert!(win.from < win.to && win.to <= m.length(), "{id:?} window inside");
            }
            if m.charge > 0.0 {
                assert!(m.charge <= m.strike_at(), "{id:?} charges before it strikes");
            }
        }
    }

    #[test]
    fn presses_start_the_right_attack() {
        let c = Class::Sword;
        let s = Situation::default();
        assert_eq!(start(c, s), (MoveId::PSword1, Flavour::Light));
        assert_eq!(start(c, Situation { heavy: true, ..s }), (MoveId::PSwordHeavy, Flavour::Heavy));
        assert_eq!(start(c, Situation { sprinting: true, ..s }), (MoveId::PSword1, Flavour::Run));
        assert_eq!(start(c, Situation { since_roll: Some(4), ..s }), (MoveId::PSword1, Flavour::Roll));
        assert_eq!(start(c, Situation { since_roll: Some(30), ..s }).1, Flavour::Light);
        assert_eq!(start(c, Situation { falling: true, sprinting: true, ..s }), (MoveId::PPlunge, Flavour::Plunge));
        assert_eq!(start(c, Situation { finisher: true, falling: true, ..s }), (MoveId::PFinishStab, Flavour::Finisher));
        assert_eq!(start(Class::Fists, Situation { finisher: true, ..s }).0, MoveId::PFinishSmash);
    }

    #[test]
    fn the_roll_goes_once_round() {
        assert_eq!(roll_turn(0.0), 0.0);
        assert!((roll_turn(11.0) - 360.0).abs() < 1e-3);
        assert!(roll_turn(5.5) > 150.0 && roll_turn(5.5) < 210.0);
        assert!(is_player(MoveId::PRoll) && is_player(MoveId::PJab) && !is_player(MoveId::VexCharge));
    }

    #[test]
    fn a_swing_holds_you_until_its_blow_then_lets_go() {
        let m = get(MoveId::PSword1).unwrap();
        assert!(committed(MoveId::PSword1, 0.0) && committed(MoveId::PSword1, m.windows[0].to - 0.1));
        assert!(!committed(MoveId::PSword1, m.recovery_from()));
        assert!(committed(MoveId::PFinishStab, finisher_strike(MoveId::PFinishStab)));
        assert!(!committed(MoveId::PGuard, 1.0) && !cancellable(MoveId::PRoll));
    }

    #[test]
    fn a_mobs_flat_sword_thrusts_forward_and_a_trident_keeps_its_pitch() {
        let thrust = crate::combat::moves::get(MoveId::SwordThrust);
        assert!(mob_item_turn(thrust, "minecraft:golden_sword") > 1.3);
        assert_eq!(mob_item_turn(thrust, "minecraft:trident"), thrust.item_pitch);
    }

    #[test]
    fn combos_chain_and_wrap() {
        assert_eq!(next_in_combo(Class::Sword, MoveId::PSword1), MoveId::PSword2);
        assert_eq!(next_in_combo(Class::Sword, MoveId::PSword3), MoveId::PSword1);
        assert_eq!(next_in_combo(Class::Axe, MoveId::PAxe2), MoveId::PAxe1);
        assert_eq!(next_in_combo(Class::Fists, MoveId::PSwordHeavy), MoveId::PJab, "anything else starts over");
    }

    #[test]
    fn a_charge_grows_to_full_and_stops() {
        assert_eq!(charge(0.0), 0.0);
        assert!((charge(CHARGE_FULL) - 1.0).abs() < 1e-6);
        assert_eq!(charge(CHARGE_FULL * 3.0), 1.0);
        let (d0, p0) = charged(0.0);
        let (d1, p1) = charged(1.0);
        assert!(d1 > d0 && p1 > p0 && d0 == 1.0);
    }

    #[test]
    fn heavies_charge_and_lights_dont() {
        for c in [Class::Fists, Class::Sword, Class::Axe, Class::Spear, Class::Mace] {
            assert!(get(c.heavy()).unwrap().charge > 0.0, "{c:?}");
            for &m in c.combo() {
                assert_eq!(get(m).unwrap().charge, 0.0, "{c:?} {m:?}");
            }
        }
    }
}
