//! Output-measured quality checks for `cgsv`, answering matching `cdsq/checks/*.toml` checks
//! through `CheckDecl::answers` and keeping unmeasured checks `Unproven`.

use std::collections::{BTreeSet, VecDeque};

use cgs::kit::{Check, Fault, Finding, Made, MadeOutput, Make};
use cgs::noun::{CdsqAnswer, CheckDecl, MarkKind, MarkPosition};
use cgs::reason::ReasonCode;
use cgs_colour::{Rgba, contrast, linear_to_srgb, srgb_to_linear};
use cgs_design::LeftOut;
use cgs_tone::{CheckOptions, CheckOutcome};
use serde_json::Value;

use crate::brief::SceneBrief;
use crate::glb::{
    GlbModel, WorldMesh, cross, mesh_aabb, mesh_min_distance_m, meshes_interpenetrate, norm, sub,
};
use crate::plan::{SCENE_MEDIA_TYPE, ScenePlan};
use crate::style::ResolvedSceneStyle;

pub const CHECKS: [(&str, ReasonCode); 22] = [
    ("v.format", ReasonCode::Format),
    ("v.bounds", ReasonCode::Dimensions),
    ("v.marks", ReasonCode::Mark),
    ("v.roughness", ReasonCode::OffStyle),
    ("v.colour", ReasonCode::Palette),
    ("v.opacity", ReasonCode::OffStyle),
    ("v.clearance", ReasonCode::Defect),
    ("v.moving_clearance", ReasonCode::Defect),
    ("v.marking_depth", ReasonCode::Defect),
    ("v.interpenetration", ReasonCode::Defect),
    ("v.grounding", ReasonCode::Defect),
    ("v.uv_density", ReasonCode::Defect),
    ("v.palette", ReasonCode::Palette),
    ("v.surface", ReasonCode::Palette),
    ("v.accent", ReasonCode::Palette),
    ("v.contrast", ReasonCode::Contrast),
    ("v.brand_text", ReasonCode::TextWrong),
    ("v.language_tag", ReasonCode::Language),
    ("v.prefer_words", ReasonCode::OffStyle),
    ("v.heading_case", ReasonCode::Type),
    ("v.loop", ReasonCode::OffStyle),
    ("v.lights", ReasonCode::Defect),
];

fn ans(category: &str, field: &str, measure: &str) -> CdsqAnswer {
    CdsqAnswer {
        category: category.to_owned(),
        field: field.to_owned(),
        measure: Some(measure.to_owned()),
    }
}

fn tone_cdsq_id(id: &str) -> Option<&'static str> {
    match id {
        "v.language_tag" => Some("cdsq.tone.language-tag"),
        "v.prefer_words" => Some("cdsq.tone.prefer-words"),
        "v.heading_case" => Some("cdsq.tone.heading-case"),
        _ => None,
    }
}

pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    if let Some(cdsq_id) = tone_cdsq_id(id)
        && let Some(info) = cgs_tone::CODE_CHECKS.iter().find(|c| c.id == cdsq_id)
    {
        return vec![ans("tone", info.field, info.measure)];
    }
    match id {
        "v.roughness" => vec![ans("cad", "roughness", "material.roughness")],
        "v.colour" => vec![ans("cad", "colour", "colour.srgb")],
        "v.clearance" => vec![ans("cad", "clearance", "geometry.clearance")],
        "v.moving_clearance" => vec![ans("cad", "moving-clearance", "geometry.moving_clearance")],
        "v.marking_depth" => vec![ans("cad", "marking-depth", "geometry.marking_depth")],
        "v.interpenetration" => vec![ans("cad", "whole", "geometry.interpenetration")],
        "v.grounding" => vec![ans("cad", "whole", "geometry.grounding")],
        "v.uv_density" => vec![ans("cad", "whole", "mesh.uv_density")],
        "v.palette" => vec![
            ans("brand", "polarity", "colour.polarity"),
            ans("look", "polarity", "colour.polarity"),
            ans("look", "ground", "colour.srgb"),
        ],
        "v.surface" => vec![ans("look", "surface", "colour.srgb")],
        "v.accent" => vec![ans("look", "accent", "colour.srgb")],
        "v.brand_text" => vec![
            ans("brand", "display-name", "text.exact_match"),
            ans("brand", "slogan", "text.exact_match"),
            ans("brand", "short-name", "text.exact_match"),
        ],
        "v.loop" => vec![ans("motion", "loop", "motion.loop")],
        _ => Vec::new(),
    }
}

pub fn declared() -> Vec<CheckDecl> {
    CHECKS
        .iter()
        .map(|&(id, code)| CheckDecl {
            id: id.to_owned(),
            code,
            answers: cdsq_answers(id),
        })
        .collect()
}

struct SceneCheck(&'static str, ReasonCode);

impl Check for SceneCheck {
    fn id(&self) -> &str {
        self.0
    }

    fn code(&self) -> ReasonCode {
        self.1
    }

    fn commit(&self) -> Option<String> {
        option_env!("CGS_BUILD_COMMIT").map(str::to_owned)
    }

    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        run_check(self.0, made, make)
    }
}

pub fn all() -> Vec<Box<dyn Check>> {
    CHECKS
        .iter()
        .map(|&(id, code)| Box::new(SceneCheck(id, code)) as Box<dyn Check>)
        .collect()
}

fn find_scene(outputs: &[MadeOutput]) -> Option<&MadeOutput> {
    outputs.iter().find(|o| o.role == "scene")
}

fn parsed_plan(made: &Made) -> Option<ScenePlan> {
    made.settings
        .get("plan")
        .and_then(|v| serde_json::from_value::<ScenePlan>(v.clone()).ok())
}

fn parse_glb(made: &Made) -> Result<GlbModel, Finding> {
    let Some(scene) = find_scene(&made.outputs) else {
        return Err(Finding::Faults(vec![Fault::new(
            "missing output with role \"scene\"",
            "emit a binary glTF 2.0 scene under role \"scene\"",
        )]));
    };
    if scene.media_type != SCENE_MEDIA_TYPE {
        return Err(Finding::unproven(format!(
            "scene output is {:?}; GLB inspection requires {SCENE_MEDIA_TYPE}",
            scene.media_type
        )));
    }
    GlbModel::parse(&scene.bytes).map_err(|e| {
        Finding::Faults(vec![Fault::new(
            format!("invalid GLB scene: {e}"),
            "export a valid binary glTF 2.0 container",
        )])
    })
}

fn tool_less_far_reason<'a>(make: &'a Make<'_>, category: &str, field: &str) -> Option<&'a str> {
    let key = format!("{category}.{field}");
    make.tool?
        .spec()
        .uses
        .less_far
        .get(&key)
        .map(String::as_str)
}

fn check_target_field(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "v.roughness" => Some(("cad", "roughness")),
        "v.colour" => Some(("cad", "colour")),
        "v.opacity" => Some(("cad", "opacity")),
        "v.clearance" => Some(("cad", "clearance")),
        "v.moving_clearance" => Some(("cad", "moving-clearance")),
        "v.marking_depth" => Some(("cad", "marking-depth")),
        "v.surface" => Some(("look", "surface")),
        "v.accent" => Some(("look", "accent")),
        "v.loop" => Some(("motion", "loop")),
        "v.language_tag" => Some(("tone", "language-tag")),
        "v.prefer_words" => Some(("tone", "prefer-words")),
        "v.heading_case" => Some(("tone", "heading-case")),
        _ => None,
    }
}

fn run_check(id: &str, made: &Made, make: &Make<'_>) -> Finding {
    if let Some((cat, field)) = check_target_field(id)
        && let Some(reason) = tool_less_far_reason(make, cat, field)
    {
        return Finding::unproven(format!(
            "{cat}.{field} is declared less_far by tool: {reason}"
        ));
    }
    let style = ResolvedSceneStyle::resolve_for_tool(
        &LeftOut::noted(made).without(make.entries),
        make.person_words,
        make.order.rough,
        make.tool.map(|t| t.spec()),
        make.design.usual(),
    );
    if let Some(cdsq_id) = tone_cdsq_id(id) {
        return eval_tone_check(cdsq_id, made, make, &style);
    }
    match id {
        "v.format" => check_format(made),
        "v.bounds" => check_bounds(made, make),
        "v.marks" => check_marks(made),
        "v.roughness" => check_roughness(made, &style),
        "v.colour" => check_colour(made, &style),
        "v.opacity" => check_opacity(made, &style),
        "v.clearance" => check_clearance(made, &style),
        "v.moving_clearance" => check_moving_clearance(made, &style),
        "v.marking_depth" => check_marking_depth(made, &style),
        "v.interpenetration" => check_interpenetration(made),
        "v.grounding" => check_grounding(made),
        "v.uv_density" => check_uv_density(made),
        "v.palette" => check_palette(made, &style),
        "v.surface" => check_surface(made, &style),
        "v.accent" => check_accent(made, &style),
        "v.contrast" => check_contrast(made, &style),
        "v.brand_text" => check_brand_text(made, &style),
        "v.loop" => check_loop(made, &style),
        "v.lights" => check_lights(made, make),
        other => Finding::fail(format!("unknown check {other}")),
    }
}

fn push_unique_str(out: &mut Vec<String>, s: &str) {
    let t = s.trim();
    if !t.is_empty() && !out.iter().any(|existing| existing == t) {
        out.push(t.to_owned());
    }
}

fn extract_glb_headings(glb: &GlbModel) -> Vec<String> {
    let mut headings = Vec::new();
    if let Some(scene_name) = glb.root.pointer("/scenes/0/name").and_then(Value::as_str) {
        push_unique_str(&mut headings, scene_name);
    }
    if let Some(title) = glb
        .root
        .pointer("/asset/extras/title")
        .and_then(Value::as_str)
    {
        push_unique_str(&mut headings, title);
    }
    if let Some(nodes) = glb.root.get("nodes").and_then(Value::as_array) {
        for node in nodes {
            if node.pointer("/extras/cgsvKind").and_then(Value::as_str) == Some("place")
                && let Some(ptitle) = node.pointer("/extras/title").and_then(Value::as_str)
            {
                push_unique_str(&mut headings, ptitle);
            }
            if let Some(otitle) = node
                .pointer("/extras/cgsvObject/title")
                .and_then(Value::as_str)
            {
                push_unique_str(&mut headings, otitle);
            }
        }
    }
    headings
}

fn extract_glb_text_and_headings(glb: &GlbModel, made: &Made) -> (Vec<String>, Vec<String>) {
    let headings = extract_glb_headings(glb);
    let mut paragraphs = Vec::new();
    if let Some(summary) = glb
        .root
        .pointer("/asset/extras/summary")
        .and_then(Value::as_str)
    {
        push_unique_str(&mut paragraphs, summary);
    }
    if let Some(nodes) = glb.root.get("nodes").and_then(Value::as_array) {
        for node in nodes {
            if let Some(label) = node
                .pointer("/extras/cgsvObject/markingLabel")
                .and_then(Value::as_str)
            {
                push_unique_str(&mut paragraphs, label);
            }
            if node.pointer("/extras/cgsvRole").and_then(Value::as_str) == Some("actor")
                && let Some(aname) = node.pointer("/extras/name").and_then(Value::as_str)
            {
                push_unique_str(&mut paragraphs, aname);
            }
        }
    }
    for alt_text in made.alt.values() {
        push_unique_str(&mut paragraphs, alt_text);
    }
    (headings, paragraphs)
}

fn eval_tone_check(
    cdsq_id: &str,
    made: &Made,
    make: &Make<'_>,
    style: &ResolvedSceneStyle,
) -> Finding {
    let field = cdsq_id.strip_prefix("cdsq.tone.").unwrap_or("");
    if made
        .not_followed
        .iter()
        .any(|nf| nf.category == "tone" && nf.field == field)
        && !(field == "language-tag" && make.order.language.is_some())
    {
        return Finding::unproven(format!("tone.{field} was not followed"));
    }

    let field_active = match cdsq_id {
        "cdsq.tone.language-tag" => {
            style.tone.language_tag.is_some() || make.order.language.is_some()
        }
        "cdsq.tone.prefer-words" => style.tone.prefer_words.is_some(),
        "cdsq.tone.heading-case" => style.tone.heading_case.is_some(),
        _ => false,
    };
    if !field_active {
        return Finding::Pass;
    }

    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let (headings, paragraphs) = extract_glb_text_and_headings(&glb, made);

    let mut raw_md = String::new();
    if cdsq_id == "cdsq.tone.heading-case" {
        if headings.is_empty() {
            return Finding::unproven(
                "GLB exports no scene or place headings to check tone.heading-case",
            );
        }
        for h in &headings {
            raw_md.push_str("# ");
            raw_md.push_str(h);
            raw_md.push_str("\n\n");
        }
    } else {
        if headings.is_empty() && paragraphs.is_empty() {
            return Finding::unproven(format!(
                "scene exports no titles, labels, or alt text to check tone.{field}"
            ));
        }
        for h in &headings {
            raw_md.push_str("# ");
            raw_md.push_str(h);
            raw_md.push_str("\n\n");
        }
        for p in &paragraphs {
            raw_md.push_str(p);
            raw_md.push_str("\n\n");
        }
    }

    let mut known_proper: Vec<&str> = Vec::new();
    for s in [
        style.brand.display_name.as_deref(),
        style.brand.short_name.as_deref(),
        glb.root
            .pointer("/asset/extras/brand/displayName")
            .and_then(Value::as_str),
        glb.root
            .pointer("/asset/extras/brand/shortName")
            .and_then(Value::as_str),
    ]
    .into_iter()
    .flatten()
    {
        if !known_proper.contains(&s) {
            known_proper.push(s);
        }
    }

    let opts = CheckOptions {
        language_override: make.order.language.as_deref(),
        bare_title: false,
        is_sung: false,
        known_proper_nouns: &known_proper,
    };
    match cgs_tone::check(cdsq_id, &style.tone, &raw_md, &opts) {
        CheckOutcome::Pass => Finding::Pass,
        CheckOutcome::Fail(faults) => Finding::Faults(
            faults
                .into_iter()
                .map(|f| Fault::new(f.note, f.fix).with_place(f.place))
                .collect(),
        ),
        CheckOutcome::Unproven { reason } => Finding::unproven(reason),
    }
}

fn check_format(made: &Made) -> Finding {
    let Some(scene) = find_scene(&made.outputs) else {
        return Finding::Faults(vec![Fault::new(
            "missing \"scene\" output",
            "include a compiled 3D scene with role \"scene\"",
        )]);
    };
    if scene.media_type != SCENE_MEDIA_TYPE {
        return Finding::Faults(vec![Fault::new(
            format!(
                "\"scene\" output media type {:?} != expected {SCENE_MEDIA_TYPE}",
                scene.media_type
            ),
            format!("export binary glTF 2.0 tagged {SCENE_MEDIA_TYPE}"),
        )]);
    }
    if scene.bytes.is_empty() {
        return Finding::Faults(vec![Fault::new(
            "\"scene\" output has 0 bytes",
            "write non-empty GLB bytes",
        )]);
    }
    match GlbModel::parse(&scene.bytes) {
        Ok(glb) if glb.meshes.is_empty() => Finding::Faults(vec![Fault::new(
            "GLB scene contains 0 meshes",
            "export at least one mesh primitive in the GLB scene",
        )]),
        Ok(_) => Finding::Pass,
        Err(e) => Finding::Faults(vec![Fault::new(
            format!("corrupt GLB scene: {e}"),
            "emit a valid binary glTF 2.0 (GLB) scene",
        )]),
    }
}

fn check_bounds(made: &Made, make: &Make<'_>) -> Finding {
    let Ok(brief) = SceneBrief::from_map(&make.order.brief, make.order.rough) else {
        return Finding::unproven("brief unavailable for bounds check");
    };
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let meshes = glb.world_meshes();
    if meshes.is_empty() {
        return Finding::Faults(vec![Fault::new(
            "GLB scene has no placed mesh geometry",
            "place at least one mesh inside scene bounds",
        )]);
    }
    let mut faults = Vec::new();
    let mut union_lo = [f64::INFINITY; 3];
    let mut union_hi = [f64::NEG_INFINITY; 3];
    for m in &meshes {
        let Some((lo, hi)) = mesh_aabb(&m.positions_m) else {
            faults.push(Fault::new(
                format!("mesh {:?} has no vertices", m.name),
                "export non-empty vertex positions",
            ));
            continue;
        };
        for k in 0..3 {
            union_lo[k] = union_lo[k].min(lo[k]);
            union_hi[k] = union_hi[k].max(hi[k]);
        }
    }
    if !union_lo[0].is_finite() {
        return if faults.is_empty() {
            Finding::Faults(vec![Fault::new(
                "GLB meshes have no valid vertices",
                "export non-empty vertex positions",
            )])
        } else {
            Finding::Faults(faults)
        };
    }

    let half_x = brief.bounds.x * 0.5 + 0.05;
    let half_z = brief.bounds.z * 0.5 + 0.05;
    let max_y = brief.bounds.y + 0.05;
    let centered_ok = union_lo[0] >= -half_x
        && union_hi[0] <= half_x
        && union_lo[2] >= -half_z
        && union_hi[2] <= half_z
        && union_lo[1] >= -0.05
        && union_hi[1] <= max_y;
    let origin_ok = union_lo[0] >= -0.05
        && union_hi[0] <= brief.bounds.x + 0.05
        && union_lo[2] >= -0.05
        && union_hi[2] <= brief.bounds.z + 0.05
        && union_lo[1] >= -0.05
        && union_hi[1] <= max_y;
    if !centered_ok && !origin_ok {
        faults.push(Fault::new(
            format!(
                "scene union bounds ({:.2}..{:.2}, {:.2}..{:.2}, {:.2}..{:.2} m) exceed ordered bounds ({:.2} x {:.2} x {:.2} m)",
                union_lo[0],
                union_hi[0],
                union_lo[1],
                union_hi[1],
                union_lo[2],
                union_hi[2],
                brief.bounds.x,
                brief.bounds.y,
                brief.bounds.z
            ),
            "keep all scene geometry within ordered bounds in one consistent coordinate frame",
        ));
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_marks(made: &Made) -> Finding {
    let mut faults = Vec::new();
    for required in ["object", "place"] {
        if !made
            .marks
            .iter()
            .any(|m| m.id == required && m.kind == MarkKind::Place)
        {
            faults.push(Fault::new(
                format!("missing required Place mark {required:?}"),
                format!("emit {required:?} as MarkKind::Place"),
            ));
        }
    }
    if let Some(plan) = parsed_plan(made) {
        for req in &plan.requested_marks {
            if !made
                .marks
                .iter()
                .any(|m| m.id == req.id && m.kind == MarkKind::Place)
            {
                faults.push(Fault::new(
                    format!("missing requested mark {:?}", req.id),
                    "preserve all planned object and place marks in output",
                ));
            }
        }
    }
    for m in &made.marks {
        if let MarkPosition::Coords(c) = &m.position
            && c.len() != 3
        {
            faults.push(Fault::new(
                format!("mark {:?} coords must be 3 integer millimetres", m.id),
                "emit [x_mm, y_mm, z_mm] coordinates",
            ));
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_roughness(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    if glb.materials.is_empty() {
        return Finding::unproven("GLB has no materials to check roughnessFactor");
    }
    let plan = parsed_plan(made);
    let mut checked = 0usize;
    let mut faults = Vec::new();
    for m in glb.world_meshes() {
        if matches!(
            m.role_tag.as_deref(),
            Some("floor" | "marking" | "backdrop")
        ) {
            continue;
        }
        let Some(mat_idx) = m.material else { continue };
        let Some(mat) = glb.materials.get(mat_idx) else {
            continue;
        };
        checked += 1;
        let want = plan
            .as_ref()
            .and_then(|p| {
                p.objects
                    .iter()
                    .find(|o| o.id == m.name)
                    .map(|o| o.roughness)
            })
            .unwrap_or(style.cad.roughness);
        match mat.roughness_factor {
            Some(r) if (r - want).abs() <= 0.05 => {}
            Some(r) => faults.push(
                Fault::new(
                    format!(
                        "mesh {:?} roughnessFactor {r:.2} differs from target {want:.2} (+/-0.05)",
                        m.name
                    ),
                    format!("set pbrMetallicRoughness.roughnessFactor to {want:.2}"),
                )
                .with_place(m.name.clone()),
            ),
            None => faults.push(Fault::new(
                format!("material on {:?} omits roughnessFactor", m.name),
                format!("export explicit roughnessFactor {want:.2}"),
            )),
        }
    }
    if checked == 0 {
        return Finding::unproven("no object materials present in GLB to check roughnessFactor");
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn linear_rgb_to_lab(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb;
    // sRGB D65 matrix to CIE XYZ (normalized to D65 white Xn=0.95047, Yn=1.0, Zn=1.08883)
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn delta_e_lab(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = linear_rgb_to_lab(a);
    let lb = linear_rgb_to_lab(b);
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

fn check_material_srgb(
    glb: &GlbModel,
    mat_idx: usize,
    want_hex: &str,
    label: &str,
) -> Option<Fault> {
    let want = Rgba::parse(want_hex).ok()?;
    let mat = glb.materials.get(mat_idx)?;
    let [lr, lg, lb, _] = mat.base_color_factor?;
    let got_lin = [lr.clamp(0.0, 1.0), lg.clamp(0.0, 1.0), lb.clamp(0.0, 1.0)];
    let want_lin = [
        srgb_to_linear(f64::from(want.r) / 255.0),
        srgb_to_linear(f64::from(want.g) / 255.0),
        srgb_to_linear(f64::from(want.b) / 255.0),
    ];
    let de = delta_e_lab(got_lin, want_lin);
    if de <= 2.0 {
        None
    } else {
        let got_r = (linear_to_srgb(got_lin[0]) * 255.0).round() as u8;
        let got_g = (linear_to_srgb(got_lin[1]) * 255.0).round() as u8;
        let got_b = (linear_to_srgb(got_lin[2]) * 255.0).round() as u8;
        Some(Fault::new(
            format!(
                "{label} colour #{got_r:02x}{got_g:02x}{got_b:02x} does not match ordered {want_hex} (Delta E = {de:.2} > 2.0)"
            ),
            format!("set baseColorFactor to linear sRGB of {want_hex}"),
        ))
    }
}

fn check_colour(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    if style.rough {
        return Finding::unproven("rough blockout version: object colour check deferred");
    }
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let Some(plan) = parsed_plan(made) else {
        return Finding::unproven("scene plan unavailable for object colour check");
    };
    if plan.objects.is_empty() || glb.materials.is_empty() {
        return Finding::unproven("no scene objects or materials to measure colour");
    }
    let meshes = glb.world_meshes();
    let mut checked = 0usize;
    let mut faults = Vec::new();
    for obj in &plan.objects {
        let Some(m) = meshes.iter().find(|m| m.name == obj.id) else {
            faults.push(
                Fault::new(
                    format!("planned object {:?} is missing from exported GLB", obj.id),
                    "export a named node/mesh matching each planned object id",
                )
                .with_place(obj.id.clone()),
            );
            continue;
        };
        if let Some(mat_idx) = m.material {
            checked += 1;
            if let Some(f) = check_material_srgb(&glb, mat_idx, &obj.colour, &obj.id) {
                faults.push(f);
            }
        }
    }
    if faults.is_empty() && checked == 0 {
        return Finding::unproven("no object materials present in GLB to measure colour");
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_opacity(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let plan = parsed_plan(made);
    let mut checked = false;
    let mut faults = Vec::new();
    for m in glb.world_meshes() {
        if matches!(
            m.role_tag.as_deref(),
            Some("floor" | "marking" | "backdrop")
        ) {
            continue;
        }
        let Some(mat_idx) = m.material else { continue };
        let Some(mat) = glb.materials.get(mat_idx) else {
            continue;
        };
        checked = true;
        let want = plan
            .as_ref()
            .and_then(|p| p.objects.iter().find(|o| o.id == m.name))
            .map(|o| match o.opacity {
                crate::brief::OpacityMode::Opaque => "opaque",
                crate::brief::OpacityMode::Translucent => "translucent",
                crate::brief::OpacityMode::Transparent => "transparent",
            })
            .unwrap_or(style.cad.opacity.as_str());
        let mode = mat.alpha_mode.as_deref().unwrap_or("OPAQUE");
        let ok = match want {
            "opaque" => mode == "OPAQUE" && !mat.has_transmission,
            "translucent" | "transparent" => mode == "BLEND" || mat.has_transmission,
            _ => true,
        };
        if !ok {
            faults.push(
                Fault::new(
                    format!(
                        "mesh {:?} alphaMode {mode:?} (transmission={}) mismatches opacity {want:?}",
                        m.name, mat.has_transmission
                    ),
                    "set alphaMode OPAQUE or BLEND / KHR_materials_transmission to match opacity",
                )
                .with_place(m.name.clone()),
            );
        }
    }
    if !checked {
        return Finding::unproven("no object materials to verify opacity");
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn non_env_meshes(glb: &GlbModel, anim_t: Option<f32>) -> Vec<WorldMesh> {
    glb.world_meshes_at_time(anim_t)
        .into_iter()
        .filter(|m| !matches!(m.role_tag.as_deref(), Some("floor" | "marking")))
        .collect()
}

fn cad_object_meshes(glb: &GlbModel, anim_t: Option<f32>) -> Vec<WorldMesh> {
    non_env_meshes(glb, anim_t)
        .into_iter()
        .filter(|m| !matches!(m.role_tag.as_deref(), Some("actor" | "backdrop")))
        .collect()
}

fn check_clearance(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let Some(want_mm) = style.cad.clearance_mm else {
        return Finding::unproven("cad.clearance is unset");
    };
    if want_mm < 0.0 || style.rough {
        return Finding::unproven("static clearance skipped on rough or negative fit");
    }
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    // Actors stand on stages/floors and backdrops sit at places; measure CAD clearance between objects only.
    let objs = cad_object_meshes(&glb, None);
    if objs.len() < 2 {
        return Finding::unproven("fewer than 2 scene objects to measure clearance");
    }
    let support_pairs: BTreeSet<(String, String)> = parsed_plan(made)
        .map(|p| {
            p.objects
                .iter()
                .filter_map(|o| {
                    o.support_id.as_ref().map(|sup| {
                        if o.id < *sup {
                            (o.id.clone(), sup.clone())
                        } else {
                            (sup.clone(), o.id.clone())
                        }
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let want_m = want_mm / 1000.0;
    let mut min_gap_m = f64::INFINITY;
    for i in 0..objs.len() {
        for j in (i + 1)..objs.len() {
            let key = if objs[i].name < objs[j].name {
                (objs[i].name.clone(), objs[j].name.clone())
            } else {
                (objs[j].name.clone(), objs[i].name.clone())
            };
            if support_pairs.contains(&key) {
                continue;
            }
            let d = mesh_min_distance_m(&objs[i], &objs[j]);
            if d.is_finite() {
                min_gap_m = min_gap_m.min(d);
            }
        }
    }
    if !min_gap_m.is_finite() {
        return Finding::unproven("no non-support object pairs to measure clearance");
    }
    if min_gap_m + 0.0005 < want_m {
        Finding::Faults(vec![Fault::new(
            format!(
                "minimum object clearance {:.2} mm < ordered cad.clearance {want_mm:.2} mm",
                min_gap_m * 1000.0
            ),
            format!("separate adjacent objects by at least {want_mm:.2} mm"),
        )])
    } else {
        Finding::Pass
    }
}

fn check_moving_clearance(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let Some(want_mm) = style.cad.moving_clearance_mm else {
        return Finding::unproven("cad.moving-clearance is unset");
    };
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let Some(dur) = glb.animation_duration() else {
        return Finding::unproven("scene has no animations to sweep moving clearance");
    };
    let want_m = want_mm / 1000.0;
    let anim_nodes = glb.animated_node_indices();
    let mut checked = false;
    let mut faults = Vec::new();
    let steps = 8usize;
    for step in 0..=steps {
        let t = dur * (step as f32 / steps as f32);
        let objs = cad_object_meshes(&glb, Some(t));
        for i in 0..objs.len() {
            for j in (i + 1)..objs.len() {
                if !anim_nodes.contains(&objs[i].node_index)
                    && !anim_nodes.contains(&objs[j].node_index)
                {
                    continue;
                }
                checked = true;
                let d_m = mesh_min_distance_m(&objs[i], &objs[j]);
                if d_m + 0.0001 < want_m {
                    faults.push(
                        Fault::new(
                            format!(
                                "moving clearance between {:?} and {:?} at {:.0}% is {:.2} mm (< {want_mm:.2} mm)",
                                objs[i].name,
                                objs[j].name,
                                (step as f64 / steps as f64) * 100.0,
                                d_m * 1000.0
                            ),
                            format!("increase stroke clearance to >= {want_mm:.2} mm"),
                        )
                        .with_place(format!("{}<->{}", objs[i].name, objs[j].name)),
                    );
                }
            }
        }
    }
    if !checked {
        return Finding::unproven("no animated object pairs present");
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_marking_depth(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    if matches!(style.cad.marking_method.as_str(), "none" | "printed") {
        return Finding::unproven("marking-method is none or printed");
    }
    let Some(want_mm) = style.cad.marking_depth_mm else {
        return Finding::unproven("cad.marking-depth is unset");
    };
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let all = glb.world_meshes();
    let markings: Vec<&WorldMesh> = all
        .iter()
        .filter(|m| m.role_tag.as_deref() == Some("marking"))
        .collect();
    let hosts: Vec<&WorldMesh> = all
        .iter()
        .filter(|m| !matches!(m.role_tag.as_deref(), Some("marking" | "floor")))
        .collect();
    if markings.is_empty() || hosts.is_empty() {
        return Finding::unproven("no tagged marking meshes in GLB scene");
    }
    let want_m = want_mm / 1000.0;
    let mut faults = Vec::new();
    for m in markings {
        let mut min_d = f64::INFINITY;
        for h in &hosts {
            min_d = min_d.min(mesh_min_distance_m(m, h));
        }
        // Attached relief touches host (`min_d ~ 0`) with thickness >= want_m, or floating label >= want_m.
        let Some((lo, hi)) = mesh_aabb(&m.positions_m) else {
            continue;
        };
        let min_extent = (hi[0] - lo[0]).min(hi[1] - lo[1]).min(hi[2] - lo[2]);
        let ok = if style.cad.marking_method == "label" {
            min_d >= want_m - 0.0002
        } else {
            min_extent >= want_m - 0.0002
        };
        if !ok {
            faults.push(
                Fault::new(
                    format!(
                        "marking {:?} clearance/thickness ({:.2} mm / {:.2} mm) violates cad.marking-depth {want_mm:.2} mm",
                        m.name,
                        min_d * 1000.0,
                        min_extent * 1000.0
                    ),
                    format!("offset or raise marking {:?} by {want_mm:.2} mm", m.name),
                )
                .with_place(m.name.clone()),
            );
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_interpenetration(made: &Made) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let steps: Vec<Option<f32>> = match glb.animation_duration() {
        Some(dur) => (0..=4).map(|i| Some(dur * (i as f32 / 4.0))).collect(),
        None => vec![None],
    };
    let mut faults = Vec::new();
    let mut seen = BTreeSet::new();
    for t in steps {
        let meshes: Vec<WorldMesh> = glb
            .world_meshes_at_time(t)
            .into_iter()
            .filter(|m| m.role_tag.as_deref() != Some("floor"))
            .collect();
        for i in 0..meshes.len() {
            for j in (i + 1)..meshes.len() {
                if let Some(why) = meshes_interpenetrate(&meshes[i], &meshes[j]) {
                    let key = (meshes[i].name.clone(), meshes[j].name.clone(), why);
                    if seen.insert(key) {
                        faults.push(
                            Fault::new(
                                format!(
                                    "meshes {:?} and {:?} intersect ({why})",
                                    meshes[i].name, meshes[j].name
                                ),
                                "adjust object placement or clearance so meshes do not cross or z-fight",
                            )
                            .with_place(format!("{}<->{}", meshes[i].name, meshes[j].name)),
                        );
                    }
                }
            }
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_grounding(made: &Made) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let meshes: Vec<WorldMesh> = non_env_meshes(&glb, None)
        .into_iter()
        .filter(|m| m.role_tag.as_deref() != Some("backdrop"))
        .collect();
    if meshes.is_empty() {
        return Finding::unproven("no object meshes to check grounding");
    }
    let plan = parsed_plan(made);
    // Floor sits at y = 0.0 m; grounding tolerance <= 10 mm (0.01 m) per `cdsc/guide.md`.
    let mut grounded = vec![false; meshes.len()];
    let mut queue = VecDeque::new();
    let mut exempt = vec![false; meshes.len()];
    for (idx, m) in meshes.iter().enumerate() {
        let Some((lo, _)) = mesh_aabb(&m.positions_m) else {
            continue;
        };
        if let Some(p) = &plan
            && let Some(obj) = p.objects.iter().find(|o| o.id == m.name)
            && !obj.grounded
            && obj.support_id.is_none()
        {
            exempt[idx] = true;
            continue;
        }
        let is_declared_supported_or_grounded = plan
            .as_ref()
            .and_then(|p| p.objects.iter().find(|o| o.id == m.name))
            .is_none_or(|o| o.grounded);
        if (-0.01..=0.01).contains(&lo[1]) && is_declared_supported_or_grounded {
            grounded[idx] = true;
            queue.push_back(idx);
        }
    }
    if exempt.iter().all(|&e| e) {
        return Finding::unproven("all scene objects are explicitly ungrounded without support");
    }
    while let Some(cur) = queue.pop_front() {
        for next in 0..meshes.len() {
            if grounded[next] || exempt[next] {
                continue;
            }
            if mesh_min_distance_m(&meshes[cur], &meshes[next]) <= 0.01 {
                grounded[next] = true;
                queue.push_back(next);
            }
        }
    }
    let mut faults = Vec::new();
    for (idx, m) in meshes.iter().enumerate() {
        if !grounded[idx] && !exempt[idx] {
            let min_y = mesh_aabb(&m.positions_m).map_or(0.0, |(lo, _)| lo[1]);
            faults.push(
                Fault::new(
                    format!(
                        "floating object {:?} (min_y = {min_y:.3} m) does not trace to floor or a grounded support within 10 mm",
                        m.name
                    ),
                    "seat floating object onto the ground plane or a supporting mesh within 0.01 m",
                )
                .with_place(m.name.clone()),
            );
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_uv_density(made: &Made) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let tile_size_m = glb
        .tile_size_m
        .or_else(|| parsed_plan(made).and_then(|p| p.backdrops.first().map(|b| b.tile_size_m)));
    let Some(tile_size_m) = tile_size_m else {
        return Finding::unproven("no tileSizeM or backdrop texture scale declared");
    };
    let target_density = 1.0 / tile_size_m;
    let mut weighted_densities: Vec<(f64, f64)> = Vec::new();
    let mut total_area = 0.0_f64;
    let mut degen_area = 0.0_f64;
    let mut has_any_uvs = false;
    for m in glb.world_meshes() {
        if m.uvs.len() != m.positions_m.len() || m.uvs.is_empty() {
            continue;
        }
        has_any_uvs = true;
        for c in m.indices.as_chunks::<3>().0 {
            let p0 = m.positions_m[c[0] as usize];
            let p1 = m.positions_m[c[1] as usize];
            let p2 = m.positions_m[c[2] as usize];
            let uv0 = m.uvs[c[0] as usize];
            let uv1 = m.uvs[c[1] as usize];
            let uv2 = m.uvs[c[2] as usize];
            let area_3d = 0.5 * norm(cross(sub(p1, p0), sub(p2, p0)));
            if area_3d <= 1e-10 {
                continue;
            }
            total_area += area_3d;
            let du1 = uv1[0] - uv0[0];
            let dv1 = uv1[1] - uv0[1];
            let du2 = uv2[0] - uv0[0];
            let dv2 = uv2[1] - uv0[1];
            let area_uv = 0.5 * (du1 * dv2 - dv1 * du2).abs();
            if area_uv <= 1e-10 {
                degen_area += area_3d;
            } else {
                weighted_densities.push(((area_uv / area_3d).sqrt(), area_3d));
            }
        }
    }
    if !has_any_uvs {
        return Finding::unproven("GLB meshes carry no UV coordinates");
    }
    let degen_share = if total_area > 0.0 {
        degen_area / total_area
    } else {
        1.0
    };
    let mut faults = Vec::new();
    if degen_share > 0.5 {
        faults.push(Fault::new(
            format!("degenerate UV area is {:.0}% (> 50%)", degen_share * 100.0),
            "export non-degenerate world-scaled TEXCOORD_0 UVs",
        ));
    }
    if !weighted_densities.is_empty() {
        weighted_densities.sort_by(|a, b| a.0.total_cmp(&b.0));
        let good_area: f64 = weighted_densities.iter().map(|(_, w)| *w).sum();
        let mut acc = 0.0_f64;
        let mut median = weighted_densities[0].0;
        for &(d, w) in &weighted_densities {
            acc += w;
            if acc >= good_area * 0.5 {
                median = d;
                break;
            }
        }
        if (median - target_density).abs() > target_density * 0.10 {
            faults.push(Fault::new(
                format!(
                    "median UV density {median:.2} uv/m differs from 1/tileSizeM ({target_density:.2} uv/m, tol +/-10%)"
                ),
                format!("scale TEXCOORD_0 to match tileSizeM={tile_size_m:.2} m"),
            ));
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_palette(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    if Rgba::parse(&style.look.ground).is_err() {
        return Finding::Faults(vec![Fault::new(
            format!("invalid look.ground {:?}", style.look.ground),
            "supply a valid hex sRGB colour for ground",
        )]);
    }
    let Ok(ink) = Rgba::parse(&style.look.ink) else {
        return Finding::Faults(vec![Fault::new(
            format!("invalid look.ink {:?}", style.look.ink),
            "supply a valid hex sRGB colour for ink",
        )]);
    };
    let meshes = glb.world_meshes();
    let Some(floor) = meshes
        .iter()
        .find(|m| m.role_tag.as_deref() == Some("floor"))
    else {
        return Finding::unproven("GLB scene lacks a floor mesh to measure look.ground/polarity");
    };
    let Some(floor_mat_idx) = floor.material else {
        return Finding::unproven("GLB floor mesh lacks a PBR material");
    };
    let Some([lr, lg, lb, _]) = glb
        .materials
        .get(floor_mat_idx)
        .and_then(|m| m.base_color_factor)
    else {
        return Finding::unproven("GLB floor material lacks baseColorFactor");
    };

    let mut faults = Vec::new();
    let got_r = (linear_to_srgb(lr.clamp(0.0, 1.0)) * 255.0).round() as u8;
    let got_g = (linear_to_srgb(lg.clamp(0.0, 1.0)) * 255.0).round() as u8;
    let got_b = (linear_to_srgb(lb.clamp(0.0, 1.0)) * 255.0).round() as u8;
    let floor_rgba = Rgba {
        r: got_r,
        g: got_g,
        b: got_b,
        a: 255,
    };
    if let Some(note) = polarity_fault(style, floor_rgba, ink) {
        faults.push(Fault::new(
            note,
            "export a ground material on the side the polarity names",
        ));
    }
    if let Some(f) = check_material_srgb(&glb, floor_mat_idx, &style.look.ground, "scene ground") {
        faults.push(f);
    }

    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_look_object_role(
    made: &Made,
    style: &ResolvedSceneStyle,
    accent_role: bool,
    target_hex: &str,
    label: &str,
) -> Finding {
    if style.rough {
        return Finding::unproven(format!(
            "rough blockout version: {label} colour check deferred"
        ));
    }
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let Some(plan) = parsed_plan(made) else {
        return Finding::unproven(format!("scene plan unavailable for {label} colour check"));
    };
    let role_objects: Vec<_> = plan
        .objects
        .iter()
        .filter(|o| o.accent == accent_role && o.colour == target_hex)
        .collect();
    if role_objects.is_empty() {
        return Finding::unproven(format!("no planned objects use {label} ({target_hex})"));
    }
    let meshes = glb.world_meshes();
    let mut checked = 0usize;
    let mut faults = Vec::new();
    for obj in role_objects {
        let Some(m) = meshes.iter().find(|m| m.name == obj.id) else {
            faults.push(
                Fault::new(
                    format!(
                        "planned {label} object {:?} is missing from exported GLB",
                        obj.id
                    ),
                    "export a named node/mesh matching each planned object id",
                )
                .with_place(obj.id.clone()),
            );
            continue;
        };
        if let Some(mat_idx) = m.material {
            checked += 1;
            if let Some(f) = check_material_srgb(&glb, mat_idx, target_hex, label) {
                faults.push(f);
            }
        }
    }
    if faults.is_empty() && checked == 0 {
        return Finding::unproven(format!("exported {label} objects have no PBR materials"));
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_surface(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    check_look_object_role(made, style, false, &style.look.surface, "look.surface")
}

fn check_accent(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    check_look_object_role(made, style, true, &style.look.accent, "look.accent")
}

fn check_contrast(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    if let Err(f) = parse_glb(made) {
        return f;
    }
    let faults: Vec<Fault> = ink_faults(style)
        .into_iter()
        .map(|note| Fault::new(note, "choose an ink that stands out from what it stands on"))
        .collect();
    if !faults.is_empty() {
        return Finding::Faults(faults);
    }
    Finding::unproven(
        "pure 3D GLB scene does not render 2D HUD text contrast pairs; look.contrast-min stays open",
    )
}

/// What the described colours of a scene break among themselves.
pub fn colour_faults(style: &ResolvedSceneStyle) -> Vec<String> {
    let mut faults = ink_faults(style);
    if let (Ok(ground), Ok(ink)) = (
        Rgba::parse(&style.look.ground),
        Rgba::parse(&style.look.ink),
    ) {
        faults.extend(polarity_fault(style, ground, ink));
    }
    faults
}

/// Figures stand in ink on the ground, labels in ink on the objects. The scene shows no other pair:
/// muted text, status colours and the ink on an accent are written into its plan and are no reason
/// to give up a work nobody sees them in.
fn ink_faults(style: &ResolvedSceneStyle) -> Vec<String> {
    let look = &style.look;
    let labels = !matches!(style.cad.marking_method.as_str(), "" | "none" | "printed");
    let mut pairs = vec![("ink on ground", &look.ground)];
    if labels {
        pairs.push(("ink on surface", &look.surface));
    }
    pairs
        .into_iter()
        .filter_map(|(label, under)| {
            let (ink, on) = (Rgba::parse(&look.ink).ok()?, Rgba::parse(under).ok()?);
            let ratio = contrast(ink, on);
            (ratio + 0.05 < look.contrast_min).then(|| {
                format!(
                    "{label} ({} on {under}) contrast {ratio:.2}:1 < {:.2}:1",
                    look.ink, look.contrast_min
                )
            })
        })
        .collect()
}

/// A dark scene has a ground darker than its ink, a light one a lighter ground.
fn polarity_fault(style: &ResolvedSceneStyle, ground: Rgba, ink: Rgba) -> Option<String> {
    let (ground, ink) = (ground.luminance(), ink.luminance());
    match style.look.polarity.as_str() {
        "dark" if ground >= ink => Some(format!(
            "dark polarity requires a ground luminance ({ground:.3}) < ink luminance ({ink:.3})"
        )),
        "light" if ground <= ink => Some(format!(
            "light polarity requires a ground luminance ({ground:.3}) > ink luminance ({ink:.3})"
        )),
        _ => None,
    }
}

fn check_brand_text(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    if style.brand.display_name.is_none()
        && style.brand.slogan.is_none()
        && style.brand.short_name.is_none()
    {
        return Finding::unproven("no brand text fields ordered");
    }
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let Some(brand_meta) = glb.root.pointer("/asset/extras/brand") else {
        return Finding::unproven("GLB asset.extras.brand metadata not exported by engine");
    };
    let mut faults = Vec::new();
    for (field, want) in [
        ("displayName", style.brand.display_name.as_deref()),
        ("slogan", style.brand.slogan.as_deref()),
        ("shortName", style.brand.short_name.as_deref()),
    ] {
        let Some(want) = want else { continue };
        match brand_meta.get(field).and_then(|v| v.as_str()) {
            Some(got) if got == want => {}
            Some(got) => faults.push(Fault::new(
                format!("brand.{field} {got:?} does not match ordered {want:?}"),
                format!("emit exact verbatim brand.{field} {want:?}"),
            )),
            None => faults.push(Fault::new(
                format!("brand.{field} {want:?} missing from GLB brand metadata"),
                format!("include brand.{field} in asset.extras.brand"),
            )),
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_loop(made: &Made, style: &ResolvedSceneStyle) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    if glb.animations.is_empty() {
        return Finding::unproven("GLB scene has no animation tracks");
    }
    if style.motion.r#loop != "loop" {
        return Finding::unproven(format!(
            "motion.loop = {:?} playback behavior is not verified statically from GLB keyframes",
            style.motion.r#loop
        ));
    }
    let mut checked = 0usize;
    let mut faults = Vec::new();
    for anim in &glb.animations {
        for ch in anim {
            let dim = ch.sampler.value_dim;
            let n = ch.sampler.times.len();
            if n < 2 || ch.sampler.values.len() < n * dim {
                continue;
            }
            checked += 1;
            let first = &ch.sampler.values[..dim];
            let last = &ch.sampler.values[(n - 1) * dim..n * dim];
            let direct_diff = first
                .iter()
                .zip(last.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            let diff = if ch.path == "rotation" && dim == 4 {
                // Antipodal unit quaternions q and -q represent the same 3D orientation.
                let neg_diff = first
                    .iter()
                    .zip(last.iter())
                    .map(|(a, b)| (a + b).abs())
                    .fold(0.0_f32, f32::max);
                direct_diff.min(neg_diff)
            } else {
                direct_diff
            };
            if diff > 1e-2 {
                faults.push(Fault::new(
                    format!(
                        "looping channel on node {} ({}) end keyframe differs from start by {diff:.3}",
                        ch.target_node, ch.path
                    ),
                    "match start and end keyframes for seamless motion.loop = \"loop\"",
                ));
            }
        }
    }
    if faults.is_empty() && checked == 0 {
        return Finding::unproven("no animation channels with >= 2 keyframes to verify loop");
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn check_lights(made: &Made, make: &Make<'_>) -> Finding {
    let glb = match parse_glb(made) {
        Ok(g) => g,
        Err(f) => return f,
    };
    let mut faults = Vec::new();
    for m in glb.world_meshes() {
        if m.emissive_allowed {
            continue;
        }
        if let Some(mat_idx) = m.material
            && let Some(mat) = glb.materials.get(mat_idx)
            && let Some([er, eg, eb]) = mat.emissive_factor
            && (er > 1e-4 || eg > 1e-4 || eb > 1e-4)
        {
            faults.push(
                Fault::new(
                    format!(
                        "non-emitter mesh {:?} has non-zero emissiveFactor [{er:.2}, {eg:.2}, {eb:.2}]",
                        m.name
                    ),
                    "zero emissiveFactor on non-light meshes or mark object emissive: true",
                )
                .with_place(m.name.clone()),
            );
        }
    }
    if !make.order.rough
        && let Some(plan) = parsed_plan(made)
    {
        if plan.lights.is_empty() && !glb.has_punctual_lights {
            faults.push(Fault::new(
                "finished scene has no physical lights",
                "configure at least one directional, point, spot, or ambient light",
            ));
        } else {
            let needs_punctual = plan.lights.iter().any(|l| {
                matches!(
                    l.kind,
                    crate::brief::LightKind::Directional
                        | crate::brief::LightKind::Point
                        | crate::brief::LightKind::Spot
                )
            });
            if needs_punctual && !glb.has_punctual_lights {
                faults.push(Fault::new(
                    "finished scene declares directional/point/spot lights but GLB lacks KHR_lights_punctual",
                    "export scene light emitters in KHR_lights_punctual extension",
                ));
            } else if faults.is_empty() && !needs_punctual && !glb.has_punctual_lights {
                return Finding::unproven(
                    "scene declares only ambient lighting without KHR_lights_punctual emitters",
                );
            }
        }
    }
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}
