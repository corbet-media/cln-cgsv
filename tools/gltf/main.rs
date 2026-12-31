//! CLI adapter `cgsv-gltf` implementing the `cgsv` `ToolsPort` contract (`facts` and `build`).

#![forbid(unsafe_code)]

mod io;
mod mesh_gen;
mod scene;

use std::path::PathBuf;
use std::process::ExitCode;

use cgs::Refusal;
use cgs::tools::ToolFacts;
use cgsv::plan::{SCENE_MEDIA_TYPE, ScenePlan};
use serde_json::{Map, json};

const TOOL_TOML: &str = include_str!("tool.toml");

fn tool_toml_version() -> cgs::Result<String> {
    let cat = cgs::tools::ToolCatalog::from_texts(
        cgsv::generator::TOOLS_DEFAULT_TOML,
        &[("gltf", TOOL_TOML)],
    )?;
    cat.tools
        .get("gltf")
        .map(|spec| spec.version.clone())
        .ok_or_else(|| Refusal::unavailable("tools/gltf/tool.toml missing gltf tool spec"))
}

fn emit_refusal(r: &Refusal) -> ExitCode {
    match serde_json::to_string(r) {
        Ok(json) => eprintln!("{json}"),
        Err(_) => eprintln!("{}", r.reason),
    }
    ExitCode::FAILURE
}

fn parse_build_args(args: &[String]) -> std::result::Result<(PathBuf, PathBuf), Refusal> {
    let mut plan = None;
    let mut out = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--plan" if i + 1 < args.len() => {
                plan = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                return Err(Refusal::invalid(format!(
                    "unknown cgsv-gltf build argument {other:?}"
                )));
            }
        }
    }
    let plan = plan.ok_or_else(|| Refusal::invalid("missing --plan <plan.json>"))?;
    let out = out.ok_or_else(|| Refusal::invalid("missing --out <dir>"))?;
    Ok((plan, out))
}

fn run() -> cgs::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("facts") => {
            let mut extra = Map::new();
            extra.insert("backend".to_owned(), json!("gltf-json"));
            extra.insert("outputFormat".to_owned(), json!(SCENE_MEDIA_TYPE));
            let facts = ToolFacts {
                name: "gltf".to_owned(),
                version: tool_toml_version()?,
                extra,
            };
            println!(
                "{}",
                serde_json::to_string(&facts).map_err(|e| Refusal::unavailable(e.to_string()))?
            );
            Ok(())
        }
        Some("build") => {
            let (plan_path, out_dir) = parse_build_args(&args[1..])?;
            let plan_bytes = io::read_nofollow_file(&plan_path)?;
            let plan: ScenePlan = serde_json::from_slice(&plan_bytes).map_err(|e| {
                Refusal::invalid(format!("invalid plan JSON {}: {e}", plan_path.display()))
            })?;
            let work_dir = match plan_path.parent() {
                Some(p) if !p.as_os_str().is_empty() => p,
                _ => std::path::Path::new("."),
            };
            scene::compile_to_out(&plan, work_dir, &out_dir)
        }
        Some(other) => Err(Refusal::invalid(format!(
            "unknown cgsv-gltf subcommand {other:?} (expected `facts` or `build`)"
        ))),
        None => Err(Refusal::invalid(
            "usage: cgsv-gltf <facts | build --plan <plan.json> --out <dir>>",
        )),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(refusal) => emit_refusal(&refusal),
    }
}
