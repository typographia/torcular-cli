//! Text extraction, layout dumps, search and table/image-source helpers.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutMode {
    Dump,
    Items,
    Regions,
}


#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextOrder {
    Pdfium,
    Structure,
    Pdfcraft,
    Item,
}


pub(crate) fn parse_text_order(args: &[String]) -> Result<TextOrder, String> {
    if args
        .iter()
        .any(|arg| arg == "--reading-order" || arg == "--structure")
    {
        return Ok(TextOrder::Structure);
    }
    let value = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--order="))
        .or_else(|| flag_value(args, "--order"));
    match value {
        None | Some("pdfium") | Some("visual") => Ok(TextOrder::Pdfium),
        Some("structure") | Some("reading") | Some("reading-order") => Ok(TextOrder::Structure),
        Some("pdfcraft") | Some("flow") => Ok(TextOrder::Pdfcraft),
        Some("item") | Some("items") => Ok(TextOrder::Item),
        Some(other) => Err(format!(
            "unknown --order {other:?} (expected pdfium, structure, pdfcraft or item)"
        )),
    }
}


pub(crate) fn font_search(args: &[String]) -> torcular_content::FontSearch {
    let directories = flag_values(args, "--font-dir")
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect();
    torcular_content::FontSearch::from_environment_with(directories)
}


/// The whole-page dual translation entry: original pages untouched, a
/// text-stripped clone right after each carrying the simulated translation.
/// Table-candidate paragraphs for `tools/slanet-cells.py`: the row-like
/// line-anchored paragraphs (the engine's own table signal) with their
/// regions in PDF points.  The SLANet-plus tool turns each box into cells;
/// `translate-dual --cell-grid` then applies the grid.
pub(crate) fn tables_cli(path: &str, args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let jsonl = args.iter().any(|arg| arg == "--jsonl");
    let csv = args.iter().any(|arg| arg == "--csv");
    let markdown = args.iter().any(|arg| arg == "--markdown");
    if [json, jsonl, csv, markdown]
        .iter()
        .filter(|flag| **flag)
        .count()
        > 1
    {
        eprintln!("torcular tables: --json, --jsonl, --csv and --markdown are mutually exclusive");
        return ExitCode::from(2);
    }
    if std::path::Path::new(path).is_dir() {
        let mut entries: Vec<std::path::PathBuf> = match std::fs::read_dir(path) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|entry| entry.is_file())
                .collect(),
            Err(error) => {
                eprintln!("torcular tables: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        entries.sort();
        for entry in entries {
            let child = entry.to_string_lossy();
            let code = tables_cli(&child, args);
            if code != ExitCode::SUCCESS {
                return code;
            }
        }
        return ExitCode::SUCCESS;
    }
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular tables: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let loaded = if path == "-" {
        let mut bytes = Vec::new();
        if let Err(error) = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut bytes) {
            eprintln!("torcular tables: <stdin>: {error}");
            return ExitCode::from(1);
        }
        match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular tables: <stdin>: {error}");
                return ExitCode::from(1);
            }
        }
    } else {
        match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular tables: {path}: {error}");
                return ExitCode::from(1);
            }
        }
    };
    let document = match loaded.graph() {
        Ok(graph) => graph,
        Err(error) => {
            eprintln!("torcular tables: {}: {error}", if path == "-" { "<stdin>" } else { path });
            return ExitCode::from(1);
        }
    };
    let info = torcular_content::DocumentInfo {
        version: loaded.version().to_string(),
        pages: loaded.pages().to_vec(),
        diagnostics: Vec::new(),
    };
    const PT: f64 = 1_000_000.0;
    let mut pages_json: Vec<serde_json::Value> = Vec::new();
    let mut selected_pages = 0usize;
    let mut failed_pages = 0usize;
    let mut csv_tables: Vec<Vec<Vec<String>>> = Vec::new();
    let mut markdown_tables: Vec<(u32, Vec<Vec<String>>)> = Vec::new();
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let mut interpreter = torcular_content::Interpreter::for_page(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
        );
        selected_pages += 1;
        if interpreter.run_page(&document, page.object_id).is_err() {
            failed_pages += 1;
            eprintln!("warning: page {}: cannot interpret page", page.index);
            continue;
        }
        let (layout, display) = interpreter.finish_page();
        let rules = torcular_content::page_rules(&display);
        let height_pt = (page.page_box.crop.top - page.page_box.crop.bottom) as f64 / PT;
        let (paragraphs, _, source_lines) =
            torcular_layout::build_paragraphs_full(&layout, height_pt);
        let mut tables: Vec<serde_json::Value> = Vec::new();
        for (paragraph, lines) in paragraphs.iter().zip(&source_lines) {
            if !paragraph.line_anchored || lines.len() < 2 {
                continue;
            }
            let round = |value: i64| ((value as f64 / PT) * 100.0).round() / 100.0;
            let grid = torcular_layout::grid_from_rules_and_text(paragraph.region, &rules, lines);
            let grid_cells = grid
                .as_ref()
                .and_then(|grid| table_grid_cells(grid, lines))
                .or_else(|| table_cells_from_lines(lines));
            let mut record = serde_json::json!({
                "box": [
                    round(paragraph.region.left),
                    round(paragraph.region.bottom),
                    round(paragraph.region.right),
                    round(paragraph.region.top),
                ],
                "lines": lines.len(),
                "rows": lines.iter().filter(|line| line.segments.len() >= 2).count(),
                "sample": paragraph
                    .text
                    .translatable_text()
                    .chars()
                    .take(48)
                    .collect::<String>(),
            });
            if let Some(cells) = &grid_cells {
                record["grid"] = serde_json::json!({
                    "rows": cells.len(),
                    "columns": cells.first().map_or(0, Vec::len),
                    "cells": cells,
                });
                if csv {
                    csv_tables.push(cells.clone());
                }
                if markdown {
                    markdown_tables.push((page.index, cells.clone()));
                }
            }
            tables.push(record);
        }
        if !tables.is_empty() {
            pages_json.push(serde_json::json!({ "page": page.index, "tables": tables }));
        }
    }
    if selected_pages > 0 && failed_pages == selected_pages {
        eprintln!("torcular tables: all {failed_pages} selected page(s) failed");
        return ExitCode::from(1);
    }
    if json {
        let payload = serde_json::json!({
            "format": "torcular-tables-v1",
            "pages": pages_json,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into())
        );
    } else if jsonl {
        let file_label = if path == "-" { "<stdin>" } else { path };
        for page in &pages_json {
            let page_number = page.get("page").cloned().unwrap_or_default();
            if let Some(tables) = page.get("tables").and_then(|tables| tables.as_array()) {
                for table in tables {
                    let line = serde_json::json!({
                        "file": file_label,
                        "page": page_number,
                        "table": table,
                    });
                    match serde_json::to_string(&line) {
                        Ok(text) => println!("{text}"),
                        Err(error) => {
                            eprintln!("torcular tables: JSON: {error}");
                            return ExitCode::from(1);
                        }
                    }
                }
            }
        }
    } else if csv {
        for table in &csv_tables {
            for row in table {
                println!(
                    "{}",
                    row.iter()
                        .map(|cell| csv_field(cell))
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
            println!();
        }
    } else if markdown {
        for (page, table) in &markdown_tables {
            if table.is_empty() {
                continue;
            }
            println!("Table (page {page})");
            println!();
            let columns = table.iter().map(Vec::len).max().unwrap_or(0);
            for (row_index, row) in table.iter().enumerate() {
                let cells: Vec<String> = (0..columns)
                    .map(|column| {
                        row.get(column)
                            .map(|text| markdown_cell(text))
                            .unwrap_or_default()
                    })
                    .collect();
                println!("| {} |", cells.join(" | "));
                if row_index == 0 {
                    println!(
                        "|{}|",
                        (0..columns).map(|_| " --- ").collect::<Vec<_>>().join("|")
                    );
                }
            }
            println!();
        }
    } else {
        for page in &pages_json {
            let number = page.get("page").and_then(|page| page.as_u64()).unwrap_or(0);
            if let Some(tables) = page.get("tables").and_then(|tables| tables.as_array()) {
                for table in tables {
                    println!(
                        "page {number}: box {} lines {} rows {} sample {:?}",
                        table
                            .get("box")
                            .map(|box_| box_.to_string())
                            .unwrap_or_default(),
                        table.get("lines").and_then(|v| v.as_u64()).unwrap_or(0),
                        table.get("rows").and_then(|v| v.as_u64()).unwrap_or(0),
                        table.get("sample").and_then(|v| v.as_str()).unwrap_or(""),
                    );
                }
            }
        }
    }
    ExitCode::SUCCESS
}

fn emit_markdown(
    path: &str,
    page_number: Option<u32>,
    page_filter: &Option<std::collections::BTreeSet<u32>>,
    args: &[String],
) -> ExitCode {
    use std::fmt::Write as _;
    let loaded = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular text: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let document = match loaded.graph() {
        Ok(graph) => graph,
        Err(error) => {
            eprintln!("torcular text: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let info = torcular_content::DocumentInfo {
        version: loaded.version().to_string(),
        pages: loaded.pages().to_vec(),
        diagnostics: Vec::new(),
    };
    const PT: f64 = 1_000_000.0;
    let mut body_size = 10.0f64;
    let mut size_counts: std::collections::BTreeMap<i64, usize> = std::collections::BTreeMap::new();
    let mut pages_layout = Vec::new();
    for page in &info.pages {
        if page_number.is_some_and(|number| page.index != number)
            || page_filter
                .as_ref()
                .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let mut interpreter = torcular_content::Interpreter::for_page(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
        );
        if interpreter.run_page(&document, page.object_id).is_err() {
            eprintln!("warning: page {}: cannot interpret page", page.index);
            continue;
        }
        let (layout, display) = interpreter.finish_page();
        let height_pt = (page.page_box.crop.top - page.page_box.crop.bottom) as f64 / PT;
        let (paragraphs, _, source_lines) =
            torcular_layout::build_paragraphs_full(&layout, height_pt);
        for paragraph in &paragraphs {
            if paragraph.class == torcular_layout::SemClass::Body {
                let key = (paragraph.size_pt * 4.0).round() as i64;
                *size_counts.entry(key).or_insert(0) += 1;
            }
        }
        pages_layout.push((page.index, paragraphs, source_lines, torcular_content::page_rules(&display)));
    }
    if let Some((key, _)) = size_counts.iter().max_by_key(|(_, count)| **count) {
        body_size = *key as f64 / 4.0;
    }
    let mut output = String::new();
    let mut first_page = true;
    for (page_index, paragraphs, source_lines, rules) in &pages_layout {
        let mut page_out = String::new();
        for (paragraph, lines) in paragraphs.iter().zip(source_lines) {
            use torcular_layout::SemClass;
            if matches!(
                paragraph.class,
                SemClass::Header | SemClass::Footer | SemClass::Abandon
            ) {
                continue;
            }
            if paragraph.line_anchored && lines.len() >= 2 {
                let grid = torcular_layout::grid_from_rules_and_text(
                    paragraph.region,
                    rules,
                    lines,
                );
                if let Some(cells) = grid
                    .as_ref()
                    .and_then(|grid| table_grid_cells(grid, lines))
                    .or_else(|| table_cells_from_lines(lines))
                {
                    if !cells.is_empty() {
                        let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
                        for (row_index, row) in cells.iter().enumerate() {
                            let row_text: Vec<String> = (0..columns)
                                .map(|column| {
                                    row.get(column)
                                        .map(|text| markdown_cell(text))
                                        .unwrap_or_default()
                                })
                                .collect();
                            let _ = writeln!(page_out, "| {} |", row_text.join(" | "));
                            if row_index == 0 {
                                let sep: Vec<&str> = (0..columns).map(|_| "---").collect();
                                let _ = writeln!(page_out, "| {} |", sep.join(" | "));
                            }
                        }
                        page_out.push('\n');
                        continue;
                    }
                }
            }
            let text = paragraph.text.display_text();
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            match paragraph.class {
                SemClass::Heading => {
                    let ratio = if body_size > 0.0 {
                        paragraph.size_pt / body_size
                    } else {
                        1.0
                    };
                    let marker = if ratio >= 1.6 {
                        "#"
                    } else if ratio >= 1.25 {
                        "##"
                    } else {
                        "###"
                    };
                    let _ = writeln!(page_out, "{marker} {trimmed}\n");
                }
                SemClass::ListItem => {
                    let _ = writeln!(page_out, "- {trimmed}\n");
                }
                SemClass::Code => {
                    let _ = writeln!(page_out, "```\n{trimmed}\n```\n");
                }
                SemClass::Caption => {
                    let _ = writeln!(page_out, "*{}*\n", trimmed.replace('*', "\\*"));
                }
                SemClass::Formula => {
                    let _ = writeln!(page_out, "$$ {trimmed} $$\n");
                }
                _ => {
                    let _ = writeln!(page_out, "{trimmed}\n");
                }
            }
        }
        if page_out.trim().is_empty() {
            continue;
        }
        if !first_page {
            output.push_str("---\n\n");
        }
        first_page = false;
        output.push_str(&page_out);
    }
    print!("{output}");
    ExitCode::SUCCESS
}

fn table_grid_cells(
    grid: &torcular_layout::TableGrid,
    lines: &[torcular_layout::SourceLine],
) -> Option<Vec<Vec<String>>> {
    if grid.cells.is_empty() {
        return None;
    }
    const PT: f64 = 1_000_000.0;
    let mut tops: Vec<i64> = grid.cells.iter().map(|cell| cell.top).collect();
    tops.sort_unstable_by(|a, b| b.cmp(a));
    tops.dedup();
    let mut lefts: Vec<i64> = grid.cells.iter().map(|cell| cell.left).collect();
    lefts.sort_unstable();
    lefts.dedup();
    if tops.is_empty() || lefts.is_empty() {
        return None;
    }
    let mut cells: Vec<Vec<(i64, i64, String)>> = vec![Vec::new(); tops.len() * lefts.len()];
    let mut any_text = false;
    for line in lines {
        for run in &line.runs_typography {
            if run.text.trim().is_empty() {
                continue;
            }
            let baseline = if run.baseline_pt > 0.0 {
                run.baseline_pt
            } else {
                line.baseline_pt
            };
            let y = (baseline * PT).round() as i64;
            let x = (run.x_pt * PT).round() as i64;
            let Some((row_index, column_index, _, _)) = grid
                .cells
                .iter()
                .filter(|cell| cell.bottom - 1_000 <= y && y <= cell.top + 1_000)
                .map(|cell| {
                    let distance = if x < cell.left {
                        cell.left - x
                    } else if x > cell.right {
                        x - cell.right
                    } else {
                        0
                    };
                    let row = tops.iter().position(|top| *top == cell.top).unwrap_or(0);
                    let column = lefts
                        .iter()
                        .position(|left| *left == cell.left)
                        .unwrap_or(0);
                    (row, column, distance, (cell.right - cell.left).max(1))
                })
                .min_by_key(|(_, _, distance, _)| *distance)
                .filter(|(_, _, distance, width)| *distance * 5 <= *width * 3)
            else {
                continue;
            };
            cells[row_index * lefts.len() + column_index].push((y, x, run.text.clone()));
            any_text = true;
        }
    }
    if !any_text {
        return None;
    }
    let mut out = Vec::with_capacity(tops.len());
    for row in 0..tops.len() {
        let mut out_row = Vec::with_capacity(lefts.len());
        for column in 0..lefts.len() {
            let mut runs = std::mem::take(&mut cells[row * lefts.len() + column]);
            runs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let mut text = String::new();
            let mut last_y: Option<i64> = None;
            for (y, _, run_text) in runs {
                if last_y.is_some_and(|last| (last - y).abs() > 1_000) {
                    text.push('\n');
                } else if !text.is_empty() && !text.ends_with('\n') {
                    text.push(' ');
                }
                text.push_str(run_text.trim());
                last_y = Some(y);
            }
            out_row.push(text.trim().to_string());
        }
        out.push(out_row);
    }
    Some(out)
}

/// Ruleless fallback: group lines into rows by baseline and cluster their
/// segment/run x intervals into columns, then fill rows x columns.
fn table_cells_from_lines(lines: &[torcular_layout::SourceLine]) -> Option<Vec<Vec<String>>> {
    struct Piece {
        baseline: f64,
        x: f64,
        width: f64,
        text: String,
    }
    let mut pieces = Vec::new();
    for line in lines {
        if !line.segments.is_empty() {
            for segment in &line.segments {
                let text = segment.text.trim();
                if text.is_empty() {
                    continue;
                }
                pieces.push(Piece {
                    baseline: line.baseline_pt,
                    x: segment.x_pt,
                    width: segment.width_pt.max(1.0),
                    text: text.to_string(),
                });
            }
        } else {
            for run in &line.runs_typography {
                let baseline = if run.baseline_pt > 0.0 {
                    run.baseline_pt
                } else {
                    line.baseline_pt
                };
                let size = if run.size_pt > 0.0 {
                    run.size_pt
                } else if line.size_pt > 0.0 {
                    line.size_pt
                } else {
                    10.0
                };
                let mut glyphs = run.glyphs.clone();
                glyphs.sort_by(|a, b| {
                    a.x_pt
                        .partial_cmp(&b.x_pt)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut x_start = f64::NAN;
                let mut x_end = f64::NAN;
                let mut text = String::new();
                let flush = |pieces: &mut Vec<Piece>,
                             x_start: &mut f64,
                             x_end: &mut f64,
                             text: &mut String| {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() && x_start.is_finite() {
                        pieces.push(Piece {
                            baseline,
                            x: *x_start,
                            width: (*x_end - *x_start).max(1.0),
                            text: trimmed.to_string(),
                        });
                    }
                    *x_start = f64::NAN;
                    *x_end = f64::NAN;
                    text.clear();
                };
                for glyph in &glyphs {
                    if glyph.x_pt.is_finite() && glyph.x_pt >= 0.0 {
                        if x_end.is_finite() && glyph.x_pt - x_end > (size * 1.2).max(2.0) {
                            flush(&mut pieces, &mut x_start, &mut x_end, &mut text);
                        }
                        if !x_start.is_finite() {
                            x_start = glyph.x_pt;
                        }
                        x_end = x_end.max(glyph.x_pt + glyph.advance_pt);
                        text.push_str(&glyph.text);
                    }
                }
                if glyphs.is_empty() {
                    let trimmed = run.text.trim();
                    if !trimmed.is_empty() {
                        pieces.push(Piece {
                            baseline,
                            x: run.x_pt,
                            width: run.advance_pt.max(1.0),
                            text: trimmed.to_string(),
                        });
                    }
                } else {
                    flush(&mut pieces, &mut x_start, &mut x_end, &mut text);
                }
            }
        }
    }
    if pieces.len() < 2 {
        return None;
    }
    let mut baselines: Vec<f64> = pieces.iter().map(|piece| piece.baseline).collect();
    baselines.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<f64> = Vec::new();
    for baseline in baselines {
        if rows.last().is_none_or(|last| (last - baseline).abs() > 3.0) {
            rows.push(baseline);
        }
    }
    if rows.len() < 2 {
        return None;
    }
    let mut intervals: Vec<(f64, f64)> = pieces
        .iter()
        .map(|piece| (piece.x, piece.x + piece.width))
        .collect();
    intervals.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for (left, right) in intervals {
        match columns.last_mut() {
            Some((_, column_right)) if left <= *column_right + 2.0 => {
                *column_right = column_right.max(right);
            }
            _ => columns.push((left, right)),
        }
    }
    if columns.len() < 2 {
        return None;
    }
    let mut grid = vec![vec![String::new(); columns.len()]; rows.len()];
    let mut occupied = 0usize;
    for piece in pieces {
        let row = rows
            .iter()
            .position(|baseline| (baseline - piece.baseline).abs() <= 3.0)
            .unwrap_or(0);
        let center = piece.x + piece.width / 2.0;
        let column = columns
            .iter()
            .position(|(left, right)| center >= *left && center <= *right)
            .or_else(|| {
                columns
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        let da = (center - (a.0 + a.1) / 2.0).abs();
                        let db = (center - (b.0 + b.1) / 2.0).abs();
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(index, _)| index)
            })
            .unwrap_or(0);
        let cell = &mut grid[row][column];
        if !cell.is_empty() {
            cell.push(' ');
        }
        cell.push_str(&piece.text);
        occupied += 1;
    }
    if occupied < 2 {
        return None;
    }
    Some(grid)
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn markdown_cell(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', "<br>")
}

/// Loads a `torcular-cell-grid-v1` JSON (written by `tools/slanet-cells.py`):
/// per page (1-based `page`), the detected tables and their cells.  All
/// coordinates are PDF points (y-up); the engine works in micro-points.
pub(crate) fn load_cell_grid(path: &str) -> Result<Vec<Vec<torcular_layout::TableGrid>>, String> {
    const PT: f64 = 1_000_000.0;
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let rect = |value: &serde_json::Value| -> Option<torcular_layout::Rect> {
        let array = value.as_array()?;
        if array.len() < 4 {
            return None;
        }
        let get = |index: usize| array[index].as_f64().map(|v| (v * PT).round() as i64);
        Some(torcular_layout::Rect {
            left: get(0)?,
            bottom: get(1)?,
            right: get(2)?,
            top: get(3)?,
        })
    };
    let mut pages: Vec<Vec<torcular_layout::TableGrid>> = Vec::new();
    let Some(entries) = value.get("pages").and_then(|pages| pages.as_array()) else {
        return Ok(pages);
    };
    for entry in entries {
        let page = entry
            .get("page")
            .and_then(|page| page.as_u64())
            .unwrap_or(0) as usize;
        if page == 0 {
            continue;
        }
        let mut grids = Vec::new();
        if let Some(tables) = entry.get("tables").and_then(|tables| tables.as_array()) {
            for table in tables {
                let Some(region) = table.get("box").and_then(rect) else {
                    continue;
                };
                let mut cells = Vec::new();
                if let Some(list) = table.get("cells").and_then(|cells| cells.as_array()) {
                    for cell in list {
                        if let Some(rect) = rect(cell) {
                            cells.push(torcular_layout::CellBox {
                                left: rect.left,
                                bottom: rect.bottom,
                                right: rect.right,
                                top: rect.top,
                            });
                        }
                    }
                }
                if !cells.is_empty() {
                    grids.push(torcular_layout::TableGrid { region, cells });
                }
            }
        }
        if pages.len() < page {
            pages.resize(page, Vec::new());
        }
        pages[page - 1] = grids;
    }
    Ok(pages)
}


/// Auto-detects a standalone CJK font from the system Noto collection.
/// Returns the raw bytes of the first subfont matching the language code.
/// Returns a single-face sfnt for a TTC, or the input unchanged for a plain
/// TTF/OTF.  The writer parses one face, and the system CJK fonts ship as
/// collections.
pub(crate) fn first_ttc_face(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 12 || &data[..4] != b"ttcf" {
        return Some(data.to_vec());
    }
    let be = |offset: usize| -> Option<u32> {
        let bytes = data.get(offset..offset + 4)?;
        Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let count = be(8)? as usize;
    if count == 0 {
        return None;
    }
    let face = be(12)? as usize;
    let version = be(face)?;
    let tables = u16::from_be_bytes([*data.get(face + 4)?, *data.get(face + 5)?]) as usize;
    let entry_selector = 15 - (tables as u16).leading_zeros() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = tables as u16 * 16 - search_range;
    let mut records = Vec::with_capacity(tables);
    for index in 0..tables {
        let base = face + 12 + index * 16;
        let tag = data.get(base..base + 4)?.to_vec();
        let checksum = be(base + 4)?;
        let offset = be(base + 8)? as usize;
        let length = be(base + 12)? as usize;
        if data.len() < offset + length {
            return None;
        }
        records.push((tag, checksum, &data[offset..offset + length]));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&(tables as u16).to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());
    let mut offset = 12 + tables * 16;
    let mut payload = Vec::new();
    for (tag, checksum, body) in &records {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        payload.extend_from_slice(body);
        let pad = (4 - body.len() % 4) % 4;
        payload.extend(std::iter::repeat(0u8).take(pad));
        offset += body.len() + pad;
    }
    out.extend_from_slice(&payload);
    Some(out)
}

pub(crate) fn auto_detect_cjk_font(lang: &str) -> Result<Vec<u8>, String> {
    let candidates = [
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            // The writer parses a single face; these fonts ship as
            // collections, so extract the first sfnt before handing it on.
            if let Some(face) = first_ttc_face(&bytes) {
                eprintln!("torcular translate-dual: using system font {path} for {lang}");
                return Ok(face);
            }
        }
    }
    Err(format!(
        "no system CJK font found for {lang}; pass a .otf/.ttf path explicitly"
    ))
}


/// Load the explicit paragraph→target file for the staged chain.  Accepts
/// either {"pairs":[{"id":12,"source":"...","target":"..."}]} or a plain
/// object {"12":"target"}.
pub(crate) fn load_paragraph_pairs(
    path: &str,
) -> Result<Vec<torcular_layout::ParagraphPair>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let mut pairs = Vec::new();
    if let Some(array) = value.get("pairs").and_then(|value| value.as_array()) {
        for item in array {
            let id = item
                .get("id")
                .and_then(|value| value.as_u64())
                .ok_or_else(|| "pair without an integer id".to_string())?
                as u32;
            let target = item
                .get("target")
                .and_then(|value| value.as_str())
                .ok_or_else(|| format!("pair {id} has no target"))?
                .to_string();
            let source = item
                .get("source")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            pairs.push(torcular_layout::ParagraphPair { id, source, target });
        }
    } else if let Some(object) = value.as_object() {
        for (key, target) in object {
            let id: u32 = key
                .parse()
                .map_err(|_| format!("{key}: not a paragraph id"))?;
            let target = target
                .as_str()
                .ok_or_else(|| format!("pair {id}: target is not a string"))?
                .to_string();
            pairs.push(torcular_layout::ParagraphPair {
                id,
                source: String::new(),
                target,
            });
        }
    } else {
        return Err("expected an object or a pairs array".to_string());
    }
    Ok(pairs)
}


pub(crate) fn layout_regions_page(
    path: &str,
    page: &torcular_content::PageInfo,
    document: &torcular_engine::Document,
    args: &[String],
) -> ExitCode {
    let search = font_search(args);
    let visibility = match annotation_visibility(args) {
        Ok(visibility) => visibility,
        Err(err) => {
            eprintln!("torcular layout regions: {err}");
            return ExitCode::from(2);
        }
    };
    let options = torcular_engine::DisplayOptions {
        fonts: &search,
        paint_glyphs: false,
        annotations: visibility,
        include_page_area_furniture: true,
        wrap_fixed: wrap_fixed_default(args),
        bind_datasets: true,
        paint_annotations: true,
    };
    let report = match document.page_display_list(page.index, &options) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("torcular layout regions: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let interpreter_diagnostics = report.diagnostics;
    for diagnostic in interpreter_diagnostics {
        eprintln!("warning: {diagnostic}");
    }
    let (layout, display_list) = (report.layout, report.display_list);
    let regions = torcular_content::page_regions(&layout, &display_list, page);

    let text_json: Vec<_> = regions
        .text_lines
        .iter()
        .map(|line| {
            serde_json::json!({
                "text": line.text,
                "bbox": [
                    points(line.bbox.left),
                    points(line.bbox.bottom),
                    points(line.bbox.right),
                    points(line.bbox.top),
                ],
                "angle_deg": line.angle_deg,
                "vertical": line.vertical,
                "rtl": line.rtl,
                "overlaps": line
                    .overlaps
                    .iter()
                    .map(|overlap| serde_json::json!({
                        "kind": overlap.kind.as_str(),
                        "ratio": round3(overlap.ratio),
                        "page_ratio": round3(overlap.page_ratio),
                        "background": overlap.background,
                    }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();

    let regions_json: Vec<_> = regions
        .regions
        .iter()
        .map(|region| {
            serde_json::json!({
                "kind": region.kind.as_str(),
                "bbox": [
                    points(region.bbox.left),
                    points(region.bbox.bottom),
                    points(region.bbox.right),
                    points(region.bbox.top),
                ],
                "ops": region.ops,
                "page_ratio": round3(region.page_ratio),
            })
        })
        .collect();

    let media = &page.page_box.media;
    let crop_box = &page.page_box.crop;
    let report = serde_json::json!({
        "schema": "torcular.layout-regions.v1",
        "page": page.index,
        "units": "pt",
        "origin": "bottom-left",
        "page_box": {
            "media": [points(media.left), points(media.bottom), points(media.right), points(media.top)],
            "crop": [points(crop_box.left), points(crop_box.bottom), points(crop_box.right), points(crop_box.top)],
            "rotate": page.page_box.rotate,
            "user_unit": page.page_box.user_unit_micro as f64 / 1_000_000.0,
        },
        "text_lines": text_json,
        "regions": regions_json,
    });
    match print_json_pretty(&report) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("torcular layout regions: JSON: {err}");
            ExitCode::from(1)
        }
    }
}


pub(crate) fn layout_dump(path: &str, page_number: u32, args: &[String], mode: LayoutMode) -> ExitCode {
    let document = if !force_eager(args) {
        match torcular_engine::Document::open_path_lazy(path, &engine_options(args)) {
            Ok(document) => document,
            Err(_) => match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
                Ok(document) => document,
                Err(err) => {
                    eprintln!("torcular layout dump: {path}: {err}");
                    return ExitCode::from(1);
                }
            },
        }
    } else {
        match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
            Ok(document) => document,
            Err(err) => {
                eprintln!("torcular layout dump: {path}: {err}");
                return ExitCode::from(1);
            }
        }
    };
    let page = match document.page_info(page_number) {
        Ok(page) => page,
        Err(_) => {
            // A recovered document with no usable page tree has no
            // comparable geometry; emit an empty layout like pdfium's
            // empty text page instead of refusing (pdfium-dump exits 0
            // with no glyphs).
            if document.page_count() == 0 {
                println!("{{ \"glyphs\": [] }}");
                return ExitCode::SUCCESS;
            }
            eprintln!(
                "torcular layout dump: {path}: page {page_number} not found (1..={})",
                document.page_count()
            );
            return ExitCode::from(1);
        }
    };
    layout_dump_page(path, &page, &document, args, mode)
}


pub(crate) fn layout_dump_page(
    path: &str,
    page: &torcular_content::PageInfo,
    document: &torcular_engine::Document,
    args: &[String],
    mode: LayoutMode,
) -> ExitCode {
    if mode == LayoutMode::Regions {
        return layout_regions_page(path, page, document, args);
    }
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    let (layout, diagnostics) = match document.text_page_layout_with_diagnostics(
        page.index,
        true,
        true,
        wrap_fixed_default(args),
        &search,
        &mut font_cache,
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    for diagnostic in diagnostics {
        eprintln!("warning: {diagnostic}");
    }
    let result = match mode {
        LayoutMode::Items => {
            let media = &page.page_box.media;
            let crop = &page.page_box.crop;
            let report = serde_json::json!({
                "schema": "torcular.layout-items.v4",
                "page": page.index,
                "units": "pt",
                "origin": "bottom-left",
                "page_box": {
                    "media": [points(media.left), points(media.bottom), points(media.right), points(media.top)],
                    "crop": [points(crop.left), points(crop.bottom), points(crop.right), points(crop.top)],
                    "rotate": page.page_box.rotate,
                    "user_unit": page.page_box.user_unit_micro as f64 / 1_000_000.0,
                },
                "items": layout.text_items(),
                "lines": layout.text_item_lines(),
            });
            print_json_pretty(&report)
        }
        LayoutMode::Regions => unreachable!("regions are handled before the text interpreter"),
        LayoutMode::Dump => {
            if args.iter().any(|arg| arg == "--items") {
                print_json_pretty(&layout.text_item_lines())
            } else {
                print_json_pretty(&layout)
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("torcular layout dump: JSON: {err}");
            ExitCode::from(1)
        }
    }
}


#[derive(Default)]
pub(crate) struct TextPageParts {
    records: Vec<serde_json::Value>,
    chunk: Option<serde_json::Value>,
    map_keys: Vec<String>,
}


pub(crate) fn text_page_parts(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    order: TextOrder,
    search: &torcular_content::FontSearch,
    font_cache: &mut torcular_content::FontCache,
    args: &[String],
    blocks: bool,
) -> Result<TextPageParts, String> {
    let layout = torcular_engine::text_page_layout_for(
        page,
        document,
        blocks,
        true,
        wrap_fixed_default(args),
        search,
        font_cache,
    )
    .map_err(|error| error.to_string())?;
    let mut parts = TextPageParts::default();
    if blocks {
        // Blocks feed the flat map; the same pass records the per-line
        // geometry the v2 map needs (page, bbox, size, face).
        // Item order carries the face and point size the writer needs to
        // keep the source style; the block loop below still keys the flat map.
        let text_page = layout.build_item_text_page();
        for block in &layout.blocks {
            let sources = block
                .lines
                .iter()
                .map(|line| line_text(&layout, line))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>();
            if !sources.is_empty() {
                parts.map_keys.push(sources.join(" "));
            }
        }
        for line in &text_page.lines {
            let text = line.text.as_str();
            if text.trim().is_empty() {
                continue;
            }
            parts.records.push(serde_json::json!({
                "page": page.index,
                "text": text,
                "bbox": [
                    points(line.bbox.left),
                    points(line.bbox.bottom),
                    points(line.bbox.right),
                    points(line.bbox.top),
                ],
                "fontName": line.font.as_deref(),
                "fontSize": points(line.font_size),
            }));
        }
        return Ok(parts);
    }
    let text_page = match order {
        TextOrder::Pdfium => layout.build_pdfium_text_page(),
        TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
        TextOrder::Item => layout.build_item_text_page(),
        TextOrder::Structure => torcular_engine::structure_text_page_for(page, document, &layout)
            .map_err(|error| error.to_string())?,
    };
    if let Some(chunk) = args.iter().any(|arg| arg == "--chunks").then(|| {
        let chunks = layout
            .build_pdfjs_chunks()
            .into_iter()
            .map(|chunk| {
                serde_json::json!({
                    "str": chunk.text,
                    "dir": match chunk.dir {
                        torcular_layout::TextDirection::Ltr => "ltr",
                        torcular_layout::TextDirection::Rtl => "rtl",
                    },
                    "width": points(chunk.width),
                    "height": points(chunk.height),
                    "transform": chunk.transform.iter().map(|value| points(*value)).collect::<Vec<_>>(),
                    "fontName": chunk.font.as_ref(),
                    "fontSize": points(chunk.font_size),
                    "hasEOL": chunk.has_eol,
                    "bbox": [
                        points(chunk.bbox.left),
                        points(chunk.bbox.bottom),
                        points(chunk.bbox.right),
                        points(chunk.bbox.top),
                    ],
                })
            })
            .collect::<Vec<_>>();
        serde_json::json!({ "page": page.index, "chunks": chunks })
    }) {
        parts.chunk = Some(chunk);
    }
    for line in &text_page.lines {
        let text = line.text.as_str();
        if text.trim().is_empty() {
            continue;
        }
        parts.map_keys.push(text.to_string());
        parts.records.push(serde_json::json!({
            "page": page.index,
            "text": text,
            "baseline": points(line.baseline),
            "bbox": [
                points(line.bbox.left),
                points(line.bbox.bottom),
                points(line.bbox.right),
                points(line.bbox.top),
            ],
            "transform": line.transform.map(|matrix| matrix.iter().map(|value| points(*value)).collect::<Vec<_>>()),
            "fontName": line.font.as_deref(),
            "dir": line.dir.map(|dir| match dir {
                torcular_layout::TextDirection::Ltr => "ltr",
                torcular_layout::TextDirection::Rtl => "rtl",
            }),
            "fontSize": points(line.font_size),
            "hasEOL": line.has_eol,
            "charBoxes": line.char_boxes.iter().map(|box_| [
                points(box_.left),
                points(box_.bottom),
                points(box_.right),
                points(box_.top),
            ]).collect::<Vec<_>>(),
            "objectRects": line.object_rects.iter().map(|box_| [
                points(box_.left),
                points(box_.bottom),
                points(box_.right),
                points(box_.top),
            ]).collect::<Vec<_>>(),
        }));
    }
    Ok(parts)
}


pub(crate) fn extract_text(path: &str, page_number: Option<u32>, args: &[String]) -> ExitCode {
    let json_only = args.iter().any(|arg| arg == "--json");
    let jsonl = args.iter().any(|arg| arg == "--jsonl");
    if json_only && jsonl {
        eprintln!("torcular text: --json and --jsonl cannot be combined");
        return ExitCode::from(2);
    }
    if std::path::Path::new(path).is_dir() {
        let mut entries: Vec<std::path::PathBuf> = match std::fs::read_dir(path) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|entry| entry.is_file())
                .collect(),
            Err(error) => {
                eprintln!("torcular text: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        entries.sort();
        if jsonl {
            let jobs = match flag_value(args, "--jobs") {
                Some(value) => match value.parse::<usize>() {
                    Ok(value) if value >= 1 => value.min(256),
                    _ => {
                        eprintln!("torcular text: --jobs must be a positive integer");
                        return ExitCode::from(2);
                    }
                },
                None => 1,
            };
            if jobs > 1 && entries.len() > 1 {
                return emit_directory_jsonl_parallel(&entries, page_number, args, jobs);
            }
        }
        for entry in entries {
            let child = entry.to_string_lossy();
            let code = extract_text(&child, page_number, args);
            if code != ExitCode::SUCCESS {
                return code;
            }
        }
        return ExitCode::SUCCESS;
    }
    let json = json_only || jsonl;
    let map = args.iter().any(|arg| arg == "--map");
    let blocks = args.iter().any(|arg| arg == "--blocks");
    let chunks = args.iter().any(|arg| arg == "--chunks");
    let markdown = args.iter().any(|arg| arg == "--markdown");
    let plain_output = !json && !map && !blocks && !chunks;
    if json && map || chunks && (json || map || blocks) {
        eprintln!("torcular text: --json, --jsonl, --map and --chunks cannot be combined");
        return ExitCode::from(2);
    }
    if markdown && (json || map || blocks || chunks) {
        eprintln!("torcular text: --markdown cannot be combined with other output modes");
        return ExitCode::from(2);
    }
    if blocks && !map {
        eprintln!("torcular text: --blocks requires --map");
        return ExitCode::from(2);
    }

    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular text: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    if path == "-" {
        if markdown {
            eprintln!("torcular text: --markdown does not support stdin input");
            return ExitCode::from(2);
        }
        let mut bytes = Vec::new();
        if let Err(error) = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut bytes) {
            eprintln!("torcular text: <stdin>: {error}");
            return ExitCode::from(1);
        }
        let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular text: <stdin>: {error}");
                return ExitCode::from(1);
            }
        };
        let graph = match document.graph() {
            Ok(graph) => graph,
            Err(error) => {
                eprintln!("torcular text: <stdin>: {error}");
                return ExitCode::from(1);
            }
        };
        return emit_text_pages(
            "<stdin>",
            &graph,
            document.pages(),
            page_number,
            &page_filter,
            json,
            map,
            blocks,
            args,
        );
    }
    if markdown {
        return emit_markdown(path, page_number, &page_filter, args);
    }
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular text: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let selected = |page: &torcular_content::PageInfo| {
        page_number.is_none_or(|number| page.index == number)
            && page_filter
                .as_ref()
                .is_none_or(|filter| filter.contains(&page.index))
    };

    let options = engine_options(args);

    // One selected page is the common `torcular text file.pdf N` case and
    // the case where an on-demand closure cannot re-fetch shared resources
    // repeatedly; multi-page scans keep the eager loader.
    if !force_eager(args) {
        if let Ok(document) = torcular_engine::Document::open_path_lazy(path, &options) {
            let pages: Vec<torcular_content::PageInfo> = document
                .pages()
                .iter()
                .filter(|page| selected(page))
                .cloned()
                .collect();
            if pages.len() == 1 {
                let scoped = if order == TextOrder::Structure {
                    document.page_document_with_structure(pages[0].index)
                } else {
                    document.page_document(pages[0].index)
                };
                if let Ok(scoped) = scoped {
                    return emit_text_pages(
                        path,
                        &scoped,
                        document.pages(),
                        page_number,
                        &page_filter,
                        json,
                        map,
                        blocks,
                        args,
                    );
                }
            } else if pages.len() > 1 && (json || map || blocks || chunks) {
                let search = font_search(args);
                let mut records = Vec::new();
                let mut chunk_pages = Vec::new();
                let mut map_out = std::collections::BTreeMap::new();
                for page in &pages {
                    let scoped = if order == TextOrder::Structure {
                        document.page_document_with_structure(page.index)
                    } else {
                        document.page_document(page.index)
                    };
                    let Ok(scoped) = scoped else {
                        eprintln!("warning: page {}: cannot load page document", page.index);
                        continue;
                    };
                    {
                        let document = &scoped;
                        let mut font_cache = torcular_content::FontCache::new();
                        match text_page_parts(
                            &document,
                            page,
                            order,
                            &search,
                            &mut font_cache,
                            args,
                            blocks,
                        ) {
                            Ok(parts) => {
                                records.extend(parts.records);
                                if let Some(chunk) = parts.chunk {
                                    chunk_pages.push(chunk);
                                }
                                for key in parts.map_keys {
                                    map_out.entry(key).or_insert_with(String::new);
                                }
                            }
                            Err(error) => eprintln!("warning: page {}: {error}", page.index),
                        }
                    }
                    document.clear_page_caches();
                }
                let v2 = map && blocks;
                    let v2_json = v2.then(|| {
                        let mut pages: Vec<serde_json::Value> = Vec::new();
                        for record in &records {
                            let page_no = record["page"].as_u64().unwrap_or(0);
                            let source = record["text"].as_str().unwrap_or("");
                            let bbox = record["bbox"].clone();
                            let size = record["fontSize"].as_f64().unwrap_or(0.0);
                            let font = record["fontName"].clone();
                            if let Some(last) = pages.last_mut() {
                                if last["page"].as_u64() == Some(page_no) {
                                    last["segments"].as_array_mut().unwrap().push(
                                        serde_json::json!({
                                                                                        "bbox": bbox,
                                            "source": source,
                                            "target": "",
                                            "style": { "size": size, "font": font },
                                        }),
                                    );
                                    continue;
                                }
                            }
                            pages.push(serde_json::json!({
                                "page": page_no,
                                "segments": [serde_json::json!({
                                                                        "bbox": bbox,
                                    "source": source,
                                    "target": "",
                                    "style": { "size": size, "font": font },
                                })],
                            }));
                        }
                        serde_json::json!({
                            "schema": "torcular.translate-map.v2",
                            "pages": pages,
                        })
                    });
                    let output = if chunks {
                        print_json_pretty(&chunk_pages)
                    } else if v2 {
                        print_json_pretty(&v2_json.unwrap_or_default())
                    } else if map {
                        print_json_pretty(&map_out)
                    } else if args.iter().any(|arg| arg == "--jsonl") {
                        print_jsonl_records(&records, path)
                    } else {
                        print_json_pretty(&records)
                    };
                    return match output {
                        Ok(()) => ExitCode::SUCCESS,
                        Err(error) => {
                            eprintln!("torcular text: JSON: {error}");
                            ExitCode::from(1)
                        }
                    };
                } else if plain_output && pages.len() > 1 {
                    // Multi-page plain text is the memory-sensitive scan:
                    // load one page document at a time instead of the whole
                    // file; the JSON/map/chunks branch above does the same and
                    // only keeps the per-page records.
                    let mut first = true;
                    for page in &pages {
                        let scoped = if order == TextOrder::Structure {
                            document.page_document_with_structure(page.index)
                        } else {
                            document.page_document(page.index)
                        };
                        let Ok(scoped) = scoped else {
                            eprintln!("warning: page {}: cannot load page document", page.index);
                            continue;
                        };
                        if !first {
                            println!();
                        }
                        first = false;
                        let result = emit_text_pages(
                            path,
                            &scoped,
                            std::slice::from_ref(page),
                            Some(page.index),
                            &None,
                            false,
                            false,
                            false,
                            args,
                        );
                        if result != ExitCode::SUCCESS {
                            return result;
                        }
                        document.clear_page_caches();
                    }
                    return ExitCode::SUCCESS;
                }
            }
        }

    let document = match torcular_engine::Document::open_path_with(path, &options) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let graph = match document.graph() {
        Ok(graph) => graph,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(number) = page_number {
        if !document.pages().iter().any(|page| page.index == number) {
            // A multi-page XFA template has one PDF page; map the requested
            // XFA page onto it so the template page is extracted.
            match document.page_info(number) {
                Ok(page) => {
                    let single = [page];
                    return emit_text_pages(
                        path,
                        &graph,
                        &single,
                        page_number,
                        &page_filter,
                        json,
                        map,
                        blocks,
                        args,
                    );
                }
                Err(_) => {
                    eprintln!(
                        "torcular text: {path}: page {number} not found (1..={})",
                        document.page_count()
                    );
                    return ExitCode::from(1);
                }
            }
        }
    }
    emit_text_pages(
        path,
        &graph,
        document.pages(),
        page_number,
        &page_filter,
        json,
        map,
        blocks,
        args,
    )
}


fn collect_jsonl_lines(
    path: &str,
    page_number: Option<u32>,
    args: &[String],
) -> Result<Vec<String>, String> {
    let document = torcular_engine::Document::open_path_with(path, &engine_options(args))
        .map_err(|error| error.to_string())?;
    let graph = document.graph().map_err(|error| error.to_string())?;
    let order = parse_text_order(args)?;
    let page_filter = parse_page_range(flag_value(args, "--pages"))?;
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    let mut records = Vec::new();
    for page in document.pages() {
        if page_number.is_some_and(|number| page.index != number)
            || page_filter
                .as_ref()
                .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let parts = text_page_parts(
            &graph,
            page,
            order,
            &search,
            &mut font_cache,
            args,
            false,
        )?;
        records.extend(parts.records);
    }
    let mut lines = Vec::with_capacity(records.len());
    for record in records {
        let line = match record.as_object() {
            Some(object) => {
                let mut object = object.clone();
                object.insert(
                    "file".to_string(),
                    serde_json::Value::String(path.to_string()),
                );
                serde_json::Value::Object(object)
            }
            None => serde_json::json!({ "file": path, "record": record }),
        };
        lines.push(serde_json::to_string(&line).map_err(|error| error.to_string())?);
    }
    Ok(lines)
}

fn emit_directory_jsonl_parallel(
    entries: &[std::path::PathBuf],
    page_number: Option<u32>,
    args: &[String],
    jobs: usize,
) -> ExitCode {
    let worker_count = jobs.min(entries.len());
    let results: Vec<Result<Vec<String>, String>> = std::thread::scope(|scope| {
        let chunk_size = entries.len().div_ceil(worker_count);
        let mut handles = Vec::new();
        for chunk in entries.chunks(chunk_size) {
            handles.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|entry| {
                        let child = entry.to_string_lossy();
                        collect_jsonl_lines(&child, page_number, args)
                    })
                    .collect::<Vec<_>>()
            }));
        }
        let mut collected = Vec::new();
        for handle in handles {
            match handle.join() {
                Ok(chunk) => collected.extend(chunk),
                Err(_) => collected.push(Err("worker thread panicked".to_string())),
            }
        }
        collected
    });
    for result in results {
        match result {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
            }
            Err(error) => {
                eprintln!("torcular text: {error}");
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
}

fn print_jsonl_records(records: &[serde_json::Value], path: &str) -> serde_json::Result<()> {
    for record in records {
        let line = match record.as_object() {
            Some(object) => {
                let mut object = object.clone();
                object.insert(
                    "file".to_string(),
                    serde_json::Value::String(path.to_string()),
                );
                serde_json::Value::Object(object)
            }
            None => serde_json::json!({ "file": path, "record": record }),
        };
        let text = serde_json::to_string(&line)?;
        println!("{text}");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_text_pages(
    path: &str,
    document: &torcular_syntax::Document,
    pages: &[torcular_content::PageInfo],
    page_number: Option<u32>,
    page_filter: &Option<std::collections::BTreeSet<u32>>,
    json: bool,
    map: bool,
    blocks: bool,
    args: &[String],
) -> ExitCode {
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular text: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    // Plain text is written as pages finish instead of retaining every line
    // until the end; trailing page separators are discarded at EOF.
    let chunks = args.iter().any(|arg| arg == "--chunks");
    let plain_output = !json && !map && !blocks && !chunks;
    let stdout = std::io::stdout();
    let mut plain_out = std::io::BufWriter::new(stdout.lock());
    let mut pending_blank_lines = 0usize;
    let mut plain = Vec::new();
    let mut records = Vec::new();
    let mut chunk_pages = Vec::new();
    let mut map_out = std::collections::BTreeMap::new();
    let mut map_pages: Vec<serde_json::Value> = Vec::new();
    let mut recycled_page: Option<torcular_layout::LayoutPage> = None;
    let mut failed_pages = 0usize;
    let mut succeeded_pages = 0usize;
    for page in pages.iter().filter(|page| {
        page_number.is_none_or(|number| page.index == number)
            && page_filter
                .as_ref()
                .is_none_or(|filter| filter.contains(&page.index))
    }) {
        let mut layout = match torcular_engine::text_page_layout_for(
            page,
            document,
            blocks,
            true,
            wrap_fixed_default(args),
            &search,
            &mut font_cache,
        ) {
            Ok(layout) => layout,
            Err(err) => {
                eprintln!("warning: page {}: {err}", page.index);
                failed_pages += 1;
                continue;
            }
        };
        if blocks {
            // Item order carries the face and point size for the v2 style.
            let text_page = layout.build_item_text_page();
            let mut segments = Vec::new();
            for line in &text_page.lines {
                let text = line.text.as_str();
                if text.trim().is_empty() {
                    continue;
                }
                map_out.entry(text.to_string()).or_insert_with(String::new);
                let size = if line.font_size > 0 {
                    points(line.font_size)
                } else {
                    0.0
                };
                segments.push(serde_json::json!({
                                        "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "source": text,
                    "target": "",
                    "style": { "size": size, "font": line.font },
                }));
            }
            if !segments.is_empty() {
                map_pages.push(serde_json::json!({
                    "page": page.index,
                    "segments": segments,
                }));
            }
            recycled_page = Some(layout);
            succeeded_pages += 1;
            continue;
        }
        let text_page = match order {
            TextOrder::Pdfium => layout.build_pdfium_text_page(),
            TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
            TextOrder::Item => layout.build_item_text_page(),
            TextOrder::Structure => match torcular_engine::structure_text_page_for(page, document, &layout) {
                Ok(page) => page,
                Err(message) => {
                    eprintln!("torcular text: page {}: {message}", page.index);
                    failed_pages += 1;
                    continue;
                }
            },
        };
        if chunks {
            let page_chunks = layout
                .build_pdfjs_chunks()
                .into_iter()
                .map(|chunk| {
                    serde_json::json!({
                        "str": chunk.text,
                        "dir": match chunk.dir {
                            torcular_layout::TextDirection::Ltr => "ltr",
                            torcular_layout::TextDirection::Rtl => "rtl",
                        },
                        "width": points(chunk.width),
                        "height": points(chunk.height),
                        "transform": chunk.transform.iter().map(|value| points(*value)).collect::<Vec<_>>(),
                        "fontName": chunk.font.as_ref(),
                        "fontSize": points(chunk.font_size),
                        "hasEOL": chunk.has_eol,
                        "bbox": [
                            points(chunk.bbox.left),
                            points(chunk.bbox.bottom),
                            points(chunk.bbox.right),
                            points(chunk.bbox.top),
                        ],
                    })
                })
                .collect::<Vec<_>>();
            chunk_pages.push(serde_json::json!({
                "page": page.index,
                "chunks": page_chunks,
            }));
            recycled_page = Some(layout);
            succeeded_pages += 1;
            continue;
        }
        for line in &text_page.lines {
            let text = line.text.as_str();
            if text.trim().is_empty() {
                continue;
            }
            if map {
                map_out.entry(text.to_string()).or_insert_with(String::new);
            } else if json {
                records.push(serde_json::json!({
                    "page": page.index,
                    "text": text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "transform": line.transform.map(|matrix| {
                        matrix
                            .iter()
                            .map(|value| points(*value))
                            .collect::<Vec<_>>()
                    }),
                    "fontName": line.font.as_deref(),
                    "dir": line.dir.map(|dir| match dir {
                        torcular_layout::TextDirection::Ltr => "ltr",
                        torcular_layout::TextDirection::Rtl => "rtl",
                    }),
                    "fontSize": points(line.font_size),
                    "hasEOL": line.has_eol,
                    "charBoxes": line.char_boxes.iter().map(|box_| [
                        points(box_.left),
                        points(box_.bottom),
                        points(box_.right),
                        points(box_.top),
                    ]).collect::<Vec<_>>(),
                    "objectRects": line.object_rects.iter().map(|box_| [
                        points(box_.left),
                        points(box_.bottom),
                        points(box_.right),
                        points(box_.top),
                    ]).collect::<Vec<_>>(),
                }));
            } else if plain_output {
                for _ in 0..pending_blank_lines {
                    let _ = writeln!(plain_out);
                }
                pending_blank_lines = 0;
                let _ = writeln!(plain_out, "{text}");
            } else {
                plain.push(text.to_string());
            }
        }
        if plain_output {
            pending_blank_lines += 1;
        } else if !json && !map {
            plain.push(String::new());
        }
        recycled_page = Some(layout);
        succeeded_pages += 1;
    }
    if failed_pages > 0 && succeeded_pages == 0 {
        eprintln!("torcular text: all {failed_pages} selected page(s) failed");
        return ExitCode::from(1);
    }

    if chunks {
        match print_json_pretty(&chunk_pages) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if map && blocks {
        let v2 = serde_json::json!({
            "schema": "torcular.translate-map.v2",
            "pages": map_pages,
        });
        match print_json_pretty(&v2) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if map {
        match print_json_pretty(&map_out) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if json {
        let outcome = if args.iter().any(|arg| arg == "--jsonl") {
            print_jsonl_records(&records, path)
        } else {
            print_json_pretty(&records)
        };
        match outcome {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if plain_output {
        let _ = plain_out.flush();
    } else {
        // Drop the trailing blank separator so the last page ends cleanly.
        while plain.last().is_some_and(String::is_empty) {
            plain.pop();
        }
        for line in plain {
            println!("{line}");
        }
    }
    let _ = path;
    ExitCode::SUCCESS
}


/// One record per matching line (the historical shape) plus a `matches` array
/// of character-level hits in JSON mode.
pub(crate) fn search_records(
    text_page: &torcular_layout::TextPage,
    page_index: u32,
    query: &str,
    policy: &torcular_layout::search::SearchPolicy,
    json: bool,
) -> Vec<serde_json::Value> {
    let mut records = Vec::new();
    if query.is_empty() {
        for line in text_page.lines.iter().filter(|line| !line.text.trim().is_empty()) {
            records.push(if json {
                serde_json::json!({
                    "page": page_index,
                    "text": line.text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "matches": [],
                })
            } else {
                serde_json::json!({ "page": page_index, "text": line.text })
            });
        }
        return records;
    }
    let hits =
        torcular_layout::search::search_text_page(text_page, page_index, query, policy);
    let mut index = 0usize;
    while index < hits.len() {
        let line_index = hits[index].line as usize;
        let mut end = index + 1;
        while end < hits.len() && hits[end].line as usize == line_index {
            end += 1;
        }
        let line = &text_page.lines[line_index];
        if !line.text.trim().is_empty() {
            records.push(if json {
                let matches: Vec<serde_json::Value> = hits[index..end]
                    .iter()
                    .map(|hit| {
                        serde_json::json!({
                            "start": hit.match_start,
                            "length": hit.match_length,
                            "charIndices": hit.char_indices,
                            "rect": [
                                points(hit.rect.left),
                                points(hit.rect.bottom),
                                points(hit.rect.right),
                                points(hit.rect.top),
                            ],
                        })
                    })
                    .collect();
                serde_json::json!({
                    "page": page_index,
                    "text": line.text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "matches": matches,
                })
            } else {
                serde_json::json!({ "page": page_index, "text": line.text })
            });
        }
        index = end;
    }
    records
}


pub(crate) fn search_page(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    order: TextOrder,
    search: &torcular_content::FontSearch,
    font_cache: &mut torcular_content::FontCache,
    needle: &str,
    policy: &torcular_layout::search::SearchPolicy,
    json: bool,
) -> Result<Vec<serde_json::Value>, String> {
    let layout =
        torcular_engine::text_page_layout_for(page, document, false, true, false, search, font_cache)
            .map_err(|error| error.to_string())?;
    let text_page = match order {
        TextOrder::Pdfium => layout.build_pdfium_text_page(),
        TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
        TextOrder::Item => layout.build_item_text_page(),
        TextOrder::Structure => torcular_engine::structure_text_page_for(page, document, &layout)
            .map_err(|error| error.to_string())?,
    };
    let mut records = Vec::new();
    records.extend(search_records(&text_page, page.index, needle, policy, json));
    Ok(records)
}


pub(crate) fn search_text(path: &str, query: &str, args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular search: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular search: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let policy = torcular_layout::search::SearchPolicy {
        match_case: args.iter().any(|arg| arg == "--match-case"),
        whole_word: args.iter().any(|arg| arg == "--whole-word"),
        page_range: None,
        max_hits: None,
        diacritics: args.iter().any(|arg| arg == "--ignore-diacritics"),
        alternatives: args.iter().any(|arg| arg == "--any"),
    };
    let needle = query;
    let search = font_search(args);
    let print_records = |records: &[serde_json::Value], json: bool| -> ExitCode {
        if json {
            match serde_json::to_string_pretty(records) {
                Ok(text) => println!("{text}"),
                Err(err) => {
                    eprintln!("torcular search: JSON: {err}");
                    return ExitCode::from(1);
                }
            }
        } else {
            for record in records {
                let page = record["page"].as_u64().unwrap_or(0);
                let text = record["text"].as_str().unwrap_or_default();
                println!("{page}: {text}");
            }
        }
        ExitCode::SUCCESS
    };
    if !force_eager(args) {
        if let Ok(document) =
            torcular_engine::Document::open_path_lazy(path, &engine_options(args))
        {
            let pages: Vec<torcular_content::PageInfo> = document
                .pages()
                .iter()
                .filter(|page| {
                    page_filter
                        .as_ref()
                        .is_none_or(|filter| filter.contains(&page.index))
                })
                .cloned()
                .collect();
            let mut records = Vec::new();
            for page in &pages {
                let scoped = if order == TextOrder::Structure {
                    document.page_document_with_structure(page.index)
                } else {
                    document.page_document(page.index)
                };
                let Ok(scoped) = scoped else {
                    eprintln!("warning: page {}: cannot load page document", page.index);
                    continue;
                };
                let mut font_cache = torcular_content::FontCache::new();
                match search_page(
                    &scoped,
                    page,
                    order,
                    &search,
                    &mut font_cache,
                    needle,
                    &policy,
                    json,
                ) {
                    Ok(mut hits) => records.append(&mut hits),
                    Err(error) => eprintln!("warning: page {}: {error}", page.index),
                }
                document.clear_page_caches();
            }
            let code = print_records(&records, json);
            if code != ExitCode::SUCCESS {
                return code;
            }
            return if records.is_empty() {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            };
        }
    }
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let graph = match document.graph() {
        Ok(graph) => graph,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let mut font_cache = torcular_content::FontCache::new();
    let mut records = Vec::new();
    let mut found = false;
    for page in document.pages().iter().filter(|page| {
        page_filter
            .as_ref()
            .is_none_or(|filter| filter.contains(&page.index))
    }) {
        match search_page(
            &graph,
            page,
            order,
            &search,
            &mut font_cache,
            needle,
            &policy,
            json,
        ) {
            Ok(hits) => {
                found |= !hits.is_empty();
                records.extend(hits);
            }
            Err(message) => eprintln!("torcular search: page {}: {message}", page.index),
        }
    }
    let code = print_records(&records, json);
    if code != ExitCode::SUCCESS {
        return code;
    }
    if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}