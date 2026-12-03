use std::path::PathBuf;
use std::process::Command;

fn manifest(path: &std::path::Path) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("manifest")
        .arg(path)
        .arg("--json")
        .output()
        .expect("run torcular manifest");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn manifest_is_stable_and_hashes_every_page() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let first = manifest(&fixture);
    let second = manifest(&fixture);
    assert_eq!(first, second);
    let report: serde_json::Value = serde_json::from_slice(&first).expect("manifest JSON");
    assert_eq!(report["pages"].as_array().unwrap().len(), 1);
    assert_eq!(report["rootSha256"].as_str().unwrap().len(), 64);
    assert_eq!(report["fileSha256"].as_str().unwrap().len(), 64);
    assert_eq!(report["bytes"], 328400);
}
