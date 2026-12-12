//! How a damage type is routed and what kind of wound it makes (`InjuryDamageRules`,
//! `InjuryService.damageShares`, `InjuryTrauma.burnShares`, `InjuryWeapons`).
//!
//! Horizon's damage hooks give the damage type id, not its tags, so the vanilla tag members
//! (`is_fall`, `is_fire`, `is_explosion`, `is_projectile`) are listed here.

use super::body::{Body, Impact, MarkKind, REGIONS, Region};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profile {
    /// Everything into the torso (systemic damage and unknown sources).
    Torso,
    /// Falls and magma: both shins, overflow up the legs.
    LowerLegs,
    /// Anvils, falling blocks, flying into a wall.
    Head,
    /// Explosions, fire and lightning, over the whole body.
    Distributed,
    /// A located hit: melee and projectiles.
    Contact,
}

const SYSTEMIC: &[&str] = &[
    "minecraft:drown",
    "minecraft:starve",
    "minecraft:magic",
    "minecraft:indirect_magic",
    "minecraft:wither",
    "minecraft:in_wall",
    "minecraft:out_of_world",
    "minecraft:generic_kill",
    "minecraft:outside_border",
    "minecraft:dry_out",
    "minecraft:freeze",
    "goudatry:bleeding",
];
const FALL: &[&str] = &["minecraft:fall", "minecraft:ender_pearl", "minecraft:stalagmite", "minecraft:hot_floor"];
const HEAD: &[&str] = &["minecraft:falling_anvil", "minecraft:falling_block", "minecraft:fly_into_wall", "minecraft:falling_stalactite"];
const FIRE: &[&str] = &[
    "minecraft:in_fire",
    "minecraft:campfire",
    "minecraft:on_fire",
    "minecraft:lava",
    "minecraft:hot_floor",
    "minecraft:fireball",
    "minecraft:unattributed_fireball",
];
const EXPLOSION: &[&str] = &[
    "minecraft:explosion",
    "minecraft:player_explosion",
    "minecraft:fireworks",
    "minecraft:bad_respawn_point",
    "minecraft:wither_skull",
];
const PROJECTILE: &[&str] = &[
    "minecraft:arrow",
    "minecraft:trident",
    "minecraft:mob_projectile",
    "minecraft:thrown",
    "minecraft:wind_charge",
    "minecraft:spit",
    "minecraft:fireball",
    "minecraft:unattributed_fireball",
    "minecraft:wither_skull",
    "minecraft:fireworks",
    "minecraft:spear",
    "minecraft:thrown_spear",
];
const MELEE: &[&str] = &["minecraft:player_attack", "minecraft:mob_attack", "minecraft:mob_attack_no_aggro"];

pub fn is_fire(id: &str) -> bool {
    FIRE.contains(&id)
}
pub fn is_systemic(id: &str) -> bool {
    SYSTEMIC.contains(&id)
}
pub fn is_projectile(id: &str) -> bool {
    PROJECTILE.contains(&id)
}

/// `direct_is_living`: the hit's direct entity is a living attacker (any mob's melee, a sonic boom).
pub fn profile(id: &str, direct_is_living: bool) -> Profile {
    if is_systemic(id) {
        Profile::Torso
    } else if FALL.contains(&id) {
        Profile::LowerLegs
    } else if HEAD.contains(&id) {
        Profile::Head
    } else if EXPLOSION.contains(&id) || is_fire(id) || id == "minecraft:lightning_bolt" {
        Profile::Distributed
    } else if is_projectile(id) || direct_is_living {
        Profile::Contact
    } else {
        Profile::Torso
    }
}

/// What a held item does to flesh.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeaponKind {
    Sharp,
    Blunt,
    /// A heated blade (the `goudatry:injury/heated` tag in the Java; no Horizon items yet).
    #[allow(dead_code)]
    Heated,
    None,
}

/// `InjuryWeapons.impact`: swords, axes, tridents and spears cut; maces crush.
pub fn weapon_kind(item_id: Option<&str>) -> WeaponKind {
    let Some(id) = item_id else { return WeaponKind::None };
    let path = id.rsplit(':').next().unwrap_or(id);
    if path.ends_with("_sword") || path.ends_with("_axe") || path == "trident" || path.ends_with("spear") {
        WeaponKind::Sharp
    } else if path == "mace" || path.ends_with("_mace") {
        WeaponKind::Blunt
    } else {
        WeaponKind::None
    }
}

pub fn impact(id: &str, profile: Profile, weapon: WeaponKind) -> Impact {
    if is_systemic(id) || is_fire(id) || id == "minecraft:lightning_bolt" {
        Impact::Other
    } else if matches!(id, "minecraft:arrow" | "minecraft:trident" | "minecraft:sting") {
        Impact::Sharp
    } else if MELEE.contains(&id) {
        match weapon {
            WeaponKind::Sharp => Impact::Sharp,
            WeaponKind::Heated => Impact::CuttingHeat,
            WeaponKind::Blunt | WeaponKind::None => Impact::Blunt,
        }
    } else if EXPLOSION.contains(&id) || matches!(profile, Profile::LowerLegs | Profile::Head) {
        Impact::Blunt
    } else if id.ends_with(":spear") || id.ends_with(":thrown_spear") {
        Impact::Sharp
    } else {
        Impact::Unknown
    }
}

pub fn mark_kind(id: &str, impact: Impact) -> Option<MarkKind> {
    if is_fire(id) || matches!(impact, Impact::CuttingHeat) {
        Some(MarkKind::Burn)
    } else if EXPLOSION.contains(&id) {
        Some(MarkKind::Blast)
    } else if matches!(id, "minecraft:arrow" | "minecraft:trident" | "minecraft:sting")
        || id.ends_with(":spear")
        || id.ends_with(":thrown_spear")
    {
        Some(MarkKind::Puncture)
    } else {
        match impact {
            Impact::Sharp => Some(MarkKind::Slash),
            Impact::Blunt => Some(MarkKind::Bruise),
            _ => None,
        }
    }
}

/// How the hit's damage spreads over the body.
pub fn shares(profile: Profile, id: &str, contact: Option<Region>, body: &Body) -> Vec<(Region, f32)> {
    match profile {
        Profile::LowerLegs => vec![(Region::LeftShin, 0.5), (Region::RightShin, 0.5)],
        Profile::Head => vec![(Region::Head, 1.0)],
        Profile::Distributed if is_fire(id) => burn_shares(id, body),
        Profile::Distributed => REGIONS.iter().map(|&r| (r, 0.1)).collect(),
        Profile::Contact => vec![(contact.unwrap_or(Region::Torso), 1.0)],
        Profile::Torso => vec![(Region::Torso, 1.0)],
    }
}

/// Burns start at the torso and feet and creep over the body as burns accumulate.
fn burn_shares(id: &str, body: &Body) -> Vec<(Region, f32)> {
    let exposure: f32 = body
        .regions
        .iter()
        .flat_map(|r| r.wound.marks.iter())
        .filter(|m| m.kind == MarkKind::Burn)
        .map(|m| m.severity)
        .sum();
    use Region::*;
    if exposure < 0.36 {
        let torso = if id == "minecraft:lava" { 0.20 } else { 0.50 };
        let shin = (1.0 - torso) / 2.0;
        vec![(Torso, torso), (LeftShin, shin), (RightShin, shin)]
    } else if exposure < 0.85 {
        vec![
            (Torso, 0.26),
            (LeftShin, 0.17),
            (RightShin, 0.17),
            (LeftThigh, 0.09),
            (RightThigh, 0.09),
            (LeftForearm, 0.11),
            (RightForearm, 0.11),
        ]
    } else {
        vec![
            (Torso, 0.20),
            (Head, 0.08),
            (LeftShin, 0.15),
            (RightShin, 0.15),
            (LeftUpperArm, 0.07),
            (LeftForearm, 0.07),
            (RightUpperArm, 0.07),
            (RightForearm, 0.07),
            (LeftThigh, 0.07),
            (RightThigh, 0.07),
        ]
    }
}

/// Armour coverage of a region from the worn slots (`ArmorCoveragePolicy`), no stacking.
/// `worn` = [head, chest, legs, feet] each true when a real armour piece is on and unbroken.
pub fn coverage(region: Region, worn: [bool; 4]) -> f32 {
    let [head, chest, legs, feet] = worn;
    match region {
        Region::Head if head => 1.0,
        Region::Torso if chest => 1.0,
        Region::LeftUpperArm | Region::RightUpperArm if chest => 0.7,
        Region::LeftThigh | Region::RightThigh if legs => 1.0,
        Region::LeftShin | Region::RightShin if feet => 0.7,
        _ => 0.0,
    }
}

/// Does this worn item count as armour? (Elytra, pumpkins and mob heads give no armour.)
pub fn is_armor_item(id: &str) -> bool {
    let path = id.rsplit(':').next().unwrap_or(id);
    !(path == "elytra" || path == "carved_pumpkin" || path.ends_with("_head") || path.ends_with("_skull"))
}
