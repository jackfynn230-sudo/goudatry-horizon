//! Combat pass 4: the other hostiles; pass 5: the defenders (iron golems), the neutral animals
//! that fight (wolves, polar bears, pandas, bees) and the evoker's and illusioner's shove. Their families, movesets and choices; `moves` holds the
//! shared types and dispatches here for these families.
//!
//! Most of them strike with their body (a bite, a ram, a tusk toss, a crush): `Side::Body`
//! windows sweep a thick line from the chest forward. Their keys are `Pose`s read as body
//! channels (`bp`): `lean` the body's pitch (forward positive, rearing negative), the right arm's
//! pitch the head's (down positive), the left arm's the front legs' raise; the drawing reads
//! them per family. An enderman is a humanoid and fights with its long arms.

use super::moves::{arm, leg, pose, w, Family, Move, MoveId, Pose, Side, StrikeKind, BASE};

/// The families' kinds (the goal registration walks them).
pub const KINDS: [&str; 26] = [
    "minecraft:iron_golem",
    "minecraft:wolf",
    "minecraft:polar_bear",
    "minecraft:panda",
    "minecraft:bee",
    "minecraft:evoker",
    "minecraft:illusioner",
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:creeper",
    "minecraft:slime",
    "minecraft:magma_cube",
    "minecraft:silverfish",
    "minecraft:endermite",
    "minecraft:enderman",
    "minecraft:hoglin",
    "minecraft:zoglin",
    "minecraft:ravager",
    "minecraft:phantom",
    "minecraft:warden",
    "minecraft:creaking",
    "minecraft:blaze",
    "minecraft:ghast",
    "minecraft:guardian",
    "minecraft:elder_guardian",
    "minecraft:breeze",
];

pub fn family_of(kind: &str) -> Option<Family> {
    Some(match kind {
        "minecraft:spider" => Family::Spider,
        "minecraft:cave_spider" => Family::CaveSpider,
        "minecraft:creeper" => Family::Creeper,
        "minecraft:slime" => Family::Slime,
        "minecraft:magma_cube" => Family::MagmaCube,
        "minecraft:silverfish" => Family::Silverfish,
        "minecraft:endermite" => Family::Endermite,
        "minecraft:enderman" => Family::Enderman,
        "minecraft:hoglin" => Family::Hoglin,
        "minecraft:zoglin" => Family::Zoglin,
        "minecraft:ravager" => Family::Ravager,
        "minecraft:phantom" => Family::Phantom,
        "minecraft:warden" => Family::Warden,
        "minecraft:creaking" => Family::Creaking,
        "minecraft:blaze" => Family::Blaze,
        "minecraft:ghast" => Family::Ghast,
        "minecraft:guardian" => Family::Guardian,
        "minecraft:elder_guardian" => Family::ElderGuardian,
        "minecraft:breeze" => Family::Breeze,
        "minecraft:iron_golem" => Family::IronGolem,
        "minecraft:wolf" => Family::Wolf,
        "minecraft:polar_bear" => Family::PolarBear,
        "minecraft:panda" => Family::Panda,
        "minecraft:bee" => Family::Bee,
        "minecraft:evoker" => Family::Evoker,
        "minecraft:illusioner" => Family::Illusioner,
        _ => return None,
    })
}

/// What a beast family is drawn and heard as.
pub struct Info {
    /// The model layer and texture (the enderman is redrawn as a humanoid; the rest are posed
    /// part by part where the drawing does it).
    pub layer: &'static str,
    pub texture: &'static str,
    pub glow: u32,
    pub growl: &'static str,
    /// How big vanilla draws it against its model.
    pub scale: f64,
    /// Against the body its moveset was tuned on (`choose` shrinks the ranges by it).
    pub reach: f64,
    /// The pause between moves (least, most extra).
    pub pause: (i64, i64),
}

pub fn info(f: Family) -> Info {
    let i = |layer, texture, glow, growl, scale, reach, pause| Info { layer, texture, glow, growl, scale, reach, pause };
    match f {
        Family::Spider => i("minecraft:spider#main", "entity/spider/spider", 0xFF4A4A, "minecraft:entity.spider.ambient", 1.0, 1.0, (10, 16)),
        Family::CaveSpider => i("minecraft:cave_spider#main", "entity/spider/cave_spider", 0x5AF0D0, "minecraft:entity.spider.ambient", 0.7, 0.7, (8, 12)),
        Family::Creeper => i("minecraft:creeper#main", "entity/creeper/creeper", 0x9CFF5A, "minecraft:entity.creeper.primed", 1.0, 1.0, (60, 30)),
        Family::Slime => i("minecraft:slime#main", "entity/slime/slime", 0x7CFF7C, "minecraft:entity.slime.jump", 1.0, 1.0, (14, 16)),
        Family::MagmaCube => i("minecraft:magma_cube#main", "entity/slime/magmacube", 0xFF8A2A, "minecraft:entity.magma_cube.jump", 1.0, 1.0, (14, 16)),
        Family::Silverfish => i("minecraft:silverfish#main", "entity/silverfish", 0xC8C8D8, "minecraft:entity.silverfish.ambient", 1.0, 1.0, (6, 8)),
        Family::Endermite => i("minecraft:endermite#main", "entity/endermite", 0xD070FF, "minecraft:entity.endermite.ambient", 1.0, 1.0, (6, 8)),
        Family::Enderman => i("minecraft:enderman#main", "entity/enderman/enderman", 0xD070FF, "minecraft:entity.enderman.scream", 1.0, 1.0, (12, 16)),
        Family::Hoglin => i("minecraft:hoglin#main", "entity/hoglin/hoglin", 0xFF9A5A, "minecraft:entity.hoglin.angry", 1.0, 1.0, (12, 16)),
        Family::Zoglin => i("minecraft:zoglin#main", "entity/hoglin/zoglin", 0xFF7AB0, "minecraft:entity.zoglin.angry", 1.0, 1.0, (10, 14)),
        Family::Ravager => i("minecraft:ravager#main", "entity/illager/ravager", 0xB8D0D8, "minecraft:entity.ravager.roar", 1.0, 1.0, (16, 18)),
        Family::Phantom => i("minecraft:phantom#main", "entity/phantom", 0x7AB8FF, "minecraft:entity.phantom.swoop", 1.0, 1.0, (40, 40)),
        Family::Warden => i("minecraft:warden#main", "entity/warden/warden", 0x3AE0E8, "minecraft:entity.warden.angry", 1.0, 1.0, (14, 16)),
        Family::Creaking => i("minecraft:creaking#main", "entity/creaking/creaking", 0xFF9A3A, "minecraft:entity.creaking.attack", 1.0, 1.0, (12, 16)),
        Family::Blaze => i("minecraft:blaze#main", "entity/blaze", 0xFFB030, "minecraft:entity.blaze.ambient", 1.0, 1.0, (40, 30)),
        Family::Ghast => i("minecraft:ghast#main", "entity/ghast/ghast", 0xFF6A3A, "minecraft:entity.ghast.warn", 4.5, 1.0, (50, 30)),
        Family::Guardian => i("minecraft:guardian#main", "entity/guardian", 0xFFD060, "minecraft:entity.guardian.attack", 1.0, 1.0, (60, 20)),
        Family::ElderGuardian => i("minecraft:elder_guardian#main", "entity/guardian_elder", 0xFFD060, "minecraft:entity.elder_guardian.ambient", 2.35, 1.0, (60, 20)),
        Family::Breeze => i("minecraft:breeze#main", "entity/breeze/breeze", 0x9FE8FF, "minecraft:entity.breeze.charge", 1.0, 1.0, (30, 30)),
        Family::IronGolem => i("minecraft:iron_golem#main", "entity/iron_golem/iron_golem", 0xFFE0B0, "minecraft:entity.iron_golem.attack", 1.0, 1.0, (14, 14)),
        Family::Wolf => i("minecraft:wolf#main", "entity/wolf/wolf_angry", 0xFFD27A, "minecraft:entity.wolf.growl", 1.0, 1.0, (8, 12)),
        Family::PolarBear => i("minecraft:polar_bear#main", "entity/bear/polarbear", 0xD8F0FF, "minecraft:entity.polar_bear.warning", 1.0, 1.0, (14, 16)),
        Family::Panda => i("minecraft:panda#main", "entity/panda/aggressive_panda", 0xFFFFFF, "minecraft:entity.panda.aggressive_ambient", 1.0, 1.0, (16, 16)),
        Family::Bee => i("minecraft:bee#main", "entity/bee/bee_angry", 0xFFD040, "minecraft:entity.bee.loop_aggressive", 1.0, 1.0, (30, 30)),
        Family::Evoker => i("minecraft:evoker#main", "entity/illager/evoker", 0xC8A0FF, "minecraft:entity.evoker.prepare_attack", 1.0, 1.0, (20, 20)),
        Family::Illusioner => i("minecraft:illusioner#main", "entity/illager/illusioner", 0x7AA8FF, "minecraft:entity.illusioner.prepare_mirror", 1.0, 1.0, (20, 20)),
        _ => i("", "", 0xFFFFFF, "", 1.0, 1.0, (8, 14)),
    }
}

/// An effect its hits leave (id, ticks, amplifier): a cave spider's poison, a magma cube's
/// burn is set by `burns`.
pub fn on_hit(f: Family) -> Option<(&'static str, i32, i32)> {
    match f {
        Family::CaveSpider => Some(("minecraft:poison", 140, 0)),
        Family::Warden => Some(("minecraft:darkness", 120, 0)),
        // Pass 5: a bee's sting poisons, as vanilla's (Normal).
        Family::Bee => Some(("minecraft:poison", 200, 0)),
        _ => None,
    }
}

// ---- body poses ----

/// A body pose: its pitch (forward positive, rearing negative), its head's pitch (down
/// positive), its front legs' raise.
pub(crate) const fn bp(lean: f32, head: f32, front: f32) -> Pose {
    pose(arm(head, 0.0, 0.0, 0.0), arm(front, 0.0, 0.0, 0.0), 0.0, lean, leg(0.0, 0.0), leg(0.0, 0.0))
}
pub(crate) const STILL: Pose = bp(0.0, 0.0, 0.0);

/// A body window: a line `h` tenths of a block up from the feet reaching `reach` tenths forward.
const fn body(from: f32, to: f32, h: u8, reach: u8) -> super::moves::Window {
    w(from, to, Side::Body { h, reach })
}

// Spider: a bite (rear a touch, head down into it), and a pounce (rear high, front legs up, leap).
static BITE_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (6.0, bp(-0.2, -0.5, 0.6)), (8.0, bp(0.25, 0.45, 0.2)), (11.0, bp(0.25, 0.45, 0.2)), (16.0, STILL)];
static POUNCE_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (10.0, bp(-0.45, -0.4, 1.0)), (12.0, bp(0.2, 0.3, 0.7)), (18.0, bp(0.1, 0.2, 0.3)), (26.0, STILL)];
pub static SPIDER_BITE: Move =
    Move { id: MoveId::SpiderBite, keys: &BITE_KEYS, windows: &[body(8.0, 11.0, 4, 13)], damage: 1.0, poise: 10.0, kind: StrikeKind::Cut, range: (0.0, 2.0), lunge: 0.3, drawn: false, ..BASE };
pub static SPIDER_POUNCE: Move = Move {
    id: MoveId::SpiderPounce,
    keys: &POUNCE_KEYS,
    windows: &[body(12.0, 18.0, 5, 12)],
    damage: 1.3,
    poise: 22.0,
    kind: StrikeKind::Cut,
    range: (2.4, 6.0),
    lunge: 0.95,
    leap: 0.42,
    drawn: false,
    ..BASE
};

// Creeper: crouches back, then lunges; vanilla's swell follows once it's close.
static CREEP_KEYS: [(f32, Pose); 4] = [(0.0, STILL), (9.0, bp(-0.35, 0.0, 0.0)), (11.0, bp(0.3, 0.0, 0.0)), (18.0, STILL)];
pub static CREEPER_LUNGE: Move = Move {
    id: MoveId::CreeperLunge,
    keys: &CREEP_KEYS,
    windows: &[body(11.0, 14.0, 8, 7)],
    damage: 0.25,
    poise: 8.0,
    range: (2.2, 5.5),
    lunge: 1.1,
    leap: 0.2,
    drawn: false,
    ..BASE
};

// Slimes: a hop that comes down on you, shaking the ground where it lands.
static CRUSH_KEYS: [(f32, Pose); 3] = [(0.0, STILL), (12.0, STILL), (22.0, STILL)];
pub static SLIME_CRUSH: Move = Move {
    id: MoveId::SlimeCrush,
    keys: &CRUSH_KEYS,
    windows: &[body(12.0, 16.0, 3, 4)],
    damage: 1.0,
    poise: 14.0,
    range: (0.6, 3.5),
    lunge: 0.55,
    leap: 0.42,
    quake: 1.1,
    drawn: false,
    ..BASE
};
pub static MAGMA_CRUSH: Move = Move { id: MoveId::MagmaCrush, leap: 0.62, lunge: 0.7, quake: 1.4, range: (0.6, 4.5), poise: 18.0, ..SLIME_CRUSH };

// Silverfish and endermites: quick nips.
static NIP_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (3.0, bp(-0.2, 0.0, 0.0)), (4.0, bp(0.2, 0.0, 0.0)), (6.0, bp(0.2, 0.0, 0.0)), (9.0, STILL)];
pub static NIP: Move =
    Move { id: MoveId::Nip, keys: &NIP_KEYS, windows: &[body(4.0, 6.0, 2, 6)], damage: 1.0, poise: 3.0, fast: true, kind: StrikeKind::Cut, range: (0.0, 1.3), lunge: 0.2, drawn: false, ..BASE };

// Enderman: a long-armed swipe, and the blink: a flicker, gone, then behind you with two quick
// swipes.
use super::moves::{mirror, REST, SWIPE_COCK, SWIPE_END, SWIPE_HOLD};
static ESWIPE_KEYS: [(f32, Pose); 5] = [(0.0, REST), (8.0, SWIPE_COCK), (11.0, SWIPE_HOLD), (14.0, SWIPE_END), (22.0, REST)];
static BLINK_KEYS: [(f32, Pose); 8] = [
    (0.0, REST),
    (10.0, REST),
    (14.0, SWIPE_COCK),
    (16.0, SWIPE_HOLD),
    (18.0, SWIPE_END),
    (21.0, mirror(SWIPE_HOLD)),
    (23.0, mirror(SWIPE_END)),
    (32.0, REST),
];
/// The tick a blink strike vanishes and reappears behind its target.
pub const BLINK_AT: f32 = 10.0;
pub static ENDER_SWIPE: Move = Move {
    id: MoveId::EnderSwipe,
    keys: &ESWIPE_KEYS,
    windows: &[w(11.0, 14.0, Side::Right)],
    damage: 1.0,
    poise: 16.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 3.0),
    lunge: 0.25,
    ..BASE
};
pub static ENDER_BLINK: Move = Move {
    id: MoveId::EnderBlink,
    keys: &BLINK_KEYS,
    windows: &[w(16.0, 18.0, Side::Right), w(21.0, 23.0, Side::Left)],
    damage: 0.8,
    poise: 12.0,
    fast: true,
    kind: StrikeKind::Blunt,
    range: (2.0, 10.0),
    stand: true,
    blink: BLINK_AT,
    ..BASE
};
/// The arcs' reach of an enderman's long arms: as a 14-texel blade along each forearm.
pub const ENDER_ARM: f64 = 14.0;

// Hoglins and zoglins: the tusk toss (head down, then flung up), and the charge.
static TOSS_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (8.0, bp(0.15, 0.7, 0.0)), (11.0, bp(-0.15, -0.8, 0.0)), (14.0, bp(-0.1, -0.6, 0.0)), (20.0, STILL)];
static CHARGE_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (10.0, bp(0.0, 0.6, 0.0)), (12.0, bp(0.1, 0.7, 0.0)), (18.0, bp(0.1, 0.7, 0.0)), (26.0, STILL)];
pub static TUSK_TOSS: Move = Move {
    id: MoveId::TuskToss,
    keys: &TOSS_KEYS,
    windows: &[body(10.0, 13.0, 7, 14)],
    damage: 1.0,
    poise: 25.0,
    kind: StrikeKind::Stab,
    range: (0.0, 2.3),
    lunge: 0.35,
    shove: 0.9,
    toss: 0.55,
    drawn: false,
    ..BASE
};
pub static TUSK_CHARGE: Move = Move {
    id: MoveId::TuskCharge,
    keys: &CHARGE_KEYS,
    windows: &[body(11.0, 18.0, 7, 12)],
    damage: 1.2,
    poise: 30.0,
    kind: StrikeKind::Blunt,
    range: (3.0, 7.0),
    lunge: 1.7,
    shove: 1.0,
    toss: 0.3,
    drawn: false,
    ..BASE
};

// Ravager: the bite, and the ram.
static RBITE_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (8.0, bp(-0.1, -0.5, 0.0)), (11.0, bp(0.1, 0.5, 0.0)), (14.0, bp(0.1, 0.5, 0.0)), (22.0, STILL)];
static RAM_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (12.0, bp(0.0, 0.5, 0.0)), (14.0, bp(0.15, 0.7, 0.0)), (20.0, bp(0.15, 0.7, 0.0)), (30.0, STILL)];
pub static RAVAGER_BITE: Move = Move {
    id: MoveId::RavagerBite,
    keys: &RBITE_KEYS,
    windows: &[body(11.0, 14.0, 14, 22)],
    damage: 1.0,
    poise: 25.0,
    kind: StrikeKind::Cut,
    range: (0.0, 3.2),
    lunge: 0.3,
    drawn: false,
    ..BASE
};
pub static RAVAGER_RAM: Move = Move {
    id: MoveId::RavagerRam,
    keys: &RAM_KEYS,
    windows: &[body(13.0, 20.0, 12, 20)],
    damage: 1.3,
    poise: 45.0,
    kind: StrikeKind::Blunt,
    range: (3.5, 8.5),
    lunge: 2.1,
    shove: 1.4,
    toss: 0.35,
    drawn: false,
    ..BASE
};

// Phantom: a screech and a glow, then a swoop down its locked line (the vex's dash).
static SWOOP_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (30.0, STILL)];
pub static PHANTOM_SWOOP: Move = Move {
    id: MoveId::PhantomSwoop,
    keys: &SWOOP_KEYS,
    damage: 1.0,
    poise: 14.0,
    kind: StrikeKind::Cut,
    range: (1.5, 14.0),
    stand: true,
    dash: Some((16.0, 28.0)),
    drawn: false,
    ..BASE
};

// Warden: a swipe, and a two-handed slam that can't be blocked, shaking the ground.
static WSWIPE_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (22.0, STILL)];
static WSLAM_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (34.0, STILL)];
pub static WARDEN_SWIPE: Move = Move {
    id: MoveId::WardenSwipe,
    keys: &WSWIPE_KEYS,
    windows: &[body(10.0, 13.0, 18, 18)],
    damage: 1.0,
    poise: 30.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 3.0),
    lunge: 0.3,
    drawn: false,
    ..BASE
};
pub static WARDEN_SLAM: Move = Move {
    id: MoveId::WardenSlam,
    keys: &WSLAM_KEYS,
    windows: &[body(18.0, 21.0, 10, 16)],
    damage: 1.4,
    poise: 60.0,
    unblockable: true,
    kind: StrikeKind::Blunt,
    range: (0.0, 3.2),
    quake: 2.6,
    drawn: false,
    ..BASE
};

// Creaking: its swing.
static CSWING_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (24.0, STILL)];
pub static CREAKING_SWING: Move = Move {
    id: MoveId::CreakingSwing,
    keys: &CSWING_KEYS,
    windows: &[body(12.0, 15.0, 20, 16)],
    damage: 1.0,
    poise: 20.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 2.6),
    lunge: 0.2,
    drawn: false,
    ..BASE
};

// ---- pass 5 ----

// Iron golem: both arms raised high, then brought down together, flinging what they hit up as
// vanilla's swing does; and the ground-pound, arms higher and longer, against a crowd. Its arms
// are posed (`beastdraw`): the front channel raises them.
static SMASH_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (10.0, bp(0.0, 0.0, 2.6)), (12.0, bp(0.0, 0.0, 2.7)), (14.0, bp(0.0, 0.0, 0.2)), (24.0, STILL)];
static POUND_KEYS: [(f32, Pose); 5] = [(0.0, STILL), (15.0, bp(0.0, 0.0, 3.0)), (17.0, bp(0.0, 0.0, 3.1)), (20.0, bp(0.0, 0.0, -0.1)), (32.0, STILL)];
pub static GOLEM_SMASH: Move = Move {
    id: MoveId::GolemSmash,
    keys: &SMASH_KEYS,
    windows: &[body(12.0, 15.0, 16, 17)],
    damage: 1.0,
    poise: 40.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 2.6),
    lunge: 0.25,
    shove: 0.45,
    toss: 0.75,
    drawn: false,
    ..BASE
};
pub static GOLEM_POUND: Move = Move {
    id: MoveId::GolemPound,
    keys: &POUND_KEYS,
    windows: &[body(17.0, 20.0, 6, 14)],
    damage: 1.1,
    poise: 50.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 3.2),
    quake: 2.4,
    toss: 0.5,
    shove: 0.6,
    drawn: false,
    ..BASE
};

// Wolf: a quick bite, and a leaping bite from a few blocks.
static WBITE_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (14.0, STILL)];
static WLEAP_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (22.0, STILL)];
pub static WOLF_BITE: Move = Move {
    id: MoveId::WolfBite,
    keys: &WBITE_KEYS,
    windows: &[body(7.0, 10.0, 4, 10)],
    damage: 1.0,
    poise: 10.0,
    fast: true,
    kind: StrikeKind::Cut,
    range: (0.0, 1.8),
    lunge: 0.35,
    drawn: false,
    ..BASE
};
pub static WOLF_LEAP: Move = Move {
    id: MoveId::WolfLeap,
    keys: &WLEAP_KEYS,
    windows: &[body(10.0, 16.0, 5, 10)],
    damage: 1.2,
    poise: 16.0,
    kind: StrikeKind::Cut,
    range: (2.2, 5.0),
    lunge: 0.9,
    leap: 0.36,
    drawn: false,
    ..BASE
};

// Polar bear: a claw swipe, and the maul: it rears up, then crashes down, shaking the ground.
static BSWIPE_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (24.0, STILL)];
static MAUL_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (34.0, STILL)];
pub static BEAR_SWIPE: Move = Move {
    id: MoveId::BearSwipe,
    keys: &BSWIPE_KEYS,
    windows: &[body(12.0, 15.0, 11, 15)],
    damage: 1.0,
    poise: 28.0,
    kind: StrikeKind::Cut,
    range: (0.0, 2.4),
    lunge: 0.3,
    drawn: false,
    ..BASE
};
pub static BEAR_MAUL: Move = Move {
    id: MoveId::BearMaul,
    keys: &MAUL_KEYS,
    windows: &[body(19.0, 22.0, 8, 16)],
    damage: 1.3,
    poise: 42.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 2.8),
    lunge: 0.2,
    quake: 1.5,
    drawn: false,
    ..BASE
};

// Panda: an angry one's heavy swat.
static SWAT_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (24.0, STILL)];
pub static PANDA_SWAT: Move = Move {
    id: MoveId::PandaSwat,
    keys: &SWAT_KEYS,
    windows: &[body(12.0, 15.0, 7, 14)],
    damage: 1.0,
    poise: 26.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 2.2),
    lunge: 0.25,
    shove: 0.6,
    drawn: false,
    ..BASE
};

// Bee: it hangs and lines up, then darts down its locked line (the vex's dash). One sting.
static STING_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (20.0, STILL)];
pub static BEE_STING: Move = Move {
    id: MoveId::BeeSting,
    keys: &STING_KEYS,
    damage: 1.0,
    poise: 4.0,
    kind: StrikeKind::Stab,
    range: (0.6, 5.0),
    stand: true,
    dash: Some((10.0, 17.0)),
    drawn: false,
    ..BASE
};

// Evoker and illusioner: up close, a telegraphed push that throws you back out of reach.
static REPEL_KEYS: [(f32, Pose); 2] = [(0.0, STILL), (20.0, STILL)];
pub static REPEL: Move = Move {
    id: MoveId::Repel,
    keys: &REPEL_KEYS,
    windows: &[body(10.0, 13.0, 12, 11)],
    damage: 0.5,
    poise: 12.0,
    kind: StrikeKind::Blunt,
    range: (0.0, 2.2),
    shove: 1.3,
    toss: 0.35,
    drawn: false,
    ..BASE
};

pub fn get(id: MoveId) -> Option<&'static Move> {
    Some(match id {
        MoveId::SpiderBite => &SPIDER_BITE,
        MoveId::SpiderPounce => &SPIDER_POUNCE,
        MoveId::CreeperLunge => &CREEPER_LUNGE,
        MoveId::SlimeCrush => &SLIME_CRUSH,
        MoveId::MagmaCrush => &MAGMA_CRUSH,
        MoveId::Nip => &NIP,
        MoveId::EnderSwipe => &ENDER_SWIPE,
        MoveId::EnderBlink => &ENDER_BLINK,
        MoveId::TuskToss => &TUSK_TOSS,
        MoveId::TuskCharge => &TUSK_CHARGE,
        MoveId::RavagerBite => &RAVAGER_BITE,
        MoveId::RavagerRam => &RAVAGER_RAM,
        MoveId::PhantomSwoop => &PHANTOM_SWOOP,
        MoveId::WardenSwipe => &WARDEN_SWIPE,
        MoveId::WardenSlam => &WARDEN_SLAM,
        MoveId::CreakingSwing => &CREAKING_SWING,
        MoveId::GolemSmash => &GOLEM_SMASH,
        MoveId::GolemPound => &GOLEM_POUND,
        MoveId::WolfBite => &WOLF_BITE,
        MoveId::WolfLeap => &WOLF_LEAP,
        MoveId::BearSwipe => &BEAR_SWIPE,
        MoveId::BearMaul => &BEAR_MAUL,
        MoveId::PandaSwat => &PANDA_SWAT,
        MoveId::BeeSting => &BEE_STING,
        MoveId::Repel => &REPEL,
        _ => return None,
    })
}

/// A special's cooldown once it is done (ticks), or None for an ordinary move.
pub fn special_cooldown(id: MoveId) -> Option<i64> {
    match id {
        MoveId::SpiderPounce => Some(70),
        MoveId::CreeperLunge => Some(100),
        MoveId::EnderBlink => Some(90),
        MoveId::TuskCharge => Some(90),
        MoveId::RavagerRam => Some(110),
        MoveId::WardenSlam => Some(80),
        MoveId::GolemPound => Some(100),
        MoveId::WolfLeap => Some(60),
        MoveId::BearMaul => Some(90),
        // A bee that missed tries again; one that stung is spent (`server`).
        MoveId::BeeSting => Some(60),
        MoveId::Repel => Some(60),
        _ => None,
    }
}

/// How far it looks for a move (horizontally, feet to feet).
pub fn decide_range(f: Family) -> f64 {
    let far = |m: &Move| m.range.1;
    match f {
        Family::Spider | Family::CaveSpider => far(&SPIDER_POUNCE),
        Family::Creeper => far(&CREEPER_LUNGE),
        Family::Slime => far(&SLIME_CRUSH),
        Family::MagmaCube => far(&MAGMA_CRUSH),
        Family::Silverfish | Family::Endermite => far(&NIP),
        Family::Enderman => far(&ENDER_BLINK),
        Family::Hoglin | Family::Zoglin => far(&TUSK_CHARGE),
        Family::Ravager => far(&RAVAGER_RAM),
        Family::Phantom => far(&PHANTOM_SWOOP),
        Family::Warden => far(&WARDEN_SLAM),
        Family::Creaking => far(&CREAKING_SWING),
        Family::IronGolem => far(&GOLEM_POUND),
        Family::Wolf => far(&WOLF_LEAP),
        Family::PolarBear => far(&BEAR_MAUL),
        Family::Panda => far(&PANDA_SWAT),
        Family::Bee => far(&BEE_STING),
        Family::Evoker | Family::Illusioner => far(&REPEL),
        _ => 0.0,
    }
}

/// What a beast picks at `dist` (already shrunk by its reach): `roll` 0..1, `special_ready`
/// whether its special is off cooldown. A target lying down is left alone (a slime still drops
/// on it).
pub fn choose(f: Family, dist: f64, roll: f32, special_ready: bool, target_down: bool) -> Option<MoveId> {
    let in_range = |m: &Move| dist >= m.range.0 && dist <= m.range.1;
    let pick = |special: &Move, plain: &Move, odds: f32| -> Option<MoveId> {
        if special_ready && in_range(special) && roll < odds {
            Some(special.id)
        } else {
            in_range(plain).then_some(plain.id)
        }
    };
    if target_down && !matches!(f, Family::Slime | Family::MagmaCube) {
        return None;
    }
    match f {
        Family::Spider | Family::CaveSpider => pick(&SPIDER_POUNCE, &SPIDER_BITE, 0.7),
        Family::Creeper => (special_ready && in_range(&CREEPER_LUNGE)).then_some(MoveId::CreeperLunge),
        Family::Slime => in_range(&SLIME_CRUSH).then_some(MoveId::SlimeCrush),
        Family::MagmaCube => in_range(&MAGMA_CRUSH).then_some(MoveId::MagmaCrush),
        Family::Silverfish | Family::Endermite => in_range(&NIP).then_some(MoveId::Nip),
        Family::Enderman => pick(&ENDER_BLINK, &ENDER_SWIPE, 0.6),
        Family::Hoglin | Family::Zoglin => pick(&TUSK_CHARGE, &TUSK_TOSS, 0.6),
        Family::Ravager => pick(&RAVAGER_RAM, &RAVAGER_BITE, 0.6),
        Family::Phantom => in_range(&PHANTOM_SWOOP).then_some(MoveId::PhantomSwoop),
        Family::Warden => {
            if special_ready && in_range(&WARDEN_SLAM) && roll < 0.4 {
                Some(MoveId::WardenSlam)
            } else {
                in_range(&WARDEN_SWIPE).then_some(MoveId::WardenSwipe)
            }
        }
        Family::Creaking => in_range(&CREAKING_SWING).then_some(MoveId::CreakingSwing),
        Family::IronGolem => pick(&GOLEM_POUND, &GOLEM_SMASH, 0.35),
        Family::Wolf => pick(&WOLF_LEAP, &WOLF_BITE, 0.7),
        Family::PolarBear => pick(&BEAR_MAUL, &BEAR_SWIPE, 0.4),
        Family::Panda => in_range(&PANDA_SWAT).then_some(MoveId::PandaSwat),
        Family::Bee => (special_ready && in_range(&BEE_STING)).then_some(MoveId::BeeSting),
        // Its spells stay vanilla's; up close it pushes you off first.
        Family::Evoker | Family::Illusioner => (special_ready && in_range(&REPEL)).then_some(MoveId::Repel),
        _ => None,
    }
}

/// Where a blink strike reappears: `behind` blocks past its target, from where it stood,
/// turned a little to one side (`side` -1 or 1).
pub fn blink_point(from: [f64; 3], target: [f64; 3], side: f64) -> [f64; 3] {
    let dx = target[0] - from[0];
    let dz = target[2] - from[2];
    let d = (dx * dx + dz * dz).sqrt().max(0.01);
    let (fx, fz) = (dx / d, dz / d);
    // Behind and a little to one side.
    let a = 0.6 * side;
    let (rx, rz) = (fx * a.cos() - fz * a.sin(), fx * a.sin() + fz * a.cos());
    [target[0] + rx * 1.6, target[1], target[2] + rz * 1.6]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_beast_kind_is_a_family_and_its_moves_map_to_themselves() {
        for k in KINDS {
            assert!(Family::of(k).is_some(), "{k}");
        }
        for id in 70u8..=94 {
            let m = MoveId::from_u8(id).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(super::super::moves::get(m).id, m);
        }
    }

    #[test]
    fn beasts_pick_their_moves_by_distance() {
        assert_eq!(choose(Family::Spider, 1.0, 0.9, true, false), Some(MoveId::SpiderBite));
        assert_eq!(choose(Family::Spider, 4.0, 0.2, true, false), Some(MoveId::SpiderPounce));
        assert_eq!(choose(Family::Spider, 4.0, 0.2, false, false), None);
        assert_eq!(choose(Family::Creeper, 3.0, 0.5, true, false), Some(MoveId::CreeperLunge));
        assert_eq!(choose(Family::Creeper, 1.0, 0.5, true, false), None);
        assert_eq!(choose(Family::Enderman, 6.0, 0.1, true, false), Some(MoveId::EnderBlink));
        assert_eq!(choose(Family::Ravager, 5.0, 0.1, true, false), Some(MoveId::RavagerRam));
        assert_eq!(choose(Family::Slime, 1.0, 0.1, false, true), Some(MoveId::SlimeCrush));
        assert_eq!(choose(Family::IronGolem, 1.5, 0.9, true, false), Some(MoveId::GolemSmash));
        assert_eq!(choose(Family::IronGolem, 3.0, 0.1, true, false), Some(MoveId::GolemPound));
        assert_eq!(choose(Family::Wolf, 3.0, 0.1, true, false), Some(MoveId::WolfLeap));
        assert_eq!(choose(Family::Bee, 2.0, 0.5, false, false), None);
        assert_eq!(choose(Family::Evoker, 1.0, 0.5, true, false), Some(MoveId::Repel));
        assert_eq!(choose(Family::Evoker, 4.0, 0.5, true, false), None);
    }

    #[test]
    fn every_body_strike_reaches_a_player_at_its_near_range() {
        use crate::combat::anim::{self, Frame};
        let mut misses = Vec::new();
        for id in 70u8..=94 {
            let m = super::super::moves::get(MoveId::from_u8(id).unwrap());
            if !m.windows.iter().any(|w| matches!(w.side, Side::Body { .. })) {
                continue;
            }
            // Where it starts the move from, less what its lunge carries it (about 2x the push).
            let d = (m.range.0 + 0.6 - m.lunge * 2.0).max(0.7);
            let frame = Frame { feet: [0.0; 3], yaw_deg: 0.0, scale: 1.0, drop: 0.0, aim: 0.0, hips: false };
            let c = crate::math::scale(frame.forward(), d);
            let bbox = [[c[0] - 0.3, 0.0, c[2] - 0.3], [c[0] + 0.3, 1.8, c[2] + 0.3]];
            let hit = m.windows.iter().any(|w| anim::first_contact(&anim::sweep(m, w, w.from, w.to, &frame, anim::Reach::new(0.0, false)), bbox, 0.1).is_some());
            if !hit {
                misses.push(format!("{:?} misses at {d:.2}", m.id));
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
    }

    #[test]
    fn a_blink_lands_behind_its_target() {
        let p = blink_point([0.0, 64.0, 0.0], [0.0, 64.0, 5.0], 1.0);
        assert!(p[2] > 5.9, "{p:?}");
    }
}
