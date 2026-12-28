use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-web/tests/fixtures")
        .join(name)
}

#[test]
fn inspect_look_reports_per_page_text_and_image_triage() {
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("inspect")
        .arg(fixture("basicapi.pdf"))
        .arg("--look")
        .arg("--json")
        .output()
        .expect("run torcular inspect --look --json");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(payload["pageCount"], 3);
    assert_eq!(payload["version"], "1.6");
    assert_eq!(payload["title"], "Basic API Test");
    assert_eq!(payload["tagged"], false);
    assert_eq!(payload["xfa"], false);
    assert_eq!(payload["look"]["scannedPages"], 0);
    let pages = payload["look"]["pages"].as_array().expect("pages");
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0]["page"], 1);
    assert!(pages[0]["textChars"].as_u64().unwrap() > 100);
    assert!(pages[0].get("images").is_some());
    assert_eq!(pages[0]["scanLikely"], false);

    let plain = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("inspect")
        .arg(fixture("basicapi.pdf"))
        .arg("--look")
        .output()
        .expect("run torcular inspect --look");
    assert!(plain.status.success());
    let text = String::from_utf8_lossy(&plain.stdout);
    assert!(text.contains("pages: 3"), "{text}");
    assert!(text.contains("scanned pages: 0/3"), "{text}");

    let tagged = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("inspect")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/a11y_160f.pdf"))
        .arg("--json")
        .output()
        .expect("run torcular inspect tagged");
    assert!(tagged.status.success());
    let tagged: serde_json::Value = serde_json::from_slice(&tagged.stdout).expect("JSON");
    assert_eq!(tagged["tagged"], true);
    assert!(tagged["look"].is_null());

    let missing = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("inspect")
        .output()
        .expect("run torcular inspect without file");
    assert_eq!(missing.status.code(), Some(2));
    let missing_file = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("inspect")
        .arg("/nonexistent.pdf")
        .output()
        .expect("run torcular inspect nonexistent");
    assert_eq!(missing_file.status.code(), Some(1));
}
