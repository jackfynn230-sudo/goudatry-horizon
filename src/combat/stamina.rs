//! Player stamina: what sprinting, rolling, guarding and attacking spend. It takes the hunger
//! bar's place on the HUD. Server-authoritative; the owner's client gets it in `SelfState`.

/// Full stamina for a healthy, rested body.
pub const MAX: f32 = 100.0;
/// A roll's cost.
pub const ROLL: f32 = 20.0;
/// A swing at something (`attack_entity`).
pub const ATTACK: f32 = 8.0;
/// Sprinting, per tick.
pub const SPRINT_PER_TICK: f32 = 0.25;
/// Regeneration per tick once the pause is over.
pub const REGEN_PER_TICK: f32 = 1.6;
/// Ticks after spending before regeneration starts.
pub const PAUSE: u32 = 15;
/// Once emptied, sprinting stays off until this much is back.
pub const RECOVER_AT: f32 = 25.0;

/// What a blocked hit costs: a shield takes it more cheaply than a weapon.
pub fn block_cost(damage: f32, shield: bool) -> f32 {
    if shield { 6.0 + damage * 1.5 } else { 10.0 + damage * 2.5 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamina {
    pub value: f32,
    /// The cap injuries and blood loss allow (`cap_for`).
    pub cap: f32,
    /// Ticks left before regeneration resumes.
    pub pause: u32,
    /// Emptied: no sprinting until `RECOVER_AT`.
    pub winded: bool,
}

impl Default for Stamina {
    fn default() -> Self {
        Stamina { value: MAX, cap: MAX, pause: 0, winded: false }
    }
}

impl Stamina {
    /// Spend `amount`, down to zero. Returns false (spending nothing) when there is none to spend.
    pub fn spend(&mut self, amount: f32) -> bool {
        if self.value <= 0.0 {
            return false;
        }
        self.value = (self.value - amount).max(0.0);
        self.pause = PAUSE;
        if self.value <= 0.0 {
            self.winded = true;
        }
        true
    }

    /// Spend for a blocked hit: whatever is left over the stamina is the guard breaking.
    /// Returns the shortfall (0 when the guard holds).
    pub fn take_block(&mut self, cost: f32) -> f32 {
        let short = (cost - self.value).max(0.0);
        self.value = (self.value - cost).max(0.0);
        self.pause = PAUSE;
        if self.value <= 0.0 {
            self.winded = true;
        }
        short
    }

    /// One tick: `rate` scales regeneration (hunger, guarding), `sprinting` drains.
    pub fn tick(&mut self, rate: f32, sprinting: bool) {
        if sprinting {
            self.value = (self.value - SPRINT_PER_TICK).max(0.0);
            self.pause = self.pause.max(4);
            if self.value <= 0.0 {
                self.winded = true;
            }
        } else if self.pause > 0 {
            self.pause -= 1;
        } else {
            self.value = (self.value + REGEN_PER_TICK * rate).min(self.cap);
        }
        if self.value > self.cap {
            self.value = self.cap;
        }
        if self.winded && self.value >= RECOVER_AT.min(self.cap) {
            self.winded = false;
        }
    }
}

/// How fast stamina comes back at this food level: half when hungry, a quarter when starving.
pub fn hunger_rate(food: i32) -> f32 {
    if food <= 0 {
        0.25
    } else if food <= 6 {
        0.5
    } else {
        1.0
    }
}

/// The cap a body allows: worn-down legs and torso lower it, and blood loss below 90% lowers it
/// much more. Never below 30.
pub fn cap_for(legs_torso_integrity: f32, blood: f32) -> f32 {
    let wear = 0.35 * (1.0 - legs_torso_integrity.clamp(0.0, 1.0));
    let loss = 0.6 * ((0.9 - blood.clamp(0.0, 1.0)).max(0.0) / 0.9);
    (MAX * (1.0 - wear - loss)).clamp(30.0, MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spending_pauses_regeneration() {
        let mut s = Stamina::default();
        assert!(s.spend(ROLL));
        assert_eq!(s.value, 80.0);
        for _ in 0..PAUSE {
            s.tick(1.0, false);
        }
        assert_eq!(s.value, 80.0);
        s.tick(1.0, false);
        assert!(s.value > 80.0);
    }

    #[test]
    fn emptying_winds_until_recovered() {
        let mut s = Stamina { value: 5.0, ..Stamina::default() };
        s.spend(ROLL);
        assert_eq!(s.value, 0.0);
        assert!(s.winded);
        assert!(!s.spend(ROLL), "nothing to spend");
        for _ in 0..(PAUSE + 20) {
            s.tick(1.0, false);
        }
        assert!(!s.winded);
    }

    #[test]
    fn a_broken_guard_reports_the_shortfall() {
        let mut s = Stamina { value: 10.0, ..Stamina::default() };
        assert_eq!(s.take_block(15.0), 5.0);
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn sprinting_drains_and_never_regenerates() {
        let mut s = Stamina::default();
        for _ in 0..40 {
            s.tick(1.0, true);
        }
        assert!((s.value - 90.0).abs() < 1e-3);
    }

    #[test]
    fn the_cap_follows_the_body() {
        assert_eq!(cap_for(1.0, 1.0), MAX);
        assert!(cap_for(0.5, 1.0) < 90.0);
        assert!(cap_for(1.0, 0.5) < 80.0);
        assert_eq!(cap_for(0.0, 0.0), 30.0);
        let mut s = Stamina { cap: 50.0, ..Stamina::default() };
        s.tick(1.0, false);
        assert_eq!(s.value, 50.0);
    }
}
