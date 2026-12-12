//! The body model and its rules: ten regions, wounds, fractures, concussion, bleeding, blood
//! volume, healing and impairment. Pure Rust, no game calls; numbers follow the Java
//! `BodyState`/`WoundState`/`InjuryDamageRouting`/`BloodService` (see docs/JAVA_PHASE1_SPEC.md).

/// Region order is the save and sync order: never reorder.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Region {
    Head,
    Torso,
    LeftUpperArm,
    LeftForearm,
    RightUpperArm,
    RightForearm,
    LeftThigh,
    LeftShin,
    RightThigh,
    RightShin,
}

pub const REGIONS: [Region; 10] = [
    Region::Head,
    Region::Torso,
    Region::LeftUpperArm,
    Region::LeftForearm,
    Region::RightUpperArm,
    Region::RightForearm,
    Region::LeftThigh,
    Region::LeftShin,
    Region::RightThigh,
    Region::RightShin,
];

impl Region {
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn coef(self) -> f32 {
        match self {
            Region::Head => 0.75,
            Region::Torso => 1.5,
            Region::LeftUpperArm | Region::RightUpperArm => 0.6,
            Region::LeftForearm | Region::RightForearm => 0.5,
            Region::LeftThigh | Region::RightThigh => 0.8,
            Region::LeftShin | Region::RightShin => 0.65,
        }
    }
    pub fn capacity(self, max_hp: f32) -> f32 {
        (max_hp * self.coef()).max(1.0)
    }
    pub fn label(self) -> &'static str {
        match self {
            Region::Head => "Head",
            Region::Torso => "Torso",
            Region::LeftUpperArm => "Left upper arm",
            Region::LeftForearm => "Left forearm / hand",
            Region::RightUpperArm => "Right upper arm",
            Region::RightForearm => "Right forearm / hand",
            Region::LeftThigh => "Left thigh",
            Region::LeftShin => "Left shin / foot",
            Region::RightThigh => "Right thigh",
            Region::RightShin => "Right shin / foot",
        }
    }
    pub fn is_vital(self) -> bool {
        matches!(self, Region::Head | Region::Torso)
    }
    pub fn is_limb(self) -> bool {
        !self.is_vital()
    }
    pub fn is_leg(self) -> bool {
        matches!(self, Region::LeftThigh | Region::LeftShin | Region::RightThigh | Region::RightShin)
    }
}

/// How a hit lands on tissue (`InjuryDamageRules.impact`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Impact {
    Sharp,
    Blunt,
    /// Heated blade: cuts but cauterises (never "sharp" for bleeding).
    CuttingHeat,
    /// Systemic, fire, lightning.
    Other,
    Unknown,
}

/// The wound mark a hit leaves (`InjuryTrauma` kinds).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkKind {
    Bruise = 0,
    Slash = 1,
    Puncture = 2,
    Blast = 3,
    Burn = 4,
}

impl MarkKind {
    pub fn from_u8(v: u8) -> MarkKind {
        match v {
            1 => MarkKind::Slash,
            2 => MarkKind::Puncture,
            3 => MarkKind::Blast,
            4 => MarkKind::Burn,
            _ => MarkKind::Bruise,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub kind: MarkKind,
    pub severity: f32,
    pub bleeding: bool,
}

pub const MAX_MARKS: usize = 5;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wound {
    pub severity: f32,
    pub bleed_seconds: f32,
    pub fractured: bool,
    pub concussed: bool,
    pub bandaged: bool,
    pub splinted: bool,
    pub recovery_seconds: f32,
    pub open: bool,
    pub marks: Vec<Mark>,
}

impl Wound {
    pub fn bleeding(&self) -> bool {
        self.bleed_seconds > 0.0 && !self.bandaged
    }
    /// HP per second this wound loses (`WoundState.bleedRate`).
    pub fn bleed_rate(&self) -> f32 {
        if !self.bleeding() {
            return 0.0;
        }
        let s = self
            .marks
            .iter()
            .filter(|m| m.bleeding)
            .map(|m| m.severity)
            .fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.max(b))))
            .unwrap_or(self.severity);
        0.02 + 0.12 * s
    }
    /// Can a bandage dress this wound (`WoundState.canDress`)?
    pub fn can_dress(&self) -> bool {
        !self.bandaged
            && (self.bleed_seconds > 0.0
                || (self.severity > 0.0
                    && (self.open || self.marks.is_empty() || self.marks.iter().any(|m| m.kind == MarkKind::Burn))))
    }
    fn add_mark(&mut self, mark: Mark) {
        if let Some(m) = self.marks.iter_mut().find(|m| m.kind == mark.kind) {
            m.severity = m.severity.max(mark.severity);
            m.bleeding |= mark.bleeding;
            return;
        }
        if self.marks.len() < MAX_MARKS {
            self.marks.push(mark);
        } else if let Some(weakest) = self.marks.iter_mut().min_by(|a, b| a.severity.total_cmp(&b.severity)) {
            if weakest.severity < mark.severity {
                *weakest = mark;
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct RegionState {
    /// 0..1 of the region's capacity.
    pub integrity: f32,
    pub wound: Wound,
}

impl Default for RegionState {
    fn default() -> Self {
        RegionState { integrity: 1.0, wound: Wound::default() }
    }
}

pub const WOOZY: f32 = 0.55;
pub const FAINT: f32 = 0.40;
pub const SHOCK: f32 = 0.20;
/// Fraction a broken limb must heal back to before it counts as whole again.
const BROKEN_CLEAR: f32 = 0.60;

#[derive(Clone, PartialEq, Debug)]
pub struct Body {
    pub regions: [RegionState; 10],
    /// Bit per region: a limb at exactly 0 integrity. Cleared at >= 0.60.
    pub broken: u16,
    /// New per life and per reset.
    pub epoch: u64,
    /// +1 per change; clients and the HUD use it to see changes.
    pub revision: u32,
    /// Blood volume 0..1.
    pub blood: f32,
    /// Game tick before which no new faint can happen.
    pub faint_ready: i64,
    pub last_hit: String,
}

impl Default for Body {
    fn default() -> Self {
        Body::fresh(0)
    }
}

/// What one hit did, for sounds, messages and the diagnostics line.
#[derive(Default, Debug)]
pub struct HitOutcome {
    pub new_fracture: Option<Region>,
    pub new_concussion: bool,
    pub bleeding: bool,
}

/// What a medical second did.
#[derive(Default, Debug)]
pub struct SecondOutcome {
    /// Restored tissue points (for the hunger cost of passive repair).
    pub repaired_points: f32,
    /// Blood gained (for the hunger cost of refilling).
    pub blood_gained: f32,
    pub faint_ticks: Option<i32>,
    pub changed: bool,
}

/// Penalties as `add_multiplied_total` amounts (final value x (1 + amount)).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Impairment {
    pub speed: f64,
    pub jump: f64,
    pub attack_speed: f64,
    pub mining: f64,
    pub attack_damage: f64,
    pub legs_unavailable: u8,
}

impl Body {
    pub fn fresh(epoch: u64) -> Body {
        Body {
            regions: Default::default(),
            broken: 0,
            epoch,
            revision: 0,
            blood: 1.0,
            faint_ready: 0,
            last_hit: String::new(),
        }
    }

    pub fn r(&self, region: Region) -> &RegionState {
        &self.regions[region.idx()]
    }
    fn rm(&mut self, region: Region) -> &mut RegionState {
        &mut self.regions[region.idx()]
    }
    pub fn integrity(&self, region: Region) -> f32 {
        self.r(region).integrity
    }
    pub fn is_broken(&self, region: Region) -> bool {
        self.broken & (1 << region.idx()) != 0
    }

    /// Life ratio: the weaker of head and torso. Limbs never kill directly.
    pub fn vital(&self) -> f32 {
        self.integrity(Region::Head).min(self.integrity(Region::Torso))
    }
    /// What vanilla health should read while alive.
    pub fn mirror(&self, max_hp: f32) -> f32 {
        (max_hp * self.vital()).max(1.0)
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn refresh_broken(&mut self) {
        for r in REGIONS {
            if !r.is_limb() {
                continue;
            }
            let bit = 1u16 << r.idx();
            let i = self.integrity(r);
            if i <= 0.0 {
                self.broken |= bit;
            } else if i >= BROKEN_CLEAR {
                self.broken &= !bit;
            }
        }
    }

    /// How well a limb still bears load (`LimbFunction.support`).
    pub fn support(&self, region: Region) -> f32 {
        if !self.is_broken(region) {
            return 1.0;
        }
        let rs = self.r(region);
        let splint = if rs.wound.splinted { 0.40 } else { 0.0 };
        (rs.integrity / BROKEN_CLEAR).max(splint).clamp(0.0, 1.0)
    }
    /// A broken limb with under a quarter of its support is useless.
    pub fn disabled(&self, region: Region) -> bool {
        self.is_broken(region) && self.support(region) < 0.25
    }

    pub fn leg_available(&self, left: bool) -> bool {
        let (thigh, shin) = if left {
            (Region::LeftThigh, Region::LeftShin)
        } else {
            (Region::RightThigh, Region::RightShin)
        };
        !self.disabled(thigh) && !self.disabled(shin)
    }
    pub fn hand_available(&self, left: bool) -> bool {
        let (upper, fore) = if left {
            (Region::LeftUpperArm, Region::LeftForearm)
        } else {
            (Region::RightUpperArm, Region::RightForearm)
        };
        !self.disabled(upper) && !self.disabled(fore)
    }

    // ---- damage ----------------------------------------------------------------------------

    /// Route `damage` HP by `shares` (summing to 1). Returns per-region tissue loss in HP.
    /// Limbs give up to what they have left; overflow goes to the torso. Falls (shares on both
    /// shins only) first fill the other shin, then the thighs, then the torso.
    pub fn route(&self, damage: f32, shares: &[(Region, f32)], max_hp: f32) -> [f32; 10] {
        let mut tissue = [0.0f32; 10];
        let room = |b: &Body, r: Region, used: f32| (b.integrity(r) * r.capacity(max_hp) - used).max(0.0);
        for &(r, share) in shares {
            let requested = damage * share;
            let applied = if r.is_vital() { requested } else { requested.min(room(self, r, tissue[r.idx()])) };
            if applied > 0.0 {
                tissue[r.idx()] += applied;
            }
        }
        let mut remaining = damage - tissue.iter().sum::<f32>();
        let is_fall = shares.len() == 2
            && shares.iter().any(|s| s.0 == Region::LeftShin)
            && shares.iter().any(|s| s.0 == Region::RightShin);
        if is_fall && remaining > 1e-6 {
            for shin in [Region::LeftShin, Region::RightShin] {
                let take = remaining.min(room(self, shin, tissue[shin.idx()]));
                tissue[shin.idx()] += take;
                remaining -= take;
            }
            let thighs = [Region::LeftThigh, Region::RightThigh];
            let total_room: f32 = thighs.iter().map(|&t| room(self, t, tissue[t.idx()])).sum();
            if total_room > 0.0 && remaining > 1e-6 {
                let applied = remaining.min(total_room);
                for t in thighs {
                    tissue[t.idx()] += applied * room(self, t, tissue[t.idx()]) / total_room;
                }
                remaining -= applied;
            }
        }
        if remaining > 1e-6 {
            tissue[Region::Torso.idx()] += remaining;
        }
        tissue
    }

    /// Apply routed tissue loss and its wounds (`BodyState.injure`).
    /// `struck`: the contacted region (marks only go there); `None` marks every damaged region.
    /// `coverage(region)` is the armour coverage 0..1 for the struck region (0 elsewhere).
    pub fn injure(
        &mut self,
        tissue: &[f32; 10],
        max_hp: f32,
        impact: Impact,
        mark: Option<MarkKind>,
        struck: Option<Region>,
        coverage: f32,
    ) -> HitOutcome {
        let mut out = HitOutcome::default();
        let sharp = impact == Impact::Sharp;
        let blunt = impact == Impact::Blunt;
        let heat = mark == Some(MarkKind::Burn);
        for r in REGIONS {
            let t = tissue[r.idx()];
            if t <= 0.0 {
                continue;
            }
            let cap = r.capacity(max_hp);
            let before = self.integrity(r);
            let after = (before - t / cap).max(0.0);
            self.rm(r).integrity = after;

            let raw = t / cap;
            let c = if struck == Some(r) { coverage } else { 0.0 };
            let cut_factor = 1.0 - 0.55 * c;
            let blunt_factor = 1.0 - 0.35 * c;
            let f = raw * if sharp { cut_factor } else if blunt { blunt_factor } else { 1.0 };
            let bleeds_raw = raw > 0.0 && (c <= 0.0 || raw * cut_factor >= 0.10);

            let exhausted = r.is_limb() && before > 0.0 && after <= 0.0;
            let fracture = exhausted || (blunt && !heat && f >= 0.32 && r != Region::Torso);
            let concussion = blunt && !heat && r == Region::Head && f >= 0.20;
            let marked_here = struck.is_none() || struck == Some(r);
            let direct_cut = (sharp || mark == Some(MarkKind::Puncture)) && marked_here;
            let mark_sev = (f * if heat { 0.95 } else if sharp { 1.2 } else { 0.9 }).min(0.78);
            let tearing = mark == Some(MarkKind::Blast) && mark_sev >= 0.26 && bleeds_raw;
            let bleeding = (direct_cut && bleeds_raw) || tearing;
            let cut = direct_cut || tearing;

            let w = &mut self.rm(r).wound;
            w.severity = (w.severity + (f * if cut { 0.8 } else { 0.45 }).min(0.55)).min(1.0);
            if let (Some(kind), true) = (mark, marked_here) {
                w.add_mark(Mark { kind, severity: mark_sev, bleeding });
            }
            if let Some(max_mark) = w.marks.iter().map(|m| m.severity).reduce(f32::max) {
                w.severity = w.severity.max(max_mark);
            }
            if bleeding {
                w.bleed_seconds = w.bleed_seconds.max((12.0 + (f * 70.0).floor()).min(90.0));
                w.bandaged = false;
                out.bleeding = true;
            }
            let was_concussed = w.concussed;
            if fracture {
                w.recovery_seconds = w.recovery_seconds.max(120.0);
                if !w.fractured {
                    out.new_fracture = Some(r);
                }
                w.fractured = true;
                w.splinted = false;
            } else if concussion {
                w.recovery_seconds = w.recovery_seconds.max(30.0);
            }
            if concussion {
                w.concussed = true;
                if !was_concussed {
                    out.new_concussion = true;
                }
            }
            w.open |= cut;
        }
        self.refresh_broken();
        self.touch();
        out
    }

    /// Lower head and torso integrity by `amount` (a fraction), floored at `floor`.
    pub fn drain_vitals(&mut self, amount: f32, floor: f32) {
        for r in [Region::Head, Region::Torso] {
            let i = self.integrity(r);
            if i > floor {
                self.rm(r).integrity = (i - amount).max(floor);
            }
        }
        self.touch();
    }

    // ---- healing ---------------------------------------------------------------------------

    /// A heal of `hp` adds `hp / max_hp` to every region (`BodyState.heal`).
    pub fn heal_all(&mut self, hp: f32, max_hp: f32) {
        let add = hp / max_hp.max(1.0);
        for r in REGIONS {
            self.heal_region(r, add);
        }
        self.refresh_broken();
        self.touch();
    }

    /// Raise one region's integrity and shrink its wound in proportion (`healTissue`).
    fn heal_region(&mut self, r: Region, add: f32) -> f32 {
        let rs = self.rm(r);
        let before = rs.integrity;
        if before >= 1.0 || add <= 0.0 {
            return 0.0;
        }
        let after = (before + add).min(1.0);
        rs.integrity = after;
        if after >= 0.9999 {
            rs.integrity = 1.0;
            let concussed = rs.wound.concussed;
            let recovery = rs.wound.recovery_seconds;
            rs.wound = Wound::default();
            if concussed {
                rs.wound.concussed = true;
                rs.wound.recovery_seconds = recovery;
            }
        } else {
            let k = (1.0 - after) / (1.0 - before);
            rs.wound.severity *= k;
            for m in &mut rs.wound.marks {
                m.severity *= k;
            }
        }
        after - before
    }

    /// Totem: raise head and torso to at least `ratio`.
    pub fn heal_vitals_to(&mut self, ratio: f32) {
        for r in [Region::Head, Region::Torso] {
            let rs = self.rm(r);
            rs.integrity = rs.integrity.max(ratio);
        }
        self.touch();
    }

    // ---- clocks ----------------------------------------------------------------------------

    /// Total ordinary bleeding in HP/s, capped at 0.25.
    pub fn bleed_rate(&self) -> f32 {
        self.regions.iter().map(|r| r.wound.bleed_rate()).sum::<f32>().min(0.25)
    }

    /// One medical second (every 20 server ticks): wound clocks, bleeding, passive repair.
    pub fn medical_second(&mut self, max_hp: f32, repair: bool, invulnerable: bool) -> SecondOutcome {
        let mut out = SecondOutcome::default();
        let before = self.clone();
        // Bleeding drains the vitals but never below 1 HP of mirror on its own.
        let loss = self.bleed_rate();
        if loss > 0.0 && !invulnerable {
            let floor = 1.0 / max_hp.max(1.0);
            let amount = (loss / max_hp.max(1.0)).min((self.vital() - floor).max(0.0));
            if amount > 0.0 {
                self.drain_vitals(amount, floor);
            }
        }
        for i in 0..10 {
            let r = REGIONS[i];
            let structural = self.is_broken(r) && self.integrity(r) < BROKEN_CLEAR;
            let w = &mut self.regions[i].wound;
            w.recovery_seconds = (w.recovery_seconds - 1.0).max(0.0);
            w.bleed_seconds = (w.bleed_seconds - 1.0).max(0.0);
            if w.marks.is_empty() {
                w.severity = (w.severity - if w.bandaged { 0.01 } else { 0.002 }).max(0.0);
            }
            w.fractured = w.fractured && (w.recovery_seconds > 0.0 || structural);
            w.concussed = w.concussed && w.recovery_seconds > 0.0;
            w.bandaged = w.bandaged && w.severity > 0.0;
            w.splinted = w.splinted && (structural || w.recovery_seconds > 0.0);
            w.open = w.open && w.severity > 0.0;
            if w.bleed_seconds <= 0.0 {
                for m in &mut w.marks {
                    m.bleeding = false;
                }
            }
            if w.severity <= 0.0 {
                w.marks.clear();
            }
        }
        if repair && self.vital() >= 1.0 {
            for r in REGIONS {
                let gained = self.heal_region(r, 0.004);
                out.repaired_points += gained * r.capacity(max_hp);
            }
            self.refresh_broken();
        }
        out.changed = *self != before;
        if out.changed {
            self.touch();
        }
        out
    }

    /// One blood second: loss from bleeding, refill, faint and shock.
    pub fn blood_second(&mut self, max_hp: f32, food: i32, game_time: i64, invulnerable: bool) -> SecondOutcome {
        let mut out = SecondOutcome::default();
        let before_blood = self.blood;
        if invulnerable {
            self.blood = 1.0;
        } else {
            let bleeding = self.bleed_rate();
            if bleeding > 0.0 {
                self.blood -= bleeding / max_hp.max(1.0) * 0.6;
            } else if self.blood < 1.0 {
                let rate: f32 = if food >= 18 {
                    0.006
                } else if food > 6 {
                    0.004
                } else {
                    0.0012
                };
                let gained = rate.min(1.0 - self.blood);
                self.blood += gained;
                out.blood_gained = gained;
            }
            self.blood = self.blood.clamp(0.0, 1.0);
            if self.blood < FAINT && game_time >= self.faint_ready {
                out.faint_ticks = Some(100 + ((FAINT - self.blood) * 500.0).round() as i32);
                self.faint_ready = game_time + 600;
            }
            if self.blood < SHOCK {
                let loss = 0.015 + (SHOCK - self.blood) * 0.08;
                self.drain_vitals(loss, 0.0);
            }
        }
        // Quantize so the synced value only changes in visible steps.
        self.blood = (self.blood * 400.0).round() / 400.0;
        out.changed = self.blood != before_blood;
        if out.changed {
            self.touch();
        }
        out
    }

    // ---- impairment -----------------------------------------------------------------------

    pub fn impairment(&self) -> Impairment {
        let (mut leg, mut jump, mut arm) = (0.0f32, 0.0f32, 0.0f32);
        for r in REGIONS {
            if !r.is_limb() {
                continue;
            }
            let rs = self.r(r);
            let w = &rs.wound;
            if self.is_broken(r) {
                let weakness = 1.0 - self.support(r);
                if r.is_leg() {
                    leg += 0.22 * weakness;
                    jump += 0.32 * weakness;
                } else {
                    arm += 0.25 * weakness;
                }
                continue;
            }
            let pain = w
                .marks
                .iter()
                .map(|m| if m.kind == MarkKind::Bruise { 0.04 } else { 0.16 } * m.severity)
                .fold(0.0f32, f32::max)
                * (1.0 - rs.integrity);
            if r.is_leg() {
                leg += pain;
                jump += pain;
                if w.fractured {
                    leg += if w.splinted { 0.035 } else { 0.10 };
                }
            } else {
                arm += pain;
                if w.fractured {
                    arm += if w.splinted { 0.025 } else { 0.07 };
                }
            }
        }
        if self.r(Region::Head).wound.concussed {
            leg += 0.08;
            arm += 0.06;
        }
        let unavailable = u8::from(!self.leg_available(true)) + u8::from(!self.leg_available(false));
        let (speed, jump) = match unavailable {
            2 => (-0.75, -0.95),
            1 => (-0.36, -0.50),
            _ => (-(leg.min(0.30)), -(jump.min(0.45))),
        };
        let low = (0.72 - self.blood).max(0.0);
        let blood_speed = -(0.7 * low).min(0.35);
        Impairment {
            // The Java applies blood and limb speed penalties as two multiplicative modifiers.
            speed: f64::from(speed),
            jump: f64::from(jump),
            attack_speed: -f64::from(arm.min(0.30)),
            mining: -f64::from(arm.min(0.30)),
            attack_damage: -f64::from((0.8 * low).min(0.40)),
            legs_unavailable: unavailable,
        }
        .with_blood_speed(f64::from(blood_speed))
    }

    // ---- treatment -------------------------------------------------------------------------

    /// The region a bandage would dress: highest `bleed_seconds + severity`.
    pub fn bandage_target(&self) -> Option<Region> {
        best(REGIONS.iter().copied().filter(|&r| self.r(r).wound.can_dress()), |r| {
            let w = &self.r(r).wound;
            w.bleed_seconds + w.severity
        })
    }
    pub fn splint_target(&self) -> Option<Region> {
        best(
            REGIONS.iter().copied().filter(|&r| {
                let w = &self.r(r).wound;
                r.is_limb() && !w.splinted && (self.is_broken(r) || w.fractured)
            }),
            |r| 1.0 + self.r(r).wound.severity,
        )
    }
    pub fn bandage(&mut self, r: Region) {
        let w = &mut self.rm(r).wound;
        w.bleed_seconds = 0.0;
        w.bandaged = true;
        for m in &mut w.marks {
            m.bleeding = false;
        }
        self.touch();
    }
    pub fn splint(&mut self, r: Region) {
        let w = &mut self.rm(r).wound;
        w.splinted = true;
        w.recovery_seconds = w.recovery_seconds.min(40.0);
        self.touch();
    }
}

impl Impairment {
    fn with_blood_speed(mut self, blood: f64) -> Self {
        // Two multiplicative modifiers in the Java: (1 + limb)(1 + blood) - 1.
        self.speed = (1.0 + self.speed) * (1.0 + blood) - 1.0;
        self
    }
}

/// Highest score, ties to the lowest region index.
fn best(regions: impl Iterator<Item = Region>, score: impl Fn(Region) -> f32) -> Option<Region> {
    let mut out: Option<(Region, f32)> = None;
    for r in regions {
        let s = score(r);
        if out.is_none_or(|(_, b)| s > b) {
            out = Some((r, s));
        }
    }
    out.map(|(r, _)| r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fall_overflow_matches_java_examples() {
        let b = Body::fresh(1);
        let shares = [(Region::LeftShin, 0.5), (Region::RightShin, 0.5)];
        let t = b.route(40.0, &shares, 20.0);
        assert!((t[Region::LeftShin.idx()] - 13.0).abs() < 1e-4);
        assert!((t[Region::LeftThigh.idx()] - 7.0).abs() < 1e-4);
        assert!(t[Region::Torso.idx()].abs() < 1e-4);
        let t = b.route(70.0, &shares, 20.0);
        assert!((t[Region::Torso.idx()] - 12.0).abs() < 1e-3);
    }

    #[test]
    fn limb_overflow_goes_to_torso() {
        let b = Body::fresh(1);
        let t = b.route(15.0, &[(Region::LeftForearm, 1.0)], 20.0);
        assert!((t[Region::LeftForearm.idx()] - 10.0).abs() < 1e-4);
        assert!((t[Region::Torso.idx()] - 5.0).abs() < 1e-4);
    }
}
