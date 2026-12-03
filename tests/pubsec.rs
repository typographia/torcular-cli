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
