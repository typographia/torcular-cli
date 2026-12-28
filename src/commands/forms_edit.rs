//! AcroForm field authoring: add/remove/update field properties and values.

use std::process::ExitCode;

use crate::*;
use torcular_engine::Document;

pub(crate) fn edit_form_fields(path: &str, args: &[String]) -> ExitCode {
    let Some(spec_path) = flag_value(args, "--edit") else {
        eprintln!(
            "usage: torcular forms <in> --edit SPEC.json --out OUT.pdf [--flatten] [--incremental] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular forms: --edit requires --out PDF");
        return ExitCode::from(2);
    };
    let spec_text = match std::fs::read_to_string(spec_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("torcular forms: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let spec: serde_json::Value = match serde_json::from_str(&spec_text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("torcular forms: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let document = match Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular forms: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let flatten = args.iter().any(|arg| arg == "--flatten");
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let (bytes, report) = match document.edit_form_spec(&spec, flatten, incremental) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular forms: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(output, bytes) {
        eprintln!("torcular forms: {output}: {error}");
        return ExitCode::from(1);
    }
    if args.iter().any(|arg| arg == "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular forms: {error}");
            return ExitCode::from(1);
        }
    } else {
        println!(
            "wrote {output} ({} field(s) edited, {} added, {} removed, {} value(s))",
            report.fields, report.added, report.removed, report.values
        );
    }
    ExitCode::SUCCESS
}
