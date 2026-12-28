//! PP-DocLayoutV4 ONNX layout detection (feature `layout-head`).
//!
//! This is the successor of the S2b PP-DocLayoutV3 head.  The command surface
//! is `torcular layout detect` (the old `layout-head` spelling remains an
//! alias).  Inference runs through a dynamically loaded onnxruntime; the
//! default execution provider is CPU, and the drawing path is always CPU.
//!
//! Preprocessing is pinned to the PaddleDetection export convention in the
//! const block below: resize 800x800 without keeping the aspect ratio, BGR
//! channel order, `/255`, and `im_shape`/`scale_factor` at the resize target
//! so the boxes land in original rendered-pixel coordinates.  The boxes are
//! then divided by `dpi / 72` to reach page-space points, the convention the
//! original V3 head used.

use std::path::Path;

use torcular_render::{render, Viewport};

use crate::layout_args::{DetectArgs, DrawFormat, DrawTarget, Ep};
use crate::layout_decoder::{self, decode_rows, decode_v4, decode_warp, rows_to_regions, PageWarp, Region};
use crate::layout_draw;
use crate::layout_labels;
use crate::layout_svg;
use crate::{font_search, password};

/// PP-DocLayoutV4 preprocessing (PaddleOCR-VL-1.8,
/// `PaddlePaddle/PP-DocLayoutV4` revision
/// `d77d29861881a39d6ca2585a586c34d8e0caffb1`, `inference.yml`).
///
/// `Resize target_size=[800, 800] keep_ratio=false`; `NormalizeImage`
/// mean=[0,0,0], std=[1,1,1]; `Permute`.  Paddle's image pipeline feeds BGR
/// channels, so the rendered RGB pixels are swapped to BGR before the
/// divide-by-255.  Keep this block as the one place that defines the numeric
/// contract.
const MODEL_INPUT_WIDTH: usize = 800;
const MODEL_INPUT_HEIGHT: usize = 800;
const MODEL_NORMALIZE_DIVISOR: f32 = 255.0;
const MODEL_CHANNELS_ARE_BGR: bool = true;

fn sidecar_library() -> Option<std::path::PathBuf> {
    let directory = std::env::current_exe().ok()?.parent()?.to_path_buf();
    sidecar_library_in(&directory)
}

fn sidecar_library_in(directory: &std::path::Path) -> Option<std::path::PathBuf> {
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["onnxruntime.dll"]
    } else {
        &["libonnxruntime.so", "libonnxruntime.so.1"]
    };
    for name in names {
        let path = directory.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    let mut versioned: Vec<std::path::PathBuf> = std::fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("libonnxruntime."))
        })
        .collect();
    versioned.sort();
    versioned.into_iter().next()
}

pub fn run(raw_args: &[String]) -> u8 {
    let args = match crate::layout_args::parse(raw_args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("layout detect: {error}");
            return 2;
        }
    };
    let Some(model) = args.model.clone() else {
        eprintln!("layout detect: --model is required");
        return 2;
    };
    let labels = match load_labels(args.labels.as_deref()) {
        Ok(labels) => labels,
        Err(error) => {
            eprintln!("layout detect: labels: {error}");
            return 1;
        }
    };

    let bytes = match std::fs::read(&args.file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("layout detect: {}: {error}", args.file);
            return 1;
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match file.document_with_password(password(raw_args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("layout detect: {error}");
            return 1;
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("layout detect: page tree: {error}");
            return 1;
        }
    };

    let environment = match &args.dylib {
        Some(path) => match ort::init_from(path) {
            Ok(builder) => builder.build(),
            Err(error) => {
                eprintln!("layout detect: dylib load failed: {error}");
                return 1;
            }
        },
        None => match sidecar_library() {
            Some(path) => match ort::init_from(&path) {
                Ok(builder) => builder.build(),
                Err(error) => {
                    eprintln!(
                        "layout detect: sidecar dylib {} load failed: {error}",
                        path.display()
                    );
                    return 1;
                }
            },
            None => ort::init().build(),
        },
    };
    let environment = match environment {
        Ok(environment) => environment,
        Err(error) => {
            eprintln!("layout detect: ort init failed: {error} (set --dylib or ORT_DYLIB_PATH)");
            return 1;
        }
    };
    let (mut session, provider_note) = match build_session(&environment, &model, &args) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("layout detect: {error}");
            return 1;
        }
    };
    if let Some(note) = provider_note {
        eprintln!("layout detect: {note}");
    }

    let multi_page = args.pages.is_some();
    let page_numbers = args.pages.clone().unwrap_or_else(|| vec![args.page]);
    let keep_rgba = matches!(
        args.draw.as_ref().map(|draw| draw.format),
        Some(DrawFormat::Png)
    );

    let mut pages = Vec::with_capacity(page_numbers.len());
    for page_number in page_numbers {
        let Some(page_info) = info
            .pages
            .iter()
            .find(|page_info| page_info.index == page_number)
        else {
            eprintln!(
                "layout detect: page {page_number} not found (1..={})",
                info.pages.len()
            );
            return 1;
        };
        let page = match detect_page(
            &document,
            page_info,
            &mut session,
            &labels,
            raw_args,
            args.dpi,
            args.score,
            keep_rgba,
        ) {
            Ok(page) => page,
            Err(error) => {
                eprintln!("layout detect: {error}");
                return 1;
            }
        };
        if let Some(draw) = &args.draw {
            if let Err(error) = write_drawing(draw, &page, multi_page, args.dpi) {
                eprintln!("layout detect: drawing: {error}");
                return 1;
            }
        }
        pages.push(page);
    }

    if let Some(path) = &args.analysis_out {
        let inputs: Vec<layout_decoder::AnalysisPageInput<'_>> = pages
            .iter()
            .map(|page| layout_decoder::AnalysisPageInput {
                page: page.page,
                width_pt: page.width_pt,
                height_pt: page.height_pt,
                regions: &page.regions,
            })
            .collect();
        let analysis = layout_decoder::to_layout_analysis(&inputs);
        let bytes = match serde_json::to_vec_pretty(&analysis) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("layout detect: analysis JSON: {error}");
                return 1;
            }
        };
        if let Err(error) = std::fs::write(path, bytes) {
            eprintln!("layout detect: {path}: {error}");
            return 1;
        }
        eprintln!("layout detect: wrote analysis {path}");
    }

    let payload = if multi_page {
        let pages: Vec<serde_json::Value> = pages
            .iter()
            .map(|page| {
                serde_json::json!({
                    "page": page.page,
                    "width": page.width_pt,
                    "height": page.height_pt,
                    "regions": regions_json(&page.regions),
                })
            })
            .collect();
        serde_json::json!({ "pages": pages })
    } else {
        let page = &pages[0];
        serde_json::json!({
            "page": page.page,
            "dpi": args.dpi,
            "width_pt": page.width_pt,
            "height_pt": page.height_pt,
            "regions": regions_json(&page.regions),
        })
    };

    match &args.out {
        Some(path) => {
            if let Err(error) = std::fs::write(path, serde_json::to_vec_pretty(&payload).unwrap()) {
                eprintln!("layout detect: write failed: {error}");
                return 1;
            }
            if multi_page {
                println!("layout detect: {} page(s) -> {path}", pages.len());
            } else {
                println!(
                    "layout detect: {} regions -> {path}",
                    pages[0].regions.len()
                );
            }
        }
        None => println!("{}", serde_json::to_string_pretty(&payload).unwrap()),
    }
    0
}

fn build_session(
    environment: &ort::environment::Environment,
    model: &str,
    args: &DetectArgs,
) -> Result<(ort::session::Session, Option<String>), String> {
    let mut builder =
        ort::session::Session::builder(environment).map_err(|error| error.to_string())?;
    if let Some(threads) = args.threads {
        builder = builder
            .with_intra_threads(threads)
            .map_err(|error| error.to_string())?;
        builder = builder
            .with_inter_threads(threads)
            .map_err(|error| error.to_string())?;
    }
    let (mut builder, note) = apply_execution_provider(builder, args.ep);
    let session = builder
        .commit_from_file(Path::new(model))
        .map_err(|error| format!("model load failed: {error}"))?;
    Ok((session, note))
}

fn apply_execution_provider(
    builder: ort::session::builder::SessionBuilder,
    ep: Ep,
) -> (ort::session::builder::SessionBuilder, Option<String>) {
    use ort::ep::{DirectML, ExecutionProvider, OpenVINO, CUDA, XNNPACK};

    match ep {
        Ep::Cpu => (builder, None),
        // ONNX Runtime has no Vulkan execution provider in the standard
        // distribution.  We cannot register a provider the loaded runtime
        // does not expose, so say so once and keep the CPU default.
        Ep::Vulkan => (
            builder,
            Some(
                "Vulkan execution provider is not exposed by the standard ONNX Runtime build; \
                 continuing on CPU"
                    .to_string(),
            ),
        ),
        Ep::DirectMl => register_ep(
            builder,
            "directml",
            <DirectML as ExecutionProvider>::is_available().unwrap_or(false),
            DirectML::default().build(),
        ),
        Ep::Cuda => register_ep(
            builder,
            "cuda",
            <CUDA as ExecutionProvider>::is_available().unwrap_or(false),
            CUDA::default().build(),
        ),
        Ep::OpenVino => register_ep(
            builder,
            "openvino",
            <OpenVINO as ExecutionProvider>::is_available().unwrap_or(false),
            OpenVINO::default().build(),
        ),
        Ep::XnnPack => register_ep(
            builder,
            "xnnpack",
            <XNNPACK as ExecutionProvider>::is_available().unwrap_or(false),
            XNNPACK::default().build(),
        ),
    }
}

fn register_ep(
    builder: ort::session::builder::SessionBuilder,
    name: &str,
    available: bool,
    provider: ort::ep::ExecutionProviderDispatch,
) -> (ort::session::builder::SessionBuilder, Option<String>) {
    if !available {
        return (
            builder,
            Some(format!(
                "requested {name} execution provider is not exposed by this onnxruntime build; \
                 continuing on CPU"
            )),
        );
    }
    match builder.with_execution_providers([provider.error_on_failure()]) {
        Ok(builder) => (builder, None),
        Err(error) => {
            let message = format!(
                "requested {name} execution provider failed to register ({error}); continuing on CPU"
            );
            (error.recover(), Some(message))
        }
    }
}

fn load_labels(path: Option<&str>) -> Result<Vec<String>, String> {
    let Some(path) = path else {
        return Ok(layout_labels::default_labels());
    };
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let set = layout_labels::parse_yaml(&text).map_err(|error| error.to_string())?;
    if set.labels.is_empty() {
        // A file with only `name:` still identifies the model; keep the
        // documented default taxonomy instead of emitting numeric classes.
        Ok(layout_labels::default_labels())
    } else {
        Ok(set.labels)
    }
}

struct PageResult {
    page: u32,
    width_pt: f64,
    height_pt: f64,
    width_px: u32,
    height_px: u32,
    rgba: Option<Vec<u8>>,
    regions: Vec<Region>,
    warp: Option<PageWarp>,
}

fn detect_page(
    document: &torcular_syntax::Document,
    page_info: &torcular_content::PageInfo,
    session: &mut ort::session::Session,
    labels: &[String],
    raw_args: &[String],
    dpi: f32,
    score_threshold: f32,
    keep_rgba: bool,
) -> Result<PageResult, String> {
    let viewport = Viewport::from_page_box(&page_info.page_box, dpi);
    let search = font_search(raw_args);
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page_info.object_id,
        page_info.index,
        page_info.page_box.clone(),
        &search,
    );
    interpreter.set_paint_glyphs(false);
    interpreter
        .run_page(document, page_info.object_id)
        .map_err(|error| error.to_string())?;
    let _ = interpreter.run_annotations(document, page_info.object_id, &search);
    let (_layout, display_list) = interpreter.finish_page();
    let pixmap = render(&display_list, &viewport).map_err(|error| error.to_string())?;
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);

    let mut bgr = Vec::with_capacity(width * height * 3);
    let mut rgba = if keep_rgba {
        Some(Vec::with_capacity(width * height * 4))
    } else {
        None
    };
    for pixel in pixmap.data().as_chunks::<4>().0 {
        if MODEL_CHANNELS_ARE_BGR {
            bgr.push(pixel[2]);
            bgr.push(pixel[1]);
            bgr.push(pixel[0]);
        } else {
            bgr.push(pixel[0]);
            bgr.push(pixel[1]);
            bgr.push(pixel[2]);
        }
        if let Some(buffer) = rgba.as_mut() {
            buffer.extend_from_slice(pixel);
        }
    }

    let resized = resize_bilinear(&bgr, width, height, MODEL_INPUT_WIDTH, MODEL_INPUT_HEIGHT);
    let mut blob = vec![0.0f32; 3 * MODEL_INPUT_WIDTH * MODEL_INPUT_HEIGHT];
    let plane = MODEL_INPUT_WIDTH * MODEL_INPUT_HEIGHT;
    for index in 0..plane {
        let src = index * 3;
        blob[index] = resized[src] as f32 / MODEL_NORMALIZE_DIVISOR;
        blob[plane + index] = resized[src + 1] as f32 / MODEL_NORMALIZE_DIVISOR;
        blob[2 * plane + index] = resized[src + 2] as f32 / MODEL_NORMALIZE_DIVISOR;
    }

    let tensor = |shape: Vec<usize>, data: Vec<f32>| {
        ort::value::Tensor::from_array((shape, data)).map_err(|error| error.to_string())
    };
    let im_shape = tensor(
        vec![1, 2],
        vec![MODEL_INPUT_HEIGHT as f32, MODEL_INPUT_WIDTH as f32],
    )?;
    let image = tensor(vec![1, 3, MODEL_INPUT_HEIGHT, MODEL_INPUT_WIDTH], blob)?;
    let scale = tensor(
        vec![1, 2],
        vec![
            MODEL_INPUT_HEIGHT as f32 / height as f32,
            MODEL_INPUT_WIDTH as f32 / width as f32,
        ],
    )?;
    let inputs: Vec<(&str, ort::session::SessionInputValue)> = vec![
        ("im_shape", im_shape.into()),
        ("image", image.into()),
        ("scale_factor", scale.into()),
    ];
    let outputs = session
        .run(inputs)
        .map_err(|error| format!("inference failed: {error}"))?;

    let mut outputs_iter = outputs.iter();
    let (_, first) = outputs_iter
        .next()
        .ok_or_else(|| "model produced no outputs".to_string())?;
    let (shape, data) = first
        .try_extract_tensor::<f32>()
        .map_err(|error| format!("box tensor extract failed: {error}"))?;

    // PP-DocLayoutV4's ONNX export postprocesses inside the graph: the first
    // output is `[label, score, x1, y1, ..., x4, y4]` in rendered pixels, the
    // second the detection count, the third the decoder query index of each
    // detection, then the D²RO relative/successor matrices and the page warp.
    // V3 exports keep the rectangular `[class, score, box, order]` rows.
    let (regions, warp) = if shape.last().copied() == Some(10) {
        let (_, count_value) = outputs_iter
            .next()
            .ok_or_else(|| "model output 1 (count) missing".to_string())?;
        let count = count_value
            .try_extract_tensor::<i32>()
            .map(|(_, counts)| counts.first().copied().unwrap_or(0))
            .or_else(|_| {
                count_value
                    .try_extract_tensor::<i64>()
                    .map(|(_, counts)| counts.first().copied().unwrap_or(0) as i32)
            })
            .map_err(|error| format!("count tensor: {error}"))?
            .max(0) as usize;
        let (_, queries_value) = outputs_iter
            .next()
            .ok_or_else(|| "model output 2 (query index) missing".to_string())?;
        let (_, queries) = queries_value
            .try_extract_tensor::<i64>()
            .map_err(|error| format!("query index tensor: {error}"))?;
        let (_, relative_value) = outputs_iter
            .next()
            .ok_or_else(|| "model output 3 (relative order) missing".to_string())?;
        let (relative_shape, relative) = relative_value
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("relative order tensor: {error}"))?;
        let (_, successor_value) = outputs_iter
            .next()
            .ok_or_else(|| "model output 4 (successor order) missing".to_string())?;
        let (_, successor) = successor_value
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("successor order tensor: {error}"))?;
        let num_queries = relative_shape.get(1).copied().unwrap_or(0).max(0) as usize;
        let regions = decode_v4(
            data,
            queries,
            count,
            relative,
            successor,
            num_queries,
            labels,
            dpi,
            score_threshold,
        );
        let warp = match outputs_iter.next() {
            Some((_, value)) => match value.try_extract_tensor::<f32>() {
                Ok((_, values)) => decode_warp(values),
                Err(_) => None,
            },
            None => None,
        };
        (regions, warp)
    } else {
        let mut rows = decode_rows(shape, data).map_err(|error| error.to_string())?;
        // PaddleDetection exports also emit `num_object`; when present it trims
        // the padded query rows.  Shape-only decoding still works without it.
        for (_, value) in outputs_iter {
            if let Ok((_, counts)) = value.try_extract_tensor::<i64>() {
                if let Some(count) = counts.first() {
                    rows.truncate((*count).max(0) as usize);
                }
                break;
            }
        }
        (rows_to_regions(&rows, labels, dpi, score_threshold), None)
    };
    let pixels_per_point = f64::from(dpi) / 72.0;
    Ok(PageResult {
        page: page_info.index,
        width_pt: f64::from(viewport.pixel_width()) / pixels_per_point,
        height_pt: f64::from(viewport.pixel_height()) / pixels_per_point,
        width_px: pixmap.width(),
        height_px: pixmap.height(),
        rgba,
        regions,
        warp,
    })
}

fn write_drawing(
    target: &DrawTarget,
    page: &PageResult,
    multi_page: bool,
    dpi: f32,
) -> Result<(), String> {
    let path = layout_svg::page_output_path(&target.path, page.page, multi_page);
    match target.format {
        DrawFormat::Svg => {
            let svg = layout_svg::render_svg(page.width_pt, page.height_pt, &page.regions);
            std::fs::write(&path, svg).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        DrawFormat::Png => {
            let mut rgba = page
                .rgba
                .clone()
                .ok_or_else(|| "PNG drawing needs the rendered page".to_string())?;
            layout_draw::draw_regions(page.width_px, page.height_px, &mut rgba, &page.regions, dpi)
                .map_err(|error| error.to_string())?;
            let png = torcular_render::encode_png(page.width_px, page.height_px, &rgba)
                .map_err(|error| error.to_string())?;
            std::fs::write(&path, png).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    eprintln!("layout detect: drew {}", path.display());
    Ok(())
}

fn regions_json(regions: &[Region]) -> Vec<serde_json::Value> {
    regions
        .iter()
        .map(|region| {
            {
                let mut value = serde_json::json!({
                    "class": region.class,
                    "score": region.score,
                    "x0": region.x0,
                    "y0": region.y0,
                    "x1": region.x1,
                    "y1": region.y1,
                    "read_order": region.read_order,
                });
                if let Some(corners) = region.corners {
                    value["corners"] = serde_json::json!(corners);
                }
                value
            }
        })
        .collect()
}

/// Bilinear resize of a packed BGR buffer (separable per channel).
fn resize_bilinear(
    src: &[u8],
    width: usize,
    height: usize,
    target_w: usize,
    target_h: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; target_w * target_h * 3];
    for y in 0..target_h {
        // Sample at pixel centres, matching INTER_LINEAR.
        let source_y = (y as f64 + 0.5) * height as f64 / target_h as f64 - 0.5;
        let y0 = source_y.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(height - 1);
        let wy = (source_y - y0 as f64).clamp(0.0, 1.0);
        for x in 0..target_w {
            let source_x = (x as f64 + 0.5) * width as f64 / target_w as f64 - 0.5;
            let x0 = source_x.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(width - 1);
            let wx = (source_x - x0 as f64).clamp(0.0, 1.0);
            for channel in 0..3 {
                let sample = |xx: usize, yy: usize| f64::from(src[(yy * width + xx) * 3 + channel]);
                let top = sample(x0, y0) * (1.0 - wx) + sample(x1, y0) * wx;
                let bottom = sample(x0, y1) * (1.0 - wx) + sample(x1, y1) * wx;
                out[(y * target_w + x) * 3 + channel] =
                    (top * (1.0 - wy) + bottom * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_discovery_prefers_exact_name_and_versioned_library() {
        let dir = std::env::temp_dir().join(format!(
            "torcular-ort-sidecar-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        assert_eq!(sidecar_library_in(&dir), None);
        let versioned = dir.join("libonnxruntime.so.1.23");
        std::fs::write(&versioned, b"").expect("versioned file");
        assert_eq!(sidecar_library_in(&dir), Some(versioned.clone()));
        let exact = dir.join(if cfg!(target_os = "windows") {
            "onnxruntime.dll"
        } else {
            "libonnxruntime.so"
        });
        std::fs::write(&exact, b"").expect("exact file");
        assert_eq!(sidecar_library_in(&dir), Some(exact));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
