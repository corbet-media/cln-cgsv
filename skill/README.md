---
name: cgsv
description: Assemble 3D virtual scenes (`virtual.scene` for worlds, VR, AR, and holograms) as binary glTF 2.0 (`model/gltf-binary`) through `tools/` (`ToolsPort`).
---

# cgsv: Virtual scenes

1. **Look at `works/` first.** Run `cgsv list --store .` and `cgsv find --store . <words>` to inspect existing scenes and `works/<name>/notes.md`. When derived `cds` entry fields disagree with the person's verbatim `words`, the person's words win.
2. **Code-made (`repeatable`) through `tools/` (`ToolsPort`) and `cgsv-gltf`.** No generative model is called at runtime. `cgsv` uses `tools/default.toml` (`gltf` -> sibling `cgsv-gltf`, overridable with `CGSV_TOOL_GLTF` or per-order `tool`/`tools`); if missing, `cgsv run` refuses with `unavailable`. Identical orders and descriptions produce byte-for-byte identical GLB scenes and `object`/`place` marks.
3. **Asset formats**: Embedded `image.picture` textures and backdrops in `cgsv-gltf` require PNG or JPEG inside the staged work directory; unsupported texture formats or missing assets refuse explicitly.

## Kind & borders

| Kind | Modes | Output | Does not belong here |
|---|---|---|---|
| `virtual.scene` | `world`, `vr`, `ar`, `hologram` | Binary glTF 2.0 (`model/gltf-binary`) with role `scene` | Single fabricated mechanical CAD parts/assemblies (`cgsc`), rendered stills (`cgsi`), videos/explainer films (`cgsm`, `cgsf`), web UI (`cgsw`), audio/music (`cgsa`) or sound effects (`cgsz`) |

## Brief, `cds`, parts, marks, and `rough`

- **Schema**: `schema/virtual.scene.brief.json` (`cgsv schema virtual.scene`).
- **Mandatory fields**: `title`, `summary`, `bounds` (`{x, y, z}` in metres `m`, all `> 0`), `rights` (`holder`, SPDX `license`, `territories`, `audience`), and at least one `place`, `object`, or `cad.part` (unless `rough: true`).
- **Coordinates & marks**: Right-handed glTF metres (`+Y` up); floor at `y = 0`. Every placed `object` sits grounded (`grounded: true`, `y = 0`) or rests within 10 mm on a declared `supportId`. Emitted `object` and `place` marks record `[x_mm, y_mm, z_mm]` integer millimetres. Tag measured dimensions with `scaleTag`.
- **`cds` categories**: `brand`, `face`, `motion`, `cad`, `look`, `tone`. With no `entries`, `cgsv` uses `cgsv-neutral-light` (`#ECE9E2` ground, `#1C1F24` ink, `#0072B2` accent, `roughness = 0.72`). Unfollowed fields appear in `notFollowed`.
- **Lights**: Finished (`rough: false`) scenes declare explicit `lights` (`directional`, `point`, `spot`, `ambient`). Only objects with `emissive: true` may emit light.
- **Contracted parts (`make.parts`)**: `parts[]` orders `cad.part`, `image.picture`, and `sound.effect` through the root before scene assembly. Set `needsMarks` and `markDeps` so part marks drive placement, backdrop joins, and audio cue timing; changing one part revises only downstream parts and leaves unchanged parts intact.
- **Rough wholes**: Set `"rough": true` on the order for a fast blockout whole with `object` and `place` marks in place; rough parts can be swapped to finished parts one at a time.

## Example (`brief` payload)

```json
{
  "title": "Pump gallery showcase",
  "summary": "Walkable gallery room displaying a central floor-mounted plinth.",
  "mode": "world",
  "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
  "places": [
    { "id": "entry", "title": "Visitor spawn", "kind": "viewpoint", "positionM": [0.0, 0.0, 3.0], "facingDeg": 0.0 }
  ],
  "objects": [
    { "id": "plinth", "title": "Central display plinth", "primitive": "box", "sizeM": { "x": 1.2, "y": 0.9, "z": 1.2 }, "positionM": [0.0, 0.0, 0.0], "grounded": true, "accent": true }
  ],
  "lights": [
    { "id": "key", "kind": "directional", "positionM": [3.0, 5.0, 4.0], "targetM": [0.0, 0.5, 0.0], "intensity": 2.0 }
  ],
  "camera": { "positionM": [0.0, 1.6, 3.2], "targetM": [0.0, 0.8, 0.0], "fovDeg": 55.0 },
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```
