# cgsv: media, virtual

Virtual worlds, VR, AR, and hologram scenes (`virtual.scene`) planned from `cds` descriptions (`brand`, `face`, `motion`, `cad`, `look`, `tone`), optional contracted parts (`cad.part`, `image.picture`, `sound.effect`), and built deterministically behind `cgs::tools::ToolsPort` by the bundled pure-Rust `cgsv-gltf` tool binary (`tools/gltf/`, or custom `CGSV_TOOL_GLTF` / `tool` in the order) on [cgs](https://git.corbet.ch/corbet-media/cln-cgs). Produces binary glTF 2.0 3D scene packages (`role: "scene"`, `model/gltf-binary`) and spatial `object` and `place` marks (`MarkKind::Place`, integer millimetres from metre scene coordinates).

## What `cgsv` makes — and where the border is

- **Makes**: `virtual.scene` (`Determinism::Repeatable`, `rough: true`) — `scene` (`model/gltf-binary`) plus `object` and `place` place marks (`[x_mm, y_mm, z_mm]`), supporting `world`, `vr`, `ar`, and `hologram` spatial modes.
- **Composes from sibling generators**: `cad.part` (`cgsc`), `image.picture` (`cgsi`), and `sound.effect` (`cgsz`) via `cgs` part assembly (`brief.parts`), using part marks (`face`, `hole`, `joint`, image regions, and `hit`/`note`/`seam` time marks) to place objects, map surfaces, and anchor spatial audio cues.
- **Does NOT make**:
  - Standalone engineered CAD parts or multi-part fabrication assemblies with technical drawings (`cgsc`).
  - Linear 2D motion graphics films (`cgsm`), AI/camera live-action film clips (`cgsf`), or longform edited video (`cgsl`).
  - Standalone 2D charts, diagrams, icons, or cards (`cgsg`), standalone illustrations (`cgsi`), standalone sound effects (`cgsz`), or web pages (`cgsw`).

## Commands

| Command | What it does |
|---|---|
| `cgsv declaration` | Print the `cgs` declaration JSON (kind, brief schema, marks, `needs`, `cdsq` check answers) |
| `cgsv schema [--write \| --check \| <kind>]` | Print, write, or verify `schema/virtual.scene.brief.json` |
| `cgsv run --order <file> --store <dir> --door <cds or bundle.json> [--routes <toml>]` | Plan, contract parts, build GLB scene via `ToolsPort` (`tools/`), emit marks, and run code checks |
| `cgsv info \| read \| list \| find \| parts \| note \| offer \| pick \| plan \| send \| approve \| manifest \| reasons \| propose \| conform` | Root `cgs` store and workflow commands |

Exit codes: `0` done, `1` refused, `2` usage, `3` abandoned or stale schema.

## `cds` categories, parts, `words`, and `rough`

| Item | Behaviour |
|---|---|
| `cds` categories (`uses.toml`) | Follows `brand`, `face`, `motion`, `cad`, `look`, and `tone` (`cgsv-neutral-light` fallback). Person verbatim `words` override derived entry fields; unfollowed fields are reported in `notFollowed` |
| Parts (`make.parts`) | Contracts `cad.part`, `image.picture`, and `sound.effect` (with `markDeps` ordering and `entries` pass-through); single-part revisions (`order.part`) keep unchanged parts byte for byte |
| `rough: true` | Requests fast blockout/envelope scene geometry with complete `object` and `place` marks and rough parts without spending; `current` points to rough versions, never `latest` |
| `tone` (`cdst`) | Resolved by root crate `cgs-tone` (`Tone::read`); `src/plan.rs` applies `prefer-words` swaps and `heading-case` formatting to scene titles/labels; `src/checks.rs` evaluates `v.language_tag`, `v.prefer_words`, and `v.heading_case` via `cgs_tone::check` answering `cdsq/checks/tone.toml` |

## Kitchen (`tools/` and `ToolsPort`)

Scene backends are configured via `tools/default.toml` (`default = "gltf"`) and `tools/<tool>/tool.toml` through `Generator::tools()`. Generator logic in `src/` stays tool-agnostic and builds scenes through `make.tool` (`facts`, `build --plan <plan.json> --out <dir>`).

The bundled adapter is `cgsv-gltf` (`tools/gltf/`), built as a second binary of this crate using `gltf-json` in pure safe Rust (nodes, procedural and imported GLB meshes, materials with linear sRGB / PBR roughness / `KHR_materials_transmission` / emissives, `KHR_lights_punctual` emitters, perspective camera and animation tours, relief/label markings, embedded PNG/JPEG textures, and spatial sound cues). Orders may name `tool` or compare `tools` with `candidates`. Only when the configured tool executable (`CGSV_TOOL_GLTF`, sibling `cgsv-gltf`, or `CGSV_ENGINE` fallback) is missing does `cgsv` refuse with `unavailable`.
