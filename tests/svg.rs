use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf")
}

fn decode_png(bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("png info");
    let mut buffer = vec![0; reader.output_buffer_size().expect("png buffer size")];
    let info = reader.next_frame(&mut buffer).expect("png frame");
    let mut rgba = Vec::with_capacity((info.width * info.height * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(&buffer[..info.buffer_size()]),
        png::ColorType::Rgb => {
            for chunk in buffer[..info.buffer_size()].chunks_exact(3) {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
        }
        other => panic!("unexpected png colour type {other:?}"),
    }
    (info.width as usize, info.height as usize, rgba)
}

/// Ink pixels: anything visibly darker than paper.
fn ink(rgba: &[u8], width: usize, height: usize) -> (Vec<bool>, [i32; 4], usize) {
    let mut mask = vec![false; width * height];
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, -1, -1);
    let mut count = 0;
    for y in 0..height {
        for x in 0..width {
            let offset = (y * width + x) * 4;
            let alpha = rgba[offset + 3];
            if alpha < 8 {
                continue;
            }
            let luma = (u32::from(rgba[offset])
                + u32::from(rgba[offset + 1])
                + u32::from(rgba[offset + 2]))
                / 3;
            if luma < 240 {
                mask[y * width + x] = true;
                count += 1;
                x0 = x0.min(x as i32);
                y0 = y0.min(y as i32);
                x1 = x1.max(x as i32);
                y1 = y1.max(y as i32);
            }
        }
    }
    (mask, [x0, y0, x1, y1], count)
}

#[test]
fn svg_export_matches_the_cpu_raster() {
    let dir = std::env::temp_dir().join(format!("torcular-svg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
            .arg("export")
            .arg(fixture())
            .args(args)
            .arg("--out")
            .arg(&dir)
            .arg("--pages")
            .arg("1")
            .output()
            .expect("run torcular export");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    run(&["--dpi", "72"]);
    let warnings = run(&["--svg"]);

    let stem = fixture()
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let png_bytes = std::fs::read(dir.join(format!("{stem}-1.png"))).expect("png export");
    let svg_text = std::fs::read_to_string(dir.join(format!("{stem}-1.svg"))).expect("svg export");
    assert!(svg_text.contains("<svg"), "root element");
    assert!(svg_text.contains("<path"), "paths are exported");
    assert!(svg_text.contains("<image"), "images are exported");
    assert!(warnings.is_empty(), "export warnings: {warnings}");

    let (width, height, cpu) = decode_png(&png_bytes);
    let tree = usvg::Tree::from_str(&svg_text, &usvg::Options::default()).expect("svg parses");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width as u32, height as u32).expect("pixmap");
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let svg = pixmap.data();

    let (cpu_mask, cpu_bbox, cpu_count) = ink(&cpu, width, height);
    let (svg_mask, svg_bbox, svg_count) = ink(svg, width, height);
    assert!(
        cpu_count > 1000 && svg_count > 1000,
        "both rasters have ink"
    );

    for edge in 0..4 {
        let delta = (cpu_bbox[edge] - svg_bbox[edge]).abs();
        assert!(
            delta <= 4,
            "ink bbox edge {edge} differs by {delta}px: cpu {cpu_bbox:?} svg {svg_bbox:?}"
        );
    }
    // Both rasterisers antialias differently and the CPU path snaps glyph
    // origins to the pixel grid (pdfium AdjustGlyphSpace), so compare at a
    // coarse scale: 4x4 box-filtered luma, which averages hinting away.
    let luma = |rgba: &[u8]| {
        let mut out = Vec::with_capacity(width * height);
        for index in 0..width * height {
            let offset = index * 4;
            let alpha = u32::from(rgba[offset + 3]);
            let value = (u32::from(rgba[offset])
                + u32::from(rgba[offset + 1])
                + u32::from(rgba[offset + 2]))
                / 3;
            // Composite on white.
            out.push(((value * alpha + 255 * (255 - alpha)) / 255) as f32);
        }
        out
    };
    let coarse = |values: &[f32]| {
        let step = 4usize;
        let mut out = Vec::new();
        for y in (0..height - step).step_by(step) {
            for x in (0..width - step).step_by(step) {
                let mut sum = 0.0;
                for dy in 0..step {
                    for dx in 0..step {
                        sum += values[(y + dy) * width + x + dx];
                    }
                }
                out.push(sum / (step * step) as f32);
            }
        }
        out
    };
    let a = coarse(&luma(&cpu));
    let b = coarse(&luma(svg));
    assert_eq!(a.len(), b.len());
    let mut diff = 0.0;
    let (mut mean_a, mut mean_b) = (0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(&b) {
        diff += (x - y).abs();
        mean_a += x;
        mean_b += y;
    }
    let count = a.len() as f32;
    let mean_diff = diff / count;
    mean_a /= count;
    mean_b /= count;
    let mut cov = 0.0f32;
    let (mut var_a, mut var_b) = (0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(&b) {
        let dx = x - mean_a;
        let dy = y - mean_b;
        cov += dx * dy;
        var_a += dx * dx;
        var_b += dy * dy;
    }
    let corr = cov / (var_a.sqrt() * var_b.sqrt()).max(1.0);
    assert!(
        mean_diff < 12.0,
        "coarse luma difference {mean_diff:.1}/255 ({cpu_count} vs {svg_count} ink pixels)"
    );
    assert!(corr > 0.75, "coarse luma correlation {corr:.3}");
}
