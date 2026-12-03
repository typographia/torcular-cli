use std::path::PathBuf;
use std::process::Command;

fn signatures_with(path: &std::path::Path, extra: &[&str]) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(path)
        .arg("--json")
        .args(extra)
        .output()
        .expect("run torcular signatures");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("signature JSON")
}

fn signatures(path: &std::path::Path) -> serde_json::Value {
    signatures_with(path, &[])
}

#[test]
fn verifies_a_signed_pdf_and_detects_mutated_bytes() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/signed_verified.pdf");
    let report = signatures(&fixture);
    let first = &report["signatures"][0];
    assert_eq!(first["signed"], true);
    assert_eq!(first["verified"], true);
    assert_eq!(first["verification"]["status"], "verified");
    assert_eq!(first["verification"]["signed_attributes"], true);
    assert_eq!(
        first["verification"]["signer_subject"],
        "CN=test-pdf-signer"
    );
    let fingerprint = first["verification"]["signer_sha256"]
        .as_str()
        .expect("signer fingerprint");
    let trusted = signatures_with(&fixture, &["--trust-sha256", fingerprint]);
    assert_eq!(
        trusted["signatures"][0]["verification"]["certificate_trusted"],
        true
    );
    let untrusted = signatures_with(&fixture, &["--trust-sha256", "0000"]);
    assert_eq!(
        untrusted["signatures"][0]["verification"]["certificate_trusted"],
        false
    );

    let mut bytes = std::fs::read(&fixture).unwrap();
    bytes[510] ^= 0x01;
    let tampered = std::env::temp_dir().join(format!(
        "torcular-signed-tampered-{}.pdf",
        std::process::id()
    ));
    std::fs::write(&tampered, bytes).unwrap();
    let report = signatures(&tampered);
    std::fs::remove_file(&tampered).ok();
    assert_eq!(report["signatures"][0]["verified"], false);
    assert_eq!(report["signatures"][0]["verification"]["status"], "failed");
    let error = report["signatures"][0]["verification"]["error"]
        .as_str()
        .unwrap_or_default();
    assert!(
        error.contains("messageDigest") || error.contains("signature"),
        "{error}"
    );
}
