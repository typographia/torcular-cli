//! Read-only preflight/audit and full-rewrite optimization commands.

use std::process::ExitCode;

use crate::*;
use torcular_engine::{
    OptimizeOptions, PreflightProfile, ProtectOptions, ProtectPermissions, SanitizeOptions,
};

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
            "usage: torcular optimize <in> --out OUT.pdf [--password INPUT_PW] \
             [--no-gc] [--no-dedupe] [--no-compress] [--no-object-streams] \
             [--keep-thumbnails] [--keep-alternate-images] [--no-merge-content] \
             [--linearize] [--allow-growth] [--images] [--image-quality N] \
             [--max-image-dim N] [--user-password PW | --owner-password PW] \
             [--no-print] [--no-high-quality-print] [--no-copy] [--no-modify] \
             [--no-annotate] [--no-form-fill] [--no-assemble] [--no-encrypt-metadata] \
             [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular optimize: --out PDF is required");
        return ExitCode::from(2);
    };
    let image_quality = match flag_value(args, "--image-quality") {
        Some(value) => match value.parse::<u8>() {
            Ok(quality) if (25..=95).contains(&quality) => quality,
            _ => {
                eprintln!("torcular optimize: --image-quality must be an integer in 25..=95");
                return ExitCode::from(2);
            }
        },
        None => 75,
    };
    let max_image_dimension = match flag_value(args, "--max-image-dim") {
        Some(value) => match value.parse::<u32>() {
            Ok(dimension) if dimension > 0 => Some(dimension),
            _ => {
                eprintln!("torcular optimize: --max-image-dim must be a positive integer");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let protect_requested = flag_value(args, "--user-password").is_some()
        || flag_value(args, "--owner-password").is_some();
    let protect = if protect_requested {
        match build_protect_options(args) {
            Ok(options) => Some(options),
            Err(message) => {
                eprintln!("torcular optimize: {message}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let options = OptimizeOptions {
        garbage_collect: !has_flag(args, "--no-gc"),
        deduplicate_streams: !has_flag(args, "--no-dedupe"),
        compress_streams: !has_flag(args, "--no-compress"),
        object_streams: !has_flag(args, "--no-object-streams"),
        linearize: has_flag(args, "--linearize"),
        keep_original_if_larger: !has_flag(args, "--allow-growth"),
        compress_images: has_flag(args, "--images"),
        image_quality,
        max_image_dimension,
        remove_thumbnails: !has_flag(args, "--keep-thumbnails"),
        remove_alternate_images: !has_flag(args, "--keep-alternate-images"),
        merge_content_streams: !has_flag(args, "--no-merge-content"),
        input_password: password(args).map(str::to_owned),
        protect,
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
            "wrote {output} ({} bytes, saved {} bytes; removed {} objects, deduplicated {} streams, compressed {} streams, recompressed {} images{}{}{}{}{}{})",
            report.output_bytes,
            saved,
            report.removed_objects,
            report.deduplicated_objects,
            report.compressed_streams,
            report.images_recompressed,
            if report.linearized_output {
                ", linearized"
            } else if report.object_streams {
                ", object streams"
            } else {
                ""
            },
            if report.linearized_input && !report.linearized_output { ", linearization dropped" } else { "" },
            if report.kept_original { ", kept original" } else { "" },
            if report.input_encrypted { ", decrypted input" } else { "" },
            if report.output_encrypted { ", encrypted" } else { "" },
            ""
        );
    }
    ExitCode::SUCCESS
}

pub(crate) fn build_protect_options(args: &[String]) -> Result<ProtectOptions, String> {
    let user_password = flag_value(args, "--user-password").unwrap_or("");
    let owner_password = flag_value(args, "--owner-password");
    if user_password.is_empty() && owner_password.map(str::is_empty).unwrap_or(true) {
        return Err("pass --user-password or --owner-password".to_string());
    }
    let allow_printing = !has_flag(args, "--no-print");
    Ok(ProtectOptions {
        user_password: user_password.to_string(),
        owner_password: owner_password.map(str::to_string),
        permissions: ProtectPermissions {
            allow_printing,
            allow_high_quality_printing: allow_printing
                && !has_flag(args, "--no-high-quality-print"),
            allow_copying: !has_flag(args, "--no-copy"),
            allow_modifying: !has_flag(args, "--no-modify"),
            allow_annotations: !has_flag(args, "--no-annotate"),
            allow_form_filling: !has_flag(args, "--no-form-fill"),
            allow_document_assembly: !has_flag(args, "--no-assemble"),
        },
        encrypt_metadata: !has_flag(args, "--no-encrypt-metadata"),
    })
}

pub(crate) fn protect_command(args: &[String]) -> ExitCode {
    let Some(input) = args.get(1) else {
        eprintln!(
            "usage: torcular protect <in> --out OUT.pdf --user-password PW | --owner-password PW [--password INPUT_PW] \
             [--no-print] [--no-high-quality-print] [--no-copy] [--no-modify] [--no-annotate] \
             [--no-form-fill] [--no-assemble] [--no-encrypt-metadata] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular protect: --out PDF is required");
        return ExitCode::from(2);
    };
    let options = match build_protect_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("torcular protect: {message}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular protect: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    let (bytes, report) = match document.protect(&options) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular protect: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(output, &bytes) {
        eprintln!("torcular protect: {output}: {error}");
        return ExitCode::from(1);
    }
    if has_flag(args, "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular protect: {error}");
            return ExitCode::from(1);
        }
    } else {
        let granted = [
            report.permissions.allow_printing,
            report.permissions.allow_high_quality_printing,
            report.permissions.allow_copying,
            report.permissions.allow_modifying,
            report.permissions.allow_annotations,
            report.permissions.allow_form_filling,
            report.permissions.allow_document_assembly,
        ]
        .into_iter()
        .filter(|allowed| *allowed)
        .count();
        println!(
            "wrote {output} ({} bytes, Standard V{} R{} {}, permissions {}/7, metadata {})",
            report.output_bytes,
            report.version,
            report.revision,
            report.algorithm,
            granted,
            if report.encrypt_metadata {
                "encrypted"
            } else {
                "plaintext"
            }
        );
    }
    ExitCode::SUCCESS
}

pub(crate) fn sanitize_command(args: &[String]) -> ExitCode {
    let Some(input) = args.get(1) else {
        eprintln!(
            "usage: torcular sanitize <in> --out OUT.pdf [--password INPUT_PW] \
             [--keep-metadata] [--keep-embedded-files] [--keep-xfa] \
             [--keep-javascript] [--remove-annotations] [--keep-thumbnails] \
             [--user-password PW | --owner-password PW] [--no-print] \
             [--no-high-quality-print] [--no-copy] [--no-modify] [--no-annotate] \
             [--no-form-fill] [--no-assemble] [--no-encrypt-metadata] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular sanitize: --out PDF is required");
        return ExitCode::from(2);
    };
    let defaults = SanitizeOptions::default();
    let options = SanitizeOptions {
        metadata: defaults.metadata && !has_flag(args, "--keep-metadata"),
        embedded_files: defaults.embedded_files && !has_flag(args, "--keep-embedded-files"),
        xfa: defaults.xfa && !has_flag(args, "--keep-xfa"),
        javascript: defaults.javascript && !has_flag(args, "--keep-javascript"),
        annotations: has_flag(args, "--remove-annotations"),
        thumbnails: defaults.thumbnails && !has_flag(args, "--keep-thumbnails"),
    };
    let protect_requested = flag_value(args, "--user-password").is_some()
        || flag_value(args, "--owner-password").is_some();
    let protect = if protect_requested {
        match build_protect_options(args) {
            Ok(options) => Some(options),
            Err(message) => {
                eprintln!("torcular sanitize: {message}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let crypto = torcular_engine::CryptoOptions {
        input_password: password(args).map(str::to_owned),
        protect,
    };
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular sanitize: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    let (bytes, report) = match document.sanitize_with(&options, &crypto) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular sanitize: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(output, &bytes) {
        eprintln!("torcular sanitize: {output}: {error}");
        return ExitCode::from(1);
    }
    if has_flag(args, "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular sanitize: {error}");
            return ExitCode::from(1);
        }
    } else {
        println!(
            "wrote {output} ({} bytes; removed {} objects, {} metadata entries, {} embedded-file entries, {} XFA entries, {} JavaScript entries, {} annotations, {} thumbnails{})",
            report.output_bytes,
            report.removed_objects,
            report.removed_metadata,
            report.removed_embedded_files,
            report.removed_xfa,
            report.removed_javascript,
            report.removed_annotations,
            report.removed_thumbnails,
            if report.output_encrypted { ", encrypted" } else { "" }
        );
    }
    ExitCode::SUCCESS
}
