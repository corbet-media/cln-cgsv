//! Deterministic glTF 2.0 binary (`.glb`) compiler for [`ScenePlan`] using `gltf_json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cgs::{Refusal, Result};
use cgs_colour::{Rgba, srgb_to_linear};
use cgsv::brief::{KIND, LightKind, OpacityMode, ScaleTag, SceneMode};
use cgsv::glb::cross;
use cgsv::plan::{ResolvedObject, SCENE_MEDIA_TYPE, ScenePlan, ToolMark, ToolResult};
use gltf_json as json_gltf;
use json_gltf::extensions::material::{Transmission, TransmissionFactor};
use json_gltf::extensions::root::KhrLightsPunctual as RootLights;
use json_gltf::extensions::scene::khr_lights_punctual::{
    KhrLightsPunctual as NodeLight, Light as PunctualLight, Spot as SpotLight, Type as PunctualType,
};
use json_gltf::material::{
    AlphaMode, EmissiveFactor, PbrBaseColorFactor, PbrMetallicRoughness, StrengthFactor,
};
use json_gltf::mesh::Semantic;
use json_gltf::texture::Info as TextureInfo;
use json_gltf::validation::{Checked, Validate};
use json_gltf::{
    Accessor, Index, Root, accessor, animation, buffer, camera, image, mesh, scene, texture,
};
use serde_json::{Map, Value, json};

use crate::io::{read_rel_asset, write_nofollow_file};
use crate::mesh_gen::{
    MeshData, build_actor_mesh, build_box_range, build_primitive, extract_imported_glb,
};

/// Compiles `plan` into `<out_dir>/scene.glb` and `<out_dir>/result.json`.
pub fn compile_to_out(plan: &ScenePlan, work_dir: &Path, out_dir: &Path) -> Result<()> {
    validate_plan(plan)?;
    let (glb_bytes, marks) = build_glb(plan, work_dir)?;

    write_nofollow_file(out_dir, "scene.glb", &glb_bytes)?;

    let result = ToolResult {
        scene_path: "scene.glb".to_owned(),
        scene_media_type: SCENE_MEDIA_TYPE.to_owned(),
        marks,
    };
    let result_bytes = serde_json::to_vec_pretty(&result)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize result.json: {e}")))?;
    write_nofollow_file(out_dir, "result.json", &result_bytes)?;
    Ok(())
}

fn validate_plan(plan: &ScenePlan) -> Result<()> {
    if plan.contract != cgs::CONTRACT {
        return Err(Refusal::invalid(format!(
            "unsupported scene plan contract {} (expected {})",
            plan.contract,
            cgs::CONTRACT
        )));
    }
    if plan.kind != KIND {
        return Err(Refusal::invalid(format!(
            "cgsv-gltf makes no kind {:?} (expected {KIND})",
            plan.kind
        )));
    }
    if plan.units != "m" {
        return Err(Refusal::invalid(format!(
            "unsupported scene plan units {:?} (expected \"m\")",
            plan.units
        )));
    }
    for (axis, v) in [
        ("x", plan.bounds_m.x),
        ("y", plan.bounds_m.y),
        ("z", plan.bounds_m.z),
    ] {
        if !v.is_finite() || v <= 0.0 {
            return Err(Refusal::invalid(format!(
                "plan boundsM.{axis} must be finite positive (got {v})"
            )));
        }
    }
    let obj_ids: BTreeSet<&str> = plan.objects.iter().map(|o| o.id.as_str()).collect();
    let place_ids: BTreeSet<&str> = plan.places.iter().map(|p| p.id.as_str()).collect();
    for o in &plan.objects {
        for (axis, v) in [("x", o.size_m.x), ("y", o.size_m.y), ("z", o.size_m.z)] {
            if !v.is_finite() || v <= 0.0 {
                return Err(Refusal::invalid(format!(
                    "object {:?} sizeM.{axis} must be finite positive (got {v})",
                    o.id
                )));
            }
        }
        if o.part_asset.is_some() && o.input_path.is_some() {
            return Err(Refusal::invalid(format!(
                "object {:?} cannot set both partAsset and inputPath",
                o.id
            )));
        }
    }
    if !plan.rough && plan.lights.is_empty() {
        return Err(Refusal::invalid(
            "finished scene plan has no declared lights",
        ));
    }
    for l in &plan.lights {
        if matches!(l.kind, LightKind::Directional | LightKind::Ambient) && l.range_m.is_some() {
            return Err(Refusal::invalid(format!(
                "light {:?} ({:?}): rangeM is only supported for point and spot lights",
                l.id, l.kind
            )));
        }
    }
    if let Some(cam) = &plan.camera {
        if cam.waypoints.len() == 1 {
            return Err(Refusal::invalid(
                "camera.waypoints with a single waypoint cannot form an animation track",
            ));
        }
        for pair in cam.waypoints.windows(2) {
            if pair[1].at_s <= pair[0].at_s {
                return Err(Refusal::invalid(format!(
                    "camera.waypoints timestamps must be strictly increasing ({} <= {})",
                    pair[1].at_s, pair[0].at_s
                )));
            }
        }
    }
    let mut seen_floor_bd = false;
    let mut seen_obj_bd = BTreeSet::new();
    for bd in &plan.backdrops {
        if bd.object_id.is_some() && bd.place_id.is_some() {
            return Err(Refusal::invalid(format!(
                "backdrop {:?} cannot target both objectId and placeId",
                bd.id
            )));
        }
        if let Some(oid) = &bd.object_id {
            if !obj_ids.contains(oid.as_str()) {
                return Err(Refusal::invalid(format!(
                    "backdrop {:?} references unknown objectId {oid:?}",
                    bd.id
                )));
            }
            if !seen_obj_bd.insert(oid.as_str()) {
                return Err(Refusal::invalid(format!(
                    "multiple backdrops target the same objectId {oid:?}"
                )));
            }
        } else if let Some(pid) = &bd.place_id {
            if !place_ids.contains(pid.as_str()) {
                return Err(Refusal::invalid(format!(
                    "backdrop {:?} references unknown placeId {pid:?}",
                    bd.id
                )));
            }
        } else if seen_floor_bd {
            return Err(Refusal::invalid(
                "multiple floor backdrops cannot target the same scene floor",
            ));
        } else {
            seen_floor_bd = true;
        }
    }
    Ok(())
}

struct GlbBuilder<'a> {
    work_dir: &'a Path,
    root: Root,
    bin: Vec<u8>,
    scene_nodes: Vec<Index<scene::Node>>,
    extensions_used: BTreeSet<String>,
    default_sampler: Option<Index<texture::Sampler>>,
    image_cache: BTreeMap<String, Index<texture::Texture>>,
}

impl<'a> GlbBuilder<'a> {
    fn new(work_dir: &'a Path) -> Self {
        let mut root = Root::default();
        root.asset.version = "2.0".to_owned();
        root.asset.generator = Some(concat!("cgsv-gltf/", env!("CARGO_PKG_VERSION")).to_owned());
        Self {
            work_dir,
            root,
            bin: Vec::new(),
            scene_nodes: Vec::new(),
            extensions_used: BTreeSet::new(),
            default_sampler: None,
            image_cache: BTreeMap::new(),
        }
    }

    fn pad_bin(&mut self, align: usize) {
        while !self.bin.len().is_multiple_of(align) {
            self.bin.push(0);
        }
    }

    fn push_bytes_view(
        &mut self,
        bytes: &[u8],
        target: Option<Checked<buffer::Target>>,
        name: Option<String>,
    ) -> Index<buffer::View> {
        self.pad_bin(4);
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let idx = self.root.buffer_views.len();
        self.root.buffer_views.push(buffer::View {
            buffer: Index::new(0),
            byte_length: (bytes.len() as u64).into(),
            byte_offset: Some((offset as u64).into()),
            byte_stride: None,
            target,
            name,
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn push_f32x3_accessor(
        &mut self,
        data: &[[f32; 3]],
        target: Option<buffer::Target>,
        with_bounds: bool,
        name: &str,
    ) -> Index<Accessor> {
        let mut raw = Vec::with_capacity(data.len() * 12);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in data {
            for k in 0..3 {
                raw.extend_from_slice(&v[k].to_le_bytes());
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        let bv = self.push_bytes_view(&raw, target.map(Checked::Valid), Some(name.to_owned()));
        let idx = self.root.accessors.len();
        self.root.accessors.push(Accessor {
            buffer_view: Some(bv),
            byte_offset: Some(0u64.into()),
            count: (data.len() as u64).into(),
            component_type: Checked::Valid(accessor::GenericComponentType(
                accessor::ComponentType::F32,
            )),
            type_: Checked::Valid(accessor::Type::Vec3),
            min: with_bounds.then(|| json!([min[0], min[1], min[2]])),
            max: with_bounds.then(|| json!([max[0], max[1], max[2]])),
            normalized: false,
            sparse: None,
            name: Some(name.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn push_f32x2_accessor(&mut self, data: &[[f32; 2]], name: &str) -> Index<Accessor> {
        let mut raw = Vec::with_capacity(data.len() * 8);
        for v in data {
            raw.extend_from_slice(&v[0].to_le_bytes());
            raw.extend_from_slice(&v[1].to_le_bytes());
        }
        let bv = self.push_bytes_view(
            &raw,
            Some(Checked::Valid(buffer::Target::ArrayBuffer)),
            Some(name.to_owned()),
        );
        let idx = self.root.accessors.len();
        self.root.accessors.push(Accessor {
            buffer_view: Some(bv),
            byte_offset: Some(0u64.into()),
            count: (data.len() as u64).into(),
            component_type: Checked::Valid(accessor::GenericComponentType(
                accessor::ComponentType::F32,
            )),
            type_: Checked::Valid(accessor::Type::Vec2),
            min: None,
            max: None,
            normalized: false,
            sparse: None,
            name: Some(name.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn push_u32_indices(&mut self, indices: &[u32], name: &str) -> Index<Accessor> {
        let mut raw = Vec::with_capacity(indices.len() * 4);
        for &i in indices {
            raw.extend_from_slice(&i.to_le_bytes());
        }
        let bv = self.push_bytes_view(
            &raw,
            Some(Checked::Valid(buffer::Target::ElementArrayBuffer)),
            Some(name.to_owned()),
        );
        let idx = self.root.accessors.len();
        self.root.accessors.push(Accessor {
            buffer_view: Some(bv),
            byte_offset: Some(0u64.into()),
            count: (indices.len() as u64).into(),
            component_type: Checked::Valid(accessor::GenericComponentType(
                accessor::ComponentType::U32,
            )),
            type_: Checked::Valid(accessor::Type::Scalar),
            min: None,
            max: None,
            normalized: false,
            sparse: None,
            name: Some(name.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn push_scalar_f32_accessor(
        &mut self,
        values: &[f32],
        with_bounds: bool,
        name: &str,
    ) -> Index<Accessor> {
        let mut raw = Vec::with_capacity(values.len() * 4);
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &v in values {
            raw.extend_from_slice(&v.to_le_bytes());
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let bv = self.push_bytes_view(&raw, None, Some(name.to_owned()));
        let idx = self.root.accessors.len();
        self.root.accessors.push(Accessor {
            buffer_view: Some(bv),
            byte_offset: Some(0u64.into()),
            count: (values.len() as u64).into(),
            component_type: Checked::Valid(accessor::GenericComponentType(
                accessor::ComponentType::F32,
            )),
            type_: Checked::Valid(accessor::Type::Scalar),
            min: with_bounds.then(|| json!([lo])),
            max: with_bounds.then(|| json!([hi])),
            normalized: false,
            sparse: None,
            name: Some(name.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn push_vec4_f32_accessor(&mut self, values: &[[f32; 4]], name: &str) -> Index<Accessor> {
        let mut raw = Vec::with_capacity(values.len() * 16);
        for v in values {
            for c in v {
                raw.extend_from_slice(&c.to_le_bytes());
            }
        }
        let bv = self.push_bytes_view(&raw, None, Some(name.to_owned()));
        let idx = self.root.accessors.len();
        self.root.accessors.push(Accessor {
            buffer_view: Some(bv),
            byte_offset: Some(0u64.into()),
            count: (values.len() as u64).into(),
            component_type: Checked::Valid(accessor::GenericComponentType(
                accessor::ComponentType::F32,
            )),
            type_: Checked::Valid(accessor::Type::Vec4),
            min: None,
            max: None,
            normalized: false,
            sparse: None,
            name: Some(name.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        Index::new(idx as u32)
    }

    fn embed_image_texture(&mut self, rel_path: &str) -> Result<Index<texture::Texture>> {
        if let Some(&cached) = self.image_cache.get(rel_path) {
            return Ok(cached);
        }
        let bytes = read_rel_asset(self.work_dir, rel_path)?;
        let mime = detect_image_mime(&bytes, rel_path)?;
        cgs_convert::picture_size(&bytes)?;

        let sampler = match self.default_sampler {
            Some(s) => s,
            None => {
                let s_idx = Index::new(self.root.samplers.len() as u32);
                self.root.samplers.push(texture::Sampler {
                    mag_filter: Some(Checked::Valid(texture::MagFilter::Linear)),
                    min_filter: Some(Checked::Valid(texture::MinFilter::LinearMipmapLinear)),
                    wrap_s: Checked::Valid(texture::WrappingMode::Repeat),
                    wrap_t: Checked::Valid(texture::WrappingMode::Repeat),
                    name: Some("default-repeat".to_owned()),
                    extensions: Default::default(),
                    extras: Default::default(),
                });
                self.default_sampler = Some(s_idx);
                s_idx
            }
        };

        let bv = self.push_bytes_view(&bytes, None, Some(format!("img:{rel_path}")));
        let img_idx = Index::new(self.root.images.len() as u32);
        self.root.images.push(image::Image {
            buffer_view: Some(bv),
            mime_type: Some(image::MimeType(mime.to_owned())),
            uri: None,
            name: Some(rel_path.to_owned()),
            extensions: Default::default(),
            extras: Default::default(),
        });
        let tex_idx = Index::new(self.root.textures.len() as u32);
        self.root.textures.push(texture::Texture {
            name: Some(rel_path.to_owned()),
            sampler: Some(sampler),
            source: img_idx,
            extensions: Default::default(),
            extras: Default::default(),
        });
        self.image_cache.insert(rel_path.to_owned(), tex_idx);
        Ok(tex_idx)
    }

    fn add_material(
        &mut self,
        name: &str,
        colour_hex: &str,
        roughness: f64,
        opacity: OpacityMode,
        emissive: bool,
        base_texture: Option<Index<texture::Texture>>,
    ) -> Result<Index<json_gltf::Material>> {
        let [r, g, b, mut a] = parse_hex_linear(colour_hex, name)?;
        let (alpha_mode, transmission) = match opacity {
            OpacityMode::Opaque => (AlphaMode::Opaque, None),
            OpacityMode::Translucent => {
                a = (a * 0.45).clamp(0.1, 0.9);
                self.extensions_used
                    .insert("KHR_materials_transmission".to_owned());
                (
                    AlphaMode::Blend,
                    Some(Transmission {
                        transmission_factor: TransmissionFactor(0.55),
                        transmission_texture: None,
                        extras: Default::default(),
                    }),
                )
            }
            OpacityMode::Transparent => {
                a = (a * 0.25).clamp(0.05, 0.6);
                self.extensions_used
                    .insert("KHR_materials_transmission".to_owned());
                (
                    AlphaMode::Blend,
                    Some(Transmission {
                        transmission_factor: TransmissionFactor(0.85),
                        transmission_texture: None,
                        extras: Default::default(),
                    }),
                )
            }
        };

        let mat_extensions = transmission.map(|t| json_gltf::extensions::material::Material {
            transmission: Some(t),
            ..Default::default()
        });
        let idx = Index::new(self.root.materials.len() as u32);
        self.root.materials.push(json_gltf::Material {
            name: Some(name.to_owned()),
            alpha_cutoff: None,
            alpha_mode: Checked::Valid(alpha_mode),
            double_sided: false,
            pbr_metallic_roughness: PbrMetallicRoughness {
                base_color_factor: PbrBaseColorFactor([r as f32, g as f32, b as f32, a as f32]),
                base_color_texture: base_texture.map(|index| TextureInfo {
                    index,
                    tex_coord: 0,
                    extensions: Default::default(),
                    extras: Default::default(),
                }),
                metallic_factor: StrengthFactor(0.0),
                roughness_factor: StrengthFactor(roughness.clamp(0.0, 1.0) as f32),
                metallic_roughness_texture: None,
                extensions: Default::default(),
                extras: Default::default(),
            },
            normal_texture: None,
            occlusion_texture: None,
            emissive_texture: None,
            emissive_factor: if emissive {
                EmissiveFactor([r as f32, g as f32, b as f32])
            } else {
                EmissiveFactor([0.0, 0.0, 0.0])
            },
            extensions: mat_extensions,
            extras: Default::default(),
        });
        Ok(idx)
    }

    fn add_mesh(
        &mut self,
        name: &str,
        data: &MeshData,
        mat: Index<json_gltf::Material>,
    ) -> Index<mesh::Mesh> {
        let pos_acc = self.push_f32x3_accessor(
            &data.positions,
            Some(buffer::Target::ArrayBuffer),
            true,
            &format!("{name}-pos"),
        );
        let nrm_acc = self.push_f32x3_accessor(
            &data.normals,
            Some(buffer::Target::ArrayBuffer),
            false,
            &format!("{name}-nrm"),
        );
        let uv_acc = self.push_f32x2_accessor(&data.uvs, &format!("{name}-uv"));
        let idx_acc = self.push_u32_indices(&data.indices, &format!("{name}-idx"));

        let mut attributes = BTreeMap::new();
        attributes.insert(Checked::Valid(Semantic::Positions), pos_acc);
        attributes.insert(Checked::Valid(Semantic::Normals), nrm_acc);
        attributes.insert(Checked::Valid(Semantic::TexCoords(0)), uv_acc);

        let idx = Index::new(self.root.meshes.len() as u32);
        self.root.meshes.push(mesh::Mesh {
            name: Some(name.to_owned()),
            primitives: vec![mesh::Primitive {
                attributes,
                indices: Some(idx_acc),
                material: Some(mat),
                mode: Checked::Valid(mesh::Mode::Triangles),
                targets: None,
                extensions: Default::default(),
                extras: Default::default(),
            }],
            weights: None,
            extensions: Default::default(),
            extras: Default::default(),
        });
        idx
    }

    fn push_node(&mut self, node: scene::Node, as_root: bool) -> Index<scene::Node> {
        let idx = Index::new(self.root.nodes.len() as u32);
        self.root.nodes.push(node);
        if as_root {
            self.scene_nodes.push(idx);
        }
        idx
    }
}

fn build_glb(plan: &ScenePlan, work_dir: &Path) -> Result<(Vec<u8>, Vec<ToolMark>)> {
    // Verify all staged inputs and parts exist inside `work_dir` before assembly.
    for inp in &plan.inputs {
        let _ = read_rel_asset(work_dir, &inp.path)?;
    }
    for part in &plan.parts {
        let _ = read_rel_asset(work_dir, &part.asset_path)?;
    }

    let look = &plan.design["look"];
    let cad = &plan.design["cad"];
    let motion = &plan.design["motion"];
    let brand = &plan.design["brand"];
    let ground_hex = look["ground"]
        .as_str()
        .ok_or_else(|| Refusal::invalid("plan design.look.ground is missing"))?;
    let ink_hex = look["ink"].as_str().unwrap_or("#1C1F24");

    let tile_size_m = plan.backdrops.first().map(|b| b.tile_size_m);
    let uv_tile_m = tile_size_m.unwrap_or(1.0);

    let mut b = GlbBuilder::new(work_dir);

    // Build object-targeted backdrop map and standalone backdrop embeds.
    let mut object_backdrops: BTreeMap<String, (Option<Index<texture::Texture>>, f64)> =
        BTreeMap::new();
    let mut floor_texture: Option<Index<texture::Texture>> = None;
    let mut floor_tile_m = uv_tile_m;
    let mut standalone_backdrops: Vec<(usize, Option<Index<texture::Texture>>)> = Vec::new();
    for (idx, bd) in plan.backdrops.iter().enumerate() {
        let tex = match bd.asset_path.as_deref() {
            Some(rel) => Some(b.embed_image_texture(rel)?),
            None => None,
        };
        if let Some(oid) = &bd.object_id {
            object_backdrops.insert(oid.clone(), (tex, bd.tile_size_m));
        } else if bd.place_id.is_some() {
            standalone_backdrops.push((idx, tex));
        } else {
            floor_texture = tex;
            floor_tile_m = bd.tile_size_m;
        }
    }

    // Ground slab ("scene-floor") covering ordered bounds [-bx/2..bx/2, -0.01..0, -bz/2..bz/2].
    let floor_mesh_data = build_box_range(
        [-plan.bounds_m.x * 0.5, -0.01, -plan.bounds_m.z * 0.5],
        [plan.bounds_m.x * 0.5, 0.0, plan.bounds_m.z * 0.5],
        floor_tile_m,
    );
    let floor_mat = b.add_material(
        "scene-floor-mat",
        ground_hex,
        0.85,
        OpacityMode::Opaque,
        false,
        floor_texture,
    )?;
    let floor_mesh = b.add_mesh("scene-floor", &floor_mesh_data, floor_mat);
    let floor_extras = json!({
        "cgsvRole": "floor",
        "mode": mode_slug(plan.mode),
        "arReferencePlane": matches!(plan.mode, SceneMode::Ar),
    });
    b.push_node(
        scene::Node {
            name: Some("scene-floor".to_owned()),
            mesh: Some(floor_mesh),
            extras: to_extras(&floor_extras)?,
            ..Default::default()
        },
        true,
    );

    let edge_treatment = cad["edgeTreatment"].as_str().unwrap_or("sharp");
    let edge_size_mm = cad["edgeSizeMm"].as_f64();
    let marking_method = cad["markingMethod"].as_str().unwrap_or("none");
    let marking_depth_mm = cad["markingDepthMm"].as_f64().unwrap_or(0.0);

    let mut animated_objects: Vec<(Index<scene::Node>, [f64; 3], [f64; 3])> = Vec::new();
    let mut computed_object_lengths: BTreeMap<String, f64> = BTreeMap::new();

    for obj in &plan.objects {
        let obj_bd = object_backdrops.get(&obj.id).copied();
        let tex_idx = if let Some(rel) = &obj.texture_asset {
            Some(b.embed_image_texture(rel)?)
        } else {
            obj_bd.and_then(|(t, _)| t)
        };
        let obj_tile_override = obj_bd.map(|(_, ts)| ts).or(tile_size_m);
        let obj_uv_tile = obj_tile_override.unwrap_or(uv_tile_m);
        let obj_mat = b.add_material(
            &format!("{}-mat", obj.id),
            &obj.colour,
            obj.roughness,
            obj.opacity,
            obj.emissive,
            tex_idx,
        )?;
        let built = object_mesh_data(
            obj,
            work_dir,
            plan.rough,
            edge_treatment,
            edge_size_mm,
            obj_uv_tile,
            obj_tile_override,
        )?;
        let (local_lo, local_hi) = built
            .mesh
            .aabb()
            .unwrap_or(([0.0; 3], [obj.size_m.x, obj.size_m.y, obj.size_m.z]));
        let mesh_extent = (local_hi[0] - local_lo[0])
            .max(local_hi[1] - local_lo[1])
            .max(local_hi[2] - local_lo[2]);
        computed_object_lengths.insert(obj.id.clone(), mesh_extent);
        let mesh_idx = b.add_mesh(&obj.id, &built.mesh, obj_mat);

        let mut children = Vec::new();
        if let Some(join_off) = obj.part_join_offset_m {
            let shifted = [
                join_off[0] + built.shift_m[0],
                join_off[1] + built.shift_m[1],
                join_off[2] + built.shift_m[2],
            ];
            let join_node = b.push_node(
                scene::Node {
                    name: Some(format!("joint:{}", obj.id)),
                    translation: Some([shifted[0] as f32, shifted[1] as f32, shifted[2] as f32]),
                    extras: to_extras(&json!({
                        "cgsvKind": "partJoin",
                        "partRole": obj.part_role,
                    }))?,
                    ..Default::default()
                },
                false,
            );
            children.push(join_node);
        }

        if !plan.rough
            && let Some(label) = &obj.marking_label
            && !matches!(marking_method, "none" | "printed")
            && marking_depth_mm > 0.0
        {
            let d_m = marking_depth_mm / 1000.0;
            let host_w = (local_hi[0] - local_lo[0]).max(d_m);
            let host_d = (local_hi[2] - local_lo[2]).max(d_m);
            let mw = (host_w * 0.5).max(d_m).min(host_w);
            let md = (host_d * 0.5).max(d_m).min(host_d);
            let local_y0 = if marking_method == "label" {
                local_hi[1] + d_m
            } else {
                local_hi[1]
            };
            let plate = build_box_range(
                [-mw * 0.5, 0.0, -md * 0.5],
                [mw * 0.5, d_m, md * 0.5],
                obj_uv_tile,
            );
            let plate_mat = b.add_material(
                &format!("marking-{}-mat", obj.id),
                ink_hex,
                cad["roughness"].as_f64().unwrap_or(0.65),
                OpacityMode::Opaque,
                false,
                None,
            )?;
            let plate_mesh = b.add_mesh(&format!("marking-{}", obj.id), &plate, plate_mat);
            let plate_node = b.push_node(
                scene::Node {
                    name: Some(format!("marking-{}", obj.id)),
                    mesh: Some(plate_mesh),
                    translation: Some([0.0, local_y0 as f32, 0.0]),
                    extras: to_extras(&json!({
                        "cgsvRole": "marking",
                        "hostId": obj.id,
                        "markingMethod": marking_method,
                        "markingLabel": label,
                    }))?,
                    ..Default::default()
                },
                false,
            );
            children.push(plate_node);
        }

        let mut extras_map = Map::new();
        extras_map.insert(
            "cgsvObject".to_owned(),
            json!({
                "id": obj.id,
                "title": obj.title,
                "grounded": obj.grounded,
                "supportId": obj.support_id,
                "accent": obj.accent,
                "partRole": obj.part_role,
                "markingLabel": obj.marking_label,
                "words": obj.words,
            }),
        );
        if obj.emissive {
            extras_map.insert("emissive".to_owned(), json!(true));
        }
        let rot = euler_deg_to_quat(obj.rotation_deg);
        let obj_node = b.push_node(
            scene::Node {
                name: Some(obj.id.clone()),
                mesh: Some(mesh_idx),
                translation: Some([
                    obj.position_m[0] as f32,
                    obj.position_m[1] as f32,
                    obj.position_m[2] as f32,
                ]),
                rotation: Some(gltf_quat(rot)),
                children: (!children.is_empty()).then_some(children),
                extras: to_extras(&Value::Object(extras_map))?,
                ..Default::default()
            },
            true,
        );

        if obj
            .words
            .as_deref()
            .is_some_and(|w| w.contains("animate-loop"))
        {
            let hop = if obj.position_m[1] + (local_hi[1] - local_lo[1]) + 0.12 <= plan.bounds_m.y {
                [0.0, 0.12, 0.0]
            } else {
                [0.0, 0.0, 0.0]
            };
            animated_objects.push((
                obj_node,
                obj.position_m,
                [
                    obj.position_m[0] + hop[0],
                    obj.position_m[1] + hop[1],
                    obj.position_m[2] + hop[2],
                ],
            ));
        }
    }

    // Standalone place-targeted backdrops emit oriented textured backdrop planes.
    let place_map: BTreeMap<&str, &cgsv::plan::ResolvedPlace> =
        plan.places.iter().map(|p| (p.id.as_str(), p)).collect();
    let actor_rough = cad["roughness"].as_f64().unwrap_or(0.72);
    let actor_opacity = match cad["opacity"].as_str() {
        Some("translucent") => OpacityMode::Translucent,
        Some("transparent") => OpacityMode::Transparent,
        _ => OpacityMode::Opaque,
    };
    for (idx, tex) in standalone_backdrops {
        let bd = &plan.backdrops[idx];
        let pid = bd
            .place_id
            .as_deref()
            .expect("validated place_id on standalone backdrop");
        let place = place_map[pid];
        let (bw, bh) = if let Some(ext) = place.extent_m {
            (ext.x, ext.y)
        } else {
            (bd.tile_size_m, bd.tile_size_m)
        };
        let yaw = place.facing_deg;
        validate_rotated_box_in_bounds(
            &format!("backdrop {:?}", bd.id),
            place.position_m,
            [bw * 0.5, bh, 0.02],
            yaw,
            &plan.bounds_m,
        )?;
        let panel = build_box_range(
            [-bw * 0.5, 0.0, -0.02],
            [bw * 0.5, bh, 0.02],
            bd.tile_size_m,
        );
        let p_mat = b.add_material(
            &format!("backdrop-{}-mat", bd.id),
            "#FFFFFF",
            actor_rough,
            OpacityMode::Opaque,
            false,
            tex,
        )?;
        let p_mesh = b.add_mesh(&format!("backdrop:{}", bd.id), &panel, p_mat);
        b.push_node(
            scene::Node {
                name: Some(format!("backdrop:{}", bd.id)),
                mesh: Some(p_mesh),
                translation: Some([
                    place.position_m[0] as f32,
                    place.position_m[1] as f32,
                    place.position_m[2] as f32,
                ]),
                rotation: Some(gltf_quat(yaw_deg_to_quat(yaw))),
                extras: to_extras(&json!({
                    "cgsvRole": "backdrop",
                    "id": bd.id,
                    "placeId": bd.place_id,
                    "partRole": bd.part_role,
                    "tileSizeM": bd.tile_size_m,
                    "regionMarks": bd.region_marks,
                }))?,
                ..Default::default()
            },
            true,
        );
    }

    // Virtual actors ("actor:<id>").
    let actor_colour = ink_hex;
    for actor in &plan.actors {
        let mesh_data = build_actor_mesh(actor.height_m, plan.rough, uv_tile_m);
        let mat = b.add_material(
            &format!("actor-{}-mat", actor.id),
            actor_colour,
            actor_rough,
            actor_opacity,
            false,
            None,
        )?;
        let m_idx = b.add_mesh(&format!("actor:{}", actor.id), &mesh_data, mat);
        let rot = yaw_deg_to_quat(actor.facing_deg);
        b.push_node(
            scene::Node {
                name: Some(format!("actor:{}", actor.id)),
                mesh: Some(m_idx),
                translation: Some([
                    actor.position_m[0] as f32,
                    actor.position_m[1] as f32,
                    actor.position_m[2] as f32,
                ]),
                rotation: Some(gltf_quat(rot)),
                extras: to_extras(&json!({
                    "cgsvRole": "actor",
                    "id": actor.id,
                    "name": actor.name,
                    "placeId": actor.place_id,
                    "facingDeg": actor.facing_deg,
                    "heightM": actor.height_m,
                    "words": actor.words,
                    "face": plan.design["face"],
                }))?,
                ..Default::default()
            },
            true,
        );
    }

    // Spatial places ("place:<id>").
    for p in &plan.places {
        let rot = yaw_deg_to_quat(p.facing_deg);
        b.push_node(
            scene::Node {
                name: Some(format!("place:{}", p.id)),
                translation: Some([
                    p.position_m[0] as f32,
                    p.position_m[1] as f32,
                    p.position_m[2] as f32,
                ]),
                rotation: Some(gltf_quat(rot)),
                extras: to_extras(&json!({
                    "cgsvKind": "place",
                    "id": p.id,
                    "title": p.title,
                    "kind": p.kind,
                    "extentM": p.extent_m,
                    "facingDeg": p.facing_deg,
                    "words": p.words,
                }))?,
                ..Default::default()
            },
            true,
        );
    }

    // Punctual lights (KHR_lights_punctual) + ambient extras.
    let mut ambient_lights = Vec::new();
    let mut punctual_lights = Vec::new();
    for light in &plan.lights {
        if matches!(light.kind, LightKind::Ambient) {
            ambient_lights.push(json!({
                "id": light.id,
                "colour": light.colour.as_deref().unwrap_or("#FFFFFF"),
                "intensity": light.intensity.unwrap_or(1.0),
            }));
            continue;
        }
        let hex = light.colour.as_deref().unwrap_or("#FFFFFF");
        let [lr, lg, lb, _] = parse_hex_linear(hex, &light.id)?;
        let ty = match light.kind {
            LightKind::Directional => PunctualType::Directional,
            LightKind::Point => PunctualType::Point,
            LightKind::Spot => PunctualType::Spot,
            LightKind::Ambient => unreachable!(),
        };
        let spot = (ty == PunctualType::Spot).then_some(SpotLight {
            inner_cone_angle: 0.0,
            outer_cone_angle: std::f32::consts::FRAC_PI_4,
        });
        let l_idx = Index::new(punctual_lights.len() as u32);
        punctual_lights.push(PunctualLight {
            name: Some(light.id.clone()),
            color: [lr as f32, lg as f32, lb as f32],
            intensity: light.intensity.unwrap_or(1.0) as f32,
            range: light.range_m.map(|r| r as f32),
            spot,
            type_: Checked::Valid(ty),
            extensions: Default::default(),
            extras: Default::default(),
        });
        let pos = light.position_m.unwrap_or([0.0, plan.bounds_m.y, 0.0]);
        let target = light.target_m.unwrap_or([pos[0], 0.0, pos[2]]);
        let rot = look_at_neg_z_quat(pos, target);
        b.push_node(
            scene::Node {
                name: Some(format!("light:{}", light.id)),
                translation: Some([pos[0] as f32, pos[1] as f32, pos[2] as f32]),
                rotation: Some(gltf_quat(rot)),
                extensions: Some(json_gltf::extensions::scene::Node {
                    khr_lights_punctual: Some(NodeLight { light: l_idx }),
                    others: Default::default(),
                }),
                ..Default::default()
            },
            true,
        );
    }
    if !punctual_lights.is_empty() {
        b.extensions_used.insert("KHR_lights_punctual".to_owned());
        b.root
            .extensions
            .get_or_insert_with(Default::default)
            .khr_lights_punctual = Some(RootLights {
            lights: punctual_lights,
        });
    }

    // Camera + optional waypoint animation tour.
    let mut cam_anim_node = None;
    if let Some(cam) = &plan.camera {
        let yfov = cam.fov_deg.unwrap_or(55.0).to_radians() as f32;
        let max_b = plan.bounds_m.x.max(plan.bounds_m.y).max(plan.bounds_m.z);
        let c_idx = Index::new(b.root.cameras.len() as u32);
        b.root.cameras.push(camera::Camera {
            name: Some("main-camera".to_owned()),
            type_: Checked::Valid(camera::Type::Perspective),
            perspective: Some(camera::Perspective {
                aspect_ratio: None,
                yfov,
                zfar: Some((max_b * 20.0).max(100.0) as f32),
                znear: 0.05,
                extensions: Default::default(),
                extras: Default::default(),
            }),
            orthographic: None,
            extensions: Default::default(),
            extras: Default::default(),
        });
        let rot = look_at_neg_z_quat(cam.position_m, cam.target_m);
        let c_node = b.push_node(
            scene::Node {
                name: Some("main-camera".to_owned()),
                camera: Some(c_idx),
                translation: Some([
                    cam.position_m[0] as f32,
                    cam.position_m[1] as f32,
                    cam.position_m[2] as f32,
                ]),
                rotation: Some(gltf_quat(rot)),
                ..Default::default()
            },
            true,
        );
        if !cam.waypoints.is_empty() {
            cam_anim_node = Some((c_node, cam));
        }
    }

    // Motion animation export (`camera-tour` and any `"animate-loop"` cue objects).
    build_animations(&mut b, motion, cam_anim_node, &animated_objects);

    // Spatial / ambient sounds with embedded audio bytes where provided.
    let mut sounds_meta = Vec::new();
    for s in &plan.sounds {
        let mut audio_bv = None;
        let mut audio_len = 0usize;
        if let Some(rel) = &s.asset_path {
            let bytes = read_rel_asset(work_dir, rel)?;
            audio_len = bytes.len();
            audio_bv = Some(
                b.push_bytes_view(&bytes, None, Some(format!("sound:{}", s.id)))
                    .value(),
            );
        }
        let s_extra = json!({
            "cgsvKind": "sound",
            "id": s.id,
            "atMs": s.at_ms,
            "loop": s.r#loop,
            "gain": s.gain,
            "assetPath": s.asset_path,
            "partRole": s.part_role,
            "audioBufferView": audio_bv,
            "audioByteLength": audio_len,
        });
        b.push_node(
            scene::Node {
                name: Some(format!("sound:{}", s.id)),
                translation: Some([
                    s.position_m[0] as f32,
                    s.position_m[1] as f32,
                    s.position_m[2] as f32,
                ]),
                extras: to_extras(&s_extra)?,
                ..Default::default()
            },
            true,
        );
        sounds_meta.push(s_extra);
    }

    // Root scene & asset metadata extras.
    let root_nodes = std::mem::take(&mut b.scene_nodes);
    b.root.scene = Some(Index::new(0));
    b.root.scenes.push(scene::Scene {
        name: Some(plan.title.clone()),
        nodes: root_nodes,
        extensions: Default::default(),
        extras: Default::default(),
    });

    let mut asset_extras = Map::new();
    asset_extras.insert("contract".to_owned(), json!(plan.contract));
    asset_extras.insert("kind".to_owned(), json!(plan.kind));
    asset_extras.insert("rough".to_owned(), json!(plan.rough));
    asset_extras.insert("mode".to_owned(), json!(mode_slug(plan.mode)));
    asset_extras.insert("title".to_owned(), json!(plan.title));
    asset_extras.insert("summary".to_owned(), json!(plan.summary));
    asset_extras.insert("units".to_owned(), json!(plan.units));
    asset_extras.insert("boundsM".to_owned(), json!(plan.bounds_m));
    if let Some(tag) = plan.scale_tag {
        asset_extras.insert("scaleTag".to_owned(), json!(scale_tag_slug(tag)));
    }
    if let Some(ts) = tile_size_m {
        asset_extras.insert("tileSizeM".to_owned(), json!(ts));
    }
    if !brand.is_null() {
        asset_extras.insert("brand".to_owned(), brand.clone());
    }
    if !look.is_null() {
        asset_extras.insert("look".to_owned(), look.clone());
    }
    if !cad.is_null() {
        asset_extras.insert("cad".to_owned(), cad.clone());
    }
    if !plan.design["face"].is_null() {
        asset_extras.insert("face".to_owned(), plan.design["face"].clone());
    }
    if !motion.is_null() {
        asset_extras.insert("motion".to_owned(), motion.clone());
    }
    if !plan.design["tone"].is_null() {
        asset_extras.insert("tone".to_owned(), plan.design["tone"].clone());
    }
    if !ambient_lights.is_empty() {
        asset_extras.insert("ambientLights".to_owned(), json!(ambient_lights));
    }
    if !sounds_meta.is_empty() {
        asset_extras.insert("sounds".to_owned(), json!(sounds_meta));
    }
    if !plan.words.is_empty() {
        asset_extras.insert("words".to_owned(), json!(plan.words));
    }
    if !plan.backdrops.is_empty() {
        let bd_summary: Vec<Value> = plan
            .backdrops
            .iter()
            .map(|bd| {
                json!({
                    "id": bd.id,
                    "partRole": bd.part_role,
                    "objectId": bd.object_id,
                    "placeId": bd.place_id,
                    "tileSizeM": bd.tile_size_m,
                    "regionMarks": bd.region_marks,
                })
            })
            .collect();
        asset_extras.insert("backdrops".to_owned(), json!(bd_summary));
    }
    if !plan.parts.is_empty() {
        let parts_summary: Vec<Value> = plan
            .parts
            .iter()
            .map(|p| {
                json!({
                    "role": p.role,
                    "kind": p.kind,
                    "work": p.work,
                    "version": p.version,
                    "rough": p.rough,
                    "mediaType": p.media_type,
                })
            })
            .collect();
        asset_extras.insert("parts".to_owned(), json!(parts_summary));
    }
    if !plan.inputs.is_empty() {
        let inputs_summary: Vec<Value> = plan
            .inputs
            .iter()
            .map(|i| {
                json!({
                    "role": i.role,
                    "mediaType": i.media_type,
                    "digest": i.digest,
                })
            })
            .collect();
        asset_extras.insert("inputs".to_owned(), json!(inputs_summary));
    }
    b.root.asset.extras = to_extras(&Value::Object(asset_extras))?;

    b.extensions_used.iter().for_each(|e| {
        b.root.extensions_used.push(e.clone());
    });

    b.pad_bin(4);
    b.root.buffers.push(buffer::Buffer {
        byte_length: (b.bin.len() as u64).into(),
        uri: None,
        name: Some("scene-bin".to_owned()),
        extensions: Default::default(),
        extras: Default::default(),
    });

    // Self-validate serialized glTF JSON structure before packing GLB binary.
    let mut val_errors = Vec::new();
    b.root
        .validate(&b.root, json_gltf::Path::new, &mut |p, err| {
            val_errors.push(format!("{}: {err:?}", p()));
        });
    if !val_errors.is_empty() {
        return Err(Refusal::unavailable(format!(
            "internal glTF validation failed: {}",
            val_errors.join("; ")
        )));
    }

    let glb = pack_glb(&b.root, &b.bin)?;
    let first_obj_len = plan
        .objects
        .first()
        .and_then(|o| computed_object_lengths.get(&o.id).copied());
    let marks = plan
        .requested_marks
        .iter()
        .map(|rm| {
            let length_m = if rm.id == "object" {
                first_obj_len.or(rm.length_m)
            } else if let Some(oid) = rm.id.strip_prefix("object:") {
                computed_object_lengths.get(oid).copied().or(rm.length_m)
            } else {
                rm.length_m
            };
            ToolMark {
                id: rm.id.clone(),
                role: rm.kind,
                position_m: rm.position_m,
                length_m,
                words: rm.words.clone(),
            }
        })
        .collect();
    Ok((glb, marks))
}

fn object_mesh_data(
    obj: &ResolvedObject,
    work_dir: &Path,
    rough: bool,
    edge_treatment: &str,
    edge_size_mm: Option<f64>,
    tile_m: f64,
    uv_tile_override_m: Option<f64>,
) -> Result<crate::mesh_gen::ImportedMesh> {
    if let Some(part_rel) = &obj.part_asset {
        let bytes = read_rel_asset(work_dir, part_rel)?;
        return extract_imported_glb(&bytes, uv_tile_override_m).map_err(|e| {
            Refusal::invalid(format!(
                "object {:?} partAsset {part_rel:?} is not a readable GLB: {e}",
                obj.id
            ))
        });
    }
    if let Some(in_rel) = &obj.input_path {
        let bytes = read_rel_asset(work_dir, in_rel)?;
        return extract_imported_glb(&bytes, uv_tile_override_m).map_err(|e| {
            Refusal::invalid(format!(
                "object {:?} inputPath {in_rel:?} is not a readable GLB: {e}",
                obj.id
            ))
        });
    }
    Ok(crate::mesh_gen::ImportedMesh {
        mesh: build_primitive(
            obj.primitive,
            obj.size_m,
            rough,
            edge_treatment,
            edge_size_mm,
            tile_m,
        ),
        shift_m: [0.0, 0.0, 0.0],
    })
}

fn build_animations(
    b: &mut GlbBuilder<'_>,
    motion: &Value,
    cam_anim: Option<(Index<scene::Node>, &cgsv::brief::CameraSpec)>,
    animated_objects: &[(Index<scene::Node>, [f64; 3], [f64; 3])],
) {
    let time_scale = match motion["timeScale"].as_str() {
        Some("slow-motion") => 2.0_f32,
        Some("time-lapse") => 0.5_f32,
        _ => 1.0_f32,
    };
    let interpolation = match motion["easing"].as_str() {
        Some("stepped") => animation::Interpolation::Step,
        _ => animation::Interpolation::Linear,
    };
    let loop_mode = motion["loop"].as_str().unwrap_or("loop");

    if let Some((cam_node, cam)) = cam_anim {
        let mut raw_keys: Vec<(f32, [f32; 3], [f32; 4])> = cam
            .waypoints
            .iter()
            .map(|w| {
                let t = (w.at_s as f32).max(0.0) * time_scale;
                let p = [
                    w.position_m[0] as f32,
                    w.position_m[1] as f32,
                    w.position_m[2] as f32,
                ];
                let q = gltf_quat(look_at_neg_z_quat(w.position_m, w.target_m)).0;
                (t, p, q)
            })
            .collect();
        if loop_mode == "alternate" && raw_keys.len() >= 2 {
            let last_t = raw_keys.last().map_or(0.0, |k| k.0);
            for rev_idx in (0..raw_keys.len() - 1).rev() {
                let mirrored_t = last_t + (last_t - raw_keys[rev_idx].0);
                raw_keys.push((mirrored_t, raw_keys[rev_idx].1, raw_keys[rev_idx].2));
            }
        } else if loop_mode == "loop"
            && raw_keys.len() >= 2
            && let (Some(first), Some(last)) = (raw_keys.first().cloned(), raw_keys.last().cloned())
        {
            let pos_diff = (0..3)
                .map(|k| (first.1[k] - last.1[k]).abs())
                .fold(0.0_f32, f32::max);
            let rot_diff = (0..4)
                .map(|k| (first.2[k] - last.2[k]).abs())
                .fold(0.0_f32, f32::max);
            if pos_diff > 1e-3 || rot_diff > 1e-3 {
                let avg_dt = ((last.0 - first.0) / ((raw_keys.len() - 1) as f32)).max(1e-3);
                raw_keys.push((last.0 + avg_dt, first.1, first.2));
            }
        }
        // Keep quaternion hemisphere continuous so linear/slerp interpolation stays shortest-path.
        for i in 1..raw_keys.len() {
            let prev = raw_keys[i - 1].2;
            let cur = raw_keys[i].2;
            if prev[0] * cur[0] + prev[1] * cur[1] + prev[2] * cur[2] + prev[3] * cur[3] < 0.0 {
                raw_keys[i].2 = [-cur[0], -cur[1], -cur[2], -cur[3]];
            }
        }

        let times: Vec<f32> = raw_keys.iter().map(|k| k.0).collect();
        let pos_vals: Vec<[f32; 3]> = raw_keys.iter().map(|k| k.1).collect();
        let rot_vals: Vec<[f32; 4]> = raw_keys.iter().map(|k| k.2).collect();

        let t_acc = b.push_scalar_f32_accessor(&times, true, "cam-tour-t");
        let p_acc = b.push_f32x3_accessor(&pos_vals, None, false, "cam-tour-pos");
        let r_acc = b.push_vec4_f32_accessor(&rot_vals, "cam-tour-rot");

        let mut anim = animation::Animation {
            name: Some("camera-tour".to_owned()),
            channels: Vec::new(),
            samplers: Vec::new(),
            extensions: Default::default(),
            extras: Default::default(),
        };
        anim.samplers.push(animation::Sampler {
            input: t_acc,
            interpolation: Checked::Valid(interpolation),
            output: p_acc,
            extensions: Default::default(),
            extras: Default::default(),
        });
        anim.channels.push(animation::Channel {
            sampler: Index::new(0),
            target: animation::Target {
                node: cam_node,
                path: Checked::Valid(animation::Property::Translation),
                extensions: Default::default(),
                extras: Default::default(),
            },
            extensions: Default::default(),
            extras: Default::default(),
        });
        anim.samplers.push(animation::Sampler {
            input: t_acc,
            interpolation: Checked::Valid(interpolation),
            output: r_acc,
            extensions: Default::default(),
            extras: Default::default(),
        });
        anim.channels.push(animation::Channel {
            sampler: Index::new(1),
            target: animation::Target {
                node: cam_node,
                path: Checked::Valid(animation::Property::Rotation),
                extensions: Default::default(),
                extras: Default::default(),
            },
            extensions: Default::default(),
            extras: Default::default(),
        });
        b.root.animations.push(anim);
    }

    if !animated_objects.is_empty() {
        let mut anim = animation::Animation {
            name: Some("object-motion".to_owned()),
            channels: Vec::new(),
            samplers: Vec::new(),
            extensions: Default::default(),
            extras: Default::default(),
        };
        for (i, &(node_idx, p0, p1)) in animated_objects.iter().enumerate() {
            let (times, vals): (Vec<f32>, Vec<[f32; 3]>) = if loop_mode == "once" {
                (
                    vec![0.0, 1.0 * time_scale],
                    vec![
                        [p0[0] as f32, p0[1] as f32, p0[2] as f32],
                        [p1[0] as f32, p1[1] as f32, p1[2] as f32],
                    ],
                )
            } else {
                (
                    vec![0.0, 0.5 * time_scale, 1.0 * time_scale],
                    vec![
                        [p0[0] as f32, p0[1] as f32, p0[2] as f32],
                        [p1[0] as f32, p1[1] as f32, p1[2] as f32],
                        [p0[0] as f32, p0[1] as f32, p0[2] as f32],
                    ],
                )
            };
            let t_acc = b.push_scalar_f32_accessor(&times, true, &format!("obj-motion-{i}-t"));
            let p_acc = b.push_f32x3_accessor(&vals, None, false, &format!("obj-motion-{i}-pos"));
            let s_idx = Index::new(anim.samplers.len() as u32);
            anim.samplers.push(animation::Sampler {
                input: t_acc,
                interpolation: Checked::Valid(interpolation),
                output: p_acc,
                extensions: Default::default(),
                extras: Default::default(),
            });
            anim.channels.push(animation::Channel {
                sampler: s_idx,
                target: animation::Target {
                    node: node_idx,
                    path: Checked::Valid(animation::Property::Translation),
                    extensions: Default::default(),
                    extras: Default::default(),
                },
                extensions: Default::default(),
                extras: Default::default(),
            });
        }
        b.root.animations.push(anim);
    }
}

fn pack_glb(root: &Root, bin: &[u8]) -> Result<Vec<u8>> {
    let mut json_bytes = serde_json::to_vec(root)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize glTF JSON: {e}")))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let total_u32 = u32::try_from(total_len)
        .map_err(|_| Refusal::invalid("GLB exceeds 4 GiB container limit"))?;
    let json_u32 = u32::try_from(json_bytes.len())
        .map_err(|_| Refusal::invalid("GLB JSON chunk exceeds 4 GiB"))?;
    let bin_u32 =
        u32::try_from(bin.len()).map_err(|_| Refusal::invalid("GLB BIN chunk exceeds 4 GiB"))?;

    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&total_u32.to_le_bytes());
    glb.extend_from_slice(&json_u32.to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&bin_u32.to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(bin);
    Ok(glb)
}

fn to_extras(val: &Value) -> Result<json_gltf::Extras> {
    let text = serde_json::to_string(val)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize extras JSON: {e}")))?;
    let raw = serde_json::value::RawValue::from_string(text)
        .map_err(|e| Refusal::unavailable(format!("invalid raw extras JSON: {e}")))?;
    Ok(Some(raw))
}

fn detect_image_mime(bytes: &[u8], rel: &str) -> Result<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok("image/jpeg")
    } else {
        Err(Refusal::invalid(format!(
            "texture/backdrop asset {rel:?} must be PNG or JPEG for glTF 2.0"
        )))
    }
}

fn validate_rotated_box_in_bounds(
    label: &str,
    pos: [f64; 3],
    half_xz_h: [f64; 3],
    yaw_deg: f64,
    bounds: &cgsv::brief::DimensionsM,
) -> Result<()> {
    let hx = half_xz_h[0];
    let h = half_xz_h[1];
    let hz = half_xz_h[2];
    let rad = yaw_deg.to_radians();
    let (s, c) = (rad.sin(), rad.cos());
    let bound_hx = bounds.x * 0.5 + 0.05;
    let bound_hz = bounds.z * 0.5 + 0.05;
    for sx in [-hx, hx] {
        for sz in [-hz, hz] {
            let wx = pos[0] + sx * c + sz * s;
            let wz = pos[2] - sx * s + sz * c;
            if wx.abs() > bound_hx || wz.abs() > bound_hz {
                return Err(Refusal::invalid(format!(
                    "{label} at {pos:?} extends outside scene boundsM ({} x {} x {})",
                    bounds.x, bounds.y, bounds.z
                )));
            }
        }
    }
    if pos[1] < -0.05 || pos[1] + h > bounds.y + 0.05 {
        return Err(Refusal::invalid(format!(
            "{label} vertical span {:.2}..{:.2} exceeds boundsM.y ({:.2})",
            pos[1],
            pos[1] + h,
            bounds.y
        )));
    }
    Ok(())
}

fn parse_hex_linear(hex: &str, label: &str) -> Result<[f64; 4]> {
    let rgba = Rgba::parse(hex)
        .map_err(|e| Refusal::invalid(format!("invalid colour {hex:?} on {label}: {e}")))?;
    Ok([
        srgb_to_linear(f64::from(rgba.r) / 255.0),
        srgb_to_linear(f64::from(rgba.g) / 255.0),
        srgb_to_linear(f64::from(rgba.b) / 255.0),
        f64::from(rgba.a) / 255.0,
    ])
}

fn mode_slug(m: SceneMode) -> &'static str {
    match m {
        SceneMode::World => "world",
        SceneMode::Vr => "vr",
        SceneMode::Ar => "ar",
        SceneMode::Hologram => "hologram",
    }
}

fn scale_tag_slug(t: ScaleTag) -> &'static str {
    match t {
        ScaleTag::Measured => "measured",
        ScaleTag::Seen => "seen",
        ScaleTag::Record => "record",
        ScaleTag::Inferred => "inferred",
    }
}

fn gltf_quat(q: [f64; 4]) -> json_gltf::scene::UnitQuaternion {
    json_gltf::scene::UnitQuaternion([q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32])
}

fn yaw_deg_to_quat(deg: f64) -> [f64; 4] {
    let half = deg.to_radians() * 0.5;
    [0.0, half.sin(), 0.0, half.cos()]
}

fn euler_deg_to_quat(deg: [f64; 3]) -> [f64; 4] {
    let hx = deg[0].to_radians() * 0.5;
    let hy = deg[1].to_radians() * 0.5;
    let hz = deg[2].to_radians() * 0.5;
    let qx = [hx.sin(), 0.0, 0.0, hx.cos()];
    let qy = [0.0, hy.sin(), 0.0, hy.cos()];
    let qz = [0.0, 0.0, hz.sin(), hz.cos()];
    quat_mul(qz, quat_mul(qy, qx))
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn look_at_neg_z_quat(pos: [f64; 3], target: [f64; 3]) -> [f64; 4] {
    let mut fwd = [target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]];
    let fl = (fwd[0] * fwd[0] + fwd[1] * fwd[1] + fwd[2] * fwd[2]).sqrt();
    if fl <= 1e-9 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    fwd = [fwd[0] / fl, fwd[1] / fl, fwd[2] / fl];
    let z = [-fwd[0], -fwd[1], -fwd[2]];
    let up_ref = if fwd[1].abs() > 0.995 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = cross(fwd, up_ref);
    let rl = (rx[0] * rx[0] + rx[1] * rx[1] + rx[2] * rx[2]).sqrt();
    let x = [rx[0] / rl, rx[1] / rl, rx[2] / rl];
    let y = cross(z, x);
    mat3_to_quat(x, y, z)
}

fn mat3_to_quat(x: [f64; 3], y: [f64; 3], z: [f64; 3]) -> [f64; 4] {
    let m00 = x[0];
    let m01 = y[0];
    let m02 = z[0];
    let m10 = x[1];
    let m11 = y[1];
    let m12 = z[1];
    let m20 = x[2];
    let m21 = y[2];
    let m22 = z[2];
    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
}
