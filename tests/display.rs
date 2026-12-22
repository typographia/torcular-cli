use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf")
}

#[test]
fn display_dump_is_deterministic_and_structured() {
    let path = fixture();
    let hash = |args: &[&str]| {
        let run = Command::new(env!("CARGO_BIN_EXE_torcular"))
            .arg("display")
            .arg(&path)
            .args(args)
            .output()
            .expect("run torcular display");
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8_lossy(&run.stdout).into_owned()
    };

    let first = hash(&["--hash"]);
    let second = hash(&["--hash"]);
    assert_eq!(first, second, "hash must be stable");
    assert_eq!(first.trim().len(), 16, "hash is 64-bit hex: {first:?}");

    let json = hash(&["--json"]);
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("dump is JSON");
    assert_eq!(parsed["schema"], "torcular.display.v1");
    assert_eq!(parsed["hash"].as_str().unwrap().trim(), first.trim());
    let ops = parsed["ops"].as_array().expect("ops array");
    assert!(!ops.is_empty());
    assert!(ops.iter().any(|op| op["kind"] == "Glyph"));

    let stats = hash(&["--stats"]);
    assert!(stats.contains("Glyph "), "{stats}");
    assert!(stats.contains("bytes "), "{stats}");

    let text = hash(&["--depth", "1"]);
    assert!(text.lines().all(|line| line.starts_with('#')), "{text}");
}
