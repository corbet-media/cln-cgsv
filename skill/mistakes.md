# Typical mistakes with virtual scenes

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. Floating objects, unseated props, and interpenetrating geometry
- **what goes wrong**: Props, furniture, or actors hover above the ground plane or clip through walls, pedestals, or each other at rest or during motion (`cdsc/guide.md`; after `de-kat-windmill` by Imaginative Prompting, code MIT, https://github.com/Imaginative-Prompting/de-kat-windmill).
- **how to spot it**: Inspect object bases at ground contact (`y = 0` or `supportId` top face) from low side angles and inspect seams between adjacent parts across all animation poses.
- **what to do**: Ground every non-suspended object within `<= 10 mm` (`0.01 m`) of its supporting surface, enforce `clearance` and `moving-clearance`, and verify zero unintended triangle crossings (`v.interpenetration`, `v.grounding`).

## 2. Coplanar z-fighting and fake emissive surfaces
- **what goes wrong**: Decals, brand placards, or floor inlays sit flush (`<= 1 mm`) against host geometry causing flicker, or ordinary walls/props export with non-zero `emissiveFactor` glowing unnaturally (`cdsc/guide.md`; after `de-kat-windmill` by Imaginative Prompting, code MIT, https://github.com/Imaginative-Prompting/de-kat-windmill, and `one-shot` by Imaginative Prompting, MIT, https://github.com/Imaginative-Prompting/one-shot).
- **how to spot it**: Orbit slowly across flat signage/placard surfaces for shimmer and inspect GLB material `emissiveFactor` on non-emitter meshes.
- **what to do**: Offset applied plates by `marking-depth > 0` (`v.marking_depth`), keep `emissiveFactor = [0, 0, 0]` on all non-light/non-display meshes (`v.lights`), and light dark scenes with explicit physical lights and a floored environment instead of a pure black void.

## 3. Glossy plastic glare on matte materials (`roughness` drift)
- **what goes wrong**: Timber, stone, concrete, fabric, or matte polymers export with shiny default `roughnessFactor` (`< 0.4`), blowing out highlights under key lights (`cdsc/guide.md`, `cdsl/guide.md`).
- **how to spot it**: Inspect specular reflections under directional/spot lights and check exported GLB `pbrMetallicRoughness.roughnessFactor` against the `cad` entry (`v.roughness`).
- **what to do**: Set explicit `roughnessFactor` matching `cad.roughness` (and realistic material defaults: `0.8-0.9` wood/stone, `0.55-0.75` matte polymers, `0.35-0.45` brushed metals).

## 4. Clipped VR/AR comfort bounds, observer camera, or missing marks
- **what goes wrong**: Camera spawns inside geometry or clips through walls, viewer-led scenes lock the viewpoint, or `object` / `place` marks are missing or outside `bounds` (`cdsm/guide.md`; after `one-shot` by Imaginative Prompting, MIT, https://github.com/Imaginative-Prompting/one-shot).
- **how to spot it**: Check spawn `place` clearance, camera trajectory against `camera-move` and `bounds`, and inspect `chain.toml` marks (`object`, `place`, `object:<id>`, `place:<id>`).
- **what to do**: Keep every `place` and `object` mark inside `bounds` (`v.marks`, `v.bounds`), verify `camera` clearance from obstacles, and include `viewer-led` comfort bounds for VR/AR/hologram modes.

## 5. Low-contrast HUD/signage and unreadable UV textures
- **what goes wrong**: In-world placards or HUD labels drop below `look.contrast-min`, or mapped textures stretch or show zero-texel holes (`cdsl/guide.md`; after `de-kat-windmill` by Imaginative Prompting, code MIT, https://github.com/Imaginative-Prompting/de-kat-windmill).
- **how to spot it**: Run WCAG contrast checks on the ink against the ground and, where objects carry labels, against their surface (`v.contrast`), and inspect UV gradient scale (`v.uv_density`).
- **what to do**: Keep those pairs at or above `contrast-min`; what cannot be kept together gives way and is told. Colours the scene does not show (muted text, success, danger) are written into its plan and judged by whoever shows them. Supply world-scaled UVs with `tileSizeM` metadata.

## 6. Rough parts inside a finished scene or silent `not_followed` drops
- **what goes wrong**: A finished (`rough: false`) scene embeds a `rough: true` `cad.part`, `image.picture`, or `sound.effect` part, or the generator silently ignores an ordered `cds` field.
- **how to spot it**: Inspect `chain.toml` (`works_used` / `not_followed`) and verify every contracted part's `rough` flag and marks.
- **what to do**: Re-order finished parts before graduating a rough whole to finished (`latest`), and check `notFollowed` in the order record.
