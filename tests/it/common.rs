use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::door::{Bundle, Door, FileDoor, Query};
use cgs::kit::{Env, Generator as _};
use cgs::noun::{By, Declaration, Determinism, Digest, KindDecl, Order, OrderId, Rights, Styles};
use cgs::parts::{LocalParts, Parts};
use cgs::sink::MemorySink;
use cgs::store::{FsStore, Store as _};
use cgs::tools::{CliTools, LocalTools, ToolBuilt, ToolFacts};
use cgs_colour::Rgba;
use cgsv::brief::{KIND, OpacityMode};
use cgsv::generator::VirtualScene;
use cgsv::plan::{SCENE_MEDIA_TYPE, ScenePlan, ToolMark};
use serde_json::{Map, Value, json};

pub fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn empty_bundle() -> Bundle {
    bundle_with_entries(Map::new())
}

pub fn bundle_with_entries(entries: Map<String, Value>) -> Bundle {
    Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": KIND },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [
            { "kind": "own", "source": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "kind": "own", "source": "cdsf", "commit": "3333333333333333333333333333333333333333" },
            { "kind": "own", "source": "cdsm", "commit": "4444444444444444444444444444444444444444" },
            { "kind": "own", "source": "cdsc", "commit": "5555555555555555555555555555555555555555" },
            { "kind": "own", "source": "cdsl", "commit": "6666666666666666666666666666666666666666" },
            { "kind": "own", "source": "cdst", "commit": "7777777777777777777777777777777777777777" }
        ],
        "pieces": [
            { "piece": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "piece": "cdsf", "commit": "3333333333333333333333333333333333333333" },
            { "piece": "cdsm", "commit": "4444444444444444444444444444444444444444" },
            { "piece": "cdsc", "commit": "5555555555555555555555555555555555555555" },
            { "piece": "cdsl", "commit": "6666666666666666666666666666666666666666" },
            { "piece": "cdst", "commit": "7777777777777777777777777777777777777777" }
        ],
        "rules": {},
        "provenance": {},
        "entries": entries
    }))
    .unwrap()
}

pub struct StaticDoor(pub Value);

impl Door for StaticDoor {
    fn bundle(&self, _query: &Query) -> cgs::Result<Bundle> {
        Bundle::from_value(self.0.clone())
    }
}

struct HarnessGen<F, R> {
    decl: cgs::noun::Declaration,
    uses: Option<cgs::descriptions::Uses>,
    func: std::sync::Mutex<Option<F>>,
    out: std::sync::Mutex<Option<R>>,
}

impl<F, R> cgs::kit::Generator for HarnessGen<F, R>
where
    F: FnOnce(&cgs::kit::Make<'_>) -> R + Send,
    R: Send,
{
    fn declaration(&self) -> cgs::noun::Declaration {
        self.decl.clone()
    }

    fn uses(&self) -> cgs::Result<Option<cgs::descriptions::Uses>> {
        Ok(self.uses.clone())
    }

    fn tools(&self) -> cgs::Result<Option<cgs::tools::ToolCatalog>> {
        VirtualScene::new().tools()
    }

    fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
        let cb = self
            .func
            .lock()
            .unwrap()
            .take()
            .expect("HarnessGen::assemble called once");
        *self.out.lock().unwrap() = Some(cb(make));
        Err(cgs::Refusal::unavailable("harness capture complete"))
    }

    fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
        cgsv::checks::all()
    }

    fn corrects_itself(&self) -> bool {
        false
    }
}

/// Runs `f` with a genuine `cgs::kit::Make<'_>` constructed by `cgs::kit::run`.
pub fn with_real_make<R, F>(order: &Order, bundle: &Bundle, f: F) -> R
where
    F: FnOnce(&cgs::kit::Make<'_>) -> R + Send + 'static,
    R: Send + 'static,
{
    let mut run_order = order.clone();
    if run_order.entries.is_empty() && !bundle.entries().is_empty() {
        run_order.entries = bundle
            .entries()
            .iter()
            .map(|(cat, e)| (cat.clone(), e.asked.clone()))
            .collect();
    }
    let world = World::new("real-make");
    let door_path = world.root.join("door.json");
    std::fs::write(&door_path, serde_json::to_vec(bundle.value()).unwrap()).unwrap();
    let door = FileDoor::new(door_path);
    let env = world.env(&run_order, &door);
    let inner = VirtualScene::new();
    let harness = HarnessGen {
        decl: inner.declaration(),
        uses: inner.uses().unwrap(),
        func: std::sync::Mutex::new(Some(f)),
        out: std::sync::Mutex::new(None),
    };
    let res = cgs::kit::run(&harness, &run_order, &env);
    harness.out.into_inner().unwrap().unwrap_or_else(|| {
        panic!("with_real_make closure did not run; cgs::kit::run returned {res:?}")
    })
}

pub struct World {
    pub root: PathBuf,
    pub store: FsStore,
    pub sink: MemorySink,
    pub parts: LocalParts,
    pub tools: LocalTools,
}

impl World {
    pub fn new(label: &str) -> Self {
        let root = temp_dir(label);
        let store = FsStore::new(root.join("store"));
        let sink = MemorySink::default();
        let parts = default_parts(&root);
        let tools = stand_in_tools();
        Self {
            root,
            store,
            sink,
            parts,
            tools,
        }
    }

    pub fn env<'a>(&'a self, order: &Order, door: &'a dyn Door) -> Env<'a> {
        self.env_with_parts(order, door, &self.parts)
    }

    pub fn env_with_parts<'a>(
        &'a self,
        order: &Order,
        door: &'a dyn Door,
        parts: &'a dyn Parts,
    ) -> Env<'a> {
        let context = Context {
            actor: Actor::rule("cgs.v.test"),
            cause: Cause::Outside(
                External::new("test", "order", &order.order.to_string()).unwrap(),
            ),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, door, context);
        env.parts = Some(parts);
        env.tools = Some(&self.tools);
        env
    }
}

pub fn real_gltf_tools() -> CliTools {
    CliTools::new()
        .with_letter("v")
        .with_program("gltf", PathBuf::from(env!("CARGO_BIN_EXE_cgsv-gltf")))
}

struct NullPartGen(&'static str, &'static str);

impl cgs::kit::Generator for NullPartGen {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.0.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.1.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: true,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
        Vec::new()
    }

    fn assemble(&self, _make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
        let (role, bytes, media_type, pixels) = match self.1 {
            "cad.part" => (
                "model",
                vec![0; 4],
                "model/gltf-binary",
                None,
            ),
            "image.picture" => (
                "picture",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\"/>".to_vec(),
                "image/svg+xml",
                Some(cgs::noun::Pixels {
                    width: 64,
                    height: 64,
                }),
            ),
            "sound.effect" => (
                "wav",
                b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\0\0\0".to_vec(),
                "audio/wav",
                None,
            ),
            _ => ("part", vec![0; 4], "application/octet-stream", None),
        };
        Ok(cgs::kit::Made {
            outputs: vec![cgs::kit::MadeOutput {
                role: role.to_owned(),
                bytes,
                media_type: media_type.to_owned(),
                pixels,
                duration_ms: None,
            }],
            alt: BTreeMap::from([("en".to_owned(), "null part".to_owned())]),
            captions: Vec::new(),
            language: Some("en".to_owned()),
            rights: Rights {
                holder: "House".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings: Map::new(),
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: Vec::new(),
        })
    }
}

pub fn default_parts(root: &Path) -> LocalParts {
    LocalParts::new()
        .route(
            "cad.part",
            root.join("cgsc"),
            root.join("store-c"),
            NullPartGen("c", "cad.part"),
        )
        .route(
            "image.picture",
            root.join("cgsi"),
            root.join("store-i"),
            NullPartGen("i", "image.picture"),
        )
        .route(
            "sound.effect",
            root.join("cgsz"),
            root.join("store-z"),
            NullPartGen("z", "sound.effect"),
        )
}

pub fn make_order(brief: Value) -> Order {
    let id = OrderId::mint().unwrap();
    serde_json::from_value(json!({
        "contract": 1,
        "order": id,
        "kind": KIND,
        "brief": brief,
        "requestedAt": "2026-12-29T10:30:00.000Z[Europe/Zurich]"
    }))
    .unwrap()
}

pub fn entry_from_toml(piece: &str, name: &str, toml_text: &str) -> Value {
    entry_from_toml_with_refs(piece, name, toml_text, Map::new())
}

pub fn entry_from_toml_with_refs(
    piece: &str,
    name: &str,
    toml_text: &str,
    references: Map<String, Value>,
) -> Value {
    let table: toml::Table = toml_text.parse().unwrap();
    let about = table.get("about").and_then(|v| v.as_str()).unwrap_or(name);
    let fields_tbl = table
        .get("fields")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let mut fields = Vec::new();
    for (fid, val) in fields_tbl {
        let jval = serde_json::to_value(val).unwrap();
        fields.push(json!({
            "id": fid,
            "value": jval,
            "level": name,
            "about": format!("field {fid}")
        }));
    }
    let digest = Digest::of(toml_text.as_bytes());
    json!({
        "piece": piece,
        "commit": "4444444444444444444444444444444444444444",
        "digest": digest.as_str(),
        "asked": name,
        "resolved": name,
        "about": about,
        "state": "draft",
        "fields": fields,
        "words": [],
        "examples": [],
        "references": references
    })
}

pub fn read_outputs(
    store: &FsStore,
    creation: cgs::noun::CreationId,
    version: cgs::noun::VersionId,
) -> BTreeMap<String, Vec<u8>> {
    let info = store
        .info(creation, cgs::store::VersionQuery::Version(version))
        .unwrap();
    let mut map = BTreeMap::new();
    for o in info.outputs {
        let bytes = store.read_blob(&o.descriptor.digest, 0, None).unwrap();
        map.insert(o.role, bytes);
    }
    map
}

#[derive(Clone, Debug)]
pub struct GlbMeshInput {
    pub name: String,
    pub role_tag: Option<String>,
    pub min_m: [f64; 3],
    pub max_m: [f64; 3],
    pub colour_hex: String,
    pub roughness: f64,
    pub opacity: String,
    pub emissive_allowed: bool,
    pub uv_scale_m: Option<f64>,
    pub anim_translation_m: Option<Vec<(f32, [f32; 3])>>,
}

#[derive(Clone, Debug, Default)]
pub struct GlbExtras {
    pub tile_size_m: Option<f64>,
    pub brand: Option<Value>,
    pub has_punctual_lights: bool,
    pub title: Option<String>,
    pub summary: Option<String>,
}

pub fn srgb_hex_to_linear(hex: &str) -> [f64; 4] {
    let rgba = Rgba::parse(hex).unwrap_or(Rgba {
        r: 31,
        g: 41,
        b: 55,
        a: 255,
    });
    [
        cgs_colour::srgb_to_linear(f64::from(rgba.r) / 255.0),
        cgs_colour::srgb_to_linear(f64::from(rgba.g) / 255.0),
        cgs_colour::srgb_to_linear(f64::from(rgba.b) / 255.0),
        f64::from(rgba.a) / 255.0,
    ]
}

fn pad4_bin(bin: &mut Vec<u8>) {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
}

fn push_f32(bin: &mut Vec<u8>, v: f32) {
    bin.extend_from_slice(&v.to_le_bytes());
}

fn push_box_with_uvs(
    min: [f32; 3],
    max: [f32; 3],
    uv_scale_m: Option<f64>,
) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u16>) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let s = uv_scale_m.unwrap_or(1.0) as f32;
    let inv = 1.0 / s.max(1e-4);

    // 24 split vertices (4 per face) so planar face UVs map 1:1 to world metres / tile_size_m.
    type Quad = [[f32; 3]; 4];
    let faces: [Quad; 6] = [
        // Front (+Z)
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        // Back (-Z)
        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
        // Right (+X)
        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
        // Left (-X)
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        // Top (+Y)
        [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
        // Bottom (-Y)
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
    ];

    let mut verts = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);

    for (f_idx, [a, b, c, d]) in faces.iter().enumerate() {
        let base = verts.len() as u16;
        verts.extend_from_slice(&[*a, *b, *c, *d]);
        let (u_len, v_len) = match f_idx {
            0 | 1 => ((x1 - x0).abs() * inv, (y1 - y0).abs() * inv),
            2 | 3 => ((z1 - z0).abs() * inv, (y1 - y0).abs() * inv),
            _ => ((x1 - x0).abs() * inv, (z1 - z0).abs() * inv),
        };
        uvs.extend_from_slice(&[[0.0, 0.0], [u_len, 0.0], [u_len, v_len], [0.0, v_len]]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, uvs, indices)
}

/// Builds a binary glTF 2.0 (GLB) buffer in metres (+Y up).
pub fn build_scene_glb(meshes_in: &[GlbMeshInput], extras: &GlbExtras) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut anim_channels = Vec::new();
    let mut anim_samplers = Vec::new();
    let mut uses_transmission = false;

    for (idx, m) in meshes_in.iter().enumerate() {
        let min_f = [m.min_m[0] as f32, m.min_m[1] as f32, m.min_m[2] as f32];
        let max_f = [m.max_m[0] as f32, m.max_m[1] as f32, m.max_m[2] as f32];
        let (verts, uvs, indices) = push_box_with_uvs(min_f, max_f, m.uv_scale_m);

        pad4_bin(&mut bin);
        let pos_off = bin.len();
        for v in &verts {
            push_f32(&mut bin, v[0]);
            push_f32(&mut bin, v[1]);
            push_f32(&mut bin, v[2]);
        }
        let pos_len = bin.len() - pos_off;
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({ "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len }));
        let mut vmin = [f32::INFINITY; 3];
        let mut vmax = [f32::NEG_INFINITY; 3];
        for v in &verts {
            for k in 0..3 {
                vmin[k] = vmin[k].min(v[k]);
                vmax[k] = vmax[k].max(v[k]);
            }
        }
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": verts.len(),
            "type": "VEC3",
            "min": [vmin[0], vmin[1], vmin[2]],
            "max": [vmax[0], vmax[1], vmax[2]],
        }));

        let mut attributes = json!({ "POSITION": pos_acc });
        if m.uv_scale_m.is_some() {
            pad4_bin(&mut bin);
            let uv_off = bin.len();
            for uv in &uvs {
                push_f32(&mut bin, uv[0]);
                push_f32(&mut bin, uv[1]);
            }
            let uv_len = bin.len() - uv_off;
            let uv_bv = buffer_views.len();
            buffer_views.push(json!({ "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len }));
            let uv_acc = accessors.len();
            accessors.push(json!({
                "bufferView": uv_bv,
                "componentType": 5126,
                "count": uvs.len(),
                "type": "VEC2",
            }));
            attributes["TEXCOORD_0"] = json!(uv_acc);
        }

        pad4_bin(&mut bin);
        let idx_off = bin.len();
        for &i in &indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({ "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5123,
            "count": indices.len(),
            "type": "SCALAR",
        }));

        let mut rgba = srgb_hex_to_linear(&m.colour_hex);
        let mut mat = json!({
            "pbrMetallicRoughness": {
                "baseColorFactor": rgba,
                "roughnessFactor": m.roughness,
                "metallicFactor": 0.0
            },
            "alphaMode": "OPAQUE"
        });
        if matches!(m.opacity.as_str(), "translucent" | "transparent") {
            uses_transmission = true;
            rgba[3] = if m.opacity == "transparent" {
                0.25
            } else {
                0.5
            };
            mat["pbrMetallicRoughness"]["baseColorFactor"] = json!(rgba);
            mat["alphaMode"] = json!("BLEND");
            mat["extensions"] = json!({
                "KHR_materials_transmission": { "transmissionFactor": 0.7 }
            });
        }
        if m.emissive_allowed {
            mat["emissiveFactor"] = json!([0.8, 0.8, 0.8]);
        }
        materials.push(mat);

        meshes.push(json!({
            "name": m.name,
            "primitives": [{
                "attributes": attributes,
                "indices": idx_acc,
                "material": idx
            }]
        }));

        let mut node = json!({
            "name": m.name,
            "mesh": idx
        });
        let mut node_extras = Map::new();
        if let Some(tag) = &m.role_tag {
            node_extras.insert("cgsvRole".to_owned(), json!(tag));
        }
        if m.emissive_allowed {
            node_extras.insert("emissive".to_owned(), json!(true));
        }
        if !node_extras.is_empty() {
            node["extras"] = Value::Object(node_extras);
        }
        let node_idx = nodes.len();
        nodes.push(node);

        if let Some(keys) = &m.anim_translation_m
            && keys.len() >= 2
        {
            pad4_bin(&mut bin);
            let t_off = bin.len();
            let mut t_min = f32::INFINITY;
            let mut t_max = f32::NEG_INFINITY;
            for &(t, _) in keys {
                push_f32(&mut bin, t);
                t_min = t_min.min(t);
                t_max = t_max.max(t);
            }
            let t_len = bin.len() - t_off;
            let t_bv = buffer_views.len();
            buffer_views.push(json!({ "buffer": 0, "byteOffset": t_off, "byteLength": t_len }));
            let t_acc = accessors.len();
            accessors.push(json!({
                "bufferView": t_bv,
                "componentType": 5126,
                "count": keys.len(),
                "type": "SCALAR",
                "min": [t_min],
                "max": [t_max],
            }));

            pad4_bin(&mut bin);
            let v_off = bin.len();
            for &(_, xyz) in keys {
                push_f32(&mut bin, xyz[0]);
                push_f32(&mut bin, xyz[1]);
                push_f32(&mut bin, xyz[2]);
            }
            let v_len = bin.len() - v_off;
            let v_bv = buffer_views.len();
            buffer_views.push(json!({ "buffer": 0, "byteOffset": v_off, "byteLength": v_len }));
            let v_acc = accessors.len();
            accessors.push(json!({
                "bufferView": v_bv,
                "componentType": 5126,
                "count": keys.len(),
                "type": "VEC3",
            }));

            let samp_idx = anim_samplers.len();
            anim_samplers.push(json!({
                "input": t_acc,
                "interpolation": "LINEAR",
                "output": v_acc
            }));
            anim_channels.push(json!({
                "sampler": samp_idx,
                "target": { "node": node_idx, "path": "translation" }
            }));
        }
    }

    pad4_bin(&mut bin);
    let mut asset_extras = Map::new();
    if let Some(ts) = extras.tile_size_m {
        asset_extras.insert("tileSizeM".to_owned(), json!(ts));
    }
    if let Some(brand) = &extras.brand {
        asset_extras.insert("brand".to_owned(), brand.clone());
    }
    if let Some(title) = &extras.title {
        asset_extras.insert("title".to_owned(), json!(title));
    }
    if let Some(summary) = &extras.summary {
        asset_extras.insert("summary".to_owned(), json!(summary));
    }
    let mut asset = json!({ "version": "2.0" });
    if !asset_extras.is_empty() {
        asset["extras"] = Value::Object(asset_extras);
    }

    let mut scene0 = json!({ "nodes": (0..nodes.len()).collect::<Vec<_>>() });
    if let Some(title) = &extras.title {
        scene0["name"] = json!(title);
    }
    let mut gltf = json!({
        "asset": asset,
        "scene": 0,
        "scenes": [scene0],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }]
    });

    if !anim_channels.is_empty() {
        gltf["animations"] = json!([{
            "channels": anim_channels,
            "samplers": anim_samplers
        }]);
    }

    let mut ext_used = Vec::new();
    if uses_transmission {
        ext_used.push("KHR_materials_transmission");
    }
    if extras.has_punctual_lights {
        ext_used.push("KHR_lights_punctual");
        gltf["extensions"] = json!({
            "KHR_lights_punctual": {
                "lights": [{ "type": "directional", "intensity": 2.0 }]
            }
        });
    }
    if !ext_used.is_empty() {
        gltf["extensionsUsed"] = json!(ext_used);
    }

    let mut json_bytes = serde_json::to_vec(&gltf).unwrap();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

/// Deterministic pure-Rust stand-in `ToolsPort` for `cgsv` integration tests.
pub fn stand_in_tools() -> LocalTools {
    let mut extra = Map::new();
    extra.insert("backend".to_owned(), json!("test-mesh"));
    extra.insert("outputFormat".to_owned(), json!(SCENE_MEDIA_TYPE));
    LocalTools::new().register(
        "gltf",
        Ok(ToolFacts {
            name: "gltf".to_owned(),
            version: "0.1.0".to_owned(),
            extra,
        }),
        |plan_val, work_dir| {
            let plan: ScenePlan = serde_json::from_value(plan_val.clone())
                .map_err(|e| cgs::Refusal::invalid(format!("invalid plan: {e}")))?;
            let look = &plan.design["look"];
            let cad = &plan.design["cad"];
            let ground_hex = look["ground"].as_str().unwrap_or("#D1D5DB").to_owned();
            let tile_size_m = plan.backdrops.first().map(|b| b.tile_size_m);
            let uv_scale = tile_size_m;

            let mut meshes = Vec::new();
            meshes.push(GlbMeshInput {
                name: "scene-floor".to_owned(),
                role_tag: Some("floor".to_owned()),
                min_m: [-plan.bounds_m.x * 0.5, -0.01, -plan.bounds_m.z * 0.5],
                max_m: [plan.bounds_m.x * 0.5, 0.0, plan.bounds_m.z * 0.5],
                colour_hex: ground_hex,
                roughness: 0.85,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: uv_scale,
                anim_translation_m: None,
            });

            let mark_method = cad["markingMethod"].as_str().unwrap_or("none");
            let mark_depth_mm = cad["markingDepthMm"].as_f64().unwrap_or(0.0);

            for obj in &plan.objects {
                let hx = obj.size_m.x * 0.5;
                let hz = obj.size_m.z * 0.5;
                let [px, py, pz] = obj.position_m;
                let min_m = [px - hx, py, pz - hz];
                let max_m = [px + hx, py + obj.size_m.y, pz + hz];
                let opacity = match obj.opacity {
                    OpacityMode::Opaque => "opaque",
                    OpacityMode::Translucent => "translucent",
                    OpacityMode::Transparent => "transparent",
                }
                .to_owned();
                let anim_translation_m = if obj
                    .words
                    .as_deref()
                    .is_some_and(|w| w.contains("animate-loop"))
                {
                    Some(vec![
                        (0.0, [0.0, 0.0, 0.0]),
                        (0.5, [0.3, 0.0, 0.0]),
                        (1.0, [0.0, 0.0, 0.0]),
                    ])
                } else {
                    None
                };

                meshes.push(GlbMeshInput {
                    name: obj.id.clone(),
                    role_tag: None,
                    min_m,
                    max_m,
                    colour_hex: obj.colour.clone(),
                    roughness: obj.roughness,
                    opacity: opacity.clone(),
                    emissive_allowed: obj.emissive,
                    uv_scale_m: uv_scale,
                    anim_translation_m,
                });

                if !plan.rough
                    && obj.marking_label.is_some()
                    && !matches!(mark_method, "none" | "printed")
                    && mark_depth_mm > 0.0
                {
                    let d_m = mark_depth_mm / 1000.0;
                    let mx = (hx * 0.5).max(d_m);
                    let mz = (hz * 0.5).max(d_m);
                    let (my0, my1) = if mark_method == "label" {
                        (max_m[1] + d_m, max_m[1] + d_m * 2.0)
                    } else {
                        (max_m[1], max_m[1] + d_m)
                    };
                    meshes.push(GlbMeshInput {
                        name: format!("marking-{}", obj.id),
                        role_tag: Some("marking".to_owned()),
                        min_m: [px - mx, my0, pz - mz],
                        max_m: [px + mx, my1, pz + mz],
                        colour_hex: obj.colour.clone(),
                        roughness: obj.roughness,
                        opacity,
                        emissive_allowed: false,
                        uv_scale_m: None,
                        anim_translation_m: None,
                    });
                }
            }

            let brand = plan.design.get("brand").and_then(|b| {
                let mut obj = Map::new();
                for k in ["displayName", "slogan", "shortName"] {
                    if let Some(s) = b.get(k).and_then(Value::as_str) {
                        obj.insert(k.to_owned(), json!(s));
                    }
                }
                if obj.is_empty() {
                    None
                } else {
                    Some(Value::Object(obj))
                }
            });

            let scene_bytes = build_scene_glb(
                &meshes,
                &GlbExtras {
                    tile_size_m,
                    brand,
                    has_punctual_lights: !plan.lights.is_empty(),
                    title: Some(plan.title.clone()),
                    summary: Some(plan.summary.clone()),
                },
            );
            let marks: Vec<ToolMark> = plan
                .requested_marks
                .iter()
                .map(|m| ToolMark {
                    id: m.id.clone(),
                    role: m.kind,
                    position_m: m.position_m,
                    length_m: m.length_m,
                    words: m.words.clone(),
                })
                .collect();

            let out_dir = work_dir.join("out");
            std::fs::create_dir_all(&out_dir)
                .map_err(|e| cgs::Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;
            std::fs::write(out_dir.join("scene.glb"), &scene_bytes)
                .map_err(|e| cgs::Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;
            Ok(ToolBuilt {
                result: json!({
                    "scenePath": "scene.glb",
                    "sceneMediaType": SCENE_MEDIA_TYPE,
                    "marks": marks,
                }),
                out_dir,
            })
        },
    )
}
