use std::io::Write as _;
use std::process::ExitCode;

use torcular_syntax::Object;

const USAGE: &str = "\
torcular — a pure-Rust PDF engine

Usage:
  torcular info <file>                 show the header, size and page count (M0)
  torcular inspect <file>              quick triage; --look reports per-page text/image counts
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
                     [--analysis-out analysis.json]
                     [--draw out.svg|out.png] [--pages N[-M],...]
  torcular text <file|-> [page]        extract line text (M1)
                     [--json | --jsonl | --map [--blocks] | --chunks | --markdown] [--jobs N] [--font-dir DIR] [--pages N[-M],...]
                     [--order pdfium|structure|pdfcraft] [--eager] [--xfa-no-wrap-fixed]
                     [--pubsec-key PEM|PFX] [--pubsec-key-password PASSWORD]
                     [--pubsec-recipient-key PEM|PFX] [--pubsec-recipient-key-password PASSWORD]
                     [--pubsec-recipient-kek FILE] [--pubsec-recipient-kek-id HEX] [--pubsec-recipient-password PASSWORD]
  torcular search <file> <query>        find text lines (M1)
                     [--json] [--font-dir DIR] [--pages N[-M],...]
                     [--order pdfium|structure|pdfcraft]
  torcular outline <file>               list bookmarks/outlines
                     [--json] [--entries]
  torcular outline <file> --edit SPEC.json --out OUT.pdf
                     [--incremental] [--json]
  torcular links <file>                 list link annotations
                     [--json]
  torcular flatten <in> --out OUT.pdf [--pages SPEC] [--incremental] [--json]
                                        burn visible annotation appearances into page
                                        content and remove them (widgets prune fields)
  torcular annotate <file> --json SPEC --out PDF
                    [--incremental]   create Ink/Caret/Stamp/Highlight/Text/
                                      Underline/StrikeOut/Squiggly/Square/Circle/
                                      Line/Polygon/PolyLine annotations and edit
                                      existing ones (SPEC `edits` array, --edit)
  torcular forms <file>                 list AcroForm fields and their /AA scripts
                     [--json] [--xfdf-out FILE | --xfdf-in FILE --out PDF]
                     [--xfdf-in ... [--flatten] [--incremental]]
                     [--rv-appearance --out PDF]
                     --edit SPEC.json --out PDF [--flatten] [--incremental] [--json]
                                        add/remove/update fields (flags, labels, /DA,
                                        colors, choice items, captions, icons, actions)
                                        and values from a JSON spec
  torcular signatures <file>            list signature fields and verify detached CMS
                    [--json] [--trust-store FILE] [--ocsp DER]...
                    [--trust-sha256 HASH]...
  torcular signatures <file> --sign KEY.pem [--cert CERT.pem] --out PDF
                    [--pkcs12 FILE.pfx [--pkcs12-password P]]
                    [--reason R] [--location L] [--contact C] [--field NAME]
                    [--name FIELD] [--rect L,B,R,T]
                    [--tsa-key KEY.pem --tsa-cert CERT.pem]  (PAdES B-T)
                    [--dss-cert FILE]... [--dss-ocsp FILE]... [--dss-crl FILE]...
  torcular signatures <file> --document-timestamp --tsa-key KEY.pem
                    --tsa-cert CERT.pem --out PDF   add PAdES B-LTA timestamp
  torcular preflight <file>             PDF/A-lite preflight and structural audit
                    [--profile audit|pdfa-1|pdfa-2|pdfa-3] [--json]
  torcular optimize <in> --out OUT.pdf  full rewrite/compaction (gc, stream dedupe,
                    Flate compression, object streams; never grows by default)
                    [--no-gc] [--no-dedupe] [--no-compress]
                    [--no-object-streams] [--linearize] [--allow-growth]
                    [--images [--image-quality N] [--max-image-dim N]] [--json]
  torcular protect <in> --out OUT.pdf --user-password PW | --owner-password PW
                    [--no-print] [--no-high-quality-print] [--no-copy]
                    [--no-modify] [--no-annotate] [--no-form-fill]
                    [--no-assemble] [--no-encrypt-metadata] [--json]
                                       encrypt with PDF 2.0 AES-256 (Standard V5 R6)
                                       and advisory viewer permissions
  torcular sanitize <in> --out OUT.pdf  remove metadata and hidden data
                    [--keep-metadata] [--keep-embedded-files] [--keep-xfa]
                    [--keep-javascript] [--remove-annotations] [--keep-thumbnails] [--json]
  torcular attachments <file>           list embedded files
                     [--json] [--save DIR]
  torcular attachments <file> --add NAME --file PATH --out OUT.pdf
                     [--description TEXT] [--mime TYPE] [--af-relationship VALUE]
                     [--created DATE] [--modified DATE] [--incremental] [--json]
  torcular attachments <file> --remove NAME... --out OUT.pdf [--incremental] [--json]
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
  torcular a11y <file>                  accessibility report and static checks
                     [--json] [--strict]
  torcular audit <file>                 find faux redactions (opaque covers over
                                        still-extractable text); JSON, exit 1
                                        when any are found
  torcular manifest <file>              canonical content hash manifest
                     [--json]
  torcular js <file>                    list field JavaScript actions
                     [--json] [--field NAME --run calculate|format|validate|keystroke]
                     [--out FILE] [--actions [--json]] [--run open]
                     --set-action TRIGGER --script JS --out PDF [--incremental]
                     --remove-action TRIGGER --out PDF [--incremental]
                     --set-script NAME --script JS --out PDF [--incremental]
                     --remove-script NAME --out PDF [--incremental]
                                        (--run needs the js-qjs cargo feature)
  torcular xfa <file>                   read static XFA packets and data
                     [--json] [--packet NAME]
                     [--run-load | --trigger ACTIVITY --field PATH]
                     [--update PATH=VALUE]... [--out PDF [--incremental]]
                     [--now ISO8601] [--timezone MINUTES]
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
  torcular pages <in> --insert-blank [--before N] [--width W] [--height H] --out OUT.pdf
  torcular pages <in> --import FILE [--pages 1-2] --out OUT.pdf [--incremental]
  torcular pages <in> --set-labels FILE.json --out OUT.pdf [--incremental]
  torcular pages <in> --tab-order R|C|S --page N --out OUT.pdf [--incremental]
  torcular pages <in> --page-action open|close --page N --script JS|--clear-action --out OUT.pdf
  torcular pages <in> --transition Dissolve|none [--duration S] [--pages SPEC] --out OUT.pdf
  torcular pages <in> --set-box media|crop|trim|bleed|art --rect L,B,R,T [--pages SPEC] --out OUT.pdf
  torcular pages --merge a.pdf b.pdf c.pdf --out OUT.pdf
                                         page operations; specs are 1-based
                                         (1-3,7); extract/merge write a new file
  torcular overlay <in> <out> --text T [--page N --x X --y Y --size S --font FONT.ttf]
                                        append a text overlay (M3/M4)
  torcular translate <in> <out> --map MAP.json [--font FONT.ttf]
                     [--font-dir DIR] [--reflow] [--bilingual] [--in-place]
                     [--surgical] [--shaped-measure] [--punctuation-compression] [--xfa-datasets]
                     [--incremental] [--pages N[-M],...] [--report FILE] [--dry-run] [--verify]
                     [--qa] [--qa-strict] [--qa-tolerance F] [--qa-dpi D]
                                        translation (M4)
                     --shaped-measure  measure wrapped lines with rustybuzz
                     shaped advances instead of per-character ones, and paint
                     the same kern as TJ adjustments on plain one-to-one runs
                     (opt-in; ligatures and joined scripts stay unshaped)
                     --punctuation-compression  compress closing CJK
                     punctuation advances by 0.5 em in measurement and TJ paint
                     --qa renders source and output at one dpi and reports the
                     pixel diff outside the translated boxes plus per-placement IoU
  torcular translate-dual <in> <out> --font FONT.ttf [--seed N]
                     [--scale-floor F] [--line-skip F] [--layout exact|native|xycut] [--report FILE]
                     [--decisions FILE] [--stage pages|pairs|inspect|write] [--pairs FILE]
                     [--analysis LayoutAnalysis.json|layout-detect.json] [--verify]
                                        whole-page dual translation (M4)
  torcular --help

Reading commands accept `--password PASSWORD` for encrypted PDFs.
`--pubsec-key BUNDLE` accepts a PEM or PKCS#12/PFX bundle for Adobe.PubSec
documents; `--pubsec-key-password PASSWORD` (or TORCULAR_PUBSEC_KEY_PASSWORD)
unlocks a password-protected PKCS#12 bundle. `--pubsec-recipient-key BUNDLE`
supplies the external recipient key for an id-envelopedData PKCS#12 authSafe;
`--pubsec-recipient-key-password PASSWORD` (or
TORCULAR_PUBSEC_RECIPIENT_KEY_PASSWORD) unlocks that bundle if needed.
`--pubsec-recipient-kek FILE` supplies raw KEK bytes for KEKRecipientInfo
recipients, optionally selected by a hex `--pubsec-recipient-kek-id` identifier;
`--pubsec-recipient-password PASSWORD` (or
TORCULAR_PUBSEC_RECIPIENT_PASSWORD) unlocks PasswordRecipientInfo recipients.
`text`, `layout dump` and `render` use the on-demand reader by default;
`--eager` (or `TORCULAR_EAGER=1`) loads the whole file instead when CPU time
matters more than peak memory.
`info`, `layout dump`, `text`, `search`, `forms`, `js`, `xfa`, `structure`,
`render`, `write`, `pages`, `overlay`, `translate` and `translate-dual` are wired.
";

#[cfg(any(feature = "layout-head", test))]
mod layout_args;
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

mod commands;

use commands::*;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for flag in [
        "--pubsec-key",
        "--pubsec-recipient-key",
        "--pubsec-recipient-kek",
    ] {
        if let Some(key_path) = flag_value(&args, flag) {
            if let Err(error) = std::fs::read(key_path) {
                let command = args.first().map(String::as_str).unwrap_or("");
                eprintln!("torcular {command}: {key_path}: {error}");
                return ExitCode::from(1);
            }
        }
    }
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
        Some("inspect") => match args.get(1) {
            Some(path) => inspect(path, &args),
            None => {
                eprintln!("usage: torcular inspect <file> [--look] [--json]");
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
            }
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
                eprintln!("usage: torcular search <file> <query> [--json] [--pages N[-M],...] [--match-case] [--whole-word] [--ignore-diacritics] [--any]");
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
            Some(path) => {
                #[cfg(feature = "edit")]
                {
                    show_annotate(path, &args)
                }
                #[cfg(not(feature = "edit"))]
                {
                    let _ = path;
                    eprintln!(
                        "torcular annotate: built without `edit` feature; rebuild with --features edit"
                    );
                    ExitCode::from(2)
                }
            }
            None => {
                eprintln!("usage: torcular annotate <file> --json SPEC --out PDF [--incremental]");
                ExitCode::from(2)
            }
        },
        Some("forms") => match args.get(1) {
            Some(path) => show_forms(path, &args),
            None => {
                eprintln!(
                    "usage: torcular forms <file> [--json] [--xfdf-out FILE | --xfdf-in FILE --out PDF] | --edit SPEC.json --out PDF"
                );
                ExitCode::from(2)
            }
        },
        Some("signatures") => match args.get(1) {
            Some(path)
                if args.iter().any(|arg| {
                    arg == "--sign" || arg == "--pkcs12" || arg == "--document-timestamp"
                }) =>
            {
                #[cfg(feature = "edit")]
                {
                    sign_pdf(path, &args)
                }
                #[cfg(not(feature = "edit"))]
                {
                    let _ = path;
                    eprintln!(
                        "torcular signatures: built without `edit` feature; rebuild with --features edit to sign"
                    );
                    ExitCode::from(2)
                }
            }
            Some(path) => show_signatures(path, &args),
            None => {
                eprintln!("usage: torcular signatures <file> [--json] [--sign KEY.pem --cert CERT.pem --out PDF]");
                ExitCode::from(2)
            }
        },
        Some("flatten") => {
            #[cfg(feature = "edit")]
            {
                flatten_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular flatten: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
        Some("attachments") => match args.get(1) {
            Some(path) => show_attachments(path, &args),
            None => {
                eprintln!(
                    "usage: torcular attachments <file> [--json] [--save DIR] | \
                     --add NAME --file PATH --out OUT.pdf | --remove NAME --out OUT.pdf"
                );
                ExitCode::from(2)
            }
        },
        Some("preflight") => match args.get(1) {
            Some(path) => {
                #[cfg(feature = "edit")]
                {
                    preflight_command(path, &args)
                }
                #[cfg(not(feature = "edit"))]
                {
                    let _ = path;
                    eprintln!(
                        "torcular preflight: built without `edit` feature; rebuild with --features edit"
                    );
                    ExitCode::from(2)
                }
            }
            None => {
                eprintln!(
                    "usage: torcular preflight <file> [--profile audit|pdfa-1|pdfa-2|pdfa-3] [--json]"
                );
                ExitCode::from(2)
            }
        },
        Some("optimize") => {
            #[cfg(feature = "edit")]
            {
                optimize_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular optimize: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
        Some("protect") => {
            #[cfg(feature = "edit")]
            {
                protect_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular protect: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
        Some("sanitize") => {
            #[cfg(feature = "edit")]
            {
                sanitize_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular sanitize: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
        Some("metadata") => metadata_command(&args),
        Some("redact") => {
            #[cfg(feature = "edit")]
            {
                redact_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular redact: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
        Some("structure") => match args.get(1) {
            Some(path) => show_structure(path, &args),
            None => {
                eprintln!("usage: torcular structure <file> [--json] [--page N] | --autotag --out OUT.pdf [--incremental] [--json] | --set-alt PAGE:MCID=TEXT ... --out OUT.pdf");
                ExitCode::from(2)
            }
        },
        Some("a11y") => match args.get(1) {
            Some(path) => show_a11y(path, &args),
            None => {
                eprintln!("usage: torcular a11y <file> [--json] [--html OUT.html] [--strict]");
                ExitCode::from(2)
            }
        },
        Some("audit") => match args.get(1) {
            Some(path) => audit_command(path, &args),
            None => {
                eprintln!("usage: torcular audit <file> [--password PW]");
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
                eprintln!(
                    "usage: torcular xfa <file> [--json] [--packet NAME] \
                     [--run-load | --trigger ACTIVITY --field PATH] \
                     [--update PATH=VALUE]... [--out PDF [--incremental]] \
                     [--now ISO8601] [--timezone MINUTES]"
                );
                ExitCode::from(2)
            }
        },
        Some("js") => match args.get(1) {
            Some(path)
                if args.iter().any(|arg| {
                    matches!(
                        arg.as_str(),
                        "--set-action" | "--remove-action" | "--set-script" | "--remove-script"
                    )
                }) =>
            {
                #[cfg(feature = "edit")]
                {
                    edit_js(path, &args)
                }
                #[cfg(not(feature = "edit"))]
                {
                    let _ = path;
                    eprintln!(
                        "torcular js: built without `edit` feature; rebuild with --features edit"
                    );
                    ExitCode::from(2)
                }
            }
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
                    "usage: torcular translate-dual <in> <out> [--font FONT.ttf] [--seed N] [--mock shift|zh|perturb] [--cell-grid grid.json] [--analysis FILE] [--report FILE] [--mono] [--layout exact|native|xycut] [--mock shift|zh|perturb|llm] [--lang LANG] [--stage pages|pairs|inspect|write] [--pairs FILE] [--decisions FILE] [--tex-formula] [--tex-formula-script PATH]"
                );
                ExitCode::from(2)
            }
        },
        Some("tables") => match args.get(1) {
            Some(input) => tables_cli(input, &args),
            _ => {
                eprintln!("usage: torcular tables <file|-> [--pages N[-M],...] [--json|--jsonl|--csv|--markdown]");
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
        Some("pages") => {
            #[cfg(feature = "edit")]
            {
                pages_command(&args)
            }
            #[cfg(not(feature = "edit"))]
            {
                let _ = &args;
                eprintln!(
                    "torcular pages: built without `edit` feature; rebuild with --features edit"
                );
                ExitCode::from(2)
            }
        }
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
