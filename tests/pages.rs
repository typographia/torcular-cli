#![cfg(feature = "edit")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

/// Builds `pages` pages whose content streams read `Page <n>`.
fn fixture(prefix: &str, pages: u32) -> Vec<u8> {
    let mut document = Document::new();
    let pages_id = document.new_object_id();
    let mut kids = Vec::new();
    for number in 1..=pages {
        let content = format!("BT 12 Tf 72 720 Td ({prefix}{number}) Tj ET").into_bytes();
        let content_id = document.add_object(Stream::new(dictionary! {}, content));
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "Contents" => Object::Reference(content_id),
        });
        kids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => i64::from(pages),
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    document.trailer.set("Root", Object::Reference(catalog_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialise fixture");
    bytes
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "torcular-pages-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write fixture");
    path
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_torcular"))
        .args(args)
        .output()
        .expect("run torcular")
}

fn contents(path: &Path) -> Vec<Vec<u8>> {
    let document = Document::load(path).expect("output parses");
    document
        .get_pages()
        .values()
        .map(|id| document.get_page_content(*id))
        .collect()
}

fn rotate(path: &Path, page: u32) -> Option<i64> {
    let document = Document::load(path).expect("output parses");
    let id = *document.get_pages().get(&page).expect("page");
    document
        .get_dictionary(id)
        .expect("page dict")
        .get(b"Rotate")
        .ok()
        .and_then(|value| value.as_i64().ok())
}

#[test]
fn extract_writes_the_selected_pages_in_order() {
    let dir = work_dir("extract");
    let input = write_fixture(&dir, "in.pdf", &fixture("Page ", 3));
    let output = dir.join("out.pdf");
    let run = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--extract".as_ref(),
        "1,3".as_ref(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let contents = contents(&output);
    assert_eq!(contents.len(), 2);
    assert!(String::from_utf8_lossy(&contents[0]).contains("(Page 1) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[1]).contains("(Page 3) Tj ET"));
}

#[test]
fn remove_drops_the_named_page_and_keeps_the_rest() {
    let dir = work_dir("remove");
    let input = write_fixture(&dir, "in.pdf", &fixture("Page ", 3));
    let output = dir.join("out.pdf");
    let run = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--remove".as_ref(),
        "2".as_ref(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let contents = contents(&output);
    assert_eq!(contents.len(), 2);
    assert!(String::from_utf8_lossy(&contents[0]).contains("(Page 1) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[1]).contains("(Page 3) Tj ET"));
}

#[test]
fn rotate_sets_the_page_rotate_entry() {
    let dir = work_dir("rotate");
    let input = write_fixture(&dir, "in.pdf", &fixture("Page ", 3));
    let output = dir.join("out.pdf");
    let run = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--rotate".as_ref(),
        "90".as_ref(),
        "--pages".as_ref(),
        "2".as_ref(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(contents(&output).len(), 3);
    assert_eq!(rotate(&output, 2), Some(90));
    assert_eq!(rotate(&output, 1), None);
}

#[test]
fn move_reorders_the_pages() {
    let dir = work_dir("move");
    let input = write_fixture(&dir, "in.pdf", &fixture("Page ", 3));
    let output = dir.join("out.pdf");
    let run = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--move".as_ref(),
        "3".as_ref(),
        "--to".as_ref(),
        "1".as_ref(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let contents = contents(&output);
    assert_eq!(contents.len(), 3);
    assert!(String::from_utf8_lossy(&contents[0]).contains("(Page 3) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[1]).contains("(Page 1) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[2]).contains("(Page 2) Tj ET"));
}

#[test]
fn merge_concatenates_documents_in_order() {
    let dir = work_dir("merge");
    let first = write_fixture(&dir, "a.pdf", &fixture("A", 3));
    let second = write_fixture(&dir, "b.pdf", &fixture("B", 1));
    let output = dir.join("out.pdf");
    let run = run(&[
        "pages".as_ref(),
        "--merge".as_ref(),
        first.as_os_str(),
        second.as_os_str(),
        "--out".as_ref(),
        output.as_os_str(),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let contents = contents(&output);
    assert_eq!(contents.len(), 4);
    assert!(String::from_utf8_lossy(&contents[0]).contains("(A1) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[2]).contains("(A3) Tj ET"));
    assert!(String::from_utf8_lossy(&contents[3]).contains("(B1) Tj ET"));
}

#[test]
fn missing_out_is_bad_usage() {
    let dir = work_dir("usage");
    let input = write_fixture(&dir, "in.pdf", &fixture("Page ", 3));
    let run = run(&[
        "pages".as_ref(),
        input.as_os_str(),
        "--remove".as_ref(),
        "2".as_ref(),
    ]);
    assert_eq!(run.status.code(), Some(2));
}
