//! Hand-written SVG for layout regions.
//!
//! A page is emitted as one `<rect>` plus one `<text>` per region.  Drawing
//! is independent of the inference execution provider: this module only sees
//! page-space points and class names.

use std::path::{Path, PathBuf};

use crate::layout_decoder::Region;

const PALETTE: [(u8, u8, u8); 14] = [
    (214, 48, 49),
    (0, 118, 190),
    (45, 125, 70),
    (186, 104, 200),
    (230, 126, 34),
    (22, 160, 133),
    (137, 101, 54),
    (52, 73, 94),
    (192, 57, 43),
    (39, 174, 96),
    (142, 68, 173),
    (41, 128, 185),
    (211, 84, 0),
    (96, 125, 139),
];

/// A stable colour per class name (no dependency on region order).
pub fn class_rgb(class: &str) -> (u8, u8, u8) {
    let mut hash = 2_166_136_261u32;
    for byte in class.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    PALETTE[(hash as usize) % PALETTE.len()]
}

pub fn class_hex(class: &str) -> String {
    let (red, green, blue) = class_rgb(class);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Emits the SVG document.  Coordinates are page-space points with a
/// top-left origin, the same space as the JSON regions.
pub fn render_svg(width: f64, height: f64, regions: &[Region]) -> String {
    let mut svg = String::new();
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
        format_coord(width),
        format_coord(height),
        format_coord(width),
        format_coord(height),
    ));
    svg.push_str("  <g font-family=\"monospace\" font-size=\"9\" stroke-width=\"1\">\n");
    for region in regions {
        let colour = class_hex(&region.class);
        svg.push_str(&format!(
            "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\"/>\n",
            format_coord(region.x0),
            format_coord(region.y0),
            format_coord(region.x1 - region.x0),
            format_coord(region.y1 - region.y0),
            colour,
        ));
        svg.push_str(&format!(
            "    <text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>\n",
            format_coord(region.x0),
            format_coord((region.y0 - 2.0).max(8.0)),
            colour,
            escape_xml(&region.class),
        ));
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

/// `out.svg` for a single page; `out-2.svg` when several pages are written.
pub fn page_output_path(base: &str, page: u32, multi_page: bool) -> PathBuf {
    if !multi_page {
        return PathBuf::from(base);
    }
    let path = Path::new(base);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("out");
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("svg");
    let name = format!("{stem}-{page}.{extension}");
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

fn format_coord(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{value:.2}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        text = "0".to_string();
    }
    text
}

fn escape_xml(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(class: &str, x0: f64, y0: f64, x1: f64, y1: f64, order: i64) -> Region {
        Region {
            class: class.to_string(),
            score: 0.9,
            x0,
            y0,
            x1,
            y1,
            read_order: order,
            corners: None,
        }
    }

    #[test]
    fn writes_one_rect_per_region_with_class_names_and_coordinates() {
        let regions = vec![
            region("text", 10.0, 20.0, 40.0, 60.0, 1),
            region("table", 100.0, 200.0, 300.0, 400.0, 2),
        ];
        let svg = render_svg(612.0, 792.0, &regions);
        assert_eq!(svg.matches("<rect ").count(), 2);
        assert_eq!(svg.matches("<text ").count(), 2);
        assert!(svg.contains(">text</text>"));
        assert!(svg.contains(">table</text>"));
        assert!(svg.contains("x=\"10\" y=\"20\" width=\"30\" height=\"40\""));
        assert!(svg.contains("x=\"100\" y=\"200\" width=\"200\" height=\"200\""));
        assert!(svg.contains("viewBox=\"0 0 612 792\""));
    }

    #[test]
    fn multi_page_paths_insert_the_page_number_before_the_extension() {
        assert_eq!(
            page_output_path("out.svg", 2, true),
            PathBuf::from("out-2.svg")
        );
        assert_eq!(
            page_output_path("dir/out.png", 7, true),
            PathBuf::from("dir").join("out-7.png")
        );
        assert_eq!(
            page_output_path("out.svg", 2, false),
            PathBuf::from("out.svg")
        );
    }

    #[test]
    fn xml_text_is_escaped() {
        let regions = vec![region("a&b<c", 0.0, 0.0, 1.0, 1.0, 0)];
        let svg = render_svg(10.0, 10.0, &regions);
        assert!(svg.contains("a&amp;b&lt;c"));
    }
}
