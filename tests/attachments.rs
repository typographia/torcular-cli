#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn fixture() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content = document.add_object(Stream::new(
        dictionary! {},
        b"BT 12 Tf 72 720 Td (Hi) Tj ET".to_vec(),
    ));
    let page = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => Object::Reference(content),
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page)],
            "Count" => 1,
        }),
    );
    let catalog = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    document.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "torcular-attachments-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write");
    path
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_torcular"))
        .args(args)
        .output()
        .expect("run torcular")
}

#[test]
fn attachment_add_list_save_and_incremental_remove() {
    let dir = work_dir("roundtrip");
    let input = write_file(&dir, "in.pdf", &fixture());
    let payload = write_file(&dir, "data.json", br#"{"ok":true}"#);
    let out1 = dir.join("out1.pdf");
    let result = run(&[
        "attachments".as_ref(),
        input.as_os_str(),
        "--add".as_ref(),
        "data.json".as_ref(),
        "--file".as_ref(),
        payload.as_os_str(),
        "--description".as_ref(),
        "Payload".as_ref(),
        "--mime".as_ref(),
        "application/json".as_ref(),
        "--af-relationship".as_ref(),
        "Data".as_ref(),
        "--out".as_ref(),
        out1.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(report["added"], 1);
    assert_eq!(report["removed"], 0);
    assert_eq!(report["total"], 1);
    assert_eq!(report["names"][0], "data.json");

    let listing = run(&["attachments".as_ref(), out1.as_os_str(), "--json".as_ref()]);
    assert!(listing.status.success());
    let listed: serde_json::Value = serde_json::from_slice(&listing.stdout).expect("JSON");
    assert_eq!(listed[0]["name"], "data.json");
    assert_eq!(listed[0]["description"], "Payload");
    assert_eq!(listed[0]["mime_type"], "application/json");
    assert_eq!(listed[0]["size"], 11);

    let saved = dir.join("saved");
    let extract = run(&[
        "attachments".as_ref(),
        out1.as_os_str(),
        "--save".as_ref(),
        saved.as_os_str(),
    ]);
    assert!(
        extract.status.success(),
        "{}",
        String::from_utf8_lossy(&extract.stderr)
    );
    assert_eq!(
        std::fs::read(saved.join("data.json")).expect("saved payload"),
        br#"{"ok":true}"#
    );

    let second = write_file(&dir, "second.txt", b"second");
    let out2 = dir.join("out2.pdf");
    let add_second = run(&[
        "attachments".as_ref(),
        out1.as_os_str(),
        "--add".as_ref(),
        "second.txt".as_ref(),
        "--file".as_ref(),
        second.as_os_str(),
        "--out".as_ref(),
        out2.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        add_second.status.success(),
        "{}",
        String::from_utf8_lossy(&add_second.stderr)
    );

    let out3 = dir.join("out3.pdf");
    let remove = run(&[
        "attachments".as_ref(),
        out2.as_os_str(),
        "--remove".as_ref(),
        "data.json".as_ref(),
        "--out".as_ref(),
        out3.as_os_str(),
        "--incremental".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        remove.status.success(),
        "{}",
        String::from_utf8_lossy(&remove.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&remove.stdout).expect("JSON");
    assert_eq!(report["removed"], 1);
    assert_eq!(report["total"], 1);
    assert!(std::fs::read(&out3)
        .expect("out3")
        .starts_with(&std::fs::read(&out2).expect("out2")));
    let listing = run(&["attachments".as_ref(), out3.as_os_str(), "--json".as_ref()]);
    let listed: serde_json::Value = serde_json::from_slice(&listing.stdout).expect("JSON");
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "second.txt");
}

#[test]
fn attachment_invalid_relationship_and_missing_out_fail() {
    let dir = work_dir("errors");
    let input = write_file(&dir, "in.pdf", &fixture());
    let payload = write_file(&dir, "data.bin", b"x");
    let out = dir.join("out.pdf");
    let invalid = run(&[
        "attachments".as_ref(),
        input.as_os_str(),
        "--add".as_ref(),
        "data.bin".as_ref(),
        "--file".as_ref(),
        payload.as_os_str(),
        "--af-relationship".as_ref(),
        "data".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert!(!invalid.status.success());
    let stderr = String::from_utf8_lossy(&invalid.stderr);
    assert!(stderr.contains("AFRelationship"), "{stderr}");
    assert!(!out.exists());

    let missing_out = run(&[
        "attachments".as_ref(),
        input.as_os_str(),
        "--add".as_ref(),
        "data.bin".as_ref(),
        "--file".as_ref(),
        payload.as_os_str(),
    ]);
    assert_eq!(missing_out.status.code(), Some(2));
}
