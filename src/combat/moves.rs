//! The zombie family's movesets: each move is a pose timeline (keyframes in ticks from the
//! move's start) with strike windows, the parts of the timeline whose arc can hit. Everything
//! before the first window is the wind-up, everything after the last the recovery.
//!
//! Angles are radians in the humanoid model's frame (`ModelPart` x, y, z rotations): an arm's
//! pitch of -pi/2 holds it straight forward, a positive yaw swings a forward arm to the body's
//! right, a negative elbow bends the forearm forward and up; a positive knee folds the shin back.

pub(crate) use super::contact::StrikeKind;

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

pub(crate) const fn arm(pitch: f32, yaw: f32, roll: f32, elbow: f32) -> Arm {
    Arm { pitch, yaw, roll, elbow }
}
pub(crate) const fn leg(hip: f32, knee: f32) -> Leg {
    Leg { hip, knee }
}
pub(crate) const fn pose(right: Arm, left: Arm, twist: f32, lean: f32, right_leg: Leg, left_leg: Leg) -> Pose {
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
    /// The body itself (pass 4: a bite, a ram, a crush): a thick line `h` tenths of a block up
    /// from the feet, reaching `reach` tenths forward.
    Body { h: u8, reach: u8 },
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
    // ---- combat pass 2: humanoids ----
    /// A skeleton's bow swung into you up close: it shoves you back, then it hops away.
    BowBash = 10,
    /// A skeleton's push kick: the same shove and hop, from the foot.
    Kick = 11,
    /// A wither skeleton's diagonal sword slash.
    SwordSlash = 12,
    /// A wither skeleton's three-hit sword combo: slash, backslash, overhead chop.
    SwordCombo = 13,
    /// A wither skeleton's lunging sword thrust, from range.
    SwordThrust = 14,
    /// A piglin brute's two-hit axe combo: a diagonal chop and a reverse sweep.
    AxeChop = 15,
    /// A piglin brute's three-hit axe combo: chop, sweep and an overhead chop.
    AxeCombo = 16,
    /// A piglin brute's two-handed overhead slam: red flash, unblockable, a shockwave.
    AxeSlam = 17,
    /// A witch's harming potion thrown straight down at your feet.
    SplashHarm = 18,
    /// A witch's slowness potion thrown straight down at your feet.
    SplashSlow = 19,
    // ---- combat pass 2b ----
    /// A pillager (or crossbow piglin) runs from a target that came too close, to get range.
    Flee = 20,
    /// A cornered pillager's crossbow shoved into you: a shove back, a hop away, then it shoots.
    CrossbowShove = 21,
    /// A vex's charge: it halts and glows, a line shows where it will strike, then it dashes.
    VexCharge = 22,
    // ---- combat pass 3: the player's moves (`pmoves`) ----
    PJab = 40,
    PCross = 41,
    PHook = 42,
    PFistHeavy = 43,
    PSword1 = 44,
    PSword2 = 45,
    PSword3 = 46,
    PSwordHeavy = 47,
    PAxe1 = 48,
    PAxe2 = 49,
    PAxeHeavy = 50,
    PSpear1 = 51,
    PSpear2 = 52,
    PSpear3 = 53,
    PSpearHeavy = 54,
    PMace1 = 55,
    PMace2 = 56,
    PMaceHeavy = 57,
    PPlunge = 58,
    PFinishStab = 59,
    PFinishSmash = 60,
    PGuard = 61,
    PRoll = 62,
    // ---- pass 4: other hostiles (`beasts`) ----
    SpiderBite = 70,
    SpiderPounce = 71,
    CreeperLunge = 72,
    SlimeCrush = 73,
    MagmaCrush = 74,
    Nip = 75,
    EnderSwipe = 76,
    EnderBlink = 77,
    TuskToss = 78,
    TuskCharge = 79,
    RavagerBite = 80,
    RavagerRam = 81,
    PhantomSwoop = 82,
    WardenSwipe = 83,
    WardenSlam = 84,
    CreakingSwing = 85,
    // ---- pass 5 (`beasts`): defenders, neutral animals, the evoker and illusioner ----
    GolemSmash = 86,
    GolemPound = 87,
    WolfBite = 88,
    WolfLeap = 89,
    BearSwipe = 90,
    BearMaul = 91,
    PandaSwat = 92,
    BeeSting = 93,
    Repel = 94,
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
            10 => BowBash,
            11 => Kick,
            12 => SwordSlash,
            13 => SwordCombo,
            14 => SwordThrust,
            15 => AxeChop,
            16 => AxeCombo,
            17 => AxeSlam,
            18 => SplashHarm,
            19 => SplashSlow,
            20 => Flee,
            21 => CrossbowShove,
            22 => VexCharge,
            40 => PJab,
            41 => PCross,
            42 => PHook,
            43 => PFistHeavy,
            44 => PSword1,
            45 => PSword2,
            46 => PSword3,
            47 => PSwordHeavy,
            48 => PAxe1,
            49 => PAxe2,
            50 => PAxeHeavy,
            51 => PSpear1,
            52 => PSpear2,
            53 => PSpear3,
            54 => PSpearHeavy,
            55 => PMace1,
            56 => PMace2,
            57 => PMaceHeavy,
            58 => PPlunge,
            59 => PFinishStab,
            60 => PFinishSmash,
            61 => PGuard,
            62 => PRoll,
            70 => SpiderBite,
            71 => SpiderPounce,
            72 => CreeperLunge,
            73 => SlimeCrush,
            74 => MagmaCrush,
            75 => Nip,
            76 => EnderSwipe,
            77 => EnderBlink,
            78 => TuskToss,
            79 => TuskCharge,
            80 => RavagerBite,
            81 => RavagerRam,
            82 => PhantomSwoop,
            83 => WardenSwipe,
            84 => WardenSlam,
            85 => CreakingSwing,
            86 => GolemSmash,
            87 => GolemPound,
            88 => WolfBite,
            89 => WolfLeap,
            90 => BearSwipe,
            91 => BearMaul,
            92 => PandaSwat,
            93 => BeeSting,
            94 => Repel,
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
    /// A player it hits is shoved straight back this hard, blocks per tick (a skeleton's bash).
    pub shove: f64,
    /// The mob hops back from its target this hard as the recovery starts, blocks per tick.
    pub hop: f64,
    /// A shockwave this wide (blocks) where the weapon meets the ground at the last window's
    /// end; it hurts whoever stands on the ground in it (the brute's slam).
    pub quake: f64,
    /// A thrown potion (a witch): (release, landing) in timeline ticks. It lands on the mark
    /// where the target stood when the throw committed.
    pub throw: Option<(f32, f32)>,
    /// It keeps its feet through the wind-up instead of walking in (a witch).
    pub stand: bool,
    /// The share of `arm_drop` its arms take: 1 for a strike aimed along the arm (a zombie's
    /// swipe), less for a weapon's arc designed to come down through the chest anyway.
    pub aim: f32,
    /// A dash (a vex's charge): the whole body flies along a line, from and to these timeline
    /// ticks. The line is shown from the start of the wind-up and locks at `commit_at`.
    pub dash: Option<(f32, f32)>,
    /// It runs to a point away from its target instead of striking (a pillager getting range).
    pub flee: bool,
    /// Whether the body is redrawn in the move's pose (a flight keeps vanilla's walk).
    pub drawn: bool,
    /// Backhand swings (timeline ticks, from and to): the wrist turns the held item over its
    /// handle for them, so an axe leads with its edge on the way back across instead of the back
    /// of its head. It turns over the `WRIST_TURN` ticks before and back over those after.
    pub backhand: &'static [(f32, f32)],
    /// A player's heavy: the timeline holds at this tick (the wind-up's top) while the attack
    /// key stays held, charging it; 0 for a move that doesn't charge.
    pub charge: f32,
    /// Pass 4: an upward push with its lunge (a spider's pounce, a slime's hop), blocks a tick.
    pub leap: f64,
    /// Pass 4: the tick it vanishes and reappears behind its target (an enderman's blink), 0
    /// for none.
    pub blink: f32,
    /// Pass 4: an upward fling with its hit (a hoglin's tusks), blocks a tick.
    pub toss: f64,
}

/// How long the wrist takes to turn the held item over for a backhand (timeline ticks).
pub const WRIST_TURN: f32 = 3.0;

/// The defaults the moves fill in from.
pub(crate) const BASE: Move = Move {
    id: MoveId::Stagger,
    keys: &[],
    windows: &[],
    damage: 0.0,
    poise: 0.0,
    guard_cost: 1.0,
    fast: false,
    unblockable: false,
    grab: false,
    kind: StrikeKind::Blunt,
    range: (0.0, 0.0),
    lunge: 0.0,
    item_pitch: 0.0,
    shove: 0.0,
    hop: 0.0,
    quake: 0.0,
    throw: None,
    stand: false,
    aim: 1.0,
    dash: None,
    flee: false,
    drawn: true,
    backhand: &[],
    charge: 0.0,
    leap: 0.0,
    blink: 0.0,
    toss: 0.0,
};

impl Move {
    pub fn length(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.0)
    }
    /// When the first window opens: the wind-up's end.
    pub fn strike_at(&self) -> f32 {
        match (self.windows.first(), self.dash) {
            (Some(w), _) => w.from,
            (None, Some((from, _))) => from,
            _ => self.length(),
        }
    }
    pub fn recovery_from(&self) -> f32 {
        self.windows.last().map_or(0.0, |w| w.to)
    }
    /// Until when (timeline ticks) it keeps turning to its target: a strike commits 3 ticks
    /// before it lands, a throw 6 ticks before the release (the mark stops following).
    pub fn commit_at(&self) -> f32 {
        match self.throw {
            Some((release, _)) => release - 6.0,
            // A dash locks its line a little earlier, so the warning shows where it will go.
            None if self.dash.is_some() => self.strike_at() - 4.0,
            None => self.strike_at() - 3.0,
        }
    }
    /// The pose `t` ticks in, eased between keyframes.
    pub fn pose_at(&self, t: f32) -> Pose {
        sample(self.keys, t)
    }
    /// How far the held item is turned over its handle `t` ticks in: 0 for a forehand, 1 through
    /// a backhand, eased between.
    pub fn wrist_turn(&self, t: f32) -> f32 {
        let mut k: f32 = 0.0;
        for &(from, to) in self.backhand {
            let up = ((t - (from - WRIST_TURN)) / WRIST_TURN).clamp(0.0, 1.0);
            let down = ((to + WRIST_TURN - t) / WRIST_TURN).clamp(0.0, 1.0);
            k = k.max(up.min(down));
        }
        k * k * (3.0 - 2.0 * k)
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

pub(crate) const STANCE: (Leg, Leg) = (leg(-0.25, 0.35), leg(0.3, 0.25));

// Swipe: a right-arm hook from its right to its left. Wind-up 14, strike 14..18, recovery to 30.
pub(crate) const SWIPE_COCK: Pose = pose(arm(-1.5, 1.2, 0.0, -1.2), arm(-1.2, -0.25, 0.0, -0.3), 0.45, 0.0, STANCE.0, STANCE.1);
pub(crate) const SWIPE_HOLD: Pose = pose(arm(-1.55, 1.35, 0.0, -1.3), arm(-1.15, -0.3, 0.0, -0.35), 0.5, 0.05, STANCE.0, STANCE.1);
pub(crate) const SWIPE_END: Pose = pose(arm(-1.55, -1.1, 0.0, -0.35), arm(-1.3, -0.1, 0.0, -0.2), -0.45, 0.1, STANCE.0, STANCE.1);
pub(crate) const SWIPE_FOLLOW: Pose = pose(arm(-1.35, -1.25, 0.0, -0.5), arm(-1.4, 0.0, 0.0, -0.1), -0.35, 0.08, STANCE.0, STANCE.1);
static SWIPE_KEYS: [(f32, Pose); 6] = [(0.0, REST), (10.0, SWIPE_COCK), (14.0, SWIPE_HOLD), (18.0, SWIPE_END), (22.0, SWIPE_FOLLOW), (30.0, REST)];

// The chained backhand with the left arm: quicker (a fast attack), wind-up 8.
static SWIPE_BACK_KEYS: [(f32, Pose); 5] =
    [(0.0, SWIPE_FOLLOW), (8.0, mirror(SWIPE_HOLD)), (11.0, mirror(SWIPE_END)), (15.0, mirror(SWIPE_FOLLOW)), (24.0, REST)];

// Slam: both arms high over the head, then down. Wind-up 22, strike 22..26, recovery to 46.
pub(crate) const SLAM_UP: Pose = pose(arm(-2.85, 0.15, 0.1, -0.45), arm(-2.85, -0.15, -0.1, -0.45), 0.0, -0.12, leg(-0.1, 0.2), leg(0.1, 0.2));
pub(crate) const SLAM_TOP: Pose = pose(arm(-3.0, 0.12, 0.1, -0.5), arm(-3.0, -0.12, -0.1, -0.5), 0.0, -0.15, leg(-0.15, 0.25), leg(0.15, 0.25));
pub(crate) const SLAM_DOWN: Pose = pose(arm(-0.6, 0.12, 0.0, -0.1), arm(-0.6, -0.12, 0.0, -0.1), 0.0, 0.15, leg(-0.35, 0.55), leg(0.3, 0.45));
pub(crate) const SLAM_LOW: Pose = pose(arm(-0.55, 0.15, 0.0, -0.2), arm(-0.55, -0.15, 0.0, -0.2), 0.0, 0.12, leg(-0.3, 0.5), leg(0.25, 0.4));
static SLAM_KEYS: [(f32, Pose); 6] = [(0.0, REST), (14.0, SLAM_UP), (22.0, SLAM_TOP), (26.0, SLAM_DOWN), (38.0, SLAM_LOW), (46.0, REST)];

// Grab: arms pulled back and wide, then a lunge with both arms closing. Wind-up 16, strike
// 16..22, a stumbling recovery to 46 when it misses.
pub(crate) const GRAB_COIL: Pose = pose(arm(-1.15, 0.75, 0.25, -1.05), arm(-1.15, -0.75, -0.25, -1.05), 0.0, -0.1, leg(0.15, 0.6), leg(0.25, 0.55));
pub(crate) const GRAB_REACH: Pose = pose(arm(-1.6, -0.25, 0.0, -0.15), arm(-1.6, 0.25, 0.0, -0.15), 0.0, 0.15, leg(-0.45, 0.2), leg(0.4, 0.3));
pub(crate) const GRAB_MISS: Pose = pose(arm(-0.7, 0.1, 0.0, -0.25), arm(-0.7, -0.1, 0.0, -0.25), 0.0, 0.15, leg(-0.3, 0.4), leg(0.3, 0.3));
static GRAB_KEYS: [(f32, Pose); 6] = [(0.0, REST), (12.0, GRAB_COIL), (16.0, GRAB_COIL), (22.0, GRAB_REACH), (32.0, GRAB_MISS), (46.0, REST)];

// Hold: arms locked around the victim, the bite at 30, let go by 44.
pub(crate) const HUG: Pose = pose(arm(-1.45, -0.45, 0.0, -1.25), arm(-1.45, 0.45, 0.0, -1.25), 0.0, 0.1, leg(-0.2, 0.3), leg(0.2, 0.3));
pub(crate) const BITE: Pose = pose(arm(-1.35, -0.5, 0.0, -1.4), arm(-1.35, 0.5, 0.0, -1.4), 0.0, 0.15, leg(-0.25, 0.4), leg(0.2, 0.35));
static HOLD_KEYS: [(f32, Pose); 5] = [(0.0, GRAB_REACH), (4.0, HUG), (28.0, HUG), (31.0, BITE), (44.0, REST)];
/// The bite lands this many ticks into the hold.
pub const BITE_AT: f32 = 30.0;

// Thrust (a drowned's trident): drawn back, then straight out. Wind-up 16, strike 16..19,
// recovery to 34.
pub(crate) const THRUST_BACK: Pose = pose(arm(-1.1, 0.35, 0.1, -1.45), arm(-1.3, -0.3, 0.0, -0.4), 0.4, -0.05, STANCE.0, STANCE.1);
pub(crate) const THRUST_OUT: Pose = pose(arm(-1.62, -0.05, 0.0, 0.0), arm(-1.1, -0.35, 0.0, -0.5), -0.2, 0.15, leg(-0.4, 0.45), leg(0.35, 0.2));
static THRUST_KEYS: [(f32, Pose); 5] = [(0.0, REST), (12.0, THRUST_BACK), (16.0, THRUST_BACK), (19.0, THRUST_OUT), (34.0, REST)];

// Flail (a zombie villager): arms up and out, then three wild alternating swipes. Fast.
pub(crate) const FLAIL_UP: Pose = pose(arm(-2.4, 0.5, 0.2, -0.9), arm(-2.4, -0.5, -0.2, -0.9), 0.0, -0.05, leg(-0.1, 0.2), leg(0.1, 0.2));
pub(crate) const FLAIL_R: Pose = pose(arm(-0.95, -0.55, -0.1, -0.3), arm(-2.5, -0.5, -0.2, -0.9), -0.3, 0.1, STANCE.0, STANCE.1);
pub(crate) const FLAIL_L: Pose = mirror(FLAIL_R);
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
pub(crate) const RECOIL: Pose = pose(arm(-2.6, 0.7, 0.4, -0.4), arm(-2.4, -0.8, -0.4, -0.5), 0.15, -0.15, leg(0.3, 0.5), leg(-0.2, 0.3));
pub(crate) const SLUMP: Pose = pose(arm(-0.6, 0.3, 0.2, -0.3), arm(-0.5, -0.3, -0.2, -0.3), 0.0, 0.15, leg(0.0, 0.4), leg(0.0, 0.4));
static STAGGER_KEYS: [(f32, Pose); 4] = [(0.0, REST), (4.0, RECOIL), (20.0, SLUMP), (36.0, REST)];

// Stomp (a body down at its feet): the right knee drawn high, leaning back on the other leg,
// held, then the foot driven down onto the body. Wind-up 16, strike 16..20, recovery to 38.
pub(crate) const STOMP_LIFT: Pose = pose(arm(-1.15, 0.45, 0.2, -0.35), arm(-1.15, -0.45, -0.2, -0.35), 0.1, -0.12, leg(-1.35, 1.6), leg(0.1, 0.15));
pub(crate) const STOMP_TOP: Pose = pose(arm(-1.25, 0.5, 0.25, -0.4), arm(-1.25, -0.5, -0.25, -0.4), 0.12, -0.16, leg(-1.5, 1.75), leg(0.12, 0.2));
pub(crate) const STOMP_DOWN: Pose = pose(arm(-0.85, 0.35, 0.1, -0.2), arm(-0.85, -0.35, -0.1, -0.2), 0.0, 0.2, leg(-0.5, 0.0), leg(0.25, 0.35));
static STOMP_KEYS: [(f32, Pose); 6] = [(0.0, REST), (10.0, STOMP_LIFT), (16.0, STOMP_TOP), (20.0, STOMP_DOWN), (28.0, STOMP_DOWN), (38.0, REST)];

pub(crate) const fn w(from: f32, to: f32, side: Side) -> Window {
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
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
    ..BASE
};

// ---- combat pass 2: skeletons up close -------------------------------------------------------------
//
// Jack (Dec 12): a bow-bash or a kick that shoves you back, then they hop away to shoot again.
// Strays and bogged the same.

/// A skeleton's ready pose: the bow arm forward, the other hand by the string.
pub(crate) const SKEL_REST: Pose = pose(arm(-1.4, -0.1, 0.0, -0.15), arm(-1.35, 0.45, 0.0, -0.35), 0.0, 0.0, leg(0.0, 0.0), leg(0.0, 0.0));

// Bow-bash: the bow drawn back past its right shoulder, then hooked across into you. Quick:
// wind-up 10, strike 10..13, recovery to 24.
pub(crate) const BASH_COCK: Pose = pose(arm(-1.3, 1.15, 0.15, -1.35), arm(-1.1, -0.3, 0.0, -0.4), 0.5, -0.05, STANCE.0, STANCE.1);
pub(crate) const BASH_HOLD: Pose = pose(arm(-1.35, 1.3, 0.2, -1.45), arm(-1.05, -0.35, 0.0, -0.45), 0.55, -0.05, STANCE.0, STANCE.1);
pub(crate) const BASH_END: Pose = pose(arm(-1.55, -0.8, 0.0, -0.25), arm(-1.25, -0.1, 0.0, -0.2), -0.4, 0.12, leg(-0.4, 0.45), leg(0.35, 0.2));
pub(crate) const BASH_FOLLOW: Pose = pose(arm(-1.4, -1.0, 0.0, -0.4), arm(-1.3, 0.0, 0.0, -0.15), -0.3, 0.06, STANCE.0, STANCE.1);
static BASH_KEYS: [(f32, Pose); 6] = [(0.0, SKEL_REST), (7.0, BASH_COCK), (10.0, BASH_HOLD), (13.0, BASH_END), (16.0, BASH_FOLLOW), (24.0, SKEL_REST)];

// Kick: the right knee chambered high, leaning back with the arms out, then the foot driven
// straight out into your middle. Wind-up 11, strike 11..15, recovery to 28.
pub(crate) const KICK_CHAMBER: Pose = pose(arm(-1.0, 0.45, 0.25, -0.5), arm(-0.95, -0.55, -0.25, -0.5), 0.05, -0.15, leg(-1.45, 1.85), leg(0.1, 0.2));
pub(crate) const KICK_HOLD: Pose = pose(arm(-1.05, 0.5, 0.3, -0.55), arm(-1.0, -0.6, -0.3, -0.55), 0.08, -0.2, leg(-1.6, 1.95), leg(0.12, 0.25));
pub(crate) const KICK_OUT: Pose = pose(arm(-0.8, 0.55, 0.35, -0.3), arm(-0.75, -0.65, -0.35, -0.3), 0.0, -0.3, leg(-1.65, 0.05), leg(0.18, 0.3));
static KICK_KEYS: [(f32, Pose); 6] = [(0.0, SKEL_REST), (8.0, KICK_CHAMBER), (11.0, KICK_HOLD), (14.0, KICK_OUT), (18.0, KICK_OUT), (28.0, SKEL_REST)];

pub static BOW_BASH: Move = Move {
    id: MoveId::BowBash,
    keys: &BASH_KEYS,
    windows: &[w(10.0, 13.0, Side::Right)],
    damage: 0.75,
    poise: 12.0,
    range: (0.0, 1.5),
    lunge: 0.25,
    shove: 0.75,
    hop: 0.55,
    ..BASE
};
pub static KICK: Move = Move {
    id: MoveId::Kick,
    keys: &KICK_KEYS,
    windows: &[w(11.0, 15.0, Side::RightFoot)],
    damage: 1.0,
    poise: 16.0,
    range: (0.0, 1.3),
    lunge: 0.3,
    shove: 1.0,
    hop: 0.55,
    ..BASE
};

// ---- combat pass 2: wither skeletons' sword combos ------------------------------------------------
//
// Weapon arcs aim with part of `arm_drop` (`Move::aim`): the blade stands out across the grip, so
// a forward arm already holds it up through the chest. The numbers were tuned against a standing
// player (see `anim::tests`): blows land on the shoulders and upper chest.

/// The sword held low and ready.
pub(crate) const W_REST: Pose = pose(arm(-0.7, 0.1, 0.0, -0.35), arm(-0.35, -0.1, 0.0, -0.2), 0.0, 0.0, leg(0.0, 0.0), leg(0.0, 0.0));
// Slash: raised beside the head over the right shoulder, then down across to the left hip.
pub(crate) const W_COCK: Pose = pose(arm(-1.2, 0.5, -0.4, -0.9), arm(-1.0, -0.35, 0.0, -0.4), 0.4, -0.08, STANCE.0, STANCE.1);
pub(crate) const W_COCK_HOLD: Pose = pose(arm(-1.3, 0.6, -0.5, -1.0), arm(-0.95, -0.4, 0.0, -0.45), 0.5, -0.1, STANCE.0, STANCE.1);
pub(crate) const W_SLASH_END: Pose = pose(arm(-0.6, -0.3, 0.0, -0.2), arm(-0.9, -0.1, 0.0, -0.2), -0.35, 0.15, leg(-0.4, 0.45), leg(0.35, 0.2));
pub(crate) const W_FOLLOW: Pose = pose(arm(-0.45, -0.45, 0.0, -0.3), arm(-0.7, 0.0, 0.0, -0.2), -0.3, 0.08, STANCE.0, STANCE.1);
static W_SLASH_KEYS: [(f32, Pose); 6] = [(0.0, W_REST), (8.0, W_COCK), (12.0, W_COCK_HOLD), (16.0, W_SLASH_END), (21.0, W_FOLLOW), (30.0, W_REST)];
// Combo: the slash, a backslash from the left hip out to the right, then (delayed) the slash
// again from the top.
pub(crate) const W_BACK_COCK: Pose = pose(arm(-0.9, -1.05, -0.2, -0.3), arm(-0.85, 0.0, 0.0, -0.2), -0.5, 0.1, STANCE.0, STANCE.1);
pub(crate) const W_BACK_END: Pose = pose(arm(-1.0, 0.9, 0.15, -0.3), arm(-1.0, -0.3, 0.0, -0.3), 0.5, 0.05, leg(-0.35, 0.4), leg(0.3, 0.25));
static W_COMBO_KEYS: [(f32, Pose); 11] = [
    (0.0, W_REST),
    (8.0, W_COCK),
    (12.0, W_COCK_HOLD),
    (16.0, W_SLASH_END),
    (19.0, W_BACK_COCK),
    (23.0, W_BACK_END),
    (30.0, W_COCK),
    (34.0, W_COCK_HOLD),
    (38.0, W_SLASH_END),
    (46.0, W_FOLLOW),
    (56.0, W_REST),
];
// Thrust: drawn back, then a lunge with the blade straight out, angled down at the chest.
pub(crate) const W_TH_BACK: Pose = pose(arm(-1.0, 0.05, 0.1, -1.5), arm(-1.1, -0.3, 0.0, -0.4), 0.2, -0.05, STANCE.0, STANCE.1);
pub(crate) const W_TH_OUT: Pose = pose(arm(-2.1, -0.05, 0.0, 0.0), arm(-0.9, -0.35, 0.0, -0.5), -0.25, 0.2, leg(-0.5, 0.5), leg(0.4, 0.2));
static W_THRUST_KEYS: [(f32, Pose); 6] = [(0.0, W_REST), (10.0, W_TH_BACK), (14.0, W_TH_BACK), (17.0, W_TH_OUT), (23.0, W_TH_OUT), (34.0, W_REST)];

pub static SWORD_SLASH: Move = Move {
    id: MoveId::SwordSlash,
    keys: &W_SLASH_KEYS,
    windows: &[w(12.0, 16.0, Side::Right)],
    damage: 1.0,
    poise: 14.0,
    kind: StrikeKind::Cut,
    range: (0.0, 1.9),
    lunge: 0.25,
    ..BASE
};
pub static SWORD_COMBO: Move = Move {
    id: MoveId::SwordCombo,
    keys: &W_COMBO_KEYS,
    windows: &[w(12.0, 16.0, Side::Right), w(19.0, 23.0, Side::Right), w(34.0, 38.0, Side::Right)],
    damage: 0.8,
    poise: 11.0,
    kind: StrikeKind::Cut,
    range: (0.0, 1.9),
    lunge: 0.25,
    // The backhand (window 19-23), between the opening slash and the closing one.
    backhand: &[(19.0, 24.0)],
    ..BASE
};
pub static SWORD_THRUST: Move = Move {
    id: MoveId::SwordThrust,
    keys: &W_THRUST_KEYS,
    windows: &[w(14.0, 18.0, Side::Right)],
    damage: 1.25,
    poise: 18.0,
    guard_cost: 1.2,
    kind: StrikeKind::Stab,
    range: (1.4, 3.0),
    lunge: 0.55,
    item_pitch: -1.57,
    ..BASE
};

// ---- combat pass 2: the piglin brute's axe ----------------------------------------------------------
//
// Jack (Dec 12): slow wind-ups, 2-3 hit axe combos, and a red-flash overhead slam that must be
// dodged: a mini-boss.

/// The axe held low, shoulders forward.
pub(crate) const B_REST: Pose = pose(arm(-0.8, 0.15, 0.0, -0.4), arm(-0.55, -0.2, 0.0, -0.35), 0.0, 0.05, leg(-0.1, 0.15), leg(0.1, 0.15));
// The chop: the axe raised beside the head over the right shoulder, then down across to the
// left hip.
pub(crate) const B_COCK: Pose = pose(arm(-1.35, 0.5, -0.3, -0.9), arm(-1.05, -0.4, 0.0, -0.5), 0.4, -0.1, STANCE.0, STANCE.1);
pub(crate) const B_COCK_HOLD: Pose = pose(arm(-1.5, 0.6, -0.4, -1.0), arm(-1.0, -0.45, 0.0, -0.55), 0.5, -0.12, STANCE.0, STANCE.1);
pub(crate) const B_CHOP_END: Pose = pose(arm(-0.6, -0.3, 0.0, -0.2), arm(-0.9, -0.1, 0.0, -0.3), -0.35, 0.2, leg(-0.45, 0.5), leg(0.4, 0.25));
pub(crate) const B_CHOP_LOW: Pose = pose(arm(-0.45, -0.45, 0.0, -0.3), arm(-0.8, -0.1, 0.0, -0.3), -0.3, 0.15, leg(-0.4, 0.45), leg(0.35, 0.25));
// The reverse sweep: from the left hip out to the right, waist high.
pub(crate) const B_SWEEP_COCK: Pose = pose(arm(-0.9, -1.05, -0.2, -0.3), arm(-0.85, 0.05, 0.0, -0.25), -0.55, 0.12, STANCE.0, STANCE.1);
pub(crate) const B_SWEEP_END: Pose = pose(arm(-1.0, 0.9, 0.15, -0.3), arm(-1.0, -0.35, 0.0, -0.35), 0.55, 0.05, leg(-0.35, 0.4), leg(0.35, 0.25));
pub(crate) const B_SWEEP_FOLLOW: Pose = pose(arm(-0.85, 1.05, 0.15, -0.4), arm(-0.9, -0.3, 0.0, -0.35), 0.45, 0.0, STANCE.0, STANCE.1);
// Chop: wind-up 20, the chop 20..24, a 7-tick turn of the wrists, the reverse sweep 31..35,
// recovery to 54.
static B_CHOP_KEYS: [(f32, Pose); 8] = [
    (0.0, B_REST),
    (14.0, B_COCK),
    (20.0, B_COCK_HOLD),
    (24.0, B_CHOP_END),
    (31.0, B_SWEEP_COCK),
    (35.0, B_SWEEP_END),
    (42.0, B_SWEEP_FOLLOW),
    (54.0, B_REST),
];
// Combo: the same two, then the axe back up over the shoulder and a delayed third chop 48..52,
// recovery to 74.
static B_COMBO_KEYS: [(f32, Pose); 11] = [
    (0.0, B_REST),
    (14.0, B_COCK),
    (20.0, B_COCK_HOLD),
    (24.0, B_CHOP_END),
    (31.0, B_SWEEP_COCK),
    (35.0, B_SWEEP_END),
    (43.0, B_COCK),
    (48.0, B_COCK_HOLD),
    (52.0, B_CHOP_END),
    (62.0, B_CHOP_LOW),
    (74.0, B_REST),
];
// Slam: both hands on the haft, high overhead through a long red wind-up (28), down 28..32 into
// the ground in front, stuck there (the punish window), recovery to 64.
pub(crate) const B_SLAM_UP: Pose = pose(arm(-2.6, 0.0, 0.25, -0.6), arm(-2.6, 0.0, -0.25, -0.6), 0.0, -0.18, leg(-0.15, 0.25), leg(0.15, 0.25));
pub(crate) const B_SLAM_TOP: Pose = pose(arm(-2.8, 0.0, 0.3, -0.7), arm(-2.8, 0.0, -0.3, -0.7), 0.0, -0.22, leg(-0.2, 0.3), leg(0.2, 0.3));
pub(crate) const B_SLAM_DOWN: Pose = pose(arm(-0.9, -0.1, -0.35, -0.05), arm(-0.9, 0.1, 0.35, -0.05), 0.0, 0.3, leg(-0.5, 0.7), leg(0.4, 0.55));
pub(crate) const B_SLAM_STUCK: Pose = pose(arm(-0.8, -0.1, -0.35, -0.15), arm(-0.8, 0.1, 0.35, -0.15), 0.0, 0.28, leg(-0.45, 0.65), leg(0.35, 0.5));
static B_SLAM_KEYS: [(f32, Pose); 6] = [(0.0, B_REST), (16.0, B_SLAM_UP), (28.0, B_SLAM_TOP), (32.0, B_SLAM_DOWN), (48.0, B_SLAM_STUCK), (64.0, B_REST)];

pub static AXE_CHOP: Move = Move {
    id: MoveId::AxeChop,
    keys: &B_CHOP_KEYS,
    windows: &[w(20.0, 24.0, Side::Right), w(31.0, 35.0, Side::Right)],
    damage: 0.9,
    poise: 22.0,
    guard_cost: 1.5,
    kind: StrikeKind::Cut,
    range: (0.0, 1.6),
    lunge: 0.25,
    // The reverse sweep (window 31-35).
    backhand: &[(31.0, 36.0)],
    ..BASE
};
pub static AXE_COMBO: Move = Move {
    id: MoveId::AxeCombo,
    keys: &B_COMBO_KEYS,
    windows: &[w(20.0, 24.0, Side::Right), w(31.0, 35.0, Side::Right), w(48.0, 52.0, Side::Right)],
    damage: 0.85,
    poise: 20.0,
    guard_cost: 1.4,
    kind: StrikeKind::Cut,
    range: (0.0, 1.6),
    lunge: 0.25,
    // The reverse sweep (window 31-35); the third chop is a forehand again.
    backhand: &[(31.0, 36.0)],
    ..BASE
};
pub static AXE_SLAM: Move = Move {
    id: MoveId::AxeSlam,
    keys: &B_SLAM_KEYS,
    windows: &[w(28.0, 32.0, Side::Both)],
    damage: 1.6,
    poise: 45.0,
    guard_cost: 0.0,
    unblockable: true,
    kind: StrikeKind::Cut,
    range: (0.0, 1.9),
    lunge: 0.3,
    quake: 1.8,
    ..BASE
};

// ---- combat pass 2: witches up close ----------------------------------------------------------------
//
// Jack (Dec 12): in melee range a witch throws a harming or slowness potion straight down at your
// feet, telegraphed, then backs off. No melee. The witch isn't redrawn (its arms are one folded
// part); the telegraph is the glowing flask raised over its head and the ring on the ground.

static SPLASH_KEYS: [(f32, Pose); 2] = [(0.0, REST), (50.0, REST)];
/// How far a splash reaches from its mark (blocks, horizontally).
pub const SPLASH_RADIUS: f64 = 1.75;

pub static SPLASH_HARM: Move = Move {
    id: MoveId::SplashHarm,
    keys: &SPLASH_KEYS,
    range: (0.0, 3.2),
    throw: Some((18.0, 23.0)),
    stand: true,
    ..BASE
};
pub static SPLASH_SLOW: Move = Move {
    id: MoveId::SplashSlow,
    keys: &SPLASH_KEYS,
    range: (0.0, 3.2),
    throw: Some((18.0, 23.0)),
    stand: true,
    ..BASE
};

// ---- combat pass 2b ----

// A pillager's flight: vanilla's walk (not redrawn) to a point away from its target.
static FLEE_KEYS: [(f32, Pose); 2] = [(0.0, REST), (30.0, REST)];
/// How far a pillager runs from its target.
pub const FLEE_DIST: f64 = 7.0;
/// Still this close (feet to feet) when its flight ends: it is cornered.
pub const CORNERED: f64 = 3.0;
pub static FLEE: Move = Move {
    id: MoveId::Flee,
    keys: &FLEE_KEYS,
    range: (0.0, 4.5),
    flee: true,
    drawn: false,
    ..BASE
};
/// The skeleton's bow-bash, with a crossbow: a harder shove, then a hop back to shoot.
pub static CROSSBOW_SHOVE: Move = Move {
    id: MoveId::CrossbowShove,
    keys: &BASH_KEYS,
    windows: &[w(10.0, 13.0, Side::Right)],
    damage: 0.5,
    poise: 14.0,
    range: (0.0, 1.5),
    lunge: 0.25,
    shove: 1.1,
    hop: 0.5,
    ..BASE
};
// A vex's charge: 14 ticks halted with the line showing, a dash of up to 10, then it drifts.
static VEX_KEYS: [(f32, Pose); 2] = [(0.0, REST), (36.0, REST)];
/// How fast a vex dashes, blocks per tick.
pub const VEX_DASH_SPEED: f64 = 1.0;
pub static VEX_CHARGE: Move = Move {
    id: MoveId::VexCharge,
    keys: &VEX_KEYS,
    damage: 1.0,
    poise: 14.0,
    kind: StrikeKind::Cut,
    range: (1.5, 8.0),
    stand: true,
    dash: Some((14.0, 24.0)),
    drawn: false,
    ..BASE
};

/// Where a witch's flask is `t` ticks into a throw: raised from its hand (`hand`) over its head
/// through the wind-up, then arcing down onto `mark` between the release and the landing.
pub fn flask_at(t: f32, throw: (f32, f32), hand: [f64; 3], mark: [f64; 3]) -> [f64; 3] {
    let (release, land) = throw;
    let top = [hand[0], hand[1] + 0.9, hand[2]];
    if t < release {
        let k = f64::from((t / release.max(1.0)).clamp(0.0, 1.0));
        let e = k * k * (3.0 - 2.0 * k);
        return [hand[0], hand[1] + (top[1] - hand[1]) * e, hand[2]];
    }
    let k = f64::from(((t - release) / (land - release).max(1.0)).clamp(0.0, 1.0));
    let ground = [mark[0], mark[1] + 0.1, mark[2]];
    let apex = 0.6 * 4.0 * k * (1.0 - k);
    [top[0] + (ground[0] - top[0]) * k, top[1] + (ground[1] - top[1]) * k + apex, top[2] + (ground[2] - top[2]) * k]
}

/// How hard a splash lands on a body `d` blocks (horizontally) from its mark: 1 at the mark,
/// one half at the edge, None outside.
pub fn splash_share(d: f64) -> Option<f64> {
    (d <= SPLASH_RADIUS).then(|| 1.0 - 0.5 * (d / SPLASH_RADIUS))
}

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
        MoveId::BowBash => &BOW_BASH,
        MoveId::Kick => &KICK,
        MoveId::SwordSlash => &SWORD_SLASH,
        MoveId::SwordCombo => &SWORD_COMBO,
        MoveId::SwordThrust => &SWORD_THRUST,
        MoveId::AxeChop => &AXE_CHOP,
        MoveId::AxeCombo => &AXE_COMBO,
        MoveId::AxeSlam => &AXE_SLAM,
        MoveId::SplashHarm => &SPLASH_HARM,
        MoveId::SplashSlow => &SPLASH_SLOW,
        MoveId::Flee => &FLEE,
        MoveId::CrossbowShove => &CROSSBOW_SHOVE,
        MoveId::VexCharge => &VEX_CHARGE,
        // A player's move: always there for the player ids.
        other => super::pmoves::get(other).or_else(|| super::beasts::get(other)).unwrap_or(&STAGGER),
    }
}

// ---- the families ---------------------------------------------------------------------------------

/// A kind of mob that fights with our movesets: the zombie family (pass 1) and the humanoids
/// of pass 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Zombie,
    Husk,
    Drowned,
    Villager,
    Skeleton,
    Stray,
    Bogged,
    WitherSkeleton,
    Brute,
    Witch,
    // ---- pass 2b ----
    Piglin,
    ZombifiedPiglin,
    Vindicator,
    Pillager,
    Vex,
    // ---- pass 4 (`beasts`) ----
    Spider,
    CaveSpider,
    Creeper,
    Slime,
    MagmaCube,
    Silverfish,
    Endermite,
    Enderman,
    Hoglin,
    Zoglin,
    Ravager,
    Phantom,
    Warden,
    Creaking,
    Blaze,
    Ghast,
    Guardian,
    ElderGuardian,
    Breeze,
    // ---- pass 5 ----
    IronGolem,
    Wolf,
    PolarBear,
    Panda,
    Bee,
    Evoker,
    Illusioner,
}

impl Family {
    /// A pass 4 family (`beasts`).
    pub fn beast(self) -> bool {
        (self as u8) >= (Family::Spider as u8)
    }
    /// Whether its arcs catch any player they pass through (a hostile's), or only the one it is
    /// fighting (a defender's, a neutral animal's: pass 5).
    pub fn hits_bystanders(self) -> bool {
        !self.defender()
    }
    /// A defender or a neutral animal (pass 5).
    pub fn defender(self) -> bool {
        matches!(self, Family::IronGolem | Family::Wolf | Family::PolarBear | Family::Panda | Family::Bee)
    }
    /// Drawn (and ragdolled) as a humanoid: the earlier passes' families, and the enderman.
    pub fn humanoid(self) -> bool {
        !self.beast() || self == Family::Enderman
    }
    /// Every kind with a moveset (the goal registration walks it).
    pub const KINDS: [&'static str; 15] = [
        "minecraft:zombie",
        "minecraft:husk",
        "minecraft:drowned",
        "minecraft:zombie_villager",
        "minecraft:skeleton",
        "minecraft:stray",
        "minecraft:bogged",
        "minecraft:wither_skeleton",
        "minecraft:piglin_brute",
        "minecraft:witch",
        "minecraft:piglin",
        "minecraft:zombified_piglin",
        "minecraft:vindicator",
        "minecraft:pillager",
        "minecraft:vex",
    ];

    pub fn of(kind: &str) -> Option<Family> {
        Some(match kind {
            "minecraft:zombie" => Family::Zombie,
            "minecraft:husk" => Family::Husk,
            "minecraft:drowned" => Family::Drowned,
            "minecraft:zombie_villager" => Family::Villager,
            "minecraft:skeleton" => Family::Skeleton,
            "minecraft:stray" => Family::Stray,
            "minecraft:bogged" => Family::Bogged,
            "minecraft:wither_skeleton" => Family::WitherSkeleton,
            "minecraft:piglin_brute" => Family::Brute,
            "minecraft:witch" => Family::Witch,
            "minecraft:piglin" => Family::Piglin,
            "minecraft:zombified_piglin" => Family::ZombifiedPiglin,
            "minecraft:vindicator" => Family::Vindicator,
            "minecraft:pillager" => Family::Pillager,
            "minecraft:vex" => Family::Vex,
            _ => return super::beasts::family_of(kind),
        })
    }
    /// How much longer its moves take (a husk is heavier and slower).
    pub fn slowness(self) -> f32 {
        match self {
            Family::Husk => 1.15,
            // A vindicator swings the brute's axe moves, quicker.
            Family::Vindicator => 0.85,
            _ => 1.0,
        }
    }
    /// How big vanilla draws it (`HuskRenderer` draws husks at 1.0625, wither skeletons are 1.2,
    /// a witch is a villager's 15/16).
    pub fn render_scale(self) -> f64 {
        if self.beast() {
            return super::beasts::info(self).scale;
        }
        match self {
            Family::Husk => 1.0625,
            Family::WitherSkeleton => 1.2,
            Family::Witch | Family::Vindicator | Family::Pillager => 0.9375,
            _ => 1.0,
        }
    }
    /// Its size against the body its moveset was tuned on (a piglin swings the wither skeleton's
    /// sword moves at 1.0 instead of 1.2): `choose` shrinks the ranges by it.
    pub fn reach_scale(self) -> f64 {
        if self.beast() {
            return super::beasts::info(self).reach;
        }
        match self {
            Family::Piglin | Family::ZombifiedPiglin => 1.0 / 1.2,
            Family::Vindicator | Family::Pillager => 0.9375,
            _ => 1.0,
        }
    }
    /// How far above or below its target it may stand and still pick a move (a vex flies).
    pub fn max_rise(self) -> f64 {
        match self {
            Family::Vex => 4.5,
            // Pass 5: a bee dives from above.
            Family::Bee => 4.0,
            // Pass 4: a phantom swoops from high up; shooters fire from wherever they are.
            Family::Phantom => 20.0,
            Family::Blaze | Family::Ghast | Family::Breeze | Family::Guardian | Family::ElderGuardian => 16.0,
            _ => 2.0,
        }
    }
    /// Its body is drawn whole by us mid-move and vanilla's cancelled: a stray's or bogged's
    /// clothing is a separate model, and an illager's crossed arms aren't a humanoid part.
    pub fn whole(self) -> bool {
        self.outer().is_some() || matches!(self, Family::Vindicator | Family::Pillager)
    }
    /// An illager: its head's hat is hidden, as `IllagerModel` hides it.
    pub fn illager(self) -> bool {
        matches!(self, Family::Vindicator | Family::Pillager)
    }
    pub fn damage(self) -> f32 {
        if self == Family::Husk { 1.15 } else { 1.0 }
    }
    /// Whether a move redraws its body with bent limbs (a witch's arms are one folded part, so
    /// it keeps vanilla's body and its telegraph is the flask).
    pub fn redrawn(self) -> bool {
        !matches!(self, Family::Witch | Family::Vex) && self.humanoid()
    }
    /// The model layer and texture we redraw it from.
    pub fn layer(self, baby: bool) -> &'static str {
        if self.beast() {
            return super::beasts::info(self).layer;
        }
        match (self, baby) {
            (Family::Zombie, false) => "minecraft:zombie#main",
            (Family::Zombie, true) => "minecraft:zombie_baby#main",
            (Family::Husk, false) => "minecraft:husk#main",
            (Family::Husk, true) => "minecraft:husk_baby#main",
            (Family::Drowned, false) => "minecraft:drowned#main",
            (Family::Drowned, true) => "minecraft:drowned_baby#main",
            (Family::Villager, false) => "minecraft:zombie_villager#main",
            (Family::Villager, true) => "minecraft:zombie_villager_baby#main",
            (Family::Skeleton, _) => "minecraft:skeleton#main",
            (Family::Stray, _) => "minecraft:stray#main",
            (Family::Bogged, _) => "minecraft:bogged#main",
            (Family::WitherSkeleton, _) => "minecraft:wither_skeleton#main",
            (Family::Brute, _) => "minecraft:piglin_brute#main",
            (Family::Witch, _) => "minecraft:witch#main",
            (Family::Piglin, _) => "minecraft:piglin#main",
            (Family::ZombifiedPiglin, _) => "minecraft:zombified_piglin#main",
            (Family::Vindicator, _) => "minecraft:vindicator#main",
            (Family::Pillager, _) => "minecraft:pillager#main",
            (Family::Vex, _) => "minecraft:vex#main",
            _ => unreachable!("a beast's layer is its `beasts::info`"),
        }
    }
    pub fn texture(self) -> &'static str {
        if self.beast() {
            return super::beasts::info(self).texture;
        }
        match self {
            Family::Zombie => "entity/zombie/zombie",
            Family::Husk => "entity/zombie/husk",
            Family::Drowned => "entity/zombie/drowned",
            Family::Villager => "entity/zombie_villager/zombie_villager",
            Family::Skeleton => "entity/skeleton/skeleton",
            Family::Stray => "entity/skeleton/stray",
            Family::Bogged => "entity/skeleton/bogged",
            Family::WitherSkeleton => "entity/skeleton/wither_skeleton",
            Family::Brute => "entity/piglin/piglin_brute",
            Family::Witch => "entity/witch/witch",
            Family::Piglin => "entity/piglin/piglin",
            Family::ZombifiedPiglin => "entity/piglin/zombified_piglin",
            Family::Vindicator => "entity/illager/vindicator",
            Family::Pillager => "entity/illager/pillager",
            Family::Vex => "entity/illager/vex",
            _ => unreachable!("a beast's texture is its `beasts::info`"),
        }
    }
    /// The clothing layer vanilla draws over it with a model of its own (a stray's rags, a
    /// bogged's moss): the layer and its texture. Vanilla would draw it in its own pose over
    /// our bent limbs, so a move draws it on ours instead.
    pub fn outer(self) -> Option<(&'static str, &'static str)> {
        match self {
            Family::Stray => Some(("minecraft:stray#outer", "entity/skeleton/stray_overlay")),
            Family::Bogged => Some(("minecraft:bogged#outer", "entity/skeleton/bogged_overlay")),
            _ => None,
        }
    }
    /// The trail's glow (0xRRGGBB).
    pub fn glow(self) -> u32 {
        if self.beast() {
            return super::beasts::info(self).glow;
        }
        match self {
            Family::Zombie => 0xA8FF9A,
            Family::Husk => 0xFFC66A,
            Family::Drowned => 0x6AE6FF,
            Family::Villager => 0xC8FF6A,
            Family::Skeleton => 0xF2F0E4,
            Family::Stray => 0x9FE3FF,
            Family::Bogged => 0xB4E05A,
            Family::WitherSkeleton => 0xC890FF,
            Family::Brute => 0xFFC14D,
            Family::Witch => 0xC070FF,
            Family::Piglin => 0xFFD966,
            Family::ZombifiedPiglin => 0xFF9EC0,
            Family::Vindicator => 0xB8D0D8,
            Family::Pillager => 0x9FB4B0,
            Family::Vex => 0x9FD8FF,
            _ => unreachable!("a beast's glow is its `beasts::info`"),
        }
    }
    pub fn growl(self) -> &'static str {
        if self.beast() {
            return super::beasts::info(self).growl;
        }
        match self {
            Family::Zombie => "minecraft:entity.zombie.ambient",
            Family::Husk => "minecraft:entity.husk.ambient",
            Family::Drowned => "minecraft:entity.drowned.ambient",
            Family::Villager => "minecraft:entity.zombie_villager.ambient",
            Family::Skeleton => "minecraft:entity.skeleton.ambient",
            Family::Stray => "minecraft:entity.stray.ambient",
            Family::Bogged => "minecraft:entity.bogged.ambient",
            Family::WitherSkeleton => "minecraft:entity.wither_skeleton.ambient",
            Family::Brute => "minecraft:entity.piglin_brute.angry",
            Family::Witch => "minecraft:entity.witch.celebrate",
            Family::Piglin => "minecraft:entity.piglin.angry",
            Family::ZombifiedPiglin => "minecraft:entity.zombified_piglin.angry",
            Family::Vindicator => "minecraft:entity.vindicator.ambient",
            Family::Pillager => "minecraft:entity.pillager.ambient",
            Family::Vex => "minecraft:entity.vex.charge",
            _ => unreachable!("a beast's growl is its `beasts::info`"),
        }
    }
    /// How far (horizontally, feet to feet) it looks for a move: its longest move's far end.
    pub fn decide_range(self) -> f64 {
        if self.beast() {
            return super::beasts::decide_range(self);
        }
        match self {
            Family::Skeleton | Family::Stray | Family::Bogged => BOW_BASH.range.1,
            Family::WitherSkeleton => SWORD_THRUST.range.1,
            Family::Brute => AXE_SLAM.range.1,
            Family::Witch => SPLASH_HARM.range.1,
            Family::Piglin | Family::Pillager => FLEE.range.1,
            Family::ZombifiedPiglin => SWORD_THRUST.range.1 * Family::ZombifiedPiglin.reach_scale(),
            Family::Vindicator => AXE_CHOP.range.1 * Family::Vindicator.reach_scale(),
            Family::Vex => VEX_CHARGE.range.1,
            _ => DECIDE_RANGE,
        }
    }
    /// The pause after a move before the next (ticks: the least, and the most extra). A
    /// skeleton waits long enough to shoot, a witch to back off.
    pub fn pause(self) -> (i64, i64) {
        if self.beast() {
            return super::beasts::info(self).pause;
        }
        match self {
            Family::Skeleton | Family::Stray | Family::Bogged => (40, 30),
            Family::Witch => (60, 40),
            Family::Brute => (14, 18),
            Family::WitherSkeleton | Family::Piglin | Family::ZombifiedPiglin | Family::Vindicator => (10, 14),
            // Long enough to load and fire the crossbow after a shove.
            Family::Pillager => (30, 20),
            Family::Vex => (30, 40),
            _ => (8, 14),
        }
    }
    /// An effect its hits leave (id, ticks, amplifier): a wither skeleton's withering, as
    /// vanilla's melee gives it.
    pub fn on_hit(self) -> Option<(&'static str, i32, i32)> {
        if self.beast() {
            return super::beasts::on_hit(self);
        }
        (self == Family::WitherSkeleton).then_some(("minecraft:wither", 200, 0))
    }
}

/// How far (horizontally, feet to feet) a zombie-family mob looks for a move: the grab's far end.
pub const DECIDE_RANGE: f64 = 2.6;

/// What a family member picks at `dist` from its target: `roll` is a uniform draw 0..1,
/// `special_ready` whether its special's cooldown is over (a zombie's grab, a brute's slam),
/// `trident` whether it holds one.
///
/// A target lying on the ground (injury Phase 3) is only ever stomped: from close enough, or
/// nothing yet (it walks in). Skeletons leave a downed target to their bows; a witch splashes it.
#[cfg_attr(not(test), allow(dead_code))]
pub fn choose(family: Family, dist: f64, roll: f32, special_ready: bool, trident: bool, target_down: bool) -> Option<MoveId> {
    choose_with(family, dist, roll, special_ready, trident, false, target_down)
}

/// `choose`, knowing whether it holds a crossbow (a piglin with one fights like a pillager). A
/// pillager's `special_ready` is whether its last flight left it cornered.
pub fn choose_with(family: Family, dist: f64, roll: f32, special_ready: bool, trident: bool, crossbow: bool, target_down: bool) -> Option<MoveId> {
    // Ranges are tuned on the moveset's own body; a smaller one reaches less far.
    let dist = dist / family.reach_scale();
    let in_range = |m: &Move| dist >= m.range.0 && dist <= m.range.1;
    if family.beast() {
        return super::beasts::choose(family, dist, roll, special_ready, target_down);
    }
    match family {
        Family::Pillager => pillager(dist, special_ready, target_down),
        Family::Piglin if crossbow => pillager(dist, special_ready, target_down),
        Family::Piglin => swords(dist, roll, target_down, false),
        Family::ZombifiedPiglin => swords(dist, roll, target_down, special_ready),
        Family::Vindicator => {
            if target_down {
                return in_range(&STOMP).then_some(MoveId::Stomp);
            }
            if !in_range(&AXE_CHOP) {
                None
            } else if roll < 0.6 {
                Some(MoveId::AxeChop)
            } else {
                Some(MoveId::AxeCombo)
            }
        }
        Family::Vex => (!target_down && in_range(&VEX_CHARGE)).then_some(MoveId::VexCharge),
        Family::Skeleton | Family::Stray | Family::Bogged => {
            if target_down {
                None
            } else if in_range(&KICK) && roll < 0.45 {
                Some(MoveId::Kick)
            } else {
                in_range(&BOW_BASH).then_some(MoveId::BowBash)
            }
        }
        Family::WitherSkeleton => swords(dist, roll, target_down, false),
        Family::Brute => {
            if target_down {
                return in_range(&STOMP).then_some(MoveId::Stomp);
            }
            if special_ready && in_range(&AXE_SLAM) && roll < 0.3 {
                Some(MoveId::AxeSlam)
            } else if !in_range(&AXE_CHOP) {
                None
            } else if roll < 0.65 {
                Some(MoveId::AxeChop)
            } else {
                Some(MoveId::AxeCombo)
            }
        }
        Family::Witch => {
            if !in_range(&SPLASH_HARM) {
                None
            } else if roll < 0.6 {
                Some(MoveId::SplashHarm)
            } else {
                Some(MoveId::SplashSlow)
            }
        }
        // The zombie family (a beast returned above).
        _ => {
            if target_down {
                return in_range(&STOMP).then_some(MoveId::Stomp);
            }
            if family == Family::Drowned && trident && in_range(&THRUST) && roll < 0.55 {
                return Some(MoveId::Thrust);
            }
            if dist > SWIPE.range.1 {
                return (special_ready && in_range(&GRAB) && roll < 0.35).then_some(MoveId::Grab);
            }
            let heavy = if family == Family::Villager { MoveId::Flail } else { MoveId::Slam };
            if special_ready && in_range(&GRAB) && roll < 0.15 {
                Some(MoveId::Grab)
            } else if roll < 0.6 {
                Some(MoveId::Swipe)
            } else {
                Some(heavy)
            }
        }
    }
}

/// The sword set (a wither skeleton's, a piglin's): a thrust from range, a slash or combo up
/// close. `grab` adds a zombified piglin's zombie grab when it is ready.
fn swords(dist: f64, roll: f32, target_down: bool, grab: bool) -> Option<MoveId> {
    let in_range = |m: &Move| dist >= m.range.0 && dist <= m.range.1;
    if target_down {
        return in_range(&STOMP).then_some(MoveId::Stomp);
    }
    if grab && in_range(&GRAB) && roll < 0.2 {
        return Some(MoveId::Grab);
    }
    let thrust = in_range(&SWORD_THRUST);
    if dist > SWORD_SLASH.range.1 {
        (thrust && roll < 0.7).then_some(MoveId::SwordThrust)
    } else if roll < 0.4 {
        Some(MoveId::SwordSlash)
    } else if roll < 0.8 || !thrust {
        Some(MoveId::SwordCombo)
    } else {
        Some(MoveId::SwordThrust)
    }
}

/// A pillager: too close, it runs for range; cornered (its last flight didn't get away) or
/// pressed right up against, it shoves with the crossbow. A downed target is left to the bolts.
fn pillager(dist: f64, cornered: bool, target_down: bool) -> Option<MoveId> {
    if target_down || dist > FLEE.range.1 {
        return None;
    }
    let shove = dist >= CROSSBOW_SHOVE.range.0 && dist <= CROSSBOW_SHOVE.range.1;
    if shove && (cornered || dist <= 1.0) {
        Some(MoveId::CrossbowShove)
    } else {
        Some(MoveId::Flee)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const ALL: [MoveId; 22] = [
        MoveId::Swipe,
        MoveId::SwipeBack,
        MoveId::Slam,
        MoveId::Grab,
        MoveId::Hold,
        MoveId::Thrust,
        MoveId::Flail,
        MoveId::Stagger,
        MoveId::Stomp,
        MoveId::BowBash,
        MoveId::Kick,
        MoveId::SwordSlash,
        MoveId::SwordCombo,
        MoveId::SwordThrust,
        MoveId::AxeChop,
        MoveId::AxeCombo,
        MoveId::AxeSlam,
        MoveId::SplashHarm,
        MoveId::SplashSlow,
        MoveId::Flee,
        MoveId::CrossbowShove,
        MoveId::VexCharge,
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

    #[test]
    fn every_id_maps_to_its_own_move() {
        for id in ALL {
            assert_eq!(get(id).id, id);
        }
        assert_eq!(MoveId::from_u8(0), None);
        assert_eq!(MoveId::from_u8(23), None);
        assert_eq!(MoveId::from_u8(63), None);
    }

    #[test]
    fn every_family_kind_round_trips() {
        for k in Family::KINDS {
            let f = Family::of(k).expect(k);
            assert!(f.decide_range() > 0.0);
            assert!(f.layer(false).ends_with("#main"), "{k}");
        }
        assert_eq!(Family::of("minecraft:evoker"), Some(Family::Evoker));
        assert_eq!(Family::of("minecraft:cow"), None);
        assert!(!Family::Witch.redrawn());
        assert!(Family::Brute.redrawn());
    }

    #[test]
    fn skeletons_bash_or_kick_only_up_close() {
        for f in [Family::Skeleton, Family::Stray, Family::Bogged] {
            assert_eq!(choose(f, 1.0, 0.2, true, false, false), Some(MoveId::Kick));
            assert_eq!(choose(f, 1.0, 0.8, true, false, false), Some(MoveId::BowBash));
            assert_eq!(choose(f, 1.45, 0.2, true, false, false), Some(MoveId::BowBash));
            assert_eq!(choose(f, 2.5, 0.2, true, false, false), None, "farther, it shoots");
            assert_eq!(choose(f, 1.0, 0.2, true, false, true), None, "a downed target is left to the bow");
        }
        // Both shove and hop away.
        for m in [&BOW_BASH, &KICK] {
            assert!(m.shove > 0.0 && m.hop > 0.0);
        }
    }

    #[test]
    fn wither_skeletons_combo_up_close_and_thrust_from_range() {
        let f = Family::WitherSkeleton;
        assert_eq!(choose(f, 1.0, 0.2, true, false, false), Some(MoveId::SwordSlash));
        assert_eq!(choose(f, 1.0, 0.6, true, false, false), Some(MoveId::SwordCombo));
        assert_eq!(choose(f, 1.6, 0.9, true, false, false), Some(MoveId::SwordThrust));
        assert_eq!(choose(f, 2.5, 0.3, true, false, false), Some(MoveId::SwordThrust));
        assert_eq!(choose(f, 2.5, 0.9, true, false, false), None);
        assert_eq!(SWORD_COMBO.windows.len(), 3);
        assert_eq!(Family::WitherSkeleton.on_hit(), Some(("minecraft:wither", 200, 0)));
    }

    #[test]
    fn the_brute_combos_and_slams_with_a_red_flash() {
        let f = Family::Brute;
        assert_eq!(choose(f, 1.0, 0.1, true, false, false), Some(MoveId::AxeSlam));
        assert_eq!(choose(f, 1.0, 0.1, false, false, false), Some(MoveId::AxeChop), "the slam waits out its cooldown");
        assert_eq!(choose(f, 1.0, 0.9, true, false, false), Some(MoveId::AxeCombo));
        assert_eq!(AXE_CHOP.windows.len(), 2);
        assert_eq!(AXE_COMBO.windows.len(), 3);
        // Slow wind-ups: a full second before the first chop, 1.4 s before the slam.
        assert!(AXE_CHOP.strike_at() >= 20.0 && AXE_COMBO.strike_at() >= 20.0);
        assert!(AXE_SLAM.strike_at() >= 28.0);
        assert!(AXE_SLAM.unblockable && !AXE_SLAM.grab && AXE_SLAM.quake > 0.0);
        assert!(!AXE_CHOP.unblockable && !AXE_COMBO.unblockable);
    }

    /// Pass 2b: a sword piglin swings the sword set at its own (smaller) reach; with a crossbow it
    /// fights like a pillager.
    #[test]
    fn piglins_swing_swords_or_fight_like_pillagers() {
        let f = Family::Piglin;
        let k = f.reach_scale();
        for roll in [0.1, 0.5, 0.9] {
            let up_close = choose_with(f, 1.0, roll, true, false, false, false).unwrap();
            assert!(matches!(up_close, MoveId::SwordSlash | MoveId::SwordCombo | MoveId::SwordThrust));
        }
        assert_eq!(choose_with(f, SWORD_THRUST.range.1 * k - 0.05, 0.3, true, false, false, false), Some(MoveId::SwordThrust));
        assert_eq!(choose_with(f, SWORD_THRUST.range.1 * k + 0.1, 0.3, true, false, false, false), None);
        assert_eq!(choose_with(f, 3.0, 0.3, false, false, true, false), Some(MoveId::Flee));
        assert_eq!(choose_with(f, 0.8, 0.3, false, false, true, false), Some(MoveId::CrossbowShove));
        assert_eq!(choose_with(f, 0.8, 0.1, true, false, false, false).map(|m| m == MoveId::Grab), Some(false), "no grab");
    }

    #[test]
    fn zombified_piglins_add_the_grab() {
        let f = Family::ZombifiedPiglin;
        let d = 1.5 * f.reach_scale();
        assert_eq!(choose(f, d, 0.1, true, false, false), Some(MoveId::Grab));
        assert_ne!(choose(f, d, 0.1, false, false, false), Some(MoveId::Grab), "only when ready");
        assert_eq!(choose(f, 0.8, 0.5, true, false, true), Some(MoveId::Stomp));
    }

    #[test]
    fn vindicators_chop_and_combo_but_never_slam() {
        let f = Family::Vindicator;
        for roll in [0.0, 0.2, 0.4, 0.6, 0.8, 0.99] {
            let m = choose(f, 1.0, roll, true, false, false).unwrap();
            assert!(matches!(m, MoveId::AxeChop | MoveId::AxeCombo), "{m:?}");
        }
        assert_eq!(choose(f, 2.5, 0.3, true, false, false), None);
        assert!(f.slowness() < 1.0, "quicker than the brute");
    }

    /// A pillager runs from a target inside 4.5 blocks; if its flight left it cornered, or the
    /// target is right on it, it shoves. A downed target is left to its crossbow.
    #[test]
    fn pillagers_run_then_shove_when_cornered() {
        let f = Family::Pillager;
        let k = f.reach_scale();
        assert_eq!(choose(f, 3.5, 0.5, false, false, false), Some(MoveId::Flee));
        assert_eq!(choose(f, 1.2, 0.5, false, false, false), Some(MoveId::Flee));
        assert_eq!(choose(f, 1.2, 0.5, true, false, false), Some(MoveId::CrossbowShove));
        assert_eq!(choose(f, 0.8, 0.5, false, false, false), Some(MoveId::CrossbowShove));
        assert_eq!(choose(f, FLEE.range.1 * k + 0.1, 0.5, false, false, false), None);
        assert_eq!(choose(f, 3.0, 0.5, true, false, true), None);
        assert_eq!(choose(f, 3.0, 0.5, true, false, false), Some(MoveId::Flee), "cornered but not close: runs again");
        assert!(FLEE.flee && !FLEE.drawn && FLEE.windows.is_empty());
        assert!(CROSSBOW_SHOVE.shove > BOW_BASH.shove && CROSSBOW_SHOVE.hop > 0.0);
    }

    /// A vex charges from range; its line locks before the dash, at least 0.6 s after it shows.
    #[test]
    fn vexes_charge_with_a_warning() {
        let f = Family::Vex;
        assert_eq!(choose(f, 4.0, 0.5, false, false, false), Some(MoveId::VexCharge));
        assert_eq!(choose(f, 1.0, 0.5, false, false, false), None);
        assert_eq!(choose(f, 9.0, 0.5, false, false, false), None);
        let m = &VEX_CHARGE;
        let (from, to) = m.dash.unwrap();
        assert_eq!(m.strike_at(), from);
        assert!(m.commit_at() < from && m.commit_at() >= 8.0);
        assert!(from >= 12.0, "over half a second of warning");
        assert!(to > from && to < m.length());
        assert!(m.stand && !m.drawn && !m.unblockable);
        assert!(!f.redrawn() && f.max_rise() > 2.0);
    }

    /// The wrist turns the item over for each backhand window and is back for every forehand.
    #[test]
    fn the_wrist_turns_over_only_for_backhands() {
        for id in ALL {
            let m = get(id);
            for (i, w) in m.windows.iter().enumerate() {
                let back = m.backhand.iter().any(|&(a, b)| w.from >= a && w.to <= b);
                for k in 0..=4 {
                    let t = w.from + (w.to - w.from) * k as f32 / 4.0;
                    let turn = m.wrist_turn(t);
                    if back {
                        assert!((turn - 1.0).abs() < 1e-6, "{id:?} window {i} at {t}: {turn}");
                    } else {
                        assert!(turn.abs() < 1e-6, "{id:?} forehand window {i} at {t}: {turn}");
                    }
                }
            }
        }
        for id in [MoveId::SwordCombo, MoveId::AxeChop, MoveId::AxeCombo] {
            assert!(!get(id).backhand.is_empty(), "{id:?}");
            assert_eq!(get(id).wrist_turn(get(id).length()), 0.0, "{id:?} ends turned back");
        }
    }

    #[test]
    fn witches_only_splash() {
        let f = Family::Witch;
        assert_eq!(choose(f, 1.0, 0.3, true, false, false), Some(MoveId::SplashHarm));
        assert_eq!(choose(f, 1.0, 0.8, true, false, false), Some(MoveId::SplashSlow));
        assert_eq!(choose(f, 4.0, 0.3, true, false, false), None);
        for m in [&SPLASH_HARM, &SPLASH_SLOW] {
            assert!(m.windows.is_empty(), "no melee");
            assert!(m.stand);
            let (release, land) = m.throw.unwrap();
            // The mark stops following 6 ticks before the release: over half a second to step out.
            assert!(land - m.commit_at() >= 10.0);
            assert!(release < land && land < m.length());
        }
    }

    #[test]
    fn the_flask_rises_then_lands_on_the_mark() {
        let hand = [0.0, 65.3, 0.0];
        let mark = [2.0, 64.0, 1.0];
        let throw = (18.0, 23.0);
        assert_eq!(flask_at(0.0, throw, hand, mark), hand);
        let top = flask_at(18.0, throw, hand, mark);
        assert!((top[1] - 66.2).abs() < 1e-6);
        let mid = flask_at(20.5, throw, hand, mark);
        assert!(mid[1] > 65.0 && mid[0] > 0.5 && mid[0] < 1.5, "{mid:?}");
        let end = flask_at(23.0, throw, hand, mark);
        assert!((end[0] - 2.0).abs() < 1e-9 && (end[1] - 64.1).abs() < 1e-9 && (end[2] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_splash_is_strongest_at_its_mark() {
        assert_eq!(splash_share(0.0), Some(1.0));
        assert_eq!(splash_share(SPLASH_RADIUS), Some(0.5));
        assert_eq!(splash_share(SPLASH_RADIUS + 0.01), None);
    }

    #[test]
    fn the_new_moves_commit_before_they_strike() {
        for id in [MoveId::BowBash, MoveId::Kick, MoveId::SwordSlash, MoveId::SwordCombo, MoveId::SwordThrust, MoveId::AxeChop, MoveId::AxeCombo, MoveId::AxeSlam] {
            let m = get(id);
            assert!(m.commit_at() < m.strike_at(), "{id:?}");
            assert!(m.strike_at() >= 10.0, "{id:?}: a readable wind-up");
        }
    }
}
