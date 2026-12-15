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
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular tables: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match file.document_with_password(password(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    const PT: f64 = 1_000_000.0;
    let mut pages_json: Vec<serde_json::Value> = Vec::new();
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
        if interpreter.run_page(&document, page.object_id).is_err() {
            continue;
        }
        let layout = interpreter.finish();
        let height_pt = (page.page_box.crop.top - page.page_box.crop.bottom) as f64 / PT;
        let (paragraphs, _, source_lines) =
            torcular_layout::build_paragraphs_full(&layout, height_pt);
        let mut tables: Vec<serde_json::Value> = Vec::new();
        for (paragraph, lines) in paragraphs.iter().zip(&source_lines) {
            if !paragraph.line_anchored || lines.len() < 2 {
                continue;
            }
            let round = |value: i64| ((value as f64 / PT) * 100.0).round() / 100.0;
            tables.push(serde_json::json!({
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
            }));
        }
        if !tables.is_empty() {
            pages_json.push(serde_json::json!({ "page": page.index, "tables": tables }));
        }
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
    document: &torcular_syntax::Document,
    args: &[String],
) -> ExitCode {
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    interpreter.set_paint_glyphs(false);
    let visibility = match annotation_visibility(args) {
        Ok(visibility) => visibility,
        Err(err) => {
            eprintln!("torcular layout regions: {err}");
            return ExitCode::from(2);
        }
    };
    interpreter.set_annotation_visibility(visibility);
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        path,
        true,
        true,
        wrap_fixed_default(args),
    ) {
        eprintln!("torcular layout regions: {path}: {err}");
        return ExitCode::from(1);
    }
    if let Err(err) = interpreter.run_annotations(document, page.object_id, &search) {
        eprintln!("warning: annotation appearances: {err}");
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let (layout, display_list) = interpreter.finish_page();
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
    if !force_eager(args) {
        if let Some((document, page, _pages)) = lazy_page(path, page_number, password(args)) {
            return layout_dump_page(path, &page, &document, args, mode);
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let page = match info.pages.iter().find(|page| page.index == page_number) {
        Some(page) => page.clone(),
        None => match xfa_virtual_page(&document, &info, page_number) {
            Some(page) => page,
            None => {
                // A recovered document with no usable page tree has no
                // comparable geometry; emit an empty layout like pdfium's
                // empty text page instead of refusing (pdfium-dump exits 0
                // with no glyphs).
                if info.pages.is_empty() {
                    println!("{{ \"glyphs\": [] }}");
                    return ExitCode::SUCCESS;
                }
                eprintln!(
                    "torcular layout dump: {path}: page {page_number} not found (1..={})",
                    info.pages.len()
                );
                return ExitCode::from(1);
            }
        },
    };
    layout_dump_page(path, &page, &document, args, mode)
}


pub(crate) fn layout_dump_page(
    path: &str,
    page: &torcular_content::PageInfo,
    document: &torcular_syntax::Document,
    args: &[String],
    mode: LayoutMode,
) -> ExitCode {
    if mode == LayoutMode::Regions {
        return layout_regions_page(path, page, document, args);
    }
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_text_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        path,
        true,
        true,
        wrap_fixed_default(args),
    ) {
        eprintln!("torcular layout dump: {path}: {err}");
        return ExitCode::from(1);
    }
    if interpreter.glyph_count() == 0
        && torcular_content::page_is_xfa_fallback(document, page.object_id)
    {
        // A script-only/broken dynamic XFA template lays out no glyphs; keep
        // the placeholder page's text for layout-dump consumers (T2).
        drop(interpreter);
        let mut fallback = torcular_content::Interpreter::for_text_with_search(
            document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &search,
        );
        if let Err(err) = fallback.run_page(document, page.object_id) {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
        interpreter = fallback;
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let layout = interpreter.finish();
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
    let page_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
    let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
        document,
        page.object_id,
        page_layout,
        search,
        font_cache,
    );
    interpreter.set_duplicate_flags(false);
    interpreter.set_line_text(false);
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        search,
        "text",
        true,
        true,
        wrap_fixed_default(args),
    )
    .map_err(|error| error.to_string())?;
    if interpreter.glyph_count() == 0
        && torcular_content::page_is_xfa_fallback(document, page.object_id)
    {
        drop(interpreter);
        let fallback_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
        let mut fallback = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            document,
            page.object_id,
            fallback_layout,
            search,
            font_cache,
        );
        fallback.set_duplicate_flags(false);
        fallback.set_line_text(false);
        fallback.set_paint_glyphs(false);
        fallback
            .run_page(document, page.object_id)
            .map_err(|error| error.to_string())?;
        interpreter = fallback;
    }
    let layout = if blocks {
        interpreter.finish()
    } else {
        interpreter.finish_ungrouped()
    };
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
        TextOrder::Structure => {
            torcular_content::textpage::structure_text_page(document, page.object_id, &layout)?
        }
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
    let json = args.iter().any(|arg| arg == "--json");
    let map = args.iter().any(|arg| arg == "--map");
    let blocks = args.iter().any(|arg| arg == "--blocks");
    let chunks = args.iter().any(|arg| arg == "--chunks");
    let plain_output = !json && !map && !blocks && !chunks;
    if json && map || chunks && (json || map || blocks) {
        eprintln!("torcular text: --json, --map and --chunks cannot be combined");
        return ExitCode::from(2);
    }
    if blocks && !map {
        eprintln!("torcular text: --blocks requires --map");
        return ExitCode::from(2);
    }

    let pubsec_pem = match flag_value(args, "--pubsec-key") {
        Some(key_path) => match std::fs::read_to_string(key_path) {
            Ok(pem) => Some(pem),
            Err(error) => {
                eprintln!("torcular text: {key_path}: {error}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular text: --pages: {message}");
            return ExitCode::from(2);
        }
    };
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

    // One selected page is the common `torcular text file.pdf N` case and
    // the case where an on-demand closure cannot re-fetch shared resources
    // repeatedly; multi-page scans keep the eager loader.
    if !force_eager(args) && pubsec_pem.is_none() {
        if let Ok(mut lazy) =
            torcular_syntax::LazyDocument::open_file_with_password(path, password(args))
        {
            if let Ok(info) = torcular_content::document_info(lazy.shell()) {
                let pages: Vec<torcular_content::PageInfo> = info
                    .pages
                    .iter()
                    .filter(|page| selected(page))
                    .cloned()
                    .collect();
                if pages.len() == 1 {
                    let document = if order == TextOrder::Structure {
                        lazy.page_document_with_structure(pages[0].object_id)
                    } else {
                        lazy.page_document(pages[0].object_id)
                    };
                    if let Ok(document) = document {
                        return emit_text_pages(
                            path,
                            &document,
                            &info,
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
                        let document = if order == TextOrder::Structure {
                            lazy.page_document_with_structure(page.object_id)
                        } else {
                            lazy.page_document(page.object_id)
                        };
                        let Ok(document) = document else {
                            eprintln!("warning: page {}: cannot load page document", page.index);
                            continue;
                        };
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
                        lazy.clear_page_caches();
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
                        let document = if order == TextOrder::Structure {
                            lazy.page_document_with_structure(page.object_id)
                        } else {
                            lazy.page_document(page.object_id)
                        };
                        let Ok(document) = document else {
                            eprintln!("warning: page {}: cannot load page document", page.index);
                            continue;
                        };
                        if !first {
                            println!();
                        }
                        first = false;
                        let one_info = torcular_content::DocumentInfo {
                            version: info.version.clone(),
                            pages: vec![page.clone()],
                            diagnostics: Vec::new(),
                        };
                        let result = emit_text_pages(
                            path,
                            &document,
                            &one_info,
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
                        lazy.clear_page_caches();
                    }
                    return ExitCode::SUCCESS;
                }
            }
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let loaded = match &pubsec_pem {
        Some(pem) => torcular_content::unlock_pubsec(&file, pem)
            .and_then(|key| file.document_with_pubsec_key(key).map_err(|error| error.to_string())),
        None => open_document(&file, args).map_err(|error| error.to_string()),
    };
    let document = match loaded {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let mut info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular text: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(number) = page_number {
        if !info.pages.iter().any(|page| page.index == number) {
            // A multi-page XFA template has one PDF page; map the requested
            // XFA page onto it so the template page is extracted.
            match xfa_virtual_page(&document, &info, number) {
                Some(page) => info.pages = vec![page],
                None => {
                    eprintln!(
                        "torcular text: {path}: page {number} not found (1..={})",
                        info.pages.len()
                    );
                    return ExitCode::from(1);
                }
            }
        }
    }
    emit_text_pages(
        path,
        &document,
        &info,
        page_number,
        &page_filter,
        json,
        map,
        blocks,
        args,
    )
}


#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_text_pages(
    path: &str,
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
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
    for page in info.pages.iter().filter(|page| {
        page_number.is_none_or(|number| page.index == number)
            && page_filter
                .as_ref()
                .is_none_or(|filter| filter.contains(&page.index))
    }) {
        let page_layout = recycled_page.take().map_or_else(
            || torcular_layout::LayoutPage::new(page.index, page.page_box.clone()),
            |mut layout| {
                layout.reset(page.index, page.page_box.clone());
                layout
            },
        );
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            document,
            page.object_id,
            page_layout,
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if let Err(err) = run_page_or_xfa_with_options(
            &mut interpreter,
            document,
            page,
            &search,
            "text",
            true,
            true,
            wrap_fixed_default(args),
        ) {
            eprintln!("warning: page {}: {err}", page.index);
            continue;
        }
        if interpreter.glyph_count() == 0
            && torcular_content::page_is_xfa_fallback(document, page.object_id)
        {
            // A dynamic XFA template that lays out no text (a script-only
            // form, a broken template) must not lose the placeholder page's
            // text; fall back to the page content stream for extraction.
            drop(interpreter);
            let fallback_layout =
                torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
            let mut fallback =
                torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
                    document,
                    page.object_id,
                    fallback_layout,
                    &search,
                    &mut font_cache,
                );
            fallback.set_duplicate_flags(false);
            fallback.set_line_text(false);
            fallback.set_paint_glyphs(false);
            if let Err(err) = fallback.run_page(document, page.object_id) {
                eprintln!("warning: page {}: {err}", page.index);
                continue;
            }
            interpreter = fallback;
        }
        let mut layout = if blocks {
            interpreter.finish()
        } else {
            interpreter.finish_ungrouped()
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
            continue;
        }
        let text_page = match order {
            TextOrder::Pdfium => layout.build_pdfium_text_page(),
            TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
            TextOrder::Item => layout.build_item_text_page(),
            TextOrder::Structure => {
                match torcular_content::textpage::structure_text_page(
                    document,
                    page.object_id,
                    &layout,
                ) {
                    Ok(page) => page,
                    Err(message) => {
                        eprintln!("torcular text: page {}: {message}", page.index);
                        recycled_page = Some(layout);
                        continue;
                    }
                }
            }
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
        match print_json_pretty(&records) {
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
    let page_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
    let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
        document,
        page.object_id,
        page_layout,
        search,
        font_cache,
    );
    interpreter.set_duplicate_flags(false);
    interpreter.set_line_text(false);
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        search,
        "search",
        true,
        true,
        false,
    )
    .map_err(|error| error.to_string())?;
    let layout = interpreter.finish_ungrouped();
    let text_page = match order {
        TextOrder::Pdfium => layout.build_pdfium_text_page(),
        TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
        TextOrder::Item => layout.build_item_text_page(),
        TextOrder::Structure => {
            torcular_content::textpage::structure_text_page(document, page.object_id, &layout)?
        }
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
    };
    let needle = query;
    let search = font_search(args);
    if !force_eager(args) {
        if let Ok(mut lazy) =
            torcular_syntax::LazyDocument::open_file_with_password(path, password(args))
        {
            if let Ok(info) = torcular_content::document_info(lazy.shell()) {
                let pages: Vec<torcular_content::PageInfo> = info
                    .pages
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
                    let document = if order == TextOrder::Structure {
                        lazy.page_document_with_structure(page.object_id)
                    } else {
                        lazy.page_document(page.object_id)
                    };
                    let Ok(document) = document else {
                        eprintln!("warning: page {}: cannot load page document", page.index);
                        continue;
                    };
                    let mut font_cache = torcular_content::FontCache::new();
                    match search_page(
                        &document,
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
                    lazy.clear_page_caches();
                }
                if json {
                    match serde_json::to_string_pretty(&records) {
                        Ok(text) => println!("{text}"),
                        Err(error) => {
                            eprintln!("torcular search: JSON: {error}");
                            return ExitCode::from(1);
                        }
                    }
                } else {
                    for record in &records {
                        let page = record["page"].as_u64().unwrap_or(0);
                        let text = record["text"].as_str().unwrap_or_default();
                        println!("{page}: {text}");
                    }
                }
                return if records.is_empty() {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                };
            }
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular search: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let mut font_cache = torcular_content::FontCache::new();
    let mut recycled_page: Option<torcular_layout::LayoutPage> = None;
    let mut records = Vec::new();
    let mut found = false;
    for page in info.pages.iter().filter(|page| {
        page_filter
            .as_ref()
            .is_none_or(|filter| filter.contains(&page.index))
    }) {
        let page_layout = recycled_page.take().map_or_else(
            || torcular_layout::LayoutPage::new(page.index, page.page_box.clone()),
            |mut layout| {
                layout.reset(page.index, page.page_box.clone());
                layout
            },
        );
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            &document,
            page.object_id,
            page_layout,
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if let Err(err) = run_page_or_xfa_with_options(
            &mut interpreter,
            &document,
            page,
            &search,
            "search",
            true,
            true,
            false,
        ) {
            eprintln!("warning: page {}: {err}", page.index);
            continue;
        }
        let layout = interpreter.finish_ungrouped();
        let text_page = match order {
            TextOrder::Pdfium => layout.build_pdfium_text_page(),
            TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
            TextOrder::Item => layout.build_item_text_page(),
            TextOrder::Structure => {
                match torcular_content::textpage::structure_text_page(
                    &document,
                    page.object_id,
                    &layout,
                ) {
                    Ok(page) => page,
                    Err(message) => {
                        eprintln!("torcular search: page {}: {message}", page.index);
                        recycled_page = Some(layout);
                        continue;
                    }
                }
            }
        };
        let page_records = search_records(&text_page, page.index, needle, &policy, json);
        found |= !page_records.is_empty();
        records.extend(page_records);
        recycled_page = Some(layout);
    }
    if json {
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular search: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for record in &records {
            let page = record["page"].as_u64().unwrap_or(0);
            let text = record["text"].as_str().unwrap_or_default();
            println!("{page}: {text}");
        }
    }
    if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

