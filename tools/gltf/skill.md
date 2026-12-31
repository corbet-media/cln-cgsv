# `tools/gltf/` (`cgsv-gltf`)

Pure safe Rust adapter implementing the `cgsv` `ToolsPort` contract (`facts`, `build --plan <plan.json> --out <dir>`) using `gltf-json`.

## Contract & Determinism

- Never read `SystemTime`, `Instant`, random UUIDs, process IDs, or iterate `HashMap`/`HashSet`. Always iterate `Vec` / `BTreeMap` / `BTreeSet` so buffer layout and JSON keys are byte-for-byte identical across runs and days.
- Never serialize `work_dir` or temporary filesystem paths into `result.json` or GLB JSON/extras.
- All asset paths (`inputPath`, `partAsset`, `textureAsset`, `backdrops[].assetPath`, `sounds[].assetPath`) must resolve cleanly inside `plan`'s parent folder with `O_NOFOLLOW` and zero `..` traversal; missing or unreadable files refuse immediately (never silent fallback).

## glTF 2.0 Traps in `cgsv`

1. **Right-handed coordinates (+Y up, 1 unit = 1 m)**:
   - Grounded objects sit with local base at `y = 0` (`y in [0, size_m.y]`), so placing at `positionM = [x, 0, z]` seats on the floor (`y = [-0.01, 0]`) within `cdsc` 10 mm tolerance.
   - `KHR_lights_punctual` directional/spot emitters and glTF `Camera` nodes point along local **`-Z`** (`[0, 0, -1]`). Compute node quaternions aligning `-Z` to `normalize(target - position)` with `+Y` world up (falling back to `+Z` up when nearly collinear).
2. **Checking invariants (`src/checks.rs`)**:
   - Floor mesh node MUST carry `extras: { "cgsvRole": "floor" }` and name `"scene-floor"` so `v.palette` reads `look.ground`.
   - Object mesh nodes MUST carry exact `name = obj.id` so `v.colour`, `v.roughness`, `v.opacity`, `v.surface`, and `v.accent` match `plan.objects`.
   - Only `emissive: true` objects may set non-zero `emissiveFactor` AND node `extras.emissive = true`; non-emitters MUST omit `emissiveFactor` (`[0,0,0]`).
   - Relief/label plates MUST tag `extras: { "cgsvRole": "marking" }`, attach as child nodes of their host object node at local `[0, mesh_top_y (+ marking_depth_m if "label"), 0]`, and keep thickness >= `markingDepthMm`.
   - Every `accessor` for `POSITION` MUST set exact `min` and `max` bounds (4-byte aligned in BIN chunk; JSON padded with spaces `0x20`, BIN padded with `0x00` to 4-byte multiples).
   - `TEXCOORD_0` uses world-meter scaling `1.0 / tile_size_m` so `v.uv_density` passes area-weighted median check within +/-10%.
