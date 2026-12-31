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
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let font_data = match flag_value(args, "--font") {
        Some(font_path) => match std::fs::read(font_path) {
            Ok(font_data) => Some(font_data),
            Err(err) => {
                eprintln!("torcular overlay: {font_path}: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let request = torcular_engine::OverlayRequest {
        page,
        x,
        y,
        size,
        text: text.to_string(),
        font_data,
    };
    let written = match document.overlay_text(&request) {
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
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let search = font_search(args);
    let request = torcular_engine::WriteRequest {
        full,
        xfa_pages,
        keep_xfa,
        wrap_fixed: wrap_fixed_default(args),
    };
    let report = match document.write_document(&request, &search) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    if let Err(err) = std::fs::write(output, &report.bytes) {
        eprintln!("torcular write: {output}: {err}");
        return ExitCode::from(1);
    }
    match report.xfa_page_total {
        Some(pages) => println!(
            "wrote {output} ({} bytes, {} XFA pages{})",
            report.bytes.len(),
            pages,
            if report.flattened { ", flattened" } else { "" }
        ),
        None => println!(
            "wrote {output} ({} bytes, {})",
            report.bytes.len(),
            if report.full { "Full" } else { "Incremental" }
        ),
    }
    ExitCode::SUCCESS
}

pub(crate) fn verify_output(path: &str, placements: &[serde_json::Value]) -> Result<(), String> {
    let document = torcular_engine::Document::open_path_with(path, &engine_options(&[]))
        .map_err(|error| error.to_string())?;
    let fonts = torcular_content::substitute::FontSearch::default();
    let mut font_cache = torcular_content::FontCache::new();
    let mut page_text = std::collections::BTreeMap::new();
    for page in document.pages() {
        let (layout, _diagnostics) = match document.text_page_layout_with_diagnostics(
            page.index,
            true,
            true,
            false,
            &fonts,
            &mut font_cache,
        ) {
            Ok(result) => result,
            Err(_) => continue,
        };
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

#[cfg(feature = "edit")]
pub(crate) fn pages_usage() -> ExitCode {
    eprintln!("usage: torcular pages <in> --extract|--remove SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --rotate DEG --pages SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --move SPEC --to N --out OUT.pdf");
    eprintln!("       torcular pages <in> --insert-blank [--before N] [--width W] [--height H] --out OUT.pdf");
    eprintln!("       torcular pages <in> --import FILE [--pages SPEC] --out OUT.pdf");
    eprintln!("       torcular pages <in> --set-labels FILE.json --out OUT.pdf");
    eprintln!("       torcular pages <in> --tab-order R|C|S --page N --out OUT.pdf");
    eprintln!("       torcular pages <in> --page-action open|close --page N [--script JS | --clear-action] --out OUT.pdf");
    eprintln!("       torcular pages <in> --transition TYPE [--duration SEC] [--trans-duration SEC] [--pages SPEC] --out OUT.pdf");
    eprintln!("       torcular pages <in> --set-box media|crop|trim|bleed|art --rect L,B,R,T [--pages SPEC] --out OUT.pdf");
    eprintln!("       torcular pages --merge a.pdf b.pdf [c.pdf ...] --out OUT.pdf");
    ExitCode::from(2)
}

#[cfg(feature = "edit")]
fn parse_box_rect(spec: &str) -> Result<[f64; 4], String> {
    let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err("rect needs four numbers L,B,R,T".to_string());
    }
    let mut rect = [0.0f64; 4];
    for (slot, part) in rect.iter_mut().zip(&parts) {
        *slot = part
            .parse::<f64>()
            .map_err(|_| format!("invalid rect number {part:?}"))?;
        if !slot.is_finite() {
            return Err("rect numbers must be finite".to_string());
        }
    }
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err("rect must have right > left and top > bottom".to_string());
    }
    Ok(rect)
}

#[cfg(feature = "edit")]
pub(crate) fn pages_write(output: &str, bytes: Vec<u8>) -> ExitCode {
    match std::fs::write(output, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("torcular pages: {output}: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(feature = "edit")]
pub(crate) fn pages_command(args: &[String]) -> ExitCode {
    let extract = flag_value(args, "--extract");
    let remove = flag_value(args, "--remove");
    let rotate = flag_value(args, "--rotate");
    let move_from = flag_value(args, "--move");
    let merge_at = args.iter().position(|arg| arg == "--merge");
    let insert_blank = args.iter().any(|arg| arg == "--insert-blank");
    let import = flag_value(args, "--import");
    let labels_file = flag_value(args, "--set-labels");
    let tab_order = flag_value(args, "--tab-order");
    let page_action = flag_value(args, "--page-action");
    let transition = flag_value(args, "--transition");
    let set_box = flag_value(args, "--set-box");
    let operations = [
        extract.is_some(),
        remove.is_some(),
        rotate.is_some(),
        move_from.is_some(),
        merge_at.is_some(),
        insert_blank,
        import.is_some(),
        labels_file.is_some(),
        tab_order.is_some(),
        page_action.is_some(),
        transition.is_some(),
        set_box.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if operations != 1 {
        eprintln!(
            "torcular pages: exactly one page operation is required (--extract, --remove, --rotate, --move, --merge, --insert-blank, --import, --set-labels, --tab-order, --page-action, --transition or --set-box)"
        );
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
            match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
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

    let Some(input) = args
        .get(1)
        .map(String::as_str)
        .filter(|arg| !arg.starts_with('-'))
    else {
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
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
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
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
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
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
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
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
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

    if insert_blank {
        let before = match flag_value(args, "--before") {
            Some(value) => match value.parse::<u32>() {
                Ok(page) if page >= 1 => page as i32 - 1,
                _ => {
                    eprintln!("torcular pages: --before: invalid 1-based page {value:?}");
                    return ExitCode::from(2);
                }
            },
            None => -1,
        };
        let width = match flag_value(args, "--width") {
            Some(value) => match value.parse::<f64>() {
                Ok(width) if width.is_finite() && width > 0.0 => width,
                _ => {
                    eprintln!("torcular pages: --width must be a positive number");
                    return ExitCode::from(2);
                }
            },
            None => 612.0,
        };
        let height = match flag_value(args, "--height") {
            Some(value) => match value.parse::<f64>() {
                Ok(height) if height.is_finite() && height > 0.0 => height,
                _ => {
                    eprintln!("torcular pages: --height must be a positive number");
                    return ExitCode::from(2);
                }
            },
            None => 792.0,
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.insert_blank_page(before, width, height, save_mode(incremental)) {
            Ok((bytes, page)) => {
                let status = pages_write(output, bytes);
                if status == ExitCode::SUCCESS {
                    println!("inserted page {page}");
                }
                status
            }
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(source_path) = import {
        let selection = match flag_value(args, "--pages") {
            Some(spec) => match parse_page_indices(spec) {
                Ok(indices) => {
                    let contiguous = indices
                        .iter()
                        .enumerate()
                        .all(|(position, page)| *page == indices[0] + position as u32);
                    if !contiguous {
                        eprintln!(
                            "torcular pages: --import needs a contiguous page range when using --pages"
                        );
                        return ExitCode::from(2);
                    }
                    torcular_engine::PageSelection::Indices(indices)
                }
                Err(message) => {
                    eprintln!("torcular pages: --pages: {message}");
                    return ExitCode::from(2);
                }
            },
            None => torcular_engine::PageSelection::All,
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let source =
            match torcular_engine::Document::open_path_with(source_path, &engine_options(args)) {
                Ok(document) => document,
                Err(error) => {
                    eprintln!("torcular pages: {source_path}: {error}");
                    return ExitCode::from(1);
                }
            };
        return match document.import_pages(&source, selection, save_mode(incremental)) {
            Ok((bytes, imported)) => {
                let status = pages_write(output, bytes);
                if status == ExitCode::SUCCESS {
                    println!("imported pages {imported:?}");
                }
                status
            }
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(path) = labels_file {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("torcular pages: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let labels: Vec<String> = match serde_json::from_str(&text) {
            Ok(labels) => labels,
            Err(error) => {
                eprintln!("torcular pages: {path}: invalid JSON string array: {error}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.set_page_labels(&labels, save_mode(incremental)) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(order) = tab_order {
        let Some(page) = flag_value(args, "--page").and_then(|value| value.parse::<u32>().ok())
        else {
            eprintln!("torcular pages: --tab-order needs --page N");
            return ExitCode::from(2);
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.set_page_tab_order(page, order, save_mode(incremental)) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(trigger) = page_action {
        let Some(page) = flag_value(args, "--page").and_then(|value| value.parse::<u32>().ok())
        else {
            eprintln!("torcular pages: --page-action needs --page N");
            return ExitCode::from(2);
        };
        let clear = args.iter().any(|arg| arg == "--clear-action");
        let script = flag_value(args, "--script").unwrap_or("");
        if !clear && script.is_empty() {
            eprintln!("torcular pages: --page-action needs --script JS or --clear-action");
            return ExitCode::from(2);
        }
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.set_page_action(page, trigger, script, clear, save_mode(incremental))
        {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(transition) = transition {
        let remove = matches!(transition, "none" | "Replace");
        let duration = match flag_value(args, "--duration") {
            Some(value) => match value.parse::<f64>() {
                Ok(duration) if duration.is_finite() => duration,
                _ => {
                    eprintln!("torcular pages: --duration must be a finite number");
                    return ExitCode::from(2);
                }
            },
            None => 3.0,
        };
        let trans_duration = match flag_value(args, "--trans-duration") {
            Some(value) => match value.parse::<f64>() {
                Ok(duration) if duration.is_finite() && duration >= 0.0 => duration,
                _ => {
                    eprintln!("torcular pages: --trans-duration must be a non-negative number");
                    return ExitCode::from(2);
                }
            },
            None => 1.0,
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let range = match flag_value(args, "--pages") {
            Some(spec) => match parse_page_indices(spec) {
                Ok(indices) if !indices.is_empty() => {
                    let contiguous = indices
                        .iter()
                        .enumerate()
                        .all(|(position, page)| *page == indices[0] + position as u32);
                    if !contiguous {
                        eprintln!(
                            "torcular pages: --transition needs a contiguous page range when using --pages"
                        );
                        return ExitCode::from(2);
                    }
                    (indices[0] - 1, indices[indices.len() - 1] - 1)
                }
                Ok(_) => {
                    eprintln!("torcular pages: --pages is empty");
                    return ExitCode::from(2);
                }
                Err(message) => {
                    eprintln!("torcular pages: --pages: {message}");
                    return ExitCode::from(2);
                }
            },
            None => (0, document.page_count().saturating_sub(1) as u32),
        };
        let effective_duration = if remove { -1.0 } else { duration };
        return match document.set_page_transitions(
            range.0,
            range.1,
            remove,
            effective_duration,
            transition,
            trans_duration,
            save_mode(incremental),
        ) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(box_name) = set_box {
        let Some(rect_spec) = flag_value(args, "--rect") else {
            eprintln!("torcular pages: --set-box needs --rect L,B,R,T");
            return ExitCode::from(2);
        };
        let rect = match parse_box_rect(rect_spec) {
            Ok(rect) => rect,
            Err(message) => {
                eprintln!("torcular pages: --rect: {message}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let range = match flag_value(args, "--pages") {
            Some(spec) => match parse_page_indices(spec) {
                Ok(indices) if !indices.is_empty() => {
                    let contiguous = indices
                        .iter()
                        .enumerate()
                        .all(|(position, page)| *page == indices[0] + position as u32);
                    if !contiguous {
                        eprintln!(
                            "torcular pages: --set-box needs a contiguous page range when using --pages"
                        );
                        return ExitCode::from(2);
                    }
                    (indices[0] - 1, indices[indices.len() - 1] - 1)
                }
                Ok(_) => {
                    eprintln!("torcular pages: --pages is empty");
                    return ExitCode::from(2);
                }
                Err(message) => {
                    eprintln!("torcular pages: --pages: {message}");
                    return ExitCode::from(2);
                }
            },
            None => (0, document.page_count().saturating_sub(1) as u32),
        };
        return match document.set_page_box(box_name, range.0, range.1, rect, save_mode(incremental))
        {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    pages_usage()
}

#[cfg(feature = "edit")]
pub(crate) fn sign_pdf(path: &str, args: &[String]) -> ExitCode {
    let document_timestamp = args.iter().any(|arg| arg == "--document-timestamp");
    let key_path = flag_value(args, "--sign");
    let pkcs12_path = flag_value(args, "--pkcs12");
    if key_path.is_none() && pkcs12_path.is_none() && !document_timestamp {
        eprintln!(
            "torcular signatures: --sign KEY.pem, --pkcs12 FILE.pfx or --document-timestamp is required"
        );
        return ExitCode::from(2);
    }
    if key_path.is_some() && pkcs12_path.is_some() {
        eprintln!("torcular signatures: --sign and --pkcs12 are mutually exclusive");
        return ExitCode::from(2);
    }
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
    let (key_pem, cert_pem, chain_pem) = if let Some(pkcs12_path) = pkcs12_path {
        if flag_value(args, "--cert").is_some() {
            eprintln!("torcular signatures: --cert cannot be combined with --pkcs12");
            return ExitCode::from(2);
        }
        let bundle = match std::fs::read(pkcs12_path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("torcular signatures: {pkcs12_path}: {error}");
                return ExitCode::from(2);
            }
        };
        let password = flag_value(args, "--pkcs12-password");
        let recipient = match torcular_content::pubsec::PubSecRecipient::from_bundle_with_password(
            &bundle, password,
        ) {
            Ok(recipient) => recipient,
            Err(error) => {
                eprintln!("torcular signatures: {pkcs12_path}: {error}");
                return ExitCode::from(2);
            }
        };
        let identity = match recipient.signing_identity_pem() {
            Ok(identity) => identity,
            Err(error) => {
                eprintln!("torcular signatures: {pkcs12_path}: {error}");
                return ExitCode::from(2);
            }
        };
        (identity.key_pkcs8_pem, Some(identity.cert_pem), identity.chain_pem)
    } else {
        let key_pem = match key_path {
            Some(key_path) => match std::fs::read_to_string(key_path) {
                Ok(pem) => pem,
                Err(error) => {
                    eprintln!("torcular signatures: {key_path}: {error}");
                    return ExitCode::from(2);
                }
            },
            None => String::new(),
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
        (key_pem, cert_pem, Vec::new())
    };
    let rect = match flag_value(args, "--rect") {
        Some(spec) => match parse_box_rect(spec) {
            Ok(rect) => Some(rect),
            Err(message) => {
                eprintln!("torcular signatures: --rect: {message}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let tsa_key_path = flag_value(args, "--tsa-key");
    let tsa_cert_path = flag_value(args, "--tsa-cert");
    let tsa_pair = match (tsa_key_path, tsa_cert_path) {
        (Some(key_path), Some(cert_path)) => {
            let key = match std::fs::read_to_string(key_path) {
                Ok(pem) => pem,
                Err(error) => {
                    eprintln!("torcular signatures: {key_path}: {error}");
                    return ExitCode::from(2);
                }
            };
            let cert = match std::fs::read_to_string(cert_path) {
                Ok(pem) => pem,
                Err(error) => {
                    eprintln!("torcular signatures: {cert_path}: {error}");
                    return ExitCode::from(2);
                }
            };
            Some((key, cert))
        }
        (None, None) => None,
        _ => {
            eprintln!("torcular signatures: --tsa-key and --tsa-cert must be supplied together");
            return ExitCode::from(2);
        }
    };
    if document_timestamp && tsa_pair.is_none() {
        eprintln!("torcular signatures: --document-timestamp needs --tsa-key and --tsa-cert");
        return ExitCode::from(2);
    }
    let read_dss_files = |flag: &str| -> Result<Vec<Vec<u8>>, String> {
        flag_values(args, flag)
            .into_iter()
            .map(|path| std::fs::read(path).map_err(|error| format!("{path}: {error}")))
            .collect()
    };
    let dss_certs = match read_dss_files("--dss-cert") {
        Ok(files) => files,
        Err(error) => {
            eprintln!("torcular signatures: --dss-cert: {error}");
            return ExitCode::from(2);
        }
    };
    let dss_ocsps = match read_dss_files("--dss-ocsp") {
        Ok(files) => files,
        Err(error) => {
            eprintln!("torcular signatures: --dss-ocsp: {error}");
            return ExitCode::from(2);
        }
    };
    let dss_crls = match read_dss_files("--dss-crl") {
        Ok(files) => files,
        Err(error) => {
            eprintln!("torcular signatures: --dss-crl: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes.clone(), &engine_options(args))
    {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let mut signed = if !key_pem.is_empty() {
        let request = torcular_engine::SignRequest {
            key_pkcs8_pem: key_pem,
            cert_pem,
            chain_pem,
            reason: flag_value(args, "--reason").map(str::to_string),
            location: flag_value(args, "--location").map(str::to_string),
            contact: flag_value(args, "--contact").map(str::to_string),
            field: flag_value(args, "--field").map(str::to_string),
            rect,
            name: flag_value(args, "--name").map(str::to_string),
            tsa_key_pkcs8_pem: tsa_pair.as_ref().map(|(key, _)| key.clone()),
            tsa_cert_pem: tsa_pair.as_ref().map(|(_, cert)| cert.clone()),
        };
        match document.sign(&request) {
            Ok(signed) => signed,
            Err(error) => {
                eprintln!("torcular signatures: {path}: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        bytes
    };
    if !dss_certs.is_empty() || !dss_ocsps.is_empty() || !dss_crls.is_empty() {
        let data = torcular_engine::ValidationData {
            certs: dss_certs,
            ocsps: dss_ocsps,
            crls: dss_crls,
        };
        let signed_document = match torcular_engine::Document::open(signed.clone()) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular signatures: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        signed = match signed_document.embed_validation_data(&data) {
            Ok(embedded) => embedded,
            Err(error) => {
                eprintln!("torcular signatures: {path}: {error}");
                return ExitCode::from(2);
            }
        };
    }
    if document_timestamp {
        let (tsa_key, tsa_cert) = tsa_pair.as_ref().expect("validated above");
        let timestamped_document = match torcular_engine::Document::open(signed.clone()) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular signatures: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        signed = match timestamped_document.add_document_timestamp(tsa_key, tsa_cert) {
            Ok(stamped) => stamped,
            Err(error) => {
                eprintln!("torcular signatures: {path}: {error}");
                return ExitCode::from(2);
            }
        };
    }
    if let Err(error) = std::fs::write(output_path, &signed) {
        eprintln!("torcular signatures: {output_path}: {error}");
        return ExitCode::from(2);
    }
    let signed_document = match torcular_engine::Document::open(signed.clone()) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let signatures = match signed_document.signatures() {
        Ok(signatures) => signatures,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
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

#[cfg(feature = "edit")]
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
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular annotate: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let written = document.annotate_spec(&spec, incremental);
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

#[cfg(feature = "edit")]
pub(crate) fn redact_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular redact <in> --out OUT.pdf [--password INPUT_PW] \
             [--annotations] [--region PAGE:LEFT,BOTTOM,RIGHT,TOP ...] [--fill R,G,B] \
             [--user-password PW | --owner-password PW] [--no-print] \
             [--no-high-quality-print] [--no-copy] [--no-modify] [--no-annotate] \
             [--no-form-fill] [--no-assemble] [--no-encrypt-metadata] [--json]"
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
    let protect_requested = flag_value(args, "--user-password").is_some()
        || flag_value(args, "--owner-password").is_some();
    let protect = if protect_requested {
        match super::audit::build_protect_options(args) {
            Ok(options) => Some(options),
            Err(message) => {
                eprintln!("torcular redact: {message}");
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
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let (output, report) = match document.redact_with(&plan, &crypto) {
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
            "vector_paths_removed": report.vector_paths_removed,
            "vector_paths_clipped": report.vector_paths_clipped,
            "image_pixels_redacted": report.image_pixels_redacted,
            "layers_removed": report.layers_removed,
            "objects_removed": report.objects_removed,
            "saved_incrementally": report.saved_incrementally,
            "input_encrypted": report.input_encrypted,
            "output_encrypted": report.output_encrypted,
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
            "pages: {}  operations: {}  annotations: {}  paths: {}  clipped: {}  image_pixels: {}  layers: {}  objects: {}  save: {}  encrypted: {}/{}",
            report.pages_touched,
            report.operations_removed,
            report.annotations_removed,
            report.vector_paths_removed,
            report.vector_paths_clipped,
            report.image_pixels_redacted,
            report.layers_removed,
            report.objects_removed,
            if report.saved_incrementally {
                "incremental"
            } else {
                "full"
            },
            report.input_encrypted,
            report.output_encrypted
        );
    }
    ExitCode::SUCCESS
}

#[cfg(feature = "edit")]
pub(crate) fn parse_redaction_region(
    spec: &str,
) -> Option<torcular_write::redact::RedactionRegion> {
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

    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };

    if !writing {
        let metadata = match document.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        let xmp = match document.xmp_packet() {
            Ok(xmp) => xmp,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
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

    #[cfg(not(feature = "edit"))]
    {
        let _ = (&sets, &set_xmp_path, sync, out);
        eprintln!(
            "torcular metadata: writing metadata requires the `edit` feature; built without `edit` feature; rebuild with --features edit"
        );
        ExitCode::from(2)
    }
    #[cfg(feature = "edit")]
    {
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
}

#[cfg(feature = "edit")]
pub(crate) fn flatten_command(args: &[String]) -> ExitCode {
    let Some(input) = args.get(1) else {
        eprintln!(
            "usage: torcular flatten <in> --out OUT.pdf [--pages SPEC] [--incremental] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular flatten: --out PDF is required");
        return ExitCode::from(2);
    };
    let pages = match flag_value(args, "--pages") {
        Some(spec) => match parse_page_indices(spec) {
            Ok(pages) => torcular_engine::PageSelection::Indices(pages),
            Err(message) => {
                eprintln!("torcular flatten: --pages: {message}");
                return ExitCode::from(2);
            }
        },
        None => torcular_engine::PageSelection::All,
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular flatten: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    let (bytes, flattened) = match document.flatten_annotations(pages, save_mode(incremental)) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular flatten: {input}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(output, &bytes) {
        eprintln!("torcular flatten: {output}: {error}");
        return ExitCode::from(1);
    }
    if args.iter().any(|arg| arg == "--json") {
        let report = serde_json::json!({
            "outputBytes": bytes.len(),
            "flattened": flattened,
            "incremental": incremental,
        });
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular flatten: {error}");
            return ExitCode::from(1);
        }
    } else {
        println!(
            "wrote {output} ({} bytes, {flattened} annotation appearance(s) flattened{})",
            bytes.len(),
            if incremental { ", incremental" } else { "" }
        );
    }
    ExitCode::SUCCESS
}
