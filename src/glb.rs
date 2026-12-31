//! GLB scenes as `cgsv` reads them: the shared reader and geometry of `cgs-glb`, in metres (glTF's
//! own unit) and with the limits of rooms and worlds.

pub use cgs_glb::{
    GlbModel, Overlap, WorldMesh, add, cross, dot, mesh_aabb, norm, normalize, ray_triangle_hit,
    scale3, sub,
};

/// Metres; faces closer than 1 mm are one place, but a marking may stand out by 0.05 mm.
pub const RULES: cgs_glb::Rules = cgs_glb::Rules {
    units_per_metre: 1.0,
    role_key: "cgsvRole",
    too_close: 0.001,
    too_close_marking: 0.000_05,
    near: 0.001,
    crossing_slack: 1e-6,
    volume_slack: 0.0001,
    surface_slack: 1e-5,
    flat_slack: 1e-5,
};

/// Reads a GLB of this kitchen.
pub fn parse(bytes: &[u8]) -> Result<GlbModel, String> {
    GlbModel::parse(bytes, &RULES)
}

/// Why two objects are in each other's way, in the words of a finding.
pub fn meshes_interpenetrate(a: &WorldMesh, b: &WorldMesh) -> Option<&'static str> {
    cgs_glb::meshes_interpenetrate(a, b, &RULES).map(|overlap| match overlap {
        Overlap::Crossing => "crossing triangles",
        Overlap::ZFighting => "coplanar same-facing z-fighting",
        Overlap::Volume => "object volume overlaps inside another object",
        Overlap::Enclosed => "object enclosed inside another object",
    })
}

/// The shortest distance between two objects in metres.
pub fn mesh_min_distance_m(a: &WorldMesh, b: &WorldMesh) -> f64 {
    cgs_glb::mesh_min_distance(a, b, &RULES)
}
