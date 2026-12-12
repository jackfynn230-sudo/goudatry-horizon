//! The zombie family's movesets: each move is a pose timeline (keyframes in ticks from the
//! move's start) with strike windows, the parts of the timeline whose arc can hit. Everything
//! before the first window is the wind-up, everything after the last the recovery.
//!
//! Angles are radians in the humanoid model's frame (`ModelPart` x, y, z rotations): an arm's
//! pitch of -pi/2 holds it straight forward, a positive yaw swings a forward arm to the body's
//! right, a negative elbow bends the forearm forward and up; a positive knee folds the shin back.

use super::contact::StrikeKind;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Arm {
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
    pub elbow: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Leg {
    pub hip: f32,
    pub knee: f32,
}

/// A whole-body pose for a humanoid mob.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pose {
    pub right: Arm,
    pub left: Arm,
    /// The torso's turn about the spine (positive turns its front to its right).
    pub twist: f32,
    /// The torso's lean (positive forward); kept small, the head is not redrawn.
    pub lean: f32,
    pub right_leg: Leg,
    pub left_leg: Leg,
}

const fn arm(pitch: f32, yaw: f32, roll: f32, elbow: f32) -> Arm {
    Arm { pitch, yaw, roll, elbow }
}
const fn leg(hip: f32, knee: f32) -> Leg {
    Leg { hip, knee }
}
const fn pose(right: Arm, left: Arm, twist: f32, lean: f32, right_leg: Leg, left_leg: Leg) -> Pose {
    Pose { right, left, twist, lean, right_leg, left_leg }
}

/// A zombie's arms held out, legs straight: where every move starts and ends.
pub const REST: Pose = pose(arm(-1.5, 0.1, 0.0, 0.0), arm(-1.5, -0.1, 0.0, 0.0), 0.0, 0.0, leg(0.0, 0.0), leg(0.0, 0.0));

/// Which arm a strike window sweeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
    Both,
    /// The right foot (the stomp).
    RightFoot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub from: f32,
    pub to: f32,
    pub side: Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MoveId {
    Swipe = 1,
    SwipeBack = 2,
    Slam = 3,
    Grab = 4,
    Hold = 5,
    Thrust = 6,
    Flail = 7,
    /// Thrown back by a stagger (a parry, a broken poise).
    Stagger = 8,
    /// A foot stomped down on a body lying on the ground (injury Phase 3).
    Stomp = 9,
}

impl MoveId {
    pub fn from_u8(v: u8) -> Option<MoveId> {
        use MoveId::*;
        Some(match v {
            1 => Swipe,
            2 => SwipeBack,
            3 => Slam,
            4 => Grab,
            5 => Hold,
            6 => Thrust,
            7 => Flail,
            8 => Stagger,
            9 => Stomp,
            _ => return None,
        })
    }
}

pub struct Move {
    pub id: MoveId,
    /// Keyframes: tick from the start, pose. The first is at 0, the last ends the move.
    pub keys: &'static [(f32, Pose)],
    pub windows: &'static [Window],
    /// Damage as a multiple of the mob's attack damage, per window hit.
    pub damage: f32,
    pub poise: f32,
    /// Stamina a block of it costs, as a multiple of the ordinary block cost.
    pub guard_cost: f32,
    pub fast: bool,
    pub unblockable: bool,
    /// A grab: a hit turns into `Hold` instead of hurting.
    pub grab: bool,
    pub kind: StrikeKind,
    /// The distance to the target it is chosen from.
    pub range: (f64, f64),
    /// A forward push at the first window, blocks per tick.
    pub lunge: f64,
    /// The held item's extra pitch for this move (a thrust points the trident forward).
    pub item_pitch: f32,
}

impl Move {
    pub fn length(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.0)
    }
    /// When the first window opens: the wind-up's end.
    pub fn strike_at(&self) -> f32 {
        self.windows.first().map_or(self.length(), |w| w.from)
    }
    pub fn recovery_from(&self) -> f32 {
        self.windows.last().map_or(0.0, |w| w.to)
    }
    /// The pose `t` ticks in, eased between keyframes.
    pub fn pose_at(&self, t: f32) -> Pose {
        sample(self.keys, t)
    }
    /// The pose `t` ticks in with the arms aimed `drop` radians lower (`arm_drop`), eased in
    /// over the wind-up so the strike comes in at the target's chest.
    pub fn aimed_at(&self, t: f32, drop: f32) -> Pose {
        let mut p = self.pose_at(t);
        if drop != 0.0 {
            let k = (t / self.strike_at().max(1.0)).clamp(0.0, 1.0);
            let d = drop * k * k * (3.0 - 2.0 * k);
            p.right.pitch += d;
            p.left.pitch += d;
        }
        p
    }
}

/// How far (radians) a mob lowers its arms for a move against a target: a zombie's arms swing at
/// its shoulders, which is a player's chin, so its blows would land on the head nearly every
/// time. Aimed down from its shoulder (`shoulder` height) at the target's chest (`chest`), with
/// an arm `reach` long; held between slightly up (a tall target) and well down (a short one).
pub fn arm_drop(shoulder: f64, chest: f64, reach: f64) -> f32 {
    ((shoulder - chest) / reach.max(0.1)).clamp(-0.4, 0.95).asin() as f32
}

/// Where on a target's height a blow aims: the chest.
pub const CHEST: f64 = 0.5;
/// A zombie's shoulder height and arm's reach, blocks at scale 1 (22 texels up, 12 long).
pub const SHOULDER: f64 = 1.375;
pub const ARM_REACH: f64 = 0.75;

pub fn sample(keys: &[(f32, Pose)], t: f32) -> Pose {
    let Some(first) = keys.first() else { return REST };
    if t <= first.0 {
        return first.1;
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let span = (b.0 - a.0).max(1e-3);
            let u = ((t - a.0) / span).clamp(0.0, 1.0);
            return lerp_pose(&a.1, &b.1, u * u * (3.0 - 2.0 * u));
        }
    }
    keys[keys.len() - 1].1
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn lerp_arm(a: &Arm, b: &Arm, t: f32) -> Arm {
    arm(lerp(a.pitch, b.pitch, t), lerp(a.yaw, b.yaw, t), lerp(a.roll, b.roll, t), lerp(a.elbow, b.elbow, t))
}
fn lerp_leg(a: &Leg, b: &Leg, t: f32) -> Leg {
    leg(lerp(a.hip, b.hip, t), lerp(a.knee, b.knee, t))
}
pub fn lerp_pose(a: &Pose, b: &Pose, t: f32) -> Pose {
    Pose {
        right: lerp_arm(&a.right, &b.right, t),
        left: lerp_arm(&a.left, &b.left, t),
        twist: lerp(a.twist, b.twist, t),
        lean: lerp(a.lean, b.lean, t),
        right_leg: lerp_leg(&a.right_leg, &b.right_leg, t),
        left_leg: lerp_leg(&a.left_leg, &b.left_leg, t),
    }
}

/// Mirror a pose left for right.
pub const fn mirror(p: Pose) -> Pose {
    pose(mirror_arm(p.left), mirror_arm(p.right), -p.twist, p.lean, p.left_leg, p.right_leg)
}

const fn mirror_arm(a: Arm) -> Arm {
    arm(a.pitch, -a.yaw, -a.roll, a.elbow)
}

// ---- the moves --------------------------------------------------------------------------------

const STANCE: (Leg, Leg) = (leg(-0.25, 0.35), leg(0.3, 0.25));

// Swipe: a right-arm hook from its right to its left. Wind-up 14, strike 14..18, recovery to 30.
const SWIPE_COCK: Pose = pose(arm(-1.5, 1.2, 0.0, -1.2), arm(-1.2, -0.25, 0.0, -0.3), 0.45, 0.0, STANCE.0, STANCE.1);
const SWIPE_HOLD: Pose = pose(arm(-1.55, 1.35, 0.0, -1.3), arm(-1.15, -0.3, 0.0, -0.35), 0.5, 0.05, STANCE.0, STANCE.1);
const SWIPE_END: Pose = pose(arm(-1.55, -1.1, 0.0, -0.35), arm(-1.3, -0.1, 0.0, -0.2), -0.45, 0.1, STANCE.0, STANCE.1);
const SWIPE_FOLLOW: Pose = pose(arm(-1.35, -1.25, 0.0, -0.5), arm(-1.4, 0.0, 0.0, -0.1), -0.35, 0.08, STANCE.0, STANCE.1);
static SWIPE_KEYS: [(f32, Pose); 6] = [(0.0, REST), (10.0, SWIPE_COCK), (14.0, SWIPE_HOLD), (18.0, SWIPE_END), (22.0, SWIPE_FOLLOW), (30.0, REST)];

// The chained backhand with the left arm: quicker (a fast attack), wind-up 8.
static SWIPE_BACK_KEYS: [(f32, Pose); 5] =
    [(0.0, SWIPE_FOLLOW), (8.0, mirror(SWIPE_HOLD)), (11.0, mirror(SWIPE_END)), (15.0, mirror(SWIPE_FOLLOW)), (24.0, REST)];

// Slam: both arms high over the head, then down. Wind-up 22, strike 22..26, recovery to 46.
const SLAM_UP: Pose = pose(arm(-2.85, 0.15, 0.1, -0.45), arm(-2.85, -0.15, -0.1, -0.45), 0.0, -0.12, leg(-0.1, 0.2), leg(0.1, 0.2));
const SLAM_TOP: Pose = pose(arm(-3.0, 0.12, 0.1, -0.5), arm(-3.0, -0.12, -0.1, -0.5), 0.0, -0.15, leg(-0.15, 0.25), leg(0.15, 0.25));
const SLAM_DOWN: Pose = pose(arm(-0.6, 0.12, 0.0, -0.1), arm(-0.6, -0.12, 0.0, -0.1), 0.0, 0.15, leg(-0.35, 0.55), leg(0.3, 0.45));
const SLAM_LOW: Pose = pose(arm(-0.55, 0.15, 0.0, -0.2), arm(-0.55, -0.15, 0.0, -0.2), 0.0, 0.12, leg(-0.3, 0.5), leg(0.25, 0.4));
static SLAM_KEYS: [(f32, Pose); 6] = [(0.0, REST), (14.0, SLAM_UP), (22.0, SLAM_TOP), (26.0, SLAM_DOWN), (38.0, SLAM_LOW), (46.0, REST)];

// Grab: arms pulled back and wide, then a lunge with both arms closing. Wind-up 16, strike
// 16..22, a stumbling recovery to 46 when it misses.
const GRAB_COIL: Pose = pose(arm(-1.15, 0.75, 0.25, -1.05), arm(-1.15, -0.75, -0.25, -1.05), 0.0, -0.1, leg(0.15, 0.6), leg(0.25, 0.55));
const GRAB_REACH: Pose = pose(arm(-1.6, -0.25, 0.0, -0.15), arm(-1.6, 0.25, 0.0, -0.15), 0.0, 0.15, leg(-0.45, 0.2), leg(0.4, 0.3));
const GRAB_MISS: Pose = pose(arm(-0.7, 0.1, 0.0, -0.25), arm(-0.7, -0.1, 0.0, -0.25), 0.0, 0.15, leg(-0.3, 0.4), leg(0.3, 0.3));
static GRAB_KEYS: [(f32, Pose); 6] = [(0.0, REST), (12.0, GRAB_COIL), (16.0, GRAB_COIL), (22.0, GRAB_REACH), (32.0, GRAB_MISS), (46.0, REST)];

// Hold: arms locked around the victim, the bite at 30, let go by 44.
const HUG: Pose = pose(arm(-1.45, -0.45, 0.0, -1.25), arm(-1.45, 0.45, 0.0, -1.25), 0.0, 0.1, leg(-0.2, 0.3), leg(0.2, 0.3));
const BITE: Pose = pose(arm(-1.35, -0.5, 0.0, -1.4), arm(-1.35, 0.5, 0.0, -1.4), 0.0, 0.15, leg(-0.25, 0.4), leg(0.2, 0.35));
static HOLD_KEYS: [(f32, Pose); 5] = [(0.0, GRAB_REACH), (4.0, HUG), (28.0, HUG), (31.0, BITE), (44.0, REST)];
/// The bite lands this many ticks into the hold.
pub const BITE_AT: f32 = 30.0;

// Thrust (a drowned's trident): drawn back, then straight out. Wind-up 16, strike 16..19,
// recovery to 34.
const THRUST_BACK: Pose = pose(arm(-1.1, 0.35, 0.1, -1.45), arm(-1.3, -0.3, 0.0, -0.4), 0.4, -0.05, STANCE.0, STANCE.1);
const THRUST_OUT: Pose = pose(arm(-1.62, -0.05, 0.0, 0.0), arm(-1.1, -0.35, 0.0, -0.5), -0.2, 0.15, leg(-0.4, 0.45), leg(0.35, 0.2));
static THRUST_KEYS: [(f32, Pose); 5] = [(0.0, REST), (12.0, THRUST_BACK), (16.0, THRUST_BACK), (19.0, THRUST_OUT), (34.0, REST)];

// Flail (a zombie villager): arms up and out, then three wild alternating swipes. Fast.
const FLAIL_UP: Pose = pose(arm(-2.4, 0.5, 0.2, -0.9), arm(-2.4, -0.5, -0.2, -0.9), 0.0, -0.05, leg(-0.1, 0.2), leg(0.1, 0.2));
const FLAIL_R: Pose = pose(arm(-0.95, -0.55, -0.1, -0.3), arm(-2.5, -0.5, -0.2, -0.9), -0.3, 0.1, STANCE.0, STANCE.1);
const FLAIL_L: Pose = mirror(FLAIL_R);
static FLAIL_KEYS: [(f32, Pose); 9] = [
    (0.0, REST),
    (12.0, FLAIL_UP),
    (15.0, FLAIL_R),
    (18.0, FLAIL_UP),
    (21.0, FLAIL_L),
    (24.0, FLAIL_UP),
    (27.0, FLAIL_R),
    (32.0, FLAIL_UP),
    (42.0, REST),
];

// Stagger: arms flung up and back, the torso rocked back.
const RECOIL: Pose = pose(arm(-2.6, 0.7, 0.4, -0.4), arm(-2.4, -0.8, -0.4, -0.5), 0.15, -0.15, leg(0.3, 0.5), leg(-0.2, 0.3));
const SLUMP: Pose = pose(arm(-0.6, 0.3, 0.2, -0.3), arm(-0.5, -0.3, -0.2, -0.3), 0.0, 0.15, leg(0.0, 0.4), leg(0.0, 0.4));
static STAGGER_KEYS: [(f32, Pose); 4] = [(0.0, REST), (4.0, RECOIL), (20.0, SLUMP), (36.0, REST)];

// Stomp (a body down at its feet): the right knee drawn high, leaning back on the other leg,
// held, then the foot driven down onto the body. Wind-up 16, strike 16..20, recovery to 38.
const STOMP_LIFT: Pose = pose(arm(-1.15, 0.45, 0.2, -0.35), arm(-1.15, -0.45, -0.2, -0.35), 0.1, -0.12, leg(-1.35, 1.6), leg(0.1, 0.15));
const STOMP_TOP: Pose = pose(arm(-1.25, 0.5, 0.25, -0.4), arm(-1.25, -0.5, -0.25, -0.4), 0.12, -0.16, leg(-1.5, 1.75), leg(0.12, 0.2));
const STOMP_DOWN: Pose = pose(arm(-0.85, 0.35, 0.1, -0.2), arm(-0.85, -0.35, -0.1, -0.2), 0.0, 0.2, leg(-0.5, 0.0), leg(0.25, 0.35));
static STOMP_KEYS: [(f32, Pose); 6] = [(0.0, REST), (10.0, STOMP_LIFT), (16.0, STOMP_TOP), (20.0, STOMP_DOWN), (28.0, STOMP_DOWN), (38.0, REST)];

const fn w(from: f32, to: f32, side: Side) -> Window {
    Window { from, to, side }
}

pub static SWIPE: Move = Move {
    id: MoveId::Swipe,
    keys: &SWIPE_KEYS,
    windows: &[w(14.0, 18.0, Side::Right)],
    damage: 1.0,
    poise: 12.0,
    guard_cost: 1.0,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 1.4),
    lunge: 0.25,
    item_pitch: 0.0,
};
pub static SWIPE_BACK: Move = Move {
    id: MoveId::SwipeBack,
    keys: &SWIPE_BACK_KEYS,
    windows: &[w(8.0, 11.0, Side::Left)],
    damage: 0.85,
    poise: 10.0,
    guard_cost: 1.0,
    fast: true,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 1.3),
    lunge: 0.2,
    item_pitch: 0.0,
};
pub static SLAM: Move = Move {
    id: MoveId::Slam,
    keys: &SLAM_KEYS,
    windows: &[w(22.0, 26.0, Side::Both)],
    damage: 1.6,
    poise: 30.0,
    guard_cost: 2.0,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 1.5),
    lunge: 0.2,
    item_pitch: 0.0,
};
pub static GRAB: Move = Move {
    id: MoveId::Grab,
    keys: &GRAB_KEYS,
    windows: &[w(16.0, 22.0, Side::Both)],
    damage: 1.3,
    poise: 0.0,
    guard_cost: 0.0,
    fast: false,
    unblockable: true,
    grab: true,
    kind: StrikeKind::Stab,
    range: (1.3, 2.6),
    lunge: 0.8,
    item_pitch: 0.0,
};
pub static HOLD: Move = Move {
    id: MoveId::Hold,
    keys: &HOLD_KEYS,
    windows: &[],
    damage: 1.3,
    poise: 0.0,
    guard_cost: 0.0,
    fast: false,
    unblockable: true,
    grab: false,
    kind: StrikeKind::Stab,
    range: (0.0, 0.0),
    lunge: 0.0,
    item_pitch: 0.0,
};
pub static THRUST: Move = Move {
    id: MoveId::Thrust,
    keys: &THRUST_KEYS,
    windows: &[w(16.0, 19.0, Side::Right)],
    damage: 1.5,
    poise: 18.0,
    guard_cost: 1.2,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Stab,
    range: (1.0, 2.3),
    lunge: 0.25,
    item_pitch: -1.57,
};
pub static FLAIL: Move = Move {
    id: MoveId::Flail,
    keys: &FLAIL_KEYS,
    windows: &[w(12.0, 15.0, Side::Right), w(18.0, 21.0, Side::Left), w(24.0, 27.0, Side::Right)],
    damage: 0.6,
    poise: 7.0,
    guard_cost: 0.7,
    fast: true,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 1.4),
    lunge: 0.2,
    item_pitch: 0.0,
};
pub static STAGGER: Move = Move {
    id: MoveId::Stagger,
    keys: &STAGGER_KEYS,
    windows: &[],
    damage: 0.0,
    poise: 0.0,
    guard_cost: 0.0,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 0.0),
    lunge: 0.0,
    item_pitch: 0.0,
};

pub static STOMP: Move = Move {
    id: MoveId::Stomp,
    keys: &STOMP_KEYS,
    windows: &[w(16.0, 20.0, Side::RightFoot)],
    damage: 1.2,
    poise: 14.0,
    guard_cost: 1.2,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 1.2),
    lunge: 0.2,
    item_pitch: 0.0,
};

pub fn get(id: MoveId) -> &'static Move {
    match id {
        MoveId::Swipe => &SWIPE,
        MoveId::SwipeBack => &SWIPE_BACK,
        MoveId::Slam => &SLAM,
        MoveId::Grab => &GRAB,
        MoveId::Hold => &HOLD,
        MoveId::Thrust => &THRUST,
        MoveId::Flail => &FLAIL,
        MoveId::Stagger => &STAGGER,
        MoveId::Stomp => &STOMP,
    }
}

// ---- the family ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Zombie,
    Husk,
    Drowned,
    Villager,
}

impl Family {
    pub fn of(kind: &str) -> Option<Family> {
        Some(match kind {
            "minecraft:zombie" => Family::Zombie,
            "minecraft:husk" => Family::Husk,
            "minecraft:drowned" => Family::Drowned,
            "minecraft:zombie_villager" => Family::Villager,
            _ => return None,
        })
    }
    /// How much longer its moves take (a husk is heavier and slower).
    pub fn slowness(self) -> f32 {
        if self == Family::Husk { 1.15 } else { 1.0 }
    }
    /// How big vanilla draws it (`HuskRenderer` draws husks at 1.0625).
    pub fn render_scale(self) -> f64 {
        if self == Family::Husk { 1.0625 } else { 1.0 }
    }
    pub fn damage(self) -> f32 {
        if self == Family::Husk { 1.15 } else { 1.0 }
    }
    /// The model layer and texture we redraw it from.
    pub fn layer(self, baby: bool) -> &'static str {
        match (self, baby) {
            (Family::Zombie, false) => "minecraft:zombie#main",
            (Family::Zombie, true) => "minecraft:zombie_baby#main",
            (Family::Husk, false) => "minecraft:husk#main",
            (Family::Husk, true) => "minecraft:husk_baby#main",
            (Family::Drowned, false) => "minecraft:drowned#main",
            (Family::Drowned, true) => "minecraft:drowned_baby#main",
            (Family::Villager, false) => "minecraft:zombie_villager#main",
            (Family::Villager, true) => "minecraft:zombie_villager_baby#main",
        }
    }
    pub fn texture(self) -> &'static str {
        match self {
            Family::Zombie => "entity/zombie/zombie",
            Family::Husk => "entity/zombie/husk",
            Family::Drowned => "entity/zombie/drowned",
            Family::Villager => "entity/zombie_villager/zombie_villager",
        }
    }
    /// The trail's glow (0xRRGGBB).
    pub fn glow(self) -> u32 {
        match self {
            Family::Zombie => 0xA8FF9A,
            Family::Husk => 0xFFC66A,
            Family::Drowned => 0x6AE6FF,
            Family::Villager => 0xC8FF6A,
        }
    }
    pub fn growl(self) -> &'static str {
        match self {
            Family::Zombie => "minecraft:entity.zombie.ambient",
            Family::Husk => "minecraft:entity.husk.ambient",
            Family::Drowned => "minecraft:entity.drowned.ambient",
            Family::Villager => "minecraft:entity.zombie_villager.ambient",
        }
    }
}

/// What a family member picks at `dist` from its target: `roll` is a uniform draw 0..1,
/// `grab_ready` whether its grab cooldown is over, `trident` whether it holds one.
/// How far (horizontally, feet to feet) a family mob looks for a move: the grab's far end.
pub const DECIDE_RANGE: f64 = 2.6;

///
/// A target lying on the ground (injury Phase 3) is only ever stomped: from close enough, or
/// nothing yet (it walks in).
pub fn choose(family: Family, dist: f64, roll: f32, grab_ready: bool, trident: bool, target_down: bool) -> Option<MoveId> {
    let in_range = |m: &Move| dist >= m.range.0 && dist <= m.range.1;
    if target_down {
        return in_range(&STOMP).then_some(MoveId::Stomp);
    }
    if family == Family::Drowned && trident && in_range(&THRUST) && roll < 0.55 {
        return Some(MoveId::Thrust);
    }
    if dist > SWIPE.range.1 {
        return (grab_ready && in_range(&GRAB) && roll < 0.35).then_some(MoveId::Grab);
    }
    let heavy = if family == Family::Villager { MoveId::Flail } else { MoveId::Slam };
    if grab_ready && in_range(&GRAB) && roll < 0.15 {
        Some(MoveId::Grab)
    } else if roll < 0.6 {
        Some(MoveId::Swipe)
    } else {
        Some(heavy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [MoveId; 9] = [
        MoveId::Swipe,
        MoveId::SwipeBack,
        MoveId::Slam,
        MoveId::Grab,
        MoveId::Hold,
        MoveId::Thrust,
        MoveId::Flail,
        MoveId::Stagger,
        MoveId::Stomp,
    ];

    #[test]
    fn timelines_are_ordered_and_windows_inside() {
        for id in ALL {
            let m = get(id);
            assert_eq!(m.keys[0].0, 0.0, "{id:?}");
            assert!(m.keys.windows(2).all(|k| k[0].0 < k[1].0), "{id:?}");
            for w in m.windows {
                assert!(w.from < w.to && w.to <= m.length(), "{id:?}");
            }
            assert!(m.windows.windows(2).all(|p| p[0].to <= p[1].from), "{id:?}");
            assert_eq!(MoveId::from_u8(id as u8), Some(id));
        }
    }

    #[test]
    fn poses_ease_between_keys() {
        let p = SWIPE.pose_at(16.0);
        assert!(p.right.yaw < SWIPE_HOLD.right.yaw && p.right.yaw > SWIPE_END.right.yaw);
        assert_eq!(SWIPE.pose_at(-1.0), REST);
        assert_eq!(SWIPE.pose_at(99.0), REST);
    }

    #[test]
    fn mirror_swaps_arms() {
        let m = mirror(SWIPE_COCK);
        assert_eq!(m.left.yaw, -SWIPE_COCK.right.yaw);
        assert_eq!(m.twist, -SWIPE_COCK.twist);
    }

    #[test]
    fn choices_follow_distance() {
        assert_eq!(choose(Family::Zombie, 2.2, 0.1, true, false, false), Some(MoveId::Grab));
        assert_eq!(choose(Family::Zombie, 2.2, 0.5, true, false, false), None);
        assert_eq!(choose(Family::Zombie, 2.2, 0.1, false, false, false), None);
        assert_eq!(choose(Family::Zombie, 3.5, 0.1, true, false, false), None);
        assert_eq!(choose(Family::Zombie, 1.0, 0.3, false, false, false), Some(MoveId::Swipe));
        assert_eq!(choose(Family::Zombie, 1.0, 0.9, false, false, false), Some(MoveId::Slam));
        assert_eq!(choose(Family::Villager, 1.0, 0.9, false, false, false), Some(MoveId::Flail));
        assert_eq!(choose(Family::Drowned, 2.0, 0.2, false, true, false), Some(MoveId::Thrust));
    }

    #[test]
    fn a_downed_target_is_only_stomped() {
        for roll in [0.05, 0.5, 0.95] {
            assert_eq!(choose(Family::Zombie, 1.0, roll, true, false, true), Some(MoveId::Stomp));
            assert_eq!(choose(Family::Drowned, 1.1, roll, true, true, true), Some(MoveId::Stomp));
            assert_eq!(choose(Family::Zombie, 2.0, roll, true, false, true), None);
        }
    }
}
