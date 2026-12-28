#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Dictionary, Document, Object, Stream};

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
        "torcular-pages-edit-{}-{name}",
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

fn page_dict(bytes: &[u8], page: u32) -> Dictionary {
    let document = Document::load_mem(bytes).expect("parse output");
    let id = document.get_pages()[&page];
    document.get_dictionary(id).expect("page dict").clone()
}

#[test]
fn page_insert_import_labels_actions_and_transitions() {
    let dir = work_dir("properties");
    let input = write_file(&dir, "in.pdf", &fixture(3));
    let source = write_file(&dir, "source.pdf", &fixture(2));

    let inserted_path = dir.join("inserted.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--insert-blank".as_ref(),
        "--before".as_ref(),
        "2".as_ref(),
        "--width".as_ref(),
        "300".as_ref(),
        "--out".as_ref(),
        inserted_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let inserted = std::fs::read(&inserted_path).expect("inserted");
    let parsed = Document::load_mem(&inserted).expect("parse inserted");
    assert_eq!(parsed.get_pages().len(), 4);
    let id = parsed.get_pages()[&2];
    assert_eq!(
        parsed
            .get_dictionary(id)
            .unwrap()
            .get(b"MediaBox")
            .unwrap()
            .as_array()
            .unwrap()[2]
            .as_float()
            .unwrap(),
        300.0
    );

    let imported_path = dir.join("imported.pdf");
    let result = run(&[
        "pages".as_ref(),
        inserted_path.as_os_str(),
        "--import".as_ref(),
        source.as_os_str(),
        "--pages".as_ref(),
        "1-2".as_ref(),
        "--out".as_ref(),
        imported_path.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let imported = std::fs::read(&imported_path).expect("imported");
    assert!(imported.starts_with(&inserted));
    assert_eq!(Document::load_mem(&imported).unwrap().get_pages().len(), 6);

    let labels = write_file(&dir, "labels.json", br#"["Cover","1","2","3"]"#);
    let labeled_path = dir.join("labeled.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-labels".as_ref(),
        labels.as_os_str(),
        "--out".as_ref(),
        labeled_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let labeled = std::fs::read(&labeled_path).unwrap();
    let parsed = Document::load_mem(&labeled).unwrap();
    let catalog = parsed.catalog().unwrap();
    let labels_dict = match catalog.get(b"PageLabels").unwrap() {
        Object::Dictionary(dict) => dict.clone(),
        Object::Reference(id) => parsed.get_dictionary(*id).unwrap().clone(),
        other => panic!("unexpected PageLabels: {other:?}"),
    };
    assert_eq!(labels_dict.get(b"Nums").unwrap().as_array().unwrap().len(), 8);

    let tabbed_path = dir.join("tabbed.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--tab-order".as_ref(),
        "R".as_ref(),
        "--page".as_ref(),
        "2".as_ref(),
        "--out".as_ref(),
        tabbed_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let tabbed = std::fs::read(&tabbed_path).unwrap();
    assert_eq!(
        page_dict(&tabbed, 2).get(b"Tabs").unwrap().as_name().unwrap(),
        b"R"
    );

    let acted_path = dir.join("acted.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--page-action".as_ref(),
        "open".as_ref(),
        "--page".as_ref(),
        "1".as_ref(),
        "--script".as_ref(),
        "app.alert(1)".as_ref(),
        "--out".as_ref(),
        acted_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let acted = std::fs::read(&acted_path).unwrap();
    let parsed = Document::load_mem(&acted).unwrap();
    let page_one = parsed.get_pages()[&1];
    let page = parsed.get_dictionary(page_one).unwrap();
    let aa = page.get_deref(b"AA", &parsed).unwrap().as_dict().unwrap();
    let open = aa.get_deref(b"O", &parsed).unwrap().as_dict().unwrap();
    assert_eq!(open.get(b"S").unwrap().as_name().unwrap(), b"JavaScript");

    let cleared_path = dir.join("cleared.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--page-action".as_ref(),
        "open".as_ref(),
        "--page".as_ref(),
        "1".as_ref(),
        "--clear-action".as_ref(),
        "--out".as_ref(),
        cleared_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let cleared = std::fs::read(&cleared_path).unwrap();
    assert!(page_dict(&cleared, 1).get(b"AA").is_err());

    let transitioned_path = dir.join("transitioned.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--transition".as_ref(),
        "Dissolve".as_ref(),
        "--duration".as_ref(),
        "4".as_ref(),
        "--trans-duration".as_ref(),
        "0.5".as_ref(),
        "--pages".as_ref(),
        "1-2".as_ref(),
        "--out".as_ref(),
        transitioned_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let transitioned = std::fs::read(&transitioned_path).unwrap();
    for page in 1..=2 {
        let dict = page_dict(&transitioned, page);
        assert!(dict.get(b"Trans").is_ok());
        assert_eq!(dict.get(b"Dur").unwrap().as_float().unwrap(), 4.0);
    }
    assert!(page_dict(&transitioned, 3).get(b"Trans").is_err());

    let removed_path = dir.join("removed.pdf");
    let result = run(&[
        "pages".as_ref(),
        transitioned_path.as_os_str(),
        "--transition".as_ref(),
        "none".as_ref(),
        "--out".as_ref(),
        removed_path.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let removed = std::fs::read(&removed_path).unwrap();
    for page in 1..=3 {
        let dict = page_dict(&removed, page);
        assert!(dict.get(b"Trans").is_err());
        assert!(dict.get(b"Dur").is_err());
    }
}

#[test]
fn page_property_argument_errors_exit_2() {
    let dir = work_dir("errors");
    let input = write_file(&dir, "in.pdf", &fixture(3));
    let source = write_file(&dir, "source.pdf", &fixture(2));
    let out = dir.join("out.pdf");

    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--import".as_ref(),
        source.as_os_str(),
        "--pages".as_ref(),
        "1,3".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(2));

    let bad_labels = write_file(&dir, "bad.json", b"{not-json}");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-labels".as_ref(),
        bad_labels.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(2));

    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--tab-order".as_ref(),
        "R".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(2));

    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--page-action".as_ref(),
        "open".as_ref(),
        "--page".as_ref(),
        "1".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(result.status.code(), Some(2));

    assert!(!out.exists());
}

#[test]
fn page_box_edit_round_trips_and_validates() {
    let dir = work_dir("boxes");
    let input = write_file(&dir, "in.pdf", &fixture(3));
    let out1 = dir.join("timmed.pdf");
    let result = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-box".as_ref(),
        "trim".as_ref(),
        "--rect".as_ref(),
        "10,10,600,780".as_ref(),
        "--pages".as_ref(),
        "1-2".as_ref(),
        "--out".as_ref(),
        out1.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let trimmed = std::fs::read(&out1).unwrap();
    for page in 1..=2 {
        let dict = page_dict(&trimmed, page);
        let rect = dict.get(b"TrimBox").unwrap().as_array().unwrap();
        assert_eq!(rect[0].as_float().unwrap(), 10.0);
        assert_eq!(rect[2].as_float().unwrap(), 600.0);
        assert_eq!(rect[3].as_float().unwrap(), 780.0);
    }
    assert!(page_dict(&trimmed, 3).get(b"TrimBox").is_err());

    let out2 = dir.join("cropped.pdf");
    let result = run(&[
        "pages".as_ref(),
        out1.as_os_str(),
        "--set-box".as_ref(),
        "CropBox".as_ref(),
        "--rect".as_ref(),
        "20,20,580,760".as_ref(),
        "--out".as_ref(),
        out2.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let cropped = std::fs::read(&out2).unwrap();
    assert!(cropped.starts_with(&trimmed));
    for page in 1..=3 {
        let dict = page_dict(&cropped, page);
        assert_eq!(
            dict.get(b"CropBox").unwrap().as_array().unwrap()[0]
                .as_float()
                .unwrap(),
            20.0
        );
    }

    let invalid_rect = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-box".as_ref(),
        "media".as_ref(),
        "--rect".as_ref(),
        "10,10,10,20".as_ref(),
        "--out".as_ref(),
        out2.as_os_str(),
    ]);
    assert_eq!(invalid_rect.status.code(), Some(2));

    let unknown_box = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-box".as_ref(),
        "bogus".as_ref(),
        "--rect".as_ref(),
        "0,0,100,100".as_ref(),
        "--out".as_ref(),
        out2.as_os_str(),
    ]);
    assert!(!unknown_box.status.success());

    let non_contiguous = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--set-box".as_ref(),
        "crop".as_ref(),
        "--rect".as_ref(),
        "0,0,100,100".as_ref(),
        "--pages".as_ref(),
        "1,3".as_ref(),
        "--out".as_ref(),
        out2.as_os_str(),
    ]);
    assert_eq!(non_contiguous.status.code(), Some(2));
}
