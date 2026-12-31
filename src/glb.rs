//! Pure safe Rust glTF 2.0 binary (GLB) parser and spatial geometry helpers for `cgsv` checks.

use std::collections::BTreeSet;

use serde_json::Value;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

#[derive(Clone, Debug)]
pub struct GlbMaterial {
    pub name: Option<String>,
    pub base_color_factor: Option<[f64; 4]>,
    pub roughness_factor: Option<f64>,
    pub emissive_factor: Option<[f64; 3]>,
    pub alpha_mode: Option<String>,
    pub has_transmission: bool,
}

#[derive(Clone, Debug)]
pub struct GlbPrimitive {
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    pub uvs: Vec<[f64; 2]>,
    pub material: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct GlbMesh {
    pub name: Option<String>,
    pub primitives: Vec<GlbPrimitive>,
}

#[derive(Clone, Debug)]
pub struct GlbNode {
    pub name: Option<String>,
    pub role_tag: Option<String>,
    pub emissive_allowed: bool,
    pub translation: [f64; 3],
    pub rotation: [f64; 4],
    pub scale: [f64; 3],
    pub matrix: Option<[f64; 16]>,
    pub children: Vec<usize>,
    pub mesh: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct GlbAnimSampler {
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    pub value_dim: usize,
}

#[derive(Clone, Debug)]
pub struct GlbAnimChannel {
    pub target_node: usize,
    pub path: String,
    pub sampler: GlbAnimSampler,
}

#[derive(Clone, Debug)]
pub struct GlbModel {
    pub root: Value,
    pub materials: Vec<GlbMaterial>,
    pub meshes: Vec<GlbMesh>,
    pub nodes: Vec<GlbNode>,
    pub scenes: Vec<Vec<usize>>,
    pub animations: Vec<Vec<GlbAnimChannel>>,
    pub tile_size_m: Option<f64>,
    pub has_punctual_lights: bool,
}

/// World-space mesh instance in metres (`m`, standard glTF right-handed +Y up).
#[derive(Clone, Debug)]
pub struct WorldMesh {
    pub node_index: usize,
    pub name: String,
    pub role_tag: Option<String>,
    pub emissive_allowed: bool,
    pub positions_m: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    pub uvs: Vec<[f64; 2]>,
    pub material: Option<usize>,
}

impl GlbModel {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 12 {
            return Err("GLB shorter than 12-byte header".to_owned());
        }
        let magic = read_u32(bytes, 0)?;
        let version = read_u32(bytes, 4)?;
        let total_len = read_u32(bytes, 8)? as usize;
        if magic != GLB_MAGIC {
            return Err(format!("bad GLB magic 0x{magic:08x}, expected glTF"));
        }
        if version != 2 {
            return Err(format!("unsupported GLB version {version}, expected 2"));
        }
        if total_len != bytes.len() {
            return Err(format!(
                "GLB header length {total_len} != actual {} bytes",
                bytes.len()
            ));
        }

        let mut offset = 12usize;
        let mut json_bytes: Option<&[u8]> = None;
        let mut bin_bytes: &[u8] = &[];

        while offset < bytes.len() {
            if offset + 8 > bytes.len() {
                return Err("truncated GLB chunk header".to_owned());
            }
            let chunk_len = read_u32(bytes, offset)? as usize;
            let chunk_type = read_u32(bytes, offset + 4)?;
            offset += 8;
            let end = offset
                .checked_add(chunk_len)
                .ok_or_else(|| "GLB chunk length overflow".to_owned())?;
            if end > bytes.len() {
                return Err("truncated GLB chunk payload".to_owned());
            }
            let payload = &bytes[offset..end];
            offset = end;
            match chunk_type {
                CHUNK_JSON if json_bytes.is_none() => json_bytes = Some(payload),
                CHUNK_BIN if bin_bytes.is_empty() => bin_bytes = payload,
                _ => {}
            }
        }

        let json_slice = json_bytes.ok_or_else(|| "GLB missing JSON chunk".to_owned())?;
        let root: Value =
            serde_json::from_slice(json_slice).map_err(|e| format!("GLB invalid JSON: {e}"))?;

        let buffer_views = root
            .get("bufferViews")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let accessors = root
            .get("accessors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let materials = parse_materials(&root);
        let meshes = parse_meshes(&root, &accessors, &buffer_views, bin_bytes)?;
        let nodes = parse_nodes(&root)?;
        let scenes = parse_scenes(&root, nodes.len());
        check_node_cycles(&nodes)?;
        let animations =
            parse_animations(&root, &accessors, &buffer_views, bin_bytes, nodes.len())?;

        let tile_size_m = root
            .pointer("/asset/extras/tileSizeM")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0);
        let has_punctual_lights = root
            .pointer("/extensions/KHR_lights_punctual/lights")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());

        Ok(Self {
            root,
            materials,
            meshes,
            nodes,
            scenes,
            animations,
            tile_size_m,
            has_punctual_lights,
        })
    }

    pub fn animated_node_indices(&self) -> BTreeSet<usize> {
        self.animations
            .iter()
            .flat_map(|chs| chs.iter().map(|c| c.target_node))
            .collect()
    }

    pub fn world_meshes(&self) -> Vec<WorldMesh> {
        self.world_meshes_at_time(None)
    }

    pub fn world_meshes_at_time(&self, anim_t: Option<f32>) -> Vec<WorldMesh> {
        let mut out = Vec::new();
        let roots: Vec<usize> = if let Some(first) = self.scenes.first() {
            first.clone()
        } else {
            let mut is_child = vec![false; self.nodes.len()];
            for n in &self.nodes {
                for &c in &n.children {
                    if c < is_child.len() {
                        is_child[c] = true;
                    }
                }
            }
            (0..self.nodes.len()).filter(|&i| !is_child[i]).collect()
        };
        let parent = identity_mat4();
        let mut active = vec![false; self.nodes.len()];
        for r in roots {
            self.walk_node(r, parent, anim_t, &mut active, &mut out);
        }
        out
    }

    fn node_local_matrix(&self, idx: usize, anim_t: Option<f32>) -> [f64; 16] {
        let node = &self.nodes[idx];
        let is_animated = anim_t.is_some()
            && self
                .animations
                .iter()
                .any(|chs| chs.iter().any(|ch| ch.target_node == idx));
        if !is_animated && let Some(m) = node.matrix {
            return m;
        }
        let mut t = node.translation;
        let mut r = node.rotation;
        let mut s = node.scale;

        if let Some(time) = anim_t {
            for channels in &self.animations {
                for ch in channels {
                    if ch.target_node != idx {
                        continue;
                    }
                    let sampled = sample_channel(&ch.sampler, time, ch.path == "rotation");
                    match ch.path.as_str() {
                        "translation" if sampled.len() >= 3 => {
                            t = [sampled[0], sampled[1], sampled[2]];
                        }
                        "rotation" if sampled.len() >= 4 => {
                            r = normalize_quat([sampled[0], sampled[1], sampled[2], sampled[3]]);
                        }
                        "scale" if sampled.len() >= 3 => {
                            s = [sampled[0], sampled[1], sampled[2]];
                        }
                        _ => {}
                    }
                }
            }
        }
        trs_to_mat4(t, r, s)
    }

    fn walk_node(
        &self,
        idx: usize,
        parent: [f64; 16],
        anim_t: Option<f32>,
        active: &mut [bool],
        out: &mut Vec<WorldMesh>,
    ) {
        let Some(node) = self.nodes.get(idx) else {
            return;
        };
        if active[idx] {
            return;
        }
        active[idx] = true;
        let local = self.node_local_matrix(idx, anim_t);
        let world = mul_mat4(parent, local);
        if let Some(mesh_idx) = node.mesh
            && let Some(mesh) = self.meshes.get(mesh_idx)
        {
            for prim in &mesh.primitives {
                let positions_m: Vec<[f64; 3]> = prim
                    .positions
                    .iter()
                    .map(|&p| transform_point(world, p))
                    .collect();
                let normals: Vec<[f64; 3]> = prim
                    .normals
                    .iter()
                    .map(|&n| transform_normal(world, n))
                    .collect();
                out.push(WorldMesh {
                    node_index: idx,
                    name: node
                        .name
                        .clone()
                        .or_else(|| mesh.name.clone())
                        .unwrap_or_else(|| format!("node-{idx}")),
                    role_tag: node.role_tag.clone(),
                    emissive_allowed: node.emissive_allowed,
                    positions_m,
                    normals,
                    indices: prim.indices.clone(),
                    uvs: prim.uvs.clone(),
                    material: prim.material,
                });
            }
        }
        for &child in &node.children {
            self.walk_node(child, world, anim_t, active, out);
        }
        active[idx] = false;
    }

    pub fn animation_duration(&self) -> Option<f32> {
        let mut max_t: Option<f32> = None;
        for anim in &self.animations {
            for ch in anim {
                if let Some(&last) = ch.sampler.times.last() {
                    max_t = Some(max_t.map_or(last, |m| m.max(last)));
                }
            }
        }
        max_t.filter(|&t| t > 0.0)
    }
}

fn check_node_cycles(nodes: &[GlbNode]) -> Result<(), String> {
    fn dfs(idx: usize, nodes: &[GlbNode], state: &mut [u8]) -> Result<(), String> {
        match state.get(idx).copied() {
            None => return Err(format!("GLB node child index {idx} out of bounds")),
            Some(1) => return Err(format!("GLB node graph contains a cycle at node {idx}")),
            Some(2) => return Ok(()),
            _ => {}
        }
        state[idx] = 1;
        for &c in &nodes[idx].children {
            dfs(c, nodes, state)?;
        }
        state[idx] = 2;
        Ok(())
    }

    let mut state = vec![0u8; nodes.len()];
    for i in 0..nodes.len() {
        if state[i] == 0 {
            dfs(i, nodes, &mut state)?;
        }
    }
    Ok(())
}

fn parse_materials(root: &Value) -> Vec<GlbMaterial> {
    let Some(arr) = root.get("materials").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .map(|m| {
            let pbr = m.get("pbrMetallicRoughness");
            let base_color_factor = pbr
                .and_then(|p| p.get("baseColorFactor"))
                .and_then(Value::as_array)
                .and_then(|a| {
                    if a.len() == 4 {
                        Some([
                            a[0].as_f64()?,
                            a[1].as_f64()?,
                            a[2].as_f64()?,
                            a[3].as_f64()?,
                        ])
                    } else {
                        None
                    }
                });
            let roughness_factor = pbr
                .and_then(|p| p.get("roughnessFactor"))
                .and_then(Value::as_f64);
            let emissive_factor = m
                .get("emissiveFactor")
                .and_then(Value::as_array)
                .and_then(|a| {
                    if a.len() == 3 {
                        Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
                    } else {
                        None
                    }
                });
            let alpha_mode = m
                .get("alphaMode")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let has_transmission = m
                .pointer("/extensions/KHR_materials_transmission")
                .is_some();
            GlbMaterial {
                name: m.get("name").and_then(Value::as_str).map(str::to_owned),
                base_color_factor,
                roughness_factor,
                emissive_factor,
                alpha_mode,
                has_transmission,
            }
        })
        .collect()
}

fn parse_nodes(root: &Value) -> Result<Vec<GlbNode>, String> {
    let Some(arr) = root.get("nodes").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut nodes = Vec::with_capacity(arr.len());
    for n in arr {
        let name = n.get("name").and_then(Value::as_str).map(str::to_owned);
        let role_tag = n
            .pointer("/extras/cgsvRole")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                name.as_deref()
                    .filter(|s| s.starts_with("marking"))
                    .map(|_| "marking".to_owned())
            });
        let emissive_allowed = n
            .pointer("/extras/emissive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let translation = arr3(n.get("translation"), [0.0, 0.0, 0.0]);
        let rotation = arr4(n.get("rotation"), [0.0, 0.0, 0.0, 1.0]);
        let scale = arr3(n.get("scale"), [1.0, 1.0, 1.0]);
        let matrix = n.get("matrix").and_then(Value::as_array).and_then(|a| {
            if a.len() == 16 {
                let mut m = [0.0; 16];
                for (i, v) in a.iter().enumerate() {
                    m[i] = v.as_f64()?;
                }
                Some(m)
            } else {
                None
            }
        });
        let mut children = Vec::new();
        if let Some(child_arr) = n.get("children").and_then(Value::as_array) {
            for v in child_arr {
                let idx = v
                    .as_u64()
                    .ok_or_else(|| "GLB node child index must be non-negative integer".to_owned())?
                    as usize;
                children.push(idx);
            }
        }
        let mesh = n.get("mesh").and_then(Value::as_u64).map(|u| u as usize);
        nodes.push(GlbNode {
            name,
            role_tag,
            emissive_allowed,
            translation,
            rotation,
            scale,
            matrix,
            children,
            mesh,
        });
    }
    Ok(nodes)
}

fn parse_scenes(root: &Value, node_count: usize) -> Vec<Vec<usize>> {
    let Some(arr) = root.get("scenes").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .map(|s| {
            s.get("nodes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().map(|u| u as usize))
                        .filter(|&i| i < node_count)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect()
}

fn parse_meshes(
    root: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
) -> Result<Vec<GlbMesh>, String> {
    let Some(arr) = root.get("meshes").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut meshes = Vec::with_capacity(arr.len());
    for m in arr {
        let name = m.get("name").and_then(Value::as_str).map(str::to_owned);
        let prims_val = m
            .get("primitives")
            .and_then(Value::as_array)
            .ok_or_else(|| "mesh missing primitives array".to_owned())?;
        let mut primitives = Vec::with_capacity(prims_val.len());
        for p in prims_val {
            let pos_acc = p
                .pointer("/attributes/POSITION")
                .and_then(Value::as_u64)
                .ok_or_else(|| "primitive missing POSITION attribute".to_owned())?
                as usize;
            let positions = read_vec3_f32(accessors, buffer_views, bin, pos_acc)?;
            let normals = match p.pointer("/attributes/NORMAL").and_then(Value::as_u64) {
                Some(nrm_acc) => read_vec3_f32(accessors, buffer_views, bin, nrm_acc as usize)?,
                None => Vec::new(),
            };
            let indices = match p.get("indices").and_then(Value::as_u64) {
                Some(idx_acc) => read_indices(accessors, buffer_views, bin, idx_acc as usize)?,
                None => (0..positions.len() as u32).collect(),
            };
            for &idx in &indices {
                if (idx as usize) >= positions.len() {
                    return Err(format!(
                        "primitive index {idx} out of bounds for {} vertices",
                        positions.len()
                    ));
                }
            }
            let uvs = match p.pointer("/attributes/TEXCOORD_0").and_then(Value::as_u64) {
                Some(uv_acc) => read_vec2_f32(accessors, buffer_views, bin, uv_acc as usize)?,
                None => Vec::new(),
            };
            let material = p
                .get("material")
                .and_then(Value::as_u64)
                .map(|u| u as usize);
            primitives.push(GlbPrimitive {
                positions,
                normals,
                indices,
                uvs,
                material,
            });
        }
        meshes.push(GlbMesh { name, primitives });
    }
    Ok(meshes)
}

fn parse_animations(
    root: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    node_count: usize,
) -> Result<Vec<Vec<GlbAnimChannel>>, String> {
    let Some(anims) = root.get("animations").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for a in anims {
        let samplers = a
            .get("samplers")
            .and_then(Value::as_array)
            .ok_or_else(|| "GLB animation missing samplers".to_owned())?;
        let channels = a
            .get("channels")
            .and_then(Value::as_array)
            .ok_or_else(|| "GLB animation missing channels".to_owned())?;
        let mut parsed_channels = Vec::new();
        for ch in channels {
            let Some(target_node) = ch.pointer("/target/node").and_then(Value::as_u64) else {
                continue;
            };
            let target_node = target_node as usize;
            if target_node >= node_count {
                return Err(format!(
                    "GLB animation target node {target_node} out of bounds"
                ));
            }
            let path = ch
                .pointer("/target/path")
                .and_then(Value::as_str)
                .ok_or_else(|| "GLB animation channel missing target.path".to_owned())?;
            let samp_idx = ch
                .get("sampler")
                .and_then(Value::as_u64)
                .ok_or_else(|| "GLB animation channel missing sampler".to_owned())?
                as usize;
            let samp = samplers
                .get(samp_idx)
                .ok_or_else(|| format!("GLB animation sampler {samp_idx} out of bounds"))?;
            let in_acc = samp
                .get("input")
                .and_then(Value::as_u64)
                .ok_or_else(|| "GLB animation sampler missing input".to_owned())?
                as usize;
            let out_acc = samp
                .get("output")
                .and_then(Value::as_u64)
                .ok_or_else(|| "GLB animation sampler missing output".to_owned())?
                as usize;
            let times = read_scalar_f32(accessors, buffer_views, bin, in_acc)?;
            let dim = if path == "rotation" { 4 } else { 3 };
            let values = read_flat_f32(accessors, buffer_views, bin, out_acc, dim)?;
            let needed = times
                .len()
                .checked_mul(dim)
                .ok_or_else(|| "GLB animation keyframe count overflow".to_owned())?;
            if times.is_empty() || values.len() < needed {
                return Err(format!(
                    "GLB animation sampler mismatch: {} timestamps, {} values (need {needed})",
                    times.len(),
                    values.len()
                ));
            }
            parsed_channels.push(GlbAnimChannel {
                target_node,
                path: path.to_owned(),
                sampler: GlbAnimSampler {
                    times,
                    values,
                    value_dim: dim,
                },
            });
        }
        out.push(parsed_channels);
    }
    Ok(out)
}

fn accessor_slice<'a>(
    accessors: &'a [Value],
    buffer_views: &[Value],
    bin: &'a [u8],
    acc_idx: usize,
) -> Result<(&'a Value, &'a [u8], usize, usize), String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("accessor {acc_idx} out of bounds"))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("accessor {acc_idx} missing bufferView"))? as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| format!("bufferView {bv_idx} out of bounds"))?;
    let bv_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let bv_len =
        bv.get("byteLength")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("bufferView {bv_idx} missing byteLength"))? as usize;
    let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let count = acc
        .get("count")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("accessor {acc_idx} missing count"))? as usize;
    let stride = bv.get("byteStride").and_then(Value::as_u64).unwrap_or(0) as usize;
    let end = bv_off
        .checked_add(bv_len)
        .ok_or_else(|| "bufferView overflow".to_owned())?;
    let start = bv_off
        .checked_add(acc_off)
        .ok_or_else(|| "accessor offset overflow".to_owned())?;
    if end > bin.len() || acc_off > bv_len {
        return Err(format!("accessor {acc_idx} exceeds GLB BIN chunk"));
    }
    Ok((acc, &bin[start..end], count, stride))
}

fn checked_span(
    data_len: usize,
    count: usize,
    stride: usize,
    elem_bytes: usize,
) -> Result<(), String> {
    if count == 0 {
        return Ok(());
    }
    if stride < elem_bytes {
        return Err(format!(
            "bufferView byteStride ({stride}) < element size ({elem_bytes})"
        ));
    }
    let last = (count - 1)
        .checked_mul(stride)
        .and_then(|s| s.checked_add(elem_bytes))
        .ok_or_else(|| "accessor span overflow".to_owned())?;
    if last > data_len {
        return Err("accessor exceeds bufferView bounds".to_owned());
    }
    Ok(())
}

fn read_vec3_f32(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<[f64; 3]>, String> {
    let (acc, data, count, raw_stride) = accessor_slice(accessors, buffer_views, bin, acc_idx)?;
    if acc.get("componentType").and_then(Value::as_u64) != Some(5126) {
        return Err(format!(
            "POSITION accessor {acc_idx}: expected FLOAT (5126)"
        ));
    }
    let stride = if raw_stride == 0 { 12 } else { raw_stride };
    checked_span(data.len(), count, stride, 12)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * stride;
        out.push([
            f64::from(read_f32(data, off)?),
            f64::from(read_f32(data, off + 4)?),
            f64::from(read_f32(data, off + 8)?),
        ]);
    }
    Ok(out)
}

fn read_vec2_f32(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<[f64; 2]>, String> {
    let (acc, data, count, raw_stride) = accessor_slice(accessors, buffer_views, bin, acc_idx)?;
    if acc.get("componentType").and_then(Value::as_u64) != Some(5126) {
        return Err("TEXCOORD_0 expected FLOAT".to_owned());
    }
    let stride = if raw_stride == 0 { 8 } else { raw_stride };
    checked_span(data.len(), count, stride, 8)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * stride;
        out.push([
            f64::from(read_f32(data, off)?),
            f64::from(read_f32(data, off + 4)?),
        ]);
    }
    Ok(out)
}

fn read_scalar_f32(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<f32>, String> {
    read_flat_f32(accessors, buffer_views, bin, acc_idx, 1)
}

fn read_flat_f32(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
    dim: usize,
) -> Result<Vec<f32>, String> {
    let (acc, data, count, raw_stride) = accessor_slice(accessors, buffer_views, bin, acc_idx)?;
    if acc.get("componentType").and_then(Value::as_u64) != Some(5126) {
        return Err("expected FLOAT".to_owned());
    }
    let elem_bytes = dim * 4;
    let stride = if raw_stride == 0 {
        elem_bytes
    } else {
        raw_stride
    };
    checked_span(data.len(), count, stride, elem_bytes)?;
    let mut out = Vec::with_capacity(count.saturating_mul(dim));
    for i in 0..count {
        let off = i * stride;
        for k in 0..dim {
            out.push(read_f32(data, off + k * 4)?);
        }
    }
    Ok(out)
}

fn read_indices(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<u32>, String> {
    let (acc, data, count, raw_stride) = accessor_slice(accessors, buffer_views, bin, acc_idx)?;
    let comp_type = acc
        .get("componentType")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5121 => {
            let stride = if raw_stride == 0 { 1 } else { raw_stride };
            checked_span(data.len(), count, stride, 1)?;
            for i in 0..count {
                out.push(u32::from(data[i * stride]));
            }
        }
        5123 => {
            let stride = if raw_stride == 0 { 2 } else { raw_stride };
            checked_span(data.len(), count, stride, 2)?;
            for i in 0..count {
                let off = i * stride;
                out.push(u32::from(u16::from_le_bytes([data[off], data[off + 1]])));
            }
        }
        5125 => {
            let stride = if raw_stride == 0 { 4 } else { raw_stride };
            checked_span(data.len(), count, stride, 4)?;
            for i in 0..count {
                out.push(read_u32(data, i * stride)?);
            }
        }
        other => return Err(format!("unsupported index componentType {other}")),
    }
    Ok(out)
}

fn read_u32(data: &[u8], off: usize) -> Result<u32, String> {
    let b = data
        .get(off..off + 4)
        .ok_or_else(|| "unexpected EOF reading u32".to_owned())?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f32(data: &[u8], off: usize) -> Result<f32, String> {
    let b = data
        .get(off..off + 4)
        .ok_or_else(|| "unexpected EOF reading f32".to_owned())?;
    Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn arr3(v: Option<&Value>, def: [f64; 3]) -> [f64; 3] {
    v.and_then(Value::as_array)
        .and_then(|a| {
            if a.len() == 3 {
                Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
            } else {
                None
            }
        })
        .unwrap_or(def)
}

fn arr4(v: Option<&Value>, def: [f64; 4]) -> [f64; 4] {
    v.and_then(Value::as_array)
        .and_then(|a| {
            if a.len() == 4 {
                Some([
                    a[0].as_f64()?,
                    a[1].as_f64()?,
                    a[2].as_f64()?,
                    a[3].as_f64()?,
                ])
            } else {
                None
            }
        })
        .unwrap_or(def)
}

fn sample_channel(samp: &GlbAnimSampler, time: f32, is_rotation: bool) -> Vec<f64> {
    if samp.times.is_empty() || samp.values.len() < samp.value_dim {
        return Vec::new();
    }
    if time <= samp.times[0] || samp.times.len() == 1 {
        return samp.values[..samp.value_dim]
            .iter()
            .map(|&x| f64::from(x))
            .collect();
    }
    let last_idx = samp.times.len() - 1;
    let last_end = (last_idx + 1).saturating_mul(samp.value_dim);
    if time >= samp.times[last_idx] && last_end <= samp.values.len() {
        let base = last_idx * samp.value_dim;
        return samp.values[base..last_end]
            .iter()
            .map(|&x| f64::from(x))
            .collect();
    }
    for i in 0..last_idx {
        let t0 = samp.times[i];
        let t1 = samp.times[i + 1];
        if time >= t0 && time <= t1 {
            let b0 = i * samp.value_dim;
            let b1 = (i + 1) * samp.value_dim;
            if b1 + samp.value_dim > samp.values.len() {
                return Vec::new();
            }
            let alpha = if (t1 - t0).abs() > 1e-9 {
                f64::from((time - t0) / (t1 - t0))
            } else {
                0.0
            };
            let flip = if is_rotation && samp.value_dim == 4 {
                let d: f64 = (0..4)
                    .map(|k| f64::from(samp.values[b0 + k]) * f64::from(samp.values[b1 + k]))
                    .sum();
                if d < 0.0 { -1.0 } else { 1.0 }
            } else {
                1.0
            };
            return (0..samp.value_dim)
                .map(|k| {
                    let v0 = f64::from(samp.values[b0 + k]);
                    let v1 = f64::from(samp.values[b1 + k]) * flip;
                    v0 + (v1 - v0) * alpha
                })
                .collect();
        }
    }
    Vec::new()
}

fn identity_mat4() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]
}

fn normalize_quat(q: [f64; 4]) -> [f64; 4] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n > 1e-12 {
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn trs_to_mat4(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let [x, y, z, w] = normalize_quat(q);
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;
    let xx = x * x2;
    let xy = x * y2;
    let xz = x * z2;
    let yy = y * y2;
    let yz = y * z2;
    let zz = z * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;
    [
        (1.0 - (yy + zz)) * s[0],
        (xy + wz) * s[0],
        (xz - wy) * s[0],
        0.0,
        (xy - wz) * s[1],
        (1.0 - (xx + zz)) * s[1],
        (yz + wx) * s[1],
        0.0,
        (xz + wy) * s[2],
        (yz - wx) * s[2],
        (1.0 - (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

fn mul_mat4(a: [f64; 16], b: [f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = sum;
        }
    }
    out
}

fn transform_point(m: [f64; 16], p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn transform_normal(m: [f64; 16], n: [f64; 3]) -> [f64; 3] {
    // Cofactor matrix C = det(M) * (M^-1)^T transforms normals correctly across non-uniform scale;
    // negate when det(M) < 0 so mirrored transforms preserve outward orientation.
    let c00 = m[5] * m[10] - m[9] * m[6];
    let c01 = m[9] * m[2] - m[1] * m[10];
    let c02 = m[1] * m[6] - m[5] * m[2];
    let c10 = m[8] * m[6] - m[4] * m[10];
    let c11 = m[0] * m[10] - m[8] * m[2];
    let c12 = m[4] * m[2] - m[0] * m[6];
    let c20 = m[4] * m[9] - m[8] * m[5];
    let c21 = m[8] * m[1] - m[0] * m[9];
    let c22 = m[0] * m[5] - m[4] * m[1];
    let det = m[0] * c00 + m[4] * c01 + m[8] * c02;
    let sign = if det < 0.0 { -1.0 } else { 1.0 };
    let nx = sign * (c00 * n[0] + c01 * n[1] + c02 * n[2]);
    let ny = sign * (c10 * n[0] + c11 * n[1] + c12 * n[2]);
    let nz = sign * (c20 * n[0] + c21 * n[1] + c22 * n[2]);
    normalize([nx, ny, nz]).unwrap_or([0.0, 1.0, 0.0])
}

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

pub fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm(a);
    (n > 1e-12).then(|| [a[0] / n, a[1] / n, a[2] / n])
}

pub fn mesh_aabb(verts: &[[f64; 3]]) -> Option<([f64; 3], [f64; 3])> {
    let first = *verts.first()?;
    let mut lo = first;
    let mut hi = first;
    for &v in verts {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    Some((lo, hi))
}

pub fn aabb_overlap_strict(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3]), eps: f64) -> bool {
    (0..3).all(|k| a.1[k] > b.0[k] + eps && b.1[k] > a.0[k] + eps)
}

pub fn aabb_overlap_touching(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3]), tol: f64) -> bool {
    (0..3).all(|k| a.1[k] >= b.0[k] - tol && b.1[k] >= a.0[k] - tol)
}

pub fn ray_triangle_hit(orig: [f64; 3], dir: [f64; 3], tri: [[f64; 3]; 3]) -> Option<f64> {
    let e1 = sub(tri[1], tri[0]);
    let e2 = sub(tri[2], tri[0]);
    let h = cross(dir, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-9 {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(orig, tri[0]);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(dir, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(e2, q);
    (t > 1e-5).then_some(t)
}

/// Separating-axis triangle-triangle overlap test (strict interior crossing).
pub fn triangles_cross(t1: [[f64; 3]; 3], t2: [[f64; 3]; 3]) -> bool {
    let n1 = cross(sub(t1[1], t1[0]), sub(t1[2], t1[0]));
    let n2 = cross(sub(t2[1], t2[0]), sub(t2[2], t2[0]));
    if norm(n1) < 1e-9 || norm(n2) < 1e-9 {
        return false;
    }
    let eps = 1e-6;
    if separated_on_axis(t1, t2, n1, eps) || separated_on_axis(t1, t2, n2, eps) {
        return false;
    }
    let e1 = [sub(t1[1], t1[0]), sub(t1[2], t1[1]), sub(t1[0], t1[2])];
    let e2 = [sub(t2[1], t2[0]), sub(t2[2], t2[1]), sub(t2[0], t2[2])];
    for a in e1 {
        for b in e2 {
            let axis = cross(a, b);
            if norm(axis) > 1e-9 && separated_on_axis(t1, t2, axis, eps) {
                return false;
            }
        }
    }
    true
}

fn separated_on_axis(t1: [[f64; 3]; 3], t2: [[f64; 3]; 3], axis: [f64; 3], eps: f64) -> bool {
    let scale = norm(axis);
    let tol = eps * scale;
    let p1 = [dot(t1[0], axis), dot(t1[1], axis), dot(t1[2], axis)];
    let p2 = [dot(t2[0], axis), dot(t2[1], axis), dot(t2[2], axis)];
    let min1 = p1[0].min(p1[1]).min(p1[2]);
    let max1 = p1[0].max(p1[1]).max(p1[2]);
    let min2 = p2[0].min(p2[1]).min(p2[2]);
    let max2 = p2[0].max(p2[1]).max(p2[2]);
    max1 <= min2 + tol || max2 <= min1 + tol
}

pub fn point_inside_mesh(p: [f64; 3], mesh: &WorldMesh) -> bool {
    let dir = [0.731, 0.517, 0.445];
    let mut hits = 0usize;
    for c in mesh.indices.as_chunks::<3>().0 {
        let tri = [
            mesh.positions_m[c[0] as usize],
            mesh.positions_m[c[1] as usize],
            mesh.positions_m[c[2] as usize],
        ];
        if ray_triangle_hit(p, dir, tri).is_some() {
            hits += 1;
        }
    }
    hits % 2 == 1
}

fn tri_aabb(t: [[f64; 3]; 3]) -> ([f64; 3], [f64; 3]) {
    let mut lo = t[0];
    let mut hi = t[0];
    for v in &t[1..] {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    (lo, hi)
}

fn point_on_mesh_surface(p: [f64; 3], mesh: &WorldMesh, tol: f64) -> bool {
    for c in mesh.indices.as_chunks::<3>().0 {
        let tri = [
            mesh.positions_m[c[0] as usize],
            mesh.positions_m[c[1] as usize],
            mesh.positions_m[c[2] as usize],
        ];
        if point_triangle_distance(p, tri) <= tol {
            return true;
        }
    }
    false
}

fn coplanar_triangles_overlap(ta: [[f64; 3]; 3], tb: [[f64; 3]; 3], na: [f64; 3]) -> bool {
    let ax = na[0].abs();
    let ay = na[1].abs();
    let az = na[2].abs();
    let (u, v) = if ax >= ay && ax >= az {
        (1, 2)
    } else if ay >= az {
        (0, 2)
    } else {
        (0, 1)
    };
    let pa = [
        [ta[0][u], ta[0][v]],
        [ta[1][u], ta[1][v]],
        [ta[2][u], ta[2][v]],
    ];
    let pb = [
        [tb[0][u], tb[0][v]],
        [tb[1][u], tb[1][v]],
        [tb[2][u], tb[2][v]],
    ];
    let eps = 1e-5;
    for tri in [&pa, &pb] {
        for i in 0..3 {
            let p0 = tri[i];
            let p1 = tri[(i + 1) % 3];
            let edge = [p1[0] - p0[0], p1[1] - p0[1]];
            let len = (edge[0] * edge[0] + edge[1] * edge[1]).sqrt();
            if len < 1e-9 {
                continue;
            }
            let axis = [-edge[1] / len, edge[0] / len];
            let mut min_a = f64::INFINITY;
            let mut max_a = f64::NEG_INFINITY;
            for p in pa {
                let d = p[0] * axis[0] + p[1] * axis[1];
                min_a = min_a.min(d);
                max_a = max_a.max(d);
            }
            let mut min_b = f64::INFINITY;
            let mut max_b = f64::NEG_INFINITY;
            for p in pb {
                let d = p[0] * axis[0] + p[1] * axis[1];
                min_b = min_b.min(d);
                max_b = max_b.max(d);
            }
            if max_a <= min_b + eps || max_b <= min_a + eps {
                return false;
            }
        }
    }
    true
}

/// Checks for triangle crossings, interior enclosure, or coplanar z-fighting (`<= 1 mm` = `0.001 m`).
pub fn meshes_interpenetrate(a: &WorldMesh, b: &WorldMesh) -> Option<&'static str> {
    // A marking stands on its part by the depth the part's description asks for, often a few tenths of a millimetre: that is a
    // relief, not two faces in one place. Only a marking without any height still flickers.
    let is_marking = |m: &WorldMesh| m.role_tag.as_deref() == Some("marking");
    let too_close_m = if is_marking(a) || is_marking(b) {
        0.000_05
    } else {
        0.001
    };
    let aabb_a = mesh_aabb(&a.positions_m)?;
    let aabb_b = mesh_aabb(&b.positions_m)?;
    if !aabb_overlap_touching(aabb_a, aabb_b, 0.001) {
        return None;
    }

    for ca in a.indices.as_chunks::<3>().0 {
        let ta = [
            a.positions_m[ca[0] as usize],
            a.positions_m[ca[1] as usize],
            a.positions_m[ca[2] as usize],
        ];
        let Some(na) = normalize(cross(sub(ta[1], ta[0]), sub(ta[2], ta[0]))) else {
            continue;
        };
        let ta_box = tri_aabb(ta);
        for cb in b.indices.as_chunks::<3>().0 {
            let tb = [
                b.positions_m[cb[0] as usize],
                b.positions_m[cb[1] as usize],
                b.positions_m[cb[2] as usize],
            ];
            let tb_box = tri_aabb(tb);
            if !aabb_overlap_touching(ta_box, tb_box, 0.001) {
                continue;
            }
            if aabb_overlap_touching(ta_box, tb_box, 1e-6) && triangles_cross(ta, tb) {
                return Some("crossing triangles");
            }
            if let Some(nb) = normalize(cross(sub(tb[1], tb[0]), sub(tb[2], tb[0])))
                && dot(na, nb) > 0.999
            {
                let dist = dot(sub(tb[0], ta[0]), na).abs();
                if dist <= too_close_m && coplanar_triangles_overlap(ta, tb, na) {
                    return Some("coplanar same-facing z-fighting");
                }
            }
        }
    }

    if aabb_overlap_strict(aabb_a, aabb_b, 0.0001) {
        let ov_mid = [
            0.5 * (aabb_a.0[0].max(aabb_b.0[0]) + aabb_a.1[0].min(aabb_b.1[0])),
            0.5 * (aabb_a.0[1].max(aabb_b.0[1]) + aabb_a.1[1].min(aabb_b.1[1])),
            0.5 * (aabb_a.0[2].max(aabb_b.0[2]) + aabb_a.1[2].min(aabb_b.1[2])),
        ];
        if !point_on_mesh_surface(ov_mid, a, 1e-5)
            && !point_on_mesh_surface(ov_mid, b, 1e-5)
            && point_inside_mesh(ov_mid, a)
            && point_inside_mesh(ov_mid, b)
        {
            return Some("object volume overlaps inside another object");
        }
        for &va in &a.positions_m {
            if !point_on_mesh_surface(va, b, 1e-5) && point_inside_mesh(va, b) {
                return Some("object enclosed inside another object");
            }
        }
        for &vb in &b.positions_m {
            if !point_on_mesh_surface(vb, a, 1e-5) && point_inside_mesh(vb, a) {
                return Some("object enclosed inside another object");
            }
        }
    }
    None
}

pub fn point_triangle_distance(p: [f64; 3], tri: [[f64; 3]; 3]) -> f64 {
    let a = tri[0];
    let b = tri[1];
    let c = tri[2];
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);

    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return norm(ap);
    }

    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return norm(bp);
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return norm(sub(p, add(a, scale3(ab, v))));
    }

    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return norm(cp);
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return norm(sub(p, add(a, scale3(ac, w))));
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return norm(sub(p, add(b, scale3(sub(c, b), w))));
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    let closest = add(a, add(scale3(ab, v), scale3(ac, w)));
    norm(sub(p, closest))
}

fn segment_segment_distance(p1: [f64; 3], q1: [f64; 3], p2: [f64; 3], q2: [f64; 3]) -> f64 {
    let d1 = sub(q1, p1);
    let d2 = sub(q2, p2);
    let r = sub(p1, p2);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    let eps = 1e-12;
    let (s, t) = if a <= eps && e <= eps {
        (0.0, 0.0)
    } else if a <= eps {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = dot(d1, r);
        if e <= eps {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = dot(d1, d2);
            let denom = a * e - b * b;
            let mut s = if denom.abs() > eps {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    let c1 = add(p1, scale3(d1, s));
    let c2 = add(p2, scale3(d2, t));
    norm(sub(c1, c2))
}

fn seg_aabb_min_dist_sq(p1: [f64; 3], q1: [f64; 3], p2: [f64; 3], q2: [f64; 3]) -> f64 {
    let mut dist_sq = 0.0;
    for k in 0..3 {
        let lo1 = p1[k].min(q1[k]);
        let hi1 = p1[k].max(q1[k]);
        let lo2 = p2[k].min(q2[k]);
        let hi2 = p2[k].max(q2[k]);
        let gap = if hi1 < lo2 {
            lo2 - hi1
        } else if hi2 < lo1 {
            lo1 - hi2
        } else {
            0.0
        };
        dist_sq += gap * gap;
    }
    dist_sq
}

fn aabb_min_dist_sq(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> f64 {
    let mut dist_sq = 0.0;
    for k in 0..3 {
        let gap = if a.1[k] < b.0[k] {
            b.0[k] - a.1[k]
        } else if b.1[k] < a.0[k] {
            a.0[k] - b.1[k]
        } else {
            0.0
        };
        dist_sq += gap * gap;
    }
    dist_sq
}

pub fn mesh_min_distance_m(a: &WorldMesh, b: &WorldMesh) -> f64 {
    if meshes_interpenetrate(a, b).is_some() {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for chunk_b in b.indices.as_chunks::<3>().0 {
        let tb = [
            b.positions_m[chunk_b[0] as usize],
            b.positions_m[chunk_b[1] as usize],
            b.positions_m[chunk_b[2] as usize],
        ];
        for &va in &a.positions_m {
            best = best.min(point_triangle_distance(va, tb));
        }
    }
    for chunk_a in a.indices.as_chunks::<3>().0 {
        let ta = [
            a.positions_m[chunk_a[0] as usize],
            a.positions_m[chunk_a[1] as usize],
            a.positions_m[chunk_a[2] as usize],
        ];
        for &vb in &b.positions_m {
            best = best.min(point_triangle_distance(vb, ta));
        }
    }
    for ca in a.indices.as_chunks::<3>().0 {
        let ea = [(ca[0], ca[1]), (ca[1], ca[2]), (ca[2], ca[0])];
        let ta_box = tri_aabb([
            a.positions_m[ca[0] as usize],
            a.positions_m[ca[1] as usize],
            a.positions_m[ca[2] as usize],
        ]);
        for cb in b.indices.as_chunks::<3>().0 {
            let tb_box = tri_aabb([
                b.positions_m[cb[0] as usize],
                b.positions_m[cb[1] as usize],
                b.positions_m[cb[2] as usize],
            ]);
            if aabb_min_dist_sq(ta_box, tb_box) >= best * best {
                continue;
            }
            let eb = [(cb[0], cb[1]), (cb[1], cb[2]), (cb[2], cb[0])];
            for &(a0, a1) in &ea {
                let pa = a.positions_m[a0 as usize];
                let qa = a.positions_m[a1 as usize];
                for &(b0, b1) in &eb {
                    let pb = b.positions_m[b0 as usize];
                    let qb = b.positions_m[b1 as usize];
                    if seg_aabb_min_dist_sq(pa, qa, pb, qb) < best * best {
                        best = best.min(segment_segment_distance(pa, qa, pb, qb));
                    }
                }
            }
        }
    }
    best
}
