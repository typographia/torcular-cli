use std::path::PathBuf;
use std::process::Command;

#[test]
fn annotates_a_pdf_with_ink_caret_and_stamp() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-annot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("spec.json");
    let output = dir.join("out.pdf");
    std::fs::write(
        &spec,
        r#"{"annotations":[
          {"type":"ink","page":1,"rect":[10,10,120,120],
           "strokes":[[[20,20],[60,80],[100,30]]],"color":[1,0,0],"width":2},
          {"type":"caret","page":1,"rect":[140,20,152,44]},
          {"type":"stamp","page":1,"rect":[200,200,320,260],
           "name":"Draft","appearance":"q 1 0 0 rg 0 0 120 60 re f Q"}
        ]}"#,
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_torcular"))
        .arg("annotate")
        .arg(&fixture)
        .arg("--json")
        .arg(&spec)
        .arg("--out")
        .arg(&output)
        .output()
        .expect("run torcular annotate");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let document = torcular_syntax::lopdf::Document::load(&output).expect("output parses");
    let page_id = *document.get_pages().get(&1).expect("page 1");
    let page = document.get_dictionary(page_id).unwrap();
    let annots = page.get(b"Annots").unwrap().as_array().unwrap();
    assert!(annots.len() >= 3);
    let mut subtypes = Vec::new();
    for annot in &annots[annots.len() - 3..] {
        let id = annot.as_reference().unwrap();
        let dict = document.get_dictionary(id).unwrap();
        subtypes.push(
            String::from_utf8_lossy(dict.get(b"Subtype").unwrap().as_name().unwrap()).into_owned(),
        );
    }
    assert_eq!(subtypes, ["Ink", "Caret", "Stamp"]);
}
