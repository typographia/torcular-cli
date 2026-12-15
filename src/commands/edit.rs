//! Mutating commands: pages, annotate, redact, metadata, sign, overlay and write.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

pub(crate) fn overlay_pdf(input: &str, output: &str, args: &[String]) -> ExitCode {
    let text = match flag_value(args, "--text") {
        Some(text) => text,
        None => {
            eprintln!("torcular overlay: missing --text");
            return ExitCode::from(2);
        }
    };
    let page = flag_value(args, "--page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let x = flag_value(args, "--x")
        .and_then(|value| value.parse().ok())
        .unwrap_or(72.0);
    let y = flag_value(args, "--y")
        .and_then(|value| value.parse().ok())
        .unwrap_or(720.0);
    let size = flag_value(args, "--size")
        .and_then(|value| value.parse().ok())
        .unwrap_or(12.0);

    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    if let Err(message) = ensure_editable(&file) {
        eprintln!("torcular overlay: {message}");
        return ExitCode::from(1);
    }
    let overlay = [torcular_write::OverlayText {
        page,
        x,
        y,
        size,
        text: text.to_string(),
        cover: None,
        shaped: false,
        mcid: None,
    }];
    let result = if let Some(font_path) = flag_value(args, "--font") {
        match std::fs::read(font_path) {
            Ok(font_data) => torcular_write::PdfWriter::append_text_overlay_with_font(
                &file, &overlay, &font_data,
            ),
            Err(err) => {
                eprintln!("torcular overlay: {font_path}: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        torcular_write::PdfWriter::append_text_overlay(&file, &overlay)
    };
    let written = match result {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular overlay: {output}: {err}");
        return ExitCode::from(1);
    }
    println!(
        "wrote {output} ({} bytes, text overlay on page {page})",
        written.len()
    );
    ExitCode::SUCCESS
}


pub(crate) fn write_pdf(
    input: &str,
    output: &str,
    full: bool,
    xfa_pages: bool,
    keep_xfa: bool,
    args: &[String],
) -> ExitCode {
    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    if let Err(message) = ensure_editable(&file) {
        eprintln!("torcular write: {message}");
        return ExitCode::from(1);
    }
    let mode = if full {
        torcular_write::WriteMode::Full
    } else {
        torcular_write::WriteMode::Incremental
    };
    if xfa_pages {
        let search = font_search(args);
        let wrap_fixed = wrap_fixed_default(args);
        let options = torcular_write::xfa_pages::XfaWriteOptions {
            mode,
            keep_xfa,
            wrap_fixed,
        };
        let (written, report) =
            match torcular_write::xfa_pages::write_xfa_pages(&file, &search, options) {
                Ok(result) => result,
                Err(err) => {
                    eprintln!("torcular write: {input}: {err}");
                    return ExitCode::from(1);
                }
            };
        for warning in &report.warnings {
            eprintln!("warning: {warning}");
        }
        if let Err(err) = std::fs::write(output, &written) {
            eprintln!("torcular write: {output}: {err}");
            return ExitCode::from(1);
        }
        println!(
            "wrote {output} ({} bytes, {} XFA pages{})",
            written.len(),
            report.pages,
            if report.flattened { ", flattened" } else { "" }
        );
        return ExitCode::SUCCESS;
    }
    let options = torcular_write::WriteOptions {
        mode,
        ..torcular_write::WriteOptions::default()
    };
    let written = match torcular_write::PdfWriter.write(&file, &options) {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular write: {output}: {err}");
        return ExitCode::from(1);
    }
    println!(
        "wrote {output} ({} bytes, {:?})",
        written.len(),
        options.mode
    );
    ExitCode::SUCCESS
}


pub(crate) fn verify_output(path: &str, placements: &[serde_json::Value]) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = file.document().map_err(|error| error.to_string())?;
    drop(file);
    let info = torcular_content::document_info(&document).map_err(|error| error.to_string())?;
    let mut page_text = std::collections::BTreeMap::new();
    let mut font_cache = torcular_content::FontCache::new();
    for page in &info.pages {
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &torcular_content::substitute::FontSearch::default(),
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if interpreter.run_page(&document, page.object_id).is_err() {
            continue;
        }
        let layout = interpreter.finish();
        let text = layout
            .blocks
            .iter()
            .flat_map(|block| block.lines.iter())
            .map(|line| line_text(&layout, line))
            .collect::<Vec<_>>()
            .join(" ");
        page_text.insert(page.index, text.split_whitespace().collect::<String>());
    }
    for placement in placements {
        let Some(page) = placement["page"].as_u64().map(|page| page as u32) else {
            continue;
        };
        let Some(target) = placement["target"]
            .as_str()
            .filter(|text| !text.trim().is_empty())
        else {
            continue;
        };
        let wanted = target.split_whitespace().collect::<String>();
        if wanted.is_empty() {
            continue;
        }
        let found = page_text
            .get(&page)
            .is_some_and(|text| text.contains(&wanted));
        if !found {
            return Err(format!(
                "page {page}: translated text {target:?} was not extracted from the output"
            ));
        }
    }
    Ok(())
}


pub(crate) fn pages_usage() -> ExitCode {
    eprintln!("usage: torcular pages <in> --extract|--remove SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --rotate DEG --pages SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --move SPEC --to N --out OUT.pdf");
    eprintln!("       torcular pages --merge a.pdf b.pdf [c.pdf ...] --out OUT.pdf");
    ExitCode::from(2)
}


pub(crate) fn pages_write(output: &str, bytes: Vec<u8>) -> ExitCode {
    match std::fs::write(output, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("torcular pages: {output}: {error}");
            ExitCode::from(1)
        }
    }
}


pub(crate) fn pages_read(path: &str) -> Result<torcular_syntax::PdfFile, ExitCode> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(torcular_syntax::PdfFile::from_bytes(bytes)),
        Err(error) => {
            eprintln!("torcular pages: {path}: {error}");
            Err(ExitCode::from(1))
        }
    }
}


pub(crate) fn pages_command(args: &[String]) -> ExitCode {
    let extract = flag_value(args, "--extract");
    let remove = flag_value(args, "--remove");
    let rotate = flag_value(args, "--rotate");
    let move_from = flag_value(args, "--move");
    let merge_at = args.iter().position(|arg| arg == "--merge");
    let operations = [extract.is_some(), remove.is_some(), rotate.is_some(), move_from.is_some(), merge_at.is_some()]
        .into_iter()
        .filter(|present| *present)
        .count();
    if operations != 1 {
        eprintln!("torcular pages: exactly one of --extract, --remove, --rotate, --move or --merge is required");
        return pages_usage();
    }
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular pages: --out PDF is required");
        return pages_usage();
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");

    if let Some(position) = merge_at {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --merge");
            return ExitCode::from(2);
        }
        let mut paths = Vec::new();
        let mut index = position + 1;
        while index < args.len() && !args[index].starts_with('-') {
            paths.push(args[index].as_str());
            index += 1;
        }
        if paths.is_empty() {
            eprintln!("torcular pages: --merge needs at least one input file");
            return pages_usage();
        }
        let mut documents = Vec::with_capacity(paths.len());
        for path in paths {
            let file = match pages_read(path) {
                Ok(file) => file,
                Err(code) => return code,
            };
            match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
                Ok(document) => documents.push(document),
                Err(error) => {
                    eprintln!("torcular pages: {path}: {error}");
                    return ExitCode::from(1);
                }
            }
        }
        return match torcular_engine::Document::merge(&documents) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    let Some(input) = args.get(1).map(String::as_str).filter(|arg| !arg.starts_with('-')) else {
        eprintln!("torcular pages: missing input file");
        return pages_usage();
    };

    if let Some(spec) = extract {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --extract");
            return ExitCode::from(2);
        }
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --extract: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.extract_pages(&indices) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = remove {
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --remove: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.remove_pages(&indices, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(value) = rotate {
        let degrees = match value.parse::<i32>() {
            Ok(degrees) => degrees,
            Err(_) => {
                eprintln!("torcular pages: --rotate: invalid rotation {value:?}");
                return ExitCode::from(2);
            }
        };
        let Some(spec) = flag_value(args, "--pages") else {
            eprintln!("torcular pages: --rotate needs --pages SPEC");
            return pages_usage();
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --pages: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.rotate_pages(&indices, degrees, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = move_from {
        let Some(to) = flag_value(args, "--to") else {
            eprintln!("torcular pages: --move needs --to N");
            return pages_usage();
        };
        let to_index = match to.parse::<u32>() {
            Ok(index) => index,
            Err(_) => {
                eprintln!("torcular pages: --to: invalid page {to:?}");
                return ExitCode::from(2);
            }
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --move: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.move_pages(&indices, to_index, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    pages_usage()
}


pub(crate) fn sign_pdf(path: &str, args: &[String]) -> ExitCode {
    let Some(key_path) = flag_value(args, "--sign") else {
        eprintln!("torcular signatures: --sign KEY.pem is required");
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular signatures: --out PDF is required when signing");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let key_pem = match std::fs::read_to_string(key_path) {
        Ok(pem) => pem,
        Err(error) => {
            eprintln!("torcular signatures: {key_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let key = match torcular_write::sign::SigningKey::from_pkcs8_pem(&key_pem) {
        Ok(key) => key,
        Err(error) => {
            eprintln!("torcular signatures: {key_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let cert_pem = match flag_value(args, "--cert") {
        Some(cert_path) => match std::fs::read_to_string(cert_path) {
            Ok(pem) => Some(pem),
            Err(error) => {
                eprintln!("torcular signatures: {cert_path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let options = torcular_write::sign::SignOptions {
        reason: flag_value(args, "--reason").map(str::to_string),
        location: flag_value(args, "--location").map(str::to_string),
        contact: None,
        field: flag_value(args, "--field").map(str::to_string),
        rect: None,
        name: None,
        cert_pem,
    };
    let signed = match torcular_write::sign::sign(&bytes, &key, &options) {
        Ok(signed) => signed,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &signed) {
        eprintln!("torcular signatures: {output_path}: {error}");
        return ExitCode::from(2);
    }
    let document = match torcular_syntax::PdfFile::from_bytes(signed.clone()).document() {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let signatures = torcular_content::document_signatures(&document);
    for signature in &signatures {
        if !signature.signed {
            continue;
        }
        let contents = signature.contents.len();
        let verification = signature.verify(&signed);
        println!("field: {}", signature.name);
        println!("byte_range: {:?}", signature.byte_range);
        println!("cms_length: {contents}");
        println!("verified: {}", verification.verified);
    }
    ExitCode::SUCCESS
}


pub(crate) fn show_annotate(path: &str, args: &[String]) -> ExitCode {
    let Some(spec_path) = flag_value(args, "--json") else {
        eprintln!("torcular annotate: --json SPEC is required");
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular annotate: --out PDF is required");
        return ExitCode::from(2);
    };
    let spec_text = match std::fs::read_to_string(spec_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let spec: serde_json::Value = match serde_json::from_str(&spec_text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular annotate: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let written = torcular_write::annotation::write_with_edit(&file, incremental, |document| {
        apply_annotation_spec(document, &spec)
    });
    match written {
        Ok(bytes) => match std::fs::write(output, bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular annotate: {output}: {error}");
                ExitCode::from(1)
            }
        },
        Err(error) => {
            eprintln!("torcular annotate: {error}");
            ExitCode::from(1)
        }
    }
}


pub(crate) fn apply_annotation_spec(
    document: &mut torcular_syntax::Document,
    spec: &serde_json::Value,
) -> Result<(), String> {
    let entries = spec
        .get("annotations")
        .and_then(|value| value.as_array())
        .or_else(|| spec.as_array().filter(|_| spec.get("edits").is_none()))
        .cloned()
        .unwrap_or_default();
    for entry in &entries {
        let kind = entry
            .get("type")
            .and_then(|value| value.as_str())
            .ok_or("annotation needs a type")?;
        let page = entry.get("page").and_then(|value| value.as_u64()).unwrap_or(1) as u32;
        let rect = match entry.get("rect") {
            Some(value) => Some(json_rect(value)?),
            None => None,
        };
        match kind {
            "ink" => {
                let rect = rect.ok_or("ink needs a rect")?;
                let strokes = entry
                    .get("strokes")
                    .and_then(|value| value.as_array())
                    .ok_or("ink needs strokes")?
                    .iter()
                    .map(|stroke| {
                        stroke
                            .as_array()
                            .ok_or("stroke must be an array")?
                            .iter()
                            .map(|point| {
                                let point = point.as_array().ok_or("point must be an array")?;
                                if point.len() != 2 {
                                    return Err("point needs x and y".to_string());
                                }
                                Ok([
                                    point[0].as_f64().unwrap_or(0.0) as f32,
                                    point[1].as_f64().unwrap_or(0.0) as f32,
                                ])
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let spec = torcular_write::annotation::InkAnnotation {
                    page,
                    rect,
                    strokes,
                    color: json_colour(entry.get("color")),
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.5) as f32,
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                };
                torcular_write::annotation::create_ink_annotation(document, &spec)?;
            }
            "caret" => {
                let rect = rect.ok_or("caret needs a rect")?;
                let spec = torcular_write::annotation::CaretAnnotation {
                    page,
                    rect,
                    color: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_caret_annotation(document, &spec)?;
            }
            "stamp" => {
                let rect = rect.ok_or("stamp needs a rect")?;
                let name = entry
                    .get("name")
                    .and_then(|value| value.as_str())
                    .ok_or("stamp needs a name")?;
                let appearance = entry
                    .get("appearance")
                    .and_then(|value| value.as_str())
                    .ok_or("stamp needs appearance content")?;
                let spec = torcular_write::annotation::StampAnnotation {
                    page,
                    rect,
                    name: name.to_string(),
                    appearance: appearance.as_bytes().to_vec(),
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_stamp_annotation(document, &spec)?;
            }
            "textstamp" => {
                let rect = rect.ok_or("textstamp needs a rect")?;
                let spec = torcular_write::annotation::TextStampAnnotation {
                    page,
                    rect,
                    name: entry
                        .get("name")
                        .and_then(|value| value.as_str())
                        .unwrap_or("Draft")
                        .to_string(),
                    text: entry
                        .get("text")
                        .and_then(|value| value.as_str())
                        .ok_or("textstamp needs text")?
                        .to_string(),
                    color: json_colour(entry.get("color")),
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(2.0) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_text_stamp_annotation(document, &spec)?;
            }
            "highlight" => {
                let rects = entry
                    .get("rects")
                    .and_then(|value| value.as_array())
                    .ok_or("highlight needs rects")?
                    .iter()
                    .map(json_rect)
                    .collect::<Result<Vec<_>, String>>()?;
                let spec = torcular_write::annotation::HighlightAnnotation {
                    page,
                    rects,
                    color: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(0.4) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_highlight_annotation(document, &spec)?;
            }
            "text" | "note" | "underline" | "strikeout" | "squiggly" | "square" | "circle"
            | "line" | "polygon" | "polyline" => {
                let subtype = match kind {
                    "text" | "note" => torcular_write::annot_model::AnnotSubtype::Text,
                    "underline" => torcular_write::annot_model::AnnotSubtype::Underline,
                    "strikeout" => torcular_write::annot_model::AnnotSubtype::StrikeOut,
                    "squiggly" => torcular_write::annot_model::AnnotSubtype::Squiggly,
                    "square" => torcular_write::annot_model::AnnotSubtype::Square,
                    "circle" => torcular_write::annot_model::AnnotSubtype::Circle,
                    "line" => torcular_write::annot_model::AnnotSubtype::Line,
                    "polygon" => torcular_write::annot_model::AnnotSubtype::Polygon,
                    _ => torcular_write::annot_model::AnnotSubtype::PolyLine,
                };
                let rect = rect.ok_or("annotation needs a rect")?;
                let rects = entry
                    .get("rects")
                    .and_then(|value| value.as_array())
                    .map(|array| {
                        array
                            .iter()
                            .map(json_rect)
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                let points = entry
                    .get("points")
                    .or_else(|| entry.get("vertices"))
                    .and_then(|value| value.as_array())
                    .map(|array| {
                        array
                            .iter()
                            .map(|point| {
                                let point = point.as_array().ok_or("point must be an array")?;
                                if point.len() != 2 {
                                    return Err("point needs x and y".to_string());
                                }
                                Ok([
                                    point[0].as_f64().unwrap_or(0.0) as f32,
                                    point[1].as_f64().unwrap_or(0.0) as f32,
                                ])
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                let line = entry.get("line").and_then(|value| {
                    value
                        .as_array()
                        .filter(|array| array.len() == 4)
                        .map(|array| {
                            let mut line = [0.0f32; 4];
                            for (slot, item) in line.iter_mut().zip(array) {
                                *slot = item.as_f64().unwrap_or(0.0) as f32;
                            }
                            line
                        })
                });
                let line = line.or_else(|| {
                    (points.len() >= 2).then(|| {
                        [
                            points[0][0], points[0][1], points[1][0], points[1][1],
                        ]
                    })
                });
                let line_endings = entry.get("lineEndings").and_then(|value| {
                    let array = value.as_array()?;
                    (array.len() == 2).then(|| {
                        [
                            array[0].as_str().unwrap_or("None").to_string(),
                            array[1].as_str().unwrap_or("None").to_string(),
                        ]
                    })
                });
                let spec = torcular_write::annot_model::NewAnnotation {
                    page,
                    subtype,
                    rect,
                    rects,
                    vertices: points,
                    strokes: Vec::new(),
                    line,
                    line_endings,
                    colour: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    border_style: entry
                        .get("style")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    flags: entry
                        .get("flags")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(4) as u32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    author: entry
                        .get("author")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    uri: entry
                        .get("uri")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    name: entry
                        .get("name")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annot_model::create_annotation(document, &spec)
                    .map_err(|error| error.to_string())?;
            }
            other => return Err(format!("unknown annotation type {other}")),
        }
    }
    // `--edit` applies AnnotEdit to existing annotations.  The schema is
    // additive: an `edits` array addresses each annotation by object id.
    if let Some(edits) = spec.get("edits").and_then(|value| value.as_array()) {
        for entry in edits {
            let id = entry
                .get("id")
                .and_then(|value| value.as_array())
                .ok_or("edit needs an id [object, generation]")?;
            if id.len() != 2 {
                return Err("edit id needs object and generation".to_string());
            }
            let annot_id = (
                id[0].as_u64().ok_or("id object must be a number")? as u32,
                id[1].as_u64().ok_or("id generation must be a number")? as u16,
            );
            let edit = torcular_write::annot_model::AnnotEdit {
                colour: entry.get("color").map(|value| json_colour(Some(value))),
                opacity: entry
                    .get("opacity")
                    .and_then(|value| value.as_f64())
                    .map(|value| value as f32),
                border_width: entry
                    .get("width")
                    .and_then(|value| value.as_f64())
                    .map(|value| value as f32),
                border_style: entry
                    .get("style")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                flags: entry
                    .get("flags")
                    .and_then(|value| value.as_u64())
                    .map(|value| value as u32),
                contents: entry
                    .get("contents")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                rect: entry.get("rect").map(json_rect).transpose()?,
                regenerate_appearance: entry
                    .get("regenerateAppearance")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
            };
            torcular_write::annot_model::update_annotation(document, annot_id, edit)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}


pub(crate) fn redact_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular redact <in> --out OUT.pdf [--annotations] \
             [--region PAGE:LEFT,BOTTOM,RIGHT,TOP ...] [--fill R,G,B] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular redact: --out PDF is required");
        return ExitCode::from(2);
    };
    let from_annotations = args.iter().any(|arg| arg == "--annotations");
    let region_specs = flag_values(args, "--region");
    if !from_annotations && region_specs.is_empty() {
        eprintln!("torcular redact: pass --annotations or at least one --region");
        return ExitCode::from(2);
    }

    let mut plan = torcular_write::redact::RedactionPlan {
        from_annotations,
        ..torcular_write::redact::RedactionPlan::default()
    };
    if let Some(fill) = flag_value(args, "--fill") {
        let parts: Vec<&str> = fill.split(',').collect();
        if parts.len() != 3 {
            eprintln!("torcular redact: --fill expects R,G,B");
            return ExitCode::from(2);
        }
        let mut rgb = [0.0f64; 3];
        for (index, part) in parts.iter().enumerate() {
            match part.trim().parse::<f64>() {
                Ok(value) => rgb[index] = value,
                Err(_) => {
                    eprintln!("torcular redact: bad --fill component {part:?}");
                    return ExitCode::from(2);
                }
            }
        }
        plan.fill = rgb;
    }
    for spec in region_specs {
        match parse_redaction_region(spec) {
            Some(region) => plan.regions.push(region),
            None => {
                eprintln!(
                    "torcular redact: bad --region {spec:?} (want PAGE:LEFT,BOTTOM,RIGHT,TOP)"
                );
                return ExitCode::from(2);
            }
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let (output, report) = match document.redact(&plan) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &output) {
        eprintln!("torcular redact: {output_path}: {error}");
        return ExitCode::from(2);
    }
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({
            "pages_touched": report.pages_touched,
            "operations_removed": report.operations_removed,
            "annotations_removed": report.annotations_removed,
            "objects_removed": report.objects_removed,
            "saved_incrementally": report.saved_incrementally,
        });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular redact: JSON: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!(
            "pages: {}  operations: {}  annotations: {}  objects: {}  save: {}",
            report.pages_touched,
            report.operations_removed,
            report.annotations_removed,
            report.objects_removed,
            if report.saved_incrementally { "incremental" } else { "full" }
        );
    }
    ExitCode::SUCCESS
}


pub(crate) fn parse_redaction_region(spec: &str) -> Option<torcular_write::redact::RedactionRegion> {
    let (page, box_) = spec.split_once(':')?;
    let page = page.trim().parse::<u32>().ok()?;
    let values: Vec<f64> = box_
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if values.len() != 4 {
        return None;
    }
    Some(torcular_write::redact::RedactionRegion {
        page,
        rect: [values[0], values[1], values[2], values[3]],
    })
}


pub(crate) fn metadata_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular metadata <file> [--json]\n       \
             torcular metadata <file> --set Key=Value ... --out out.pdf\n       \
             torcular metadata <file> --set-xmp packet.xml --out out.pdf\n       \
             torcular metadata <file> --sync-xmp --out out.pdf"
        );
        return ExitCode::from(2);
    };
    let sets = flag_values(args, "--set");
    let set_xmp_path = flag_value(args, "--set-xmp");
    let sync = args.iter().any(|arg| arg == "--sync-xmp");
    let out = flag_value(args, "--out");
    let json = args.iter().any(|arg| arg == "--json");
    let writing = !sets.is_empty() || set_xmp_path.is_some() || sync;

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);

    if !writing {
        let document = match open_document(&file, args) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        let metadata = torcular_content::document_metadata(&document);
        let xmp = torcular_content::xmp_packet(&document);
        if json {
            let record = serde_json::json!({
                "title": metadata.title,
                "author": metadata.author,
                "subject": metadata.subject,
                "keywords": metadata.keywords,
                "creator": metadata.creator,
                "producer": metadata.producer,
                "creation_date": metadata.creation_date,
                "modification_date": metadata.modification_date,
                "custom": metadata.custom,
                "xmp": xmp,
            });
            match serde_json::to_string_pretty(&record) {
                Ok(text) => println!("{text}"),
                Err(error) => {
                    eprintln!("torcular metadata: JSON: {error}");
                    return ExitCode::from(2);
                }
            }
        } else {
            let mut lines: Vec<String> = Vec::new();
            let fields = [
                ("title", &metadata.title),
                ("author", &metadata.author),
                ("subject", &metadata.subject),
                ("keywords", &metadata.keywords),
                ("creator", &metadata.creator),
                ("producer", &metadata.producer),
                ("creation_date", &metadata.creation_date),
                ("modification_date", &metadata.modification_date),
            ];
            for (name, value) in fields {
                if let Some(value) = value {
                    lines.push(format!("{name}: {value}"));
                }
            }
            for (name, value) in &metadata.custom {
                lines.push(format!("custom:{name}: {value}"));
            }
            if let Some(packet) = &xmp {
                lines.push(format!("xmp: {} bytes", packet.len()));
            }
            for line in lines {
                println!("{line}");
            }
        }
        return ExitCode::SUCCESS;
    }

    let Some(out) = out else {
        eprintln!("torcular metadata: --out PDF is required when writing");
        return ExitCode::from(2);
    };
    let mut edits = torcular_write::metadata::InfoEdits::default();
    for spec in &sets {
        let Some((key, value)) = spec.split_once('=') else {
            eprintln!("torcular metadata: --set expects Key=Value, got {spec:?}");
            return ExitCode::from(2);
        };
        match key {
            "Title" => edits.title = Some(value.to_string()),
            "Author" => edits.author = Some(value.to_string()),
            "Subject" => edits.subject = Some(value.to_string()),
            "Keywords" => edits.keywords = Some(value.to_string()),
            "Creator" => edits.creator = Some(value.to_string()),
            "Producer" => edits.producer = Some(value.to_string()),
            "CreationDate" => edits.creation_date = Some(value.to_string()),
            "ModDate" | "ModificationDate" => edits.modification_date = Some(value.to_string()),
            _ => {
                edits.custom.insert(key.to_string(), value.to_string());
            }
        }
    }
    let xmp_text = match set_xmp_path {
        Some(packet_path) => match std::fs::read_to_string(packet_path) {
            Ok(text) => Some(text),
            Err(error) => {
                eprintln!("torcular metadata: {packet_path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let document = match torcular_engine::Document::open(file.bytes.clone()) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let written = document.apply_metadata(&torcular_engine::MetadataEdit {
        info: &edits,
        xmp: xmp_text.as_deref(),
        sync_xmp: sync,
    });
    match written {
        Ok(bytes) => match std::fs::write(out, bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular metadata: {out}: {error}");
                ExitCode::from(2)
            }
        },
        Err(error) => {
            eprintln!("torcular metadata: {error}");
            ExitCode::from(2)
        }
    }
}

