//! Resolved `cds` descriptions (`brand`, `face`, `motion`, `cad`, `look`, `tone`) and
//! `"cgsv-neutral-light"` built-in default. Person's verbatim words always win over derived fields.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use cgs::descriptions::{EntryView, MadeNotFollowed, Uses};
use cgs::door::Usual;
use cgs::noun::PersonNote;
use cgs::tools::ToolSpec;
use cgs_colour::{Rgba, contrast};
pub use cgs_tone::{HeadingCase, Tone, ToneSetting, WordSwap};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::usual;

pub const NEUTRAL_DESCRIPTION: &str = "cgsv-neutral-light";

fn base_tone_fields() -> &'static BTreeSet<String> {
    static FIELDS: OnceLock<BTreeSet<String>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        let uses =
            Uses::from_toml(crate::generator::USES_TOML).expect("uses.toml must parse cleanly");
        uses.category
            .get("tone")
            .map(|cat| cat.keys().cloned().collect())
            .unwrap_or_default()
    })
}

fn tone_fields_for_tool(tool: Option<&ToolSpec>) -> BTreeSet<String> {
    let mut fields = base_tone_fields().clone();
    if let Some(spec) = tool {
        for key in spec.uses.further.keys() {
            if let Some(f) = key.strip_prefix("tone.") {
                fields.insert(f.to_owned());
            }
        }
    }
    fields
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub accent: Option<String>,
    pub ground: Option<String>,
    pub ink: Option<String>,
    pub palette: Vec<String>,
    pub accent_discipline: Option<String>,
    pub polarity: Option<String>,
    pub mark_form: Option<String>,
    pub mark_rendering: Option<String>,
    pub mark_frame: Option<String>,
    pub mark_variants: Vec<String>,
    pub mark_colour_modes: Vec<String>,
    pub clear_space: Option<f64>,
    pub min_size_px: Option<f64>,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub display_name: Option<String>,
    pub slogan: Option<String>,
    pub short_name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub age: Option<f64>,
    pub presentation: Option<String>,
    pub skin_tone: Option<String>,
    pub skin_undertone: Option<String>,
    pub face_shape: Option<String>,
    pub proportions: Vec<String>,
    pub build: Option<String>,
    pub eye_colour: Option<String>,
    pub hairline: Option<String>,
    pub hair_colour: Option<String>,
    pub hair_texture: Option<String>,
    pub hair_style: Option<String>,
    pub eye_shape: Vec<String>,
    pub eyebrows: Option<String>,
    pub nose: Vec<String>,
    pub lips: Vec<String>,
    pub cheekbones: Vec<String>,
    pub jawline: Vec<String>,
    pub chin: Vec<String>,
    pub facial_hair: Vec<String>,
    pub skin_texture: Vec<String>,
    pub facial_lines: Vec<String>,
    pub distinguishing_marks: Vec<String>,
    pub cosmetics: Option<String>,
    pub expression: Option<String>,
    pub eyelids: Option<String>,
    pub mouth_state: Option<String>,
    pub gaze: Option<String>,
    pub head_yaw: Option<String>,
    pub eyewear: Option<String>,
    pub headwear: Option<String>,
    pub attire: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub move_duration_ms: Option<[f64; 2]>,
    pub motion_pace: String,
    pub time_scale: String,
    pub easing: String,
    pub stillness: String,
    pub weight: String,
    pub path: Vec<String>,
    pub overshoot: String,
    pub anticipation: String,
    pub squash_stretch: String,
    pub stagger_ms: f64,
    pub r#loop: String,
    pub secondary_motion: Vec<String>,
    pub interruptibility: Option<String>,
    pub audio_sync: String,
    pub camera_move: Vec<String>,
    pub camera_pace: String,
    pub steadiness: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CadParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub silhouette: String,
    pub edge_treatment: String,
    pub edge_size_mm: f64,
    pub structure: String,
    pub seam_treatment: Option<String>,
    pub material: String,
    pub finish: Vec<String>,
    pub roughness: f64,
    pub colour: Option<String>,
    pub opacity: String,
    pub look_ref: Option<String>,
    pub assembly: String,
    pub fasteners: Vec<String>,
    pub fastener_visibility: Option<String>,
    pub clearance_mm: Option<f64>,
    pub moving_clearance_mm: Option<f64>,
    pub marking_method: String,
    pub marking_depth_mm: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookParams {
    pub brand: Option<String>,
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub polarity: String,
    pub ground: String,
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    pub accent: String,
    pub accent_ink: String,
    pub border: String,
    pub palette: Vec<String>,
    pub info: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub contrast_min: f64,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub type_base_px: f64,
    pub type_ratio: f64,
    pub type_steps_px: Option<Vec<f64>>,
    pub weight_display: f64,
    pub weight_body: f64,
    pub line_height: f64,
    pub line_height_display: f64,
    pub tracking_display_em: f64,
    pub radius_px: f64,
    pub border_width_px: f64,
    pub border_style: String,
    pub pattern: String,
    pub elevation: String,
    pub shadow: Option<String>,
    pub space_base_px: f64,
    pub space_steps: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordsOverride {
    pub category: String,
    pub field: String,
    pub was: Value,
    pub words_win: String,
}

#[derive(Clone, Debug)]
pub struct ResolvedSceneStyle {
    pub description_name: String,
    pub rough: bool,
    pub brand: BrandParams,
    pub face: FaceParams,
    pub motion: MotionParams,
    pub cad: CadParams,
    pub look: LookParams,
    pub tone: Tone,
    pub has_look_entry: bool,
    pub has_brand_entry: bool,
    pub has_explicit_cad_colour: bool,
    pub person_words: Vec<String>,
    pub words_overrides: Vec<WordsOverride>,
    pub entry_words: BTreeMap<String, Vec<String>>,
    pub entry_examples: BTreeMap<String, Vec<String>>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
    usual_looks: UsualLooks,
    pub pinned_look_fields: BTreeSet<&'static str>,
}

/// The look that counts on a light and on a dark ground when nobody describes one.
#[derive(Clone, Debug, Default)]
struct UsualLooks {
    light: LookParams,
    dark: LookParams,
}

impl UsualLooks {
    fn on(&self, polarity: &str) -> &LookParams {
        if polarity == "dark" {
            &self.dark
        } else {
            &self.light
        }
    }
}

impl ResolvedSceneStyle {
    /// Where every order starts: what `cds` calls usual, read by the code that reads a described
    /// entry, first from this generator's copy and then from the door's answer. Returns light or
    /// dark, whichever is usual.
    fn start_from(&mut self, door: &Usual) -> &'static str {
        let said = (
            std::mem::take(&mut self.used_fields),
            std::mem::take(&mut self.not_followed),
        );
        let mut polarity = "light";
        for usual in [usual::copy(), door] {
            for (dark, mut entry) in [
                (false, usual.entry("look")),
                (true, usual.entry_on_dark("look")),
            ] {
                // The ground is chosen later, when it is known what the order says.
                match entry.value("polarity").and_then(Value::as_str) {
                    Some("light") => polarity = "light",
                    Some("dark") => polarity = "dark",
                    _ => {}
                }
                entry.fields.retain(|f| f.id != "polarity");
                self.look = if dark {
                    self.usual_looks.dark.clone()
                } else {
                    self.usual_looks.light.clone()
                };
                self.apply_look(&entry, false);
                if dark {
                    self.usual_looks.dark = self.look.clone();
                } else {
                    self.usual_looks.light = self.look.clone();
                }
            }
            self.apply_cad(&usual.entry("cad"));
            self.apply_motion(&usual.entry("motion"));
        }
        self.usual_looks.light.polarity = "light".to_owned();
        self.usual_looks.dark.polarity = "dark".to_owned();
        // Nobody asked for any of it, so nothing of it is followed or pinned.
        self.pinned_look_fields.clear();
        self.has_explicit_cad_colour = false;
        (self.used_fields, self.not_followed) = said;
        polarity
    }

    /// A light or a dark ground with its usual surfaces, inks and lines.
    fn set_polarity(&mut self, polarity: &str) {
        let usual = self.usual_looks.on(polarity).clone();
        self.look.polarity = usual.polarity;
        self.look.ground = usual.ground;
        self.look.surface = usual.surface;
        self.look.surface_alt = usual.surface_alt;
        self.look.ink = usual.ink;
        self.look.ink_muted = usual.ink_muted;
        self.look.border = usual.border;
    }

    pub fn resolve(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
    ) -> Self {
        Self::resolve_for_tool(entries, person_words, rough, None, usual::copy())
    }

    pub fn resolve_for_tool(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
        tool: Option<&ToolSpec>,
        usual: &Usual,
    ) -> Self {
        let mut used_fields: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut not_followed: Vec<MadeNotFollowed> = Vec::new();
        let allowed_tone = tone_fields_for_tool(tool);
        let tone = if let Some(tone_entry) = entries.get("tone") {
            let inputs = tone_entry
                .fields
                .iter()
                .filter(|f| allowed_tone.contains(&f.id))
                .map(|f| cgs_tone::FieldInput {
                    id: &f.id,
                    value: f.value.as_ref(),
                    example: f.example.as_ref().map(|ex| cgs_tone::ExampleWordsRef {
                        id: &ex.id,
                        level: &ex.level,
                        note: &ex.note,
                    }),
                });
            let read = Tone::read(inputs);
            for nf in read.not_followed {
                not_followed.push(MadeNotFollowed {
                    category: "tone".to_owned(),
                    field: nf.field,
                    value: nf.value,
                    reason: nf.reason,
                });
            }
            if !read.used_fields.is_empty() {
                used_fields.insert("tone".to_owned(), read.used_fields);
            }
            read.tone
        } else {
            Tone::default()
        };

        let mut s = Self {
            description_name: if entries.is_empty() {
                NEUTRAL_DESCRIPTION.to_owned()
            } else {
                entries
                    .values()
                    .map(|e| format!("{}:{}", e.category, e.resolved))
                    .collect::<Vec<_>>()
                    .join(" + ")
            },
            rough,
            brand: BrandParams::default(),
            face: FaceParams::default(),
            motion: MotionParams::default(),
            cad: CadParams::default(),
            look: LookParams::default(),
            tone,
            has_look_entry: false,
            has_brand_entry: false,
            has_explicit_cad_colour: false,
            person_words: person_words.iter().map(|n| n.text.clone()).collect(),
            words_overrides: Vec::new(),
            entry_words: BTreeMap::new(),
            entry_examples: BTreeMap::new(),
            used_fields,
            not_followed,
            pinned_look_fields: BTreeSet::new(),
            usual_looks: UsualLooks::default(),
        };
        let usual_polarity = s.start_from(usual);

        for (cat, entry) in entries {
            let ws: Vec<String> = entry
                .words
                .iter()
                .map(|w| w.text.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect();
            if !ws.is_empty() {
                s.entry_words.insert(cat.clone(), ws);
            }
            let exs: Vec<String> = entry
                .examples
                .iter()
                .map(|e| format!("{} ({})", e.id, e.note))
                .collect();
            if !exs.is_empty() {
                s.entry_examples.insert(cat.clone(), exs);
            }
        }

        // Seed polarity defaults once BEFORE applying explicit brand/look colours so direct look
        // and its referenced brand beat `cad.look` without polarity defaults overwriting tokens.
        let target_polarity = entries
            .get("look")
            .and_then(|e| e.value("polarity").and_then(Value::as_str).map(str::trim))
            .filter(|p| matches!(*p, "light" | "dark"))
            .or_else(|| {
                entries
                    .get("brand")
                    .and_then(|b| b.value("polarity").and_then(Value::as_str).map(str::trim))
                    .filter(|p| matches!(*p, "light" | "dark"))
            })
            .or_else(|| {
                entries
                    .get("look")
                    .and_then(|l| find_ref(l, "brand"))
                    .and_then(|b| b.value("polarity").and_then(Value::as_str).map(str::trim))
                    .filter(|p| matches!(*p, "light" | "dark"))
            })
            .or_else(|| {
                entries
                    .get("cad")
                    .and_then(|c| find_ref(c, "look"))
                    .and_then(|l| l.value("polarity").and_then(Value::as_str).map(str::trim))
                    .filter(|p| matches!(*p, "light" | "dark"))
            })
            .or_else(|| {
                entries
                    .get("cad")
                    .and_then(|c| find_ref(c, "look"))
                    .and_then(|l| find_ref(l, "brand"))
                    .and_then(|b| b.value("polarity").and_then(Value::as_str).map(str::trim))
                    .filter(|p| matches!(*p, "light" | "dark"))
            })
            // Who names only a ground means its whole side: a black one brings light ink with it.
            .or_else(|| {
                let cad_look = entries.get("cad").and_then(|c| find_ref(c, "look"));
                [entries.get("look"), entries.get("brand"), cad_look]
                    .into_iter()
                    .flatten()
                    .find_map(|entry| side_of(&parse_hex(entry.value("ground")?)?))
            })
            .unwrap_or(usual_polarity);
        s.look = s.usual_looks.on(target_polarity).clone();

        // 1. Direct brand entry (lowest precedence for look colours/faces; look overrides).
        if let Some(brand) = entries.get("brand") {
            s.has_brand_entry = true;
            s.apply_brand(brand, true);
        }

        // 2. Referenced look entry from cad.look (overridden by direct look / direct look's brand;
        //    skip applying an opposite-polarity cad.look when direct look / brand already chose another).
        if let Some(cad_entry) = entries.get("cad")
            && let Some(ref_look) = find_ref(cad_entry, "look")
        {
            let cad_look_pol = ref_look
                .value("polarity")
                .and_then(Value::as_str)
                .map(str::trim);
            if cad_look_pol.is_none_or(|p| p == target_polarity) {
                if let Some(ref_brand) = find_ref(ref_look, "brand")
                    && !s.has_brand_entry
                {
                    s.apply_brand(ref_brand, false);
                }
                s.apply_look(ref_look, false);
            }
        }

        // 3. Direct look entry (and its referenced brand if no direct brand entry; direct look
        //    and its referenced brand override cad.look).
        if let Some(look_entry) = entries.get("look") {
            s.has_look_entry = true;
            s.pinned_look_fields.clear();
            if let Some(ref_brand) = find_ref(look_entry, "brand")
                && !s.has_brand_entry
            {
                s.brand.polarity = None;
                s.apply_brand(ref_brand, false);
            }
            s.apply_look(look_entry, true);
        }

        // 4. CAD, motion, and face entries.
        if let Some(cad_entry) = entries.get("cad") {
            s.apply_cad(cad_entry);
        }
        if let Some(motion_entry) = entries.get("motion") {
            s.apply_motion(motion_entry);
        }
        if let Some(face_entry) = entries.get("face") {
            s.apply_face(face_entry);
        }

        // 5. Person's verbatim words ALWAYS win over derived fields.
        s.apply_person_words(person_words);

        // 6. Rough simplification preserves marks/layout while flattening expensive material detail.
        if rough {
            s.look.elevation = "flat".to_owned();
            s.look.shadow = None;
            s.look.pattern = "none".to_owned();
        }

        s
    }

    /// Primary body colour for scene objects: `cad.colour` -> `look.surface`.
    pub fn object_body_colour(&self) -> &str {
        self.cad
            .colour
            .as_deref()
            .unwrap_or(self.look.surface.as_str())
    }

    pub fn design_json(&self) -> Value {
        json!({
            "description": self.description_name,
            "brand": self.brand,
            "face": self.face,
            "motion": self.motion,
            "cad": self.cad,
            "look": self.look,
            "tone": self.tone,
            "wordsOverrides": self.words_overrides,
            "entryWords": self.entry_words,
            "entryExamples": self.entry_examples,
        })
    }

    fn apply_brand(&mut self, entry: &EntryView, record: bool) {
        let cat = "brand";
        let mut used = Vec::new();
        let nf = &mut self.not_followed;
        let pinned = &self.pinned_look_fields;
        if let Some(v) = read_str_list(entry, cat, "character", record, nf) {
            self.brand.character = v;
            used.push("character".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "signature", record, nf) {
            self.brand.signature = Some(v);
            used.push("signature".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "never", record, nf) {
            self.brand.never = v;
            used.push("never".to_owned());
        }
        if let Some(raw) = field_val(entry, cat, "polarity", record, nf) {
            match raw.as_str().map(str::trim) {
                Some(p @ ("light" | "dark" | "substrate")) => {
                    self.brand.polarity = Some(p.to_owned());
                    used.push("polarity".to_owned());
                }
                _ if record => push_nf(
                    nf,
                    cat,
                    "polarity",
                    raw,
                    "expected light, dark, or substrate",
                ),
                _ => {}
            }
        }
        let inherit_ground_ink = self.brand.polarity.is_none()
            || self.brand.polarity.as_deref() == Some(self.look.polarity.as_str());
        if let Some(raw) = field_val(entry, cat, "ground", record, nf) {
            if let Some(hex) = parse_hex(raw) {
                self.brand.ground = Some(hex.clone());
                if !pinned.contains("ground") && inherit_ground_ink {
                    self.look.ground = hex;
                }
                used.push("ground".to_owned());
            } else if record {
                push_nf(nf, cat, "ground", raw, "expected hex sRGB colour");
            }
        }
        if let Some(raw) = field_val(entry, cat, "ink", record, nf) {
            if let Some(hex) = parse_hex(raw) {
                self.brand.ink = Some(hex.clone());
                if !pinned.contains("ink") && inherit_ground_ink {
                    self.look.ink = hex;
                }
                used.push("ink".to_owned());
            } else if record {
                push_nf(nf, cat, "ink", raw, "expected hex sRGB colour");
            }
        }
        if let Some(raw) = field_val(entry, cat, "accent", record, nf) {
            if let Some(hex) = parse_hex(raw) {
                self.brand.accent = Some(hex.clone());
                if !pinned.contains("accent") {
                    self.look.accent = hex;
                }
                used.push("accent".to_owned());
            } else if record {
                push_nf(nf, cat, "accent", raw, "expected hex sRGB colour");
            }
        }
        if let Some(raw) = field_val(entry, cat, "palette", record, nf) {
            if let Some(cols) = hex_list(raw) {
                self.brand.palette = cols.clone();
                if !pinned.contains("palette") {
                    self.look.palette = cols;
                }
                used.push("palette".to_owned());
            } else if record {
                push_nf(
                    nf,
                    cat,
                    "palette",
                    raw,
                    "expected non-empty list of hex sRGB colours",
                );
            }
        }
        if let Some(v) = read_str(entry, cat, "accent-discipline", record, nf) {
            self.brand.accent_discipline = Some(v);
            used.push("accent-discipline".to_owned());
        }
        for (field, slot) in [
            ("mark-form", &mut self.brand.mark_form),
            ("mark-rendering", &mut self.brand.mark_rendering),
            ("mark-frame", &mut self.brand.mark_frame),
        ] {
            if let Some(v) = read_str(entry, cat, field, record, nf) {
                *slot = Some(v);
                used.push(field.to_owned());
            }
        }
        if let Some(v) = read_str_list(entry, cat, "mark-variants", record, nf) {
            self.brand.mark_variants = v;
            used.push("mark-variants".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "mark-colour-modes", record, nf) {
            self.brand.mark_colour_modes = v;
            used.push("mark-colour-modes".to_owned());
        }
        if let Some(raw) = field_val(entry, cat, "clear-space", record, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                self.brand.clear_space = Some(n);
                used.push("clear-space".to_owned());
            } else if record {
                push_nf(nf, cat, "clear-space", raw, "expected number >= 0");
            }
        }
        if let Some(raw) = field_val(entry, cat, "min-size-px", record, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 1.0) {
                self.brand.min_size_px = Some(n);
                used.push("min-size-px".to_owned());
            } else if record {
                push_nf(nf, cat, "min-size-px", raw, "expected number >= 1");
            }
        }
        if let Some(v) = read_str_list(entry, cat, "display-face", record, nf) {
            self.brand.display_face = v.clone();
            if !pinned.contains("display-face") {
                self.look.display_face = v;
            }
            used.push("display-face".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "body-face", record, nf) {
            self.brand.body_face = v.clone();
            if !pinned.contains("body-face") {
                self.look.body_face = v;
            }
            used.push("body-face".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "mono-face", record, nf) {
            self.brand.mono_face = v.clone();
            if !pinned.contains("mono-face") {
                self.look.mono_face = v;
            }
            used.push("mono-face".to_owned());
        }
        for (field, slot) in [
            ("display-name", &mut self.brand.display_name),
            ("slogan", &mut self.brand.slogan),
            ("short-name", &mut self.brand.short_name),
        ] {
            if let Some(v) = read_str(entry, cat, field, record, nf) {
                *slot = Some(v);
                used.push(field.to_owned());
            }
        }
        if record && !used.is_empty() {
            self.used_fields
                .entry(cat.to_owned())
                .or_default()
                .extend(used);
        }
    }

    fn apply_look(&mut self, entry: &EntryView, record: bool) {
        let cat = "look";
        let mut used = Vec::new();
        let nf = &mut self.not_followed;
        let pinned = &mut self.pinned_look_fields;
        if let Some(v) = read_str(entry, cat, "brand", record, nf) {
            self.look.brand = Some(v);
            used.push("brand".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "character", record, nf) {
            self.look.character = v;
            used.push("character".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "signature", record, nf) {
            self.look.signature = Some(v);
            used.push("signature".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "never", record, nf) {
            self.look.never = v;
            used.push("never".to_owned());
        }
        if let Some(p) = read_choice(entry, cat, "polarity", &["light", "dark"], record, nf) {
            self.look.polarity = p;
            pinned.insert("polarity");
            used.push("polarity".to_owned());
        }
        for (field, slot, pin) in [
            ("ground", &mut self.look.ground, "ground"),
            ("surface", &mut self.look.surface, "surface"),
            ("surface-alt", &mut self.look.surface_alt, "surface-alt"),
            ("ink", &mut self.look.ink, "ink"),
            ("ink-muted", &mut self.look.ink_muted, "ink-muted"),
            ("accent", &mut self.look.accent, "accent"),
            ("accent-ink", &mut self.look.accent_ink, "accent-ink"),
            ("border", &mut self.look.border, "border"),
            ("info", &mut self.look.info, "info"),
            ("success", &mut self.look.success, "success"),
            ("warning", &mut self.look.warning, "warning"),
            ("danger", &mut self.look.danger, "danger"),
        ] {
            if let Some(raw) = field_val(entry, cat, field, record, nf) {
                if let Some(hex) = parse_hex(raw) {
                    *slot = hex;
                    pinned.insert(pin);
                    used.push(field.to_owned());
                } else if record {
                    push_nf(nf, cat, field, raw, "expected hex sRGB colour");
                }
            }
        }
        if let Some(raw) = field_val(entry, cat, "palette", record, nf) {
            if let Some(cols) = hex_list(raw) {
                self.look.palette = cols;
                pinned.insert("palette");
                used.push("palette".to_owned());
            } else if record {
                push_nf(
                    nf,
                    cat,
                    "palette",
                    raw,
                    "expected non-empty list of hex sRGB colours",
                );
            }
        }
        if let Some(raw) = field_val(entry, cat, "contrast-min", record, nf) {
            if let Some(n) = raw
                .as_f64()
                .filter(|n| n.is_finite() && (1.0..=21.0).contains(n))
            {
                self.look.contrast_min = n;
                used.push("contrast-min".to_owned());
            } else if record {
                push_nf(nf, cat, "contrast-min", raw, "expected ratio in 1..=21");
            }
        }
        for (field, slot, pin) in [
            ("display-face", &mut self.look.display_face, "display-face"),
            ("body-face", &mut self.look.body_face, "body-face"),
            ("mono-face", &mut self.look.mono_face, "mono-face"),
        ] {
            if let Some(v) = read_str_list(entry, cat, field, record, nf) {
                *slot = v;
                pinned.insert(pin);
                used.push(field.to_owned());
            }
        }
        for (field, slot, min_v) in [
            ("type-base", &mut self.look.type_base_px, 1.0),
            ("type-ratio", &mut self.look.type_ratio, 1.0),
            ("weight-display", &mut self.look.weight_display, 1.0),
            ("weight-body", &mut self.look.weight_body, 1.0),
            ("line-height", &mut self.look.line_height, 0.1),
            (
                "line-height-display",
                &mut self.look.line_height_display,
                0.1,
            ),
            ("radius", &mut self.look.radius_px, 0.0),
            ("border-width", &mut self.look.border_width_px, 0.0),
            ("space-base", &mut self.look.space_base_px, 1.0),
        ] {
            if let Some(raw) = field_val(entry, cat, field, record, nf) {
                if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= min_v) {
                    *slot = n;
                    used.push(field.to_owned());
                } else if record {
                    push_nf(nf, cat, field, raw, format!("expected number >= {min_v}"));
                }
            }
        }
        if let Some(raw) = field_val(entry, cat, "tracking-display", record, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite()) {
                self.look.tracking_display_em = n;
                used.push("tracking-display".to_owned());
            } else if record {
                push_nf(
                    nf,
                    cat,
                    "tracking-display",
                    raw,
                    "expected finite number in em",
                );
            }
        }
        if let Some(raw) = field_val(entry, cat, "type-steps", record, nf) {
            if let Some(nums) = num_list(raw, 1.0) {
                self.look.type_steps_px = Some(nums);
                used.push("type-steps".to_owned());
            } else if record {
                push_nf(
                    nf,
                    cat,
                    "type-steps",
                    raw,
                    "expected list of positive px sizes",
                );
            }
        }
        if let Some(raw) = field_val(entry, cat, "space-steps", record, nf) {
            if let Some(nums) = num_list(raw, 0.0) {
                self.look.space_steps = Some(nums);
                used.push("space-steps".to_owned());
            } else if record {
                push_nf(
                    nf,
                    cat,
                    "space-steps",
                    raw,
                    "expected list of non-negative multipliers",
                );
            }
        }
        for (field, slot) in [
            ("border-style", &mut self.look.border_style),
            ("pattern", &mut self.look.pattern),
            ("elevation", &mut self.look.elevation),
        ] {
            if let Some(v) = read_str(entry, cat, field, record, nf) {
                *slot = v;
                used.push(field.to_owned());
            }
        }
        if let Some(v) = read_str(entry, cat, "shadow", record, nf) {
            self.look.shadow = Some(v);
            used.push("shadow".to_owned());
        }
        if record && !used.is_empty() {
            self.used_fields
                .entry(cat.to_owned())
                .or_default()
                .extend(used);
        }
    }

    fn apply_cad(&mut self, entry: &EntryView) {
        let cat = "cad";
        let mut used = Vec::new();
        let nf = &mut self.not_followed;
        if let Some(v) = read_str_list(entry, cat, "character", true, nf) {
            self.cad.character = v;
            used.push("character".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "signature", true, nf) {
            self.cad.signature = Some(v);
            used.push("signature".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "never", true, nf) {
            self.cad.never = v;
            used.push("never".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "look", true, nf) {
            self.cad.look_ref = Some(v);
            used.push("look".to_owned());
        }
        let mut material_set = false;
        for (field, slot) in [
            ("silhouette", &mut self.cad.silhouette),
            ("edge-treatment", &mut self.cad.edge_treatment),
            ("structure", &mut self.cad.structure),
            ("material", &mut self.cad.material),
            ("opacity", &mut self.cad.opacity),
            ("assembly", &mut self.cad.assembly),
            ("marking-method", &mut self.cad.marking_method),
        ] {
            if let Some(v) = read_str(entry, cat, field, true, nf) {
                if field == "material" {
                    material_set = true;
                }
                *slot = v;
                used.push(field.to_owned());
            }
        }
        if material_set && entry.value("roughness").is_none() {
            self.cad.roughness = default_roughness_for_material(&self.cad.material);
        }
        if let Some(v) = read_str(entry, cat, "seam-treatment", true, nf) {
            self.cad.seam_treatment = Some(v);
            used.push("seam-treatment".to_owned());
        }
        if let Some(v) = read_choice(
            entry,
            cat,
            "fastener-visibility",
            &["hidden", "flush", "exposed"],
            true,
            nf,
        ) {
            self.cad.fastener_visibility = Some(v);
            used.push("fastener-visibility".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "finish", true, nf) {
            self.cad.finish = v;
            used.push("finish".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "fasteners", true, nf) {
            self.cad.fasteners = v;
            used.push("fasteners".to_owned());
        }
        if let Some(raw) = field_val(entry, cat, "edge-size", true, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                self.cad.edge_size_mm = n;
                used.push("edge-size".to_owned());
            } else {
                push_nf(nf, cat, "edge-size", raw, "expected number >= 0 in mm");
            }
        }
        if let Some(raw) = field_val(entry, cat, "roughness", true, nf) {
            if let Some(n) = raw
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=1.0).contains(n))
            {
                self.cad.roughness = n;
                used.push("roughness".to_owned());
            } else {
                push_nf(
                    nf,
                    cat,
                    "roughness",
                    raw,
                    "expected roughness factor in 0.0..=1.0",
                );
            }
        }
        if let Some(raw) = field_val(entry, cat, "colour", true, nf) {
            if let Some(hex) = parse_hex(raw) {
                self.cad.colour = Some(hex);
                self.has_explicit_cad_colour = true;
                used.push("colour".to_owned());
            } else {
                push_nf(nf, cat, "colour", raw, "expected hex sRGB colour");
            }
        }
        if let Some(raw) = field_val(entry, cat, "clearance", true, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite()) {
                self.cad.clearance_mm = Some(n);
                used.push("clearance".to_owned());
            } else {
                push_nf(nf, cat, "clearance", raw, "expected finite number in mm");
            }
        }
        if let Some(raw) = field_val(entry, cat, "moving-clearance", true, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                self.cad.moving_clearance_mm = Some(n);
                used.push("moving-clearance".to_owned());
            } else {
                push_nf(
                    nf,
                    cat,
                    "moving-clearance",
                    raw,
                    "expected number >= 0 in mm",
                );
            }
        }
        if let Some(raw) = field_val(entry, cat, "marking-depth", true, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                self.cad.marking_depth_mm = Some(n);
                used.push("marking-depth".to_owned());
            } else {
                push_nf(nf, cat, "marking-depth", raw, "expected number >= 0 in mm");
            }
        }
        if !used.is_empty() {
            self.used_fields
                .entry(cat.to_owned())
                .or_default()
                .extend(used);
        }
    }

    fn apply_motion(&mut self, entry: &EntryView) {
        let cat = "motion";
        let mut used = Vec::new();
        let nf = &mut self.not_followed;
        if let Some(v) = read_str_list(entry, cat, "character", true, nf) {
            self.motion.character = v;
            used.push("character".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "signature", true, nf) {
            self.motion.signature = Some(v);
            used.push("signature".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "never", true, nf) {
            self.motion.never = v;
            used.push("never".to_owned());
        }
        if let Some(raw) = field_val(entry, cat, "move-duration", true, nf) {
            if let Some(arr) = raw.as_array()
                && arr.len() == 2
                && let (Some(a), Some(b)) = (arr[0].as_f64(), arr[1].as_f64())
                && a.is_finite()
                && b.is_finite()
                && a >= 0.0
                && a <= b
            {
                self.motion.move_duration_ms = Some([a, b]);
                used.push("move-duration".to_owned());
            } else {
                push_nf(
                    nf,
                    cat,
                    "move-duration",
                    raw,
                    "expected [min_ms, max_ms] with 0 <= min <= max",
                );
            }
        }
        for (field, slot) in [
            ("motion-pace", &mut self.motion.motion_pace),
            ("time-scale", &mut self.motion.time_scale),
            ("easing", &mut self.motion.easing),
            ("overshoot", &mut self.motion.overshoot),
            ("loop", &mut self.motion.r#loop),
            ("audio-sync", &mut self.motion.audio_sync),
            ("steadiness", &mut self.motion.steadiness),
        ] {
            if let Some(v) = read_str(entry, cat, field, true, nf) {
                *slot = v;
                used.push(field.to_owned());
            }
        }
        for (field, allowed, slot) in [
            (
                "stillness",
                &["none", "brief", "measured", "dominant"][..],
                &mut self.motion.stillness,
            ),
            (
                "weight",
                &["light", "balanced", "heavy"][..],
                &mut self.motion.weight,
            ),
            (
                "anticipation",
                &["none", "subtle", "pronounced"][..],
                &mut self.motion.anticipation,
            ),
            (
                "squash-stretch",
                &["none", "subtle", "expressive"][..],
                &mut self.motion.squash_stretch,
            ),
            (
                "camera-pace",
                &["creep", "slow", "measured", "brisk", "whip"][..],
                &mut self.motion.camera_pace,
            ),
        ] {
            if let Some(v) = read_choice(entry, cat, field, allowed, true, nf) {
                *slot = v;
                used.push(field.to_owned());
            }
        }
        if let Some(v) = read_str(entry, cat, "interruptibility", true, nf) {
            self.motion.interruptibility = Some(v);
            used.push("interruptibility".to_owned());
        }
        for (field, slot) in [
            ("path", &mut self.motion.path),
            ("secondary-motion", &mut self.motion.secondary_motion),
            ("camera-move", &mut self.motion.camera_move),
        ] {
            if let Some(v) = read_str_list(entry, cat, field, true, nf) {
                *slot = v;
                used.push(field.to_owned());
            }
        }
        if let Some(raw) = field_val(entry, cat, "stagger", true, nf) {
            if let Some(n) = raw.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                self.motion.stagger_ms = n;
                used.push("stagger".to_owned());
            } else {
                push_nf(nf, cat, "stagger", raw, "expected number >= 0 in ms");
            }
        }
        if !used.is_empty() {
            self.used_fields
                .entry(cat.to_owned())
                .or_default()
                .extend(used);
        }
    }

    fn apply_face(&mut self, entry: &EntryView) {
        let cat = "face";
        let mut used = Vec::new();
        let nf = &mut self.not_followed;
        if let Some(v) = read_str_list(entry, cat, "character", true, nf) {
            self.face.character = v;
            used.push("character".to_owned());
        }
        if let Some(v) = read_str(entry, cat, "signature", true, nf) {
            self.face.signature = Some(v);
            used.push("signature".to_owned());
        }
        if let Some(v) = read_str_list(entry, cat, "never", true, nf) {
            self.face.never = v;
            used.push("never".to_owned());
        }
        if let Some(raw) = field_val(entry, cat, "age", true, nf) {
            if let Some(n) = raw
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=120.0).contains(n))
            {
                self.face.age = Some(n);
                used.push("age".to_owned());
            } else {
                push_nf(nf, cat, "age", raw, "expected age in 0..=120 years");
            }
        }
        for (field, slot) in [
            ("presentation", &mut self.face.presentation),
            ("skin-tone", &mut self.face.skin_tone),
            ("skin-undertone", &mut self.face.skin_undertone),
            ("face-shape", &mut self.face.face_shape),
            ("build", &mut self.face.build),
            ("eye-colour", &mut self.face.eye_colour),
            ("hairline", &mut self.face.hairline),
            ("eyebrows", &mut self.face.eyebrows),
            ("cosmetics", &mut self.face.cosmetics),
            ("expression", &mut self.face.expression),
            ("eyewear", &mut self.face.eyewear),
            ("headwear", &mut self.face.headwear),
            ("attire", &mut self.face.attire),
        ] {
            if let Some(v) = read_str(entry, cat, field, true, nf) {
                *slot = Some(v);
                used.push(field.to_owned());
            }
        }
        for (field, allowed, slot) in [
            (
                "eyelids",
                &["wide", "open", "relaxed", "squinting", "closed"][..],
                &mut self.face.eyelids,
            ),
            (
                "mouth-state",
                &["closed", "parted", "open", "smiling-closed", "smiling-open"][..],
                &mut self.face.mouth_state,
            ),
            (
                "gaze",
                &["camera", "left", "right", "up", "down"][..],
                &mut self.face.gaze,
            ),
            (
                "head-yaw",
                &[
                    "frontal",
                    "slight-left",
                    "slight-right",
                    "three-quarter-left",
                    "three-quarter-right",
                    "profile-left",
                    "profile-right",
                ][..],
                &mut self.face.head_yaw,
            ),
        ] {
            if let Some(v) = read_choice(entry, cat, field, allowed, true, nf) {
                *slot = Some(v);
                used.push(field.to_owned());
            }
        }
        let is_bald = self.face.hairline.as_deref() == Some("bald");
        for (field, slot) in [
            ("hair-colour", &mut self.face.hair_colour),
            ("hair-texture", &mut self.face.hair_texture),
            ("hair-style", &mut self.face.hair_style),
        ] {
            if let Some(raw) = field_val(entry, cat, field, true, nf) {
                if is_bald {
                    push_nf(
                        nf,
                        cat,
                        field,
                        raw,
                        "hairline is \"bald\"; head hair fields do not apply",
                    );
                } else if let Some(v) = str_val(Some(raw)) {
                    *slot = Some(v);
                    used.push(field.to_owned());
                } else {
                    push_nf(nf, cat, field, raw, "expected non-empty string");
                }
            }
        }
        for (field, slot) in [
            ("proportions", &mut self.face.proportions),
            ("eye-shape", &mut self.face.eye_shape),
            ("nose", &mut self.face.nose),
            ("lips", &mut self.face.lips),
            ("cheekbones", &mut self.face.cheekbones),
            ("jawline", &mut self.face.jawline),
            ("chin", &mut self.face.chin),
            ("facial-hair", &mut self.face.facial_hair),
            ("skin-texture", &mut self.face.skin_texture),
            ("facial-lines", &mut self.face.facial_lines),
            ("distinguishing-marks", &mut self.face.distinguishing_marks),
        ] {
            if let Some(v) = read_str_list(entry, cat, field, true, nf) {
                *slot = v;
                used.push(field.to_owned());
            }
        }
        if !used.is_empty() {
            self.used_fields
                .entry(cat.to_owned())
                .or_default()
                .extend(used);
        }
    }

    fn apply_person_words(&mut self, notes: &[PersonNote]) {
        for note in notes {
            let lower = note.text.to_ascii_lowercase();
            if lower.contains("dark background")
                || lower.contains("dark ground")
                || lower.contains("dark polarity")
            {
                if self.look.polarity != "dark" {
                    self.words_overrides.push(WordsOverride {
                        category: "look".to_owned(),
                        field: "polarity".to_owned(),
                        was: json!(self.look.polarity),
                        words_win: note.text.clone(),
                    });
                    self.set_polarity("dark");
                }
            } else if (lower.contains("light background")
                || lower.contains("light ground")
                || lower.contains("light polarity"))
                && self.look.polarity != "light"
            {
                self.words_overrides.push(WordsOverride {
                    category: "look".to_owned(),
                    field: "polarity".to_owned(),
                    was: json!(self.look.polarity),
                    words_win: note.text.clone(),
                });
                self.set_polarity("light");
            }

            if let Some(r) = extract_roughness_override(&lower)
                && (self.cad.roughness - r).abs() > 1e-6
            {
                self.words_overrides.push(WordsOverride {
                    category: "cad".to_owned(),
                    field: "roughness".to_owned(),
                    was: json!(self.cad.roughness),
                    words_win: note.text.clone(),
                });
                self.cad.roughness = r;
            }

            let mut colours = extract_targeted_hex_colours(&note.text);
            // The ground first: it may bring its whole side, and an ink named with it counts after.
            colours.sort_by_key(|(target, _)| !matches!(target, HexTarget::Ground));
            for (target, hex) in colours {
                match target {
                    HexTarget::Ground if self.look.ground != hex => {
                        self.words_overrides.push(WordsOverride {
                            category: "look".to_owned(),
                            field: "ground".to_owned(),
                            was: json!(self.look.ground),
                            words_win: note.text.clone(),
                        });
                        if let Some(side) = side_of(&hex).filter(|s| *s != self.look.polarity) {
                            self.set_polarity(side);
                        }
                        self.look.ground = hex;
                    }
                    HexTarget::Ink if self.look.ink != hex => {
                        self.words_overrides.push(WordsOverride {
                            category: "look".to_owned(),
                            field: "ink".to_owned(),
                            was: json!(self.look.ink),
                            words_win: note.text.clone(),
                        });
                        self.look.ink = hex;
                    }
                    HexTarget::Object if self.cad.colour.as_deref() != Some(hex.as_str()) => {
                        self.words_overrides.push(WordsOverride {
                            category: "cad".to_owned(),
                            field: "colour".to_owned(),
                            was: json!(self.cad.colour),
                            words_win: note.text.clone(),
                        });
                        self.cad.colour = Some(hex);
                        self.has_explicit_cad_colour = true;
                    }
                    _ => {}
                }
            }

            if lower.contains("viewer-led")
                && !self.motion.camera_move.iter().any(|m| m == "viewer-led")
            {
                self.words_overrides.push(WordsOverride {
                    category: "motion".to_owned(),
                    field: "camera-move".to_owned(),
                    was: json!(self.motion.camera_move),
                    words_win: note.text.clone(),
                });
                self.motion.camera_move.insert(0, "viewer-led".to_owned());
            }

            if lower.contains("loop continuously") && self.motion.r#loop != "loop" {
                self.words_overrides.push(WordsOverride {
                    category: "motion".to_owned(),
                    field: "loop".to_owned(),
                    was: json!(self.motion.r#loop),
                    words_win: note.text.clone(),
                });
                self.motion.r#loop = "loop".to_owned();
            }
        }
    }
}

fn push_nf(
    out: &mut Vec<MadeNotFollowed>,
    cat: &str,
    field: &str,
    val: &Value,
    reason: impl Into<String>,
) {
    out.push(MadeNotFollowed {
        category: cat.to_owned(),
        field: field.to_owned(),
        value: val.clone(),
        reason: reason.into(),
    });
}

fn default_roughness_for_material(mat: &str) -> f64 {
    match mat {
        "wood" | "ceramic" => 0.82,
        "aluminium" | "steel" | "brass" => 0.38,
        "acrylic" | "resin" => 0.18,
        _ => 0.65,
    }
}

fn find_ref<'a>(entry: &'a EntryView, category: &str) -> Option<&'a EntryView> {
    let prefix = format!("{category}/");
    entry
        .references
        .values()
        .find(|r| r.category == category)
        .or_else(|| {
            entry
                .references
                .iter()
                .find(|(k, _)| k.starts_with(&prefix))
                .map(|(_, v)| v)
        })
}

/// The side a ground belongs to: the one whose ink reads better on it.
fn side_of(ground: &str) -> Option<&'static str> {
    let ground = Rgba::parse(ground).ok()?;
    let dark = contrast(Rgba::rgb(255, 255, 255), ground) >= contrast(Rgba::rgb(0, 0, 0), ground);
    Some(if dark { "dark" } else { "light" })
}

fn parse_hex(v: &Value) -> Option<String> {
    let raw = v.as_str()?.trim();
    Rgba::parse(raw).ok()?;
    Some(raw.to_owned())
}

fn hex_list(v: &Value) -> Option<Vec<String>> {
    let arr = v.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(parse_hex(item)?);
    }
    (!out.is_empty()).then_some(out)
}

fn str_val(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn str_list(v: Option<&Value>) -> Option<Vec<String>> {
    let arr = v?.as_array()?;
    let items: Vec<String> = arr
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    (!items.is_empty()).then_some(items)
}

fn num_list(v: &Value, min_v: f64) -> Option<Vec<f64>> {
    let arr = v.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let n = item.as_f64().filter(|n| n.is_finite() && *n >= min_v)?;
        out.push(n);
    }
    (!out.is_empty()).then_some(out)
}

fn field_val<'a>(
    entry: &'a EntryView,
    cat: &str,
    field: &str,
    record: bool,
    nf: &mut Vec<MadeNotFollowed>,
) -> Option<&'a Value> {
    let rf = entry.field(field)?;
    if let Some(ex) = &rf.example {
        if record {
            push_nf(
                nf,
                cat,
                field,
                &Value::String(format!("example:{}/{}", ex.level, ex.id)),
                "example reference overrides field value and cannot supply structured scene parameter",
            );
        }
        return None;
    }
    rf.value.as_ref().filter(|v| !v.is_null())
}

fn read_str(
    entry: &EntryView,
    cat: &str,
    field: &str,
    record: bool,
    nf: &mut Vec<MadeNotFollowed>,
) -> Option<String> {
    let raw = field_val(entry, cat, field, record, nf)?;
    if let Some(s) = str_val(Some(raw)) {
        Some(s)
    } else {
        if record {
            push_nf(nf, cat, field, raw, "expected non-empty string");
        }
        None
    }
}

fn read_str_list(
    entry: &EntryView,
    cat: &str,
    field: &str,
    record: bool,
    nf: &mut Vec<MadeNotFollowed>,
) -> Option<Vec<String>> {
    let raw = field_val(entry, cat, field, record, nf)?;
    if let Some(items) = str_list(Some(raw)) {
        Some(items)
    } else {
        if record {
            push_nf(nf, cat, field, raw, "expected non-empty string list");
        }
        None
    }
}

fn read_choice(
    entry: &EntryView,
    cat: &str,
    field: &str,
    allowed: &[&str],
    record: bool,
    nf: &mut Vec<MadeNotFollowed>,
) -> Option<String> {
    let raw = field_val(entry, cat, field, record, nf)?;
    let Some(s) = raw.as_str().map(str::trim) else {
        if record {
            push_nf(nf, cat, field, raw, "expected string choice");
        }
        return None;
    };
    if allowed.contains(&s) {
        Some(s.to_owned())
    } else {
        if record {
            push_nf(
                nf,
                cat,
                field,
                raw,
                format!("expected one of: {}", allowed.join(", ")),
            );
        }
        None
    }
}

#[derive(Clone, Copy)]
enum HexTarget {
    Object,
    Ground,
    Ink,
}

fn extract_roughness_override(lower: &str) -> Option<f64> {
    if let Some(pos) = lower.find("roughness") {
        let after = lower[pos + "roughness".len()..].trim_start_matches([':', '=', ' ']);
        let tok: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = tok.parse::<f64>()
            && (0.0..=1.0).contains(&v)
        {
            return Some(v);
        }
    }
    if lower.contains("matte")
        && !lower.contains("not matte")
        && !lower.contains("never matte")
        && !lower.contains("no matte")
        && !lower.contains("avoid matte")
    {
        return Some(0.85);
    }
    None
}

fn extract_targeted_hex_colours(text: &str) -> Vec<(HexTarget, String)> {
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '.'))
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = Vec::new();
    for (idx, word) in tokens.iter().enumerate() {
        if word.starts_with('#') && matches!(word.len(), 4 | 7 | 9) && Rgba::parse(word).is_ok() {
            let prev = idx
                .checked_sub(1)
                .map(|i| tokens[i].to_ascii_lowercase())
                .unwrap_or_default();
            let target = if matches!(
                prev.as_str(),
                "ground" | "background" | "floor" | "backdrop"
            ) {
                HexTarget::Ground
            } else if prev == "ink" {
                HexTarget::Ink
            } else {
                HexTarget::Object
            };
            out.push((target, (*word).to_owned()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgs::cal::convention::time::Instant;
    use cgs::noun::PersonNoteKind;

    #[test]
    fn person_words_win_over_neutral_defaults() {
        let at: Instant = serde_json::from_value(json!("2026-12-28T19:30:00.000Z")).unwrap();
        let words = vec![PersonNote {
            at,
            kind: PersonNoteKind::Order,
            text: "Use dark background, roughness 0.85, and colour #D55E00.".to_owned(),
            by: None,
            decision: None,
            chosen: None,
        }];

        let style = ResolvedSceneStyle::resolve(&BTreeMap::new(), &words, false);
        assert_eq!(style.look.polarity, "dark");
        assert_eq!(style.cad.roughness, 0.85);
        assert_eq!(style.cad.colour.as_deref(), Some("#D55E00"));
        assert!(style.words_overrides.len() >= 3);
    }
}
