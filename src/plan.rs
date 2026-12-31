//! Compiles a `virtual.scene` brief + resolved `cds` descriptions + inputs + contracted parts
//! (`cad.part`, `image.picture`, `sound.effect`) into a deterministic [`ScenePlan`].

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use cgs::kit::{InputBlob, Make, PartsCall};
use cgs::noun::{Mark, MarkKind, MarkPosition, is_work_path};
use cgs::parts::{PartOrder, PartWork};
use cgs::{Refusal, Result};
use cgs_tone::{HeadingCase, ToneSetting, WordSwap};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brief::{
    CameraSpec, DimensionsM, KIND, LightSpec, MarkRole, ObjectPrimitive, OpacityMode, PlaceKind,
    ScaleTag, SceneBrief, SceneMode, ScenePartSpec,
};
use crate::style::ResolvedSceneStyle;

pub const SCENE_MEDIA_TYPE: &str = "model/gltf-binary";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolMark {
    pub id: String,
    pub role: MarkRole,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Output descriptor written by a virtual-scene tool backend into `<out>/result.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    pub scene_path: String,
    pub scene_media_type: String,
    #[serde(default)]
    pub marks: Vec<ToolMark>,
}

/// Exclusive mode-`0700` temporary work directory removed automatically on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir();
        let pid = std::process::id();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for _ in 0..128 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("cgsv-{label}-{pid}-{stamp:x}-{id}"));
            let mut builder = std::fs::DirBuilder::new();
            builder.mode(0o700);
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
            }
        }
        Err(Refusal::unavailable(
            "could not allocate exclusive temporary work directory",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanInput {
    pub role: String,
    pub media_type: String,
    pub path: String,
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixels: Option<[u32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedPart {
    pub role: String,
    pub kind: String,
    pub work: String,
    pub version: u32,
    pub rough: bool,
    pub media_type: String,
    pub asset_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixels: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPlace {
    pub id: String,
    pub title: String,
    pub kind: PlaceKind,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent_m: Option<DimensionsM>,
    pub facing_deg: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedObject {
    pub id: String,
    pub title: String,
    pub primitive: ObjectPrimitive,
    pub size_m: DimensionsM,
    pub position_m: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub grounded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_id: Option<String>,
    pub colour: String,
    pub roughness: f64,
    pub opacity: OpacityMode,
    pub emissive: bool,
    pub accent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_join_offset_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marking_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedActor {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    pub position_m: [f64; 3],
    pub facing_deg: f64,
    pub height_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedSoundCue {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    pub position_m: [f64; 3],
    pub at_ms: i64,
    pub r#loop: bool,
    pub gain: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedBackdrop {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    pub tile_size_m: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub region_marks: Vec<Mark>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestedMark {
    pub id: String,
    pub kind: MarkRole,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenePlan {
    pub contract: u16,
    pub kind: String,
    pub rough: bool,
    pub mode: SceneMode,
    pub title: String,
    pub summary: String,
    pub units: String,
    pub bounds_m: DimensionsM,
    pub scale_tag: Option<ScaleTag>,
    pub places: Vec<ResolvedPlace>,
    pub objects: Vec<ResolvedObject>,
    pub actors: Vec<ResolvedActor>,
    pub lights: Vec<LightSpec>,
    pub camera: Option<CameraSpec>,
    pub sounds: Vec<ResolvedSoundCue>,
    pub backdrops: Vec<ResolvedBackdrop>,
    pub parts: Vec<AttachedPart>,
    pub inputs: Vec<PlanInput>,
    pub design: Value,
    pub words: Vec<String>,
    pub requested_marks: Vec<RequestedMark>,
}

pub struct CompiledPlan {
    pub plan: ScenePlan,
    pub alt: Option<BTreeMap<String, String>>,
    pub people: Vec<String>,
}

/// Stages inputs, orders contracted parts (`cad.part`, `image.picture`, `sound.effect`), and
/// builds a deterministic [`ScenePlan`].
pub fn compile(
    make: &Make<'_>,
    style: &ResolvedSceneStyle,
    work_dir: &Path,
) -> Result<CompiledPlan> {
    let brief = SceneBrief::from_map(&make.order.brief, make.order.rough)?;
    let inputs = stage_inputs(make.inputs, work_dir)?;

    // Ensure every inputRole referenced by objects/sounds/backdrops exists in order.inputs.
    validate_input_roles(&brief, &inputs)?;

    let contracted = collect_parts(
        &brief.parts,
        make.parts,
        make.order.rough,
        &make.order.entries,
        work_dir,
    )?;

    let mut words: Vec<String> = make.person_words.iter().map(|n| n.text.clone()).collect();
    if let Some(n) = &brief.notes {
        words.push(n.clone());
    }

    let format_title = |raw: &str| -> String {
        if matches!(
            style.tone.heading_case.as_ref().and_then(|s| s.as_value()),
            Some(HeadingCase::Upper)
        ) {
            let swapped = apply_prefer_words(raw, &style.tone.prefer_words);
            format_heading(&swapped, &style.tone.heading_case)
        } else {
            // Apply heading-case before prefer-words so canonical mixed-case replacements
            // (e.g. `GitHub`, `macOS`) are not overwritten by sentence lowercasing or title-casing.
            let cased = format_heading(raw, &style.tone.heading_case);
            apply_prefer_words(&cased, &style.tone.prefer_words)
        }
    };

    let title = format_title(&brief.title);
    let summary = apply_prefer_words(&brief.summary, &style.tone.prefer_words);

    let mut places: Vec<ResolvedPlace> = brief
        .places
        .iter()
        .map(|p| ResolvedPlace {
            id: p.id.clone(),
            title: format_title(&p.title),
            kind: p.kind.unwrap_or_default(),
            position_m: p.position_m,
            extent_m: p.extent_m,
            facing_deg: p.facing_deg.unwrap_or(0.0),
            words: p.words.clone(),
        })
        .collect();

    if places.is_empty() && make.order.rough {
        places.push(ResolvedPlace {
            id: "stage".to_owned(),
            title: format_title(&brief.title),
            kind: PlaceKind::Stage,
            position_m: [0.0, 0.0, 0.0],
            extent_m: Some(brief.bounds),
            facing_deg: 0.0,
            words: Some("rough default stage".to_owned()),
        });
    }

    let place_pos: BTreeMap<String, [f64; 3]> = places
        .iter()
        .map(|p| (p.id.clone(), p.position_m))
        .collect();

    let default_opacity = match style.cad.opacity.as_str() {
        "translucent" => OpacityMode::Translucent,
        "transparent" => OpacityMode::Transparent,
        _ => OpacityMode::Opaque,
    };

    let mut objects: Vec<ResolvedObject> = Vec::with_capacity(brief.objects.len());
    let mut attached_part_roles = BTreeSet::new();

    for (idx, o) in brief.objects.iter().enumerate() {
        let colour = if let Some(c) = &o.colour {
            c.clone()
        } else if o.accent {
            style.look.accent.clone()
        } else if style.has_explicit_cad_colour || idx == 0 || style.look.palette.is_empty() {
            style.object_body_colour().to_owned()
        } else {
            style.look.palette[(idx - 1) % style.look.palette.len()].clone()
        };

        let input_path = o
            .input_role
            .as_deref()
            .and_then(|r| inputs.iter().find(|i| i.role == r))
            .map(|i| i.path.clone());

        let effective_part_role = o.part_role.clone().or_else(|| {
            contracted
                .iter()
                .find(|cp| {
                    cp.spec.kind == "cad.part"
                        && cp.spec.object_id.as_deref() == Some(o.id.as_str())
                })
                .map(|cp| cp.spec.role.clone())
        });
        let (part_asset, part_join_offset_m) = if let Some(pr) = &effective_part_role {
            attached_part_roles.insert(pr.clone());
            let cp = contracted.iter().find(|c| &c.spec.role == pr);
            (
                cp.map(|c| c.attached.asset_path.clone()),
                cp.and_then(|c| primary_place_mark_offset_m(&c.attached.marks)),
            )
        } else {
            (None, None)
        };

        let effective_tex_role = o.texture_part_role.clone().or_else(|| {
            contracted
                .iter()
                .find(|cp| {
                    cp.spec.kind == "image.picture"
                        && cp.spec.object_id.as_deref() == Some(o.id.as_str())
                })
                .map(|cp| cp.spec.role.clone())
        });
        let texture_asset = effective_tex_role.as_ref().and_then(|tr| {
            attached_part_roles.insert(tr.clone());
            contracted
                .iter()
                .find(|c| &c.spec.role == tr)
                .map(|c| c.attached.asset_path.clone())
        });

        objects.push(ResolvedObject {
            id: o.id.clone(),
            title: format_title(&o.title),
            primitive: o.primitive.unwrap_or_default(),
            size_m: o.size_m,
            position_m: o.position_m,
            rotation_deg: o.rotation_deg.unwrap_or([0.0, 0.0, 0.0]),
            grounded: o.grounded.unwrap_or(o.support_id.is_none()),
            support_id: o.support_id.clone(),
            colour,
            roughness: o.roughness.unwrap_or(style.cad.roughness),
            opacity: o.opacity.unwrap_or(default_opacity),
            emissive: o.emissive,
            accent: o.accent,
            input_path,
            part_role: effective_part_role,
            part_asset,
            part_join_offset_m,
            texture_asset,
            marking_label: o
                .marking_label
                .as_deref()
                .map(|l| apply_prefer_words(l, &style.tone.prefer_words)),
            words: o.words.clone(),
        });
    }

    // Any standalone `cad.part` contracted without matching an explicit brief object gets placed.
    for cp in &contracted {
        if cp.spec.kind == "cad.part" && !attached_part_roles.contains(&cp.spec.role) {
            attached_part_roles.insert(cp.spec.role.clone());
            let base_pos = cp
                .spec
                .position_m
                .or_else(|| {
                    cp.spec
                        .place_id
                        .as_deref()
                        .and_then(|pid| place_pos.get(pid).copied())
                })
                .unwrap_or([0.0, 0.0, 0.0]);
            let join_off = primary_place_mark_offset_m(&cp.attached.marks);
            objects.push(ResolvedObject {
                id: cp.spec.role.clone(),
                title: format_title(&cp.spec.role),
                primitive: ObjectPrimitive::Custom,
                size_m: DimensionsM {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                },
                position_m: base_pos,
                rotation_deg: [0.0, 0.0, 0.0],
                grounded: true,
                support_id: None,
                colour: style.object_body_colour().to_owned(),
                roughness: style.cad.roughness,
                opacity: default_opacity,
                emissive: false,
                accent: false,
                input_path: None,
                part_role: Some(cp.spec.role.clone()),
                part_asset: Some(cp.attached.asset_path.clone()),
                part_join_offset_m: join_off,
                texture_asset: None,
                marking_label: None,
                words: cp.spec.words.clone(),
            });
        }
    }

    if objects.is_empty() && make.order.rough {
        objects.push(ResolvedObject {
            id: "envelope".to_owned(),
            title: format_title(&brief.title),
            primitive: ObjectPrimitive::Box,
            size_m: DimensionsM {
                x: (brief.bounds.x * 0.25).min(1.0),
                y: (brief.bounds.y * 0.35).min(1.0),
                z: (brief.bounds.z * 0.25).min(1.0),
            },
            position_m: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            grounded: true,
            support_id: None,
            colour: style.look.accent.clone(),
            roughness: style.cad.roughness,
            opacity: OpacityMode::Opaque,
            emissive: false,
            accent: true,
            input_path: None,
            part_role: None,
            part_asset: None,
            part_join_offset_m: None,
            texture_asset: None,
            marking_label: None,
            words: Some("rough envelope blockout".to_owned()),
        });
    }

    let object_pos: BTreeMap<String, [f64; 3]> = objects
        .iter()
        .map(|o| (o.id.clone(), o.position_m))
        .collect();

    let actors: Vec<ResolvedActor> = brief
        .actors
        .iter()
        .map(|a| ResolvedActor {
            id: a.id.clone(),
            name: apply_prefer_words(&a.name, &style.tone.prefer_words),
            place_id: a.place_id.clone(),
            position_m: a.position_m,
            facing_deg: a.facing_deg.unwrap_or(0.0),
            height_m: a.height_m.unwrap_or(1.70),
            words: a.words.clone(),
        })
        .collect();

    let lights = brief.lights.clone();

    let mut sounds = Vec::with_capacity(brief.sounds.len());
    for s in &brief.sounds {
        let mut asset_path = s
            .role
            .as_deref()
            .and_then(|r| inputs.iter().find(|i| i.role == r))
            .map(|i| i.path.clone());
        let mut at_ms = s.at_seconds.map(|sec| (sec * 1000.0).round() as i64);
        if let Some(pr) = &s.part_role
            && let Some(cp) = contracted.iter().find(|c| &c.spec.role == pr)
        {
            attached_part_roles.insert(pr.clone());
            asset_path = Some(cp.attached.asset_path.clone());
            if at_ms.is_none() {
                at_ms = primary_time_mark_ms(&cp.attached.marks);
            }
        }
        let pos = s
            .position_m
            .or_else(|| {
                s.object_id
                    .as_deref()
                    .and_then(|id| object_pos.get(id).copied())
            })
            .or_else(|| {
                s.place_id
                    .as_deref()
                    .and_then(|id| place_pos.get(id).copied())
            })
            .unwrap_or([0.0, 0.0, 0.0]);
        sounds.push(ResolvedSoundCue {
            id: s.id.clone(),
            asset_path,
            part_role: s.part_role.clone(),
            position_m: pos,
            at_ms: at_ms.unwrap_or(0),
            r#loop: s.r#loop,
            gain: s.gain.unwrap_or(0.0),
        });
    }
    for cp in &contracted {
        if cp.spec.kind == "sound.effect" && !attached_part_roles.contains(&cp.spec.role) {
            attached_part_roles.insert(cp.spec.role.clone());
            let pos = cp
                .spec
                .position_m
                .or_else(|| {
                    cp.spec
                        .object_id
                        .as_deref()
                        .and_then(|id| object_pos.get(id).copied())
                })
                .or_else(|| {
                    cp.spec
                        .place_id
                        .as_deref()
                        .and_then(|id| place_pos.get(id).copied())
                })
                .unwrap_or([0.0, 0.0, 0.0]);
            let at_ms = cp
                .spec
                .at_seconds
                .map(|sec| (sec * 1000.0).round() as i64)
                .or_else(|| primary_time_mark_ms(&cp.attached.marks))
                .unwrap_or(0);
            sounds.push(ResolvedSoundCue {
                id: cp.spec.role.clone(),
                asset_path: Some(cp.attached.asset_path.clone()),
                part_role: Some(cp.spec.role.clone()),
                position_m: pos,
                at_ms,
                r#loop: false,
                gain: 0.0,
            });
        }
    }

    let mut backdrops = Vec::with_capacity(brief.backdrops.len());
    for b in &brief.backdrops {
        let mut asset_path = b
            .role
            .as_deref()
            .and_then(|r| inputs.iter().find(|i| i.role == r))
            .map(|i| i.path.clone());
        let mut region_marks = Vec::new();
        if let Some(pr) = &b.part_role
            && let Some(cp) = contracted.iter().find(|c| &c.spec.role == pr)
        {
            attached_part_roles.insert(pr.clone());
            asset_path = Some(cp.attached.asset_path.clone());
            region_marks = cp.attached.marks.clone();
        }
        backdrops.push(ResolvedBackdrop {
            id: b.id.clone(),
            asset_path,
            part_role: b.part_role.clone(),
            object_id: b.object_id.clone(),
            place_id: b.place_id.clone(),
            tile_size_m: b.tile_size_m.unwrap_or(1.0),
            region_marks,
        });
    }
    for cp in &contracted {
        if cp.spec.kind == "image.picture" && !attached_part_roles.contains(&cp.spec.role) {
            attached_part_roles.insert(cp.spec.role.clone());
            backdrops.push(ResolvedBackdrop {
                id: cp.spec.role.clone(),
                asset_path: Some(cp.attached.asset_path.clone()),
                part_role: Some(cp.spec.role.clone()),
                object_id: cp.spec.object_id.clone(),
                place_id: cp.spec.place_id.clone(),
                tile_size_m: 1.0,
                region_marks: cp.attached.marks.clone(),
            });
        }
    }

    let requested_marks = collect_requested_marks(&places, &objects);
    let attached_parts: Vec<AttachedPart> = contracted.into_iter().map(|c| c.attached).collect();

    let plan = ScenePlan {
        contract: cgs::CONTRACT,
        kind: KIND.to_owned(),
        rough: make.order.rough,
        mode: brief.mode.unwrap_or_default(),
        title,
        summary,
        units: "m".to_owned(),
        bounds_m: brief.bounds,
        scale_tag: brief.scale_tag,
        places,
        objects,
        actors,
        lights,
        camera: brief.camera,
        sounds,
        backdrops,
        parts: attached_parts,
        inputs,
        design: style.design_json(),
        words,
        requested_marks,
    };

    Ok(CompiledPlan {
        plan,
        alt: brief.alt,
        people: brief.people,
    })
}

fn validate_input_roles(brief: &SceneBrief, inputs: &[PlanInput]) -> Result<()> {
    let roles: BTreeSet<&str> = inputs.iter().map(|i| i.role.as_str()).collect();
    for o in &brief.objects {
        if let Some(role) = &o.input_role
            && !roles.contains(role.as_str())
        {
            return Err(Refusal::invalid(format!(
                "objects[{:?}].inputRole {role:?}: no matching input in order.inputs",
                o.id
            )));
        }
    }
    for s in &brief.sounds {
        if let Some(role) = &s.role
            && !roles.contains(role.as_str())
        {
            return Err(Refusal::invalid(format!(
                "sounds[{:?}].role {role:?}: no matching input in order.inputs",
                s.id
            )));
        }
    }
    for b in &brief.backdrops {
        if let Some(role) = &b.role
            && !roles.contains(role.as_str())
        {
            return Err(Refusal::invalid(format!(
                "backdrops[{:?}].role {role:?}: no matching input in order.inputs",
                b.id
            )));
        }
    }
    Ok(())
}

struct ContractedPart<'a> {
    spec: &'a ScenePartSpec,
    attached: AttachedPart,
}

fn build_part_order(
    spec: &ScenePartSpec,
    parent_rough: bool,
    parent_entries: &BTreeMap<String, String>,
) -> PartOrder {
    let mut po = PartOrder::new(&spec.role, &spec.kind);
    if let Some(style) = &spec.style {
        po = po.with_style(style);
    }
    if let Some(preset) = &spec.preset {
        po = po.with_preset(preset);
    }
    if !spec.brief.is_empty() {
        po = po.with_brief(spec.brief.clone());
    }
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    let allowed_cats: &[&str] = match spec.kind.as_str() {
        "cad.part" => &["brand", "cad", "graphic", "look"],
        "image.picture" => &["brand", "image", "face", "look", "tone"],
        "sound.effect" => &["brand", "sound"],
        _ => &["brand"],
    };
    for (cat, expr) in parent_entries {
        if allowed_cats.contains(&cat.as_str()) && !spec.entries.contains_key(cat) {
            po = po.with_entry(cat, expr);
        }
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    for inp in &spec.inputs {
        po = po.with_input(inp.clone());
    }
    for nm in &spec.needs_marks {
        po = po.with_need_mark(&nm.id, nm.kind);
    }
    for md in &spec.mark_deps {
        po = po.with_mark_dep(md.part.as_deref(), &md.mark);
    }
    if let Some(share) = &spec.share {
        po = po.with_share(share.clone());
    }
    if let Some(model) = &spec.model {
        po = po.with_model(model);
    }
    if let Some(tier) = &spec.tier {
        po = po.with_tier(tier);
    }
    if spec.rough.unwrap_or(parent_rough) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    po
}

fn order_all_parts<'a>(
    specs: &'a [ScenePartSpec],
    parts_call: &PartsCall<'_>,
    parent_rough: bool,
    parent_entries: &BTreeMap<String, String>,
) -> Result<Vec<(&'a ScenePartSpec, PartWork)>> {
    let mut remaining: Vec<&ScenePartSpec> = specs.iter().collect();
    let mut done: BTreeMap<String, PartWork> = BTreeMap::new();
    let mut skipped_optional: BTreeSet<&str> = BTreeSet::new();
    let spec_roles: BTreeSet<&str> = specs.iter().map(|s| s.role.as_str()).collect();

    while !remaining.is_empty() {
        let mut ready = Vec::new();
        let mut later = Vec::new();
        for spec in remaining {
            if let Some(missing) = spec
                .mark_deps
                .iter()
                .find_map(|md| md.part.as_deref().filter(|p| skipped_optional.contains(p)))
            {
                return Err(Refusal::unavailable(format!(
                    "contracted part {:?} depends on skipped optional part {:?}",
                    spec.role, missing
                )));
            }
            let deps_met = spec.mark_deps.iter().all(|md| {
                md.part
                    .as_deref()
                    .is_none_or(|p| !spec_roles.contains(p) || done.contains_key(p))
            });
            if deps_met {
                ready.push(spec);
            } else {
                later.push(spec);
            }
        }
        if ready.is_empty() {
            return Err(Refusal::invalid(
                "parts markDeps form a cycle between contracted parts",
            ));
        }
        let batch: Vec<PartOrder> = ready
            .iter()
            .map(|spec| build_part_order(spec, parent_rough, parent_entries))
            .collect();
        let res = parts_call.order(&batch)?;
        for spec in ready {
            if let Some(pw) = res.works.get(&spec.role) {
                done.insert(spec.role.clone(), pw.clone());
            } else if spec.optional {
                skipped_optional.insert(spec.role.as_str());
            } else {
                return Err(Refusal::unavailable(format!(
                    "contracted part {:?} did not return a work",
                    spec.role
                )));
            }
        }
        remaining = later;
    }

    let mut ordered = Vec::new();
    for spec in specs {
        if let Some(pw) = done.remove(&spec.role) {
            ordered.push((spec, pw));
        }
    }
    Ok(ordered)
}

fn collect_parts<'a>(
    specs: &'a [ScenePartSpec],
    parts_call: Option<&PartsCall<'_>>,
    parent_rough: bool,
    parent_entries: &BTreeMap<String, String>,
    work_dir: &Path,
) -> Result<Vec<ContractedPart<'a>>> {
    if specs.is_empty() {
        return Ok(Vec::new());
    }
    let call = parts_call.ok_or_else(|| {
        Refusal::unavailable("order names parts, but the host gave no route list (--routes)")
    })?;
    let ordered = order_all_parts(specs, call, parent_rough, parent_entries)?;
    let parts_dir = work_dir.join("parts");
    std::fs::create_dir_all(&parts_dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", parts_dir.display())))?;

    let mut out = Vec::with_capacity(ordered.len());
    for (spec, pw) in ordered {
        let default_role = match spec.kind.as_str() {
            "cad.part" => "model",
            "image.picture" => "picture",
            "sound.effect" => "wav",
            _ => "",
        };
        let chosen_role = spec
            .output_role
            .as_deref()
            .or_else(|| {
                pw.info
                    .outputs
                    .iter()
                    .find(|o| o.role == default_role)
                    .map(|o| o.role.as_str())
            })
            .or_else(|| pw.info.outputs.first().map(|o| o.role.as_str()))
            .ok_or_else(|| {
                Refusal::unavailable(format!("part {:?} produced no output", spec.role))
            })?;

        let meta = pw
            .info
            .outputs
            .iter()
            .find(|o| o.role == chosen_role)
            .ok_or_else(|| {
                Refusal::not_found(format!(
                    "part {:?} has no output role {chosen_role:?}",
                    spec.role
                ))
            })?;
        let bytes = pw.read_output(chosen_role)?;
        let ext = ext_for_media_type(&meta.descriptor.media_type);
        let rel = format!("parts/{}.{ext}", spec.role);
        let full = work_dir.join(&rel);
        std::fs::write(&full, &bytes)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", full.display())))?;

        let pixels = if meta.descriptor.media_type.starts_with("image/")
            && meta.descriptor.media_type != "image/svg+xml"
        {
            let (w, h) = cgs_convert::picture_size(&bytes)?;
            Some([w, h])
        } else {
            meta.pixels.map(|p| [p.width, p.height])
        };

        out.push(ContractedPart {
            spec,
            attached: AttachedPart {
                role: spec.role.clone(),
                kind: spec.kind.clone(),
                work: pw.work,
                version: pw.version,
                rough: pw.info.rough,
                media_type: meta.descriptor.media_type.clone(),
                asset_path: rel,
                pixels,
                duration_ms: meta.duration_ms,
                marks: pw.marks,
            },
        });
    }
    Ok(out)
}

fn primary_place_mark_offset_m(marks: &[Mark]) -> Option<[f64; 3]> {
    let m = marks
        .iter()
        .find(|m| m.kind == MarkKind::Place && (m.id == "joint" || m.id.starts_with("joint:")))
        .or_else(|| {
            marks.iter().find(|m| {
                m.kind == MarkKind::Place && (m.id == "hole" || m.id.starts_with("hole:"))
            })
        })
        .or_else(|| {
            marks.iter().find(|m| {
                m.kind == MarkKind::Place && (m.id == "face" || m.id.starts_with("face:"))
            })
        })?;
    if let MarkPosition::Coords(coords) = &m.position
        && coords.len() >= 3
    {
        // Right-handed CAD Z-up (+X right, +Y back, +Z up) -> right-handed glTF Y-up (+X right, +Y up, +Z front = -CAD_Y).
        return Some([
            coords[0] as f64 / 1_000_000.0,
            coords[2] as f64 / 1_000_000.0,
            -(coords[1] as f64) / 1_000_000.0,
        ]);
    }
    None
}

fn primary_time_mark_ms(marks: &[Mark]) -> Option<i64> {
    marks
        .iter()
        .filter(|m| m.kind == MarkKind::Time && m.id != "end")
        .find_map(|m| match m.position {
            MarkPosition::Number(ms) if ms >= 0 => Some(ms),
            _ => None,
        })
}

fn collect_requested_marks(
    places: &[ResolvedPlace],
    objects: &[ResolvedObject],
) -> Vec<RequestedMark> {
    let mut marks = Vec::new();
    let first_place = places
        .first()
        .map(|p| (p.position_m, Some(p.title.clone())))
        .unwrap_or(([0.0, 0.0, 0.0], Some("scene origin".to_owned())));
    marks.push(RequestedMark {
        id: "place".to_owned(),
        kind: MarkRole::Place,
        position_m: first_place.0,
        length_m: None,
        words: first_place.1,
    });

    let first_obj = objects
        .first()
        .map(|o| {
            (
                o.position_m,
                Some(o.size_m.x.max(o.size_m.y).max(o.size_m.z)),
                Some(o.title.clone()),
            )
        })
        .unwrap_or(([0.0, 0.0, 0.0], None, Some("scene hero".to_owned())));
    marks.push(RequestedMark {
        id: "object".to_owned(),
        kind: MarkRole::Object,
        position_m: first_obj.0,
        length_m: first_obj.1,
        words: first_obj.2,
    });

    for p in places {
        marks.push(RequestedMark {
            id: format!("place:{}", p.id),
            kind: MarkRole::Place,
            position_m: p.position_m,
            length_m: p.extent_m.map(|e| e.x.max(e.y).max(e.z)),
            words: Some(p.title.clone()),
        });
    }
    for o in objects {
        marks.push(RequestedMark {
            id: format!("object:{}", o.id),
            kind: MarkRole::Object,
            position_m: o.position_m,
            length_m: Some(o.size_m.x.max(o.size_m.y).max(o.size_m.z)),
            words: Some(o.title.clone()),
        });
    }
    marks
}

fn stage_inputs(
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    work_dir: &Path,
) -> Result<Vec<PlanInput>> {
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    let inputs_dir = work_dir.join("inputs");
    std::fs::create_dir_all(&inputs_dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", inputs_dir.display())))?;
    let mut staged = Vec::new();
    for (role, list) in inputs {
        if !is_work_path(role) || role.contains('/') {
            return Err(Refusal::invalid(format!(
                "input role {role:?}: must be a plain work segment"
            )));
        }
        for (idx, blob) in list.iter().enumerate() {
            let mt = blob.descriptor.media_type.as_str();
            let pixels = if mt.starts_with("image/") && mt != "image/svg+xml" {
                let (w, h) = cgs_convert::picture_size(&blob.bytes)?;
                Some([w, h])
            } else {
                blob.output
                    .as_ref()
                    .and_then(|o| o.pixels.map(|p| [p.width, p.height]))
            };
            let ext = ext_for_media_type(mt);
            let rel = format!("inputs/{role}_{idx}.{ext}");
            let full = work_dir.join(&rel);
            std::fs::write(&full, &blob.bytes)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", full.display())))?;
            staged.push(PlanInput {
                role: role.clone(),
                media_type: mt.to_owned(),
                path: rel,
                digest: blob.descriptor.digest.as_str().to_owned(),
                pixels,
            });
        }
    }
    Ok(staged)
}

fn ext_for_media_type(mt: &str) -> &'static str {
    match mt {
        "model/gltf-binary" => "glb",
        "model/gltf+json" => "gltf",
        "model/step" | "application/step" => "step",
        "model/stl" => "stl",
        "model/3mf" => "3mf",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "audio/wav" => "wav",
        "audio/flac" => "flac",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        _ => "bin",
    }
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => {
            let mut s = first.to_uppercase().to_string();
            s.push_str(chars.as_str());
            s
        }
        None => String::new(),
    }
}

fn match_ci_chars(haystack: &str, needle: &[char]) -> Option<usize> {
    let mut iter = haystack.char_indices();
    let mut end = 0usize;
    for &nc in needle {
        let (i, hc) = iter.next()?;
        if !hc.to_lowercase().eq(nc.to_lowercase()) {
            return None;
        }
        end = i + hc.len_utf8();
    }
    Some(end)
}

/// Applies `cdst.prefer-words` swaps case-insensitively on word boundaries.
pub fn apply_prefer_words(text: &str, setting: &Option<ToneSetting<Vec<WordSwap>>>) -> String {
    let Some(swaps) = setting.as_ref().and_then(|s| s.as_value()) else {
        return text.to_owned();
    };
    let mut out = text.to_owned();
    for swap in swaps {
        if swap.avoid.is_empty() {
            continue;
        }
        let avoid_chars: Vec<char> = swap.avoid.chars().collect();
        let mut rebuilt = String::with_capacity(out.len());
        let mut idx = 0usize;
        while idx < out.len() {
            let slice = &out[idx..];
            let starts_on_boundary = out[..idx]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric() && c != '_');
            if starts_on_boundary && let Some(matched_len) = match_ci_chars(slice, &avoid_chars) {
                let end = idx + matched_len;
                let ends_on_boundary = out[end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric() && c != '_');
                if ends_on_boundary {
                    let matched = &out[idx..end];
                    if matched == swap.prefer {
                        rebuilt.push_str(matched);
                    } else if !swap.prefer.chars().any(char::is_uppercase)
                        && matched.chars().next().is_some_and(char::is_uppercase)
                    {
                        rebuilt.push_str(&capitalize_word(&swap.prefer));
                    } else {
                        rebuilt.push_str(&swap.prefer);
                    }
                    idx = end;
                    continue;
                }
            }
            let ch = slice.chars().next().expect("non-empty slice");
            rebuilt.push(ch);
            idx += ch.len_utf8();
        }
        out = rebuilt;
    }
    out
}

/// Formats a scene or place title according to `cdst.heading-case` cleanly matching
/// `cgs_tone::check` heading-case rules.
pub fn format_heading(text: &str, setting: &Option<ToneSetting<HeadingCase>>) -> String {
    match setting.as_ref().and_then(|s| s.as_value()) {
        Some(HeadingCase::Upper) => text.to_uppercase(),
        Some(HeadingCase::Sentence) => text
            .split_whitespace()
            .enumerate()
            .map(|(idx, word)| {
                let alpha_count = word.chars().filter(|c| c.is_alphabetic()).count();
                let upper_all = alpha_count >= 2
                    && word.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
                let keep_short_acronym = upper_all && word.len() <= 3;
                if idx == 0 {
                    if keep_short_acronym {
                        word.to_owned()
                    } else {
                        capitalize_word(&word.to_lowercase())
                    }
                } else if keep_short_acronym {
                    word.to_owned()
                } else {
                    word.to_lowercase()
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        Some(case @ (HeadingCase::TitleAp | HeadingCase::TitleChicago)) => {
            let words: Vec<&str> = text.split_whitespace().collect();
            let last = words.len().saturating_sub(1);
            let mut after_sep = false;
            words
                .into_iter()
                .enumerate()
                .map(|(idx, word)| {
                    let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric());
                    let lower = trimmed.to_ascii_lowercase();
                    let is_edge = idx == 0 || idx == last || after_sep;
                    after_sep = word.trim_end().ends_with([':', '—', '–']);
                    let is_minor = if matches!(case, HeadingCase::TitleAp) {
                        lower.len() < 4
                            && matches!(
                                lower.as_str(),
                                "a" | "an"
                                    | "and"
                                    | "as"
                                    | "at"
                                    | "but"
                                    | "by"
                                    | "for"
                                    | "in"
                                    | "nor"
                                    | "of"
                                    | "on"
                                    | "or"
                                    | "per"
                                    | "so"
                                    | "the"
                                    | "to"
                                    | "up"
                                    | "via"
                                    | "yet"
                            )
                    } else {
                        matches!(
                            lower.as_str(),
                            "a" | "an"
                                | "and"
                                | "as"
                                | "at"
                                | "but"
                                | "by"
                                | "for"
                                | "from"
                                | "in"
                                | "into"
                                | "near"
                                | "nor"
                                | "of"
                                | "off"
                                | "on"
                                | "onto"
                                | "or"
                                | "over"
                                | "per"
                                | "so"
                                | "the"
                                | "through"
                                | "to"
                                | "under"
                                | "up"
                                | "upon"
                                | "with"
                        )
                    };
                    if !is_edge && is_minor {
                        word.to_lowercase()
                    } else {
                        capitalize_word(word)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        Some(HeadingCase::Custom(_)) | None => text.to_owned(),
    }
}
