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

#[test]
fn text_jsonl_and_directory_batch_emit_one_record_per_line() {
    let basic = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-web/tests/fixtures/basicapi.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&basic)
        .arg("--jsonl")
        .output()
        .expect("run text --jsonl");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let lines = String::from_utf8_lossy(&output.stdout);
    let parsed: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).expect("json line"))
        .collect();
    assert!(!parsed.is_empty());
    assert!(parsed.iter().all(|record| record["file"].as_str() == Some(basic.to_str().unwrap())));
    assert!(parsed.iter().any(|record| record["text"].as_str() == Some("Table Of Content")));
    let dir = std::env::temp_dir().join(format!("torcular-batch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&basic, dir.join("a.pdf")).unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    std::fs::copy(&fixture, dir.join("b.pdf")).unwrap();
    let batch = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&dir)
        .arg("--jsonl")
        .output()
        .expect("run text DIR --jsonl");
    assert!(batch.status.success(), "{}", String::from_utf8_lossy(&batch.stderr));
    let lines = String::from_utf8_lossy(&batch.stdout);
    let files: std::collections::BTreeSet<String> = lines
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|record| record["file"].as_str().map(str::to_string))
        .collect();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().any(|path| path.ends_with("a.pdf")));
    assert!(files.iter().any(|path| path.ends_with("b.pdf")));
    let conflict = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&basic)
        .arg("--json")
        .arg("--jsonl")
        .output()
        .expect("run text --json --jsonl");
    assert_eq!(conflict.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_reads_pdf_bytes_from_stdin() {
    use std::io::Write as _;
    use std::process::Stdio;
    let basic = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-web/tests/fixtures/basicapi.pdf");
    let bytes = std::fs::read(&basic).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg("-")
        .arg("--jsonl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn torcular text -");
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let output = child.wait_with_output().expect("wait torcular text -");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let lines = String::from_utf8_lossy(&output.stdout);
    let parsed: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).expect("json line"))
        .collect();
    assert!(!parsed.is_empty());
    assert!(parsed.iter().all(|record| record["file"] == "<stdin>"));
    assert!(parsed.iter().any(|record| record["text"].as_str() == Some("Table Of Content")));
    let markdown = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg("-")
        .arg("--markdown")
        .stdin(Stdio::null())
        .output()
        .expect("run text - --markdown");
    assert_eq!(markdown.status.code(), Some(2));
}

#[test]
fn text_directory_jsonl_supports_parallel_jobs() {
    let basic = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-web/tests/fixtures/basicapi.pdf");
    let tagged = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-jobs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&basic, dir.join("a.pdf")).unwrap();
    std::fs::copy(&tagged, dir.join("b.pdf")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&dir)
        .arg("--jsonl")
        .arg("--jobs")
        .arg("2")
        .output()
        .expect("run text dir --jsonl --jobs 2");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    let mut files = std::collections::BTreeSet::new();
    let mut seen_b = false;
    for line in &lines {
        let record: serde_json::Value = serde_json::from_str(line).expect("json line");
        let file = record["file"].as_str().expect("file field").to_string();
        if file.ends_with("a.pdf") {
            assert!(!seen_b, "parallel output lost sorted file order");
        } else {
            seen_b = true;
        }
        files.insert(file);
    }
    assert_eq!(files.len(), 2, "{files:?}");
    let invalid = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&dir)
        .arg("--jsonl")
        .arg("--jobs")
        .arg("0")
        .output()
        .expect("run text --jobs 0");
    assert_eq!(invalid.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tables_reads_pdf_bytes_from_stdin() {
    use std::io::Write as _;
    use std::process::Stdio;
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let bytes = std::fs::read(&fixture).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg("-")
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn torcular tables -");
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let output = child.wait_with_output().expect("wait torcular tables -");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).expect("tables JSON");
    let text = payload.to_string();
    assert!(text.contains("code postal"), "{text}");
    assert!(text.contains("\"grid\""), "{text}");
    let mut broken = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg("-")
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn torcular tables - broken");
    broken.stdin.take().unwrap().write_all(b"not a pdf").unwrap();
    let broken = broken.wait_with_output().expect("wait broken stdin");
    assert_eq!(broken.status.code(), Some(1));
}

#[test]
fn tables_directory_jsonl_batches_files_and_rejects_conflicts() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-tables-batch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&fixture, dir.join("a.pdf")).unwrap();
    std::fs::copy(&fixture, dir.join("b.pdf")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(&dir)
        .arg("--jsonl")
        .output()
        .expect("run tables dir --jsonl");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("json line"))
        .collect();
    assert!(!lines.is_empty());
    let files: std::collections::BTreeSet<String> = lines
        .iter()
        .filter_map(|record| record["file"].as_str().map(str::to_string))
        .collect();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(lines.iter().all(|record| record["page"].as_u64() == Some(1)));
    assert!(lines
        .iter()
        .any(|record| record["table"]["grid"]["cells"].to_string().contains("code postal")));
    let conflict = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("tables")
        .arg(&fixture)
        .arg("--jsonl")
        .arg("--csv")
        .output()
        .expect("run tables --jsonl --csv");
    assert_eq!(conflict.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
