use std::path::{Path, PathBuf};
use std::process::Command;

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn image_pdf(path: &Path) {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let image_id = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 3,
            "Height" => 2,
            "BitsPerComponent" => 8,
            "ColorSpace" => "DeviceRGB",
        },
        vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0, 0, 255, 255, 255, 0, 255],
    ));
    let resources_id = document.add_object(dictionary! {
        "XObject" => dictionary! { "Im1" => image_id },
    });
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        b"q 30 0 0 20 0 0 cm /Im1 Do Q".to_vec(),
    ));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    document.save(path).expect("write fixture");
}

#[test]
fn extracts_image_xobjects_as_png() {
    let dir = std::env::temp_dir().join(format!("torcular-images-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create output dir");
    let fixture = dir.join("image.pdf");
    image_pdf(&fixture);

    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("images")
        .arg(&fixture)
        .arg("--out")
        .arg(&dir)
        .arg("--pages")
        .arg("1")
        .arg("--format")
        .arg("png")
        .output()
        .expect("run torcular images");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");

    let png_path = dir.join("image-1-1-Im1.png");
    let bytes = std::fs::read(&png_path).expect("extracted png");
    assert!(bytes.starts_with(b"\x89PNG"), "not a PNG");
    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
    let reader = decoder.read_info().expect("png info");
    assert_eq!((reader.info().width, reader.info().height), (3, 2));
}

#[test]
fn raw_format_keeps_the_stored_payload_extension() {
    let dir = std::env::temp_dir().join(format!("torcular-images-raw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create output dir");
    let fixture = dir.join("image.pdf");
    image_pdf(&fixture);

    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("images")
        .arg(&fixture)
        .arg("--out")
        .arg(&dir)
        .arg("--format")
        .arg("raw")
        .output()
        .expect("run torcular images --format raw");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let raw = dir.join("image-1-1-Im1.bin");
    assert_eq!(
        std::fs::read(&raw).expect("raw payload").len(),
        18,
        "{:?}",
        PathBuf::from(&raw)
    );
}

/// The codec moved out of `torcular-content` (which must not depend on the
/// rasteriser), so pixel-exact decoding is asserted here, at the layer that
/// owns the codec.
#[test]
fn the_cpu_rasterizer_decodes_the_extracted_pixels() {
    let dir = std::env::temp_dir().join(format!("torcular-images-codec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create output dir");
    let fixture = dir.join("image.pdf");
    image_pdf(&fixture);

    let document = Document::load(&fixture).expect("load fixture");
    let images = torcular_content::page_images(&document, 1, &torcular_render::CpuImageRasterizer)
        .expect("walk images");
    assert_eq!(images.len(), 1);
    let pixels = images[0].pixel_data.as_deref().expect("decoded pixels");
    assert_eq!(
        pixels,
        [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255, 0, 255, 255, 255,
            255, 0, 255, 255
        ]
    );
}