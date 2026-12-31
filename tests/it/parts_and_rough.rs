use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use cgs::door::FileDoor;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Order, OrderId,
    Rights, Styles,
};
use cgs::parts::LocalParts;
use cgs::store::{OrderState, Store as _, VersionQuery};
use cgsv::generator::VirtualScene;
use cgsv::plan::{SCENE_MEDIA_TYPE, ScenePlan};
use serde_json::{Value, json};

use crate::common::{GlbExtras, GlbMeshInput, World, build_scene_glb};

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
    out.extend_from_slice(&36u32.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&96_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

struct RecordingPartGen {
    letter: &'static str,
    kind: &'static str,
    role: &'static str,
    media_type: &'static str,
    call_log: Arc<Mutex<Vec<String>>>,
}

impl Generator for RecordingPartGen {
    fn declaration(&self) -> Declaration {
        let marks = match self.kind {
            "cad.part" => vec![
                MarkDecl::new("face", MarkKind::Place),
                MarkDecl::new("joint", MarkKind::Place),
            ],
            "image.picture" => vec![MarkDecl::new("frame", MarkKind::Place)],
            "sound.effect" => vec![
                MarkDecl::new("hit", MarkKind::Time),
                MarkDecl::new("note", MarkKind::Time),
                MarkDecl::new("seam", MarkKind::Time),
            ],
            _ => Vec::new(),
        };
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks,
                rough: true,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }

    fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
        let tag = make
            .order
            .brief
            .get("revisionTag")
            .and_then(|v| v.as_str())
            .unwrap_or("r1")
            .to_owned();
        self.call_log
            .lock()
            .unwrap()
            .push(format!("{}:{}:rough={}", self.kind, tag, make.order.rough));

        let (bytes, pixels, duration_ms, marks) = match self.kind {
            "cad.part" => {
                let glb = build_scene_glb(
                    &[GlbMeshInput {
                        name: format!("bracket-{tag}"),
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
                let marks = vec![
                    Mark {
                        id: "joint".to_owned(),
                        kind: MarkKind::Place,
                        // CAD um (X, Y, Z) = (500_000, 250_000, 100_000) -> right-handed glTF m (0.5, 0.1, -0.25)
                        position: MarkPosition::Coords(vec![500_000, 250_000, 100_000]),
                        length: Some(150_000),
                        words: Some(format!("bracket joint {tag}")),
                    },
                    Mark {
                        id: "joint:pedestal".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![500_000, 250_000, 100_000]),
                        length: Some(150_000),
                        words: Some(format!("bracket joint {tag}")),
                    },
                    Mark {
                        id: "face".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![0, 0, 300_000]),
                        length: None,
                        words: Some("top face".to_owned()),
                    },
                ];
                (glb, None, None, marks)
            }
            "image.picture" => {
                let png = minimal_png_bytes(640, 480);
                // KINDS.md row `i`: marks use normalized 0..1000 picture coordinates.
                let marks = vec![
                    Mark {
                        id: "frame".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![100, 100, 900, 900]),
                        length: Some(800),
                        words: Some(format!("plaque frame {tag}")),
                    },
                    Mark {
                        id: "frame:plaque".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![100, 100, 900, 900]),
                        length: Some(800),
                        words: Some(format!("plaque frame {tag}")),
                    },
                ];
                (
                    png,
                    Some(cgs::noun::Pixels {
                        width: 640,
                        height: 480,
                    }),
                    None,
                    marks,
                )
            }
            "sound.effect" => {
                let cue_ms = make
                    .order
                    .brief
                    .get("cueMs")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1800);
                let wav = minimal_wav_bytes();
                let marks = vec![
                    Mark {
                        id: "hit".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(cue_ms),
                        length: Some(400),
                        words: Some(format!("chime hit {tag}")),
                    },
                    Mark {
                        id: "hit:bell".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(cue_ms),
                        length: Some(400),
                        words: Some(format!("chime hit {tag}")),
                    },
                    Mark {
                        id: "note".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(cue_ms + 200),
                        length: None,
                        words: None,
                    },
                    Mark {
                        id: "seam".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(cue_ms + 400),
                        length: None,
                        words: None,
                    },
                ];
                (wav, None, Some(1000), marks)
            }
            _ => (Vec::new(), None, None, Vec::new()),
        };

        Ok(Made {
            outputs: vec![MadeOutput {
                role: self.role.to_owned(),
                bytes,
                media_type: self.media_type.to_owned(),
                pixels,
                duration_ms,
            }],
            alt: BTreeMap::from([("en".to_owned(), format!("Part {} {tag}", self.kind))]),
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
            settings: json!({ "tag": tag })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks,
        })
    }
}

fn recording_parts(root: &Path, log: Arc<Mutex<Vec<String>>>) -> LocalParts {
    LocalParts::new()
        .route(
            "cad.part",
            root.join("cgsc"),
            root.join("store-c"),
            RecordingPartGen {
                letter: "c",
                kind: "cad.part",
                role: "model",
                media_type: SCENE_MEDIA_TYPE,
                call_log: Arc::clone(&log),
            },
        )
        .route(
            "image.picture",
            root.join("cgsi"),
            root.join("store-i"),
            RecordingPartGen {
                letter: "i",
                kind: "image.picture",
                role: "picture",
                media_type: "image/png",
                call_log: Arc::clone(&log),
            },
        )
        .route(
            "sound.effect",
            root.join("cgsz"),
            root.join("store-z"),
            RecordingPartGen {
                letter: "z",
                kind: "sound.effect",
                role: "wav",
                media_type: "audio/wav",
                call_log: log,
            },
        )
}

fn three_part_brief(
    cad_tag: &str,
    cad_rough: Option<bool>,
    img_tag: &str,
    img_rough: Option<bool>,
    snd_tag: &str,
    snd_cue_ms: i64,
    snd_rough: Option<bool>,
) -> Value {
    let mut cad_part = json!({
        "role": "hero-bracket",
        "kind": "cad.part",
        "brief": { "revisionTag": cad_tag },
        "needsMarks": [{ "id": "joint:pedestal", "kind": "place" }],
        "objectId": "pedestal"
    });
    if let Some(r) = cad_rough {
        cad_part["rough"] = json!(r);
    }

    let mut img_part = json!({
        "role": "wall-map",
        "kind": "image.picture",
        "brief": { "revisionTag": img_tag },
        "needsMarks": [{ "id": "frame:plaque", "kind": "place" }],
        "markDeps": [{ "part": "hero-bracket", "mark": "joint:pedestal" }],
        "objectId": "pedestal",
        "placeId": "entry"
    });
    if let Some(r) = img_rough {
        img_part["rough"] = json!(r);
    }

    let mut snd_part = json!({
        "role": "entry-chime",
        "kind": "sound.effect",
        "brief": { "revisionTag": snd_tag, "cueMs": snd_cue_ms },
        "needsMarks": [{ "id": "hit:bell", "kind": "time" }],
        "markDeps": [{ "part": "hero-bracket", "mark": "joint:pedestal" }],
        "placeId": "entry"
    });
    if let Some(r) = snd_rough {
        snd_part["rough"] = json!(r);
    }

    json!({
        "title": "Gallery exhibition with contracted parts",
        "summary": "Combines cad.part bracket, image.picture plaque texture, and sound.effect bell.",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "places": [
            {
                "id": "entry",
                "title": "Gallery threshold",
                "kind": "viewpoint",
                "positionM": [0.0, 0.0, 2.5],
                "facingDeg": 0.0
            }
        ],
        "objects": [
            {
                "id": "pedestal",
                "title": "Hero exhibit pedestal",
                "primitive": "box",
                "sizeM": { "x": 1.0, "y": 0.9, "z": 1.0 },
                "positionM": [0.0, 0.0, 0.0],
                "grounded": true,
                "partRole": "hero-bracket",
                "texturePartRole": "wall-map",
                "accent": true
            }
        ],
        "lights": [
            {
                "id": "key",
                "kind": "directional",
                "positionM": [3.0, 5.0, 4.0],
                "targetM": [0.0, 0.5, 0.0],
                "intensity": 2.0
            }
        ],
        "parts": [cad_part, img_part, snd_part],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    })
}

#[test]
fn contracts_cad_image_and_sound_parts_driving_marks_timing_and_joins() {
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-contract");
    let log = Arc::new(Mutex::new(Vec::new()));
    let parts = recording_parts(&world.root, Arc::clone(&log));

    let order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "work": "gallery-parts",
        "brief": three_part_brief("c1", None, "i1", None, "s1", 1800, None),
        "requestedAt": "2026-12-29T12:00:00.000Z[UTC]"
    }))
    .unwrap();

    let out = cgs::kit::run(
        &VirtualScene::new(),
        &order,
        &world.env_with_parts(&order, &door, &parts),
    )
    .unwrap();
    assert_eq!(out.state, OrderState::Made, "reasons={:?}", out.reasons);
    assert!(!out.rough);

    // markDeps forced cad.part to execute strictly before image.picture & sound.effect
    let calls = log.lock().unwrap();
    assert_eq!(calls.len(), 3, "calls={calls:?}");
    assert!(
        calls[0].starts_with("cad.part:"),
        "expected cad.part first due to markDeps, calls={calls:?}"
    );

    // Check stored CreationInfo & chain.toml for all three contracted part works
    let v1 = out.creations[0];
    let info = world
        .store
        .info(v1.creation, VersionQuery::Version(v1.version))
        .unwrap();
    assert_eq!(info.parents.len(), 3);
    let chain = std::fs::read_to_string(
        world
            .root
            .join("store/works/gallery-parts/versions/1/chain.toml"),
    )
    .unwrap();
    assert!(chain.contains("hero-bracket"));
    assert!(chain.contains("wall-map"));
    assert!(chain.contains("entry-chime"));

    // Compile ScenePlan with real PartsCall to inspect mark-driven joins, pixels, places, and sound cue timing
    let dir = crate::common::temp_dir("plan-check");
    let parts_for_plan = recording_parts(&dir, Arc::new(Mutex::new(Vec::new())));
    struct PlanCapture(Arc<Mutex<Option<ScenePlan>>>);
    impl Generator for PlanCapture {
        fn declaration(&self) -> Declaration {
            VirtualScene::new().declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            cgsv::checks::all()
        }
        fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
            let style = cgsv::style::ResolvedSceneStyle::resolve(
                make.entries,
                make.person_words,
                make.order.rough,
            );
            let dir = crate::common::temp_dir("cap-plan");
            let compiled = cgsv::plan::compile(make, &style, &dir)?;
            *self.0.lock().unwrap() = Some(compiled.plan);
            let _ = std::fs::remove_dir_all(&dir);
            Err(cgs::Refusal::unavailable("captured"))
        }
    }
    let cap_store = World::new("plan-cap");
    let cap_arc = Arc::new(Mutex::new(None));
    let cap_res = cgs::kit::run(
        &PlanCapture(Arc::clone(&cap_arc)),
        &order,
        &cap_store.env_with_parts(&order, &door, &parts_for_plan),
    );
    let plan = cap_arc
        .lock()
        .unwrap()
        .take()
        .unwrap_or_else(|| panic!("PlanCapture did not run: {cap_res:?}"));
    let _ = std::fs::remove_dir_all(&dir);

    // 1. cad.part join offset driven by `joint:pedestal` mark (0.5, 0.1, 0.25)
    // 1. cad.part join offset driven by `joint:pedestal` mark in right-handed Y-up glTF (0.5, 0.1, -0.25)
    assert_eq!(plan.objects[0].part_join_offset_m, Some([0.5, 0.1, -0.25]));
    assert!(
        plan.objects[0]
            .part_asset
            .as_deref()
            .unwrap()
            .ends_with("hero-bracket.glb")
    );
    // 2. image.picture frame marks (0..1000) + texture dimensions (640x480)
    assert_eq!(
        plan.objects[0].texture_asset.as_deref(),
        Some("parts/wall-map.png")
    );
    let img_part = plan.parts.iter().find(|p| p.role == "wall-map").unwrap();
    assert_eq!(img_part.pixels, Some([640, 480]));
    assert!(img_part.marks.iter().any(|m| m.id == "frame:plaque"));
    // 3. sound.effect hit time & place coordinates driven by `hit:bell` (1800 ms) + `placeId = "entry"`
    assert_eq!(plan.sounds.len(), 1);
    assert_eq!(plan.sounds[0].at_ms, 1800);
    assert_eq!(plan.sounds[0].position_m, [0.0, 0.0, 2.5]);
    assert_eq!(
        plan.sounds[0].asset_path.as_deref(),
        Some("parts/entry-chime.wav")
    );
}

#[test]
fn single_part_revision_and_rough_part_exchange() {
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-rough");
    let log = Arc::new(Mutex::new(Vec::new()));
    let parts = recording_parts(&world.root, Arc::clone(&log));
    let cgsv_gen = VirtualScene::new();

    // 1. Rough whole (`rough: true`): all three parts ordered as rough, rough whole still succeeds with marks, and `latest` stays empty.
    let rough_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "work": "rough-exchange",
        "rough": true,
        "brief": three_part_brief("r0", None, "r0", None, "r0", 900, None),
        "requestedAt": "2026-12-29T12:10:00.000Z[UTC]"
    }))
    .unwrap();
    let r_out = cgs::kit::run(
        &cgsv_gen,
        &rough_order,
        &world.env_with_parts(&rough_order, &door, &parts),
    )
    .unwrap();
    assert_eq!(r_out.state, OrderState::Made);
    assert!(r_out.rough);
    let r_ref = r_out.creations[0];
    assert!(
        world
            .store
            .info(r_ref.creation, VersionQuery::Latest)
            .unwrap()
            .rough
    );
    assert!(
        !world
            .root
            .join("store/works/rough-exchange/latest")
            .exists()
    );

    // 2. Exchange rough parts ONE AT A TIME (`order.revises` + `order.part`):
    // 2a. Exchange `hero-bracket` (rough -> finished). Whole stays rough because `wall-map` and `entry-chime` are still rough!
    let ex1: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "revises": { "creation": r_ref.creation, "version": r_ref.version },
        "part": "hero-bracket",
        "brief": three_part_brief("f1", Some(false), "r0", Some(true), "r0", 900, Some(true)),
        "requestedAt": "2026-12-29T12:11:00.000Z[UTC]"
    }))
    .unwrap();
    let ex1_out =
        cgs::kit::run(&cgsv_gen, &ex1, &world.env_with_parts(&ex1, &door, &parts)).unwrap();
    assert_eq!(ex1_out.state, OrderState::Made);
    assert!(
        ex1_out.rough,
        "whole must stay rough while wall-map and entry-chime remain rough"
    );
    assert!(
        world
            .store
            .info(r_ref.creation, VersionQuery::Latest)
            .unwrap()
            .rough
    );
    assert!(
        !world
            .root
            .join("store/works/rough-exchange/latest")
            .exists()
    );

    // 2b. Exchange `wall-map` (rough -> finished). Whole STILL stays rough because `entry-chime` is still rough!
    let ex2: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "revises": { "creation": ex1_out.creations[0].creation, "version": ex1_out.creations[0].version },
        "part": "wall-map",
        "brief": three_part_brief("f1", Some(false), "f1", Some(false), "r0", 900, Some(true)),
        "requestedAt": "2026-12-29T12:12:00.000Z[UTC]"
    }))
    .unwrap();
    let ex2_out =
        cgs::kit::run(&cgsv_gen, &ex2, &world.env_with_parts(&ex2, &door, &parts)).unwrap();
    assert_eq!(ex2_out.state, OrderState::Made);
    assert!(
        ex2_out.rough,
        "whole must stay rough while entry-chime remains rough"
    );

    // 2c. Exchange final rough part `entry-chime` (rough -> finished): whole becomes finished!
    let ex3: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "revises": { "creation": ex2_out.creations[0].creation, "version": ex2_out.creations[0].version },
        "part": "entry-chime",
        "brief": three_part_brief("f1", Some(false), "f1", Some(false), "f1", 1500, Some(false)),
        "requestedAt": "2026-12-29T12:13:00.000Z[UTC]"
    }))
    .unwrap();
    let ex3_out =
        cgs::kit::run(&cgsv_gen, &ex3, &world.env_with_parts(&ex3, &door, &parts)).unwrap();
    assert_eq!(ex3_out.state, OrderState::Made);
    assert!(
        !ex3_out.rough,
        "all parts finished -> whole must be finished"
    );
    let fin_ref = ex3_out.creations[0];
    assert_eq!(
        world
            .store
            .info(r_ref.creation, VersionQuery::Latest)
            .unwrap()
            .version,
        fin_ref.version
    );

    // 3. Revise ONLY `entry-chime` in the finished whole (`f1` -> `f2`): hero-bracket and wall-map stay identical!
    let calls_before = log.lock().unwrap().len();
    let rev_sound: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "revises": { "creation": fin_ref.creation, "version": fin_ref.version },
        "part": "entry-chime",
        "brief": three_part_brief("f1", Some(false), "f1", Some(false), "f2", 2400, Some(false)),
        "requestedAt": "2026-12-29T12:14:00.000Z[UTC]"
    }))
    .unwrap();
    let rev_out = cgs::kit::run(
        &cgsv_gen,
        &rev_sound,
        &world.env_with_parts(&rev_sound, &door, &parts),
    )
    .unwrap();
    assert_eq!(rev_out.state, OrderState::Made);
    let rev_ref = rev_out.creations[0];
    assert_ne!(rev_ref.version, fin_ref.version);

    let new_calls = &log.lock().unwrap()[calls_before..];
    assert_eq!(
        new_calls,
        &["sound.effect:f2:rough=false"],
        "only changed part may be re-built, got {new_calls:?}"
    );

    let fin_info = world
        .store
        .info(fin_ref.creation, VersionQuery::Version(fin_ref.version))
        .unwrap();
    let rev_info = world
        .store
        .info(rev_ref.creation, VersionQuery::Version(rev_ref.version))
        .unwrap();
    // Unchanged cad.part and image.picture parents must keep exact creation+version!
    assert_eq!(fin_info.parents[0], rev_info.parents[0]);
    assert_eq!(fin_info.parents[1], rev_info.parents[1]);
    assert_ne!(fin_info.parents[2], rev_info.parents[2]);
}

#[test]
fn cyclic_mark_deps_and_missing_part_marks_refuse_cleanly() {
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-bad");
    let call_log = Arc::new(Mutex::new(Vec::new()));
    let parts = recording_parts(&world.root, Arc::clone(&call_log));
    let cgsv_gen = VirtualScene::new();

    // 1. Cycle between part A and part B via markDeps refuses BEFORE ordering independent part 0!
    let cycle_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "brief": {
            "title": "Cyclic parts test",
            "summary": "Detect cyclic markDeps cleanly before ordering any part.",
            "mode": "world",
            "bounds": { "x": 4.0, "y": 3.0, "z": 4.0 },
            "places": [{ "id": "p", "title": "Origin", "positionM": [0.0, 0.0, 0.0] }],
            "parts": [
                {
                    "role": "independent-first",
                    "kind": "cad.part"
                },
                {
                    "role": "part-a",
                    "kind": "cad.part",
                    "markDeps": [{ "part": "part-b", "mark": "frame:plaque" }]
                },
                {
                    "role": "part-b",
                    "kind": "image.picture",
                    "markDeps": [{ "part": "part-a", "mark": "joint:pedestal" }]
                }
            ],
            "lights": [{ "id": "k", "kind": "directional" }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2026-12-29T12:20:00.000Z[UTC]"
    }))
    .unwrap();
    let err = cgs::kit::run(
        &cgsv_gen,
        &cycle_order,
        &world.env_with_parts(&cycle_order, &door, &parts),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("cycle"),
        "expected cycle refusal, got {err}"
    );
    assert!(
        call_log.lock().unwrap().is_empty(),
        "cyclic markDeps must refuse before calling any part generator, calls={:?}",
        call_log.lock().unwrap()
    );

    // 2. Missing contracted part mark refused by PartsCall / kit
    let missing_mark_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "brief": {
            "title": "Missing part mark test",
            "summary": "Fail cleanly when part does not emit needed mark.",
            "mode": "world",
            "bounds": { "x": 4.0, "y": 3.0, "z": 4.0 },
            "places": [{ "id": "p", "title": "Origin", "positionM": [0.0, 0.0, 0.0] }],
            "parts": [
                {
                    "role": "bracket",
                    "kind": "cad.part",
                    "needsMarks": [{ "id": "joint:missing", "kind": "place" }]
                }
            ],
            "lights": [{ "id": "k", "kind": "directional" }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2026-12-29T12:21:00.000Z[UTC]"
    }))
    .unwrap();
    let err = cgs::kit::run(
        &cgsv_gen,
        &missing_mark_order,
        &world.env_with_parts(&missing_mark_order, &door, &parts),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("joint:missing") || err.to_string().contains("mark"),
        "expected missing mark refusal, got {err}"
    );
}
