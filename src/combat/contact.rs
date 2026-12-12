//! Strike contacts: where a weapon or limb actually met a body, which way it was going, what kind
//! of blow it was and how hard. The combat system records one just before it hurts a body; the
//! injury system takes it in `on_damage_pre` in place of its own estimate, so the wound lands
//! where the blow passed.
//!
//! Mobs without a moveset yet get a strike profile instead (`profile`): where their swing tends
//! to land on a target and from which side.

use crate::math::V3;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeKind {
    Cut,
    Stab,
    Blunt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikeContact {
    /// The point on (or at) the body the blow met, in world blocks.
    pub point: V3,
    /// The blow's direction of travel (unit).
    pub dir: V3,
    pub kind: StrikeKind,
    /// The blow's damage before armour.
    pub force: f32,
}

fn pending() -> MutexGuard<'static, HashMap<u32, StrikeContact>> {
    static P: OnceLock<Mutex<HashMap<u32, StrikeContact>>> = OnceLock::new();
    P.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Record the contact for the hit about to land on `victim`.
pub fn set(victim: u32, c: StrikeContact) {
    pending().insert(victim, c);
}

/// The contact of the hit now landing on `victim`, if the combat system made one.
pub fn take(victim: u32) -> Option<StrikeContact> {
    pending().remove(&victim)
}

/// Drop a contact whose hit never reached the damage hooks (cancelled, invulnerable).
pub fn clear(victim: u32) {
    pending().remove(&victim);
}

/// A mob's typical strike, before it has a moveset: the height on the target it lands at (0 feet
/// to 1 head), how much it comes from the attacker's right (+1) or left (-1), how much it comes
/// down from above (+1) or up from below (-1), and its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub height: f64,
    pub side: f64,
    pub down: f64,
    pub kind: StrikeKind,
}

/// The strike profile for a mob type; None keeps the old estimate (aim at the attacker's height).
pub fn profile(kind: &str) -> Option<Profile> {
    let p = |height, side, down, kind| Some(Profile { height, side, down, kind });
    use StrikeKind::*;
    match kind {
        // Leg and lower-body biters.
        "minecraft:spider" => p(0.38, 0.2, -0.2, Stab),
        "minecraft:cave_spider" => p(0.25, 0.1, -0.3, Stab),
        "minecraft:silverfish" | "minecraft:endermite" => p(0.08, 0.0, -0.4, Stab),
        "minecraft:wolf" | "minecraft:fox" | "minecraft:polar_bear" => p(0.45, 0.1, 0.0, Stab),
        "minecraft:slime" | "minecraft:magma_cube" => p(0.3, 0.0, 0.2, Blunt),
        "minecraft:bee" => p(0.6, 0.0, 0.1, Stab),
        // Tusks and head-butts come up from below.
        "minecraft:hoglin" | "minecraft:zoglin" => p(0.35, 0.3, -0.7, Blunt),
        "minecraft:ravager" => p(0.5, 0.0, -0.2, Blunt),
        "minecraft:goat" => p(0.45, 0.0, 0.0, Blunt),
        "minecraft:iron_golem" => p(0.55, 0.2, -0.6, Blunt),
        // Swords and axes swung from the right, high.
        "minecraft:skeleton" | "minecraft:stray" | "minecraft:bogged" | "minecraft:wither_skeleton" => p(0.72, 0.8, 0.3, Cut),
        "minecraft:piglin" | "minecraft:zombified_piglin" => p(0.68, 0.8, 0.3, Cut),
        "minecraft:piglin_brute" | "minecraft:vindicator" => p(0.8, 0.4, 0.8, Cut),
        // Tall swingers hit high.
        "minecraft:enderman" => p(0.8, 0.6, 0.4, Blunt),
        "minecraft:warden" => p(0.65, 0.7, 0.3, Blunt),
        "minecraft:creaking" => p(0.75, 0.6, 0.5, Blunt),
        "minecraft:vex" => p(0.75, 0.5, 0.4, Cut),
        // The zombie family has movesets; a leaked vanilla hit is cancelled, but if one lands
        // (another mod, a missed case) it swipes from the right, chest high.
        "minecraft:zombie" | "minecraft:husk" | "minecraft:drowned" | "minecraft:zombie_villager" => p(0.7, 0.7, 0.2, Blunt),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_is_taken_once() {
        let c = StrikeContact { point: [1.0, 2.0, 3.0], dir: [0.0, 0.0, 1.0], kind: StrikeKind::Cut, force: 3.0 };
        set(77, c);
        assert_eq!(take(77), Some(c));
        assert_eq!(take(77), None);
    }

    #[test]
    fn profiles_are_sane() {
        for k in ["minecraft:spider", "minecraft:skeleton", "minecraft:hoglin", "minecraft:warden"] {
            let p = profile(k).unwrap();
            assert!((0.0..=1.0).contains(&p.height));
            assert!((-1.0..=1.0).contains(&p.side) && (-1.0..=1.0).contains(&p.down));
        }
        assert!(profile("minecraft:cow").is_none());
    }
}
