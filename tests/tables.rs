use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf")
}

#[test]
fn tables_json_csv_and_markdown_include_grid_cells() {
    let json = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(fixture())
        .arg("--json")
        .output()
        .expect("run tables --json");
    assert!(json.status.success(), "{}", String::from_utf8_lossy(&json.stderr));
    let payload: serde_json::Value = serde_json::from_slice(&json.stdout).expect("tables JSON");
    let cells = &payload["pages"][0]["tables"][0]["grid"]["cells"];
    assert!(cells.is_array(), "{payload}");
    assert!(cells.to_string().contains("code postal"), "{cells}");
    assert!(cells.as_array().unwrap().len() >= 2);

    let csv = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(fixture())
        .arg("--csv")
        .output()
        .expect("run tables --csv");
    assert!(csv.status.success());
    let text = String::from_utf8_lossy(&csv.stdout);
    assert!(text.contains("code postal"), "{text}");
    assert!(text.contains(','));

    let markdown = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(fixture())
        .arg("--markdown")
        .output()
        .expect("run tables --markdown");
    assert!(markdown.status.success());
    let text = String::from_utf8_lossy(&markdown.stdout);
    assert!(text.contains("| --- |"), "{text}");
    assert!(text.contains("Table (page 1)"), "{text}");

    let conflict = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(fixture())
        .arg("--csv")
        .arg("--json")
        .output()
        .expect("run tables with conflicting formats");
    assert_eq!(conflict.status.code(), Some(2));
}

#[test]
fn text_markdown_outputs_tables_and_rejects_mode_conflicts() {
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixture())
        .arg("--markdown")
        .output()
        .expect("run text --markdown");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let markdown = String::from_utf8_lossy(&output.stdout);
    assert!(markdown.contains("| --- |"), "{markdown}");
    assert!(markdown.contains("code postal"), "{markdown}");
    let conflict = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixture())
        .arg("--markdown")
        .arg("--json")
        .output()
        .expect("run text --markdown --json");
    assert_eq!(conflict.status.code(), Some(2));
}
