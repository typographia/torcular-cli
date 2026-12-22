//! End-to-end TRICKY regression fixture.
//!
//! The PDF embeds the same Liberation Sans subset twice: page 1's family is
//! renamed to "cpop Test" (FreeType's hard-coded TRICKY list), page 2 keeps
//! "Liberation Sans".  The interpreter must take the FreeType hinted outline
//! on page 1 and skrifa's unhinted outline on page 2, so the two 100 pt "A"
//! renders differ.  Without the TRICKY branch both pages would be identical.

use std::path::PathBuf;
use std::process::Command;

fn render(page: u32, name: &str) -> Vec<u8> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).expect("target tmp");
    let out = dir.join(name);
    let status = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("render")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tricky.pdf"
        ))
        .arg(page.to_string())
        .arg("--out")
        .arg(&out)
        .arg("--dpi")
        .arg("72")
        .status()
        .expect("run torcular render");
    assert!(status.success(), "render page {page} failed");
    std::fs::read(&out).expect("rendered png")
}

#[test]
fn lazy_multipage_text_matches_the_eager_scan() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tricky.pdf");
    let run = |extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
            .arg("text")
            .arg(fixture)
            .arg("--pages")
            .arg("1-2")
            .args(extra)
            .output()
            .expect("run torcular text");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    assert_eq!(run(&[]), run(&["--eager"]));
}

#[test]
fn lazy_search_matches_the_eager_scan() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tricky.pdf");
    let run = |extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
            .arg("search")
            .arg(fixture)
            .arg("A")
            .arg("--pages")
            .arg("1-2")
            .args(extra)
            .output()
            .expect("run torcular search");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    assert_eq!(run(&[]), run(&["--eager"]));
}

#[test]
fn tricky_embedded_face_uses_hinted_outline() {
    let tricky = render(1, "tricky-page1.png");
    let plain = render(2, "tricky-page2.png");
    assert!(!tricky.is_empty() && !plain.is_empty());
    assert_ne!(
        tricky, plain,
        "TRICKY page must not render identically to the ordinary face"
    );
}
