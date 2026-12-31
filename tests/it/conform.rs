use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use cgs::door::FileDoor;
use cgs::middle::conform::{GeneratorRun, conform_generator};
use cgs::noun::{Order, OrderId};
use cgs::store::{OrderState, Store as _};
use cgsv::brief::{KIND, schema_for};
use cgsv::generator::VirtualScene;
use cgsv::plan::SCENE_MEDIA_TYPE;
use serde_json::Value;

use crate::common::{World, temp_dir};

#[test]
fn orders_validate_and_run_through_standin_engine() {
    let orders_dir = Path::new("orders");
    let mut files: Vec<_> = std::fs::read_dir(orders_dir)
        .expect("orders/ directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(
        (8..=12).contains(&files.len()),
        "expected 8..=12 orders in orders/, found {}",
        files.len()
    );

    let schema = jsonschema::validator_for(&schema_for(KIND).unwrap()).unwrap();
    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let mut seen_ids: BTreeSet<OrderId> = BTreeSet::new();

    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        let value: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{}: invalid json: {e}", path.display()));
        let ord: Order = serde_json::from_value(value.clone())
            .unwrap_or_else(|e| panic!("{}: invalid Order: {e}", path.display()));
        assert_eq!(ord.kind, KIND, "{}", path.display());
        assert!(
            seen_ids.insert(ord.order),
            "{}: duplicate order id",
            path.display()
        );
        let brief_val = value.get("brief").expect("order brief");
        schema.validate(brief_val).unwrap();

        let world = World::new(&format!("ord-{name}"));
        let env = world.env(&ord, &door);
        let outcome = cgs::kit::run(&VirtualScene::new(), &ord, &env)
            .unwrap_or_else(|e| panic!("{}: kit refused: {e}", path.display()));
        if outcome.state != OrderState::Made {
            panic!(
                "{}: state={:?}, outcome={outcome:#?}, sink={:#?}",
                path.display(),
                outcome.state,
                world.sink
            );
        }
        let created = outcome.creations[0];
        let info = world
            .store
            .info(
                created.creation,
                cgs::store::VersionQuery::Version(created.version),
            )
            .unwrap();
        let roles: Vec<&str> = info.outputs.iter().map(|o| o.role.as_str()).collect();
        assert_eq!(roles, ["scene"], "{}", path.display());
        assert_eq!(info.outputs[0].descriptor.media_type, SCENE_MEDIA_TYPE);
    }
}

#[test]
fn conform_generator_passes_via_standin_engine_cli_and_missing_engine_refuses() {
    let bin = env!("CARGO_BIN_EXE_cgsv");

    let schema_check = Command::new(bin)
        .args(["schema", "--check"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        schema_check.status.success(),
        "cgsv schema --check failed: {}",
        String::from_utf8_lossy(&schema_check.stderr)
    );

    let decl = Command::new(bin).arg("declaration").output().unwrap();
    assert!(decl.status.success());
    let decl_json: Value = serde_json::from_slice(&decl.stdout).unwrap();
    assert_eq!(decl_json["letter"], "v");

    // Declare routes for the three contract part kinds (`cad.part`, `image.picture`, `sound.effect`).
    let work = temp_dir("missing-engine-cli");
    let dummy_part = work.join("dummy-part.py");
    std::fs::write(
        &dummy_part,
        r###"#!/usr/bin/env python3
import json, sys
if sys.argv[1] == "declaration":
    print(json.dumps({
        "contract": 1,
        "letter": "x",
        "version": "0.1.0",
        "kinds": [
            {"kind": k, "brief": {"type": "object"}, "styles": [], "presets": {}, "determinism": "repeatable", "needs": [], "marks": [], "rough": True}
            for k in ["cad.part", "image.picture", "sound.effect"]
        ],
        "checks": []
    }))
    sys.exit(0)
sys.exit(1)
"###,
    )
    .unwrap();
    std::fs::set_permissions(&dummy_part, std::fs::Permissions::from_mode(0o755)).unwrap();

    let routes_path = work.join("routes.json");
    let route_entries: Vec<Value> = ["cad.part", "image.picture", "sound.effect"]
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let st = work.join(format!("part-store-{i}"));
            std::fs::create_dir_all(&st).unwrap();
            serde_json::json!({"kind": k, "program": dummy_part, "store": st})
        })
        .collect();
    std::fs::write(&routes_path, serde_json::to_vec(&route_entries).unwrap()).unwrap();

    // Without CGSV_TOOL_GLTF / CGSV_ENGINE and without sibling cgsv-gltf beside cgsv, `cgsv run` refuses with `unavailable`.
    let isolated_dir = work.join("isolated-bin");
    std::fs::create_dir_all(&isolated_dir).unwrap();
    let isolated_bin = isolated_dir.join("cgsv");
    std::fs::copy(bin, &isolated_bin).unwrap();
    std::fs::set_permissions(&isolated_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let store = work.join("store");
    let run = {
        let mut attempt = 0u32;
        loop {
            match Command::new(&isolated_bin)
                .env_remove("CGSV_TOOL_GLTF")
                .env_remove("CGSV_ENGINE")
                .args([
                    "run",
                    "--order",
                    "orders/01-gallery-plinth.json",
                    "--store",
                    store.to_str().unwrap(),
                    "--door",
                    "tests/it/fixtures/door.json",
                    "--routes",
                    routes_path.to_str().unwrap(),
                ])
                .output()
            {
                Ok(out) => break out,
                Err(e) if e.raw_os_error() == Some(26) && attempt < 16 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => panic!("failed to run isolated cgsv binary: {e}"),
            }
        }
    };
    assert_eq!(run.status.code(), Some(1));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("unavailable")
            && (combined.contains("CGSV_TOOL_GLTF") || combined.contains("gltf")),
        "expected unavailable naming CGSV_TOOL_GLTF / gltf, got:\n{combined}"
    );

    // Conform check directly against `cgsv` (resolving sibling `cgsv-gltf` without CGSV_ENGINE).
    let findings_real = conform_generator(&GeneratorRun {
        program: Path::new(bin),
        orders: Path::new("orders"),
        tools: Some(Path::new("tools")),
        door: Path::new("tests/it/fixtures/door.json"),
        pieces: None,
        clients: None,
        campaigns: None,
        routes: Some(&routes_path),
        cai: None,
    })
    .unwrap();
    assert!(
        findings_real.is_empty(),
        "cgs conform --generator (real cgsv-gltf sibling) findings: {findings_real:#?}"
    );

    // Conform check through a wrapper that supplies a minimal stand-in GLB engine executable.
    let engine_bin = work.join("standin-engine.py");
    std::fs::write(
        &engine_bin,
        r###"#!/usr/bin/env python3
import json, struct, sys, os

def make_glb(bounds_m, objects, ground_rgb, roughness, has_lights):
    bin_buf = bytearray()
    bvs, accs, mats, meshes, nodes = [], [], [], [], []
    hx, hz = bounds_m["x"] * 0.5, bounds_m["z"] * 0.5
    items = [{
        "name": "scene-floor",
        "min": [-hx, -0.01, -hz],
        "max": [hx, 0.0, hz],
        "colour": ground_rgb,
        "roughness": 0.85,
        "alpha": "OPAQUE",
        "emissive": False,
        "role": "floor",
    }]
    for o in objects:
        px, py, pz = o["positionM"]
        sx, sy, sz = o["sizeM"]["x"] * 0.5, o["sizeM"]["y"], o["sizeM"]["z"] * 0.5
        items.append({
            "name": o["id"],
            "min": [px - sx, py, pz - sz],
            "max": [px + sx, py + sy, pz + sz],
            "colour": o["colour"],
            "roughness": o["roughness"],
            "alpha": "BLEND" if o["opacity"] in ("translucent", "transparent") else "OPAQUE",
            "emissive": o["emissive"],
            "role": None,
        })
    for idx, p in enumerate(items):
        x0, y0, z0 = p["min"]
        x1, y1, z1 = p["max"]
        verts = [
            (x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0),
            (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1),
        ]
        tris = [
            (0,2,1),(0,3,2),(4,5,6),(4,6,7),
            (0,1,5),(0,5,4),(3,6,2),(3,7,6),
            (0,4,7),(0,7,3),(1,2,6),(1,6,5),
        ]
        while len(bin_buf) % 4: bin_buf.append(0)
        p_off = len(bin_buf)
        for v in verts: bin_buf.extend(struct.pack("<fff", *v))
        p_len = len(bin_buf) - p_off
        p_bv = len(bvs); bvs.append({"buffer": 0, "byteOffset": p_off, "byteLength": p_len})
        p_acc = len(accs); accs.append({"bufferView": p_bv, "componentType": 5126, "count": len(verts), "type": "VEC3",
            "min": [min(v[i] for v in verts) for i in range(3)], "max": [max(v[i] for v in verts) for i in range(3)]})
        while len(bin_buf) % 4: bin_buf.append(0)
        i_off = len(bin_buf)
        for t in tris: bin_buf.extend(struct.pack("<HHH", *t))
        i_len = len(bin_buf) - i_off
        i_bv = len(bvs); bvs.append({"buffer": 0, "byteOffset": i_off, "byteLength": i_len})
        i_acc = len(accs); accs.append({"bufferView": i_bv, "componentType": 5123, "count": len(tris)*3, "type": "SCALAR"})
        hx_s = p["colour"].lstrip("#")
        rgb = [pow(int(hx_s[k:k+2], 16) / 255.0, 2.2) for k in (0, 2, 4)]
        mat = {"pbrMetallicRoughness": {"baseColorFactor": rgb + [0.4 if p["alpha"] == "BLEND" else 1.0], "roughnessFactor": p["roughness"]}, "alphaMode": p["alpha"]}
        if p["emissive"]:
            mat["emissiveFactor"] = [0.8, 0.8, 0.8]
        mats.append(mat)
        meshes.append({"name": p["name"], "primitives": [{"attributes": {"POSITION": p_acc}, "indices": i_acc, "material": idx}]})
        node = {"name": p["name"], "mesh": idx}
        extras = {}
        if p["role"]: extras["cgsvRole"] = p["role"]
        if p["emissive"]: extras["emissive"] = True
        if extras: node["extras"] = extras
        nodes.append(node)
    while len(bin_buf) % 4: bin_buf.append(0)
    gltf = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}],
            "nodes": nodes, "meshes": meshes, "materials": mats, "accessors": accs, "bufferViews": bvs,
            "buffers": [{"byteLength": len(bin_buf)}]}
    if has_lights:
        gltf["extensionsUsed"] = ["KHR_lights_punctual"]
        gltf["extensions"] = {"KHR_lights_punctual": {"lights": [{"type": "directional", "intensity": 2.0}]}}
    jb = json.dumps(gltf).encode("utf-8")
    while len(jb) % 4: jb += b" "
    total = 12 + 8 + len(jb) + 8 + len(bin_buf)
    return b"glTF" + struct.pack("<II", 2, total) + struct.pack("<II", len(jb), 0x4E4F534A) + jb + struct.pack("<II", len(bin_buf), 0x004E4942) + bytes(bin_buf)

if sys.argv[1] == "facts":
    print(json.dumps({"name": "gltf", "version": "0.1.0", "backend": "python-mesh", "outputFormat": "model/gltf-binary"}))
    sys.exit(0)

plan_path = sys.argv[sys.argv.index("--plan") + 1]
out_dir = sys.argv[sys.argv.index("--out") + 1]
plan = json.load(open(plan_path))
glb_bytes = make_glb(
    plan["boundsM"],
    plan["objects"],
    plan["design"]["look"]["ground"],
    plan["design"]["cad"]["roughness"],
    bool(plan["lights"]),
)
with open(os.path.join(out_dir, "scene.glb"), "wb") as f:
    f.write(glb_bytes)
marks = [{"id": m["id"], "role": m["kind"], "positionM": m["positionM"], "lengthM": m.get("lengthM"), "words": m.get("words")} for m in plan.get("requestedMarks", [])]
with open(os.path.join(out_dir, "result.json"), "w") as f:
    json.dump({"scenePath": "scene.glb", "sceneMediaType": "model/gltf-binary", "marks": marks}, f)
"###,
    )
    .unwrap();
    std::fs::set_permissions(&engine_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let wrapper = work.join("cgsv-with-engine");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexport CGSV_TOOL_GLTF='{}'\nexec '{}' \"$@\"\n",
            engine_bin.display(),
            bin
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();

    let findings = conform_generator(&GeneratorRun {
        program: &wrapper,
        orders: Path::new("orders"),
        tools: Some(Path::new("tools")),
        door: Path::new("tests/it/fixtures/door.json"),
        pieces: None,
        clients: None,
        campaigns: None,
        routes: Some(&routes_path),
        cai: None,
    })
    .unwrap();
    assert!(
        findings.is_empty(),
        "cgs conform --generator findings: {findings:#?}"
    );
}
