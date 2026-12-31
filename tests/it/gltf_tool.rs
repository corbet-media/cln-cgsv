use std::path::{Path, PathBuf};
use std::process::Command;

use cgs::door::FileDoor;
use cgs::kit::Generator as _;
use cgs::noun::{Mark, MarkKind, MarkPosition, Order, OrderId};
use cgs::store::{FsStore, OrderState, Store as _, VersionQuery};
use cgs::tools::{
    CliTools, LocalTools, ToolBuilt, ToolCatalog, ToolFacts, ToolSpec, ToolsPort as _,
};
use cgs_colour::{Rgba, srgb_to_linear};
use cgsv::brief::{
    CameraSpec, CameraWaypoint, DimensionsM, KIND, LightKind, LightSpec, MarkRole, ObjectPrimitive,
    OpacityMode, PlaceKind, ScaleTag, SceneMode,
};
use cgsv::generator::{GLTF_TOOL_TOML, TOOLS_DEFAULT_TOML, VirtualScene};
use cgsv::plan::{
    AttachedPart, PlanInput, RequestedMark, ResolvedActor, ResolvedBackdrop, ResolvedObject,
    ResolvedPlace, ResolvedSoundCue, SCENE_MEDIA_TYPE, ScenePlan, ToolMark, ToolResult,
};
use serde_json::{Map, Value, json};

use crate::common::{
    GlbExtras, GlbMeshInput, World, build_scene_glb, empty_bundle, make_order, real_gltf_tools,
    temp_dir, with_real_make,
};

fn read_scene_bytes(
    store: &FsStore,
    creation: cgs::noun::CreationId,
    version: cgs::noun::VersionId,
) -> Vec<u8> {
    let info = store
        .info(creation, VersionQuery::Version(version))
        .unwrap();
    let out = info
        .outputs
        .iter()
        .find(|o| o.role == "scene")
        .expect("missing scene output");
    store.read_blob(&out.descriptor.digest, 0, None).unwrap()
}

fn gltf_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cgsv-gltf"))
}

#[derive(Debug)]
struct BuiltScene {
    scene_bytes: Vec<u8>,
    marks: Vec<ToolMark>,
}

struct GltfPort {
    tools: CliTools,
    spec: ToolSpec,
}

impl GltfPort {
    fn new() -> Self {
        let cat = ToolCatalog::from_texts(TOOLS_DEFAULT_TOML, &[("gltf", GLTF_TOOL_TOML)]).unwrap();
        let spec = cat.tools.get("gltf").unwrap().clone();
        Self {
            tools: real_gltf_tools(),
            spec,
        }
    }

    fn facts(&self) -> cgs::Result<ToolFacts> {
        self.tools.facts_raw("gltf", Some(&self.spec))
    }

    fn build(&self, plan: &ScenePlan, work_dir: &Path) -> cgs::Result<BuiltScene> {
        let plan_val = serde_json::to_value(plan).unwrap();
        let built = self
            .tools
            .build_raw("gltf", Some(&self.spec), &plan_val, work_dir, None)?;
        let res: ToolResult = built.parse_result()?;
        let scene_bytes = built.read_file(&res.scene_path)?;
        Ok(BuiltScene {
            scene_bytes,
            marks: res.marks,
        })
    }
}

fn minimal_png_bytes(width: u32, height: u32) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        let mut crc_in = Vec::with_capacity(4 + payload.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(payload);
        out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
    }

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IEND", &[]);
    out
}

fn minimal_wav_bytes() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&96_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&[0u8, 0, 16, 0]);
    out
}

fn base_test_plan() -> ScenePlan {
    ScenePlan {
        contract: cgs::CONTRACT,
        kind: KIND.to_owned(),
        rough: false,
        mode: SceneMode::World,
        title: "Gallery showcase".to_owned(),
        summary: "Plan field verification scene".to_owned(),
        units: "m".to_owned(),
        bounds_m: DimensionsM {
            x: 8.0,
            y: 4.0,
            z: 8.0,
        },
        scale_tag: Some(ScaleTag::Measured),
        places: vec![ResolvedPlace {
            id: "entry".to_owned(),
            title: "Entry".to_owned(),
            kind: PlaceKind::Viewpoint,
            position_m: [0.0, 0.0, 2.5],
            extent_m: Some(DimensionsM {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            }),
            facing_deg: 30.0,
            words: Some("visitor point".to_owned()),
        }],
        objects: vec![ResolvedObject {
            id: "hero-cube".to_owned(),
            title: "Hero cube".to_owned(),
            primitive: ObjectPrimitive::Box,
            size_m: DimensionsM {
                x: 1.0,
                y: 0.8,
                z: 1.0,
            },
            position_m: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            grounded: true,
            support_id: None,
            colour: "#0072B2".to_owned(),
            roughness: 0.45,
            opacity: OpacityMode::Opaque,
            emissive: false,
            accent: true,
            input_path: None,
            part_role: None,
            part_asset: None,
            part_join_offset_m: None,
            texture_asset: None,
            marking_label: None,
            words: None,
        }],
        actors: Vec::new(),
        lights: vec![LightSpec {
            id: "key".to_owned(),
            kind: LightKind::Directional,
            position_m: Some([3.0, 5.0, 4.0]),
            target_m: Some([0.0, 0.4, 0.0]),
            colour: Some("#FFF4E6".to_owned()),
            intensity: Some(2.2),
            range_m: None,
        }],
        camera: Some(CameraSpec {
            position_m: [0.0, 1.6, 3.2],
            target_m: [0.0, 0.4, 0.0],
            fov_deg: Some(50.0),
            waypoints: Vec::new(),
        }),
        sounds: Vec::new(),
        backdrops: Vec::new(),
        parts: Vec::new(),
        inputs: Vec::new(),
        design: json!({
            "brand": {
                "displayName": "Atelier Demo",
                "slogan": "Precision Geometry",
                "shortName": "Atelier"
            },
            "look": {
                "polarity": "light",
                "ground": "#ECE9E2",
                "surface": "#D8D3C8",
                "ink": "#1C1F24",
                "accent": "#0072B2"
            },
            "cad": {
                "roughness": 0.45,
                "opacity": "opaque",
                "edgeTreatment": "sharp",
                "edgeSizeMm": 0.0,
                "markingMethod": "none",
                "markingDepthMm": 0.0
            },
            "face": {
                "expression": "calm"
            },
            "motion": {
                "loop": "loop",
                "easing": "linear",
                "timeScale": "real-time"
            },
            "tone": {
                "formality": "neutral"
            }
        }),
        words: vec!["clear daylight".to_owned()],
        requested_marks: vec![
            RequestedMark {
                id: "place".to_owned(),
                kind: MarkRole::Place,
                position_m: [0.0, 0.0, 2.5],
                length_m: None,
                words: Some("Entry".to_owned()),
            },
            RequestedMark {
                id: "object".to_owned(),
                kind: MarkRole::Object,
                position_m: [0.0, 0.0, 0.0],
                length_m: Some(1.0),
                words: Some("Hero cube".to_owned()),
            },
        ],
    }
}

fn parse_gltf(bytes: &[u8]) -> gltf::Gltf {
    gltf::Gltf::from_slice(bytes).expect("cgsv-gltf output must parse with the `gltf` crate")
}

#[test]
fn all_orders_succeed_through_real_cgsv_gltf_in_store_and_read_back() {
    let mut files: Vec<_> = std::fs::read_dir("orders")
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!((8..=12).contains(&files.len()));

    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let generator = VirtualScene::new();
    let real_tools = real_gltf_tools();

    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        let ord: Order = serde_json::from_slice(&bytes).unwrap();
        let world = World::new(&format!("real-{name}"));
        let mut env = world.env(&ord, &door);
        env.tools = Some(&real_tools);

        let outcome = cgs::kit::run(&generator, &ord, &env)
            .unwrap_or_else(|e| panic!("{}: kit refused: {e}", path.display()));
        if outcome.state != OrderState::Made {
            let faults: Vec<(String, String)> = with_real_make(&ord, &empty_bundle(), |make| {
                let g = VirtualScene::new();
                let made = g.assemble(make).unwrap();
                g.checks()
                    .into_iter()
                    .filter_map(|c| match c.run(&made, make) {
                        cgs::kit::Finding::Faults(fs) => {
                            Some((c.id().to_owned(), format!("{fs:#?}")))
                        }
                        _ => None,
                    })
                    .collect()
            });
            panic!(
                "{}: outcome = {outcome:#?}\nfaults = {faults:#?}",
                path.display()
            );
        }
        let created = outcome.creations[0];
        let glb_bytes = read_scene_bytes(&world.store, created.creation, created.version);
        let parsed = parse_gltf(&glb_bytes);
        assert!(
            parsed.meshes().count() >= 2,
            "{}: expected floor + >=1 object mesh",
            path.display()
        );
        assert!(
            !parsed
                .scenes()
                .next()
                .unwrap()
                .nodes()
                .collect::<Vec<_>>()
                .is_empty(),
            "{}: empty root scene nodes",
            path.display()
        );
    }
}

#[test]
fn cgsv_gltf_is_byte_deterministic_across_repeated_runs_and_distinct_workdirs() {
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let scene_gen = VirtualScene::new();
    let real_tools = real_gltf_tools();

    for order_file in [
        "orders/04-hologram-turbine.json",
        "orders/07-presenter-stage.json",
    ] {
        let mut ord: Order = serde_json::from_slice(&std::fs::read(order_file).unwrap()).unwrap();
        let w1 = World::new("det-a");
        let mut e1 = w1.env(&ord, &door);
        e1.tools = Some(&real_tools);
        let o1 = cgs::kit::run(&scene_gen, &ord, &e1).unwrap();
        assert_eq!(o1.state, OrderState::Made);
        let b1 = read_scene_bytes(&w1.store, o1.creations[0].creation, o1.creations[0].version);

        ord.order = OrderId::mint().unwrap();
        let w2 = World::new("det-b");
        let mut e2 = w2.env(&ord, &door);
        e2.tools = Some(&real_tools);
        let o2 = cgs::kit::run(&scene_gen, &ord, &e2).unwrap();
        assert_eq!(o2.state, OrderState::Made);
        let b2 = read_scene_bytes(&w2.store, o2.creations[0].creation, o2.creations[0].version);

        assert_eq!(b1, b2, "GLB bytes differ between runs for {order_file}");

        // Verify JSON chunk leaks no temporary directory paths.
        let glb = gltf::Glb::from_slice(&b1).unwrap();
        let json_str = std::str::from_utf8(&glb.json).unwrap();
        assert!(
            !json_str.contains("/tmp/"),
            "temp path leaked into glTF JSON"
        );
        assert!(
            !json_str.contains("det-a"),
            "work dir leaked into glTF JSON"
        );
    }
}

#[test]
fn every_scene_plan_field_has_verified_effect_in_gltf_readback() {
    let eng = GltfPort::new();
    let facts = eng.facts().unwrap();
    assert_eq!(facts.name, "gltf");
    assert_eq!(facts.extra["outputFormat"], SCENE_MEDIA_TYPE);

    // 1. Baseline build & full read-back via `gltf::Gltf`.
    let w_base = temp_dir("plan-base");
    let base_plan = base_test_plan();
    let base_out = eng.build(&base_plan, &w_base).unwrap();
    let g_base = parse_gltf(&base_out.scene_bytes);

    let scene0 = g_base.scenes().next().unwrap();
    assert_eq!(scene0.name(), Some("Gallery showcase"));
    let asset_extras: Value = serde_json::from_str(
        g_base
            .document
            .as_json()
            .asset
            .extras
            .as_ref()
            .unwrap()
            .get(),
    )
    .unwrap();
    assert_eq!(asset_extras["mode"], "world");
    assert_eq!(asset_extras["scaleTag"], "measured");
    assert_eq!(asset_extras["brand"]["displayName"], "Atelier Demo");
    assert_eq!(asset_extras["brand"]["slogan"], "Precision Geometry");
    assert_eq!(asset_extras["brand"]["shortName"], "Atelier");
    assert_eq!(asset_extras["words"], json!(["clear daylight"]));

    // Bounds & floor check.
    let floor_node = g_base
        .nodes()
        .find(|n| n.name() == Some("scene-floor"))
        .unwrap();
    let floor_bounds = floor_node
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!((floor_bounds.min[0] - (-4.0)).abs() < 1e-4);
    assert!((floor_bounds.max[0] - 4.0).abs() < 1e-4);

    // Place node check (facing_deg = 30 -> ry ~ sin(15 deg)).
    let place_node = g_base
        .nodes()
        .find(|n| n.name() == Some("place:entry"))
        .unwrap();
    let (pt, pr, _) = place_node.transform().decomposed();
    assert!((pt[2] - 2.5).abs() < 1e-4);
    assert!((pr[1] - 15f32.to_radians().sin()).abs() < 1e-3);

    // Material check (colour, roughness, opaque, non-emissive).
    let hero_node = g_base
        .nodes()
        .find(|n| n.name() == Some("hero-cube"))
        .unwrap();
    let hero_mat = hero_node
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .material();
    let pbr = hero_mat.pbr_metallic_roughness();
    assert!((pbr.roughness_factor() - 0.45).abs() < 1e-4);
    let want_c = Rgba::parse("#0072B2").unwrap();
    assert!(
        (pbr.base_color_factor()[0] - srgb_to_linear(f64::from(want_c.r) / 255.0) as f32).abs()
            < 1e-3
    );
    assert_eq!(hero_mat.alpha_mode(), gltf::material::AlphaMode::Opaque);
    assert_eq!(hero_mat.emissive_factor(), [0.0, 0.0, 0.0]);
    assert!(hero_mat.transmission().is_none());

    // Verify Base engine marks and camera/light poses.
    assert_eq!(base_out.marks.len(), 2);
    assert_eq!(base_out.marks[0].id, "place");
    assert_eq!(base_out.marks[1].id, "object");
    assert!((base_out.marks[1].length_m.unwrap() - 1.0).abs() < 1e-4);

    // Camera & directional light check.
    let cam = g_base.cameras().next().unwrap();
    match cam.projection() {
        gltf::camera::Projection::Perspective(p) => {
            assert!((p.yfov() - 50f32.to_radians()).abs() < 1e-3);
        }
        other => panic!("expected perspective camera, got {other:?}"),
    }
    let cam_node = g_base
        .nodes()
        .find(|n| n.name() == Some("main-camera"))
        .unwrap();
    let (ct, cr, _) = cam_node.transform().decomposed();
    assert!((ct[1] - 1.6).abs() < 1e-4 && (ct[2] - 3.2).abs() < 1e-4);
    assert!(cr[0].abs() > 0.05, "camera must pitch down toward target");

    let light = g_base.lights().unwrap().next().unwrap();
    assert!(matches!(
        light.kind(),
        gltf::khr_lights_punctual::Kind::Directional
    ));
    assert!((light.intensity() - 2.2).abs() < 1e-3);
    assert!(light.range().is_none());
    let l_node = g_base
        .nodes()
        .find(|n| n.name() == Some("light:key"))
        .unwrap();
    let (lt, lr, _) = l_node.transform().decomposed();
    assert!((lt[0] - 3.0).abs() < 1e-4 && (lt[1] - 5.0).abs() < 1e-4 && (lt[2] - 4.0).abs() < 1e-4);
    assert!(lr[0].abs() + lr[1].abs() > 0.1);

    // 2. Rich variant exercising every remaining ScenePlan field cleanly.
    let w_rich = temp_dir("plan-rich");
    std::fs::create_dir_all(w_rich.join("parts")).unwrap();
    std::fs::create_dir_all(w_rich.join("inputs")).unwrap();
    std::fs::write(w_rich.join("parts/tex.png"), minimal_png_bytes(64, 64)).unwrap();
    std::fs::write(w_rich.join("parts/chime.wav"), minimal_wav_bytes()).unwrap();

    // Create distinct off-origin CAD part and input GLB geometry so import bounds/shift are verified.
    let off_origin_cad_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "cad-shell".to_owned(),
            role_tag: None,
            min_m: [0.0, 0.1, 0.0],
            max_m: [0.4, 0.4, 0.4],
            colour_hex: "#334155".to_owned(),
            roughness: 0.45,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let distinct_input_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "in-wedge".to_owned(),
            role_tag: None,
            min_m: [-0.35, 0.0, -0.25],
            max_m: [0.35, 0.4, 0.25],
            colour_hex: "#22C55E".to_owned(),
            roughness: 0.5,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    std::fs::write(w_rich.join("parts/cad_part.glb"), &off_origin_cad_glb).unwrap();
    std::fs::write(w_rich.join("inputs/in_mesh.glb"), &distinct_input_glb).unwrap();

    let mut rich = base_plan.clone();
    rich.rough = false;
    rich.mode = SceneMode::Hologram;
    rich.bounds_m = DimensionsM {
        x: 12.0,
        y: 5.0,
        z: 10.0,
    };
    rich.design["look"]["ground"] = json!("#09090B");
    rich.design["cad"]["edgeTreatment"] = json!("chamfer");
    rich.design["cad"]["edgeSizeMm"] = json!(25.0);
    rich.design["cad"]["markingMethod"] = json!("label");
    rich.design["cad"]["markingDepthMm"] = json!(4.0);
    rich.design["motion"]["timeScale"] = json!("slow-motion");
    rich.design["motion"]["easing"] = json!("stepped");
    rich.design["motion"]["loop"] = json!("alternate");

    rich.objects[0].primitive = ObjectPrimitive::Cylinder;
    rich.objects[0].size_m = DimensionsM {
        x: 0.9,
        y: 1.1,
        z: 0.9,
    };
    rich.objects[0].position_m = [-1.5, 0.0, 0.0];
    rich.objects[0].rotation_deg = [0.0, 45.0, 0.0];
    rich.objects[0].roughness = 0.25;
    rich.objects[0].opacity = OpacityMode::Transparent;
    rich.objects[0].emissive = true;
    rich.objects[0].texture_asset = Some("parts/tex.png".to_owned());
    rich.objects[0].marking_label = Some("SPEC-01".to_owned());

    // Second object: chamfered Box (effect of edgeTreatment + edgeSizeMm) + cad.part + join offset
    rich.objects.push(ResolvedObject {
        id: "chamfer-box".to_owned(),
        title: "Chamfer block".to_owned(),
        primitive: ObjectPrimitive::Box,
        size_m: DimensionsM {
            x: 1.0,
            y: 0.6,
            z: 0.8,
        },
        position_m: [1.5, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        grounded: true,
        support_id: None,
        colour: "#38BDF8".to_owned(),
        roughness: 0.6,
        opacity: OpacityMode::Translucent,
        emissive: false,
        accent: false,
        input_path: None,
        part_role: Some("bracket".to_owned()),
        part_asset: Some("parts/cad_part.glb".to_owned()),
        part_join_offset_m: Some([0.5, 0.1, -0.25]),
        texture_asset: None,
        marking_label: None,
        words: Some("animate-loop".to_owned()),
    });

    // Third object: Sphere from input_path
    rich.objects.push(ResolvedObject {
        id: "input-obj".to_owned(),
        title: "Input geometry".to_owned(),
        primitive: ObjectPrimitive::Sphere,
        size_m: DimensionsM {
            x: 0.5,
            y: 0.5,
            z: 0.5,
        },
        position_m: [0.0, 0.0, -2.0],
        rotation_deg: [0.0, 0.0, 0.0],
        grounded: true,
        support_id: None,
        colour: "#22C55E".to_owned(),
        roughness: 0.5,
        opacity: OpacityMode::Opaque,
        emissive: false,
        accent: false,
        input_path: Some("inputs/in_mesh.glb".to_owned()),
        part_role: None,
        part_asset: None,
        part_join_offset_m: None,
        texture_asset: None,
        marking_label: None,
        words: None,
    });

    // Fourth object: pure chamfered Box without part_asset so bevel vertices are verified directly!
    rich.objects.push(ResolvedObject {
        id: "pure-chamfer".to_owned(),
        title: "Pure chamfer box".to_owned(),
        primitive: ObjectPrimitive::Box,
        size_m: DimensionsM {
            x: 0.6,
            y: 0.6,
            z: 0.6,
        },
        position_m: [3.2, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        grounded: true,
        support_id: None,
        colour: "#F59E0B".to_owned(),
        roughness: 0.35,
        opacity: OpacityMode::Opaque,
        emissive: false,
        accent: false,
        input_path: None,
        part_role: None,
        part_asset: None,
        part_join_offset_m: None,
        texture_asset: None,
        marking_label: None,
        words: None,
    });

    rich.actors.push(ResolvedActor {
        id: "guide".to_owned(),
        name: "Docent".to_owned(),
        place_id: Some("entry".to_owned()),
        position_m: [-2.0, 0.0, 2.0],
        facing_deg: 45.0,
        height_m: 1.85,
        words: Some("standing guide".to_owned()),
    });
    // Also exercise Cone and Plane primitives directly.
    rich.objects.push(ResolvedObject {
        id: "cone-marker".to_owned(),
        title: "Cone marker".to_owned(),
        primitive: ObjectPrimitive::Cone,
        size_m: DimensionsM {
            x: 0.4,
            y: 0.7,
            z: 0.4,
        },
        position_m: [-3.2, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        grounded: true,
        support_id: None,
        colour: "#EF4444".to_owned(),
        roughness: 0.5,
        opacity: OpacityMode::Opaque,
        emissive: false,
        accent: false,
        input_path: None,
        part_role: None,
        part_asset: None,
        part_join_offset_m: None,
        texture_asset: None,
        marking_label: None,
        words: None,
    });
    rich.objects.push(ResolvedObject {
        id: "plane-mat".to_owned(),
        title: "Plane mat".to_owned(),
        primitive: ObjectPrimitive::Plane,
        size_m: DimensionsM {
            x: 1.2,
            y: 0.02,
            z: 0.8,
        },
        position_m: [0.0, 0.0, 3.8],
        rotation_deg: [0.0, 0.0, 0.0],
        grounded: true,
        support_id: None,
        colour: "#64748B".to_owned(),
        roughness: 0.8,
        opacity: OpacityMode::Opaque,
        emissive: false,
        accent: false,
        input_path: None,
        part_role: None,
        part_asset: None,
        part_join_offset_m: None,
        texture_asset: None,
        marking_label: None,
        words: None,
    });
    rich.lights.push(LightSpec {
        id: "point-lamp".to_owned(),
        kind: LightKind::Point,
        position_m: Some([-2.0, 2.5, 1.0]),
        target_m: None,
        colour: Some("#BAE6FD".to_owned()),
        intensity: Some(3.5),
        range_m: Some(7.5),
    });
    rich.lights.push(LightSpec {
        id: "spot-accent".to_owned(),
        kind: LightKind::Spot,
        position_m: Some([2.0, 3.2, 1.5]),
        target_m: Some([1.5, 0.2, 0.0]),
        colour: Some("#FDE68A".to_owned()),
        intensity: Some(4.0),
        range_m: Some(9.0),
    });
    rich.lights.push(LightSpec {
        id: "fill-ambient".to_owned(),
        kind: LightKind::Ambient,
        position_m: None,
        target_m: None,
        colour: Some("#E2E8F0".to_owned()),
        intensity: Some(0.4),
        range_m: None,
    });
    rich.camera.as_mut().unwrap().waypoints = vec![
        CameraWaypoint {
            at_s: 0.0,
            position_m: [0.0, 1.5, 3.0],
            target_m: [0.0, 0.5, 0.0],
        },
        CameraWaypoint {
            at_s: 2.0,
            position_m: [3.0, 1.5, 0.0],
            target_m: [0.0, 0.5, 0.0],
        },
    ];
    rich.sounds.push(ResolvedSoundCue {
        id: "chime".to_owned(),
        asset_path: Some("parts/chime.wav".to_owned()),
        part_role: Some("chime".to_owned()),
        position_m: [0.0, 0.0, 2.5],
        at_ms: 1500,
        r#loop: true,
        gain: -3.0,
    });
    rich.backdrops.push(ResolvedBackdrop {
        id: "wall-bd".to_owned(),
        asset_path: Some("parts/tex.png".to_owned()),
        part_role: Some("tex".to_owned()),
        object_id: None,
        place_id: Some("entry".to_owned()),
        tile_size_m: 2.0,
        region_marks: vec![Mark {
            id: "frame".to_owned(),
            kind: MarkKind::Place,
            position: MarkPosition::Coords(vec![100, 100, 900, 900]),
            length: Some(800),
            words: None,
        }],
    });
    rich.parts.push(AttachedPart {
        role: "bracket".to_owned(),
        kind: "cad.part".to_owned(),
        work: "work-1".to_owned(),
        version: 1,
        rough: false,
        media_type: SCENE_MEDIA_TYPE.to_owned(),
        asset_path: "parts/cad_part.glb".to_owned(),
        pixels: None,
        duration_ms: None,
        marks: Vec::new(),
    });
    rich.inputs.push(PlanInput {
        role: "in-model".to_owned(),
        media_type: SCENE_MEDIA_TYPE.to_owned(),
        path: "inputs/in_mesh.glb".to_owned(),
        digest: "sha256:0000".to_owned(),
        pixels: None,
    });
    rich.requested_marks.push(RequestedMark {
        id: "object:chamfer-box".to_owned(),
        kind: MarkRole::Object,
        position_m: [1.5, 0.0, 0.0],
        length_m: Some(1.0),
        words: Some("Chamfer block".to_owned()),
    });

    let rich_out = eng.build(&rich, &w_rich).unwrap();
    let g_rich = parse_gltf(&rich_out.scene_bytes);

    let rich_extras: Value = serde_json::from_str(
        g_rich
            .document
            .as_json()
            .asset
            .extras
            .as_ref()
            .unwrap()
            .get(),
    )
    .unwrap();
    assert_eq!(rich_extras["mode"], "hologram");
    assert_eq!(rich_extras["tileSizeM"], 2.0);
    assert_eq!(rich_extras["ambientLights"][0]["id"], "fill-ambient");
    assert_eq!(rich_extras["parts"][0]["role"], "bracket");
    assert_eq!(rich_extras["inputs"][0]["role"], "in-model");

    // Verify floor grew to 12x10 and ground colour updated.
    let rich_floor = g_rich
        .nodes()
        .find(|n| n.name() == Some("scene-floor"))
        .unwrap();
    let rf_bb = rich_floor
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!((rf_bb.max[0] - 6.0).abs() < 1e-4);
    assert!((rf_bb.max[2] - 5.0).abs() < 1e-4);

    // Verify object texture image, emissive, transmission, rotation, marking node.
    assert!(g_rich.images().count() >= 1);
    let r_hero = g_rich
        .nodes()
        .find(|n| n.name() == Some("hero-cube"))
        .unwrap();
    let r_mat = r_hero
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .material();
    assert!(
        r_mat
            .pbr_metallic_roughness()
            .base_color_texture()
            .is_some()
    );
    assert!(r_mat.transmission().is_some());
    assert!(r_mat.emissive_factor()[2] > 0.1);
    let (_, r_rot, _) = r_hero.transform().decomposed();
    assert!((r_rot[1] - 22.5f32.to_radians().sin()).abs() < 1e-3);

    assert!(
        r_hero
            .children()
            .any(|c| c.name() == Some("marking-hero-cube")),
        "marking-hero-cube must be attached as child node of hero-cube"
    );

    // Verify joint child node shifts cleanly by extract_imported_glb shift [-0.2, -0.1, -0.2]:
    // unshifted [0.5, 0.1, -0.25] + [-0.2, -0.1, -0.2] = [0.3, 0.0, -0.45].
    let join_node = g_rich
        .nodes()
        .find(|n| n.name() == Some("joint:chamfer-box"))
        .expect("joint child node missing");
    let (jt, _, _) = join_node.transform().decomposed();
    assert!(
        (jt[0] - 0.3).abs() < 1e-4 && jt[1].abs() < 1e-4 && (jt[2] + 0.45).abs() < 1e-4,
        "joint node offset missing extract_imported_glb shift: {jt:?}"
    );
    // Verify imported part_asset and input_path bounding boxes match imported GLBs rather than size_m.
    let cb_bb = g_rich
        .nodes()
        .find(|n| n.name() == Some("chamfer-box"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!(
        (cb_bb.max[1] - 0.3).abs() < 1e-4 && (cb_bb.max[0] - 0.2).abs() < 1e-4,
        "chamfer-box must inherit imported 0.4x0.3x0.4 CAD geometry, got {cb_bb:?}"
    );
    let in_bb = g_rich
        .nodes()
        .find(|n| n.name() == Some("input-obj"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!(
        (in_bb.max[0] - 0.35).abs() < 1e-4 && (in_bb.max[1] - 0.4).abs() < 1e-4,
        "input-obj must inherit imported 0.7x0.4x0.5 input GLB geometry, got {in_bb:?}"
    );
    assert!(
        (rich_out
            .marks
            .iter()
            .find(|m| m.id == "object:chamfer-box")
            .unwrap()
            .length_m
            .unwrap()
            - 0.4)
            .abs()
            < 1e-4,
        "object mark length_m should reflect actual imported 0.4m mesh extent"
    );

    // Verify Cone, Plane, Point & Spot lights + Backdrop regionMarks/facing + Sound metadata.
    let cone_bb = g_rich
        .nodes()
        .find(|n| n.name() == Some("cone-marker"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!((cone_bb.max[1] - 0.7).abs() < 1e-4);
    let plane_bb = g_rich
        .nodes()
        .find(|n| n.name() == Some("plane-mat"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!((plane_bb.max[0] - 0.6).abs() < 1e-4 && (plane_bb.max[1] - 0.02).abs() < 1e-4);

    let lights: Vec<_> = g_rich.lights().unwrap().collect();
    assert_eq!(lights.len(), 3);
    assert!(matches!(
        lights[1].kind(),
        gltf::khr_lights_punctual::Kind::Point
    ));
    assert_eq!(lights[1].range(), Some(7.5));
    assert!(matches!(
        lights[2].kind(),
        gltf::khr_lights_punctual::Kind::Spot { .. }
    ));
    assert_eq!(lights[2].range(), Some(9.0));

    let chamfer_node = g_rich
        .nodes()
        .find(|n| n.name() == Some("pure-chamfer"))
        .unwrap();
    let ch_acc = chamfer_node
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .get(&gltf::Semantic::Positions)
        .unwrap();
    assert!(
        ch_acc.count() > 24,
        "chamfer box should have bevelled geometry"
    );

    // Verify actor height & node, backdrop orientation & regionMarks, sound cue fields.
    let actor_node = g_rich
        .nodes()
        .find(|n| n.name() == Some("actor:guide"))
        .unwrap();
    let actor_bb = actor_node
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!((actor_bb.max[1] - 1.85).abs() < 1e-3);
    let bd_node = g_rich
        .nodes()
        .find(|n| n.name() == Some("backdrop:wall-bd"))
        .unwrap();
    let (_, bd_rot, _) = bd_node.transform().decomposed();
    assert!(
        (bd_rot[1] - 15f32.to_radians().sin()).abs() < 1e-3,
        "backdrop must rotate by place.facing_deg"
    );
    let bd_extra: Value = serde_json::from_str(bd_node.extras().as_ref().unwrap().get()).unwrap();
    assert_eq!(bd_extra["partRole"], "tex");
    assert_eq!(bd_extra["regionMarks"][0]["id"], "frame");

    let sound_node = g_rich
        .nodes()
        .find(|n| n.name() == Some("sound:chime"))
        .unwrap();
    let (st, _, _) = sound_node.transform().decomposed();
    assert!((st[2] - 2.5).abs() < 1e-4);
    let sound_extra: Value =
        serde_json::from_str(sound_node.extras().as_ref().unwrap().get()).unwrap();
    assert_eq!(sound_extra["atMs"], 1500);
    assert_eq!(sound_extra["loop"], true);
    assert_eq!(sound_extra["gain"], -3.0);
    assert_eq!(sound_extra["audioByteLength"], minimal_wav_bytes().len());

    // Verify motion timeScale ("slow-motion" -> 2.0 * 2.0 = 4.0, mirrored by "alternate" to 8.0),
    // easing ("stepped" -> Interpolation::Step), strictly increasing timestamps,
    // and bufferView.target().is_none() per glTF 2.0 §3.6.2.1.
    let anims: Vec<_> = g_rich.animations().collect();
    assert_eq!(
        anims.len(),
        2,
        "expected camera-tour and object-motion animations"
    );
    for anim in &anims {
        for samp in anim.samplers() {
            assert!(
                samp.input().view().unwrap().target().is_none(),
                "animation input bufferView must omit target"
            );
            assert!(
                samp.output().view().unwrap().target().is_none(),
                "animation output bufferView must omit target"
            );
        }
    }
    let cam_sampler = anims[0].samplers().next().unwrap();
    assert_eq!(
        cam_sampler.interpolation(),
        gltf::animation::Interpolation::Step
    );
    let cam_t_max = cam_sampler.input().max().unwrap().as_array().unwrap()[0]
        .as_f64()
        .unwrap();
    assert!(
        (cam_t_max - 8.0).abs() < 1e-4,
        "expected 2s * 2x * 2(alternate) = 8s, got {cam_t_max}"
    );

    // 3. Verify `rough = true` lowers polygon density on sphere/cylinder vs `rough = false`.
    let mut cyl_fin = base_plan.clone();
    cyl_fin.objects[0].primitive = ObjectPrimitive::Sphere;
    let mut cyl_rgh = cyl_fin.clone();
    cyl_rgh.rough = true;
    let g_fin = parse_gltf(&eng.build(&cyl_fin, &w_base).unwrap().scene_bytes);
    let g_rgh = parse_gltf(&eng.build(&cyl_rgh, &w_base).unwrap().scene_bytes);
    let v_fin = g_fin
        .nodes()
        .find(|n| n.name() == Some("hero-cube"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .get(&gltf::Semantic::Positions)
        .unwrap()
        .count();
    let v_rgh = g_rgh
        .nodes()
        .find(|n| n.name() == Some("hero-cube"))
        .unwrap()
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .get(&gltf::Semantic::Positions)
        .unwrap()
        .count();
    assert!(
        v_rgh < v_fin,
        "expected rough sphere verts ({v_rgh}) < finished ({v_fin})"
    );

    // 4. Optional offline Khronos gltf-validator check if pre-installed on host.
    let validator_bin = ["gltf-validator", "gltf_validator"]
        .into_iter()
        .find(|cmd| {
            Command::new(cmd)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        });
    if let Some(cmd) = validator_bin {
        let tmp_glb = w_rich.join("validate.glb");
        std::fs::write(&tmp_glb, &rich_out.scene_bytes).unwrap();
        let val = Command::new(cmd).arg(&tmp_glb).output().unwrap();
        assert!(
            val.status.success(),
            "{cmd} reported errors: {}",
            String::from_utf8_lossy(&val.stdout)
        );
    } else {
        eprintln!("skipping external gltf-validator binary: not installed offline on host");
    }
}

#[test]
fn missing_or_invalid_assets_refuse_explicitly_without_fallback() {
    let eng = GltfPort::new();
    let dir = temp_dir("bad-assets");

    let mut missing_tex = base_test_plan();
    missing_tex.objects[0].texture_asset = Some("parts/missing.png".to_owned());
    let err = eng.build(&missing_tex, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::NotFound);
    assert!(err.reason.contains("missing.png"), "got: {}", err.reason);

    let mut missing_part = base_test_plan();
    missing_part.objects[0].part_asset = Some("parts/missing.glb".to_owned());
    let err = eng.build(&missing_part, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::NotFound);

    let mut missing_sound = base_test_plan();
    missing_sound.sounds.push(ResolvedSoundCue {
        id: "bell".to_owned(),
        asset_path: Some("parts/missing.wav".to_owned()),
        part_role: None,
        position_m: [0.0, 0.0, 0.0],
        at_ms: 0,
        r#loop: false,
        gain: 0.0,
    });
    let err = eng.build(&missing_sound, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::NotFound);

    let mut traversal = base_test_plan();
    traversal.objects[0].texture_asset = Some("../escape.png".to_owned());
    let err = eng.build(&traversal, &dir).unwrap_err();
    assert!(
        matches!(err.code, cgs::Code::Invalid | cgs::Code::Conflict),
        "expected Invalid or Conflict on traversal, got {err:?}"
    );

    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::write(dir.join("parts/not-a-glb.glb"), b"not-glb").unwrap();
    let mut bad_glb = base_test_plan();
    bad_glb.objects[0].input_path = Some("parts/not-a-glb.glb".to_owned());
    let err = eng.build(&bad_glb, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid);
}

struct TestPartGen {
    letter: &'static str,
    kind: &'static str,
    role: &'static str,
    media_type: &'static str,
    bytes: Vec<u8>,
    marks: Vec<Mark>,
}

impl cgs::kit::Generator for TestPartGen {
    fn declaration(&self) -> cgs::noun::Declaration {
        cgs::noun::Declaration {
            contract: cgs::CONTRACT,
            letter: self.letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![cgs::noun::KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({"type": "object"}),
                styles: cgs::noun::Styles::none(),
                presets: std::collections::BTreeMap::new(),
                determinism: cgs::noun::Determinism::Repeatable,
                needs: Vec::new(),
                marks: self
                    .marks
                    .iter()
                    .map(|m| cgs::noun::MarkDecl::new(m.id.clone(), m.kind))
                    .collect(),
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
        let pixels = if self.media_type == "image/png" {
            Some(cgs::noun::Pixels {
                width: 64,
                height: 64,
            })
        } else {
            None
        };
        Ok(cgs::kit::Made {
            outputs: vec![cgs::kit::MadeOutput {
                role: self.role.to_owned(),
                bytes: self.bytes.clone(),
                media_type: self.media_type.to_owned(),
                pixels,
                duration_ms: None,
            }],
            alt: std::collections::BTreeMap::from([("en".to_owned(), "part".to_owned())]),
            captions: Vec::new(),
            language: Some("en".to_owned()),
            rights: cgs::noun::Rights {
                holder: "House".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings: serde_json::Map::new(),
            prompt: None,
            seed: None,
            by: cgs::noun::By::CODE,
            used_fields: std::collections::BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: self.marks.clone(),
        })
    }
}

fn png_capable_parts(root: &Path) -> cgs::parts::LocalParts {
    let cad_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "bracket".to_owned(),
            role_tag: None,
            min_m: [-0.2, 0.0, -0.2],
            max_m: [0.2, 0.3, 0.2],
            colour_hex: "#334155".to_owned(),
            roughness: 0.45,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    cgs::parts::LocalParts::new()
        .route(
            "cad.part",
            root.join("cgsc"),
            root.join("store-c"),
            TestPartGen {
                letter: "c",
                kind: "cad.part",
                role: "model",
                media_type: SCENE_MEDIA_TYPE,
                bytes: cad_glb,
                marks: vec![Mark {
                    id: "joint".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![200_000, 100_000, 150_000]),
                    length: None,
                    words: None,
                }],
            },
        )
        .route(
            "image.picture",
            root.join("cgsi"),
            root.join("store-i"),
            TestPartGen {
                letter: "i",
                kind: "image.picture",
                role: "picture",
                media_type: "image/png",
                bytes: minimal_png_bytes(64, 64),
                marks: vec![Mark {
                    id: "frame".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![0, 0, 1000, 1000]),
                    length: Some(1000),
                    words: None,
                }],
            },
        )
        .route(
            "sound.effect",
            root.join("cgsz"),
            root.join("store-z"),
            TestPartGen {
                letter: "z",
                kind: "sound.effect",
                role: "wav",
                media_type: "audio/wav",
                bytes: minimal_wav_bytes(),
                marks: vec![Mark {
                    id: "hit".to_owned(),
                    kind: MarkKind::Time,
                    position: MarkPosition::Number(500),
                    length: Some(250),
                    words: None,
                }],
            },
        )
}

#[test]
fn real_engine_runs_three_part_scene_through_local_parts_and_store() {
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("real-parts-e2e");
    let parts = png_capable_parts(&world.root);
    let scene_gen = VirtualScene::new();
    let real_tools = real_gltf_tools();
    let ord = make_order(json!({
        "title": "Parts gallery",
        "summary": "Combines cad.part, image.picture texture, and sound.effect via cgsv-gltf.",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "objects": [{
            "id": "display-pedestal",
            "title": "Display pedestal",
            "primitive": "box",
            "sizeM": { "x": 1.0, "y": 0.8, "z": 1.0 },
            "positionM": [0.0, 0.0, 0.0],
            "grounded": true,
            "partRole": "hero-bracket",
            "texturePartRole": "wall-map",
            "accent": true
        }],
        "parts": [
            { "role": "hero-bracket", "kind": "cad.part", "brief": { "subject": "bracket" } },
            { "role": "wall-map", "kind": "image.picture", "brief": { "subject": "map" } },
            { "role": "chime", "kind": "sound.effect", "placeId": "entry", "brief": { "cue": "chime" } }
        ],
        "places": [{
            "id": "entry",
            "title": "Entry",
            "kind": "viewpoint",
            "positionM": [0.0, 0.0, 2.5]
        }],
        "lights": [{
            "id": "key",
            "kind": "directional",
            "positionM": [2.0, 4.0, 3.0],
            "targetM": [0.0, 0.4, 0.0],
            "intensity": 2.0
        }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));

    let mut env = world.env_with_parts(&ord, &door, &parts);
    env.tools = Some(&real_tools);
    let outcome = cgs::kit::run(&scene_gen, &ord, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{outcome:#?}");
    let created = outcome.creations[0];
    let glb = read_scene_bytes(&world.store, created.creation, created.version);
    let doc = parse_gltf(&glb);
    assert!(doc.images().count() >= 1);
    assert!(doc.nodes().any(|n| n.name() == Some("sound:chime")));
    let disp_node = doc
        .nodes()
        .find(|n| n.name() == Some("display-pedestal"))
        .unwrap();
    let disp_bb = disp_node
        .mesh()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .bounding_box();
    assert!(
        (disp_bb.max[1] - 0.3).abs() < 1e-4 && (disp_bb.max[0] - 0.2).abs() < 1e-4,
        "display-pedestal must match imported cad.part extent, got {disp_bb:?}"
    );
}

#[test]
fn real_engine_refuses_spec_violations_and_symlink_or_out_of_bounds_plans() {
    let eng = GltfPort::new();
    let dir = temp_dir("refusal-rules");

    // 1. Directional light with rangeM refused.
    let mut bad_dir_range = base_test_plan();
    bad_dir_range.lights[0].range_m = Some(5.0);
    let err = eng.build(&bad_dir_range, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid);

    // 2. Non-strictly-increasing waypoint timestamps refused.
    let mut bad_wp = base_test_plan();
    bad_wp.camera.as_mut().unwrap().waypoints = vec![
        CameraWaypoint {
            at_s: 1.0,
            position_m: [0.0, 1.5, 3.0],
            target_m: [0.0, 0.4, 0.0],
        },
        CameraWaypoint {
            at_s: 1.0,
            position_m: [2.0, 1.5, 0.0],
            target_m: [0.0, 0.4, 0.0],
        },
    ];
    let err = eng.build(&bad_wp, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid);

    // 3. Backdrop overflowing bounds refused; bare relative `--plan plan.json --out out` succeeds; symlinked --out refused.
    let mut bad_bd = base_test_plan();
    bad_bd.places[0].position_m = [3.8, 0.0, 0.0];
    bad_bd.backdrops.push(ResolvedBackdrop {
        id: "edge-bd".to_owned(),
        asset_path: None,
        part_role: None,
        object_id: None,
        place_id: Some("entry".to_owned()),
        tile_size_m: 1.0,
        region_marks: Vec::new(),
    });
    let err = eng.build(&bad_bd, &dir).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid);

    let cli_dir = temp_dir("bare-cli-plan");
    std::fs::write(
        cli_dir.join("plan.json"),
        serde_json::to_vec(&base_test_plan()).unwrap(),
    )
    .unwrap();
    let ok = Command::new(gltf_bin())
        .current_dir(&cli_dir)
        .args(["build", "--plan", "plan.json", "--out", "out"])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "bare relative `--plan plan.json --out out` must work: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(cli_dir.join("out/scene.glb").is_file());

    // Symlinked out/scene.glb must be refused without overwriting target.
    let outside = cli_dir.join("untouched.txt");
    std::fs::write(&outside, b"keep-me").unwrap();
    std::fs::remove_file(cli_dir.join("out/scene.glb")).unwrap();
    std::os::unix::fs::symlink(&outside, cli_dir.join("out/scene.glb")).unwrap();
    let sym_out = Command::new(gltf_bin())
        .current_dir(&cli_dir)
        .args(["build", "--plan", "plan.json", "--out", "out"])
        .output()
        .unwrap();
    assert!(!sym_out.status.success());
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep-me");
}

fn run_with_check_capture(
    world: &World,
    ord: &Order,
    door: &FileDoor,
    parts: &cgs::parts::LocalParts,
) -> (
    cgs::kit::Outcome,
    std::collections::BTreeMap<String, String>,
) {
    struct InspectGen {
        inner: VirtualScene,
        out: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    }
    impl cgs::kit::Generator for InspectGen {
        fn declaration(&self) -> cgs::noun::Declaration {
            self.inner.declaration()
        }
        fn uses(&self) -> cgs::Result<Option<cgs::descriptions::Uses>> {
            self.inner.uses()
        }
        fn tools(&self) -> cgs::Result<Option<ToolCatalog>> {
            self.inner.tools()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            self.inner.checks()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
            let made = self.inner.assemble(make)?;
            let mut map = self.out.lock().unwrap();
            for chk in cgsv::checks::all() {
                let status = match chk.run(&made, make) {
                    cgs::kit::Finding::Pass => "Pass".to_owned(),
                    cgs::kit::Finding::Unproven { note: why } => format!("Unproven({why})"),
                    cgs::kit::Finding::Faults(fs) => format!("Faults({fs:?})"),
                    other @ cgs::kit::Finding::Fail { .. } => format!("{other:?}"),
                };
                map.insert(chk.id().to_owned(), status);
            }
            Ok(made)
        }
    }
    let captured = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::<
        String,
        String,
    >::new()));
    let real_tools = real_gltf_tools();
    let mut env = world.env_with_parts(ord, door, parts);
    env.tools = Some(&real_tools);
    let outcome = cgs::kit::run(
        &InspectGen {
            inner: VirtualScene::new(),
            out: std::sync::Arc::clone(&captured),
        },
        ord,
        &env,
    )
    .unwrap();
    let findings = captured.lock().unwrap().clone();
    (outcome, findings)
}

#[test]
fn cgsv_checks_pass_on_real_engine_with_actor_backdrop_translucent_and_animate_loop() {
    let world = World::new("real-checks-actor-bd");
    let parts = png_capable_parts(&world.root);
    let mut ord = make_order(json!({
        "title": "Elevated backdrop translucent stage",
        "summary": "Exercises actor, elevated place backdrop, translucent opacity, clearance, and animated marked object.",
        "mode": "world",
        "bounds": { "x": 10.0, "y": 5.0, "z": 10.0 },
        "places": [{
            "id": "wall-mount",
            "title": "Elevated wall zone",
            "kind": "zone",
            "positionM": [0.0, 1.4, -3.5],
            "extentM": { "x": 2.0, "y": 1.6, "z": 0.5 },
            "facingDeg": 0.0
        }],
        "objects": [
            {
                "id": "stage",
                "title": "Stage deck",
                "primitive": "box",
                "sizeM": { "x": 3.0, "y": 0.25, "z": 2.0 },
                "positionM": [0.0, 0.0, 0.0],
                "grounded": true,
                "accent": true
            },
            {
                "id": "shuttle",
                "title": "Animated shuttle block",
                "primitive": "box",
                "sizeM": { "x": 0.5, "y": 0.5, "z": 0.5 },
                "positionM": [0.0, 0.0, 2.2],
                "grounded": true,
                "markingLabel": "REV-1",
                "words": "animate-loop"
            }
        ],
        "actors": [{
            "id": "speaker",
            "name": "Speaker",
            "positionM": [0.0, 0.25, 0.0],
            "facingDeg": 0.0,
            "heightM": 1.75
        }],
        "parts": [
            { "role": "wall-img", "kind": "image.picture", "brief": { "subject": "backdrop" } }
        ],
        "backdrops": [{
            "id": "elevated-bd",
            "partRole": "wall-img",
            "placeId": "wall-mount",
            "tileSizeM": 1.0
        }],
        "lights": [{
            "id": "key",
            "kind": "directional",
            "positionM": [3.0, 4.5, 4.0],
            "targetM": [0.0, 0.5, 0.0],
            "intensity": 2.0
        }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));

    // Supply translucent cad.opacity and strict clearances via valid `[fields]` TOML.
    let cad_entry = crate::common::entry_from_toml(
        "cdsc",
        "cad-translucent",
        r#"
about = "Translucent parts with embossed marking and strict clearances"
[fields]
opacity = "translucent"
clearance = 4.0
moving-clearance = 4.0
marking-method = "embossed"
marking-depth = 3.0
"#,
    );
    let mut entries = serde_json::Map::new();
    entries.insert("cad".to_owned(), cad_entry);
    let bundle = crate::common::bundle_with_entries(entries);
    let door_path = world.root.join("translucent-door.json");
    std::fs::write(&door_path, serde_json::to_vec(bundle.value()).unwrap()).unwrap();
    let custom_door = FileDoor::new(door_path);
    ord.entries
        .insert("cad".to_owned(), "cad-translucent".to_owned());

    let (outcome, findings) = run_with_check_capture(&world, &ord, &custom_door, &parts);
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "unexpected checks failure with actor/elevated-backdrop/translucent/animated-marking: {outcome:#?}\nfindings = {findings:#?}"
    );

    // Verify stored GLB has `marking-shuttle` attached as child of `shuttle` AND translucent stage/actor.
    let created = outcome.creations[0];
    let stored_glb = read_scene_bytes(&world.store, created.creation, created.version);
    let stored_doc = parse_gltf(&stored_glb);
    let shuttle_node = stored_doc
        .nodes()
        .find(|n| n.name() == Some("shuttle"))
        .unwrap();
    assert!(
        shuttle_node
            .children()
            .any(|c| c.name() == Some("marking-shuttle")),
        "expected marking-shuttle attached as child node of animated shuttle"
    );

    // Verify individual checks actually returned Finding::Pass (never Unproven!).
    for id in [
        "v.opacity",
        "v.clearance",
        "v.moving_clearance",
        "v.marking_depth",
        "v.interpenetration",
        "v.grounding",
    ] {
        assert_eq!(
            findings.get(id).map(String::as_str),
            Some("Pass"),
            "expected Finding::Pass for {id}, got {:?}",
            findings.get(id)
        );
    }
}

#[test]
fn imported_sphere_preserves_smooth_vertex_normals_and_manifests_parse() {
    let eng = GltfPort::new();
    let dir = temp_dir("smooth-import");
    let mut sph = base_test_plan();
    sph.objects[0].primitive = ObjectPrimitive::Sphere;
    // Rotate source mesh +90 deg around +Y AND test separate scaled/rotated normal matrix.
    sph.objects[0].rotation_deg = [0.0, 90.0, 0.0];
    let sph_out = eng.build(&sph, &dir).unwrap();

    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::write(dir.join("parts/sph.glb"), &sph_out.scene_bytes).unwrap();

    let mut reimport = base_test_plan();
    reimport.objects[0].part_asset = Some("parts/sph.glb".to_owned());
    let re_out = eng.build(&reimport, &dir).unwrap();
    let g_re = parse_gltf(&re_out.scene_bytes);
    let node = g_re
        .nodes()
        .find(|n| n.name() == Some("hero-cube"))
        .unwrap();
    let prim = node.mesh().unwrap().primitives().next().unwrap();
    let reader = prim.reader(|b| Some(&g_re.blob.as_ref().unwrap()[b.index()..]));
    let positions: Vec<[f32; 3]> = reader.read_positions().unwrap().collect();
    let nrms: Vec<[f32; 3]> = reader.read_normals().unwrap().collect();
    let indices: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
    for (ti, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let pa = [
            f64::from(positions[a][0]),
            f64::from(positions[a][1]),
            f64::from(positions[a][2]),
        ];
        let pb = [
            f64::from(positions[b][0]),
            f64::from(positions[b][1]),
            f64::from(positions[b][2]),
        ];
        let pc = [
            f64::from(positions[c][0]),
            f64::from(positions[c][1]),
            f64::from(positions[c][2]),
        ];
        let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let geo = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        if (geo[0] * geo[0] + geo[1] * geo[1] + geo[2] * geo[2]).sqrt() <= 1e-10 {
            continue;
        }
        let avg_n = [
            f64::from(nrms[a][0] + nrms[b][0] + nrms[c][0]),
            f64::from(nrms[a][1] + nrms[b][1] + nrms[c][1]),
            f64::from(nrms[a][2] + nrms[b][2] + nrms[c][2]),
        ];
        let d = geo[0] * avg_n[0] + geo[1] * avg_n[1] + geo[2] * avg_n[2];
        assert!(
            d > 0.0,
            "rotated imported sphere tri {ti} has inward transformed normal: dot={d}"
        );
    }

    // Verify smooth normals preserved cleanly.
    let diff_count = nrms
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            (tri[0][0] - tri[1][0]).abs() > 1e-4
                || (tri[0][1] - tri[1][1]).abs() > 1e-4
                || (tri[0][2] - tri[1][2]).abs() > 1e-4
        })
        .count();
    assert!(
        diff_count > 10,
        "expected smooth vertex normals preserved across triangles, got only {diff_count}"
    );

    // Also verify GlbModel::world_meshes transforms +90° Y rotation + non-uniform [2,1,0.5] scale AND [-1,1,1] reflection accurately.
    let mut scaled_rot_gltf = build_rotated_scaled_cube_glb(
        [0.0, 45f64.to_radians().sin(), 0.0, 45f64.to_radians().cos()],
        [2.0, 1.0, 0.5],
    );
    let gm = cgsv::glb::GlbModel::parse(&scaled_rot_gltf).unwrap();
    let wm = &gm.world_meshes()[0];
    // Original face normal [+1,0,0] rotated +90 deg around +Y -> [0,0,-1].
    assert!(
        wm.normals[0][2] < -0.9 && wm.normals[0][0].abs() < 1e-4,
        "expected +X normal rotated +90° around Y to point [0,0,-1], got {:?}",
        wm.normals[0]
    );
    scaled_rot_gltf = build_rotated_scaled_cube_glb([0.0, 0.0, 0.0, 1.0], [-1.0, 1.0, 1.0]);
    let gm_ref = cgsv::glb::GlbModel::parse(&scaled_rot_gltf).unwrap();
    let wm_ref = &gm_ref.world_meshes()[0];
    assert!(
        wm_ref.normals[0][0] < -0.9,
        "expected negative-det X reflection to negate normal to [-1,0,0], got {:?}",
        wm_ref.normals[0]
    );

    let default_toml: toml::Value =
        toml::from_str(&std::fs::read_to_string("tools/default.toml").unwrap()).unwrap();
    assert_eq!(default_toml["contract"].as_integer(), Some(1));
    assert_eq!(
        default_toml["kind"]["virtual.scene"]["tool"].as_str(),
        Some("gltf")
    );
    let tool_toml: toml::Value =
        toml::from_str(&std::fs::read_to_string("tools/gltf/tool.toml").unwrap()).unwrap();
    assert_eq!(tool_toml["name"].as_str(), Some("gltf"));
    assert_eq!(tool_toml["state"].as_str(), Some("ready"));
    assert_eq!(
        tool_toml["license"].as_str(),
        Some("LGPL-3.0-only WITH LGPL-3.0-linking-exception")
    );
}

#[test]
fn motion_loop_360_camera_orbit_passes_v_loop_and_once_mode_emits_two_keys() {
    let world = World::new("loop-360-orbit");
    let parts = png_capable_parts(&world.root);

    let motion_entry = crate::common::entry_from_toml(
        "cdsm",
        "motion-loop",
        r#"
about = "Looping camera orbit"
[fields]
loop = "loop"
"#,
    );
    let mut entries = serde_json::Map::new();
    entries.insert("motion".to_owned(), motion_entry);
    let bundle = crate::common::bundle_with_entries(entries);
    let door_path = world.root.join("loop-door.json");
    std::fs::write(&door_path, serde_json::to_vec(bundle.value()).unwrap()).unwrap();
    let loop_door = FileDoor::new(door_path);

    // 4-waypoint 360° open orbit (`0°, 90°, 180°, 270°`) with 0.1s intervals closed automatically under `motion.loop = "loop"`.
    let mut ord = make_order(json!({
        "title": "360 orbit camera tour",
        "summary": "Tests antipodal quaternion loop closure on short orbital segments.",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "objects": [{
            "id": "center-totem",
            "title": "Center totem",
            "primitive": "cylinder",
            "sizeM": { "x": 0.6, "y": 1.2, "z": 0.6 },
            "positionM": [0.0, 0.0, 0.0],
            "grounded": true,
            "accent": true
        }],
        "lights": [{
            "id": "key",
            "kind": "directional",
            "positionM": [3.0, 5.0, 3.0],
            "targetM": [0.0, 0.5, 0.0],
            "intensity": 2.0
        }],
        "camera": {
            "positionM": [0.0, 1.0, 2.0],
            "targetM": [0.0, 0.5, 0.0],
            "waypoints": [
                { "atS": 0.0, "positionM": [0.0, 1.0, 2.0], "targetM": [0.0, 0.5, 0.0] },
                { "atS": 0.1, "positionM": [2.0, 1.0, 0.0], "targetM": [0.0, 0.5, 0.0] },
                { "atS": 0.2, "positionM": [0.0, 1.0, -2.0], "targetM": [0.0, 0.5, 0.0] },
                { "atS": 0.3, "positionM": [-2.0, 1.0, 0.0], "targetM": [0.0, 0.5, 0.0] }
            ]
        },
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    ord.entries
        .insert("motion".to_owned(), "motion-loop".to_owned());

    let (outcome, findings) = run_with_check_capture(&world, &ord, &loop_door, &parts);
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "360 orbit camera tour failed checks (v.loop?): {outcome:#?}\nfindings = {findings:#?}"
    );
    assert_eq!(
        findings.get("v.loop").map(String::as_str),
        Some("Pass"),
        "expected v.loop Finding::Pass for closed 360 orbit, got {:?}",
        findings.get("v.loop")
    );
    let created = outcome.creations[0];
    let glb = read_scene_bytes(&world.store, created.creation, created.version);
    let g_orbit = parse_gltf(&glb);
    let orbit_anim = g_orbit.animations().next().unwrap();
    let t_acc = orbit_anim.samplers().next().unwrap().input();
    assert_eq!(
        t_acc.count(),
        5,
        "auto-closed 4-waypoint tour must have 5 keyframes"
    );
    let t_max = t_acc.max().unwrap().as_array().unwrap()[0]
        .as_f64()
        .unwrap();
    assert!(
        (t_max - 0.4).abs() < 1e-4,
        "closing step must use avg_dt 0.1s -> 0.4s total (not clamped 0.5s), got {t_max}"
    );

    // Also test motion.loop = "once" on an `"animate-loop"` object -> 2 keyframes [0.0, 1.0].
    let eng = GltfPort::new();
    let dir = temp_dir("once-anim");
    let mut once_plan = base_test_plan();
    once_plan.objects[0].words = Some("animate-loop".to_owned());
    once_plan.design["motion"]["loop"] = json!("once");
    let once_out = eng.build(&once_plan, &dir).unwrap();
    let g_once = parse_gltf(&once_out.scene_bytes);
    let obj_anim = g_once.animations().next().unwrap();
    assert_eq!(obj_anim.samplers().next().unwrap().input().count(), 2);
}

#[test]
fn cgsv_gltf_refuses_symlink_parent_on_out_and_missing_tool_and_runs_invented_tool() {
    let dir = temp_dir("nofollow-parent");
    let work = dir.join("work");
    let outside = dir.join("outside");
    let existing = outside.join("existing");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&existing).unwrap();
    std::os::unix::fs::symlink(&outside, work.join("sym")).unwrap();
    let plan_bytes = serde_json::to_vec(&base_test_plan()).unwrap();
    std::fs::write(work.join("plan.json"), &plan_bytes).unwrap();
    std::fs::write(existing.join("plan.json"), &plan_bytes).unwrap();

    // Intermediate symlink `work/sym -> outside` with PRE-EXISTING `outside/existing` must refuse
    // on both `--plan` and `--out` (existing or new subdir) without touching `outside`!
    let bad_plan_out = Command::new(gltf_bin())
        .current_dir(&dir)
        .args([
            "build",
            "--plan",
            "work/sym/existing/plan.json",
            "--out",
            "work/out-a",
        ])
        .output()
        .unwrap();
    assert!(!bad_plan_out.status.success());
    assert!(!work.join("out-a").exists());

    let bad_existing_out = Command::new(gltf_bin())
        .current_dir(&dir)
        .args([
            "build",
            "--plan",
            "work/plan.json",
            "--out",
            "work/sym/existing",
        ])
        .output()
        .unwrap();
    assert!(!bad_existing_out.status.success());
    assert!(!existing.join("scene.glb").exists());
    assert!(!existing.join("result.json").exists());

    let bad_sub_out = Command::new(gltf_bin())
        .current_dir(&dir)
        .args([
            "build",
            "--plan",
            "work/plan.json",
            "--out",
            "work/sym/existing/sub",
        ])
        .output()
        .unwrap();
    assert!(!bad_sub_out.status.success());
    assert!(!existing.join("sub").exists());

    // Missing executable via CliTools refuses as Unavailable.
    let cat = ToolCatalog::from_texts(TOOLS_DEFAULT_TOML, &[("gltf", GLTF_TOOL_TOML)]).unwrap();
    let spec = cat.tools.get("gltf").unwrap();
    let missing_err = CliTools::new()
        .with_letter("v")
        .with_program("gltf", "/nonexistent/cgsv-gltf-missing")
        .facts_raw("gltf", Some(spec))
        .unwrap_err();
    assert_eq!(missing_err.code, cgs::Code::Unavailable);

    // Invented second tool routed through LocalTools / ToolsPort proves nothing in src/ hardcodes "gltf".
    struct MultiToolScene(VirtualScene);
    impl cgs::kit::Generator for MultiToolScene {
        fn declaration(&self) -> cgs::noun::Declaration {
            self.0.declaration()
        }
        fn corrects_itself(&self) -> bool {
            self.0.corrects_itself()
        }
        fn uses(&self) -> cgs::Result<Option<cgs::descriptions::Uses>> {
            self.0.uses()
        }
        fn tools(&self) -> cgs::Result<Option<ToolCatalog>> {
            let sketch_toml = r#"
contract = 1
name = "invented"
version = "0.9.0"
license = "MIT"
state = "ready"
needs = []
kinds = ["virtual.scene"]
[uses.less_far]
"cad.roughness" = "invented preview ignores calibrated roughness"
"tone.language-tag" = "invented preview skips language checks"
"#;
            ToolCatalog::from_texts(
                TOOLS_DEFAULT_TOML,
                &[("gltf", GLTF_TOOL_TOML), ("invented", sketch_toml)],
            )
            .map(Some)
        }
        fn mistakes(&self) -> cgs::Result<Option<String>> {
            self.0.mistakes()
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            self.0.checks()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
            self.0.assemble(make)
        }
    }

    let multi = MultiToolScene(VirtualScene::new());
    let inv_port = LocalTools::new()
        .register(
            "gltf",
            Ok(ToolFacts {
                name: "gltf".to_owned(),
                version: "0.1.0".to_owned(),
                extra: Map::new(),
            }),
            |plan, wdir| {
                let built = GltfPort::new()
                    .build(&serde_json::from_value(plan.clone()).unwrap(), wdir)
                    .unwrap();
                let out_dir = wdir.join("out-gltf");
                std::fs::create_dir_all(&out_dir).unwrap();
                std::fs::write(out_dir.join("scene.glb"), &built.scene_bytes).unwrap();
                Ok(ToolBuilt {
                    result: json!({
                        "scenePath": "scene.glb",
                        "sceneMediaType": SCENE_MEDIA_TYPE,
                        "marks": built.marks,
                    }),
                    out_dir,
                })
            },
        )
        .register(
            "invented",
            Ok(ToolFacts {
                name: "invented".to_owned(),
                version: "0.9.0".to_owned(),
                extra: Map::new(),
            }),
            |plan, wdir| {
                // Deliberately ignore ordered cad.roughness (0.25) and emit 0.50 -> v.roughness stays Unproven!
                let mut sp: ScenePlan = serde_json::from_value(plan.clone()).unwrap();
                sp.design["cad"]["roughness"] = json!(0.50);
                for obj in &mut sp.objects {
                    obj.roughness = 0.50;
                }
                let built = GltfPort::new().build(&sp, wdir).unwrap();
                let out_dir = wdir.join("out-invented");
                std::fs::create_dir_all(&out_dir).unwrap();
                std::fs::write(out_dir.join("scene.glb"), &built.scene_bytes).unwrap();
                Ok(ToolBuilt {
                    result: json!({
                        "scenePath": "scene.glb",
                        "sceneMediaType": SCENE_MEDIA_TYPE,
                        "marks": built.marks,
                    }),
                    out_dir,
                })
            },
        );

    let world = World::new("invented-tool");
    let mut custom_entries = Map::new();
    custom_entries.insert(
        "cad".to_owned(),
        crate::common::entry_from_toml(
            "cdsc",
            "gloss",
            r#"
about = "Gloss finish"
[fields]
roughness = 0.25
"#,
        ),
    );
    custom_entries.insert(
        "tone".to_owned(),
        crate::common::entry_from_toml(
            "cdst",
            "gb-tone",
            r#"
about = "GB tone"
[fields]
language-tag = "en-GB"
"#,
        ),
    );
    let custom_bundle = crate::common::bundle_with_entries(custom_entries);
    let custom_door = crate::common::StaticDoor(custom_bundle.value().clone());

    let mut ord = make_order(json!({
        "title": "Gallery showcase",
        "summary": "Invented second tool selection",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "objects": [{
            "id": "hero-cube",
            "title": "Hero cube",
            "primitive": "box",
            "sizeM": { "x": 1.0, "y": 1.0, "z": 1.0 },
            "positionM": [0.0, 0.0, 0.0],
            "grounded": true
        }],
        "lights": [{ "id": "key", "kind": "directional" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    ord.tool = Some("invented".to_owned());
    ord.language = Some("de-CH".to_owned());
    ord.entries.insert("cad".to_owned(), "gloss".to_owned());
    ord.entries.insert("tone".to_owned(), "gb-tone".to_owned());
    let mut env = world.env(&ord, &custom_door);
    env.tools = Some(&inv_port);
    let outcome = cgs::kit::run(&multi, &ord, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{outcome:#?}");
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "cad" && nf.field == "roughness"),
        "expected cad.roughness in outcome.not_followed: {:?}",
        outcome.not_followed
    );
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "language-tag"),
        "expected tone.language-tag in outcome.not_followed: {:?}",
        outcome.not_followed
    );
    assert!(
        outcome
            .unproven_checks
            .iter()
            .any(|u| u.check == "v.roughness"),
        "expected v.roughness unproven when tool marks cad.roughness less_far: {:?}",
        outcome.unproven_checks
    );
    let rec = world
        .store
        .recipe(outcome.creations[0].creation, outcome.creations[0].version)
        .unwrap();
    assert_eq!(
        rec.rounds.last().unwrap().made.settings["tool"]["name"],
        "invented"
    );

    // Multi-tool candidate comparison (`order.tools = ["gltf", "invented"]`) yields NeedsChoice
    // with distinct candidate tools in store recipes.
    let mut cmp_ord = make_order(json!({
        "title": "Gallery showcase",
        "summary": "Compare gltf vs invented tool",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "objects": [{
            "id": "hero-cube",
            "title": "Hero cube",
            "primitive": "box",
            "sizeM": { "x": 1.0, "y": 1.0, "z": 1.0 },
            "positionM": [0.0, 0.0, 0.0],
            "grounded": true
        }],
        "lights": [{ "id": "key", "kind": "directional" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    cmp_ord.tools = vec!["gltf".to_owned(), "invented".to_owned()];
    cmp_ord.candidates = Some(2);
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let mut cmp_env = world.env(&cmp_ord, &door);
    cmp_env.tools = Some(&inv_port);
    let cmp_out = cgs::kit::run(&multi, &cmp_ord, &cmp_env).unwrap();
    assert_eq!(cmp_out.state, OrderState::NeedsChoice, "{cmp_out:#?}");
    assert_eq!(cmp_out.candidates.len(), 2, "{cmp_out:#?}");
    let cand_tools: std::collections::BTreeSet<String> = cmp_out
        .candidates
        .iter()
        .map(|c| {
            let r = world.store.recipe(c.creation, c.version).unwrap();
            r.rounds.last().unwrap().made.settings["tool"]["name"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(
        cand_tools,
        std::collections::BTreeSet::from(["gltf".to_owned(), "invented".to_owned()])
    );
}

fn build_rotated_scaled_cube_glb(rot_quat: [f64; 4], scale: [f64; 3]) -> Vec<u8> {
    let pos = [1.0f32, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0];
    let nrm = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let idx = [0u16, 1, 2];
    let mut bin = Vec::new();
    for v in pos {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for v in nrm {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for i in idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let gltf = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{
            "name": "probe",
            "mesh": 0,
            "rotation": rot_quat,
            "scale": scale
        }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1 },
                "indices": 2
            }]
        }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [1.0, 0.0, 0.0], "max": [1.0, 1.0, 1.0] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 72, "byteLength": 6 }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });
    let mut jb = serde_json::to_vec(&gltf).unwrap();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}
