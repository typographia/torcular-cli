#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn fixture() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let mut kids = Vec::new();
    for number in 1..=2 {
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
            "Count" => 2,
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
        "torcular-annotate-ext-{}-{name}",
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

fn page_annotations(document: &Document, page: u32) -> Vec<(u32, u16)> {
    let page_id = document.get_pages()[&page];
    let page = document.get_dictionary(page_id).expect("page");
    let annots = match page.get(b"Annots").expect("annots") {
        Object::Array(array) => array.clone(),
        Object::Reference(id) => document.get_object(*id).unwrap().as_array().unwrap().clone(),
        other => panic!("annots: {other:?}"),
    };
    annots
        .iter()
        .filter_map(|item| item.as_reference().ok())
        .collect()
}

#[test]
fn creates_freetext_and_link_annotations_and_edits_freetext_style() {
    let dir = work_dir("create");
    let input = write_file(&dir, "in.pdf", &fixture());
    let spec = write_file(
        &dir,
        "spec.json",
        br#"{
            "annotations": [
                {"type": "freetext", "page": 1, "rect": [72, 600, 272, 650],
                 "text": "Note", "fontSize": 14, "color": [0.1, 0.2, 0.3],
                 "background": [1, 1, 0], "borderColor": [0, 1, 0],
                 "width": 2, "style": "D", "opacity": 0.75, "align": 1},
                {"type": "link", "page": 1, "rect": [72, 500, 172, 520],
                 "uri": "https://example.org/doc"},
                {"type": "link", "page": 1, "rect": [72, 450, 172, 470],
                 "destPage": 2},
                {"type": "highlight", "page": 1, "rects": [[72, 700, 172, 714]],
                 "color": [1, 1, 0]}
            ]
        }"#,
    );
    let out1 = dir.join("out1.pdf");
    let result = run(&[
        "annotate".as_ref(),
        input.as_os_str(),
        "--json".as_ref(),
        spec.as_os_str(),
        "--out".as_ref(),
        out1.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let parsed = Document::load_mem(&std::fs::read(&out1).unwrap()).unwrap();
    let ids = page_annotations(&parsed, 1);
    assert_eq!(ids.len(), 4);
    let free = parsed.get_dictionary(ids[0]).unwrap();
    assert_eq!(free.get(b"Subtype").unwrap().as_name().unwrap(), b"FreeText");
    let contents = free.get(b"Contents").unwrap().as_str().unwrap();
    assert_eq!(contents, b"Note");
    assert_eq!(free.get(b"Q").unwrap().as_i64().unwrap(), 1);
    let da = String::from_utf8_lossy(free.get(b"DA").unwrap().as_str().unwrap()).into_owned();
    assert!(da.contains("/Helv 14 Tf"), "{da}");
    assert!(free.get(b"AP").is_ok());
    assert_eq!(free.get(b"CA").unwrap().as_float().unwrap(), 0.75);
    assert!(free.get(b"C").is_ok());
    assert!(free.get(b"MK").is_ok());

    let uri_link = parsed.get_dictionary(ids[1]).unwrap();
    assert_eq!(uri_link.get(b"Subtype").unwrap().as_name().unwrap(), b"Link");
    let action = uri_link.get(b"A").unwrap().as_dict().unwrap();
    assert_eq!(action.get(b"S").unwrap().as_name().unwrap(), b"URI");
    assert_eq!(
        action.get(b"URI").unwrap().as_str().unwrap(),
        b"https://example.org/doc"
    );

    let dest_link = parsed.get_dictionary(ids[2]).unwrap();
    let dest = dest_link.get(b"Dest").unwrap().as_array().unwrap();
    let target = parsed.get_pages()[&2];
    assert_eq!(dest[0].as_reference().unwrap(), target);
    assert_eq!(dest[1].as_name().unwrap(), b"Fit");
    assert!(dest_link.get(b"A").is_err());

    let highlight_id = ids[3];
    let edit_spec = dir.join("edit.json");
    let free_id = ids[0];
    let spec_text = serde_json::json!({
        "edits": [
            {"id": [free_id.0, free_id.1], "contents": "Changed", "fontSize": 18,
             "color": [0, 0, 1], "background": [1, 1, 0], "borderColor": null,
             "align": 2, "width": 1.5, "style": "S", "flags": 4, "author": "QA"},
            {"id": [highlight_id.0, highlight_id.1], "color": [0, 1, 0], "opacity": 0.5}
        ]
    });
    std::fs::write(&edit_spec, spec_text.to_string()).unwrap();
    let out2 = dir.join("out2.pdf");
    let result = run(&[
        "annotate".as_ref(),
        out1.as_os_str(),
        "--json".as_ref(),
        edit_spec.as_os_str(),
        "--out".as_ref(),
        out2.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved = std::fs::read(&out2).unwrap();
    assert!(saved.starts_with(&std::fs::read(&out1).unwrap()));
    let parsed = Document::load_mem(&saved).unwrap();
    let free = parsed.get_dictionary(free_id).unwrap();
    assert_eq!(free.get(b"Contents").unwrap().as_str().unwrap(), b"Changed");
    assert_eq!(free.get(b"Q").unwrap().as_i64().unwrap(), 2);
    assert_eq!(free.get(b"T").unwrap().as_str().unwrap(), b"QA");
    assert_eq!(free.get(b"F").unwrap().as_i64().unwrap(), 4);
    let da = String::from_utf8_lossy(free.get(b"DA").unwrap().as_str().unwrap()).into_owned();
    assert!(da.contains("/Helv 18 Tf"), "{da}");
    assert!(free.get(b"MK").is_ok());
    let highlight = parsed.get_dictionary(highlight_id).unwrap();
    assert!(highlight.get(b"AP").is_ok());
    assert_eq!(highlight.get(b"CA").unwrap().as_float().unwrap(), 0.5);
}

#[test]
fn rejects_invalid_link_and_freetext_specs() {
    let dir = work_dir("errors");
    let input = write_file(&dir, "in.pdf", &fixture());
    let out = dir.join("out.pdf");

    for spec_text in [
        r#"{"annotations":[{"type":"link","page":1,"rect":[10,10,100,30]}]}"#,
        r#"{"annotations":[{"type":"link","page":1,"rect":[10,10,100,30],
            "uri":"https://example.org","destPage":2}]}"#,
        r#"{"annotations":[{"type":"freetext","page":1,"rect":[10,10,100,30],"text":"x",
            "align":3}]}"#,
    ] {
        let spec = write_file(&dir, "spec.json", spec_text.as_bytes());
        let result = run(&[
            "annotate".as_ref(),
            input.as_os_str(),
            "--json".as_ref(),
            spec.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
        ]);
        assert!(!result.status.success(), "{spec_text}");
    }
    assert!(!out.exists());
}
