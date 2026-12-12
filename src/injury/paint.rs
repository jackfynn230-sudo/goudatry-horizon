//! Each injured player's overlay texture (`InjuryTraumaMesh` colour tiles, `InjuryScars`,
//! `InjuryPallorLayer`, `InjuryBloodAtlas`; JAVA_VISUALS_SPEC 3.5, 3.7, 7.2, 8): a 128x256 image
//! laid out like the skin at twice its resolution. The top half holds bruises, burns, scabs,
//! mending skin, scars and the pale face; the bottom half holds blood stains. It is drawn on thin
//! shells over the skin's outer layer (Jack's pick: marks show over clothing), and stains over
//! armour where it's worn.
//!
//! Pixels faint enough to look like a dot pattern under cut-out drawing are left clear, and the
//! rest are painted solid with their own shading and alpha: blended where the entity draw blends,
//! solid where it cuts out, never a grid (Jack's play-test, Dec 12: the dithered blood read as one).
//! the same whatever blending the game's entity draw uses, with shader packs too.

use super::body::{Body, MarkKind, REGIONS, Region, Splat, SplatKind};
use super::marks::{self, Patch, Stage};
use super::site::{self, Face, Seeded};
use mod_api::ModelPolygon;
use std::collections::HashMap;

pub const W: usize = 128;
/// Three tiles of the skin's net at twice its size: marks, every stain, and only others' blood
/// (what shows on armour).
pub const H: usize = 384;

/// How a face of a part's base box maps plane space to the skin texture (0..1).
#[derive(Clone, Copy, Debug)]
pub struct FaceMap {
    pub face: Face,
    p00: [f32; 2],
    ds: [f32; 2],
    dt: [f32; 2],
    uv00: [f32; 2],
    uv10: [f32; 2],
    uv01: [f32; 2],
}

impl FaceMap {
    /// From a base box face (vertices right top, left top, left bottom, right bottom).
    pub fn of(p: &ModelPolygon) -> FaceMap {
        let face = Face::from_normal(p.normal);
        let a = p.vertices[1];
        let b = p.vertices[0];
        let d = p.vertices[2];
        let pa = face.plane(a.pos);
        let pb = face.plane(b.pos);
        let pd = face.plane(d.pos);
        FaceMap {
            face,
            p00: [pa[0], pa[1]],
            ds: [pb[0] - pa[0], pb[1] - pa[1]],
            dt: [pd[0] - pa[0], pd[1] - pa[1]],
            uv00: [a.u, a.v],
            uv10: [b.u, b.v],
            uv01: [d.u, d.v],
        }
    }
    fn st(&self, x: f32, y: f32) -> (f32, f32) {
        let q = [x - self.p00[0], y - self.p00[1]];
        let ls = self.ds[0] * self.ds[0] + self.ds[1] * self.ds[1];
        let lt = self.dt[0] * self.dt[0] + self.dt[1] * self.dt[1];
        let s = if ls < 1e-9 { 0.0 } else { (q[0] * self.ds[0] + q[1] * self.ds[1]) / ls };
        let t = if lt < 1e-9 { 0.0 } else { (q[0] * self.dt[0] + q[1] * self.dt[1]) / lt };
        (s, t)
    }
    /// Texture 0..1 of a plane point.
    pub fn uv(&self, x: f32, y: f32) -> [f32; 2] {
        let (s, t) = self.st(x, y);
        [
            self.uv00[0] + (self.uv10[0] - self.uv00[0]) * s + (self.uv01[0] - self.uv00[0]) * t,
            self.uv00[1] + (self.uv10[1] - self.uv00[1]) * s + (self.uv01[1] - self.uv00[1]) * t,
        ]
    }
    /// The face's texel rectangle at overlay resolution: x0, y0, x1, y1.
    pub fn texels(&self) -> [i32; 4] {
        let c = [self.uv00, self.uv10, self.uv01, [self.uv10[0] + self.uv01[0] - self.uv00[0], self.uv10[1] + self.uv01[1] - self.uv00[1]]];
        let xs = c.map(|v| v[0] * W as f32);
        let ys = c.map(|v| v[1] * W as f32);
        [
            xs.iter().copied().fold(f32::MAX, f32::min).round() as i32,
            ys.iter().copied().fold(f32::MAX, f32::min).round() as i32,
            xs.iter().copied().fold(f32::MIN, f32::max).round() as i32,
            ys.iter().copied().fold(f32::MIN, f32::max).round() as i32,
        ]
    }
}

/// Each region's part's face maps.
pub type Faces = HashMap<Region, Vec<FaceMap>>;

fn face_map(faces: &Faces, r: Region, f: Face) -> Option<FaceMap> {
    faces.get(&r)?.iter().find(|m| m.face == f).copied()
}

/// The faintest paint drawn at all (of 255).
pub const SOLID_FROM: f32 = 64.0;

/// Whether a texel of coverage `alpha` (0..255) is drawn.
fn kept(alpha: f32) -> bool {
    alpha >= SOLID_FROM
}

pub struct Canvas {
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { px: vec![0; W * H * 4] }
    }
    /// Paint one texel of `argb` (nothing if it's too faint). `half` 1 is the stain half.
    fn put(&mut self, x: i32, y: i32, argb: u32, half: i32, clip: [i32; 4]) {
        if x < clip[0] || x >= clip[2] || y < clip[1] || y >= clip[3] {
            return;
        }
        if x < 0 || y < 0 || x >= W as i32 || y >= W as i32 {
            return;
        }
        let a = (argb >> 24) as f32;
        if !kept(a) {
            return;
        }
        let k = (((y + half * W as i32) as usize) * W + x as usize) * 4;
        self.px[k] = (argb >> 16) as u8;
        self.px[k + 1] = (argb >> 8) as u8;
        self.px[k + 2] = argb as u8;
        self.px[k + 3] = a as u8;
    }
    pub fn is_empty(&self) -> bool {
        self.px.chunks_exact(4).all(|p| p[3] == 0)
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::new()
    }
}

/// Paint a plane-space rectangle of a face in `argb`.
fn fill_cell(c: &mut Canvas, m: &FaceMap, r: [f32; 4], argb: u32) {
    let a = m.uv(r[0], r[1]);
    let b = m.uv(r[2], r[3]);
    let (x0, x1) = ((a[0].min(b[0]) * W as f32).round() as i32, (a[0].max(b[0]) * W as f32).round() as i32);
    let (y0, y1) = ((a[1].min(b[1]) * W as f32).round() as i32, (a[1].max(b[1]) * W as f32).round() as i32);
    let clip = m.texels();
    for y in y0..y1.max(y0 + 1) {
        for x in x0..x1.max(x0 + 1) {
            c.put(x, y, argb, 0, clip);
        }
    }
}

/// The non-open cells of a mark or scar.
pub fn paint_patch(c: &mut Canvas, faces: &Faces, p: &Patch) {
    let Some(m) = face_map(faces, p.region, p.face) else { return };
    let kind = p.kind.unwrap_or(MarkKind::Slash);
    for cell in p.cells.iter().filter(|c| !c.open) {
        let argb = marks::colour(kind, p.stage, p.level, p.healed, cell.n);
        fill_cell(c, &m, [cell.x, cell.y, cell.x + cell.size, cell.y + cell.size], argb);
    }
}

/// The pale, cold face of blood loss (`InjuryPallorLayer`): 0 none .. 190 grey-white.
pub fn pallor_alpha(blood: f32) -> u8 {
    let p = ((0.85 - blood) / (0.85 - 0.25)).clamp(0.0, 1.0);
    if p < 0.02 {
        return 0;
    }
    (p * p * 150.0 + p * 40.0).round().min(255.0) as u8
}

/// The face's skin tint for blood loss: cold and grey-blue, multiplied into the head's own skin.
pub fn pallor_tint(blood: f32) -> u32 {
    let p = f32::from(pallor_alpha(blood)) / 190.0;
    let mix = |to: f32| ((1.0 - (1.0 - to) * p) * 255.0).round() as u32;
    mix(0.74) << 16 | mix(0.80) << 8 | mix(0.92)
}

/// Dark hollows under the eyes and pale lips once blood loss is serious.
pub fn paint_pallor(c: &mut Canvas, alpha: u8) {
    if alpha < 110 {
        return;
    }
    let a = 255u32 << 24;
    let all = [0, 0, W as i32, W as i32];
    // The head's front is skin (8,8)-(16,16): eyes on row 12, lips on row 14.
    for y in 16..32 {
        for x in 16..32 {
            let (sx, sy) = (x / 2, y / 2);
            let rgb = if sy == 12 && matches!(sx, 9 | 10 | 13 | 14) {
                0x6E_6482
            } else if sy == 14 && (10..=13).contains(&sx) {
                0xB9_B4C8
            } else {
                continue;
            };
            if sy == 12 && y % 2 == 0 {
                // Only the lower half of the eye row: the hollow under the eye, not over it.
                continue;
            }
            c.put(x, y, a | rgb, 0, all);
        }
    }
}

/// Blood's colour now, from wet to dry over two minutes (`InjuryBloodAtlas.java:240-253`).
fn blood_colour(rgb: u32, age: i64, level: u8) -> u32 {
    let wet = 1.0 - (age.max(0) as f32 / 2400.0).min(1.0);
    let k = wet.powf(0.7);
    let (r, g, b) = (((rgb >> 16) & 0xFF) as f32 / 255.0, ((rgb >> 8) & 0xFF) as f32 / 255.0, (rgb & 0xFF) as f32 / 255.0);
    let (fresh, dry) = if rgb == super::body::RED_BLOOD {
        ([0.62, 0.03, 0.045], [0.29, 0.055, 0.04])
    } else {
        ([r * 1.05, g * 1.05, b * 1.05], [r * 0.5 + 0.06, g * 0.5 + 0.03, b * 0.5 + 0.02])
    };
    let mix = |i: usize| ((dry[i] + (fresh[i] - dry[i]) * k).clamp(0.0, 1.0) * 255.0) as u32;
    let alpha = ((0.45 + 0.55 * (f32::from(level) / 8.0).min(1.0)).min(0.96) * 255.0) as u32;
    alpha << 24 | mix(0) << 16 | mix(1) << 8 | mix(2)
}

fn shade(argb: u32, k: f32) -> u32 {
    let f = |s: u32| ((((argb >> s) & 0xFF) as f32 * k).clamp(0.0, 255.0) as u32) << s;
    (argb & 0xFF00_0000) | f(16) | f(8) | f(0)
}

/// Paint one blood patch in texel space on its face (`InjuryBloodAtlas.java:256-336`).
fn paint_splat(c: &mut Canvas, m: &FaceMap, s: &Splat, slim: bool, level: u8, now: i64, tile: i32) {
    let b = site::segment_box(s.region, slim);
    let plane = m.face.plane_box(b);
    let px = plane.0[0] + (plane.1[0] - plane.0[0]) * f32::from(s.site.u) / 255.0;
    let py = plane.0[1] + (plane.1[1] - plane.0[1]) * f32::from(s.site.v) / 255.0;
    let centre = m.uv(px, py).map(|v| v * W as f32);
    let below = m.uv(px, py + 1.0).map(|v| v * W as f32);
    let down = {
        let d = [below[0] - centre[0], below[1] - centre[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if m.face.is_side() && l > 1e-4 { Some([d[0] / l, d[1] / l]) } else { None }
    };
    let clip = m.texels();
    let age = now - s.born;
    let base = blood_colour(s.rgb, age, level);
    let size = f32::from(s.size) / 255.0;
    let mut rng = Seeded::new(i64::from(s.seed));
    let mut dot = |c: &mut Canvas, x: f32, y: f32, r: f32, rng: &mut Seeded| {
        let jitter = 0.86 + 0.28 * rng.f();
        let col = shade(base, jitter);
        let r2 = r * r;
        for yy in (y - r).floor() as i32..=(y + r).ceil() as i32 {
            for xx in (x - r).floor() as i32..=(x + r).ceil() as i32 {
                let (dx, dy) = (xx as f32 + 0.5 - x, yy as f32 + 0.5 - y);
                if dx * dx + dy * dy <= r2 {
                    c.put(xx, yy, col, tile, clip);
                }
            }
        }
    };
    let run = |c: &mut Canvas, x: f32, y: f32, length: f32, width: f32, rng: &mut Seeded, dot: &mut dyn FnMut(&mut Canvas, f32, f32, f32, &mut Seeded)| {
        let Some(d) = down else { return };
        let (mut x, mut y) = (x, y);
        let mut wander = 0.0f32;
        let steps = (length * 2.0).ceil().max(1.0) as i32;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            wander = (wander + rng.gauss() * 0.25).clamp(-5.0, 5.0);
            let w = width * (1.0 - 0.45 * t);
            dot(c, x - d[1] * wander * 0.1, y + d[0] * wander * 0.1, w.max(0.45), rng);
            x += d[0] * 0.5;
            y += d[1] * 0.5;
        }
        dot(c, x, y, width * 1.6, rng);
    };
    match (s.kind, down) {
        (SplatKind::Run, Some(_)) => {
            let creep = 0.3 + 0.7 * (age.max(0) as f32 / 600.0).min(1.0);
            let length = (3.5 + 11.0 * size) * 2.0 * creep;
            let width = if size > 0.65 { 0.95 } else { 0.7 };
            run(c, centre[0], centre[1], length, width, &mut rng, &mut dot);
        }
        (SplatKind::Splash, _) | (SplatKind::Run, None) => {
            let scale = if s.kind == SplatKind::Run { 0.7 } else { 1.0 };
            let r = (1.1 + 2.6 * size * scale) * 2.0;
            let (p1, p2, p3) = (rng.f() * 6.28, rng.f() * 6.28, rng.f() * 6.28);
            let reach = r * 1.4;
            for yy in (centre[1] - reach).floor() as i32..=(centre[1] + reach).ceil() as i32 {
                for xx in (centre[0] - reach).floor() as i32..=(centre[0] + reach).ceil() as i32 {
                    let (dx, dy) = (xx as f32 + 0.5 - centre[0], yy as f32 + 0.5 - centre[1]);
                    let a = dy.atan2(dx);
                    let edge = r * (1.0 + 0.18 * (3.0 * a + p1).sin() + 0.10 * (5.0 * a + p2).sin() + 0.06 * (9.0 * a + p3).sin());
                    if dx * dx + dy * dy <= edge * edge {
                        let jitter = 0.86 + 0.28 * site::hash01(s.seed, 0, xx, yy);
                        c.put(xx, yy, shade(base, jitter), tile, clip);
                    }
                }
            }
            let drops = 2 + rng.below((3.0 + 5.0 * size) as u32);
            for _ in 0..drops {
                let a = rng.f() * 6.28;
                let d = r * rng.range(1.25, 2.45);
                dot(c, centre[0] + a.cos() * d, centre[1] + a.sin() * d, rng.range(0.5, 1.1), &mut rng);
            }
            if down.is_some() {
                let drips = rng.below(2) + u32::from(size > 0.55);
                for _ in 0..drips {
                    let x = centre[0] + rng.range(-r * 0.6, r * 0.6);
                    let length = (3.5 + 11.0 * size * 0.45) * 2.0;
                    run(c, x, centre[1] + r * 0.5, length, 0.7, &mut rng, &mut dot);
                }
            }
        }
        (SplatKind::Spray, _) => {
            let specks = 7 + (24.0 * size) as u32;
            let bias = rng.f() * 6.28;
            let spread = (1.6 + 4.4 * size) * 2.0;
            for k in 0..specks {
                let a = bias + rng.gauss() * 0.9;
                let d = rng.gauss().abs() * spread;
                let (x, y) = (centre[0] + a.cos() * d, centre[1] + a.sin() * d);
                if k % 4 == 0 {
                    for j in 0..3 {
                        dot(c, x + a.cos() * j as f32, y + a.sin() * j as f32, 0.5, &mut rng);
                    }
                } else {
                    dot(c, x, y, rng.range(0.5, 0.9), &mut rng);
                }
            }
        }
        (SplatKind::Smear, _) => {
            let length = (2.5 + 5.0 * size) * 2.0;
            let half = (0.7 + 1.1 * size) * 2.0;
            let a = rng.f() * 6.28;
            let (dx, dy) = (a.cos(), a.sin());
            let steps = (length * 2.0) as i32;
            for k in 0..steps {
                let t = k as f32 / steps.max(1) as f32;
                let fade = 1.0 - 0.7 * t;
                let x = centre[0] + dx * (t - 0.5) * length;
                let y = centre[1] + dy * (t - 0.5) * length;
                for w in -(half.ceil() as i32)..=(half.ceil() as i32) {
                    let (sx, sy) = (x - dy * w as f32, y + dx * w as f32);
                    let streak = site::hash01(s.seed, 1, w, 0);
                    if streak < fade {
                        c.put(sx.floor() as i32, sy.floor() as i32, shade(base, 0.8 + 0.3 * streak), tile, clip);
                    }
                }
            }
        }
    }
}

/// A region that is bloody but has no patches gets a few made up from the player's id.
fn made_up_splats(region: Region, level: u8, uuid: u128, now: i64) -> Vec<Splat> {
    let (hi, lo) = ((uuid >> 64) as i64, uuid as i64);
    let mut rng = Seeded::new(lo ^ hi.wrapping_mul(31) ^ (region.idx() as i64).wrapping_mul(7919));
    (0..1 + level / 5)
        .map(|_| Splat {
            region,
            site: site::Site { face: site::FACES[rng.below(4) as usize], u: (40 + rng.below(176)) as u8, v: (40 + rng.below(176)) as u8 },
            kind: if rng.f() < 0.6 { SplatKind::Splash } else { SplatKind::Smear },
            size: (60 + rng.below(140)) as u8,
            seed: (rng.next_u64() >> 33) as i32,
            rgb: super::body::RED_BLOOD,
            born: now - 6000,
            foreign: false,
        })
        .collect()
}

/// Everything painted for one player. `covered` is the bitmask of regions under armour (their
/// marks don't show), `bare_head` whether the face shows (no helmet).
pub fn paint(body: &Body, faces: &Faces, slim: bool, covered: u16, bare_head: bool, uuid: u128, now: i64) -> Canvas {
    let mut c = Canvas::new();
    if bare_head {
        paint_pallor(&mut c, pallor_alpha(body.blood));
    }
    for r in REGIONS {
        if body.missing(r) || covered & super::body::bit(r) != 0 {
            continue;
        }
        let rs = body.r(r);
        for s in &rs.scars {
            if let Some(p) = marks::scar_patch(r, slim, s) {
                paint_patch(&mut c, faces, &p);
            }
        }
        if rs.wound.bandaged {
            continue;
        }
        for m in &rs.wound.marks {
            if let Some(p) = marks::mark_patch(r, slim, m) {
                if p.stage != Stage::Scar {
                    paint_patch(&mut c, faces, &p);
                }
            }
        }
    }
    let st = &body.stains;
    for r in REGIONS {
        let level = st.levels[r.idx()];
        if level == 0 || body.missing(r) {
            continue;
        }
        let mut splats: Vec<Splat> = st.splats.iter().filter(|s| s.region == r).copied().collect();
        if splats.is_empty() {
            splats = made_up_splats(r, level, uuid, now);
        }
        for s in &splats {
            if let Some(m) = face_map(faces, r, s.site.face) {
                paint_splat(&mut c, &m, s, slim, level, now, 1);
                if s.foreign {
                    paint_splat(&mut c, &m, s, slim, level, now, 2);
                }
            }
        }
        if matches!(r, Region::RightForearm | Region::LeftForearm) {
            // The coat is from punches: someone else's blood.
            paint_fist_coat(&mut c, faces, r, slim, level, &splats, now, 1);
            paint_fist_coat(&mut c, faces, r, slim, level, &splats, now, 2);
        }
    }
    c
}

/// Punching something that bleeds coats the fist all the way round: a ragged band on all four
/// sides of the hand end and the knuckles themselves, climbing the forearm with every bloody
/// punch (a splat stays on its own face, so the coat is what wraps the corners).
fn paint_fist_coat(c: &mut Canvas, faces: &Faces, r: Region, slim: bool, level: u8, splats: &[Splat], now: i64, tile: i32) {
    // Each bare-fisted hit on a bleeder leaves one smear at the hand end.
    let punches: Vec<&Splat> = splats.iter().filter(|s| s.kind == SplatKind::Smear && s.site.v >= 190).collect();
    let Some(newest) = punches.iter().max_by_key(|s| s.born) else { return };
    let depth = (1.0 + 0.6 * punches.len() as f32 + 0.15 * f32::from(level)).min(4.5);
    let base = blood_colour(newest.rgb, now - newest.born, level);
    let seed = newest.seed;
    let b = site::segment_box(r, slim);
    for (fi, face) in [Face::Front, Face::Back, Face::NegX, Face::PosX, Face::Bottom].into_iter().enumerate() {
        let Some(m) = face_map(faces, r, face) else { continue };
        let plane = face.plane_box(b);
        let clip = m.texels();
        let (x0, x1) = (plane.0[0], plane.1[0]);
        let (y0, y1) = (plane.0[1], plane.1[1]);
        let step = 0.25;
        let mut x = x0;
        let mut col = 0;
        while x < x1 {
            // A ragged top edge per column, with the odd drip running higher.
            let n = site::hash01(seed, fi as i32, col / 2, 0);
            let drip = site::hash01(seed, fi as i32 + 7, col / 2, 1);
            let reach = if face == Face::Bottom {
                y1 - y0
            } else {
                depth * (0.7 + 0.4 * n) + if drip > 0.88 { 1.2 * drip } else { 0.0 }
            };
            let top = if face == Face::Bottom { y0 } else { (y1 - reach).max(y0) };
            let mut y = top;
            let mut row = 0;
            while y < y1 {
                let uv = m.uv(x + step / 2.0, y + step / 2.0);
                let (px, py) = ((uv[0] * W as f32).floor() as i32, (uv[1] * W as f32).floor() as i32);
                // Thinner towards the top edge.
                let thin = if face == Face::Bottom { 0.0 } else { ((y - top) / reach.max(0.01)).clamp(0.0, 1.0) };
                let speck = site::hash01(seed, fi as i32 + 13, px, py);
                if speck < 0.55 + 0.45 * thin {
                    c.put(px, py, shade(base, 0.82 + 0.3 * site::hash01(seed, 3, px, py)), tile, clip);
                }
                y += step;
                row += 1;
            }
            let _ = row;
            x += step;
            col += 1;
        }
    }
}

/// What the painting depends on, to repaint only on a change: marks, scars, stains (and their
/// drying and creeping while fresh), the pale face, armour and arm width.
pub fn key(body: &Body, slim: bool, covered: u16, bare_head: bool, now: i64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (slim, covered, bare_head, pallor_alpha(body.blood) / 6).hash(&mut h);
    for r in REGIONS {
        let rs = body.r(r);
        (body.missing(r), rs.wound.bandaged).hash(&mut h);
        for m in &rs.wound.marks {
            (m.kind as u8, m.site, m.level(), m.peak_level(), m.bleeding, m.seed).hash(&mut h);
        }
        for s in &rs.scars {
            (s.kind as u8, s.site, super::body::quantize(s.severity), s.seed).hash(&mut h);
        }
    }
    body.stains.levels.hash(&mut h);
    let mut fresh = false;
    for s in &body.stains.splats {
        (s.region.idx(), s.site, s.kind as u8, s.size, s.seed, s.rgb, s.born).hash(&mut h);
        fresh |= now - s.born < 2400;
    }
    if fresh {
        // Drying and creeping: repaint once a second while any patch is fresh.
        (now / 20).hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_paint_is_left_clear_and_the_rest_is_solid() {
        let mut c = Canvas::new();
        let all = [0, 0, W as i32, W as i32];
        c.put(0, 0, 0x20_FF0000, 0, all);
        c.put(1, 0, 0xC0_FF0000, 0, all);
        assert_eq!(c.px[3], 0);
        assert_eq!(&c.px[4..8], &[255, 0, 0, 0xC0]);
    }

    #[test]
    fn pallor_cools_the_skin() {
        assert_eq!(pallor_tint(1.0), 0xFF_FFFF);
        let t = pallor_tint(0.1);
        assert!((t >> 16) & 0xFF < t & 0xFF, "redder than blue: {t:06x}");
    }

    #[test]
    fn pallor_grows_with_blood_loss() {
        assert_eq!(pallor_alpha(1.0), 0);
        assert!(pallor_alpha(0.5) > 0);
        assert_eq!(pallor_alpha(0.1), 190);
    }
}
