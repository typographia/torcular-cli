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

#[test]
fn html_report_lists_score_issues_and_tree() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-a11y-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let report = dir.join("report.html");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("a11y")
        .arg(&fixture)
        .arg("--html")
        .arg(&report)
        .output()
        .expect("run torcular a11y --html");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let html = std::fs::read_to_string(&report).expect("html report");
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(html.contains("<h1>Accessibility report</h1>"));
    assert!(html.contains("Score</th>"));
    assert!(html.contains("Structure tree"));
    assert!(html.contains("Document"), "{html}");
    assert!(html.contains("a11y."), "fixture should have static issues: {html}");
    let strict = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("a11y")
        .arg(&fixture)
        .arg("--html")
        .arg(dir.join("strict.html"))
        .arg("--strict")
        .output()
        .expect("run torcular a11y --html --strict");
    assert_eq!(strict.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}
