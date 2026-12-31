use std::collections::BTreeSet;

use cgs::door::FileDoor;
use cgs::kit::{Finding, Generator as _, Made};
use cgs::noun::Order;
use cgs::reason::ReasonCode;
use cgs::store::OrderState;
use cgs::tools::{LocalTools, ToolBuilt, ToolFacts};
use cgsv::checks::{CHECKS, all as all_checks, cdsq_answers, declared};
use cgsv::generator::VirtualScene;
use cgsv::plan::{SCENE_MEDIA_TYPE, ToolMark};
use serde_json::{Map, Value, json};

use crate::common::{
    GlbExtras, GlbMeshInput, World, build_scene_glb, bundle_with_entries, empty_bundle,
    entry_from_toml, make_order, read_outputs, with_real_make,
};

fn check_by_id(id: &str, made: &Made, order: &Order, bundle: &cgs::door::Bundle) -> Finding {
    let id = id.to_owned();
    let made = made.clone();
    with_real_make(order, bundle, move |make| {
        let chk = all_checks()
            .into_iter()
            .find(|c| c.id() == id)
            .unwrap_or_else(|| panic!("missing check {id}"));
        chk.run(&made, make)
    })
}

fn pass_check(id: &str, made: &Made, order: &Order, bundle: &cgs::door::Bundle) {
    let f = check_by_id(id, made, order, bundle);
    assert!(
        matches!(f, Finding::Pass),
        "expected {id} to Pass, got {f:?}"
    );
}

fn fail_check(id: &str, made: &Made, order: &Order, bundle: &cgs::door::Bundle, needle: &str) {
    let f = check_by_id(id, made, order, bundle);
    match f {
        Finding::Faults(ref faults) if !faults.is_empty() => {
            let joined: String = faults
                .iter()
                .map(|x| x.note.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            assert!(
                joined
                    .to_ascii_lowercase()
                    .contains(&needle.to_ascii_lowercase()),
                "check {id} failed, but note {joined:?} did not contain {needle:?}"
            );
        }
        other => panic!("expected {id} Faults containing {needle:?}, got {other:?}"),
    }
}

fn rich_entries() -> Map<String, Value> {
    let mut entries = Map::new();
    entries.insert(
        "brand".to_owned(),
        entry_from_toml(
            "cdsb",
            "atelier",
            r###"
about = "Atelier showcase"
[fields]
display-name = "Atelier Gamma"
slogan = "Exact virtual rooms"
short-name = "GAMMA"
"###,
        ),
    );
    entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "studio-light",
            r###"
about = "Light studio"
[fields]
polarity = "light"
ground = "#ECE9E2"
surface = "#FAF9F6"
surface-alt = "#E2DED5"
ink = "#1C1F24"
ink-muted = "#4B525C"
accent = "#0072B2"
accent-ink = "#FFFFFF"
info = "#0072B2"
success = "#007A5A"
warning = "#9A6700"
danger = "#991B1B"
contrast-min = 4.5
"###,
        ),
    );
    entries.insert(
        "cad".to_owned(),
        entry_from_toml(
            "cdsc",
            "anodised",
            r###"
about = "Machined parts"
[fields]
roughness = 0.55
colour = "#FAF9F6"
opacity = "opaque"
clearance = 5.0
moving-clearance = 4.0
marking-method = "embossed"
marking-depth = 1.2
"###,
        ),
    );
    entries.insert(
        "motion".to_owned(),
        entry_from_toml(
            "cdsm",
            "orbital",
            r#"
about = "Smooth orbit"
[fields]
loop = "loop"
"#,
        ),
    );
    entries.insert(
        "tone".to_owned(),
        entry_from_toml(
            "cdst",
            "clear",
            r#"
about = "Clear museum tone"
[fields]
language-tag = "en-GB"
prefer-words = ["utilize -> use"]
heading-case = "sentence"
"#,
        ),
    );
    entries
}

fn rich_order(entries: &Map<String, Value>) -> Order {
    let mut ord = make_order(json!({
        "title": "Rich quality showcase",
        "summary": "Exercises all output-measured checks cleanly.",
        "mode": "world",
        "bounds": { "x": 10.0, "y": 5.0, "z": 10.0 },
        "places": [
            { "id": "entry", "title": "Entry spot", "kind": "viewpoint", "positionM": [0.0, 0.0, 3.0] }
        ],
        "objects": [
            {
                "id": "plinth-a",
                "title": "Primary plinth",
                "primitive": "box",
                "sizeM": { "x": 1.0, "y": 0.9, "z": 1.0 },
                "positionM": [0.0, 0.0, 0.0],
                "grounded": true,
                "markingLabel": "REV-1"
            },
            {
                "id": "slider-b",
                "title": "Animated shuttle",
                "primitive": "box",
                "sizeM": { "x": 0.6, "y": 0.6, "z": 0.6 },
                "positionM": [1.8, 0.0, 0.0],
                "grounded": true,
                "words": "animate-loop"
            },
            {
                "id": "accent-pillar",
                "title": "Accent showcase beacon",
                "primitive": "box",
                "sizeM": { "x": 0.6, "y": 0.8, "z": 0.6 },
                "positionM": [-2.0, 0.0, 0.0],
                "grounded": true,
                "accent": true
            }
        ],
        "parts": [
            {
                "role": "grid-tex",
                "kind": "image.picture",
                "brief": { "subject": "grid tile" }
            }
        ],
        "backdrops": [
            {
                "id": "floor-grid",
                "partRole": "grid-tex",
                "tileSizeM": 1.0
            }
        ],
        "lights": [
            {
                "id": "key",
                "kind": "directional",
                "positionM": [3.0, 5.0, 3.0],
                "targetM": [0.0, 0.5, 0.0],
                "intensity": 2.0
            }
        ],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    ord.entries = entries
        .iter()
        .map(|(cat, e)| (cat.clone(), e["asked"].as_str().unwrap().to_owned()))
        .collect();
    ord
}

fn fixed_glb_tools(glb: Vec<u8>, marks: Vec<ToolMark>) -> LocalTools {
    LocalTools::new().register(
        "gltf",
        Ok(ToolFacts {
            name: "gltf".to_owned(),
            version: "0.0.1".to_owned(),
            extra: Map::new(),
        }),
        move |_plan, work_dir| {
            let out_dir = work_dir.join("out");
            std::fs::create_dir_all(&out_dir).unwrap();
            std::fs::write(out_dir.join("scene.glb"), &glb).unwrap();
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

#[test]
fn check_declarations_answer_cdsq_and_unproven_stays_open() {
    let decls = declared();
    assert_eq!(decls.len(), CHECKS.len());
    let ids: BTreeSet<&str> = decls.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids.len(), 22);

    // Every check with cdsq_answers matches non-empty Answer entries
    let mut answered_count = 0usize;
    for d in &decls {
        if !d.answers.is_empty() {
            answered_count += 1;
            assert_eq!(d.answers, cdsq_answers(&d.id));
        }
    }
    assert!(answered_count >= 14);
    assert!(
        decls
            .iter()
            .find(|d| d.id == "v.contrast")
            .unwrap()
            .answers
            .is_empty()
    );

    // Unconfigured optional checks must return Unproven, never Pass!
    let ord = make_order(json!({
        "title": "Bare scene",
        "summary": "Minimal scene without entries or textures.",
        "bounds": { "x": 6.0, "y": 3.0, "z": 6.0 },
        "places": [{ "id": "p", "title": "Origin", "positionM": [0.0, 0.0, 0.0] }],
        "lights": [{ "id": "k", "kind": "directional" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    let bundle = empty_bundle();
    let made = with_real_make(&ord, &bundle, |make| {
        VirtualScene::new().assemble(make).unwrap()
    });
    for id in [
        "v.moving_clearance",
        "v.marking_depth",
        "v.uv_density",
        "v.brand_text",
        "v.loop",
    ] {
        let f = check_by_id(id, &made, &ord, &bundle);
        assert!(
            matches!(f, Finding::Unproven { .. }),
            "expected {id} to be Unproven when inputs absent, got {f:?}"
        );
    }
}

#[test]
fn all_eighteen_checks_pass_on_valid_scene_and_fail_on_each_defect() {
    let entries = rich_entries();
    let ord = rich_order(&entries);
    let bundle = bundle_with_entries(entries.clone());

    // Run end-to-end through cgs::kit::run and verify persisted GLB bytes + all 18 Pass!
    let world = World::new("checks-pass");
    let door_path = world.root.join("door.json");
    std::fs::write(&door_path, serde_json::to_vec(bundle.value()).unwrap()).unwrap();
    let door = FileDoor::new(door_path);
    let out = cgs::kit::run(&VirtualScene::new(), &ord, &world.env(&ord, &door)).unwrap();
    assert_eq!(out.state, OrderState::Made, "reasons={:?}", out.reasons);
    let created = out.creations[0];
    let stored = read_outputs(&world.store, created.creation, created.version);
    assert!(stored["scene"].starts_with(b"glTF"));

    let made_ok = with_real_make(&ord, &bundle, |make| {
        VirtualScene::new().assemble(make).unwrap()
    });
    for &(id, _) in &CHECKS {
        if matches!(id, "v.contrast" | "v.language_tag") {
            let f = check_by_id(id, &made_ok, &ord, &bundle);
            assert!(
                matches!(f, Finding::Unproven { .. }),
                "expected {id} to stay Unproven without over-claiming, got {f:?}"
            );
        } else {
            pass_check(id, &made_ok, &ord, &bundle);
        }
    }

    // 1. v.format fault (corrupt GLB & wrong media type)
    let mut bad_fmt = made_ok.clone();
    bad_fmt.outputs[0].bytes = b"not-a-glb".to_vec();
    fail_check("v.format", &bad_fmt, &ord, &bundle, "GLB");
    let mut bad_mt = made_ok.clone();
    bad_mt.outputs[0].media_type = "application/octet-stream".to_owned();
    fail_check("v.format", &bad_mt, &ord, &bundle, "media type");

    // 2. v.bounds fault (mesh outside bounds & mixed centered/origin frames exceeding total span)
    let oob_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "too-far".to_owned(),
            role_tag: None,
            min_m: [12.0, 0.0, 0.0],
            max_m: [13.0, 1.0, 1.0],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: Some(1.0),
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_bounds = made_ok.clone();
    bad_bounds.outputs[0].bytes = oob_glb;
    fail_check("v.bounds", &bad_bounds, &ord, &bundle, "bounds");

    let mixed_frame_glb = build_scene_glb(
        &[
            GlbMeshInput {
                name: "west".to_owned(),
                role_tag: None,
                min_m: [-4.5, 0.0, -0.2],
                max_m: [-3.5, 0.5, 0.2],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
            GlbMeshInput {
                name: "east".to_owned(),
                role_tag: None,
                min_m: [8.5, 0.0, -0.2],
                max_m: [9.5, 0.5, 0.2],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
        ],
        &GlbExtras::default(),
    );
    let mut bad_mixed = made_ok.clone();
    bad_mixed.outputs[0].bytes = mixed_frame_glb;
    fail_check("v.bounds", &bad_mixed, &ord, &bundle, "union bounds");

    // 3. v.marks fault (missing required Place mark)
    let mut bad_marks = made_ok.clone();
    bad_marks.marks.retain(|m| m.id != "place");
    fail_check("v.marks", &bad_marks, &ord, &bundle, "place");

    // 4. v.roughness fault (0.05 vs ordered 0.55)
    let rough_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.05,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_rough = made_ok.clone();
    bad_rough.outputs[0].bytes = rough_glb;
    fail_check("v.roughness", &bad_rough, &ord, &bundle, "roughnessFactor");

    // 5. v.colour fault (#DC2626 vs ordered #FAF9F6)
    let col_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#DC2626".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_col = made_ok.clone();
    bad_col.outputs[0].bytes = col_glb;
    fail_check("v.colour", &bad_col, &ord, &bundle, "colour");

    // 6. v.opacity fault (BLEND when ordered opaque)
    let trans_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "translucent".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_op = made_ok.clone();
    bad_op.outputs[0].bytes = trans_glb;
    fail_check("v.opacity", &bad_op, &ord, &bundle, "alphaMode");

    // 7. v.clearance fault (objects only 0.5 mm apart when cad.clearance = 5.0 mm)
    let tight_glb = build_scene_glb(
        &[
            GlbMeshInput {
                name: "plinth-a".to_owned(),
                role_tag: None,
                min_m: [-0.5, 0.0, -0.5],
                max_m: [0.5, 0.9, 0.5],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
            GlbMeshInput {
                name: "slider-b".to_owned(),
                role_tag: None,
                min_m: [0.5005, 0.0, -0.3],
                max_m: [1.1005, 0.6, 0.3],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
        ],
        &GlbExtras::default(),
    );
    let mut bad_clear = made_ok.clone();
    bad_clear.outputs[0].bytes = tight_glb;
    fail_check("v.clearance", &bad_clear, &ord, &bundle, "clearance");

    // 8. v.moving_clearance fault (animated shuttle closes gap to 0.5 mm < 4.0 mm)
    let collide_move_glb = build_scene_glb(
        &[
            GlbMeshInput {
                name: "plinth-a".to_owned(),
                role_tag: None,
                min_m: [-0.5, 0.0, -0.5],
                max_m: [0.5, 0.9, 0.5],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
            GlbMeshInput {
                name: "slider-b".to_owned(),
                role_tag: None,
                min_m: [1.5, 0.0, -0.3],
                max_m: [2.1, 0.6, 0.3],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: Some(vec![
                    (0.0, [0.0, 0.0, 0.0]),
                    (0.5, [-0.9995, 0.0, 0.0]),
                    (1.0, [0.0, 0.0, 0.0]),
                ]),
            },
        ],
        &GlbExtras::default(),
    );
    let mut bad_mov = made_ok.clone();
    bad_mov.outputs[0].bytes = collide_move_glb;
    fail_check(
        "v.moving_clearance",
        &bad_mov,
        &ord,
        &bundle,
        "moving clearance",
    );

    // 9. v.marking_depth fault (embossed badge only 0.2 mm thick < 1.2 mm)
    let thin_mark_glb = build_scene_glb(
        &[
            GlbMeshInput {
                name: "plinth-a".to_owned(),
                role_tag: None,
                min_m: [-0.5, 0.0, -0.5],
                max_m: [0.5, 0.9, 0.5],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
            GlbMeshInput {
                name: "marking-plinth-a".to_owned(),
                role_tag: Some("marking".to_owned()),
                min_m: [-0.2, 0.9, -0.2],
                max_m: [0.2, 0.9002, 0.2],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
        ],
        &GlbExtras::default(),
    );
    let mut bad_mark_depth = made_ok.clone();
    bad_mark_depth.outputs[0].bytes = thin_mark_glb;
    fail_check(
        "v.marking_depth",
        &bad_mark_depth,
        &ord,
        &bundle,
        "marking-depth",
    );

    // 10. v.interpenetration fault (crossing meshes)
    let cross_glb = build_scene_glb(
        &[
            GlbMeshInput {
                name: "plinth-a".to_owned(),
                role_tag: None,
                min_m: [-0.5, 0.0, -0.5],
                max_m: [0.5, 0.9, 0.5],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
            GlbMeshInput {
                name: "slider-b".to_owned(),
                role_tag: None,
                min_m: [0.0, 0.1, -0.2],
                max_m: [1.0, 0.7, 0.2],
                colour_hex: "#FAF9F6".to_owned(),
                roughness: 0.55,
                opacity: "opaque".to_owned(),
                emissive_allowed: false,
                uv_scale_m: None,
                anim_translation_m: None,
            },
        ],
        &GlbExtras::default(),
    );
    let mut bad_inter = made_ok.clone();
    bad_inter.outputs[0].bytes = cross_glb;
    fail_check("v.interpenetration", &bad_inter, &ord, &bundle, "intersect");

    // 11. v.grounding fault (floating mesh at min_y = 0.50 m)
    let float_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.5, -0.5],
            max_m: [0.5, 1.4, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_ground = made_ok.clone();
    bad_ground.outputs[0].bytes = float_glb;
    fail_check("v.grounding", &bad_ground, &ord, &bundle, "floating");

    // 12. v.uv_density fault (10x scaled UVs against tileSizeM=1.0)
    let bad_uv_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: Some(0.1),
            anim_translation_m: None,
        }],
        &GlbExtras {
            tile_size_m: Some(1.0),
            ..GlbExtras::default()
        },
    );
    let mut bad_uv = made_ok.clone();
    bad_uv.outputs[0].bytes = bad_uv_glb;
    fail_check("v.uv_density", &bad_uv, &ord, &bundle, "UV density");

    // 13. v.palette fault (dark polarity with white ground & dark ink)
    let mut bad_pal_entries = entries.clone();
    bad_pal_entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "inverted",
            r###"
[fields]
polarity = "dark"
ground = "#FFFFFF"
ink = "#111827"
"###,
        ),
    );
    let mut ord_pal = ord.clone();
    ord_pal
        .entries
        .insert("look".to_owned(), "inverted".to_owned());
    let bad_pal_bundle = bundle_with_entries(bad_pal_entries);
    fail_check(
        "v.palette",
        &made_ok,
        &ord_pal,
        &bad_pal_bundle,
        "luminance",
    );

    // 14. v.contrast fault (ink on ground contrast < 4.5:1)
    let mut bad_con_entries = entries.clone();
    bad_con_entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "low-contrast",
            r###"
[fields]
polarity = "light"
ground = "#E5E7EB"
surface = "#D1D5DB"
ink = "#9CA3AF"
contrast-min = 4.5
"###,
        ),
    );
    let mut ord_con = ord.clone();
    ord_con
        .entries
        .insert("look".to_owned(), "low-contrast".to_owned());
    let bad_con_bundle = bundle_with_entries(bad_con_entries);
    fail_check(
        "v.contrast",
        &made_ok,
        &ord_con,
        &bad_con_bundle,
        "contrast",
    );

    // 16. v.brand_text fault (mismatched slogan in GLB extras)
    let bad_brand_glb = build_scene_glb(
        &[],
        &GlbExtras {
            brand: Some(json!({
                "displayName": "Atelier Gamma",
                "slogan": "Wrong Slogan",
                "shortName": "GAMMA"
            })),
            ..GlbExtras::default()
        },
    );
    let mut bad_brand = made_ok.clone();
    bad_brand.outputs[0].bytes = bad_brand_glb;
    fail_check("v.brand_text", &bad_brand, &ord, &bundle, "slogan");

    // 17. v.loop fault (non-matching start/end keyframe when motion.loop = "loop")
    let unlooped_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "slider-b".to_owned(),
            role_tag: None,
            min_m: [1.5, 0.0, -0.3],
            max_m: [2.1, 0.6, 0.3],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: Some(vec![(0.0, [0.0, 0.0, 0.0]), (1.0, [0.5, 0.0, 0.0])]),
        }],
        &GlbExtras::default(),
    );
    let mut bad_loop = made_ok.clone();
    bad_loop.outputs[0].bytes = unlooped_glb;
    fail_check("v.loop", &bad_loop, &ord, &bundle, "keyframe");

    // 18. v.lights fault: missing KHR_lights_punctual in GLB when directional/point/spot ordered,
    // plus accidental emissiveFactor on a non-emitter mesh.
    let no_punctual_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras {
            has_punctual_lights: false,
            ..GlbExtras::default()
        },
    );
    let mut bad_lights_made = made_ok.clone();
    bad_lights_made.outputs[0].bytes = no_punctual_glb;
    fail_check(
        "v.lights",
        &bad_lights_made,
        &ord,
        &bundle,
        "KHR_lights_punctual",
    );

    // Additional edge-case guarantees: sunk object fails v.grounding, 100% zero-UVs fail v.uv_density,
    // missing floor returns Unproven in v.palette, and mismatched floor GLB fails v.palette.
    let sunk_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, -0.04, -0.5],
            max_m: [0.5, 0.86, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut bad_sunk = made_ok.clone();
    bad_sunk.outputs[0].bytes = sunk_glb;
    fail_check("v.grounding", &bad_sunk, &ord, &bundle, "floating");

    let no_floor_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut no_floor_made = made_ok.clone();
    no_floor_made.outputs[0].bytes = no_floor_glb;
    assert!(matches!(
        check_by_id("v.palette", &no_floor_made, &ord, &bundle),
        Finding::Unproven { .. }
    ));

    // Zeroed UVs (100% degenerate area) fail v.uv_density instead of returning Unproven.
    let mut zero_uv_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: Some(1.0),
            anim_translation_m: None,
        }],
        &GlbExtras {
            tile_size_m: Some(1.0),
            ..GlbExtras::default()
        },
    );
    let parsed_uv = cgsv::glb::GlbModel::parse(&zero_uv_glb).unwrap();
    let uv_bv = parsed_uv.root["accessors"][1]["bufferView"]
        .as_u64()
        .unwrap() as usize;
    let uv_off = parsed_uv.root["bufferViews"][uv_bv]["byteOffset"]
        .as_u64()
        .unwrap() as usize;
    let uv_len = parsed_uv.root["bufferViews"][uv_bv]["byteLength"]
        .as_u64()
        .unwrap() as usize;
    let json_len = u32::from_le_bytes(zero_uv_glb[12..16].try_into().unwrap()) as usize;
    let bin_start = 12 + 8 + json_len + 8;
    zero_uv_glb[bin_start + uv_off..bin_start + uv_off + uv_len].fill(0);
    let mut bad_zero_uv = made_ok.clone();
    bad_zero_uv.outputs[0].bytes = zero_uv_glb;
    fail_check("v.uv_density", &bad_zero_uv, &ord, &bundle, "degenerate UV");

    // Non-emissive mesh with accidental emissiveFactor via BadGlbEngine must abandon with Defect.
    let bad_lights_world = World::new("bad-lights");
    let raw_emissive = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: true,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras {
            has_punctual_lights: true,
            ..GlbExtras::default()
        },
    );
    let mut patched_emissive = raw_emissive.clone();
    let needle_bytes = br#""emissive":true"#;
    let repl_bytes = br#""emissiv_":true"#;
    if let Some(pos) = patched_emissive
        .windows(needle_bytes.len())
        .position(|w| w == needle_bytes)
    {
        patched_emissive[pos..pos + repl_bytes.len()].copy_from_slice(repl_bytes);
    }
    let bad_tools = fixed_glb_tools(
        patched_emissive,
        made_ok
            .marks
            .iter()
            .map(|m| ToolMark {
                id: m.id.clone(),
                role: cgsv::brief::MarkRole::Object,
                position_m: [0.0, 0.0, 0.0],
                length_m: None,
                words: None,
            })
            .collect(),
    );
    let mut bad_env = bad_lights_world.env(&ord, &door);
    bad_env.tools = Some(&bad_tools);
    let bad_emit_out = cgs::kit::run(&VirtualScene::new(), &ord, &bad_env).unwrap();
    assert_eq!(bad_emit_out.state, OrderState::Abandoned);
    assert!(
        bad_emit_out
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Defect),
        "expected Defect reason on emissive non-emitter failure, got {:?}",
        bad_emit_out.reasons
    );

    // Explicitly ungrounded ("grounded": false, no supportId) suspended object must NOT fail v.grounding!
    let lamp_ord = make_order(json!({
        "title": "Suspended gallery lamp",
        "summary": "Hovering overhead pendant without physical floor contact.",
        "bounds": { "x": 6.0, "y": 4.0, "z": 6.0 },
        "objects": [{
            "id": "pendant-lamp",
            "title": "Overhead lamp",
            "primitive": "sphere",
            "sizeM": { "x": 0.4, "y": 0.4, "z": 0.4 },
            "positionM": [0.0, 2.0, 0.0],
            "grounded": false,
            "emissive": true
        }],
        "lights": [{ "id": "lamp-pt", "kind": "point", "positionM": [0.0, 2.0, 0.0], "intensity": 2.0 }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    let lamp_world = World::new("suspended-lamp");
    let lamp_out = cgs::kit::run(
        &VirtualScene::new(),
        &lamp_ord,
        &lamp_world.env(&lamp_ord, &door),
    )
    .unwrap();
    assert_eq!(
        lamp_out.state,
        OrderState::Made,
        "suspended grounded=false lamp should pass grounding, reasons={:?}",
        lamp_out.reasons
    );

    // Accent-only scene leaves v.surface Unproven (never closing look.surface), while v.accent passes.
    let accent_only_ord = make_order(json!({
        "title": "Accent-only scene",
        "summary": "Only an accent plinth without surface objects.",
        "bounds": { "x": 6.0, "y": 4.0, "z": 6.0 },
        "objects": [{
            "id": "hero",
            "title": "Hero plinth",
            "primitive": "box",
            "sizeM": { "x": 1.0, "y": 0.9, "z": 1.0 },
            "positionM": [0.0, 0.0, 0.0],
            "grounded": true,
            "accent": true
        }],
        "lights": [{ "id": "key", "kind": "directional" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }));
    let accent_made = with_real_make(&accent_only_ord, &bundle, |make| {
        VirtualScene::new().assemble(make).unwrap()
    });
    pass_check("v.palette", &accent_made, &accent_only_ord, &bundle);
    pass_check("v.accent", &accent_made, &accent_only_ord, &bundle);
    assert!(matches!(
        check_by_id("v.surface", &accent_made, &accent_only_ord, &bundle),
        Finding::Unproven { .. }
    ));

    // Wrong colour or omitted mesh in GLB fails dedicated v.accent check cleanly.
    let wrong_accent_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "hero".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#DC2626".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    let mut wrong_accent_made = accent_made.clone();
    wrong_accent_made.outputs[0].bytes = wrong_accent_glb;
    fail_check(
        "v.accent",
        &wrong_accent_made,
        &accent_only_ord,
        &bundle,
        "look.accent",
    );

    // Tone checks (v.language_tag, v.prefer_words, v.heading_case) inspect exported GLB text
    // via `cgs_tone::check` and return Unproven when the GLB carries no titles/text.
    let bad_tone_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras {
            title: Some("Utilize Of Color".to_owned()),
            summary: Some("Utilize center bay.".to_owned()),
            has_punctual_lights: true,
            ..GlbExtras::default()
        },
    );
    let mut bad_tone_made = made_ok.clone();
    bad_tone_made.outputs[0].bytes = bad_tone_glb;
    fail_check(
        "v.prefer_words",
        &bad_tone_made,
        &ord,
        &bundle,
        "avoided term",
    );
    fail_check(
        "v.language_tag",
        &bad_tone_made,
        &ord,
        &bundle,
        "US spelling",
    );
    fail_check(
        "v.heading_case",
        &bad_tone_made,
        &ord,
        &bundle,
        "sentence case",
    );

    let bare_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: None,
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras::default(),
    );
    // Object node `extras.cgsvObject.title` alone (clean scene title) must also trigger tone checks!
    let bad_obj_glb = build_scene_glb(
        &[GlbMeshInput {
            name: "plinth-a".to_owned(),
            role_tag: Some("place-obj".to_owned()),
            min_m: [-0.5, 0.0, -0.5],
            max_m: [0.5, 0.9, 0.5],
            colour_hex: "#FAF9F6".to_owned(),
            roughness: 0.55,
            opacity: "opaque".to_owned(),
            emissive_allowed: false,
            uv_scale_m: None,
            anim_translation_m: None,
        }],
        &GlbExtras {
            title: Some("Clean gallery stage".to_owned()),
            has_punctual_lights: true,
            ..GlbExtras::default()
        },
    );
    let parsed_obj = cgsv::glb::GlbModel::parse(&bad_obj_glb).unwrap();
    let mut root_obj = parsed_obj.root.clone();
    root_obj["nodes"][0]["extras"] =
        json!({ "cgsvObject": { "title": "Utilize Of Color Plinth" } });
    let mut obj_json = serde_json::to_vec(&root_obj).unwrap();
    while !obj_json.len().is_multiple_of(4) {
        obj_json.push(b' ');
    }
    let old_jlen = u32::from_le_bytes(bad_obj_glb[12..16].try_into().unwrap()) as usize;
    let bin_chunk = &bad_obj_glb[12 + 8 + old_jlen..];
    let total_len = 12 + 8 + obj_json.len() + bin_chunk.len();
    let mut rebuilt_obj_glb = Vec::with_capacity(total_len);
    rebuilt_obj_glb.extend_from_slice(b"glTF");
    rebuilt_obj_glb.extend_from_slice(&2u32.to_le_bytes());
    rebuilt_obj_glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    rebuilt_obj_glb.extend_from_slice(&(obj_json.len() as u32).to_le_bytes());
    rebuilt_obj_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    rebuilt_obj_glb.extend_from_slice(&obj_json);
    rebuilt_obj_glb.extend_from_slice(bin_chunk);
    let mut bad_obj_made = made_ok.clone();
    bad_obj_made.outputs[0].bytes = rebuilt_obj_glb;
    fail_check(
        "v.prefer_words",
        &bad_obj_made,
        &ord,
        &bundle,
        "avoided term",
    );
    fail_check(
        "v.language_tag",
        &bad_obj_made,
        &ord,
        &bundle,
        "US spelling",
    );
    fail_check(
        "v.heading_case",
        &bad_obj_made,
        &ord,
        &bundle,
        "sentence case",
    );
    let mut no_text_made = made_ok.clone();
    no_text_made.outputs[0].bytes = bare_glb;
    no_text_made.alt.clear();
    for id in ["v.language_tag", "v.prefer_words", "v.heading_case"] {
        assert!(
            matches!(
                check_by_id(id, &no_text_made, &ord, &bundle),
                Finding::Unproven { .. }
            ),
            "expected {id} Unproven when GLB has no titles/text"
        );
    }
}

/// Orders the rich scene with one look and gives back what was made of it.
fn made_with_look(toml: &str) -> cgs::kit::Made {
    let mut entries = rich_entries();
    entries.insert("look".to_owned(), entry_from_toml("cdsl", "tried", toml));
    entries.remove("brand");
    let ord = rich_order(&entries);
    let bundle = bundle_with_entries(entries);
    let made = with_real_make(&ord, &bundle, |make| {
        VirtualScene::new().assemble(make).unwrap()
    });
    for id in ["v.palette", "v.contrast"] {
        let finding = check_by_id(id, &made, &ord, &bundle);
        assert!(
            matches!(finding, Finding::Pass | Finding::Unproven { .. }),
            "{id} on {toml}: {finding:?}"
        );
    }
    made
}

fn told(made: &cgs::kit::Made) -> Vec<&str> {
    made.not_followed
        .iter()
        .filter(|nf| nf.category == "look")
        .map(|nf| nf.field.as_str())
        .collect()
}

#[test]
fn colours_that_cannot_be_kept_together_give_way_and_are_told() {
    // An accent close to the red of an alarm is no fault of a scene that shows no alarm.
    let blue = made_with_look("[fields]\naccent = \"#1D4ED8\"\n");
    assert!(told(&blue).is_empty(), "{:?}", blue.not_followed);

    // A black ground alone brings its light ink with it.
    let black = made_with_look("[fields]\nground = \"#09090B\"\n");
    assert!(told(&black).is_empty(), "{:?}", black.not_followed);
    let look = &black.settings["plan"]["design"]["look"];
    assert_eq!(look["polarity"], "dark");
    assert_eq!(look["ground"], "#09090B");

    // Two that exclude each other: the ground stays, the ink is told.
    let grey = made_with_look("[fields]\nground = \"#FFFFFF\"\nink = \"#FACC15\"\n");
    assert_eq!(told(&grey), ["ink"]);
    assert_eq!(grey.settings["leftOut"], json!(["look.ink"]));
}
