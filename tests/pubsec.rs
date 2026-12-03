use std::path::PathBuf;
use std::process::Command;

/// The PubSec fixture ships its recipient key (fixtures/pubsec/recipient.pem),
/// but the handler is not implemented yet: the CLI must fail with a clear
/// unsupported-handler message instead of returning an empty document.
#[test]
fn pubsec_fixture_reports_the_unsupported_handler() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec/pubsec_s5.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&fixture)
        .output()
        .expect("run torcular text");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Adobe.PubSec"), "{stderr}");
}

#[test]
fn extracts_text_with_the_pubsec_key() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixtures.join("pubsec_s5_compliant.pdf"))
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient.pem"))
        .output()
        .expect("run torcular text");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Hello PubSec"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
