#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

fn fixture() -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let content = document.add_object(Stream::new(dictionary! {}, Vec::new()));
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
        "torcular-js-edit-{}-{name}",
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
fn edits_and_removes_document_actions_and_scripts() {
    let dir = work_dir("roundtrip");
    let input = write_file(&dir, "in.pdf", &fixture());
    let original = std::fs::read(&input).unwrap();

    let acted = dir.join("acted.pdf");
    let result = run(&[
        "js".as_ref(),
        input.as_os_str(),
        "--set-action".as_ref(),
        "WillSave".as_ref(),
        "--script".as_ref(),
        "app.alert(1)".as_ref(),
        "--out".as_ref(),
        acted.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let acted_bytes = std::fs::read(&acted).unwrap();
    assert!(acted_bytes.starts_with(&original));
    let parsed = Document::load_mem(&acted_bytes).unwrap();
    let catalog = parsed.catalog().unwrap();
    let aa = catalog.get(b"AA").unwrap().as_dict().unwrap();
    let save = aa.get(b"WS").unwrap().as_dict().unwrap();
    assert_eq!(save.get(b"S").unwrap().as_name().unwrap(), b"JavaScript");
    assert_eq!(save.get(b"JS").unwrap().as_str().unwrap(), b"app.alert(1)");

    let scripted = dir.join("scripted.pdf");
    let result = run(&[
        "js".as_ref(),
        acted.as_os_str(),
        "--set-script".as_ref(),
        "init".as_ref(),
        "--script".as_ref(),
        "app.alert(2)".as_ref(),
        "--out".as_ref(),
        scripted.as_os_str(),
        "--incremental".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let scripted_bytes = std::fs::read(&scripted).unwrap();
    assert!(scripted_bytes.starts_with(&acted_bytes));
    let parsed = Document::load_mem(&scripted_bytes).unwrap();
    let names = parsed
        .catalog()
        .unwrap()
        .get(b"Names")
        .unwrap()
        .as_dict()
        .unwrap()
        .clone();
    let js = names
        .get(b"JavaScript")
        .unwrap()
        .as_dict()
        .unwrap()
        .clone();
    let pairs = js.get(b"Names").unwrap().as_array().unwrap();
    assert_eq!(pairs[0].as_str().unwrap(), b"init");

    let cleared_action = dir.join("no-action.pdf");
    let result = run(&[
        "js".as_ref(),
        scripted.as_os_str(),
        "--remove-action".as_ref(),
        "WillSave".as_ref(),
        "--out".as_ref(),
        cleared_action.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let parsed = Document::load_mem(&std::fs::read(&cleared_action).unwrap()).unwrap();
    assert!(parsed.catalog().unwrap().get(b"AA").is_err());

    let cleared_script = dir.join("no-script.pdf");
    let result = run(&[
        "js".as_ref(),
        scripted.as_os_str(),
        "--remove-script".as_ref(),
        "init".as_ref(),
        "--out".as_ref(),
        cleared_script.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let parsed = Document::load_mem(&std::fs::read(&cleared_script).unwrap()).unwrap();
    let names = parsed
        .catalog()
        .unwrap()
        .get(b"Names")
        .unwrap()
        .as_dict()
        .unwrap();
    assert!(names.get(b"JavaScript").is_err());
}

#[test]
fn js_edit_argument_errors_exit_2() {
    let dir = work_dir("errors");
    let input = write_file(&dir, "in.pdf", &fixture());
    let out = dir.join("out.pdf");

    let missing_script = run(&[
        "js".as_ref(),
        input.as_os_str(),
        "--set-action".as_ref(),
        "WillSave".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(missing_script.status.code(), Some(2));

    let combination = run(&[
        "js".as_ref(),
        input.as_os_str(),
        "--set-action".as_ref(),
        "WillSave".as_ref(),
        "--script".as_ref(),
        "x".as_ref(),
        "--set-script".as_ref(),
        "init".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(combination.status.code(), Some(2));

    let missing_out = run(&[
        "js".as_ref(),
        input.as_os_str(),
        "--set-script".as_ref(),
        "init".as_ref(),
        "--script".as_ref(),
        "x".as_ref(),
    ]);
    assert_eq!(missing_out.status.code(), Some(2));
    assert!(!out.exists());
}
