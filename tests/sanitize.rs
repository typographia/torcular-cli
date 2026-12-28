#![cfg(feature = "edit")]

use std::path::PathBuf;
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream, StringFormat};

fn fixture() -> Vec<u8> {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let metadata_id = document.add_object(Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        b"<x:xmpmeta/>".to_vec(),
    ));
    let info_id = document.add_object(dictionary! {
        "Title" => Object::String(b"Sanitize fixture".to_vec().into(), StringFormat::Literal),
    });
    let action_id = document.add_object(dictionary! {
        "Type" => "Action",
        "S" => "JavaScript",
        "JS" => Object::String(b"app.alert(1)".to_vec().into(), StringFormat::Literal),
    });
    let note_id = document.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => vec![0.into(), 0.into(), 20.into(), 20.into()],
    });
    let names_id = document.add_object(dictionary! {
        "JavaScript" => Object::Dictionary(dictionary! {}),
        "Dests" => Object::Dictionary(dictionary! {}),
    });
    let content_id = document.add_object(Stream::new(dictionary! {}, b"q Q".to_vec()));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => Object::Reference(content_id),
        "Annots" => Object::Array(vec![Object::Reference(note_id)]),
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
        "Metadata" => Object::Reference(metadata_id),
        "OpenAction" => Object::Reference(action_id),
        "Names" => Object::Reference(names_id),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    document.trailer.set("Info", Object::Reference(info_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("torcular-sanitize-{}-{name}", std::process::id()));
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
fn sanitize_strips_metadata_and_javascript_by_default() {
    let dir = work_dir("defaults");
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, fixture()).expect("fixture");
    let result = run(&[
        "sanitize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("sanitize JSON");
    assert!(report["removedMetadata"].as_u64().unwrap() >= 2, "{report}");
    assert!(
        report["removedJavascript"].as_u64().unwrap() >= 2,
        "{report}"
    );
    assert_eq!(report["removedAnnotations"], 0);
    assert!(report["removedObjects"].as_u64().unwrap() >= 3);
    let bytes = std::fs::read(&output).expect("output");
    assert_eq!(
        report["outputBytes"].as_u64().unwrap() as usize,
        bytes.len()
    );
    let parsed = Document::load_mem(&bytes).expect("output parses");
    assert!(parsed.trailer.get(b"Info").is_err());
    let catalog = parsed.catalog().expect("catalog");
    assert!(catalog.get(b"Metadata").is_err());
    assert!(catalog.get(b"OpenAction").is_err());
    let names = catalog
        .get_deref(b"Names", &parsed)
        .expect("names")
        .as_dict()
        .expect("names dict");
    assert!(names.get(b"JavaScript").is_err());
    assert!(names.get(b"Dests").is_ok());
    let page_id = *parsed.get_pages().get(&1).unwrap();
    let annots = parsed
        .get_dictionary(page_id)
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(annots.len(), 1);
}

#[test]
fn sanitize_keep_flags_and_annotation_removal_are_independent() {
    let dir = work_dir("keeping");
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, fixture()).expect("fixture");
    let result = run(&[
        "sanitize".as_ref(),
        input.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
        "--keep-metadata".as_ref(),
        "--keep-javascript".as_ref(),
        "--remove-annotations".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("sanitize JSON");
    assert_eq!(report["removedMetadata"], 0);
    assert_eq!(report["removedJavascript"], 0);
    assert_eq!(report["removedAnnotations"], 1);
    let parsed = Document::load_mem(&std::fs::read(&output).unwrap()).expect("output parses");
    assert!(parsed.trailer.get(b"Info").is_ok());
    let catalog = parsed.catalog().unwrap();
    assert!(catalog.get(b"Metadata").is_ok());
    assert!(catalog.get(b"OpenAction").is_ok());
    let page_id = *parsed.get_pages().get(&1).unwrap();
    assert!(parsed
        .get_dictionary(page_id)
        .unwrap()
        .get(b"Annots")
        .is_err());
}
