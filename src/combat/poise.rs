//! Poise, for players and mobs: heavy hits and parries wear it down; at zero the body staggers
//! and is open to a critical. Armour adds to it.

/// Ticks after the last hit before poise refills.
pub const REFILL_AFTER: i64 = 60;
/// Refill per tick once it starts.
pub const REFILL_PER_TICK: f32 = 0.5;
/// How long a broken mob staggers.
pub const MOB_STAGGER: i64 = 36;
/// How long a broken player staggers.
pub const PLAYER_STAGGER: i64 = 24;
/// A parry breaks any ordinary mob's poise at once.
pub const PARRY: f32 = 999.0;

/// A player's poise: 20, plus 1.5 for each armour point.
pub fn player_max(armor: f64) -> f32 {
    20.0 + 1.5 * armor.max(0.0) as f32
}

/// A mob's poise by type, plus armour; babies have half.
pub fn mob_max(kind: &str, baby: bool, armor: f64) -> f32 {
    let base = match kind {
        "minecraft:husk" => 42.0,
        "minecraft:zombie" | "minecraft:drowned" => 35.0,
        "minecraft:zombie_villager" => 30.0,
        "minecraft:spider" | "minecraft:cave_spider" | "minecraft:silverfish" | "minecraft:endermite" => 20.0,
        // Combat pass 2: the brute is a mini-boss; skeletons and witches are light.
        "minecraft:piglin_brute" => 70.0,
        "minecraft:wither_skeleton" => 48.0,
        "minecraft:skeleton" | "minecraft:stray" | "minecraft:bogged" | "minecraft:witch" => 26.0,
        "minecraft:vindicator" | "minecraft:zombified_piglin" => 45.0,
        // Pass 2b: piglins and pillagers are light; a vex is tiny.
        "minecraft:piglin" | "minecraft:pillager" => 30.0,
        "minecraft:vex" => 12.0,
        "minecraft:ravager" | "minecraft:iron_golem" | "minecraft:warden" | "minecraft:hoglin" | "minecraft:zoglin" => 120.0,
        // Pass 5: the animals and the illagers' casters.
        "minecraft:wolf" => 20.0,
        "minecraft:bee" => 8.0,
        "minecraft:polar_bear" => 70.0,
        "minecraft:panda" => 60.0,
        "minecraft:evoker" | "minecraft:illusioner" => 26.0,
        "minecraft:shulker" => 40.0,
        _ => 35.0,
    };
    let base = if baby { base * 0.5 } else { base };
    base + 1.5 * armor.max(0.0) as f32
}

/// How much poise an ordinary (not our moveset's) hit of `damage` takes.
pub fn from_damage(damage: f32) -> f32 {
    damage.max(0.0) * 2.5
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poise {
    pub value: f32,
    pub max: f32,
    /// Game time of the last hit, for the refill.
    pub last_hit: i64,
    /// Staggered until this game time (exclusive); 0 when not.
    pub stagger_until: i64,
}

impl Poise {
    pub fn new(max: f32) -> Poise {
        Poise { value: max, max, last_hit: i64::MIN / 2, stagger_until: 0 }
    }

    pub fn staggered(&self, now: i64) -> bool {
        now < self.stagger_until
    }

    /// Take `amount`; returns true when this breaks it (the body staggers for `stagger` ticks).
    /// A staggered body takes no more poise damage until it recovers.
    pub fn hit(&mut self, amount: f32, now: i64, stagger: i64) -> bool {
        if self.staggered(now) || amount <= 0.0 {
            return false;
        }
        self.last_hit = now;
        self.value -= amount;
        if self.value <= 0.0 {
            self.value = self.max;
            self.stagger_until = now + stagger;
            return true;
        }
        false
    }

    /// End a stagger early (a critical hit spends it).
    pub fn recover(&mut self) {
        self.stagger_until = 0;
    }

    pub fn set_max(&mut self, max: f32) {
        if (max - self.max).abs() > 1e-3 {
            let frac = if self.max > 0.0 { self.value / self.max } else { 1.0 };
            self.max = max;
            self.value = (max * frac).min(max);
        }
    }

    pub fn tick(&mut self, now: i64) {
        if now - self.last_hit >= REFILL_AFTER {
            self.value = (self.value + REFILL_PER_TICK).min(self.max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaking_poise_staggers_and_refills() {
        let mut p = Poise::new(35.0);
        assert!(!p.hit(20.0, 100, MOB_STAGGER));
        assert!(p.hit(20.0, 105, MOB_STAGGER));
        assert!(p.staggered(110));
        assert!(!p.staggered(105 + MOB_STAGGER));
        assert_eq!(p.value, 35.0);
        assert!(!p.hit(50.0, 110, MOB_STAGGER), "no double stagger");
    }

    #[test]
    fn a_parry_always_breaks() {
        let mut p = Poise::new(mob_max("minecraft:husk", false, 20.0));
        assert!(p.hit(PARRY, 0, MOB_STAGGER));
    }

    #[test]
    fn poise_refills_after_a_pause() {
        let mut p = Poise::new(35.0);
        p.hit(10.0, 0, MOB_STAGGER);
        p.tick(REFILL_AFTER - 1);
        assert_eq!(p.value, 25.0);
        p.tick(REFILL_AFTER);
        assert!(p.value > 25.0);
    }

    #[test]
    fn armour_and_babies() {
        assert_eq!(player_max(0.0), 20.0);
        assert_eq!(player_max(20.0), 50.0);
        assert_eq!(mob_max("minecraft:zombie", true, 0.0), 17.5);
    }
}
