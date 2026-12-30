//! Layout-preserving translation, text reflow and the CJK/measure helpers it needs.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

fn render_analysis_formulas(
    analysis: &mut torcular_layout::doc_ir::LayoutAnalysis,
    args: &[String],
) -> Result<(), String> {
    let mut pending = 0usize;
    for page in &analysis.pages {
        for region in &page.regions {
            if region.latex.is_some() && region.formula_png.is_none() {
                pending += 1;
            }
        }
    }
    if pending == 0 {
        return Ok(());
    }
    let requested = flag_value(args, "--tex-formula-script")
        .map(str::to_string)
        .unwrap_or_else(|| "tools/tex-formula-render.py".to_string());
    let script = if std::path::Path::new(&requested).is_file() {
        std::path::PathBuf::from(&requested)
    } else {
        let fallback = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/tex-formula-render.py");
        if fallback.is_file() {
            fallback
        } else {
            return Err(format!(
                "TeX formula helper {requested:?} not found (pass --tex-formula-script PATH)"
            ));
        }
    };
    let timeout = flag_value(args, "--tex-formula-timeout")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(20.0);
    let mut rendered = 0usize;
    for (page_index, page) in analysis.pages.iter_mut().enumerate() {
        for (region_index, region) in page.regions.iter_mut().enumerate() {
            let Some(latex) = region.latex.clone() else {
                continue;
            };
            if latex.trim().is_empty() || region.formula_png.is_some() {
                continue;
            }
            let output_path = std::env::temp_dir().join(format!(
                "torcular-formula-{}-{page_index}-{region_index}.png",
                std::process::id()
            ));
            let output = std::process::Command::new("python3")
                .arg(&script)
                .arg("--latex")
                .arg(&latex)
                .arg("--png")
                .arg(&output_path)
                .arg("--check")
                .arg("--dpi")
                .arg("300")
                .arg("--timeout")
                .arg(format!("{timeout}"))
                .output()
                .map_err(|error| format!("{}: launch TeX helper: {error}", script.display()))?;
            if !output.status.success() {
                let detail = String::from_utf8_lossy(&output.stderr);
                let detail = detail.trim();
                let _ = std::fs::remove_file(&output_path);
                return Err(format!(
                    "formula page {} region {} failed TeX render gate: {}",
                    page_index + 1,
                    region_index + 1,
                    if detail.is_empty() {
                        "tex helper failed"
                    } else {
                        detail
                    }
                ));
            }
            let png = std::fs::read(&output_path).map_err(|error| {
                format!(
                    "formula page {} region {}: read {}: {error}",
                    page_index + 1,
                    region_index + 1,
                    output_path.display()
                )
            });
            let _ = std::fs::remove_file(&output_path);
            region.formula_png = Some(png?);
            rendered += 1;
        }
    }
    eprintln!(
        "torcular translate-dual: rendered {rendered} formula image(s) with {}",
        script.display()
    );
    Ok(())
}

pub(crate) fn translate_dual_cli(input: &str, output: &str, args: &[String]) -> ExitCode {
    let stage = match flag_value(args, "--stage").unwrap_or("write") {
        "pages" => torcular_engine::TranslateStage::Pages,
        "pairs" => torcular_engine::TranslateStage::Pairs,
        "inspect" => torcular_engine::TranslateStage::Inspect,
        "write" => torcular_engine::TranslateStage::Write,
        other => {
            eprintln!("torcular translate-dual: --stage {other}: expected pages|pairs|inspect|write");
            return ExitCode::from(2);
        }
    };
    let pairs = match flag_value(args, "--pairs") {
        Some(path) => match load_paragraph_pairs(path) {
            Ok(pairs) => Some(pairs),
            Err(err) => {
                eprintln!("torcular translate-dual: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let staged = args.iter().any(|arg| arg == "--stage") || pairs.is_some();
    // The pages/pairs stages open and inventory the clone pages; they never
    // typeset, so an output face is not required until inspection/writing.
    let font_required = !staged
        || matches!(
            stage,
            torcular_engine::TranslateStage::Inspect
                | torcular_engine::TranslateStage::Write
        );
    let font_path = flag_value(args, "--font");
    let font_data: Option<Vec<u8>> = match &font_path {
        Some(path) => match std::fs::read(path) {
            Ok(data) => Some(data),
            Err(err) => {
                eprintln!("torcular translate-dual: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        None if !font_required => None,
        None => {
            eprintln!("torcular translate-dual: --font FONT.ttf is required (output face)");
            return ExitCode::from(2);
        }
    };
    let font_bytes: &[u8] = font_data.as_deref().unwrap_or(&[]);

    // Bold companion output font: a sibling of the requested regular face
    // with `Regular` replaced by `Bold` (NotoSerifCJKsc-Regular.otf ->
    // NotoSerifCJKsc-Bold.otf).  Optional — bold paragraphs fall back to
    // the regular face when absent.
    let bold_font_data = font_path
        .as_ref()
        .and_then(|path| std::fs::read(path.replace("Regular", "Bold")).ok());
    let seed = flag_value(args, "--seed")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0x5EED);
    let scale_floor = flag_value(args, "--scale-floor")
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.3)
        .clamp(0.1, 1.0);
    let line_skip = flag_value(args, "--line-skip")
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(1.5)
        .clamp(1.0, 3.0);
    let layout = match flag_value(args, "--layout").unwrap_or("exact") {
        "native" => torcular_engine::LayoutStrategy::Native,
        "xycut" => torcular_engine::LayoutStrategy::XyCut,
        _ => torcular_engine::LayoutStrategy::Exact,
    };
    let decisions_path = flag_value(args, "--decisions").map(str::to_string);
    let options = torcular_engine::TypesetOptions {
        line_skip,
        scale_floor,
        usable_height: 0.92,
        layout,
        decisions: decisions_path.is_some(),
    };
    let mock = match flag_value(args, "--mock").unwrap_or("shift") {
        "perturb" => torcular_engine::TranslateMock::Perturb,
        "zh" => torcular_engine::TranslateMock::Zh,
        "llm" => torcular_engine::TranslateMock::Llm,
        _ => torcular_engine::TranslateMock::Shift,
    };
    // Target language for LLM mode (defaults to Chinese).
    if let Some(lang) = flag_value(args, "--lang") {
        std::env::set_var("TARGET_LANG", &lang);
    }

    // Optional table cell grid (SLANet-plus output): table paragraphs on a
    // covered page are split into one paragraph per cell and re-flowed
    // inside their cell box.
    let mono = args.iter().any(|arg| arg == "--mono");
    // Japanese/Korean output fonts: auto-detect from the system's Noto
    // Serif CJK collection when the flags are given without a path.
    let font_jp: Option<Vec<u8>> = flag_value(args, "--font-jp").and_then(|path| {
        std::fs::read(path)
            .or_else(|_| auto_detect_cjk_font("jp"))
            .map_err(|err| eprintln!("torcular translate-dual: --font-jp: {err}"))
            .ok()
    });
    let font_ko: Option<Vec<u8>> = flag_value(args, "--font-ko").and_then(|path| {
        std::fs::read(path)
            .or_else(|_| auto_detect_cjk_font("kr"))
            .map_err(|err| eprintln!("torcular translate-dual: --font-ko: {err}"))
            .ok()
    });
    if let Some(jp) = &font_jp {
        eprintln!(
            "torcular translate-dual: JP output font loaded ({} bytes)",
            jp.len()
        );
    }
    if let Some(ko) = &font_ko {
        eprintln!(
            "torcular translate-dual: KO output font loaded ({} bytes)",
            ko.len()
        );
    }
    let cell_grids = match flag_value(args, "--cell-grid") {
        Some(path) => match load_cell_grid(&path) {
            Ok(grids) => Some(grids),
            Err(err) => {
                eprintln!("torcular translate-dual: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    // Portable external layout analysis / OCR lines (PP-Structure / PP-OCR,
    // SLANet, ...).  The JSON contract lives in torcular-layout; OCR
    // inference stays outside the engine (GPU host).
    let mut analysis = match flag_value(args, "--analysis") {
        Some(path) => match std::fs::read(path).map_err(|err| format!("{path}: {err}")) {
            Ok(bytes) => {
                match serde_json::from_slice::<torcular_layout::doc_ir::LayoutAnalysis>(&bytes) {
                    Ok(analysis) => Some(analysis),
                    Err(error) => match serde_json::from_slice::<serde_json::Value>(&bytes)
                        .ok()
                        .and_then(|value| {
                            crate::layout_decoder::detector_json_to_analysis(&value).ok()
                        }) {
                        Some(analysis) => Some(analysis),
                        None => {
                            eprintln!("torcular translate-dual: {path}: {error}");
                            return ExitCode::from(1);
                        }
                    },
                }
            }
            Err(err) => {
                eprintln!("torcular translate-dual: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    if args.iter().any(|arg| arg == "--tex-formula") {
        if let Some(analysis) = analysis.as_mut() {
            if let Err(error) = render_analysis_formulas(analysis, args) {
                eprintln!("torcular translate-dual: --tex-formula: {error}");
                return ExitCode::from(1);
            }
        }
    }
    let started = std::time::Instant::now();
    let (out_bytes, report) = if let Some(analysis) = analysis.as_ref() {
        let input_bytes = match std::fs::read(input) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("torcular translate-dual: {input}: {err}");
                return ExitCode::from(1);
            }
        };
        let input_file = torcular_syntax::PdfFile::from_bytes(input_bytes);
        let result = if staged {
            torcular_write::translate::translate_dual_staged_with_analysis(
                &input_file,
                font_bytes,
                &options,
                stage,
                pairs.as_deref(),
                Some(analysis),
            )
        } else {
            torcular_write::translate::translate_dual_with_layout(
                &input_file,
                font_bytes,
                bold_font_data.as_deref(),
                cell_grids.as_deref(),
                Some(analysis),
                &options,
                seed,
                mock,
            )
        };
        match result {
            Ok(result) => result,
            Err(err) => {
                eprintln!("torcular translate-dual: {input}: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        let document =
            match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
                Ok(document) => document,
                Err(err) => {
                    eprintln!("torcular translate-dual: {input}: {err}");
                    return ExitCode::from(1);
                }
            };
        let request = torcular_engine::DualTranslateRequest {
            font_data: font_bytes,
            bold_font_data: bold_font_data.as_deref(),
            options: &options,
            seed,
            mock,
            stage: if staged { Some(stage) } else { None },
            pairs: pairs.as_deref(),
            grids: cell_grids.as_deref(),
        };
        match document.translate_dual(&request) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("torcular translate-dual: {input}: {err}");
                return ExitCode::from(1);
            }
        }
    };
    let out_bytes = if mono {
        match torcular_engine::strip_source_pages(&out_bytes) {
            Ok(mono) => mono,
            Err(err) => {
                eprintln!("torcular translate-dual: mono strip failed: {err}");
                out_bytes
            }
        }
    } else {
        out_bytes
    };
    if let Err(err) = std::fs::write(output, &out_bytes) {
        eprintln!("torcular translate-dual: {output}: {err}");
        return ExitCode::from(1);
    }

    if args.iter().any(|arg| arg == "--verify") {
        match torcular_engine::verify_dual(&out_bytes, &report) {
            Ok(verification) => {
                println!(
                    "verify: {} pages (expected {}), {} checks, {} missing, {} leaked -> {}",
                    verification.pages_found,
                    verification.pages_expected,
                    verification.checked,
                    verification.missing.len(),
                    verification.leaked.len(),
                    if verification.passed { "PASS" } else { "FAIL" }
                );
                if !verification.passed {
                    for (page, sample) in verification.missing.iter().take(8) {
                        eprintln!("verify: missing sample on out page {page}: {sample:?}");
                    }
                    for (page, prefix) in verification.leaked.iter().take(8) {
                        eprintln!("verify: leaked source on out page {page}: {prefix:?}");
                    }
                    return ExitCode::from(1);
                }
            }
            Err(err) => {
                eprintln!("torcular translate-dual: verify: {err}");
                return ExitCode::from(1);
            }
        }
    }

    // The decision log is a separate artifact (`--decisions`); keep it out of
    // the QA JSON so the report stays readable.
    let report_json = serde_json::to_value(&report)
        .ok()
        .map(|mut value| {
            if let Some(object) = value.as_object_mut() {
                object.remove("decisions");
            }
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
        })
        .unwrap_or_else(|| "{}".into());
    if let Some(report_path) = flag_value(args, "--report") {
        if let Err(err) = std::fs::write(report_path, &report_json) {
            eprintln!("torcular translate-dual: report: {err}");
            return ExitCode::from(1);
        }
    }
    if let Some(path) = &decisions_path {
        let log = report.decisions.as_deref().unwrap_or_default();
        if let Err(err) = std::fs::write(path, log) {
            eprintln!("torcular translate-dual: decisions: {err}");
            return ExitCode::from(1);
        }
    }
    println!(
        "torcular translate-dual: {} pages, {} paragraphs translated ({} overflowed) in {:.1}s -> {output}",
        report.pages.len(),
        report.translated,
        report.overflowed,
        started.elapsed().as_secs_f64()
    );
    if flag_value(args, "--report").is_none() {
        println!("{report_json}");
    }
    ExitCode::SUCCESS
}


/// Translation map accepted by `translate --map`.
///
/// v1 is the flat `{"source": "target"}` object matched against every line or
/// block with that source text.  v2 adds a page, a bbox and optional style /
/// continuation per segment, so two lines with the same source text can be
/// translated independently.
#[derive(Clone, Debug)]
pub(crate) enum TranslateMap {
    Flat(std::collections::BTreeMap<String, String>),
    V2(Vec<MapSegment>),
}


#[derive(Clone, Debug, Default)]
pub(crate) struct MapStyle {
    /// Point size that overrides the source size for this segment.
    size: Option<f64>,
    /// Recorded in the report; switching the output face is a later task.
    font: Option<String>,
}


#[derive(Clone, Debug)]
pub(crate) struct MapSegment {
    pub(crate) page: u32,
    pub(crate) id: Option<String>,
    /// `[left, bottom, right, top]` in points, bottom-left origin, the same
    /// frame as the layout boxes and `layout regions`.
    pub(crate) bbox: [f64; 4],
    source: String,
    pub(crate) target: String,
    style: MapStyle,
    continuation: Option<String>,
    /// Optional XFA datasets path (form1.address.city).  When present it
    /// binds this segment to a datasets leaf before any page placement.
    pub(crate) field_path: Option<String>,
}


/// A segment is accepted when the intersection covers at least half of the
/// smaller box: a line inside a selected block counts, and a block whose lines
/// fill the selection counts.
pub(crate) const MAP_BBOX_MIN_RATIO: f64 = 0.5;


impl TranslateMap {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        let serde_json::Value::Object(object) = &value else {
            return Err("expected a JSON object".to_string());
        };
        // Detect v2 by shape: a `pages` array of `{page, segments}` objects.
        if object.get("pages").is_some_and(serde_json::Value::is_array) {
            return Self::parse_v2(object);
        }
        let flat: std::collections::BTreeMap<String, String> =
            serde_json::from_value(value).map_err(|error| error.to_string())?;
        Ok(Self::Flat(flat))
    }

    pub(crate) fn parse_v2(object: &serde_json::Map<String, serde_json::Value>) -> Result<Self, String> {
        if let Some(schema) = object.get("schema") {
            let schema = schema
                .as_str()
                .ok_or_else(|| "schema: expected a string".to_string())?;
            if schema != "torcular.translate-map.v2" {
                return Err(format!("unsupported map schema {schema:?}"));
            }
        }
        let pages = object["pages"]
            .as_array()
            .ok_or_else(|| "pages: expected an array".to_string())?;
        let mut segments = Vec::new();
        for (page_index, page) in pages.iter().enumerate() {
            let page = page
                .as_object()
                .ok_or_else(|| format!("pages[{page_index}]: expected an object"))?;
            let number = page
                .get("page")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| format!("pages[{page_index}].page: expected a page number"))?;
            let number = u32::try_from(number)
                .ok()
                .filter(|page| *page > 0)
                .ok_or_else(|| {
                    format!("pages[{page_index}].page: expected a 1-based page number")
                })?;
            let list = page
                .get("segments")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("pages[{page_index}].segments: expected an array"))?;
            for (segment_index, segment) in list.iter().enumerate() {
                let label = format!("pages[{page_index}].segments[{segment_index}]");
                let segment = segment
                    .as_object()
                    .ok_or_else(|| format!("{label}: expected an object"))?;
                let bbox = segment
                    .get("bbox")
                    .and_then(serde_json::Value::as_array)
                    .filter(|bbox| bbox.len() == 4)
                    .ok_or_else(|| format!("{label}.bbox: expected [left, bottom, right, top]"))?;
                let mut box_ = [0.0f64; 4];
                for (value, slot) in bbox.iter().zip(box_.iter_mut()) {
                    *slot = value
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| format!("{label}.bbox: expected finite numbers"))?;
                }
                if box_[2] < box_[0] || box_[3] < box_[1] {
                    return Err(format!(
                        "{label}.bbox: right/top must not be below left/bottom"
                    ));
                }
                let source = segment
                    .get("source")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| format!("{label}.source: expected a string"))?
                    .to_string();
                let target = segment
                    .get("target")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let id = match segment.get("id") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.id: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let continuation = match segment.get("continuation") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.continuation: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let field_path = match segment.get("field_path") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.field_path: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let mut style = MapStyle::default();
                if let Some(value) = segment.get("style") {
                    let style_object = value
                        .as_object()
                        .ok_or_else(|| format!("{label}.style: expected an object"))?;
                    if let Some(size) = style_object.get("size") {
                        let size = size
                            .as_f64()
                            .filter(|size| size.is_finite() && *size > 0.0)
                            .ok_or_else(|| {
                                format!("{label}.style.size: expected a positive number")
                            })?;
                        style.size = Some(size);
                    }
                    if let Some(font) = style_object.get("font") {
                        style.font = Some(
                            font.as_str()
                                .ok_or_else(|| format!("{label}.style.font: expected a string"))?
                                .to_string(),
                        );
                    }
                }
                segments.push(MapSegment {
                    page: number,
                    id,
                    bbox: box_,
                    source,
                    target,
                    style,
                    continuation,
                    field_path,
                });
            }
        }
        Ok(Self::V2(segments))
    }

    pub(crate) fn is_v2(&self) -> bool {
        matches!(self, Self::V2(_))
    }

    pub(crate) fn segment_count(&self) -> usize {
        match self {
            Self::Flat(_) => 0,
            Self::V2(segments) => segments.len(),
        }
    }

    pub(crate) fn segment(&self, index: usize) -> Option<&MapSegment> {
        match self {
            Self::Flat(_) => None,
            Self::V2(segments) => segments.get(index),
        }
    }

    /// v1 lookup, unchanged: the flat map is global and keyed by the exact
    /// line/block source text.
    pub(crate) fn flat_lookup<'a>(&'a self, key: &str) -> Option<&'a str> {
        match self {
            Self::Flat(map) => map
                .get(key)
                .map(String::as_str)
                .filter(|target| !target.trim().is_empty()),
            Self::V2(_) => None,
        }
    }

    /// Locale-insensitive v1 lookup for annotation text: an exact key first,
    /// then a whitespace-normalised match so a wrapped /Contents still finds
    /// its single-line map entry.
    pub(crate) fn flat_lookup_annotation<'a>(&'a self, key: &str) -> Option<&'a str> {
        let Self::Flat(map) = self else {
            return None;
        };
        if let Some(target) = map.get(key.trim()) {
            if !target.trim().is_empty() {
                return Some(target.as_str());
            }
        }
        let normalized = normalize_whitespace(key);
        map.iter()
            .find(|(source, _)| normalize_whitespace(source) == normalized)
            .and_then(|(_, target)| (!target.trim().is_empty()).then_some(target.as_str()))
    }

    /// Dataset match for `translate --xfa-datasets`.  v1 keys on the value
    /// text; v2 uses `field_path` first (exact), then an unused segment with
    /// the same source.  Datasets are document-level, so no page or bbox is
    /// required.
    pub(crate) fn match_dataset(&self, path: &str, source: &str, used: &mut [bool]) -> Option<&str> {
        let Self::V2(segments) = self else {
            return self.flat_lookup_annotation(source);
        };
        let mut by_path = None;
        let mut by_source = None;
        let key = normalize_whitespace(source);
        for (index, segment) in segments.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true) || segment.target.trim().is_empty() {
                continue;
            }
            if by_path.is_none() && segment.field_path.as_deref() == Some(path) {
                by_path = Some(index);
                continue;
            }
            if by_source.is_none()
                && !key.is_empty()
                && normalize_whitespace(&segment.source) == key
            {
                by_source = Some(index);
            }
        }
        let index = by_path.or(by_source)?;
        used[index] = true;
        Some(segments[index].target.as_str())
    }

    /// Best unused v2 segment for one layout unit on `page`.  Requires both a
    /// source match (whitespace-normalised) and a bbox overlap of at least
    /// `MAP_BBOX_MIN_RATIO` over the smaller box.
    pub(crate) fn match_unit(
        &self,
        page: u32,
        bbox: &torcular_layout::Rect,
        source: &str,
        used: &[bool],
    ) -> Option<usize> {
        let Self::V2(segments) = self else {
            return None;
        };
        let key = normalize_whitespace(source);
        if key.is_empty() {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (index, segment) in segments.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true)
                || segment.page != page
                || segment.target.trim().is_empty()
                || normalize_whitespace(&segment.source) != key
            {
                continue;
            }
            let ratio = bbox_match_ratio(&segment.bbox, bbox);
            if ratio < MAP_BBOX_MIN_RATIO {
                continue;
            }
            if best.is_none_or(|(_, best_ratio)| ratio > best_ratio) {
                best = Some((index, ratio));
            }
        }
        best.map(|(index, _)| index)
    }

    /// Segments that never matched a layout unit (or whose target is empty),
    /// for `report.unmatched`.
    pub(crate) fn unmatched_json(&self, used: &[bool]) -> Vec<serde_json::Value> {
        let Self::V2(segments) = self else {
            return Vec::new();
        };
        segments
            .iter()
            .enumerate()
            .filter(|(index, _)| !used.get(*index).copied().unwrap_or(false))
            .map(|(_, segment)| {
                let mut value = serde_json::json!({
                    "page": segment.page,
                    "source": segment.source,
                    "target": segment.target,
                    "bbox": segment.bbox,
                    "reason": if segment.target.trim().is_empty() {
                        "empty target"
                    } else {
                        "no matching line or block"
                    },
                });
                if let Some(id) = &segment.id {
                    value["id"] = serde_json::json!(id);
                }
                if let Some(continuation) = &segment.continuation {
                    value["continuation"] = serde_json::json!(continuation);
                }
                if let Some(font) = &segment.style.font {
                    value["font"] = serde_json::json!(font);
                }
                if let Some(path) = &segment.field_path {
                    value["field_path"] = serde_json::json!(path);
                }
                value
            })
            .collect()
    }
}


pub(crate) fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}


pub(crate) fn bbox_match_ratio(segment: &[f64; 4], layout: &torcular_layout::Rect) -> f64 {
    let source = [
        points(layout.left),
        points(layout.bottom),
        points(layout.right),
        points(layout.top),
    ];
    let width = (segment[2].min(source[2]) - segment[0].max(source[0])).max(0.0);
    let height = (segment[3].min(source[3]) - segment[1].max(source[1])).max(0.0);
    let intersection = width * height;
    let segment_area = ((segment[2] - segment[0]) * (segment[3] - segment[1])).max(0.0);
    let source_area = ((source[2] - source[0]) * (source[3] - source[1])).max(0.0);
    let smaller = segment_area.min(source_area);
    if smaller <= 1e-9 {
        // Degenerate boxes (a single glyph with no ink height): fall back to
        // centre containment so a selected line is still matchable.
        let x = (source[0] + source[2]) / 2.0;
        let y = (source[1] + source[3]) / 2.0;
        return if x >= segment[0] && x <= segment[2] && y >= segment[1] && y <= segment[3] {
            1.0
        } else {
            0.0
        };
    }
    intersection / smaller
}


/// Plans and applies the `--xfa-datasets` write-back.
///
/// Static datasets values are matched through the map (v1 by value text, v2 by
/// `field_path` then value), the matches are written into the datasets packet
/// in `document`, and the report records what happened.  Returns `None` when
/// the document has no XFA datasets packet, so no report section is emitted.
pub(crate) fn plan_xfa_datasets(
    document: &mut torcular_syntax::Document,
    map: &TranslateMap,
    used: &mut [bool],
) -> Option<(
    Vec<torcular_xfa::DatasetEdit>,
    std::collections::BTreeSet<String>,
    serde_json::Value,
)> {
    let values = {
        let form = torcular_xfa::XfaForm::from_document(document)
            .ok()
            .flatten()?;
        form.dataset_packet()?;
        form.dataset_values()
    };

    let mut targets: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut edits: Vec<torcular_xfa::DatasetEdit> = Vec::new();
    let mut unmatched_fields: Vec<serde_json::Value> = Vec::new();
    for value in values {
        if value.value.trim().is_empty() {
            continue;
        }
        match map.match_dataset(&value.path, &value.value, used) {
            Some(target) => {
                targets.insert(value.path.clone(), target.to_string());
                edits.push(torcular_xfa::DatasetEdit {
                    path: value.path,
                    value: target.to_string(),
                });
            }
            None => unmatched_fields.push(serde_json::json!({
                "path": value.path,
                "source": value.value,
                "reason": "no matching map entry",
            })),
        }
    }

    let (applied, skipped, unmatched) = match torcular_xfa::write_dataset_edits(document, &edits) {
        Ok(Some(report)) => (report.applied, report.skipped, report.unmatched),
        Ok(None) => (Vec::new(), Vec::new(), Vec::new()),
        Err(error) => {
            eprintln!("warning: translate: XFA datasets: {error}");
            let skipped = edits
                .iter()
                .map(|edit| torcular_xfa::DatasetSkip {
                    path: edit.path.clone(),
                    reason: error.to_string(),
                })
                .collect();
            (Vec::new(), skipped, Vec::new())
        }
    };

    let applied_paths: std::collections::BTreeSet<&str> =
        applied.iter().map(|value| value.path.as_str()).collect();
    let write_edits: Vec<torcular_xfa::DatasetEdit> = edits
        .iter()
        .filter(|edit| applied_paths.contains(edit.path.as_str()))
        .cloned()
        .collect();

    let mut sources = std::collections::BTreeSet::new();
    let mut fields = Vec::new();
    for old in &applied {
        sources.insert(old.value.trim().to_string());
        fields.push(serde_json::json!({
            "path": old.path,
            "source": old.value,
            "target": targets.get(&old.path).cloned().unwrap_or_default(),
        }));
    }
    let skipped_fields: Vec<serde_json::Value> = skipped
        .iter()
        .map(|skip| serde_json::json!({"path": skip.path, "reason": skip.reason}))
        .collect();
    for path in &unmatched {
        unmatched_fields.push(serde_json::json!({
            "path": path,
            "reason": "no matching datasets leaf",
        }));
    }
    let report = serde_json::json!({
        "translated": fields.len(),
        "unmatched": unmatched_fields.len(),
        "skipped": skipped_fields.len(),
        "fields": fields,
        "unmatched_fields": unmatched_fields,
        "skipped_fields": skipped_fields,
    });
    Some((write_edits, sources, report))
}


/// Report fields a v2 segment contributes to a placement.  v1 placements get
/// no new keys, so existing reports stay unchanged.
pub(crate) fn add_segment_fields(value: &mut serde_json::Value, segment: Option<&MapSegment>) {
    let Some(segment) = segment else {
        return;
    };
    if let Some(id) = &segment.id {
        value["id"] = serde_json::json!(id);
    }
    if let Some(continuation) = &segment.continuation {
        value["continuation"] = serde_json::json!(continuation);
    }
    if let Some(font) = &segment.style.font {
        value["font"] = serde_json::json!(font);
    }
}


pub(crate) fn add_map_report(value: &mut serde_json::Value, map: &TranslateMap, used: &[bool]) {
    if map.is_v2() {
        value["unmatched"] = serde_json::json!(map.unmatched_json(used));
    }
}


pub(crate) fn translate_pdf(input: &str, output: &str, args: &[String]) -> ExitCode {
    let map_path = match flag_value(args, "--map") {
        Some(path) => path,
        None => {
            eprintln!("torcular translate: missing --map");
            return ExitCode::from(2);
        }
    };
    let map = match std::fs::read_to_string(map_path)
        .map_err(|error| error.to_string())
        .and_then(|text| TranslateMap::parse(&text))
    {
        Ok(map) => map,
        Err(message) => {
            eprintln!("torcular translate: {map_path}: {message}");
            return ExitCode::from(1);
        }
    };
    let mut used_segments = vec![false; map.segment_count()];
    let engine_document =
        match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
            Ok(document) => document,
            Err(err) => {
                eprintln!("torcular translate: {input}: {err}");
                return ExitCode::from(1);
            }
        };
    let mut document = match engine_document.graph() {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let info = torcular_content::DocumentInfo {
        version: engine_document.version().to_string(),
        pages: engine_document.pages().to_vec(),
        diagnostics: Vec::new(),
    };

    let font_data = match flag_value(args, "--font") {
        Some(path) => match std::fs::read(path) {
            Ok(data) => Some(data),
            Err(err) => {
                eprintln!("torcular translate: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        // No explicit face: pick one from the font map so CJK targets do not
        // fall back to a Latin substitute.  `--font-map` names the table;
        // omitting it keeps the writer's default substitution.
        None => {
            let target = flag_value(args, "--font-map").and_then(|path| {
                std::fs::read_to_string(path).ok().and_then(|text| {
                    serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|value| {
                            value["default"]["target"]
                                .as_str()
                                .map(str::to_string)
                        })
                })
            });
            match target {
                Some(name) => match auto_detect_cjk_font("zh") {
                    Ok(data) => {
                        eprintln!("torcular translate: output face {name} (system font)");
                        Some(data)
                    }
                    Err(err) => {
                        eprintln!("torcular translate: {err}");
                        None
                    }
                },
                None => None,
            }
        }
    };
    // --shaped-measure shapes the measurement and, when the run is a plain
    // one-to-one mapping, carries the same kern into the painted TJ array so
    // ink width matches the measurement.  Ligatures and joined scripts still
    // paint unshaped (T-TYPE-1b2).  Off keeps the per-character widths and the
    // plain Tj bytes of the 29a526e binary.
    let measure = if args.iter().any(|arg| arg == "--shaped-measure") {
        Measure::ON
    } else {
        Measure::OFF
    }
    .with_punctuation_compression(args.iter().any(|arg| arg == "--punctuation-compression"));
    let shaped_measure = measure.shaped
        && font_data
            .as_deref()
            .is_some_and(torcular_write::shaping::shaping_supported);
    let reflow = args.iter().any(|arg| arg == "--reflow");
    let bilingual = args.iter().any(|arg| arg == "--bilingual");
    let in_place = args.iter().any(|arg| arg == "--in-place");
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let surgical = args.iter().any(|arg| arg == "--surgical");
    let xfa_datasets = args.iter().any(|arg| arg == "--xfa-datasets");
    let qa_strict = args.iter().any(|arg| arg == "--qa-strict");
    let qa_tolerance = match flag_value(args, "--qa-tolerance") {
        Some(value) => match value.parse::<f64>() {
            Ok(tolerance) if tolerance.is_finite() && tolerance >= 0.0 => Some(tolerance),
            _ => {
                eprintln!("torcular translate: --qa-tolerance: expected a non-negative number");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let qa_dpi = match flag_value(args, "--qa-dpi") {
        Some(value) => match value.parse::<f32>() {
            Ok(dpi) if dpi.is_finite() && dpi > 0.0 => Some(dpi),
            _ => {
                eprintln!("torcular translate: --qa-dpi: expected a positive number");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let qa_ink = args.iter().any(|arg| arg == "--qa-ink");
    let qa_config = (args.iter().any(|arg| arg == "--qa")
        || qa_strict
        || qa_tolerance.is_some()
        || qa_dpi.is_some()
        || qa_ink)
    .then(|| qa::QaConfig {
        dpi: qa_dpi.unwrap_or(72.0),
        tolerance: qa_tolerance.unwrap_or(qa::DEFAULT_TOLERANCE),
        iou_threshold: qa::DEFAULT_IOU,
        mask_pad_pt: qa::DEFAULT_MASK_PAD_PT,
        strict: qa_strict,
    });
    if in_place && reflow {
        eprintln!("torcular translate: --in-place cannot be combined with --reflow");
        return ExitCode::from(2);
    }
    if in_place && bilingual {
        eprintln!("torcular translate: --in-place cannot be combined with --bilingual");
        return ExitCode::from(2);
    }
    if surgical && in_place {
        eprintln!("torcular translate: --surgical cannot be combined with --in-place");
        return ExitCode::from(2);
    }
    if surgical && bilingual {
        eprintln!("torcular translate: --surgical cannot be combined with --bilingual");
        return ExitCode::from(2);
    }
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular translate: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    if let Some(filter) = &page_filter {
        if !info.pages.iter().any(|page| filter.contains(&page.index)) {
            eprintln!("torcular translate: --pages selects no page in this document");
            return ExitCode::from(1);
        }
    }
    let mut overlay = Vec::new();
    // Source lines that had a single MCID but could not be re-tagged (a
    // neighbouring line shares the MCID, or a reflow split it into several
    // output lines) fall back to an unmarked overlay and are counted here.
    let mut untagged_fallback_lines = 0usize;
    let mut replacements = Vec::new();
    let mut placements: Vec<serde_json::Value> = Vec::new();
    let mut qa_placements: Vec<qa::PlacementInput> = Vec::new();
    let mut reflow_skipped: Vec<serde_json::Value> = Vec::new();
    let mut unsupported_layout: Vec<serde_json::Value> = Vec::new();
    let mut region_pages: Vec<serde_json::Value> = Vec::new();
    let mut selection: std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>> =
        std::collections::BTreeMap::new();
    // QA mask: every source text line, translated or left untouched.  It is
    // not the strip selection (which stays translated-only); it only tells
    // the mask-aware diff that changes on preserved source text are not
    // translation spill.
    let mut qa_mask: std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>> =
        std::collections::BTreeMap::new();
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    // Static datasets write-back is opt-in: without the flag the document and
    // the output bytes follow the existing path exactly.
    let mut xfa_dataset_sources: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut xfa_dataset_edits: Vec<torcular_xfa::DatasetEdit> = Vec::new();
    let mut xfa_datasets_report: Option<serde_json::Value> = None;
    if xfa_datasets {
        if let Some((edits, sources, report)) =
            plan_xfa_datasets(&mut document, &map, &mut used_segments)
        {
            xfa_dataset_edits = edits;
            xfa_dataset_sources = sources;
            xfa_datasets_report = Some(report);
        }
    }
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        // A datasets value that the XFA painter already draws should not be
        // overlaid a second time.  Only pages painted from the template (the
        // XFA-owned fallback page) qualify; a static page whose visible text
        // comes from its content stream keeps the normal overlay path.
        let xfa_painted = !xfa_dataset_sources.is_empty()
            && torcular_content::page_is_xfa_fallback(&document, page.object_id);
        let mut interpreter = torcular_content::Interpreter::for_page_with_search_and_fonts(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if run_page_or_xfa(
            &mut interpreter,
            &document,
            page,
            &search,
            "translate",
            xfa_datasets,
        )
        .is_err()
        {
            continue;
        }
        let (layout, display_list) = interpreter.finish_page();
        // The translation-facing view of the page: text lines are the unit,
        // graphic regions are the keep-out.  Reported per placement and used
        // as the surgical strip selection below.
        let page_regions = torcular_content::page_regions(&layout, &display_list, page);
        region_pages.push(region_page_json(&page_regions));
        {
            let boxes = qa_mask.entry(page.index).or_default();
            for block in &layout.blocks {
                for line in &block.lines {
                    boxes.push(line_selection_box(&layout, line));
                }
            }
        }
        if reflow {
            for (block_index, block) in layout.blocks.iter().enumerate() {
                // RTL and vertical/rotated lines keep their source layout: the
                // reflow path below only draws horizontal lines.  Supported
                // lines of a mixed block are still translated; the unsupported
                // lines of that block are never stripped.
                let vertical_flags = vertical_cjk_lines(&layout, block);
                let mut supported: Vec<&torcular_layout::Line> = Vec::new();
                let mut over_graphic: Vec<(&torcular_layout::Line, &'static str)> = Vec::new();
                let mut unsupported_reason = None;
                let mut unsupported_lines = 0usize;
                let mut unsupported_source: Vec<String> = Vec::new();
                for (index, line) in block.lines.iter().enumerate() {
                    if xfa_painted && xfa_dataset_sources.contains(line_text(&layout, line).trim())
                    {
                        continue;
                    }
                    let runs = layout.line_runs(line);
                    let reason = unsupported_layout_reason(
                        vertical_flags.get(index).copied().unwrap_or(false)
                            || runs.iter().any(|run| run.vertical),
                        runs.iter()
                            .any(|run| matches!(run.dir, torcular_layout::TextDirection::Rtl)),
                        line.orientation,
                    );
                    match reason {
                        Some(reason) => {
                            unsupported_lines += 1;
                            unsupported_source.push(line_text(&layout, line));
                            unsupported_reason.get_or_insert(reason);
                        }
                        None => {
                            if let Some((kind, _)) = line_over_graphic(&page_regions, &line.bbox)
                            {
                                over_graphic.push((line, kind.as_str()));
                            } else {
                                supported.push(line);
                            }
                        }
                    }
                }
                if let Some(reason) = unsupported_reason {
                    let kept_source = supported
                        .iter()
                        .map(|line| line_text(&layout, line))
                        .chain(over_graphic.iter().map(|(line, _)| line_text(&layout, line)))
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    unsupported_layout.push(serde_json::json!({
                        "page": page.index,
                        "source": unsupported_source.join(" "),
                        "kept_source": kept_source,
                        "reason": reason,
                        "unsupported_lines": unsupported_lines,
                        "kept_lines": supported.len() + over_graphic.len(),
                        "bbox": [
                            points(block.bbox.left),
                            points(block.bbox.bottom),
                            points(block.bbox.right),
                            points(block.bbox.top),
                        ],
                    }));
                }
                // Lines sitting on a non-background graphic (caption on an
                // image, label inside a pattern) are placed at their source
                // anchors with no white cover: they never enter the normal
                // re-flow path and the graphic under them is preserved.
                for (line, graphic_kind) in over_graphic {
                    if xfa_painted
                        && xfa_dataset_sources.contains(line_text(&layout, line).trim())
                    {
                        continue;
                    }
                    let source = line_text(&layout, line);
                    if source.trim().is_empty() {
                        continue;
                    }
                    let (target, matched_segment) = if map.is_v2() {
                        match map.match_unit(page.index, &line.bbox, &source, &mut used_segments)
                        {
                            Some(index) => {
                                used_segments[index] = true;
                                let segment = map.segment(index).expect("matched segment");
                                (segment.target.clone(), Some(segment))
                            }
                            None => continue,
                        }
                    } else {
                        match map.flat_lookup(&source) {
                            Some(target) => (target.to_string(), None),
                            None => continue,
                        }
                    };
                    let line_runs = layout.line_runs(line);
                    let Some(first) = line_runs.first() else {
                        continue;
                    };
                    let mut size = first.font_size as f32 / 1_000_000.0;
                    if let Some(style_size) =
                        matched_segment.and_then(|segment| segment.style.size)
                    {
                        size = style_size as f32;
                    }
                    if size <= 0.0 {
                        continue;
                    }
                    let original_size = size;
                    let source_width = line.bbox.width() as f64 / 1_000_000.0;
                    let mut target_width = match &font_data {
                        Some(_) => 0.0,
                        None => torcular_write::measure_standard_text_width(
                            &target,
                            f64::from(size),
                        ),
                    };
                    if let Some(font_data) = &font_data {
                        if let Some(width) =
                            measure.width(font_data, &target, f64::from(size))
                        {
                            target_width = width;
                            if width > source_width && source_width > 0.0 {
                                size = (f64::from(size) * source_width / width) as f32;
                            }
                        }
                    }
                    let target_box = [
                        first.origin.x as f32 / 1_000_000.0,
                        line.baseline as f32 / 1_000_000.0 - size * 0.25,
                        first.origin.x as f32 / 1_000_000.0 + target_width as f32,
                        line.baseline as f32 / 1_000_000.0 + size * 0.95,
                    ];
                    let draw_rect = torcular_layout::Rect::new(
                        (f64::from(target_box[0]) * 1_000_000.0).round() as i64,
                        (f64::from(target_box[1]) * 1_000_000.0).round() as i64,
                        (f64::from(target_box[2]) * 1_000_000.0).round() as i64,
                        (f64::from(target_box[3]) * 1_000_000.0).round() as i64,
                    );
                    selection
                        .entry(page.index)
                        .or_default()
                        .push(line_selection_box(&layout, line));
                    let region = qa::region_union(&page_regions, line.bbox);
                    qa_placements.push(qa::PlacementInput {
                        page: page.index,
                        source: source.clone(),
                        bbox: line.bbox,
                        draw: Some(draw_rect),
                        region,
                        allow: None,
                        line_level: true,
                    });
                    let overflow = if source_width > 0.0 {
                        ((target_width - source_width).max(0.0) / source_width) as f32
                    } else {
                        0.0
                    };
                    let mut placement = serde_json::json!({
                        "page": page.index,
                        "mode": "over_graphic",
                        "graphic_kind": graphic_kind,
                        "source": source,
                        "target": target.clone(),
                        "source_width": source_width as f32,
                        "target_width": target_width as f32,
                        "font_size": size,
                        "scale": if original_size > 0.0 { size / original_size } else { 1.0 },
                        "overflow": overflow,
                        "bbox": [
                            points(line.bbox.left),
                            points(line.bbox.bottom),
                            points(line.bbox.right),
                            points(line.bbox.top),
                        ],
                        "region": region_summary(&page_regions, &line.bbox),
                    });
                    add_segment_fields(&mut placement, matched_segment);
                    placements.push(placement);
                    let source_mcid = eligible_mcid(&layout, &[line]);
                    if source_mcid.is_none() && layout.line_mcid(line).is_some() {
                        untagged_fallback_lines += 1;
                    }
                    overlay.push(torcular_write::OverlayText {
                        page: page.index,
                        x: first.origin.x as f32 / 1_000_000.0,
                        y: line.baseline as f32 / 1_000_000.0,
                        size: size.max(5.0),
                        text: target,
                        shaped: shaped_measure,
                        punctuation_compression: measure.compress_punctuation,
                        mcid: source_mcid,
                        cover: None,
                    });
                }
                if supported.is_empty() {
                    continue;
                }
                let sources: Vec<String> = supported
                    .iter()
                    .map(|line| line_text(&layout, line))
                    .filter(|text| !text.is_empty())
                    .collect();
                if sources.is_empty() {
                    continue;
                }
                let block_source = sources.join(" ");
                let (target, matched_segment) = if map.is_v2() {
                    match map.match_unit(page.index, &block.bbox, &block_source, &used_segments) {
                        Some(index) => {
                            used_segments[index] = true;
                            let segment = map.segment(index).expect("matched segment");
                            (Some(segment.target.clone()), Some(segment))
                        }
                        None => {
                            // Reflow translates a whole block, but a map may
                            // select one line of a multi-line block.  Use the
                            // line targets, in line order, as the block's
                            // translation.
                            let mut parts = Vec::new();
                            let mut first = None;
                            for line in &block.lines {
                                let line_source = line_text(&layout, line);
                                if line_source.is_empty() {
                                    continue;
                                }
                                let Some(index) = map.match_unit(
                                    page.index,
                                    &line.bbox,
                                    &line_source,
                                    &used_segments,
                                ) else {
                                    continue;
                                };
                                used_segments[index] = true;
                                let segment = map.segment(index).expect("matched segment");
                                if first.is_none() {
                                    first = Some(segment);
                                }
                                parts.push(segment.target.clone());
                            }
                            if parts.is_empty() {
                                (None, None)
                            } else {
                                (Some(parts.join(" ")), first)
                            }
                        }
                    }
                } else {
                    let target = map
                        .flat_lookup(&block_source)
                        .map(str::to_string)
                        .or_else(|| {
                            let joined = sources
                                .iter()
                                .filter_map(|source| map.flat_lookup(source))
                                .collect::<Vec<_>>()
                                .join(" ");
                            (!joined.is_empty()).then_some(joined)
                        });
                    (target, None)
                };
                let Some(target) = target else {
                    continue;
                };
                // The placement and strip unit is the supported line subset:
                // unsupported lines may share the block box but must not be
                // removed.
                let mut qa_bbox = supported[0].bbox;
                for line in supported.iter().skip(1) {
                    qa_bbox = torcular_layout::Rect::new(
                        qa_bbox.left.min(line.bbox.left),
                        qa_bbox.bottom.min(line.bbox.bottom),
                        qa_bbox.right.max(line.bbox.right),
                        qa_bbox.top.max(line.bbox.top),
                    );
                }
                // Place from the source line geometry instead of a single
                // baseline ladder: a block's lines can be spread over the
                // whole page (sparse swatch sheets) or set on a curve, so a
                // ladder from the first baseline runs off the page.
                let lines_in: Vec<ReflowLineInput> = supported
                    .iter()
                    .filter_map(|line| {
                        let run = layout.line_runs(line).first()?;
                        let size = run.font_size as f64 / 1_000_000.0;
                        let bbox = [
                            line.bbox.left as f64 / 1_000_000.0,
                            line.bbox.bottom as f64 / 1_000_000.0,
                            line.bbox.right as f64 / 1_000_000.0,
                            line.bbox.top as f64 / 1_000_000.0,
                        ];
                        let (x, baseline) = reflow_anchor(
                            line.orientation == 0,
                            run.origin.x as f64 / 1_000_000.0,
                            line.baseline as f64 / 1_000_000.0,
                            bbox,
                            size,
                        );
                        Some(ReflowLineInput {
                            x,
                            baseline,
                            bbox,
                            size,
                        })
                    })
                    .collect();
                if lines_in.is_empty() {
                    continue;
                }
                let source_size = lines_in[0].size as f32;
                let base_size = matched_segment
                    .and_then(|segment| segment.style.size)
                    .map_or(source_size, |size| size as f32);
                if base_size <= 0.0 {
                    continue;
                }
                let block_box = [
                    qa_bbox.left as f64 / 1_000_000.0,
                    qa_bbox.bottom as f64 / 1_000_000.0,
                    qa_bbox.right as f64 / 1_000_000.0,
                    qa_bbox.top as f64 / 1_000_000.0,
                ];
                let crop = &page.page_box.crop;
                let page_box = [
                    crop.left as f64 / 1_000_000.0,
                    crop.bottom as f64 / 1_000_000.0,
                    crop.right as f64 / 1_000_000.0,
                    crop.top as f64 / 1_000_000.0,
                ];
                // Growth may use empty page area but never leave the page; the
                // preserved boxes below keep it off other text and graphics.
                let growth_limit = page_box;
                // Other blocks' lines and this block's unsupported lines are
                // preserved boxes growth must not enter.
                let mut obstacles: Vec<[f64; 4]> = Vec::new();
                for (index, other) in layout.blocks.iter().enumerate() {
                    for line in &other.lines {
                        if index == block_index
                            && supported.iter().any(|kept| std::ptr::eq(*kept, line))
                        {
                            continue;
                        }
                        obstacles.push([
                            line.bbox.left as f64 / 1_000_000.0,
                            line.bbox.bottom as f64 / 1_000_000.0,
                            line.bbox.right as f64 / 1_000_000.0,
                            line.bbox.top as f64 / 1_000_000.0,
                        ]);
                    }
                }
                // Non-background graphics are preserved too; a page-wide fill
                // is paper and does not obstruct growth.
                for region in &page_regions.regions {
                    if region.page_ratio >= 0.5 {
                        continue;
                    }
                    obstacles.push([
                        region.bbox.left as f64 / 1_000_000.0,
                        region.bbox.bottom as f64 / 1_000_000.0,
                        region.bbox.right as f64 / 1_000_000.0,
                        region.bbox.top as f64 / 1_000_000.0,
                    ]);
                }
                let plan = plan_reflow(
                    measure,
                    font_data.as_deref(),
                    &target,
                    base_size,
                    block_box,
                    page_box,
                    growth_limit,
                    &obstacles,
                    &lines_in,
                );
                let cover = if bilingual || surgical {
                    None
                } else {
                    Some([
                        qa_bbox.left as f32 / 1_000_000.0,
                        qa_bbox.bottom as f32 / 1_000_000.0,
                        qa_bbox.width() as f32 / 1_000_000.0,
                        qa_bbox.height() as f32 / 1_000_000.0,
                    ])
                };
                // The pre-fix ladder box, kept in the report so a reviewer
                // can see what the placement used to be.
                let legacy_draw = legacy_reflow_box(
                    measure,
                    font_data.as_deref(),
                    &target,
                    base_size,
                    block_box,
                    lines_in[0].x,
                    lines_in[0].baseline,
                );
                if let Some(reason) = plan.skipped.clone() {
                    reflow_skipped.push(serde_json::json!({
                        "page": page.index,
                        "source": block_source,
                        "reason": reason,
                        "bbox": [
                            points(qa_bbox.left),
                            points(qa_bbox.bottom),
                            points(qa_bbox.right),
                            points(qa_bbox.top),
                        ],
                        "legacy_draw_bbox": legacy_draw.map(|b| b.map(round3)),
                    }));
                    // Leave the source text untouched: a skipped block keeps
                    // its original lines instead of losing them to a strip
                    // that has no replacement.
                    continue;
                }
                let draw_box = plan.draw.map(|b| {
                    torcular_layout::Rect::new(
                        (b[0] * 1_000_000.0).round() as i64,
                        (b[1] * 1_000_000.0).round() as i64,
                        (b[2] * 1_000_000.0).round() as i64,
                        (b[3] * 1_000_000.0).round() as i64,
                    )
                });
                // One MCID may only appear once: a reflow that wrapped the
                // source into several output lines cannot re-use it for every
                // line, so the whole block falls back to unmarked text.
                let block_mcid = eligible_mcid(&layout, &supported);
                let emitted = plan
                    .lines
                    .iter()
                    .filter(|line| !line.text.is_empty())
                    .count();
                let mcid = block_mcid.filter(|_| emitted == 1);
                if block_mcid.is_some() && mcid.is_none() {
                    untagged_fallback_lines += emitted;
                }
                for (index, line) in plan.lines.iter().enumerate() {
                    if line.text.is_empty() {
                        continue;
                    }
                    overlay.push(torcular_write::OverlayText {
                        page: page.index,
                        x: line.x as f32,
                        y: line.baseline as f32,
                        size: plan.size,
                        text: line.text.clone(),
                        cover: if index == 0 { cover } else { None },
                        shaped: shaped_measure,
                        punctuation_compression: measure.compress_punctuation,
                        mcid,
                    });
                }
                // The translated unit is the block, but the strip unit is the
                // line: a block box may enclose lines of a neighbouring block
                // on a dense sheet, and those must not lose their text.
                let boxes = selection.entry(page.index).or_default();
                for line in &supported {
                    boxes.push(line_selection_box(&layout, line));
                }
                let region = qa::region_union(&page_regions, qa_bbox);
                let grown = !plan.growth.is_zero();
                let allow = grown.then(|| {
                    torcular_layout::Rect::new(
                        (plan.bounds[0] * 1_000_000.0).round() as i64,
                        (plan.bounds[1] * 1_000_000.0).round() as i64,
                        (plan.bounds[2] * 1_000_000.0).round() as i64,
                        (plan.bounds[3] * 1_000_000.0).round() as i64,
                    )
                });
                let mut directions = Vec::new();
                if plan.growth.right > 1e-9 {
                    directions.push("right");
                }
                if plan.growth.down > 1e-9 {
                    directions.push("down");
                }
                if plan.growth.left > 1e-9 {
                    directions.push("left");
                }
                if plan.growth.up > 1e-9 {
                    directions.push("up");
                }
                let growth = serde_json::json!({
                    "dx": round3(plan.growth.left + plan.growth.right),
                    "dy": round3(plan.growth.down + plan.growth.up),
                    "left": round3(plan.growth.left),
                    "right": round3(plan.growth.right),
                    "down": round3(plan.growth.down),
                    "up": round3(plan.growth.up),
                    "directions": directions,
                    "bbox": plan.bounds.map(round3),
                });
                qa_placements.push(qa::PlacementInput {
                    page: page.index,
                    source: block_source.clone(),
                    bbox: qa_bbox,
                    draw: draw_box,
                    region,
                    allow,
                    line_level: false,
                });
                let mut placement = serde_json::json!({
                    "page": page.index,
                    "source": block_source,
                    "target": target,
                    "mode": "reflow",
                    "lines": plan.lines.len(),
                    // The wrapped text, so a report reader can check line
                    // breaking (CJK 禁则) without re-extracting the PDF.
                    "wrapped": plan
                        .lines
                        .iter()
                        .map(|line| line.text.clone())
                        .collect::<Vec<_>>(),
                    "font_size": plan.size,
                    "scale": plan.size / source_size,
                    "bbox": [
                        points(qa_bbox.left),
                        points(qa_bbox.bottom),
                        points(qa_bbox.right),
                        points(qa_bbox.top),
                    ],
                    // What the old first-baseline ladder would have drawn and
                    // what we draw now; equal means the fix left it alone.
                    "legacy_draw_bbox": legacy_draw.map(|b| b.map(round3)),
                    "draw_bbox": plan.draw.map(|b| b.map(round3)),
                    "region": region_summary(&page_regions, &qa_bbox),
                    "growth": growth,
                    "allowed_bbox": grown.then(|| plan.bounds.map(round3)),
                });
                add_segment_fields(&mut placement, matched_segment);
                placements.push(placement);
            }
        } else {
            for block in &layout.blocks {
                for line in &block.lines {
                    let line_runs = layout.line_runs(line);
                    // Compact runs carry a glyph range instead of a String;
                    // reading run.text here returned empty and made the
                    // default (non-reflow) path find no translations.
                    let source = line_text(&layout, line);
                    if xfa_painted && xfa_dataset_sources.contains(source.trim()) {
                        continue;
                    }
                    let (target, matched_segment) = if map.is_v2() {
                        match map.match_unit(page.index, &line.bbox, &source, &used_segments) {
                            Some(index) => {
                                used_segments[index] = true;
                                let segment = map.segment(index).expect("matched segment");
                                (segment.target.as_str(), Some(segment))
                            }
                            None => continue,
                        }
                    } else {
                        match map.flat_lookup(&source) {
                            Some(target) => (target, None),
                            None => continue,
                        }
                    };
                    let Some(first) = line_runs.first() else {
                        continue;
                    };
                    let mut size = first.font_size as f32 / 1_000_000.0;
                    if let Some(style_size) = matched_segment.and_then(|segment| segment.style.size)
                    {
                        size = style_size as f32;
                    }
                    if size <= 0.0 {
                        continue;
                    }
                    let original_size = size;
                    let source_width = line.bbox.width() as f64 / 1_000_000.0;
                    let mut target_width = match &font_data {
                        Some(_) => 0.0,
                        None => {
                            torcular_write::measure_standard_text_width(target, f64::from(size))
                        }
                    };
                    if let Some(font_data) = &font_data {
                        if let Some(width) = measure.width(font_data, target, f64::from(size)) {
                            target_width = width;
                            if width > source_width && source_width > 0.0 {
                                size = (f64::from(size) * source_width / width) as f32;
                            }
                        }
                    }
                    let target_box = [
                        first.origin.x as f32 / 1_000_000.0,
                        line.baseline as f32 / 1_000_000.0 - size * 0.25,
                        first.origin.x as f32 / 1_000_000.0 + target_width as f32,
                        line.baseline as f32 / 1_000_000.0 + size * 0.95,
                    ];
                    let mut collisions = 0;
                    for other_block in &layout.blocks {
                        for other_line in &other_block.lines {
                            let other_box = [
                                other_line.bbox.left as f32 / 1_000_000.0,
                                other_line.bbox.bottom as f32 / 1_000_000.0,
                                other_line.bbox.right as f32 / 1_000_000.0,
                                other_line.bbox.top as f32 / 1_000_000.0,
                            ];
                            if other_box
                                == [
                                    line.bbox.left as f32 / 1_000_000.0,
                                    line.bbox.bottom as f32 / 1_000_000.0,
                                    line.bbox.right as f32 / 1_000_000.0,
                                    line.bbox.top as f32 / 1_000_000.0,
                                ]
                            {
                                continue;
                            }
                            if overlap_area(target_box, other_box) > 1.0 {
                                collisions += 1;
                            }
                        }
                    }
                    let overflow = if source_width > 0.0 {
                        ((target_width - source_width).max(0.0) / source_width) as f32
                    } else {
                        0.0
                    };
                    selection
                        .entry(page.index)
                        .or_default()
                        .push(line_selection_box(&layout, line));
                    let draw_box = target_box;
                    let draw_rect = torcular_layout::Rect::new(
                        (f64::from(draw_box[0]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[1]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[2]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[3]) * 1_000_000.0).round() as i64,
                    );
                    let region = qa::region_union(&page_regions, line.bbox);
                    let graphic_kind = line_over_graphic(&page_regions, &line.bbox)
                        .map(|(kind, _)| kind.as_str());
                    qa_placements.push(qa::PlacementInput {
                        page: page.index,
                        source: source.clone(),
                        bbox: line.bbox,
                        draw: Some(draw_rect),
                        region,
                        allow: None,
                        line_level: true,
                    });
                    let mode = if in_place {
                        "in-place"
                    } else if graphic_kind.is_some() {
                        "over_graphic"
                    } else {
                        "overlay"
                    };
                    let mut placement = serde_json::json!({
                        "page": page.index,
                        "mode": mode,
                        "source": source,
                        "target": target,
                        "source_width": source_width as f32,
                        "target_width": target_width as f32,
                        "font_size": size,
                        "scale": if original_size > 0.0 { size / original_size } else { 1.0 },
                        "overflow": overflow,
                        "collisions": collisions,
                        "bbox": [
                            points(line.bbox.left),
                            points(line.bbox.bottom),
                            points(line.bbox.right),
                            points(line.bbox.top),
                        ],
                        "region": region_summary(&page_regions, &line.bbox),
                    });
                    if let Some(kind) = graphic_kind {
                        placement["graphic_kind"] = serde_json::json!(kind);
                    }
                    add_segment_fields(&mut placement, matched_segment);
                    placements.push(placement);
                    if in_place {
                        replacements.push(torcular_write::TextReplacement {
                            page: page.index,
                            source: source.clone(),
                            target: target.to_string(),
                        });
                    } else {
                        let source_mcid = eligible_mcid(&layout, &[line]);
                        if source_mcid.is_none() && layout.line_mcid(line).is_some() {
                            untagged_fallback_lines += 1;
                        }
                        overlay.push(torcular_write::OverlayText {
                            page: page.index,
                            x: first.origin.x as f32 / 1_000_000.0,
                            y: line.baseline as f32 / 1_000_000.0,
                            size: size.max(5.0),
                            text: target.to_string(),
                            shaped: shaped_measure,
                            punctuation_compression: measure.compress_punctuation,
                            mcid: source_mcid,
                            cover: if surgical
                                || graphic_kind.is_some()
                                || args.iter().any(|arg| arg == "--bilingual")
                            {
                                None
                            } else {
                                Some([
                                    line.bbox.left as f32 / 1_000_000.0 - 0.5,
                                    line.bbox.bottom as f32 / 1_000_000.0 - 0.5,
                                    line.bbox.width() as f32 / 1_000_000.0 + 1.0,
                                    line.bbox.height() as f32 / 1_000_000.0 + 1.0,
                                ])
                            },
                        });
                    }
                }
            }
        }
    }

    // Annotation text is not part of the page layout, so it is matched after
    // the page pass: v2 segments a translated line already consumed are not
    // reused for an annotation with the same source.  Form widgets are
    // matched through their inherited /V; the writer applies /V and /AP.
    let mut annotation_edits: Vec<torcular_write::annotation::AnnotationTextEdit> = Vec::new();
    let mut widget_value_edits: Vec<torcular_write::annotation::WidgetValueEdit> = Vec::new();
    let mut annotations_translated: Vec<serde_json::Value> = Vec::new();
    let mut annotations_skipped: Vec<serde_json::Value> = Vec::new();
    let mut annotations_unmatched: Vec<serde_json::Value> = Vec::new();
    let mut widgets_translated: Vec<serde_json::Value> = Vec::new();
    let mut widgets_skipped: Vec<serde_json::Value> = Vec::new();
    let mut widgets_unmatched: Vec<serde_json::Value> = Vec::new();
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let widgets =
            torcular_write::annotation::page_widgets(&document, page.index, page.object_id);
        for annotation in
            torcular_write::annotation::page_annotations(&document, page.index, page.object_id)
        {
            // Inline entries are addressed by /Annots index; keep that in the
            // report id so a name does not hide which entry was edited.
            let id = match (annotation.name.clone(), annotation.object.inline_index()) {
                (Some(name), Some(index)) => format!("annots[{index}] {name}"),
                (Some(name), None) => name,
                (None, _) => annotation.object.label(),
            };
            if annotation.subtype == "Widget" {
                let Some(widget) = widgets
                    .iter()
                    .find(|widget| widget.widget == annotation.object)
                else {
                    continue;
                };
                let widget_id = match (widget.name.clone(), widget.widget.inline_index()) {
                    (Some(name), Some(index)) => format!("annots[{index}] {name}"),
                    (Some(name), None) => name,
                    (None, _) => id.clone(),
                };
                let skip = |reason: &str, detail: Option<String>| {
                    let mut value = serde_json::json!({
                        "page": page.index,
                        "subtype": "Widget",
                        "id": widget_id,
                        "reason": reason,
                    });
                    if let Some(detail) = detail {
                        value["detail"] = serde_json::json!(detail);
                    }
                    value
                };
                if widget.read_only {
                    widgets_skipped.push(skip("read_only", None));
                    continue;
                }
                if widget.hidden {
                    widgets_skipped.push(skip("hidden", None));
                    continue;
                }
                if !matches!(widget.field_type.as_deref(), Some("Tx")) {
                    match widget.field_type.as_deref() {
                        Some("Ch") => {
                            let selections = torcular_write::annotation::choice_selections(
                                &document,
                                widget.widget,
                            );
                            if selections.is_empty() {
                                widgets_skipped.push(skip("empty_value", None));
                                continue;
                            }
                            // Every /Opt row is a translation target, not only
                            // the selected ones: a list box paints unselected
                            // rows too, and a combo keeps the other choices in
                            // /Opt.  Match each row once by display, then by
                            // export, so /V can reuse the selected row's target.
                            let options = torcular_write::annotation::choice_options(
                                &document,
                                widget.widget,
                            );
                            let mut option_targets: Vec<Option<String>> = vec![None; options.len()];
                            let mut matched = false;
                            for (slot, option) in option_targets.iter_mut().zip(&options) {
                                if let Some(target) = match_choice_option(
                                    &map,
                                    page.index,
                                    widget.rect,
                                    option,
                                    &mut used_segments,
                                ) {
                                    *slot = Some(target.to_string());
                                    matched = true;
                                }
                            }
                            let translated: std::collections::HashMap<i64, &str> = options
                                .iter()
                                .zip(&option_targets)
                                .filter_map(|(option, target)| {
                                    target.as_deref().map(|target| (option.index, target))
                                })
                                .collect();
                            let mut targets = Vec::with_capacity(selections.len());
                            let mut displays = Vec::with_capacity(selections.len());
                            for selection in &selections {
                                displays.push(selection.display.clone());
                                match translated.get(&selection.index) {
                                    Some(target) => {
                                        targets.push(torcular_write::annotation::ChoiceValue {
                                            value: (*target).to_string(),
                                            display: Some((*target).to_string()),
                                        });
                                    }
                                    None => {
                                        targets.push(torcular_write::annotation::ChoiceValue {
                                            value: selection.export.clone(),
                                            display: None,
                                        });
                                    }
                                }
                            }
                            if !matched {
                                widgets_unmatched.push(serde_json::json!({
                                    "page": page.index,
                                    "subtype": "Widget",
                                    "kind": "choice",
                                    "id": widget_id,
                                    "source": displays.join(" / "),
                                    "reason": if map.is_v2() {
                                        "no matching segment (page + /Rect bbox + source)"
                                    } else {
                                        "no map entry"
                                    },
                                }));
                                continue;
                            }
                            let option_edits: Vec<torcular_write::annotation::ChoiceOption> =
                                options
                                    .iter()
                                    .zip(&option_targets)
                                    .filter_map(|(option, target)| {
                                        target.as_ref().map(|target| {
                                            torcular_write::annotation::ChoiceOption {
                                                index: option.index as usize,
                                                display: target.clone(),
                                            }
                                        })
                                    })
                                    .collect();
                            let options_translated = option_edits.len();
                            let edit = torcular_write::annotation::WidgetValueEdit {
                                page: page.index,
                                widget: widget.widget,
                                target: torcular_write::annotation::WidgetValueTarget::Choice {
                                    values: targets.clone(),
                                    options: option_edits,
                                },
                            };
                            if let Err(problem) = torcular_write::annotation::preflight_widget_value(
                                &mut document,
                                &edit,
                                &search,
                            ) {
                                let mut value = skip(problem.reason, problem.detail.clone());
                                if !problem.missing_glyphs.is_empty() {
                                    value["missing_glyphs"] = serde_json::json!(problem
                                        .missing_glyphs
                                        .iter()
                                        .collect::<String>());
                                }
                                widgets_skipped.push(value);
                                continue;
                            }
                            widget_value_edits.push(edit);
                            widgets_translated.push(serde_json::json!({
                                "page": page.index,
                                "subtype": "Widget",
                                "kind": "choice",
                                "id": widget_id,
                                "source": displays.join(" / "),
                                "target": targets
                                    .iter()
                                    .map(|value| value.value.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" / "),
                                "options": options_translated,
                                "appearance": "regenerated",
                            }));
                            continue;
                        }
                        Some("Btn") => {
                            // /Ff bit 17 is Pushbutton: never a value target.
                            if widget.flags & 65536 != 0 {
                                widgets_skipped.push(skip("push_button", None));
                                continue;
                            }
                            let source = match &widget.value {
                                torcular_write::annotation::FieldValueKind::Text(text) => {
                                    text.clone()
                                }
                                _ => widget.state.clone().unwrap_or_else(|| "Off".to_string()),
                            };
                            let Some(target) = match_annotation(
                                &map,
                                page.index,
                                widget.rect,
                                &source,
                                &mut used_segments,
                            ) else {
                                widgets_unmatched.push(serde_json::json!({
                                    "page": page.index,
                                    "subtype": "Widget",
                                    "kind": "button",
                                    "id": widget_id,
                                    "source": source,
                                    "reason": if map.is_v2() {
                                        "no matching segment (page + /Rect bbox + source)"
                                    } else {
                                        "no map entry"
                                    },
                                }));
                                continue;
                            };
                            let edit = torcular_write::annotation::WidgetValueEdit {
                                page: page.index,
                                widget: widget.widget,
                                target: torcular_write::annotation::WidgetValueTarget::ButtonState(
                                    target.to_string(),
                                ),
                            };
                            if let Err(problem) = torcular_write::annotation::preflight_widget_value(
                                &mut document,
                                &edit,
                                &search,
                            ) {
                                let mut value = skip(problem.reason, problem.detail.clone());
                                if !problem.missing_glyphs.is_empty() {
                                    value["missing_glyphs"] = serde_json::json!(problem
                                        .missing_glyphs
                                        .iter()
                                        .collect::<String>());
                                }
                                widgets_skipped.push(value);
                                continue;
                            }
                            widget_value_edits.push(edit);
                            widgets_translated.push(serde_json::json!({
                                "page": page.index,
                                "subtype": "Widget",
                                "kind": "button",
                                "id": widget_id,
                                "source": source,
                                "target": target,
                                "appearance": "state-only",
                            }));
                            continue;
                        }
                        _ => {}
                    }
                    widgets_skipped.push(skip("not_text_field", widget.field_type.clone()));
                    continue;
                }
                let source = match &widget.value {
                    torcular_write::annotation::FieldValueKind::Text(text) => text.clone(),
                    torcular_write::annotation::FieldValueKind::Empty
                    | torcular_write::annotation::FieldValueKind::Missing => {
                        widgets_skipped.push(skip("empty_value", None));
                        continue;
                    }
                    torcular_write::annotation::FieldValueKind::Other => {
                        widgets_skipped.push(skip("value_not_string", None));
                        continue;
                    }
                };
                let Some(target) =
                    match_annotation(&map, page.index, widget.rect, &source, &mut used_segments)
                else {
                    widgets_unmatched.push(serde_json::json!({
                        "page": page.index,
                        "subtype": "Widget",
                        "id": widget_id,
                        "source": source,
                        "reason": if map.is_v2() {
                            "no matching segment (page + /Rect bbox + source)"
                        } else {
                            "no map entry"
                        },
                    }));
                    continue;
                };
                if let Err(problem) = torcular_write::annotation::preflight_text_widget(
                    &mut document,
                    widget.widget,
                    target,
                    &search,
                    font_data.as_deref(),
                ) {
                    let mut value = skip(problem.reason, problem.detail.clone());
                    if !problem.missing_glyphs.is_empty() {
                        value["missing_glyphs"] =
                            serde_json::json!(problem.missing_glyphs.iter().collect::<String>());
                    }
                    widgets_skipped.push(value);
                    continue;
                }
                annotation_edits.push(torcular_write::annotation::AnnotationTextEdit {
                    page: page.index,
                    annotation: widget.widget,
                    text: target.to_string(),
                });
                widgets_translated.push(serde_json::json!({
                    "page": page.index,
                    "subtype": "Widget",
                    "id": widget_id,
                    "source": source,
                    "target": target,
                    "appearance": "regenerated",
                }));
                continue;
            }
            if !ANNOTATION_TEXT_SUBTYPES.contains(&annotation.subtype.as_str()) {
                continue;
            }
            let Some(contents) = annotation.contents.clone() else {
                continue;
            };
            let Some(target) = match_annotation(
                &map,
                page.index,
                annotation.rect,
                &contents,
                &mut used_segments,
            ) else {
                annotations_unmatched.push(serde_json::json!({
                    "page": page.index,
                    "subtype": annotation.subtype,
                    "id": id,
                    "source": contents,
                    "reason": if map.is_v2() {
                        "no matching segment (page + /Rect bbox + source)"
                    } else {
                        "no map entry"
                    },
                }));
                continue;
            };
            // A FreeText target the standard Helvetica cannot paint needs the
            // supplied face; without one the writer skips it, so report the
            // skip here rather than claiming a translation that cannot render.
            if annotation.subtype == "FreeText" {
                if let Some(problem) =
                    torcular_write::annotation::preflight_free_text(target, font_data.as_deref())
                {
                    let mut value = serde_json::json!({
                        "page": page.index,
                        "subtype": annotation.subtype,
                        "id": id,
                        "source": contents,
                        "target": target,
                        "reason": problem.reason,
                    });
                    if !problem.missing_glyphs.is_empty() {
                        value["missing_glyphs"] =
                            serde_json::json!(problem.missing_glyphs.iter().collect::<String>());
                    }
                    annotations_skipped.push(value);
                    continue;
                }
            }
            annotation_edits.push(torcular_write::annotation::AnnotationTextEdit {
                page: page.index,
                annotation: annotation.object,
                text: target.to_string(),
            });
            annotations_translated.push(serde_json::json!({
                "page": page.index,
                "subtype": annotation.subtype,
                "id": id,
                "source": contents,
                "target": target,
                "appearance": if annotation.subtype == "FreeText" {
                    "regenerated"
                } else {
                    "contents-only"
                },
            }));
        }
    }

    // A page whose only text is RTL/vertical is still a successful run: the
    // source is kept and reported under unsupported_layout, so an empty
    // overlay is not an error in that case.  An annotation-only document is
    // also a successful run.
    if !args.iter().any(|arg| arg == "--dry-run")
        && annotation_edits.is_empty()
        && widget_value_edits.is_empty()
        && annotations_skipped.is_empty()
        && xfa_dataset_edits.is_empty()
        && ((in_place && replacements.is_empty()) || (!in_place && overlay.is_empty()))
        && unsupported_layout.is_empty()
    {
        eprintln!("torcular translate: no non-empty translations found in the map");
        return ExitCode::from(1);
    }

    // The surgical stats come from the writer on a real run and from an
    // in-memory preview on --dry-run, so the report is identical either way.
    let dry_strip = if surgical && args.iter().any(|arg| arg == "--dry-run") {
        let mut preview = document.clone();
        strip_stats_json(&mut preview, &overlay, &selection, &search)
    } else {
        Vec::new()
    };

    if args.iter().any(|arg| arg == "--dry-run") {
        let mut value = if surgical {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "surgical": { "pages": dry_strip, "selection": selection_json(&selection) },
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
            })
        } else {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
            })
        };
        if reflow && !reflow_skipped.is_empty() {
            value["reflow_skipped"] = serde_json::json!(reflow_skipped);
        }
        add_map_report(&mut value, &map, &used_segments);
        if let Some(report) = &xfa_datasets_report {
            value["xfa_datasets"] = report.clone();
        }
        if let Some(report) = annotations_report(
            &annotations_translated,
            &annotations_skipped,
            &annotations_unmatched,
            &widgets_translated,
            &widgets_skipped,
            &widgets_unmatched,
        ) {
            value["annotations"] = report;
        }
        if reflow && !unsupported_layout.is_empty() {
            value["unsupported_layout"] = serde_json::json!(unsupported_layout);
        }
        if let Some(config) = &qa_config {
            value["qa"] = serde_json::json!({
                "dpi": config.dpi,
                "tolerance": config.tolerance,
                "iou_threshold": config.iou_threshold,
                "mask_pad_pt": config.mask_pad_pt,
                "strict": config.strict,
                "passed": false,
                "skipped": [],
                "reason": "dry-run: no output file to render",
            });
        }
        let report = match serde_json::to_string_pretty(&value) {
            Ok(report) => report,
            Err(err) => {
                eprintln!("torcular translate: report: {err}");
                return ExitCode::from(1);
            }
        };
        if let Some(path) = flag_value(args, "--report") {
            if let Err(err) = std::fs::write(path, &report) {
                eprintln!("torcular translate: {path}: {err}");
                return ExitCode::from(1);
            }
        }
        println!("{report}");
        if qa_config.as_ref().is_some_and(|config| config.strict) {
            eprintln!("torcular translate: --qa-strict cannot verify --dry-run (no output file)");
            return ExitCode::from(2);
        }
        return ExitCode::SUCCESS;
    }

    let mode = if incremental {
        torcular_engine::SaveMode::Incremental
    } else {
        torcular_engine::SaveMode::Full
    };
    let request = torcular_engine::TextApplyRequest {
        mode,
        dataset_edits: &xfa_dataset_edits,
        widget_edits: &widget_value_edits,
        replacements: &replacements,
        overlay: &overlay,
        selection: &selection,
        search: &search,
        font_data: font_data.as_deref(),
        annotation_edits: &annotation_edits,
        in_place,
        surgical,
    };
    let report = match engine_document.apply_text_pass(&request) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let written = report.bytes;
    let strip_report: Vec<serde_json::Value> = if surgical {
        report
            .strip_pages
            .iter()
            .map(|entry| strip_stats_value(entry.page, &entry.stats))
            .collect()
    } else {
        Vec::new()
    };    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular translate: {output}: {err}");
        return ExitCode::from(1);
    }
    let qa_outcome = match &qa_config {
        Some(config) => {
            let qa_source =
                match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
                    Ok(document) => document,
                    Err(err) => {
                        eprintln!("torcular translate: {input}: {err}");
                        return ExitCode::from(1);
                    }
                };
            let qa_output = match torcular_engine::Document::open(written.clone()) {
                Ok(document) => document,
                Err(err) => {
                    eprintln!("torcular translate: qa: {err}");
                    return ExitCode::from(1);
                }
            };
            match run_qa(
                &qa_source,
                &qa_output,
                &qa_placements,
                &qa_mask,
                config,
                &search,
                xfa_datasets,
            ) {
                Ok(mut outcome) => {
                    if qa_ink {
                        let mut pages: Vec<u32> =
                            qa_placements.iter().map(|placement| placement.page).collect();
                        pages.sort_unstable();
                        pages.dedup();
                        let source_pages: Vec<serde_json::Value> = pages
                            .iter()
                            .map(|page| {
                                ink_page_json(
                                    &qa_source,
                                    *page,
                                    config.dpi,
                                    &search,
                                    xfa_datasets,
                                )
                            })
                            .collect();
                        let output_pages: Vec<serde_json::Value> = pages
                            .iter()
                            .map(|page| {
                                ink_page_json(
                                    &qa_output,
                                    *page,
                                    config.dpi,
                                    &search,
                                    xfa_datasets,
                                )
                            })
                            .collect();
                        outcome.report["ink"] = serde_json::json!({
                            "dpi": config.dpi,
                            "window_pad_pt": INK_WINDOW_PAD_PT,
                            "tolerance_pt": INK_BBOX_TOLERANCE_PT,
                            "threshold": INK_THRESHOLD,
                            "coverage_threshold": INK_COVERAGE_THRESHOLD,
                            "source": source_pages,
                            "output": output_pages,
                        });
                    }
                    Some(outcome)
                }
                Err(err) => {
                    eprintln!("torcular translate: qa: {err}");
                    return ExitCode::from(1);
                }
            }
        }
        None => None,
    };
    if surgical {
        let sum = |field: &str| -> u64 {
            strip_report
                .iter()
                .map(|entry| entry[field].as_u64().unwrap_or(0))
                .sum()
        };
        eprintln!(
            "torcular translate: surgical strip: {} page(s), {} text object(s) / {} byte(s) removed, {} inline object(s) kept, {} clip-text object(s) kept, {} form(s) rewritten, {} unscanned stream(s)",
            strip_report.len(),
            sum("removed_text_objects"),
            sum("removed_bytes"),
            sum("kept_inline_text_objects"),
            sum("kept_clip_text_objects"),
            sum("cloned_forms"),
            sum("unscanned_streams"),
        );
    }
    if args.iter().any(|arg| arg == "--verify") {
        match verify_output(output, &placements) {
            Ok(()) => eprintln!("verified {output}: every translation is extractable"),
            Err(message) => {
                eprintln!("torcular translate: verify: {message}");
                return ExitCode::from(1);
            }
        }
    }
    let shrunken = placements
        .iter()
        .filter(|item| item["scale"].as_f64().unwrap_or(1.0) < 0.999)
        .count();
    let collisions: u64 = placements
        .iter()
        .map(|item| item["collisions"].as_u64().unwrap_or(0))
        .sum();
    let dataset_note = if xfa_dataset_edits.is_empty() {
        String::new()
    } else {
        format!(", {} XFA dataset field(s)", xfa_dataset_edits.len())
    };
    if in_place {
        println!(
            "wrote {output} ({} bytes, {} replaced text operators, in-place{}{dataset_note})",
            written.len(),
            replacements.len(),
            if incremental { ", incremental" } else { "" },
        );
    } else {
        println!(
            "wrote {output} ({} bytes, {} translated lines, {} shrunken, {} collisions{}{dataset_note})",
            written.len(),
            overlay.len(),
            shrunken,
            collisions,
            if incremental { ", incremental" } else { "" },
        );
    }
    if let Some(path) = flag_value(args, "--report") {
        let tagged_lines = overlay.iter().filter(|item| item.mcid.is_some()).count();
        let mut value = if surgical {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "surgical": { "pages": strip_report, "selection": selection_json(&selection) },
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
                "tagged_lines": tagged_lines,
                "untagged_fallback_lines": untagged_fallback_lines,
            })
        } else {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
                "tagged_lines": tagged_lines,
                "untagged_fallback_lines": untagged_fallback_lines,
            })
        };
        if reflow && !reflow_skipped.is_empty() {
            value["reflow_skipped"] = serde_json::json!(reflow_skipped);
        }
        add_map_report(&mut value, &map, &used_segments);
        if let Some(report) = &xfa_datasets_report {
            value["xfa_datasets"] = report.clone();
        }
        if let Some(report) = annotations_report(
            &annotations_translated,
            &annotations_skipped,
            &annotations_unmatched,
            &widgets_translated,
            &widgets_skipped,
            &widgets_unmatched,
        ) {
            value["annotations"] = report;
        }
        if reflow && !unsupported_layout.is_empty() {
            value["unsupported_layout"] = serde_json::json!(unsupported_layout);
        }
        if let Some(outcome) = &qa_outcome {
            value["qa"] = outcome.report.clone();
        }
        let report = match serde_json::to_string_pretty(&value) {
            Ok(report) => report,
            Err(err) => {
                eprintln!("torcular translate: report: {err}");
                return ExitCode::from(1);
            }
        };
        if let Err(err) = std::fs::write(path, report) {
            eprintln!("torcular translate: {path}: {err}");
            return ExitCode::from(1);
        }
    }
    if let Some(outcome) = &qa_outcome {
        eprintln!("{}", qa::summary_line(&outcome.pages, &outcome.verdict));
        if qa_config.as_ref().is_some_and(|config| config.strict) && !outcome.verdict.passed {
            for failure in &outcome.verdict.failures {
                eprintln!("torcular translate: qa: {failure}");
            }
            return ExitCode::from(qa::exit_code(outcome.verdict.passed, true));
        }
    }
    ExitCode::SUCCESS
}


pub(crate) fn strip_stats_value(
    page: u32,
    stats: &torcular_engine::ClonePageStats,
) -> serde_json::Value {
    serde_json::json!({
        "page": page,
        "removed_text_objects": stats.removed_text_objects,
        "removed_bytes": stats.removed_bytes,
        "kept_inline_text_objects": stats.kept_inline_text_objects,
        "cloned_forms": stats.cloned_forms,
        "kept_clip_text_objects": stats.kept_clip_text_objects,
        "shared_streams": stats.shared_streams,
        "unscanned_streams": stats.unscanned_streams,
        "selected_show_ops": stats.selected_show_ops,
        "kept_show_ops": stats.kept_show_ops,
        "unresolved_show_ops": stats.unresolved_show_ops,
        "kept_forms": stats.kept_forms,
        "shared_forms": stats.shared_forms,
    })
}


/// Strip stats for --dry-run: strips a copy of the document in memory so the
/// report matches what a real surgical run would do.
pub(crate) fn strip_stats_json(
    document: &mut torcular_syntax::Document,
    overlay: &[torcular_write::OverlayText],
    selection: &std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>>,
    search: &torcular_content::substitute::FontSearch,
) -> Vec<serde_json::Value> {
    let pages = document.get_pages();
    let numbers: std::collections::BTreeSet<u32> = overlay.iter().map(|item| item.page).collect();
    let mut out = Vec::new();
    for page in numbers {
        let Some(page_id) = pages.get(&page).copied() else {
            continue;
        };
        let stripped = match selection.get(&page) {
            Some(boxes) => torcular_engine::strip_text_spans_in_place(
                document, page_id, boxes, search,
            ),
            None => torcular_engine::strip_text_in_place(document, page_id),
        };
        if let Ok(stats) = stripped {
            out.push(strip_stats_value(page, &stats));
        }
    }
    out
}


/// MCID a translated line can safely inherit.
///
/// Re-mark only when one MCID covers all of the source text *and* every
/// source line carrying that MCID is being translated.  Re-marking part of an
/// MCID would leave the parent tree pointing at text still painted from the
/// source; reusing one MCID for two overlay lines would duplicate it
/// (ISO 32000-1 §14.8.4.4).  `eligible_source` holds references into
/// `layout.blocks`, so pointer identity tests membership exactly.
pub(crate) fn eligible_mcid(
    layout: &torcular_layout::LayoutPage,
    eligible_source: &[&torcular_layout::Line],
) -> Option<u32> {
    let mut candidate: Option<u32> = None;
    for line in eligible_source {
        let mcid = layout.line_mcid(line)?;
        match candidate {
            None => candidate = Some(mcid),
            Some(existing) if existing == mcid => {}
            _ => return None,
        }
    }
    let candidate = candidate?;
    let all_covered = layout
        .blocks
        .iter()
        .flat_map(|block| block.lines.iter())
        .filter(|line| layout.line_mcid(line) == Some(candidate))
        .all(|line| {
            eligible_source
                .iter()
                .any(|source| std::ptr::eq(*source, line))
        });
    all_covered.then_some(candidate)
}


pub(crate) fn line_text(layout: &torcular_layout::LayoutPage, line: &torcular_layout::Line) -> String {
    // Equivalent to concatenating run texts, splitting on Unicode
    // whitespace and joining with single spaces, but in one pass and one
    // allocation.  Compact runs resolve their glyph range lazily.
    let runs = layout.line_runs(line);
    let capacity: usize = runs
        .iter()
        .map(|run| {
            if run.compact {
                run.glyph_count()
            } else {
                run.text.len()
            }
        })
        .sum();
    let mut text = String::with_capacity(capacity.min(line.text.len().max(capacity)));
    let mut pending_space = false;
    for run in runs {
        layout.for_each_run_text(run, |piece| {
            for ch in piece.chars() {
                if ch.is_whitespace() {
                    pending_space = !text.is_empty();
                } else {
                    if pending_space {
                        text.push(' ');
                        pending_space = false;
                    }
                    text.push(ch);
                }
            }
        });
    }
    text
}


pub(crate) fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF
    )
}


/// Punctuation that may not start a line (CJK 禁则 / 行頭禁則): closing
/// brackets, sentence marks and the small kana iteration/prolonged marks.
pub(crate) const CJK_CLOSING: &[char] = &[
    '，', '。', '、', '；', '：', '！', '？', '）', '》', '】', '」', '』', '〕', '〉', '〗', '〙',
    '〛', '”', '’', '…', '‥', '·', '・', '～', 'ー', '々', '»',
];

/// Punctuation that may not end a line (行末禁則): opening brackets.
pub(crate) const CJK_OPENING: &[char] = &[
    '（', '《', '【', '「', '『', '〔', '〈', '〖', '〘', '〚', '«', '“', '‘',
];

/// Suffixes that may not be separated from a preceding number: 100%, 20C.
pub(crate) const NUMBER_SUFFIX: &[char] = &['%', '％', '‰', '℃', '°'];


pub(crate) fn is_cjk_closing(ch: char) -> bool {
    CJK_CLOSING.contains(&ch)
}


pub(crate) fn is_cjk_opening(ch: char) -> bool {
    CJK_OPENING.contains(&ch)
}


pub(crate) fn is_cjk_punctuation(ch: char) -> bool {
    is_cjk_closing(ch) || is_cjk_opening(ch)
}


/// Why a line cannot be reflowed horizontally: vertical writing, an RTL run
/// or a non-horizontal angle.  All three leave the source untouched.
pub(crate) fn unsupported_layout_reason(vertical: bool, rtl: bool, orientation: i32) -> Option<&'static str> {
    if vertical {
        Some("vertical")
    } else if rtl {
        Some("rtl")
    } else if orientation != 0 {
        Some("rotated")
    } else {
        None
    }
}


fn vertical_cjk_line_glyphs(
    layout: &torcular_layout::LayoutPage,
    line: &torcular_layout::Line,
) -> usize {
    let text = line_text(layout, line);
    let text = text.trim();
    if text.is_empty()
        || !text
            .chars()
            .all(|ch| is_cjk(ch) || is_cjk_punctuation(ch))
    {
        return 0;
    }
    let char_count = text.chars().count();
    if char_count == 1 {
        return usize::from(text.chars().all(is_cjk));
    }
    if line.orientation != 0 || char_count < 2 {
        return 0;
    }
    let mut count = 0usize;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for run in layout.line_runs(line) {
        for index in run.glyphs() {
            let Some(glyph) = layout.glyph(index) else {
                continue;
            };
            if glyph.glyph.is_blank() || glyph.glyph.is_invisible() {
                continue;
            }
            let x = glyph.origin.x as f64 / 1_000_000.0;
            let y = glyph.origin.y as f64 / 1_000_000.0;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            count += 1;
        }
    }
    if count >= 2 && max_x - min_x <= 2.0 && max_y - min_y > max_x - min_x {
        return count;
    }
    0
}

/// Flags lines that form a vertical CJK run: three or more CJK glyphs stacked
/// at the same x and stepping down the page, either as single-glyph lines or
/// as multi-glyph lines whose glyph origins share the column x.  Some PDFs set
/// vertical writing without a vertical font mode, so the layout sees ordinary
/// 0-degree lines; the geometry still makes the column obvious.
pub(crate) fn vertical_cjk_lines(
    layout: &torcular_layout::LayoutPage,
    block: &torcular_layout::Block,
) -> Vec<bool> {
    let mut flags = vec![false; block.lines.len()];
    let mut run_start = 0usize;
    let mut run_glyphs = 0usize;
    let mut run_lines = 0usize;
    let mut prev_x: Option<f64> = None;
    let flush = |flags: &mut Vec<bool>,
                 run_start: usize,
                 run_lines: usize,
                 run_glyphs: usize| {
        if run_glyphs >= 3 {
            for flag in &mut flags[run_start..run_start + run_lines] {
                *flag = true;
            }
        }
    };
    for (index, line) in block.lines.iter().enumerate() {
        let glyphs = vertical_cjk_line_glyphs(layout, line);
        let x = line.bbox.left as f64 / 1_000_000.0;
        if glyphs > 0 && prev_x.map_or(true, |prev| (prev - x).abs() <= 2.0) {
            if run_lines == 0 {
                run_start = index;
            }
            run_glyphs += glyphs;
            run_lines += 1;
            prev_x = Some(x);
            continue;
        }
        flush(&mut flags, run_start, run_lines, run_glyphs);
        if glyphs > 0 {
            run_start = index;
            run_glyphs = glyphs;
            run_lines = 1;
            prev_x = Some(x);
        } else {
            run_glyphs = 0;
            run_lines = 0;
            prev_x = None;
        }
    }
    flush(&mut flags, run_start, run_lines, run_glyphs);
    flags
}


pub(crate) fn is_number_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == ',')
        && value.chars().any(|ch| ch.is_ascii_digit())
}


pub(crate) fn is_unit_token(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "%" | "‰"
            | "℃"
            | "°"
            | "kg"
            | "mg"
            | "g"
            | "km"
            | "cm"
            | "mm"
            | "m"
            | "ml"
            | "l"
            | "ms"
            | "s"
            | "h"
            | "pt"
            | "px"
            | "em"
            | "db"
            | "kb"
            | "mb"
            | "gb"
    )
}


/// How the reflow layout measures translated text.
///
/// [`Measure::OFF`] sums per-character advances, which is what the writer
/// paints: Type0/Identity-H show operators carry no kerning or TJ adjustments.
/// [`Measure::ON`] shapes the run with rustybuzz first, previewing the widths a
/// shaped output would need (T-TYPE-1b2); a kerned run then measures narrower
/// than it paints, so it is opt-in per run rather than the default.
#[derive(Clone, Copy, Default)]
pub(crate) struct Measure {
    shaped: bool,
    compress_punctuation: bool,
}


impl Measure {
    const OFF: Measure = Measure {
        shaped: false,
        compress_punctuation: false,
    };
    const ON: Measure = Measure {
        shaped: true,
        compress_punctuation: false,
    };

    pub(crate) fn with_punctuation_compression(mut self, enabled: bool) -> Self {
        self.compress_punctuation = enabled;
        self
    }

    fn adjust(self, mut width: f64, text: &str, size: f64) -> f64 {
        if self.compress_punctuation {
            let count = text
                .chars()
                .filter(|ch| torcular_write::is_compressed_punctuation(*ch))
                .count();
            width -= count as f64 * size * 0.5;
        }
        width.max(0.0)
    }

    fn raw_width(self, font_data: &[u8], text: &str, size: f64) -> Option<f64> {
        if self.shaped {
            torcular_write::shaping::measure_text_width_shaped(font_data, text, size)
        } else {
            torcular_write::measure_text_width(font_data, text, size)
        }
    }

    /// Measures one run, preferring shaped advances only when asked.
    pub(crate) fn width(self, font_data: &[u8], text: &str, size: f64) -> Option<f64> {
        self.raw_width(font_data, text, size)
            .map(|width| self.adjust(width, text, size))
    }

    /// [`Measure::width`] with the standard Helvetica metrics as the last resort.
    pub(crate) fn width_or_standard(self, font_data: Option<&[u8]>, text: &str, size: f64) -> f64 {
        let width = font_data
            .and_then(|data| self.raw_width(data, text, size))
            .unwrap_or_else(|| torcular_write::measure_standard_text_width(text, size));
        self.adjust(width, text, size)
    }
}


pub(crate) fn wrap_text(
    measure: Measure,
    font_data: Option<&[u8]>,
    text: &str,
    size: f32,
    max_width: f64,
) -> Vec<String> {
    // Tokenise into atomic words, single CJK glyphs and single punctuation
    // marks.  A number followed by a unit is merged so a line break never
    // separates 100 from % or km.
    let mut tokens: Vec<String> = Vec::new();
    let mut word = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
        } else if is_cjk(ch) || is_cjk_punctuation(ch) {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            tokens.push(ch.to_string());
        } else if NUMBER_SUFFIX.contains(&ch)
            && word
                .chars()
                .last()
                .is_some_and(|last| last.is_ascii_digit())
        {
            word.push(ch);
        } else {
            word.push(ch);
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    let mut merged: Vec<(String, bool)> = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while index < tokens.len() {
        if index + 1 < tokens.len()
            && is_number_token(&tokens[index])
            && is_unit_token(&tokens[index + 1])
        {
            let mut joined = std::mem::take(&mut tokens[index]);
            joined.push_str(&tokens[index + 1]);
            merged.push((joined, true));
            index += 2;
        } else {
            merged.push((std::mem::take(&mut tokens[index]), false));
            index += 1;
        }
    }

    let width_of = |value: &str| measure.width_or_standard(font_data, value, f64::from(size));

    let mut lines = Vec::new();
    let mut current = String::new();
    for (token, atomic) in merged {
        // A word wider than the column (a long Latin run in a narrow box) is
        // broken per character instead of overflowing.  A number+unit token
        // stays whole and lets the box grow or the size shrink instead.
        let pieces: Vec<String> = if !atomic
            && max_width > 0.0
            && token.chars().count() > 1
            && width_of(&token) > max_width
        {
            token.chars().map(|ch| ch.to_string()).collect()
        } else {
            vec![token]
        };
        let split = pieces.len() > 1;
        for (piece_index, piece) in pieces.into_iter().enumerate() {
            let first_punct = piece.chars().next().is_some_and(is_cjk_punctuation);
            let last_punct = current.chars().last().is_some_and(is_cjk_punctuation);
            let separator = if current.is_empty()
                || piece.chars().next().is_some_and(is_cjk)
                || current.chars().last().is_some_and(is_cjk)
                || first_punct
                || last_punct
                || (split && piece_index > 0)
            {
                ""
            } else {
                " "
            };
            let candidate = format!("{current}{separator}{piece}");
            if current.is_empty() || width_of(&candidate) <= max_width + 1e-6 {
                current = candidate;
                continue;
            }
            // 禁则: a closing mark may not start a line.  Push the previous
            // glyph down with it when that glyph is CJK; otherwise hang the
            // mark rather than orphan it.
            if piece.chars().next().is_some_and(is_cjk_closing) {
                let last = current.chars().last();
                let mut head = current.clone();
                if last.is_some() {
                    head.pop();
                }
                if !head.is_empty()
                    && last.is_some_and(|last| is_cjk(last) || is_cjk_punctuation(last))
                {
                    lines.push(head);
                    current = format!("{}{piece}", last.unwrap());
                    continue;
                }
                current.push_str(&separator);
                current.push_str(&piece);
                continue;
            }
            // 禁则: an opening bracket may not end a line.  Move it to the
            // next line and start the new line with it.
            if current.chars().last().is_some_and(is_cjk_opening) {
                let mut head = current.clone();
                let mut moved = String::new();
                while let Some(last) = head.chars().last() {
                    if is_cjk_opening(last) {
                        moved.insert(0, last);
                        head.pop();
                    } else {
                        break;
                    }
                }
                if !head.is_empty() {
                    lines.push(head);
                    current = format!("{moved}{piece}");
                    continue;
                }
            }
            lines.push(std::mem::take(&mut current));
            current = piece;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}


/// The box the reflow overlay actually paints: the union of the wrapped
/// lines (max width, first baseline + ascent down to the last baseline -
/// descent).  QA compares this with the source block box.
pub(crate) fn reflow_draw_box(
    measure: Measure,
    font_data: Option<&[u8]>,
    lines: &[String],
    size: f32,
    line_height: f64,
    origin_x: f64,
    start_y: f64,
) -> Option<torcular_layout::Rect> {
    let width_of = |value: &str| measure.width_or_standard(font_data, value, f64::from(size));
    let mut width: f64 = 0.0;
    let mut last_index = None;
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        last_index = Some(index);
        width = width.max(width_of(line));
    }
    let last_index = last_index?;
    let top = start_y + f64::from(size) * 0.95;
    let bottom = start_y - last_index as f64 * line_height - f64::from(size) * 0.25;
    Some(torcular_layout::Rect::new(
        (origin_x * 1_000_000.0).round() as i64,
        (bottom * 1_000_000.0).round() as i64,
        ((origin_x + width) * 1_000_000.0).round() as i64,
        (top * 1_000_000.0).round() as i64,
    ))
}


/// The anchor a source line contributes to the reflow layout: its own
/// origin and baseline when it is horizontal.  Rotated glyphs store the
/// projection of the origin on the writing axis in `baseline`, which is an x
/// for vertical text and meaningless as a y, so those anchor on the line box
/// centre instead of producing a bogus baseline.
pub(crate) fn reflow_anchor(
    horizontal: bool,
    origin_x: f64,
    baseline: f64,
    bbox: [f64; 4],
    size: f64,
) -> (f64, f64) {
    if horizontal {
        (origin_x, baseline)
    } else {
        (bbox[0], bbox[1] + (bbox[3] - bbox[1]) * 0.5 - size * 0.35)
    }
}


/// The smallest size a reflow block is allowed to shrink to before it is
/// reported as skipped.
pub(crate) const REFLOW_MIN_SIZE: f32 = 5.0;


/// One source line's reflow anchor.
pub(crate) struct ReflowLineInput {
    /// Left edge for horizontal text; the line box left otherwise.
    x: f64,
    /// The y baseline of a horizontal line, or the box centre for rotated
    /// text (whose `baseline` field is an axis projection, not a y).
    baseline: f64,
    /// Tight source line box in points: left, bottom, right, top.
    bbox: [f64; 4],
    size: f64,
}


impl ReflowLineInput {
    /// The area this line may occupy: its tight box, inflated to the em band
    /// when the box is degenerate.  Mirrors `selection_box`, so the QA mask
    /// and the placement agree on what is allowed.
    pub(crate) fn allowed(&self) -> [f64; 4] {
        let mut b = self.bbox;
        if b[3] - b[1] < 1.0 && self.size > 0.0 {
            b[1] = b[1].min(self.baseline - self.size * 0.25);
            b[3] = b[3].max(self.baseline + self.size * 0.95);
        }
        b
    }
}


/// One drawn line: the baseline it sits on and where it starts.
pub(crate) struct ReflowLine {
    x: f64,
    baseline: f64,
    text: String,
}


/// The complete placement for one reflow block.
pub(crate) struct ReflowPlan {
    size: f32,
    lines: Vec<ReflowLine>,
    /// Union of the drawn line em boxes: left, bottom, right, top.
    draw: Option<[f64; 4]>,
    /// Set when the block cannot be placed without leaving its box.
    skipped: Option<String>,
    /// How far the em box was grown before any shrink was attempted.
    growth: ReflowGrowth,
    /// The grown box the placement may use: left, bottom, right, top.
    bounds: [f64; 4],
}


/// Per-direction growth of a reflow block em box, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ReflowGrowth {
    pub left: f64,
    pub right: f64,
    pub down: f64,
    pub up: f64,
}


impl ReflowGrowth {
    pub(crate) fn is_zero(&self) -> bool {
        self.left <= 1e-9 && self.right <= 1e-9 && self.down <= 1e-9 && self.up <= 1e-9
    }
}


/// A box may grow by at most 20 percent per side before the size is shrunk.
pub(crate) const REFLOW_GROWTH_CAP: f64 = 1.2;


#[derive(Clone, Copy, PartialEq)]
pub(crate) enum GrowDir {
    Right,
    Down,
    Left,
}


pub(crate) fn rects_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] - 1e-6 && b[0] < a[2] - 1e-6 && a[1] < b[3] - 1e-6 && b[1] < a[3] - 1e-6
}


/// Grows the box one step in the given direction, never past the limit, the
/// growth cap or a preserved box.  Returns false when nothing could grow.
pub(crate) fn grow_once(
    bounds: &mut [f64; 4],
    dir: GrowDir,
    limit: [f64; 4],
    max_width: f64,
    max_height: f64,
    obstacles: &[[f64; 4]],
    step: f64,
) -> bool {
    let mut next = *bounds;
    match dir {
        GrowDir::Right => next[2] = (next[2] + step).min(limit[2]),
        GrowDir::Down => next[1] = (next[1] - step).max(limit[1]),
        GrowDir::Left => next[0] = (next[0] - step).max(limit[0]),
    }
    if next[2] - next[0] > max_width {
        match dir {
            GrowDir::Right => next[2] = next[0] + max_width,
            GrowDir::Left => next[0] = next[2] - max_width,
            GrowDir::Down => {}
        }
    }
    if next[3] - next[1] > max_height {
        next[1] = next[3] - max_height;
    }
    if next == *bounds {
        return false;
    }
    if obstacles
        .iter()
        .any(|obstacle| rects_overlap(next, *obstacle))
    {
        return false;
    }
    *bounds = next;
    true
}


/// Lays the translated text out on the source line geometry.
///
/// Every wrapped line is anchored on its own source line (origin and
/// baseline) instead of stepping down from the first baseline; a block on a
/// sparse sheet or a curve has lines all over the page and a single ladder
/// runs off it.  Lines past the last source line continue at the same line
/// pitch.  Each drawn em box is clamped into the block box (and the page), so
/// a placement can never land at negative y or outside its selection.
pub(crate) fn plan_reflow(
    measure: Measure,
    font_data: Option<&[u8]>,
    target: &str,
    size_hint: f32,
    block: [f64; 4],
    page: [f64; 4],
    growth_limit: [f64; 4],
    obstacles: &[[f64; 4]],
    sources: &[ReflowLineInput],
) -> ReflowPlan {
    let width_of =
        |value: &str, size: f32| measure.width_or_standard(font_data, value, f64::from(size));
    // What a line may cover: the block box plus any degenerate source line
    // box it does not already contain, clipped to the page.
    let mut bounds = block;
    for source in sources {
        let allowed = source.allowed();
        bounds[0] = bounds[0].min(allowed[0]);
        bounds[1] = bounds[1].min(allowed[1]);
        bounds[2] = bounds[2].max(allowed[2]);
        bounds[3] = bounds[3].max(allowed[3]);
    }
    bounds[0] = bounds[0].max(page[0]);
    bounds[1] = bounds[1].max(page[1]);
    bounds[2] = bounds[2].min(page[2]);
    bounds[3] = bounds[3].min(page[3]);
    let available = |b: [f64; 4]| ((b[2] - b[0]).max(0.0), (b[3] - b[1]).max(0.0));
    let fit = |b: [f64; 4], size: f32| -> Option<Vec<String>> {
        let (width, height) = available(b);
        let wrapped = wrap_text(measure, font_data, target, size, width);
        if wrapped.is_empty() {
            return None;
        }
        let widest = wrapped
            .iter()
            .map(|line| width_of(line, size))
            .fold(0.0_f64, f64::max);
        let tall = wrapped.len() as f64 * f64::from(size) * 1.2;
        (widest <= width + 1e-6 && tall <= height + 1e-6).then_some(wrapped)
    };

    let mut size = size_hint.max(REFLOW_MIN_SIZE);
    // Grow the em box before shrinking: right, then down, then left, each
    // capped at 1.2x and bounded by the region/page and preserved boxes.
    let original = bounds;
    let base_width = (original[2] - original[0]).max(0.0);
    let base_height = (original[3] - original[1]).max(0.0);
    let max_width = if base_width > 1e-6 {
        base_width * REFLOW_GROWTH_CAP
    } else {
        (growth_limit[2] - growth_limit[0]).max(0.0)
    };
    let max_height = if base_height > 1e-6 {
        base_height * REFLOW_GROWTH_CAP
    } else {
        (growth_limit[3] - growth_limit[1]).max(0.0)
    };
    let mut lines = fit(bounds, size);
    if lines.is_none() {
        let step = (f64::from(size) * 0.5).max(1.0);
        for dir in [GrowDir::Right, GrowDir::Down, GrowDir::Left] {
            loop {
                let before = bounds;
                let grew = grow_once(
                    &mut bounds,
                    dir,
                    growth_limit,
                    max_width,
                    max_height,
                    obstacles,
                    step,
                );
                if !grew || fit(bounds, size).is_some() {
                    break;
                }
                if bounds == before {
                    break;
                }
            }
            if fit(bounds, size).is_some() {
                break;
            }
        }
        lines = fit(bounds, size);
    }
    let growth = ReflowGrowth {
        left: (original[0] - bounds[0]).max(0.0),
        right: (bounds[2] - original[2]).max(0.0),
        down: (original[1] - bounds[1]).max(0.0),
        up: (bounds[3] - original[3]).max(0.0),
    };

    let lines = match lines {
        Some(lines) => lines,
        None => {
            // Shrink until the widest line and the stack both fit the grown box.
            loop {
                let (available_width, available_height) = available(bounds);
                let wrapped = wrap_text(measure, font_data, target, size, available_width);
                if wrapped.is_empty() {
                    return ReflowPlan {
                        size,
                        lines: Vec::new(),
                        draw: None,
                        skipped: Some("no text to place".to_string()),
                        growth,
                        bounds,
                    };
                }
                let widest = wrapped
                    .iter()
                    .map(|line| width_of(line, size))
                    .fold(0.0_f64, f64::max);
                let tall = wrapped.len() as f64 * f64::from(size) * 1.2;
                if widest <= available_width + 1e-6 && tall <= available_height + 1e-6 {
                    break wrapped;
                }
                if size <= REFLOW_MIN_SIZE {
                    return ReflowPlan {
                        size,
                        lines: Vec::new(),
                        draw: None,
                        skipped: Some(format!(
                            "does not fit {:.1}x{:.1}pt at {:.1}pt",
                            available_width, available_height, REFLOW_MIN_SIZE
                        )),
                        growth,
                        bounds,
                    };
                }
                size = (size * 0.9).max(REFLOW_MIN_SIZE);
            }
        }
    };

    let em_up = f64::from(size) * 0.95;
    let em_down = f64::from(size) * 0.25;
    let line_height = f64::from(size) * 1.2;
    // Lines past the last source line continue below it at the same pitch.
    let last = sources.last();
    let flow_x = last.map_or(bounds[0], |line| line.x);
    let flow_y = last.map_or(bounds[3] - em_up, |line| line.baseline);
    let min_y = bounds[1] + em_down;
    let max_y = (bounds[3] - em_up).max(min_y);

    let mut placed = Vec::with_capacity(lines.len());
    let mut draw: Option<[f64; 4]> = None;
    for (index, text) in lines.iter().enumerate() {
        if text.is_empty() {
            continue;
        }
        let (mut x, mut y) = match sources.get(index) {
            Some(source) => (source.x, source.baseline),
            None => {
                let extra = index.saturating_sub(sources.len());
                (flow_x, flow_y - (extra + 1) as f64 * line_height)
            }
        };
        let width = width_of(text, size);
        let max_x = (bounds[2] - width).max(bounds[0]);
        x = x.clamp(bounds[0], max_x);
        y = y.clamp(min_y, max_y);
        let em = [x, y - em_down, x + width, y + em_up];
        draw = Some(match draw {
            Some(current) => [
                current[0].min(em[0]),
                current[1].min(em[1]),
                current[2].max(em[2]),
                current[3].max(em[3]),
            ],
            None => em,
        });
        placed.push(ReflowLine {
            x,
            baseline: y,
            text: text.clone(),
        });
    }
    ReflowPlan {
        size,
        lines: placed,
        draw,
        skipped: None,
        growth,
        bounds,
    }
}


/// The box the pre-fix first-baseline ladder would have painted, kept for the
/// report so the old and new placement can be compared.
pub(crate) fn legacy_reflow_box(
    measure: Measure,
    font_data: Option<&[u8]>,
    target: &str,
    size_hint: f32,
    block: [f64; 4],
    origin_x: f64,
    start_y: f64,
) -> Option<[f64; 4]> {
    let width = (block[2] - block[0]).max(0.0);
    let height = (block[3] - block[1]).max(0.0);
    let mut size = size_hint;
    let mut lines = wrap_text(measure, font_data, target, size, width);
    let mut line_height = f64::from(size) * 1.2;
    while !lines.is_empty() && lines.len() as f64 * line_height > height && size > REFLOW_MIN_SIZE {
        size *= 0.9;
        line_height = f64::from(size) * 1.2;
        lines = wrap_text(measure, font_data, target, size, width);
    }
    reflow_draw_box(
        measure,
        font_data,
        &lines,
        size,
        line_height,
        origin_x,
        start_y,
    )
    .map(|rect| {
        [
            rect.left as f64 / 1_000_000.0,
            rect.bottom as f64 / 1_000_000.0,
            rect.right as f64 / 1_000_000.0,
            rect.top as f64 / 1_000_000.0,
        ]
    })
}


pub(crate) fn overlap_area(a: [f32; 4], b: [f32; 4]) -> f32 {
    let width = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let height = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    width * height
}


/// Whether a layout line sits on a non-background graphic (a caption on an
/// image, a label inside a pattern).  `PageRegions` pairs each item line's
/// bbox with its graphic overlaps; the layout line is matched by bbox
/// coverage, then the strongest non-background overlap >= 0.5 wins.  Such
/// lines are reported and placed separately by the reflow path instead of
/// participating in ordinary paragraph re-flow.
pub(crate) fn line_over_graphic(
    regions: &torcular_content::PageRegions,
    bbox: &torcular_layout::Rect,
) -> Option<(torcular_content::RegionKind, f64)> {
    let line_area = (bbox.width().max(1) as f64) * (bbox.height().max(1) as f64);
    let mut best: Option<(f64, &torcular_content::RegionTextLine)> = None;
    for line in &regions.text_lines {
        let inter_w = line.bbox.right.min(bbox.right) - line.bbox.left.max(bbox.left);
        let inter_h = line.bbox.top.min(bbox.top) - line.bbox.bottom.max(bbox.bottom);
        if inter_w <= 0 || inter_h <= 0 {
            continue;
        }
        let ratio = (inter_w as f64 * inter_h as f64) / line_area.max(1.0);
        if ratio > 0.5 && best.is_none_or(|(best_ratio, _)| ratio > best_ratio) {
            best = Some((ratio, line));
        }
    }
    best.and_then(|(_, line)| line.over_graphic().map(|overlap| (overlap.kind, overlap.ratio)))
}


/// Bounded translation-QA ink coverage diagnostic: for each layout item box,
/// crop a small window around the item box, find the raster ink bbox in that
/// window and measure how much of the ink bbox falls inside the item box
/// (plus a tolerance).  The page is rendered from a text-only display list so
/// images/vector artwork do not contaminate the ink signal.
pub(crate) const INK_WINDOW_PAD_PT: f64 = 2.0;
pub(crate) const INK_BBOX_TOLERANCE_PT: f64 = 1.0;
pub(crate) const INK_THRESHOLD: u32 = 8;
pub(crate) const INK_COVERAGE_THRESHOLD: f64 = 0.9;

fn pixel_span_for_ink(rect: torcular_layout::Rect, viewport: &torcular_render::Viewport) -> (i64, i64, i64, i64) {
    if viewport.width <= 0.0 || viewport.height <= 0.0 {
        return (0, 0, 0, 0);
    }
    if viewport.rotate == 0 {
        let sx = viewport.pixel_width() as f64 / f64::from(viewport.width);
        let sy = viewport.pixel_height() as f64 / f64::from(viewport.height);
        let x_of = |x: i64| (x as f64 / 1_000_000.0 - f64::from(viewport.x)) * sx;
        let y_of = |y: i64| {
            (f64::from(viewport.y) + f64::from(viewport.height) - y as f64 / 1_000_000.0) * sy
        };
        return (
            x_of(rect.left).floor() as i64,
            y_of(rect.top).floor() as i64,
            x_of(rect.right).ceil() as i64,
            y_of(rect.bottom).ceil() as i64,
        );
    }
    let transform = viewport.transform();
    let map = |x: i64, y: i64| {
        let x = x as f64 / 1_000_000.0;
        let y = y as f64 / 1_000_000.0;
        (
            f64::from(transform.sx) * x + f64::from(transform.kx) * y + f64::from(transform.tx),
            f64::from(transform.ky) * x + f64::from(transform.sy) * y + f64::from(transform.ty),
        )
    };
    let (ax, ay) = map(rect.left, rect.bottom);
    let (bx, by) = map(rect.right, rect.top);
    (
        ax.min(bx).floor() as i64,
        ay.min(by).floor() as i64,
        ax.max(bx).ceil() as i64,
        ay.max(by).ceil() as i64,
    )
}

fn pixel_ink_distance(pixel: &[u8]) -> u32 {
    let alpha = u32::from(pixel[3]);
    if alpha == 0 {
        return 0;
    }
    let mut distance = 0u32;
    for channel in &pixel[..3] {
        let diff = (255 - u32::from(*channel)) * alpha / 255;
        distance = distance.max(diff);
    }
    distance
}

#[derive(Clone, Debug, Default)]
pub(crate) struct InkCoverageItem {
    pub bbox: torcular_layout::Rect,
    /// Raster ink bbox in pixel coordinates `[left, top, right, bottom]`
    /// (half-open), when ink was found in the bounded search window.
    pub ink_bbox: Option<[i64; 4]>,
    pub coverage: f64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct InkCoverageSummary {
    pub items: Vec<InkCoverageItem>,
    pub missing: usize,
    pub min_coverage: Option<f64>,
    pub mean_coverage: Option<f64>,
    pub passed: bool,
}

/// Bounded raster-ink bbox vs item-box coverage check.  Each item is scanned
/// only inside its box dilated by `window_pad_pt`; the resulting ink bbox
/// must sit inside the item box dilated by `tolerance_pt` (coverage of the
/// ink bbox area).  `threshold` is the minimum non-paper distance, so faint
/// antialiasing fringes are ignored.
pub(crate) fn analyze_ink_coverage(
    image: &qa::Image,
    item_boxes: &[torcular_layout::Rect],
    viewport: &torcular_render::Viewport,
    window_pad_pt: f64,
    tolerance_pt: f64,
    threshold: u32,
) -> InkCoverageSummary {
    let expected = image.width as usize * image.height as usize * 4;
    let mut summary = InkCoverageSummary::default();
    if image.rgba.len() != expected {
        summary.passed = false;
        return summary;
    }
    let px_per_pt = if viewport.rotate == 0 && viewport.width > 0.0 {
        viewport.pixel_width() as f64 / f64::from(viewport.width)
    } else {
        f64::from(viewport.scale)
    };
    let tolerance_px = (tolerance_pt.max(0.0) * px_per_pt).ceil() as i64;
    let mut coverages = Vec::with_capacity(item_boxes.len());
    for bbox in item_boxes {
        let window = pixel_span_for_ink(
            qa::dilate_rect(*bbox, window_pad_pt.max(0.0)),
            viewport,
        );
        let x0 = window.0.clamp(0, i64::from(image.width));
        let y0 = window.1.clamp(0, i64::from(image.height));
        let x1 = window.2.clamp(0, i64::from(image.width));
        let y1 = window.3.clamp(0, i64::from(image.height));
        let mut ink: Option<(i64, i64, i64, i64)> = None;
        if x1 > x0 && y1 > y0 {
            for y in y0..y1 {
                for x in x0..x1 {
                    let offset = ((y as u32 * image.width + x as u32) * 4) as usize;
                    if pixel_ink_distance(&image.rgba[offset..offset + 4]) > threshold {
                        ink = Some(match ink {
                            Some((l, t, r, b)) => {
                                (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1))
                            }
                            None => (x, y, x + 1, y + 1),
                        });
                    }
                }
            }
        }
        let Some((il, it, ir, ib)) = ink else {
            summary.missing += 1;
            coverages.push(0.0);
            summary.items.push(InkCoverageItem {
                bbox: *bbox,
                ink_bbox: None,
                coverage: 0.0,
            });
            continue;
        };
        let item = pixel_span_for_ink(*bbox, viewport);
        let allowed = (
            item.0 - tolerance_px,
            item.1 - tolerance_px,
            item.2 + tolerance_px,
            item.3 + tolerance_px,
        );
        let ink_area = ((ir - il).max(1) * (ib - it).max(1)) as f64;
        let overlap_w = ir.min(allowed.2) - il.max(allowed.0);
        let overlap_h = ib.min(allowed.3) - it.max(allowed.1);
        let overlap = (overlap_w.max(0) * overlap_h.max(0)) as f64;
        let coverage = (overlap / ink_area).clamp(0.0, 1.0);
        coverages.push(coverage);
        summary.items.push(InkCoverageItem {
            bbox: *bbox,
            ink_bbox: Some([il, it, ir, ib]),
            coverage,
        });
    }
    let min = coverages.iter().copied().reduce(f64::min);
    let mean = (!coverages.is_empty())
        .then(|| coverages.iter().sum::<f64>() / coverages.len() as f64);
    summary.min_coverage = min;
    summary.mean_coverage = mean;
    summary.passed = summary.missing == 0
        && min.is_none_or(|value| value >= INK_COVERAGE_THRESHOLD);
    summary
}

/// Retains only text drawing operations (glyphs) from a display list,
/// preserving wrapper groups/clips so the text renders in page space.
pub(crate) fn text_only_ops(
    ops: &[torcular_display::DrawOp],
) -> Vec<torcular_display::DrawOp> {
    use torcular_display::DrawOp;
    let mut out = Vec::new();
    for op in ops {
        match op {
            DrawOp::Glyph { .. } | DrawOp::GlyphRun { .. } | DrawOp::GlyphPath { .. } => {
                out.push(op.clone());
            }
            DrawOp::Group { ops: inner, .. } => {
                let filtered = text_only_ops(inner);
                if !filtered.is_empty() {
                    let mut cloned = op.clone();
                    if let DrawOp::Group { ops, .. } = &mut cloned {
                        *ops = filtered;
                    }
                    out.push(cloned);
                }
            }
            DrawOp::CmykGroup { cmy, k, .. } => {
                let cmy_filtered = text_only_ops(cmy);
                let k_filtered = text_only_ops(k);
                if !cmy_filtered.is_empty() || !k_filtered.is_empty() {
                    let mut cloned = op.clone();
                    if let DrawOp::CmykGroup { cmy, k, .. } = &mut cloned {
                        *cmy = cmy_filtered;
                        *k = k_filtered;
                    }
                    out.push(cloned);
                }
            }
            DrawOp::SoftMask { ops: inner, .. } => {
                let filtered = text_only_ops(inner);
                if !filtered.is_empty() {
                    let mut cloned = op.clone();
                    if let DrawOp::SoftMask { ops, .. } = &mut cloned {
                        *ops = filtered;
                    }
                    out.push(cloned);
                }
            }
            DrawOp::StencilMask { ops: inner, .. } => {
                let filtered = text_only_ops(inner);
                if !filtered.is_empty() {
                    let mut cloned = op.clone();
                    if let DrawOp::StencilMask { ops, .. } = &mut cloned {
                        *ops = filtered;
                    }
                    out.push(cloned);
                }
            }
            DrawOp::Clip { ops: inner, .. } => {
                let filtered = text_only_ops(inner);
                if !filtered.is_empty() {
                    let mut cloned = op.clone();
                    if let DrawOp::Clip { ops, .. } = &mut cloned {
                        *ops = filtered;
                    }
                    out.push(cloned);
                }
            }
            _ => {}
        }
    }
    out
}

fn ink_summary_json(page: u32, summary: &InkCoverageSummary) -> serde_json::Value {
    let round3 = |value: f64| (value * 1000.0).round() / 1000.0;
    serde_json::json!({
        "page": page,
        "items": summary.items.len(),
        "missing": summary.missing,
        "min_coverage": summary.min_coverage.map(round3),
        "mean_coverage": summary.mean_coverage.map(round3),
        "threshold": INK_COVERAGE_THRESHOLD,
        "passed": summary.passed,
        "placements": summary.items.iter().map(|item| serde_json::json!({
            "bbox": [
                points(item.bbox.left),
                points(item.bbox.bottom),
                points(item.bbox.right),
                points(item.bbox.top),
            ],
            "ink_bbox_px": item.ink_bbox,
            "coverage": round3(item.coverage),
        })).collect::<Vec<_>>(),
    })
}

/// Renders a page's text operations only and returns the image, the layout
/// item boxes that should contain that ink, and the viewport used.
fn render_text_only_page(
    document: &torcular_engine::Document,
    page_number: u32,
    dpi: f32,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> Result<(qa::Image, Vec<torcular_layout::Rect>, torcular_render::Viewport), String> {
    let page_info = document
        .page_info(page_number)
        .map_err(|err| err.to_string())?;
    let options = torcular_engine::DisplayOptions {
        fonts: search,
        paint_glyphs: false,
        annotations: torcular_content::AnnotationVisibility::Screen,
        include_page_area_furniture: false,
        wrap_fixed: false,
        bind_datasets,
        paint_annotations: false,
    };
    let report = document
        .page_display_list(page_number, &options)
        .map_err(|err| err.to_string())?;
    let layout = &report.layout;
    let items = layout.text_items();
    let mut boxes = Vec::new();
    for item in &items {
        let start = item.glyph_start as usize;
        let end = (start + item.glyph_len as usize).min(layout.bboxes.len());
        let Some(rects) = layout.bboxes.get(start..end) else {
            continue;
        };
        let mut union: Option<torcular_layout::Rect> = None;
        for rect in rects {
            union = Some(match union {
                Some(current) => current.union(*rect),
                None => *rect,
            });
        }
        if let Some(bbox) = union.filter(|bbox| !bbox.is_empty()) {
            boxes.push(bbox);
        }
    }
    let filtered = torcular_display::DisplayList {
        ops: text_only_ops(&report.display_list.ops),
    };
    let viewport = torcular_render::Viewport::from_page_box(&page_info.page_box, dpi);
    let pixmap = torcular_render::render(&filtered, &viewport).map_err(|err| err.to_string())?;
    let image = qa::Image::from_rgba(pixmap.width(), pixmap.height(), pixmap.data().to_vec());
    Ok((image, boxes, viewport))
}

fn ink_page_json(
    document: &torcular_engine::Document,
    page_number: u32,
    dpi: f32,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> serde_json::Value {
    match render_text_only_page(document, page_number, dpi, search, bind_datasets) {
        Ok((image, boxes, viewport)) => {
            let summary = analyze_ink_coverage(
                &image,
                &boxes,
                &viewport,
                INK_WINDOW_PAD_PT,
                INK_BBOX_TOLERANCE_PT,
                INK_THRESHOLD,
            );
            ink_summary_json(page_number, &summary)
        }
        Err(reason) => serde_json::json!({
            "page": page_number,
            "error": reason,
            "passed": false,
        }),
    }
}


#[cfg(test)]
mod reflow_tests {
    use super::*;

    fn source(x: f64, baseline: f64, bbox: [f64; 4], size: f64) -> ReflowLineInput {
        ReflowLineInput {
            x,
            baseline,
            bbox,
            size,
        }
    }

    fn inside(plan: &ReflowPlan, block: [f64; 4]) {
        let draw = plan.draw.expect("a plan that places text has a draw box");
        assert!(plan.skipped.is_none(), "{:?}", plan.skipped);
        assert!(draw[0] >= block[0] - 1e-6, "left {draw:?} vs {block:?}");
        assert!(draw[1] >= block[1] - 1e-6, "bottom {draw:?} vs {block:?}");
        assert!(draw[2] <= block[2] + 1e-6, "right {draw:?} vs {block:?}");
        assert!(draw[3] <= block[3] + 1e-6, "top {draw:?} vs {block:?}");
    }

    #[test]
    fn horizontal_lines_sit_on_their_own_baselines() {
        // Two source lines far apart: a ladder from the first baseline would
        // step off the bottom of the block.
        let block = [100.0, 660.0, 150.0, 720.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![
            source(100.0, 700.0, [100.0, 694.0, 145.0, 706.0], 12.0),
            source(100.0, 680.0, [100.0, 674.0, 145.0, 686.0], 12.0),
        ];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert_eq!(plan.lines.len(), 2, "{}", plan.size);
        assert!((plan.lines[0].baseline - 700.0).abs() < 1e-6);
        assert!((plan.lines[1].baseline - 680.0).abs() < 1e-6);
        inside(&plan, block);
    }

    #[test]
    fn rotated_lines_do_not_use_the_axis_projection_as_y() {
        // A 90-degree line stores the x projection in the baseline field.
        let bbox = [574.9, 405.0, 584.6, 518.0];
        let (_, baseline) = reflow_anchor(false, 0.0, -581.5, bbox, 10.0);
        assert!(baseline > bbox[1] && baseline < bbox[3], "{baseline}");
        assert!(baseline > 0.0, "no negative y: {baseline}");
    }

    #[test]
    fn a_curved_block_stays_inside_its_box() {
        // Line boxes walking around a curve; the baseline field is not a y.
        let block = [29.6, 276.9, 136.3, 587.6];
        let page = [0.0, 0.0, 612.0, 792.0];
        let anchors = [
            (82.5, 277.0, 90.6, 291.1, -277.9),
            (44.6, 288.3, 59.1, 303.1, -254.1),
            (29.9, 334.8, 44.2, 342.1, 19.8),
            (67.6, 366.1, 75.8, 380.5, 347.8),
        ];
        let sources: Vec<ReflowLineInput> = anchors
            .iter()
            .map(|&(l, b, r, t, raw)| {
                let (x, baseline) = reflow_anchor(false, 0.0, raw, [l, b, r, t], 12.0);
                source(x, baseline, [l, b, r, t], 12.0)
            })
            .collect();
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "curve text here",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        for line in &plan.lines {
            assert!(line.baseline > 0.0, "negative y: {}", line.baseline);
        }
        inside(&plan, block);
    }

    #[test]
    fn a_source_line_at_the_page_bottom_is_clamped() {
        let block = [100.0, 0.0, 300.0, 40.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 2.0, [100.0, -4.0, 200.0, 8.0], 12.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "bottom",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        let draw = plan.draw.expect("draw box");
        assert!(draw[1] >= 0.0, "draw box reaches the page bottom: {draw:?}");
        assert!(plan.lines[0].baseline > 0.0);
        inside(&plan, block);
    }

    #[test]
    fn extra_lines_continue_below_the_last_source_line() {
        let block = [100.0, 600.0, 200.0, 700.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![
            source(100.0, 690.0, [100.0, 684.0, 190.0, 696.0], 12.0),
            source(100.0, 675.0, [100.0, 669.0, 190.0, 681.0], 12.0),
        ];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "one two three four five six seven eight nine ten",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert!(plan.lines.len() > sources.len(), "{}", plan.lines.len());
        let pitch = f64::from(plan.size) * 1.2;
        for (index, line) in plan.lines.iter().enumerate().skip(sources.len()) {
            let expected = 675.0 - (index - sources.len() + 1) as f64 * pitch;
            assert!(
                (line.baseline - expected).abs() < 1e-6,
                "line {index}: {} vs {expected}",
                line.baseline
            );
        }
        inside(&plan, block);
    }

    #[test]
    fn a_block_too_narrow_to_fit_is_skipped_instead_of_overflowing() {
        let block = [100.0, 100.0, 104.0, 110.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 103.0, [100.0, 100.0, 104.0, 106.0], 20.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "a very long translation",
            20.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert!(plan.skipped.is_some(), "narrow block must not be drawn");
        assert!(plan.draw.is_none());
        assert!(plan.lines.is_empty());
    }

    #[test]
    fn punctuation_compression_halves_closing_punctuation_advance() {
        let normal = wrap_text(Measure::OFF, None, "一，二", 10.0, 12.0);
        let compressed = wrap_text(
            Measure::OFF.with_punctuation_compression(true),
            None,
            "一，二",
            10.0,
            12.0,
        );
        assert_eq!(normal, vec!["一，".to_string(), "二".to_string()]);
        assert_eq!(compressed, vec!["一，二".to_string()]);
        assert_eq!(
            Measure::OFF
                .with_punctuation_compression(true)
                .width_or_standard(None, "，", 10.0),
            0.0
        );
    }

    #[test]
    fn cjk_lines_never_start_with_a_closing_mark() {
        // A long ASCII-free run so the wrapping boundary lands on many
        // different glyphs, including the punctuation.
        let text = "我们正在测试中文段落的自动换行，这一句里有很多逗号，也有很多句号。还要测试括号（包括全角括号）以及引号「测试」是否会在行首出现。";
        let lines = wrap_text(Measure::OFF, None, text, 10.0, 90.0);
        assert!(lines.len() > 1, "{lines:?}");
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            let last = line.chars().last().expect("non-empty line");
            assert!(!is_cjk_closing(first), "line starts with {first:?}: {line}");
            assert!(!is_cjk_opening(last), "line ends with {last:?}: {line}");
        }
    }

    #[test]
    fn a_closing_mark_is_never_orphaned_on_a_line() {
        // Width 15 fits one 10 pt glyph: the naive greedy break would put the
        // comma on its own line.
        let lines = wrap_text(Measure::OFF, None, "一二三，四", 10.0, 15.0);
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            assert!(!is_cjk_closing(first), "orphaned mark: {lines:?}");
        }
        assert!(lines.iter().any(|line| line.contains('，')), "{lines:?}");
    }

    #[test]
    fn a_committed_opening_mark_is_moved_down() {
        let lines = wrap_text(Measure::OFF, None, "一（二", 10.0, 15.0);
        for line in &lines {
            assert!(
                !line.chars().last().is_some_and(is_cjk_opening),
                "opening mark left at line end: {lines:?}"
            );
        }
    }

    #[test]
    fn an_opening_bracket_is_moved_to_the_next_line() {
        let lines = wrap_text(Measure::OFF, None, "一二三四五（六七）", 10.0, 60.0);
        for line in &lines {
            assert!(
                !line.chars().last().is_some_and(is_cjk_opening),
                "line ends with an opening bracket: {line}"
            );
        }
    }

    #[test]
    fn a_number_stays_with_its_unit() {
        let lines = wrap_text(Measure::OFF, None, "宽度 100mm 高度 20%", 10.0, 80.0);
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            assert!(
                !first.is_ascii_alphabetic() || line.starts_with("100") || line.starts_with("20"),
                "unit orphaned at line start: {line}"
            );
            assert!(
                !line.ends_with("100"),
                "number orphaned at line end: {line}"
            );
        }
    }

    #[test]
    fn shaped_measurement_is_opt_in() {
        let font: &[u8] =
            include_bytes!("../../tests/assets/fonts/LiberationSans-Regular.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "To", 10.0)
            .expect("shaped To");
        let naive = torcular_write::measure_text_width(font, "To", 10.0).expect("naive To");
        assert!(shaped < naive, "{shaped} vs {naive}");
        assert_eq!(Measure::OFF.width(font, "To", 10.0), Some(naive));
        assert_eq!(Measure::ON.width(font, "To", 10.0), Some(shaped));
        // Off is the writer's paint advance: the pair splits at this column.
        let limit = (shaped + naive) / 2.0;
        assert_eq!(
            wrap_text(Measure::OFF, Some(font), "To", 10.0, limit).len(),
            2,
            "default must keep the per-character wrap"
        );
    }

    #[test]
    fn shaped_measurement_keeps_a_kern_pair_together() {
        // Liberation Sans kerns "To"; the per-character sum is wider.  A
        // column between the two widths fits the shaped run but would split
        // the word under byte-at-a-time measurement.
        let font: &[u8] =
            include_bytes!("../../tests/assets/fonts/LiberationSans-Regular.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "To", 10.0)
            .expect("shaped To");
        let naive = torcular_write::measure_text_width(font, "To", 10.0).expect("naive To");
        assert!(shaped < naive, "{shaped} vs {naive}");
        let limit = (shaped + naive) / 2.0;
        let lines = wrap_text(Measure::ON, Some(font), "To", 10.0, limit);
        assert_eq!(
            lines,
            vec!["To".to_string()],
            "shaped {shaped} naive {naive} limit {limit}"
        );
    }

    #[test]
    fn shaped_measurement_wraps_arabic_as_a_joined_run() {
        let font: &[u8] =
            include_bytes!("../../tests/assets/fonts/noto-arabic-subset.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "السلام", 10.0)
            .expect("shaped arabic");
        let naive = torcular_write::measure_text_width(font, "السلام", 10.0).expect("naive arabic");
        assert!(
            shaped < naive,
            "joined forms must be narrower: {shaped} vs {naive}"
        );
        let limit = (shaped + naive) / 2.0;
        let lines = wrap_text(Measure::ON, Some(font), "السلام", 10.0, limit);
        assert_eq!(lines, vec!["السلام".to_string()], "limit {limit}");
    }

    #[test]
    fn an_unparsable_font_still_wraps() {
        let junk = [0x5au8; 64];
        let lines = wrap_text(Measure::ON, Some(&junk), "hello world", 10.0, 20.0);
        assert!(!lines.is_empty());
        assert_eq!(lines.concat().replace(' ', ""), "helloworld");
    }

    #[test]
    fn growth_is_tried_before_shrinking() {
        // The block is too small for the text at 12 pt, but the page has room
        // on the right; the size must stay 12 pt and the box grows.
        let block = [100.0, 600.0, 150.0, 626.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 610.0, [100.0, 596.0, 150.0, 626.0], 12.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta gamma",
            12.0,
            block,
            page,
            page,
            &[],
            &sources,
        );
        assert_eq!(plan.size, 12.0, "{:?}", plan.skipped);
        assert!(plan.growth.right > 0.0, "growth {:?}", plan.growth);
        assert!(plan.bounds[2] <= page[2] + 1e-6);
    }

    #[test]
    fn growth_stops_at_a_preserved_box() {
        let block = [100.0, 600.0, 150.0, 620.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 610.0, [100.0, 596.0, 150.0, 620.0], 12.0)];
        let obstacle = [160.0, 590.0, 300.0, 640.0];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta gamma delta epsilon",
            12.0,
            block,
            page,
            page,
            &[obstacle],
            &sources,
        );
        let draw = plan.draw.expect("draw box");
        assert!(
            !rects_overlap(draw, obstacle),
            "draw {draw:?} overlaps preserved {obstacle:?}"
        );
    }

    fn cjk_block_page(lines: &[(&str, &[(f64, f64)])]) -> (torcular_layout::LayoutPage, torcular_layout::Block) {
        let mut page = torcular_layout::LayoutPage::new(
            0,
            torcular_layout::PageBox::default(),
        );
        let trm = [1_000_000, 0, 0, 1_000_000];
        page.styles.push(torcular_layout::GlyphStyle {
            trm,
            font_size: 12_000_000,
            font: 0,
            text_object: 0,
            show_object: 0,
            mcid: 0,
            marked: 0,
            tfs: 12_000_000,
            rise: 0,
            italic_angle_mdeg: 0,
            vertical: false,
            fill_rgb: [0, 0, 0],
            band_top: 8_000_000,
            band_bottom: -4_000_000,
            ink: [0; 4],
            metric_bits: torcular_layout::GlyphStyle::compute_metrics(trm, false),
        });
        let mut block = torcular_layout::Block {
            reading_order: 0,
            bbox: torcular_layout::Rect::default(),
            lines: Vec::new(),
        };
        for (index, (text, points)) in lines.iter().enumerate() {
            let start = page.glyphs.len() as u32;
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for &(x, y) in points.iter() {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                page.glyphs.push(torcular_layout::GlyphCompact {
                    text: torcular_layout::GlyphText::char(text.chars().next().unwrap_or('中')),
                    char_code: 0,
                    origin: [(x * 1_000_000.0) as i64, (y * 1_000_000.0) as i64],
                    advance: [12_000_000, 0],
                    pen_delta: [0, 0],
                    shift: [0, 0],
                    style: 0,
                    dir: torcular_layout::TextDirection::Ltr,
                    flags: torcular_layout::GlyphFlags::default(),
                    text_flags: 0,
                });
                page.bboxes.push(torcular_layout::Rect::new(
                    (x * 1_000_000.0) as i64,
                    (y * 1_000_000.0) as i64,
                    ((x + 12.0) * 1_000_000.0) as i64,
                    ((y + 12.0) * 1_000_000.0) as i64,
                ));
            }
            let run_start = page.runs.len() as u32;
            page.runs.push(torcular_layout::TextRun {
                text: (*text).to_string(),
                font_id: 0,
                font: std::sync::Arc::from("test"),
                font_size: 12_000_000,
                fill_rgb: [0, 0, 0],
                tfs: 12_000_000,
                italic_angle_mdeg: 0,
                text_object: index as u32,
                show_object: index as u32,
                mcid: None,
                marked: 0,
                origin: torcular_layout::Point::new(
                    (min_x * 1_000_000.0) as i64,
                    (max_y * 1_000_000.0) as i64,
                ),
                advance: torcular_layout::Point::new(12_000_000, 0),
                dir: torcular_layout::TextDirection::Ltr,
                vertical: false,
                rise: 0,
                band_top: 8_000_000,
                band_bottom: -4_000_000,
                orientation: 0,
                glyph_start: start,
                glyph_len: points.len() as u32,
                pending_space: false,
                spaces: [0, 0],
                compact: false,
            });
            let bbox = torcular_layout::Rect::new(
                (min_x * 1_000_000.0) as i64,
                (min_y * 1_000_000.0) as i64,
                ((max_x + 12.0) * 1_000_000.0) as i64,
                ((max_y + 12.0) * 1_000_000.0) as i64,
            );
            block.lines.push(torcular_layout::Line {
                baseline: (max_y * 1_000_000.0) as i64,
                orientation: 0,
                bbox,
                run_start,
                run_len: 1,
                mcid_start: 0,
                mcid_len: 0,
                text: (*text).to_string(),
            });
        }
        block.bbox = block
            .lines
            .iter()
            .fold(torcular_layout::Rect::default(), |acc, line| acc.union(line.bbox));
        (page, block)
    }

    #[test]
    fn vertical_cjk_detection_handles_multi_glyph_stacked_lines() {
        let (page, block) = cjk_block_page(&[
            ("中", &[(100.0, 100.0)]),
            ("文", &[(100.0, 88.0)]),
            ("字", &[(100.0, 76.0)]),
        ]);
        assert_eq!(vertical_cjk_lines(&page, &block), vec![true, true, true]);

        let (page, block) = cjk_block_page(&[("中文字", &[(100.0, 100.0), (100.0, 88.0), (100.0, 76.0)])]);
        assert_eq!(vertical_cjk_lines(&page, &block), vec![true]);

        let (page, block) = cjk_block_page(&[
            ("中文字", &[(100.0, 100.0), (112.0, 100.0), (124.0, 100.0)]),
            ("横排版", &[(100.0, 88.0), (112.0, 88.0), (124.0, 88.0)]),
            ("不误判", &[(100.0, 76.0), (100.0, 76.0), (100.0, 76.0)]),
        ]);
        assert_eq!(vertical_cjk_lines(&page, &block), vec![false, false, false]);

        let (page, block) = cjk_block_page(&[("中文", &[(100.0, 100.0), (100.0, 88.0)])]);
        assert_eq!(vertical_cjk_lines(&page, &block), vec![false]);
    }

    #[test]
    fn vertical_rtl_and_rotated_lines_are_unsupported() {
        assert_eq!(unsupported_layout_reason(true, false, 0), Some("vertical"));
        assert_eq!(unsupported_layout_reason(false, true, 0), Some("rtl"));
        assert_eq!(unsupported_layout_reason(false, false, 90), Some("rotated"));
        assert_eq!(
            unsupported_layout_reason(false, false, 180),
            Some("rotated")
        );
        assert_eq!(unsupported_layout_reason(false, false, 0), None);
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    fn rect(left: f64, bottom: f64, right: f64, top: f64) -> torcular_layout::Rect {
        torcular_layout::Rect::new(
            (left * 1_000_000.0).round() as i64,
            (bottom * 1_000_000.0).round() as i64,
            (right * 1_000_000.0).round() as i64,
            (top * 1_000_000.0).round() as i64,
        )
    }

    fn v2(text: &str) -> TranslateMap {
        TranslateMap::parse(text).expect("valid v2 map")
    }

    #[test]
    fn a_flat_object_is_still_v1() {
        let map = TranslateMap::parse(r#"{"alpha":"beta","empty":"  "}"#).expect("flat map");
        assert!(!map.is_v2(), "flat maps must stay on the v1 path");
        assert_eq!(map.segment_count(), 0);
        assert_eq!(map.flat_lookup("alpha"), Some("beta"));
        assert_eq!(map.flat_lookup("empty"), None);
        assert_eq!(map.flat_lookup("missing"), None);
    }

    #[test]
    fn v2_reads_segment_fields() {
        let map = v2(
            r#"{"schema":"torcular.translate-map.v2","pages":[{"page":3,"segments":[
                {"id":"s1","bbox":[10,20,30,40],"source":"one  two","target":"T1",
                 "style":{"size":9.5,"font":"Source Sans"},"continuation":"s0"}]}]}"#,
        );
        assert!(map.is_v2());
        assert_eq!(map.segment_count(), 1);
        let segment = map.segment(0).expect("segment");
        assert_eq!(segment.page, 3);
        assert_eq!(segment.id.as_deref(), Some("s1"));
        assert_eq!(segment.bbox, [10.0, 20.0, 30.0, 40.0]);
        assert_eq!(segment.source, "one  two");
        assert_eq!(segment.target, "T1");
        assert_eq!(segment.style.size, Some(9.5));
        assert_eq!(segment.style.font.as_deref(), Some("Source Sans"));
        assert_eq!(segment.continuation.as_deref(), Some("s0"));
    }

    #[test]
    fn v2_rejects_bad_shapes() {
        assert!(TranslateMap::parse(r#"{"schema":"other","pages":[]}"#).is_err());
        assert!(TranslateMap::parse(r#"{"pages":[{"page":0,"segments":[]}]}"#).is_err());
        assert!(
            TranslateMap::parse(r#"{"pages":[{"page":1,"segments":[{"source":"x"}]}]}"#).is_err()
        );
        assert!(TranslateMap::parse(
            r#"{"pages":[{"page":1,"segments":[{"bbox":[0,0,1,1],"source":"x","target":"y","style":{"size":0}}]}]}"#
        )
        .is_err());
    }

    #[test]
    fn duplicate_sources_match_their_own_bbox() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"top","bbox":[50,700,150,720],"source":"Same","target":"TOP"},
                {"id":"bottom","bbox":[50,100,150,120],"source":"Same","target":"BOTTOM"}]}]}"#);
        let mut used = vec![false; map.segment_count()];
        let top = map
            .match_unit(1, &rect(52.0, 702.0, 148.0, 718.0), "Same", &used)
            .expect("top line");
        used[top] = true;
        assert_eq!(map.segment(top).unwrap().id.as_deref(), Some("top"));
        assert_eq!(map.segment(top).unwrap().target, "TOP");
        let bottom = map
            .match_unit(1, &rect(52.0, 102.0, 148.0, 118.0), "Same", &used)
            .expect("bottom line");
        assert_eq!(map.segment(bottom).unwrap().target, "BOTTOM");
        // A used segment is never handed out twice.
        assert_eq!(
            map.match_unit(1, &rect(52.0, 702.0, 148.0, 718.0), "Same", &[true, true]),
            None
        );
    }

    #[test]
    fn source_matching_normalises_whitespace() {
        let map = v2(
            r#"{"pages":[{"page":1,"segments":[{"id":"s","bbox":[0,0,100,20],
                "source":"alpha   beta","target":"T"}]}]}"#,
        );
        let matched = map.match_unit(1, &rect(0.0, 0.0, 100.0, 20.0), "alpha beta", &[false]);
        assert_eq!(matched, Some(0));
    }

    #[test]
    fn bbox_must_overlap_at_least_half_the_smaller_box() {
        let map = v2(
            r#"{"pages":[{"page":1,"segments":[{"id":"s","bbox":[100,100,200,120],
                "source":"Line","target":"T"}]}]}"#,
        );
        // The segment fully contains the line: ratio 1.0.
        assert!(map
            .match_unit(1, &rect(120.0, 103.0, 180.0, 117.0), "Line", &[false])
            .is_some());
        // Only a sliver of the line is inside the segment.
        assert!(map
            .match_unit(1, &rect(195.0, 100.0, 295.0, 120.0), "Line", &[false])
            .is_none());
        // Same bbox but another page or another source never matches.
        assert!(map
            .match_unit(2, &rect(120.0, 103.0, 180.0, 117.0), "Line", &[false])
            .is_none());
        assert!(map
            .match_unit(1, &rect(120.0, 103.0, 180.0, 117.0), "Other", &[false])
            .is_none());
    }

    #[test]
    fn unmatched_segments_are_reported() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"hit","bbox":[0,0,10,10],"source":"a","target":"A"},
                {"id":"miss","bbox":[20,20,30,30],"source":"b","target":"B","continuation":"hit"},
                {"id":"empty","bbox":[40,40,50,50],"source":"c","target":"  "}]}]}"#);
        let unmatched = map.unmatched_json(&[true, false, false]);
        assert_eq!(unmatched.len(), 2);
        assert_eq!(unmatched[0]["id"], "miss");
        assert_eq!(unmatched[0]["reason"], "no matching line or block");
        assert_eq!(unmatched[0]["continuation"], "hit");
        assert_eq!(unmatched[1]["id"], "empty");
        assert_eq!(unmatched[1]["reason"], "empty target");
    }

    #[test]
    fn v1_placements_get_no_segment_fields() {
        let mut placement = serde_json::json!({"source": "a", "target": "A"});
        add_segment_fields(&mut placement, None);
        assert!(placement.get("id").is_none());
        let map = TranslateMap::parse(r#"{"a":"A"}"#).expect("flat");
        let mut report = serde_json::json!({});
        add_map_report(&mut report, &map, &[]);
        assert!(
            report.get("unmatched").is_none(),
            "v1 report stays unchanged"
        );
    }

    #[test]
    fn annotations_match_v1_exactly_or_with_normalised_whitespace() {
        let map =
            TranslateMap::parse(r#"{"Hello":"Bonjour","two  spaces":"deux"}"#).expect("flat map");
        assert_eq!(
            match_annotation(&map, 1, None, "Hello", &mut []),
            Some("Bonjour")
        );
        assert_eq!(
            match_annotation(&map, 1, None, "  two spaces ", &mut []),
            Some("deux"),
            "wrapped annotation text matches a normalised map key"
        );
        assert_eq!(match_annotation(&map, 1, None, "missing", &mut []), None);
    }

    #[test]
    fn annotations_match_v2_by_rect_and_consume_the_segment() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"note","bbox":[116,684,255,704],"source":"Hi","target":"Salut"}]}]}"#);
        let mut used = vec![false];
        assert_eq!(
            match_annotation(&map, 1, Some([116.0, 684.0, 255.0, 704.0]), "Hi", &mut used),
            Some("Salut")
        );
        assert!(used[0], "a matched annotation consumes its segment");

        // A different annotation /Rect must not hit the same segment.
        let mut used = vec![false];
        assert_eq!(
            match_annotation(&map, 1, Some([300.0, 100.0, 400.0, 120.0]), "Hi", &mut used),
            None
        );
        assert!(!used[0]);
    }

    #[test]
    fn widget_v2_matching_uses_the_field_rect() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"top","bbox":[72,400,300,440],"source":"test","target":"essai"},
                {"id":"bottom","bbox":[72,300,300,340],"source":"test","target":"salut"}]}]}"#);
        let mut used = vec![false; map.segment_count()];
        assert_eq!(
            match_annotation(
                &map,
                1,
                Some([72.0, 400.0, 300.0, 440.0]),
                "test",
                &mut used
            ),
            Some("essai")
        );
        assert!(used[0]);
        assert!(!used[1]);
        // A widget whose bbox hits nothing stays unmatched.
        assert_eq!(
            match_annotation(
                &map,
                1,
                Some([400.0, 100.0, 500.0, 140.0]),
                "test",
                &mut used
            ),
            None
        );
    }

    #[test]
    fn widget_outcomes_are_reported_under_widgets() {
        let translated = vec![serde_json::json!({"id": "w"})];
        let report = annotations_report(&[], &[], &[], &translated, &[], &[]).expect("report");
        assert_eq!(report["widgets"]["translated"][0]["id"], "w");
        assert!(report.get("skipped_widget").is_none());
    }

    #[test]
    fn reports_without_widgets_keep_the_annotation_shape() {
        assert!(annotations_report(&[], &[], &[], &[], &[], &[]).is_none());
        let report = annotations_report(&[serde_json::json!({"id": "a"})], &[], &[], &[], &[], &[])
            .expect("report");
        assert!(report.get("widgets").is_none());
        assert_eq!(report["translated"][0]["id"], "a");
    }

    #[test]
    fn dataset_match_v1_keys_on_the_value() {
        let map =
            TranslateMap::parse(r#"{"Oslo":"Bergen","wrapped  text":"deux"}"#).expect("flat map");
        assert_eq!(
            map.match_dataset("form1.city", "Oslo", &mut []),
            Some("Bergen")
        );
        assert_eq!(
            map.match_dataset("form1.note", "wrapped text", &mut []),
            Some("deux")
        );
        assert_eq!(map.match_dataset("form1.city", "Other", &mut []), None);
    }

    #[test]
    fn dataset_match_v2_prefers_field_path_then_source() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"bbox":[0,0,10,10],"source":"Oslo","target":"FromPath","field_path":"form1.city"},
                {"bbox":[10,10,20,20],"source":"Oslo","target":"FromSource"}]}]}"#);
        let mut used = vec![false; 2];
        assert_eq!(
            map.match_dataset("form1.city", "Oslo", &mut used),
            Some("FromPath")
        );
        assert!(used[0]);
        assert_eq!(
            map.match_dataset("form1.zip", "Oslo", &mut used),
            Some("FromSource")
        );
        assert!(used[1]);
        assert_eq!(map.match_dataset("form1.zip", "Oslo", &mut used), None);
    }

    fn xfa_datasets_document() -> torcular_syntax::Document {
        use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};
        let template = r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1"/></template>"#;
        let datasets = r#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1><city>Oslo</city><zip>0150</zip></form1></xfa:data></xfa:datasets>"#;
        let mut document = Document::new();
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
        });
        let acroform_id = document.add_object(dictionary! {
            "Fields" => Vec::<Object>::new(),
            "XFA" => Object::Array(vec![
                Object::string_literal(b"template".to_vec()),
                Object::Stream(Stream::new(dictionary! {}, template.as_bytes().to_vec())),
                Object::string_literal(b"datasets".to_vec()),
                Object::Stream(Stream::new(dictionary! {}, datasets.as_bytes().to_vec())),
            ]),
        });
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            "AcroForm" => Object::Reference(acroform_id),
        });
        document.trailer.set("Root", catalog_id);
        document
    }

    #[test]
    fn plan_writes_matched_datasets_and_reports_counts() {
        let mut document = xfa_datasets_document();
        let map = TranslateMap::parse(r#"{"Oslo":"Bergen"}"#).expect("flat map");
        let (edits, sources, report) =
            plan_xfa_datasets(&mut document, &map, &mut []).expect("datasets packet");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].path, "form1.city");
        assert_eq!(edits[0].value, "Bergen");
        assert!(sources.contains("Oslo"));
        assert_eq!(report["translated"], 1);
        assert_eq!(report["unmatched"], 1, "zip has no map entry");
        assert_eq!(report["skipped"], 0);

        let form = torcular_xfa::XfaForm::from_document(&document)
            .unwrap()
            .unwrap();
        assert!(form
            .packet("datasets")
            .unwrap()
            .contains("<city>Bergen</city>"));
        assert!(form.packet("datasets").unwrap().contains("<zip>0150</zip>"));
        assert!(form.packet("template").unwrap().contains("<subform"));
    }

    #[test]
    fn plan_is_absent_without_a_datasets_packet() {
        let mut document = xfa_datasets_document();
        let map = TranslateMap::parse(r#"{"Oslo":"Bergen"}"#).expect("flat map");
        // Remove the datasets pair, keeping the XDP-free template packet.
        let acroform = document
            .catalog()
            .unwrap()
            .get(b"AcroForm")
            .unwrap()
            .as_reference()
            .unwrap();
        let xfa = document
            .get_dictionary_mut(acroform)
            .unwrap()
            .get_mut(b"XFA")
            .unwrap()
            .as_array_mut()
            .unwrap();
        xfa.truncate(2);
        assert!(plan_xfa_datasets(&mut document, &map, &mut []).is_none());
    }
}


#[cfg(test)]
mod region_tests {
    use super::*;

    fn region_line(
        bbox: torcular_layout::Rect,
        overlaps: Vec<torcular_content::RegionOverlap>,
    ) -> torcular_content::RegionTextLine {
        torcular_content::RegionTextLine {
            text: "caption".to_string(),
            bbox,
            angle_deg: 0.0,
            vertical: false,
            rtl: false,
            overlaps,
        }
    }

    #[test]
    fn over_graphic_line_requires_high_ratio_non_background_overlap() {
        let m = 1_000_000i64;
        let line_box = torcular_layout::Rect::new(10 * m, 10 * m, 110 * m, 30 * m);
        let regions = |overlap: torcular_content::RegionOverlap| torcular_content::PageRegions {
            page: 1,
            text_lines: vec![region_line(line_box, vec![overlap])],
            regions: Vec::new(),
        };
        let overlap = |ratio: f64, background: bool| torcular_content::RegionOverlap {
            kind: torcular_content::RegionKind::Image,
            ratio,
            page_ratio: if background { 0.8 } else { 0.05 },
            background,
        };
        assert_eq!(
            line_over_graphic(&regions(overlap(0.87, false)), &line_box),
            Some((torcular_content::RegionKind::Image, 0.87))
        );
        assert_eq!(
            line_over_graphic(&regions(overlap(0.87, true)), &line_box),
            None,
            "a page-wide background fill is paper, not an obstruction"
        );
        assert_eq!(
            line_over_graphic(&regions(overlap(0.2, false)), &line_box),
            None,
            "a low-ratio overlap stays in the ordinary reflow path"
        );
        let far = torcular_layout::Rect::new(200 * m, 200 * m, 300 * m, 220 * m);
        assert_eq!(
            line_over_graphic(&regions(overlap(0.9, false)), &far),
            None,
            "a disjoint line does not inherit a neighbouring line's graphic"
        );
    }
}

#[cfg(test)]
mod ink_tests {
    use super::*;

    fn white_image(width: u32, height: u32) -> qa::Image {
        qa::Image::from_rgba(width, height, vec![255u8; width as usize * height as usize * 4])
    }

    fn paint_black(image: &mut qa::Image, x0: u32, y0: u32, x1: u32, y1: u32) {
        for y in y0..y1 {
            for x in x0..x1 {
                let offset = ((y * image.width + x) * 4) as usize;
                image.rgba[offset..offset + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
    }

    fn viewport() -> torcular_render::Viewport {
        torcular_render::Viewport {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            scale: 1.0,
            rotate: 0,
        }
    }

    fn item_box() -> torcular_layout::Rect {
        torcular_layout::Rect::new(20_000_000, 20_000_000, 50_000_000, 40_000_000)
    }

    #[test]
    fn ink_coverage_passes_when_ink_bbox_sits_inside_the_item_box() {
        let mut image = white_image(100, 100);
        paint_black(&mut image, 22, 62, 48, 78);
        let summary = analyze_ink_coverage(
            &image,
            &[item_box()],
            &viewport(),
            INK_WINDOW_PAD_PT,
            INK_BBOX_TOLERANCE_PT,
            INK_THRESHOLD,
        );
        assert_eq!(summary.missing, 0);
        assert_eq!(summary.items.len(), 1);
        assert_eq!(summary.items[0].ink_bbox, Some([22, 62, 48, 78]));
        assert!((summary.items[0].coverage - 1.0).abs() < 1e-9);
        assert!(summary.passed, "{summary:?}");
    }

    #[test]
    fn ink_coverage_reports_ink_escaping_the_item_box_and_missing_ink() {
        let mut image = white_image(100, 100);
        // Ink touches the right edge and continues into the one-point
        // tolerance band (pixels 49..52); the ink bbox is only partly inside
        // the allowed item box.
        paint_black(&mut image, 49, 62, 52, 78);
        let summary = analyze_ink_coverage(
            &image,
            &[item_box()],
            &viewport(),
            INK_WINDOW_PAD_PT,
            INK_BBOX_TOLERANCE_PT,
            INK_THRESHOLD,
        );
        assert_eq!(summary.missing, 0);
        assert!(summary.items[0].coverage < 0.9, "{summary:?}");
        assert!(!summary.passed, "{summary:?}");

        // A blank page window has no ink at all for that item.
        let blank = white_image(100, 100);
        let summary = analyze_ink_coverage(
            &blank,
            &[item_box()],
            &viewport(),
            INK_WINDOW_PAD_PT,
            INK_BBOX_TOLERANCE_PT,
            INK_THRESHOLD,
        );
        assert_eq!(summary.missing, 1);
        assert_eq!(summary.items[0].coverage, 0.0);
        assert!(!summary.passed);
    }

    #[test]
    fn text_only_ops_keeps_glyph_runs_and_drops_artwork() {
        use torcular_display::{BlendMode, DisplayList, DrawOp};
        let list = DisplayList {
            ops: vec![
                DrawOp::Path {
                    segments: Vec::new(),
                    bbox: torcular_layout::Rect::new(0, 0, 10_000_000, 10_000_000),
                    fill: Some([0.0, 0.0, 0.0, 1.0]),
                    stroke: None,
                    width: 0.0,
                    stroke_style: None,
                    even_odd: false,
                    glyph: None,
                    rect_aa: false,
                    blend: BlendMode::Normal,
                },
                DrawOp::GlyphRun {
                    font: "F1".into(),
                    size: 10.0,
                    origin: torcular_layout::Point::new(1_000_000, 1_000_000),
                    text: "A".into(),
                    bbox: torcular_layout::Rect::new(1_000_000, 1_000_000, 7_000_000, 11_000_000),
                    blend: BlendMode::Normal,
                },
            ],
        };
        let filtered = text_only_ops(&list.ops);
        assert_eq!(filtered.len(), 1);
        assert!(matches!(&filtered[0], DrawOp::GlyphRun { .. }));
    }
}
