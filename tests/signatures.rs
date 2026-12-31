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

#[test]
fn signs_with_visible_widget_and_options() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let key = root.join("../torcular-write/tests/fixtures/sign_rsa_key.pem");
    let cert = root.join("../torcular-write/tests/fixtures/sign_rsa_cert.pem");
    let output_path = std::env::temp_dir().join(format!(
        "torcular-signed-visible-{}.pdf",
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--sign")
        .arg(&key)
        .arg("--cert")
        .arg(&cert)
        .arg("--reason")
        .arg("review")
        .arg("--location")
        .arg("desk")
        .arg("--contact")
        .arg("ops@example.org")
        .arg("--name")
        .arg("Approval")
        .arg("--rect")
        .arg("10,10,110,50")
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures --sign");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let signed = std::fs::read(&output_path).expect("signed");
    let original = std::fs::read(&fixture).expect("fixture");
    assert!(signed.starts_with(&original));
    let parsed = torcular_syntax::lopdf::Document::load_mem(&signed).expect("parse signed");
    let page_one = parsed.get_pages()[&1];
    let page = parsed.get_dictionary(page_one).unwrap();
    let annots = match page.get(b"Annots").unwrap() {
        torcular_syntax::Object::Array(array) => array.clone(),
        torcular_syntax::Object::Reference(id) => {
            parsed.get_object(*id).unwrap().as_array().unwrap().clone()
        }
        other => panic!("annots: {other:?}"),
    };
    let widget = annots
        .iter()
        .filter_map(|item| item.as_reference().ok())
        .map(|id| parsed.get_dictionary(id).unwrap().clone())
        .find(|dict| {
            dict.get(b"FT").ok().and_then(|value| value.as_name().ok()) == Some(b"Sig".as_slice())
                && dict.get(b"T").ok().and_then(|value| value.as_str().ok())
                    == Some(b"Approval".as_slice())
        })
        .expect("signature widget");
    let rect = widget
        .get(b"Rect")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_float().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rect, vec![10.0, 10.0, 110.0, 50.0]);
    let report = signatures(&output_path);
    let entry = report["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "Approval")
        .expect("Approval signature");
    assert_eq!(entry["signed"], true);
    assert_eq!(entry["verified"], true);
    assert_eq!(entry["reason"], "review");
    assert_eq!(entry["location"], "desk");
    assert_eq!(entry["contact_info"], "ops@example.org");
    std::fs::remove_file(&output_path).ok();
}

#[test]
fn signs_with_local_timestamp_authority() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let key = root.join("../torcular-write/tests/fixtures/sign_rsa_key.pem");
    let cert = root.join("../torcular-write/tests/fixtures/sign_rsa_cert.pem");
    let tsa_key = root.join("../torcular-write/tests/fixtures/sign_ec256_key.pem");
    let tsa_cert = root.join("../torcular-write/tests/fixtures/sign_ec256_cert.pem");
    let output_path = std::env::temp_dir().join(format!(
        "torcular-signed-timestamp-{}.pdf",
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--sign")
        .arg(&key)
        .arg("--cert")
        .arg(&cert)
        .arg("--tsa-key")
        .arg(&tsa_key)
        .arg("--tsa-cert")
        .arg(&tsa_cert)
        .arg("--dss-cert")
        .arg(&tsa_cert)
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures --sign --tsa-key");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let signed = std::fs::read(&output_path).expect("signed");
    let parsed = torcular_syntax::lopdf::Document::load_mem(&signed).expect("parse signed");
    let catalog = parsed.catalog().expect("catalog");
    assert!(catalog.get(b"DSS").is_ok(), "DSS missing");
    let report = signatures(&output_path);
    assert_eq!(report["signatures"][0]["verified"], true);
    assert_eq!(
        report["signatures"][0]["verification"]["status"],
        "verified"
    );
    assert_eq!(
        report["signatures"][0]["verification"]["signature_timestamp_verified"],
        true
    );

    let missing_cert = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--sign")
        .arg(&key)
        .arg("--cert")
        .arg(&cert)
        .arg("--tsa-key")
        .arg(&tsa_key)
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures with incomplete TSA options");
    assert_eq!(missing_cert.status.code(), Some(2));
    std::fs::remove_file(&output_path).ok();
}

#[test]
fn adds_document_timestamp_to_signed_pdf() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let tsa_key = root.join("../torcular-write/tests/fixtures/sign_ec256_key.pem");
    let tsa_cert = root.join("../torcular-write/tests/fixtures/sign_ec256_cert.pem");
    let output_path =
        std::env::temp_dir().join(format!("torcular-doc-timestamp-{}.pdf", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--document-timestamp")
        .arg("--tsa-key")
        .arg(&tsa_key)
        .arg("--tsa-cert")
        .arg(&tsa_cert)
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures --document-timestamp");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = signatures(&output_path);
    let signatures = report["signatures"].as_array().unwrap();
    assert_eq!(signatures.len(), 1);
    assert_eq!(signatures[0]["name"], "DocumentTimestamp1");
    assert_eq!(signatures[0]["verified"], true);
    assert_eq!(signatures[0]["sub_filter"], "ETSI.RFC3161");
    assert_eq!(report["archive_timestamps"]["present"], true);
    assert_eq!(report["archive_timestamps"]["chain_valid"], true);
    assert_eq!(report["signatures"][0]["ltv"]["level"], "B-LTA");

    let missing = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--document-timestamp")
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures without TSA args");
    assert_eq!(missing.status.code(), Some(2));
    std::fs::remove_file(&output_path).ok();
}

#[test]
fn ltv_levels_progress_from_b_b_to_b_lta() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let key = root.join("../torcular-write/tests/fixtures/sign_rsa_key.pem");
    let cert = root.join("../torcular-write/tests/fixtures/sign_rsa_cert.pem");
    let tsa_key = root.join("../torcular-write/tests/fixtures/sign_ec256_key.pem");
    let tsa_cert = root.join("../torcular-write/tests/fixtures/sign_ec256_cert.pem");
    let dir = std::env::temp_dir().join(format!("torcular-ltv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&std::ffi::OsStr]| {
        let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
            .arg("signatures")
            .args(args)
            .output()
            .expect("run signatures");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let b_b = dir.join("b-b.pdf");
    let b_t = dir.join("b-t.pdf");
    let b_lt = dir.join("b-lt.pdf");
    let b_lta = dir.join("b-lta.pdf");
    let sign = |out: &PathBuf, extra: &[&std::ffi::OsStr]| {
        let mut args: Vec<&std::ffi::OsStr> = vec![
            fixture.as_os_str(),
            "--sign".as_ref(),
            key.as_os_str(),
            "--cert".as_ref(),
            cert.as_os_str(),
            "--name".as_ref(),
            "Sig".as_ref(),
        ];
        args.extend_from_slice(extra);
        args.push("--out".as_ref());
        args.push(out.as_os_str());
        run(&args);
    };
    sign(&b_b, &[]);
    assert_eq!(signatures(&b_b)["signatures"][0]["ltv"]["level"], "B-B");
    sign(
        &b_t,
        &[
            "--tsa-key".as_ref(),
            tsa_key.as_os_str(),
            "--tsa-cert".as_ref(),
            tsa_cert.as_os_str(),
        ],
    );
    assert_eq!(signatures(&b_t)["signatures"][0]["ltv"]["level"], "B-T");
    sign(
        &b_lt,
        &[
            "--tsa-key".as_ref(),
            tsa_key.as_os_str(),
            "--tsa-cert".as_ref(),
            tsa_cert.as_os_str(),
            "--dss-cert".as_ref(),
            tsa_cert.as_os_str(),
        ],
    );
    let lt = signatures(&b_lt);
    assert_eq!(lt["signatures"][0]["ltv"]["level"], "B-LT");
    assert_eq!(lt["signatures"][0]["ltv"]["dss_present"], true);
    run(&[
        b_lt.as_os_str(),
        "--document-timestamp".as_ref(),
        "--tsa-key".as_ref(),
        tsa_key.as_os_str(),
        "--tsa-cert".as_ref(),
        tsa_cert.as_os_str(),
        "--out".as_ref(),
        b_lta.as_os_str(),
    ]);
    let lta = signatures(&b_lta);
    let sig = lta["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "Sig")
        .expect("Sig entry");
    assert_eq!(sig["ltv"]["level"], "B-LTA");
    assert_eq!(sig["ltv"]["archive_covers_signature"], true);
    let timestamp = lta["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["sub_filter"] == "ETSI.RFC3161")
        .expect("document timestamp entry");
    assert_eq!(timestamp["ltv"]["level"], "B-LTA");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn signs_from_pkcs12_bundle_and_embeds_chain() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let pkcs12 = root.join("../torcular-content/tests/fixtures/pubsec/recipient-modern.pfx");
    let output_path = std::env::temp_dir().join(format!(
        "torcular-signed-pkcs12-{}.pdf",
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("signatures")
        .arg(&fixture)
        .arg("--pkcs12")
        .arg(&pkcs12)
        .arg("--pkcs12-password")
        .arg("testpass")
        .arg("--reason")
        .arg("pkcs12")
        .arg("--out")
        .arg(&output_path)
        .output()
        .expect("run torcular signatures --pkcs12");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let signed = std::fs::read(&output_path).expect("signed");
    let original = std::fs::read(&fixture).expect("fixture");
    assert!(signed.starts_with(&original));
    let report = signatures(&output_path);
    assert_eq!(report["signatures"][0]["signed"], true);
    assert_eq!(report["signatures"][0]["verified"], true);
    assert_eq!(report["signatures"][0]["reason"], "pkcs12");
    let _ = std::fs::remove_file(&output_path);
}
