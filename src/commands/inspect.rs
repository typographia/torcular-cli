//! Read-only document reports: info, outline, links, forms, signatures, structure, a11y, attachments, xfa, js.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

pub(crate) fn info(path: &str, args: &[String]) -> ExitCode {
    // Lazy first: the shell plus the catalog's metadata/page-label objects is
    // all `info` prints.  Encrypted or malformed files fall through to the
    // eager loader below.
    if !force_eager(args) {
        if let Ok(document) = torcular_engine::Document::open_path_lazy(path, &engine_options(args))
        {
            if let Some(version) = torcular_syntax::PdfVersion::parse(document.version()) {
                let file_len = std::fs::metadata(path)
                    .map(|metadata| metadata.len() as usize)
                    .unwrap_or(0);
                if let Ok(view) = document.catalog_document(&[b"Metadata", b"PageLabels"]) {
                    let encrypted = view.was_encrypted() || view.is_encrypted();
                    return print_info(path, file_len, version, &view, encrypted, encrypted, None);
                }
            }
        }
    }
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular info: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file_len = match document.bytes() {
        Ok(bytes) => bytes.len(),
        Err(_) => 0,
    };
    let Some(version) = torcular_syntax::PdfVersion::parse(document.version()) else {
        eprintln!("torcular info: {path}: no %PDF- header");
        return ExitCode::from(1);
    };
    let view = match document.graph() {
        Ok(view) => view,
        Err(err) => {
            eprintln!("torcular info: {path}: parse failed: {err}");
            return ExitCode::from(1);
        }
    };
    // lopdf decrypts an empty user password during load, so `is_encrypted`
    // may already be false while `was_encrypted` records the file's origin.
    let originally_encrypted = view.was_encrypted() || view.is_encrypted();
    let decrypted = view.was_encrypted() && !view.is_encrypted();
    print_info(
        path,
        file_len,
        version,
        &view,
        originally_encrypted,
        decrypted,
        None,
    )
}

pub(crate) fn print_info(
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

/// Annotation subtypes whose /Contents is translated.  Widgets are reported
/// separately (form values are P3-ANN-2); every other subtype is left alone.
pub(crate) const ANNOTATION_TEXT_SUBTYPES: [&str; 6] = [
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
pub(crate) fn match_annotation<'a>(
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
pub(crate) fn match_choice_option<'a>(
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
pub(crate) fn annotations_report(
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

pub(crate) fn show_outlines(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes.clone(), &engine_options(args))
    {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(spec_path) = flag_value(args, "--edit") {
        #[cfg(not(feature = "edit"))]
        {
            let _ = spec_path;
            eprintln!(
                "torcular outline: editing bookmarks requires the `edit` feature; rebuild with --features edit"
            );
            return ExitCode::from(2);
        }
        #[cfg(feature = "edit")]
        {
            let Some(output) = flag_value(args, "--out") else {
                eprintln!("torcular outline: --edit requires --out OUT.pdf");
                return ExitCode::from(2);
            };
            let text = match std::fs::read_to_string(spec_path) {
                Ok(text) => text,
                Err(error) => {
                    eprintln!("torcular outline: {spec_path}: {error}");
                    return ExitCode::from(1);
                }
            };
            let edits: Vec<torcular_engine::OutlineEdit> = match serde_json::from_str(&text) {
                Ok(edits) => edits,
                Err(error) => {
                    eprintln!("torcular outline: {spec_path}: {error}");
                    return ExitCode::from(1);
                }
            };
            let incremental = args.iter().any(|arg| arg == "--incremental");
            let (written, report) = match document.edit_outline(&edits, incremental) {
                Ok(result) => result,
                Err(error) => {
                    eprintln!("torcular outline: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            if let Err(error) = std::fs::write(output, &written) {
                eprintln!("torcular outline: {output}: {error}");
                return ExitCode::from(1);
            }
            if args.iter().any(|arg| arg == "--json") {
                if let Err(error) = print_json_pretty(&report) {
                    eprintln!("torcular outline: JSON: {error}");
                    return ExitCode::from(1);
                }
            } else {
                println!(
                    "wrote {output} ({} bytes; outline: {} added, {} updated, {} removed, {} moved, {} total)",
                    written.len(),
                    report.added,
                    report.updated,
                    report.removed,
                    report.moved,
                    report.total
                );
            }
            return ExitCode::SUCCESS;
        }
    }
    if args.iter().any(|arg| arg == "--entries") {
        #[cfg(not(feature = "edit"))]
        {
            eprintln!(
                "torcular outline: --entries requires the `edit` feature; rebuild with --features edit"
            );
            return ExitCode::from(2);
        }
        #[cfg(feature = "edit")]
        {
            let entries = match document.outline_entries() {
                Ok(entries) => entries,
                Err(error) => {
                    eprintln!("torcular outline: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            return match print_json_pretty(&entries) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("torcular outline: JSON: {error}");
                    ExitCode::from(1)
                }
            };
        }
    }
    match document.outline() {
        Ok(outlines) => print_outlines(path, &outlines, args),
        Err(err) => {
            eprintln!("torcular outline: {path}: {err}");
            ExitCode::from(1)
        }
    }
}

pub(crate) fn print_outlines(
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

pub(crate) fn outline_json(outline: &torcular_content::OutlineItem) -> serde_json::Value {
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

pub(crate) fn print_outline(outline: &torcular_content::OutlineItem, depth: usize) {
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

pub(crate) fn show_links(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular links: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular links: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let links = match document.links() {
        Ok(links) => links,
        Err(err) => {
            eprintln!("torcular links: {path}: {err}");
            return ExitCode::from(1);
        }
    };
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

pub(crate) fn show_signatures(path: &str, args: &[String]) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular signatures: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file_len = bytes.len() as u64;
    let document = match torcular_engine::Document::open_with(bytes.clone(), &engine_options(args))
    {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular signatures: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let signatures = match document.signatures() {
        Ok(signatures) => signatures,
        Err(err) => {
            eprintln!("torcular signatures: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let pinned = flag_values(args, "--trust-sha256");
    let dss = match document.dss_validation_data() {
        Ok(data) => data,
        Err(error) => {
            eprintln!("torcular signatures: {path}: DSS: {error}");
            return ExitCode::from(1);
        }
    };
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
                    let store = store.with_ocsp(responses);
                    match store.with_dss(&dss) {
                        Ok(store) => Box::new(store),
                        Err(error) => {
                            eprintln!("torcular signatures: {path}: DSS: {error}");
                            return ExitCode::from(1);
                        }
                    }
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
    let archive_chain = match document.archive_timestamp_chain(trust.as_ref()) {
        Ok(chain) => chain,
        Err(error) => {
            eprintln!("torcular signatures: {path}: archive timestamps: {error}");
            return ExitCode::from(1);
        }
    };
    let dss_present = !dss.is_empty();
    let entry = |signature: &torcular_content::SignatureField| {
        let covered = torcular_content::byte_range_covers_document(&signature.byte_range, file_len);
        let verification = signature.verify_with_trust(&bytes, trust.as_ref());
        let archive_valid = !archive_chain.timestamps.is_empty() && archive_chain.valid;
        let signature_end = if signature.byte_range.len() >= 4 {
            let offset = signature.byte_range[signature.byte_range.len() - 2];
            let length = signature.byte_range[signature.byte_range.len() - 1];
            u64::try_from(offset.saturating_add(length)).unwrap_or(0)
        } else {
            0
        };
        let archive_covers_signature = signature_end > 0
            && archive_chain
                .timestamps
                .iter()
                .any(|entry| entry.verified && entry.coverage_end >= signature_end);
        let timestamped = signature.sub_filter.as_deref() == Some("ETSI.RFC3161")
            || verification.signature_timestamp_verified == Some(true);
        let level = if !verification.verified {
            "invalid"
        } else if timestamped && archive_valid && archive_covers_signature {
            "B-LTA"
        } else if timestamped && dss_present {
            "B-LT"
        } else if timestamped {
            "B-T"
        } else {
            "B-B"
        };
        let ltv_ready = verification.verified
            && verification.certificate_trusted
            && matches!(level, "B-LTA" | "B-LT")
            && dss_present
            && (level != "B-LTA" || (archive_valid && archive_covers_signature));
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
                "signature_timestamp_verified": verification.signature_timestamp_verified,
                "signature_timestamp_error": verification.signature_timestamp_error,
                "signature_timestamp_signer_sha256": verification.signature_timestamp_signer_sha256,
                "timestamp_time": verification.timestamp_time,
            },
            "ltv": {
                "level": level,
                "ready": ltv_ready,
                "dss_present": dss_present,
                "archive_chain_valid": archive_valid,
                "archive_covers_signature": archive_covers_signature,
            },
        })
    };
    if args.iter().any(|arg| arg == "--json") {
        let report = serde_json::json!({
            "schema": "torcular.signatures.v2",
            "file_len": file_len,
            "dss": {
                "certs": dss.certs.len(),
                "ocsps": dss.ocsps.len(),
                "crls": dss.crls.len(),
            },
            "archive_timestamps": {
                "present": !archive_chain.timestamps.is_empty(),
                "chain_valid": archive_chain.valid,
                "error": archive_chain.error,
                "entries": archive_chain.timestamps.iter().map(|entry| serde_json::json!({
                    "name": entry.name,
                    "verified": entry.verified,
                    "time": entry.time,
                    "coverage_end": entry.coverage_end,
                    "signer_sha256": entry.signer_sha256,
                    "error": entry.error,
                })).collect::<Vec<_>>(),
            },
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

/// List AcroForm fields, export/import XFDF (field values plus supported
/// annotations), or dispatch to the form-edit spec path.
pub(crate) fn show_forms(path: &str, args: &[String]) -> ExitCode {
    if flag_value(args, "--edit").is_some() {
        #[cfg(feature = "edit")]
        {
            return crate::commands::edit_form_fields(path, args);
        }
        #[cfg(not(feature = "edit"))]
        {
            eprintln!("torcular forms: built without `edit` feature; rebuild with --features edit");
            return ExitCode::from(2);
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular forms: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular forms: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let fields = match document.form_fields() {
        Ok(fields) => fields,
        Err(err) => {
            eprintln!("torcular forms: {path}: {err}");
            return ExitCode::from(1);
        }
    };

    if args.iter().any(|arg| arg == "--rv-appearance") {
        #[cfg(not(feature = "edit"))]
        {
            eprintln!(
                "torcular forms: built without `edit` feature; rebuild with --features edit to refresh appearances"
            );
            return ExitCode::from(2);
        }
        #[cfg(feature = "edit")]
        {
            let Some(output) = flag_value(args, "--out") else {
                eprintln!("torcular forms: --rv-appearance requires --out <pdf>");
                return ExitCode::from(2);
            };
            let incremental = args.iter().any(|arg| arg == "--incremental");
            return match document.refresh_form_appearances(incremental) {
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
    }

    if let Some(output) = flag_value(args, "--xfdf-out") {
        #[cfg(not(feature = "edit"))]
        {
            let _ = output;
            eprintln!(
                "torcular forms: built without `edit` feature; rebuild with --features edit to export XFDF"
            );
            return ExitCode::from(2);
        }
        #[cfg(feature = "edit")]
        {
            let xml = match document.export_xfdf() {
                Ok(xml) => xml,
                Err(error) => {
                    eprintln!("torcular forms: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            if output == "-" {
                print!("{xml}");
            } else if let Err(error) = std::fs::write(output, xml) {
                eprintln!("torcular forms: {output}: {error}");
                return ExitCode::from(1);
            }
            return ExitCode::from(0);
        }
    }

    if let Some(input) = flag_value(args, "--xfdf-in") {
        #[cfg(not(feature = "edit"))]
        {
            let _ = input;
            eprintln!(
                "torcular forms: built without `edit` feature; rebuild with --features edit to import XFDF"
            );
            return ExitCode::from(2);
        }
        #[cfg(feature = "edit")]
        {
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
            let flatten = args.iter().any(|arg| arg == "--flatten");
            let incremental = args.iter().any(|arg| arg == "--incremental");
            let (filled, applied) = match document.import_xfdf(&xml, flatten, incremental) {
                Ok(filled) => filled,
                Err(error) => {
                    eprintln!("torcular forms: {error}");
                    return ExitCode::from(1);
                }
            };
            let written = match std::fs::write(output, filled) {
                Ok(()) => {
                    println!("wrote {output} ({applied} field(s))");
                    ExitCode::from(0)
                }
                Err(error) => {
                    eprintln!("torcular forms: {output}: {error}");
                    ExitCode::from(1)
                }
            };
            return written;
        }
    }

    forms_listing(&fields, args)
}

pub(crate) fn forms_listing(
    fields: &[torcular_content::forms::FormField],
    args: &[String],
) -> ExitCode {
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
pub(crate) fn show_manifest(path: &str, args: &[String]) -> ExitCode {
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

pub(crate) fn show_a11y(path: &str, args: &[String]) -> ExitCode {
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
    let strict = args.iter().any(|arg| arg == "--strict");
    if let Some(html_path) = flag_value(args, "--html") {
        let html = a11y_report_html(path, &report);
        match std::fs::write(html_path, html) {
            Ok(()) => {
                if strict && !report.issues.is_empty() {
                    return ExitCode::from(1);
                }
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                eprintln!("torcular a11y: {html_path}: {err}");
                return ExitCode::from(1);
            }
        }
    }
    if args.iter().any(|arg| arg == "--json") {
        let nodes = report.nodes.iter().map(a11y_node_json).collect::<Vec<_>>();
        let issues: Vec<serde_json::Value> = report
            .issues
            .iter()
            .map(|issue| {
                serde_json::json!({
                    "code": issue.code,
                    "severity": issue.severity.as_str(),
                    "message": issue.message,
                    "page": issue.page,
                    "role": issue.role,
                })
            })
            .collect();
        let json = serde_json::json!({
            "language": report.language,
            "title": report.title,
            "score": report.score,
            "figuresWithoutAlt": report.figures_without_alt,
            "issues": issues,
            "nodes": nodes,
        });
        let status = match print_json_pretty(&json) {
            Ok(()) => {
                if strict && !report.issues.is_empty() {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(err) => {
                eprintln!("torcular a11y: JSON: {err}");
                ExitCode::from(1)
            }
        };
        return status;
    }
    if let Some(language) = &report.language {
        println!("lang: {language}");
    }
    if let Some(title) = &report.title {
        println!("title: {title}");
    }
    println!("score: {}", report.score);
    if report.figures_without_alt > 0 {
        println!("figures without alt: {}", report.figures_without_alt);
    }
    for issue in &report.issues {
        let mut location = String::new();
        if let Some(page) = issue.page {
            location.push_str(&format!(" page {page}"));
        }
        println!(
            "[{}]{} {}: {}",
            issue.severity.as_str(),
            location,
            issue.code,
            issue.message
        );
    }
    for node in &report.nodes {
        print_a11y_node(node, 0);
    }
    if strict && !report.issues.is_empty() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn a11y_node_html(node: &torcular_content::a11y::A11yNode, out: &mut String) {
    use std::fmt::Write as _;
    let _ = write!(out, "<li><strong>{}</strong>", html_escape(&node.role));
    if let Some(page) = node.page {
        let _ = write!(out, " <span class=\"page\">page {}</span>", page + 1);
    }
    if let Some(mcid) = node.mcid {
        let _ = write!(out, " <span class=\"mcid\">MCID {mcid}</span>");
    }
    if let Some(alt) = node.alt.as_deref() {
        let _ = write!(out, " <span class=\"alt\">alt: {}</span>", html_escape(alt));
    }
    if let Some(actual) = node.actual_text.as_deref() {
        let _ = write!(
            out,
            " <span class=\"actual\">actual: {}</span>",
            html_escape(actual)
        );
    }
    if let Some(title) = node.title.as_deref() {
        let _ = write!(
            out,
            " <span class=\"title\">title: {}</span>",
            html_escape(title)
        );
    }
    if let Some(lang) = node.lang.as_deref() {
        let _ = write!(out, " <span class=\"lang\">{}</span>", html_escape(lang));
    }
    if !node.kids.is_empty() {
        out.push_str("<ul>");
        for kid in &node.kids {
            a11y_node_html(kid, out);
        }
        out.push_str("</ul>");
    }
    out.push_str("</li>");
}

fn a11y_report_html(path: &str, report: &torcular_content::a11y::A11yReport) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let title = report.title.as_deref().unwrap_or(path);
    out.push_str("<!doctype html>\n<html lang=\"");
    out.push_str(&html_escape(report.language.as_deref().unwrap_or("und")));
    out.push_str("\"><head><meta charset=\"utf-8\"><title>Accessibility report: ");
    out.push_str(&html_escape(title));
    out.push_str("</title><style>body{font-family:system-ui,sans-serif;margin:2rem;line-height:1.4}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:.35rem .6rem;text-align:left}ul{list-style:none;padding-left:1.2rem}li{margin:.15rem 0}.error{color:#b00020;font-weight:600}.warning{color:#8a5a00}.info{color:#555}.meta{color:#555}</style></head><body>\n");
    let _ = writeln!(out, "<h1>Accessibility report</h1>");
    let _ = writeln!(out, "<p class=\"meta\">File: {}</p>", html_escape(path));
    let _ = writeln!(out, "<table><tbody>");
    let _ = writeln!(
        out,
        "<tr><th>Language</th><td>{}</td></tr>",
        html_escape(report.language.as_deref().unwrap_or("(missing)"))
    );
    let _ = writeln!(
        out,
        "<tr><th>Title</th><td>{}</td></tr>",
        html_escape(report.title.as_deref().unwrap_or("(missing)"))
    );
    let _ = writeln!(out, "<tr><th>Score</th><td>{}/100</td></tr>", report.score);
    let _ = writeln!(
        out,
        "<tr><th>Figures without alt</th><td>{}</td></tr>",
        report.figures_without_alt
    );
    let _ = writeln!(
        out,
        "<tr><th>Issues</th><td>{}</td></tr>",
        report.issues.len()
    );
    out.push_str("</tbody></table>\n");
    out.push_str("<h2>Issues</h2>\n");
    if report.issues.is_empty() {
        out.push_str("<p>No issues found.</p>\n");
    } else {
        out.push_str("<table><thead><tr><th>Severity</th><th>Page</th><th>Code</th><th>Role</th><th>Message</th></tr></thead><tbody>\n");
        for issue in &report.issues {
            let severity = issue.severity.as_str();
            let page = issue
                .page
                .map(|page| (page + 1).to_string())
                .unwrap_or_else(|| "-".to_string());
            let _ = writeln!(
                out,
                "<tr class=\"{}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                severity,
                severity,
                page,
                html_escape(&issue.code),
                html_escape(issue.role.as_deref().unwrap_or("-")),
                html_escape(&issue.message)
            );
        }
        out.push_str("</tbody></table>\n");
    }
    out.push_str("<h2>Structure tree</h2>\n<ul>\n");
    for node in &report.nodes {
        a11y_node_html(node, &mut out);
    }
    out.push_str("</ul>\n</body></html>\n");
    out
}

pub(crate) fn a11y_node_json(node: &torcular_content::a11y::A11yNode) -> serde_json::Value {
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

pub(crate) fn print_a11y_node(node: &torcular_content::a11y::A11yNode, depth: usize) {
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

#[cfg(feature = "edit")]
pub(crate) fn auto_tag_command(path: &str, args: &[String]) -> ExitCode {
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular structure: --autotag requires --out OUT.pdf");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let (output, report) = match document.auto_tag(save_mode(incremental)) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &output) {
        eprintln!("torcular structure: {output_path}: {error}");
        return ExitCode::from(2);
    }
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({
            "pages_tagged": report.pages_tagged,
            "elements_created": report.elements_created,
        });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular structure: JSON: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!(
            "pages tagged: {}  elements created: {}",
            report.pages_tagged, report.elements_created
        );
    }
    ExitCode::SUCCESS
}

#[cfg(feature = "edit")]
fn parse_alt_target(spec: &str) -> Result<(u32, u32), String> {
    let Some((page, mcid)) = spec.split_once(':') else {
        return Err(format!("expected PAGE:MCID, got {spec:?}"));
    };
    let page = page
        .parse::<u32>()
        .map_err(|_| format!("invalid page in {spec:?}"))?;
    let mcid = mcid
        .parse::<u32>()
        .map_err(|_| format!("invalid mcid in {spec:?}"))?;
    if page == 0 {
        return Err("page numbers are 1-based".to_string());
    }
    Ok((page, mcid))
}

#[cfg(feature = "edit")]
pub(crate) fn alt_text_command(path: &str, args: &[String]) -> ExitCode {
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular structure: --set-alt/--remove-alt requires --out OUT.pdf");
        return ExitCode::from(2);
    };
    let mut edits = Vec::new();
    for spec in flag_values(args, "--set-alt") {
        let Some((target, text)) = spec.split_once('=') else {
            eprintln!("torcular structure: --set-alt expects PAGE:MCID=TEXT, got {spec:?}");
            return ExitCode::from(2);
        };
        let (page, mcid) = match parse_alt_target(target) {
            Ok(value) => value,
            Err(message) => {
                eprintln!("torcular structure: --set-alt: {message}");
                return ExitCode::from(2);
            }
        };
        edits.push(torcular_engine::AltTextEdit {
            page,
            mcid,
            alt: Some(text.to_string()),
        });
    }
    for spec in flag_values(args, "--remove-alt") {
        let (page, mcid) = match parse_alt_target(spec) {
            Ok(value) => value,
            Err(message) => {
                eprintln!("torcular structure: --remove-alt: {message}");
                return ExitCode::from(2);
            }
        };
        edits.push(torcular_engine::AltTextEdit {
            page,
            mcid,
            alt: None,
        });
    }
    if edits.is_empty() {
        eprintln!("torcular structure: no --set-alt or --remove-alt edits");
        return ExitCode::from(2);
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let (output, report) = match document.set_alt_texts(&edits, save_mode(incremental)) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular structure: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &output) {
        eprintln!("torcular structure: {output_path}: {error}");
        return ExitCode::from(2);
    }
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({ "updated": report.updated });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular structure: JSON: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!("updated: {}", report.updated);
    }
    ExitCode::SUCCESS
}

pub(crate) fn show_structure(path: &str, args: &[String]) -> ExitCode {
    if args.iter().any(|arg| arg == "--autotag") {
        #[cfg(feature = "edit")]
        {
            return auto_tag_command(path, args);
        }
        #[cfg(not(feature = "edit"))]
        {
            let _ = (path, args);
            eprintln!(
                "torcular structure: built without `edit` feature; rebuild with --features edit"
            );
            return ExitCode::from(2);
        }
    }
    let edits_alt = args
        .iter()
        .any(|arg| arg == "--set-alt" || arg == "--remove-alt");
    if edits_alt {
        #[cfg(feature = "edit")]
        {
            return alt_text_command(path, args);
        }
        #[cfg(not(feature = "edit"))]
        {
            let _ = (path, args);
            eprintln!(
                "torcular structure: built without `edit` feature; rebuild with --features edit"
            );
            return ExitCode::from(2);
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular structure: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular structure: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(tree) = (match document.structure() {
        Ok(tree) => tree,
        Err(err) => {
            eprintln!("torcular structure: {path}: {err}");
            return ExitCode::from(1);
        }
    }) else {
        eprintln!("torcular structure: {path}: document has no /StructTreeRoot");
        return ExitCode::from(1);
    };
    let page_filter = flag_value(args, "--page").and_then(|value| value.parse::<u32>().ok());
    let as_json = args.iter().any(|arg| arg == "--json");
    let _ = page_filter;

    pub(crate) fn element_json(
        element: &torcular_content::structure::StructureElement,
    ) -> serde_json::Value {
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

    pub(crate) fn element_text(
        element: &torcular_content::structure::StructureElement,
        depth: usize,
    ) {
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
    ExitCode::SUCCESS
}

pub(crate) fn show_attachments(path: &str, args: &[String]) -> ExitCode {
    if args.iter().any(|arg| arg == "--add" || arg == "--remove") {
        #[cfg(feature = "edit")]
        {
            return crate::commands::edit_attachments(path, args);
        }
        #[cfg(not(feature = "edit"))]
        {
            eprintln!(
                "torcular attachments: built without `edit` feature; rebuild with --features edit"
            );
            return ExitCode::from(2);
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular attachments: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular attachments: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let attachments = match document.attachments() {
        Ok(attachments) => attachments,
        Err(err) => {
            eprintln!("torcular attachments: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(dir) = flag_value(args, "--save") {
        let dir = std::path::Path::new(dir);
        if let Err(err) = std::fs::create_dir_all(dir) {
            eprintln!("torcular attachments: {}: {err}", dir.display());
            return ExitCode::from(1);
        }
        for attachment in &attachments {
            let Ok(Some(data)) = document.attachment_payload(attachment) else {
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

/// Three-decimal rounding for the region ratios in JSON output.

/// Region information for one translation unit: the dominant class, whether
/// the text sits on a non-background graphic, and the per-kind overlaps.
pub(crate) fn region_summary(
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
pub(crate) fn region_page_json(regions: &torcular_content::PageRegions) -> serde_json::Value {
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
pub(crate) fn selection_json(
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
pub(crate) fn line_selection_box(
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
pub(crate) fn selection_box(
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

/// Reads static XFA packets and dataset values (R7 read-only slice).
pub(crate) fn show_xfa(path: &str, args: &[String]) -> ExitCode {
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular xfa: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let form = match document.xfa_form() {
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
    let action_mode = args.iter().any(|arg| arg == "--run-load")
        || args.iter().any(|arg| arg == "--trigger")
        || args.iter().any(|arg| arg == "--out")
        || args.iter().any(|arg| arg == "--update");
    if action_mode {
        return crate::commands::xfa::run_xfa_actions(path, args, &form, &document);
    }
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
pub(crate) fn show_js(path: &str, args: &[String]) -> ExitCode {
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular js: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let fields = match document.form_fields() {
        Ok(fields) => fields,
        Err(err) => {
            eprintln!("torcular js: {path}: {err}");
            return ExitCode::from(1);
        }
    };

    if args.iter().any(|arg| arg == "--actions") {
        let actions = match document.actions() {
            Ok(actions) => actions,
            Err(err) => {
                eprintln!("torcular js: {path}: {err}");
                return ExitCode::from(1);
            }
        };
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
        let Some(script) = document.actions().ok().and_then(|actions| actions.open) else {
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
            torcular_js::ActionKind::Xfa
            | torcular_js::ActionKind::OpenAction
            | torcular_js::ActionKind::PageOpen
            | torcular_js::ActionKind::PageClose
            | torcular_js::ActionKind::DocumentEvent => None,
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
                .unwrap_or_else(|| torcular_js::JsValue::String(String::new()));
            let mut event = torcular_js::FieldEvent::new(field.name.clone(), value)
                .with_target(field.name.clone())
                .with_page(field.page.map(|page| page.saturating_sub(1)));
            event.field_type = match field.field_type {
                torcular_content::FieldType::Text => "text",
                torcular_content::FieldType::Button => "button",
                torcular_content::FieldType::Choice if field.choice_is_combo => "combobox",
                torcular_content::FieldType::Choice => "listbox",
                torcular_content::FieldType::Signature => "signature",
                torcular_content::FieldType::Unknown => "unknown",
            }
            .to_string();
            let entries = fields
                .iter()
                .map(|candidate| {
                    let kind = match candidate.field_type {
                        torcular_content::FieldType::Text => torcular_js::FieldKind::Text,
                        torcular_content::FieldType::Button if candidate.is_push_button() => {
                            torcular_js::FieldKind::PushButton
                        }
                        torcular_content::FieldType::Button => torcular_js::FieldKind::Button,
                        torcular_content::FieldType::Choice if candidate.choice_is_combo => {
                            torcular_js::FieldKind::ComboBox
                        }
                        torcular_content::FieldType::Choice => torcular_js::FieldKind::ListBox,
                        torcular_content::FieldType::Signature => torcular_js::FieldKind::Signature,
                        torcular_content::FieldType::Unknown => torcular_js::FieldKind::Unknown,
                    };
                    torcular_js::FieldEntry::new(
                        candidate.name.clone(),
                        candidate
                            .value
                            .clone()
                            .map(torcular_js::JsValue::String)
                            .unwrap_or_else(|| torcular_js::JsValue::String(String::new())),
                    )
                    .with_kind(kind)
                    .with_page(candidate.page.map(|page| page.saturating_sub(1)))
                    .with_read_only(candidate.read_only)
                    .with_required(candidate.required)
                })
                .collect::<Vec<_>>();
            torcular_js::qjs::run_once(kind, &event, script, &entries)
        };
        #[cfg(not(feature = "js-qjs"))]
        let outcome: Result<torcular_js::ActionResult, torcular_js::JsError> = {
            let _ = script;
            Err(torcular_js::JsError::Unavailable)
        };

        match &outcome {
            Ok(result) if kind.produces_value() => {
                println!(
                    "{} {} -> {}",
                    kind.as_str(),
                    field.name,
                    result.value_string().unwrap_or_else(|| "null".to_string())
                );
            }
            Ok(result) => {
                if kind == torcular_js::ActionKind::Validate && result.accepted {
                    if let Some(value) = result.value_string() {
                        println!(
                            "{} {} -> accepted (value {:?})",
                            kind.as_str(),
                            field.name,
                            value
                        );
                    } else {
                        println!("{} {} -> accepted", kind.as_str(), field.name);
                    }
                } else {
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
                for alert in &result.alerts {
                    eprintln!("alert: {alert}");
                }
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
        if let Some(output) = flag_value(args, "--out") {
            #[cfg(not(feature = "edit"))]
            {
                let _ = output;
                eprintln!(
                    "torcular js: built without `edit` feature; rebuild with --features edit to write field values"
                );
                return ExitCode::from(2);
            }
            #[cfg(feature = "edit")]
            {
                let Ok(result) = &outcome else {
                    return ExitCode::from(1);
                };
                let mut assignments: Vec<torcular_write::formfill::FieldValue> = Vec::new();
                if kind != torcular_js::ActionKind::Validate || result.accepted {
                    for update in &result.updates {
                        assignments.push(torcular_write::formfill::FieldValue {
                            name: update.name.clone(),
                            value: update.value.as_field_string().unwrap_or_default(),
                        });
                    }
                    if matches!(
                        kind,
                        torcular_js::ActionKind::Validate | torcular_js::ActionKind::Calculate
                    ) {
                        if let Some(value) = result.value_string() {
                            assignments.push(torcular_write::formfill::FieldValue {
                                name: field.name.clone(),
                                value,
                            });
                        }
                    }
                }
                match document.fill_forms(&assignments, false, false) {
                    Ok(bytes) => {
                        if let Err(error) = std::fs::write(output, bytes) {
                            eprintln!("torcular js: {output}: {error}");
                            return ExitCode::from(1);
                        }
                        println!("wrote {output} ({} field value(s))", assignments.len());
                    }
                    Err(error) => {
                        eprintln!("torcular js: {error}");
                        return ExitCode::from(1);
                    }
                }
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
mod tagged_mcid_tests {
    use crate::*;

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

/// Faux-redaction audit: prints JSON findings and exits 1 when any are found.
pub(crate) fn audit_command(path: &str, args: &[String]) -> ExitCode {
    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular audit: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let findings = match document.audit_redactions() {
        Ok(findings) => findings,
        Err(error) => {
            eprintln!("torcular audit: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let pages = document.pages();
    let items: Vec<serde_json::Value> = findings
        .iter()
        .map(|finding| {
            let view_rect = pages
                .iter()
                .find(|page| page.index == finding.page)
                .map(|page| {
                    let crop = page.page_box.crop;
                    let left = crop.left as f64 / 1_000_000.0;
                    let top = crop.top as f64 / 1_000_000.0;
                    let round = |value: f64| (value * 1000.0).round() / 1000.0;
                    [
                        round(finding.rect[0] - left),
                        round(top - finding.rect[3]),
                        round(finding.rect[2] - left),
                        round(top - finding.rect[1]),
                    ]
                })
                .unwrap_or(finding.rect);
            serde_json::json!({
                "page": finding.page,
                "kind": finding.kind.id(),
                "rect": view_rect,
                "covered_text": finding.covered_text,
            })
        })
        .collect();
    let payload = serde_json::json!({
        "file": path,
        "findings": items,
        "count": items.len(),
    });
    if let Err(error) = print_json_pretty(&payload) {
        eprintln!("torcular audit: {error}");
        return ExitCode::from(1);
    }
    if items.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("audit: {} faux redaction(s) found", items.len());
        ExitCode::from(1)
    }
}
