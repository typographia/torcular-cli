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


#[test]
fn extracts_text_with_a_binary_pkcs12_key_bundle() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec");
    for (name, password) in [
        ("recipient-modern.pfx", Some("testpass")),
        ("recipient-legacy.pfx", Some("testpass")),
        ("recipient-unencrypted.pfx", Some("testpass")),
        ("recipient-unencrypted-nomac.pfx", None),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_torcular"));
        command
            .arg("text")
            .arg(fixtures.join("pubsec_s5_compliant.pdf"))
            .arg("--pubsec-key")
            .arg(fixtures.join(name));
        if let Some(password) = password {
            command.arg("--pubsec-key-password").arg(password);
        }
        let output = command.output().expect("run torcular text");
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("Hello PubSec"),
            "{name}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

#[test]
fn pkcs12_password_can_come_from_the_environment() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixtures.join("pubsec_s5_compliant.pdf"))
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-modern.pfx"))
        .env("TORCULAR_PUBSEC_KEY_PASSWORD", "testpass")
        .output()
        .expect("run torcular text");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Hello PubSec"));
}

#[test]
fn pkcs12_wrong_password_reports_a_clear_error() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixtures.join("pubsec_s5_compliant.pdf"))
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-modern.pfx"))
        .arg("--pubsec-key-password")
        .arg("not-the-password")
        .output()
        .expect("run torcular text");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MAC verification failed"), "{stderr}");
    assert!(!stderr.contains("not-the-password"), "{stderr}");
}

#[test]
fn layout_dump_also_honors_the_pubsec_key() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/pubsec");
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("layout")
        .arg("dump")
        .arg(fixtures.join("pubsec_s5_compliant.pdf"))
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-modern.pfx"))
        .arg("--pubsec-key-password")
        .arg("testpass")
        .output()
        .expect("run torcular layout dump");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("\"text\": \"H\""), "{stdout}");
    assert!(stdout.contains("\"text\": \"P\""), "{stdout}");
}
