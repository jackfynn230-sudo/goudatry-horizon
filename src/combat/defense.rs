//! Block and parry: what a guarding body does with a hit.

/// Parry window for ordinary attacks: the guard went up at most this many ticks before the hit.
pub const PARRY_TICKS: i64 = 6;
/// Parry window for fast attacks.
pub const PARRY_TICKS_FAST: i64 = 4;
/// What a shield lets through.
pub const SHIELD_THROUGH: f32 = 0.05;
/// What a weapon guard lets through.
pub const WEAPON_THROUGH: f32 = 0.4;
/// A broken guard lets this much of the hit through.
pub const BROKEN_THROUGH: f32 = 0.6;
/// Cos of the half-angle in front of the guard that it covers (about 70 degrees each side).
pub const FRONT_COS: f64 = 0.34;

/// A player's guard, as the server knows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Guard {
    /// Game time the guard went up; None when down.
    pub since: Option<i64>,
    /// Guarding with a shield (else a weapon).
    pub shield: bool,
}

/// What the hit does to the guard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Defense {
    /// Not guarded: the whole hit lands.
    Open,
    /// Deflected: nothing lands, and the attacker is broken.
    Parry,
    /// Blocked: `through` of the hit lands, and the guard costs stamina.
    Block { through: f32, shield: bool },
}

/// What a guard makes of a hit from `to_attacker` (horizontal, from the victim towards the
/// attacker) when the victim faces `facing` (horizontal).
pub fn decide(guard: Guard, now: i64, facing: [f64; 2], to_attacker: [f64; 2], fast: bool, unblockable: bool, parryable: bool) -> Defense {
    let Some(since) = guard.since else { return Defense::Open };
    if unblockable || !in_front(facing, to_attacker) {
        return Defense::Open;
    }
    let window = if fast { PARRY_TICKS_FAST } else { PARRY_TICKS };
    if parryable && now - since <= window && now >= since {
        return Defense::Parry;
    }
    Defense::Block { through: if guard.shield { SHIELD_THROUGH } else { WEAPON_THROUGH }, shield: guard.shield }
}

pub fn in_front(facing: [f64; 2], to_attacker: [f64; 2]) -> bool {
    let n = |v: [f64; 2]| {
        let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
        if l < 1e-6 { None } else { Some([v[0] / l, v[1] / l]) }
    };
    match (n(facing), n(to_attacker)) {
        (Some(f), Some(t)) => f[0] * t[0] + f[1] * t[1] >= FRONT_COS,
        // An attacker standing inside the victim counts as in front.
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AHEAD: [f64; 2] = [0.0, 1.0];

    #[test]
    fn a_late_guard_blocks_and_an_early_one_parries() {
        let g = Guard { since: Some(100), shield: false };
        assert_eq!(decide(g, 104, AHEAD, AHEAD, false, false, true), Defense::Parry);
        assert_eq!(decide(g, 104, AHEAD, AHEAD, true, false, true), Defense::Parry);
        assert_eq!(decide(g, 105, AHEAD, AHEAD, true, false, true), Defense::Block { through: WEAPON_THROUGH, shield: false });
        assert_eq!(decide(g, 120, AHEAD, AHEAD, false, false, true), Defense::Block { through: WEAPON_THROUGH, shield: false });
    }

    #[test]
    fn unblockable_and_behind_land() {
        let g = Guard { since: Some(100), shield: true };
        assert_eq!(decide(g, 101, AHEAD, AHEAD, false, true, true), Defense::Open);
        assert_eq!(decide(g, 101, AHEAD, [0.0, -1.0], false, false, true), Defense::Open);
        assert_eq!(decide(Guard::default(), 101, AHEAD, AHEAD, false, false, true), Defense::Open);
    }

    #[test]
    fn projectiles_are_blocked_never_parried() {
        let g = Guard { since: Some(100), shield: true };
        assert_eq!(decide(g, 101, AHEAD, AHEAD, false, false, false), Defense::Block { through: SHIELD_THROUGH, shield: true });
    }
}
