//! The body model and its rules: ten regions, wounds, fractures, concussion, bleeding, blood
//! volume, healing and impairment. Pure Rust, no game calls; numbers follow the Java
//! `BodyState`/`WoundState`/`InjuryDamageRouting`/`BloodService` (see docs/JAVA_PHASE1_SPEC.md).

use super::site::{self, Site};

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
    pub fn is_left(self) -> bool {
        matches!(self, Region::LeftUpperArm | Region::LeftForearm | Region::LeftThigh | Region::LeftShin)
    }
    /// The part an upper sever takes with it (upper arm -> forearm, thigh -> shin).
    pub fn downstream(self) -> Option<Region> {
        match self {
            Region::LeftUpperArm => Some(Region::LeftForearm),
            Region::RightUpperArm => Some(Region::RightForearm),
            Region::LeftThigh => Some(Region::LeftShin),
            Region::RightThigh => Some(Region::RightShin),
            _ => None,
        }
    }
    /// The part a lower region hangs from.
    pub fn upstream(self) -> Option<Region> {
        match self {
            Region::LeftForearm => Some(Region::LeftUpperArm),
            Region::RightForearm => Some(Region::RightUpperArm),
            Region::LeftShin => Some(Region::LeftThigh),
            Region::RightShin => Some(Region::RightThigh),
            _ => None,
        }
    }
    /// The save name (`LEFT_UPPER_ARM`), as the Java's enum names it.
    pub fn key(self) -> &'static str {
        match self {
            Region::Head => "HEAD",
            Region::Torso => "TORSO",
            Region::LeftUpperArm => "LEFT_UPPER_ARM",
            Region::LeftForearm => "LEFT_FOREARM",
            Region::RightUpperArm => "RIGHT_UPPER_ARM",
            Region::RightForearm => "RIGHT_FOREARM",
            Region::LeftThigh => "LEFT_THIGH",
            Region::LeftShin => "LEFT_SHIN",
            Region::RightThigh => "RIGHT_THIGH",
            Region::RightShin => "RIGHT_SHIN",
        }
    }
    pub fn from_key(key: &str) -> Option<Region> {
        REGIONS.into_iter().find(|r| r.key() == key)
    }
    /// Blood volume lost with this part (`BloodService` part loss).
    pub fn blood_dump(self) -> f32 {
        match self {
            Region::LeftUpperArm | Region::RightUpperArm => 0.05,
            Region::LeftForearm | Region::RightForearm => 0.035,
            Region::LeftThigh | Region::RightThigh => 0.09,
            Region::LeftShin | Region::RightShin => 0.05,
            Region::Head => 0.08,
            Region::Torso => 0.3,
        }
    }
}

/// The ten-region bitmask of a set of regions.
pub fn bit(r: Region) -> u16 {
    1 << r.idx()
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
    /// Where on its region's segment it sits.
    pub site: Site,
    /// Shapes it, the same on every client.
    pub seed: i32,
    /// Its severity when it was last struck; `1 - severity / peak` is how far it has healed.
    pub peak: f32,
}

impl Mark {
    pub fn new(kind: MarkKind, severity: f32, bleeding: bool, site: Site, seed: i32) -> Mark {
        Mark { kind, severity, bleeding, site, seed, peak: severity }
    }
    /// 1..12, as clients see it (`InjuryTrauma.level`); 0 for nothing.
    pub fn level(&self) -> u8 {
        quantize(self.severity)
    }
    pub fn peak_level(&self) -> u8 {
        quantize(self.peak).max(self.level())
    }
    /// 0 fresh .. 1 healed, on the quantized values.
    pub fn healed(&self) -> f32 {
        let (l, p) = (f32::from(self.level()), f32::from(self.peak_level()));
        if p <= 0.0 { 1.0 } else { (1.0 - l / p).clamp(0.0, 1.0) }
    }
}

/// Twelve visible steps (`InjuryTrauma.level`).
pub fn quantize(severity: f32) -> u8 {
    if severity <= 0.0 { 0 } else { ((severity * 12.0 - 1e-6).ceil() as i32).clamp(1, 12) as u8 }
}

/// A healed wound's scar, fading over 20 minutes (`InjuryScars`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scar {
    pub kind: MarkKind,
    pub site: Site,
    pub severity: f32,
    pub peak: f32,
    pub seed: i32,
}

pub const MAX_SCARS: usize = 3;
/// Seconds a scar takes to fade away.
pub const SCAR_SECONDS: f32 = 1200.0;

impl Scar {
    /// A mark big enough to scar once healed: cuts and punctures from level 5, blasts 6, burns 7.
    pub fn from_mark(m: &Mark) -> Option<Scar> {
        let min = match m.kind {
            MarkKind::Bruise => return None,
            MarkKind::Slash | MarkKind::Puncture => 5,
            MarkKind::Blast => 6,
            MarkKind::Burn => 7,
        };
        (m.peak_level() >= min).then(|| Scar { kind: m.kind, site: m.site, severity: m.peak, peak: m.peak, seed: m.seed })
    }
}

pub const MAX_MARKS: usize = 5;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wound {
    pub severity: f32,
    /// Shapes an open wound with no typed marks (the generic wound); 0 = none yet.
    pub visual_seed: i32,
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
    /// Add a mark (`InjuryTrauma.add`): struck again near a mark of the same kind on the same
    /// face, that mark grows and is fresh again; else a new mark, the weakest giving way at five.
    fn add_mark(&mut self, mark: Mark) {
        let near = |m: &Mark| {
            m.kind == mark.kind
                && m.site.face == mark.site.face
                && (i32::from(m.site.u) - i32::from(mark.site.u)).abs() <= 72
                && (i32::from(m.site.v) - i32::from(mark.site.v)).abs() <= 72
        };
        if let Some(m) = self.marks.iter_mut().find(|m| near(m)) {
            m.severity = (m.severity + mark.severity).min(1.0);
            m.peak = m.severity;
            m.bleeding |= mark.bleeding;
            return;
        }
        if self.marks.len() < MAX_MARKS {
            self.marks.push(mark);
        } else if let Some(weakest) = self.marks.iter_mut().min_by(|a, b| a.severity.total_cmp(&b.severity)) {
            if mark.severity >= weakest.severity {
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
    /// Healed wounds' scars, fading (at most three).
    pub scars: Vec<Scar>,
}

impl Default for RegionState {
    fn default() -> Self {
        RegionState { integrity: 1.0, wound: Wound::default(), scars: Vec::new() }
    }
}

impl RegionState {
    /// The marks are going away healed: the big ones leave scars, at most three, largest kept.
    fn scar_marks(&mut self) {
        for m in &self.wound.marks {
            let Some(scar) = Scar::from_mark(m) else { continue };
            self.scars.retain(|s| !(s.kind == scar.kind && s.site == scar.site));
            self.scars.push(scar);
        }
        if self.scars.len() > MAX_SCARS {
            self.scars.sort_by(|a, b| b.severity.total_cmp(&a.severity));
            self.scars.truncate(MAX_SCARS);
        }
    }
    /// One second of scar fading; true if any changed.
    fn fade_scars(&mut self) -> bool {
        if self.scars.is_empty() {
            return false;
        }
        for s in &mut self.scars {
            s.severity -= s.peak / SCAR_SECONDS;
        }
        self.scars.retain(|s| s.severity > 1e-6);
        true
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
    /// Per region, the sever token of the assembly it went with; 0 = attached. An upper sever
    /// writes its token into the part below too, so a whole arm is one assembly.
    pub severed: [u64; 10],
    /// Beheaded this life (the corpse shows no head). Never true while alive.
    pub beheaded: bool,
    /// Blood on the skin and clothes (`StainState`).
    pub stains: Stains,
}

/// A blood patch's shape (`BloodSplat.Kind`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplatKind {
    Splash = 0,
    Run = 1,
    Spray = 2,
    Smear = 3,
}

impl SplatKind {
    pub fn from_u8(v: u8) -> SplatKind {
        match v {
            1 => SplatKind::Run,
            2 => SplatKind::Spray,
            3 => SplatKind::Smear,
            _ => SplatKind::Splash,
        }
    }
}

/// One patch of blood (`BloodSplat`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Splat {
    pub region: Region,
    pub site: Site,
    pub kind: SplatKind,
    /// 1..255.
    pub size: u8,
    pub seed: i32,
    /// 0xRRGGBB.
    pub rgb: u32,
    /// Game time it landed (it dries over two minutes).
    pub born: i64,
    /// Someone else's blood (from hitting something that bleeds): the only blood drawn on
    /// armour. A player's own stays under it.
    pub foreign: bool,
}

pub const MAX_SPLATS: usize = 40;
pub const MAX_SPLATS_PER_REGION: usize = 9;
pub const RED_BLOOD: u32 = 0x9E_0B0B;

/// Blood on a body: how bloody each region is (0..15) and the patches drawn there.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Stains {
    pub levels: [u8; 10],
    pub splats: Vec<Splat>,
}

impl Stains {
    pub fn add(&mut self, region: Region, amount: u8) {
        let l = &mut self.levels[region.idx()];
        *l = (*l + amount).min(15);
    }
    pub fn splat(&mut self, splat: Splat) {
        let r = splat.region;
        if self.splats.iter().filter(|s| s.region == r).count() >= MAX_SPLATS_PER_REGION {
            if let Some(k) = self.splats.iter().position(|s| s.region == r) {
                self.splats.remove(k);
            }
        }
        if self.splats.len() >= MAX_SPLATS {
            self.splats.remove(0);
        }
        self.splats.push(splat);
    }
    /// Wash or dry every region by `amount`; a clean region loses its patches. True if any changed.
    pub fn fade(&mut self, amount: u8) -> bool {
        let mut changed = false;
        for (i, l) in self.levels.iter_mut().enumerate() {
            if *l > 0 {
                *l = l.saturating_sub(amount);
                changed = true;
                if *l == 0 {
                    self.splats.retain(|s| s.region.idx() != i);
                }
            }
        }
        changed
    }
    pub fn clear_region(&mut self, r: Region) {
        self.levels[r.idx()] = 0;
        self.splats.retain(|s| s.region != r);
    }
    pub fn any(&self) -> bool {
        self.levels.iter().any(|&l| l > 0)
    }
}

impl Default for Body {
    fn default() -> Self {
        Body::fresh(0)
    }
}

/// Where a hit landed, for its marks: the contact site on the struck region (if a ray found one)
/// and the hit's seed, from which each mark's seed and fallback site come.
#[derive(Clone, Copy, Default, Debug)]
pub struct HitPlace {
    pub site: Option<Site>,
    pub seed: i32,
}

/// What one hit did, for sounds, messages and the diagnostics line.
#[derive(Default, Debug)]
pub struct HitOutcome {
    /// A sharp hit's cut: where it landed, for the blood it splashes.
    pub cut_site: Option<(Region, Site, i32)>,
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
            severed: [0; 10],
            beheaded: false,
            stains: Stains::default(),
        }
    }

    // ---- amputation --------------------------------------------------------------------------

    pub fn missing(&self, region: Region) -> bool {
        self.severed[region.idx()] != 0
    }
    pub fn missing_mask(&self) -> u16 {
        REGIONS.iter().filter(|&&r| self.missing(r)).fold(0, |m, &r| m | bit(r))
    }
    /// The assembly roots: missing regions whose upstream part is attached or went separately.
    /// Only a root shows a stump and bleeds as one.
    pub fn is_stump_root(&self, r: Region) -> bool {
        self.missing(r) && r.upstream().is_none_or(|u| self.severed[u.idx()] != self.severed[r.idx()] && !self.missing(u))
    }
    /// Roots whose stump is open (not bandaged).
    pub fn open_stump_mask(&self) -> u16 {
        REGIONS
            .iter()
            .filter(|&&r| self.is_stump_root(r) && !self.r(r).wound.bandaged)
            .fold(0, |m, &r| m | bit(r))
    }
    pub fn stump_mask(&self) -> u16 {
        REGIONS.iter().filter(|&&r| self.is_stump_root(r)).fold(0, |m, &r| m | bit(r))
    }

    /// Cut `root` off with assembly `token` (`BodyState.sever`): it and its downstream part (if
    /// still attached) go to 0 with an open, bleeding wound, and the lost blood is dumped.
    /// Returns the regions newly missing.
    pub fn sever(&mut self, root: Region, token: u64) -> Vec<Region> {
        let mut lost = Vec::new();
        if !root.is_limb() || token == 0 || self.missing(root) {
            return lost;
        }
        for r in std::iter::once(root).chain(root.downstream()) {
            if self.missing(r) {
                continue;
            }
            self.severed[r.idx()] = token;
            self.broken &= !bit(r);
            self.stains.clear_region(r);
            let rs = self.rm(r);
            rs.integrity = 0.0;
            rs.scars.clear();
            rs.wound = Wound { severity: 1.0, bleed_seconds: 120.0, open: true, ..Wound::default() };
            self.blood = (self.blood - r.blood_dump()).max(0.0);
            lost.push(r);
        }
        self.touch();
        lost
    }

    /// Put an assembly back (surgery, Phase 5): every region with `token` returns at 35%.
    #[allow(dead_code)]
    pub fn reattach(&mut self, token: u64) -> bool {
        let mut any = false;
        for i in 0..10 {
            if token != 0 && self.severed[i] == token {
                self.severed[i] = 0;
                self.regions[i] = RegionState { integrity: 0.35, ..RegionState::default() };
                any = true;
            }
        }
        if any {
            self.refresh_broken();
            self.touch();
        }
        any
    }

    /// HP/s the open stumps lose, 0.7 per undressed assembly, at most 2. This one can kill.
    pub fn stump_bleed_rate(&self) -> f32 {
        let mut tokens: Vec<u64> = REGIONS
            .iter()
            .filter(|&&r| self.missing(r) && !self.r(r).wound.bandaged)
            .map(|&r| self.severed[r.idx()])
            .collect();
        tokens.sort_unstable();
        tokens.dedup();
        (0.7 * tokens.len() as f32).min(2.0)
    }

    /// The head is gone (a fatal blow).
    pub fn behead(&mut self) {
        self.rm(Region::Head).integrity = 0.0;
        self.touch();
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
            if self.missing(r) {
                self.broken &= !bit;
            } else if i <= 0.0 {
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
        !self.missing(thigh) && !self.disabled(thigh) && !self.disabled(shin)
    }
    /// Both thighs are gone: the player sits on the ground.
    pub fn legless(&self) -> bool {
        self.missing(Region::LeftThigh) && self.missing(Region::RightThigh)
    }
    /// How far the body drops below standing: legless sit 0.75, kneeling on stumps 0.375,
    /// kneeling on folded destroyed shins 0.2116 (`InjuryStance`). Blocks, at scale 1.
    pub fn stance_drop(&self) -> f64 {
        if self.legless() {
            return 0.75;
        }
        let stands = |thigh: Region, shin: Region| {
            !self.missing(thigh) && !self.missing(shin) && !(self.is_broken(shin) && self.support(shin) <= 0.001)
        };
        if stands(Region::LeftThigh, Region::LeftShin) || stands(Region::RightThigh, Region::RightShin) {
            return 0.0;
        }
        if self.missing(Region::LeftShin) && self.missing(Region::RightShin) {
            0.375
        } else {
            0.375 - 0.375 * 1.12f64.cos()
        }
    }
    pub fn hand_available(&self, left: bool) -> bool {
        let (upper, fore) = if left {
            (Region::LeftUpperArm, Region::LeftForearm)
        } else {
            (Region::RightUpperArm, Region::RightForearm)
        };
        !self.missing(fore) && !self.disabled(upper) && !self.disabled(fore)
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
        hit: HitPlace,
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
            let seed = site::mark_seed(hit.seed, r);
            if let (Some(kind), true) = (mark, marked_here) {
                let place = match hit.site {
                    Some(at) if struck == Some(r) => at,
                    _ => site::fallback_site(kind, r, seed),
                };
                w.add_mark(Mark::new(kind, mark_sev, bleeding, place, seed));
                if sharp && struck == Some(r) {
                    out.cut_site = Some((r, place, seed));
                }
            }
            if cut && w.visual_seed == 0 {
                w.visual_seed = seed.max(1);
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
        if self.missing(r) {
            return 0.0;
        }
        let rs = self.rm(r);
        let before = rs.integrity;
        if before >= 1.0 || add <= 0.0 {
            return 0.0;
        }
        let after = (before + add).min(1.0);
        rs.integrity = after;
        if after >= 0.9999 {
            rs.integrity = 1.0;
            rs.scar_marks();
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
        // Open stumps bleed on top, and that can kill (`stumpBleedingRate`).
        let stump = self.stump_bleed_rate();
        if stump > 0.0 && !invulnerable {
            self.drain_vitals(stump / max_hp.max(1.0), 0.0);
        }
        for i in 0..10 {
            let r = REGIONS[i];
            let structural = self.is_broken(r) && self.integrity(r) < BROKEN_CLEAR;
            let missing = self.severed[i] != 0;
            let w = &mut self.regions[i].wound;
            w.bleed_seconds = (w.bleed_seconds - 1.0).max(0.0);
            if missing {
                // A stump keeps its dressing: the Java let it decay off after ~100 s and then
                // could never dress it again (JAVA_PHASE2_SPEC 12.5).
                continue;
            }
            w.recovery_seconds = (w.recovery_seconds - 1.0).max(0.0);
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
            if w.severity <= 0.0 && !w.marks.is_empty() {
                self.regions[i].scar_marks();
                self.regions[i].wound.marks.clear();
            }
            self.regions[i].fade_scars();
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
            let bleeding = self.bleed_rate() + self.stump_bleed_rate();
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
            if self.missing(r) {
                if r.is_leg() {
                    leg += 0.15;
                } else {
                    arm += 0.15;
                }
                continue;
            }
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
        let dressable = |r: Region| {
            let w = &self.r(r).wound;
            if self.missing(r) { !w.bandaged } else { w.can_dress() }
        };
        best(REGIONS.iter().copied().filter(|&r| dressable(r)), |r| {
            if self.missing(r) {
                return 100.0;
            }
            let w = &self.r(r).wound;
            w.bleed_seconds + w.severity
        })
    }
    pub fn splint_target(&self) -> Option<Region> {
        best(
            REGIONS.iter().copied().filter(|&r| {
                let w = &self.r(r).wound;
                r.is_limb() && !self.missing(r) && !w.splinted && (self.is_broken(r) || w.fractured)
            }),
            |r| 1.0 + self.r(r).wound.severity,
        )
    }
    /// Dress `r`; a stump dresses its whole assembly.
    pub fn bandage(&mut self, r: Region) {
        let token = self.severed[r.idx()];
        for i in 0..10 {
            if i != r.idx() && (token == 0 || self.severed[i] != token) {
                continue;
            }
            let w = &mut self.regions[i].wound;
            w.bleed_seconds = 0.0;
            w.bandaged = true;
            for m in &mut w.marks {
                m.bleeding = false;
            }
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

impl Body {
    /// What missing parts alone cost, with no pain, breaks or blood: what a Creative or Spectator
    /// player keeps. A body without legs can't walk normally whatever the game mode.
    pub fn amputation_impairment(&self) -> Impairment {
        let count = |rs: &[Region]| rs.iter().filter(|&&r| self.missing(r)).count() as f64;
        let arm = (0.15
            * count(&[Region::LeftUpperArm, Region::LeftForearm, Region::RightUpperArm, Region::RightForearm]))
        .min(0.30);
        let leg = 0.15 * count(&[Region::LeftThigh, Region::LeftShin, Region::RightThigh, Region::RightShin]);
        let unavailable = u8::from(self.missing(Region::LeftThigh)) + u8::from(self.missing(Region::RightThigh));
        let (speed, jump) = match unavailable {
            2 => (-0.75, -0.95),
            1 => (-0.36, -0.50),
            _ => (-leg.min(0.30), 0.0),
        };
        Impairment {
            speed,
            jump,
            attack_speed: -arm,
            mining: -arm,
            attack_damage: 0.0,
            legs_unavailable: unavailable,
        }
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

    #[test]
    fn missing_legs_slow_even_in_creative() {
        let mut b = Body::fresh(1);
        assert_eq!(b.amputation_impairment(), Impairment::default());
        b.sever(Region::LeftThigh, 3);
        b.sever(Region::RightThigh, 5);
        let imp = b.amputation_impairment();
        assert_eq!(imp.legs_unavailable, 2);
        assert!((imp.speed + 0.75).abs() < 1e-9 && (imp.jump + 0.95).abs() < 1e-9);
        assert_eq!(b.stance_drop(), 0.75);
    }
}
