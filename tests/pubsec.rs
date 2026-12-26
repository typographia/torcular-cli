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
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec");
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
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec");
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
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec");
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
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec");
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
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec");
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

fn pubsec_fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../torcular-content/tests/fixtures/pubsec")
}

#[test]
fn extracts_text_with_an_enveloped_pkcs12_authsafe_and_external_recipient_key() {
    let fixtures = pubsec_fixtures();
    for (name, password) in [
        ("recipient-enveloped-authsafe.pfx", Some("testpass")),
        ("recipient-enveloped-rsa-mac.pfx", Some("testpass")),
        ("recipient-enveloped-rsa-nomac.pfx", None),
        ("recipient-enveloped-rsa-oaep.pfx", None),
        ("recipient-enveloped-3des.pfx", None),
        ("recipient-enveloped-rc2.pfx", None),
        ("recipient-enveloped-rc4.pfx", None),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_torcular"));
        command
            .arg("text")
            .arg(fixtures.join("pubsec_s5_compliant.pdf"))
            .arg("--pubsec-key")
            .arg(fixtures.join(name))
            .arg("--pubsec-recipient-key")
            .arg(fixtures.join("recipient.pem"));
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

    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(fixtures.join("pubsec_s5_compliant.pdf"))
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-enveloped-rsa-nomac.pfx"))
        .arg("--pubsec-recipient-key")
        .arg(fixtures.join("recipient-modern.pfx"))
        .arg("--pubsec-recipient-key-password")
        .arg("testpass")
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
fn enveloped_pkcs12_reports_missing_wrong_recipient_key_and_bad_mac() {
    let fixtures = pubsec_fixtures();
    let text = fixtures.join("pubsec_s5_compliant.pdf");

    let missing = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&text)
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-enveloped-authsafe.pfx"))
        .arg("--pubsec-key-password")
        .arg("testpass")
        .output()
        .expect("run torcular text");
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        stderr.contains("external recipient private key"),
        "{stderr}"
    );

    let wrong_key = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&text)
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-enveloped-authsafe.pfx"))
        .arg("--pubsec-key-password")
        .arg("testpass")
        .arg("--pubsec-recipient-key")
        .arg(fixtures.join("recipient-ec-p256.pem"))
        .output()
        .expect("run torcular text");
    assert!(!wrong_key.status.success());
    let stderr = String::from_utf8_lossy(&wrong_key.stderr);
    assert!(stderr.contains("no recipientInfo matches"), "{stderr}");

    let wrong_password = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("text")
        .arg(&text)
        .arg("--pubsec-key")
        .arg(fixtures.join("recipient-enveloped-rsa-mac.pfx"))
        .arg("--pubsec-key-password")
        .arg("wrong-cli-password")
        .arg("--pubsec-recipient-key")
        .arg(fixtures.join("recipient.pem"))
        .output()
        .expect("run torcular text");
    assert!(!wrong_password.status.success());
    let stderr = String::from_utf8_lossy(&wrong_password.stderr);
    assert!(stderr.contains("MAC verification failed"), "{stderr}");
    assert!(!stderr.contains("wrong-cli-password"), "{stderr}");
}
