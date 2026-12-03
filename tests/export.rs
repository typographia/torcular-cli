use std::path::PathBuf;
use std::process::Command;

#[test]
fn exports_selected_pages_as_png() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-export-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("export")
        .arg(&fixture)
        .arg("--out")
        .arg(&dir)
        .arg("--dpi")
        .arg("72")
        .arg("--pages")
        .arg("1")
        .output()
        .expect("run torcular export");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let png = std::fs::read(dir.join("a11y_160f-1.png")).expect("exported png");
    assert!(png.starts_with(b"\x89PNG"), "not a PNG");
    assert!(png.len() > 1024);
}
