//! Read-only preflight/audit and full-rewrite optimization commands.

use std::process::ExitCode;

use crate::*;
use torcular_engine::{OptimizeOptions, PreflightProfile};

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

pub(crate) fn preflight_command(path: &str, args: &[String]) -> ExitCode {
    let profile_name = flag_value(args, "--profile").unwrap_or("pdfa-2");
    let Some(profile) = PreflightProfile::parse(profile_name) else {
        eprintln!(
            "torcular preflight: unknown profile {profile_name:?} \
             (expected audit, pdfa-1, pdfa-2 or pdfa-3)"
        );
        return ExitCode::from(2);
    };
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular preflight: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let report = match document.preflight(profile) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("torcular preflight: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    if has_flag(args, "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular preflight: {error}");
            return ExitCode::from(1);
        }
    } else {
        println!(
            "profile: {}\nstatus: {}\nversion: {}\npages: {}\nobjects: {}\nsize: {} bytes\nfindings: {} ({} errors, {} warnings)",
            report.profile.as_str(),
            report.status,
            report.version,
            report.page_count,
            report.object_count,
            report.file_size,
            report.findings.len(),
            report.errors,
            report.warnings
        );
        for finding in &report.findings {
            let mut location = String::new();
            if let Some(page) = finding.page {
                location.push_str(&format!(" page {page}"));
            }
            if let Some((object, generation)) = finding.object {
                location.push_str(&format!(" obj {object}.{generation}"));
            }
            println!(
                "[{}]{} {}: {}",
                match finding.severity {
                    torcular_engine::Severity::Error => "error",
                    torcular_engine::Severity::Warning => "warning",
                    torcular_engine::Severity::Info => "info",
                },
                location,
                finding.code,
                finding.message
            );
        }
    }
    if report.errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

pub(crate) fn optimize_command(args: &[String]) -> ExitCode {
    let Some(input) = args.get(1) else {
        eprintln!(
            "usage: torcular optimize <in> --out OUT.pdf [--no-gc] [--no-dedupe] \
             [--no-compress] [--no-object-streams] [--linearize] [--allow-growth] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular optimize: --out PDF is required");
        return ExitCode::from(2);
    };
    let options = OptimizeOptions {
        garbage_collect: !has_flag(args, "--no-gc"),
        deduplicate_streams: !has_flag(args, "--no-dedupe"),
        compress_streams: !has_flag(args, "--no-compress"),
        object_streams: !has_flag(args, "--no-object-streams"),
        linearize: has_flag(args, "--linearize"),
        keep_original_if_larger: !has_flag(args, "--allow-growth"),
    };
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular optimize: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    let (bytes, report) = match document.optimize(&options) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular optimize: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(output, &bytes) {
        eprintln!("torcular optimize: {output}: {error}");
        return ExitCode::from(1);
    }
    if has_flag(args, "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular optimize: {error}");
            return ExitCode::from(1);
        }
    } else {
        let saved = report.input_bytes.saturating_sub(report.output_bytes);
        println!(
            "wrote {output} ({} bytes, saved {} bytes; removed {} objects, deduplicated {} streams, compressed {} streams{}{}{}{})",
            report.output_bytes,
            saved,
            report.removed_objects,
            report.deduplicated_objects,
            report.compressed_streams,
            if report.linearized_output {
                ", linearized"
            } else if report.object_streams {
                ", object streams"
            } else {
                ""
            },
            if report.linearized_input && !report.linearized_output { ", linearization dropped" } else { "" },
            if report.kept_original { ", kept original" } else { "" },
            ""
        );
    }
    ExitCode::SUCCESS
}
