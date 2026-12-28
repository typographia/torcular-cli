#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn fixture(pages: u32) -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let mut kids = Vec::new();
    for number in 1..=pages {
        let content = document.add_object(Stream::new(
            dictionary! {},
            format!("BT 12 Tf 72 720 Td (Page {number}) Tj ET").into_bytes(),
        ));
        let page = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => Object::Reference(content),
        });
        kids.push(Object::Reference(page));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => i64::from(pages),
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
        "torcular-outline-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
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
fn outline_edit_adds_nests_moves_updates_and_removes() {
    let dir = work_dir("edit");
    let original = fixture(3);
    let input = write_fixture(&dir, "in.pdf", &original);
    let spec1 = write_fixture(
        &dir,
        "spec1.json",
        br#"[{"op":"add","title":"Chapter 1","page":1,"style":2,"color":[1,0,0],"open":true},
            {"op":"add","title":"Web","uri":"https://example.com"}]"#,
    );
    let out1 = dir.join("out1.pdf");
    let result = run(&[
        "outline".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        spec1.as_os_str(),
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
    assert_eq!(report["added"], 2);
    let entries = run(&[
        "outline".as_ref(),
        out1.as_os_str(),
        "--entries".as_ref(),
    ]);
    assert!(entries.status.success());
    let entries: serde_json::Value = serde_json::from_slice(&entries.stdout).expect("entries");
    assert_eq!(entries.as_array().unwrap().len(), 2);
    assert_eq!(entries[0]["title"], "Chapter 1");
    assert_eq!(entries[0]["page"], 1);
    assert_eq!(entries[0]["style"], 2);
    assert_eq!(entries[1]["uri"], "https://example.com");
    assert_eq!(entries[1]["action"], "URI");

    let spec2 = dir.join("spec2.json");
    let chapter_id = entries[0]["id"][0].as_u64().unwrap();
    let chapter_gen = entries[0]["id"][1].as_u64().unwrap();
    let spec2_text = serde_json::to_string(&serde_json::json!([
        {"op":"add","parent":[chapter_id, chapter_gen],"title":"Section","page":2,"open":false},
        {"op":"update","id":[chapter_id, chapter_gen],"title":"Chapter One","open":false}
    ]))
    .unwrap();
    std::fs::write(&spec2, spec2_text).expect("write spec2");
    let out2 = dir.join("out2.pdf");
    let result = run(&[
        "outline".as_ref(),
        out1.as_os_str(),
        "--edit".as_ref(),
        spec2.as_os_str(),
        "--out".as_ref(),
        out2.as_os_str(),
        "--incremental".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out2_bytes = std::fs::read(&out2).expect("out2");
    assert!(
        out2_bytes.starts_with(&std::fs::read(&out1).expect("out1")),
        "incremental outline edit must preserve the original prefix"
    );
    let entries = run(&["outline".as_ref(), out2.as_os_str(), "--entries".as_ref()]);
    let entries: serde_json::Value = serde_json::from_slice(&entries.stdout).expect("entries");
    assert_eq!(entries[0]["title"], "Chapter One");
    assert_eq!(entries[0]["open"], false);
    assert_eq!(entries[0]["children"].as_array().unwrap().len(), 1);
    let section = &entries[0]["children"][0];
    assert_eq!(section["title"], "Section");
    assert_eq!(section["page"], 2);

    let section_id = section["id"].as_array().unwrap();
    let spec3 = write_fixture(
        &dir,
        "spec3.json",
        format!(
            r#"[{{"op":"move","id":[{},{}],"parent":null,"index":0}},
                {{"op":"remove","id":[{},{}]}}]"#,
            section_id[0], section_id[1], chapter_id, chapter_gen
        )
        .as_bytes(),
    );
    let out3 = dir.join("out3.pdf");
    let result = run(&[
        "outline".as_ref(),
        out2.as_os_str(),
        "--edit".as_ref(),
        spec3.as_os_str(),
        "--out".as_ref(),
        out3.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let entries = run(&["outline".as_ref(), out3.as_os_str(), "--entries".as_ref()]);
    let entries: serde_json::Value = serde_json::from_slice(&entries.stdout).expect("entries");
    assert_eq!(entries.as_array().unwrap().len(), 2);
    assert_eq!(entries[0]["title"], "Section");
    assert_eq!(entries[1]["title"], "Web");
}

#[test]
fn outline_edit_rejects_unknown_ids_and_bad_json() {
    let dir = work_dir("errors");
    let input = write_fixture(&dir, "in.pdf", &fixture(1));
    let bad = write_fixture(&dir, "bad.json", b"{not json");
    let out = dir.join("out.pdf");
    let result = run(&[
        "outline".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        bad.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    let missing = write_fixture(&dir, "missing.json", br#"[{"op":"remove","id":[99,0]}]"#);
    let result = run(&[
        "outline".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        missing.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown item"));
    let no_out = run(&[
        "outline".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        missing.as_os_str(),
    ]);
    assert_eq!(no_out.status.code(), Some(2));
}
