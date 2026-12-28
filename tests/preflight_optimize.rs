#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn minimal_pdf() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(dictionary! {}, b"q Q".to_vec()));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => Object::Reference(content_id),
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
        "Pages" => Object::Reference(pages_id),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn heavy_pdf() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content = b"q 1 0 0 1 72 720 cm BT /F1 18 Tf (Hello optimize) Tj ET Q ".repeat(160);
    let content_id = document.add_object(Stream::new(dictionary! {}, content.clone()));
    let duplicate_id = document.add_object(Stream::new(dictionary! {}, content));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => dictionary! {
            "Font" => dictionary! {
                "F1" => dictionary! {
                    "Type" => "Font",
                    "Subtype" => "Type1",
                    "BaseFont" => "Helvetica",
                },
            },
        },
        "Contents" => Object::Array(vec![
            Object::Reference(content_id),
            Object::Reference(duplicate_id),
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
        "Pages" => Object::Reference(pages_id),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    for index in 0..5 {
        let payload = format!("unreachable stream {index} ").repeat(120).into_bytes();
        document.add_object(Stream::new(dictionary! {}, payload));
    }
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn image_pdf() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let (width, height) = (200u32, 120u32);
    let mut raw = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            raw.push((x * 255 / width) as u8);
            raw.push((y * 255 / height) as u8);
            raw.push(((x + y) % 256) as u8);
        }
    }
    let mut image = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(width),
            "Height" => i64::from(height),
            "ColorSpace" => Object::Name(b"DeviceRGB".to_vec().into()),
            "BitsPerComponent" => 8,
        },
        raw,
    );
    image.compress().expect("compress image");
    let image_id = document.add_object(image);
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        b"q 200 0 0 120 72 600 cm /Im1 Do Q".to_vec(),
    ));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => dictionary! {
            "XObject" => dictionary! { "Im1" => Object::Reference(image_id) },
        },
        "Contents" => Object::Reference(content_id),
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
        "Pages" => Object::Reference(pages_id),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "torcular-preflight-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write fixture");
    path
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_torcular"))
        .args(args)
        .output()
        .expect("run torcular")
}

#[test]
fn preflight_audit_reports_pass_and_json() {
    let dir = work_dir("audit");
    let input = write_fixture(&dir, "in.pdf", &minimal_pdf());
    let result = run(&[
        "preflight".as_ref(),
        input.as_os_str(),
        "--profile".as_ref(),
        "audit".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&result.stdout).expect("preflight JSON");
    assert_eq!(report["profile"], "audit");
    assert_eq!(report["status"], "pass");
    assert_eq!(report["pageCount"], 1);
    assert_eq!(report["errors"], 0);
    assert!(report["findings"].as_array().unwrap().is_empty());
}

#[test]
fn preflight_pdfa_profile_fails_missing_metadata_with_nonzero_exit() {
    let dir = work_dir("pdfa");
    let input = write_fixture(&dir, "in.pdf", &minimal_pdf());
    let result = run(&[
        "preflight".as_ref(),
        input.as_os_str(),
        "--profile".as_ref(),
        "pdfa-2".as_ref(),
        "--json".as_ref(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    let report: serde_json::Value =
        serde_json::from_slice(&result.stdout).expect("preflight JSON");
    assert_eq!(report["status"], "fail");
    let codes: Vec<&str> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|finding| finding["code"].as_str())
        .collect();
    assert!(codes.contains(&"pdfa.xmp-missing"), "{codes:?}");
    assert!(!result.stdout.is_empty());

    let plain = run(&[
        "preflight".as_ref(),
        input.as_os_str(),
        "--profile".as_ref(),
        "pdfa-2".as_ref(),
    ]);
    assert_eq!(plain.status.code(), Some(1));
    let text = String::from_utf8_lossy(&plain.stdout);
    assert!(text.contains("status: fail"), "{text}");
    assert!(text.contains("pdfa.xmp-missing"), "{text}");
}

#[test]
fn preflight_rejects_an_unknown_profile() {
    let dir = work_dir("bad-profile");
    let input = write_fixture(&dir, "in.pdf", &minimal_pdf());
    let result = run(&[
        "preflight".as_ref(),
        input.as_os_str(),
        "--profile".as_ref(),
        "nope".as_ref(),
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown profile"));
}

#[test]
fn optimize_compacts_json_and_reparses() {
    let dir = work_dir("optimize");
    let original = heavy_pdf();
    let input = write_fixture(&dir, "in.pdf", &original);
    let output = dir.join("out.pdf");
    let result = run(&[
        "optimize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("optimize JSON");
    assert_eq!(report["inputBytes"].as_u64().unwrap() as usize, original.len());
    assert!(!report["keptOriginal"].as_bool().unwrap());
    assert!(report["removedObjects"].as_u64().unwrap() >= 5);
    assert_eq!(report["deduplicatedObjects"], 1);
    assert!(report["compressedStreams"].as_u64().unwrap() >= 1);
    let optimized = std::fs::read(&output).expect("output bytes");
    assert_eq!(report["outputBytes"].as_u64().unwrap() as usize, optimized.len());
    assert!(optimized.len() < original.len());
    let parsed = Document::load_mem(&optimized).expect("output parses");
    assert_eq!(parsed.get_pages().len(), 1);
    let page_id = *parsed.get_pages().get(&1).unwrap();
    let content = parsed.get_page_content(page_id);
    assert!(content.windows(15).any(|window| window == b"Hello optimize)"));
}

#[test]
fn optimize_disable_flags_keep_report_zeroed() {
    let dir = work_dir("optimize-off");
    let original = heavy_pdf();
    let input = write_fixture(&dir, "in.pdf", &original);
    let output = dir.join("out.pdf");
    let result = run(&[
        "optimize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--no-gc".as_ref(),
        "--no-dedupe".as_ref(),
        "--no-compress".as_ref(),
        "--no-object-streams".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("optimize JSON");
    assert_eq!(report["removedObjects"], 0);
    assert_eq!(report["deduplicatedObjects"], 0);
    assert_eq!(report["compressedStreams"], 0);
    assert_eq!(report["objectStreams"], false);
    assert!(Document::load_mem(&std::fs::read(&output).unwrap()).is_ok());
}

#[test]
fn optimize_linearize_emits_a_linearized_pdf_with_hints() {
    let dir = work_dir("linearize");
    let original = heavy_pdf();
    let input = write_fixture(&dir, "in.pdf", &original);
    let output = dir.join("linear.pdf");
    let result = run(&[
        "optimize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--linearize".as_ref(),
        "--allow-growth".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("optimize JSON");
    assert_eq!(report["linearizedOutput"], true);
    assert_eq!(report["keptOriginal"], false);
    let bytes = std::fs::read(&output).expect("linearized bytes");
    let linearization = torcular_syntax::linearization(&bytes).expect("linearization hints");
    assert_eq!(linearization.page_count, 1);
    assert_eq!(linearization.file_length, bytes.len() as u64);
    assert!(!linearization.needed_ranges().is_empty());
    let parsed = Document::load_mem(&bytes).expect("linearized output parses");
    assert_eq!(parsed.get_pages().len(), 1);
    let page_id = *parsed.get_pages().get(&1).unwrap();
    let content = parsed.get_page_content(page_id);
    assert!(content.windows(15).any(|window| window == b"Hello optimize)"));
}

#[test]
fn optimize_preserves_rendered_pages_and_never_grows_a_real_pdf() {
    let dir = work_dir("render-gate");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tricky.pdf");
    let original = std::fs::read(&source).expect("tricky fixture");
    let input = write_fixture(&dir, "in.pdf", &original);
    let output = dir.join("out.pdf");
    let optimized = run(&[
        "optimize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        optimized.status.success(),
        "{}",
        String::from_utf8_lossy(&optimized.stderr)
    );
    let optimized_bytes = std::fs::read(&output).expect("optimized pdf");
    assert!(optimized_bytes.len() <= original.len());

    for page in 1..=2 {
        let before = dir.join(format!("before-{page}.png"));
        let after = dir.join(format!("after-{page}.png"));
        let render_before = run(&[
            "render".as_ref(),
            input.as_os_str(),
            page.to_string().as_ref(),
            "--out".as_ref(),
            before.as_os_str(),
        ]);
        let render_after = run(&[
            "render".as_ref(),
            output.as_os_str(),
            page.to_string().as_ref(),
            "--out".as_ref(),
            after.as_os_str(),
        ]);
        assert!(
            render_before.status.success() && render_after.status.success(),
            "render page {page} failed"
        );
        assert_eq!(
            std::fs::read(&before).unwrap(),
            std::fs::read(&after).unwrap(),
            "optimize changed rendered page {page}"
        );
    }
}

#[test]
fn optimize_recompresses_images_with_quality_and_size_cap() {
    let dir = work_dir("images");
    let original = image_pdf();
    let input = write_fixture(&dir, "in.pdf", &original);
    let output = dir.join("out.pdf");
    let result = run(&[
        "optimize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--images".as_ref(),
        "--image-quality".as_ref(),
        "60".as_ref(),
        "--max-image-dim".as_ref(),
        "100".as_ref(),
        "--allow-growth".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("optimize JSON");
    assert_eq!(report["imagesRecompressed"], 1, "{report}");
    let bytes = std::fs::read(&output).expect("output");
    let parsed = Document::load_mem(&bytes).expect("parses");
    let image = parsed
        .objects
        .values()
        .find_map(|object| object.as_stream().ok())
        .filter(|stream| {
            stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(|o| o.as_name().ok())
                == Some(b"Image")
        })
        .expect("image stream");
    assert_eq!(
        image.dict.get(b"Filter").unwrap().as_name().unwrap(),
        b"DCTDecode"
    );
    assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 100);
    assert_eq!(image.dict.get(b"Height").unwrap().as_i64().unwrap(), 60);
}
