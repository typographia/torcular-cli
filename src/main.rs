use std::io::Write as _;
use std::process::ExitCode;

use torcular_syntax::Object;

const USAGE: &str = "\
torcular — a pure-Rust PDF engine

Usage:
  torcular info <file>                 show the header, size and page count (M0)
  torcular display <file> [page]        dump the display IR (draw list) for debugging
                     [--json | --hash | --stats] [--depth N]
  torcular layout dump <file> [page]    dump the layout IR as JSON (M1)
                     [--font-dir DIR] [--eager] [--items] [--xfa-no-wrap-fixed]
  torcular layout items <file> [page]   item-level layout for translation/OCR fusion
                     (schema torcular.layout-items.v4)
  torcular layout regions <file> [page] text lines plus preserved graphic regions
                     (schema torcular.layout-regions.v1)
  torcular layout detect <file> [page]  PP-DocLayoutV4 ONNX layout detection (alias: layout-head)
                     --model M.onnx [--labels LABELS] [--dpi 150] [--score 0.5]
                     [--ep cpu|directml|cuda|openvino|xnnpack|vulkan]
                     [--dylib LIB] [--threads N] [--out regions.json]
                     [--draw out.svg|out.png] [--pages N[-M],...]
  torcular text <file> [page]           extract line text (M1)
                     [--json | --map [--blocks] | --chunks] [--font-dir DIR] [--pages N[-M],...]
                     [--order pdfium|structure|pdfcraft] [--eager] [--xfa-no-wrap-fixed]
                     [--pubsec-key PEM]
  torcular search <file> <query>        find text lines (M1)
                     [--json] [--font-dir DIR] [--pages N[-M],...]
                     [--order pdfium|structure|pdfcraft]
  torcular outline <file>               list bookmarks/outlines
                     [--json]
  torcular links <file>                 list link annotations
                     [--json]
  torcular annotate <file> --json SPEC --out PDF
                    [--incremental]   create Ink/Caret/Stamp/Highlight/Text/
                                      Underline/StrikeOut/Squiggly/Square/Circle/
                                      Line/Polygon/PolyLine annotations and edit
                                      existing ones (SPEC `edits` array, --edit)
  torcular forms <file>                 list AcroForm fields and their /AA scripts
                     [--json] [--xfdf-out FILE | --xfdf-in FILE --out PDF]
                     [--rv-appearance --out PDF]
                     [--json]
  torcular signatures <file>            list signature fields and verify detached CMS
                    [--json] [--trust-store FILE] [--ocsp DER]...
                    [--trust-sha256 HASH]...
  torcular signatures <file> --sign KEY.pem [--cert CERT.pem] --out PDF
                    [--reason R] [--location L] [--field NAME]
                                       create a PAdES-Basic signature incrementally
  torcular attachments <file>           list embedded files
                     [--json] [--save DIR]
  torcular metadata <file>              show /Info merged with XMP
                     [--json]
                     --set Title=TEXT --set Author=TEXT ... --out PDF
                     --set-xmp PACKET.xml --out PDF
                     --sync-xmp --out PDF
                                        set only the named /Info keys, replace
                                        the XMP packet, or regenerate it from
                                        /Info
  torcular structure <file>             dump the Tagged PDF structure tree
                     [--json] [--page N]
  torcular a11y <file>                  accessibility report over the structure tree
                     [--json]
  torcular manifest <file>              canonical content hash manifest
                     [--json]
  torcular js <file>                    list field JavaScript actions
                     [--json] [--field NAME --run calculate|format|validate|keystroke]
                     [--actions [--json]] [--run open]
                                        (--run needs the js-qjs cargo feature)
  torcular xfa <file>                   read static XFA packets and data
                     [--json] [--packet NAME]
  torcular export <file> --out DIR [--dpi 144] [--pages N[-M],...] [--prefix NAME]
                                        export pages as PNG files
  torcular images <file> --out DIR [--pages N[-M],...] [--format png|raw]
                                        extract image XObjects as PNG (RGBA8) or
                                        raw stream payloads
  torcular render <file> [page] --out page.png [--dpi 144]  rasterise a page (M2)
                     [--font-dir DIR] [--eager] [--fast-png] [--xfa-no-wrap-fixed]
                     [--parallel N]     native horizontal-band scheduling (default: auto, <=4)
                     [--type-map FILE]   write a content-kind map (text/image/vector/tiling/shading)
                     [--annotations screen|print|all]  annotation /F visibility mode
  torcular write <in> <out>             write a PDF (M3)
                     [--xfa-pages [--keep-xfa] [--xfa-no-wrap-fixed]]
  torcular redact <in> --out OUT.pdf [--annotations]
                     [--region PAGE:LEFT,BOTTOM,RIGHT,TOP ...] [--fill R,G,B] [--json]
                                        apply redactions: remove text and image
                                        objects under the boxes, drop intersecting
                                        annotations, paint an opaque fill
  torcular pages <in> --extract 1-3,7 --out OUT.pdf
  torcular pages <in> --remove 4 --out OUT.pdf [--incremental]
  torcular pages <in> --rotate 90 --pages 1-3 --out OUT.pdf [--incremental]
  torcular pages <in> --move 7 --to 1 --out OUT.pdf [--incremental]
  torcular pages --merge a.pdf b.pdf c.pdf --out OUT.pdf
                                         page operations; specs are 1-based
                                         (1-3,7); extract/merge write a new file
  torcular overlay <in> <out> --text T [--page N --x X --y Y --size S --font FONT.ttf]
                                        append a text overlay (M3/M4)
  torcular translate <in> <out> --map MAP.json [--font FONT.ttf]
                     [--font-dir DIR] [--reflow] [--bilingual] [--in-place]
                     [--surgical] [--shaped-measure] [--xfa-datasets]
                     [--incremental] [--pages N[-M],...] [--report FILE] [--dry-run] [--verify]
                     [--qa] [--qa-strict] [--qa-tolerance F] [--qa-dpi D]
                                        translation (M4)
                     --shaped-measure  measure wrapped lines with rustybuzz
                     shaped advances instead of per-character ones, and paint
                     the same kern as TJ adjustments on plain one-to-one runs
                     (opt-in; ligatures and joined scripts stay unshaped)
                     --qa renders source and output at one dpi and reports the
                     pixel diff outside the translated boxes plus per-placement IoU
  torcular translate-dual <in> <out> --font FONT.ttf [--seed N]
                     [--scale-floor F] [--line-skip F] [--report FILE]
                     [--stage pages|pairs|inspect|write] [--pairs FILE]
                     [--verify]
                                        whole-page dual translation (M4)
  torcular --help

Reading commands accept `--password PASSWORD` for encrypted PDFs.
`text`, `layout dump` and `render` use the on-demand reader by default;
`--eager` (or `TORCULAR_EAGER=1`) loads the whole file instead when CPU time
matters more than peak memory.
`info`, `layout dump`, `text`, `search`, `forms`, `js`, `xfa`, `structure`,
`render`, `write`, `pages`, `overlay`, `translate` and `translate-dual` are wired.
";

#[cfg(any(feature = "layout-head", test))]
mod layout_args;
#[cfg(any(feature = "layout-head", test))]
mod layout_decoder;
#[cfg(any(feature = "layout-head", test))]
mod layout_draw;
#[cfg(any(feature = "layout-head", test))]
mod layout_labels;
#[cfg(any(feature = "layout-head", test))]
mod layout_svg;

#[cfg(feature = "layout-head")]
mod layout_head;

mod qa;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("info") => match args.get(1) {
            Some(path) => info(path, &args),
            None => {
                eprintln!("torcular info: missing file");
                ExitCode::from(2)
            }
        },
        Some("display") => match args.get(1) {
            Some(path) => show_display(path, &args),
            None => {
                eprintln!("torcular display: missing file");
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
                    layout_dump(path, page, &args, LayoutMode::Dump)
                }
                None => {
                    eprintln!("torcular layout dump: missing file");
                    ExitCode::from(2)
                }
            },
            Some("items") => match args.get(2) {
                Some(path) => {
                    let page = args
                        .get(3)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(1);
                    layout_dump(path, page, &args, LayoutMode::Items)
                }
                None => {
                    eprintln!("torcular layout items: missing file");
                    ExitCode::from(2)
                }
            },
            Some("regions") => match args.get(2) {
                Some(path) => {
                    let page = args
                        .get(3)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(1);
                    layout_dump(path, page, &args, LayoutMode::Regions)
                }
                None => {
                    eprintln!("torcular layout regions: missing file");
                    ExitCode::from(2)
                }
            },
            Some("detect") => {
                #[cfg(feature = "layout-head")]
                {
                    ExitCode::from(layout_head::run(&args[2..]))
                }
                #[cfg(not(feature = "layout-head"))]
                {
                    eprintln!("torcular layout detect: this build has no `layout-head` feature");
                    ExitCode::from(2)
                }
            },
            _ => {
                eprintln!(
                    "usage: torcular layout dump|items|regions <file> [page] | \
                     torcular layout detect <file> [page] --model M.onnx"
                );
                ExitCode::from(2)
            }
        },
        Some("text") => match args.get(1) {
            Some(path) => {
                let page = args
                    .get(2)
                    .filter(|value| !value.starts_with('-'))
                    .and_then(|value| value.parse().ok());
                extract_text(path, page, &args)
            }
            None => {
                eprintln!("torcular text: missing file");
                ExitCode::from(2)
            }
        },
        Some("search") => match (args.get(1), args.get(2)) {
            (Some(path), Some(query)) => search_text(path, query, &args),
            _ => {
                eprintln!("usage: torcular search <file> <query> [--json] [--pages N[-M],...] [--match-case] [--whole-word]");
                ExitCode::from(2)
            }
        },
        Some("outline") => match args.get(1) {
            Some(path) => show_outlines(path, &args),
            None => {
                eprintln!("usage: torcular outline <file> [--json]");
                ExitCode::from(2)
            }
        },
        Some("links") => match args.get(1) {
            Some(path) => show_links(path, &args),
            None => {
                eprintln!("usage: torcular links <file> [--json]");
                ExitCode::from(2)
            }
        },
        Some("annotate") => match args.get(1) {
            Some(path) => show_annotate(path, &args),
            None => {
                eprintln!("usage: torcular annotate <file> --json SPEC --out PDF [--incremental]");
                ExitCode::from(2)
            }
        },
        Some("forms") => match args.get(1) {
            Some(path) => show_forms(path, &args),
            None => {
                eprintln!("usage: torcular forms <file> [--json] [--xfdf-out FILE | --xfdf-in FILE --out PDF]");
                ExitCode::from(2)
            }
        },
        Some("signatures") => match args.get(1) {
            Some(path) if args.iter().any(|arg| arg == "--sign") => sign_pdf(path, &args),
            Some(path) => show_signatures(path, &args),
            None => {
                eprintln!("usage: torcular signatures <file> [--json] [--sign KEY.pem --cert CERT.pem --out PDF]");
                ExitCode::from(2)
            }
        },
        Some("attachments") => match args.get(1) {
            Some(path) => show_attachments(path, &args),
            None => {
                eprintln!("usage: torcular attachments <file> [--json] [--save DIR]");
                ExitCode::from(2)
            }
        },
        Some("metadata") => metadata_command(&args),
        Some("redact") => redact_command(&args),
        Some("structure") => match args.get(1) {
            Some(path) => show_structure(path, &args),
            None => {
                eprintln!("usage: torcular structure <file> [--json] [--page N]");
                ExitCode::from(2)
            }
        },
        Some("a11y") => match args.get(1) {
            Some(path) => show_a11y(path, &args),
            None => {
                eprintln!("usage: torcular a11y <file> [--json]");
                ExitCode::from(2)
            }
        },
        Some("manifest") => match args.get(1) {
            Some(path) => show_manifest(path, &args),
            None => {
                eprintln!("usage: torcular manifest <file> [--json]");
                ExitCode::from(2)
            }
        },
        Some("xfa") => match args.get(1) {
            Some(path) => show_xfa(path, &args),
            None => {
                eprintln!("usage: torcular xfa <file> [--json] [--packet NAME]");
                ExitCode::from(2)
            }
        },
        Some("js") => match args.get(1) {
            Some(path) => show_js(path, &args),
            None => {
                eprintln!(
                    "usage: torcular js <file> [--json] \
                     [--field NAME --run calculate|format|validate|keystroke]"
                );
                ExitCode::from(2)
            }
        },
        Some("translate") => match (args.get(1), args.get(2)) {
            (Some(input), Some(output)) => translate_pdf(input, output, &args),
            _ => {
                eprintln!("usage: torcular translate <in> <out> --map MAP.json [--font FONT.ttf]");
                ExitCode::from(2)
            }
        },
        #[cfg(feature = "layout-head")]
        Some("layout-head") => std::process::ExitCode::from(layout_head::run(&args[1..])),
        #[cfg(not(feature = "layout-head"))]
        Some("layout-head") => {
            eprintln!("torcular layout-head: this build has no `layout-head` feature");
            ExitCode::from(2)
        }
        Some("translate-dual") => match (args.get(1), args.get(2)) {
            (Some(input), Some(output)) => translate_dual_cli(input, output, &args),
            _ => {
                eprintln!(
                    "usage: torcular translate-dual <in> <out> [--font FONT.ttf] [--seed N] [--mock shift|zh|perturb] [--cell-grid grid.json] [--report FILE] [--mono] [--layout exact|native] [--mock shift|zh|perturb|llm] [--lang LANG] [--stage pages|pairs|inspect|write] [--pairs FILE]"
                );
                ExitCode::from(2)
            }
        },
        Some("tables") => match args.get(1) {
            Some(input) => tables_cli(input, &args),
            _ => {
                eprintln!("usage: torcular tables <file> [--pages N[-M],...] [--json]");
                ExitCode::from(2)
            }
        },
        Some("overlay") => match (args.get(1), args.get(2)) {
            (Some(input), Some(output)) => overlay_pdf(input, output, &args),
            _ => {
                eprintln!("usage: torcular overlay <in> <out> --text TEXT [--page N --x X --y Y --size S]");
                ExitCode::from(2)
            }
        },
        Some("write") => match (args.get(1), args.get(2)) {
            (Some(input), Some(output)) => {
                let full = args.iter().any(|arg| arg == "--full");
                let xfa_pages = args.iter().any(|arg| arg == "--xfa-pages");
                let keep_xfa = args.iter().any(|arg| arg == "--keep-xfa");
                write_pdf(input, output, full, xfa_pages, keep_xfa, &args)
            }
            _ => {
                eprintln!(
                    "usage: torcular write <in> <out> [--full] [--xfa-pages [--keep-xfa] [--xfa-no-wrap-fixed]] [--font-dir DIR]"
                );
                ExitCode::from(2)
            }
        },
        Some("pages") => pages_command(&args),
        Some("export") => match args.get(1) {
            Some(path) => export_pages(path, &args),
            None => {
                eprintln!(
                    "usage: torcular export <file> --out DIR [--dpi 144] [--pages N[-M],...] [--prefix NAME]"
                );
                ExitCode::from(2)
            }
        },
        Some("images") => match args.get(1) {
            Some(path) => extract_images(path, &args),
            None => {
                eprintln!(
                    "usage: torcular images <file> --out DIR [--pages N[-M],...] [--format png|raw]"
                );
                ExitCode::from(2)
            }
        },
        Some("render") => match args.get(1) {
            Some(path) => {
                let page = args
                    .get(2)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(1);
                let dpi = flag_value(&args, "--dpi")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(144.0);
                let output = flag_value(&args, "--out").unwrap_or("page.png");
                render_page(path, page, dpi, output, &args)
            }
            None => {
                eprintln!("usage: torcular render <file> [page] --out page.png [--dpi 144]");
                ExitCode::from(2)
            }
        },
        Some(other) => {
            eprintln!("torcular: unknown command `{other}`\n");
            print!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn password(args: &[String]) -> Option<&str> {
    flag_value(args, "--password")
}

fn open_document(
    file: &torcular_syntax::PdfFile,
    args: &[String],
) -> Result<torcular_syntax::Document, String> {
    file.document_with_password(password(args))
        .map_err(|error| error.to_string())
}

/// The facade's open options, so a command that writes through `torcular-engine`
/// still honours `--password`.
fn engine_options(args: &[String]) -> torcular_engine::OpenOptions {
    torcular_engine::OpenOptions {
        password: password(args).map(str::to_owned),
    }
}

/// `Full` unless the caller asked for `--incremental`.
fn save_mode(incremental: bool) -> torcular_engine::SaveMode {
    if incremental {
        torcular_engine::SaveMode::Incremental
    } else {
        torcular_engine::SaveMode::Full
    }
}

/// Resolves one page through the on-demand reader.  Returns the page plus a
/// document containing the shell and that page's transitive object closure.
fn lazy_page(
    path: &str,
    page_number: u32,
    password: Option<&str>,
) -> Option<(torcular_syntax::Document, torcular_content::PageInfo, usize)> {
    let mut lazy = torcular_syntax::LazyDocument::open_file_with_password(path, password).ok()?;
    let info = torcular_content::document_info(lazy.shell()).ok()?;
    let page = info
        .pages
        .iter()
        .find(|page| page.index == page_number)?
        .clone();
    let document = lazy.page_document(page.object_id).ok()?;
    Some((document, page, info.pages.len()))
}

fn ensure_editable(file: &torcular_syntax::PdfFile) -> Result<(), String> {
    if file.was_encrypted().map_err(|error| error.to_string())? {
        return Err("encrypted PDFs are read-only in this build; decrypt them first".to_string());
    }
    Ok(())
}

/// `--eager` (or `TORCULAR_EAGER=1`) forces the whole-file loader for
/// commands that otherwise use the on-demand reader.  Useful when CPU time
/// matters more than peak memory on a form-heavy single page.
fn force_eager(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--eager") || std::env::var_os("TORCULAR_EAGER").is_some()
}

fn info(path: &str, args: &[String]) -> ExitCode {
    // Reuse the wasm adapter's shell/on-demand path: read the catalog, page
    // tree and page dictionaries, then materialise only the metadata,
    // page-label and outline objects that `info` prints.  Encrypted or
    // malformed files fall through to the eager loader below.
    if !force_eager(args) {
        if let Ok(mut lazy) =
            torcular_syntax::LazyDocument::open_file_with_password(path, password(args))
        {
            if let Some(version) = torcular_syntax::PdfVersion::parse(&lazy.shell().version) {
                let file_len = std::fs::metadata(path)
                    .map(|metadata| metadata.len() as usize)
                    .unwrap_or(0);
                if let Ok(document) = lazy.catalog_document(&[b"Metadata", b"PageLabels"]) {
                    let encrypted = document.was_encrypted() || document.is_encrypted();
                    return print_info(
                        path, file_len, version, &document, encrypted, encrypted, None,
                    );
                }
            }
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular info: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let file_len = file.len();
    let Some(version) = file.version else {
        eprintln!("torcular info: {path}: no %PDF- header");
        return ExitCode::from(1);
    };

    let mut document = match file.document() {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular info: {path}: parse failed: {err}");
            return ExitCode::from(1);
        }
    };
    // lopdf decrypts an empty user password during load, so `is_encrypted`
    // may already be false while `was_encrypted` records the file's origin.
    let originally_encrypted = document.was_encrypted() || document.is_encrypted();
    let mut decrypted = document.was_encrypted() && !document.is_encrypted();
    let mut password_error = None;
    if document.is_encrypted() {
        if let Some(password) = password(args) {
            match file.document_with_password(Some(password)) {
                Ok(opened) => {
                    document = opened;
                    decrypted = true;
                }
                Err(err) => password_error = Some(err.to_string()),
            }
        }
    }
    // The document owns its parsed objects; keep the source buffer only until
    // the password re-open has finished, then return it to the OS.
    drop(file);
    print_info(
        path,
        file_len,
        version,
        &document,
        originally_encrypted,
        decrypted,
        password_error,
    )
}

fn print_info(
    path: &str,
    file_len: usize,
    version: torcular_syntax::PdfVersion,
    document: &torcular_syntax::Document,
    originally_encrypted: bool,
    decrypted: bool,
    password_error: Option<String>,
) -> ExitCode {
    let info = torcular_content::document_info(document).ok();

    println!("file:    {path}");
    println!("version: PDF {}.{}", version.major, version.minor);
    println!("bytes:   {file_len}");
    if let Some(info) = &info {
        println!("pages:   {}", info.pages.len());
    } else {
        println!("pages:   unavailable");
    }
    if originally_encrypted {
        println!(
            "encrypted: yes (decrypted: {})",
            if decrypted { "yes" } else { "no" }
        );
        if let Some(error) = password_error {
            eprintln!("torcular info: {path}: password: {error}");
        }
        if let Some(state) = document.encryption_state.as_ref() {
            println!(
                "encryption: V{} R{} key={:?}",
                state.version(),
                state.revision(),
                state.key_length()
            );
            println!("permissions: 0x{:x}", state.permissions().bits());
        } else if let Ok(encrypt) = document.get_encrypted() {
            let value = |key: &[u8]| {
                encrypt
                    .get(key)
                    .and_then(Object::as_i64)
                    .map(|value| value.to_string())
                    .unwrap_or_else(|_| "?".to_string())
            };
            println!(
                "encryption: V{} R{} length={}",
                value(b"V"),
                value(b"R"),
                value(b"Length")
            );
        }
    } else {
        println!("encrypted: no");
    }
    let metadata = torcular_content::document_metadata(document);
    for (label, value) in [
        ("title", metadata.title.as_deref()),
        ("author", metadata.author.as_deref()),
        ("subject", metadata.subject.as_deref()),
        ("keywords", metadata.keywords.as_deref()),
        ("creator", metadata.creator.as_deref()),
        ("producer", metadata.producer.as_deref()),
        ("created", metadata.creation_date.as_deref()),
        ("modified", metadata.modification_date.as_deref()),
    ] {
        if let Some(value) = value {
            println!("{label}: {value}");
        }
    }
    for (key, value) in &metadata.custom {
        println!("info-{key}: {value}");
    }
    if let Some(xmp) = &metadata.xmp {
        println!("xmp: {} bytes", xmp.len());
    }
    if let Some(info) = &info {
        let labels = torcular_content::document_page_labels(document);
        for page in &info.pages {
            let media = page.page_box.media;
            let crop = page.page_box.crop;
            let label = labels
                .get(page.index.saturating_sub(1) as usize)
                .map(|label| label.label.as_str())
                .unwrap_or("");
            let label_suffix = if label.is_empty() || label == page.index.to_string() {
                String::new()
            } else {
                format!(" label={label}")
            };
            println!(
                "page {}: media=[{:.3} {:.3} {:.3} {:.3}] crop=[{:.3} {:.3} {:.3} {:.3}] rotate={} user_unit={:.3}{label_suffix}",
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
    } else if !originally_encrypted {
        eprintln!("torcular info: {path}: page tree: document has no catalog");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// Fixed-height XFA text wraps by default (pdfium's CFGAS_Break reflows static
/// text to the content width); --xfa-no-wrap-fixed keeps the historical
/// one-line clamp.
fn wrap_fixed_default(args: &[String]) -> bool {
    !args.iter().any(|arg| arg == "--xfa-no-wrap-fixed")
}

/// Render every selected page to a PNG in --out DIR.
fn export_pages(path: &str, args: &[String]) -> ExitCode {
    let Some(directory) = flag_value(args, "--out") else {
        eprintln!("torcular export: --out DIR is required");
        return ExitCode::from(2);
    };
    let dpi = flag_value(args, "--dpi")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(144.0);
    let filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular export: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let prefix = flag_value(args, "--prefix")
        .map(str::to_string)
        .or_else(|| {
            std::path::Path::new(path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "page".to_string());
    let pages = match torcular_syntax::LazyDocument::open_file_with_password(path, password(args)) {
        Ok(lazy) => match torcular_content::document_info(lazy.shell()) {
            Ok(info) => info.pages,
            Err(error) => {
                eprintln!("torcular export: {path}: page tree: {error}");
                return ExitCode::from(1);
            }
        },
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::create_dir_all(directory) {
        eprintln!("torcular export: {directory}: {error}");
        return ExitCode::from(1);
    }
    if args.iter().any(|arg| arg == "--svg") {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("torcular export: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let file = torcular_syntax::PdfFile::from_bytes(bytes);
        let document = match open_document(&file, args) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular export: {path}: {error}");
                return ExitCode::from(1);
            }
        };
        let mut failures = 0;
        for page in &pages {
            if let Some(filter) = &filter {
                if !filter.contains(&page.index) {
                    continue;
                }
            }
            let list = match build_page_display_list(&document, page, path) {
                Ok(list) => list,
                Err(error) => {
                    eprintln!("torcular export: page {}: {error}", page.index);
                    failures += 1;
                    continue;
                }
            };
            let viewport = torcular_render::Viewport::from_page_box(&page.page_box, 72.0);
            let transform = viewport.transform();
            let svg = torcular_display_svg::to_svg(
                &list,
                viewport.pixel_width() as f32,
                viewport.pixel_height() as f32,
                [
                    transform.sx,
                    transform.ky,
                    transform.kx,
                    transform.sy,
                    transform.tx,
                    transform.ty,
                ],
            );
            for warning in &svg.warnings {
                eprintln!("torcular export: page {}: {warning}", page.index);
            }
            let output = std::path::Path::new(directory)
                .join(format!("{prefix}-{}.svg", page.index));
            if let Err(error) = std::fs::write(&output, svg.svg) {
                eprintln!("torcular export: {}: {error}", output.display());
                failures += 1;
            }
        }
        return if failures > 0 {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        };
    }
    if flag_value(args, "--backend") == Some("gpu") {
        return export_gpu_pages(path, args, directory, &prefix, &pages, &filter, dpi);
    }
    let mut failures = 0;
    for page in pages {
        if let Some(filter) = &filter {
            if !filter.contains(&page.index) {
                continue;
            }
        }
        let output = std::path::Path::new(directory)
            .join(format!("{prefix}-{}.png", page.index));
        let output = output.to_string_lossy().into_owned();
        if render_page(path, page.index, dpi, &output, args) != ExitCode::SUCCESS {
            failures += 1;
        }
    }
    if failures > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn extract_images(path: &str, args: &[String]) -> ExitCode {
    let Some(directory) = flag_value(args, "--out") else {
        eprintln!("torcular images: --out DIR is required");
        return ExitCode::from(2);
    };
    let format = flag_value(args, "--format").unwrap_or("png");
    if !matches!(format, "png" | "raw") {
        eprintln!("torcular images: --format must be png or raw");
        return ExitCode::from(2);
    }
    let filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular images: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular images: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular images: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let page_count = document.page_count() as u32;
    if let Err(error) = std::fs::create_dir_all(directory) {
        eprintln!("torcular images: {directory}: {error}");
        return ExitCode::from(2);
    }
    let prefix = std::path::Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    for page_index in 1..=page_count {
        if let Some(filter) = &filter {
            if !filter.contains(&page_index) {
                continue;
            }
        }
        let images = match document.page_images(page_index, &torcular_render::CpuImageRasterizer) {
            Ok(images) => images,
            Err(error) => {
                eprintln!("torcular images: page {page_index}: {error}");
                return ExitCode::from(2);
            }
        };
        for (index, image) in images.iter().enumerate() {
            let extension = if format == "raw" {
                raw_image_extension(image.filter.as_deref())
            } else {
                "png"
            };
            let name = sanitize_image_name(&image.name);
            let output = std::path::Path::new(directory).join(format!(
                "{prefix}-{}-{}-{name}.{extension}",
                page_index,
                index + 1
            ));
            if format == "raw" {
                if let Err(error) = std::fs::write(&output, &image.raw_bytes) {
                    eprintln!("torcular images: {}: {error}", output.display());
                    return ExitCode::from(2);
                }
            } else {
                let Some(pixels) = &image.pixel_data else {
                    let reason = image
                        .decode_error
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_else(|| "not decodable".to_string());
                    eprintln!(
                        "torcular images: page {} {}: {reason}",
                        page_index, image.name
                    );
                    continue;
                };
                let png = match torcular_render::encode_png(image.width, image.height, pixels) {
                    Ok(png) => png,
                    Err(error) => {
                        eprintln!("torcular images: page {} {}: {error}", page_index, image.name);
                        return ExitCode::from(2);
                    }
                };
                if let Err(error) = std::fs::write(&output, png) {
                    eprintln!("torcular images: {}: {error}", output.display());
                    return ExitCode::from(2);
                }
            }
            println!("{}", output.display());
        }
    }
    ExitCode::SUCCESS
}

fn raw_image_extension(filter: Option<&str>) -> &'static str {
    match filter {
        Some("DCTDecode") => "jpg",
        Some("JPXDecode") => "jpx",
        Some("JBIG2Decode") => "jbig2",
        Some("CCITTFaxDecode") => "tif",
        _ => "bin",
    }
}

fn sanitize_image_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "image".to_string()
    } else {
        cleaned
    }
}

#[cfg(feature = "gpu")]
fn export_gpu_pages(
    path: &str,
    args: &[String],
    directory: &str,
    prefix: &str,
    pages: &[torcular_content::PageInfo],
    filter: &Option<std::collections::BTreeSet<u32>>,
    dpi: f32,
) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular export: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let Some(gpu) = torcular_gpu::GpuRenderer::new() else {
        eprintln!("torcular export: no wgpu adapter available for --backend gpu");
        return ExitCode::from(1);
    };
    let mut failures = 0;
    for page in pages {
        if let Some(filter) = filter {
            if !filter.contains(&page.index) {
                continue;
            }
        }
        let list = match build_page_display_list(&document, page, path) {
            Ok(list) => list,
            Err(error) => {
                eprintln!("torcular export: page {}: {error}", page.index);
                failures += 1;
                continue;
            }
        };
        let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
        let frame = gpu.render(
            &list,
            viewport.pixel_width(),
            viewport.pixel_height(),
            viewport.transform(),
        );
        for warning in &frame.warnings {
            eprintln!("torcular export: page {}: {warning}", page.index);
        }
        // Premultiplied frame -> straight RGBA over white for the PNG.
        let mut rgba = Vec::with_capacity(frame.rgba.len());
        for pixel in frame.rgba.chunks_exact(4) {
            let alpha = u32::from(pixel[3]);
            let channel = |value: u8| {
                (u32::from(value) + 255 * (255 - alpha) / 255).min(255) as u8
            };
            rgba.extend_from_slice(&[channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), 255]);
        }
        let output = std::path::Path::new(directory).join(format!("{prefix}-{}.png", page.index));
        let file = match std::fs::File::create(&output) {
            Ok(file) => file,
            Err(error) => {
                eprintln!("torcular export: {}: {error}", output.display());
                failures += 1;
                continue;
            }
        };
        let mut encoder = png::Encoder::new(file, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let written = encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&rgba));
        if let Err(error) = written {
            eprintln!("torcular export: {}: {error}", output.display());
            failures += 1;
        }
    }
    if failures > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(not(feature = "gpu"))]
fn export_gpu_pages(
    _path: &str,
    _args: &[String],
    _directory: &str,
    _prefix: &str,
    _pages: &[torcular_content::PageInfo],
    _filter: &Option<std::collections::BTreeSet<u32>>,
    _dpi: f32,
) -> ExitCode {
    eprintln!("torcular export: --backend gpu needs a build with the gpu feature");
    ExitCode::from(2)
}

fn render_page(path: &str, page_number: u32, dpi: f32, output: &str, args: &[String]) -> ExitCode {
    let wrap_fixed = wrap_fixed_default(args);
    // One page means the on-demand closure is exactly what a render needs:
    // the page, its content stream, resources and annotation appearances.
    if !force_eager(args) {
        if let Some((document, page, _pages)) = lazy_page(path, page_number, password(args)) {
            return render_page_document(
                path,
                dpi,
                output,
                &document,
                &page,
                args,
                XfaRenderOptions::for_page(false, wrap_fixed),
            );
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular render: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular render: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular render: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(page) = info.pages.iter().find(|page| page.index == page_number) else {
        // A dynamic XFA document resolves to several logical pages while its
        // PDF page tree still has the one placeholder page.  Render those
        // later logical pages through the placeholder without touching the
        // page tree; page 1 keeps the pre-multi-page output.
        let Some(page) = xfa_virtual_page(&document, &info, page_number) else {
            let last = xfa_page_count(&document, &info)
                .unwrap_or(info.pages.len() as u32)
                .max(1);
            eprintln!("torcular render: {path}: page {page_number} not found (1..={last})");
            return ExitCode::from(1);
        };
        return render_page_document(
            path,
            dpi,
            output,
            &document,
            &page,
            args,
            XfaRenderOptions::for_page(true, wrap_fixed),
        );
    };
    render_page_document(
        path,
        dpi,
        output,
        &document,
        page,
        args,
        XfaRenderOptions::for_page(false, wrap_fixed),
    )
}

/// Furniture and annotation policy for one rendered page.
///
/// Page 1 of a dynamic XFA document keeps slice 1's output: the body flow
/// only, no pageArea furniture.  A virtual page N>1 paints the selected
/// pageArea's own draw/field children (that is all a later page has), and the
/// placeholder page's annotations run once on page 1 instead of repeating on
/// every logical page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct XfaRenderOptions {
    include_page_area_furniture: bool,
    paint_annotations: bool,
    wrap_fixed: bool,
}

impl XfaRenderOptions {
    fn for_page(virtual_page: bool, wrap_fixed: bool) -> Self {
        Self {
            include_page_area_furniture: virtual_page,
            paint_annotations: !virtual_page,
            wrap_fixed,
        }
    }
}

fn render_page_document(
    path: &str,
    dpi: f32,
    output: &str,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    args: &[String],
    xfa: XfaRenderOptions,
) -> ExitCode {
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    interpreter.set_paint_glyphs(false);
    let visibility = match annotation_visibility(args) {
        Ok(visibility) => visibility,
        Err(err) => {
            eprintln!("torcular render: {err}");
            return ExitCode::from(2);
        }
    };
    interpreter.set_annotation_visibility(visibility);
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        path,
        true,
        xfa.include_page_area_furniture,
        xfa.wrap_fixed,
    ) {
        eprintln!("torcular render: {path}: {err}");
        return ExitCode::from(1);
    }
    // A virtual XFA page borrows the placeholder page's object and has no
    // annotations of its own; the placeholder's run once on page 1.
    if xfa.paint_annotations {
        if let Err(err) = interpreter.run_annotations(document, page.object_id, &search) {
            eprintln!("warning: annotation appearances: {err}");
        }
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let (_layout, display_list) = interpreter.finish_page();
    let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
    let parallel = flag_value(args, "--parallel")
        .map(str::to_string)
        .or_else(|| std::env::var("TORCULAR_RENDER_PARALLEL").ok())
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_else(|| {
            let pixels = u64::from(viewport.pixel_width()) * u64::from(viewport.pixel_height());
            if pixels >= 512 * 512 {
                std::thread::available_parallelism().map_or(1, |threads| threads.get().min(4))
            } else {
                1
            }
        });
    let pixmap = if parallel > 1 {
        torcular_render::render_parallel(&display_list, &viewport, parallel)
    } else {
        torcular_render::render(&display_list, &viewport)
    };
    let pixmap = match pixmap {
        Ok(pixmap) => pixmap,
        Err(err) => {
            eprintln!("torcular render: {err}");
            return ExitCode::from(1);
        }
    };
    let fast_png = args.iter().any(|arg| arg == "--fast-png")
        || std::env::var_os("TORCULAR_FAST_PNG").is_some();
    if let Err(err) =
        torcular_render::write_png_with_speed(&pixmap, std::path::Path::new(output), fast_png)
    {
        eprintln!("torcular render: {err}");
        return ExitCode::from(1);
    }
    if let Some(path) = flag_value(args, "--type-map") {
        let map = match torcular_render::type_map(&display_list, &viewport) {
            Ok(map) => map,
            Err(err) => {
                eprintln!("torcular render: {err}");
                return ExitCode::from(1);
            }
        };
        if let Err(err) =
            torcular_render::write_png_with_speed(&map, std::path::Path::new(path), fast_png)
        {
            eprintln!("torcular render: {err}");
            return ExitCode::from(1);
        }
    }
    eprintln!("note: embedded TrueType/CFF/Type1/Type3 outlines are drawn where available; unsupported glyphs fall back to layout boxes");
    println!(
        "wrote {output} ({}x{} px, {} ops)",
        pixmap.width(),
        pixmap.height(),
        display_list.ops.len()
    );
    ExitCode::SUCCESS
}

/// Renders one page exactly like `torcular render` (same interpreter setup,
/// annotation pass and XFA fallback) but keeps the pixels in memory so QA can
/// compare the source with the written output.
fn render_page_image(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    dpi: f32,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> Result<qa::Image, String> {
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        search,
    );
    interpreter.set_paint_glyphs(false);
    interpreter.set_annotation_visibility(torcular_content::AnnotationVisibility::Screen);
    run_page_or_xfa(
        &mut interpreter,
        document,
        page,
        search,
        "translate qa",
        bind_datasets,
    )
    .map_err(|err| err.to_string())?;
    if let Err(err) = interpreter.run_annotations(document, page.object_id, search) {
        eprintln!("warning: annotation appearances: {err}");
    }
    let (_layout, display_list) = interpreter.finish_page();
    let viewport = torcular_render::Viewport::from_page_box(&page.page_box, dpi);
    let pixmap =
        torcular_render::render(&display_list, &viewport).map_err(|err| err.to_string())?;
    Ok(qa::Image::from_rgba(
        pixmap.width(),
        pixmap.height(),
        pixmap.data().to_vec(),
    ))
}

struct QaOutcome {
    report: serde_json::Value,
    verdict: qa::Verdict,
    pages: Vec<qa::PageResult>,
}

/// Renders every page that has translations in both documents and applies the
/// mask-aware diff.  Pages that cannot be measured are listed under
/// `qa.skipped` instead of failing silently.
fn run_qa(
    source_document: &torcular_syntax::Document,
    source_info: &torcular_content::DocumentInfo,
    output_bytes: &[u8],
    placements: &[qa::PlacementInput],
    selection: &std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>>,
    config: &qa::QaConfig,
    search: &torcular_content::FontSearch,
    bind_datasets: bool,
) -> Result<QaOutcome, String> {
    let file = torcular_syntax::PdfFile::from_bytes(output_bytes.to_vec());
    let output_document = file.document().map_err(|err| err.to_string())?;
    drop(file);
    let output_info =
        torcular_content::document_info(&output_document).map_err(|err| err.to_string())?;
    let mut by_page: std::collections::BTreeMap<u32, Vec<qa::PlacementInput>> =
        std::collections::BTreeMap::new();
    for placement in placements {
        by_page
            .entry(placement.page)
            .or_default()
            .push(placement.clone());
    }
    let mut pages = Vec::new();
    let mut skipped = Vec::new();
    for (page_number, page_placements) in &by_page {
        let Some(source_page) = source_info
            .pages
            .iter()
            .find(|page| page.index == *page_number)
        else {
            skipped.push(qa::SkippedPage {
                page: *page_number,
                reason: "page missing from the source document".to_string(),
            });
            continue;
        };
        let Some(output_page) = output_info
            .pages
            .iter()
            .find(|page| page.index == *page_number)
        else {
            skipped.push(qa::SkippedPage {
                page: *page_number,
                reason: "page missing from the written output".to_string(),
            });
            continue;
        };
        let source = match render_page_image(
            source_document,
            source_page,
            config.dpi,
            search,
            bind_datasets,
        ) {
            Ok(image) => image,
            Err(reason) => {
                skipped.push(qa::SkippedPage {
                    page: *page_number,
                    reason: format!("source render failed: {reason}"),
                });
                continue;
            }
        };
        let output = match render_page_image(
            &output_document,
            output_page,
            config.dpi,
            search,
            bind_datasets,
        ) {
            Ok(image) => image,
            Err(reason) => {
                skipped.push(qa::SkippedPage {
                    page: *page_number,
                    reason: format!("output render failed: {reason}"),
                });
                continue;
            }
        };
        let input = qa::PageInput {
            page: *page_number,
            viewport: torcular_render::Viewport::from_page_box(&source_page.page_box, config.dpi),
            mask_rects: selection.get(page_number).cloned().unwrap_or_default(),
            placements: page_placements,
            mask_pad_pt: config.mask_pad_pt,
        };
        match qa::analyze_page(&input, &source, &output) {
            Ok(page) => pages.push(page),
            Err(reason) => skipped.push(qa::SkippedPage {
                page: *page_number,
                reason,
            }),
        }
    }
    let verdict = qa::verdict(&pages, &skipped, config);
    let report = qa::report_json(config, &pages, &skipped, &verdict);
    Ok(QaOutcome {
        report,
        verdict,
        pages,
    })
}

/// Paints the page: the XFA template when the page is a dynamic-XFA fallback
/// page, otherwise the page content stream.  A template that fails to lay out
/// falls back to the stream, so an unsupported document behaves as before.
fn run_page_or_xfa(
    interpreter: &mut torcular_content::Interpreter,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    search: &torcular_content::FontSearch,
    label: &str,
    bind_datasets: bool,
) -> Result<(), torcular_content::InterpretError> {
    run_page_or_xfa_with_options(
        interpreter,
        document,
        page,
        search,
        label,
        bind_datasets,
        false,
        false,
    )
}

/// Like [run_page_or_xfa], with control over the pageArea's own draw/field
/// children.  The layout/text commands pass `true`; the renderer passes it
/// only for a virtual XFA page N>1, so page 1 keeps its existing output.
#[allow(clippy::too_many_arguments)]
/// Writes a dump to stdout, ignoring a closed pipe: piping the dump into head
/// is a normal debugging flow and must not panic.
fn write_stdout(text: &str) {
    use std::io::Write as _;
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn build_page_display_list(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    label: &str,
) -> Result<torcular_display::DisplayList, String> {
    let search = torcular_content::FontSearch::default();
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    // Outlines instead of FreeType bitmaps: the SVG exporter draws outlines,
    // so both sides of the comparison must be generated the same way.
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        label,
        false,
        true,
        true,
    )
    .map_err(|error| error.to_string())?;
    Ok(interpreter.finish_page().1)
}

fn show_display(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular display: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular display: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular display: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let page_number = args
        .get(2)
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);
    let Some(page) = info.pages.iter().find(|page| page.index == page_number).cloned() else {
        eprintln!("torcular display: {path}: no page {page_number}");
        return ExitCode::from(1);
    };
    let search = torcular_content::FontSearch::default();
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        &document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        &document,
        &page,
        &search,
        path,
        false,
        true,
        true,
    ) {
        eprintln!("torcular display: {path}: {err}");
        return ExitCode::from(1);
    }
    let (_, list) = interpreter.finish_page();

    if args.iter().any(|arg| arg == "--hash") {
        println!("{:016x}", list.hash());
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--stats") {
        for (kind, count) in list.stats() {
            println!("{kind} {count}");
        }
        println!("bytes {}", list.estimated_bytes());
        println!("hash {:016x}", list.hash());
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--json") {
        match serde_json::to_string_pretty(&list.dump_json()) {
            Ok(text) => write_stdout(&text),
            Err(err) => {
                eprintln!("torcular display: JSON: {err}");
                return ExitCode::from(1);
            }
        }
        return ExitCode::SUCCESS;
    }
    let depth = flag_value(args, "--depth")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    write_stdout(&list.dump_text(depth));
    ExitCode::SUCCESS
}

fn run_page_or_xfa_with_options(
    interpreter: &mut torcular_content::Interpreter,
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    search: &torcular_content::FontSearch,
    label: &str,
    bind_datasets: bool,
    include_page_area_furniture: bool,
    wrap_fixed: bool,
) -> Result<(), torcular_content::InterpretError> {
    match torcular_content::paint_xfa_page_with_options(
        interpreter,
        document,
        page.object_id,
        page.index,
        search,
        bind_datasets,
        include_page_area_furniture,
        wrap_fixed,
    ) {
        torcular_content::XfaPaintOutcome::Painted { warnings } => {
            for warning in warnings {
                eprintln!("warning: {label}: XFA: {warning}");
            }
            Ok(())
        }
        torcular_content::XfaPaintOutcome::Failed(message) => {
            eprintln!(
                "warning: {label}: XFA layout failed: {message}; using the page content stream"
            );
            interpreter.run_page(document, page.object_id)
        }
        torcular_content::XfaPaintOutcome::NotXfa => interpreter.run_page(document, page.object_id),
    }
}

/// Maps a virtual XFA page number onto the single PDF page that carries the
/// template.
///
/// A dynamic XFA document has one placeholder PDF page but the page set may
/// resolve to several logical pages.  When `requested` is one of those
/// logical pages, return the placeholder page with its `index` set to the
/// requested number, so the layout/painter code (which reads `page.index`
/// as the XFA page) lays out that page without a second page tree.
fn xfa_virtual_page(
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
    requested: u32,
) -> Option<torcular_content::PageInfo> {
    let count = xfa_page_count(document, info)?;
    if requested == 0 || requested > count {
        return None;
    }
    let mut page = info.pages.first()?.clone();
    page.index = requested;
    Some(page)
}

/// Logical page count of the XFA template, or `None` when the document is not
/// a single-placeholder-page dynamic XFA.  This is template state, not
/// `Document::get_pages()`.
fn xfa_page_count(
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
) -> Option<u32> {
    if info.pages.len() != 1 {
        return None;
    }
    let page = info.pages.first()?;
    if !torcular_content::page_is_xfa_fallback(document, page.object_id) {
        return None;
    }
    let form = torcular_xfa::XfaForm::from_document(document)
        .ok()
        .flatten()?;
    torcular_xfa::layout::page_count(&form).ok()
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}

/// /F bit policy for annotation painting.  The default follows ISO 32000-1
/// 12.5.3; `all` reproduces pdfium's and pdf.js's bitmap output, `print`
/// paints NoView annotations but still hides Invisible/Hidden ones.
fn annotation_visibility(
    args: &[String],
) -> Result<torcular_content::AnnotationVisibility, String> {
    match flag_value(args, "--annotations").unwrap_or("screen") {
        "screen" => Ok(torcular_content::AnnotationVisibility::Screen),
        "print" => Ok(torcular_content::AnnotationVisibility::Print),
        "all" => Ok(torcular_content::AnnotationVisibility::All),
        other => Err(format!(
            "unknown --annotations mode `{other}` (expected screen, print or all)"
        )),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayoutMode {
    Dump,
    Items,
    Regions,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextOrder {
    Pdfium,
    Structure,
    Pdfcraft,
    Item,
}

fn parse_text_order(args: &[String]) -> Result<TextOrder, String> {
    if args
        .iter()
        .any(|arg| arg == "--reading-order" || arg == "--structure")
    {
        return Ok(TextOrder::Structure);
    }
    let value = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--order="))
        .or_else(|| flag_value(args, "--order"));
    match value {
        None | Some("pdfium") | Some("visual") => Ok(TextOrder::Pdfium),
        Some("structure") | Some("reading") | Some("reading-order") => Ok(TextOrder::Structure),
        Some("pdfcraft") | Some("flow") => Ok(TextOrder::Pdfcraft),
        Some("item") | Some("items") => Ok(TextOrder::Item),
        Some(other) => Err(format!(
            "unknown --order {other:?} (expected pdfium, structure, pdfcraft or item)"
        )),
    }
}

fn flag_values<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| *arg == flag)
        .filter_map(|(index, _)| args.get(index + 1).map(String::as_str))
        .collect()
}

fn font_search(args: &[String]) -> torcular_content::FontSearch {
    let directories = flag_values(args, "--font-dir")
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect();
    torcular_content::FontSearch::from_environment_with(directories)
}

/// The whole-page dual translation entry: original pages untouched, a
/// text-stripped clone right after each carrying the simulated translation.
/// Table-candidate paragraphs for `tools/slanet-cells.py`: the row-like
/// line-anchored paragraphs (the engine's own table signal) with their
/// regions in PDF points.  The SLANet-plus tool turns each box into cells;
/// `translate-dual --cell-grid` then applies the grid.
fn tables_cli(path: &str, args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular tables: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match file.document_with_password(password(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("torcular tables: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    const PT: f64 = 1_000_000.0;
    let mut pages_json: Vec<serde_json::Value> = Vec::new();
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let mut interpreter = torcular_content::Interpreter::for_page(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
        );
        if interpreter.run_page(&document, page.object_id).is_err() {
            continue;
        }
        let layout = interpreter.finish();
        let height_pt = (page.page_box.crop.top - page.page_box.crop.bottom) as f64 / PT;
        let (paragraphs, _, source_lines) =
            torcular_layout::build_paragraphs_full(&layout, height_pt);
        let mut tables: Vec<serde_json::Value> = Vec::new();
        for (paragraph, lines) in paragraphs.iter().zip(&source_lines) {
            if !paragraph.line_anchored || lines.len() < 2 {
                continue;
            }
            let round = |value: i64| ((value as f64 / PT) * 100.0).round() / 100.0;
            tables.push(serde_json::json!({
                "box": [
                    round(paragraph.region.left),
                    round(paragraph.region.bottom),
                    round(paragraph.region.right),
                    round(paragraph.region.top),
                ],
                "lines": lines.len(),
                "rows": lines.iter().filter(|line| line.segments.len() >= 2).count(),
                "sample": paragraph
                    .text
                    .translatable_text()
                    .chars()
                    .take(48)
                    .collect::<String>(),
            }));
        }
        if !tables.is_empty() {
            pages_json.push(serde_json::json!({ "page": page.index, "tables": tables }));
        }
    }
    if json {
        let payload = serde_json::json!({
            "format": "torcular-tables-v1",
            "pages": pages_json,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into())
        );
    } else {
        for page in &pages_json {
            let number = page.get("page").and_then(|page| page.as_u64()).unwrap_or(0);
            if let Some(tables) = page.get("tables").and_then(|tables| tables.as_array()) {
                for table in tables {
                    println!(
                        "page {number}: box {} lines {} rows {} sample {:?}",
                        table
                            .get("box")
                            .map(|box_| box_.to_string())
                            .unwrap_or_default(),
                        table.get("lines").and_then(|v| v.as_u64()).unwrap_or(0),
                        table.get("rows").and_then(|v| v.as_u64()).unwrap_or(0),
                        table.get("sample").and_then(|v| v.as_str()).unwrap_or(""),
                    );
                }
            }
        }
    }
    ExitCode::SUCCESS
}

/// Loads a `torcular-cell-grid-v1` JSON (written by `tools/slanet-cells.py`):
/// per page (1-based `page`), the detected tables and their cells.  All
/// coordinates are PDF points (y-up); the engine works in micro-points.
fn load_cell_grid(path: &str) -> Result<Vec<Vec<torcular_layout::TableGrid>>, String> {
    const PT: f64 = 1_000_000.0;
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let rect = |value: &serde_json::Value| -> Option<torcular_layout::Rect> {
        let array = value.as_array()?;
        if array.len() < 4 {
            return None;
        }
        let get = |index: usize| array[index].as_f64().map(|v| (v * PT).round() as i64);
        Some(torcular_layout::Rect {
            left: get(0)?,
            bottom: get(1)?,
            right: get(2)?,
            top: get(3)?,
        })
    };
    let mut pages: Vec<Vec<torcular_layout::TableGrid>> = Vec::new();
    let Some(entries) = value.get("pages").and_then(|pages| pages.as_array()) else {
        return Ok(pages);
    };
    for entry in entries {
        let page = entry
            .get("page")
            .and_then(|page| page.as_u64())
            .unwrap_or(0) as usize;
        if page == 0 {
            continue;
        }
        let mut grids = Vec::new();
        if let Some(tables) = entry.get("tables").and_then(|tables| tables.as_array()) {
            for table in tables {
                let Some(region) = table.get("box").and_then(rect) else {
                    continue;
                };
                let mut cells = Vec::new();
                if let Some(list) = table.get("cells").and_then(|cells| cells.as_array()) {
                    for cell in list {
                        if let Some(rect) = rect(cell) {
                            cells.push(torcular_layout::CellBox {
                                left: rect.left,
                                bottom: rect.bottom,
                                right: rect.right,
                                top: rect.top,
                            });
                        }
                    }
                }
                if !cells.is_empty() {
                    grids.push(torcular_layout::TableGrid { region, cells });
                }
            }
        }
        if pages.len() < page {
            pages.resize(page, Vec::new());
        }
        pages[page - 1] = grids;
    }
    Ok(pages)
}

/// Auto-detects a standalone CJK font from the system Noto collection.
/// Returns the raw bytes of the first subfont matching the language code.
/// Returns a single-face sfnt for a TTC, or the input unchanged for a plain
/// TTF/OTF.  The writer parses one face, and the system CJK fonts ship as
/// collections.
fn first_ttc_face(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 12 || &data[..4] != b"ttcf" {
        return Some(data.to_vec());
    }
    let be = |offset: usize| -> Option<u32> {
        let bytes = data.get(offset..offset + 4)?;
        Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let count = be(8)? as usize;
    if count == 0 {
        return None;
    }
    let face = be(12)? as usize;
    let version = be(face)?;
    let tables = u16::from_be_bytes([*data.get(face + 4)?, *data.get(face + 5)?]) as usize;
    let entry_selector = 15 - (tables as u16).leading_zeros() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = tables as u16 * 16 - search_range;
    let mut records = Vec::with_capacity(tables);
    for index in 0..tables {
        let base = face + 12 + index * 16;
        let tag = data.get(base..base + 4)?.to_vec();
        let checksum = be(base + 4)?;
        let offset = be(base + 8)? as usize;
        let length = be(base + 12)? as usize;
        if data.len() < offset + length {
            return None;
        }
        records.push((tag, checksum, &data[offset..offset + length]));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&(tables as u16).to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());
    let mut offset = 12 + tables * 16;
    let mut payload = Vec::new();
    for (tag, checksum, body) in &records {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        payload.extend_from_slice(body);
        let pad = (4 - body.len() % 4) % 4;
        payload.extend(std::iter::repeat(0u8).take(pad));
        offset += body.len() + pad;
    }
    out.extend_from_slice(&payload);
    Some(out)
}
fn auto_detect_cjk_font(lang: &str) -> Result<Vec<u8>, String> {
    let candidates = [
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            // The writer parses a single face; these fonts ship as
            // collections, so extract the first sfnt before handing it on.
            if let Some(face) = first_ttc_face(&bytes) {
                eprintln!("torcular translate-dual: using system font {path} for {lang}");
                return Ok(face);
            }
        }
    }
    Err(format!(
        "no system CJK font found for {lang}; pass a .otf/.ttf path explicitly"
    ))
}

/// Load the explicit paragraph→target file for the staged chain.  Accepts
/// either {"pairs":[{"id":12,"source":"...","target":"..."}]} or a plain
/// object {"12":"target"}.
fn load_paragraph_pairs(
    path: &str,
) -> Result<Vec<torcular_layout::ParagraphPair>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let mut pairs = Vec::new();
    if let Some(array) = value.get("pairs").and_then(|value| value.as_array()) {
        for item in array {
            let id = item
                .get("id")
                .and_then(|value| value.as_u64())
                .ok_or_else(|| "pair without an integer id".to_string())?
                as u32;
            let target = item
                .get("target")
                .and_then(|value| value.as_str())
                .ok_or_else(|| format!("pair {id} has no target"))?
                .to_string();
            let source = item
                .get("source")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            pairs.push(torcular_layout::ParagraphPair { id, source, target });
        }
    } else if let Some(object) = value.as_object() {
        for (key, target) in object {
            let id: u32 = key
                .parse()
                .map_err(|_| format!("{key}: not a paragraph id"))?;
            let target = target
                .as_str()
                .ok_or_else(|| format!("pair {id}: target is not a string"))?
                .to_string();
            pairs.push(torcular_layout::ParagraphPair {
                id,
                source: String::new(),
                target,
            });
        }
    } else {
        return Err("expected an object or a pairs array".to_string());
    }
    Ok(pairs)
}

fn translate_dual_cli(input: &str, output: &str, args: &[String]) -> ExitCode {
    let stage = match flag_value(args, "--stage").unwrap_or("write") {
        "pages" => torcular_write::translate::TranslateStage::Pages,
        "pairs" => torcular_write::translate::TranslateStage::Pairs,
        "inspect" => torcular_write::translate::TranslateStage::Inspect,
        "write" => torcular_write::translate::TranslateStage::Write,
        other => {
            eprintln!("torcular translate-dual: --stage {other}: expected pages|pairs|inspect|write");
            return ExitCode::from(2);
        }
    };
    let pairs = match flag_value(args, "--pairs") {
        Some(path) => match load_paragraph_pairs(path) {
            Ok(pairs) => Some(pairs),
            Err(err) => {
                eprintln!("torcular translate-dual: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let staged = args.iter().any(|arg| arg == "--stage") || pairs.is_some();
    // The pages/pairs stages open and inventory the clone pages; they never
    // typeset, so an output face is not required until inspection/writing.
    let font_required = !staged
        || matches!(
            stage,
            torcular_write::translate::TranslateStage::Inspect
                | torcular_write::translate::TranslateStage::Write
        );
    let font_path = flag_value(args, "--font");
    let font_data: Option<Vec<u8>> = match &font_path {
        Some(path) => match std::fs::read(path) {
            Ok(data) => Some(data),
            Err(err) => {
                eprintln!("torcular translate-dual: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        None if !font_required => None,
        None => {
            eprintln!("torcular translate-dual: --font FONT.ttf is required (output face)");
            return ExitCode::from(2);
        }
    };
    let font_bytes: &[u8] = font_data.as_deref().unwrap_or(&[]);

    // Bold companion output font: a sibling of the requested regular face
    // with `Regular` replaced by `Bold` (NotoSerifCJKsc-Regular.otf ->
    // NotoSerifCJKsc-Bold.otf).  Optional — bold paragraphs fall back to
    // the regular face when absent.
    let bold_font_data = font_path
        .as_ref()
        .and_then(|path| std::fs::read(path.replace("Regular", "Bold")).ok());
    let seed = flag_value(args, "--seed")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0x5EED);
    let scale_floor = flag_value(args, "--scale-floor")
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.3)
        .clamp(0.1, 1.0);
    let line_skip = flag_value(args, "--line-skip")
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(1.5)
        .clamp(1.0, 3.0);
    let layout = match flag_value(args, "--layout").unwrap_or("exact") {
        "native" => torcular_write::translate::LayoutStrategy::Native,
        _ => torcular_write::translate::LayoutStrategy::Exact,
    };
    let options = torcular_write::translate::TypesetOptions {
        line_skip,
        scale_floor,
        usable_height: 0.92,
        layout,
    };
    let mock = match flag_value(args, "--mock").unwrap_or("shift") {
        "perturb" => torcular_write::translate::TranslateMock::Perturb,
        "zh" => torcular_write::translate::TranslateMock::Zh,
        "llm" => torcular_write::translate::TranslateMock::Llm,
        _ => torcular_write::translate::TranslateMock::Shift,
    };
    // Target language for LLM mode (defaults to Chinese).
    if let Some(lang) = flag_value(args, "--lang") {
        std::env::set_var("TARGET_LANG", &lang);
    }

    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular translate-dual: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    // Optional table cell grid (SLANet-plus output): table paragraphs on a
    // covered page are split into one paragraph per cell and re-flowed
    // inside their cell box.
    let mono = args.iter().any(|arg| arg == "--mono");
    // Japanese/Korean output fonts: auto-detect from the system's Noto
    // Serif CJK collection when the flags are given without a path.
    let font_jp: Option<Vec<u8>> = flag_value(args, "--font-jp").and_then(|path| {
        std::fs::read(path)
            .or_else(|_| auto_detect_cjk_font("jp"))
            .map_err(|err| eprintln!("torcular translate-dual: --font-jp: {err}"))
            .ok()
    });
    let font_ko: Option<Vec<u8>> = flag_value(args, "--font-ko").and_then(|path| {
        std::fs::read(path)
            .or_else(|_| auto_detect_cjk_font("kr"))
            .map_err(|err| eprintln!("torcular translate-dual: --font-ko: {err}"))
            .ok()
    });
    if let Some(jp) = &font_jp {
        eprintln!(
            "torcular translate-dual: JP output font loaded ({} bytes)",
            jp.len()
        );
    }
    if let Some(ko) = &font_ko {
        eprintln!(
            "torcular translate-dual: KO output font loaded ({} bytes)",
            ko.len()
        );
    }
    let cell_grids = match flag_value(args, "--cell-grid") {
        Some(path) => match load_cell_grid(&path) {
            Ok(grids) => Some(grids),
            Err(err) => {
                eprintln!("torcular translate-dual: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let input_file = torcular_syntax::PdfFile::from_bytes(bytes);
    let started = std::time::Instant::now();
    let result = if staged {
        torcular_write::translate::translate_dual_staged(
            &input_file,
            font_bytes,
            &options,
            stage,
            pairs.as_deref(),
        )
    } else {
        match &cell_grids {
            Some(grids) => torcular_write::translate::translate_dual_with_grid(
                &input_file,
                font_bytes,
                bold_font_data.as_deref(),
                grids,
                &options,
                seed,
                mock,
            ),
            None => torcular_write::translate::translate_dual_with_bold(
                &input_file,
                font_bytes,
                bold_font_data.as_deref(),
                &options,
                seed,
                mock,
            ),
        }
    };
    let (out_bytes, report) = match result {
        Ok(result) => result,
        Err(err) => {
            eprintln!("torcular translate-dual: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let out_bytes = if mono {
        match torcular_write::translate::strip_source_pages(&out_bytes) {
            Ok(mono) => mono,
            Err(err) => {
                eprintln!("torcular translate-dual: mono strip failed: {err}");
                out_bytes
            }
        }
    } else {
        out_bytes
    };
    if let Err(err) = std::fs::write(output, &out_bytes) {
        eprintln!("torcular translate-dual: {output}: {err}");
        return ExitCode::from(1);
    }

    if args.iter().any(|arg| arg == "--verify") {
        match torcular_write::translate::verify_dual(&out_bytes, &report) {
            Ok(verification) => {
                println!(
                    "verify: {} pages (expected {}), {} checks, {} missing, {} leaked -> {}",
                    verification.pages_found,
                    verification.pages_expected,
                    verification.checked,
                    verification.missing.len(),
                    verification.leaked.len(),
                    if verification.passed { "PASS" } else { "FAIL" }
                );
                if !verification.passed {
                    for (page, sample) in verification.missing.iter().take(8) {
                        eprintln!("verify: missing sample on out page {page}: {sample:?}");
                    }
                    for (page, prefix) in verification.leaked.iter().take(8) {
                        eprintln!("verify: leaked source on out page {page}: {prefix:?}");
                    }
                    return ExitCode::from(1);
                }
            }
            Err(err) => {
                eprintln!("torcular translate-dual: verify: {err}");
                return ExitCode::from(1);
            }
        }
    }

    let report_json = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into());
    if let Some(report_path) = flag_value(args, "--report") {
        if let Err(err) = std::fs::write(report_path, &report_json) {
            eprintln!("torcular translate-dual: report: {err}");
            return ExitCode::from(1);
        }
    }
    println!(
        "torcular translate-dual: {} pages, {} paragraphs translated ({} overflowed) in {:.1}s -> {output}",
        report.pages.len(),
        report.translated,
        report.overflowed,
        started.elapsed().as_secs_f64()
    );
    if flag_value(args, "--report").is_none() {
        println!("{report_json}");
    }
    ExitCode::SUCCESS
}

/// Translation map accepted by `translate --map`.
///
/// v1 is the flat `{"source": "target"}` object matched against every line or
/// block with that source text.  v2 adds a page, a bbox and optional style /
/// continuation per segment, so two lines with the same source text can be
/// translated independently.
#[derive(Clone, Debug)]
enum TranslateMap {
    Flat(std::collections::BTreeMap<String, String>),
    V2(Vec<MapSegment>),
}

#[derive(Clone, Debug, Default)]
struct MapStyle {
    /// Point size that overrides the source size for this segment.
    size: Option<f64>,
    /// Recorded in the report; switching the output face is a later task.
    font: Option<String>,
}

#[derive(Clone, Debug)]
struct MapSegment {
    page: u32,
    id: Option<String>,
    /// `[left, bottom, right, top]` in points, bottom-left origin, the same
    /// frame as the layout boxes and `layout regions`.
    bbox: [f64; 4],
    source: String,
    target: String,
    style: MapStyle,
    continuation: Option<String>,
    /// Optional XFA datasets path (form1.address.city).  When present it
    /// binds this segment to a datasets leaf before any page placement.
    field_path: Option<String>,
}

/// A segment is accepted when the intersection covers at least half of the
/// smaller box: a line inside a selected block counts, and a block whose lines
/// fill the selection counts.
const MAP_BBOX_MIN_RATIO: f64 = 0.5;

impl TranslateMap {
    fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        let serde_json::Value::Object(object) = &value else {
            return Err("expected a JSON object".to_string());
        };
        // Detect v2 by shape: a `pages` array of `{page, segments}` objects.
        if object.get("pages").is_some_and(serde_json::Value::is_array) {
            return Self::parse_v2(object);
        }
        let flat: std::collections::BTreeMap<String, String> =
            serde_json::from_value(value).map_err(|error| error.to_string())?;
        Ok(Self::Flat(flat))
    }

    fn parse_v2(object: &serde_json::Map<String, serde_json::Value>) -> Result<Self, String> {
        if let Some(schema) = object.get("schema") {
            let schema = schema
                .as_str()
                .ok_or_else(|| "schema: expected a string".to_string())?;
            if schema != "torcular.translate-map.v2" {
                return Err(format!("unsupported map schema {schema:?}"));
            }
        }
        let pages = object["pages"]
            .as_array()
            .ok_or_else(|| "pages: expected an array".to_string())?;
        let mut segments = Vec::new();
        for (page_index, page) in pages.iter().enumerate() {
            let page = page
                .as_object()
                .ok_or_else(|| format!("pages[{page_index}]: expected an object"))?;
            let number = page
                .get("page")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| format!("pages[{page_index}].page: expected a page number"))?;
            let number = u32::try_from(number)
                .ok()
                .filter(|page| *page > 0)
                .ok_or_else(|| {
                    format!("pages[{page_index}].page: expected a 1-based page number")
                })?;
            let list = page
                .get("segments")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("pages[{page_index}].segments: expected an array"))?;
            for (segment_index, segment) in list.iter().enumerate() {
                let label = format!("pages[{page_index}].segments[{segment_index}]");
                let segment = segment
                    .as_object()
                    .ok_or_else(|| format!("{label}: expected an object"))?;
                let bbox = segment
                    .get("bbox")
                    .and_then(serde_json::Value::as_array)
                    .filter(|bbox| bbox.len() == 4)
                    .ok_or_else(|| format!("{label}.bbox: expected [left, bottom, right, top]"))?;
                let mut box_ = [0.0f64; 4];
                for (value, slot) in bbox.iter().zip(box_.iter_mut()) {
                    *slot = value
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| format!("{label}.bbox: expected finite numbers"))?;
                }
                if box_[2] < box_[0] || box_[3] < box_[1] {
                    return Err(format!(
                        "{label}.bbox: right/top must not be below left/bottom"
                    ));
                }
                let source = segment
                    .get("source")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| format!("{label}.source: expected a string"))?
                    .to_string();
                let target = segment
                    .get("target")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let id = match segment.get("id") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.id: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let continuation = match segment.get("continuation") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.continuation: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let field_path = match segment.get("field_path") {
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{label}.field_path: expected a string"))?
                            .to_string(),
                    ),
                    None => None,
                };
                let mut style = MapStyle::default();
                if let Some(value) = segment.get("style") {
                    let style_object = value
                        .as_object()
                        .ok_or_else(|| format!("{label}.style: expected an object"))?;
                    if let Some(size) = style_object.get("size") {
                        let size = size
                            .as_f64()
                            .filter(|size| size.is_finite() && *size > 0.0)
                            .ok_or_else(|| {
                                format!("{label}.style.size: expected a positive number")
                            })?;
                        style.size = Some(size);
                    }
                    if let Some(font) = style_object.get("font") {
                        style.font = Some(
                            font.as_str()
                                .ok_or_else(|| format!("{label}.style.font: expected a string"))?
                                .to_string(),
                        );
                    }
                }
                segments.push(MapSegment {
                    page: number,
                    id,
                    bbox: box_,
                    source,
                    target,
                    style,
                    continuation,
                    field_path,
                });
            }
        }
        Ok(Self::V2(segments))
    }

    fn is_v2(&self) -> bool {
        matches!(self, Self::V2(_))
    }

    fn segment_count(&self) -> usize {
        match self {
            Self::Flat(_) => 0,
            Self::V2(segments) => segments.len(),
        }
    }

    fn segment(&self, index: usize) -> Option<&MapSegment> {
        match self {
            Self::Flat(_) => None,
            Self::V2(segments) => segments.get(index),
        }
    }

    /// v1 lookup, unchanged: the flat map is global and keyed by the exact
    /// line/block source text.
    fn flat_lookup<'a>(&'a self, key: &str) -> Option<&'a str> {
        match self {
            Self::Flat(map) => map
                .get(key)
                .map(String::as_str)
                .filter(|target| !target.trim().is_empty()),
            Self::V2(_) => None,
        }
    }

    /// Locale-insensitive v1 lookup for annotation text: an exact key first,
    /// then a whitespace-normalised match so a wrapped /Contents still finds
    /// its single-line map entry.
    fn flat_lookup_annotation<'a>(&'a self, key: &str) -> Option<&'a str> {
        let Self::Flat(map) = self else {
            return None;
        };
        if let Some(target) = map.get(key.trim()) {
            if !target.trim().is_empty() {
                return Some(target.as_str());
            }
        }
        let normalized = normalize_whitespace(key);
        map.iter()
            .find(|(source, _)| normalize_whitespace(source) == normalized)
            .and_then(|(_, target)| (!target.trim().is_empty()).then_some(target.as_str()))
    }

    /// Dataset match for `translate --xfa-datasets`.  v1 keys on the value
    /// text; v2 uses `field_path` first (exact), then an unused segment with
    /// the same source.  Datasets are document-level, so no page or bbox is
    /// required.
    fn match_dataset(&self, path: &str, source: &str, used: &mut [bool]) -> Option<&str> {
        let Self::V2(segments) = self else {
            return self.flat_lookup_annotation(source);
        };
        let mut by_path = None;
        let mut by_source = None;
        let key = normalize_whitespace(source);
        for (index, segment) in segments.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true) || segment.target.trim().is_empty() {
                continue;
            }
            if by_path.is_none() && segment.field_path.as_deref() == Some(path) {
                by_path = Some(index);
                continue;
            }
            if by_source.is_none()
                && !key.is_empty()
                && normalize_whitespace(&segment.source) == key
            {
                by_source = Some(index);
            }
        }
        let index = by_path.or(by_source)?;
        used[index] = true;
        Some(segments[index].target.as_str())
    }

    /// Best unused v2 segment for one layout unit on `page`.  Requires both a
    /// source match (whitespace-normalised) and a bbox overlap of at least
    /// `MAP_BBOX_MIN_RATIO` over the smaller box.
    fn match_unit(
        &self,
        page: u32,
        bbox: &torcular_layout::Rect,
        source: &str,
        used: &[bool],
    ) -> Option<usize> {
        let Self::V2(segments) = self else {
            return None;
        };
        let key = normalize_whitespace(source);
        if key.is_empty() {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (index, segment) in segments.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true)
                || segment.page != page
                || segment.target.trim().is_empty()
                || normalize_whitespace(&segment.source) != key
            {
                continue;
            }
            let ratio = bbox_match_ratio(&segment.bbox, bbox);
            if ratio < MAP_BBOX_MIN_RATIO {
                continue;
            }
            if best.is_none_or(|(_, best_ratio)| ratio > best_ratio) {
                best = Some((index, ratio));
            }
        }
        best.map(|(index, _)| index)
    }

    /// Segments that never matched a layout unit (or whose target is empty),
    /// for `report.unmatched`.
    fn unmatched_json(&self, used: &[bool]) -> Vec<serde_json::Value> {
        let Self::V2(segments) = self else {
            return Vec::new();
        };
        segments
            .iter()
            .enumerate()
            .filter(|(index, _)| !used.get(*index).copied().unwrap_or(false))
            .map(|(_, segment)| {
                let mut value = serde_json::json!({
                    "page": segment.page,
                    "source": segment.source,
                    "target": segment.target,
                    "bbox": segment.bbox,
                    "reason": if segment.target.trim().is_empty() {
                        "empty target"
                    } else {
                        "no matching line or block"
                    },
                });
                if let Some(id) = &segment.id {
                    value["id"] = serde_json::json!(id);
                }
                if let Some(continuation) = &segment.continuation {
                    value["continuation"] = serde_json::json!(continuation);
                }
                if let Some(font) = &segment.style.font {
                    value["font"] = serde_json::json!(font);
                }
                if let Some(path) = &segment.field_path {
                    value["field_path"] = serde_json::json!(path);
                }
                value
            })
            .collect()
    }
}

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bbox_match_ratio(segment: &[f64; 4], layout: &torcular_layout::Rect) -> f64 {
    let source = [
        points(layout.left),
        points(layout.bottom),
        points(layout.right),
        points(layout.top),
    ];
    let width = (segment[2].min(source[2]) - segment[0].max(source[0])).max(0.0);
    let height = (segment[3].min(source[3]) - segment[1].max(source[1])).max(0.0);
    let intersection = width * height;
    let segment_area = ((segment[2] - segment[0]) * (segment[3] - segment[1])).max(0.0);
    let source_area = ((source[2] - source[0]) * (source[3] - source[1])).max(0.0);
    let smaller = segment_area.min(source_area);
    if smaller <= 1e-9 {
        // Degenerate boxes (a single glyph with no ink height): fall back to
        // centre containment so a selected line is still matchable.
        let x = (source[0] + source[2]) / 2.0;
        let y = (source[1] + source[3]) / 2.0;
        return if x >= segment[0] && x <= segment[2] && y >= segment[1] && y <= segment[3] {
            1.0
        } else {
            0.0
        };
    }
    intersection / smaller
}

/// Annotation subtypes whose /Contents is translated.  Widgets are reported
/// separately (form values are P3-ANN-2); every other subtype is left alone.
const ANNOTATION_TEXT_SUBTYPES: [&str; 6] = [
    "FreeText",
    "Text",
    "Highlight",
    "Underline",
    "Squiggly",
    "StrikeOut",
];

/// Resolves one annotation /Contents through the map.  v2 uses the
/// annotation /Rect as the bbox (the same 0.5 overlap rule as page lines);
/// v1 falls back to the flat source lookup.
fn match_annotation<'a>(
    map: &'a TranslateMap,
    page: u32,
    rect: Option<[f64; 4]>,
    contents: &str,
    used: &mut [bool],
) -> Option<&'a str> {
    if map.is_v2() {
        let rect = rect?;
        let rect = torcular_layout::Rect::new(
            (rect[0] * 1_000_000.0).round() as i64,
            (rect[1] * 1_000_000.0).round() as i64,
            (rect[2] * 1_000_000.0).round() as i64,
            (rect[3] * 1_000_000.0).round() as i64,
        );
        let index = map.match_unit(page, &rect, contents, used)?;
        used[index] = true;
        Some(map.segment(index)?.target.as_str())
    } else {
        map.flat_lookup_annotation(contents)
    }
}

/// Matches one choice /Opt entry: the display text first, then the export
/// value when it differs.  Unlike the selection path this is called for every
/// row, so an unselected option can be translated without touching /V.
fn match_choice_option<'a>(
    map: &'a TranslateMap,
    page: u32,
    rect: Option<[f64; 4]>,
    option: &torcular_write::annotation::ChoiceOptionEntry,
    used: &mut [bool],
) -> Option<&'a str> {
    if let Some(target) = match_annotation(map, page, rect, &option.display, used) {
        return Some(target);
    }
    if option.export != option.display {
        return match_annotation(map, page, rect, &option.export, used);
    }
    None
}

/// The report section for annotation edits; absent when the document has no
/// annotation text and no form widgets to translate, skip or leave unmatched.
/// Widget outcomes live under "widgets" so documents without widgets keep
/// the P3-ANN-1 report shape.
fn annotations_report(
    translated: &[serde_json::Value],
    skipped: &[serde_json::Value],
    unmatched: &[serde_json::Value],
    widgets_translated: &[serde_json::Value],
    widgets_skipped: &[serde_json::Value],
    widgets_unmatched: &[serde_json::Value],
) -> Option<serde_json::Value> {
    let has_widgets = !widgets_translated.is_empty()
        || !widgets_skipped.is_empty()
        || !widgets_unmatched.is_empty();
    if translated.is_empty() && skipped.is_empty() && unmatched.is_empty() && !has_widgets {
        return None;
    }
    let mut value = serde_json::json!({
        "translated": translated,
        "unmatched": unmatched,
    });
    if !skipped.is_empty() {
        value["skipped"] = serde_json::json!(skipped);
    }
    if has_widgets {
        value["widgets"] = serde_json::json!({
            "translated": widgets_translated,
            "skipped": widgets_skipped,
            "unmatched": widgets_unmatched,
        });
    }
    Some(value)
}

/// Plans and applies the `--xfa-datasets` write-back.
///
/// Static datasets values are matched through the map (v1 by value text, v2 by
/// `field_path` then value), the matches are written into the datasets packet
/// in `document`, and the report records what happened.  Returns `None` when
/// the document has no XFA datasets packet, so no report section is emitted.
fn plan_xfa_datasets(
    document: &mut torcular_syntax::Document,
    map: &TranslateMap,
    used: &mut [bool],
) -> Option<(
    Vec<torcular_xfa::DatasetEdit>,
    std::collections::BTreeSet<String>,
    serde_json::Value,
)> {
    let values = {
        let form = torcular_xfa::XfaForm::from_document(document)
            .ok()
            .flatten()?;
        form.dataset_packet()?;
        form.dataset_values()
    };

    let mut targets: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut edits: Vec<torcular_xfa::DatasetEdit> = Vec::new();
    let mut unmatched_fields: Vec<serde_json::Value> = Vec::new();
    for value in values {
        if value.value.trim().is_empty() {
            continue;
        }
        match map.match_dataset(&value.path, &value.value, used) {
            Some(target) => {
                targets.insert(value.path.clone(), target.to_string());
                edits.push(torcular_xfa::DatasetEdit {
                    path: value.path,
                    value: target.to_string(),
                });
            }
            None => unmatched_fields.push(serde_json::json!({
                "path": value.path,
                "source": value.value,
                "reason": "no matching map entry",
            })),
        }
    }

    let (applied, skipped, unmatched) = match torcular_xfa::write_dataset_edits(document, &edits) {
        Ok(Some(report)) => (report.applied, report.skipped, report.unmatched),
        Ok(None) => (Vec::new(), Vec::new(), Vec::new()),
        Err(error) => {
            eprintln!("warning: translate: XFA datasets: {error}");
            let skipped = edits
                .iter()
                .map(|edit| torcular_xfa::DatasetSkip {
                    path: edit.path.clone(),
                    reason: error.to_string(),
                })
                .collect();
            (Vec::new(), skipped, Vec::new())
        }
    };

    let applied_paths: std::collections::BTreeSet<&str> =
        applied.iter().map(|value| value.path.as_str()).collect();
    let write_edits: Vec<torcular_xfa::DatasetEdit> = edits
        .iter()
        .filter(|edit| applied_paths.contains(edit.path.as_str()))
        .cloned()
        .collect();

    let mut sources = std::collections::BTreeSet::new();
    let mut fields = Vec::new();
    for old in &applied {
        sources.insert(old.value.trim().to_string());
        fields.push(serde_json::json!({
            "path": old.path,
            "source": old.value,
            "target": targets.get(&old.path).cloned().unwrap_or_default(),
        }));
    }
    let skipped_fields: Vec<serde_json::Value> = skipped
        .iter()
        .map(|skip| serde_json::json!({"path": skip.path, "reason": skip.reason}))
        .collect();
    for path in &unmatched {
        unmatched_fields.push(serde_json::json!({
            "path": path,
            "reason": "no matching datasets leaf",
        }));
    }
    let report = serde_json::json!({
        "translated": fields.len(),
        "unmatched": unmatched_fields.len(),
        "skipped": skipped_fields.len(),
        "fields": fields,
        "unmatched_fields": unmatched_fields,
        "skipped_fields": skipped_fields,
    });
    Some((write_edits, sources, report))
}

/// Report fields a v2 segment contributes to a placement.  v1 placements get
/// no new keys, so existing reports stay unchanged.
fn add_segment_fields(value: &mut serde_json::Value, segment: Option<&MapSegment>) {
    let Some(segment) = segment else {
        return;
    };
    if let Some(id) = &segment.id {
        value["id"] = serde_json::json!(id);
    }
    if let Some(continuation) = &segment.continuation {
        value["continuation"] = serde_json::json!(continuation);
    }
    if let Some(font) = &segment.style.font {
        value["font"] = serde_json::json!(font);
    }
}

fn add_map_report(value: &mut serde_json::Value, map: &TranslateMap, used: &[bool]) {
    if map.is_v2() {
        value["unmatched"] = serde_json::json!(map.unmatched_json(used));
    }
}

fn translate_pdf(input: &str, output: &str, args: &[String]) -> ExitCode {
    let map_path = match flag_value(args, "--map") {
        Some(path) => path,
        None => {
            eprintln!("torcular translate: missing --map");
            return ExitCode::from(2);
        }
    };
    let map = match std::fs::read_to_string(map_path)
        .map_err(|error| error.to_string())
        .and_then(|text| TranslateMap::parse(&text))
    {
        Ok(map) => map,
        Err(message) => {
            eprintln!("torcular translate: {map_path}: {message}");
            return ExitCode::from(1);
        }
    };
    let mut used_segments = vec![false; map.segment_count()];
    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    if !args.iter().any(|arg| arg == "--dry-run") {
        if let Err(message) = ensure_editable(&file) {
            eprintln!("torcular translate: {message}");
            return ExitCode::from(1);
        }
    }
    let mut document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };

    let font_data = match flag_value(args, "--font") {
        Some(path) => match std::fs::read(path) {
            Ok(data) => Some(data),
            Err(err) => {
                eprintln!("torcular translate: {path}: {err}");
                return ExitCode::from(1);
            }
        },
        // No explicit face: pick one from the font map so CJK targets do not
        // fall back to a Latin substitute.  `--font-map` names the table;
        // omitting it keeps the writer's default substitution.
        None => {
            let target = flag_value(args, "--font-map").and_then(|path| {
                std::fs::read_to_string(path).ok().and_then(|text| {
                    serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|value| {
                            value["default"]["target"]
                                .as_str()
                                .map(str::to_string)
                        })
                })
            });
            match target {
                Some(name) => match auto_detect_cjk_font("zh") {
                    Ok(data) => {
                        eprintln!("torcular translate: output face {name} (system font)");
                        Some(data)
                    }
                    Err(err) => {
                        eprintln!("torcular translate: {err}");
                        None
                    }
                },
                None => None,
            }
        }
    };
    // --shaped-measure shapes the measurement and, when the run is a plain
    // one-to-one mapping, carries the same kern into the painted TJ array so
    // ink width matches the measurement.  Ligatures and joined scripts still
    // paint unshaped (T-TYPE-1b2).  Off keeps the per-character widths and the
    // plain Tj bytes of the 29a526e binary.
    let measure = if args.iter().any(|arg| arg == "--shaped-measure") {
        Measure::ON
    } else {
        Measure::OFF
    };
    let shaped_measure = measure.shaped
        && font_data
            .as_deref()
            .is_some_and(torcular_write::shaping::shaping_supported);
    let reflow = args.iter().any(|arg| arg == "--reflow");
    let bilingual = args.iter().any(|arg| arg == "--bilingual");
    let in_place = args.iter().any(|arg| arg == "--in-place");
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let surgical = args.iter().any(|arg| arg == "--surgical");
    let xfa_datasets = args.iter().any(|arg| arg == "--xfa-datasets");
    let qa_strict = args.iter().any(|arg| arg == "--qa-strict");
    let qa_tolerance = match flag_value(args, "--qa-tolerance") {
        Some(value) => match value.parse::<f64>() {
            Ok(tolerance) if tolerance.is_finite() && tolerance >= 0.0 => Some(tolerance),
            _ => {
                eprintln!("torcular translate: --qa-tolerance: expected a non-negative number");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let qa_dpi = match flag_value(args, "--qa-dpi") {
        Some(value) => match value.parse::<f32>() {
            Ok(dpi) if dpi.is_finite() && dpi > 0.0 => Some(dpi),
            _ => {
                eprintln!("torcular translate: --qa-dpi: expected a positive number");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let qa_config = (args.iter().any(|arg| arg == "--qa")
        || qa_strict
        || qa_tolerance.is_some()
        || qa_dpi.is_some())
    .then(|| qa::QaConfig {
        dpi: qa_dpi.unwrap_or(72.0),
        tolerance: qa_tolerance.unwrap_or(qa::DEFAULT_TOLERANCE),
        iou_threshold: qa::DEFAULT_IOU,
        mask_pad_pt: qa::DEFAULT_MASK_PAD_PT,
        strict: qa_strict,
    });
    if in_place && reflow {
        eprintln!("torcular translate: --in-place cannot be combined with --reflow");
        return ExitCode::from(2);
    }
    if in_place && bilingual {
        eprintln!("torcular translate: --in-place cannot be combined with --bilingual");
        return ExitCode::from(2);
    }
    if surgical && in_place {
        eprintln!("torcular translate: --surgical cannot be combined with --in-place");
        return ExitCode::from(2);
    }
    if surgical && bilingual {
        eprintln!("torcular translate: --surgical cannot be combined with --bilingual");
        return ExitCode::from(2);
    }
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular translate: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    if let Some(filter) = &page_filter {
        if !info.pages.iter().any(|page| filter.contains(&page.index)) {
            eprintln!("torcular translate: --pages selects no page in this document");
            return ExitCode::from(1);
        }
    }
    let mut overlay = Vec::new();
    // Source lines that had a single MCID but could not be re-tagged (a
    // neighbouring line shares the MCID, or a reflow split it into several
    // output lines) fall back to an unmarked overlay and are counted here.
    let mut untagged_fallback_lines = 0usize;
    let mut replacements = Vec::new();
    let mut placements: Vec<serde_json::Value> = Vec::new();
    let mut qa_placements: Vec<qa::PlacementInput> = Vec::new();
    let mut reflow_skipped: Vec<serde_json::Value> = Vec::new();
    let mut unsupported_layout: Vec<serde_json::Value> = Vec::new();
    let mut region_pages: Vec<serde_json::Value> = Vec::new();
    let mut selection: std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>> =
        std::collections::BTreeMap::new();
    // QA mask: every source text line, translated or left untouched.  It is
    // not the strip selection (which stays translated-only); it only tells
    // the mask-aware diff that changes on preserved source text are not
    // translation spill.
    let mut qa_mask: std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>> =
        std::collections::BTreeMap::new();
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    // Static datasets write-back is opt-in: without the flag the document and
    // the output bytes follow the existing path exactly.
    let mut xfa_dataset_sources: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut xfa_dataset_edits: Vec<torcular_xfa::DatasetEdit> = Vec::new();
    let mut xfa_datasets_report: Option<serde_json::Value> = None;
    if xfa_datasets {
        if let Some((edits, sources, report)) =
            plan_xfa_datasets(&mut document, &map, &mut used_segments)
        {
            xfa_dataset_edits = edits;
            xfa_dataset_sources = sources;
            xfa_datasets_report = Some(report);
        }
    }
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        // A datasets value that the XFA painter already draws should not be
        // overlaid a second time.  Only pages painted from the template (the
        // XFA-owned fallback page) qualify; a static page whose visible text
        // comes from its content stream keeps the normal overlay path.
        let xfa_painted = !xfa_dataset_sources.is_empty()
            && torcular_content::page_is_xfa_fallback(&document, page.object_id);
        let mut interpreter = torcular_content::Interpreter::for_page_with_search_and_fonts(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if run_page_or_xfa(
            &mut interpreter,
            &document,
            page,
            &search,
            "translate",
            xfa_datasets,
        )
        .is_err()
        {
            continue;
        }
        let (layout, display_list) = interpreter.finish_page();
        // The translation-facing view of the page: text lines are the unit,
        // graphic regions are the keep-out.  Reported per placement and used
        // as the surgical strip selection below.
        let page_regions = torcular_content::page_regions(&layout, &display_list, page);
        region_pages.push(region_page_json(&page_regions));
        {
            let boxes = qa_mask.entry(page.index).or_default();
            for block in &layout.blocks {
                for line in &block.lines {
                    boxes.push(line_selection_box(&layout, line));
                }
            }
        }
        if reflow {
            for (block_index, block) in layout.blocks.iter().enumerate() {
                // RTL and vertical/rotated lines keep their source layout: the
                // reflow path below only draws horizontal lines.  Supported
                // lines of a mixed block are still translated; the unsupported
                // lines of that block are never stripped.
                let vertical_flags = vertical_cjk_lines(&layout, block);
                let mut supported: Vec<&torcular_layout::Line> = Vec::new();
                let mut unsupported_reason = None;
                let mut unsupported_lines = 0usize;
                let mut unsupported_source: Vec<String> = Vec::new();
                for (index, line) in block.lines.iter().enumerate() {
                    if xfa_painted && xfa_dataset_sources.contains(line_text(&layout, line).trim())
                    {
                        continue;
                    }
                    let runs = layout.line_runs(line);
                    let reason = unsupported_layout_reason(
                        vertical_flags.get(index).copied().unwrap_or(false)
                            || runs.iter().any(|run| run.vertical),
                        runs.iter()
                            .any(|run| matches!(run.dir, torcular_layout::TextDirection::Rtl)),
                        line.orientation,
                    );
                    match reason {
                        Some(reason) => {
                            unsupported_lines += 1;
                            unsupported_source.push(line_text(&layout, line));
                            unsupported_reason.get_or_insert(reason);
                        }
                        None => supported.push(line),
                    }
                }
                if let Some(reason) = unsupported_reason {
                    let kept_source = supported
                        .iter()
                        .map(|line| line_text(&layout, line))
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    unsupported_layout.push(serde_json::json!({
                        "page": page.index,
                        "source": unsupported_source.join(" "),
                        "kept_source": kept_source,
                        "reason": reason,
                        "unsupported_lines": unsupported_lines,
                        "kept_lines": supported.len(),
                        "bbox": [
                            points(block.bbox.left),
                            points(block.bbox.bottom),
                            points(block.bbox.right),
                            points(block.bbox.top),
                        ],
                    }));
                }
                if supported.is_empty() {
                    continue;
                }
                let sources: Vec<String> = supported
                    .iter()
                    .map(|line| line_text(&layout, line))
                    .filter(|text| !text.is_empty())
                    .collect();
                if sources.is_empty() {
                    continue;
                }
                let block_source = sources.join(" ");
                let (target, matched_segment) = if map.is_v2() {
                    match map.match_unit(page.index, &block.bbox, &block_source, &used_segments) {
                        Some(index) => {
                            used_segments[index] = true;
                            let segment = map.segment(index).expect("matched segment");
                            (Some(segment.target.clone()), Some(segment))
                        }
                        None => {
                            // Reflow translates a whole block, but a map may
                            // select one line of a multi-line block.  Use the
                            // line targets, in line order, as the block's
                            // translation.
                            let mut parts = Vec::new();
                            let mut first = None;
                            for line in &block.lines {
                                let line_source = line_text(&layout, line);
                                if line_source.is_empty() {
                                    continue;
                                }
                                let Some(index) = map.match_unit(
                                    page.index,
                                    &line.bbox,
                                    &line_source,
                                    &used_segments,
                                ) else {
                                    continue;
                                };
                                used_segments[index] = true;
                                let segment = map.segment(index).expect("matched segment");
                                if first.is_none() {
                                    first = Some(segment);
                                }
                                parts.push(segment.target.clone());
                            }
                            if parts.is_empty() {
                                (None, None)
                            } else {
                                (Some(parts.join(" ")), first)
                            }
                        }
                    }
                } else {
                    let target = map
                        .flat_lookup(&block_source)
                        .map(str::to_string)
                        .or_else(|| {
                            let joined = sources
                                .iter()
                                .filter_map(|source| map.flat_lookup(source))
                                .collect::<Vec<_>>()
                                .join(" ");
                            (!joined.is_empty()).then_some(joined)
                        });
                    (target, None)
                };
                let Some(target) = target else {
                    continue;
                };
                // The placement and strip unit is the supported line subset:
                // unsupported lines may share the block box but must not be
                // removed.
                let mut qa_bbox = supported[0].bbox;
                for line in supported.iter().skip(1) {
                    qa_bbox = torcular_layout::Rect::new(
                        qa_bbox.left.min(line.bbox.left),
                        qa_bbox.bottom.min(line.bbox.bottom),
                        qa_bbox.right.max(line.bbox.right),
                        qa_bbox.top.max(line.bbox.top),
                    );
                }
                // Place from the source line geometry instead of a single
                // baseline ladder: a block's lines can be spread over the
                // whole page (sparse swatch sheets) or set on a curve, so a
                // ladder from the first baseline runs off the page.
                let lines_in: Vec<ReflowLineInput> = supported
                    .iter()
                    .filter_map(|line| {
                        let run = layout.line_runs(line).first()?;
                        let size = run.font_size as f64 / 1_000_000.0;
                        let bbox = [
                            line.bbox.left as f64 / 1_000_000.0,
                            line.bbox.bottom as f64 / 1_000_000.0,
                            line.bbox.right as f64 / 1_000_000.0,
                            line.bbox.top as f64 / 1_000_000.0,
                        ];
                        let (x, baseline) = reflow_anchor(
                            line.orientation == 0,
                            run.origin.x as f64 / 1_000_000.0,
                            line.baseline as f64 / 1_000_000.0,
                            bbox,
                            size,
                        );
                        Some(ReflowLineInput {
                            x,
                            baseline,
                            bbox,
                            size,
                        })
                    })
                    .collect();
                if lines_in.is_empty() {
                    continue;
                }
                let source_size = lines_in[0].size as f32;
                let base_size = matched_segment
                    .and_then(|segment| segment.style.size)
                    .map_or(source_size, |size| size as f32);
                if base_size <= 0.0 {
                    continue;
                }
                let block_box = [
                    qa_bbox.left as f64 / 1_000_000.0,
                    qa_bbox.bottom as f64 / 1_000_000.0,
                    qa_bbox.right as f64 / 1_000_000.0,
                    qa_bbox.top as f64 / 1_000_000.0,
                ];
                let crop = &page.page_box.crop;
                let page_box = [
                    crop.left as f64 / 1_000_000.0,
                    crop.bottom as f64 / 1_000_000.0,
                    crop.right as f64 / 1_000_000.0,
                    crop.top as f64 / 1_000_000.0,
                ];
                // Growth may use empty page area but never leave the page; the
                // preserved boxes below keep it off other text and graphics.
                let growth_limit = page_box;
                // Other blocks' lines and this block's unsupported lines are
                // preserved boxes growth must not enter.
                let mut obstacles: Vec<[f64; 4]> = Vec::new();
                for (index, other) in layout.blocks.iter().enumerate() {
                    for line in &other.lines {
                        if index == block_index
                            && supported.iter().any(|kept| std::ptr::eq(*kept, line))
                        {
                            continue;
                        }
                        obstacles.push([
                            line.bbox.left as f64 / 1_000_000.0,
                            line.bbox.bottom as f64 / 1_000_000.0,
                            line.bbox.right as f64 / 1_000_000.0,
                            line.bbox.top as f64 / 1_000_000.0,
                        ]);
                    }
                }
                // Non-background graphics are preserved too; a page-wide fill
                // is paper and does not obstruct growth.
                for region in &page_regions.regions {
                    if region.page_ratio >= 0.5 {
                        continue;
                    }
                    obstacles.push([
                        region.bbox.left as f64 / 1_000_000.0,
                        region.bbox.bottom as f64 / 1_000_000.0,
                        region.bbox.right as f64 / 1_000_000.0,
                        region.bbox.top as f64 / 1_000_000.0,
                    ]);
                }
                let plan = plan_reflow(
                    measure,
                    font_data.as_deref(),
                    &target,
                    base_size,
                    block_box,
                    page_box,
                    growth_limit,
                    &obstacles,
                    &lines_in,
                );
                let cover = if bilingual || surgical {
                    None
                } else {
                    Some([
                        qa_bbox.left as f32 / 1_000_000.0,
                        qa_bbox.bottom as f32 / 1_000_000.0,
                        qa_bbox.width() as f32 / 1_000_000.0,
                        qa_bbox.height() as f32 / 1_000_000.0,
                    ])
                };
                // The pre-fix ladder box, kept in the report so a reviewer
                // can see what the placement used to be.
                let legacy_draw = legacy_reflow_box(
                    measure,
                    font_data.as_deref(),
                    &target,
                    base_size,
                    block_box,
                    lines_in[0].x,
                    lines_in[0].baseline,
                );
                if let Some(reason) = plan.skipped.clone() {
                    reflow_skipped.push(serde_json::json!({
                        "page": page.index,
                        "source": block_source,
                        "reason": reason,
                        "bbox": [
                            points(qa_bbox.left),
                            points(qa_bbox.bottom),
                            points(qa_bbox.right),
                            points(qa_bbox.top),
                        ],
                        "legacy_draw_bbox": legacy_draw.map(|b| b.map(round3)),
                    }));
                    // Leave the source text untouched: a skipped block keeps
                    // its original lines instead of losing them to a strip
                    // that has no replacement.
                    continue;
                }
                let draw_box = plan.draw.map(|b| {
                    torcular_layout::Rect::new(
                        (b[0] * 1_000_000.0).round() as i64,
                        (b[1] * 1_000_000.0).round() as i64,
                        (b[2] * 1_000_000.0).round() as i64,
                        (b[3] * 1_000_000.0).round() as i64,
                    )
                });
                // One MCID may only appear once: a reflow that wrapped the
                // source into several output lines cannot re-use it for every
                // line, so the whole block falls back to unmarked text.
                let block_mcid = eligible_mcid(&layout, &supported);
                let emitted = plan
                    .lines
                    .iter()
                    .filter(|line| !line.text.is_empty())
                    .count();
                let mcid = block_mcid.filter(|_| emitted == 1);
                if block_mcid.is_some() && mcid.is_none() {
                    untagged_fallback_lines += emitted;
                }
                for (index, line) in plan.lines.iter().enumerate() {
                    if line.text.is_empty() {
                        continue;
                    }
                    overlay.push(torcular_write::OverlayText {
                        page: page.index,
                        x: line.x as f32,
                        y: line.baseline as f32,
                        size: plan.size,
                        text: line.text.clone(),
                        cover: if index == 0 { cover } else { None },
                        shaped: shaped_measure,
                        mcid,
                    });
                }
                // The translated unit is the block, but the strip unit is the
                // line: a block box may enclose lines of a neighbouring block
                // on a dense sheet, and those must not lose their text.
                let boxes = selection.entry(page.index).or_default();
                for line in &supported {
                    boxes.push(line_selection_box(&layout, line));
                }
                let region = qa::region_union(&page_regions, qa_bbox);
                let grown = !plan.growth.is_zero();
                let allow = grown.then(|| {
                    torcular_layout::Rect::new(
                        (plan.bounds[0] * 1_000_000.0).round() as i64,
                        (plan.bounds[1] * 1_000_000.0).round() as i64,
                        (plan.bounds[2] * 1_000_000.0).round() as i64,
                        (plan.bounds[3] * 1_000_000.0).round() as i64,
                    )
                });
                let mut directions = Vec::new();
                if plan.growth.right > 1e-9 {
                    directions.push("right");
                }
                if plan.growth.down > 1e-9 {
                    directions.push("down");
                }
                if plan.growth.left > 1e-9 {
                    directions.push("left");
                }
                if plan.growth.up > 1e-9 {
                    directions.push("up");
                }
                let growth = serde_json::json!({
                    "dx": round3(plan.growth.left + plan.growth.right),
                    "dy": round3(plan.growth.down + plan.growth.up),
                    "left": round3(plan.growth.left),
                    "right": round3(plan.growth.right),
                    "down": round3(plan.growth.down),
                    "up": round3(plan.growth.up),
                    "directions": directions,
                    "bbox": plan.bounds.map(round3),
                });
                qa_placements.push(qa::PlacementInput {
                    page: page.index,
                    source: block_source.clone(),
                    bbox: qa_bbox,
                    draw: draw_box,
                    region,
                    allow,
                    line_level: false,
                });
                let mut placement = serde_json::json!({
                    "page": page.index,
                    "source": block_source,
                    "target": target,
                    "mode": "reflow",
                    "lines": plan.lines.len(),
                    // The wrapped text, so a report reader can check line
                    // breaking (CJK 禁则) without re-extracting the PDF.
                    "wrapped": plan
                        .lines
                        .iter()
                        .map(|line| line.text.clone())
                        .collect::<Vec<_>>(),
                    "font_size": plan.size,
                    "scale": plan.size / source_size,
                    "bbox": [
                        points(qa_bbox.left),
                        points(qa_bbox.bottom),
                        points(qa_bbox.right),
                        points(qa_bbox.top),
                    ],
                    // What the old first-baseline ladder would have drawn and
                    // what we draw now; equal means the fix left it alone.
                    "legacy_draw_bbox": legacy_draw.map(|b| b.map(round3)),
                    "draw_bbox": plan.draw.map(|b| b.map(round3)),
                    "region": region_summary(&page_regions, &qa_bbox),
                    "growth": growth,
                    "allowed_bbox": grown.then(|| plan.bounds.map(round3)),
                });
                add_segment_fields(&mut placement, matched_segment);
                placements.push(placement);
            }
        } else {
            for block in &layout.blocks {
                for line in &block.lines {
                    let line_runs = layout.line_runs(line);
                    // Compact runs carry a glyph range instead of a String;
                    // reading run.text here returned empty and made the
                    // default (non-reflow) path find no translations.
                    let source = line_text(&layout, line);
                    if xfa_painted && xfa_dataset_sources.contains(source.trim()) {
                        continue;
                    }
                    let (target, matched_segment) = if map.is_v2() {
                        match map.match_unit(page.index, &line.bbox, &source, &used_segments) {
                            Some(index) => {
                                used_segments[index] = true;
                                let segment = map.segment(index).expect("matched segment");
                                (segment.target.as_str(), Some(segment))
                            }
                            None => continue,
                        }
                    } else {
                        match map.flat_lookup(&source) {
                            Some(target) => (target, None),
                            None => continue,
                        }
                    };
                    let Some(first) = line_runs.first() else {
                        continue;
                    };
                    let mut size = first.font_size as f32 / 1_000_000.0;
                    if let Some(style_size) = matched_segment.and_then(|segment| segment.style.size)
                    {
                        size = style_size as f32;
                    }
                    if size <= 0.0 {
                        continue;
                    }
                    let original_size = size;
                    let source_width = line.bbox.width() as f64 / 1_000_000.0;
                    let mut target_width = match &font_data {
                        Some(_) => 0.0,
                        None => {
                            torcular_write::measure_standard_text_width(target, f64::from(size))
                        }
                    };
                    if let Some(font_data) = &font_data {
                        if let Some(width) = measure.width(font_data, target, f64::from(size)) {
                            target_width = width;
                            if width > source_width && source_width > 0.0 {
                                size = (f64::from(size) * source_width / width) as f32;
                            }
                        }
                    }
                    let target_box = [
                        first.origin.x as f32 / 1_000_000.0,
                        line.baseline as f32 / 1_000_000.0 - size * 0.25,
                        first.origin.x as f32 / 1_000_000.0 + target_width as f32,
                        line.baseline as f32 / 1_000_000.0 + size * 0.95,
                    ];
                    let mut collisions = 0;
                    for other_block in &layout.blocks {
                        for other_line in &other_block.lines {
                            let other_box = [
                                other_line.bbox.left as f32 / 1_000_000.0,
                                other_line.bbox.bottom as f32 / 1_000_000.0,
                                other_line.bbox.right as f32 / 1_000_000.0,
                                other_line.bbox.top as f32 / 1_000_000.0,
                            ];
                            if other_box
                                == [
                                    line.bbox.left as f32 / 1_000_000.0,
                                    line.bbox.bottom as f32 / 1_000_000.0,
                                    line.bbox.right as f32 / 1_000_000.0,
                                    line.bbox.top as f32 / 1_000_000.0,
                                ]
                            {
                                continue;
                            }
                            if overlap_area(target_box, other_box) > 1.0 {
                                collisions += 1;
                            }
                        }
                    }
                    let overflow = if source_width > 0.0 {
                        ((target_width - source_width).max(0.0) / source_width) as f32
                    } else {
                        0.0
                    };
                    selection
                        .entry(page.index)
                        .or_default()
                        .push(line_selection_box(&layout, line));
                    let draw_box = target_box;
                    let draw_rect = torcular_layout::Rect::new(
                        (f64::from(draw_box[0]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[1]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[2]) * 1_000_000.0).round() as i64,
                        (f64::from(draw_box[3]) * 1_000_000.0).round() as i64,
                    );
                    let region = qa::region_union(&page_regions, line.bbox);
                    qa_placements.push(qa::PlacementInput {
                        page: page.index,
                        source: source.clone(),
                        bbox: line.bbox,
                        draw: Some(draw_rect),
                        region,
                        allow: None,
                        line_level: true,
                    });
                    let mut placement = serde_json::json!({
                        "page": page.index,
                        "mode": if in_place { "in-place" } else { "overlay" },
                        "source": source,
                        "target": target,
                        "source_width": source_width as f32,
                        "target_width": target_width as f32,
                        "font_size": size,
                        "scale": if original_size > 0.0 { size / original_size } else { 1.0 },
                        "overflow": overflow,
                        "collisions": collisions,
                        "bbox": [
                            points(line.bbox.left),
                            points(line.bbox.bottom),
                            points(line.bbox.right),
                            points(line.bbox.top),
                        ],
                        "region": region_summary(&page_regions, &line.bbox),
                    });
                    add_segment_fields(&mut placement, matched_segment);
                    placements.push(placement);
                    if in_place {
                        replacements.push(torcular_write::TextReplacement {
                            page: page.index,
                            source: source.clone(),
                            target: target.to_string(),
                        });
                    } else {
                        let source_mcid = eligible_mcid(&layout, &[line]);
                        if source_mcid.is_none() && layout.line_mcid(line).is_some() {
                            untagged_fallback_lines += 1;
                        }
                        overlay.push(torcular_write::OverlayText {
                            page: page.index,
                            x: first.origin.x as f32 / 1_000_000.0,
                            y: line.baseline as f32 / 1_000_000.0,
                            size: size.max(5.0),
                            text: target.to_string(),
                            shaped: shaped_measure,
                            mcid: source_mcid,
                            cover: if surgical || args.iter().any(|arg| arg == "--bilingual") {
                                None
                            } else {
                                Some([
                                    line.bbox.left as f32 / 1_000_000.0 - 0.5,
                                    line.bbox.bottom as f32 / 1_000_000.0 - 0.5,
                                    line.bbox.width() as f32 / 1_000_000.0 + 1.0,
                                    line.bbox.height() as f32 / 1_000_000.0 + 1.0,
                                ])
                            },
                        });
                    }
                }
            }
        }
    }

    // Annotation text is not part of the page layout, so it is matched after
    // the page pass: v2 segments a translated line already consumed are not
    // reused for an annotation with the same source.  Form widgets are
    // matched through their inherited /V; the writer applies /V and /AP.
    let mut annotation_edits: Vec<torcular_write::annotation::AnnotationTextEdit> = Vec::new();
    let mut widget_value_edits: Vec<torcular_write::annotation::WidgetValueEdit> = Vec::new();
    let mut annotations_translated: Vec<serde_json::Value> = Vec::new();
    let mut annotations_skipped: Vec<serde_json::Value> = Vec::new();
    let mut annotations_unmatched: Vec<serde_json::Value> = Vec::new();
    let mut widgets_translated: Vec<serde_json::Value> = Vec::new();
    let mut widgets_skipped: Vec<serde_json::Value> = Vec::new();
    let mut widgets_unmatched: Vec<serde_json::Value> = Vec::new();
    for page in &info.pages {
        if page_filter
            .as_ref()
            .is_some_and(|filter| !filter.contains(&page.index))
        {
            continue;
        }
        let widgets =
            torcular_write::annotation::page_widgets(&document, page.index, page.object_id);
        for annotation in
            torcular_write::annotation::page_annotations(&document, page.index, page.object_id)
        {
            // Inline entries are addressed by /Annots index; keep that in the
            // report id so a name does not hide which entry was edited.
            let id = match (annotation.name.clone(), annotation.object.inline_index()) {
                (Some(name), Some(index)) => format!("annots[{index}] {name}"),
                (Some(name), None) => name,
                (None, _) => annotation.object.label(),
            };
            if annotation.subtype == "Widget" {
                let Some(widget) = widgets
                    .iter()
                    .find(|widget| widget.widget == annotation.object)
                else {
                    continue;
                };
                let widget_id = match (widget.name.clone(), widget.widget.inline_index()) {
                    (Some(name), Some(index)) => format!("annots[{index}] {name}"),
                    (Some(name), None) => name,
                    (None, _) => id.clone(),
                };
                let skip = |reason: &str, detail: Option<String>| {
                    let mut value = serde_json::json!({
                        "page": page.index,
                        "subtype": "Widget",
                        "id": widget_id,
                        "reason": reason,
                    });
                    if let Some(detail) = detail {
                        value["detail"] = serde_json::json!(detail);
                    }
                    value
                };
                if widget.read_only {
                    widgets_skipped.push(skip("read_only", None));
                    continue;
                }
                if widget.hidden {
                    widgets_skipped.push(skip("hidden", None));
                    continue;
                }
                if !matches!(widget.field_type.as_deref(), Some("Tx")) {
                    match widget.field_type.as_deref() {
                        Some("Ch") => {
                            let selections = torcular_write::annotation::choice_selections(
                                &document,
                                widget.widget,
                            );
                            if selections.is_empty() {
                                widgets_skipped.push(skip("empty_value", None));
                                continue;
                            }
                            // Every /Opt row is a translation target, not only
                            // the selected ones: a list box paints unselected
                            // rows too, and a combo keeps the other choices in
                            // /Opt.  Match each row once by display, then by
                            // export, so /V can reuse the selected row's target.
                            let options = torcular_write::annotation::choice_options(
                                &document,
                                widget.widget,
                            );
                            let mut option_targets: Vec<Option<String>> = vec![None; options.len()];
                            let mut matched = false;
                            for (slot, option) in option_targets.iter_mut().zip(&options) {
                                if let Some(target) = match_choice_option(
                                    &map,
                                    page.index,
                                    widget.rect,
                                    option,
                                    &mut used_segments,
                                ) {
                                    *slot = Some(target.to_string());
                                    matched = true;
                                }
                            }
                            let translated: std::collections::HashMap<i64, &str> = options
                                .iter()
                                .zip(&option_targets)
                                .filter_map(|(option, target)| {
                                    target.as_deref().map(|target| (option.index, target))
                                })
                                .collect();
                            let mut targets = Vec::with_capacity(selections.len());
                            let mut displays = Vec::with_capacity(selections.len());
                            for selection in &selections {
                                displays.push(selection.display.clone());
                                match translated.get(&selection.index) {
                                    Some(target) => {
                                        targets.push(torcular_write::annotation::ChoiceValue {
                                            value: (*target).to_string(),
                                            display: Some((*target).to_string()),
                                        });
                                    }
                                    None => {
                                        targets.push(torcular_write::annotation::ChoiceValue {
                                            value: selection.export.clone(),
                                            display: None,
                                        });
                                    }
                                }
                            }
                            if !matched {
                                widgets_unmatched.push(serde_json::json!({
                                    "page": page.index,
                                    "subtype": "Widget",
                                    "kind": "choice",
                                    "id": widget_id,
                                    "source": displays.join(" / "),
                                    "reason": if map.is_v2() {
                                        "no matching segment (page + /Rect bbox + source)"
                                    } else {
                                        "no map entry"
                                    },
                                }));
                                continue;
                            }
                            let option_edits: Vec<torcular_write::annotation::ChoiceOption> =
                                options
                                    .iter()
                                    .zip(&option_targets)
                                    .filter_map(|(option, target)| {
                                        target.as_ref().map(|target| {
                                            torcular_write::annotation::ChoiceOption {
                                                index: option.index as usize,
                                                display: target.clone(),
                                            }
                                        })
                                    })
                                    .collect();
                            let options_translated = option_edits.len();
                            let edit = torcular_write::annotation::WidgetValueEdit {
                                page: page.index,
                                widget: widget.widget,
                                target: torcular_write::annotation::WidgetValueTarget::Choice {
                                    values: targets.clone(),
                                    options: option_edits,
                                },
                            };
                            if let Err(problem) = torcular_write::annotation::preflight_widget_value(
                                &mut document,
                                &edit,
                                &search,
                            ) {
                                let mut value = skip(problem.reason, problem.detail.clone());
                                if !problem.missing_glyphs.is_empty() {
                                    value["missing_glyphs"] = serde_json::json!(problem
                                        .missing_glyphs
                                        .iter()
                                        .collect::<String>());
                                }
                                widgets_skipped.push(value);
                                continue;
                            }
                            widget_value_edits.push(edit);
                            widgets_translated.push(serde_json::json!({
                                "page": page.index,
                                "subtype": "Widget",
                                "kind": "choice",
                                "id": widget_id,
                                "source": displays.join(" / "),
                                "target": targets
                                    .iter()
                                    .map(|value| value.value.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" / "),
                                "options": options_translated,
                                "appearance": "regenerated",
                            }));
                            continue;
                        }
                        Some("Btn") => {
                            // /Ff bit 17 is Pushbutton: never a value target.
                            if widget.flags & 65536 != 0 {
                                widgets_skipped.push(skip("push_button", None));
                                continue;
                            }
                            let source = match &widget.value {
                                torcular_write::annotation::FieldValueKind::Text(text) => {
                                    text.clone()
                                }
                                _ => widget.state.clone().unwrap_or_else(|| "Off".to_string()),
                            };
                            let Some(target) = match_annotation(
                                &map,
                                page.index,
                                widget.rect,
                                &source,
                                &mut used_segments,
                            ) else {
                                widgets_unmatched.push(serde_json::json!({
                                    "page": page.index,
                                    "subtype": "Widget",
                                    "kind": "button",
                                    "id": widget_id,
                                    "source": source,
                                    "reason": if map.is_v2() {
                                        "no matching segment (page + /Rect bbox + source)"
                                    } else {
                                        "no map entry"
                                    },
                                }));
                                continue;
                            };
                            let edit = torcular_write::annotation::WidgetValueEdit {
                                page: page.index,
                                widget: widget.widget,
                                target: torcular_write::annotation::WidgetValueTarget::ButtonState(
                                    target.to_string(),
                                ),
                            };
                            if let Err(problem) = torcular_write::annotation::preflight_widget_value(
                                &mut document,
                                &edit,
                                &search,
                            ) {
                                let mut value = skip(problem.reason, problem.detail.clone());
                                if !problem.missing_glyphs.is_empty() {
                                    value["missing_glyphs"] = serde_json::json!(problem
                                        .missing_glyphs
                                        .iter()
                                        .collect::<String>());
                                }
                                widgets_skipped.push(value);
                                continue;
                            }
                            widget_value_edits.push(edit);
                            widgets_translated.push(serde_json::json!({
                                "page": page.index,
                                "subtype": "Widget",
                                "kind": "button",
                                "id": widget_id,
                                "source": source,
                                "target": target,
                                "appearance": "state-only",
                            }));
                            continue;
                        }
                        _ => {}
                    }
                    widgets_skipped.push(skip("not_text_field", widget.field_type.clone()));
                    continue;
                }
                let source = match &widget.value {
                    torcular_write::annotation::FieldValueKind::Text(text) => text.clone(),
                    torcular_write::annotation::FieldValueKind::Empty
                    | torcular_write::annotation::FieldValueKind::Missing => {
                        widgets_skipped.push(skip("empty_value", None));
                        continue;
                    }
                    torcular_write::annotation::FieldValueKind::Other => {
                        widgets_skipped.push(skip("value_not_string", None));
                        continue;
                    }
                };
                let Some(target) =
                    match_annotation(&map, page.index, widget.rect, &source, &mut used_segments)
                else {
                    widgets_unmatched.push(serde_json::json!({
                        "page": page.index,
                        "subtype": "Widget",
                        "id": widget_id,
                        "source": source,
                        "reason": if map.is_v2() {
                            "no matching segment (page + /Rect bbox + source)"
                        } else {
                            "no map entry"
                        },
                    }));
                    continue;
                };
                if let Err(problem) = torcular_write::annotation::preflight_text_widget(
                    &mut document,
                    widget.widget,
                    target,
                    &search,
                    font_data.as_deref(),
                ) {
                    let mut value = skip(problem.reason, problem.detail.clone());
                    if !problem.missing_glyphs.is_empty() {
                        value["missing_glyphs"] =
                            serde_json::json!(problem.missing_glyphs.iter().collect::<String>());
                    }
                    widgets_skipped.push(value);
                    continue;
                }
                annotation_edits.push(torcular_write::annotation::AnnotationTextEdit {
                    page: page.index,
                    annotation: widget.widget,
                    text: target.to_string(),
                });
                widgets_translated.push(serde_json::json!({
                    "page": page.index,
                    "subtype": "Widget",
                    "id": widget_id,
                    "source": source,
                    "target": target,
                    "appearance": "regenerated",
                }));
                continue;
            }
            if !ANNOTATION_TEXT_SUBTYPES.contains(&annotation.subtype.as_str()) {
                continue;
            }
            let Some(contents) = annotation.contents.clone() else {
                continue;
            };
            let Some(target) = match_annotation(
                &map,
                page.index,
                annotation.rect,
                &contents,
                &mut used_segments,
            ) else {
                annotations_unmatched.push(serde_json::json!({
                    "page": page.index,
                    "subtype": annotation.subtype,
                    "id": id,
                    "source": contents,
                    "reason": if map.is_v2() {
                        "no matching segment (page + /Rect bbox + source)"
                    } else {
                        "no map entry"
                    },
                }));
                continue;
            };
            // A FreeText target the standard Helvetica cannot paint needs the
            // supplied face; without one the writer skips it, so report the
            // skip here rather than claiming a translation that cannot render.
            if annotation.subtype == "FreeText" {
                if let Some(problem) =
                    torcular_write::annotation::preflight_free_text(target, font_data.as_deref())
                {
                    let mut value = serde_json::json!({
                        "page": page.index,
                        "subtype": annotation.subtype,
                        "id": id,
                        "source": contents,
                        "target": target,
                        "reason": problem.reason,
                    });
                    if !problem.missing_glyphs.is_empty() {
                        value["missing_glyphs"] =
                            serde_json::json!(problem.missing_glyphs.iter().collect::<String>());
                    }
                    annotations_skipped.push(value);
                    continue;
                }
            }
            annotation_edits.push(torcular_write::annotation::AnnotationTextEdit {
                page: page.index,
                annotation: annotation.object,
                text: target.to_string(),
            });
            annotations_translated.push(serde_json::json!({
                "page": page.index,
                "subtype": annotation.subtype,
                "id": id,
                "source": contents,
                "target": target,
                "appearance": if annotation.subtype == "FreeText" {
                    "regenerated"
                } else {
                    "contents-only"
                },
            }));
        }
    }

    // A page whose only text is RTL/vertical is still a successful run: the
    // source is kept and reported under unsupported_layout, so an empty
    // overlay is not an error in that case.  An annotation-only document is
    // also a successful run.
    if !args.iter().any(|arg| arg == "--dry-run")
        && annotation_edits.is_empty()
        && widget_value_edits.is_empty()
        && annotations_skipped.is_empty()
        && xfa_dataset_edits.is_empty()
        && ((in_place && replacements.is_empty()) || (!in_place && overlay.is_empty()))
        && unsupported_layout.is_empty()
    {
        eprintln!("torcular translate: no non-empty translations found in the map");
        return ExitCode::from(1);
    }

    // The surgical stats come from the writer on a real run and from an
    // in-memory preview on --dry-run, so the report is identical either way.
    let dry_strip = if surgical && args.iter().any(|arg| arg == "--dry-run") {
        let mut preview = document.clone();
        strip_stats_json(&mut preview, &overlay, &selection, &search)
    } else {
        Vec::new()
    };

    if args.iter().any(|arg| arg == "--dry-run") {
        let mut value = if surgical {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "surgical": { "pages": dry_strip, "selection": selection_json(&selection) },
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
            })
        } else {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
            })
        };
        if reflow && !reflow_skipped.is_empty() {
            value["reflow_skipped"] = serde_json::json!(reflow_skipped);
        }
        add_map_report(&mut value, &map, &used_segments);
        if let Some(report) = &xfa_datasets_report {
            value["xfa_datasets"] = report.clone();
        }
        if let Some(report) = annotations_report(
            &annotations_translated,
            &annotations_skipped,
            &annotations_unmatched,
            &widgets_translated,
            &widgets_skipped,
            &widgets_unmatched,
        ) {
            value["annotations"] = report;
        }
        if reflow && !unsupported_layout.is_empty() {
            value["unsupported_layout"] = serde_json::json!(unsupported_layout);
        }
        if let Some(config) = &qa_config {
            value["qa"] = serde_json::json!({
                "dpi": config.dpi,
                "tolerance": config.tolerance,
                "iou_threshold": config.iou_threshold,
                "mask_pad_pt": config.mask_pad_pt,
                "strict": config.strict,
                "passed": false,
                "skipped": [],
                "reason": "dry-run: no output file to render",
            });
        }
        let report = match serde_json::to_string_pretty(&value) {
            Ok(report) => report,
            Err(err) => {
                eprintln!("torcular translate: report: {err}");
                return ExitCode::from(1);
            }
        };
        if let Some(path) = flag_value(args, "--report") {
            if let Err(err) = std::fs::write(path, &report) {
                eprintln!("torcular translate: {path}: {err}");
                return ExitCode::from(1);
            }
        }
        println!("{report}");
        if qa_config.as_ref().is_some_and(|config| config.strict) {
            eprintln!("torcular translate: --qa-strict cannot verify --dry-run (no output file)");
            return ExitCode::from(2);
        }
        return ExitCode::SUCCESS;
    }

    let mode = if incremental {
        torcular_write::WriteMode::Incremental
    } else {
        torcular_write::WriteMode::Full
    };
    // Datasets live in the XFA packet streams, which the overlay writer never
    // touches; rewrite them first and feed the result to the overlay pass.
    let rewritten;
    let write_file = if xfa_dataset_edits.is_empty() {
        &file
    } else {
        let bytes = match torcular_write::xfa_datasets::write_with_dataset_edits(
            &file,
            &xfa_dataset_edits,
            mode,
        ) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("torcular translate: XFA datasets: {err}");
                return ExitCode::from(1);
            }
        };
        rewritten = torcular_syntax::PdfFile::from_bytes(bytes);
        &rewritten
    };
    // Choice and check/radio widgets are rewritten in their own pass: the
    // /Ch appearance regeneration needs the raw widget dictionary, and a
    // button only changes /V and /AS.  Empty edits take the exact same path,
    // so documents without them stay byte-identical.
    let rewritten_widgets;
    let write_file = if widget_value_edits.is_empty() {
        write_file
    } else {
        let bytes = match torcular_write::annotation::write_with_widget_values(
            write_file,
            &widget_value_edits,
            &search,
            mode,
        ) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("torcular translate: widget values: {err}");
                return ExitCode::from(1);
            }
        };
        rewritten_widgets = torcular_syntax::PdfFile::from_bytes(bytes);
        &rewritten_widgets
    };
    let mut strip_report: Vec<serde_json::Value> = Vec::new();
    let result = if in_place {
        torcular_write::PdfWriter::replace_text_in_place_with_options_and_annotations(
            write_file,
            &replacements,
            &search,
            font_data.as_deref(),
            mode,
            &annotation_edits,
        )
    } else if surgical {
        torcular_write::PdfWriter::append_text_overlay_surgical_selected_and_annotations(
            write_file,
            &overlay,
            Some(&selection),
            &search,
            font_data.as_deref(),
            mode,
            &annotation_edits,
        )
        .map(|out| {
            strip_report = out
                .pages
                .iter()
                .map(|entry| strip_stats_value(entry.page, &entry.stats))
                .collect();
            out.bytes
        })
    } else {
        torcular_write::PdfWriter::append_text_overlay_with_options_and_annotations(
            write_file,
            &overlay,
            font_data.as_deref(),
            mode,
            &annotation_edits,
        )
    };
    let written = match result {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular translate: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular translate: {output}: {err}");
        return ExitCode::from(1);
    }
    let qa_outcome = match &qa_config {
        Some(config) => match run_qa(
            &document,
            &info,
            &written,
            &qa_placements,
            &qa_mask,
            config,
            &search,
            xfa_datasets,
        ) {
            Ok(outcome) => Some(outcome),
            Err(err) => {
                eprintln!("torcular translate: qa: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    if surgical {
        let sum = |field: &str| -> u64 {
            strip_report
                .iter()
                .map(|entry| entry[field].as_u64().unwrap_or(0))
                .sum()
        };
        eprintln!(
            "torcular translate: surgical strip: {} page(s), {} text object(s) / {} byte(s) removed, {} inline object(s) kept, {} clip-text object(s) kept, {} form(s) rewritten, {} unscanned stream(s)",
            strip_report.len(),
            sum("removed_text_objects"),
            sum("removed_bytes"),
            sum("kept_inline_text_objects"),
            sum("kept_clip_text_objects"),
            sum("cloned_forms"),
            sum("unscanned_streams"),
        );
    }
    if args.iter().any(|arg| arg == "--verify") {
        match verify_output(output, &placements) {
            Ok(()) => eprintln!("verified {output}: every translation is extractable"),
            Err(message) => {
                eprintln!("torcular translate: verify: {message}");
                return ExitCode::from(1);
            }
        }
    }
    let shrunken = placements
        .iter()
        .filter(|item| item["scale"].as_f64().unwrap_or(1.0) < 0.999)
        .count();
    let collisions: u64 = placements
        .iter()
        .map(|item| item["collisions"].as_u64().unwrap_or(0))
        .sum();
    let dataset_note = if xfa_dataset_edits.is_empty() {
        String::new()
    } else {
        format!(", {} XFA dataset field(s)", xfa_dataset_edits.len())
    };
    if in_place {
        println!(
            "wrote {output} ({} bytes, {} replaced text operators, in-place{}{dataset_note})",
            written.len(),
            replacements.len(),
            if incremental { ", incremental" } else { "" },
        );
    } else {
        println!(
            "wrote {output} ({} bytes, {} translated lines, {} shrunken, {} collisions{}{dataset_note})",
            written.len(),
            overlay.len(),
            shrunken,
            collisions,
            if incremental { ", incremental" } else { "" },
        );
    }
    if let Some(path) = flag_value(args, "--report") {
        let tagged_lines = overlay.iter().filter(|item| item.mcid.is_some()).count();
        let mut value = if surgical {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "surgical": { "pages": strip_report, "selection": selection_json(&selection) },
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
                "tagged_lines": tagged_lines,
                "untagged_fallback_lines": untagged_fallback_lines,
            })
        } else {
            serde_json::json!({
                "file": input,
                "placed": placements,
                "regions": { "pages": region_pages },
                "shaped_measure": shaped_measure,
                "tagged_lines": tagged_lines,
                "untagged_fallback_lines": untagged_fallback_lines,
            })
        };
        if reflow && !reflow_skipped.is_empty() {
            value["reflow_skipped"] = serde_json::json!(reflow_skipped);
        }
        add_map_report(&mut value, &map, &used_segments);
        if let Some(report) = &xfa_datasets_report {
            value["xfa_datasets"] = report.clone();
        }
        if let Some(report) = annotations_report(
            &annotations_translated,
            &annotations_skipped,
            &annotations_unmatched,
            &widgets_translated,
            &widgets_skipped,
            &widgets_unmatched,
        ) {
            value["annotations"] = report;
        }
        if reflow && !unsupported_layout.is_empty() {
            value["unsupported_layout"] = serde_json::json!(unsupported_layout);
        }
        if let Some(outcome) = &qa_outcome {
            value["qa"] = outcome.report.clone();
        }
        let report = match serde_json::to_string_pretty(&value) {
            Ok(report) => report,
            Err(err) => {
                eprintln!("torcular translate: report: {err}");
                return ExitCode::from(1);
            }
        };
        if let Err(err) = std::fs::write(path, report) {
            eprintln!("torcular translate: {path}: {err}");
            return ExitCode::from(1);
        }
    }
    if let Some(outcome) = &qa_outcome {
        eprintln!("{}", qa::summary_line(&outcome.pages, &outcome.verdict));
        if qa_config.as_ref().is_some_and(|config| config.strict) && !outcome.verdict.passed {
            for failure in &outcome.verdict.failures {
                eprintln!("torcular translate: qa: {failure}");
            }
            return ExitCode::from(qa::exit_code(outcome.verdict.passed, true));
        }
    }
    ExitCode::SUCCESS
}

fn strip_stats_value(
    page: u32,
    stats: &torcular_write::translate::ClonePageStats,
) -> serde_json::Value {
    serde_json::json!({
        "page": page,
        "removed_text_objects": stats.removed_text_objects,
        "removed_bytes": stats.removed_bytes,
        "kept_inline_text_objects": stats.kept_inline_text_objects,
        "cloned_forms": stats.cloned_forms,
        "kept_clip_text_objects": stats.kept_clip_text_objects,
        "shared_streams": stats.shared_streams,
        "unscanned_streams": stats.unscanned_streams,
        "selected_show_ops": stats.selected_show_ops,
        "kept_show_ops": stats.kept_show_ops,
        "unresolved_show_ops": stats.unresolved_show_ops,
        "kept_forms": stats.kept_forms,
        "shared_forms": stats.shared_forms,
    })
}

/// Strip stats for --dry-run: strips a copy of the document in memory so the
/// report matches what a real surgical run would do.
fn strip_stats_json(
    document: &mut torcular_syntax::Document,
    overlay: &[torcular_write::OverlayText],
    selection: &std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>>,
    search: &torcular_content::substitute::FontSearch,
) -> Vec<serde_json::Value> {
    let pages = document.get_pages();
    let numbers: std::collections::BTreeSet<u32> = overlay.iter().map(|item| item.page).collect();
    let mut out = Vec::new();
    for page in numbers {
        let Some(page_id) = pages.get(&page).copied() else {
            continue;
        };
        let stripped = match selection.get(&page) {
            Some(boxes) => torcular_write::translate::strip_text_spans_in_place(
                document, page_id, boxes, search,
            ),
            None => torcular_write::translate::strip_text_in_place(document, page_id),
        };
        if let Ok(stats) = stripped {
            out.push(strip_stats_value(page, &stats));
        }
    }
    out
}

/// MCID a translated line can safely inherit.
///
/// Re-mark only when one MCID covers all of the source text *and* every
/// source line carrying that MCID is being translated.  Re-marking part of an
/// MCID would leave the parent tree pointing at text still painted from the
/// source; reusing one MCID for two overlay lines would duplicate it
/// (ISO 32000-1 §14.8.4.4).  `eligible_source` holds references into
/// `layout.blocks`, so pointer identity tests membership exactly.
fn eligible_mcid(
    layout: &torcular_layout::LayoutPage,
    eligible_source: &[&torcular_layout::Line],
) -> Option<u32> {
    let mut candidate: Option<u32> = None;
    for line in eligible_source {
        let mcid = layout.line_mcid(line)?;
        match candidate {
            None => candidate = Some(mcid),
            Some(existing) if existing == mcid => {}
            _ => return None,
        }
    }
    let candidate = candidate?;
    let all_covered = layout
        .blocks
        .iter()
        .flat_map(|block| block.lines.iter())
        .filter(|line| layout.line_mcid(line) == Some(candidate))
        .all(|line| {
            eligible_source
                .iter()
                .any(|source| std::ptr::eq(*source, line))
        });
    all_covered.then_some(candidate)
}

fn line_text(layout: &torcular_layout::LayoutPage, line: &torcular_layout::Line) -> String {
    // Equivalent to concatenating run texts, splitting on Unicode
    // whitespace and joining with single spaces, but in one pass and one
    // allocation.  Compact runs resolve their glyph range lazily.
    let runs = layout.line_runs(line);
    let capacity: usize = runs
        .iter()
        .map(|run| {
            if run.compact {
                run.glyph_count()
            } else {
                run.text.len()
            }
        })
        .sum();
    let mut text = String::with_capacity(capacity.min(line.text.len().max(capacity)));
    let mut pending_space = false;
    for run in runs {
        layout.for_each_run_text(run, |piece| {
            for ch in piece.chars() {
                if ch.is_whitespace() {
                    pending_space = !text.is_empty();
                } else {
                    if pending_space {
                        text.push(' ');
                        pending_space = false;
                    }
                    text.push(ch);
                }
            }
        });
    }
    text
}

/// Stream pretty JSON straight to stdout instead of materialising the whole
/// document string and printing it.
fn print_json_pretty<T: serde::Serialize>(value: &T) -> serde_json::Result<()> {
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    serde_json::to_writer_pretty(&mut out, value)?;
    let _ = writeln!(out);
    let _ = out.flush();
    Ok(())
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF
    )
}

/// Punctuation that may not start a line (CJK 禁则 / 行頭禁則): closing
/// brackets, sentence marks and the small kana iteration/prolonged marks.
const CJK_CLOSING: &[char] = &[
    '，', '。', '、', '；', '：', '！', '？', '）', '》', '】', '」', '』', '〕', '〉', '〗', '〙',
    '〛', '”', '’', '…', '‥', '·', '・', '～', 'ー', '々', '»',
];
/// Punctuation that may not end a line (行末禁則): opening brackets.
const CJK_OPENING: &[char] = &[
    '（', '《', '【', '「', '『', '〔', '〈', '〖', '〘', '〚', '«', '“', '‘',
];
/// Suffixes that may not be separated from a preceding number: 100%, 20C.
const NUMBER_SUFFIX: &[char] = &['%', '％', '‰', '℃', '°'];

fn is_cjk_closing(ch: char) -> bool {
    CJK_CLOSING.contains(&ch)
}

fn is_cjk_opening(ch: char) -> bool {
    CJK_OPENING.contains(&ch)
}

fn is_cjk_punctuation(ch: char) -> bool {
    is_cjk_closing(ch) || is_cjk_opening(ch)
}

/// Why a line cannot be reflowed horizontally: vertical writing, an RTL run
/// or a non-horizontal angle.  All three leave the source untouched.
fn unsupported_layout_reason(vertical: bool, rtl: bool, orientation: i32) -> Option<&'static str> {
    if vertical {
        Some("vertical")
    } else if rtl {
        Some("rtl")
    } else if orientation != 0 {
        Some("rotated")
    } else {
        None
    }
}

/// Flags lines that form a vertical CJK run: three or more consecutive
/// single-glyph CJK lines set at the same x and stepping down the page.  Some
/// PDFs set vertical writing without a vertical font mode, so the layout sees
/// ordinary 0-degree lines; the geometry still makes the column obvious.
fn vertical_cjk_lines(
    layout: &torcular_layout::LayoutPage,
    block: &torcular_layout::Block,
) -> Vec<bool> {
    let mut flags = vec![false; block.lines.len()];
    let mut run_start = 0usize;
    let mut run_len = 0usize;
    let mut prev_x: Option<f64> = None;
    for (index, line) in block.lines.iter().enumerate() {
        let text = line_text(layout, line);
        let text = text.trim();
        let mut chars = text.chars();
        let single = matches!((chars.next(), chars.next()), (Some(ch), None) if is_cjk(ch));
        let x = line.bbox.left as f64 / 1_000_000.0;
        if single && prev_x.map_or(true, |prev| (prev - x).abs() <= 2.0) {
            if run_len == 0 {
                run_start = index;
            }
            run_len += 1;
            prev_x = Some(x);
        } else if single {
            run_start = index;
            run_len = 1;
            prev_x = Some(x);
        } else {
            if run_len >= 3 {
                for flag in &mut flags[run_start..run_start + run_len] {
                    *flag = true;
                }
            }
            run_len = 0;
            prev_x = None;
        }
    }
    if run_len >= 3 {
        for flag in &mut flags[run_start..run_start + run_len] {
            *flag = true;
        }
    }
    flags
}

fn is_number_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == ',')
        && value.chars().any(|ch| ch.is_ascii_digit())
}

fn is_unit_token(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "%" | "‰"
            | "℃"
            | "°"
            | "kg"
            | "mg"
            | "g"
            | "km"
            | "cm"
            | "mm"
            | "m"
            | "ml"
            | "l"
            | "ms"
            | "s"
            | "h"
            | "pt"
            | "px"
            | "em"
            | "db"
            | "kb"
            | "mb"
            | "gb"
    )
}

/// How the reflow layout measures translated text.
///
/// [`Measure::OFF`] sums per-character advances, which is what the writer
/// paints: Type0/Identity-H show operators carry no kerning or TJ adjustments.
/// [`Measure::ON`] shapes the run with rustybuzz first, previewing the widths a
/// shaped output would need (T-TYPE-1b2); a kerned run then measures narrower
/// than it paints, so it is opt-in per run rather than the default.
#[derive(Clone, Copy, Default)]
struct Measure {
    shaped: bool,
}

impl Measure {
    const OFF: Measure = Measure { shaped: false };
    const ON: Measure = Measure { shaped: true };

    /// Measures one run, preferring shaped advances only when asked.
    fn width(self, font_data: &[u8], text: &str, size: f64) -> Option<f64> {
        if self.shaped {
            torcular_write::shaping::measure_text_width_shaped(font_data, text, size)
        } else {
            torcular_write::measure_text_width(font_data, text, size)
        }
    }

    /// [`Measure::width`] with the standard Helvetica metrics as the last resort.
    fn width_or_standard(self, font_data: Option<&[u8]>, text: &str, size: f64) -> f64 {
        font_data
            .and_then(|data| self.width(data, text, size))
            .unwrap_or_else(|| torcular_write::measure_standard_text_width(text, size))
    }
}

fn wrap_text(
    measure: Measure,
    font_data: Option<&[u8]>,
    text: &str,
    size: f32,
    max_width: f64,
) -> Vec<String> {
    // Tokenise into atomic words, single CJK glyphs and single punctuation
    // marks.  A number followed by a unit is merged so a line break never
    // separates 100 from % or km.
    let mut tokens: Vec<String> = Vec::new();
    let mut word = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
        } else if is_cjk(ch) || is_cjk_punctuation(ch) {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            tokens.push(ch.to_string());
        } else if NUMBER_SUFFIX.contains(&ch)
            && word
                .chars()
                .last()
                .is_some_and(|last| last.is_ascii_digit())
        {
            word.push(ch);
        } else {
            word.push(ch);
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    let mut merged: Vec<(String, bool)> = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while index < tokens.len() {
        if index + 1 < tokens.len()
            && is_number_token(&tokens[index])
            && is_unit_token(&tokens[index + 1])
        {
            let mut joined = std::mem::take(&mut tokens[index]);
            joined.push_str(&tokens[index + 1]);
            merged.push((joined, true));
            index += 2;
        } else {
            merged.push((std::mem::take(&mut tokens[index]), false));
            index += 1;
        }
    }

    let width_of = |value: &str| measure.width_or_standard(font_data, value, f64::from(size));

    let mut lines = Vec::new();
    let mut current = String::new();
    for (token, atomic) in merged {
        // A word wider than the column (a long Latin run in a narrow box) is
        // broken per character instead of overflowing.  A number+unit token
        // stays whole and lets the box grow or the size shrink instead.
        let pieces: Vec<String> = if !atomic
            && max_width > 0.0
            && token.chars().count() > 1
            && width_of(&token) > max_width
        {
            token.chars().map(|ch| ch.to_string()).collect()
        } else {
            vec![token]
        };
        let split = pieces.len() > 1;
        for (piece_index, piece) in pieces.into_iter().enumerate() {
            let first_punct = piece.chars().next().is_some_and(is_cjk_punctuation);
            let last_punct = current.chars().last().is_some_and(is_cjk_punctuation);
            let separator = if current.is_empty()
                || piece.chars().next().is_some_and(is_cjk)
                || current.chars().last().is_some_and(is_cjk)
                || first_punct
                || last_punct
                || (split && piece_index > 0)
            {
                ""
            } else {
                " "
            };
            let candidate = format!("{current}{separator}{piece}");
            if current.is_empty() || width_of(&candidate) <= max_width + 1e-6 {
                current = candidate;
                continue;
            }
            // 禁则: a closing mark may not start a line.  Push the previous
            // glyph down with it when that glyph is CJK; otherwise hang the
            // mark rather than orphan it.
            if piece.chars().next().is_some_and(is_cjk_closing) {
                let last = current.chars().last();
                let mut head = current.clone();
                if last.is_some() {
                    head.pop();
                }
                if !head.is_empty()
                    && last.is_some_and(|last| is_cjk(last) || is_cjk_punctuation(last))
                {
                    lines.push(head);
                    current = format!("{}{piece}", last.unwrap());
                    continue;
                }
                current.push_str(&separator);
                current.push_str(&piece);
                continue;
            }
            // 禁则: an opening bracket may not end a line.  Move it to the
            // next line and start the new line with it.
            if current.chars().last().is_some_and(is_cjk_opening) {
                let mut head = current.clone();
                let mut moved = String::new();
                while let Some(last) = head.chars().last() {
                    if is_cjk_opening(last) {
                        moved.insert(0, last);
                        head.pop();
                    } else {
                        break;
                    }
                }
                if !head.is_empty() {
                    lines.push(head);
                    current = format!("{moved}{piece}");
                    continue;
                }
            }
            lines.push(std::mem::take(&mut current));
            current = piece;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The box the reflow overlay actually paints: the union of the wrapped
/// lines (max width, first baseline + ascent down to the last baseline -
/// descent).  QA compares this with the source block box.
fn reflow_draw_box(
    measure: Measure,
    font_data: Option<&[u8]>,
    lines: &[String],
    size: f32,
    line_height: f64,
    origin_x: f64,
    start_y: f64,
) -> Option<torcular_layout::Rect> {
    let width_of = |value: &str| measure.width_or_standard(font_data, value, f64::from(size));
    let mut width: f64 = 0.0;
    let mut last_index = None;
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        last_index = Some(index);
        width = width.max(width_of(line));
    }
    let last_index = last_index?;
    let top = start_y + f64::from(size) * 0.95;
    let bottom = start_y - last_index as f64 * line_height - f64::from(size) * 0.25;
    Some(torcular_layout::Rect::new(
        (origin_x * 1_000_000.0).round() as i64,
        (bottom * 1_000_000.0).round() as i64,
        ((origin_x + width) * 1_000_000.0).round() as i64,
        (top * 1_000_000.0).round() as i64,
    ))
}

/// The anchor a source line contributes to the reflow layout: its own
/// origin and baseline when it is horizontal.  Rotated glyphs store the
/// projection of the origin on the writing axis in `baseline`, which is an x
/// for vertical text and meaningless as a y, so those anchor on the line box
/// centre instead of producing a bogus baseline.
fn reflow_anchor(
    horizontal: bool,
    origin_x: f64,
    baseline: f64,
    bbox: [f64; 4],
    size: f64,
) -> (f64, f64) {
    if horizontal {
        (origin_x, baseline)
    } else {
        (bbox[0], bbox[1] + (bbox[3] - bbox[1]) * 0.5 - size * 0.35)
    }
}

/// The smallest size a reflow block is allowed to shrink to before it is
/// reported as skipped.
const REFLOW_MIN_SIZE: f32 = 5.0;

/// One source line's reflow anchor.
pub(crate) struct ReflowLineInput {
    /// Left edge for horizontal text; the line box left otherwise.
    x: f64,
    /// The y baseline of a horizontal line, or the box centre for rotated
    /// text (whose `baseline` field is an axis projection, not a y).
    baseline: f64,
    /// Tight source line box in points: left, bottom, right, top.
    bbox: [f64; 4],
    size: f64,
}

impl ReflowLineInput {
    /// The area this line may occupy: its tight box, inflated to the em band
    /// when the box is degenerate.  Mirrors `selection_box`, so the QA mask
    /// and the placement agree on what is allowed.
    fn allowed(&self) -> [f64; 4] {
        let mut b = self.bbox;
        if b[3] - b[1] < 1.0 && self.size > 0.0 {
            b[1] = b[1].min(self.baseline - self.size * 0.25);
            b[3] = b[3].max(self.baseline + self.size * 0.95);
        }
        b
    }
}

/// One drawn line: the baseline it sits on and where it starts.
pub(crate) struct ReflowLine {
    x: f64,
    baseline: f64,
    text: String,
}

/// The complete placement for one reflow block.
pub(crate) struct ReflowPlan {
    size: f32,
    lines: Vec<ReflowLine>,
    /// Union of the drawn line em boxes: left, bottom, right, top.
    draw: Option<[f64; 4]>,
    /// Set when the block cannot be placed without leaving its box.
    skipped: Option<String>,
    /// How far the em box was grown before any shrink was attempted.
    growth: ReflowGrowth,
    /// The grown box the placement may use: left, bottom, right, top.
    bounds: [f64; 4],
}

/// Per-direction growth of a reflow block em box, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ReflowGrowth {
    pub left: f64,
    pub right: f64,
    pub down: f64,
    pub up: f64,
}

impl ReflowGrowth {
    fn is_zero(&self) -> bool {
        self.left <= 1e-9 && self.right <= 1e-9 && self.down <= 1e-9 && self.up <= 1e-9
    }
}

/// A box may grow by at most 20 percent per side before the size is shrunk.
const REFLOW_GROWTH_CAP: f64 = 1.2;

#[derive(Clone, Copy, PartialEq)]
enum GrowDir {
    Right,
    Down,
    Left,
}

fn rects_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] - 1e-6 && b[0] < a[2] - 1e-6 && a[1] < b[3] - 1e-6 && b[1] < a[3] - 1e-6
}

/// Grows the box one step in the given direction, never past the limit, the
/// growth cap or a preserved box.  Returns false when nothing could grow.
fn grow_once(
    bounds: &mut [f64; 4],
    dir: GrowDir,
    limit: [f64; 4],
    max_width: f64,
    max_height: f64,
    obstacles: &[[f64; 4]],
    step: f64,
) -> bool {
    let mut next = *bounds;
    match dir {
        GrowDir::Right => next[2] = (next[2] + step).min(limit[2]),
        GrowDir::Down => next[1] = (next[1] - step).max(limit[1]),
        GrowDir::Left => next[0] = (next[0] - step).max(limit[0]),
    }
    if next[2] - next[0] > max_width {
        match dir {
            GrowDir::Right => next[2] = next[0] + max_width,
            GrowDir::Left => next[0] = next[2] - max_width,
            GrowDir::Down => {}
        }
    }
    if next[3] - next[1] > max_height {
        next[1] = next[3] - max_height;
    }
    if next == *bounds {
        return false;
    }
    if obstacles
        .iter()
        .any(|obstacle| rects_overlap(next, *obstacle))
    {
        return false;
    }
    *bounds = next;
    true
}

/// Lays the translated text out on the source line geometry.
///
/// Every wrapped line is anchored on its own source line (origin and
/// baseline) instead of stepping down from the first baseline; a block on a
/// sparse sheet or a curve has lines all over the page and a single ladder
/// runs off it.  Lines past the last source line continue at the same line
/// pitch.  Each drawn em box is clamped into the block box (and the page), so
/// a placement can never land at negative y or outside its selection.
fn plan_reflow(
    measure: Measure,
    font_data: Option<&[u8]>,
    target: &str,
    size_hint: f32,
    block: [f64; 4],
    page: [f64; 4],
    growth_limit: [f64; 4],
    obstacles: &[[f64; 4]],
    sources: &[ReflowLineInput],
) -> ReflowPlan {
    let width_of =
        |value: &str, size: f32| measure.width_or_standard(font_data, value, f64::from(size));
    // What a line may cover: the block box plus any degenerate source line
    // box it does not already contain, clipped to the page.
    let mut bounds = block;
    for source in sources {
        let allowed = source.allowed();
        bounds[0] = bounds[0].min(allowed[0]);
        bounds[1] = bounds[1].min(allowed[1]);
        bounds[2] = bounds[2].max(allowed[2]);
        bounds[3] = bounds[3].max(allowed[3]);
    }
    bounds[0] = bounds[0].max(page[0]);
    bounds[1] = bounds[1].max(page[1]);
    bounds[2] = bounds[2].min(page[2]);
    bounds[3] = bounds[3].min(page[3]);
    let available = |b: [f64; 4]| ((b[2] - b[0]).max(0.0), (b[3] - b[1]).max(0.0));
    let fit = |b: [f64; 4], size: f32| -> Option<Vec<String>> {
        let (width, height) = available(b);
        let wrapped = wrap_text(measure, font_data, target, size, width);
        if wrapped.is_empty() {
            return None;
        }
        let widest = wrapped
            .iter()
            .map(|line| width_of(line, size))
            .fold(0.0_f64, f64::max);
        let tall = wrapped.len() as f64 * f64::from(size) * 1.2;
        (widest <= width + 1e-6 && tall <= height + 1e-6).then_some(wrapped)
    };

    let mut size = size_hint.max(REFLOW_MIN_SIZE);
    // Grow the em box before shrinking: right, then down, then left, each
    // capped at 1.2x and bounded by the region/page and preserved boxes.
    let original = bounds;
    let base_width = (original[2] - original[0]).max(0.0);
    let base_height = (original[3] - original[1]).max(0.0);
    let max_width = if base_width > 1e-6 {
        base_width * REFLOW_GROWTH_CAP
    } else {
        (growth_limit[2] - growth_limit[0]).max(0.0)
    };
    let max_height = if base_height > 1e-6 {
        base_height * REFLOW_GROWTH_CAP
    } else {
        (growth_limit[3] - growth_limit[1]).max(0.0)
    };
    let mut lines = fit(bounds, size);
    if lines.is_none() {
        let step = (f64::from(size) * 0.5).max(1.0);
        for dir in [GrowDir::Right, GrowDir::Down, GrowDir::Left] {
            loop {
                let before = bounds;
                let grew = grow_once(
                    &mut bounds,
                    dir,
                    growth_limit,
                    max_width,
                    max_height,
                    obstacles,
                    step,
                );
                if !grew || fit(bounds, size).is_some() {
                    break;
                }
                if bounds == before {
                    break;
                }
            }
            if fit(bounds, size).is_some() {
                break;
            }
        }
        lines = fit(bounds, size);
    }
    let growth = ReflowGrowth {
        left: (original[0] - bounds[0]).max(0.0),
        right: (bounds[2] - original[2]).max(0.0),
        down: (original[1] - bounds[1]).max(0.0),
        up: (bounds[3] - original[3]).max(0.0),
    };

    let lines = match lines {
        Some(lines) => lines,
        None => {
            // Shrink until the widest line and the stack both fit the grown box.
            loop {
                let (available_width, available_height) = available(bounds);
                let wrapped = wrap_text(measure, font_data, target, size, available_width);
                if wrapped.is_empty() {
                    return ReflowPlan {
                        size,
                        lines: Vec::new(),
                        draw: None,
                        skipped: Some("no text to place".to_string()),
                        growth,
                        bounds,
                    };
                }
                let widest = wrapped
                    .iter()
                    .map(|line| width_of(line, size))
                    .fold(0.0_f64, f64::max);
                let tall = wrapped.len() as f64 * f64::from(size) * 1.2;
                if widest <= available_width + 1e-6 && tall <= available_height + 1e-6 {
                    break wrapped;
                }
                if size <= REFLOW_MIN_SIZE {
                    return ReflowPlan {
                        size,
                        lines: Vec::new(),
                        draw: None,
                        skipped: Some(format!(
                            "does not fit {:.1}x{:.1}pt at {:.1}pt",
                            available_width, available_height, REFLOW_MIN_SIZE
                        )),
                        growth,
                        bounds,
                    };
                }
                size = (size * 0.9).max(REFLOW_MIN_SIZE);
            }
        }
    };

    let em_up = f64::from(size) * 0.95;
    let em_down = f64::from(size) * 0.25;
    let line_height = f64::from(size) * 1.2;
    // Lines past the last source line continue below it at the same pitch.
    let last = sources.last();
    let flow_x = last.map_or(bounds[0], |line| line.x);
    let flow_y = last.map_or(bounds[3] - em_up, |line| line.baseline);
    let min_y = bounds[1] + em_down;
    let max_y = (bounds[3] - em_up).max(min_y);

    let mut placed = Vec::with_capacity(lines.len());
    let mut draw: Option<[f64; 4]> = None;
    for (index, text) in lines.iter().enumerate() {
        if text.is_empty() {
            continue;
        }
        let (mut x, mut y) = match sources.get(index) {
            Some(source) => (source.x, source.baseline),
            None => {
                let extra = index.saturating_sub(sources.len());
                (flow_x, flow_y - (extra + 1) as f64 * line_height)
            }
        };
        let width = width_of(text, size);
        let max_x = (bounds[2] - width).max(bounds[0]);
        x = x.clamp(bounds[0], max_x);
        y = y.clamp(min_y, max_y);
        let em = [x, y - em_down, x + width, y + em_up];
        draw = Some(match draw {
            Some(current) => [
                current[0].min(em[0]),
                current[1].min(em[1]),
                current[2].max(em[2]),
                current[3].max(em[3]),
            ],
            None => em,
        });
        placed.push(ReflowLine {
            x,
            baseline: y,
            text: text.clone(),
        });
    }
    ReflowPlan {
        size,
        lines: placed,
        draw,
        skipped: None,
        growth,
        bounds,
    }
}

/// The box the pre-fix first-baseline ladder would have painted, kept for the
/// report so the old and new placement can be compared.
fn legacy_reflow_box(
    measure: Measure,
    font_data: Option<&[u8]>,
    target: &str,
    size_hint: f32,
    block: [f64; 4],
    origin_x: f64,
    start_y: f64,
) -> Option<[f64; 4]> {
    let width = (block[2] - block[0]).max(0.0);
    let height = (block[3] - block[1]).max(0.0);
    let mut size = size_hint;
    let mut lines = wrap_text(measure, font_data, target, size, width);
    let mut line_height = f64::from(size) * 1.2;
    while !lines.is_empty() && lines.len() as f64 * line_height > height && size > REFLOW_MIN_SIZE {
        size *= 0.9;
        line_height = f64::from(size) * 1.2;
        lines = wrap_text(measure, font_data, target, size, width);
    }
    reflow_draw_box(
        measure,
        font_data,
        &lines,
        size,
        line_height,
        origin_x,
        start_y,
    )
    .map(|rect| {
        [
            rect.left as f64 / 1_000_000.0,
            rect.bottom as f64 / 1_000_000.0,
            rect.right as f64 / 1_000_000.0,
            rect.top as f64 / 1_000_000.0,
        ]
    })
}

fn overlap_area(a: [f32; 4], b: [f32; 4]) -> f32 {
    let width = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let height = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    width * height
}

fn overlay_pdf(input: &str, output: &str, args: &[String]) -> ExitCode {
    let text = match flag_value(args, "--text") {
        Some(text) => text,
        None => {
            eprintln!("torcular overlay: missing --text");
            return ExitCode::from(2);
        }
    };
    let page = flag_value(args, "--page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let x = flag_value(args, "--x")
        .and_then(|value| value.parse().ok())
        .unwrap_or(72.0);
    let y = flag_value(args, "--y")
        .and_then(|value| value.parse().ok())
        .unwrap_or(720.0);
    let size = flag_value(args, "--size")
        .and_then(|value| value.parse().ok())
        .unwrap_or(12.0);

    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    if let Err(message) = ensure_editable(&file) {
        eprintln!("torcular overlay: {message}");
        return ExitCode::from(1);
    }
    let overlay = [torcular_write::OverlayText {
        page,
        x,
        y,
        size,
        text: text.to_string(),
        cover: None,
        shaped: false,
        mcid: None,
    }];
    let result = if let Some(font_path) = flag_value(args, "--font") {
        match std::fs::read(font_path) {
            Ok(font_data) => torcular_write::PdfWriter::append_text_overlay_with_font(
                &file, &overlay, &font_data,
            ),
            Err(err) => {
                eprintln!("torcular overlay: {font_path}: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        torcular_write::PdfWriter::append_text_overlay(&file, &overlay)
    };
    let written = match result {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular overlay: {output}: {err}");
        return ExitCode::from(1);
    }
    println!(
        "wrote {output} ({} bytes, text overlay on page {page})",
        written.len()
    );
    ExitCode::SUCCESS
}

fn write_pdf(
    input: &str,
    output: &str,
    full: bool,
    xfa_pages: bool,
    keep_xfa: bool,
    args: &[String],
) -> ExitCode {
    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    if let Err(message) = ensure_editable(&file) {
        eprintln!("torcular write: {message}");
        return ExitCode::from(1);
    }
    let mode = if full {
        torcular_write::WriteMode::Full
    } else {
        torcular_write::WriteMode::Incremental
    };
    if xfa_pages {
        let search = font_search(args);
        let wrap_fixed = wrap_fixed_default(args);
        let options = torcular_write::xfa_pages::XfaWriteOptions {
            mode,
            keep_xfa,
            wrap_fixed,
        };
        let (written, report) =
            match torcular_write::xfa_pages::write_xfa_pages(&file, &search, options) {
                Ok(result) => result,
                Err(err) => {
                    eprintln!("torcular write: {input}: {err}");
                    return ExitCode::from(1);
                }
            };
        for warning in &report.warnings {
            eprintln!("warning: {warning}");
        }
        if let Err(err) = std::fs::write(output, &written) {
            eprintln!("torcular write: {output}: {err}");
            return ExitCode::from(1);
        }
        println!(
            "wrote {output} ({} bytes, {} XFA pages{})",
            written.len(),
            report.pages,
            if report.flattened { ", flattened" } else { "" }
        );
        return ExitCode::SUCCESS;
    }
    let options = torcular_write::WriteOptions {
        mode,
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

fn layout_regions_page(
    path: &str,
    page: &torcular_content::PageInfo,
    document: &torcular_syntax::Document,
    args: &[String],
) -> ExitCode {
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_page_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    interpreter.set_paint_glyphs(false);
    let visibility = match annotation_visibility(args) {
        Ok(visibility) => visibility,
        Err(err) => {
            eprintln!("torcular layout regions: {err}");
            return ExitCode::from(2);
        }
    };
    interpreter.set_annotation_visibility(visibility);
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        path,
        true,
        true,
        wrap_fixed_default(args),
    ) {
        eprintln!("torcular layout regions: {path}: {err}");
        return ExitCode::from(1);
    }
    if let Err(err) = interpreter.run_annotations(document, page.object_id, &search) {
        eprintln!("warning: annotation appearances: {err}");
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let (layout, display_list) = interpreter.finish_page();
    let regions = torcular_content::page_regions(&layout, &display_list, page);

    let text_json: Vec<_> = regions
        .text_lines
        .iter()
        .map(|line| {
            serde_json::json!({
                "text": line.text,
                "bbox": [
                    points(line.bbox.left),
                    points(line.bbox.bottom),
                    points(line.bbox.right),
                    points(line.bbox.top),
                ],
                "angle_deg": line.angle_deg,
                "vertical": line.vertical,
                "rtl": line.rtl,
                "overlaps": line
                    .overlaps
                    .iter()
                    .map(|overlap| serde_json::json!({
                        "kind": overlap.kind.as_str(),
                        "ratio": round3(overlap.ratio),
                        "page_ratio": round3(overlap.page_ratio),
                        "background": overlap.background,
                    }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();

    let regions_json: Vec<_> = regions
        .regions
        .iter()
        .map(|region| {
            serde_json::json!({
                "kind": region.kind.as_str(),
                "bbox": [
                    points(region.bbox.left),
                    points(region.bbox.bottom),
                    points(region.bbox.right),
                    points(region.bbox.top),
                ],
                "ops": region.ops,
                "page_ratio": round3(region.page_ratio),
            })
        })
        .collect();

    let media = &page.page_box.media;
    let crop_box = &page.page_box.crop;
    let report = serde_json::json!({
        "schema": "torcular.layout-regions.v1",
        "page": page.index,
        "units": "pt",
        "origin": "bottom-left",
        "page_box": {
            "media": [points(media.left), points(media.bottom), points(media.right), points(media.top)],
            "crop": [points(crop_box.left), points(crop_box.bottom), points(crop_box.right), points(crop_box.top)],
            "rotate": page.page_box.rotate,
            "user_unit": page.page_box.user_unit_micro as f64 / 1_000_000.0,
        },
        "text_lines": text_json,
        "regions": regions_json,
    });
    match print_json_pretty(&report) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("torcular layout regions: JSON: {err}");
            ExitCode::from(1)
        }
    }
}

fn layout_dump(path: &str, page_number: u32, args: &[String], mode: LayoutMode) -> ExitCode {
    if !force_eager(args) {
        if let Some((document, page, _pages)) = lazy_page(path, page_number, password(args)) {
            return layout_dump_page(path, &page, &document, args, mode);
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular layout dump: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let page = match info.pages.iter().find(|page| page.index == page_number) {
        Some(page) => page.clone(),
        None => match xfa_virtual_page(&document, &info, page_number) {
            Some(page) => page,
            None => {
                // A recovered document with no usable page tree has no
                // comparable geometry; emit an empty layout like pdfium's
                // empty text page instead of refusing (pdfium-dump exits 0
                // with no glyphs).
                if info.pages.is_empty() {
                    println!("{{ \"glyphs\": [] }}");
                    return ExitCode::SUCCESS;
                }
                eprintln!(
                    "torcular layout dump: {path}: page {page_number} not found (1..={})",
                    info.pages.len()
                );
                return ExitCode::from(1);
            }
        },
    };
    layout_dump_page(path, &page, &document, args, mode)
}

fn layout_dump_page(
    path: &str,
    page: &torcular_content::PageInfo,
    document: &torcular_syntax::Document,
    args: &[String],
    mode: LayoutMode,
) -> ExitCode {
    if mode == LayoutMode::Regions {
        return layout_regions_page(path, page, document, args);
    }
    let search = font_search(args);
    let mut interpreter = torcular_content::Interpreter::for_text_with_search(
        document,
        page.object_id,
        page.index,
        page.page_box.clone(),
        &search,
    );
    if let Err(err) = run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        &search,
        path,
        true,
        true,
        wrap_fixed_default(args),
    ) {
        eprintln!("torcular layout dump: {path}: {err}");
        return ExitCode::from(1);
    }
    if interpreter.glyph_count() == 0
        && torcular_content::page_is_xfa_fallback(document, page.object_id)
    {
        // A script-only/broken dynamic XFA template lays out no glyphs; keep
        // the placeholder page's text for layout-dump consumers (T2).
        drop(interpreter);
        let mut fallback = torcular_content::Interpreter::for_text_with_search(
            document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &search,
        );
        if let Err(err) = fallback.run_page(document, page.object_id) {
            eprintln!("torcular layout dump: {path}: {err}");
            return ExitCode::from(1);
        }
        interpreter = fallback;
    }
    for diagnostic in interpreter.diagnostics() {
        eprintln!("warning: {diagnostic}");
    }
    let layout = interpreter.finish();
    let result = match mode {
        LayoutMode::Items => {
            let media = &page.page_box.media;
            let crop = &page.page_box.crop;
            let report = serde_json::json!({
                "schema": "torcular.layout-items.v4",
                "page": page.index,
                "units": "pt",
                "origin": "bottom-left",
                "page_box": {
                    "media": [points(media.left), points(media.bottom), points(media.right), points(media.top)],
                    "crop": [points(crop.left), points(crop.bottom), points(crop.right), points(crop.top)],
                    "rotate": page.page_box.rotate,
                    "user_unit": page.page_box.user_unit_micro as f64 / 1_000_000.0,
                },
                "items": layout.text_items(),
                "lines": layout.text_item_lines(),
            });
            print_json_pretty(&report)
        }
        LayoutMode::Regions => unreachable!("regions are handled before the text interpreter"),
        LayoutMode::Dump => {
            if args.iter().any(|arg| arg == "--items") {
                print_json_pretty(&layout.text_item_lines())
            } else {
                print_json_pretty(&layout)
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("torcular layout dump: JSON: {err}");
            ExitCode::from(1)
        }
    }
}

#[derive(Default)]
struct TextPageParts {
    records: Vec<serde_json::Value>,
    chunk: Option<serde_json::Value>,
    map_keys: Vec<String>,
}

fn text_page_parts(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    order: TextOrder,
    search: &torcular_content::FontSearch,
    font_cache: &mut torcular_content::FontCache,
    args: &[String],
    blocks: bool,
) -> Result<TextPageParts, String> {
    let page_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
    let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
        document,
        page.object_id,
        page_layout,
        search,
        font_cache,
    );
    interpreter.set_duplicate_flags(false);
    interpreter.set_line_text(false);
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        search,
        "text",
        true,
        true,
        wrap_fixed_default(args),
    )
    .map_err(|error| error.to_string())?;
    if interpreter.glyph_count() == 0
        && torcular_content::page_is_xfa_fallback(document, page.object_id)
    {
        drop(interpreter);
        let fallback_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
        let mut fallback = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            document,
            page.object_id,
            fallback_layout,
            search,
            font_cache,
        );
        fallback.set_duplicate_flags(false);
        fallback.set_line_text(false);
        fallback.set_paint_glyphs(false);
        fallback
            .run_page(document, page.object_id)
            .map_err(|error| error.to_string())?;
        interpreter = fallback;
    }
    let layout = if blocks {
        interpreter.finish()
    } else {
        interpreter.finish_ungrouped()
    };
    let mut parts = TextPageParts::default();
    if blocks {
        // Blocks feed the flat map; the same pass records the per-line
        // geometry the v2 map needs (page, bbox, size, face).
        // Item order carries the face and point size the writer needs to
        // keep the source style; the block loop below still keys the flat map.
        let text_page = layout.build_item_text_page();
        for block in &layout.blocks {
            let sources = block
                .lines
                .iter()
                .map(|line| line_text(&layout, line))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>();
            if !sources.is_empty() {
                parts.map_keys.push(sources.join(" "));
            }
        }
        for line in &text_page.lines {
            let text = line.text.as_str();
            if text.trim().is_empty() {
                continue;
            }
            parts.records.push(serde_json::json!({
                "page": page.index,
                "text": text,
                "bbox": [
                    points(line.bbox.left),
                    points(line.bbox.bottom),
                    points(line.bbox.right),
                    points(line.bbox.top),
                ],
                "fontName": line.font.as_deref(),
                "fontSize": points(line.font_size),
            }));
        }
        return Ok(parts);
    }
    let text_page = match order {
        TextOrder::Pdfium => layout.build_pdfium_text_page(),
        TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
        TextOrder::Item => layout.build_item_text_page(),
        TextOrder::Structure => {
            torcular_content::textpage::structure_text_page(document, page.object_id, &layout)?
        }
    };
    if let Some(chunk) = args.iter().any(|arg| arg == "--chunks").then(|| {
        let chunks = layout
            .build_pdfjs_chunks()
            .into_iter()
            .map(|chunk| {
                serde_json::json!({
                    "str": chunk.text,
                    "dir": match chunk.dir {
                        torcular_layout::TextDirection::Ltr => "ltr",
                        torcular_layout::TextDirection::Rtl => "rtl",
                    },
                    "width": points(chunk.width),
                    "height": points(chunk.height),
                    "transform": chunk.transform.iter().map(|value| points(*value)).collect::<Vec<_>>(),
                    "fontName": chunk.font.as_ref(),
                    "fontSize": points(chunk.font_size),
                    "hasEOL": chunk.has_eol,
                    "bbox": [
                        points(chunk.bbox.left),
                        points(chunk.bbox.bottom),
                        points(chunk.bbox.right),
                        points(chunk.bbox.top),
                    ],
                })
            })
            .collect::<Vec<_>>();
        serde_json::json!({ "page": page.index, "chunks": chunks })
    }) {
        parts.chunk = Some(chunk);
    }
    for line in &text_page.lines {
        let text = line.text.as_str();
        if text.trim().is_empty() {
            continue;
        }
        parts.map_keys.push(text.to_string());
        parts.records.push(serde_json::json!({
            "page": page.index,
            "text": text,
            "baseline": points(line.baseline),
            "bbox": [
                points(line.bbox.left),
                points(line.bbox.bottom),
                points(line.bbox.right),
                points(line.bbox.top),
            ],
            "transform": line.transform.map(|matrix| matrix.iter().map(|value| points(*value)).collect::<Vec<_>>()),
            "fontName": line.font.as_deref(),
            "dir": line.dir.map(|dir| match dir {
                torcular_layout::TextDirection::Ltr => "ltr",
                torcular_layout::TextDirection::Rtl => "rtl",
            }),
            "fontSize": points(line.font_size),
            "hasEOL": line.has_eol,
            "charBoxes": line.char_boxes.iter().map(|box_| [
                points(box_.left),
                points(box_.bottom),
                points(box_.right),
                points(box_.top),
            ]).collect::<Vec<_>>(),
            "objectRects": line.object_rects.iter().map(|box_| [
                points(box_.left),
                points(box_.bottom),
                points(box_.right),
                points(box_.top),
            ]).collect::<Vec<_>>(),
        }));
    }
    Ok(parts)
}

fn extract_text(path: &str, page_number: Option<u32>, args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let map = args.iter().any(|arg| arg == "--map");
    let blocks = args.iter().any(|arg| arg == "--blocks");
    let chunks = args.iter().any(|arg| arg == "--chunks");
    let plain_output = !json && !map && !blocks && !chunks;
    if json && map || chunks && (json || map || blocks) {
        eprintln!("torcular text: --json, --map and --chunks cannot be combined");
        return ExitCode::from(2);
    }
    if blocks && !map {
        eprintln!("torcular text: --blocks requires --map");
        return ExitCode::from(2);
    }

    let pubsec_pem = match flag_value(args, "--pubsec-key") {
        Some(key_path) => match std::fs::read_to_string(key_path) {
            Ok(pem) => Some(pem),
            Err(error) => {
                eprintln!("torcular text: {key_path}: {error}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular text: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular text: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let selected = |page: &torcular_content::PageInfo| {
        page_number.is_none_or(|number| page.index == number)
            && page_filter
                .as_ref()
                .is_none_or(|filter| filter.contains(&page.index))
    };

    // One selected page is the common `torcular text file.pdf N` case and
    // the case where an on-demand closure cannot re-fetch shared resources
    // repeatedly; multi-page scans keep the eager loader.
    if !force_eager(args) && pubsec_pem.is_none() {
        if let Ok(mut lazy) =
            torcular_syntax::LazyDocument::open_file_with_password(path, password(args))
        {
            if let Ok(info) = torcular_content::document_info(lazy.shell()) {
                let pages: Vec<torcular_content::PageInfo> = info
                    .pages
                    .iter()
                    .filter(|page| selected(page))
                    .cloned()
                    .collect();
                if pages.len() == 1 {
                    let document = if order == TextOrder::Structure {
                        lazy.page_document_with_structure(pages[0].object_id)
                    } else {
                        lazy.page_document(pages[0].object_id)
                    };
                    if let Ok(document) = document {
                        return emit_text_pages(
                            path,
                            &document,
                            &info,
                            page_number,
                            &page_filter,
                            json,
                            map,
                            blocks,
                            args,
                        );
                    }
                } else if pages.len() > 1 && (json || map || blocks || chunks) {
                    let search = font_search(args);
                    let mut records = Vec::new();
                    let mut chunk_pages = Vec::new();
                    let mut map_out = std::collections::BTreeMap::new();
                    for page in &pages {
                        let document = if order == TextOrder::Structure {
                            lazy.page_document_with_structure(page.object_id)
                        } else {
                            lazy.page_document(page.object_id)
                        };
                        let Ok(document) = document else {
                            eprintln!("warning: page {}: cannot load page document", page.index);
                            continue;
                        };
                        let mut font_cache = torcular_content::FontCache::new();
                        match text_page_parts(
                            &document,
                            page,
                            order,
                            &search,
                            &mut font_cache,
                            args,
                            blocks,
                        ) {
                            Ok(parts) => {
                                records.extend(parts.records);
                                if let Some(chunk) = parts.chunk {
                                    chunk_pages.push(chunk);
                                }
                                for key in parts.map_keys {
                                    map_out.entry(key).or_insert_with(String::new);
                                }
                            }
                            Err(error) => eprintln!("warning: page {}: {error}", page.index),
                        }
                        lazy.clear_page_caches();
                    }
                    let v2 = map && blocks;
                    let v2_json = v2.then(|| {
                        let mut pages: Vec<serde_json::Value> = Vec::new();
                        for record in &records {
                            let page_no = record["page"].as_u64().unwrap_or(0);
                            let source = record["text"].as_str().unwrap_or("");
                            let bbox = record["bbox"].clone();
                            let size = record["fontSize"].as_f64().unwrap_or(0.0);
                            let font = record["fontName"].clone();
                            if let Some(last) = pages.last_mut() {
                                if last["page"].as_u64() == Some(page_no) {
                                    last["segments"].as_array_mut().unwrap().push(
                                        serde_json::json!({
                                                                                        "bbox": bbox,
                                            "source": source,
                                            "target": "",
                                            "style": { "size": size, "font": font },
                                        }),
                                    );
                                    continue;
                                }
                            }
                            pages.push(serde_json::json!({
                                "page": page_no,
                                "segments": [serde_json::json!({
                                                                        "bbox": bbox,
                                    "source": source,
                                    "target": "",
                                    "style": { "size": size, "font": font },
                                })],
                            }));
                        }
                        serde_json::json!({
                            "schema": "torcular.translate-map.v2",
                            "pages": pages,
                        })
                    });
                    let output = if chunks {
                        print_json_pretty(&chunk_pages)
                    } else if v2 {
                        print_json_pretty(&v2_json.unwrap_or_default())
                    } else if map {
                        print_json_pretty(&map_out)
                    } else {
                        print_json_pretty(&records)
                    };
                    return match output {
                        Ok(()) => ExitCode::SUCCESS,
                        Err(error) => {
                            eprintln!("torcular text: JSON: {error}");
                            ExitCode::from(1)
                        }
                    };
                } else if plain_output && pages.len() > 1 {
                    // Multi-page plain text is the memory-sensitive scan:
                    // load one page document at a time instead of the whole
                    // file; the JSON/map/chunks branch above does the same and
                    // only keeps the per-page records.
                    let mut first = true;
                    for page in &pages {
                        let document = if order == TextOrder::Structure {
                            lazy.page_document_with_structure(page.object_id)
                        } else {
                            lazy.page_document(page.object_id)
                        };
                        let Ok(document) = document else {
                            eprintln!("warning: page {}: cannot load page document", page.index);
                            continue;
                        };
                        if !first {
                            println!();
                        }
                        first = false;
                        let one_info = torcular_content::DocumentInfo {
                            version: info.version.clone(),
                            pages: vec![page.clone()],
                            diagnostics: Vec::new(),
                        };
                        let result = emit_text_pages(
                            path,
                            &document,
                            &one_info,
                            Some(page.index),
                            &None,
                            false,
                            false,
                            false,
                            args,
                        );
                        if result != ExitCode::SUCCESS {
                            return result;
                        }
                        lazy.clear_page_caches();
                    }
                    return ExitCode::SUCCESS;
                }
            }
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let loaded = match &pubsec_pem {
        Some(pem) => torcular_content::unlock_pubsec(&file, pem)
            .and_then(|key| file.document_with_pubsec_key(key).map_err(|error| error.to_string())),
        None => open_document(&file, args).map_err(|error| error.to_string()),
    };
    let document = match loaded {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular text: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let mut info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular text: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(number) = page_number {
        if !info.pages.iter().any(|page| page.index == number) {
            // A multi-page XFA template has one PDF page; map the requested
            // XFA page onto it so the template page is extracted.
            match xfa_virtual_page(&document, &info, number) {
                Some(page) => info.pages = vec![page],
                None => {
                    eprintln!(
                        "torcular text: {path}: page {number} not found (1..={})",
                        info.pages.len()
                    );
                    return ExitCode::from(1);
                }
            }
        }
    }
    emit_text_pages(
        path,
        &document,
        &info,
        page_number,
        &page_filter,
        json,
        map,
        blocks,
        args,
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_text_pages(
    path: &str,
    document: &torcular_syntax::Document,
    info: &torcular_content::DocumentInfo,
    page_number: Option<u32>,
    page_filter: &Option<std::collections::BTreeSet<u32>>,
    json: bool,
    map: bool,
    blocks: bool,
    args: &[String],
) -> ExitCode {
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular text: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let search = font_search(args);
    let mut font_cache = torcular_content::FontCache::new();
    // Plain text is written as pages finish instead of retaining every line
    // until the end; trailing page separators are discarded at EOF.
    let chunks = args.iter().any(|arg| arg == "--chunks");
    let plain_output = !json && !map && !blocks && !chunks;
    let stdout = std::io::stdout();
    let mut plain_out = std::io::BufWriter::new(stdout.lock());
    let mut pending_blank_lines = 0usize;
    let mut plain = Vec::new();
    let mut records = Vec::new();
    let mut chunk_pages = Vec::new();
    let mut map_out = std::collections::BTreeMap::new();
    let mut map_pages: Vec<serde_json::Value> = Vec::new();
    let mut recycled_page: Option<torcular_layout::LayoutPage> = None;
    for page in info.pages.iter().filter(|page| {
        page_number.is_none_or(|number| page.index == number)
            && page_filter
                .as_ref()
                .is_none_or(|filter| filter.contains(&page.index))
    }) {
        let page_layout = recycled_page.take().map_or_else(
            || torcular_layout::LayoutPage::new(page.index, page.page_box.clone()),
            |mut layout| {
                layout.reset(page.index, page.page_box.clone());
                layout
            },
        );
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            document,
            page.object_id,
            page_layout,
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if let Err(err) = run_page_or_xfa_with_options(
            &mut interpreter,
            document,
            page,
            &search,
            "text",
            true,
            true,
            wrap_fixed_default(args),
        ) {
            eprintln!("warning: page {}: {err}", page.index);
            continue;
        }
        if interpreter.glyph_count() == 0
            && torcular_content::page_is_xfa_fallback(document, page.object_id)
        {
            // A dynamic XFA template that lays out no text (a script-only
            // form, a broken template) must not lose the placeholder page's
            // text; fall back to the page content stream for extraction.
            drop(interpreter);
            let fallback_layout =
                torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
            let mut fallback =
                torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
                    document,
                    page.object_id,
                    fallback_layout,
                    &search,
                    &mut font_cache,
                );
            fallback.set_duplicate_flags(false);
            fallback.set_line_text(false);
            fallback.set_paint_glyphs(false);
            if let Err(err) = fallback.run_page(document, page.object_id) {
                eprintln!("warning: page {}: {err}", page.index);
                continue;
            }
            interpreter = fallback;
        }
        let mut layout = if blocks {
            interpreter.finish()
        } else {
            interpreter.finish_ungrouped()
        };
        if blocks {
            // Item order carries the face and point size for the v2 style.
            let text_page = layout.build_item_text_page();
            let mut segments = Vec::new();
            for line in &text_page.lines {
                let text = line.text.as_str();
                if text.trim().is_empty() {
                    continue;
                }
                map_out.entry(text.to_string()).or_insert_with(String::new);
                let size = if line.font_size > 0 {
                    points(line.font_size)
                } else {
                    0.0
                };
                segments.push(serde_json::json!({
                                        "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "source": text,
                    "target": "",
                    "style": { "size": size, "font": line.font },
                }));
            }
            if !segments.is_empty() {
                map_pages.push(serde_json::json!({
                    "page": page.index,
                    "segments": segments,
                }));
            }
            recycled_page = Some(layout);
            continue;
        }
        let text_page = match order {
            TextOrder::Pdfium => layout.build_pdfium_text_page(),
            TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
            TextOrder::Item => layout.build_item_text_page(),
            TextOrder::Structure => {
                match torcular_content::textpage::structure_text_page(
                    document,
                    page.object_id,
                    &layout,
                ) {
                    Ok(page) => page,
                    Err(message) => {
                        eprintln!("torcular text: page {}: {message}", page.index);
                        recycled_page = Some(layout);
                        continue;
                    }
                }
            }
        };
        if chunks {
            let page_chunks = layout
                .build_pdfjs_chunks()
                .into_iter()
                .map(|chunk| {
                    serde_json::json!({
                        "str": chunk.text,
                        "dir": match chunk.dir {
                            torcular_layout::TextDirection::Ltr => "ltr",
                            torcular_layout::TextDirection::Rtl => "rtl",
                        },
                        "width": points(chunk.width),
                        "height": points(chunk.height),
                        "transform": chunk.transform.iter().map(|value| points(*value)).collect::<Vec<_>>(),
                        "fontName": chunk.font.as_ref(),
                        "fontSize": points(chunk.font_size),
                        "hasEOL": chunk.has_eol,
                        "bbox": [
                            points(chunk.bbox.left),
                            points(chunk.bbox.bottom),
                            points(chunk.bbox.right),
                            points(chunk.bbox.top),
                        ],
                    })
                })
                .collect::<Vec<_>>();
            chunk_pages.push(serde_json::json!({
                "page": page.index,
                "chunks": page_chunks,
            }));
            recycled_page = Some(layout);
            continue;
        }
        for line in &text_page.lines {
            let text = line.text.as_str();
            if text.trim().is_empty() {
                continue;
            }
            if map {
                map_out.entry(text.to_string()).or_insert_with(String::new);
            } else if json {
                records.push(serde_json::json!({
                    "page": page.index,
                    "text": text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "transform": line.transform.map(|matrix| {
                        matrix
                            .iter()
                            .map(|value| points(*value))
                            .collect::<Vec<_>>()
                    }),
                    "fontName": line.font.as_deref(),
                    "dir": line.dir.map(|dir| match dir {
                        torcular_layout::TextDirection::Ltr => "ltr",
                        torcular_layout::TextDirection::Rtl => "rtl",
                    }),
                    "fontSize": points(line.font_size),
                    "hasEOL": line.has_eol,
                    "charBoxes": line.char_boxes.iter().map(|box_| [
                        points(box_.left),
                        points(box_.bottom),
                        points(box_.right),
                        points(box_.top),
                    ]).collect::<Vec<_>>(),
                    "objectRects": line.object_rects.iter().map(|box_| [
                        points(box_.left),
                        points(box_.bottom),
                        points(box_.right),
                        points(box_.top),
                    ]).collect::<Vec<_>>(),
                }));
            } else if plain_output {
                for _ in 0..pending_blank_lines {
                    let _ = writeln!(plain_out);
                }
                pending_blank_lines = 0;
                let _ = writeln!(plain_out, "{text}");
            } else {
                plain.push(text.to_string());
            }
        }
        if plain_output {
            pending_blank_lines += 1;
        } else if !json && !map {
            plain.push(String::new());
        }
        recycled_page = Some(layout);
    }

    if chunks {
        match print_json_pretty(&chunk_pages) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if map && blocks {
        let v2 = serde_json::json!({
            "schema": "torcular.translate-map.v2",
            "pages": map_pages,
        });
        match print_json_pretty(&v2) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if map {
        match print_json_pretty(&map_out) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if json {
        match print_json_pretty(&records) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("torcular text: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if plain_output {
        let _ = plain_out.flush();
    } else {
        // Drop the trailing blank separator so the last page ends cleanly.
        while plain.last().is_some_and(String::is_empty) {
            plain.pop();
        }
        for line in plain {
            println!("{line}");
        }
    }
    let _ = path;
    ExitCode::SUCCESS
}

/// One record per matching line (the historical shape) plus a `matches` array
/// of character-level hits in JSON mode.
fn search_records(
    text_page: &torcular_layout::TextPage,
    page_index: u32,
    query: &str,
    policy: &torcular_layout::search::SearchPolicy,
    json: bool,
) -> Vec<serde_json::Value> {
    let mut records = Vec::new();
    if query.is_empty() {
        for line in text_page.lines.iter().filter(|line| !line.text.trim().is_empty()) {
            records.push(if json {
                serde_json::json!({
                    "page": page_index,
                    "text": line.text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "matches": [],
                })
            } else {
                serde_json::json!({ "page": page_index, "text": line.text })
            });
        }
        return records;
    }
    let hits =
        torcular_layout::search::search_text_page(text_page, page_index, query, policy);
    let mut index = 0usize;
    while index < hits.len() {
        let line_index = hits[index].line as usize;
        let mut end = index + 1;
        while end < hits.len() && hits[end].line as usize == line_index {
            end += 1;
        }
        let line = &text_page.lines[line_index];
        if !line.text.trim().is_empty() {
            records.push(if json {
                let matches: Vec<serde_json::Value> = hits[index..end]
                    .iter()
                    .map(|hit| {
                        serde_json::json!({
                            "start": hit.match_start,
                            "length": hit.match_length,
                            "charIndices": hit.char_indices,
                            "rect": [
                                points(hit.rect.left),
                                points(hit.rect.bottom),
                                points(hit.rect.right),
                                points(hit.rect.top),
                            ],
                        })
                    })
                    .collect();
                serde_json::json!({
                    "page": page_index,
                    "text": line.text,
                    "baseline": points(line.baseline),
                    "bbox": [
                        points(line.bbox.left),
                        points(line.bbox.bottom),
                        points(line.bbox.right),
                        points(line.bbox.top),
                    ],
                    "matches": matches,
                })
            } else {
                serde_json::json!({ "page": page_index, "text": line.text })
            });
        }
        index = end;
    }
    records
}

fn search_page(
    document: &torcular_syntax::Document,
    page: &torcular_content::PageInfo,
    order: TextOrder,
    search: &torcular_content::FontSearch,
    font_cache: &mut torcular_content::FontCache,
    needle: &str,
    policy: &torcular_layout::search::SearchPolicy,
    json: bool,
) -> Result<Vec<serde_json::Value>, String> {
    let page_layout = torcular_layout::LayoutPage::new(page.index, page.page_box.clone());
    let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
        document,
        page.object_id,
        page_layout,
        search,
        font_cache,
    );
    interpreter.set_duplicate_flags(false);
    interpreter.set_line_text(false);
    interpreter.set_paint_glyphs(false);
    run_page_or_xfa_with_options(
        &mut interpreter,
        document,
        page,
        search,
        "search",
        true,
        true,
        false,
    )
    .map_err(|error| error.to_string())?;
    let layout = interpreter.finish_ungrouped();
    let text_page = match order {
        TextOrder::Pdfium => layout.build_pdfium_text_page(),
        TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
        TextOrder::Item => layout.build_item_text_page(),
        TextOrder::Structure => {
            torcular_content::textpage::structure_text_page(document, page.object_id, &layout)?
        }
    };
    let mut records = Vec::new();
    records.extend(search_records(&text_page, page.index, needle, policy, json));
    Ok(records)
}

fn search_text(path: &str, query: &str, args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let order = match parse_text_order(args) {
        Ok(order) => order,
        Err(message) => {
            eprintln!("torcular search: --order: {message}");
            return ExitCode::from(2);
        }
    };
    let page_filter = match parse_page_range(flag_value(args, "--pages")) {
        Ok(filter) => filter,
        Err(message) => {
            eprintln!("torcular search: --pages: {message}");
            return ExitCode::from(2);
        }
    };
    let policy = torcular_layout::search::SearchPolicy {
        match_case: args.iter().any(|arg| arg == "--match-case"),
        whole_word: args.iter().any(|arg| arg == "--whole-word"),
        page_range: None,
        max_hits: None,
    };
    let needle = query;
    let search = font_search(args);
    if !force_eager(args) {
        if let Ok(mut lazy) =
            torcular_syntax::LazyDocument::open_file_with_password(path, password(args))
        {
            if let Ok(info) = torcular_content::document_info(lazy.shell()) {
                let pages: Vec<torcular_content::PageInfo> = info
                    .pages
                    .iter()
                    .filter(|page| {
                        page_filter
                            .as_ref()
                            .is_none_or(|filter| filter.contains(&page.index))
                    })
                    .cloned()
                    .collect();
                let mut records = Vec::new();
                for page in &pages {
                    let document = if order == TextOrder::Structure {
                        lazy.page_document_with_structure(page.object_id)
                    } else {
                        lazy.page_document(page.object_id)
                    };
                    let Ok(document) = document else {
                        eprintln!("warning: page {}: cannot load page document", page.index);
                        continue;
                    };
                    let mut font_cache = torcular_content::FontCache::new();
                    match search_page(
                        &document,
                        page,
                        order,
                        &search,
                        &mut font_cache,
                        needle,
                        &policy,
                        json,
                    ) {
                        Ok(mut hits) => records.append(&mut hits),
                        Err(error) => eprintln!("warning: page {}: {error}", page.index),
                    }
                    lazy.clear_page_caches();
                }
                if json {
                    match serde_json::to_string_pretty(&records) {
                        Ok(text) => println!("{text}"),
                        Err(error) => {
                            eprintln!("torcular search: JSON: {error}");
                            return ExitCode::from(1);
                        }
                    }
                } else {
                    for record in &records {
                        let page = record["page"].as_u64().unwrap_or(0);
                        let text = record["text"].as_str().unwrap_or_default();
                        println!("{page}: {text}");
                    }
                }
                return if records.is_empty() {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                };
            }
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular search: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let info = match torcular_content::document_info(&document) {
        Ok(info) => info,
        Err(err) => {
            eprintln!("torcular search: {path}: page tree: {err}");
            return ExitCode::from(1);
        }
    };
    let mut font_cache = torcular_content::FontCache::new();
    let mut recycled_page: Option<torcular_layout::LayoutPage> = None;
    let mut records = Vec::new();
    let mut found = false;
    for page in info.pages.iter().filter(|page| {
        page_filter
            .as_ref()
            .is_none_or(|filter| filter.contains(&page.index))
    }) {
        let page_layout = recycled_page.take().map_or_else(
            || torcular_layout::LayoutPage::new(page.index, page.page_box.clone()),
            |mut layout| {
                layout.reset(page.index, page.page_box.clone());
                layout
            },
        );
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts_on_page(
            &document,
            page.object_id,
            page_layout,
            &search,
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if let Err(err) = run_page_or_xfa_with_options(
            &mut interpreter,
            &document,
            page,
            &search,
            "search",
            true,
            true,
            false,
        ) {
            eprintln!("warning: page {}: {err}", page.index);
            continue;
        }
        let layout = interpreter.finish_ungrouped();
        let text_page = match order {
            TextOrder::Pdfium => layout.build_pdfium_text_page(),
            TextOrder::Pdfcraft => layout.build_pdfcraft_text_page(),
            TextOrder::Item => layout.build_item_text_page(),
            TextOrder::Structure => {
                match torcular_content::textpage::structure_text_page(
                    &document,
                    page.object_id,
                    &layout,
                ) {
                    Ok(page) => page,
                    Err(message) => {
                        eprintln!("torcular search: page {}: {message}", page.index);
                        recycled_page = Some(layout);
                        continue;
                    }
                }
            }
        };
        let page_records = search_records(&text_page, page.index, needle, &policy, json);
        found |= !page_records.is_empty();
        records.extend(page_records);
        recycled_page = Some(layout);
    }
    if json {
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular search: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for record in &records {
            let page = record["page"].as_u64().unwrap_or(0);
            let text = record["text"].as_str().unwrap_or_default();
            println!("{page}: {text}");
        }
    }
    if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn verify_output(path: &str, placements: &[serde_json::Value]) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = file.document().map_err(|error| error.to_string())?;
    drop(file);
    let info = torcular_content::document_info(&document).map_err(|error| error.to_string())?;
    let mut page_text = std::collections::BTreeMap::new();
    let mut font_cache = torcular_content::FontCache::new();
    for page in &info.pages {
        let mut interpreter = torcular_content::Interpreter::for_text_with_search_and_fonts(
            &document,
            page.object_id,
            page.index,
            page.page_box.clone(),
            &torcular_content::substitute::FontSearch::default(),
            &mut font_cache,
        );
        interpreter.set_duplicate_flags(false);
        interpreter.set_line_text(false);
        interpreter.set_paint_glyphs(false);
        if interpreter.run_page(&document, page.object_id).is_err() {
            continue;
        }
        let layout = interpreter.finish();
        let text = layout
            .blocks
            .iter()
            .flat_map(|block| block.lines.iter())
            .map(|line| line_text(&layout, line))
            .collect::<Vec<_>>()
            .join(" ");
        page_text.insert(page.index, text.split_whitespace().collect::<String>());
    }
    for placement in placements {
        let Some(page) = placement["page"].as_u64().map(|page| page as u32) else {
            continue;
        };
        let Some(target) = placement["target"]
            .as_str()
            .filter(|text| !text.trim().is_empty())
        else {
            continue;
        };
        let wanted = target.split_whitespace().collect::<String>();
        if wanted.is_empty() {
            continue;
        }
        let found = page_text
            .get(&page)
            .is_some_and(|text| text.contains(&wanted));
        if !found {
            return Err(format!(
                "page {page}: translated text {target:?} was not extracted from the output"
            ));
        }
    }
    Ok(())
}

fn parse_page_range(
    value: Option<&str>,
) -> Result<Option<std::collections::BTreeSet<u32>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut pages = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("empty range".to_string());
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => (
                start
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {start:?}"))?,
                end.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {end:?}"))?,
            ),
            None => {
                let page = part
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {part:?}"))?;
                (page, page)
            }
        };
        if start == 0 || end < start {
            return Err(format!("invalid range {part:?}"));
        }
        for page in start..=end {
            pages.insert(page);
        }
    }
    if pages.is_empty() {
        return Err("empty range".to_string());
    }
    Ok(Some(pages))
}

/// Expands a 1-based page spec (`1-3,7`) preserving first-seen order.
fn parse_page_indices(value: &str) -> Result<Vec<u32>, String> {
    let mut pages = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("empty range".to_string());
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => (
                start
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {start:?}"))?,
                end.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {end:?}"))?,
            ),
            None => {
                let page = part
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {part:?}"))?;
                (page, page)
            }
        };
        if start == 0 || end < start {
            return Err(format!("invalid range {part:?}"));
        }
        for page in start..=end {
            if seen.insert(page) {
                pages.push(page);
            }
        }
    }
    if pages.is_empty() {
        return Err("empty range".to_string());
    }
    Ok(pages)
}

fn pages_usage() -> ExitCode {
    eprintln!("usage: torcular pages <in> --extract|--remove SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --rotate DEG --pages SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --move SPEC --to N --out OUT.pdf");
    eprintln!("       torcular pages --merge a.pdf b.pdf [c.pdf ...] --out OUT.pdf");
    ExitCode::from(2)
}

fn pages_write(output: &str, bytes: Vec<u8>) -> ExitCode {
    match std::fs::write(output, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("torcular pages: {output}: {error}");
            ExitCode::from(1)
        }
    }
}

fn pages_read(path: &str) -> Result<torcular_syntax::PdfFile, ExitCode> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(torcular_syntax::PdfFile::from_bytes(bytes)),
        Err(error) => {
            eprintln!("torcular pages: {path}: {error}");
            Err(ExitCode::from(1))
        }
    }
}

fn pages_command(args: &[String]) -> ExitCode {
    let extract = flag_value(args, "--extract");
    let remove = flag_value(args, "--remove");
    let rotate = flag_value(args, "--rotate");
    let move_from = flag_value(args, "--move");
    let merge_at = args.iter().position(|arg| arg == "--merge");
    let operations = [extract.is_some(), remove.is_some(), rotate.is_some(), move_from.is_some(), merge_at.is_some()]
        .into_iter()
        .filter(|present| *present)
        .count();
    if operations != 1 {
        eprintln!("torcular pages: exactly one of --extract, --remove, --rotate, --move or --merge is required");
        return pages_usage();
    }
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular pages: --out PDF is required");
        return pages_usage();
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");

    if let Some(position) = merge_at {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --merge");
            return ExitCode::from(2);
        }
        let mut paths = Vec::new();
        let mut index = position + 1;
        while index < args.len() && !args[index].starts_with('-') {
            paths.push(args[index].as_str());
            index += 1;
        }
        if paths.is_empty() {
            eprintln!("torcular pages: --merge needs at least one input file");
            return pages_usage();
        }
        let mut documents = Vec::with_capacity(paths.len());
        for path in paths {
            let file = match pages_read(path) {
                Ok(file) => file,
                Err(code) => return code,
            };
            match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
                Ok(document) => documents.push(document),
                Err(error) => {
                    eprintln!("torcular pages: {path}: {error}");
                    return ExitCode::from(1);
                }
            }
        }
        return match torcular_engine::Document::merge(&documents) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    let Some(input) = args.get(1).map(String::as_str).filter(|arg| !arg.starts_with('-')) else {
        eprintln!("torcular pages: missing input file");
        return pages_usage();
    };

    if let Some(spec) = extract {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --extract");
            return ExitCode::from(2);
        }
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --extract: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.extract_pages(&indices) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = remove {
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --remove: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.remove_pages(&indices, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(value) = rotate {
        let degrees = match value.parse::<i32>() {
            Ok(degrees) => degrees,
            Err(_) => {
                eprintln!("torcular pages: --rotate: invalid rotation {value:?}");
                return ExitCode::from(2);
            }
        };
        let Some(spec) = flag_value(args, "--pages") else {
            eprintln!("torcular pages: --rotate needs --pages SPEC");
            return pages_usage();
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --pages: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.rotate_pages(&indices, degrees, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = move_from {
        let Some(to) = flag_value(args, "--to") else {
            eprintln!("torcular pages: --move needs --to N");
            return pages_usage();
        };
        let to_index = match to.parse::<u32>() {
            Ok(index) => index,
            Err(_) => {
                eprintln!("torcular pages: --to: invalid page {to:?}");
                return ExitCode::from(2);
            }
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --move: {message}");
                return ExitCode::from(2);
            }
        };
        let file = match pages_read(input) {
            Ok(file) => file,
            Err(code) => return code,
        };
        let document = match torcular_engine::Document::open_with(file.bytes.clone(), &engine_options(args)) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.move_pages(&indices, to_index, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    pages_usage()
}

fn show_outlines(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    match torcular_content::document_outlines(&document) {
        Ok(outlines) => print_outlines(path, &outlines, args),
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            ExitCode::from(1)
        }
    }
}

fn print_outlines(
    path: &str,
    outlines: &[torcular_content::OutlineItem],
    args: &[String],
) -> ExitCode {
    if args.iter().any(|arg| arg == "--json") {
        let value = serde_json::Value::Array(outlines.iter().map(outline_json).collect());
        match serde_json::to_string_pretty(&value) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular outline: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for outline in outlines {
            print_outline(outline, 0);
        }
    }
    let _ = path;
    ExitCode::SUCCESS
}

fn outline_json(outline: &torcular_content::OutlineItem) -> serde_json::Value {
    serde_json::json!({
        "title": outline.title,
        "page": outline.page,
        "count": outline.count,
        "style": outline.style,
        "color": outline.color,
        "action": outline.action,
        "children": outline.children.iter().map(outline_json).collect::<Vec<_>>(),
    })
}

fn print_outline(outline: &torcular_content::OutlineItem, depth: usize) {
    let page = outline
        .page
        .map(|page| format!(" (page {page})"))
        .unwrap_or_default();
    let action = outline
        .action
        .as_ref()
        .map(|action| format!(" [{action}]"))
        .unwrap_or_default();
    println!("{}{}{}{}", "  ".repeat(depth), outline.title, page, action);
    for child in &outline.children {
        print_outline(child, depth + 1);
    }
}

fn show_links(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular links: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular links: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let links = torcular_content::document_links(&document);
    if args.iter().any(|arg| arg == "--json") {
        let records = links
            .iter()
            .map(|link| {
                let (kind, target) = match &link.target {
                    torcular_content::LinkTarget::Page(page) => ("page", page.to_string()),
                    torcular_content::LinkTarget::Uri(uri) => ("uri", uri.clone()),
                    torcular_content::LinkTarget::Named(name) => ("named", name.clone()),
                    torcular_content::LinkTarget::NamedAction(name) => ("action", name.clone()),
                    torcular_content::LinkTarget::JavaScript(script) => {
                        ("javascript", script.clone())
                    }
                    torcular_content::LinkTarget::Remote { file, page } => (
                        "remote",
                        format!(
                            "{}{}",
                            file.as_deref().unwrap_or(""),
                            page.map(|page| format!("#{page}")).unwrap_or_default()
                        ),
                    ),
                    torcular_content::LinkTarget::Embedded { name, file, page } => (
                        "embedded",
                        format!(
                            "{}{}",
                            file.as_deref().or(name.as_deref()).unwrap_or(""),
                            page.map(|page| format!("#{page}")).unwrap_or_default()
                        ),
                    ),
                    torcular_content::LinkTarget::SetOcgState {
                        states,
                        preserve_rb,
                    } => (
                        "ocgstate",
                        format!(
                            "{}{}",
                            states.join(","),
                            if *preserve_rb { "" } else { " no-preserve-rb" }
                        ),
                    ),
                    torcular_content::LinkTarget::None => ("none", String::new()),
                };
                serde_json::json!({
                    "page": link.page,
                    "rect": [
                        points(link.rect.left),
                        points(link.rect.bottom),
                        points(link.rect.right),
                        points(link.rect.top),
                    ],
                    "type": kind,
                    "target": target,
                })
            })
            .collect::<Vec<_>>();
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular links: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for link in &links {
            let target = match &link.target {
                torcular_content::LinkTarget::Page(page) => format!("page {page}"),
                torcular_content::LinkTarget::Uri(uri) => uri.clone(),
                torcular_content::LinkTarget::Named(name) => format!("named {name}"),
                torcular_content::LinkTarget::NamedAction(name) => format!("action {name}"),
                torcular_content::LinkTarget::JavaScript(script) => {
                    format!("javascript {script}")
                }
                torcular_content::LinkTarget::Remote { file, page } => format!(
                    "remote {}{}",
                    file.as_deref().unwrap_or(""),
                    page.map(|page| format!("#{page}")).unwrap_or_default()
                ),
                torcular_content::LinkTarget::Embedded { name, file, page } => format!(
                    "embedded {}{}",
                    file.as_deref().or(name.as_deref()).unwrap_or(""),
                    page.map(|page| format!("#{page}")).unwrap_or_default()
                ),
                torcular_content::LinkTarget::SetOcgState {
                    states,
                    preserve_rb,
                } => format!(
                    "ocgstate {}{}",
                    states.join(","),
                    if *preserve_rb { "" } else { " no-preserve-rb" }
                ),
                torcular_content::LinkTarget::None => "none".to_string(),
            };
            println!(
                "page {} [{:.1}, {:.1}, {:.1}, {:.1}] -> {target}",
                link.page,
                points(link.rect.left),
                points(link.rect.bottom),
                points(link.rect.right),
                points(link.rect.top),
            );
        }
    }
    ExitCode::SUCCESS
}

fn sign_pdf(path: &str, args: &[String]) -> ExitCode {
    let Some(key_path) = flag_value(args, "--sign") else {
        eprintln!("torcular signatures: --sign KEY.pem is required");
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular signatures: --out PDF is required when signing");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let key_pem = match std::fs::read_to_string(key_path) {
        Ok(pem) => pem,
        Err(error) => {
            eprintln!("torcular signatures: {key_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let key = match torcular_write::sign::SigningKey::from_pkcs8_pem(&key_pem) {
        Ok(key) => key,
        Err(error) => {
            eprintln!("torcular signatures: {key_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let cert_pem = match flag_value(args, "--cert") {
        Some(cert_path) => match std::fs::read_to_string(cert_path) {
            Ok(pem) => Some(pem),
            Err(error) => {
                eprintln!("torcular signatures: {cert_path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let options = torcular_write::sign::SignOptions {
        reason: flag_value(args, "--reason").map(str::to_string),
        location: flag_value(args, "--location").map(str::to_string),
        contact: None,
        field: flag_value(args, "--field").map(str::to_string),
        rect: None,
        name: None,
        cert_pem,
    };
    let signed = match torcular_write::sign::sign(&bytes, &key, &options) {
        Ok(signed) => signed,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &signed) {
        eprintln!("torcular signatures: {output_path}: {error}");
        return ExitCode::from(2);
    }
    let document = match torcular_syntax::PdfFile::from_bytes(signed.clone()).document() {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let signatures = torcular_content::document_signatures(&document);
    for signature in &signatures {
        if !signature.signed {
            continue;
        }
        let contents = signature.contents.len();
        let verification = signature.verify(&signed);
        println!("field: {}", signature.name);
        println!("byte_range: {:?}", signature.byte_range);
        println!("cms_length: {contents}");
        println!("verified: {}", verification.verified);
    }
    ExitCode::SUCCESS
}

fn show_signatures(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular signatures: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file_len = bytes.len() as u64;
    let file = torcular_syntax::PdfFile::from_bytes(bytes.clone());
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular signatures: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let signatures = torcular_content::document_signatures(&document);
    let pinned = flag_values(args, "--trust-sha256");
    let trust: Box<dyn torcular_content::SignatureTrustProvider> =
        if let Some(path) = flag_value(args, "--trust-store") {
            let pem = match std::fs::read_to_string(path) {
                Ok(pem) => pem,
                Err(error) => {
                    eprintln!("torcular signatures: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            match torcular_content::ChainTrust::from_pem(&pem) {
                Ok(store) => {
                    let mut responses = Vec::new();
                    for ocsp_path in flag_values(args, "--ocsp") {
                        let parsed = std::fs::read(ocsp_path)
                            .map_err(|error| error.to_string())
                            .and_then(|der| torcular_content::OcspResponse::from_der(&der));
                        match parsed {
                            Ok(response) => responses.push(response),
                            Err(error) => {
                                eprintln!("torcular signatures: {ocsp_path}: {error}");
                                return ExitCode::from(1);
                            }
                        }
                    }
                    Box::new(store.with_ocsp(responses))
                }
                Err(error) => {
                    eprintln!("torcular signatures: {path}: {error}");
                    return ExitCode::from(1);
                }
            }
        } else if pinned.is_empty() {
            Box::new(torcular_content::NoTrust)
        } else {
            Box::new(torcular_content::FingerprintTrust::new(
                pinned.into_iter().map(str::to_string),
            ))
        };
    let entry = |signature: &torcular_content::SignatureField| {
        let covered = torcular_content::byte_range_covers_document(&signature.byte_range, file_len);
        let verification = signature.verify_with_trust(&bytes, trust.as_ref());
        serde_json::json!({
            "name": signature.name,
            "signed": signature.signed,
            "sub_filter": signature.sub_filter,
            "filter": signature.filter,
            "byte_range": signature.byte_range,
            "covers_document": covered,
            "signer_name": signature.signer_name,
            "signing_time": signature.signing_time,
            "reason": signature.reason,
            "location": signature.location,
            "contact_info": signature.contact_info,
            "contents_len": signature.contents_len,
            "verified": verification.verified,
            "verification": {
                "status": verification.status,
                "error": verification.error,
                "signer_subject": verification.signer_subject,
                "signer_issuer": verification.signer_issuer,
                "digest_algorithm": verification.digest_algorithm,
                "signed_attributes": verification.signed_attributes,
                "certificate_trusted": verification.certificate_trusted,
                "trust_error": verification.trust_error,
                "signer_sha256": verification.signer_sha256,
            },
        })
    };
    if args.iter().any(|arg| arg == "--json") {
        let report = serde_json::json!({
            "schema": "torcular.signatures.v2",
            "file_len": file_len,
            "signatures": signatures.iter().map(entry).collect::<Vec<_>>(),
        });
        return match print_json_pretty(&report) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("torcular signatures: JSON: {err}");
                ExitCode::from(1)
            }
        };
    }
    if signatures.is_empty() {
        println!("no signature fields");
        return ExitCode::SUCCESS;
    }
    for signature in &signatures {
        if !signature.signed {
            println!("{}: unsigned", signature.name);
            continue;
        }
        let covered = torcular_content::byte_range_covers_document(&signature.byte_range, file_len);
        let verification = signature.verify_with_trust(&bytes, trust.as_ref());
        println!(
            "{}: signed sub_filter={} filter={} range={:?} covers_document={} verified={} status={} trusted={} signer={} reason={}",
            signature.name,
            signature.sub_filter.as_deref().unwrap_or("?"),
            signature.filter.as_deref().unwrap_or("?"),
            signature.byte_range,
            covered,
            verification.verified,
            verification.status,
            verification.certificate_trusted,
            signature.signer_name.as_deref().unwrap_or(""),
            signature.reason.as_deref().unwrap_or(""),
        );
        if let Some(error) = verification.error.as_deref() {
            println!("  verification error: {error}");
        }
        if let Some(error) = verification.trust_error.as_deref() {
            println!("  trust error: {error}");
        }
    }
    ExitCode::SUCCESS
}

fn show_forms(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular forms: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular forms: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let fields = torcular_content::document_form_fields(&document);

    if args.iter().any(|arg| arg == "--rv-appearance") {
        let Some(output) = flag_value(args, "--out") else {
            eprintln!("torcular forms: --rv-appearance requires --out <pdf>");
            return ExitCode::from(2);
        };
        let incremental = args.iter().any(|arg| arg == "--incremental");
        let written = torcular_write::annotation::write_with_edit(&file, incremental, |document| {
            torcular_write::annotation::refresh_rich_text_appearances(document).map(|_| ())
        });
        return match written {
            Ok(bytes) => match std::fs::write(output, bytes) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("torcular forms: {output}: {error}");
                    ExitCode::from(1)
                }
            },
            Err(error) => {
                eprintln!("torcular forms: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(output) = flag_value(args, "--xfdf-out") {
        let xml = torcular_write::xfdf::export(&fields);
        if output == "-" {
            print!("{xml}");
        } else if let Err(error) = std::fs::write(output, xml) {
            eprintln!("torcular forms: {output}: {error}");
            return ExitCode::from(1);
        }
        return ExitCode::from(0);
    }

    if let Some(input) = flag_value(args, "--xfdf-in") {
        let Some(output) = flag_value(args, "--out") else {
            eprintln!("torcular forms: --xfdf-in requires --out <pdf>");
            return ExitCode::from(2);
        };
        let xml = match std::fs::read_to_string(input) {
            Ok(xml) => xml,
            Err(error) => {
                eprintln!("torcular forms: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let values = match torcular_write::xfdf::parse(&xml) {
            Ok(values) => values,
            Err(error) => {
                eprintln!("torcular forms: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        if values.is_empty() {
            eprintln!("torcular forms: {input}: no field values");
            return ExitCode::from(1);
        }
        let flatten = args.iter().any(|arg| arg == "--flatten");
        let incremental = args.iter().any(|arg| arg == "--incremental");
        let filled = match torcular_write::formfill::write_with_filled_form(
            &file,
            &values,
            flatten,
            incremental,
        ) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("torcular forms: {error}");
                return ExitCode::from(1);
            }
        };
        match std::fs::write(output, filled) {
            Ok(()) => {
                println!("wrote {output} ({} field(s))", values.len());
                ExitCode::from(0)
            }
            Err(error) => {
                eprintln!("torcular forms: {output}: {error}");
                ExitCode::from(1)
            }
        }
    } else {
        drop(file);
        forms_listing(&document, &fields, args)
    }
}

fn forms_listing(
    document: &torcular_syntax::Document,
    fields: &[torcular_content::forms::FormField],
    args: &[String],
) -> ExitCode {
    let _ = document;
    if args.iter().any(|arg| arg == "--json") {
        let records = fields
            .iter()
            .map(|field| {
                serde_json::json!({
                    "name": field.name,
                    "type": field.field_type.as_str(),
                    "value": field.value,
                    "richText": field.rich_text,
                    "richTextPlain": field
                        .rich_text
                        .as_deref()
                        .map(torcular_content::forms::rich_text_plain),
                    "options": field.options,
                    "read_only": field.read_only,
                    "required": field.required,
                    "rect": field.rect.map(|rect| [
                        points(rect.left),
                        points(rect.bottom),
                        points(rect.right),
                        points(rect.top),
                    ]),
                })
            })
            .collect::<Vec<_>>();
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular forms: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for field in fields {
            let mut notes = Vec::new();
            if field.read_only {
                notes.push("read-only");
            }
            if field.required {
                notes.push("required");
            }
            let note = if notes.is_empty() {
                String::new()
            } else {
                format!(" [{}]", notes.join(", "))
            };
            let value = field
                .value
                .as_deref()
                .map(|value| format!(" = {value:?}"))
                .unwrap_or_default();
            let options = if field.options.is_empty() {
                String::new()
            } else {
                format!(" options=[{}]", field.options.join(", "))
            };
            let rich = field
                .rich_text
                .as_deref()
                .map(|markup| {
                    format!(
                        " rich={:?}",
                        torcular_content::forms::rich_text_plain(markup)
                    )
                })
                .unwrap_or_default();
            println!(
                "{} ({}){value}{options}{rich}{note}",
                field.name,
                field.field_type.as_str()
            );
        }
    }
    ExitCode::SUCCESS
}

/// Dumps the Tagged PDF structure tree (plain text or JSON).
fn show_manifest(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular manifest: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular manifest: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let manifest = match document.manifest() {
        Ok(manifest) => manifest,
        Err(err) => {
            eprintln!("torcular manifest: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    if args.iter().any(|arg| arg == "--json") {
        let pages = manifest
            .pages
            .iter()
            .map(|page| {
                serde_json::json!({
                    "index": page.index,
                    "contentSha256": page.content_sha256,
                })
            })
            .collect::<Vec<_>>();
        let json = serde_json::json!({
            "rootSha256": manifest.root_sha256,
            "fileSha256": manifest.file_sha256,
            "bytes": manifest.bytes,
            "version": manifest.version,
            "pages": pages,
        });
        return match print_json_pretty(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("torcular manifest: JSON: {err}");
                ExitCode::from(1)
            }
        };
    }
    println!("root {}", manifest.root_sha256);
    println!(
        "file {} ({} bytes, PDF {})",
        manifest.file_sha256, manifest.bytes, manifest.version
    );
    for page in &manifest.pages {
        println!("page {} {}", page.index, page.content_sha256);
    }
    ExitCode::SUCCESS
}

fn show_annotate(path: &str, args: &[String]) -> ExitCode {
    let Some(spec_path) = flag_value(args, "--json") else {
        eprintln!("torcular annotate: --json SPEC is required");
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular annotate: --out PDF is required");
        return ExitCode::from(2);
    };
    let spec_text = match std::fs::read_to_string(spec_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let spec: serde_json::Value = match serde_json::from_str(&spec_text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular annotate: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let written = torcular_write::annotation::write_with_edit(&file, incremental, |document| {
        apply_annotation_spec(document, &spec)
    });
    match written {
        Ok(bytes) => match std::fs::write(output, bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular annotate: {output}: {error}");
                ExitCode::from(1)
            }
        },
        Err(error) => {
            eprintln!("torcular annotate: {error}");
            ExitCode::from(1)
        }
    }
}

fn json_rect(value: &serde_json::Value) -> Result<[f32; 4], String> {
    let array = value.as_array().ok_or("rect must be an array")?;
    if array.len() != 4 {
        return Err("rect must have four numbers".to_string());
    }
    let mut rect = [0.0f32; 4];
    for (slot, item) in rect.iter_mut().zip(array) {
        *slot = item.as_f64().ok_or("rect values must be numbers")? as f32;
    }
    Ok(rect)
}

fn json_colour(value: Option<&serde_json::Value>) -> [f32; 3] {
    let mut colour = [0.0f32; 3];
    if let Some(array) = value.and_then(|value| value.as_array()) {
        for (slot, item) in colour.iter_mut().zip(array) {
            *slot = item.as_f64().unwrap_or(0.0) as f32;
        }
    }
    colour
}

fn apply_annotation_spec(
    document: &mut torcular_syntax::Document,
    spec: &serde_json::Value,
) -> Result<(), String> {
    let entries = spec
        .get("annotations")
        .and_then(|value| value.as_array())
        .or_else(|| spec.as_array().filter(|_| spec.get("edits").is_none()))
        .cloned()
        .unwrap_or_default();
    for entry in &entries {
        let kind = entry
            .get("type")
            .and_then(|value| value.as_str())
            .ok_or("annotation needs a type")?;
        let page = entry.get("page").and_then(|value| value.as_u64()).unwrap_or(1) as u32;
        let rect = match entry.get("rect") {
            Some(value) => Some(json_rect(value)?),
            None => None,
        };
        match kind {
            "ink" => {
                let rect = rect.ok_or("ink needs a rect")?;
                let strokes = entry
                    .get("strokes")
                    .and_then(|value| value.as_array())
                    .ok_or("ink needs strokes")?
                    .iter()
                    .map(|stroke| {
                        stroke
                            .as_array()
                            .ok_or("stroke must be an array")?
                            .iter()
                            .map(|point| {
                                let point = point.as_array().ok_or("point must be an array")?;
                                if point.len() != 2 {
                                    return Err("point needs x and y".to_string());
                                }
                                Ok([
                                    point[0].as_f64().unwrap_or(0.0) as f32,
                                    point[1].as_f64().unwrap_or(0.0) as f32,
                                ])
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let spec = torcular_write::annotation::InkAnnotation {
                    page,
                    rect,
                    strokes,
                    color: json_colour(entry.get("color")),
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.5) as f32,
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                };
                torcular_write::annotation::create_ink_annotation(document, &spec)?;
            }
            "caret" => {
                let rect = rect.ok_or("caret needs a rect")?;
                let spec = torcular_write::annotation::CaretAnnotation {
                    page,
                    rect,
                    color: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_caret_annotation(document, &spec)?;
            }
            "stamp" => {
                let rect = rect.ok_or("stamp needs a rect")?;
                let name = entry
                    .get("name")
                    .and_then(|value| value.as_str())
                    .ok_or("stamp needs a name")?;
                let appearance = entry
                    .get("appearance")
                    .and_then(|value| value.as_str())
                    .ok_or("stamp needs appearance content")?;
                let spec = torcular_write::annotation::StampAnnotation {
                    page,
                    rect,
                    name: name.to_string(),
                    appearance: appearance.as_bytes().to_vec(),
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_stamp_annotation(document, &spec)?;
            }
            "textstamp" => {
                let rect = rect.ok_or("textstamp needs a rect")?;
                let spec = torcular_write::annotation::TextStampAnnotation {
                    page,
                    rect,
                    name: entry
                        .get("name")
                        .and_then(|value| value.as_str())
                        .unwrap_or("Draft")
                        .to_string(),
                    text: entry
                        .get("text")
                        .and_then(|value| value.as_str())
                        .ok_or("textstamp needs text")?
                        .to_string(),
                    color: json_colour(entry.get("color")),
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(2.0) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_text_stamp_annotation(document, &spec)?;
            }
            "highlight" => {
                let rects = entry
                    .get("rects")
                    .and_then(|value| value.as_array())
                    .ok_or("highlight needs rects")?
                    .iter()
                    .map(json_rect)
                    .collect::<Result<Vec<_>, String>>()?;
                let spec = torcular_write::annotation::HighlightAnnotation {
                    page,
                    rects,
                    color: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(0.4) as f32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annotation::create_highlight_annotation(document, &spec)?;
            }
            "text" | "note" | "underline" | "strikeout" | "squiggly" | "square" | "circle"
            | "line" | "polygon" | "polyline" => {
                let subtype = match kind {
                    "text" | "note" => torcular_write::annot_model::AnnotSubtype::Text,
                    "underline" => torcular_write::annot_model::AnnotSubtype::Underline,
                    "strikeout" => torcular_write::annot_model::AnnotSubtype::StrikeOut,
                    "squiggly" => torcular_write::annot_model::AnnotSubtype::Squiggly,
                    "square" => torcular_write::annot_model::AnnotSubtype::Square,
                    "circle" => torcular_write::annot_model::AnnotSubtype::Circle,
                    "line" => torcular_write::annot_model::AnnotSubtype::Line,
                    "polygon" => torcular_write::annot_model::AnnotSubtype::Polygon,
                    _ => torcular_write::annot_model::AnnotSubtype::PolyLine,
                };
                let rect = rect.ok_or("annotation needs a rect")?;
                let rects = entry
                    .get("rects")
                    .and_then(|value| value.as_array())
                    .map(|array| {
                        array
                            .iter()
                            .map(json_rect)
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                let points = entry
                    .get("points")
                    .or_else(|| entry.get("vertices"))
                    .and_then(|value| value.as_array())
                    .map(|array| {
                        array
                            .iter()
                            .map(|point| {
                                let point = point.as_array().ok_or("point must be an array")?;
                                if point.len() != 2 {
                                    return Err("point needs x and y".to_string());
                                }
                                Ok([
                                    point[0].as_f64().unwrap_or(0.0) as f32,
                                    point[1].as_f64().unwrap_or(0.0) as f32,
                                ])
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                let line = entry.get("line").and_then(|value| {
                    value
                        .as_array()
                        .filter(|array| array.len() == 4)
                        .map(|array| {
                            let mut line = [0.0f32; 4];
                            for (slot, item) in line.iter_mut().zip(array) {
                                *slot = item.as_f64().unwrap_or(0.0) as f32;
                            }
                            line
                        })
                });
                let line = line.or_else(|| {
                    (points.len() >= 2).then(|| {
                        [
                            points[0][0], points[0][1], points[1][0], points[1][1],
                        ]
                    })
                });
                let line_endings = entry.get("lineEndings").and_then(|value| {
                    let array = value.as_array()?;
                    (array.len() == 2).then(|| {
                        [
                            array[0].as_str().unwrap_or("None").to_string(),
                            array[1].as_str().unwrap_or("None").to_string(),
                        ]
                    })
                });
                let spec = torcular_write::annot_model::NewAnnotation {
                    page,
                    subtype,
                    rect,
                    rects,
                    vertices: points,
                    strokes: Vec::new(),
                    line,
                    line_endings,
                    colour: json_colour(entry.get("color")),
                    opacity: entry
                        .get("opacity")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    border_width: entry
                        .get("width")
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0) as f32,
                    border_style: entry
                        .get("style")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    flags: entry
                        .get("flags")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(4) as u32,
                    contents: entry
                        .get("contents")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    author: entry
                        .get("author")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    uri: entry
                        .get("uri")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    name: entry
                        .get("name")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                };
                torcular_write::annot_model::create_annotation(document, &spec)
                    .map_err(|error| error.to_string())?;
            }
            other => return Err(format!("unknown annotation type {other}")),
        }
    }
    // `--edit` applies AnnotEdit to existing annotations.  The schema is
    // additive: an `edits` array addresses each annotation by object id.
    if let Some(edits) = spec.get("edits").and_then(|value| value.as_array()) {
        for entry in edits {
            let id = entry
                .get("id")
                .and_then(|value| value.as_array())
                .ok_or("edit needs an id [object, generation]")?;
            if id.len() != 2 {
                return Err("edit id needs object and generation".to_string());
            }
            let annot_id = (
                id[0].as_u64().ok_or("id object must be a number")? as u32,
                id[1].as_u64().ok_or("id generation must be a number")? as u16,
            );
            let edit = torcular_write::annot_model::AnnotEdit {
                colour: entry.get("color").map(|value| json_colour(Some(value))),
                opacity: entry
                    .get("opacity")
                    .and_then(|value| value.as_f64())
                    .map(|value| value as f32),
                border_width: entry
                    .get("width")
                    .and_then(|value| value.as_f64())
                    .map(|value| value as f32),
                border_style: entry
                    .get("style")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                flags: entry
                    .get("flags")
                    .and_then(|value| value.as_u64())
                    .map(|value| value as u32),
                contents: entry
                    .get("contents")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                rect: entry.get("rect").map(json_rect).transpose()?,
                regenerate_appearance: entry
                    .get("regenerateAppearance")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
            };
            torcular_write::annot_model::update_annotation(document, annot_id, edit)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn show_a11y(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular a11y: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular a11y: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let report = match document.a11y() {
        Ok(report) => report,
        Err(err) => {
            eprintln!("torcular a11y: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(report) = report else {
        eprintln!("torcular a11y: {path}: document has no /StructTreeRoot");
        return ExitCode::from(1);
    };
    if args.iter().any(|arg| arg == "--json") {
        let nodes = report
            .nodes
            .iter()
            .map(a11y_node_json)
            .collect::<Vec<_>>();
        let json = serde_json::json!({
            "language": report.language,
            "figuresWithoutAlt": report.figures_without_alt,
            "nodes": nodes,
        });
        return match print_json_pretty(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("torcular a11y: JSON: {err}");
                ExitCode::from(1)
            }
        };
    }
    if let Some(language) = &report.language {
        println!("lang: {language}");
    }
    if report.figures_without_alt > 0 {
        println!("figures without alt: {}", report.figures_without_alt);
    }
    for node in &report.nodes {
        print_a11y_node(node, 0);
    }
    ExitCode::SUCCESS
}

fn a11y_node_json(node: &torcular_content::a11y::A11yNode) -> serde_json::Value {
    serde_json::json!({
        "role": node.role,
        "alt": node.alt,
        "actualText": node.actual_text,
        "title": node.title,
        "lang": node.lang,
        "page": node.page,
        "mcid": node.mcid,
        "kids": node.kids.iter().map(a11y_node_json).collect::<Vec<_>>(),
    })
}

fn print_a11y_node(node: &torcular_content::a11y::A11yNode, depth: usize) {
    let mut line = format!("{}{}", "  ".repeat(depth), node.role);
    if let Some(page) = node.page {
        line.push_str(&format!(" @page {page}"));
    }
    if let Some(mcid) = node.mcid {
        line.push_str(&format!(" mcid {mcid}"));
    }
    if let Some(text) = node.text_alternative() {
        line.push_str(&format!(" alt: {text}"));
    }
    println!("{line}");
    for kid in &node.kids {
        print_a11y_node(kid, depth + 1);
    }
}

fn show_structure(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular structure: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular structure: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let Some(tree) = torcular_content::structure::document_structure(&document) else {
        eprintln!("torcular structure: {path}: document has no /StructTreeRoot");
        return ExitCode::from(1);
    };
    let page_filter = flag_value(args, "--page").and_then(|value| value.parse::<u32>().ok());
    let page_id = page_filter.and_then(|page| {
        torcular_content::document_info(&document)
            .ok()?
            .pages
            .into_iter()
            .find(|candidate| candidate.index == page)
            .map(|candidate| candidate.object_id)
    });
    let as_json = args.iter().any(|arg| arg == "--json");
    let _ = page_filter;

    fn element_json(element: &torcular_content::structure::StructureElement) -> serde_json::Value {
        serde_json::json!({
            "type": element.structure_type,
            "title": element.title,
            "lang": element.language,
            "alt": element.alt_text,
            "actual_text": element.actual_text,
            "page": element.page.map(|id| id.0),
            "mcid": element.mcid,
            "kids": element.kids.iter().map(|kid| match kid {
                torcular_content::structure::StructureKid::Element(element) => element_json(element),
                torcular_content::structure::StructureKid::MarkedContent { page, mcid } => {
                    serde_json::json!({"marked_content": {"page": page.map(|id| id.0), "mcid": mcid}})
                }
                torcular_content::structure::StructureKid::ObjectReference { page, object } => {
                    serde_json::json!({"object_reference": {"page": page.map(|id| id.0), "object": object.0}})
                }
            }).collect::<Vec<_>>(),
        })
    }

    fn element_text(element: &torcular_content::structure::StructureElement, depth: usize) {
        let indent = "  ".repeat(depth);
        let mut notes = Vec::new();
        if let Some(mcid) = element.mcid {
            match element.page {
                Some(id) => notes.push(format!("mcid {mcid} @ page obj {}/{}", id.0, id.1)),
                None => notes.push(format!("mcid {mcid}")),
            }
        }
        if let Some(title) = &element.title {
            notes.push(format!("title {title:?}"));
        }
        if let Some(alt) = &element.alt_text {
            notes.push(format!("alt {alt:?}"));
        }
        if let Some(actual) = &element.actual_text {
            notes.push(format!("actual {actual:?}"));
        }
        if let Some(lang) = &element.language {
            notes.push(format!("lang {lang}"));
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!(" — {}", notes.join(", "))
        };
        println!("{}{}{}", indent, element.structure_type, notes);
        for kid in &element.kids {
            match kid {
                torcular_content::structure::StructureKid::Element(element) => {
                    element_text(element, depth + 1);
                }
                torcular_content::structure::StructureKid::MarkedContent { page, mcid } => {
                    let at = page
                        .map(|id| format!("page obj {}/{}", id.0, id.1))
                        .unwrap_or_else(|| "unknown page".to_string());
                    println!("{}  [content mcid {mcid} @ {at}]", "  ".repeat(depth));
                }
                torcular_content::structure::StructureKid::ObjectReference { object, .. } => {
                    println!("{}  [object {}]", "  ".repeat(depth), object.0);
                }
            }
        }
    }

    if as_json {
        let kids = tree
            .kids
            .iter()
            .map(|kid| match kid {
                torcular_content::structure::StructureKid::Element(element) => element_json(element),
                torcular_content::structure::StructureKid::MarkedContent { page, mcid } => {
                    serde_json::json!({"marked_content": {"page": page.map(|id| id.0), "mcid": mcid}})
                }
                torcular_content::structure::StructureKid::ObjectReference { page, object } => {
                    serde_json::json!({"object_reference": {"page": page.map(|id| id.0), "object": object.0}})
                }
            })
            .collect::<Vec<_>>();
        let payload = serde_json::json!({
            "role_map": tree.role_map,
            "parent_tree_keys": tree.parent_tree.keys().cloned().collect::<Vec<_>>(),
            "kids": kids,
        });
        match serde_json::to_string_pretty(&payload) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular structure: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for kid in &tree.kids {
            match kid {
                torcular_content::structure::StructureKid::Element(element) => {
                    element_text(element, 0);
                }
                torcular_content::structure::StructureKid::MarkedContent { page, mcid } => {
                    let at = page
                        .map(|id| format!("page obj {}/{}", id.0, id.1))
                        .unwrap_or_else(|| "unknown page".to_string());
                    println!("[content mcid {mcid} @ {at}]");
                }
                torcular_content::structure::StructureKid::ObjectReference { object, .. } => {
                    println!("[object {}]", object.0);
                }
            }
        }
    }
    let _ = page_id;
    ExitCode::SUCCESS
}

fn show_attachments(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular attachments: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular attachments: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let attachments = torcular_content::document_attachments(&document);
    if let Some(dir) = flag_value(args, "--save") {
        let dir = std::path::Path::new(dir);
        if let Err(err) = std::fs::create_dir_all(dir) {
            eprintln!("torcular attachments: {}: {err}", dir.display());
            return ExitCode::from(1);
        }
        for attachment in &attachments {
            let Some(stream_id) = attachment.stream else {
                continue;
            };
            let Ok(stream) = document.get_object(stream_id).and_then(Object::as_stream) else {
                continue;
            };
            let Ok(data) = stream.get_plain_content() else {
                continue;
            };
            let name = attachment.name.replace(['/', '\\'], "_");
            let target = dir.join(name);
            if let Err(err) = std::fs::write(&target, &data) {
                eprintln!("torcular attachments: {}: {err}", target.display());
                return ExitCode::from(1);
            }
            println!("saved {}", target.display());
        }
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--json") {
        let records = attachments
            .iter()
            .map(|attachment| {
                serde_json::json!({
                    "name": attachment.name,
                    "description": attachment.description,
                    "mime_type": attachment.mime_type,
                    "size": attachment.size,
                    "modification_date": attachment.modification_date,
                })
            })
            .collect::<Vec<_>>();
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular attachments: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for attachment in &attachments {
            let mut notes: Vec<String> = Vec::new();
            if let Some(mime) = &attachment.mime_type {
                notes.push(mime.clone());
            }
            if let Some(size) = attachment.size {
                notes.push(format!("{size} bytes"));
            }
            if let Some(date) = &attachment.modification_date {
                notes.push(date.clone());
            }
            let suffix = if notes.is_empty() {
                String::new()
            } else {
                format!(" [{}]", notes.join(", "))
            };
            println!("{}{}", attachment.name, suffix);
        }
    }
    ExitCode::SUCCESS
}

fn redact_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular redact <in> --out OUT.pdf [--annotations] \
             [--region PAGE:LEFT,BOTTOM,RIGHT,TOP ...] [--fill R,G,B] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular redact: --out PDF is required");
        return ExitCode::from(2);
    };
    let from_annotations = args.iter().any(|arg| arg == "--annotations");
    let region_specs = flag_values(args, "--region");
    if !from_annotations && region_specs.is_empty() {
        eprintln!("torcular redact: pass --annotations or at least one --region");
        return ExitCode::from(2);
    }

    let mut plan = torcular_write::redact::RedactionPlan {
        from_annotations,
        ..torcular_write::redact::RedactionPlan::default()
    };
    if let Some(fill) = flag_value(args, "--fill") {
        let parts: Vec<&str> = fill.split(',').collect();
        if parts.len() != 3 {
            eprintln!("torcular redact: --fill expects R,G,B");
            return ExitCode::from(2);
        }
        let mut rgb = [0.0f64; 3];
        for (index, part) in parts.iter().enumerate() {
            match part.trim().parse::<f64>() {
                Ok(value) => rgb[index] = value,
                Err(_) => {
                    eprintln!("torcular redact: bad --fill component {part:?}");
                    return ExitCode::from(2);
                }
            }
        }
        plan.fill = rgb;
    }
    for spec in region_specs {
        match parse_redaction_region(spec) {
            Some(region) => plan.regions.push(region),
            None => {
                eprintln!(
                    "torcular redact: bad --region {spec:?} (want PAGE:LEFT,BOTTOM,RIGHT,TOP)"
                );
                return ExitCode::from(2);
            }
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let (output, report) = match document.redact(&plan) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &output) {
        eprintln!("torcular redact: {output_path}: {error}");
        return ExitCode::from(2);
    }
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({
            "pages_touched": report.pages_touched,
            "operations_removed": report.operations_removed,
            "annotations_removed": report.annotations_removed,
            "objects_removed": report.objects_removed,
            "saved_incrementally": report.saved_incrementally,
        });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular redact: JSON: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!(
            "pages: {}  operations: {}  annotations: {}  objects: {}  save: {}",
            report.pages_touched,
            report.operations_removed,
            report.annotations_removed,
            report.objects_removed,
            if report.saved_incrementally { "incremental" } else { "full" }
        );
    }
    ExitCode::SUCCESS
}

fn parse_redaction_region(spec: &str) -> Option<torcular_write::redact::RedactionRegion> {
    let (page, box_) = spec.split_once(':')?;
    let page = page.trim().parse::<u32>().ok()?;
    let values: Vec<f64> = box_
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if values.len() != 4 {
        return None;
    }
    Some(torcular_write::redact::RedactionRegion {
        page,
        rect: [values[0], values[1], values[2], values[3]],
    })
}

fn metadata_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular metadata <file> [--json]\n       \
             torcular metadata <file> --set Key=Value ... --out out.pdf\n       \
             torcular metadata <file> --set-xmp packet.xml --out out.pdf\n       \
             torcular metadata <file> --sync-xmp --out out.pdf"
        );
        return ExitCode::from(2);
    };
    let sets = flag_values(args, "--set");
    let set_xmp_path = flag_value(args, "--set-xmp");
    let sync = args.iter().any(|arg| arg == "--sync-xmp");
    let out = flag_value(args, "--out");
    let json = args.iter().any(|arg| arg == "--json");
    let writing = !sets.is_empty() || set_xmp_path.is_some() || sync;

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);

    if !writing {
        let document = match open_document(&file, args) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        let metadata = torcular_content::document_metadata(&document);
        let xmp = torcular_content::xmp_packet(&document);
        if json {
            let record = serde_json::json!({
                "title": metadata.title,
                "author": metadata.author,
                "subject": metadata.subject,
                "keywords": metadata.keywords,
                "creator": metadata.creator,
                "producer": metadata.producer,
                "creation_date": metadata.creation_date,
                "modification_date": metadata.modification_date,
                "custom": metadata.custom,
                "xmp": xmp,
            });
            match serde_json::to_string_pretty(&record) {
                Ok(text) => println!("{text}"),
                Err(error) => {
                    eprintln!("torcular metadata: JSON: {error}");
                    return ExitCode::from(2);
                }
            }
        } else {
            let mut lines: Vec<String> = Vec::new();
            let fields = [
                ("title", &metadata.title),
                ("author", &metadata.author),
                ("subject", &metadata.subject),
                ("keywords", &metadata.keywords),
                ("creator", &metadata.creator),
                ("producer", &metadata.producer),
                ("creation_date", &metadata.creation_date),
                ("modification_date", &metadata.modification_date),
            ];
            for (name, value) in fields {
                if let Some(value) = value {
                    lines.push(format!("{name}: {value}"));
                }
            }
            for (name, value) in &metadata.custom {
                lines.push(format!("custom:{name}: {value}"));
            }
            if let Some(packet) = &xmp {
                lines.push(format!("xmp: {} bytes", packet.len()));
            }
            for line in lines {
                println!("{line}");
            }
        }
        return ExitCode::SUCCESS;
    }

    let Some(out) = out else {
        eprintln!("torcular metadata: --out PDF is required when writing");
        return ExitCode::from(2);
    };
    let mut edits = torcular_write::metadata::InfoEdits::default();
    for spec in &sets {
        let Some((key, value)) = spec.split_once('=') else {
            eprintln!("torcular metadata: --set expects Key=Value, got {spec:?}");
            return ExitCode::from(2);
        };
        match key {
            "Title" => edits.title = Some(value.to_string()),
            "Author" => edits.author = Some(value.to_string()),
            "Subject" => edits.subject = Some(value.to_string()),
            "Keywords" => edits.keywords = Some(value.to_string()),
            "Creator" => edits.creator = Some(value.to_string()),
            "Producer" => edits.producer = Some(value.to_string()),
            "CreationDate" => edits.creation_date = Some(value.to_string()),
            "ModDate" | "ModificationDate" => edits.modification_date = Some(value.to_string()),
            _ => {
                edits.custom.insert(key.to_string(), value.to_string());
            }
        }
    }
    let xmp_text = match set_xmp_path {
        Some(packet_path) => match std::fs::read_to_string(packet_path) {
            Ok(text) => Some(text),
            Err(error) => {
                eprintln!("torcular metadata: {packet_path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let document = match torcular_engine::Document::open(file.bytes.clone()) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let written = document.apply_metadata(&torcular_engine::MetadataEdit {
        info: &edits,
        xmp: xmp_text.as_deref(),
        sync_xmp: sync,
    });
    match written {
        Ok(bytes) => match std::fs::write(out, bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular metadata: {out}: {error}");
                ExitCode::from(2)
            }
        },
        Err(error) => {
            eprintln!("torcular metadata: {error}");
            ExitCode::from(2)
        }
    }
}

fn points(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}

/// Three-decimal rounding for the region ratios in JSON output.

/// Region information for one translation unit: the dominant class, whether
/// the text sits on a non-background graphic, and the per-kind overlaps.
fn region_summary(
    regions: &torcular_content::PageRegions,
    bbox: &torcular_layout::Rect,
) -> serde_json::Value {
    let (left, bottom, right, top) = (
        points(bbox.left),
        points(bbox.bottom),
        points(bbox.right),
        points(bbox.top),
    );
    let mut by_kind: std::collections::BTreeMap<&'static str, (f64, f64, bool)> =
        std::collections::BTreeMap::new();
    for line in &regions.text_lines {
        let (line_left, line_bottom, line_right, line_top) = (
            points(line.bbox.left),
            points(line.bbox.bottom),
            points(line.bbox.right),
            points(line.bbox.top),
        );
        if right.min(line_right) - left.max(line_left) <= 0.0
            || top.min(line_top) - bottom.max(line_bottom) <= 0.0
        {
            continue;
        }
        for overlap in &line.overlaps {
            let entry =
                by_kind
                    .entry(overlap.kind.as_str())
                    .or_insert((0.0, 0.0, overlap.background));
            entry.0 = entry.0.max(overlap.ratio);
            entry.1 = entry.1.max(overlap.page_ratio);
            entry.2 = overlap.background;
        }
    }
    let mut overlaps: Vec<(&'static str, f64, f64, bool)> = by_kind
        .into_iter()
        .map(|(kind, (ratio, page_ratio, background))| (kind, ratio, page_ratio, background))
        .collect();
    overlaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    overlaps.truncate(4);
    let dominant = overlaps
        .iter()
        .find(|(_, ratio, _, background)| !background && *ratio >= 0.5);
    let over_graphic = dominant.is_some();
    let kind = dominant.map(|(kind, _, _, _)| *kind).unwrap_or("text");
    serde_json::json!({
        "kind": kind,
        "over_graphic": over_graphic,
        "overlaps": overlaps
            .iter()
            .map(|(kind, ratio, page_ratio, background)| serde_json::json!({
                "kind": kind,
                "ratio": round3(*ratio),
                "page_ratio": round3(*page_ratio),
                "background": background,
            }))
            .collect::<Vec<_>>(),
    })
}

/// One page's regions in the report: the same boxes `torcular layout regions`
/// prints, plus the line/over-graphic counts.
fn region_page_json(regions: &torcular_content::PageRegions) -> serde_json::Value {
    serde_json::json!({
        "page": regions.page,
        "text_lines": regions.text_lines.len(),
        "over_graphic_lines": regions
            .text_lines
            .iter()
            .filter(|line| line.over_graphic().is_some())
            .count(),
        "regions": regions
            .regions
            .iter()
            .map(|region| serde_json::json!({
                "kind": region.kind.as_str(),
                "bbox": [
                    points(region.bbox.left),
                    points(region.bbox.bottom),
                    points(region.bbox.right),
                    points(region.bbox.top),
                ],
                "ops": region.ops,
                "page_ratio": round3(region.page_ratio),
            }))
            .collect::<Vec<_>>(),
    })
}

/// The rectangles the surgical strip actually used, per page: the source line
/// boxes of the translated units.  QA masks these out when diffing pixels.
fn selection_json(
    selection: &std::collections::BTreeMap<u32, Vec<torcular_layout::Rect>>,
) -> serde_json::Value {
    let pages: Vec<_> = selection
        .iter()
        .map(|(page, boxes)| {
            serde_json::json!({
                "page": page,
                "boxes": boxes
                    .iter()
                    .map(|rect| [
                        points(rect.left),
                        points(rect.bottom),
                        points(rect.right),
                        points(rect.top),
                    ])
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::json!({ "pages": pages })
}

/// The strip rectangle for one source line.  A line box can be degenerate
/// (a single glyph with no ink box, or a Type 3 run): the baseline and font
/// size still say where the line is, so the box is grown to at least the em
/// box a translation would occupy.
fn line_selection_box(
    layout: &torcular_layout::LayoutPage,
    line: &torcular_layout::Line,
) -> torcular_layout::Rect {
    let run = layout.line_runs(line).first();
    let size = run.map_or(0.0, |run| run.font_size as f64 / 1_000_000.0);
    selection_box(line.bbox, line.baseline as f64 / 1_000_000.0, size)
}

/// Only a degenerate box needs help: an exact line box is already the tight
/// glyph union, and inflating it would claim neighbouring lines on a dense
/// page.
fn selection_box(
    bbox: torcular_layout::Rect,
    baseline_pt: f64,
    size_pt: f64,
) -> torcular_layout::Rect {
    let mut left = bbox.left;
    let mut bottom = bbox.bottom;
    let mut right = bbox.right;
    let mut top = bbox.top;
    let height = (top - bottom) as f64 / 1_000_000.0;
    if height < 1.0 && size_pt > 0.0 {
        let em_bottom = ((baseline_pt - size_pt * 0.25) * 1_000_000.0) as i64;
        let em_top = ((baseline_pt + size_pt * 0.95) * 1_000_000.0) as i64;
        bottom = bottom.min(em_bottom);
        top = top.max(em_top);
    }
    if right <= left {
        right = left + 1;
    }
    if top <= bottom {
        top = bottom + 1;
    }
    torcular_layout::Rect::new(left, bottom, right, top)
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Reads static XFA packets and dataset values (R7 read-only slice).
fn show_xfa(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular xfa: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular xfa: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let form = match torcular_xfa::XfaForm::from_document(&document) {
        Ok(Some(form)) => form,
        Ok(None) => {
            eprintln!("torcular xfa: {path}: document has no /XFA");
            return ExitCode::from(1);
        }
        Err(err) => {
            eprintln!("torcular xfa: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let kind = match form.kind() {
        torcular_xfa::XfaKind::Static => "static",
        torcular_xfa::XfaKind::Dynamic => "dynamic",
        torcular_xfa::XfaKind::Unknown => "unknown",
    };
    let requested = flag_value(args, "--packet");
    let packets = form
        .packets()
        .iter()
        .filter(|packet| {
            requested
                .map(|name| packet.name.eq_ignore_ascii_case(name))
                .unwrap_or(true)
        })
        .collect::<Vec<_>>();
    if requested.is_some() && packets.is_empty() {
        eprintln!(
            "torcular xfa: {path}: no packet named {:?} (have: {})",
            requested.unwrap_or_default(),
            form.packet_names().collect::<Vec<_>>().join(", ")
        );
        return ExitCode::from(1);
    }
    let values = form.field_values();
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({
            "kind": kind,
            "packets": packets
                .iter()
                .map(|packet| serde_json::json!({
                    "name": packet.name,
                    "bytes": packet.data.len(),
                }))
                .collect::<Vec<_>>(),
            "values": values
                .iter()
                .map(|value| serde_json::json!({
                    "path": value.path,
                    "value": value.value,
                }))
                .collect::<Vec<_>>(),
        });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular xfa: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if requested.is_some() {
        for packet in &packets {
            println!("{}", packet.data);
        }
    } else {
        println!(
            "XFA packets ({kind}): {}",
            form.packet_names().collect::<Vec<_>>().join(", ")
        );
        for packet in &packets {
            println!("  {} ({} bytes)", packet.name, packet.data.len());
        }
        if !values.is_empty() {
            println!("static data:");
            for value in &values {
                println!("  {} = {:?}", value.path, value.value);
            }
        }
    }
    ExitCode::SUCCESS
}

/// Lists `/AA` field scripts, and optionally runs one through a provider.
fn show_js(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular js: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    let document = match open_document(&file, args) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular js: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    drop(file);
    let fields = torcular_content::document_form_fields(&document);

    if args.iter().any(|arg| arg == "--actions") {
        let actions = torcular_content::document_actions(&document);
        if actions.is_empty() {
            eprintln!("torcular js: {path}: no document or page actions");
            return ExitCode::from(1);
        }
        if args.iter().any(|arg| arg == "--json") {
            let pages = actions
                .pages
                .iter()
                .map(|(number, page)| {
                    (
                        number.to_string(),
                        serde_json::json!({ "open": page.open, "close": page.close }),
                    )
                })
                .collect::<serde_json::Map<_, _>>();
            let json = serde_json::json!({
                "open": actions.open,
                "events": actions.events,
                "pages": pages,
            });
            return match print_json_pretty(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("torcular js: JSON: {err}");
                    ExitCode::from(1)
                }
            };
        }
        if let Some(script) = &actions.open {
            println!("open: {script}");
        }
        for (event, script) in &actions.events {
            println!("{event}: {script}");
        }
        for (number, page) in &actions.pages {
            if let Some(script) = &page.open {
                println!("page {number} open: {script}");
            }
            if let Some(script) = &page.close {
                println!("page {number} close: {script}");
            }
        }
        return ExitCode::SUCCESS;
    }

    if flag_value(args, "--run") == Some("open") {
        let Some(script) = torcular_content::document_actions(&document).open else {
            eprintln!("torcular js: {path}: no /OpenAction JavaScript");
            return ExitCode::from(1);
        };
        let event = torcular_js::FieldEvent::new("", torcular_js::JsValue::Null);
        #[cfg(feature = "js-qjs")]
        {
            return match torcular_js::qjs::run_once(
                torcular_js::ActionKind::Calculate,
                &event,
                &script,
                &[],
            ) {
                Ok(result) => {
                    if let Some(value) = result.value_string() {
                        println!("open -> {value}");
                    } else {
                        println!("open -> ok");
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("torcular js: open: {error}");
                    ExitCode::from(1)
                }
            };
        }
        #[cfg(not(feature = "js-qjs"))]
        {
            let _ = (event, script);
            eprintln!("torcular js: built without js-qjs; use --actions to list scripts");
            return ExitCode::from(1);
        }
    }

    if let Some(name) = flag_value(args, "--field") {
        let Some(action) = flag_value(args, "--run") else {
            eprintln!("torcular js: --field needs --run");
            return ExitCode::from(2);
        };
        let kind = match action {
            "calculate" => torcular_js::ActionKind::Calculate,
            "format" => torcular_js::ActionKind::Format,
            "validate" => torcular_js::ActionKind::Validate,
            "keystroke" => torcular_js::ActionKind::Keystroke,
            other => {
                eprintln!(
                    "torcular js: unknown action {other:?} \
                     (calculate, format, validate, keystroke)"
                );
                return ExitCode::from(2);
            }
        };
        let Some(field) = fields.iter().find(|field| field.name == name) else {
            eprintln!("torcular js: no field named {name:?}");
            return ExitCode::from(1);
        };
        let script = match kind {
            torcular_js::ActionKind::Calculate => field.actions.calculate.as_deref(),
            torcular_js::ActionKind::Format => field.actions.format.as_deref(),
            torcular_js::ActionKind::Validate => field.actions.validate.as_deref(),
            torcular_js::ActionKind::Keystroke => field.actions.keystroke.as_deref(),
        };
        let Some(script) = script else {
            eprintln!(
                "torcular js: field {name:?} has no {} action",
                kind.as_str()
            );
            return ExitCode::from(1);
        };
        #[cfg(feature = "js-qjs")]
        let outcome = {
            let value = field
                .value
                .clone()
                .map(torcular_js::JsValue::String)
                .unwrap_or(torcular_js::JsValue::String(String::new()));
            let event = torcular_js::FieldEvent::new(field.name.clone(), value)
                .with_target(field.name.clone())
                .with_page(field.page.map(|page| page.saturating_sub(1)));
            let entries = fields
                .iter()
                .map(|candidate| {
                    torcular_js::FieldEntry::new(
                        candidate.name.clone(),
                        candidate
                            .value
                            .clone()
                            .map(torcular_js::JsValue::String)
                            .unwrap_or(torcular_js::JsValue::String(String::new())),
                    )
                })
                .collect::<Vec<_>>();
            torcular_js::qjs::run_once(kind, &event, script, &entries)
        };
        #[cfg(not(feature = "js-qjs"))]
        let outcome: Result<torcular_js::ActionResult, torcular_js::JsError> = {
            let _ = script;
            Err(torcular_js::JsError::Unavailable)
        };

        match outcome {
            Ok(result) if kind.produces_value() => {
                println!(
                    "{} {} -> {}",
                    kind.as_str(),
                    field.name,
                    result.value_string().unwrap_or_else(|| "null".to_string())
                );
            }
            Ok(result) => {
                println!(
                    "{} {} -> {}",
                    kind.as_str(),
                    field.name,
                    if result.accepted {
                        "accepted"
                    } else {
                        "rejected"
                    }
                );
            }
            Err(torcular_js::JsError::Unavailable) => {
                eprintln!(
                    "torcular js: no JavaScript engine in this build \
                     (rebuild with --features js-qjs, or host a provider)"
                );
                return ExitCode::from(1);
            }
            Err(err) => {
                eprintln!("torcular js: {err}");
                return ExitCode::from(1);
            }
        }
        return ExitCode::SUCCESS;
    }

    let with_actions = fields
        .iter()
        .filter(|field| !field.actions.is_empty())
        .collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--json") {
        let records = with_actions
            .iter()
            .map(|field| {
                serde_json::json!({
                    "name": field.name,
                    "type": field.field_type.as_str(),
                    "value": field.value,
                    "calculate": field.actions.calculate,
                    "format": field.actions.format,
                    "validate": field.actions.validate,
                    "keystroke": field.actions.keystroke,
                })
            })
            .collect::<Vec<_>>();
        match serde_json::to_string_pretty(&records) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("torcular js: JSON: {err}");
                return ExitCode::from(1);
            }
        }
    } else if with_actions.is_empty() {
        println!("no field JavaScript actions");
    } else {
        for field in with_actions {
            let mut actions = Vec::new();
            if field.actions.calculate.is_some() {
                actions.push("calculate");
            }
            if field.actions.format.is_some() {
                actions.push("format");
            }
            if field.actions.validate.is_some() {
                actions.push("validate");
            }
            if field.actions.keystroke.is_some() {
                actions.push("keystroke");
            }
            println!(
                "{} ({}) [{}]",
                field.name,
                field.field_type.as_str(),
                actions.join(", ")
            );
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn a_degenerate_line_box_grows_to_the_em_box() {
        // A single glyph with no ink box: top == bottom at the baseline.
        let line = torcular_layout::Rect::new(40_000_000, 700_000_000, 60_000_000, 700_000_000);
        let grown = selection_box(line, 700.0, 12.0);
        assert!(grown.top > grown.bottom, "{grown:?}");
        assert_eq!(grown.bottom, 697_000_000);
        assert_eq!(grown.top, 711_400_000);
        assert_eq!(grown.left, 40_000_000);
        assert_eq!(grown.right, 60_000_000);
    }

    #[test]
    fn an_exact_line_box_is_left_alone() {
        let line = torcular_layout::Rect::new(40_000_000, 694_000_000, 60_000_000, 706_000_000);
        assert_eq!(selection_box(line, 700.0, 12.0), line);
    }

    #[test]
    fn a_zero_width_box_still_has_area() {
        let line = torcular_layout::Rect::new(5_000_000, 100_000_000, 5_000_000, 101_000_000);
        let grown = selection_box(line, 100.0, 0.0);
        assert!(grown.right > grown.left);
    }
}
#[cfg(test)]
mod reflow_tests {
    use super::*;

    fn source(x: f64, baseline: f64, bbox: [f64; 4], size: f64) -> ReflowLineInput {
        ReflowLineInput {
            x,
            baseline,
            bbox,
            size,
        }
    }

    fn inside(plan: &ReflowPlan, block: [f64; 4]) {
        let draw = plan.draw.expect("a plan that places text has a draw box");
        assert!(plan.skipped.is_none(), "{:?}", plan.skipped);
        assert!(draw[0] >= block[0] - 1e-6, "left {draw:?} vs {block:?}");
        assert!(draw[1] >= block[1] - 1e-6, "bottom {draw:?} vs {block:?}");
        assert!(draw[2] <= block[2] + 1e-6, "right {draw:?} vs {block:?}");
        assert!(draw[3] <= block[3] + 1e-6, "top {draw:?} vs {block:?}");
    }

    #[test]
    fn horizontal_lines_sit_on_their_own_baselines() {
        // Two source lines far apart: a ladder from the first baseline would
        // step off the bottom of the block.
        let block = [100.0, 660.0, 150.0, 720.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![
            source(100.0, 700.0, [100.0, 694.0, 145.0, 706.0], 12.0),
            source(100.0, 680.0, [100.0, 674.0, 145.0, 686.0], 12.0),
        ];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert_eq!(plan.lines.len(), 2, "{}", plan.size);
        assert!((plan.lines[0].baseline - 700.0).abs() < 1e-6);
        assert!((plan.lines[1].baseline - 680.0).abs() < 1e-6);
        inside(&plan, block);
    }

    #[test]
    fn rotated_lines_do_not_use_the_axis_projection_as_y() {
        // A 90-degree line stores the x projection in the baseline field.
        let bbox = [574.9, 405.0, 584.6, 518.0];
        let (_, baseline) = reflow_anchor(false, 0.0, -581.5, bbox, 10.0);
        assert!(baseline > bbox[1] && baseline < bbox[3], "{baseline}");
        assert!(baseline > 0.0, "no negative y: {baseline}");
    }

    #[test]
    fn a_curved_block_stays_inside_its_box() {
        // Line boxes walking around a curve; the baseline field is not a y.
        let block = [29.6, 276.9, 136.3, 587.6];
        let page = [0.0, 0.0, 612.0, 792.0];
        let anchors = [
            (82.5, 277.0, 90.6, 291.1, -277.9),
            (44.6, 288.3, 59.1, 303.1, -254.1),
            (29.9, 334.8, 44.2, 342.1, 19.8),
            (67.6, 366.1, 75.8, 380.5, 347.8),
        ];
        let sources: Vec<ReflowLineInput> = anchors
            .iter()
            .map(|&(l, b, r, t, raw)| {
                let (x, baseline) = reflow_anchor(false, 0.0, raw, [l, b, r, t], 12.0);
                source(x, baseline, [l, b, r, t], 12.0)
            })
            .collect();
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "curve text here",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        for line in &plan.lines {
            assert!(line.baseline > 0.0, "negative y: {}", line.baseline);
        }
        inside(&plan, block);
    }

    #[test]
    fn a_source_line_at_the_page_bottom_is_clamped() {
        let block = [100.0, 0.0, 300.0, 40.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 2.0, [100.0, -4.0, 200.0, 8.0], 12.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "bottom",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        let draw = plan.draw.expect("draw box");
        assert!(draw[1] >= 0.0, "draw box reaches the page bottom: {draw:?}");
        assert!(plan.lines[0].baseline > 0.0);
        inside(&plan, block);
    }

    #[test]
    fn extra_lines_continue_below_the_last_source_line() {
        let block = [100.0, 600.0, 200.0, 700.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![
            source(100.0, 690.0, [100.0, 684.0, 190.0, 696.0], 12.0),
            source(100.0, 675.0, [100.0, 669.0, 190.0, 681.0], 12.0),
        ];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "one two three four five six seven eight nine ten",
            12.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert!(plan.lines.len() > sources.len(), "{}", plan.lines.len());
        let pitch = f64::from(plan.size) * 1.2;
        for (index, line) in plan.lines.iter().enumerate().skip(sources.len()) {
            let expected = 675.0 - (index - sources.len() + 1) as f64 * pitch;
            assert!(
                (line.baseline - expected).abs() < 1e-6,
                "line {index}: {} vs {expected}",
                line.baseline
            );
        }
        inside(&plan, block);
    }

    #[test]
    fn a_block_too_narrow_to_fit_is_skipped_instead_of_overflowing() {
        let block = [100.0, 100.0, 104.0, 110.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 103.0, [100.0, 100.0, 104.0, 106.0], 20.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "a very long translation",
            20.0,
            block,
            page,
            block,
            &[],
            &sources,
        );
        assert!(plan.skipped.is_some(), "narrow block must not be drawn");
        assert!(plan.draw.is_none());
        assert!(plan.lines.is_empty());
    }

    #[test]
    fn cjk_lines_never_start_with_a_closing_mark() {
        // A long ASCII-free run so the wrapping boundary lands on many
        // different glyphs, including the punctuation.
        let text = "我们正在测试中文段落的自动换行，这一句里有很多逗号，也有很多句号。还要测试括号（包括全角括号）以及引号「测试」是否会在行首出现。";
        let lines = wrap_text(Measure::OFF, None, text, 10.0, 90.0);
        assert!(lines.len() > 1, "{lines:?}");
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            let last = line.chars().last().expect("non-empty line");
            assert!(!is_cjk_closing(first), "line starts with {first:?}: {line}");
            assert!(!is_cjk_opening(last), "line ends with {last:?}: {line}");
        }
    }

    #[test]
    fn a_closing_mark_is_never_orphaned_on_a_line() {
        // Width 15 fits one 10 pt glyph: the naive greedy break would put the
        // comma on its own line.
        let lines = wrap_text(Measure::OFF, None, "一二三，四", 10.0, 15.0);
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            assert!(!is_cjk_closing(first), "orphaned mark: {lines:?}");
        }
        assert!(lines.iter().any(|line| line.contains('，')), "{lines:?}");
    }

    #[test]
    fn a_committed_opening_mark_is_moved_down() {
        let lines = wrap_text(Measure::OFF, None, "一（二", 10.0, 15.0);
        for line in &lines {
            assert!(
                !line.chars().last().is_some_and(is_cjk_opening),
                "opening mark left at line end: {lines:?}"
            );
        }
    }

    #[test]
    fn an_opening_bracket_is_moved_to_the_next_line() {
        let lines = wrap_text(Measure::OFF, None, "一二三四五（六七）", 10.0, 60.0);
        for line in &lines {
            assert!(
                !line.chars().last().is_some_and(is_cjk_opening),
                "line ends with an opening bracket: {line}"
            );
        }
    }

    #[test]
    fn a_number_stays_with_its_unit() {
        let lines = wrap_text(Measure::OFF, None, "宽度 100mm 高度 20%", 10.0, 80.0);
        for line in &lines {
            let first = line.chars().next().expect("non-empty line");
            assert!(
                !first.is_ascii_alphabetic() || line.starts_with("100") || line.starts_with("20"),
                "unit orphaned at line start: {line}"
            );
            assert!(
                !line.ends_with("100"),
                "number orphaned at line end: {line}"
            );
        }
    }

    #[test]
    fn shaped_measurement_is_opt_in() {
        let font: &[u8] =
            include_bytes!("../tests/assets/fonts/LiberationSans-Regular.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "To", 10.0)
            .expect("shaped To");
        let naive = torcular_write::measure_text_width(font, "To", 10.0).expect("naive To");
        assert!(shaped < naive, "{shaped} vs {naive}");
        assert_eq!(Measure::OFF.width(font, "To", 10.0), Some(naive));
        assert_eq!(Measure::ON.width(font, "To", 10.0), Some(shaped));
        // Off is the writer's paint advance: the pair splits at this column.
        let limit = (shaped + naive) / 2.0;
        assert_eq!(
            wrap_text(Measure::OFF, Some(font), "To", 10.0, limit).len(),
            2,
            "default must keep the per-character wrap"
        );
    }

    #[test]
    fn shaped_measurement_keeps_a_kern_pair_together() {
        // Liberation Sans kerns "To"; the per-character sum is wider.  A
        // column between the two widths fits the shaped run but would split
        // the word under byte-at-a-time measurement.
        let font: &[u8] =
            include_bytes!("../tests/assets/fonts/LiberationSans-Regular.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "To", 10.0)
            .expect("shaped To");
        let naive = torcular_write::measure_text_width(font, "To", 10.0).expect("naive To");
        assert!(shaped < naive, "{shaped} vs {naive}");
        let limit = (shaped + naive) / 2.0;
        let lines = wrap_text(Measure::ON, Some(font), "To", 10.0, limit);
        assert_eq!(
            lines,
            vec!["To".to_string()],
            "shaped {shaped} naive {naive} limit {limit}"
        );
    }

    #[test]
    fn shaped_measurement_wraps_arabic_as_a_joined_run() {
        let font: &[u8] =
            include_bytes!("../tests/assets/fonts/noto-arabic-subset.ttf");
        let shaped = torcular_write::shaping::measure_shaped_text_width(font, "السلام", 10.0)
            .expect("shaped arabic");
        let naive = torcular_write::measure_text_width(font, "السلام", 10.0).expect("naive arabic");
        assert!(
            shaped < naive,
            "joined forms must be narrower: {shaped} vs {naive}"
        );
        let limit = (shaped + naive) / 2.0;
        let lines = wrap_text(Measure::ON, Some(font), "السلام", 10.0, limit);
        assert_eq!(lines, vec!["السلام".to_string()], "limit {limit}");
    }

    #[test]
    fn an_unparsable_font_still_wraps() {
        let junk = [0x5au8; 64];
        let lines = wrap_text(Measure::ON, Some(&junk), "hello world", 10.0, 20.0);
        assert!(!lines.is_empty());
        assert_eq!(lines.concat().replace(' ', ""), "helloworld");
    }

    #[test]
    fn growth_is_tried_before_shrinking() {
        // The block is too small for the text at 12 pt, but the page has room
        // on the right; the size must stay 12 pt and the box grows.
        let block = [100.0, 600.0, 150.0, 626.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 610.0, [100.0, 596.0, 150.0, 626.0], 12.0)];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta gamma",
            12.0,
            block,
            page,
            page,
            &[],
            &sources,
        );
        assert_eq!(plan.size, 12.0, "{:?}", plan.skipped);
        assert!(plan.growth.right > 0.0, "growth {:?}", plan.growth);
        assert!(plan.bounds[2] <= page[2] + 1e-6);
    }

    #[test]
    fn growth_stops_at_a_preserved_box() {
        let block = [100.0, 600.0, 150.0, 620.0];
        let page = [0.0, 0.0, 612.0, 792.0];
        let sources = vec![source(100.0, 610.0, [100.0, 596.0, 150.0, 620.0], 12.0)];
        let obstacle = [160.0, 590.0, 300.0, 640.0];
        let plan = plan_reflow(
            Measure::OFF,
            None,
            "alpha beta gamma delta epsilon",
            12.0,
            block,
            page,
            page,
            &[obstacle],
            &sources,
        );
        let draw = plan.draw.expect("draw box");
        assert!(
            !rects_overlap(draw, obstacle),
            "draw {draw:?} overlaps preserved {obstacle:?}"
        );
    }

    #[test]
    fn vertical_rtl_and_rotated_lines_are_unsupported() {
        assert_eq!(unsupported_layout_reason(true, false, 0), Some("vertical"));
        assert_eq!(unsupported_layout_reason(false, true, 0), Some("rtl"));
        assert_eq!(unsupported_layout_reason(false, false, 90), Some("rotated"));
        assert_eq!(
            unsupported_layout_reason(false, false, 180),
            Some("rotated")
        );
        assert_eq!(unsupported_layout_reason(false, false, 0), None);
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    fn rect(left: f64, bottom: f64, right: f64, top: f64) -> torcular_layout::Rect {
        torcular_layout::Rect::new(
            (left * 1_000_000.0).round() as i64,
            (bottom * 1_000_000.0).round() as i64,
            (right * 1_000_000.0).round() as i64,
            (top * 1_000_000.0).round() as i64,
        )
    }

    fn v2(text: &str) -> TranslateMap {
        TranslateMap::parse(text).expect("valid v2 map")
    }

    #[test]
    fn a_flat_object_is_still_v1() {
        let map = TranslateMap::parse(r#"{"alpha":"beta","empty":"  "}"#).expect("flat map");
        assert!(!map.is_v2(), "flat maps must stay on the v1 path");
        assert_eq!(map.segment_count(), 0);
        assert_eq!(map.flat_lookup("alpha"), Some("beta"));
        assert_eq!(map.flat_lookup("empty"), None);
        assert_eq!(map.flat_lookup("missing"), None);
    }

    #[test]
    fn v2_reads_segment_fields() {
        let map = v2(
            r#"{"schema":"torcular.translate-map.v2","pages":[{"page":3,"segments":[
                {"id":"s1","bbox":[10,20,30,40],"source":"one  two","target":"T1",
                 "style":{"size":9.5,"font":"Source Sans"},"continuation":"s0"}]}]}"#,
        );
        assert!(map.is_v2());
        assert_eq!(map.segment_count(), 1);
        let segment = map.segment(0).expect("segment");
        assert_eq!(segment.page, 3);
        assert_eq!(segment.id.as_deref(), Some("s1"));
        assert_eq!(segment.bbox, [10.0, 20.0, 30.0, 40.0]);
        assert_eq!(segment.source, "one  two");
        assert_eq!(segment.target, "T1");
        assert_eq!(segment.style.size, Some(9.5));
        assert_eq!(segment.style.font.as_deref(), Some("Source Sans"));
        assert_eq!(segment.continuation.as_deref(), Some("s0"));
    }

    #[test]
    fn v2_rejects_bad_shapes() {
        assert!(TranslateMap::parse(r#"{"schema":"other","pages":[]}"#).is_err());
        assert!(TranslateMap::parse(r#"{"pages":[{"page":0,"segments":[]}]}"#).is_err());
        assert!(
            TranslateMap::parse(r#"{"pages":[{"page":1,"segments":[{"source":"x"}]}]}"#).is_err()
        );
        assert!(TranslateMap::parse(
            r#"{"pages":[{"page":1,"segments":[{"bbox":[0,0,1,1],"source":"x","target":"y","style":{"size":0}}]}]}"#
        )
        .is_err());
    }

    #[test]
    fn duplicate_sources_match_their_own_bbox() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"top","bbox":[50,700,150,720],"source":"Same","target":"TOP"},
                {"id":"bottom","bbox":[50,100,150,120],"source":"Same","target":"BOTTOM"}]}]}"#);
        let mut used = vec![false; map.segment_count()];
        let top = map
            .match_unit(1, &rect(52.0, 702.0, 148.0, 718.0), "Same", &used)
            .expect("top line");
        used[top] = true;
        assert_eq!(map.segment(top).unwrap().id.as_deref(), Some("top"));
        assert_eq!(map.segment(top).unwrap().target, "TOP");
        let bottom = map
            .match_unit(1, &rect(52.0, 102.0, 148.0, 118.0), "Same", &used)
            .expect("bottom line");
        assert_eq!(map.segment(bottom).unwrap().target, "BOTTOM");
        // A used segment is never handed out twice.
        assert_eq!(
            map.match_unit(1, &rect(52.0, 702.0, 148.0, 718.0), "Same", &[true, true]),
            None
        );
    }

    #[test]
    fn source_matching_normalises_whitespace() {
        let map = v2(
            r#"{"pages":[{"page":1,"segments":[{"id":"s","bbox":[0,0,100,20],
                "source":"alpha   beta","target":"T"}]}]}"#,
        );
        let matched = map.match_unit(1, &rect(0.0, 0.0, 100.0, 20.0), "alpha beta", &[false]);
        assert_eq!(matched, Some(0));
    }

    #[test]
    fn bbox_must_overlap_at_least_half_the_smaller_box() {
        let map = v2(
            r#"{"pages":[{"page":1,"segments":[{"id":"s","bbox":[100,100,200,120],
                "source":"Line","target":"T"}]}]}"#,
        );
        // The segment fully contains the line: ratio 1.0.
        assert!(map
            .match_unit(1, &rect(120.0, 103.0, 180.0, 117.0), "Line", &[false])
            .is_some());
        // Only a sliver of the line is inside the segment.
        assert!(map
            .match_unit(1, &rect(195.0, 100.0, 295.0, 120.0), "Line", &[false])
            .is_none());
        // Same bbox but another page or another source never matches.
        assert!(map
            .match_unit(2, &rect(120.0, 103.0, 180.0, 117.0), "Line", &[false])
            .is_none());
        assert!(map
            .match_unit(1, &rect(120.0, 103.0, 180.0, 117.0), "Other", &[false])
            .is_none());
    }

    #[test]
    fn unmatched_segments_are_reported() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"hit","bbox":[0,0,10,10],"source":"a","target":"A"},
                {"id":"miss","bbox":[20,20,30,30],"source":"b","target":"B","continuation":"hit"},
                {"id":"empty","bbox":[40,40,50,50],"source":"c","target":"  "}]}]}"#);
        let unmatched = map.unmatched_json(&[true, false, false]);
        assert_eq!(unmatched.len(), 2);
        assert_eq!(unmatched[0]["id"], "miss");
        assert_eq!(unmatched[0]["reason"], "no matching line or block");
        assert_eq!(unmatched[0]["continuation"], "hit");
        assert_eq!(unmatched[1]["id"], "empty");
        assert_eq!(unmatched[1]["reason"], "empty target");
    }

    #[test]
    fn v1_placements_get_no_segment_fields() {
        let mut placement = serde_json::json!({"source": "a", "target": "A"});
        add_segment_fields(&mut placement, None);
        assert!(placement.get("id").is_none());
        let map = TranslateMap::parse(r#"{"a":"A"}"#).expect("flat");
        let mut report = serde_json::json!({});
        add_map_report(&mut report, &map, &[]);
        assert!(
            report.get("unmatched").is_none(),
            "v1 report stays unchanged"
        );
    }

    #[test]
    fn annotations_match_v1_exactly_or_with_normalised_whitespace() {
        let map =
            TranslateMap::parse(r#"{"Hello":"Bonjour","two  spaces":"deux"}"#).expect("flat map");
        assert_eq!(
            match_annotation(&map, 1, None, "Hello", &mut []),
            Some("Bonjour")
        );
        assert_eq!(
            match_annotation(&map, 1, None, "  two spaces ", &mut []),
            Some("deux"),
            "wrapped annotation text matches a normalised map key"
        );
        assert_eq!(match_annotation(&map, 1, None, "missing", &mut []), None);
    }

    #[test]
    fn annotations_match_v2_by_rect_and_consume_the_segment() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"note","bbox":[116,684,255,704],"source":"Hi","target":"Salut"}]}]}"#);
        let mut used = vec![false];
        assert_eq!(
            match_annotation(&map, 1, Some([116.0, 684.0, 255.0, 704.0]), "Hi", &mut used),
            Some("Salut")
        );
        assert!(used[0], "a matched annotation consumes its segment");

        // A different annotation /Rect must not hit the same segment.
        let mut used = vec![false];
        assert_eq!(
            match_annotation(&map, 1, Some([300.0, 100.0, 400.0, 120.0]), "Hi", &mut used),
            None
        );
        assert!(!used[0]);
    }

    #[test]
    fn widget_v2_matching_uses_the_field_rect() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"id":"top","bbox":[72,400,300,440],"source":"test","target":"essai"},
                {"id":"bottom","bbox":[72,300,300,340],"source":"test","target":"salut"}]}]}"#);
        let mut used = vec![false; map.segment_count()];
        assert_eq!(
            match_annotation(
                &map,
                1,
                Some([72.0, 400.0, 300.0, 440.0]),
                "test",
                &mut used
            ),
            Some("essai")
        );
        assert!(used[0]);
        assert!(!used[1]);
        // A widget whose bbox hits nothing stays unmatched.
        assert_eq!(
            match_annotation(
                &map,
                1,
                Some([400.0, 100.0, 500.0, 140.0]),
                "test",
                &mut used
            ),
            None
        );
    }

    #[test]
    fn widget_outcomes_are_reported_under_widgets() {
        let translated = vec![serde_json::json!({"id": "w"})];
        let report = annotations_report(&[], &[], &[], &translated, &[], &[]).expect("report");
        assert_eq!(report["widgets"]["translated"][0]["id"], "w");
        assert!(report.get("skipped_widget").is_none());
    }

    #[test]
    fn reports_without_widgets_keep_the_annotation_shape() {
        assert!(annotations_report(&[], &[], &[], &[], &[], &[]).is_none());
        let report = annotations_report(&[serde_json::json!({"id": "a"})], &[], &[], &[], &[], &[])
            .expect("report");
        assert!(report.get("widgets").is_none());
        assert_eq!(report["translated"][0]["id"], "a");
    }

    #[test]
    fn dataset_match_v1_keys_on_the_value() {
        let map =
            TranslateMap::parse(r#"{"Oslo":"Bergen","wrapped  text":"deux"}"#).expect("flat map");
        assert_eq!(
            map.match_dataset("form1.city", "Oslo", &mut []),
            Some("Bergen")
        );
        assert_eq!(
            map.match_dataset("form1.note", "wrapped text", &mut []),
            Some("deux")
        );
        assert_eq!(map.match_dataset("form1.city", "Other", &mut []), None);
    }

    #[test]
    fn dataset_match_v2_prefers_field_path_then_source() {
        let map = v2(r#"{"pages":[{"page":1,"segments":[
                {"bbox":[0,0,10,10],"source":"Oslo","target":"FromPath","field_path":"form1.city"},
                {"bbox":[10,10,20,20],"source":"Oslo","target":"FromSource"}]}]}"#);
        let mut used = vec![false; 2];
        assert_eq!(
            map.match_dataset("form1.city", "Oslo", &mut used),
            Some("FromPath")
        );
        assert!(used[0]);
        assert_eq!(
            map.match_dataset("form1.zip", "Oslo", &mut used),
            Some("FromSource")
        );
        assert!(used[1]);
        assert_eq!(map.match_dataset("form1.zip", "Oslo", &mut used), None);
    }

    fn xfa_datasets_document() -> torcular_syntax::Document {
        use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};
        let template = r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1"/></template>"#;
        let datasets = r#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1><city>Oslo</city><zip>0150</zip></form1></xfa:data></xfa:datasets>"#;
        let mut document = Document::new();
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
        });
        let acroform_id = document.add_object(dictionary! {
            "Fields" => Vec::<Object>::new(),
            "XFA" => Object::Array(vec![
                Object::string_literal(b"template".to_vec()),
                Object::Stream(Stream::new(dictionary! {}, template.as_bytes().to_vec())),
                Object::string_literal(b"datasets".to_vec()),
                Object::Stream(Stream::new(dictionary! {}, datasets.as_bytes().to_vec())),
            ]),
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
            "Pages" => pages_id,
            "AcroForm" => Object::Reference(acroform_id),
        });
        document.trailer.set("Root", catalog_id);
        document
    }

    #[test]
    fn plan_writes_matched_datasets_and_reports_counts() {
        let mut document = xfa_datasets_document();
        let map = TranslateMap::parse(r#"{"Oslo":"Bergen"}"#).expect("flat map");
        let (edits, sources, report) =
            plan_xfa_datasets(&mut document, &map, &mut []).expect("datasets packet");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].path, "form1.city");
        assert_eq!(edits[0].value, "Bergen");
        assert!(sources.contains("Oslo"));
        assert_eq!(report["translated"], 1);
        assert_eq!(report["unmatched"], 1, "zip has no map entry");
        assert_eq!(report["skipped"], 0);

        let form = torcular_xfa::XfaForm::from_document(&document)
            .unwrap()
            .unwrap();
        assert!(form
            .packet("datasets")
            .unwrap()
            .contains("<city>Bergen</city>"));
        assert!(form.packet("datasets").unwrap().contains("<zip>0150</zip>"));
        assert!(form.packet("template").unwrap().contains("<subform"));
    }

    #[test]
    fn plan_is_absent_without_a_datasets_packet() {
        let mut document = xfa_datasets_document();
        let map = TranslateMap::parse(r#"{"Oslo":"Bergen"}"#).expect("flat map");
        // Remove the datasets pair, keeping the XDP-free template packet.
        let acroform = document
            .catalog()
            .unwrap()
            .get(b"AcroForm")
            .unwrap()
            .as_reference()
            .unwrap();
        let xfa = document
            .get_dictionary_mut(acroform)
            .unwrap()
            .get_mut(b"XFA")
            .unwrap()
            .as_array_mut()
            .unwrap();
        xfa.truncate(2);
        assert!(plan_xfa_datasets(&mut document, &map, &mut []).is_none());
    }
}

#[cfg(test)]
mod xfa_render_tests {
    use super::*;
    use torcular_syntax::lopdf::{dictionary, Document, Object, Stream};

    const FALLBACK: &[u8] = b"BT /F1 24 Tf 72 720 Td (Please wait...) Tj ET";

    fn page_area(name: &str, position: Option<&str>, text: &str) -> String {
        let position = position
            .map(|value| format!(" pagePosition=\"{value}\""))
            .unwrap_or_default();
        format!(
            r#"<pageArea name="{name}"{position}>
                 <medium short="612pt" long="792pt"/>
                 <contentArea x="0.25in" y="0.25in" w="576pt" h="756pt"/>
                 <draw name="{name}Draw" x="10pt" y="20pt">
                   <value><text>{text}</text></value>
                   <font size="12pt"/>
                 </draw>
               </pageArea>"#
        )
    }

    /// The PagePosition corpus sample: five areas and four breakBefore
    /// siblings, so the template resolves to five logical pages.
    fn template() -> String {
        let areas = [
            page_area("OnlyArea", Some("only"), "Only"),
            page_area("AnyArea", None, "Any"),
            page_area("RestArea", Some("rest"), "Rest"),
            page_area("LastArea", Some("last"), "Last"),
            page_area("FirstArea", Some("first"), "First"),
        ]
        .join("");
        let breaks = r#"<subform w="576pt" h="756pt"><breakBefore targetType="pageArea" startNew="1"/></subform>"#
            .repeat(4);
        format!(
            r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/">
              <subform name="form1" layout="tb">
                <pageSet>{areas}</pageSet>
                <subform w="576pt" h="756pt">
                  <draw name="BodyDraw" x="10pt" y="40pt">
                    <value><text>Body</text></value>
                    <font size="12pt"/>
                  </draw>
                </subform>
                {breaks}
              </subform>
            </template>"#
        )
    }

    fn document(pages: u32, xfa: bool) -> torcular_syntax::Document {
        let mut document = Document::new();
        let pages_id = document.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..pages {
            let content_id = document.add_object(Stream::new(dictionary! {}, FALLBACK.to_vec()));
            let page_id = document.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => Object::Reference(content_id),
                "Resources" => dictionary! {},
            });
            kids.push(Object::Reference(page_id));
        }
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => Object::Integer(pages as i64),
            }),
        );
        let mut catalog = dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        };
        if xfa {
            let acroform_id = document.add_object(dictionary! {
                "Fields" => Vec::<Object>::new(),
                "XFA" => Object::Array(vec![
                    Object::string_literal(b"template".to_vec()),
                    Object::Stream(Stream::new(dictionary! {}, template().into_bytes())),
                ]),
            });
            catalog.set("AcroForm", Object::Reference(acroform_id));
            catalog.set("NeedsRendering", true);
        }
        let catalog_id = document.add_object(catalog);
        document.trailer.set("Root", catalog_id);
        document
    }

    #[test]
    fn xfa_virtual_pages_follow_the_page_set() {
        let document = document(1, true);
        let info = torcular_content::document_info(&document).unwrap();
        assert_eq!(info.pages.len(), 1);
        let placeholder = &info.pages[0];
        assert_eq!(xfa_page_count(&document, &info), Some(5));
        for number in 1..=5u32 {
            let page = xfa_virtual_page(&document, &info, number).expect("virtual page");
            assert_eq!(page.index, number);
            assert_eq!(page.object_id, placeholder.object_id);
            assert_eq!(page.page_box, placeholder.page_box);
        }
        // 0 and below, and past the page set, have no placeholder to borrow.
        assert!(xfa_virtual_page(&document, &info, 0).is_none());
        assert!(xfa_virtual_page(&document, &info, 6).is_none());
    }

    #[test]
    fn virtual_pages_need_an_xfa_fallback_shell() {
        let plain = document(1, false);
        let info = torcular_content::document_info(&plain).unwrap();
        assert_eq!(xfa_page_count(&plain, &info), None);
        assert!(xfa_virtual_page(&plain, &info, 2).is_none());

        let multi = document(2, false);
        let info = torcular_content::document_info(&multi).unwrap();
        assert!(xfa_virtual_page(&multi, &info, 3).is_none());
    }

    #[test]
    fn page_one_render_options_keep_furniture_off() {
        assert_eq!(
            XfaRenderOptions::for_page(false, false),
            XfaRenderOptions {
                include_page_area_furniture: false,
                paint_annotations: true,
                wrap_fixed: false,
            }
        );
        assert_eq!(
            XfaRenderOptions::for_page(true, false),
            XfaRenderOptions {
                include_page_area_furniture: true,
                paint_annotations: false,
                wrap_fixed: false,
            }
        );
    }
}

#[cfg(test)]
mod tagged_mcid_tests {
    use super::eligible_mcid;

    #[test]
    fn eligible_mcid_rejects_partial_and_multi_mcid_lines() {
        let mut layout = torcular_layout::LayoutPage::new(1, torcular_layout::PageBox::default());
        let line = |mcid_start, mcid_len, text: &str| torcular_layout::Line {
            baseline: 0,
            orientation: 0,
            bbox: torcular_layout::Rect::ZERO,
            run_start: 0,
            run_len: 1,
            mcid_start,
            mcid_len,
            text: text.to_string(),
        };
        layout.mcids = vec![3, 3, 5];
        let multi = line(1, 2, "a");
        let first = line(0, 1, "b");
        let second = line(1, 1, "c");
        let other = line(2, 1, "d");
        layout.blocks = vec![torcular_layout::Block {
            reading_order: 0,
            bbox: torcular_layout::Rect::ZERO,
            lines: vec![multi.clone(), first.clone(), second.clone(), other.clone()],
        }];

        assert_eq!(layout.line_mcid(&multi), None, "two ids on one line");
        // Membership is by identity, so use the lines stored in the layout,
        // not the locals the block was cloned from.
        let stored = &layout.blocks[0].lines;
        assert_eq!(
            eligible_mcid(&layout, &[&stored[1]]),
            None,
            "line 2 still carries MCID 3 and was not translated"
        );
        assert_eq!(eligible_mcid(&layout, &[&stored[1], &stored[2]]), Some(3));
        assert_eq!(eligible_mcid(&layout, &[&stored[3]]), Some(5));
        assert_eq!(eligible_mcid(&layout, &[&stored[0]]), None);
    }
}
