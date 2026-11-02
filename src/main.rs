use std::process::ExitCode;

const USAGE: &str = "\
torcular — a pure-Rust PDF engine

Usage:
  torcular info <file>                 show the header, size and page count (M0)
  torcular layout dump <file> [page]    dump the layout IR as JSON (M1)
  torcular render <file> [page]         rasterise a page (M2)
  torcular write <in> <out>             write a PDF (M3)
  torcular --help

`info`, `layout dump` and `write` are wired; `render` prints a placeholder
until its milestone lands.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("info") => match args.get(1) {
            Some(path) => info(path),
            None => {
                eprintln!("torcular info: missing file");
                ExitCode::from(2)
            }
        },
        Some("layout") => match args.get(1).map(String::as_str) {
            Some("dump") => match args.get(2) {
                Some(path) => {
                    let page = args
                        .get(3)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(1);
                    layout_dump(path, page)
                }
                None => {
                    eprintln!("torcular layout dump: missing file");
                    ExitCode::from(2)
                }
            },
            _ => {
                eprintln!("usage: torcular layout dump <file> [page]");
                ExitCode::from(2)
            }
        },
        Some("write") => match (args.get(1), args.get(2)) {
            (Some(input), Some(output)) => {
                let full = args.iter().any(|arg| arg == "--full");
                write_pdf(input, output, full)
            }
            _ => {
                eprintln!("usage: torcular write <in> <out> [--full]");
                ExitCode::from(2)
            }
        },
        Some("render") => {
            eprintln!("torcular: this command is not implemented yet (see docs/04-roadmap.md)");
            ExitCode::from(2)
        }
        Some(other) => {
            eprintln!("torcular: unknown command `{other}`\n");
            print!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn info(path: &str) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular info: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let Some(version) = file.version else {
        eprintln!("torcular info: {path}: no %PDF- header");
        return ExitCode::from(1);
    };

    let document = match file.document() {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular info: {path}: parse failed: {err}");
            return ExitCode::from(1);
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular info: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };

    println!("file:    {path}");
    println!("version: PDF {}.{}", version.major, version.minor);
    println!("bytes:   {}", file.len());
    println!("pages:   {}", info.pages.len());
    for page in &info.pages {
        let media = page.page_box.media;
        let crop = page.page_box.crop;
        println!(
            "page {}: media=[{:.3} {:.3} {:.3} {:.3}] crop=[{:.3} {:.3} {:.3} {:.3}] rotate={} user_unit={:.3}",
            page.index,
            points(media.left),
            points(media.bottom),
            points(media.right),
            points(media.top),
            points(crop.left),
            points(crop.bottom),
            points(crop.right),
            points(crop.top),
            page.page_box.rotate,
            points(page.page_box.user_unit_micro),
        );
    }
    for diagnostic in &info.diagnostics {
        eprintln!("warning: {diagnostic}");
    }
    ExitCode::SUCCESS
}

fn write_pdf(input: &str, output: &str, full: bool) -> ExitCode {
    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let options = torcular_write::WriteOptions {
        mode: if full {
            torcular_write::WriteMode::Full
        } else {
            torcular_write::WriteMode::Incremental
        },
        ..torcular_write::WriteOptions::default()
    };
    let written = match torcular_write::PdfWriter.write(&file, &options) {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular write: {output}: {err}");
        return ExitCode::from(1);
    }
    println!(
        "wrote {output} ({} bytes, {:?})",
        written.len(),
        options.mode
    );
    ExitCode::SUCCESS
}

fn layout_dump(path: &str, page_number: u32) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match file.document() {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: parse failed: {err}");
            return ExitCode::from(1);
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(page) = info.pages.iter().find(|page| page.index == page_number) else {
        eprintln!(
            "torcular layout dump: {path}: page {page_number} not found (1..={})",
            info.pages.len()
        );
        return ExitCode::from(1);
    };

    let mut interpreter = torcular_content::Interpreter::for_page(
        &document,
        page.object_id,
        page.index,
        page.page_box.clone(),
    );
    if let Err(err) = interpreter.run_page(&document, page.object_id) {
        eprintln!("torcular layout dump: {path}: {err}");
        return ExitCode::from(1);
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let layout = interpreter.finish();
    match serde_json::to_string_pretty(&layout) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("torcular layout dump: JSON: {err}");
            ExitCode::from(1)
        }
    }
}

fn points(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}
