//! Brief types, JSON Schema, and all-faults-at-once validation for `virtual.scene`.

use std::collections::{BTreeMap, BTreeSet};

use cgs::noun::{Input, MarkKind, Money, Rights, ThirdParty, is_work_path};
use cgs::{Refusal, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const KIND: &str = "virtual.scene";

/// Contract part kinds `virtual.scene` may order (`KINDS.md` row `v`).
pub const CONTRACT_PART_KINDS: [&str; 3] = ["cad.part", "image.picture", "sound.effect"];

/// Third-party asset or licence entry declared on the brief.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefThirdParty {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub what: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub source: String,
}

/// Rights carried into `CreationInfo.rights`, stated explicitly by whoever orders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefRights {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub holder: String,
    /// An SPDX licence expression.
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    /// ISO 3166-1 alpha-2 codes, or `001` for the world.
    #[schemars(length(min = 1))]
    pub territories: Vec<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub audience: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<BriefThirdParty>,
}

impl BriefRights {
    fn collect_faults(&self, faults: &mut Vec<String>) {
        if self.holder.trim().is_empty() {
            faults.push("rights.holder: must not be blank (state the rights holder)".to_owned());
        }
        if self.license.trim().is_empty() {
            faults.push("rights.license: must not be blank (state an SPDX licence)".to_owned());
        }
        if self.audience.trim().is_empty() {
            faults.push("rights.audience: must not be blank (state intended audience)".to_owned());
        }
        if self.territories.is_empty() || self.territories.iter().any(|t| t.trim().is_empty()) {
            faults.push(
                "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
            );
        }
        for (i, tp) in self.third_party.iter().enumerate() {
            if tp.what.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].what: must not be blank"));
            }
            if tp.license.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].license: must not be blank"));
            }
            if tp.source.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].source: must not be blank"));
            }
        }
    }

    pub fn to_cgs_rights(&self) -> Rights {
        Rights {
            holder: self.holder.clone(),
            license: self.license.clone(),
            territories: self.territories.clone(),
            audience: self.audience.clone(),
            third_party: self
                .third_party
                .iter()
                .map(|tp| ThirdParty {
                    what: tp.what.clone(),
                    license: tp.license.clone(),
                    source: tp.source.clone(),
                })
                .collect(),
        }
    }
}

/// Spatial envelope in metres (`m`, right-handed glTF +Y up).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DimensionsM {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DimensionsM {
    fn collect_faults(&self, prefix: &str, faults: &mut Vec<String>) {
        for (axis, val) in [("x", self.x), ("y", self.y), ("z", self.z)] {
            if !val.is_finite() || val <= 0.0 {
                faults.push(format!(
                    "{prefix}.{axis}: must be a finite positive number in metres (got {val})"
                ));
            }
        }
    }
}

/// Target presentation mode for `virtual.scene`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SceneMode {
    #[default]
    World,
    Vr,
    Ar,
    Hologram,
}

/// Provenance tag for measured or inferred spatial dimensions (`cdsc/guide.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ScaleTag {
    Measured,
    Seen,
    Record,
    Inferred,
}

/// Landmark role matching `KINDS.md` marks for `virtual.scene` (`object`, `place`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum MarkRole {
    Object,
    Place,
}

/// Purpose of a named spatial place in the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PlaceKind {
    #[default]
    Stage,
    Viewpoint,
    Zone,
    Portal,
    Anchor,
}

/// Named location, spawn viewpoint, zone, or anchor inside the scene (`place:<id>` mark).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaceSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<PlaceKind>,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent_m: Option<DimensionsM>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Primitive geometry shape for standalone or blockout scene objects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ObjectPrimitive {
    #[default]
    Box,
    Cylinder,
    Sphere,
    Plane,
    Cone,
    Custom,
}

/// Light transmission intent (`cdsc.opacity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OpacityMode {
    #[default]
    Opaque,
    Translucent,
    Transparent,
}

/// Placed 3D object, prop, or structure in the scene (`object:<id>` mark).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primitive: Option<ObjectPrimitive>,
    pub size_m: DimensionsM,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grounded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub roughness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<OpacityMode>,
    #[serde(default)]
    pub emissive: bool,
    #[serde(default)]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marking_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Virtual actor placed in the scene, carrying `cdsf` face and `cdsm` motion traits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActorSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    pub position_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Physical light emitter kind (only real lights emit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LightKind {
    Directional,
    Point,
    Spot,
    Ambient,
}

/// Explicit light source in the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    pub kind: LightKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_m: Option<f64>,
}

/// Timed camera waypoint for guided or orbital tours.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CameraWaypoint {
    pub at_s: f64,
    pub position_m: [f64; 3],
    pub target_m: [f64; 3],
}

/// Initial camera pose and optional tour waypoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CameraSpec {
    pub position_m: [f64; 3],
    pub target_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fov_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<CameraWaypoint>,
}

/// Spatial or ambient sound cue bound from an input role or contracted `sound.effect` part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundCueSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_seconds: Option<f64>,
    #[serde(default)]
    pub r#loop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
}

/// Surface texture or backdrop image bound from an input role or contracted `image.picture` part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackdropSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_size_m: Option<f64>,
}

/// Mark requirement verified on a contracted part before attaching it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeedMarkSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MarkKind>,
}

/// Upstream mark dependency controlling execution order and scoped revisions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkDepSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub mark: String,
}

/// Contracted part (`cad.part`, `image.picture`, `sound.effect`) ordered through `make.parts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScenePartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_marks: Vec<NeedMarkSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mark_deps: Vec<MarkDepSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
    /// Optional target object id in `brief.objects` to receive this part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    /// Optional target place id in `brief.places` anchoring this part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    /// Optional world position in metres (`[x, y, z]`) when placed standalone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_m: Option<[f64; 3]>,
    /// Optional trigger time in seconds for `sound.effect` when no time mark overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_seconds: Option<f64>,
}

/// Complete brief for `virtual.scene`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SceneBrief {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<SceneMode>,
    pub bounds: DimensionsM,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PlaceSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<ActorSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<LightSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<SoundCueSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backdrops: Vec<BackdropSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ScenePartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_tag: Option<ScaleTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    pub rights: BriefRights,
}

impl SceneBrief {
    pub fn from_map(map: &Map<String, Value>, rough: bool) -> Result<Self> {
        const TOP_KEYS: [&str; 17] = [
            "title",
            "summary",
            "mode",
            "bounds",
            "places",
            "objects",
            "actors",
            "lights",
            "camera",
            "sounds",
            "backdrops",
            "parts",
            "scaleTag",
            "notes",
            "alt",
            "people",
            "rights",
        ];
        let mut pre_faults = Vec::new();
        check_unknown_keys(
            map,
            &TOP_KEYS,
            "virtual.scene uses bounds (m), places, objects, actors, lights, camera, sounds, backdrops, parts, and rights",
            &mut pre_faults,
        );

        let cleaned: Map<String, Value> = map
            .iter()
            .filter(|(k, _)| TOP_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let brief: SceneBrief = match serde_json::from_value(Value::Object(cleaned)) {
            Ok(b) => b,
            Err(e) => {
                pre_faults.push(format!("brief: {e}"));
                return Err(Refusal::invalid(pre_faults.join("; ")));
            }
        };

        let mut faults = pre_faults;
        if brief.title.trim().is_empty() {
            faults.push("title: must not be blank".to_owned());
        }
        if brief.summary.trim().is_empty() {
            faults.push("summary: must not be blank".to_owned());
        }
        brief.bounds.collect_faults("bounds", &mut faults);

        if !rough
            && brief.places.is_empty()
            && brief.objects.is_empty()
            && !brief.parts.iter().any(|p| p.kind == "cad.part")
        {
            faults.push(
                "places/objects: provide at least one place, object, or cad.part (or set rough: true on the order)".to_owned(),
            );
        }
        if !rough && brief.lights.is_empty() {
            faults.push(
                "lights: finished virtual.scene orders must declare at least one physical light (or set rough: true)".to_owned(),
            );
        }

        let mut place_ids = BTreeSet::new();
        for (i, p) in brief.places.iter().enumerate() {
            if p.id.trim().is_empty() {
                faults.push(format!("places[{i}].id: must not be blank"));
            } else if !place_ids.insert(p.id.as_str()) {
                faults.push(format!("places[{i}].id: duplicate place id {:?}", p.id));
            }
            if p.title.trim().is_empty() {
                faults.push(format!("places[{i}].title: must not be blank"));
            }
            check_finite_triple(&format!("places[{i}].positionM"), p.position_m, &mut faults);
            if let Some(ext) = p.extent_m {
                ext.collect_faults(&format!("places[{i}].extentM"), &mut faults);
            }
            if let Some(deg) = p.facing_deg
                && !deg.is_finite()
            {
                faults.push(format!("places[{i}].facingDeg: must be finite"));
            }
        }

        let mut part_roles: BTreeMap<&str, &str> = BTreeMap::new();
        for (i, part) in brief.parts.iter().enumerate() {
            if part.role.trim().is_empty() || part.role.contains('/') || !is_work_path(&part.role) {
                faults.push(format!(
                    "parts[{i}].role {:?}: must be a plain work segment",
                    part.role
                ));
            } else if part_roles
                .insert(part.role.as_str(), part.kind.as_str())
                .is_some()
            {
                faults.push(format!("parts[{i}].role {:?}: duplicate role", part.role));
            }
            if !CONTRACT_PART_KINDS.contains(&part.kind.as_str()) {
                faults.push(format!(
                    "parts[{i}].kind {:?}: virtual.scene only contracts cad.part, image.picture, or sound.effect",
                    part.kind
                ));
            }
            if let Some(pos) = part.position_m {
                check_finite_triple(&format!("parts[{i}].positionM"), pos, &mut faults);
            }
            if let Some(at) = part.at_seconds
                && (!at.is_finite() || at < 0.0)
            {
                faults.push(format!("parts[{i}].atSeconds: must be finite >= 0"));
            }
        }

        let mut object_ids = BTreeSet::new();
        for (i, o) in brief.objects.iter().enumerate() {
            if o.id.trim().is_empty() {
                faults.push(format!("objects[{i}].id: must not be blank"));
            } else if !object_ids.insert(o.id.as_str()) {
                faults.push(format!("objects[{i}].id: duplicate object id {:?}", o.id));
            }
            if o.title.trim().is_empty() {
                faults.push(format!("objects[{i}].title: must not be blank"));
            }
            o.size_m
                .collect_faults(&format!("objects[{i}].sizeM"), &mut faults);
            check_finite_triple(
                &format!("objects[{i}].positionM"),
                o.position_m,
                &mut faults,
            );
            if let Some(rot) = o.rotation_deg {
                check_finite_triple(&format!("objects[{i}].rotationDeg"), rot, &mut faults);
            }
            if let Some(col) = &o.colour
                && cgs_colour::Rgba::parse(col).is_err()
            {
                faults.push(format!(
                    "objects[{i}].colour {col:?}: expected hex sRGB colour like \"#1F2937\""
                ));
            }
            if let Some(r) = o.roughness
                && (!r.is_finite() || !(0.0..=1.0).contains(&r))
            {
                faults.push(format!(
                    "objects[{i}].roughness ({r}): must be within 0.0..=1.0"
                ));
            }
            if let Some(role) = &o.input_role
                && role.trim().is_empty()
            {
                faults.push(format!(
                    "objects[{i}].inputRole: must not be blank when set"
                ));
            }
            if let Some(role) = &o.part_role {
                match part_roles.get(role.as_str()) {
                    Some(&"cad.part") => {}
                    Some(other) => faults.push(format!(
                        "objects[{i}].partRole {role:?}: points to {other}, expected cad.part"
                    )),
                    None => faults.push(format!(
                        "objects[{i}].partRole {role:?}: not found in brief.parts"
                    )),
                }
            }
            if let Some(role) = &o.texture_part_role {
                match part_roles.get(role.as_str()) {
                    Some(&"image.picture") => {}
                    Some(other) => faults.push(format!(
                        "objects[{i}].texturePartRole {role:?}: points to {other}, expected image.picture"
                    )),
                    None => faults.push(format!(
                        "objects[{i}].texturePartRole {role:?}: not found in brief.parts"
                    )),
                }
            }
        }

        // Validate supportId references and detect cycles.
        let support_map: BTreeMap<&str, &str> = brief
            .objects
            .iter()
            .filter_map(|o| o.support_id.as_deref().map(|s| (o.id.as_str(), s)))
            .collect();
        for (i, o) in brief.objects.iter().enumerate() {
            if let Some(sup) = &o.support_id {
                if sup == &o.id {
                    faults.push(format!(
                        "objects[{i}].supportId: object {:?} cannot support itself",
                        o.id
                    ));
                } else if !object_ids.contains(sup.as_str()) {
                    faults.push(format!(
                        "objects[{i}].supportId {sup:?}: does not name an object in brief.objects"
                    ));
                } else {
                    let mut cur = sup.as_str();
                    let mut seen = BTreeSet::from([o.id.as_str()]);
                    while let Some(&next) = support_map.get(cur) {
                        if !seen.insert(next) {
                            faults.push(format!(
                                "objects[{i}].supportId: support chain forms a cycle through {next:?}"
                            ));
                            break;
                        }
                        cur = next;
                    }
                }
            }
        }

        for (i, part) in brief.parts.iter().enumerate() {
            if let Some(oid) = &part.object_id
                && !object_ids.contains(oid.as_str())
            {
                faults.push(format!(
                    "parts[{i}].objectId {oid:?}: does not name an object in brief.objects"
                ));
            }
            if let Some(pid) = &part.place_id
                && !place_ids.contains(pid.as_str())
            {
                faults.push(format!(
                    "parts[{i}].placeId {pid:?}: does not name a place in brief.places"
                ));
            }
            for (di, dep) in part.mark_deps.iter().enumerate() {
                if dep.mark.trim().is_empty() {
                    faults.push(format!("parts[{i}].markDeps[{di}].mark: must not be blank"));
                }
                if let Some(p) = &dep.part
                    && !part_roles.contains_key(p.as_str())
                {
                    faults.push(format!(
                        "parts[{i}].markDeps[{di}].part {p:?}: does not name a part in brief.parts"
                    ));
                }
            }
        }

        let mut actor_ids = BTreeSet::new();
        for (i, a) in brief.actors.iter().enumerate() {
            if a.id.trim().is_empty() {
                faults.push(format!("actors[{i}].id: must not be blank"));
            } else if !actor_ids.insert(a.id.as_str()) {
                faults.push(format!("actors[{i}].id: duplicate actor id {:?}", a.id));
            }
            if a.name.trim().is_empty() {
                faults.push(format!("actors[{i}].name: must not be blank"));
            }
            if let Some(pid) = &a.place_id
                && !place_ids.contains(pid.as_str())
            {
                faults.push(format!(
                    "actors[{i}].placeId {pid:?}: does not name a place in brief.places"
                ));
            }
            check_finite_triple(&format!("actors[{i}].positionM"), a.position_m, &mut faults);
            if let Some(deg) = a.facing_deg
                && !deg.is_finite()
            {
                faults.push(format!("actors[{i}].facingDeg: must be finite"));
            }
            if let Some(h) = a.height_m
                && (!h.is_finite() || h <= 0.0)
            {
                faults.push(format!("actors[{i}].heightM ({h}): must be finite > 0"));
            }
        }

        let mut light_ids = BTreeSet::new();
        for (i, l) in brief.lights.iter().enumerate() {
            if l.id.trim().is_empty() {
                faults.push(format!("lights[{i}].id: must not be blank"));
            } else if !light_ids.insert(l.id.as_str()) {
                faults.push(format!("lights[{i}].id: duplicate light id {:?}", l.id));
            }
            if let Some(pos) = l.position_m {
                check_finite_triple(&format!("lights[{i}].positionM"), pos, &mut faults);
            }
            if let Some(tgt) = l.target_m {
                check_finite_triple(&format!("lights[{i}].targetM"), tgt, &mut faults);
            }
            if let Some(col) = &l.colour
                && cgs_colour::Rgba::parse(col).is_err()
            {
                faults.push(format!(
                    "lights[{i}].colour {col:?}: expected hex sRGB colour like \"#FFF7ED\""
                ));
            }
            if let Some(int) = l.intensity
                && (!int.is_finite() || int < 0.0)
            {
                faults.push(format!("lights[{i}].intensity ({int}): must be >= 0"));
            }
            if let Some(rm) = l.range_m
                && (!rm.is_finite() || rm <= 0.0)
            {
                faults.push(format!("lights[{i}].rangeM ({rm}): must be > 0"));
            }
        }

        if let Some(cam) = &brief.camera {
            check_finite_triple("camera.positionM", cam.position_m, &mut faults);
            check_finite_triple("camera.targetM", cam.target_m, &mut faults);
            if cam.position_m == cam.target_m {
                faults.push("camera: positionM and targetM must be distinct".to_owned());
            }
            if let Some(fov) = cam.fov_deg
                && (!fov.is_finite() || fov <= 1.0 || fov >= 179.0)
            {
                faults.push(format!("camera.fovDeg ({fov}): must be in (1, 179)"));
            }
            let mut prev_t = -1.0_f64;
            for (wi, wp) in cam.waypoints.iter().enumerate() {
                if !wp.at_s.is_finite() || wp.at_s < 0.0 {
                    faults.push(format!("camera.waypoints[{wi}].atS: must be finite >= 0"));
                } else if wp.at_s < prev_t {
                    faults.push(format!(
                        "camera.waypoints[{wi}].atS ({}) must be >= previous waypoint ({prev_t})",
                        wp.at_s
                    ));
                } else {
                    prev_t = wp.at_s;
                }
                check_finite_triple(
                    &format!("camera.waypoints[{wi}].positionM"),
                    wp.position_m,
                    &mut faults,
                );
                check_finite_triple(
                    &format!("camera.waypoints[{wi}].targetM"),
                    wp.target_m,
                    &mut faults,
                );
            }
        }

        let mut sound_ids = BTreeSet::new();
        for (i, s) in brief.sounds.iter().enumerate() {
            if s.id.trim().is_empty() {
                faults.push(format!("sounds[{i}].id: must not be blank"));
            } else if !sound_ids.insert(s.id.as_str()) {
                faults.push(format!("sounds[{i}].id: duplicate sound id {:?}", s.id));
            }
            if s.role.is_none() && s.part_role.is_none() {
                faults.push(format!("sounds[{i}]: set either role or partRole"));
            } else if s.role.is_some() && s.part_role.is_some() {
                faults.push(format!(
                    "sounds[{i}]: set either role or partRole, not both"
                ));
            }
            if let Some(role) = &s.part_role {
                match part_roles.get(role.as_str()) {
                    Some(&"sound.effect") => {}
                    Some(other) => faults.push(format!(
                        "sounds[{i}].partRole {role:?}: points to {other}, expected sound.effect"
                    )),
                    None => faults.push(format!(
                        "sounds[{i}].partRole {role:?}: not found in brief.parts"
                    )),
                }
            }
            if let Some(pid) = &s.place_id
                && !place_ids.contains(pid.as_str())
            {
                faults.push(format!(
                    "sounds[{i}].placeId {pid:?}: does not name a place in brief.places"
                ));
            }
            if let Some(oid) = &s.object_id
                && !object_ids.contains(oid.as_str())
            {
                faults.push(format!(
                    "sounds[{i}].objectId {oid:?}: does not name an object in brief.objects"
                ));
            }
            if let Some(pos) = s.position_m {
                check_finite_triple(&format!("sounds[{i}].positionM"), pos, &mut faults);
            }
            if let Some(at) = s.at_seconds
                && (!at.is_finite() || at < 0.0)
            {
                faults.push(format!("sounds[{i}].atSeconds: must be finite >= 0"));
            }
        }

        let mut backdrop_ids = BTreeSet::new();
        for (i, b) in brief.backdrops.iter().enumerate() {
            if b.id.trim().is_empty() {
                faults.push(format!("backdrops[{i}].id: must not be blank"));
            } else if !backdrop_ids.insert(b.id.as_str()) {
                faults.push(format!(
                    "backdrops[{i}].id: duplicate backdrop id {:?}",
                    b.id
                ));
            }
            if b.role.is_none() && b.part_role.is_none() {
                faults.push(format!("backdrops[{i}]: set either role or partRole"));
            } else if b.role.is_some() && b.part_role.is_some() {
                faults.push(format!(
                    "backdrops[{i}]: set either role or partRole, not both"
                ));
            }
            if let Some(role) = &b.part_role {
                match part_roles.get(role.as_str()) {
                    Some(&"image.picture") => {}
                    Some(other) => faults.push(format!(
                        "backdrops[{i}].partRole {role:?}: points to {other}, expected image.picture"
                    )),
                    None => faults.push(format!(
                        "backdrops[{i}].partRole {role:?}: not found in brief.parts"
                    )),
                }
            }
            if let Some(pid) = &b.place_id
                && !place_ids.contains(pid.as_str())
            {
                faults.push(format!(
                    "backdrops[{i}].placeId {pid:?}: does not name a place in brief.places"
                ));
            }
            if let Some(oid) = &b.object_id
                && !object_ids.contains(oid.as_str())
            {
                faults.push(format!(
                    "backdrops[{i}].objectId {oid:?}: does not name an object in brief.objects"
                ));
            }
            if let Some(ts) = b.tile_size_m
                && (!ts.is_finite() || ts <= 0.0)
            {
                faults.push(format!("backdrops[{i}].tileSizeM ({ts}): must be > 0"));
            }
        }

        check_part_mark_dep_cycles(&brief.parts, &mut faults);
        check_standalone_part_collisions(
            &brief,
            &object_ids,
            &sound_ids,
            &backdrop_ids,
            &mut faults,
        );

        if let Some(alt_map) = &brief.alt {
            for (lang, text) in alt_map {
                if !cgs::noun::is_language(lang) {
                    faults.push(format!(
                        "alt[{lang:?}]: expected valid BCP 47 language tag (or \"und\")"
                    ));
                }
                if text.trim().is_empty() {
                    faults.push(format!("alt[{lang:?}]: must not be blank"));
                }
            }
        }
        for (i, person) in brief.people.iter().enumerate() {
            if person.trim().is_empty() {
                faults.push(format!("people[{i}]: must not be blank"));
            }
        }
        brief.rights.collect_faults(&mut faults);

        finish_faults(faults)?;
        Ok(brief)
    }
}

fn check_unknown_keys(
    map: &Map<String, Value>,
    allowed: &[&str],
    hint: &str,
    faults: &mut Vec<String>,
) {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            faults.push(format!("unknown brief key {key:?} ({hint})"));
        }
    }
}

fn check_finite_triple(prefix: &str, vals: [f64; 3], faults: &mut Vec<String>) {
    for (idx, val) in vals.iter().enumerate() {
        if !val.is_finite() {
            faults.push(format!("{prefix}[{idx}]: must be finite (got {val})"));
        }
    }
}

fn finish_faults(faults: Vec<String>) -> Result<()> {
    if faults.is_empty() {
        Ok(())
    } else {
        Err(Refusal::invalid(faults.join("; ")))
    }
}

fn check_part_mark_dep_cycles(parts: &[ScenePartSpec], faults: &mut Vec<String>) {
    if parts.is_empty() {
        return;
    }
    let role_to_idx: BTreeMap<&str, usize> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.role.as_str(), i))
        .collect();
    let mut indegree = vec![0usize; parts.len()];
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); parts.len()];
    for (idx, p) in parts.iter().enumerate() {
        let mut seen_deps = BTreeSet::new();
        for dep in &p.mark_deps {
            if let Some(parent_role) = dep.part.as_deref()
                && let Some(&parent_idx) = role_to_idx.get(parent_role)
                && seen_deps.insert(parent_idx)
            {
                edges[parent_idx].push(idx);
                indegree[idx] += 1;
            }
        }
    }
    let mut queue: std::collections::VecDeque<usize> = indegree
        .iter()
        .enumerate()
        .filter_map(|(i, &deg)| (deg == 0).then_some(i))
        .collect();
    let mut visited = 0usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        for &v in &edges[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    if visited < parts.len() {
        let cyc_roles: Vec<&str> = parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (indegree[i] > 0).then_some(p.role.as_str()))
            .collect();
        faults.push(format!(
            "parts.markDeps: cycle detected between parts ({})",
            cyc_roles.join(", ")
        ));
    }
}

fn check_standalone_part_collisions(
    brief: &SceneBrief,
    object_ids: &BTreeSet<&str>,
    sound_ids: &BTreeSet<&str>,
    backdrop_ids: &BTreeSet<&str>,
    faults: &mut Vec<String>,
) {
    let attached_cad: BTreeSet<&str> = brief
        .objects
        .iter()
        .filter_map(|o| o.part_role.as_deref())
        .collect();
    let attached_tex: BTreeSet<&str> = brief
        .objects
        .iter()
        .filter_map(|o| o.texture_part_role.as_deref())
        .chain(
            brief
                .backdrops
                .iter()
                .filter_map(|b| b.part_role.as_deref()),
        )
        .collect();
    let attached_snd: BTreeSet<&str> = brief
        .sounds
        .iter()
        .filter_map(|s| s.part_role.as_deref())
        .collect();

    for (i, p) in brief.parts.iter().enumerate() {
        match p.kind.as_str() {
            "cad.part"
                if p.object_id.is_none()
                    && !attached_cad.contains(p.role.as_str())
                    && object_ids.contains(p.role.as_str()) =>
            {
                faults.push(format!(
                    "parts[{i}].role {:?}: standalone cad.part id collides with an existing brief.objects id",
                    p.role
                ));
            }
            "sound.effect"
                if !attached_snd.contains(p.role.as_str())
                    && sound_ids.contains(p.role.as_str()) =>
            {
                faults.push(format!(
                    "parts[{i}].role {:?}: standalone sound.effect id collides with an existing brief.sounds id",
                    p.role
                ));
            }
            "image.picture"
                if !attached_tex.contains(p.role.as_str())
                    && backdrop_ids.contains(p.role.as_str()) =>
            {
                faults.push(format!(
                    "parts[{i}].role {:?}: standalone image.picture id collides with an existing brief.backdrops id",
                    p.role
                ));
            }
            _ => {}
        }
    }
}

/// Validates a brief map for `virtual.scene` collecting all faults at once.
pub fn validate(kind: &str, map: &Map<String, Value>, rough: bool) -> Result<()> {
    match kind {
        KIND => SceneBrief::from_map(map, rough).map(|_| ()),
        other => Err(Refusal::invalid(format!(
            "unknown virtual scene kind {other:?}; write {KIND}"
        ))),
    }
}

fn finalize_rights_schema(schema: &mut Value) {
    if let Some(territories) = schema
        .pointer_mut("/$defs/BriefRights/properties/territories/items")
        .and_then(Value::as_object_mut)
    {
        territories.insert("minLength".to_owned(), json!(1));
        territories.insert("pattern".to_owned(), json!(r"\S"));
    }
}

pub fn example_brief() -> Value {
    json!({
        "title": "Pump gallery showcase",
        "summary": "Walkable gallery room displaying a central floor-mounted pedestal and wall plaque.",
        "mode": "world",
        "bounds": { "x": 8.0, "y": 4.0, "z": 8.0 },
        "places": [
            {
                "id": "entry",
                "title": "Visitor spawn",
                "kind": "viewpoint",
                "positionM": [0.0, 0.0, 3.0],
                "facingDeg": 0.0
            }
        ],
        "objects": [
            {
                "id": "plinth",
                "title": "Central display plinth",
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
        "camera": {
            "positionM": [0.0, 1.6, 3.2],
            "targetM": [0.0, 0.8, 0.0],
            "fovDeg": 55.0
        },
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    })
}

pub fn schema_for(kind: &str) -> Result<Value> {
    if kind != KIND {
        return Err(Refusal::invalid(format!(
            "unknown virtual scene kind {kind:?}"
        )));
    }
    let mut s = schemars::schema_for!(SceneBrief).to_value();
    finalize_rights_schema(&mut s);
    if let Some(obj) = s.as_object_mut() {
        obj.insert("examples".to_owned(), Value::Array(vec![example_brief()]));
    }
    Ok(s)
}

pub fn schema_files() -> Vec<(&'static str, String)> {
    let s = schema_for(KIND).expect("valid virtual.scene schema");
    vec![("virtual.scene.brief.json", format!("{s:#}\n"))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_multiple_brief_faults_in_one_pass() {
        let bad: Map<String, Value> = serde_json::from_value(json!({
            "title": "   ",
            "summary": "",
            "bounds": { "x": -1.0, "y": 0.0, "z": 4.0 },
            "extraBadKey": 42,
            "places": [
                { "id": "p1", "title": " ", "positionM": [0.0, 0.0, 0.0] },
                { "id": "p1", "title": "Dup", "positionM": [1.0, 0.0, 0.0] }
            ],
            "objects": [
                {
                    "id": "o1",
                    "title": "Box",
                    "sizeM": { "x": 1.0, "y": 1.0, "z": 1.0 },
                    "positionM": [0.0, 0.0, 0.0],
                    "supportId": "o1",
                    "colour": "not-a-hex",
                    "roughness": 1.5
                }
            ],
            "rights": {
                "holder": "",
                "license": "",
                "territories": [],
                "audience": ""
            }
        }))
        .unwrap();
        let err = SceneBrief::from_map(&bad, false).unwrap_err();
        let msg = err.reason;
        for expected in [
            "extraBadKey",
            "title:",
            "summary:",
            "bounds.x:",
            "bounds.y:",
            "duplicate place id",
            "cannot support itself",
            "not-a-hex",
            "roughness",
            "rights.holder",
            "rights.territories",
        ] {
            assert!(msg.contains(expected), "missing {expected:?} in: {msg}");
        }
    }

    #[test]
    fn schema_validates_example_brief() {
        let schema = schema_for(KIND).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        assert!(validator.validate(&example_brief()).is_ok());
    }
}
