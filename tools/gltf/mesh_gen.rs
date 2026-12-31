//! Pure safe Rust procedural 3D mesh builders and geometry transforms for `cgsv-gltf`.

use std::f64::consts::TAU;

use cgsv::brief::{DimensionsM, ObjectPrimitive};
use cgsv::glb::{GlbModel, add, cross, dot, normalize, sub};

/// Indexed triangle mesh in local coordinates (right-handed `+Y` up, bottom at `y = 0`).
#[derive(Clone, Debug)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Imported GLB mesh with the applied centering/grounding translation offset.
#[derive(Clone, Debug)]
pub struct ImportedMesh {
    pub mesh: MeshData,
    pub shift_m: [f64; 3],
}

fn unit_or_up(v: [f64; 3]) -> [f64; 3] {
    normalize(v).unwrap_or([0.0, 1.0, 0.0])
}

impl MeshData {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
        }
    }

    pub fn aabb(&self) -> Option<([f64; 3], [f64; 3])> {
        let first = *self.positions.first()?;
        let mut lo = [
            f64::from(first[0]),
            f64::from(first[1]),
            f64::from(first[2]),
        ];
        let mut hi = lo;
        for &p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(f64::from(p[k]));
                hi[k] = hi[k].max(f64::from(p[k]));
            }
        }
        Some((lo, hi))
    }

    fn push_quad(&mut self, pts: [[f64; 3]; 4], normal: [f64; 3], uvs: [[f64; 2]; 4]) {
        let base = self.positions.len() as u32;
        let n = unit_or_up(normal);
        let nf = [n[0] as f32, n[1] as f32, n[2] as f32];
        for (p, uv) in pts.into_iter().zip(uvs) {
            self.positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            self.normals.push(nf);
            self.uvs.push([uv[0] as f32, uv[1] as f32]);
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn push_tri(&mut self, pts: [[f64; 3]; 3], normals: [[f64; 3]; 3], tile_m: f64) {
        let [p0, p1, p2] = pts;
        let e1 = sub(p1, p0);
        let e2 = sub(p2, p0);
        let u_axis = normalize(e1).unwrap_or([1.0, 0.0, 0.0]);
        let fnrm = unit_or_up(cross(e1, e2));
        let v_axis = unit_or_up(cross(fnrm, u_axis));

        let mut uvs = [[0.0_f64; 2]; 3];
        for (i, p) in pts.iter().enumerate() {
            let rel = sub(*p, p0);
            uvs[i] = [dot(rel, u_axis) / tile_m, dot(rel, v_axis) / tile_m];
        }
        self.push_tri_uvs(pts, normals, uvs);
    }

    fn push_tri_uvs(&mut self, pts: [[f64; 3]; 3], normals: [[f64; 3]; 3], uvs: [[f64; 2]; 3]) {
        let base = self.positions.len() as u32;
        for ((p, n), uv) in pts.into_iter().zip(normals).zip(uvs) {
            let nu = unit_or_up(n);
            self.positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            self.normals
                .push([nu[0] as f32, nu[1] as f32, nu[2] as f32]);
            self.uvs.push([uv[0] as f32, uv[1] as f32]);
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    pub fn append_shifted(&mut self, other: &MeshData, dy: f64) {
        let base = self.positions.len() as u32;
        for p in &other.positions {
            self.positions.push([p[0], p[1] + dy as f32, p[2]]);
        }
        self.normals.extend_from_slice(&other.normals);
        self.uvs.extend_from_slice(&other.uvs);
        for &idx in &other.indices {
            self.indices.push(base + idx);
        }
    }
}

/// Generates an axis-aligned closed box spanning `[min_m, max_m]` with metric `TEXCOORD_0`.
pub fn build_box_range(min_m: [f64; 3], max_m: [f64; 3], tile_m: f64) -> MeshData {
    let [x0, y0, z0] = min_m;
    let [x1, y1, z1] = max_m;
    let dx = (x1 - x0) / tile_m;
    let dy = (y1 - y0) / tile_m;
    let dz = (z1 - z0) / tile_m;
    let mut m = MeshData::new();

    // +Z front (CCW looking toward -Z)
    m.push_quad(
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [0.0, 0.0, 1.0],
        [[0.0, 0.0], [dx, 0.0], [dx, dy], [0.0, dy]],
    );
    // -Z back
    m.push_quad(
        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
        [0.0, 0.0, -1.0],
        [[0.0, 0.0], [dx, 0.0], [dx, dy], [0.0, dy]],
    );
    // +X right
    m.push_quad(
        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
        [1.0, 0.0, 0.0],
        [[0.0, 0.0], [dz, 0.0], [dz, dy], [0.0, dy]],
    );
    // -X left
    m.push_quad(
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        [-1.0, 0.0, 0.0],
        [[0.0, 0.0], [dz, 0.0], [dz, dy], [0.0, dy]],
    );
    // +Y top
    m.push_quad(
        [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
        [0.0, 1.0, 0.0],
        [[0.0, 0.0], [dx, 0.0], [dx, dz], [0.0, dz]],
    );
    // -Y bottom
    m.push_quad(
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [0.0, -1.0, 0.0],
        [[0.0, 0.0], [dx, 0.0], [dx, dz], [0.0, dz]],
    );
    m
}

/// Generates a chamfered top-edge box preserving exact `[ -sx/2..sx/2, 0..sy, -sz/2..sz/2 ]` AABB.
fn build_chamfered_box(size: DimensionsM, bevel_m: f64, tile_m: f64) -> MeshData {
    let hx = size.x * 0.5;
    let hz = size.z * 0.5;
    let h = size.y;
    let max_b = (hx.min(hz).min(h * 0.5)) * 0.35;
    let b = bevel_m.min(max_b);
    if b <= 1e-5 {
        return build_box_range([-hx, 0.0, -hz], [hx, h, hz], tile_m);
    }

    let mut m = MeshData::new();
    let ix = hx - b;
    let iz = hz - b;
    let yb = h - b;

    // Flat bottom spanning full base footprint so floor contact & bounds remain exact.
    m.push_quad(
        [
            [-hx, 0.0, -hz],
            [hx, 0.0, -hz],
            [hx, 0.0, hz],
            [-hx, 0.0, hz],
        ],
        [0.0, -1.0, 0.0],
        [
            [0.0, 0.0],
            [size.x / tile_m, 0.0],
            [size.x / tile_m, size.z / tile_m],
            [0.0, size.z / tile_m],
        ],
    );
    // Vertical lower side walls from y = 0 to y = h - b.
    let sides = [
        ([-hx, 0.0, hz], [hx, 0.0, hz], [0.0, 0.0, 1.0], size.x),
        ([hx, 0.0, -hz], [-hx, 0.0, -hz], [0.0, 0.0, -1.0], size.x),
        ([hx, 0.0, hz], [hx, 0.0, -hz], [1.0, 0.0, 0.0], size.z),
        ([-hx, 0.0, -hz], [-hx, 0.0, hz], [-1.0, 0.0, 0.0], size.z),
    ];
    for (a, c, n, w) in sides {
        m.push_quad(
            [a, c, [c[0], yb, c[2]], [a[0], yb, a[2]]],
            n,
            [
                [0.0, 0.0],
                [w / tile_m, 0.0],
                [w / tile_m, yb / tile_m],
                [0.0, yb / tile_m],
            ],
        );
    }
    // Inset top face at y = h.
    m.push_quad(
        [[-ix, h, iz], [ix, h, iz], [ix, h, -iz], [-ix, h, -iz]],
        [0.0, 1.0, 0.0],
        [
            [0.0, 0.0],
            [(2.0 * ix) / tile_m, 0.0],
            [(2.0 * ix) / tile_m, (2.0 * iz) / tile_m],
            [0.0, (2.0 * iz) / tile_m],
        ],
    );
    // 4 bevelled top edge trapezoids (watertight shared corners).
    let bevel_diag = (b * b + b * b).sqrt() / tile_m;
    let bevel_quads = [
        (
            [-hx, yb, hz],
            [hx, yb, hz],
            [ix, h, iz],
            [-ix, h, iz],
            [0.0, 1.0, 1.0],
            size.x,
            2.0 * ix,
        ),
        (
            [hx, yb, -hz],
            [-hx, yb, -hz],
            [-ix, h, -iz],
            [ix, h, -iz],
            [0.0, 1.0, -1.0],
            size.x,
            2.0 * ix,
        ),
        (
            [hx, yb, hz],
            [hx, yb, -hz],
            [ix, h, -iz],
            [ix, h, iz],
            [1.0, 1.0, 0.0],
            size.z,
            2.0 * iz,
        ),
        (
            [-hx, yb, -hz],
            [-hx, yb, hz],
            [-ix, h, iz],
            [-ix, h, -iz],
            [-1.0, 1.0, 0.0],
            size.z,
            2.0 * iz,
        ),
    ];
    for (p0, p1, p2, p3, n, outer_w, inner_w) in bevel_quads {
        let inset = (outer_w - inner_w) * 0.5;
        m.push_quad(
            [p0, p1, p2, p3],
            n,
            [
                [0.0, 0.0],
                [outer_w / tile_m, 0.0],
                [(inset + inner_w) / tile_m, bevel_diag],
                [inset / tile_m, bevel_diag],
            ],
        );
    }
    m
}

/// Generates a closed cylinder sitting at `y in [0, size.y]` with radii `size.x/2` and `size.z/2`.
pub fn build_cylinder(size: DimensionsM, segments: usize, tile_m: f64) -> MeshData {
    let segs = segments.max(6);
    let rx = size.x * 0.5;
    let rz = size.z * 0.5;
    let h = size.y;
    let mut m = MeshData::new();

    // Precompute perimeter cumulative arc-length so UVs match surface metres strictly.
    let mut ring: Vec<(f64, f64)> = Vec::with_capacity(segs + 1);
    let mut arc_s = Vec::with_capacity(segs + 1);
    let mut total_s = 0.0;
    for i in 0..=segs {
        let th = TAU * (i as f64) / (segs as f64);
        let x = rx * th.cos();
        let z = rz * th.sin();
        if i > 0 {
            let (px, pz) = ring[i - 1];
            total_s += (x - px).hypot(z - pz);
        }
        ring.push((x, z));
        arc_s.push(total_s);
    }

    for i in 0..segs {
        let (x0, z0) = ring[i];
        let (x1, z1) = ring[i + 1];
        let mx = 0.5 * (x0 + x1);
        let mz = 0.5 * (z0 + z1);
        let n = unit_or_up([mx / (rx * rx).max(1e-9), 0.0, mz / (rz * rz).max(1e-9)]);
        let u0 = arc_s[i] / tile_m;
        let u1 = arc_s[i + 1] / tile_m;
        let v1 = h / tile_m;
        // Outward CCW when viewed from outside: (x0,0,z0) <- check right-hand normal around +Y.
        m.push_quad(
            [[x1, 0.0, z1], [x0, 0.0, z0], [x0, h, z0], [x1, h, z1]],
            n,
            [[u1, 0.0], [u0, 0.0], [u0, v1], [u1, v1]],
        );

        // Top & bottom caps using isometric metric UVs.
        m.push_tri(
            [[0.0, h, 0.0], [x1, h, z1], [x0, h, z0]],
            [[0.0, 1.0, 0.0]; 3],
            tile_m,
        );
        m.push_tri(
            [[0.0, 0.0, 0.0], [x0, 0.0, z0], [x1, 0.0, z1]],
            [[0.0, -1.0, 0.0]; 3],
            tile_m,
        );
    }
    m
}

/// Generates an ellipsoid/sphere sitting at `y in [0, size.y]`.
pub fn build_sphere(size: DimensionsM, slices: usize, stacks: usize, tile_m: f64) -> MeshData {
    let slices = slices.max(6);
    let stacks = stacks.max(4);
    let rx = size.x * 0.5;
    let ry = size.y * 0.5;
    let rz = size.z * 0.5;
    let mut m = MeshData::new();

    let pt = |st: usize, sl: usize| -> ([f64; 3], [f64; 3]) {
        let phi = std::f64::consts::PI * (st as f64) / (stacks as f64);
        let theta = TAU * (sl as f64) / (slices as f64);
        let sp = phi.sin();
        let cp = phi.cos();
        let ct = theta.cos();
        let st_ang = theta.sin();
        let pos = [rx * sp * ct, ry * (1.0 - cp), rz * sp * st_ang];
        let n = unit_or_up([
            sp * ct / rx.max(1e-9),
            -cp / ry.max(1e-9),
            sp * st_ang / rz.max(1e-9),
        ]);
        (pos, n)
    };

    for st in 0..stacks {
        for sl in 0..slices {
            let (p00, n00) = pt(st, sl);
            let (p10, n10) = pt(st + 1, sl);
            let (p11, n11) = pt(st + 1, sl + 1);
            let (p01, n01) = pt(st, sl + 1);
            if st > 0 {
                m.push_tri([p00, p11, p01], [n00, n11, n01], tile_m);
            }
            if st + 1 < stacks {
                m.push_tri([p00, p10, p11], [n00, n10, n11], tile_m);
            }
        }
    }
    m
}

/// Generates a closed cone standing on `y = 0` with apex at `[0, size.y, 0]`.
pub fn build_cone(size: DimensionsM, segments: usize, tile_m: f64) -> MeshData {
    let segs = segments.max(6);
    let rx = size.x * 0.5;
    let rz = size.z * 0.5;
    let h = size.y;
    let apex = [0.0, h, 0.0];
    let mut m = MeshData::new();

    for i in 0..segs {
        let th0 = TAU * (i as f64) / (segs as f64);
        let th1 = TAU * ((i + 1) as f64) / (segs as f64);
        let p0 = [rx * th0.cos(), 0.0, rz * th0.sin()];
        let p1 = [rx * th1.cos(), 0.0, rz * th1.sin()];
        let face_n = unit_or_up(cross(sub(p0, p1), sub(apex, p1)));
        m.push_tri([p1, p0, apex], [face_n; 3], tile_m);
        m.push_tri([[0.0, 0.0, 0.0], p0, p1], [[0.0, -1.0, 0.0]; 3], tile_m);
    }
    m
}

/// Generates an object primitive using `cad.edgeTreatment` and `cad.edgeSizeMm` when applicable.
pub fn build_primitive(
    primitive: ObjectPrimitive,
    size: DimensionsM,
    rough: bool,
    edge_treatment: &str,
    edge_size_mm: Option<f64>,
    tile_m: f64,
) -> MeshData {
    let segs = if rough { 8 } else { 24 };
    let stacks = if rough { 6 } else { 14 };
    let hx = size.x * 0.5;
    let hz = size.z * 0.5;
    match primitive {
        ObjectPrimitive::Box | ObjectPrimitive::Custom => {
            let want_bevel = !rough
                && matches!(edge_treatment, "chamfer" | "fillet" | "eased")
                && edge_size_mm.is_some_and(|v| v > 0.0);
            if want_bevel {
                build_chamfered_box(size, edge_size_mm.unwrap() / 1000.0, tile_m)
            } else {
                build_box_range([-hx, 0.0, -hz], [hx, size.y, hz], tile_m)
            }
        }
        ObjectPrimitive::Plane => build_box_range([-hx, 0.0, -hz], [hx, size.y, hz], tile_m),
        ObjectPrimitive::Cylinder => build_cylinder(size, segs, tile_m),
        ObjectPrimitive::Sphere => build_sphere(size, segs, stacks, tile_m),
        ObjectPrimitive::Cone => build_cone(size, segs, tile_m),
    }
}

/// Generates a simplified upright humanoid actor figure of height `height_m` with base at `y = 0`.
pub fn build_actor_mesh(height_m: f64, rough: bool, tile_m: f64) -> MeshData {
    let h = height_m;
    let mut out = MeshData::new();
    let legs_h = h * 0.45;
    let torso_h = h * 0.35;
    let neck_h = h * 0.04;
    let head_h = h * 0.16;

    let legs = build_box_range(
        [-h * 0.12, 0.0, -h * 0.08],
        [h * 0.12, legs_h, h * 0.08],
        tile_m,
    );
    let torso = build_box_range(
        [-h * 0.17, 0.0, -h * 0.10],
        [h * 0.17, torso_h, h * 0.10],
        tile_m,
    );
    let segs = if rough { 8 } else { 16 };
    let head = build_sphere(
        DimensionsM {
            x: h * 0.15,
            y: head_h,
            z: h * 0.16,
        },
        segs,
        if rough { 5 } else { 10 },
        tile_m,
    );
    let neck = build_cylinder(
        DimensionsM {
            x: h * 0.08,
            y: neck_h,
            z: h * 0.08,
        },
        segs,
        tile_m,
    );

    out.append_shifted(&legs, 0.0);
    out.append_shifted(&torso, legs_h);
    out.append_shifted(&neck, legs_h + torso_h);
    out.append_shifted(&head, legs_h + torso_h + neck_h);
    out
}

/// Extracts and normalizes an imported GLB model into world-baked meshes resting at `min_y = 0`.
pub fn extract_imported_glb(
    bytes: &[u8],
    uv_tile_override_m: Option<f64>,
) -> Result<ImportedMesh, String> {
    let model = GlbModel::parse(bytes)?;
    let world = model.world_meshes();
    if world.is_empty() {
        return Err("imported GLB contains no meshes".to_owned());
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for wm in &world {
        for p in &wm.positions_m {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    if !lo[0].is_finite() {
        return Err("imported GLB meshes have no vertices".to_owned());
    }
    // Center X/Z at 0 and ground Y at 0 so placement at object.position_m honors grounding.
    let shift = [-0.5 * (lo[0] + hi[0]), -lo[1], -0.5 * (lo[2] + hi[2])];
    let mut out = MeshData::new();
    for wm in &world {
        let has_normals = wm.normals.len() == wm.positions_m.len();
        let has_uvs = uv_tile_override_m.is_none() && wm.uvs.len() == wm.positions_m.len();
        let tile_m = uv_tile_override_m.unwrap_or(1.0);
        for tri in wm.indices.as_chunks::<3>().0 {
            let [i0, i1, i2] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let p0 = add(wm.positions_m[i0], shift);
            let p1 = add(wm.positions_m[i1], shift);
            let p2 = add(wm.positions_m[i2], shift);
            let face_n = unit_or_up(cross(sub(p1, p0), sub(p2, p0)));
            let normals = if has_normals {
                [
                    unit_or_up(wm.normals[i0]),
                    unit_or_up(wm.normals[i1]),
                    unit_or_up(wm.normals[i2]),
                ]
            } else {
                [face_n; 3]
            };
            if has_uvs {
                out.push_tri_uvs([p0, p1, p2], normals, [wm.uvs[i0], wm.uvs[i1], wm.uvs[i2]]);
            } else {
                out.push_tri([p0, p1, p2], normals, tile_m);
            }
        }
    }
    if out.indices.is_empty() {
        return Err("imported GLB produced 0 triangles".to_owned());
    }
    Ok(ImportedMesh {
        mesh: out,
        shift_m: shift,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgsv::glb::norm;

    fn assert_outward_winding(name: &str, m: &MeshData) {
        assert!(!m.indices.is_empty(), "{name}: empty triangles");
        for (ti, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let pa = [
                f64::from(m.positions[a][0]),
                f64::from(m.positions[a][1]),
                f64::from(m.positions[a][2]),
            ];
            let pb = [
                f64::from(m.positions[b][0]),
                f64::from(m.positions[b][1]),
                f64::from(m.positions[b][2]),
            ];
            let pc = [
                f64::from(m.positions[c][0]),
                f64::from(m.positions[c][1]),
                f64::from(m.positions[c][2]),
            ];
            let geo_n = cross(sub(pb, pa), sub(pc, pa));
            let area2 = norm(geo_n);
            if area2 <= 1e-10 {
                continue;
            }
            let avg_n = [
                f64::from(m.normals[a][0] + m.normals[b][0] + m.normals[c][0]),
                f64::from(m.normals[a][1] + m.normals[b][1] + m.normals[c][1]),
                f64::from(m.normals[a][2] + m.normals[b][2] + m.normals[c][2]),
            ];
            assert!(
                dot(geo_n, avg_n) > 0.0,
                "{name} tri {ti} has inward winding: geo={geo_n:?} vs normal={avg_n:?}"
            );
        }
    }

    #[test]
    fn all_procedural_primitives_and_actor_have_outward_ccw_winding() {
        let size = DimensionsM {
            x: 1.0,
            y: 0.8,
            z: 0.6,
        };
        assert_outward_winding(
            "box",
            &build_primitive(ObjectPrimitive::Box, size, false, "sharp", None, 1.0),
        );
        assert_outward_winding(
            "chamfer",
            &build_primitive(
                ObjectPrimitive::Box,
                size,
                false,
                "chamfer",
                Some(20.0),
                1.0,
            ),
        );
        assert_outward_winding(
            "cylinder",
            &build_primitive(ObjectPrimitive::Cylinder, size, false, "sharp", None, 1.0),
        );
        assert_outward_winding(
            "sphere",
            &build_primitive(ObjectPrimitive::Sphere, size, false, "sharp", None, 1.0),
        );
        assert_outward_winding(
            "cone",
            &build_primitive(ObjectPrimitive::Cone, size, false, "sharp", None, 1.0),
        );
        assert_outward_winding(
            "plane",
            &build_primitive(ObjectPrimitive::Plane, size, false, "sharp", None, 1.0),
        );
        let actor = build_actor_mesh(4.0, false, 1.0);
        assert_outward_winding("actor", &actor);
        let (lo, hi) = actor.aabb().unwrap();
        assert!(
            (hi[1] - lo[1] - 4.0).abs() < 1e-4,
            "actor height clamped unexpectedly: {lo:?}..{hi:?}"
        );
    }
}
