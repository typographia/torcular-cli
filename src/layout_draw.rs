//! CPU drawing of layout boxes onto a rendered page.
//!
//! The inference execution provider never affects this module: it receives
//! the rendered RGBA buffer and page-space regions and paints class-coloured
//! outlines.  PNG encoding is left to `torcular_render::encode_png`.

use std::fmt;

use crate::layout_decoder::Region;
use crate::layout_svg::class_rgb;

const STROKE_PIXELS: i64 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawError {
    BufferLength { expected: usize, actual: usize },
}

impl fmt::Display for DrawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferLength { expected, actual } => {
                write!(f, "RGBA buffer needs {expected} bytes, got {actual}")
            }
        }
    }
}

impl std::error::Error for DrawError {}

/// Draws a rectangular outline for each region.  Coordinates are page-space
/// points; `dpi` converts them to the rendered pixel grid.
pub fn draw_regions(
    width: u32,
    height: u32,
    rgba: &mut [u8],
    regions: &[Region],
    dpi: f32,
) -> Result<(), DrawError> {
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(DrawError::BufferLength {
            expected,
            actual: rgba.len(),
        });
    }
    let pixels_per_point = f64::from(dpi) / 72.0;
    for region in regions {
        let (red, green, blue) = class_rgb(&region.class);
        let left = (region.x0 * pixels_per_point).round() as i64;
        let top = (region.y0 * pixels_per_point).round() as i64;
        let right = (region.x1 * pixels_per_point).round() as i64;
        let bottom = (region.y1 * pixels_per_point).round() as i64;
        for offset in 0..STROKE_PIXELS {
            draw_hline(
                rgba,
                width,
                height,
                left,
                right,
                top + offset,
                red,
                green,
                blue,
            );
            draw_hline(
                rgba,
                width,
                height,
                left,
                right,
                bottom - offset,
                red,
                green,
                blue,
            );
            draw_vline(
                rgba,
                width,
                height,
                top,
                bottom,
                left + offset,
                red,
                green,
                blue,
            );
            draw_vline(
                rgba,
                width,
                height,
                top,
                bottom,
                right - offset,
                red,
                green,
                blue,
            );
        }
    }
    Ok(())
}

fn draw_hline(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    left: i64,
    right: i64,
    y: i64,
    red: u8,
    green: u8,
    blue: u8,
) {
    if y < 0 || y >= i64::from(height) {
        return;
    }
    let start = left.min(right).max(0);
    let end = left.max(right).min(i64::from(width) - 1);
    for x in start..=end {
        set_pixel(rgba, width, x, y, red, green, blue);
    }
}

fn draw_vline(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    top: i64,
    bottom: i64,
    x: i64,
    red: u8,
    green: u8,
    blue: u8,
) {
    if x < 0 || x >= i64::from(width) {
        return;
    }
    let start = top.min(bottom).max(0);
    let end = top.max(bottom).min(i64::from(height) - 1);
    for y in start..=end {
        set_pixel(rgba, width, x, y, red, green, blue);
    }
}

fn set_pixel(rgba: &mut [u8], width: u32, x: i64, y: i64, red: u8, green: u8, blue: u8) {
    let index = (y as usize * width as usize + x as usize) * 4;
    rgba[index] = red;
    rgba[index + 1] = green;
    rgba[index + 2] = blue;
    rgba[index + 3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
        Region {
            class: "text".to_string(),
            score: 0.9,
            x0,
            y0,
            x1,
            y1,
            read_order: 0,
            corners: None,
        }
    }

    #[test]
    fn draws_the_outline_on_the_pixel_grid() {
        let mut rgba = vec![255u8; 20 * 20 * 4];
        draw_regions(20, 20, &mut rgba, &[region(2.0, 2.0, 8.0, 8.0)], 72.0).unwrap();
        let pixel = |x: usize, y: usize| {
            let index = (y * 20 + x) * 4;
            (
                rgba[index],
                rgba[index + 1],
                rgba[index + 2],
                rgba[index + 3],
            )
        };
        let (red, green, blue) = class_rgb("text");
        assert_eq!(pixel(2, 2), (red, green, blue, 255));
        assert_eq!(pixel(8, 2), (red, green, blue, 255));
        assert_eq!(pixel(2, 8), (red, green, blue, 255));
        assert_eq!(pixel(5, 5), (255, 255, 255, 255));
    }

    #[test]
    fn rejects_a_wrong_buffer_length() {
        assert_eq!(
            draw_regions(2, 2, &mut [0u8; 8], &[], 72.0),
            Err(DrawError::BufferLength {
                expected: 16,
                actual: 8
            })
        );
    }
}
