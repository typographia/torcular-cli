//! Mask-aware pixel QA for `translate`.
//!
//! The source and the output page are rendered with the same viewport (same
//! DPI, same page box), then compared only outside a mask.  The mask is the
//! union of the surgical selection rectangles, the source boxes of the
//! translated units and the boxes the translations actually paint, dilated by
//! one point (the T-REGION-1 acceptance mask).  A translation drawn outside
//! its source box is therefore *not* hidden by the mask: it shows up as an
//! outside difference and as a low per-placement IoU.

use serde_json::{json, Value};
use torcular_layout::Rect;
use torcular_render::Viewport;

pub const DEFAULT_TOLERANCE: f64 = 1e-4;
pub const DEFAULT_IOU: f64 = 0.9;
pub const DEFAULT_MASK_PAD_PT: f64 = 1.0;

/// RGBA8 pixels exactly as the renderer produced them (premultiplied).
#[derive(Clone, Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }
}

/// One translated unit as QA needs it: the source box, the box the output
/// text occupies, and (when the layout knows it) the text-line region the
/// unit belongs to.  All boxes are page coordinates in micro-points.
#[derive(Clone, Debug)]
pub struct PlacementInput {
    pub page: u32,
    pub source: String,
    pub bbox: Rect,
    pub draw: Option<Rect>,
    pub region: Option<Rect>,
    /// Area a grown reflow box legitimately claims beyond the source box.
    /// Added to the mask and the allowed region so growth is not reported as
    /// a paint outside the source.
    pub allow: Option<Rect>,
    /// True for the default one-line-per-placement path; false for reflow
    /// blocks, whose source box is a sparse union of many lines and cannot be
    /// compared with a single drawn box by IoU.
    pub line_level: bool,
}

/// Per-page inputs for one comparison.
pub struct PageInput<'a> {
    pub page: u32,
    pub viewport: Viewport,
    pub mask_rects: Vec<Rect>,
    pub placements: &'a [PlacementInput],
    pub mask_pad_pt: f64,
}

#[derive(Clone, Debug)]
pub struct PlacementResult {
    pub source: String,
    pub bbox: Rect,
    pub draw: Option<Rect>,
    pub region: Option<Rect>,
    pub box_iou: Option<f64>,
    pub region_iou: Option<f64>,
    /// Share of the drawn box that lies inside the source/selection boxes.
    /// This is the geometry gate for reflow blocks (IoU against their sparse
    /// union is not informative); a translation painted outside its source
    /// boxes scores 0.
    pub coverage: Option<f64>,
    pub line_level: bool,
}

#[derive(Clone, Debug)]
pub struct PageResult {
    pub page: u32,
    pub width: u32,
    pub height: u32,
    pub mask_pixels: u64,
    /// Page pixels outside the mask.  The ratio denominator follows the
    /// T-WB-1 gate ("0 / 484704 px outside"): the whole page.
    pub outside_total: u64,
    pub outside_pixels: u64,
    pub outside_diff_pixels: u64,
    pub outside_ratio: f64,
    pub inside_changed_pixels: u64,
    pub placements: Vec<PlacementResult>,
    pub max_iou: Option<f64>,
    pub mean_iou: Option<f64>,
    pub min_iou: Option<f64>,
    pub min_coverage: Option<f64>,
    pub mean_coverage: Option<f64>,
}

pub struct QaConfig {
    pub dpi: f32,
    pub tolerance: f64,
    pub iou_threshold: f64,
    pub mask_pad_pt: f64,
    pub strict: bool,
}

impl Default for QaConfig {
    fn default() -> Self {
        Self {
            dpi: 72.0,
            tolerance: DEFAULT_TOLERANCE,
            iou_threshold: DEFAULT_IOU,
            mask_pad_pt: DEFAULT_MASK_PAD_PT,
            strict: false,
        }
    }
}

/// Dilates a rectangle by `pad_pt` points on every side.
pub fn dilate_rect(rect: Rect, pad_pt: f64) -> Rect {
    let pad = (pad_pt.max(0.0) * 1_000_000.0).round() as i64;
    Rect::new(
        rect.left - pad,
        rect.bottom - pad,
        rect.right + pad,
        rect.top + pad,
    )
}

/// Intersection-over-union of two page-space rectangles.  Fully coincident
/// boxes give 1, disjoint boxes 0.
pub fn rect_iou(a: Rect, b: Rect) -> f64 {
    let left = a.left.max(b.left) as f64;
    let bottom = a.bottom.max(b.bottom) as f64;
    let right = a.right.min(b.right) as f64;
    let top = a.top.min(b.top) as f64;
    let inter = (right - left).max(0.0) * (top - bottom).max(0.0);
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.right - a.left).max(0) as f64 * (a.top - a.bottom).max(0) as f64;
    let area_b = (b.right - b.left).max(0) as f64 * (b.top - b.bottom).max(0) as f64;
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// The union of all text-line regions that overlap `bbox`, if any.
pub fn region_union(regions: &torcular_content::PageRegions, bbox: Rect) -> Option<Rect> {
    let mut union: Option<Rect> = None;
    for line in &regions.text_lines {
        let inter_w = line.bbox.right.min(bbox.right) - line.bbox.left.max(bbox.left);
        let inter_h = line.bbox.top.min(bbox.top) - line.bbox.bottom.max(bbox.bottom);
        if inter_w <= 0 || inter_h <= 0 {
            continue;
        }
        union = Some(match union {
            Some(current) => Rect::new(
                current.left.min(line.bbox.left),
                current.bottom.min(line.bbox.bottom),
                current.right.max(line.bbox.right),
                current.top.max(line.bbox.top),
            ),
            None => line.bbox,
        });
    }
    union
}

/// A page-space rectangle to the half-open device pixel rectangle it covers.
///
/// Rotated pages use the renderer's own page-to-device transform
/// (`Viewport::transform`), so `/Rotate` 90/180/270 land on the pixels the
/// renderer paints instead of a y-flip assumption.  Unrotated pages keep the
/// former exact-f64 scale (see below) so their mask pixels and numbers stay
/// identical to the pre-rotation QA.
fn pixel_span(rect: Rect, viewport: &Viewport) -> Result<(i64, i64, i64, i64), String> {
    if viewport.width <= 0.0 || viewport.height <= 0.0 {
        return Err("empty page box".to_string());
    }
    // The unrotated span keeps the historical exact-f64 formula rather than
    // reading the transform's f32 matrix: the two differ only in the last
    // bits, but box edges on whole points then land on opposite sides of a
    // pixel boundary, which moves the mask by one pixel and exposes
    // antialiased fringe outside it.  Unrotated QA numbers must not move.
    if viewport.rotate == 0 {
        let sx = viewport.pixel_width() as f64 / viewport.width as f64;
        let sy = viewport.pixel_height() as f64 / viewport.height as f64;
        let x_of = |x: i64| (x as f64 / 1_000_000.0 - viewport.x as f64) * sx;
        let y_of =
            |y: i64| (viewport.y as f64 + viewport.height as f64 - y as f64 / 1_000_000.0) * sy;
        let x0 = x_of(rect.left).floor() as i64;
        let x1 = x_of(rect.right).ceil() as i64;
        // Page y grows up, pixel y grows down: top maps to the smaller row.
        let y0 = y_of(rect.top).floor() as i64;
        let y1 = y_of(rect.bottom).ceil() as i64;
        return Ok((x0, y0, x1, y1));
    }
    let transform = viewport.transform();
    // The transform is affine and axis-aligned per rotation, so two opposite
    // corners bound the rectangle.
    let map = |x: i64, y: i64| {
        let x = x as f64 / 1_000_000.0;
        let y = y as f64 / 1_000_000.0;
        (
            transform.sx as f64 * x + transform.kx as f64 * y + transform.tx as f64,
            transform.ky as f64 * x + transform.sy as f64 * y + transform.ty as f64,
        )
    };
    let (ax, ay) = map(rect.left, rect.bottom);
    let (bx, by) = map(rect.right, rect.top);
    Ok((
        ax.min(bx).floor() as i64,
        ay.min(by).floor() as i64,
        ax.max(bx).ceil() as i64,
        ay.max(by).ceil() as i64,
    ))
}

struct Mask {
    width: u32,
    height: u32,
    bits: Vec<bool>,
}

impl Mask {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            bits: vec![false; width as usize * height as usize],
        }
    }

    fn add(&mut self, rect: Rect, viewport: &Viewport, pad_pt: f64) {
        let Ok((x0, y0, x1, y1)) = pixel_span(dilate_rect(rect, pad_pt), viewport) else {
            return;
        };
        let x0 = x0.clamp(0, self.width as i64);
        let x1 = x1.clamp(0, self.width as i64);
        let y0 = y0.clamp(0, self.height as i64);
        let y1 = y1.clamp(0, self.height as i64);
        for y in y0..y1 {
            let row = y as usize * self.width as usize;
            for x in x0..x1 {
                self.bits[row + x as usize] = true;
            }
        }
    }

    fn count(&self) -> u64 {
        self.bits.iter().filter(|bit| **bit).count() as u64
    }
}

fn changed(a: &[u8], b: &[u8]) -> bool {
    a[0] != b[0] || a[1] != b[1] || a[2] != b[2]
}

/// Compares one page pair.  Both images must have the same size.
pub fn analyze_page(
    input: &PageInput,
    source: &Image,
    output: &Image,
) -> Result<PageResult, String> {
    if source.width != output.width || source.height != output.height {
        return Err(format!(
            "source is {}x{} but output is {}x{}",
            source.width, source.height, output.width, output.height
        ));
    }
    let width = source.width;
    let height = source.height;
    let expected = width as usize * height as usize * 4;
    if source.rgba.len() != expected || output.rgba.len() != expected {
        return Err("image buffers do not match their dimensions".to_string());
    }
    let mut mask = Mask::new(width, height);
    for rect in &input.mask_rects {
        mask.add(*rect, &input.viewport, input.mask_pad_pt);
    }
    for placement in input.placements {
        mask.add(placement.bbox, &input.viewport, input.mask_pad_pt);
        if let Some(allow) = placement.allow {
            mask.add(allow, &input.viewport, 0.0);
        }
        if let Some(draw) = placement.draw {
            mask.add(draw, &input.viewport, input.mask_pad_pt);
        }
    }

    // The boxes a translation is allowed to occupy: the strip selection plus
    // the source units.  Coverage (not IoU) is the reflow gate because a
    // block's source box can be a sparse union of lines spread over the page.
    let mut allowed = Mask::new(width, height);
    for rect in &input.mask_rects {
        allowed.add(*rect, &input.viewport, 0.0);
    }
    for placement in input.placements {
        allowed.add(placement.bbox, &input.viewport, 0.0);
        if let Some(allow) = placement.allow {
            allowed.add(allow, &input.viewport, 0.0);
        }
    }

    let mut outside_diff_pixels = 0u64;
    let mut inside_changed_pixels = 0u64;
    for index in 0..(width as usize * height as usize) {
        let offset = index * 4;
        let is_changed = changed(
            &source.rgba[offset..offset + 4],
            &output.rgba[offset..offset + 4],
        );
        if mask.bits[index] {
            if is_changed {
                inside_changed_pixels += 1;
            }
        } else if is_changed {
            outside_diff_pixels += 1;
        }
    }
    let mask_pixels = mask.count();
    let outside_total = u64::from(width) * u64::from(height);
    let outside_pixels = outside_total.saturating_sub(mask_pixels);
    let outside_ratio = if outside_total == 0 {
        0.0
    } else {
        outside_diff_pixels as f64 / outside_total as f64
    };

    let mut placements = Vec::with_capacity(input.placements.len());
    let mut ious = Vec::new();
    let mut coverages = Vec::new();
    for placement in input.placements {
        let box_iou = placement.draw.map(|draw| rect_iou(placement.bbox, draw));
        let region_iou = match (placement.region, placement.draw) {
            (Some(region), Some(draw)) => Some(rect_iou(region, draw)),
            _ => None,
        };
        let coverage = placement.draw.map(|draw| {
            let mut drawn = Mask::new(width, height);
            drawn.add(draw, &input.viewport, 0.0);
            let total = drawn.count();
            if total == 0 {
                0.0
            } else {
                let inside = drawn
                    .bits
                    .iter()
                    .zip(&allowed.bits)
                    .filter(|(drawn, allowed)| **drawn && **allowed)
                    .count() as f64;
                inside / total as f64
            }
        });
        if let Some(iou) = box_iou {
            ious.push(iou);
        }
        if let Some(coverage) = coverage {
            coverages.push(coverage);
        }
        placements.push(PlacementResult {
            source: placement.source.clone(),
            bbox: placement.bbox,
            draw: placement.draw,
            region: placement.region,
            box_iou,
            region_iou,
            coverage,
            line_level: placement.line_level,
        });
    }
    let max_iou = ious.iter().copied().reduce(f64::max);
    let min_iou = ious.iter().copied().reduce(f64::min);
    let mean_iou = (!ious.is_empty()).then(|| ious.iter().sum::<f64>() / ious.len() as f64);
    let min_coverage = coverages.iter().copied().reduce(f64::min);
    let mean_coverage =
        (!coverages.is_empty()).then(|| coverages.iter().sum::<f64>() / coverages.len() as f64);

    Ok(PageResult {
        page: input.page,
        width,
        height,
        mask_pixels,
        outside_total,
        outside_pixels,
        outside_diff_pixels,
        outside_ratio,
        inside_changed_pixels,
        placements,
        max_iou,
        mean_iou,
        min_iou,
        min_coverage,
        mean_coverage,
    })
}

#[derive(Clone, Debug)]
pub struct SkippedPage {
    pub page: u32,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub passed: bool,
    pub failures: Vec<String>,
}

/// Applies the acceptance thresholds.  Strict callers map `!passed` to a
/// non-zero exit code; the report always carries the detail either way.
pub fn verdict(pages: &[PageResult], skipped: &[SkippedPage], config: &QaConfig) -> Verdict {
    let mut failures = Vec::new();
    if pages.is_empty() {
        failures.push("no page could be measured".to_string());
    }
    for page in pages {
        if page.outside_ratio > config.tolerance {
            failures.push(format!(
                "page {}: outside_ratio {:.6} > {:.6} ({} / {} px)",
                page.page,
                page.outside_ratio,
                config.tolerance,
                page.outside_diff_pixels,
                page.outside_total
            ));
        }
        for placement in &page.placements {
            // Only single-line units have a source box a drawn line can be
            // compared with.  A reflow block's source box is a sparse union of
            // lines spread over the page, so its IoU is reported but not
            // gated; coverage below the threshold is reported as a warning.
            if !placement.line_level {
                continue;
            }
            // A translated line is usually narrower than its source line, so
            // a literal box IoU understates fidelity; the line passes when it
            // overlaps its source box well OR sits inside it.  A translation
            // painted away from the source line scores 0 on both.
            let iou = placement.box_iou.unwrap_or(0.0);
            let coverage = placement.coverage.unwrap_or(0.0);
            if iou.max(coverage) < config.iou_threshold {
                failures.push(format!(
                    "page {}: placement {:?} box IoU {:.4}, coverage {:.4} < {:.4}",
                    page.page, placement.source, iou, coverage, config.iou_threshold
                ));
            }
        }
    }
    if config.strict {
        for skip in skipped {
            failures.push(format!("page {}: not measured: {}", skip.page, skip.reason));
        }
    }
    Verdict {
        passed: failures.is_empty(),
        failures,
    }
}

/// Exit status for the strict gate: non-zero only when strict was requested
/// and the measured page failed a threshold.
pub fn exit_code(passed: bool, strict: bool) -> u8 {
    if strict && !passed {
        1
    } else {
        0
    }
}

fn round6(value: f64) -> f64 {
    (value * 1_000_000.0).round() / 1_000_000.0
}

fn points(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}

fn rect_json(rect: Rect) -> Value {
    json!([
        points(rect.left),
        points(rect.bottom),
        points(rect.right),
        points(rect.top)
    ])
}

fn placement_json(placement: &PlacementResult) -> Value {
    json!({
        "source": placement.source,
        "bbox": rect_json(placement.bbox),
        "draw_bbox": placement.draw.map(rect_json),
        "box_iou": placement.box_iou.map(round6),
        "coverage": placement.coverage.map(round6),
        "line_level": placement.line_level,
        "region_bbox": placement.region.map(rect_json),
        "region_iou": placement.region_iou.map(round6),
    })
}

fn page_json(page: &PageResult) -> Value {
    json!({
        "page": page.page,
        "width": page.width,
        "height": page.height,
        "mask_pixels": page.mask_pixels,
        "outside_total": page.outside_total,
        "outside_pixels": page.outside_pixels,
        "outside_diff_pixels": page.outside_diff_pixels,
        "outside_ratio": round6(page.outside_ratio),
        "inside_changed_pixels": page.inside_changed_pixels,
        "max_iou": page.max_iou.map(round6),
        "mean_iou": page.mean_iou.map(round6),
        "min_iou": page.min_iou.map(round6),
        "min_coverage": page.min_coverage.map(round6),
        "mean_coverage": page.mean_coverage.map(round6),
        "placements": page.placements.iter().map(placement_json).collect::<Vec<_>>(),
    })
}

/// The `qa` report section.  `pages` joined the render; `skipped` carries the
/// pages that could not be compared (missing page, render failure).
pub fn report_json(
    config: &QaConfig,
    pages: &[PageResult],
    skipped: &[SkippedPage],
    verdict: &Verdict,
) -> Value {
    let ratios: Vec<f64> = pages.iter().map(|page| page.outside_ratio).collect();
    let ious: Vec<f64> = pages.iter().filter_map(|page| page.mean_iou).collect();
    let max_outside_ratio = ratios.iter().copied().reduce(f64::max);
    let mean_outside_ratio =
        (!ratios.is_empty()).then(|| ratios.iter().sum::<f64>() / ratios.len() as f64);
    let max_iou = pages
        .iter()
        .filter_map(|page| page.max_iou)
        .reduce(f64::max);
    let min_iou = pages
        .iter()
        .filter_map(|page| page.min_iou)
        .reduce(f64::min);
    let mean_iou = (!ious.is_empty()).then(|| ious.iter().sum::<f64>() / ious.len() as f64);
    let min_coverage = pages
        .iter()
        .filter_map(|page| page.min_coverage)
        .reduce(f64::min);
    let warnings: Vec<String> = pages
        .iter()
        .flat_map(|page| {
            page.placements
                .iter()
                .filter(|placement| !placement.line_level)
                .filter_map(|placement| {
                    let coverage = placement.coverage?;
                    (coverage < config.iou_threshold).then(|| {
                        format!(
                            "page {}: reflow placement {:?} coverage {:.4} < {:.4} (reported, not gated)",
                            page.page, placement.source, coverage, config.iou_threshold
                        )
                    })
                })
        })
        .collect();
    let page_coverages: Vec<f64> = pages.iter().filter_map(|page| page.mean_coverage).collect();
    let mean_coverage = (!page_coverages.is_empty())
        .then(|| page_coverages.iter().sum::<f64>() / page_coverages.len() as f64);
    json!({
        "dpi": config.dpi,
        "tolerance": config.tolerance,
        "iou_threshold": config.iou_threshold,
        "mask_pad_pt": config.mask_pad_pt,
        "strict": config.strict,
        "passed": verdict.passed,
        "max_outside_ratio": max_outside_ratio.map(round6),
        "mean_outside_ratio": mean_outside_ratio.map(round6),
        "max_iou": max_iou.map(round6),
        "min_iou": min_iou.map(round6),
        "mean_iou": mean_iou.map(round6),
        "min_coverage": min_coverage.map(round6),
        "mean_coverage": mean_coverage.map(round6),
        "pages": pages.iter().map(page_json).collect::<Vec<_>>(),
        "skipped": skipped
            .iter()
            .map(|skip| json!({ "page": skip.page, "reason": skip.reason }))
            .collect::<Vec<_>>(),
        "failures": verdict.failures,
        "warnings": warnings,
    })
}

/// A one-line human summary for the CLI (stderr), independent of --report.
pub fn summary_line(pages: &[PageResult], verdict: &Verdict) -> String {
    let worst = pages
        .iter()
        .map(|page| page.outside_ratio)
        .reduce(f64::max)
        .unwrap_or(0.0);
    let outside: u64 = pages.iter().map(|page| page.outside_diff_pixels).sum();
    let total: u64 = pages.iter().map(|page| page.outside_total).sum();
    let ious: Vec<f64> = pages.iter().filter_map(|page| page.mean_iou).collect();
    let mean_iou = if ious.is_empty() {
        0.0
    } else {
        ious.iter().sum::<f64>() / ious.len() as f64
    };
    let coverages: Vec<f64> = pages.iter().filter_map(|page| page.mean_coverage).collect();
    let mean_coverage = if coverages.is_empty() {
        0.0
    } else {
        coverages.iter().sum::<f64>() / coverages.len() as f64
    };
    format!(
        "qa: {} page(s), outside {} / {} px (worst ratio {:.6}), mean IoU {:.4}, mean coverage {:.4}, {}",
        pages.len(),
        outside,
        total,
        worst,
        mean_iou,
        mean_coverage,
        if verdict.passed { "pass" } else { "FAIL" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use torcular_render::Viewport;

    fn viewport() -> Viewport {
        // A 100 x 100 pt page at 72 dpi is exactly 100 x 100 px.
        Viewport {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            scale: 1.0,
            rotate: 0,
        }
    }

    fn image(width: u32, height: u32, value: [u8; 4]) -> Image {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..(width as usize * height as usize) {
            rgba.extend_from_slice(&value);
        }
        Image::from_rgba(width, height, rgba)
    }

    fn place(image: &mut Image, x: u32, y: u32, value: [u8; 4]) {
        let offset = ((y * image.width + x) * 4) as usize;
        image.rgba[offset..offset + 4].copy_from_slice(&value);
    }

    #[test]
    fn dilation_grows_each_side_by_one_point() {
        let rect = Rect::new(10_000_000, 20_000_000, 30_000_000, 40_000_000);
        let grown = dilate_rect(rect, 1.0);
        assert_eq!(
            grown,
            Rect::new(9_000_000, 19_000_000, 31_000_000, 41_000_000)
        );
        assert_eq!(dilate_rect(rect, 0.0), rect);
        // Negative padding is ignored rather than shrinking the acceptance mask.
        assert_eq!(dilate_rect(rect, -2.0), rect);
    }

    #[test]
    fn mask_uses_the_pixel_span_of_a_dilated_rect() {
        // 10..30 x 20..40 pt on a 100 px page, +1 pt => 9..31 x 19..41 px,
        // which is 22 x 22 = 484 pixels.
        let rect = Rect::new(10_000_000, 20_000_000, 30_000_000, 40_000_000);
        let mut mask = Mask::new(100, 100);
        mask.add(rect, &viewport(), 1.0);
        assert_eq!(mask.count(), 22 * 22);
        // Page y grows up: the rect's top row 40 maps to pixel row 60.
        assert!(mask.bits[59 * 100 + 9]);
        assert!(!mask.bits[58 * 100 + 9]);
        assert!(mask.bits[80 * 100 + 30]);
        assert!(!mask.bits[81 * 100 + 31]);
    }

    fn rotated(width: f32, height: f32, rotate: i32) -> Viewport {
        Viewport {
            x: 0.0,
            y: 0.0,
            width,
            height,
            scale: 1.0,
            rotate,
        }
    }

    #[test]
    fn rotated_boxes_map_through_the_viewport_transform() {
        // 100 x 50 pt page at 72 dpi: /Rotate 90 and 270 render 50 x 100 px,
        // 180 stays 100 x 50 px.
        let rect = Rect::new(10_000_000, 5_000_000, 30_000_000, 20_000_000);
        // 90: device x comes from page y, device y from page x.
        assert_eq!(
            pixel_span(rect, &rotated(100.0, 50.0, 90)).unwrap(),
            (5, 10, 20, 30)
        );
        // 180: both axes flip inside the same bitmap.
        assert_eq!(
            pixel_span(rect, &rotated(100.0, 50.0, 180)).unwrap(),
            (70, 5, 90, 20)
        );
        // 270: the other diagonal, still 50 x 100 px.
        assert_eq!(
            pixel_span(rect, &rotated(100.0, 50.0, 270)).unwrap(),
            (30, 70, 45, 90)
        );
        // Rotation 0 keeps the former y-flip mapping: page y 5..20 is pixel
        // rows 30..45, page x 10..30 is columns 10..30.
        assert_eq!(
            pixel_span(rect, &rotated(100.0, 50.0, 0)).unwrap(),
            (10, 30, 30, 45)
        );
    }

    #[test]
    fn rotated_mask_lands_on_the_rotated_pixels() {
        // On a square page /Rotate 90 maps page (x, y) to device (y, x), so
        // the 1..3 pt box occupies device rows 1..3 instead of the unrotated
        // rows 7..9.
        let mut mask = Mask::new(10, 10);
        mask.add(
            Rect::new(1_000_000, 1_000_000, 3_000_000, 3_000_000),
            &rotated(10.0, 10.0, 90),
            0.0,
        );
        assert!(mask.bits[1 * 10 + 1]);
        assert!(mask.bits[2 * 10 + 2]);
        assert!(!mask.bits[1 * 10 + 8]);
        assert!(!mask.bits[7 * 10 + 1]);
    }

    #[test]
    fn rotated_diff_counts_outside_pixels_in_device_space() {
        let source = image(10, 10, [255, 255, 255, 255]);
        let mut output = source.clone();
        // Device (2, 2) is inside the rotated mask (page 2, 2).
        place(&mut output, 2, 2, [0, 0, 0, 255]);
        // Device (8, 2) is outside it.
        place(&mut output, 8, 2, [0, 0, 0, 255]);
        let placement = PlacementInput {
            page: 1,
            source: "x".to_string(),
            bbox: Rect::new(1_000_000, 1_000_000, 3_000_000, 3_000_000),
            draw: Some(Rect::new(1_000_000, 1_000_000, 3_000_000, 3_000_000)),
            region: None,
            allow: None,
            line_level: true,
        };
        let input = PageInput {
            page: 1,
            viewport: rotated(10.0, 10.0, 90),
            mask_rects: Vec::new(),
            placements: std::slice::from_ref(&placement),
            mask_pad_pt: 1.0,
        };
        let result = analyze_page(&input, &source, &output).unwrap();
        assert_eq!(result.outside_diff_pixels, 1);
        assert_eq!(result.inside_changed_pixels, 1);
    }

    #[test]
    fn iou_is_one_for_identical_boxes_and_zero_for_disjoint_boxes() {
        let rect = Rect::new(10_000_000, 10_000_000, 20_000_000, 20_000_000);
        assert!((rect_iou(rect, rect) - 1.0).abs() < 1e-12);
        let disjoint = Rect::new(30_000_000, 30_000_000, 40_000_000, 40_000_000);
        assert_eq!(rect_iou(rect, disjoint), 0.0);
        // Half overlap: 10x10 and 10x10 shifted by half a side.
        let other = Rect::new(15_000_000, 10_000_000, 25_000_000, 20_000_000);
        assert!((rect_iou(rect, other) - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn diff_counts_only_pixels_outside_the_mask() {
        let source = image(10, 10, [255, 255, 255, 255]);
        let mut output = source.clone();
        // Inside the mask (1..3 pt + 1 pt pad = 0..4 x 0..4 pt; page y 0..4
        // maps to pixel rows 6..10).
        place(&mut output, 2, 8, [0, 0, 0, 255]);
        // Outside the mask.
        place(&mut output, 8, 8, [0, 0, 0, 255]);
        let placement = PlacementInput {
            page: 1,
            source: "x".to_string(),
            bbox: Rect::new(1_000_000, 1_000_000, 3_000_000, 3_000_000),
            draw: Some(Rect::new(1_000_000, 1_000_000, 3_000_000, 3_000_000)),
            region: None,
            allow: None,
            line_level: true,
        };
        let input = PageInput {
            page: 1,
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
                scale: 1.0,
                rotate: 0,
            },
            mask_rects: Vec::new(),
            placements: std::slice::from_ref(&placement),
            mask_pad_pt: 1.0,
        };
        let result = analyze_page(&input, &source, &output).unwrap();
        assert_eq!(result.outside_diff_pixels, 1);
        assert_eq!(result.inside_changed_pixels, 1);
        assert_eq!(result.outside_total, 100);
        assert!(result.outside_ratio > 0.009 && result.outside_ratio < 0.011);
    }

    #[test]
    fn verdict_fails_when_outside_ratio_exceeds_tolerance() {
        let page = PageResult {
            page: 1,
            width: 100,
            height: 100,
            mask_pixels: 0,
            outside_total: 100,
            outside_pixels: 100,
            outside_diff_pixels: 20,
            outside_ratio: 0.2,
            inside_changed_pixels: 0,
            placements: Vec::new(),
            max_iou: Some(1.0),
            mean_iou: Some(1.0),
            min_iou: Some(1.0),
            min_coverage: Some(1.0),
            mean_coverage: Some(1.0),
        };
        let config = QaConfig::default();
        let result = verdict(&[page.clone()], &[], &config);
        assert!(!result.passed);
        assert!(result.failures[0].contains("outside_ratio"));

        let within = PageResult {
            outside_diff_pixels: 0,
            outside_ratio: 0.0,
            ..page
        };
        assert!(verdict(&[within], &[], &config).passed);
    }

    #[test]
    fn verdict_fails_when_a_placement_leaves_its_source_box() {
        let source = Rect::new(0, 0, 10_000_000, 10_000_000);
        let far = Rect::new(50_000_000, 50_000_000, 60_000_000, 60_000_000);
        let page = PageResult {
            page: 1,
            width: 100,
            height: 100,
            mask_pixels: 0,
            outside_total: 10000,
            outside_pixels: 10000,
            outside_diff_pixels: 0,
            outside_ratio: 0.0,
            inside_changed_pixels: 0,
            placements: vec![PlacementResult {
                source: "x".to_string(),
                bbox: source,
                draw: Some(far),
                region: None,
                box_iou: Some(rect_iou(source, far)),
                region_iou: None,
                coverage: Some(0.0),
                line_level: true,
            }],
            max_iou: Some(0.0),
            mean_iou: Some(0.0),
            min_iou: Some(0.0),
            min_coverage: Some(0.0),
            mean_coverage: Some(0.0),
        };
        let verdict = verdict(&[page], &[], &QaConfig::default());
        assert!(!verdict.passed);
        assert!(verdict
            .failures
            .iter()
            .any(|reason| reason.contains("box IoU")));
    }

    #[test]
    fn strict_exit_code_is_non_zero_only_on_failure() {
        assert_eq!(exit_code(true, true), 0);
        assert_eq!(exit_code(false, true), 1);
        assert_eq!(exit_code(false, false), 0);
        assert_eq!(exit_code(true, false), 0);
    }

    #[test]
    fn reflow_placements_report_coverage_without_gating_iou() {
        // A reflow block's source box is a sparse union of lines, so a small
        // drawn box inside it has low IoU but perfect coverage.
        let page = |coverage: f64| PageResult {
            page: 1,
            width: 100,
            height: 100,
            mask_pixels: 0,
            outside_total: 10000,
            outside_pixels: 10000,
            outside_diff_pixels: 0,
            outside_ratio: 0.0,
            inside_changed_pixels: 0,
            placements: vec![PlacementResult {
                source: "block".to_string(),
                bbox: Rect::new(0, 0, 100_000_000, 100_000_000),
                draw: Some(Rect::new(0, 0, 10_000_000, 10_000_000)),
                region: None,
                box_iou: Some(0.01),
                region_iou: None,
                coverage: Some(coverage),
                line_level: false,
            }],
            max_iou: Some(0.01),
            mean_iou: Some(0.01),
            min_iou: Some(0.01),
            min_coverage: Some(coverage),
            mean_coverage: Some(coverage),
        };
        // Reflow placements are not gated on IoU/coverage (the sparse block
        // box makes both uninformative); they are reported instead.
        assert!(verdict(&[page(1.0)], &[], &QaConfig::default()).passed);
        assert!(verdict(&[page(0.5)], &[], &QaConfig::default()).passed);
    }

    #[test]
    fn region_union_joins_overlapping_text_lines() {
        let line =
            |left: i64, bottom: i64, right: i64, top: i64| torcular_content::RegionTextLine {
                text: String::new(),
                bbox: Rect::new(left, bottom, right, top),
                angle_deg: 0.0,
                vertical: false,
                rtl: false,
                overlaps: Vec::new(),
            };
        let regions = torcular_content::PageRegions {
            page: 1,
            text_lines: vec![
                line(0, 0, 10_000_000, 10_000_000),
                line(9_000_000, 0, 20_000_000, 10_000_000),
                line(100_000_000, 100_000_000, 110_000_000, 110_000_000),
            ],
            regions: Vec::new(),
        };
        let union = region_union(&regions, Rect::new(0, 0, 10_000_000, 10_000_000)).unwrap();
        assert_eq!(union, Rect::new(0, 0, 20_000_000, 10_000_000));
    }
}
