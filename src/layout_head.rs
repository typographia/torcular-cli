//! S2b layout head: PP-DocLayoutV3 ONNX inference (feature `layout-head`).
//!
//! Runs the 25-class layout detector over a rendered page through a
//! dynamically loaded onnxruntime — the native route of the decided
//! inference stack (distributor-Firefox native ORT for the web, this CLI
//! for native).  The pipeline mirrors the archived ort-head sandbox's
//! `run_pipeline.py` exactly: resize 800×800 (no keep-ratio) + /255 +
//! BGR channel order, the PaddleDetection export convention
//! (im_shape/scale_factor both at the resize target → boxes land in
//! original-pixel coordinates), rows `[class, score, x0, y0, x1, y1,
//! read_order]`, sorted by the model reading order.
use std::path::Path;

use torcular_render::{render, Viewport};

use crate::{flag_value, font_search, open_document};

pub struct HeadRegion {
    pub class: String,
    pub score: f32,
    /// Page-space points, top-left origin.
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub read_order: i64,
}

/// `torcular layout-head <file> <page> --model M.onnx [--dylib L.so]
/// [--labels doclayoutv3.yml] [--dpi 150] [--score 0.5] [--out json]`.
pub fn run(args: &[String]) -> u8 {
    let (Some(file), Some(page_arg)) = (args.first(), args.get(1)) else {
        eprintln!(
            "usage: torcular layout-head <file> <page> --model M.onnx [--dylib libonnxruntime.so] \
             [--labels doclayoutv3.yml] [--dpi 150] [--score 0.5] [--out regions.json]"
        );
        return 2;
    };
    let Ok(page) = page_arg.parse::<u32>() else {
        eprintln!("layout-head: bad page {page_arg:?}");
        return 2;
    };
    let Some(model) = flag_value(args, "--model") else {
        eprintln!("layout-head: --model is required");
        return 2;
    };
    let dylib = flag_value(args, "--dylib");
    let labels_path = flag_value(args, "--labels");
    let dpi: f32 = flag_value(args, "--dpi")
        .and_then(|value| value.parse().ok())
        .unwrap_or(150.0);
    let score_thresh: f32 = flag_value(args, "--score")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.5);

    let labels = match labels_path.as_deref().map(load_labels).transpose() {
        Ok(labels) => labels.unwrap_or_else(default_labels),
        Err(error) => {
            eprintln!("layout-head: labels: {error}");
            return 1;
        }
    };

    // 1. Render the page (straight-alpha RGB).
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("layout-head: {file}: {error}");
            return 1;
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("layout-head: {error}");
            return 1;
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("layout-head: page tree: {error}");
            return 1;
        }
    };
    let Some(page_info) = info.pages.iter().find(|page_info| page_info.index == page) else {
        eprintln!(
            "layout-head: page {page} not found (1..={})",
            info.pages.len()
        );
        return 1;
    };
    let viewport = Viewport::from_page_box(&page_info.page_box, dpi);
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        &document,
        page_info.object_id,
        page_info.index,
        page_info.page_box.clone(),
        &search,
    );
    interpreter.set_paint_glyphs(false);
    if let Err(error) = interpreter.run_page(&document, page_info.object_id) {
        eprintln!("layout-head: {error}");
        return 1;
    }
    let _ = interpreter.run_annotations(&document, page_info.object_id, &search);
    let (_layout, display_list) = interpreter.finish_page();
    let pixmap = match render(&display_list, &viewport) {
        Ok(pixmap) => pixmap,
        Err(error) => {
            eprintln!("layout-head: {error}");
            return 1;
        }
    };
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    // Premultiplied RGBA -> BGR bytes (the Paddle models are BGR).
    let mut bgr = Vec::with_capacity(width * height * 3);
    for pixel in pixmap.data().as_chunks::<4>().0 {
        bgr.push(pixel[2]);
        bgr.push(pixel[1]);
        bgr.push(pixel[0]);
    }

    // 2. The model (load-dynamic onnxruntime sidecar).
    let environment = match &dylib {
        Some(path) => match ort::init_from(path) {
            Ok(builder) => builder.build(),
            Err(error) => {
                eprintln!("layout-head: dylib load failed: {error}");
                return 1;
            }
        },
        None => ort::init().build(),
    };
    let environment = match environment {
        Ok(environment) => environment,
        Err(error) => {
            eprintln!("layout-head: ort init failed: {error} (set --dylib or ORT_DYLIB_PATH)");
            return 1;
        }
    };
    let session = {
        let mut builder = match ort::session::Session::builder(&environment) {
            Ok(builder) => builder,
            Err(error) => {
                eprintln!("layout-head: session builder: {error}");
                return 1;
            }
        };
        match builder.commit_from_file(Path::new(&model)) {
            Ok(session) => session,
            Err(error) => {
                eprintln!("layout-head: model load failed: {error}");
                return 1;
            }
        }
    };

    // 3. Blob: bilinear 800×800 + /255 + CHW.
    const TARGET: usize = 800;
    let resized = resize_bilinear(&bgr, width, height, TARGET, TARGET);
    let mut blob = vec![0.0f32; 3 * TARGET * TARGET];
    for index in 0..TARGET * TARGET {
        let src = index * 3;
        blob[index] = f32::from(resized[src]) / 255.0;
        blob[TARGET * TARGET + index] = f32::from(resized[src + 1]) / 255.0;
        blob[2 * TARGET * TARGET + index] = f32::from(resized[src + 2]) / 255.0;
    }

    // 4. Run: im_shape/scale_factor at the resize target → original coords.
    let tensor = |shape: Vec<usize>, data: Vec<f32>| {
        ort::value::Tensor::from_array((shape, data)).map_err(|error| error.to_string())
    };
    let im_shape = match tensor(vec![1, 2], vec![TARGET as f32, TARGET as f32]) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("layout-head: im_shape tensor: {error}");
            return 1;
        }
    };
    let image = match tensor(vec![1, 3, TARGET, TARGET], blob) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("layout-head: image tensor: {error}");
            return 1;
        }
    };
    let scale = match tensor(
        vec![1, 2],
        vec![TARGET as f32 / height as f32, TARGET as f32 / width as f32],
    ) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("layout-head: scale tensor: {error}");
            return 1;
        }
    };
    let mut session = session;
    let inputs: Vec<(&str, ort::session::SessionInputValue)> = vec![
        ("im_shape", im_shape.into()),
        ("image", image.into()),
        ("scale_factor", scale.into()),
    ];
    let outputs = match session.run(inputs) {
        Ok(outputs) => outputs,
        Err(error) => {
            eprintln!("layout-head: inference failed: {error}");
            return 1;
        }
    };

    // 5. Rows [class, score, x0, y0, x1, y1, read_order]; count from the
    //    second output (num_object).  Handle both [N,7] and [1,N,7].
    let boxes = match outputs.iter().next() {
        Some((_, value)) => value,
        None => {
            eprintln!("layout-head: model produced no outputs");
            return 1;
        }
    };
    let (shape, data) = match boxes.try_extract_tensor::<f32>() {
        Ok(extracted) => extracted,
        Err(error) => {
            eprintln!("layout-head: box tensor extract failed: {error}");
            return 1;
        }
    };
    let row_len = shape.last().copied().unwrap_or(0) as usize;
    if row_len < 7 {
        eprintln!("layout-head: box rows have {row_len} columns, need 7");
        return 1;
    }
    let total_elements: usize = shape.iter().map(|&dim| dim as usize).product();
    let mut count = total_elements / row_len;
    for (_, value) in outputs.iter().skip(1) {
        if let Ok((count_shape, data)) = value.try_extract_tensor::<i64>() {
            if count_shape
                .iter()
                .map(|&dim| dim as usize)
                .product::<usize>()
                > 0
            {
                count = data[0] as usize;
            }
            break;
        }
    }

    let pixels_per_point = f64::from(dpi) / 72.0;
    let mut regions: Vec<HeadRegion> = Vec::new();
    for row in 0..count.min(data.len() / row_len) {
        let base = row * row_len;
        let score = data[base + 1];
        if score < score_thresh {
            continue;
        }
        let class_id = data[base] as usize;
        let class = labels
            .get(class_id)
            .cloned()
            .unwrap_or_else(|| class_id.to_string());
        regions.push(HeadRegion {
            class,
            score,
            x0: f64::from(data[base + 2]) / pixels_per_point,
            y0: f64::from(data[base + 3]) / pixels_per_point,
            x1: f64::from(data[base + 4]) / pixels_per_point,
            y1: f64::from(data[base + 5]) / pixels_per_point,
            read_order: data[base + 6] as i64,
        });
    }
    // Model reading order first, ties by position (sandbox convention).
    regions.sort_by(|a, b| {
        a.read_order
            .cmp(&b.read_order)
            .then(a.y0.partial_cmp(&b.y0).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal))
    });

    let json: Vec<serde_json::Value> = regions
        .iter()
        .map(|region| {
            serde_json::json!({
                "class": region.class,
                "score": region.score,
                "x0": region.x0,
                "y0": region.y0,
                "x1": region.x1,
                "y1": region.y1,
                "read_order": region.read_order,
            })
        })
        .collect();
    let payload = serde_json::json!({
        "page": page,
        "dpi": dpi,
        "width_pt": f64::from(viewport.pixel_width()) / pixels_per_point,
        "height_pt": f64::from(viewport.pixel_height()) / pixels_per_point,
        "regions": json,
    });
    match flag_value(args, "--out") {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, serde_json::to_vec_pretty(&payload).unwrap())
            {
                eprintln!("layout-head: write failed: {error}");
                return 1;
            }
            println!("layout-head: {} regions -> {path}", regions.len());
        }
        None => println!("{}", serde_json::to_string_pretty(&payload).unwrap()),
    }
    0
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

/// The 25 PP-DocLayoutV3 labels (doclayoutv3.yml `label_list`), used when
/// `--labels` is not given.
fn default_labels() -> Vec<String> {
    [
        "abstract",
        "algorithm",
        "aside_text",
        "chart",
        "content",
        "display_formula",
        "doc_title",
        "figure_title",
        "footer",
        "footer_image",
        "footnote",
        "formula_number",
        "header",
        "header_image",
        "image",
        "inline_formula",
        "number",
        "paragraph_title",
        "reference",
        "reference_content",
        "seal",
        "table",
        "text",
        "vertical_text",
        "vision_footnote",
    ]
    .iter()
    .map(|label| label.to_string())
    .collect()
}

fn load_labels(path: &str) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut labels = Vec::new();
    let mut in_list = false;
    for line in text.lines() {
        if line.trim() == "label_list:" {
            in_list = true;
            continue;
        }
        if in_list {
            let trimmed = line.trim();
            if let Some(label) = trimmed.strip_prefix("- ") {
                labels.push(label.to_string());
            } else if !labels.is_empty() {
                break;
            }
        }
    }
    Ok(labels)
}
