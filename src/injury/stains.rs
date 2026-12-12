//! Blood on a player's skin and clothes (`StainService`; JAVA_VISUALS_SPEC 7.1): their own cuts
//! splash it, bleeding wounds trickle runs down, hitting something that bleeds smears their
//! fists or spatters their arms, and water, rain and time wash it off. The server keeps it in the
//! body; every client paints it into the player's injury overlay (`paint.rs`).

use super::body::{Body, MarkKind, RED_BLOOD, Region, Splat, SplatKind};
use super::site::{Face, Site};

/// Whatever chance and spread rolls a rule needs.
pub trait Roll {
    /// 0..1.
    fn f(&mut self) -> f64;
    fn below(&mut self, n: i32) -> i32 {
        (self.f() * f64::from(n.max(1))).floor() as i32
    }
    fn seed(&mut self) -> i32 {
        (self.f() * 2_147_483_647.0) as i32
    }
}

impl Roll for crate::math::Rng {
    fn f(&mut self) -> f64 {
        crate::math::Rng::f(self)
    }
}

/// A player's own sharp cut: blood splashes from it, often with a run (`StainService.java:49-66`).
pub fn own_cut(body: &mut Body, region: Region, site: Site, damage: f32, rng: &mut impl Roll, now: i64) {
    if body.missing(region) {
        return;
    }
    body.stains.add(region, 4);
    let size = (70.0 + damage * 14.0).clamp(70.0, 255.0) as i32;
    body.stains.splat(Splat { region, site, kind: SplatKind::Splash, size: size as u8, seed: rng.seed(), rgb: RED_BLOOD, born: now, foreign: false });
    if rng.f() < 0.6 {
        let run = (size - 30 + rng.below(60)).clamp(1, 255);
        body.stains.splat(Splat { region, site, kind: SplatKind::Run, size: run as u8, seed: rng.seed(), rgb: RED_BLOOD, born: now, foreign: false });
    }
}

/// The part blood runs down into.
fn below(r: Region) -> Option<Region> {
    match r {
        Region::Head => Some(Region::Torso),
        Region::LeftUpperArm => Some(Region::LeftForearm),
        Region::RightUpperArm => Some(Region::RightForearm),
        Region::LeftThigh => Some(Region::LeftShin),
        Region::RightThigh => Some(Region::RightShin),
        _ => None,
    }
}

/// One second of bleeding: every bleeding part gets bloodier, so does the part below it, and
/// now and then a fresh run trickles from the wound (`StainService.java:216-262`).
pub fn bleeding_second(body: &mut Body, rng: &mut impl Roll, now: i64) -> bool {
    let mut changed = false;
    for r in super::body::REGIONS {
        if body.missing(r) {
            continue;
        }
        let w = &body.r(r).wound;
        let rate = w.bleed_rate();
        if rate <= 0.0 {
            continue;
        }
        let at = w
            .marks
            .iter()
            .find(|m| m.bleeding && m.kind != MarkKind::Bruise)
            .map(|m| m.site)
            .unwrap_or_else(|| Site::exposed(Face::Front, w.visual_seed));
        body.stains.add(r, 2);
        if let Some(b) = below(r).filter(|&b| !body.missing(b)) {
            body.stains.add(b, 1);
        }
        changed = true;
        let recent_runs = body
            .stains
            .splats
            .iter()
            .filter(|s| s.region == r && s.kind == SplatKind::Run && now - s.born < 1200)
            .count();
        let chance = (0.18 + rate * 0.25).clamp(0.18, 0.7);
        if recent_runs >= 4 || rng.f() >= f64::from(chance) {
            continue;
        }
        let at = if at.face.is_side() { at } else { Site { face: Face::Front, u: at.u, v: 40 } };
        let u = (i32::from(at.u) + rng.below(61) - 30).clamp(10, 245);
        let v = (i32::from(at.v) + 10 + rng.below(20)).clamp(0, 250);
        let size = (80.0 + rate * 60.0 + rng.below(60) as f32).clamp(60.0, 255.0);
        body.stains.splat(Splat {
            region: r,
            site: Site { face: at.face, u: u as u8, v: v as u8 },
            kind: SplatKind::Run,
            size: size as u8,
            seed: rng.seed(),
            rgb: RED_BLOOD,
            born: now,
            foreign: false,
        });
    }
    changed
}

/// One second of washing: water scrubs fast, rain slowly, and dried blood flakes off over half
/// a minute per step (a full coat takes 7.5 minutes) (`StainService.java:228-266`).
pub fn wash_second(body: &mut Body, in_water: bool, in_rain: bool, second: u64) -> bool {
    let amount = if in_water {
        4
    } else if in_rain || second % 30 == 0 {
        1
    } else {
        0
    };
    amount > 0 && body.stains.fade(amount)
}

/// What a player hit a bleeding target with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Striker {
    /// Bare fists: the leading (main) hand and the other.
    Fists,
    /// A weapon in the main hand.
    Weapon,
}

/// A patch on `region`'s `face`, somewhere across it and in the band `v0..v1` down it.
fn patch(body: &mut Body, rng: &mut impl Roll, region: Region, face: Face, v: (i32, i32), kind: SplatKind, force: f32, rgb: u32, now: i64) {
    let u = 25 + rng.below(206);
    let v = v.0 + rng.below((v.1 - v.0).max(1));
    let size = (55.0 + force * 12.0 + rng.below(50) as f32).clamp(40.0, 255.0);
    body.stains.splat(Splat {
        region,
        site: Site { face, u: u.clamp(0, 255) as u8, v: v.clamp(0, 255) as u8 },
        kind,
        size: size as u8,
        seed: rng.seed(),
        rgb,
        born: now,
        // Only hitting something that bleeds makes patches: its blood.
        foreign: true,
    });
}

/// The attacker's blood-spattered hands and arms after hitting something that bleeds
/// (`StainService.java:116-195`). Main hand = right arm.
pub fn struck_bleeder(body: &mut Body, striker: Striker, force: f32, rgb: u32, rng: &mut impl Roll, now: i64) {
    let side = |rng: &mut dyn FnMut() -> f64| if rng() < 0.5 { Face::NegX } else { Face::PosX };
    match striker {
        Striker::Fists => {
            for (r, amount) in [(Region::RightForearm, 3), (Region::LeftForearm, 2)] {
                if body.missing(r) {
                    continue;
                }
                body.stains.add(r, amount);
                patch(body, rng, r, Face::Front, (195, 250), SplatKind::Smear, force, rgb, now);
                if rng.f() < 0.6 {
                    let face = if rng.f() < 0.5 { Face::Front } else { side(&mut || rng.f()) };
                    patch(body, rng, r, face, (80, 220), SplatKind::Spray, force, rgb, now);
                }
                if rng.f() < 0.3 {
                    patch(body, rng, r, Face::Bottom, (40, 215), SplatKind::Splash, force, rgb, now);
                }
            }
        }
        Striker::Weapon => {
            let r = Region::RightForearm;
            if !body.missing(r) && rng.f() < 0.35 {
                body.stains.add(r, 1);
                patch(body, rng, r, Face::Front, (60, 240), SplatKind::Spray, force, rgb, now);
            }
            if force >= 6.0 && rng.f() < 0.25 {
                body.stains.add(Region::Torso, 1);
                patch(body, rng, Region::Torso, Face::Front, (10, 150), SplatKind::Spray, force, rgb, now);
            }
        }
    }
}

/// The blood colour of a struck creature, or None for one that doesn't bleed.
pub fn blood_of(kind: &str) -> Option<u32> {
    let id = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match id {
        "skeleton" | "stray" | "wither_skeleton" | "bogged" | "skeleton_horse" | "wither" | "iron_golem" | "snow_golem"
        | "shulker" | "blaze" | "vex" | "allay" | "armor_stand" | "breeze" | "creaking" | "mannequin" | "copper_golem" => None,
        "slime" => Some(0x5F_A84A),
        "magma_cube" => Some(0xC2_5A12),
        "enderman" | "endermite" | "ender_dragon" => Some(0x5A_1F7A),
        "creeper" => Some(0x3E_7A2E),
        "spider" | "cave_spider" | "silverfish" | "bee" => Some(0x6E_7A2A),
        "squid" | "glow_squid" => Some(0x1E_2A4A),
        _ => Some(RED_BLOOD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(f64);
    impl Roll for Fixed {
        fn f(&mut self) -> f64 {
            self.0
        }
    }

    #[test]
    fn a_cut_splashes_and_water_washes_it_off() {
        let mut b = Body::fresh(1);
        own_cut(&mut b, Region::LeftThigh, Site::default(), 4.0, &mut Fixed(0.1), 100);
        assert_eq!(b.stains.levels[Region::LeftThigh.idx()], 4);
        assert_eq!(b.stains.splats.len(), 2);
        assert!(wash_second(&mut b, true, false, 1));
        assert_eq!(b.stains.levels[Region::LeftThigh.idx()], 0);
        assert!(b.stains.splats.is_empty());
    }

    #[test]
    fn fists_get_bloody() {
        let mut b = Body::fresh(1);
        struck_bleeder(&mut b, Striker::Fists, 5.0, RED_BLOOD, &mut Fixed(0.2), 0);
        assert_eq!(b.stains.levels[Region::RightForearm.idx()], 3);
        assert_eq!(b.stains.levels[Region::LeftForearm.idx()], 2);
        assert!(b.stains.splats.iter().any(|s| s.kind == SplatKind::Smear));
    }
}
