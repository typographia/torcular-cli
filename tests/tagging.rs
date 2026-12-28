#![cfg(feature = "edit")]

use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf")
}

#[test]
fn structure_command_sets_and_removes_alt_text() {
    let dir = std::env::temp_dir().join(format!("torcular-tagging-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let with_alt = dir.join("alt.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(fixture())
        .arg("--set-alt")
        .arg("1:2=Cell alternative")
        .arg("--out")
        .arg(&with_alt)
        .arg("--json")
        .output()
        .expect("run structure --set-alt");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("alt report JSON");
    assert_eq!(report["updated"], 1);
    let tree = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&with_alt)
        .arg("--json")
        .output()
        .expect("run structure --json");
    let tree: serde_json::Value = serde_json::from_slice(&tree.stdout).expect("tree JSON");
    let tree_text = tree.to_string();
    assert!(tree_text.contains("Cell alternative"), "{tree_text}");
    let without_alt = dir.join("no-alt.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&with_alt)
        .arg("--remove-alt")
        .arg("1:2")
        .arg("--out")
        .arg(&without_alt)
        .arg("--incremental")
        .arg("--json")
        .output()
        .expect("run structure --remove-alt");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cleaned = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&without_alt)
        .arg("--json")
        .output()
        .expect("run structure --json after remove");
    assert!(!String::from_utf8_lossy(&cleaned.stdout).contains("Cell alternative"));
    let missing_out = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(fixture())
        .arg("--set-alt")
        .arg("1:2=x")
        .output()
        .expect("run structure --set-alt without --out");
    assert_eq!(missing_out.status.code(), Some(2));
    let bad_spec = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(fixture())
        .arg("--set-alt")
        .arg("not-a-target")
        .arg("--out")
        .arg(dir.join("bad.pdf"))
        .output()
        .expect("run structure --set-alt bad spec");
    assert_eq!(bad_spec.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn structure_autotag_adds_a_document_tree_to_an_untagged_pdf() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-web/tests/fixtures/basicapi.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-autotag-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tagged = dir.join("tagged.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&fixture)
        .arg("--autotag")
        .arg("--out")
        .arg(&tagged)
        .arg("--json")
        .output()
        .expect("run structure --autotag");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("autotag report JSON");
    assert!(report["pages_tagged"].as_u64().unwrap() >= 1);
    let tree = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&tagged)
        .arg("--json")
        .output()
        .expect("run structure on tagged");
    assert!(tree.status.success());
    let tree_text = String::from_utf8_lossy(&tree.stdout);
    assert!(tree_text.contains("\"type\": \"Document\""), "{tree_text}");
    let a11y = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("a11y")
        .arg(&tagged)
        .arg("--json")
        .output()
        .expect("run a11y on tagged");
    assert!(a11y.status.success(), "{}", String::from_utf8_lossy(&a11y.stderr));
    let again = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&tagged)
        .arg("--autotag")
        .arg("--out")
        .arg(dir.join("again.pdf"))
        .arg("--json")
        .output()
        .expect("run autotag again");
    assert!(again.status.success());
    let report: serde_json::Value = serde_json::from_slice(&again.stdout).expect("JSON");
    assert_eq!(report["pages_tagged"], 0);
    let missing_out = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("structure")
        .arg(&fixture)
        .arg("--autotag")
        .output()
        .expect("run autotag without --out");
    assert_eq!(missing_out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
