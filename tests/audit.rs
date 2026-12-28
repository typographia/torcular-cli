use std::path::PathBuf;
use std::process::Command;

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn one_page(content: &str) -> PathBuf {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        content.as_bytes().to_vec(),
    ));
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = document.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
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
    });
    document.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "torcular-audit-test-{}-{}",
        std::process::id(),
        content.len()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.pdf");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn audit_finds_faux_redaction_and_fails() {
    let path = one_page("BT /F1 24 Tf 100 700 Td (SECRET DATA 123) Tj ET\n0 g\n100 688 220 32 re f\n");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("audit")
        .arg(&path)
        .output()
        .expect("run torcular audit");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(report["count"], 1);
    assert_eq!(report["findings"][0]["page"], 1);
    assert_eq!(report["findings"][0]["kind"], "covered-text");
    assert_eq!(report["findings"][0]["rect"], serde_json::json!([100.0, 72.0, 320.0, 104.0]));
    assert!(report["findings"][0]["covered_text"]
        .as_str()
        .unwrap()
        .contains("SECRET"));
}

#[test]
fn audit_clean_document_passes() {
    let path = one_page("BT /F1 24 Tf 100 700 Td (nothing hidden) Tj ET\n");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("audit")
        .arg(&path)
        .output()
        .expect("run torcular audit");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert!(output.status.success());
    assert_eq!(report["count"], 0);
}
