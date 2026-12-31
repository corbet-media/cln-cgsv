use std::collections::BTreeSet;

use cgs::kit::Generator as _;
use cgs::noun::Order;
use cgs::store::{OrderState, Store as _};
use cgsv::generator::{USES_TOML, VirtualScene};
use cgsv::glb::GlbModel;
use cgsv::plan::ScenePlan;
use cgsv::style::NEUTRAL_DESCRIPTION;
use serde_json::{Map, Value, json};

use crate::common::{
    StaticDoor, World, bundle_with_entries, empty_bundle, entry_from_toml,
    entry_from_toml_with_refs, make_order, with_real_make,
};

fn sample_scene_brief() -> Value {
    json!({
        "title": "Utilize telemetry plinth",
        "summary": "Room displaying a pedestal to utilize spatial sensors cleanly.",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "places": [
            {
                "id": "entry",
                "title": "Visitor utilization zone",
                "kind": "viewpoint",
                "positionM": [0.0, 0.0, 2.5],
                "facingDeg": 0.0
            }
        ],
        "objects": [
            {
                "id": "plinth",
                "title": "Telemetry plinth",
                "primitive": "box",
                "sizeM": { "x": 1.0, "y": 0.9, "z": 1.0 },
                "positionM": [0.0, 0.0, 0.0],
                "grounded": true,
                "accent": false
            }
        ],
        "actors": [
            {
                "id": "guide",
                "name": "Gallery guide",
                "placeId": "entry",
                "positionM": [0.0, 0.0, 2.5],
                "facingDeg": 0.0,
                "heightM": 1.72
            }
        ],
        "lights": [
            {
                "id": "key",
                "kind": "directional",
                "positionM": [2.0, 4.0, 3.0],
                "targetM": [0.0, 0.5, 0.0],
                "intensity": 2.0
            }
        ],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    })
}

fn compile_with_entries(
    entries: Map<String, Value>,
    extra_order: Option<Value>,
) -> (ScenePlan, cgs::kit::Made, cgs::kit::Outcome) {
    let mut ord_val = json!({
        "contract": 1,
        "order": cgs::noun::OrderId::mint().unwrap(),
        "kind": cgsv::brief::KIND,
        "brief": sample_scene_brief(),
        "requestedAt": "2026-12-29T11:00:00.000Z[UTC]"
    });
    if let Some(extra) = extra_order
        && let Some(ext_map) = extra.as_object()
        && let Some(ord_map) = ord_val.as_object_mut()
    {
        for (k, v) in ext_map {
            ord_map.insert(k.clone(), v.clone());
        }
    }
    let mut ord: Order = serde_json::from_value(ord_val).unwrap();
    ord.entries = entries
        .iter()
        .map(|(cat, e)| (cat.clone(), e["asked"].as_str().unwrap().to_owned()))
        .collect();

    let bundle = bundle_with_entries(entries);
    let door = StaticDoor(bundle.value().clone());
    let world = World::new("cds-fields");
    let env = world.env(&ord, &door);
    let outcome = cgs::kit::run(&VirtualScene::new(), &ord, &env).unwrap();
    let is_made = outcome.state == OrderState::Made;
    let reasons = outcome.reasons.clone();
    let made = with_real_make(&ord, &bundle, move |make| {
        let vs = VirtualScene::new();
        let m = vs.assemble(make).unwrap();
        if !is_made {
            let mut errs = Vec::new();
            for chk in vs.checks() {
                let f = chk.run(&m, make);
                if let cgs::kit::Finding::Faults(fs) = f {
                    errs.push(format!("{}: {:?}", chk.id(), fs));
                }
            }
            panic!("reasons={reasons:?}, check_faults={errs:?}");
        }
        m
    });
    let plan: ScenePlan = serde_json::from_value(made.settings["plan"].clone()).unwrap();
    (plan, made, outcome)
}

fn toml_doc(fields_body: &str) -> String {
    format!("about = \"test entry\"\n\n[fields]\n{fields_body}\n")
}

#[test]
fn neutral_default_used_without_entries() {
    let ord = make_order(sample_scene_brief());
    let bundle = empty_bundle();
    let plan = with_real_make(&ord, &bundle, |make| {
        let style = cgsv::style::ResolvedSceneStyle::resolve(
            make.entries,
            make.person_words,
            make.order.rough,
        );
        let dir = crate::common::temp_dir("neutral-plan");
        let compiled = cgsv::plan::compile(make, &style, &dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        compiled.plan
    });
    assert_eq!(plan.design["description"], NEUTRAL_DESCRIPTION);
    assert_eq!(plan.design["look"]["polarity"], "light");
    assert_eq!(plan.design["look"]["ground"], "#ece9e2");
}

#[test]
fn every_followed_brand_field_changes_plan_and_scene() {
    let base_toml = toml_doc(
        r###"
character = ["architectural", "exact"]
signature = "chamfered bronze fillet"
never = ["neon", "comic"]
accent = "#0072B2"
ground = "#E5E7EB"
ink = "#111827"
palette = ["#0072B2", "#D97706"]
accent-discipline = "single"
polarity = "light"
mark-form = "monogram"
mark-rendering = "geometric"
mark-frame = "square"
mark-variants = ["horizontal", "badge"]
mark-colour-modes = ["mono-dark", "full"]
clear-space = 1.5
min-size-px = 24
display-face = ["Space Grotesk", "sans-serif"]
body-face = ["Inter", "sans-serif"]
mono-face = ["JetBrains Mono", "monospace"]
display-name = "Atelier Alpha"
slogan = "Built for precision"
short-name = "ALPHA"
min-size-mm = 12
"###,
    );

    let cases: [(&str, &str); 22] = [
        ("character", r#"character = ["warm", "tactile"]"#),
        ("signature", r#"signature = "fluted brass collar""#),
        ("never", r#"never = ["glossy plastic"]"#),
        ("accent", r##"accent = "#0F766E""##),
        ("ground", r##"ground = "#F8FAFC""##),
        ("ink", r##"ink = "#0F172A""##),
        ("palette", r##"palette = ["#0F766E", "#9333EA"]"##),
        ("accent-discipline", r#"accent-discipline = "paired""#),
        ("polarity", r#"polarity = "dark""#),
        ("mark-form", r#"mark-form = "emblem""#),
        ("mark-rendering", r#"mark-rendering = "organic""#),
        ("mark-frame", r#"mark-frame = "circle""#),
        ("mark-variants", r#"mark-variants = ["stacked"]"#),
        ("mark-colour-modes", r#"mark-colour-modes = ["mono-light"]"#),
        ("clear-space", "clear-space = 2.0"),
        ("min-size-px", "min-size-px = 36"),
        ("display-face", r#"display-face = ["Fraunces", "serif"]"#),
        (
            "body-face",
            r#"body-face = ["IBM Plex Sans", "sans-serif"]"#,
        ),
        ("mono-face", r#"mono-face = ["Fira Code", "monospace"]"#),
        ("display-name", r#"display-name = "Maison Beta""#),
        ("slogan", r#"slogan = "Spatial clarity first""#),
        ("short-name", r#"short-name = "BETA""#),
    ];

    let mut base_entries = Map::new();
    base_entries.insert(
        "brand".to_owned(),
        entry_from_toml("cdsb", "atelier-a", &base_toml),
    );
    let (base_plan, base_made, base_outcome) = compile_with_entries(base_entries, None);
    let base_glb = GlbModel::parse(&base_made.outputs[0].bytes).unwrap();
    assert_eq!(
        base_glb.root["asset"]["extras"]["brand"]["displayName"],
        "Atelier Alpha"
    );
    // Unfollowed field min-size-mm must be reported via not_followed (cgs kit).
    assert!(
        base_outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "brand" && nf.field == "min-size-mm"),
        "expected brand.min-size-mm in not_followed: {:?}",
        base_outcome.not_followed
    );

    let declared_uses: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["brand"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_uses.len(), cases.len());

    for (field, replacement) in cases {
        let mut modified = String::new();
        for line in base_toml.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        if field == "polarity" {
            modified = modified
                .replace(r##"ground = "#E5E7EB""##, r##"ground = "#0B1120""##)
                .replace(r##"ink = "#111827""##, r##"ink = "#F1F5F9""##)
                .replace(r##"accent = "#0072B2""##, r##"accent = "#38BDF8""##);
        }
        let mut entries = Map::new();
        entries.insert(
            "brand".to_owned(),
            entry_from_toml("cdsb", "atelier-b", &modified),
        );
        let (alt_plan, _, _) = compile_with_entries(entries, None);
        assert_ne!(
            alt_plan.design, base_plan.design,
            "changing brand.{field} did not change design/plan"
        );
    }

    // Isolated brand.polarity test (no ground/ink set) must flip look.polarity and look.ground on its own!
    let mut bp_light = Map::new();
    bp_light.insert(
        "brand".to_owned(),
        entry_from_toml("cdsb", "bp-l", &toml_doc(r#"polarity = "light""#)),
    );
    let (pl_light, _, _) = compile_with_entries(bp_light, None);
    let mut bp_dark = Map::new();
    bp_dark.insert(
        "brand".to_owned(),
        entry_from_toml("cdsb", "bp-d", &toml_doc(r#"polarity = "dark""#)),
    );
    let (pl_dark, _, _) = compile_with_entries(bp_dark, None);
    assert_eq!(pl_light.design["look"]["polarity"], "light");
    assert_eq!(pl_dark.design["look"]["polarity"], "dark");
    assert_ne!(
        pl_light.design["look"]["ground"],
        pl_dark.design["look"]["ground"]
    );
}

#[test]
fn every_followed_face_field_changes_plan_and_bald_reports_not_followed() {
    let base_toml = toml_doc(
        r#"
character = ["composed", "alert"]
signature = "silver wire rims"
never = ["cartoon eyes"]
age = 42
presentation = "feminine"
skin-tone = "mst-4"
skin-undertone = "warm"
face-shape = "oval"
proportions = ["balanced"]
build = "lean"
eye-colour = "hazel"
hairline = "natural"
hair-colour = "chestnut"
hair-texture = "wavy"
hair-style = "shoulder-bob"
eye-shape = ["almond"]
eyebrows = "arched"
nose = ["straight"]
lips = ["medium"]
cheekbones = ["defined"]
jawline = ["tapered"]
chin = ["rounded"]
facial-hair = ["clean-shaven"]
skin-texture = ["fine-grain"]
facial-lines = ["smile-lines"]
distinguishing-marks = ["left-brow-mole"]
cosmetics = "minimal"
expression = "attentive"
eyelids = "open"
mouth-state = "closed"
gaze = "camera"
head-yaw = "frontal"
eyewear = "thin-rim"
headwear = "none"
attire = "navy-collar"
"#,
    );

    let cases: [(&str, &str); 35] = [
        ("character", r#"character = ["animated"]"#),
        ("signature", r#"signature = "scarred left brow""#),
        ("never", r#"never = ["heavy makeup"]"#),
        ("age", "age = 58"),
        ("presentation", r#"presentation = "masculine""#),
        ("skin-tone", r#"skin-tone = "mst-7""#),
        ("skin-undertone", r#"skin-undertone = "cool""#),
        ("face-shape", r#"face-shape = "square""#),
        ("proportions", r#"proportions = ["wide-set"]"#),
        ("build", r#"build = "broad""#),
        ("eye-colour", r#"eye-colour = "grey""#),
        ("hairline", r#"hairline = "receding""#),
        ("hair-colour", r#"hair-colour = "silver""#),
        ("hair-texture", r#"hair-texture = "coily""#),
        ("hair-style", r#"hair-style = "cropped""#),
        ("eye-shape", r#"eye-shape = ["hooded"]"#),
        ("eyebrows", r#"eyebrows = "straight""#),
        ("nose", r#"nose = ["aquiline"]"#),
        ("lips", r#"lips = ["full"]"#),
        ("cheekbones", r#"cheekbones = ["soft"]"#),
        ("jawline", r#"jawline = ["square"]"#),
        ("chin", r#"chin = ["cleft"]"#),
        ("facial-hair", r#"facial-hair = ["short-beard"]"#),
        ("skin-texture", r#"skin-texture = ["freckled"]"#),
        ("facial-lines", r#"facial-lines = ["deep-forehead"]"#),
        (
            "distinguishing-marks",
            r#"distinguishing-marks = ["right-cheek-freckle"]"#,
        ),
        ("cosmetics", r#"cosmetics = "editorial""#),
        ("expression", r#"expression = "calm""#),
        ("eyelids", r#"eyelids = "relaxed""#),
        ("mouth-state", r#"mouth-state = "smiling-closed""#),
        ("gaze", r#"gaze = "left""#),
        ("head-yaw", r#"head-yaw = "three-quarter-left""#),
        ("eyewear", r#"eyewear = "none""#),
        ("headwear", r#"headwear = "cap""#),
        ("attire", r#"attire = "charcoal-knit""#),
    ];

    let mut base_entries = Map::new();
    base_entries.insert(
        "face".to_owned(),
        entry_from_toml("cdsf", "host-a", &base_toml),
    );
    let (base_plan, _, _) = compile_with_entries(base_entries, None);

    let declared_uses: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["face"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_uses.len(), cases.len());

    for (field, replacement) in cases {
        let mut modified = String::new();
        for line in base_toml.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        let mut entries = Map::new();
        entries.insert(
            "face".to_owned(),
            entry_from_toml("cdsf", "host-b", &modified),
        );
        let (alt_plan, _, alt_outcome) = compile_with_entries(entries, None);
        // Tool catalog (`tools/gltf/tool.toml`) marks face.* as less_far; verify every
        // not_followed entry matches declared less_far fields and design.face reflects mutation.
        let tool_cat = cgsv::generator::VirtualScene::new()
            .tools()
            .unwrap()
            .unwrap();
        let less_far = &tool_cat.tools["gltf"].uses.less_far;
        assert!(
            alt_outcome
                .not_followed
                .iter()
                .all(|nf| less_far.contains_key(&format!("{}.{}", nf.category, nf.field))),
            "unexpected not_followed on face.{field}: {:?}",
            alt_outcome.not_followed
        );
        assert_ne!(
            alt_plan.design["face"], base_plan.design["face"],
            "changing face.{field} did not change design.face"
        );
    }

    // Invalid closed-choice face value MUST land in not_followed cleanly
    let bad_gaze_toml = base_toml.replace(r#"gaze = "camera""#, r#"gaze = "diagonal""#);
    let mut bad_gaze_entries = Map::new();
    bad_gaze_entries.insert(
        "face".to_owned(),
        entry_from_toml("cdsf", "bad-gaze", &bad_gaze_toml),
    );
    let (bad_gaze_plan, _, bad_gaze_outcome) = compile_with_entries(bad_gaze_entries, None);
    assert!(bad_gaze_plan.design["face"]["gaze"].is_null());
    assert!(
        bad_gaze_outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "face" && nf.field == "gaze")
    );

    // hairline = "bald" blanks head hair fields in design.face and records "bald" in style.not_followed
    let bald_toml = base_toml.replace(r#"hairline = "natural""#, r#"hairline = "bald""#);
    let mut bald_entries = Map::new();
    bald_entries.insert(
        "face".to_owned(),
        entry_from_toml("cdsf", "bald-host", &bald_toml),
    );
    let (bald_plan, _, bald_outcome) = compile_with_entries(bald_entries.clone(), None);
    assert!(bald_plan.design["face"]["hairColour"].is_null());
    assert!(bald_plan.design["face"]["hairTexture"].is_null());
    assert!(bald_plan.design["face"]["hairStyle"].is_null());

    let bald_bundle = bundle_with_entries(bald_entries);
    let mut bald_ord = make_order(sample_scene_brief());
    bald_ord
        .entries
        .insert("face".to_owned(), "bald-host".to_owned());
    let style_no_tool = with_real_make(&bald_ord, &bald_bundle, |make| {
        cgsv::style::ResolvedSceneStyle::resolve(make.entries, make.person_words, make.order.rough)
    });
    for hidden in ["hair-colour", "hair-texture", "hair-style"] {
        assert!(
            bald_outcome
                .not_followed
                .iter()
                .any(|nf| nf.category == "face" && nf.field == hidden),
            "expected face.{hidden} in outcome.not_followed when hairline=bald: {:?}",
            bald_outcome.not_followed
        );
        assert!(
            style_no_tool
                .not_followed
                .iter()
                .any(|nf| nf.category == "face"
                    && nf.field == hidden
                    && nf.reason.contains("bald")),
            "expected ResolvedSceneStyle to record \"bald\" reason for face.{hidden}: {:?}",
            style_no_tool.not_followed
        );
    }
}

#[test]
fn every_followed_motion_field_changes_plan_and_unfollowed_reported() {
    let base_toml = toml_doc(
        r#"
character = ["measured", "steady"]
signature = "slow orbital drift"
never = ["snap cuts"]
move-duration = [220, 420]
motion-pace = "measured"
time-scale = "real-time"
easing = "ease-out"
stillness = "measured"
weight = "balanced"
path = ["orbital"]
overshoot = "none"
anticipation = "none"
squash-stretch = "none"
stagger = 40
loop = "once"
secondary-motion = ["none"]
interruptibility = "retargeting"
audio-sync = "hard-sync"
camera-move = ["viewer-led", "orbit"]
camera-pace = "slow"
steadiness = "stabilised"
cadence = "even"
reveal = "progressive"
"#,
    );

    let cases: [(&str, &str); 21] = [
        ("character", r#"character = ["brisk"]"#),
        ("signature", r#"signature = "crisp settle""#),
        ("never", r#"never = ["elastic bounce"]"#),
        ("move-duration", "move-duration = [150, 300]"),
        ("motion-pace", r#"motion-pace = "brisk""#),
        ("time-scale", r#"time-scale = "slow-motion""#),
        ("easing", r#"easing = "spring""#),
        ("stillness", r#"stillness = "brief""#),
        ("weight", r#"weight = "heavy""#),
        ("path", r#"path = ["arc"]"#),
        ("overshoot", r#"overshoot = "subtle""#),
        ("anticipation", r#"anticipation = "subtle""#),
        ("squash-stretch", r#"squash-stretch = "subtle""#),
        ("stagger", "stagger = 80"),
        ("loop", r#"loop = "loop""#),
        ("secondary-motion", r#"secondary-motion = ["chained"]"#),
        ("interruptibility", r#"interruptibility = "buffered""#),
        ("audio-sync", r#"audio-sync = "soft-cue""#),
        ("camera-move", r#"camera-move = ["rail"]"#),
        ("camera-pace", r#"camera-pace = "brisk""#),
        ("steadiness", r#"steadiness = "handheld""#),
    ];

    let mut base_entries = Map::new();
    base_entries.insert(
        "motion".to_owned(),
        entry_from_toml("cdsm", "mot-a", &base_toml),
    );
    let (base_plan, _, base_outcome) = compile_with_entries(base_entries, None);
    for uf in ["cadence", "reveal"] {
        assert!(
            base_outcome
                .not_followed
                .iter()
                .any(|nf| nf.category == "motion" && nf.field == uf),
            "expected motion.{uf} in not_followed: {:?}",
            base_outcome.not_followed
        );
    }

    let declared_uses: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["motion"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_uses.len(), cases.len());

    for (field, replacement) in cases {
        let mut modified = String::new();
        for line in base_toml.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        let mut entries = Map::new();
        entries.insert(
            "motion".to_owned(),
            entry_from_toml("cdsm", "mot-b", &modified),
        );
        let (alt_plan, _, _) = compile_with_entries(entries, None);
        assert_ne!(
            alt_plan.design["motion"], base_plan.design["motion"],
            "changing motion.{field} did not change design.motion"
        );
    }
}

#[test]
fn every_followed_cad_field_changes_plan_and_look_ref_and_unfollowed() {
    let ref_look_a = entry_from_toml(
        "cdsl",
        "look-ref-a",
        &toml_doc(
            r###"
polarity = "light"
ground = "#E5E7EB"
surface = "#F3F4F6"
ink = "#111827"
accent = "#2563EB"
"###,
        ),
    );
    let ref_look_b = entry_from_toml(
        "cdsl",
        "look-ref-b",
        &toml_doc(
            r###"
polarity = "dark"
ground = "#0F172A"
surface = "#1E293B"
ink = "#F8FAFC"
accent = "#38BDF8"
"###,
        ),
    );

    let base_toml = toml_doc(
        r###"
character = ["machined", "solid"]
signature = "2 mm chamfer"
never = ["raw sprue"]
silhouette = "rectilinear"
edge-treatment = "chamfer"
edge-size = 2.0
structure = "solid"
seam-treatment = "shadow-gap"
material = "aluminium"
finish = ["anodised"]
roughness = 0.42
colour = "#334155"
opacity = "opaque"
look = "look-ref-a"
assembly = "fastened"
fasteners = ["m4-socket"]
fastener-visibility = "flush"
clearance = 1.0
moving-clearance = 4.0
marking-method = "engraved"
marking-depth = 0.6
wall-thickness = 3.0
process = "cnc-milling"
overhang-max = 45
"###,
    );

    let cases: [(&str, &str); 21] = [
        ("character", r#"character = ["soft-cast"]"#),
        ("signature", r#"signature = "rolled lip""#),
        ("never", r#"never = ["sharp burrs"]"#),
        ("silhouette", r#"silhouette = "cylindrical""#),
        ("edge-treatment", r#"edge-treatment = "fillet""#),
        ("edge-size", "edge-size = 4.0"),
        ("structure", r#"structure = "shelled""#),
        ("seam-treatment", r#"seam-treatment = "flush""#),
        ("material", r#"material = "brass""#),
        ("finish", r#"finish = ["brushed"]"#),
        ("roughness", "roughness = 0.68"),
        ("colour", r##"colour = "#475569""##),
        ("opacity", r#"opacity = "translucent""#),
        ("look", r#"look = "look-ref-b""#),
        ("assembly", r#"assembly = "tool-free""#),
        ("fasteners", r#"fasteners = ["snap-clip"]"#),
        ("fastener-visibility", r#"fastener-visibility = "hidden""#),
        ("clearance", "clearance = 2.5"),
        ("moving-clearance", "moving-clearance = 8.0"),
        ("marking-method", r#"marking-method = "embossed""#),
        ("marking-depth", "marking-depth = 1.2"),
    ];

    let mut refs_a = Map::new();
    refs_a.insert("look/look-ref-a".to_owned(), ref_look_a);
    let mut base_entries = Map::new();
    base_entries.insert(
        "cad".to_owned(),
        entry_from_toml_with_refs("cdsc", "cad-a", &base_toml, refs_a),
    );
    let (base_plan, _, base_outcome) = compile_with_entries(base_entries, None);
    for uf in ["wall-thickness", "process", "overhang-max"] {
        assert!(
            base_outcome
                .not_followed
                .iter()
                .any(|nf| nf.category == "cad" && nf.field == uf),
            "expected cad.{uf} in not_followed: {:?}",
            base_outcome.not_followed
        );
    }

    let declared_uses: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["cad"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_uses.len(), cases.len());

    for (field, replacement) in cases {
        let mut modified = String::new();
        for line in base_toml.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        let mut refs = Map::new();
        if field == "look" {
            refs.insert("look/look-ref-b".to_owned(), ref_look_b.clone());
        } else {
            refs.insert(
                "look/look-ref-a".to_owned(),
                entry_from_toml(
                    "cdsl",
                    "look-ref-a",
                    &toml_doc(
                        r###"
polarity = "light"
ground = "#E5E7EB"
surface = "#F3F4F6"
ink = "#111827"
accent = "#2563EB"
"###,
                    ),
                ),
            );
        }
        let mut entries = Map::new();
        entries.insert(
            "cad".to_owned(),
            entry_from_toml_with_refs("cdsc", "cad-b", &modified, refs),
        );
        let (alt_plan, _, _) = compile_with_entries(entries, None);
        assert_ne!(
            alt_plan.design, base_plan.design,
            "changing cad.{field} did not change design"
        );
        if field == "look" {
            assert_eq!(alt_plan.design["look"]["ground"], "#0F172A");
        }
    }

    // Explicit cad.material = "wood" with omitted roughness uses default_roughness_for_material("wood") == 0.82.
    let mut wood_entries = Map::new();
    wood_entries.insert(
        "cad".to_owned(),
        entry_from_toml("cdsc", "oak", &toml_doc(r#"material = "wood""#)),
    );
    let (wood_plan, _, _) = compile_with_entries(wood_entries, None);
    assert_eq!(wood_plan.design["cad"]["roughness"], 0.82);
}

#[test]
fn every_followed_look_and_tone_field_changes_plan_and_person_words_win() {
    let brand_ref_a = entry_from_toml(
        "cdsb",
        "brand-ref-a",
        &toml_doc(r#"display-name = "Ref Alpha""#),
    );
    let brand_ref_b = entry_from_toml(
        "cdsb",
        "brand-ref-b",
        &toml_doc(r#"display-name = "Ref Beta""#),
    );
    let look_base = toml_doc(
        r###"
brand = "brand-ref-a"
character = ["crisp", "daylight"]
signature = "slate floor"
never = ["neon haze"]
polarity = "light"
ground = "#E2E8F0"
surface = "#F8FAFC"
surface-alt = "#CBD5E1"
ink = "#0F172A"
ink-muted = "#334155"
accent = "#0072B2"
accent-ink = "#FFFFFF"
border = "#94A3B8"
palette = ["#0072B2", "#007A5A", "#9A6700"]
info = "#0072B2"
success = "#007A5A"
warning = "#9A6700"
danger = "#991B1B"
contrast-min = 4.5
display-face = ["Space Grotesk", "sans-serif"]
body-face = ["Inter", "sans-serif"]
mono-face = ["JetBrains Mono", "monospace"]
type-base = 16
type-ratio = 1.25
type-steps = [16, 20, 25, 32]
weight-display = 700
weight-body = 400
line-height = 1.5
line-height-display = 1.15
tracking-display = -0.02
radius = 8
border-width = 1
border-style = "solid"
pattern = "grid"
elevation = "soft-shadow"
shadow = "0 4px 16px rgba(15,23,42,0.12)"
space-base = 8
space-steps = [1, 2, 4, 8]
"###,
    );

    let look_cases: [(&str, &str); 38] = [
        ("brand", r#"brand = "brand-ref-b""#),
        ("character", r#"character = ["gallery"]"#),
        ("signature", r#"signature = "warm limestone""#),
        ("never", r#"never = ["drop glow"]"#),
        ("polarity", r#"polarity = "dark""#),
        ("ground", r##"ground = "#F1F5F9""##),
        ("surface", r##"surface = "#FFFFFF""##),
        ("surface-alt", r##"surface-alt = "#E2E8F0""##),
        ("ink", r##"ink = "#1E293B""##),
        ("ink-muted", r##"ink-muted = "#475569""##),
        ("accent", r##"accent = "#0369A1""##),
        ("accent-ink", r##"accent-ink = "#F8FAFC""##),
        ("border", r##"border = "#64748B""##),
        ("palette", r##"palette = ["#0F766E", "#7C3AED"]"##),
        ("info", r##"info = "#0369A1""##),
        ("success", r##"success = "#0D9488""##),
        ("warning", r##"warning = "#C2410C""##),
        ("danger", r##"danger = "#7F1D1D""##),
        ("contrast-min", "contrast-min = 3.0"),
        ("display-face", r#"display-face = ["Fraunces", "serif"]"#),
        ("body-face", r#"body-face = ["Public Sans", "sans-serif"]"#),
        ("mono-face", r#"mono-face = ["Fira Code", "monospace"]"#),
        ("type-base", "type-base = 18"),
        ("type-ratio", "type-ratio = 1.333"),
        ("type-steps", "type-steps = [16, 22, 30]"),
        ("weight-display", "weight-display = 600"),
        ("weight-body", "weight-body = 500"),
        ("line-height", "line-height = 1.6"),
        ("line-height-display", "line-height-display = 1.2"),
        ("tracking-display", "tracking-display = 0.01"),
        ("radius", "radius = 12"),
        ("border-width", "border-width = 2"),
        ("border-style", r#"border-style = "dashed""#),
        ("pattern", r#"pattern = "dots""#),
        ("elevation", r#"elevation = "flat""#),
        ("shadow", r#"shadow = "0 2px 8px rgba(0,0,0,0.08)""#),
        ("space-base", "space-base = 10"),
        ("space-steps", "space-steps = [1, 3, 6]"),
    ];

    let mut refs_a = Map::new();
    refs_a.insert("brand/brand-ref-a".to_owned(), brand_ref_a);
    let mut look_entries = Map::new();
    look_entries.insert(
        "look".to_owned(),
        entry_from_toml_with_refs("cdsl", "look-a", &look_base, refs_a),
    );
    let (look_base_plan, _, _) = compile_with_entries(look_entries, None);

    let declared_look: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["look"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_look.len(), look_cases.len());

    for (field, replacement) in look_cases {
        let mut modified = String::new();
        for line in look_base.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        // Keep dark polarity valid under contrast & luminance checks when switching polarity
        if field == "polarity" {
            modified = modified
                .replace(r##"ground = "#E2E8F0""##, r##"ground = "#0B1120""##)
                .replace(r##"surface = "#F8FAFC""##, r##"surface = "#1E293B""##)
                .replace(r##"ink = "#0F172A""##, r##"ink = "#F8FAFC""##)
                .replace(r##"ink-muted = "#334155""##, r##"ink-muted = "#CBD5E1""##)
                .replace(r##"accent = "#0072B2""##, r##"accent = "#38BDF8""##)
                .replace(r##"accent-ink = "#FFFFFF""##, r##"accent-ink = "#0B1120""##);
        }
        let mut refs = Map::new();
        if field == "brand" {
            refs.insert("brand/brand-ref-b".to_owned(), brand_ref_b.clone());
        } else {
            refs.insert(
                "brand/brand-ref-a".to_owned(),
                entry_from_toml(
                    "cdsb",
                    "brand-ref-a",
                    &toml_doc(r#"display-name = "Ref Alpha""#),
                ),
            );
        }
        let mut entries = Map::new();
        entries.insert(
            "look".to_owned(),
            entry_from_toml_with_refs("cdsl", "look-b", &modified, refs),
        );
        let (alt_plan, _, _) = compile_with_entries(entries, None);
        assert_ne!(
            alt_plan.design, look_base_plan.design,
            "changing look.{field} did not change design"
        );
        if field == "brand" {
            assert_eq!(alt_plan.design["brand"]["displayName"], "Ref Beta");
        }
    }

    // Isolated look.polarity test (without pinning colours) + brand colour inheritance when look sets polarity = "dark".
    let mut lp_entries = Map::new();
    lp_entries.insert(
        "brand".to_owned(),
        entry_from_toml(
            "cdsb",
            "dark-brand",
            &toml_doc(
                r###"
polarity = "dark"
ground = "#09090B"
ink = "#FAFAFA"
accent = "#38BDF8"
"###,
            ),
        ),
    );
    lp_entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "dark-look-surface",
            &toml_doc(
                r###"
polarity = "dark"
surface = "#1E293B"
"###,
            ),
        ),
    );
    let (lp_plan, _, _) = compile_with_entries(lp_entries, None);
    assert_eq!(lp_plan.design["look"]["polarity"], "dark");
    assert_eq!(lp_plan.design["look"]["ground"], "#09090B");
    assert_eq!(lp_plan.design["look"]["ink"], "#FAFAFA");
    assert_eq!(lp_plan.design["look"]["accent"], "#38BDF8");
    assert_eq!(lp_plan.design["look"]["surface"], "#1E293B");

    // Isolated look.polarity test (without pinning ground/ink) flips look.polarity and look.ground on its own.
    let mut lp_only_l = Map::new();
    lp_only_l.insert(
        "look".to_owned(),
        entry_from_toml("cdsl", "lp-only-l", &toml_doc(r#"polarity = "light""#)),
    );
    let (lp_res_l, _, _) = compile_with_entries(lp_only_l, None);
    let mut lp_only_d = Map::new();
    lp_only_d.insert(
        "look".to_owned(),
        entry_from_toml("cdsl", "lp-only-d", &toml_doc(r#"polarity = "dark""#)),
    );
    let (lp_res_d, _, _) = compile_with_entries(lp_only_d, None);
    assert_eq!(lp_res_l.design["look"]["polarity"], "light");
    assert_eq!(lp_res_d.design["look"]["polarity"], "dark");
    assert_ne!(
        lp_res_l.design["look"]["ground"],
        lp_res_d.design["look"]["ground"]
    );

    // `look` referencing `brand` (`dark-brand`) without setting polarity/ground/ink inherits
    // dark polarity, ground, and ink even when `cad.look` had pinned light defaults!
    let mut cad_refs = Map::new();
    cad_refs.insert(
        "look/light-cad-look".to_owned(),
        entry_from_toml(
            "cdsl",
            "light-cad-look",
            &toml_doc(
                r###"
polarity = "light"
ground = "#E5E7EB"
ink = "#111827"
"###,
            ),
        ),
    );
    let mut look_refs = Map::new();
    look_refs.insert(
        "brand/dark-brand".to_owned(),
        entry_from_toml(
            "cdsb",
            "dark-brand",
            &toml_doc(
                r###"
polarity = "dark"
ground = "#09090B"
ink = "#FAFAFA"
accent = "#38BDF8"
"###,
            ),
        ),
    );
    let mut inherit_entries = Map::new();
    inherit_entries.insert(
        "cad".to_owned(),
        crate::common::entry_from_toml_with_refs(
            "cdsc",
            "cad-light-ref",
            &toml_doc(r#"look = "light-cad-look""#),
            cad_refs,
        ),
    );
    inherit_entries.insert(
        "look".to_owned(),
        crate::common::entry_from_toml_with_refs(
            "cdsl",
            "look-inherit-brand",
            &toml_doc(
                r###"
brand = "dark-brand"
surface = "#1E293B"
accent-ink = "#09090B"
"###,
            ),
            look_refs,
        ),
    );
    let (inh_plan, _, _) = compile_with_entries(inherit_entries, None);
    assert_eq!(inh_plan.design["look"]["polarity"], "dark");
    assert_eq!(inh_plan.design["look"]["ground"], "#09090B");
    assert_eq!(inh_plan.design["look"]["ink"], "#FAFAFA");
    assert_eq!(inh_plan.design["look"]["surface"], "#1E293B");

    // `ResolvedField { value: Some(...), example: Some(...) }` -> example wins over value!
    let mut ex_override_entries = Map::new();
    let mut cad_entry_val = entry_from_toml(
        "cdsc",
        "ex-cad",
        &toml_doc(
            r###"
material = "brass"
"###,
        ),
    );
    cad_entry_val["fields"].as_array_mut().unwrap()[0]["example"] = json!({
        "id": "brushed-sample",
        "level": "ex-cad",
        "note": "override brass"
    });
    let mut tone_entry_val = entry_from_toml(
        "cdst",
        "ex-tone",
        &toml_doc(
            r#"
formality = "formal"
"#,
        ),
    );
    tone_entry_val["fields"].as_array_mut().unwrap()[0]["example"] = json!({
        "id": "spoken-sample",
        "level": "ex-tone",
        "note": "override formality"
    });
    ex_override_entries.insert("cad".to_owned(), cad_entry_val);
    ex_override_entries.insert("tone".to_owned(), tone_entry_val);
    let (ex_plan, ex_made, ex_outcome) = compile_with_entries(ex_override_entries, None);
    assert_eq!(ex_plan.design["cad"]["material"], "wood");
    assert!(
        ex_plan.design["tone"]["formality"]["Example"]["id"] == "spoken-sample",
        "cgs-tone follows Example over field: {:?}",
        ex_plan.design["tone"]
    );
    assert!(
        ex_outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "cad" && nf.field == "material")
    );
    assert!(
        ex_made
            .used_fields
            .get("tone")
            .is_some_and(|fs| fs.iter().any(|f| f == "formality")),
        "expected tone.formality recorded as used via example: {:?}",
        ex_made.used_fields
    );

    // Tone followed fields (11) + unfollowed (`speaker`, `contractions`).
    let tone_base = toml_doc(
        r#"
character = ["clear", "direct"]
signature = "short labels"
never = ["hype"]
formality = "neutral"
warmth = "neutral"
directness = "direct"
written-for = "ui"
vocabulary = "technical"
language-tag = "en-GB"
prefer-words = ["utilize -> use"]
heading-case = "sentence"
speaker = "first-plural"
contractions = "allowed"
"#,
    );
    let tone_cases: [(&str, &str); 11] = [
        ("character", r#"character = ["calm"]"#),
        ("signature", r#"signature = "imperative titles""#),
        ("never", r#"never = ["jargon"]"#),
        ("formality", r#"formality = "formal""#),
        ("warmth", r#"warmth = "warm""#),
        ("directness", r#"directness = "terse""#),
        ("written-for", r#"written-for = "prose""#),
        ("vocabulary", r#"vocabulary = "everyday""#),
        ("language-tag", r#"language-tag = "de-CH""#),
        ("prefer-words", r#"prefer-words = ["utilize -> run"]"#),
        ("heading-case", r#"heading-case = "upper""#),
    ];

    let mut base_tone_entries = Map::new();
    base_tone_entries.insert(
        "tone".to_owned(),
        entry_from_toml("cdst", "tone-a", &tone_base),
    );
    let (base_tone_plan, base_tone_made, base_tone_outcome) =
        compile_with_entries(base_tone_entries, None);
    assert_eq!(base_tone_plan.title, "Use telemetry plinth");
    assert_eq!(base_tone_made.language.as_deref(), Some("en-GB"));
    assert!(base_tone_made.alt.contains_key("en-GB"));
    for uf in ["speaker", "contractions"] {
        assert!(
            base_tone_outcome
                .not_followed
                .iter()
                .any(|nf| nf.category == "tone" && nf.field == uf),
            "expected tone.{uf} in not_followed: {:?}",
            base_tone_outcome.not_followed
        );
    }

    // Order language overriding tone.language-tag must report language-tag in not_followed,
    // and malformed partial prefer-words must not partially apply!
    let mut partial_tone_entries = Map::new();
    partial_tone_entries.insert(
        "tone".to_owned(),
        entry_from_toml(
            "cdst",
            "tone-bad",
            &toml_doc(
                r#"
language-tag = "en-GB"
prefer-words = ["utilize -> use", "broken"]
"#,
            ),
        ),
    );
    let (partial_plan, partial_made, partial_outcome) =
        compile_with_entries(partial_tone_entries, Some(json!({ "language": "de-CH" })));
    assert_eq!(partial_made.language.as_deref(), Some("de-CH"));
    assert_eq!(partial_plan.title, "Utilize telemetry plinth");
    assert!(
        partial_outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "prefer-words")
    );
    assert!(
        partial_outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "language-tag")
    );

    let declared_tone: BTreeSet<String> =
        USES_TOML.parse::<toml::Table>().unwrap()["category"]["tone"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    assert_eq!(declared_tone.len(), tone_cases.len());

    for (field, replacement) in tone_cases {
        let mut modified = String::new();
        for line in tone_base.lines() {
            if line.starts_with(&format!("{field} =")) {
                modified.push_str(replacement);
            } else {
                modified.push_str(line);
            }
            modified.push('\n');
        }
        let mut entries = Map::new();
        entries.insert(
            "tone".to_owned(),
            entry_from_toml("cdst", "tone-b", &modified),
        );
        let (alt_plan, alt_made, _) = compile_with_entries(entries, None);
        assert!(
            alt_plan.design["tone"] != base_tone_plan.design["tone"]
                || alt_plan.title != base_tone_plan.title
                || alt_made.language != base_tone_made.language,
            "changing tone.{field} had no effect on tone guidance, title, or language"
        );
    }

    // Person's verbatim words must win over derived cds fields!
    let mut win_entries = Map::new();
    win_entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "light-default",
            &toml_doc(
                r###"
polarity = "light"
ground = "#E2E8F0"
surface = "#F8FAFC"
ink = "#0F172A"
accent = "#0072B2"
"###,
            ),
        ),
    );
    win_entries.insert(
        "cad".to_owned(),
        entry_from_toml(
            "cdsc",
            "glossy-steel",
            &toml_doc(
                r###"
roughness = 0.25
colour = "#334155"
"###,
            ),
        ),
    );
    win_entries.insert(
        "motion".to_owned(),
        entry_from_toml("cdsm", "single-pass", &toml_doc(r#"loop = "once""#)),
    );

    let (win_plan, _, _) = compile_with_entries(
        win_entries,
        Some(json!({
            "words": "dark background, never matte, roughness 0.85, paint main object #475569, loop continuously"
        })),
    );
    assert_eq!(win_plan.design["look"]["polarity"], "dark");
    assert_eq!(win_plan.design["look"]["accent"], "#0072B2");
    assert_eq!(win_plan.design["cad"]["roughness"], 0.85);
    assert_eq!(win_plan.design["cad"]["colour"], "#475569");
    assert_eq!(win_plan.design["motion"]["loop"], "loop");
    let overrides = win_plan.design["wordsOverrides"].as_array().unwrap();
    assert!(
        overrides.len() >= 4,
        "expected wordsOverrides >= 4, got {overrides:?}"
    );

    // format_heading sentence case lowercases non-initial ordinary caps and TitleAp capitalizes last word.
    assert_eq!(
        cgsv::plan::format_heading(
            "Exhibition Hall Plinth VR",
            &Some(cgsv::style::ToneSetting::Value(
                cgsv::style::HeadingCase::Sentence
            )),
        ),
        "Exhibition hall plinth VR"
    );
    assert_eq!(
        cgsv::plan::format_heading(
            "gallery hall to",
            &Some(cgsv::style::ToneSetting::Value(
                cgsv::style::HeadingCase::TitleAp
            )),
        ),
        "Gallery Hall To"
    );

    // SceneBrief::from_map uses cgs::noun::is_language for brief.alt language keys.
    for bad_tag in ["1", "en-123456789"] {
        let mut brief_val = sample_scene_brief();
        brief_val["alt"] = json!({ bad_tag: "plinth" });
        let map = brief_val.as_object().unwrap();
        let err = cgsv::brief::SceneBrief::from_map(map, false).unwrap_err();
        assert_eq!(err.code, cgs::Code::Invalid, "bad tag {bad_tag}: {err:?}");
    }

    // End-to-end: prefer-words = ["github -> GitHub"] combined with heading-case = "sentence"
    // must keep canonical "GitHub" casing and pass both v.prefer_words and v.heading_case!
    let mut gh_entries = Map::new();
    gh_entries.insert(
        "tone".to_owned(),
        entry_from_toml(
            "cdst",
            "gh-tone",
            &toml_doc(
                r#"
prefer-words = ["github -> GitHub"]
heading-case = "sentence"
"#,
            ),
        ),
    );
    let gh_bundle = bundle_with_entries(gh_entries);
    let gh_door = StaticDoor(gh_bundle.value().clone());
    let mut gh_brief = sample_scene_brief();
    gh_brief["title"] = json!("Inspect github plinth");
    let mut gh_ord = make_order(gh_brief);
    gh_ord
        .entries
        .insert("tone".to_owned(), "gh-tone".to_owned());
    let gh_world = World::new("github-sentence");
    let gh_out = cgs::kit::run(
        &VirtualScene::new(),
        &gh_ord,
        &gh_world.env(&gh_ord, &gh_door),
    )
    .unwrap();
    assert_eq!(gh_out.state, OrderState::Made, "{gh_out:#?}");
    let gh_rec = gh_world
        .store
        .recipe(gh_out.creations[0].creation, gh_out.creations[0].version)
        .unwrap();
    assert_eq!(
        gh_rec.rounds.last().unwrap().made.settings["plan"]["title"],
        "Inspect GitHub plinth"
    );
}
