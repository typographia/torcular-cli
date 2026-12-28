//! Fast document triage for batch/scan workflows (`inspect [--look]`).

use crate::*;

pub(crate) fn inspect(path: &str, args: &[String]) -> ExitCode {
    let look = args.iter().any(|arg| arg == "--look");
    let json = args.iter().any(|arg| arg == "--json");
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular inspect: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let size = bytes.len();
    let encrypted = bytes
        .windows(b"/Encrypt".len())
        .any(|window| window == b"/Encrypt");
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular inspect: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let metadata = document.metadata().unwrap_or_default();
    let tagged = matches!(document.structure(), Ok(Some(_)));
    let xfa = matches!(document.xfa_form(), Ok(Some(_)));
    let mut pages = Vec::new();
    let mut scanned_pages = 0usize;
    if look {
        let graph = match document.graph() {
            Ok(graph) => graph,
            Err(error) => {
                eprintln!("torcular inspect: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let search = torcular_content::FontSearch::default();
        let mut font_cache = torcular_content::FontCache::new();
        for page in document.pages() {
            let layout = match torcular_engine::text_page_layout_for(
                page,
                &graph,
                false,
                true,
                wrap_fixed_default(args),
                &search,
                &mut font_cache,
            ) {
                Ok(layout) => layout,
                Err(_) => {
                    pages.push(serde_json::json!({
                        "page": page.index,
                        "textChars": 0,
                        "textLines": 0,
                        "images": 0,
                        "scanLikely": false,
                        "error": true,
                    }));
                    continue;
                }
            };
            let text_page = layout.build_pdfium_text_page();
            let mut text_chars = 0usize;
            let mut text_lines = 0usize;
            for line in &text_page.lines {
                let chars = line
                    .text
                    .chars()
                    .filter(|character| !character.is_whitespace())
                    .count();
                if chars > 0 {
                    text_lines += 1;
                    text_chars += chars;
                }
            }
            let images = document
                .page_images(page.index, &torcular_render::CpuImageRasterizer)
                .map(|images| images.len())
                .unwrap_or(0);
            let scan_likely = images > 0 && text_chars < 20;
            if scan_likely {
                scanned_pages += 1;
            }
            pages.push(serde_json::json!({
                "page": page.index,
                "textChars": text_chars,
                "textLines": text_lines,
                "images": images,
                "scanLikely": scan_likely,
            }));
        }
    }
    if json {
        let payload = serde_json::json!({
            "file": path,
            "sizeBytes": size,
            "version": document.version(),
            "pageCount": document.page_count(),
            "title": metadata.title,
            "encrypted": encrypted,
            "tagged": tagged,
            "xfa": xfa,
            "look": if look {
                serde_json::json!({
                    "scannedPages": scanned_pages,
                    "pages": pages,
                })
            } else {
                serde_json::Value::Null
            },
        });
        return match print_json_pretty(&payload) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular inspect: JSON: {error}");
                ExitCode::from(1)
            }
        };
    }
    println!("file: {path}");
    println!("version: {}", document.version());
    println!("size: {size} bytes");
    println!("pages: {}", document.page_count());
    if let Some(title) = metadata.title.as_deref() {
        println!("title: {title}");
    }
    println!("tagged: {tagged}");
    println!("xfa: {xfa}");
    println!("encrypted: {encrypted}");
    if look {
        println!("scanned pages: {scanned_pages}/{}", pages.len());
        for page in &pages {
            println!(
                "  page {}: chars {} lines {} images {} scan_likely {}",
                page.get("page").and_then(|value| value.as_u64()).unwrap_or(0),
                page.get("textChars").and_then(|value| value.as_u64()).unwrap_or(0),
                page.get("textLines").and_then(|value| value.as_u64()).unwrap_or(0),
                page.get("images").and_then(|value| value.as_u64()).unwrap_or(0),
                page.get("scanLikely").and_then(|value| value.as_bool()).unwrap_or(false),
            );
        }
    }
    ExitCode::SUCCESS
}
