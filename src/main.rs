//! The `cgsv` command line: `run` and `declaration` via `cgs::cli::main`,
//! root store/workflow commands via `cgs::cli::run_root`, and `schema` for `virtual.scene`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use cgsv::generator::VirtualScene;

fn print_usage() {
    eprintln!(
        "usage: cgsv <command> [options]

generator commands:
  declaration
  run --order <file> --store <dir> --door <cds or bundle.json> [--routes <toml>]
  schema [--write | --check | <kind>]

store & workflow commands (forwarded to cgs):
  info | read | list | find | parts | note | offer | pick | plan | send | approve | manifest | reasons | convert | propose | conform"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["-h"] | ["--help"] | ["help"] => {
            print_usage();
            ExitCode::SUCCESS
        }
        ["schema", what] => cgs::cli::schema_command(what, cgsv::brief::schema_files, |kind| {
            cgsv::brief::schema_for(kind).map_err(|r| serde_json::to_string(&r).unwrap_or(r.reason))
        }),
        [
            "info" | "read" | "list" | "find" | "parts" | "note" | "offer" | "pick" | "plan"
            | "send" | "approve" | "manifest" | "reasons" | "convert" | "propose" | "conform",
            ..,
        ] => ExitCode::from(cgs::cli::run_root(
            &args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        )),
        _ => cgs::cli::main(VirtualScene::new()),
    }
}
