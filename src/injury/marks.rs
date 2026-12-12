//! The shapes of wounds on a body part (`InjuryTraumaMesh`, `InjuryWoundMesh.cells`;
//! JAVA_VISUALS_SPEC 3-4): each typed mark becomes a patch of half-pixel cells on its face, some
//! cut open (skin removed, tissue showing), the rest coloured by kind and healing stage. Pure maths:
//! the same body gives the same cells on every client.

use super::body::{Mark, MarkKind, Region, Scar, Wound};
use super::site::{self, Aabb, Face, Site, noise};

pub const CELL: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Fresh,
    Clotted,
    Scab,
    Mending,
    Scar,
}

pub fn stage_of(m: &Mark) -> Stage {
    if m.bleeding {
        return Stage::Fresh;
    }
    let h = m.healed();
    if h < 0.22 {
        Stage::Clotted
    } else if h < 0.60 {
        Stage::Scab
    } else {
        Stage::Mending
    }
}

/// One cell of a patch, in its face's plane space (`Face::plane`), `size` square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// How far from the patch centre, 0 at the centre, 1 at its edge.
    pub d: f32,
    /// The cell's noise 0..1.
    pub n: f32,
    pub open: bool,
}

/// A mark (or scar, or the untyped wound) laid out on its face.
#[derive(Clone, Debug)]
pub struct Patch {
    pub region: Region,
    pub face: Face,
    /// The segment box in the face's plane space; its min z is the skin's surface.
    pub plane: Aabb,
    pub kind: Option<MarkKind>,
    pub stage: Stage,
    pub level: u8,
    pub healed: f32,
    pub seed: i32,
    pub bleeding: bool,
    /// How deep its openings go, in pixels.
    pub depth: f32,
    /// 1..3: deep wounds show bone, ribs and organs.
    pub tier: u8,
    pub centre: [f32; 2],
    pub cells: Vec<Cell>,
}

impl Patch {
    pub fn front(&self) -> f32 {
        self.plane.0[2]
    }
    pub fn openings(&self) -> impl Iterator<Item = &Cell> {
        self.cells.iter().filter(|c| c.open)
    }
    /// The bounds of its cells, x0 y0 x1 y1.
    pub fn bounds(&self) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for c in &self.cells {
            b[0] = b[0].min(c.x);
            b[1] = b[1].min(c.y);
            b[2] = b[2].max(c.x + c.size);
            b[3] = b[3].max(c.y + c.size);
        }
        b
    }
}

fn cuts_skin(kind: MarkKind, s: f32) -> bool {
    match kind {
        MarkKind::Slash | MarkKind::Puncture => true,
        MarkKind::Blast => s >= 0.26,
        MarkKind::Burn => s >= 0.60,
        MarkKind::Bruise => false,
    }
}

/// Lay a mark out (`InjuryTraumaMesh.java:90-163`). `severity` and `level` are the quantized ones.
#[allow(clippy::too_many_arguments)]
pub fn layout(
    region: Region,
    slim: bool,
    kind: MarkKind,
    stage: Stage,
    level: u8,
    healed: f32,
    seed: i32,
    at: Site,
    bleeding: bool,
) -> Option<Patch> {
    let b = site::segment_box(region, slim);
    let size_of = |k: usize| b.1[k] - b.0[k];
    if size_of(0).min(size_of(1)).min(size_of(2)) < 1.5 {
        return None;
    }
    // The inner elbow or knee faces aren't skin: such marks go on the front.
    let mut face = at.face;
    if (face == Face::Top && site::is_lower(region)) || (face == Face::Bottom && site::joint_y(region).is_some() && !site::is_lower(region)) {
        face = Face::Front;
    }
    let plane = face.plane_box(b);
    let (w, h) = (plane.1[0] - plane.0[0], plane.1[1] - plane.0[1]);
    let s = f32::from(level) / 12.0;
    let cx = (plane.0[0] + w * f32::from(at.u) / 255.0).clamp(plane.0[0] + 0.55, plane.1[0] - 0.55);
    let cy = (plane.0[1] + h * f32::from(at.v) / 255.0).clamp(plane.0[1] + 0.55, plane.1[1] - 0.55);
    let size = s.sqrt();
    let torso_depth = if region == Region::Torso { ((s - 0.38) / 0.46).clamp(0.0, 1.0) } else { 0.0 };
    let (mut rx, mut ry) = match kind {
        MarkKind::Slash => (w * (0.12 + 0.29 * size), h * (0.035 + 0.10 * size + 0.22 * torso_depth)),
        MarkKind::Puncture => (w * (0.05 + 0.15 * size), h * (0.04 + 0.13 * size)),
        MarkKind::Bruise => (w * (0.11 + 0.24 * size), h * (0.10 + 0.23 * size)),
        MarkKind::Blast | MarkKind::Burn => (w * (0.14 + 0.31 * size), h * (0.12 + 0.26 * size)),
    };
    match stage {
        Stage::Scar if kind == MarkKind::Slash => ry = h * (0.02 + 0.035 * size),
        Stage::Scar => {
            rx *= 0.78;
            ry *= 0.78;
        }
        Stage::Scab => {
            rx *= 0.96;
            ry *= 0.96;
        }
        Stage::Mending => {
            rx *= 0.88;
            ry *= 0.88;
        }
        _ => {}
    }
    let angle = if kind == MarkKind::Slash { 0.30 + (noise(seed, 6) - 0.5) * 1.6 } else { 0.0 };
    let (sin, cos) = angle.sin_cos();
    let tier = if level <= 4 { 1 } else if level <= 8 { 2 } else { 3 };
    let zsize = plane.1[2] - plane.0[2];
    let pierce = if kind == MarkKind::Puncture { 0.80 } else { 0.60 + 0.20 * torso_depth };
    let mut depth = (zsize * (0.035 + s * pierce).min(0.74)).min(3.9);
    if stage == Stage::Clotted {
        depth *= 0.7;
    }
    let opens = |d: f32, n: f32| -> bool {
        if !matches!(stage, Stage::Fresh | Stage::Clotted) || !cuts_skin(kind, s) {
            return false;
        }
        if stage == Stage::Clotted && d > 0.75 {
            return false;
        }
        match kind {
            MarkKind::Blast => d < 0.52 && n < 0.62,
            MarkKind::Burn => d < 0.60 && n < 0.48,
            _ => true,
        }
    };
    let start = |lo: f32| ((lo + 0.12) * 2.0).ceil() / 2.0;
    let mut cells = Vec::new();
    let mut py = start(plane.0[1]);
    while py + CELL < plane.1[1] - 0.10 {
        let mut px = start(plane.0[0]);
        while px + CELL < plane.1[0] - 0.10 {
            let (dx, dy) = (px + 0.25 - cx, py + 0.25 - cy);
            let hh = (dx * cos + dy * sin) / rx.max(0.22);
            let vv = (dy * cos - dx * sin) / ry.max(0.18);
            let d = hh * hh + vv * vv;
            let n = noise(seed, ((px * 2.0).round() as i32).wrapping_mul(7349).wrapping_add(((py * 2.0).round() as i32).wrapping_mul(19391)));
            if d * (0.74 + 0.59 * n) <= 1.0 {
                cells.push(Cell { x: px, y: py, size: CELL, d, n, open: opens(d, n) });
            }
            px += CELL;
        }
        py += CELL;
    }
    if cells.is_empty() {
        let x = ((cx * 2.0).floor() / 2.0).clamp(plane.0[0], plane.1[0] - CELL);
        let y = ((cy * 2.0).floor() / 2.0).clamp(plane.0[1], plane.1[1] - CELL);
        cells.push(Cell { x, y, size: CELL, d: 0.0, n: 0.5, open: opens(0.0, 0.5) });
    }
    Some(Patch {
        region,
        face,
        plane,
        kind: Some(kind),
        stage,
        level,
        healed,
        seed,
        bleeding,
        depth,
        tier,
        centre: [cx, cy],
        cells,
    })
}

pub fn mark_patch(region: Region, slim: bool, m: &Mark) -> Option<Patch> {
    layout(region, slim, m.kind, stage_of(m), m.level(), m.healed(), m.seed, m.site, m.bleeding)
}

pub fn scar_patch(region: Region, slim: bool, s: &Scar) -> Option<Patch> {
    let level = super::body::quantize(s.severity);
    if level == 0 {
        return None;
    }
    layout(region, slim, s.kind, Stage::Scar, level, 1.0, s.seed, s.site, false)
}

/// An open wound with no typed marks (`InjuryWoundMesh.cells`, JAVA_VISUALS_SPEC 4): an ellipse of
/// whole-pixel openings on the front, keeping a one-pixel frame of skin.
pub fn generic_patch(region: Region, slim: bool, w: &Wound) -> Option<Patch> {
    if !w.open || w.bandaged || w.severity <= 0.0 {
        return None;
    }
    let level = ((w.severity * 3.0).ceil() as i32).clamp(1, 3) as u8;
    let b = site::segment_box(region, slim);
    let plane = Face::Front.plane_box(b);
    let (x0, y0, x1, y1) = (plane.0[0], plane.0[1], plane.1[0], plane.1[1]);
    let (width, height) = (x1 - x0, y1 - y0);
    let variant = w.visual_seed;
    let cx = (x0 + x1) / 2.0 + (noise(variant, 11) - 0.5) * 2.0 * (width * 0.16 - 0.2).max(0.0);
    let cy = (y0 + y1) / 2.0 + (noise(variant, 29) - 0.5) * 2.0 * (height * 0.2 - 0.2).max(0.0);
    let l = f32::from(level);
    let rx = width * (0.16 + 0.06 * l);
    let ry = height * (0.12 + 0.06 * l);
    let mut cells = Vec::new();
    let mut y = y0 + 1.0;
    while y + 1.0 <= y1 - 1.0 + 1e-4 {
        let mut x = x0 + 1.0;
        while x + 1.0 <= x1 - 1.0 + 1e-4 {
            let (dx, dy) = ((x + 0.5 - cx) / rx, (y + 0.5 - cy) / ry);
            let n = noise(variant, (x as i32).wrapping_mul(7349).wrapping_add((y as i32).wrapping_mul(19391)));
            let d = dx * dx + dy * dy;
            if d * (0.82 + 0.30 * n) <= 1.0 {
                cells.push(Cell { x, y, size: 1.0, d, n, open: true });
            }
            x += 1.0;
        }
        y += 1.0;
    }
    if cells.is_empty() {
        return None;
    }
    let depth = ((plane.1[2] - plane.0[2]) * 0.4).min(0.35 + 0.25 * l);
    Some(Patch {
        region,
        face: Face::Front,
        plane,
        kind: None,
        stage: Stage::Fresh,
        level: level * 4,
        healed: 0.0,
        seed: variant,
        bleeding: w.bleeding(),
        depth,
        tier: level,
        centre: [cx, cy],
        cells,
    })
}

/// A dressing's pad and blot when the wound has no mark to put them on.
pub fn default_dressing(region: Region, slim: bool) -> Option<Patch> {
    layout(region, slim, MarkKind::Slash, Stage::Clotted, 3, 0.0, 77, Site { face: Face::Front, u: 128, v: 128 }, false)
}

/// The colour of a cell that isn't open (`InjuryTraumaMesh.color`, `:419-459`), 0xAARRGGBB.
pub fn colour(kind: MarkKind, stage: Stage, level: u8, healed: f32, n: f32) -> u32 {
    let pick = |cut: f32, a: u32, b: u32| if n > cut { a } else { b };
    match stage {
        Stage::Scar => match kind {
            MarkKind::Burn => pick(0.5, 0x58EE_D0C4, 0x40D9_AEA2),
            _ => pick(0.7, 0x48E6_BDB2, 0x5CF2_D8CE),
        },
        Stage::Mending => pick(0.5, 0x8CDC_8E88, 0x78E8_A6A0),
        Stage::Scab => match kind {
            MarkKind::Burn => pick(0.6, 0xF22E_1E18, 0xEE4A_2E22),
            _ => {
                if n > 0.66 {
                    0xF039_2216
                } else if n > 0.3 {
                    0xF058_3524
                } else {
                    0xEC6E_4630
                }
            }
        },
        Stage::Clotted if !(kind == MarkKind::Burn || (kind == MarkKind::Blast && level < 4)) && kind != MarkKind::Bruise => {
            pick(0.6, 0xE040_111A, 0xD856_1A1F)
        }
        _ => match kind {
            MarkKind::Bruise => {
                if healed < 0.25 {
                    if level < 4 {
                        0x6583_4983
                    } else if level < 8 {
                        0xA46A_356A
                    } else {
                        pick(0.54, 0xD446_274E, 0xD666_3556)
                    }
                } else if healed < 0.55 {
                    if level < 4 { 0x6058_4A86 } else { pick(0.5, 0xA046_3A7C, 0x9456_4884) }
                } else if healed < 0.80 {
                    if level < 4 { 0x5082_8C46 } else { pick(0.5, 0x8078_8A40, 0x748C_9248) }
                } else {
                    0x48B8_A848
                }
            }
            MarkKind::Burn => {
                if level <= 4 {
                    pick(0.5, 0xA9D8_5B47, 0x9FBA_3732)
                } else if level <= 8 {
                    pick(0.64, 0xF5DF_9876, 0xDCB3_4A34)
                } else if n > 0.72 {
                    0xFF85_2F31
                } else if n > 0.40 {
                    0xEF49_2F32
                } else {
                    0xF331_2529
                }
            }
            MarkKind::Blast => pick(0.57, 0xB198_4A3C, 0xCE80_2F32),
            MarkKind::Slash | MarkKind::Puncture => 0xB88A_2836,
        },
    }
}

/// How far a cell stands up off the skin (`:405-417`): scabs, blisters, char, swelling.
pub fn rise(kind: MarkKind, stage: Stage, level: u8, healed: f32, n: f32) -> f32 {
    match stage {
        Stage::Scab if n > 0.62 => {
            if kind == MarkKind::Burn { 0.04 } else { 0.055 }
        }
        Stage::Scab | Stage::Mending | Stage::Scar => 0.0,
        _ if kind == MarkKind::Burn && level >= 5 && n > 0.64 => 0.08 + 0.29 * n,
        _ if kind == MarkKind::Bruise && level >= 7 && healed < 0.25 && n > 0.33 => 0.045 * f32::from(level),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_slash_cuts_open_and_a_bruise_never_does() {
        let at = Site { face: Face::Front, u: 128, v: 128 };
        let slash = layout(Region::LeftThigh, false, MarkKind::Slash, Stage::Fresh, 8, 0.0, 4242, at, true).unwrap();
        assert!(slash.openings().count() > 0);
        assert!(slash.depth > 0.0);
        let bruise = layout(Region::LeftThigh, false, MarkKind::Bruise, Stage::Fresh, 8, 0.0, 4242, at, false).unwrap();
        assert!(bruise.cells.len() > 2);
        assert_eq!(bruise.openings().count(), 0);
    }

    #[test]
    fn a_scab_has_no_openings() {
        let at = Site { face: Face::PosX, u: 100, v: 60 };
        let p = layout(Region::Torso, false, MarkKind::Slash, Stage::Scab, 6, 0.4, 9, at, false).unwrap();
        assert_eq!(p.openings().count(), 0);
        assert!(p.cells.iter().all(|c| c.x >= p.plane.0[0] && c.x + c.size <= p.plane.1[0]));
    }

    #[test]
    fn the_generic_wound_keeps_a_frame() {
        let w = Wound { severity: 0.9, open: true, visual_seed: 31337, ..Wound::default() };
        let p = generic_patch(Region::Torso, false, &w).unwrap();
        assert!(p.cells.iter().all(|c| c.x >= p.plane.0[0] + 1.0 && c.x + 1.0 <= p.plane.1[0] - 1.0 + 1e-4));
    }
}
