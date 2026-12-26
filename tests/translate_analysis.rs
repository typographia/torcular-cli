//! End-to-end coverage for the portable layout analysis input.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn translate_dual_accepts_raw_layout_detect_json() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).expect("target tmp");
    let analysis = dir.join("detector-analysis.json");
    std::fs::write(
        &analysis,
        r#"{
  "pages": [
    {"page": 1, "width": 300.0, "height": 200.0, "regions": [
      {"class": "paragraph_title", "score": 0.9, "x0": 10.0, "y0": 10.0, "x1": 100.0, "y1": 40.0, "read_order": 0}
    ]},
    {"page": 2, "width": 300.0, "height": 200.0, "regions": []}
  ]
}"#,
    )
    .expect("write detector analysis");
    let output_pdf = dir.join("tricky-detector.pdf");
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../torcular-content/data/fonts/LiberationSans-Regular.ttf"
    );
    let result = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("translate-dual")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tricky.pdf"
        ))
        .arg(&output_pdf)
        .arg("--font")
        .arg(font)
        .arg("--analysis")
        .arg(&analysis)
        .arg("--mock")
        .arg("shift")
        .output()
        .expect("run torcular translate-dual");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = String::from_utf8_lossy(&result.stdout);
    assert!(report.contains("\"translated\": 2"), "{report}");
    assert!(output_pdf.is_file(), "translated PDF was not written");
    let _ = std::fs::remove_file(&analysis);
    let _ = std::fs::remove_file(&output_pdf);
}
