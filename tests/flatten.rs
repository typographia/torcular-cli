#![cfg(feature = "edit")]

use std::path::PathBuf;
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn minimal_pdf() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        b"BT 12 Tf 72 720 Td (flatten me) Tj ET".to_vec(),
    ));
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

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("torcular-flatten-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_torcular"))
        .args(args)
        .output()
        .expect("run torcular")
}

#[test]
fn flatten_burns_annotation_and_supports_incremental_prefix() {
    let dir = work_dir("roundtrip");
    let input = dir.join("in.pdf");
    let spec = dir.join("spec.json");
    let annotated = dir.join("annotated.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    std::fs::write(
        &spec,
        r#"{"annotations":[{"type":"highlight","page":1,"rects":[[50,650,250,670]],
            "color":[1,1,0],"opacity":0.4,"contents":"note"}]}"#,
    )
    .expect("spec");
    let result = run(&[
        "annotate".as_ref(),
        input.as_os_str(),
        "--json".as_ref(),
        spec.as_os_str(),
        "--out".as_ref(),
        annotated.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let original = std::fs::read(&annotated).expect("annotated");

    let output = dir.join("flattened.pdf");
    let result = run(&[
        "flatten".as_ref(),
        annotated.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--incremental".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("flatten JSON");
    assert_eq!(report["flattened"], 1, "{report}");
    assert_eq!(report["incremental"], true);
    let flattened = std::fs::read(&output).expect("flattened");
    assert_eq!(
        report["outputBytes"].as_u64().unwrap() as usize,
        flattened.len()
    );
    assert!(
        flattened.starts_with(&original),
        "incremental flatten must keep the input prefix"
    );

    let parsed = Document::load_mem(&flattened).expect("output parses");
    let page_id = *parsed.get_pages().get(&1).unwrap();
    let page = parsed.get_dictionary(page_id).unwrap();
    assert!(
        page.get(b"Annots").is_err()
            || page
                .get(b"Annots")
                .ok()
                .and_then(|value| value.as_array().ok())
                .is_some_and(Vec::is_empty)
    );
    let content = parsed.get_page_content(page_id);
    assert!(
        String::from_utf8_lossy(&content).contains("Do"),
        "flattened appearance must be painted"
    );
    assert!(String::from_utf8_lossy(&content).contains("flatten me"));
}

#[test]
fn flatten_pages_spec_selects_pages_and_rejects_out_of_range() {
    let dir = work_dir("pages");
    let input = dir.join("in.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    let missing = run(&["flatten".as_ref(), input.as_os_str()]);
    assert_eq!(missing.status.code(), Some(2));
    let bad = run(&[
        "flatten".as_ref(),
        input.as_os_str(),
        "--pages".as_ref(),
        "2".as_ref(),
        "--out".as_ref(),
        dir.join("out.pdf").as_os_str(),
    ]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("out of range"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
}
