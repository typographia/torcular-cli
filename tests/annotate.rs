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

#[test]
fn annotates_a_pdf_with_a_highlight() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-highlight-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("spec.json");
    let output = dir.join("out.pdf");
    std::fs::write(
        &spec,
        r#"{"annotations":[{"type":"highlight","page":1,
            "rects":[[50,700,300,720],[50,670,250,690]],
            "color":[1,1,0],"opacity":0.4,"contents":"note"}]}"#,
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
    let id = annots.last().unwrap().as_reference().unwrap();
    let dict = document.get_dictionary(id).unwrap();
    assert_eq!(
        dict.get(b"Subtype").unwrap().as_name().unwrap(),
        b"Highlight"
    );
    let quads = dict.get(b"QuadPoints").unwrap().as_array().unwrap();
    assert_eq!(quads.len(), 16);
    let rect = dict.get(b"Rect").unwrap().as_array().unwrap();
    let values = rect
        .iter()
        .map(|value| value.as_float().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(values, vec![50.0, 670.0, 300.0, 720.0]);
    let appearance = dict
        .get(b"AP")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"N")
        .unwrap()
        .as_reference()
        .unwrap();
    let stream = document
        .get_object(appearance)
        .unwrap()
        .as_stream()
        .unwrap();
    let content = String::from_utf8_lossy(&stream.content);
    assert!(content.contains(" re\nf"), "{content}");
    let resources = stream.dict.get(b"Resources").unwrap().as_dict().unwrap();
    let ext = resources.get(b"ExtGState").unwrap().as_dict().unwrap();
    let gs = ext.get(b"GS").unwrap().as_dict().unwrap();
    assert_eq!(gs.get(b"BM").unwrap().as_name().unwrap(), b"Multiply");
}

#[test]
fn annotates_a_pdf_with_a_text_stamp() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../torcular-content/tests/fixtures/a11y_160f.pdf");
    let dir = std::env::temp_dir().join(format!("torcular-stamp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("spec.json");
    let output = dir.join("out.pdf");
    std::fs::write(
        &spec,
        r#"{"annotations":[{"type":"textstamp","page":1,"rect":[60,600,240,650],
            "name":"Draft","text":"DRAFT (review)","color":[0.8,0.1,0.1]}]}"#,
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
    let id = annots.last().unwrap().as_reference().unwrap();
    let dict = document.get_dictionary(id).unwrap();
    assert_eq!(dict.get(b"Subtype").unwrap().as_name().unwrap(), b"Stamp");
    assert_eq!(dict.get(b"Name").unwrap().as_name().unwrap(), b"Draft");
    let appearance = dict
        .get(b"AP")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"N")
        .unwrap()
        .as_reference()
        .unwrap();
    let stream = document
        .get_object(appearance)
        .unwrap()
        .as_stream()
        .unwrap();
    let content = String::from_utf8_lossy(&stream.content);
    assert!(content.contains("(DRAFT \\(review\\)) Tj"), "{content}");
    let resources = stream.dict.get(b"Resources").unwrap().as_dict().unwrap();
    let fonts = resources.get(b"Font").unwrap().as_dict().unwrap();
    let font = fonts.get(b"F1").unwrap().as_reference().unwrap();
    let font = document.get_dictionary(font).unwrap();
    assert_eq!(
        font.get(b"BaseFont").unwrap().as_name().unwrap(),
        b"Helvetica"
    );
}
