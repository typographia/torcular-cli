use std::path::PathBuf;
use std::process::Command;

#[test]
fn reports_an_accessible_structure_tree_as_json() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("a11y")
        .arg(&fixture)
        .arg("--json")
        .output()
        .expect("run torcular a11y");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("accessibility JSON");
    assert_eq!(report["language"], "FR");
    assert_eq!(report["nodes"][0]["role"], "Document");
    assert!(!report["nodes"][0]["kids"].as_array().unwrap().is_empty());
    assert!(report["score"].as_u64().unwrap() <= 100);
    assert!(report["issues"].is_array());
    assert!(report.get("title").is_some());
}

#[test]
fn strict_mode_fails_on_a_fixture_with_issues() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("a11y")
        .arg(&fixture)
        .arg("--json")
        .arg("--strict")
        .output()
        .expect("run torcular a11y --strict");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    if report["issues"].as_array().unwrap().is_empty() {
        assert!(output.status.success());
    } else {
        assert_eq!(output.status.code(), Some(1));
    }
}
