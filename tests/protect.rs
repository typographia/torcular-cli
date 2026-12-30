#![cfg(feature = "edit")]

use std::path::PathBuf;
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};
use torcular_syntax::PdfFile;

fn minimal_pdf() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 12 Tf 72 720 Td (protected hello) Tj ET".to_vec(),
    ));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => Object::Reference(content_id),
        "Resources" => dictionary! {
            "Font" => dictionary! {
                "F1" => dictionary! {
                    "Type" => "Font",
                    "Subtype" => "Type1",
                    "BaseFont" => "Helvetica",
                    "Encoding" => "WinAnsiEncoding",
                },
            },
        },
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    let info_id = document.add_object(dictionary! {
        "Title" => Object::string_literal("Protect fixture"),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    document.trailer.set("Info", Object::Reference(info_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("torcular-protect-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_torcular"))
        .args(args)
        .output()
        .expect("run torcular")
}

#[test]
fn protect_writes_aes256_and_reports_permissions() {
    let dir = work_dir("roundtrip");
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    let result = run(&[
        "protect".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--user-password".as_ref(),
        "reader-pass".as_ref(),
        "--owner-password".as_ref(),
        "owner-pass".as_ref(),
        "--no-print".as_ref(),
        "--no-high-quality-print".as_ref(),
        "--no-copy".as_ref(),
        "--no-modify".as_ref(),
        "--no-annotate".as_ref(),
        "--no-assemble".as_ref(),
        "--no-encrypt-metadata".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("protect JSON");
    assert_eq!(report["version"], 5);
    assert_eq!(report["revision"], 6);
    assert_eq!(report["keyBits"], 256);
    assert_eq!(report["algorithm"], "AES-256");
    assert_eq!(report["encryptMetadata"], false);
    assert_eq!(
        report["inputBytes"].as_u64().unwrap() as usize,
        minimal_pdf().len()
    );
    let bytes = std::fs::read(&output).expect("output");
    assert_eq!(
        report["outputBytes"].as_u64().unwrap() as usize,
        bytes.len()
    );
    assert_eq!(report["permissions"]["allowPrinting"], false);
    assert_eq!(report["permissions"]["allowHighQualityPrinting"], false);
    assert_eq!(report["permissions"]["allowCopying"], false);
    assert_eq!(report["permissions"]["allowModifying"], false);
    assert_eq!(report["permissions"]["allowAnnotations"], false);
    assert_eq!(report["permissions"]["allowFormFilling"], true);
    assert_eq!(report["permissions"]["allowDocumentAssembly"], false);

    let protected = PdfFile::from_bytes(bytes.clone());
    assert!(protected.was_encrypted().expect("encrypted"));
    assert!(protected.document_with_password(None).is_err());
    let unlocked = protected
        .document_with_password(Some("reader-pass"))
        .expect("user password");
    let state = unlocked.encryption_state.as_ref().expect("state");
    assert_eq!(state.version(), 5);
    assert_eq!(state.revision(), 6);
    assert!(!state.encrypt_metadata());
    assert!(!state
        .permissions()
        .contains(torcular_syntax::lopdf::Permissions::PRINTABLE));
    assert!(!state
        .permissions()
        .contains(torcular_syntax::lopdf::Permissions::COPYABLE));
    assert!(state
        .permissions()
        .contains(torcular_syntax::lopdf::Permissions::FILLABLE));
    let page_id = *unlocked.get_pages().get(&1).unwrap();
    assert!(unlocked
        .get_page_content(page_id)
        .windows(15)
        .any(|window| window == b"protected hello"));

    let info = run(&[
        "info".as_ref(),
        output.as_os_str(),
        "--password".as_ref(),
        "reader-pass".as_ref(),
    ]);
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    let text = String::from_utf8_lossy(&info.stdout);
    assert!(text.contains("encrypted: yes"), "{text}");
}

#[test]
fn protect_rejects_missing_passwords_and_encrypted_input() {
    let dir = work_dir("errors");
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    let missing = run(&[
        "protect".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--user-password"));

    let protected = run(&[
        "protect".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--owner-password".as_ref(),
        "owner-only".as_ref(),
    ]);
    assert!(
        protected.status.success(),
        "{}",
        String::from_utf8_lossy(&protected.stderr)
    );
    let again = run(&[
        "protect".as_ref(),
        output.as_os_str(),
        "--out".as_ref(),
        dir.join("again.pdf").as_os_str(),
        "--user-password".as_ref(),
        "next".as_ref(),
    ]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    let reprotected = PdfFile::from_bytes(std::fs::read(dir.join("again.pdf")).expect("again"));
    assert!(reprotected.document_with_password(None).is_err());
    assert_eq!(
        reprotected
            .document_with_password(Some("next"))
            .expect("new password")
            .get_pages()
            .len(),
        1
    );
}

#[test]
fn optimize_rejects_invalid_image_options() {
    let dir = work_dir("image-options");
    let input = dir.join("in.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    for bad in [["--image-quality", "10"], ["--max-image-dim", "0"]] {
        let result = run(&[
            "optimize".as_ref(),
            input.as_os_str(),
            "--out".as_ref(),
            dir.join("out.pdf").as_os_str(),
            "--images".as_ref(),
            bad[0].as_ref(),
            bad[1].as_ref(),
        ]);
        assert_eq!(result.status.code(), Some(2));
    }
}

#[test]
fn protect_can_decrypt_and_reprotect_an_encrypted_input() {
    let dir = work_dir("reprotect");
    let input = dir.join("in.pdf");
    let first = dir.join("first.pdf");
    let second = dir.join("second.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    let first_result = run(&[
        "protect".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        first.as_os_str(),
        "--user-password".as_ref(),
        "old-pass".as_ref(),
        "--owner-password".as_ref(),
        "old-owner".as_ref(),
    ]);
    assert!(first_result.status.success(), "{}", String::from_utf8_lossy(&first_result.stderr));
    let second_result = run(&[
        "protect".as_ref(),
        first.as_os_str(),
        "--password".as_ref(),
        "old-pass".as_ref(),
        "--out".as_ref(),
        second.as_os_str(),
        "--user-password".as_ref(),
        "new-pass".as_ref(),
        "--owner-password".as_ref(),
        "new-owner".as_ref(),
        "--no-copy".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        second_result.status.success(),
        "{}",
        String::from_utf8_lossy(&second_result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&second_result.stdout).expect("reprotect JSON");
    assert_eq!(report["version"], 5);
    assert_eq!(report["permissions"]["allowCopying"], false);
    let bytes = std::fs::read(&second).expect("second output");
    let protected = PdfFile::from_bytes(bytes);
    assert!(protected.document_with_password(Some("old-pass")).is_err());
    let unlocked = protected
        .document_with_password(Some("new-pass"))
        .expect("new password");
    assert_eq!(unlocked.get_pages().len(), 1);
    let page_id = *unlocked.get_pages().get(&1).unwrap();
    assert!(unlocked
        .get_page_content(page_id)
        .starts_with(b"BT /F1 12 Tf 72 720 Td (protected hello) Tj ET"));
}

#[test]
fn optimize_sanitize_and_redact_close_the_reencrypt_loop() {
    let dir = work_dir("crypto-loop");
    let input = dir.join("in.pdf");
    let protected = dir.join("protected.pdf");
    std::fs::write(&input, minimal_pdf()).expect("fixture");
    let protect_result = run(&[
        "protect".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        protected.as_os_str(),
        "--user-password".as_ref(),
        "old-pass".as_ref(),
    ]);
    assert!(
        protect_result.status.success(),
        "{}",
        String::from_utf8_lossy(&protect_result.stderr)
    );

    let optimized = dir.join("optimized.pdf");
    let optimize_result = run(&[
        "optimize".as_ref(),
        protected.as_os_str(),
        "--password".as_ref(),
        "old-pass".as_ref(),
        "--user-password".as_ref(),
        "opt-pass".as_ref(),
        "--out".as_ref(),
        optimized.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        optimize_result.status.success(),
        "{}",
        String::from_utf8_lossy(&optimize_result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&optimize_result.stdout).expect("optimize JSON");
    assert_eq!(report["inputEncrypted"], true);
    assert_eq!(report["outputEncrypted"], true);
    let opt_file = PdfFile::from_bytes(std::fs::read(&optimized).expect("optimized"));
    assert!(opt_file.document_with_password(Some("old-pass")).is_err());
    assert!(opt_file.document_with_password(Some("opt-pass")).is_ok());

    let sanitized = dir.join("sanitized.pdf");
    let sanitize_result = run(&[
        "sanitize".as_ref(),
        protected.as_os_str(),
        "--password".as_ref(),
        "old-pass".as_ref(),
        "--user-password".as_ref(),
        "san-pass".as_ref(),
        "--out".as_ref(),
        sanitized.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        sanitize_result.status.success(),
        "{}",
        String::from_utf8_lossy(&sanitize_result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&sanitize_result.stdout).expect("sanitize JSON");
    assert_eq!(report["inputEncrypted"], true);
    assert_eq!(report["outputEncrypted"], true);
    let san_file = PdfFile::from_bytes(std::fs::read(&sanitized).expect("sanitized"));
    assert!(san_file.document_with_password(Some("old-pass")).is_err());
    let san_unlocked = san_file
        .document_with_password(Some("san-pass"))
        .expect("sanitized password");
    assert!(san_unlocked.trailer.get(b"Info").is_err());

    let redacted = dir.join("redacted.pdf");
    let redact_result = run(&[
        "redact".as_ref(),
        protected.as_os_str(),
        "--password".as_ref(),
        "old-pass".as_ref(),
        "--region".as_ref(),
        "1:0,0,612,792".as_ref(),
        "--user-password".as_ref(),
        "red-pass".as_ref(),
        "--out".as_ref(),
        redacted.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        redact_result.status.success(),
        "{}",
        String::from_utf8_lossy(&redact_result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&redact_result.stdout).expect("redact JSON");
    assert_eq!(report["input_encrypted"], true);
    assert_eq!(report["output_encrypted"], true);
    let red_file = PdfFile::from_bytes(std::fs::read(&redacted).expect("redacted"));
    assert!(red_file.document_with_password(Some("old-pass")).is_err());
    let red_unlocked = red_file
        .document_with_password(Some("red-pass"))
        .expect("redacted password");
    let page_id = *red_unlocked.get_pages().get(&1).unwrap();
    assert!(
        !String::from_utf8_lossy(&red_unlocked.get_page_content(page_id))
            .contains("protected hello")
    );
}
