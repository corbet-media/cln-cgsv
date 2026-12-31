use std::path::PathBuf;
use std::process::Command;

use cgs::descriptions::load_checks_for;
use cgs::door::{Bundle, CommandDoor};
use cgs::kit::{Env, Generator as _};
use cgs::noun::{Order, OrderId};
use cgs::sink::MemorySink;
use cgs::store::{FsStore, OrderState};
use cgsv::brief::{CONTRACT_PART_KINDS, KIND};
use cgsv::generator::VirtualScene;
use serde_json::json;

use crate::common::{default_parts, stand_in_tools, temp_dir};

#[test]
fn real_cds_door_for_virtual_scene() {
    let Some(door_bin) = std::env::var_os("CDS_DOOR_BIN") else {
        eprintln!("skipping real_cds_door_for_virtual_scene: CDS_DOOR_BIN is not set");
        return;
    };
    let Some(pieces_dir) = std::env::var_os("CDS_PIECES_DIR") else {
        eprintln!("skipping real_cds_door_for_virtual_scene: CDS_PIECES_DIR is not set");
        return;
    };
    let door_path = PathBuf::from(door_bin);
    let pieces_path = PathBuf::from(pieces_dir);
    if !door_path.is_file() || !pieces_path.is_dir() {
        eprintln!(
            "skipping real_cds_door_for_virtual_scene: {} or {} missing",
            door_path.display(),
            pieces_path.display()
        );
        return;
    }

    let out = Command::new(&door_path)
        .args(["door", "--kind", KIND, "--pieces"])
        .arg(&pieces_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cds door --kind {KIND} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bundle = Bundle::from_json(&out.stdout)
        .unwrap_or_else(|e| panic!("cds door --kind {KIND} invalid JSON bundle: {e}"));
    for cat in ["cdsb", "cdsf", "cdsm", "cdsc", "cdsl", "cdst"] {
        assert!(
            bundle.value()["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["piece"] == cat),
            "expected piece {cat} in bundle: {}",
            bundle.value()
        );
    }

    let tmp = temp_dir("cgsv-real-cds");
    let store = FsStore::new(tmp.join("store"));
    let sink = MemorySink::default();
    let door = CommandDoor::new(&door_path).with_pieces(&pieces_path);
    let parts = default_parts(&tmp);
    let tools = stand_in_tools();
    let cgsv_gen = VirtualScene::new();

    // Cross-check every CdsqAnswer declared by cgsv against the real cdsq/checks/*.toml files.
    let cdsq_dir = pieces_path.join("cdsq");
    if cdsq_dir.is_dir() {
        let decl = cgsv_gen.declaration();
        for cat in ["brand", "face", "motion", "cad", "look", "tone"] {
            let real_checks = load_checks_for(&cdsq_dir, cat).unwrap();
            for cdecl in &decl.checks {
                for ans in &cdecl.answers {
                    if ans.category != cat {
                        continue;
                    }
                    let found = real_checks.iter().find(|rc| {
                        rc.field == ans.field && rc.measure.as_deref() == ans.measure.as_deref()
                    });
                    assert!(
                        found.is_some(),
                        "cgsv check {} declares CdsqAnswer {ans:?} not found in real cdsq/checks/{cat}.toml",
                        cdecl.id
                    );
                }
            }
        }
    }

    let mut order_val = json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND,
        "brief": {
            "title": "Real door exhibition hall",
            "summary": "Walkable gallery room verified through the real cds door CommandDoor.",
            "mode": "world",
            "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
            "places": [
                {
                    "id": "entry",
                    "title": "Gallery entrance",
                    "kind": "viewpoint",
                    "positionM": [0.0, 0.0, 3.0],
                    "facingDeg": 0.0
                }
            ],
            "objects": [
                {
                    "id": "pedestal",
                    "title": "Showcase pedestal",
                    "primitive": "box",
                    "sizeM": { "x": 1.2, "y": 0.9, "z": 1.2 },
                    "positionM": [0.0, 0.0, 0.0],
                    "grounded": true,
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
            "rights": {
                "holder": "The test",
                "license": "LicenseRef-Test",
                "territories": ["001"],
                "audience": "general"
            }
        },
        "requestedAt": "2026-12-29T13:00:00.000Z[Europe/Zurich]"
    });
    // Forward any default entries if present in the bundle so real entries also exercise cdsq answers.
    if let Some(entries_map) = bundle.value().get("entries").and_then(|v| v.as_object())
        && !entries_map.is_empty()
    {
        let asked_map: serde_json::Map<String, serde_json::Value> = entries_map
            .iter()
            .filter_map(|(k, v)| {
                v.get("asked")
                    .and_then(|a| a.as_str())
                    .map(|s| (k.clone(), json!(s)))
            })
            .collect();
        order_val["entries"] = serde_json::Value::Object(asked_map);
    }
    let order: Order = serde_json::from_value(order_val).unwrap();
    let _ = CONTRACT_PART_KINDS;

    let mut env = Env::new(
        &store,
        &sink,
        &door,
        cgs::cal::convention::agent::Context {
            actor: cgs::cal::convention::envelope::Actor::rule("cgs.v.test"),
            cause: cgs::cal::convention::envelope::Cause::Outside(
                cgs::cal::convention::external::External::new("test", "cds-door", "scene").unwrap(),
            ),
            run: None,
            key: cgs::cal::convention::agent::IdempotencyKey::new("real-cds/virtual-scene")
                .unwrap(),
        },
    );
    env.parts = Some(&parts);
    env.tools = Some(&tools);
    if cdsq_dir.is_dir() {
        env.cdsq = Some(cdsq_dir);
    }

    let outcome = cgs::kit::run(&cgsv_gen, &order, &env).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "reasons={:?}",
        outcome.reasons
    );
    assert!(
        outcome
            .unproven_checks
            .iter()
            .any(|u| u.check == "v.clearance"),
        "expected unmeasured v.clearance to stay unproven: {:?}",
        outcome.unproven_checks
    );
}
