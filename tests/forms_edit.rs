#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn fixture() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let page_id = document.new_object_id();
    let field = document.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("name"),
        "V" => Object::string_literal("old"),
        "Rect" => vec![10.into(), 10.into(), 110.into(), 30.into()],
        "P" => Object::Reference(page_id),
    });
    let content = document.add_object(Stream::new(dictionary! {}, Vec::new()));
    document.objects.insert(
        page_id,
        Object::Dictionary(dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => Object::Reference(content),
            "Annots" => vec![Object::Reference(field)],
        }),
    );
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let helv = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let acro = document.add_object(dictionary! {
        "Fields" => vec![Object::Reference(field)],
        "DA" => Object::string_literal("/Helv 12 Tf 0 g"),
        "DR" => dictionary! {
            "Font" => dictionary! { "Helv" => Object::Reference(helv) },
        },
        "NeedAppearances" => true,
    });
    let catalog = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
        "AcroForm" => Object::Reference(acro),
    });
    document.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "torcular-forms-edit-{}-{name}",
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
fn form_edit_spec_adds_updates_values_and_removes() {
    let dir = work_dir("roundtrip");
    let input = write_file(&dir, "in.pdf", &fixture());
    let original = std::fs::read(&input).unwrap();
    let spec = write_file(
        &dir,
        "spec.json",
        br#"{
            "fields": [
                {"name": "name", "flags": 0, "user_name": "Full name"},
                {"name": "fresh", "add_field": {"field_type": "text", "page": 0,
                    "rect": [20, 40, 220, 70]}, "flags": 0}
            ],
            "values": {"name": "updated"}
        }"#,
    );
    let out1 = dir.join("out1.pdf");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        spec.as_os_str(),
        "--out".as_ref(),
        out1.as_os_str(),
        "--incremental".as_ref(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(report["fields"], 2);
    assert_eq!(report["added"], 1);
    assert_eq!(report["removed"], 0);
    assert_eq!(report["values"], 1);
    assert_eq!(report["names"][1], "fresh");
    let saved = std::fs::read(&out1).unwrap();
    assert!(saved.starts_with(&original));
    let parsed = Document::load_mem(&saved).expect("parse out1");
    let fields = torcular_content::document_form_fields(&parsed);
    let name = fields.iter().find(|field| field.name == "name").unwrap();
    assert_eq!(name.value.as_deref(), Some("updated"));
    assert_eq!(name.user_name.as_deref(), Some("Full name"));
    assert!(fields.iter().any(|field| field.name == "fresh"));

    let remove = write_file(&dir, "remove.json", br#"[{"name":"name","remove_field":true}]"#);
    let out2 = dir.join("out2.pdf");
    let result = run(&[
        "forms".as_ref(),
        out1.as_os_str(),
        "--edit".as_ref(),
        remove.as_os_str(),
        "--out".as_ref(),
        out2.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(report["removed"], 1);
    let parsed = Document::load_mem(&std::fs::read(&out2).unwrap()).unwrap();
    let fields = torcular_content::document_form_fields(&parsed);
    assert!(fields.iter().all(|field| field.name != "name"));
    assert!(fields.iter().any(|field| field.name == "fresh"));
}

#[test]
fn form_edit_flatten_and_argument_errors() {
    let dir = work_dir("flatten");
    let input = write_file(&dir, "in.pdf", &fixture());
    let spec = write_file(&dir, "spec.json", br#"{"values":{"name":"baked"}}"#);
    let out = dir.join("flat.pdf");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        spec.as_os_str(),
        "--flatten".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let parsed = Document::load_mem(&std::fs::read(&out).unwrap()).unwrap();
    assert!(torcular_content::document_form_fields(&parsed).is_empty());

    let missing_out = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        spec.as_os_str(),
    ]);
    assert_eq!(missing_out.status.code(), Some(2));

    let bad_spec = write_file(&dir, "bad.json", b"{not-json}");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--edit".as_ref(),
        bad_spec.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert!(!result.status.success());
}

fn xfdf_fixture() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let page_id = document.new_object_id();
    let field = document.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("name"),
        "V" => Object::string_literal("old"),
        "Rect" => vec![10.into(), 10.into(), 110.into(), 30.into()],
        "P" => Object::Reference(page_id),
    });
    let highlight = document.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => vec![50.into(), 100.into(), 250.into(), 120.into()],
        "QuadPoints" => vec![
            50.into(), 120.into(), 250.into(), 120.into(),
            50.into(), 100.into(), 250.into(), 100.into(),
        ],
        "C" => vec![1.into(), 0.into(), 0.into()],
        "CA" => Object::Real(0.5),
        "F" => 4,
        "Contents" => Object::string_literal("keep"),
        "T" => Object::string_literal("Ada"),
        "Subj" => Object::string_literal("Review"),
        "NM" => Object::string_literal("hl-1"),
        "P" => Object::Reference(page_id),
    });
    let content = document.add_object(Stream::new(dictionary! {}, Vec::new()));
    document.objects.insert(
        page_id,
        Object::Dictionary(dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => Object::Reference(content),
            "Annots" => vec![Object::Reference(field), Object::Reference(highlight)],
        }),
    );
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let helv = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let acro = document.add_object(dictionary! {
        "Fields" => vec![Object::Reference(field)],
        "DA" => Object::string_literal("/Helv 12 Tf 0 g"),
        "DR" => dictionary! {
            "Font" => dictionary! { "Helv" => Object::Reference(helv) },
        },
        "NeedAppearances" => true,
    });
    let catalog = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
        "AcroForm" => Object::Reference(acro),
    });
    document.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture");
    bytes
}

#[test]
fn xfdf_round_trips_fields_and_annotations_incrementally() {
    let dir = work_dir("xfdf");
    let input = write_file(&dir, "in.pdf", &xfdf_fixture());
    let original = std::fs::read(&input).unwrap();
    let exported = dir.join("out.xfdf");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--xfdf-out".as_ref(),
        exported.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let xml = std::fs::read_to_string(&exported).unwrap();
    assert!(xml.contains("<fields>"), "{xml}");
    assert!(xml.contains("<value>old</value>"), "{xml}");
    assert!(xml.contains("<annots>"), "{xml}");
    assert!(xml.contains("<highlight "), "{xml}");
    assert!(xml.contains("name=\"hl-1\""), "{xml}");
    assert!(xml.contains("<contents>keep</contents>"), "{xml}");
    assert!(xml.contains("color=\"#ff0000\""), "{xml}");
    let changed = xml
        .replace("<value>old</value>", "<value>new</value>")
        .replace("<contents>keep</contents>", "<contents>updated</contents>")
        .replace("color=\"#ff0000\"", "color=\"#0000ff\"");
    let import_xml = write_file(&dir, "changed.xfdf", changed.as_bytes());
    let out = dir.join("out.pdf");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--xfdf-in".as_ref(),
        import_xml.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved = std::fs::read(&out).unwrap();
    assert!(saved.starts_with(&original), "incremental prefix preserved");
    let parsed = Document::load_mem(&saved).expect("parse out");
    let fields = torcular_content::document_form_fields(&parsed);
    assert_eq!(
        fields
            .iter()
            .find(|field| field.name == "name")
            .and_then(|field| field.value.as_deref()),
        Some("new")
    );
    let highlights: Vec<_> = torcular_content::document_annotations(&parsed)
        .into_iter()
        .filter(|annotation| annotation.subtype == "Highlight")
        .collect();
    assert_eq!(highlights.len(), 1);
    assert_eq!(highlights[0].name.as_deref(), Some("hl-1"));
    assert_eq!(highlights[0].contents.as_deref(), Some("updated"));
    assert_eq!(highlights[0].author.as_deref(), Some("Ada"));
    assert_eq!(highlights[0].subject.as_deref(), Some("Review"));
    assert_eq!(highlights[0].color, Some([0.0, 0.0, 1.0]));

    let flat = dir.join("flat.pdf");
    let result = run(&[
        "forms".as_ref(),
        input.as_os_str(),
        "--xfdf-in".as_ref(),
        import_xml.as_os_str(),
        "--out".as_ref(),
        flat.as_os_str(),
        "--flatten".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let parsed = Document::load_mem(&std::fs::read(&flat).unwrap()).unwrap();
    assert!(torcular_content::document_form_fields(&parsed).is_empty());
    assert!(torcular_content::document_annotations(&parsed)
        .into_iter()
        .any(|annotation| annotation.subtype == "Highlight"
            && annotation.contents.as_deref() == Some("updated")));
}
