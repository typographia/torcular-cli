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

#[test]
fn translate_dual_runs_tex_formula_gate_and_embeds_png() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).expect("target tmp");
    let analysis = dir.join("formula-analysis.json");
    std::fs::write(
        &analysis,
        r#"{
  "pages": [
    {"page": 1, "regions": [
      {"label": "display_formula", "bbox": [50, 100, 200, 160], "order": 0,
       "latex": "E = mc^2",
       "lines": [{"bbox": [50, 100, 200, 160], "text": "E = mc^2"}]}
    ]}
  ]
}"#,
    )
    .expect("write formula analysis");
    let helper = dir.join("fake_tex_formula.py");
    std::fs::write(
        &helper,
        r#"import base64, pathlib, sys
args = sys.argv[1:]
out = pathlib.Path(args[args.index("--png") + 1])
if "--check" not in args or os.environ.get("FAIL_FORMULA"):
    sys.exit(1)
png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVQI12P4z8AAAAMBAQAY3Y2 xAAAAAElFTkSuQmCC".replace(" ", "")
out.write_bytes(base64.b64decode(png))
"#,
    )
    .expect("write fake helper");
    // `os` is only needed for the optional failure mutation; add import.
    let mut script = std::fs::read_to_string(&helper).unwrap();
    script.insert_str(0, "import os\n");
    std::fs::write(&helper, script).unwrap();
    let output_pdf = dir.join("formula-output.pdf");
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
        .arg("--tex-formula")
        .arg("--tex-formula-script")
        .arg(&helper)
        .arg("--mock")
        .arg("shift")
        .output()
        .expect("run torcular translate-dual");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("rendered 1 formula image"), "{stderr}");
    assert!(output_pdf.is_file(), "formula output was not written");
    let _ = std::fs::remove_file(&analysis);
    let _ = std::fs::remove_file(&helper);
    let _ = std::fs::remove_file(&output_pdf);
}

#[test]
fn translate_dual_rejects_a_formula_that_fails_the_tex_render_gate() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).expect("target tmp");
    let analysis = dir.join("formula-gate-fail.json");
    std::fs::write(
        &analysis,
        r#"{"pages":[{"page":1,"regions":[
          {"label":"display_formula","bbox":[50,100,200,160],"order":0,
           "latex":"bad \\\\frac","lines":[{"bbox":[50,100,200,160],"text":"bad"}]}
        ]}]}"#,
    )
    .expect("write formula analysis");
    let helper = dir.join("fake_tex_formula_fail.py");
    std::fs::write(
        &helper,
        "import sys\nif '--check' in sys.argv:\n    sys.exit(1)\n",
    )
    .expect("write failing helper");
    let output_pdf = dir.join("formula-gate-output.pdf");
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
        .arg("--tex-formula")
        .arg("--tex-formula-script")
        .arg(&helper)
        .arg("--mock")
        .arg("shift")
        .output()
        .expect("run torcular translate-dual");
    assert!(!result.status.success(), "failed formula render must not pass");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("failed TeX render gate"), "{stderr}");
    assert!(!output_pdf.exists(), "failed formula must not write output");
    let _ = std::fs::remove_file(&analysis);
    let _ = std::fs::remove_file(&helper);
}
