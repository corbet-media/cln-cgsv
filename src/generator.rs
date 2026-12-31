//! The `cgsv` implementation of `cgs::kit::Generator`.

use std::collections::BTreeMap;

use cgs::descriptions::Uses;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Styles,
};
use cgs::tools::ToolCatalog;
use cgs::{CONTRACT, Refusal, Result};
use cgs_design::LeftOut;
use serde_json::{Map, json};

use crate::brief::{self, CONTRACT_PART_KINDS, KIND, MarkRole, SceneBrief};
use crate::plan::{ToolMark, ToolResult};
use crate::style::ResolvedSceneStyle;
use crate::{checks, plan};
use cgs::process::TempDir;

pub const USES_TOML: &str = include_str!("../uses.toml");
pub const MISTAKES_MD: &str = include_str!("../skill/mistakes.md");
pub const TOOLS_DEFAULT_TOML: &str = include_str!("../tools/default.toml");
pub const GLTF_TOOL_TOML: &str = include_str!("../tools/gltf/tool.toml");

/// Colours that cannot be kept together, the most important first; what is in the way of the rest
/// is left out and told.
const GIVES_WAY: &[&str] = &[
    "look.polarity",
    "look.ground",
    "look.ink",
    "brand.polarity",
    "brand.ground",
    "brand.ink",
    "look.surface",
    "look.contrast-min",
];

/// Virtual worlds, VR, AR, and hologram scene generator (`virtual.scene`) backed by `cgs::tools::ToolsPort`.
#[derive(Clone, Copy, Debug, Default)]
pub struct VirtualScene;

impl VirtualScene {
    pub fn new() -> Self {
        Self
    }
}

impl Generator for VirtualScene {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: CONTRACT,
            letter: "v".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND.to_owned(),
                brief: brief::schema_for(KIND).expect("valid virtual.scene brief schema"),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: CONTRACT_PART_KINDS
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
                marks: vec![
                    MarkDecl::new("object", MarkKind::Place),
                    MarkDecl::new("place", MarkKind::Place),
                ],
                rough: true,
            }],
            checks: checks::declared(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn tools(&self) -> Result<Option<ToolCatalog>> {
        ToolCatalog::from_texts(TOOLS_DEFAULT_TOML, &[("gltf", GLTF_TOOL_TOML)]).map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all()
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        if make.order.kind != KIND {
            return Err(Refusal::invalid(format!(
                "cgsv makes no kind {:?}",
                make.order.kind
            )));
        }
        let tool = make.tool.ok_or_else(|| {
            Refusal::unavailable("virtual scene generation requires a configured tool in tools/")
        })?;

        let brief = SceneBrief::from_map(&make.order.brief, make.order.rough)?;
        let rights = brief.rights.to_cgs_rights();
        let (mut style, left) = LeftOut::make(
            make.entries,
            GIVES_WAY,
            |entries| {
                Ok(ResolvedSceneStyle::resolve_for_tool(
                    entries,
                    make.person_words,
                    make.order.rough,
                    Some(tool.spec()),
                    make.design.usual(),
                ))
            },
            |style, _| checks::colour_faults(style),
        )?;
        left.tell(make.entries, &mut style.not_followed);

        let work = TempDir::new("work")?;
        let compiled = plan::compile(make, &style, work.path())?;
        let built = tool.build(&compiled.plan, work.path())?;
        let result: ToolResult = built.parse_result()?;
        let scene_bytes = built.read_file(&result.scene_path)?;

        let mut marks: Vec<Mark> = compiled
            .plan
            .requested_marks
            .iter()
            .map(requested_mark_to_cgs)
            .collect();
        for tm in &result.marks {
            let converted = tool_mark_to_cgs(tm);
            if let Some(existing) = marks
                .iter_mut()
                .find(|m| m.id == converted.id && m.kind == converted.kind)
            {
                *existing = converted;
            } else {
                marks.push(converted);
            }
        }

        let tone_lang = style
            .tone
            .language_tag
            .as_ref()
            .and_then(|s| s.as_value())
            .cloned();
        let lang = make
            .order
            .language
            .clone()
            .or_else(|| tone_lang.clone())
            .unwrap_or_else(|| "und".to_owned());
        let mut used_fields = style.used_fields;
        let mut not_followed = style.not_followed;
        if let Some(order_lang) = &make.order.language
            && let Some(tag) = &tone_lang
            && !order_lang.eq_ignore_ascii_case(tag)
        {
            if let Some(tone_used) = used_fields.get_mut("tone") {
                tone_used.retain(|f| f != "language-tag");
                if tone_used.is_empty() {
                    used_fields.remove("tone");
                }
            }
            not_followed.push(cgs::descriptions::MadeNotFollowed {
                category: "tone".to_owned(),
                field: "language-tag".to_owned(),
                value: json!(tag),
                reason: format!("overridden by explicit order.language ({order_lang:?})"),
            });
        }
        // Apply tool.uses.less_far after all category/order overrides so used_fields and
        // not_followed never contradict the tool's declared scope.
        for key in tool.spec().uses.less_far.keys() {
            if let Some((cat, field)) = key.split_once('.') {
                if let Some(fields) = used_fields.get_mut(cat) {
                    fields.retain(|f| f != field);
                    if fields.is_empty() {
                        used_fields.remove(cat);
                    }
                }
                not_followed.retain(|nf| !(nf.category == cat && nf.field == field));
            }
        }
        let alt = match compiled.alt {
            Some(map) if !map.is_empty() => map,
            _ => BTreeMap::from([(
                lang.clone(),
                format!(
                    "{}: {} ({:.1} x {:.1} x {:.1} m)",
                    compiled.plan.title,
                    compiled.plan.summary,
                    compiled.plan.bounds_m.x,
                    compiled.plan.bounds_m.y,
                    compiled.plan.bounds_m.z
                ),
            )]),
        };

        let mut settings = Map::new();
        settings.insert("tool".to_owned(), json!(tool.facts()));
        settings.insert("rough".to_owned(), json!(make.order.rough));
        settings.insert("description".to_owned(), json!(style.description_name));
        settings.insert("parts".to_owned(), json!(compiled.plan.parts));
        settings.insert("plan".to_owned(), json!(compiled.plan));
        left.note(&mut settings);

        Ok(Made {
            outputs: vec![MadeOutput {
                role: "scene".to_owned(),
                bytes: scene_bytes,
                media_type: result.scene_media_type,
                pixels: None,
                duration_ms: None,
            }],
            alt,
            captions: Vec::new(),
            language: make.order.language.clone().or(tone_lang),
            rights,
            people: compiled.people,
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields,
            not_followed,
            // Unrun cdsq checks stay open/unproven automatically in cgs.
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks,
        })
    }
}

fn m_to_mm_i64(m: f64) -> i64 {
    (m * 1000.0).round() as i64
}

fn requested_mark_to_cgs(m: &plan::RequestedMark) -> Mark {
    Mark {
        id: m.id.clone(),
        kind: MarkKind::Place,
        position: MarkPosition::Coords(vec![
            m_to_mm_i64(m.position_m[0]),
            m_to_mm_i64(m.position_m[1]),
            m_to_mm_i64(m.position_m[2]),
        ]),
        length: m.length_m.map(|l| (l.max(0.0) * 1000.0).round() as u64),
        words: m.words.clone(),
    }
}

fn tool_mark_to_cgs(m: &ToolMark) -> Mark {
    let prefix = match m.role {
        MarkRole::Object => "object:",
        MarkRole::Place => "place:",
    };
    let id = if m.id == "object" || m.id == "place" || m.id.starts_with(prefix) {
        m.id.clone()
    } else {
        format!("{prefix}{}", m.id)
    };
    Mark {
        id,
        kind: MarkKind::Place,
        position: MarkPosition::Coords(vec![
            m_to_mm_i64(m.position_m[0]),
            m_to_mm_i64(m.position_m[1]),
            m_to_mm_i64(m.position_m[2]),
        ]),
        length: m.length_m.map(|l| (l.max(0.0) * 1000.0).round() as u64),
        words: m.words.clone(),
    }
}
