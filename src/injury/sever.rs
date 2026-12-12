//! Which limbs one hit takes off, and whether it takes the head (`SeverPolicy`,
//! `BeheadingPolicy`, the sever part of `InjuryService.damage`). Pure rules: the caller rolls
//! with its own random source. See docs/JAVA_PHASE2_SPEC.md sections 2 and 3.

use super::body::{Body, Impact, REGIONS, Region};
use crate::math::Rng;

/// A sharp (or heated) cut: the limb must be left at <= 20% and the blow must carry at least
/// 30% (15% heated) of what the limb had left. Returns the chance, or None when ineligible.
pub fn cut_chance(cap: f32, prior: f32, tissue: f32, impact: f32, heated: bool) -> Option<f32> {
    let before = cap * prior;
    let critical = 0.20 * cap;
    if before - tissue > critical {
        return None;
    }
    let reference = critical.max(before).max(1.0);
    let fraction = impact / reference;
    if fraction < if heated { 0.15 } else { 0.30 } {
        return None;
    }
    Some((0.15 + 0.55 * fraction).min(0.90))
}

/// A blunt crush-off: this blow must finish the limb, with force of a whole limb's capacity
/// (half that when the limb was already at 0).
pub fn crush_chance(cap: f32, prior: f32, tissue: f32, force: f32) -> Option<f32> {
    if cap * prior - tissue > 1e-6 {
        return None;
    }
    let fraction = force / cap;
    let threshold = if prior <= 1e-6 { 0.5 } else { 1.0 };
    if fraction < threshold {
        return None;
    }
    Some((0.15 + 0.45 * (fraction - threshold) / threshold).min(0.60))
}

/// The chance this blow takes the head off (1.0 = certain).
pub fn behead_chance(head_cap: f32, prior: f32, tissue: f32, force: f32, impact: Impact) -> Option<f32> {
    if prior <= 0.0 || tissue <= 0.0 {
        return None;
    }
    let fraction = force / head_cap;
    let remaining = (prior - tissue / head_cap).max(0.0);
    match impact {
        Impact::Sharp if fraction >= 0.30 && remaining <= 0.20 => Some((0.15 + 0.55 * fraction).min(0.90)),
        Impact::Blunt if force > 20.0 && remaining <= 0.05 => Some(1.0),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct Plan {
    /// Assembly roots to cut, first the primary. `bool` = crushed (blunt) rather than cut.
    pub cuts: Vec<(Region, bool)>,
}

/// Decide the cuts for one routed hit. `tissue` is the damage each region takes, `force` the
/// blow's force on each attached limb. A fall can take each leg section on its own roll.
pub fn plan(
    body: &Body,
    max_hp: f32,
    tissue: &[f32; 10],
    force: &[f32; 10],
    impact: Impact,
    struck: Option<Region>,
    fall: bool,
    rng: &mut Rng,
) -> Plan {
    let mut out = Plan::default();
    let chance = |r: Region| -> Option<f32> {
        let cap = r.capacity(max_hp);
        let prior = body.integrity(r);
        match impact {
            Impact::Sharp => cut_chance(cap, prior, tissue[r.idx()], force[r.idx()], false),
            Impact::CuttingHeat if struck == Some(r) => cut_chance(cap, prior, tissue[r.idx()], force[r.idx()], true),
            Impact::Blunt => crush_chance(cap, prior, tissue[r.idx()], force[r.idx()]),
            _ => None,
        }
    };
    // One region per ordinary hit: the strongest blow that passes its roll.
    let mut strongest = 0.0f32;
    let mut primary = None;
    for r in REGIONS {
        if !r.is_limb() || body.missing(r) || force[r.idx()] <= strongest {
            continue;
        }
        if let Some(p) = chance(r) {
            if (rng.f() as f32) < p {
                strongest = force[r.idx()];
                primary = Some(r);
            }
        }
    }
    let crushed = impact == Impact::Blunt;
    let mut set: Vec<Region> = primary.into_iter().collect();
    if fall && crushed {
        for r in [Region::LeftThigh, Region::RightThigh, Region::LeftShin, Region::RightShin] {
            if set.contains(&r) || body.missing(r) || force[r.idx()] <= 0.0 {
                continue;
            }
            if chance(r).is_some_and(|p| (rng.f() as f32) < p) {
                set.push(r);
            }
        }
        // An upper section takes the lower one with it.
        let taken = set.clone();
        set.retain(|&r| r.upstream().is_none_or(|u| !taken.contains(&u)));
        set.sort_by_key(|r| u8::from(r.upstream().is_some()));
    }
    out.cuts = set.into_iter().map(|r| (r, crushed)).collect();
    out
}

/// Crushed sections soak the force that took them: the arms, then the head, then the torso
/// take that much less (`soakAbove`). The legs keep theirs.
pub fn soak(tissue: &mut [f32; 10], body: &Body, max_hp: f32, cuts: &[(Region, bool)]) {
    let mut soak: f32 = cuts
        .iter()
        .map(|&(r, _)| {
            r.capacity(max_hp)
                + r.downstream().filter(|d| !body.missing(*d)).map_or(0.0, |d| d.capacity(max_hp))
        })
        .sum();
    let arms = [Region::LeftUpperArm, Region::LeftForearm, Region::RightUpperArm, Region::RightForearm];
    let arm_total: f32 = arms.iter().map(|r| tissue[r.idx()]).sum();
    if arm_total > 0.0 && soak > 0.0 {
        let taken = soak.min(arm_total);
        for r in arms {
            tissue[r.idx()] -= taken * tissue[r.idx()] / arm_total;
        }
        soak -= taken;
    }
    for r in [Region::Head, Region::Torso] {
        let taken = soak.min(tissue[r.idx()]);
        tissue[r.idx()] -= taken;
        soak -= taken;
    }
    for t in tissue.iter_mut() {
        if *t <= 1e-9 {
            *t = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_examples() {
        // Healthy forearm (cap 10) hit for 8: left 2 <= 2, chance 0.59.
        assert!((cut_chance(10.0, 1.0, 8.0, 8.0, false).unwrap() - 0.59).abs() < 1e-4);
        assert!(cut_chance(10.0, 1.0, 7.0, 7.0, false).is_none());
        // Healthy thigh cap 16: force 16 -> 0.15, 24 -> 0.375, 32 -> 0.60.
        assert!((crush_chance(16.0, 1.0, 16.0, 16.0).unwrap() - 0.15).abs() < 1e-4);
        assert!((crush_chance(16.0, 1.0, 16.0, 24.0).unwrap() - 0.375).abs() < 1e-4);
        assert!((crush_chance(16.0, 1.0, 16.0, 40.0).unwrap() - 0.60).abs() < 1e-4);
    }
}
