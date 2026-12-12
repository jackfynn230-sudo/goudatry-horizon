//! Our own body-part meshes (`InjuryWoundMesh`, `InjuryCubeClipper`, `LimpLimbGeometry`;
//! JAVA_VISUALS_SPEC 3.3-3.4, 5.3): a vanilla part's faces with half-pixel holes cut where wounds
//! are open, rim walls down through the outer layer, the tissue inside (muscle floor and walls,
//! bone, ribs, organs), and the elbow or knee bent. Every face stays a quad of the part's own
//! texture, so it draws as a `ModelPart` in the player's real skin.

use super::site::{Face, FACES};
use mod_api::{ModelPolygon, ModelVertex};
use std::collections::{HashMap, HashSet};

/// A rectangle in a face's plane space: x0, y0, x1, y1.
pub type Rect = [f32; 4];

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// A quad from four corners in winding order, its texture `uv` rectangle (u0, v0, u1, v1, 0..1)
/// laid over them as vanilla lays a face's (right top, left top, left bottom, right bottom), its
/// winding turned to face `normal`.
pub fn quad(corners: [[f32; 3]; 4], uv: [f32; 4], normal: [f32; 3]) -> ModelPolygon {
    let [u0, v0, u1, v1] = uv;
    let tex = [(u1, v0), (u0, v0), (u0, v1), (u1, v1)];
    let mut vertices = std::array::from_fn(|k| ModelVertex::new(corners[k], tex[k].0, tex[k].1));
    let n = cross(sub3(corners[1], corners[0]), sub3(corners[2], corners[0]));
    if dot(n, normal) < 0.0 {
        vertices.swap(0, 1);
        vertices.swap(2, 3);
    }
    ModelPolygon::new(vertices, normal)
}

/// A quad lying in `face`'s plane space (x0..x1 by y0..y1 at depth z), facing out of the part
/// (or into it with `inward`), mapped back to the model.
pub fn plane_quad(face: Face, r: Rect, z: f32, uv: [f32; 4], inward: bool) -> ModelPolygon {
    let [x0, y0, x1, y1] = r;
    let corners = [[x1, y0, z], [x0, y0, z], [x0, y1, z], [x1, y1, z]].map(|p| face.model(p));
    let n = face.model([0.0, 0.0, if inward { 1.0 } else { -1.0 }]);
    quad(corners, uv, n)
}

/// A wall in plane space along one edge of a cell, from depth `za` to `zb`, facing `towards`
/// (a plane-space direction).
pub fn plane_wall(face: Face, a: [f32; 2], b: [f32; 2], za: f32, zb: f32, uv: [f32; 4], towards: [f32; 3]) -> ModelPolygon {
    let corners = [[b[0], b[1], za], [a[0], a[1], za], [a[0], a[1], zb], [b[0], b[1], zb]].map(|p| face.model(p));
    quad(corners, uv, face.model(towards))
}

/// The six faces of a box (model space), each showing the whole `uv` rectangle.
pub fn cube(min: [f32; 3], max: [f32; 3], uv: [f32; 4], out: &mut Vec<ModelPolygon>) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let c = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    let faces: [([usize; 4], [f32; 3]); 6] = [
        ([5, 4, 0, 1], [0.0, -1.0, 0.0]),
        ([2, 3, 7, 6], [0.0, 1.0, 0.0]),
        ([0, 4, 7, 3], [-1.0, 0.0, 0.0]),
        ([1, 0, 3, 2], [0.0, 0.0, -1.0]),
        ([5, 1, 2, 6], [1.0, 0.0, 0.0]),
        ([4, 5, 6, 7], [0.0, 0.0, 1.0]),
    ];
    for (k, n) in faces {
        out.push(quad(k.map(|i| c[i]), uv, n));
    }
}

/// A box given in a face's plane space.
pub fn plane_cube(face: Face, min: [f32; 3], max: [f32; 3], uv: [f32; 4], out: &mut Vec<ModelPolygon>) {
    let a = face.model(min);
    let b = face.model(max);
    cube([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])], [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])], uv, out);
}

/// How a polygon spans a parameter square: corner a = left top (s 0, t 0), b = right top, d =
/// left bottom.
struct Param {
    a: ModelVertex,
    b: ModelVertex,
    c: ModelVertex,
    d: ModelVertex,
}

impl Param {
    fn of(p: &ModelPolygon) -> Param {
        // Vertices: right top, left top, left bottom, right bottom.
        Param { a: p.vertices[1], b: p.vertices[0], c: p.vertices[3], d: p.vertices[2] }
    }
    fn at(&self, s: f32, t: f32) -> ModelVertex {
        let top = lerp3(self.a.pos, self.b.pos, s);
        let bot = lerp3(self.d.pos, self.c.pos, s);
        let tu = self.a.u + (self.b.u - self.a.u) * s;
        let tv = self.a.v + (self.b.v - self.a.v) * s;
        let bu = self.d.u + (self.c.u - self.d.u) * s;
        let bv = self.d.v + (self.c.v - self.d.v) * s;
        ModelVertex::new(lerp3(top, bot, t), tu + (bu - tu) * t, tv + (bv - tv) * t)
    }
    fn piece(&self, s0: f32, s1: f32, t0: f32, t1: f32, normal: [f32; 3]) -> ModelPolygon {
        ModelPolygon::new([self.at(s1, t0), self.at(s0, t0), self.at(s0, t1), self.at(s1, t1)], normal)
    }
    /// Plane-space x/y of the parameter point, for a polygon on `face`.
    fn plane_xy(&self, face: Face, s: f32, t: f32) -> [f32; 2] {
        let p = face.plane(self.at(s, t).pos);
        [p[0], p[1]]
    }
}

/// What to do to a part's faces.
#[derive(Default, Clone)]
pub struct Cut<'a> {
    /// Cells to remove, per face, in plane space.
    pub holes: Option<&'a HashMap<Face, Vec<Rect>>>,
    /// The skin's surface per face (plane z): only faces at or outside it are cut.
    pub front: Option<&'a HashMap<Face, f32>>,
    /// Model y lines to split side faces at (for a smooth bend).
    pub split_y: &'a [f32],
    /// Keep only what lies between these model y values.
    pub keep_y: Option<(f32, f32)>,
    /// Add skin-textured walls down from cut faces to the skin's surface (the outer layer).
    pub rims: bool,
}

/// Cut a part's faces: holes, splits and a kept band of y. Returns the new faces.
pub fn cut(polys: &[ModelPolygon], how: &Cut<'_>) -> Vec<ModelPolygon> {
    let mut out = Vec::with_capacity(polys.len() * 2);
    for p in polys {
        let face = Face::from_normal(p.normal);
        let par = Param::of(p);
        let pz = face.plane(p.vertices[0].pos)[2];
        let front = how.front.and_then(|f| f.get(&face).copied());
        let holes: &[Rect] = match (how.holes.and_then(|h| h.get(&face)), front) {
            (Some(h), Some(fz)) if pz <= fz + 0.01 => h,
            _ => &[],
        };
        // Parameter breakpoints.
        let p00 = par.plane_xy(face, 0.0, 0.0);
        let p10 = par.plane_xy(face, 1.0, 0.0);
        let p01 = par.plane_xy(face, 0.0, 1.0);
        let ds = [p10[0] - p00[0], p10[1] - p00[1]];
        let dt = [p01[0] - p00[0], p01[1] - p00[1]];
        let to_s = |x: f32, y: f32| -> f32 {
            let l = ds[0] * ds[0] + ds[1] * ds[1];
            if l < 1e-9 { 0.0 } else { ((x - p00[0]) * ds[0] + (y - p00[1]) * ds[1]) / l }
        };
        let to_t = |x: f32, y: f32| -> f32 {
            let l = dt[0] * dt[0] + dt[1] * dt[1];
            if l < 1e-9 { 0.0 } else { ((x - p00[0]) * dt[0] + (y - p00[1]) * dt[1]) / l }
        };
        let mut ss = vec![0.0f32, 1.0];
        let mut ts = vec![0.0f32, 1.0];
        let mut hole_st: Vec<[f32; 4]> = Vec::new();
        for h in holes {
            let (sa, sb) = (to_s(h[0], h[1]), to_s(h[2], h[3]));
            let (ta, tb) = (to_t(h[0], h[1]), to_t(h[2], h[3]));
            let r = [sa.min(sb), ta.min(tb), sa.max(sb), ta.max(tb)];
            if r[2] <= 0.0 || r[0] >= 1.0 || r[3] <= 0.0 || r[1] >= 1.0 {
                continue;
            }
            ss.extend([r[0], r[2]]);
            ts.extend([r[1], r[3]]);
            hole_st.push(r);
        }
        // Model y runs along s or t on a side face: split there, and crop to the kept band.
        let model_y = |s: f32, t: f32| par.at(s, t).pos[1];
        let y_on_s = (model_y(1.0, 0.0) - model_y(0.0, 0.0)).abs() > 1e-4;
        let y_on_t = (model_y(0.0, 1.0) - model_y(0.0, 0.0)).abs() > 1e-4;
        let mut ys: Vec<f32> = how.split_y.to_vec();
        if let Some((a, b)) = how.keep_y {
            ys.extend([a, b]);
        }
        for y in ys {
            if y_on_s {
                let (y0, y1) = (model_y(0.0, 0.0), model_y(1.0, 0.0));
                ss.push((y - y0) / (y1 - y0));
            } else if y_on_t {
                let (y0, y1) = (model_y(0.0, 0.0), model_y(0.0, 1.0));
                ts.push((y - y0) / (y1 - y0));
            }
        }
        let clean = |v: &mut Vec<f32>| {
            v.retain(|x| (0.0..=1.0).contains(x));
            v.sort_by(f32::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
        };
        clean(&mut ss);
        clean(&mut ts);
        if ss.len() == 2 && ts.len() == 2 && hole_st.is_empty() {
            if let Some((ya, yb)) = how.keep_y {
                let lo = p.vertices.iter().map(|v| v.pos[1]).fold(f32::MAX, f32::min);
                let hi = p.vertices.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
                if lo < ya - 1e-4 || hi > yb + 1e-4 {
                    continue;
                }
            }
            out.push(*p);
            continue;
        }
        let kept = |s0: f32, s1: f32, t0: f32, t1: f32| -> bool {
            let (sm, tm) = ((s0 + s1) / 2.0, (t0 + t1) / 2.0);
            if hole_st.iter().any(|h| sm > h[0] && sm < h[2] && tm > h[1] && tm < h[3]) {
                return false;
            }
            if let Some((ya, yb)) = how.keep_y {
                let y = model_y(sm, tm);
                if y < ya - 1e-4 || y > yb + 1e-4 {
                    return false;
                }
            }
            true
        };
        for tw in ts.windows(2) {
            let (t0, t1) = (tw[0], tw[1]);
            let mut run: Option<f32> = None;
            for (k, sw) in ss.windows(2).enumerate() {
                let (s0, s1) = (sw[0], sw[1]);
                let keep = kept(s0, s1, t0, t1);
                match (keep, run) {
                    (true, None) => run = Some(s0),
                    (false, Some(start)) => {
                        out.push(par.piece(start, s0, t0, t1, p.normal));
                        run = None;
                    }
                    _ => {}
                }
                if k == ss.len() - 2 {
                    if let Some(start) = run.take() {
                        out.push(par.piece(start, s1, t0, t1, p.normal));
                    }
                }
            }
        }
        // Walls from this (outer) face down to the skin's surface round each hole, in the
        // face's own texture at the hole's edge.
        if how.rims && !hole_st.is_empty() {
            if let Some(fz) = front {
                if pz < fz - 0.01 {
                    rims(face, &par, holes, pz, fz, &mut out);
                }
            }
        }
    }
    out
}

/// Rim walls round the union of `holes` on an outer face at depth `pz`, down to `fz`.
fn rims(face: Face, par: &Param, holes: &[Rect], pz: f32, fz: f32, out: &mut Vec<ModelPolygon>) {
    let set: HashSet<(i32, i32)> = holes.iter().map(|h| ((h[0] * 2.0).round() as i32, (h[1] * 2.0).round() as i32)).collect();
    let p00 = par.plane_xy(face, 0.0, 0.0);
    let p10 = par.plane_xy(face, 1.0, 0.0);
    let p01 = par.plane_xy(face, 0.0, 1.0);
    let span = |a: f32, b: f32, v: f32| if (b - a).abs() < 1e-9 { 0.0 } else { (v - a) / (b - a) };
    let uv_at = |x: f32, y: f32| -> Option<(f32, f32)> {
        // Only where this face actually is.
        let (s, t) = if (p10[0] - p00[0]).abs() > 1e-6 {
            (span(p00[0], p10[0], x), span(p00[1], p01[1], y))
        } else {
            (span(p00[1], p10[1], y), span(p00[0], p01[0], x))
        };
        ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then(|| {
            let v = par.at(s, t);
            (v.u, v.v)
        })
    };
    for h in holes {
        let (ix, iy) = ((h[0] * 2.0).round() as i32, (h[1] * 2.0).round() as i32);
        let step = ((h[2] - h[0]) * 2.0).round().max(1.0) as i32;
        let edges = [
            ((ix - step, iy), [h[0], h[1]], [h[0], h[3]], [1.0, 0.0, 0.0]),
            ((ix + step, iy), [h[2], h[3]], [h[2], h[1]], [-1.0, 0.0, 0.0]),
            ((ix, iy - step), [h[2], h[1]], [h[0], h[1]], [0.0, 1.0, 0.0]),
            ((ix, iy + step), [h[0], h[3]], [h[2], h[3]], [0.0, -1.0, 0.0]),
        ];
        for (nb, a, b, towards) in edges {
            if set.contains(&nb) {
                continue;
            }
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let Some((u, v)) = uv_at(mid[0], mid[1]) else { continue };
            out.push(plane_wall(face, a, b, pz, fz, [u, v, u + 1e-4, v + 1e-4], towards));
        }
    }
}

/// Bend everything below a joint about the x axis (`LimpLimbGeometry.Bend`): no change above
/// `joint - 1`, the full `angle` (radians) from `joint + 1`, a smooth step between.
pub fn bend(polys: &mut [ModelPolygon], joint: f32, angle: f32) {
    if angle.abs() < 0.002 {
        return;
    }
    let at = |y: f32| -> f32 {
        let t = ((y - joint + 1.0) / 2.0).clamp(0.0, 1.0);
        angle * t * t * (3.0 - 2.0 * t)
    };
    for p in polys {
        let mean = p.vertices.iter().map(|v| v.pos[1]).sum::<f32>() / 4.0;
        for v in &mut p.vertices {
            let [x, y, z] = v.pos;
            let a = at(y);
            if a == 0.0 {
                continue;
            }
            let (s, c) = a.sin_cos();
            let dy = y - joint;
            v.pos = [x, joint + dy * c - z * s, dy * s + z * c];
        }
        let a = at(mean);
        if a != 0.0 {
            let (s, c) = a.sin_cos();
            let [nx, ny, nz] = p.normal;
            p.normal = [nx, ny * c - nz * s, ny * s + nz * c];
        }
    }
}

/// The y lines a bend at `joint` is split at.
pub fn bend_lines(joint: f32) -> [f32; 5] {
    [joint - 1.0, joint - 0.5, joint, joint + 0.5, joint + 1.0]
}

/// One face's skin surface (plane z) for a part's base box.
pub fn fronts(base_box: ([f32; 3], [f32; 3])) -> HashMap<Face, f32> {
    FACES.into_iter().map(|f| (f, f.plane_box(base_box).0[2])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{CubeListBuilder, LayerDefinition, MeshDefinition, PartPose};

    fn arm() -> Vec<ModelPolygon> {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        let id = mesh.add_or_replace_child(root, "arm", CubeListBuilder::create().tex_offs(40, 16).add_box([-3.0, -2.0, -2.0], [4.0, 12.0, 4.0]), PartPose::ZERO);
        let _ = id;
        LayerDefinition::create(mesh, 64, 64).bake_root().get_child("arm").unwrap().polygons.clone()
    }

    fn area(p: &ModelPolygon) -> f32 {
        let a = sub3(p.vertices[1].pos, p.vertices[0].pos);
        let b = sub3(p.vertices[3].pos, p.vertices[0].pos);
        let c = cross(a, b);
        dot(c, c).sqrt()
    }

    #[test]
    fn a_hole_removes_its_area_from_the_front_only() {
        let polys = arm();
        let before: f32 = polys.iter().map(area).sum();
        let mut holes = HashMap::new();
        holes.insert(Face::Front, vec![[-1.5, 2.0, -0.5, 3.0]]);
        let front = fronts(([-3.0, -2.0, -2.0], [1.0, 10.0, 2.0]));
        let out = cut(&polys, &Cut { holes: Some(&holes), front: Some(&front), ..Cut::default() });
        let after: f32 = out.iter().map(area).sum();
        assert!((before - after - 1.0).abs() < 1e-3, "{before} {after}");
    }

    #[test]
    fn keep_y_crops_to_the_upper_half() {
        let polys = arm();
        let out = cut(&polys, &Cut { keep_y: Some((-2.0, 4.0)), ..Cut::default() });
        assert!(out.iter().all(|p| p.vertices.iter().all(|v| v.pos[1] <= 4.0 + 1e-4)));
        // Four sides of 4x6 plus the top: 4*24 + 16.
        let a: f32 = out.iter().map(area).sum();
        assert!((a - 112.0).abs() < 1e-2, "{a}");
    }

    #[test]
    fn bending_moves_only_below_the_joint() {
        let mut polys = cut(&arm(), &Cut { split_y: &bend_lines(4.0), ..Cut::default() });
        bend(&mut polys, 4.0, -0.8);
        for p in &polys {
            for v in &p.vertices {
                if v.pos[1] < 2.9 {
                    assert!(v.pos[2].abs() <= 2.0 + 1e-4);
                }
            }
        }
        assert!(polys.iter().any(|p| p.vertices.iter().any(|v| v.pos[2] < -2.5)));
    }
}
