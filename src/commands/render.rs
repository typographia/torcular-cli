//! Page rendering, image export, display lists and the QA raster loop.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

/// Fixed-height XFA text wraps by default (pdfium's CFGAS_Break reflows static
/// text to the content width); --xfa-no-wrap-fixed keeps the historical
/// one-line clamp.
pub(crate) fn wrap_fixed_default(args: &[String]) -> bool {
    !args.iter().any(|arg| arg == "--xfa-no-wrap-fixed")
}


/// Render every selected page to a PNG in --out DIR.
pub(crate) fn export_pages(path: &str, args: &[String]) -> ExitCode {
    let Some(directory) = flag_value(args, "--out") else {
        eprintln!("torcular export: --out DIR is required");
        return ExitCode::from(2);
    };
    let dpi = flag_value(args, "--dpi")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(144.0);
    let filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular export: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let prefix = flag_value(args, "--prefix")
        .map(str::to_string)
        .or_else(|| {
            std::path::Path::new(path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "page".to_string());
    let pages = match torcular_syntax::LazyDocument::open_file_with_password(path, password(args)) {
        Ok(lazy) => match torcular_content::document_info(lazy.shell()) {
            Ok(info) => info.pages,
            Err(error) => {
                eprintln!("torcular export: {path}: page tree: {error}");
                return ExitCode::from(1);
            }
        },
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::create_dir_all(directory) {
        eprintln!("torcular export: {directory}: {error}");
        return ExitCode::from(1);
    }
    if args.iter().any(|arg| arg == "--svg") {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("torcular export: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let file = torcular_syntax::PdfFile::from_bytes(bytes);
        let document = match open_document(&file, args) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular export: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let mut failures = 0;
        for page in &pages {
            if let Some(filter) = &filter {
                if !filter.contains(&page.index) {
                    continue;
                }
            }
            let list = match build_page_display_list(&document, page, path) {
                Ok(list) => list,
                Err(error) => {
                    eprintln!("torcular export: page {}: {error}", page.index);
                    failures += 1;
                    continue;
                }
            };
            let viewport = torcular_render::Viewport::from_page_box(&page.page_box, 72.0);
            let transform = viewport.transform();
            let svg = torcular_display_svg::to_svg(
                &list,
                viewport.pixel_width() as f32,
                viewport.pixel_height() as f32,
                [
                    transform.sx,
                    transform.ky,
                    transform.kx,
                    transform.sy,
                    transform.tx,
                    transform.ty,
                ],
            );
            for warning in &svg.warnings {
                eprintln!("torcular export: page {}: {warning}", page.index);
            }
            let output = std::path::Path::new(directory)
                .join(format!("{prefix}-{}.svg", page.index));
            if let Err(error) = std::fs::write(&output, svg.svg) {
                eprintln!("torcular export: {}: {error}", output.display());
                failures += 1;
            }
        }
        return if failures > 0 {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        };
    }
    if flag_value(args, "--backend") == Some("gpu") {
        return export_gpu_pages(path, args, directory, &prefix, &pages, &filter, dpi);
    }
    let mut failures = 0;
    for page in pages {
        if let Some(filter) = &filter {
            if !filter.contains(&page.index) {
                continue;
            }
        }
        let output = std::path::Path::new(directory)
            .join(format!("{prefix}-{}.png", page.index));
        let output = output.to_string_lossy().into_owned();
        if render_page(path, page.index, dpi, &output, args) != ExitCode::SUCCESS {
            failures += 1;
        }
    }
    if failures > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}


pub(crate) fn extract_images(path: &str, args: &[String]) -> ExitCode {
    let Some(directory) = flag_value(args, "--out") else {
        eprintln!("torcular images: --out DIR is required");
        return ExitCode::from(2);
    };
    let format = flag_value(args, "--format").unwrap_or("png");
    if !matches!(format, "png" | "raw") {
        eprintln!("torcular images: --format must be png or raw");
        return ExitCode::from(2);
    }
    let filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular images: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular images: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular images: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let page_count = document.page_count() as u32;
    if let Err(error) = std::fs::create_dir_all(directory) {
        eprintln!("torcular images: {directory}: {error}");
        return ExitCode::from(2);
    }
    let prefix = std::path::Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    for page_index in 1..=page_count {
        if let Some(filter) = &filter {
            if !filter.contains(&page_index) {
                continue;
            }
        }
        let images = match document.page_images(page_index, &torcular_render::CpuImageRasterizer) {
            Ok(images) => images,
            Err(error) => {
                eprintln!("torcular images: page {page_index}: {error}");
                return ExitCode::from(2);
            }
        };
        for (index, image) in images.iter().enumerate() {
            let extension = if format == "raw" {
                raw_image_extension(image.filter.as_deref())
            } else {
                "png"
            };
            let name = sanitize_image_name(&image.name);
            let output = std::path::Path::new(directory).join(format!(
                "{prefix}-{}-{}-{name}.{extension}",
                page_index,
                index + 1
            ));
            if format == "raw" {
                if let Err(error) = std::fs::write(&output, &image.raw_bytes) {
                    eprintln!("torcular images: {}: {error}", output.display());
                    return ExitCode::from(2);
                }
            } else {
                let Some(pixels) = &image.pixel_data else {
                    let reason = image
                        .decode_error
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_else(|| "not decodable".to_string());
                    eprintln!(
                        "torcular images: page {} {}: {reason}",
                        page_index, image.name
                    );
                    continue;
                };
                let png = match torcular_render::encode_png(image.width, image.height, pixels) {
                    Ok(png) => png,
                    Err(error) => {
                        eprintln!("torcular images: page {} {}: {error}", page_index, image.name);
                        return ExitCode::from(2);
                    }
                };
                if let Err(error) = std::fs::write(&output, png) {
                    eprintln!("torcular images: {}: {error}", output.display());
                    return ExitCode::from(2);
                }
            }
            println!("{}", output.display());
        }
    }
    ExitCode::SUCCESS
}


pub(crate) fn raw_image_extension(filter: Option<&str>) -> &'static str {
    match filter {
        Some("DCTDecode") => "jpg",
        Some("JPXDecode") => "jpx",
        Some("JBIG2Decode") => "jbig2",
        Some("CCITTFaxDecode") => "tif",
        _ => "bin",
    }
}


#[cfg(feature = "gpu")]
pub(crate) fn export_gpu_pages(
    path: &str,
    args: &[String],
    directory: &str,
    prefix: &str,
    pages: &[torcular_content::PageInfo],
    filter: &Option<std::collections::BTreeSet<u32>>,
    dpi: f32,
) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let Some(gpu) = torcular_gpu::GpuRenderer::new() else {
        eprintln!("torcular export: no wgpu adapter available for --backend gpu");
        return ExitCode::from(1);
    };
    let mut failures = 0;
    for page in pages {
        if let Some(filter) = filter {
            if !filter.contains(&page.index) {
                continue;
            }
        }
        let list = match build_page_display_list(&document, page, path) {
            Ok(list) => list,
            Err(error) => {
                eprintln!("torcular export: page {}: {error}", page.index);
                failures += 1;
                continue;
            }
        };
        let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
        let frame = gpu.render(
            &list,
            viewport.pixel_width(),
            viewport.pixel_height(),
            viewport.transform(),
        );
        for warning in &frame.warnings {
            eprintln!("torcular export: page {}: {warning}", page.index);
        }
        // Premultiplied frame -> straight RGBA over white for the PNG.
        let mut rgba = Vec::with_capacity(frame.rgba.len());
        for pixel in frame.rgba.chunks_exact(4) {
            let alpha = u32::from(pixel[3]);
            let channel = |value: u8| {
                (u32::from(value) + 255 * (255 - alpha) / 255).min(255) as u8
            };
            rgba.extend_from_slice(&[channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), 255]);
        }
        let output = std::path::Path::new(directory).join(format!("{prefix}-{}.png", page.index));
        let file = match std::fs::File::create(&output) {
            Ok(file) => file,
            Err(error) => {
                eprintln!("torcular export: {}: {error}", output.display());
                failures += 1;
                continue;
            }
        };
        let mut encoder = png::Encoder::new(file, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let written = encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&rgba));
        if let Err(error) = written {
            eprintln!("torcular export: {}: {error}", output.display());
            failures += 1;
        }
    }
    if failures > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}


#[cfg(not(feature = "gpu"))]
pub(crate) fn export_gpu_pages(
    _path: &str,
    _args: &[String],
    _directory: &str,
    _prefix: &str,
    _pages: &[torcular_content::PageInfo],
    _filter: &Option<std::collections::BTreeSet<u32>>,
    _dpi: f32,
) -> ExitCode {
    eprintln!("torcular export: --backend gpu needs a build with the gpu feature");
    ExitCode::from(2)
}


pub(crate) fn render_page(path: &str, page_number: u32, dpi: f32, output: &str, args: &[String]) -> ExitCode {
    let wrap_fixed = wrap_fixed_default(args);
    // One page means the on-demand closure is exactly what a render needs:
    // the page, its content stream, resources and annotation appearances.
    if !force_eager(args) {
        if let Some((document, page, _pages)) = lazy_page(path, page_number, password(args)) {
            return render_page_document(
                path,
                dpi,
                output,
                &document,
                &page,
                args,
                XfaRenderOptions::for_page(false, wrap_fixed),
            );
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular render: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular render: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular render: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(page) = info.pages.iter().find(|page| page.index == page_number) else {
        // A dynamic XFA document resolves to several logical pages while its
        // PDF page tree still has the one placeholder page.  Render those
        // later logical pages through the placeholder without touching the
        // page tree; page 1 keeps the pre-multi-page output.
        let Some(page) = xfa_virtual_page(&document, &info, page_number) else {
            let last = xfa_page_count(&document, &info)
                .unwrap_or(info.pages.len() as u32)
                .max(1);
            eprintln!("torcular render: {path}: page {page_number} not found (1..={last})");
            return ExitCode::from(1);
        };
        return render_page_document(
            path,
            dpi,
            output,
            &document,
            &page,
            args,
            XfaRenderOptions::for_page(true, wrap_fixed),
        );
    };
    render_page_document(
        path,
        dpi,
        output,
        &document,
        page,
        args,
        XfaRenderOptions::for_page(false, wrap_fixed),
    )
}


/// Furniture and annotation policy for one rendered page.
///
/// Page 1 of a dynamic XFA document keeps slice 1's output: the body flow
/// only, no pageArea furniture.  A virtual page N>1 paints the selected
/// pageArea's own draw/field children (that is all a later page has), and the
/// placeholder page's annotations run once on page 1 instead of repeating on
/// every logical page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct XfaRenderOptions {
    include_page_area_furniture: bool,
    paint_annotations: bool,
    wrap_fixed: bool,
}


impl XfaRenderOptions {
    pub(crate) fn for_page(virtual_page: bool, wrap_fixed: bool) -> Self {
        Self {
            include_page_area_furniture: virtual_page,
            paint_annotations: !virtual_page,
            wrap_fixed,
        }
    }
}


pub(crate) fn render_page_document(
    path: &str,
    dpi: f32,
    output: &str,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    args: &[String],
    xfa: XfaRenderOptions,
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
            eprintln!("torcular render: {err}");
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
        xfa.include_page_area_furniture,
        xfa.wrap_fixed,
    ) {
        eprintln!("torcular render: {path}: {err}");
        return ExitCode::from(1);
    }
    // A virtual XFA page borrows the placeholder page's object and has no
    // annotations of its own; the placeholder's run once on page 1.
    if xfa.paint_annotations {
        if let Err(err) = interpreter.run_annotations(document, page.object_id, &search) {
            eprintln!("warning: annotation appearances: {err}");
        }
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let (_layout, display_list) = interpreter.finish_page();
    let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
    let parallel = flag_value(args, "--parallel")
        .map(str::to_string)
        .or_else(|| std::env::var("TORCULAR_RENDER_PARALLEL").ok())
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_else(|| {
            let pixels = u64::from(viewport.pixel_width()) * u64::from(viewport.pixel_height());
            if pixels >= 512 * 512 {
                std::thread::available_parallelism().map_or(1, |threads| threads.get().min(4))
            } else {
                1
            }
        });
    let pixmap = if parallel > 1 {
        torcular_render::render_parallel(&display_list, &viewport, parallel)
    } else {
        torcular_render::render(&display_list, &viewport)
    };
    let pixmap = match pixmap {
        Ok(pixmap) => pixmap,
        Err(err) => {
            eprintln!("torcular render: {err}");
            return ExitCode::from(1);
        }
    };
    let fast_png = args.iter().any(|arg| arg == "--fast-png")
        || std::env::var_os("TORCULAR_FAST_PNG").is_some();
    if let Err(err) =
        torcular_render::write_png_with_speed(&pixmap, std::path::Path::new(output), fast_png)
    {
        eprintln!("torcular render: {err}");
        return ExitCode::from(1);
    }
    if let Some(path) = flag_value(args, "--type-map") {
        let map = match torcular_render::type_map(&display_list, &viewport) {
            Ok(map) => map,
            Err(err) => {
                eprintln!("torcular render: {err}");
                return ExitCode::from(1);
            }
        };
        if let Err(err) =
            torcular_render::write_png_with_speed(&map, std::path::Path::new(path), fast_png)
        {
            eprintln!("torcular render: {err}");
            return ExitCode::from(1);
        }
    }
    eprintln!("note: embedded TrueType/CFF/Type1/Type3 outlines are drawn where available; unsupported glyphs fall back to layout boxes");
    println!(
        "wrote {output} ({}x{} px, {} ops)",
        pixmap.width(),
        pixmap.height(),
        display_list.ops.len()
    );
    ExitCode::SUCCESS
}


/// Renders one page exactly like `torcular render` (same interpreter setup,
/// annotation pass and XFA fallback) but keeps the pixels in memory so QA can
/// compare the source with the written output.
pub(crate) fn render_page_image(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    dpi: f32,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> Result<qa::Image, String> {
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        search,
    );
    interpreter.set_paint_glyphs(false);
    interpreter.set_annotation_visibility(torcular_content::AnnotationVisibility::Screen);
    run_page_or_xfa(
        &mut interpreter,
        document,
        page,
        search,
        "translate qa",
        bind_datasets,
    )
    .map_err(|err| err.to_string())?;
    if let Err(err) = interpreter.run_annotations(document, page.object_id, search) {
        eprintln!("warning: annotation appearances: {err}");
    }
    let (_layout, display_list) = interpreter.finish_page();
    let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
    let pixmap =
        torcular_render::render(&display_list, &viewport).map_err(|err| err.to_string())?;
    Ok(qa::Image::from_rgba(
        pixmap.width(),
        pixmap.height(),
        pixmap.data().to_vec(),
    ))
}


pub(crate) struct QaOutcome {
    pub(crate) report: serde_json::Value,
    pub(crate) verdict: qa::Verdict,
    pub(crate) pages: Vec<qa::PageResult>,
}


/// Renders every page that has translations in both documents and applies the
/// mask-aware diff.  Pages that cannot be measured are listed under
/// `qa.skipped` instead of failing silently.
pub(crate) fn run_qa(
    source_document: &torcular_syntax::Document,
    source_info: &torcular_content::DocumentInfo,
    output_bytes: &[u8],
    placements: &[qa::PlacementInput],
    selection: &std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>>,
    config: &qa::QaConfig,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> Result<QaOutcome, String> {
    let file = torcular_syntax::PdfFile::from_bytes(output_bytes.to_vec());
    let output_document = file.document().map_err(|err| err.to_string())?;
    drop(file);
    let output_info =
        torcular_content::document_info(&output_document).map_err(|err| err.to_string())?;
    let mut by_page: std::collections::BTreeMap<u32, Vec<qa::PlacementInput>> =
        std::collections::BTreeMap::new();
    for placement in placements {
        by_page
            .entry(placement.page)
            .or_default()
            .push(placement.clone());
    }
    let mut pages = Vec::new();
    let mut skipped = Vec::new();
    for (page_number, page_placements) in &by_page {
        let Some(source_page) = source_info
            .pages
            .iter()
            .find(|page| page.index == *page_number)
        else {
            skipped.push(qa::SkippedPage {
                page: *page_number,
                reason: "page missing from the source document".to_string(),
            });
            continue;
        };
        let Some(output_page) = output_info
            .pages
            .iter()
            .find(|page| page.index == *page_number)
        else {
            skipped.push(qa::SkippedPage {
                page: *page_number,
                reason: "page missing from the written output".to_string(),
            });
            continue;
        };
        let source = match render_page_image(
            source_document,
            source_page,
            config.dpi,
            search,
            bind_datasets,
        ) {
            Ok(image) => image,
            Err(reason) => {
                skipped.push(qa::SkippedPage {
                    page: *page_number,
                    reason: format!("source render failed: {reason}"),
                });
                continue;
            }
        };
        let output = match render_page_image(
            &output_document,
            output_page,
            config.dpi,
            search,
            bind_datasets,
        ) {
            Ok(image) => image,
            Err(reason) => {
                skipped.push(qa::SkippedPage {
                    page: *page_number,
                    reason: format!("output render failed: {reason}"),
                });
                continue;
            }
        };
        let input = qa::PageInput {
            page: *page_number,
            viewport: torcular_render::Viewport::from_page_box(&source_page.page_box, config.dpi),
            mask_rects: selection.get(page_number).cloned().unwrap_or_default(),
            placements: page_placements,
            mask_pad_pt: config.mask_pad_pt,
        };
        match qa::analyze_page(&input, &source, &output) {
            Ok(page) => pages.push(page),
            Err(reason) => skipped.push(qa::SkippedPage {
                page: *page_number,
                reason,
            }),
        }
    }
    let verdict = qa::verdict(&pages, &skipped, config);
    let report = qa::report_json(config, &pages, &skipped, &verdict);
    Ok(QaOutcome {
        report,
        verdict,
        pages,
    })
}


/// Paints the page: the XFA template when the page is a dynamic-XFA fallback
/// page, otherwise the page content stream.  A template that fails to lay out
/// falls back to the stream, so an unsupported document behaves as before.
pub(crate) fn run_page_or_xfa(
    interpreter: &mut torcular_content::Interpreter,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    search: &torcular_content::FontSearch,
    label: &str,
    bind_datasets: bool,
) -> Result<(), torcular_content::InterpretError> {
    run_page_or_xfa_with_options(
        interpreter,
        document,
        page,
        search,
        label,
        bind_datasets,
        false,
        false,
    )
}


pub(crate) fn build_page_display_list(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    label: &str,
) -> Result<torcular_display::DisplayList, String> {
    let search = torcular_content::FontSearch::default();
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    // Outlines instead of FreeType bitmaps: the SVG exporter draws outlines,
    // so both sides of the comparison must be generated the same way.
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        label,
        false,
        true,
        true,
    )
    .map_err(|error| error.to_string())?;
    Ok(interpreter.finish_page().1)
}


pub(crate) fn show_display(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular display: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular display: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular display: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let page_number = args
        .get(2)
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);
    let Some(page) = info.pages.iter().find(|page| page.index == page_number).cloned() else {
        eprintln!("torcular display: {path}: no page {page_number}");
        return ExitCode::from(1);
    };
    let search = torcular_content::FontSearch::default();
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        &document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        &document,
        &page,
        &search,
        path,
        false,
        true,
        true,
    ) {
        eprintln!("torcular display: {path}: {err}");
        return ExitCode::from(1);
    }
    let (_, list) = interpreter.finish_page();

    if args.iter().any(|arg| arg == "--hash") {
        println!("{:016x}", list.hash());
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--stats") {
        for (kind, count) in list.stats() {
            println!("{kind} {count}");
        }
        println!("bytes {}", list.estimated_bytes());
        println!("hash {:016x}", list.hash());
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--json") {
        match serde_json::to_string_pretty(&list.dump_json()) {
            Ok(text) => write_stdout(&text),
            Err(err) => {
                eprintln!("torcular display: JSON: {err}");
                return ExitCode::from(1);
            }
        }
        return ExitCode::SUCCESS;
    }
    let depth = flag_value(args, "--depth")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    write_stdout(&list.dump_text(depth));
    ExitCode::SUCCESS
}


pub(crate) fn run_page_or_xfa_with_options(
    interpreter: &mut torcular_content::Interpreter,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    search: &torcular_content::FontSearch,
    label: &str,
    bind_datasets: bool,
    include_page_area_furniture: bool,
    wrap_fixed: bool,
) -> Result<(), torcular_content::InterpretError> {
    match torcular_content::paint_xfa_page_with_options(
        interpreter,
        document,
        page.object_id,
        page.index,
        search,
        bind_datasets,
        include_page_area_furniture,
        wrap_fixed,
    ) {
        torcular_content::XfaPaintOutcome::Painted { warnings } => {
            for warning in warnings {
                eprintln!("warning: {label}: XFA: {warning}");
            }
            Ok(())
        }
        torcular_content::XfaPaintOutcome::Failed(message) => {
            eprintln!(
                "warning: {label}: XFA layout failed: {message}; using the page content stream"
            );
            interpreter.run_page(document, page.object_id)
        }
        torcular_content::XfaPaintOutcome::NotXfa => interpreter.run_page(document, page.object_id),
    }
}


/// Maps a virtual XFA page number onto the single PDF page that carries the
/// template.
///
/// A dynamic XFA document has one placeholder PDF page but the page set may
/// resolve to several logical pages.  When `requested` is one of those
/// logical pages, return the placeholder page with its `index` set to the
/// requested number, so the layout/painter code (which reads `page.index`
/// as the XFA page) lays out that page without a second page tree.
pub(crate) fn xfa_virtual_page(
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
    requested: u32,
) -> Option<torcular_content::PageInfo> {
    let count = xfa_page_count(document, info)?;
    if requested == 0 || requested > count {
        return None;
    }
    let mut page = info.pages.first()?.clone();
    page.index = requested;
    Some(page)
}


/// Logical page count of the XFA template, or `None` when the document is not
/// a single-placeholder-page dynamic XFA.  This is template state, not
/// `Document::get_pages()`.
pub(crate) fn xfa_page_count(
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
) -> Option<u32> {
    if info.pages.len() != 1 {
        return None;
    }
    let page = info.pages.first()?;
    if !torcular_content::page_is_xfa_fallback(document, page.object_id) {
        return None;
    }
    let form = torcular_xfa::XfaForm::from_document(document)
        .ok()
        .flatten()?;
    torcular_xfa::layout::page_count(&form).ok()
}

#[cfg(test)]
mod xfa_render_tests {
    use super::*;
    use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

    const FALLBACK: &[u8] = b"BT /F1 24 Tf 72 720 Td (Please wait...) Tj ET";

    fn page_area(name: &str, position: Option<&str>, text: &str) -> String {
        let position = position
            .map(|value| format!(" pagePosition=\"{value}\""))
            .unwrap_or_default();
        format!(
            r#"<pageArea name="{name}"{position}>
                 <medium short="612pt" long="792pt"/>
                 <contentArea x="0.25in" y="0.25in" w="576pt" h="756pt"/>
                 <draw name="{name}Draw" x="10pt" y="20pt">
                   <value><text>{text}</text></value>
                   <font size="12pt"/>
                 </draw>
               </pageArea>"#
        )
    }

    /// The PagePosition corpus sample: five areas and four breakBefore
    /// siblings, so the template resolves to five logical pages.
    fn template() -> String {
        let areas = [
            page_area("OnlyArea", Some("only"), "Only"),
            page_area("AnyArea", None, "Any"),
            page_area("RestArea", Some("rest"), "Rest"),
            page_area("LastArea", Some("last"), "Last"),
            page_area("FirstArea", Some("first"), "First"),
        ]
        .join("");
        let breaks = r#"<subform w="576pt" h="756pt"><breakBefore targetType="pageArea" startNew="1"/></subform>"#
            .repeat(4);
        format!(
            r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/">
              <subform name="form1" layout="tb">
                <pageSet>{areas}</pageSet>
                <subform w="576pt" h="756pt">
                  <draw name="BodyDraw" x="10pt" y="40pt">
                    <value><text>Body</text></value>
                    <font size="12pt"/>
                  </draw>
                </subform>
                {breaks}
              </subform>
            </template>"#
        )
    }

    fn document(pages: u32, xfa: bool) -> torcular_syntax::Document {
        let mut document = Document::new();
        let pages_id = document.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..pages {
            let content_id = document.add_object(Stream::new(dictionary! {}, FALLBACK.to_vec()));
            let page_id = document.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => Object::Reference(content_id),
                "Resources" => dictionary! {},
            });
            kids.push(Object::Reference(page_id));
        }
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => Object::Integer(pages as i64),
            }),
        );
        let mut catalog = dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        };
        if xfa {
            let acroform_id = document.add_object(dictionary! {
                "Fields" => Vec::<Object>::new(),
                "XFA" => Object::Array(vec![
                    Object::string_literal(b"template".to_vec()),
                    Object::Stream(Stream::new(dictionary! {}, template().into_bytes())),
                ]),
            });
            catalog.set("AcroForm", Object::Reference(acroform_id));
            catalog.set("NeedsRendering", true);
        }
        let catalog_id = document.add_object(catalog);
        document.trailer.set("Root", catalog_id);
        document
    }

    #[test]
    fn xfa_virtual_pages_follow_the_page_set() {
        let document = document(1, true);
        let info = torcular_content::document_info(&document).unwrap();
        assert_eq!(info.pages.len(), 1);
        let placeholder = &info.pages[0];
        assert_eq!(xfa_page_count(&document, &info), Some(5));
        for number in 1..=5u32 {
            let page = xfa_virtual_page(&document, &info, number).expect("virtual page");
            assert_eq!(page.index, number);
            assert_eq!(page.object_id, placeholder.object_id);
            assert_eq!(page.page_box, placeholder.page_box);
        }
        // 0 and below, and past the page set, have no placeholder to borrow.
        assert!(xfa_virtual_page(&document, &info, 0).is_none());
        assert!(xfa_virtual_page(&document, &info, 6).is_none());
    }

    #[test]
    fn virtual_pages_need_an_xfa_fallback_shell() {
        let plain = document(1, false);
        let info = torcular_content::document_info(&plain).unwrap();
        assert_eq!(xfa_page_count(&plain, &info), None);
        assert!(xfa_virtual_page(&plain, &info, 2).is_none());

        let multi = document(2, false);
        let info = torcular_content::document_info(&multi).unwrap();
        assert!(xfa_virtual_page(&multi, &info, 3).is_none());
    }

    #[test]
    fn page_one_render_options_keep_furniture_off() {
        assert_eq!(
            XfaRenderOptions::for_page(false, false),
            XfaRenderOptions {
                include_page_area_furniture: false,
                paint_annotations: true,
                wrap_fixed: false,
            }
        );
        assert_eq!(
            XfaRenderOptions::for_page(true, false),
            XfaRenderOptions {
                include_page_area_furniture: true,
                paint_annotations: false,
                wrap_fixed: false,
            }
        );
    }
}

